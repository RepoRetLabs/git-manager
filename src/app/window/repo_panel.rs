//! Shared repository panel chrome. The view comes from [`crate::github::repo_panel_view`].

use std::cell::{Cell, RefCell};
use std::path::PathBuf;
use std::rc::Rc;

use gtk::gio;
use gtk::glib;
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
    /// Open Link: GitHub and Local Folder. Both stay in the footer slot.
    pub links: super::card_open_links::CardOpenLinks,
    pub clone_repo: gtk::Button,
    pub clone_archive: gtk::Button,
    pub clone_more: gtk::MenuButton,
    pub clone_split: gtk::Box,
    /// Opens this repository. Hidden when the row is a single full-width button.
    pub card_open: gtk::Button,
    /// View README and Archive & Close. Hidden with [`Self::card_open`].
    pub card_more: gtk::MenuButton,
    /// The one action place. It stays visible. One child shows at a time.
    pub slot: gtk::Box,
    /// Non-modal warning when a cloned repository's source cannot be reached.
    pub source_banner: adw::Banner,
    /// Long copy while a linked clone cannot push. Hidden otherwise.
    pub push_status: gtk::Label,
    pub footer_slot: gtk::Box,
    pub target: Rc<RefCell<Option<RepoPanelTarget>>>,
    /// Face to put back when the progress bar hides.
    slot_face: Rc<Cell<github::SlotFace>>,
    primary_action: Rc<Cell<RepoPanelAction>>,
    github_action: Rc<Cell<RepoPanelAction>>,
    folder_action: Rc<Cell<RepoPanelAction>>,
    clone_action: Rc<Cell<RepoPanelAction>>,
    clone_archive_action: Rc<Cell<RepoPanelAction>>,
    sign_in_action: Rc<Cell<RepoPanelAction>>,
    menu_facts: Rc<RefCell<Option<crate::github::RepoPanelFacts>>>,
    menu_tips: Rc<RefCell<(String, String)>>,
    view_readme: gio::SimpleAction,
    archive_close: gio::SimpleAction,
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
    // Plain Enter identifies this button by class, including when focus is a child.
    primary.add_css_class("card-primary");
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
    let card_open = gtk::Button::builder()
        .label("Open")
        .name("card_open")
        .width_request(super::repo_card::REPO_CARD_OPEN_PX)
        .hexpand(false)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .receives_default(false)
        .focusable(true)
        .css_classes(["card-open"])
        .visible(false)
        .build();
    card_open.update_property(&[gtk::accessible::Property::Label("Open")]);
    let menu = gio::Menu::new();
    menu.append(Some("View README"), Some("card.view-readme"));
    menu.append(Some("Archive & Close"), Some("card.archive-close"));
    let card_more = gtk::MenuButton::builder()
        .icon_name("pan-down-symbolic")
        .name("card_more")
        .width_request(super::repo_card::REPO_CARD_MORE_PX)
        .hexpand(false)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .receives_default(false)
        .focusable(true)
        .menu_model(&menu)
        .css_classes(["card-more"])
        .visible(false)
        .build();
    card_more.update_property(&[gtk::accessible::Property::Label("More actions")]);
    let group = gio::SimpleActionGroup::new();
    let view_readme = gio::SimpleAction::new("view-readme", None);
    let archive_close = gio::SimpleAction::new("archive-close", None);
    view_readme.set_enabled(false);
    archive_close.set_enabled(false);
    group.add_action(&view_readme);
    group.add_action(&archive_close);
    card_more.insert_action_group("card", Some(&group));
    let menu_tips = Rc::new(RefCell::new((
        "No README.md in this repository".to_string(),
        "This repository's status is not known yet.".to_string(),
    )));
    bind_menu_tooltips(&card_more, &menu_tips);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_halign(gtk::Align::Fill);
    row.set_hexpand(true);
    row.append(&face);
    row.append(&card_open);
    row.append(&card_more);
    let progress = gtk::ProgressBar::builder()
        .show_text(true)
        .hexpand(true)
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes(["change-github-push-progress"])
        .build();
    let sign_in = action_button(github::AccountChrome::SIGN_IN_LABEL);
    let links = super::card_open_links::build();
    let clone_repo = action_button(github::GITHUB_CATALOG_CLONE_OPEN);
    let clone_archive = gtk::Button::builder()
        .label(github::GITHUB_CATALOG_CLONE_ARCHIVE)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .css_classes(["flat"])
        .visible(false)
        .build();
    clone_archive.update_property(&[gtk::accessible::Property::Label(
        github::GITHUB_CATALOG_CLONE_ARCHIVE,
    )]);
    let clone_more = gtk::MenuButton::builder()
        .icon_name("pan-down-symbolic")
        .tooltip_text("More clone options")
        .valign(gtk::Align::Center)
        .build();
    clone_more.update_property(&[gtk::accessible::Property::Label("More clone options")]);
    let popover = gtk::Popover::new();
    popover.set_child(Some(&clone_archive));
    clone_more.set_popover(Some(&popover));
    let popdown = popover.clone();
    clone_archive.connect_clicked(move |_| {
        popdown.popdown();
    });
    let clone_split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    clone_split.add_css_class("linked");
    clone_split.set_hexpand(true);
    clone_split.append(&clone_repo);
    clone_split.append(&clone_more);
    let slot = action_slot(super::repo_card::REPO_CARD_ACTION_PX);
    let source_banner = adw::Banner::builder()
        .title("The source repository can't be reached.")
        .revealed(false)
        .visible(false)
        .build();
    source_banner.set_widget_name("clone-source-unreachable-banner");
    let push_status = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .visible(false)
        .css_classes(["dim-label", "caption"])
        .build();
    push_status.set_widget_name("linked-push-status");
    let footer_slot = action_slot(super::repo_card::REPO_CARD_FOOTER_PX);
    slot.append(&sign_in);
    slot.append(&clone_split);
    slot.append(&row);
    slot.append(&progress);
    footer_slot.append(&links.root);
    row.set_visible(false);
    clone_split.set_visible(false);
    let slot_face = Rc::new(Cell::new(github::SlotFace::Empty));
    let face_sign_in = sign_in.clone();
    let face_split = clone_split.clone();
    let face_row = row.clone();
    let face_cell = Rc::clone(&slot_face);
    progress.connect_visible_notify(move |bar| {
        if bar.is_visible() {
            face_sign_in.set_visible(false);
            face_split.set_visible(false);
            face_row.set_visible(false);
            return;
        }
        let stored = face_cell.get();
        face_sign_in.set_visible(stored == github::SlotFace::SignIn);
        face_split.set_visible(stored == github::SlotFace::Clone);
        face_row.set_visible(stored == github::SlotFace::Primary);
    });
    RepoPanelChrome {
        primary,
        check_spin,
        row,
        progress,
        sign_in,
        links,
        clone_repo,
        clone_archive,
        clone_more,
        clone_split,
        card_open,
        card_more,
        slot,
        source_banner,
        push_status,
        footer_slot,
        target: Rc::new(RefCell::new(None)),
        slot_face,
        primary_action: Rc::new(Cell::new(RepoPanelAction::None)),
        github_action: Rc::new(Cell::new(RepoPanelAction::None)),
        folder_action: Rc::new(Cell::new(RepoPanelAction::None)),
        clone_action: Rc::new(Cell::new(RepoPanelAction::Clone)),
        clone_archive_action: Rc::new(Cell::new(RepoPanelAction::CloneAndArchive)),
        sign_in_action: Rc::new(Cell::new(RepoPanelAction::SignIn)),
        menu_facts: Rc::new(RefCell::new(None)),
        menu_tips,
        view_readme,
        archive_close,
    }
}

