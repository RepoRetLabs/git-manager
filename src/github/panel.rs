//! One repository panel. Facts in, the same buttons out.
//!
//! Repository Management and Repository Center both call [`repo_panel_view`].
//! There is no panel argument. A difference on screen is a difference in facts.

use super::{
    AccountChrome, GithubSyncNeed, RepositoryRemoteOffer, GITHUB_CATALOG_CHECKING,
    GITHUB_CATALOG_CLONE_ARCHIVE, GITHUB_CATALOG_CLONE_OPEN, GITHUB_CATALOG_CREATE_PUSH,
    GITHUB_CATALOG_PULL_PUSH, GITHUB_CATALOG_PULL_RESOLVE, OPEN_LINK_FOLDER, OPEN_LINK_GITHUB,
    OPEN_TO_COMMIT_LABEL, OPEN_TO_COMMIT_TOOLTIP,
};
use crate::git::UNPUBLISHED_AHEAD_CAP;
use crate::library::NeedsWorkHint;
use crate::pack::manifest::{ArchiveFreshness, ARCHIVE_FIRST_TOOLTIP, ARCHIVE_UPDATE_TOOLTIP};

/// The one action place on the card. Progress replaces the button in that place.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotFace {
    Empty,
    SignIn,
    Clone,
    Primary,
    Progress,
}

/// Which face occupies the one slot.
///
/// Progress wins unless a live push count is holding the primary label.
/// After that the order is sign-in, clone, then the primary.
#[must_use]
pub fn slot_face(view: &RepoPanelView, hold_primary_label: bool) -> SlotFace {
    if view.progress.is_some() && !hold_primary_label {
        return SlotFace::Progress;
    }
    if view.sign_in.visible {
        SlotFace::SignIn
    } else if view.clone_repo.visible {
        SlotFace::Clone
    } else if view.primary.visible {
        SlotFace::Primary
    } else {
        SlotFace::Empty
    }
}

/// What the primary, the slots, or an open link will run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoPanelAction {
    None,
    Pull,
    /// One click. Re-plans, then pulls first or pushes. There is no confirm face.
    Push,
    /// One click. Pull, then push. There is no confirm face.
    PullPush,
    CreateAndPush,
    /// Cannot pull. Stage, then commit.
    StageDirty,
    ResolveConflicts,
    Archive,
    UpdateArchive,
    SignIn,
    Clone,
    CloneAndArchive,
    OpenOnGitHub,
    OpenFolder,
    /// Open the repository on the GitHub tab and focus the file list.
    OpenToCommit,
    /// Create would apply, but HEAD is unborn or detached.
    RefuseUnborn,
    /// Detach a cloned repository whose source is unreachable.
    DetachSource,
}

/// Why the primary is busy. Idle means the sync label can show.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepoInflight {
    Idle,
    Checking,
    Pulling,
    Pushing,
    Creating,
    Archiving,
}

/// Repository facts. No window and no panel name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPanelFacts {
    pub has_worktree: bool,
    /// The repository on screen is the one open in the main window.
    pub is_open: bool,
    pub offer: RepositoryRemoteOffer,
    /// A github.com remote, or a cloud row for that repository.
    pub linked: bool,
    /// Listed on GitHub and not on this computer.
    pub cloud_only: bool,
    pub head_born: bool,
    /// `None` while ahead and behind are not known yet.
    pub sync: Option<GithubSyncNeed>,
    pub ahead: usize,
    pub behind: usize,
    pub signed_in: bool,
    pub inflight: RepoInflight,
    /// `None` while freshness has not been read. The icon uses this state.
    pub archive: Option<ArchiveFreshness>,
    /// Label from the one archive-offer helper. `None` when current or unknown.
    pub archive_offer: Option<&'static str>,
    pub about_fetching: bool,
    /// Repository-list work state. `None` is unknown and never shows Open to Commit.
    /// Only [`NeedsWorkHint::Dirty`] counts as dirty here.
    pub work: Option<NeedsWorkHint>,
}

/// One button the painter can show.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPanelButton {
    pub visible: bool,
    pub label: String,
    pub tooltip: String,
    pub sensitive: bool,
    pub suggested: bool,
    pub action: RepoPanelAction,
}

/// GitHub and Local Folder. Both stay on the line.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OpenLinksView {
    pub github: RepoPanelButton,
    pub folder: RepoPanelButton,
}

/// What both panels paint. The archive icon still uses the freshness table.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoPanelView {
    pub primary: RepoPanelButton,
    pub clone_repo: RepoPanelButton,
    pub clone_archive: RepoPanelButton,
    pub sign_in: RepoPanelButton,
    pub links: OpenLinksView,
    pub progress: Option<&'static str>,
    pub about_editable: bool,
    pub pencil_visible: bool,
    pub about_fetching: bool,
    /// **⋯** needs a worktree.
    pub overflow_visible: bool,
    /// The logo runs **Change icon** only for a worktree.
    pub logo_action: bool,
    pub archive: Option<ArchiveFreshness>,
    /// Facts the card uses for Open and the menu. The buttons above do not include them.
    pub gate: RepoPanelFacts,
}

fn hidden(action: RepoPanelAction) -> RepoPanelButton {
    RepoPanelButton {
        visible: false,
        label: String::new(),
        tooltip: String::new(),
        sensitive: false,
        suggested: false,
        action,
    }
}

fn shown(
    label: impl Into<String>,
    tooltip: impl Into<String>,
    sensitive: bool,
    suggested: bool,
    action: RepoPanelAction,
) -> RepoPanelButton {
    RepoPanelButton {
        visible: true,
        label: label.into(),
        tooltip: tooltip.into(),
        sensitive,
        suggested,
        action,
    }
}

