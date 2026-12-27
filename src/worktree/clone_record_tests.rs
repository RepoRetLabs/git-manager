use std::path::Path;

use super::*;
const README_REL: &str = ".git-mgr/data/README.md";

fn acme() -> GithubRepoRef {
    GithubRepoRef {
        owner: "acme".into(),
        name: "app".into(),
    }
}

fn record(about: Option<&str>, stars: Option<u64>) -> CloneRecord {
    CloneRecord {
        source: acme(),
        about: about.map(str::to_string),
        stars,
    }
}

fn write(dir: &Path, rel: &str, body: &str) {
    let abs = dir.join(rel);
    fs::create_dir_all(abs.parent().expect("parent")).expect("dir");
    fs::write(abs, body).expect("write");
}

fn app_readme() -> String {
    format!(
        "{}\n\n# Repository icon\n",
        crate::worktree::data::REPO_ICON_README_BANNER_LINE
    )
}

/// A source repository with `keep.txt` and any extra `(rel, body)` files,
/// one commit. Returns the dir and its HEAD.
fn source(extra: &[(&str, &str)]) -> (tempfile::TempDir, git2::Oid) {
    let tmp = tempfile::tempdir().expect("tmp");
    let repo = git2::Repository::init(tmp.path()).expect("init");
    write(tmp.path(), "keep.txt", "keep\n");
    for (rel, body) in extra {
        write(tmp.path(), rel, body);
    }
    let mut index = repo.index().expect("index");
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("Source", "source@example.test").expect("sig");
    let head = repo
        .commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
        .expect("commit");
    (tmp, head)
}

/// A real anonymous clone of `src` (file://, no network) with a Git
/// identity, like a user's machine.
fn clone_of(src: &Path, identity: bool) -> tempfile::TempDir {
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let url = format!("file://{}", src.display());
    crate::git::clone_public_anonymous(&url, &dest, None, None).expect("clone");
    let repo = git2::Repository::open(&dest).expect("repo");
    if identity {
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Clone Tester").expect("name");
        config
            .set_str("user.email", "clone@example.test")
            .expect("email");
    }
    parent
}

fn workdir(parent: &tempfile::TempDir) -> PathBuf {
    parent.path().join("app")
}

fn pushable(owner: &str, name: &str, can_push: bool) -> crate::github::GithubRemoteRepo {
    let mut repo = crate::github::GithubRemoteRepo::new(
        owner,
        name,
        format!("https://github.com/{owner}/{name}.git"),
        false,
    );
    repo.can_push = can_push;
    repo
}

#[test]
fn pushable_list_row_drops_the_link_and_keeps_the_remote() {
    let (src, _head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).unwrap();
    git2::Repository::open(&dir)
        .unwrap()
        .remote_set_url("origin", "https://github.com/acme/app.git")
        .unwrap();
    write(&dir, "keep.txt", "local edit\n");
    crate::git::stage_path(&dir, Path::new("keep.txt")).unwrap();
    assert!(
        !adopt_pushable_clone(&dir, &[pushable("acme", "app", false)]).unwrap(),
        "a read-only list row must leave the link"
    );
    assert!(read_clone_state(&dir).unwrap().linked);
    assert!(
        adopt_pushable_clone(&dir, &[pushable("acme", "app", true)]).unwrap(),
        "push access must drop the clone record"
    );
    assert!(read_clone_state(&dir).is_none());
    let remotes = crate::git::list_remotes(&dir).unwrap();
    assert!(
        remotes
            .iter()
            .any(|remote| remote.url == "https://github.com/acme/app.git"),
        "the source remote stays: {remotes:?}"
    );
    assert!(
        crate::worktree::push_guard::check_remote(&dir, "origin").is_ok(),
        "push to the source remote is allowed"
    );
    crate::git::commit_index(&dir, "local edit").expect("commit");
}

