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

/// GtkSourceView 5 GResource schemes. Default (unset) is a light classic palette.
#[must_use]
pub fn sourceview_scheme_id(dark: bool) -> &'static str {
    if dark {
        "Adwaita-dark"
    } else {
        "Adwaita"
    }
}

/// GNOME Console (kgx) Adwaita 16-color palette. Shared for light and dark;
/// only foreground and background swap with [`vte_fg_bg`].
pub const VTE_PALETTE: [&str; 16] = [
    "#1e1e1e", "#c01c28", "#26a269", "#a2734c", "#12488b", "#a347ba", "#2aa1b3", "#cfcfcf",
    "#5d5d5d", "#f66151", "#33d17a", "#e9ad0c", "#2a7bde", "#c061cb", "#33c7de", "#f6f5f4",
];

/// VTE default text and cell background (Adwaita text-view colors).
#[must_use]
pub fn vte_fg_bg(dark: bool) -> (&'static str, &'static str) {
    if dark {
        (VTE_PALETTE[7], VTE_PALETTE[0])
    } else {
        ("#000000", VTE_PALETTE[15])
    }
}

/// Match the preview buffer to [`adw::StyleManager::is_dark`] (follow / light / dark).
pub fn apply_sourceview_scheme(buffer: &sourceview5::Buffer) {
    use sourceview5::prelude::BufferExt;
    let id = sourceview_scheme_id(adw::StyleManager::default().is_dark());
    let scheme = sourceview5::StyleSchemeManager::default().scheme(id);
    buffer.set_style_scheme(scheme.as_ref());
}

/// Apply now and again when the libadwaita dark flag changes.
pub fn bind_sourceview_scheme(buffer: &sourceview5::Buffer) {
    apply_sourceview_scheme(buffer);
    adw::StyleManager::default().connect_dark_notify(glib::clone!(
        #[weak]
        buffer,
        move |_| apply_sourceview_scheme(&buffer)
    ));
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

    #[test]
    fn sourceview_scheme_matches_adwaita_light_and_dark() {
        assert_eq!(sourceview_scheme_id(false), "Adwaita");
        assert_eq!(sourceview_scheme_id(true), "Adwaita-dark");
    }

    #[test]
    fn vte_palette_is_sixteen_adwaita_colors() {
        assert_eq!(VTE_PALETTE.len(), 16);
        assert_eq!(VTE_PALETTE[0], "#1e1e1e");
        assert_eq!(VTE_PALETTE[15], "#f6f5f4");
    }

    #[test]
    fn vte_fg_bg_follows_adwaita_text_view() {
        assert_eq!(vte_fg_bg(false), ("#000000", "#f6f5f4"));
        assert_eq!(vte_fg_bg(true), ("#cfcfcf", "#1e1e1e"));
    }
}
