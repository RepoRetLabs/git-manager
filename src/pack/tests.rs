use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};

use zip::CompressionMethod;
use zip::ZipArchive;

use super::*;
use crate::worktree::data;
use crate::worktree::mgr;

fn init_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Test").expect("name");
    config
        .set_str("user.email", "test@example.com")
        .expect("email");
    drop(config);
    repo
}

fn commit_file(repo: &git2::Repository, rel: &str, body: &str) {
    let workdir = repo.workdir().expect("workdir");
    let path = workdir.join(rel);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).expect("parent");
    }
    fs::write(&path, body).expect("write");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new(rel)).expect("add");
    index.write().expect("index write");
    let tree_id = index.write_tree().expect("tree");
    let tree = repo.find_tree(tree_id).expect("find tree");
    let sig = git2::Signature::new(
        "Test",
        "test@example.com",
        &git2::Time::new(1_700_000_000, 0),
    )
    .expect("sig");
    let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
    let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
    repo.commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &parents)
        .expect("commit");
}

struct Names {
    rows: Vec<(String, CompressionMethod)>,
}

fn read_zip(path: &Path) -> Names {
    let file = fs::File::open(path).expect("open zip");
    let mut archive = ZipArchive::new(file).expect("zip");
    let mut rows = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).expect("entry");
        rows.push((entry.name().to_string(), entry.compression()));
    }
    Names { rows }
}

impl Names {
    fn has(&self, name: &str) -> bool {
        self.rows.iter().any(|(entry, _)| entry == name)
    }

    fn method(&self, name: &str) -> CompressionMethod {
        self.rows
            .iter()
            .find(|(entry, _)| entry == name)
            .expect(name)
            .1
    }
}

fn secret_in_zip(path: &Path, needle: &str) -> bool {
    let file = fs::File::open(path).expect("open zip");
    let mut archive = ZipArchive::new(file).expect("zip");
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).expect("entry");
        if entry.name().contains("undo.json") || entry.name().contains("oauth") {
            return true;
        }
        let mut buf = Vec::new();
        entry.read_to_end(&mut buf).expect("read");
        if String::from_utf8_lossy(&buf).contains(needle) {
            return true;
        }
    }
    false
}

fn fixture() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    commit_file(&repo, "keep.txt", "kept\n");
    fs::write(tmp.path().join(".gitignore"), "ignored.txt\n").expect("gitignore");
    fs::write(tmp.path().join("ignored.txt"), "gho_testsecretvalue\n").expect("ignored");
    fs::write(tmp.path().join("extra.txt"), "extra\n").expect("extra");
    let info = tmp.path().join(".git").join("info");
    fs::create_dir_all(&info).expect("info");
    fs::write(info.join("exclude"), ".git-mgr/\n").expect("exclude");
    let data = tmp.path().join(mgr::GIT_MGR_DIR).join("data");
    fs::create_dir_all(&data).expect("data");
    fs::write(
        data.join("icon.svg"),
        "<svg xmlns=\"http://www.w3.org/2000/svg\"/>",
    )
    .expect("icon");
    fs::write(data.join("about.json"), "{\"version\":1}\n").expect("about");
    fs::write(data.join("README.md"), "readme\n").expect("readme");
    let github = tmp.path().join(mgr::GIT_MGR_DIR).join("github");
    fs::create_dir_all(&github).expect("github");
    fs::write(github.join("oauth-token.json"), "gho_testsecretvalue\n").expect("token");
    let worklist = tmp.path().join(mgr::GIT_MGR_DIR).join("worklist");
    fs::create_dir_all(&worklist).expect("worklist");
    fs::write(worklist.join("undo.json"), "gho_testsecretvalue\n").expect("undo");
    fs::create_dir_all(tmp.path().join(".git").join("hooks")).expect("hooks");
    fs::write(
        tmp.path().join(".git").join("hooks").join("pre-commit"),
        "#!/bin/sh\n",
    )
    .expect("hook");
    fs::create_dir_all(tmp.path().join(".git").join("logs")).expect("logs");
    fs::write(
        tmp.path().join(".git").join("logs").join("HEAD"),
        "ref log\n",
    )
    .expect("log");
    let mut config = repo.config().expect("config");
    config
        .set_str("credential.helper", "store")
        .expect("helper");
    config
        .set_str(
            "http.extraheader",
            "Authorization: Bearer gho_testsecretvalue",
        )
        .expect("header");
    config
        .set_str(
            "remote.origin.url",
            "https://x-access-token:gho_testsecretvalue@github.com/a/b.git",
        )
        .expect("url");
    config
        .set_str("remote.origin.fetch", "+refs/heads/*:refs/remotes/origin/*")
        .expect("fetch");
    drop(config);
    drop(repo);
    let dest = tmp.path().join("out.zip");
    (tmp, dest)
}

