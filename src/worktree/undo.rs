//! Worklist undo for one worktree. `{workdir}/.git-mgr/worklist/undo.json`.
//!
//! Keys are worktree-relative paths, the same strings as `EditorPane.undo_files`.
//! Settled edits in the Files editor write this file. One stored step is one
//! GTK undo cycle (a typed word, not each letter). Opening a file restores
//! those cycles when the bytes still match the saved baseline. A different
//! baseline drops that path. Not a user jailed write.
//! Never tokens.
//!
//! Version 1:
//!
//! ```text
//! {
//!   "version": 1,
//!   "files": {
//!     "src/main.rs": {
//!       "floor": "<irreversible load>",
//!       "original": "<dirty baseline>",
//!       "undo": ["<older>", "<newer>"],
//!       "redo": ["<next>"]
//!     }
//!   }
//! }
//! ```
//!
//! `undo` is oldest first. `redo` is the next redo first.
//! `floor` is the irreversible load. `original` is the dirty baseline.
//! `undo` does not include the live buffer text.

use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Write};
use std::path::{Component, Path, PathBuf};

use crate::worktree::mgr;

pub const UNDO_VERSION: u64 = 1;
/// Whole-file cap. A larger file loads as empty.
pub const UNDO_MAX_BYTES: u64 = 2 * 1024 * 1024;
const UNDO_MAX_FILES: usize = 64;
const UNDO_MAX_STEPS: usize = 32;
const UNDO_MAX_TEXT: usize = 256 * 1024;

/// Why the buffer text changed. GTK still applies Ctrl+Z / Ctrl+Y.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UndoCapture {
    /// A user edit. A new GTK undo cycle pushes the previous text. A letter
    /// that stays in the current cycle only moves `captured`. Redo clears.
    Edit,
    /// GTK undo already moved the buffer. Pop matching undo steps.
    Undo,
    /// GTK redo already moved the buffer. Pop matching redo steps.
    Redo,
}

/// Move `captured` to `next` for one buffer change.
/// `undo` is oldest first. `redo` is the next redo first.
/// Returns true when the stacks change.
#[must_use]
pub fn capture_history(
    undo: &mut Vec<String>,
    redo: &mut Vec<String>,
    captured: &mut String,
    next: &str,
    kind: UndoCapture,
) -> bool {
    if next == captured.as_str() {
        return false;
    }
    if next.len() > UNDO_MAX_TEXT || captured.len() > UNDO_MAX_TEXT {
        *captured = next.to_string();
        return false;
    }
    match kind {
        UndoCapture::Edit => {
            let had_redo = !redo.is_empty();
            let before = undo.clone();
            if !undo.is_empty() {
                *undo = coalesce_until(undo, captured);
            }
            let compacted = *undo != before;
            let continues = undo
                .last()
                .is_some_and(|anchor| same_undo_cycle(anchor, captured, next));
            redo.clear();
            if continues {
                *captured = next.to_string();
                compacted || had_redo
            } else {
                push_capped(undo, captured.clone());
                *captured = next.to_string();
                true
            }
        }
        UndoCapture::Undo => apply_undo(undo, redo, captured, next),
        UndoCapture::Redo => apply_redo(undo, redo, captured, next),
    }
}

/// `true` when `next` stays in the GTK undo cycle that runs from `anchor`
/// through `previous`. Word breaks, newlines, and a different edit kind start
/// a new cycle. Mirrors `gtk_text_history` insert and delete chaining.
fn same_undo_cycle(anchor: &str, previous: &str, next: &str) -> bool {
    if previous == anchor || previous == next {
        return false;
    }
    insert_continues(anchor, previous, next) || delete_continues(anchor, previous, next)
}

fn as_chars(text: &str) -> Vec<char> {
    text.chars().collect()
}

fn prefix_len(left: &[char], right: &[char]) -> usize {
    left.iter().zip(right).take_while(|(a, b)| a == b).count()
}

