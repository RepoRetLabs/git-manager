//! What a landed pull does next, and the success toast that names the repository.
//! No GTK. The window host reads a fresh plan and calls these types.

use super::GithubSyncNeed;

/// What a landed pull does next. Anything other than a push stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AfterPull {
    Push,
    Stop,
}

/// Push only when the fresh plan is ahead and nothing is left to pull.
#[must_use]
pub(crate) fn after_pull(need: GithubSyncNeed) -> AfterPull {
    match need {
        GithubSyncNeed::Push { .. } => AfterPull::Push,
        GithubSyncNeed::Pull
        | GithubSyncNeed::PullDirty
        | GithubSyncNeed::Conflicts
        | GithubSyncNeed::CreateAndPush
        | GithubSyncNeed::Idle => AfterPull::Stop,
    }
}

/// Success copy that names the repository. Failures stay on their own text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncToast<'a> {
    Current,
    Pulled,
    Pushed { remote: &'a str, dst: &'a str },
}

#[must_use]
pub(crate) fn sync_toast(name: &str, outcome: SyncToast<'_>) -> String {
    match outcome {
        SyncToast::Current => format!("{name} is up to date."),
        SyncToast::Pulled => format!("Pulled {name} from GitHub."),
        SyncToast::Pushed { remote, dst } => format!("Pushed {name} to {remote} ({dst})."),
    }
}

#[cfg(test)]
mod tests {
    use super::{after_pull, sync_toast, AfterPull, SyncToast};
    use crate::github::GithubSyncNeed;

    #[test]
    fn after_pull_pushes_only_a_push_plan() {
        assert_eq!(
            after_pull(GithubSyncNeed::Push { ahead: 1 }),
            AfterPull::Push
        );
        for need in [
            GithubSyncNeed::Pull,
            GithubSyncNeed::PullDirty,
            GithubSyncNeed::Conflicts,
            GithubSyncNeed::Idle,
            GithubSyncNeed::CreateAndPush,
        ] {
            assert_eq!(after_pull(need), AfterPull::Stop, "{need:?}");
        }
    }

    #[test]
    fn sync_toast_names_the_repository() {
        assert_eq!(
            sync_toast("notes", SyncToast::Pulled),
            "Pulled notes from GitHub."
        );
        assert_eq!(
            sync_toast(
                "notes",
                SyncToast::Pushed {
                    remote: "origin",
                    dst: "main",
                }
            ),
            "Pushed notes to origin (main)."
        );
    }
}
