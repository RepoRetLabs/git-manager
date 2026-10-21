//! Continue a Markdown list on Enter, and nest a list item on Tab.
//!
//! Offsets are bytes, not characters. `enter_list` returns `changed: false`
//! when Enter is not a list edit, so the widget can insert the newline.
//! `nest_lines` returns `changed: false` when Tab is not on a list item, so
//! the widget can insert two spaces at the caret. A child marker is indented
//! two spaces past its parent. Numbers follow the first marker of that list.
//! An empty marker drops one indent level in place.

/// One replacement of `text[start..end]`. `caret` is a byte offset in the result.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) struct ListEdit {
    pub changed: bool,
    pub start: usize,
    pub end: usize,
    pub insert: String,
    pub caret: usize,
}

/// Enter at `caret`. A plain line, a fence, and a line that is not a marker
/// return `changed: false`.
#[must_use]
pub(crate) fn enter_list(text: &str, caret: usize) -> ListEdit {
    let caret = snap_byte(text, caret);
    let rows = split_rows(text);
    let index = row_for(&rows, caret);
    let row = rows[index];
    let Some(item) = row.item else {
        return unchanged(caret);
    };
    let content = &text[item.content..row.end];
    if content.trim().is_empty() {
        demote(text, &rows, index, row, item)
    } else {
        continue_item(text, &rows, index, row, item, caret)
    }
}

/// Two spaces, not a tab character. A list nest uses this. Any other Tab in
/// the Files source view inserts it at the caret.
#[must_use]
pub(crate) fn tab_indent() -> &'static str {
    "  "
}

/// Tab on a list item. Each list line in `start..end` gains two spaces, so
/// the marker moves with the line. A caret uses its line. No list item in
/// range returns `changed: false`.
#[must_use]
pub(crate) fn nest_lines(text: &str, start: usize, end: usize) -> ListEdit {
    let mut start = snap_byte(text, start);
    let mut end = snap_byte(text, end);
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    let rows = split_rows(text);
    let (first, last, focus) = if start == end {
        let index = row_for(&rows, start);
        (index, index, start)
    } else {
        (row_for(&rows, start), row_for(&rows, end - 1), end)
    };
    let nested = (first..=last)
        .filter(|index| rows[*index].item.is_some())
        .count();
    if nested == 0 {
        return unchanged(focus);
    }
    let range_start = rows[first].start;
    let range_end = rows[last].end;
    let mut insert = String::new();
    for index in first..=last {
        let row = rows[index];
        if row.item.is_some() {
            insert.push_str(tab_indent());
        }
        insert.push_str(&text[row.start..row.end]);
        if index != last {
            insert.push_str(&text[row.end..rows[index + 1].start]);
        }
    }
    ListEdit {
        changed: true,
        start: range_start,
        end: range_end,
        insert,
        caret: focus + nested * tab_indent().len(),
    }
}

/// Which marker a selection prefixes. The strings match the caret inserts.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum PrefixKind {
    Bullet,
    Numbered,
    Task,
}

/// Prefix every line touched by `start..end`. One replacement, so one undo.
/// A line that already has that marker stays as it is. Numbers on new lines
/// count `1.` `2.` `3.`. An empty range does not change the text.
#[must_use]
pub(crate) fn prefix_lines(text: &str, start: usize, end: usize, kind: PrefixKind) -> ListEdit {
    let mut start = snap_byte(text, start);
    let mut end = snap_byte(text, end);
    if start > end {
        std::mem::swap(&mut start, &mut end);
    }
    if start == end {
        return unchanged(start);
    }
    let rows = split_rows(text);
    let first = row_for(&rows, start);
    let last = row_for(&rows, end - 1);
    let range_start = rows[first].start;
    let range_end = rows[last].end;
    let mut insert = String::new();
    let mut number = 1u64;
    for index in first..=last {
        let row = rows[index];
        let body = &text[row.start..row.end];
        if !already_prefixed(body, kind) {
            insert.push_str(&prefix_marker(kind, number));
            if kind == PrefixKind::Numbered {
                number += 1;
            }
        }
        insert.push_str(body);
        if index != last {
            insert.push_str(&text[row.end..rows[index + 1].start]);
        }
    }
    ListEdit {
        changed: true,
        start: range_start,
        end: range_end,
        caret: range_start + insert.len(),
        insert,
    }
}

