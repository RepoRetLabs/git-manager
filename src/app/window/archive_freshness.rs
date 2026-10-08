//! Archive freshness badges and state-driven Archive labels.
//!
//! The hash runs off the GTK thread. Labels change. Close behavior does not.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use super::library_picker::{
    catalog_unlinked_preview_is_opened, catalog_unlinked_preview_path, repo_action_target,
};
use super::session::HistoryReload;
use crate::library;
use crate::pack::manifest::{self, ArchiveFreshness};
use crate::settings;

/// Custom child id bound once on the main-menu popover.
const FRESHNESS_BADGE_ID: &str = "archive-freshness";

/// Click target reserved on the kind row. The icon drawn inside it is 16px.
pub(crate) const ARCHIVE_ICON_SLOT_PX: i32 = 24;
pub(crate) const ARCHIVE_ICON_PX: i32 = 16;

/// Why the icon is dim and refuses a click. Absent means the state is idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveIconBusy {
    Checking,
    Archiving,
}

/// What a click on the icon runs. [`ArchiveIconAction::None`] does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveIconAction {
    None,
    /// `present_archive_repository(reload, false)`. Never Archive & Close.
    Archive,
    OpenArchives,
}

/// One painted face of the archive icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArchiveIconFace {
    pub icon: &'static str,
    pub fallback: &'static str,
    pub css_class: &'static str,
    pub tooltip: &'static str,
    pub a11y: &'static str,
    pub sensitive: bool,
    pub action: ArchiveIconAction,
}

/// Icon, tooltip, accessible name, and click for one freshness state.
///
/// A missing icon paints `fallback` (plain words). It never paints an emoji.
#[must_use]
pub(crate) fn freshness_icon(
    state: ArchiveFreshness,
    busy: Option<ArchiveIconBusy>,
) -> ArchiveIconFace {
    let idle = match state {
        ArchiveFreshness::NotArchived => ArchiveIconFace {
            icon: "package-x-generic-symbolic",
            fallback: "Not archived",
            css_class: "dim-label",
            tooltip: "Not archived",
            a11y: "Not archived. Archive",
            sensitive: true,
            action: ArchiveIconAction::Archive,
        },
        ArchiveFreshness::OutOfDate => ArchiveIconFace {
            icon: "software-update-available-symbolic",
            fallback: "Out of date",
            css_class: "warning",
            tooltip: "Archive outdated",
            a11y: "Archive outdated. Update archive",
            sensitive: true,
            action: ArchiveIconAction::Archive,
        },
        ArchiveFreshness::Current => ArchiveIconFace {
            icon: "object-select-symbolic",
            fallback: "Current",
            css_class: "success",
            tooltip: "Archive current",
            a11y: "Archive current. Open archived repositories",
            sensitive: true,
            action: ArchiveIconAction::OpenArchives,
        },
    };
    let Some(busy) = busy else {
        return idle;
    };
    let tooltip = match busy {
        ArchiveIconBusy::Checking => "Checking…",
        ArchiveIconBusy::Archiving => "Archiving…",
    };
    ArchiveIconFace {
        icon: idle.icon,
        fallback: idle.fallback,
        css_class: "dim-label",
        tooltip,
        a11y: tooltip,
        sensitive: false,
        action: ArchiveIconAction::None,
    }
}

/// Primary-button label for a stored freshness value.
///
/// `None` means the worktree has not resolved yet. Visibility of the icon
/// is not an input: a hidden icon with [`ArchiveFreshness::OutOfDate`] still
/// returns `Update Archive`.
#[must_use]
pub(crate) fn archive_offer_label(stored: Option<ArchiveFreshness>) -> Option<&'static str> {
    stored.and_then(|state| manifest::action_labels(state).archive)
}

/// Kind-row control. The slot stays 24px when the button is hidden.
#[derive(Clone)]
pub(crate) struct ArchiveStateButton {
    pub slot: gtk::Overlay,
    pub button: gtk::Button,
    pub image: gtk::Image,
    pub fallback: gtk::Label,
    pub action: Rc<Cell<ArchiveIconAction>>,
    pub worktree: Rc<RefCell<Option<PathBuf>>>,
}

/// Flat circular button. Unresolved until a freshness pass paints it.
#[must_use]
pub(crate) fn archive_state_button() -> ArchiveStateButton {
    let image = gtk::Image::from_icon_name("package-x-generic-symbolic");
    image.set_pixel_size(ARCHIVE_ICON_PX);
    image.set_halign(gtk::Align::Center);
    image.set_valign(gtk::Align::Center);
    let fallback = gtk::Label::builder()
        .label("Not archived")
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .visible(false)
        .css_classes(["caption"])
        .build();
    let inner = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inner.set_halign(gtk::Align::Center);
    inner.set_valign(gtk::Align::Center);
    inner.append(&image);
    inner.append(&fallback);
    let button = gtk::Button::builder()
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Fill)
        .hexpand(true)
        .vexpand(true)
        .has_frame(false)
        .can_focus(true)
        .focusable(true)
        .focus_on_click(true)
        .css_classes(["flat", "circular", "archive-state-icon"])
        .child(&inner)
        .build();
    button.set_size_request(ARCHIVE_ICON_SLOT_PX, ARCHIVE_ICON_SLOT_PX);
    button.set_opacity(0.0);
    button.set_sensitive(false);
    let pad = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    pad.set_size_request(ARCHIVE_ICON_SLOT_PX, ARCHIVE_ICON_SLOT_PX);
    let slot = gtk::Overlay::new();
    slot.set_child(Some(&pad));
    slot.add_overlay(&button);
    slot.set_measure_overlay(&button, false);
    slot.set_halign(gtk::Align::Center);
    slot.set_valign(gtk::Align::Center);
    slot.set_hexpand(false);
    ArchiveStateButton {
        slot,
        button,
        image,
        fallback,
        action: Rc::new(Cell::new(ArchiveIconAction::None)),
        worktree: Rc::new(RefCell::new(None)),
    }
}

