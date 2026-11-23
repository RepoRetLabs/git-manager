//! Archived Repositories page inside Repository Center.
//!
//! The footer row lives in its own list, not the GitHub list. The preview is
//! the shared repository card. It does not write the zip.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, SystemTime};

use adw::prelude::*;
use gtk::glib;

use super::library_picker::{
    catalog_list_icon, catalog_list_port, catalog_preview_port, catalog_split_row,
    repo_icon_menu_labeled, GITHUB_CATALOG_DIALOG_WIDTH,
};
#[cfg(test)]
use super::library_picker::{GITHUB_CATALOG_DIALOG_HEIGHT, GITHUB_CATALOG_SPLIT_WIDTH};
use crate::github;
use crate::identity::{APP_ICON, APP_ICON_SYMBOLIC};
use crate::library::{self, archives, identity_cache};

pub(crate) const ARCHIVE_ACTION_RESTORE: &str = "Restore";
pub(crate) const ARCHIVE_ACTION_RESTORING: &str = "Restoring…";
pub(crate) const ARCHIVE_ACTION_OPEN: &str = "Open";
pub(crate) const ARCHIVE_RESTORE_TIP: &str = "Unpack this archive into the projects folder";
pub(crate) const ARCHIVE_OPEN_TIP: &str = "Open the restored repository";

pub(crate) const ARCHIVE_PAGE: &str = "archives";
pub(crate) const GITHUB_PAGE: &str = "github";
pub(crate) const ARCHIVE_ROW_TITLE: &str = github::GITHUB_CATALOG_ARCHIVES_FOOTER;

/// Selects the row, then runs the archive Restore action.
pub(crate) type ArchiveRestoreHook = Rc<dyn Fn(&gtk::ListBox, &gtk::ListBoxRow)>;

/// Catalog dialog size. Same locked 896×512 budget as Repository Center.
#[cfg(test)]
#[must_use]
pub fn archive_dialog_size() -> (i32, i32) {
    (GITHUB_CATALOG_SPLIT_WIDTH, GITHUB_CATALOG_DIALOG_HEIGHT)
}

/// Footer subtitle. `N archives`, including zero and one.
#[must_use]
pub fn archive_count_subtitle(count: usize) -> String {
    format!("{count} archives")
}

#[derive(Clone)]
pub(crate) struct ArchiveCenter {
    pub(crate) page: gtk::Box,
    pub(crate) list: gtk::ListBox,
    pub(crate) scroll: gtk::ScrolledWindow,
    pub(crate) empty: gtk::Label,
    pub(crate) logo: gtk::Image,
    pub(crate) title: gtk::Label,
    /// Archived date, in the shared card's kind slot.
    pub(crate) kind: gtk::Label,
    /// Read-only About snapshot. Not the GitHub About editor.
    pub(crate) about: gtk::TextView,
    /// File size in the shared card's footer slot, such as `12.4 MB · zip`.
    pub(crate) footer: gtk::Label,
    pub(crate) back: gtk::Button,
    pub(crate) sign_in: gtk::Button,
    pub(crate) restore: gtk::Button,
    /// Spinner over **Restoring…**. Hidden while the button reads Restore or Open.
    pub(crate) restore_spin: gtk::Spinner,
    pub(crate) export_zip: gtk::Button,
    pub(crate) show_files: gtk::Button,
    pub(crate) delete_zip: gtk::Button,
    pub(crate) heading: adw::WindowTitle,
    /// Passive freshness icon beside the date and size. Not a button.
    pub(crate) freshness: super::archive_freshness::PassiveArchiveMark,
    /// Bumped on each refill so a late icon read is dropped.
    pub(crate) icon_gen: Rc<Cell<u64>>,
    /// Row Restore button. Empty until Repository Center installs it.
    pub(crate) on_row_restore: Rc<RefCell<Option<ArchiveRestoreHook>>>,
}

