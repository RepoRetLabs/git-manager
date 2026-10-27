//! Worktree path and image targets for a markdown link or picture.
//! A local file is jailed to the worktree. Nothing is fetched. No widgets.

use std::path::{Component, Path, PathBuf};

use crate::workdir;

/// `.md`, `.markdown`, and `.mdown` (any case). Not `.mdx`.
#[must_use]
pub fn is_markdown_path(rel: &Path) -> bool {
    rel.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            matches!(
                ext.to_ascii_lowercase().as_str(),
                "md" | "markdown" | "mdown"
            )
        })
}

/// Keep relative refs, web and mail links, and file or script links.
/// Empty, `data:`, `blob:`, and `vbscript:` drop. A script link is copy-only
/// in the review and is not opened.
#[must_use]
pub fn sanitize_md_ref(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("data:") || lower.starts_with("blob:") || lower.starts_with("vbscript:") {
        return None;
    }
    Some(trimmed)
}

/// Image dest after sanitize: drop a trailing CommonMark title (` "t"` / `'t'` / `(t)`).
/// Dest that would contain whitespace is left unchanged (no second path).
#[must_use]
pub(super) fn sanitize_md_image_src(raw: &str) -> Option<&str> {
    let src = strip_md_image_title(sanitize_md_ref(raw)?);
    if src.is_empty() {
        return None;
    }
    // A script address is a link the review can copy. It is not an image.
    if src.to_ascii_lowercase().starts_with("javascript:") {
        return None;
    }
    Some(src)
}

fn strip_md_image_title(src: &str) -> &str {
    let src = src.trim();
    for (open, close) in [('"', '"'), ('\'', '\''), ('(', ')')] {
        if let Some(dest) = dest_before_title(src, open, close) {
            if !dest.is_empty() && !dest.bytes().any(|b| b.is_ascii_whitespace()) {
                return dest;
            }
        }
    }
    src
}

fn dest_before_title(src: &str, open: char, close: char) -> Option<&str> {
    let rest = src.strip_suffix(close)?;
    let open_at = rest.rfind(open)?;
    if open_at == 0 {
        return None;
    }
    let before_open = &rest[..open_at];
    let dest = before_open.trim_end();
    if dest.is_empty() || dest.len() == before_open.len() {
        return None;
    }
    Some(dest)
}

/// Where a Preview link click should go.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MdLinkTarget {
    Fragment(String),
    Worktree {
        rel: PathBuf,
        fragment: Option<String>,
    },
    External(String),
    Deny,
}

/// Classify a sanitized href. Local files are jailed to `workdir`.
#[must_use]
pub fn classify_md_link(
    href: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) -> MdLinkTarget {
    let Some(href) = sanitize_md_ref(href) else {
        return MdLinkTarget::Deny;
    };
    let (base, fragment) = split_md_href(href);
    if let Some(slug) = fragment.as_ref() {
        if base.is_empty() {
            return MdLinkTarget::Fragment(slug.clone());
        }
    }
    if md_is_external_href(&base) {
        return MdLinkTarget::External(href.to_string());
    }
    if md_href_scheme(&base).is_some() {
        return MdLinkTarget::Deny;
    }
    let (Some(workdir), Some(file_rel)) = (workdir, file_rel) else {
        return MdLinkTarget::Deny;
    };
    let Some(rel) = resolve_md_file(workdir, file_rel, &base) else {
        return MdLinkTarget::Deny;
    };
    if fragment.is_some() && rel == file_rel {
        return MdLinkTarget::Fragment(fragment.unwrap_or_default());
    }
    MdLinkTarget::Worktree { rel, fragment }
}

/// Resolve a markdown file href against the open file’s directory, then jail.
/// Leading `/` is worktree-root relative. `..` that would leave the tree is denied.
#[must_use]
pub fn resolve_md_file(workdir: &Path, file_rel: &Path, href: &str) -> Option<PathBuf> {
    let href = sanitize_md_ref(href)?;
    if md_is_external_href(href) || md_href_scheme(href).is_some() {
        return None;
    }
    let joined = if href.starts_with('/') {
        PathBuf::from(href.trim_start_matches('/'))
    } else {
        match file_rel.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join(href),
            _ => PathBuf::from(href),
        }
    };
    let normalized = normalize_md_rel(&joined)?;
    let abs = workdir::jail_abs(workdir, &normalized).ok()?;
    if abs.is_dir() {
        return None;
    }
    let root = workdir::jail_abs(workdir, Path::new("")).ok()?;
    abs.strip_prefix(&root).ok().map(Path::to_path_buf)
}

fn split_md_href(href: &str) -> (String, Option<String>) {
    if let Some(scheme) = md_href_scheme(href) {
        if scheme.eq_ignore_ascii_case("mailto") {
            return (href.to_string(), None);
        }
    }
    if let Some(rest) = href.strip_prefix('#') {
        return (String::new(), Some(unescape_md_fragment(rest)));
    }
    match href.find('#') {
        Some(idx) => (
            href[..idx].to_string(),
            Some(unescape_md_fragment(&href[idx + 1..])),
        ),
        None => (href.to_string(), None),
    }
}

