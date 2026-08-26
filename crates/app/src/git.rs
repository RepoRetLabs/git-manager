//! Local read-only Git history.
//!
//! Product code opens with [`git2::Repository::open`] and walks commits.
//! It does not clone, fetch, push, checkout, merge, reset, or run hooks.
//! Listing does not compute diffs; preview is a separate lookup by full id.

use std::path::Path;

/// SHA-1 hex length. [`git2::Oid::from_str`] zero-pads shorter strings.
#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
const COMMIT_ID_HEX_LEN: usize = 40;

/// One commit as shown in the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    /// Full hex object id (40-character SHA-1).
    pub id: String,
    pub short_id: String,
    pub subject: String,
    pub author_name: String,
    pub time_seconds: i64,
}

/// Full commit message and unified diff versus the first parent.
///
/// `message` and `diff` are UTF-8 with lossy replacement (U+FFFD). They are
/// untrusted data: do not execute them. Binary blobs may appear as git2's
/// "Binary files … differ" marker rather than a text hunk.
#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitPreview {
    pub id: String,
    pub message: String,
    pub diff: String,
}

/// Open a local repository. Does not create, clone, or discover a parent.
pub fn open_repository(path: &Path) -> Result<git2::Repository, git2::Error> {
    git2::Repository::open(path)
}

/// Open `path` and list commits reachable from HEAD, newest first.
pub fn load_commits(path: &Path) -> Result<Vec<CommitInfo>, git2::Error> {
    list_commits(&open_repository(path)?)
}

/// Walk commits like `git log` (HEAD, newest first). Empty if HEAD is unborn.
pub fn list_commits(repo: &git2::Repository) -> Result<Vec<CommitInfo>, git2::Error> {
    let head_oid = match repo.head() {
        Ok(head) => head.target(),
        Err(err) if is_unborn_or_missing_head(&err) => return Ok(Vec::new()),
        Err(err) => return Err(err),
    };
    let Some(head_oid) = head_oid else {
        return Ok(Vec::new());
    };
    let mut walk = repo.revwalk()?;
    walk.set_sorting(git2::Sort::TOPOLOGICAL | git2::Sort::TIME)?;
    walk.push(head_oid)?;
    let mut commits = Vec::new();
    for oid in walk {
        let commit = repo.find_commit(oid?)?;
        commits.push(commit_info(&commit));
    }
    Ok(commits)
}

/// Open `path` and load the preview for a full hex object id.
#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
pub fn load_commit_preview(path: &Path, id: &str) -> Result<CommitPreview, git2::Error> {
    commit_preview(&open_repository(path)?, parse_object_id(id)?)
}

/// Full raw message and first-parent unified diff. Root commits use an empty tree.
#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
pub fn commit_preview(
    repo: &git2::Repository,
    oid: git2::Oid,
) -> Result<CommitPreview, git2::Error> {
    let commit = repo.find_commit(oid)?;
    let new_tree = commit.tree()?;
    let parent_tree = if commit.parent_count() == 0 {
        None
    } else {
        Some(commit.parent(0)?.tree()?)
    };
    let mut opts = git2::DiffOptions::new();
    // Full blob ids so patches do not depend on `core.abbrev`.
    opts.context_lines(3).id_abbrev(COMMIT_ID_HEX_LEN as u16);
    let diff = repo.diff_tree_to_tree(parent_tree.as_ref(), Some(&new_tree), Some(&mut opts))?;
    Ok(CommitPreview {
        id: commit.id().to_string(),
        message: String::from_utf8_lossy(commit.message_raw_bytes()).into_owned(),
        diff: format_unified_patch(&diff)?,
    })
}

#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
fn parse_object_id(id: &str) -> Result<git2::Oid, git2::Error> {
    if id.len() != COMMIT_ID_HEX_LEN {
        return Err(git2::Error::from_str(
            "commit id must be a 40-character hex object id",
        ));
    }
    git2::Oid::from_str(id)
}