fn count_word(n: usize, one: &str, many: &str) -> String {
    match n {
        0 => many.to_string(),
        1 => format!("1 {one}"),
        n if n > UNPUBLISHED_AHEAD_CAP => format!("{UNPUBLISHED_AHEAD_CAP}+ {many}"),
        n => format!("{n} {many}"),
    }
}

fn pull_label(behind: usize) -> String {
    match behind {
        0 => "Pull".to_string(),
        1 => "Pull 1 Commit".to_string(),
        n if n > UNPUBLISHED_AHEAD_CAP => format!("Pull {UNPUBLISHED_AHEAD_CAP}+ Commits"),
        n => format!("Pull {n} Commits"),
    }
}

fn push_label(ahead: usize) -> String {
    match ahead {
        0 => GITHUB_SYNC_IDLE_LABEL.to_string(),
        1 => "Push 1 Commit".to_string(),
        n if n > UNPUBLISHED_AHEAD_CAP => format!("Push {UNPUBLISHED_AHEAD_CAP}+ Commits"),
        n => format!("Push {n} Commits"),
    }
}

fn pull_tip(behind: usize) -> String {
    format!(
        "Pull {} from GitHub",
        count_word(behind, "commit", "commits")
    )
}

fn push_tip(ahead: usize) -> String {
    format!("Push {} to GitHub", count_word(ahead, "commit", "commits"))
}

fn pull_push_tip(behind: usize, ahead: usize) -> String {
    let incoming = if behind == 0 {
        "new commits".to_string()
    } else {
        count_word(behind, "commit", "commits")
    };
    format!(
        "Pull {incoming} from GitHub, then push {}",
        count_word(ahead, "commit", "commits")
    )
}

fn no_remote(offer: RepositoryRemoteOffer) -> bool {
    super::repository_remote_offer_is_create(offer)
}

/// Tooltip when **Create & Push** stays in Repository Center.
pub const OPEN_THEN_CREATE_TOOLTIP: &str = "Create the GitHub repository and push";

fn open_links(facts: &RepoPanelFacts) -> OpenLinksView {
    OpenLinksView {
        github: shown(
            OPEN_LINK_GITHUB,
            if facts.linked {
                "Open this repository on GitHub"
            } else {
                "This repository has no GitHub remote"
            },
            facts.linked,
            false,
            RepoPanelAction::OpenOnGitHub,
        ),
        folder: shown(
            OPEN_LINK_FOLDER,
            if facts.has_worktree {
                "Open the repository folder"
            } else {
                "This repository is not on this computer"
            },
            facts.has_worktree,
            false,
            RepoPanelAction::OpenFolder,
        ),
    }
}

/// Same facts, same view. Callers do not pass which panel is showing.
#[must_use]
pub fn repo_panel_view(facts: &RepoPanelFacts) -> RepoPanelView {
    let worktree = facts.has_worktree;
    let links = open_links(facts);
    let mut clone_repo = if facts.cloud_only {
        shown(
            GITHUB_CATALOG_CLONE_OPEN,
            "Clone this repository, then open it",
            true,
            true,
            RepoPanelAction::Clone,
        )
    } else {
        hidden(RepoPanelAction::Clone)
    };
    let clone_archive = if facts.cloud_only {
        shown(
            GITHUB_CATALOG_CLONE_ARCHIVE,
            "Clone this repository and archive it",
            true,
            false,
            RepoPanelAction::CloneAndArchive,
        )
    } else {
        hidden(RepoPanelAction::CloneAndArchive)
    };
    let sign_in = if !facts.signed_in && worktree {
        shown(
            AccountChrome::SIGN_IN_LABEL,
            AccountChrome::SIGN_IN_LABEL,
            true,
            facts.linked,
            RepoPanelAction::SignIn,
        )
    } else {
        hidden(RepoPanelAction::SignIn)
    };
    let mut primary = if sign_in.visible || facts.cloud_only {
        hidden(RepoPanelAction::None)
    } else if worktree {
        primary_for_open(facts)
    } else {
        hidden(RepoPanelAction::None)
    };
    // Create & Push on a closed worktree stays in Repository Center.
    // Every other closed tooltip matches the open card.
    if worktree && !facts.is_open && primary.action == RepoPanelAction::CreateAndPush {
        primary.tooltip = OPEN_THEN_CREATE_TOOLTIP.to_string();
    }
    let progress = match facts.inflight {
        RepoInflight::Pulling => Some("Pulling…"),
        RepoInflight::Pushing => Some("Pushing…"),
        RepoInflight::Creating => Some("Creating…"),
        RepoInflight::Idle | RepoInflight::Checking | RepoInflight::Archiving => None,
    };
    if !matches!(facts.inflight, RepoInflight::Idle | RepoInflight::Checking) {
        primary.sensitive = false;
        primary.suggested = false;
    }
    // One of sign-in, clone, or the primary. Higher priority hides the rest.
    if sign_in.visible {
        clone_repo.visible = false;
        primary.visible = false;
    } else if clone_repo.visible {
        primary.visible = false;
    }
    let about = worktree || facts.cloud_only;
    RepoPanelView {
        primary,
        clone_repo,
        clone_archive,
        sign_in,
        links,
        progress,
        about_editable: about,
        pencil_visible: about,
        about_fetching: facts.about_fetching,
        overflow_visible: worktree,
        logo_action: worktree,
        archive: facts.archive,
        gate: facts.clone(),
    }
}

