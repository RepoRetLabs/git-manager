//! Worklist undo for one worktree. `{workdir}/.git-mgr/worklist/undo.json`.
//!
//! Keys are worktree-relative paths, the same strings as `EditorPane.undo_files`.
//! Settled edits in the Files editor write this file. Opening a file restores
//! it when the bytes still match the saved baseline. A different baseline
//! drops that path. Not a user jailed write.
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
    /// A user edit. The previous text becomes one undo step and redo clears.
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
            push_capped(undo, captured.clone());
            redo.clear();
            *captured = next.to_string();
            true
        }
        UndoCapture::Undo => apply_undo(undo, redo, captured, next),
        UndoCapture::Redo => apply_redo(undo, redo, captured, next),
    }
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
    let mut forward = Vec::new();
    for step in &record.undo {
        if step == &record.floor || forward.last() == Some(step) {
            continue;
        }
        forward.push(step.clone());
    }
    if disk != record.floor && forward.last() != Some(&disk.to_string()) {
        forward.push(disk.to_string());
    }
    for step in &record.redo {
        if forward.last() != Some(step) {
            forward.push(step.clone());
        }
    }
    if forward.is_empty() {
        return None;
    }
    Some(UndoReplay {
        floor: record.floor.clone(),
        original: record.original.clone(),
        undo: record.undo.clone(),
        redo: record.redo.clone(),
        forward,
        rewind: record.redo.len(),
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
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "abc",
            UndoCapture::Edit
        ));
        assert_eq!(undo, vec!["a".to_string(), "ab".to_string()]);
        assert_eq!(captured, "abc");
        assert!(redo.is_empty());
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "ab",
            UndoCapture::Undo
        ));
        assert_eq!(undo, vec!["a".to_string()]);
        assert_eq!(redo, vec!["abc".to_string()]);
        assert_eq!(captured, "ab");
        assert!(capture_history(
            &mut undo,
            &mut redo,
            &mut captured,
            "abc",
            UndoCapture::Redo
        ));
        assert_eq!(undo, vec!["a".to_string(), "ab".to_string()]);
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
        assert_eq!(plan.forward, vec!["ab".to_string(), "abc".to_string()]);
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
