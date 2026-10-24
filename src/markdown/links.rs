//! Markdown link text and scheme class. No widgets, no git, and no I/O.
//!
//! [`classify_target`] and [`plan_click`] only read the target string and the
//! closures the caller passes. They do not open a socket or a file.

use std::path::{Component, Path, PathBuf};

use super::paths::{self, MdLinkTarget};
use super::syntax;

/// Folder at the repository root used when an outside drop is copied in.
pub(crate) const IMPORT_DIR: &str = "docs/import";

/// What a click may do. Open is never performed here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkClass {
    /// `http`, `https`, or `mailto`. A later confirm may open. This flag does not.
    pub may_open: bool,
    /// `javascript`, `data`, `file`, or a network share. Copy only.
    pub copy_only: bool,
    /// A mode `+x` file. Copy, or open in the editor. Never run.
    pub open_in_editor: bool,
    /// Hover uses the existing warning color.
    pub caution: bool,
}

/// Where a click goes. `Pass` keeps the existing in-repository file open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ClickPlan {
    Pass,
    ExpandDir(PathBuf),
    Review {
        target: String,
        executable: bool,
        editor_rel: Option<PathBuf>,
    },
}

/// `[label](#slug)`.
#[must_use]
pub(crate) fn in_file_link(label: &str, slug: &str) -> String {
    let slug = slug.trim().trim_start_matches('#');
    markdown_link(label, &format!("#{slug}"))
}

/// `[label](url)`. The string is not fetched.
#[must_use]
pub(crate) fn web_link(label: &str, url: &str) -> String {
    let label = link_label(label);
    format!("[{label}]({url})")
}

/// `[label](target)`. Same text as [`web_link`]. The target is not fetched.
#[must_use]
pub(crate) fn markdown_link(label: &str, target: &str) -> String {
    web_link(label, target)
}

/// Display text and address for the Link Helper. An empty address writes nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkFields {
    pub display: String,
    pub address: String,
}

/// Heading choice. Both fields change. The address is `#slug`.
#[must_use]
pub(crate) fn heading_fields(text: &str, slug: &str) -> LinkFields {
    let slug = slug.trim().trim_start_matches('#');
    LinkFields {
        display: text.to_string(),
        address: format!("#{slug}"),
    }
}

/// Repository-relative address for a chosen file, using `/`.
/// `None` for a machine path or a path that leaves the repository.
/// Display text is not an input and is not changed here.
#[must_use]
pub(crate) fn file_address(repo_root: &Path, from_file: &Path, target: &Path) -> Option<String> {
    let rel = repo_link(repo_root, from_file, target)?;
    if leaves_repository(repo_root, from_file, &rel) || machine_address(&rel) {
        return None;
    }
    Some(rel)
}

/// Link text for the helper, or `None` when the address must not be written.
/// The string comes from [`in_file_link`] or [`markdown_link`] only.
#[must_use]
pub(crate) fn link_write(
    label: &str,
    address: &str,
    repo_root: Option<&Path>,
    from_file: Option<&Path>,
) -> Option<String> {
    let address = address.trim();
    if address.is_empty() || machine_address(address) {
        return None;
    }
    if let Some(slug) = address.strip_prefix('#') {
        if slug.is_empty() {
            return None;
        }
        return Some(in_file_link(label, slug));
    }
    if let (Some(root), Some(from)) = (repo_root, from_file) {
        if !web_address(address) && leaves_repository(root, from, address) {
            return None;
        }
    } else if !web_address(address) && address.contains("..") {
        return None;
    }
    Some(markdown_link(label, address))
}

/// `![label](target)` when `target` is a relative markdown path.
/// Empty when `target` is empty, absolute, a home path, or a Windows path.
/// The target is not fetched and is not rewritten into a machine path.
#[must_use]
pub(crate) fn markdown_image(label: &str, target: &str) -> String {
    let target = target.trim();
    if !relative_image_target(target) {
        return String::new();
    }
    let dest = if target
        .bytes()
        .any(|byte| byte.is_ascii_whitespace() || matches!(byte, b'(' | b')'))
    {
        format!("<{target}>")
    } else {
        target.to_string()
    };
    format!("![{}]({dest})", image_alt(label))
}

