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

    /// Read a body back. `None` for anything that is not a version 1 record.
    #[must_use]
    pub fn parse(body: &str) -> Option<Self> {
        let value: Value = serde_json::from_str(body).ok()?;
        if value.get("version")?.as_u64()? != CLONE_JSON_VERSION {
            return None;
        }
        let source = value.get("source")?;
        let field = |key: &str| source.get(key)?.as_str().map(str::to_string);
        Some(Self {
            source: GithubRepoRef {
                owner: field("owner")?,
                name: field("name")?,
            },
            about: value.get("about")?.as_str().map(str::to_string),
            stars: value.get("stars")?.as_u64(),
        })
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

#[cfg(test)]
mod tests;
