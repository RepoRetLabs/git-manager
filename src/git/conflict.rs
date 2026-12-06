//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictFile {
    pub path: String,
    pub binary: bool,
}

/// Ours / theirs / ancestor / worktree text for one conflicted path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConflictSides {
    pub path: String,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub ancestor: Option<String>,
    pub result: Option<String>,
    pub binary: bool,
}

/// Conflicted index paths, sorted. Does not fetch.
pub fn load_conflicts(path: &Path) -> Result<Vec<ConflictFile>, git2::Error> {
    let repo = open_repository(path)?;
    let index = repo.index()?;
    if !index.has_conflicts() {
        return Ok(Vec::new());
    }
    let mut files = Vec::new();
    for conflict in index.conflicts()? {
        let conflict = conflict?;
        let Some(rel) = conflict_path(&conflict) else {
            continue;
        };
        let sides = conflict_sides_in(&repo, &rel, &conflict)?;
        files.push(ConflictFile {
            path: rel.to_string_lossy().into_owned(),
            binary: sides.binary,
        });
    }
    files.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(files)
}

/// Load ours / theirs / worktree text for one conflicted path.
pub fn load_conflict_sides(path: &Path, file: &Path) -> Result<ConflictSides, git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let index = repo.index()?;
    let conflict = index.conflict_get(&rel)?;
    conflict_sides_in(&repo, &rel, &conflict)
}

/// One `<<<<<<<` / `=======` / `>>>>>>>` block inside a worktree file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictRegion {
    /// Byte offset of the start marker, through the end marker's newline.
    pub start: usize,
    pub end: usize,
    pub local: String,
    pub pull: String,
}

/// What replaces one conflict block in the Result pane.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictRegionChoice {
    Local,
    Pull,
    /// Local lines, then pull lines.
    Both,
    /// Pull lines, then local lines.
    BothPullFirst,
}

/// Which commit is written first when **Use Both** keeps both sides.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeOrder {
    /// The later commit, by committer time.
    Newest,
    /// The earlier commit, by committer time.
    Oldest,
}

/// `true` when Pull Commit Data is the side written first.
/// Equal commit times write Local Commit Data first.
#[must_use]
pub fn both_writes_pull_first(order: MergeOrder, local_time: i64, pull_time: i64) -> bool {
    let pull_newer = pull_time > local_time;
    match order {
        MergeOrder::Newest => pull_newer,
        MergeOrder::Oldest => local_time > pull_time,
    }
}

/// Stored choice for a **Merge Order** click.
#[must_use]
pub fn both_choice_for_dates(
    order: MergeOrder,
    local_time: i64,
    pull_time: i64,
) -> ConflictRegionChoice {
    if both_writes_pull_first(order, local_time, pull_time) {
        ConflictRegionChoice::BothPullFirst
    } else {
        ConflictRegionChoice::Both
    }
}

/// Whether this stored both-choice is the one `order` would write.
/// Equal times match **Newest** only.
#[must_use]
pub fn both_order_selected(
    choice: ConflictRegionChoice,
    order: MergeOrder,
    local_time: i64,
    pull_time: i64,
) -> bool {
    if !choice_is_both(choice) {
        return false;
    }
    if local_time == pull_time {
        return matches!(order, MergeOrder::Newest) && matches!(choice, ConflictRegionChoice::Both);
    }
    choice == both_choice_for_dates(order, local_time, pull_time)
}

/// Which commit date to emphasize after a **Merge Order** choice.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommitDateSide {
    Local,
    Pull,
}

/// The date of the commit written first. `None` unless the choice keeps both sides.
#[must_use]
pub fn both_highlighted_date(
    choice: ConflictRegionChoice,
    local_time: i64,
    pull_time: i64,
) -> Option<CommitDateSide> {
    if !choice_is_both(choice) {
        return None;
    }
    let order = if both_order_selected(choice, MergeOrder::Oldest, local_time, pull_time) {
        MergeOrder::Oldest
    } else if both_order_selected(choice, MergeOrder::Newest, local_time, pull_time) {
        MergeOrder::Newest
    } else {
        return None;
    };
    if both_writes_pull_first(order, local_time, pull_time) {
        Some(CommitDateSide::Pull)
    } else {
        Some(CommitDateSide::Local)
    }
}

