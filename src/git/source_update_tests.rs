use super::*;
use crate::github::{AnonResponse, AnonymousLookup, GitHubError, GithubRepoRef};
use std::fs;

struct Lookup(Oid);
impl AnonymousLookup for Lookup {
    fn get_anonymous(&self, _: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status: 200,
            rate_limit_remaining: Some(10),
            body: serde_json::json!({"ref":"refs/heads/main","object":{"type":"commit","sha":self.0.to_string()}}).to_string(),
        })
    }
    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

struct RateLimitedLookup;

impl AnonymousLookup for RateLimitedLookup {
    fn get_anonymous(&self, _: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status: 403,
            rate_limit_remaining: Some(0),
            body: "{}".into(),
        })
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

fn commit(repo: &Repository, message: &str) -> Oid {
    let mut index = repo.index().unwrap();
    index
        .add_all(["*"], git2::IndexAddOption::DEFAULT, None)
        .unwrap();
    index.write().unwrap();
    let tree = repo.find_tree(index.write_tree().unwrap()).unwrap();
    let parent = repo.head().ok().and_then(|h| h.peel_to_commit().ok());
    let parents = parent.iter().collect::<Vec<_>>();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
        .unwrap()
}

fn fixture() -> (tempfile::TempDir, Repository, Oid) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    fs::write(dir.path().join("shared"), b"original\n").unwrap();
    fs::write(
        dir.path().join("removed-upstream"),
        b"keep old source file\n",
    )
    .unwrap();
    commit(&repo, "base");
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    let mut builder = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    builder
        .insert("shared", repo.blob(b"source\n").unwrap(), 0o100644)
        .unwrap();
    builder.remove("removed-upstream").unwrap();
    builder
        .insert("added", repo.blob(b"added\n").unwrap(), 0o100644)
        .unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    let target = repo
        .commit(None, &sig, &sig, "upstream", &tree, &[&parent])
        .unwrap();
    repo.remote("origin", "https://github.com/acme/app.git")
        .unwrap();
    repo.reference("refs/remotes/origin/main", target, false, "test")
        .unwrap();
    repo.find_branch("main", git2::BranchType::Local)
        .unwrap()
        .set_upstream(Some("origin/main"))
        .unwrap();
    clone_record::record_clone(
        dir.path(),
        &clone_record::CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: None,
            stars: None,
        },
    )
    .unwrap();
    drop(tree);
    drop(builder);
    drop(parent);
    (dir, repo, target)
}

#[test]
fn source_update_preserves_local_only_and_all_versions() {
    let (dir, repo, target) = fixture();
    fs::write(dir.path().join("local-commit"), b"keep local commit file\n").unwrap();
    let original = commit(&repo, "arbitrary user commit");
    fs::write(dir.path().join("shared"), b"staged\n").unwrap();
    let mut index = repo.index().unwrap();
    index.add_path(Path::new("shared")).unwrap();
    index.write().unwrap();
    fs::write(dir.path().join("shared"), b"unstaged\n").unwrap();
    fs::write(dir.path().join("untracked"), b"keep untracked\n").unwrap();
    let observation = FetchObservation::for_test(&repo, "origin", target);
    let plan = preview_source_update(dir.path(), &observation)
        .unwrap()
        .unwrap();
    let applied = apply_source_update(&plan, &Lookup(target));
    assert!(
        applied.is_ok(),
        "confirmed source replacement must succeed: {applied:?}"
    );
    let backup = applied.unwrap();
    assert_eq!(repo.head().unwrap().target(), Some(target));
    assert_eq!(fs::read(dir.path().join("shared")).unwrap(), b"source\n");
    assert_eq!(
        fs::read(dir.path().join("local-commit")).unwrap(),
        b"keep local commit file\n"
    );
    assert_eq!(
        fs::read(dir.path().join("removed-upstream")).unwrap(),
        b"keep old source file\n"
    );
    assert_eq!(
        fs::read(dir.path().join("untracked")).unwrap(),
        b"keep untracked\n"
    );
    let mut index = repo.index().unwrap();
    index.read(true).unwrap();
    assert!(index.get_path(Path::new("local-commit"), 0).is_none());
    assert_eq!(
        index.write_tree().unwrap(),
        repo.find_commit(target).unwrap().tree_id()
    );
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(backup.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        repo.find_reference(manifest["backup_ref"].as_str().unwrap())
            .unwrap()
            .target(),
        Some(original)
    );
    assert_eq!(fs::read(backup.join("disk/shared")).unwrap(), b"unstaged\n");
    assert_eq!(fs::read(backup.join("staged/shared")).unwrap(), b"staged\n");
    assert!(
        clone_record::read_clone_state_checked(dir.path())
            .unwrap()
            .unwrap()
            .linked
    );
    assert!(super::super::commit_index(dir.path(), "must refuse").is_err());
    assert!(preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target)
    )
    .unwrap()
    .is_none());
}