/// Passive mark beside an archive subtitle. Not a button and not a click target.
#[derive(Clone)]
pub(crate) struct PassiveArchiveMark {
    pub root: gtk::Box,
    pub image: gtk::Image,
    pub fallback: gtk::Label,
}

#[must_use]
pub(crate) fn passive_archive_mark() -> PassiveArchiveMark {
    let image = gtk::Image::from_icon_name("package-x-generic-symbolic");
    image.set_pixel_size(ARCHIVE_ICON_PX);
    image.add_css_class("archive-state-icon");
    let fallback = gtk::Label::builder()
        .visible(false)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["caption"])
        .build();
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.set_halign(gtk::Align::Center);
    root.set_valign(gtk::Align::Center);
    // Hover shows the tooltip. The mark is not a button and does not take focus.
    root.set_can_target(true);
    root.set_can_focus(false);
    root.set_focusable(false);
    image.set_can_focus(false);
    image.set_focusable(false);
    fallback.set_can_focus(false);
    fallback.set_focusable(false);
    root.set_visible(false);
    root.append(&image);
    root.append(&fallback);
    PassiveArchiveMark {
        root,
        image,
        fallback,
    }
}

/// Wire the icon once. The handler is called with the painted action and path.
///
/// Those values are copied out before the handler runs. A handler that repaints
/// this button borrows `worktree` again, and a `Ref` still alive from the
/// argument list aborts that write.
pub(crate) fn connect_archive_state_button(
    mark: &ArchiveStateButton,
    on_click: impl Fn(ArchiveIconAction, Option<PathBuf>) + 'static,
) {
    let action = mark.action.clone();
    let worktree = mark.worktree.clone();
    mark.button.connect_clicked(move |_| {
        let path = worktree.borrow().clone();
        let act = action.get();
        on_click(act, path);
    });
}

/// Run the face that was painted. A pack already running does nothing.
pub(crate) fn activate_archive_state(
    reload: &HistoryReload,
    action: ArchiveIconAction,
    worktree: Option<PathBuf>,
) {
    if reload.export_busy.get() {
        return;
    }
    match action {
        ArchiveIconAction::None => {}
        ArchiveIconAction::Archive => {
            super::library_picker::present_archive_repository(reload, false);
        }
        ArchiveIconAction::OpenArchives => {
            let Some(workdir) = worktree.as_deref() else {
                super::library_picker::present_archived_repositories(reload);
                return;
            };
            let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
                super::library_picker::present_archived_repositories(reload);
                return;
            };
            let zip = library::archives::archives_dir(&projects)
                .join(crate::pack::export_archive_name(workdir));
            super::library_picker::show_archived_zip(reload, &zip);
        }
    }
}

pub(crate) fn archive_icon_busy(reload: &HistoryReload) -> Option<ArchiveIconBusy> {
    if reload.archive_writing.get() {
        Some(ArchiveIconBusy::Archiving)
    } else if reload.archive_freshness_inflight.get() {
        Some(ArchiveIconBusy::Checking)
    } else {
        None
    }
}

pub(crate) fn repaint_stored_archive_icons(reload: &HistoryReload) {
    let busy = archive_icon_busy(reload);
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        paint_card_archive_icon(
            &pane.freshness,
            &pane.stored_freshness,
            catalog_worktree(reload).as_deref(),
            busy,
        );
    }
    let opened = reload.opened_repo.borrow().clone();
    paint_card_archive_icon(
        &reload.github_home.account_freshness,
        &reload.github_home.stored_freshness,
        opened.as_deref(),
        busy,
    );
}

fn paint_card_archive_icon(
    mark: &ArchiveStateButton,
    stored: &RefCell<Option<(PathBuf, ArchiveFreshness)>>,
    worktree: Option<&Path>,
    busy: Option<ArchiveIconBusy>,
) {
    let stored = stored.borrow();
    match (worktree, stored.as_ref()) {
        (Some(path), Some((have, state))) if have == path => {
            paint_archive_state_button(mark, *state, known_busy(busy), Some(path), true);
        }
        (Some(path), _) => {
            let overlay = match busy {
                Some(ArchiveIconBusy::Archiving) => Some(ArchiveIconBusy::Archiving),
                _ => Some(ArchiveIconBusy::Checking),
            };
            paint_archive_state_button(
                mark,
                ArchiveFreshness::NotArchived,
                overlay,
                Some(path),
                true,
            );
        }
        (None, _) => {
            paint_archive_state_button(mark, ArchiveFreshness::NotArchived, None, None, false);
        }
    }
}

/// A later check keeps the face already stored for this path. A write does not.
fn known_busy(busy: Option<ArchiveIconBusy>) -> Option<ArchiveIconBusy> {
    match busy {
        Some(ArchiveIconBusy::Archiving) => Some(ArchiveIconBusy::Archiving),
        Some(ArchiveIconBusy::Checking) | None => None,
    }
}

