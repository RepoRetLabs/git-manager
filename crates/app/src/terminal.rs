//! Embedded VTE terminal for tools tabs (user-initiated `$SHELL`).

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::*;
use gtk::glib;
use gtk::prelude::*;
use vte4::prelude::*;

use crate::pane;

/// VTE termprop for OSC 0/2 window title (`VTE_TERMPROP_XTERM_TITLE`).
pub const XTERM_TITLE_TERMPROP: &str = "xterm.title";

const DESKTOP_INTERFACE_SCHEMA: &str = "org.gnome.desktop.interface";
const MONOSPACE_FONT_KEY: &str = "monospace-font-name";

/// Tab child: VTE when `repo` is Some, else a non-PTY empty page.
pub fn tools_tab_child(repo: Option<&Path>, live_pty: &Rc<Cell<u32>>) -> gtk::Widget {
    if !pane::terminal_should_spawn(repo) {
        return empty_page();
    }
    let Some(cwd) = pane::terminal_cwd(repo) else {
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
    apply_system_monospace_font(&term);

    let held = Rc::new(Cell::new(true));
    live_pty.set(live_pty.get().saturating_add(1));
    let live_pty_exit = live_pty.clone();
    let held_exit = held.clone();
    term.connect_child_exited(move |_, _| {
        release_live_pty(&live_pty_exit, &held_exit);
    });

    let argv = [shell_str];
    let live_pty_spawn = live_pty.clone();
    // Empty envv adds no extra vars; VTE inherits the parent environment (PATH).
    term.spawn_async(
        vte4::PtyFlags::DEFAULT,
        Some(cwd_str),
        &argv,
        &[],
        glib::SpawnFlags::DEFAULT,
        || {},
        -1,
        None::<&gio::Cancellable>,
        move |result| {
            if result.is_err() {
                release_live_pty(&live_pty_spawn, &held);
            }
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

fn apply_system_monospace_font(term: &vte4::Terminal) {
    let Some(source) = gio::SettingsSchemaSource::default() else {
        return;
    };
    let Some(schema) = source.lookup(DESKTOP_INTERFACE_SCHEMA, true) else {
        return;
    };
    if !schema.has_key(MONOSPACE_FONT_KEY) {
        return;
    }
    let settings = gio::Settings::new(DESKTOP_INTERFACE_SCHEMA);
    let name = settings.string(MONOSPACE_FONT_KEY);
    if name.is_empty() {
        return;
    }
    term.set_font(Some(&gtk::pango::FontDescription::from_string(&name)));
}
