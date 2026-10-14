use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use gtk::gdk::Key;

use super::*;
use crate::library::clone_queue::{CloneItem, CloneQueue};

fn parent() -> crate::test_support::TestWindow {
    let window = adw::Window::builder()
        .default_width(800)
        .default_height(600)
        .content(&gtk::Button::with_label("main"))
        .build();
    window.present();
    crate::test_support::TestWindow::adopt(window.upcast())
}

fn open(parent: &gtk::Window) -> (Rc<ClonePanel>, Rc<RefCell<Vec<GithubRepoRef>>>) {
    let got = Rc::new(RefCell::new(Vec::new()));
    let sink = got.clone();
    let panel = present_clone_panel(parent, move |repo| sink.borrow_mut().push(repo));
    crate::test_support::track_window(&panel.window);
    (panel, got)
}

fn set_text(panel: &ClonePanel, text: &str) {
    panel.view.buffer().set_text(text);
}

fn cursor_line(panel: &ClonePanel) -> i32 {
    let buffer = panel.view.buffer();
    buffer.iter_at_mark(&buffer.get_insert()).line()
}

#[test]
fn clone_panel_gutter_numbers_non_empty_lines() {
    assert_eq!(gutter_text(""), "");
    assert_eq!(gutter_text("a\n\n  \nb\nc"), "1\n\n\n2\n3");
    assert_eq!(gutter_text("a\n"), "1\n");
}

#[test]
fn clone_panel_keys_follow_the_spec() {
    assert_eq!(
        panel_key(Key::Return, true, true),
        PanelKey::Clone,
        "Ctrl+Enter in box"
    );
    assert_eq!(panel_key(Key::KP_Enter, true, false), PanelKey::Clone);
    assert_eq!(
        panel_key(Key::Return, false, true),
        PanelKey::Pass,
        "Enter in box = newline"
    );
    assert_eq!(
        panel_key(Key::Return, false, false),
        PanelKey::Clone,
        "Enter outside box"
    );
    assert_eq!(panel_key(Key::Escape, false, true), PanelKey::Close);
    assert_eq!(panel_key(Key::Tab, false, true), PanelKey::Pass);
}

#[gtk::test]
fn clone_panel_shape_and_wording() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _) = open(&main);
    assert_eq!(panel.window.title().as_deref(), Some("Clone from GitHub"));
    assert!(!panel.window.is_modal(), "non-modal");
    assert_eq!(panel.window.default_size(), (PANEL_WIDTH, PANEL_HEIGHT));
    assert_eq!((PANEL_WIDTH, PANEL_HEIGHT), (594, 428));
    assert!(!panel.window.is_resizable(), "fixed size");
    assert_eq!(
        panel.help.label(),
        "Paste public GitHub repository URLs, one per line."
    );
    assert!(!panel.help.is_focusable() && !panel.help.is_selectable());
    assert!(panel.view.is_monospace());
    assert!(!panel.view.accepts_tab(), "Tab leaves the box");
    assert!(!panel.error.is_visible(), "error hidden until needed");
    assert!(panel.clone.has_css_class("suggested-action"));
    assert_eq!(
        panel.window.default_widget().as_ref(),
        Some(panel.clone.upcast_ref::<gtk::Widget>()),
        "Clone is the default"
    );
    assert_eq!(panel.cancel.label().as_deref(), Some("Cancel"));
    assert_eq!(panel.clone.label().as_deref(), Some("Clone"));
    assert_eq!(
        panel.cancel.next_sibling().as_ref(),
        Some(panel.clone.upcast_ref::<gtk::Widget>()),
        "Cancel, then Clone"
    );
}

#[gtk::test]
fn clone_panel_opens_with_box_focused_and_nothing_selected() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _) = open(&main);
    assert_eq!(
        gtk::prelude::GtkWindowExt::focus(&panel.window).as_ref(),
        Some(panel.view.upcast_ref::<gtk::Widget>()),
        "the box has focus"
    );
    assert!(!panel.view.buffer().has_selection(), "nothing selected");
    assert_eq!(panel.view.buffer().char_count(), 0, "empty buffer");
}

