//! Archive popover rows for the card's archive icon.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::{AccessibleExtManual, BoxExt, ButtonExt, CheckButtonExt, WidgetExt};

use super::archive_freshness::ArchiveIconBusy;
use super::library_picker;
use super::session::HistoryReload;
use crate::library;
use crate::pack::manifest::{
    ArchiveFreshness, ARCHIVE_FIRST_LABEL, ARCHIVE_FIRST_TOOLTIP, ARCHIVE_UPDATE_LABEL,
    ARCHIVE_UPDATE_TOOLTIP,
};
use crate::settings;

/// Archive rows in the icon popover. The status line is not a button.
#[derive(Clone)]
pub(crate) struct CardArchiveMenu {
    pub(crate) status: gtk::Label,
    pub(crate) archive: gtk::Button,
    pub(crate) archive_label: gtk::Label,
    pub(crate) close: gtk::Button,
    pub(crate) open: gtk::Button,
    pub(crate) auto: gtk::CheckButton,
    pub(crate) painting: Rc<Cell<bool>>,
}

/// What [`archive_menu_view`] shows. Tooltips are not the row labels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ArchiveMenuView {
    pub status: &'static str,
    /// Label and tooltip. `None` hides the row.
    pub archive: Option<(&'static str, &'static str)>,
    pub close_label: &'static str,
    pub close_tooltip: &'static str,
    pub open_visible: bool,
    pub open_label: &'static str,
    pub open_tooltip: &'static str,
}

/// Which archive row takes focus. Close is always a row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ArchiveFocusTarget {
    Archive,
    Close,
    Open,
    Popover,
}

/// Status line, [`ARCHIVE_FIRST_LABEL`] or [`ARCHIVE_UPDATE_LABEL`], Archive & Close, and Open Archive.
#[must_use]
pub(crate) fn archive_menu_view(
    state: ArchiveFreshness,
    busy: Option<ArchiveIconBusy>,
) -> ArchiveMenuView {
    let status = match busy {
        Some(ArchiveIconBusy::Checking) => "Archive status: checking…",
        Some(ArchiveIconBusy::Archiving) => "Archive status: archiving…",
        None => match state {
            ArchiveFreshness::NotArchived => "Archive status: not archived",
            ArchiveFreshness::OutOfDate => "Archive status: outdated",
            ArchiveFreshness::Current => "Archive status: current",
        },
    };
    let archive = match state {
        ArchiveFreshness::NotArchived => Some((ARCHIVE_FIRST_LABEL, ARCHIVE_FIRST_TOOLTIP)),
        ArchiveFreshness::OutOfDate => Some((ARCHIVE_UPDATE_LABEL, ARCHIVE_UPDATE_TOOLTIP)),
        ArchiveFreshness::Current => None,
    };
    ArchiveMenuView {
        status,
        archive,
        close_label: "Archive & Close",
        close_tooltip: "Archive this repository, then move its folder to the trash",
        open_visible: matches!(
            state,
            ArchiveFreshness::OutOfDate | ArchiveFreshness::Current
        ),
        open_label: "Open Archive",
        open_tooltip: "Show this zip in Archived Repositories",
    }
}

/// First focusable archive row from the view. Close stays when Archive is hidden.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_focus_target(view: &ArchiveMenuView) -> ArchiveFocusTarget {
    archive_focus_choice(view.archive.is_some(), true, view.open_visible)
}

/// Archive, else close, else open, else the popover. Each flag is visible and sensitive.
#[must_use]
pub(crate) fn archive_focus_choice(archive: bool, close: bool, open: bool) -> ArchiveFocusTarget {
    if archive {
        ArchiveFocusTarget::Archive
    } else if close {
        ArchiveFocusTarget::Close
    } else if open {
        ArchiveFocusTarget::Open
    } else {
        ArchiveFocusTarget::Popover
    }
}

