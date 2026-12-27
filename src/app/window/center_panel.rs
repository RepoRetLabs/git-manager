//! Repository Center glue for the shared repository panel.
//!
//! [`center_repo_facts`] reads the cache it is given. It does not call git.

use std::path::{Path, PathBuf};

use gtk::glib;
use gtk::prelude::*;

use super::repo_facts::RepoHeadFacts;
use super::repo_panel::{self, RepoPanelTarget};
use super::session::{GithubCatalogPane, HistoryReload};
use crate::github::{
    self, GithubSyncNeed, PublishNeed, RepoInflight, RepoPanelFacts, RepositoryRemoteOffer,
};
use crate::pack::manifest::ArchiveFreshness;

/// One finished catalog check. The Center painter reads this instead of git.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct CatalogPanelSnapshot {
    pub offer: RepositoryRemoteOffer,
    pub linked: bool,
    pub head_born: bool,
    pub ahead: usize,
    pub behind: usize,
    pub publish: PublishNeed,
    pub catalog_need: Option<crate::git::CatalogUpdateNeed>,
    pub head: Option<RepoHeadFacts>,
}

/// Which Center row is on screen. The target comes from this, not the open worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CenterRowKind {
    Empty,
    OpenLinked { path: PathBuf },
    ClonedNotOpen { path: PathBuf },
    LocalNotOpen { path: PathBuf },
    LocalOpen { path: PathBuf, head_born: bool },
    Cloud { slug: String },
}

/// Everything the Center painter knows without opening a repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CenterPaintCache {
    pub kind: CenterRowKind,
    pub signed_in: bool,
    pub inflight: RepoInflight,
    /// The catalog check for this path has not finished.
    pub checking: bool,
    pub archive: Option<ArchiveFreshness>,
    pub archive_offer: Option<&'static str>,
    pub about_fetching: bool,
    /// Head of the open worktree, already in memory. `None` for every other row.
    pub head: Option<RepoHeadFacts>,
    pub sync: Option<CatalogPanelSnapshot>,
    /// Work state for the card. Cloud and Empty stay `None`.
    pub work: Option<crate::library::NeedsWorkHint>,
}

/// Facts for one cache. No git status, remotes, or network.
#[must_use]
pub(crate) fn center_repo_facts(cache: &CenterPaintCache) -> RepoPanelFacts {
    let mut has_worktree = false;
    let mut is_open = false;
    let mut cloud_only = false;
    let mut linked = false;
    let mut offer = RepositoryRemoteOffer::PullPush;
    let mut head_born = true;
    let mut sync = None;
    let mut ahead = 0usize;
    let mut behind = 0usize;
    match &cache.kind {
        CenterRowKind::Empty => {}
        CenterRowKind::OpenLinked { .. } => {
            has_worktree = true;
            is_open = true;
            linked = true;
            apply_cached_sync(
                cache,
                &mut offer,
                &mut head_born,
                &mut linked,
                &mut sync,
                &mut ahead,
                &mut behind,
            );
        }
        CenterRowKind::ClonedNotOpen { .. } => {
            has_worktree = true;
            linked = true;
            apply_cached_sync(
                cache,
                &mut offer,
                &mut head_born,
                &mut linked,
                &mut sync,
                &mut ahead,
                &mut behind,
            );
        }
        CenterRowKind::LocalNotOpen { .. } => {
            has_worktree = true;
            let stored = cache.sync;
            let remote =
                stored.is_some_and(|snap| !github::repository_remote_offer_is_create(snap.offer));
            if remote {
                apply_cached_sync(
                    cache,
                    &mut offer,
                    &mut head_born,
                    &mut linked,
                    &mut sync,
                    &mut ahead,
                    &mut behind,
                );
            } else if let Some(snap) = stored {
                offer = snap.offer;
                head_born = snap.head_born;
                linked = snap.linked;
                ahead = snap.ahead;
                behind = snap.behind;
            } else if cache.signed_in {
                offer = RepositoryRemoteOffer::CreateAndPush;
            } else {
                offer = RepositoryRemoteOffer::SignInFirst;
            }
        }
        CenterRowKind::LocalOpen {
            head_born: born, ..
        } => {
            has_worktree = true;
            is_open = true;
            let stored = cache.sync;
            let remote =
                stored.is_some_and(|snap| !github::repository_remote_offer_is_create(snap.offer));
            if remote {
                apply_cached_sync(
                    cache,
                    &mut offer,
                    &mut head_born,
                    &mut linked,
                    &mut sync,
                    &mut ahead,
                    &mut behind,
                );
            } else {
                head_born = stored.map(|snap| snap.head_born).unwrap_or(*born);
                offer = stored.map(|snap| snap.offer).unwrap_or(if head_born {
                    RepositoryRemoteOffer::CreateAndPush
                } else {
                    RepositoryRemoteOffer::RefuseUnborn
                });
            }
        }
        CenterRowKind::Cloud { .. } => {
            cloud_only = true;
            linked = true;
        }
    }
    if cache.checking && !matches!(sync, Some(GithubSyncNeed::CreateAndPush)) {
        sync = None;
    }
    let inflight = if cache.checking && matches!(cache.inflight, RepoInflight::Idle) {
        RepoInflight::Checking
    } else {
        cache.inflight
    };
    let archive_offer = if cache.checking {
        None
    } else {
        cache.archive_offer
    };
    RepoPanelFacts {
        has_worktree,
        is_open,
        offer,
        linked,
        cloud_only,
        head_born,
        sync,
        ahead,
        behind,
        signed_in: cache.signed_in,
        inflight,
        archive: cache.archive,
        archive_offer,
        about_fetching: cache.about_fetching,
        work: cache.work,
    }
}

fn apply_cached_sync(
    cache: &CenterPaintCache,
    offer: &mut RepositoryRemoteOffer,
    head_born: &mut bool,
    linked: &mut bool,
    sync: &mut Option<GithubSyncNeed>,
    ahead: &mut usize,
    behind: &mut usize,
) {
    let Some(snap) = cache.sync else {
        return;
    };
    *offer = snap.offer;
    *head_born = snap.head_born;
    *linked = snap.linked;
    *ahead = snap.ahead;
    *behind = snap.behind;
    let head = cache.head.or(snap.head);
    let conflicts = head.is_some_and(|head| head.has_conflicts);
    let dirty = head.is_some_and(|head| head.dirty);
    *sync = Some(github::github_sync_plan(
        snap.publish,
        conflicts,
        dirty,
        snap.ahead,
        snap.behind,
        snap.catalog_need,
    ));
}

