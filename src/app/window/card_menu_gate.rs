//! When the card shows Open and when Archive & Close may run.
//!
//! Both answers are facts only. The card asks once, then paints.

use std::path::Path;

use crate::github::{GithubSyncNeed, RepoInflight, RepoPanelFacts, GITHUB_CATALOG_CHECKING};
use crate::library::NeedsWorkHint;

/// Open and the menu sit beside the main button only for a repository on
/// this computer that is not the one already open.
#[must_use]
pub(crate) fn show_open(on_this_computer: bool, is_open_repo: bool) -> bool {
    on_this_computer && !is_open_repo
}

/// Loading or a running action turns Open and the menu off without hiding them.
///
/// A quiet insensitive button, such as "All commits Pushed", stays usable.
#[must_use]
pub(crate) fn split_actions_sensitive(inflight: RepoInflight, primary_label: &str) -> bool {
    inflight == RepoInflight::Idle && primary_label != GITHUB_CATALOG_CHECKING
}

/// Tooltip when View README cannot run, and the enabled tooltip.
#[must_use]
pub(crate) fn view_readme_tooltip(name: &str, found: bool) -> String {
    if found {
        format!("Open {name} and show README")
    } else {
        "No README.md in this repository".to_string()
    }
}

/// File name of the root README, matching `README.md` without case.
///
/// One directory read. A directory with that name does not count.
#[must_use]
pub(crate) fn root_readme_name(root: &Path) -> Option<String> {
    let entries = std::fs::read_dir(root).ok()?;
    for entry in entries.flatten() {
        let name = entry.file_name();
        let text = name.to_string_lossy();
        if !text.eq_ignore_ascii_case("README.md") {
            continue;
        }
        let is_dir = entry.file_type().is_ok_and(|kind| kind.is_dir());
        if is_dir {
            continue;
        }
        return Some(text.into_owned());
    }
    None
}

/// Why Archive & Close is off. `None` means it may run.
#[must_use]
pub(crate) fn archive_close_reason(
    facts: Option<&RepoPanelFacts>,
    projects_ready: bool,
) -> Option<&'static str> {
    if !projects_ready {
        return Some("Choose a projects folder first.");
    }
    let Some(facts) = facts else {
        return Some("This repository's status is not known yet.");
    };
    if facts.inflight != RepoInflight::Idle {
        return Some("Wait until this repository finishes.");
    }
    let Some(sync) = facts.sync else {
        return Some("This repository's status is not known yet.");
    };
    if sync != GithubSyncNeed::Idle {
        return Some("Wait until every commit is pushed and pulled.");
    }
    if facts.ahead != 0 {
        return Some("Push the unpublished commits first.");
    }
    if facts.behind != 0 {
        return Some("Pull the incoming commits first.");
    }
    let Some(work) = facts.work else {
        return Some("This repository's changes are not known yet.");
    };
    if work != NeedsWorkHint::Clean {
        return Some("Commit or discard changes first.");
    }
    None
}

/// Archive & Close may run only when every fact is known, idle, and clean.
#[must_use]
pub(crate) fn archive_close_enabled(facts: Option<&RepoPanelFacts>, projects_ready: bool) -> bool {
    archive_close_reason(facts, projects_ready).is_none()
}

