//! Automatic `.git-mgr/data` commits (clone doc L50-L54).
//!
//! [`commit_mgr_data_paths`] is the one entry for "commit these
//! `.git-mgr/data` paths now". The step 4 creation commit uses it, and steps
//! 8 (clone.json, R8.3) and 12 (Detach/Restore, R12.4) call it with their own
//! [`MgrCommitMessage`]. The user's staged set is set aside and put back byte
//! for byte with [`super::StagedSet`] (L54, R4.1). libgit2 runs no hooks.

use std::path::Path;

use super::{is_unborn_or_missing_head, open_repository, StagedSet};

/// Trailer on every automatic commit (L53).
pub const GENERATED_BY_TRAILER: &str = "Generated-by: Git Manager";

const MGR_DATA_PREFIX: &str = ".git-mgr/data/";

/// Why an automatic commit waits (L54). Nothing was written. Retry on the
/// next touch of the repository.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MgrCommitWait {
    /// `user.name` or `user.email` is unset. Prompt; no fallback (L53).
    NoIdentity,
    /// HEAD is detached.
    DetachedHead,
    /// A merge, rebase, cherry-pick, revert or bisect is in progress.
    Busy,
    /// The index has conflicts.
    Conflicts,
    /// `index.lock` is held, for example by the status watcher.
    IndexLocked,
}

impl MgrCommitWait {
    /// Short reason for the wait log.
    #[must_use]
    pub fn reason(self) -> &'static str {
        match self {
            Self::NoIdentity => "no Git name and email",
            Self::DetachedHead => "detached HEAD",
            Self::Busy => "merge or rebase in progress",
            Self::Conflicts => "unresolved conflicts",
            Self::IndexLocked => "index is locked",
        }
    }
}

/// Result of [`commit_mgr_data_paths`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum MgrCommitOutcome {
    /// One new commit on HEAD (or the inaugural commit of an empty repo).
    Committed(git2::Oid),
    /// Every path already matches HEAD, or none exists on disk.
    Nothing,
    /// Blocked; see [`MgrCommitWait`].
    Wait(MgrCommitWait),
}

/// Subject and body of an automatic commit. The file list, the Git Manager
/// version and the trailer are added by [`commit_mgr_data_paths`].
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MgrCommitMessage {
    /// First line. A `chore` subject for the creation commit.
    pub subject: String,
    /// Why this commit exists. Wrapped at 72 columns when rendered.
    pub purpose: String,
}

impl MgrCommitMessage {
    /// L53 creation commit: `chore`, initial-setup purpose.
    #[must_use]
    pub fn creation() -> Self {
        Self {
            subject: "chore(git-mgr): add Git Manager repository data".to_string(),
            purpose: "Automated commit made by Git Manager when it created .git-mgr/data \
                      for this repository. It records the initial setup files. Later \
                      changes to these files are committed by hand."
                .to_string(),
        }
    }

    fn render(&self, files: &[String]) -> String {
        let mut out = format!("{}\n\n", self.subject.trim());
        out.push_str(&wrap_72(self.purpose.trim()));
        out.push_str("\n\nFiles:\n");
        for file in files {
            out.push_str("- ");
            out.push_str(file);
            out.push('\n');
        }
        out.push_str("\nGit Manager ");
        out.push_str(env!("CARGO_PKG_VERSION"));
        out.push_str("\n\n");
        out.push_str(GENERATED_BY_TRAILER);
        out.push('\n');
        out
    }
}

