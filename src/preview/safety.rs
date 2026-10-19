//! The only preview code that opens a URI or a file.
//!
//! Scheme checks, the repo jail, and SVG external-ref checks live here.
//! [`super::media`] re-exports the jail and SVG checks so existing callers
//! keep compiling. GitHub sign-in, GitHub home, Repository Center, Local
//! Folder, and Show in Files still open on their own.

use std::path::{Component, Path, PathBuf};

#[cfg(test)]
use std::cell::RefCell;
#[cfg(test)]
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::FileExt;

use crate::workdir::{self, WorkdirError};

/// Why a media src is not a jailed load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaDeny {
    Scheme,
    Absolute,
    GitDir,
    AppDir,
    Outside,
    Oversize,
}

/// Preview bytes must not be fetched. `http:`, `https:`, `file:`, `data:`,
/// and `javascript:` are denied as a media src.
/// Tests call this. Product code goes through [`jail_preview_src`].
#[cfg(test)]
#[must_use]
pub fn preview_scheme_denied(src: &str) -> bool {
    scheme_denied(src.trim())
}

fn scheme_denied(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("file:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
}

fn host_absolute(src: &str) -> bool {
    if Path::new(src).is_absolute() || src.starts_with('\\') || src.starts_with("//") {
        return true;
    }
    let bytes = src.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn normalize_preview_rel(rel: &Path) -> Result<PathBuf, MediaDeny> {
    let mut out = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) if name == ".git" => return Err(MediaDeny::GitDir),
            Component::Normal(name) => out.push(name),
            Component::ParentDir => {
                if !out.pop() {
                    return Err(MediaDeny::Outside);
                }
            }
            Component::Prefix(_) | Component::RootDir => return Err(MediaDeny::Absolute),
        }
    }
    if !crate::worktree::mgr::allow_files_rel(&out) {
        return Err(MediaDeny::AppDir);
    }
    Ok(out)
}

/// Jail a preview src: deny schemes, host-absolute paths, `.git`, hidden
/// `.git-mgr` paths, and `..` that leaves the worktree. `.git-mgr/data/**`
/// is allowed ([`crate::worktree::mgr::allow_files_rel`]). Then [`workdir::jail_abs`].
pub fn jail_preview_src(workdir: &Path, src: &str) -> Result<PathBuf, MediaDeny> {
    let src = src.trim();
    if src.is_empty() {
        return Err(MediaDeny::Outside);
    }
    if scheme_denied(src) {
        return Err(MediaDeny::Scheme);
    }
    if host_absolute(src) {
        return Err(MediaDeny::Absolute);
    }
    let normalized = normalize_preview_rel(Path::new(src))?;
    workdir::jail_abs(workdir, &normalized).map_err(|err| match err {
        WorkdirError::GitDir => MediaDeny::GitDir,
        WorkdirError::AppDir => MediaDeny::AppDir,
        WorkdirError::Outside | WorkdirError::NotFound | WorkdirError::InvalidName => {
            MediaDeny::Outside
        }
        WorkdirError::Exists | WorkdirError::InsideSource | WorkdirError::Io { .. } => {
            MediaDeny::Outside
        }
    })
}

/// External href / network in SVG markup. Local fragment refs stay allowed.
/// Does not rasterize or execute.
#[must_use]
pub fn svg_external_denied(svg: &str) -> bool {
    svg_ref_values(svg)
        .iter()
        .any(|value| ref_is_external(value))
}

/// External ref, script, or event-handler attribute in SVG markup.
#[must_use]
pub fn svg_risk_denied(svg: &str) -> bool {
    svg_external_denied(svg) || svg_active_content(svg)
}

fn svg_active_content(svg: &str) -> bool {
    let lower = svg.to_ascii_lowercase();
    if lower.contains("<script") {
        return true;
    }
    let bytes = lower.as_bytes();
    bytes
        .iter()
        .enumerate()
        .any(|(i, byte)| byte.is_ascii_whitespace() && svg_event_handler_at(bytes, i + 1))
}

fn svg_event_handler_at(bytes: &[u8], name: usize) -> bool {
    if name + 3 > bytes.len() || bytes[name] != b'o' || bytes[name + 1] != b'n' {
        return false;
    }
    let mut end = name + 2;
    if !bytes[end].is_ascii_alphabetic() {
        return false;
    }
    end += 1;
    while end < bytes.len() && bytes[end].is_ascii_alphabetic() {
        end += 1;
    }
    while end < bytes.len() && bytes[end].is_ascii_whitespace() {
        end += 1;
    }
    end < bytes.len() && bytes[end] == b'='
}

fn ref_is_external(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.starts_with('#') {
        return false;
    }
    scheme_denied(value) || value.starts_with("//") || host_absolute(value)
}