pub(crate) fn paint_archive_state_button(
    mark: &ArchiveStateButton,
    state: ArchiveFreshness,
    busy: Option<ArchiveIconBusy>,
    worktree: Option<&Path>,
    resolved: bool,
) {
    *mark.worktree.borrow_mut() = worktree.map(Path::to_path_buf);
    let face = freshness_icon(state, busy);
    apply_face(&mark.image, &mark.fallback, &mark.button, &face);
    if worktree.is_none() {
        mark.button.set_visible(false);
        mark.button.set_opacity(0.0);
        mark.button.set_sensitive(false);
        mark.action.set(ArchiveIconAction::None);
        return;
    }
    mark.button.set_visible(true);
    if resolved {
        mark.button.set_opacity(1.0);
        mark.button.set_sensitive(face.sensitive);
        mark.action.set(face.action);
    } else {
        mark.button.set_opacity(0.0);
        mark.button.set_sensitive(false);
        mark.action.set(ArchiveIconAction::None);
    }
}

pub(crate) fn paint_passive_archive_mark(
    mark: &PassiveArchiveMark,
    state: Option<ArchiveFreshness>,
) {
    let Some(state) = state else {
        mark.root.set_visible(false);
        return;
    };
    let face = freshness_icon(state, None);
    mark.root.set_visible(true);
    mark.root.set_tooltip_text(Some(face.tooltip));
    mark.image.set_tooltip_text(Some(face.tooltip));
    mark.fallback.set_tooltip_text(Some(face.tooltip));
    let name = [gtk::accessible::Property::Label(face.tooltip)];
    mark.root.update_property(&name);
    mark.image.update_property(&name);
    mark.fallback.update_property(&name);
    apply_image_face(
        &mark.image,
        &mark.fallback,
        face.icon,
        face.fallback,
        face.css_class,
    );
}

fn apply_face(
    image: &gtk::Image,
    fallback: &gtk::Label,
    button: &gtk::Button,
    face: &ArchiveIconFace,
) {
    for class in ["dim-label", "warning", "success"] {
        button.remove_css_class(class);
    }
    button.add_css_class(face.css_class);
    button.set_tooltip_text(Some(face.tooltip));
    button.update_property(&[gtk::accessible::Property::Label(face.a11y)]);
    apply_image_face(image, fallback, face.icon, face.fallback, face.css_class);
    // `dim-label` sets opacity. On the button and the image together that
    // stacks to about 0.3. The button is the one dimmed widget.
    if face.css_class == "dim-label" {
        image.remove_css_class("dim-label");
    }
}

fn apply_image_face(
    image: &gtk::Image,
    fallback: &gtk::Label,
    icon: &str,
    text: &str,
    css_class: &str,
) {
    for class in ["dim-label", "warning", "success"] {
        image.remove_css_class(class);
    }
    image.add_css_class(css_class);
    image.add_css_class("archive-state-icon");
    if icon_theme_has(icon) {
        image.set_icon_name(Some(icon));
        image.set_visible(true);
        fallback.set_visible(false);
    } else {
        image.set_visible(false);
        fallback.set_label(text);
        fallback.set_visible(true);
    }
}

fn icon_theme_has(name: &str) -> bool {
    let Some(display) = gtk::gdk::Display::default() else {
        return false;
    };
    gtk::IconTheme::for_display(&display).has_icon(name)
}

/// Rebuild Archive actions. The custom badge stays item 0.
///
/// Removing and appending `custom=archive-freshness` makes GTK warn about a
/// duplicate custom id. Later passes only replace the action rows and
/// [`paint_badge`] updates the label that is already bound.
pub(crate) fn refill_archive_section(section: &gio::Menu, state: ArchiveFreshness) {
    if !menu_has_freshness_badge(section) {
        let badge = gio::MenuItem::new(None, None);
        badge.set_attribute_value("custom", Some(&FRESHNESS_BADGE_ID.to_variant()));
        section.prepend_item(&badge);
    }
    while section.n_items() > 1 {
        section.remove(section.n_items() - 1);
    }
    section.append(Some("_Archived Repositories…"), Some("win.archives"));
    let labels = manifest::action_labels(state);
    if let Some(text) = labels.archive {
        section.append(Some(&menu_mnemonic(text)), Some("win.archive"));
    }
    if let Some(text) = labels.close {
        section.append(Some(&menu_mnemonic(text)), Some("win.archive-close"));
    }
    section.append(Some("_Export Repository…"), Some("win.export-repository"));
}

/// Start a freshness pass. A pass already running is followed by one more.
pub(crate) fn request_archive_freshness(reload: &HistoryReload) {
    let gen = reload.archive_freshness_gen.get().wrapping_add(1);
    reload.archive_freshness_gen.set(gen);
    if reload.archive_freshness_inflight.get() {
        reload.archive_freshness_pending.set(true);
        repaint_stored_archive_icons(reload);
        return;
    }
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    let targets = freshness_targets(reload, projects.as_deref());
    if targets.is_empty() {
        apply_freshness(reload, &[]);
        return;
    }
    reload.archive_freshness_inflight.set(true);
    repaint_stored_archive_icons(reload);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let results: Vec<(PathBuf, ArchiveFreshness)> = targets
            .iter()
            .map(|path| {
                let state = match &projects {
                    Some(projects) => manifest::classify(path, projects),
                    None => ArchiveFreshness::NotArchived,
                };
                (path.clone(), state)
            })
            .collect();
        let _ = tx.send(results);
    });
    let rx = Rc::new(std::cell::RefCell::new(rx));
    let reload = reload.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok(results) => {
                reload.archive_freshness_inflight.set(false);
                if reload.archive_freshness_gen.get() == gen {
                    apply_freshness(&reload, &results);
                }
                if reload.archive_freshness_pending.replace(false) {
                    request_archive_freshness(&reload);
                }
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                reload.archive_freshness_inflight.set(false);
                repaint_stored_archive_icons(&reload);
                glib::ControlFlow::Break
            }
        }
    });
}

