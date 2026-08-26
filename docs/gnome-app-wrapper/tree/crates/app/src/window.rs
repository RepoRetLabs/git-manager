//! Editor window shell: raised toolbar, primary menu, toasts, fullscreen.
//!
//! Extracted from markdown-editor crates/md-app/src/window.rs (Markdown
//! tabs, Index, preview, and modes stripped). Replace the StatusPage with
//! the new app’s content.

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;

use crate::chrome;
use crate::identity::{APP_ID, APP_NAME};
use crate::settings::{self, KEY_STYLE_VARIANT};
use crate::theme;

/// Show the application window (reuse the active window when one exists).
pub fn present(app: &adw::Application, files: &[gio::File]) {
    if let Some(existing) = app.active_window() {
        if let Ok(window) = existing.downcast::<adw::ApplicationWindow>() {
            if !files.is_empty() {
                toast_open(&window, files);
            }
            window.present();
            return;
        }
    }
    spawn_window(app, files);
}

/// Text Editor `app.new-window` (Ctrl+N).
pub fn open_new_window(app: &adw::Application) {
    spawn_window(app, &[]);
}

fn spawn_window(app: &adw::Application, files: &[gio::File]) {
    let settings = settings::load();

    let empty = adw::StatusPage::builder()
        .title(APP_NAME)
        .description("Replace this page with the application content.")
        .icon_name(&format!("{APP_ID}-symbolic"))
        .build();

    let header = adw::HeaderBar::new();

    let menu = gio::Menu::new();
    let theme_section = gio::Menu::new();
    let theme_item = gio::MenuItem::new(None, None);
    theme_item.set_attribute_value("custom", Some(&"theme".to_variant()));
    theme_section.append_item(&theme_item);
    menu.append_section(None, &theme_section);

    let window_section = gio::Menu::new();
    window_section.append_item(&chrome::accel_item(
        "_New Window",
        "app.new-window",
        "<Control>n",
    ));
    let fullscreen_item = chrome::accel_item("_Fullscreen", "win.fullscreen", "F11");
    fullscreen_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&fullscreen_item);
    let leave_fs_item = chrome::accel_item("_Leave Fullscreen", "win.unfullscreen", "F11");
    leave_fs_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&leave_fs_item);
    menu.append_section(None, &window_section);

    let prefs_section = gio::Menu::new();
    prefs_section.append_item(&chrome::accel_item(
        "_Preferences",
        "win.preferences",
        "<Control>comma",
    ));
    prefs_section.append(Some("_Keyboard Shortcuts"), Some("win.show-help-overlay"));
    prefs_section.append(Some(&format!("_About {APP_NAME}")), Some("app.about"));
    menu.append_section(None, &prefs_section);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .tooltip_text(chrome::tooltip_with_shortcut("Main Menu", "F10"))
        .build();
    if let Some(popover) = menu_button.popover() {
        if let Ok(popover) = popover.downcast::<gtk::PopoverMenu>() {
            popover.add_child(&theme::selector(), "theme");
        }
    }
    let restore = gtk::Button::builder()
        .icon_name("view-restore-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut("Leave Fullscreen", "F11"))
        .action_name("win.unfullscreen")
        .has_frame(false)
        .visible(false)
        .build();
    header.pack_end(&restore);
    header.pack_end(&menu_button);

    let toolbar = adw::ToolbarView::new();
    toolbar.set_top_bar_style(adw::ToolbarStyle::Raised);
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&empty));

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&toolbar));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .content(&toast_overlay)
        .default_width(800)
        .default_height(560)
        .build();
    #[allow(deprecated)]
    window.set_help_overlay(Some(&chrome::shortcuts_window()));
    if let Some(settings) = settings.as_ref() {
        let group = gio::SimpleActionGroup::new();
        group.add_action(&settings.create_action(KEY_STYLE_VARIANT));
        window.insert_action_group("settings", Some(&group));
    }

    {
        let show_menu = gio::SimpleAction::new("show-primary-menu", None);
        show_menu.connect_activate(clone!(
            #[strong]
            menu_button,
            move |_, _| menu_button.popup()
        ));
        window.add_action(&show_menu);
    }
    {
        let preferences = gio::SimpleAction::new("preferences", None);
        preferences.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            settings,
            move |_, _| {
                if let Some(settings) = settings.as_ref() {
                    crate::preferences::present(&window, settings);
                }
            }
        ));
        window.add_action(&preferences);
    }
    install_fullscreen_actions(&window);
    wire_fullscreen_chrome(&window, &header, &restore);

    if !files.is_empty() {
        let n = files.len();
        toast_overlay.add_toast(adw::Toast::new(&format!(
            "Opened {n} file{}",
            if n == 1 { "" } else { "s" }
        )));
    }

    window.present();
}

fn toast_open(window: &adw::ApplicationWindow, files: &[gio::File]) {
    let n = files.len();
    let toast = adw::Toast::new(&format!("Opened {n} file{}", if n == 1 { "" } else { "s" }));
    if let Some(child) = window.content() {
        if let Ok(overlay) = child.downcast::<adw::ToastOverlay>() {
            overlay.add_toast(toast);
        }
    }
}

fn install_fullscreen_actions(window: &adw::ApplicationWindow) {
    let fullscreen = gio::SimpleAction::new("fullscreen", None);
    fullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.fullscreen()
    ));
    window.add_action(&fullscreen);

    let unfullscreen = gio::SimpleAction::new("unfullscreen", None);
    unfullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.unfullscreen()
    ));
    window.add_action(&unfullscreen);

    let toggle = gio::SimpleAction::new("toggle-fullscreen", None);
    toggle.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
            }
        }
    ));
    window.add_action(&toggle);

    fullscreen.set_enabled(!window.is_fullscreen());
    unfullscreen.set_enabled(window.is_fullscreen());
    window.connect_fullscreened_notify(clone!(
        #[strong]
        fullscreen,
        #[strong]
        unfullscreen,
        move |window| {
            let fs = window.is_fullscreen();
            fullscreen.set_enabled(!fs);
            unfullscreen.set_enabled(fs);
        }
    ));
}

fn wire_fullscreen_chrome(
    window: &adw::ApplicationWindow,
    header: &adw::HeaderBar,
    restore: &gtk::Button,
) {
    // Header stays revealed (Debian Text Editor 48.3). Only CSD buttons hide;
    // the restore control appears in their place.
    let apply_state = {
        let header = header.clone();
        let restore = restore.clone();
        move |window: &adw::ApplicationWindow| {
            let fs = window.is_fullscreen();
            restore.set_visible(fs);
            header.set_show_start_title_buttons(!fs);
            header.set_show_end_title_buttons(!fs);
        }
    };

    apply_state(window);
    window.connect_fullscreened_notify(clone!(
        #[strong]
        apply_state,
        move |window| apply_state(window)
    ));
}
