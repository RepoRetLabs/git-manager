//! Archive freshness badges and state-driven Archive labels.
//!
//! The hash runs off the GTK thread. Labels change. Close behavior does not.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::*;

use super::library_picker::{catalog_unlinked_preview_path, repo_action_target};
use super::session::HistoryReload;
use crate::library;
use crate::pack::manifest::{self, ArchiveFreshness};
use crate::settings;

/// Click target reserved on the kind row. The icon drawn inside it is 16px.
pub(crate) const ARCHIVE_ICON_SLOT_PX: i32 = 24;
pub(crate) const ARCHIVE_ICON_PX: i32 = 16;

/// Why the icon is dim. A resolved icon still opens its own popover. Absent means idle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveIconBusy {
    Checking,
    Archiving,
}

/// What a click on the icon runs. [`ArchiveIconAction::None`] does not run.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveIconAction {
    None,
    /// Open this icon's archive popover.
    Options,
}

/// One painted face of the archive icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArchiveIconFace {
    pub icon: &'static str,
    pub fallback: &'static str,
    pub css_class: &'static str,
    pub tooltip: &'static str,
    pub a11y: &'static str,
    /// Status only. The passive mark never says to click.
    pub passive_tooltip: &'static str,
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
    let (icon, idle_class, passive) = match state {
        ArchiveFreshness::NotArchived => (
            "package-x-generic-symbolic",
            "dim-label",
            "Archive status: not archived",
        ),
        ArchiveFreshness::OutOfDate => (
            "software-update-available-symbolic",
            "warning",
            "Archive status: outdated",
        ),
        ArchiveFreshness::Current => (
            "object-select-symbolic",
            "success",
            "Archive status: current",
        ),
    };
    let fallback = manifest::badge_text(state);
    let (css_class, tooltip) = match busy {
        Some(ArchiveIconBusy::Checking) => (
            "dim-label",
            "Archive status: checking. Click for archive options",
        ),
        Some(ArchiveIconBusy::Archiving) => (
            "dim-label",
            "Archive status: archiving. Click for archive options",
        ),
        None => match state {
            ArchiveFreshness::NotArchived => (
                idle_class,
                "Archive status: not archived. Click for archive options",
            ),
            ArchiveFreshness::OutOfDate => (
                idle_class,
                "Archive status: outdated. Click for archive options",
            ),
            ArchiveFreshness::Current => (
                idle_class,
                "Archive status: current. Click for archive options",
            ),
        },
    };
    let passive_tooltip = match busy {
        Some(ArchiveIconBusy::Checking) => "Archive status: checking…",
        Some(ArchiveIconBusy::Archiving) => "Archive status: archiving…",
        None => passive,
    };
    ArchiveIconFace {
        icon,
        fallback,
        css_class,
        tooltip,
        a11y: tooltip,
        passive_tooltip,
        sensitive: true,
        action: ArchiveIconAction::Options,
    }
}

/// Primary-button label for a stored freshness value.
///
/// `None` means the worktree has not resolved yet. Visibility of the icon
/// is not an input: a hidden icon with [`ArchiveFreshness::NotArchived`] still
/// returns [`crate::pack::manifest::ARCHIVE_FIRST_LABEL`], and
/// [`ArchiveFreshness::OutOfDate`] still returns
/// [`crate::pack::manifest::ARCHIVE_UPDATE_LABEL`].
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
    pub menu: super::card_archive_menu::CardArchiveMenu,
    pub popover: gtk::Popover,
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
    let popover = gtk::Popover::builder().has_arrow(true).build();
    let (rows, menu) = super::card_archive_menu::build_card_archive_section(&popover);
    popover.set_child(Some(&rows));
    popover.set_parent(&button);
    let popover_drop = popover.clone();
    button.connect_destroy(move |_| {
        if popover_drop.parent().is_some() {
            popover_drop.unparent();
        }
    });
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
        menu,
        popover,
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

pub(crate) fn archive_icon_busy(
    reload: &HistoryReload,
    path: Option<&Path>,
) -> Option<ArchiveIconBusy> {
    let archiving = path.is_some_and(|path| {
        reload.repo_busy.kind(path) == Some(super::repo_busy::BusyKind::Archiving)
    });
    if archiving {
        Some(ArchiveIconBusy::Archiving)
    } else if reload.archive_freshness_inflight.get() {
        Some(ArchiveIconBusy::Checking)
    } else {
        None
    }
}