fn bind_menu_tooltips(menu: &gtk::MenuButton, tips: &Rc<RefCell<(String, String)>>) {
    let Some(popover) = menu.popover() else {
        return;
    };
    let tips = Rc::clone(tips);
    popover.connect_show(move |popover| {
        let (readme, archive) = tips.borrow().clone();
        let popover = popover.clone();
        glib::idle_add_local_once(move || {
            apply_model_tooltips(popover.upcast_ref(), &readme, &archive);
        });
    });
}

fn apply_model_tooltips(widget: &gtk::Widget, readme: &str, archive: &str) {
    if widget.type_().name() == "GtkModelButton" {
        let text = widget.property::<String>("text");
        let tip = if text == "View README" {
            Some(readme)
        } else if text == "Archive & Close" {
            Some(archive)
        } else {
            None
        };
        if let Some(tip) = tip {
            widget.set_tooltip_text(Some(tip));
            widget.set_has_tooltip(true);
        }
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        apply_model_tooltips(&next, readme, archive);
        child = next.next_sibling();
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

/// Pack the one action slot and the footer slot. Buttons already sit in the slot.
pub(crate) fn mount_repo_panel(actions: &gtk::Box, panel: &RepoPanelChrome) {
    actions.append(&panel.source_banner);
    actions.append(&panel.slot);
    actions.append(&panel.footer_slot);
}

/// When a linked clone's source cannot be reached, show the non-modal banner
/// ("The source repository can't be reached.") and change the dynamic button
/// to Detach in normal style (not blue, not red), which opens the Detach confirm.
pub(crate) fn apply_unreachable_clone_source(
    panel: &RepoPanelChrome,
    path: &std::path::Path,
    unreachable: bool,
) {
    let linked = unreachable
        && crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked);
    panel.source_banner.set_visible(linked);
    panel.source_banner.set_revealed(linked);
    if !linked {
        return;
    }
    panel.primary.set_label("Detach");
    panel
        .primary
        .update_property(&[gtk::accessible::Property::Label("Detach")]);
    panel.primary.set_visible(true);
    panel.primary.set_sensitive(true);
    panel.primary.remove_css_class("suggested-action");
    panel.primary.remove_css_class("destructive-action");
    panel
        .primary
        .set_tooltip_text(Some("Detach from GitHub source"));
    *panel.target.borrow_mut() = Some(RepoPanelTarget::Path(path.to_path_buf()));
    panel.primary_action.set(RepoPanelAction::DetachSource);
    panel.slot_face.set(github::SlotFace::Primary);
    show_slot_face(panel, github::SlotFace::Primary);
}

/// Linked clones compare with their source instead of publishing local commits.
pub(crate) fn apply_linked_clone_push(panel: &RepoPanelChrome, path: &std::path::Path) {
    let source = match crate::git::classify_push_readiness(path) {
        Ok(crate::git::PushReadiness::Refused(crate::git::PushRefusal::LinkedClone { source })) => {
            source
        }
        _ => {
            panel.push_status.set_text("");
            panel.push_status.set_visible(false);
            return;
        }
    };
    let status = crate::worktree::push_guard::linked_push_status(&source);
    panel.push_status.set_text(&status);
    panel.push_status.set_visible(true);
    match panel.primary_action.get() {
        RepoPanelAction::Push
        | RepoPanelAction::CreateAndPush
        | RepoPanelAction::Pull
        | RepoPanelAction::PullPush
        | RepoPanelAction::StageDirty
        | RepoPanelAction::OpenToCommit
        | RepoPanelAction::Archive
        | RepoPanelAction::UpdateArchive
        | RepoPanelAction::None
            if panel.row.is_visible() && !panel.check_spin.is_visible() =>
        {
            let pinned = crate::worktree::clone_record::read_clone_state(path)
                .is_some_and(|state| state.linked && state.pinned);
            let current = !pinned
                && panel.menu_facts.borrow().as_ref().is_some_and(|facts| {
                    facts.sync == Some(github::GithubSyncNeed::Idle)
                        && facts.ahead == 0
                        && facts.behind == 0
                });
            let label = if current {
                "Up to date"
            } else {
                "Update from source"
            };
            panel.primary.set_label(label);
            panel
                .primary
                .update_property(&[gtk::accessible::Property::Label(label)]);
            super::library_picker::preview_button_may_ellipsize(&panel.primary);
            panel.primary.set_tooltip_text(Some(if current {
                "No incoming commits in the last successful source check. Use Refresh to check again."
            } else if pinned {
                "Asks before replacing this snapshot with the latest tip. Cancel leaves the snapshot in place."
            } else {
                "Update source-owned files from GitHub; keeps recovery copies and local-only files. Close other editors first."
            }));
            panel.primary.set_visible(true);
            panel.primary.set_sensitive(!current);
            panel.primary.remove_css_class("destructive-action");
            if current {
                panel.primary.remove_css_class("suggested-action");
                panel.primary_action.set(RepoPanelAction::None);
            } else {
                panel.primary.add_css_class("suggested-action");
                panel.primary_action.set(RepoPanelAction::Pull);
            }
        }
        _ => {}
    }
}

fn show_slot_face(panel: &RepoPanelChrome, face: github::SlotFace) {
    panel.sign_in.set_visible(face == github::SlotFace::SignIn);
    panel
        .clone_split
        .set_visible(face == github::SlotFace::Clone);
    panel.row.set_visible(face == github::SlotFace::Primary);
    let show_bar = face == github::SlotFace::Progress;
    if panel.progress.is_visible() != show_bar {
        panel.progress.set_visible(show_bar);
    }
}

fn paint_button(button: &gtk::Button, face: &crate::github::RepoPanelButton, hold_label: bool) {
    button.set_visible(face.visible);
    button.set_sensitive(face.sensitive);
    button.set_tooltip_text(Some(face.tooltip.as_str()));
    if face.visible && !hold_label {
        button.set_label(&face.label);
        button.update_property(&[gtk::accessible::Property::Label(face.label.as_str())]);
    }
    // set_label can replace the child, which drops the end ellipsize.
    super::library_picker::preview_button_may_ellipsize(button);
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
    panel.github_action.set(view.links.github.action);
    panel.folder_action.set(view.links.folder.action);
    panel.clone_action.set(view.clone_repo.action);
    panel.clone_archive_action.set(view.clone_archive.action);
    panel.sign_in_action.set(view.sign_in.action);
    paint_button(&panel.primary, &view.primary, hold_primary_label);
    paint_card_split(panel, view, target);
    paint_button(&panel.sign_in, &view.sign_in, false);
    super::card_open_links::paint(&panel.links, &view.links);
    paint_button(&panel.clone_repo, &view.clone_repo, false);
    paint_button(&panel.clone_archive, &view.clone_archive, false);
    // The menu sits beside the clone button. It follows that button's sensitivity.
    panel
        .clone_more
        .set_sensitive(view.clone_repo.sensitive && view.clone_repo.visible);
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
            panel
                .progress
                .update_property(&[gtk::accessible::Property::Label(text)]);
        }
    }
    // `slot_face(..., true)` is the button under the bar. Showing progress
    // does not overwrite it, so hiding the bar puts that button back.
    let restore = github::slot_face(view, true);
    panel.slot_face.set(restore);
    let shown = github::slot_face(view, hold_primary_label);
    show_slot_face(panel, shown);
    pencil.set_visible(view.pencil_visible);
    about_spin.set_visible(view.about_fetching);
    about_spin.set_opacity(if view.about_fetching { 1.0 } else { 0.0 });
    if view.about_fetching {
        about_spin.start();
    } else {
        about_spin.stop();
    }
}

