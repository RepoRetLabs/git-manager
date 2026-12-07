//! Local clone identity and compatibility with legacy tracked records.

use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde_json::Value;

use crate::github::GithubRepoRef;

/// Legacy worktree-relative path.
pub const CLONE_JSON_REL: &str = ".git-mgr/data/clone.json";
pub const PRIVATE_CLONE_REL: &str = "git-manager/clone.json";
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
    pub base: Option<git2::Oid>,
}

impl CloneState {
    pub(crate) fn body(&self) -> String {
        let body = if self.linked {
            self.record.body()
        } else {
            self.record.detached_body()
        };
        let mut value: Value = serde_json::from_str(&body).expect("generated clone state");
        if let Some(base) = self.base {
            value["base"] = Value::String(base.to_string());
        }
        let mut result = serde_json::to_string_pretty(&value).expect("serialize clone state");
        result.push('\n');
        result
    }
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
        let owner = field("owner")?;
        let name = field("name")?;
        if !crate::github::github_path_segment(&owner) || !crate::github::github_path_segment(&name)
        {
            return None;
        }
        if let Some(host) = source.get("host") {
            if !host.as_str()?.eq_ignore_ascii_case("github.com") {
                return None;
            }
        }
        if let Some(url) = source.get("url") {
            let url = url.as_str()?;
            let canonical = format!("https://github.com/{owner}/{name}");
            if !url.eq_ignore_ascii_case(&canonical)
                && !url.eq_ignore_ascii_case(&format!("{canonical}.git"))
            {
                return None;
            }
        }
        let explicitly_unlinked = value.get("linked").and_then(Value::as_bool) == Some(false)
            || source.get("linked").and_then(Value::as_bool) == Some(false)
            || value.get("detached").and_then(Value::as_bool) == Some(true)
            || source.get("detached").and_then(Value::as_bool) == Some(true);
        let base = match value.get("base") {
            None | Some(Value::Null) => None,
            Some(Value::String(value)) => Some(git2::Oid::from_str(value).ok()?),
            Some(_) => return None,
        };
        Some(CloneState {
            record: Self {
                source: GithubRepoRef { owner, name },
                about: value.get("about")?.as_str().map(str::to_string),
                stars: value.get("stars")?.as_u64(),
            },
            linked: !explicitly_unlinked,
            base,
        })
    }

    /// Read a body back. `None` for anything that is not a version 1 record.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn parse(body: &str) -> Option<Self> {
        Self::parse_state(body).map(|state| state.record)
    }
}

#[must_use]
pub fn clone_json_path(workdir: &Path) -> PathBuf {
    workdir.join(CLONE_JSON_REL)
}

/// Write a legacy record for compatibility fixtures.
#[cfg(test)]
pub fn write_clone_json(workdir: &Path, record: &CloneRecord) -> io::Result<()> {
    write_with(
        &clone_json_path(workdir),
        record.body().as_bytes(),
        |file, bytes| file.write_all(bytes),
    )
}

/// Write private state atomically without changing the worktree or index.
pub(crate) fn write_private_state(workdir: &Path, state: &CloneState) -> io::Result<()> {
    use std::os::unix::fs::DirBuilderExt;

    let repo = git2::Repository::open(workdir).map_err(io::Error::other)?;
    let dest = repo.path().join(PRIVATE_CLONE_REL);
    let mut builder = fs::DirBuilder::new();
    builder.mode(0o700);
    match builder.create(repo.path().join("git-manager")) {
        Ok(()) => {}
        Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err),
    }
    let body = state.body();
    write_with(&dest, body.as_bytes(), |file, bytes| file.write_all(bytes))
}

pub(crate) fn ensure_local_clone_state(workdir: &Path) -> Result<Option<CloneState>, git2::Error> {
    let repo = git2::Repository::open(workdir)?;
    let path = repo.path().join(PRIVATE_CLONE_REL);
    let state = read_clone_state_checked(workdir)?;
    if let Some(state) = &state {
        match fs::symlink_metadata(path) {
            Ok(_) => {}
            Err(err) if err.kind() == io::ErrorKind::NotFound => {
                write_private_state(workdir, state)
                    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
            }
            Err(err) => return Err(git2::Error::from_str(&err.to_string())),
        }
    }
    Ok(state)
}

