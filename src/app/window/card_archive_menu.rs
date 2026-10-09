//! The card ⋯ menu's archive section.

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;

use gtk::glib;
use gtk::prelude::{AccessibleExtManual, BoxExt, ButtonExt, WidgetExt};

use super::archive_freshness::ArchiveIconBusy;
use super::library_picker::{self, RepoIconMenu};
use super::session::HistoryReload;
use crate::library;
use crate::pack::manifest::ArchiveFreshness;
use crate::settings;

/// Archive rows in the card ⋯ menu. The status line is not a button.
#[derive(Clone)]
pub(crate) struct CardArchiveMenu {
    pub(crate) status: gtk::Label,
    pub(crate) archive: gtk::Button,
    pub(crate) archive_label: gtk::Label,
    pub(crate) close: gtk::Button,
    pub(crate) open: gtk::Button,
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

/// Status line, Archive or Update Archive, Archive & Close, and Open Archive.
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
        ArchiveFreshness::NotArchived => Some((
            "Archive",
            "Write this repository to a zip in the archives folder",
        )),
        ArchiveFreshness::OutOfDate => Some((
            "Update Archive",
            "Rewrite this repository's out-of-date zip",
        )),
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

/// Append the archive section after the icon rows' separator.
#[must_use]
pub(crate) fn build_card_archive_section(
    popover: &gtk::Popover,
    rows: &gtk::Box,
) -> CardArchiveMenu {
    let status = gtk::Label::builder()
        .label("Archive status: not archived")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .margin_top(4)
        .margin_bottom(4)
        .margin_start(8)
        .can_focus(false)
        .focusable(false)
        .css_classes(["caption", "dim-label"])
        .build();
    rows.append(&status);
    let (archive, archive_label) = library_picker::repo_icon_menu_labeled(
        popover,
        "Archive",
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
    };
    paint_card_archive_menu(&menu, ArchiveFreshness::NotArchived, None);
    menu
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

/// Pop the card ⋯ menu and focus the first live archive row.
pub(crate) fn popup_archive_section(overflow: &RepoIconMenu) {
    if !overflow.menu.is_visible() {
        return;
    }
    overflow.menu.popup();
    let menu = &overflow.archive;
    let choice = archive_focus_choice(
        menu.archive.is_visible() && menu.archive.is_sensitive(),
        menu.close.is_visible() && menu.close.is_sensitive(),
        menu.open.is_visible() && menu.open.is_sensitive(),
    );
    match choice {
        ArchiveFocusTarget::Archive => {
            menu.archive.grab_focus();
        }
        ArchiveFocusTarget::Close => {
            menu.close.grab_focus();
        }
        ArchiveFocusTarget::Open => {
            menu.open.grab_focus();
        }
        ArchiveFocusTarget::Popover => {
            if let Some(popover) = overflow.menu.popover() {
                popover.grab_focus();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::archive_freshness::ArchiveIconBusy;
    use super::{archive_focus_target, archive_menu_view, ArchiveFocusTarget};
    use crate::pack::manifest::ArchiveFreshness;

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
                        assert_eq!(label, "Archive");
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
}
