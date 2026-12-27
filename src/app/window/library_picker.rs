//! library picker helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::ObjectExt as GlibDataExt;
use gtk::prelude::{
    ActionableExt, AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, PopoverExt,
    WidgetExt,
};

use super::repo_card::{
    REPO_CARD_ABOUT_HEIGHT, REPO_CARD_BORDER_PX, REPO_CARD_CONTENT_WIDTH, REPO_CARD_HEIGHT_PX,
    REPO_CARD_PADDING, REPO_CARD_PANEL_WIDTH,
};
use super::*;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::identity::{APP_ICON, APP_ICON_BUSY_SYMBOLIC, APP_ICON_SYMBOLIC};
use crate::library;
use crate::library::picker_facts::{self, cmp_picker_sort};

pub(crate) use crate::library::picker_facts::{
    catalog_same_path, library_github_ref, missing_repo_publish_for_open, open_took,
};
use crate::recents;
use crate::settings::{self};

use super::session::{GithubCatalogPane, HistoryReload};

/// Adwaita ActionRow prefix size (`.normal-icons`). Folder-symbolic gets
/// this as a direct prefix; the worktree app icon sits in a box.
pub(crate) const LIBRARY_PREFIX_ICON_PX: i32 = 16;

/// Adwaita `AdwActionRow` `box.header` min-height. Center rows do not raise it.
pub(crate) const CATALOG_ROW_HEADER_MIN_PX: i32 = 50;
/// Center list mark. Smaller than the header so the gap around it can grow.
pub(crate) const CATALOG_LIST_ICON_PX: i32 = 32;
/// Space left above and below a Center list mark inside that header.
pub(crate) const CATALOG_LIST_ICON_BUFFER_PX: i32 =
    (CATALOG_ROW_HEADER_MIN_PX - CATALOG_LIST_ICON_PX) / 2;
/// Flat ⋯ on each side of the shared-card emblem. The emblem plus both flanks stay inside the preview content.
const REPO_EMBLEM_FLANK_PX: i32 = 36;

const _: () = assert!(CATALOG_LIST_ICON_PX == 32);
const _: () = assert!(CATALOG_LIST_ICON_PX > LIBRARY_PREFIX_ICON_PX);
const _: () = assert!(CATALOG_LIST_ICON_BUFFER_PX > 5);
const _: () =
    assert!(CATALOG_LIST_ICON_PX + CATALOG_LIST_ICON_BUFFER_PX * 2 == CATALOG_ROW_HEADER_MIN_PX);
const _: () =
    assert!(CATALOG_LIST_ICON_PX == crate::worktree::data::REPO_ICON_CATALOG_LIST_PX as i32);
const _: () = assert!(
    (crate::worktree::data::REPO_ICON_CATALOG_PX as i32) + REPO_EMBLEM_FLANK_PX * 2
        < REPO_CARD_CONTENT_WIDTH
);
const _: () = assert!(GITHUB_CATALOG_DIALOG_WIDTH == 560);
const _: () = assert!(REPO_CARD_HEIGHT_PX == GITHUB_CATALOG_SHELL_HEIGHT);
const _: () = assert!(REPO_CARD_CONTENT_WIDTH == 275);
const _: () = assert!(
    (crate::worktree::data::REPO_ICON_CATALOG_PX as i32) + REPO_EMBLEM_FLANK_PX * 2
        < 240 - REPO_CARD_PADDING * 2 - REPO_CARD_BORDER_PX
);

pub(crate) fn library_prefix_icon(image: gtk::Image) -> gtk::Image {
    image.set_pixel_size(LIBRARY_PREFIX_ICON_PX);
    image.set_valign(gtk::Align::Center);
    image
}

/// Repository Center list mark. Larger than the Ctrl+O prefix. The 50px row header stays.
pub(crate) fn catalog_list_icon(image: gtk::Image) -> gtk::Image {
    image.set_pixel_size(CATALOG_LIST_ICON_PX);
    image.set_valign(gtk::Align::Center);
    image
}

/// 16px host for the session icon.
pub(crate) fn library_session_halo(icon: &gtk::Image) -> gtk::Box {
    let halo = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    halo.add_css_class("library-session-halo");
    halo.set_overflow(gtk::Overflow::Visible);
    halo.set_valign(gtk::Align::Center);
    halo.set_halign(gtk::Align::Center);
    halo.append(icon);
    halo
}

const REPO_ICON_WORKDIR: &str = "gm-repo-icon-workdir";

fn bind_library_repo_icon(icon: &gtk::Image, workdir: &Path) {
    unsafe {
        icon.set_data(REPO_ICON_WORKDIR, workdir.to_path_buf());
    }
}

fn bound_repo_icon_workdir(icon: &gtk::Image) -> Option<PathBuf> {
    let ptr = unsafe { icon.data::<PathBuf>(REPO_ICON_WORKDIR) }?;
    Some(unsafe { ptr.as_ref() }.clone())
}

/// Raster edge for a list image. Uses that image's pixel size when it is allowed.
fn list_icon_raster_edge(icon: &gtk::Image) -> u32 {
    u32::try_from(icon.pixel_size())
        .ok()
        .filter(|edge| crate::preview::media::repo_icon_edge_allowed(*edge))
        .unwrap_or(crate::worktree::data::REPO_ICON_LIBRARY_PX)
}

/// List-size `icon.svg` for a cloned worktree. `fallback` stays when the file is missing or invalid.
fn paint_bound_list_icon(icon: &gtk::Image, workdir: &Path, fallback: &str) {
    bind_library_repo_icon(icon, workdir);
    if !paint_repo_icon(icon, workdir, list_icon_raster_edge(icon)) {
        icon.set_icon_name(Some(fallback));
    }
}

/// Paint `{workdir}/.git-mgr/data/icon.svg` when it decodes.
/// A miss clears any previous texture so the caller can set the themed icon.
pub(crate) fn paint_repo_icon(icon: &gtk::Image, workdir: &Path, edge: u32) -> bool {
    let Some(pixels) = crate::worktree::data::load_repo_icon_pixels(workdir, edge) else {
        icon.set_paintable(Option::<&gtk::gdk::Paintable>::None);
        return false;
    };
    let Some(texture) = crate::host::linux::common::preview::paint::texture_from_rgba(
        pixels.width,
        pixels.height,
        &pixels.rgba,
    ) else {
        icon.set_paintable(Option::<&gtk::gdk::Paintable>::None);
        return false;
    };
    icon.set_paintable(Some(&texture));
    true
}

fn paint_repo_icon_actions(pane: &GithubCatalogPane, show: bool) {
    pane.icon_menu.set_visible(show);
    if show {
        pane.logo_button
            .set_action_name(Some("win.choose-repo-icon"));
        pane.logo_button.set_can_target(true);
        pane.logo_button.set_focusable(true);
        pane.logo_button.set_tooltip_text(Some("Change icon"));
        pane.logo_button
            .update_property(&[gtk::accessible::Property::Label("Change icon")]);
    } else {
        clear_logo_action(&pane.logo_button);
        pane.logo_button.set_tooltip_text(None);
    }
}

/// Drop the icon action and keep the emblem fully drawn.
///
/// GTK 4.18 leaves the button insensitive after the action name is cleared,
/// and an insensitive button fades its child. Clicks and focus stay off.
pub(crate) fn clear_logo_action(button: &gtk::Button) {
    button.set_action_name(None);
    button.set_sensitive(true);
    button.set_can_target(false);
    button.set_focusable(false);
}

pub(crate) fn repo_icon_logo_button(logo: &gtk::Image) -> gtk::Button {
    let button = gtk::Button::builder()
        .child(logo)
        .has_frame(false)
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .action_name("win.choose-repo-icon")
        .tooltip_text("Change icon")
        .css_classes(["flat", "repo-icon-logo"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Change icon")]);
    button
}

fn repo_icon_menu_row(
    popover: &gtk::Popover,
    label: &str,
    action: &str,
    icon_name: &str,
) -> gtk::Button {
    repo_icon_menu_labeled(popover, label, Some(action), icon_name).0
}

pub(crate) fn repo_icon_menu_labeled(
    popover: &gtk::Popover,
    label: &str,
    action: Option<&str>,
    icon_name: &str,
) -> (gtk::Button, gtk::Label) {
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    let text = gtk::Label::builder()
        .label(label)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .build();
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&icon);
    row.append(&text);
    let button = gtk::Button::builder()
        .child(&row)
        .has_frame(false)
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    if let Some(action) = action {
        button.set_action_name(Some(action));
    }
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    let popover = popover.clone();
    button.connect_clicked(move |_| {
        popover.popdown();
    });
    (button, text)
}

/// **⋯** rows: change icon, export, and delete.
pub(crate) fn repo_icon_overflow() -> gtk::MenuButton {
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.set_margin_top(6);
    rows.set_margin_bottom(6);
    rows.set_margin_start(6);
    rows.set_margin_end(6);
    let popover = gtk::Popover::builder().has_arrow(true).child(&rows).build();
    rows.append(&repo_icon_menu_row(
        &popover,
        "Change icon",
        "win.choose-repo-icon",
        "document-open-symbolic",
    ));
    rows.append(&repo_icon_menu_row(
        &popover,
        "Icon AI Prompt",
        "win.repo-icon-prompt",
        "edit-copy-symbolic",
    ));
    rows.append(&repo_icon_menu_row(
        &popover,
        "Icon Info",
        "win.repo-icon-info",
        "help-about-symbolic",
    ));
    rows.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let export = repo_icon_menu_row(
        &popover,
        "Export…",
        "win.export-repository",
        "document-send-symbolic",
    );
    export.set_tooltip_text(Some("Choose where to save a zip of this repository"));
    rows.append(&export);
    let show_files = repo_icon_menu_row(
        &popover,
        "Show in Files",
        "win.show-repo-in-files",
        "folder-symbolic",
    );
    show_files.set_tooltip_text(Some("Show in Files"));
    rows.append(&show_files);
    let clean = repo_icon_menu_row(
        &popover,
        "Clean…",
        "win.clean-repository",
        "edit-clear-symbolic",
    );
    clean.add_css_class("clean-repository");
    clean.set_tooltip_text(Some(
        "Delete ignored files that an archive would leave out. .git and .git-mgr stay.",
    ));
    rows.append(&clean);
    let delete = repo_icon_menu_row(
        &popover,
        "Delete Repository…",
        "win.delete-repository",
        "user-trash-symbolic",
    );
    delete.add_css_class("destructive-action");
    delete.set_tooltip_text(Some(
        "Move this repository's folder to the trash. Nothing is removed from GitHub.",
    ));
    rows.append(&delete);
    let button = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .popover(&popover)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .tooltip_text("Icon, export, and delete options")
        .css_classes(["flat", "repo-icon-overflow"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        "Icon, export, and delete options",
    )]);
    button
}

const CLONE_LINK_ROW_NAME: &str = "clone-link-menu-row";
const CLONE_SNAPSHOT_ROW_NAME: &str = "clone-snapshot-menu-row";
const CLONE_LINK_SEP_NAME: &str = "clone-link-menu-sep";

pub(crate) fn sync_clone_link_menu(icon_menu: &gtk::MenuButton, path: Option<&Path>) {
    let Some(popover) = icon_menu.popover() else {
        return;
    };
    let Some(rows) = popover.child().and_then(|c| c.downcast::<gtk::Box>().ok()) else {
        return;
    };
    let mut node = rows.first_child();
    while let Some(child) = node {
        node = child.next_sibling();
        let name = child.widget_name();
        if name == CLONE_LINK_ROW_NAME
            || name == CLONE_SNAPSHOT_ROW_NAME
            || name == CLONE_LINK_SEP_NAME
        {
            rows.remove(&child);
        }
    }
    let Some(state) = path.and_then(crate::worktree::clone_record::read_clone_state) else {
        return;
    };
    let (label, action, icon) = if state.linked {
        (
            "Detach from GitHub Source",
            "win.detach-github-source",
            "network-offline-symbolic",
        )
    } else {
        (
            "Restore Link",
            "win.restore-github-link",
            "insert-link-symbolic",
        )
    };
    let row = repo_icon_menu_row(&popover, label, action, icon);
    row.set_widget_name(CLONE_LINK_ROW_NAME);
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.set_widget_name(CLONE_LINK_SEP_NAME);
    rows.prepend(&sep);
    rows.prepend(&row);
    if state.linked {
        let snapshot = repo_icon_menu_row(
            &popover,
            "Choose Snapshot Date",
            "win.choose-snapshot-date",
            "preferences-system-time-symbolic",
        );
        snapshot.set_widget_name(CLONE_SNAPSHOT_ROW_NAME);
        snapshot.set_tooltip_text(Some(
            "Lock the files to a commit date. The latest commit keeps following updates.",
        ));
        rows.prepend(&snapshot);
    }
}

#[must_use]
pub(crate) fn build_detach_source_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Detach from GitHub source?")
        .body(
            "This repo moves to Local Repositories and stops pulling from its source. \
             Its clone history is kept, and you can restore the link later.",
        )
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("detach", "Detach");
    dialog.set_response_appearance("detach", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Main("detach"));
    dialog
}

#[must_use]
pub(crate) fn build_restore_link_dialog(source: &github::GithubRepoRef) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Restore link to source?")
        .body(format!(
            "This repo moves back to Clone from GitHub and can receive updates from {}. \
             Commits and Push will be disabled. Restore refuses independent commits or \
             staged/worktree edits against the saved source baseline.",
            source.slug()
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore");
    dialog.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn present_detach_source_dialog(reload: &HistoryReload, path: &Path) {
    let Some(state) = crate::worktree::clone_record::read_clone_state(path) else {
        return;
    };
    if !state.linked {
        return;
    }
    let dialog = build_detach_source_dialog();
    let target = path.to_path_buf();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "detach" {
                    return;
                }
                execute_detach_source(&reload, &target);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn present_or_run_restore_link(reload: &HistoryReload, path: &Path) {
    let Some(state) = crate::worktree::clone_record::read_clone_state(path) else {
        return;
    };
    if state.linked {
        return;
    }
    let dialog = build_restore_link_dialog(&state.record.source);
    let target = path.to_path_buf();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "restore" {
                    return;
                }
                execute_restore_link(&reload, &target);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn execute_detach_source(reload: &HistoryReload, path: &Path) {
    match crate::worktree::clone_record::detach_clone_source(path) {
        Ok(record) => {
            let repos = reload.github_repos.borrow().clone();
            if let Some(snap) = library::cache::snapshot_library_row(path, &repos) {
                let _ = library::cache::store_library_row_cache(path, &snap);
            }
            reload.github_catalog_panel_cache.borrow_mut().remove(path);
            reload.github_catalog_sync_checked.borrow_mut().remove(path);
            reload.github_unreachable_clones.borrow_mut().remove(path);
            *reload.github_catalog_selected.borrow_mut() = None;
            if reload
                .opened_repo
                .borrow()
                .as_ref()
                .is_some_and(|open| catalog_same_path(open, path))
            {
                super::repo_watch::reload_history_scope(path, reload);
                sync_github_home(reload);
                refresh_github_sync_check(reload);
            }
            if let (Some(list), Some(empty)) = (
                reload.github_catalog_list.borrow().clone(),
                reload.github_catalog_empty.borrow().clone(),
            ) {
                fill_github_catalog_rows(reload, &list, &empty, false);
                if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
                    pane.open_list.unselect_all();
                    pane.clone_list.unselect_all();
                    pane.local_list.unselect_all();
                    list.unselect_all();
                    if !select_catalog_path(&pane.open_list, path) {
                        select_catalog_path(&pane.local_list, path);
                    }
                    paint_catalog_current(reload);
                }
            }
            reload.post_toast(adw::Toast::new(&format!(
                "Detached from {}",
                record.source.slug()
            )));
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not detach repository: {err}"
            )));
        }
    }
}

pub(crate) fn execute_restore_link(reload: &HistoryReload, path: &Path) {
    match crate::worktree::clone_record::restore_clone_source(path) {
        Ok(record) => {
            let repos = reload.github_repos.borrow().clone();
            if let Some(snap) = library::cache::snapshot_library_row(path, &repos) {
                let _ = library::cache::store_library_row_cache(path, &snap);
            }
            reload.github_catalog_panel_cache.borrow_mut().remove(path);
            reload.github_catalog_sync_checked.borrow_mut().remove(path);
            reload.github_unreachable_clones.borrow_mut().remove(path);
            let slug = record.source.slug();
            *reload.github_catalog_selected.borrow_mut() = Some(slug.clone());
            if reload
                .opened_repo
                .borrow()
                .as_ref()
                .is_some_and(|open| catalog_same_path(open, path))
            {
                super::repo_watch::reload_history_scope(path, reload);
                sync_github_home(reload);
                refresh_github_sync_check(reload);
            }
            if let (Some(list), Some(empty)) = (
                reload.github_catalog_list.borrow().clone(),
                reload.github_catalog_empty.borrow().clone(),
            ) {
                fill_github_catalog_rows(reload, &list, &empty, false);
                if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
                    pane.local_list.unselect_all();
                    if reload
                        .opened_repo
                        .borrow()
                        .as_ref()
                        .is_some_and(|open| catalog_same_path(open, path))
                    {
                        list.unselect_all();
                        pane.clone_list.unselect_all();
                        if let Some(row) = pane.open_list.row_at_index(0) {
                            pane.open_list.select_row(Some(&row));
                        }
                    } else {
                        pane.open_list.unselect_all();
                        let owners = owner_lists(&pane);
                        select_github_catalog_slug_in(&owners, &pane.clone_list, &slug, false);
                    }
                    paint_catalog_current(reload);
                }
            }
            reload.post_toast(adw::Toast::new("Link restored"));
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not restore link: {err}")));
        }
    }
}

pub(crate) const ARCHIVE_CLOSE_ICON: &str = "io.github.gitmanager.archive-close-symbolic";
pub(crate) const ARCHIVE_ICON: &str = "package-x-generic-symbolic";

/// Custom close icon when the theme has it. Otherwise the package icon.
#[must_use]
pub(crate) fn archive_close_icon_name(has_custom: bool) -> &'static str {
    if has_custom {
        ARCHIVE_CLOSE_ICON
    } else {
        ARCHIVE_ICON
    }
}

pub(crate) fn archive_close_icon_ready() -> bool {
    gtk::gdk::Display::default()
        .is_some_and(|display| gtk::IconTheme::for_display(&display).has_icon(ARCHIVE_CLOSE_ICON))
}

/// Logo, then ⋯. A leading spacer matches the menu width so the logo stays centered.
/// The spacer hides when the menu is hidden.
pub(crate) fn repo_icon_logo_row(logo_button: &gtk::Button, menu: &gtk::MenuButton) -> gtk::Box {
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_can_target(false);
    spacer.add_css_class("repo-icon-spacer");
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_halign(gtk::Align::Center);
    row.set_valign(gtk::Align::Center);
    row.append(&spacer);
    row.append(logo_button);
    row.append(menu);
    sync_repo_icon_spacer(&spacer, menu);
    let spacer_mapped = spacer.clone();
    let menu_mapped = menu.clone();
    menu.connect_map(move |_| sync_repo_icon_spacer(&spacer_mapped, &menu_mapped));
    let spacer_visible = spacer.clone();
    let menu_visible = menu.clone();
    menu.connect_notify_local(Some("visible"), move |_, _| {
        sync_repo_icon_spacer(&spacer_visible, &menu_visible);
    });
    row
}

fn sync_repo_icon_spacer(spacer: &gtk::Box, menu: &gtk::MenuButton) {
    let show = menu.property::<bool>("visible");
    spacer.set_visible(show);
    if !show {
        return;
    }
    let (min, nat, _, _) = menu.measure(gtk::Orientation::Horizontal, -1);
    let width = nat.max(min).max(menu.width());
    if width > 0 {
        spacer.set_size_request(width, -1);
    }
}

fn paint_bound_repo_icon(icon: &gtk::Image) -> bool {
    let Some(workdir) = bound_repo_icon_workdir(icon) else {
        return false;
    };
    paint_repo_icon(icon, &workdir, crate::worktree::data::REPO_ICON_LIBRARY_PX)
}

pub(crate) fn paint_library_session(icon: &gtk::Image, session: bool, busy: bool) {
    if session {
        icon.add_css_class("library-session-active");
    } else {
        icon.remove_css_class("library-session-active");
    }
    if busy {
        icon.set_icon_name(Some(APP_ICON_BUSY_SYMBOLIC));
        icon.add_css_class("library-session-busy");
        icon.set_tooltip_text(Some("Command running"));
        icon.update_property(&[gtk::accessible::Property::Label("Command running")]);
    } else {
        if !paint_bound_repo_icon(icon) {
            icon.set_icon_name(Some(APP_ICON_SYMBOLIC));
        }
        icon.remove_css_class("library-session-busy");
        if session {
            icon.set_tooltip_text(Some("Active terminal session"));
            icon.update_property(&[gtk::accessible::Property::Label("Active terminal session")]);
        } else {
            icon.set_tooltip_text(None);
            icon.update_property(&[gtk::accessible::Property::Label("")]);
        }
    }
}

pub(crate) fn sync_library_session_dots(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    for (path, icon) in reload.library_session_dots.borrow().iter() {
        let session = repos.iter().any(|repo| repo == path);
        paint_library_session(icon, session, false);
    }
}

/// The open repository, or one left behind by switching. Not the Tools terminal ring.
pub(crate) fn repo_has_open_session(reload: &HistoryReload, path: &Path) -> bool {
    let opened = reload.opened_repo.borrow().clone();
    if opened
        .as_ref()
        .is_some_and(|open| catalog_same_path(open, path))
    {
        return true;
    }
    let views = reload.repo_views.borrow();
    views.keys().any(|key| catalog_same_path(key, path))
}

fn paint_library_open_session(row: &adw::ActionRow, button: &gtk::Button, open: bool) {
    if open {
        row.add_css_class("library-repo-open");
    } else {
        row.remove_css_class("library-repo-open");
    }
    button.set_visible(open);
}

/// Refresh Ctrl+O session marks. A switch with the list closed does not rebuild rows.
pub(crate) fn sync_library_open_sessions(reload: &HistoryReload) {
    let rows = reload.library_open_rows.borrow().clone();
    for (path, row, button) in rows {
        let open = repo_has_open_session(reload, &path);
        paint_library_open_session(&row, &button, open);
    }
}

fn close_listed_repo_session(reload: &HistoryReload, path: &Path) {
    let opened = reload.opened_repo.borrow().clone();
    let foreground = opened
        .as_ref()
        .is_some_and(|open| catalog_same_path(open, path));
    if foreground {
        request_leave_editor(reload, PendingLeave::CloseRepo);
        return;
    }
    cancel_pull_check_for_path(reload, path);
    forget_repo_session(reload, path);
    sync_library_open_sessions(reload);
}

pub(crate) fn point_in_rect(x: f64, y: f64, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    x >= rx as f64 && x <= (rx + rw) as f64 && y >= ry as f64 && y <= (ry + rh) as f64
}

pub(crate) fn overlay_margin_start(button_x: f32, host_x: f32) -> i32 {
    (button_x - host_x).round().max(0.0) as i32
}

/// List top edge is the path button's bottom, not the overlay's y=0
/// (ToolbarView content top). Tucks `PICKER_JOIN_OVERLAP_PX` under the
/// button so the joined edge has no seam.
///
/// These values are **allocation offsets** for `GtkOverlay::get-child-position`.
/// GTK 4's default overlay placer ignores widget margins (`set_margin_top`
/// does not move an overlay child).
pub(crate) fn overlay_margin_top(button_bottom: f32, host_y: f32) -> i32 {
    (button_bottom - host_y - PICKER_JOIN_OVERLAP_PX as f32)
        .round()
        .max(0.0) as i32
}

pub(crate) fn collect_nested_action_rows(widget: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    let mut child = widget.first_child();
    while let Some(node) = child {
        if node.is_visible() {
            if node.is::<adw::ActionRow>() {
                out.push(node.clone());
            } else {
                collect_nested_action_rows(&node, out);
            }
        }
        child = node.next_sibling();
    }
}

pub(crate) fn refresh_recent_ui(reload: &HistoryReload) {
    fill_library(reload);
}

fn picker_sort_key(item: &PickerSort) -> picker_facts::PickerSortKey<'_> {
    picker_facts::PickerSortKey {
        rank: item.rank,
        mtime: item.mtime,
        path: &item.path,
    }
}

pub(crate) fn fill_library(reload: &HistoryReload) {
    while let Some(row) = reload.library_list.row_at_index(0) {
        reload.library_list.remove(&row);
    }
    while let Some(row) = reload.library_folders.row_at_index(0) {
        reload.library_folders.remove(&row);
    }
    reload.library_hints.borrow_mut().clear();
    reload.library_session_dots.borrow_mut().clear();
    reload.library_github_marks.borrow_mut().clear();
    reload.library_open_rows.borrow_mut().clear();
    reload.library_monitors.borrow_mut().clear();
    reload
        .library_cache_gen
        .set(reload.library_cache_gen.get().saturating_add(1));
    if let Some(id) = reload.library_cache_poll.borrow_mut().take() {
        id.remove();
    }
    if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
        id.remove();
    }
    let signed_in = catalog_signed_in(reload);
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.library_choose.set_visible(true);
        reload.library_empty.set_visible(false);
        reload.library_list.set_visible(false);
        sync_github_catalog_chrome(reload, signed_in);
        reload.library_folders.set_visible(false);
        reload.library_folders_heading.set_visible(false);
        if reload.picker_open.get() {
            size_picker_dropdown(reload);
            picker_sync_cursor(reload);
        }
        return;
    };
    reload.library_choose.set_visible(true);
    let opened = crate::host::linux::common::library::load(reload.settings.as_ref());
    let listed = library::list_worktrees_ordered(&grant, 1, &opened);
    if listed.truncated {
        reload.post_toast(adw::Toast::new("Project list was truncated."));
    }
    let mut pending: Vec<PickerSort> = listed
        .paths
        .iter()
        .map(|path| PickerSort {
            rank: library::opened_rank(&opened, path),
            mtime: library::worktree_mtime(path),
            path: path.clone(),
            row: library_worktree_row(path, &grant, reload).upcast(),
        })
        .collect();
    pending.sort_by(|left, right| cmp_picker_sort(&picker_sort_key(left), &picker_sort_key(right)));
    let rows = pending.len() as u32;
    for item in pending {
        reload.library_list.append(&item.row);
    }
    reload.library_list.set_visible(rows > 0);
    reload.library_empty.set_visible(rows == 0);

    let folders = library::list_plain_dirs_under(&grant);
    if folders.truncated {
        reload.post_toast(adw::Toast::new("Project list was truncated."));
    }
    let mut folder_pending: Vec<PickerSort> = Vec::new();
    for dir in folders.paths {
        let nested = library::list_worktrees_ordered(&dir, 1, &opened);
        if nested.truncated {
            reload.post_toast(adw::Toast::new("Project list was truncated."));
        }
        let row = if nested.paths.is_empty() {
            library_folder_row(&dir, &grant, reload).upcast()
        } else {
            let expander = adw::ExpanderRow::builder()
                .title(recents::basename_label(&dir))
                .subtitle(recents::display_path(&dir))
                .title_lines(1)
                .subtitle_lines(1)
                .build();
            expander.add_prefix(&library_prefix_icon(gtk::Image::from_icon_name(
                "folder-symbolic",
            )));
            expander.add_suffix(&init_git_button(&grant, &dir, reload));
            for path in &nested.paths {
                expander.add_row(&library_worktree_row(path, &grant, reload));
            }
            expander.connect_notify_local(
                Some("expanded"),
                clone!(
                    #[strong]
                    reload,
                    move |_, _| {
                        schedule_library_hints(&reload);
                        start_library_watches(&reload);
                    }
                ),
            );
            expander.upcast()
        };
        folder_pending.push(PickerSort {
            rank: nested
                .paths
                .iter()
                .filter_map(|path| library::opened_rank(&opened, path))
                .min(),
            mtime: nested
                .paths
                .iter()
                .map(|path| library::worktree_mtime(path))
                .max()
                .unwrap_or_else(|| library::dir_mtime(&dir)),
            path: dir,
            row,
        });
    }
    folder_pending
        .sort_by(|left, right| cmp_picker_sort(&picker_sort_key(left), &picker_sort_key(right)));
    let folder_rows = folder_pending.len() as u32;
    for item in folder_pending {
        reload.library_folders.append(&item.row);
    }
    let show_folders = folder_rows > 0;
    reload.library_folders.set_visible(show_folders);
    reload.library_folders_heading.set_visible(show_folders);
    fill_library_github(reload, signed_in);
    paint_library_from_cache(reload);
    schedule_library_hints(reload);
    start_library_watches(reload);
    if reload.picker_open.get() {
        size_picker_dropdown(reload);
        picker_sync_cursor(reload);
    }
}

pub(crate) fn library_folder_row(
    path: &Path,
    grant: &Path,
    reload: &HistoryReload,
) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(recents::basename_label(path))
        .subtitle(recents::display_path(path))
        .title_lines(1)
        .subtitle_lines(1)
        .activatable(true)
        .build();
    let folder = library_prefix_icon(gtk::Image::from_icon_name("folder-symbolic"));
    row.add_prefix(&folder);
    let button = init_git_button(grant, path, reload);
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    row
}

pub(crate) fn init_git_button(grant: &Path, path: &Path, reload: &HistoryReload) -> gtk::Button {
    let button = gtk::Button::builder()
        .label("Initiate Git")
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let grant = grant.to_path_buf();
    let path = path.to_path_buf();
    button.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| confirm_init_git(&reload, grant.clone(), path.clone())
    ));
    button
}

pub(crate) fn confirm_init_git(reload: &HistoryReload, grant: PathBuf, path: PathBuf) {
    present_git_identity_dialog(
        reload,
        "Initiate Git",
        GIT_IDENTITY_INIT_BODY,
        "init",
        "Initiate Git",
        clone!(
            #[strong]
            reload,
            move |name, email| {
                match library::init_from_library(&grant, &path, &name, &email) {
                    Ok(opened) => {
                        if let Err(err) =
                            settings::store_git_identity(reload.settings.as_ref(), &name, &email)
                        {
                            reload.post_toast(adw::Toast::new(&err.to_string()));
                        }
                        fill_library(&reload);
                        load_history(&opened, &reload);
                    }
                    Err(err) => reload
                        .post_toast(adw::Toast::new(&format!("Could not initiate Git: {err}"))),
                }
            }
        ),
    );
}

pub(crate) const CREATE_REPOSITORY_BODY: &str = "The folder is created in the repository folder.";

