//! Clone from GitHub panel (clone step 6, doc §4 "Clone dialog").
//!
//! A non-modal window: help line, monospace URL box with a gutter that
//! numbers non-empty lines, an inline error line, Cancel and Clone.
//! Closing it never touches running clones; they stay on the shared
//! progress area (step 5). Step 7 feeds Clone into the queue and allows
//! several URLs; step 11 adds the header button and Ctrl+D.

use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;

use crate::github::{clone_lines_error_copy, parse_clone_lines, CloneLineProblem, GithubRepoRef};

pub(crate) const PANEL_TITLE: &str = "Clone from GitHub";
pub(crate) const PANEL_HELP: &str = "Paste public GitHub repository URLs, one per line.";
pub(crate) const PANEL_PLACEHOLDER: &str = "https://github.com/owner/repo";
/// Until step 7 queues several URLs, one line at a time.
pub(crate) const ONE_URL_COPY: &str = "Add one URL at a time for now.";
pub(crate) const PANEL_WIDTH: i32 = 594;
pub(crate) const PANEL_HEIGHT: i32 = 428;

/// Gutter text: non-empty lines are numbered 1, 2, 3 in order; blank
/// lines stay blank so the numbers line up with the text.
#[must_use]
pub(crate) fn gutter_text(text: &str) -> String {
    let mut next = 0;
    let mut out = Vec::new();
    for line in text.split('\n') {
        if line.trim().is_empty() {
            out.push(String::new());
        } else {
            next += 1;
            out.push(next.to_string());
        }
    }
    out.join("\n")
}

/// What Clone does with the box: the one repository to clone, or the
/// error line and the buffer line (1-based) to put the cursor on.
pub(crate) fn clone_submit(text: &str) -> Result<GithubRepoRef, (String, usize)> {
    let lines = parse_clone_lines(text);
    let bad: Vec<usize> = lines
        .iter()
        .filter(|(_, parsed)| parsed.is_err())
        .map(|(line, _)| *line)
        .collect();
    if let Some(first) = bad.first() {
        let copy = clone_lines_error_copy(&bad, CloneLineProblem::NotGithubUrl).unwrap_or_default();
        return Err((copy, *first));
    }
    match lines.as_slice() {
        [(_, Ok(repo))] => Ok(repo.clone()),
        [_, (second, _), ..] => Err((ONE_URL_COPY.to_string(), *second)),
        _ => Err((String::new(), 1)),
    }
}

/// What a key press in the panel does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PanelKey {
    /// Escape: close without cloning.
    Close,
    /// Ctrl+Enter anywhere, or Enter outside the URL box: run Clone.
    Clone,
    /// Anything else, including Enter in the box (a new line).
    Pass,
}

#[must_use]
pub(crate) fn panel_key(key: gtk::gdk::Key, ctrl: bool, in_box: bool) -> PanelKey {
    let enter = matches!(
        key,
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter | gtk::gdk::Key::ISO_Enter
    );
    if key == gtk::gdk::Key::Escape {
        PanelKey::Close
    } else if enter && (ctrl || !in_box) {
        PanelKey::Clone
    } else {
        PanelKey::Pass
    }
}

pub(crate) struct ClonePanel {
    pub(crate) window: adw::Window,
    pub(crate) view: gtk::TextView,
    pub(crate) gutter: gtk::Label,
    pub(crate) help: gtk::Label,
    pub(crate) error: gtk::Label,
    pub(crate) cancel: gtk::Button,
    pub(crate) clone: gtk::Button,
}

