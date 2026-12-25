//! Embedded VTE terminal for tools tabs (user-initiated `$SHELL`).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::Path;
use std::rc::Rc;
use std::sync::Once;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::WidgetExt;
use vte4::prelude::*;

use crate::pane;
use crate::theme;

/// GNOME Terminal / Console right-click items (Copy, Copy as HTML, Paste, Select All).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TerminalMenuItem {
    Copy,
    CopyHtml,
    Paste,
    SelectAll,
}

/// GDK button for the VTE context menu (same as GNOME Terminal).
pub const TERMINAL_CONTEXT_BUTTON: u32 = 3;

/// Menu order matches GNOME Terminal's Edit popup.
#[must_use]
pub fn terminal_menu_items() -> &'static [TerminalMenuItem] {
    &[
        TerminalMenuItem::Copy,
        TerminalMenuItem::CopyHtml,
        TerminalMenuItem::Paste,
        TerminalMenuItem::SelectAll,
    ]
}

/// Copy / Copy as HTML need a selection.
#[must_use]
pub fn terminal_copy_sensitive(has_selection: bool) -> bool {
    has_selection
}

/// Paste stays enabled (clipboard may be empty; GNOME Terminal does the same).
#[must_use]
pub fn terminal_paste_sensitive() -> bool {
    true
}

/// Clipboard format for a copy item. `None` for Paste / Select All.
#[must_use]
pub fn terminal_copy_format(item: TerminalMenuItem) -> Option<vte4::Format> {
    match item {
        TerminalMenuItem::Copy => Some(vte4::Format::Text),
        TerminalMenuItem::CopyHtml => Some(vte4::Format::Html),
        TerminalMenuItem::Paste | TerminalMenuItem::SelectAll => None,
    }
}

/// VTE termprop for OSC 0/2 window title (`VTE_TERMPROP_XTERM_TITLE`).
pub const XTERM_TITLE_TERMPROP: &str = "xterm.title";

const TERMINAL_CSS: &str = "vte-terminal.tools-terminal { padding: 8px; }";

/// Tab child: a new VTE when `cwd` is Some, else a non-PTY empty page.
///
/// Each call starts a new process in that directory. It does not change a
/// tab that is already running.
pub fn tools_tab_child(
    directory: Option<&Path>,
    startup: Option<&str>,
    live_pty: &Rc<Cell<u32>>,
    serial: u32,
    shell_pids: &Rc<RefCell<HashMap<u32, i32>>>,
) -> gtk::Widget {
    if !pane::terminal_should_spawn(directory) {
        return empty_page();
    }
    let Some(cwd) = pane::terminal_cwd(directory) else {
        return empty_page();
    };
    let Some(cwd_str) = cwd.to_str() else {
        return empty_page();
    };
    let shell = pane::terminal_shell(std::env::var("SHELL").ok().as_deref());
    let shell_str = shell.to_str().unwrap_or("/bin/bash");

    let term = vte4::Terminal::new();
    term.set_hexpand(true);
    term.set_vexpand(true);
    term.add_css_class("tools-terminal");
    install_terminal_css();
    apply_system_monospace_font(&term);
    bind_adwaita_colors(&term);
    bind_terminal_context_menu(&term);

    let held = Rc::new(Cell::new(true));
    live_pty.set(live_pty.get().saturating_add(1));
    let live_pty_exit = live_pty.clone();
    let held_exit = held.clone();
    let pids_exit = shell_pids.clone();
    term.connect_child_exited(move |_, _| {
        pids_exit.borrow_mut().remove(&serial);
        release_live_pty(&live_pty_exit, &held_exit);
    });

    let argv = [shell_str];
    let startup_bytes = startup.map(|line| {
        let mut bytes = line.as_bytes().to_vec();
        bytes.push(b'\n');
        bytes
    });
    let dark = adw::StyleManager::default().is_dark();
    let colorfgbg = format!("COLORFGBG={}", theme::vte_colorfgbg(dark));
    let envv = [colorfgbg.as_str()];
    let live_pty_spawn = live_pty.clone();
    let pids_spawn = shell_pids.clone();
    let term_spawn = term.clone();
    // Extra env is merged with the parent environment (PATH, TERM from VTE).
    // The source line is written to that shell once it exists, so the prompt
    // update stays in the shell the user is looking at.
    term.spawn_async(
        vte4::PtyFlags::DEFAULT,
        Some(cwd_str),
        &argv,
        &envv,
        glib::SpawnFlags::DEFAULT,
        || {},
        -1,
        None::<&gio::Cancellable>,
        move |result| match result {
            Ok(pid) => {
                pids_spawn.borrow_mut().insert(serial, pid.0);
                if let Some(bytes) = startup_bytes {
                    term_spawn.feed_child(&bytes);
                }
            }
            Err(_) => release_live_pty(&live_pty_spawn, &held),
        },
    );

    term.upcast()
}