/// Name dialog, then the same Name / Email form as **Initiate Git**.
pub(crate) fn prompt_library_create_repository(reload: &HistoryReload) {
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a repository folder first."));
        return;
    };
    let entry = gtk::Entry::builder().activates_default(true).build();
    let dialog = adw::AlertDialog::builder()
        .heading("Create New")
        .body(CREATE_REPOSITORY_BODY)
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            entry,
            move |_, response| {
                if response != "create" {
                    return;
                }
                let name = entry.text();
                match library::create_repository_folder(&grant, name.as_str()) {
                    Ok(path) => {
                        fill_library(&reload);
                        confirm_init_git(&reload, grant.clone(), path);
                    }
                    Err(err) => {
                        reload.post_toast(adw::Toast::new(&format!("Could not create: {err}")))
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
    glib::idle_add_local_once(move || {
        let _ = entry.grab_focus();
    });
}

pub(crate) const GIT_IDENTITY_INIT_BODY: &str = "Name and Email are required. They become Git user.name and user.email in this folder and are remembered for next time.";

pub(crate) const GIT_IDENTITY_REPO_BODY: &str = "Name and Email are required. They become Git user.name and user.email in this repository and are remembered for next time.";

/// Same Name / Email form as Initiate Git. `action` is the suggested response id.
pub(crate) fn present_git_identity_dialog(
    reload: &HistoryReload,
    heading: &str,
    body: &str,
    action: &'static str,
    action_label: &str,
    on_confirm: impl Fn(String, String) + 'static,
) {
    let (stored_name, stored_email) = settings::load_git_identity(reload.settings.as_ref());
    let (git_name, git_email) = git::default_git_identity();
    let login = settings::load_github_login(reload.settings.as_ref());
    let github = github::github_noreply_identity(&login);
    let name = if !stored_name.is_empty() {
        stored_name
    } else if !git_name.is_empty() {
        git_name
    } else {
        github
            .as_ref()
            .map(|(name, _)| name.clone())
            .unwrap_or_default()
    };
    let email = if !stored_email.is_empty() {
        stored_email
    } else if !git_email.is_empty() {
        git_email
    } else {
        github
            .as_ref()
            .map(|(_, email)| email.clone())
            .unwrap_or_default()
    };
    let name_row = adw::EntryRow::builder().title("Name").build();
    name_row.set_text(&name);
    let email_row = adw::EntryRow::builder().title("Email").build();
    email_row.set_text(&email);
    email_row.set_input_purpose(gtk::InputPurpose::Email);
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&name_row);
    fields.append(&email_row);
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.set_extra_child(Some(&fields));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response(action, action_label);
    dialog.set_response_appearance(action, adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some(action));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled(
        action,
        git::git_identity_ready(&name_row.text(), &email_row.text()),
    );
    name_row.connect_changed(clone!(
        #[strong]
        dialog,
        #[strong]
        email_row,
        move |name_row| {
            dialog.set_response_enabled(
                action,
                git::git_identity_ready(&name_row.text(), &email_row.text()),
            );
        }
    ));
    email_row.connect_changed(clone!(
        #[strong]
        dialog,
        #[strong]
        name_row,
        move |email_row| {
            dialog.set_response_enabled(
                action,
                git::git_identity_ready(&name_row.text(), &email_row.text()),
            );
        }
    ));
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            name_row,
            #[strong]
            email_row,
            move |_, response| {
                if response != action {
                    return;
                }
                on_confirm(name_row.text().to_string(), email_row.text().to_string());
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

/// Gap between the catalog list and the preview.
pub(crate) const CATALOG_GUTTER: i32 = 12;
/// List, the gutter, and the preview. Side margins of 12 sit outside this.
pub(crate) const GITHUB_CATALOG_SHELL_WIDTH: i32 = 872;
/// Details column. Same outer width as the Repository Management panel.
pub(crate) const GITHUB_CATALOG_PREVIEW_WIDTH: i32 = REPO_CARD_PANEL_WIDTH;
/// Catalog list column. `872 − gutter − panel`. It does not grow when the dialog is wider.
pub(crate) const GITHUB_CATALOG_DIALOG_WIDTH: i32 =
    GITHUB_CATALOG_SHELL_WIDTH - CATALOG_GUTTER - REPO_CARD_PANEL_WIDTH;
/// Dialog content width. Side margins of 12 sit outside the 872px shell.
pub(crate) const GITHUB_CATALOG_SPLIT_WIDTH: i32 = 896;
/// Dialog content height. Locked. Repo chrome scrolls inside it and cannot raise it.
pub(crate) const GITHUB_CATALOG_DIALOG_HEIGHT: i32 = 512;
/// Adwaita dialog header bar min-height. The shell sits under this bar.
pub(crate) const GITHUB_CATALOG_HEADER_PX: i32 = 46;
/// Gap under the catalog header. The bottom margin stays 12.
pub(crate) const GITHUB_CATALOG_BODY_MARGIN_TOP: i32 = 4;
/// Bottom margin of the catalog body. Active and Archived pages share this body.
pub(crate) const GITHUB_CATALOG_BODY_MARGIN_BOTTOM: i32 = 12;
/// Body top and bottom margins inside the dialog content box.
pub(crate) const GITHUB_CATALOG_BODY_MARGIN_Y: i32 =
    GITHUB_CATALOG_BODY_MARGIN_TOP + GITHUB_CATALOG_BODY_MARGIN_BOTTOM;
/// Fixed shell height. `512 − 46 − 16`. Natural content cannot exceed this.
pub(crate) const GITHUB_CATALOG_SHELL_HEIGHT: i32 =
    GITHUB_CATALOG_DIALOG_HEIGHT - GITHUB_CATALOG_HEADER_PX - GITHUB_CATALOG_BODY_MARGIN_Y;
/// About pane height on the shared card. Long text stays inside this box.
pub(crate) const GITHUB_CATALOG_ABOUT_MIN_HEIGHT: i32 = REPO_CARD_ABOUT_HEIGHT;

pub(crate) fn fill_library_github(reload: &HistoryReload, signed_in: bool) {
    sync_github_catalog_chrome(reload, signed_in);
    if signed_in {
        hydrate_github_repos_from_disk(reload);
    }
}

/// **Center** and `win.github-catalog` stay on when GitHub is signed out or off.
pub(crate) fn sync_github_catalog_chrome(reload: &HistoryReload, signed_in: bool) {
    let account_on = settings::github_account_enabled(reload.settings.as_ref());
    reload
        .github_catalog
        .set_enabled(github::github_catalog_shortcut_enabled(account_on));
    reload
        .library_github_button
        .set_visible(github::github_catalog_button_visible(signed_in));
    if let Some(content) = reload
        .library_github_button
        .child()
        .and_then(|child| child.downcast::<adw::ButtonContent>().ok())
    {
        content.set_label(github::AccountChrome::CENTER_LABEL);
        content.set_icon_name(if signed_in { "github-symbolic" } else { "" });
    }
}

pub(crate) fn paint_library_from_cache(reload: &HistoryReload) {
    let remotes = reload.github_repos.borrow().clone();
    for (path, mark) in reload.library_github_marks.borrow().iter() {
        let mut snap = library::cache::load_library_row_cache(path);
        if crate::worktree::clone_record::read_clone_state(path)
            .is_some_and(|state| state.linked && state.pinned)
        {
            if let Some(snap) = snap.as_mut() {
                snap.upstream_behind = None;
            }
        }
        paint_library_github_mark(mark, snap.as_ref(), &remotes);
    }
    for (path, icon) in reload.library_hints.borrow().iter() {
        let hint = library::cache::load_library_row_cache(path).and_then(|snap| snap.status);
        paint_library_status(icon, hint);
    }
    sync_library_github_heading_pulse(reload);
}

fn paint_library_github_mark(
    mark: &gtk::Image,
    snap: Option<&library::cache::LibraryRowSnapshot>,
    remotes: &[github::GithubRemoteRepo],
) {
    let local = snap.and_then(library::cache::LibraryRowSnapshot::github_ref);
    let show = github::github_picker_badge(local.as_ref(), remotes);
    mark.set_visible(show);
    let needs = show && snap.is_some_and(library::cache::library_github_needs_sync);
    if needs {
        mark.add_css_class("library-github-sync");
    } else {
        mark.remove_css_class("library-github-sync");
    }
    if !show {
        mark.set_tooltip_text(None);
        return;
    }
    let copy = library_github_mark_copy(snap);
    mark.set_tooltip_text(Some(&copy));
    mark.update_property(&[gtk::accessible::Property::Label(&copy)]);
}

fn sync_library_github_heading_pulse(reload: &HistoryReload) {
    let any = reload
        .library_github_marks
        .borrow()
        .iter()
        .any(|(_, mark)| mark.has_css_class("library-github-sync"));
    if any {
        reload
            .library_github_button
            .add_css_class("library-github-sync");
    } else {
        reload
            .library_github_button
            .remove_css_class("library-github-sync");
    }
}

fn library_github_mark_copy(snap: Option<&library::cache::LibraryRowSnapshot>) -> String {
    if let Some(snap) = snap {
        if let Some(behind) = snap.upstream_behind.filter(|n| *n > 0) {
            return format!(
                "{behind} commit{} to pull",
                if behind == 1 { "" } else { "s" }
            );
        }
        if let Some(ahead) = snap.unpublished_ahead.filter(|n| *n > 0) {
            return format!(
                "{ahead} unpublished commit{}",
                if ahead == 1 { "" } else { "s" }
            );
        }
    }
    "GitHub repository".to_string()
}

/// GitHub tab **Push** (`win.push`, Ctrl+Shift+P). Runs the shared panel action for the open repository on one click.
pub(crate) fn github_tab_push(reload: &HistoryReload) {
    let opened = reload.opened_repo.borrow().clone();
    let Some(path) = opened else {
        return;
    };
    if super::repo_busy::refuse_if_busy(reload, &path) {
        return;
    }
    let status = reload.changes.last.borrow();
    let head = status
        .as_ref()
        .map(super::repo_facts::RepoHeadFacts::from_status);
    let work = status
        .as_ref()
        .map(crate::library::NeedsWorkHint::from_status);
    drop(status);
    let login = settings::load_github_login(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    let catalog = reload
        .github_catalog_sync_facts
        .borrow()
        .get(&path)
        .copied();
    let Ok(class) =
        super::repo_facts::classify_repo_sync(&path, head, &login, &cache, catalog, None)
    else {
        return;
    };
    let target = repo_action_target(reload);
    let stored = reload.github_home.stored_freshness.borrow();
    let same = target.as_deref() == Some(path.as_path());
    let archive = if same {
        stored
            .as_ref()
            .filter(|(have, _)| have == &path)
            .map(|(_, state)| *state)
    } else {
        None
    };
    let archive_offer = if same {
        super::repo_facts::repo_archive_offer(&path, stored.as_ref())
    } else {
        None
    };
    drop(stored);
    let account_on = settings::github_account_enabled(reload.settings.as_ref());
    let facts = github::RepoPanelFacts {
        has_worktree: true,
        is_open: true,
        offer: class.offer,
        linked: github_home_repo(reload).is_some(),
        cloud_only: false,
        head_born: class.head_born,
        sync: Some(class.need),
        ahead: class.ahead,
        behind: class.behind,
        signed_in: catalog_signed_in(reload) || !account_on,
        inflight: github::RepoInflight::Idle,
        archive,
        archive_offer,
        about_fetching: reload.github_about_inflight.get(),
        work,
    };
    let view = github::repo_panel_view(&facts);
    super::repo_panel::dispatch_repo_panel(
        reload,
        view.primary.action,
        Some(super::repo_panel::RepoPanelTarget::Path(path)),
    );
}

/// Ctrl+Shift+O. An open Repository Center closes instead of stacking another one.
pub(crate) fn toggle_github_catalog(reload: &HistoryReload) {
    if reload.github_catalog_dialog.borrow().is_some() {
        close_github_catalog(reload);
        return;
    }
    present_github_catalog(reload);
}

pub(crate) fn present_github_catalog(reload: &HistoryReload) {
    // Ctrl+Shift+O while the list is open must not leave that list under the Center.
    reload.path_button.set_active(false);
    if reload.github_catalog_dialog.borrow().is_some() {
        return;
    }
    if !github::github_catalog_shortcut_enabled(settings::github_account_enabled(
        reload.settings.as_ref(),
    )) {
        return;
    }
    present_github_catalog_in(reload, None);
}

/// List column, a 12px gutter, then the preview.
///
/// The row is 872px (`560 + 12 + 300`) and does not grow.
pub(crate) fn catalog_split_row(
    list: &impl IsA<gtk::Widget>,
    preview: &impl IsA<gtk::Widget>,
) -> gtk::Box {
    let gutter = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    gutter.set_width_request(CATALOG_GUTTER);
    gutter.set_hexpand(false);
    gutter.set_halign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.set_hexpand(false);
    row.set_vexpand(true);
    row.set_width_request(GITHUB_CATALOG_SHELL_WIDTH);
    row.set_height_request(GITHUB_CATALOG_SHELL_HEIGHT);
    row.append(list);
    row.append(&gutter);
    row.append(preview);
    row
}

/// List column scroll shared by Repository Center and Archived Repositories.
///
/// The bar takes layout space inside the list column. `Automatic` vertical
/// policy does not add that bar to the minimum width, so the dialog stays 896.
pub(crate) fn catalog_list_port(child: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    gtk::ScrolledWindow::builder()
        .child(child)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(false)
        .vexpand(true)
        .hexpand(false)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .width_request(GITHUB_CATALOG_DIALOG_WIDTH)
        .min_content_width(GITHUB_CATALOG_DIALOG_WIDTH)
        .max_content_width(GITHUB_CATALOG_DIALOG_WIDTH)
        .min_content_height(240)
        .build()
}

/// Preview column that scrolls vertically instead of raising the dialog.
///
/// Horizontal policy is `Never`. A wide child cannot open a bar that escapes
/// this column. `lock_preview_row` keeps that child's minimum inside the preview content.
pub(crate) fn catalog_preview_port(page: &impl IsA<gtk::Widget>) -> gtk::ScrolledWindow {
    let scroll = gtk::ScrolledWindow::builder()
        .child(page)
        .propagate_natural_height(false)
        .hexpand(false)
        .vexpand(true)
        .width_request(GITHUB_CATALOG_PREVIEW_WIDTH)
        .min_content_width(GITHUB_CATALOG_PREVIEW_WIDTH)
        .max_content_width(GITHUB_CATALOG_PREVIEW_WIDTH)
        .build();
    scroll.add_css_class("repo-card-panel");
    super::repo_card::apply_repo_card_scroll(&scroll);
    scroll
}

/// Shell locked to 872×450. Wider or taller children scroll inside this port.
fn catalog_shell_port(shell: &gtk::Box) -> gtk::ScrolledWindow {
    shell.set_height_request(GITHUB_CATALOG_SHELL_HEIGHT);
    gtk::ScrolledWindow::builder()
        .child(shell)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .hexpand(false)
        .vexpand(true)
        .halign(gtk::Align::Center)
        .width_request(GITHUB_CATALOG_SHELL_WIDTH)
        .min_content_width(GITHUB_CATALOG_SHELL_WIDTH)
        .max_content_width(GITHUB_CATALOG_SHELL_WIDTH)
        .min_content_height(GITHUB_CATALOG_SHELL_HEIGHT)
        .max_content_height(GITHUB_CATALOG_SHELL_HEIGHT)
        .build()
}

/// Re-apply the locked 896×512 floating size.
///
/// Present, Archives, select, and every catalog paint call this. Fullscreen
/// on the main window calls it too. AdwDialog still grows when a child's
/// minimum exceeds `content_width`, so the paints also keep that minimum
/// inside the 300px preview.
pub(crate) fn apply_github_catalog_dialog_size(dialog: &adw::Dialog) {
    dialog.set_content_width(GITHUB_CATALOG_SPLIT_WIDTH);
    dialog.set_content_height(GITHUB_CATALOG_DIALOG_HEIGHT);
    dialog.set_follows_content_size(false);
    dialog.set_presentation_mode(adw::DialogPresentationMode::Floating);
}

pub(crate) fn reapply_open_catalog_size(reload: &HistoryReload) {
    let Some(dialog) = reload.github_catalog_dialog.borrow().clone() else {
        return;
    };
    apply_github_catalog_dialog_size(&dialog);
}

/// Puts the locked size back when a paint returns, including the early paths.
struct CatalogSizeHold<'a>(&'a HistoryReload);

impl Drop for CatalogSizeHold<'_> {
    fn drop(&mut self) {
        reapply_open_catalog_size(self.0);
    }
}

/// Keep the preview page inside the 300px column.
///
/// Padding matches Repository Management. One extra end pixel stands in for the
/// sidebar pane-rule, so the content width is the same 275px at the default size.
/// The page has no width request, so a vertical bar can narrow it without a horizontal bar.
fn lock_preview_row(widget: &impl IsA<gtk::Widget>) {
    super::repo_card::place_repo_card_page(widget, super::repo_card::RepoCardSlot::Center);
}

/// Long mode labels ellipsize inside the preview instead of widening it.
pub(crate) fn preview_button_may_ellipsize(button: &gtk::Button) {
    let Some(label) = button
        .child()
        .and_then(|child| child.downcast::<gtk::Label>().ok())
    else {
        return;
    };
    label.set_ellipsize(gtk::pango::EllipsizeMode::End);
    label.set_hexpand(true);
}

pub(crate) fn present_github_catalog_in(reload: &HistoryReload, host: Option<adw::Dialog>) {
    hydrate_github_repos_from_disk(reload);
    hydrate_github_catalog_about_from_disk(reload);
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    super::center_open::connect_row_double_click(reload, &list);
    let empty = gtk::Label::builder()
        .label("Refresh to list repositories on GitHub.")
        .wrap(true)
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .build();
    let list_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list_col.set_hexpand(false);
    list_col.set_width_request(GITHUB_CATALOG_DIALOG_WIDTH);
    let refresh_icon = gtk::Image::from_icon_name(github::GITHUB_CATALOG_REFRESH_ICON);
    refresh_icon.set_pixel_size(16);
    refresh_icon.set_valign(gtk::Align::Center);
    let refresh_spin = gtk::Spinner::builder()
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .width_request(16)
        .height_request(16)
        .opacity(0.0)
        .build();
    refresh_spin.update_property(&[gtk::accessible::Property::Label(
        github::GITHUB_CATALOG_REFRESHING,
    )]);
    let refresh_mark = gtk::Overlay::new();
    refresh_mark.set_valign(gtk::Align::Center);
    refresh_mark.set_size_request(16, 16);
    refresh_mark.set_child(Some(&refresh_icon));
    refresh_mark.add_overlay(&refresh_spin);
    let refresh = gtk::Button::builder()
        .child(&refresh_mark)
        .tooltip_text(crate::chrome::tooltip_with_shortcuts(
            "Refresh",
            &["<Control>r", "F5"],
        ))
        .css_classes(["flat"])
        .build();
    refresh.update_property(&[gtk::accessible::Property::Label(
        github::GITHUB_CATALOG_REFRESH,
    )]);
    let clone_icon = gtk::Image::from_icon_name("list-add-symbolic");
    clone_icon.set_pixel_size(16);
    clone_icon.set_valign(gtk::Align::Center);
    let clone_header_label = gtk::Label::builder()
        .label(reload.clone_queue.borrow().header_button_label())
        .valign(gtk::Align::Center)
        .build();
    let clone_inner = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    clone_inner.set_valign(gtk::Align::Center);
    clone_inner.append(&clone_icon);
    clone_inner.append(&clone_header_label);
    let clone_header = gtk::Button::builder()
        .child(&clone_inner)
        .tooltip_text("Clone public GitHub repositories by URL")
        .css_classes(["flat"])
        .build();
    clone_header.update_property(&[gtk::accessible::Property::Label("Clone from GitHub")]);
    let fix_sign_in = gtk::Button::builder()
        .label(github::AccountChrome::GITHUB_FIX_SIGN_IN)
        .css_classes(["suggested-action"])
        .visible(reload.github_sign_in_repair.get())
        .build();
    fix_sign_in.set_tooltip_text(Some(github::AccountChrome::GITHUB_FIX_SIGN_IN_BODY));
    fix_sign_in.update_property(&[gtk::accessible::Property::Label(
        github::AccountChrome::GITHUB_FIX_SIGN_IN,
    )]);
    let (search_slot, search) = super::center_search::build_search_entry();
    let search_state = super::center_search::SearchState::new();
    let archive_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    let archive_heading = gtk::Label::builder()
        .label(super::center_search::ARCHIVED_HEADING)
        .halign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    let archive_subtitle = gtk::Label::builder()
        .label(super::center_search::ARCHIVED_SUBTITLE)
        .halign(gtk::Align::Start)
        .css_classes(["dim-label", "caption"])
        .build();
    let archive_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    archive_box.set_visible(false);
    archive_box.append(&archive_heading);
    archive_box.append(&archive_subtitle);
    archive_box.append(&archive_list);
    let search_empty = gtk::Label::builder()
        .wrap(true)
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .visible(false)
        .css_classes(["dim-label"])
        .build();
    let (preview_page, pane) = build_github_catalog_preview(
        reload,
        refresh.clone(),
        refresh_icon.clone(),
        refresh_spin.clone(),
        clone_header_label.clone(),
        fix_sign_in.clone(),
        search.clone(),
        search_state.clone(),
        archive_box.clone(),
        archive_list.clone(),
        search_empty.clone(),
    );
    let preview = catalog_preview_port(&preview_page);
    let open_heading = gtk::Label::builder()
        .label(github::GITHUB_CATALOG_OPEN_HEADING)
        .halign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    pane.open_box.append(&open_heading);
    pane.open_box.append(&pane.open_list);
    pane.github_box.append(&empty);
    pane.github_box.append(&pane.owner_host);
    let clone_group = gtk::Box::new(gtk::Orientation::Vertical, 6);
    clone_group.set_widget_name("clone-from-github-group");
    let clone_heading = gtk::Label::builder()
        .label("Clone from GitHub")
        .halign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    clone_group.append(&clone_heading);
    clone_group.append(&pane.clone_list);
    clone_group.append(&pane.clone_empty);
    clone_group.append(&pane.clone_group_button);
    let local_heading = gtk::Label::builder()
        .label(github::GITHUB_CATALOG_LOCAL_HEADING)
        .halign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    pane.local_box.append(&local_heading);
    pane.local_box.append(&pane.local_list);
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    let archive_count = projects
        .as_ref()
        .map(|path| library::archives::list_archive_zips(path).len())
        .unwrap_or(0);
    let footer_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    let footer_row = archive_center::archive_footer_row(archive_count);
    footer_list.append(&footer_row);
    let sections = gtk::Box::new(gtk::Orientation::Vertical, 12);
    sections.set_hexpand(false);
    sections.append(&search_empty);
    sections.append(&pane.open_box);
    sections.append(&pane.github_box);
    sections.append(&clone_group);
    sections.append(&pane.local_box);
    sections.append(&archive_box);
    sections.append(&footer_list);
    let scroll = catalog_list_port(&sections);
    list_col.set_vexpand(true);
    list_col.append(&scroll);
    let archives_page = archive_center::build_archive_center();
    let github_split = catalog_split_row(&list_col, &preview);
    github_split.set_hexpand(false);
    let catalog_stack = gtk::Stack::new();
    catalog_stack.set_hexpand(false);
    catalog_stack.set_vexpand(true);
    catalog_stack.add_named(&github_split, Some(archive_center::GITHUB_PAGE));
    catalog_stack.add_named(&archives_page.page, Some(archive_center::ARCHIVE_PAGE));
    let shell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    shell.set_width_request(GITHUB_CATALOG_SHELL_WIDTH);
    shell.set_hexpand(false);
    shell.set_vexpand(true);
    shell.set_halign(gtk::Align::Center);
    shell.set_height_request(GITHUB_CATALOG_SHELL_HEIGHT);
    shell.append(&catalog_stack);
    let shell_port = catalog_shell_port(&shell);
    let body = gtk::Box::new(gtk::Orientation::Vertical, 12);
    body.set_margin_start(12);
    body.set_margin_end(12);
    body.set_margin_top(GITHUB_CATALOG_BODY_MARGIN_TOP);
    body.set_margin_bottom(GITHUB_CATALOG_BODY_MARGIN_BOTTOM);
    body.append(&shell_port);
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    header.set_title_widget(Some(&archives_page.heading));
    archives_page.back.set_sensitive(false);
    archives_page.sign_in.set_visible(false);
    clone_header.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            let _ = super::github_home::open_clone_panel(&reload);
        }
    ));
    header.pack_start(&archives_page.back);
    header.pack_start(&archives_page.sign_in);
    header.pack_start(&refresh);
    header.pack_start(&clone_header);
    header.pack_start(&fix_sign_in);
    header.pack_end(&search_slot);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&body));
    view.set_hexpand(true);
    view.set_vexpand(true);
    view.set_size_request(GITHUB_CATALOG_SPLIT_WIDTH, GITHUB_CATALOG_DIALOG_HEIGHT);
    let reuse_host = host.is_some();
    let dialog = if let Some(host) = host {
        host.set_title(github::AccountChrome::GITHUB_CENTER);
        if let Some(stack) = host
            .child()
            .and_then(|child| child.downcast::<gtk::Stack>().ok())
        {
            stack.add_named(&view, Some("catalog"));
            stack.set_visible_child_name("catalog");
        } else {
            host.set_child(Some(&view));
        }
        host
    } else {
        adw::Dialog::builder()
            .title(github::AccountChrome::GITHUB_CENTER)
            .content_width(GITHUB_CATALOG_SPLIT_WIDTH)
            .content_height(GITHUB_CATALOG_DIALOG_HEIGHT)
            .follows_content_size(false)
            .presentation_mode(adw::DialogPresentationMode::Floating)
            .child(&view)
            .build()
    };
    apply_github_catalog_dialog_size(&dialog);
    super::center_search::bind_list(&pane.open_list, &search_state);
    super::center_search::bind_list(&list, &search_state);
    super::center_search::bind_list(&pane.clone_list, &search_state);
    super::center_search::bind_list(&pane.local_list, &search_state);
    super::center_search::bind_list(&archive_list, &search_state);
    fix_sign_in.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        dialog,
        move |_| present_github_fix_sign_in(&reload, &dialog)
    ));
    let clone_list = pane.clone_list.clone();
    let local_list = pane.local_list.clone();
    let open_list = pane.open_list.clone();
    refresh.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        catalog_stack,
        move |_| {
            if catalog_stack.visible_child_name().as_deref() == Some(archive_center::ARCHIVE_PAGE) {
                show_archived_repositories(&reload, catalog_signed_in(&reload));
            } else {
                activate_github_refresh(&reload);
            }
        }
    ));
    list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        clone_list,
        #[strong]
        local_list,
        #[strong]
        open_list,
        #[strong]
        footer_list,
        #[strong]
        archive_list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            let pane = reload.github_catalog_pane.borrow().clone();
            let owner_selected = pane
                .as_ref()
                .is_some_and(|pane| owner_row_selected(&owner_lists(pane)));
            if row.is_none()
                && (owner_selected
                    || clone_list.selected_row().is_some()
                    || local_list.selected_row().is_some()
                    || open_list.selected_row().is_some()
                    || footer_list.selected_row().is_some()
                    || archive_list.selected_row().is_some())
            {
                return;
            }
            if row.is_some() {
                unselect_owner_lists(&reload);
                clone_list.unselect_all();
                local_list.unselect_all();
                open_list.unselect_all();
                footer_list.unselect_all();
                archive_list.unselect_all();
            }
            let slug = row.and_then(|row| {
                row.downcast_ref::<adw::ActionRow>()
                    .map(|r| r.title().to_string())
            });
            paint_github_catalog_preview(&reload, slug.as_deref());
            sync_repo_chrome(&reload);
        }
    ));
    clone_list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        list,
        #[strong]
        local_list,
        #[strong]
        open_list,
        #[strong]
        footer_list,
        #[strong]
        archive_list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            let pane = reload.github_catalog_pane.borrow().clone();
            let owner_selected = pane
                .as_ref()
                .is_some_and(|pane| owner_row_selected(&owner_lists(pane)));
            if row.is_none()
                && (owner_selected
                    || list.selected_row().is_some()
                    || local_list.selected_row().is_some()
                    || open_list.selected_row().is_some()
                    || footer_list.selected_row().is_some()
                    || archive_list.selected_row().is_some())
            {
                return;
            }
            if row.is_some() {
                list.unselect_all();
                unselect_owner_lists(&reload);
                local_list.unselect_all();
                open_list.unselect_all();
                footer_list.unselect_all();
                archive_list.unselect_all();
            }
            let slug = row.and_then(|row| {
                row.downcast_ref::<adw::ActionRow>()
                    .map(|r| r.title().to_string())
            });
            paint_github_catalog_preview(&reload, slug.as_deref());
            sync_repo_chrome(&reload);
        }
    ));
    open_list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        list,
        #[strong]
        clone_list,
        #[strong]
        local_list,
        #[strong]
        footer_list,
        #[strong]
        archive_list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            let Some(row) = row else {
                return;
            };
            list.unselect_all();
            unselect_owner_lists(&reload);
            clone_list.unselect_all();
            local_list.unselect_all();
            footer_list.unselect_all();
            archive_list.unselect_all();
            if row.has_css_class("library-github-local") {
                paint_github_catalog_local(&reload);
            } else if let Some(action) = row.downcast_ref::<adw::ActionRow>() {
                paint_github_catalog_preview(&reload, Some(action.title().as_str()));
            }
            sync_repo_chrome(&reload);
        }
    ));
    local_list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        list,
        #[strong]
        clone_list,
        #[strong]
        open_list,
        #[strong]
        footer_list,
        #[strong]
        archive_list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            if row.is_none() {
                return;
            }
            list.unselect_all();
            unselect_owner_lists(&reload);
            clone_list.unselect_all();
            open_list.unselect_all();
            footer_list.unselect_all();
            archive_list.unselect_all();
            paint_github_catalog_local(&reload);
            sync_repo_chrome(&reload);
        }
    ));
    footer_list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        list,
        #[strong]
        clone_list,
        #[strong]
        open_list,
        #[strong]
        local_list,
        #[strong]
        archive_list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            let selected = row.cloned();
            if selected.is_none() {
                return;
            }
            list.unselect_all();
            unselect_owner_lists(&reload);
            clone_list.unselect_all();
            open_list.unselect_all();
            local_list.unselect_all();
            archive_list.unselect_all();
        }
    ));
    archive_list.connect_row_selected(clone!(
        #[strong]
        list,
        #[strong]
        clone_list,
        #[strong]
        open_list,
        #[strong]
        local_list,
        #[strong]
        footer_list,
        #[strong]
        reload,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            if row.is_none() {
                return;
            }
            list.unselect_all();
            unselect_owner_lists(&reload);
            clone_list.unselect_all();
            open_list.unselect_all();
            local_list.unselect_all();
            footer_list.unselect_all();
        }
    ));
    list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            activate_github_catalog_primary(&reload, action.title().as_str());
        }
    ));
    clone_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            activate_github_catalog_primary(&reload, action.title().as_str());
        }
    ));
    open_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            if row.has_css_class("library-github-local") {
                return;
            }
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            activate_github_catalog_primary(&reload, action.title().as_str());
        }
    ));
    let selected_archive = Rc::new(RefCell::new(None::<PathBuf>));
    {
        let reload = reload.clone();
        let selected = selected_archive.clone();
        *archives_page.on_row_restore.borrow_mut() = Some(Rc::new(move |_list, row| {
            let path = PathBuf::from(row.widget_name().as_str());
            *selected.borrow_mut() = Some(path);
            restore_selected_archive(&reload, &selected);
        }));
    }
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        #[strong]
        dialog,
        #[strong]
        list,
        #[strong]
        clone_list,
        #[strong]
        local_list,
        #[strong]
        open_list,
        #[strong]
        scroll,
        #[strong]
        footer_list,
        #[strong]
        archives_page,
        #[strong]
        selected_archive,
        move |controller, key, _, mods| {
            let pane = reload.github_catalog_pane.borrow().clone();
            if pane
                .as_ref()
                .is_some_and(|pane| github_about_is_editing(&pane.about))
            {
                return glib::Propagation::Proceed;
            }
            if ctrl_d_opens_clone(key, mods) {
                let _ = super::github_home::open_clone_panel(&reload);
                return glib::Propagation::Stop;
            }
            let on_archive = reload
                .github_catalog_stack
                .borrow()
                .as_ref()
                .is_some_and(|stack| {
                    stack.visible_child_name().as_deref() == Some(archive_center::ARCHIVE_PAGE)
                });
            // The ⋯ menu is open. Close it and stay on this page. A later
            // Escape returns to Repository Center.
            if on_archive
                && key == gtk::gdk::Key::Escape
                && dismiss_archive_overflow(archives_page.page.upcast_ref())
            {
                let _ = archives_page.list.grab_focus();
                return glib::Propagation::Stop;
            }
            let focus = dialog.focus();
            if focus.as_ref().is_some_and(focus_in_open_popover) {
                return glib::Propagation::Proceed;
            }
            let search = pane.as_ref().map(|pane| pane.search.clone());
            let archive_rows = pane.as_ref().map(|pane| pane.archive_list.clone());
            let owners = pane.as_ref().map(owner_lists).unwrap_or_default();
            if let Some(entry) = search.as_ref() {
                let text = entry.text().to_string();
                if super::center_search::escape_clears(key, mods, &text) {
                    let keep = catalog_shown_selection(
                        &open_list,
                        &owners,
                        &clone_list,
                        &local_list,
                        archive_rows.as_ref(),
                    );
                    entry.set_text("");
                    if let Some(row) = keep.filter(super::center_search::row_branch_visible) {
                        row.grab_focus();
                    }
                    return glib::Propagation::Stop;
                }
            }
            // The confirm button is the default widget, and a running push
            // leaves it insensitive. AdwDialog then misses Escape, and the
            // window chord does not reach Ctrl+Shift+O.
            if on_archive && key == gtk::gdk::Key::Escape {
                return archive_page_key(
                    &archives_page.list,
                    &archives_page.scroll,
                    &reload,
                    &selected_archive,
                    key,
                );
            }
            if catalog_dismiss_key(key, mods) {
                close_github_catalog(&reload);
                return glib::Propagation::Stop;
            }
            if on_archive {
                return archive_page_key(
                    &archives_page.list,
                    &archives_page.scroll,
                    &reload,
                    &selected_archive,
                    key,
                );
            }
            if let Some(widget) = focus
                .as_ref()
                .filter(|widget| super::center_keys::focus_keeps_card_activation(widget, key, mods))
            {
                super::center_keys::activate_focused_card_control(widget);
                return glib::Propagation::Stop;
            }
            let entry_focus = search
                .as_ref()
                .is_some_and(|entry| super::center_search::focus_is_entry(focus.as_ref(), entry));
            if entry_focus {
                if super::center_search::entry_keeps_horizontal(key) {
                    return glib::Propagation::Proceed;
                }
                // Space and letters stay with the entry so dead keys and IME compose.
                if super::center_search::is_space(key)
                    && !mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                    && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
                    && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
                {
                    return glib::Propagation::Proceed;
                }
            }
            if let Some(ch) = super::center_search::typeahead_char(key, mods) {
                if let Some(entry) = search.as_ref().filter(|entry| entry.is_sensitive()) {
                    if entry_focus {
                        return glib::Propagation::Proceed;
                    }
                    // Focus is elsewhere. Forward a real key to the inner text
                    // widget so GTK inserts that one character. A synthetic key
                    // has no event to forward, so insert it here instead.
                    entry.grab_focus();
                    let inner = entry.delegate();
                    let forwarded = controller.current_event().is_some()
                        && inner
                            .as_ref()
                            .is_some_and(|widget| controller.forward(widget));
                    if !forwarded {
                        super::center_search::insert_char(entry, ch);
                    }
                    return glib::Propagation::Stop;
                }
            }
            if super::center_search::is_space(key)
                && !mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
                && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
                && super::center_search::activate_focused_button(focus.as_ref())
            {
                return glib::Propagation::Stop;
            }
            if key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter {
                let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
                let in_list = super::center_search::focus_in_list(focus.as_ref(), &open_list)
                    || owners
                        .iter()
                        .any(|rows| super::center_search::focus_in_list(focus.as_ref(), rows))
                    || super::center_search::focus_in_list(focus.as_ref(), &list)
                    || super::center_search::focus_in_list(focus.as_ref(), &clone_list)
                    || super::center_search::focus_in_list(focus.as_ref(), &local_list)
                    || super::center_search::focus_in_list(focus.as_ref(), &footer_list)
                    || archive_rows.as_ref().is_some_and(|rows| {
                        super::center_search::focus_in_list(focus.as_ref(), rows)
                    });
                if ctrl
                    || entry_focus
                    || in_list
                    || focus.is_none()
                    || super::center_keys::focus_is_card_primary(focus.as_ref())
                {
                    if ctrl {
                        super::center_keys::run_enter(&reload, true);
                    } else {
                        super::center_keys::run_enter(&reload, false);
                    }
                    return glib::Propagation::Stop;
                }
                return glib::Propagation::Proceed;
            }
            let ctrl_o = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
                && !mods.contains(gtk::gdk::ModifierType::SHIFT_MASK)
                && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
                && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK)
                && matches!(key, gtk::gdk::Key::o | gtk::gdk::Key::O);
            if ctrl_o && super::center_open::ctrl_o(&reload) {
                return glib::Propagation::Stop;
            }
            let footer_selected = footer_list
                .selected_row()
                .is_some_and(|row| super::center_search::row_is_shown(&row));
            if footer_selected {
                match super::center_keys::footer_key(key) {
                    super::center_keys::FooterKey::Stay => {
                        return glib::Propagation::Stop;
                    }
                    super::center_keys::FooterKey::Previous => {
                        catalog_local_key(
                            &open_list,
                            &owners,
                            &clone_list,
                            &local_list,
                            archive_rows.as_ref(),
                            &footer_list,
                            &scroll,
                            key,
                        );
                        return glib::Propagation::Stop;
                    }
                    super::center_keys::FooterKey::Pass => {}
                }
            } else if catalog_local_key(
                &open_list,
                &owners,
                &clone_list,
                &local_list,
                archive_rows.as_ref(),
                &footer_list,
                &scroll,
                key,
            ) {
                return glib::Propagation::Stop;
            }
            if footer_selected {
                return glib::Propagation::Proceed;
            }
            let nudge_list = std::iter::once(&open_list)
                .chain(owners.iter())
                .chain([&clone_list, &local_list])
                .find(|rows| {
                    rows.selected_row()
                        .is_some_and(|row| super::center_search::row_is_shown(&row))
                })
                .cloned()
                .or_else(|| {
                    archive_rows.as_ref().and_then(|rows| {
                        rows.selected_row()
                            .is_some_and(|row| super::center_search::row_is_shown(&row))
                            .then(|| rows.clone())
                    })
                })
                .or_else(|| owners.first().cloned())
                .unwrap_or_else(|| open_list.clone());
            if catalog_list_nudge(&nudge_list, &scroll, key) {
                return glib::Propagation::Stop;
            }
            glib::Propagation::Proceed
        }
    ));
    dialog.add_controller(keys);
    search.set_key_capture_widget(Some(&dialog));
    list.set_can_focus(true);
    // can-focus false blocks every descendant, so rows could never take focus.
    scroll.set_focusable(false);
    *reload.github_catalog_list.borrow_mut() = Some(list.clone());
    *reload.github_catalog_empty.borrow_mut() = Some(empty.clone());
    *reload.github_catalog_pane.borrow_mut() = Some(pane);
    *reload.github_catalog_dialog.borrow_mut() = Some(dialog.clone());
    *reload.github_catalog_stack.borrow_mut() = Some(catalog_stack.clone());
    *reload.github_catalog_footer.borrow_mut() = Some(footer_row.clone());
    *reload.github_archive_center.borrow_mut() = Some(archives_page.clone());
    search.connect_search_changed(clone!(
        #[strong]
        reload,
        move |_| apply_catalog_search(&reload, true)
    ));
    footer_row.connect_activated(clone!(
        #[strong]
        reload,
        move |_| show_archived_repositories(&reload, catalog_signed_in(&reload))
    ));
    archives_page.back.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| leave_archived_repositories(&reload)
    ));
    archives_page.sign_in.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| start_github_sign_in(&reload)
    ));
    {
        let page = archives_page.clone();
        let selected_archive = selected_archive.clone();
        archives_page.list.connect_row_selected(clone!(
            #[strong]
            reload,
            move |_, row| {
                if let Some(row) = row {
                    let path = PathBuf::from(row.widget_name().as_str());
                    archive_center::show_archive_identity(
                        &page,
                        &path,
                        &crate::host::linux::common::library::platform_identity_cache_dir(),
                    );
                    *selected_archive.borrow_mut() = Some(path);
                } else {
                    selected_archive.borrow_mut().take();
                }
                refresh_restore_offer(&reload);
                super::archive_freshness::request_archive_freshness(&reload);
                reapply_open_catalog_size(&reload);
            }
        ));
    }
    archives_page.restore.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        selected_archive,
        move |_| activate_archive_button(&reload, &selected_archive)
    ));
    archives_page.export_zip.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        selected_archive,
        move |_| {
            if let Some(path) = selected_archive.borrow().clone() {
                present_export_for_path(&reload, &path);
            }
        }
    ));
    archives_page.show_files.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        selected_archive,
        move |_| {
            if let Some(path) = selected_archive.borrow().clone() {
                super::files_reveal::show_archive_in_files(&reload, &path);
            }
        }
    ));
    archives_page.delete_zip.connect_clicked(clone!(
        #[strong]
        reload,
        #[strong]
        selected_archive,
        move |_| delete_selected_archive(&reload, &selected_archive)
    ));
    fill_github_catalog_rows(reload, &list, &empty, true);
    if catalog_signed_in(reload) {
        refresh_github_repos(reload, github::GithubNetworkReason::FirstEnter, false);
    }
    let parked_default = Rc::new(RefCell::new(None::<gtk::Widget>));
    dialog.connect_closed(clone!(
        #[strong]
        reload,
        #[strong]
        parked_default,
        move |_| {
            reload.github_catalog_list.borrow_mut().take();
            reload.github_catalog_empty.borrow_mut().take();
            reload.github_catalog_pane.borrow_mut().take();
            reload.github_catalog_dialog.borrow_mut().take();
            reload.github_catalog_stack.borrow_mut().take();
            reload.github_catalog_footer.borrow_mut().take();
            reload.github_archive_center.borrow_mut().take();
            reload.github_catalog_selected.borrow_mut().take();
            reload.center_row_status.borrow_mut().clear();
            let status_gen = reload.center_row_status_gen.get().saturating_add(1);
            reload.center_row_status_gen.set(status_gen);
            let status_poll = reload.center_row_status_poll.borrow_mut().take();
            if let Some(id) = status_poll {
                id.remove();
            }
            reload.github_catalog_about_edit_key.borrow_mut().take();
            let gen = reload.github_catalog_update_gen.get().saturating_add(1);
            reload.github_catalog_update_gen.set(gen);
            *reload.github_catalog_primary.borrow_mut() = github::GithubCatalogPrimary::None;
            reload
                .github_catalog_about_inflight_slug
                .borrow_mut()
                .take();
            finish_github_catalog_refresh_progress(&reload);
            cancel_catalog_focus_idle(&reload);
            restore_catalog_window_default(&reload, &parked_default);
            sync_repo_chrome(&reload);
        }
    ));
    clear_catalog_window_default(reload, &parked_default);
    if !reuse_host {
        dialog.present(Some(&reload.overlay));
    }
    let focus_reload = reload.clone();
    schedule_catalog_focus_idle(reload, move || {
        if !catalog_dialog_is_open(&focus_reload) {
            return;
        }
        if let Some(row) = open_list.selected_row() {
            grab_row_when_mapped(&focus_reload, row);
            return;
        }
        if let Some(row) = clone_list.selected_row() {
            grab_row_when_mapped(&focus_reload, row);
            return;
        }
        if let Some(row) = local_list.selected_row() {
            grab_row_when_mapped(&focus_reload, row);
            return;
        }
        catalog_focus_selected_row(&list);
        if list.selected_row().is_none() {
            list.grab_focus();
        }
    });
}

