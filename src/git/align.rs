//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignKind {
    Removed,
    Added,
    Context,
}

/// Character offsets (GTK text offsets) of added or removed content.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TextMark {
    pub start: usize,
    pub end: usize,
    pub kind: AlignKind,
}

/// Line-aligned before/after text. Marks cover only added/removed spans, not context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignedSides {
    pub left: String,
    pub right: String,
    pub left_marks: Vec<TextMark>,
    pub right_marks: Vec<TextMark>,
}

/// Pair old/new file text like a side-by-side editor (pad where the other side changed).
#[must_use]
pub fn align_sides(old: Option<&str>, new: Option<&str>) -> AlignedSides {
    let old_lines = split_display_lines(old.unwrap_or(""));
    let new_lines = split_display_lines(new.unwrap_or(""));
    let ops = line_diff(&old_lines, &new_lines);
    let mut left = SideBuf::default();
    let mut right = SideBuf::default();
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            DiffOp::Equal(ai, bi) => {
                left.push_plain(old_lines[ai]);
                right.push_plain(new_lines[bi]);
                i += 1;
            }
            DiffOp::Delete(_) | DiffOp::Insert(_) => {
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() {
                    match ops[i] {
                        DiffOp::Delete(ai) => dels.push(ai),
                        DiffOp::Insert(bi) => ins.push(bi),
                        DiffOp::Equal(_, _) => break,
                    }
                    i += 1;
                }
                let rows = dels.len().max(ins.len());
                for row in 0..rows {
                    let old_line = dels.get(row).copied().map(|ai| old_lines[ai]);
                    let new_line = ins.get(row).copied().map(|bi| new_lines[bi]);
                    push_change_row(&mut left, &mut right, old_line, new_line);
                }
            }
        }
    }
    let (left_text, left_marks) = left.finish();
    let (right_text, right_marks) = right.finish();
    AlignedSides {
        left: left_text,
        right: right_text,
        left_marks,
        right_marks,
    }
}

/// One display line in a commit record, tied back to the merge base.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordLine {
    /// Commit text when this line is part of the file. None for a removed base line.
    pub keep: Option<String>,
    /// Base line this display line belongs to. An insert uses the base line it precedes.
    pub anchor: usize,
    /// Inserted before `anchor`, rather than a replacement of that base line.
    pub insert: bool,
}

/// One commit's text against the merge base. Adds and deletes are inside this
/// record only. The other commit is not an input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitRecord {
    pub text: String,
    pub marks: Vec<TextMark>,
    pub lines: Vec<RecordLine>,
}

/// Highlight what `commit` added and removed relative to `ancestor`.
#[must_use]
pub fn align_commit_record(ancestor: Option<&str>, commit: Option<&str>) -> CommitRecord {
    let ancestor_lines = split_display_lines(ancestor.unwrap_or(""));
    let commit_lines = split_display_lines(commit.unwrap_or(""));
    let ops = line_diff(&ancestor_lines, &commit_lines);
    let mut record = SideBuf::default();
    let mut lines = Vec::new();
    let mut next_anchor = 0usize;
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            DiffOp::Equal(ai, _) => {
                record.push_plain(ancestor_lines[ai]);
                lines.push(RecordLine {
                    keep: Some(ancestor_lines[ai].to_string()),
                    anchor: ai,
                    insert: false,
                });
                next_anchor = ai + 1;
                i += 1;
            }
            DiffOp::Delete(_) | DiffOp::Insert(_) => {
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() {
                    match ops[i] {
                        DiffOp::Delete(ai) => dels.push(ai),
                        DiffOp::Insert(bi) => ins.push(bi),
                        DiffOp::Equal(_, _) => break,
                    }
                    i += 1;
                }
                let rows = dels.len().max(ins.len());
                for row in 0..rows {
                    if let Some(ai) = dels.get(row).copied() {
                        let commit_line = ins.get(row).copied().map(|bi| commit_lines[bi]);
                        push_record_row(
                            &mut record,
                            &mut lines,
                            ai,
                            false,
                            Some(ancestor_lines[ai]),
                            commit_line,
                        );
                    } else if let Some(bi) = ins.get(row).copied() {
                        let anchor = dels.last().copied().map(|ai| ai + 1).unwrap_or(next_anchor);
                        push_record_row(
                            &mut record,
                            &mut lines,
                            anchor,
                            true,
                            None,
                            Some(commit_lines[bi]),
                        );
                    }
                }
                if let Some(last) = dels.last().copied() {
                    next_anchor = last + 1;
                }
            }
        }
    }
    let (text, marks) = record.finish();
    CommitRecord { text, marks, lines }
}