fn suffix_len(left: &[char], right: &[char]) -> usize {
    left.iter()
        .rev()
        .zip(right.iter().rev())
        .take_while(|(a, b)| a == b)
        .count()
}

fn push_cut(cuts: &mut Vec<(usize, String)>, start: usize, text: String) {
    if cuts.iter().all(|(at, _)| *at != start) {
        cuts.push((start, text));
    }
}

/// The end-biased and start-biased places `after` can be `before` plus one insert.
fn insertion_cuts(before: &str, after: &str) -> Vec<(usize, String)> {
    let before = as_chars(before);
    let after = as_chars(after);
    if after.len() <= before.len() {
        return Vec::new();
    }
    let extra = after.len() - before.len();
    let mut cuts = Vec::new();
    let head = prefix_len(&before, &after);
    if head + extra <= after.len() && after[head + extra..] == before[head..] {
        push_cut(&mut cuts, head, after[head..head + extra].iter().collect());
    }
    let tail = suffix_len(&before, &after);
    if before.len() >= tail {
        let start = before.len() - tail;
        if start + extra <= after.len()
            && after[..start] == before[..start]
            && after[start + extra..] == before[start..]
        {
            push_cut(
                &mut cuts,
                start,
                after[start..start + extra].iter().collect(),
            );
        }
    }
    cuts
}

/// The end-biased and start-biased places `after` can be `before` minus one span.
fn deletion_cuts(before: &str, after: &str) -> Vec<(usize, String)> {
    let before = as_chars(before);
    let after = as_chars(after);
    if before.len() <= after.len() {
        return Vec::new();
    }
    let missing = before.len() - after.len();
    let mut cuts = Vec::new();
    let head = prefix_len(&before, &after);
    if head + missing <= before.len() && before[head + missing..] == after[head..] {
        push_cut(
            &mut cuts,
            head,
            before[head..head + missing].iter().collect(),
        );
    }
    let tail = suffix_len(&before, &after);
    if before.len() >= missing + tail {
        let start = before.len() - missing - tail;
        if before[..start] == after[..start] && before[start + missing..] == after[start..] {
            push_cut(
                &mut cuts,
                start,
                before[start..start + missing].iter().collect(),
            );
        }
    }
    cuts
}

fn insert_continues(anchor: &str, previous: &str, next: &str) -> bool {
    for (start_o, inserted) in insertion_cuts(anchor, previous) {
        let end_o = start_o + inserted.chars().count();
        for (start_n, step) in insertion_cuts(previous, next) {
            if start_n == end_o && insert_can_chain(&inserted, &step) {
                return true;
            }
        }
    }
    false
}

fn delete_continues(anchor: &str, previous: &str, next: &str) -> bool {
    for (start_o, deleted) in deletion_cuts(anchor, previous) {
        for (start_n, removed) in deletion_cuts(previous, next) {
            if removed.chars().count() != 1 {
                continue;
            }
            if start_n + 1 == start_o {
                return true;
            }
            if start_n == start_o && delete_key_can_chain(&deleted, &removed) {
                return true;
            }
        }
    }
    false
}

fn insert_can_chain(action: &str, other: &str) -> bool {
    let other_chars: Vec<char> = other.chars().collect();
    if other_chars.len() > 1000 {
        return false;
    }
    if action.contains('\n') || other.contains('\n') {
        return false;
    }
    let ends_space = action
        .as_bytes()
        .last()
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | 0x0B | 0x0C | b'\n' | b'\r'));
    if (action.is_empty() || ends_space)
        && !other_chars.is_empty()
        && other_chars.iter().all(|c| gtk_space(*c))
    {
        return true;
    }
    if other_chars.first().is_some_and(|c| gtk_space(*c)) {
        return false;
    }
    if other_chars.len() > 1 && other_chars.iter().any(|c| gtk_space(*c)) {
        return false;
    }
    true
}

fn delete_key_can_chain(existing: &str, new_deleted: &str) -> bool {
    let new_chars: Vec<char> = new_deleted.chars().collect();
    if !new_chars.iter().any(|c| gtk_space(*c)) {
        return true;
    }
    !existing.is_empty() && existing.chars().all(gtk_space)
}

