//! GTK-free CommonMark IR for the Repository markdown preview.
//! GFM pipe tables and strikethrough use `ENABLE_TABLES` and `ENABLE_STRIKETHROUGH`.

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
    },
    Paragraph(Vec<MdInline>),
    Quote(Vec<MdBlock>),
    List {
        ordered: bool,
        items: Vec<Vec<MdBlock>>,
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

/// Keep relative (and other non-script) refs. Empty, `javascript:`, and `data:` drop.
#[must_use]
pub fn sanitize_md_ref(raw: &str) -> Option<&str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("javascript:")
        || lower.starts_with("data:")
        || lower.starts_with("blob:")
        || lower.starts_with("vbscript:")
    {
        return None;
    }
    Some(trimmed)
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
/// `http(s):`, absolute paths, `..`, and `.git` yield `None`.
#[must_use]
pub fn resolve_md_image(workdir: &Path, file_rel: &Path, src: &str) -> Option<PathBuf> {
    let src = sanitize_md_ref(src)?;
    let lower = src.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        return None;
    }
    let src_path = Path::new(src);
    if src_path.is_absolute() {
        return None;
    }
    if src_path.components().any(|c| {
        matches!(
            c,
            Component::ParentDir | Component::Prefix(_) | Component::RootDir
        ) || matches!(c, Component::Normal(name) if name == ".git")
    }) {
        return None;
    }
    let rel = match file_rel.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent.join(src_path),
        _ => PathBuf::from(src),
    };
    workdir::jail_abs(workdir, &rel)
        .ok()
        .filter(|path| path.is_file())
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

/// Parse CommonMark plus GFM pipe tables. HTML events are omitted.
/// Inline code keeps the characters between the backticks (including spaces).
/// A closed document-start `---` … `---` is YAML front matter, not Markdown.
#[must_use]
pub fn parse_markdown(src: &str) -> Vec<MdBlock> {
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
    let events: Vec<Event<'_>> = Parser::new_ext(
        markdown,
        Options::ENABLE_TABLES | Options::ENABLE_STRIKETHROUGH,
    )
    .into_offset_iter()
    .map(|(event, range)| match event {
        Event::Code(_) => Event::Code(code_span_from_src(markdown, range).to_string().into()),
        other => other,
    })
    .collect();
    blocks.extend(parse_blocks(&events));
    blocks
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