pub(crate) fn repaint_stored_archive_icons(reload: &HistoryReload) {
    let pane = reload.github_catalog_pane.borrow().clone();
    if let Some(pane) = pane {
        let worktree = catalog_worktree(reload);
        let busy = archive_icon_busy(reload, worktree.as_deref());
        paint_card_archive_icon(
            &pane.freshness,
            &pane.stored_freshness,
            worktree.as_deref(),
            busy,
        );
    }
    let opened = reload.opened_repo.borrow().clone();
    let busy = archive_icon_busy(reload, opened.as_deref());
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
    let stored = stored.borrow().clone();
    let (state, painted_busy, path, resolved) = match (worktree, stored.as_ref()) {
        (Some(path), Some((have, state))) if have == path => {
            (*state, known_busy(busy), Some(path), true)
        }
        (Some(path), _) => {
            let overlay = match busy {
                Some(ArchiveIconBusy::Archiving) => Some(ArchiveIconBusy::Archiving),
                _ => Some(ArchiveIconBusy::Checking),
            };
            (ArchiveFreshness::NotArchived, overlay, Some(path), true)
        }
        (None, _) => (ArchiveFreshness::NotArchived, None, None, false),
    };
    paint_archive_state_button(mark, state, painted_busy, path, resolved);
    super::card_archive_menu::paint_card_archive_menu(&mark.menu, state, painted_busy);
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
    mark.root.set_tooltip_text(Some(face.passive_tooltip));
    mark.image.set_tooltip_text(Some(face.passive_tooltip));
    mark.fallback.set_tooltip_text(Some(face.passive_tooltip));
    let name = [gtk::accessible::Property::Label(face.passive_tooltip)];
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
    let can = action.is_some() && !reload.export_busy.get();
    let labels = manifest::action_labels(action_state);
    reload
        .archive_action
        .set_enabled(can && labels.archive.is_some());
    reload
        .archive_close_action
        .set_enabled(can && labels.close.is_some());
    reload
        .delete_repository
        .set_enabled(super::repo_delete::delete_repository_enabled(
            action.is_some(),
            reload.export_busy.get(),
        ));

    let pane = reload.github_catalog_pane.borrow().clone();
    if let Some(pane) = pane {
        let worktree = catalog_worktree(reload);
        if let Some(path) = worktree.clone() {
            let state = map.get(path.as_path()).copied();
            remember_resolved(&pane.stored_freshness, path, state);
        }
        let busy = archive_icon_busy(reload, worktree.as_deref());
        paint_card_archive_icon(
            &pane.freshness,
            &pane.stored_freshness,
            worktree.as_deref(),
            busy,
        );
    }

    let home = &reload.github_home;
    let opened = reload.opened_repo.borrow().clone();
    if let Some(path) = opened.clone() {
        if let Some(state) = map.get(path.as_path()).copied() {
            *home.stored_freshness.borrow_mut() = Some((path, state));
        }
    }
    let busy = archive_icon_busy(reload, opened.as_deref());
    paint_card_archive_icon(
        &home.account_freshness,
        &home.stored_freshness,
        opened.as_deref(),
        busy,
    );

    let center = reload.github_archive_center.borrow().clone();
    if let Some(center) = center {
        let projects = settings::load_projects_folder(reload.settings.as_ref());
        let state = archive_center_worktree(reload, projects.as_deref())
            .and_then(|path| map.get(path.as_path()).copied());
        paint_passive_archive_mark(&center.freshness, state);
        super::library_picker::refresh_restore_offer(reload);
    }
    let catalog_open = reload.github_catalog_pane.borrow().is_some();
    if action.is_some() || catalog_open {
        super::center_panel::paint_center_selection(reload);
    }
    let status = reload.changes.last.borrow().clone();
    super::files_changes::sync_github_publish_bar(reload, status.as_ref());
}

/// Remember the last applied state so a chrome sync does not flash the wrong label.
pub(crate) fn archive_state_cell() -> Rc<Cell<ArchiveFreshness>> {
    Rc::new(Cell::new(ArchiveFreshness::NotArchived))
}