#[test]
fn linked_clone_refuses_both_commit_routes() {
    let (src, head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).unwrap();
    write(&dir, "keep.txt", "local edit\n");
    crate::git::stage_path(&dir, Path::new("keep.txt")).unwrap();
    let index = fs::read(dir.join(".git/index")).unwrap();
    assert!(
        crate::git::commit_index(&dir, "local edit").is_err(),
        "linked clone must refuse index commits"
    );
    assert!(
        crate::git::commit_workdir_file(&dir, Path::new("keep.txt"), "local edit").is_err(),
        "linked clone must refuse file commits"
    );
    assert_eq!(
        git2::Repository::open(&dir)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(head)
    );
    assert_eq!(fs::read(dir.join(".git/index")).unwrap(), index);
    detach_clone_source(&dir).unwrap();
    crate::git::commit_index(&dir, "independent edit").unwrap();
}

#[test]
fn detached_clone_refuses_source_pull() {
    let (src, head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).unwrap();
    let mut state = read_clone_state_checked(&dir).unwrap().unwrap();
    state.linked = false;
    write_private_state(&dir, &state).unwrap();
    assert!(
        crate::git::pull_upstream(&dir).is_err(),
        "detached clone must refuse source Pull even if a remote remains"
    );
    assert_eq!(
        git2::Repository::open(&dir)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(head)
    );
}

#[test]
fn new_clone_state_directory_is_not_group_writable() {
    use std::os::unix::fs::MetadataExt;
    use std::os::unix::process::CommandExt;

    const CHILD: &str = "GIT_MANAGER_PRIVATE_DIR_TEST_CHILD";
    if std::env::var_os(CHILD).is_some() {
        let (src, _) = source(&[]);
        let parent = clone_of(src.path(), true);
        let dir = workdir(&parent);
        record_clone(&dir, &record(None, None)).expect("record");
        let repo = git2::Repository::open(&dir).unwrap();
        let mode = fs::metadata(repo.path().join("git-manager"))
            .unwrap()
            .mode();
        assert_eq!(mode & 0o022, 0, "private directory is group/other writable");
        return;
    }

    let mut command = std::process::Command::new(std::env::current_exe().unwrap());
    command
        .arg("--exact")
        .arg("worktree::clone_record::tests::new_clone_state_directory_is_not_group_writable")
        .arg("--nocapture")
        .env(CHILD, "1");
    // SAFETY: umask is async-signal-safe and the child immediately executes the test binary.
    unsafe {
        command.pre_exec(|| {
            libc::umask(0o002);
            Ok(())
        });
    }
    let output = command.output().expect("run child");
    assert!(
        output.status.success(),
        "child failed:\n{}\n{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
}

#[test]
fn recording_clone_does_not_change_head_or_index() {
    let (src, _) = source(&[(".git-mgr/data/about.json", "{}\n")]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, "user.txt", "staged user content\n");
    crate::git::stage_path(&dir, Path::new("user.txt")).expect("stage user file");
    let repo = git2::Repository::open(&dir).expect("repo");
    let head = repo.head().expect("head").target().expect("target");
    let index = fs::read(repo.path().join("index")).expect("index");
    record_clone(&dir, &record(None, None)).expect("record");
    assert_eq!(
        repo.head().expect("head").target(),
        Some(head),
        "recording a clone created a commit"
    );
    assert_eq!(
        fs::read(repo.path().join("index")).expect("index"),
        index,
        "recording a clone changed the staged index"
    );
    assert!(
        crate::worktree::push_guard::committed_clone_source(&dir)
            .expect("guard")
            .is_some(),
        "new clone lost its push guard"
    );
}

#[test]
fn clone_of_clone_keeps_source_record() {
    let theirs = CloneRecord {
        source: GithubRepoRef {
            owner: "upstream".into(),
            name: "original".into(),
        },
        about: None,
        stars: None,
    };
    let (src, _) = source(&[(CLONE_JSON_REL, &theirs.body())]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let original = fs::read(dir.join(CLONE_JSON_REL)).expect("source record");
    record_clone(&dir, &record(None, None)).expect("record");
    assert_eq!(
        fs::read(dir.join(CLONE_JSON_REL)).expect("source record"),
        original,
        "recording a clone overwrote the source's tracked record"
    );
    assert_eq!(
        read_clone_state(&dir).expect("state").record,
        record(None, None)
    );
}

#[test]
#[cfg(unix)]
fn symlinked_private_state_directory_blocks_push() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let outside = tempfile::tempdir().expect("outside");
    fs::write(outside.path().join("clone.json"), record(None, None).body()).expect("state");
    std::os::unix::fs::symlink(outside.path(), dir.join(".git/git-manager")).expect("symlink");
    assert!(
        crate::git::classify_push_readiness(&dir).is_err(),
        "symlinked private-state directory was trusted"
    );
}

#[test]
fn inconsistent_detached_clone_source_blocks_push() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let mut body: serde_json::Value =
        serde_json::from_str(&record(None, None).detached_body()).expect("record");
    body["source"]["url"] = serde_json::Value::String("https://github.com/other/repo".into());
    write(&dir, ".git/git-manager/clone.json", &body.to_string());
    assert!(
        crate::git::classify_push_readiness(&dir).is_err(),
        "inconsistent detached source was accepted"
    );
}