fn gtk_space(ch: char) -> bool {
    matches!(
        ch,
        ' ' | '\t'
            | '\u{000B}'
            | '\u{000C}'
            | '\u{00A0}'
            | '\u{1680}'
            | '\u{2028}'
            | '\u{2029}'
            | '\u{202F}'
            | '\u{205F}'
            | '\u{3000}'
    ) || ('\u{2000}'..='\u{200A}').contains(&ch)
}

/// Drop per-character snapshots. `undo` is oldest first and does not include
/// `live`. The result is the text at each cycle boundary before `live`.
fn coalesce_until(undo: &[String], live: &str) -> Vec<String> {
    if undo.is_empty() {
        return Vec::new();
    }
    let mut states = undo.to_vec();
    if states.last().map(String::as_str) != Some(live) {
        states.push(live.to_string());
    }
    let mut states = coalesce_states(&states);
    if states.last().map(String::as_str) == Some(live) {
        states.pop();
    }
    states
}

fn coalesce_after(live: &str, redo: &[String]) -> Vec<String> {
    if redo.is_empty() {
        return Vec::new();
    }
    let mut states = Vec::with_capacity(redo.len() + 1);
    states.push(live.to_string());
    for step in redo {
        if states.last().map(String::as_str) != Some(step.as_str()) {
            states.push(step.clone());
        }
    }
    coalesce_states(&states).into_iter().skip(1).collect()
}

fn coalesce_states(states: &[String]) -> Vec<String> {
    if states.is_empty() {
        return Vec::new();
    }
    let mut out = vec![states[0].clone()];
    let mut anchor = states[0].clone();
    let mut prev = states[0].clone();
    for state in states.iter().skip(1) {
        if state == &prev {
            continue;
        }
        if prev != anchor && same_undo_cycle(&anchor, &prev, state) {
            prev = state.clone();
            continue;
        }
        if out.last().is_some_and(|last| last != &prev) {
            out.push(prev.clone());
        }
        anchor.clone_from(&prev);
        prev.clone_from(state);
    }
    if out.last().is_some_and(|last| last != &prev) {
        out.push(prev);
    }
    out
}

fn push_capped(stack: &mut Vec<String>, text: String) {
    stack.push(text);
    if stack.len() > UNDO_MAX_STEPS {
        let extra = stack.len() - UNDO_MAX_STEPS;
        stack.drain(0..extra);
    }
}

fn apply_undo(
    undo: &mut Vec<String>,
    redo: &mut Vec<String>,
    captured: &mut String,
    next: &str,
) -> bool {
    push_capped(redo, std::mem::replace(captured, next.to_string()));
    if let Some(pos) = undo.iter().rposition(|step| step == next) {
        undo.truncate(pos);
    } else {
        undo.clear();
    }
    true
}

/// How to put a stored history back into a buffer.
/// `forward` is applied after an irreversible `floor`, then `rewind` undos
/// land on the file text so redo steps stay reachable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UndoReplay {
    pub floor: String,
    pub original: String,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
    pub forward: Vec<String>,
    pub rewind: usize,
}

/// Restore when `disk` is still the saved baseline.
/// A different baseline, including a file that only happens to equal the old
/// floor, is an outside edit: the caller keeps `disk` and drops the entry.
#[must_use]
pub fn plan_undo_restore(disk: &str, record: &FileUndoRecord) -> Option<UndoReplay> {
    if disk != record.original {
        return None;
    }
    if record.undo.is_empty() && record.redo.is_empty() {
        return None;
    }
    let undo = coalesce_until(&record.undo, disk);
    let redo = coalesce_after(disk, &record.redo);
    if undo.is_empty() && redo.is_empty() {
        return None;
    }
    let mut forward = Vec::new();
    for step in &undo {
        if step == &record.floor || forward.last() == Some(step) {
            continue;
        }
        forward.push(step.clone());
    }
    if disk != record.floor && forward.last().map(String::as_str) != Some(disk) {
        forward.push(disk.to_string());
    }
    for step in &redo {
        if forward.last().map(String::as_str) != Some(step.as_str()) {
            forward.push(step.clone());
        }
    }
    if forward.is_empty() {
        return None;
    }
    let rewind = redo.len();
    Some(UndoReplay {
        floor: record.floor.clone(),
        original: record.original.clone(),
        undo,
        redo,
        forward,
        rewind,
    })
}