/// Line numbers on the side written first. The other pane, and every
/// Local-only or Pull-only hunk, stay unmarked.
#[must_use]
pub fn both_line_number_marked(
    choice: ConflictRegionChoice,
    local_pane: bool,
    local_time: i64,
    pull_time: i64,
) -> bool {
    match both_highlighted_date(choice, local_time, pull_time) {
        Some(CommitDateSide::Local) => local_pane,
        Some(CommitDateSide::Pull) => !local_pane,
        None => false,
    }
}

/// True when the choice keeps both sides.
#[must_use]
pub fn choice_is_both(choice: ConflictRegionChoice) -> bool {
    matches!(
        choice,
        ConflictRegionChoice::Both | ConflictRegionChoice::BothPullFirst
    )
}

/// One **Use Both** order when every set choice is that order.
/// A Local or Pull choice, or two different orders, is `None`.
#[must_use]
pub fn uniform_both_choice(
    choices: &[Option<ConflictRegionChoice>],
) -> Option<ConflictRegionChoice> {
    let mut found = None;
    for choice in choices.iter().copied().flatten() {
        if !choice_is_both(choice) {
            return None;
        }
        match found {
            Some(prev) if prev != choice => return None,
            None => found = Some(choice),
            Some(_) => {}
        }
    }
    found
}

/// Marker blocks in order. A broken start marker with no end is skipped.
#[must_use]
pub fn conflict_regions(text: &str) -> Vec<ConflictRegion> {
    let lines = line_spans(text);
    let mut regions = Vec::new();
    let mut index = 0;
    while index < lines.len() {
        if !is_conflict_start(lines[index].body) {
            index += 1;
            continue;
        }
        let start = lines[index].start;
        let mut mid = None;
        let mut end = None;
        let mut base = None;
        let mut look = index + 1;
        while look < lines.len() {
            if is_conflict_start(lines[look].body) {
                break;
            }
            if base.is_none() && mid.is_none() && is_conflict_base(lines[look].body) {
                base = Some(look);
            } else if mid.is_none() && is_conflict_mid(lines[look].body) {
                mid = Some(look);
            } else if mid.is_some() && is_conflict_end(lines[look].body) {
                end = Some(look);
                break;
            }
            look += 1;
        }
        let (Some(mid), Some(end_at)) = (mid, end) else {
            index += 1;
            continue;
        };
        let local_end = base.unwrap_or(mid);
        let local = text[lines[index].end..lines[local_end].start].to_string();
        let pull = text[lines[mid].end..lines[end_at].start].to_string();
        regions.push(ConflictRegion {
            start,
            end: lines[end_at].end,
            local,
            pull,
        });
        index = end_at + 1;
    }
    regions
}

/// True while a start marker is still in the text.
#[must_use]
pub fn conflict_markers_remain(text: &str) -> bool {
    line_spans(text)
        .iter()
        .any(|line| is_conflict_start(line.body))
}

/// Label beside Result. `count` is the number of marker blocks still in the text.
#[must_use]
pub fn conflict_region_label(index: usize, count: usize) -> String {
    if count == 0 {
        "Whole file".to_string()
    } else {
        format!("Conflict {} of {count}", index.saturating_add(1))
    }
}

/// One changed section of the merge base, with each commit's own replacement.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictHunk {
    /// Display lines in the local commit record, `[start, end)`.
    pub local_start: usize,
    pub local_end: usize,
    /// Display lines in the pull commit record, `[start, end)`.
    pub pull_start: usize,
    pub pull_end: usize,
    /// Base lines this hunk replaces, `[start, end)`. Equal ends mean an insert.
    pub anchor_start: usize,
    pub anchor_end: usize,
    /// Local file text for this section, with a trailing newline when non-empty.
    pub local_text: String,
    /// Pull file text for this section, with a trailing newline when non-empty.
    pub pull_text: String,
    /// Local lines **Use Both** writes. A merge-base line the other side removed is omitted.
    pub local_both: String,
    /// Pull lines **Use Both** writes. A merge-base line the other side removed is omitted.
    pub pull_both: String,
    /// This side's own added text. Italic only these spans when that side is excluded.
    pub local_omit: Vec<(usize, usize)>,
    /// This side's own added text. Italic only these spans when that side is excluded.
    pub pull_omit: Vec<(usize, usize)>,
}