pub(crate) fn build_archive_center() -> ArchiveCenter {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    let empty = gtk::Label::builder()
        .label("No archives.")
        .wrap(true)
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .visible(false)
        .css_classes(["dim-label"])
        .build();
    let scroll = catalog_list_port(&list);
    let list_col = gtk::Box::new(gtk::Orientation::Vertical, 12);
    list_col.set_hexpand(false);
    list_col.set_width_request(GITHUB_CATALOG_DIALOG_WIDTH);
    list_col.append(&empty);
    list_col.append(&scroll);
    let (about_root, about, _about_frame) = archive_about_block();
    let card = super::repo_card::build_repo_card(&about_root);
    super::library_picker::clear_logo_action(&card.logo_button);
    card.logo_button.set_tooltip_text(None);
    card.logo_button
        .update_property(&[gtk::accessible::Property::Label("Archive icon")]);
    let restore = archive_action_button(ARCHIVE_ACTION_RESTORE, ARCHIVE_RESTORE_TIP, true);
    restore.set_visible(false);
    let restore_spin = gtk::Spinner::builder()
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .margin_start(10)
        .can_target(false)
        .width_request(16)
        .height_request(16)
        .visible(false)
        .build();
    restore_spin.update_property(&[gtk::accessible::Property::Label(ARCHIVE_ACTION_RESTORING)]);
    let face = gtk::Overlay::new();
    face.set_hexpand(true);
    face.set_child(Some(&restore));
    face.add_overlay(&restore_spin);
    let action_slot = super::repo_card::fixed_slot(super::repo_card::REPO_CARD_ACTION_PX);
    action_slot.append(&face);
    let footer = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .valign(gtk::Align::Center)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .label("")
        .build();
    let footer_slot = super::repo_card::fixed_slot(super::repo_card::REPO_CARD_FOOTER_PX);
    footer_slot.append(&footer);
    card.actions.append(&action_slot);
    card.actions.append(&footer_slot);
    let freshness = super::archive_freshness::passive_archive_mark();
    card.archive.button.set_visible(false);
    card.archive.button.set_sensitive(false);
    card.archive.button.set_can_target(false);
    card.archive.slot.add_overlay(&freshness.root);
    card.archive
        .slot
        .set_measure_overlay(&freshness.root, false);
    let (export_zip, show_files, delete_zip) = archive_overflow_menu(&card.icon_menu);
    let card_page = card.root.clone();
    card_page.set_vexpand(true);
    card_page.set_valign(gtk::Align::Start);
    super::repo_card::place_repo_card_page(&card_page, super::repo_card::RepoCardSlot::Center);
    let preview_port = catalog_preview_port(&card_page);
    let page = catalog_split_row(&list_col, &preview_port);
    page.set_hexpand(false);
    let back = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text(github::AccountChrome::GITHUB_CENTER)
        .css_classes(["flat"])
        .build();
    let sign_in = gtk::Button::builder()
        .label("Sign in")
        .css_classes(["suggested-action"])
        .build();
    let heading = adw::WindowTitle::new(github::AccountChrome::GITHUB_CENTER, "");
    let center = ArchiveCenter {
        page,
        list,
        scroll,
        empty,
        logo: card.logo,
        title: card.title,
        kind: card.kind,
        about,
        footer,
        back,
        sign_in,
        restore,
        restore_spin,
        export_zip,
        show_files,
        delete_zip,
        heading,
        freshness,
        icon_gen: Rc::new(Cell::new(0)),
        on_row_restore: Rc::new(RefCell::new(None)),
    };
    paint_archive_card(&center, &ArchiveCardState::Waiting);
    center
}

pub(crate) fn archive_footer_row(count: usize) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(ARCHIVE_ROW_TITLE)
        .subtitle(archive_count_subtitle(count))
        .activatable(true)
        .build();
    let next = gtk::Image::from_icon_name("go-next-symbolic");
    row.add_suffix(&next);
    row
}

/// Label, sensitivity, and the spinner on the archive action button.
pub(crate) fn paint_archive_action(
    center: &ArchiveCenter,
    label: &str,
    sensitive: bool,
    spinning: bool,
) {
    center.restore.set_label(label);
    center
        .restore
        .update_property(&[gtk::accessible::Property::Label(label)]);
    center.restore.set_sensitive(sensitive);
    let tip = if label == ARCHIVE_ACTION_OPEN {
        ARCHIVE_OPEN_TIP
    } else {
        ARCHIVE_RESTORE_TIP
    };
    center.restore.set_tooltip_text(Some(tip));
    center.restore_spin.set_visible(spinning);
    if spinning {
        center.restore_spin.start();
    } else {
        center.restore_spin.stop();
    }
}