#[test]
fn restore_link_reports_remote_setup_failure() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record");
    let repo = git2::Repository::open(&dir).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("source remote");
    detach_clone_source(&dir).expect("detach");
    let lock = repo.path().join("config.lock");
    fs::write(&lock, "another writer").expect("lock");
    let err = restore_clone_source(&dir).expect_err("remote setup should fail");
    assert!(
        err.message()
            .contains("link was restored but source remote setup did not finish"),
        "partial Restore Link was not reported: {err}"
    );
    assert!(
        read_clone_state_checked(&dir)
            .expect("read")
            .expect("state")
            .linked
    );
    assert!(crate::worktree::push_guard::check_remote(&dir, "origin").is_err());
    assert_eq!(fs::read_to_string(lock).expect("lock"), "another writer");
}

#[test]
fn detach_reports_when_remote_removal_fails_after_state_write() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record");
    let repo = git2::Repository::open(&dir).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("source remote");
    let lock = repo.path().join("config.lock");
    fs::write(&lock, "another writer").expect("lock");
    let err = detach_clone_source(&dir).expect_err("detach should report failure");
    assert!(
        err.message()
            .contains("clone was detached but source remote removal did not finish"),
        "partial detach was not reported: {err}"
    );
    assert!(
        !read_clone_state_checked(&dir)
            .expect("read")
            .expect("state")
            .linked
    );
    assert!(crate::worktree::push_guard::check_remote(&dir, "origin").is_err());
    assert_eq!(fs::read_to_string(lock).expect("lock"), "another writer");
}

#[test]
fn detach_state_write_failure_preserves_source_remote() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record");
    let repo = git2::Repository::open(&dir).expect("repo");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("source remote");
    let original_config = fs::read(repo.path().join("config")).expect("config");
    let original_state = fs::read(repo.path().join(PRIVATE_CLONE_REL)).expect("state");
    fs::write(
        repo.path().join("git-manager/.clone.json.tmp"),
        "another writer",
    )
    .expect("temp");
    assert!(detach_clone_source(&dir).is_err(), "detach should fail");
    assert_eq!(
        fs::read(repo.path().join("config")).expect("config"),
        original_config,
        "failed detach changed the source remote"
    );
    assert_eq!(
        fs::read(repo.path().join(PRIVATE_CLONE_REL)).expect("state"),
        original_state,
        "failed detach changed link state"
    );
}

#[test]
fn wrong_detached_clone_host_blocks_push() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let mut body: serde_json::Value =
        serde_json::from_str(&record(None, None).detached_body()).expect("record");
    body["source"]["host"] = serde_json::Value::String("example.com".into());
    write(&dir, ".git/git-manager/clone.json", &body.to_string());
    assert!(
        crate::git::classify_push_readiness(&dir).is_err(),
        "non-GitHub detached source host was accepted"
    );
}

#[test]
fn legacy_clone_source_without_host_or_url_remains_readable() {
    let mut body: serde_json::Value =
        serde_json::from_str(&record(None, None).body()).expect("record");
    let source = body["source"].as_object_mut().expect("source");
    source.remove("host");
    source.remove("url");
    assert_eq!(
        CloneRecord::parse(&body.to_string()),
        Some(record(None, None))
    );
}

