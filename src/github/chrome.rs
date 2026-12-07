//! GitHub protocol leaf. Types and errors live in `mod.rs`.
//!
//! Account copy (primary-menu GitHub catalog label; Repository Center window
//! title `GITHUB_CENTER`; GitHub-tab Repository Management
//! `REPOSITORY_MANAGEMENT`; invalid-session toast `GITHUB_SESSION_INVALID_TOAST`
//! (a saved token that cannot be renewed `github_saved_session_is_unrecoverable`,
//! or a presented token GitHub still rejects after one refresh;
//! `github_git_error_is_bad_credentials` does not treat `4010` as `401`; a
//! dropped connection is `github_git_error_is_connection_lost`; idle copy is
//! All commits Pushed; choice labels
//! are Local `CONFLICT_USE_LOCAL` and Pull `CONFLICT_USE_PULL`; Use Both shows
//! `both_order_icon` (`CONFLICT_ORDER_NEWEST_ICON` / `CONFLICT_ORDER_OLDEST_ICON`)
//! beside Newest `CONFLICT_BOTH_NEWEST` and Oldest `CONFLICT_BOTH_OLDEST`); Fix
//! sign-in error `GITHUB_FIX_SIGN_IN`; Sign in / Sign out; signed out, Sign in
//! with GitHub replaces the primary (`repo_panel_view`); GitHub Account off
//! hides that button; `github_clean_account_visible` stays open whenever nothing
//! is left to commit), `github_noreply_identity`, picker match, Ctrl+O catalog
//! button visibility, catalog initial slug (keep / opened worktree / first);
//! local row when the open worktree is not listed (`github_catalog_show_local_row`,
//! On this computer / Local Repository / Create & Push); clean GitHub tab keeps
//! Repository Management open (`github_clean_account_visible`); On device /
//! Cloud stored row copy,
//! suffix icon names (`document-open-symbolic` / `folder-download-symbolic`;
//! `object-select-symbolic` remains the archive on-device mark);
//! list rows light up only when unpublished
//! ahead is greater than zero (`github_catalog_row_push_highlight`); click still
//! uses `github_sync_plan`; catalog primary labels (Checking for updates /
//! Pull; Pull complete; Refresh / Refreshing; view-refresh-symbolic; Pull left
//! conflicts / Resolve conflicts (body names Local Commit Data and Pull Commit
//! Data; Hunk selection is `CONFLICT_HUNK_SELECTION`; Use Local, Use Both, and
//! Use Pull are `CONFLICT_USE_LOCAL`, `CONFLICT_USE_BOTH`, and
//! `CONFLICT_USE_PULL`; Result pane combines one marker block at a time); Cannot
//! pull / Stage for commit when dirty (dialog is two thirds of the previous
//! width); `merge_open_followup` sends a dirty open merge with no conflicted
//! files to Cannot pull, and a clean one continues Pull (`Continue`) instead of
//! an empty Resolve conflicts or a commit dialog), clone confirm body
//! (destination only), `PublishNeed` / after-create / name-taken status, Create
//! Name `selection-mode-symbolic` / `action-unavailable-symbolic` marks
//! (taken/invalid copy is the icon tooltip), `GithubSyncNeed` / `github_sync_plan`
//! (CreateAndPush / Conflicts / PullDirty / Pull / Push / Idle; account primary
//! paints from this plan; check allow UserAction|FirstEnter on first cover open,
//! Repository Center Refresh, and the Repository Management refresh icon; that check
//! may fetch without merging when the tip is not local so Pull N Commits is
//! exact; Pull allow UserConfirm; Stage for commit continue), About network
//! allow (slide-down or catalog select), catalog `ls-remote` allow (one check
//! when a cloned repository is viewed); Pull N Commits / Push N Commits on the
//! details button and the account primary, Create Name GET allow
//! (`github_check_repo_name_is_allowed` is `UserConfirm` only: typing a name in
//! the open publish dialog is that confirm), Refresh missing-remote check
//! (`github_refresh_missing_repo_is_allowed`, `github_refresh_deleted_candidates`;
//! 404 on Refresh or first catalog open), browser URIs.

use super::*;

/// Copy icon beside the device-flow code. Not a Versions copy control.
#[must_use]
pub fn github_device_code_copy_icon() -> &'static str {
    "edit-copy-symbolic"
}

/// Public OAuth App client ID shipped with Git Manager.
/// A packager may pass a different non-empty `GIT_MANAGER_GITHUB_CLIENT_ID`.
/// An empty build option does not remove this ID.
pub const BAKED_GITHUB_CLIENT_ID: &str = "Ov23liRGb8Rk9DSLDwQY";

/// Build-time client ID. Empty or missing env keeps [`BAKED_GITHUB_CLIENT_ID`].
#[must_use]
pub fn client_id_from_build(env_value: Option<&str>) -> &str {
    match env_value.map(str::trim) {
        Some(id) if !id.is_empty() => id,
        _ => BAKED_GITHUB_CLIENT_ID,
    }
}

/// Client ID compiled into this binary.
#[must_use]
pub fn compile_time_client_id() -> &'static str {
    client_id_from_build(option_env!("GIT_MANAGER_GITHUB_CLIENT_ID"))
}

/// Public client ID for device flow. The baked or packager ID wins.
/// A saved ID is used only when the binary has none. Preferences does not show a field.
#[must_use]
pub fn resolve_client_id(compile_time: &str, stored: &str) -> String {
    let compile_time = compile_time.trim();
    if !compile_time.is_empty() {
        return compile_time.to_string();
    }
    stored.trim().to_string()
}

/// Primary-menu account chrome (T12). Login is a public string, never a token.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AccountChrome {
    /// Empty / whitespace login: show Sign in.
    SignedOut,
    /// Non-empty trimmed login: show identity + Sign out.
    SignedIn {
        /// Public GitHub login (not a token).
        login: String,
    },
}

impl AccountChrome {
    /// Menu label when signed out.
    pub const SIGN_IN_LABEL: &'static str = "Sign in with GitHub";
    /// Account page when the open worktree has no github.com remote.
    #[cfg(test)]
    pub const SIGN_IN_OPTIONAL_LABEL: &'static str = "Sign in with GitHub (optional)";
    /// Menu label when signed in.
    pub const SIGN_OUT_LABEL: &'static str = "Sign out";
    /// Primary-menu catalog item. Always shown, including signed out.
    pub const CATALOG_LABEL: &'static str = "Repository Center…";
    /// Short label on the repository-list toolbar control.
    pub const CENTER_LABEL: &'static str = "Center";
    /// Catalog window title, shortcut overlay, and the current-repo tab button.
    pub const GITHUB_CENTER: &'static str = "Repository Center";
    /// GitHub-tab header. Opens the account page (Ctrl+Shift+G).
    pub const REPOSITORY_MANAGEMENT: &'static str = "Repository Management";
    /// Toast when GitHub rejects the saved session. Clicking it opens Repository Center.
    pub const GITHUB_SESSION_INVALID_TOAST: &'static str =
        "GitHub session is invalid. Sign out and Sign in again.";
    /// Repository Center header button after that toast.
    pub const GITHUB_FIX_SIGN_IN: &'static str = "Fix sign-in";
    /// Confirm heading before the device-code sign-in dialog.
    pub const GITHUB_FIX_SIGN_IN_HEADING: &'static str = "Sign out and sign in";
    /// Confirm body. The dialog uses the same alert sizing as Sign in with GitHub.
    pub const GITHUB_FIX_SIGN_IN_BODY: &'static str =
        "GitHub rejected this session. Sign out, then sign in again.";
    /// Confirm action. Signs out, then opens the sign-in dialog.
    pub const GITHUB_FIX_SIGN_IN_CONFIRM: &'static str = "Sign out and sign in";

    /// “Signed in as {login}”. `login` is not a secret.
    #[must_use]
    pub fn signed_in_label(login: &str) -> String {
        format!("Signed in as {login}")
    }
}

/// Local Git identity from a signed-in login (`login@users.noreply.github.com`).
///
/// Used when a clone has no `user.name` so stash/commit/merge can sign.
#[must_use]
pub fn github_noreply_identity(login: &str) -> Option<(String, String)> {
    let login = login.trim();
    if login.is_empty() {
        return None;
    }
    let email = format!("{login}@users.noreply.github.com");
    crate::git::normalize_git_identity(login, &email)
}

/// Signed in only when a token is stored and the public login is set.
#[must_use]
pub fn github_signed_in(has_token: bool, login: &str) -> bool {
    has_token && !login.trim().is_empty()
}

/// Empty / whitespace → [`AccountChrome::SignedOut`]. Non-empty trimmed → signed in.
#[must_use]
pub fn account_chrome(login: &str) -> AccountChrome {
    let login = login.trim();
    if login.is_empty() {
        AccountChrome::SignedOut
    } else {
        AccountChrome::SignedIn {
            login: login.to_string(),
        }
    }
}

