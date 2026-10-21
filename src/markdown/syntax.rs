//! GTK-free CommonMark IR for the Repository markdown preview.
//! Tables, strikethrough, task lists, and footnotes use pulldown-cmark 0.10.
//! Alerts and a two-space nest under a wide marker are Rust passes. No widgets.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::path::{Component, Path, PathBuf};

use pulldown_cmark::{Alignment, CodeBlockKind, Event, HeadingLevel, Options, Parser, Tag, TagEnd};

use crate::workdir;

/// Inline node. HTML is never represented.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdInline {
    Text(String),
    SoftBreak,
    HardBreak,
    Code(String),
    Emphasis(Vec<MdInline>),
    Strong(Vec<MdInline>),
    Strikethrough(Vec<MdInline>),
    Link {
        href: String,
        children: Vec<MdInline>,
    },
    Image {
        src: String,
        alt: String,
    },
    /// Footnote marker such as `[^1]`. The label is the name inside the brackets.
    FootnoteRef(String),
}

/// One list item. `checked` is `- [ ]` or `- [x]`. `None` is a plain item.
/// `marker_at` is the byte of `[` in the source buffer when this item is a task.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MdListItem {
    pub checked: Option<bool>,
    pub marker_at: Option<usize>,
    pub blocks: Vec<MdBlock>,
}

/// GitHub alert kind. The type line is the title, not body text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdAlert {
    Note,
    Tip,
    Important,
    Warning,
    Caution,
}

impl MdAlert {
    /// Title shown for the type line.
    #[must_use]
    pub(crate) fn title(self) -> &'static str {
        match self {
            Self::Note => "Note",
            Self::Tip => "Tip",
            Self::Important => "Important",
            Self::Warning => "Warning",
            Self::Caution => "Caution",
        }
    }
}

/// Column alignment from a GFM table delimiter.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdAlign {
    None,
    Left,
    Center,
    Right,
}