#[cfg(test)]
mod tests {
    use crate::pack::manifest::ArchiveFreshness;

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
                "Archive status: not archived. Click for archive options",
                "Archive status: not archived",
            ),
            (
                ArchiveFreshness::OutOfDate,
                "software-update-available-symbolic",
                "Out of date",
                "warning",
                "Archive status: outdated. Click for archive options",
                "Archive status: outdated",
            ),
            (
                ArchiveFreshness::Current,
                "object-select-symbolic",
                "Current",
                "success",
                "Archive status: current. Click for archive options",
                "Archive status: current",
            ),
        ];
        for (state, icon, fallback, class, tip, passive) in idle {
            let face = freshness_icon(state, None);
            assert_eq!(face.icon, icon);
            assert_eq!(face.fallback, fallback);
            assert!(face.fallback.is_ascii());
            assert_eq!(face.css_class, class);
            assert_eq!(face.tooltip, tip);
            assert_eq!(face.a11y, tip);
            assert_eq!(face.passive_tooltip, passive);
            assert!(!face.passive_tooltip.contains("Click"));
            assert!(face.sensitive);
            assert_eq!(face.action, ArchiveIconAction::Options);
            for busy in [ArchiveIconBusy::Checking, ArchiveIconBusy::Archiving] {
                let painted = freshness_icon(state, Some(busy));
                let expect = match busy {
                    ArchiveIconBusy::Checking => {
                        "Archive status: checking. Click for archive options"
                    }
                    ArchiveIconBusy::Archiving => {
                        "Archive status: archiving. Click for archive options"
                    }
                };
                assert_eq!(painted.icon, icon);
                assert_eq!(painted.fallback, fallback);
                assert_eq!(painted.css_class, "dim-label");
                assert_eq!(painted.tooltip, expect);
                assert_eq!(painted.a11y, expect);
                assert!(!painted.passive_tooltip.contains("Click"));
                assert!(painted.sensitive);
                assert_eq!(painted.action, ArchiveIconAction::Options);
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
            Some("Archive locally")
        );
        assert_eq!(
            super::archive_offer_label(Some(ArchiveFreshness::Current)),
            None
        );
        assert_eq!(super::archive_offer_label(None), None);
        let facts = include_str!("repo_facts.rs");
        let start = facts.find("fn repo_archive_offer").expect("offer");
        let body = &facts[start..];
        assert!(body.contains("archive_offer_label"));
        assert!(!body.contains("is_visible"));
        assert!(!body.contains("opacity"));
        let picker = include_str!("library_picker.rs");
        let files = include_str!("files_changes.rs");
        assert!(picker.contains("repo_archive_offer"));
        assert!(files.contains("repo_archive_offer"));
        assert!(!picker.contains("fn rm_archive_offer"));
        assert!(!files.contains("fn rm_archive_offer"));
    }

    #[test]
    fn archive_action_does_not_close() {
        let src = include_str!("archive_freshness.rs");
        let button = src
            .find("pub(crate) fn archive_state_button")
            .expect("button");
        let button_end = src[button..]
            .find("pub(crate) struct PassiveArchiveMark")
            .expect("passive");
        let built = &src[button..button + button_end];
        assert!(built.contains("focusable(true)"));
        assert!(!built.contains("EventControllerKey"));
        for host in [include_str!("library_picker.rs"), include_str!("mod.rs")] {
            let start = host.find("connect_archive_state_button").expect("connect");
            let body = &host[start..start + 700];
            assert!(body.contains("idle_add_local_once"));
            assert!(body.contains("archive_popover::popup"));
            assert!(!body.contains("activate_archive_state"));
        }
        let picker = include_str!("library_picker.rs");
        assert!(picker.contains("Archived {name}"));
        assert!(!picker.contains("Archived {name}."));
        assert!(picker.contains("set_button_label(Some(\"Show\"))"));
        assert!(picker.contains("reload.archive_writing.set(true)"));
        assert!(picker.contains("reload.archive_writing.set(false)"));
        let auto = include_str!("archive_auto.rs");
        assert!(auto.contains("reload.archive_writing.set(true)"));
        assert!(auto.contains("reload.archive_writing.set(false)"));
        assert!(!include_str!("mod.rs").contains("activate_archive_state"));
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
            (ArchiveFreshness::NotArchived, ArchiveIconAction::Options),
            (ArchiveFreshness::OutOfDate, ArchiveIconAction::Options),
            (ArchiveFreshness::Current, ArchiveIconAction::Options),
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
                ArchiveIconAction::Options,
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
        assert_eq!(mark.action.get(), ArchiveIconAction::Options);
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
        assert!(mark.button.is_sensitive());
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: checking. Click for archive options")
        );
        paint_archive_state_button(
            &mark,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
            Some(path),
            true,
        );
        assert!(mark.button.is_sensitive());
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: archiving. Click for archive options")
        );
        paint_archive_state_button(&mark, ArchiveFreshness::Current, None, Some(path), true);
        assert!(mark.button.is_sensitive());
        assert_eq!(mark.action.get(), ArchiveIconAction::Options);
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
        assert!(card.archive.slot.is_visible());
        let balance = card.kind.prev_sibling().expect("spacer");
        assert!(balance.is_visible(), "spacer shows with the slot");
        let (shown, _, _, _) = card.archive.slot.measure(gtk::Orientation::Horizontal, -1);
        let (balance_shown, _, _, _) = balance.measure(gtk::Orientation::Horizontal, -1);
        card.archive.button.set_visible(false);
        let (hidden, _, _, _) = card.archive.slot.measure(gtk::Orientation::Horizontal, -1);
        assert!(
            shown >= 24 && hidden >= 24,
            "slot keeps 24 when the button hides"
        );
        assert_eq!(shown, hidden);
        assert!(balance_shown >= 24, "spacer matches the slot");
        card.kind.set_text("");
        assert!(!card.archive.slot.is_visible(), "empty kind hides the slot");
        assert!(!balance.is_visible(), "empty kind hides the spacer");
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
        assert_eq!(mark.action.get(), ArchiveIconAction::Options);
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: current. Click for archive options")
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
        let menu = mark.menu.clone();
        let path = PathBuf::from("/projects/notes");
        let stored = Rc::new(RefCell::new(None));
        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Checking),
        );
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: checking. Click for archive options")
        );
        assert_eq!(menu.status.label().as_str(), "Archive status: checking…");
        assert!(mark.button.is_sensitive());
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
            Some("Archive status: current. Click for archive options")
        );
        assert_eq!(menu.status.label().as_str(), "Archive status: current");
        assert!(mark.button.is_sensitive());
        assert!(mark.button.has_css_class("success"));
        assert!(!mark.button.has_css_class("dim-label"));

        paint_card_archive_icon(
            &mark,
            &stored,
            Some(path.as_path()),
            Some(ArchiveIconBusy::Archiving),
        );
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: archiving. Click for archive options")
        );
        assert_eq!(menu.status.label().as_str(), "Archive status: archiving…");
        assert!(mark.button.is_sensitive());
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
        assert_eq!(
            mark.button.tooltip_text().as_deref(),
            Some("Archive status: checking. Click for archive options")
        );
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
            Some("Archive status: outdated")
        );
        assert_eq!(
            mark.image.tooltip_text().as_deref(),
            Some("Archive status: outdated")
        );
        assert!(!mark.root.tooltip_text().unwrap().contains("Click"));
        assert!(mark.image.has_css_class("warning"));
        super::paint_passive_archive_mark(&mark, Some(ArchiveFreshness::NotArchived));
        assert!(mark.image.has_css_class("dim-label"));
        assert_eq!(
            mark.image.tooltip_text().as_deref(),
            Some("Archive status: not archived")
        );
        assert!(!mark.image.tooltip_text().unwrap().contains("Click"));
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
        let limit = super::super::repo_card::repo_management_content_width(888);
        assert_eq!(limit, 215);
        let (min, _, _, _) = card.root.measure(gtk::Orientation::Horizontal, -1);
        assert!(min > 0, "shared card did not measure");
        assert!(
            min <= limit,
            "shared card minimum {min}px is wider than the {limit}px Repository Management content"
        );
    }

    #[gtk::test]
    fn archive_icon_click_opens_the_archive_section() {
        let _windows = crate::test_support::window_permit();
        use std::cell::RefCell;
        use std::path::PathBuf;
        use std::rc::Rc;

        use gtk::gio::prelude::ActionMapExt;
        use gtk::prelude::{ButtonExt, GtkWindowExt, WidgetExt};

        use super::super::card_archive_menu::{
            archive_focus_target, archive_menu_view, ArchiveFocusTarget,
        };
        use super::{paint_archive_state_button, ArchiveIconAction, ArchiveIconBusy};
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind.set_text("Private · On device");
        card.icon_menu.set_visible(true);
        let mark = card.archive.clone();
        super::connect_archive_state_button(&card.archive, move |action, _path| {
            if action != ArchiveIconAction::Options {
                return;
            }
            let mark = mark.clone();
            gtk::glib::idle_add_local_once(move || super::super::archive_popover::popup(&mark));
        });
        let group = gtk::gio::SimpleActionGroup::new();
        group.add_action(&gtk::gio::SimpleAction::new("archive", None));
        group.add_action(&gtk::gio::SimpleAction::new("archive-close", None));
        group.add_action(&gtk::gio::SimpleAction::new("export-repository", None));
        group.add_action(&gtk::gio::SimpleAction::new("delete-repository", None));
        let window = gtk::Window::new();
        window.insert_action_group("win", Some(&group));
        window.set_child(Some(&card.root));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        let path = PathBuf::from("/projects/demo");
        let stored = Rc::new(RefCell::new(Some((
            path.clone(),
            ArchiveFreshness::OutOfDate,
        ))));
        super::paint_card_archive_icon(&card.archive, &stored, Some(path.as_path()), None);
        card.archive.button.emit_clicked();
        pump_until(|| card.archive.popover.is_mapped());
        assert!(card.archive.popover.is_mapped());
        assert!(!card.icon_menu.is_active());
        let view = archive_menu_view(ArchiveFreshness::OutOfDate, None);
        assert_eq!(archive_focus_target(&view), ArchiveFocusTarget::Archive);
        let focused = window.focus();
        assert!(focused.is_some_and(|widget| widget == card.archive.menu.archive));
        paint_archive_state_button(
            &card.archive,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
            Some(path.as_path()),
            true,
        );
        super::super::card_archive_menu::paint_card_archive_menu(
            &card.archive.menu,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
        );
        assert!(card.archive.button.is_sensitive());
        card.archive.button.emit_clicked();
        pump_until(|| card.archive.popover.is_mapped());
        assert!(card.archive.popover.is_mapped());
        assert_eq!(
            card.archive.menu.status.label().as_str(),
            "Archive status: archiving…"
        );
        let _window = window;
    }

    #[gtk::test]
    fn archive_icon_states_do_not_move_the_kind_row() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::{GtkWindowExt, WidgetExt};

        use super::ArchiveIconBusy;
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind.set_text("Private · On device");
        let window = gtk::Window::new();
        window.set_default_size(299, 700);
        window.set_child(Some(&card.root));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        drain_main();
        let path = std::path::Path::new("/projects/demo");
        let kind_row = card.kind.parent().expect("kind row");
        let steps = [
            (ArchiveFreshness::NotArchived, None),
            (
                ArchiveFreshness::NotArchived,
                Some(ArchiveIconBusy::Checking),
            ),
            (
                ArchiveFreshness::OutOfDate,
                Some(ArchiveIconBusy::Archiving),
            ),
            (ArchiveFreshness::Current, None),
        ];
        let mut widths = Vec::new();
        let mut ys = Vec::new();
        let mut xs = Vec::new();
        for (state, busy) in steps {
            super::paint_archive_state_button(&card.archive, state, busy, Some(path), true);
            super::super::card_archive_menu::paint_card_archive_menu(
                &card.archive.menu,
                state,
                busy,
            );
            drain_main();
            let (width, _, _, _) = card.archive.slot.measure(gtk::Orientation::Horizontal, -1);
            let y = kind_row
                .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
                .expect("kind row")
                .y();
            let slot_x = card
                .archive
                .slot
                .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
                .expect("slot")
                .x();
            widths.push(width);
            ys.push(y);
            xs.push(slot_x);
        }
        assert!(widths[0] >= 24);
        assert!(widths.iter().all(|width| *width == widths[0]));
        assert!(ys.iter().all(|y| (*y - ys[0]).abs() < f32::EPSILON));
        assert!(xs.iter().all(|x| (*x - xs[0]).abs() < f32::EPSILON));
        let _window = window;
    }

    fn drain_main() {
        let ctx = gtk::glib::MainContext::default();
        for _ in 0..40 {
            while ctx.pending() {
                let _ = ctx.iteration(false);
            }
        }
    }

    fn pump_until(mut ready: impl FnMut() -> bool) {
        let ctx = gtk::glib::MainContext::default();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(2000);
        let wake = gtk::glib::timeout_add_local(std::time::Duration::from_millis(16), || {
            gtk::glib::ControlFlow::Continue
        });
        while std::time::Instant::now() < end {
            if ready() {
                wake.remove();
                return;
            }
            let _ = ctx.iteration(true);
        }
        wake.remove();
    }

    fn install_card_css() {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(include_str!("../../../data/theme-selector.css"));
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    }

    fn present_card(window: &gtk::Window) {
        use gtk::prelude::GtkWindowExt;

        window.set_decorated(false);
        window.present();
        let ctx = gtk::glib::MainContext::default();
        let end = std::time::Instant::now() + std::time::Duration::from_millis(280);
        while std::time::Instant::now() < end {
            let _ = ctx.iteration(false);
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
    }

    fn host_card(card: &gtk::Box) -> crate::test_support::TestWindow {
        use gtk::prelude::{GtkWindowExt, WidgetExt};

        let host = gtk::ScrolledWindow::builder()
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .child(card)
            .build();
        host.set_size_request(299, 700);
        let window = gtk::Window::new();
        window.set_default_size(299, 700);
        window.set_child(Some(&host));
        present_card(&window);
        crate::test_support::TestWindow::adopt(window)
    }

    #[gtk::test]
    fn kind_text_is_centred() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::WidgetExt;

        use super::super::repo_card::{
            place_repo_card_page, RepoCardSlot, REPO_CARD_CONTENT_WIDTH,
        };

        install_card_css();
        for slot in [RepoCardSlot::Management, RepoCardSlot::Center] {
            let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
            let card = super::super::repo_card::build_repo_card(&about);
            card.kind.set_text("Local");
            card.root.set_width_request(REPO_CARD_CONTENT_WIDTH);
            place_repo_card_page(&card.root, slot);
            let window = host_card(&card.root);
            let origin = card
                .kind
                .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
                .expect("kind");
            let text_mid = origin.x() + (card.kind.width() as f32 / 2.0);
            let card_mid = card.root.width() as f32 / 2.0;
            assert!(
                (text_mid - card_mid).abs() <= 1.0,
                "{slot:?} text {text_mid} card {card_mid} width {}",
                card.root.width()
            );
            drop(window);
        }
    }

    #[gtk::test]
    fn kind_row_stays_24_with_icon_after_text() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::WidgetExt;

        install_card_css();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind.set_text("Private · On device");
        let window = host_card(&card.root);
        let kind_row = card.kind.parent().expect("group").parent().expect("row");
        assert_eq!(
            kind_row.height(),
            super::super::repo_card::REPO_CARD_KIND_PX
        );
        let label_at = card
            .kind
            .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
            .expect("label");
        let slot_at = card
            .archive
            .slot
            .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
            .expect("slot");
        let label_right = label_at.x() + card.kind.width() as f32;
        let gap = slot_at.x() - label_right;
        assert!(slot_at.x() + 0.5 >= label_right);
        assert!(gap.abs() < 1.0, "gap {gap}");
        let _window = window;
    }

    #[gtk::test]
    fn archive_state_does_not_move_the_icon() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::WidgetExt;

        use super::ArchiveIconBusy;
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        install_card_css();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind.set_text("Private · On device");
        let window = host_card(&card.root);
        let path = std::path::Path::new("/projects/demo");
        let steps = [
            (ArchiveFreshness::NotArchived, None, true),
            (
                ArchiveFreshness::NotArchived,
                Some(ArchiveIconBusy::Checking),
                true,
            ),
            (
                ArchiveFreshness::OutOfDate,
                Some(ArchiveIconBusy::Archiving),
                true,
            ),
            (ArchiveFreshness::OutOfDate, None, true),
            (ArchiveFreshness::Current, None, true),
            (ArchiveFreshness::NotArchived, None, false),
        ];
        let mut places = Vec::new();
        for (state, busy, resolved) in steps {
            let worktree = resolved.then_some(path);
            super::paint_archive_state_button(&card.archive, state, busy, worktree, resolved);
            super::super::card_archive_menu::paint_card_archive_menu(
                &card.archive.menu,
                state,
                busy,
            );
            drain_main();
            let at = card
                .archive
                .slot
                .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
                .expect("slot");
            places.push((at.x(), at.y()));
        }
        assert!(places.iter().all(|place| {
            (place.0 - places[0].0).abs() < f32::EPSILON
                && (place.1 - places[0].1).abs() < f32::EPSILON
        }));
        let _window = window;
    }

    #[gtk::test]
    fn long_kind_ellipsizes_and_icon_stays() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::WidgetExt;

        install_card_css();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.kind
            .set_text(&"Private repository on this computer ".repeat(8));
        let window = host_card(&card.root);
        let (_, natural, _, _) = card.kind.measure(gtk::Orientation::Horizontal, -1);
        assert!(card.kind.width() > 0);
        assert!(
            card.kind.width() < natural,
            "label {} natural {natural}",
            card.kind.width()
        );
        assert!(card.archive.slot.is_mapped());
        let at = card
            .archive
            .slot
            .compute_point(&card.root, &gtk::graphene::Point::new(0.0, 0.0))
            .expect("slot");
        let end_x = at.x() + card.archive.slot.width() as f32;
        let end_y = at.y() + card.archive.slot.height() as f32;
        assert!(at.x() >= -0.5 && at.y() >= -0.5);
        assert!(end_x <= card.root.width() as f32 + 0.5);
        assert!(end_y <= card.root.height() as f32 + 0.5);
        let _window = window;
    }

    #[gtk::test]
    fn overflow_has_no_archive_items() {
        use gtk::glib::object::Cast;
        use gtk::prelude::{ActionableExt, PopoverExt, WidgetExt};

        let menu = super::super::library_picker::repo_icon_overflow();
        let rows = menu.popover().expect("popover").child().expect("rows");
        let mut child = rows.first_child();
        let mut labels = Vec::new();
        while let Some(widget) = child {
            assert!(widget.downcast_ref::<gtk::CheckButton>().is_none());
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                assert!(!label.label().contains("Archive status"));
            }
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                let text = button_row_label(button);
                assert!(!matches!(
                    text.as_str(),
                    "Archive locally" | "Update Archive" | "Archive & Close" | "Open Archive"
                ));
                let action = button.action_name().map(|name| name.to_string());
                assert!(!matches!(
                    action.as_deref(),
                    Some("win.archive" | "win.archive-close")
                ));
                labels.push(text);
            } else if widget.downcast_ref::<gtk::Separator>().is_some() {
                labels.push("separator".to_string());
            }
            walk_no_archive(&widget);
            child = widget.next_sibling();
        }
        assert_eq!(
            labels,
            vec![
                "Change icon".to_string(),
                "Icon AI Prompt".to_string(),
                "Icon Info".to_string(),
                "separator".to_string(),
                "Export…".to_string(),
                "Show in Files".to_string(),
                "Delete Repository…".to_string(),
            ]
        );
    }

    fn walk_no_archive(widget: &gtk::Widget) {
        use gtk::glib::object::Cast;
        use gtk::prelude::{ActionableExt, WidgetExt};

        let mut child = widget.first_child();
        while let Some(widget) = child {
            assert!(widget.downcast_ref::<gtk::CheckButton>().is_none());
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                assert!(!label.label().contains("Archive status"));
            }
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                let text = button_row_label(button);
                assert!(!matches!(
                    text.as_str(),
                    "Archive locally" | "Update Archive" | "Archive & Close" | "Open Archive"
                ));
                let action = button.action_name().map(|name| name.to_string());
                assert!(!matches!(
                    action.as_deref(),
                    Some("win.archive" | "win.archive-close")
                ));
            }
            walk_no_archive(&widget);
            child = widget.next_sibling();
        }
    }

    fn button_row_label(button: &gtk::Button) -> String {
        use gtk::glib::object::Cast;
        use gtk::prelude::{ButtonExt, WidgetExt};

        let Some(row) = button.child() else {
            return String::new();
        };
        let mut child = row.first_child();
        while let Some(widget) = child {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                return label.label().to_string();
            }
            child = widget.next_sibling();
        }
        String::new()
    }

    #[gtk::test]
    fn archive_popover_contents_in_order() {
        use gtk::glib::object::Cast;
        use gtk::prelude::{CheckButtonExt, OrientableExt, PopoverExt, WidgetExt};

        use super::ArchiveIconBusy;
        use crate::pack::manifest::ArchiveFreshness;

        crate::theme::install_icons();
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        let rows = card.archive.popover.child().expect("rows");
        let status_row = rows.first_child().expect("status row");
        let status_box = status_row
            .downcast_ref::<gtk::Box>()
            .expect("horizontal status row");
        assert_eq!(status_box.orientation(), gtk::Orientation::Horizontal);
        let status = status_box.first_child().expect("status");
        let status = status.downcast_ref::<gtk::Label>().expect("status label");
        assert!(!status.has_css_class("caption"));
        assert!(!status.has_css_class("dim-label"));
        assert!(status.label().starts_with("Archive status:"));
        assert!(status.next_sibling().is_none());
        let auto_row = status_row.next_sibling().expect("auto row");
        let auto_box = auto_row.downcast_ref::<gtk::Box>().expect("auto row box");
        let auto_label = auto_box.first_child().expect("auto label");
        let auto_label = auto_label.downcast_ref::<gtk::Label>().expect("label");
        assert_eq!(auto_label.label().as_str(), "Auto-update:");
        assert_eq!(status.css_classes(), auto_label.css_classes());
        let check = auto_label.next_sibling().expect("check");
        let check = check.downcast_ref::<gtk::CheckButton>().expect("check");
        assert!(check.label().as_deref().unwrap_or("").is_empty());
        assert!(!check.has_css_class("archive-auto-check"));
        assert!(accessible_label_is(check, "Auto-update"));
        assert!(check.next_sibling().is_none());
        let archive = auto_row.next_sibling().expect("archive");
        let close = archive.next_sibling().expect("close");
        let open = close.next_sibling().expect("open");
        assert!(open.next_sibling().is_none());
        assert_eq!(
            button_row_label(archive.downcast_ref::<gtk::Button>().expect("archive")),
            "Archive locally"
        );
        assert_eq!(
            button_row_label(close.downcast_ref::<gtk::Button>().expect("close")),
            "Archive & Close"
        );
        assert_eq!(
            button_row_label(open.downcast_ref::<gtk::Button>().expect("open")),
            "Open Archive"
        );
        let path = std::path::Path::new("/projects/demo");
        super::paint_archive_state_button(
            &card.archive,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
            Some(path),
            true,
        );
        super::super::card_archive_menu::paint_card_archive_menu(
            &card.archive.menu,
            ArchiveFreshness::OutOfDate,
            Some(ArchiveIconBusy::Archiving),
        );
        assert!(!card.archive.menu.archive.is_sensitive());
        assert!(!card.archive.menu.close.is_sensitive());
        assert!(!card.archive.menu.open.is_sensitive());
        assert!(card.archive.button.is_sensitive());
    }

    #[gtk::test]
    fn auto_row_follows_status_row() {
        use gtk::glib::object::Cast;
        use gtk::prelude::{CheckButtonExt, PopoverExt, WidgetExt};

        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        let rows = card.archive.popover.child().expect("rows");
        let status_row = rows.first_child().expect("status row");
        let status = status_row
            .first_child()
            .expect("status")
            .downcast::<gtk::Label>()
            .expect("status label");
        let auto_row = status_row.next_sibling().expect("auto row");
        let auto_label = auto_row
            .first_child()
            .expect("auto label")
            .downcast::<gtk::Label>()
            .expect("auto label");
        assert_eq!(auto_label.label().as_str(), "Auto-update:");
        assert_eq!(status.css_classes(), auto_label.css_classes());
        let check = auto_label
            .next_sibling()
            .expect("check")
            .downcast::<gtk::CheckButton>()
            .expect("check");
        assert!(check.label().as_deref().unwrap_or("").is_empty());
        assert!(accessible_label_is(&check, "Auto-update"));
        let css = include_str!("../../../data/theme-selector.css");
        assert!(!css.contains("checkbutton.archive-auto-check"));
        assert!(!css.contains("archive-auto-check check"));
    }

    fn accessible_label_is(
        widget: &impl gtk::glib::object::IsA<gtk::Widget>,
        expected: &str,
    ) -> bool {
        use gtk::glib::object::Cast;
        use gtk::glib::translate::ToGlibPtr;
        let expected = std::ffi::CString::new(expected).expect("label");
        let widget_ref: &gtk::Widget = widget.upcast_ref();
        let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget_ref);
        unsafe {
            let msg = gtk::ffi::gtk_test_accessible_check_property(
                stash.0.cast(),
                gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
                expected.as_ptr(),
            );
            let matched = msg.is_null();
            if !matched {
                gtk::glib::ffi::g_free(msg.cast());
            }
            matched
        }
    }

    #[gtk::test]
    fn auto_update_default_off() {
        let _windows = crate::test_support::window_permit();
        use gtk::gio::prelude::SettingsExt;

        use crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES;

        assert!(crate::settings::stop_automatic_archive_updates(None));
        assert!(!crate::settings::archive_auto_default_on(None));
        let schema = include_str!("../../../data/io.github.gitmanager.GitManager.gschema.xml");
        let key = schema
            .find("name=\"stop-automatic-archive-updates\"")
            .expect("key");
        let body = &schema[key..key + 400];
        assert!(body.contains("<default>true</default>"));

        crate::settings::prepare_schema();
        let reload = super::super::center_open::test_reload();
        let settings = reload.settings.clone().expect("settings");
        let prior = settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES);
        let _restore = SettingsFlagRestore {
            settings: settings.clone(),
            prior,
        };
        settings
            .set_boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, false)
            .expect("save off");
        assert!(crate::settings::archive_auto_default_on(Some(&settings)));
        assert!(!settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES));
        settings
            .set_boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, true)
            .expect("save on");
        assert!(!crate::settings::archive_auto_default_on(Some(&settings)));
        assert!(settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES));
    }

    struct SettingsFlagRestore {
        settings: gtk::gio::Settings,
        prior: bool,
    }

    impl Drop for SettingsFlagRestore {
        fn drop(&mut self) {
            use gtk::gio::prelude::SettingsExt;

            let _ = self.settings.set_boolean(
                crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES,
                self.prior,
            );
        }
    }
}
