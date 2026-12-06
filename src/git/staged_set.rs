//! The user's staged set (`git diff --cached`), set aside for an automatic
//! operation and put back byte for byte (clone doc L54, build order R4.1).
//!
//! Pull uses it so a merge commit never takes staged `.git-mgr/data`. The

use std::io::Write;
use std::path::{Path, PathBuf};

/// `GIT_INDEX_ENTRY_INTENT_TO_ADD` (`git add -N`).
const INTENT_TO_ADD: u16 = 1 << 13;

/// Index entries that differ from HEAD, copied whole, plus HEAD paths the
/// index dropped. Restoring by entry (blob id, mode, flags) rather than by
/// path keeps partial hunks, renames and intent-to-add exact.
#[derive(Debug, Default)]
pub(crate) struct StagedSet {
    entries: Vec<git2::IndexEntry>,
    removed: Vec<Vec<u8>>,
}

impl StagedSet {
    /// Read the staged set. Refuses an index with conflicts.
    pub(crate) fn read(repo: &git2::Repository) -> Result<Self, git2::Error> {
        let index = repo.index()?;
        if index.has_conflicts() {
            return Err(git2::Error::from_str("unresolved conflicts"));
        }
        let head = head_tree(repo)?;
        let mut set = StagedSet::default();
        for entry in index.iter() {
            let ita = entry.flags_extended & INTENT_TO_ADD != 0;
            let same = head
                .as_ref()
                .and_then(|tree| tree.get_path(utf8_path(&entry.path).ok()?).ok())
                .is_some_and(|item| item.id() == entry.id && item.filemode() as u32 == entry.mode);
            if ita || !same {
                set.entries.push(entry);
            }
        }
        if let Some(tree) = &head {
            let mut walk_err = None;
            tree.walk(git2::TreeWalkMode::PreOrder, |root, item| {
                if item.kind() == Some(git2::ObjectType::Tree) {
                    return git2::TreeWalkResult::Ok;
                }
                let mut path = root.as_bytes().to_vec();
                path.extend_from_slice(item.name_bytes());
                match utf8_path(&path) {
                    Ok(rel) if index.get_path(rel, 0).is_none() => set.removed.push(path),
                    Ok(_) => {}
                    Err(err) => {
                        walk_err = Some(err);
                        return git2::TreeWalkResult::Abort;
                    }
                }
                git2::TreeWalkResult::Ok
            })?;
            if let Some(err) = walk_err {
                return Err(err);
            }
        }
        Ok(set)
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.entries.is_empty() && self.removed.is_empty()
    }

    /// Staged paths that also change between `head` and `upstream`, sorted
    /// and unique. Putting the set back would undo those upstream changes.
    pub(crate) fn overlapping_paths(
        &self,
        repo: &git2::Repository,
        head: git2::Oid,
        upstream: git2::Oid,
    ) -> Result<Vec<String>, git2::Error> {
        if self.is_empty() {
            return Ok(Vec::new());
        }
        let old = repo.find_commit(head)?.tree()?;
        let new = repo.find_commit(upstream)?.tree()?;
        let diff = repo.diff_tree_to_tree(Some(&old), Some(&new), None)?;
        let staged = |bytes: &&[u8]| {
            self.entries.iter().any(|entry| entry.path == *bytes)
                || self.removed.iter().any(|path| path == bytes)
        };
        let mut paths: Vec<String> = diff
            .deltas()
            .flat_map(|delta| [delta.old_file().path_bytes(), delta.new_file().path_bytes()])
            .flatten()
            .filter(staged)
            .map(|bytes| String::from_utf8_lossy(bytes).into_owned())
            .collect();
        paths.sort();
        paths.dedup();
        Ok(paths)
    }