/// Inclusive aligned row span for a git2 hunk (1-based starts; `0` lines = empty).
#[must_use]
pub fn aligned_rows_for_hunk(
    old: Option<&str>,
    new: Option<&str>,
    old_start: u32,
    old_lines: u32,
    new_start: u32,
    new_lines: u32,
) -> Option<(usize, usize)> {
    let old_lines_src = split_display_lines(old.unwrap_or(""));
    let new_lines_src = split_display_lines(new.unwrap_or(""));
    let ops = line_diff(&old_lines_src, &new_lines_src);
    let mut aligned = 0usize;
    let mut lo: Option<usize> = None;
    let mut hi: Option<usize> = None;
    let mut hit = |row: usize, covers: bool| {
        if !covers {
            return;
        }
        lo = Some(lo.map_or(row, |start| start.min(row)));
        hi = Some(hi.map_or(row, |end| end.max(row)));
    };
    let mut i = 0;
    while i < ops.len() {
        match ops[i] {
            DiffOp::Equal(ai, bi) => {
                hit(
                    aligned,
                    hunk_covers(old_start, old_lines, ai) || hunk_covers(new_start, new_lines, bi),
                );
                aligned += 1;
                i += 1;
            }
            DiffOp::Delete(_) | DiffOp::Insert(_) => {
                let mut dels = Vec::new();
                let mut ins = Vec::new();
                while i < ops.len() {
                    match ops[i] {
                        DiffOp::Delete(ai) => dels.push(ai),
                        DiffOp::Insert(bi) => ins.push(bi),
                        DiffOp::Equal(_, _) => break,
                    }
                    i += 1;
                }
                let rows = dels.len().max(ins.len());
                for row in 0..rows {
                    let covers_old = dels
                        .get(row)
                        .copied()
                        .is_some_and(|ai| hunk_covers(old_start, old_lines, ai));
                    let covers_new = ins
                        .get(row)
                        .copied()
                        .is_some_and(|bi| hunk_covers(new_start, new_lines, bi));
                    hit(aligned, covers_old || covers_new);
                    aligned += 1;
                }
            }
        }
    }
    Some((lo?, hi?))
}

fn hunk_covers(start: u32, lines: u32, idx0: usize) -> bool {
    if lines == 0 {
        return false;
    }
    let start0 = start.saturating_sub(1) as usize;
    idx0 >= start0 && idx0 < start0 + lines as usize
}

/// First aligned row to scroll to. In line-change-only, skip hidden context.
#[must_use]
pub fn aligned_hunk_scroll_line(
    span: (usize, usize),
    changed: &[bool],
    change_only: bool,
) -> usize {
    hunk_current_paint_lines(span, changed, change_only)
        .into_iter()
        .next()
        .unwrap_or(span.0)
}

/// Buffer lines to paint as the current hunk. Line-change-only skips hidden context.
#[must_use]
pub fn hunk_current_paint_lines(
    span: (usize, usize),
    changed: &[bool],
    change_only: bool,
) -> Vec<usize> {
    (span.0..=span.1)
        .filter(|&line| !change_only || changed.get(line) == Some(&true))
        .collect()
}