/// Archive face for the one action slot.
///
/// [`RepoPanelFacts::archive_offer`] is the gate and the label. The action
/// comes from [`RepoPanelFacts::archive`]. An offer with no matching state
/// is not an archive face.
fn archive_face(facts: &RepoPanelFacts) -> Option<RepoPanelButton> {
    let label = facts.archive_offer?;
    let (action, tip) = match facts.archive {
        Some(ArchiveFreshness::OutOfDate) => {
            (RepoPanelAction::UpdateArchive, ARCHIVE_UPDATE_TOOLTIP)
        }
        Some(ArchiveFreshness::NotArchived) => (RepoPanelAction::Archive, ARCHIVE_FIRST_TOOLTIP),
        None | Some(ArchiveFreshness::Current) => return None,
    };
    Some(shown(label, tip, true, true, action))
}

fn open_to_commit() -> RepoPanelButton {
    shown(
        OPEN_TO_COMMIT_LABEL,
        OPEN_TO_COMMIT_TOOLTIP,
        true,
        true,
        RepoPanelAction::OpenToCommit,
    )
}

fn tree_is_dirty(facts: &RepoPanelFacts) -> bool {
    facts.work == Some(NeedsWorkHint::Dirty)
}

fn primary_for_open(facts: &RepoPanelFacts) -> RepoPanelButton {
    if no_remote(facts.offer) {
        if let Some(face) = archive_face(facts) {
            if face.action == RepoPanelAction::UpdateArchive {
                if tree_is_dirty(facts) {
                    return open_to_commit();
                }
                return face;
            }
        }
        if facts.offer == RepositoryRemoteOffer::RefuseUnborn || !facts.head_born {
            return shown(
                GITHUB_CATALOG_CREATE_PUSH,
                "Commit locally before creating a GitHub repository and pushing.",
                true,
                true,
                RepoPanelAction::RefuseUnborn,
            );
        }
        return shown(
            GITHUB_CATALOG_CREATE_PUSH,
            "Create the GitHub repository and push",
            true,
            true,
            RepoPanelAction::CreateAndPush,
        );
    }
    let unknown = facts.sync.is_none();
    let checking = facts.inflight == RepoInflight::Checking || unknown;
    let create = matches!(facts.sync, Some(GithubSyncNeed::CreateAndPush));
    if checking && !create {
        return shown(
            GITHUB_CATALOG_CHECKING,
            GITHUB_CATALOG_CHECKING,
            false,
            false,
            RepoPanelAction::None,
        );
    }
    let sync = facts.sync.unwrap_or(GithubSyncNeed::Idle);
    if matches!(sync, GithubSyncNeed::Idle) && tree_is_dirty(facts) {
        return open_to_commit();
    }
    if matches!(sync, GithubSyncNeed::Idle) {
        if let Some(face) = archive_face(facts) {
            return face;
        }
    }
    let mut button = match sync {
        GithubSyncNeed::CreateAndPush => shown(
            GITHUB_CATALOG_CREATE_PUSH,
            "Create the GitHub repository and push",
            true,
            true,
            RepoPanelAction::CreateAndPush,
        ),
        GithubSyncNeed::Conflicts => shown(
            GITHUB_CATALOG_PULL_RESOLVE,
            "Resolve conflicts, then pull from GitHub",
            true,
            true,
            RepoPanelAction::ResolveConflicts,
        ),
        GithubSyncNeed::PullDirty => shown(
            pull_label(facts.behind),
            "Stage changes, then pull from GitHub",
            true,
            true,
            RepoPanelAction::StageDirty,
        ),
        GithubSyncNeed::Pull if facts.ahead > 0 => shown(
            GITHUB_CATALOG_PULL_PUSH,
            pull_push_tip(facts.behind, facts.ahead),
            true,
            true,
            RepoPanelAction::PullPush,
        ),
        GithubSyncNeed::Pull => shown(
            pull_label(facts.behind),
            pull_tip(facts.behind),
            true,
            true,
            RepoPanelAction::Pull,
        ),
        GithubSyncNeed::Push { ahead } => shown(
            push_label(ahead),
            push_tip(ahead),
            true,
            true,
            RepoPanelAction::Push,
        ),
        GithubSyncNeed::Idle => shown(
            GITHUB_SYNC_IDLE_LABEL,
            "All commits are on GitHub",
            false,
            false,
            RepoPanelAction::None,
        ),
    };
    if facts.offer == RepositoryRemoteOffer::RefuseOtherOwner
        && button.action == RepoPanelAction::Push
    {
        button.tooltip =
            "This github.com remote belongs to another account. Push still uses that remote."
                .to_string();
    }
    button
}

/// Idle copy shared with the older primary helper. Not **Repository Center**.
pub const GITHUB_SYNC_IDLE_LABEL: &str = "All commits Pushed";

#[cfg(test)]
mod tests {
    use super::*;
    use crate::github::{OPEN_TO_COMMIT_LABEL, OPEN_TO_COMMIT_TOOLTIP};
    use crate::library::NeedsWorkHint;
    use crate::pack::manifest::{
        action_labels, ARCHIVE_FIRST_LABEL, ARCHIVE_FIRST_TOOLTIP, ARCHIVE_UPDATE_LABEL,
        ARCHIVE_UPDATE_TOOLTIP,
    };

    fn linked_open() -> RepoPanelFacts {
        RepoPanelFacts {
            has_worktree: true,
            is_open: true,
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
            work: None,
        }
    }

    fn button(view: &RepoPanelView) -> &RepoPanelButton {
        &view.primary
    }

