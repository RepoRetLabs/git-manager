//! Archived Repositories page inside Repository Center.
//!
//! The footer row lives in its own list, not the GitHub list. The page shows
//! a logo, a read-only About snapshot, and file stats. It does not write the zip.

use std::path::Path;
use std::time::SystemTime;

use adw::prelude::*;
use gtk::glib;

use super::library_picker::{
    catalog_list_icon, catalog_list_port, catalog_preview_port, catalog_split_row,
    repo_icon_logo_button, repo_icon_logo_row, GITHUB_CATALOG_ABOUT_MIN_HEIGHT,
    GITHUB_CATALOG_DIALOG_WIDTH, GITHUB_CATALOG_PREVIEW_WIDTH,
};
#[cfg(test)]
use super::library_picker::{GITHUB_CATALOG_DIALOG_HEIGHT, GITHUB_CATALOG_SPLIT_WIDTH};
use crate::github;
use crate::identity::APP_ICON_SYMBOLIC;
use crate::library::{self, archives, identity_cache};

pub(crate) const ARCHIVE_PAGE: &str = "archives";
pub(crate) const GITHUB_PAGE: &str = "github";
pub(crate) const ARCHIVE_ROW_TITLE: &str = github::GITHUB_CATALOG_ARCHIVES_FOOTER;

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

/// True when Down on the last GitHub row should move to the archives footer.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn footer_takes_down(selected_index: i32, row_count: i32, footer_selected: bool) -> bool {
    !footer_selected && row_count > 0 && selected_index + 1 == row_count
}

/// True when Up on the footer should return to the GitHub list.
#[must_use]
#[cfg_attr(not(test), allow(dead_code))]
pub fn footer_takes_up(footer_selected: bool) -> bool {
    footer_selected
}

#[derive(Clone)]
pub(crate) struct ArchiveCenter {
    pub(crate) page: gtk::Box,
    pub(crate) list: gtk::ListBox,
    pub(crate) empty: gtk::Label,
    pub(crate) logo: gtk::Image,
    pub(crate) title: gtk::Label,
    pub(crate) subtitle: gtk::Label,
    /// Read-only About snapshot. Not the GitHub About editor.
    pub(crate) about: gtk::TextView,
    pub(crate) stats: gtk::Label,
    pub(crate) back: gtk::Button,
    pub(crate) sign_in: gtk::Button,
    pub(crate) restore: gtk::Button,
    pub(crate) export_zip: gtk::Button,
    pub(crate) show_files: gtk::Button,
    pub(crate) delete_zip: gtk::Button,
    pub(crate) heading: adw::WindowTitle,
    /// Passive freshness icon beside the date and size. Not a button.
    pub(crate) freshness: super::archive_freshness::PassiveArchiveMark,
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
    let logo = gtk::Image::from_icon_name(APP_ICON_SYMBOLIC);
    logo.set_pixel_size(super::repo_card::REPO_CARD_LOGO_PX);
    logo.add_css_class("change-github-account-logo");
    logo.add_css_class("repo-card-logo");
    logo.set_halign(gtk::Align::Center);
    let logo_button = repo_icon_logo_button(&logo);
    logo_button.set_action_name(None::<&str>);
    logo_button.set_tooltip_text(None);
    logo_button.update_property(&[gtk::accessible::Property::Label("Archive icon")]);
    let title = gtk::Label::builder()
        .label("Select an archive.")
        .halign(gtk::Align::Center)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let subtitle = gtk::Label::builder()
        .label("")
        .halign(gtk::Align::Center)
        .hexpand(false)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    let about = archive_about_snapshot();
    let stats = gtk::Label::builder()
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .css_classes(["dim-label"])
        .label("")
        .build();
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 12);
    preview.set_hexpand(false);
    preview.set_vexpand(true);
    preview.set_size_request(GITHUB_CATALOG_PREVIEW_WIDTH, -1);
    preview.set_width_request(GITHUB_CATALOG_PREVIEW_WIDTH);
    let restore = archive_action_button(
        "Restore",
        "Unpack this archive into the projects folder",
        true,
    );
    let export_zip = archive_action_button("Export…", "Save a copy of this zip", false);
    let show_files =
        archive_action_button("Show in Files", "Show this zip in your file manager", false);
    let delete_zip = archive_delete_button();
    let actions = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    actions.append(&archive_action_row(&restore));
    actions.append(&archive_action_row(&export_zip));
    actions.append(&archive_action_row(&show_files));
    let freshness = super::archive_freshness::passive_archive_mark();
    let subtitle_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    subtitle_row.set_halign(gtk::Align::Center);
    subtitle_row.set_hexpand(true);
    subtitle_row.append(&subtitle);
    subtitle_row.append(&freshness.root);
    let overflow = archive_overflow_menu(&delete_zip);
    preview.append(&repo_icon_logo_row(&logo_button, &overflow));
    preview.append(&title);
    preview.append(&subtitle_row);
    preview.append(&about_frame_box(&about));
    preview.append(&stats);
    preview.append(&actions);
    let preview_port = catalog_preview_port(&preview);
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
    ArchiveCenter {
        page,
        list,
        empty,
        logo,
        title,
        subtitle,
        about,
        stats,
        back,
        sign_in,
        restore,
        export_zip,
        show_files,
        delete_zip,
        heading,
        freshness,
    }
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