#[test]
fn malformed_detached_clone_source_blocks_push() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let mut body: serde_json::Value =
        serde_json::from_str(&record(None, None).detached_body()).expect("record");
    body["source"]["owner"] = serde_json::Value::String(String::new());
    write(&dir, ".git/git-manager/clone.json", &body.to_string());
    assert!(
        crate::git::classify_push_readiness(&dir).is_err(),
        "malformed detached source was accepted"
    );
}

#[test]
fn corrupt_private_clone_blocks_push() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, ".git/git-manager/clone.json", "{broken");
    assert!(
        crate::git::classify_push_readiness(&dir).is_err(),
        "corrupt private clone state was treated as safe to push"
    );
    assert!(
        crate::worktree::push_guard::push_current_branch_guarded(&dir, None, None, None).is_err()
    );
}

#[test]
fn private_clone_survives_archive_restore() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record clone");
    let projects = tempfile::tempdir().expect("projects");
    let zip = crate::library::archive_write::write_verified_archive(&dir, projects.path())
        .expect("archive");
    let (restored, _) =
        crate::library::restore::restore_into_projects(&zip, projects.path(), "restored")
            .expect("restore");
    assert_eq!(
        read_clone_state(&restored).map(|state| state.record),
        Some(record(None, None)),
        "archive lost the private clone record"
    );
    assert!(
        crate::worktree::push_guard::committed_clone_source(&restored)
            .expect("guard")
            .is_some()
    );
    assert_eq!(
        crate::pack::manifest::classify(&dir, projects.path()),
        crate::pack::manifest::ArchiveFreshness::Current
    );
    write(
        &dir,
        ".git/git-manager/clone.json",
        &record(None, None).detached_body(),
    );
    assert_eq!(
        crate::pack::manifest::classify(&dir, projects.path()),
        crate::pack::manifest::ArchiveFreshness::OutOfDate,
        "archive freshness ignored a link-state change"
    );
}

#[test]
fn restored_linked_clone_reaches_source() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record");
    write(src.path(), "keep.txt", "newer\n");
    let repo = git2::Repository::open(src.path()).expect("source");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("keep.txt")).expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let parent_commit = repo.head().expect("head").peel_to_commit().expect("commit");
    let sig = git2::Signature::now("Source", "source@example.test").expect("sig");
    repo.commit(Some("HEAD"), &sig, &sig, "newer", &tree, &[&parent_commit])
        .expect("commit");
    drop(tree);
    drop(parent_commit);
    drop(repo);
    let projects = tempfile::tempdir().expect("projects");
    let zip = crate::library::archive_write::write_verified_archive(&dir, projects.path())
        .expect("archive");
    let (restored, _) =
        crate::library::restore::restore_into_projects(&zip, projects.path(), "restored")
            .expect("restore");
    let facts = crate::git::catalog_sync_facts_counted(&restored, None);
    assert!(
        facts.is_ok(),
        "a restored linked clone must reach its source: {facts:?}"
    );
}

#[test]
fn restore_link_refuses_independent_work() {
    for kind in ["disk", "staged", "commit"] {
        let (src, _) = source(&[]);
        let parent = clone_of(src.path(), true);
        let dir = workdir(&parent);
        record_clone(&dir, &record(None, None)).expect("record");
        detach_clone_source(&dir).expect("detach");
        write(&dir, "keep.txt", "independent work\n");
        if kind != "disk" {
            crate::git::stage_path(&dir, Path::new("keep.txt")).expect("stage");
        }
        if kind == "commit" {
            crate::git::commit_index(&dir, "independent commit").expect("commit");
        }
        assert!(
            restore_clone_source(&dir).is_err(),
            "{kind}: Restore Link must refuse independent work"
        );
        assert!(!read_clone_state_checked(&dir).unwrap().unwrap().linked);
        assert_eq!(
            fs::read(dir.join("keep.txt")).unwrap(),
            b"independent work\n"
        );
    }
}