/// Path or slug the painted buttons act on.
#[must_use]
pub(crate) fn center_target(cache: &CenterPaintCache) -> Option<RepoPanelTarget> {
    match &cache.kind {
        CenterRowKind::Empty => None,
        CenterRowKind::OpenLinked { path }
        | CenterRowKind::ClonedNotOpen { path }
        | CenterRowKind::LocalNotOpen { path }
        | CenterRowKind::LocalOpen { path, .. } => Some(RepoPanelTarget::Path(path.clone())),
        CenterRowKind::Cloud { slug } => Some(RepoPanelTarget::Slug(slug.clone())),
    }
}

/// Build the snapshot on the catalog-check thread. Paint does not call this.
pub(crate) fn snapshot_from_path(
    path: &Path,
    login: &str,
    repos: &[github::GithubRemoteRepo],
    facts: crate::git::CatalogSyncFacts,
    cancel: Option<&std::sync::atomic::AtomicBool>,
) -> Result<CatalogPanelSnapshot, String> {
    let status = crate::git::load_status(path).ok();
    let head = status.as_ref().map(RepoHeadFacts::from_status);
    let class =
        super::repo_facts::classify_repo_sync(path, head, login, repos, Some(facts), cancel)?;
    let catalog_need = if facts.counts_known {
        if facts.behind > 0 {
            Some(crate::git::CatalogUpdateNeed::Pull)
        } else {
            Some(crate::git::CatalogUpdateNeed::Current)
        }
    } else {
        Some(facts.need)
    };
    let linked = class
        .remotes
        .iter()
        .any(|remote| github::parse_github_repo_url(&remote.url).is_some());
    Ok(CatalogPanelSnapshot {
        offer: class.offer,
        linked,
        head_born: class.head_born,
        ahead: class.ahead,
        behind: class.behind,
        publish: class.publish,
        catalog_need,
        head,
    })
}

/// Paint the Center action area from memory. Starts a check when the cache is empty.
pub(crate) fn paint_center_selection(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let cache = center_cache(reload, &pane);
    let facts = center_repo_facts(&cache);
    let target = center_target(&cache);
    let view = github::repo_panel_view(&facts);
    let busy_kind = match target.as_ref() {
        Some(repo_panel::RepoPanelTarget::Path(path)) => reload.repo_busy.kind(path),
        _ => None,
    };
    let hold = super::repo_busy::holds_button_label(busy_kind);
    repo_panel::paint_repo_panel(
        &pane.panel,
        &view,
        target.as_ref(),
        &pane.about_edit,
        &pane.about_spin,
        hold,
    );
    if let Some(repo_panel::RepoPanelTarget::Path(path)) = target.as_ref() {
        let clone_state = crate::worktree::clone_record::read_clone_state(path);
        super::github_home::sync_clone_source_info(&pane.about_source_info, clone_state.as_ref());
        repo_panel::apply_linked_clone_push(&pane.panel, path);
        let unreachable = reload.github_unreachable_clones.borrow().contains(path);
        repo_panel::apply_unreachable_clone_source(&pane.panel, path, unreachable);
        if clone_state.is_some() {
            pane.about_edit.set_visible(false);
        }
    } else {
        super::github_home::sync_clone_source_info(&pane.about_source_info, None);
        pane.panel.push_status.set_text("");
        pane.panel.push_status.set_visible(false);
        pane.panel.source_banner.set_revealed(false);
        pane.panel.source_banner.set_visible(false);
    }
    let account_on = crate::settings::github_account_enabled(reload.settings.as_ref());
    if !account_on {
        pane.panel.sign_in.set_visible(false);
    }
    *reload.github_catalog_primary.borrow_mut() = match &cache.kind {
        CenterRowKind::Cloud { .. } => github::GithubCatalogPrimary::Clone,
        CenterRowKind::ClonedNotOpen { .. } | CenterRowKind::LocalNotOpen { .. } => {
            github::GithubCatalogPrimary::Open
        }
        _ => github::GithubCatalogPrimary::None,
    };
    if let Some(path) = path_needing_check(&cache) {
        super::library_picker::request_github_catalog_sync_check(reload, path);
    }
}

/// Ctrl+Enter runs the painted button for the selected row.
///
/// The run is deferred so a closed **Create & Push** does not close the Center
/// inside the key handler.
pub(crate) fn dispatch_center_enter(reload: &HistoryReload) -> bool {
    let dialog = reload.github_catalog_dialog.borrow().clone();
    let Some(dialog) = dialog else {
        return false;
    };
    let pane = reload.github_catalog_pane.borrow().clone();
    let Some(pane) = pane else {
        return false;
    };
    let entered = repo_panel::enter_action(&pane.panel);
    let Some((action, target)) = entered else {
        return false;
    };
    let reload = reload.clone();
    glib::idle_add_local_once(move || {
        let still_open = reload.github_catalog_dialog.borrow().as_ref() == Some(&dialog);
        if !still_open || !reload.overlay.is_mapped() {
            return;
        }
        repo_panel::dispatch_repo_panel(&reload, action, Some(target));
    });
    true
}

/// A non-linked catalog check requires GitHub Account and a saved login.
#[must_use]
pub(crate) fn sync_check_possible(account_on: bool, has_login: bool) -> bool {
    account_on && has_login
}

fn path_needing_check(cache: &CenterPaintCache) -> Option<&Path> {
    match &cache.kind {
        CenterRowKind::OpenLinked { path } | CenterRowKind::ClonedNotOpen { path } => Some(path),
        CenterRowKind::LocalOpen { path, .. } | CenterRowKind::LocalNotOpen { path }
            if cache
                .sync
                .is_some_and(|snap| !github::repository_remote_offer_is_create(snap.offer)) =>
        {
            Some(path)
        }
        _ => None,
    }
}