/// `+` when this pane's lines are kept. `-` when they are excluded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HunkLineSign {
    Kept,
    Excluded,
}

/// Next hunk after a choice. The last hunk stays put.
#[must_use]
pub fn next_hunk_index(index: usize, count: usize) -> usize {
    if count == 0 {
        return 0;
    }
    index.saturating_add(1).min(count - 1)
}

/// Sign for one pane after a hunk choice. `local_pane` is Local Commit Data.
#[must_use]
pub fn hunk_line_sign(choice: ConflictRegionChoice, local_pane: bool) -> HunkLineSign {
    let kept = match choice {
        ConflictRegionChoice::Both | ConflictRegionChoice::BothPullFirst => true,
        ConflictRegionChoice::Local => local_pane,
        ConflictRegionChoice::Pull => !local_pane,
    };
    if kept {
        HunkLineSign::Kept
    } else {
        HunkLineSign::Excluded
    }
}

/// The pane that was not kept. Both and an unset choice discard neither side.
#[must_use]
pub fn hunk_discard(choice: Option<ConflictRegionChoice>) -> Option<ConflictRegionChoice> {
    match choice {
        Some(ConflictRegionChoice::Local) => Some(ConflictRegionChoice::Pull),
        Some(ConflictRegionChoice::Pull) => Some(ConflictRegionChoice::Local),
        Some(ConflictRegionChoice::Both | ConflictRegionChoice::BothPullFirst) | None => None,
    }
}

/// Label while hunk selection is on.
#[must_use]
pub fn conflict_hunk_label(index: usize, count: usize) -> String {
    if count == 0 {
        "No hunks".to_string()
    } else {
        format!("Hunk {} of {count}", index.saturating_add(1))
    }
}

/// Changed sections against the merge base. Local and Pull are not diffed against each other.
#[must_use]
pub fn conflict_keep_hunks(
    ancestor: Option<&str>,
    local: Option<&str>,
    pull: Option<&str>,
) -> Vec<ConflictHunk> {
    let local_record = align_commit_record(ancestor, local);
    let pull_record = align_commit_record(ancestor, pull);
    let ancestor_lines = split_display_lines(ancestor.unwrap_or(""));
    let mut hunks = Vec::new();
    let mut run_local = Vec::new();
    let mut run_pull = Vec::new();
    let mut anchor_start = 0usize;
    let mut anchor_end = 0usize;
    let mut in_run = false;
    let flush = |hunks: &mut Vec<ConflictHunk>,
                 run_local: &mut Vec<usize>,
                 run_pull: &mut Vec<usize>,
                 anchor_start: usize,
                 anchor_end: usize,
                 in_run: bool| {
        if !in_run {
            return;
        }
        hunks.push(ConflictHunk {
            local_start: span_start(run_local),
            local_end: span_end(run_local),
            pull_start: span_start(run_pull),
            pull_end: span_end(run_pull),
            anchor_start,
            anchor_end,
            local_text: keep_text(&local_record.lines, run_local),
            pull_text: keep_text(&pull_record.lines, run_pull),
            local_both: both_side_text(
                &local_record.lines,
                run_local,
                &pull_record.lines,
                run_pull,
                &ancestor_lines,
            ),
            pull_both: both_side_text(
                &pull_record.lines,
                run_pull,
                &local_record.lines,
                run_local,
                &ancestor_lines,
            ),
            local_omit: omit_spans(&local_record, run_local),
            pull_omit: omit_spans(&pull_record, run_pull),
        });
        run_local.clear();
        run_pull.clear();
    };
    for anchor in 0..=ancestor_lines.len() {
        let local_ins = line_indexes(&local_record.lines, anchor, true);
        let pull_ins = line_indexes(&pull_record.lines, anchor, true);
        let (local_line, pull_line, line_changed) = if anchor < ancestor_lines.len() {
            let local_line = line_indexes(&local_record.lines, anchor, false);
            let pull_line = line_indexes(&pull_record.lines, anchor, false);
            let changed = !both_context(
                &local_record.lines,
                &local_line,
                &pull_record.lines,
                &pull_line,
                ancestor_lines[anchor],
            );
            (local_line, pull_line, changed)
        } else {
            (Vec::new(), Vec::new(), false)
        };
        let ins_changed = !local_ins.is_empty() || !pull_ins.is_empty();
        if ins_changed || line_changed {
            if !in_run {
                in_run = true;
                anchor_start = anchor;
                anchor_end = anchor;
            }
            run_local.extend(local_ins);
            run_pull.extend(pull_ins);
            if line_changed {
                run_local.extend(local_line);
                run_pull.extend(pull_line);
                anchor_end = anchor + 1;
            }
        } else if in_run {
            flush(
                &mut hunks,
                &mut run_local,
                &mut run_pull,
                anchor_start,
                anchor_end,
                true,
            );
            in_run = false;
        }
    }
    flush(
        &mut hunks,
        &mut run_local,
        &mut run_pull,
        anchor_start,
        anchor_end,
        in_run,
    );
    hunks
}