/// Rows for the archive icon popover: status, then Auto-update, then the actions.
#[must_use]
pub(crate) fn build_card_archive_section(popover: &gtk::Popover) -> (gtk::Box, CardArchiveMenu) {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.set_margin_top(6);
    rows.set_margin_bottom(6);
    rows.set_margin_start(6);
    rows.set_margin_end(6);
    let status = gtk::Label::builder()
        .label("Archive status: not archived")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .can_focus(false)
        .focusable(false)
        .build();
    let status_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    status_row.append(&status);
    rows.append(&status_row);
    let auto_label = gtk::Label::builder()
        .label("Auto-update:")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .can_focus(false)
        .focusable(false)
        .build();
    let auto = gtk::CheckButton::builder()
        .halign(gtk::Align::End)
        .hexpand(false)
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    auto.update_property(&[gtk::accessible::Property::Label("Auto-update")]);
    let auto_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    auto_row.append(&auto_label);
    auto_row.append(&auto);
    rows.append(&auto_row);
    sync_auto_row(&auto, false);
    let (archive, archive_label) = library_picker::repo_icon_menu_labeled(
        popover,
        ARCHIVE_FIRST_LABEL,
        Some("win.archive"),
        "package-x-generic-symbolic",
    );
    rows.append(&archive);
    let (close, _) = library_picker::repo_icon_menu_labeled(
        popover,
        "Archive & Close",
        Some("win.archive-close"),
        library_picker::archive_close_icon_name(library_picker::archive_close_icon_ready()),
    );
    rows.append(&close);
    let (open, _) = library_picker::repo_icon_menu_labeled(
        popover,
        "Open Archive",
        None,
        "folder-open-symbolic",
    );
    rows.append(&open);
    let menu = CardArchiveMenu {
        status,
        archive,
        archive_label,
        close,
        open,
        auto,
        painting: Rc::new(Cell::new(false)),
    };
    paint_card_archive_menu(&menu, ArchiveFreshness::NotArchived, None);
    (rows, menu)
}

/// Paint the section from the same freshness and busy state as the kind-row icon.
pub(crate) fn paint_card_archive_menu(
    menu: &CardArchiveMenu,
    state: ArchiveFreshness,
    busy: Option<ArchiveIconBusy>,
) {
    let view = archive_menu_view(state, busy);
    menu.status.set_label(view.status);
    menu.status
        .update_property(&[gtk::accessible::Property::Label(view.status)]);
    if let Some((label, tip)) = view.archive {
        menu.archive_label.set_label(label);
        menu.archive.set_tooltip_text(Some(tip));
        menu.archive.set_visible(true);
        menu.archive
            .update_property(&[gtk::accessible::Property::Label(label)]);
    } else {
        menu.archive.set_visible(false);
    }
    menu.close.set_tooltip_text(Some(view.close_tooltip));
    menu.close
        .update_property(&[gtk::accessible::Property::Label(view.close_label)]);
    menu.open.set_visible(view.open_visible);
    menu.open.set_tooltip_text(Some(view.open_tooltip));
    menu.open
        .update_property(&[gtk::accessible::Property::Label(view.open_label)]);
    let live = busy.is_none();
    menu.archive.set_sensitive(live);
    menu.close.set_sensitive(live);
    menu.open.set_sensitive(live);
}

/// Tooltip for the per-repository check box. The off text names a missing zip.
#[must_use]
pub(crate) fn auto_update_tooltip(active: bool, zip_exists: bool) -> &'static str {
    if active {
        "Click to stop updating this archive after each commit and push"
    } else if zip_exists {
        "Click to update this archive after each commit and push"
    } else {
        "Click to update this archive after each commit and push once it has been archived"
    }
}

