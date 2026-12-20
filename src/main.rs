//! `git-manager` — AdwApplication wrapper (GTK 4 + Libadwaita).
//!
//! Drop Markdown CLI options; keep HANDLES_OPEN, About, Quit, New Window.
//! Source layout: src/<segment>/<module> (kit files.md).

mod app;
mod git;
mod github;
mod host;
mod library;
mod markdown;
mod pack;
mod preview;
mod spell;
mod tools;
mod worktree;

#[cfg(test)]
mod host_fence;
#[cfg(test)]
#[path = "build/schema_tool.rs"]
mod schema_tool;
#[cfg(test)]
mod test_support;

pub(crate) use app::{about, chrome, identity, preferences, settings, theme, window};
pub(crate) use host::linux::common::jobs;
pub(crate) use host::linux::common::tools::{process, slide, terminal};
pub(crate) use host::linux::common::worktree::editor;
pub(crate) use library::recents;
pub(crate) use preview::{line_gutter, preview_view};
pub(crate) use tools::pane;
pub(crate) use worktree::workdir;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;

fn retain_ignore_settings(settings: gio::Settings) {
    use std::cell::RefCell;
    thread_local! {
        static HELD: RefCell<Option<gio::Settings>> = const { RefCell::new(None) };
    }
    HELD.with(|slot| *slot.borrow_mut() = Some(settings));
}

/// Panic message and source location. `decoy` is not part of the payload and is omitted.
fn panic_log_line(message: &str, location: &str, _decoy: &str) -> String {
    format!("panic at {location}: {message}\n")
}

fn panic_payload_message(info: &std::panic::PanicHookInfo<'_>) -> String {
    if let Some(message) = info.payload().downcast_ref::<&str>() {
        return (*message).to_string();
    }
    if let Some(message) = info.payload().downcast_ref::<String>() {
        return message.clone();
    }
    String::from("unknown panic")
}

fn panic_state_dir() -> Option<std::path::PathBuf> {
    if let Some(xdg) = std::env::var_os("XDG_STATE_HOME") {
        if !xdg.is_empty() {
            return Some(std::path::PathBuf::from(xdg));
        }
    }
    let home = std::env::var_os("HOME")?;
    if home.is_empty() {
        return None;
    }
    Some(std::path::PathBuf::from(home).join(".local/state"))
}

fn write_last_panic(text: &str) -> std::io::Result<()> {
    let Some(dir) = panic_state_dir() else {
        return Ok(());
    };
    let path = dir.join("git-manager/last-panic.log");
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    std::fs::write(path, text)
}

fn install_panic_log() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let message = panic_payload_message(info);
        let location = info.location().map_or_else(
            || String::from("unknown location"),
            |loc| format!("{}:{}:{}", loc.file(), loc.line(), loc.column()),
        );
        let text = panic_log_line(&message, &location, "");
        eprint!("{text}");
        let _ = write_last_panic(&text);
        previous(info);
    }));
}

fn main() -> glib::ExitCode {
    install_panic_log();
    // Pack maps are process-wide. Cap them before the application starts workers.
    git::cap_pack_windows();
    let args: Vec<std::ffi::OsString> = std::env::args_os().skip(1).collect();
    if let Some(code) = workdir::folder_tally_from_invocation(&args) {
        std::process::exit(code);
    }
    let devel = crate::identity::devel_requested();
    let app = adw::Application::builder()
        .application_id(crate::identity::running_app_id(devel))
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(on_startup);
    app.connect_activate(|app| window::present(app, &[]));
    app.connect_open(|app, files, _hint| window::present(app, files));
    app.run()
}