fn card_display_name(target: Option<&RepoPanelTarget>) -> String {
    match target {
        Some(RepoPanelTarget::Path(path)) => crate::recents::basename_label(path),
        Some(RepoPanelTarget::Slug(slug)) => slug
            .rsplit(['/', '\\'])
            .next()
            .filter(|part| !part.is_empty())
            .unwrap_or(slug)
            .to_string(),
        None => "repository".to_string(),
    }
}

/// Show Open and ▾, or one full-width button. Width stays when they turn off.
fn paint_card_split(
    panel: &RepoPanelChrome,
    view: &RepoPanelView,
    target: Option<&RepoPanelTarget>,
) {
    let split = super::card_menu_gate::show_open(view.gate.has_worktree, view.gate.is_open);
    panel.card_open.set_visible(split);
    panel.card_more.set_visible(split);
    if split {
        panel.row.add_css_class("linked");
        panel.primary.add_css_class("card-primary-split");
    } else {
        panel.row.remove_css_class("linked");
        panel.primary.remove_css_class("card-primary-split");
    }
    let name = card_display_name(target);
    let open_tip = format!("Open {name}");
    panel.card_open.set_tooltip_text(Some(&open_tip));
    panel
        .card_open
        .update_property(&[gtk::accessible::Property::Label(&open_tip)]);
    let more_tip = format!("More actions for {name}");
    panel.card_more.set_tooltip_text(Some(&more_tip));
    panel
        .card_more
        .update_property(&[gtk::accessible::Property::Label(&more_tip)]);
    let live =
        super::card_menu_gate::split_actions_sensitive(view.gate.inflight, &view.primary.label);
    panel.card_open.set_sensitive(live);
    panel.card_more.set_sensitive(live);
    *panel.menu_facts.borrow_mut() = Some(view.gate.clone());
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
        &panel.links.github,
        &panel.github_action,
        &panel.target,
        &on_click,
    );
    wire(
        &panel.links.folder,
        &panel.folder_action,
        &panel.target,
        &on_click,
    );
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

fn copied_path(target: &Rc<RefCell<Option<RepoPanelTarget>>>) -> Option<PathBuf> {
    let stored = target.borrow().clone();
    match stored {
        Some(RepoPanelTarget::Path(path)) => Some(path),
        Some(RepoPanelTarget::Slug(_)) | None => None,
    }
}

/// Open, View README, and Archive & Close. Call once. Values are copied out before any open or archive call.
pub(crate) fn connect_card_menu(panel: &RepoPanelChrome, reload: &HistoryReload) {
    let target = Rc::clone(&panel.target);
    let facts = Rc::clone(&panel.menu_facts);
    let tips = Rc::clone(&panel.menu_tips);
    let view_readme = panel.view_readme.clone();
    let archive_close = panel.archive_close.clone();
    let reload_menu = reload.clone();
    panel.card_more.connect_active_notify(move |button| {
        if !button.is_active() {
            return;
        }
        let stored = facts.borrow().clone();
        let path = copied_path(&target);
        let projects_ready =
            crate::settings::load_projects_folder(reload_menu.settings.as_ref()).is_some();
        let name = path
            .as_deref()
            .map(crate::recents::basename_label)
            .unwrap_or_else(|| "repository".to_string());
        let readme = path
            .as_deref()
            .and_then(super::card_menu_gate::root_readme_name);
        view_readme.set_enabled(readme.is_some());
        archive_close.set_enabled(super::card_menu_gate::archive_close_enabled(
            stored.as_ref(),
            projects_ready,
        ));
        *tips.borrow_mut() = (
            super::card_menu_gate::view_readme_tooltip(&name, readme.is_some()),
            super::card_menu_gate::archive_close_tooltip(stored.as_ref(), projects_ready),
        );
    });
    let target = Rc::clone(&panel.target);
    let reload_open = reload.clone();
    panel.card_open.connect_clicked(move |_| {
        let Some(path) = copied_path(&target) else {
            return;
        };
        super::center_open::open_row_path(&reload_open, &path);
    });
    let target = Rc::clone(&panel.target);
    let reload_readme = reload.clone();
    panel.view_readme.connect_activate(move |_, _| {
        let Some(path) = copied_path(&target) else {
            return;
        };
        super::center_open::open_row_path_then(
            &reload_readme,
            &path,
            Some(super::open_followup::OpenFollowup::ShowReadme),
        );
    });
    let target = Rc::clone(&panel.target);
    let reload_archive = reload.clone();
    panel.archive_close.connect_activate(move |_, _| {
        let Some(path) = copied_path(&target) else {
            return;
        };
        super::library_picker::present_archive_for_path(&reload_archive, path, true);
    });
}

/// Ctrl+Enter in Repository Center, and Enter in Repository Management, run the one visible face. Progress and an empty slot do nothing.
#[must_use]
pub(crate) fn enter_action(panel: &RepoPanelChrome) -> Option<(RepoPanelAction, RepoPanelTarget)> {
    let target = panel.target.borrow().clone()?;
    if panel.progress.is_visible() {
        return None;
    }
    let face = panel.slot_face.get();
    let choice = match face {
        github::SlotFace::SignIn => Some((&panel.sign_in, panel.sign_in_action.get())),
        github::SlotFace::Clone => Some((&panel.clone_repo, panel.clone_action.get())),
        github::SlotFace::Primary => Some((&panel.primary, panel.primary_action.get())),
        github::SlotFace::Progress | github::SlotFace::Empty => None,
    };
    let (button, action) = choice?;
    if button.is_visible() && button.is_sensitive() && action != RepoPanelAction::None {
        Some((action, target))
    } else {
        None
    }
}