/// Block node. HTML blocks are dropped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MdBlock {
    Heading {
        level: u8,
        children: Vec<MdInline>,
        /// 1-based line in the full source buffer (YAML front matter included).
        line: u32,
    },
    Paragraph(Vec<MdInline>),
    Quote(Vec<MdBlock>),
    /// A blockquote whose first line is one of the five alert type lines.
    Alert {
        kind: MdAlert,
        body: Vec<MdBlock>,
    },
    List {
        ordered: bool,
        items: Vec<MdListItem>,
    },
    Code {
        language: Option<String>,
        body: String,
    },
    Table {
        alignments: Vec<MdAlign>,
        header: Vec<Vec<MdInline>>,
        rows: Vec<Vec<Vec<MdInline>>>,
    },
    Rule,
    FrontMatter {
        body: String,
    },
    /// Footnote definition. Hoisted to the end of the document.
    FootnoteDef {
        label: String,
        children: Vec<MdBlock>,
    },
}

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
fn sanitize_md_image_src(raw: &str) -> Option<&str> {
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

/// GitHub-style heading slug (no duplicate suffix). Empty text becomes `section`.
#[must_use]
pub fn heading_slug(text: &str) -> String {
    let mut out = String::new();
    let mut pending_dash = false;
    for ch in text.chars().flat_map(char::to_lowercase) {
        if ch.is_alphanumeric() || ch == '_' {
            if pending_dash && !out.is_empty() {
                out.push('-');
            }
            pending_dash = false;
            out.push(ch);
        } else if ch.is_whitespace() || ch == '-' {
            pending_dash = true;
        }
    }
    if out.is_empty() {
        "section".into()
    } else {
        out
    }
}

/// `foo`, then `foo-1`, `foo-2`, … in document order.
pub fn unique_heading_slug(base: &str, seen: &mut HashMap<String, u32>) -> String {
    let count = seen.get(base).copied().unwrap_or(0);
    let slug = if count == 0 {
        base.to_string()
    } else {
        format!("{base}-{count}")
    };
    seen.insert(base.to_string(), count + 1);
    slug
}

/// Plain text of inlines (heading titles, image alt).
#[must_use]
pub fn inlines_plain(inlines: &[MdInline]) -> String {
    let mut out = String::new();
    write_plain(inlines, &mut out);
    out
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

/// Resolve a markdown image against the open file’s directory, then jail.
/// Leading `/` is worktree-root relative. In-tree `..` is allowed after jail.
/// Schemes (`http(s):`, `file:`, `data:`, …) yield `None`.
#[must_use]
pub fn resolve_md_image(workdir: &Path, file_rel: &Path, src: &str) -> Option<PathBuf> {
    let src = sanitize_md_image_src(src)?;
    if md_is_external_href(src) || md_href_scheme(src).is_some() {
        return None;
    }
    let joined = if src.starts_with('/') {
        PathBuf::from(src.trim_start_matches('/'))
    } else {
        match file_rel.parent() {
            Some(parent) if !parent.as_os_str().is_empty() => parent.join(src),
            _ => PathBuf::from(src),
        }
    };
    let normalized = normalize_md_rel(&joined)?;
    workdir::jail_abs(workdir, &normalized)
        .ok()
        .filter(|path| path.is_file())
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

fn code_span_from_src(src: &str, range: Range<usize>) -> &str {
    let raw = src.get(range).unwrap_or("");
    let bytes = raw.as_bytes();
    let mut start = 0;
    while start < bytes.len() && bytes[start] == b'`' {
        start += 1;
    }
    let mut end = bytes.len();
    while end > start && bytes[end - 1] == b'`' {
        end -= 1;
    }
    &raw[start..end]
}

/// Parse CommonMark plus GFM tables, strikethrough, task lists, and footnotes.
/// HTML events are omitted. Smart punctuation stays off.
/// Inline code keeps the characters between the backticks (including spaces).
/// A closed document-start `---` … `---` is YAML front matter, not Markdown.
/// A two-space child under a wider marker is nested before parse.
/// `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, and `[!CAUTION]` become alerts.
#[must_use]
pub fn parse_markdown(src: &str) -> Vec<MdBlock> {
    COPY_SPANS.with(|spans| spans.borrow_mut().clear());
    let bom = usize::from(src.starts_with('\u{feff}')) * 3;
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let mut blocks = Vec::new();
    let markdown = if let Some((interior, rest)) = split_yaml_front_matter(src) {
        blocks.push(MdBlock::FrontMatter {
            body: strip_one_edge_newline(interior).to_string(),
        });
        rest
    } else {
        src
    };
    let origin = src.len().saturating_sub(markdown.len());
    let adjusted = nest_two_space_children(markdown);
    let events: Vec<LocatedEvent<'_>> = Parser::new_ext(
        adjusted.src.as_ref(),
        Options::ENABLE_TABLES
            | Options::ENABLE_STRIKETHROUGH
            | Options::ENABLE_TASKLISTS
            | Options::ENABLE_FOOTNOTES,
    )
    .into_offset_iter()
    .map(|(event, range)| {
        let start = map_adjusted_offset(&adjusted.inserts, range.start);
        let end = map_adjusted_offset(&adjusted.inserts, range.end);
        LocatedEvent {
            event: match event {
                Event::Code(_) => {
                    Event::Code(code_span_from_src(markdown, start..end).to_string().into())
                }
                other => other,
            },
            start,
            end,
        }
    })
    .collect();
    blocks.extend(parse_blocks(&events, src, origin, bom));
    promote_alerts(&mut blocks);
    hoist_footnotes(&mut blocks);
    blocks
}

/// 1-based heading lines for Index / scroll-sync. Skips `line == 0`.
/// Wired in md-v3 S3/S5.
#[must_use]
#[allow(dead_code)]
pub fn outline_heading_lines(blocks: &[MdBlock]) -> Vec<u32> {
    let mut lines = Vec::new();
    collect_heading_lines(blocks, &mut lines);
    lines
}

#[allow(dead_code)]
fn collect_heading_lines(blocks: &[MdBlock], lines: &mut Vec<u32>) {
    for block in blocks {
        match block {
            MdBlock::Heading { line, .. } if *line > 0 => lines.push(*line),
            MdBlock::Quote(inner) | MdBlock::Alert { body: inner, .. } => {
                collect_heading_lines(inner, lines);
            }
            MdBlock::List { items, .. } => {
                for item in items {
                    collect_heading_lines(&item.blocks, lines);
                }
            }
            MdBlock::FootnoteDef { children, .. } => collect_heading_lines(children, lines),
            _ => {}
        }
    }
}

/// 1-based source line of `byte` in `src` (clamped).
#[must_use]
fn source_line(src: &str, byte: usize) -> u32 {
    let prefix = src.get(..byte.min(src.len())).unwrap_or("");
    let n = prefix.bytes().filter(|&b| b == b'\n').count();
    u32::try_from(n + 1).unwrap_or(u32::MAX)
}

struct LocatedEvent<'a> {
    event: Event<'a>,
    start: usize,
    end: usize,
}

thread_local! {
    static COPY_SPANS: std::cell::RefCell<Vec<(usize, usize)>> =
        std::cell::RefCell::new(Vec::new());
}

/// Source span for the next heading or paragraph, in document order.
/// The preview consumes one span each time it builds that block's label.
#[must_use]
pub fn take_markdown_copy_span() -> Option<(usize, usize)> {
    COPY_SPANS.with(|spans| {
        let mut spans = spans.borrow_mut();
        if spans.is_empty() {
            None
        } else {
            Some(spans.remove(0))
        }
    })
}

fn note_copy_span(start: usize, end: usize) {
    if end > start {
        COPY_SPANS.with(|spans| spans.borrow_mut().push((start, end)));
    }
}

/// Closed line-1 `---` … `---` (optional BOM). Unclosed or mid-document `---` is not YAML.
#[must_use]
pub fn split_yaml_front_matter(src: &str) -> Option<(&str, &str)> {
    let src = src.strip_prefix('\u{feff}').unwrap_or(src);
    let after_open = strip_fm_open(src)?;
    split_fm_close(after_open)
}

fn strip_fm_open(src: &str) -> Option<&str> {
    let rest = src.strip_prefix("---")?;
    if rest.starts_with('\n') {
        Some(&rest[1..])
    } else if rest.starts_with("\r\n") {
        Some(&rest[2..])
    } else {
        None
    }
}

fn split_fm_close(src: &str) -> Option<(&str, &str)> {
    let mut idx = 0usize;
    for line in src.split_inclusive('\n') {
        let without_nl = line.strip_suffix('\n').unwrap_or(line);
        let content = without_nl.strip_suffix('\r').unwrap_or(without_nl);
        if content == "---" {
            return Some((&src[..idx], &src[idx + line.len()..]));
        }
        idx += line.len();
    }
    None
}

fn strip_one_edge_newline(s: &str) -> &str {
    let s = s
        .strip_prefix("\r\n")
        .or_else(|| s.strip_prefix('\n'))
        .unwrap_or(s);
    s.strip_suffix("\r\n")
        .or_else(|| s.strip_suffix('\n'))
        .unwrap_or(s)
}

fn parse_blocks(events: &[LocatedEvent<'_>], src: &str, origin: usize, bom: usize) -> Vec<MdBlock> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i].event {
            Event::Start(Tag::Heading { level, .. }) => {
                let end = find_end(events, i);
                let line = source_line(src, origin.saturating_add(events[i].start));
                note_copy_span(
                    origin.saturating_add(events[i].start),
                    origin.saturating_add(events[end].end),
                );
                out.push(MdBlock::Heading {
                    level: heading_level(*level),
                    children: parse_inlines(&events[i + 1..end]),
                    line,
                });
                i = end + 1;
            }
            Event::Start(Tag::Paragraph) => {
                let end = find_end(events, i);
                note_copy_span(
                    origin.saturating_add(events[i].start),
                    origin.saturating_add(events[end].end),
                );
                out.push(MdBlock::Paragraph(parse_inlines(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::BlockQuote) => {
                let end = find_end(events, i);
                out.push(MdBlock::Quote(parse_blocks(
                    &events[i + 1..end],
                    src,
                    origin,
                    bom,
                )));
                i = end + 1;
            }
            Event::Start(Tag::List(start)) => {
                let end = find_end(events, i);
                out.push(MdBlock::List {
                    ordered: start.is_some(),
                    items: parse_list_items(&events[i + 1..end], src, origin, bom),
                });
                i = end + 1;
            }
            Event::Start(Tag::FootnoteDefinition(label)) => {
                let end = find_end(events, i);
                out.push(MdBlock::FootnoteDef {
                    label: label.to_string(),
                    children: parse_blocks(&events[i + 1..end], src, origin, bom),
                });
                i = end + 1;
            }
            Event::Start(Tag::CodeBlock(kind)) => {
                let end = find_end(events, i);
                out.push(MdBlock::Code {
                    language: fence_language(kind),
                    body: collect_text(&events[i + 1..end]),
                });
                i = end + 1;
            }
            Event::Start(Tag::Table(alignments)) => {
                let end = find_end(events, i);
                out.push(parse_table(&events[i + 1..end], alignments));
                i = end + 1;
            }
            Event::Start(Tag::HtmlBlock) | Event::Start(Tag::MetadataBlock(_)) => {
                i = find_end(events, i) + 1;
            }
            Event::Rule => {
                out.push(MdBlock::Rule);
                i += 1;
            }
            Event::Html(_) => i += 1,
            Event::End(_) => i += 1,
            _ => {
                let from = i;
                while i < events.len() && is_loose_inline(&events[i].event) {
                    i += 1;
                }
                if i == from {
                    i += 1;
                    continue;
                }
                let children = parse_inlines(&events[from..i]);
                if !children.is_empty() {
                    let start = origin.saturating_add(events[from].start);
                    let end = origin.saturating_add(events[i - 1].end);
                    note_copy_span(start, end);
                    out.push(MdBlock::Paragraph(children));
                }
            }
        }
    }
    out
}

fn is_loose_inline(event: &Event<'_>) -> bool {
    matches!(
        event,
        Event::Text(_)
            | Event::Code(_)
            | Event::SoftBreak
            | Event::HardBreak
            | Event::InlineHtml(_)
            | Event::FootnoteReference(_)
            | Event::Start(
                Tag::Emphasis
                    | Tag::Strong
                    | Tag::Strikethrough
                    | Tag::Link { .. }
                    | Tag::Image { .. }
            )
            | Event::End(
                TagEnd::Emphasis
                    | TagEnd::Strong
                    | TagEnd::Strikethrough
                    | TagEnd::Link
                    | TagEnd::Image
            )
    )
}

fn parse_table(events: &[LocatedEvent<'_>], alignments: &[Alignment]) -> MdBlock {
    let alignments = alignments.iter().copied().map(md_align).collect();
    let mut header = Vec::new();
    let mut rows = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i].event {
            Event::Start(Tag::TableHead) => {
                let end = find_end(events, i);
                header = parse_table_cells(&events[i + 1..end]);
                i = end + 1;
            }
            Event::Start(Tag::TableRow) => {
                let end = find_end(events, i);
                rows.push(parse_table_cells(&events[i + 1..end]));
                i = end + 1;
            }
            _ => i += 1,
        }
    }
    MdBlock::Table {
        alignments,
        header,
        rows,
    }
}

fn parse_table_cells(events: &[LocatedEvent<'_>]) -> Vec<Vec<MdInline>> {
    let mut cells = Vec::new();
    let mut i = 0;
    while i < events.len() {
        if matches!(&events[i].event, Event::Start(Tag::TableCell)) {
            let end = find_end(events, i);
            cells.push(parse_inlines(&events[i + 1..end]));
            i = end + 1;
        } else {
            i += 1;
        }
    }
    cells
}

fn md_align(alignment: Alignment) -> MdAlign {
    match alignment {
        Alignment::None => MdAlign::None,
        Alignment::Left => MdAlign::Left,
        Alignment::Center => MdAlign::Center,
        Alignment::Right => MdAlign::Right,
    }
}

fn parse_list_items(
    events: &[LocatedEvent<'_>],
    src: &str,
    origin: usize,
    bom: usize,
) -> Vec<MdListItem> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < events.len() {
        if matches!(&events[i].event, Event::Start(Tag::Item)) {
            let end = find_end(events, i);
            let inner = &events[i + 1..end];
            let marker = task_marker(inner, src, origin, bom);
            items.push(MdListItem {
                checked: marker.map(|(checked, _)| checked),
                marker_at: marker.map(|(_, at)| at),
                blocks: parse_blocks(inner, src, origin, bom),
            });
            i = end + 1;
        } else {
            i += 1;
        }
    }
    items
}

/// The task marker is the first event, or the first event of a loose paragraph.
/// A marker deeper in the item belongs to a nested list.
/// The byte is `[` in the source buffer, including a leading BOM.
fn task_marker(
    events: &[LocatedEvent<'_>],
    src: &str,
    origin: usize,
    bom: usize,
) -> Option<(bool, usize)> {
    let located = match events.first().map(|located| &located.event) {
        Some(Event::TaskListMarker(_)) => events.first(),
        Some(Event::Start(Tag::Paragraph)) => events
            .get(1)
            .filter(|located| matches!(located.event, Event::TaskListMarker(_))),
        _ => None,
    }?;
    let Event::TaskListMarker(checked) = &located.event else {
        return None;
    };
    let start = origin.saturating_add(located.start);
    let end = origin.saturating_add(located.end).min(src.len());
    let rel = src.get(start..end)?.find('[')?;
    Some((*checked, bom + start + rel))
}

fn parse_inlines(events: &[LocatedEvent<'_>]) -> Vec<MdInline> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i].event {
            Event::Text(text) => {
                out.push(MdInline::Text(text.to_string()));
                i += 1;
            }
            Event::Code(code) => {
                out.push(MdInline::Code(code.to_string()));
                i += 1;
            }
            Event::SoftBreak => {
                out.push(MdInline::SoftBreak);
                i += 1;
            }
            Event::HardBreak => {
                out.push(MdInline::HardBreak);
                i += 1;
            }
            Event::FootnoteReference(name) => {
                out.push(MdInline::FootnoteRef(name.to_string()));
                i += 1;
            }
            Event::Start(Tag::Emphasis) => {
                let end = find_end(events, i);
                out.push(MdInline::Emphasis(parse_inlines(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::Strong) => {
                let end = find_end(events, i);
                out.push(MdInline::Strong(parse_inlines(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::Strikethrough) => {
                let end = find_end(events, i);
                out.push(MdInline::Strikethrough(parse_inlines(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::Link { dest_url, .. }) => {
                let end = find_end(events, i);
                let children = parse_inlines(&events[i + 1..end]);
                if let Some(href) = sanitize_md_ref(dest_url) {
                    out.push(MdInline::Link {
                        href: href.to_string(),
                        children,
                    });
                } else {
                    out.extend(children);
                }
                i = end + 1;
            }
            Event::Start(Tag::Image { dest_url, .. }) => {
                let end = find_end(events, i);
                let alt = inlines_plain(&parse_inlines(&events[i + 1..end]));
                if let Some(src) = sanitize_md_image_src(dest_url) {
                    out.push(MdInline::Image {
                        src: src.to_string(),
                        alt,
                    });
                }
                i = end + 1;
            }
            Event::Html(_) | Event::InlineHtml(_) => i += 1,
            _ => i += 1,
        }
    }
    out
}

fn find_end(events: &[LocatedEvent<'_>], start: usize) -> usize {
    let mut depth = 0usize;
    for (i, located) in events.iter().enumerate().skip(start) {
        match &located.event {
            Event::Start(_) => depth += 1,
            Event::End(_) => {
                depth = depth.saturating_sub(1);
                if depth == 0 {
                    return i;
                }
            }
            _ => {}
        }
    }
    events.len().saturating_sub(1)
}

fn heading_level(level: HeadingLevel) -> u8 {
    level as u8
}

fn fence_language(kind: &CodeBlockKind<'_>) -> Option<String> {
    match kind {
        CodeBlockKind::Indented => None,
        CodeBlockKind::Fenced(info) => {
            let lang = info.split_whitespace().next().unwrap_or("");
            if lang.is_empty() {
                None
            } else {
                Some(lang.to_string())
            }
        }
    }
}

fn collect_text(events: &[LocatedEvent<'_>]) -> String {
    let mut body = String::new();
    for located in events {
        if let Event::Text(text) = &located.event {
            body.push_str(text);
        }
    }
    body
}

/// Same widget tree: text may change, but block kind, heading level, list shape,
/// table size, code language, and image placement may not.
#[must_use]
pub(crate) fn md_blocks_same_shape(prev: &[MdBlock], next: &[MdBlock]) -> bool {
    prev.len() == next.len()
        && prev
            .iter()
            .zip(next)
            .all(|(a, b)| md_block_same_shape(a, b))
}

fn md_block_same_shape(prev: &MdBlock, next: &MdBlock) -> bool {
    match (prev, next) {
        (
            MdBlock::Heading {
                level: left,
                children: left_in,
                ..
            },
            MdBlock::Heading {
                level: right,
                children: right_in,
                ..
            },
        ) => left == right && md_inlines_same_shape(left_in, right_in),
        (MdBlock::Paragraph(left), MdBlock::Paragraph(right)) => md_inlines_same_shape(left, right),
        (MdBlock::Quote(left), MdBlock::Quote(right)) => md_blocks_same_shape(left, right),
        (
            MdBlock::Alert {
                kind: left_kind,
                body: left_body,
            },
            MdBlock::Alert {
                kind: right_kind,
                body: right_body,
            },
        ) => left_kind == right_kind && md_blocks_same_shape(left_body, right_body),
        (
            MdBlock::List {
                ordered: left_ordered,
                items: left_items,
            },
            MdBlock::List {
                ordered: right_ordered,
                items: right_items,
            },
        ) => {
            left_ordered == right_ordered
                && left_items.len() == right_items.len()
                && left_items.iter().zip(right_items).all(|(left, right)| {
                    left.checked == right.checked
                        && md_blocks_same_shape(&left.blocks, &right.blocks)
                })
        }
        (
            MdBlock::Code { language: left, .. },
            MdBlock::Code {
                language: right, ..
            },
        ) => left == right,
        (
            MdBlock::Table {
                alignments: left_align,
                header: left_header,
                rows: left_rows,
            },
            MdBlock::Table {
                alignments: right_align,
                header: right_header,
                rows: right_rows,
            },
        ) => {
            left_align == right_align
                && left_header.len() == right_header.len()
                && left_rows.len() == right_rows.len()
                && left_header
                    .iter()
                    .zip(right_header)
                    .all(|(left, right)| md_inlines_same_shape(left, right))
                && left_rows.iter().zip(right_rows).all(|(left, right)| {
                    left.len() == right.len()
                        && left
                            .iter()
                            .zip(right)
                            .all(|(left, right)| md_inlines_same_shape(left, right))
                })
        }
        (MdBlock::Rule, MdBlock::Rule)
        | (MdBlock::FrontMatter { .. }, MdBlock::FrontMatter { .. }) => true,
        (
            MdBlock::FootnoteDef {
                label: left_label,
                children: left_children,
            },
            MdBlock::FootnoteDef {
                label: right_label,
                children: right_children,
            },
        ) => left_label == right_label && md_blocks_same_shape(left_children, right_children),
        _ => false,
    }
}

/// Top-level images become pictures. Other inlines stay one label.
fn md_inlines_same_shape(prev: &[MdInline], next: &[MdInline]) -> bool {
    fn slots(nodes: &[MdInline]) -> Vec<bool> {
        let mut out = Vec::new();
        let mut flow = false;
        for node in nodes {
            if matches!(node, MdInline::Image { .. }) {
                out.push(true);
                flow = false;
            } else if !flow {
                out.push(false);
                flow = true;
            }
        }
        out
    }
    slots(prev) == slots(next)
}

fn write_plain(inlines: &[MdInline], out: &mut String) {
    for inline in inlines {
        match inline {
            MdInline::Text(text) | MdInline::Code(text) => out.push_str(text),
            MdInline::SoftBreak | MdInline::HardBreak => out.push(' '),
            MdInline::Emphasis(children)
            | MdInline::Strong(children)
            | MdInline::Strikethrough(children) => {
                write_plain(children, out);
            }
            MdInline::Link { children, .. } => write_plain(children, out),
            MdInline::Image { alt, .. } => out.push_str(alt),
            MdInline::FootnoteRef(label) => out.push_str(label),
        }
    }
}

struct Adjusted<'a> {
    src: Cow<'a, str>,
    /// Spaces inserted into the parse string, as `(offset in that string, count)`.
    inserts: Vec<(usize, usize)>,
}

fn map_adjusted_offset(inserts: &[(usize, usize)], new_off: usize) -> usize {
    let mut shift = 0usize;
    for &(at, count) in inserts {
        if at < new_off {
            shift += count;
        } else {
            break;
        }
    }
    new_off.saturating_sub(shift)
}

struct OpenList {
    marker_col: usize,
    cm_content: usize,
    pad: usize,
}

/// Indent a list marker that sits two columns under its parent when that is
/// not enough for the stock parser (a wide marker such as `10.`).
/// Offsets are mapped back so copy spans still name the original source.
fn nest_two_space_children(src: &str) -> Adjusted<'_> {
    let mut out: Option<String> = None;
    let mut inserts = Vec::new();
    let mut consumed = 0usize;
    let mut new_len = 0usize;
    let mut stack: Vec<OpenList> = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    for line in src.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        let pad = if fence.is_some() || body.as_bytes().contains(&b'\t') {
            0
        } else {
            line_pad(body, &mut stack)
        };
        if let Some((open_ch, open_len)) = fence {
            if let Some((ch, len)) = fence_mark(body) {
                if ch == open_ch && len >= open_len && fence_info(body, len).is_empty() {
                    fence = None;
                }
            }
        } else if pad == 0 {
            if let Some((ch, len)) = fence_mark(body) {
                fence = Some((ch, len));
            }
        }
        if pad == 0 && out.is_none() {
            consumed += line.len();
            new_len += line.len();
            continue;
        }
        let buf = out.get_or_insert_with(|| src[..consumed].to_string());
        if pad > 0 {
            inserts.push((new_len, pad));
            buf.push_str(&" ".repeat(pad));
            new_len += pad;
        }
        buf.push_str(line);
        new_len += line.len();
        consumed += line.len();
    }
    match out {
        Some(src) => Adjusted {
            src: Cow::Owned(src),
            inserts,
        },
        None => Adjusted {
            src: Cow::Borrowed(src),
            inserts,
        },
    }
}

fn line_pad(body: &str, stack: &mut Vec<OpenList>) -> usize {
    if body.is_empty() {
        return 0;
    }
    let col = body.bytes().take_while(|byte| *byte == b' ').count();
    while stack.last().is_some_and(|top| col <= top.marker_col) {
        stack.pop();
    }
    if let Some((marker_col, cm_content)) = list_marker(body) {
        let parent_pad = stack.last().map(|top| top.pad).unwrap_or(0);
        let extra = stack.last().map_or(0, |parent| {
            if marker_col == parent.marker_col + 2 {
                let out_col = marker_col + parent.pad;
                let parent_out = parent.cm_content + parent.pad;
                parent_out.saturating_sub(out_col)
            } else {
                0
            }
        });
        let pad = parent_pad + extra;
        stack.push(OpenList {
            marker_col,
            cm_content,
            pad,
        });
        pad
    } else {
        stack.last().map(|top| top.pad).unwrap_or(0)
    }
}

fn list_marker(body: &str) -> Option<(usize, usize)> {
    let col = body.bytes().take_while(|byte| *byte == b' ').count();
    let rest = &body[col..];
    let (marker_len, extra) = marker_tail(rest)?;
    Some((col, col + marker_len + 1 + extra))
}

fn marker_tail(rest: &str) -> Option<(usize, usize)> {
    let bytes = rest.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let marker_len = if matches!(bytes[0], b'-' | b'+' | b'*') {
        1
    } else if bytes[0].is_ascii_digit() {
        let mut i = 0;
        while i < bytes.len() && i < 9 && bytes[i].is_ascii_digit() {
            i += 1;
        }
        if i == 0 || i >= bytes.len() || !matches!(bytes[i], b'.' | b')') {
            return None;
        }
        i + 1
    } else {
        return None;
    };
    let after = &rest[marker_len..];
    if after.is_empty() {
        return Some((marker_len, 0));
    }
    if !after.starts_with(' ') {
        return None;
    }
    let spaces = after.bytes().take_while(|byte| *byte == b' ').count();
    let extra = if (1..=4).contains(&spaces) {
        spaces - 1
    } else {
        0
    };
    Some((marker_len, extra))
}

fn fence_mark(body: &str) -> Option<(u8, usize)> {
    let col = body.bytes().take_while(|byte| *byte == b' ').count();
    if col >= 4 {
        return None;
    }
    let rest = &body[col..];
    let bytes = rest.as_bytes();
    if bytes.len() < 3 {
        return None;
    }
    let ch = bytes[0];
    if ch != b'`' && ch != b'~' {
        return None;
    }
    let len = bytes.iter().take_while(|byte| **byte == ch).count();
    if len < 3 {
        return None;
    }
    if ch == b'`' && rest[len..].contains('`') {
        return None;
    }
    Some((ch, len))
}

fn fence_info(body: &str, len: usize) -> &str {
    let col = body.bytes().take_while(|byte| *byte == b' ').count();
    body[col + len..].trim()
}

fn promote_alerts(blocks: &mut [MdBlock]) {
    for block in blocks.iter_mut() {
        promote_alert_one(block);
    }
}

fn promote_alert_one(block: &mut MdBlock) {
    match block {
        MdBlock::Quote(inner) => {
            let mut owned = std::mem::take(inner);
            promote_alerts(&mut owned);
            match take_alert(owned) {
                Ok((kind, body)) => *block = MdBlock::Alert { kind, body },
                Err(owned) => *block = MdBlock::Quote(owned),
            }
        }
        MdBlock::Alert { body, .. } => promote_alerts(body),
        MdBlock::List { items, .. } => {
            for item in items {
                promote_alerts(&mut item.blocks);
            }
        }
        MdBlock::FootnoteDef { children, .. } => promote_alerts(children),
        MdBlock::Heading { .. }
        | MdBlock::Paragraph(_)
        | MdBlock::Code { .. }
        | MdBlock::Table { .. }
        | MdBlock::Rule
        | MdBlock::FrontMatter { .. } => {}
    }
}

fn take_alert(mut blocks: Vec<MdBlock>) -> Result<(MdAlert, Vec<MdBlock>), Vec<MdBlock>> {
    let split = match blocks.first() {
        Some(MdBlock::Paragraph(inlines)) => split_alert_inlines(inlines),
        _ => None,
    };
    let Some((kind, rest)) = split else {
        return Err(blocks);
    };
    let mut body = Vec::new();
    if !rest.is_empty() {
        body.push(MdBlock::Paragraph(rest));
    }
    body.extend(blocks.drain(1..));
    Ok((kind, body))
}

fn split_alert_inlines(inlines: &[MdInline]) -> Option<(MdAlert, Vec<MdInline>)> {
    let mut acc = String::new();
    let mut i = 0;
    while i < inlines.len() {
        match &inlines[i] {
            MdInline::Text(text) => {
                acc.push_str(text);
                i += 1;
                if md_alert_kind(&acc).is_some() {
                    break;
                }
                if acc.len() > 12 {
                    return None;
                }
            }
            _ => return None,
        }
    }
    let kind = md_alert_kind(&acc)?;
    if i < inlines.len() {
        if !matches!(inlines[i], MdInline::SoftBreak) {
            return None;
        }
        i += 1;
    }
    Some((kind, inlines[i..].to_vec()))
}

fn md_alert_kind(text: &str) -> Option<MdAlert> {
    match text {
        "[!NOTE]" => Some(MdAlert::Note),
        "[!TIP]" => Some(MdAlert::Tip),
        "[!IMPORTANT]" => Some(MdAlert::Important),
        "[!WARNING]" => Some(MdAlert::Warning),
        "[!CAUTION]" => Some(MdAlert::Caution),
        _ => None,
    }
}

fn hoist_footnotes(blocks: &mut Vec<MdBlock>) {
    let mut notes = Vec::new();
    let mut i = 0;
    while i < blocks.len() {
        if matches!(blocks[i], MdBlock::FootnoteDef { .. }) {
            notes.push(blocks.remove(i));
        } else {
            i += 1;
        }
    }
    blocks.extend(notes);
}

#[cfg(test)]
#[path = "../preview/markdown_tests.rs"]
mod tests;