fn center_cache(reload: &HistoryReload, pane: &GithubCatalogPane) -> CenterPaintCache {
    let login = crate::settings::load_github_login(reload.settings.as_ref());
    let account_on = crate::settings::github_account_enabled(reload.settings.as_ref());
    let has_login = !login.trim().is_empty();
    let check_possible = sync_check_possible(account_on, has_login);
    let signed_in = super::library_picker::catalog_signed_in(reload) || !account_on;
    let opened = reload.opened_repo.borrow().clone();
    if let Some(path) = super::library_picker::catalog_unlinked_preview_path(reload) {
        return local_cache(
            reload,
            pane,
            &path,
            &opened,
            signed_in,
            &login,
            check_possible,
        );
    }
    let slug = reload.github_catalog_selected.borrow().clone();
    let Some(slug) = slug.filter(|slug| !slug.trim().is_empty()) else {
        return empty_cache(signed_in);
    };
    let key = slug.to_ascii_lowercase();
    let local = reload.github_catalog_locals.borrow().get(&key).cloned();
    if let Some(path) = local {
        let open = opened
            .as_deref()
            .is_some_and(|open| super::library_picker::catalog_same_path(open, &path));
        let is_linked_clone = crate::worktree::clone_record::read_clone_state(&path)
            .is_some_and(|state| state.linked);
        let kind = if open {
            CenterRowKind::OpenLinked { path: path.clone() }
        } else {
            CenterRowKind::ClonedNotOpen { path: path.clone() }
        };
        return worktree_cache(
            reload,
            pane,
            kind,
            &path,
            &opened,
            &slug,
            signed_in || is_linked_clone,
            &login,
            check_possible,
            is_linked_clone,
        );
    }
    let about_fetching = about_fetching(reload, &slug);
    CenterPaintCache {
        kind: CenterRowKind::Cloud { slug },
        signed_in,
        inflight: RepoInflight::Idle,
        checking: false,
        archive: None,
        archive_offer: None,
        about_fetching,
        head: None,
        sync: None,
        work: None,
    }
}

fn empty_cache(signed_in: bool) -> CenterPaintCache {
    CenterPaintCache {
        kind: CenterRowKind::Empty,
        signed_in,
        inflight: RepoInflight::Idle,
        checking: false,
        archive: None,
        archive_offer: None,
        about_fetching: false,
        head: None,
        sync: None,
        work: None,
    }
}

fn unopened_head_born(hint: Option<crate::library::NeedsWorkHint>) -> bool {
    !matches!(
        hint,
        Some(crate::library::NeedsWorkHint::Unborn | crate::library::NeedsWorkHint::Detached)
    )
}

/// No-remote offer from the library hint and sign-in. Remotes are not an input.
///
/// The snapshot calls `repository_remote_offer` with the real login.
/// This helper stays for the sign-in and head matrix.
#[cfg(test)]
#[must_use]
pub(crate) fn unopened_local_offer(
    signed_in: bool,
    hint: Option<crate::library::NeedsWorkHint>,
) -> (RepositoryRemoteOffer, bool) {
    let head_born = unopened_head_born(hint);
    let login = if signed_in { "user" } else { "" };
    let offer = github::repository_remote_offer([], login, head_born);
    (offer, head_born)
}

/// Offer for a closed local row before a catalog check.
///
/// Reads local remotes only. A read error is not Create & Push.
fn saved_row_hint(path: &Path) -> Option<crate::library::NeedsWorkHint> {
    crate::library::cache::load_library_row_cache(path).and_then(|snap| snap.status)
}

/// Open status wins, then the checked or settled head, then the saved row.
fn row_work(
    open_work: Option<crate::library::NeedsWorkHint>,
    snap_head: Option<RepoHeadFacts>,
    saved: Option<crate::library::NeedsWorkHint>,
) -> Option<crate::library::NeedsWorkHint> {
    if let Some(work) = open_work {
        return Some(work);
    }
    if let Some(head) = snap_head {
        return Some(head.work_hint());
    }
    saved
}

fn unopened_local_snapshot(
    path: &Path,
    login: &str,
    hint: Option<crate::library::NeedsWorkHint>,
) -> CatalogPanelSnapshot {
    let head_born = unopened_head_born(hint);
    let is_linked_clone =
        crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked);
    let (offer, linked) = if is_linked_clone {
        (RepositoryRemoteOffer::PullPush, true)
    } else {
        match crate::git::list_remotes(path) {
            Ok(remotes) => {
                let pairs: Vec<(&str, &str)> = remotes
                    .iter()
                    .map(|remote| (remote.name.as_str(), remote.url.as_str()))
                    .collect();
                let offer =
                    github::repository_remote_offer(pairs.iter().copied(), login, head_born);
                let linked = remotes
                    .iter()
                    .any(|remote| github::parse_github_repo_url(&remote.url).is_some());
                (offer, linked)
            }
            Err(_) => (RepositoryRemoteOffer::PullPush, false),
        }
    };
    let publish = match offer {
        RepositoryRemoteOffer::CreateAndPush => PublishNeed::CreateAndPush,
        RepositoryRemoteOffer::RefuseUnborn => PublishNeed::RefuseUnborn,
        RepositoryRemoteOffer::SignInFirst => PublishNeed::SignInFirst,
        RepositoryRemoteOffer::PullPush | RepositoryRemoteOffer::RefuseOtherOwner => {
            PublishNeed::PushExisting
        }
    };
    CatalogPanelSnapshot {
        offer,
        linked,
        head_born,
        ahead: 0,
        behind: 0,
        publish,
        catalog_need: None,
        head: None,
    }
}

/// Local ahead, behind, conflicts, and dirty when no catalog check can run.
fn local_settled_snapshot(
    path: &Path,
    login: &str,
    hint: Option<crate::library::NeedsWorkHint>,
) -> CatalogPanelSnapshot {
    let mut snap = unopened_local_snapshot(path, login, hint);
    if github::repository_remote_offer_is_create(snap.offer) {
        return snap;
    }
    let (ahead, behind) = crate::git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let settled = super::files_changes::settled_sync_facts(ahead, behind);
    let status = crate::git::load_status(path).ok();
    let head = status.as_ref().map(RepoHeadFacts::from_status);
    snap.ahead = settled.ahead;
    snap.behind = settled.behind;
    snap.catalog_need = settled.catalog_need.or(Some(settled.facts.need));
    snap.head = head;
    if let Some(head) = head {
        snap.head_born = !head.unborn && !head.detached;
    }
    snap
}

