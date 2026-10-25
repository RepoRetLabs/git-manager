//! One sync classification and one archive offer for both repository panels.
//!
//! Callers pass a cached status. This module does not read `git::load_status`.

use std::path::{Path, PathBuf};

use crate::git::{self, WorktreeStatus};
use crate::github::{self, GithubRemoteRepo};
use crate::pack::manifest::ArchiveFreshness;

use crate::github::sync_graph::github_sync_graph;

/// The four status bits the panel needs. Copied so a `Ref` is not held.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RepoHeadFacts {
    pub unborn: bool,
    pub detached: bool,
    pub has_conflicts: bool,
    pub dirty: bool,
}

impl RepoHeadFacts {
    #[must_use]
    pub(crate) fn from_status(status: &WorktreeStatus) -> Self {
        Self {
            unborn: status.unborn,
            detached: status.detached,
            has_conflicts: status.has_conflicts(),
            dirty: !status.is_clean(),
        }
    }

    /// Same precedence as [`crate::library::NeedsWorkHint::from_status`].
    #[must_use]
    pub(crate) fn work_hint(self) -> crate::library::NeedsWorkHint {
        use crate::library::NeedsWorkHint;
        if self.unborn {
            NeedsWorkHint::Unborn
        } else if self.has_conflicts {
            NeedsWorkHint::Conflicted
        } else if self.dirty {
            NeedsWorkHint::Dirty
        } else if self.detached {
            NeedsWorkHint::Detached
        } else {
            NeedsWorkHint::Clean
        }
    }
}

/// Sync classification for one worktree path.
#[derive(Clone, Debug)]
pub(crate) struct RepoSyncClass {
    pub remotes: Vec<git::RemoteInfo>,
    pub suggested_name: String,
    pub publish: github::PublishNeed,
    pub offer: github::RepositoryRemoteOffer,
    pub head_born: bool,
    pub ahead: usize,
    pub behind: usize,
    pub need: github::GithubSyncNeed,
}

/// Classify `path`. `head` comes from the cached status when the caller has one.
///
/// `catalog` is the last `ls-remote` row for this path, if any.
pub(crate) fn classify_repo_sync(
    path: &Path,
    head: Option<RepoHeadFacts>,
    login: &str,
    cache: &[GithubRemoteRepo],
    catalog: Option<git::CatalogSyncFacts>,
) -> Result<RepoSyncClass, String> {
    let remotes = git::list_remotes(path).map_err(|err| err.to_string())?;
    let head_born = head.is_some_and(|head| !head.unborn && !head.detached);
    let basename = crate::recents::basename_label(path);
    let pairs: Vec<(&str, &str)> = remotes
        .iter()
        .map(|remote| (remote.name.as_str(), remote.url.as_str()))
        .collect();
    let plan = github::github_publish_plan(
        pairs.iter().copied(),
        login,
        cache,
        Some(basename.as_str()),
        head_born,
    );
    let is_linked_clone =
        crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked);
    let publish = if is_linked_clone {
        github::PublishNeed::PushExisting
    } else {
        plan.need
    };
    let (local_ahead, local_behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let (ahead, behind, catalog_need) = github_sync_graph(catalog, local_ahead, local_behind);
    let has_conflicts = head.is_some_and(|head| head.has_conflicts);
    let dirty = head.is_some_and(|head| head.dirty);
    let need = github::github_sync_plan(publish, has_conflicts, dirty, ahead, behind, catalog_need);
    let offer = if is_linked_clone {
        github::RepositoryRemoteOffer::PullPush
    } else {
        github::repository_remote_offer(pairs.iter().copied(), login, head_born)
    };
    Ok(RepoSyncClass {
        remotes,
        suggested_name: plan.suggested_name,
        publish,
        offer,
        head_born,
        ahead,
        behind,
        need,
    })
}

