//! Toggle asterisk italic and bold on a UTF-8 string.
//!
//! Offsets are bytes, not characters. An empty range is a caret.
//! The edit is one replacement. It does not parse the file for preview.

/// Italic (`*`) or bold (`**`). Underscores are ordinary characters.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MarkKind {
    Italic,
    Bold,
}

/// One replacement of `text[start..end]` plus the selection in the result.
/// `start`, `end`, `sel_start`, and `sel_end` are byte offsets.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct MarkEdit {
    pub changed: bool,
    pub start: usize,
    pub end: usize,
    pub insert: String,
    pub sel_start: usize,
    pub sel_end: usize,
}

struct Span {
    start: usize,
    end: usize,
    markers: u8,
    content_start: usize,
    content_end: usize,
}

struct Delim {
    pos: usize,
    len: u8,
    can_open: bool,
    can_close: bool,
}

/// Toggle `kind` on `text`. `start` and `end` are byte offsets.
/// A caret toggles only the span that contains it. A selection is required
/// to change more than one span.
#[must_use]
pub(crate) fn toggle_mark(text: &str, start: usize, end: usize, kind: MarkKind) -> MarkEdit {
    let start = snap_byte(text, start);
    let end = snap_byte(text, end);
    let (start, end) = if start <= end {
        (start, end)
    } else {
        (end, start)
    };
    let protected = protected_ranges(text);
    if range_in_protected(start, end, &protected) {
        return unchanged(start, end);
    }
    let spans = emphasis_spans(text, &protected);
    if start == end {
        toggle_caret(text, start, kind, &spans)
    } else {
        toggle_selection(text, start, end, kind, &spans)
    }
}

fn unchanged(start: usize, end: usize) -> MarkEdit {
    MarkEdit {
        changed: false,
        start,
        end,
        insert: String::new(),
        sel_start: start,
        sel_end: end,
    }
}

fn kind_bit(kind: MarkKind) -> u8 {
    match kind {
        MarkKind::Italic => 1,
        MarkKind::Bold => 2,
    }
}

fn placeholder(kind: MarkKind) -> &'static str {
    match kind {
        MarkKind::Italic => "italic",
        MarkKind::Bold => "bold",
    }
}

fn has_kind(markers: u8, kind: MarkKind) -> bool {
    markers & kind_bit(kind) != 0
}

fn toggle_markers(markers: u8, kind: MarkKind) -> u8 {
    let bit = kind_bit(kind);
    if markers & bit == 0 {
        markers + bit
    } else {
        markers - bit
    }
}

fn wrap_markers(content: &str, markers: u8) -> String {
    if markers == 0 {
        return content.to_string();
    }
    let stars = "*".repeat(usize::from(markers));
    format!("{stars}{content}{stars}")
}

fn toggle_caret(text: &str, caret: usize, kind: MarkKind, spans: &[Span]) -> MarkEdit {
    if let Some(span) = span_at_caret(spans, caret) {
        return replace_span(text, span, toggle_markers(span.markers, kind));
    }
    let word = placeholder(kind);
    let markers = kind_bit(kind);
    let insert = wrap_markers(word, markers);
    let sel_start = caret + usize::from(markers);
    MarkEdit {
        changed: true,
        start: caret,
        end: caret,
        insert,
        sel_start,
        sel_end: sel_start + word.len(),
    }
}

fn toggle_selection(
    text: &str,
    start: usize,
    end: usize,
    kind: MarkKind,
    spans: &[Span],
) -> MarkEdit {
    if let Some(span) = span_containing(spans, start, end) {
        return replace_span(text, span, toggle_markers(span.markers, kind));
    }
    let (start, end) = expand_over_spans(spans, start, end);
    if let Some(span) = span_containing(spans, start, end) {
        return replace_span(text, span, toggle_markers(span.markers, kind));
    }
    let peeled = peel_kind(text, start, end, spans, kind);
    let markers = kind_bit(kind);
    let insert = wrap_markers(&peeled, markers);
    let sel_start = start + usize::from(markers);
    finish(
        text,
        start,
        end,
        insert,
        sel_start,
        sel_start + peeled.len(),
    )
}