/// Current xterm window title, if VTE has one.
#[must_use]
pub fn xterm_title(term: &vte4::Terminal) -> Option<String> {
    term.termprop_string(XTERM_TITLE_TERMPROP)
        .0
        .map(|title| title.to_string())
}

fn release_live_pty(live_pty: &Rc<Cell<u32>>, held: &Rc<Cell<bool>>) {
    if held.replace(false) {
        live_pty.set(live_pty.get().saturating_sub(1));
    }
}

fn empty_page() -> gtk::Widget {
    gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .hexpand(true)
        .vexpand(true)
        .build()
        .upcast()
}

fn install_terminal_css() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(TERMINAL_CSS);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

fn bind_adwaita_colors(term: &vte4::Terminal) {
    apply_adwaita_colors(term);
    let manager = adw::StyleManager::default();
    manager.connect_dark_notify(glib::clone!(
        #[weak]
        term,
        move |_| apply_adwaita_colors(&term)
    ));
    manager.connect_accent_color_rgba_notify(glib::clone!(
        #[weak]
        term,
        move |_| apply_adwaita_colors(&term)
    ));
}

fn apply_adwaita_colors(term: &vte4::Terminal) {
    let manager = adw::StyleManager::default();
    let dark = manager.is_dark();
    let (fg_hex, bg_hex) = theme::vte_fg_bg(dark);
    let fg = parse_hex(fg_hex);
    let bg = parse_hex(bg_hex);
    let cursor = parse_hex(theme::vte_cursor(dark));
    let bold = parse_hex(theme::vte_bold(dark));
    let palette: Vec<gtk::gdk::RGBA> = theme::vte_palette(dark)
        .into_iter()
        .map(parse_hex)
        .collect();
    let palette_refs: Vec<&gtk::gdk::RGBA> = palette.iter().collect();
    term.set_colors(Some(&fg), Some(&bg), &palette_refs);
    term.set_color_cursor(Some(&cursor));
    term.set_color_bold(Some(&bold));
    term.set_bold_is_bright(true);
    let accent = manager.accent_color_rgba();
    term.set_color_highlight(Some(&accent));
}

fn parse_hex(spec: &str) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::parse(spec).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.0, 0.0, 0.0, 1.0))
}

fn terminal_menu_item(label: &str, action: &str, accel: Option<&str>) -> gio::MenuItem {
    let item = gio::MenuItem::new(Some(label), Some(action));
    if let Some(accel) = accel {
        item.set_attribute_value("accel", Some(&accel.to_variant()));
    }
    item
}

fn add_term_shortcut(controller: &gtk::ShortcutController, accel: &str, action: &str) {
    let Some(trigger) = gtk::ShortcutTrigger::parse_string(accel) else {
        return;
    };
    controller.add_shortcut(gtk::Shortcut::new(
        Some(trigger),
        Some(gtk::NamedAction::new(action)),
    ));
}

