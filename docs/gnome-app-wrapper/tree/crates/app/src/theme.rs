//! Color scheme: GNOME Text Editor `style-variant` + hamburger theme selector.
//!
//! Extracted from markdown-editor crates/md-app/src/theme.rs.

use adw::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::settings::{self, KEY_STYLE_VARIANT};

const THEME_CSS: &str = include_str!("../../../data/theme-selector.css");

/// Bind `style-variant` to `AdwStyleManager:color-scheme` (Text Editor mapping).
pub fn install(settings: Option<&gio::Settings>) {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(THEME_CSS);
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
    apply_variant(&settings::style_variant(settings));
    if let Some(settings) = settings.cloned() {
        settings.connect_changed(Some(KEY_STYLE_VARIANT), move |settings, _| {
            apply_variant(&settings.string(KEY_STYLE_VARIANT));
        });
    }
}

/// System / Light / Dark check buttons for the primary-menu `theme` slot.
#[must_use]
pub fn selector() -> gtk::Box {
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    box_.add_css_class("themeselector");
    box_.set_hexpand(true);

    let light = style_check("light", "Light Style", "light");
    let follow = style_check("follow", "Follow System Style", "follow");
    follow.set_group(Some(&light));
    let dark = style_check("dark", "Dark Style", "dark");
    dark.set_group(Some(&light));

    let manager = adw::StyleManager::default();
    follow.set_visible(manager.system_supports_color_schemes());
    manager.connect_system_supports_color_schemes_notify(glib::clone!(
        #[weak]
        follow,
        move |manager| follow.set_visible(manager.system_supports_color_schemes())
    ));
    sync_selector_dark(&box_, manager.is_dark());
    manager.connect_dark_notify(glib::clone!(
        #[weak]
        box_,
        move |manager| sync_selector_dark(&box_, manager.is_dark())
    ));

    box_.append(&follow);
    box_.append(&light);
    box_.append(&dark);
    box_
}

pub fn color_scheme_for_variant(variant: &str) -> adw::ColorScheme {
    match variant {
        "follow" => adw::ColorScheme::Default,
        "dark" => adw::ColorScheme::ForceDark,
        _ => adw::ColorScheme::ForceLight,
    }
}

fn apply_variant(variant: &str) {
    adw::StyleManager::default().set_color_scheme(color_scheme_for_variant(variant));
}

fn style_check(variant: &str, tooltip: &str, css: &str) -> gtk::CheckButton {
    let check = gtk::CheckButton::builder()
        .hexpand(true)
        .halign(gtk::Align::Center)
        .focus_on_click(false)
        .tooltip_text(tooltip)
        .action_name("settings.style-variant")
        .build();
    check.set_action_target_value(Some(&variant.to_variant()));
    check.add_css_class("theme-selector");
    check.add_css_class(css);
    check
}

fn sync_selector_dark(box_: &gtk::Box, dark: bool) {
    if dark {
        box_.add_css_class("dark");
    } else {
        box_.remove_css_class("dark");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn follow_maps_to_default_like_text_editor() {
        assert!(matches!(
            color_scheme_for_variant("follow"),
            adw::ColorScheme::Default
        ));
        assert!(matches!(
            color_scheme_for_variant("dark"),
            adw::ColorScheme::ForceDark
        ));
        assert!(matches!(
            color_scheme_for_variant("light"),
            adw::ColorScheme::ForceLight
        ));
        assert!(matches!(
            color_scheme_for_variant("unknown"),
            adw::ColorScheme::ForceLight
        ));
    }
}