fn freshness_targets(reload: &HistoryReload, projects: Option<&Path>) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    push_unique(&mut paths, repo_action_target(reload));
    push_unique(&mut paths, catalog_worktree(reload));
    push_unique(&mut paths, reload.opened_repo.borrow().clone());
    push_unique(&mut paths, archive_center_worktree(reload, projects));
    paths
}

fn push_unique(paths: &mut Vec<PathBuf>, path: Option<PathBuf>) {
    let Some(path) = path else {
        return;
    };
    if !paths.iter().any(|have| have == &path) {
        paths.push(path);
    }
}

/// Path of the repository Repository Center is showing.
///
/// An unlinked Local row wins, then the selected GitHub row's local copy.
/// A GitHub row with no copy is `None`. The open repository is last.
pub(crate) fn catalog_target_path(reload: &HistoryReload) -> Option<PathBuf> {
    catalog_worktree(reload)
}

fn catalog_worktree(reload: &HistoryReload) -> Option<PathBuf> {
    let visible = reload
        .github_catalog_pane
        .borrow()
        .as_ref()
        .is_some_and(|pane| pane.icon_menu.is_visible());
    let slug = reload.github_catalog_selected.borrow().clone();
    let opened = reload.opened_repo.borrow().clone();
    let unlinked = catalog_unlinked_preview_path(reload);
    let locals = reload.github_catalog_locals.borrow();
    catalog_icon_path(visible, unlinked, slug.as_deref(), &locals, opened)
}

/// Center icon path. An unlinked Local row wins over a GitHub slug and the
/// open worktree. A GitHub row that is not on disk stays `None`.
pub(crate) fn catalog_icon_path(
    menu_visible: bool,
    unlinked: Option<PathBuf>,
    selected_slug: Option<&str>,
    locals: &HashMap<String, PathBuf>,
    opened: Option<PathBuf>,
) -> Option<PathBuf> {
    if !menu_visible {
        return None;
    }
    if let Some(path) = unlinked {
        return Some(path);
    }
    if let Some(slug) = selected_slug {
        let key = slug.to_ascii_lowercase();
        return locals.get(&key).cloned();
    }
    opened
}

/// Store a freshness hit. A path missing from the pass leaves the previous value.
fn remember_resolved(
    stored: &RefCell<Option<(PathBuf, ArchiveFreshness)>>,
    path: PathBuf,
    state: Option<ArchiveFreshness>,
) {
    let Some(state) = state else {
        return;
    };
    *stored.borrow_mut() = Some((path, state));
}

fn archive_center_worktree(reload: &HistoryReload, projects: Option<&Path>) -> Option<PathBuf> {
    let projects = projects?;
    let center = reload.github_archive_center.borrow().clone()?;
    let row = center.list.selected_row()?;
    let zip = PathBuf::from(row.widget_name().as_str());
    let stem = zip.file_stem()?;
    let work = projects.join(stem);
    library::is_worktree_dir(&work).then_some(work)
}

fn apply_freshness(reload: &HistoryReload, results: &[(PathBuf, ArchiveFreshness)]) {
    let map: HashMap<&Path, ArchiveFreshness> = results
        .iter()
        .map(|(path, state)| (path.as_path(), *state))
        .collect();
    let action = repo_action_target(reload);
    let action_state = action
        .as_ref()
        .and_then(|path| map.get(path.as_path()).copied())
        .unwrap_or(ArchiveFreshness::NotArchived);
    reload.archive_state.set(action_state);
    refill_archive_section(&reload.archive_section, action_state);
    paint_badge(&reload.archive_badge, action_state);
    reload.archive_badge.set_visible(action.is_some());
    let can = action.is_some() && !reload.export_busy.get();
    let labels = manifest::action_labels(action_state);
    reload
        .archive_action
        .set_enabled(can && labels.archive.is_some());
    reload
        .archive_close_action
        .set_enabled(can && labels.close.is_some());

    let busy = archive_icon_busy(reload);
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        if let Some(path) = catalog_worktree(reload) {
            let state = map.get(path.as_path()).copied();
            if let Some(state) = state {
                paint_menu(
                    &pane.menu_badge,
                    &pane.archive_row,
                    &pane.archive_label,
                    &pane.close_row,
                    &pane.close_label,
                    state,
                );
            }
            remember_resolved(&pane.stored_freshness, path, state);
        }
        paint_card_archive_icon(
            &pane.freshness,
            &pane.stored_freshness,
            catalog_worktree(reload).as_deref(),
            busy,
        );
    }

    let home = &reload.github_home;
    let opened = reload.opened_repo.borrow().clone();
    if let Some(path) = opened.clone() {
        if let Some(state) = map.get(path.as_path()).copied() {
            paint_menu(
                &home.account_menu_badge,
                &home.account_archive_row,
                &home.account_archive_label,
                &home.account_close_row,
                &home.account_close_label,
                state,
            );
            *home.stored_freshness.borrow_mut() = Some((path, state));
        }
    }
    paint_card_archive_icon(
        &home.account_freshness,
        &home.stored_freshness,
        opened.as_deref(),
        busy,
    );

    if let Some(center) = reload.github_archive_center.borrow().clone() {
        let projects = settings::load_projects_folder(reload.settings.as_ref());
        let state = archive_center_worktree(reload, projects.as_deref())
            .and_then(|path| map.get(path.as_path()).copied());
        paint_passive_archive_mark(&center.freshness, state);
        super::library_picker::refresh_restore_offer(reload);
    }
    if let Some(path) = action.clone() {
        super::library_picker::paint_catalog_pull_push_if_open(reload, &path);
    }
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        if let Some(path) = catalog_unlinked_preview_is_opened(reload) {
            super::library_picker::paint_local_details_primary(reload, &pane, &path);
        }
    }
    let status = reload.changes.last.borrow();
    super::files_changes::sync_github_publish_bar(reload, status.as_ref());
}