/// Paint **auto-update** when the archive popover opens.
///
/// The path is copied out of the card's archive button before any read.
/// Toggling stores an override only when it differs from Preferences.
/// Turning it off drops that path from the pending commit and push map.
pub(crate) fn connect_auto_update(
    menu: &CardArchiveMenu,
    popover: &gtk::Popover,
    worktree: Rc<RefCell<Option<PathBuf>>>,
    reload: &HistoryReload,
) {
    let auto = menu.auto.clone();
    let painting = Rc::clone(&menu.painting);
    let worktree_show = Rc::clone(&worktree);
    let reload_show = reload.clone();
    popover.connect_show(move |_| {
        let path = worktree_show.borrow().clone();
        paint_auto_check(&auto, &painting, path.as_deref(), &reload_show);
    });

    let auto = menu.auto.clone();
    let painting = Rc::clone(&menu.painting);
    let reload_toggle = reload.clone();
    menu.auto.connect_toggled(move |button| {
        if painting.get() {
            return;
        }
        let path = worktree.borrow().clone();
        let Some(path) = path else {
            return;
        };
        let name = crate::recents::basename_label(&path);
        let default_on = settings::archive_auto_default_on(reload_toggle.settings.as_ref());
        let active = button.is_active();
        let stored = library::archive_pref::override_after_toggle(active, default_on);
        if library::archive_pref::store_auto_update(&path, stored).is_err() {
            reload_toggle.overlay.add_toast(adw::Toast::new(&format!(
                "Could not save the archive setting for {name}"
            )));
            paint_auto_check(&auto, &painting, Some(&path), &reload_toggle);
            return;
        }
        if !active {
            reload_toggle.archive_push_due.borrow_mut().remove(&path);
            if reload_toggle.archive_push_due.borrow().is_empty() {
                if let Some(id) = reload_toggle.archive_push_timer.borrow_mut().take() {
                    id.remove();
                }
            }
        }
        let zip_exists = auto_zip_exists(&reload_toggle, &path);
        button.set_tooltip_text(Some(auto_update_tooltip(active, zip_exists)));
    });
}

fn paint_auto_check(
    auto: &gtk::CheckButton,
    painting: &Cell<bool>,
    path: Option<&Path>,
    reload: &HistoryReload,
) {
    let Some(path) = path else {
        sync_auto_row(auto, false);
        return;
    };
    let default_on = settings::archive_auto_default_on(reload.settings.as_ref());
    let stored = library::archive_pref::load_auto_update(path);
    let effective = library::archive_pref::auto_update_effective(stored, default_on);
    let zip_exists = auto_zip_exists(reload, path);
    painting.set(true);
    auto.set_active(effective);
    painting.set(false);
    auto.set_tooltip_text(Some(auto_update_tooltip(effective, zip_exists)));
    sync_auto_row(auto, true);
}

/// Show or hide the check the way the override always has, and keep the row's
/// height so the archive actions under it stay put.
fn sync_auto_row(auto: &gtk::CheckButton, show: bool) {
    let Some(row) = auto.parent() else {
        auto.set_visible(show);
        return;
    };
    auto.set_visible(true);
    let (_, natural, _, _) = row.measure(gtk::Orientation::Vertical, -1);
    let kept = natural.max(row.height_request());
    if kept > 0 {
        row.set_height_request(kept);
    }
    auto.set_visible(show);
    row.set_opacity(if show { 1.0 } else { 0.0 });
    row.set_visible(true);
}

fn auto_zip_exists(reload: &HistoryReload, workdir: &Path) -> bool {
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        return false;
    };
    library::archive_write::archive_zip_for(workdir, &projects).is_file()
}

/// Open Archived Repositories on this card's zip.
///
/// The path is copied out before the idle callback. That callback builds
/// `archives_dir(projects).join(export_archive_name(workdir))`.
pub(crate) fn connect_open_archive(
    menu: &CardArchiveMenu,
    worktree: Rc<RefCell<Option<PathBuf>>>,
    reload: &HistoryReload,
) {
    let reload = reload.clone();
    menu.open.connect_clicked(move |_| {
        let path = worktree.borrow().clone();
        let reload = reload.clone();
        glib::idle_add_local_once(move || {
            let Some(workdir) = path.as_deref() else {
                library_picker::present_archived_repositories(&reload);
                return;
            };
            let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
                library_picker::present_archived_repositories(&reload);
                return;
            };
            let zip = library::archives::archives_dir(&projects)
                .join(crate::pack::export_archive_name(workdir));
            library_picker::show_archived_zip(&reload, &zip);
        });
    });
}