pub(crate) fn sync_catalog_clone_header(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let label = reload.clone_queue.borrow().header_button_label();
    pane.clone_header_label.set_text(&label);
}

pub(crate) fn begin_github_catalog_refresh_progress(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    pane.refresh.set_sensitive(false);
    pane.refresh
        .update_property(&[gtk::accessible::Property::Label(
            github::GITHUB_CATALOG_REFRESHING,
        )]);
    pane.refresh_icon.set_opacity(0.0);
    pane.refresh_spin.set_opacity(1.0);
    pane.refresh_spin.start();
}

pub(crate) fn finish_github_catalog_refresh_progress(reload: &HistoryReload) {
    if let Some(id) = reload.github_catalog_refresh_pulse.borrow_mut().take() {
        id.remove();
    }
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    pane.refresh_spin.stop();
    pane.refresh_spin.set_opacity(0.0);
    pane.refresh_icon.set_opacity(1.0);
    pane.refresh
        .update_property(&[gtk::accessible::Property::Label(
            github::GITHUB_CATALOG_REFRESH,
        )]);
    pane.refresh.set_sensitive(true);
}

fn archive_overflow_button(root: &gtk::Widget) -> Option<gtk::MenuButton> {
    if root.has_css_class("repo-icon-overflow") {
        return root.clone().downcast().ok();
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = archive_overflow_button(&node) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

/// Close the archive card ⋯ menu when it is open. The page stays where it is.
fn dismiss_archive_overflow(page: &gtk::Widget) -> bool {
    let Some(menu) = archive_overflow_button(page) else {
        return false;
    };
    let open = menu.is_active() || menu.popover().is_some_and(|popover| popover.is_visible());
    if !open {
        return false;
    }
    menu.popdown();
    true
}

/// Focus sits in a popover that is still open. A closed popover must not eat Escape.
fn focus_in_open_popover(widget: &gtk::Widget) -> bool {
    if !super::center_keys::widget_in_popover(widget) {
        return false;
    }
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if let Some(popover) = node.downcast_ref::<gtk::Popover>() {
            return popover.is_visible();
        }
        current = node.parent();
    }
    false
}

/// Keys while Archived Repositories is the visible page.
///
/// Arrows move that list and stop at the ends. Enter follows the action
/// button: Restore unpacks, Open opens the restored folder, and any other
/// label is left alone. Escape returns to Repository Center.
fn archive_page_key(
    list: &gtk::ListBox,
    scroll: &gtk::ScrolledWindow,
    reload: &HistoryReload,
    selected: &Rc<RefCell<Option<PathBuf>>>,
    key: gtk::gdk::Key,
) -> glib::Propagation {
    match key {
        gtk::gdk::Key::Up
        | gtk::gdk::Key::KP_Up
        | gtk::gdk::Key::Down
        | gtk::gdk::Key::KP_Down
        | gtk::gdk::Key::Home
        | gtk::gdk::Key::End
        | gtk::gdk::Key::Page_Up
        | gtk::gdk::Key::Page_Down => {
            catalog_list_nudge(list, scroll, key);
            glib::Propagation::Stop
        }
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => {
            let actionable = reload
                .github_archive_center
                .borrow()
                .clone()
                .is_some_and(|center| center.restore.is_visible() && center.restore.is_sensitive());
            if actionable {
                match archive_button_label(reload).as_str() {
                    archive_center::ARCHIVE_ACTION_OPEN => open_restored_selection(reload),
                    archive_center::ARCHIVE_ACTION_RESTORE => {
                        restore_selected_archive(reload, selected);
                    }
                    _ => {}
                }
            }
            glib::Propagation::Stop
        }
        gtk::gdk::Key::Escape => {
            leave_archived_repositories(reload);
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Proceed,
    }
}

fn archive_button_label(reload: &HistoryReload) -> String {
    reload
        .github_archive_center
        .borrow()
        .clone()
        .and_then(|center| center.restore.label().map(|text| text.to_string()))
        .unwrap_or_default()
}

fn activate_archive_button(reload: &HistoryReload, selected: &Rc<RefCell<Option<PathBuf>>>) {
    let actionable = reload
        .github_archive_center
        .borrow()
        .clone()
        .is_some_and(|center| center.restore.is_visible() && center.restore.is_sensitive());
    if !actionable {
        return;
    }
    match archive_button_label(reload).as_str() {
        archive_center::ARCHIVE_ACTION_OPEN => open_restored_selection(reload),
        archive_center::ARCHIVE_ACTION_RESTORE => restore_selected_archive(reload, selected),
        _ => {}
    }
}

fn catalog_list_nudge(
    list: &gtk::ListBox,
    scroll: &gtk::ScrolledWindow,
    key: gtk::gdk::Key,
) -> bool {
    let Some(row) = super::center_search::nudge_visible(list, key) else {
        return false;
    };
    list.select_row(Some(&row));
    row.grab_focus();
    catalog_ensure_row_visible(scroll, row.upcast_ref());
    true
}

fn catalog_ensure_row_visible(scroll: &gtk::ScrolledWindow, widget: &gtk::Widget) {
    let Some(bounds) = widget.compute_bounds(scroll) else {
        return;
    };
    let adj = scroll.vadjustment();
    let y = f64::from(bounds.y());
    let height = f64::from(bounds.height());
    let value = adj.value();
    let page = adj.page_size();
    if page < 32.0 {
        return;
    }
    if y < 0.0 {
        adj.set_value(value + y);
    } else if y + height > page {
        adj.set_value(value + (y + height - page));
    }
}

/// Center details page: the shared card, its panel, and the shared page insets.
pub(crate) struct CenterPreviewPage {
    pub page: gtk::Box,
    pub about: GithubAboutEditor,
    pub card: super::repo_card::RepoCard,
    pub panel: super::repo_panel::RepoPanelChrome,
}

pub(crate) fn build_center_preview_page() -> CenterPreviewPage {
    let about = build_github_about_editor();
    let card = super::repo_card::build_repo_card(&about.root);
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    let page = card.root.clone();
    page.set_vexpand(true);
    page.set_valign(gtk::Align::Start);
    lock_preview_row(&page);
    CenterPreviewPage {
        page,
        about,
        card,
        panel,
    }
}

fn build_github_catalog_preview(
    reload: &HistoryReload,
    refresh: gtk::Button,
    refresh_icon: gtk::Image,
    refresh_spin: gtk::Spinner,
    clone_header_label: gtk::Label,
    fix_sign_in: gtk::Button,
    search: gtk::SearchEntry,
    search_state: super::center_search::SearchState,
    archive_box: gtk::Box,
    archive_list: gtk::ListBox,
    search_empty: gtk::Label,
) -> (gtk::Box, GithubCatalogPane) {
    debug_assert_eq!(GITHUB_CATALOG_ABOUT_MIN_HEIGHT, REPO_CARD_ABOUT_HEIGHT);
    let preview = build_center_preview_page();
    preview
        .about
        .frame
        .set_min_content_height(GITHUB_CATALOG_ABOUT_MIN_HEIGHT);
    preview
        .about
        .frame
        .set_max_content_height(GITHUB_CATALOG_ABOUT_MIN_HEIGHT);
    let about_editor = preview.about;
    let about = about_editor.view.clone();
    let about_edit = about_editor.button.clone();
    let about_cancel = about_editor.cancel.clone();
    let about_source_info = about_editor.source_info.clone();
    let about_spin = about_editor.spin.clone();
    let stars = about_editor.stars.clone();
    let watching = about_editor.watching.clone();
    let forks = about_editor.forks.clone();
    about_edit.set_visible(false);
    let open_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    super::center_open::connect_row_double_click(reload, &open_list);
    let open_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    open_box.set_visible(false);
    let github_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    github_box.set_visible(false);
    let owner_host = gtk::Box::new(gtk::Orientation::Vertical, 12);
    let clone_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    super::center_open::connect_row_double_click(reload, &clone_list);
    let clone_empty = gtk::Label::builder()
        .label("No cloned repositories")
        .halign(gtk::Align::Start)
        .css_classes(["dim-label"])
        .build();
    let clone_group_button = gtk::Button::with_label("Clone");
    clone_group_button.set_widget_name("clone-from-github-empty");
    clone_group_button.set_halign(gtk::Align::Start);
    clone_group_button.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            let _ = super::github_home::open_clone_panel(&reload);
        }
    ));
    let local_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    super::center_open::connect_row_double_click(reload, &local_list);
    let local_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let panel = preview.panel;
    super::repo_panel::connect_repo_panel(
        &panel,
        clone!(
            #[strong]
            reload,
            move |action, target| {
                super::repo_panel::dispatch_repo_panel(&reload, action, target);
            }
        ),
    );
    super::repo_panel::connect_card_menu(&panel, reload);
    about_edit.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| toggle_catalog_about_edit(&reload)
    ));
    about_cancel.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| cancel_catalog_about_edit(&reload)
    ));
    let card = preview.card;
    card.title.set_text("Select a repository");
    card.icon_menu.set_visible(false);
    clear_logo_action(&card.logo_button);
    card.logo_button.set_tooltip_text(None);
    let page = preview.page;
    let freshness = card.archive.clone();
    let freshness_click = freshness.clone();
    super::archive_freshness::connect_archive_state_button(&freshness, move |action, _path| {
        if action != super::archive_freshness::ArchiveIconAction::Options {
            return;
        }
        let freshness_click = freshness_click.clone();
        glib::idle_add_local_once(move || {
            super::archive_popover::popup(&freshness_click);
        });
    });
    let pane = GithubCatalogPane {
        title: card.title,
        logo: card.logo,
        logo_button: card.logo_button,
        icon_menu: card.icon_menu,
        subtitle: card.kind,
        about,
        about_edit,
        about_cancel,
        about_source_info,
        about_spin,
        stars,
        watching,
        forks,
        panel,
        open_box,
        open_list,
        github_box,
        owner_host,
        owner_lists: Rc::new(RefCell::new(Vec::new())),
        clone_list,
        clone_empty,
        clone_group_button,
        local_box,
        local_list,
        refresh,
        refresh_icon,
        refresh_spin,
        clone_header_label,
        fix_sign_in,
        search,
        search_state,
        archive_box,
        archive_list,
        search_empty,
        freshness,
        stored_freshness: Rc::new(RefCell::new(None)),
        archive_menu: card.archive.menu.clone(),
    };
    super::card_archive_menu::connect_open_archive(
        &pane.archive_menu,
        pane.freshness.worktree.clone(),
        reload,
    );
    super::card_archive_menu::connect_auto_update(
        &pane.archive_menu,
        &pane.freshness.popover,
        pane.freshness.worktree.clone(),
        reload,
    );
    (page, pane)
}

/// Drops the catalog-row quiet flag when a refresh rebuild finishes.
struct CatalogRowQuiet(Rc<Cell<bool>>);

impl Drop for CatalogRowQuiet {
    fn drop(&mut self) {
        self.0.set(false);
    }
}

fn catalog_scroll_offset(widget: &gtk::Widget) -> Option<(gtk::ScrolledWindow, f64)> {
    let mut parent = widget.parent();
    while let Some(node) = parent {
        if let Ok(scroll) = node.clone().downcast::<gtk::ScrolledWindow>() {
            return Some((scroll.clone(), scroll.vadjustment().value()));
        }
        parent = node.parent();
    }
    None
}

/// Put the list back after a rebuild. Row height is not known until allocate.
fn restore_catalog_scroll(scroll: gtk::ScrolledWindow, value: f64) {
    let tries = Cell::new(0u8);
    glib::idle_add_local(move || {
        let n = tries.get();
        tries.set(n.saturating_add(1));
        let adj = scroll.vadjustment();
        let max = (adj.upper() - adj.page_size()).max(0.0);
        let waiting = value > 0.5 && max + 0.5 < value;
        if waiting && n < 30 {
            return glib::ControlFlow::Continue;
        }
        adj.set_value(value.min(max));
        glib::ControlFlow::Break
    });
}

fn owner_lists(pane: &GithubCatalogPane) -> Vec<gtk::ListBox> {
    pane.owner_lists.borrow().clone()
}

fn owner_row_selected(lists: &[gtk::ListBox]) -> bool {
    lists.iter().any(|list| list.selected_row().is_some())
}

fn selected_owner_row(lists: &[gtk::ListBox]) -> Option<gtk::ListBoxRow> {
    lists.iter().find_map(|list| {
        list.selected_row()
            .filter(super::center_search::row_is_shown)
    })
}

fn first_shown_owner(lists: &[gtk::ListBox]) -> Option<gtk::ListBoxRow> {
    lists.iter().find_map(super::center_search::first_shown)
}

fn select_row_in_its_list(lists: &[gtk::ListBox], row: &gtk::ListBoxRow) {
    for list in lists {
        let mut index = 0;
        while let Some(candidate) = list.row_at_index(index) {
            if candidate == *row {
                list.select_row(Some(row));
                return;
            }
            index += 1;
        }
    }
}

fn unselect_owner_lists(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    for list in owner_lists(&pane) {
        list.unselect_all();
    }
}

fn clear_box_children(parent: &gtk::Box) {
    while let Some(child) = parent.first_child() {
        parent.remove(&child);
    }
}

fn rebuild_owner_sections(
    reload: &HistoryReload,
    pane: &GithubCatalogPane,
    rows: &[(github::GithubRemoteRepo, Option<PathBuf>)],
) {
    clear_box_children(&pane.owner_host);
    let login = settings::load_github_login(reload.settings.as_ref());
    let owners: Vec<&str> = rows.iter().map(|(repo, _)| repo.owner.as_str()).collect();
    let sections = github::github_owner_sections(&owners, &login);
    let mut lists = Vec::new();
    for section in sections {
        let group = gtk::Box::new(gtk::Orientation::Vertical, 6);
        group.set_widget_name(&format!("github-owner-{}", section.owner));
        let heading = gtk::Label::builder()
            .label(&section.owner)
            .halign(gtk::Align::Start)
            .css_classes(["dim-label"])
            .build();
        let list = gtk::ListBox::builder()
            .selection_mode(gtk::SelectionMode::Single)
            .css_classes(["boxed-list"])
            .build();
        list.set_can_focus(true);
        for index in &section.indexes {
            let Some((repo, path)) = rows.get(*index) else {
                continue;
            };
            list.append(&library_github_repo_row(reload, repo, path.clone()));
        }
        group.append(&heading);
        group.append(&list);
        pane.owner_host.append(&group);
        super::center_search::bind_list(&list, &pane.search_state);
        super::center_open::connect_row_double_click(reload, &list);
        connect_owner_list(reload, &list);
        lists.push(list);
    }
    *pane.owner_lists.borrow_mut() = lists;
}

fn connect_owner_list(reload: &HistoryReload, list: &gtk::ListBox) {
    list.connect_row_selected(clone!(
        #[strong]
        reload,
        #[strong]
        list,
        move |_, row| {
            if reload.github_catalog_row_quiet.get() {
                return;
            }
            let pane = reload.github_catalog_pane.borrow().clone();
            let owners = pane.as_ref().map(owner_lists).unwrap_or_default();
            let other_selected = owners
                .iter()
                .any(|other| other != &list && other.selected_row().is_some())
                || pane.as_ref().is_some_and(|pane| {
                    pane.clone_list.selected_row().is_some()
                        || pane.local_list.selected_row().is_some()
                        || pane.open_list.selected_row().is_some()
                        || pane.archive_list.selected_row().is_some()
                });
            if row.is_none() && other_selected {
                return;
            }
            if row.is_some() {
                for other in &owners {
                    if other != &list {
                        other.unselect_all();
                    }
                }
                if let Some(pane) = pane.as_ref() {
                    pane.clone_list.unselect_all();
                    pane.local_list.unselect_all();
                    pane.open_list.unselect_all();
                    pane.archive_list.unselect_all();
                }
                if let Some(placeholder) = reload.github_catalog_list.borrow().clone() {
                    if placeholder != list {
                        placeholder.unselect_all();
                    }
                }
                unselect_catalog_footer(&reload);
            }
            let slug = row.and_then(|row| {
                row.downcast_ref::<adw::ActionRow>()
                    .map(|action| action.title().to_string())
            });
            paint_github_catalog_preview(&reload, slug.as_deref());
            sync_repo_chrome(&reload);
        }
    ));
    list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            activate_github_catalog_primary(&reload, action.title().as_str());
        }
    ));
}

pub(crate) fn fill_github_catalog_rows(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    empty: &gtk::Label,
    focus: bool,
) {
    let keep_focus = focus || super::center_open::list_has_focus(reload);
    let place = if focus {
        None
    } else {
        let pane = reload.github_catalog_pane.borrow().clone();
        pane.as_ref()
            .and_then(|pane| catalog_scroll_offset(pane.github_box.upcast_ref()))
            .or_else(|| catalog_scroll_offset(list.upcast_ref()))
    };
    reload.github_catalog_row_quiet.set(true);
    let _quiet = CatalogRowQuiet(Rc::clone(&reload.github_catalog_row_quiet));
    let keep_slug = reload.github_catalog_selected.borrow().clone();
    let keep_local = catalog_unlinked_preview_path(reload);
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    reload.center_row_status.borrow_mut().clear();
    let status_gen = reload.center_row_status_gen.get().saturating_add(1);
    reload.center_row_status_gen.set(status_gen);
    let status_poll = reload.center_row_status_poll.borrow_mut().take();
    if let Some(id) = status_poll {
        id.remove();
    }
    clear_catalog_list(list);
    clear_catalog_list(&pane.open_list);
    clear_catalog_list(&pane.clone_list);
    clear_catalog_list(&pane.local_list);
    let cache = reload.github_repos.borrow().clone();
    if github::github_picker_should_read_remotes(&cache) {
        for (path, mark) in reload.library_github_marks.borrow().iter() {
            let snap = library::cache::load_library_row_cache(path);
            let local = snap
                .as_ref()
                .and_then(library::cache::LibraryRowSnapshot::github_ref)
                .or_else(|| library_github_ref(path));
            paint_library_github_mark(mark, snap.as_ref(), &cache);
            if snap.is_none() {
                mark.set_visible(github::github_picker_badge(local.as_ref(), &cache));
            }
        }
        sync_library_github_heading_pulse(reload);
    }
    let signed_in = catalog_signed_in(reload);
    pane.github_box
        .set_visible(github::catalog_on_github_visible(signed_in));
    let paths = catalog_worktree_paths(reload);
    let links: Vec<(PathBuf, github::GithubRepoRef)> = paths
        .iter()
        .filter_map(|path| catalog_github_link(path).map(|link| (path.clone(), link)))
        .collect();
    let active = reload.opened_repo.borrow().clone();
    let active_link = active.as_ref().and_then(|path| {
        links
            .iter()
            .find(|(candidate, _)| catalog_same_path(candidate, path))
            .map(|(_, link)| link.clone())
    });
    let active_slug = github_catalog_opened_slug(reload)
        .or_else(|| active_link.as_ref().map(github::GithubRepoRef::slug));
    let mut locals = HashMap::new();
    let mut shown: Vec<String> = Vec::new();
    for (path, link) in &links {
        if !crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked)
        {
            continue;
        }
        let slug = catalog_slug_for_link(link, &cache);
        locals.insert(slug.to_ascii_lowercase(), path.clone());
        shown.push(slug.to_ascii_lowercase());
        if active
            .as_ref()
            .is_some_and(|open| catalog_same_path(open, path))
        {
            continue;
        }
        if !github::catalog_github_row_visible(&slug, active_slug.as_deref()) {
            continue;
        }
        let repo = catalog_repo_for_link(&cache, link);
        pane.clone_list
            .append(&library_github_repo_row(reload, &repo, Some(path.clone())));
    }
    let mut github_rows: Vec<(github::GithubRemoteRepo, Option<PathBuf>)> = Vec::new();
    if signed_in {
        for repo in &cache {
            let slug = repo.slug();
            if !github::catalog_github_row_visible(&slug, active_slug.as_deref()) {
                continue;
            }
            if shown.iter().any(|have| have.eq_ignore_ascii_case(&slug)) {
                continue;
            }
            let local_path = links.iter().find_map(|(path, link)| {
                github::github_picker_is_cloned(repo, std::slice::from_ref(link))
                    .then(|| path.clone())
            });
            if let Some(path) = local_path.as_ref() {
                locals.insert(slug.to_ascii_lowercase(), path.clone());
            }
            shown.push(slug.to_ascii_lowercase());
            github_rows.push((repo.clone(), local_path));
        }
        for (path, link) in &links {
            if active
                .as_ref()
                .is_some_and(|open| catalog_same_path(open, path))
            {
                continue;
            }
            let slug = catalog_slug_for_link(link, &cache);
            if !github::catalog_github_row_visible(&slug, active_slug.as_deref()) {
                continue;
            }
            if shown.iter().any(|have| have.eq_ignore_ascii_case(&slug)) {
                continue;
            }
            let repo = catalog_repo_for_link(&cache, link);
            locals.insert(slug.to_ascii_lowercase(), path.clone());
            shown.push(slug.to_ascii_lowercase());
            github_rows.push((repo, Some(path.clone())));
        }
    }
    rebuild_owner_sections(reload, &pane, &github_rows);
    let has_clones = list_row_count(&pane.clone_list) > 0;
    pane.clone_list.set_visible(has_clones);
    pane.clone_empty.set_visible(!has_clones);
    pane.clone_group_button.set_visible(!has_clones);
    if let Some(path) = active.as_ref() {
        pane.open_box.set_visible(true);
        if let Some(link) = active_link.as_ref() {
            let slug = catalog_slug_for_link(link, &cache);
            let repo = catalog_repo_for_link(&cache, link);
            locals.insert(slug.to_ascii_lowercase(), path.clone());
            pane.open_list
                .append(&library_github_repo_row(reload, &repo, Some(path.clone())));
        } else if github::github_catalog_show_local_row(true, active_slug.as_deref()) {
            let login = settings::load_github_login(reload.settings.as_ref());
            let status = reload.changes.last.borrow();
            let head = status
                .as_ref()
                .map(super::repo_facts::RepoHeadFacts::from_status);
            let class =
                super::repo_facts::classify_repo_sync(path, head, &login, &[], None, None).ok();
            if let Some(class) = class.as_ref() {
                let checked = reload.github_catalog_sync_checked.borrow().contains(path);
                if !checked {
                    reload.github_catalog_panel_cache.borrow_mut().insert(
                        path.clone(),
                        super::center_panel::CatalogPanelSnapshot {
                            offer: class.offer,
                            linked: false,
                            head_born: class.head_born,
                            ahead: class.ahead,
                            behind: class.behind,
                            publish: class.publish,
                            catalog_need: None,
                            head,
                        },
                    );
                }
            }
            pane.open_list.append(&catalog_unlinked_row(reload, path));
        }
    } else {
        pane.open_box.set_visible(false);
    }
    for path in &paths {
        if active
            .as_ref()
            .is_some_and(|open| catalog_same_path(open, path))
        {
            continue;
        }
        let linked = links
            .iter()
            .any(|(candidate, _)| catalog_same_path(candidate, path));
        if github::catalog_membership(false, linked) != github::CatalogMembership::Local {
            continue;
        }
        pane.local_list.append(&catalog_unlinked_row(reload, path));
    }
    pane.local_list
        .set_visible(list_row_count(&pane.local_list) > 0);
    *reload.github_catalog_locals.borrow_mut() = locals;
    let github_row_count = github_rows.len();
    if signed_in && github_row_count == 0 {
        empty.set_text(if reload.github_repos_inflight.get() {
            "Listing GitHub repositories…"
        } else if cache.is_empty() {
            "Refresh to list repositories on GitHub."
        } else {
            "No other GitHub repositories."
        });
        empty.set_visible(true);
        list.set_visible(false);
    } else {
        empty.set_visible(false);
        list.set_visible(false);
        if github_row_count > 0 {
            pane.github_box.set_visible(true);
        }
    }
    let owners = owner_lists(&pane);
    pane.open_list.unselect_all();
    pane.clone_list.unselect_all();
    pane.local_list.unselect_all();
    list.unselect_all();
    let restored_local = keep_local.as_ref().is_some_and(|path| {
        select_catalog_path(&pane.open_list, path) || select_catalog_path(&pane.local_list, path)
    });
    if restored_local {
        if pane.open_list.selected_row().is_some() {
            pane.local_list.unselect_all();
        } else {
            pane.open_list.unselect_all();
        }
    } else if let Some(slug) = keep_slug
        .as_deref()
        .map(str::trim)
        .filter(|slug| !slug.is_empty())
    {
        if active_slug
            .as_deref()
            .is_some_and(|active| active.eq_ignore_ascii_case(slug))
            && pane.open_list.row_at_index(0).is_some()
        {
            if let Some(row) = pane.open_list.row_at_index(0) {
                pane.open_list.select_row(Some(&row));
            }
        } else {
            select_github_catalog_slug_in(&owners, &pane.clone_list, slug, false);
        }
    } else if let Some(row) = super::center_search::first_shown(&pane.open_list) {
        pane.open_list.select_row(Some(&row));
    } else if let Some(slug) = github::github_catalog_initial_slug(None, None, &cache) {
        select_github_catalog_slug_in(&owners, &pane.clone_list, &slug, false);
    } else if let Some(row) = super::center_search::first_shown(&pane.clone_list) {
        pane.clone_list.select_row(Some(&row));
    } else if let Some(row) = super::center_search::first_shown(&pane.local_list) {
        pane.local_list.select_row(Some(&row));
    }
    let any_selected = pane.open_list.selected_row().is_some()
        || owner_row_selected(&owners)
        || pane.clone_list.selected_row().is_some()
        || pane.local_list.selected_row().is_some();
    if !any_selected {
        if let Some(row) = super::center_search::first_shown(&pane.open_list) {
            pane.open_list.select_row(Some(&row));
        } else if let Some(row) = first_shown_owner(&owners) {
            select_row_in_its_list(&owners, &row);
        } else if let Some(row) = super::center_search::first_shown(&pane.clone_list) {
            pane.clone_list.select_row(Some(&row));
        } else if let Some(row) = super::center_search::first_shown(&pane.local_list) {
            pane.local_list.select_row(Some(&row));
        }
    }
    refill_catalog_archives(reload, &pane);
    apply_catalog_search(reload, false);
    drop(_quiet);
    paint_catalog_current(reload);
    if keep_focus {
        let open_list = pane.open_list.clone();
        let clone_list = pane.clone_list.clone();
        let local_list = pane.local_list.clone();
        let owners = owners.clone();
        let focus_reload = reload.clone();
        schedule_catalog_focus_idle(reload, move || {
            if !catalog_dialog_is_open(&focus_reload) {
                return;
            }
            if let Some(row) = open_list
                .selected_row()
                .or_else(|| selected_owner_row(&owners))
                .or_else(|| clone_list.selected_row())
                .or_else(|| local_list.selected_row())
            {
                grab_row_when_mapped(&focus_reload, row);
            }
        });
    }
    if let Some((scroll, value)) = place {
        restore_catalog_scroll(scroll, value);
    }
    super::center_row_status::request_pass(reload);
}

/// Queue one Center focus grab. A later queue, or close, drops the previous one.
fn schedule_catalog_focus_idle(reload: &HistoryReload, grab: impl FnOnce() + 'static) {
    let owner = reload.clone();
    let id = glib::idle_add_local_once(move || {
        // Clear the slot before the grab. `SourceId` has no `Drop` remove,
        // and removing a source that is already running is an error.
        let _parked = owner.github_catalog_focus_idle.borrow_mut().take();
        grab();
    });
    let previous = reload.github_catalog_focus_idle.borrow_mut().replace(id);
    if let Some(previous) = previous {
        previous.remove();
    }
}

/// Drop a focus grab that has not run yet. Close owns this, so a later test
/// does not grab a row on the shared main context.
fn cancel_catalog_focus_idle(reload: &HistoryReload) {
    let pending = reload.github_catalog_focus_idle.borrow_mut().take();
    if let Some(pending) = pending {
        pending.remove();
    }
}

fn catalog_dialog_is_open(reload: &HistoryReload) -> bool {
    let dialog = reload.github_catalog_dialog.borrow();
    dialog.is_some()
}

/// Focus `row` now, or when the Center sheet finishes mapping it.
///
/// The map handler grabs only while this Center is still open, then disconnects.
fn grab_row_when_mapped(reload: &HistoryReload, row: gtk::ListBoxRow) {
    let gen = reload.github_catalog_update_gen.get();
    let reload = reload.clone();
    if row.is_mapped() {
        if catalog_focus_still_open(&reload, gen) {
            row.grab_focus();
        }
        return;
    }
    let handler = Rc::new(Cell::new(None));
    let slot = Rc::clone(&handler);
    handler.set(Some(row.connect_map(move |row| {
        if catalog_focus_still_open(&reload, gen) {
            row.grab_focus();
        }
        let id = slot.take();
        if let Some(id) = id {
            row.disconnect(id);
        }
    })));
}

fn catalog_focus_still_open(reload: &HistoryReload, gen: u64) -> bool {
    let generation = reload.github_catalog_update_gen.get();
    let open = catalog_dialog_is_open(reload);
    generation == gen && open
}

fn catalog_window(reload: &HistoryReload) -> Option<gtk::Window> {
    reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
}

/// Drop the main window's default widget while Repository Center is up.
fn clear_catalog_window_default(reload: &HistoryReload, parked: &Rc<RefCell<Option<gtk::Widget>>>) {
    let Some(window) = catalog_window(reload) else {
        return;
    };
    *parked.borrow_mut() = window.default_widget();
    window.set_default_widget(None::<&gtk::Widget>);
}

fn restore_catalog_window_default(
    reload: &HistoryReload,
    parked: &Rc<RefCell<Option<gtk::Widget>>>,
) {
    let Some(window) = catalog_window(reload) else {
        return;
    };
    let parked = parked.borrow_mut().take();
    window.set_default_widget(parked.as_ref());
}

fn catalog_worktree_paths(reload: &HistoryReload) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(root) = settings::load_projects_folder(reload.settings.as_ref()) {
        paths.extend(library::list_worktrees_ordered(&root, 1, &[]).paths);
    }
    if let Some(open) = reload.opened_repo.borrow().clone() {
        if !paths.iter().any(|path| catalog_same_path(path, &open)) {
            paths.insert(0, open);
        }
    }
    paths
}

fn catalog_github_link(path: &Path) -> Option<github::GithubRepoRef> {
    if let Some(state) = crate::worktree::clone_record::read_clone_state(path) {
        if state.linked {
            return Some(state.record.source);
        }
        return library_github_ref(path).filter(|r| {
            !(r.owner.eq_ignore_ascii_case(&state.record.source.owner)
                && r.name.eq_ignore_ascii_case(&state.record.source.name))
        });
    }
    library::cache::load_library_row_cache(path)
        .as_ref()
        .and_then(library::cache::LibraryRowSnapshot::github_ref)
        .or_else(|| library_github_ref(path))
}