/// Result text after keeping a side of each hunk. Unset hunks stay as conflict markers.
#[must_use]
pub fn render_kept_hunks(
    ancestor: Option<&str>,
    hunks: &[ConflictHunk],
    choices: &[Option<ConflictRegionChoice>],
) -> ConflictRender {
    let ancestor_lines = split_display_lines(ancestor.unwrap_or(""));
    let mut out = String::new();
    let mut added = Vec::new();
    let mut starts = Vec::with_capacity(hunks.len());
    let mut cursor = 0usize;
    for (hunk, choice) in hunks.iter().zip(choices.iter()) {
        while cursor < hunk.anchor_start && cursor < ancestor_lines.len() {
            out.push_str(ancestor_lines[cursor]);
            out.push('\n');
            cursor += 1;
        }
        let body = match choice {
            Some(ConflictRegionChoice::Local) => hunk.local_text.clone(),
            Some(ConflictRegionChoice::Pull) => hunk.pull_text.clone(),
            Some(ConflictRegionChoice::Both) => {
                join_ordered_sides(&hunk.local_both, &hunk.pull_both, false)
            }
            Some(ConflictRegionChoice::BothPullFirst) => {
                join_ordered_sides(&hunk.local_both, &hunk.pull_both, true)
            }
            None => hunk_marker(&hunk.local_text, &hunk.pull_text),
        };
        let start = out.len();
        starts.push(start);
        out.push_str(&body);
        if choice.is_some() && out.len() > start {
            added.push((start, out.len()));
        }
        cursor = hunk.anchor_end;
    }
    while cursor < ancestor_lines.len() {
        out.push_str(ancestor_lines[cursor]);
        out.push('\n');
        cursor += 1;
    }
    ConflictRender {
        text: out,
        starts,
        added,
    }
}

/// **Use Both** with hunk selection off.
/// Rebuilds from the merge base and keeps both edits.
/// A line one side removed stays out when the other side did not change that line.
/// Local and Pull stay on [`render_conflict_choices`].
#[must_use]
pub fn render_use_both(
    ancestor: Option<&str>,
    local: &str,
    pull: &str,
    choice: ConflictRegionChoice,
) -> ConflictRender {
    debug_assert!(
        choice_is_both(choice),
        "Local and Pull stay on the marker path"
    );
    let hunks = conflict_keep_hunks(ancestor, Some(local), Some(pull));
    let choices = vec![Some(choice); hunks.len()];
    render_kept_hunks(ancestor, &hunks, &choices)
}

fn line_indexes(lines: &[RecordLine], anchor: usize, insert: bool) -> Vec<usize> {
    lines
        .iter()
        .enumerate()
        .filter(|(_, line)| line.anchor == anchor && line.insert == insert)
        .map(|(index, _)| index)
        .collect()
}

fn both_context(
    local_lines: &[RecordLine],
    local_idx: &[usize],
    pull_lines: &[RecordLine],
    pull_idx: &[usize],
    ancestor_line: &str,
) -> bool {
    is_context(local_lines, local_idx, ancestor_line)
        && is_context(pull_lines, pull_idx, ancestor_line)
}

fn is_context(lines: &[RecordLine], indexes: &[usize], ancestor_line: &str) -> bool {
    indexes.len() == 1 && lines[indexes[0]].keep.as_deref() == Some(ancestor_line)
}

fn span_start(indexes: &[usize]) -> usize {
    indexes.iter().copied().min().unwrap_or(0)
}