fn menu_has_freshness_badge(section: &gio::Menu) -> bool {
    (0..section.n_items()).any(|index| {
        section
            .item_attribute_value(index, "custom", None)
            .is_some_and(|value| value.str() == Some(FRESHNESS_BADGE_ID))
    })
}

/// Primary-menu label. The literals stay here so the menu oracle can see them.
fn menu_mnemonic(label: &str) -> String {
    match label {
        "Archive" => "_Archive".to_string(),
        "Archive & Close" => "Archive & _Close".to_string(),
        "Close Repository" => "Close _Repository".to_string(),
        "Update Archive" => "_Update Archive".to_string(),
        other => other.to_string(),
    }
}

fn paint_menu(
    badge: &gtk::Label,
    archive: &gtk::Button,
    archive_label: &gtk::Label,
    close: &gtk::Button,
    close_label: &gtk::Label,
    state: ArchiveFreshness,
) {
    paint_badge(badge, state);
    badge.set_visible(true);
    let labels = manifest::action_labels(state);
    if let Some(text) = labels.archive {
        archive_label.set_label(text);
        archive.set_visible(true);
    } else {
        archive.set_visible(false);
    }
    if let Some(text) = labels.close {
        close_label.set_label(text);
        close.set_visible(true);
    } else {
        close.set_visible(false);
    }
}

fn paint_badge(label: &gtk::Label, state: ArchiveFreshness) {
    let text = manifest::badge_text(state);
    label.set_label(text);
    label.remove_css_class("success");
    label.remove_css_class("warning");
    label.remove_css_class("dim-label");
    let class = match state {
        ArchiveFreshness::Current => "success",
        ArchiveFreshness::OutOfDate => "warning",
        ArchiveFreshness::NotArchived => "dim-label",
    };
    label.add_css_class(class);
    label.update_property(&[gtk::accessible::Property::Label(text)]);
}

/// The main-menu badge. The popover binds it as `archive-freshness`.
#[must_use]
pub(crate) fn menu_badge() -> gtk::Label {
    gtk::Label::builder()
        .label(manifest::badge_text(ArchiveFreshness::NotArchived))
        .halign(gtk::Align::Start)
        .css_classes(["caption", "dim-label", "archive-freshness"])
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(12)
        .margin_end(12)
        .build()
}

/// In-menu badge above the Archive rows.
#[must_use]
pub(crate) fn row_badge() -> gtk::Label {
    gtk::Label::builder()
        .label(manifest::badge_text(ArchiveFreshness::NotArchived))
        .halign(gtk::Align::Start)
        .hexpand(true)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(8)
        .css_classes(["caption", "dim-label", "archive-freshness"])
        .build()
}

/// Remember the last applied state so a chrome sync does not flash the wrong label.
pub(crate) fn archive_state_cell() -> Rc<Cell<ArchiveFreshness>> {
    Rc::new(Cell::new(ArchiveFreshness::NotArchived))
}

#[cfg(test)]
mod tests {
    use gtk::gio;
    use gtk::prelude::MenuModelExt;

    use super::{refill_archive_section, FRESHNESS_BADGE_ID};
    use crate::pack::manifest::ArchiveFreshness;

    fn freshness_custom_count(section: &gio::Menu) -> usize {
        (0..section.n_items())
            .filter(|index| {
                section
                    .item_attribute_value(*index, "custom", None)
                    .is_some_and(|value| value.str() == Some(FRESHNESS_BADGE_ID))
            })
            .count()
    }

    #[test]
    fn refill_updates_actions_without_a_second_freshness_id() {
        let section = gio::Menu::new();
        refill_archive_section(&section, ArchiveFreshness::NotArchived);
        assert_eq!(freshness_custom_count(&section), 1);
        assert_eq!(section.n_items(), 5);
        refill_archive_section(&section, ArchiveFreshness::Current);
        assert_eq!(freshness_custom_count(&section), 1);
        assert_eq!(section.n_items(), 4);
        refill_archive_section(&section, ArchiveFreshness::OutOfDate);
        assert_eq!(freshness_custom_count(&section), 1);
        assert_eq!(section.n_items(), 5);
        let src = include_str!("archive_freshness.rs");
        let start = src.find("fn refill_archive_section").expect("refill");
        let end = src[start..]
            .find("fn request_archive_freshness")
            .expect("request");
        let body = &src[start..start + end];
        assert!(body.contains("n_items() > 1"));
        assert!(!body.contains("while section.n_items() > 0"));
    }

    #[test]
    fn freshness_icon_table_covers_idle_and_busy() {
        use super::{freshness_icon, ArchiveIconAction, ArchiveIconBusy};
        use crate::pack::manifest::ArchiveFreshness;

        let idle = [
            (
                ArchiveFreshness::NotArchived,
                "package-x-generic-symbolic",
                "Not archived",
                "dim-label",
                "Not archived",
                "Not archived. Archive",
                ArchiveIconAction::Archive,
            ),
            (
                ArchiveFreshness::OutOfDate,
                "software-update-available-symbolic",
                "Out of date",
                "warning",
                "Archive outdated",
                "Archive outdated. Update archive",
                ArchiveIconAction::Archive,
            ),
            (
                ArchiveFreshness::Current,
                "object-select-symbolic",
                "Current",
                "success",
                "Archive current",
                "Archive current. Open archived repositories",
                ArchiveIconAction::OpenArchives,
            ),
        ];
        for (state, icon, fallback, class, tip, a11y, action) in idle {
            let face = freshness_icon(state, None);
            assert_eq!(face.icon, icon);
            assert_eq!(face.fallback, fallback);
            assert!(face.fallback.is_ascii());
            assert_eq!(face.css_class, class);
            assert_eq!(face.tooltip, tip);
            assert_eq!(face.a11y, a11y);
            assert!(face.sensitive);
            assert_eq!(face.action, action);
            for busy in [ArchiveIconBusy::Checking, ArchiveIconBusy::Archiving] {
                let painted = freshness_icon(state, Some(busy));
                let expect = match busy {
                    ArchiveIconBusy::Checking => "Checking…",
                    ArchiveIconBusy::Archiving => "Archiving…",
                };
                assert_eq!(painted.icon, icon);
                assert_eq!(painted.fallback, fallback);
                assert_eq!(painted.css_class, "dim-label");
                assert_eq!(painted.tooltip, expect);
                assert_eq!(painted.a11y, expect);
                assert!(!painted.sensitive);
                assert_eq!(painted.action, ArchiveIconAction::None);
            }
        }
    }