/// Owner/name of a github.com remote. Public path, not a secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoRef {
    /// Repository owner (user or org).
    pub owner: String,
    /// Repository name (no `.git` suffix).
    pub name: String,
}

impl GithubRepoRef {
    /// `owner/name` as shown in the GitHub home.
    #[must_use]
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }
}

/// Copy for the GitHub workspace (T13–T14). Built from GSettings login and
/// local remotes only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GitHubHomeCopy {
    /// Empty login: Sign in CTA. Strings must not look like tokens.
    SignedOut {
        /// StatusPage title.
        title: String,
        /// StatusPage description.
        description: String,
        /// Button / action label.
        action: String,
    },
    /// Non-empty login: identity plus optional github.com remote.
    SignedIn {
        /// StatusPage title (`Signed in as {login}`).
        title: String,
        /// StatusPage description (remote slug or none).
        description: String,
    },
}

/// Opening GitHub mode paints local state only. Never device-flow,
/// poll, `GET /user`, `GET /user/repos`, `POST /user/repos`, pulls, issues, clone, or refresh.
#[must_use]
pub fn github_mode_enter_uses_transport() -> bool {
    false
}

/// Opening the repository list paints from the in-memory GitHub list only.
/// Never `GET /user/repos`, clone, or fetch (T8).
#[must_use]
#[allow(dead_code)] // deny catalog: SECURITY forbids sockets on picker open
pub fn github_picker_open_uses_transport() -> bool {
    false
}

/// Why the UI asked to list GitHub repos or clone one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubNetworkReason {
    /// User confirmed Clone, Create, or Push in a dialog (T10, T11, T17).
    UserConfirm,
    /// User invoked Fetch, or Push diagnostic fetch (T5, T17).
    UserAction,
    /// User clicked Refresh on the GitHub pane.
    UserRefresh,
    /// User finished Sign in. Filling `.git-mgr` GitHub cache is part of that action.
    SignIn,
    /// First click on the Pull requests row when the list is empty (T14).
    FirstEnter,
    /// Opening a local repository.
    #[allow(dead_code)] // deny catalog: tests construct; product must never allow
    OpenRepo,
    /// GFileMonitor / idle timer.
    #[allow(dead_code)] // deny catalog: tests construct; product must never allow
    Timer,
    /// Switching to GitHub mode.
    #[allow(dead_code)] // deny catalog: tests construct; product must never allow
    ModeEnter,
    /// Opening the Ctrl+O repository picker (library-v3 T8).
    #[allow(dead_code)] // deny catalog: tests construct; product must never allow
    PickerOpen,
}

/// Clone runs only after an explicit confirm (T10).
#[must_use]
pub fn github_clone_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// Repository list (`GET /user/repos`, installation repositories, and
/// GraphQL private viewer repositories) runs on pane Refresh or first open
/// of the Ctrl+O GitHub catalog, not on picker open or mode enter.
#[must_use]
pub fn github_list_repos_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh
            | GithubNetworkReason::FirstEnter
            | GithubNetworkReason::SignIn
    )
}

/// `GET /repos/{owner}/{name}` for a local remote missing from a completed
/// account list. Refresh and the first catalog open only. Not tab enter,
/// sign-in, picker open, or a timer.
#[must_use]
pub fn github_refresh_missing_repo_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh | GithubNetworkReason::FirstEnter
    )
}

/// Create runs only after an explicit confirm (T11).
#[must_use]
pub fn github_create_repo_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// Organization list for the publish dialog Owner field. Same confirm gate as create.
#[must_use]
pub fn github_list_orgs_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// One Repository Center heading and the repository indexes under it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubOwnerSection {
    /// Owner login as first seen in the repository list.
    pub owner: String,
    /// Indexes into the list passed to [`github_owner_sections`].
    pub indexes: Vec<usize>,
}

/// Group repository owners for Repository Center.
///
/// The signed-in login is the first heading when that account has a row.
/// Other owners follow in case-insensitive name order. Rows keep their
/// incoming order inside an owner. A blank owner is skipped.
#[must_use]
pub fn github_owner_sections(owners: &[impl AsRef<str>], login: &str) -> Vec<GithubOwnerSection> {
    let mut sections: Vec<GithubOwnerSection> = Vec::new();
    for (index, owner) in owners.iter().enumerate() {
        let owner = owner.as_ref().trim();
        if owner.is_empty() {
            continue;
        }
        if let Some(section) = sections
            .iter_mut()
            .find(|section| section.owner.eq_ignore_ascii_case(owner))
        {
            section.indexes.push(index);
        } else {
            sections.push(GithubOwnerSection {
                owner: owner.to_string(),
                indexes: vec![index],
            });
        }
    }
    let login = login.trim();
    if !login.is_empty() {
        if let Some(pos) = sections
            .iter()
            .position(|section| section.owner.eq_ignore_ascii_case(login))
        {
            let signed_in = sections.remove(pos);
            sections.insert(0, signed_in);
        }
    }
    let rest = if sections
        .first()
        .is_some_and(|section| section.owner.eq_ignore_ascii_case(login))
    {
        1
    } else {
        0
    };
    sections[rest..].sort_by(|left, right| {
        left.owner
            .to_ascii_lowercase()
            .cmp(&right.owner.to_ascii_lowercase())
    });
    sections
}

/// Owner menu: the signed-in login first, then organizations they belong to.
///
/// Blank and non-path-segment names are dropped. The login is not repeated
/// when it also appears in `orgs`.
#[must_use]
pub fn github_publish_owners(login: &str, orgs: &[String]) -> Vec<String> {
    let mut owners = Vec::new();
    let login = login.trim();
    if github_path_segment(login) {
        owners.push(login.to_string());
    }
    for org in orgs {
        let org = org.trim();
        if !github_path_segment(org) {
            continue;
        }
        if owners.iter().any(|have| have.eq_ignore_ascii_case(org)) {
            continue;
        }
        owners.push(org.to_string());
    }
    owners
}

/// PR list runs on Refresh or first enter of the PR row, not a timer (T14).
#[must_use]
pub fn github_list_pulls_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh | GithubNetworkReason::FirstEnter
    )
}

/// Issue list runs on Refresh or first enter, not a timer (same shell as T14).
#[must_use]
pub fn github_list_issues_is_allowed(reason: GithubNetworkReason) -> bool {
    github_list_pulls_is_allowed(reason)
}

/// Account-page About (`GET /repos/…`) runs on first open of the slide-down,
/// first select of a Ctrl+Shift+O catalog row, sign-in cache fill, or an
/// explicit Refresh. Not tab enter, picker open, or a timer.
#[must_use]
pub fn github_get_repo_about_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserRefresh
            | GithubNetworkReason::FirstEnter
            | GithubNetworkReason::SignIn
    )
}

/// About description `PATCH` runs after Edit → Save (UserConfirm). Not on
/// open, timer, or mode enter.
#[must_use]
pub fn github_update_repo_about_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// `GET /repos/{owner}/{name}` to refuse a duplicate Create name.
///
/// `UserConfirm` only. Typing a name in the open publish dialog is that confirm.
#[must_use]
pub fn github_check_repo_name_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// Fetch/Push/confirmed Clone may use OAuth git HTTPS only from explicit UI (T17).
#[must_use]
pub fn github_oauth_git_https_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserConfirm | GithubNetworkReason::UserAction
    )
}

/// `POST grant_type=refresh_token` only for an explicit GitHub action.
///
/// Open, timers, tab enter, and FileMonitor stay offline. A rejected refresh
/// token is not deleted here.
#[must_use]
pub fn github_refresh_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserConfirm
            | GithubNetworkReason::UserAction
            | GithubNetworkReason::UserRefresh
            | GithubNetworkReason::SignIn
            | GithubNetworkReason::FirstEnter
    )
}

/// One `ls-remote` when a cloned repository is shown in GitHub repositories
/// (UserAction / FirstEnter). Not the whole list, picker open, tab enter,
/// timers, or FileMonitor.
#[must_use]
pub fn github_catalog_update_check_is_allowed(reason: GithubNetworkReason) -> bool {
    matches!(
        reason,
        GithubNetworkReason::UserAction | GithubNetworkReason::FirstEnter
    )
}

/// Account slide-down `ls-remote` (Ctrl+Shift+G / opening the cover). Same
/// allowlist as the one catalog view check. Not picker open, tab enter, or timers.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))] // S3 wires the account primary
pub fn github_sync_check_is_allowed(reason: GithubNetworkReason) -> bool {
    github_catalog_update_check_is_allowed(reason)
}

/// Account Pull is an explicit primary click (UserConfirm). Not ModeEnter.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))] // S3 wires the account primary
pub fn github_sync_pull_is_allowed(reason: GithubNetworkReason) -> bool {
    reason == GithubNetworkReason::UserConfirm
}