/// Archive label for `path` when the stored freshness is for that path.
///
/// `None` when freshness is unknown, current, or stored for a different path.
#[must_use]
pub(crate) fn repo_archive_offer(
    path: &Path,
    stored: Option<&(PathBuf, ArchiveFreshness)>,
) -> Option<&'static str> {
    let state = stored
        .filter(|(have, _)| have == path)
        .map(|(_, state)| *state);
    super::archive_freshness::archive_offer_label(state)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::RepoHeadFacts;
    use crate::git::load_status;
    use crate::library::NeedsWorkHint;

    #[test]
    fn head_work_hint_matches_library_hint() {
        let root = tempfile::tempdir().expect("temp");
        let clean = root.path().join("clean");
        let dirty = root.path().join("dirty");
        let unborn = root.path().join("unborn");
        let detached = root.path().join("detached");
        let conflicted = root.path().join("conflicted");
        std::fs::create_dir(&clean).expect("clean");
        std::fs::create_dir(&dirty).expect("dirty");
        std::fs::create_dir(&unborn).expect("unborn");
        std::fs::create_dir(&detached).expect("detached");
        std::fs::create_dir(&conflicted).expect("conflicted");

        let clean_repo = init_repo(&clean);
        write_and_commit(&clean_repo, &[("note.txt", "hi\n")], "init");
        drop(clean_repo);

        let dirty_repo = init_repo(&dirty);
        write_and_commit(&dirty_repo, &[("note.txt", "hi\n")], "init");
        std::fs::write(dirty.join("note.txt"), "edited\n").expect("edit");
        drop(dirty_repo);

        let _unborn_repo = init_repo(&unborn);

        let detached_repo = init_repo(&detached);
        write_and_commit(&detached_repo, &[("note.txt", "hi\n")], "init");
        let commit_id = detached_repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .id();
        detached_repo.set_head_detached(commit_id).expect("detach");
        drop(detached_repo);

        seed_conflict(&root.path().join("origin.git"), &conflicted);

        for path in [&clean, &dirty, &unborn, &detached, &conflicted] {
            let status = load_status(path).expect("status");
            assert_eq!(
                RepoHeadFacts::from_status(&status).work_hint(),
                NeedsWorkHint::from_status(&status),
                "{}",
                path.display()
            );
        }
    }

    fn init_repo(path: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("init")
    }

    fn init_bare(path: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("bare")
    }

    fn file_remote(path: &Path) -> String {
        let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        abs.to_string_lossy().replace('\\', "/")
    }

    fn write_and_commit(repo: &git2::Repository, files: &[(&str, &str)], message: &str) {
        let workdir = repo.workdir().expect("workdir");
        for (name, body) in files {
            std::fs::write(workdir.join(name), body).expect("write");
        }
        let mut index = repo.index().expect("index");
        for (name, _) in files {
            index.add_path(Path::new(name)).expect("stage");
        }
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Test", "test@example.com").expect("sig");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .expect("commit");
    }

    fn seed_conflict(bare: &Path, work: &Path) {
        let seed_path = bare.with_file_name("seed");
        std::fs::create_dir(&seed_path).expect("seed");
        let seed = init_repo(&seed_path);
        write_and_commit(&seed, &[("note.txt", "base\n")], "base");
        init_bare(bare);
        let url = file_remote(bare);
        seed.remote("origin", &url).expect("remote");
        seed.find_remote("origin")
            .expect("origin")
            .push(&["refs/heads/main:refs/heads/main"], None)
            .expect("push");
        drop(seed);
        let cloned = git2::Repository::clone(&url, work).expect("clone");
        write_and_commit(&cloned, &[("note.txt", "local\n")], "local");
        drop(cloned);
        let seed = git2::Repository::open(&seed_path).expect("seed again");
        write_and_commit(&seed, &[("note.txt", "origin\n")], "origin");
        seed.find_remote("origin")
            .expect("origin")
            .push(&["refs/heads/main:refs/heads/main"], None)
            .expect("push");
        drop(seed);
        let repo = git2::Repository::open(work).expect("work");
        repo.find_remote("origin")
            .expect("origin")
            .fetch(&["refs/heads/main:refs/remotes/origin/main"], None, None)
            .expect("fetch");
        let reference = repo
            .find_reference("refs/remotes/origin/main")
            .expect("origin main");
        let annotated = repo
            .reference_to_annotated_commit(&reference)
            .expect("annotated");
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.allow_conflicts(true);
        repo.merge(&[&annotated], None, Some(&mut checkout))
            .expect("merge");
    }
}