#[test]
fn source_update_apply_rate_limit_preserves_checkout() {
    let (dir, repo, target) = fixture();
    fs::write(dir.path().join("shared"), b"local edit\n").unwrap();
    let original = repo.head().unwrap().target();
    let index = fs::read(repo.path().join("index")).unwrap();
    let state = fs::read(repo.path().join(clone_record::PRIVATE_CLONE_REL)).unwrap();
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    let error = apply_source_update(&plan, &RateLimitedLookup).unwrap_err();
    assert!(
        error.contains("rate limit"),
        "the before-apply source check must explain rate limiting, got {error}"
    );
    assert_eq!(repo.head().unwrap().target(), original);
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(dir.path().join("shared")).unwrap(),
        b"local edit\n"
    );
    assert_eq!(
        fs::read(repo.path().join(clone_record::PRIVATE_CLONE_REL)).unwrap(),
        state
    );
    assert!(!dir.path().join("added").exists());
    assert!(super::super::repair_pending_message(&repo)
        .unwrap()
        .is_none());
    assert!(!fs::read_dir(repo.path().join("git-manager"))
        .unwrap()
        .any(|entry| entry
            .unwrap()
            .file_name()
            .to_string_lossy()
            .starts_with("source-backup-")));
}

#[test]
fn source_update_baseline_failure_retains_pending_and_foreign_temp() {
    let (dir, repo, target) = fixture();
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    let clone_path = repo.path().join(clone_record::PRIVATE_CLONE_REL);
    let before = fs::read(&clone_path).unwrap();
    let temp = repo.path().join("git-manager/.clone.json.tmp");
    fs::write(&temp, b"another writer").unwrap();
    let result = apply_source_update(&plan, &Lookup(target));
    assert!(result.is_err());
    assert_eq!(
        repo.head().unwrap().target(),
        Some(target),
        "failure reports a partially applied update"
    );
    assert_eq!(fs::read(clone_path).unwrap(), before);
    assert_eq!(fs::read(temp).unwrap(), b"another writer");
    assert!(super::super::repair_pending_message(&repo)
        .unwrap()
        .is_some());
}

#[test]
fn source_update_preserves_overwritten_versions_at_same_tip() {
    let (dir, repo, target) = fixture();
    let first = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    apply_source_update(&first, &Lookup(target)).unwrap();
    fs::write(
        dir.path().join("shared"),
        b"local edit without new upstream\n",
    )
    .unwrap();
    let observation = FetchObservation::for_test(&repo, "origin", target);
    let plan = preview_source_update(dir.path(), &observation)
        .unwrap()
        .unwrap();
    assert_eq!(plan.original, plan.target);
    let backup = apply_source_update(&plan, &Lookup(target)).unwrap();
    assert_eq!(fs::read(dir.path().join("shared")).unwrap(), b"source\n");
    assert_eq!(
        fs::read(backup.join("disk/shared")).unwrap(),
        b"local edit without new upstream\n"
    );
}

#[test]
fn source_update_refuses_stale_or_colliding_paths() {
    let (dir, repo, target) = fixture();
    let observation = FetchObservation::for_test(&repo, "origin", target);
    let plan = preview_source_update(dir.path(), &observation)
        .unwrap()
        .unwrap();
    fs::write(dir.path().join("shared"), b"new edit after preview\n").unwrap();
    assert!(apply_source_update(&plan, &Lookup(target)).is_err());
    assert_eq!(
        fs::read(dir.path().join("shared")).unwrap(),
        b"new edit after preview\n"
    );
    assert_eq!(repo.head().unwrap().target(), Some(plan.original));
    fs::create_dir(dir.path().join("added")).unwrap();
    fs::write(dir.path().join("added/sentinel"), b"keep\n").unwrap();
    assert!(preview_source_update(dir.path(), &observation).is_err());
    assert_eq!(
        fs::read(dir.path().join("added/sentinel")).unwrap(),
        b"keep\n"
    );
}

