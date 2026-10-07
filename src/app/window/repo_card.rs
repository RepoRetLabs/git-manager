//! Shared repository card for Repository Center and Repository Management.
//!
//! Field order is the title, the kind or status, the archive line, About,
//! then the actions. The logo sits above the title. Name, Owner, and Private
//! are not on this card.

use adw::prelude::*;
use gtk::prelude::{IsA, WidgetExt};

use super::archive_freshness;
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
    pub archive: gtk::Label,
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
        .halign(gtk::Align::Center)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    kind.update_property(&[gtk::accessible::Property::Label("Repository kind")]);
    let archive = archive_freshness::preview_badge();
    archive.set_hexpand(true);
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
    root.append(&kind);
    root.append(&archive);
    root.append(about);
    root.append(&actions);
    RepoCard {
        root,
        title,
        kind,
        archive,
        actions,
        logo,
        logo_button,
        icon_menu,
        overflow,
    }
}