fn unescape_md_fragment(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(hi), Some(lo)) = (from_hex(bytes[i + 1]), from_hex(bytes[i + 2])) {
                out.push((hi << 4) | lo);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_string())
}

fn from_hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn md_href_scheme(href: &str) -> Option<&str> {
    let colon = href.find(':')?;
    let scheme = &href[..colon];
    if scheme.is_empty() {
        return None;
    }
    let valid = scheme.bytes().enumerate().all(|(i, b)| {
        if i == 0 {
            b.is_ascii_alphabetic()
        } else {
            b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.'
        }
    });
    valid.then_some(scheme)
}

fn md_is_external_href(href: &str) -> bool {
    let Some(scheme) = md_href_scheme(href) else {
        return false;
    };
    scheme.eq_ignore_ascii_case("http")
        || scheme.eq_ignore_ascii_case("https")
        || scheme.eq_ignore_ascii_case("mailto")
}

fn normalize_md_rel(rel: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) if name != ".git" => out.push(name),
            Component::Normal(_) => return None,
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    Some(out)
}

fn normalize_md_rel_clamped(rel: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) if name != ".git" => out.push(name),
            Component::Normal(_) => return None,
            Component::ParentDir => {
                let _ = out.pop();
            }
            Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    Some(out)
}

fn strip_leading_climb(src: &Path) -> Option<PathBuf> {
    let mut climbed = false;
    let mut tail = PathBuf::new();
    let mut in_tail = false;
    for component in src.components() {
        if !in_tail {
            match component {
                Component::CurDir => continue,
                Component::ParentDir => {
                    climbed = true;
                    continue;
                }
                _ => in_tail = true,
            }
        }
        tail.push(component.as_os_str());
    }
    climbed.then_some(tail)
}

fn worktree_file_rel(workdir: &Path, file_rel: &Path) -> Option<PathBuf> {
    if !file_rel.is_absolute() {
        return normalize_md_rel(file_rel);
    }
    if let Ok(stripped) = file_rel.strip_prefix(workdir) {
        return normalize_md_rel(stripped);
    }
    let root = workdir::jail_abs(workdir, Path::new("")).ok()?;
    let canon = file_rel.canonicalize().ok()?;
    let stripped = canon.strip_prefix(&root).ok()?;
    normalize_md_rel(stripped)
}

fn escapes_to_outside_file(workdir: &Path, joined: &Path) -> bool {
    let Ok(root) = workdir::jail_abs(workdir, Path::new("")) else {
        return true;
    };
    workdir
        .join(joined)
        .canonicalize()
        .is_ok_and(|canon| !canon.starts_with(&root))
}

fn jail_image_file(workdir: &Path, rel: &Path) -> Option<PathBuf> {
    if rel.as_os_str().is_empty() {
        return None;
    }
    workdir::jail_abs(workdir, rel)
        .ok()
        .filter(|path| path.is_file())
}

/// Resolve a markdown image against the open file’s directory, then jail.
/// Leading `/` is worktree-root relative. In-tree `..` is allowed after jail.
/// Schemes (`http(s):`, `file:`, `data:`, …) yield `None`.
#[must_use]
pub fn resolve_md_image(workdir: &Path, file_rel: &Path, src: &str) -> Option<PathBuf> {
    let src = sanitize_md_image_src(src)?;
    if md_is_external_href(src) || md_href_scheme(src).is_some() {
        return None;
    }
    if src.starts_with('/') {
        let normalized = normalize_md_rel(Path::new(src.trim_start_matches('/')))?;
        return jail_image_file(workdir, &normalized);
    }
    let file_rel = worktree_file_rel(workdir, file_rel)?;
    let parent = file_rel.parent().filter(|p| !p.as_os_str().is_empty());
    let joined = match parent {
        Some(dir) => dir.join(src),
        None => PathBuf::from(src),
    };
    if let Some(normalized) = normalize_md_rel(&joined) {
        if let Some(found) = jail_image_file(workdir, &normalized) {
            return Some(found);
        }
    }
    let tail = normalize_md_rel(&strip_leading_climb(Path::new(src))?)?;
    if escapes_to_outside_file(workdir, &joined) {
        return None;
    }
    if let Some(clamped) = normalize_md_rel_clamped(&joined) {
        if let Some(found) = jail_image_file(workdir, &clamped) {
            return Some(found);
        }
    }
    let mut cur = parent;
    while let Some(dir) = cur {
        let candidate = if dir.as_os_str().is_empty() {
            tail.clone()
        } else {
            dir.join(&tail)
        };
        if let Some(found) = jail_image_file(workdir, &candidate) {
            return Some(found);
        }
        cur = dir.parent();
    }
    jail_image_file(workdir, &tail)
}

/// An http or https image address. Nothing is fetched. Loading stays off.
#[must_use]
pub fn remote_md_image(src: &str) -> bool {
    let Some(src) = sanitize_md_image_src(src) else {
        return false;
    };
    let Some(scheme) = md_href_scheme(src) else {
        return false;
    };
    scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https")
}

#[cfg(test)]
#[path = "paths_tests.rs"]
mod paths_tests;