#[test]
fn source_update_retains_ignored_files_and_staged_only_versions() {
    let (dir, repo, target) = fixture();
    fs::write(repo.path().join("info/exclude"), "ignored\n").unwrap();
    fs::write(dir.path().join("ignored"), b"keep ignored\n").unwrap();
    fs::write(dir.path().join("staged-only"), b"staged without disk\n").unwrap();
    let mut index = repo.index().unwrap();
    index.remove_path(Path::new("shared")).unwrap();
    index.add_path(Path::new("staged-only")).unwrap();
    index.write().unwrap();
    fs::remove_file(dir.path().join("staged-only")).unwrap();
    fs::remove_file(dir.path().join("shared")).unwrap();
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    assert!(plan.staged_changes.contains(&"staged-only".into()));
    let backup = apply_source_update(&plan, &Lookup(target)).unwrap();
    assert_eq!(
        fs::read(dir.path().join("ignored")).unwrap(),
        b"keep ignored\n"
    );
    assert!(
        !dir.path().join("staged-only").exists(),
        "preserve local-only deletion"
    );
    assert_eq!(
        fs::read(backup.join("staged/staged-only")).unwrap(),
        b"staged without disk\n"
    );
    assert_eq!(fs::read(dir.path().join("shared")).unwrap(), b"source\n");
    assert!(repo.status_should_ignore(Path::new("ignored")).unwrap());
    assert!(source_owned_paths(dir.path())
        .unwrap()
        .unwrap()
        .contains("shared"));
    assert!(!source_owned_paths(dir.path())
        .unwrap()
        .unwrap()
        .contains("ignored"));
}

#[test]
fn source_update_refuses_unsupported_inputs_without_replacement() {
    for case in [
        "symlink", "hardlink", "nested", "partial", "lock", "metadata", "source", "lease",
    ] {
        let (dir, repo, target) = fixture();
        let observation = FetchObservation::for_test(&repo, "origin", target);
        let original = repo.head().unwrap().target();
        let index = fs::read(repo.path().join("index")).unwrap();
        let mut lease = None;
        match case {
            "symlink" => {
                std::os::unix::fs::symlink("shared", dir.path().join("local-link")).unwrap()
            }
            "hardlink" => {
                fs::hard_link(dir.path().join("shared"), dir.path().join("local-link")).unwrap()
            }
            "nested" => {
                Repository::init(dir.path().join("nested")).unwrap();
            }
            "partial" => repo
                .config()
                .unwrap()
                .set_bool("remote.origin.promisor", true)
                .unwrap(),
            "lock" => fs::write(repo.path().join("index.lock"), b"another writer").unwrap(),
            "metadata" => fs::write(
                repo.path().join(clone_record::PRIVATE_CLONE_REL),
                b"{broken",
            )
            .unwrap(),
            "source" => repo
                .remote_set_url("origin", "https://github.com/acme/other.git")
                .unwrap(),
            "lease" => lease = Some(super::super::WorktreeBufferLease::shared(dir.path()).unwrap()),
            _ => unreachable!(),
        }
        let preview = preview_source_update(dir.path(), &observation);
        if case == "lease" {
            let plan = preview.unwrap().unwrap();
            assert!(
                apply_source_update(&plan, &Lookup(target)).is_err(),
                "{case}"
            );
        } else {
            assert!(
                preview.is_err(),
                "{case}: must refuse unsupported comparison"
            );
        }
        assert_eq!(repo.head().unwrap().target(), original, "{case}");
        assert_eq!(
            fs::read(repo.path().join("index")).unwrap(),
            index,
            "{case}"
        );
        assert_eq!(
            fs::read(dir.path().join("shared")).unwrap(),
            b"original\n",
            "{case}"
        );
        assert!(!repo.path().join("git-manager").join(PENDING).exists());
        drop(lease);
    }
}

