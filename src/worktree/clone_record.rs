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
    /// `None` is a full history. `Some(0)` is the snapshot commit and no parents.
    /// `Some(n)` is that commit plus `n` parents.
    pub depth: Option<u64>,
    /// True when the user chose a snapshot that was not the tip.
    pub pinned: bool,
    /// One-line subject of the snapshot commit.
    pub snapshot_subject: Option<String>,
    /// Committer time of the snapshot, RFC3339.
    pub snapshot_at: Option<String>,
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
        if let Some(depth) = self.depth {
            value["depth"] = Value::from(depth);
        }
        if self.pinned {
            value["pinned"] = Value::Bool(true);
        }
        if let Some(subject) = &self.snapshot_subject {
            value["snapshot_subject"] = Value::String(subject.clone());
        }
        if let Some(at) = &self.snapshot_at {
            value["snapshot_at"] = Value::String(at.clone());
        }
        let mut result = serde_json::to_string_pretty(&value).expect("serialize clone state");
        result.push('\n');
        result
    }
}

/// One line. An empty subject or a line break is not a snapshot title.
fn snapshot_subject_ok(text: &str) -> bool {
    !text.is_empty() && !text.contains(['\n', '\r'])
}

/// `YYYY-MM-DDTHH:MM:SS` with an optional fraction and a `Z` or `±HH:MM` offset.
fn snapshot_at_ok(text: &str) -> bool {
    let bytes = text.as_bytes();
    if bytes.len() < 20 || !date_time_prefix(bytes) {
        return false;
    }
    let mut rest = &bytes[19..];
    if rest.first() == Some(&b'.') {
        let digits = rest[1..].iter().take_while(|b| b.is_ascii_digit()).count();
        if digits == 0 {
            return false;
        }
        rest = &rest[1 + digits..];
    }
    match rest {
        [b'Z'] => true,
        [sign, hour_hi, hour_lo, b':', minute_hi, minute_lo]
            if (*sign == b'+' || *sign == b'-')
                && hour_hi.is_ascii_digit()
                && hour_lo.is_ascii_digit()
                && minute_hi.is_ascii_digit()
                && minute_lo.is_ascii_digit() =>
        {
            let hour = (*hour_hi - b'0') * 10 + (*hour_lo - b'0');
            let minute = (*minute_hi - b'0') * 10 + (*minute_lo - b'0');
            hour <= 23 && minute <= 59
        }
        _ => false,
    }
}

fn date_time_prefix(bytes: &[u8]) -> bool {
    let digits = |range: std::ops::Range<usize>| bytes[range].iter().all(u8::is_ascii_digit);
    bytes[4] == b'-'
        && bytes[7] == b'-'
        && bytes[10] == b'T'
        && bytes[13] == b':'
        && bytes[16] == b':'
        && digits(0..4)
        && digits(5..7)
        && digits(8..10)
        && digits(11..13)
        && digits(14..16)
        && digits(17..19)
        && (1..=12).contains(&pair(bytes, 5))
        && (1..=31).contains(&pair(bytes, 8))
        && pair(bytes, 11) <= 23
        && pair(bytes, 14) <= 59
        && pair(bytes, 17) <= 60
}

fn pair(bytes: &[u8], at: usize) -> u8 {
    (bytes[at] - b'0') * 10 + (bytes[at + 1] - b'0')
}

fn snapshot_fields(commit: &git2::Commit<'_>) -> (Option<String>, Option<String>) {
    let subject = commit
        .summary()
        .filter(|text| snapshot_subject_ok(text))
        .map(str::to_string);
    (subject, snapshot_stamp(commit.time()))
}

/// Committer time as RFC3339. `None` when the stamp would not parse back.
fn snapshot_stamp(time: git2::Time) -> Option<String> {
    let offset = time.offset_minutes();
    let local = time
        .seconds()
        .checked_add(i64::from(offset).checked_mul(60)?)?;
    let (year, month, day, hour, minute, second) = civil_from_unix(local)?;
    let sign = if offset >= 0 { '+' } else { '-' };
    let abs = offset.unsigned_abs();
    let zone_hour = abs / 60;
    let zone_minute = abs % 60;
    if zone_hour > 23 {
        return None;
    }
    let text = format!(
        "{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}{sign}{zone_hour:02}:{zone_minute:02}"
    );
    snapshot_at_ok(&text).then_some(text)
}

/// `seconds` is a Unix time already shifted by the committer offset.
fn civil_from_unix(seconds: i64) -> Option<(i32, u32, u32, u32, u32, u32)> {
    if seconds < 0 {
        return None;
    }
    let days = seconds.div_euclid(86_400);
    let tod = seconds.rem_euclid(86_400) as u32;
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    let (year, month, day) = civil_from_days(days)?;
    Some((year, month, day, hour, minute, second))
}

/// Days since 1970-01-01 to a civil date. Algorithm of Howard Hinnant.
fn civil_from_days(days: i64) -> Option<(i32, u32, u32)> {
    let z = days + 719_468;
    if z < 0 {
        return None;
    }
    let era = z / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    if !(0..=9999).contains(&year) || !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year as i32, month as u32, day as u32))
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
        let depth = match value.get("depth") {
            None | Some(Value::Null) => None,
            Some(Value::Number(number)) => Some(number.as_u64()?),
            Some(_) => return None,
        };
        let pinned = match value.get("pinned") {
            None | Some(Value::Null) => false,
            Some(Value::Bool(flag)) => *flag,
            Some(_) => return None,
        };
        let snapshot_subject = match value.get("snapshot_subject") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) if snapshot_subject_ok(text) => Some(text.clone()),
            Some(_) => return None,
        };
        let snapshot_at = match value.get("snapshot_at") {
            None | Some(Value::Null) => None,
            Some(Value::String(text)) if snapshot_at_ok(text) => Some(text.clone()),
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
            depth,
            pinned,
            snapshot_subject,
            snapshot_at,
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
            depth: None,
            pinned: false,
            snapshot_subject: None,
            snapshot_at: None,
        },
    )
    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Record a clone checked out at one commit that is not the tip.