/// Enabled text says the folder goes to the trash. Otherwise it says why not.
#[must_use]
pub(crate) fn archive_close_tooltip(
    facts: Option<&RepoPanelFacts>,
    projects_ready: bool,
) -> String {
    archive_close_reason(facts, projects_ready)
        .unwrap_or("The folder goes to the trash after archiving.")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::RepositoryRemoteOffer;
    use crate::pack::manifest::ArchiveFreshness;

    fn ready() -> RepoPanelFacts {
        RepoPanelFacts {
            has_worktree: true,
            is_open: false,
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: false,
            head_born: true,
            sync: Some(GithubSyncNeed::Idle),
            ahead: 0,
            behind: 0,
            signed_in: true,
            inflight: RepoInflight::Idle,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            work: Some(NeedsWorkHint::Clean),
        }
    }

    #[test]
    fn open_shows_only_for_a_closed_repository_on_this_computer() {
        assert!(show_open(true, false));
        assert!(!show_open(true, true));
        assert!(!show_open(false, false));
        assert!(!show_open(false, true));
    }

    #[test]
    fn split_actions_wait_while_loading_or_running() {
        assert!(split_actions_sensitive(
            RepoInflight::Idle,
            "All commits Pushed"
        ));
        assert!(!split_actions_sensitive(
            RepoInflight::Idle,
            GITHUB_CATALOG_CHECKING
        ));
        for inflight in [
            RepoInflight::Checking,
            RepoInflight::Pulling,
            RepoInflight::Pushing,
            RepoInflight::Creating,
            RepoInflight::Archiving,
        ] {
            assert!(!split_actions_sensitive(inflight, "All commits Pushed"));
        }
    }

    #[test]
    fn readme_match_ignores_case_and_skips_a_directory() {
        let root = tempfile::tempdir().expect("temp");
        assert_eq!(root_readme_name(root.path()), None);
        std::fs::create_dir(root.path().join("README.md")).expect("dir");
        std::fs::write(root.path().join("notes.txt"), "x").expect("file");
        assert_eq!(root_readme_name(root.path()), None);
        std::fs::write(root.path().join("Readme.MD"), "# Hi\n").expect("readme");
        assert_eq!(root_readme_name(root.path()).as_deref(), Some("Readme.MD"));
        assert_eq!(
            view_readme_tooltip("notes", false),
            "No README.md in this repository"
        );
        assert_eq!(
            view_readme_tooltip("notes", true),
            "Open notes and show README"
        );
    }

    #[test]
    fn archive_close_needs_every_condition() {
        let facts = ready();
        assert!(archive_close_enabled(Some(&facts), true));
        assert_eq!(
            archive_close_tooltip(Some(&facts), true),
            "The folder goes to the trash after archiving."
        );
        assert_eq!(
            archive_close_tooltip(Some(&facts), false),
            "Choose a projects folder first."
        );
        assert!(!archive_close_enabled(None, true));
        assert!(!archive_close_tooltip(None, true).is_empty());

        let mut sync_unknown = facts.clone();
        sync_unknown.sync = None;
        assert!(!archive_close_enabled(Some(&sync_unknown), true));

        for sync in [
            GithubSyncNeed::CreateAndPush,
            GithubSyncNeed::Conflicts,
            GithubSyncNeed::PullDirty,
            GithubSyncNeed::Pull,
            GithubSyncNeed::Push { ahead: 1 },
        ] {
            let mut row = facts.clone();
            row.sync = Some(sync);
            assert!(!archive_close_enabled(Some(&row), true), "{sync:?}");
        }

        let mut ahead = facts.clone();
        ahead.ahead = 1;
        assert!(!archive_close_enabled(Some(&ahead), true));
        let mut behind = facts.clone();
        behind.behind = 1;
        assert!(!archive_close_enabled(Some(&behind), true));

        let mut work_unknown = facts.clone();
        work_unknown.work = None;
        assert!(!archive_close_enabled(Some(&work_unknown), true));
        for work in [
            NeedsWorkHint::Dirty,
            NeedsWorkHint::Conflicted,
            NeedsWorkHint::Detached,
            NeedsWorkHint::Unborn,
        ] {
            let mut row = facts.clone();
            row.work = Some(work);
            assert!(!archive_close_enabled(Some(&row), true), "{work:?}");
        }

        for inflight in [
            RepoInflight::Checking,
            RepoInflight::Pulling,
            RepoInflight::Pushing,
            RepoInflight::Creating,
            RepoInflight::Archiving,
        ] {
            let mut row = facts.clone();
            row.inflight = inflight;
            assert!(!archive_close_enabled(Some(&row), true), "{inflight:?}");
        }

        for row in [&sync_unknown, &ahead, &behind, &work_unknown] {
            let tip = archive_close_tooltip(Some(row), true);
            assert!(!tip.is_empty(), "{tip}");
            assert_ne!(tip, "The folder goes to the trash after archiving.");
        }
    }
}