fn catalog_slug_for_link(
    link: &github::GithubRepoRef,
    cache: &[github::GithubRemoteRepo],
) -> String {
    github::github_catalog_slug_for_opened(Some(link), cache).unwrap_or_else(|| link.slug())
}

fn catalog_repo_for_link(
    cache: &[github::GithubRemoteRepo],
    link: &github::GithubRepoRef,
) -> github::GithubRemoteRepo {
    cache
        .iter()
        .find(|repo| github::github_picker_is_cloned(repo, std::slice::from_ref(link)))
        .cloned()
        .unwrap_or_else(|| {
            github::GithubRemoteRepo::new(
                link.owner.clone(),
                link.name.clone(),
                format!("https://github.com/{}.git", link.slug()),
                false,
            )
        })
}

fn clear_catalog_list(list: &gtk::ListBox) {
    list.unselect_all();
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

/// Rows the filter still shows, in section order. The footer is not included.
fn catalog_shown_selection(
    open_list: &gtk::ListBox,
    github_lists: &[gtk::ListBox],
    clone_list: &gtk::ListBox,
    local_list: &gtk::ListBox,
    archive_list: Option<&gtk::ListBox>,
) -> Option<gtk::ListBoxRow> {
    let mut lists = vec![open_list];
    lists.extend(github_lists);
    lists.push(clone_list);
    lists.push(local_list);
    for list in lists {
        if let Some(row) = list
            .selected_row()
            .filter(super::center_search::row_is_shown)
        {
            return Some(row);
        }
    }
    archive_list.and_then(|list| {
        list.selected_row()
            .filter(super::center_search::row_is_shown)
    })
}

fn unselect_catalog_footer(reload: &HistoryReload) {
    let footer = reload.github_catalog_footer.borrow().clone();
    let Some(footer) = footer else {
        return;
    };
    let parent = footer
        .parent()
        .and_then(|widget| widget.downcast::<gtk::ListBox>().ok());
    if let Some(list) = parent {
        list.unselect_all();
    }
}

/// Score the current rows once and show or hide the archive section.
///
/// `select_first` is set on a query change. A rebuild passes false and only
/// moves the highlight when the restored row is no longer shown.
fn sync_owner_group_visibility(lists: &[gtk::ListBox], query: &str) {
    let blank = super::center_search::query_is_blank(query);
    for list in lists {
        let shown = if blank {
            list_row_count(list) > 0
        } else {
            super::center_search::shown_count(list) > 0
        };
        if let Some(group) = list.parent() {
            group.set_visible(shown);
        }
    }
}

fn apply_catalog_search(reload: &HistoryReload, select_first: bool) {
    let pane = reload.github_catalog_pane.borrow().clone();
    let Some(pane) = pane else {
        return;
    };
    let owners = owner_lists(&pane);
    let mut lists = vec![&pane.open_list];
    lists.extend(owners.iter());
    lists.push(&pane.clone_list);
    lists.push(&pane.local_list);
    lists.push(&pane.archive_list);
    super::center_search::assign_indexes(&lists);
    let query = pane.search.text().to_string();
    super::center_search::publish_scores(&pane.search_state, &lists, &query);
    sync_owner_group_visibility(&owners, &query);
    if super::center_search::query_is_blank(&query) {
        pane.archive_box.set_visible(false);
        pane.search_empty.set_visible(false);
        return;
    }
    let archive_hits = super::center_search::shown_count(&pane.archive_list) > 0;
    pane.archive_box.set_visible(archive_hits);
    let any = super::center_search::shown_count(&pane.open_list) > 0
        || owners
            .iter()
            .any(|list| super::center_search::shown_count(list) > 0)
        || super::center_search::shown_count(&pane.clone_list) > 0
        || super::center_search::shown_count(&pane.local_list) > 0
        || archive_hits;
    if !any {
        pane.open_list.unselect_all();
        unselect_owner_lists(reload);
        pane.clone_list.unselect_all();
        pane.local_list.unselect_all();
        pane.archive_list.unselect_all();
        unselect_catalog_footer(reload);
        pane.search_empty
            .set_text(&super::center_search::empty_copy(&query));
        pane.search_empty.set_visible(true);
        return;
    }
    pane.search_empty.set_visible(false);
    let dialog = reload.github_catalog_dialog.borrow().clone();
    let entry_focus = dialog.is_some_and(|dialog| {
        super::center_search::focus_is_entry(dialog.focus().as_ref(), &pane.search)
    });
    let shown = catalog_shown_selection(
        &pane.open_list,
        &owners,
        &pane.clone_list,
        &pane.local_list,
        Some(&pane.archive_list),
    );
    if (select_first || shown.is_none())
        && super::center_search::select_first_match(&lists, !entry_focus)
    {
        unselect_catalog_footer(reload);
    }
}

fn refill_catalog_archives(reload: &HistoryReload, pane: &GithubCatalogPane) {
    clear_catalog_list(&pane.archive_list);
    let Some(root) = settings::load_projects_folder(reload.settings.as_ref()) else {
        return;
    };
    for zip in library::archives::list_archive_zips(&root) {
        pane.archive_list
            .append(&super::center_search::archive_row(&zip));
    }
}

/// The header search is live on the catalog and inactive on Archived Repositories.
fn set_catalog_search_live(reload: &HistoryReload, live: bool) {
    let pane = reload.github_catalog_pane.borrow().clone();
    let dialog = reload.github_catalog_dialog.borrow().clone();
    let Some(pane) = pane else {
        return;
    };
    let Some(dialog) = dialog else {
        return;
    };
    if live {
        pane.search.set_sensitive(true);
        pane.search.set_key_capture_widget(Some(&dialog));
    } else {
        pane.search.set_text("");
        pane.search.set_sensitive(false);
        pane.search.set_key_capture_widget(None::<&gtk::Widget>);
    }
}

/// The Center card is showing `path` (an unlinked row, or the selected clone).
#[must_use]
pub(crate) fn center_shows_path(reload: &HistoryReload, path: &Path) -> bool {
    if let Some(shown) = catalog_unlinked_preview_path(reload) {
        return catalog_same_path(&shown, path);
    }
    let slug = reload.github_catalog_selected.borrow().clone();
    let Some(slug) = slug.filter(|slug| !slug.trim().is_empty()) else {
        return false;
    };
    let key = slug.to_ascii_lowercase();
    let local = reload.github_catalog_locals.borrow().get(&key).cloned();
    local.is_some_and(|local| catalog_same_path(&local, path))
}

pub(crate) fn catalog_row_path(row: &gtk::ListBoxRow) -> Option<PathBuf> {
    let name = row.widget_name();
    let name = name.as_str();
    if !name.starts_with('/') {
        return None;
    }
    Some(PathBuf::from(name))
}

fn select_catalog_path(list: &gtk::ListBox, path: &Path) -> bool {
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if catalog_row_path(&row).is_some_and(|row_path| catalog_same_path(&row_path, path)) {
            list.select_row(Some(&row));
            return true;
        }
        index += 1;
    }
    false
}

/// Path of the selected unlinked row in **Open now** or **Local Repositories**.
pub(crate) fn catalog_unlinked_preview_path(reload: &HistoryReload) -> Option<PathBuf> {
    let pane = reload.github_catalog_pane.borrow().clone()?;
    for list in [&pane.open_list, &pane.local_list] {
        let Some(row) = list.selected_row() else {
            continue;
        };
        if row.has_css_class("library-github-local") {
            return catalog_row_path(&row);
        }
    }
    None
}

/// The selected unlinked row is the repository already open in the main window.
pub(crate) fn catalog_unlinked_preview_is_opened(reload: &HistoryReload) -> Option<PathBuf> {
    let path = catalog_unlinked_preview_path(reload)?;
    let opened = reload.opened_repo.borrow().clone()?;
    catalog_same_path(&path, &opened).then_some(path)
}

/// Create & Push applies only when the open repository has no github.com remote.
pub(crate) fn catalog_has_unlinked_open(reload: &HistoryReload) -> bool {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    catalog_github_link(&path).is_none()
}

pub(crate) fn catalog_unlinked_row(reload: &HistoryReload, path: &Path) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(recents::basename_label(path))
        .subtitle(github::GITHUB_CATALOG_LOCAL_SUBTITLE)
        .activatable(false)
        .css_classes(["library-github-local"])
        .build();
    row.set_widget_name(&path.to_string_lossy());
    super::center_search::remember_name(&row, &recents::basename_label(path));
    let icon = catalog_list_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC));
    icon.add_css_class("library-github-local-mark");
    icon.update_property(&[gtk::accessible::Property::Label("Git Manager")]);
    paint_bound_list_icon(&icon, path, APP_ICON_SYMBOLIC);
    row.add_prefix(&icon);
    let opened = reload.opened_repo.borrow().clone();
    let is_open = opened
        .as_ref()
        .is_some_and(|open| catalog_same_path(open, path));
    super::center_row_status::attach(reload, &row, Some(path));
    row.add_suffix(&super::center_open::row_open_button(reload, path, is_open));
    row
}

fn paint_catalog_current(reload: &HistoryReload) {
    if catalog_unlinked_preview_path(reload).is_some() {
        paint_github_catalog_local(reload);
        return;
    }
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        paint_github_catalog_preview(reload, None);
        return;
    };
    let owners = owner_lists(&pane);
    let row = pane
        .open_list
        .selected_row()
        .or_else(|| owners.iter().find_map(gtk::ListBox::selected_row))
        .or_else(|| pane.clone_list.selected_row());
    let slug = row.and_then(|row| {
        row.downcast::<adw::ActionRow>()
            .ok()
            .map(|action| action.title().to_string())
    });
    paint_github_catalog_preview(reload, slug.as_deref());
}

pub(crate) fn open_catalog_worktree(reload: &HistoryReload, path: &Path) {
    open_catalog_worktree_then(reload, path, None);
}

/// Open `path` through `load_history`. `then` runs only when that open took.
pub(crate) fn open_catalog_worktree_then(
    reload: &HistoryReload,
    path: &Path,
    then: Option<super::open_followup::OpenFollowup>,
) {
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a projects folder first."));
        return;
    };
    match library::open_from_library(&grant, path) {
        Ok(opened) => {
            close_github_catalog(reload);
            let pending = super::repo_watch::load_history_then(&opened, reload, then);
            if let Some(followup) = pending {
                super::open_followup::after_pending_open(reload, &opened, Some(followup));
            }
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not open repository: {err}"
        ))),
    }
}

fn catalog_local_key(
    open_list: &gtk::ListBox,
    github_lists: &[gtk::ListBox],
    clone_list: &gtk::ListBox,
    local_list: &gtk::ListBox,
    archive_list: Option<&gtk::ListBox>,
    footer: &gtk::ListBox,
    scroll: &gtk::ScrolledWindow,
    key: gtk::gdk::Key,
) -> bool {
    let down = matches!(key, gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down);
    let up = matches!(key, gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up);
    if !down && !up {
        return false;
    }
    let mut sections = Vec::new();
    if catalog_section_shown(open_list) {
        sections.push(open_list.clone());
    }
    for github_list in github_lists {
        if catalog_section_shown(github_list) {
            sections.push(github_list.clone());
        }
    }
    if catalog_section_shown(clone_list) {
        sections.push(clone_list.clone());
    }
    if catalog_section_shown(local_list) {
        sections.push(local_list.clone());
    }
    if let Some(archive_list) = archive_list.filter(|list| catalog_section_shown(list)) {
        sections.push(archive_list.clone());
    }
    if catalog_section_shown(footer) {
        sections.push(footer.clone());
    }
    let Some(current) = sections.iter().position(|list| {
        list.selected_row()
            .is_some_and(|row| super::center_search::row_is_shown(&row))
    }) else {
        return false;
    };
    let list = &sections[current];
    let shown = super::center_search::shown_rows(list);
    let pos = list
        .selected_row()
        .and_then(|selected| shown.iter().position(|row| row == &selected))
        .unwrap_or(0);
    let step_down = down && pos + 1 >= shown.len();
    let step_up = up && pos == 0;
    if !step_down && !step_up {
        return false;
    }
    let neighbor = if step_down {
        current.checked_add(1).filter(|next| *next < sections.len())
    } else {
        current.checked_sub(1)
    };
    let Some(neighbor) = neighbor else {
        return true;
    };
    let next = &sections[neighbor];
    let Some(row) = (if step_down {
        super::center_search::first_shown(next)
    } else {
        super::center_search::last_shown(next)
    }) else {
        return true;
    };
    next.select_row(Some(&row));
    list.unselect_all();
    row.grab_focus();
    catalog_ensure_row_visible(scroll, row.upcast_ref());
    true
}

fn catalog_section_shown(list: &gtk::ListBox) -> bool {
    list.is_visible()
        && list.parent().is_none_or(|parent| parent.is_visible())
        && super::center_search::shown_count(list) > 0
}

pub(crate) fn repaint_github_catalog_if_open(reload: &HistoryReload) {
    let Some(list) = reload.github_catalog_list.borrow().clone() else {
        return;
    };
    let Some(empty) = reload.github_catalog_empty.borrow().clone() else {
        return;
    };
    fill_github_catalog_rows(reload, &list, &empty, false);
}

fn github_catalog_opened_slug(reload: &HistoryReload) -> Option<String> {
    let path = reload.opened_repo.borrow().clone()?;
    let local = library::cache::load_library_row_cache(&path)
        .and_then(|snap| snap.github_ref())
        .or_else(|| library_github_ref(&path));
    github::github_catalog_slug_for_opened(local.as_ref(), &reload.github_repos.borrow())
}

pub(crate) fn library_github_repo_row(
    reload: &HistoryReload,
    repo: &github::GithubRemoteRepo,
    local_path: Option<PathBuf>,
) -> adw::ActionRow {
    let cloned = local_path.is_some();
    let row = adw::ActionRow::builder()
        .title(repo.slug())
        .subtitle(github::github_catalog_row_subtitle(repo.private, cloned))
        .activatable(false)
        .build();
    super::center_search::remember_name(&row, &repo.slug());
    if let Some(path) = local_path.as_ref() {
        row.set_widget_name(&path.to_string_lossy());
    } else {
        row.set_widget_name(&repo.slug());
    }
    let icon = catalog_list_icon(gtk::Image::from_icon_name("github-symbolic"));
    icon.add_css_class("library-github-catalog-mark");
    if let Some(path) = local_path.as_ref() {
        paint_bound_list_icon(&icon, path, "github-symbolic");
    }
    row.add_prefix(&icon);
    let ahead = local_path
        .as_ref()
        .and_then(|path| git::unpublished_ahead_count(path));
    set_catalog_row_push_highlight(
        &row,
        &icon,
        github::github_catalog_row_push_highlight(ahead),
    );
    super::center_row_status::attach(reload, &row, local_path.as_deref());
    if let Some(path) = local_path.as_ref() {
        let opened = reload.opened_repo.borrow().clone();
        let is_open = opened
            .as_ref()
            .is_some_and(|open| catalog_same_path(open, path));
        row.add_suffix(&super::center_open::row_open_button(reload, path, is_open));
    } else {
        let label = format!("Clone {}", repo.slug());
        let suffix = gtk::Button::builder()
            .icon_name(github::github_catalog_row_suffix_icon(false))
            .has_frame(false)
            .valign(gtk::Align::Center)
            .css_classes(["flat", "circular", "repo-row-clone"])
            .tooltip_text(&label)
            .build();
        suffix.update_property(&[gtk::accessible::Property::Label(&label)]);
        let slug = repo.slug();
        suffix.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| confirm_github_clone(&reload, &slug, super::clone_open::CloneThen::Stay)
        ));
        row.add_suffix(&suffix);
    }
    row
}

pub(crate) fn paint_github_catalog_row_cloned(
    reload: &HistoryReload,
    list: &gtk::ListBox,
    slug: &str,
) {
    let private = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug().eq_ignore_ascii_case(slug))
        .is_some_and(|repo| repo.private);
    let key = slug.to_ascii_lowercase();
    let path = reload.github_catalog_locals.borrow().get(&key).cloned();
    let opened = reload.opened_repo.borrow().clone();
    let owners = reload
        .github_catalog_pane
        .borrow()
        .as_ref()
        .map(|pane| pane.owner_lists.borrow().clone())
        .unwrap_or_default();
    let targets = std::iter::once(list).chain(owners.iter());
    for target in targets {
        let mut i = 0;
        while let Some(row) = target.row_at_index(i) {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                i += 1;
                continue;
            };
            if !action.title().eq_ignore_ascii_case(slug) {
                i += 1;
                continue;
            }
            action.set_subtitle(&github::github_catalog_row_subtitle(private, true));
            if let Some(old) = button_with_class(action, "repo-row-clone") {
                action.remove(&old);
            }
            if let Some(old) = button_with_class(action, "repo-row-open") {
                action.remove(&old);
            }
            if let Some(path) = path.as_ref() {
                let is_open = opened
                    .as_ref()
                    .is_some_and(|open| catalog_same_path(open, path));
                action.add_suffix(&super::center_open::row_open_button(reload, path, is_open));
                super::center_row_status::note_cloned(reload, action, path);
            }
            return;
        }
    }
}

fn set_catalog_row_push_highlight(row: &adw::ActionRow, mark: &gtk::Image, highlight: bool) {
    if highlight {
        row.add_css_class("library-github-push");
        mark.add_css_class("library-github-push");
    } else {
        row.remove_css_class("library-github-push");
        mark.remove_css_class("library-github-push");
    }
}

fn catalog_row_mark(row: &adw::ActionRow) -> Option<gtk::Image> {
    image_with_class(row, "library-github-catalog-mark")
}

fn catalog_local_mark(row: &adw::ActionRow) -> Option<gtk::Image> {
    image_with_class(row, "library-github-local-mark")
}

fn image_with_class(row: &adw::ActionRow, class: &str) -> Option<gtk::Image> {
    fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Image> {
        if let Ok(image) = widget.clone().downcast::<gtk::Image>() {
            if image.has_css_class(class) {
                return Some(image);
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node, class) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(row.upcast_ref(), class)
}

pub(crate) fn refresh_catalog_pull_push_button(reload: &HistoryReload, path: &Path) {
    let repos = reload.github_repos.borrow().clone();
    let ahead = if let Some(snap) = library::cache::snapshot_library_row(path, &repos) {
        let ahead = snap.unpublished_ahead;
        let _ = library::cache::store_library_row_cache(path, &snap);
        ahead
    } else {
        git::unpublished_ahead_count(path)
    };
    paint_catalog_pull_push_if_open(reload, path);
    let pane = reload.github_catalog_pane.borrow().clone();
    let owners = pane.as_ref().map(owner_lists).unwrap_or_default();
    let clone_list = pane.as_ref().map(|pane| pane.clone_list.clone());
    let Some(slug) = reload
        .github_catalog_locals
        .borrow()
        .iter()
        .find_map(|(slug, local)| (local.as_path() == path).then(|| slug.clone()))
    else {
        return;
    };
    let highlight = github::github_catalog_row_push_highlight(ahead);
    for target in owners.iter().chain(clone_list.iter()) {
        let mut i = 0;
        while let Some(row) = target.row_at_index(i) {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                i += 1;
                continue;
            };
            if !action.title().eq_ignore_ascii_case(&slug) {
                i += 1;
                continue;
            };
            if let Some(mark) = catalog_row_mark(action) {
                set_catalog_row_push_highlight(action, &mark, highlight);
            }
            return;
        }
    }
}

fn button_with_class(row: &adw::ActionRow, class: &str) -> Option<gtk::Button> {
    fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Button> {
        if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
            if button.has_css_class(class) {
                return Some(button);
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node, class) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(row.upcast_ref(), class)
}

fn select_github_catalog_slug_in(
    lists: &[gtk::ListBox],
    clone_list: &gtk::ListBox,
    slug: &str,
    focus: bool,
) {
    for target in lists.iter().chain(std::iter::once(clone_list)) {
        let mut i = 0;
        while let Some(row) = target.row_at_index(i) {
            if row
                .downcast_ref::<adw::ActionRow>()
                .is_some_and(|action| action.title().eq_ignore_ascii_case(slug))
            {
                target.select_row(Some(&row));
                if focus {
                    catalog_focus_selected_row(target);
                }
                return;
            }
            i += 1;
        }
    }
    for target in lists.iter().chain(std::iter::once(clone_list)) {
        if let Some(row) = target.row_at_index(0) {
            target.select_row(Some(&row));
            if focus {
                catalog_focus_selected_row(target);
            }
            return;
        }
    }
}

fn catalog_focus_selected_row(list: &gtk::ListBox) {
    let Some(row) = list.selected_row() else {
        return;
    };
    row.grab_focus();
    let mut parent = row.parent();
    while let Some(node) = parent {
        if let Ok(scroll) = node.clone().downcast::<gtk::ScrolledWindow>() {
            catalog_ensure_row_visible(&scroll, row.upcast_ref());
            return;
        }
        parent = node.parent();
    }
}

fn toggle_catalog_about_edit(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    if github_about_is_editing(&pane.about) {
        let description = composer_buffer_text(&pane.about);
        if !save_catalog_about(reload, &description) {
            return;
        }
        github_about_show_read(&pane.about, &pane.about_edit, &pane.about_cancel);
        reload.github_catalog_about_edit_key.borrow_mut().take();
        paint_about_readout(
            &pane.about,
            &github::github_clamp_repo_description(&description),
        );
        return;
    }
    let Some(key) = catalog_about_target_key(reload) else {
        return;
    };
    *reload.github_catalog_about_edit_key.borrow_mut() = Some(key);
    github_about_show_edit(
        &pane.about,
        &pane.about_edit,
        &pane.about_cancel,
        &about_readout_draft(&pane.about),
    );
}

fn cancel_catalog_about_edit(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    if !github_about_is_editing(&pane.about) {
        return;
    }
    github_about_show_read(&pane.about, &pane.about_edit, &pane.about_cancel);
    reload.github_catalog_about_edit_key.borrow_mut().take();
    repaint_open_catalog_about(reload);
}

fn catalog_about_target_key(reload: &HistoryReload) -> Option<String> {
    if let Some(path) = catalog_unlinked_preview_path(reload) {
        return Some(path.to_string_lossy().into_owned());
    }
    let pane = reload.github_catalog_pane.borrow().clone()?;
    if pane.local_list.selected_row().is_some() {
        return Some("local".to_string());
    }
    let slug = reload.github_catalog_selected.borrow().clone()?;
    let slug = slug.trim();
    if slug.is_empty() {
        None
    } else {
        Some(slug.to_ascii_lowercase())
    }
}

fn save_catalog_about(reload: &HistoryReload, description: &str) -> bool {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return false;
    };
    if let Some(path) = catalog_unlinked_preview_path(reload) {
        if !save_worktree_about(reload, &path, None, description) {
            return false;
        }
        let shown = github::github_clamp_repo_description(description);
        paint_about_readout(&pane.about, &shown);
        return true;
    }
    let Some(slug) = reload.github_catalog_selected.borrow().clone() else {
        return false;
    };
    let Some(repo) = github::parse_github_repo_url(&format!("https://github.com/{slug}")) else {
        reload.post_toast(adw::Toast::new("Could not save About."));
        return false;
    };
    let key = slug.to_ascii_lowercase();
    let local = reload.github_catalog_locals.borrow().get(&key).cloned();
    let ok = if let Some(path) = local {
        save_worktree_about(reload, &path, Some(&repo), description)
    } else {
        save_cloud_about(reload, &repo, description)
    };
    if ok {
        let pending = catalog_pending_description(reload, &slug);
        let shown = pending.unwrap_or_else(|| github::github_clamp_repo_description(description));
        paint_about_readout(&pane.about, &shown);
    }
    ok
}

fn catalog_about_release_edit(reload: &HistoryReload, pane: &GithubCatalogPane, key: &str) {
    let editing = github_about_is_editing(&pane.about);
    let same = reload.github_catalog_about_edit_key.borrow().as_deref() == Some(key);
    if editing && !same {
        github_about_show_read(&pane.about, &pane.about_edit, &pane.about_cancel);
        reload.github_catalog_about_edit_key.borrow_mut().take();
    }
}

fn catalog_about_paint_text(
    reload: &HistoryReload,
    pane: &GithubCatalogPane,
    key: &str,
    description: &str,
) {
    catalog_about_release_edit(reload, pane, key);
    let still = github_about_is_editing(&pane.about)
        && reload.github_catalog_about_edit_key.borrow().as_deref() == Some(key);
    if still {
        return;
    }
    paint_about_readout(&pane.about, description);
}

fn catalog_pending_description(reload: &HistoryReload, slug: &str) -> Option<String> {
    let key = slug.to_ascii_lowercase();
    if let Some(path) = reload.github_catalog_locals.borrow().get(&key) {
        if let Some(text) = crate::worktree::data::pending_local_description(path) {
            return Some(text);
        }
    }
    for workdir in github_repos_cache_workdirs(reload) {
        if let Some(text) = crate::worktree::data::load_pending_about(&workdir, &key) {
            return Some(text);
        }
    }
    None
}

pub(crate) fn repaint_open_catalog_about(reload: &HistoryReload) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    if catalog_unlinked_preview_path(reload).is_some() {
        paint_github_catalog_local(reload);
        return;
    }
    let Some(slug) = reload.github_catalog_selected.borrow().clone() else {
        return;
    };
    let key = slug.to_ascii_lowercase();
    let Some(about) = reload.github_catalog_about.borrow().get(&key).cloned() else {
        return;
    };
    paint_github_catalog_about(reload, &pane, &slug, &about);
}

pub(crate) fn clone_record_about(
    path: &Path,
    state: &crate::worktree::clone_record::CloneState,
    cached: Option<github::GithubRepoAbout>,
) -> github::GithubRepoAbout {
    let disk = github::load_repo_about_cache(path, &state.record.source).or(cached);
    let description = state
        .record
        .about
        .clone()
        .or_else(|| disk.as_ref().map(|a| a.description.clone()))
        .or_else(|| crate::worktree::data::load_local_about(path))
        .unwrap_or_default();
    let stars = state
        .record
        .stars
        .or_else(|| disk.as_ref().map(|a| a.stars))
        .unwrap_or(0);
    let watching = disk.as_ref().map_or(0, |a| a.watching);
    let forks = disk.as_ref().map_or(0, |a| a.forks);
    github::GithubRepoAbout {
        description,
        stars,
        watching,
        forks,
        can_push: false,
    }
}

pub(crate) fn paint_github_catalog_local(reload: &HistoryReload) {
    let _size = CatalogSizeHold(reload);
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let Some(path) = catalog_unlinked_preview_path(reload) else {
        return;
    };
    let opened_here = reload
        .opened_repo
        .borrow()
        .as_ref()
        .is_some_and(|open| catalog_same_path(open, &path));
    *reload.github_catalog_selected.borrow_mut() = None;
    if !paint_repo_icon(
        &pane.logo,
        &path,
        super::repo_card::REPO_CARD_LOGO_PX as u32,
    ) {
        pane.logo.set_icon_name(Some(APP_ICON));
    }
    paint_repo_icon_actions(&pane, true);
    sync_clone_link_menu(&pane.icon_menu, Some(&path));
    let clone_state = crate::worktree::clone_record::read_clone_state(&path);
    super::github_home::sync_clone_source_info(&pane.about_source_info, clone_state.as_ref());
    pane.logo
        .update_property(&[gtk::accessible::Property::Label("Git Manager")]);
    pane.title.set_text(&recents::basename_label(&path));
    super::files_reveal::name_show_in_files(&pane.icon_menu, &pane.title.text());
    pane.subtitle
        .set_text(github::GITHUB_CATALOG_LOCAL_SUBTITLE);
    if let Some(state) = clone_state.as_ref().filter(|s| !s.linked) {
        let key = state.record.source.slug().to_ascii_lowercase();
        let cached = reload.github_catalog_about.borrow().get(&key).cloned();
        let about = clone_record_about(&path, state, cached);
        catalog_about_paint_text(reload, &pane, &path.to_string_lossy(), &about.description);
        paint_catalog_about_counts(&pane, about.stars, about.watching, about.forks);
        pane.about_edit.set_visible(false);
    } else {
        let description = crate::worktree::data::load_local_about(&path).unwrap_or_default();
        catalog_about_paint_text(reload, &pane, &path.to_string_lossy(), &description);
        pane.about_edit.set_visible(true);
        paint_catalog_about_counts(&pane, 0, 0, 0);
    }
    set_github_catalog_about_loading(&pane, false);
    if opened_here {
        let mut stored = reload.github_catalog_create_name.borrow_mut();
        if stored.as_ref().is_none_or(|name| name.trim().is_empty()) {
            *stored = Some(recents::basename_label(&path));
        }
    }
    super::center_panel::paint_center_selection(reload);
    super::archive_freshness::request_archive_freshness(reload);
}

pub(crate) fn paint_github_catalog_preview(reload: &HistoryReload, slug: Option<&str>) {
    let _size = CatalogSizeHold(reload);
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let Some(slug) = slug.filter(|s| !s.trim().is_empty()) else {
        pane.logo.set_icon_name(Some(APP_ICON));
        paint_repo_icon_actions(&pane, false);
        sync_clone_link_menu(&pane.icon_menu, None);
        super::github_home::sync_clone_source_info(&pane.about_source_info, None);
        pane.logo
            .update_property(&[gtk::accessible::Property::Label("Git Manager")]);
        *reload.github_catalog_selected.borrow_mut() = None;
        pane.title.set_text("Select a repository");
        pane.subtitle.set_text("");
        catalog_about_paint_text(reload, &pane, "", "");
        pane.about_edit.set_visible(false);
        paint_catalog_about_counts(&pane, 0, 0, 0);
        set_github_catalog_about_loading(&pane, false);
        super::center_panel::paint_center_selection(reload);
        super::archive_freshness::request_archive_freshness(reload);
        return;
    };
    let key = slug.to_ascii_lowercase();
    let local = reload.github_catalog_locals.borrow().get(&key).cloned();
    let custom = local.as_ref().is_some_and(|path| {
        paint_repo_icon(&pane.logo, path, super::repo_card::REPO_CARD_LOGO_PX as u32)
    });
    if !custom {
        pane.logo.set_icon_name(Some("github-symbolic"));
    }
    paint_repo_icon_actions(&pane, local.is_some());
    sync_clone_link_menu(&pane.icon_menu, local.as_deref());
    let clone_state = local
        .as_deref()
        .and_then(crate::worktree::clone_record::read_clone_state);
    super::github_home::sync_clone_source_info(&pane.about_source_info, clone_state.as_ref());
    pane.logo
        .update_property(&[gtk::accessible::Property::Label("GitHub")]);
    *reload.github_catalog_selected.borrow_mut() = Some(slug.to_string());
    let cloned = local.is_some();
    let private = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug().eq_ignore_ascii_case(slug))
        .is_some_and(|repo| repo.private);
    pane.title.set_text(slug);
    super::files_reveal::name_show_in_files(&pane.icon_menu, slug);
    pane.subtitle
        .set_text(&github::github_catalog_row_subtitle(private, cloned));
    if let Some(path) = local.as_ref() {
        if let Some(state) = clone_state.as_ref() {
            let cached = reload.github_catalog_about.borrow().get(&key).cloned();
            let about = clone_record_about(path, state, cached);
            reload
                .github_catalog_about
                .borrow_mut()
                .insert(key.clone(), about);
            reload
                .github_catalog_about_fetched
                .borrow_mut()
                .insert(key.clone());
        } else if let Some(repo) =
            github::parse_github_repo_url(&format!("https://github.com/{slug}"))
        {
            if let Some(about) = github::load_repo_about_cache(path, &repo) {
                reload
                    .github_catalog_about
                    .borrow_mut()
                    .insert(key.clone(), about);
                reload
                    .github_catalog_about_fetched
                    .borrow_mut()
                    .insert(key.clone());
            }
        }
    }
    pane.about_edit.set_visible(clone_state.is_none());
    if let Some(about) = reload.github_catalog_about.borrow().get(&key).cloned() {
        paint_github_catalog_about(reload, &pane, slug, &about);
        set_github_catalog_about_loading(&pane, false);
    } else if let Some(text) = catalog_pending_description(reload, slug) {
        catalog_about_paint_text(reload, &pane, &key, &text);
        paint_catalog_about_counts(&pane, 0, 0, 0);
    } else {
        catalog_about_paint_text(reload, &pane, &key, "");
        paint_catalog_about_counts(&pane, 0, 0, 0);
    }
    if clone_state.as_ref().is_none_or(|state| !state.linked) {
        refresh_github_catalog_about(reload, slug);
    }
    super::center_panel::paint_center_selection(reload);
    super::archive_freshness::request_archive_freshness(reload);
}

fn set_github_catalog_about_loading(pane: &GithubCatalogPane, loading: bool) {
    pane.about_spin.set_visible(loading);
    pane.about_spin.set_opacity(if loading { 1.0 } else { 0.0 });
    if loading {
        pane.about_spin.start();
    } else {
        pane.about_spin.stop();
    }
}

fn hydrate_github_catalog_about_from_disk(reload: &HistoryReload) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim();
    if login.is_empty() {
        return;
    }
    for workdir in github_repos_cache_workdirs(reload) {
        let Some(map) = github::load_github_catalog_about_cache(&workdir, login) else {
            continue;
        };
        let mut abouts = reload.github_catalog_about.borrow_mut();
        let mut fetched = reload.github_catalog_about_fetched.borrow_mut();
        for (slug, about) in map {
            abouts.entry(slug.clone()).or_insert(about);
            fetched.insert(slug);
        }
        return;
    }
}

fn persist_github_catalog_about(
    reload: &HistoryReload,
    slug: &str,
    about: &github::GithubRepoAbout,
) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim();
    if login.is_empty() {
        return;
    }
    let Some(workdir) = github_repos_cache_workdirs(reload).into_iter().next() else {
        return;
    };
    let _ = github::upsert_github_catalog_about_cache(&workdir, login, slug, about);
}

fn paint_github_catalog_about(
    reload: &HistoryReload,
    pane: &GithubCatalogPane,
    slug: &str,
    about: &github::GithubRepoAbout,
) {
    let pending = catalog_pending_description(reload, slug);
    let description = crate::worktree::data::about_description_with_pending(
        &about.description,
        pending.as_deref(),
    );
    catalog_about_paint_text(reload, pane, &slug.to_ascii_lowercase(), &description);
    paint_catalog_about_counts(pane, about.stars, about.watching, about.forks);
}

fn paint_catalog_about_counts(pane: &GithubCatalogPane, stars: u64, watching: u64, forks: u64) {
    pane.stars.set_text(&stars.to_string());
    pane.watching.set_text(&watching.to_string());
    pane.forks.set_text(&forks.to_string());
}

