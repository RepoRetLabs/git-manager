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
    let panel = present_clone_panel(
        parent,
        |_| None,
        move |repos| sink.borrow_mut().extend(repos),
    );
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
fn clone_panel_queues_every_url_and_stays_open() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    set_text(&panel, "https://github.com/o/a\n\nhttps://github.com/o/b\n");
    panel.clone.emit_clicked();
    let slugs: Vec<String> = got.borrow().iter().map(GithubRepoRef::slug).collect();
    assert_eq!(slugs, ["o/a", "o/b"], "every line, in line order");
    assert!(panel.window.is_visible(), "the panel stays open");
    assert!(!panel.error.is_visible());
    assert_eq!(panel.view.buffer().char_count(), 0, "the box clears");
    assert!(!panel.clone.is_sensitive(), "nothing left to submit");
}

#[gtk::test]
fn clone_panel_flags_duplicate_existing_and_queued() {
    let known = |repo: &GithubRepoRef| match repo.name.as_str() {
        "queued" => Some(Known::Queued),
        "cloned" => Some(Known::Cloned),
        _ => None,
    };
    let submit = |text: &str| clone_submit(text, &known);
    assert_eq!(
        submit("https://github.com/o/a\n\nhttps://github.com/O/A.git"),
        Err(("Line 3 repeats line 1.".to_string(), 3))
    );
    assert_eq!(
        submit("https://github.com/o/a\nhttps://github.com/o/queued"),
        Err(("Line 2 is already in the queue.".to_string(), 2))
    );
    assert_eq!(
        submit("https://github.com/o/cloned"),
        Err(("Line 1 is already cloned.".to_string(), 1))
    );
    assert_eq!(
        submit("not a url\nhttps://github.com/o/queued"),
        Err(("Line 1 is not a GitHub repository URL.".to_string(), 1)),
        "URL errors first"
    );
    assert_eq!(
        submit("https://github.com/o/a").map(|repos| repos.len()),
        Ok(1)
    );
}

fn seed_source(dir: &std::path::Path) {
    let repo = git2::Repository::init(dir).expect("init");
    std::fs::write(dir.join("keep.txt"), b"yes").expect("file");
    let mut index = repo.index().expect("index");
    index
        .add_path(std::path::Path::new("keep.txt"))
        .expect("add");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("T", "t@example.test").expect("sig");
    repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
        .expect("commit");
}

/// Sources under `src/{name}` (`bad` has none), clones under `dst/{name}`.
fn queue_panel(main: &gtk::Window, src: &std::path::Path, dst: &std::path::Path) -> Rc<PanelQueue> {
    for name in ["a", "c"] {
        let dir = src.join(name);
        std::fs::create_dir(&dir).expect("dir");
        seed_source(&dir);
    }
    let (from, to) = (src.to_path_buf(), dst.to_path_buf());
    let to_check = to.clone();
    let bound = present_queue_panel(
        main,
        Rc::new(RefCell::new(CloneQueue::default())),
        CloneSource {
            url_for: Box::new(move |slug| {
                let name = slug.rsplit('/').next().unwrap_or(slug);
                format!("file://{}", from.join(name).display())
            }),
            dest_for: Box::new(move |slug| to.join(slug.rsplit('/').next().unwrap_or(slug))),
        },
        move |repo| to_check.join(&repo.name).exists(),
    );
    crate::test_support::track_window(&bound.panel.window);
    bound
}

