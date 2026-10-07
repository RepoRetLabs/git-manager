//! Shared repository card for Repository Center and Repository Management.
//!
//! Field order is the logo, the title, the kind row, About, then the actions.
//! The kind row is a 24px spacer, the kind label, and a 24px archive-icon slot.
//! Name, Owner, and Private are not on this card.

use adw::prelude::*;
use gtk::glib::prelude::ObjectExt;
use gtk::prelude::{IsA, WidgetExt};

use super::archive_freshness::{self, ARCHIVE_ICON_SLOT_PX};
use super::library_picker::{
    repo_icon_logo_button, repo_icon_logo_row, repo_icon_overflow, RepoIconMenu,
};
use crate::identity::APP_ICON_SYMBOLIC;

/// Widgets both doors share. Each door fills [`Self::actions`].
#[derive(Clone)]
pub(crate) struct RepoCard {
    pub root: gtk::Box,
    pub title: gtk::Label,
    pub kind: gtk::Label,
    /// Flank opposite the icon. Unit tests check that it stays allocated.
    #[allow(dead_code)]
    pub archive_spacer: gtk::Box,
    pub archive: archive_freshness::ArchiveStateButton,
    pub actions: gtk::Box,
    pub logo: gtk::Image,
    pub logo_button: gtk::Button,
    pub icon_menu: gtk::MenuButton,
    pub overflow: RepoIconMenu,
}

/// One card. `about` is the About block (`build_github_about_editor` root).
pub(crate) fn build_repo_card(about: &impl IsA<gtk::Widget>) -> RepoCard {
    let logo = gtk::Image::from_icon_name(APP_ICON_SYMBOLIC);
    logo.set_pixel_size(crate::worktree::data::REPO_ICON_CATALOG_PX as i32);
    logo.add_css_class("change-github-account-logo");
    logo.set_halign(gtk::Align::Center);
    logo.update_property(&[gtk::accessible::Property::Label("Git Manager")]);
    let logo_button = repo_icon_logo_button(&logo);
    let overflow = repo_icon_overflow();
    let icon_menu = overflow.menu.clone();
    let title = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    title.update_property(&[gtk::accessible::Property::Label("Repository")]);
    let kind = gtk::Label::builder()
        .halign(gtk::Align::Fill)
        .hexpand(true)
        .xalign(0.5)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    kind.update_property(&[gtk::accessible::Property::Label("Repository kind")]);
    let archive_spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    archive_spacer.set_size_request(ARCHIVE_ICON_SLOT_PX, ARCHIVE_ICON_SLOT_PX);
    archive_spacer.set_hexpand(false);
    let archive = archive_freshness::archive_state_button();
    let kind_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    kind_row.set_hexpand(true);
    kind_row.append(&archive_spacer);
    kind_row.append(&kind);
    kind_row.append(&archive.slot);
    bind_archive_slot(&kind, &archive_spacer, &archive.slot);
    let actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
    actions.set_halign(gtk::Align::Fill);
    actions.set_hexpand(true);
    actions.set_valign(gtk::Align::Start);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_halign(gtk::Align::Fill);
    root.set_hexpand(true);
    root.add_css_class("repo-card");
    root.append(&repo_icon_logo_row(&logo_button, &icon_menu));
    root.append(&title);
    root.append(&kind_row);
    root.append(about);
    root.append(&actions);
    RepoCard {
        root,
        title,
        kind,
        archive_spacer,
        archive,
        actions,
        logo,
        logo_button,
        icon_menu,
        overflow,
    }
}

/// The spacer and the icon slot hide together only when the kind text is empty.
fn bind_archive_slot(kind: &gtk::Label, spacer: &gtk::Box, slot: &gtk::Overlay) {
    let spacer_label = spacer.clone();
    let slot_label = slot.clone();
    kind.connect_notify_local(Some("label"), move |kind, _| {
        sync_archive_slot(kind, &spacer_label, &slot_label);
    });
    let spacer_visible = spacer.clone();
    let slot_visible = slot.clone();
    kind.connect_notify_local(Some("visible"), move |kind, _| {
        sync_archive_slot(kind, &spacer_visible, &slot_visible);
    });
    sync_archive_slot(kind, spacer, slot);
}

fn sync_archive_slot(kind: &gtk::Label, spacer: &gtk::Box, slot: &gtk::Overlay) {
    let show = kind.is_visible() && !kind.text().is_empty();
    spacer.set_visible(show);
    slot.set_visible(show);
}
