//! Repository path to a GitHub owner and name. No widgets and no token store.

use std::path::Path;

use crate::git::{self};

use super::GithubRepoRef;

/// GitHub owner and name for a worktree path.
///
/// A linked clone uses the saved source. Any other clone record hides that
/// source when the remote is the same repository. Otherwise the preferred
/// remote wins.
#[must_use]
pub(crate) fn github_repo_for_path(path: &Path) -> Option<GithubRepoRef> {
    if let Some(state) = crate::worktree::clone_record::read_clone_state(path) {
        if state.linked {
            return Some(state.record.source);
        }
        let remotes = git::list_remotes(path).ok()?;
        let prefer = git::default_remote_name(&remotes).map(str::to_string);
        return super::github_repo_from_remotes(
            remotes.iter().map(|r| (r.name.as_str(), r.url.as_str())),
            prefer.as_deref(),
        )
        .filter(|r| {
            !(r.owner.eq_ignore_ascii_case(&state.record.source.owner)
                && r.name.eq_ignore_ascii_case(&state.record.source.name))
        });
    }
    let remotes = git::list_remotes(path).ok()?;
    let prefer = git::default_remote_name(&remotes).map(str::to_string);
    super::github_repo_from_remotes(
        remotes.iter().map(|r| (r.name.as_str(), r.url.as_str())),
        prefer.as_deref(),
    )
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::github_repo_for_path;

    #[test]
    fn missing_path_has_no_github_repo() {
        assert!(github_repo_for_path(Path::new("/no/such/git-manager-repo-path")).is_none());
    }
}
