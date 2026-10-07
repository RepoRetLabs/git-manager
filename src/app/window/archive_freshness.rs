//! Archive freshness badges and state-driven Archive labels.
//!
//! The hash runs off the GTK thread. Labels change. Close behavior does not.

use std::cell::Cell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use super::library_picker::repo_action_target;
use super::session::HistoryReload;
use crate::library;
use crate::pack::manifest::{self, ArchiveFreshness};
use crate::settings;

/// Custom child id bound once on the main-menu popover.
const FRESHNESS_BADGE_ID: &str = "archive-freshness";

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
        return;
    }
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    let targets = freshness_targets(reload, projects.as_deref());
    if targets.is_empty() {
        apply_freshness(reload, &[]);
        return;
    }
    reload.archive_freshness_inflight.set(true);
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
    let pane = reload.github_catalog_pane.borrow().clone()?;
    if !pane.icon_menu.is_visible() {
        return None;
    }
    if let Some(slug) = reload.github_catalog_selected.borrow().clone() {
        let key = slug.to_ascii_lowercase();
        return reload.github_catalog_locals.borrow().get(&key).cloned();
    }
    reload.opened_repo.borrow().clone()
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

    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        if let Some(path) = catalog_worktree(reload) {
            if let Some(state) = map.get(path.as_path()).copied() {
                paint_menu(
                    &pane.menu_badge,
                    &pane.archive_row,
                    &pane.archive_label,
                    &pane.close_row,
                    &pane.close_label,
                    state,
                );
                paint_badge(&pane.freshness, state);
            } else {
                paint_badge(&pane.freshness, ArchiveFreshness::NotArchived);
            }
        } else {
            paint_badge(&pane.freshness, ArchiveFreshness::NotArchived);
        }
        pane.freshness.set_visible(true);
    }

    let home = &reload.github_home;
    if let Some(path) = reload.opened_repo.borrow().clone() {
        if let Some(state) = map.get(path.as_path()) {
            paint_menu(
                &home.account_menu_badge,
                &home.account_archive_row,
                &home.account_archive_label,
                &home.account_close_row,
                &home.account_close_label,
                *state,
            );
            paint_badge(&home.account_freshness, *state);
            home.account_freshness.set_visible(true);
        }
    } else {
        home.account_freshness.set_visible(false);
    }

    if let Some(center) = reload.github_archive_center.borrow().clone() {
        let projects = settings::load_projects_folder(reload.settings.as_ref());
        if let Some(path) = archive_center_worktree(reload, projects.as_deref()) {
            if let Some(state) = map.get(path.as_path()) {
                paint_badge(&center.freshness, *state);
                center.freshness.set_visible(true);
            }
        } else {
            center.freshness.set_visible(false);
        }
        super::library_picker::refresh_restore_offer(reload);
    }
    if let Some(path) = action.clone() {
        super::library_picker::paint_catalog_pull_push_if_open(reload, &path);
    }
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        if pane.local_list.selected_row().is_some() {
            if let Some(path) = reload.opened_repo.borrow().clone() {
                super::library_picker::paint_local_details_primary(reload, &pane, &path);
            }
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

/// Preview and account badge. Hidden until a worktree is known.
#[must_use]
pub(crate) fn preview_badge() -> gtk::Label {
    gtk::Label::builder()
        .label(manifest::badge_text(ArchiveFreshness::NotArchived))
        .halign(gtk::Align::Center)
        .visible(false)
        .css_classes(["caption", "dim-label", "archive-freshness"])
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
}