fn apply_redo(
    undo: &mut Vec<String>,
    redo: &mut Vec<String>,
    captured: &mut String,
    next: &str,
) -> bool {
    push_capped(undo, std::mem::replace(captured, next.to_string()));
    if let Some(pos) = redo.iter().position(|step| step == next) {
        redo.drain(0..=pos);
    } else {
        redo.clear();
    }
    true
}

/// One path's stored undo. Text snapshots, not a GtkSourceView buffer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileUndoRecord {
    pub floor: String,
    pub original: String,
    pub undo: Vec<String>,
    pub redo: Vec<String>,
}

/// `{workdir}/.git-mgr/worklist/undo.json`. Does not create the directory.
#[must_use]
pub fn undo_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join("worklist").join("undo.json")
}

/// A worktree-relative file path. Refuses absolute, `..`, `.git`, and `.git-mgr`.
#[must_use]
pub fn undo_rel_ok(rel: &str) -> bool {
    if rel.is_empty() || rel.contains('\0') || rel.contains('\\') {
        return false;
    }
    let path = Path::new(rel);
    if path.is_absolute() {
        return false;
    }
    let mut saw_name = false;
    for component in path.components() {
        match component {
            Component::Normal(name) => {
                let Some(name) = name.to_str() else {
                    return false;
                };
                if name == ".git" || name == mgr::GIT_MGR_DIR {
                    return false;
                }
                saw_name = true;
            }
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => return false,
        }
    }
    saw_name
}

/// Load the document. Missing, oversized, corrupt, or unknown-version files are empty.
#[must_use]
pub fn load_undo(workdir: &Path) -> BTreeMap<String, FileUndoRecord> {
    let path = undo_path(workdir);
    let Ok(meta) = fs::metadata(&path) else {
        return BTreeMap::new();
    };
    if !meta.is_file() || meta.len() > UNDO_MAX_BYTES {
        return BTreeMap::new();
    }
    let Ok(text) = fs::read_to_string(&path) else {
        return BTreeMap::new();
    };
    parse_undo(&text).unwrap_or_default()
}

/// Write the document (create dirs; atomic rename). An empty map still writes.
pub fn store_undo(workdir: &Path, files: &BTreeMap<String, FileUndoRecord>) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "save worklist undo", || {
        if files.len() > UNDO_MAX_FILES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "undo document has too many paths",
            ));
        }
        for (rel, record) in files {
            if !undo_rel_ok(rel) || !record_ok(record) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidInput,
                    "undo path or snapshot is not storable",
                ));
            }
        }
        let body = undo_body(files);
        if body.len() as u64 > UNDO_MAX_BYTES {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "undo document is too large",
            ));
        }
        let dest = undo_path(workdir);
        let Some(parent) = dest.parent() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid undo path",
            ));
        };
        fs::create_dir_all(parent)?;
        let tmp = dest.with_extension("json.tmp");
        {
            let mut file = fs::File::create(&tmp)?;
            file.write_all(body.as_bytes())?;
            file.sync_all()?;
        }
        fs::rename(&tmp, &dest)
    })
}

fn record_ok(record: &FileUndoRecord) -> bool {
    text_ok(&record.floor)
        && text_ok(&record.original)
        && stack_ok(&record.undo)
        && stack_ok(&record.redo)
}

fn text_ok(text: &str) -> bool {
    text.len() <= UNDO_MAX_TEXT
}

fn stack_ok(steps: &[String]) -> bool {
    steps.len() <= UNDO_MAX_STEPS && steps.iter().all(|step| text_ok(step))
}