fn archive_action_row(button: &gtk::Button) -> gtk::ListBoxRow {
    gtk::ListBoxRow::builder()
        .selectable(false)
        .activatable(false)
        .child(button)
        .build()
}

fn archive_delete_button() -> gtk::Button {
    let icon = gtk::Image::from_icon_name("user-trash-symbolic");
    icon.set_pixel_size(16);
    let text = gtk::Label::builder()
        .label("Delete Archive…")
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
        .css_classes(["flat", "destructive-action"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Delete Archive…")]);
    button
}

/// **⋯** with Delete only. This is not the open-repository overflow.
fn archive_overflow_menu(delete: &gtk::Button) -> gtk::MenuButton {
    let rows = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(0)
        .margin_top(6)
        .margin_bottom(6)
        .margin_start(6)
        .margin_end(6)
        .build();
    let popover = gtk::Popover::builder().has_arrow(true).child(&rows).build();
    rows.append(delete);
    let popover_close = popover.clone();
    delete.connect_clicked(move |_| {
        popover_close.popdown();
    });
    let button = gtk::MenuButton::builder()
        .icon_name("view-more-symbolic")
        .popover(&popover)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::Center)
        .tooltip_text("More archive actions, such as Delete Archive")
        .css_classes(["flat", "repo-icon-overflow"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(
        "More archive actions, such as Delete Archive",
    )]);
    button
}

/// Read-only About at the GitHub catalog frame height. No edit control.
fn archive_about_snapshot() -> gtk::TextView {
    gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .editable(false)
        .cursor_visible(false)
        .hexpand(true)
        .vexpand(false)
        .height_request(GITHUB_CATALOG_ABOUT_MIN_HEIGHT)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(6)
        .right_margin(6)
        .css_classes([
            "change-github-about",
            "change-github-about-edit-view",
            "dim-label",
        ])
        .build()
}

fn about_frame_box(view: &gtk::TextView) -> gtk::Box {
    view.buffer().set_text("Select an archive.");
    view.update_property(&[gtk::accessible::Property::Label("About")]);
    let heading = gtk::Label::builder()
        .label("About")
        .halign(gtk::Align::Start)
        .hexpand(true)
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(false)
        .min_content_height(GITHUB_CATALOG_ABOUT_MIN_HEIGHT)
        .max_content_height(GITHUB_CATALOG_ABOUT_MIN_HEIGHT)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .can_focus(false)
        .css_classes([
            "card",
            "change-github-about-frame",
            "change-github-about-box",
        ])
        .child(view)
        .build();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_halign(gtk::Align::Fill);
    root.set_hexpand(true);
    root.append(&heading);
    root.append(&frame);
    root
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
    for zip in zips {
        let title = zip
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("archive");
        let row = adw::ActionRow::builder()
            .title(title)
            .subtitle(zip_subtitle(&zip))
            .title_lines(1)
            .activatable(true)
            .build();
        let icon = catalog_list_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC));
        icon.add_css_class("library-archive-mark");
        row.add_prefix(&icon);
        if let Some(stem) = zip.file_stem() {
            if library::is_worktree_dir(&projects.join(stem)) {
                row.add_suffix(&archive_on_device_suffix());
            }
        }
        row.set_widget_name(&zip.to_string_lossy());
        center.list.append(&row);
    }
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