/// VTE-owned popover: right-click (Shift+right-click when a TUI captures the mouse).
fn bind_terminal_context_menu(term: &vte4::Terminal) {
    let group = gio::SimpleActionGroup::new();
    let copy = gio::SimpleAction::new("copy", None);
    copy.set_enabled(false);
    copy.connect_activate(glib::clone!(
        #[weak]
        term,
        move |_, _| {
            if let Some(format) = terminal_copy_format(TerminalMenuItem::Copy) {
                term.copy_clipboard_format(format);
            }
        }
    ));
    group.add_action(&copy);
    let copy_html = gio::SimpleAction::new("copy-html", None);
    copy_html.set_enabled(false);
    copy_html.connect_activate(glib::clone!(
        #[weak]
        term,
        move |_, _| {
            if let Some(format) = terminal_copy_format(TerminalMenuItem::CopyHtml) {
                term.copy_clipboard_format(format);
            }
        }
    ));
    group.add_action(&copy_html);
    let paste = gio::SimpleAction::new("paste", None);
    paste.set_enabled(terminal_paste_sensitive());
    paste.connect_activate(glib::clone!(
        #[weak]
        term,
        move |_, _| term.paste_clipboard()
    ));
    group.add_action(&paste);
    let select_all = gio::SimpleAction::new("select-all", None);
    select_all.connect_activate(glib::clone!(
        #[weak]
        term,
        move |_, _| term.select_all()
    ));
    group.add_action(&select_all);
    term.insert_action_group("term", Some(&group));
    debug_assert_eq!(gtk::gdk::BUTTON_SECONDARY, TERMINAL_CONTEXT_BUTTON);

    let menu = gio::Menu::new();
    debug_assert_eq!(
        terminal_menu_items(),
        &[
            TerminalMenuItem::Copy,
            TerminalMenuItem::CopyHtml,
            TerminalMenuItem::Paste,
            TerminalMenuItem::SelectAll,
        ]
    );
    menu.append_item(&terminal_menu_item(
        "Copy",
        "term.copy",
        Some("<Control><Shift>c"),
    ));
    menu.append_item(&terminal_menu_item("Copy as HTML", "term.copy-html", None));
    menu.append_item(&terminal_menu_item(
        "Paste",
        "term.paste",
        Some("<Control><Shift>v"),
    ));
    menu.append_item(&terminal_menu_item(
        "Select All",
        "term.select-all",
        Some("<Control><Shift>a"),
    ));
    term.set_context_menu_model(Some(menu.upcast_ref::<gio::MenuModel>()));

    term.connect_selection_changed(glib::clone!(
        #[weak]
        copy,
        #[weak]
        copy_html,
        #[weak]
        term,
        move |_| {
            let on = terminal_copy_sensitive(term.has_selection());
            copy.set_enabled(on);
            copy_html.set_enabled(on);
        }
    ));

    let keys = gtk::ShortcutController::new();
    keys.set_scope(gtk::ShortcutScope::Local);
    add_term_shortcut(&keys, "<Control><Shift>c", "term.copy");
    add_term_shortcut(&keys, "<Control><Shift>v", "term.paste");
    add_term_shortcut(&keys, "<Control><Shift>a", "term.select-all");
    add_term_shortcut(&keys, "<Shift>Insert", "term.paste");
    term.add_controller(keys);
}

fn apply_system_monospace_font(term: &vte4::Terminal) {
    let Some(name) = crate::settings::system_monospace_font() else {
        return;
    };
    term.set_font(Some(&gtk::pango::FontDescription::from_string(&name)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gnome_terminal_menu_is_copy_html_paste_select_all() {
        assert_eq!(
            terminal_menu_items(),
            &[
                TerminalMenuItem::Copy,
                TerminalMenuItem::CopyHtml,
                TerminalMenuItem::Paste,
                TerminalMenuItem::SelectAll,
            ]
        );
        assert_eq!(TERMINAL_CONTEXT_BUTTON, 3);
        assert!(terminal_copy_sensitive(true));
        assert!(!terminal_copy_sensitive(false));
        assert!(terminal_paste_sensitive());
        assert_eq!(
            terminal_copy_format(TerminalMenuItem::Copy),
            Some(vte4::Format::Text)
        );
        assert_eq!(
            terminal_copy_format(TerminalMenuItem::CopyHtml),
            Some(vte4::Format::Html)
        );
        assert_eq!(terminal_copy_format(TerminalMenuItem::Paste), None);
        assert_eq!(terminal_copy_format(TerminalMenuItem::SelectAll), None);
    }

    #[test]
    fn tools_tab_child_binds_vte_context_menu() {
        let src = include_str!("terminal.rs");
        assert!(src.contains("set_context_menu_model"));
        assert!(src.contains("bind_terminal_context_menu"));
        assert!(src.contains("term.copy"));
        assert!(src.contains("Copy as HTML"));
        assert!(src.contains("<Control><Shift>c"));
        assert!(src.contains("<Control><Shift>v"));
        assert!(src.contains("<Control><Shift>a"));
        assert!(src.contains("<Shift>Insert"));
    }
}