#[cfg_attr(not(test), allow(dead_code))] // Preview is tests-only until the P2 UI binds it.
fn format_unified_patch(diff: &git2::Diff<'_>) -> Result<String, git2::Error> {
    let mut out = Vec::new();
    diff.print(git2::DiffFormat::Patch, |_delta, _hunk, line| {
        if matches!(line.origin(), '+' | '-' | ' ') {
            out.push(line.origin() as u8);
        }
        out.extend_from_slice(line.content());
        true
    })?;
    Ok(String::from_utf8_lossy(&out).into_owned())
}

fn commit_info(commit: &git2::Commit<'_>) -> CommitInfo {
    let id = commit.id().to_string();
    let short_id = id.chars().take(7).collect();
    let message = commit.message().map_or_else(
        || String::from_utf8_lossy(commit.message_bytes()).into_owned(),
        str::to_owned,
    );
    let author = commit.author();
    let author_name = author
        .name()
        .filter(|name| !name.is_empty())
        .or_else(|| author.email())
        .unwrap_or("Unknown")
        .to_string();
    CommitInfo {
        id,
        short_id,
        subject: subject_from_message(&message),
        author_name,
        time_seconds: commit.time().seconds(),
    }
}

fn is_unborn_or_missing_head(err: &git2::Error) -> bool {
    matches!(
        err.code(),
        git2::ErrorCode::UnbornBranch | git2::ErrorCode::NotFound
    ) || (err.code() == git2::ErrorCode::GenericError && err.class() == git2::ErrorClass::Reference)
}

