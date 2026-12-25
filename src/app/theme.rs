//! Color scheme: GNOME Text Editor `style-variant` + hamburger theme selector.
//!
//! Extracted from markdown-editor crates/md-app/src/theme.rs.

use adw::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::settings::{self, KEY_STYLE_VARIANT};

pub(crate) const THEME_CSS: &str = include_str!("../../data/theme-selector.css");

/// Icon theme that holds this repo's SVGs. It inherits Adwaita.
pub const VENDORED_ICON_THEME: &str = "git-manager";

/// Icon directories implied by an executable path.
/// Linux prefix, a `share/icons` folder beside the executable, and a macOS bundle.
#[must_use]
pub fn vendored_icon_dirs_for(exe: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let Some(dir) = exe.parent() else {
        return out;
    };
    if let Some(prefix) = dir.parent() {
        out.push(prefix.join("share").join("icons"));
        out.push(prefix.join("Resources").join("share").join("icons"));
    }
    out.push(dir.join("share").join("icons"));
    out
}

/// Directories GTK searches for vendored hicolor icons.
/// Debug builds also search this crate's `data/icons`. Release builds do not.
#[must_use]
fn icon_dirs_beside_exe() -> Vec<std::path::PathBuf> {
    std::env::current_exe()
        .ok()
        .map(|exe| vendored_icon_dirs_for(&exe))
        .unwrap_or_default()
}

pub fn vendored_icon_dirs() -> Vec<std::path::PathBuf> {
    #[cfg(debug_assertions)]
    {
        let mut out = icon_dirs_beside_exe();
        out.push(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("build")
                .join("share")
                .join("icons"),
        );
        out.push(
            std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("data")
                .join("icons"),
        );
        out
    }
    #[cfg(not(debug_assertions))]
    icon_dirs_beside_exe()
}

/// Register vendored icons on the display theme. Dev and installed layouts both apply.
pub fn install_icons() {
    let Some(display) = gtk::gdk::Display::default() else {
        return;
    };
    let theme = gtk::IconTheme::for_display(&display);
    let mut use_vendored = false;
    for path in vendored_icon_dirs() {
        if path.is_dir() {
            theme.add_search_path(&path);
        }
        if path.join(VENDORED_ICON_THEME).join("index.theme").is_file() {
            use_vendored = true;
        }
    }
    if use_vendored {
        // The display icon theme rejects set_theme_name. The process-local
        // GTK setting is what that theme follows, and it does not write
        // the desktop icon-theme setting.
        if let Some(settings) = gtk::Settings::default() {
            settings.set_gtk_icon_theme_name(Some(VENDORED_ICON_THEME));
        }
    }
}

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
        if settings::key_ready(&settings, KEY_STYLE_VARIANT) {
            settings.connect_changed(Some(KEY_STYLE_VARIANT), move |settings, _| {
                apply_variant(&settings::style_variant(Some(settings)));
            });
        }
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

/// GtkSourceView 5 schemes. Adwaita has no `def:keyword`, so Rust `fn` / `let`
/// and the same base styles in other languages stay plain. These ids parent
/// Adwaita and add the missing styles.
#[must_use]
pub fn sourceview_scheme_id(dark: bool) -> &'static str {
    if dark {
        "git-manager-dark"
    } else {
        "git-manager"
    }
}

/// Parent ids kept so a missing install can fall back. Adwaita itself has no keyword color.
#[must_use]
pub fn sourceview_parent_scheme_id(dark: bool) -> &'static str {
    if dark {
        "Adwaita-dark"
    } else {
        "Adwaita"
    }
}

/// Ptyxis GNOME palette (Debian 13 default terminal), light profile.
pub const VTE_PALETTE_LIGHT: [&str; 16] = [
    "#1d1d20", "#c01c28", "#26a269", "#a2734c", "#12488b", "#a347ba", "#2aa1b3", "#cfcfcf",
    "#5d5d5d", "#f66151", "#33d17a", "#e9ad0c", "#2a7bde", "#c061cb", "#33c7de", "#ffffff",
];

/// Ptyxis GNOME palette (Debian 13 default terminal), dark profile.
pub const VTE_PALETTE_DARK: [&str; 16] = [
    "#241f31", "#c01c28", "#2ec27e", "#f5c211", "#1e78e4", "#9841bb", "#0ab9dc", "#c0bfbc",
    "#5e5c64", "#ed333b", "#57e389", "#f8e45c", "#51a1ff", "#c061cb", "#4fd2fd", "#f6f5f4",
];

/// 16-color palette for the current style.
#[must_use]
pub fn vte_palette(dark: bool) -> [&'static str; 16] {
    if dark {
        VTE_PALETTE_DARK
    } else {
        VTE_PALETTE_LIGHT
    }
}

/// VTE default text and cell background (Ptyxis GNOME).
#[must_use]
pub fn vte_fg_bg(dark: bool) -> (&'static str, &'static str) {
    if dark {
        ("#ffffff", "#1c1c1f")
    } else {
        ("#1d1d20", "#ffffff")
    }
}