    #[test]
    fn one_fact_set_is_one_view_for_both_panels() {
        let facts = linked_open();
        let rm = repo_panel_view(&facts);
        let center = repo_panel_view(&facts);
        assert_eq!(rm, center, "RM and the Center consume the same view");
        assert_eq!(button(&rm).label, "All commits Pushed");
        assert!(!button(&rm).sensitive);
        assert_eq!(button(&rm).tooltip, "All commits are on GitHub");
        assert_eq!(rm.links.github.label, "GitHub");
        assert_eq!(rm.links.folder.label, "Local Folder");
        assert!(rm.links.github.sensitive && rm.links.folder.sensitive);
    }

    #[test]
    fn open_links_line_reads_github_and_local_folder() {
        let view = repo_panel_view(&linked_open());
        assert!(view.links.github.visible && view.links.folder.visible);
        assert_eq!(view.links.github.label, "GitHub");
        assert_eq!(view.links.folder.label, "Local Folder");
        assert!(view.links.github.sensitive && view.links.folder.sensitive);
        assert_eq!(view.links.github.action, RepoPanelAction::OpenOnGitHub);
        assert_eq!(view.links.folder.action, RepoPanelAction::OpenFolder);
        assert_eq!(view.links.github.tooltip, "Open this repository on GitHub");
        assert_eq!(view.links.folder.tooltip, "Open the repository folder");
    }

    fn closed_matches_open(mut facts: RepoPanelFacts) {
        facts.is_open = true;
        let open = repo_panel_view(&facts);
        facts.is_open = false;
        let mut closed = repo_panel_view(&facts);
        if closed.primary.action == RepoPanelAction::CreateAndPush {
            assert_eq!(closed.primary.tooltip, OPEN_THEN_CREATE_TOOLTIP);
            closed.primary.tooltip = open.primary.tooltip.clone();
        } else {
            assert_eq!(closed.primary.tooltip, open.primary.tooltip);
        }
        // The painted card matches. The gate still records which repository is open.
        assert!(!closed.gate.is_open);
        assert!(open.gate.is_open);
        closed.gate.is_open = true;
        assert_eq!(closed, open, "{facts:?}");
    }

    #[test]
    fn closed_card_matches_the_open_card() {
        let mut pull = linked_open();
        pull.sync = Some(GithubSyncNeed::Pull);
        pull.behind = 3;
        closed_matches_open(pull);

        let mut push = linked_open();
        push.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        push.ahead = 2;
        closed_matches_open(push);

        let mut conflicts = linked_open();
        conflicts.sync = Some(GithubSyncNeed::Conflicts);
        closed_matches_open(conflicts);

        let mut dirty = linked_open();
        dirty.sync = Some(GithubSyncNeed::PullDirty);
        dirty.behind = 1;
        closed_matches_open(dirty);

        let idle = linked_open();
        let idle_view = repo_panel_view(&idle);
        assert!(idle_view.primary.visible);
        assert!(!idle_view.primary.sensitive);
        assert_eq!(idle_view.primary.label, "All commits Pushed");
        assert_eq!(idle_view.primary.tooltip, "All commits are on GitHub");
        assert_eq!(idle_view.primary.action, RepoPanelAction::None);
        closed_matches_open(idle);

        let mut archive = linked_open();
        archive.archive = Some(ArchiveFreshness::NotArchived);
        archive.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        closed_matches_open(archive);

        let mut update = linked_open();
        update.archive = Some(ArchiveFreshness::OutOfDate);
        update.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        closed_matches_open(update);

        let mut create = linked_open();
        create.linked = false;
        create.offer = RepositoryRemoteOffer::CreateAndPush;
        create.sync = None;
        closed_matches_open(create);

        let mut unborn = linked_open();
        unborn.linked = false;
        unborn.offer = RepositoryRemoteOffer::RefuseUnborn;
        unborn.head_born = false;
        closed_matches_open(unborn);

        let mut checking = linked_open();
        checking.sync = None;
        checking.inflight = RepoInflight::Checking;
        closed_matches_open(checking);

        let mut signed_out = linked_open();
        signed_out.signed_in = false;
        closed_matches_open(signed_out);

        let mut pushing = linked_open();
        pushing.sync = Some(GithubSyncNeed::Push { ahead: 1 });
        pushing.ahead = 1;
        pushing.inflight = RepoInflight::Pushing;
        closed_matches_open(pushing);
    }

    #[test]
    fn pull_push_label_when_both_needed() {
        let mut both = linked_open();
        both.sync = Some(GithubSyncNeed::Pull);
        both.behind = 3;
        both.ahead = 2;
        let view = repo_panel_view(&both);
        assert_eq!(view.primary.label, GITHUB_CATALOG_PULL_PUSH);
        assert_eq!(view.primary.action, RepoPanelAction::PullPush);
        assert!(view.primary.suggested);
        assert!(view.primary.sensitive);
        closed_matches_open(both);

        let mut behind = linked_open();
        behind.sync = Some(GithubSyncNeed::Pull);
        behind.behind = 3;
        let view = repo_panel_view(&behind);
        assert_eq!(view.primary.label, "Pull 3 Commits");
        assert_eq!(view.primary.action, RepoPanelAction::Pull);

        let mut push = linked_open();
        push.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        push.ahead = 2;
        let view = repo_panel_view(&push);
        assert_eq!(view.primary.label, "Push 2 Commits");
        assert_eq!(view.primary.action, RepoPanelAction::Push);
        let again = repo_panel_view(&push);
        assert_eq!(again.primary.label, "Push 2 Commits");
        assert_eq!(again.primary.action, RepoPanelAction::Push);

        let mut dirty = linked_open();
        dirty.sync = Some(GithubSyncNeed::PullDirty);
        dirty.ahead = 2;
        dirty.behind = 2;
        let view = repo_panel_view(&dirty);
        assert_eq!(view.primary.action, RepoPanelAction::StageDirty);
        assert_eq!(view.primary.label, "Pull 2 Commits");
    }

