//! Shared repository panel chrome. The view comes from [`crate::github::repo_panel_view`].

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::prelude::*;

use super::session::HistoryReload;
use crate::github::{self, RepoPanelAction, RepoPanelView};

/// The repository the painted buttons act on. A cloud row has a slug and no path.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RepoPanelTarget {
    Path(PathBuf),
    Slug(String),
}

/// Buttons under the shared card. Repository Management and Repository Center mount these.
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
    pub slot_a: gtk::Box,
    pub slot_b: gtk::Box,
    pub action_pair: gtk::Box,
    pub footer_slot: gtk::Box,
    pub target: Rc<RefCell<Option<RepoPanelTarget>>>,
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
        .valign(gtk::Align::Center)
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
    let slot_a = action_slot(super::repo_card::REPO_CARD_ACTION_PX);
    let slot_b = action_slot(super::repo_card::REPO_CARD_ACTION_PX);
    let action_pair = action_slot(super::repo_card::REPO_CARD_ACTIONS_PAIR_PX);
    action_pair.set_spacing(super::repo_card::REPO_CARD_ACTION_GAP_PX);
    let footer_slot = action_slot(super::repo_card::REPO_CARD_FOOTER_PX);
    // Slot A is the top action. Slot B sits on the footer.
    slot_a.append(&open);
    slot_a.append(&clone_repo);
    slot_a.append(&progress);
    slot_b.append(&sign_in);
    slot_b.append(&row);
    slot_b.append(&clone_archive);
    action_pair.append(&slot_a);
    action_pair.append(&slot_b);
    footer_slot.append(&footer);
    row.set_visible(false);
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
        slot_a,
        slot_b,
        action_pair,
        footer_slot,
        target: Rc::new(RefCell::new(None)),
        primary_action: Rc::new(Cell::new(RepoPanelAction::None)),
        footer_action: Rc::new(Cell::new(RepoPanelAction::None)),
        open_action: Rc::new(Cell::new(RepoPanelAction::Open)),
        clone_action: Rc::new(Cell::new(RepoPanelAction::Clone)),
        clone_archive_action: Rc::new(Cell::new(RepoPanelAction::CloneAndArchive)),
        sign_in_action: Rc::new(Cell::new(RepoPanelAction::SignIn)),
    }
}

fn action_slot(height: i32) -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    slot.set_height_request(height);
    slot.set_vexpand(false);
    slot.set_hexpand(true);
    slot.set_valign(gtk::Align::Start);
    slot.add_css_class("repo-card-slot");
    slot
}

fn move_widget(widget: &impl IsA<gtk::Widget>, dest: &gtk::Box) {
    let widget = widget.upcast_ref::<gtk::Widget>();
    let dest_widget = dest.upcast_ref::<gtk::Widget>();
    if widget.parent().is_some_and(|parent| parent == *dest_widget) {
        return;
    }
    widget.unparent();
    dest.append(widget);
}

/// The primary row stays in action B. Open sits in action A when that primary
/// is showing beside it, and in action B when Open is the only button.
/// The slot boxes stay put.
fn place_primary_row(panel: &RepoPanelChrome, primary_visible: bool) {
    let beside_primary = panel.open.is_visible() && primary_visible;
    let dest = if beside_primary {
        &panel.slot_a
    } else {
        &panel.slot_b
    };
    move_widget(&panel.open, dest);
    // Hide the button's row, not the 34px slot, so an empty primary leaves no gap.
    // Use the view flag: the row starts hidden, so the button's effective
    // visibility would still be false until this row is shown.
    panel.row.set_visible(primary_visible);
}