/// Inclusive `[start, end]` runs of consecutive changed rows.
#[must_use]
pub fn changed_hunks(changed: &[bool]) -> Vec<(usize, usize)> {
    let mut hunks = Vec::new();
    let mut i = 0;
    while i < changed.len() {
        if !changed[i] {
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        while i < changed.len() && changed[i] {
            i += 1;
        }
        hunks.push((start, i - 1));
    }
    hunks
}

/// Buffer line indices (0-based) that get a space-rule-space gap after them.
/// The gap follows the two unchanged rows below a change, and stays above the
/// next change. The final change has no gap.
#[must_use]
pub fn hunk_separator_lines(changed: &[bool]) -> Vec<usize> {
    changed_hunks(changed)
        .windows(2)
        .map(|pair| {
            let end = pair[0].1;
            let next = pair[1].0;
            end.saturating_add(2).min(next.saturating_sub(1))
        })
        .collect()
}

/// Per-row flags for one commit record.
#[must_use]
pub fn changed_line_flags_one(text: &str, marks: &[TextMark]) -> Vec<bool> {
    let mut flags = vec![false; split_display_lines(text).len()];
    paint_changed(text, marks, &mut flags);
    flags
}

/// Show line changes keeps a changed row and the two unchanged rows above and below it.
#[must_use]
pub fn change_only_keeps_line(changed: &[bool], line: usize) -> bool {
    let changed_at = |index: usize| changed.get(index) == Some(&true);
    changed_at(line)
        || changed_at(line.saturating_add(1))
        || changed_at(line.saturating_add(2))
        || line.checked_sub(1).is_some_and(changed_at)
        || line.checked_sub(2).is_some_and(changed_at)
}

/// Per-row flags: true when that aligned row has an added or removed span.
#[must_use]
pub fn changed_line_flags(aligned: &AlignedSides) -> Vec<bool> {
    let n = split_display_lines(&aligned.left)
        .len()
        .max(split_display_lines(&aligned.right).len());
    let mut flags = vec![false; n];
    paint_changed(&aligned.left, &aligned.left_marks, &mut flags);
    paint_changed(&aligned.right, &aligned.right_marks, &mut flags);
    flags
}

fn paint_changed(text: &str, marks: &[TextMark], flags: &mut [bool]) {
    for mark in marks {
        if let Some(i) = line_index_at_char(text, mark.start) {
            if let Some(flag) = flags.get_mut(i) {
                *flag = true;
            }
        }
    }
}

fn line_index_at_char(text: &str, offset: usize) -> Option<usize> {
    let mut start = 0;
    for (i, line) in split_display_lines(text).into_iter().enumerate() {
        let end = start + line.chars().count() + 1;
        if offset < end {
            return Some(i);
        }
        start = end;
    }
    None
}

#[derive(Clone, Copy)]
enum DiffOp {
    Equal(usize, usize),
    Delete(usize),
    Insert(usize),
}

pub(crate) fn split_display_lines(text: &str) -> Vec<&str> {
    if text.is_empty() {
        return Vec::new();
    }
    let mut lines: Vec<&str> = text.split('\n').collect();
    if text.ends_with('\n') {
        lines.pop();
    }
    lines
}

#[derive(Default)]
struct SideBuf {
    text: String,
    marks: Vec<TextMark>,
    chars: usize,
}

impl SideBuf {
    fn push_plain(&mut self, line: &str) {
        self.text.push_str(line);
        self.chars += line.chars().count();
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_pad(&mut self) {
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_marked(&mut self, line: &str, kind: AlignKind) {
        if !line.is_empty() {
            let start = self.chars;
            self.text.push_str(line);
            self.chars += line.chars().count();
            self.marks.push(TextMark {
                start,
                end: self.chars,
                kind,
            });
        }
        self.text.push('\n');
        self.chars += 1;
    }

    fn push_spans(&mut self, pieces: &[(AlignKind, &str)]) {
        for &(kind, piece) in pieces {
            if piece.is_empty() {
                continue;
            }
            let start = self.chars;
            self.text.push_str(piece);
            self.chars += piece.chars().count();
            if matches!(kind, AlignKind::Removed | AlignKind::Added) {
                self.marks.push(TextMark {
                    start,
                    end: self.chars,
                    kind,
                });
            }
        }
        self.text.push('\n');
        self.chars += 1;
    }

    fn finish(self) -> (String, Vec<TextMark>) {
        (self.text, self.marks)
    }
}

fn push_change_row(
    left: &mut SideBuf,
    right: &mut SideBuf,
    old_line: Option<&str>,
    new_line: Option<&str>,
) {
    match (old_line, new_line) {
        (Some(old), Some(new)) if old == new => {
            left.push_plain(old);
            right.push_plain(new);
        }
        (Some(old), Some(new)) if lines_are_similar(old, new) => {
            left.push_spans(&inline_left(old, new));
            right.push_spans(&inline_right(old, new));
        }
        (Some(old), Some(new)) => {
            left.push_marked(old, AlignKind::Removed);
            right.push_marked(new, AlignKind::Added);
        }
        (Some(old), None) => {
            left.push_marked(old, AlignKind::Removed);
            right.push_pad();
        }
        (None, Some(new)) => {
            left.push_pad();
            right.push_marked(new, AlignKind::Added);
        }
        (None, None) => {}
    }
}

/// Ancestor text this commit removed is red. Text this commit added is green.
fn push_record_row(
    record: &mut SideBuf,
    lines: &mut Vec<RecordLine>,
    anchor: usize,
    insert: bool,
    ancestor_line: Option<&str>,
    commit_line: Option<&str>,
) {
    match (ancestor_line, commit_line) {
        (Some(ancestor), Some(commit)) if ancestor == commit => {
            record.push_plain(commit);
            lines.push(RecordLine {
                keep: Some(commit.to_string()),
                anchor,
                insert,
            });
        }
        (Some(ancestor), Some(commit)) if lines_are_similar(ancestor, commit) => {
            record.push_spans(&inline_record(ancestor, commit));
            lines.push(RecordLine {
                keep: Some(commit.to_string()),
                anchor,
                insert,
            });
        }
        (Some(ancestor), Some(commit)) => {
            record.push_marked(ancestor, AlignKind::Removed);
            lines.push(RecordLine {
                keep: None,
                anchor,
                insert,
            });
            record.push_marked(commit, AlignKind::Added);
            lines.push(RecordLine {
                keep: Some(commit.to_string()),
                anchor,
                insert,
            });
        }
        (Some(ancestor), None) => {
            record.push_marked(ancestor, AlignKind::Removed);
            lines.push(RecordLine {
                keep: None,
                anchor,
                insert,
            });
        }
        (None, Some(commit)) => {
            record.push_marked(commit, AlignKind::Added);
            lines.push(RecordLine {
                keep: Some(commit.to_string()),
                anchor,
                insert,
            });
        }
        (None, None) => {}
    }
}

fn inline_record<'a>(ancestor: &'a str, commit: &'a str) -> Vec<(AlignKind, &'a str)> {
    let ancestor_tokens = tokenize(ancestor);
    let commit_tokens = tokenize(commit);
    let mut out = Vec::new();
    for op in line_diff(&ancestor_tokens, &commit_tokens) {
        match op {
            DiffOp::Equal(i, _) => out.push((AlignKind::Context, ancestor_tokens[i])),
            DiffOp::Delete(i) => out.push((AlignKind::Removed, ancestor_tokens[i])),
            DiffOp::Insert(j) => out.push((AlignKind::Added, commit_tokens[j])),
        }
    }
    out
}

fn lines_are_similar(a: &str, b: &str) -> bool {
    if a == b || a.is_empty() || b.is_empty() {
        return a == b;
    }
    let max = a.chars().count().max(b.chars().count());
    let min = a.chars().count().min(b.chars().count());
    if max > 2000 {
        return false;
    }
    let common = char_lcs_len(a, b);
    common * 2 >= max && common * 5 >= min * 2
}

fn char_lcs_len(a: &str, b: &str) -> usize {
    let ac: Vec<char> = a.chars().collect();
    let bc: Vec<char> = b.chars().collect();
    let n = ac.len();
    let m = bc.len();
    if n.saturating_mul(m) > 80_000 {
        return 0;
    }
    let mut prev = vec![0usize; m + 1];
    let mut cur = vec![0usize; m + 1];
    for ch in ac {
        for (j, other) in bc.iter().enumerate() {
            cur[j + 1] = if ch == *other {
                prev[j] + 1
            } else {
                prev[j + 1].max(cur[j])
            };
        }
        std::mem::swap(&mut prev, &mut cur);
        cur.fill(0);
    }
    prev[m]
}

fn tokenize(s: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut last = 0;
    let mut prev_word: Option<bool> = None;
    for (i, c) in s.char_indices() {
        let is_word = c.is_alphanumeric() || c == '_';
        if prev_word.is_some_and(|prev| prev != is_word) {
            out.push(&s[last..i]);
            last = i;
        }
        prev_word = Some(is_word);
    }
    if last < s.len() {
        out.push(&s[last..]);
    }
    out
}

fn inline_left<'a>(old: &'a str, new: &str) -> Vec<(AlignKind, &'a str)> {
    let ot = tokenize(old);
    let nt = tokenize(new);
    let mut out = Vec::new();
    for op in line_diff(&ot, &nt) {
        match op {
            DiffOp::Equal(i, _) => out.push((AlignKind::Context, ot[i])),
            DiffOp::Delete(i) => out.push((AlignKind::Removed, ot[i])),
            DiffOp::Insert(_) => {}
        }
    }
    out
}

fn inline_right<'a>(old: &str, new: &'a str) -> Vec<(AlignKind, &'a str)> {
    let ot = tokenize(old);
    let nt = tokenize(new);
    let mut out = Vec::new();
    for op in line_diff(&ot, &nt) {
        match op {
            DiffOp::Equal(_, j) => out.push((AlignKind::Context, nt[j])),
            DiffOp::Insert(j) => out.push((AlignKind::Added, nt[j])),
            DiffOp::Delete(_) => {}
        }
    }
    out
}