fn refresh_github_catalog_about(reload: &HistoryReload, slug: &str) {
    if !github::github_get_repo_about_is_allowed(github::GithubNetworkReason::FirstEnter) {
        return;
    }
    let key = slug.to_ascii_lowercase();
    if reload.github_catalog_about_fetched.borrow().contains(&key)
        || reload.github_catalog_about.borrow().contains_key(&key)
    {
        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
            set_github_catalog_about_loading(&pane, false);
        }
        return;
    }
    if reload
        .github_catalog_about_inflight_slug
        .borrow()
        .as_deref()
        .is_some_and(|inflight| inflight == key)
    {
        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
            set_github_catalog_about_loading(&pane, true);
        }
        return;
    }
    let Some(repo) = github::parse_github_repo_url(&format!("https://github.com/{slug}")) else {
        return;
    };
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        _ => return,
    };
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let access_token = tokens.access_token;
    let gen = reload.github_catalog_about_gen.get().saturating_add(1);
    reload.github_catalog_about_gen.set(gen);
    reload.github_catalog_about_inflight.set(true);
    *reload.github_catalog_about_inflight_slug.borrow_mut() = Some(key.clone());
    if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
        set_github_catalog_about_loading(&pane, true);
    }
    let fetch_slug = slug.to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let result = client.get_repo_about(&transport, &access_token, &repo);
        let _ = tx.send(result);
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok(result) => {
                    apply_github_catalog_about(&reload, gen, &fetch_slug, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    finish_github_catalog_about_inflight(&reload, gen, &fetch_slug);
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn finish_github_catalog_about_inflight(reload: &HistoryReload, gen: u64, slug: &str) {
    if gen != reload.github_catalog_about_gen.get() {
        return;
    }
    reload.github_catalog_about_inflight.set(false);
    reload
        .github_catalog_about_inflight_slug
        .borrow_mut()
        .take();
    if reload
        .github_catalog_selected
        .borrow()
        .as_deref()
        .is_some_and(|selected| selected.eq_ignore_ascii_case(slug))
    {
        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
            set_github_catalog_about_loading(&pane, false);
        }
    }
}

fn apply_github_catalog_about(
    reload: &HistoryReload,
    gen: u64,
    slug: &str,
    result: Result<github::GithubRepoAbout, github::GitHubError>,
) {
    let key = slug.to_ascii_lowercase();
    let selected = reload
        .github_catalog_selected
        .borrow()
        .as_deref()
        .is_some_and(|selected| selected.eq_ignore_ascii_case(slug));
    if gen == reload.github_catalog_about_gen.get() {
        reload.github_catalog_about_inflight.set(false);
        reload
            .github_catalog_about_inflight_slug
            .borrow_mut()
            .take();
    }
    let Ok(about) = result else {
        if selected {
            if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
                set_github_catalog_about_loading(&pane, false);
            }
        }
        return;
    };
    reload
        .github_catalog_about_fetched
        .borrow_mut()
        .insert(key.clone());
    if let Some(path) = reload.github_catalog_locals.borrow().get(&key) {
        if let Some(repo) = github::parse_github_repo_url(&format!("https://github.com/{slug}")) {
            let _ = github::store_repo_about_cache(path, &repo, &about);
        }
    }
    persist_github_catalog_about(reload, &key, &about);
    reload
        .github_catalog_about
        .borrow_mut()
        .insert(key, about.clone());
    if selected {
        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
            paint_github_catalog_about(reload, &pane, slug, &about);
            set_github_catalog_about_loading(&pane, false);
        }
    }
}

pub(crate) fn paint_catalog_pull_push_if_open(reload: &HistoryReload, _path: &Path) {
    super::center_panel::paint_center_selection(reload);
}

/// Stop every in-flight catalog pull count.
pub(crate) fn cancel_catalog_sync(reload: &HistoryReload) {
    if let Some(flag) = reload.github_catalog_sync_cancel.borrow().as_ref() {
        flag.store(true, Ordering::Relaxed);
    }
}

/// Stop the catalog pull count when it is for `path`.
pub(crate) fn cancel_catalog_sync_for_path(reload: &HistoryReload, path: &Path) {
    let matches = reload
        .github_catalog_sync_inflight
        .borrow()
        .as_ref()
        .is_some_and(|inflight| catalog_same_path(inflight, path));
    if matches {
        cancel_catalog_sync(reload);
    }
}

/// Stop pull counting and history for a repository that closed or was removed.
pub(crate) fn cancel_pull_check_for_path(reload: &HistoryReload, path: &Path) {
    cancel_catalog_sync_for_path(reload, path);
    let open = reload.opened_repo.borrow().clone();
    if open
        .as_ref()
        .is_some_and(|open| catalog_same_path(open, path))
    {
        super::github_home::cancel_home_sync(reload);
        super::history_list::cancel_history_walk(reload);
    }
}

fn arm_catalog_sync(reload: &HistoryReload) -> Arc<AtomicBool> {
    cancel_catalog_sync(reload);
    let flag = Arc::new(AtomicBool::new(false));
    *reload.github_catalog_sync_cancel.borrow_mut() = Some(Arc::clone(&flag));
    flag
}

pub(crate) fn request_github_catalog_sync_check(reload: &HistoryReload, path: &Path) {
    if crate::worktree::clone_record::read_clone_state(path).is_some_and(|s| !s.linked) {
        return;
    }
    if !github::github_catalog_update_check_is_allowed(github::GithubNetworkReason::FirstEnter) {
        return;
    }
    let account_on = settings::github_account_enabled(reload.settings.as_ref());
    let login = settings::load_github_login(reload.settings.as_ref());
    let has_login = !login.trim().is_empty();
    let is_linked_clone =
        crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked);
    if !is_linked_clone && !super::center_panel::sync_check_possible(account_on, has_login) {
        return;
    }
    if reload.github_catalog_sync_checked.borrow().contains(path) {
        return;
    }
    if reload
        .github_catalog_sync_inflight
        .borrow()
        .as_ref()
        .is_some_and(|inflight| inflight == path)
    {
        return;
    }
    if reload.github_catalog_sync_inflight.borrow().is_some() {
        *reload.github_catalog_sync_pending.borrow_mut() = Some(path.to_path_buf());
        return;
    }
    start_github_catalog_sync_check(reload, path);
}

fn start_github_catalog_sync_check(reload: &HistoryReload, path: &Path) {
    let path = path.to_path_buf();
    let is_linked_clone =
        crate::worktree::clone_record::read_clone_state(&path).is_some_and(|state| state.linked);
    let login = settings::load_github_login(reload.settings.as_ref());
    let repos = reload.github_repos.borrow().clone();
    let gen = reload.github_catalog_sync_gen.get().saturating_add(1);
    reload.github_catalog_sync_gen.set(gen);
    *reload.github_catalog_sync_inflight.borrow_mut() = Some(path.clone());
    let cancel = arm_catalog_sync(reload);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let result = (|| {
            let remotes = git::list_remotes(&path).map_err(|err| err.to_string())?;
            let url = git::default_remote_name(&remotes)
                .and_then(|name| {
                    remotes
                        .iter()
                        .find(|remote| remote.name == name)
                        .map(|remote| remote.url.clone())
                })
                .unwrap_or_default();
            let facts = if is_linked_clone {
                git::catalog_sync_facts_for_path_stoppable(&path, None, Some(&cancel))
                    .map_err(|err| err.to_string())?
            } else {
                run_with_github_https_auth(&url, github::GithubNetworkReason::UserAction, |auth| {
                    git::catalog_sync_facts_for_path_stoppable(&path, auth, Some(&cancel))
                        .map_err(|err| err.to_string())
                })
                .map_err(|err| github_https_failure_text(&err))?
            };
            let snapshot = super::center_panel::snapshot_from_path(
                &path,
                &login,
                &repos,
                facts,
                Some(&cancel),
            )?;
            Ok((facts, snapshot))
        })();
        let _ = tx.send((path, result));
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((path, result)) => {
                    apply_github_catalog_sync_check(&reload, gen, path, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if gen == reload.github_catalog_sync_gen.get() {
                        if let Some(path) = reload.github_catalog_sync_inflight.borrow().clone() {
                            apply_github_catalog_sync_check(
                                &reload,
                                gen,
                                path,
                                Err("Could not check for commits to pull.".to_string()),
                            );
                        }
                    }
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

/// Ctrl+R / F5, and both refresh buttons.
///
/// **Repository Center** refreshes that list and the open repository.
/// **Repository Management** refreshes the open repository. Neither opens the other.
pub(crate) fn activate_github_refresh(reload: &HistoryReload) {
    let center_open = reload.github_catalog_dialog.borrow().is_some();
    let account_open = github_account_view_open(reload);
    if !center_open && !account_open {
        return;
    }
    refresh_github_remote_status(reload);
    if center_open && !catalog_signed_in(reload) {
        repaint_github_catalog_if_open(reload);
        return;
    }
    if center_open {
        refresh_github_repos(reload, github::GithubNetworkReason::UserRefresh, true);
    }
}

/// Repository Center Refresh. Re-check the open worktree and the clone on screen.
/// Does not `ls-remote` every catalog row.
pub(crate) fn refresh_github_remote_status(reload: &HistoryReload) {
    cancel_catalog_sync(reload);
    super::github_home::cancel_home_sync(reload);
    reload.github_home.sync_checked_path.borrow_mut().take();
    reload.github_catalog_sync_checked.borrow_mut().clear();
    let gen = reload.github_catalog_sync_gen.get().saturating_add(1);
    reload.github_catalog_sync_gen.set(gen);
    reload.github_catalog_sync_inflight.borrow_mut().take();
    reload.github_catalog_sync_pending.borrow_mut().take();
    refresh_github_sync_check_now(reload, true);
    let Some(slug) = catalog_selected_slug(reload) else {
        return;
    };
    let key = slug.to_ascii_lowercase();
    let Some(path) = reload.github_catalog_locals.borrow().get(&key).cloned() else {
        return;
    };
    request_github_catalog_sync_check(reload, &path);
}

fn apply_github_catalog_sync_check(
    reload: &HistoryReload,
    gen: u64,
    path: PathBuf,
    result: Result<
        (
            git::CatalogSyncFacts,
            super::center_panel::CatalogPanelSnapshot,
        ),
        String,
    >,
) {
    if gen != reload.github_catalog_sync_gen.get() {
        return;
    }
    if reload.github_catalog_sync_inflight.borrow().as_ref() == Some(&path) {
        reload.github_catalog_sync_inflight.borrow_mut().take();
    }
    match result {
        Ok((facts, snapshot)) => {
            reload.github_unreachable_clones.borrow_mut().remove(&path);
            reload
                .github_catalog_sync_checked
                .borrow_mut()
                .insert(path.clone());
            reload
                .github_catalog_sync_facts
                .borrow_mut()
                .insert(path.clone(), facts);
            reload
                .github_catalog_panel_cache
                .borrow_mut()
                .insert(path.clone(), snapshot);
            super::center_row_status::paint_facts_for(reload, &path);
        }
        Err(err) if github::github_git_error_is_cancelled(&err) => {}
        Err(err) => {
            if path.is_dir()
                && crate::worktree::clone_record::read_clone_state(&path)
                    .is_some_and(|state| state.linked)
                && github::github_clone_source_is_unreachable(&err)
            {
                reload
                    .github_unreachable_clones
                    .borrow_mut()
                    .insert(path.clone());
            }
            reload
                .github_catalog_sync_checked
                .borrow_mut()
                .remove(&path);
            reload.github_catalog_panel_cache.borrow_mut().remove(&path);
            let _ = present_if_github_session_error(reload, &err);
        }
    }
    paint_catalog_pull_push_if_open(reload, &path);
    let open_here = reload.opened_repo.borrow().as_deref() == Some(path.as_path());
    if open_here {
        let stored = reload
            .github_catalog_sync_facts
            .borrow()
            .get(&path)
            .copied();
        if let Some(facts) = stored {
            *reload.github_home.sync_catalog_need.borrow_mut() = Some((path.clone(), facts.need));
            *reload.github_home.sync_checked_path.borrow_mut() = Some(path.clone());
        }
        sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
    }
    let next = reload.github_catalog_sync_pending.borrow_mut().take();
    if let Some(next) = next {
        if next != path {
            request_github_catalog_sync_check(reload, &next);
        }
    }
}

fn note_catalog_sync_pulled(reload: &HistoryReload, path: &Path) {
    note_github_sync_settled(reload, path);
}

fn activate_github_catalog_primary(reload: &HistoryReload, slug: &str) {
    let primary = *reload.github_catalog_primary.borrow();
    match primary {
        github::GithubCatalogPrimary::None => {}
        github::GithubCatalogPrimary::Open => open_github_catalog_local(reload, slug),
        github::GithubCatalogPrimary::Clone => {
            confirm_github_clone(reload, slug, super::clone_open::CloneThen::Stay)
        }
        github::GithubCatalogPrimary::Pull => run_github_catalog_pull(reload, slug),
    }
}

pub(crate) fn run_github_catalog_pull(reload: &HistoryReload, slug: &str) {
    let key = slug.to_ascii_lowercase();
    let Some(path) = reload.github_catalog_locals.borrow().get(&key).cloned() else {
        return;
    };
    if super::repo_busy::refuse_if_busy(reload, &path) {
        return;
    }
    let slug = slug.to_string();
    with_pull_git_identity(
        reload,
        &path,
        clone!(
            #[strong]
            reload,
            move || {
                run_github_catalog_pull_ready(&reload, &slug);
            }
        ),
    );
}

fn run_github_catalog_pull_ready(reload: &HistoryReload, slug: &str) {
    run_github_catalog_pull_with(reload, slug, Vec::new());
}

fn run_github_catalog_pull_with(
    reload: &HistoryReload,
    slug: &str,
    choices: Vec<(String, git::StagedChoice)>,
) {
    let key = slug.to_ascii_lowercase();
    let Some(path) = reload.github_catalog_locals.borrow().get(&key).cloned() else {
        return;
    };
    if choices.is_empty()
        && super::repo_watch::wait_for_clone_record(reload, &path, {
            let reload = reload.clone();
            let slug = slug.to_string();
            move || run_github_catalog_pull_ready(&reload, &slug)
        })
    {
        return;
    }
    if super::repo_busy::refuse_if_busy(reload, &path) {
        return;
    }
    let remotes = match git::list_remotes(&path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return;
        }
    };
    let Some(name) = git::default_remote_name(&remotes).map(str::to_owned) else {
        reload.post_toast(adw::Toast::new("No remotes configured."));
        return;
    };
    if git::merge_in_progress(&path).unwrap_or(false)
        && present_github_catalog_merge_followup(reload, &path, slug)
    {
        return;
    }
    let url = remotes
        .iter()
        .find(|remote| remote.name == name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    let url = url.to_string();
    let guard = match reload
        .repo_busy
        .begin(&path, super::repo_busy::BusyKind::Pulling)
    {
        Ok(guard) => guard,
        Err(kind) => {
            let name = recents::basename_label(&path);
            reload.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &name, kind,
            )));
            return;
        }
    };
    let watched = path.clone();
    let repo_name = recents::basename_label(&path);
    super::repo_watch::begin_push_progress(reload, &path, "Pulling…", false);
    let gen = reload.github_catalog_update_gen.get().saturating_add(1);
    reload.github_catalog_update_gen.set(gen);
    let fetch_slug = slug.to_string();
    let (tx, rx) = mpsc::channel();
    let choices_for_worker = choices.clone();
    std::thread::spawn(move || {
        let result =
            run_with_github_https_auth(&url, github::GithubNetworkReason::UserAction, |auth| {
                let lookup = crate::host::linux::common::github::AnonymousSoup3Lookup;
                let pulled = if choices_for_worker.is_empty()
                    && crate::worktree::clone_record::read_clone_state(&path)
                        .is_some_and(|state| state.linked)
                {
                    crate::worktree::clone_refresh::fetch_and_continue_pull_and_refresh(
                        &path, &name, auth, &lookup,
                    )
                } else if choices_for_worker.is_empty() {
                    crate::worktree::clone_refresh::fetch_and_pull_and_refresh(
                        &path, &name, auth, &lookup,
                    )
                    .map(git::ContinuePull::Pulled)
                } else {
                    crate::worktree::clone_refresh::pull_with_choices_and_refresh(
                        &path,
                        &choices_for_worker,
                        &lookup,
                    )
                    .map(git::ContinuePull::Pulled)
                };
                super::staged_chooser::pull_step(pulled)
            })
            .map_err(|err| github_https_failure_text(&err));
        let _ = tx.send((path, result));
    });
    let rx = RefCell::new(rx);
    let mut guard = Some(guard);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((path, result)) => {
                    guard.take();
                    let result = match result {
                        Ok(super::staged_chooser::PullStep::Chooser(paths)) => {
                            super::repo_watch::finish_push_progress(&reload, &path, false);
                            let again = reload.clone();
                            let slug = fetch_slug.clone();
                            super::staged_chooser::present_staged_chooser(
                                &reload,
                                &path,
                                paths,
                                move |picked| {
                                    run_github_catalog_pull_with(&again, &slug, picked);
                                },
                            );
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::SourceUpdate(plan)) => {
                            super::repo_watch::finish_push_progress(&reload, &path, false);
                            super::staged_chooser::start_source_update(&reload, &path, *plan);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::SourceVerification(message)) => {
                            super::repo_watch::finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_source_verification(&reload, &message);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::Diverged(review)) => {
                            super::repo_watch::finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_divergence_review(
                                &reload, &path, review,
                            );
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::RepairPending(message)) => {
                            super::repo_watch::finish_push_progress(&reload, &path, false);
                            super::staged_chooser::present_repair_pending(&reload, &message);
                            return glib::ControlFlow::Break;
                        }
                        Ok(super::staged_chooser::PullStep::Done(done)) => Ok(done),
                        Err(err) => Err(err),
                    };
                    super::repo_watch::finish_push_progress(&reload, &path, false);
                    apply_github_catalog_pull(&reload, gen, &fetch_slug, &path, &repo_name, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => {
                    if center_shows_path(&reload, &watched)
                        && !reload.repo_busy.is_determinate(&watched)
                    {
                        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
                            if pane.panel.progress.is_visible() {
                                pane.panel.progress.pulse();
                            }
                        }
                    }
                    glib::ControlFlow::Continue
                }
                Err(mpsc::TryRecvError::Disconnected) => {
                    guard.take();
                    super::repo_watch::finish_push_progress(&reload, &watched, false);
                    if center_shows_path(&reload, &watched) {
                        paint_catalog_pull_push_if_open(&reload, &watched);
                    }
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn apply_github_catalog_pull(
    reload: &HistoryReload,
    gen: u64,
    slug: &str,
    path: &Path,
    repo_name: &str,
    result: Result<git::ContinuePull, String>,
) {
    if let Some(state) = crate::worktree::clone_record::read_clone_state(path) {
        let key = slug.to_ascii_lowercase();
        let cached = reload.github_catalog_about.borrow().get(&key).cloned();
        let about = clone_record_about(path, &state, cached);
        reload.github_catalog_about.borrow_mut().insert(key, about);
        repaint_open_catalog_about(reload);
    }
    if center_shows_path(reload, path) {
        super::center_panel::paint_center_selection(reload);
    }
    if gen != reload.github_catalog_update_gen.get() {
        return;
    }
    if !reload
        .github_catalog_selected
        .borrow()
        .as_deref()
        .is_some_and(|selected| selected.eq_ignore_ascii_case(slug))
    {
        return;
    }
    match result {
        Ok(git::ContinuePull::Current) => {
            note_catalog_sync_pulled(reload, path);
            reload.post_toast(adw::Toast::new(&super::sync_chain::sync_toast(
                repo_name,
                super::sync_chain::SyncToast::Current,
            )));
        }
        Ok(git::ContinuePull::Pulled(git::PullResult::FastForward | git::PullResult::Merged)) => {
            if git::load_conflicts(path).is_ok_and(|files| !files.is_empty()) {
                super::open_followup::open_then(
                    reload,
                    path,
                    super::open_followup::OpenFollowup::ResolveConflicts,
                );
                return;
            }
            note_catalog_sync_pulled(reload, path);
            reload.post_toast(adw::Toast::new(&super::sync_chain::sync_toast(
                repo_name,
                super::sync_chain::SyncToast::Pulled,
            )));
        }
        Ok(
            git::ContinuePull::Conflicts | git::ContinuePull::Pulled(git::PullResult::Conflicts),
        ) => {
            present_github_catalog_pull_conflicts(reload, path, slug);
        }
        Err(err) => {
            if github::github_catalog_pull_error_is_merge_in_progress(&err) {
                if !present_github_catalog_merge_followup(reload, path, slug) {
                    reload.post_toast(adw::Toast::new(&format!("Could not pull: {err}")));
                }
            } else if github::github_catalog_pull_error_is_dirty(&err) {
                let stage_path = path.to_path_buf();
                present_github_catalog_pull_dirty(
                    reload,
                    path,
                    github::GITHUB_CATALOG_PULL_STAGE,
                    clone!(
                        #[strong]
                        reload,
                        move || stage_dirty_worktree_for_commit(&reload, &stage_path)
                    ),
                );
            } else if !present_if_github_session_error(reload, &err) {
                reload.post_toast(adw::Toast::new(&format!("Could not pull: {err}")));
            }
        }
    }
    if reload.opened_repo.borrow().as_deref() == Some(path) {
        reload_history_scope(path, reload);
    }
    refresh_catalog_pull_push_button(reload, path);
}

pub(crate) fn present_github_catalog_pull_conflicts(
    reload: &HistoryReload,
    path: &Path,
    slug: &str,
) {
    let files = git::load_conflicts(path).unwrap_or_default();
    let paths: Vec<String> = files.into_iter().map(|file| file.path).collect();
    let slug = slug.to_string();
    present_github_catalog_pull_assist(
        reload,
        github::GITHUB_CATALOG_PULL_CONFLICTS_HEADING,
        github::github_catalog_pull_conflicts_body(),
        &paths,
        "resolve",
        github::GITHUB_CATALOG_PULL_RESOLVE,
        clone!(
            #[strong]
            reload,
            move || {
                open_github_catalog_local(&reload, &slug);
                super::open_followup::show_conflicts_tab(&reload);
            }
        ),
    );
}

/// Pull was refused because a merge is open.
///
/// Real conflicts and a dirty worktree still stop. A clean tree with no
/// conflicted files is an abandoned merge: return false so Pull clears it.
fn present_github_catalog_merge_followup(reload: &HistoryReload, path: &Path, slug: &str) -> bool {
    let conflict_count = git::load_conflicts(path)
        .map(|files| files.len())
        .unwrap_or(0);
    let dirty = git::load_status(path).is_ok_and(|status| !status.is_clean());
    match github::merge_open_followup(conflict_count, dirty) {
        github::MergeOpenFollowup::Resolve => {
            present_github_catalog_pull_conflicts(reload, path, slug);
            true
        }
        github::MergeOpenFollowup::Stage => {
            let stage_path = path.to_path_buf();
            present_github_catalog_pull_dirty(
                reload,
                path,
                github::GITHUB_CATALOG_PULL_STAGE,
                clone!(
                    #[strong]
                    reload,
                    move || stage_dirty_worktree_for_commit(&reload, &stage_path)
                ),
            );
            true
        }
        github::MergeOpenFollowup::Continue => false,
    }
}

pub(crate) fn present_github_catalog_pull_dirty(
    reload: &HistoryReload,
    path: &Path,
    continue_label: &str,
    on_continue: impl Fn() + 'static,
) {
    if crate::worktree::clone_record::read_clone_state(path).is_some_and(|state| state.linked) {
        match git::list_remotes(path) {
            Ok(remotes) => super::repo_watch::run_github_sync_pull(reload, path, &remotes),
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!("Cannot compare source: {err}")))
            }
        }
        return;
    }
    let paths = git::load_status(path)
        .map(|status| {
            status
                .entries
                .into_iter()
                .map(|entry| entry.path)
                .collect::<Vec<_>>()
        })
        .unwrap_or_default();
    let heading = gtk::Label::builder()
        .label(github::GITHUB_CATALOG_PULL_DIRTY_HEADING)
        .justify(gtk::Justification::Center)
        .wrap(true)
        .css_classes(["title-2"])
        .build();
    let body = gtk::Label::builder()
        .label(github::github_catalog_pull_dirty_body())
        .justify(gtk::Justification::Center)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .hexpand(true)
        .build();
    let page = gtk::Box::new(gtk::Orientation::Vertical, 12);
    page.set_margin_start(24);
    page.set_margin_end(24);
    page.set_margin_top(24);
    page.set_margin_bottom(24);
    page.set_hexpand(true);
    page.append(&heading);
    page.append(&body);
    page.append(&undo_path_list(
        "Files",
        &paths,
        undo_file_list_max_height(420),
    ));
    let open = gtk::Button::builder()
        .label(continue_label)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .css_classes(["suggested-action", "pill"])
        .build();
    let cancel = gtk::Button::builder()
        .label("Cancel")
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .css_classes(["pill"])
        .build();
    page.append(&open);
    page.append(&cancel);
    let dialog = adw::Dialog::builder()
        .title(github::GITHUB_CATALOG_PULL_DIRTY_HEADING)
        .content_width(github::GITHUB_CATALOG_PULL_DIRTY_WIDTH)
        .follows_content_size(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .child(&page)
        .build();
    dialog.set_default_widget(Some(&open));
    cancel.connect_clicked(clone!(
        #[strong]
        dialog,
        move |_| {
            dialog.close();
        }
    ));
    open.connect_clicked(clone!(
        #[strong]
        dialog,
        move |_| {
            dialog.close();
            on_continue();
        }
    ));
    dialog.present(Some(&reload.overlay));
    glib::idle_add_local_once(clone!(
        #[strong]
        open,
        move || {
            let _ = open.grab_focus();
        }
    ));
}

pub(crate) fn present_github_catalog_pull_assist(
    reload: &HistoryReload,
    heading: &str,
    body: &str,
    paths: &[String],
    action: &'static str,
    action_label: &str,
    on_continue: impl Fn() + 'static,
) {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .prefer_wide_layout(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .content_width(github::GITHUB_CATALOG_PULL_ASSIST_WIDTH)
        .build();
    if !paths.is_empty() {
        let list = gtk::Label::builder()
            .label(github::github_catalog_pull_conflicts_paths(
                paths,
                github::GITHUB_CATALOG_PULL_CONFLICTS_PATH_CAP,
            ))
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .justify(gtk::Justification::Center)
            .max_width_chars(40)
            .selectable(true)
            .css_classes(["dim-label"])
            .build();
        dialog.set_extra_child(Some(&list));
    }
    dialog.add_response("cancel", "Cancel");
    dialog.add_response(action, action_label);
    dialog.set_response_appearance(action, adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some(action));
    dialog.set_close_response("cancel");
    dialog.connect_response(None, move |_, response| {
        if response == "cancel" {
            return;
        }
        on_continue();
    });
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn catalog_signed_in(reload: &HistoryReload) -> bool {
    github::github_signed_in(
        reload.github_token_saved.get(),
        &settings::load_github_login(reload.settings.as_ref()),
    )
}

/// Main menu and the Center footer. Account-off still opens this page.
pub(crate) fn restore_selected_archive(
    reload: &HistoryReload,
    selected: &Rc<RefCell<Option<PathBuf>>>,
) {
    let Some(zip) = selected.borrow().clone() else {
        return;
    };
    if reload.export_busy.get() {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Restore can run when it finishes.",
        ));
        return;
    }
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a projects folder first."));
        return;
    };
    let name = crate::library::restore::restore_folder_name(&zip);
    if !crate::library::restore::restore_offered(archive_matches_worktree(reload, &zip, &projects))
    {
        return;
    }
    if crate::library::restore::restore_name_collides(&projects, &name) {
        prompt_restore_name(reload, zip, projects, name);
        return;
    }
    finish_restore(reload, &zip, &projects, &name);
}

pub(crate) fn build_restore_name_dialog(suggested: &str) -> (adw::AlertDialog, gtk::Entry) {
    let entry = gtk::Entry::new();
    entry.set_text(suggested);
    entry.set_activates_default(true);
    clear_selection_on_open(&entry);
    let dialog = adw::AlertDialog::builder()
        .heading("Folder already exists")
        .body("Choose another folder name under the projects folder.")
        .extra_child(&entry)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore");
    apply_confirm_keys(&dialog, ConfirmDefault::Main("restore"));
    (dialog, entry)
}

fn prompt_restore_name(reload: &HistoryReload, zip: PathBuf, projects: PathBuf, name: String) {
    let (dialog, entry) = build_restore_name_dialog(&format!("{name}-restored"));
    let focus_entry = entry.clone();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "restore" {
                    return;
                }
                let chosen = entry.text().to_string();
                if !crate::library::restore::restore_folder_ok(&chosen)
                    || crate::library::restore::restore_name_collides(&projects, &chosen)
                {
                    reload.post_toast(adw::Toast::new("Choose a folder name that is free."));
                    return;
                }
                finish_restore(&reload, &zip, &projects, &chosen);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
    focus_dialog_entry(&dialog, &focus_entry);
}

fn finish_restore(reload: &HistoryReload, zip: &Path, projects: &Path, name: &str) {
    if reload.export_busy.get() {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Restore can run when it finishes.",
        ));
        return;
    }
    reload.restore_busy.set(true);
    reload.export_busy.set(true);
    super::sidebar::sync_repo_chrome(reload);
    refresh_restore_offer(reload);
    let zip_path = zip.to_path_buf();
    let projects = projects.to_path_buf();
    let name = name.to_string();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let restored = crate::library::restore::restore_into_projects(&zip_path, &projects, &name);
        let planned = restored.as_ref().ok().map(|(dest, _)| {
            let manifest = crate::pack::manifest::read_manifest(&zip_path).ok();
            let url = manifest
                .as_ref()
                .map(|item| item.remote_url.clone())
                .unwrap_or_default();
            let origin = git::list_remotes(dest).ok().and_then(|remotes| {
                remotes
                    .into_iter()
                    .find(|remote| remote.name == "origin")
                    .map(|remote| remote.url)
            });
            let need = crate::library::restore::relink_need(origin.as_deref(), &url);
            if !crate::library::restore::relink_offered(need) && !url.trim().is_empty() {
                let _ = git::set_origin_and_upstream(dest, &url);
            }
            (need, url)
        });
        let _ = tx.send((restored, planned));
    });
    let rx = Rc::new(RefCell::new(rx));
    let reload = reload.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok((Ok((dest, report)), planned)) => {
                *reload.restored_folder.borrow_mut() = Some(dest.clone());
                reload.restore_busy.set(false);
                reload.export_busy.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                super::archive_auto::note_archive_hold_cleared(&reload);
                for rel in &report.skipped_links {
                    eprintln!("git-mgr restore: skipped link {rel}");
                }
                if !report.skipped_links.is_empty() {
                    reload.post_toast(adw::Toast::new(&format!(
                        "{} links skipped.",
                        report.skipped_links.len()
                    )));
                }
                refill_selected_archive_list(&reload);
                let (need, url) =
                    planned.unwrap_or((crate::library::restore::RelinkNeed::Ready, String::new()));
                if crate::library::restore::relink_offered(need) {
                    present_relink(&reload, dest, url);
                }
                refresh_restore_offer(&reload);
                glib::ControlFlow::Break
            }
            Ok((Err(err), _)) => {
                reload.restore_busy.set(false);
                reload.export_busy.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                super::archive_auto::note_archive_hold_cleared(&reload);
                refresh_restore_offer(&reload);
                reload.post_toast(adw::Toast::new(&err.to_string()));
                glib::ControlFlow::Break
            }
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => {
                reload.restore_busy.set(false);
                reload.export_busy.set(false);
                super::sidebar::sync_repo_chrome(&reload);
                super::archive_auto::note_archive_hold_cleared(&reload);
                refresh_restore_offer(&reload);
                glib::ControlFlow::Break
            }
        }
    });
}

pub(crate) fn build_relink_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Relink origin?")
        .body("The recorded remote is missing or does not match this folder. Relink sets the local origin only.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("relink", "Relink");
    dialog.set_response_appearance("relink", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

fn present_relink(reload: &HistoryReload, dest: PathBuf, url: String) {
    let dialog = build_relink_dialog();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response == "relink" {
                    if let Err(err) = git::set_origin_and_upstream(&dest, &url) {
                        reload.post_toast(adw::Toast::new(&format!(
                            "Could not relink origin: {err}"
                        )));
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn open_restored_selection(reload: &HistoryReload) {
    let dest = reload.restored_folder.borrow().clone();
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    if let (Some(projects), Some(dest)) = (projects, dest) {
        open_restored(reload, &projects, &dest);
    }
}

fn open_restored(reload: &HistoryReload, projects: &Path, dest: &Path) {
    match library::open_from_library(projects, dest) {
        Ok(opened) => load_history(&opened, reload),
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Restored, but could not open it: {err}"
            )));
        }
    }
    refresh_restore_offer(reload);
}

fn archive_identity(zip: &Path) -> crate::library::restore::ArchiveIdentity {
    let manifest = crate::pack::manifest::read_manifest(zip).ok();
    crate::library::restore::ArchiveIdentity {
        folder_name: crate::library::restore::restore_folder_name(zip),
        slug: manifest
            .as_ref()
            .map(|item| item.slug.clone())
            .unwrap_or_default(),
        remote_url: manifest
            .as_ref()
            .map(|item| item.remote_url.clone())
            .unwrap_or_default(),
    }
}

fn archive_matches_worktree(reload: &HistoryReload, zip: &Path, projects: &Path) -> bool {
    let identity = archive_identity(zip);
    let opened = reload.opened_repo.borrow().clone();
    crate::library::restore::active_worktree_matches(projects, &identity, opened.as_deref())
}

pub(crate) fn refresh_restore_offer(reload: &HistoryReload) {
    let Some(center) = reload.github_archive_center.borrow().clone() else {
        return;
    };
    if reload.restore_busy.get() {
        center.restore.set_visible(true);
        archive_center::paint_archive_action(
            &center,
            archive_center::ARCHIVE_ACTION_RESTORING,
            false,
            true,
        );
        return;
    }
    if reload.export_busy.get() {
        let visible = restore_row_offered(reload, &center);
        center.restore.set_visible(visible);
        if visible {
            archive_center::paint_archive_action(
                &center,
                archive_center::ARCHIVE_ACTION_RESTORE,
                false,
                false,
            );
        } else {
            center.restore_spin.stop();
            center.restore_spin.set_visible(false);
        }
        return;
    }
    if restored_folder_for_selection(reload, &center).is_some() {
        center.restore.set_visible(true);
        archive_center::paint_archive_action(
            &center,
            archive_center::ARCHIVE_ACTION_OPEN,
            true,
            false,
        );
        return;
    }
    let visible = restore_row_offered(reload, &center);
    center.restore.set_visible(visible);
    if visible {
        archive_center::paint_archive_action(
            &center,
            archive_center::ARCHIVE_ACTION_RESTORE,
            true,
            false,
        );
    } else {
        center.restore_spin.stop();
        center.restore_spin.set_visible(false);
    }
}

fn restore_row_offered(reload: &HistoryReload, center: &archive_center::ArchiveCenter) -> bool {
    center
        .list
        .selected_row()
        .and_then(|row| {
            let projects = settings::load_projects_folder(reload.settings.as_ref())?;
            let zip = PathBuf::from(row.widget_name().as_str());
            Some(crate::library::restore::restore_offered(
                archive_matches_worktree(reload, &zip, &projects),
            ))
        })
        .unwrap_or(false)
}

/// The stored restore path when it still exists and belongs to the selection.
fn restored_folder_for_selection(
    reload: &HistoryReload,
    center: &archive_center::ArchiveCenter,
) -> Option<PathBuf> {
    let stored = reload.restored_folder.borrow().clone()?;
    if !stored.is_dir() {
        return None;
    }
    let row = center.list.selected_row()?;
    let zip = PathBuf::from(row.widget_name().as_str());
    let projects = settings::load_projects_folder(reload.settings.as_ref())?;
    let expected = projects.join(crate::library::restore::restore_folder_name(&zip));
    if stored == expected {
        return Some(stored);
    }
    let opened = reload.opened_repo.borrow().clone();
    crate::library::restore::matching_worktree(
        &projects,
        &archive_identity(&zip),
        opened.as_deref(),
    )
    .filter(|path| path == &stored)
}

fn refill_selected_archive_list(reload: &HistoryReload) {
    let Some(center) = reload.github_archive_center.borrow().clone() else {
        return;
    };
    let selected = center
        .list
        .selected_row()
        .map(|row| PathBuf::from(row.widget_name().as_str()));
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    archive_center::fill_archive_list(&center, projects.as_deref());
    if let Some(zip) = selected {
        select_archive_zip(&center.list, &zip);
    }
}

/// Leave Archived Repositories for the Repository Center list. The window stays open.
fn leave_archived_repositories(reload: &HistoryReload) {
    let stack = reload.github_catalog_stack.borrow().clone();
    let page = reload.github_archive_center.borrow().clone();
    let dialog = reload.github_catalog_dialog.borrow().clone();
    let Some(stack) = stack else {
        return;
    };
    let Some(page) = page else {
        return;
    };
    stack.set_visible_child_name(archive_center::GITHUB_PAGE);
    page.back.set_sensitive(false);
    page.sign_in.set_visible(false);
    page.heading.set_title(github::AccountChrome::GITHUB_CENTER);
    if let Some(dialog) = dialog {
        dialog.set_title(github::AccountChrome::GITHUB_CENTER);
        apply_github_catalog_dialog_size(&dialog);
    }
    set_catalog_search_live(reload, true);
}

fn delete_selected_archive(reload: &HistoryReload, selected: &Rc<RefCell<Option<PathBuf>>>) {
    let Some(path) = selected.borrow().clone() else {
        return;
    };
    if crate::library::delete_copy::delete_blocked_while_archiving(reload.export_busy.get()) {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Delete can run when it finishes.",
        ));
        return;
    }
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a projects folder first."));
        return;
    };
    let catalog: Vec<String> = reload
        .github_repos
        .borrow()
        .iter()
        .map(|repo| repo.slug())
        .collect();
    let opened = reload.opened_repo.borrow().clone();
    let (copies, name) = crate::library::delete_copy::archive_delete_facts(
        &projects,
        &path,
        &catalog,
        opened.as_deref(),
    );
    let others = crate::library::delete_copy::other_copy_count(
        copies,
        crate::library::delete_copy::DeleteSubject::Archive,
    );
    match crate::library::delete_copy::delete_step(others) {
        crate::library::delete_copy::DeleteStep::ConfirmTrash => {
            confirm_archive_trash(reload, selected, path);
        }
        crate::library::delete_copy::DeleteStep::TypeName => {
            confirm_last_archive_copy(reload, selected, path, name);
        }
    }
}