/// Pack the fixed action pair and the footer slot. Buttons already sit in those slots.
pub(crate) fn mount_repo_panel(actions: &gtk::Box, panel: &RepoPanelChrome) {
    actions.append(&panel.action_pair);
    actions.append(&panel.footer_slot);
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
    target: Option<&RepoPanelTarget>,
    pencil: &gtk::Button,
    about_spin: &gtk::Spinner,
    hold_primary_label: bool,
) {
    *panel.target.borrow_mut() = target.cloned();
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
    place_primary_row(panel, view.primary.visible);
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
    on_click: impl Fn(RepoPanelAction, Option<RepoPanelTarget>) + 'static,
) {
    let on_click: Rc<dyn Fn(RepoPanelAction, Option<RepoPanelTarget>)> = Rc::new(on_click);
    let wire = |button: &gtk::Button,
                action: &Rc<Cell<RepoPanelAction>>,
                target: &Rc<RefCell<Option<RepoPanelTarget>>>,
                on_click: &Rc<dyn Fn(RepoPanelAction, Option<RepoPanelTarget>)>| {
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

/// Enter runs the highlighted button.
///
/// A visible, sensitive, non-[`RepoPanelAction::None`] button with the suggested
/// style wins, in primary, open, then clone order. When none is suggested, that
/// same order is the fallback.
#[must_use]
pub(crate) fn enter_action(panel: &RepoPanelChrome) -> Option<(RepoPanelAction, RepoPanelTarget)> {
    let target = panel.target.borrow().clone()?;
    let choices = [
        (&panel.primary, panel.primary_action.get()),
        (&panel.open, panel.open_action.get()),
        (&panel.clone_repo, panel.clone_action.get()),
    ];
    let ready = |button: &gtk::Button, action: RepoPanelAction| {
        button.is_visible() && button.is_sensitive() && action != RepoPanelAction::None
    };
    for (button, action) in choices {
        if ready(button, action) && button.has_css_class("suggested-action") {
            return Some((action, target.clone()));
        }
    }
    for (button, action) in choices {
        if ready(button, action) {
            return Some((action, target.clone()));
        }
    }
    None
}

/// Why Create & Push must not open another repository.
pub(crate) const CREATE_BLOCK_PUSH: &str = "A push is already in progress.";
pub(crate) const CREATE_BLOCK_CREATE: &str = "A create is already in progress.";
pub(crate) const CREATE_BLOCK_ARCHIVE: &str = "An archive is already in progress.";
pub(crate) const CREATE_BLOCK_MERGE: &str = "Finish the merge before opening another repository.";

fn create_continue_block(reload: &HistoryReload) -> Option<&'static str> {
    if reload.repo_busy.any(&[
        super::repo_busy::BusyKind::Pulling,
        super::repo_busy::BusyKind::Pushing,
    ]) {
        return Some(CREATE_BLOCK_PUSH);
    }
    if reload
        .repo_busy
        .any(&[super::repo_busy::BusyKind::Creating])
    {
        return Some(CREATE_BLOCK_CREATE);
    }
    if reload.archive_writing.get() {
        return Some(CREATE_BLOCK_ARCHIVE);
    }
    let open = reload.opened_repo.borrow().clone();
    if open
        .as_deref()
        .is_some_and(|path| crate::git::merge_in_progress(path).unwrap_or(false))
    {
        return Some(CREATE_BLOCK_MERGE);
    }
    None
}

/// Suggested publish name from `path`'s own status. Not the previously open repository.
pub(crate) fn publish_suggested_name(reload: &HistoryReload, path: &std::path::Path) -> String {
    let login = crate::settings::load_github_login(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    publish_suggested_name_for(path, &login, &cache)
}

pub(crate) fn publish_suggested_name_for(
    path: &std::path::Path,
    login: &str,
    cache: &[crate::github::GithubRemoteRepo],
) -> String {
    let status = crate::git::load_status(path).ok();
    let head = status
        .as_ref()
        .map(super::repo_facts::RepoHeadFacts::from_status);
    super::repo_facts::classify_repo_sync(path, head, login, cache, None)
        .map(|class| class.suggested_name)
        .unwrap_or_default()
}

/// Stop Create & Push before a dialog or a create when this path has a remote.
///
/// A remote read error also stops. `None` means the path has no remotes.
pub(crate) fn create_and_push_stop(path: &std::path::Path) -> Option<String> {
    let name = crate::recents::basename_label(path);
    match crate::git::list_remotes(path) {
        Ok(remotes) => github::create_and_push_remote_refusal(&name, remotes.len()),
        Err(err) => Some(format!("Could not list remotes: {err}")),
    }
}

/// Create & Push. An already-open path presents the dialog. Any other path
/// closes the Center, opens that path, and presents only when the open took.
pub(crate) fn run_create_and_push(
    path: &std::path::Path,
    already_open: bool,
    blocked: Option<&str>,
    close_center: &mut dyn FnMut(),
    open_repo: &mut dyn FnMut(&std::path::Path) -> Option<PathBuf>,
    suggested_name: &mut dyn FnMut(&std::path::Path) -> String,
    present: &mut dyn FnMut(&std::path::Path, &str),
    toast: &mut dyn FnMut(&str),
) {
    if let Some(reason) = blocked {
        toast(reason);
        return;
    }
    if let Some(text) = create_and_push_stop(path) {
        toast(&text);
        return;
    }
    if already_open {
        let name = suggested_name(path);
        present(path, &name);
        return;
    }
    close_center();
    let opened = open_repo(path);
    if !super::library_picker::open_took(opened.as_deref(), path) {
        return;
    }
    let name = suggested_name(path);
    present(path, &name);
}

fn target_path(target: &RepoPanelTarget) -> Option<PathBuf> {
    match target {
        RepoPanelTarget::Path(path) => Some(path.clone()),
        RepoPanelTarget::Slug(_) => None,
    }
}

/// Run the action that was painted for `target`. Archive never closes the repository.
pub(crate) fn dispatch_repo_panel(
    reload: &HistoryReload,
    action: RepoPanelAction,
    target: Option<RepoPanelTarget>,
) {
    let Some(target) = target else {
        return;
    };
    let path = target_path(&target);
    match action {
        RepoPanelAction::None => {}
        RepoPanelAction::Clone => {
            if let RepoPanelTarget::Slug(slug) = &target {
                super::github_home::confirm_github_clone(reload, slug);
            }
        }
        RepoPanelAction::CloneAndArchive => {
            if let RepoPanelTarget::Slug(slug) = &target {
                super::github_home::confirm_clone_archive(reload, slug);
            }
        }
        RepoPanelAction::SignIn => {
            reload
                .overlay
                .activate_action("win.github-sign-in", None)
                .ok();
        }
        RepoPanelAction::OpenFolder => {
            let Some(path) = path else {
                return;
            };
            super::library_picker::show_path_in_files(reload, &path);
        }
        RepoPanelAction::OpenOnGitHub => {
            super::library_picker::open_panel_on_github(reload, &target);
        }
        RepoPanelAction::Open => {
            let Some(path) = path else {
                return;
            };
            super::library_picker::open_catalog_worktree(reload, &path);
        }
        RepoPanelAction::Archive | RepoPanelAction::UpdateArchive => {
            let Some(path) = path else {
                return;
            };
            super::library_picker::present_archive_for_path(reload, path, false);
        }
        RepoPanelAction::Push => {
            let Some(path) = path else {
                return;
            };
            if super::repo_busy::refuse_if_busy(reload, &path) {
                return;
            }
            *reload.repo_confirm_path.borrow_mut() = Some(path);
            let status = reload.changes.last.borrow();
            super::files_changes::sync_github_publish_bar(reload, status.as_ref());
            drop(status);
            super::center_panel::paint_center_selection(reload);
            super::center_panel::focus_center_primary(reload);
        }
        RepoPanelAction::ConfirmPush => {
            let Some(path) = path else {
                return;
            };
            reload.repo_confirm_path.borrow_mut().take();
            super::repo_watch::confirm_push_path(reload, &path);
        }
        RepoPanelAction::CreateAndPush => {
            let Some(path) = path else {
                return;
            };
            let opened = reload.opened_repo.borrow().clone();
            let already_open = super::library_picker::open_took(opened.as_deref(), &path);
            if already_open {
                run_create_and_push(
                    &path,
                    true,
                    None,
                    &mut || {},
                    &mut |_| Some(path.clone()),
                    &mut |path| publish_suggested_name(reload, path),
                    &mut |path, name| {
                        super::publish_dialog::present_publish_dialog(reload, path, name, false);
                    },
                    &mut |text| {
                        reload.overlay.add_toast(adw::Toast::new(text));
                    },
                );
                return;
            }
            if let Some(reason) = create_continue_block(reload) {
                reload.overlay.add_toast(adw::Toast::new(reason));
                return;
            }
            if let Some(text) = create_and_push_stop(&path) {
                reload.overlay.add_toast(adw::Toast::new(&text));
                return;
            }
            super::open_followup::open_then(
                reload,
                &path,
                super::open_followup::OpenFollowup::CreateAndPush,
            );
        }
        RepoPanelAction::RefuseUnborn => {
            reload.overlay.add_toast(adw::Toast::new(
                "Commit locally before creating a GitHub repository and pushing.",
            ));
        }
        RepoPanelAction::Pull => {
            let Some(path) = path else {
                return;
            };
            let remotes = crate::git::list_remotes(&path).unwrap_or_default();
            super::repo_watch::run_github_sync_pull(reload, &path, &remotes);
        }
        RepoPanelAction::StageDirty => {
            let Some(path) = path else {
                return;
            };
            super::repo_watch::present_github_sync_pull_dirty(reload, &path);
        }
        RepoPanelAction::ResolveConflicts => {
            let Some(path) = path else {
                return;
            };
            super::repo_watch::present_github_sync_conflicts(reload, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::prelude::{ButtonExt, WidgetExt};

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
        let target = RepoPanelTarget::Path(path.clone());
        let seen: Rc<RefCell<Vec<(RepoPanelAction, Option<RepoPanelTarget>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&seen);
        connect_repo_panel(&panel, move |action, target| {
            record.borrow_mut().push((action, target));
        });

        let pull = github::repo_panel_view(&linked());
        paint_repo_panel(&panel, &pull, Some(&target), &pencil, &spin, false);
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
        paint_repo_panel(&panel, &idle_view, Some(&target), &pencil, &spin, false);
        assert!(!panel.primary.is_sensitive());
        assert_eq!(panel.primary.label().as_deref(), Some("All commits Pushed"));

        let mut signed_out = linked();
        signed_out.signed_in = false;
        let signed = github::repo_panel_view(&signed_out);
        paint_repo_panel(&panel, &signed, Some(&target), &pencil, &spin, false);
        assert!(panel.sign_in.is_visible());
        assert!(!panel.primary.is_visible());
        panel.sign_in.emit_clicked();

        let got = seen.borrow().clone();
        assert_eq!(
            got,
            vec![
                (
                    RepoPanelAction::Pull,
                    Some(RepoPanelTarget::Path(path.clone()))
                ),
                (RepoPanelAction::SignIn, Some(RepoPanelTarget::Path(path))),
            ]
        );
    }

    #[gtk::test]
    fn linked_push_enter_runs_the_suggested_primary() {
        let panel = build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let path = PathBuf::from("/projects/notes");
        let target = RepoPanelTarget::Path(path);
        let mut facts = linked();
        facts.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        facts.ahead = 2;
        let view = github::repo_panel_view(&facts);
        paint_repo_panel(&panel, &view, Some(&target), &pencil, &spin, false);
        assert!(panel.primary.has_css_class("suggested-action"));
        assert_eq!(enter_action(&panel), Some((RepoPanelAction::Push, target)));
    }

    #[gtk::test]
    fn unopened_local_enter_runs_open() {
        let panel = build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let path = PathBuf::from("/projects/notes");
        let target = RepoPanelTarget::Path(path);
        let mut facts = linked();
        facts.is_open = false;
        facts.linked = false;
        facts.offer = RepositoryRemoteOffer::CreateAndPush;
        facts.sync = None;
        let view = github::repo_panel_view(&facts);
        paint_repo_panel(&panel, &view, Some(&target), &pencil, &spin, false);
        assert!(panel.open.has_css_class("suggested-action"));
        assert!(!panel.primary.has_css_class("suggested-action"));
        assert_eq!(enter_action(&panel), Some((RepoPanelAction::Open, target)));
    }

    #[gtk::test]
    fn enter_falls_back_when_nothing_is_suggested() {
        let panel = build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let path = PathBuf::from("/projects/notes");
        let target = RepoPanelTarget::Path(path);
        let mut facts = linked();
        facts.is_open = false;
        facts.linked = false;
        facts.offer = RepositoryRemoteOffer::CreateAndPush;
        facts.sync = None;
        let view = github::repo_panel_view(&facts);
        paint_repo_panel(&panel, &view, Some(&target), &pencil, &spin, false);
        panel.open.remove_css_class("suggested-action");
        panel.primary.remove_css_class("suggested-action");
        assert!(panel.primary.is_visible() && panel.open.is_visible());
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::CreateAndPush, target))
        );
    }

    fn in_slot(widget: &gtk::Widget, slot: &gtk::Box) -> bool {
        widget
            .parent()
            .is_some_and(|parent| parent == *slot.upcast_ref::<gtk::Widget>())
    }

    fn visible_actions(panel: &RepoPanelChrome) -> Vec<gtk::Widget> {
        let mut actions = Vec::new();
        for widget in [
            panel.sign_in.upcast_ref::<gtk::Widget>(),
            panel.open.upcast_ref::<gtk::Widget>(),
            panel.clone_repo.upcast_ref::<gtk::Widget>(),
            panel.clone_archive.upcast_ref::<gtk::Widget>(),
            panel.row.upcast_ref::<gtk::Widget>(),
        ] {
            if widget.is_visible() {
                actions.push(widget.clone());
            }
        }
        actions
    }

    fn focus_labels(panel: &RepoPanelChrome) -> Vec<String> {
        let mut labels = Vec::new();
        for slot in [&panel.slot_a, &panel.slot_b] {
            let mut child = slot.first_child();
            while let Some(widget) = child {
                if widget.is_visible() {
                    collect_button_labels(&widget, &mut labels);
                }
                child = widget.next_sibling();
            }
        }
        labels
    }

    fn collect_button_labels(widget: &gtk::Widget, labels: &mut Vec<String>) {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            labels.push(button.label().unwrap_or_default().to_string());
            return;
        }
        let mut child = widget.first_child();
        while let Some(inner) = child {
            if inner.is_visible() {
                collect_button_labels(&inner, labels);
            }
            child = inner.next_sibling();
        }
    }

    fn paint_facts(panel: &RepoPanelChrome, facts: &crate::github::RepoPanelFacts) {
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let view = github::repo_panel_view(facts);
        let target = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));
        paint_repo_panel(panel, &view, Some(&target), &pencil, &spin, false);
    }

    /// A lone button lives in slot B, directly above the footer. A second
    /// button stays in slot A. Enter still follows visibility, not the slot.
    #[gtk::test]
    fn lone_visible_action_sits_in_slot_b() {
        let panel = build_repo_panel_chrome();
        assert_eq!(panel.progress.valign(), gtk::Align::Center);
        let css = include_str!("../../../data/theme-selector.css");
        let progress_css = css
            .find("progressbar.change-github-push-progress {")
            .expect("progress rule");
        let progress_block = &css[progress_css..progress_css + 80];
        assert!(!progress_block.contains("margin-top"));

        let mut signed_out = linked();
        signed_out.signed_in = false;
        paint_facts(&panel, &signed_out);
        assert_eq!(visible_actions(&panel).len(), 1);
        assert!(in_slot(panel.sign_in.upcast_ref(), &panel.slot_b));

        let mut pull = linked();
        paint_facts(&panel, &pull);
        assert_eq!(visible_actions(&panel).len(), 1);
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot_b));
        assert_eq!(
            enter_action(&panel),
            Some((
                RepoPanelAction::Pull,
                RepoPanelTarget::Path(PathBuf::from("/projects/notes"))
            ))
        );

        let mut create_closed = linked();
        create_closed.is_open = false;
        create_closed.linked = false;
        create_closed.offer = RepositoryRemoteOffer::CreateAndPush;
        create_closed.sync = None;
        paint_facts(&panel, &create_closed);
        assert!(in_slot(panel.open.upcast_ref(), &panel.slot_a));
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot_b));
        assert_eq!(
            focus_labels(&panel),
            vec![
                github::GITHUB_CATALOG_OPEN.to_string(),
                github::GITHUB_CATALOG_CREATE_PUSH.to_string(),
            ]
        );
        assert_eq!(
            enter_action(&panel),
            Some((
                RepoPanelAction::Open,
                RepoPanelTarget::Path(PathBuf::from("/projects/notes"))
            ))
        );

        let mut create_open = create_closed.clone();
        create_open.is_open = true;
        create_open.sync = Some(GithubSyncNeed::CreateAndPush);
        paint_facts(&panel, &create_open);
        assert!(!panel.open.is_visible());
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot_b));
        assert_eq!(
            focus_labels(&panel),
            vec![github::GITHUB_CATALOG_CREATE_PUSH.to_string()]
        );
        assert_eq!(
            enter_action(&panel),
            Some((
                RepoPanelAction::CreateAndPush,
                RepoPanelTarget::Path(PathBuf::from("/projects/notes"))
            ))
        );

        let mut cloud = linked();
        cloud.has_worktree = false;
        cloud.is_open = false;
        cloud.cloud_only = true;
        cloud.sync = None;
        paint_facts(&panel, &cloud);
        assert!(in_slot(panel.clone_repo.upcast_ref(), &panel.slot_a));
        assert!(in_slot(panel.clone_archive.upcast_ref(), &panel.slot_b));
        assert_eq!(
            focus_labels(&panel),
            vec![
                github::GITHUB_CATALOG_CLONE.to_string(),
                github::GITHUB_CATALOG_CLONE_ARCHIVE.to_string(),
            ]
        );
        assert_eq!(
            enter_action(&panel),
            Some((
                RepoPanelAction::Clone,
                RepoPanelTarget::Path(PathBuf::from("/projects/notes"))
            ))
        );

        paint_facts(&panel, &create_closed);
        assert_eq!(
            focus_labels(&panel),
            vec![
                github::GITHUB_CATALOG_OPEN.to_string(),
                github::GITHUB_CATALOG_CREATE_PUSH.to_string(),
            ]
        );
        assert!(in_slot(panel.open.upcast_ref(), &panel.slot_a));
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot_b));

        pull.inflight = RepoInflight::Pushing;
        pull.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        pull.ahead = 2;
        paint_facts(&panel, &pull);
        assert!(panel.progress.is_visible());
        assert!(in_slot(panel.progress.upcast_ref(), &panel.slot_a));
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot_b));
        let actions = visible_actions(&panel);
        assert_eq!(actions.len(), 1);
        assert!(in_slot(&actions[0], &panel.slot_b));
        assert_eq!(focus_labels(&panel).len(), 1);
    }

    fn shared_log() -> Rc<RefCell<Vec<String>>> {
        Rc::new(RefCell::new(Vec::new()))
    }

    #[gtk::test]
    fn open_then_continue_closes_opens_then_presents() {
        let root = tempfile::tempdir().expect("temp");
        let target = root.path().join("notes");
        std::fs::create_dir(&target).expect("dir");
        born_repo(&target);
        let log = shared_log();
        let close_log = Rc::clone(&log);
        let open_log = Rc::clone(&log);
        let name_log = Rc::clone(&log);
        let present_log = Rc::clone(&log);
        let toast_log = Rc::clone(&log);
        run_create_and_push(
            &target,
            false,
            None,
            &mut || close_log.borrow_mut().push("close".to_string()),
            &mut |path| {
                open_log
                    .borrow_mut()
                    .push(format!("open:{}", path.display()));
                Some(target.clone())
            },
            &mut |path| {
                name_log
                    .borrow_mut()
                    .push(format!("name:{}", path.display()));
                "notes".to_string()
            },
            &mut |path, name| {
                present_log
                    .borrow_mut()
                    .push(format!("present:{}:{name}", path.display()));
            },
            &mut |text| toast_log.borrow_mut().push(format!("toast:{text}")),
        );
        assert_eq!(
            log.borrow().clone(),
            vec![
                "close".to_string(),
                format!("open:{}", target.display()),
                format!("name:{}", target.display()),
                format!("present:{}:notes", target.display()),
            ]
        );
    }

    #[gtk::test]
    fn open_then_continue_stops_when_the_open_does_not_take() {
        let root = tempfile::tempdir().expect("temp");
        let target = root.path().join("notes");
        std::fs::create_dir(&target).expect("dir");
        born_repo(&target);
        let other = PathBuf::from("/projects/git-manager");
        for opened in [None, Some(other)] {
            let log = shared_log();
            let close_log = Rc::clone(&log);
            let open_log = Rc::clone(&log);
            let name_log = Rc::clone(&log);
            let present_log = Rc::clone(&log);
            let toast_log = Rc::clone(&log);
            run_create_and_push(
                &target,
                false,
                None,
                &mut || close_log.borrow_mut().push("close".to_string()),
                &mut |_| {
                    open_log.borrow_mut().push("open".to_string());
                    opened.clone()
                },
                &mut |_| {
                    name_log.borrow_mut().push("name".to_string());
                    String::new()
                },
                &mut |_, _| present_log.borrow_mut().push("present".to_string()),
                &mut |_| toast_log.borrow_mut().push("toast".to_string()),
            );
            assert_eq!(
                log.borrow().clone(),
                vec!["close".to_string(), "open".to_string()]
            );
        }
    }

    #[gtk::test]
    fn open_then_continue_refuses_while_busy() {
        let target = PathBuf::from("/projects/notes");
        for reason in [
            CREATE_BLOCK_PUSH,
            CREATE_BLOCK_CREATE,
            CREATE_BLOCK_ARCHIVE,
            CREATE_BLOCK_MERGE,
        ] {
            let log = shared_log();
            let close_log = Rc::clone(&log);
            let open_log = Rc::clone(&log);
            let name_log = Rc::clone(&log);
            let present_log = Rc::clone(&log);
            let toast_log = Rc::clone(&log);
            run_create_and_push(
                &target,
                false,
                Some(reason),
                &mut || close_log.borrow_mut().push("close".to_string()),
                &mut |_| {
                    open_log.borrow_mut().push("open".to_string());
                    Some(target.clone())
                },
                &mut |_| {
                    name_log.borrow_mut().push("name".to_string());
                    String::new()
                },
                &mut |_, _| present_log.borrow_mut().push("present".to_string()),
                &mut |text| toast_log.borrow_mut().push(format!("toast:{text}")),
            );
            assert_eq!(log.borrow().clone(), vec![format!("toast:{reason}")]);
        }
    }

    #[test]
    fn suggested_name_comes_from_the_target_path() {
        let root = tempfile::tempdir().expect("temp");
        let previous = root.path().join("git-manager");
        let target = root.path().join("notes");
        std::fs::create_dir(&previous).expect("previous");
        std::fs::create_dir(&target).expect("target");
        born_repo(&previous);
        born_repo(&target);
        let previous_name = publish_suggested_name_for(&previous, "octocat", &[]);
        let target_name = publish_suggested_name_for(&target, "octocat", &[]);
        assert_eq!(previous_name, "git-manager");
        assert_eq!(target_name, "notes");
        assert_ne!(target_name, previous_name);

        let mut presented = None;
        run_create_and_push(
            &target,
            false,
            None,
            &mut || {},
            &mut |_| Some(target.clone()),
            &mut |path| publish_suggested_name_for(path, "octocat", &[]),
            &mut |path, name| presented = Some((path.to_path_buf(), name.to_string())),
            &mut |_| panic!("toast"),
        );
        assert_eq!(presented, Some((target, "notes".to_string())));
    }

    #[test]
    fn create_and_push_refuses_a_captured_path_that_already_has_a_remote() {
        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        let bare = root.path().join("notes.git");
        std::fs::create_dir(&work).expect("work");
        born_repo(&work);
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        git2::Repository::init_opts(&bare, &opts).expect("bare");
        let abs = bare.canonicalize().unwrap_or(bare);
        let url = abs.to_string_lossy().replace('\\', "/");
        git2::Repository::open(&work)
            .expect("open")
            .remote("origin", &url)
            .expect("origin");
        let remotes = crate::git::list_remotes(&work).expect("remotes");
        let refusal = github::create_and_push_remote_refusal("notes", remotes.len());
        assert_eq!(
            refusal.as_deref(),
            Some("notes already has a remote. Create & Push is only for repositories without one.")
        );
        assert!(github::create_and_push_remote_refusal("notes", 0).is_none());

        let mut presented = false;
        let mut toasted = String::new();
        run_create_and_push(
            &work,
            true,
            None,
            &mut || {},
            &mut |_| Some(work.clone()),
            &mut |_| "notes".to_string(),
            &mut |_, _| presented = true,
            &mut |text| toasted = text.to_string(),
        );
        assert!(!presented);
        assert_eq!(toasted, refusal.expect("refusal"));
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
}