/// Push diagnostic fetch is explicit only (T5). Not on open, timer, or mode enter.
#[must_use]
pub fn github_push_diagnostic_is_allowed(reason: GithubNetworkReason) -> bool {
    github_oauth_git_https_is_allowed(reason)
}

/// ASCII case-insensitive owner/name equality (T1).
fn github_picker_slug_eq(local: &GithubRepoRef, remote: &GithubRemoteRepo) -> bool {
    local.owner.eq_ignore_ascii_case(&remote.owner) && local.name.eq_ignore_ascii_case(&remote.name)
}

/// True when a local github.com remote matches a cached GitHub repo (T1–T3, T6).
///
/// Does not fetch, clone, or write. Folder basename is not a match key.
#[must_use]
pub fn github_picker_badge(local: Option<&GithubRepoRef>, remotes: &[GithubRemoteRepo]) -> bool {
    let Some(local) = local else {
        return false;
    };
    remotes
        .iter()
        .any(|remote| github_picker_slug_eq(local, remote))
}

/// Cached GitHub repos whose slug is not among local remotes (T4–T6).
///
/// Preserves `remotes` order. Does not fetch, clone, or write.
#[cfg(test)]
#[must_use]
pub fn github_picker_uncloned(
    remotes: &[GithubRemoteRepo],
    local: &[GithubRepoRef],
) -> Vec<GithubRemoteRepo> {
    remotes
        .iter()
        .filter(|remote| !local.iter().any(|loc| github_picker_slug_eq(loc, remote)))
        .cloned()
        .collect()
}

/// Opening git2 remotes for badges is skipped when the GitHub cache is empty.
#[must_use]
pub fn github_picker_should_read_remotes(remotes: &[GithubRemoteRepo]) -> bool {
    !remotes.is_empty()
}

/// True when a cached GitHub repo matches a local github.com remote.
#[must_use]
pub fn github_picker_is_cloned(repo: &GithubRemoteRepo, local: &[GithubRepoRef]) -> bool {
    local.iter().any(|loc| github_picker_slug_eq(loc, repo))
}

/// Catalog slug for the opened worktree when it is listed.
#[must_use]
pub fn github_catalog_slug_for_opened(
    local: Option<&GithubRepoRef>,
    remotes: &[GithubRemoteRepo],
) -> Option<String> {
    let local = local?;
    remotes
        .iter()
        .find(|repo| github_picker_slug_eq(local, repo))
        .map(GithubRemoteRepo::slug)
}

/// Separate catalog row for the open worktree when it is not a listed GitHub repository.
#[must_use]
pub fn github_catalog_show_local_row(opened: bool, listed_slug: Option<&str>) -> bool {
    opened
        && listed_slug
            .map(str::trim)
            .filter(|slug| !slug.is_empty())
            .is_none()
}

/// Where one projects-folder worktree is allowed to appear.
///
/// The open repository is only **Open now**. A github.com remote is **On GitHub**.
/// Every other worktree under the projects folder is **Local Repositories**.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CatalogMembership {
    /// The repository that is open in the main window.
    OpenNow,
    /// GitHub-linked. Hidden from Local, and from this section while signed out.
    OnGitHub,
    /// No github.com remote.
    Local,
}

/// Active wins. Otherwise a GitHub remote and a plain local worktree stay apart.
#[must_use]
pub fn catalog_membership(is_active: bool, github_linked: bool) -> CatalogMembership {
    if is_active {
        CatalogMembership::OpenNow
    } else if github_linked {
        CatalogMembership::OnGitHub
    } else {
        CatalogMembership::Local
    }
}

/// **On GitHub** is absent until there is a signed-in account.
#[must_use]
pub fn catalog_on_github_visible(signed_in: bool) -> bool {
    signed_in
}

/// A cached or linked GitHub row is omitted when that slug is the open repository.
#[must_use]
pub fn catalog_github_row_visible(slug: &str, active_slug: Option<&str>) -> bool {
    let slug = slug.trim();
    if slug.is_empty() {
        return false;
    }
    !active_slug.is_some_and(|active| {
        let active = active.trim();
        !active.is_empty() && active.eq_ignore_ascii_case(slug)
    })
}

/// Fixed section names top to bottom. **On GitHub** is the signed-in block and
/// drops out while signed out. Visible headings inside that block are owner
/// logins from [`github_owner_sections`]. The last label is the archives folder
/// footer, not a second list of zips.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn catalog_section_labels(signed_in: bool) -> Vec<&'static str> {
    let mut labels = vec![GITHUB_CATALOG_OPEN_HEADING];
    if catalog_on_github_visible(signed_in) {
        labels.push(GITHUB_CATALOG_REMOTE_HEADING);
    }
    labels.push(GITHUB_CATALOG_LOCAL_HEADING);
    labels.push(GITHUB_CATALOG_ARCHIVES_FOOTER);
    labels
}

/// Section label above the open repository. That row is not repeated below.
pub const GITHUB_CATALOG_OPEN_HEADING: &str = "Open now";
/// Section label above unlinked worktrees in the projects folder.
pub const GITHUB_CATALOG_LOCAL_HEADING: &str = "Local Repositories";
/// Name of the signed-in GitHub block. The window shows one heading per owner.
pub const GITHUB_CATALOG_REMOTE_HEADING: &str = "On GitHub";
/// Footer door. Opens the archives page. Archives stay a folder.
pub const GITHUB_CATALOG_ARCHIVES_FOOTER: &str = "Archived Repositories";
/// Subtitle for a worktree that has no github.com remote.
pub const GITHUB_CATALOG_LOCAL_SUBTITLE: &str = "Local Repository";
/// Prefix of the card's last line. It is not a link.
pub const OPEN_LINKS_LABEL: &str = "Open Link:";
/// Opens the repository page from its github.com remote.
pub const OPEN_LINK_GITHUB: &str = "GitHub";
/// Opens the repository folder in the file manager.
pub const OPEN_LINK_FOLDER: &str = "Local Folder";
/// Card action when uncommitted changes are waiting and nothing is to sync.
pub const OPEN_TO_COMMIT_LABEL: &str = "Open to Commit";
/// Tooltip for [`OPEN_TO_COMMIT_LABEL`].
pub const OPEN_TO_COMMIT_TOOLTIP: &str =
    "Open this repository on the GitHub tab to commit its changes";
/// Details and row action. Confirm still runs Create and push.
pub const GITHUB_CATALOG_CREATE_PUSH: &str = "Create & Push";
/// One click when the repository is behind and still has commits to push.
pub const GITHUB_CATALOG_PULL_PUSH: &str = "Pull & Push";
/// Tooltip copy for Create & Push. The card slot owns the action; rows do not.
#[cfg_attr(not(test), allow(dead_code))]
pub const GITHUB_CATALOG_CREATE_PUSH_TIP: &str = "Create & Push to GitHub";

/// No pending file changes: Repository Management stays open on the GitHub tab.
#[must_use]
pub fn github_clean_account_visible(clean: bool) -> bool {
    clean
}

/// Repository Management stays open when nothing on the GitHub tab can be
/// committed. A linked clone keeps that page open while local files exist.
/// Conflicts leave it closed so the conflict list stays reachable.
#[must_use]
pub fn github_management_stays_open(clean: bool, commits_allowed: bool, conflicts: bool) -> bool {
    !conflicts && (github_clean_account_visible(clean) || !commits_allowed)
}

/// Files waiting to be committed. A linked clone has none, so the page does not close.
#[must_use]
pub fn github_commit_items_present(dirty: bool, commits_allowed: bool) -> bool {
    dirty && commits_allowed
}

/// Row to select when filling the catalog: keep, else opened, else first.
#[must_use]
pub fn github_catalog_initial_slug(
    keep: Option<&str>,
    opened: Option<&str>,
    remotes: &[GithubRemoteRepo],
) -> Option<String> {
    let listed = |slug: &str| {
        remotes
            .iter()
            .any(|repo| repo.slug().eq_ignore_ascii_case(slug))
    };
    if let Some(slug) = keep.map(str::trim).filter(|slug| !slug.is_empty()) {
        if listed(slug) {
            return Some(slug.to_string());
        }
    }
    if let Some(slug) = opened.map(str::trim).filter(|slug| !slug.is_empty()) {
        if listed(slug) {
            return Some(slug.to_string());
        }
    }
    remotes.first().map(GithubRemoteRepo::slug)
}

/// Repository-list **Center** stays up, signed in or not (U1).
#[must_use]
pub fn github_catalog_button_visible(_signed_in: bool) -> bool {
    true
}

/// **Ctrl+Shift+O** stays available when GitHub Account is off.
#[must_use]
pub fn github_catalog_shortcut_enabled(_account_on: bool) -> bool {
    true
}

/// Signed-out Ctrl+Shift+O body. No repository rows.
pub const GITHUB_CATALOG_SIGNED_OUT: &str = "Sign in to use GitHub Account features.";

