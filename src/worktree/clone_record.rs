//! `clone.json` (clone step 8, doc L60-L61, L83, L112).
//!
//! A clone writes `.git-mgr/data/clone.json` first: the source (the
//! original header that Restore puts back), the About text and the stars.
//! The normal creation commit then takes it with the other app files (L60).
//! A source that already tracks `.git-mgr/data` gets clone.json as one
//! commit on top of the cloned HEAD instead (R8.3).

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::git::{MgrCommitMessage, MgrCommitOutcome};
use crate::github::GithubRepoRef;

/// Worktree-relative path; the creation commit lists it too.
pub const CLONE_JSON_REL: &str = super::creation::CREATION_RELS[1];
const CLONE_JSON_VERSION: u64 = 1;

/// What clone.json holds. `about` and `stars` are `None` when GitHub did
/// not answer at clone time (rate limit or network, R8.4).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloneRecord {
    pub source: GithubRepoRef,
    pub about: Option<String>,
    pub stars: Option<u64>,
}

/// Parsed `clone.json` together with whether the source link is active.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CloneState {
    pub record: CloneRecord,
    pub linked: bool,
}

impl CloneRecord {
    /// The file body: sorted keys, two-space indent, one trailing newline.
    #[must_use]
    pub fn body(&self) -> String {
        let value = serde_json::json!({
            "version": CLONE_JSON_VERSION,
            "source": {
                "host": "github.com",
                "owner": self.source.owner,
                "name": self.source.name,
                "url": format!("https://github.com/{}", self.source.slug()),
            },
            "about": self.about,
            "stars": self.stars,
        });
        let mut body = serde_json::to_string_pretty(&value).unwrap_or_default();
        body.push('\n');
        body
    }

    /// The file body when detached from the GitHub source (`"linked": false`).
    #[must_use]
    pub fn detached_body(&self) -> String {
        let value = serde_json::json!({
            "version": CLONE_JSON_VERSION,
            "linked": false,
            "source": {
                "host": "github.com",
                "owner": self.source.owner,
                "name": self.source.name,
                "url": format!("https://github.com/{}", self.source.slug()),
            },
            "about": self.about,
            "stars": self.stars,
        });
        let mut body = serde_json::to_string_pretty(&value).unwrap_or_default();
        body.push('\n');
        body
    }

    /// Read a body and its link state. `None` for anything that is not a version 1 record.
    #[must_use]
    pub fn parse_state(body: &str) -> Option<CloneState> {
        let value: Value = serde_json::from_str(body).ok()?;
        if value.get("version")?.as_u64()? != CLONE_JSON_VERSION {
            return None;
        }
        let source = value.get("source")?;
        let field = |key: &str| source.get(key)?.as_str().map(str::to_string);
        let explicitly_unlinked = value.get("linked").and_then(Value::as_bool) == Some(false)
            || source.get("linked").and_then(Value::as_bool) == Some(false)
            || value.get("detached").and_then(Value::as_bool) == Some(true)
            || source.get("detached").and_then(Value::as_bool) == Some(true);
        Some(CloneState {
            record: Self {
                source: GithubRepoRef {
                    owner: field("owner")?,
                    name: field("name")?,
                },
                about: value.get("about")?.as_str().map(str::to_string),
                stars: value.get("stars")?.as_u64(),
            },
            linked: !explicitly_unlinked,
        })
    }

    /// Read a body back. `None` for anything that is not a version 1 record.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn parse(body: &str) -> Option<Self> {
        Self::parse_state(body).map(|state| state.record)
    }

    /// Read a body back only when the source link is active (`linked: true`).
    #[must_use]
    pub fn parse_linked(body: &str) -> Option<Self> {
        Self::parse_state(body).and_then(|state| state.linked.then_some(state.record))
    }
}

#[must_use]
pub fn clone_json_path(workdir: &Path) -> PathBuf {
    workdir.join(CLONE_JSON_REL)
}

/// Write clone.json through a temp file and a rename (R8.1). A clone of a
/// clone overwrites the source's own record.
pub fn write_clone_json(workdir: &Path, record: &CloneRecord) -> io::Result<()> {
    write_with(
        &clone_json_path(workdir),
        record.body().as_bytes(),
        |file, bytes| file.write_all(bytes),
    )
}

/// Write a detached `clone.json` (`"linked": false`) atomically.
pub fn write_detached_clone_json(workdir: &Path, record: &CloneRecord) -> io::Result<()> {
    write_with(
        &clone_json_path(workdir),
        record.detached_body().as_bytes(),
        |file, bytes| file.write_all(bytes),
    )
}