/// Default cursor (matches Ptyxis GNOME foreground).
#[must_use]
pub fn vte_cursor(dark: bool) -> &'static str {
    vte_fg_bg(dark).0
}

/// Bold default foreground: same as fg in light; bright white in dark.
#[must_use]
pub fn vte_bold(dark: bool) -> &'static str {
    if dark {
        VTE_PALETTE_DARK[15]
    } else {
        vte_fg_bg(false).0
    }
}

/// `COLORFGBG` so TUI apps can pick a light or dark scheme (`fg;bg` indices).
#[must_use]
pub fn vte_colorfgbg(dark: bool) -> &'static str {
    if dark {
        "15;0"
    } else {
        "0;15"
    }
}

/// Match the preview buffer to [`adw::StyleManager::is_dark`] (follow / light / dark).
pub fn apply_sourceview_scheme(buffer: &sourceview5::Buffer) {
    use sourceview5::prelude::BufferExt;
    let dark = adw::StyleManager::default().is_dark();
    let mgr = sourceview5::StyleSchemeManager::default();
    let scheme = mgr
        .scheme(sourceview_scheme_id(dark))
        .or_else(|| mgr.scheme(sourceview_parent_scheme_id(dark)));
    buffer.set_style_scheme(scheme.as_ref());
}

fn install_sourceview_schemes() {
    use std::sync::OnceLock;
    static ONCE: OnceLock<()> = OnceLock::new();
    ONCE.get_or_init(|| {
        let Some(dir) = sourceview_scheme_dir() else {
            return;
        };
        let light = include_str!("../../data/sourceview/git-manager.xml");
        let dark = include_str!("../../data/sourceview/git-manager-dark.xml");
        if std::fs::create_dir_all(&dir).is_err() {
            return;
        }
        let _ = std::fs::write(dir.join("git-manager.xml"), light);
        let _ = std::fs::write(dir.join("git-manager-dark.xml"), dark);
        if let Some(path) = dir.to_str() {
            sourceview5::StyleSchemeManager::default().prepend_search_path(path);
        }
    });
}

fn sourceview_scheme_dir() -> Option<std::path::PathBuf> {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(std::path::PathBuf::from)
        .or_else(|| {
            std::env::var_os("HOME").map(|home| std::path::PathBuf::from(home).join(".cache"))
        })?;
    Some(
        base.join("git-manager")
            .join("gtksourceview-5")
            .join("styles"),
    )
}