/// Progress caption while sign-in fills `.git-mgr` GitHub cache.
#[must_use]
pub fn github_warmup_fraction(done: usize, total: usize) -> f64 {
    if total == 0 {
        return 0.0;
    }
    (done as f64 / total as f64).clamp(0.0, 1.0)
}

/// `Preparing GitHub 2/5. About 12 seconds left`
#[must_use]
pub fn github_warmup_label(done: usize, total: usize, elapsed: std::time::Duration) -> String {
    let fraction = github_warmup_fraction(done, total);
    let eta = crate::git::clone_eta_copy(elapsed, fraction);
    if total == 0 {
        format!("Preparing GitHub. {eta}")
    } else {
        format!("Preparing GitHub {done}/{total}. {eta}")
    }
}

/// Catalog row subtitle: visibility plus local state (T10). Not the Open/Clone verbs.
pub const GITHUB_CATALOG_ON_DEVICE: &str = "On device";
pub const GITHUB_CATALOG_CLOUD_STORED: &str = "Cloud stored";

/// Account-page sign-in label. Linked worktrees keep **Sign in with GitHub**.
#[cfg(test)]
#[must_use]
pub fn github_cover_sign_in_label(linked: bool) -> &'static str {
    if linked {
        AccountChrome::SIGN_IN_LABEL
    } else {
        AccountChrome::SIGN_IN_OPTIONAL_LABEL
    }
}

/// Accent only when the open worktree is already a GitHub repository.
#[cfg(test)]
#[must_use]
pub fn github_cover_sign_in_suggested(linked: bool) -> bool {
    linked
}

/// Sign in is on the account page only while GitHub Account is on.
#[cfg(test)]
#[must_use]
pub fn github_cover_sign_in_visible(account_on: bool) -> bool {
    account_on
}

/// Open from GitHub is shown for a linked worktree only while GitHub Account is on.
#[cfg(test)]
#[must_use]
pub fn github_open_from_github_visible(account_on: bool, linked: bool) -> bool {
    account_on && linked
}

/// Designation for the open worktree. Local when it is not a GitHub repository.
/// A linked worktree is on this computer, so the place is **On device**.
#[must_use]
pub fn github_open_repo_designation(linked: bool, private: bool) -> String {
    if !linked {
        return GITHUB_CATALOG_LOCAL_SUBTITLE.to_string();
    }
    github_catalog_row_subtitle(private, true)
}

#[must_use]
pub fn github_catalog_row_subtitle(private: bool, cloned: bool) -> String {
    let visibility = if private { "Private" } else { "Public" };
    let place = if cloned {
        GITHUB_CATALOG_ON_DEVICE
    } else {
        GITHUB_CATALOG_CLOUD_STORED
    };
    format!("{visibility} · {place}")
}

/// Far-right catalog suffix: open a clone, or download to clone (T10).
pub const GITHUB_CATALOG_OPEN_ICON: &str = "document-open-symbolic";
/// Archive page mark for a repository that is already on this computer.
pub const GITHUB_CATALOG_ON_DEVICE_ICON: &str = "object-select-symbolic";
pub const GITHUB_CATALOG_CLOUD_ICON: &str = "folder-download-symbolic";

#[must_use]
pub fn github_catalog_row_suffix_icon(cloned: bool) -> &'static str {
    if cloned {
        GITHUB_CATALOG_OPEN_ICON
    } else {
        GITHUB_CATALOG_CLOUD_ICON
    }
}

/// Catalog list row lights up when this worktree has commits to push.
///
/// Behind-only and idle clones stay plain. `None` (no upstream) does not light up.
#[must_use]
pub fn github_catalog_row_push_highlight(unpublished_ahead: Option<usize>) -> bool {
    unpublished_ahead.is_some_and(|ahead| ahead > 0)
}

/// Primary catalog preview control (cloned rows). Clone stays a separate button.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GithubCatalogPrimary {
    None,
    Open,
    Clone,
    /// Kept for the need map. The details **Open** button no longer becomes Pull.
    #[cfg_attr(not(test), allow(dead_code))]
    Pull,
}

pub const GITHUB_CATALOG_CHECKING: &str = "Checking for updates";
pub const GITHUB_CATALOG_CLONE_OPEN: &str = "Clone and Open";
/// Uncloned catalog row. Temp clone, verified zip, then the temp folder is removed.
pub const GITHUB_CATALOG_CLONE_ARCHIVE: &str = "Clone & Archive";
/// Older success sentence. Pull and push toasts now name the repository.
#[cfg_attr(not(test), allow(dead_code))]
pub const GITHUB_CATALOG_PULL_COMPLETE: &str = "Pull complete.";
pub const GITHUB_CATALOG_REFRESH: &str = "Refresh";
pub const GITHUB_CATALOG_REFRESHING: &str = "Refreshing…";
pub const GITHUB_CATALOG_REFRESH_ICON: &str = "view-refresh-symbolic";
pub const GITHUB_CATALOG_PULL_CONFLICTS_HEADING: &str = "Pull left conflicts";
pub const GITHUB_CATALOG_PULL_RESOLVE: &str = "Resolve conflicts";
/// GitHub-tab preview title for stage 2 (this branch).
pub const CONFLICT_LOCAL_TITLE: &str = "Local Commit Data";
/// GitHub-tab preview title for stage 3 (the pulled commit).
pub const CONFLICT_PULL_TITLE: &str = "Pull Commit Data";
pub const CONFLICT_USE_LOCAL: &str = "Local";
pub const CONFLICT_USE_PULL: &str = "Pull";
/// Write the local lines and then the pull lines into the current conflict.
pub const CONFLICT_USE_BOTH: &str = "Use Both";

/// Date-order mark for **Newest**: later commit first.
pub const CONFLICT_ORDER_NEWEST_ICON: &str = "view-sort-descending-symbolic";
/// Date-order mark for **Oldest**: earlier commit first.
pub const CONFLICT_ORDER_OLDEST_ICON: &str = "view-sort-ascending-symbolic";

/// Icon on **Use Both** for the chosen date order. `None` until one is chosen.
#[must_use]
pub fn both_order_icon(newest: bool, oldest: bool) -> Option<&'static str> {
    if newest {
        Some(CONFLICT_ORDER_NEWEST_ICON)
    } else if oldest {
        Some(CONFLICT_ORDER_OLDEST_ICON)
    } else {
        None
    }
}

/// Caption above the **Use Both** date order.
pub const CONFLICT_BOTH_ORDER: &str = "Merge Order";
/// Write the later commit first.
pub const CONFLICT_BOTH_NEWEST: &str = "Newest";
/// Write the earlier commit first.
pub const CONFLICT_BOTH_OLDEST: &str = "Oldest";
/// Optional compare control. Chooses Local or Pull for one changed section.
pub const CONFLICT_HUNK_SELECTION: &str = "Hunk selection";
/// Bottom preview title while a merge conflict is open.
pub const CONFLICT_RESULT_TITLE: &str = "Result";
/// Stage the Result pane. It stays off while a conflict marker remains.
pub const CONFLICT_STAGE_WORKTREE: &str = "Stage resolution";
pub const GITHUB_CATALOG_PULL_DIRTY_HEADING: &str = "Cannot pull";
/// Cannot pull continue. Stages the listed files and focuses the commit subject.
pub const GITHUB_CATALOG_PULL_STAGE: &str = "Stage for commit";
pub const GITHUB_CATALOG_PULL_CONFLICTS_PATH_CAP: usize = 8;
/// Catalog Pull conflict dialog width.
pub const GITHUB_CATALOG_PULL_ASSIST_WIDTH: i32 = 360;
/// Cannot pull dialog. Two thirds of the previous 630px width.
/// AlertDialog caps compact width at 372sp, so this dialog is `AdwDialog`.
pub const GITHUB_CATALOG_PULL_DIRTY_WIDTH: i32 = (GITHUB_CATALOG_PULL_ASSIST_WIDTH * 7 / 4) * 2 / 3;

/// Catalog Pull conflict assist. Paths are listed in extra chrome, not here.
#[must_use]
pub fn github_catalog_pull_conflicts_body() -> &'static str {
    "Incoming commits were merged and left conflicts. On the GitHub tab, compare Local Commit Data and Pull Commit Data, then stage a resolution."
}

/// Wrapping extra-child list. Cap so a long tree does not widen the dialog.
#[must_use]
pub fn github_catalog_pull_conflicts_paths(paths: &[String], cap: usize) -> String {
    let cap = cap.max(1);
    let mut out = String::new();
    for (i, path) in paths.iter().take(cap).enumerate() {
        if i > 0 {
            out.push('\n');
        }
        out.push_str(path.trim());
    }
    if paths.len() > cap {
        let more = paths.len() - cap;
        out.push_str(&format!(
            "\nand {more} more file{}",
            if more == 1 { "" } else { "s" }
        ));
    }
    out
}