#[test]
fn private_clone_write_preserves_existing_temp() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    let temp = dir.join(".git/git-manager/.clone.json.tmp");
    fs::create_dir_all(temp.parent().expect("parent")).expect("dir");
    fs::write(&temp, "other writer").expect("temp");
    assert!(
        record_clone(&dir, &record(None, None)).is_err(),
        "occupied temp was overwritten"
    );
    assert_eq!(fs::read_to_string(temp).expect("temp"), "other writer");
}

/// Commits from HEAD back to the root.
fn commit_count(dir: &Path) -> usize {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut walk = repo.revwalk().expect("walk");
    walk.push_head().expect("push");
    walk.count()
}

fn tree_is_clean(dir: &Path) -> bool {
    let repo = git2::Repository::open(dir).expect("repo");
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true).recurse_untracked_dirs(true);
    let clean = repo.statuses(Some(&mut opts)).expect("status").is_empty();
    clean
}

#[test]
fn clone_json_records_source_about_and_stars() {
    let full = record(Some("A demo app"), Some(42));
    let body = full.body();
    let value: Value = serde_json::from_str(&body).expect("json");
    assert_eq!(value["version"], 1, "versioned record");
    assert_eq!(value["source"]["url"], "https://github.com/acme/app");
    assert_eq!(value["source"]["host"], "github.com");
    assert_eq!(value["about"], "A demo app", "About is stored");
    assert_eq!(value["stars"], 42, "stars are stored");
    assert!(body.ends_with("}\n"), "one trailing newline");
    assert_eq!(CloneRecord::parse(&body), Some(full), "round trip");
    let bare = record(None, None);
    assert_eq!(
        CloneRecord::parse(&bare.body()),
        Some(bare),
        "nulls round trip"
    );
    assert_eq!(CloneRecord::parse("{\"version\":2}"), None);
}

#[test]
fn clone_json_written_atomically() {
    let dir = tempfile::tempdir().expect("tmp");
    let dest = clone_json_path(dir.path());
    let body = record(Some("x"), Some(1)).body();
    let failed = write_with(&dest, body.as_bytes(), |file, bytes| {
        file.write_all(&bytes[..bytes.len() / 2])?;
        Err(io::Error::other("disk full"))
    });
    assert!(failed.is_err());
    assert!(
        !dest.exists(),
        "a failed write leaves no clone.json, never a truncated one"
    );
    let left: Vec<_> = fs::read_dir(dest.parent().expect("parent"))
        .expect("dir")
        .collect();
    assert!(left.is_empty(), "the temp file is removed: {left:?}");
    write_clone_json(dir.path(), &record(Some("x"), Some(1))).expect("retry");
    let text = fs::read_to_string(&dest).expect("read");
    assert_eq!(
        CloneRecord::parse(&text),
        Some(record(Some("x"), Some(1))),
        "the retry writes a valid record"
    );
}

#[test]
fn clone_records_when_about_fetch_rate_limited() {
    struct Limited;
    impl crate::github::AnonymousLookup for Limited {
        fn get_anonymous(
            &self,
            _url: &str,
        ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
            Ok(crate::github::AnonResponse {
                status: 403,
                rate_limit_remaining: Some(0),
                body: "{\"message\":\"API rate limit exceeded\"}".into(),
            })
        }

        fn get_anonymous_no_redirect(
            &self,
            url: &str,
        ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
            self.get_anonymous(url)
        }
    }
    let (about, stars) = crate::github::anonymous_about(&Limited, &acme());
    assert_eq!(
        (about.clone(), stars),
        (None, None),
        "no About when limited"
    );
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    write(&dir, README_REL, &app_readme());
    let limited = CloneRecord {
        source: acme(),
        about,
        stars,
    };
    record_clone(&dir, &limited).expect("record");
    assert_eq!(read_clone_state(&dir).expect("state").record, limited);
    assert_eq!(commit_count(&dir), 1);
}