///
/// `depth` `None` is a full history. The subject and time come from that commit.
pub(crate) fn record_pinned_clone(
    workdir: &Path,
    record: &CloneRecord,
    depth: Option<u64>,
) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        record_pinned_clone_locked(workdir, record, depth)
    })
}

fn record_pinned_clone_locked(
    workdir: &Path,
    record: &CloneRecord,
    depth: Option<u64>,
) -> Result<(), git2::Error> {
    let repo = git2::Repository::open(workdir)?;
    let head = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let Some(commit) = head else {
        return Err(git2::Error::from_str("clone has no snapshot commit"));
    };
    let (subject, at) = snapshot_fields(&commit);
    write_private_state(
        workdir,
        &CloneState {
            record: record.clone(),
            linked: true,
            base: Some(commit.id()),
            depth,
            pinned: true,
            snapshot_subject: subject,
            snapshot_at: at,
        },
    )
    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Record a depth-limited clone. The tip is not pinned.
pub(crate) fn record_limited_clone(
    workdir: &Path,
    record: &CloneRecord,
    depth: u64,
) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        record_limited_clone_locked(workdir, record, depth)
    })
}

fn record_limited_clone_locked(
    workdir: &Path,
    record: &CloneRecord,
    depth: u64,
) -> Result<(), git2::Error> {
    let repo = git2::Repository::open(workdir)?;
    let head = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let Some(commit) = head else {
        return Err(git2::Error::from_str("clone has no snapshot commit"));
    };
    let (subject, at) = snapshot_fields(&commit);
    write_private_state(
        workdir,
        &CloneState {
            record: record.clone(),
            linked: true,
            base: Some(commit.id()),
            depth: Some(depth),
            pinned: false,
            snapshot_subject: subject,
            snapshot_at: at,
        },
    )
    .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(())
}

/// Store a history depth on a linked clone.
///
/// This function does not fetch and does not rewrite commits. The History tab
/// writes `.git/shallow` before it records a lower limit. The pin, the
/// snapshot, and the files stay. `depth` `None` drops the key. A full history
/// may become a limit. A linked clone is required.
pub(crate) fn record_history_depth(workdir: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        let mut state = read_clone_state_checked(workdir)?
            .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
        if !state.linked {
            return Err(git2::Error::from_str("not a linked clone"));
        }
        state.depth = depth;
        write_private_state(workdir, &state)
            .map_err(|err| git2::Error::from_str(&err.to_string()))?;
        Ok(())
    })
}

/// Store a raised history depth. The pin, the snapshot, and the files stay.
///
/// `depth` `None` drops the key. A full history, and a depth that would
/// shrink, are refused.
pub(crate) fn store_history_depth(workdir: &Path, depth: Option<u64>) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        let mut state = read_clone_state_checked(workdir)?
            .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
        if !state.linked {
            return Err(git2::Error::from_str("not a linked clone"));
        }
        match (state.depth, depth) {
            (None, _) => {
                return Err(git2::Error::from_str(
                    "this clone already has its full history",
                ));
            }
            (Some(have), Some(want)) if want < have => {
                return Err(git2::Error::from_str("history depth cannot shrink"));
            }
            _ => {}
        }
        state.depth = depth;
        write_private_state(workdir, &state)
            .map_err(|err| git2::Error::from_str(&err.to_string()))?;
        Ok(())
    })
}

/// Record the commit a confirmed snapshot date just checked out.
///
/// `pinned` is true when that commit is not the advertised tip. A stored
/// `depth` stays the same number. The subject and time follow the commit
/// when a depth is stored or the commit is pinned.
pub(crate) fn record_chosen_snapshot(workdir: &Path, pinned: bool) -> Result<(), git2::Error> {
    crate::git::with_worktree_operation(workdir, "record clone state", || {
        let mut state = read_clone_state_checked(workdir)?
            .ok_or_else(|| git2::Error::from_str("not a cloned repository"))?;
        if !state.linked {
            return Err(git2::Error::from_str("not a linked clone"));
        }
        let repo = git2::Repository::open(workdir)?;
        let commit = repo
            .head()
            .and_then(|head| head.peel_to_commit())
            .map_err(|_| git2::Error::from_str("clone has no snapshot commit"))?;
        let (subject, at) = snapshot_fields(&commit);
        state.base = Some(commit.id());
        state.pinned = pinned;
        if state.depth.is_some() || pinned {
            state.snapshot_subject = subject;
            state.snapshot_at = at;
        } else {
            state.snapshot_subject = None;
            state.snapshot_at = None;
        }
        write_private_state(workdir, &state)
            .map_err(|err| git2::Error::from_str(&err.to_string()))?;
        Ok(())
    })
}

/// Record the tip a confirmed source update just stored.
///
/// `pinned` clears. A stored `depth` stays the same number. The snapshot
/// subject and time follow that tip only when a depth is stored.
pub(crate) fn note_fetched_tip(state: &mut CloneState, commit: &git2::Commit<'_>) {
    state.base = Some(commit.id());
    state.pinned = false;
    if state.depth.is_some() {
        state.snapshot_subject = commit
            .summary()
            .filter(|text| snapshot_subject_ok(text))
            .map(str::to_string);
        state.snapshot_at = snapshot_stamp(commit.time());
    }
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
