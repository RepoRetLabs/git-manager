//! Sort, path identity, and publish-for-open facts for the repository list.
//! No widgets.

use std::cmp::Ordering;
use std::path::Path;
use std::time::SystemTime;

use crate::git::{self};
use crate::github::{self, GithubRepoRef};

/// Rank, mtime, and path. The list row stays on the host.
#[derive(Clone, Copy)]
pub(crate) struct PickerSortKey<'a> {
    pub rank: Option<usize>,
    pub mtime: SystemTime,
    pub path: &'a Path,
}

/// Opened rows first, then newer mtime, then path.
#[must_use]
pub(crate) fn cmp_picker_sort(left: &PickerSortKey<'_>, right: &PickerSortKey<'_>) -> Ordering {
    match (left.rank, right.rank) {
        (Some(left_rank), Some(right_rank)) => left_rank
            .cmp(&right_rank)
            .then_with(|| right.mtime.cmp(&left.mtime))
            .then_with(|| left.path.cmp(right.path)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => right
            .mtime
            .cmp(&left.mtime)
            .then_with(|| left.path.cmp(right.path)),
    }
}

#[must_use]
pub(crate) fn library_github_ref(path: &Path) -> Option<GithubRepoRef> {
    if let Some(state) = crate::worktree::clone_record::read_clone_state(path) {
        if state.linked {
            return Some(state.record.source);
        }
    }
    let remotes = git::list_remotes(path).ok()?;
    github::github_repo_from_remotes(
        remotes
            .iter()
            .map(|remote| (remote.name.as_str(), remote.url.as_str())),
        Some("origin"),
    )
}

#[must_use]
pub(crate) fn catalog_same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// The open took when `opened` is `target`, including after canonicalize.
#[must_use]
pub(crate) fn open_took(opened: Option<&Path>, target: &Path) -> bool {
    opened.is_some_and(|have| catalog_same_path(have, target))
}

/// The missing-repository publish dialog is only for the repository already open.
#[must_use]
pub(crate) fn missing_repo_publish_for_open(opened: Option<&Path>, pushed: &Path) -> bool {
    open_took(opened, pushed)
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::{Duration, SystemTime};

    use super::{
        catalog_same_path, cmp_picker_sort, library_github_ref, missing_repo_publish_for_open,
        open_took, PickerSortKey,
    };

    fn key(rank: Option<usize>, secs: u64, path: &Path) -> PickerSortKey<'_> {
        PickerSortKey {
            rank,
            mtime: SystemTime::UNIX_EPOCH + Duration::from_secs(secs),
            path,
        }
    }

    #[test]
    fn picker_sort_prefers_rank_then_newer_mtime() {
        let early = Path::new("/a");
        let late = Path::new("/b");
        assert_eq!(
            cmp_picker_sort(&key(Some(0), 1, early), &key(Some(1), 9, late)),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            cmp_picker_sort(&key(Some(0), 1, early), &key(None, 9, late)),
            std::cmp::Ordering::Less
        );
        assert_eq!(
            cmp_picker_sort(&key(None, 2, late), &key(None, 1, early)),
            std::cmp::Ordering::Less
        );
    }

    #[test]
    fn same_path_opens_and_publishes() {
        let target = Path::new("/tmp/git-manager-picker-facts");
        let other = Path::new("/tmp/git-manager-picker-facts-other");
        assert!(catalog_same_path(target, target));
        assert!(!catalog_same_path(target, other));
        assert!(open_took(Some(target), target));
        assert!(!open_took(Some(other), target));
        assert!(!open_took(None, target));
        assert!(missing_repo_publish_for_open(Some(target), target));
        assert!(!missing_repo_publish_for_open(None, target));
        assert!(library_github_ref(Path::new("/no/such/git-manager-picker-facts")).is_none());
    }
}