fn line_diff(a: &[&str], b: &[&str]) -> Vec<DiffOp> {
    let n = a.len();
    let m = b.len();
    if n == 0 && m == 0 {
        return Vec::new();
    }
    if n.saturating_mul(m) > 250_000 {
        let mut ops = Vec::with_capacity(n + m);
        for i in 0..n {
            ops.push(DiffOp::Delete(i));
        }
        for j in 0..m {
            ops.push(DiffOp::Insert(j));
        }
        return ops;
    }
    let mut dp = vec![vec![0u32; m + 1]; n + 1];
    for i in 0..n {
        for j in 0..m {
            dp[i + 1][j + 1] = if a[i] == b[j] {
                dp[i][j] + 1
            } else {
                dp[i + 1][j].max(dp[i][j + 1])
            };
        }
    }
    let mut ops = Vec::new();
    let mut i = n;
    let mut j = m;
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && a[i - 1] == b[j - 1] {
            ops.push(DiffOp::Equal(i - 1, j - 1));
            i -= 1;
            j -= 1;
        } else if j > 0 && (i == 0 || dp[i][j - 1] >= dp[i - 1][j]) {
            ops.push(DiffOp::Insert(j - 1));
            j -= 1;
        } else {
            ops.push(DiffOp::Delete(i - 1));
            i -= 1;
        }
    }
    ops.reverse();
    ops
}