fn prefix_marker(kind: PrefixKind, number: u64) -> String {
    match kind {
        PrefixKind::Bullet => "- ".to_string(),
        PrefixKind::Task => "- [ ] ".to_string(),
        PrefixKind::Numbered => format!("{number}. "),
    }
}

fn already_prefixed(body: &str, kind: PrefixKind) -> bool {
    let Some(item) = parse_item(body, 0) else {
        return false;
    };
    match kind {
        PrefixKind::Bullet => matches!(item.kind, Kind::Bullet(_) | Kind::Task(_)),
        PrefixKind::Task => matches!(item.kind, Kind::Task(_)),
        PrefixKind::Numbered => matches!(item.kind, Kind::Ordered { .. }),
    }
}

#[derive(Clone, Copy, Debug)]
struct Row {
    start: usize,
    end: usize,
    nl: usize,
    item: Option<Item>,
}

#[derive(Clone, Copy, Debug)]
struct Item {
    indent: usize,
    kind: Kind,
    /// Byte offset of the item text, after the marker and its separating space.
    content: usize,
}

#[derive(Clone, Copy, Debug)]
enum Kind {
    Bullet(char),
    Task(char),
    Ordered { number: u64, delim: char },
}

fn unchanged(caret: usize) -> ListEdit {
    ListEdit {
        changed: false,
        start: caret,
        end: caret,
        insert: String::new(),
        caret,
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

fn split_rows(text: &str) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut fence: Option<(u8, usize)> = None;
    if text.is_empty() {
        rows.push(Row {
            start: 0,
            end: 0,
            nl: 0,
            item: None,
        });
        return rows;
    }
    let bytes = text.as_bytes();
    let mut start = 0usize;
    while start < text.len() {
        let mut end = start;
        while end < text.len() && bytes[end] != b'\n' && bytes[end] != b'\r' {
            end += 1;
        }
        let nl = if end >= text.len() {
            0
        } else if bytes[end] == b'\r' && end + 1 < bytes.len() && bytes[end + 1] == b'\n' {
            2
        } else {
            1
        };
        let body = &text[start..end];
        let inside = fence.is_some();
        update_fence(&mut fence, body);
        let item = if inside {
            None
        } else {
            parse_item(body, start)
        };
        rows.push(Row {
            start,
            end,
            nl,
            item,
        });
        if nl == 0 {
            break;
        }
        start = end + nl;
        if start == text.len() {
            rows.push(Row {
                start,
                end: start,
                nl: 0,
                item: None,
            });
            break;
        }
    }
    rows
}

fn update_fence(fence: &mut Option<(u8, usize)>, body: &str) {
    if let Some((open_ch, open_len)) = *fence {
        if let Some((ch, len)) = fence_mark(body) {
            if ch == open_ch && len >= open_len && fence_info(body, len).is_empty() {
                *fence = None;
            }
        }
        return;
    }
    if let Some(open) = fence_mark(body) {
        *fence = Some(open);
    }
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

fn parse_item(body: &str, line_start: usize) -> Option<Item> {
    let indent = body.bytes().take_while(|byte| *byte == b' ').count();
    let rest = &body[indent..];
    let bytes = rest.as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let (kind, marker_len) = if matches!(bytes[0], b'-' | b'+' | b'*') {
        let ch = rest.chars().next()?;
        if let Some(task_len) = task_len(rest) {
            (Kind::Task(ch), task_len)
        } else {
            (Kind::Bullet(ch), 1)
        }
    } else if bytes[0].is_ascii_digit() {
        let mut digits = 0usize;
        while digits < bytes.len() && digits < 9 && bytes[digits].is_ascii_digit() {
            digits += 1;
        }
        if digits == 0 || digits >= bytes.len() || !matches!(bytes[digits], b'.' | b')') {
            return None;
        }
        let number = rest[..digits].parse().ok()?;
        let delim = bytes[digits] as char;
        (Kind::Ordered { number, delim }, digits + 1)
    } else {
        return None;
    };
    let after = &rest[marker_len..];
    let content_rel = if after.is_empty() {
        indent + marker_len
    } else if after.starts_with(' ') {
        indent + marker_len + 1
    } else {
        return None;
    };
    Some(Item {
        indent,
        kind,
        content: line_start + content_rel,
    })
}

fn task_len(rest: &str) -> Option<usize> {
    let bytes = rest.as_bytes();
    if bytes.len() >= 5
        && bytes[1] == b' '
        && bytes[2] == b'['
        && matches!(bytes[3], b' ' | b'x' | b'X')
        && bytes[4] == b']'
    {
        Some(5)
    } else {
        None
    }
}

fn row_for(rows: &[Row], caret: usize) -> usize {
    for (index, row) in rows.iter().enumerate() {
        if caret < row.end + row.nl || index + 1 == rows.len() {
            return index;
        }
    }
    0
}

fn continue_item(
    text: &str,
    rows: &[Row],
    index: usize,
    row: Row,
    item: Item,
    caret: usize,
) -> ListEdit {
    let cut = caret.min(row.end).max(item.content);
    let run = run_including(text, rows, index, item.indent, item.kind);
    let position = run.iter().position(|slot| *slot == index).unwrap_or(0);
    let new_number = match ordered_number(rows[run[0]].item) {
        Some(first) => first.saturating_add(position as u64).saturating_add(1),
        None => 0,
    };
    let updates = match ordered_number(rows[run[0]].item) {
        Some(first) => number_changes(rows, &run, position + 1, |slot| {
            first.saturating_add(slot as u64).saturating_add(1)
        }),
        None => Vec::new(),
    };
    let mut insert = String::new();
    insert.push_str(&text[row.start..item.content]);
    insert.push_str(&text[item.content..cut]);
    insert.push_str(break_nl(text, row));
    insert.push_str(&" ".repeat(item.indent));
    insert.push_str(&marker_string(item.kind, new_number));
    let caret_at = row.start + insert.len();
    insert.push_str(&text[cut..row.end]);
    let end = finish_tail(text, rows, index, &updates, &mut insert).unwrap_or(row.end);
    ListEdit {
        changed: true,
        start: row.start,
        end,
        insert,
        caret: caret_at,
    }
}

fn demote(text: &str, rows: &[Row], index: usize, row: Row, item: Item) -> ListEdit {
    if item.indent < 2 {
        let run = run_including(text, rows, index, item.indent, item.kind);
        let position = run.iter().position(|slot| *slot == index).unwrap_or(0);
        let updates = if position == 0 {
            Vec::new()
        } else if let Some(first) = ordered_number(rows[run[0]].item) {
            number_changes(rows, &run, position + 1, |slot| {
                first.saturating_add(slot as u64).saturating_sub(1)
            })
        } else {
            Vec::new()
        };
        return replace_line(text, rows, index, row, String::new(), &updates);
    }
    let new_indent = item.indent - 2;
    let kind = parent_kind(text, rows, index, new_indent).unwrap_or(item.kind);
    let (before, after) = around(text, rows, index, new_indent, kind);
    let (number, updates) = if kind_number(kind).is_some() {
        let first = before
            .first()
            .and_then(|slot| ordered_number(rows[*slot].item))
            .or_else(|| kind_number(item.kind))
            .unwrap_or(1);
        let count = before.len() as u64;
        let updates = after
            .iter()
            .enumerate()
            .filter_map(|(slot, index)| {
                let old = ordered_number(rows[*index].item)?;
                let want = first.saturating_add(count + 1 + slot as u64);
                (old != want).then_some((*index, want))
            })
            .collect();
        (first.saturating_add(count), updates)
    } else {
        (0, Vec::new())
    };
    let line = indented_marker(new_indent, kind, number);
    replace_line(text, rows, index, row, line, &updates)
}

fn replace_line(
    text: &str,
    rows: &[Row],
    index: usize,
    row: Row,
    line: String,
    updates: &[(usize, u64)],
) -> ListEdit {
    let caret = row.start + line.len();
    let mut insert = line;
    let end = finish_tail(text, rows, index, updates, &mut insert).unwrap_or(row.end);
    ListEdit {
        changed: true,
        start: row.start,
        end,
        insert,
        caret,
    }
}

fn finish_tail(
    text: &str,
    rows: &[Row],
    index: usize,
    updates: &[(usize, u64)],
    insert: &mut String,
) -> Option<usize> {
    let last = updates.iter().map(|(row, _)| *row).max()?;
    for slot in index + 1..=last {
        let prev = rows[slot - 1];
        let row = rows[slot];
        insert.push_str(&text[prev.end..row.start]);
        if let Some((_, number)) = updates.iter().find(|(at, _)| *at == slot) {
            if let Some(item) = row.item {
                insert.push_str(&indented_marker(item.indent, item.kind, *number));
                insert.push_str(&text[item.content..row.end]);
                continue;
            }
        }
        insert.push_str(&text[row.start..row.end]);
    }
    Some(rows[last].end)
}

fn number_changes(
    rows: &[Row],
    run: &[usize],
    skip: usize,
    want_at: impl Fn(usize) -> u64,
) -> Vec<(usize, u64)> {
    run.iter()
        .enumerate()
        .skip(skip)
        .filter_map(|(slot, index)| {
            let old = ordered_number(rows[*index].item)?;
            let want = want_at(slot);
            (old != want).then_some((*index, want))
        })
        .collect()
}

fn run_including(text: &str, rows: &[Row], index: usize, indent: usize, kind: Kind) -> Vec<usize> {
    let (mut before, after) = around(text, rows, index, indent, kind);
    before.push(index);
    before.extend(after);
    before
}

fn around(
    text: &str,
    rows: &[Row],
    index: usize,
    indent: usize,
    kind: Kind,
) -> (Vec<usize>, Vec<usize>) {
    let mut before = Vec::new();
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        match step(text, rows[cursor], indent, kind) {
            Step::Break => break,
            Step::Skip => {}
            Step::Take => before.push(cursor),
        }
    }
    before.reverse();
    let mut after = Vec::new();
    for (cursor, row) in rows.iter().enumerate().skip(index + 1) {
        match step(text, *row, indent, kind) {
            Step::Break => break,
            Step::Skip => {}
            Step::Take => after.push(cursor),
        }
    }
    (before, after)
}

fn parent_kind(text: &str, rows: &[Row], index: usize, indent: usize) -> Option<Kind> {
    let mut cursor = index;
    while cursor > 0 {
        cursor -= 1;
        let row = rows[cursor];
        let body = &text[row.start..row.end];
        if is_blank(body) || visual_indent(body) > indent {
            continue;
        }
        if let Some(item) = row.item {
            if item.indent == indent {
                return Some(item.kind);
            }
        }
        return None;
    }
    None
}

enum Step {
    Break,
    Skip,
    Take,
}

fn step(text: &str, row: Row, indent: usize, kind: Kind) -> Step {
    let body = &text[row.start..row.end];
    if is_blank(body) || visual_indent(body) > indent {
        return Step::Skip;
    }
    match row.item {
        Some(item) if item.indent == indent && same_run(item.kind, kind) => Step::Take,
        _ => Step::Break,
    }
}

fn same_run(left: Kind, right: Kind) -> bool {
    match (left, right) {
        (Kind::Ordered { delim: a, .. }, Kind::Ordered { delim: b, .. }) => a == b,
        (Kind::Ordered { .. }, _) | (_, Kind::Ordered { .. }) => false,
        _ => true,
    }
}

fn ordered_number(item: Option<Item>) -> Option<u64> {
    kind_number(item?.kind)
}

fn kind_number(kind: Kind) -> Option<u64> {
    match kind {
        Kind::Ordered { number, .. } => Some(number),
        _ => None,
    }
}

fn is_blank(body: &str) -> bool {
    body.trim().is_empty()
}

fn visual_indent(body: &str) -> usize {
    if body.starts_with('\t') {
        usize::MAX
    } else {
        body.bytes().take_while(|byte| *byte == b' ').count()
    }
}

fn break_nl<'a>(text: &'a str, row: Row) -> &'a str {
    if row.nl == 0 {
        "\n"
    } else {
        &text[row.end..row.end + row.nl]
    }
}

fn indented_marker(indent: usize, kind: Kind, number: u64) -> String {
    let mut line = " ".repeat(indent);
    line.push_str(&marker_string(kind, number));
    line
}

fn marker_string(kind: Kind, number: u64) -> String {
    match kind {
        Kind::Bullet(ch) => format!("{ch} "),
        Kind::Task(ch) => format!("{ch} [ ] "),
        Kind::Ordered { delim, .. } => format!("{number}{delim} "),
    }
}

#[cfg(test)]
#[path = "lists_tests.rs"]
mod lists_tests;