/// Build and present the panel over `parent`. `on_clone` gets the one
/// valid repository; the panel then closes.
pub(crate) fn present_clone_panel(
    parent: &impl IsA<gtk::Window>,
    on_clone: impl Fn(GithubRepoRef) + 'static,
) -> Rc<ClonePanel> {
    let help = gtk::Label::builder()
        .label(PANEL_HELP)
        .xalign(0.0)
        .wrap(true)
        .selectable(false)
        .focusable(false)
        .build();
    let view = gtk::TextView::builder()
        .monospace(true)
        .accepts_tab(false)
        .wrap_mode(gtk::WrapMode::None)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(6)
        .right_margin(6)
        .build();
    view.update_property(&[gtk::accessible::Property::Label("Repository URLs")]);
    let gutter = gtk::Label::builder()
        .xalign(1.0)
        .yalign(0.0)
        .css_classes(["monospace", "dim-label"])
        .margin_start(6)
        .margin_end(6)
        .margin_top(6)
        .focusable(false)
        .build();
    gutter.set_label("");
    view.set_gutter(gtk::TextWindowType::Left, Some(&gutter));
    let placeholder = gtk::Label::builder()
        .label(PANEL_PLACEHOLDER)
        .css_classes(["monospace", "dim-label"])
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_top(6)
        .margin_start(6)
        .can_target(false)
        .focusable(false)
        .build();
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(&view));
    overlay.add_overlay(&placeholder);
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&overlay)
        .vexpand(true)
        .has_frame(true)
        .focusable(false)
        .build();
    let error = gtk::Label::builder()
        .xalign(0.0)
        .wrap(true)
        .css_classes(["error"])
        .visible(false)
        .build();
    let cancel = gtk::Button::with_label("Cancel");
    let clone_button = gtk::Button::builder()
        .label("Clone")
        .css_classes(["suggested-action"])
        .sensitive(false)
        .build();
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&clone_button);
    let content = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .spacing(12)
        .margin_top(12)
        .margin_bottom(16)
        .margin_start(16)
        .margin_end(16)
        .build();
    content.append(&help);
    content.append(&scrolled);
    content.append(&error);
    content.append(&buttons);
    let toolbar = adw::ToolbarView::new();
    toolbar.add_top_bar(&adw::HeaderBar::new());
    toolbar.set_content(Some(&content));
    let window = adw::Window::builder()
        .title(PANEL_TITLE)
        .modal(false)
        .transient_for(parent)
        .default_width(PANEL_WIDTH)
        .default_height(PANEL_HEIGHT)
        .resizable(false)
        .content(&toolbar)
        .build();
    window.set_default_widget(Some(&clone_button));
    // GTK drops the default widget's style class after the button is gone
    // otherwise (a CRITICAL at teardown).
    window.connect_unrealize(|window| window.set_default_widget(None::<&gtk::Widget>));
    let panel = Rc::new(ClonePanel {
        window,
        view,
        gutter,
        help,
        error,
        cancel,
        clone: clone_button,
    });

    let buffer = panel.view.buffer();
    buffer.connect_changed(clone!(
        #[weak(rename_to = gutter)]
        panel.gutter,
        #[weak(rename_to = error)]
        panel.error,
        #[weak(rename_to = clone_button)]
        panel.clone,
        #[weak]
        placeholder,
        move |buffer| {
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            gutter.set_label(&gutter_text(&text));
            placeholder.set_visible(text.is_empty());
            clone_button.set_sensitive(text.lines().any(|line| !line.trim().is_empty()));
            error.set_visible(false);
        }
    ));

    let on_clone = Rc::new(on_clone);
    let run = {
        let weak = Rc::downgrade(&panel);
        let on_clone = on_clone.clone();
        move || {
            let Some(panel) = weak.upgrade() else {
                return;
            };
            if !panel.clone.is_sensitive() {
                return;
            }
            let buffer = panel.view.buffer();
            let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
            match clone_submit(&text) {
                Ok(repo) => {
                    panel.window.close();
                    on_clone(repo);
                }
                Err((copy, line)) => {
                    panel.error.set_label(&copy);
                    panel.error.set_visible(!copy.is_empty());
                    let line = i32::try_from(line.saturating_sub(1)).unwrap_or(0);
                    if let Some(start) = buffer.iter_at_line(line) {
                        buffer.place_cursor(&start);
                    }
                    panel.view.grab_focus();
                }
            }
        }
    };
    let run = Rc::new(run);
    panel.clone.connect_clicked(clone!(
        #[strong]
        run,
        move |_| run()
    ));
    panel.cancel.connect_clicked(clone!(
        #[weak(rename_to = window)]
        panel.window,
        move |_| window.close()
    ));
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    keys.connect_key_pressed(clone!(
        #[strong]
        run,
        #[weak(rename_to = window)]
        panel.window,
        #[weak(rename_to = view)]
        panel.view,
        #[upgrade_or]
        glib::Propagation::Proceed,
        move |_, key, _, state| {
            let ctrl = state.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            match panel_key(key, ctrl, view.has_focus()) {
                PanelKey::Close => window.close(),
                PanelKey::Clone => run(),
                PanelKey::Pass => return glib::Propagation::Proceed,
            }
            glib::Propagation::Stop
        }
    ));
    panel.window.add_controller(keys);
    panel.window.present();
    panel.view.grab_focus();
    let buffer = panel.view.buffer();
    buffer.place_cursor(&buffer.start_iter());
    panel
}

#[cfg(test)]
mod tests;