pub(crate) fn build_archive_trash_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Delete Archive…")
        .body("Another copy remains on this computer or in the recorded remote. This moves the archive to the trash.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete Archive");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

fn confirm_archive_trash(
    reload: &HistoryReload,
    selected: &Rc<RefCell<Option<PathBuf>>>,
    path: PathBuf,
) {
    let dialog = build_archive_trash_dialog();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            selected,
            move |_, response| {
                if response == "delete" {
                    trash_archive_zip(&reload, &selected, &path);
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn build_last_archive_copy_dialog(name: &str) -> (adw::AlertDialog, gtk::Entry) {
    let entry = gtk::Entry::new();
    entry.set_placeholder_text(Some(name));
    let dialog = adw::AlertDialog::builder()
        .heading("Delete the last copy?")
        .body(format!(
            "Type {name} to move this archive to the trash. Nothing is removed from GitHub."
        ))
        .extra_child(&entry)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete Archive");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    (dialog, entry)
}

fn confirm_last_archive_copy(
    reload: &HistoryReload,
    selected: &Rc<RefCell<Option<PathBuf>>>,
    path: PathBuf,
    name: String,
) {
    let (dialog, entry) = build_last_archive_copy_dialog(&name);
    let focus_entry = entry.clone();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            selected,
            move |_, response| {
                if response != "delete" {
                    return;
                }
                let typed = entry.text();
                if !crate::library::delete_copy::typed_name_allows_trash(typed.as_str(), &name) {
                    reload.post_toast(adw::Toast::new(
                        "Type the repository name to delete the last copy.",
                    ));
                    return;
                }
                trash_archive_zip(&reload, &selected, &path);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
    focus_dialog_entry(&dialog, &focus_entry);
}

fn trash_archive_zip(
    reload: &HistoryReload,
    selected: &Rc<RefCell<Option<PathBuf>>>,
    path: &std::path::Path,
) {
    if crate::library::delete_copy::delete_blocked_while_archiving(reload.export_busy.get()) {
        reload.post_toast(adw::Toast::new(
            "An archive is still being written. Delete can run when it finishes.",
        ));
        return;
    }
    if !crate::library::delete_copy::deletion_trashes()
        || crate::library::delete_copy::deletion_calls_github()
    {
        return;
    }
    match crate::host::linux::common::library::trash_path(path) {
        Ok(()) => {
            selected.borrow_mut().take();
            show_archived_repositories(reload, catalog_signed_in(reload));
            reload.post_toast(adw::Toast::new("Archive moved to the trash."));
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not trash the archive: {err}"
            )));
        }
    }
}

pub(crate) fn present_archive_repository(reload: &HistoryReload, close_after: bool) {
    let Some(workdir) = repo_action_target(reload) else {
        reload.post_toast(adw::Toast::new("Open a repository before archiving."));
        return;
    };
    present_archive_for_path(reload, workdir, close_after);
}

/// Archive `workdir`. The shared panel passes its own path. This does not open the repository.
pub(crate) fn present_archive_for_path(
    reload: &HistoryReload,
    workdir: PathBuf,
    close_after: bool,
) {
    if super::repo_busy::refuse_if_busy(reload, &workdir) {
        return;
    }
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a projects folder first."));
        return;
    };
    let save_ok = save_editor_file(reload);
    let git_dirty = git::load_status(&workdir)
        .map(|status| !status.entries.is_empty())
        .unwrap_or(true);
    let editor_differed = reload.editor.is_dirty();
    let commits_allowed = crate::worktree::clone_record::read_clone_state(&workdir)
        .map(|state| !state.linked)
        .unwrap_or(true);
    let start = crate::library::archive_write::archive_close_after_editor_save(
        save_ok,
        close_after,
        git_dirty,
        editor_differed,
        commits_allowed,
    );
    if start == crate::library::archive_write::ArchiveCloseStart::Stop {
        return;
    }
    if start == crate::library::archive_write::ArchiveCloseStart::CommitFirst {
        present_commit_first(reload, &workdir);
        return;
    }
    spawn_archive(reload, workdir, projects, close_after);
}

pub(crate) fn build_commit_first_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading("Commit your changes first")
        .body("Close keeps a committed tree. Commit these changes, then close again.")
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("commit", "Commit");
    dialog.set_response_appearance("commit", adw::ResponseAppearance::Suggested);
    apply_confirm_keys(&dialog, ConfirmDefault::Main("commit"));
    dialog
}

fn present_commit_first(reload: &HistoryReload, workdir: &std::path::Path) {
    let dialog = build_commit_first_dialog();
    let workdir = workdir.to_path_buf();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                release_archive_hold(
                    &reload,
                    crate::library::archive_write::ArchiveHoldEnd::Cancel,
                );
                if crate::library::archive_write::commit_first_continues_close(response) {
                    return;
                }
                if response == "commit" && show_github_tab_for_commit(&reload, &workdir) {
                    focus_commit_subject(&reload);
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn release_archive_hold(
    reload: &HistoryReload,
    end: crate::library::archive_write::ArchiveHoldEnd,
) {
    if crate::library::archive_write::archive_hold_released(end) {
        reload.editor.set_editing_frozen(false);
        reload.export_busy.set(false);
        reload.archive_writing.set(false);
        sync_repo_chrome(reload);
        super::archive_auto::note_archive_hold_cleared(reload);
    }
}

fn spawn_archive(
    reload: &HistoryReload,
    workdir: std::path::PathBuf,
    projects: std::path::PathBuf,
    close_after: bool,
) {
    if close_after && !save_editor_file(reload) {
        release_archive_hold(reload, crate::library::archive_write::ArchiveHoldEnd::Error);
        return;
    }
    if close_after {
        reload.editor.set_editing_frozen(true);
    }
    reload.export_busy.set(true);
    reload.archive_writing.set(true);
    let guard = match reload
        .repo_busy
        .begin(&workdir, super::repo_busy::BusyKind::Archiving)
    {
        Ok(guard) => guard,
        Err(_) => {
            reload.export_busy.set(false);
            reload.archive_writing.set(false);
            sync_repo_chrome(reload);
            return;
        }
    };
    sync_repo_chrome(reload);
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let notice = if close_after {
            crate::library::archive_write::unpushed_archive_notice(
                git::unpublished_ahead_count(&workdir).unwrap_or(0),
            )
        } else {
            None
        };
        let result =
            crate::library::archive_write::prepare_archive_zip(&workdir, &projects, close_after);
        let _ = tx.send((result, workdir, notice));
    });
    let rx = std::rc::Rc::new(std::cell::RefCell::new(rx));
    let reload = reload.clone();
    let mut guard = Some(guard);
    glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok((Ok(zip), workdir, notice)) => {
                guard.take();
                if let Some(notice) = notice {
                    reload.post_toast(adw::Toast::new(&notice));
                }
                if close_after && crate::library::archive_write::archive_close_trashes(true) {
                    let closing_open =
                        reload.opened_repo.borrow().as_deref() == Some(workdir.as_path());
                    let decision = crate::library::archive_write::verified_close(
                        closing_open,
                        reload.editor.is_dirty(),
                    );
                    match decision {
                        crate::library::archive_write::VerifiedClose::KeepOpen => {
                            reload.post_toast(adw::Toast::new(
                                "Archived, and left the repository open because of unsaved edits.",
                            ));
                            let end = crate::library::archive_write::ArchiveHoldEnd::DirtyAbort;
                            if crate::library::archive_write::hold_end_requests_freshness(end) {
                                super::archive_freshness::request_archive_freshness(&reload);
                            }
                            release_archive_hold(&reload, end);
                            return glib::ControlFlow::Break;
                        }
                        crate::library::archive_write::VerifiedClose::UnloadThenTrash => {}
                        crate::library::archive_write::VerifiedClose::TrashOnly => {}
                    }
                    match super::repo_delete::trash_worktree_with(&workdir, |path| {
                        if decision == crate::library::archive_write::VerifiedClose::UnloadThenTrash
                        {
                            unload_repository(&reload);
                        }
                        crate::host::linux::common::library::trash_path(path)
                    }) {
                        Ok(()) => {
                            super::island::play_app_success(&reload);
                            reload.post_toast(adw::Toast::new("Archived and closed."));
                        }
                        Err(err) => {
                            reload.post_toast(adw::Toast::new(&format!(
                                "Archived, but could not trash the folder: {err}"
                            )));
                        }
                    }
                    fill_library(&reload);
                    refresh_catalog_after_archive(&reload);
                } else {
                    super::island::play_app_success(&reload);
                    let name = zip
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("archive.zip");
                    let toast = adw::Toast::new(&format!("Archived {name}"));
                    toast.set_button_label(Some("Show"));
                    let zip_for_show = zip.clone();
                    toast.connect_button_clicked(clone!(
                        #[strong]
                        reload,
                        move |_| show_archived_zip(&reload, &zip_for_show)
                    ));
                    reload.post_toast(toast);
                    super::archive_freshness::request_archive_freshness(&reload);
                }
                release_archive_hold(
                    &reload,
                    crate::library::archive_write::ArchiveHoldEnd::Finished,
                );
                glib::ControlFlow::Break
            }
            Ok((Err(err), _, _)) => {
                guard.take();
                release_archive_hold(
                    &reload,
                    crate::library::archive_write::ArchiveHoldEnd::Error,
                );
                reload.post_toast(adw::Toast::new(&crate::pack::export_failure_text(&err)));
                glib::ControlFlow::Break
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                guard.take();
                release_archive_hold(
                    &reload,
                    crate::library::archive_write::ArchiveHoldEnd::Error,
                );
                reload.post_toast(adw::Toast::new("Archive failed."));
                glib::ControlFlow::Break
            }
        }
    });
}

/// Open Archived Repositories and select `zip` when that row is in the list.
pub(crate) fn show_archived_zip(reload: &HistoryReload, zip: &Path) {
    present_archived_repositories(reload);
    if let Some(center) = reload.github_archive_center.borrow().clone() {
        select_archive_zip(&center.list, zip);
    }
}

/// Select the row whose widget name is the zip path. Other rows stay put.
pub(crate) fn select_archive_zip(list: &gtk::ListBox, zip: &Path) {
    let wanted = zip.to_string_lossy();
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.widget_name().as_str() == wanted.as_ref() {
            list.select_row(Some(&row));
            return;
        }
        index += 1;
    }
}

pub(crate) fn present_archived_repositories(reload: &HistoryReload) {
    if reload.github_catalog_dialog.borrow().is_none() {
        present_github_catalog_in(reload, None);
    }
    show_archived_repositories(reload, catalog_signed_in(reload));
}

pub(crate) fn show_archived_repositories(reload: &HistoryReload, signed_in: bool) {
    let _size = CatalogSizeHold(reload);
    let Some(stack) = reload.github_catalog_stack.borrow().clone() else {
        return;
    };
    stack.set_visible_child_name(archive_center::ARCHIVE_PAGE);
    let Some(center) = reload.github_archive_center.borrow().clone() else {
        return;
    };
    center.heading.set_title(archive_center::ARCHIVE_ROW_TITLE);
    if let Some(dialog) = reload.github_catalog_dialog.borrow().clone() {
        dialog.set_title(archive_center::ARCHIVE_ROW_TITLE);
    }
    center.back.set_sensitive(true);
    center.sign_in.set_visible(!signed_in);
    if !signed_in {
        archive_center::set_archive_about(&center.about, github::GITHUB_CATALOG_SIGNED_OUT);
    }
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    archive_center::fill_archive_list(&center, projects.as_deref());
    let count = projects
        .as_ref()
        .map(|path| library::archives::list_archive_zips(path).len())
        .unwrap_or(0);
    if let Some(row) = reload.github_catalog_footer.borrow().clone() {
        row.set_subtitle(&archive_center::archive_count_subtitle(count));
    }
    refresh_restore_offer(reload);
    set_catalog_search_live(reload, false);
}

pub(crate) fn refresh_catalog_after_archive(reload: &HistoryReload) {
    let list = reload.github_catalog_list.borrow().clone();
    let empty = reload.github_catalog_empty.borrow().clone();
    if let (Some(list), Some(empty)) = (list, empty) {
        fill_github_catalog_rows(reload, &list, &empty, false);
    }
}

fn list_row_count(list: &gtk::ListBox) -> i32 {
    let mut count = 0;
    while list.row_at_index(count).is_some() {
        count += 1;
    }
    count
}

/// Selected catalog slug with the `Ref` already dropped.
///
/// Open closes the dialog on this stack. `connect_closed` then
/// `borrow_mut`s the same cell, so the guard must not still be live.
fn catalog_selected_slug(reload: &HistoryReload) -> Option<String> {
    reload.github_catalog_selected.borrow().clone()
}

/// Close Repository Center and the account page, open `path` when needed, and show GitHub.
fn show_github_tab_for_commit(reload: &HistoryReload, path: &Path) -> bool {
    super::open_followup::show_commit_tab(reload, || {
        let opened = reload.opened_repo.borrow().clone();
        if open_took(opened.as_deref(), path) {
            return true;
        }
        let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
            reload.post_toast(adw::Toast::new("Choose a projects folder first."));
            return false;
        };
        match library::open_from_library(&grant, path) {
            Ok(opened_path) => load_history(&opened_path, reload),
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not open repository: {err}"
                )));
                return false;
            }
        }
        let opened = reload.opened_repo.borrow().clone();
        open_took(opened.as_deref(), path)
    })
}

pub(crate) fn focus_commit_subject(reload: &HistoryReload) {
    let subject = reload.changes.subject.clone();
    glib::idle_add_local_once(move || {
        let _ = subject.grab_focus();
    });
}

/// Close Repository Center, open `path` when needed, stage every unstaged path,
/// and focus the commit subject.
pub(crate) fn stage_dirty_worktree_for_commit(reload: &HistoryReload, path: &Path) {
    super::open_followup::open_then(reload, path, super::open_followup::OpenFollowup::StageDirty);
}

pub(crate) fn open_github_catalog_local(reload: &HistoryReload, slug: &str) {
    let key = slug.to_ascii_lowercase();
    let Some(path) = reload.github_catalog_locals.borrow().get(&key).cloned() else {
        return;
    };
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        return;
    };
    match library::open_from_library(&grant, &path) {
        Ok(opened) => {
            close_github_catalog(reload);
            load_history(&opened, reload);
        }
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not open repository: {err}"
        ))),
    }
}

/// Ctrl+D opens Clone from GitHub, including while the search box is focused.
#[must_use]
pub(crate) fn ctrl_d_opens_clone(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> bool {
    key == gtk::gdk::Key::d
        && mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
        && !mods.contains(gtk::gdk::ModifierType::SHIFT_MASK)
        && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
}

pub(crate) fn catalog_dismiss_key(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> bool {
    if key == gtk::gdk::Key::Escape {
        return !mods.contains(gtk::gdk::ModifierType::CONTROL_MASK)
            && !mods.contains(gtk::gdk::ModifierType::ALT_MASK)
            && !mods.contains(gtk::gdk::ModifierType::SHIFT_MASK)
            && !mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    }
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    let alt = mods.contains(gtk::gdk::ModifierType::ALT_MASK);
    let super_key = mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    ctrl && shift && !alt && !super_key && matches!(key, gtk::gdk::Key::o | gtk::gdk::Key::O)
}

/// Center selection wins when it is a local clone. Otherwise the open worktree.
#[must_use]
pub(crate) fn repo_action_target_path(
    center: Option<PathBuf>,
    opened: Option<PathBuf>,
) -> Option<PathBuf> {
    center.or(opened)
}

fn center_selected_clone(reload: &HistoryReload) -> Option<PathBuf> {
    if reload.github_catalog_dialog.borrow().is_none() {
        return None;
    }
    if let Some(path) = catalog_unlinked_preview_path(reload) {
        return Some(path);
    }
    let slug = reload.github_catalog_selected.borrow().clone()?;
    let key = slug.to_ascii_lowercase();
    reload.github_catalog_locals.borrow().get(&key).cloned()
}

pub(crate) fn repo_action_target(reload: &HistoryReload) -> Option<PathBuf> {
    repo_action_target_path(
        center_selected_clone(reload),
        reload.opened_repo.borrow().clone(),
    )
}

pub(crate) fn refresh_cloned_repo_icon(reload: &HistoryReload, workdir: &Path) {
    sync_library_session_dots(reload);
    if reload.opened_repo.borrow().as_deref() == Some(workdir) {
        repaint_account_logo(reload);
    }
    if reload.github_catalog_dialog.borrow().is_none() {
        return;
    }
    refresh_catalog_list_icons(reload, workdir);
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    let local_row =
        catalog_unlinked_preview_path(reload).is_some_and(|path| catalog_same_path(&path, workdir));
    let showing = if local_row {
        true
    } else {
        reload
            .github_catalog_selected
            .borrow()
            .as_ref()
            .is_some_and(|slug| {
                let key = slug.to_ascii_lowercase();
                reload
                    .github_catalog_locals
                    .borrow()
                    .get(&key)
                    .is_some_and(|path| path == workdir)
            })
    };
    if !showing {
        return;
    }
    if !paint_repo_icon(
        &pane.logo,
        workdir,
        super::repo_card::REPO_CARD_LOGO_PX as u32,
    ) {
        let fallback = if local_row {
            APP_ICON
        } else {
            "github-symbolic"
        };
        pane.logo.set_icon_name(Some(fallback));
    }
}

/// List prefixes for a cloned row and for an unlinked **Open now** or **Local** row.
fn refresh_catalog_list_icons(reload: &HistoryReload, workdir: &Path) {
    let Some(pane) = reload.github_catalog_pane.borrow().clone() else {
        return;
    };
    for list in owner_lists(&pane) {
        refresh_catalog_marks(&list, workdir);
    }
    refresh_catalog_marks(&pane.open_list, workdir);
    refresh_catalog_marks(&pane.clone_list, workdir);
    refresh_catalog_marks(&pane.local_list, workdir);
}

fn refresh_catalog_marks(list: &gtk::ListBox, workdir: &Path) {
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if let Some(action) = row.downcast_ref::<adw::ActionRow>() {
            if let Some(mark) = catalog_row_mark(action).or_else(|| catalog_local_mark(action)) {
                let bound = bound_repo_icon_workdir(&mark);
                let row_path = catalog_row_path(row.upcast_ref());
                let matches = bound
                    .as_deref()
                    .is_some_and(|path| catalog_same_path(path, workdir))
                    || row_path
                        .as_ref()
                        .is_some_and(|path| catalog_same_path(path, workdir));
                if matches {
                    let fallback = if action.has_css_class("library-github-local") {
                        APP_ICON_SYMBOLIC
                    } else {
                        "github-symbolic"
                    };
                    paint_bound_list_icon(&mark, workdir, fallback);
                }
            }
        }
        index += 1;
    }
}

fn repo_icon_install_toast(err: &crate::worktree::data::RepoIconInstallError) -> String {
    use crate::worktree::data::RepoIconInstallError;
    match err {
        RepoIconInstallError::NotSvg => "Choose an SVG file.".to_string(),
        RepoIconInstallError::Oversize => "That SVG is larger than 64 KiB.".to_string(),
        RepoIconInstallError::External => "That SVG links outside the file.".to_string(),
        RepoIconInstallError::Invalid => "That SVG could not be used.".to_string(),
        RepoIconInstallError::Io(err) => format!("Could not save the icon. {err}"),
    }
}

/// **Change icon**. Copies one SVG into `{workdir}/.git-mgr/data/icon.svg` and repaints.
pub(crate) fn present_choose_repo_icon(reload: &HistoryReload) {
    let Some(workdir) = repo_action_target(reload) else {
        reload.post_toast(adw::Toast::new("Open a cloned repository first."));
        return;
    };
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("SVG"));
    filter.add_suffix("svg");
    filter.add_mime_type("image/svg+xml");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);
    let dialog = gtk::FileDialog::builder()
        .title("Change icon")
        .modal(true)
        .accept_label("Choose")
        .default_filter(&filter)
        .filters(&filters)
        .build();
    let parent = overlay_window(&reload.overlay);
    dialog.open(
        parent.as_ref(),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            #[strong]
            workdir,
            move |result| match result {
                Ok(file) => {
                    let Some(path) = file.path() else {
                        reload.post_toast(adw::Toast::new("Choose a local SVG file."));
                        return;
                    };
                    match crate::worktree::data::install_repo_icon_from(&workdir, &path) {
                        Ok(()) => {
                            refresh_cloned_repo_icon(&reload, &workdir);
                            schedule_repo_icon_readme(&reload, &workdir);
                            reload.post_toast(adw::Toast::new("Repository icon updated."));
                        }
                        Err(err) => {
                            reload.post_toast(adw::Toast::new(&repo_icon_install_toast(&err)));
                        }
                    }
                }
                Err(err) if is_dialog_dismissed(&err) => {}
                Err(err) => {
                    reload.post_toast(adw::Toast::new(&err.to_string()));
                }
            }
        ),
    );
}

fn repo_icon_info_slug(reload: &HistoryReload, workdir: &Path) -> Option<String> {
    if reload.github_catalog_dialog.borrow().is_some() {
        if let Some(path) = catalog_unlinked_preview_path(reload) {
            if catalog_same_path(&path, workdir) {
                return readme_slug_from_remotes(workdir);
            }
        }
        let selected = reload.github_catalog_selected.borrow().clone();
        if let Some(slug) = selected {
            let key = slug.to_ascii_lowercase();
            if reload
                .github_catalog_locals
                .borrow()
                .get(&key)
                .is_some_and(|path| path == workdir)
            {
                return Some(slug);
            }
        }
    }
    if reload.opened_repo.borrow().as_deref() == Some(workdir) {
        return github_home_repo(reload).map(|repo| repo.slug());
    }
    None
}

fn readme_slug_from_remotes(workdir: &Path) -> Option<String> {
    let remotes = git::list_remotes(workdir).ok()?;
    let prefer = git::default_remote_name(&remotes).map(str::to_string);
    github::github_repo_from_remotes(
        remotes
            .iter()
            .map(|remote| (remote.name.as_str(), remote.url.as_str())),
        prefer.as_deref(),
    )
    .map(|repo| repo.slug())
}

fn render_repo_icon_readme_now(workdir: &Path, slug: Option<&str>) -> String {
    let name = recents::basename_label(workdir);
    let purpose = crate::worktree::data::repo_icon_readme_purpose(workdir);
    let workdir_text = workdir.display().to_string();
    // Repo-relative, so the committed README names no local folder.
    let icon_text = format!(
        "{}/{}",
        crate::worktree::mgr::GIT_MGR_DIR,
        crate::worktree::data::REPO_ICON_REL
    );
    let slug_owned = slug.map(str::to_string);
    crate::worktree::data::render_repo_icon_readme(
        crate::app::help::repository_icon_help_body(),
        &crate::worktree::data::RepoIconReadmeFields {
            name: &name,
            workdir: &workdir_text,
            icon_path: &icon_text,
            slug: slug_owned.as_deref(),
            purpose: &purpose,
        },
    )
}

fn write_repo_icon_readme_now(
    workdir: &Path,
    slug: Option<&str>,
) -> std::io::Result<crate::worktree::data::RepoIconReadmeEnsure> {
    let body = render_repo_icon_readme_now(workdir, slug);
    crate::worktree::data::ensure_repo_icon_readme(workdir, &body)
}

fn prepare_repo_icon_readme(
    workdir: &Path,
) -> std::io::Result<crate::worktree::data::RepoIconReadmeEnsure> {
    let repo = git::open_repository(workdir).map_err(std::io::Error::other)?;
    let path = Path::new(".git-mgr/data/README.md");
    let index = repo.index().map_err(std::io::Error::other)?;
    if (0..=3).any(|stage| index.get_path(path, stage).is_some()) {
        return Ok(crate::worktree::data::RepoIconReadmeEnsure::KeptUser);
    }
    let head = match repo.head() {
        Ok(head) => Some(head),
        Err(error) if error.code() == git2::ErrorCode::UnbornBranch => None,
        Err(error) => return Err(std::io::Error::other(error)),
    };
    if let Some(head) = head {
        let tree = head.peel_to_tree().map_err(std::io::Error::other)?;
        match tree.get_path(path) {
            Ok(_) => return Ok(crate::worktree::data::RepoIconReadmeEnsure::KeptUser),
            Err(error) if error.code() == git2::ErrorCode::NotFound => {}
            Err(error) => return Err(std::io::Error::other(error)),
        }
    }
    let slug = readme_slug_from_remotes(workdir);
    let body = render_repo_icon_readme_now(workdir, slug.as_deref());
    crate::worktree::data::create_repo_icon_readme(workdir, &body)
}

#[cfg(test)]
thread_local! {
    static TEST_README_FINISHED: RefCell<Option<Rc<dyn Fn()>>> = RefCell::new(None);
}

/// Render and write the icon README off the UI thread. A user-owned file is kept.
pub(crate) fn schedule_repo_icon_readme(reload: &HistoryReload, workdir: &Path) {
    let workdir = workdir.to_path_buf();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let outcome = prepare_repo_icon_readme(&workdir);
        let _ = tx.send((workdir, outcome));
    });
    let rx = Rc::new(RefCell::new(rx));
    glib::timeout_add_local(
        Duration::from_millis(40),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((workdir, outcome)) => {
                    glib::idle_add_local_once(clone!(
                        #[strong]
                        reload,
                        move || {
                            follow_repo_icon_readme(&reload, &workdir, outcome);
                        }
                    ));
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        ),
    );
}

fn follow_repo_icon_readme(
    reload: &HistoryReload,
    workdir: &Path,
    outcome: std::io::Result<crate::worktree::data::RepoIconReadmeEnsure>,
) {
    #[cfg(test)]
    TEST_README_FINISHED.with(|callback| {
        let callback = callback.borrow().clone();
        if let Some(callback) = callback {
            callback();
        }
    });
    match outcome {
        Ok(crate::worktree::data::RepoIconReadmeEnsure::Wrote) => {}
        Ok(crate::worktree::data::RepoIconReadmeEnsure::KeptUser) => return,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not prepare repository icon info: {err}"
            )));
            return;
        }
    }
    if reload.opened_repo.borrow().as_deref() != Some(workdir) {
        return;
    }
    if reload.editor.current_rel().as_deref() == Some(Path::new(".git-mgr/data/README.md")) {
        refresh_open_file_from_disk(reload);
    }
}

/// **Icon AI Prompt**. Copies the README prompt body, without the fence. Does not write a file.
pub(crate) fn present_repo_icon_prompt(reload: &HistoryReload) {
    let Some(workdir) = repo_action_target(reload) else {
        reload.post_toast(adw::Toast::new("Open a cloned repository first."));
        return;
    };
    let name = recents::basename_label(&workdir);
    let purpose = crate::worktree::data::repo_icon_readme_purpose(&workdir);
    let workdir_text = workdir.display().to_string();
    let icon_text = crate::worktree::data::repo_icon_path(&workdir)
        .display()
        .to_string();
    let slug = repo_icon_info_slug(reload, &workdir);
    let Some(prompt) = crate::worktree::data::repo_icon_gen_prompt(
        crate::app::help::repository_icon_help_body(),
        &crate::worktree::data::RepoIconReadmeFields {
            name: &name,
            workdir: &workdir_text,
            icon_path: &icon_text,
            slug: slug.as_deref(),
            purpose: &purpose,
        },
    ) else {
        reload.post_toast(adw::Toast::new("Could not copy the icon prompt."));
        return;
    };
    let Some(display) = gtk::gdk::Display::default() else {
        reload.post_toast(adw::Toast::new("Could not copy the icon prompt."));
        return;
    };
    display.clipboard().set_text(&prompt);
    reload.post_toast(adw::Toast::new("Icon AI prompt copied."));
}

/// **Icon info**. Writes `.git-mgr/data/README.md` and opens it in Markdown Preview.
pub(crate) fn present_repo_icon_info(reload: &HistoryReload) {
    let Some(workdir) = repo_action_target(reload) else {
        reload.post_toast(adw::Toast::new("Open a cloned repository first."));
        return;
    };
    let slug = repo_icon_info_slug(reload, &workdir);
    if let Err(err) = write_repo_icon_readme_now(&workdir, slug.as_deref()) {
        reload.post_toast(adw::Toast::new(&format!(
            "Could not write icon info. {err}"
        )));
        return;
    }
    if reload.editor.is_dirty() && !save_editor_file(reload) {
        return;
    }
    super::open_followup::leave_center_and_account(reload);
    close_file_versions(reload);
    if reload.opened_repo.borrow().as_deref() != Some(workdir.as_path()) {
        load_history(&workdir, reload);
        if reload.opened_repo.borrow().as_deref() != Some(workdir.as_path()) {
            return;
        }
    }
    show_repo_tab_apply_at(reload, crate::workdir::RepoTab::Repository, false, false);
    reveal_tree_path(reload, Path::new(".git-mgr/data/README.md"));
    reload
        .editor
        .set_md_view(crate::editor::MdViewMode::Preview);
}

pub(crate) fn close_github_catalog(reload: &HistoryReload) {
    let dialog = reload.github_catalog_dialog.borrow_mut().take();
    if let Some(dialog) = dialog {
        dialog.close();
    }
}

/// Open the panel repository's own GitHub page.
pub(crate) fn open_panel_on_github(
    reload: &HistoryReload,
    target: &super::repo_panel::RepoPanelTarget,
) {
    match target {
        super::repo_panel::RepoPanelTarget::Slug(slug) => open_github_catalog_browser(reload, slug),
        super::repo_panel::RepoPanelTarget::Path(path) => {
            let repo = super::github_home::github_repo_for_path(path);
            if let Some(repo) = repo {
                open_github_catalog_browser(reload, &repo.slug());
            } else {
                reload.post_toast(adw::Toast::new("This repository has no github.com remote."));
            }
        }
    }
}

fn open_github_catalog_browser(reload: &HistoryReload, slug: &str) {
    let Some(repo) = github::parse_github_repo_url(&format!("https://github.com/{slug}")) else {
        return;
    };
    match github::github_repo_page_url(&repo) {
        Ok(uri) => {
            let parent = overlay_window(&reload.overlay);
            gtk::UriLauncher::new(&uri).launch(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[strong]
                    reload,
                    move |result| {
                        if let Err(err) = result {
                            reload.post_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
    }
}

/// Open Repository row path: `$HOME` written as `.` (`./code/git-manager`).
fn library_repo_subtitle(path: &Path) -> String {
    let home = std::env::var_os("HOME");
    crate::workdir::home_dot_path(path, home.as_deref().map(Path::new))
}

pub(crate) fn library_worktree_row(
    path: &Path,
    grant: &Path,
    reload: &HistoryReload,
) -> adw::ActionRow {
    let title = recents::basename_label(path);
    let row = adw::ActionRow::builder()
        .title(&title)
        .subtitle(library_repo_subtitle(path))
        .title_lines(1)
        .subtitle_lines(1)
        .activatable(true)
        .build();
    let repo_icon = library_prefix_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC));
    bind_library_repo_icon(&repo_icon, path);
    let halo = library_session_halo(&repo_icon);
    let has_session = collect_tools_session_repos(reload)
        .iter()
        .any(|repo| repo == path);
    paint_library_session(&repo_icon, has_session, false);
    row.add_prefix(&halo);
    let mark = gtk::Image::from_icon_name("github-symbolic");
    mark.add_css_class("library-github-mark");
    mark.set_valign(gtk::Align::Center);
    mark.set_tooltip_text(Some("GitHub repository"));
    mark.update_property(&[gtk::accessible::Property::Label("GitHub repository")]);
    mark.set_visible(false);
    reload
        .library_session_dots
        .borrow_mut()
        .push((path.to_path_buf(), repo_icon));
    let hint = gtk::Image::from_icon_name("selection-mode-symbolic");
    hint.add_css_class("library-status");
    hint.set_valign(gtk::Align::Center);
    hint.set_visible(false);
    let session_open = repo_has_open_session(reload, path);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.add_css_class("circular");
    close.add_css_class("library-session-close");
    close.set_tooltip_text(Some("Close session"));
    close.update_property(&[gtk::accessible::Property::Label("Close session")]);
    close.set_valign(gtk::Align::Center);
    close.set_focus_on_click(false);
    let close_path = path.to_path_buf();
    close.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| close_listed_repo_session(&reload, &close_path)
    ));
    paint_library_open_session(&row, &close, session_open);
    let suffixes = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    suffixes.set_valign(gtk::Align::Center);
    suffixes.append(&mark);
    suffixes.append(&hint);
    suffixes.append(&close);
    row.add_suffix(&suffixes);
    reload
        .library_open_rows
        .borrow_mut()
        .push((path.to_path_buf(), row.clone(), close));
    reload
        .library_github_marks
        .borrow_mut()
        .push((path.to_path_buf(), mark));
    let path = path.to_path_buf();
    reload.library_hints.borrow_mut().push((path.clone(), hint));
    let grant = grant.to_path_buf();
    row.connect_activated(clone!(
        #[strong]
        reload,
        move |_| match library::open_from_library(&grant, &path) {
            Ok(opened) => load_history(&opened, &reload),
            Err(err) => reload.post_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            ))),
        }
    ));
    row
}