pub(crate) fn show_archive_identity(center: &ArchiveCenter, zip: &Path, cache_root: &Path) {
    let stem = zip
        .file_stem()
        .and_then(|name| name.to_str())
        .unwrap_or("archive");
    center.subtitle.set_label(&zip_subtitle(zip));
    match identity_cache::load_identity(zip, cache_root) {
        Ok(identity) => {
            let title = if identity.name.trim().is_empty() {
                stem.to_string()
            } else {
                identity.name
            };
            center.title.set_label(&title);
            let about = if identity.description.is_empty() {
                "No About text.".to_string()
            } else {
                identity.description
            };
            set_archive_about(&center.about, &about);
            center.stats.set_label(&glib::format_size(fs_len(zip)));
            paint_archive_logo(&center.logo, identity.icon_svg.as_deref());
        }
        Err(_) => {
            center.title.set_label(stem);
            set_archive_about(&center.about, "Could not read this archive.");
            center.stats.set_label("");
            center
                .logo
                .set_paintable(Option::<&gtk::gdk::Paintable>::None);
            center.logo.set_icon_name(Some("dialog-warning-symbolic"));
        }
    }
}

fn fs_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

fn paint_archive_logo(logo: &gtk::Image, svg: Option<&str>) {
    logo.set_pixel_size(super::repo_card::REPO_CARD_LOGO_PX);
    if let Some(texture) = svg
        .filter(|text| !text.is_empty())
        .and_then(|text| crate::preview::paint::catalog_svg_texture(text.as_bytes()))
    {
        logo.set_paintable(Some(&texture));
        return;
    }
    logo.set_paintable(Option::<&gtk::gdk::Paintable>::None);
    logo.set_icon_name(Some(APP_ICON_SYMBOLIC));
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
        assert!(body.contains("GITHUB_CATALOG_PREVIEW_WIDTH"));
        assert!(body.contains("GITHUB_CATALOG_ABOUT_MIN_HEIGHT"));
        assert_eq!(GITHUB_CATALOG_PREVIEW_WIDTH, 300);
        assert_eq!(GITHUB_CATALOG_DIALOG_WIDTH, 560);
        assert!(body.contains("catalog_preview_port"));
        assert!(body.contains("catalog_list_port"));
        assert!(body.contains("preview.set_hexpand(false)"));
        assert!(body.contains("page.set_hexpand(false)"));
        assert!(!body.contains("preview.set_hexpand(true)"));
        assert!(!body.contains("page.set_hexpand(true)"));
        assert!(body.contains("list_col.set_hexpand(false)"));
        assert!(body.contains("list_col.set_width_request(GITHUB_CATALOG_DIALOG_WIDTH)"));
        assert!(body.contains("repo_icon_logo_row"));
        assert!(body.contains("repo-icon-overflow"));
        assert!(body.contains("change-github-about-frame"));
        assert!(body.contains("\"suggested-action\""));
        assert!(body.contains("destructive-action"));
        assert!(body.contains("Delete Archive…"));
        assert!(!body.contains("actions.append(&delete_zip)"));
        assert!(!body.contains("build_github_about_editor"));
        assert!(body.contains(".editable(false)"));
        assert!(!body.contains("set_margin_end"));
        assert!(body.contains(".title_lines(1)"));
        assert!(body.contains(".subtitle("));
        assert!(body.contains("css_classes([\"dim-label\"])"));
        assert!(body.contains("format_size"));
        assert!(body.contains("APP_ICON_SYMBOLIC"));
        assert!(body.contains("catalog_svg_texture"));
        assert!(body.contains("dialog-warning-symbolic"));
        assert!(body.contains("GITHUB_CATALOG_ON_DEVICE"));
        assert!(!body.contains("emblem-ok-symbolic"));
        assert!(!body.contains("folder-symbolic"));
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

    #[test]
    fn down_from_the_last_row_reaches_the_footer() {
        assert!(footer_takes_down(2, 3, false));
        assert!(!footer_takes_down(0, 3, false));
        assert!(!footer_takes_down(2, 3, true));
        assert!(footer_takes_up(true));
        assert!(!footer_takes_up(false));
    }
}