#[test]
fn record_clone_does_not_need_identity() {
    let (src, _) = source(&[(".git-mgr/data/about.json", "{}\n")]);
    let parent = clone_of(src.path(), false);
    let dir = workdir(&parent);
    record_clone(&dir, &record(None, None)).expect("record");
    assert_eq!(
        read_clone_state(&dir).expect("state").record,
        record(None, None)
    );
    assert_eq!(commit_count(&dir), 1);
}

#[test]
fn detach_and_restore_clone_source_preserve_head_and_index() {
    let (src, _) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(Some("Frozen about"), Some(42))).expect("record");
    let repo = git2::Repository::open(&dir).expect("repo");
    let head = repo.head().expect("head").target();
    let index = fs::read(repo.path().join("index")).expect("index");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("set origin");
    assert!(tree_is_clean(&dir));
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: true,
            base: head,
            depth: None,
            pinned: false,
            snapshot_subject: None,
            snapshot_at: None,
        })
    );

    let detached_rec = detach_clone_source(&dir).expect("detach");
    assert_eq!(detached_rec, record(Some("Frozen about"), Some(42)));
    assert_eq!(repo.head().expect("head").target(), head);
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    assert!(
        tree_is_clean(&dir),
        "clone.json is never left dirty after Detach"
    );
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: false,
            base: head,
            depth: None,
            pinned: false,
            snapshot_subject: None,
            snapshot_at: None,
        })
    );
    assert!(
        crate::git::list_remotes(&dir)
            .expect("remotes")
            .iter()
            .all(|r| r.name != "origin"),
        "origin pointing at source is removed on Detach"
    );
    let restored_rec = restore_clone_source(&dir).expect("restore");
    assert_eq!(restored_rec, record(Some("Frozen about"), Some(42)));
    assert_eq!(repo.head().expect("head").target(), head);
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    assert!(
        tree_is_clean(&dir),
        "clone.json is never left dirty after Restore Link"
    );
    assert_eq!(
        read_clone_state(&dir),
        Some(CloneState {
            record: record(Some("Frozen about"), Some(42)),
            linked: true,
            base: head,
            depth: None,
            pinned: false,
            snapshot_subject: None,
            snapshot_at: None,
        })
    );
    let remotes = crate::git::list_remotes(&dir).expect("remotes");
    assert!(
        remotes
            .iter()
            .any(|r| r.name == "origin" && r.url == "https://github.com/acme/app.git"),
        "Restore Link restores origin to the source URL"
    );

    detach_clone_source(&dir).expect("detach again");
    write(&dir, "user.txt", "user work\n");
    let repo = git2::Repository::open(&dir).expect("repo");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("user.txt")).expect("add");
    index.write().expect("write");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = repo.signature().expect("sig");
    let parent_commit = repo.head().expect("head").peel_to_commit().expect("parent");
    repo.commit(
        Some("HEAD"),
        &sig,
        &sig,
        "feat: local commit",
        &tree,
        &[&parent_commit],
    )
    .expect("user commit");
    assert_ne!(repo.head().expect("head").target(), head);
}