/// Alt text safe inside `[]`. An empty label becomes `image`.
#[must_use]
fn image_alt(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if matches!(ch, '[' | ']') {
            continue;
        }
        if matches!(ch, '\n' | '\r') {
            if !out.ends_with(' ') {
                out.push(' ');
            }
            continue;
        }
        out.push(ch);
    }
    let out = out.trim();
    if out.is_empty() {
        "image".to_string()
    } else {
        out.to_string()
    }
}

fn relative_image_target(target: &str) -> bool {
    !target.is_empty()
        && !target.contains('\\')
        && !target.starts_with('/')
        && !target.starts_with('~')
        && !target.contains(':')
}

/// Label text safe inside `[]`. An empty label becomes `link`.
#[must_use]
pub(crate) fn link_label(raw: &str) -> String {
    let mut out = String::new();
    for ch in raw.chars() {
        if matches!(ch, '[' | ']') {
            continue;
        }
        if matches!(ch, '\n' | '\r') && !out.ends_with(' ') {
            out.push(' ');
            continue;
        }
        if matches!(ch, '\n' | '\r') {
            continue;
        }
        out.push(ch);
    }
    let out = out.trim().to_string();
    if out.is_empty() {
        "link".to_string()
    } else {
        out
    }
}

/// Relative Markdown path from `from_file` to `target`, using `/` only.
/// `None` when `target` is outside `repo_root`, or when the result would be
/// absolute, a home path, or a Windows path.
#[must_use]
pub(crate) fn repo_link(repo_root: &Path, from_file: &Path, target: &Path) -> Option<String> {
    if refuses_path_text(target) || refuses_path_text(from_file) {
        return None;
    }
    let root = lexical(repo_root)?;
    let target_abs = if target.is_absolute() {
        lexical(target)?
    } else {
        lexical(&root.join(target))?
    };
    let rel_target = target_abs.strip_prefix(&root).ok()?;
    if rel_target.as_os_str().is_empty() {
        return None;
    }
    let from_abs = if from_file.is_absolute() {
        lexical(from_file)?
    } else {
        lexical(&root.join(from_file))?
    };
    if from_abs.strip_prefix(&root).is_err() {
        return None;
    }
    let from_dir = from_abs.parent().unwrap_or(&root);
    let rel = posix_relative(from_dir, &target_abs)?;
    if rel.contains('\\') || rel.starts_with('/') || rel.contains('~') || rel.contains(':') {
        return None;
    }
    Some(rel)
}

/// `true` when `href` is a filesystem path that does not stay in the repository.
/// Web, mail, and copy-only schemes are not a climb. A fragment is not a climb.
#[must_use]
pub(crate) fn leaves_repository(repo_root: &Path, from_file: &Path, href: &str) -> bool {
    let href = href.trim();
    if href.is_empty() || href.starts_with('#') {
        return false;
    }
    let class = classify_target(href, false);
    if class.may_open || class.copy_only {
        return false;
    }
    inside_rel(repo_root, from_file, href).is_none()
}

/// Worktree-relative path for `href`, or `None` when it is not inside the repository.
/// A leading `/` is repository-root relative. An absolute path must sit under `repo_root`.
#[must_use]
pub(crate) fn inside_rel(repo_root: &Path, from_file: &Path, href: &str) -> Option<PathBuf> {
    let href = href.trim();
    let base = href.split('#').next().unwrap_or(href).trim();
    if base.is_empty() || refuses_path_text(Path::new(base)) {
        return None;
    }
    let class = classify_target(base, false);
    if class.may_open || class.copy_only {
        return None;
    }
    let root = lexical(repo_root)?;
    let rel = if Path::new(base).is_absolute() {
        let abs = lexical(Path::new(base))?;
        abs.strip_prefix(&root).ok()?.to_path_buf()
    } else if let Some(rest) = base.strip_prefix('/') {
        lexical(&root.join(rest))?
            .strip_prefix(&root)
            .ok()?
            .to_path_buf()
    } else {
        let from_abs = if from_file.is_absolute() {
            lexical(from_file)?
        } else {
            lexical(&root.join(from_file))?
        };
        if from_abs.strip_prefix(&root).is_err() {
            return None;
        }
        let dir = from_abs.parent().unwrap_or(root.as_path());
        lexical(&dir.join(base))?
            .strip_prefix(&root)
            .ok()?
            .to_path_buf()
    };
    if rel.as_os_str().is_empty() {
        return None;
    }
    if rel
        .components()
        .any(|component| component.as_os_str() == ".git")
    {
        return None;
    }
    Some(rel)
}