fn subject_from_message(message: &str) -> String {
    let subject = message.lines().next().unwrap_or("").trim();
    if subject.is_empty() {
        "(no subject)".to_string()
    } else {
        subject.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    /// Oldest-first creation order. Walk / `git log` must reverse this.
    const FIXTURE_OLDEST_FIRST: [FixtureSpec; 3] = [
        FixtureSpec {
            subject: "first: initial commit",
            author_name: "Alice Example",
            author_email: "alice@example.test",
            time: 1_700_000_000,
            content: "one\n",
        },
        FixtureSpec {
            subject: "second: add file",
            author_name: "Bob Example",
            author_email: "bob@example.test",
            time: 1_700_000_060,
            content: "two\n",
        },
        FixtureSpec {
            subject: "third: add notes",
            author_name: "Carol Example",
            author_email: "carol@example.test",
            time: 1_700_000_120,
            content: "three\n",
        },
    ];

    const FIXTURE_SUBJECTS_NEWEST_FIRST: [&str; 3] = [
        "third: add notes",
        "second: add file",
        "first: initial commit",
    ];

    const FIXTURE_AUTHORS_NEWEST_FIRST: [&str; 3] =
        ["Carol Example", "Bob Example", "Alice Example"];

    /// Newest fixture commit (`two` → `three` on `note.txt`). Blob ids are SHA-1
    /// of `blob <len>\0<content>`; `id_abbrev(40)` so this does not follow
    /// `core.abbrev`.
    const FIXTURE_NEWEST_PATCH: &str = "\
diff --git a/note.txt b/note.txt
index f719efd430d52bcfc8566a43b2eb655688d38871..2bdf67abb163a4ffb2d7f3f0880c9fe5068ce782 100644
--- a/note.txt
+++ b/note.txt
@@ -1 +1 @@
-two
+three
";

    /// Root fixture commit (empty tree → `note.txt` with `one\n`).
    const FIXTURE_ROOT_PATCH: &str = "\
diff --git a/note.txt b/note.txt
new file mode 100644
index 0000000000000000000000000000000000000000..5626abf0f72e58d7a153368ba57db4c673c0e171
--- /dev/null
+++ b/note.txt
@@ -0,0 +1 @@
+one
";

    const NUL_BIN_BYTES: &[u8] = b"bin\x00ary\n";

    /// Root commit adding `nul.bin` (`bin\0ary\n`). git2 emits the binary
    /// marker; contents are data, never executed.
    const FIXTURE_NUL_BIN_PATCH: &str = "\
diff --git a/nul.bin b/nul.bin
new file mode 100644
index 0000000000000000000000000000000000000000..7989678ab4a6aa63e80faf3ec63f094f48d780f7
Binary files /dev/null and b/nul.bin differ
";

    struct FixtureSpec {
        subject: &'static str,
        author_name: &'static str,
        author_email: &'static str,
        time: i64,
        content: &'static str,
    }

    fn init_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init fixture repo");
        let hooks = dir.join(".git").join("hooks-disabled");
        std::fs::create_dir_all(&hooks).expect("fixture hooks dir");
        let mut config = repo.config().expect("fixture config");
        let _ = config.set_bool("core.autocrlf", false);
        if let Some(hooks_path) = hooks.to_str() {
            let _ = config.set_str("core.hooksPath", hooks_path);
        }
        repo
    }

    fn write_commit(
        repo: &git2::Repository,
        spec: &FixtureSpec,
        parent: Option<git2::Oid>,
    ) -> git2::Oid {
        let workdir = repo.workdir().expect("non-bare fixture");
        std::fs::write(workdir.join("note.txt"), spec.content).expect("write fixture file");
        let mut index = repo.index().expect("fixture index");
        index
            .add_path(Path::new("note.txt"))
            .expect("stage fixture file");
        index.write().expect("write fixture index");
        let tree_id = index.write_tree().expect("write fixture tree");
        let tree = repo.find_tree(tree_id).expect("find fixture tree");
        let sig = git2::Signature::new(
            spec.author_name,
            spec.author_email,
            &git2::Time::new(spec.time, 0),
        )
        .expect("fixture signature");
        let parent_commit = parent.map(|oid| repo.find_commit(oid).expect("parent commit"));
        let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, spec.subject, &tree, &parents)
            .expect("create fixture commit")
    }

    fn build_fixture(dir: &Path) -> git2::Repository {
        let repo = init_repo(dir);
        let mut parent = None;
        for spec in &FIXTURE_OLDEST_FIRST {
            parent = Some(write_commit(&repo, spec, parent));
        }
        repo
    }

    fn git_log_subjects(dir: &Path) -> Option<Vec<String>> {
        let path = dir.to_str()?;
        let output = std::process::Command::new("git")
            .args(["-C", path, "-c", "safe.directory=*", "log", "--format=%s"])
            .output()
            .ok()?;
        if !output.status.success() {
            return None;
        }
        Some(
            String::from_utf8(output.stdout)
                .ok()?
                .lines()
                .map(str::to_string)
                .collect(),
        )
    }

    #[test]
    fn walk_matches_git_log_equivalent_order_and_subjects() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);

        let subjects: Vec<&str> = commits.iter().map(|c| c.subject.as_str()).collect();
        assert_eq!(subjects, FIXTURE_SUBJECTS_NEWEST_FIRST);

        let authors: Vec<&str> = commits.iter().map(|c| c.author_name.as_str()).collect();
        assert_eq!(authors, FIXTURE_AUTHORS_NEWEST_FIRST);

        let git_subjects = git_log_subjects(tmp.path()).expect("git log on fixture");
        assert_eq!(
            subjects,
            git_subjects.iter().map(String::as_str).collect::<Vec<_>>()
        );
    }

    #[test]
    fn load_commits_matches_fixture_contract() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let commits = load_commits(tmp.path()).expect("open fixture");
        assert_eq!(commits.len(), 3);
        assert_eq!(commits[0].subject, "third: add notes");
        assert_eq!(commits[0].author_name, "Carol Example");
        assert_eq!(commits[0].time_seconds, 1_700_000_120);
        assert_eq!(commits[0].short_id.len(), 7);
        assert_eq!(commits[0].id.len(), COMMIT_ID_HEX_LEN);
        assert_eq!(&commits[0].id[..7], commits[0].short_id);
    }

    #[test]
    fn unborn_repo_lists_no_commits() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let commits = list_commits(&repo).expect("unborn walk");
        assert!(commits.is_empty());
    }

    #[test]
    fn open_non_repo_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        assert!(load_commits(tmp.path()).is_err());
    }

    #[test]
    fn open_requires_repo_root_not_subdir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let sub = tmp.path().join("subdir");
        std::fs::create_dir(&sub).expect("subdir");
        assert!(load_commits(&sub).is_err());
    }

    fn write_nul_bin_commit(repo: &git2::Repository) -> git2::Oid {
        let workdir = repo.workdir().expect("non-bare fixture");
        std::fs::write(workdir.join("nul.bin"), NUL_BIN_BYTES).expect("write nul.bin");
        let mut index = repo.index().expect("fixture index");
        index.add_path(Path::new("nul.bin")).expect("stage nul.bin");
        index.write().expect("write fixture index");
        let tree_id = index.write_tree().expect("write fixture tree");
        let tree = repo.find_tree(tree_id).expect("find fixture tree");
        let sig = git2::Signature::new(
            "Dana Example",
            "dana@example.test",
            &git2::Time::new(1_700_000_180, 0),
        )
        .expect("fixture signature");
        repo.commit(Some("HEAD"), &sig, &sig, "binary: nul.bin", &tree, &[])
            .expect("create nul.bin commit")
    }

    #[test]
    fn newest_commit_preview_matches_fixture_patch() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        let newest = commit_preview(&repo, parse_object_id(&commits[0].id).expect("full id"))
            .expect("preview newest");
        drop(repo);

        assert_eq!(newest.id, commits[0].id);
        assert_eq!(newest.message.trim(), "third: add notes");
        assert!(newest.message.contains("third: add notes"));
        assert_eq!(newest.diff, FIXTURE_NEWEST_PATCH);

        let loaded = load_commit_preview(tmp.path(), &commits[0].id).expect("load preview");
        assert_eq!(loaded, newest);
    }

    #[test]
    fn root_commit_preview_adds_note_txt() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        assert_eq!(commits[2].subject, "first: initial commit");
        let root = commit_preview(&repo, parse_object_id(&commits[2].id).expect("full id"))
            .expect("preview root");
        assert!(root.message.contains("first: initial commit"));
        assert_eq!(root.diff, FIXTURE_ROOT_PATCH);
        assert!(root.diff.contains("+one\n"));
    }

    #[test]
    fn nul_file_preview_is_data_not_executed() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let oid = write_nul_bin_commit(&repo);
        let preview = commit_preview(&repo, oid).expect("preview nul.bin");
        assert!(preview.diff.contains("nul.bin"));
        assert_eq!(preview.diff, FIXTURE_NUL_BIN_PATCH);
        assert!(preview.diff.contains("Binary files"));
    }

    #[test]
    fn unborn_repo_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = init_repo(tmp.path());
        let commits = list_commits(&repo).expect("unborn walk");
        assert!(commits.is_empty());
        drop(repo);
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert!(load_commit_preview(tmp.path(), missing).is_err());
    }

    #[test]
    fn missing_commit_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        drop(repo);
        let missing = "0123456789abcdef0123456789abcdef01234567";
        assert!(load_commit_preview(tmp.path(), missing).is_err());
    }

    #[test]
    fn preview_requires_repo_root_not_subdir() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);
        let sub = tmp.path().join("subdir");
        std::fs::create_dir(&sub).expect("subdir");
        assert!(load_commit_preview(&sub, &commits[0].id).is_err());
    }

    #[test]
    fn short_commit_id_preview_errors() {
        let tmp = tempfile::tempdir().expect("temp dir");
        let repo = build_fixture(tmp.path());
        let commits = list_commits(&repo).expect("walk fixture");
        drop(repo);
        assert!(load_commit_preview(tmp.path(), &commits[0].short_id).is_err());
    }
}
