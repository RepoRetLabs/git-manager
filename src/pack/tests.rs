use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

#[cfg(unix)]
use std::os::unix::fs::symlink;

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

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
    assert_no_zip_symlinks(path);
    let file = fs::File::open(path).expect("open zip");
    let mut archive = ZipArchive::new(file).expect("zip");
    let mut rows = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).expect("entry");
        rows.push((
            entry.name().expect("entry name").to_string(),
            entry.compression(),
        ));
    }
    Names { rows }
}

fn assert_no_zip_symlinks(path: &Path) {
    let file = fs::File::open(path).expect("open zip");
    let mut archive = ZipArchive::new(file).expect("zip");
    for index in 0..archive.len() {
        let entry = archive.by_index(index).expect("entry");
        let mode = entry.unix_mode().unwrap_or(0);
        let name = entry.name().expect("entry name");
        assert_ne!(mode & 0o170000, 0o120000, "symlink entry {name}");
    }
}

fn entry_bytes(path: &Path, name: &str) -> Vec<u8> {
    let file = fs::File::open(path).expect("open");
    let mut archive = ZipArchive::new(file).expect("zip");
    let mut entry = archive.by_name(name).expect(name);
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).expect("read");
    buf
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
        let name = entry.name().expect("entry name");
        if name.contains("undo.json") || name.contains("oauth") {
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
fn pockets_pack_for_an_owned_repo_and_a_clone_with_tracking_off_or_on() {
    let tmp = tempfile::tempdir().expect("temp");
    let owned = tmp.path().join("owned");
    fs::create_dir(&owned).expect("owned");
    let repo = init_repo(&owned);
    commit_file(&repo, "keep.txt", "kept\n");
    drop(repo);
    write_pockets(&owned);
    let owned_zip = tmp.path().join("owned.zip");
    stage_worktree(&owned, &owned_zip)
        .expect("owned")
        .publish()
        .expect("publish owned");
    assert_pockets(&owned_zip);

    crate::worktree::mgr_track::flip(&owned).expect("tracking");
    let owned_on = tmp.path().join("owned-on.zip");
    stage_worktree(&owned, &owned_on)
        .expect("owned on")
        .publish()
        .expect("publish owned on");
    assert_pockets(&owned_on);

    let origin = tmp.path().join("origin");
    fs::create_dir(&origin).expect("origin");
    let origin_repo = init_repo(&origin);
    commit_file(&origin_repo, "keep.txt", "kept\n");
    drop(origin_repo);
    let cloned = tmp.path().join("cloned");
    let url = format!("file://{}", origin.canonicalize().expect("canon").display());
    git2::Repository::clone(&url, &cloned).expect("clone");
    write_pockets(&cloned);
    let clone_zip = tmp.path().join("clone.zip");
    stage_archive(&cloned, &clone_zip)
        .expect("clone archive")
        .publish()
        .expect("publish clone");
    assert_pockets(&clone_zip);
    let manifest = crate::pack::manifest::read_manifest(&clone_zip).expect("manifest");
    assert!(!manifest.tracking);
    crate::worktree::mgr_track::flip(&cloned).expect("clone tracking");
    let clone_on = tmp.path().join("clone-on.zip");
    stage_archive(&cloned, &clone_on)
        .expect("clone on")
        .publish()
        .expect("publish clone on");
    assert_pockets(&clone_on);
    let manifest = crate::pack::manifest::read_manifest(&clone_on).expect("manifest on");
    assert!(manifest.tracking);
}

fn write_pockets(root: &Path) {
    let mgr = root.join(mgr::GIT_MGR_DIR);
    fs::create_dir_all(mgr.join("data")).expect("data");
    fs::write(mgr.join("data").join("icon.svg"), b"<svg/>").expect("icon");
    fs::create_dir_all(mgr.join("keep").join("nested")).expect("keep");
    fs::write(
        mgr.join("keep").join("nested").join("note.txt"),
        b"keep-note",
    )
    .expect("note");
    fs::create_dir_all(mgr.join("resource")).expect("resource");
    fs::write(mgr.join("resource").join("sheet.txt"), b"resource-sheet").expect("sheet");
    fs::write(mgr.join("README.md"), b"index\n").expect("readme");
    fs::create_dir_all(mgr.join("github")).expect("github");
    fs::write(mgr.join("github").join("repos.json"), b"SECRET_CACHE").expect("cache");
    fs::create_dir_all(mgr.join("worklist")).expect("worklist");
    fs::write(mgr.join("worklist").join("pins.json"), b"pins").expect("pins");
    fs::create_dir_all(mgr.join("log")).expect("log");
    fs::write(mgr.join("log").join("fail.txt"), b"log").expect("log file");
    fs::write(mgr.join("library.json"), b"lib").expect("library");
    fs::write(mgr.join("archive-auto.json"), b"auto").expect("auto");
    fs::write(mgr.join("junk.txt"), b"junk").expect("junk");
    // Present on disk, and not a valid switch, so tracking stays off.
    // The file itself must still stay out of the zip.
    fs::write(mgr.join("track.json"), b"not-json").expect("track");
}

fn assert_pockets(dest: &Path) {
    let names = read_zip(dest);
    assert!(names.has(".git-mgr/data/icon.svg"));
    assert!(names.has(".git-mgr/keep/nested/note.txt"));
    assert!(names.has(".git-mgr/resource/sheet.txt"));
    assert!(names.has(".git-mgr/README.md"));
    assert!(!names.has(".git-mgr/github/repos.json"));
    assert!(!names.has(".git-mgr/worklist/pins.json"));
    assert!(!names.has(".git-mgr/log/fail.txt"));
    assert!(!names.has(".git-mgr/library.json"));
    assert!(!names.has(".git-mgr/archive-auto.json"));
    assert!(!names.has(".git-mgr/junk.txt"));
    assert!(!names.has(".git-mgr/track.json"));
    assert_eq!(
        entry_bytes(dest, ".git-mgr/keep/nested/note.txt"),
        b"keep-note"
    );
    assert!(!secret_in_zip(dest, "SECRET_CACHE"));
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

#[test]
fn export_dialog_name_and_action_gate() {
    assert_eq!(
        export_archive_name(Path::new("/tmp/git-manager")),
        "git-manager.zip"
    );
    assert_eq!(export_archive_name(Path::new("/tmp/repo.zip")), "repo.zip");
    assert_eq!(
        export_dest_path(Path::new("/tmp/out")),
        PathBuf::from("/tmp/out.zip")
    );
    assert_eq!(
        export_dest_path(Path::new("/tmp/out.ZIP")),
        PathBuf::from("/tmp/out.ZIP")
    );
    assert!(export_action_enabled(true, false));
    assert!(!export_action_enabled(false, false));
    assert!(!export_action_enabled(true, true));
    assert!(matches!(
        export_source(Path::new("/tmp/git-manager")),
        ExportSource::Worktree(_)
    ));
}

#[test]
fn size_gate_threshold_and_three_choices() {
    assert_eq!(gate::ZIP_SIZE_GATE_BYTES, 24_900_000);
    assert!(!zip_exceeds_size_gate(gate::ZIP_SIZE_GATE_BYTES));
    assert!(zip_exceeds_size_gate(gate::ZIP_SIZE_GATE_BYTES + 1));
    assert_eq!(gate::SIZE_GATE_RESPONSES.len(), 3);
    assert_eq!(
        gate::size_gate_choice("cancel"),
        Some(gate::SizeGateChoice::Cancel)
    );
    assert_eq!(
        gate::size_gate_choice("save"),
        Some(gate::SizeGateChoice::SaveAnyway)
    );
    assert_eq!(
        gate::size_gate_choice("without-git"),
        Some(gate::SizeGateChoice::WithoutGit)
    );
    assert!(gate::size_gate_choice("nope").is_none());
    assert_eq!(
        gate::finish_for_gate(
            gate::ZIP_SIZE_GATE_BYTES + 1,
            Some(gate::SizeGateChoice::Cancel)
        ),
        gate::OversizeFinish::Discard
    );
    assert_eq!(
        gate::finish_for_gate(
            gate::ZIP_SIZE_GATE_BYTES + 1,
            Some(gate::SizeGateChoice::SaveAnyway)
        ),
        gate::OversizeFinish::Publish
    );
    assert_eq!(
        gate::finish_for_gate(
            gate::ZIP_SIZE_GATE_BYTES + 1,
            Some(gate::SizeGateChoice::WithoutGit)
        ),
        gate::OversizeFinish::RepackWithoutGit
    );
    assert_eq!(
        gate::finish_for_gate(
            gate::ZIP_SIZE_GATE_BYTES,
            Some(gate::SizeGateChoice::Cancel)
        ),
        gate::OversizeFinish::Publish
    );
    let (tmp, dest) = fixture();
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    let repack = gate::apply_gate(staged, None, || unreachable!("under the gate")).expect("apply");
    assert!(repack.is_none());
    assert!(dest.is_file());
    let _ = fs::remove_file(&dest);
}

#[test]
fn without_git_omits_git_and_keeps_data() {
    let (tmp, dest) = fixture();
    let staged = stage_worktree_scope(tmp.path(), &dest, PackScope::WithoutGit).expect("stage");
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    let icon = format!("{}/{}", mgr::GIT_MGR_DIR, data::REPO_ICON_REL);
    assert!(names.has(&icon));
    assert!(names.has("keep.txt"));
    assert!(!names
        .rows
        .iter()
        .any(|(name, _)| name == ".git" || name.starts_with(".git/")));
}

fn sample_archive(path: &Path) {
    let file = fs::File::create(path).expect("create");
    let mut writer = ZipWriter::new(file);
    let deflate = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    writer.start_file(".git/HEAD", deflate).expect("head");
    writer
        .write_all(b"ref: refs/heads/main\nref: refs/heads/main\n")
        .expect("head bytes");
    writer
        .start_file(".git-mgr/data/icon.svg", stored)
        .expect("icon");
    writer.write_all(b"<svg/>").expect("icon bytes");
    writer.start_file("README.md", deflate).expect("readme");
    writer
        .write_all(b"readme readme readme readme readme\n")
        .expect("readme bytes");
    writer.finish().expect("finish");
}

fn entry_facts(path: &Path, name: &str) -> (CompressionMethod, u64, u32) {
    let file = fs::File::open(path).expect("open");
    let mut archive = ZipArchive::new(file).expect("zip");
    let entry = archive.by_name(name).expect(name);
    (entry.compression(), entry.compressed_size(), entry.crc32())
}

#[test]
fn closed_full_export_matches_bytes() {
    let tmp = tempfile::tempdir().expect("temp");
    let src = tmp.path().join("src.zip");
    sample_archive(&src);
    let dest = tmp.path().join("out.zip");
    let staged = stage_closed_archive(&src, &dest, PackScope::Full).expect("copy");
    staged.publish().expect("publish");
    assert_eq!(fs::read(&src).expect("src"), fs::read(&dest).expect("dest"));
    assert_no_zip_symlinks(&dest);
}

#[test]
fn export_toast_counts_skipped_links_without_paths() {
    assert_eq!(
        export_success_toast(Path::new("/tmp/repo.zip"), 0),
        "Exported repo.zip."
    );
    assert_eq!(
        export_success_toast(Path::new("/tmp/repo.zip"), 1),
        "Exported repo.zip. 1 link skipped."
    );
    assert_eq!(
        export_success_toast(Path::new("/tmp/repo.zip"), 3),
        "Exported repo.zip. 3 links skipped."
    );
    assert!(!export_success_toast(Path::new("/tmp/repo.zip"), 2).contains('/'));
}

#[cfg(unix)]
#[test]
fn file_symlink_is_stored_as_target_bytes() {
    let (tmp, dest) = fixture();
    symlink("keep.txt", tmp.path().join("alias.txt")).expect("link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert!(staged.skipped_links().is_empty());
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(names.has("alias.txt"));
    assert_eq!(entry_bytes(&dest, "alias.txt"), b"kept\n");
}

#[cfg(unix)]
#[test]
fn dir_symlink_copies_contents_and_stops_on_a_loop() {
    let (tmp, dest) = fixture();
    let real = tmp.path().join("real");
    fs::create_dir(&real).expect("real");
    fs::write(real.join("a.txt"), b"alpha").expect("a");
    symlink(".", real.join("loop")).expect("cycle");
    symlink("real", tmp.path().join("link")).expect("dir link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    let skipped = staged.skipped_links().to_vec();
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(names.has("link/a.txt"));
    assert_eq!(entry_bytes(&dest, "link/a.txt"), b"alpha");
    assert!(!names
        .rows
        .iter()
        .any(|(name, _)| name.contains("loop/loop/loop")));
    assert_eq!(
        skipped,
        vec!["link/loop".to_string(), "real/loop/loop".to_string()]
    );
}

#[cfg(unix)]
#[test]
fn symlink_outside_the_worktree_is_skipped() {
    let (tmp, dest) = fixture();
    let outside = tempfile::tempdir().expect("outside");
    fs::write(outside.path().join("secret.txt"), b"nope").expect("secret");
    symlink(
        outside.path().join("secret.txt"),
        tmp.path().join("leak.txt"),
    )
    .expect("leak");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert_eq!(staged.skipped_links(), &["leak.txt".to_string()]);
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names.has("leak.txt"));
    assert!(!secret_in_zip(&dest, "nope"));
}

#[cfg(unix)]
#[test]
fn broken_symlink_is_skipped() {
    let (tmp, dest) = fixture();
    symlink("missing-target", tmp.path().join("broken.txt")).expect("broken");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert_eq!(staged.skipped_links(), &["broken.txt".to_string()]);
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names.has("broken.txt"));
}

#[cfg(unix)]
#[test]
fn symlink_to_git_config_is_skipped() {
    let (tmp, dest) = fixture();
    let config = tmp.path().join(".git").join("config");
    let mut raw = fs::read_to_string(&config).expect("read config");
    raw.push_str("\n# LEAKED_CONFIG_MARKER\n");
    fs::write(&config, raw).expect("mark config");
    symlink(&config, tmp.path().join("see-config")).expect("link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert_eq!(staged.skipped_links(), &["see-config".to_string()]);
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names.has("see-config"));
    assert!(!secret_in_zip(&dest, "LEAKED_CONFIG_MARKER"));
}

#[cfg(unix)]
#[test]
fn symlink_to_git_mgr_cache_is_skipped() {
    let (tmp, dest) = fixture();
    let cache = tmp
        .path()
        .join(mgr::GIT_MGR_DIR)
        .join("github")
        .join("repos.json");
    fs::create_dir_all(cache.parent().expect("github")).expect("dir");
    fs::write(&cache, b"CACHE_MARKER\n").expect("cache");
    symlink(&cache, tmp.path().join("see-cache")).expect("link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert_eq!(staged.skipped_links(), &["see-cache".to_string()]);
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names.has("see-cache"));
    assert!(!secret_in_zip(&dest, "CACHE_MARKER"));
}

#[cfg(unix)]
#[test]
fn symlink_to_ignored_file_is_skipped() {
    let (tmp, dest) = fixture();
    symlink("ignored.txt", tmp.path().join("see-ignored")).expect("link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert_eq!(staged.skipped_links(), &["see-ignored".to_string()]);
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names.has("see-ignored"));
    assert!(!names.has("ignored.txt"));
}

#[cfg(unix)]
#[test]
fn dir_symlink_omits_an_ignored_file() {
    let (tmp, dest) = fixture();
    let src = tmp.path().join("bunch-src");
    fs::create_dir(&src).expect("dir");
    fs::write(src.join("keep.txt"), b"yes").expect("keep");
    fs::write(src.join("noise.txt"), b"NOISE_MARKER").expect("noise");
    let ignore = tmp.path().join(".gitignore");
    let mut rules = fs::read_to_string(&ignore).expect("gitignore");
    rules.push_str("noise.txt\n");
    fs::write(&ignore, rules).expect("write ignore");
    symlink("bunch-src", tmp.path().join("bunch")).expect("link");
    let staged = stage_worktree(tmp.path(), &dest).expect("stage");
    assert!(staged
        .skipped_links()
        .contains(&"bunch/noise.txt".to_string()));
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(names.has("bunch/keep.txt"));
    assert_eq!(entry_bytes(&dest, "bunch/keep.txt"), b"yes");
    assert!(!names.has("bunch/noise.txt"));
    assert!(!secret_in_zip(&dest, "NOISE_MARKER"));
}

#[test]
fn closed_without_git_keeps_compression() {
    let tmp = tempfile::tempdir().expect("temp");
    let src = tmp.path().join("src.zip");
    sample_archive(&src);
    let dest = tmp.path().join("out.zip");
    let staged = stage_closed_archive(&src, &dest, PackScope::WithoutGit).expect("filter");
    staged.publish().expect("publish");
    let names = read_zip(&dest);
    assert!(!names
        .rows
        .iter()
        .any(|(name, _)| closed::closed_entry_is_git(name)));
    assert!(names.has(".git-mgr/data/icon.svg"));
    assert!(names.has("README.md"));
    assert_eq!(
        entry_facts(&src, "README.md"),
        entry_facts(&dest, "README.md")
    );
    assert_eq!(
        entry_facts(&src, ".git-mgr/data/icon.svg"),
        entry_facts(&dest, ".git-mgr/data/icon.svg")
    );
}