/// Scheme and executable class. `executable` is the caller's mode bit.
/// This function does not look at the disk and does not fetch `target`.
#[must_use]
pub(crate) fn classify_target(target: &str, executable: bool) -> LinkClass {
    let target = target.trim();
    let lower = target.to_ascii_lowercase();
    if is_copy_only_target(target, &lower) {
        return LinkClass {
            may_open: false,
            copy_only: true,
            open_in_editor: false,
            caution: false,
        };
    }
    if lower.starts_with("https:") || lower.starts_with("http:") {
        return LinkClass {
            may_open: true,
            copy_only: false,
            open_in_editor: false,
            caution: true,
        };
    }
    if lower.starts_with("mailto:") {
        return LinkClass {
            may_open: true,
            copy_only: false,
            open_in_editor: false,
            caution: false,
        };
    }
    if executable {
        return LinkClass {
            may_open: false,
            copy_only: false,
            open_in_editor: true,
            caution: true,
        };
    }
    LinkClass {
        may_open: false,
        copy_only: false,
        open_in_editor: false,
        caution: false,
    }
}

/// Caution tooltip. `None` keeps the normal look.
#[must_use]
pub(crate) fn caution_tooltip(class: LinkClass) -> Option<&'static str> {
    if !class.caution {
        return None;
    }
    if class.open_in_editor {
        return Some("This file is not run. You can copy it or open it in the editor.");
    }
    Some("This web link stays closed until you choose Open. Nothing is fetched before that.")
}

/// Which half a markdown link click uses. A website, a copy-only target, and
/// a folder stay on this half. Ctrl+click of an in-repository file uses the other.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum DuoClick {
    /// Existing click in this half.
    Stay,
    /// Same-file heading. Scroll this half. Do not open the other half.
    ScrollThis(String),
    /// Open `rel` in the other half. `slug` scrolls there when set.
    Other { rel: PathBuf, slug: Option<String> },
}

/// `true` when `rel` is the file that was clicked. A same-file heading then
/// scrolls this half. It does not open the other half.
#[must_use]
pub(crate) fn duo_scrolls_this_half(clicked: &Path, rel: &Path) -> bool {
    clicked == rel
}

/// `ctrl` is Control at click. A plain click is [`DuoClick::Stay`].
/// This does not open a file or a socket. Directory and executable checks are
/// the closures, which a website never calls.
#[must_use]
pub(crate) fn duo_click(
    ctrl: bool,
    href: &str,
    repo_root: Option<&Path>,
    from_file: Option<&Path>,
    is_dir: impl FnMut(&Path) -> bool,
    is_exec: impl FnMut(&Path) -> bool,
) -> DuoClick {
    if !ctrl {
        return DuoClick::Stay;
    }
    let href = href.trim();
    match plan_click(href, repo_root, from_file, is_dir, is_exec) {
        ClickPlan::ExpandDir(_) | ClickPlan::Review { .. } => DuoClick::Stay,
        ClickPlan::Pass => pass_to_other(href, repo_root, from_file),
    }
}

/// In-repository file for the other half. A heading in the file that was
/// clicked scrolls this half. A website and a folder never reach here.
fn pass_to_other(href: &str, repo_root: Option<&Path>, from_file: Option<&Path>) -> DuoClick {
    let Some(from) = from_file else {
        return DuoClick::Stay;
    };
    if href.starts_with('#') {
        let Some(slug) = fragment_slug(href) else {
            return DuoClick::Stay;
        };
        return DuoClick::ScrollThis(slug);
    }
    let Some(root) = repo_root else {
        return DuoClick::Stay;
    };
    let Some(rel) = inside_rel(root, from, href) else {
        return DuoClick::Stay;
    };
    if duo_scrolls_this_half(from, &rel) {
        return match fragment_slug(href) {
            Some(slug) => DuoClick::ScrollThis(slug),
            None => DuoClick::Stay,
        };
    }
    DuoClick::Other {
        rel,
        slug: fragment_slug(href),
    }
}