    #[test]
    fn pull_push_tooltip_states_the_counts() {
        let tip = |behind: usize, ahead: usize| {
            let mut facts = linked_open();
            facts.sync = Some(GithubSyncNeed::Pull);
            facts.behind = behind;
            facts.ahead = ahead;
            repo_panel_view(&facts).primary.tooltip
        };
        assert_eq!(tip(3, 2), "Pull 3 commits from GitHub, then push 2 commits");
        assert_eq!(tip(1, 1), "Pull 1 commit from GitHub, then push 1 commit");
        assert_eq!(
            tip(0, 2),
            "Pull new commits from GitHub, then push 2 commits"
        );
        let capped = UNPUBLISHED_AHEAD_CAP + 51;
        assert_eq!(
            tip(capped, capped),
            format!(
                "Pull {UNPUBLISHED_AHEAD_CAP}+ commits from GitHub, then push {UNPUBLISHED_AHEAD_CAP}+ commits"
            )
        );
    }

    #[test]
    fn panel_view_covers_the_locked_rows() {
        let mut pull = linked_open();
        pull.sync = Some(GithubSyncNeed::Pull);
        pull.behind = 3;
        pull.archive = Some(ArchiveFreshness::NotArchived);
        pull.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let view = repo_panel_view(&pull);
        assert_eq!(view.primary.label, "Pull 3 Commits");
        assert_eq!(view.primary.tooltip, "Pull 3 commits from GitHub");
        assert_eq!(view.primary.action, RepoPanelAction::Pull);
        assert!(view.primary.sensitive && view.primary.suggested);

        let mut push = linked_open();
        push.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        push.ahead = 2;
        let view = repo_panel_view(&push);
        assert_eq!(view.primary.label, "Push 2 Commits");
        assert_eq!(view.primary.tooltip, "Push 2 commits to GitHub");
        assert_eq!(view.primary.action, RepoPanelAction::Push);

        let mut dirty = linked_open();
        dirty.sync = Some(GithubSyncNeed::PullDirty);
        dirty.behind = 1;
        let view = repo_panel_view(&dirty);
        assert_eq!(view.primary.action, RepoPanelAction::StageDirty);
        assert_eq!(view.primary.tooltip, "Stage changes, then pull from GitHub");

        let mut conflicts = linked_open();
        conflicts.sync = Some(GithubSyncNeed::Conflicts);
        let view = repo_panel_view(&conflicts);
        assert_eq!(view.primary.label, "Resolve conflicts");
        assert_eq!(view.primary.action, RepoPanelAction::ResolveConflicts);

        let mut closed = linked_open();
        closed.is_open = false;
        let view = repo_panel_view(&closed);
        assert!(view.primary.visible);
        assert!(!view.primary.sensitive);
        assert_eq!(view.primary.label, "All commits Pushed");
        assert_eq!(view.primary.action, RepoPanelAction::None);
        assert!(!view.clone_repo.visible);
        assert!(!view.sign_in.visible);

        let mut push_closed = closed.clone();
        push_closed.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        push_closed.ahead = 2;
        let view = repo_panel_view(&push_closed);
        assert_eq!(view.primary.action, RepoPanelAction::Push);
        assert_eq!(view.primary.label, "Push 2 Commits");

        let mut cloud = linked_open();
        cloud.has_worktree = false;
        cloud.is_open = false;
        cloud.cloud_only = true;
        let view = repo_panel_view(&cloud);
        assert!(view.clone_repo.visible && view.clone_archive.visible);
        assert!(!view.overflow_visible);
        assert!(!view.logo_action);
        assert!(view.links.github.sensitive);
        assert!(!view.links.folder.sensitive);
        assert_eq!(view.links.github.action, RepoPanelAction::OpenOnGitHub);
        assert_eq!(view.links.folder.action, RepoPanelAction::OpenFolder);
        assert_eq!(
            view.links.folder.tooltip,
            "This repository is not on this computer"
        );

        let mut local = linked_open();
        local.linked = false;
        local.is_open = false;
        local.offer = RepositoryRemoteOffer::CreateAndPush;
        local.archive = Some(ArchiveFreshness::NotArchived);
        local.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let view = repo_panel_view(&local);
        let center = repo_panel_view(&local);
        assert_eq!(view, center);
        assert!(view.primary.visible);
        assert!(view.primary.suggested);
        assert_eq!(view.primary.label, "Create & Push");
        assert_eq!(view.primary.tooltip, OPEN_THEN_CREATE_TOOLTIP);
        assert_eq!(view.primary.action, RepoPanelAction::CreateAndPush);
        assert!(view.links.github.visible && view.links.folder.visible);
        assert!(!view.links.github.sensitive);
        assert!(view.links.folder.sensitive);
        assert_eq!(view.links.github.label, "GitHub");
        assert_eq!(view.links.folder.label, "Local Folder");
        assert_eq!(view.links.github.action, RepoPanelAction::OpenOnGitHub);
        assert_eq!(view.links.folder.action, RepoPanelAction::OpenFolder);
        assert_eq!(
            view.links.github.tooltip,
            "This repository has no GitHub remote"
        );
        assert_eq!(view.links.folder.tooltip, "Open the repository folder");

        let mut unborn_closed = local.clone();
        unborn_closed.offer = RepositoryRemoteOffer::RefuseUnborn;
        unborn_closed.head_born = false;
        let view = repo_panel_view(&unborn_closed);
        assert_eq!(view, repo_panel_view(&unborn_closed));
        assert!(view.primary.visible);
        assert_eq!(view.primary.action, RepoPanelAction::RefuseUnborn);
        assert!(!view.sign_in.visible);

        let mut signed_out_closed = local.clone();
        signed_out_closed.signed_in = false;
        signed_out_closed.offer = RepositoryRemoteOffer::SignInFirst;
        let view = repo_panel_view(&signed_out_closed);
        assert_eq!(view, repo_panel_view(&signed_out_closed));
        assert!(view.sign_in.visible);
        assert!(!view.primary.visible);
        assert_eq!(view.sign_in.label, "Sign in with GitHub");

        let mut update_closed = local.clone();
        update_closed.archive = Some(ArchiveFreshness::OutOfDate);
        update_closed.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let view = repo_panel_view(&update_closed);
        assert!(view.primary.visible);
        assert_eq!(view.primary.action, RepoPanelAction::UpdateArchive);
        assert_eq!(view.primary.label, ARCHIVE_UPDATE_LABEL);

        local.is_open = true;
        let view = repo_panel_view(&local);
        assert_eq!(view.primary.label, "Create & Push");
        assert_eq!(
            view.primary.tooltip,
            "Create the GitHub repository and push"
        );
        assert_eq!(view.primary.action, RepoPanelAction::CreateAndPush);

        let mut unborn = local.clone();
        unborn.offer = RepositoryRemoteOffer::RefuseUnborn;
        unborn.head_born = false;
        let view = repo_panel_view(&unborn);
        assert_eq!(view.primary.action, RepoPanelAction::RefuseUnborn);

        let mut foreign = linked_open();
        foreign.linked = false;
        foreign.offer = RepositoryRemoteOffer::PullPush;
        foreign.sync = Some(GithubSyncNeed::Push { ahead: 1 });
        foreign.ahead = 1;
        let view = repo_panel_view(&foreign);
        assert_eq!(view.primary.action, RepoPanelAction::Push);
        assert_ne!(view.primary.action, RepoPanelAction::CreateAndPush);
        assert!(!view.links.github.sensitive);
        assert!(view.links.folder.sensitive);
        assert_eq!(view.links.folder.action, RepoPanelAction::OpenFolder);

        let mut signed_out = linked_open();
        signed_out.signed_in = false;
        let view = repo_panel_view(&signed_out);
        assert!(view.sign_in.visible);
        assert!(!view.primary.visible);
        assert_eq!(view.sign_in.label, "Sign in with GitHub");

        let mut pulling = linked_open();
        pulling.sync = Some(GithubSyncNeed::Pull);
        pulling.inflight = RepoInflight::Pulling;
        let view = repo_panel_view(&pulling);
        assert_eq!(view.progress, Some("Pulling…"));
        assert!(!view.primary.sensitive);

        let mut pushing = linked_open();
        pushing.sync = Some(GithubSyncNeed::Push { ahead: 1 });
        pushing.inflight = RepoInflight::Pushing;
        let view = repo_panel_view(&pushing);
        assert_eq!(view.progress, Some("Pushing…"));
        assert!(!view.primary.sensitive);

        let mut creating = local.clone();
        creating.inflight = RepoInflight::Creating;
        let view = repo_panel_view(&creating);
        assert_eq!(view.progress, Some("Creating…"));
        assert!(!view.primary.sensitive);

        let mut missing = linked_open();
        missing.archive = Some(ArchiveFreshness::NotArchived);
        missing.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let view = repo_panel_view(&missing);
        assert_eq!(view.primary.label, ARCHIVE_FIRST_LABEL);
        assert_eq!(view.primary.tooltip, ARCHIVE_FIRST_TOOLTIP);
        assert_eq!(view.primary.action, RepoPanelAction::Archive);

        let mut stale = linked_open();
        stale.archive = Some(ArchiveFreshness::OutOfDate);
        stale.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let view = repo_panel_view(&stale);
        assert_eq!(view.primary.label, ARCHIVE_UPDATE_LABEL);
        assert_eq!(view.primary.tooltip, ARCHIVE_UPDATE_TOOLTIP);
        assert_eq!(view.primary.action, RepoPanelAction::UpdateArchive);

        let current = repo_panel_view(&linked_open());
        assert_eq!(current.primary.action, RepoPanelAction::None);
        assert_eq!(current.archive, Some(ArchiveFreshness::Current));

        let mut push_current = linked_open();
        push_current.sync = Some(GithubSyncNeed::Push { ahead: 4 });
        push_current.ahead = 4;
        push_current.archive = Some(ArchiveFreshness::Current);
        let view = repo_panel_view(&push_current);
        assert_eq!(view.primary.label, "Push 4 Commits");
        assert_eq!(view.primary.action, RepoPanelAction::Push);
        assert!(view.primary.suggested && view.primary.sensitive);

        let mut update_beats_create = local.clone();
        update_beats_create.archive = Some(ArchiveFreshness::OutOfDate);
        update_beats_create.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let view = repo_panel_view(&update_beats_create);
        assert_eq!(view.primary.action, RepoPanelAction::UpdateArchive);
    }