/// Catalog Pull refused a dirty worktree (uncommitted changes).
#[must_use]
pub fn github_catalog_pull_dirty_body() -> &'static str {
    "This worktree has uncommitted changes. Stage them for a commit, then Pull again."
}

#[must_use]
pub fn github_catalog_pull_error_is_dirty(err: &str) -> bool {
    err.contains("dirty worktree")
}

#[must_use]
pub fn github_catalog_pull_error_is_merge_in_progress(err: &str) -> bool {
    err.contains("merge in progress")
}

/// What Pull should do when a merge is already open.
///
/// Conflicted paths still resolve. No conflicts and a dirty worktree stage
/// for commit. A clean worktree is an abandoned merge: Pull clears it and
/// continues. That path does not ask the user to commit.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MergeOpenFollowup {
    /// Index still has conflicted paths.
    Resolve,
    /// No conflicts, and the worktree has uncommitted changes.
    Stage,
    /// No conflicts and a clean worktree. Pull clears the merge and continues.
    Continue,
}

/// `conflict_count` is the length of [`crate::git::load_conflicts`].
/// `dirty` is `!status.is_clean()`.
#[must_use]
pub fn merge_open_followup(conflict_count: usize, dirty: bool) -> MergeOpenFollowup {
    if conflict_count > 0 {
        MergeOpenFollowup::Resolve
    } else if dirty {
        MergeOpenFollowup::Stage
    } else {
        MergeOpenFollowup::Continue
    }
}

#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn github_catalog_primary_from_need(
    need: crate::git::CatalogUpdateNeed,
) -> GithubCatalogPrimary {
    match need {
        crate::git::CatalogUpdateNeed::Current => GithubCatalogPrimary::Open,
        crate::git::CatalogUpdateNeed::Fetch | crate::git::CatalogUpdateNeed::Pull => {
            GithubCatalogPrimary::Pull
        }
    }
}

/// Clone confirm body. Destination only; no credentials copy.
#[must_use]
pub fn github_clone_confirm_body(dest_display: &str) -> String {
    format!("This will clone a copy into {dest_display}.")
}

/// `GET /user/repos` URL for one page. Page 1 is [`USER_REPOS_URL`].
#[cfg(test)]
#[must_use]
pub fn github_user_repos_page_url(page: u32) -> String {
    github_query_page_url(USER_REPOS_URL, page)
}

/// `GET /user/repos` URL for one private page. Page 1 is [`USER_REPOS_PRIVATE_URL`].
#[cfg(test)]
#[must_use]
pub fn github_user_repos_private_page_url(page: u32) -> String {
    github_query_page_url(USER_REPOS_PRIVATE_URL, page)
}

/// `GET /user/installations` URL for one page. Page 1 is [`USER_INSTALLATIONS_URL`].
#[must_use]
pub fn github_user_installations_page_url(page: u32) -> String {
    github_query_page_url(USER_INSTALLATIONS_URL, page)
}

/// `GET /user/installations/{id}/repositories` URL. `installation_id` is a
/// positive integer (no JWT, no installation access-token mint).
pub fn github_installation_repos_page_url(
    installation_id: u64,
    page: u32,
) -> Result<String, GitHubError> {
    if installation_id == 0 {
        return Err(GitHubError::InvalidBrowserUri("installation".into()));
    }
    let base = format!(
        "https://api.github.com/user/installations/{installation_id}/repositories?per_page=100"
    );
    Ok(github_query_page_url(&base, page))
}

pub(crate) fn github_query_page_url(base: &str, page: u32) -> String {
    if page <= 1 {
        base.to_string()
    } else {
        format!("{base}&page={page}")
    }
}

/// OAuth credentials for HTTPS github.com git (T16). SSH and other hosts are `None`.
#[must_use]
pub fn github_https_git_auth(
    remote_url: &str,
    access_token: Option<&str>,
) -> Option<crate::git::HttpsPlaintextAuth> {
    let token = access_token
        .map(str::trim)
        .filter(|token| !token.is_empty())?;
    let url = remote_url.trim();
    if url.contains('@') || looks_like_oauth_token(url) {
        return None;
    }
    if !url.starts_with("https://github.com/") {
        return None;
    }
    let _ = parse_github_repo_url(url)?;
    Some(crate::git::HttpsPlaintextAuth::github_oauth(token))
}

/// One open issue from `GET /repos/…/issues` (T15). Pull requests are omitted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubIssue {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub state: String,
    /// Markdown body as data. Empty when GitHub sent null or omitted it.
    pub body: String,
}

impl GithubIssue {
    #[must_use]
    pub fn heading(&self) -> String {
        format!("#{} {}", self.number, self.title)
    }
}

/// One open pull request from `GET /repos/…/pulls` (T13).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubPull {
    pub number: u64,
    pub title: String,
    pub html_url: String,
    pub draft: bool,
    /// Markdown body as data. Empty when GitHub sent null or omitted it.
    pub body: String,
}

impl GithubPull {
    #[must_use]
    pub fn heading(&self) -> String {
        format!("#{} {}", self.number, self.title)
    }
}

/// One row from `GET /user/repos` (T8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRemoteRepo {
    pub owner: String,
    pub name: String,
    pub clone_url: String,
    pub private: bool,
    /// `pushed_at` from an explicit list, Unix seconds. Missing on GraphQL
    /// fallback rows and synthesized create rows.
    pub pushed_at_unix: Option<i64>,
    /// The signed-in account may push. Missing or false on a list row keeps
    /// a linked clone linked.
    pub can_push: bool,
}

/// GitHub About on the signed-in account page (`GET` / `PATCH /repos/…`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoAbout {
    /// Repository description. Empty when GitHub sent null or omitted it.
    pub description: String,
    /// `stargazers_count`.
    pub stars: u64,
    /// `subscribers_count` (Watching). Not `watchers_count`.
    pub watching: u64,
    /// `forks_count`.
    pub forks: u64,
    /// `permissions.push` or a write-level viewer permission on the same
    /// `GET /repos` body. The About cache does not store this.
    pub can_push: bool,
}

/// Merged repository list plus how many App installations the token saw.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubRepoList {
    pub repos: Vec<GithubRemoteRepo>,
    pub installation_count: usize,
}

/// Why private repositories are missing after a successful public list.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubPrivateListHint {
    /// `GET /user/installations` was empty or failed open.
    InstallApp,
    /// Installations exist, but no private rows were merged.
    GrantAllRepositories,
}

/// `None` when the list already includes a private row.
#[must_use]
pub fn github_private_list_hint(list: &GithubRepoList) -> Option<GithubPrivateListHint> {
    if list.repos.iter().any(|repo| repo.private) {
        return None;
    }
    if list.installation_count == 0 {
        Some(GithubPrivateListHint::InstallApp)
    } else {
        Some(GithubPrivateListHint::GrantAllRepositories)
    }
}

/// User-facing next step for [`github_private_list_hint`].
#[must_use]
pub fn github_private_list_hint_text(hint: GithubPrivateListHint) -> &'static str {
    match hint {
        GithubPrivateListHint::InstallApp => PRIVATE_REPOS_INSTALL_HINT,
        GithubPrivateListHint::GrantAllRepositories => PRIVATE_REPOS_GRANT_HINT,
    }
}

/// `Ok` only for the two GitHub account-setup pages. Does not launch.
pub fn github_account_setup_uri_to_open(uri: &str) -> Result<&str, GitHubError> {
    if uri == GITHUB_SETTINGS_APPS_URL || uri == GITHUB_SETTINGS_INSTALLATIONS_URL {
        Ok(uri)
    } else {
        Err(GitHubError::InvalidBrowserUri(uri.to_string()))
    }
}

impl GithubRemoteRepo {
    #[must_use]
    pub fn slug(&self) -> String {
        format!("{}/{}", self.owner, self.name)
    }

    /// Listed repo without `pushed_at`.
    #[must_use]
    pub fn new(
        owner: impl Into<String>,
        name: impl Into<String>,
        clone_url: impl Into<String>,
        private: bool,
    ) -> Self {
        Self {
            owner: owner.into(),
            name: name.into(),
            clone_url: clone_url.into(),
            private,
            pushed_at_unix: None,
            can_push: false,
        }
    }
}

const HOME_SIGNED_OUT_DESCRIPTION: &str =
    "Sign in from this pane or the primary menu. GitHub is not contacted until you sign in.";
const HOME_NO_REMOTE: &str = "This repository has no github.com remote.";

/// GitHub home copy from a public login string and an optional local remote.
#[must_use]
pub fn github_home_copy(login: &str, repo: Option<&GithubRepoRef>) -> GitHubHomeCopy {
    match account_chrome(login) {
        AccountChrome::SignedOut => GitHubHomeCopy::SignedOut {
            title: AccountChrome::SIGN_IN_LABEL.to_string(),
            description: HOME_SIGNED_OUT_DESCRIPTION.to_string(),
            action: AccountChrome::SIGN_IN_LABEL.to_string(),
        },
        AccountChrome::SignedIn { login } => {
            let description = match repo {
                Some(repo) => format!("This repository is {} on github.com.", repo.slug()),
                None => HOME_NO_REMOTE.to_string(),
            };
            GitHubHomeCopy::SignedIn {
                title: AccountChrome::signed_in_label(&login),
                description,
            }
        }
    }
}