fn svg_ref_values(svg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = svg.to_ascii_lowercase();
    collect_attr_values(&lower, svg, "href=", &mut out);
    collect_attr_values(&lower, svg, "src=", &mut out);
    collect_url_values(&lower, svg, &mut out);
    out
}

fn collect_attr_values(lower: &str, orig: &str, needle: &str, out: &mut Vec<String>) {
    let mut from = 0;
    while let Some(idx) = lower[from..].find(needle) {
        let start = from + idx + needle.len();
        if let Some((value, consumed)) = quoted_or_token(&orig[start..]) {
            out.push(value);
            from = start + consumed;
        } else {
            from = start;
        }
    }
}

fn collect_url_values(lower: &str, orig: &str, out: &mut Vec<String>) {
    let mut from = 0;
    while let Some(idx) = lower[from..].find("url(") {
        let start = from + idx + 4;
        let rest = orig[start..].trim_start();
        let skipped = orig[start..].len() - rest.len();
        if let Some((value, consumed)) = url_inner(rest) {
            out.push(value);
            from = start + skipped + consumed;
        } else {
            from = start + 1;
        }
    }
}

fn quoted_or_token(s: &str) -> Option<(String, usize)> {
    let trimmed = s.trim_start();
    let lead = s.len() - trimmed.len();
    let bytes = trimmed.as_bytes();
    if bytes.first().is_some_and(|b| *b == b'"' || *b == b'\'') {
        let quote = bytes[0];
        let end = trimmed.as_bytes()[1..]
            .iter()
            .position(|b| *b == quote)
            .map(|i| i + 1)?;
        let value = trimmed[1..end].to_string();
        return Some((value, lead + end + 1));
    }
    let end = trimmed
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(trimmed.len());
    if end == 0 {
        return None;
    }
    Some((trimmed[..end].to_string(), lead + end))
}

fn url_inner(s: &str) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.first().is_some_and(|b| *b == b'"' || *b == b'\'') {
        let quote = bytes[0];
        let end = s.as_bytes()[1..]
            .iter()
            .position(|b| *b == quote)
            .map(|i| i + 1)?;
        let value = s[1..end].to_string();
        let after = end + 1;
        let close = s[after..].find(')').map(|i| after + i + 1).unwrap_or(after);
        return Some((value, close));
    }
    let end = s.find(')')?;
    Some((s[..end].trim().to_string(), end + 1))
}

/// Sentence on the raster page when the file is past the byte or pixel cap.
pub(crate) const RASTER_TOO_LARGE: &str = "This image is too large. Open it externally.";

/// Open a jailed preview file with the system handler.
///
/// The raster too-large page is the caller. Tests record the address
/// through [`launch_allowed_uri`] and do not ask the system to open it.
pub(crate) fn launch_jailed_file(parent: Option<&gtk::Window>, workdir: &Path, rel: &Path) {
    let Some(rel) = rel.to_str() else {
        return;
    };
    let Ok(abs) = jail_preview_src(workdir, rel) else {
        return;
    };
    let file = gio::File::for_path(abs);
    let uri = file.uri();
    launch_allowed_uri(parent, uri.as_str());
}

/// Open `uri` with the system handler. Callers already decided it may open.
///
/// Tests inject [`install_launch_sink`]. While that sink is set, this records
/// the address and does not ask the system to open it.
pub(crate) fn launch_allowed_uri(parent: Option<&gtk::Window>, uri: &str) {
    #[cfg(test)]
    {
        let recorded = LAUNCH_SINK.with(|slot| {
            let slot = slot.borrow();
            let Some(sink) = slot.as_ref() else {
                return false;
            };
            sink.borrow_mut().push(uri.to_string());
            true
        });
        if recorded {
            return;
        }
    }
    gtk::UriLauncher::new(uri).launch(parent, gio::Cancellable::NONE, |_| {});
}

#[cfg(test)]
thread_local! {
    static LAUNCH_SINK: RefCell<Option<Rc<RefCell<Vec<String>>>>> = const { RefCell::new(None) };
}

/// Records every [`launch_allowed_uri`] until dropped. The previous sink is restored.
#[cfg(test)]
#[must_use]
pub(crate) struct LaunchSinkGuard {
    previous: Option<Rc<RefCell<Vec<String>>>>,
}

#[cfg(test)]
pub(crate) fn install_launch_sink(sink: Rc<RefCell<Vec<String>>>) -> LaunchSinkGuard {
    let previous = LAUNCH_SINK.with(|slot| slot.replace(Some(sink)));
    LaunchSinkGuard { previous }
}

#[cfg(test)]
impl Drop for LaunchSinkGuard {
    fn drop(&mut self) {
        let previous = self.previous.take();
        LAUNCH_SINK.with(|slot| {
            *slot.borrow_mut() = previous;
        });
    }
}

#[cfg(test)]
#[path = "safety_tests.rs"]
mod tests;