#[test]
fn source_update_refuses_changed_private_bytes_and_owned_lock() {
    let (dir, repo, target) = fixture();
    let observation = FetchObservation::for_test(&repo, "origin", target);
    let plan = preview_source_update(dir.path(), &observation)
        .unwrap()
        .unwrap();
    let path = repo.path().join(clone_record::PRIVATE_CLONE_REL);
    let bytes = fs::read(&path).unwrap();
    fs::write(&path, [bytes.as_slice(), b"\n"].concat()).unwrap();
    assert!(apply_source_update(&plan, &Lookup(target)).is_err());
    fs::write(&path, bytes).unwrap();
    let index = fs::read(repo.path().join("index")).unwrap();
    let result = apply_with_probe(
        &plan,
        &Lookup(target),
        &mut |stage| {
            if stage == "prepared" {
                fs::rename(
                    repo.path().join("index.lock"),
                    repo.path().join("our-displaced-index.lock"),
                )
                .unwrap();
                fs::write(repo.path().join("index.lock"), b"another writer").unwrap();
            }
            Ok(())
        },
        &mut |_| {},
    );
    assert!(result.is_err());
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(
        fs::read(repo.path().join("index.lock")).unwrap(),
        b"another writer"
    );
    assert!(super::super::repair_pending_message(&repo)
        .unwrap()
        .is_some());
}

#[test]
fn source_update_failure_keeps_pending_and_backup() {
    for stage in ["prepared", "file", "ref", "index", "clone"] {
        let (dir, repo, target) = fixture();
        let observation = FetchObservation::for_test(&repo, "origin", target);
        let plan = preview_source_update(dir.path(), &observation)
            .unwrap()
            .unwrap();
        let result = apply_with_probe(
            &plan,
            &Lookup(target),
            &mut |at| {
                if at == stage {
                    Err(error("injected interruption"))
                } else {
                    Ok(())
                }
            },
            &mut |_| {},
        );
        assert!(result.is_err(), "{stage}: no false success");
        let marker = fs::read(repo.path().join("git-manager").join(PENDING)).unwrap();
        let marker: serde_json::Value = serde_json::from_slice(&marker).unwrap();
        let backup = repo
            .path()
            .join("git-manager")
            .join(marker["backup"].as_str().unwrap());
        assert_eq!(fs::read(backup.join("disk/shared")).unwrap(), b"original\n");
        assert!(
            super::super::repair_pending_message(&repo)
                .unwrap()
                .is_some(),
            "{stage}: restart must block"
        );
        assert!(super::super::commit_index(dir.path(), "must refuse").is_err());
        assert_eq!(
            fs::read(dir.path().join("removed-upstream")).unwrap(),
            b"keep old source file\n"
        );
    }
}

#[test]
fn source_update_archive_retains_recovery() {
    let (dir, repo, target) = fixture();
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    let backup = apply_source_update(&plan, &Lookup(target)).unwrap();
    let projects = tempfile::tempdir().unwrap();
    let archive = crate::library::archive_write::write_verified_archive_named(
        dir.path(),
        projects.path(),
        "source.zip",
    )
    .unwrap();
    let (restored, _) =
        crate::library::restore::restore_into_projects(&archive, projects.path(), "restored")
            .unwrap();
    let relative = backup.strip_prefix(dir.path()).unwrap();
    assert!(
        restored.join(relative).join("completed.json").is_file(),
        "archive must retain completed source recovery evidence"
    );
    for path in [
        "manifest.json",
        "original-index",
        "original-clone.json",
        "disk/shared",
        "staged/shared",
    ] {
        assert_eq!(
            fs::read(restored.join(relative).join(path)).unwrap(),
            fs::read(backup.join(path)).unwrap()
        );
    }
    let manifest: serde_json::Value =
        serde_json::from_slice(&fs::read(backup.join("manifest.json")).unwrap()).unwrap();
    assert_eq!(
        Repository::open(&restored)
            .unwrap()
            .find_reference(manifest["backup_ref"].as_str().unwrap())
            .unwrap()
            .target(),
        Some(plan.original)
    );
}