fn archive_action_button(label: &str, tooltip: &str, suggested: bool) -> gtk::Button {
    let button = gtk::Button::builder()
        .label(label)
        .tooltip_text(tooltip)
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .css_classes(["file-versions-text"])
        .build();
    if suggested {
        button.add_css_class("suggested-action");
    }
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

/// **⋯** lists Export, Show in Files, then Delete. Each row closes the popover.
fn archive_overflow_menu(menu: &gtk::MenuButton) -> (gtk::Button, gtk::Button, gtk::Button) {
    let popover = menu.popover().expect("archive more menu");
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(0)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let export = archive_menu_row(
        &popover,
        "Export…",
        "document-send-symbolic",
        "Save a copy of this zip",
    );
    let show_files = archive_menu_row(
        &popover,
        "Show in Files",
        "folder-symbolic",
        "Show this zip in your file manager",
    );
    rows.append(&export);
    rows.append(&show_files);
    rows.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    let delete = archive_menu_row(
        &popover,
        "Delete Archive…",
        "user-trash-symbolic",
        "Move this zip to the trash",
    );
    delete.add_css_class("destructive-action");
    rows.append(&delete);
    popover.set_child(Some(&rows));
    menu.set_tooltip_text(Some("More archive actions"));
    menu.update_property(&[gtk::accessible::Property::Label("More archive actions")]);
    (export, show_files, delete)
}

fn archive_menu_row(
    popover: &gtk::Popover,
    label: &str,
    icon_name: &str,
    tooltip: &str,
) -> gtk::Button {
    let (button, _) = repo_icon_menu_labeled(popover, label, None, icon_name);
    button.set_tooltip_text(Some(tooltip));
    button
}

/// Read-only About at the shared card's fixed frame height.
fn archive_about_block() -> (gtk::Box, gtk::TextView, gtk::ScrolledWindow) {
    let heading = gtk::Label::builder()
        .label("About")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    header.set_hexpand(true);
    header.set_height_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX);
    header.set_vexpand(false);
    header.set_overflow(gtk::Overflow::Hidden);
    header.add_css_class("repo-card-slot");
    header.append(&heading);
    let view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .editable(false)
        .cursor_visible(false)
        .hexpand(true)
        .vexpand(false)
        .overflow(gtk::Overflow::Hidden)
        .height_request(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(6)
        .right_margin(6)
        .css_classes([
            "change-github-about",
            "change-github-about-edit-view",
            "dim-label",
        ])
        .build();
    view.update_property(&[gtk::accessible::Property::Label("About")]);
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(false)
        .overflow(gtk::Overflow::Hidden)
        .min_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .max_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .can_focus(false)
        .css_classes([
            "card",
            "change-github-about-frame",
            "change-github-about-box",
        ])
        .child(&view)
        .build();
    super::repo_card::lock_about_frame(&frame);
    let root = gtk::Box::new(
        gtk::Orientation::Vertical,
        super::repo_card::REPO_CARD_ROW_GAP_PX,
    );
    root.set_halign(gtk::Align::Fill);
    root.set_hexpand(true);
    root.set_vexpand(false);
    root.set_valign(gtk::Align::Start);
    root.append(&header);
    root.append(&frame);
    (root, view, frame)
}

/// Row subtitle: relative date and file size. Either part may be missing.
#[must_use]
pub(crate) fn archive_list_subtitle(
    modified: Option<SystemTime>,
    bytes: Option<u64>,
    now: SystemTime,
) -> String {
    let when = modified.and_then(|then| relative_past(then, now));
    let size = bytes.map(|bytes| glib::format_size(bytes).to_string());
    match (when, size) {
        (Some(when), Some(size)) => format!("{when} · {size}"),
        (Some(when), None) => when,
        (None, Some(size)) => size,
        (None, None) => String::new(),
    }
}

fn relative_past(then: SystemTime, now: SystemTime) -> Option<String> {
    let age = now.duration_since(then).ok()?;
    let secs = age.as_secs();
    Some(if secs < 60 {
        "Just now".to_string()
    } else if secs < 3_600 {
        count_ago(secs / 60, "minute")
    } else if secs < 86_400 {
        count_ago(secs / 3_600, "hour")
    } else {
        count_ago(secs / 86_400, "day")
    })
}

fn count_ago(count: u64, unit: &str) -> String {
    if count == 1 {
        format!("1 {unit} ago")
    } else {
        format!("{count} {unit}s ago")
    }
}

fn zip_subtitle(zip: &Path) -> String {
    let meta = std::fs::metadata(zip).ok();
    archive_list_subtitle(
        meta.as_ref().and_then(|meta| meta.modified().ok()),
        meta.as_ref().map(|meta| meta.len()),
        SystemTime::now(),
    )
}

pub(crate) fn set_archive_about(view: &gtk::TextView, text: &str) {
    view.buffer().set_text(text);
    let placeholder = text.is_empty()
        || text == "Select an archive."
        || text == "No About text."
        || text == github::GITHUB_CATALOG_SIGNED_OUT;
    if placeholder {
        view.add_css_class("dim-label");
    } else {
        view.remove_css_class("dim-label");
    }
}

pub(crate) fn fill_archive_list(center: &ArchiveCenter, projects: Option<&Path>) {
    let next = center.icon_gen.get().saturating_add(1);
    center.icon_gen.set(next);
    while let Some(row) = center.list.row_at_index(0) {
        center.list.remove(&row);
    }
    let Some(projects) = projects else {
        center.empty.set_visible(true);
        center.list.set_visible(false);
        return;
    };
    let zips = archives::list_archive_zips(projects);
    if zips.is_empty() {
        center.empty.set_visible(true);
        center.list.set_visible(false);
        return;
    }
    center.empty.set_visible(false);
    center.list.set_visible(true);
    for zip in &zips {
        let title = zip
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("archive");
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(zip_subtitle(zip))
            .title_lines(1)
            .activatable(true)
            .build();
        let icon = catalog_list_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC));
        icon.add_css_class("library-archive-mark");
        row.add_prefix(&icon);
        let on_disk = zip
            .file_stem()
            .is_some_and(|stem| library::is_worktree_dir(&projects.join(stem)));
        if on_disk {
            row.add_suffix(&archive_on_device_suffix());
        } else {
            let button = archive_restore_suffix();
            let list = center.list.clone();
            let hook = center.on_row_restore.clone();
            let row_for_click = row.clone();
            button.connect_clicked(move |_| {
                list.select_row(Some(&row_for_click));
                let hooked = hook.borrow().clone();
                if let Some(hooked) = hooked {
                    hooked(&list, row_for_click.upcast_ref::<gtk::ListBoxRow>());
                }
            });
            row.add_suffix(&button);
        }
        row.set_widget_name(&zip.to_string_lossy());
        center.list.append(&row);
    }
    load_archive_row_icons(center, zips);
}

fn load_archive_row_icons(center: &ArchiveCenter, zips: Vec<std::path::PathBuf>) {
    let gen = center.icon_gen.get();
    let cache = crate::host::linux::common::library::platform_identity_cache_dir();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::with_capacity(zips.len());
        for zip in zips {
            let svg = identity_cache::load_identity(&zip, &cache)
                .ok()
                .and_then(|identity| identity.icon_svg);
            out.push((zip, svg));
        }
        let _ = tx.send(out);
    });
    let list = center.list.clone();
    let icon_gen = center.icon_gen.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
        Ok(rows) => {
            if gen == icon_gen.get() {
                paint_archive_row_icons(&list, &rows);
            }
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
    });
}