    #[test]
    fn offer_reads_stored_state_not_icon_visibility() {
        use crate::pack::manifest::ArchiveFreshness;

        assert_eq!(
            super::archive_offer_label(Some(ArchiveFreshness::OutOfDate)),
            Some("Update Archive")
        );
        assert_eq!(
            super::archive_offer_label(Some(ArchiveFreshness::NotArchived)),
            Some("Archive")
        );
        assert_eq!(
            super::archive_offer_label(Some(ArchiveFreshness::Current)),
            None
        );
        assert_eq!(super::archive_offer_label(None), None);
        let picker = include_str!("library_picker.rs");
        let start = picker.find("fn archive_primary_offer").expect("offer");
        let end = picker[start..]
            .find("fn catalog_push_confirm_matches")
            .expect("next");
        let body = &picker[start..start + end];
        assert!(body.contains("archive_offer_label"));
        assert!(!body.contains("is_visible"));
        assert!(!body.contains("opacity"));
        let files = include_str!("files_changes.rs");
        let start = files.find("fn rm_archive_offer").expect("rm offer");
        let end = files[start..]
            .find("fn paint_github_sync_check_spin")
            .expect("next");
        let body = &files[start..start + end];
        assert!(body.contains("archive_offer_label"));
        assert!(!body.contains("is_visible"));
        assert!(!body.contains("opacity"));
    }

    #[test]
    fn archive_action_does_not_close() {
        let src = include_str!("archive_freshness.rs");
        let start = src
            .find("pub(crate) fn activate_archive_state")
            .expect("activate");
        let end = src[start..]
            .find("pub(crate) fn archive_icon_busy")
            .expect("busy");
        let body = &src[start..start + end];
        assert!(body.contains("present_archive_repository(reload, false)"));
        assert!(body.contains("show_archived_zip"));
        assert!(!body.contains("archive-close"));
        assert!(!body.contains(", true"));
        let button = src
            .find("pub(crate) fn archive_state_button")
            .expect("button");
        let button_end = src[button..]
            .find("pub(crate) struct PassiveArchiveMark")
            .expect("passive");
        let built = &src[button..button + button_end];
        assert!(built.contains("focusable(true)"));
        assert!(!built.contains("EventControllerKey"));
        let picker = include_str!("library_picker.rs");
        assert!(picker.contains("activate_archive_state"));
        assert!(picker.contains("Archived {name}"));
        assert!(!picker.contains("Archived {name}."));
        assert!(picker.contains("set_button_label(Some(\"Show\"))"));
        assert!(picker.contains("reload.archive_writing.set(true)"));
        assert!(picker.contains("reload.archive_writing.set(false)"));
        let auto = include_str!("archive_auto.rs");
        assert!(auto.contains("reload.archive_writing.set(true)"));
        assert!(auto.contains("reload.archive_writing.set(false)"));
        assert!(include_str!("mod.rs").contains("activate_archive_state"));
    }

    #[gtk::test]
    fn archive_icon_click_reports_the_painted_action_and_path() {
        use std::cell::RefCell;
        use std::path::PathBuf;
        use std::rc::Rc;

        use gtk::prelude::ButtonExt;

        use super::{paint_archive_state_button, ArchiveIconAction};
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let mark = super::archive_state_button();
        let log: Rc<RefCell<Vec<(ArchiveIconAction, Option<PathBuf>)>>> =
            Rc::new(RefCell::new(Vec::new()));
        let record = Rc::clone(&log);
        super::connect_archive_state_button(&mark, move |action, path| {
            record.borrow_mut().push((action, path));
        });
        let path = PathBuf::from("/projects/demo");
        let cases = [
            (ArchiveFreshness::NotArchived, ArchiveIconAction::Archive),
            (ArchiveFreshness::OutOfDate, ArchiveIconAction::Archive),
            (ArchiveFreshness::Current, ArchiveIconAction::OpenArchives),
        ];
        for (state, expect) in cases {
            log.borrow_mut().clear();
            paint_archive_state_button(&mark, state, None, Some(&path), true);
            mark.button.emit_clicked();
            assert_eq!(log.borrow().as_slice(), &[(expect, Some(path.clone()))]);
        }
    }

