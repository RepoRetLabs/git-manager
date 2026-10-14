//! Open a repository after a Repository Center clone.
//!
//! The card button, Enter, and Ctrl+Enter carry an open-after flag.
//! The row download icon, the GitHub tab list, and Clone & Archive do not.
//! The open runs only when the Center still shows that row selected.
//! A Name and Email form that is already up closes first, so the leave
//! prompt does not sit on top of it. Saving that name is not required.

use std::path::Path;

use adw::prelude::{AdwApplicationWindowExt, AdwDialogExt, AlertDialogExt};
use gtk::glib;
use gtk::prelude::*;

use super::session::HistoryReload;

/// Whether a finished clone should open the repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloneThen {
    /// Toast, and leave the repository closed.
    Stay,
    /// Open when the Center still shows this row.
    Open,
}

/// True only for a successful open-after clone while that row is still selected.
#[must_use]
pub(crate) fn open_after_clone(
    cloned: bool,
    then: CloneThen,
    center_up: bool,
    selected_slug: Option<&str>,
    slug: &str,
) -> bool {
    cloned
        && then == CloneThen::Open
        && center_up
        && selected_slug.is_some_and(|selected| selected.eq_ignore_ascii_case(slug))
}

/// The Center dialog is up on the repository list, not Archived Repositories.
fn center_shows_list(reload: &HistoryReload) -> bool {
    let dialog = reload.github_catalog_dialog.borrow().clone();
    if dialog.is_none() {
        return false;
    }
    let stack = reload.github_catalog_stack.borrow().clone();
    let Some(stack) = stack else {
        return false;
    };
    stack.visible_child_name().as_deref() == Some(super::archive_center::GITHUB_PAGE)
}

/// The Name and Email form, when it is the dialog on screen.
fn git_identity_dialog(reload: &HistoryReload) -> Option<adw::AlertDialog> {
    let root = reload.overlay.root()?;
    let window = root.downcast::<adw::ApplicationWindow>().ok()?;
    let visible = window.visible_dialog()?;
    let alert = visible.downcast::<adw::AlertDialog>().ok()?;
    let heading = alert.heading().map(|text| text.to_string());
    if heading.as_deref() == Some("Name and Email") {
        Some(alert)
    } else {
        None
    }
}

fn open_when_selected(reload: &HistoryReload, slug: &str, path: &Path, then: CloneThen) {
    let center_up = center_shows_list(reload);
    let selected = super::center_keys::selected_slug(reload);
    if !open_after_clone(true, then, center_up, selected.as_deref(), slug) {
        return;
    }
    super::center_open::open_row_path(reload, path);
}

fn open_after_identity(reload: &HistoryReload, slug: &str, path: &Path, then: CloneThen) {
    let dialog = git_identity_dialog(reload);
    let Some(dialog) = dialog else {
        open_when_selected(reload, slug, path, then);
        return;
    };
    let reload = reload.clone();
    let slug = slug.to_string();
    let path = path.to_path_buf();
    dialog.connect_closed(move |_| {
        let reload = reload.clone();
        let slug = slug.clone();
        let path = path.clone();
        glib::idle_add_local_once(move || {
            open_when_selected(&reload, &slug, &path, then);
        });
    });
}