/// Why Create & Push must not open another repository while a merge is open.
pub(crate) const CREATE_BLOCK_MERGE: &str = "Finish the merge before opening another repository.";

/// Why Create & Push must wait. `busy` is only the target repository.
///
/// Another repository's pull, push, create, or pack does not appear here.
#[must_use]
pub(crate) fn create_block_reason(
    name: &str,
    busy: Option<super::repo_busy::BusyKind>,
    open_merge: bool,
) -> Option<String> {
    if let Some(kind) = busy {
        return Some(super::repo_busy::busy_refusal(name, kind));
    }
    if open_merge {
        return Some(CREATE_BLOCK_MERGE.to_string());
    }
    None
}

fn create_continue_block(reload: &HistoryReload, path: &std::path::Path) -> Option<String> {
    let name = crate::recents::basename_label(path);
    let busy = reload.repo_busy.kind(path);
    let opened = reload.opened_repo.borrow().clone();
    let open_merge = opened
        .as_deref()
        .is_some_and(|open| crate::git::merge_in_progress(open).unwrap_or(false));
    create_block_reason(&name, busy, open_merge)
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
    super::repo_facts::classify_repo_sync(path, head, login, cache, None, None)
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
                super::github_home::confirm_github_clone(
                    reload,
                    slug,
                    super::clone_open::CloneThen::Open,
                );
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
            super::card_open_links::open_folder(reload, &path);
        }
        RepoPanelAction::OpenOnGitHub => {
            super::library_picker::open_panel_on_github(reload, &target);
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
                        reload.post_toast(adw::Toast::new(text));
                    },
                );
                return;
            }
            if let Some(reason) = create_continue_block(reload, &path) {
                reload.post_toast(adw::Toast::new(&reason));
                return;
            }
            if let Some(text) = create_and_push_stop(&path) {
                reload.post_toast(adw::Toast::new(&text));
                return;
            }
            let name = publish_suggested_name(reload, &path);
            super::publish_dialog::present_publish_dialog(reload, &path, &name, false);
        }
        RepoPanelAction::RefuseUnborn => {
            reload.post_toast(adw::Toast::new(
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
        RepoPanelAction::PullPush => {
            let Some(path) = path else {
                return;
            };
            super::sync_chain::start_pull_push(reload, &path, true);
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
        RepoPanelAction::OpenToCommit => {
            let Some(path) = path else {
                return;
            };
            super::open_followup::open_then(
                reload,
                &path,
                super::open_followup::OpenFollowup::ShowCommit,
            );
        }
        RepoPanelAction::DetachSource => {
            let Some(path) = path else {
                return;
            };
            super::library_picker::present_detach_source_dialog(reload, &path);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    use gtk::prelude::{ButtonExt, ObjectExt, PopoverExt, WidgetExt};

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
            about_fetching: false,
            work: None,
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

    fn in_slot(widget: &gtk::Widget, slot: &gtk::Box) -> bool {
        widget
            .parent()
            .is_some_and(|parent| parent == *slot.upcast_ref::<gtk::Widget>())
    }

    fn visible_slot_children(slot: &gtk::Box) -> Vec<gtk::Widget> {
        let mut visible = Vec::new();
        let mut child = slot.first_child();
        while let Some(widget) = child {
            if widget.is_visible() {
                visible.push(widget.clone());
            }
            child = widget.next_sibling();
        }
        visible
    }

    fn focus_labels(panel: &RepoPanelChrome) -> Vec<String> {
        let mut labels = Vec::new();
        let mut child = panel.slot.first_child();
        while let Some(widget) = child {
            if widget.is_visible() {
                collect_button_labels(&widget, &mut labels);
            }
            child = widget.next_sibling();
        }
        labels
    }

    fn collect_button_labels(widget: &gtk::Widget, labels: &mut Vec<String>) {
        // The clone menu is a separate popover, not a second slot face.
        if widget.downcast_ref::<gtk::MenuButton>().is_some() {
            return;
        }
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            let label = button.label().unwrap_or_default().to_string();
            if !label.is_empty() {
                labels.push(label);
            }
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

    fn assert_one_slot_child(panel: &RepoPanelChrome) {
        let visible = visible_slot_children(&panel.slot);
        assert_eq!(visible.len(), 1, "the slot shows one child");
        assert!(
            in_slot(&visible[0], &panel.slot),
            "the visible child is parented by the slot"
        );
    }

    /// Every state uses the one slot. Progress replaces that face in place.
    #[gtk::test]
    fn every_state_uses_the_one_slot() {
        let panel = build_repo_panel_chrome();
        assert_eq!(panel.progress.valign(), gtk::Align::Center);
        let css = include_str!("../../../data/theme-selector.css");
        let progress_css = css
            .find("progressbar.change-github-push-progress {")
            .expect("progress rule");
        let progress_block = &css[progress_css..progress_css + 80];
        assert!(!progress_block.contains("margin-top"));
        let here = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));

        let mut signed_out = linked();
        signed_out.signed_in = false;
        paint_facts(&panel, &signed_out);
        assert_one_slot_child(&panel);
        assert!(panel.sign_in.is_visible());
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::SignIn, here.clone()))
        );

        let mut pull = linked();
        paint_facts(&panel, &pull);
        assert_one_slot_child(&panel);
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot));
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::Pull, here.clone()))
        );

        let mut create_closed = linked();
        create_closed.is_open = false;
        create_closed.linked = false;
        create_closed.offer = RepositoryRemoteOffer::CreateAndPush;
        create_closed.sync = None;
        paint_facts(&panel, &create_closed);
        assert_one_slot_child(&panel);
        assert!(panel.primary.has_css_class("suggested-action"));
        assert_eq!(
            focus_labels(&panel),
            vec![
                github::GITHUB_CATALOG_CREATE_PUSH.to_string(),
                "Open".to_string()
            ]
        );
        assert!(panel.card_open.is_visible());
        assert!(panel.card_more.is_visible());
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::CreateAndPush, here.clone()))
        );

        let mut create_open = create_closed.clone();
        create_open.is_open = true;
        create_open.sync = Some(GithubSyncNeed::CreateAndPush);
        paint_facts(&panel, &create_open);
        assert_one_slot_child(&panel);
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot));
        assert_eq!(
            focus_labels(&panel),
            vec![github::GITHUB_CATALOG_CREATE_PUSH.to_string()]
        );
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::CreateAndPush, here.clone()))
        );

        let mut cloud = linked();
        cloud.has_worktree = false;
        cloud.is_open = false;
        cloud.cloud_only = true;
        cloud.sync = None;
        paint_facts(&panel, &cloud);
        assert_one_slot_child(&panel);
        assert!(in_slot(panel.clone_split.upcast_ref(), &panel.slot));
        assert_eq!(
            focus_labels(&panel),
            vec![github::GITHUB_CATALOG_CLONE_OPEN.to_string()]
        );
        let popover = panel.clone_more.popover().expect("clone menu");
        let menu_child = popover.child().expect("clone menu child");
        assert_eq!(
            menu_child,
            panel.clone_archive.clone().upcast::<gtk::Widget>()
        );
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::Clone, here.clone()))
        );

        let mut push = linked();
        push.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        push.ahead = 2;
        paint_facts(&panel, &push);
        assert_one_slot_child(&panel);
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::Push, here.clone()))
        );

        pull.inflight = RepoInflight::Pulling;
        paint_facts(&panel, &pull);
        assert!(panel.progress.is_visible());
        assert!(!panel.row.is_visible());
        assert_one_slot_child(&panel);
        assert!(in_slot(panel.progress.upcast_ref(), &panel.slot));
        assert_eq!(enter_action(&panel), None);
        panel.progress.set_visible(false);
        assert!(!panel.progress.is_visible());
        assert!(panel.row.is_visible());
        assert_one_slot_child(&panel);
        assert!(in_slot(panel.row.upcast_ref(), &panel.slot));

        let mut closed_pull = linked();
        closed_pull.is_open = false;
        paint_facts(&panel, &closed_pull);
        assert_one_slot_child(&panel);
        assert_eq!(
            enter_action(&panel),
            Some((RepoPanelAction::Pull, here.clone()))
        );

        let mut closed_idle = linked();
        closed_idle.is_open = false;
        closed_idle.sync = Some(GithubSyncNeed::Idle);
        paint_facts(&panel, &closed_idle);
        assert_one_slot_child(&panel);
        assert!(panel.row.is_visible());
        assert_eq!(visible_slot_children(&panel.slot).len(), 1);
        assert_eq!(enter_action(&panel), None);

        let mut closed_signed_out = linked();
        closed_signed_out.is_open = false;
        closed_signed_out.signed_in = false;
        paint_facts(&panel, &closed_signed_out);
        assert_one_slot_child(&panel);
        assert!(panel.sign_in.is_visible());
        assert_eq!(enter_action(&panel), Some((RepoPanelAction::SignIn, here)));
    }

    #[gtk::test]
    fn progress_names_each_step() {
        let panel = build_repo_panel_chrome();
        let pencil = gtk::Button::new();
        let spin = gtk::Spinner::new();
        let target = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));

        let mut pulling = linked();
        pulling.inflight = RepoInflight::Pulling;
        pulling.sync = Some(GithubSyncNeed::Pull);
        pulling.behind = 2;
        assert!(!super::super::repo_busy::holds_button_label(Some(
            super::super::repo_busy::BusyKind::Pulling
        )));
        let view = github::repo_panel_view(&pulling);
        paint_repo_panel(
            &panel,
            &view,
            Some(&target),
            &pencil,
            &spin,
            super::super::repo_busy::holds_button_label(Some(
                super::super::repo_busy::BusyKind::Pulling,
            )),
        );
        assert!(panel.progress.is_visible());
        assert_eq!(panel.progress.text().as_deref(), Some("Pulling…"));
        assert!(!panel.row.is_visible());
        assert_one_slot_child(&panel);

        let mut pushing = linked();
        pushing.inflight = RepoInflight::Pushing;
        pushing.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        pushing.ahead = 2;
        panel.primary.set_label("Pushing 1 / 10");
        assert!(super::super::repo_busy::holds_button_label(Some(
            super::super::repo_busy::BusyKind::Pushing
        )));
        let view = github::repo_panel_view(&pushing);
        paint_repo_panel(
            &panel,
            &view,
            Some(&target),
            &pencil,
            &spin,
            super::super::repo_busy::holds_button_label(Some(
                super::super::repo_busy::BusyKind::Pushing,
            )),
        );
        assert!(panel.row.is_visible());
        assert!(!panel.progress.is_visible());
        assert_eq!(panel.primary.label().as_deref(), Some("Pushing 1 / 10"));
        assert_one_slot_child(&panel);

        assert_eq!(
            crate::git::push_progress_button_copy(crate::git::PushProgress {
                current: 1,
                total: 10
            }),
            "Pushing 1 / 10"
        );
        assert_eq!(
            crate::git::push_progress_button_copy(crate::git::PushProgress {
                current: 0,
                total: 0
            }),
            "Pushing…"
        );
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

    #[test]
    fn create_block_is_per_target() {
        use super::super::repo_busy::BusyKind;
        assert_eq!(create_block_reason("B", None, false), None);
        assert_eq!(
            create_block_reason("A", Some(BusyKind::Pushing), false).as_deref(),
            Some("A is already pushing.")
        );
        assert_eq!(
            create_block_reason("B", Some(BusyKind::Creating), false).as_deref(),
            Some("B is still being created on GitHub.")
        );
        let archiving_a = create_block_reason("A", Some(BusyKind::Archiving), false)
            .expect("the target that is archiving waits");
        assert!(archiving_a.contains('A'));
        assert_eq!(
            create_block_reason("B", None, false),
            None,
            "archiving A does not block B"
        );
        assert_eq!(
            create_block_reason("notes", None, true).as_deref(),
            Some(CREATE_BLOCK_MERGE)
        );
    }

    #[gtk::test]
    fn open_then_continue_refuses_while_busy() {
        use super::super::repo_busy::BusyKind;
        let target = PathBuf::from("/projects/notes");
        let reasons = [
            create_block_reason("notes", Some(BusyKind::Pushing), false).expect("push"),
            create_block_reason("notes", Some(BusyKind::Creating), false).expect("create"),
            create_block_reason("notes", None, true).expect("merge"),
        ];
        assert_eq!(reasons[0], "notes is already pushing.");
        assert_eq!(reasons[1], "notes is still being created on GitHub.");
        assert_eq!(reasons[2], CREATE_BLOCK_MERGE);
        for reason in reasons {
            let log = shared_log();
            let close_log = Rc::clone(&log);
            let open_log = Rc::clone(&log);
            let name_log = Rc::clone(&log);
            let present_log = Rc::clone(&log);
            let toast_log = Rc::clone(&log);
            run_create_and_push(
                &target,
                false,
                Some(reason.as_str()),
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

    fn source_has_ident(src: &str, name: &str) -> bool {
        src.match_indices(name).any(|(at, _)| {
            let bytes = src.as_bytes();
            let before_ok = at == 0 || {
                let byte = bytes[at - 1];
                !byte.is_ascii_alphanumeric() && byte != b'_'
            };
            let end = at + name.len();
            let after_ok = end >= bytes.len() || {
                let byte = bytes[end];
                !byte.is_ascii_alphanumeric() && byte != b'_'
            };
            before_ok && after_ok
        })
    }

    fn dispatch_arm<'a>(body: &'a str, label: &str) -> &'a str {
        let start = body
            .find(label)
            .unwrap_or_else(|| panic!("missing {label}"));
        let rest = &body[start + label.len()..];
        let next = rest
            .find("\n        RepoPanelAction::")
            .unwrap_or(rest.len());
        &rest[..next]
    }

    #[test]
    fn closed_actions_open_only_when_needed() {
        let src = include_str!("repo_panel.rs");
        let start = src
            .find("pub(crate) fn dispatch_repo_panel")
            .expect("dispatch");
        let end = src[start..]
            .find("\n#[cfg(test)]")
            .expect("tests follow dispatch");
        let body = &src[start..start + end];
        for label in [
            "RepoPanelAction::Pull =>",
            "RepoPanelAction::Push =>",
            "RepoPanelAction::Archive | RepoPanelAction::UpdateArchive =>",
        ] {
            let arm = dispatch_arm(body, label);
            assert!(!arm.contains("open_then"), "{label}");
            assert!(!arm.contains("load_history"), "{label}");
            assert!(!arm.contains("open_catalog_worktree"), "{label}");
        }
        let create = dispatch_arm(body, "RepoPanelAction::CreateAndPush =>");
        let block = create
            .find("create_continue_block(reload, &path)")
            .expect("per-target block");
        let closed = &create[block..];
        let stop = closed
            .find("create_and_push_stop(&path)")
            .expect("remote guard");
        let present = closed
            .find("present_publish_dialog")
            .expect("publish dialog");
        assert!(stop < present);
        assert!(
            !closed.contains("open_then") && !closed.contains("close_github_catalog"),
            "{closed}"
        );

        let commit = dispatch_arm(body, "RepoPanelAction::OpenToCommit =>");
        assert!(commit.contains("open_then"), "{commit}");
        assert!(commit.contains("OpenFollowup::ShowCommit"), "{commit}");
        assert!(!commit.contains("load_history"), "{commit}");
        assert!(!commit.contains("stage_all_unstaged"), "{commit}");

        fn tree_has(dir: &std::path::Path, name: &str) -> bool {
            for entry in std::fs::read_dir(dir).expect("src") {
                let entry = entry.expect("entry");
                let path = entry.path();
                if path.is_dir() {
                    if path.ends_with("src/build/vendor") {
                        continue;
                    }
                    if tree_has(&path, name) {
                        return true;
                    }
                } else if path.extension().is_some_and(|ext| ext == "rs") {
                    let text = std::fs::read_to_string(&path).expect("read");
                    if source_has_ident(&text, name) {
                        return true;
                    }
                }
            }
            false
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let open_action = format!("RepoPanelAction::{}", "Open");
        let open_face = format!("SlotFace::{}", "Open");
        assert!(!tree_has(&root, &open_action));
        assert!(!tree_has(&root, &open_face));
    }

    #[test]
    fn create_and_push_keeps_center_open() {
        let src = include_str!("repo_panel.rs");
        let start = src
            .find("pub(crate) fn dispatch_repo_panel")
            .expect("dispatch");
        let end = src[start..]
            .find("\n#[cfg(test)]")
            .expect("tests follow dispatch");
        let create = dispatch_arm(
            &src[start..start + end],
            "RepoPanelAction::CreateAndPush =>",
        );
        assert!(create.contains("create_continue_block(reload, &path)"));
        assert!(create.contains("create_and_push_stop(&path)"));
        assert!(create.contains("present_publish_dialog"));
        assert!(!create.contains("open_then"), "{create}");
        assert!(!create.contains("close_github_catalog"), "{create}");
    }

    fn model_button_tips(menu: &gtk::MenuButton) -> Vec<Option<String>> {
        let Some(popover) = menu.popover() else {
            return Vec::new();
        };
        let mut tips = Vec::new();
        fn walk(widget: &gtk::Widget, tips: &mut Vec<Option<String>>) {
            if widget.type_().name() == "GtkModelButton" {
                let text = widget.property::<String>("text");
                if text == "View README" || text == "Archive & Close" {
                    tips.push(widget.tooltip_text().map(|tip| tip.to_string()));
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                walk(&next, tips);
                child = next.next_sibling();
            }
        }
        walk(popover.upcast_ref(), &mut tips);
        tips
    }

    #[gtk::test]
    fn open_is_hidden_without_a_worktree_and_for_the_open_repository() {
        let _windows = crate::test_support::window_permit();
        let panel = build_repo_panel_chrome();
        assert_eq!(panel.card_open.widget_name().as_str(), "card_open");
        assert!(!panel.card_open.has_css_class("flat"));

        let mut cloud = linked();
        cloud.has_worktree = false;
        cloud.is_open = false;
        cloud.cloud_only = true;
        cloud.sync = None;
        paint_facts(&panel, &cloud);
        assert!(!panel.card_open.is_visible());
        assert!(!panel.card_more.is_visible());

        let open_repo = linked();
        paint_facts(&panel, &open_repo);
        assert!(!panel.card_open.is_visible());
        assert!(!panel.card_more.is_visible());
        assert!(!panel.row.has_css_class("linked"));

        let mut closed = linked();
        closed.is_open = false;
        closed.sync = Some(GithubSyncNeed::Idle);
        closed.behind = 0;
        closed.work = Some(crate::library::NeedsWorkHint::Clean);
        paint_facts(&panel, &closed);
        assert!(panel.card_open.is_visible());
        assert!(panel.card_more.is_visible());
        assert!(panel.row.has_css_class("linked"));
        assert_eq!(
            panel.card_open.tooltip_text().as_deref(),
            Some("Open notes")
        );
        assert_eq!(
            panel.card_more.tooltip_text().as_deref(),
            Some("More actions for notes")
        );
        assert_eq!(
            panel.card_open.width_request(),
            super::super::repo_card::REPO_CARD_OPEN_PX
        );
        assert_eq!(
            panel.card_more.width_request(),
            super::super::repo_card::REPO_CARD_MORE_PX
        );

        let mut checking = closed.clone();
        checking.inflight = RepoInflight::Checking;
        checking.sync = None;
        paint_facts(&panel, &checking);
        assert!(panel.card_open.is_visible());
        assert!(panel.card_more.is_visible());
        assert!(!panel.card_open.is_sensitive());
        assert!(!panel.card_more.is_sensitive());
        assert_eq!(
            panel.card_open.width_request(),
            super::super::repo_card::REPO_CARD_OPEN_PX
        );
        assert_eq!(
            panel.card_more.width_request(),
            super::super::repo_card::REPO_CARD_MORE_PX
        );
        let (_, slot_height, _, _) = panel.slot.measure(
            gtk::Orientation::Vertical,
            super::super::repo_card::REPO_CARD_CONTENT_WIDTH,
        );
        assert_eq!(slot_height, super::super::repo_card::REPO_CARD_ACTION_PX);
        assert!(slot_height <= super::super::repo_card::REPO_CARD_HEIGHT_PX);
        let label = panel
            .primary
            .child()
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .expect("primary label");
        assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::End);

        let src = include_str!("repo_panel.rs");
        let start = src
            .find("pub(crate) fn connect_card_menu")
            .expect("connect");
        let end = src[start..].find("\n/// Ctrl+Enter").expect("next section");
        let body = &src[start..start + end];
        assert!(body.contains("center_open::open_row_path("), "{body}");
        assert!(body.contains("open_row_path_then("), "{body}");
        assert!(body.contains("OpenFollowup::ShowReadme"), "{body}");
        assert!(body.contains("present_archive_for_path"), "{body}");
    }

    #[gtk::test]
    fn disabled_menu_items_have_tooltips_and_focus_returns() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let panel = build_repo_panel_chrome();
        let mut closed = linked();
        closed.is_open = false;
        closed.sync = Some(GithubSyncNeed::Idle);
        closed.behind = 0;
        paint_facts(&panel, &closed);
        panel.view_readme.set_enabled(false);
        panel.archive_close.set_enabled(false);
        *panel.menu_tips.borrow_mut() = (
            "No README.md in this repository".to_string(),
            "Choose a projects folder first.".to_string(),
        );
        let window = gtk::Window::new();
        window.set_child(Some(&panel.slot));
        window.present();
        let host = window.clone();
        let _window = crate::test_support::TestWindow::adopt(window);
        panel.card_more.grab_focus();
        panel.card_more.popup();
        // Tips are applied from a one-shot idle after the popover shows.
        crate::test_support::pump_until_for(
            || "disabled menu items show their tooltips".to_string(),
            10_000,
            || {
                let tips = model_button_tips(&panel.card_more);
                tips.len() >= 2
                    && tips
                        .iter()
                        .all(|tip| tip.as_ref().is_some_and(|text| !text.is_empty()))
            },
        );
        panel.card_more.popdown();
        let menu = panel.card_more.upcast_ref::<gtk::Widget>();
        crate::test_support::pump_until("focus returns to the card menu", || {
            vte4::RootExt::focus(&host)
                .as_ref()
                .is_some_and(|widget| widget == menu || widget.is_ancestor(menu))
        });
    }

    #[gtk::test]
    fn push_runs_without_confirm() {
        let panel = build_repo_panel_chrome();
        let here = RepoPanelTarget::Path(PathBuf::from("/projects/notes"));
        let mut facts = linked();
        facts.sync = Some(GithubSyncNeed::Push { ahead: 2 });
        facts.ahead = 2;
        paint_facts(&panel, &facts);
        assert_eq!(panel.primary.label().as_deref(), Some("Push 2 Commits"));
        assert_eq!(enter_action(&panel), Some((RepoPanelAction::Push, here)));
        let first = github::repo_panel_view(&facts);
        let second = github::repo_panel_view(&facts);
        assert_eq!(first, second);
        assert_eq!(first.primary.action, RepoPanelAction::Push);

        let src = include_str!("repo_panel.rs");
        let start = src
            .find("pub(crate) fn dispatch_repo_panel")
            .expect("dispatch");
        let end = src[start..]
            .find("\n#[cfg(test)]")
            .expect("tests follow dispatch");
        let body = &src[start..start + end];
        let arm = dispatch_arm(body, "RepoPanelAction::Push =>");
        assert!(arm.contains("refuse_if_busy"), "{arm}");
        assert!(arm.contains("confirm_push_path("), "{arm}");
        assert!(!arm.contains(concat!("repo_confirm", "_path")), "{arm}");
        assert!(!arm.contains(concat!("focus_center", "_primary")), "{arm}");

        let watch = include_str!("repo_watch.rs");
        let existing = watch
            .find("pub(crate) fn confirm_push_existing(")
            .expect("existing");
        let existing_end = watch[existing..]
            .find("\npub(crate) fn present_github_sync_conflicts")
            .expect("after existing");
        let existing_body = &watch[existing..existing + existing_end];
        let fetch_at = existing_body.find("git::fetch_remote").expect("fetch");
        let push_at = existing_body.find("execute_push(").expect("push");
        assert!(fetch_at < push_at, "fetch stays before the push starts");
        let execute = watch
            .find("pub(crate) fn execute_push(")
            .expect("execute_push");
        let execute_end = watch[execute..]
            .find("\npub(crate) fn load_history(")
            .expect("after execute");
        let execute_body = &watch[execute..execute + execute_end];
        let begin_at = execute_body.find(".begin(").expect("begin");
        let kind_at = execute_body.find("BusyKind::Pushing").expect("pushing");
        assert!(execute_body.contains("repo_busy"));
        assert!(begin_at < kind_at);
    }

    #[test]
    fn confirm_push_is_gone() {
        fn scan(
            dir: &std::path::Path,
            needle: &str,
            prose_only: bool,
        ) -> Option<std::path::PathBuf> {
            for entry in std::fs::read_dir(dir).expect("src") {
                let entry = entry.expect("entry");
                let path = entry.path();
                if path.is_dir() {
                    if path.ends_with("src/build/vendor") {
                        continue;
                    }
                    if let Some(found) = scan(&path, needle, prose_only) {
                        return Some(found);
                    }
                    continue;
                }
                let ext = path.extension().and_then(|ext| ext.to_str()).unwrap_or("");
                if prose_only && ext != "rs" && ext != "md" {
                    continue;
                }
                let Ok(text) = std::fs::read_to_string(&path) else {
                    continue;
                };
                if text.contains(needle) {
                    return Some(path);
                }
            }
            None
        }
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let phrase = concat!("Confirm", " Push");
        let field = concat!("repo_confirm", "_path");
        let armed = concat!("confirm", "_armed");
        assert!(
            scan(&root, phrase, true).is_none(),
            "the confirm face remains under src"
        );
        for needle in [field, armed] {
            assert!(
                scan(&root, needle, false).is_none(),
                "{needle} remains under src"
            );
        }
    }

    mod push_block {
        use super::*;

        fn linked_work() -> (tempfile::TempDir, std::path::PathBuf) {
            let tmp = tempfile::tempdir().expect("tmp");
            let work = tmp.path().join("work");
            std::fs::create_dir_all(&work).expect("dir");
            let status = std::process::Command::new("git")
                .args(["init", "-q", "-b", "main"])
                .current_dir(&work)
                .env("GIT_CONFIG_GLOBAL", "/dev/null")
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .status()
                .expect("git");
            assert!(status.success());
            let run = |args: &[&str]| {
                let status = std::process::Command::new("git")
                    .args(args)
                    .current_dir(&work)
                    .env("GIT_CONFIG_GLOBAL", "/dev/null")
                    .env("GIT_CONFIG_NOSYSTEM", "1")
                    .status()
                    .expect("git");
                assert!(status.success(), "{args:?}");
            };
            run(&["config", "user.name", "Tester"]);
            run(&["config", "user.email", "tester@example.test"]);
            let record = crate::worktree::clone_record::CloneRecord {
                source: crate::github::GithubRepoRef {
                    owner: "acme".into(),
                    name: "app".into(),
                },
                about: Some("About".into()),
                stars: Some(3),
            };
            crate::worktree::clone_record::write_clone_json(&work, &record).expect("json");
            std::fs::write(work.join("README.md"), "hi\n").expect("readme");
            run(&["add", "-A"]);
            run(&["commit", "-q", "-m", "init"]);
            (tmp, work)
        }

        #[gtk::test]
        fn linked_current_disables_update() {
            let (_tmp, work) = linked_work();
            for dirty in [false, true] {
                let panel = build_repo_panel_chrome();
                let mut facts = linked();
                facts.sync = Some(GithubSyncNeed::Idle);
                facts.ahead = 0;
                facts.behind = 0;
                if dirty {
                    facts.work = Some(crate::library::NeedsWorkHint::Dirty);
                }
                paint_facts(&panel, &facts);
                apply_linked_clone_push(&panel, &work);
                assert!(
                    !panel.primary.is_sensitive(),
                    "a known-current clone must not offer an enabled update"
                );
                assert_eq!(panel.primary.label().as_deref(), Some("Up to date"));
                assert_eq!(panel.primary_action.get(), RepoPanelAction::None);
            }
        }

        #[gtk::test]
        fn pinned_clone_keeps_update_available() {
            let (_tmp, work) = linked_work();
            let mut state = crate::worktree::clone_record::read_clone_state(&work).expect("record");
            state.pinned = true;
            state.depth = Some(0);
            crate::worktree::clone_record::write_private_state(&work, &state).expect("pin");
            let panel = build_repo_panel_chrome();
            let mut facts = linked();
            facts.sync = Some(GithubSyncNeed::Idle);
            facts.ahead = 0;
            facts.behind = 0;
            paint_facts(&panel, &facts);
            apply_linked_clone_push(&panel, &work);
            assert_eq!(panel.primary.label().as_deref(), Some("Update from source"));
            assert!(panel.primary.is_sensitive());
            assert_eq!(panel.primary_action.get(), RepoPanelAction::Pull);
        }

        #[gtk::test]
        fn leave_pin_cancel_does_not_run_the_update() {
            use adw::prelude::{AlertDialogExt, AlertDialogExtManual};
            let dialog = crate::app::window::repo_watch::build_leave_pin_dialog(|| {});
            assert_eq!(dialog.heading().as_deref(), Some("Leave this snapshot?"));
            assert_eq!(dialog.response_label("cancel").as_str(), "Cancel");
            assert_eq!(dialog.response_label("update").as_str(), "Update");
            assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
            assert!(!crate::app::window::repo_watch::leave_pin_confirmed(
                "cancel"
            ));
            assert!(crate::app::window::repo_watch::leave_pin_confirmed(
                "update"
            ));
        }

        #[gtk::test]
        fn linked_ahead_offers_source_update() {
            let (_tmp, work) = linked_work();
            let panel = build_repo_panel_chrome();
            let mut facts = linked();
            facts.sync = Some(GithubSyncNeed::Push { ahead: 1 });
            facts.ahead = 1;
            paint_facts(&panel, &facts);
            assert!(panel.primary.is_sensitive(), "the view starts able to push");
            apply_linked_clone_push(&panel, &work);
            assert!(panel.primary.is_visible());
            assert!(
                panel.primary.is_sensitive() && panel.primary_action.get() == RepoPanelAction::Pull,
                "ahead-only linked clone must offer source update"
            );
            assert_eq!(
                panel.primary.tooltip_text().as_deref(),
                Some("Update source-owned files from GitHub; keeps recovery copies and local-only files. Close other editors first.")
            );
            assert_eq!(
                panel.push_status.text().as_str(),
                "This repository mirrors github.com/acme/app, so it can't push. Detach it to push your own changes."
            );
            assert!(panel.push_status.is_visible());
        }

        #[gtk::test]
        fn linked_update_never_enables_push() {
            let (_tmp, work) = linked_work();
            let panel = build_repo_panel_chrome();
            let mut facts = linked();
            facts.sync = Some(GithubSyncNeed::Push { ahead: 1 });
            facts.ahead = 1;
            let target = RepoPanelTarget::Path(work.clone());
            let pencil = gtk::Button::new();
            let spin = gtk::Spinner::new();
            let view = github::repo_panel_view(&facts);
            paint_repo_panel(&panel, &view, Some(&target), &pencil, &spin, false);
            apply_linked_clone_push(&panel, &work);
            assert!(
                matches!(enter_action(&panel), Some((RepoPanelAction::Pull, _))),
                "Enter offers Pull, never Push"
            );
            assert!(
                panel.primary.is_sensitive(),
                "source comparison remains available"
            );
            let err =
                crate::worktree::push_guard::push_current_branch_guarded(&work, None, None, None)
                    .expect_err("no network");
            assert!(
                err.to_string().contains("can't push"),
                "refusal, not a transport error: {}",
                err
            );
            let body = include_str!("repo_watch.rs");
            let start = body
                .find("pub(crate) fn confirm_push_existing(")
                .expect("confirm");
            let rest = &body[start..];
            let end = rest.find("\npub(crate) fn ").expect("next");
            let confirm = &rest[..end];
            let gate = confirm.find("PushReadiness::Refused").expect("link return");
            let fetch = confirm.find("git::fetch_remote").expect("fetch");
            assert!(gate < fetch, "the link return is before any fetch");
            assert!(
                !confirm[gate..fetch].contains("add_toast"),
                "no toast and no confirm before the return"
            );
            assert!(confirm[gate..fetch].contains("return;"));
        }

        #[gtk::test]
        fn unreachable_clone_source_shows_banner_and_detach_action() {
            let (_tmp, work) = linked_work();
            let panel = build_repo_panel_chrome();
            let facts = linked();
            paint_facts(&panel, &facts);
            assert!(!panel.source_banner.is_visible());

            apply_unreachable_clone_source(&panel, &work, true);
            assert!(panel.source_banner.is_visible());
            assert!(panel.source_banner.is_revealed());
            assert_eq!(
                panel.source_banner.title().as_str(),
                "The source repository can't be reached."
            );
            assert_eq!(panel.primary.label().as_deref(), Some("Detach"));
            assert!(panel.primary.is_sensitive());
            assert!(!panel.primary.has_css_class("suggested-action"));
            assert!(!panel.primary.has_css_class("destructive-action"));
            assert_eq!(
                enter_action(&panel),
                Some((
                    RepoPanelAction::DetachSource,
                    RepoPanelTarget::Path(work.clone())
                ))
            );

            crate::worktree::clone_record::detach_clone_source(&work).expect("detach");
            apply_unreachable_clone_source(&panel, &work, true);
            assert!(
                !panel.source_banner.is_visible(),
                "banner hides once the clone is detached"
            );
        }
    }
}