#[test]
fn source_update_manual_recovery_restores_original() {
    for stage in ["prepared", "file", "ref", "index", "clone"] {
        let (dir, repo, target) = fixture();
        fs::write(dir.path().join("shared"), b"staged\n").unwrap();
        let mut index = repo.index().unwrap();
        index.add_path(Path::new("shared")).unwrap();
        index.write().unwrap();
        fs::write(dir.path().join("shared"), b"disk\n").unwrap();
        let plan = preview_source_update(
            dir.path(),
            &FetchObservation::for_test(&repo, "origin", target),
        )
        .unwrap()
        .unwrap();
        assert!(apply_with_probe(
            &plan,
            &Lookup(target),
            &mut |at| {
                if at == stage {
                    Err(error("interruption"))
                } else {
                    Ok(())
                }
            },
            &mut |_| {},
        )
        .is_err());
        let private = repo.path().join("git-manager");
        let marker: serde_json::Value =
            serde_json::from_slice(&fs::read(private.join(PENDING)).unwrap()).unwrap();
        let backup = private.join(marker["backup"].as_str().unwrap());
        assert!(crate::library::archive_write::write_verified_archive_named(
            dir.path(),
            tempfile::tempdir().unwrap().path(),
            "source.zip"
        )
        .is_err());
        // Manual recovery: remove only new source files, restore disk, index,
        // original clone state and branch, verify, then retire the marker.
        for path in plan
            .target_files
            .keys()
            .filter(|p| !plan.files.contains_key(*p))
        {
            let path = dir.path().join(path);
            if path.is_file() {
                fs::remove_file(path).unwrap();
            }
        }
        for (path, file) in &plan.files {
            use std::os::unix::fs::PermissionsExt;
            let dest = dir.path().join(path);
            fs::create_dir_all(dest.parent().unwrap()).unwrap();
            fs::copy(backup.join("disk").join(path), &dest).unwrap();
            fs::set_permissions(dest, fs::Permissions::from_mode(file.mode)).unwrap();
        }
        fs::copy(backup.join("original-index"), repo.path().join("index")).unwrap();
        fs::copy(
            backup.join("original-clone.json"),
            repo.path().join(clone_record::PRIVATE_CLONE_REL),
        )
        .unwrap();
        repo.reference(&plan.branch, plan.original, true, "manual recovery")
            .unwrap();
        assert_eq!(scan_disk(dir.path()).unwrap(), plan.files);
        assert_eq!(fs::read(repo.path().join("index")).unwrap(), plan.index);
        assert_eq!(
            clone_record::read_clone_state_checked(dir.path()).unwrap(),
            Some(plan.clone)
        );
        assert_eq!(repo.head().unwrap().target(), Some(plan.original));
        fs::rename(
            private.join(PENDING),
            backup.join("manually-recovered.json"),
        )
        .unwrap();
        assert!(super::super::repair_pending_message(&repo)
            .unwrap()
            .is_none());
    }
}

#[test]
fn source_update_counts_each_saved_and_written_file() {
    assert_eq!(source_update_waiting_copy(0, 0), "Updating from source…");
    assert_eq!(source_update_waiting_copy(0, 1), "Updating 1 source file…");
    assert_eq!(
        source_update_waiting_copy(0, 1884),
        "Updating 1884 source files…"
    );
    assert_eq!(
        source_update_waiting_copy(1, 1),
        "Updating 1 source commit, 1 source file…"
    );
    assert_eq!(
        source_update_waiting_copy(1087, 1884),
        "Updating 1087 source commits, 1884 source files…"
    );
    assert_eq!(
        source_update_refused_copy(1087, "source attributes differ from the checkout: a/.gitattributes"),
        "1087 source commits were not applied. source attributes differ from the checkout: a/.gitattributes"
    );
    assert_eq!(
        source_update_refused_copy(1, "unsupported filter attribute: note.md"),
        "1 source commit was not applied. unsupported filter attribute: note.md"
    );
    assert_eq!(
        source_update_progress_copy(SourceUpdateProgress {
            step: SourceUpdateStep::Recovery,
            current: 2,
            total: 4,
        }),
        "Saving recovery copy 2 / 4"
    );
    assert_eq!(
        source_update_progress_copy(SourceUpdateProgress {
            step: SourceUpdateStep::Files,
            current: 1,
            total: 1,
        }),
        "Writing source file 1 / 1"
    );
    assert_eq!(
        source_update_progress_copy(SourceUpdateProgress {
            step: SourceUpdateStep::Files,
            current: 3,
            total: 4,
        }),
        "Writing source files 3 / 4"
    );
    assert_eq!(source_update_fraction(0, 0), 0.0);
    assert_eq!(source_update_fraction(1, 4), 0.25);

    let (dir, repo, target) = fixture();
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .unwrap()
    .unwrap();
    let recovery = plan.recovery_file_count();
    let source = plan.source_file_count();
    assert!(recovery >= 2);
    assert!(source >= 2);
    let mut ticks = Vec::new();
    apply_source_update_reporting(&plan, &Lookup(target), &mut |tick| ticks.push(tick)).unwrap();
    let saved: Vec<_> = ticks
        .iter()
        .filter(|tick| tick.step == SourceUpdateStep::Recovery)
        .map(|tick| tick.current)
        .collect();
    let written: Vec<_> = ticks
        .iter()
        .filter(|tick| tick.step == SourceUpdateStep::Files)
        .map(|tick| tick.current)
        .collect();
    assert_eq!(saved, (1..=recovery).collect::<Vec<_>>());
    assert_eq!(written, (1..=source).collect::<Vec<_>>());
    assert!(ticks.iter().all(|tick| match tick.step {
        SourceUpdateStep::Recovery => tick.total == recovery,
        SourceUpdateStep::Files => tick.total == source,
    }));
}