    #[test]
    fn first_archive_reads_archive_locally() {
        let mut facts = linked_open();
        facts.archive = Some(ArchiveFreshness::NotArchived);
        facts.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let view = repo_panel_view(&facts);
        assert_eq!(view.primary.label, "Archive locally");
        assert_eq!(view.primary.action, RepoPanelAction::Archive);
        assert!(view.primary.suggested);
        assert_eq!(
            view.primary.tooltip,
            "Write this repository to a zip in the archives folder"
        );

        facts.archive = Some(ArchiveFreshness::OutOfDate);
        facts.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let view = repo_panel_view(&facts);
        assert_eq!(view.primary.label, "Update Archive");
        assert_eq!(view.primary.action, RepoPanelAction::UpdateArchive);
        assert_eq!(
            view.primary.tooltip,
            "Rewrite this repository's out-of-date zip"
        );

        assert_eq!(
            action_labels(ArchiveFreshness::NotArchived).archive,
            Some("Archive locally")
        );
        let menu = crate::window::archive_menu_view(ArchiveFreshness::NotArchived, None);
        let (label, _) = menu.archive.expect("archive row");
        assert_eq!(label, "Archive locally");
    }

    #[test]
    fn archive_action_not_chosen_by_label_text() {
        let mut facts = linked_open();
        facts.archive = Some(ArchiveFreshness::OutOfDate);
        facts.archive_offer = Some("any other text");
        let stale = repo_panel_view(&facts).primary;
        assert_eq!(stale.action, RepoPanelAction::UpdateArchive);
        assert_eq!(stale.label, "any other text");

        facts.archive = Some(ArchiveFreshness::NotArchived);
        facts.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let first = repo_panel_view(&facts).primary;
        assert_eq!(first.action, RepoPanelAction::Archive);
        assert_eq!(first.label, ARCHIVE_UPDATE_LABEL);

        let mut local = linked_open();
        local.linked = false;
        local.offer = RepositoryRemoteOffer::CreateAndPush;
        local.archive = Some(ArchiveFreshness::OutOfDate);
        local.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        let update = repo_panel_view(&local).primary;
        assert_eq!(update.action, RepoPanelAction::UpdateArchive);
        assert_ne!(update.action, RepoPanelAction::CreateAndPush);

        local.archive = Some(ArchiveFreshness::NotArchived);
        local.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let create = repo_panel_view(&local).primary;
        assert_eq!(create.action, RepoPanelAction::CreateAndPush);

        let src = include_str!("panel.rs");
        let prod = src.split("#[cfg(test)]").next().expect("production");
        assert!(!prod.contains("Update Archive"));
        assert!(!prod.contains("Archive locally"));
        assert!(!prod.contains("== Some(\""));
    }

