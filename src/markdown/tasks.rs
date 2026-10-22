//! Flip one Markdown task marker in the source.
//!
//! Offsets are bytes. The marker is `[ ]`, `[x]`, or `[X]` after a list
//! marker. A byte that is not inside that marker is left unchanged.

/// One replacement of `text[start..end]`. `caret` is a byte offset in the result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct TaskEdit {
    pub changed: bool,
    pub start: usize,
    pub end: usize,
    pub insert: String,
    pub caret: usize,
}

/// Flip the task marker that contains `at`.
/// `- [ ]` becomes `- [x]`, and `- [x]` or `- [X]` becomes `- [ ]`.
#[must_use]
pub(crate) fn toggle_task(text: &str, at: usize) -> TaskEdit {
    let at = snap_byte(text, at);
    if at >= text.len() || yaml_covers(text, at) || fence_covers(text, at) {
        return unchanged(at);
    }
    let (line_start, line_end) = line_span(text, at);
    let line = &text[line_start..line_end];
    let skip = usize::from(line.starts_with('\u{feff}')) * 3;
    let Some(bracket) = task_bracket(&line[skip..]) else {
        return unchanged(at);
    };
    let start = line_start + skip + bracket;
    let end = start + 3;
    if at < start || at >= end || end > text.len() {
        return unchanged(at);
    }
    let insert = if text.as_bytes()[start + 1] == b' ' {
        "[x]"
    } else {
        "[ ]"
    };
    TaskEdit {
        changed: true,
        start,
        end,
        insert: insert.to_string(),
        caret: start + insert.len(),
    }
}

fn line_span(text: &str, at: usize) -> (usize, usize) {
    let start = text[..at].rfind('\n').map_or(0, |index| index + 1);
    let end = text[at..]
        .find(['\n', '\r'])
        .map_or(text.len(), |index| at + index);
    (start, end)
}

/// Index of `[` on a task line, after any quote prefix and list marker.
fn task_bracket(line: &str) -> Option<usize> {
    let bytes = line.as_bytes();
    let mut index = 0usize;
    loop {
        let mut next = index;
        let mut spaces = 0usize;
        while next < bytes.len() && bytes[next] == b' ' && spaces < 3 {
            next += 1;
            spaces += 1;
        }
        if next < bytes.len() && bytes[next] == b'>' {
            next += 1;
            if next < bytes.len() && bytes[next] == b' ' {
                next += 1;
            }
            index = next;
            continue;
        }
        break;
    }
    while index < bytes.len() && bytes[index] == b' ' {
        index += 1;
    }
    if index >= bytes.len() {
        return None;
    }
    let rest = &bytes[index..];
    let marker = list_marker_len(rest)?;
    if marker >= rest.len() || rest[marker] != b' ' {
        return None;
    }
    let mut box_at = marker + 1;
    let mut pad = 0usize;
    while box_at < rest.len() && rest[box_at] == b' ' && pad < 3 {
        box_at += 1;
        pad += 1;
    }
    if box_at + 3 >= rest.len()
        || rest[box_at] != b'['
        || rest[box_at + 2] != b']'
        || !matches!(rest[box_at + 1], b' ' | b'x' | b'X')
        || !matches!(rest[box_at + 3], b' ' | b'\t')
    {
        return None;
    }
    Some(index + box_at)
}

fn list_marker_len(rest: &[u8]) -> Option<usize> {
    if matches!(rest.first(), Some(b'-' | b'+' | b'*')) {
        return Some(1);
    }
    let mut digits = 0usize;
    while digits < rest.len() && digits < 9 && rest[digits].is_ascii_digit() {
        digits += 1;
    }
    if digits == 0 || digits >= rest.len() || !matches!(rest[digits], b'.' | b')') {
        return None;
    }
    Some(digits + 1)
}

fn yaml_covers(text: &str, at: usize) -> bool {
    let bom = usize::from(text.starts_with('\u{feff}')) * 3;
    let body = &text[bom..];
    let Some((_, rest)) = crate::markdown::front_matter::split_yaml_front_matter(body) else {
        return false;
    };
    at < bom + (body.len() - rest.len())
}

fn fence_covers(text: &str, at: usize) -> bool {
    let mut open: Option<(u8, usize)> = None;
    let mut pos = 0usize;
    for line in text.split_inclusive('\n') {
        let end = pos + line.len();
        let body = line.trim_end_matches(['\n', '\r']);
        let was_open = open.is_some();
        if let Some((mark, len)) = open {
            if let Some((ch, n)) = fence_mark(body) {
                if ch == mark && n >= len && fence_info(body, n).is_empty() {
                    open = None;
                }
            }
        } else if let Some(mark) = fence_mark(body) {
            open = Some(mark);
        }
        if at < end {
            return was_open && open.is_some();
        }
        pos = end;
    }
    false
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

fn unchanged(at: usize) -> TaskEdit {
    TaskEdit {
        changed: false,
        start: at,
        end: at,
        insert: String::new(),
        caret: at,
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

#[cfg(test)]
#[path = "tasks_tests.rs"]
mod tasks_tests;