pub(crate) fn schedule_library_hints(reload: &HistoryReload) {
    if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
        apply_library_hints(&queued);
    });
    *reload.library_hint_debounce.borrow_mut() = Some(id);
}

pub(crate) fn apply_library_hints(reload: &HistoryReload) {
    reload.library_hint_debounce.borrow_mut().take();
    if let Some(id) = reload.library_cache_poll.borrow_mut().take() {
        id.remove();
    }
    let mut paths: Vec<PathBuf> = Vec::new();
    for (path, icon) in reload.library_hints.borrow().iter() {
        if library_hint_row_is_mapped(icon) {
            paths.push(path.clone());
        }
    }
    if paths.is_empty() {
        return;
    }
    let remotes = reload.github_repos.borrow().clone();
    let gen = reload.library_cache_gen.get();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        for path in paths {
            if let Some(snap) = library::cache::snapshot_library_row(&path, &remotes) {
                let _ = library::cache::store_library_row_cache(&path, &snap);
                out.push((path, snap));
            }
        }
        let _ = tx.send(out);
    });
    let queued = reload.clone();
    let id = glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
        Ok(snaps) => {
            if gen == queued.library_cache_gen.get() {
                apply_library_snapshots(&queued, &snaps);
            }
            queued.library_cache_poll.borrow_mut().take();
            glib::ControlFlow::Break
        }
        Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(mpsc::TryRecvError::Disconnected) => {
            queued.library_cache_poll.borrow_mut().take();
            glib::ControlFlow::Break
        }
    });
    *reload.library_cache_poll.borrow_mut() = Some(id);
}

fn apply_library_snapshots(
    reload: &HistoryReload,
    snaps: &[(PathBuf, library::cache::LibraryRowSnapshot)],
) {
    let remotes = reload.github_repos.borrow().clone();
    for (path, snap) in snaps {
        if let Some((_, mark)) = reload
            .library_github_marks
            .borrow()
            .iter()
            .find(|(row, _)| row == path)
        {
            paint_library_github_mark(mark, Some(snap), &remotes);
        }
        if let Some((_, icon)) = reload
            .library_hints
            .borrow()
            .iter()
            .find(|(row, _)| row == path)
        {
            paint_library_status(icon, snap.status);
        }
    }
    sync_library_github_heading_pulse(reload);
}

/// Hidden suffix icons are not mapped. Use the list row (visible-row gate).
pub(crate) fn library_hint_row_is_mapped(icon: &gtk::Image) -> bool {
    let row_mapped = icon
        .ancestor(gtk::ListBoxRow::static_type())
        .is_some_and(|row| row.is_mapped());
    library::library_status_should_update(row_mapped, icon.is_mapped())
}

pub(crate) fn paint_library_status(icon: &gtk::Image, hint: Option<library::NeedsWorkHint>) {
    match hint {
        Some(hint) => {
            icon.set_icon_name(Some(hint.icon_name()));
            icon.set_css_classes(&["library-status", hint.color_class()]);
            icon.set_tooltip_text(Some(hint.caption()));
            icon.update_property(&[gtk::accessible::Property::Label(hint.caption())]);
            icon.set_visible(true);
        }
        None => {
            icon.set_css_classes(&["library-status"]);
            icon.set_tooltip_text(None);
            icon.set_visible(false);
        }
    }
}

pub(crate) fn start_library_watches(reload: &HistoryReload) {
    reload.library_monitors.borrow_mut().clear();
    if !reload.picker_open.get() {
        return;
    }
    let paths: Vec<PathBuf> = reload
        .library_hints
        .borrow()
        .iter()
        .filter(|(_, icon)| library_hint_row_is_mapped(icon))
        .map(|(path, _)| path.clone())
        .collect();
    let mut holders = Vec::new();
    for path in paths {
        attach_library_repo_watch(&path, reload, &mut holders);
    }
    *reload.library_monitors.borrow_mut() = holders;
}

pub(crate) fn attach_library_repo_watch(
    repo_path: &Path,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    let Ok(repo) = git::open_repository(repo_path) else {
        return;
    };
    let git_dir = repo.path().to_path_buf();
    drop(repo);
    attach_library_watch(&git_dir, true, reload, holders);
    for rel in git::GIT_WATCH_RELATIVE {
        let path = git_dir.join(rel);
        let directory = *rel == "refs";
        attach_library_watch(&path, directory, reload, holders);
        if directory {
            attach_library_watch(&path.join("heads"), true, reload, holders);
            attach_library_watch(&path.join("remotes"), true, reload, holders);
        }
    }
}

pub(crate) fn attach_library_watch(
    path: &Path,
    directory: bool,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    if directory && !path.is_dir() {
        return;
    }
    if !directory && !path.is_file() {
        return;
    }
    let file = gio::File::for_path(path);
    let monitor = if directory {
        file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    } else {
        file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    };
    let Ok(monitor) = monitor else {
        return;
    };
    monitor.connect_changed(clone!(
        #[strong]
        reload,
        move |_, _, _, _| schedule_library_hints(&reload)
    ));
    holders.push(monitor);
}