fn span_end(indexes: &[usize]) -> usize {
    indexes
        .iter()
        .copied()
        .max()
        .map(|index| index + 1)
        .unwrap_or(0)
}

/// Added spans on this side's own changed lines. Removed base lines are not included.
fn omit_spans(record: &CommitRecord, indexes: &[usize]) -> Vec<(usize, usize)> {
    let bounds = line_char_bounds(&record.text);
    let mut ordered = indexes.to_vec();
    ordered.sort_unstable();
    ordered.dedup();
    let mut spans = Vec::new();
    for index in ordered {
        if record
            .lines
            .get(index)
            .and_then(|line| line.keep.as_ref())
            .is_none()
        {
            continue;
        }
        let Some(&(start, end)) = bounds.get(index) else {
            continue;
        };
        for mark in &record.marks {
            if mark.kind != AlignKind::Added {
                continue;
            }
            let lo = mark.start.max(start);
            let hi = mark.end.min(end);
            if lo < hi {
                spans.push((lo, hi));
            }
        }
    }
    spans
}

fn line_char_bounds(text: &str) -> Vec<(usize, usize)> {
    let mut bounds = Vec::new();
    let mut start = 0usize;
    for (index, ch) in text.chars().enumerate() {
        if ch == '\n' {
            bounds.push((start, index));
            start = index + 1;
        }
    }
    if start < text.chars().count() {
        bounds.push((start, text.chars().count()));
    }
    bounds
}

fn keep_text(lines: &[RecordLine], indexes: &[usize]) -> String {
    let mut ordered = indexes.to_vec();
    ordered.sort_unstable();
    ordered.dedup();
    let mut out = String::new();
    for index in ordered {
        if let Some(text) = lines.get(index).and_then(|line| line.keep.as_ref()) {
            out.push_str(text);
            out.push('\n');
        }
    }
    out
}

/// Lines this side contributes to **Use Both**.
/// An unchanged merge-base line is left out when the other side removed it.
/// A line the other side changed is kept.
fn both_side_text(
    lines: &[RecordLine],
    indexes: &[usize],
    other_lines: &[RecordLine],
    other_indexes: &[usize],
    ancestor_lines: &[&str],
) -> String {
    let mut ordered = indexes.to_vec();
    ordered.sort_unstable();
    ordered.dedup();
    let mut out = String::new();
    for index in ordered {
        let Some(line) = lines.get(index) else {
            continue;
        };
        let Some(text) = line.keep.as_ref() else {
            continue;
        };
        let unchanged = !line.insert
            && ancestor_lines
                .get(line.anchor)
                .is_some_and(|ancestor| text == ancestor);
        if unchanged && side_removed(other_lines, other_indexes, line.anchor) {
            continue;
        }
        out.push_str(text);
        out.push('\n');
    }
    out
}

fn side_removed(lines: &[RecordLine], indexes: &[usize], anchor: usize) -> bool {
    indexes.iter().any(|&index| {
        lines
            .get(index)
            .is_some_and(|line| line.anchor == anchor && !line.insert && line.keep.is_none())
    })
}

fn hunk_marker(local: &str, pull: &str) -> String {
    let mut out = String::from("<<<<<<< Local\n");
    out.push_str(local);
    if !local.is_empty() && !local.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("=======\n");
    out.push_str(pull);
    if !pull.is_empty() && !pull.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(">>>>>>> Pull\n");
    out
}

/// Replace one marker block. `None` when `index` is past the blocks still present.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn apply_conflict_region(
    text: &str,
    index: usize,
    choice: ConflictRegionChoice,
) -> Option<String> {
    let region = conflict_regions(text).into_iter().nth(index)?;
    let body = combine_conflict_sides(&region.local, &region.pull, choice);
    let body = finish_replaced_block(&body, text[..region.end].ends_with('\n'));
    let mut out = String::with_capacity(text.len());
    out.push_str(&text[..region.start]);
    out.push_str(&body);
    out.push_str(&text[region.end..]);
    Some(out)
}

/// Rendered Result text. `starts` locates each original block. `added` is the
/// byte range of each chosen replacement, which the Result pane paints green.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConflictRender {
    pub text: String,
    pub starts: Vec<usize>,
    pub added: Vec<(usize, usize)>,
}

