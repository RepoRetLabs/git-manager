//! Shared repository panel chrome. The view comes from [`crate::github::repo_panel_view`].

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;

use super::session::HistoryReload;
use crate::github::{self, RepoPanelAction, RepoPanelView};

/// Buttons under the shared card. Repository Management mounts these.
#[derive(Clone)]
pub(crate) struct RepoPanelChrome {
    pub primary: gtk::Button,
    pub check_spin: gtk::Spinner,
    pub row: gtk::Box,
    pub progress: gtk::ProgressBar,
    pub sign_in: gtk::Button,
    pub footer: gtk::Button,
    pub open: gtk::Button,
    pub clone_repo: gtk::Button,
    pub clone_archive: gtk::Button,
    pub target: Rc<RefCell<Option<PathBuf>>>,
    primary_action: Rc<Cell<RepoPanelAction>>,
    footer_action: Rc<Cell<RepoPanelAction>>,
    open_action: Rc<Cell<RepoPanelAction>>,
    clone_action: Rc<Cell<RepoPanelAction>>,
    clone_archive_action: Rc<Cell<RepoPanelAction>>,
    sign_in_action: Rc<Cell<RepoPanelAction>>,
}

fn action_button(label: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .receives_default(true)
        .css_classes([
            "file-versions-text",
            "library-github-pull-push",
            "change-github-push",
        ])
        .visible(false)
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    super::library_picker::preview_button_may_ellipsize(&button);
    button
}

/// Build the action row, sign-in, clones, and footer. The card frame stays outside.
#[must_use]
pub(crate) fn build_repo_panel_chrome() -> RepoPanelChrome {
    let primary = action_button("All commits Pushed");
    primary.set_tooltip_text(Some("All commits are on GitHub"));
    let check_spin = gtk::Spinner::builder()
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .margin_start(10)
        .can_target(false)
        .width_request(16)
        .height_request(16)
        .visible(false)
        .build();
    check_spin.update_property(&[gtk::accessible::Property::Label(
        github::GITHUB_CATALOG_CHECKING,
    )]);
    let face = gtk::Overlay::new();
    face.set_hexpand(true);
    face.set_child(Some(&primary));
    face.add_overlay(&check_spin);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_halign(gtk::Align::Fill);
    row.set_hexpand(true);
    row.append(&face);
    let progress = gtk::ProgressBar::builder()
        .show_text(true)
        .hexpand(true)
        .visible(false)
        .css_classes(["change-github-push-progress"])
        .build();
    let sign_in = action_button(github::AccountChrome::SIGN_IN_LABEL);
    let footer = gtk::Button::builder()
        .label("Open on GitHub")
        .halign(gtk::Align::Center)
        .has_frame(false)
        .css_classes(["flat", "link", "change-github-open"])
        .visible(false)
        .build();
    super::library_picker::preview_button_may_ellipsize(&footer);
    let open = action_button(github::GITHUB_CATALOG_OPEN);
    let clone_repo = action_button(github::GITHUB_CATALOG_CLONE);
    let clone_archive = action_button(github::GITHUB_CATALOG_CLONE_ARCHIVE);
    RepoPanelChrome {
        primary,
        check_spin,
        row,
        progress,
        sign_in,
        footer,
        open,
        clone_repo,
        clone_archive,
        target: Rc::new(RefCell::new(None)),
        primary_action: Rc::new(Cell::new(RepoPanelAction::None)),
        footer_action: Rc::new(Cell::new(RepoPanelAction::None)),
        open_action: Rc::new(Cell::new(RepoPanelAction::Open)),
        clone_action: Rc::new(Cell::new(RepoPanelAction::Clone)),
        clone_archive_action: Rc::new(Cell::new(RepoPanelAction::CloneAndArchive)),
        sign_in_action: Rc::new(Cell::new(RepoPanelAction::SignIn)),
    }
}

/// Pack the panel under the card's action box. Order is sign-in, primary, progress, footer.
pub(crate) fn mount_repo_panel(actions: &gtk::Box, panel: &RepoPanelChrome) {
    actions.append(&panel.sign_in);
    actions.append(&panel.open);
    actions.append(&panel.clone_repo);
    actions.append(&panel.clone_archive);
    actions.append(&panel.row);
    actions.append(&panel.progress);
    actions.append(&panel.footer);
}

