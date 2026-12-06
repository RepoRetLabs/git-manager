//! Plain-text log of a save that failed while closing.
//!
//! The file is `{workdir}/.git-mgr/<log>/git-mgr-<name>.log`, with `<log>` from
//! [`GIT_MGR_LOG`]. When that path cannot be written, the same name is created
//! under `$XDG_STATE_HOME/git-manager/log` or `~/.local/state/git-manager/log`.
//! Directories are created on first use. Symlinks are not followed.
//! File contents are never written.

use std::fs::{self, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};

use super::mgr::{self, GIT_MGR_LOG};

const CAP_BYTES: u64 = 256 * 1024;
const NAME_CAP: usize = 64;

/// One appended record. The caller supplies the timestamp.
#[derive(Clone, Debug)]
pub struct LogEntry<'a> {
    /// Local ISO-8601 time.
    pub at: &'a str,
    /// App version, not a git id.
    pub version: &'a str,
    /// Worktree-relative path, when there is one.
    pub file: Option<&'a str>,
    /// Short kind token (`write`, `not-found`, …).
    pub kind: &'a str,
    /// Error text. Not file bytes.
    pub error: &'a str,
    /// `pending`, `cancel`, `quit`, or `open-log`.
    pub outcome: &'a str,
}

/// Write `entry` to the repo log, or to the state-home fallback.
///
/// Returns the path that received the line.
pub fn write_save_failure(
    workdir: &Path,
    state_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    entry: &LogEntry<'_>,
) -> io::Result<PathBuf> {
    let name = sanitize_repo_name(&crate::recents::basename_label(workdir));
    let line = format_entry(entry);
    let primary = mgr::mgr_root(workdir).join(GIT_MGR_LOG);
    if let Ok(path) =
        crate::git::with_worktree_operation_io(workdir, "write save failure log", || {
            append_in_dir(&primary, &name, &line)
        })
    {
        return Ok(path);
    }
    let Some(fallback) = fallback_dir(state_home, home) else {
        return Err(io::Error::other("no state directory"));
    };
    append_in_dir(&fallback, &name, &line)
}

/// Append `outcome=<value>` to a log that was already written.
pub fn append_outcome(path: &Path, at: &str, outcome: &str) -> io::Result<()> {
    let line = format!("{at} outcome={outcome}\n");
    let manager = path.ancestors().find(|ancestor| {
        ancestor
            .file_name()
            .is_some_and(|name| name == mgr::GIT_MGR_DIR)
    });
    if let Some(manager) = manager {
        if let Some(workdir) = manager.parent() {
            return crate::git::with_worktree_operation_io(
                workdir,
                "append save failure outcome",
                || append_file(path, line.as_bytes()),
            );
        }
    }
    append_file(path, line.as_bytes())
}

/// Keep letters, digits, `.`, `_`, and `-`. Anything else becomes `-`.
#[must_use]
pub fn sanitize_repo_name(raw: &str) -> String {
    let mut out = String::new();
    let mut dash = false;
    for ch in raw.chars() {
        let keep = ch.is_ascii_alphanumeric() || matches!(ch, '.' | '_' | '-');
        if keep {
            out.push(ch);
            dash = false;
        } else if !dash {
            out.push('-');
            dash = true;
        }
        if out.len() >= NAME_CAP {
            break;
        }
    }
    let trimmed = out.trim_start_matches(['.', '-']).to_string();
    let trimmed = if trimmed.len() > NAME_CAP {
        // Trim may start mid-byte only if we sliced bytes. `chars` kept us on boundaries,
        // then trim_start stays on char boundaries. Cap again by bytes.
        trim_bytes(&trimmed, NAME_CAP)
    } else {
        trimmed
    };
    if trimmed.is_empty() {
        "repo".to_string()
    } else {
        trimmed
    }
}

fn trim_bytes(text: &str, cap: usize) -> String {
    if text.len() <= cap {
        return text.to_string();
    }
    let mut end = cap;
    while end > 0 && !text.is_char_boundary(end) {
        end -= 1;
    }
    text[..end].to_string()
}

fn format_entry(entry: &LogEntry<'_>) -> String {
    let file = entry.file.unwrap_or("-");
    format!(
        "{at} save-failed version={version} file={file} kind={kind} error=\"{error}\" outcome={outcome}\n",
        at = entry.at,
        version = entry.version,
        file = file,
        kind = entry.kind,
        error = escape_error(entry.error),
        outcome = entry.outcome,
    )
}