fn paint_archive_row_icons(list: &gtk::ListBox, rows: &[(std::path::PathBuf, Option<String>)]) {
    for (zip, svg) in rows {
        let wanted = zip.to_string_lossy();
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if row.widget_name().as_str() == wanted.as_ref() {
                if let Some(icon) = archive_prefix_icon(&row) {
                    paint_archive_prefix(&icon, svg.as_deref());
                }
                break;
            }
            index += 1;
        }
    }
}

fn paint_archive_prefix(icon: &gtk::Image, svg: Option<&str>) {
    if let Some(texture) = svg.filter(|text| !text.is_empty()).and_then(|text| {
        crate::host::linux::common::preview::paint::catalog_svg_texture(text.as_bytes())
    }) {
        icon.set_paintable(Some(&texture));
        return;
    }
    icon.set_paintable(Option::<&gtk::gdk::Paintable>::None);
    icon.set_icon_name(Some(APP_ICON_SYMBOLIC));
}

fn archive_prefix_icon(row: &gtk::ListBoxRow) -> Option<gtk::Image> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Image> {
        if widget.has_css_class("library-archive-mark") {
            return widget.clone().downcast().ok();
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
    walk(row.upcast_ref())
}

fn archive_on_device_suffix() -> gtk::Button {
    let suffix = gtk::Button::builder()
        .icon_name(github::GITHUB_CATALOG_ON_DEVICE_ICON)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .can_target(false)
        .focusable(false)
        .tooltip_text(github::GITHUB_CATALOG_ON_DEVICE)
        .css_classes(["flat", "circular"])
        .build();
    suffix.update_property(&[gtk::accessible::Property::Label(
        github::GITHUB_CATALOG_ON_DEVICE,
    )]);
    suffix
}

fn archive_restore_suffix() -> gtk::Button {
    let suffix = gtk::Button::builder()
        .icon_name("document-revert-symbolic")
        .has_frame(false)
        .valign(gtk::Align::Center)
        .can_target(true)
        .focusable(false)
        .tooltip_text("Restore")
        .css_classes(["flat", "circular", "archive-row-restore"])
        .build();
    suffix.update_property(&[gtk::accessible::Property::Label("Restore")]);
    suffix
}

/// What the archive card shows. The zip is read before a selected state is built.
pub(crate) enum ArchiveCardState {
    /// No archive is selected.
    Waiting,
    /// One selected zip. `footer` is empty when the size is not shown.
    Selected {
        title: String,
        about: String,
        archived: String,
        footer: String,
        icon_svg: Option<String>,
        unreadable: bool,
    },
}

pub(crate) fn show_archive_identity(center: &ArchiveCenter, zip: &Path, cache_root: &Path) {
    let stem = zip
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("archive")
        .to_string();
    let facts = zip_card_facts(zip);
    let state = match identity_cache::load_identity(zip, cache_root) {
        Ok(identity) => {
            let title = if identity.name.trim().is_empty() {
                stem
            } else {
                identity.name
            };
            let about = if identity.description.is_empty() {
                "No About text.".to_string()
            } else {
                identity.description
            };
            ArchiveCardState::Selected {
                title,
                about,
                archived: facts.archived,
                footer: facts.footer,
                icon_svg: identity.icon_svg,
                unreadable: false,
            }
        }
        Err(_) => ArchiveCardState::Selected {
            title: stem,
            about: "Could not read this archive.".to_string(),
            archived: facts.archived,
            footer: String::new(),
            icon_svg: None,
            unreadable: true,
        },
    };
    paint_archive_card(center, &state);
}

pub(crate) fn paint_archive_card(center: &ArchiveCenter, state: &ArchiveCardState) {
    match state {
        ArchiveCardState::Waiting => {
            center.title.set_text("Select an archive.");
            center.kind.set_text("");
            center.footer.set_text("");
            set_archive_about(&center.about, "Select an archive.");
            paint_archive_logo(&center.logo, None);
        }
        ArchiveCardState::Selected {
            title,
            about,
            archived,
            footer,
            icon_svg,
            unreadable,
        } => {
            center.title.set_text(title);
            center.kind.set_text(archived);
            center.footer.set_text(footer);
            set_archive_about(&center.about, about);
            if *unreadable {
                center
                    .logo
                    .set_paintable(Option::<&gtk::gdk::Paintable>::None);
                center.logo.set_icon_name(Some("dialog-warning-symbolic"));
            } else {
                paint_archive_logo(&center.logo, icon_svg.as_deref());
            }
        }
    }
}

struct ZipCardFacts {
    archived: String,
    footer: String,
}

fn zip_card_facts(zip: &Path) -> ZipCardFacts {
    let meta = std::fs::metadata(zip).ok();
    let now = SystemTime::now();
    let archived = meta
        .as_ref()
        .and_then(|meta| meta.modified().ok())
        .and_then(|then| relative_past(then, now))
        .unwrap_or_default();
    let footer = meta
        .map(|meta| archive_size_footer(meta.len()))
        .unwrap_or_default();
    ZipCardFacts { archived, footer }
}

fn archive_size_footer(bytes: u64) -> String {
    format!("{} · zip", glib::format_size(bytes))
}

fn paint_archive_logo(logo: &gtk::Image, svg: Option<&str>) {
    logo.set_pixel_size(super::repo_card::REPO_CARD_LOGO_PX);
    if let Some(texture) = svg.filter(|text| !text.is_empty()).and_then(|text| {
        crate::host::linux::common::preview::paint::catalog_svg_texture(text.as_bytes())
    }) {
        logo.set_paintable(Some(&texture));
        return;
    }
    logo.set_paintable(Option::<&gtk::gdk::Paintable>::None);
    logo.set_icon_name(Some(APP_ICON));
}

/// Shared card root. Tests compare its slots with Repository Center.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_card_page(center: &ArchiveCenter) -> gtk::Box {
    let mut node = center.title.clone().upcast::<gtk::Widget>();
    loop {
        if node.has_css_class("repo-card") {
            return node.downcast::<gtk::Box>().expect("archive card");
        }
        node = node.parent().expect("archive card parent");
    }
}

