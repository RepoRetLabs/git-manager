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
            vec![
                ".git-mgr/data/README.md".to_string(),
                ".git-mgr/data/clone.json".to_string(),
            ],
            "one commit, app files only"
        );
    }

    fn commit_file(dir: &Path, rel: &str, body: &str) {
        write(dir, rel, body);
        let repo = git2::Repository::open(dir).expect("repo");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new(rel)).expect("add");
        index.write().expect("write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = repo.signature().expect("sig");
        let parent = repo.head().expect("head").peel_to_commit().expect("parent");
        repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[&parent])
            .expect("commit");
    }

    fn unborn_with_identity() -> tempfile::TempDir {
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
        tmp
    }

    /// Path, blob, mode, and both flag words. Intent-to-add lives in
    /// `flags_extended` (`GIT_INDEX_ENTRY_INTENT_TO_ADD`, bit 13).
    fn index_rows(dir: &Path) -> Vec<(String, git2::Oid, u32, u16, u16)> {
        let repo = git2::Repository::open(dir).expect("repo");
        let index = repo.index().expect("index");
        index
            .iter()
            .map(|entry| {
                (
                    String::from_utf8(entry.path.clone()).expect("utf8"),
                    entry.id,
                    entry.mode,
                    entry.flags,
                    entry.flags_extended,
                )
            })
            .collect()
    }

    fn committed_paths(dir: &Path) -> Vec<String> {
        let repo = git2::Repository::open(dir).expect("repo");
        let commit = repo.head().expect("head").peel_to_commit().expect("commit");
        let new_tree = commit.tree().expect("tree");
        let old_tree = if commit.parent_count() == 0 {
            let id = repo
                .treebuilder(None)
                .expect("builder")
                .write()
                .expect("empty");
            repo.find_tree(id).expect("empty tree")
        } else {
            commit
                .parent(0)
                .expect("parent")
                .tree()
                .expect("parent tree")
        };
        let diff = repo
            .diff_tree_to_tree(Some(&old_tree), Some(&new_tree), None)
            .expect("diff");
        let mut paths = Vec::new();
        for delta in diff.deltas() {
            for side in [delta.old_file(), delta.new_file()] {
                if let Some(path) = side.path() {
                    let text = path.display().to_string();
                    if !text.is_empty() && !paths.contains(&text) {
                        paths.push(text);
                    }
                }
            }
        }
        paths.sort();
        paths
    }

    fn plant_user_index(dir: &Path) {
        write(dir, ".git-mgr/data/about.json", "{\"staged\":true}\n");
        write(dir, "outside.txt", "outside\n");
        if !dir.join("a.txt").is_file() {
            write(dir, "a.txt", "one\ntwo\n");
        }
        if !dir.join("b.txt").is_file() {
            write(dir, "b.txt", "bee\n");
        }
        let repo = git2::Repository::open(dir).expect("repo");
        let mut index = repo.index().expect("index");
        index
            .add_path(Path::new(".git-mgr/data/about.json"))
            .expect("about");
        index.add_path(Path::new("outside.txt")).expect("outside");
        index.add_path(Path::new("a.txt")).expect("a");
        index.add_path(Path::new("b.txt")).expect("b");
        write(dir, ".git-mgr/data/about.json", "{\"edited\":true}\n");
        write(dir, "a.txt", "ONE\ntwo\nthree\n");
        let mut partial = index.get_path(Path::new("a.txt"), 0).expect("a");
        partial.id = repo.blob(b"ONE\ntwo\n").expect("partial");
        index.add(&partial).expect("partial");
        let mut renamed = index.get_path(Path::new("b.txt"), 0).expect("b");
        renamed.path = b"c.txt".to_vec();
        index.add(&renamed).expect("rename");
        index.remove(Path::new("b.txt"), 0).expect("rm b");
        std::fs::rename(dir.join("b.txt"), dir.join("c.txt")).expect("mv");
        write(dir, "d.txt", "dee\n");
        let mut intent = index.get_path(Path::new("c.txt"), 0).expect("c");
        intent.path = b"d.txt".to_vec();
        intent.id = repo.blob(b"").expect("empty");
        intent.flags_extended = 1 << 13;
        index.add(&intent).expect("intent");
        index.write().expect("write");
        write(dir, ".git-mgr/data/icon.svg", "<svg/>\n");
        write(dir, ".git-mgr/data/extra.json", "{}\n");
        write(dir, ".git-mgr/library.json", "{}\n");
    }

    fn assert_creation_commit_is_only_app_files(dir: &Path) {
        plant_user_index(dir);
        write(dir, ".git-mgr/data/README.md", &app_readme());
        write(dir, ".git-mgr/data/clone.json", "{\"source\":\"x\"}\n");
        let before = index_rows(dir);
        assert!(
            before
                .iter()
                .any(|row| { row.0 == "d.txt" && row.4 & (1 << 13) != 0 }),
            "fixture keeps an intent-to-add row"
        );
        let done = run_creation_commit(dir).expect("run");
        assert!(
            matches!(done, Some(MgrCommitOutcome::Committed(_))),
            "{done:?}"
        );
        assert_eq!(
            committed_paths(dir),
            vec![
                ".git-mgr/data/README.md".to_string(),
                ".git-mgr/data/clone.json".to_string(),
            ],
            "commit tree diff is the app files only"
        );
        let mut after = index_rows(dir);
        after.retain(|row| {
            row.0 != ".git-mgr/data/README.md" && row.0 != ".git-mgr/data/clone.json"
        });
        assert_eq!(
            after, before,
            "every other index row is unchanged, including intent-to-add"
        );
    }

    #[test]
    fn creation_commit_takes_only_app_files() {
        let history = repo_with_identity();
        commit_file(history.path(), "a.txt", "one\ntwo\n");
        commit_file(history.path(), "b.txt", "bee\n");
        assert_creation_commit_is_only_app_files(history.path());

        let unborn = unborn_with_identity();
        assert_creation_commit_is_only_app_files(unborn.path());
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