/// Heading after `#`, using the existing fragment rules. Empty is none.
fn fragment_slug(href: &str) -> Option<String> {
    let (_, rest) = href.split_once('#')?;
    match paths::classify_md_link(&format!("#{rest}"), None, None) {
        MdLinkTarget::Fragment(slug) if !slug.is_empty() => Some(slug),
        _ => None,
    }
}

/// Click plan. Directory and executable checks are the closures, which `http`
/// and `https` never call.
pub(crate) fn plan_click(
    href: &str,
    repo_root: Option<&Path>,
    from_file: Option<&Path>,
    mut is_dir: impl FnMut(&Path) -> bool,
    mut is_exec: impl FnMut(&Path) -> bool,
) -> ClickPlan {
    let href = href.trim();
    let class = classify_target(href, false);
    if class.copy_only || class.may_open {
        return ClickPlan::Review {
            target: href.to_string(),
            executable: false,
            editor_rel: None,
        };
    }
    let (Some(root), Some(from)) = (repo_root, from_file) else {
        return ClickPlan::Pass;
    };
    if let Some(rel) = inside_rel(root, from, href) {
        let abs = root.join(&rel);
        if is_dir(&abs) {
            return ClickPlan::ExpandDir(rel);
        }
        if is_exec(&abs) {
            return ClickPlan::Review {
                target: abs.to_string_lossy().into_owned(),
                executable: true,
                editor_rel: Some(rel),
            };
        }
        return ClickPlan::Pass;
    }
    if Path::new(href).is_absolute() || href.starts_with('~') {
        return ClickPlan::Review {
            target: href.to_string(),
            executable: false,
            editor_rel: None,
        };
    }
    ClickPlan::Pass
}

/// Slug for the heading on `line`, using the existing heading slug rules.
#[must_use]
pub(crate) fn slug_for_heading(headings: &[(u32, &str)], line: u32) -> Option<String> {
    let mut seen = std::collections::HashMap::new();
    for (entry_line, text) in headings {
        let slug = syntax::unique_heading_slug(&syntax::heading_slug(text), &mut seen);
        if *entry_line == line {
            return Some(slug);
        }
    }
    None
}

/// One inline link whose span covers `byte`. Images and fenced code are skipped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct LinkSpan {
    pub start: usize,
    pub end: usize,
    pub label: String,
    pub target: String,
}

#[must_use]
pub(crate) fn link_at(text: &str, byte: usize) -> Option<LinkSpan> {
    let byte = byte.min(text.len());
    link_spans(text)
        .into_iter()
        .find(|span| byte >= span.start && byte < span.end)
}

/// Next free name. The original is kept until it is taken, then `-2`, then `-3`.
#[must_use]
pub(crate) fn spare_import_name(name: &str, mut taken: impl FnMut(&str) -> bool) -> String {
    let name = name.trim();
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return String::new();
    }
    if !taken(name) {
        return name.to_string();
    }
    let (stem, ext) = match name.rfind('.') {
        Some(idx) if idx > 0 => (&name[..idx], &name[idx..]),
        _ => (name, ""),
    };
    for n in 2..10_000 {
        let candidate = format!("{stem}-{n}{ext}");
        if !taken(&candidate) {
            return candidate;
        }
    }
    String::new()
}

fn link_spans(text: &str) -> Vec<LinkSpan> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'[' && !image_mark(text, i) && !super::insert::in_fence(text, i) {
            if let Some(span) = inline_link(text, i) {
                i = span.end;
                out.push(span);
                continue;
            }
        }
        if bytes[i] == b'<' && !super::insert::in_fence(text, i) {
            if let Some(span) = auto_link(text, i) {
                i = span.end;
                out.push(span);
                continue;
            }
        }
        i += 1;
    }
    out
}