pub(crate) fn looks_like_oauth_token(s: &str) -> bool {
    s.contains("ghu_") || s.contains("ghr_")
}

/// Parse a github.com HTTPS/SSH URL into owner/name. Local string only.
#[must_use]
pub fn parse_github_repo_url(url: &str) -> Option<GithubRepoRef> {
    let url = url.trim();
    if url.is_empty() {
        return None;
    }
    let lower = url.to_ascii_lowercase();
    let prefixes = [
        "git@github.com:",
        "ssh://git@github.com/",
        "ssh://github.com/",
        "git://github.com/",
        "https://github.com/",
        "http://github.com/",
        "https://www.github.com/",
        "http://www.github.com/",
    ];
    let path = prefixes.iter().find_map(|prefix| {
        lower
            .starts_with(prefix)
            .then(|| url.get(prefix.len()..).unwrap_or(""))
    })?;
    github_owner_repo_from_path(path)
}

fn github_owner_repo_from_path(path: &str) -> Option<GithubRepoRef> {
    let path = path.split(['?', '#']).next().unwrap_or(path);
    let path = path.trim_start_matches('/').trim_end_matches('/');
    let path = path.strip_suffix(".git").unwrap_or(path);
    let path = path.trim_end_matches('/');
    let mut parts = path.split('/');
    let owner = parts.next()?.trim();
    let name = parts.next()?.trim();
    if parts.next().is_some() || !github_path_segment(owner) || !github_path_segment(name) {
        return None;
    }
    Some(GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    })
}

pub(crate) fn github_path_segment(s: &str) -> bool {
    !s.is_empty()
        && s != "."
        && s != ".."
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

/// What the repository on screen should offer before a fetch or a create.
///
/// A remote that is not github.com is [`RepositoryRemoteOffer::PullPush`].
/// Create & Push is only a repository with no remotes. Does not fetch or POST.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RepositoryRemoteOffer {
    /// No remotes, signed in, and HEAD is a born branch.
    CreateAndPush,
    /// A remote exists and Push should use it. Includes a non-github.com origin.
    PullPush,
    /// A github.com remote whose owner is not the signed-in login.
    RefuseOtherOwner,
    /// Create & Push would apply, but nobody is signed in.
    SignInFirst,
    /// Create & Push would apply, but HEAD is unborn or detached.
    RefuseUnborn,
}

/// One decision for Repository Management and Repository Center.
///
/// `remotes` are `(name, url)` pairs. `login` may be empty. `head_born` is a
/// branch that is not unborn and not detached.
#[must_use]
pub fn repository_remote_offer<'a>(
    remotes: impl IntoIterator<Item = (&'a str, &'a str)>,
    login: &str,
    head_born: bool,
) -> RepositoryRemoteOffer {
    let remotes: Vec<(&str, &str)> = remotes.into_iter().collect();
    let github = github_repo_from_remotes(remotes.iter().copied(), Some("origin"));
    let login = login.trim();
    if let Some(repo) = github.as_ref() {
        if !login.is_empty() && !repo.owner.eq_ignore_ascii_case(login) {
            return RepositoryRemoteOffer::RefuseOtherOwner;
        }
        return RepositoryRemoteOffer::PullPush;
    }
    if !remotes.is_empty() {
        return RepositoryRemoteOffer::PullPush;
    }
    if !head_born {
        return RepositoryRemoteOffer::RefuseUnborn;
    }
    if login.is_empty() {
        return RepositoryRemoteOffer::SignInFirst;
    }
    RepositoryRemoteOffer::CreateAndPush
}

/// True when the card may show **Create & Push**. A remote never does.
#[must_use]
pub fn repository_remote_offer_is_create(offer: RepositoryRemoteOffer) -> bool {
    matches!(
        offer,
        RepositoryRemoteOffer::CreateAndPush
            | RepositoryRemoteOffer::SignInFirst
            | RepositoryRemoteOffer::RefuseUnborn
    )
}

/// Toast when Create & Push must not run because `remote_count` is not zero.
///
/// `None` when the path has no remotes. Does not read git or open a socket.
#[must_use]
pub fn create_and_push_remote_refusal(name: &str, remote_count: usize) -> Option<String> {
    if remote_count == 0 {
        return None;
    }
    Some(format!(
        "{name} already has a remote. Create & Push is only for repositories without one."
    ))
}

/// What Push should do before fetch or create (github-publish-v1 T1–T6).
///
/// Local remotes + login + HEAD-born only. Does not fetch, POST, or open sockets.
/// The GitHub list cache does not change this enum (folder basename neither).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PublishNeed {
    /// A usable remote exists; run the existing safe-Push path.
    PushExisting,
    /// No remotes, signed in, HEAD is a born branch: offer Create and push.
    CreateAndPush,
    /// Create-and-push would apply, but login is empty.
    SignInFirst,
    /// Create-and-push would apply, but HEAD is unborn or detached.
    RefuseUnborn,
    /// A github.com remote exists whose owner is not the signed-in login.
    RefuseOtherOwner,
}

/// [`PublishNeed`] plus the Create dialog name suggestion (not a match key).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishPlan {
    /// Classifier result.
    pub need: PublishNeed,
    /// Origin repo name, else a valid folder basename, else empty.
    pub suggested_name: String,
}

/// Create-and-push POST runs only after an explicit confirm (T9).
#[must_use]
pub fn github_create_and_push_is_allowed(reason: GithubNetworkReason) -> bool {
    github_create_repo_is_allowed(reason)
}

/// True only for [`PublishNeed::CreateAndPush`]. Sign-in and refuse paths must not POST (T13).
#[cfg(test)]
#[must_use]
pub fn github_publish_may_post(need: PublishNeed) -> bool {
    need == PublishNeed::CreateAndPush
}

/// Combined Pull / Push / Cannot-pull for the account primary (github-sync-v1).
///
/// Local facts only. Does not fetch, `ls-remote`, or open sockets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(not(test), allow(dead_code))] // S3 wires the account primary
pub enum GithubSyncNeed {
    /// [`PublishNeed::CreateAndPush`] wins over ahead/behind.
    CreateAndPush,
    /// Merge conflicts in this worktree.
    Conflicts,
    /// Pull is needed and the worktree is dirty.
    PullDirty,
    /// Behind, diverged, or catalog Fetch/Pull, and the tree is clean.
    Pull,
    /// Ahead only (not pull-needed).
    Push {
        /// Unpublished commits vs upstream.
        ahead: usize,
    },
    /// Even tracking; Pull is not needed.
    Idle,
}

fn github_sync_pull_needed(
    behind: usize,
    catalog_need: Option<crate::git::CatalogUpdateNeed>,
) -> bool {
    behind > 0
        || matches!(
            catalog_need,
            Some(crate::git::CatalogUpdateNeed::Fetch) | Some(crate::git::CatalogUpdateNeed::Pull)
        )
}

/// Socket-free account primary. First matching row wins (T1–T6).
///
/// Other [`PublishNeed`] variants fall through to the graph. `ahead > 0` and
/// `behind > 0` (diverged) is Pull, not Push.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))] // S3 wires the account primary
pub fn github_sync_plan(
    publish: PublishNeed,
    has_conflicts: bool,
    dirty: bool,
    ahead: usize,
    behind: usize,
    catalog_need: Option<crate::git::CatalogUpdateNeed>,
) -> GithubSyncNeed {
    if publish == PublishNeed::CreateAndPush {
        return GithubSyncNeed::CreateAndPush;
    }
    if has_conflicts {
        return GithubSyncNeed::Conflicts;
    }
    let pull_needed = github_sync_pull_needed(behind, catalog_need);
    if pull_needed && dirty {
        return GithubSyncNeed::PullDirty;
    }
    if pull_needed {
        return GithubSyncNeed::Pull;
    }
    if ahead > 0 {
        return GithubSyncNeed::Push { ahead };
    }
    GithubSyncNeed::Idle
}

/// Privacy-first default for the shared Create dialog Private switch (T16).
#[must_use]
pub fn github_publish_private_default() -> bool {
    true
}

/// `login/name` is already in the cached GitHub list (T15). Not a match key for Push.
#[must_use]
pub fn github_publish_name_taken(login: &str, name: &str, cache: &[GithubRemoteRepo]) -> bool {
    let login = login.trim();
    let name = name.trim();
    if login.is_empty() || !github_path_segment(name) {
        return false;
    }
    cache
        .iter()
        .any(|repo| repo.owner.eq_ignore_ascii_case(login) && repo.name.eq_ignore_ascii_case(name))
}