pub(crate) fn validate_private_dir(git_dir: &Path) -> io::Result<()> {
    let path = git_dir.join("git-manager");
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_dir() => Ok(()),
        Ok(_) => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid private clone state directory",
        )),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err),
    }
}

/// Read private clone state first, then a legacy record without modifying it.
pub fn read_clone_state_checked(workdir: &Path) -> Result<Option<CloneState>, git2::Error> {
    let repo = git2::Repository::open(workdir)?;
    validate_private_dir(repo.path()).map_err(|err| {
        git2::Error::from_str(&format!("cannot inspect private clone state: {err}"))
    })?;
    let private = repo.path().join(PRIVATE_CLONE_REL);
    match fs::symlink_metadata(&private) {
        Ok(meta) => {
            if !meta.file_type().is_file() || meta.len() > 1024 * 1024 {
                return Err(git2::Error::from_str("invalid private clone state"));
            }
            let body = fs::read_to_string(&private).map_err(|err| {
                git2::Error::from_str(&format!("cannot read private clone state: {err}"))
            })?;
            return CloneRecord::parse_state(&body)
                .map(Some)
                .ok_or_else(|| git2::Error::from_str("invalid private clone state"));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(git2::Error::from_str(&format!(
                "cannot inspect private clone state: {err}"
            )))
        }
    }
    if let Ok(head) = repo.head() {
        if let Ok(tree) = head.peel_to_tree() {
            if let Ok(entry) = tree.get_path(Path::new(CLONE_JSON_REL)) {
                if let Ok(blob) = repo.find_blob(entry.id()) {
                    if let Ok(body) = std::str::from_utf8(blob.content()) {
                        if let Some(state) = CloneRecord::parse_state(body) {
                            return Ok(Some(state));
                        }
                    }
                }
            }
        }
    }
    let body = match fs::read_to_string(clone_json_path(workdir)) {
        Ok(body) => body,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => {
            return Err(git2::Error::from_str(&format!(
                "cannot read legacy clone state: {err}"
            )))
        }
    };
    Ok(CloneRecord::parse_state(&body))
}

pub(crate) fn require_independent_commits(workdir: &Path) -> Result<(), git2::Error> {
    if read_clone_state_checked(workdir)?.is_some_and(|state| state.linked) {
        return Err(git2::Error::from_str(
            "Linked clones cannot commit. Detach from the source to develop independently.",
        ));
    }
    Ok(())
}

pub(crate) fn require_source_updates_allowed(workdir: &Path) -> Result<(), git2::Error> {
    if read_clone_state_checked(workdir)?.is_some_and(|state| !state.linked) {
        return Err(git2::Error::from_str(
            "This clone is detached. Source updates are disabled.",
        ));
    }
    Ok(())
}

#[must_use]
pub fn read_clone_state(workdir: &Path) -> Option<CloneState> {
    match read_clone_state_checked(workdir) {
        Ok(state) => state,
        Err(err) => {
            eprintln!("git-mgr clone state: {err}");
            None
        }
    }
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
    if !fs::symlink_metadata(parent)?.file_type().is_dir() {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid clone state directory",
        ));
    }
    let tmp = parent.join(".clone.json.tmp");
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(&tmp)?;
    let result = (|| {
        write(&mut file, bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&tmp, dest)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    result
}

/// Shown while Pull waits for clone state to be recorded.
pub const CLONE_RECORD_WAIT: &str =
    "This repository is still recording its clone. Pull will start when that finishes.";

/// True while clone state is being recorded. Pull waits instead of fetching.
#[must_use]
pub fn clone_record_commit_running(
    busy: &std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>,
    path: &Path,
) -> bool {
    busy.lock().ok().is_some_and(|set| set.contains(path))
}

/// Drop the private clone record when `repos` says the signed-in account can
/// push to the saved source. Remotes stay. A row without push permission
/// leaves the link in place. Returns whether the record was removed.
pub fn adopt_pushable_clone(
    workdir: &Path,
    repos: &[crate::github::GithubRemoteRepo],
) -> Result<bool, git2::Error> {
    crate::git::with_worktree_operation(workdir, "adopt pushable clone", || {
        adopt_pushable_clone_locked(workdir, repos)
    })
}

fn adopt_pushable_clone_locked(
    workdir: &Path,
    repos: &[crate::github::GithubRemoteRepo],
) -> Result<bool, git2::Error> {
    let Some(state) = read_clone_state_checked(workdir)? else {
        return Ok(false);
    };
    let pushable = repos.iter().any(|repo| {
        repo.can_push
            && repo.owner.eq_ignore_ascii_case(&state.record.source.owner)
            && repo.name.eq_ignore_ascii_case(&state.record.source.name)
    });
    if !pushable {
        return Ok(false);
    }
    let repo = git2::Repository::open(workdir)?;
    let private = repo.path().join(PRIVATE_CLONE_REL);
    match fs::symlink_metadata(&private) {
        Ok(meta) if meta.file_type().is_file() => {
            fs::remove_file(&private).map_err(|err| {
                git2::Error::from_str(&format!("cannot remove private clone state: {err}"))
            })?;
        }
        Ok(_) => {
            return Err(git2::Error::from_str("private clone state is not a file"));
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(git2::Error::from_str(&format!(
                "cannot inspect private clone state: {err}"
            )));
        }
    }
    if read_clone_state_checked(workdir)?.is_some() {
        return Err(git2::Error::from_str(
            "A committed clone record still treats this folder as a source mirror.",
        ));
    }
    Ok(true)
}

/// Record a newly cloned source without changing HEAD or the index.
pub fn record_clone(workdir: &Path, record: &CloneRecord) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        record_clone_locked(workdir, record)
    })
}