    fn assert_open_to_commit(facts: &RepoPanelFacts) {
        let button = repo_panel_view(facts).primary;
        assert_eq!(button.label, OPEN_TO_COMMIT_LABEL);
        assert_eq!(button.action, RepoPanelAction::OpenToCommit);
        assert_eq!(button.tooltip, OPEN_TO_COMMIT_TOOLTIP);
        assert!(button.suggested);
        assert!(button.sensitive);
    }

    #[test]
    fn dirty_idle_opens_to_commit() {
        let mut linked = linked_open();
        linked.work = Some(NeedsWorkHint::Dirty);
        linked.archive = Some(ArchiveFreshness::NotArchived);
        linked.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        assert_open_to_commit(&linked);

        linked.archive = Some(ArchiveFreshness::OutOfDate);
        linked.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        assert_open_to_commit(&linked);

        linked.archive = Some(ArchiveFreshness::Current);
        linked.archive_offer = None;
        assert_open_to_commit(&linked);

        let mut local = linked_open();
        local.offer = RepositoryRemoteOffer::CreateAndPush;
        local.linked = false;
        local.sync = None;
        local.work = Some(NeedsWorkHint::Dirty);
        local.archive = Some(ArchiveFreshness::OutOfDate);
        local.archive_offer = Some(ARCHIVE_UPDATE_LABEL);
        assert_open_to_commit(&local);

        local.archive = Some(ArchiveFreshness::NotArchived);
        local.archive_offer = Some(ARCHIVE_FIRST_LABEL);
        let create = repo_panel_view(&local).primary;
        assert_eq!(create.action, RepoPanelAction::CreateAndPush);
        assert_eq!(create.label, GITHUB_CATALOG_CREATE_PUSH);

        for work in [Some(NeedsWorkHint::Clean), None] {
            let mut idle = linked_open();
            idle.work = work;
            idle.archive = Some(ArchiveFreshness::NotArchived);
            idle.archive_offer = Some(ARCHIVE_FIRST_LABEL);
            let archived = repo_panel_view(&idle).primary;
            assert_eq!(archived.action, RepoPanelAction::Archive);
            assert_eq!(archived.label, ARCHIVE_FIRST_LABEL);

            idle.archive = Some(ArchiveFreshness::Current);
            idle.archive_offer = None;
            let pushed = repo_panel_view(&idle).primary;
            assert_eq!(pushed.label, GITHUB_SYNC_IDLE_LABEL);
            assert_eq!(pushed.action, RepoPanelAction::None);
            assert!(!pushed.sensitive);

            let mut plain = linked_open();
            plain.work = work;
            plain.offer = RepositoryRemoteOffer::CreateAndPush;
            plain.linked = false;
            plain.sync = None;
            plain.archive = Some(ArchiveFreshness::NotArchived);
            plain.archive_offer = Some(ARCHIVE_FIRST_LABEL);
            let created = repo_panel_view(&plain).primary;
            assert_eq!(created.action, RepoPanelAction::CreateAndPush);
            assert_eq!(created.label, GITHUB_CATALOG_CREATE_PUSH);
        }
    }