#[cfg(test)]
mod tests {
    use super::super::archive_freshness::ArchiveIconBusy;
    use super::{archive_focus_target, archive_menu_view, ArchiveFocusTarget};
    use crate::pack::manifest::ArchiveFreshness;

    #[test]
    fn archive_auto_check_uses_the_system_theme() {
        let css = include_str!("../../../data/theme-selector.css");
        assert!(
            !css.contains("archive-auto-check"),
            "the Auto-update check uses the system theme"
        );
    }

    #[test]
    fn archive_menu_view_table() {
        let states = [
            ArchiveFreshness::NotArchived,
            ArchiveFreshness::OutOfDate,
            ArchiveFreshness::Current,
        ];
        let busies = [
            None,
            Some(ArchiveIconBusy::Checking),
            Some(ArchiveIconBusy::Archiving),
        ];
        for state in states {
            for busy in busies {
                let view = archive_menu_view(state, busy);
                let status = match busy {
                    Some(ArchiveIconBusy::Checking) => "Archive status: checking…",
                    Some(ArchiveIconBusy::Archiving) => "Archive status: archiving…",
                    None => match state {
                        ArchiveFreshness::NotArchived => "Archive status: not archived",
                        ArchiveFreshness::OutOfDate => "Archive status: outdated",
                        ArchiveFreshness::Current => "Archive status: current",
                    },
                };
                assert_eq!(view.status, status);
                assert!(!view.status.is_empty());
                match state {
                    ArchiveFreshness::NotArchived => {
                        let (label, tip) = view.archive.expect("archive");
                        assert_eq!(label, "Archive locally");
                        assert_eq!(tip, "Write this repository to a zip in the archives folder");
                        assert_ne!(label, tip);
                        assert!(!tip.is_empty());
                    }
                    ArchiveFreshness::OutOfDate => {
                        let (label, tip) = view.archive.expect("update");
                        assert_eq!(label, "Update Archive");
                        assert_eq!(tip, "Rewrite this repository's out-of-date zip");
                        assert_ne!(label, tip);
                        assert!(!tip.is_empty());
                    }
                    ArchiveFreshness::Current => assert!(view.archive.is_none()),
                }
                assert_eq!(view.close_label, "Archive & Close");
                assert_eq!(
                    view.close_tooltip,
                    "Archive this repository, then move its folder to the trash"
                );
                assert_ne!(view.close_label, view.close_tooltip);
                assert!(!view.close_tooltip.is_empty());
                assert_eq!(
                    view.open_visible,
                    matches!(
                        state,
                        ArchiveFreshness::OutOfDate | ArchiveFreshness::Current
                    )
                );
                assert_eq!(view.open_label, "Open Archive");
                assert_eq!(view.open_tooltip, "Show this zip in Archived Repositories");
                assert_ne!(view.open_label, view.open_tooltip);
                assert!(!view.open_tooltip.is_empty());
                let focus = archive_focus_target(&view);
                if view.archive.is_some() {
                    assert_eq!(focus, ArchiveFocusTarget::Archive);
                } else {
                    assert_eq!(focus, ArchiveFocusTarget::Close);
                }
            }
        }
    }

    #[test]
    fn open_archive_selects_its_zip() {
        let src = include_str!("card_archive_menu.rs");
        let start = src
            .find("pub(crate) fn connect_open_archive")
            .expect("connect");
        let body = &src[start..];
        assert!(body.contains("let path = worktree.borrow().clone()"));
        assert!(body.contains("glib::idle_add_local_once"));
        assert!(body.contains("archives_dir"));
        assert!(body.contains("export_archive_name"));
        assert!(body.contains("show_archived_zip"));
        assert!(body.contains(".join("));
    }