fn replace_span(text: &str, span: &Span, markers: u8) -> MarkEdit {
    let content = &text[span.content_start..span.content_end];
    let insert = wrap_markers(content, markers);
    let sel_start = span.start + usize::from(markers);
    finish(
        text,
        span.start,
        span.end,
        insert,
        sel_start,
        sel_start + content.len(),
    )
}

fn finish(
    text: &str,
    start: usize,
    end: usize,
    insert: String,
    sel_start: usize,
    sel_end: usize,
) -> MarkEdit {
    let mut next = String::with_capacity(text.len() - (end - start) + insert.len());
    next.push_str(&text[..start]);
    next.push_str(&insert);
    next.push_str(&text[end..]);
    if next == text {
        return unchanged(start, end);
    }
    MarkEdit {
        changed: true,
        start,
        end,
        insert,
        sel_start,
        sel_end,
    }
}

fn span_at_caret(spans: &[Span], caret: usize) -> Option<&Span> {
    spans
        .iter()
        .filter(|span| span.start < caret && caret < span.end)
        .min_by_key(|span| span.end - span.start)
}

fn span_containing(spans: &[Span], start: usize, end: usize) -> Option<&Span> {
    spans
        .iter()
        .filter(|span| span.start <= start && end <= span.end)
        .min_by_key(|span| span.end - span.start)
}

fn expand_over_spans(spans: &[Span], mut start: usize, mut end: usize) -> (usize, usize) {
    loop {
        let mut moved = false;
        for span in spans {
            if span.end > start && span.start < end {
                if span.start < start {
                    start = span.start;
                    moved = true;
                }
                if span.end > end {
                    end = span.end;
                    moved = true;
                }
            }
        }
        if !moved {
            break;
        }
    }
    (start, end)
}

fn peel_kind(text: &str, start: usize, end: usize, spans: &[Span], kind: MarkKind) -> String {
    let mut chosen: Vec<&Span> = spans
        .iter()
        .filter(|span| span.start >= start && span.end <= end && has_kind(span.markers, kind))
        .filter(|span| {
            !spans.iter().any(|parent| {
                parent.start >= start
                    && parent.end <= end
                    && parent.start < span.start
                    && span.end < parent.end
                    && has_kind(parent.markers, kind)
            })
        })
        .collect();
    chosen.sort_by_key(|span| span.start);
    let mut out = String::new();
    let mut cursor = start;
    for span in chosen {
        if span.start < cursor {
            continue;
        }
        out.push_str(&text[cursor..span.start]);
        let content = &text[span.content_start..span.content_end];
        let markers = span.markers - kind_bit(kind);
        out.push_str(&wrap_markers(content, markers));
        cursor = span.end;
    }
    out.push_str(&text[cursor..end]);
    out
}

fn emphasis_spans(text: &str, protected: &[(usize, usize)]) -> Vec<Span> {
    let delims = delimiters(text, protected);
    let mut spans = Vec::new();
    let mut stack: Vec<usize> = Vec::new();
    for (index, delim) in delims.iter().enumerate() {
        let mut used = false;
        if delim.can_close {
            if let Some(found) = stack.iter().rposition(|&open_at| {
                let open = &delims[open_at];
                open.len == delim.len
                    && open.can_open
                    && !has_blank_line(&text[open.pos + usize::from(open.len)..delim.pos])
            }) {
                let open = &delims[stack[found]];
                spans.push(Span {
                    start: open.pos,
                    end: delim.pos + usize::from(delim.len),
                    markers: delim.len,
                    content_start: open.pos + usize::from(open.len),
                    content_end: delim.pos,
                });
                stack.truncate(found);
                used = true;
            }
        }
        if !used && delim.can_open {
            stack.push(index);
        }
    }
    spans
}

fn delimiters(text: &str, protected: &[(usize, usize)]) -> Vec<Delim> {
    let bytes = text.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    while index < bytes.len() {
        if let Some(end) = covered_end(index, protected) {
            index = end;
            continue;
        }
        if bytes[index] != b'*' {
            index += 1;
            continue;
        }
        if index > 0 && bytes[index - 1] == b'\\' {
            index += 1;
            continue;
        }
        let start = index;
        while index < bytes.len() && bytes[index] == b'*' && covered_end(index, protected).is_none()
        {
            index += 1;
        }
        let len = index - start;
        if (1..=3).contains(&len) {
            let prev = prev_char(text, start);
            let next = text[index..].chars().next();
            let can_close = prev.is_some_and(|ch| !ch.is_whitespace());
            let can_open = next.is_some_and(|ch| !ch.is_whitespace());
            if can_open || can_close {
                out.push(Delim {
                    pos: start,
                    len: u8::try_from(len).unwrap_or(0),
                    can_open,
                    can_close,
                });
            }
        }
    }
    out
}