/// Open after the clone when the flag and the live selection say so.
///
/// The check runs again after the key handler's stack is clear. If the
/// Name and Email form is up, the open waits until that form closes.
pub(crate) fn finish(reload: &HistoryReload, slug: &str, path: &Path, then: CloneThen) {
    let center_up = center_shows_list(reload);
    let selected = super::center_keys::selected_slug(reload);
    if !open_after_clone(true, then, center_up, selected.as_deref(), slug) {
        return;
    }
    let reload = reload.clone();
    let slug = slug.to_string();
    let path = path.to_path_buf();
    glib::idle_add_local_once(move || {
        open_after_identity(&reload, &slug, &path, then);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_only_when_the_selection_matches() {
        assert!(open_after_clone(
            true,
            CloneThen::Open,
            true,
            Some("o/n"),
            "o/n"
        ));
        assert!(open_after_clone(
            true,
            CloneThen::Open,
            true,
            Some("O/N"),
            "o/n"
        ));
        assert!(!open_after_clone(
            true,
            CloneThen::Open,
            true,
            Some("o/other"),
            "o/n"
        ));
        assert!(!open_after_clone(true, CloneThen::Open, true, None, "o/n"));
        assert!(!open_after_clone(
            true,
            CloneThen::Open,
            false,
            Some("o/n"),
            "o/n"
        ));
        assert!(!open_after_clone(
            true,
            CloneThen::Stay,
            true,
            Some("o/n"),
            "o/n"
        ));
    }

    #[test]
    fn failure_never_opens() {
        assert!(!open_after_clone(
            false,
            CloneThen::Open,
            true,
            Some("o/n"),
            "o/n"
        ));
        assert!(!open_after_clone(
            false,
            CloneThen::Stay,
            true,
            Some("o/n"),
            "o/n"
        ));
        assert!(!open_after_clone(
            false,
            CloneThen::Open,
            false,
            None,
            "o/n"
        ));
        let home = include_str!("github_home.rs");
        let start = home.find("fn do_github_clone").expect("do_github_clone");
        let rest = &home[start..];
        let end = rest
            .find("\npub(crate) fn confirm_clone_archive")
            .expect("after do_github_clone");
        let body = &rest[..end];
        let sig_end = body.find(") {").expect("do_github_clone signature");
        let signature = &body[..sig_end];
        assert!(signature.contains("then:"));
        assert!(signature.contains("CloneThen"));
        assert_eq!(body.matches("finish_github_clone_ok").count(), 1);
        assert!(!body.contains("open_row_path"));
        let ok_at = body.find("Ok(path)").expect("ok arm");
        let err_at = body[ok_at..].find("Err(").expect("err arm");
        let worker = &body[ok_at..ok_at + err_at];
        assert!(!worker.contains("then"));
        assert!(!worker.contains("finish_github_clone_ok"));
        let on_ok_at = body.find("let on_ok").expect("on_ok");
        let enqueue_at = body[on_ok_at..].find("enqueue_with").expect("enqueue");
        let on_ok_closure = &body[on_ok_at..on_ok_at + enqueue_at];
        assert!(on_ok_closure.contains("finish_github_clone_ok"));
        let after_enqueue = &body[on_ok_at + enqueue_at..];
        let job_at = after_enqueue.find("CloneJob").expect("CloneJob");
        assert!(after_enqueue[job_at..].contains("on_ok"));
        let finish_at = home
            .find("fn finish_github_clone_ok")
            .expect("finish_github_clone_ok");
        let finish_end = home[finish_at..]
            .find("fn ensure_clone_owner")
            .expect("after finish");
        let finish_body = &home[finish_at..finish_at + finish_end];
        assert!(finish_body.contains("clone_open::finish"));
        assert!(!finish_body.contains("open_row_path"));
    }

    #[test]
    fn entry_points_pass_the_flag() {
        let repo = include_str!("repo_panel.rs");
        let clone_at = repo.find("RepoPanelAction::Clone =>").expect("clone arm");
        let next = repo[clone_at..]
            .find("RepoPanelAction::CloneAndArchive")
            .expect("archive arm");
        let clone_arm = &repo[clone_at..clone_at + next];
        assert!(clone_arm.contains("CloneThen::Open"));
        assert!(!clone_arm.contains("CloneThen::Stay"));

        let picker = include_str!("library_picker.rs");
        let suffix = picker
            .find("css_classes([\"flat\", \"circular\", \"repo-row-clone\"])")
            .expect("row clone icon");
        let suffix_body = &picker[suffix..suffix + 700];
        assert!(suffix_body.contains("CloneThen::Stay"));
        assert!(!suffix_body.contains("CloneThen::Open"));
        let primary = picker
            .find("fn activate_github_catalog_primary")
            .expect("primary");
        let primary_end = picker[primary..]
            .find("\npub(crate) fn run_github_catalog_pull")
            .expect("after primary");
        let primary_body = &picker[primary..primary + primary_end];
        assert!(primary_body.contains("CloneThen::Stay"));
        assert!(!primary_body.contains("CloneThen::Open"));

        let session = include_str!("session_bind.rs");
        let repos = session
            .find("repos_list.connect_row_activated")
            .expect("repos list");
        let repos_body = &session[repos..repos + 500];
        assert!(repos_body.contains("CloneThen::Stay"));
        assert!(!repos_body.contains("CloneThen::Open"));

        let keys = include_str!("center_keys.rs");
        let run_at = keys.find("fn run_enter").expect("run_enter");
        let run_end = keys[run_at..]
            .find("\npub(crate) fn footer_key")
            .expect("after run_enter");
        let run_body = &keys[run_at..run_at + run_end];
        let clone_row = run_body.find("CenterEnter::CloneRow").expect("clone row");
        let card = run_body.find("CenterEnter::CardButton").expect("card");
        assert!(run_body[clone_row..].contains("dispatch_repo_panel"));
        assert!(run_body[card..].contains("dispatch_center_enter"));
        let center = include_str!("center_panel.rs");
        let enter = center
            .find("fn dispatch_center_enter")
            .expect("center enter");
        let enter_end = center[enter..].find("\nfn ").expect("after center enter");
        assert!(center[enter..enter + enter_end].contains("dispatch_repo_panel"));
    }

    #[test]
    fn clone_face_reads_clone_and_open() {
        use crate::github::{RepoInflight, RepoPanelAction, RepoPanelFacts, RepositoryRemoteOffer};
        use crate::pack::manifest::ArchiveFreshness;
        let facts = RepoPanelFacts {
            has_worktree: false,
            is_open: false,
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: true,
            head_born: true,
            sync: None,
            ahead: 0,
            behind: 0,
            signed_in: true,
            inflight: RepoInflight::Idle,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            work: None,
        };
        let view = crate::github::repo_panel_view(&facts);
        assert_eq!(view.clone_repo.label, "Clone and Open");
        assert_eq!(view.clone_repo.action, RepoPanelAction::Clone);
        assert_eq!(
            view.clone_repo.tooltip,
            "Clone this repository, then open it"
        );
    }

    #[gtk::test]
    fn clone_and_open_fits_the_slot() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let provider = gtk::CssProvider::new();
        provider.load_from_string(include_str!("../../../data/theme-selector.css"));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let about = super::super::github_home::build_github_about_editor();
        let card = super::super::repo_card::build_repo_card(&about.root);
        let panel = super::super::repo_panel::build_repo_panel_chrome();
        super::super::repo_panel::mount_repo_panel(&card.actions, &panel);
        let facts = crate::github::RepoPanelFacts {
            has_worktree: false,
            is_open: false,
            offer: crate::github::RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: true,
            head_born: true,
            sync: None,
            ahead: 0,
            behind: 0,
            signed_in: true,
            inflight: crate::github::RepoInflight::Idle,
            archive: Some(crate::pack::manifest::ArchiveFreshness::Current),
            archive_offer: None,
            about_fetching: false,
            work: None,
        };
        let view = crate::github::repo_panel_view(&facts);
        super::super::repo_panel::paint_repo_panel(
            &panel,
            &view,
            None,
            &about.button,
            &about.spin,
            false,
        );
        super::super::repo_card::place_repo_card_page(
            &card.root,
            super::super::repo_card::RepoCardSlot::Center,
        );
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_default_size(299, 700);
        window.set_child(Some(&card.root));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        let label = panel
            .clone_repo
            .child()
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .expect("clone label");
        crate::test_support::pump_until("the clone label is allocated", || {
            label.is_mapped() && label.width() > 0
        });
        assert_eq!(label.text().as_str(), "Clone and Open");
        let (_min, natural, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
        assert!(
            label.width() >= natural,
            "Clone and Open allocated {} natural {natural}",
            label.width()
        );
        assert!(!label.layout().is_ellipsized());
        assert_eq!(
            panel.slot.height(),
            super::super::repo_card::REPO_CARD_ACTION_PX
        );
        let (_, height, _, _) = card.root.measure(gtk::Orientation::Vertical, 275);
        assert_eq!(height, super::super::repo_card::REPO_CARD_HEIGHT_PX);
        drop(window);
    }
}