    #[gtk::test]
    fn archive_icon_click_can_repaint_the_same_mark() {
        use std::cell::RefCell;
        use std::path::{Path, PathBuf};
        use std::rc::Rc;

        use gtk::prelude::ButtonExt;

        use super::{paint_archive_state_button, ArchiveIconAction};
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let mark = super::archive_state_button();
        let again = mark.clone();
        let seen: Rc<RefCell<Option<(ArchiveIconAction, Option<PathBuf>)>>> =
            Rc::new(RefCell::new(None));
        let record = Rc::clone(&seen);
        super::connect_archive_state_button(&mark, move |action, path| {
            *record.borrow_mut() = Some((action, path));
            paint_archive_state_button(
                &again,
                ArchiveFreshness::Current,
                None,
                Some(Path::new("/projects/rewritten")),
                true,
            );
        });
        paint_archive_state_button(
            &mark,
            ArchiveFreshness::NotArchived,
            None,
            Some(Path::new("/projects/demo")),
            true,
        );
        mark.button.emit_clicked();
        assert_eq!(
            seen.borrow().clone(),
            Some((
                ArchiveIconAction::Archive,
                Some(PathBuf::from("/projects/demo"))
            ))
        );
        assert_eq!(
            mark.worktree.borrow().as_deref(),
            Some(Path::new("/projects/rewritten"))
        );
    }

