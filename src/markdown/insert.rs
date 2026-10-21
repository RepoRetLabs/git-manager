//! Markdown text to insert at the caret.
//!
//! Each function is the whole insertion. The editor makes that one undo step.
//! A fence uses the same opener and closer as list continuation.

/// One bullet. The next Enter continues it.
#[must_use]
pub(crate) fn bullet() -> &'static str {
    "- "
}

/// One numbered item. The next Enter continues it.
#[must_use]
pub(crate) fn numbered() -> &'static str {
    "1. "
}

/// One empty task. The next Enter continues it.
#[must_use]
pub(crate) fn task() -> &'static str {
    "- [ ] "
}

/// A two-column table: header, separator, and one body row.
/// Every row starts with `|` so a paragraph is interrupted.
#[must_use]
pub(crate) fn table() -> &'static str {
    "|  |  |\n| --- | --- |\n|  |  |"
}

/// Header, separator, then `rows - 1` body rows. `rows` counts the header.
/// A 3×2 is three columns, one header, and one body row. Clamped to 5×5.
/// Empty cells. Every row starts with `|`.
#[must_use]
pub(crate) fn table_sized(columns: usize, rows: usize) -> String {
    let columns = columns.clamp(1, 5);
    let rows = rows.clamp(1, 5);
    if columns == 2 && rows == 2 {
        return table().to_string();
    }
    let mut out = table_line(columns, "  ");
    out.push('\n');
    out.push_str(&table_line(columns, " --- "));
    for _ in 1..rows {
        out.push('\n');
        out.push_str(&table_line(columns, "  "));
    }
    out
}

fn table_line(columns: usize, cell: &str) -> String {
    let mut line = String::new();
    for _ in 0..columns {
        line.push('|');
        line.push_str(cell);
    }
    line.push('|');
    line
}

/// `true` when the line under `caret` is already a table row.
/// A row is a trimmed line that starts with `|` and has another `|`.
#[must_use]
pub(crate) fn on_table_row(text: &str, caret: usize) -> bool {
    let caret = snap_byte(text, caret);
    let start = text[..caret].rfind('\n').map_or(0, |index| index + 1);
    let end = text[caret..]
        .find('\n')
        .map_or(text.len(), |index| caret + index);
    let line = text[start..end].trim();
    let pipes = line.bytes().filter(|byte| *byte == b'|').count();
    line.starts_with('|') && pipes >= 2
}

/// `true` when `caret` is on the opening fence, in the body, or on the closer.
/// An unclosed fence runs through the end of the text.
#[must_use]
pub(crate) fn in_fence(text: &str, caret: usize) -> bool {
    let caret = snap_byte(text, caret);
    fence_spans(text)
        .iter()
        .any(|&(start, end, unclosed)| covers(caret, start, end, unclosed, text.len()))
}

fn covers(caret: usize, start: usize, end: usize, unclosed: bool, text_len: usize) -> bool {
    if caret < start {
        return false;
    }
    if unclosed && end == text_len {
        caret <= text_len
    } else {
        caret < end
    }
}

fn snap_byte(text: &str, mut index: usize) -> usize {
    if index > text.len() {
        return text.len();
    }
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

/// `(start, end, unclosed)`. `end` is the byte after the closer, or the text length.
fn fence_spans(text: &str) -> Vec<(usize, usize, bool)> {
    let mut spans = Vec::new();
    let mut fence: Option<(u8, usize, usize)> = None;
    let mut line_start = 0usize;
    for line in text.split_inclusive('\n') {
        let line_end = line_start + line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        if let Some((open_ch, open_len, open_at)) = fence {
            if let Some((ch, len)) = fence_mark(body) {
                if ch == open_ch && len >= open_len && fence_info(body, len).is_empty() {
                    spans.push((open_at, line_end, false));
                    fence = None;
                }
            }
        } else if let Some((ch, len)) = fence_mark(body) {
            fence = Some((ch, len, line_start));
        }
        line_start = line_end;
    }
    if let Some((_, _, open_at)) = fence {
        spans.push((open_at, text.len(), true));
    }
    spans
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
    if len < 3 || (ch == b'`' && rest[len..].contains('`')) {
        return None;
    }
    Some((ch, len))
}

fn fence_info(body: &str, len: usize) -> &str {
    let col = body.bytes().take_while(|byte| *byte == b' ').count();
    body[col + len..].trim()
}

#[cfg(test)]
#[path = "insert_tests.rs"]
mod insert_tests;
