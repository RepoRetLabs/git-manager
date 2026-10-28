//! Scheme checks, the repo jail, and SVG external-ref checks.
//!
//! [`super::media`] re-exports the jail and SVG checks so existing callers
//! keep compiling. Opening a URI or a jailed file is the Linux host launcher.
//! GitHub sign-in, GitHub home, Repository Center, Local Folder, and Show
//! in Files still open on their own.

use std::fs;
use std::io::Read;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

use crate::workdir::{self, WorkdirError};

/// Why a system open is held. The file is not run.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenHold {
    /// Mode bit `0o111` on a regular file.
    Executable,
    /// Name ends in `.desktop`.
    Desktop,
    /// Prefix is `#!`.
    Shebang,
    /// Prefix is the ELF marker.
    Elf,
    /// A desktop file names an application and an `Exec` line.
    DesktopExec,
}

/// Result of [`classify_open_file`]. A clean file is still confirmed later.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum OpenClass {
    Open,
    Hold(OpenHold),
}

const OPEN_PREFIX_MAX: usize = 4096;

/// Classify a name and a prefix. `executable` is the caller's mode bit.
/// This does not read the disk and does not spawn a process.
#[must_use]
pub fn classify_open_bytes(name: &str, bytes: &[u8], executable: bool) -> OpenClass {
    let prefix = if bytes.len() > OPEN_PREFIX_MAX {
        &bytes[..OPEN_PREFIX_MAX]
    } else {
        bytes
    };
    if desktop_name(name) || desktop_entry_header(prefix) {
        if desktop_exec(prefix) {
            return OpenClass::Hold(OpenHold::DesktopExec);
        }
        return OpenClass::Hold(OpenHold::Desktop);
    }
    if prefix.starts_with(b"\x7fELF") {
        return OpenClass::Hold(OpenHold::Elf);
    }
    if prefix.starts_with(b"#!") {
        return OpenClass::Hold(OpenHold::Shebang);
    }
    if executable {
        return OpenClass::Hold(OpenHold::Executable);
    }
    OpenClass::Open
}

/// Classify `path` for a system open. Reads metadata and at most 4 KiB.
/// Does not spawn a process and does not follow a symlink.
#[must_use]
pub fn classify_open_file(path: &Path) -> OpenClass {
    let name = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("");
    let Ok(meta) = fs::symlink_metadata(path) else {
        return OpenClass::Open;
    };
    if !meta.file_type().is_file() {
        if desktop_name(name) {
            return OpenClass::Hold(OpenHold::Desktop);
        }
        return OpenClass::Open;
    }
    let executable = meta.permissions().mode() & 0o111 != 0;
    let mut buf = vec![0_u8; OPEN_PREFIX_MAX];
    let read = fs::File::open(path).and_then(|mut file| file.read(&mut buf));
    let n = read.unwrap_or(0);
    classify_open_bytes(name, &buf[..n], executable)
}

fn desktop_name(name: &str) -> bool {
    name.to_ascii_lowercase().ends_with(".desktop")
}

fn desktop_entry_header(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    text.lines().any(|line| line.trim() == "[Desktop Entry]")
}

fn desktop_exec(bytes: &[u8]) -> bool {
    let text = String::from_utf8_lossy(bytes);
    let mut application = false;
    let mut exec = false;
    for line in text.lines() {
        let line = line.trim();
        if line == "Type=Application" {
            application = true;
        }
        if let Some(value) = line.strip_prefix("Exec=") {
            if !value.trim().is_empty() {
                exec = true;
            }
        }
    }
    application && exec
}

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
    let abs = workdir::jail_abs(workdir, &normalized).map_err(|err| match err {
        WorkdirError::GitDir => MediaDeny::GitDir,
        WorkdirError::AppDir => MediaDeny::AppDir,
        WorkdirError::Outside | WorkdirError::NotFound | WorkdirError::InvalidName => {
            MediaDeny::Outside
        }
        WorkdirError::Exists | WorkdirError::InsideSource | WorkdirError::Io { .. } => {
            MediaDeny::Outside
        }
    })?;
    if fs::symlink_metadata(&abs)
        .ok()
        .is_some_and(|meta| meta.file_type().is_symlink())
        && fs::canonicalize(&abs).is_err()
    {
        return Err(MediaDeny::Outside);
    }
    Ok(abs)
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

#[cfg(test)]
#[path = "safety_tests.rs"]
mod tests;