/// About frame inside the shared card.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_about_frame(center: &ArchiveCenter) -> gtk::ScrolledWindow {
    center
        .about
        .parent()
        .and_then(|widget| widget.downcast().ok())
        .expect("about frame")
}

/// Restore's 34px slot.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_action_slot(center: &ArchiveCenter) -> gtk::Box {
    center
        .restore
        .parent()
        .and_then(|overlay| overlay.parent())
        .and_then(|widget| widget.downcast().ok())
        .expect("restore slot")
}

/// Size line's 34px slot.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_footer_slot(center: &ArchiveCenter) -> gtk::Box {
    center
        .footer
        .parent()
        .and_then(|widget| widget.downcast().ok())
        .expect("size slot")
}

/// **⋯** on the archive card.
#[cfg(test)]
#[must_use]
pub(crate) fn archive_overflow(center: &ArchiveCenter) -> gtk::MenuButton {
    fn walk(widget: &gtk::Widget) -> Option<gtk::MenuButton> {
        if widget.has_css_class("repo-icon-overflow") {
            return widget.clone().downcast().ok();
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
    let page = archive_card_page(center);
    walk(page.upcast_ref()).expect("archive more menu")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_dialog_uses_the_896_by_512_budget() {
        assert_eq!(archive_dialog_size(), (896, 512));
        assert_eq!(GITHUB_CATALOG_DIALOG_HEIGHT, 512);
    }

    #[test]
    fn footer_subtitle_counts_archives() {
        assert_eq!(archive_count_subtitle(0), "0 archives");
        assert_eq!(archive_count_subtitle(2), "2 archives");
    }

    #[test]
    fn archive_preview_uses_catalog_split_and_app_icon() {
        const SRC: &str = include_str!("archive_center.rs");
        let body = &SRC[..SRC.find("mod tests").expect("tests")];
        assert!(body.contains("GITHUB_CATALOG_DIALOG_WIDTH"));
        assert!(body.contains("build_repo_card"));
        assert!(body.contains("RepoCardSlot::Center"));
        assert!(body.contains("REPO_CARD_ABOUT_HEIGHT"));
        assert!(body.contains("REPO_CARD_ACTION_PX"));
        assert!(body.contains("REPO_CARD_FOOTER_PX"));
        assert_eq!(GITHUB_CATALOG_DIALOG_WIDTH, 560);
        assert!(body.contains("catalog_preview_port"));
        assert!(body.contains("catalog_list_port"));
        assert!(body.contains("page.set_hexpand(false)"));
        assert!(!body.contains("page.set_hexpand(true)"));
        assert!(!body.contains("preview.set_width_request"));
        assert!(body.contains("list_col.set_hexpand(false)"));
        assert!(body.contains("list_col.set_width_request(GITHUB_CATALOG_DIALOG_WIDTH)"));
        assert!(body.contains("change-github-about-frame"));
        assert!(body.contains("\"suggested-action\""));
        assert!(body.contains("destructive-action"));
        assert!(body.contains("Delete Archive…"));
        assert!(body.contains("More archive actions"));
        assert!(!body.contains("actions.append(&delete_zip)"));
        assert!(!body.contains("fn archive_action_row"));
        assert!(!body.contains("build_github_about_editor"));
        assert!(body.contains(".editable(false)"));
        assert!(!body.contains("set_margin_end"));
        assert!(body.contains(".title_lines(1)"));
        assert!(body.contains(".subtitle("));
        assert!(body.contains("css_classes([\"dim-label\"])"));
        assert!(body.contains("format_size"));
        assert!(body.contains("APP_ICON"));
        assert!(body.contains("APP_ICON_SYMBOLIC"));
        assert!(body.contains("catalog_svg_texture"));
        assert!(body.contains("dialog-warning-symbolic"));
        assert!(body.contains("GITHUB_CATALOG_ON_DEVICE"));
        assert!(!body.contains("emblem-ok-symbolic"));
        let rows = between(
            body,
            "pub(crate) fn fill_archive_list",
            "fn load_archive_row_icons",
        );
        assert!(
            !rows.contains("folder-symbolic"),
            "archive rows keep the repository icon"
        );
        let menu = between(body, "fn archive_overflow_menu", "fn archive_menu_row");
        let export = menu.find("\"Export…\"").expect("export");
        let show = menu.find("\"Show in Files\"").expect("show");
        let split = menu.find("Separator::new").expect("separator");
        let delete = menu.find("\"Delete Archive…\"").expect("delete");
        let destructive = menu.find("destructive-action").expect("destructive");
        assert!(export < show && show < split && split < delete && delete < destructive);
    }

    #[test]
    fn archive_row_subtitle_joins_relative_time_and_size() {
        use std::time::Duration;
        let now = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        let then = now.checked_sub(Duration::from_secs(120)).expect("past");
        let text = archive_list_subtitle(Some(then), Some(2048), now);
        assert!(
            text.starts_with("2 minutes ago · "),
            "subtitle must name the age and the size: {text}"
        );
        assert_eq!(
            archive_list_subtitle(None, None, now),
            "",
            "a missing zip has no subtitle"
        );
        let just = archive_list_subtitle(Some(now), None, now);
        assert_eq!(just, "Just now");
    }

    const ROW_ICON_SVG: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;

    fn write_identity_zip(path: &Path, icon: Option<&str>) {
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).expect("zip"));
        let opts = zip::write::SimpleFileOptions::default();
        use std::io::Write;
        if let Some(icon) = icon {
            let name = format!(
                "{}/{}",
                crate::worktree::mgr::GIT_MGR_DIR,
                crate::worktree::data::REPO_ICON_REL
            );
            writer.start_file(name, opts).expect("icon");
            writer.write_all(icon.as_bytes()).expect("svg");
        } else {
            writer.start_file("keep.txt", opts).expect("keep");
            writer.write_all(b"one").expect("body");
        }
        writer.finish().expect("finish");
    }

    fn row_mark(row: &gtk::ListBoxRow) -> gtk::Image {
        archive_prefix_icon(row).expect("archive mark")
    }

    fn restore_button(row: &gtk::ListBoxRow) -> Option<gtk::Button> {
        fn walk(widget: &gtk::Widget) -> Option<gtk::Button> {
            if widget.has_css_class("archive-row-restore") {
                return widget.clone().downcast().ok();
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
        walk(row.upcast_ref())
    }

    #[gtk::test]
    fn archive_row_icon_from_zip() {
        let _ = adw::init();
        let dir = tempfile::tempdir().expect("temp");
        let archives = dir.path().join("archives");
        std::fs::create_dir(&archives).expect("archives");
        write_identity_zip(&archives.join("marked.zip"), Some(ROW_ICON_SVG));
        write_identity_zip(&archives.join("plain.zip"), None);
        let center = build_archive_center();
        fill_archive_list(&center, Some(dir.path()));
        let marked = center.list.row_at_index(0).expect("marked");
        let plain = center.list.row_at_index(1).expect("plain");
        assert_eq!(
            row_mark(&marked).icon_name().as_deref(),
            Some(APP_ICON_SYMBOLIC)
        );
        crate::test_support::pump_until("the archive row icon is loaded", || {
            row_mark(&marked).paintable().is_some()
        });
        assert!(row_mark(&marked).paintable().is_some());
        assert!(row_mark(&plain).paintable().is_none());
        assert_eq!(
            row_mark(&plain).icon_name().as_deref(),
            Some(APP_ICON_SYMBOLIC)
        );
    }

    #[test]
    fn archive_row_icons_load_off_the_ui_thread() {
        const SRC: &str = include_str!("archive_center.rs");
        let prod = &SRC[..SRC.find("mod tests").expect("tests")];
        let fill = between(
            prod,
            "pub(crate) fn fill_archive_list",
            "fn load_archive_row_icons",
        );
        assert!(
            !fill.contains("load_identity"),
            "fill_archive_list must not read archive identity"
        );
        let loader = between(
            prod,
            "fn load_archive_row_icons",
            "fn paint_archive_row_icons",
        );
        let spawn = loader.find("std::thread::spawn").expect("worker");
        assert!(loader[spawn..].contains("load_identity"));
        assert!(!loader[..spawn].contains("load_identity"));
    }

    #[gtk::test]
    fn archive_only_rows_show_restore() {
        let _ = adw::init();
        let dir = tempfile::tempdir().expect("temp");
        let archives = dir.path().join("archives");
        std::fs::create_dir(&archives).expect("archives");
        let kept = dir.path().join("kept");
        std::fs::create_dir_all(kept.join(".git")).expect("git");
        write_identity_zip(&archives.join("gone.zip"), None);
        write_identity_zip(&archives.join("kept.zip"), None);
        let center = build_archive_center();
        fill_archive_list(&center, Some(dir.path()));
        let gone = center.list.row_at_index(0).expect("gone");
        let kept_row = center.list.row_at_index(1).expect("kept");
        let restore = restore_button(&gone).expect("restore");
        assert_eq!(restore.label().as_deref(), None);
        assert!(restore_button(&kept_row).is_none());
        let picker = include_str!("library_picker.rs");
        let hook = between(picker, "on_row_restore.borrow_mut()", "let keys =");
        assert!(hook.contains("restore_selected_archive"));
        let click = between(
            include_str!("archive_center.rs"),
            "button.connect_clicked",
            "row.add_suffix(&button)",
        );
        assert!(click.contains("select_row"));
    }

    fn zip_worktree(zip_path: &Path, seed: &Path) {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(seed, &opts).expect("init");
        {
            let mut config = repo.config().expect("config");
            config.set_str("user.name", "Tester").expect("name");
            config
                .set_str("user.email", "tester@localhost")
                .expect("email");
            std::fs::write(seed.join("keep.txt"), b"one").expect("file");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("keep.txt")).expect("add");
            let tree_id = index.write_tree().expect("tree");
            let tree = repo.find_tree(tree_id).expect("tree");
            let sig = repo.signature().expect("sig");
            repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
                .expect("commit");
        }
        drop(repo);
        let file = std::fs::File::create(zip_path).expect("zip");
        let mut writer = zip::ZipWriter::new(file);
        fn walk(writer: &mut zip::ZipWriter<std::fs::File>, root: &Path, dir: &Path) {
            for entry in std::fs::read_dir(dir).expect("read") {
                let entry = entry.expect("entry");
                let path = entry.path();
                if path.is_dir() {
                    walk(writer, root, &path);
                    continue;
                }
                let rel = path.strip_prefix(root).expect("rel");
                let name = rel
                    .components()
                    .map(|part| part.as_os_str().to_string_lossy())
                    .collect::<Vec<_>>()
                    .join("/");
                writer
                    .start_file(name, zip::write::SimpleFileOptions::default())
                    .expect("start");
                use std::io::Write;
                writer
                    .write_all(&std::fs::read(&path).expect("bytes"))
                    .expect("write");
            }
        }
        walk(&mut writer, seed, seed);
        writer.finish().expect("finish");
    }

    fn select_zip(list: &gtk::ListBox, stem: &str) {
        let suffix = format!("{stem}.zip");
        let mut index = 0;
        while let Some(row) = list.row_at_index(index) {
            if row.widget_name().ends_with(suffix.as_str()) {
                list.select_row(Some(&row));
                return;
            }
            index += 1;
        }
        panic!("missing {stem}");
    }

    fn press_dialog_key(dialog: &impl gtk::prelude::IsA<gtk::Widget>, key: gtk::gdk::Key) {
        use gtk::glib::translate::IntoGlib;
        let model = dialog.observe_controllers();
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
            let _stopped =
                controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
            return;
        }
        panic!("capture key controller");
    }

    #[gtk::test]
    fn archive_restore_becomes_open_without_auto_open() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let projects = dir.path();
        let archives = projects.join("archives");
        std::fs::create_dir(&archives).expect("archives");
        let seed = dir.path().join("seed");
        std::fs::create_dir(&seed).expect("seed");
        zip_worktree(&archives.join("notes.zip"), &seed);
        std::fs::write(archives.join("bad.zip"), b"not-a-zip").expect("bad");
        crate::settings::store_projects_folder(reload.settings.as_ref(), Some(projects))
            .expect("projects");
        let projects =
            crate::settings::load_projects_folder(reload.settings.as_ref()).expect("grant");
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .expect("window");
        window.present();
        super::super::library_picker::present_github_catalog(&reload);
        super::super::library_picker::show_archived_repositories(&reload, true);
        let center = reload
            .github_archive_center
            .borrow()
            .clone()
            .expect("archive page");
        select_zip(&center.list, "notes");
        assert_eq!(
            center.restore.label().as_deref(),
            Some(ARCHIVE_ACTION_RESTORE)
        );
        assert!(center.restore.is_sensitive());
        assert!(center.restore.is_visible());
        reload.export_busy.set(true);
        super::super::library_picker::refresh_restore_offer(&reload);
        assert_eq!(
            center.restore.label().as_deref(),
            Some(ARCHIVE_ACTION_RESTORE)
        );
        assert!(!center.restore.is_sensitive());
        assert!(!center.restore_spin.is_visible());
        reload.export_busy.set(false);
        super::super::library_picker::refresh_restore_offer(&reload);
        assert!(center.restore.is_sensitive());
        center.restore.emit_clicked();
        assert_eq!(
            center.restore.label().as_deref(),
            Some(ARCHIVE_ACTION_RESTORING)
        );
        assert!(!center.restore.is_sensitive());
        assert!(center.restore_spin.is_visible());
        assert!(center.restore_spin.is_spinning());
        assert!(reload.opened_repo.borrow().is_none());
        let notes = projects.join("notes");
        let restore = center.restore.clone();
        crate::test_support::pump_until(
            "the restored folder exists and the button reads Open",
            || notes.is_dir() && restore.label().as_deref() == Some(ARCHIVE_ACTION_OPEN),
        );
        assert!(notes.join("keep.txt").is_file());
        assert!(
            reload.opened_repo.borrow().is_none(),
            "restore does not open"
        );
        assert!(center.restore.is_sensitive());
        assert!(!center.restore_spin.is_visible());
        let dialog = reload
            .github_catalog_dialog
            .borrow()
            .clone()
            .expect("dialog");
        press_dialog_key(&dialog, gtk::gdk::Key::Return);
        let opened = notes.clone();
        crate::test_support::pump_until("Enter opens the restored repository", || {
            let wanted = std::fs::canonicalize(&opened).ok();
            reload
                .opened_repo
                .borrow()
                .as_ref()
                .is_some_and(|path| std::fs::canonicalize(path).ok() == wanted)
        });
        select_zip(&center.list, "bad");
        assert_eq!(
            center.restore.label().as_deref(),
            Some(ARCHIVE_ACTION_RESTORE)
        );
        assert!(center.restore.is_sensitive());
        center.restore.emit_clicked();
        assert_eq!(
            center.restore.label().as_deref(),
            Some(ARCHIVE_ACTION_RESTORING)
        );
        assert!(!center.restore.is_sensitive());
        let failed = center.restore.clone();
        crate::test_support::pump_until("a failed restore returns to Restore", || {
            failed.label().as_deref() == Some(ARCHIVE_ACTION_RESTORE) && failed.is_sensitive()
        });
        assert!(!projects.join("bad").exists());
        assert_eq!(
            reload
                .opened_repo
                .borrow()
                .as_ref()
                .and_then(|path| std::fs::canonicalize(path).ok()),
            std::fs::canonicalize(&opened).ok()
        );
        press_dialog_key(&dialog, gtk::gdk::Key::Escape);
        let stack = reload.github_catalog_stack.borrow().clone().expect("stack");
        assert_eq!(stack.visible_child_name().as_deref(), Some(GITHUB_PAGE));
        assert!(reload.github_catalog_dialog.borrow().is_some());
        assert!(!center.back.is_sensitive());
        window.set_visible(false);
    }

    fn button_row_label(button: &gtk::Button) -> String {
        fn walk(widget: &gtk::Widget) -> Option<String> {
            if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                return Some(label.text().to_string());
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
        walk(button.upcast_ref()).unwrap_or_default()
    }

    fn present_archive_card_fixture(page: &gtk::Widget) -> crate::test_support::TestWindow {
        let window = gtk::Window::new();
        window.set_default_size(299, 700);
        window.set_child(Some(page));
        let window = crate::test_support::TestWindow::adopt(window);
        window.present();
        window
    }

    #[gtk::test]
    fn archive_card_window_closes_after_panic() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let center = build_archive_center();
        let page = archive_card_page(&center);
        page.unparent();
        let retained = std::cell::RefCell::new(None);
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let window = present_archive_card_fixture(page.upcast_ref());
            retained.replace(Some(window.clone()));
            panic!("simulate a failing assertion");
        }));
        assert!(result.is_err());
        let window = retained.into_inner().expect("fixture window");
        let visible = window.is_visible();
        if visible {
            window.destroy();
        }
        assert!(!visible, "archive fixture window survives a panic");
    }

    #[gtk::test]
    fn archive_menu_order_colour_logo_and_popover_closes() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let center = build_archive_center();
        assert_eq!(center.logo.icon_name().as_deref(), Some(APP_ICON));
        assert_eq!(
            center.logo.icon_name().as_deref(),
            Some(crate::identity::APP_ID)
        );
        assert!(!APP_ICON.ends_with("-symbolic"));
        let menu = archive_overflow(&center);
        assert_eq!(menu.tooltip_text().as_deref(), Some("More archive actions"));
        let popover = menu.popover().expect("popover");
        let rows = popover.child().expect("rows");
        let mut labels = Vec::new();
        let mut saw_separator = false;
        let mut buttons = Vec::new();
        let mut child = rows.first_child();
        while let Some(node) = child {
            if node.downcast_ref::<gtk::Separator>().is_some() {
                assert_eq!(
                    labels,
                    vec!["Export…".to_string(), "Show in Files".to_string()]
                );
                saw_separator = true;
            }
            if let Some(button) = node.downcast_ref::<gtk::Button>() {
                labels.push(button_row_label(button));
                if saw_separator {
                    assert!(button.has_css_class("destructive-action"));
                } else {
                    assert!(!button.has_css_class("destructive-action"));
                }
                buttons.push(button.clone());
            }
            child = node.next_sibling();
        }
        assert!(saw_separator);
        assert_eq!(
            labels,
            vec![
                "Export…".to_string(),
                "Show in Files".to_string(),
                "Delete Archive…".to_string()
            ]
        );
        let delete = buttons.last().expect("delete");
        assert!(delete.has_css_class("destructive-action"));
        assert_eq!(
            delete.tooltip_text().as_deref(),
            Some("Move this zip to the trash")
        );
        let page = archive_card_page(&center);
        // The card is already in the catalog preview. Lift it out so the window can show it.
        page.unparent();
        let window = present_archive_card_fixture(page.upcast_ref());
        crate::test_support::pump_until("archive card is mapped", || page.is_mapped());
        for button in &buttons {
            menu.popup();
            let open = popover.clone();
            crate::test_support::pump_until("archive menu is open", || open.is_visible());
            button.emit_clicked();
            let closed = popover.clone();
            crate::test_support::pump_until("archive menu item closes the popover", || {
                !closed.is_visible()
            });
        }
        drop(window);
    }

    fn between<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
        let at = src.find(start).unwrap_or_else(|| panic!("missing {start}"));
        let rest = &src[at..];
        let stop = rest.find(end).unwrap_or_else(|| panic!("missing {end}"));
        &rest[..stop]
    }
}
