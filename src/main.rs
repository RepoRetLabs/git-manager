//! `git-manager` — AdwApplication wrapper (GTK 4 + Libadwaita).
//!
//! Drop Markdown CLI options; keep HANDLES_OPEN, About, Quit, New Window.
//! Source layout: src/<segment>/<module> (kit files.md).

mod app;
mod git;
mod github;
mod jobs;
mod library;
mod pack;
mod preview;
mod tools;
mod worktree;

#[cfg(test)]
#[path = "build/schema_tool.rs"]
mod schema_tool;
#[cfg(test)]
mod test_support;

pub(crate) use app::{about, chrome, identity, preferences, settings, theme, window};
pub(crate) use library::recents;
pub(crate) use preview::{line_gutter, markdown, preview_view};
pub(crate) use tools::{pane, process, slide, terminal};
pub(crate) use worktree::{editor, workdir};

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;

use crate::identity::APP_ID;

fn main() -> glib::ExitCode {
    let app = adw::Application::builder()
        .application_id(APP_ID)
        .flags(gio::ApplicationFlags::HANDLES_OPEN)
        .build();
    app.connect_startup(on_startup);
    app.connect_activate(|app| window::present(app, &[]));
    app.connect_open(|app, files, _hint| window::present(app, files));
    app.run()
}

fn on_startup(app: &adw::Application) {
    crate::settings::prepare_schema();
    crate::theme::install_icons();
    crate::theme::install(crate::settings::load().as_ref());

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

    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(clone!(
        #[weak]
        app,
        move |_, _| app.quit()
    ));
    app.add_action(&quit);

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
    app.set_accels_for_action("win.toggle-index", &["<Control>i"]);
    app.set_accels_for_action("win.edited-files", &["<Control>b"]);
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