fn escape_error(error: &str) -> String {
    let mut out = String::new();
    for ch in error.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' | '\r' => out.push(' '),
            _ => out.push(ch),
        }
    }
    out
}

fn fallback_dir(
    state_home: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) -> Option<PathBuf> {
    if let Some(state) = state_home.filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(state).join("git-manager").join(GIT_MGR_LOG));
    }
    let home = home.filter(|value| !value.is_empty())?;
    Some(
        PathBuf::from(home)
            .join(".local")
            .join("state")
            .join("git-manager")
            .join(GIT_MGR_LOG),
    )
}

fn append_in_dir(dir: &Path, name: &str, line: &str) -> io::Result<PathBuf> {
    if !dir_is_usable(dir)? {
        return Err(io::Error::other("log directory is not a real directory"));
    }
    let path = dir.join(format!("git-mgr-{name}.log"));
    if let Ok(meta) = fs::symlink_metadata(&path) {
        if meta.file_type().is_symlink() {
            return Err(io::Error::other("log path is a symlink"));
        }
    }
    rotate_if_needed(&path)?;
    append_file(&path, line.as_bytes())?;
    Ok(path)
}

/// Create `dir` when it is missing. A symlink or a non-directory is refused.
fn dir_is_usable(dir: &Path) -> io::Result<bool> {
    match fs::symlink_metadata(dir) {
        Ok(meta) if meta.file_type().is_symlink() => Ok(false),
        Ok(meta) if !meta.is_dir() => Ok(false),
        Ok(_) => {
            if parent_is_symlink(dir) {
                return Ok(false);
            }
            Ok(true)
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            if parent_is_symlink(dir) {
                return Ok(false);
            }
            fs::create_dir_all(dir)?;
            Ok(true)
        }
        Err(err) => Err(err),
    }
}

fn parent_is_symlink(dir: &Path) -> bool {
    let Some(parent) = dir.parent() else {
        return false;
    };
    if parent.as_os_str().is_empty() {
        return false;
    }
    match fs::symlink_metadata(parent) {
        Ok(meta) => meta.file_type().is_symlink(),
        Err(_) => false,
    }
}

fn rotate_if_needed(path: &Path) -> io::Result<()> {
    let Ok(meta) = fs::symlink_metadata(path) else {
        return Ok(());
    };
    if meta.file_type().is_symlink() {
        return Err(io::Error::other("log path is a symlink"));
    }
    if meta.len() > CAP_BYTES {
        let mut rotated = path.as_os_str().to_os_string();
        rotated.push(".1");
        let rotated = PathBuf::from(rotated);
        let _ = fs::remove_file(&rotated);
        fs::rename(path, &rotated)?;
    }
    Ok(())
}