fn paint_button(button: &gtk::Button, face: &crate::github::RepoPanelButton, hold_label: bool) {
    button.set_visible(face.visible);
    button.set_sensitive(face.sensitive);
    button.set_tooltip_text(Some(face.tooltip.as_str()));
    if face.visible && !hold_label {
        button.set_label(&face.label);
        button.update_property(&[gtk::accessible::Property::Label(face.label.as_str())]);
    }
    if face.suggested && face.sensitive {
        button.add_css_class("suggested-action");
    } else {
        button.remove_css_class("suggested-action");
    }
}

/// Apply one view. `hold_primary_label` keeps a live push count on the button.
pub(crate) fn paint_repo_panel(
    panel: &RepoPanelChrome,
    view: &RepoPanelView,
    path: Option<&Path>,
    pencil: &gtk::Button,
    about_spin: &gtk::Spinner,
    hold_primary_label: bool,
) {
    *panel.target.borrow_mut() = path.map(Path::to_path_buf);
    panel.primary_action.set(view.primary.action);
    panel.footer_action.set(view.footer.action);
    panel.open_action.set(view.open.action);
    panel.clone_action.set(view.clone_repo.action);
    panel.clone_archive_action.set(view.clone_archive.action);
    panel.sign_in_action.set(view.sign_in.action);
    paint_button(&panel.primary, &view.primary, hold_primary_label);
    paint_button(&panel.sign_in, &view.sign_in, false);
    paint_button(&panel.footer, &view.footer, false);
    paint_button(&panel.open, &view.open, false);
    paint_button(&panel.clone_repo, &view.clone_repo, false);
    paint_button(&panel.clone_archive, &view.clone_archive, false);
    let checking = view.primary.label == github::GITHUB_CATALOG_CHECKING;
    panel.check_spin.set_visible(checking);
    if checking {
        panel.check_spin.start();
    } else {
        panel.check_spin.stop();
    }
    // A live push count owns the button. A pull already wrote Pulling… on the bar.
    if !hold_primary_label {
        if let Some(text) = view.progress {
            panel.progress.set_text(Some(text));
            panel.progress.set_visible(true);
            panel
                .progress
                .update_property(&[gtk::accessible::Property::Label(text)]);
        } else {
            panel.progress.set_visible(false);
        }
    }
    pencil.set_visible(view.pencil_visible);
    about_spin.set_visible(view.about_fetching);
    about_spin.set_opacity(if view.about_fetching { 1.0 } else { 0.0 });
    if view.about_fetching {
        about_spin.start();
    } else {
        about_spin.stop();
    }
}

/// Clicks report the painted action and the panel path. The path is copied out first.
pub(crate) fn connect_repo_panel(
    panel: &RepoPanelChrome,
    on_click: impl Fn(RepoPanelAction, Option<PathBuf>) + 'static,
) {
    let on_click: Rc<dyn Fn(RepoPanelAction, Option<PathBuf>)> = Rc::new(on_click);
    let wire = |button: &gtk::Button,
                action: &Rc<Cell<RepoPanelAction>>,
                target: &Rc<RefCell<Option<PathBuf>>>,
                on_click: &Rc<dyn Fn(RepoPanelAction, Option<PathBuf>)>| {
        let action = Rc::clone(action);
        let target = Rc::clone(target);
        let on_click = Rc::clone(on_click);
        button.connect_clicked(move |_| {
            let path = target.borrow().clone();
            let act = action.get();
            on_click(act, path);
        });
    };
    wire(
        &panel.primary,
        &panel.primary_action,
        &panel.target,
        &on_click,
    );
    wire(
        &panel.footer,
        &panel.footer_action,
        &panel.target,
        &on_click,
    );
    wire(&panel.open, &panel.open_action, &panel.target, &on_click);
    wire(
        &panel.clone_repo,
        &panel.clone_action,
        &panel.target,
        &on_click,
    );
    wire(
        &panel.clone_archive,
        &panel.clone_archive_action,
        &panel.target,
        &on_click,
    );
    wire(
        &panel.sign_in,
        &panel.sign_in_action,
        &panel.target,
        &on_click,
    );
}