fn undo_body(files: &BTreeMap<String, FileUndoRecord>) -> String {
    let mut body = format!("{{\n  \"version\": {UNDO_VERSION},\n  \"files\": {{");
    for (index, (rel, record)) in files.iter().enumerate() {
        if index > 0 {
            body.push(',');
        }
        body.push_str("\n    ");
        body.push_str(&json_string(rel));
        body.push_str(": {\n      \"floor\": ");
        body.push_str(&json_string(&record.floor));
        body.push_str(",\n      \"original\": ");
        body.push_str(&json_string(&record.original));
        body.push_str(",\n      \"undo\": ");
        write_stack(&mut body, &record.undo);
        body.push_str(",\n      \"redo\": ");
        write_stack(&mut body, &record.redo);
        body.push_str("\n    }");
    }
    if !files.is_empty() {
        body.push('\n');
        body.push_str("  ");
    }
    body.push_str("}\n}\n");
    body
}

fn write_stack(body: &mut String, steps: &[String]) {
    body.push('[');
    for (index, step) in steps.iter().enumerate() {
        if index > 0 {
            body.push_str(", ");
        }
        body.push_str(&json_string(step));
    }
    body.push(']');
}

fn json_string(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_else(|_| "\"\"".to_string())
}

fn parse_undo(text: &str) -> Option<BTreeMap<String, FileUndoRecord>> {
    let value: serde_json::Value = serde_json::from_str(text).ok()?;
    let map = value.as_object()?;
    if map.get("version")?.as_u64()? != UNDO_VERSION {
        return None;
    }
    let files = map.get("files")?.as_object()?;
    if files.len() > UNDO_MAX_FILES {
        return None;
    }
    let mut out = BTreeMap::new();
    for (rel, value) in files {
        let rel = rel.trim();
        if !undo_rel_ok(rel) {
            continue;
        }
        let Some(record) = parse_record(value) else {
            continue;
        };
        out.insert(rel.to_string(), record);
    }
    Some(out)
}

fn parse_record(value: &serde_json::Value) -> Option<FileUndoRecord> {
    let map = value.as_object()?;
    let record = FileUndoRecord {
        floor: map.get("floor")?.as_str()?.to_string(),
        original: map.get("original")?.as_str()?.to_string(),
        undo: parse_stack(map.get("undo")?)?,
        redo: parse_stack(map.get("redo")?)?,
    };
    record_ok(&record).then_some(record)
}