fn record_clone_locked(workdir: &Path, record: &CloneRecord) -> Result<(), git2::Error> {
    let repo = git2::Repository::open(workdir)?;
    let base = repo.head().ok().and_then(|head| head.target());
    write_private_state(
        workdir,
        &CloneState {
            record: record.clone(),
            linked: true,
            base,
        },
    )
    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Detach the source link and remove remotes pointing at the source.
pub fn detach_clone_source(workdir: &Path) -> Result<CloneRecord, git2::Error> {
    crate::git::with_worktree_operation(workdir, "detach clone source", || {
        detach_clone_source_locked(workdir)
    })
}

fn detach_clone_source_locked(workdir: &Path) -> Result<CloneRecord, git2::Error> {
    let mut state = read_clone_state_checked(workdir)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    let remotes = crate::git::list_remotes(workdir)?;
    let target_key = format!("github.com/{}", state.record.source.slug()).to_ascii_lowercase();
    let names: Vec<&str> = remotes
        .iter()
        .filter(|r| super::push_guard::normalize_remote_url(&r.url) == target_key)
        .map(|r| r.name.as_str())
        .collect();
    state.linked = false;
    write_private_state(workdir, &state).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if !names.is_empty() {
        crate::git::remove_named_remotes(workdir, &names).map_err(|err| {
            git2::Error::from_str(&format!(
                "clone was detached but source remote removal did not finish: {err}"
            ))
        })?;
    }
    Ok(state.record)
}

/// Restore the source link and its origin if no remote points at the source.
pub fn restore_clone_source(workdir: &Path) -> Result<CloneRecord, git2::Error> {
    crate::git::with_worktree_operation(workdir, "restore clone source", || {
        restore_clone_source_locked(workdir)
    })
}

fn restore_clone_source_locked(workdir: &Path) -> Result<CloneRecord, git2::Error> {
    let mut state = read_clone_state_checked(workdir)?
        .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
    if !state.linked {
        let base = state.base.ok_or_else(|| git2::Error::from_str(
            "Restore Link refused: this legacy clone has no checked source baseline. Keep it detached and clone the source separately."
        ))?;
        let repo = git2::Repository::open(workdir)?;
        crate::git::require_unchanged_clone_baseline(&repo, base)?;
    }
    state.linked = true;
    write_private_state(workdir, &state).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let target_key = format!("github.com/{}", state.record.source.slug()).to_ascii_lowercase();
    let remote_error = |err: git2::Error| {
        git2::Error::from_str(&format!(
            "link was restored but source remote setup did not finish: {err}"
        ))
    };
    let has_source_remote = crate::git::list_remotes(workdir)
        .map_err(remote_error)?
        .iter()
        .any(|r| super::push_guard::normalize_remote_url(&r.url) == target_key);
    if !has_source_remote {
        let url = format!("https://github.com/{}.git", state.record.source.slug());
        crate::git::set_origin_and_upstream(workdir, &url).map_err(remote_error)?;
    }
    Ok(state.record)
}

#[cfg(test)]
#[path = "clone_record_tests.rs"]
mod tests;