/// Run the action that was painted for `path`. Archive never closes the repository.
pub(crate) fn dispatch_repo_panel(
    reload: &HistoryReload,
    action: RepoPanelAction,
    path: Option<PathBuf>,
) {
    let Some(path) = path else {
        return;
    };
    match action {
        RepoPanelAction::None | RepoPanelAction::Clone | RepoPanelAction::CloneAndArchive => {}
        RepoPanelAction::SignIn => {
            reload
                .overlay
                .activate_action("win.github-sign-in", None)
                .ok();
        }
        RepoPanelAction::OpenFolder => super::library_picker::show_path_in_files(reload, &path),
        RepoPanelAction::OpenOnGitHub => {
            super::github_home::launch_github_browser_action(
                reload,
                super::github_home::GithubBrowserKind::Open,
            );
        }
        RepoPanelAction::Open => super::library_picker::open_catalog_worktree(reload, &path),
        RepoPanelAction::Archive | RepoPanelAction::UpdateArchive => {
            super::library_picker::present_archive_for_path(reload, path, false);
        }
        RepoPanelAction::Push => {
            *reload.repo_confirm_path.borrow_mut() = Some(path);
            super::files_changes::sync_github_publish_bar(
                reload,
                reload.changes.last.borrow().as_ref(),
            );
        }
        RepoPanelAction::ConfirmPush => {
            reload.repo_confirm_path.borrow_mut().take();
            super::repo_watch::confirm_push(reload);
        }
        RepoPanelAction::CreateAndPush => {
            let login = crate::settings::load_github_login(reload.settings.as_ref());
            let cache = reload.github_repos.borrow().clone();
            let head = {
                let status = reload.changes.last.borrow();
                status
                    .as_ref()
                    .map(super::repo_facts::RepoHeadFacts::from_status)
            };
            let suggested =
                super::repo_facts::classify_repo_sync(&path, head, &login, &cache, None)
                    .map(|class| class.suggested_name)
                    .unwrap_or_default();
            super::publish_dialog::present_publish_dialog(reload, &path, &suggested, false);
        }
        RepoPanelAction::RefuseUnborn => {
            reload.overlay.add_toast(adw::Toast::new(
                "Commit locally before creating a GitHub repository and pushing.",
            ));
        }
        RepoPanelAction::Pull => {
            let remotes = crate::git::list_remotes(&path).unwrap_or_default();
            super::repo_watch::run_github_sync_pull(reload, &path, &remotes);
        }
        RepoPanelAction::StageDirty => {
            super::repo_watch::present_github_sync_pull_dirty(reload, &path);
        }
        RepoPanelAction::ResolveConflicts => {
            super::repo_watch::present_github_sync_conflicts(reload, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::prelude::ButtonExt;

    use super::*;
    use crate::github::{GithubSyncNeed, RepoInflight, RepoPanelFacts, RepositoryRemoteOffer};
    use crate::pack::manifest::ArchiveFreshness;

    fn linked() -> RepoPanelFacts {
        RepoPanelFacts {
            has_worktree: true,
            is_open: true,
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: false,
            head_born: true,
            sync: Some(GithubSyncNeed::Pull),
            ahead: 0,
            behind: 2,
            signed_in: true,
            inflight: RepoInflight::Idle,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            confirm_armed: false,
            about_fetching: false,
        }
    }

    #[gtk::test]
    fn rm_painter_follows_the_view_and_click_reports_the_path() {
        let panel = build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let path = PathBuf::from("/projects/notes");
        let seen: Rc<RefCell<Vec<(RepoPanelAction, Option<PathBuf>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        connect_repo_panel(&panel, move |action, path| {
            record.borrow_mut().push((action, path));
        });

        let pull = github::repo_panel_view(&linked());
        paint_repo_panel(&panel, &pull, Some(&path), &pencil, &spin, false);
        assert_eq!(
            panel.primary.label().as_deref(),
            Some(pull.primary.label.as_str())
        );
        assert_eq!(
            panel.primary.tooltip_text().as_deref(),
            Some(pull.primary.tooltip.as_str())
        );
        assert_eq!(panel.primary.is_visible(), pull.primary.visible);
        assert_eq!(panel.primary.is_sensitive(), pull.primary.sensitive);
        assert!(pencil.is_visible());
        panel.primary.emit_clicked();

        let mut idle = linked();
        idle.sync = Some(GithubSyncNeed::Idle);
        let idle_view = github::repo_panel_view(&idle);
        paint_repo_panel(&panel, &idle_view, Some(&path), &pencil, &spin, false);
        assert!(!panel.primary.is_sensitive());
        assert_eq!(panel.primary.label().as_deref(), Some("All commits Pushed"));

        let mut signed_out = linked();
        signed_out.signed_in = false;
        let signed = github::repo_panel_view(&signed_out);
        paint_repo_panel(&panel, &signed, Some(&path), &pencil, &spin, false);
        assert!(panel.sign_in.is_visible());
        assert!(!panel.primary.is_visible());
        panel.sign_in.emit_clicked();

        let got = seen.borrow().clone();
        assert_eq!(
            got,
            vec![
                (RepoPanelAction::Pull, Some(path.clone())),
                (RepoPanelAction::SignIn, Some(path)),
            ]
        );
    }
}