    struct SettingsRestore {
        settings: Option<gtk::gio::Settings>,
        prior: Option<bool>,
    }

    impl Drop for SettingsRestore {
        fn drop(&mut self) {
            if let (Some(settings), Some(prior)) = (self.settings.as_ref(), self.prior) {
                use gtk::gio::prelude::SettingsExt;
                let _ = settings
                    .set_boolean(crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, prior);
            }
        }
    }

    #[gtk::test]
    fn card_toggle_follows_default_and_override() {
        let _windows = crate::test_support::window_permit();
        use std::time::Instant;

        use gtk::gio::prelude::SettingsExt;
        use gtk::glib::object::ObjectExt;
        use gtk::prelude::{CheckButtonExt, GtkWindowExt, WidgetExt};

        use crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES;

        crate::settings::prepare_schema();
        let reload = super::super::center_open::test_reload();
        let prior = reload
            .settings
            .as_ref()
            .map(|settings| settings.boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES));
        if let Some(settings) = reload.settings.as_ref() {
            let _ = settings.set_boolean(KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES, false);
        }
        let _restore = SettingsRestore {
            settings: reload.settings.clone(),
            prior,
        };

        let tmp = tempfile::tempdir().expect("temp");
        let path = tmp.path().join("notes");
        std::fs::create_dir(&path).expect("dir");
        let about = gtk::Box::new(gtk::Orientation::Vertical, 0);
        let card = super::super::repo_card::build_repo_card(&about);
        card.icon_menu.set_visible(true);
        card.kind.set_text("Private · On device");
        let popover = card.archive.popover.clone();
        super::connect_auto_update(
            &card.archive.menu,
            &popover,
            card.archive.worktree.clone(),
            &reload,
        );
        *card.archive.worktree.borrow_mut() = Some(path.clone());
        reload
            .archive_push_due
            .borrow_mut()
            .insert(path.clone(), Instant::now());

        let window = gtk::Window::new();
        window.set_child(Some(&card.root));
        window.present();
        let _window = crate::test_support::TestWindow::adopt(window);
        crate::test_support::pump_until("the archive card is mapped", || card.root.is_mapped());
        popover.emit_by_name::<()>("show", &[]);
        crate::test_support::pump_until("the archive popover is mapped", || popover.is_mapped());

        let menu = &card.archive.menu;
        let projects = crate::settings::load_projects_folder(reload.settings.as_ref());
        let zip_exists = projects.as_ref().is_some_and(|projects| {
            crate::library::archive_write::archive_zip_for(&path, projects).is_file()
        });
        assert!(menu.auto.is_visible());
        assert!(menu.auto.is_active());
        assert!(crate::library::archive_pref::load_auto_update(&path).is_none());
        assert!(reload.archive_push_due.borrow().contains_key(&path));
        assert_eq!(
            menu.auto.tooltip_text().as_deref(),
            Some(super::auto_update_tooltip(true, zip_exists))
        );

        menu.painting.set(true);
        menu.auto.set_active(false);
        menu.painting.set(false);
        assert!(crate::library::archive_pref::load_auto_update(&path).is_none());
        assert!(reload.archive_push_due.borrow().contains_key(&path));
        menu.painting.set(true);
        menu.auto.set_active(true);
        menu.painting.set(false);

        menu.auto.set_active(false);
        assert_eq!(
            crate::library::archive_pref::load_auto_update(&path),
            Some(false)
        );
        assert!(!reload.archive_push_due.borrow().contains_key(&path));
        assert_eq!(
            menu.auto.tooltip_text().as_deref(),
            Some(super::auto_update_tooltip(false, zip_exists))
        );
        menu.auto.set_active(true);
        assert!(crate::library::archive_pref::load_auto_update(&path).is_none());
        assert_eq!(
            menu.auto.tooltip_text().as_deref(),
            Some(super::auto_update_tooltip(true, zip_exists))
        );
        drop(_restore);
    }
}