fn on_startup(app: &adw::Application) {
    crate::settings::prepare_schema();
    let loaded = crate::settings::load();
    crate::settings::publish_ignore_snapshot(loaded.as_ref());
    if let Some(settings) = loaded.clone() {
        retain_ignore_settings(settings.clone());
        crate::settings::connect_global_ignore_rules_changed(&settings, |settings| {
            crate::settings::publish_ignore_snapshot(Some(settings));
        });
    }
    crate::theme::install_icons();
    gtk::Window::set_default_icon_name(crate::identity::APP_ICON);
    crate::theme::install(loaded.as_ref());

    let about = gio::SimpleAction::new("about", None);
    about.connect_activate(clone!(
        #[weak]
        app,
        move |_, _| {
            if let Some(window) = app.active_window() {
                about::present(&window);
            }
        }
    ));
    app.add_action(&about);

    window::close_guard::install_quit_action(app);

    let new_window = gio::SimpleAction::new("new-window", None);
    new_window.connect_activate(clone!(
        #[weak]
        app,
        move |_, _| window::open_new_window(&app)
    ));
    app.add_action(&new_window);

    app.set_accels_for_action("win.tree-new-file", &["<Control>n"]);
    app.set_accels_for_action("win.tree-new-folder", &["<Control><Shift>n"]);
    app.set_accels_for_action("win.open-repository-list", &["<Control>o"]);
    app.set_accels_for_action("win.github-catalog", &["<Control><Shift>o"]);
    app.set_accels_for_action("win.show-files-tab", &["<Control>1"]);
    app.set_accels_for_action("win.filter-files", &["<Control><Shift>f"]);
    app.set_accels_for_action("win.repo-search", &["<Control><Alt>f"]);
    app.set_accels_for_action("win.show-github-tab", &["<Control>2"]);
    app.set_accels_for_action("win.show-history-tab", &["<Control>3"]);
    app.set_accels_for_action("win.show-github-account", &["<Control><Shift>g"]);
    app.set_accels_for_action("win.push", &["<Control><Shift>p"]);
    app.set_accels_for_action("win.github-refresh", &["<Control>r", "F5"]);
    app.set_accels_for_action("win.toggle-history", &["F9", "<Control>bracketleft"]);
    app.set_accels_for_action("win.toggle-tools", &["F4", "<Control>bracketright"]);
    app.set_accels_for_action(
        "win.toggle-tools-expanded",
        &[
            crate::pane::TOOLS_MAXIMIZE_ACCEL,
            crate::pane::TOOLS_MAXIMIZE_ACCEL_US,
        ],
    );
    app.set_accels_for_action("win.new-tools-tab", &["<Control><Shift>t"]);
    app.set_accels_for_action("win.close-tools-tab", &["<Control><Shift>w"]);
    app.set_accels_for_action("win.cycle-tools-session", &["<Control>equal"]);
    app.set_accels_for_action("win.commit", &["<Control>Return"]);
    app.set_accels_for_action("win.save-file", &["<Control>s"]);
    app.set_accels_for_action("win.undo", &["<Control>z"]);
    app.set_accels_for_action("win.redo", &["<Control><Shift>z", "<Control>y"]);
    app.set_accels_for_action("win.md-view-preview", &["<Control><Alt>1"]);
    app.set_accels_for_action("win.md-view-split", &["<Control><Alt>2"]);
    app.set_accels_for_action("win.md-view-editor", &["<Control><Alt>3"]);
    app.set_accels_for_action("win.toggle-versions", &["<Control><Shift>v"]);
    app.set_accels_for_action("win.toggle-line-changes", &["<Control>l"]);
    app.set_accels_for_action("win.toggle-index", &["<Control>m"]);
    app.set_accels_for_action("win.print-markdown", &["<Control>p"]);
    app.set_accels_for_action("win.edited-files", &["<Control>e"]);
    app.set_accels_for_action("win.worklist-pin", editor::worklist_pin_accels());
    app.set_accels_for_action("win.md-nav-back", &["<Alt>Left"]);
    app.set_accels_for_action("win.md-nav-forward", &["<Alt>Right"]);
    app.set_accels_for_action("win.find", &["<Control>f"]);
    app.set_accels_for_action("win.replace", &["<Control>h"]);
    app.set_accels_for_action("win.find-next", &["F3"]);
    app.set_accels_for_action("win.find-prev", &["<Shift>F3"]);
    app.set_accels_for_action("win.stage-all", &["<Control>plus", "<Control>KP_Add"]);
    app.set_accels_for_action(
        "win.unstage-all",
        &["<Control>minus", "<Control>KP_Subtract"],
    );
    app.set_accels_for_action("win.preferences", &["<Control>comma"]);
    app.set_accels_for_action("win.toggle-fullscreen", &["F11"]);
    app.set_accels_for_action("win.show-primary-menu", &["F10"]);
    app.set_accels_for_action("win.show-help-overlay", &["<Control>question"]);
    app.set_accels_for_action("app.about", &["F1"]);
    app.set_accels_for_action("app.quit", &["<Control>q"]);
}

#[cfg(test)]
mod panic_log_tests {
    use super::panic_log_line;

    #[test]
    fn panic_log_line_keeps_message_and_location() {
        let decoy = "editor-buffer-decoy-9f3c";
        let text = panic_log_line("already borrowed", "src/app/window/session.rs:40:12", decoy);
        assert!(
            text.contains("already borrowed"),
            "log line dropped the panic message"
        );
        assert!(
            text.contains("src/app/window/session.rs:40:12"),
            "log line dropped the source location"
        );
        assert!(
            !text.contains(decoy),
            "log line included a buffer string that was not in the payload"
        );
    }
}