/// A byte inside a character moves back to that character's first byte.
fn snap_byte(text: &str, mut index: usize) -> usize {
    if index > text.len() {
        return text.len();
    }
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    index
}

fn prev_char(text: &str, pos: usize) -> Option<char> {
    if pos == 0 {
        return None;
    }
    let mut index = pos - 1;
    while index > 0 && !text.is_char_boundary(index) {
        index -= 1;
    }
    text[index..pos].chars().next()
}

fn covered_end(index: usize, protected: &[(usize, usize)]) -> Option<usize> {
    protected
        .iter()
        .find_map(|&(start, end)| (index >= start && index < end).then_some(end))
}

fn has_blank_line(text: &str) -> bool {
    let bytes = text.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] == b'\n' {
            let mut next = index + 1;
            while next < bytes.len() && (bytes[next] == b' ' || bytes[next] == b'\t') {
                next += 1;
            }
            if next < bytes.len() && bytes[next] == b'\n' {
                return true;
            }
        }
        index += 1;
    }
    false
}

fn range_in_protected(start: usize, end: usize, protected: &[(usize, usize)]) -> bool {
    if start == end {
        return protected
            .iter()
            .any(|&(from, to)| from <= start && start < to);
    }
    protected.iter().any(|&(from, to)| start < to && end > from)
}

fn protected_ranges(text: &str) -> Vec<(usize, usize)> {
    let fences = fence_ranges(text);
    let mut ranges = fences.clone();
    ranges.extend(code_ranges(text, &fences));
    ranges
}

fn fence_ranges(text: &str) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut open_at = None;
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let body = line.trim_end_matches(['\n', '\r']);
        if is_fence_line(body) {
            if let Some(start) = open_at.take() {
                ranges.push((start, line_start + line.len()));
            } else {
                open_at = Some(line_start);
            }
        }
        line_start += line.len();
    }
    if let Some(start) = open_at {
        ranges.push((start, text.len()));
    }
    ranges
}

fn is_fence_line(line: &str) -> bool {
    let rest = line.trim_start_matches(' ');
    let indent = line.len() - rest.len();
    indent <= 3 && rest.starts_with("```")
}

fn code_ranges(text: &str, fences: &[(usize, usize)]) -> Vec<(usize, usize)> {
    let mut ranges = Vec::new();
    let mut line_start = 0;
    for line in text.split_inclusive('\n') {
        let body_len = line.trim_end_matches(['\n', '\r']).len();
        let inside = fences
            .iter()
            .any(|&(start, end)| line_start >= start && line_start < end);
        if !inside {
            push_code_spans(
                &text[line_start..line_start + body_len],
                line_start,
                &mut ranges,
            );
        }
        line_start += line.len();
    }
    ranges
}

fn push_code_spans(line: &str, base: usize, ranges: &mut Vec<(usize, usize)>) {
    let bytes = line.as_bytes();
    let mut index = 0;
    while index < bytes.len() {
        if bytes[index] != b'`' {
            index += 1;
            continue;
        }
        let open = index;
        while index < bytes.len() && bytes[index] == b'`' {
            index += 1;
        }
        let len = index - open;
        let mut scan = index;
        let mut closer = None;
        while scan < bytes.len() {
            if bytes[scan] != b'`' {
                scan += 1;
                continue;
            }
            let close = scan;
            while scan < bytes.len() && bytes[scan] == b'`' {
                scan += 1;
            }
            if scan - close == len {
                closer = Some(scan);
                break;
            }
        }
        if let Some(end) = closer {
            ranges.push((base + open, base + end));
            index = end;
        }
    }
}

#[cfg(test)]
#[path = "marks_tests.rs"]
mod marks_tests;