/// Result text after applying each stored choice. Unset choices keep their marker block.
#[must_use]
pub fn render_conflict_choices(
    text: &str,
    choices: &[Option<ConflictRegionChoice>],
) -> ConflictRender {
    let regions = conflict_regions(text);
    let mut out = String::with_capacity(text.len());
    let mut starts = Vec::with_capacity(regions.len());
    let mut added = Vec::new();
    let mut cursor = 0;
    for (index, region) in regions.iter().enumerate() {
        out.push_str(&text[cursor..region.start]);
        starts.push(out.len());
        match choices.get(index).copied().flatten() {
            Some(choice) => {
                let body = combine_conflict_sides(&region.local, &region.pull, choice);
                let body = finish_replaced_block(&body, text[..region.end].ends_with('\n'));
                let start = out.len();
                out.push_str(&body);
                if out.len() > start {
                    added.push((start, out.len()));
                }
            }
            None => out.push_str(&text[region.start..region.end]),
        }
        cursor = region.end;
    }
    out.push_str(&text[cursor..]);
    ConflictRender {
        text: out,
        starts,
        added,
    }
}

/// Whole-file choice when the Result text has no marker blocks.
#[must_use]
pub fn combine_conflict_sides(local: &str, pull: &str, choice: ConflictRegionChoice) -> String {
    match choice {
        ConflictRegionChoice::Local => local.to_string(),
        ConflictRegionChoice::Pull => pull.to_string(),
        ConflictRegionChoice::Both => join_ordered_sides(local, pull, false),
        ConflictRegionChoice::BothPullFirst => join_ordered_sides(local, pull, true),
    }
}

fn join_ordered_sides(local: &str, pull: &str, pull_first: bool) -> String {
    let (first, second) = if pull_first {
        (pull, local)
    } else {
        (local, pull)
    };
    if first.is_empty() {
        second.to_string()
    } else if second.is_empty() || first.ends_with('\n') {
        format!("{first}{second}")
    } else {
        format!("{first}\n{second}")
    }
}

/// Which copy a confirmed GitHub-tab resolution stages.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ConflictPick {
    /// Stage 2. The commit already on this branch.
    Local,
    /// Stage 3. The commit that pull merged in.
    Pull,
    /// Bytes currently in the worktree, including a hand edit.
    Worktree,
}

/// Stage one side of a conflict and drop the index stages.
/// A missing side removes the worktree file. No filters, mergetool, or checkout.
pub fn write_conflict_pick(
    path: &Path,
    file: &Path,
    pick: ConflictPick,
) -> Result<(), git2::Error> {
    super::with_worktree_operation(path, "resolve conflict", || {
        write_conflict_pick_locked(path, file, pick)
    })
}

fn write_conflict_pick_locked(
    path: &Path,
    file: &Path,
    pick: ConflictPick,
) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    let conflict = index.conflict_get(&rel)?;
    let bytes = match pick {
        ConflictPick::Local => stage_bytes(&repo, conflict.our.as_ref())?,
        ConflictPick::Pull => stage_bytes(&repo, conflict.their.as_ref())?,
        ConflictPick::Worktree => worktree_bytes(&repo, &rel)?,
    };
    if let Some(bytes) = bytes {
        drop(index);
        drop(repo);
        return write_resolution(path, file, &bytes);
    }
    resolve_absent(&repo, &mut index, &rel)
}

/// Write a confirmed resolution: worktree bytes as data, then stage and
/// drop the index conflict. No filters, mergetool, or checkout.
pub fn write_resolution(path: &Path, file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    super::with_worktree_operation(path, "write conflict resolution", || {
        write_resolution_locked(path, file, bytes)
    })
}