pub(crate) fn pick_projects_folder_home(reload: &HistoryReload) {
    let Some(window) = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
    else {
        return;
    };
    let dialog = gtk::FileDialog::builder()
        .title("Projects Folder")
        .modal(true)
        .accept_label("Choose")
        .build();
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(grant)));
    }
    dialog.select_folder(
        Some(&window),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => {
                            if settings::normalize_projects_folder(&path.to_string_lossy())
                                .is_none()
                            {
                                reload.post_toast(adw::Toast::new(
                                    "Choose an existing local folder.",
                                ));
                                return;
                            }
                            if let Err(err) = settings::store_projects_folder(
                                reload.settings.as_ref(),
                                Some(&path),
                            ) {
                                reload.post_toast(adw::Toast::new(&err.to_string()));
                                return;
                            }
                            fill_library(&reload);
                        }
                        None => {
                            reload.post_toast(adw::Toast::new("Choose an existing local folder."))
                        }
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::rc::Rc;

    use super::*;

    #[gtk::test]
    fn clean_sits_above_delete_repository() {
        let _windows = crate::test_support::window_permit();
        let menu = repo_icon_overflow();
        let popover = menu.popover().expect("popover");
        let rows = popover.child().expect("rows");
        let mut child = rows.first_child();
        let mut previous: Option<gtk::Widget> = None;
        while let Some(widget) = child {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button_row_label(button) == "Delete Repository…" {
                    let clean = previous
                        .as_ref()
                        .and_then(|widget| widget.downcast_ref::<gtk::Button>())
                        .expect("Clean… is not above Delete Repository…");
                    assert_eq!(
                        button_row_label(clean),
                        "Clean…",
                        "Clean… is not above Delete Repository…"
                    );
                    assert!(
                        clean.has_css_class("clean-repository"),
                        "Clean… is not above Delete Repository…"
                    );
                    return;
                }
            }
            previous = Some(widget.clone());
            child = widget.next_sibling();
        }
        panic!("Clean… is not above Delete Repository…");
    }

    fn button_row_label(button: &gtk::Button) -> String {
        let row = button.child().expect("row");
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
    fn scheduled_open_preserves_tracked_icon_readme() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::app::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = git2::Repository::init(tmp.path()).expect("repo");
        let path = tmp.path().join(".git-mgr/data/README.md");
        std::fs::create_dir_all(path.parent().expect("data")).expect("data");
        let before = format!(
            "{}\n\n# Repository icon\n\n**Repository:** original-name\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        );
        std::fs::write(&path, &before).expect("readme");
        let mut index = repo.index().expect("index");
        index
            .add_path(Path::new(".git-mgr/data/README.md"))
            .expect("add");
        index.write().expect("index");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "test@example.invalid").expect("signature");
        repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .expect("commit");
        let index_before = std::fs::read(repo.path().join("index")).expect("index");
        let finished = Rc::new(Cell::new(false));
        let signal = finished.clone();
        TEST_README_FINISHED.with(|callback| {
            *callback.borrow_mut() = Some(Rc::new(move || signal.set(true)));
        });
        schedule_repo_icon_readme(&reload, tmp.path());
        crate::test_support::pump_until("README worker finished", || finished.get());
        assert_eq!(
            std::fs::read_to_string(&path).expect("readme"),
            before,
            "opening must not rewrite a tracked icon README"
        );
        assert_eq!(
            std::fs::read(repo.path().join("index")).expect("index"),
            index_before
        );
        TEST_README_FINISHED.with(|callback| *callback.borrow_mut() = None);
    }

    #[gtk::test]
    fn scheduled_open_readme_does_not_commit() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::app::window::center_open::test_reload();
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = git2::Repository::init(tmp.path()).expect("repo");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "test@example.invalid")
            .expect("email");
        std::fs::write(tmp.path().join("tracked.txt"), "initial\n").expect("file");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("tracked.txt")).expect("add");
        index.write().expect("write index");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = repo.signature().expect("signature");
        let head = repo
            .commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .expect("commit");
        std::fs::write(tmp.path().join("user.txt"), "staged\n").expect("file");
        index.add_path(Path::new("user.txt")).expect("stage");
        index.write().expect("write index");
        let before = std::fs::read(repo.path().join("index")).expect("index");
        let finished = Rc::new(Cell::new(false));
        let signal = finished.clone();
        TEST_README_FINISHED.with(|callback| {
            *callback.borrow_mut() = Some(Rc::new(move || signal.set(true)));
        });
        schedule_repo_icon_readme(&reload, tmp.path());
        crate::test_support::pump_until("README worker finished", || finished.get());
        assert_eq!(
            repo.head().expect("head").target(),
            Some(head),
            "opening created a commit"
        );
        assert_eq!(
            std::fs::read(repo.path().join("index")).expect("index"),
            before,
            "opening changed the index"
        );
        TEST_README_FINISHED.with(|callback| *callback.borrow_mut() = None);
    }

    #[gtk::test]
    fn archive_sound_only_on_enabled_success() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::app::window::center_open::test_reload();
        let settings = reload.settings.as_ref().expect("settings");
        settings::set_test_app_success_sound(settings, true).expect("enable sound");
        let calls = Rc::new(Cell::new(0));
        let counted = calls.clone();
        super::super::island::TEST_SUCCESS_SOUND.with(|callback| {
            *callback.borrow_mut() = Some(Rc::new(move || counted.set(counted.get() + 1)));
        });
        let projects = tempfile::tempdir().expect("projects");
        let workdir = projects.path().join("repo");
        std::fs::create_dir(&workdir).expect("workdir");
        let repo = git2::Repository::init(&workdir).expect("repo");
        std::fs::write(workdir.join("file.txt"), "file\n").expect("file");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("file.txt")).expect("add");
        index.write().expect("index");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "test@example.invalid").expect("signature");
        repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .expect("commit");
        drop(tree);
        drop(index);
        drop(repo);
        let run = |path: PathBuf| {
            spawn_archive(&reload, path, projects.path().to_path_buf(), false);
            crate::test_support::pump_until("archive finished", || !reload.export_busy.get());
        };
        run(workdir.clone());
        assert_eq!(
            calls.get(),
            1,
            "successful archive did not play exactly once"
        );
        run(projects.path().join("missing"));
        assert_eq!(calls.get(), 1, "failed archive played success sound");
        settings::set_test_app_success_sound(settings, false).expect("disable sound");
        run(workdir);
        assert_eq!(calls.get(), 1, "disabled archive sound played");
        super::super::island::TEST_SUCCESS_SOUND.with(|callback| *callback.borrow_mut() = None);
    }

    #[test]
    fn opening_readme_does_not_commit() {
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = git2::Repository::init(tmp.path()).expect("repo");
        std::fs::write(tmp.path().join("user.txt"), "staged\n").expect("file");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("user.txt")).expect("stage");
        index.write().expect("index");
        let before = std::fs::read(repo.path().join("index")).expect("index");
        prepare_repo_icon_readme(tmp.path()).expect("open bookkeeping");
        assert!(repo.head().is_err(), "opening created a commit");
        assert_eq!(
            std::fs::read(repo.path().join("index")).expect("index"),
            before
        );
    }

    #[test]
    fn opening_preserves_untracked_icon_readme() {
        let tmp = tempfile::tempdir().expect("tmp");
        git2::Repository::init(tmp.path()).expect("repo");
        let path = tmp.path().join(".git-mgr/data/README.md");
        std::fs::create_dir_all(path.parent().expect("data")).expect("data");
        let before = format!(
            "{}\nuser notes\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        );
        std::fs::write(&path, &before).expect("readme");
        prepare_repo_icon_readme(tmp.path()).expect("prepare");
        assert_eq!(
            std::fs::read_to_string(path).expect("readme"),
            before,
            "opening must not rewrite untracked user notes"
        );
    }

    #[test]
    fn opening_preserves_staged_icon_readme() {
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = git2::Repository::init(tmp.path()).expect("repo");
        let path = tmp.path().join(".git-mgr/data/README.md");
        std::fs::create_dir_all(path.parent().expect("data")).expect("data");
        let before = format!(
            "{}\nuser changes\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        );
        std::fs::write(&path, &before).expect("readme");
        let mut index = repo.index().expect("index");
        index
            .add_path(Path::new(".git-mgr/data/README.md"))
            .expect("stage");
        index.write().expect("index");
        prepare_repo_icon_readme(tmp.path()).expect("prepare");
        assert_eq!(std::fs::read_to_string(path).expect("readme"), before);
    }

    #[test]
    fn opening_preserves_staged_icon_readme_deletion() {
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = git2::Repository::init(tmp.path()).expect("repo");
        let path = tmp.path().join(".git-mgr/data/README.md");
        std::fs::create_dir_all(path.parent().expect("data")).expect("data");
        std::fs::write(&path, "tracked\n").expect("readme");
        let mut index = repo.index().expect("index");
        index
            .add_path(Path::new(".git-mgr/data/README.md"))
            .expect("add");
        index.write().expect("index");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "test@example.invalid").expect("signature");
        repo.commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
            .expect("commit");
        std::fs::remove_file(&path).expect("delete");
        index
            .remove_path(Path::new(".git-mgr/data/README.md"))
            .expect("remove");
        index.write().expect("index");
        prepare_repo_icon_readme(tmp.path()).expect("prepare");
        assert!(
            !path.exists(),
            "opening must not recreate a staged deletion"
        );
    }

    #[test]
    fn icon_readme_names_no_local_folder() {
        let tmp = tempfile::tempdir().expect("tmp");
        let body = std::fs::read_to_string({
            super::write_repo_icon_readme_now(tmp.path(), None).expect("write");
            crate::worktree::data::repo_icon_readme_path(tmp.path())
        })
        .expect("readme");
        let local = tmp.path().display().to_string();
        assert!(
            !body.contains(&local),
            "committed README must not name {local}"
        );
        assert!(
            body.contains("**Icon file:** .git-mgr/data/icon.svg"),
            "{body}"
        );
    }

    fn assert_logo_not_insensitive(button: &gtk::Button, image: &gtk::Image) {
        assert!(button.is_sensitive(), "logo button stays sensitive");
        assert!(
            !button.state_flags().contains(gtk::StateFlags::INSENSITIVE),
            "logo button has no insensitive state"
        );
        assert!(image.is_sensitive(), "logo image stays sensitive");
        assert!(
            !image.state_flags().contains(gtk::StateFlags::INSENSITIVE),
            "logo image has no insensitive state"
        );
    }

    #[gtk::test]
    fn clear_logo_action_leaves_the_button_sensitive() {
        let _ = adw::init();
        let image = gtk::Image::from_icon_name(APP_ICON);
        let button = repo_icon_logo_button(&image);
        button.set_sensitive(false);
        clear_logo_action(&button);
        assert!(button.action_name().is_none());
        assert_logo_not_insensitive(&button, &image);
        assert!(!button.can_target());
        assert!(!button.is_focusable());
    }

    #[gtk::test]
    fn archive_and_center_logos_are_not_insensitive() {
        let _windows = crate::test_support::window_permit();
        let center = super::super::archive_center::build_archive_center();
        let archive_logo = center
            .logo
            .parent()
            .and_then(|widget| widget.downcast::<gtk::Button>().ok())
            .expect("archive logo button");
        assert_logo_not_insensitive(&archive_logo, &center.logo);
        assert!(!archive_logo.can_target());

        let reload = super::super::center_open::test_reload();
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let pane = reload
            .github_catalog_pane
            .borrow()
            .clone()
            .expect("center pane");
        assert_logo_not_insensitive(&pane.logo_button, &pane.logo);
        assert!(!pane.logo_button.can_target());
        assert!(!pane.logo_button.is_focusable());
        paint_repo_icon_actions(&pane, true);
        assert!(pane.logo_button.can_target());
        assert!(pane.logo_button.is_focusable());
        assert!(pane.logo_button.is_sensitive());
        paint_repo_icon_actions(&pane, false);
        assert_logo_not_insensitive(&pane.logo_button, &pane.logo);
        assert!(!pane.logo_button.can_target());
        window.set_visible(false);
    }

    #[test]
    fn center_key_controller_checks_the_footer_before_nudge() {
        let src = include_str!("library_picker.rs");
        let keys = src.find("keys.connect_key_pressed").expect("center keys");
        let keys_end = src[keys..]
            .find("dialog.add_controller(keys)")
            .expect("controller attached");
        let body = &src[keys..keys + keys_end];
        let footer = body.find("footer_key(").expect("footer_key");
        let local = body.find("catalog_local_key(").expect("catalog_local_key");
        let nudge = body.find("nudge_list").expect("nudge");
        assert!(footer < local && local < nudge);
    }

    #[test]
    fn archive_page_enter_routes_to_restore() {
        let src = include_str!("library_picker.rs");
        let start = src.find("fn archive_page_key").expect("archive page keys");
        let body = &src[start..];
        let end = body.find("\nfn catalog_list_nudge").expect("nudge follows");
        let body = &body[..end];
        assert!(body.contains("restore_selected_archive"));
        assert!(body.contains("Key::Escape"));
        assert!(
            !body.contains("run_enter"),
            "Enter on Archived Repositories must not run the card button"
        );
        let keys = src.find("keys.connect_key_pressed").expect("center keys");
        let keys_end = src[keys..]
            .find("dialog.add_controller(keys)")
            .expect("controller attached");
        let handler = &src[keys..keys + keys_end];
        let call = handler.find("archive_page_key(").expect("archive branch");
        let enter = handler.find("run_enter(").expect("main enter");
        assert!(call < enter, "the archive page handles Enter first");
    }

    #[test]
    fn first_search_key_forwards_to_the_inner_text() {
        let src = include_str!("library_picker.rs");
        let keys = src.find("keys.connect_key_pressed").expect("center keys");
        let keys_end = src[keys..]
            .find("dialog.add_controller(keys)")
            .expect("controller attached");
        let body = &src[keys..keys + keys_end];
        let forward = body.find("controller.forward(").expect("forward");
        let insert = body.find("insert_char").expect("insert");
        assert!(body.contains("entry.delegate()"), "{body}");
        assert!(
            forward < insert,
            "the manual insert stays the fallback after forward"
        );
    }

    #[gtk::test]
    fn archive_back_button_is_always_visible() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let center = reload
            .github_archive_center
            .borrow()
            .clone()
            .expect("archive page");
        assert!(center.back.is_visible());
        assert!(!center.back.is_sensitive());
        show_archived_repositories(&reload, true);
        assert!(center.back.is_visible());
        assert!(center.back.is_sensitive());
        center.back.emit_clicked();
        assert!(center.back.is_visible());
        assert!(!center.back.is_sensitive());
        window.set_visible(false);
    }

    #[gtk::test]
    fn archive_page_arrows_move_the_archive_list() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let archives = dir.path().join("archives");
        std::fs::create_dir(&archives).expect("archives");
        for name in ["a.zip", "b.zip", "c.zip"] {
            std::fs::write(archives.join(name), b"zip").expect("zip");
        }
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let footer = reload
            .github_catalog_footer
            .borrow()
            .clone()
            .expect("footer");
        let footer_list = footer
            .parent()
            .and_then(|widget| widget.downcast::<gtk::ListBox>().ok())
            .expect("footer list");
        footer_list.select_row(Some(footer.upcast_ref::<gtk::ListBoxRow>()));
        assert!(footer_list.selected_row().is_some());
        let center = reload
            .github_archive_center
            .borrow()
            .clone()
            .expect("archive page");
        let stack = reload.github_catalog_stack.borrow().clone().expect("stack");
        stack.set_visible_child_name(super::super::archive_center::ARCHIVE_PAGE);
        super::super::archive_center::fill_archive_list(&center, Some(dir.path()));
        let first = center.list.row_at_index(0).expect("first zip");
        center.list.select_row(Some(&first));
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("dialog");
        press_center_key(&dialog, gtk::gdk::Key::Down);
        assert_eq!(
            center.list.selected_row().expect("moved").index(),
            1,
            "Down moves the archive selection"
        );
        assert!(footer_list.selected_row().is_some());
        press_center_key(&dialog, gtk::gdk::Key::End);
        assert_eq!(center.list.selected_row().expect("end").index(), 2);
        press_center_key(&dialog, gtk::gdk::Key::Down);
        assert_eq!(
            center.list.selected_row().expect("stays").index(),
            2,
            "Down on the last archive does not wrap"
        );
        window.set_visible(false);
    }

    #[gtk::test]
    fn archive_menu_escape_closes_the_menu_then_returns() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let archives = dir.path().join("archives");
        std::fs::create_dir(&archives).expect("archives");
        std::fs::write(archives.join("notes.zip"), b"zip").expect("zip");
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        show_archived_repositories(&reload, true);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("dialog");
        let stack = reload.github_catalog_stack.borrow().clone().expect("stack");
        let center = reload
            .github_archive_center
            .borrow()
            .clone()
            .expect("archive page");
        pump_until("the archive card is mapped", || {
            super::super::archive_center::archive_card_page(&center).is_mapped()
        });
        let menu = super::super::archive_center::archive_overflow(&center);
        menu.popup();
        let popover = menu.popover().expect("archive menu");
        pump_until("the archive menu is open", || popover.is_visible());
        press_center_key(&dialog, gtk::gdk::Key::Escape);
        pump_until("Escape closes only the archive menu", || {
            !popover.is_visible()
        });
        assert!(!menu.is_active(), "the first Escape closes the ⋯ menu");
        assert_eq!(
            stack.visible_child_name().as_deref(),
            Some(super::super::archive_center::ARCHIVE_PAGE),
            "the first Escape stays on Archived Repositories"
        );
        assert!(reload.github_catalog_dialog.borrow().is_some());
        assert!(
            window.is_visible(),
            "the first Escape leaves the window open"
        );
        press_center_key(&dialog, gtk::gdk::Key::Escape);
        assert_eq!(
            stack.visible_child_name().as_deref(),
            Some(super::super::archive_center::GITHUB_PAGE),
            "the second Escape returns to Repository Center"
        );
        assert!(
            reload.github_catalog_dialog.borrow().is_some(),
            "the second Escape does not close Repository Center"
        );
        assert!(
            window.is_visible(),
            "the second Escape leaves the window open"
        );
        window.set_visible(false);
    }

    fn focused_search_entry(dialog: &impl IsA<gtk::Widget>) -> Option<gtk::SearchEntry> {
        use gtk::prelude::RootExt;

        let focus = dialog.as_ref().root()?.focus()?;
        let mut current = Some(focus);
        while let Some(node) = current {
            if let Ok(entry) = node.clone().downcast::<gtk::SearchEntry>() {
                return Some(entry);
            }
            current = node.parent();
        }
        None
    }

    fn press_center_key(dialog: &impl IsA<gtk::Widget>, key: gtk::gdk::Key) {
        let model = dialog.observe_controllers();
        use gtk::glib::translate::IntoGlib;
        let keyval = key.into_glib();
        let state = gtk::gdk::ModifierType::empty();
        for index in 0..model.n_items() {
            let Some(item) = model.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
                continue;
            };
            if controller.propagation_phase() != gtk::PropagationPhase::Capture {
                continue;
            }
            let stopped = controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
            // A focused entry returns Proceed so GTK can compose. This signal
            // does not reach the entry, so the letter is inserted here.
            if !stopped {
                if let Some(ch) = key
                    .to_unicode()
                    .filter(|ch| !ch.is_control() && !ch.is_whitespace())
                {
                    if let Some(entry) = focused_search_entry(dialog) {
                        super::super::center_search::insert_char(&entry, ch);
                    }
                }
            }
            return;
        }
        panic!("center key controller is missing");
    }

    #[gtk::test]
    fn catalog_local_key_stops_at_the_ends() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let open_list = gtk::ListBox::new();
        let github_list = gtk::ListBox::new();
        let local_list = gtk::ListBox::new();
        let footer = gtk::ListBox::new();
        open_list.append(&adw::ActionRow::builder().title("open").build());
        github_list.append(&adw::ActionRow::builder().title("cloud").build());
        local_list.append(&adw::ActionRow::builder().title("local-a").build());
        local_list.append(&adw::ActionRow::builder().title("local-b").build());
        footer.append(
            &adw::ActionRow::builder()
                .title("Archived Repositories")
                .build(),
        );
        let sections = gtk::Box::new(gtk::Orientation::Vertical, 0);
        sections.append(&open_list);
        let clone_list = gtk::ListBox::new();
        clone_list.set_visible(false);
        sections.append(&github_list);
        sections.append(&clone_list);
        sections.append(&local_list);
        sections.append(&footer);
        let scroll = gtk::ScrolledWindow::new();
        scroll.set_child(Some(&sections));
        let window = gtk::Window::new();
        window.set_child(Some(&scroll));
        window.present();
        let _window = crate::test_support::TestWindow::adopt(window);
        crate::test_support::pump_until("catalog lists are mapped", || {
            open_list.is_mapped() && footer.is_mapped()
        });
        open_list.unselect_all();
        github_list.unselect_all();
        clone_list.unselect_all();
        local_list.unselect_all();
        footer.unselect_all();

        let footer_row = footer.row_at_index(0).expect("footer row");
        footer.select_row(Some(&footer_row));
        assert!(catalog_local_key(
            &open_list,
            std::slice::from_ref(&github_list),
            &clone_list,
            &local_list,
            None,
            &footer,
            &scroll,
            gtk::gdk::Key::Down
        ));
        assert!(footer.selected_row().is_some());
        assert!(github_list.selected_row().is_none());

        footer.unselect_all();
        let first = open_list.row_at_index(0).expect("first row");
        open_list.select_row(Some(&first));
        assert!(catalog_local_key(
            &open_list,
            std::slice::from_ref(&github_list),
            &clone_list,
            &local_list,
            None,
            &footer,
            &scroll,
            gtk::gdk::Key::Up
        ));
        assert_eq!(open_list.selected_row().expect("stays").index(), 0);

        open_list.unselect_all();
        let last = local_list.row_at_index(1).expect("last local");
        local_list.select_row(Some(&last));
        assert!(catalog_local_key(
            &open_list,
            std::slice::from_ref(&github_list),
            &clone_list,
            &local_list,
            None,
            &footer,
            &scroll,
            gtk::gdk::Key::Down
        ));
        assert!(footer.selected_row().is_some());
        assert!(local_list.selected_row().is_none());
    }

    fn pump_until(why: &str, ready: impl FnMut() -> bool) {
        crate::test_support::pump_until(why, ready);
    }

    /// The floating sheet maps its child after two frame ticks. Open it here so
    /// a row can take focus without waiting on the frame clock.
    fn reveal_catalog_sheet(row: &gtk::ListBoxRow) {
        use gtk::glib::prelude::ObjectExt;

        let mut node = Some(row.clone().upcast::<gtk::Widget>());
        while let Some(widget) = node {
            if widget.type_().name() == "AdwFloatingSheet" {
                widget.set_property("open", true);
                return;
            }
            node = widget.parent();
        }
    }

    fn show_test_window(reload: &HistoryReload) -> gtk::Window {
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .expect("window");
        window.present();
        window
    }

    #[gtk::test]
    fn first_open_refresh_keeps_list_focus() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        reload.github_repos_network_ok.set(true);
        let dir = tempfile::tempdir().expect("temp");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("repo");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(&repo, &opts).expect("init");
        *reload.opened_repo.borrow_mut() = Some(repo);
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let row = super::super::center_open::selected_row(&reload).expect("selected row");
        reveal_catalog_sheet(&row);
        pump_until("selected row is mapped", || row.is_mapped());
        assert!(row.is_mapped(), "selected row is on screen");
        assert!(row.grab_focus(), "row takes focus");
        pump_until("focus starts in the list", || {
            super::super::center_open::list_has_focus(&reload)
        });
        assert!(
            super::super::center_open::list_has_focus(&reload),
            "focus starts in a list"
        );
        reload
            .github_repos
            .borrow_mut()
            .push(github::GithubRemoteRepo::new(
                "local",
                "notes",
                dir.path().join("notes.git").display().to_string(),
                false,
            ));
        let list = reload.github_catalog_list.borrow().clone().expect("list");
        let empty = reload.github_catalog_empty.borrow().clone().expect("empty");
        fill_github_catalog_rows(&reload, &list, &empty, false);
        pump_until("focus stays on the selected row", || {
            let Some(focus) = dialog.focus() else {
                return false;
            };
            super::super::center_open::selected_row(&reload).is_some_and(|row| {
                focus == row.clone().upcast::<gtk::Widget>()
                    || focus.is_ancestor(&row)
                    || row.is_ancestor(&focus)
            })
        });
        let focus = dialog.focus().expect("focus after refresh");
        let selected = super::super::center_open::selected_row(&reload).expect("selected");
        assert!(
            focus == selected.clone().upcast::<gtk::Widget>()
                || focus.is_ancestor(&selected)
                || selected.is_ancestor(&focus),
            "focus stays on the selected row"
        );
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn plain_enter_opens_never_runs_button() {
        let _windows = crate::test_support::window_permit();
        let src = include_str!("library_picker.rs");
        let keys = src.find("keys.connect_key_pressed").expect("keys");
        let keys_end = src[keys..]
            .find("dialog.add_controller(keys)")
            .expect("attached");
        let body = &src[keys..keys + keys_end];
        let enter = body.find("Key::Return").expect("return");
        let enter_end = body[enter..]
            .find("Propagation::Stop")
            .expect("enter stops");
        let arm = &body[enter..enter + enter_end];
        assert!(arm.contains("run_enter(&reload, false)"), "{arm}");
        assert!(arm.contains("run_enter(&reload, true)"), "{arm}");
        assert!(arm.contains("focus_is_card_primary"), "{arm}");
        assert!(!arm.contains("repo-row-open"), "{arm}");
        assert!(!arm.contains("Propagation::Proceed"), "{arm}");

        let reload = super::super::center_open::test_reload();
        reload.github_repos_network_ok.set(true);
        let window = show_test_window(&reload);
        window.set_default_widget(Some(&reload.github_home.publish_push));
        assert!(window.default_widget().is_some());
        present_github_catalog(&reload);
        assert!(
            reload.github_catalog_dialog.borrow().is_some(),
            "center is up"
        );
        assert!(window.default_widget().is_none());
        close_github_catalog(&reload);
        assert!(window.default_widget().is_some());
        window.set_visible(false);
    }

    fn init_worktree(path: &std::path::Path) {
        std::fs::create_dir_all(path).expect("dir");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("init");
    }

    fn row_named(list: &gtk::ListBox, title: &str) -> gtk::ListBoxRow {
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            let name = row
                .downcast_ref::<adw::ActionRow>()
                .map(|action| action.title().to_string())
                .unwrap_or_default();
            if name == title {
                return row;
            }
            index += 1;
        }
        panic!("missing row {title}");
    }

    fn row_title(row: &gtk::ListBoxRow) -> String {
        row.downcast_ref::<adw::ActionRow>()
            .map(|action| action.title().to_string())
            .unwrap_or_default()
    }

    fn press_center_mods(
        dialog: &impl IsA<gtk::Widget>,
        key: gtk::gdk::Key,
        mods: gtk::gdk::ModifierType,
    ) -> bool {
        use gtk::glib::translate::IntoGlib;

        let model = dialog.observe_controllers();
        let keyval = key.into_glib();
        for index in 0..model.n_items() {
            let Some(item) = model.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
                continue;
            };
            if controller.propagation_phase() != gtk::PropagationPhase::Capture {
                continue;
            }
            return controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &mods]);
        }
        panic!("center key controller is missing");
    }

    fn widget_with_class(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
        if widget.has_css_class(class) {
            return Some(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = widget_with_class(&next, class) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }

    fn header_bar(widget: &gtk::Widget) -> Option<gtk::Widget> {
        let mut node = Some(widget.clone());
        while let Some(current) = node {
            if current.type_().name() == "AdwHeaderBar" {
                return Some(current);
            }
            node = current.parent();
        }
        None
    }

    fn header_width(entry: &gtk::Widget) -> i32 {
        header_bar(entry).map(|bar| bar.width()).unwrap_or(0)
    }

    fn packed_spacing(widget: &gtk::Widget) -> i32 {
        let parent = widget.parent().expect("packed parent");
        let name = parent.type_().name();
        parent
            .downcast::<gtk::Box>()
            .unwrap_or_else(|_| panic!("packed parent is {name}"))
            .spacing()
    }

    fn widgets_of_type(root: &gtk::Widget, name: &str, found: &mut Vec<gtk::Widget>) {
        if root.type_().name() == name {
            found.push(root.clone());
        }
        let mut child = root.first_child();
        while let Some(next) = child {
            widgets_of_type(&next, name, found);
            child = next.next_sibling();
        }
    }

    fn box_in(
        widget: &impl IsA<gtk::Widget>,
        root: &impl IsA<gtk::Widget>,
    ) -> (i32, i32, i32, i32) {
        let bounds = widget.compute_bounds(root).expect("bounds");
        (
            bounds.x().round() as i32,
            bounds.y().round() as i32,
            bounds.width().round() as i32,
            bounds.height().round() as i32,
        )
    }

    fn header_button_labeled(header: &gtk::Widget, label: &str) -> gtk::Widget {
        let mut found = Vec::new();
        widgets_of_type(header, "GtkButton", &mut found);
        found
            .into_iter()
            .find(|widget| {
                let Some(button) = widget.downcast_ref::<gtk::Button>() else {
                    return false;
                };
                if button.label().is_some_and(|text| text.as_str() == label) {
                    return true;
                }
                let mut labels = Vec::new();
                widgets_of_type(widget, "GtkLabel", &mut labels);
                labels.iter().any(|child| {
                    child
                        .downcast_ref::<gtk::Label>()
                        .is_some_and(|lbl| lbl.label().as_str() == label)
                })
            })
            .unwrap_or_else(|| panic!("header button {label}"))
    }

    fn preview_width(title: &gtk::Widget) -> i32 {
        let mut node = Some(title.clone());
        while let Some(widget) = node {
            if widget.has_css_class("repo-card-panel") {
                return widget.width_request();
            }
            node = widget.parent();
        }
        panic!("preview column");
    }

    #[gtk::test]
    fn center_header_puts_clone_and_fix_sign_in_beside_refresh() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        init_worktree(&dir.path().join("notes"));
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let notes = row_named(&pane.local_list, "notes");
        reveal_catalog_sheet(&notes);
        pane.fix_sign_in.set_visible(true);
        let header = header_bar(pane.refresh.upcast_ref()).expect("header");
        let clone = header_button_labeled(&header, "Clone");
        crate::test_support::layout_now(&window);
        assert!(
            pane.fix_sign_in.width() > 0
                && clone.width() > 0
                && pane.refresh.width() > 0
                && pane.search.width() > 0,
            "fix sign-in, clone, and refresh have a size"
        );
        let spacing = packed_spacing(pane.refresh.upcast_ref());
        let mut refresh_labels = Vec::new();
        widgets_of_type(pane.refresh.upcast_ref(), "GtkLabel", &mut refresh_labels);
        assert!(
            refresh_labels.is_empty(),
            "Refresh is icon-only (no label inside the button)"
        );
        assert!(pane.refresh.has_css_class("flat"));
        assert_eq!(pane.refresh_icon.pixel_size(), 16);
        assert!(clone.has_css_class("flat"));
        assert_eq!(
            clone.tooltip_text().as_deref(),
            Some("Clone public GitHub repositories by URL")
        );
        let mut clone_icons = Vec::new();
        widgets_of_type(&clone, "GtkImage", &mut clone_icons);
        assert_eq!(clone_icons.len(), 1);
        let clone_icon = clone_icons[0]
            .downcast_ref::<gtk::Image>()
            .expect("clone icon");
        assert_eq!(clone_icon.icon_name().as_deref(), Some("list-add-symbolic"));
        assert_eq!(clone_icon.pixel_size(), 16);
        assert_eq!(pane.fix_sign_in.label().as_deref(), Some("Fix sign-in"));
        let (refresh_x, _, refresh_w, _) = box_in(&pane.refresh, &header);
        let (clone_x, _, clone_w, _) = box_in(&clone, &header);
        let (fix_x, _, _, _) = box_in(&pane.fix_sign_in, &header);
        assert_eq!(
            clone_x,
            refresh_x + refresh_w + spacing,
            "Clone sits one header gap after Refresh"
        );
        assert_eq!(
            fix_x,
            clone_x + clone_w + spacing,
            "Fix sign-in sits one header gap after Clone"
        );
        let search_slot = pane.search.parent().expect("search slot");
        let (slot_x, _, slot_w, _) = box_in(&search_slot, &header);
        let (entry_x, _, entry_w, _) = box_in(&pane.search, &header);
        assert_eq!(
            pane.search.width_request(),
            super::super::center_search::CATALOG_SEARCH_WIDTH,
            "slot {slot_w} at {slot_x} entry {entry_w} at {entry_x} widget width {}",
            pane.search.width()
        );
        assert_eq!(entry_w, super::super::center_search::CATALOG_SEARCH_WIDTH);
        let mut controls = Vec::new();
        widgets_of_type(&header, "GtkWindowControls", &mut controls);
        widgets_of_type(&header, "AdwSheetControls", &mut controls);
        let controls = controls
            .into_iter()
            .max_by_key(|widget| box_in(widget, &header).0)
            .expect("window controls");
        let (controls_x, _, _, _) = box_in(&controls, &header);
        let search_right = entry_x + entry_w;
        let end_gap = controls_x - search_right;
        assert_eq!(
            end_gap, spacing,
            "search right {search_right} sits beside the window controls at {controls_x}"
        );
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_search_types_and_skips_hidden_rows() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        for name in ["alpha", "mid", "alpine"] {
            init_worktree(&dir.path().join(name));
        }
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let alpha = row_named(&pane.local_list, "alpha");
        reveal_catalog_sheet(&alpha);
        pump_until("alpha row is mapped", || alpha.is_mapped());
        pane.local_list.select_row(Some(&alpha));
        assert!(alpha.grab_focus());
        assert!(!pane.archive_box.is_visible());
        assert_eq!(
            pane.search.width_request(),
            super::super::center_search::CATALOG_SEARCH_WIDTH
        );
        let preview = preview_width(pane.title.upcast_ref());
        pump_until("search header has a width", || {
            header_width(pane.search.upcast_ref()) > 0
        });
        let header = header_width(pane.search.upcast_ref());
        let header_bar = header_bar(pane.search.upcast_ref()).expect("header");
        let (search_x, _, search_w, _) = box_in(&pane.search, &header_bar);
        assert_eq!(search_w, super::super::center_search::CATALOG_SEARCH_WIDTH);
        assert!(
            search_x + search_w > header / 2,
            "search x {search_x} sits on the right of the header"
        );

        press_center_key(&dialog, gtk::gdk::Key::a);
        pump_until("search shows the first letter", || {
            pane.search.text().as_str() == "a"
        });
        assert_eq!(pane.search.text().chars().count(), 1);
        assert!(
            pane.search.delegate().is_some(),
            "the search box has an inner text widget"
        );
        pump_until("a non-matching row is hidden", || {
            !row_named(&pane.local_list, "mid").is_child_visible()
        });
        assert_eq!(pane.search.text().as_str(), "a");
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("alpha stays")),
            "alpha"
        );
        assert!(!row_named(&pane.local_list, "mid").is_child_visible());
        assert!(row_named(&pane.local_list, "alpine").is_child_visible());

        press_center_key(&dialog, gtk::gdk::Key::Down);
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("next")),
            "alpine"
        );
        press_center_key(&dialog, gtk::gdk::Key::Up);
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("prev")),
            "alpha"
        );
        press_center_key(&dialog, gtk::gdk::Key::End);
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("end")),
            "alpine"
        );
        press_center_key(&dialog, gtk::gdk::Key::Home);
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("home")),
            "alpha"
        );

        pane.search.set_text("");
        let mid = row_named(&pane.local_list, "mid");
        pane.local_list.select_row(Some(&mid));
        assert!(mid.grab_focus());
        press_center_key(&dialog, gtk::gdk::Key::a);
        pump_until("search selects the first match", || {
            pane.search.text().as_str() == "a" && row_named(&pane.local_list, "alpha").is_selected()
        });
        assert_eq!(pane.search.text().as_str(), "a");
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("first match")),
            "alpha"
        );

        pane.panel.card_open.set_visible(true);
        pane.panel.card_open.set_sensitive(true);
        dialog.set_focus(Some(&pane.panel.card_open));
        press_center_key(&dialog, gtk::gdk::Key::l);
        assert_eq!(pane.search.text().as_str(), "al");

        let plain = gtk::gdk::ModifierType::empty();
        let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
        press_center_mods(&dialog, gtk::gdk::Key::o, ctrl);
        press_center_mods(&dialog, gtk::gdk::Key::Return, ctrl);
        assert_eq!(pane.search.text().as_str(), "al");
        press_center_key(&dialog, gtk::gdk::Key::Escape);
        assert!(pane.search.text().is_empty());
        assert!(reload.github_catalog_dialog.borrow().is_some());
        assert_eq!(
            row_title(&pane.local_list.selected_row().expect("kept")),
            "alpha"
        );
        for key in [gtk::gdk::Key::z, gtk::gdk::Key::z, gtk::gdk::Key::z] {
            press_center_key(&dialog, key);
        }
        pump_until("an empty search result is shown", || {
            pane.search.text().as_str() == "zzz" && pane.search_empty.is_visible()
        });
        assert_eq!(pane.search.text().as_str(), "zzz");
        assert!(pane.search_empty.is_visible());
        assert!(pane.search_empty.text().contains("zzz"));
        assert!(pane.local_list.selected_row().is_none());
        assert_eq!(preview_width(pane.title.upcast_ref()), preview);
        press_center_mods(&dialog, gtk::gdk::Key::Return, plain);
        assert!(reload.github_catalog_dialog.borrow().is_some());
        assert_eq!(header_width(pane.search.upcast_ref()), header);
        pane.fix_sign_in.set_visible(true);
        pump_until("fix sign-in is in the header", || {
            pane.fix_sign_in.is_mapped() && pane.fix_sign_in.width() > 0
        });
        assert_eq!(header_width(pane.search.upcast_ref()), header);
        assert_eq!(
            box_in(&pane.search, &header_bar).0,
            search_x,
            "search x stays put when Fix sign-in is shown"
        );
        pane.fix_sign_in.set_visible(false);
        assert_eq!(header_width(pane.search.upcast_ref()), header);
        assert_eq!(box_in(&pane.search, &header_bar).0, search_x);
        assert_eq!(
            pane.search.width_request(),
            super::super::center_search::CATALOG_SEARCH_WIDTH
        );
        press_center_key(&dialog, gtk::gdk::Key::Escape);
        assert!(pane.search.text().is_empty());
        assert!(reload.github_catalog_dialog.borrow().is_some());
        press_center_key(&dialog, gtk::gdk::Key::Escape);
        assert!(reload.github_catalog_dialog.borrow().is_none());
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_search_archive_section_and_archived_page() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        init_worktree(&dir.path().join("notes"));
        let archives = dir.path().join("archives");
        std::fs::create_dir(&archives).expect("archives");
        std::fs::write(archives.join("kept.zip"), b"zip").expect("zip");
        std::fs::write(archives.join("other.zip"), b"zip").expect("zip");
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        assert!(!pane.archive_box.is_visible());
        let notes = row_named(&pane.local_list, "notes");
        reveal_catalog_sheet(&notes);
        pump_until("notes row is mapped", || notes.is_mapped());
        assert!(notes.grab_focus());
        for key in [
            gtk::gdk::Key::k,
            gtk::gdk::Key::e,
            gtk::gdk::Key::p,
            gtk::gdk::Key::t,
        ] {
            press_center_key(&dialog, key);
        }
        pump_until("archive matches are shown", || {
            pane.archive_box.is_visible()
        });
        assert!(pane.archive_box.is_visible());
        assert_eq!(
            super::super::center_search::shown_count(&pane.archive_list),
            1
        );
        assert_eq!(
            row_title(&pane.archive_list.selected_row().expect("archive")),
            "kept"
        );
        assert!(!row_named(&pane.archive_list, "other").is_child_visible());
        press_center_key(&dialog, gtk::gdk::Key::Return);
        let stack = reload.github_catalog_stack.borrow().clone().expect("stack");
        pump_until("the archived page is shown", || {
            stack.visible_child_name().as_deref()
                == Some(super::super::archive_center::ARCHIVE_PAGE)
        });
        assert_eq!(
            stack.visible_child_name().as_deref(),
            Some(super::super::archive_center::ARCHIVE_PAGE)
        );
        let center = reload
            .github_archive_center
            .borrow()
            .clone()
            .expect("archive page");
        let selected = center.list.selected_row().expect("selected zip");
        assert!(selected.widget_name().ends_with("kept.zip"));
        assert!(!pane.search.is_sensitive());
        assert!(pane.search.text().is_empty());
        assert_eq!(
            pane.search.width_request(),
            super::super::center_search::CATALOG_SEARCH_WIDTH
        );
        center.back.emit_clicked();
        assert!(pane.search.is_sensitive());
        assert_eq!(
            pane.search.width_request(),
            super::super::center_search::CATALOG_SEARCH_WIDTH
        );
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_search_space_activates_open_and_leaves_entry_empty() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        init_worktree(&dir.path().join("alpha"));
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let row = row_named(&pane.local_list, "alpha");
        reveal_catalog_sheet(&row);
        pump_until("open row is mapped", || row.is_mapped());
        let open = widget_with_class(row.upcast_ref(), "repo-row-open").expect("open");
        let hits = Rc::new(Cell::new(0u32));
        let seen = hits.clone();
        open.downcast_ref::<gtk::Button>()
            .expect("button")
            .connect_clicked(move |_| seen.set(seen.get() + 1));
        dialog.set_focus(Some(&open));
        press_center_key(&dialog, gtk::gdk::Key::space);
        assert_eq!(hits.get(), 1);
        assert!(pane.search.text().is_empty());
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_search_ctrl_shift_o_closes_without_typing() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        init_worktree(&dir.path().join("alpha"));
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let row = row_named(&pane.local_list, "alpha");
        reveal_catalog_sheet(&row);
        pump_until("search row is mapped", || row.is_mapped());
        assert!(row.grab_focus());
        press_center_key(&dialog, gtk::gdk::Key::a);
        pump_until("search shows a", || pane.search.text().as_str() == "a");
        dialog.set_focus(Some(&pane.search));
        press_center_key(&dialog, gtk::gdk::Key::Right);
        assert_eq!(pane.search.text().as_str(), "a");
        assert!(super::super::center_search::focus_is_entry(
            dialog.focus().as_ref(),
            &pane.search
        ));
        let mods = gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK;
        press_center_mods(&dialog, gtk::gdk::Key::o, mods);
        assert_eq!(pane.search.text().as_str(), "a");
        assert!(reload.github_catalog_dialog.borrow().is_none());
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_search_focused_printable_is_left_to_gtk() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        init_worktree(&dir.path().join("alpha"));
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("center");
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let row = row_named(&pane.local_list, "alpha");
        reveal_catalog_sheet(&row);
        pump_until("printable row is mapped", || row.is_mapped());
        assert!(row.grab_focus());
        press_center_key(&dialog, gtk::gdk::Key::a);
        pump_until("the first letter is in the search box", || {
            pane.search.text().as_str() == "a"
                && super::super::center_search::focus_is_entry(
                    dialog.focus().as_ref(),
                    &pane.search,
                )
        });
        assert_eq!(pane.search.text().as_str(), "a");
        assert!(super::super::center_search::focus_is_entry(
            dialog.focus().as_ref(),
            &pane.search
        ));
        let stopped = press_center_mods(&dialog, gtk::gdk::Key::b, gtk::gdk::ModifierType::empty());
        assert!(!stopped, "a focused printable key proceeds");
        assert_eq!(pane.search.text().as_str(), "a");
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn center_clone_detach_and_restore_link_move_card_and_preserve_about() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let work = dir.path().join("cargo");
        init_worktree(&work);
        {
            let repo = git2::Repository::open(&work).expect("repo");
            std::fs::write(work.join("README.md"), "source\n").expect("readme");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("README.md")).expect("add");
            index.write().expect("write");
            let tree = repo
                .find_tree(index.write_tree().expect("tree"))
                .expect("tree");
            let sig = git2::Signature::now("Source", "test@example.invalid").expect("signature");
            repo.commit(Some("HEAD"), &sig, &sig, "source", &tree, &[])
                .expect("commit");
        }
        let source = github::GithubRepoRef {
            owner: "rust-lang".to_string(),
            name: "cargo".to_string(),
        };
        let record = crate::worktree::clone_record::CloneRecord {
            source: source.clone(),
            about: Some("The Rust package manager".to_string()),
            stars: Some(12800),
        };
        crate::worktree::clone_record::record_clone(&work, &record).expect("record clone");
        let repo = git2::Repository::open(&work).expect("repo");
        repo.remote("origin", "https://github.com/rust-lang/cargo.git")
            .expect("origin");
        let about = github::GithubRepoAbout {
            description: "The Rust package manager".to_string(),
            stars: 12800,
            watching: 50,
            forks: 2400,
            can_push: false,
        };
        github::store_repo_about_cache(&work, &source, &about).expect("about cache");
        settings::store_projects_folder(reload.settings.as_ref(), Some(dir.path()))
            .expect("projects folder");

        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        let list = reload.github_catalog_list.borrow().clone().expect("list");
        assert_eq!(list_row_count(&list), 0);
        assert_eq!(
            list_row_count(&pane.clone_list),
            1,
            "linked clone starts in Clone from GitHub list"
        );
        assert_eq!(list_row_count(&pane.local_list), 0);

        let pop = pane.icon_menu.popover().expect("popover");
        let rows = pop
            .child()
            .expect("rows")
            .downcast::<gtk::Box>()
            .expect("box");
        let first = rows.first_child().expect("first row");
        assert_eq!(first.widget_name().as_str(), super::CLONE_SNAPSHOT_ROW_NAME);
        let snapshot = first.downcast::<gtk::Button>().expect("button");
        assert_eq!(
            snapshot.action_name().as_deref(),
            Some("win.choose-snapshot-date")
        );
        let detach = snapshot.next_sibling().expect("detach row");
        assert_eq!(detach.widget_name().as_str(), super::CLONE_LINK_ROW_NAME);
        let detach = detach.downcast::<gtk::Button>().expect("detach");
        assert_eq!(
            detach.action_name().as_deref(),
            Some("win.detach-github-source")
        );
        assert!(
            pane.about_source_info.is_visible(),
            "linked clone shows mirror info icon beside About"
        );
        assert_eq!(
            pane.about_source_info.icon_name().as_deref(),
            Some("help-about-symbolic")
        );
        assert_eq!(
            pane.about_source_info.tooltip_text().as_deref(),
            Some("This repository mirrors github.com/rust-lang/cargo, so it can't push. Detach it to push your own changes.")
        );

        super::execute_detach_source(&reload, &work);
        assert_eq!(list_row_count(&pane.clone_list), 0);
        assert_eq!(
            list_row_count(&pane.local_list),
            1,
            "detached clone moves to Local Repositories"
        );
        assert!(
            pane.local_list.selected_row().is_some(),
            "selection stays on the moved repository"
        );
        assert_eq!(
            pane.stars.text().as_str(),
            "12800",
            "frozen stars preserved"
        );
        assert!(
            pane.about_source_info.is_visible(),
            "detached clone shows original source info button"
        );
        assert_eq!(
            pane.about_source_info.icon_name().as_deref(),
            Some("help-about-symbolic")
        );
        assert_eq!(
            pane.about_source_info.tooltip_text().as_deref(),
            Some("Originally cloned from rust-lang/cargo (https://github.com/rust-lang/cargo)")
        );
        let first_after = rows.first_child().expect("first row after detach");
        let btn = first_after.downcast::<gtk::Button>().expect("button");
        assert_eq!(
            btn.action_name().as_deref(),
            Some("win.restore-github-link")
        );

        super::execute_restore_link(&reload, &work);
        assert_eq!(
            list_row_count(&pane.clone_list),
            1,
            "restored clone moves back to Clone from GitHub"
        );
        assert!(
            pane.clone_list.selected_row().is_some(),
            "selection stays on the restored repository in Clone from GitHub"
        );
        assert_eq!(list_row_count(&pane.local_list), 0);
        assert!(pane.about_source_info.is_visible());
        assert_eq!(
            pane.about_source_info.tooltip_text().as_deref(),
            Some("This repository mirrors github.com/rust-lang/cargo, so it can't push. Detach it to push your own changes.")
        );
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    fn detach_dialog(window: &gtk::Widget) -> Option<adw::AlertDialog> {
        fn walk(widget: &gtk::Widget) -> Option<adw::AlertDialog> {
            if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
                if dialog.heading().as_deref() == Some("Detach from GitHub source?") {
                    return Some(dialog);
                }
            }
            let mut child = widget.first_child();
            while let Some(widget) = child {
                if let Some(found) = walk(&widget) {
                    return Some(found);
                }
                child = widget.next_sibling();
            }
            None
        }
        walk(window)
    }

    fn answer_detach(dialog: &adw::AlertDialog, response: &str) {
        use gtk::glib::object::ObjectExt;

        dialog.emit_by_name::<()>("response", &[&response]);
        dialog.force_close();
    }

    #[gtk::test]
    fn detach_dialog_leaves_depth_and_cancel_does_not_write() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let work = dir.path().join("app");
        init_worktree(&work);
        {
            let repo = git2::Repository::open(&work).expect("repo");
            std::fs::write(work.join("note.txt"), "snap\n").expect("note");
            let mut index = repo.index().expect("index");
            index
                .add_path(std::path::Path::new("note.txt"))
                .expect("add");
            index.write().expect("write");
            let tree = repo
                .find_tree(index.write_tree().expect("tree"))
                .expect("tree");
            let sig = git2::Signature::now("Source", "test@example.invalid").expect("signature");
            repo.commit(Some("HEAD"), &sig, &sig, "snap", &tree, &[])
                .expect("commit");
        }
        let source = github::GithubRepoRef {
            owner: "acme".to_string(),
            name: "app".to_string(),
        };
        let record = crate::worktree::clone_record::CloneRecord {
            source,
            about: None,
            stars: None,
        };
        crate::worktree::clone_record::record_pinned_clone(&work, &record, Some(5)).expect("pin");
        let before = crate::worktree::clone_record::read_clone_state(&work).expect("before");
        let window = show_test_window(&reload);

        super::present_detach_source_dialog(&reload, &work);
        pump_until("detach dialog is up", || {
            detach_dialog(window.upcast_ref()).is_some()
        });
        let dialog = detach_dialog(window.upcast_ref()).expect("dialog");
        assert_eq!(dialog.default_response().as_deref(), Some("detach"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
        assert_eq!(dialog.response_label("detach").as_str(), "Detach");
        assert!(dialog.extra_child().is_none(), "depth stays on History");
        answer_detach(&dialog, "cancel");
        pump_until("cancel closes the dialog", || {
            detach_dialog(window.upcast_ref()).is_none()
        });
        let state = crate::worktree::clone_record::read_clone_state(&work).expect("cancelled");
        assert!(state.linked);
        assert!(state.pinned);
        assert_eq!(state.depth, Some(5));
        assert_eq!(state.base, before.base);
        assert_eq!(state.snapshot_subject, before.snapshot_subject);
        assert_eq!(state.snapshot_at, before.snapshot_at);

        super::present_detach_source_dialog(&reload, &work);
        pump_until("detach dialog is up for detach", || {
            detach_dialog(window.upcast_ref()).is_some()
        });
        let dialog = detach_dialog(window.upcast_ref()).expect("dialog");
        answer_detach(&dialog, "detach");
        pump_until("detach closes the dialog", || {
            detach_dialog(window.upcast_ref()).is_none()
        });
        let state = crate::worktree::clone_record::read_clone_state(&work).expect("detached");
        assert!(!state.linked);
        assert!(state.pinned);
        assert_eq!(state.depth, Some(5), "detach leaves the stored depth");
        assert_eq!(state.base, before.base);
        assert_eq!(
            std::fs::read_to_string(work.join("note.txt")).expect("file"),
            "snap\n"
        );

        super::execute_restore_link(&reload, &work);
        let state = crate::worktree::clone_record::read_clone_state(&work).expect("restored");
        assert!(state.linked);
        assert!(state.pinned);
        assert_eq!(state.depth, Some(5));
        assert_eq!(state.base, before.base);
        assert_eq!(state.snapshot_subject, before.snapshot_subject);
        assert_eq!(state.snapshot_at, before.snapshot_at);

        crate::worktree::clone_record::record_history_depth(&work, None).expect("full");
        super::present_detach_source_dialog(&reload, &work);
        pump_until("full history dialog", || {
            detach_dialog(window.upcast_ref()).is_some()
        });
        let dialog = detach_dialog(window.upcast_ref()).expect("all dialog");
        assert!(dialog.extra_child().is_none());
        answer_detach(&dialog, "cancel");
        let state = crate::worktree::clone_record::read_clone_state(&work).expect("still full");
        assert!(state.linked);
        assert_eq!(state.depth, None);
        assert!(state.pinned);
        window.set_visible(false);
    }

    #[gtk::test]
    fn github_catalog_splits_signed_in_repos_by_owner() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        reload.github_token_saved.set(true);
        settings::store_github_login(reload.settings.as_ref(), "shainemeister").expect("login");
        reload.github_repos.borrow_mut().extend([
            github::GithubRemoteRepo::new(
                "RepoRet",
                "CachyHyprDark",
                "https://github.com/RepoRet/CachyHyprDark.git",
                false,
            ),
            github::GithubRemoteRepo::new(
                "shainemeister",
                "git-manager",
                "https://github.com/shainemeister/git-manager.git",
                false,
            ),
            github::GithubRemoteRepo::new(
                "RepoRet",
                "notes",
                "https://github.com/RepoRet/notes.git",
                false,
            ),
            github::GithubRemoteRepo::new(
                "RepoRetLabs",
                "lab",
                "https://github.com/RepoRetLabs/lab.git",
                false,
            ),
        ]);
        let window = show_test_window(&reload);
        present_github_catalog(&reload);
        let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
        assert_eq!(
            owner_section_names(&pane.owner_host),
            vec![
                "github-owner-shainemeister".to_string(),
                "github-owner-RepoRet".to_string(),
                "github-owner-RepoRetLabs".to_string(),
            ]
        );
        assert_eq!(
            owner_section_headings(&pane.owner_host),
            vec![
                "shainemeister".to_string(),
                "RepoRet".to_string(),
                "RepoRetLabs".to_string(),
            ]
        );
        let lists = owner_lists(&pane);
        assert_eq!(lists.len(), 3);
        assert_eq!(list_row_count(&lists[0]), 1);
        assert_eq!(
            row_title(&lists[0].row_at_index(0).expect("own row")),
            "shainemeister/git-manager"
        );
        assert_eq!(list_row_count(&lists[1]), 2);
        assert_eq!(
            row_title(&lists[1].row_at_index(0).expect("first collaborator")),
            "RepoRet/CachyHyprDark"
        );
        assert_eq!(
            row_title(&lists[1].row_at_index(1).expect("second collaborator")),
            "RepoRet/notes"
        );
        assert_eq!(list_row_count(&lists[2]), 1);
        assert_eq!(
            row_title(&lists[2].row_at_index(0).expect("labs")),
            "RepoRetLabs/lab"
        );
        let placeholder = reload
            .github_catalog_list
            .borrow()
            .clone()
            .expect("placeholder");
        assert_eq!(list_row_count(&placeholder), 0);
        assert_eq!(list_row_count(&pane.clone_list), 0);
        assert!(pane.github_box.is_visible());
        close_github_catalog(&reload);
        window.set_visible(false);
    }

    #[gtk::test]
    fn close_repository_forgets_the_saved_session() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let path = std::env::temp_dir().join(format!("gm-close-session-{}", std::process::id()));
        let other = std::env::temp_dir().join(format!("gm-other-session-{}", std::process::id()));
        let mut view = crate::workdir::RepoView::default();
        view.expanded.push(std::path::PathBuf::from("kept"));
        let mut other_view = crate::workdir::RepoView::default();
        other_view.expanded.push(std::path::PathBuf::from("other"));
        reload.repo_views.borrow_mut().insert(path.clone(), view);
        reload
            .repo_views
            .borrow_mut()
            .insert(other.clone(), other_view);
        *reload.opened_repo.borrow_mut() = Some(path.clone());
        crate::host::linux::common::ui::files_tree::unload_repository(&reload);
        let views = reload.repo_views.borrow();
        assert!(
            !views.keys().any(|key| catalog_same_path(key, &path)),
            "Close Repository must drop that saved session"
        );
        assert!(
            views.keys().any(|key| catalog_same_path(key, &other)),
            "Close Repository must leave other saved sessions"
        );
    }

    #[gtk::test]
    fn close_repository_hides_recent_changes() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let path = std::env::temp_dir().join(format!("gm-recent-close-{}", std::process::id()));
        *reload.opened_repo.borrow_mut() = Some(path);
        crate::window::files_changes::show_branch_line_total(&reload, Some((3, 1)));
        assert!(
            reload.branch_diff.get_visible(),
            "setup shows Recent changes"
        );
        reload.branch_popover.popup();
        crate::host::linux::common::ui::files_tree::unload_repository(&reload);
        assert!(
            !reload.branch_diff.get_visible(),
            "Close Repository must hide Recent changes"
        );
        assert!(
            !reload.branch_popover.is_visible(),
            "Close Repository must dismiss the Recent changes panel"
        );
    }

    fn seed_search_memory(reload: &HistoryReload, repo: &std::path::Path) {
        reload
            .changes
            .tree_index
            .replace(vec![std::path::PathBuf::from("AGENTS.md")]);
        reload.changes.tree_index_ready.set(true);
        let mut deep = std::collections::HashMap::new();
        deep.insert("AGENTS.md".to_string(), 2);
        reload.changes.repo_deep_hits.replace(Some(deep));
        reload
            .changes
            .repo_find_hits
            .replace(vec![crate::workdir::RepoFileRow {
                path: "AGENTS.md".to_string(),
                bytes: 10,
                lines: 1,
                characters: 8,
                longest_line: 8,
                tracked: true,
                text: true,
                modified: 0,
            }]);
        reload.changes.repo_tally_cache.borrow_mut().replace((
            repo.to_path_buf(),
            crate::workdir::RepoTally {
                lines: 4,
                ..crate::workdir::RepoTally::default()
            },
        ));
    }

    #[gtk::test]
    fn close_repository_drops_search_memory() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let path = std::env::temp_dir().join(format!("gm-search-close-{}", std::process::id()));
        let other = std::env::temp_dir().join(format!("gm-search-other-{}", std::process::id()));
        let mut other_view = crate::workdir::RepoView::default();
        other_view.expanded.push(std::path::PathBuf::from("kept"));
        reload
            .repo_views
            .borrow_mut()
            .insert(other.clone(), other_view);
        *reload.opened_repo.borrow_mut() = Some(path);
        seed_search_memory(&reload, &other);
        crate::host::linux::common::ui::files_tree::unload_repository(&reload);
        assert!(
            reload.changes.tree_index.borrow().is_empty(),
            "Close Repository must drop the file name index"
        );
        assert!(
            reload.changes.repo_deep_hits.borrow().is_none(),
            "Close Repository must drop deep search hits"
        );
        assert!(
            reload.changes.repo_find_hits.borrow().is_empty(),
            "Close Repository must drop file search hits"
        );
        assert!(
            reload.changes.repo_tally_cache.borrow().is_none(),
            "Close Repository must drop the tally cache"
        );
        assert!(
            reload
                .repo_views
                .borrow()
                .keys()
                .any(|key| catalog_same_path(key, &other)),
            "Close Repository must leave other saved sessions"
        );
    }

    #[gtk::test]
    fn switch_repository_drops_search_memory() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let path = std::env::temp_dir().join(format!("gm-search-switch-{}", std::process::id()));
        *reload.opened_repo.borrow_mut() = Some(path.clone());
        seed_search_memory(&reload, &path);
        crate::host::linux::common::ui::files_tree::reset_repo_view(&reload);
        assert!(
            reload.changes.repo_find_hits.borrow().is_empty(),
            "switching repositories must drop file search hits"
        );
        assert!(
            reload.changes.repo_deep_hits.borrow().is_none(),
            "switching repositories must drop deep search hits"
        );
        assert!(
            reload.changes.repo_tally_cache.borrow().is_none(),
            "switching repositories must drop the tally cache"
        );
        assert!(
            reload.changes.tree_index.borrow().is_empty(),
            "switching repositories must drop the file name index"
        );
    }

    #[gtk::test]
    fn open_repository_list_marks_a_saved_session() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let path = std::env::temp_dir().join(format!("gm-listed-session-{}", std::process::id()));
        let mut view = crate::workdir::RepoView::default();
        view.expanded.push(std::path::PathBuf::from("kept"));
        reload.repo_views.borrow_mut().insert(path.clone(), view);
        *reload.opened_repo.borrow_mut() = None;
        let row = super::library_worktree_row(&path, &path, &reload);
        assert!(
            row.has_css_class("library-repo-open"),
            "a saved session is marked in the repository list"
        );
        let close = session_close_button(&row);
        assert!(
            close.is_visible(),
            "Close session is visible for a saved session"
        );
        assert_eq!(close.tooltip_text().as_deref(), Some("Close session"));
        assert!(
            !close.has_css_class("library-session-active"),
            "Close session is not the Tools terminal ring"
        );
        let foreground = std::env::temp_dir().join(format!("gm-foreground-{}", std::process::id()));
        *reload.opened_repo.borrow_mut() = Some(foreground.clone());
        close.emit_clicked();
        assert!(
            !reload
                .repo_views
                .borrow()
                .keys()
                .any(|key| catalog_same_path(key, &path)),
            "closing a listed session drops that saved view"
        );
        assert_eq!(
            reload.opened_repo.borrow().as_deref(),
            Some(foreground.as_path()),
            "closing a background session leaves the open repository"
        );
        let mut front_view = crate::workdir::RepoView::default();
        front_view.expanded.push(std::path::PathBuf::from("front"));
        reload
            .repo_views
            .borrow_mut()
            .insert(foreground.clone(), front_view);
        crate::window::files_changes::show_branch_line_total(&reload, Some((2, 1)));
        let front = super::library_worktree_row(&foreground, &foreground, &reload);
        assert!(front.has_css_class("library-repo-open"));
        session_close_button(&front).emit_clicked();
        assert!(
            reload.opened_repo.borrow().is_none(),
            "closing the open row leaves the window empty"
        );
        assert!(
            !reload
                .repo_views
                .borrow()
                .keys()
                .any(|key| catalog_same_path(key, &foreground)),
            "closing the open row drops that saved session"
        );
        assert!(
            !reload.branch_diff.get_visible(),
            "closing the open row hides Recent changes"
        );
        let quiet_path = std::env::temp_dir().join(format!("gm-no-session-{}", std::process::id()));
        let quiet = super::library_worktree_row(&quiet_path, &quiet_path, &reload);
        assert!(
            !quiet.has_css_class("library-repo-open"),
            "a repository with no session is unmarked"
        );
    }

    fn session_close_button(row: &adw::ActionRow) -> gtk::Button {
        fn walk(widget: &gtk::Widget) -> Option<gtk::Button> {
            if widget.has_css_class("library-session-close") {
                return widget.clone().downcast::<gtk::Button>().ok();
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(found) = walk(&node) {
                    return Some(found);
                }
                child = node.next_sibling();
            }
            None
        }
        walk(row.upcast_ref()).expect("saved session has a Close session button")
    }

    fn owner_section_names(host: &gtk::Box) -> Vec<String> {
        let mut names = Vec::new();
        let mut child = host.first_child();
        while let Some(widget) = child {
            names.push(widget.widget_name().to_string());
            child = widget.next_sibling();
        }
        names
    }

    fn owner_section_headings(host: &gtk::Box) -> Vec<String> {
        let mut headings = Vec::new();
        let mut child = host.first_child();
        while let Some(widget) = child {
            if let Some(label) = widget
                .first_child()
                .and_then(|node| node.downcast::<gtk::Label>().ok())
            {
                headings.push(label.label().to_string());
            }
            child = widget.next_sibling();
        }
        headings
    }
}