fn run_until(done: impl Fn() -> bool) {
    let context = glib::MainContext::default();
    let start = std::time::Instant::now();
    while !done() {
        assert!(
            start.elapsed() < Duration::from_secs(30),
            "queue did not drain"
        );
        context.iteration(false);
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[gtk::test]
fn queue_clones_in_order_and_keeps_the_failed_row() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (src, dst) = (
        tempfile::tempdir().expect("src"),
        tempfile::tempdir().expect("dst"),
    );
    let bound = queue_panel(&main, src.path(), dst.path());
    set_text(
        &bound.panel,
        "https://github.com/o/a\nhttps://github.com/o/bad\nhttps://github.com/o/c",
    );
    bound.panel.clone.emit_clicked();
    assert!(bound.panel.rows.is_visible(), "rows show while queued");
    assert_eq!(row_texts(&bound.panel)[0], ["o/a", "Cloning…", ""]);
    assert_eq!(row_texts(&bound.panel)[1], ["o/bad", "Waiting", ""]);
    run_until(|| !bound.queue.borrow().busy());
    assert!(dst.path().join("a").join(".git").exists());
    assert!(
        dst.path().join("c").join(".git").exists(),
        "the failure did not stop the rest"
    );
    assert!(!dst.path().join("bad").exists());
    let rows = row_texts(&bound.panel);
    assert_eq!(
        rows.len(),
        1,
        "cloned rows leave; the failed one stays: {rows:?}"
    );
    assert_eq!(rows[0][0], "o/bad");
    assert!(rows[0][1].starts_with("Couldn't clone: "), "{rows:?}");
    assert_eq!(rows[0][2], ROW_RETRY);
    set_text(&bound.panel, "https://github.com/o/a");
    bound.panel.clone.emit_clicked();
    assert_eq!(bound.panel.error.label(), "Line 1 is already cloned.");
}

#[gtk::test]
fn clone_panel_ignores_second_submit_while_queued() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (src, dst) = (
        tempfile::tempdir().expect("src"),
        tempfile::tempdir().expect("dst"),
    );
    let bound = queue_panel(&main, src.path(), dst.path());
    set_text(&bound.panel, "https://github.com/o/a");
    bound.panel.clone.emit_clicked();
    bound.panel.clone.emit_clicked();
    assert_eq!(
        bound.batch.borrow().rows().len(),
        1,
        "the cleared box adds nothing"
    );
    set_text(&bound.panel, "https://github.com/o/a");
    bound.panel.clone.emit_clicked();
    assert_eq!(bound.panel.error.label(), "Line 1 is already in the queue.");
    set_text(&bound.panel, "https://github.com/o/c");
    bound.panel.clone.emit_clicked();
    assert_eq!(
        bound.batch.borrow().rows().len(),
        2,
        "a new URL appends (L134)"
    );
    run_until(|| !bound.queue.borrow().busy());
}

#[gtk::test]
fn row_x_cancels_only_that_row() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (src, dst) = (
        tempfile::tempdir().expect("src"),
        tempfile::tempdir().expect("dst"),
    );
    let bound = queue_panel(&main, src.path(), dst.path());
    set_text(
        &bound.panel,
        "https://github.com/o/a\nhttps://github.com/o/c",
    );
    bound.panel.clone.emit_clicked();
    let x = row_button(&bound.panel, 1);
    assert_eq!(x.tooltip_text().as_deref(), Some(ROW_CANCEL_TIP));
    x.emit_clicked();
    assert_eq!(row_texts(&bound.panel).len(), 1, "the waiting row leaves");
    run_until(|| !bound.queue.borrow().busy());
    assert!(dst.path().join("a").exists());
    assert!(!dst.path().join("c").exists(), "the X'd row never cloned");
}

fn row_button(panel: &ClonePanel, index: i32) -> gtk::Button {
    let row = panel.rows.row_at_index(index).expect("row");
    row.child()
        .and_then(|line| line.last_child())
        .and_downcast::<gtk::Button>()
        .expect("button")
}

fn row_texts(panel: &ClonePanel) -> Vec<[String; 3]> {
    let mut out = Vec::new();
    let mut index = 0;
    while let Some(row) = panel.rows.row_at_index(index) {
        let line = row.child().expect("line");
        let name = line
            .first_child()
            .and_downcast::<gtk::Label>()
            .expect("name");
        let state = name
            .next_sibling()
            .and_downcast::<gtk::Label>()
            .expect("state");
        let button = row_button(panel, index);
        out.push([
            name.label().to_string(),
            state.label().to_string(),
            button.label().map(|l| l.to_string()).unwrap_or_default(),
        ]);
        index += 1;
    }
    out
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