#[gtk::test]
fn clone_panel_clone_insensitive_without_a_line() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    assert!(!panel.clone.is_sensitive(), "empty");
    set_text(&panel, " \n\t\n");
    assert!(!panel.clone.is_sensitive(), "blank lines only");
    assert_eq!(panel.gutter.label(), "\n\n");
    set_text(&panel, "\nhttps://github.com/o/r");
    assert!(panel.clone.is_sensitive());
    assert_eq!(panel.gutter.label(), "\n1");
    set_text(&panel, "");
    panel.clone.emit_clicked();
    assert!(got.borrow().is_empty(), "insensitive Clone does nothing");
}

#[gtk::test]
fn clone_panel_bad_line_shows_error_and_moves_cursor() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    let text = "https://github.com/o/r\n\nnot a url\n\nhttps://github.com/o/r";
    set_text(&panel, text);
    assert_eq!(cursor_line(&panel), 4, "cursor starts at the end");
    panel.clone.emit_clicked();
    assert!(panel.error.is_visible());
    assert_eq!(
        panel.error.label(),
        "Line 3 is not a GitHub repository URL."
    );
    assert_eq!(
        cursor_line(&panel),
        2,
        "cursor at the start of the bad line"
    );
    assert!(got.borrow().is_empty());
    assert!(panel.window.is_visible(), "panel stays open");
    set_text(&panel, "https://github.com/o/r");
    assert!(
        !panel.error.is_visible(),
        "error clears when the text changes"
    );
}

#[gtk::test]
fn clone_panel_more_than_one_url_waits_for_step_7() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    set_text(&panel, "https://github.com/o/a\nhttps://github.com/o/b\n\n");
    panel.clone.emit_clicked();
    assert_eq!(panel.error.label(), "Add one URL at a time for now.");
    assert!(panel.error.is_visible());
    assert_eq!(cursor_line(&panel), 1, "cursor on the second URL");
    assert!(got.borrow().is_empty());
}

#[gtk::test]
fn clone_panel_clone_hands_over_one_repo_and_closes() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    set_text(&panel, "\n https://github.com/Owner/Repo.git \n");
    panel.clone.emit_clicked();
    assert_eq!(
        got.borrow().as_slice(),
        [GithubRepoRef {
            owner: "Owner".into(),
            name: "Repo".into()
        }]
    );
    assert!(!panel.window.is_visible(), "closes after Clone");
}

#[gtk::test]
fn closing_panel_keeps_queue_running() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let mut queue = CloneQueue::default();
    let running = Arc::new(AtomicBool::new(false));
    assert!(queue.start(CloneItem {
        cancel: running.clone(),
    }));
    let (panel, got) = open(&main);
    set_text(&panel, "https://github.com/o/r");
    panel.cancel.emit_clicked();
    assert!(!panel.window.is_visible(), "Cancel closes the panel");
    assert!(got.borrow().is_empty(), "closing does not clone");
    assert!(
        !running.load(Ordering::SeqCst),
        "the running clone is not cancelled"
    );
    assert!(queue.busy(), "the queue keeps going");
}

#[gtk::test]
fn clone_panel_is_non_modal() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _) = open(&main);
    assert!(!panel.window.is_modal());
    let content = main.child().expect("main content");
    assert!(
        content.is_sensitive() && content.can_target(),
        "main window stays interactive"
    );
}

/// Focusable widgets in tree order (GTK's Tab order with no overrides).
/// Real Tab traversal is not reliable under broadway, so this walks the
/// tree the way GTK's default focus chain does.
fn tab_chain(root: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    if !root.is_visible() || !root.is_sensitive() {
        return;
    }
    if root.is_focusable() && root.can_focus() {
        out.push(root.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        tab_chain(&widget, out);
        child = widget.next_sibling();
    }
}

#[gtk::test]
fn clone_panel_tab_order_box_cancel_clone() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _) = open(&main);
    set_text(&panel, "https://github.com/o/r");
    let mut chain = Vec::new();
    let content = panel
        .cancel
        .parent()
        .and_then(|row| row.parent())
        .expect("panel content");
    tab_chain(&content, &mut chain);
    assert_eq!(
        chain,
        [
            panel.view.clone().upcast::<gtk::Widget>(),
            panel.cancel.clone().upcast(),
            panel.clone.clone().upcast(),
        ],
        "Tab: box, Cancel, Clone"
    );
}