fn local_cache(
    reload: &HistoryReload,
    pane: &GithubCatalogPane,
    path: &Path,
    opened: &Option<PathBuf>,
    signed_in: bool,
    login: &str,
    check_possible: bool,
) -> CenterPaintCache {
    let open = opened
        .as_deref()
        .is_some_and(|open| super::library_picker::catalog_same_path(open, path));
    let (head, open_work) = open_row_facts(reload, path, opened);
    let head_born = head.is_some_and(|head| !head.unborn && !head.detached);
    let kind = if open {
        CenterRowKind::LocalOpen {
            path: path.to_path_buf(),
            head_born,
        }
    } else {
        CenterRowKind::LocalNotOpen {
            path: path.to_path_buf(),
        }
    };
    let stored = reload
        .github_catalog_panel_cache
        .borrow()
        .get(path)
        .copied();
    let saved = saved_row_hint(path);
    let snap = if check_possible {
        stored.or_else(|| (!open).then(|| unopened_local_snapshot(path, login, saved)))
    } else {
        Some(local_settled_snapshot(path, login, saved))
    };
    let work = row_work(open_work, snap.and_then(|snap| snap.head), saved);
    let needs_sync =
        snap.is_some_and(|snap| !github::repository_remote_offer_is_create(snap.offer));
    let inflight_here = reload
        .github_catalog_sync_inflight
        .borrow()
        .as_ref()
        .is_some_and(|inflight| inflight == path);
    let checked = reload.github_catalog_sync_checked.borrow().contains(path);
    let (archive, archive_offer) = archive_for(pane, path);
    CenterPaintCache {
        kind,
        signed_in,
        inflight: transfer_inflight(reload, Some(path)),
        checking: check_possible && needs_sync && (inflight_here || !checked),
        archive,
        archive_offer,
        about_fetching: false,
        head,
        sync: snap,
        work,
    }
}

#[allow(clippy::too_many_arguments)]
fn worktree_cache(
    reload: &HistoryReload,
    pane: &GithubCatalogPane,
    kind: CenterRowKind,
    path: &Path,
    opened: &Option<PathBuf>,
    slug: &str,
    signed_in: bool,
    login: &str,
    check_possible: bool,
    is_linked_clone: bool,
) -> CenterPaintCache {
    let (head, open_work) = open_row_facts(reload, path, opened);
    let stored = reload
        .github_catalog_panel_cache
        .borrow()
        .get(path)
        .copied();
    let saved = saved_row_hint(path);
    let snap = if check_possible && !is_linked_clone {
        stored
    } else {
        stored.or_else(|| Some(local_settled_snapshot(path, login, saved)))
    };
    let work = row_work(open_work, snap.and_then(|snap| snap.head), saved);
    let inflight_here = reload
        .github_catalog_sync_inflight
        .borrow()
        .as_ref()
        .is_some_and(|inflight| inflight == path);
    let (archive, archive_offer) = archive_for(pane, path);
    CenterPaintCache {
        kind,
        signed_in,
        inflight: transfer_inflight(reload, Some(path)),
        checking: inflight_here || (check_possible && !is_linked_clone && snap.is_none()),
        archive,
        archive_offer,
        about_fetching: about_fetching(reload, slug),
        head,
        sync: snap,
        work,
    }
}

/// Head and work for the open row. Both are copied out of `changes.last`.
fn open_row_facts(
    reload: &HistoryReload,
    path: &Path,
    opened: &Option<PathBuf>,
) -> (Option<RepoHeadFacts>, Option<crate::library::NeedsWorkHint>) {
    if opened
        .as_deref()
        .is_none_or(|open| !super::library_picker::catalog_same_path(open, path))
    {
        return (None, None);
    }
    let status = reload.changes.last.borrow();
    (
        status.as_ref().map(RepoHeadFacts::from_status),
        status
            .as_ref()
            .map(|status| crate::library::library_work_hint(path, status)),
    )
}

fn archive_for(
    pane: &GithubCatalogPane,
    path: &Path,
) -> (Option<ArchiveFreshness>, Option<&'static str>) {
    let stored = pane.stored_freshness.borrow();
    let state = stored
        .as_ref()
        .filter(|(have, _)| have == path)
        .map(|(_, state)| *state);
    let offer = super::repo_facts::repo_archive_offer(path, stored.as_ref());
    (state, offer)
}

fn about_fetching(reload: &HistoryReload, slug: &str) -> bool {
    if !reload.github_catalog_about_inflight.get() {
        return false;
    }
    reload
        .github_catalog_about_inflight_slug
        .borrow()
        .as_deref()
        .is_some_and(|inflight| inflight.eq_ignore_ascii_case(slug))
}

