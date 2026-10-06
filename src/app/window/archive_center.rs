//! Archived Repositories page inside GitHub Center.
//!
//! The footer row lives in its own list, not the GitHub list. The page shows
//! a logo, read-only About, and file stats. It does not write the zip.

use std::path::Path;

use adw::prelude::*;

use crate::library::{archives, identity_cache};

pub(crate) const ARCHIVE_PAGE: &str = "archives";
pub(crate) const GITHUB_PAGE: &str = "github";
pub(crate) const ARCHIVE_ROW_TITLE: &str = "Archived Repositories";

/// Catalog dialog size. Same 800×480 budget as GitHub Center.
#[cfg(test)]
#[must_use]
pub fn archive_dialog_size() -> (i32, i32) {
    (800, 480)
}

/// Footer subtitle. `N archives`, including zero and one.
#[must_use]
pub fn archive_count_subtitle(count: usize) -> String {
    format!("{count} archives")
}

/// True when Down on the last GitHub row should move to the archives footer.
#[must_use]
pub fn footer_takes_down(selected_index: i32, row_count: i32, footer_selected: bool) -> bool {
    !footer_selected && row_count > 0 && selected_index + 1 == row_count
}

/// True when Up on the footer should return to the GitHub list.
#[must_use]
pub fn footer_takes_up(footer_selected: bool) -> bool {
    footer_selected
}

#[derive(Clone)]
pub(crate) struct ArchiveCenter {
    pub(crate) page: gtk::Box,
    pub(crate) list: gtk::ListBox,
    pub(crate) logo: gtk::Image,
    pub(crate) about: gtk::Label,
    pub(crate) stats: gtk::Label,
    pub(crate) back: gtk::Button,
    pub(crate) sign_in: gtk::Button,
    pub(crate) restore: gtk::Button,
    pub(crate) export_zip: gtk::Button,
    pub(crate) show_files: gtk::Button,
    pub(crate) delete_zip: gtk::Button,
}

pub(crate) fn build_archive_center() -> ArchiveCenter {
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list"])
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .min_content_height(240)
        .child(&list)
        .build();
    let logo = gtk::Image::from_icon_name("folder-symbolic");
    logo.set_pixel_size(64);
    let about = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .selectable(true)
        .label("Select an archive.")
        .build();
    let stats = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .label("")
        .build();
    let preview = gtk::Box::new(gtk::Orientation::Vertical, 12);
    preview.set_margin_top(12);
    preview.set_margin_end(12);
    preview.set_size_request(280, -1);
    let restore = gtk::Button::with_label("Restore");
    let export_zip = gtk::Button::with_label("Export…");
    let show_files = gtk::Button::with_label("Show in Files");
    let delete_zip = gtk::Button::with_label("Delete Archive…");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.append(&restore);
    actions.append(&export_zip);
    actions.append(&show_files);
    actions.append(&delete_zip);
    preview.append(&logo);
    preview.append(&about);
    preview.append(&stats);
    preview.append(&actions);
    let split = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    split.append(&scroll);
    split.append(&gtk::Separator::new(gtk::Orientation::Vertical));
    split.append(&preview);
    let page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    page.append(&split);
    let back = gtk::Button::builder()
        .icon_name("go-previous-symbolic")
        .tooltip_text("GitHub Center")
        .css_classes(["flat"])
        .build();
    let sign_in = gtk::Button::builder()
        .label("Sign in")
        .css_classes(["suggested-action"])
        .build();
    ArchiveCenter {
        page,
        list,
        logo,
        about,
        stats,
        back,
        sign_in,
        restore,
        export_zip,
        show_files,
        delete_zip,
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

pub(crate) fn fill_archive_list(list: &gtk::ListBox, projects: Option<&Path>) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    let Some(projects) = projects else {
        return;
    };
    for zip in archives::list_archive_zips(projects) {
        let title = zip
            .file_stem()
            .and_then(|name| name.to_str())
            .unwrap_or("archive");
        let row = adw::ActionRow::builder()
            .title(title)
            .activatable(true)
            .build();
        row.set_widget_name(&zip.to_string_lossy());
        list.append(&row);
    }
}

pub(crate) fn show_archive_identity(center: &ArchiveCenter, zip: &Path, cache_root: &Path) {
    match identity_cache::load_identity(zip, cache_root) {
        Ok(identity) => {
            let about = if identity.description.is_empty() {
                "No About text.".to_string()
            } else {
                identity.description
            };
            center.about.set_label(&about);
            let bytes = fs_len(zip);
            center.stats.set_label(&format!("{bytes} bytes"));
            if identity.icon_svg.is_some() {
                center.logo.set_icon_name(Some("emblem-ok-symbolic"));
            } else {
                center.logo.set_icon_name(Some("folder-symbolic"));
            }
        }
        Err(_) => {
            center.about.set_label("Could not read this archive.");
            center.stats.set_label("");
            center.logo.set_icon_name(Some("dialog-warning-symbolic"));
        }
    }
}

fn fs_len(path: &Path) -> u64 {
    std::fs::metadata(path).map(|meta| meta.len()).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn archive_dialog_uses_the_800_by_480_budget() {
        assert_eq!(archive_dialog_size(), (800, 480));
    }

    #[test]
    fn footer_subtitle_counts_archives() {
        assert_eq!(archive_count_subtitle(0), "0 archives");
        assert_eq!(archive_count_subtitle(2), "2 archives");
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