#[test]
fn restore_link_keeps_pin_and_depth() {
    let (src, _head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_pinned_clone(&dir, &record(Some("About"), Some(1)), Some(5)).expect("pin");
    let before = read_clone_state(&dir).expect("before");
    assert!(before.pinned);
    assert_eq!(before.depth, Some(5));
    detach_clone_source(&dir).expect("detach");
    let detached = read_clone_state(&dir).expect("detached");
    assert!(!detached.linked);
    assert!(detached.pinned);
    assert_eq!(detached.depth, Some(5));
    assert_eq!(detached.base, before.base);
    assert_eq!(detached.snapshot_subject, before.snapshot_subject);
    assert_eq!(detached.snapshot_at, before.snapshot_at);
    restore_clone_source(&dir).expect("restore");
    let after = read_clone_state(&dir).expect("after");
    assert!(after.linked);
    assert!(after.pinned);
    assert_eq!(after.depth, Some(5));
    assert_eq!(after.base, before.base);
    assert_eq!(after.snapshot_subject, before.snapshot_subject);
    assert_eq!(after.snapshot_at, before.snapshot_at);
}

fn with_extra(extra: serde_json::Value) -> String {
    let mut value: serde_json::Value =
        serde_json::from_str(&record(Some("About"), Some(1)).body()).expect("record");
    let object = value.as_object_mut().expect("object");
    for (key, field) in extra.as_object().expect("extra") {
        object.insert(key.clone(), field.clone());
    }
    serde_json::to_string(&value).expect("body")
}

#[test]
fn missing_depth_stays_a_full_history_and_round_trips() {
    let (src, head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(Some("About"), Some(1))).unwrap();
    let state = read_clone_state(&dir).expect("state");
    assert_eq!(state.depth, None, "a new record has no depth yet");
    assert!(!state.pinned);
    assert_eq!(state.snapshot_subject, None);
    assert_eq!(state.snapshot_at, None);
    write_private_state(&dir, &state).unwrap();
    let again = read_clone_state(&dir).expect("reread");
    assert_eq!(again, state);
    assert_eq!(again.base, Some(head));
    let parsed = CloneRecord::parse_state(&record(Some("About"), Some(1)).body()).expect("parse");
    assert_eq!(parsed.depth, None);
    assert!(!parsed.pinned);
}

#[test]
fn depth_and_pin_round_trip_in_the_private_file() {
    let (src, head) = source(&[]);
    let parent = clone_of(src.path(), true);
    let dir = workdir(&parent);
    record_clone(&dir, &record(Some("About"), Some(1))).unwrap();
    let mut state = read_clone_state(&dir).expect("state");
    state.base = Some(head);
    state.depth = Some(0);
    state.pinned = true;
    state.snapshot_subject = Some("Freeze the grid".into());
    state.snapshot_at = Some("2026-12-26T15:04:05Z".into());
    write_private_state(&dir, &state).unwrap();
    assert_eq!(read_clone_state(&dir).expect("depth 0"), state);

    state.depth = Some(20);
    state.pinned = false;
    state.snapshot_subject = None;
    state.snapshot_at = Some("2026-12-26T15:04:05.5+00:00".into());
    write_private_state(&dir, &state).unwrap();
    let stored = read_clone_state(&dir).expect("depth 20");
    assert_eq!(stored.depth, Some(20));
    assert!(!stored.pinned);
    assert_eq!(stored.snapshot_subject, None);
    assert_eq!(
        stored.snapshot_at.as_deref(),
        Some("2026-12-26T15:04:05.5+00:00")
    );
}

#[test]
fn malformed_depth_pin_or_snapshot_time_refuses_the_record() {
    let base = record(Some("About"), Some(1)).body();
    assert!(CloneRecord::parse_state(&base).is_some());
    for extra in [
        serde_json::json!({"depth": -1}),
        serde_json::json!({"depth": "0"}),
        serde_json::json!({"depth": 1.5}),
        serde_json::json!({"pinned": "yes"}),
        serde_json::json!({"snapshot_subject": ""}),
        serde_json::json!({"snapshot_subject": "two\nlines"}),
        serde_json::json!({"snapshot_subject": 1}),
        serde_json::json!({"snapshot_at": "yesterday"}),
        serde_json::json!({"snapshot_at": "2026-13-01T00:00:00Z"}),
        serde_json::json!({"snapshot_at": 1}),
    ] {
        assert!(
            CloneRecord::parse_state(&with_extra(extra)).is_none(),
            "a malformed snapshot field must refuse the record"
        );
    }
    let kept = with_extra(serde_json::json!({
        "depth": 0,
        "pinned": true,
        "snapshot_subject": "Freeze the grid",
        "snapshot_at": "2026-12-26T15:04:05Z"
    }));
    let parsed = CloneRecord::parse_state(&kept).expect("valid snapshot fields");
    assert_eq!(parsed.depth, Some(0));
    assert!(parsed.pinned);
    assert_eq!(parsed.snapshot_subject.as_deref(), Some("Freeze the grid"));
    assert_eq!(parsed.snapshot_at.as_deref(), Some("2026-12-26T15:04:05Z"));
}