fn transfer_inflight(reload: &HistoryReload, path: Option<&Path>) -> RepoInflight {
    let kind = path.and_then(|path| reload.repo_busy.kind(path));
    super::repo_busy::panel_inflight(kind, false)
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::prelude::{ButtonExt, IsA, WidgetExt};

    use super::*;
    use crate::github::{RepoPanelAction, RepoPanelView};

    fn cache_base() -> CenterPaintCache {
        CenterPaintCache {
            kind: CenterRowKind::Empty,
            signed_in: true,
            inflight: RepoInflight::Idle,
            checking: false,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            head: None,
            sync: None,
            work: None,
        }
    }

    #[gtk::test]
    fn center_action_is_cancelled_when_center_closes() {
        use gtk::prelude::*;

        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::ApplicationWindow>().ok())
            .expect("application window");
        let calls = Rc::new(std::cell::Cell::new(0));
        let recorded = calls.clone();
        let action = gtk::gio::SimpleAction::new("github-sign-in", None);
        action.connect_activate(move |_, _| recorded.set(recorded.get() + 1));
        window.add_action(&action);
        window.present();
        super::super::library_picker::present_github_catalog(&reload);
        let pane = reload
            .github_catalog_pane
            .borrow()
            .clone()
            .expect("center pane");
        let mut cache = cache_base();
        cache.kind = CenterRowKind::LocalNotOpen {
            path: PathBuf::from("/example/repo"),
        };
        cache.signed_in = false;
        cache.sync = Some(CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::CreateAndPush,
            linked: false,
            head_born: true,
            ahead: 0,
            behind: 0,
            publish: PublishNeed::CreateAndPush,
            catalog_need: None,
            head: None,
        });
        let view = github::repo_panel_view(&center_repo_facts(&cache));
        repo_panel::paint_repo_panel(
            &pane.panel,
            &view,
            center_target(&cache).as_ref(),
            &pane.about_edit,
            &pane.about_spin,
            false,
        );
        assert_eq!(
            repo_panel::enter_action(&pane.panel).map(|(action, _)| action),
            Some(RepoPanelAction::SignIn)
        );
        crate::test_support::pump_until("the window is mapped", || reload.overlay.is_mapped());
        assert!(dispatch_center_enter(&reload));
        crate::test_support::pump_until("the open Center action runs", || calls.get() == 1);
        assert!(dispatch_center_enter(&reload));
        super::super::library_picker::close_github_catalog(&reload);
        let done = Rc::new(std::cell::Cell::new(false));
        let idle = done.clone();
        glib::idle_add_local_once(move || idle.set(true));
        crate::test_support::pump_until("the queued action turn ran", || done.get());
        assert_eq!(
            calls.get(),
            1,
            "a closed Center dispatched its stale action"
        );
    }

    fn snap_push() -> CatalogPanelSnapshot {
        CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            head_born: true,
            ahead: 2,
            behind: 0,
            publish: PublishNeed::PushExisting,
            catalog_need: Some(crate::git::CatalogUpdateNeed::Current),
            head: Some(RepoHeadFacts {
                unborn: false,
                detached: false,
                has_conflicts: false,
                dirty: false,
            }),
        }
    }

    #[test]
    fn center_facts_come_from_the_cache_struct() {
        const SRC: &str = include_str!("center_panel.rs");
        let start = SRC.find("pub(crate) fn center_repo_facts").expect("facts");
        let rest = &SRC[start..];
        let end = rest.find("\npub(crate) fn ").expect("next");
        let body = &rest[..end];
        assert!(!body.contains("git::"), "{body}");
        assert!(!body.contains("load_status"));
        assert!(!body.contains("list_remotes"));
        assert!(!body.contains("http://"));
        assert!(!body.contains("https://"));

        let mut unknown = cache_base();
        unknown.kind = CenterRowKind::OpenLinked {
            path: PathBuf::from("/projects/notes"),
        };
        unknown.checking = true;
        let view = github::repo_panel_view(&center_repo_facts(&unknown));
        assert_eq!(view.primary.label, github::GITHUB_CATALOG_CHECKING);
        assert!(view.primary.visible);
        assert!(!view.primary.sensitive);

        let mut known = cache_base();
        known.kind = CenterRowKind::OpenLinked {
            path: PathBuf::from("/projects/notes"),
        };
        known.sync = Some(snap_push());
        let view = github::repo_panel_view(&center_repo_facts(&known));
        assert_eq!(view.primary.label, "Push 2 Commits");
        assert_eq!(view.primary.action, RepoPanelAction::Push);
    }

    fn button_face(button: &gtk::Button) -> (bool, String, String, bool, bool) {
        (
            button.is_visible(),
            button.label().unwrap_or_default().to_string(),
            button.tooltip_text().unwrap_or_default().to_string(),
            button.is_sensitive(),
            button.has_css_class("suggested-action"),
        )
    }

    fn faces(panel: &repo_panel::RepoPanelChrome) -> Vec<(bool, String, String, bool, bool)> {
        vec![
            button_face(&panel.primary),
            button_face(&panel.clone_repo),
            button_face(&panel.clone_archive),
            button_face(&panel.sign_in),
            button_face(&panel.links.github),
            button_face(&panel.links.folder),
        ]
    }

    fn paint_pair(facts: &RepoPanelFacts) -> (RepoPanelView, RepoPanelView) {
        let _ = facts;
        let rm = github::repo_panel_view(facts);
        let center = github::repo_panel_view(facts);
        (rm, center)
    }

    fn paint_both(facts: &RepoPanelFacts) {
        let view = github::repo_panel_view(facts);
        let rm = repo_panel::build_repo_panel_chrome();
        let center = repo_panel::build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let path = PathBuf::from("/projects/notes");
        let target = RepoPanelTarget::Path(path);
        repo_panel::paint_repo_panel(&rm, &view, Some(&target), &pencil, &spin, false);
        repo_panel::paint_repo_panel(&center, &view, Some(&target), &pencil, &spin, false);
        assert_eq!(faces(&rm), faces(&center), "{view:?}");
        assert_eq!(rm.links.github.label(), center.links.github.label());
        assert_eq!(rm.links.folder.label(), center.links.folder.label());
        assert_eq!(rm.progress.is_visible(), center.progress.is_visible());
        assert_eq!(rm.progress.text(), center.progress.text());
    }

    #[test]
    fn unopened_local_offer_follows_sign_in_and_head() {
        use crate::library::NeedsWorkHint;
        assert_eq!(
            unopened_local_offer(true, Some(NeedsWorkHint::Clean)),
            (RepositoryRemoteOffer::CreateAndPush, true)
        );
        assert_eq!(
            unopened_local_offer(true, Some(NeedsWorkHint::Unborn)),
            (RepositoryRemoteOffer::RefuseUnborn, false)
        );
        assert_eq!(
            unopened_local_offer(true, Some(NeedsWorkHint::Detached)),
            (RepositoryRemoteOffer::RefuseUnborn, false)
        );
        assert_eq!(
            unopened_local_offer(false, Some(NeedsWorkHint::Clean)),
            (RepositoryRemoteOffer::SignInFirst, true)
        );

        let path = PathBuf::from("/projects/notes");
        let mut born = cache_base();
        born.kind = CenterRowKind::LocalNotOpen { path: path.clone() };
        born.sync = Some(CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::CreateAndPush,
            linked: false,
            head_born: true,
            ahead: 0,
            behind: 0,
            publish: crate::github::PublishNeed::CreateAndPush,
            catalog_need: None,
            head: None,
        });
        let born_view = github::repo_panel_view(&center_repo_facts(&born));
        assert!(born_view.primary.visible && born_view.primary.suggested);
        assert_eq!(born_view.primary.action, RepoPanelAction::CreateAndPush);

        let mut unborn = born.clone();
        unborn.sync = Some(CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::RefuseUnborn,
            linked: false,
            head_born: false,
            ahead: 0,
            behind: 0,
            publish: crate::github::PublishNeed::RefuseUnborn,
            catalog_need: None,
            head: None,
        });
        let unborn_view = github::repo_panel_view(&center_repo_facts(&unborn));
        assert!(unborn_view.primary.visible);
        assert_eq!(unborn_view.primary.action, RepoPanelAction::RefuseUnborn);

        let mut signed_out = born.clone();
        signed_out.signed_in = false;
        let signed_view = github::repo_panel_view(&center_repo_facts(&signed_out));
        assert!(signed_view.sign_in.visible);
        assert!(!signed_view.primary.visible);
        assert_eq!(signed_view.sign_in.label, "Sign in with GitHub");
    }

    fn born_repo(dir: &std::path::Path) {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        std::fs::write(dir.join("note.txt"), "hi").expect("file");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("note.txt"))
            .expect("stage");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Test", "test@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
            .expect("commit");
    }

    fn path_remote(dir: &std::path::Path) -> String {
        let abs = dir.canonicalize().unwrap_or_else(|_| dir.to_path_buf());
        abs.to_string_lossy().replace('\\', "/")
    }

    fn closed_view(path: &std::path::Path, login: &str) -> (CatalogPanelSnapshot, RepoPanelView) {
        let hint = saved_row_hint(path);
        let snap = unopened_local_snapshot(path, login, hint);
        let mut cache = cache_base();
        cache.kind = CenterRowKind::LocalNotOpen {
            path: path.to_path_buf(),
        };
        cache.signed_in = github::github_signed_in(true, login);
        cache.sync = Some(snap);
        cache.work = row_work(None, snap.head, hint);
        cache.checking = !github::repository_remote_offer_is_create(snap.offer);
        let view = github::repo_panel_view(&center_repo_facts(&cache));
        (snap, view)
    }

    #[test]
    fn closed_local_with_a_file_remote_is_not_create_and_push() {
        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        let bare = root.path().join("notes.git");
        std::fs::create_dir(&work).expect("work");
        born_repo(&work);
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        git2::Repository::init_opts(&bare, &opts).expect("bare");
        let repo = git2::Repository::open(&work).expect("open");
        repo.remote("origin", &path_remote(&bare)).expect("origin");
        drop(repo);

        let (snap, view) = closed_view(&work, "octocat");
        assert_eq!(snap.offer, RepositoryRemoteOffer::PullPush);
        assert_ne!(snap.offer, RepositoryRemoteOffer::CreateAndPush);
        assert!(!snap.linked);
        assert_ne!(view.primary.action, RepoPanelAction::CreateAndPush);
        assert_ne!(view.primary.label, github::GITHUB_CATALOG_CREATE_PUSH);
    }

    #[test]
    fn closed_local_without_remotes_stays_create_and_push() {
        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        std::fs::create_dir(&work).expect("work");
        born_repo(&work);
        let (snap, view) = closed_view(&work, "octocat");
        assert_eq!(snap.offer, RepositoryRemoteOffer::CreateAndPush);
        assert!(snap.head_born);
        assert_eq!(view.primary.action, RepoPanelAction::CreateAndPush);
        assert_eq!(view.primary.label, github::GITHUB_CATALOG_CREATE_PUSH);
    }

    #[test]
    fn closed_local_remote_read_error_hides_create_and_push() {
        let root = tempfile::tempdir().expect("temp");
        let missing = root.path().join("not-a-repo");
        std::fs::create_dir(&missing).expect("dir");
        let (snap, view) = closed_view(&missing, "octocat");
        assert_eq!(snap.offer, RepositoryRemoteOffer::PullPush);
        assert_ne!(snap.offer, RepositoryRemoteOffer::CreateAndPush);
        assert_ne!(view.primary.action, RepoPanelAction::CreateAndPush);
        assert_ne!(view.primary.label, github::GITHUB_CATALOG_CREATE_PUSH);
    }

    fn linked() -> RepoPanelFacts {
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

    #[gtk::test]
    fn both_panels_paint_the_same_chrome_from_one_fact_set() {
        paint_both(&linked());

        let mut push = linked();
        push.sync = Some(GithubSyncNeed::Push { ahead: 3 });
        push.ahead = 3;
        paint_both(&push);

        let mut pull = linked();
        pull.sync = Some(GithubSyncNeed::Pull);
        pull.behind = 4;
        paint_both(&pull);

        let mut create = linked();
        create.linked = false;
        create.offer = RepositoryRemoteOffer::CreateAndPush;
        create.sync = Some(GithubSyncNeed::CreateAndPush);
        paint_both(&create);

        let mut signed_out = linked();
        signed_out.signed_in = false;
        paint_both(&signed_out);

        let mut stale = linked();
        stale.archive = Some(ArchiveFreshness::OutOfDate);
        stale.archive_offer = Some(crate::pack::manifest::ARCHIVE_UPDATE_LABEL);
        paint_both(&stale);

        let mut pushing = push.clone();
        pushing.inflight = RepoInflight::Pushing;
        paint_both(&pushing);

        let (rm, center) = paint_pair(&push);
        assert_eq!(rm, center);
        assert_eq!(rm.links.github.label, center.links.github.label);
        assert_eq!(rm.links.folder.label, center.links.folder.label);
    }

    fn present_card(child: &impl IsA<gtk::Widget>) -> crate::test_support::TestWindow {
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_default_size(299, 700);
        window.set_child(Some(child));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        crate::test_support::pump_until("the card is mapped", || {
            child.is_mapped() && child.width() > 0 && child.height() > 0
        });
        window
    }

    fn link_y(widget: &impl IsA<gtk::Widget>, root: &impl IsA<gtk::Widget>) -> f32 {
        widget
            .compute_point(root, &gtk::graphene::Point::new(0.0, 0.0))
            .expect("point in the card")
            .y()
    }

    #[gtk::test]
    fn open_links_same_in_both_panes() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let facts = linked();
        let view = github::repo_panel_view(&facts);
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let target = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));

        let rm_about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let rm_card = crate::window::repo_card::build_repo_card(&rm_about);
        let rm = repo_panel::build_repo_panel_chrome();
        repo_panel::mount_repo_panel(&rm_card.actions, &rm);
        crate::window::repo_card::place_repo_card_page(
            &rm_card.root,
            crate::window::repo_card::RepoCardSlot::Management,
        );
        repo_panel::paint_repo_panel(&rm, &view, Some(&target), &pencil, &spin, false);

        let center_about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let center_card = crate::window::repo_card::build_repo_card(&center_about);
        let center = repo_panel::build_repo_panel_chrome();
        repo_panel::mount_repo_panel(&center_card.actions, &center);
        crate::window::repo_card::place_repo_card_page(
            &center_card.root,
            crate::window::repo_card::RepoCardSlot::Center,
        );
        repo_panel::paint_repo_panel(&center, &view, Some(&target), &pencil, &spin, false);

        assert_eq!(faces(&rm), faces(&center));
        assert_eq!(rm.links.github.label(), center.links.github.label());
        assert_eq!(rm.links.folder.label(), center.links.folder.label());
        assert_eq!(
            button_text_pair(&rm),
            ("GitHub".to_string(), "Local Folder".to_string())
        );
        assert!(rm.links.github.is_sensitive() && rm.links.folder.is_sensitive());
        assert_eq!(
            rm.links.github.tooltip_text().as_deref(),
            Some("Open this repository on GitHub")
        );
        assert_eq!(
            rm.links.folder.tooltip_text().as_deref(),
            Some("Open the repository folder")
        );
        assert_eq!(
            rm.links.github.tooltip_text(),
            center.links.github.tooltip_text()
        );
        assert_eq!(
            rm.links.folder.tooltip_text(),
            center.links.folder.tooltip_text()
        );
        assert_eq!(
            rm.links.github.is_sensitive(),
            center.links.github.is_sensitive()
        );
        assert_eq!(
            rm.links.folder.is_sensitive(),
            center.links.folder.is_sensitive()
        );

        let rm_window = present_card(&rm_card.root);
        let center_window = present_card(&center_card.root);
        assert_eq!(
            link_y(&rm.links.github, &rm_card.root),
            link_y(&center.links.github, &center_card.root)
        );
        assert_eq!(
            link_y(&rm.links.folder, &rm_card.root),
            link_y(&center.links.folder, &center_card.root)
        );
        assert_eq!(
            link_y(&rm.links.github, &rm_card.root),
            link_y(&rm.links.folder, &rm_card.root)
        );
        drop(rm_window);
        drop(center_window);
    }

    fn button_text_pair(panel: &repo_panel::RepoPanelChrome) -> (String, String) {
        (
            panel.links.github.label().unwrap_or_default().to_string(),
            panel.links.folder.label().unwrap_or_default().to_string(),
        )
    }

    #[gtk::test]
    fn center_click_reports_the_selected_row_not_another_path() {
        let panel = repo_panel::build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let seen: Rc<RefCell<Vec<(RepoPanelAction, Option<RepoPanelTarget>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        repo_panel::connect_repo_panel(&panel, move |action, target| {
            record.borrow_mut().push((action, target));
        });

        let local = PathBuf::from("/projects/unopened-local");
        let mut local_cache = cache_base();
        local_cache.kind = CenterRowKind::LocalNotOpen {
            path: local.clone(),
        };
        let local_view = github::repo_panel_view(&center_repo_facts(&local_cache));
        assert_eq!(local_view.primary.action, RepoPanelAction::CreateAndPush);
        assert!(local_view.primary.suggested);
        assert_eq!(local_view.primary.tooltip, github::OPEN_THEN_CREATE_TOOLTIP);
        repo_panel::paint_repo_panel(
            &panel,
            &local_view,
            center_target(&local_cache).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.primary.emit_clicked();

        let slug = "acme/cloud".to_string();
        let mut cloud = cache_base();
        cloud.kind = CenterRowKind::Cloud { slug: slug.clone() };
        let cloud_view = github::repo_panel_view(&center_repo_facts(&cloud));
        repo_panel::paint_repo_panel(
            &panel,
            &cloud_view,
            center_target(&cloud).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.clone_repo.emit_clicked();

        let clone_path = PathBuf::from("/projects/other-clone");
        let mut push = cache_base();
        push.kind = CenterRowKind::ClonedNotOpen {
            path: clone_path.clone(),
        };
        push.sync = Some(snap_push());
        let push_view = github::repo_panel_view(&center_repo_facts(&push));
        assert_eq!(push_view.primary.action, RepoPanelAction::Push);
        repo_panel::paint_repo_panel(
            &panel,
            &push_view,
            center_target(&push).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.primary.emit_clicked();

        let got = seen.borrow().clone();
        assert_eq!(
            got,
            vec![
                (
                    RepoPanelAction::CreateAndPush,
                    Some(RepoPanelTarget::Path(local))
                ),
                (RepoPanelAction::Clone, Some(RepoPanelTarget::Slug(slug))),
                (
                    RepoPanelAction::Push,
                    Some(RepoPanelTarget::Path(clone_path))
                ),
            ]
        );
    }

    fn snap_pull(behind: usize) -> CatalogPanelSnapshot {
        CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            head_born: true,
            ahead: 0,
            behind,
            publish: PublishNeed::PushExisting,
            catalog_need: Some(crate::git::CatalogUpdateNeed::Pull),
            head: Some(RepoHeadFacts {
                unborn: false,
                detached: false,
                has_conflicts: false,
                dirty: false,
            }),
        }
    }

    #[gtk::test]
    fn closed_card_runs_on_its_own_path() {
        let panel = repo_panel::build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let seen: Rc<RefCell<Vec<(RepoPanelAction, Option<RepoPanelTarget>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        repo_panel::connect_repo_panel(&panel, move |action, target| {
            record.borrow_mut().push((action, target));
        });

        let local = PathBuf::from("/projects/closed-local");
        let mut behind = cache_base();
        behind.kind = CenterRowKind::LocalNotOpen {
            path: local.clone(),
        };
        behind.sync = Some(snap_pull(2));
        let behind_view = github::repo_panel_view(&center_repo_facts(&behind));
        assert_eq!(behind_view.primary.action, RepoPanelAction::Pull);
        repo_panel::paint_repo_panel(
            &panel,
            &behind_view,
            center_target(&behind).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.primary.emit_clicked();

        let clone = PathBuf::from("/projects/closed-clone");
        let mut pushing = cache_base();
        pushing.kind = CenterRowKind::ClonedNotOpen {
            path: clone.clone(),
        };
        pushing.sync = Some(snap_push());
        let push_view = github::repo_panel_view(&center_repo_facts(&pushing));
        assert_eq!(push_view.primary.action, RepoPanelAction::Push);
        repo_panel::paint_repo_panel(
            &panel,
            &push_view,
            center_target(&pushing).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.primary.emit_clicked();

        let mut conflicted = pushing.clone();
        let mut snap = snap_push();
        snap.head = Some(RepoHeadFacts {
            unborn: false,
            detached: false,
            has_conflicts: true,
            dirty: false,
        });
        conflicted.sync = Some(snap);
        let conflict_view = github::repo_panel_view(&center_repo_facts(&conflicted));
        assert_eq!(
            conflict_view.primary.action,
            RepoPanelAction::ResolveConflicts
        );
        repo_panel::paint_repo_panel(
            &panel,
            &conflict_view,
            center_target(&conflicted).as_ref(),
            &pencil,
            &spin,
            false,
        );
        panel.primary.emit_clicked();

        let mut idle = cache_base();
        idle.kind = CenterRowKind::ClonedNotOpen {
            path: clone.clone(),
        };
        idle.sync = Some(CatalogPanelSnapshot {
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            head_born: true,
            ahead: 0,
            behind: 0,
            publish: PublishNeed::PushExisting,
            catalog_need: Some(crate::git::CatalogUpdateNeed::Current),
            head: Some(RepoHeadFacts {
                unborn: false,
                detached: false,
                has_conflicts: false,
                dirty: false,
            }),
        });
        let idle_view = github::repo_panel_view(&center_repo_facts(&idle));
        assert!(idle_view.primary.visible);
        assert!(!idle_view.primary.sensitive);
        assert_eq!(idle_view.primary.action, RepoPanelAction::None);
        repo_panel::paint_repo_panel(
            &panel,
            &idle_view,
            center_target(&idle).as_ref(),
            &pencil,
            &spin,
            false,
        );
        assert_eq!(repo_panel::enter_action(&panel), None);

        let got = seen.borrow().clone();
        assert_eq!(
            got,
            vec![
                (RepoPanelAction::Pull, Some(RepoPanelTarget::Path(local))),
                (
                    RepoPanelAction::Push,
                    Some(RepoPanelTarget::Path(clone.clone()))
                ),
                (
                    RepoPanelAction::ResolveConflicts,
                    Some(RepoPanelTarget::Path(clone))
                ),
            ]
        );
    }

    #[test]
    fn no_check_falls_back_to_local_facts() {
        assert!(!sync_check_possible(false, true));
        assert!(!sync_check_possible(false, false));
        assert!(!sync_check_possible(true, false));
        assert!(sync_check_possible(true, true));

        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        let bare = root.path().join("notes.git");
        std::fs::create_dir(&work).expect("work");
        born_repo(&work);
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        git2::Repository::init_opts(&bare, &opts).expect("bare");
        git2::Repository::open(&work)
            .expect("open")
            .remote("origin", &path_remote(&bare))
            .expect("origin");

        let snap = local_settled_snapshot(&work, "", None);
        assert_eq!(snap.ahead, 1);
        assert_eq!(snap.offer, RepositoryRemoteOffer::PullPush);

        let rows = [
            (CenterRowKind::LocalNotOpen { path: work.clone() }, false),
            (
                CenterRowKind::LocalOpen {
                    path: work.clone(),
                    head_born: true,
                },
                true,
            ),
            (CenterRowKind::ClonedNotOpen { path: work.clone() }, false),
            (CenterRowKind::OpenLinked { path: work.clone() }, true),
        ];
        for (kind, is_open) in rows {
            let mut cache = cache_base();
            cache.kind = kind;
            cache.signed_in = true;
            cache.checking = false;
            cache.sync = Some(snap);
            let facts = center_repo_facts(&cache);
            assert_eq!(facts.is_open, is_open);
            let view = github::repo_panel_view(&facts);
            assert_eq!(view.primary.label, "Push 1 Commit");
            assert_eq!(view.primary.action, RepoPanelAction::Push);
            assert_ne!(view.primary.label, github::GITHUB_CATALOG_CHECKING);
        }

        let mut signed_out = cache_base();
        signed_out.kind = CenterRowKind::LocalNotOpen { path: work };
        signed_out.signed_in = false;
        signed_out.checking = false;
        signed_out.sync = Some(snap);
        let view = github::repo_panel_view(&center_repo_facts(&signed_out));
        assert!(view.sign_in.visible);
        assert_eq!(view.sign_in.label, "Sign in with GitHub");
        assert_ne!(view.primary.label, github::GITHUB_CATALOG_CHECKING);

        let src = include_str!("center_panel.rs");
        for name in ["fn local_cache", "fn worktree_cache"] {
            let start = src.find(name).expect(name);
            let rest = &src[start..];
            let end = rest.find("\nfn ").expect("next fn");
            let body = &rest[..end];
            assert!(
                body.contains("sync_check_possible") || body.contains("check_possible"),
                "{name}"
            );
            assert!(body.contains("local_settled_snapshot"), "{name}");
        }
    }

    #[test]
    fn unchecked_local_dirty_paints_open_to_commit() {
        use crate::library::cache::{store_library_row_cache, LibraryRowSnapshot};
        use crate::library::NeedsWorkHint;

        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        let bare = root.path().join("notes.git");
        std::fs::create_dir(&work).expect("work");
        born_repo(&work);
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        git2::Repository::init_opts(&bare, &opts).expect("bare");
        git2::Repository::open(&work)
            .expect("open")
            .remote("origin", &path_remote(&bare))
            .expect("origin");
        store_library_row_cache(
            &work,
            &LibraryRowSnapshot {
                status: Some(NeedsWorkHint::Dirty),
                github_owner: None,
                github_name: None,
                head_unix: None,
                unpublished_ahead: Some(0),
                upstream_behind: Some(0),
                github_pushed_unix: None,
            },
        )
        .expect("store");

        let saved = saved_row_hint(&work);
        assert_eq!(saved, Some(NeedsWorkHint::Dirty));
        let snap = unopened_local_snapshot(&work, "octocat", saved);
        assert!(snap.head.is_none());
        let mut cache = cache_base();
        cache.kind = CenterRowKind::LocalNotOpen { path: work.clone() };
        cache.checking = false;
        cache.sync = Some(snap);
        cache.archive = Some(ArchiveFreshness::NotArchived);
        cache.archive_offer = Some(crate::pack::manifest::ARCHIVE_FIRST_LABEL);
        cache.work = row_work(None, snap.head, saved);
        let facts = center_repo_facts(&cache);
        assert_eq!(facts.work, cache.work);
        assert_eq!(facts.work, Some(NeedsWorkHint::Dirty));
        let view = github::repo_panel_view(&facts);
        assert_eq!(view.primary.label, "Open to Commit");
        assert_eq!(view.primary.action, RepoPanelAction::OpenToCommit);
        assert!(view.primary.suggested && view.primary.sensitive);

        let mut clean = cache.clone();
        clean.work = Some(NeedsWorkHint::Clean);
        let clean_view = github::repo_panel_view(&center_repo_facts(&clean));
        assert_eq!(clean_view.primary.action, RepoPanelAction::Archive);

        let empty = center_repo_facts(&cache_base());
        assert_eq!(empty.work, None);
        let mut cloud = cache_base();
        cloud.kind = CenterRowKind::Cloud {
            slug: "acme/notes".into(),
        };
        assert_eq!(center_repo_facts(&cloud).work, None);

        let src = include_str!("center_panel.rs");
        let unopened = src.find("fn unopened_local_snapshot").expect("unopened");
        let unopened_body = &src[unopened..src[unopened..].find("\nfn ").expect("next") + unopened];
        assert!(!unopened_body.contains("load_library_row_cache"));
        let local = src.find("fn local_cache").expect("local");
        let local_body = &src[local..src[local..].find("\nfn ").expect("next") + local];
        assert_eq!(local_body.matches("saved_row_hint").count(), 1);
    }
}
