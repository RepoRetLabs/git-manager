//! The creation commit (clone doc L50-L52, L54).
//!
//! When HEAD tracks nothing under `.git-mgr/data/` and the README there is
//! the app's own, Git Manager commits its app-written files once through
//! [`crate::git::commit_mgr_data_paths`]. A blocked try waits and retries
//! on the next touch of the repository; the third blocked try is logged.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::git::{MgrCommitMessage, MgrCommitOutcome, MgrCommitWait};

/// App-written files the creation commit takes. Clone step 8 writes
/// `clone.json` before the creation commit runs (L60); until then it is
/// simply absent and skipped.
pub const CREATION_RELS: [&str; 2] = [".git-mgr/data/README.md", ".git-mgr/data/clone.json"];

/// Blocked tries before the wait is logged (L54 "log after a few").
pub const WAIT_LOG_AFTER: u32 = 3;

static WAITS: Mutex<Option<HashMap<PathBuf, u32>>> = Mutex::new(None);

/// HEAD tracks nothing under `.git-mgr/data/` and the README there carries
/// the app banner. User-made data files are never part of this commit.
#[must_use]
pub fn creation_due(workdir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(super::data::repo_icon_readme_path(workdir)) else {
        return false;
    };
    super::data::repo_icon_readme_app_managed(&text)
        && matches!(crate::git::head_tracks_mgr_data(workdir), Ok(false))
}

/// Make the creation commit when it is due. `Ok(None)` when it is not.
pub fn run_creation_commit(workdir: &Path) -> Result<Option<MgrCommitOutcome>, git2::Error> {
    if !creation_due(workdir) {
        return Ok(None);
    }
    crate::git::commit_mgr_data_paths(workdir, &CREATION_RELS, &MgrCommitMessage::creation())
        .map(Some)
}

/// Count a blocked try. Returns the log line on the [`WAIT_LOG_AFTER`]th.
pub fn note_wait(workdir: &Path, wait: MgrCommitWait) -> Option<String> {
    let mut guard = WAITS.lock().ok()?;
    let count = guard
        .get_or_insert_with(HashMap::new)
        .entry(workdir.to_path_buf())
        .or_insert(0);
    *count = count.saturating_add(1);
    (*count == WAIT_LOG_AFTER).then(|| {
        format!(
            "git-mgr creation commit: still waiting after {WAIT_LOG_AFTER} tries ({})",
            wait.reason()
        )
    })
}

/// Forget blocked tries after the commit lands.
pub fn clear_waits(workdir: &Path) {
    if let Ok(mut guard) = WAITS.lock() {
        if let Some(map) = guard.as_mut() {
            map.remove(workdir);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn repo_with_identity() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().expect("tmp");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false).initial_head("main");
        let repo = git2::Repository::init_opts(tmp.path(), &opts).expect("init");
        let mut config = repo.config().expect("config");
        config
            .set_str("user.name", "Creation Tester")
            .expect("name");
        config
            .set_str("user.email", "creation@example.test")
            .expect("email");
        std::fs::write(tmp.path().join("keep.txt"), "keep\n").expect("keep");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep.txt")).expect("add");
        index.write().expect("write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = repo.signature().expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .expect("commit");
        tmp
    }

    fn write(dir: &Path, rel: &str, body: &str) {
        let abs = dir.join(rel);
        std::fs::create_dir_all(abs.parent().expect("parent")).expect("dir");
        std::fs::write(abs, body).expect("write");
    }

    fn app_readme() -> String {
        format!(
            "{}\n\n# Repository icon\n",
            super::super::data::REPO_ICON_README_BANNER_LINE
        )
    }

    fn head_files(dir: &Path) -> Vec<String> {
        let repo = git2::Repository::open(dir).expect("repo");
        let commit = repo.head().expect("head").peel_to_commit().expect("commit");
        let parent = commit.parent(0).expect("parent").tree().expect("tree");
        let diff = repo
            .diff_tree_to_tree(Some(&parent), Some(&commit.tree().expect("tree")), None)
            .expect("diff");
        diff.deltas()
            .filter_map(|d| d.new_file().path().map(|p| p.display().to_string()))
            .collect()
    }

    #[test]
    fn creation_due_only_for_an_untracked_app_readme() {
        let tmp = repo_with_identity();
        let dir = tmp.path();
        assert!(!creation_due(dir), "no README yet");
        write(dir, CREATION_RELS[0], "# My notes\n");
        assert!(!creation_due(dir), "a user README is not app data");
        write(dir, CREATION_RELS[0], &app_readme());
        assert!(creation_due(dir));
        let done = run_creation_commit(dir).expect("run");
        assert!(
            matches!(done, Some(MgrCommitOutcome::Committed(_))),
            "{done:?}"
        );
        assert!(!creation_due(dir), "creation happens once");
        assert_eq!(run_creation_commit(dir).expect("again"), None);
    }

    #[test]
    fn creation_commit_includes_clone_json_and_skips_user_data() {
        let tmp = repo_with_identity();
        let dir = tmp.path();
        write(dir, CREATION_RELS[0], &app_readme());
        write(dir, CREATION_RELS[1], "{\"source\":\"x\"}\n");
        write(dir, ".git-mgr/data/icon.svg", "<svg/>\n");
        write(dir, ".git-mgr/data/about.json", "{}\n");
        let done = run_creation_commit(dir).expect("run");
        assert!(
            matches!(done, Some(MgrCommitOutcome::Committed(_))),
            "{done:?}"
        );
        assert_eq!(
            head_files(dir),
            CREATION_RELS.map(str::to_string).to_vec(),
            "one commit, app files only"
        );
    }

    #[test]
    fn creation_commit_resumes_after_crash() {
        let tmp = repo_with_identity();
        let dir = tmp.path();
        write(dir, CREATION_RELS[0], &app_readme());
        // Crash: `.git-mgr` was written but the commit never ran. The signal is
        // the repository state, not the directory, so the next touch commits.
        assert!(creation_due(dir));
        let resumed = run_creation_commit(dir).expect("resume");
        assert!(
            matches!(resumed, Some(MgrCommitOutcome::Committed(_))),
            "{resumed:?}"
        );
    }

    #[test]
    fn third_blocked_try_is_logged_once() {
        let dir = Path::new("/nonexistent/creation-log-test");
        let lines: Vec<Option<String>> = (0..4)
            .map(|_| note_wait(dir, MgrCommitWait::Busy))
            .collect();
        assert_eq!(lines.iter().filter(|line| line.is_some()).count(), 1);
        assert!(lines[2]
            .as_deref()
            .is_some_and(|l| l.contains("merge or rebase")));
        clear_waits(dir);
        assert_eq!(note_wait(dir, MgrCommitWait::Busy), None);
    }
}