/// Apply now and again when the libadwaita dark flag changes.
pub fn bind_sourceview_scheme(buffer: &sourceview5::Buffer) {
    install_sourceview_schemes();
    apply_sourceview_scheme(buffer);
    adw::StyleManager::default().connect_closure(
        "notify::dark",
        false,
        glib::closure_local!(
            #[watch]
            buffer,
            move |_: adw::StyleManager, _: glib::ParamSpec| apply_sourceview_scheme(buffer)
        ),
    );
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
    fn vendored_icon_dirs_cover_linux_windows_and_macos() {
        let linux = vendored_icon_dirs_for(std::path::Path::new("/usr/bin/git-mgr"));
        assert!(linux
            .iter()
            .any(|path| path == std::path::Path::new("/usr/share/icons")));
        assert!(linux
            .iter()
            .any(|path| path == std::path::Path::new("/usr/bin/share/icons")));

        let windows = vendored_icon_dirs_for(std::path::Path::new(
            "/Program Files/Git Manager/git-mgr.exe",
        ));
        assert!(windows.iter().any(|path| {
            path == std::path::Path::new("/Program Files/Git Manager/share/icons")
        }));

        let macos = vendored_icon_dirs_for(std::path::Path::new(
            "/Applications/Foo.app/Contents/MacOS/git-mgr",
        ));
        assert!(macos.iter().any(|path| {
            path == std::path::Path::new("/Applications/Foo.app/Contents/Resources/share/icons")
        }));
    }

    #[test]
    fn pdf_settings_gear_icon_is_installed_into_share_icons() {
        let icon = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data/icons/Adwaita/settings/applications-system-symbolic.svg");
        assert!(icon.is_file(), "{}", icon.display());
        let meson = include_str!("../../data/meson.build");
        assert!(
            meson.contains("git-manager' / 'scalable' / 'categories'"),
            "Windows and macOS bundles only search share/icons"
        );
    }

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
        assert_eq!(sourceview_scheme_id(false), "git-manager");
        assert_eq!(sourceview_scheme_id(true), "git-manager-dark");
        assert_eq!(sourceview_parent_scheme_id(false), "Adwaita");
        assert_eq!(sourceview_parent_scheme_id(true), "Adwaita-dark");
    }

    #[test]
    fn vte_palette_is_sixteen_gnome_colors() {
        assert_eq!(vte_palette(false).len(), 16);
        assert_eq!(vte_palette(true).len(), 16);
        assert_eq!(VTE_PALETTE_LIGHT[0], "#1d1d20");
        assert_eq!(VTE_PALETTE_LIGHT[15], "#ffffff");
        assert_eq!(VTE_PALETTE_DARK[0], "#241f31");
        assert_eq!(VTE_PALETTE_DARK[15], "#f6f5f4");
    }

    #[test]
    fn vte_fg_bg_follows_gnome_light_and_dark() {
        assert_eq!(vte_fg_bg(false), ("#1d1d20", "#ffffff"));
        assert_eq!(vte_fg_bg(true), ("#ffffff", "#1c1c1f"));
        assert_eq!(vte_cursor(false), "#1d1d20");
        assert_eq!(vte_cursor(true), "#ffffff");
        assert_eq!(vte_bold(false), "#1d1d20");
        assert_eq!(vte_bold(true), "#f6f5f4");
        assert_eq!(vte_colorfgbg(false), "0;15");
        assert_eq!(vte_colorfgbg(true), "15;0");
    }

    #[gtk::test]
    fn archive_close_icon_is_registered() {
        let status = std::process::Command::new("sh")
            .arg("src/build/link-dev-icons.sh")
            .status()
            .expect("link dev icons");
        assert!(status.success(), "link-dev-icons.sh failed");
        install_icons();
        let display = gtk::gdk::Display::default().expect("display");
        let theme = gtk::IconTheme::for_display(&display);
        assert!(theme.has_icon("io.github.gitmanager.archive-close-symbolic"));
        assert!(theme.has_icon("package-x-generic-symbolic"));
        assert!(theme.has_icon("software-update-available-symbolic"));
        assert!(theme.has_icon("object-select-symbolic"));
        assert!(theme.has_icon("document-send-symbolic"));
        assert!(theme.has_icon("document-print-symbolic"));
        assert!(theme.has_icon("view-list-bullet-round-symbolic"));
        assert!(theme.has_icon("view-list-checklist-symbolic"));
        assert!(theme.has_icon("list-drag-handle-symbolic"));
        assert!(
            theme.has_icon("format-text-group-symbolic"),
            "format-text-group-symbolic is not in the icon theme"
        );
        assert!(
            theme.has_icon("format-text-inlinecode-symbolic"),
            "format-text-inlinecode-symbolic is not in the icon theme"
        );
        assert!(
            theme.has_icon("format-text-codeblock-symbolic"),
            "format-text-codeblock-symbolic is not in the icon theme"
        );
        assert!(
            theme.has_icon("view-list-group-symbolic"),
            "view-list-group-symbolic is not in the icon theme"
        );
        for name in [
            "io.github.gitmanager.archive-close-symbolic",
            "package-x-generic-symbolic",
            "software-update-available-symbolic",
            "object-select-symbolic",
            "document-send-symbolic",
        ] {
            let icon = theme.lookup_icon(
                name,
                &[],
                16,
                1,
                gtk::TextDirection::Ltr,
                gtk::IconLookupFlags::empty(),
            );
            if let Some(file) = icon.file() {
                let texture = gtk::gdk::Texture::from_file(&file)
                    .unwrap_or_else(|err| panic!("{name} did not render: {err}"));
                assert!(texture.width() > 0, "{name} rendered empty");
            } else {
                assert!(icon.icon_name().is_some(), "{name} did not resolve");
            }
        }
    }

    #[gtk::test]
    fn vendored_theme_supplies_icons_the_system_theme_also_has() {
        let status = std::process::Command::new("sh")
            .arg("src/build/link-dev-icons.sh")
            .status()
            .expect("link dev icons");
        assert!(status.success(), "link-dev-icons.sh failed");
        install_icons();
        let display = gtk::gdk::Display::default().expect("display");
        let theme = gtk::IconTheme::for_display(&display);
        assert_eq!(theme.theme_name().as_str(), "git-manager");
        for name in [
            "document-open-recent-symbolic",
            "go-next-symbolic",
            "system-search-symbolic",
            "view-more-symbolic",
            "view-pin-symbolic",
            "window-close-symbolic",
            "edit-copy-symbolic",
        ] {
            let path = icon_file_path(&theme, name);
            assert!(
                path.components()
                    .any(|part| part.as_os_str() == "git-manager"),
                "{name} resolved to {path:?}, outside the git-manager icon theme"
            );
        }
        let python = icon_file_path(&theme, "text-x-python");
        assert!(
            python
                .components()
                .any(|part| part.as_os_str() == "git-manager"),
            "text-x-python resolved to {python:?}, outside the git-manager icon theme"
        );
        assert!(
            python.ends_with("text-x-python.svg"),
            "text-x-python resolved to {python:?}"
        );
        let fallback = icon_file_path(&theme, "go-previous-symbolic");
        assert!(
            fallback
                .components()
                .any(|part| part.as_os_str() == "Adwaita"),
            "go-previous-symbolic should stay on the inherited Adwaita theme, got {fallback:?}"
        );
    }

    fn icon_file_path(theme: &gtk::IconTheme, name: &str) -> std::path::PathBuf {
        let icon = theme.lookup_icon(
            name,
            &[],
            16,
            1,
            gtk::TextDirection::Ltr,
            gtk::IconLookupFlags::empty(),
        );
        icon.file()
            .and_then(|file| file.path())
            .unwrap_or_else(|| panic!("{name} did not resolve to a file"))
    }
}