    /// Unstage the set (index back to HEAD for those paths), run `op`, then
    /// put the set back, also when `op` fails. The worktree is not touched.
    pub(crate) fn with_set_aside<T>(
        self,
        repo: &git2::Repository,
        op: impl FnOnce() -> Result<T, git2::Error>,
    ) -> Result<T, git2::Error> {
        if self.is_empty() {
            return op();
        }
        let backup = backup_index(repo)?;
        if let Err(err) = self.set_aside(repo) {
            return Err(git2::Error::from_str(&format!(
                "could not set aside staged index: {err}; original index saved at {}",
                backup.display()
            )));
        }
        let result = op();
        if let Err(err) = self.restore(repo) {
            let operation = result
                .err()
                .map(|error| format!("operation failed: {error}; "))
                .unwrap_or_default();
            return Err(git2::Error::from_str(&format!(
                "{operation}could not restore staged index: {err}; original index saved at {}",
                backup.display()
            )));
        }
        let value = result.map_err(|err| {
            git2::Error::from_str(&format!(
                "operation failed: {err}; original index saved at {}",
                backup.display()
            ))
        })?;
        if let Err(err) = std::fs::remove_file(&backup) {
            return Err(git2::Error::from_str(&format!(
                "staged index was restored but its recovery copy could not be removed at {}: {err}",
                backup.display()
            )));
        }
        Ok(value)
    }

    fn set_aside(&self, repo: &git2::Repository) -> Result<(), git2::Error> {
        let head = head_tree(repo)?;
        let mut index = repo.index()?;
        let paths = self.entries.iter().map(|entry| &entry.path);
        for path in paths.chain(self.removed.iter()) {
            let rel = utf8_path(path)?;
            match head.as_ref().and_then(|tree| tree.get_path(rel).ok()) {
                Some(item) => index.add(&head_entry(path, &item))?,
                None => index.remove(rel, 0)?,
            }
        }
        index.write()
    }

    fn restore(&self, repo: &git2::Repository) -> Result<(), git2::Error> {
        let mut index = repo.index()?;
        index.read(true)?;
        for entry in &self.entries {
            index.add(entry)?;
        }
        for path in &self.removed {
            let rel = utf8_path(path)?;
            if index.get_path(rel, 0).is_some() {
                index.remove(rel, 0)?;
            }
        }
        index.write()
    }
}

fn backup_index(repo: &git2::Repository) -> Result<PathBuf, git2::Error> {
    let git_dir = repo.path();
    crate::worktree::clone_record::validate_private_dir(git_dir)
        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let parent = git_dir.join("git-manager");
    std::fs::create_dir_all(&parent).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    crate::worktree::clone_record::validate_private_dir(git_dir)
        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let index = std::fs::read(git_dir.join("index"))
        .map_err(|err| git2::Error::from_str(&format!("cannot read staged index: {err}")))?;
    let path = parent.join("pull-index-backup");
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&path).map_err(|err| {
        git2::Error::from_str(&format!(
            "cannot create staged index backup at {}: {err}",
            path.display()
        ))
    })?;
    if let Err(err) = file.write_all(&index).and_then(|()| file.sync_all()) {
        drop(file);
        if let Err(cleanup) = std::fs::remove_file(&path) {
            return Err(git2::Error::from_str(&format!(
                "cannot write staged index backup: {err}; cannot remove incomplete backup at {}: {cleanup}",
                path.display()
            )));
        }
        return Err(git2::Error::from_str(&format!(
            "cannot write staged index backup: {err}"
        )));
    }
    Ok(path)
}

fn head_tree(repo: &git2::Repository) -> Result<Option<git2::Tree<'_>>, git2::Error> {
    match repo.head() {
        Ok(head) => Ok(Some(head.peel_to_tree()?)),
        Err(err) if super::is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

fn utf8_path(bytes: &[u8]) -> Result<&Path, git2::Error> {
    std::str::from_utf8(bytes)
        .map(Path::new)
        .map_err(|_| git2::Error::from_str("non-UTF-8 path in index"))
}

fn head_entry(path: &[u8], item: &git2::TreeEntry<'_>) -> git2::IndexEntry {
    let zero = git2::IndexTime::new(0, 0);
    git2::IndexEntry {
        ctime: zero,
        mtime: zero,
        dev: 0,
        ino: 0,
        mode: item.filemode() as u32,
        uid: 0,
        gid: 0,
        file_size: 0,
        id: item.id(),
        flags: 0,
        flags_extended: 0,
        path: path.to_vec(),
    }
}
