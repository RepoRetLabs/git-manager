//! The R9.4 chooser at the git level: a staged path that upstream also
//! changes is settled per path before Pull runs (clone doc L54, build
//! order step 9 addendum). Mine is the staged entry plus the worktree
//! bytes; theirs is the upstream blob; base is the old HEAD blob.

use std::path::Path;

use super::{open_repository, pull_upstream, PullError, PullResult};

/// Dialog copy. Plain words for the chooser only; the resolver keeps its
/// Local / Pull labels (open item g).
pub const CHOOSER_MINE_LABEL: &str = "Your version";
pub const CHOOSER_THEIRS_LABEL: &str = "GitHub version";
pub const CHOOSER_KEEP_MINE: &str = "Keep mine";
pub const CHOOSER_TAKE_THEIRS: &str = "Take theirs";
pub const CHOOSER_OPEN_IN_EDITOR: &str = "Open in editor";

/// The heading for one overlapping path.
pub fn chooser_heading(path: &str) -> String {
    format!("{path} also changed on GitHub")
}

/// What Take theirs says before it acts.
pub fn take_theirs_warning(path: &str) -> String {
    format!("Your staged version of {path} will be discarded.")
}

/// One answer from the chooser.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StagedChoice {
    /// Pull, then stage mine again on top (resolver: Keep Local).
    KeepMine,
    /// Discard mine and Pull (resolver: Keep Pull).
    TakeTheirs,
    /// Keep mine, then hand the path to the resolver as a staged conflict.
    OpenInEditor,
}

impl StagedChoice {
    /// Only Take theirs throws the user's version away.
    pub fn discards_mine(self) -> bool {
        matches!(self, StagedChoice::TakeTheirs)
    }
}

/// Mine for one path, saved before the path is reset to HEAD.
struct Saved {
    rel: String,
    choice: StagedChoice,
    entry: Option<git2::IndexEntry>,
    bytes: Option<Vec<u8>>,
    base: Option<git2::Oid>,
}

/// Pull with one answer per overlapping path. A path left unanswered gives
/// [`PullError::StagedOverlap`] again with nothing changed. If Pull fails,
/// every saved path is put back, so nothing changes.
pub fn pull_with_choices(
    path: &Path,
    choices: &[(String, StagedChoice)],
) -> Result<PullResult, PullError> {
    let overlap = match pull_upstream(path) {
        Err(PullError::StagedOverlap(overlap)) => overlap.paths().to_vec(),
        other => return other,
    };
    if overlap
        .iter()
        .any(|rel| !choices.iter().any(|(path, _)| path == rel))
    {
        return pull_upstream(path);
    }
    let repo = open_repository(path)?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?
        .to_path_buf();
    let head = repo.head()?.peel_to_tree()?;
    let mut saved = Vec::new();
    for (rel, choice) in choices.iter().filter(|(rel, _)| overlap.contains(rel)) {
        let index = repo.index()?;
        saved.push(Saved {
            rel: rel.clone(),
            choice: *choice,
            entry: index.get_path(Path::new(rel), 0),
            bytes: std::fs::read(workdir.join(rel)).ok(),
            base: head.get_path(Path::new(rel)).ok().map(|item| item.id()),
        });
    }
    for item in &saved {
        reset_to_head(&repo, &workdir, &item.rel)?;
    }
    let pulled = pull_upstream(path);
    let repo = open_repository(path)?;
    let undo = pulled.is_err();
    for item in &saved {
        if undo || item.choice != StagedChoice::TakeTheirs {
            put_back(&repo, &workdir, item)?;
        }
        if !undo && item.choice == StagedChoice::OpenInEditor {
            write_staged_conflict(&repo, item)?;
        }
    }
    pulled
}

/// Index and worktree for `rel` back to HEAD (removed when HEAD lacks it).
fn reset_to_head(repo: &git2::Repository, workdir: &Path, rel: &str) -> Result<(), git2::Error> {
    let head = repo.head()?.peel_to_tree()?;
    let mut index = repo.index()?;
    let file = workdir.join(rel);
    match head.get_path(Path::new(rel)) {
        Ok(item) => {
            let blob = repo.find_blob(item.id())?;
            write_file(&file, blob.content())?;
            index.add_path(Path::new(rel))?;
        }
        Err(_) => {
            let _ = std::fs::remove_file(&file);
            let _ = index.remove_path(Path::new(rel));
        }
    }
    index.write()
}

/// Mine back: the saved worktree bytes and the saved index entry.
fn put_back(repo: &git2::Repository, workdir: &Path, item: &Saved) -> Result<(), git2::Error> {
    let file = workdir.join(&item.rel);
    match &item.bytes {
        Some(bytes) => write_file(&file, bytes)?,
        None => {
            let _ = std::fs::remove_file(&file);
        }
    }
    let mut index = repo.index()?;
    index.read(true)?;
    match &item.entry {
        Some(entry) => index.add(entry)?,
        None => {
            let _ = index.remove_path(Path::new(&item.rel));
        }
    }
    index.write()
}

/// Stages 1/2/3 (base / mine / theirs) for the resolver. No MERGE_HEAD.
fn write_staged_conflict(repo: &git2::Repository, item: &Saved) -> Result<(), git2::Error> {
    let theirs = repo
        .head()?
        .peel_to_tree()?
        .get_path(Path::new(&item.rel))
        .ok()
        .map(|entry| (entry.id(), entry.filemode() as u32));
    let mut index = repo.index()?;
    index.read(true)?;
    let template = item
        .entry
        .as_ref()
        .ok_or_else(|| git2::Error::from_str("nothing staged to compare"))?;
    let stage = |id: git2::Oid, mode: u32, stage: u16| git2::IndexEntry {
        ctime: template.ctime,
        mtime: template.mtime,
        dev: 0,
        ino: 0,
        mode,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: (template.flags & 0x0fff) | (stage << 12),
        flags_extended: 0,
        path: template.path.clone(),
    };
    index.remove_path(Path::new(&item.rel))?;
    let mut conflicts = Vec::new();
    if let Some(base) = item.base {
        conflicts.push(stage(base, template.mode, 1));
    }
    conflicts.push(stage(template.id, template.mode, 2));
    if let Some((id, mode)) = theirs {
        conflicts.push(stage(id, mode, 3));
    }
    for entry in &conflicts {
        index.add(entry)?;
    }
    index.write()
}

fn write_file(file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(file, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))
}