/// `unchanged` puts the same `* -text` attributes file on the checkout and the source.
/// Otherwise the source adds that file and the checkout does not have it.
fn attributes_fixture(unchanged: bool) -> (tempfile::TempDir, Repository, Oid) {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    fs::write(dir.path().join("shared"), b"original\n").unwrap();
    if unchanged {
        fs::write(dir.path().join(".gitattributes"), b"* -text\n").unwrap();
    }
    commit(&repo, "base");
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    let mut builder = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    builder
        .insert("shared", repo.blob(b"source\n").unwrap(), 0o100644)
        .unwrap();
    if !unchanged {
        builder
            .insert(".gitattributes", repo.blob(b"* -text\n").unwrap(), 0o100644)
            .unwrap();
    }
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    let target = repo
        .commit(None, &sig, &sig, "upstream", &tree, &[&parent])
        .unwrap();
    repo.remote("origin", "https://github.com/acme/app.git")
        .unwrap();
    repo.reference("refs/remotes/origin/main", target, false, "test")
        .unwrap();
    repo.find_branch("main", git2::BranchType::Local)
        .unwrap()
        .set_upstream(Some("origin/main"))
        .unwrap();
    clone_record::record_clone(
        dir.path(),
        &clone_record::CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: None,
            stars: None,
        },
    )
    .unwrap();
    drop(tree);
    drop(builder);
    drop(parent);
    (dir, repo, target)
}

#[test]
fn unchanged_text_off_attributes_allow_the_source_update() {
    let (dir, repo, target) = attributes_fixture(true);
    let plan = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .expect("unchanged * -text attributes")
    .expect("the source commit is still pending");
    assert_eq!(plan.source_commit_count(), 1);
    assert_eq!(
        source_update_waiting_copy(plan.source_commit_count(), plan.source_file_count()),
        "Updating 1 source commit, 2 source files…"
    );
}

#[test]
fn changed_attributes_name_the_commits_left_behind() {
    let (dir, repo, target) = attributes_fixture(false);
    let err = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .expect_err("a new attributes file must stop the update");
    assert_eq!(
        err.message(),
        "1 source commit was not applied. source attributes differ from the checkout: .gitattributes"
    );
}

#[test]
fn unchanged_filter_attribute_names_the_commits_left_behind() {
    let dir = tempfile::tempdir().unwrap();
    let repo = Repository::init(dir.path()).unwrap();
    repo.set_head("refs/heads/main").unwrap();
    fs::write(dir.path().join("shared"), b"original\n").unwrap();
    fs::write(dir.path().join("note.txt"), b"original\n").unwrap();
    fs::write(dir.path().join(".gitattributes"), b"*.txt filter=example\n").unwrap();
    commit(&repo, "base");
    let parent = repo.head().unwrap().peel_to_commit().unwrap();
    let mut builder = repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
    builder
        .insert("shared", repo.blob(b"source\n").unwrap(), 0o100644)
        .unwrap();
    let tree = repo.find_tree(builder.write().unwrap()).unwrap();
    let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
    let target = repo
        .commit(None, &sig, &sig, "upstream", &tree, &[&parent])
        .unwrap();
    repo.remote("origin", "https://github.com/acme/app.git")
        .unwrap();
    repo.reference("refs/remotes/origin/main", target, false, "test")
        .unwrap();
    repo.find_branch("main", git2::BranchType::Local)
        .unwrap()
        .set_upstream(Some("origin/main"))
        .unwrap();
    clone_record::record_clone(
        dir.path(),
        &clone_record::CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: None,
            stars: None,
        },
    )
    .unwrap();
    let err = preview_source_update(
        dir.path(),
        &FetchObservation::for_test(&repo, "origin", target),
    )
    .expect_err("a filter attribute must stop the update");
    assert_eq!(
        err.message(),
        "1 source commit was not applied. unsupported filter attribute: note.txt"
    );
}
