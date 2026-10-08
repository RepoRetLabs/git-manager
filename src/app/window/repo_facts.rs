//! One sync classification and one archive offer for both repository panels.
//!
//! Callers pass a cached status. This module does not read `git::load_status`.

use std::path::{Path, PathBuf};

use crate::git::{self, WorktreeStatus};
use crate::github::{self, GithubRemoteRepo};
use crate::pack::manifest::ArchiveFreshness;

use super::files_changes::github_sync_graph;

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
    let (local_ahead, local_behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let (ahead, behind, catalog_need) = github_sync_graph(catalog, local_ahead, local_behind);
    let has_conflicts = head.is_some_and(|head| head.has_conflicts);
    let dirty = head.is_some_and(|head| head.dirty);
    let need =
        github::github_sync_plan(plan.need, has_conflicts, dirty, ahead, behind, catalog_need);
    let offer = github::repository_remote_offer(pairs.iter().copied(), login, head_born);
    Ok(RepoSyncClass {
        remotes,
        suggested_name: plan.suggested_name,
        publish: plan.need,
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