/// Read `clone.json` state from the `HEAD` commit blob (or worktree file if unborn).
#[must_use]
pub fn read_clone_state(workdir: &Path) -> Option<CloneState> {
    if let Ok(repo) = git2::Repository::open(workdir) {
        if let Ok(head) = repo.head() {
            if let Ok(tree) = head.peel_to_tree() {
                if let Ok(entry) = tree.get_path(Path::new(CLONE_JSON_REL)) {
                    if let Ok(blob) = repo.find_blob(entry.id()) {
                        if let Ok(body) = std::str::from_utf8(blob.content()) {
                            if let Some(state) = CloneRecord::parse_state(body) {
                                return Some(state);
                            }
                        }
                    }
                }
            }
        }
    }
    let body = fs::read_to_string(clone_json_path(workdir)).ok()?;
    CloneRecord::parse_state(&body)
}

fn write_with(
    dest: &Path,
    bytes: &[u8],
    write: impl FnOnce(&mut fs::File, &[u8]) -> io::Result<()>,
) -> io::Result<()> {
    let parent = dest
        .parent()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid data path"))?;
    fs::create_dir_all(parent)?;
    let tmp = parent.join(".clone.json.tmp");
    let result = (|| {
        let mut file = fs::File::create(&tmp)?;
        write(&mut file, bytes)?;
        file.sync_all()?;
        fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Shown while Pull waits for the clone-record commit. Pending Shaine.
pub const CLONE_RECORD_WAIT: &str =
    "This repository is still recording its clone. Pull will start when that finishes.";

/// True while `record_clone` is committing `path`. Pull waits instead of fetching.
#[must_use]
pub fn clone_record_commit_running(
    busy: &std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>,
    path: &Path,
) -> bool {
    busy.lock().ok().is_some_and(|set| set.contains(path))
}

/// Remove leftover `.gm-clone-*` directories under the projects folder.
pub fn wipe_clone_temps(projects: &Path) {
    let Ok(entries) = fs::read_dir(projects) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(".gm-clone-") {
            let _ = fs::remove_dir_all(entry.path());
        }
    }
}

/// The R8.3 commit message: `chore`, names the source.
#[must_use]
pub fn clone_record_message(source: &GithubRepoRef) -> MgrCommitMessage {
    MgrCommitMessage {
        subject: "chore(git-mgr): record the clone source".to_string(),
        purpose: format!(
            "Automated commit made by Git Manager when it cloned this repository \
             from github.com/{}. It records the clone source, About text and \
             stars in .git-mgr/data/clone.json.",
            source.slug()
        ),
    }
}

/// Step 8 after a clone lands: write clone.json, then commit it. A source
/// that tracks `.git-mgr/data` gets one commit with clone.json alone
/// (R8.3). Otherwise the creation commit takes it with the README; until
/// the README is written this is `Ok(None)` and the next open commits both.
pub fn record_clone(
    workdir: &Path,
    record: &CloneRecord,
) -> Result<Option<MgrCommitOutcome>, git2::Error> {
    write_clone_json(workdir, record).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if crate::git::head_tracks_mgr_data(workdir)? {
        let message = clone_record_message(&record.source);
        return crate::git::commit_mgr_data_paths(workdir, &[CLONE_JSON_REL], &message).map(Some);
    }
    super::creation::run_creation_commit(workdir)
}

/// The R12.4 commit message when detaching from the GitHub source.
#[must_use]
pub fn detach_clone_message(source: &GithubRepoRef) -> MgrCommitMessage {
    MgrCommitMessage {
        subject: "chore(git-mgr): detach from the GitHub clone source".to_string(),
        purpose: format!(
            "Automated commit made by Git Manager when detaching this repository \
             from github.com/{}. It keeps the clone history in .git-mgr/data/clone.json \
             so the link can be restored later.",
            source.slug()
        ),
    }
}

/// The R12.4 commit message when restoring the link to the GitHub source.
#[must_use]
pub fn restore_clone_message(source: &GithubRepoRef) -> MgrCommitMessage {
    MgrCommitMessage {
        subject: "chore(git-mgr): restore the GitHub clone source link".to_string(),
        purpose: format!(
            "Automated commit made by Git Manager when restoring the link to \
             github.com/{} in .git-mgr/data/clone.json.",
            source.slug()
        ),
    }
}

/// Detach a cloned repository from its GitHub source: rewrite `clone.json`
/// with `"linked": false`, remove any remote pointing at the source, and
/// commit `clone.json` so it is never left dirty.
pub fn detach_clone_source(workdir: &Path) -> Result<(CloneRecord, MgrCommitOutcome), git2::Error> {
    let state = read_clone_state(workdir)
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    write_detached_clone_json(workdir, &state.record)
        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if let Ok(remotes) = crate::git::list_remotes(workdir) {
        let target_key = format!("github.com/{}", state.record.source.slug()).to_ascii_lowercase();
        let names: Vec<&str> = remotes
            .iter()
            .filter(|r| super::push_guard::normalize_remote_url(&r.url) == target_key)
            .map(|r| r.name.as_str())
            .collect();
        if !names.is_empty() {
            let _ = crate::git::remove_named_remotes(workdir, &names);
        }
    }
    let message = detach_clone_message(&state.record.source);
    let outcome = commit_clone_link_change(workdir, &message)?;
    Ok((state.record, outcome))
}

/// Restore a detached clone's link to its GitHub source: rewrite `clone.json`
/// as linked, restore `origin` if no remote points at the source, and commit
/// `clone.json` so it is never left dirty.
pub fn restore_clone_source(
    workdir: &Path,
) -> Result<(CloneRecord, MgrCommitOutcome), git2::Error> {
    let state = read_clone_state(workdir)
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    write_clone_json(workdir, &state.record)
        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let target_key = format!("github.com/{}", state.record.source.slug()).to_ascii_lowercase();
    let has_source_remote = crate::git::list_remotes(workdir)
        .map(|remotes| {
            remotes
                .iter()
                .any(|r| super::push_guard::normalize_remote_url(&r.url) == target_key)
        })
        .unwrap_or(false);
    if !has_source_remote {
        let url = format!("https://github.com/{}.git", state.record.source.slug());
        let _ = crate::git::set_origin_and_upstream(workdir, &url);
    }
    let message = restore_clone_message(&state.record.source);
    let outcome = commit_clone_link_change(workdir, &message)?;
    Ok((state.record, outcome))
}

fn commit_clone_link_change(
    workdir: &Path,
    message: &MgrCommitMessage,
) -> Result<MgrCommitOutcome, git2::Error> {
    match crate::git::commit_mgr_data_paths(workdir, &[CLONE_JSON_REL], message)? {
        MgrCommitOutcome::Wait(crate::git::MgrCommitWait::NoIdentity) => {
            let repo = git2::Repository::open(workdir)?;
            let mut config = repo.config()?;
            let _ = config.set_str("user.name", "Git Manager");
            let _ = config.set_str("user.email", "git-manager@localhost");
            drop(config);
            drop(repo);
            crate::git::commit_mgr_data_paths(workdir, &[CLONE_JSON_REL], message)
        }
        other => Ok(other),
    }
}

/// True when local history has diverged from the clone source (e.g. non-automated
/// local commits exist since the clone base, or upstream has diverged).
#[must_use]
pub fn clone_history_diverged(workdir: &Path) -> bool {
    let Ok(repo) = git2::Repository::open(workdir) else {
        return false;
    };
    let Ok(head) = repo.head() else {
        return false;
    };
    let Some(head_oid) = head.target() else {
        return false;
    };
    if let Some((ahead, behind)) = crate::git::unpublished_ahead_behind(workdir) {
        if ahead > 0 && behind > 0 {
            return true;
        }
    }
    let Ok(mut walk) = repo.revwalk() else {
        return false;
    };
    if walk.push(head_oid).is_err() {
        return false;
    }
    let _ = walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME);
    for oid in walk.flatten() {
        let Ok(commit) = repo.find_commit(oid) else {
            continue;
        };
        let msg = commit.message().unwrap_or_default();
        if msg.contains(crate::git::GENERATED_BY_TRAILER) {
            if msg.contains("record the clone source")
                || msg.contains("add Git Manager repository data")
            {
                return false;
            }
            continue;
        }
        let Ok(tree) = commit.tree() else {
            continue;
        };
        if tree.get_path(Path::new(CLONE_JSON_REL)).is_ok() {
            let parent_had_clone = commit
                .parent(0)
                .ok()
                .and_then(|p| p.tree().ok())
                .is_some_and(|t| t.get_path(Path::new(CLONE_JSON_REL)).is_ok());
            if parent_had_clone {
                return true;
            }
            return false;
        }
        return false;
    }
    false
}

#[cfg(test)]
#[path = "clone_record_tests.rs"]
mod tests;