#[test]
fn forced_data_is_stored_first_even_when_excluded() {
    let (tmp, dest) = fixture();
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    let icon = format!("{}/{}", mgr::GIT_MGR_DIR, data::REPO_ICON_REL);
    let about = format!("{}/{}", mgr::GIT_MGR_DIR, data::LOCAL_ABOUT_REL);
    let readme = format!("{}/{}", mgr::GIT_MGR_DIR, data::REPO_ICON_README_REL);
    assert!(names.has(&icon));
    assert!(names.has(&about));
    assert!(names.has(&readme));
    assert_eq!(names.method(&icon), CompressionMethod::Stored);
    assert_eq!(names.method(&about), CompressionMethod::Stored);
    assert_eq!(names.method(&readme), CompressionMethod::Stored);
    let data_end = names
        .rows
        .iter()
        .position(|(name, _)| {
            !name.starts_with(&format!("{}/{}/", mgr::GIT_MGR_DIR, mgr::GIT_MGR_DATA))
        })
        .unwrap_or(names.rows.len());
    assert!(data_end >= 3);
    assert!(names.rows[..data_end].iter().all(|(name, method)| {
        name.starts_with(&format!("{}/{}/", mgr::GIT_MGR_DIR, mgr::GIT_MGR_DATA))
            && *method == CompressionMethod::Stored
    }));
    assert!(names.has("keep.txt"));
    assert!(names.has("extra.txt"));
    assert!(!names.has("ignored.txt"));
}

#[test]
fn sanitized_git_omits_hooks_logs_and_tokens() {
    let (tmp, dest) = fixture();
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(names.has(".git/HEAD"));
    assert!(names.has(".git/config"));
    assert!(names.has(".git/index"));
    assert!(names
        .rows
        .iter()
        .any(|(name, _)| name.starts_with(".git/objects/") && !name.contains("/info/")));
    assert!(!names
        .rows
        .iter()
        .any(|(name, _)| name.starts_with(".git/hooks") || name.starts_with(".git/logs")));
    assert!(!secret_in_zip(&dest, "gho_testsecretvalue"));
    let file = fs::File::open(&dest).expect("zip");
    let mut archive = ZipArchive::new(file).expect("archive");
    let mut config = archive.by_name(".git/config").expect("config");
    let mut text = String::new();
    config.read_to_string(&mut text).expect("read config");
    assert!(text.contains("https://github.com/a/b.git"));
    assert!(text.contains("repositoryformatversion"));
    assert!(!text.contains("helper"));
    assert!(!text.contains("Bearer"));
    assert!(!text.contains("gho_"));
}

#[test]
fn off_thread_pack_publishes() {
    let (tmp, dest) = fixture();
    let workdir = tmp.path().to_path_buf();
    let handle = stage_worktree_off_thread(workdir, dest.clone());
    let staged = handle.join().expect("thread").expect("stage");
    assert!(staged.bytes() > 0);
    assert_eq!(staged.dest(), dest);
    staged.discard();
    assert!(!dest.exists());
    let staged = stage_worktree(tmp.path(), &dest).expect("stage again");
    staged.publish().expect("publish");
    assert!(dest.is_file());
}

#[test]
fn failure_before_rename_leaves_no_final_zip() {
    let (tmp, _) = fixture();
    let missing = tmp.path().join("missing-dir").join("out.zip");
    let err = stage_worktree(tmp.path(), &missing).expect_err("missing parent");
    assert!(!missing.exists());
    assert!(err.to_string().contains("export"));

    let dest = tmp.path().join("sibling").join("out.zip");
    fs::create_dir_all(dest.parent().expect("parent")).expect("dir");
    let err = stage_worktree_plan(
        tmp.path(),
        &dest,
        StagePlan {
            fail_before_publish: true,
        },
    )
    .expect_err("fail");
    assert!(matches!(err, PackError::FailedBeforePublish));
    assert!(!dest.exists());
    let leftover = fs::read_dir(dest.parent().expect("parent")).expect("list");
    assert!(leftover
        .flatten()
        .all(|entry| { !entry.file_name().to_string_lossy().contains("partial") }));
}
