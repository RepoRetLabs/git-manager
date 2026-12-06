//! The R9.4 chooser at the git level: a staged path that upstream also
//! changes is settled per path before Pull runs (clone doc L54, build
//! order step 9 addendum). Mine is the staged entry plus the worktree
//! bytes; theirs is the upstream blob; base is the old HEAD blob.

use std::path::Path;

use super::{open_repository, pull_upstream, PullError, PullResult};

#[cfg(test)]
thread_local! {
    pub(super) static CHOOSER_LOCK_PROBE: std::cell::RefCell<Option<Box<dyn FnMut()>>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
fn chooser_lock_probe() {
    CHOOSER_LOCK_PROBE.with(|probe| {
        if let Some(probe) = probe.borrow_mut().as_mut() {
            probe();
        }
    });
}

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

/// Sizes for the chooser's two columns. `None` mine is a staged
/// deletion; `None` theirs means GitHub removed the file.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub struct ChooserSides {
    pub mine_bytes: Option<u64>,
    pub theirs_bytes: Option<u64>,
}

impl ChooserSides {
    /// A staged deletion has nothing to open, so Open in editor is hidden.
    #[must_use]
    pub fn mine_deleted(&self) -> bool {
        self.mine_bytes.is_none()
    }
}

/// Mine from the index (stage 0) and theirs from the upstream tracking
/// tip, for one overlapping path. Reads only.
pub fn chooser_sides(path: &Path, rel: &str) -> Result<ChooserSides, git2::Error> {
    let repo = open_repository(path)?;
    let mine_bytes = repo
        .index()?
        .get_path(Path::new(rel), 0)
        .map(|entry| u64::from(entry.file_size));
    let head = repo.head()?;
    let head_name = head
        .name()
        .ok_or_else(|| git2::Error::from_str("detached HEAD"))?;
    let upstream = repo.branch_upstream_name(head_name)?;
    let tip = repo.refname_to_id(upstream.as_str().unwrap_or_default())?;
    let theirs_bytes = repo
        .find_commit(tip)?
        .tree()?
        .get_path(Path::new(rel))
        .ok()
        .and_then(|entry| repo.find_blob(entry.id()).ok())
        .map(|blob| blob.size() as u64);
    Ok(ChooserSides {
        mine_bytes,
        theirs_bytes,
    })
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
    super::remote::with_pull_lock(path, || pull_with_choices_locked(path, choices))
}

fn pull_with_choices_locked(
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
    #[cfg(test)]
    chooser_lock_probe();
    for item in &saved {
        reset_to_head(&repo, &workdir, &item.rel)?;
    }
    let pulled = pull_upstream(path);
    #[cfg(test)]
    chooser_lock_probe();
    let repo = open_repository(path)?;
    let undo = pulled.is_err();
    for item in &saved {
        if undo || item.choice != StagedChoice::TakeTheirs {
            put_back(&repo, &workdir, item)?;
        }
        if !undo && item.choice == StagedChoice::OpenInEditor {
            write_staged_conflict(&repo, &workdir, item)?;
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
fn write_staged_conflict(
    repo: &git2::Repository,
    workdir: &Path,
    item: &Saved,
) -> Result<(), git2::Error> {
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
    index.write()?;
    if let Some(markers) =
        staged_conflict_marker_text(repo, item, template.id, theirs.map(|(id, _)| id))?
    {
        write_file(&workdir.join(&item.rel), markers.as_bytes())?;
    }
    Ok(())
}

fn staged_conflict_marker_text(
    repo: &git2::Repository,
    item: &Saved,
    ours_oid: git2::Oid,
    theirs_oid: Option<git2::Oid>,
) -> Result<Option<String>, git2::Error> {
    if super::mgr_data_image(&item.rel) {
        return Ok(None);
    }
    let ours_blob = repo.find_blob(ours_oid)?;
    if ours_blob.is_binary() || item.bytes.as_ref().is_some_and(|bytes| bytes.contains(&0)) {
        return Ok(None);
    }
    let ours =
        String::from_utf8_lossy(item.bytes.as_deref().unwrap_or_else(|| ours_blob.content()))
            .into_owned();
    let ancestor = match item.base {
        Some(id) => {
            let blob = repo.find_blob(id)?;
            if blob.is_binary() {
                return Ok(None);
            }
            Some(String::from_utf8_lossy(blob.content()).into_owned())
        }
        None => None,
    };
    let theirs = match theirs_oid {
        Some(id) => {
            let blob = repo.find_blob(id)?;
            if blob.is_binary() {
                return Ok(None);
            }
            Some(String::from_utf8_lossy(blob.content()).into_owned())
        }
        None => None,
    };
    let hunks = super::conflict_keep_hunks(ancestor.as_deref(), Some(&ours), theirs.as_deref());
    let choices = vec![None; hunks.len()];
    let rendered = super::render_kept_hunks(ancestor.as_deref(), &hunks, &choices).text;
    if !super::conflict_regions(&rendered).is_empty() {
        return Ok(Some(rendered));
    }
    let pull = theirs.as_deref().unwrap_or("");
    if ours == pull {
        return Ok(Some(ours));
    }
    let mut out = String::from("<<<<<<< HEAD\n");
    out.push_str(&ours);
    if !ours.is_empty() && !ours.ends_with('\n') {
        out.push('\n');
    }
    out.push_str("=======\n");
    out.push_str(pull);
    if !pull.is_empty() && !pull.ends_with('\n') {
        out.push('\n');
    }
    out.push_str(">>>>>>> MERGE_HEAD\n");
    Ok(Some(out))
}

fn write_file(file: &Path, bytes: &[u8]) -> Result<(), git2::Error> {
    if let Some(parent) = file.parent() {
        std::fs::create_dir_all(parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    }
    std::fs::write(file, bytes).map_err(|err| git2::Error::from_str(&err.to_string()))
}
