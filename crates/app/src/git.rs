//! Local read-only Git history.
//!
//! Product code opens with [`git2::Repository::open`] and walks commits.
//! It does not clone, fetch, push, checkout, merge, reset, or run hooks.

use std::path::Path;

/// One commit as shown in the history list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitInfo {
    pub short_id: String,
    pub subject: String,
    pub author_name: String,
    pub time_seconds: i64,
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
}