/// Why Create is disabled, or [`GithubPublishNameStatus::Available`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubPublishNameStatus {
    /// Name is empty or whitespace.
    Empty,
    /// Not a GitHub path segment.
    Invalid,
    /// `login/name` is already in the cached list.
    Taken,
    /// Path segment and not in the cache.
    Available,
}

/// Classify the Create dialog Name field from the cached GitHub list only.
#[must_use]
pub fn github_publish_name_status(
    name: &str,
    login: &str,
    cache: &[GithubRemoteRepo],
) -> GithubPublishNameStatus {
    let name = name.trim();
    if name.is_empty() {
        GithubPublishNameStatus::Empty
    } else if !github_path_segment(name) {
        GithubPublishNameStatus::Invalid
    } else if github_publish_name_taken(login, name, cache) {
        GithubPublishNameStatus::Taken
    } else {
        GithubPublishNameStatus::Available
    }
}

/// Caption under Name. Duplicate names use the icon tooltip, not this caption.
#[cfg(test)]
#[must_use]
pub fn github_publish_name_status_copy(
    status: GithubPublishNameStatus,
    _name: &str,
) -> Option<String> {
    match status {
        GithubPublishNameStatus::Empty => Some("Enter a repository name.".to_string()),
        GithubPublishNameStatus::Invalid => {
            Some("Use letters, numbers, '.', '-', or '_'.".to_string())
        }
        GithubPublishNameStatus::Taken | GithubPublishNameStatus::Available => None,
    }
}

/// Tooltip on the Name suffix when the name is already used.
#[cfg(test)]
#[must_use]
pub fn github_publish_name_taken_tooltip(
    status: GithubPublishNameStatus,
    remote_taken: Option<bool>,
    name: &str,
) -> Option<String> {
    github_publish_name_mark_tooltip(status, remote_taken, name)
}

/// Tooltip on the Name suffix for taken or invalid names.
#[must_use]
pub fn github_publish_name_mark_tooltip(
    status: GithubPublishNameStatus,
    remote_taken: Option<bool>,
    name: &str,
) -> Option<String> {
    if status == GithubPublishNameStatus::Taken || remote_taken == Some(true) {
        Some(github_publish_name_taken_copy(name))
    } else if status == GithubPublishNameStatus::Invalid {
        Some("Use letters, numbers, '.', '-', or '_'.".to_string())
    } else {
        None
    }
}

/// Debounce before `GET /repos/{owner}/{name}` while typing in Create.
pub const GITHUB_CREATE_NAME_LOOKUP_MS: u64 = 280;

/// Suffix icon on the Create Name row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GithubPublishNameMark {
    /// Hide the suffix.
    None,
    /// Free name: `selection-mode-symbolic` (success color).
    Ok,
    /// Invalid or already used: `action-unavailable-symbolic` (error color).
    Bad,
}

/// Adwaita `selection-mode-symbolic` (success color).
#[must_use]
pub fn github_publish_name_ok_icon() -> &'static str {
    "selection-mode-symbolic"
}

/// Adwaita `action-unavailable-symbolic` (error color).
#[must_use]
pub fn github_publish_name_bad_icon() -> &'static str {
    "action-unavailable-symbolic"
}

/// Local status plus optional remote taken (`None` = not fetched yet).
#[must_use]
pub fn github_publish_name_mark(
    status: GithubPublishNameStatus,
    remote_taken: Option<bool>,
) -> GithubPublishNameMark {
    match status {
        GithubPublishNameStatus::Empty => GithubPublishNameMark::None,
        GithubPublishNameStatus::Invalid | GithubPublishNameStatus::Taken => {
            GithubPublishNameMark::Bad
        }
        GithubPublishNameStatus::Available => match remote_taken {
            Some(true) => GithubPublishNameMark::Bad,
            Some(false) => GithubPublishNameMark::Ok,
            None => GithubPublishNameMark::None,
        },
    }
}

/// Create is enabled only after a free-name GET (or cache-taken is already blocked).
#[must_use]
pub fn github_publish_name_confirmed(
    status: GithubPublishNameStatus,
    remote_taken: Option<bool>,
) -> bool {
    status == GithubPublishNameStatus::Available && remote_taken == Some(false)
}

/// True when the name is a path segment and not in the local cache (needs GET).
#[must_use]
pub fn github_publish_name_needs_lookup(status: GithubPublishNameStatus) -> bool {
    status == GithubPublishNameStatus::Available
}

/// Copy when `login/name` already exists.
#[must_use]
pub fn github_publish_name_taken_copy(name: &str) -> String {
    format!("A repository named {} already exists.", name.trim())
}

/// Create / Create-and-push is enabled when the name is a path segment and not taken (T8, T15).
#[cfg(test)]
#[must_use]
pub fn github_publish_create_enabled(name: &str, login: &str, cache: &[GithubRemoteRepo]) -> bool {
    github_publish_name_status(name, login, cache) == GithubPublishNameStatus::Available
}

/// What to do after a 201 create. Standalone never pushes (T18).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PublishAfterCreate {
    /// Call [`crate::git::add_origin`] only when origin is missing (T10, T12).
    pub add_origin: bool,
    /// Call [`crate::git::push_current_branch`] in this confirm (T17). No second Push dialog.
    pub push: bool,
    /// Do not run diagnostic fetch after create (T11).
    pub skip_diagnostic_fetch: bool,
}

/// `origin_already_set` is true when this worktree already has `origin` (T12 keep).
#[must_use]
pub fn github_publish_after_create(
    create_and_push: bool,
    origin_already_set: bool,
) -> PublishAfterCreate {
    if create_and_push {
        PublishAfterCreate {
            add_origin: !origin_already_set,
            push: true,
            skip_diagnostic_fetch: true,
        }
    } else {
        PublishAfterCreate {
            add_origin: false,
            push: false,
            skip_diagnostic_fetch: false,
        }
    }
}

/// Heuristic for a fetch that failed because the github.com repo is missing (T12).
#[must_use]
pub fn github_fetch_error_is_missing_repo(err: &str) -> bool {
    let err = err.to_ascii_lowercase();
    err.contains("404")
        || err.contains("not found")
        || err.contains("does not exist")
        || err.contains("couldn't find")
        || err.contains("could not find")
}

/// Saved access token that cannot be a GitHub OAuth token. Empty is absent, not corrupt.
#[must_use]
pub fn github_saved_token_is_corrupt(token: &str) -> bool {
    let token = token.trim();
    if token.is_empty() {
        return false;
    }
    let usable = token.len() >= 20
        && token.is_ascii()
        && token.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
        && (token.starts_with("ghu_")
            || token.starts_with("gho_")
            || token.starts_with("github_pat_"));
    !usable
}

/// `true` when `401` is its own number, not a digit inside a larger one.
fn github_error_has_standalone_401(err: &str) -> bool {
    let bytes = err.as_bytes();
    let mut from = 0;
    while let Some(rel) = err[from..].find("401") {
        let at = from + rel;
        let before_digit = at > 0 && bytes[at - 1].is_ascii_digit();
        let after = at + 3;
        let after_digit = after < bytes.len() && bytes[after].is_ascii_digit();
        if !before_digit && !after_digit {
            return true;
        }
        from = at + 1;
    }
    false
}

/// Git or HTTP failure that means the saved GitHub session was rejected.
///
/// A missing repository is not a credential error. A duration such as
/// `4010 ms` is not a 401. Does not read the token.
#[must_use]
pub fn github_git_error_is_bad_credentials(err: &str) -> bool {
    let err = err.to_ascii_lowercase();
    if err.contains("404") || err.contains("not found") || err.contains("does not exist") {
        return false;
    }
    github_error_has_standalone_401(&err)
        || err.contains("bad credentials")
        || err.contains("invalid credentials")
        || err.contains("authentication failed")
        || err.contains("authentication required")
        || err.contains("failed to authenticate")
        || err.contains("authentication replay")
}

/// Git or HTTP failure caused by a dropped connection. Not a bad sign-in.
#[must_use]
pub fn github_git_error_is_connection_lost(err: &str) -> bool {
    let err = err.to_ascii_lowercase();
    if github_git_error_is_bad_credentials(&err)
        || err.contains("cancelled")
        || err.contains("canceled")
    {
        return false;
    }
    err.contains("could not resolve")
        || err.contains("name or service not known")
        || err.contains("temporary failure in name resolution")
        || err.contains("could not connect")
        || err.contains("failed to connect")
        || err.contains("connection refused")
        || err.contains("connection reset")
        || err.contains("connection timed out")
        || err.contains("operation timed out")
        || err.contains("timed out")
        || err.contains("network is unreachable")
        || err.contains("network unreachable")
        || err.contains("no route to host")
        || err.contains("early eof")
        || err.contains("hung up")
        || err.contains("connection closed")
        || err.contains("recv failure")
        || err.contains("broken pipe")
}