fn parse_blocks(events: &[Event<'_>]) -> Vec<MdBlock> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
            Event::Start(Tag::Heading { level, .. }) => {
                let end = find_end(events, i);
                out.push(MdBlock::Heading {
                    level: heading_level(*level),
                    children: parse_inlines(&events[i + 1..end]),
                });
                i = end + 1;
            }
            Event::Start(Tag::Paragraph) => {
                let end = find_end(events, i);
                out.push(MdBlock::Paragraph(parse_inlines(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::BlockQuote) => {
                let end = find_end(events, i);
                out.push(MdBlock::Quote(parse_blocks(&events[i + 1..end])));
                i = end + 1;
            }
            Event::Start(Tag::List(start)) => {
                let end = find_end(events, i);
                out.push(MdBlock::List {
                    ordered: start.is_some(),
                    items: parse_list_items(&events[i + 1..end]),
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
            Event::Start(Tag::HtmlBlock)
            | Event::Start(Tag::MetadataBlock(_))
            | Event::Start(Tag::FootnoteDefinition(_)) => {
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
                while i < events.len() && is_loose_inline(&events[i]) {
                    i += 1;
                }
                if i == from {
                    i += 1;
                    continue;
                }
                let children = parse_inlines(&events[from..i]);
                if !children.is_empty() {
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

fn parse_table(events: &[Event<'_>], alignments: &[Alignment]) -> MdBlock {
    let alignments = alignments.iter().copied().map(md_align).collect();
    let mut header = Vec::new();
    let mut rows = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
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

fn parse_table_cells(events: &[Event<'_>]) -> Vec<Vec<MdInline>> {
    let mut cells = Vec::new();
    let mut i = 0;
    while i < events.len() {
        if matches!(&events[i], Event::Start(Tag::TableCell)) {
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

fn parse_list_items(events: &[Event<'_>]) -> Vec<Vec<MdBlock>> {
    let mut items = Vec::new();
    let mut i = 0;
    while i < events.len() {
        if matches!(&events[i], Event::Start(Tag::Item)) {
            let end = find_end(events, i);
            items.push(parse_blocks(&events[i + 1..end]));
            i = end + 1;
        } else {
            i += 1;
        }
    }
    items
}

fn parse_inlines(events: &[Event<'_>]) -> Vec<MdInline> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < events.len() {
        match &events[i] {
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
                if let Some(src) = sanitize_md_ref(dest_url) {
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

fn find_end(events: &[Event<'_>], start: usize) -> usize {
    let mut depth = 0usize;
    for (i, event) in events.iter().enumerate().skip(start) {
        match event {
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

fn collect_text(events: &[Event<'_>]) -> String {
    let mut body = String::new();
    for event in events {
        if let Event::Text(text) = event {
            body.push_str(text);
        }
    }
    body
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
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn texts(blocks: &[MdBlock]) -> String {
        let mut out = String::new();
        for block in blocks {
            match block {
                MdBlock::Heading { children, .. } | MdBlock::Paragraph(children) => {
                    write_plain(children, &mut out);
                    out.push('\n');
                }
                MdBlock::Quote(inner) => out.push_str(&texts(inner)),
                MdBlock::List { items, .. } => {
                    for item in items {
                        out.push_str(&texts(item));
                    }
                }
                MdBlock::Code { body, .. } => out.push_str(body),
                MdBlock::Table { header, rows, .. } => {
                    for cell in header {
                        write_plain(cell, &mut out);
                    }
                    for row in rows {
                        for cell in row {
                            write_plain(cell, &mut out);
                        }
                    }
                }
                MdBlock::Rule | MdBlock::FrontMatter { .. } => {}
            }
        }
        out
    }

    #[test]
    fn t1_is_markdown_path() {
        assert!(is_markdown_path(Path::new("README.md")));
        assert!(is_markdown_path(Path::new("docs/a.markdown")));
        assert!(is_markdown_path(Path::new("note.mdown")));
        assert!(is_markdown_path(Path::new("ReadMe.MD")));
        assert!(!is_markdown_path(Path::new("src/main.rs")));
        assert!(!is_markdown_path(Path::new("notes.txt")));
        assert!(!is_markdown_path(Path::new("app.mdx")));
        assert!(!is_markdown_path(Path::new("LICENSE")));
    }

    #[test]
    fn t2_parse_atx_headings_and_paragraph() {
        let src = "# H1\n## H2\n### H3\n#### H4\n##### H5\n###### H6\n\nA paragraph.\n";
        let blocks = parse_markdown(src);
        let mut levels = Vec::new();
        for block in &blocks {
            if let MdBlock::Heading { level, children } = block {
                levels.push(*level);
                assert!(!children.is_empty());
            }
        }
        assert_eq!(levels, vec![1, 2, 3, 4, 5, 6]);
        assert!(blocks.iter().any(|block| matches!(
            block,
            MdBlock::Paragraph(children) if children.iter().any(|n| matches!(n, MdInline::Text(t) if t.contains("paragraph")))
        )));
    }

    #[test]
    fn t3_emphasis_strong_inline_code() {
        let blocks = parse_markdown("hello *em* **strong** `code`\n");
        let MdBlock::Paragraph(children) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(children.iter().any(|n| matches!(n, MdInline::Emphasis(_))));
        assert!(children.iter().any(|n| matches!(n, MdInline::Strong(_))));
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Code(c) if c == "code")));
    }

    #[test]
    fn t32_inline_code_keeps_internal_spaces() {
        let blocks = parse_markdown("`a b`\n");
        let MdBlock::Paragraph(children) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Code(c) if c == "a b")));
        let tight = parse_markdown("`no-space`\n");
        let MdBlock::Paragraph(children) = &tight[0] else {
            panic!("tight");
        };
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Code(c) if c == "no-space")));
        let spaced = parse_markdown("` width-spacing `\n");
        let MdBlock::Paragraph(children) = &spaced[0] else {
            panic!("spaced");
        };
        assert!(
            children
                .iter()
                .any(|n| matches!(n, MdInline::Code(c) if c == " width-spacing ")),
            "edge spaces between backticks must stay in the IR: {children:?}"
        );
    }

    #[test]
    fn t4_fenced_code_keeps_language_and_body() {
        let blocks = parse_markdown("```rust\nfn x() {}\n```\n");
        assert!(blocks.iter().any(|block| matches!(
            block,
            MdBlock::Code { language, body }
                if language.as_deref() == Some("rust") && body.contains("fn x()")
        )));
    }

    #[test]
    fn t5_unordered_list_and_blockquote() {
        let blocks = parse_markdown("- one\n- two\n\n> quote me\n");
        let list = blocks.iter().find_map(|block| match block {
            MdBlock::List { ordered, items } => Some((*ordered, items.len())),
            _ => None,
        });
        assert_eq!(list, Some((false, 2)));
        assert!(blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Quote(_))));
        let dump = texts(&blocks);
        assert!(dump.contains("one"));
        assert!(dump.contains("two"));
        assert!(dump.contains("quote me"));
    }

    #[test]
    fn t6_html_is_dropped_from_ir() {
        let blocks = parse_markdown(
            "<script>alert(1)</script>\n\nHello <span>x</span> there.\n\n<div>\nhidden\n</div>\n",
        );
        let dump = texts(&blocks);
        assert!(!dump.contains("<script>"));
        assert!(!dump.contains("<span>"));
        assert!(!dump.contains("<div>"));
        assert!(!dump.contains("alert(1)"));
        assert!(!dump.contains("hidden"));
        assert!(dump.contains("Hello"));
        assert!(dump.contains('x'));
        assert!(dump.contains("there"));
        fn has_html_tag(inlines: &[MdInline]) -> bool {
            inlines.iter().any(|n| match n {
                MdInline::Text(t) | MdInline::Code(t) => {
                    t.contains('<')
                        && (t.contains("script") || t.contains("span") || t.contains("div"))
                }
                MdInline::Emphasis(c)
                | MdInline::Strong(c)
                | MdInline::Strikethrough(c)
                | MdInline::Link { children: c, .. } => has_html_tag(c),
                MdInline::Image { alt, .. } => alt.contains('<'),
                _ => false,
            })
        }
        for block in &blocks {
            match block {
                MdBlock::Heading { children, .. } | MdBlock::Paragraph(children) => {
                    assert!(!has_html_tag(children));
                }
                MdBlock::Table { header, rows, .. } => {
                    for cell in header.iter().chain(rows.iter().flatten()) {
                        assert!(!has_html_tag(cell));
                    }
                }
                _ => {}
            }
        }
    }

    #[test]
    fn t7_sanitize_rejects_script_data_empty_keeps_relative() {
        assert!(sanitize_md_ref("javascript:alert(1)").is_none());
        assert!(sanitize_md_ref("JAVASCRIPT:foo").is_none());
        assert!(sanitize_md_ref("data:text/html,x").is_none());
        assert!(sanitize_md_ref("").is_none());
        assert!(sanitize_md_ref("   ").is_none());
        assert_eq!(sanitize_md_ref("./a.png"), Some("./a.png"));
        let blocks =
            parse_markdown("[x](javascript:alert(1)) ![y](data:image/png,aa) ![ok](./a.png)\n");
        let MdBlock::Paragraph(children) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Text(t) if t == "x")));
        assert!(!children.iter().any(|n| matches!(n, MdInline::Link { .. })));
        assert!(!children
            .iter()
            .any(|n| matches!(n, MdInline::Image { src, .. } if src.starts_with("data:"))));
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Image { src, .. } if src == "./a.png")));
        assert!(sanitize_md_ref("blob:foo").is_none());
        assert!(sanitize_md_ref("vbscript:x").is_none());
    }

    #[test]
    fn t35_heading_slug_is_github_style() {
        assert_eq!(heading_slug("Hello World"), "hello-world");
        assert_eq!(heading_slug("Foo, bar!"), "foo-bar");
        assert_eq!(heading_slug("  spaced  out  "), "spaced-out");
        assert_eq!(heading_slug(""), "section");
        assert_eq!(heading_slug("***"), "section");
        assert_eq!(heading_slug("C++"), "c");
        assert_eq!(heading_slug("under_score"), "under_score");
        let mut seen = HashMap::new();
        assert_eq!(unique_heading_slug("foo", &mut seen), "foo");
        assert_eq!(unique_heading_slug("foo", &mut seen), "foo-1");
        assert_eq!(unique_heading_slug("bar", &mut seen), "bar");
        assert_eq!(unique_heading_slug("foo", &mut seen), "foo-2");
    }

    #[test]
    fn t36_classify_fragment_and_external_links() {
        assert_eq!(
            classify_md_link("#Hello-World", None, None),
            MdLinkTarget::Fragment("Hello-World".into())
        );
        assert_eq!(
            classify_md_link("#foo%20bar", None, None),
            MdLinkTarget::Fragment("foo bar".into())
        );
        assert!(matches!(
            classify_md_link("https://example.com/a", None, None),
            MdLinkTarget::External(uri) if uri == "https://example.com/a"
        ));
        assert!(matches!(
            classify_md_link("mailto:a@b.c", None, None),
            MdLinkTarget::External(_)
        ));
        assert_eq!(
            classify_md_link("file:///etc/passwd", None, None),
            MdLinkTarget::Deny
        );
        assert_eq!(
            classify_md_link("javascript:alert(1)", None, None),
            MdLinkTarget::Deny
        );
        let blocks = parse_markdown("[here](#intro)\n");
        let MdBlock::Paragraph(children) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(children
            .iter()
            .any(|n| matches!(n, MdInline::Link { href, .. } if href == "#intro")));
    }

    #[test]
    fn t37_resolve_md_file_jails_relative_and_dotdot() {
        let tmp = tempfile::tempdir().expect("tmp");
        std::fs::create_dir_all(tmp.path().join("docs")).expect("docs");
        std::fs::write(tmp.path().join("README.md"), "root").expect("readme");
        std::fs::write(tmp.path().join("docs/a.md"), "a").expect("a");
        std::fs::write(tmp.path().join("docs/b.md"), "b").expect("b");
        assert_eq!(
            resolve_md_file(tmp.path(), Path::new("docs/a.md"), "b.md").as_deref(),
            Some(Path::new("docs/b.md"))
        );
        assert_eq!(
            resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../README.md").as_deref(),
            Some(Path::new("README.md"))
        );
        assert_eq!(
            resolve_md_file(tmp.path(), Path::new("docs/a.md"), "/README.md").as_deref(),
            Some(Path::new("README.md"))
        );
        assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), "../../etc/passwd").is_none());
        assert!(resolve_md_file(tmp.path(), Path::new("docs/a.md"), ".git/config").is_none());
        assert_eq!(
            classify_md_link(
                "../README.md#Hello",
                Some(tmp.path()),
                Some(Path::new("docs/a.md"))
            ),
            MdLinkTarget::Worktree {
                rel: PathBuf::from("README.md"),
                fragment: Some("Hello".into()),
            }
        );
        assert_eq!(
            classify_md_link("#intro", Some(tmp.path()), Some(Path::new("docs/a.md"))),
            MdLinkTarget::Fragment("intro".into())
        );
    }

    #[test]
    fn t40_yaml_front_matter_is_not_markdown() {
        let blocks = parse_markdown("---\ntitle: Demo\n---\n\n# Real heading\n");
        assert!(matches!(
            &blocks[0],
            MdBlock::FrontMatter { body } if body == "title: Demo"
        ));
        assert!(blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { level: 1, children } if inlines_plain(children) == "Real heading")));
        assert!(!blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { children, .. } if inlines_plain(children).contains("title"))));
        let listed = parse_markdown("---\n- item\n---\n\n# H\n");
        assert!(matches!(&listed[0], MdBlock::FrontMatter { body } if body == "- item"));
        assert!(!listed
            .iter()
            .any(|block| matches!(block, MdBlock::List { .. })));
        let empty = parse_markdown("---\n---\n# H\n");
        assert!(matches!(
            &empty[0],
            MdBlock::FrontMatter { body } if body.is_empty()
        ));
        assert!(empty
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
        let bom = parse_markdown("\u{feff}---\nkey: v\n---\n# H\n");
        assert!(matches!(
            &bom[0],
            MdBlock::FrontMatter { body } if body == "key: v"
        ));
        let indexed = parse_markdown("---\n# comment\ntitle: x\n- item\n---\n# Real\n");
        assert!(matches!(
            &indexed[0],
            MdBlock::FrontMatter { body }
                if body.contains("# comment") && body.contains("- item")
        ));
        assert_eq!(
            indexed
                .iter()
                .filter_map(|block| match block {
                    MdBlock::Heading { children, .. } => Some(inlines_plain(children)),
                    _ => None,
                })
                .collect::<Vec<_>>(),
            vec!["Real".to_string()]
        );
        assert!(!indexed
            .iter()
            .any(|block| matches!(block, MdBlock::List { .. })));
    }

    #[test]
    fn t41_unclosed_and_mid_document_dashes_are_not_front_matter() {
        let unclosed = parse_markdown("---\n\n# H\n");
        assert!(!unclosed
            .iter()
            .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
        assert!(unclosed.iter().any(|block| matches!(block, MdBlock::Rule)));
        assert!(unclosed
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
        let mid = parse_markdown("# H\n\n---\n");
        assert!(!mid
            .iter()
            .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
        assert!(mid.iter().any(|block| matches!(block, MdBlock::Rule)));
        let four = parse_markdown("----\nkey: v\n---\n# H\n");
        assert!(!four
            .iter()
            .any(|block| matches!(block, MdBlock::FrontMatter { .. })));
        assert!(split_yaml_front_matter("---\ntitle: x\n---\n\n# H").is_some());
        assert!(split_yaml_front_matter("----\n---\n").is_none());
        assert!(split_yaml_front_matter("--- \nkey: v\n---\n").is_none());
    }

    #[test]
    fn t42_front_matter_paints_yaml_not_fence() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("MdBlock::FrontMatter"));
        assert!(EDITOR.contains("fn md_front_matter_view"));
        assert!(EDITOR.contains("fn md_yaml_view"));
        let start = EDITOR.find("fn md_yaml_view").expect("yaml view");
        let body = &EDITOR[start..EDITOR.find("fn md_fence_view").unwrap_or(start + 1600)];
        assert!(body.contains("WrapMode::Char"));
        assert!(body.contains("repo-md-yaml"));
        assert!(body.contains("md_source_language(\"yaml\")"));
        assert!(body.contains("fn md_yaml_sync_height"));
        assert!(body.contains("connect_resize"));
        assert!(!body.contains("repo-md-fence"));
        assert!(!body.contains("md_fence_header"));
        assert!(!body.contains("edit-copy"));
        let hr = EDITOR.find("fn md_front_matter_hr").expect("fm hr");
        let hr_body = &EDITOR[hr..EDITOR.find("fn md_front_matter_view").expect("fm view")];
        assert!(hr_body.contains("repo-md-fm-hr"));
        let fm = EDITOR.find("fn md_front_matter_view").expect("fm view");
        let fm_body = &EDITOR[fm..EDITOR.find("fn md_yaml_view").expect("yaml")];
        assert!(fm_body.contains("md_front_matter_hr"));
        assert!(fm_body.contains("repo-md-front-matter"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let hr = css_rule(CSS, ".repo-md-fm-hr {");
        assert!(hr.contains("@borders"));
        assert!(hr.contains("margin-top: 0.55em"));
        assert!(hr.contains("margin-bottom: 0.55em"));
        assert!(!hr.contains('#'));
        let yaml = css_rule(CSS, ".repo-md-yaml {");
        assert!(yaml.contains("font-family: ui-monospace, monospace"));
        assert!(yaml.contains("font-size: 0.9em"));
        assert!(yaml.contains("line-height: 1.25"));
        assert!(yaml.contains("padding-top: 0.35em"));
        assert!(yaml.contains("padding-bottom: 0.35em"));
        assert!(yaml.contains("transparent"));
        assert!(!yaml.contains("border-radius"));
        assert!(!yaml.contains('#'));
        let text = css_rule(CSS, "textview.repo-md-yaml,");
        assert!(text.contains("transparent"));
        assert!(
            !text.lines().any(|line| line.trim().starts_with("color:")),
            "YAML CSS must not flatten SourceView tags: {text}"
        );
    }

    #[test]
    fn t43_strikethrough_is_not_plain_text() {
        let blocks = parse_markdown("a ~~gone~~ b\n");
        let MdBlock::Paragraph(children) = &blocks[0] else {
            panic!("paragraph");
        };
        assert!(children.iter().any(
            |n| matches!(n, MdInline::Strikethrough(inner) if inlines_plain(inner) == "gone")
        ));
        assert_eq!(inlines_plain(children), "a gone b");
        const SRC: &str = include_str!("markdown.rs");
        let prod = SRC.split("#[cfg(test)]").next().expect("prod");
        assert!(prod.contains("ENABLE_STRIKETHROUGH"));
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn inline_markup").expect("markup");
        let body = &EDITOR[start..EDITOR.find("fn find_icon_button").unwrap_or(start + 2000)];
        assert!(body.contains("MdInline::Strikethrough"));
        assert!(body.contains("strikethrough=\\\"true\\\""));
        assert!(EDITOR.contains("fn md_dim_pango"));
        assert!(EDITOR.contains("fn md_dim_mix"));
        let dim = EDITOR.find("fn md_dim_mix").expect("dim mix");
        let dim_body = &EDITOR[dim..EDITOR.find("fn md_dim_pango").expect("dim pango")];
        assert!(dim_body.contains("0.44"));
        assert!(dim_body.contains("0.55"));
    }

    #[test]
    fn t44_prose_block_type_matches_document() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let page = css_rule(CSS, ".repo-md {");
        assert!(page.contains("max-width: 46rem"));
        assert!(page.contains("padding: 12px"));
        assert!(
            !page.lines().any(|line| line.trim().starts_with("color:")),
            "page color would flatten SourceView tokens: {page}"
        );
        let labels = css_rule(CSS, ".repo-md label {");
        assert!(labels.contains("line-height: 1.6"));
        assert!(labels.contains("color: @theme_fg_color"));
        let blocks = css_rule(CSS, ".repo-md > * {");
        assert!(blocks.contains("margin-top: 0.9em"));
        let first = css_rule(CSS, ".repo-md > :first-child {");
        assert!(first.contains("margin-top: 0"));
        let quote = css_rule(CSS, ".repo-md-quote {");
        assert!(quote.contains("alpha(@theme_fg_color, 0.18)"));
        assert!(quote.contains("padding-inline-start: 1rem"));
        assert!(!quote.contains('#'));
        let quote_ink = css_rule(CSS, ".repo-md .repo-md-quote label {");
        assert!(quote_ink.contains("alpha(@theme_fg_color, 0.55)"));
        let mark = css_rule(CSS, ".repo-md-list-mark {");
        assert!(mark.contains("min-width: 1.4em"));
        let items = css_rule(CSS, ".repo-md-li + .repo-md-li {");
        assert!(items.contains("margin-top: 0.2em"));
        let hr = css_rule(CSS, ".repo-md-hr {");
        assert!(hr.contains("@borders"));
        assert!(hr.contains("margin-top: 1.6em"));
        assert!(hr.contains("margin-bottom: 1.6em"));
        assert!(hr.contains("min-height: 1px"));
        assert!(!hr.contains('#'));
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("adw::Clamp"));
        assert!(EDITOR.contains("maximum_size(506)"));
        assert!(EDITOR.contains("LengthUnit::Pt"));
        assert!(EDITOR.contains("repo-md-list"));
        assert!(EDITOR.contains("repo-md-hr"));
        assert!(EDITOR.contains("repo-md-p"));
    }

    #[test]
    fn t45_links_underline_on_hover_only() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let link = css_rule(CSS, ".repo-md label link {");
        assert!(link.contains("color: @accent_color"));
        assert!(link.contains("text-decoration: none"));
        assert!(!link.contains('#'));
        let hover = css_rule(CSS, ".repo-md label link:hover {");
        assert!(hover.contains("text-decoration: underline"));
    }

    #[test]
    fn t48_open_file_scrolls_to_top() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
        let body = &EDITOR[show..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
        assert!(body.contains("editor_place_insert_start"));
        assert!(body.contains("editor_scroll_ancestor_to_top"));
        assert!(body.contains("pending_fragment"));
        assert!(body.contains("editor_scroll_to_top"));
        assert!(EDITOR.contains("fn editor_disable_scroll_to_focus"));
        let yaml = EDITOR.find("fn md_yaml_view").expect("yaml");
        let yaml_body = &EDITOR[yaml..EDITOR.find("fn md_yaml_sync_height").expect("yaml sync")];
        assert!(yaml_body.contains("focusable(false)"));
        let fence = EDITOR.find("fn md_fence_view").expect("fence");
        let fence_body = &EDITOR[fence..EDITOR.find("fn md_fence_header").expect("header")];
        assert!(fence_body.contains("focusable(false)"));
        assert!(fence_body.contains("editor_place_insert_start"));
    }

    #[test]
    fn t50_fence_paper_lives_on_the_sourceview() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("fence");
        let body = &EDITOR[start..EDITOR.find("fn md_fence_header").expect("header")];
        assert!(body.contains("\"repo-md-code\""));
        assert!(body.contains("\"repo-md-code-view\""));
        assert!(body.contains("md_bind_fence_group_paper(&buf, &view)"));
        assert!(!body.contains("css_classes([\"repo-md-code\"])"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let paper = css_rule(CSS, ".repo-md-code {");
        assert!(paper.contains("border-radius: 10px"));
        assert!(paper.contains("padding: 8px"));
        assert!(paper.contains("@view_bg_color"));
        let text = css_rule(CSS, "textview.repo-md-code-view > text {");
        assert!(text.contains("transparent"));
        assert!(
            !text.lines().any(|line| line.trim().starts_with("color:")),
            "inner text must not flatten tokens: {text}"
        );
    }

    #[test]
    fn t51_header_save_and_discard_are_icons() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(EDITOR.contains("\"document-save-symbolic\""));
        assert!(EDITOR.contains("\"edit-clear-all-symbolic\""));
        assert!(EDITOR.contains("fn header_icon_button"));
        assert!(EDITOR.contains(".icon_name(icon)"));
        assert!(!EDITOR.contains("label(\"Save\")"));
        assert!(EDITOR.contains("file_actions.append(&save)"));
        assert!(EDITOR.contains("file_actions.append(&discard)"));
        assert!(EDITOR.contains("header_bar.prepend(&file_actions_sizer)"));
        assert!(EDITOR.contains("self.discard.set_visible(on)"));
        assert!(EDITOR.contains("self.discard.set_sensitive(dirty && on)"));
        assert!(WINDOW.contains("editor.discard.connect_clicked"));
        assert!(WINDOW.contains("reload.editor.discard_edits()"));
    }

    #[test]
    fn t49_preview_labels_are_not_auto_focused() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let shell = EDITOR.find("fn md_label_shell").expect("shell");
        let body = &EDITOR[shell..EDITOR.find("fn apply_markup").expect("markup")];
        assert!(body.contains("selectable(true)"));
        assert!(body.contains("set_focusable(false)"));
    }

    #[test]
    fn t46_fence_type_is_mono_scheme_tokens() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let view = css_rule(CSS, ".repo-md-code-view {");
        assert!(view.contains("font-family: ui-monospace, monospace"));
        assert!(view.contains("font-size: 0.9em"));
        assert!(view.contains("line-height: 1.25"));
        assert!(
            !view.lines().any(|line| line.trim().starts_with("color:")),
            "fence type CSS must not flatten SourceView tags: {view}"
        );
        assert!(!view.contains('#'));
        let box_ = css_rule(CSS, ".repo-md-fence {");
        assert!(box_.contains("border-radius: 10px"));
        let code = css_rule(CSS, ".repo-md-code {");
        assert!(code.contains("padding: 8px"));
        assert!(code.contains("border-radius: 10px"));
        assert!(
            !code.contains("font-size: 0.9em"),
            "type lives on the view class, not the paper rule: {code}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("highlight_syntax(true)"));
        assert!(body.contains("bind_sourceview_scheme"));
        assert!(body.contains("WrapMode::None"));
        assert!(!body.to_ascii_lowercase().contains("syntect"));
        assert!(!body.contains("md-syn-"));
        assert!(!body.to_ascii_lowercase().contains("webkit"));
    }

    #[test]
    fn t8_pulldown_cmark_not_webkit() {
        const SRC: &str = include_str!("markdown.rs");
        const APP: &str = include_str!("../../Cargo.toml");
        const WS: &str = include_str!("../../Cargo.toml");
        let prod = SRC.split("#[cfg(test)]").next().expect("prod");
        assert!(prod.contains("pulldown_cmark"));
        assert!(APP.contains("pulldown-cmark"));
        assert!(WS.contains("pulldown-cmark"));
        assert!(WS.contains("0.10"));
        assert!(!prod.to_ascii_lowercase().contains("webkit"));
        assert!(!APP.to_ascii_lowercase().contains("webkit"));
    }

    fn first_table(blocks: &[MdBlock]) -> &MdBlock {
        blocks
            .iter()
            .find(|block| matches!(block, MdBlock::Table { .. }))
            .expect("table")
    }

    #[test]
    fn t1_enable_tables_new_ext() {
        const SRC: &str = include_str!("markdown.rs");
        let prod = SRC.split("#[cfg(test)]").next().expect("prod");
        assert!(prod.contains("Parser::new_ext"));
        assert!(prod.contains("ENABLE_TABLES"));
        assert!(prod.contains("ENABLE_STRIKETHROUGH"));
        assert!(!prod.contains("ENABLE_TASKLISTS"));
        assert!(!prod.contains("ENABLE_FOOTNOTES"));
        assert!(!prod.contains("ENABLE_SMART_PUNCTUATION"));
    }

    #[test]
    fn t2_gfm_pipe_table_three_columns() {
        let blocks = parse_markdown("| A | B | C |\n| --- | --- | --- |\n| d | e | f |\n");
        let MdBlock::Table {
            alignments,
            header,
            rows,
        } = first_table(&blocks)
        else {
            panic!("table");
        };
        assert_eq!(alignments.len(), 3);
        assert_eq!(header.len(), 3);
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].len(), 3);
        let dump = texts(&blocks);
        assert!(dump.contains('A'));
        assert!(dump.contains('B'));
        assert!(dump.contains('C'));
        assert!(dump.contains('d'));
        assert!(dump.contains('e'));
        assert!(dump.contains('f'));
    }

    #[test]
    fn t3_gfm_table_alignments() {
        let blocks = parse_markdown("| L | C | R |\n|:---|:---:|---:|\n| a | b | c |\n");
        let MdBlock::Table { alignments, .. } = first_table(&blocks) else {
            panic!("table");
        };
        assert_eq!(
            alignments,
            &[MdAlign::Left, MdAlign::Center, MdAlign::Right]
        );
    }

    #[test]
    fn t4_gfm_table_cell_inlines() {
        let blocks = parse_markdown("| H |\n| --- |\n| **bold** `code` |\n");
        let MdBlock::Table { header, rows, .. } = first_table(&blocks) else {
            panic!("table");
        };
        assert!(header.iter().any(|cell| cell
            .iter()
            .any(|n| matches!(n, MdInline::Text(t) if t == "H"))));
        let cell = &rows[0][0];
        assert!(cell.iter().any(|n| matches!(n, MdInline::Strong(_))));
        assert!(cell
            .iter()
            .any(|n| matches!(n, MdInline::Code(c) if c == "code")));
    }

    #[test]
    fn t5_pipeless_row_is_paragraph() {
        let blocks = parse_markdown("not a table\na | b\n--- | ---\nc | d\n");
        assert!(!blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Table { .. })));
        let dump = texts(&blocks);
        assert!(dump.contains("not a table"));
        assert!(dump.contains('a'));
        assert!(dump.contains('b'));
    }

    #[test]
    fn t7_atx_and_fence_regression() {
        let src = "# Title\n\n```rust\nfn x() {}\n```\n\n| A | B |\n| --- | --- |\n| 1 | 2 |\n";
        let blocks = parse_markdown(src);
        assert!(blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Heading { level: 1, .. })));
        assert!(blocks.iter().any(|block| matches!(
            block,
            MdBlock::Code { language, body }
                if language.as_deref() == Some("rust") && body.contains("fn x()")
        )));
        assert!(blocks
            .iter()
            .any(|block| matches!(block, MdBlock::Table { .. })));
    }

    #[test]
    fn t9_editor_stack_has_markdown_page() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("pages.add_named(&md_split, Some(\"work\"))"));
        assert!(EDITOR.contains("md_split.append(&scroll)"));
        assert!(EDITOR.contains("md_split.append(&md_scroll)"));
    }

    #[test]
    fn t10_markdown_path_defaults_to_preview_rs_stays_file() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("pub(crate) fn show_file").expect("show_file");
        let rest = &EDITOR[start..];
        let end = rest.find("fn rebuild_markdown_preview").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("is_markdown_path"));
        assert!(body.contains("set_visible_child_name(\"work\")"));
        assert!(body.contains("MdViewMode::Split"));
        assert!(body.contains("md_nav.md_scroll.set_visible(false)"));
        assert!(body.contains("file_scroll.set_visible(true)"));
    }

    #[test]
    fn t11_header_preview_source_hidden_when_not_markdown() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("view-reveal-symbolic"));
        assert!(EDITOR.contains("view-dual-symbolic"));
        assert!(EDITOR.contains("document-edit-symbolic"));
        assert!(!EDITOR.contains(".label(\"Preview\")"));
        assert!(!EDITOR.contains(".label(\"Source\")"));
        assert!(EDITOR.contains("md_mode.set_visible(false)"));
        assert!(EDITOR.contains("md_mode.set_visible(true)"));
    }

    #[test]
    fn t12_source_keeps_editable_sourceview_and_save() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("pub(crate) fn show_file").expect("show_file");
        let rest = &EDITOR[start..];
        let end = rest.find("fn rebuild_markdown_preview").unwrap_or(1600);
        let body = &rest[..end];
        assert!(body.contains("set_editable_view(true)"));
        assert!(EDITOR.contains("sourceview5::View"));
        assert!(EDITOR.contains("\"document-save-symbolic\""));
    }

    #[test]
    fn t13_preview_rebuilds_from_buffer_not_load_file() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR
            .find("fn rebuild_markdown_preview")
            .expect("rebuild_markdown_preview");
        let rest = &EDITOR[start..];
        let end = rest.find("fn show_source_page").unwrap_or(400);
        let body = &rest[..end];
        assert!(body.contains("buffer_text"));
        assert!(body.contains("fill_markdown_preview"));
        assert!(!body.contains("load_file"));
        let fill = EDITOR
            .find("fn fill_markdown_preview")
            .expect("fill_markdown_preview");
        let fill_body = &EDITOR[fill..fill + 400];
        assert!(fill_body.contains("parse_markdown"));
        assert!(!fill_body.contains("load_file"));
        assert!(!fill_body.contains("write_file"));
    }

    #[test]
    fn t33_preview_rebuilds_inline_code_on_dark_notify() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_flow_label").expect("flow label");
        let body = &EDITOR[start..EDITOR.find("fn md_label_shell").expect("shell")];
        assert!(body.contains("connect_dark_notify"));
        assert!(body.contains("md_apply_flow_markup"));
        assert!(body.contains("inline_markup"));
        assert!(!body.contains("fill_markdown_preview"));
        assert!(
            !EDITOR.contains("fn bind_markdown_preview_theme"),
            "theme switch must not destroy GtkSourceView fences"
        );
    }

    #[test]
    fn t34_fence_keeps_height_across_preview_rebuild() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("fence");
        let body = &EDITOR[start..EDITOR.find("fn md_fence_header").expect("header")];
        assert!(body.contains("min_content_height"));
        assert!(body.contains("set_height_request"));
        assert!(body.contains("md_fence_sync_height"));
        assert!(body.contains("connect_map"));
        assert!(body.contains("queue_draw"));
        let set_text = body.find("set_text(body)").expect("set_text after view");
        let append = body.find("host.append(&scroll)").expect("parent first");
        assert!(
            append < set_text,
            "buffer text must be set after the view is parented: {body}"
        );
        let apply_at = EDITOR
            .find("pub(crate) fn set_md_view")
            .expect("set_md_view");
        let apply = &EDITOR[apply_at..EDITOR.find("fn sync_md_view_buttons").expect("sync")];
        assert!(apply.contains("md_painted"));
        let vis = apply
            .find("md_scroll.set_visible(preview)")
            .expect("preview visible");
        let fill = apply
            .find("fill_markdown_preview")
            .expect("set_md_view fills preview");
        assert!(
            vis < fill,
            "Preview must be visible before GtkSourceView fences are built: {apply}"
        );
        let show_at = EDITOR.find("pub(crate) fn show_file").expect("show_file");
        let show = &EDITOR[show_at..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
        let md = show.find("is_markdown_path").expect("md path");
        let vis_md = show[md..]
            .find("set_visible_child_name(\"work\")")
            .expect("show_file shows work");
        let rebuild = show[md..]
            .find("set_md_view")
            .expect("show_file applies view");
        assert!(
            vis_md < rebuild,
            "open markdown must show the work paned before painting fences: {show}"
        );
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let code = css_rule(CSS, ".repo-md-code {");
        assert!(
            !code.contains("min-height: 0"),
            "fence ScrolledWindow must not collapse: {code}"
        );
    }

    #[test]
    fn t38_preview_links_are_in_flow_anchors() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let markup = EDITOR.find("fn inline_markup").expect("markup");
        let arm = &EDITOR[markup..EDITOR.find("fn find_icon_button").expect("find")];
        assert!(arm.contains("<a href="));
        assert!(!arm.contains("</u> ("));
        assert!(EDITOR.contains("connect_activate_link"));
        assert!(EDITOR.contains("fn md_handle_link"));
        assert!(EDITOR.contains("fn md_jump_fragment"));
        assert!(EDITOR.contains("MdLinkTarget::Fragment"));
        assert!(EDITOR.contains("MdLinkTarget::Worktree"));
        assert!(EDITOR.contains("UriLauncher"));
        let handle = EDITOR.find("fn md_handle_link").expect("handle");
        let handle_body = &EDITOR[handle..EDITOR.find("fn md_jump_fragment").expect("jump")];
        assert!(!handle_body.contains("write_file"));
        assert!(EDITOR.contains("classify_md_link"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let link = css_rule(CSS, ".repo-md label link {");
        assert!(
            link.contains("@accent_color"),
            "preview links use the accent: {link}"
        );
        assert!(!link.contains('#'));
    }

    #[test]
    fn t39_preview_link_click_drops_refcell_before_rebuild() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(
            !EDITOR.contains("if let Some(slug) = nav.pending_fragment.borrow()"),
            "if-let must not hold pending_fragment across md_jump_fragment"
        );
        assert!(
            !EDITOR.contains("if let Some(hook) = nav.on_open_path.borrow()"),
            "if-let must not hold on_open_path across the open hook"
        );
        let handle = EDITOR.find("fn md_handle_link").expect("handle");
        let body = &EDITOR[handle..EDITOR.find("fn md_scroll_to_widget").expect("scroll")];
        assert!(body.contains("idle_add_local_once"));
        assert!(body.contains("let hook = nav.on_open_path.borrow().clone()"));
        assert!(body.contains("let headings = nav.headings.borrow()"));
    }

    #[test]
    fn t14_preview_toggle_does_not_write_file() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR
            .find("pub(crate) fn set_md_view")
            .expect("set_md_view");
        let end = EDITOR.find("fn sync_md_view_buttons").expect("sync");
        let body = &EDITOR[start..end];
        assert!(body.contains("fill_markdown_preview"));
        assert!(body.contains("buffer_text"));
        assert!(!body.contains("write_file"));
        assert!(!EDITOR.contains("workdir::write_file"));
    }

    #[test]
    fn t52_markdown_view_modes_are_icons_split_default() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(EDITOR.contains("view-reveal-symbolic"));
        assert!(EDITOR.contains("view-dual-symbolic"));
        assert!(EDITOR.contains("document-edit-symbolic"));
        assert!(EDITOR.contains("MdViewMode::Split"));
        assert!(EDITOR.contains("fn on_tools_overlay"));
        assert!(EDITOR.contains("split_btn.set_sensitive(!open)"));
        assert!(EDITOR.contains("covering_split"));
        assert!(EDITOR.contains("holds_preview_static"));
        assert!(WINDOW.contains("editor.on_tools_overlay(want_show)"));
        assert!(WINDOW.contains("holds_preview_static"));
        assert!(WINDOW.contains("editor_slide.set_progress(0.0)"));
        let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
        let body = &EDITOR[show..EDITOR.find("fn rebuild_markdown_preview").expect("rebuild")];
        assert!(body.contains("MdViewMode::Split"));
        assert!(body.contains("tools_overlay.get()"));
    }

    #[test]
    fn t53_split_editor_tucks_under_viewer() {
        assert_eq!(crate::editor::md_split_editor_x(0.0, 1000), 500);
        assert_eq!(crate::editor::md_split_editor_x(1.0, 1000), 0);
        assert_eq!(crate::editor::md_split_editor_x(0.5, 1000), 250);
        assert_eq!(crate::editor::md_split_editor_x(2.0, 1000), 0);
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("md_split.append(&scroll)"));
        assert!(EDITOR.contains("md_split.append(&md_scroll)"));
        assert!(EDITOR.contains("Overflow::Hidden"));
        let overlay = EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay");
        let body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
        assert!(body.contains("MdViewMode::Split"));
        assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
        assert!(!body.contains("MdViewMode::Editor"));
        assert!(body.contains("covering_split.set(true)"));
    }

    #[test]
    fn t55_tools_overlay_keeps_editor_only_mode() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let overlay = EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay");
        let body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
        assert!(body.contains("MdViewMode::Split"));
        assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
        assert!(!body.contains("MdViewMode::Editor"));
    }

    #[test]
    fn t54_split_tuck_keeps_wrap_always() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const WINDOW: &str = include_str!("../app/window.rs");
        let freeze = EDITOR
            .find("pub(crate) fn freeze_wrap_for_slide")
            .expect("freeze");
        let freeze_body = &EDITOR[freeze..EDITOR.find("pub(crate) fn shows").expect("shows")];
        assert!(freeze_body.contains("covering_split.get()"));
        assert!(freeze_body.contains("return"));
        assert!(!EDITOR.contains("fn set_tucked_editor_idle"));
        let overlay = EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay");
        let overlay_body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
        assert!(!overlay_body.contains("apply_wrap"));
        let apply = WINDOW.find("fn apply_tools_pane_mode").expect("apply");
        let apply_body = &WINDOW[apply..WINDOW.find("fn sync_tools_pane_width").expect("width")];
        let cover = apply_body
            .find("editor.on_tools_overlay(want_show)")
            .expect("overlay first");
        let play = apply_body.find("play_preview_slide").expect("play");
        assert!(
            cover < play,
            "mark Split covering before the Tools slide: {apply_body}"
        );
    }

    #[test]
    fn t56_editor_only_keeps_wrap_during_tools_slide() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let freeze = EDITOR
            .find("pub(crate) fn freeze_wrap_for_slide")
            .expect("freeze");
        let freeze_body = &EDITOR[freeze..EDITOR.find("pub(crate) fn shows").expect("shows")];
        assert!(freeze_body.contains("covering_split.get()"));
        assert!(freeze_body.contains("md_mode.is_visible()"));
        assert!(freeze_body.contains("MdViewMode::Editor"));
        assert!(freeze_body.contains("return"));
        assert!(!EDITOR.contains("fn set_tucked_editor_idle"));
    }

    #[test]
    fn t59_covering_split_editor_restacks_in_front() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("md-split-editor"));
        assert!(EDITOR.contains("md-split-preview"));
        assert!(EDITOR.contains("fn set_covering_split_view"));
        assert!(EDITOR.contains("fn restack_covering_split"));
        assert!(EDITOR.contains("insert_after"));
        let set_view = EDITOR
            .find("pub(crate) fn set_md_view")
            .expect("set_md_view");
        let set_body =
            &EDITOR[set_view..EDITOR.find("fn set_covering_split_view").expect("cover fn")];
        assert!(set_body.contains("covering_split.get()"));
        assert!(set_body.contains("set_covering_split_view"));
        let cover = EDITOR
            .find("fn set_covering_split_view")
            .expect("covering view");
        let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
        assert!(!cover_body.contains("covering_split.set(false)"));
        assert!(cover_body.contains("md_scroll.set_visible(true)"));
        assert!(cover_body.contains("file_scroll.set_visible(true)"));
        assert!(cover_body.contains("restack_covering_split(true)"));
        assert!(cover_body.contains("covering_editor_front.set(true)"));
        assert!(!cover_body.contains("md_view.set"));
        let progress = EDITOR
            .find("pub(crate) fn set_tools_progress")
            .expect("progress");
        let progress_body = &EDITOR[progress
            ..EDITOR
                .find("pub(crate) fn on_tools_overlay")
                .expect("overlay")];
        assert!(progress_body.contains("follow_tuck"));
        assert!(progress_body.contains("tools_overlay.get()"));
        assert!(progress_body.contains("covering_editor_front"));
    }

    #[test]
    fn t61_covering_split_close_restores_split() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let cover = EDITOR
            .find("fn set_covering_split_view")
            .expect("covering view");
        let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
        assert!(!cover_body.contains("md_view.set"));
        let progress = EDITOR
            .find("pub(crate) fn set_tools_progress")
            .expect("progress");
        let progress_body = &EDITOR[progress
            ..EDITOR
                .find("pub(crate) fn on_tools_overlay")
                .expect("overlay")];
        assert!(progress_body.contains("md_view.set(MdViewMode::Split)"));
        assert!(progress_body.contains("md_scroll.set_visible(true)"));
        assert!(progress_body.contains("file_scroll.set_visible(true)"));
        assert!(progress_body.contains("restack_covering_split(false)"));
        assert!(!progress_body.contains("md_scroll.set_visible(false)"));
        assert!(!progress_body.contains("file_scroll.set_visible(false)"));
        assert!(progress_body.contains("tools_overlay.get()"));
        assert!(progress_body.contains("covering_editor_front.get()"));
    }

    #[test]
    fn t58_covering_split_selects_viewer_before_disable() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let overlay = EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay");
        let body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
        let cover = body.find("covering_split.set(true)").expect("cover");
        let sync = body.find("sync_md_view_buttons").expect("sync chrome");
        let sensitive = body
            .find("split_btn.set_sensitive(!open)")
            .expect("sensitive");
        assert!(
            cover < sync && sync < sensitive,
            "select Viewer while Split is still sensitive: {body}"
        );
        assert!(!body.contains("set_md_view(MdViewMode::Preview)"));
        assert!(!body.contains("MdViewMode::Editor"));
        let sync_at = EDITOR.find("fn sync_md_view_buttons").expect("sync fn");
        let sync_body = &EDITOR[sync_at..EDITOR.find("holds_preview_static").expect("static")];
        assert!(sync_body.contains("tools_overlay.get() && self.covering_split.get()"));
        assert!(sync_body.contains("MdViewMode::Preview"));
    }

    #[test]
    fn t60_covering_split_header_uses_preview_slide_inset() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(EDITOR.contains("PreviewSlideLayout::inset()"));
        assert!(EDITOR.contains("wrap_preview_idle(&chrome, &chrome_slide)"));
        assert!(EDITOR.contains("chrome_slide.set_progress"));
        let progress = EDITOR
            .find("pub(crate) fn set_tools_progress")
            .expect("progress");
        let body = &EDITOR[progress
            ..EDITOR
                .find("pub(crate) fn on_tools_overlay")
                .expect("overlay")];
        assert!(body.contains("covering_split.get()"));
        assert!(body.contains("chrome_slide.set_progress"));
        assert!(!body.contains("set_margin_end"));
        assert!(!EDITOR.contains("fn tools_chrome_host_width"));
        assert!(!EDITOR.contains("fn sync_chrome_tools_inset"));
        let overlay = EDITOR
            .find("pub(crate) fn on_tools_overlay")
            .expect("overlay");
        let overlay_body = &EDITOR[overlay..EDITOR.find("fn find_bar_revealed").expect("find")];
        assert!(overlay_body.contains("split_btn.set_sensitive(!open)"));
        assert!(!overlay_body.contains("set_visible"));
        assert!(WINDOW.contains("PreviewSlideLayout::inset()"));
        assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
    }

    #[test]
    fn t57_split_tools_insets_header_chrome() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let progress = EDITOR
            .find("pub(crate) fn set_tools_progress")
            .expect("progress");
        let body = &EDITOR[progress
            ..EDITOR
                .find("pub(crate) fn on_tools_overlay")
                .expect("overlay")];
        assert!(body.contains("covering_split.get()"));
        assert!(body.contains("chrome_slide.set_progress"));
        assert!(EDITOR.contains("FILE_CHROME_END_PAD"));
        assert!(EDITOR.contains("FILE_CHROME_TOP_PAD"));
        assert!(EDITOR.contains("FILE_CHROME_BOTTOM_PAD"));
        assert!(EDITOR.contains("wrap_preview_idle(&chrome, &chrome_slide)"));
    }

    #[test]
    fn t62_preview_pane_fills_view_paper() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let rule = css_rule(CSS, ".md-split-preview,");
        assert!(rule.contains("background-color: @view_bg_color"));
        assert!(rule.contains(".md-split-preview > viewport"));
        assert!(
            !rule.lines().any(|line| line.trim().starts_with("color:")),
            "do not set color on the Viewer pane: {rule}"
        );
        assert!(!rule.contains('#'), "named GTK colors only: {rule}");
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("md-split-preview"));
    }

    #[test]
    fn t63_md_mode_compact_slider_fans_out_on_hover() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        assert!(EDITOR.contains("md-mode"));
        assert!(EDITOR.contains("md-mode-expanded"));
        assert!(EDITOR.contains("EventControllerMotion"));
        assert!(EDITOR.contains("connect_enter"));
        assert!(EDITOR.contains("connect_leave"));
        assert!(EDITOR.contains("view-reveal-symbolic"));
        assert!(EDITOR.contains("view-dual-symbolic"));
        assert!(EDITOR.contains("document-edit-symbolic"));
        let rule = css_rule(CSS, ".md-mode {");
        assert!(rule.contains("border-radius: 999px"));
        assert!(!rule.contains('#'), "named GTK colors only: {rule}");
        let compact = css_rule(
            CSS,
            ".md-mode:not(:hover):not(.md-mode-expanded) button.flat:not(:checked) {",
        );
        assert!(compact.contains("min-width: 10px"));
        let fan = css_rule(CSS, ".md-mode.md-mode-expanded button.flat:not(:checked)");
        assert!(fan.contains("min-width: 28px"));
        let img = css_rule(
            CSS,
            ".md-mode:not(:hover):not(.md-mode-expanded) button.flat:not(:checked) > image {",
        );
        assert!(img.contains("opacity: 0"));
        assert!(EDITOR.contains("md-mode-sizer"));
        assert!(EDITOR.contains("connect_get_child_position"));
        assert!(EDITOR.contains("set_clip_overlay"));
        assert!(EDITOR.contains("Overflow::Visible"));
        let sizer = css_rule(CSS, ".md-mode-sizer {");
        assert!(sizer.contains("min-width: 52px"));
    }

    #[test]
    fn t64_md_mode_fan_out_centers_on_sizer_overlay() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("md-mode-sizer"));
        assert!(EDITOR.contains("connect_get_child_position"));
        assert!(EDITOR.contains("set_clip_overlay"));
        assert!(EDITOR.contains("Overflow::Visible"));
        assert!(EDITOR.contains("slot.x() + slot.width() - w as f32"));
        assert!(!EDITOR.contains("slot.width() - w as f32) / 2.0"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let sizer = css_rule(CSS, ".md-mode-sizer {");
        assert!(sizer.contains("min-width: 52px"));
        assert!(!sizer.contains('#'));
    }

    #[test]
    fn t80_md_mode_fan_out_right_aligns_so_editor_stays_on_screen() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("from_end"));
        assert!(EDITOR.contains("slot.x() + slot.width() - w as f32"));
        let pos = EDITOR.find("connect_get_child_position").expect("position");
        let body = &EDITOR[pos..EDITOR.find("md_mode_motion.connect_enter").expect("enter")];
        assert!(body.contains("has_css_class(\"md-mode\")"));
        assert!(body.contains("from_end"));
    }

    #[test]
    fn t65_save_left_of_path_fans_discard_on_hover() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        assert!(EDITOR.contains("file-actions"));
        assert!(EDITOR.contains("file-actions-sizer"));
        assert!(EDITOR.contains("file-actions-expanded"));
        assert!(EDITOR.contains("file-action-discard"));
        assert!(EDITOR.contains("header_bar.prepend(&file_actions_sizer)"));
        assert!(EDITOR.contains("file_actions.append(&save)"));
        assert!(EDITOR.contains("file_actions.append(&discard)"));
        let compact = css_rule(
            CSS,
            ".file-actions:not(.file-actions-expanded) .file-action-discard {",
        );
        assert!(compact.contains("opacity: 0"));
        assert!(compact.contains("min-width: 0"));
        assert!(!compact.contains("max-width"));
        let fan = css_rule(
            CSS,
            ".file-actions.file-actions-dirty.file-actions-expanded .file-action-discard",
        );
        assert!(fan.contains("min-width: 34px"));
        let sizer = css_rule(CSS, ".file-actions-sizer {");
        assert!(sizer.contains("min-width: 38px"));
        assert!(!sizer.contains("margin-end"));
        assert!(!sizer.contains('#'));
        assert!(EDITOR.contains("FILE_ACTIONS_PATH_PAD"));
        assert!(EDITOR.contains("file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD)"));
        assert!(!CSS.contains(".file-actions-sizer.file-actions-expanded"));
        assert!(EDITOR.contains("file-actions-dirty"));
        assert!(EDITOR.contains("pane.sync_dirty()"));
        assert!(EDITOR.contains("fn sync_file_actions_fanout"));
        assert!(EDITOR.contains("StateFlags::PRELIGHT"));
    }

    #[test]
    fn t69_discard_fan_out_shifts_path_with_opaque_button_hover() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let fan = EDITOR.find("fn sync_file_actions_fanout").expect("fanout");
        let fan_body = &EDITOR[fan..EDITOR.find("pub(crate) fn show_none").expect("show_none")];
        assert!(fan_body.contains("add_css_class(\"file-actions-expanded\")"));
        assert!(fan_body.contains("remove_css_class(\"file-actions-expanded\")"));
        assert!(!fan_body.contains("file_actions_sizer"));
        assert!(EDITOR.contains("pane.sync_dirty()"));
        assert!(EDITOR.contains("StateFlags::PRELIGHT"));
        assert!(EDITOR.contains("file_actions.connect_state_flags_changed"));
        assert!(!CSS.contains(".file-actions-sizer.file-actions-expanded"));
        let sizer = css_rule(CSS, ".file-actions-sizer {");
        assert!(!sizer.contains("margin-end"));
        assert!(EDITOR.contains("file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD)"));
        let hover = css_rule(CSS, ".file-actions-dirty button.flat:hover,");
        assert!(hover.contains("background: @theme_bg_color"));
        assert!(!hover.contains("alpha("));
        assert!(!hover.contains('#'));
        let track = css_rule(CSS, ".file-actions {");
        assert!(!track.contains("overflow"));
        assert!(EDITOR.contains("file_actions.set_overflow(gtk::Overflow::Hidden)"));
        assert!(track.contains("background-color: alpha(@theme_fg_color, 0.08)"));
    }

    #[test]
    fn t66_save_compact_path_pad_discard_only_when_dirty() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let pill = css_rule(CSS, ".file-actions {");
        assert!(pill.contains("padding: 2px"));
        assert!(pill.contains("alpha(@theme_fg_color, 0.08)"));
        let sizer = css_rule(CSS, ".file-actions-sizer {");
        assert!(sizer.contains("min-width: 38px"));
        assert!(!sizer.contains("margin-end"));
        assert!(EDITOR.contains("const FILE_ACTIONS_PATH_PAD: i32 = 24"));
        assert!(EDITOR.contains("file_actions_sizer.set_margin_end(FILE_ACTIONS_PATH_PAD)"));
        let compact = css_rule(
            CSS,
            ".file-actions:not(.file-actions-expanded) .file-action-discard {",
        );
        assert!(compact.contains("min-width: 0"));
        assert!(!compact.contains("max-width"));
        assert!(CSS.contains(".file-actions-dirty:hover"));
        let sync = EDITOR.find("fn sync_dirty").expect("sync_dirty");
        let body = &EDITOR[sync..EDITOR.find("pub(crate) fn show_none").expect("show_none")];
        assert!(body.contains("file-actions-dirty"));
        assert!(body.contains("file-actions-expanded"));
        assert!(EDITOR.contains("pane.sync_dirty()"));
        assert!(EDITOR.contains("fn sync_file_actions_fanout"));
        assert!(EDITOR.contains("Orientation::Horizontal, 0"));
    }

    #[test]
    fn t67_discard_uses_error_color_and_clear_icon_on_paper() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        assert!(EDITOR.contains("\"edit-clear-all-symbolic\""));
        assert!(!EDITOR.contains("\"document-revert-symbolic\""));
        let track = css_rule(CSS, ".file-actions {");
        assert!(track.contains("background-color: alpha(@theme_fg_color, 0.08)"));
        assert!(track.contains("padding: 2px"));
        assert!(track.contains("border-radius: 999px"));
        assert!(!track.contains("@view_bg_color"));
        assert!(EDITOR.contains("add_css_class(\"error\")"));
        let ink = css_rule(CSS, ".file-actions button.flat.file-action-discard,");
        assert!(ink.contains("color: @destructive_color"));
        assert!(!ink.contains('#'));
    }

    #[test]
    fn t68_save_discard_share_mode_track_with_accent_and_destructive() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let mode = css_rule(CSS, ".md-mode {");
        let actions = css_rule(CSS, ".file-actions {");
        assert!(mode.contains("background-color: alpha(@theme_fg_color, 0.08)"));
        assert!(actions.contains("background-color: alpha(@theme_fg_color, 0.08)"));
        assert!(actions.contains("padding: 2px"));
        assert!(actions.contains("border-radius: 999px"));
        assert!(!actions.contains("@view_bg_color"));
        assert!(EDITOR.contains("file-action-save"));
        assert!(EDITOR.contains("add_css_class(\"accent\")"));
        assert!(EDITOR.contains("remove_css_class(\"accent\")"));
        assert!(EDITOR.contains("add_css_class(\"error\")"));
        let save = css_rule(
            CSS,
            ".file-actions.file-actions-dirty button.flat.file-action-save,",
        );
        assert!(save.contains("color: @accent_color"));
        let discard = css_rule(CSS, ".file-actions button.flat.file-action-discard,");
        assert!(discard.contains("color: @destructive_color"));
        assert!(!save.contains('#'));
        assert!(!discard.contains('#'));
    }

    #[test]
    fn t70_save_discard_hover_chip_paints_above_path() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let compact = css_rule(CSS, ".file-actions {");
        assert!(compact.contains("background-color: alpha(@theme_fg_color, 0.08)"));
        let hover = css_rule(CSS, ".file-actions-dirty:hover,");
        assert!(hover.contains(".file-actions.file-actions-expanded"));
        assert!(hover.contains("color-mix(in srgb, @theme_fg_color 8%, @theme_bg_color)"));
        assert!(!hover.contains("z-index"));
        assert!(!hover.contains("alpha("));
        assert!(!hover.contains('#'));
    }

    #[test]
    fn t71_inactive_save_hover_does_not_fan_discard() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let idle = css_rule(
            CSS,
            ".file-actions:not(.file-actions-dirty) .file-action-discard,",
        );
        assert!(idle.contains("opacity: 0"));
        assert!(idle.contains("min-width: 0"));
        assert!(!idle.contains("max-width"));
        assert!(idle.contains(".file-actions:not(.file-actions-expanded)"));
        let img = css_rule(
            CSS,
            ".file-actions:not(.file-actions-dirty) .file-action-discard > image,",
        );
        assert!(img.contains("opacity: 0"));
        let fan = css_rule(
            CSS,
            ".file-actions.file-actions-dirty:hover .file-action-discard,",
        );
        assert!(fan.contains("min-width: 34px"));
        assert!(fan.contains(".file-actions-dirty.file-actions-expanded"));
        let chip = css_rule(CSS, ".file-actions-dirty:hover,");
        assert!(chip.contains(".file-actions.file-actions-expanded"));
        assert!(!CSS.contains(".file-actions:not(:hover):not(.file-actions-expanded)"));
        assert!(!CSS.contains(".file-actions button.flat:hover,"));
        assert!(EDITOR.contains("pane.sync_dirty()"));
        assert!(EDITOR.contains("fn sync_file_actions_fanout"));
        assert!(!idle.contains('#'));
    }

    #[test]
    fn t73_dirty_save_button_hover_opens_adjacent_discard() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let fan = css_rule(
            CSS,
            ".file-actions.file-actions-dirty.file-actions-expanded .file-action-discard {",
        );
        assert!(fan.contains("min-width: 34px"));
        assert!(!fan.contains("max-width"));
        assert!(!CSS.contains(":has("));
        assert!(!fan.contains('#'));
    }

    #[test]
    fn t72_dirty_save_hover_fans_discard_via_contains_pointer() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        assert!(EDITOR.contains("pane.sync_dirty()"));
        assert!(EDITOR.contains("fn sync_file_actions_fanout"));
        assert!(EDITOR.contains("StateFlags::PRELIGHT"));
        let fan = EDITOR.find("fn sync_file_actions_fanout").expect("fanout");
        let body = &EDITOR[fan..EDITOR.find("pub(crate) fn show_none").expect("show_none")];
        assert!(body.contains("file-actions-dirty"));
        assert!(body.contains("add_css_class(\"file-actions-expanded\")"));
        let fan = css_rule(
            CSS,
            ".file-actions.file-actions-dirty:hover .file-action-discard,",
        );
        assert!(fan.contains("min-width: 34px"));
        assert!(!fan.contains("max-width"));
        assert!(fan.contains(".file-actions-dirty.file-actions-expanded"));
        assert!(!CSS.contains(".file-actions:not(:hover):not(.file-actions-expanded)"));
        let trans = css_rule(CSS, ".file-actions button.flat {");
        assert!(trans.contains("min-width 160ms ease"));
        assert!(!trans.contains("max-width"));
        assert!(!fan.contains('#'));
    }

    #[test]
    fn t74_dirty_save_button_enter_sets_file_actions_expanded() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("connect_state_flags_changed"));
        assert!(EDITOR.contains("StateFlags::PRELIGHT"));
        assert!(EDITOR.contains("pane.sync_dirty()"));
        let fan = EDITOR.find("fn sync_file_actions_fanout").expect("fanout");
        let body = &EDITOR[fan..EDITOR.find("pub(crate) fn show_none").expect("show_none")];
        assert!(body.contains("file-actions-dirty"));
        assert!(body.contains("file-actions-expanded"));
        assert!(EDITOR.contains("discard.set_width_request(0)"));
        assert!(body.contains("set_width_request(-1)"));
        assert!(EDITOR.contains("file_actions.set_overflow(gtk::Overflow::Hidden)"));
    }

    #[test]
    fn t78_discard_fan_out_does_not_grow_path_sizer() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let fan = EDITOR.find("fn sync_file_actions_fanout").expect("fanout");
        let body = &EDITOR[fan..EDITOR.find("pub(crate) fn show_none").expect("show_none")];
        assert!(!body.contains("file_actions_sizer"));
        assert!(EDITOR.contains("file_actions.connect_state_flags_changed"));
        let refresh = EDITOR.find("fn refresh_file_actions_hot").expect("refresh");
        let refresh_body = &EDITOR[refresh..fan];
        assert!(refresh_body.contains("file_actions"));
        assert!(refresh_body.contains("StateFlags::PRELIGHT"));
        assert!(!CSS.contains(".file-actions-sizer.file-actions-expanded"));
        let sizer = css_rule(CSS, ".file-actions-sizer {");
        assert!(sizer.contains("min-width: 38px"));
        assert!(!sizer.contains('#'));
    }

    #[test]
    fn t79_file_chrome_matches_repo_tab_bar_pad() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(EDITOR.contains("const FILE_CHROME_TOP_PAD: i32 = 2"));
        assert!(EDITOR.contains("const FILE_CHROME_BOTTOM_PAD: i32 = 4"));
        assert!(EDITOR.contains("header_row.set_margin_top(FILE_CHROME_TOP_PAD)"));
        assert!(EDITOR.contains("header_row.set_margin_bottom(FILE_CHROME_BOTTOM_PAD)"));
        assert!(WINDOW.contains(".repo-tab-bar {"));
        assert!(WINDOW.contains("padding: 2px 8px 4px 8px;"));
    }

    #[test]
    fn t76_buffer_changed_calls_sync_dirty() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("let pane = Self").expect("pane");
        let body = &EDITOR[start
            ..EDITOR
                .find("pane.viewer_btn.connect_toggled")
                .expect("toggled")];
        assert!(body.contains("pane.buf.connect_changed"));
        assert!(body.contains("pane.sync_dirty()"));
        let before = &EDITOR[..start];
        assert!(
            !before.contains("buf.connect_changed"),
            "typing must not use a second changed handler that skips sync_dirty"
        );
    }

    #[test]
    fn t75_file_actions_css_uses_gtk_min_width_not_max_width() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let compact = css_rule(
            CSS,
            ".file-actions:not(.file-actions-expanded) .file-action-discard {",
        );
        assert!(compact.contains("min-width: 0"));
        assert!(!compact.contains("max-width"));
        let fan = css_rule(
            CSS,
            ".file-actions.file-actions-dirty.file-actions-expanded .file-action-discard {",
        );
        assert!(fan.contains("min-width: 34px"));
        assert!(!fan.contains("max-width"));
        let chip = css_rule(CSS, ".file-actions {");
        assert!(!chip.contains("overflow"));
        assert!(!CSS.contains(":has("));
        assert!(!fan.contains('#'));
    }

    #[test]
    fn t15_ctrl_f_stays_editor_find() {
        const CHROME: &str = include_str!("../app/chrome.rs");
        assert!(CHROME.contains("Find"));
        assert!(CHROME.contains("<Ctrl>f"));
        let tree_start = CHROME.find("title(\"Files\")").expect("tree group");
        let tree = &CHROME[tree_start..CHROME.find("title(\"History\")").unwrap_or(CHROME.len())];
        assert!(!tree.contains("Preview"));
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(!EDITOR.contains("add_shortcut") || !EDITOR.contains("Preview Find"));
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("markdown_page_showing"));
        assert!(WINDOW.contains("<Ctrl>f") || WINDOW.contains("open_find"));
    }

    #[test]
    fn t16_security_markdown_preview_is_gtk_not_webkit() {
        const SEC: &str = include_str!("../../SECURITY.md");
        let start = SEC.find("**Untrusted content**").expect("untrusted");
        let cell = &SEC[start..start + 800];
        assert!(cell.to_ascii_lowercase().contains("gtk"));
        assert!(cell.to_ascii_lowercase().contains("markdown"));
        assert!(cell.to_ascii_lowercase().contains("webkit"));
        assert!(cell.contains("not WebKit") || cell.contains("not a web"));
    }

    #[test]
    fn t17_fenced_preview_guesses_language_from_info() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("md_source_language"));
        assert!(body.contains("highlight_syntax(true)"));
        assert!(body.contains("set_language"));
        let resolver = EDITOR
            .find("fn md_source_language")
            .expect("md_source_language");
        let chunk = &EDITOR[resolver
            ..EDITOR
                .find("fn md_bind_fence_group_paper")
                .unwrap_or(resolver + 1800)];
        assert!(chunk.contains("LanguageManager"));
        assert!(chunk.contains(".language(&key)") || chunk.contains("mgr.language"));
        assert!(chunk.contains("guess_language"));
        assert!(chunk.contains("md_fence_lang_matches"));
        assert!(
            !chunk.contains("snippet."),
            "fence info-strings are language ids, not dummy snippet.ext files"
        );
    }

    #[test]
    fn t18_relative_image_jails_from_file_dir() {
        let tmp = tempfile::tempdir().expect("tmp");
        fs::create_dir_all(tmp.path().join("docs")).expect("docs");
        fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
        fs::write(tmp.path().join("docs/pic.png"), b"png").expect("png");
        let abs =
            resolve_md_image(tmp.path(), Path::new("docs/note.md"), "./pic.png").expect("relative");
        assert!(abs.ends_with("pic.png"));
        assert!(abs.starts_with(tmp.path()));
        let also = resolve_md_image(tmp.path(), Path::new("docs/note.md"), "pic.png");
        assert!(also.is_some());
    }

    #[test]
    fn t19_image_src_dotdot_absolute_git_http_omitted() {
        let tmp = tempfile::tempdir().expect("tmp");
        fs::create_dir_all(tmp.path().join("docs")).expect("docs");
        fs::create_dir_all(tmp.path().join(".git")).expect("git");
        fs::write(tmp.path().join("docs/note.md"), "#\n").expect("md");
        fs::write(tmp.path().join("root.png"), b"png").expect("root");
        fs::write(tmp.path().join(".git/x.png"), b"png").expect("gitpng");
        fs::write(tmp.path().join("docs/pic.png"), b"png").expect("pic");
        assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "../root.png").is_none());
        assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), "/tmp/x.png").is_none());
        assert!(resolve_md_image(tmp.path(), Path::new("docs/note.md"), ".git/x.png").is_none());
        assert!(
            resolve_md_image(tmp.path(), Path::new("docs/note.md"), "http://ex/a.png").is_none()
        );
        assert!(
            resolve_md_image(tmp.path(), Path::new("docs/note.md"), "https://ex/a.png").is_none()
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
        let body = &EDITOR[start..start + 2800];
        assert!(body.contains("resolve_md_image"));
        assert!(body.contains("Picture"));
    }

    #[test]
    fn t20_repo_md_css_no_hardcoded_rgb() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".repo-md {").expect(".repo-md");
        let chunk = &CSS[start..];
        assert!(chunk.contains(".repo-md-quote"));
        assert!(chunk.contains(".repo-md-code"));
        assert!(
            !chunk.contains('#'),
            "repo-md CSS must not hardcode RGB: {chunk}"
        );
    }

    #[test]
    fn t9_heading_classes_are_repo_md() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let arm_at = EDITOR.find("MdBlock::Heading { level").expect("heading");
        let arm = &EDITOR[arm_at..arm_at + 280];
        assert!(arm.contains("md_heading_class"));
        assert!(!arm.contains("title-1"));
        assert!(!arm.contains("title-2"));
        assert!(!arm.contains("title-3"));
        let start = EDITOR.find("fn md_heading_class").expect("heading class");
        let body = &EDITOR[start..start + 400];
        assert!(body.contains("repo-md-h1"));
        assert!(body.contains("repo-md-h2"));
        assert!(body.contains("repo-md-h3"));
        assert!(body.contains("repo-md-h4"));
        assert!(body.contains("repo-md-h5"));
        assert!(body.contains("repo-md-h6"));
    }

    #[test]
    fn t10_heading_css_underlines() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".repo-md-h1 {").expect("h1");
        let chunk = &CSS[start..];
        assert!(chunk.contains(".repo-md-h2 {"));
        assert!(chunk.contains(".repo-md-h3 {"));
        let h1 = css_rule(chunk, ".repo-md-h1 {");
        let h2 = css_rule(chunk, ".repo-md-h2 {");
        let h3 = css_rule(chunk, ".repo-md-h3 {");
        let h4 = css_rule(chunk, ".repo-md-h4 {");
        let h5 = css_rule(chunk, ".repo-md-h5 {");
        let h6 = css_rule(chunk, ".repo-md-h6 {");
        assert!(h1.contains("border-bottom"));
        assert!(h2.contains("border-bottom"));
        assert!(h3.contains("border-bottom"));
        assert!(!h4.contains("border-bottom"));
        assert!(!h5.contains("border-bottom"));
        assert!(!h6.contains("border-bottom"));
        assert!(h1.contains("@borders"));
        assert!(h2.contains("@borders"));
        assert!(h3.contains("alpha(@theme_fg_color"));
        assert!(h1.contains("padding-bottom: 0.35em"));
        assert!(h2.contains("padding-bottom: 0.35em"));
        assert!(h3.contains("padding-bottom: 0.28em"));
        assert!(h1.contains("font-size: 1.6em"));
        assert!(h2.contains("font-size: 1.3em"));
        assert!(h3.contains("font-size: 1.12em"));
        assert!(h4.contains("font-size: 1em"));
        assert!(h5.contains("font-size: 0.83em"));
        assert!(h6.contains("font-size: 0.67em"));
        let heads = css_rule(CSS, ".repo-md .repo-md-h1,");
        assert!(
            heads.contains("margin-top: 1.35em"),
            "heading top gap is 1.35em: {heads}"
        );
        assert!(
            heads.contains("margin-bottom: 0.45em"),
            "heading bottom gap is 0.45em: {heads}"
        );
        assert!(heads.contains("line-height: 1.3"));
        assert!(heads.contains("font-weight: 600"));
        let first = css_rule(CSS, ".repo-md > .repo-md-h1:first-child,");
        assert!(
            first.contains("margin-top: 0"),
            "first heading has no top margin: {first}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let box_at = EDITOR.find("let md_box = gtk::Box::new").expect("md_box");
        let box_line = &EDITOR[box_at..box_at + 80];
        assert!(
            box_line.contains("Vertical, 0"),
            "heading em margins must not stack on Box spacing: {box_line}"
        );
    }

    #[test]
    fn t11_inline_code_is_in_flow_markup() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
        let body = &EDITOR[start..EDITOR.find("fn md_code_colors").expect("colors")];
        assert!(body.contains("md_flow_label"));
        assert!(!body.contains("MdInline::Code(_)"));
        assert!(!EDITOR.contains("fn md_code_chip("));
        assert!(!EDITOR.contains("fn md_inline_row"));
        let markup = EDITOR.find("fn pango_inline_code").expect("pango code");
        let arm = &EDITOR[markup..EDITOR.find("fn inline_markup").expect("markup") + 400];
        assert!(
            arm.contains("font_family=\\\"Monospace\\\"")
                || arm.contains("font_family=\"Monospace\"")
        );
        assert!(EDITOR.contains("MdInline::Code"));
    }

    #[test]
    fn t12_inline_code_uses_theme_lookup_not_hbox() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_code_chip_mix").expect("chip mix");
        let body = &EDITOR[start..EDITOR.find("fn mix_rgba").expect("mix")];
        assert!(body.contains("lookup_color"));
        assert!(body.contains("view_bg_color"));
        assert!(body.contains("theme_fg_color"));
        assert!(body.contains("0.07"));
        assert!(body.contains("#c64600"));
        assert!(body.contains("#ffa348"));
        assert!(body.contains("#1d1d20"));
        assert!(body.contains("md_paper_matches_scheme"));
        assert!(body.contains("def:preprocessor"));
        assert!(body.contains("def:statement"));
        assert!(body.contains("sourceview_scheme_id"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".repo-md {").expect(".repo-md");
        let chunk = &CSS[start..];
        assert!(!chunk.contains(".repo-md-code-inline"));
        assert!(
            !chunk.contains('#'),
            "repo-md CSS must not hardcode RGB: {chunk}"
        );
    }

    #[test]
    fn t13_repo_md_css_named_colors_only() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".repo-md {").expect(".repo-md");
        let chunk = &CSS[start..];
        assert!(chunk.contains(".repo-md-h1"));
        assert!(chunk.contains(".repo-md-code"));
        for token in ["@theme_fg_color", "@borders", "alpha("] {
            assert!(chunk.contains(token), "missing {token}");
        }
        assert!(
            !chunk.contains('#'),
            "repo-md CSS must not hardcode RGB: {chunk}"
        );
        assert!(!chunk.contains("rgb("));
    }

    #[test]
    fn t15_fence_wrap_mode_none() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..start + 1800];
        assert!(body.contains("WrapMode::None"));
        assert!(!body.contains("WrapMode::Char"));
    }

    #[test]
    fn t16_fence_radius_and_lang_label() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let rule = css_rule(CSS, ".repo-md-code {");
        assert!(rule.contains("border-radius"));
        let fence = css_rule(CSS, ".repo-md-fence {");
        assert!(
            fence.contains("alpha(@theme_fg_color"),
            "language header band must keep the fence tint: {fence}"
        );
        let lang = css_rule(CSS, ".repo-md-code-lang {");
        assert!(
            lang.contains("padding: 4px 8px 0 8px"),
            "language header padding must stay: {lang}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("repo-md-code-lang"));
        assert!(body.contains("language"));
    }

    #[test]
    fn t27_fence_header_group_border_matches_fill() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let fence = css_rule(CSS, ".repo-md-fence {");
        let lang = css_rule(CSS, ".repo-md-code-lang {");
        assert!(
            fence.contains("background-color: alpha(@theme_fg_color, 0.06)"),
            "header group fill: {fence}"
        );
        assert!(
            fence.contains("border: 1px solid alpha(@theme_fg_color, 0.06)"),
            "header group border must match fill: {fence}"
        );
        assert!(
            !lang.contains("border:"),
            "language label is not the header group: {lang}"
        );
        assert!(
            !fence.contains('#'),
            "header group CSS must not hardcode RGB: {fence}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        let fence_at = body.find("repo-md-fence").expect("fence class");
        let scroll_at = body.find("ScrolledWindow").expect("scroll");
        assert!(
            fence_at < scroll_at,
            "repo-md-fence must be the top-level host, not the code group"
        );
    }

    #[test]
    fn t25_fence_group_fill_matches_code_paper() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let code = css_rule(CSS, ".repo-md-code {");
        assert!(
            !code.contains("alpha(@theme_fg_color"),
            "code group must not use the header tint: {code}"
        );
        assert!(code.contains("@view_bg_color") || code.contains("background-color"));
        assert!(CSS.contains("textview.repo-md-code-view"));
        assert!(CSS.contains("textview.repo-md-code-view > text"));
        let start = CSS.find("textview.repo-md-code-view").expect("view css");
        let chunk = &CSS[start..];
        let block = &chunk[..chunk.find(".repo-md-table").unwrap_or(400)];
        assert!(block.contains("transparent"));
        assert!(
            !block.contains('#'),
            "fence view CSS must not hardcode RGB: {block}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("repo-md-code-view"));
        assert!(body.contains("md_bind_fence_group_paper"));
        assert!(body.contains("style(\"text\")"));
        assert!(body.contains("Overflow::Hidden"));
        let scroll_at = body.find("ScrolledWindow").expect("scroll");
        let code_at = body.find("\"repo-md-code\"").expect("code class");
        assert!(
            code_at < scroll_at,
            "paper/radius/pad sit on the SourceView, not the scroller: {body}"
        );
        assert!(body.contains("textview.repo-md-code"));
        assert!(body.contains("md_css_color_token"));
    }

    #[test]
    fn t28_fence_header_copy_icon_and_copied_flash() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("fn md_fence_header"));
        assert!(body.contains("fn md_fence_copy_button"));
        assert!(body.contains("edit-copy-symbolic"));
        assert!(body.contains("repo-md-copy"));
        assert!(body.contains("Copied"));
        assert!(body.contains("clipboard"));
        assert!(body.contains("set_text"));
        assert!(body.contains("1600"));
        assert!(body.contains("Crossfade"));
        assert!(body.contains("md_copy_fence_text"));
        assert!(
            !body.to_ascii_lowercase().contains("webkit"),
            "fence copy must stay GTK, not WebKit"
        );
        let header = &body[body.find("fn md_fence_header").expect("header")..];
        let copy_at = header.find("md_fence_copy_button").expect("copy in header");
        let rest = &body[body.find("fn md_fence_view").expect("view")..];
        assert!(rest.contains("md_fence_header"));
        assert!(copy_at < header.find("bar.upcast()").unwrap_or(header.len()));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let copy = css_rule(CSS, ".repo-md-copy {");
        assert!(
            copy.contains("alpha(@theme_fg_color, 0.55)"),
            "idle copy icon must match language-header ink: {copy}"
        );
        assert!(
            !copy.contains('#'),
            "copy CSS must not hardcode RGB: {copy}"
        );
        let hover = css_rule(CSS, ".repo-md-copy:hover {");
        assert!(hover.contains("alpha(@theme_fg_color, 0.08)"));
        assert!(hover.contains("@theme_fg_color"));
        let flash = css_rule(CSS, ".repo-md-copy.copied {");
        assert!(flash.contains("animation:"));
        assert!(CSS.contains("@keyframes repo-md-copied"));
        let label = css_rule(CSS, ".repo-md-copied-label {");
        assert!(label.contains("@success_color"));
        let lang = css_rule(CSS, ".repo-md-code-lang {");
        assert!(
            !lang.contains("edit-copy"),
            "copy icon belongs on the header bar, not the language label"
        );
    }

    #[test]
    fn t29_fence_syntax_uses_sourceview_language_id() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_fence_view").expect("md_fence_view");
        let body = &EDITOR[start..EDITOR.find("fn md_table_widget").expect("table")];
        assert!(body.contains("highlight_syntax(true)"));
        assert!(body.contains("bind_sourceview_scheme"));
        assert!(body.contains("md_source_language"));
        assert!(EDITOR.contains("fn md_fence_lang_matches"));
        assert!(EDITOR.contains("fn md_fence_lang_alias"));
        assert!(EDITOR.contains("\"bash\""));
        assert!(
            !body.contains("snippet."),
            "do not guess fence language from snippet.{{info}}"
        );
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let page = css_rule(CSS, ".repo-md {");
        assert!(
            !page.lines().any(|line| line.trim().starts_with("color:")),
            "page color inherits onto GtkSourceView and flattens token colors: {page}"
        );
        let labels = css_rule(CSS, ".repo-md label {");
        assert!(labels.contains("color: @theme_fg_color"));
        let text = css_rule(CSS, "textview.repo-md-code-view > text {");
        assert!(text.contains("background-color: transparent"));
        assert!(
            !text.lines().any(|line| line.trim().starts_with("color:")),
            "CSS color on the text node overrides SourceView tags: {text}"
        );
    }

    #[test]
    fn t24_prose_line_height_not_code() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let prose = css_rule(CSS, ".repo-md label {");
        assert!(prose.contains("line-height: 1.6"));
        let code = css_rule(CSS, ".repo-md-code {");
        assert!(
            !code.contains("line-height: 1.6"),
            "fenced code must not use prose leading: {code}"
        );
    }

    #[test]
    fn t17_table_paints_gtk_grid() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        assert!(EDITOR.contains("MdBlock::Table"));
        assert!(EDITOR.contains("fn md_table_widget"));
        let start = EDITOR.find("fn md_table_widget").expect("table widget");
        let body = &EDITOR[start..start + 900];
        assert!(body.contains("gtk::Grid"));
        assert!(body.contains("repo-md-table"));
    }

    #[test]
    fn t18_table_header_body_css_classes() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_table_cell").expect("table cell");
        let body = &EDITOR[start..start + 600];
        assert!(body.contains("repo-md-th"));
        assert!(body.contains("repo-md-td"));
        const CSS: &str = include_str!("../../data/theme-selector.css");
        assert!(CSS.contains(".repo-md-th"));
        assert!(CSS.contains(".repo-md-td"));
    }

    #[test]
    fn t19_table_align_xalign() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_align_xalign").expect("xalign");
        let body = &EDITOR[start..start + 280];
        assert!(body.contains("0.0"));
        assert!(body.contains("0.5"));
        assert!(body.contains("1.0"));
        assert!(body.contains("MdAlign::Left"));
        assert!(body.contains("MdAlign::Center"));
        assert!(body.contains("MdAlign::Right"));
    }

    #[test]
    fn t20_table_css_named_and_image_jail() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let start = CSS.find(".repo-md-table {").expect("table css");
        let chunk = &CSS[start..];
        assert!(chunk.contains(".repo-md-th"));
        assert!(chunk.contains(".repo-md-td"));
        assert!(
            !chunk.contains('#'),
            "table CSS must not hardcode RGB: {chunk}"
        );
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let inlines = EDITOR.find("fn md_inlines_widget").expect("inlines");
        let body = &EDITOR[inlines..inlines + 2800];
        assert!(body.contains("resolve_md_image"));
        assert!(body.contains("Picture"));
        let table = EDITOR.find("fn md_table_widget").expect("table");
        let table_body = &EDITOR[table..table + 1200];
        assert!(!table_body.contains("http://"));
        assert!(!table_body.contains("https://"));
    }

    #[test]
    fn t21_table_fills_columns_no_last_row_stretch() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_table_widget").expect("table widget");
        let body = &EDITOR[start..EDITOR.find("fn md_table_cell").expect("cell")];
        assert!(body.contains("hexpand(true)"));
        assert!(body.contains("vexpand(false)"));
        assert!(body.contains("halign(gtk::Align::Fill)"));
        assert!(body.contains("valign(gtk::Align::Start)"));
        assert!(body.contains("column_homogeneous(false)"));
        assert!(body.contains("md_table_column_count"));
        assert!(
            !body.contains("ScrolledWindow"),
            "table must not sit in a ScrolledWindow (min-height gap under the grid)"
        );
        let cell_at = EDITOR.find("fn md_table_cell").expect("cell");
        let cell = &EDITOR[cell_at..EDITOR.find("fn md_align_xalign").expect("xalign")];
        assert!(cell.contains("set_hexpand(true)"));
        assert!(cell.contains("set_vexpand(false)"));
        assert!(cell.contains("NaturalWrapMode::None"));
        assert!(cell.contains("repo-md-cell-end"));
        assert!(cell.contains("repo-md-row-end"));
        assert!(!cell.contains("set_hexpand(false)"));
    }

    #[test]
    fn t31_table_css_column_rules_are_physical() {
        const CSS: &str = include_str!("../../data/theme-selector.css");
        let cells = css_rule(CSS, ".repo-md-th,\n.repo-md-td {");
        assert!(
            cells.contains("border-right:"),
            "GTK CSS ignores border-inline-end, so column rules must be border-right: {cells}"
        );
        assert!(
            !cells.contains("border-inline-end"),
            "border-inline-end does not paint column lines: {cells}"
        );
        assert!(cells.contains("min-width: 0"));
        let end = css_rule(CSS, ".repo-md-cell-end {");
        assert!(end.contains("border-right: none"));
        let row_end = css_rule(CSS, ".repo-md-row-end {");
        assert!(row_end.contains("border-bottom: none"));
        let table = css_rule(CSS, ".repo-md-table {");
        assert!(table.contains("min-width: 0"));
        assert!(
            !table.contains('#'),
            "table CSS must not hardcode RGB: {table}"
        );
    }

    #[test]
    fn t22_inline_code_stays_in_flow() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR.find("fn md_inlines_widget").expect("inlines");
        let body = &EDITOR[start..EDITOR.find("struct MdCodeColors").expect("colors")];
        assert!(body.contains("md_flow_label"));
        assert!(!body.contains("Orientation::Horizontal"));
        let shell = EDITOR.find("fn md_label_shell").expect("shell");
        let wrap = &EDITOR[shell..shell + 400];
        assert!(wrap.contains("wrap(true)"));
        assert!(wrap.contains("WrapMode::WordChar"));
    }

    #[test]
    fn t23_markdown_preview_constrains_width() {
        const EDITOR: &str = include_str!("../worktree/editor.rs");
        let start = EDITOR
            .find("md_box.add_css_class(\"repo-md\")")
            .expect("repo-md");
        let body = &EDITOR[start..start + 500];
        assert!(body.contains("hscrollbar_policy(gtk::PolicyType::Never)"));
        assert!(!body.contains("hscrollbar_policy(gtk::PolicyType::Automatic)"));
    }

    fn css_rule<'a>(css: &'a str, opener: &str) -> &'a str {
        let start = css.find(opener).expect(opener);
        let rest = &css[start..];
        let end = rest.find('}').expect("rule close");
        &rest[..=end]
    }
}