fn write_resolution_locked(path: &Path, file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let rel = worktree_rel(&repo, file)?;
    let mut index = repo.index()?;
    index.conflict_get(&rel)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(&rel);
    if let Some(parent) = abs.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(&abs, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let meta = std::fs::metadata(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let entry = buffer_index_entry(&rel, blob_mode(&meta))?;
    index.add_frombuffer(&entry, bytes)?;
    index.conflict_remove(&rel)?;
    index.write()?;
    Ok(())
}

/// Whether a merge is in progress (`MERGE_HEAD`).
pub fn merge_in_progress(path: &Path) -> Result<bool, git2::Error> {
    Ok(merge_head_oid(&open_repository(path)?)?.is_some())
}

/// Short ids of HEAD and `MERGE_HEAD` while a merge is in progress.
/// `None` when either parent is missing.
pub fn merge_parent_ids(path: &Path) -> Result<Option<(String, String)>, git2::Error> {
    let repo = open_repository(path)?;
    let Some(pull) = merge_head_oid(&repo)? else {
        return Ok(None);
    };
    let head = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    let Some(head) = head else {
        return Ok(None);
    };
    Ok(Some((short_oid(head), short_oid(pull))))
}

/// Committer times of HEAD and `MERGE_HEAD`, in seconds.
/// `None` when either commit is missing. Local is HEAD. Pull is `MERGE_HEAD`.
pub fn merge_commit_times(path: &Path) -> Result<Option<(i64, i64)>, git2::Error> {
    let repo = open_repository(path)?;
    let Some(pull) = merge_head_oid(&repo)? else {
        return Ok(None);
    };
    let head = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    let Some(head) = head else {
        return Ok(None);
    };
    let local_time = repo.find_commit(head)?.time().seconds();
    let pull_time = repo.find_commit(pull)?.time().seconds();
    Ok(Some((local_time, pull_time)))
}

/// Dates for the resolver's two sides. With `MERGE_HEAD`: HEAD and
/// `MERGE_HEAD`. Without (a staged conflict from the R9.4 chooser): no
/// local commit, and Pull is HEAD, which already holds GitHub's version.
pub fn conflict_side_times(path: &Path) -> Result<(Option<i64>, Option<i64>), git2::Error> {
    if let Some((local, pull)) = merge_commit_times(path)? {
        return Ok((Some(local), Some(pull)));
    }
    let repo = open_repository(path)?;
    let pull = match repo.head() {
        Ok(head) => Some(head.peel_to_commit()?.time().seconds()),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    Ok((None, pull))
}

fn short_oid(oid: git2::Oid) -> String {
    oid.to_string().chars().take(7).collect()
}

pub(crate) fn merge_head_oid(repo: &git2::Repository) -> Result<Option<git2::Oid>, git2::Error> {
    match repo.find_reference("MERGE_HEAD") {
        Ok(reference) => Ok(reference.target()),
        Err(err) if is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

struct LineSpan<'a> {
    start: usize,
    end: usize,
    body: &'a str,
}

fn line_spans(text: &str) -> Vec<LineSpan<'_>> {
    let mut lines = Vec::new();
    let mut start = 0;
    while start < text.len() {
        let rest = &text[start..];
        let (body_len, end) = match rest.find('\n') {
            Some(at) => (at, start + at + 1),
            None => (rest.len(), text.len()),
        };
        let body = &text[start..start + body_len];
        let body = body.strip_suffix('\r').unwrap_or(body);
        lines.push(LineSpan { start, end, body });
        if end == start {
            break;
        }
        start = end;
    }
    lines
}

fn is_conflict_start(line: &str) -> bool {
    line.starts_with("<<<<<<<")
}

fn is_conflict_base(line: &str) -> bool {
    line.starts_with("|||||||")
}

fn is_conflict_mid(line: &str) -> bool {
    line.starts_with("=======")
}

fn is_conflict_end(line: &str) -> bool {
    line.starts_with(">>>>>>>")
}

fn finish_replaced_block(body: &str, block_ended_with_newline: bool) -> String {
    if block_ended_with_newline && !body.is_empty() && !body.ends_with('\n') {
        format!("{body}\n")
    } else {
        body.to_string()
    }
}

fn stage_bytes(
    repo: &git2::Repository,
    entry: Option<&git2::IndexEntry>,
) -> Result<Option<Vec<u8>>, git2::Error> {
    let Some(entry) = entry else {
        return Ok(None);
    };
    if entry.id.is_zero() {
        return Ok(None);
    }
    let blob = repo.find_blob(entry.id)?;
    Ok(Some(blob.content().to_vec()))
}

fn worktree_bytes(repo: &git2::Repository, rel: &Path) -> Result<Option<Vec<u8>>, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok(None);
    }
    std::fs::read(&abs)
        .map(Some)
        .map_err(|err| git2::Error::from_str(&err.to_string()))
}

fn resolve_absent(
    repo: &git2::Repository,
    index: &mut git2::Index,
    rel: &Path,
) -> Result<(), git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if abs.is_file() {
        std::fs::remove_file(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    index.conflict_remove(rel)?;
    let _ = index.remove_path(rel);
    index.write()?;
    Ok(())
}

fn conflict_path(conflict: &git2::IndexConflict) -> Option<PathBuf> {
    conflict
        .our
        .as_ref()
        .or(conflict.their.as_ref())
        .or(conflict.ancestor.as_ref())
        .and_then(|entry| std::str::from_utf8(&entry.path).ok())
        .map(PathBuf::from)
}

fn conflict_sides_in(
    repo: &git2::Repository,
    rel: &Path,
    conflict: &git2::IndexConflict,
) -> Result<ConflictSides, git2::Error> {
    let (ours_bin, ours) = blob_from_index(repo, conflict.our.as_ref())?;
    let (theirs_bin, theirs) = blob_from_index(repo, conflict.their.as_ref())?;
    let (ancestor_bin, ancestor) = blob_from_index(repo, conflict.ancestor.as_ref())?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let (result_bin, result) = worktree_text(workdir, rel)?;
    Ok(ConflictSides {
        path: rel.to_string_lossy().into_owned(),
        ours,
        theirs,
        ancestor,
        result,
        binary: ours_bin
            || theirs_bin
            || ancestor_bin
            || result_bin
            || mgr_data_image(&rel.to_string_lossy()),
    })
}

pub(crate) fn index_text(
    repo: &git2::Repository,
    index: &git2::Index,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    blob_from_index(repo, index.get_path(rel, 0).as_ref())
}

pub(crate) fn head_text(
    repo: &git2::Repository,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    let tree = match repo.head() {
        Ok(head) => Some(head.peel_to_tree()?),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    blob_text_at(repo, tree.as_ref(), &rel.to_string_lossy())
}

pub(crate) fn blob_from_index(
    repo: &git2::Repository,
    entry: Option<&git2::IndexEntry>,
) -> Result<(bool, Option<String>), git2::Error> {
    let Some(entry) = entry else {
        return Ok((false, None));
    };
    if entry.id.is_zero() {
        return Ok((false, None));
    }
    let blob = repo.find_blob(entry.id)?;
    if blob.is_binary() {
        Ok((true, None))
    } else {
        Ok((
            false,
            Some(String::from_utf8_lossy(blob.content()).into_owned()),
        ))
    }
}

pub(crate) fn worktree_text(
    workdir: &Path,
    rel: &Path,
) -> Result<(bool, Option<String>), git2::Error> {
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Ok((false, None));
    }
    let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if bytes.contains(&0) {
        Ok((true, None))
    } else {
        Ok((false, Some(String::from_utf8_lossy(&bytes).into_owned())))
    }
}

pub(crate) fn worktree_rel(repo: &git2::Repository, file: &Path) -> Result<PathBuf, git2::Error> {
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = if file.is_absolute() {
        file.to_path_buf()
    } else {
        workdir.join(file)
    };
    let rel = abs
        .strip_prefix(workdir)
        .map_err(|_| git2::Error::from_str("path outside worktree"))?;
    if rel.as_os_str().is_empty()
        || rel
            .components()
            .any(|component| matches!(component, Component::ParentDir | Component::Prefix(_)))
    {
        return Err(git2::Error::from_str("invalid path"));
    }
    Ok(rel.to_path_buf())
}

pub(crate) fn blob_mode(meta: &std::fs::Metadata) -> u32 {
    if meta.permissions().mode() & 0o111 != 0 {
        0o100755
    } else {
        0o100644
    }
}

pub(crate) fn buffer_index_entry(rel: &Path, mode: u32) -> Result<git2::IndexEntry, git2::Error> {
    let path = rel
        .to_str()
        .ok_or_else(|| git2::Error::from_str("path is not UTF-8"))?
        .replace('\\', "/")
        .into_bytes();
    if path.contains(&0) {
        return Err(git2::Error::from_str("path contains NUL"));
    }
    Ok(git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: git2::Oid::zero(),
        flags: 0,
        flags_extended: 0,
        path,
    })
}