fn append_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)?;
    file.write_all(bytes)?;
    file.flush()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::io::Write;

    use super::*;

    fn entry<'a>(at: &'a str) -> LogEntry<'a> {
        LogEntry {
            at,
            version: "0.4.0",
            file: Some("src/notes.md"),
            kind: "write",
            error: "Permission denied (os error 13)",
            outcome: "pending",
        }
    }

    #[test]
    fn log_writer_sanitizes_and_caps() {
        let tmp = tempfile::tempdir().expect("temp");
        let home = tmp.path().join("home");
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&home).expect("home");
        let cases = [("my repo", "my-repo"), ("..x", "x"), ("héllo", "h-llo")];
        for (raw, expect) in cases {
            let work = tmp.path().join(raw);
            std::fs::create_dir_all(&work).expect("work");
            let path = write_save_failure(
                &work,
                Some(state.as_os_str()),
                Some(home.as_os_str()),
                &entry("2026-10-17T10:00:00-07:00"),
            )
            .expect("write");
            assert_eq!(
                path.file_name().and_then(|name| name.to_str()),
                Some(format!("git-mgr-{expect}.log").as_str())
            );
            let text = std::fs::read_to_string(&path).expect("read");
            assert!(text.contains("kind=write"));
            assert!(text.contains("src/notes.md"));
            assert!(!text.contains("file bytes"));
        }
        let empty = tmp.path().join("...");
        std::fs::create_dir_all(&empty).expect("empty name");
        let path = write_save_failure(
            &empty,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("2026-10-17T10:00:01-07:00"),
        )
        .expect("empty name");
        assert!(path.ends_with("git-mgr-repo.log"));

        let fat = tmp.path().join("fat");
        std::fs::create_dir_all(&fat).expect("fat");
        let first = write_save_failure(
            &fat,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("t0"),
        )
        .expect("first");
        {
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&first)
                .expect("open");
            file.write_all(&vec![b'x'; (256 * 1024) + 8]).expect("pad");
        }
        let second = write_save_failure(
            &fat,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("t1"),
        )
        .expect("second");
        let rotated = {
            let mut name = first.as_os_str().to_os_string();
            name.push(".1");
            std::path::PathBuf::from(name)
        };
        assert!(rotated.is_file(), "rotated log");
        assert!(std::fs::read_to_string(&second)
            .expect("new")
            .contains("outcome=pending"));

        let linked = tmp.path().join("linked");
        std::fs::create_dir_all(&linked).expect("linked");
        let mgr = mgr::mgr_root(&linked);
        std::fs::create_dir_all(&mgr).expect("mgr");
        let real_log = tmp.path().join("real-log");
        std::fs::create_dir_all(&real_log).expect("real");
        std::os::unix::fs::symlink(&real_log, mgr.join(GIT_MGR_LOG)).expect("symlink");
        let fallback = write_save_failure(
            &linked,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("t2"),
        )
        .expect("fallback");
        assert!(fallback.starts_with(&state), "{}", fallback.display());
        assert!(
            std::fs::read_dir(&real_log)
                .expect("real dir")
                .next()
                .is_none(),
            "symlink target stays empty"
        );
    }

    #[test]
    fn existing_log_dir_refuses_mgr_symlink() {
        let tmp = tempfile::tempdir().expect("temp");
        let home = tmp.path().join("home");
        let state = tmp.path().join("state");
        std::fs::create_dir_all(&home).expect("home");
        let work = tmp.path().join("repo");
        std::fs::create_dir_all(&work).expect("work");
        let real = tmp.path().join("real-mgr");
        let real_log = real.join(GIT_MGR_LOG);
        std::fs::create_dir_all(&real_log).expect("real log");
        let marker = real_log.join("git-mgr-repo.log");
        std::fs::write(&marker, b"before\n").expect("marker");
        let mgr = mgr::mgr_root(&work);
        std::os::unix::fs::symlink(&real, &mgr).expect("symlink");
        let path = write_save_failure(
            &work,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("t-link"),
        )
        .expect("fallback");
        assert!(path.starts_with(&state), "{}", path.display());
        assert_eq!(std::fs::read(&marker).expect("marker"), b"before\n");
    }

    #[test]
    fn repair_lock_routes_save_failure_log_to_state_home() {
        let tmp = tempfile::tempdir().expect("tmp");
        let home = tmp.path().join("home");
        let state = tmp.path().join("state");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo dir");
        git2::Repository::init(&work).expect("repo");
        let primary = mgr::mgr_root(&work).join(GIT_MGR_LOG);

        let path = crate::git::with_repair_lock_for_test(&work, || {
            write_save_failure(
                &work,
                Some(state.as_os_str()),
                Some(home.as_os_str()),
                &entry("locked"),
            )
        })
        .expect("fallback log");
        assert!(path.starts_with(&state), "log did not use state fallback");
        assert!(
            !primary.exists(),
            "repair lock allowed a repository log write"
        );
        assert!(std::fs::read_to_string(path)
            .expect("fallback contents")
            .contains("outcome=pending"));
    }

    #[test]
    fn repair_lock_blocks_append_save_outcome() {
        let tmp = tempfile::tempdir().expect("tmp");
        let home = tmp.path().join("home");
        let state = tmp.path().join("state");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo dir");
        git2::Repository::init(&work).expect("repo");
        let path = write_save_failure(
            &work,
            Some(state.as_os_str()),
            Some(home.as_os_str()),
            &entry("before"),
        )
        .expect("initial log");
        assert!(path.starts_with(mgr::mgr_root(&work)));
        let before = std::fs::read(&path).expect("before");

        let result = crate::git::with_repair_lock_for_test(&work, || {
            append_outcome(&path, "locked", "cancel")
        });
        assert!(result.is_err(), "log outcome changed under repair");
        assert_eq!(std::fs::read(path).expect("after"), before);
    }
}