    #[test]
    fn dirty_keeps_sync_priority() {
        let mut facts = linked_open();
        facts.work = Some(NeedsWorkHint::Dirty);

        facts.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        facts.ahead = 2;
        let push = repo_panel_view(&facts).primary;
        assert_eq!(push.label, "Push 2 Commits");
        assert_eq!(push.action, RepoPanelAction::Push);

        facts.sync = Some(GithubSyncNeed::Pull);
        facts.ahead = 0;
        facts.behind = 1;
        let pull = repo_panel_view(&facts).primary;
        assert_eq!(pull.label, "Pull 1 Commit");
        assert_eq!(pull.action, RepoPanelAction::Pull);

        facts.ahead = 2;
        facts.behind = 1;
        let both = repo_panel_view(&facts).primary;
        assert_eq!(both.label, GITHUB_CATALOG_PULL_PUSH);
        assert_eq!(both.action, RepoPanelAction::PullPush);

        facts.sync = Some(GithubSyncNeed::PullDirty);
        facts.behind = 1;
        let stage = repo_panel_view(&facts).primary;
        assert_eq!(stage.label, "Pull 1 Commit");
        assert_eq!(stage.action, RepoPanelAction::StageDirty);

        facts.sync = Some(GithubSyncNeed::Conflicts);
        let conflicts = repo_panel_view(&facts).primary;
        assert_eq!(conflicts.label, GITHUB_CATALOG_PULL_RESOLVE);
        assert_eq!(conflicts.action, RepoPanelAction::ResolveConflicts);

        facts.sync = Some(GithubSyncNeed::CreateAndPush);
        let create = repo_panel_view(&facts).primary;
        assert_eq!(create.label, GITHUB_CATALOG_CREATE_PUSH);
        assert_eq!(create.action, RepoPanelAction::CreateAndPush);

        facts.sync = None;
        facts.inflight = RepoInflight::Checking;
        let checking = repo_panel_view(&facts).primary;
        assert_eq!(checking.label, GITHUB_CATALOG_CHECKING);
        assert_eq!(checking.action, RepoPanelAction::None);
        assert!(!checking.sensitive);
    }

    #[test]
    fn slot_face_is_one_per_state() {
        let offers = [
            RepositoryRemoteOffer::PullPush,
            RepositoryRemoteOffer::CreateAndPush,
            RepositoryRemoteOffer::RefuseUnborn,
        ];
        let syncs = [
            None,
            Some(GithubSyncNeed::Idle),
            Some(GithubSyncNeed::Pull),
            Some(GithubSyncNeed::Push { ahead: 1 }),
            Some(GithubSyncNeed::CreateAndPush),
            Some(GithubSyncNeed::Conflicts),
            Some(GithubSyncNeed::PullDirty),
        ];
        let inflight = [
            RepoInflight::Idle,
            RepoInflight::Checking,
            RepoInflight::Pulling,
            RepoInflight::Pushing,
            RepoInflight::Creating,
            RepoInflight::Archiving,
        ];
        for has_worktree in [false, true] {
            for is_open in [false, true] {
                for cloud_only in [false, true] {
                    for signed_in in [false, true] {
                        for offer in offers {
                            for sync in syncs {
                                for inflight in inflight {
                                    let facts = RepoPanelFacts {
                                        has_worktree,
                                        is_open,
                                        offer,
                                        linked: has_worktree && !cloud_only,
                                        cloud_only,
                                        head_born: true,
                                        sync,
                                        ahead: 1,
                                        behind: 1,
                                        signed_in,
                                        inflight,
                                        archive: Some(ArchiveFreshness::Current),
                                        archive_offer: None,
                                        about_fetching: false,
                                        work: None,
                                    };
                                    let view = repo_panel_view(&facts);
                                    let visible = [
                                        view.primary.visible,
                                        view.clone_repo.visible,
                                        view.sign_in.visible,
                                    ]
                                    .into_iter()
                                    .filter(|on| *on)
                                    .count();
                                    assert!(
                                        visible <= 1,
                                        "more than one action: {facts:?} {view:?}"
                                    );
                                    let face = slot_face(&view, false);
                                    if view.progress.is_some() {
                                        assert_eq!(face, SlotFace::Progress);
                                    }
                                    if facts.cloud_only
                                        && view.progress.is_none()
                                        && !view.sign_in.visible
                                    {
                                        assert_eq!(face, SlotFace::Clone);
                                    }
                                    if !facts.cloud_only {
                                        assert_ne!(face, SlotFace::Clone);
                                        assert!(!view.clone_repo.visible);
                                    }
                                    let create_closed = facts.has_worktree
                                        && !facts.is_open
                                        && !facts.cloud_only
                                        && facts.signed_in
                                        && facts.head_born
                                        && facts.offer == RepositoryRemoteOffer::CreateAndPush
                                        && matches!(
                                            facts.inflight,
                                            RepoInflight::Idle | RepoInflight::Checking
                                        );
                                    if facts.has_worktree && !facts.cloud_only {
                                        assert_ne!(
                                            face,
                                            SlotFace::Empty,
                                            "a worktree is never an empty slot: {facts:?}"
                                        );
                                    }
                                    if facts.has_worktree && !facts.is_open && !facts.cloud_only {
                                        assert!(
                                            matches!(
                                                face,
                                                SlotFace::SignIn
                                                    | SlotFace::Primary
                                                    | SlotFace::Progress
                                            ),
                                            "closed worktree face: {facts:?} {face:?}"
                                        );
                                    }
                                    if facts.has_worktree
                                        && !facts.signed_in
                                        && view.progress.is_none()
                                    {
                                        assert_eq!(face, SlotFace::SignIn);
                                    }
                                    if create_closed {
                                        assert!(view.primary.visible);
                                        assert!(view.primary.suggested);
                                        assert_eq!(
                                            view.primary.action,
                                            RepoPanelAction::CreateAndPush
                                        );
                                        assert_eq!(view.primary.tooltip, OPEN_THEN_CREATE_TOOLTIP);
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
        let mut cloned = linked_open();
        cloned.is_open = false;
        assert_ne!(slot_face(&repo_panel_view(&cloned), false), SlotFace::Clone);
        cloned.is_open = true;
        assert_ne!(slot_face(&repo_panel_view(&cloned), false), SlotFace::Clone);
    }
}