fn wrap_72(text: &str) -> String {
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.len() + 1 + word.len() > 72 {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push_str(word);
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines.join("\n")
}

/// Commit exactly `paths` (worktree-relative, each under `.git-mgr/data/`)
/// from the worktree, on top of HEAD, as one automatic commit.
///
/// Contract:
/// - A path outside `.git-mgr/data/` is an error; nothing is written.
/// - Waits ([`MgrCommitOutcome::Wait`]) without writing on unset identity,
///   detached HEAD, a non-clean repository state, index conflicts, or a
///   held `index.lock`.
/// - Paths missing on disk are skipped. If nothing differs from HEAD, the
///   result is [`MgrCommitOutcome::Nothing`].
/// - An unborn branch gets the inaugural commit (no parent).
/// - The commit tree is HEAD plus those paths only. The user's staged set
///   is set aside and restored byte for byte; the worktree is not touched.
/// - Author and committer are the repository's Git identity. No hooks run.
pub fn commit_mgr_data_paths(
    workdir: &Path,
    paths: &[&str],
    message: &MgrCommitMessage,
) -> Result<MgrCommitOutcome, git2::Error> {
    if let Some(bad) = paths
        .iter()
        .find(|rel| !rel.starts_with(MGR_DATA_PREFIX) || rel.split('/').any(|p| p == ".."))
    {
        return Err(git2::Error::from_str(&format!(
            "not a .git-mgr/data path: {bad}"
        )));
    }
    let repo = open_repository(workdir)?;
    let Ok(sig) = repo.signature() else {
        return Ok(MgrCommitOutcome::Wait(MgrCommitWait::NoIdentity));
    };
    let head = match repo.head() {
        Ok(head) => Some(head),
        Err(err) if is_unborn_or_missing_head(&err) => None,
        Err(err) => return Err(err),
    };
    if head.is_some() && repo.head_detached()? {
        return Ok(MgrCommitOutcome::Wait(MgrCommitWait::DetachedHead));
    }
    if repo.state() != git2::RepositoryState::Clean {
        return Ok(MgrCommitOutcome::Wait(MgrCommitWait::Busy));
    }
    if workdir.join(".git").join("index.lock").exists() {
        return Ok(MgrCommitOutcome::Wait(MgrCommitWait::IndexLocked));
    }
    if repo.index()?.has_conflicts() {
        return Ok(MgrCommitOutcome::Wait(MgrCommitWait::Conflicts));
    }
    let parent = head.map(|head| head.peel_to_commit()).transpose()?;
    let base = parent.as_ref().map(git2::Commit::tree).transpose()?;
    let mut files = Vec::new();
    for rel in paths {
        let Ok(bytes) = std::fs::read(workdir.join(rel)) else {
            continue;
        };
        let blob = repo.blob(&bytes)?;
        let same = base
            .as_ref()
            .and_then(|tree| tree.get_path(Path::new(rel)).ok())
            .is_some_and(|item| item.id() == blob);
        if !same {
            files.push((*rel).to_string());
        }
    }
    if files.is_empty() {
        return Ok(MgrCommitOutcome::Nothing);
    }
    files.sort();
    files.dedup();
    let text = message.render(&files);
    let staged = StagedSet::read(&repo)?;
    let oid = staged.with_set_aside(&repo, || {
        let mut index = repo.index()?;
        index.read(true)?;
        for rel in &files {
            let bytes = std::fs::read(workdir.join(rel))
                .map_err(|err| git2::Error::from_str(&err.to_string()))?;
            let entry = super::buffer_index_entry(Path::new(rel), 0o100644)?;
            index.add_frombuffer(&entry, &bytes)?;
        }
        index.write()?;
        let tree = repo.find_tree(index.write_tree()?)?;
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, &text, &tree, &parents)
    });
    match oid {
        Ok(oid) => Ok(MgrCommitOutcome::Committed(oid)),
        Err(err) if err.code() == git2::ErrorCode::Locked => {
            Ok(MgrCommitOutcome::Wait(MgrCommitWait::IndexLocked))
        }
        Err(err) => Err(err),
    }
}

/// True when HEAD tracks anything under `.git-mgr/data/`. An unborn
/// branch tracks nothing.
pub fn head_tracks_mgr_data(workdir: &Path) -> Result<bool, git2::Error> {
    let repo = open_repository(workdir)?;
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => return Ok(false),
        Err(err) => return Err(err),
    };
    let tree = head.peel_to_tree()?;
    Ok(tree.get_path(Path::new(".git-mgr/data")).is_ok())
}