fn image_mark(text: &str, index: usize) -> bool {
    index > 0 && text.as_bytes()[index - 1] == b'!'
}

fn inline_link(text: &str, start: usize) -> Option<LinkSpan> {
    let bytes = text.as_bytes();
    if bytes.get(start) != Some(&b'[') {
        return None;
    }
    let mut label = start + 1;
    while label < bytes.len() && bytes[label] != b']' {
        label += 1;
    }
    if label + 1 >= bytes.len() || bytes[label] != b']' || bytes[label + 1] != b'(' {
        return None;
    }
    let dest_start = label + 2;
    let mut cursor = dest_start;
    let mut depth = 1i32;
    while cursor < bytes.len() {
        match bytes[cursor] {
            b'(' => depth += 1,
            b')' => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        cursor += 1;
    }
    if cursor >= bytes.len() || bytes[cursor] != b')' {
        return None;
    }
    let raw = text[dest_start..cursor].trim();
    let target = raw
        .split_whitespace()
        .next()
        .unwrap_or("")
        .trim_matches(['<', '>'])
        .trim();
    if target.is_empty() {
        return None;
    }
    let label_text = text.get(start + 1..label).unwrap_or("").to_string();
    Some(LinkSpan {
        start,
        end: cursor + 1,
        label: label_text,
        target: target.to_string(),
    })
}

fn auto_link(text: &str, start: usize) -> Option<LinkSpan> {
    let rest = text.get(start..)?;
    let end = rest.find('>')?;
    if !rest.starts_with('<') {
        return None;
    }
    let inner = &rest[1..end];
    if inner.is_empty() || inner.chars().any(char::is_whitespace) {
        return None;
    }
    let lower = inner.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") || lower.starts_with("mailto:")
    {
        return Some(LinkSpan {
            start,
            end: start + end + 1,
            label: inner.to_string(),
            target: inner.to_string(),
        });
    }
    None
}

fn is_copy_only_target(target: &str, lower: &str) -> bool {
    lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("file:")
        || lower.starts_with("smb:")
        || target.starts_with("\\\\")
        || target.contains("\\\\")
}

fn web_address(address: &str) -> bool {
    let lower = address.to_ascii_lowercase();
    lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:")
}

/// `/home`, `~/`, `C:\`, a leading slash, or a `file:` target. Not written.
fn machine_address(target: &str) -> bool {
    let target = target.trim();
    target.starts_with('/')
        || target.starts_with('~')
        || target.contains('\\')
        || looks_like_drive(target)
        || target.to_ascii_lowercase().starts_with("file:")
}

fn refuses_path_text(path: &Path) -> bool {
    let Some(text) = path.to_str() else {
        return true;
    };
    text.starts_with('~') || text.contains('\\') || looks_like_drive(text)
}

fn looks_like_drive(text: &str) -> bool {
    let mut chars = text.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    first.is_ascii_alphabetic() && chars.next() == Some(':')
}

fn lexical(path: &Path) -> Option<PathBuf> {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::Prefix(_) => return None,
            Component::RootDir => out.push("/"),
            Component::CurDir => {}
            Component::ParentDir => {
                if !out.pop() {
                    return None;
                }
            }
            Component::Normal(part) => {
                if part.to_str().is_none_or(|text| text.contains('\\')) {
                    return None;
                }
                out.push(part);
            }
        }
    }
    Some(out)
}

fn posix_relative(from_dir: &Path, target: &Path) -> Option<String> {
    let from: Vec<_> = from_dir.components().collect();
    let to: Vec<_> = target.components().collect();
    let mut shared = 0;
    while shared < from.len() && shared < to.len() && from[shared] == to[shared] {
        shared += 1;
    }
    let mut parts = vec![".."; from.len() - shared];
    for component in &to[shared..] {
        let Component::Normal(name) = component else {
            return None;
        };
        parts.push(name.to_str()?);
    }
    if parts.is_empty() {
        return Some(".".to_string());
    }
    Some(parts.join("/"))
}

#[cfg(test)]
#[path = "links_tests.rs"]
mod links_tests;