fn parse_stack(value: &serde_json::Value) -> Option<Vec<String>> {
    let items = value.as_array()?;
    if items.len() > UNDO_MAX_STEPS {
        return None;
    }
    let mut steps = Vec::with_capacity(items.len());
    for item in items {
        let text = item.as_str()?.to_string();
        if !text_ok(&text) {
            return None;
        }
        steps.push(text);
    }
    Some(steps)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> FileUndoRecord {
        FileUndoRecord {
            floor: "loaded\n".to_string(),
            original: "loaded\n".to_string(),
            undo: vec!["loaded\n".to_string(), "edited\n".to_string()],
            redo: vec!["later\n".to_string()],
        }
    }

    #[test]
    fn capture_edit_undo_redo_then_store_round_trip() {
        let tmp = tempfile::tempdir().expect("temp");
        let mut undo = Vec::new();
        let mut redo = Vec::new();
        let mut captured = "a".to_string();
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "ab",
            UndoCapture::Edit
        ));
        assert!(!capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "abc",
            UndoCapture::Edit
        ));
        assert_eq!(undo, vec!["a".to_string()]);
        assert_eq!(captured, "abc");
        assert!(redo.is_empty());
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "a",
            UndoCapture::Undo
        ));
        assert!(undo.is_empty());
        assert_eq!(redo, vec!["abc".to_string()]);
        assert_eq!(captured, "a");
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "abc",
            UndoCapture::Redo
        ));
        assert_eq!(undo, vec!["a".to_string()]);
        assert!(redo.is_empty());
        assert_eq!(captured, "abc");
        let mut files = BTreeMap::new();
        files.insert(
            "src/main.rs".to_string(),
            FileUndoRecord {
                floor: "a".to_string(),
                original: "a".to_string(),
                undo,
                redo,
            },
        );
        store_undo(tmp.path(), &files).expect("store");
        assert_eq!(load_undo(tmp.path()), files);
    }

    #[test]
    fn restore_plan_replays_when_disk_matches_baseline_and_refuses_outside_edits() {
        let record = FileUndoRecord {
            floor: "a".to_string(),
            original: "abc".to_string(),
            undo: vec!["a".to_string(), "ab".to_string()],
            redo: Vec::new(),
        };
        let plan = plan_undo_restore("abc", &record).expect("restore");
        assert_eq!(plan.floor, "a");
        assert_eq!(plan.undo, vec!["a".to_string()]);
        assert_eq!(plan.forward, vec!["abc".to_string()]);
        assert_eq!(plan.rewind, 0);
        assert!(plan_undo_restore("zzz", &record).is_none());
        // Disk fell back to the floor while the baseline is the later text.
        assert!(plan_undo_restore("a", &record).is_none());
        let with_redo = FileUndoRecord {
            floor: "a".to_string(),
            original: "ab".to_string(),
            undo: vec!["a".to_string()],
            redo: vec!["abc".to_string()],
        };
        let plan = plan_undo_restore("ab", &with_redo).expect("redo");
        assert_eq!(plan.forward, vec!["ab".to_string(), "abc".to_string()]);
        assert_eq!(plan.rewind, 1);
        assert_eq!(plan.redo, vec!["abc".to_string()]);
    }

    fn type_chars(start: &str, chars: &str) -> (Vec<String>, String) {
        let mut undo = Vec::new();
        let mut redo = Vec::new();
        let mut captured = start.to_string();
        let mut text = start.to_string();
        for ch in chars.chars() {
            text.push(ch);
            let _ = capture_history(
                &mut undo,
                &mut redo,
                &mut captured,
                &text,
                UndoCapture::Edit,
            );
        }
        (undo, captured)
    }

    #[test]
    fn undo_cycles_match_typed_words_not_letters() {
        let (undo, captured) = type_chars("", "hello world");
        assert_eq!(captured, "hello world");
        assert_eq!(undo, vec!["".to_string(), "hello".to_string()]);
        let (undo, captured) = type_chars("", "ab\ncd");
        assert_eq!(captured, "ab\ncd");
        assert_eq!(
            undo,
            vec!["".to_string(), "ab".to_string(), "ab\n".to_string()]
        );
        let (undo, captured) = type_chars("", "  return");
        assert_eq!(captured, "  return");
        assert_eq!(undo, vec!["".to_string()]);
    }

    #[test]
    fn backspace_is_one_cycle_and_delete_key_stops_at_a_space() {
        let mut undo = Vec::new();
        let mut redo = Vec::new();
        let mut captured = "hello world".to_string();
        let chars: Vec<char> = captured.chars().collect();
        for len in (0..chars.len()).rev() {
            let next: String = chars[..len].iter().collect();
            let _ = capture_history(
                &mut undo,
                &mut redo,
                &mut captured,
                &next,
                UndoCapture::Edit,
            );
        }
        assert_eq!(captured, "");
        assert_eq!(undo, vec!["hello world".to_string()]);

        undo.clear();
        redo.clear();
        captured = "hello world".to_string();
        let chars: Vec<char> = captured.chars().collect();
        for start in 1..=chars.len() {
            let next: String = chars[start..].iter().collect();
            let _ = capture_history(
                &mut undo,
                &mut redo,
                &mut captured,
                &next,
                UndoCapture::Edit,
            );
        }
        assert_eq!(captured, "");
        assert_eq!(undo, vec!["hello world".to_string(), " world".to_string()]);
    }

    #[test]
    fn per_letter_history_restores_as_word_cycles() {
        let mut undo = Vec::new();
        let mut text = String::new();
        for ch in "hello world".chars() {
            undo.push(text.clone());
            text.push(ch);
        }
        let record = FileUndoRecord {
            floor: String::new(),
            original: text.clone(),
            undo,
            redo: Vec::new(),
        };
        let plan = plan_undo_restore(&text, &record).expect("words");
        assert_eq!(plan.undo, vec!["".to_string(), "hello".to_string()]);
        assert_eq!(
            plan.forward,
            vec!["hello".to_string(), "hello world".to_string()]
        );
        assert!(plan.redo.is_empty());
    }

    #[test]
    fn undo_rel_refuses_escape_and_app_dirs() {
        assert!(undo_rel_ok("src/main.rs"));
        assert!(!undo_rel_ok(""));
        assert!(!undo_rel_ok("../outside"));
        assert!(!undo_rel_ok("/etc/passwd"));
        assert!(!undo_rel_ok(".git/config"));
        assert!(!undo_rel_ok(".git-mgr/worklist/undo.json"));
        assert!(!undo_rel_ok("src/.git-mgr/x"));
        assert!(!undo_rel_ok("a\\b"));
    }

    #[test]
    fn missing_undo_file_loads_empty() {
        let tmp = tempfile::tempdir().expect("temp");
        assert!(load_undo(tmp.path()).is_empty());
        store_undo(tmp.path(), &BTreeMap::new()).expect("empty");
        assert!(load_undo(tmp.path()).is_empty());
        assert!(undo_path(tmp.path()).is_file());
    }

    #[test]
    fn undo_round_trip_one_path() {
        let tmp = tempfile::tempdir().expect("temp");
        let mut files = BTreeMap::new();
        files.insert("src/main.rs".to_string(), sample());
        store_undo(tmp.path(), &files).expect("store");
        assert_eq!(load_undo(tmp.path()), files);
    }

    #[test]
    fn store_refuses_jailed_paths_and_oversize_text() {
        let tmp = tempfile::tempdir().expect("temp");
        let mut files = BTreeMap::new();
        files.insert("../outside".to_string(), sample());
        assert!(store_undo(tmp.path(), &files).is_err());
        files.clear();
        files.insert(".git/config".to_string(), sample());
        assert!(store_undo(tmp.path(), &files).is_err());
        let mut huge = sample();
        huge.floor = "x".repeat(UNDO_MAX_TEXT + 1);
        files.clear();
        files.insert("src/main.rs".to_string(), huge);
        assert!(store_undo(tmp.path(), &files).is_err());
        assert!(load_undo(tmp.path()).is_empty());
    }

    #[test]
    fn load_refuses_oversize_bad_version_and_bad_paths() {
        let tmp = tempfile::tempdir().expect("temp");
        let path = undo_path(tmp.path());
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, "not json").expect("corrupt");
        assert!(load_undo(tmp.path()).is_empty());
        fs::write(&path, r#"{"version":99,"files":{}}"#).expect("version");
        assert!(load_undo(tmp.path()).is_empty());
        fs::write(
            &path,
            concat!(
                r#"{"version":1,"files":{"#,
                r#""../x":{"floor":"a","original":"a","undo":[],"redo":[]},"#,
                r#""ok.rs":{"floor":"f","original":"o","undo":["u"],"redo":[]},"#,
                r#"".git/config":{"floor":"a","original":"a","undo":[],"redo":[]}}}"#,
            ),
        )
        .expect("filter");
        let loaded = load_undo(tmp.path());
        assert_eq!(loaded.len(), 1);
        let record = loaded.get("ok.rs").expect("ok");
        assert_eq!(record.floor, "f");
        assert_eq!(record.original, "o");
        assert_eq!(record.undo, vec!["u".to_string()]);
        assert!(record.redo.is_empty());
        let big = vec![b'x'; (UNDO_MAX_BYTES as usize) + 1];
        fs::write(&path, big).expect("oversize");
        assert!(load_undo(tmp.path()).is_empty());
    }
}