    #[gtk::test]
    fn archive_button_follows_busy_and_keeps_its_slot() {
        use gtk::prelude::WidgetExt;

        use super::{paint_archive_state_button, ArchiveIconAction, ArchiveIconBusy};
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let mark = super::archive_state_button();
        let path = std::path::Path::new("/projects/demo");
        paint_archive_state_button(&mark, ArchiveFreshness::OutOfDate, None, Some(path), true);
        assert!(mark.button.is_sensitive());
        assert!(mark.button.is_focusable());
        assert_eq!(mark.action.get(), ArchiveIconAction::Archive);
        let (min, _, _, _) = mark.button.measure(gtk::Orientation::Horizontal, -1);
        assert!(min >= super::ARCHIVE_ICON_SLOT_PX, "click target {min}");
        let (tall, _, _, _) = mark.button.measure(gtk::Orientation::Vertical, -1);
        assert!(tall >= super::ARCHIVE_ICON_SLOT_PX);
        paint_archive_state_button(
            &mark,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Checking),
            Some(path),
            true,
        );
        assert!(!mark.button.is_sensitive());
        assert_eq!(mark.button.tooltip_text().as_deref(), Some("Checking…"));
        paint_archive_state_button(
            &mark,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
            Some(path),
            true,
        );
        assert!(!mark.button.is_sensitive());
        assert_eq!(mark.button.tooltip_text().as_deref(), Some("Archiving…"));
        paint_archive_state_button(&mark, ArchiveFreshness::Current, None, Some(path), true);
        assert!(mark.button.is_sensitive());
        assert_eq!(mark.action.get(), ArchiveIconAction::OpenArchives);
        let (slot_min, _, _, _) = mark.slot.measure(gtk::Orientation::Horizontal, -1);
        paint_archive_state_button(&mark, ArchiveFreshness::NotArchived, None, None, false);
        assert!(!mark.button.is_visible());
        let (hidden_min, _, _, _) = mark.slot.measure(gtk::Orientation::Horizontal, -1);
        assert!(slot_min >= 24 && hidden_min >= 24);
        assert_eq!(slot_min, hidden_min);
    }

    #[gtk::test]
    fn kind_row_keeps_the_slot_when_nothing_is_on_disk() {
        use gtk::prelude::WidgetExt;

        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind.set_text("On GitHub");
        assert!(card.kind.hexpands());
        assert!((card.kind.xalign() - 0.5).abs() < f32::EPSILON);
        assert!(card.archive.slot.is_visible());
        assert!(card.archive_spacer.is_visible());
        let (shown, _, _, _) = card.archive.slot.measure(gtk::Orientation::Horizontal, -1);
        card.archive.button.set_visible(false);
        let (hidden, _, _, _) = card.archive.slot.measure(gtk::Orientation::Horizontal, -1);
        assert!(shown >= 24 && hidden >= 24);
        assert_eq!(shown, hidden);
        assert!((card.kind.xalign() - 0.5).abs() < f32::EPSILON);
        card.kind.set_text("");
        assert!(!card.archive.slot.is_visible());
        assert!(!card.archive_spacer.is_visible());
    }

    #[gtk::test]
    fn selecting_the_current_zip_uses_the_row_name() {
        use gtk::prelude::WidgetExt;

        let list = gtk::ListBox::new();
        let row = gtk::ListBoxRow::new();
        row.set_widget_name("/archives/demo.zip");
        list.append(&row);
        let other = gtk::ListBoxRow::new();
        other.set_widget_name("/archives/other.zip");
        list.append(&other);
        super::super::library_picker::select_archive_zip(
            &list,
            std::path::Path::new("/archives/demo.zip"),
        );
        let selected = list.selected_row().expect("row");
        assert_eq!(selected.widget_name().as_str(), "/archives/demo.zip");
    }

    #[test]
    fn freshness_miss_leaves_the_stored_state() {
        use std::cell::RefCell;
        use std::path::PathBuf;

        let stored = RefCell::new(Some((
            PathBuf::from("/projects/open"),
            ArchiveFreshness::Current,
        )));
        super::remember_resolved(&stored, PathBuf::from("/projects/local"), None);
        let kept = stored.borrow().clone().expect("previous");
        assert_eq!(kept.0, PathBuf::from("/projects/open"));
        assert_eq!(kept.1, ArchiveFreshness::Current);
        super::remember_resolved(
            &stored,
            PathBuf::from("/projects/local"),
            Some(ArchiveFreshness::OutOfDate),
        );
        let next = stored.borrow().clone().expect("hit");
        assert_eq!(next.0, PathBuf::from("/projects/local"));
        assert_eq!(next.1, ArchiveFreshness::OutOfDate);
    }

    #[gtk::test]
    fn unopened_local_shows_its_freshness_and_keeps_the_path() {
        use std::collections::HashMap;
        use std::path::PathBuf;

        use gtk::prelude::WidgetExt;

        use super::{catalog_icon_path, paint_archive_state_button, ArchiveIconAction};
        use crate::pack::manifest::ArchiveFreshness;

        let local = PathBuf::from("/projects/notes");
        let opened = PathBuf::from("/projects/git-manager");
        let mut locals = HashMap::new();
        locals.insert("git-manager".to_string(), opened.clone());
        let path = catalog_icon_path(
            true,
            Some(local.clone()),
            None,
            &locals,
            Some(opened.clone()),
        );
        assert_eq!(path.as_deref(), Some(local.as_path()));
        assert!(
            catalog_icon_path(true, None, Some("missing"), &locals, Some(opened.clone())).is_none()
        );
        assert_eq!(
            catalog_icon_path(
                true,
                None,
                Some("Git-Manager"),
                &locals,
                Some(opened.clone())
            )
            .as_deref(),
            Some(opened.as_path())
        );
        assert!(catalog_icon_path(
            false,
            Some(local.clone()),
            None,
            &locals,
            Some(opened.clone())
        )
        .is_none());

        crate::theme::install_icons();
        let mark = super::archive_state_button();
        paint_archive_state_button(
            &mark,
            ArchiveFreshness::Current,
            None,
            path.as_deref(),
            true,
        );
        assert_eq!(mark.worktree.borrow().as_deref(), Some(local.as_path()));
        assert_ne!(mark.worktree.borrow().as_deref(), Some(opened.as_path()));
        assert_eq!(mark.action.get(), ArchiveIconAction::OpenArchives);
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive current")
        );
        assert!(mark.button.is_visible());
        assert!(mark.button.is_sensitive());
        assert!((mark.button.opacity() - 1.0).abs() < f64::EPSILON);
        assert!(mark.button.has_css_class("success"));
        assert!(!mark.image.has_css_class("dim-label"));
    }

    #[gtk::test]
    fn known_archive_icon_stays_put_while_rechecking() {
        use std::cell::RefCell;
        use std::path::PathBuf;
        use std::rc::Rc;

        use gtk::prelude::WidgetExt;

        use super::{paint_card_archive_icon, ArchiveIconBusy};
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let mark = super::archive_state_button();
        let path = PathBuf::from("/projects/notes");
        let stored = Rc::new(RefCell::new(None));
        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Checking),
        );
        assert_eq!(mark.button.tooltip_text().as_deref(), Some("Checking…"));
        assert!(!mark.button.is_sensitive());
        assert!(mark.button.is_visible());
        assert!((mark.button.opacity() - 1.0).abs() < f64::EPSILON);
        assert!(mark.button.has_css_class("dim-label"));
        assert!(!mark.image.has_css_class("dim-label"));
        assert_eq!(mark.worktree.borrow().as_deref(), Some(path.as_path()));

        *stored.borrow_mut() = Some((path.clone(), ArchiveFreshness::Current));
        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Checking),
        );
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive current")
        );
        assert!(mark.button.is_sensitive());
        assert!(mark.button.has_css_class("success"));
        assert!(!mark.button.has_css_class("dim-label"));

        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Archiving),
        );
        assert_eq!(mark.button.tooltip_text().as_deref(), Some("Archiving…"));
        assert!(!mark.button.is_sensitive());
        assert!(mark.button.has_css_class("dim-label"));
        assert!(!mark.image.has_css_class("dim-label"));

        let other = PathBuf::from("/projects/git-manager");
        *stored.borrow_mut() = Some((other, ArchiveFreshness::NotArchived));
        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Checking),
        );
        assert_eq!(mark.button.tooltip_text().as_deref(), Some("Checking…"));
        assert_eq!(mark.worktree.borrow().as_deref(), Some(path.as_path()));
    }

    #[gtk::test]
    fn passive_archive_mark_is_hoverable() {
        use gtk::prelude::WidgetExt;

        use crate::pack::manifest::ArchiveFreshness;

        let mark = super::passive_archive_mark();
        assert!(mark.root.can_target());
        assert!(!mark.root.can_focus());
        assert!(!mark.root.is_focusable());
        assert!(!mark.image.can_focus());
        assert!(!mark.image.is_focusable());
        super::paint_passive_archive_mark(&mark, Some(ArchiveFreshness::OutOfDate));
        assert!(mark.root.is_visible());
        assert_eq!(
            mark.root.tooltip_text().as_deref(),
            Some("Archive outdated")
        );
        assert_eq!(
            mark.image.tooltip_text().as_deref(),
            Some("Archive outdated")
        );
        assert!(mark.image.has_css_class("warning"));
        super::paint_passive_archive_mark(&mark, Some(ArchiveFreshness::NotArchived));
        assert!(mark.image.has_css_class("dim-label"));
        assert_eq!(mark.image.tooltip_text().as_deref(), Some("Not archived"));
    }

    #[gtk::test]
    fn shared_card_minimum_fits_repository_management() {
        use gtk::prelude::WidgetExt;

        let provider = gtk::CssProvider::new();
        provider.load_from_string(include_str!("../../../data/theme-selector.css"));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.title.set_text("demo");
        card.kind.set_text("Private · On device");
        let limit = super::super::sidebar::SIDEBAR_MIN as i32
            - super::super::library_picker::REPO_CARD_PADDING * 2;
        assert_eq!(limit, 216);
        let (min, _, _, _) = card.root.measure(gtk::Orientation::Horizontal, -1);
        assert!(min > 0, "shared card did not measure");
        assert!(
            min <= limit,
            "shared card minimum {min}px is wider than the {limit}px Repository Management content"
        );
    }
}