/// User stopped Create & Push. Not a credential or connection failure.
#[must_use]
pub fn github_git_error_is_cancelled(err: &str) -> bool {
    let err = err.to_ascii_lowercase();
    err.contains("push cancelled") || err.contains("cancelled") || err.contains("canceled")
}

/// Local github.com remotes a completed account list should confirm with
/// `GET /repos/…` before the worktree remote is removed.
///
/// A remote is a candidate when its owner/name is absent from `fresh` and
/// either `previous` listed it or `login` owns it. A third-party remote that
/// was never on this account is left alone. Does not open a socket.
#[must_use]
pub fn github_refresh_deleted_candidates(
    login: &str,
    fresh: &[GithubRemoteRepo],
    previous: &[GithubRemoteRepo],
    local: &[GithubRepoRef],
) -> Vec<GithubRepoRef> {
    let login = login.trim();
    let mut out = Vec::new();
    for repo in local {
        if fresh.iter().any(|row| github_picker_slug_eq(repo, row)) {
            continue;
        }
        let was_listed = previous.iter().any(|row| github_picker_slug_eq(repo, row));
        let owns = !login.is_empty() && repo.owner.eq_ignore_ascii_case(login);
        if !was_listed && !owns {
            continue;
        }
        if out.iter().any(|have: &GithubRepoRef| {
            have.owner.eq_ignore_ascii_case(&repo.owner)
                && have.name.eq_ignore_ascii_case(&repo.name)
        }) {
            continue;
        }
        out.push(GithubRepoRef {
            owner: repo.owner.clone(),
            name: repo.name.clone(),
        });
    }
    out
}

/// Classify Push for this worktree. Cache does not change [`PublishNeed`] (T2); it is for T15.
#[must_use]
pub fn github_publish_plan<'a>(
    remotes: impl IntoIterator<Item = (&'a str, &'a str)>,
    login: &str,
    _cache: &[GithubRemoteRepo],
    folder_basename: Option<&str>,
    head_born: bool,
) -> PublishPlan {
    let remotes: Vec<(&str, &str)> = remotes.into_iter().collect();
    let github = github_repo_from_remotes(remotes.iter().copied(), Some("origin"));
    let suggested_name = publish_suggested_name(github.as_ref(), folder_basename);
    let need = match repository_remote_offer(remotes.iter().copied(), login, head_born) {
        RepositoryRemoteOffer::CreateAndPush => PublishNeed::CreateAndPush,
        RepositoryRemoteOffer::PullPush => PublishNeed::PushExisting,
        RepositoryRemoteOffer::RefuseOtherOwner => PublishNeed::RefuseOtherOwner,
        RepositoryRemoteOffer::SignInFirst => PublishNeed::SignInFirst,
        RepositoryRemoteOffer::RefuseUnborn => PublishNeed::RefuseUnborn,
    };
    PublishPlan {
        need,
        suggested_name,
    }
}

/// Where Create & Push writes origin and pushes after the network step.
///
/// `opened_now` is ignored. A repository opened while the dialog was up does
/// not replace `captured`.
#[must_use]
pub fn publish_continuation(
    captured: &std::path::Path,
    _opened_now: Option<&std::path::Path>,
    keep_origin: bool,
    origin_on_captured: bool,
    push: bool,
    add_origin: bool,
) -> PublishContinuation {
    let origin_set = keep_origin || origin_on_captured;
    let after = github_publish_after_create(push, origin_set);
    let want_origin = if push { after.add_origin } else { add_origin };
    PublishContinuation {
        path: captured.to_path_buf(),
        add_origin: want_origin,
        push: push && after.push && after.skip_diagnostic_fetch,
    }
}

/// Captured worktree for the steps after a GitHub create.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PublishContinuation {
    pub path: std::path::PathBuf,
    pub add_origin: bool,
    pub push: bool,
}

fn publish_suggested_name(github: Option<&GithubRepoRef>, folder_basename: Option<&str>) -> String {
    if let Some(repo) = github {
        if github_path_segment(&repo.name) {
            return repo.name.clone();
        }
    }
    folder_basename
        .map(str::trim)
        .filter(|name| github_path_segment(name))
        .unwrap_or("")
        .to_string()
}

/// Prefer `origin` when it is github.com; else the first github.com remote.
#[must_use]
pub fn github_repo_from_remotes<'a>(
    remotes: impl IntoIterator<Item = (&'a str, &'a str)>,
    prefer: Option<&str>,
) -> Option<GithubRepoRef> {
    let remotes: Vec<(&str, &str)> = remotes.into_iter().collect();
    if let Some(want) = prefer {
        if let Some((_, url)) = remotes.iter().find(|(name, _)| *name == want) {
            if let Some(repo) = parse_github_repo_url(url) {
                return Some(repo);
            }
        }
    }
    remotes
        .iter()
        .find_map(|(_, url)| parse_github_repo_url(url))
}

const GITHUB_HTTPS: &str = "https://github.com";

/// Which browser actions the GitHub home may show (T5, T7). Independent of
/// signed-in vs signed-out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GithubBrowserChrome {
    /// Open `https://github.com/owner/repo`.
    pub show_open: bool,
    /// Open the compare URL for local base...head.
    pub show_compare: bool,
    /// Open the compare URL with `?expand=1`.
    pub show_new_pr: bool,
}

/// `true` when a github.com remote exists. Compare/PR also need non-empty
/// local `base` and `head` (not detached/unborn).
#[must_use]
pub fn github_browser_chrome(
    repo: Option<&GithubRepoRef>,
    base: Option<&str>,
    head: Option<&str>,
) -> GithubBrowserChrome {
    let show_open = repo.is_some();
    let show_compare = repo.is_some()
        && base.is_some_and(|s| !s.trim().is_empty())
        && head.is_some_and(|s| !s.trim().is_empty());
    GithubBrowserChrome {
        show_open,
        show_compare,
        show_new_pr: show_compare,
    }
}

fn encode_ref_name(name: &str) -> Result<String, GitHubError> {
    let name = name.trim();
    if name.is_empty() {
        return Err(GitHubError::InvalidBrowserUri(name.to_string()));
    }
    let mut out = String::new();
    for byte in name.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                out.push(char::from(byte));
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    Ok(out)
}

/// `https://github.com/{owner}/{repo}` (T1). No `.git`, no trailing slash.
pub fn github_repo_page_url(repo: &GithubRepoRef) -> Result<String, GitHubError> {
    if !github_path_segment(&repo.owner) || !github_path_segment(&repo.name) {
        return Err(GitHubError::InvalidBrowserUri(repo.slug()));
    }
    Ok(format!("{GITHUB_HTTPS}/{}/{}", repo.owner, repo.name))
}

/// `https://github.com/{owner}/{repo}/compare/{base}...{head}` (T2).
pub fn github_compare_url(
    repo: &GithubRepoRef,
    base: &str,
    head: &str,
) -> Result<String, GitHubError> {
    let page = github_repo_page_url(repo)?;
    let base = encode_ref_name(base)?;
    let head = encode_ref_name(head)?;
    Ok(format!("{page}/compare/{base}...{head}"))
}

/// Compare URL plus `?expand=1` (T3).
pub fn github_new_pull_request_url(
    repo: &GithubRepoRef,
    base: &str,
    head: &str,
) -> Result<String, GitHubError> {
    Ok(format!(
        "{}?expand=1",
        github_compare_url(repo, base, head)?
    ))
}

/// `Ok` only for this repo’s page, compare, new-PR, `/pull/{n}`, or `/issues/{n}` URL.
/// Does not launch.
pub fn github_browser_uri_to_open<'a>(
    uri: &'a str,
    repo: &GithubRepoRef,
) -> Result<&'a str, GitHubError> {
    let Ok(page) = github_repo_page_url(repo) else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    if uri == page {
        return Ok(uri);
    }
    if github_numbered_item_ok(uri, repo, "pull") || github_numbered_item_ok(uri, repo, "issues") {
        return Ok(uri);
    }
    let Some(rest) = uri.strip_prefix(&format!("{page}/compare/")) else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    let path = match rest.split_once('?') {
        Some((path, "expand=1")) => path,
        Some(_) => return Err(GitHubError::InvalidBrowserUri(uri.to_string())),
        None => rest,
    };
    if path.is_empty() || path.contains('#') || path.contains('/') {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    }
    let Some((base, head)) = path.split_once("...") else {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    };
    if base.is_empty() || head.is_empty() {
        return Err(GitHubError::InvalidBrowserUri(uri.to_string()));
    }
    Ok(uri)
}

pub(crate) fn github_numbered_item_ok(uri: &str, repo: &GithubRepoRef, kind: &str) -> bool {
    let Ok(page) = github_repo_page_url(repo) else {
        return false;
    };
    let Some(rest) = uri.strip_prefix(&format!("{page}/{kind}/")) else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}
