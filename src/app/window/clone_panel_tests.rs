use std::cell::RefCell;
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};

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

/// Answers by repository name: `gone` and `gone2` 404, `busy` the rate
/// limit, `down` no network, anything else public. Never opens a socket.
/// A gated fake waits for one message per call.
#[derive(Default)]
struct Fake {
    urls: Mutex<Vec<String>>,
    gate: Option<Mutex<mpsc::Receiver<()>>>,
}

impl crate::github::AnonymousLookup for Fake {
    fn get_anonymous(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        if let Some(gate) = &self.gate {
            let _ = gate.lock().expect("gate").recv();
        }
        self.urls.lock().expect("urls").push(url.to_string());
        let full = url.trim_start_matches("https://api.github.com/repos/");
        let answer = |status, remaining, body: String| {
            Ok(crate::github::AnonResponse {
                status,
                rate_limit_remaining: remaining,
                body,
            })
        };
        match full.rsplit('/').next().unwrap_or_default() {
            "gone" | "gone2" => answer(404, Some(50), "{}".into()),
            "busy" => answer(403, Some(0), "{}".into()),
            "down" => Err(crate::github::GitHubError::Transport("offline".into())),
            _ => answer(
                200,
                Some(50),
                format!(r#"{{"full_name":"{full}","private":false}}"#),
            ),
        }
    }

    fn get_anonymous_no_redirect(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        self.get_anonymous(url)
    }
}

fn gated() -> (Arc<Fake>, mpsc::Sender<()>) {
    let (tx, rx) = mpsc::channel();
    let fake = Fake {
        gate: Some(Mutex::new(rx)),
        ..Fake::default()
    };
    (Arc::new(fake), tx)
}

fn open(parent: &gtk::Window) -> (Rc<ClonePanel>, Rc<RefCell<Vec<GithubRepoRef>>>) {
    open_with(parent, Arc::new(Fake::default()))
}

fn open_with(
    parent: &gtk::Window,
    lookup: Arc<Fake>,
) -> (Rc<ClonePanel>, Rc<RefCell<Vec<GithubRepoRef>>>) {
    let got = Rc::new(RefCell::new(Vec::new()));
    let sink = got.clone();
    let panel = present_clone_panel(
        parent,
        |_| None,
        lookup,
        move |repos| sink.borrow_mut().extend(repos),
        true,
    );
    crate::test_support::track_window(&panel.window);
    (panel, got)
}

fn set_text(panel: &ClonePanel, text: &str) {
    panel.view.buffer().set_text(text);
    // The dialog inserts the add row on idle. Finish it here so the
    // assertion does not wait for the main loop.
    panel.finish_add_row();
}

/// Press Clone and wait for the public check to finish.
fn submit(panel: &ClonePanel) {
    panel.clone.emit_clicked();
    run_until(|| !panel.checking());
}

/// The gutter number labels, one per buffer line.
fn gutter_labels(panel: &ClonePanel) -> Vec<gtk::Label> {
    let mut out = Vec::new();
    let mut child = panel.gutter.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        let label = widget
            .downcast::<gtk::Overlay>()
            .ok()
            .and_then(|row| row.child())
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .expect("gutter number");
        out.push(label);
    }
    out
}

fn add_icon_visible(panel: &ClonePanel, line: usize) -> bool {
    let mut child = panel.gutter.first_child();
    let mut index = 0usize;
    while let Some(widget) = child {
        if index == line {
            let Some(row) = widget.downcast_ref::<gtk::Overlay>() else {
                return false;
            };
            let mut inner = row.first_child();
            while let Some(widget) = inner {
                if let Some(image) = widget.downcast_ref::<gtk::Image>() {
                    return image.icon_name().as_deref() == Some("list-add-symbolic")
                        && image.property::<bool>("visible");
                }
                inner = widget.next_sibling();
            }
            return false;
        }
        index += 1;
        child = widget.next_sibling();
    }
    false
}

fn gutter_numbers(panel: &ClonePanel) -> String {
    let numbers: Vec<String> = gutter_labels(panel)
        .iter()
        .map(|label| label.label().to_string())
        .collect();
    numbers.join("\n")
}

/// Buffer lines (1-based) whose gutter number has the `error` class.
fn red_lines(panel: &ClonePanel) -> Vec<usize> {
    gutter_labels(panel)
        .iter()
        .enumerate()
        .filter(|(_, label)| label.has_css_class("error"))
        .map(|(index, _)| index + 1)
        .collect()
}

fn cursor_line(panel: &ClonePanel) -> i32 {
    let buffer = panel.view.buffer();
    buffer.iter_at_mark(&buffer.get_insert()).line()
}

fn place_line(panel: &ClonePanel, line: i32) {
    let buffer = panel.view.buffer();
    let iter = buffer
        .iter_at_line(line)
        .unwrap_or_else(|| buffer.end_iter());
    buffer.place_cursor(&iter);
}

fn line_mark_on(panel: &ClonePanel, line: usize) -> bool {
    let mut child = panel.marks.first_child();
    let mut index = 0usize;
    while let Some(widget) = child {
        if index == line {
            return widget
                .first_child()
                .and_then(|child| child.downcast::<gtk::Image>().ok())
                .is_some_and(|image| image.property::<bool>("visible"));
        }
        index += 1;
        child = widget.next_sibling();
    }
    false
}

#[test]
fn clone_panel_gutter_numbers_non_empty_lines() {
    assert_eq!(gutter_text(""), "");
    assert_eq!(gutter_text("a\n\n  \nb\nc"), "1\n\n\n2\n3");
    assert_eq!(gutter_text("a\n"), "1\n");
    assert_eq!(add_row_index(""), Some(0));
    assert_eq!(add_row_index("a"), None);
    assert_eq!(add_row_index("a\n"), Some(1));
    assert_eq!(add_row_index("a\n\nb"), None);
    assert_eq!(add_row_index("a\n\nb\n"), Some(3));
    assert_eq!(add_row_index(" \n\t\n"), Some(2));
}

#[test]
fn clone_panel_keys_follow_the_spec() {
    assert_eq!(
        panel_key(Key::Return, true, true, false),
        PanelKey::Clone,
        "Ctrl+Enter in box"
    );
    assert_eq!(
        panel_key(Key::KP_Enter, true, false, false),
        PanelKey::Clone
    );
    assert_eq!(
        panel_key(Key::Return, false, true, false),
        PanelKey::Pass,
        "Enter in box = newline"
    );
    assert_eq!(
        panel_key(Key::Return, false, false, false),
        PanelKey::Clone,
        "Enter outside box"
    );
    assert_eq!(
        panel_key(Key::Return, false, false, true),
        PanelKey::Pass,
        "Enter on the clock opens the month"
    );
    assert_eq!(
        panel_key(Key::Return, true, false, true),
        PanelKey::Clone,
        "Ctrl+Enter still clones from the clock"
    );
    assert_eq!(panel_key(Key::Escape, false, true, false), PanelKey::Close);
    assert_eq!(panel_key(Key::Tab, false, true, false), PanelKey::Pass);
    assert_eq!(
        panel_tab(PanelSlot::Box, false, true, true),
        PanelSlot::Depth
    );
    assert_eq!(
        panel_tab(PanelSlot::Depth, false, true, true),
        PanelSlot::Clock
    );
    assert_eq!(
        panel_tab(PanelSlot::Clock, false, true, true),
        PanelSlot::Cancel
    );
    assert_eq!(
        panel_tab(PanelSlot::Cancel, false, true, true),
        PanelSlot::Clone
    );
    assert_eq!(
        panel_tab(PanelSlot::Clone, false, true, true),
        PanelSlot::Box
    );
    assert_eq!(
        panel_tab(PanelSlot::Box, true, true, true),
        PanelSlot::Clone,
        "Shift+Tab from the box wraps to Clone"
    );
    assert_eq!(
        panel_tab(PanelSlot::Box, false, false, false),
        PanelSlot::Cancel,
        "inactive history controls are skipped"
    );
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
    assert_eq!(gutter_numbers(&panel), "");
    assert!(add_icon_visible(&panel, 0), "the empty box is the add row");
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
    assert_eq!(gutter_numbers(&panel), "\n\n");
    set_text(&panel, "\nhttps://github.com/o/r");
    assert!(panel.clone.is_sensitive());
    assert_eq!(gutter_numbers(&panel), "\n1\n");
    assert!(add_icon_visible(&panel, 2), "the add row has no number");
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
    submit(&panel);
    let slugs: Vec<String> = got.borrow().iter().map(GithubRepoRef::slug).collect();
    assert_eq!(slugs, ["o/a", "o/b"], "every line, in line order");
    assert!(panel.window.is_visible(), "the panel stays open");
    assert!(!panel.error.is_visible());
    assert_eq!(panel.view.buffer().char_count(), 0, "the box clears");
    assert!(!panel.clone.is_sensitive(), "nothing left to submit");
}

#[test]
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
        Arc::new(Fake::default()),
        move |repo| to_check.join(&repo.name).exists(),
        true,
    );
    crate::test_support::track_window(&bound.panel.window);
    bound
}

fn run_until(done: impl Fn() -> bool) {
    crate::test_support::pump_until_for(|| "queue drains".to_string(), 30_000, done);
}

#[gtk::test]
fn clone_refuses_existing_staging_without_deleting_it() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let src = tempfile::tempdir().expect("src");
    let dst = tempfile::tempdir().expect("dst");
    let staging = dst.path().join(".gm-clone-a");
    std::fs::create_dir(&staging).expect("existing staging directory");
    let keep = staging.join("keep");
    std::fs::write(&keep, b"user data").expect("existing file");
    let bound = queue_panel(&main, src.path(), dst.path());
    set_text(&bound.panel, "https://github.com/o/a");
    submit(&bound.panel);
    run_until(|| !bound.queue.borrow().busy());
    assert!(
        keep.exists(),
        "cloning deleted an existing staging directory"
    );
    assert!(!dst.path().join("a").exists(), "clone was not refused");
    let rows = row_texts(&bound.panel);
    assert_eq!(rows.len(), 1);
    assert!(rows[0][1].contains("staging"), "{rows:?}");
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
    submit(&bound.panel);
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
    for name in ["a", "bad", "c"] {
        assert!(
            !dst.path().join(format!(".gm-clone-{name}")).exists(),
            "clone left its empty staging directory for {name}"
        );
    }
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
    submit(&bound.panel);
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
    submit(&bound.panel);
    assert!(
        bound.batch.borrow().holds("o/c"),
        "a new URL appends (L134); o/a may finish during the check"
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
    submit(&bound.panel);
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
    let view_at = chain
        .iter()
        .position(|widget| widget == panel.view.upcast_ref::<gtk::Widget>())
        .expect("box");
    let depth_widget = panel.depth.upcast_ref::<gtk::Widget>();
    let depth_at = chain
        .iter()
        .position(|widget| widget == depth_widget || widget.is_ancestor(depth_widget))
        .expect("history depth");
    let clock_widget = panel.clock.upcast_ref::<gtk::Widget>();
    let clock_at = chain
        .iter()
        .position(|widget| widget == clock_widget || widget.is_ancestor(clock_widget))
        .expect("commit days");
    let cancel_at = chain
        .iter()
        .position(|widget| widget == panel.cancel.upcast_ref::<gtk::Widget>())
        .expect("cancel");
    let clone_at = chain
        .iter()
        .position(|widget| widget == panel.clone.upcast_ref::<gtk::Widget>())
        .expect("clone");
    assert!(depth_at < clock_at, "the dropdown sits before the clock");
    assert!(
        view_at < cancel_at && cancel_at < clone_at,
        "Cancel, then Clone"
    );
    let help_row = panel.help.parent().expect("help row");
    assert!(
        panel.depth.is_ancestor(&help_row),
        "history depth is on the help row"
    );
    assert!(
        panel.clock.is_ancestor(&help_row),
        "the clock is on the help row"
    );
    assert!(
        !panel.view.is_ancestor(&help_row),
        "the URL box is not in the side column"
    );
    let mut cursor = panel.view.clone().upcast::<gtk::Widget>();
    let scrolled = loop {
        let parent = cursor.parent().expect("scrolled parent");
        if parent.downcast_ref::<gtk::ScrolledWindow>().is_some() {
            break parent;
        }
        cursor = parent;
    };
    let url_row = scrolled.parent().expect("url row");
    assert!(
        url_row
            .first_child()
            .is_some_and(|child| child.next_sibling().is_none()),
        "the URL row has no side column"
    );
}

#[test]
fn history_depth_steps_and_idle_rule() {
    assert_eq!(
        HISTORY_DEPTH_LABELS,
        ["0", "5", "10", "20", "50", "100", "All"]
    );
    assert_eq!(history_depth_choice(0), Some(0));
    assert_eq!(history_depth_choice(1), Some(5));
    assert_eq!(history_depth_choice(3), Some(20));
    assert_eq!(history_depth_choice(5), Some(100));
    assert_eq!(history_depth_choice(6), None);
    assert_eq!(history_depth_choice(u32::MAX), Some(0));
    assert_eq!(history_depth_index(Some(0)), 0);
    assert_eq!(history_depth_index(Some(5)), 1);
    assert_eq!(history_depth_index(Some(7)), 0);
    assert_eq!(history_depth_index(None), 6);
    assert!(!history_depth_ready(""));
    assert!(!history_depth_ready(" "));
    assert!(!history_depth_ready("https://gitlab.com/o/r"));
    assert!(!history_depth_ready("git@github.com:o/r.git"));
    assert!(history_depth_ready("https://github.com/o/r"));
    assert!(!history_depth_ready("nope"));
}

#[gtk::test]
fn clone_panel_depth_starts_at_zero_and_wakes_for_a_github_url() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    assert_eq!(panel.depth.selected(), 0);
    assert_eq!(panel.history_depth(), Some(0));
    assert!(!panel.depth.is_sensitive(), "idle until a GitHub URL");
    set_text(&panel, "https://gitlab.com/o/r");
    assert!(!panel.depth.is_sensitive());
    set_text(&panel, "https://github.com/o/r");
    assert!(panel.depth.is_sensitive());
    assert_eq!(panel.history_depth(), Some(0));
    panel.depth.set_selected(3);
    assert_eq!(panel.history_depth(), Some(20));
    panel.depth.set_selected(6);
    assert_eq!(panel.history_depth(), None);
    set_text(&panel, "");
    assert!(
        !panel.depth.is_sensitive(),
        "idle again when the URL is gone"
    );
    assert_eq!(panel.history_depth(), None, "All stays selected");
    panel.clone.emit_clicked();
    assert!(got.borrow().is_empty(), "an empty box still does not queue");
}

#[gtk::test]
fn each_line_keeps_its_own_depth_and_mark() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _) = open(&main);
    set_text(&panel, "https://github.com/o/a\n\nhttps://github.com/o/b");
    place_line(&panel, 0);
    assert!(panel.line_no.is_visible());
    assert_eq!(panel.line_no.label().as_str(), "1");
    assert_eq!(panel.plate_line(), Some(0));
    assert!(panel.view.has_css_class("clone-url-lines"));
    assert!(panel.view.pixels_above_lines() > 0);
    assert!(panel.view.pixels_below_lines() > panel.view.pixels_above_lines());
    assert!(gutter_labels(&panel)[0]
        .parent()
        .is_some_and(|row| row.has_css_class("clone-line-active")));
    assert!(!gutter_labels(&panel)[0].has_css_class("clone-line-selected"));
    assert!(panel
        .view
        .buffer()
        .tag_table()
        .lookup("clone-line-selected")
        .is_none());
    assert!(add_icon_visible(&panel, 3));
    assert!(!panel
        .marks
        .first_child()
        .expect("row")
        .has_css_class("clone-line-selected"));
    panel.depth.set_selected(1);
    assert!(line_mark_on(&panel, 0), "depth 5 marks the line");
    assert!(!line_mark_on(&panel, 2));
    assert_eq!(panel.marks.first_child().expect("row").tooltip_text(), None);
    let tip = panel
        .marks
        .first_child()
        .and_then(|row| row.first_child())
        .expect("icon")
        .tooltip_text();
    assert_eq!(tip.as_deref(), Some("Commit history changed"));
    place_line(&panel, 2);
    assert_eq!(panel.line_no.label().as_str(), "2");
    assert_eq!(panel.plate_line(), Some(2));
    assert_eq!(panel.depth.selected(), 0, "a line with no choice shows 0");
    panel.depth.set_selected(6);
    assert!(line_mark_on(&panel, 2), "All marks the line");
    assert!(line_mark_on(&panel, 0));
    place_line(&panel, 1);
    assert_eq!(panel.plate_line(), None, "a blank line has no plate");
    assert!(
        !panel.depth.is_sensitive(),
        "a blank line is not a selection"
    );
    assert!(!panel.clock.is_sensitive());
    assert!(panel.clone.is_sensitive(), "Clone stays available");
    assert!(!panel.line_no.is_visible());
    panel.clock.emit_clicked();
    assert!(
        !shown(&panel.month_popover),
        "an inactive clock does not open"
    );
    panel.depth.set_selected(4);
    place_line(&panel, 0);
    assert_eq!(
        panel.depth.selected(),
        1,
        "the inactive dropdown did not write"
    );
    assert_eq!(
        panel.depth_for(&GithubRepoRef {
            owner: "o".into(),
            name: "a".into(),
        }),
        Some(5)
    );
    assert_eq!(
        panel.depth_for(&GithubRepoRef {
            owner: "o".into(),
            name: "b".into(),
        }),
        None
    );
    let buffer = panel.view.buffer();
    let mut iter = buffer.iter_at_line(2).expect("b");
    buffer.insert(&mut iter, "\n");
    assert!(!line_mark_on(&panel, 2), "the inserted line has no mark");
    assert!(line_mark_on(&panel, 3), "the mark stays on b");
    place_line(&panel, 3);
    assert_eq!(panel.depth.selected(), 6);
    let buffer = panel.view.buffer();
    let mut start = buffer.iter_at_line(3).expect("b");
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    buffer.delete(&mut start, &mut end);
    let mut at = buffer.iter_at_line(3).expect("cleared");
    buffer.insert(&mut at, "https://github.com/o/c");
    place_line(&panel, 3);
    assert_eq!(
        panel.depth.selected(),
        0,
        "a different repository starts at 0"
    );
    assert!(!line_mark_on(&panel, 3));
    place_line(&panel, 0);
    panel.depth.set_selected(0);
    assert!(
        !line_mark_on(&panel, 0),
        "depth 0 with no commit clears the mark"
    );
}

#[gtk::test]
fn clone_panel_add_row_takes_text_and_stays_out_of_clone() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    set_text(
        &panel,
        "https://github.com/o/a\nhttps://github.com/o/b\nhttps://github.com/o/c",
    );
    assert_eq!(gutter_numbers(&panel), "1\n2\n3\n");
    assert!(add_icon_visible(&panel, 3));
    assert!(!add_icon_visible(&panel, 2));
    place_line(&panel, 3);
    assert_eq!(panel.plate_line(), None, "the add row is not a plate");
    assert!(
        !panel.depth.is_sensitive(),
        "the add row is not a history selection"
    );
    assert!(!panel.line_no.is_visible());
    assert!(panel.clone.is_sensitive());
    let buffer = panel.view.buffer();
    let mut iter = buffer.iter_at_line(3).expect("add row");
    buffer.insert(&mut iter, "https://github.com/o/d");
    crate::test_support::pump_until("the add row follows the typed URL", || {
        add_icon_visible(&panel, 4)
    });
    assert_eq!(gutter_numbers(&panel), "1\n2\n3\n4\n");
    assert!(add_icon_visible(&panel, 4));
    assert!(
        panel.depth.is_sensitive(),
        "the new URL is the selected line"
    );
    assert_eq!(panel.line_no.label().as_str(), "4");
    assert_eq!(panel.plate_line(), Some(3));
    let buffer = panel.view.buffer();
    let start = buffer.iter_at_line(3).expect("d");
    let mut end = start;
    end.forward_chars(8);
    buffer.select_range(&start, &end);
    assert!(
        buffer.has_selection(),
        "character selection stays available"
    );
    assert_eq!(panel.plate_line(), Some(3), "the plate stays on the line");
    set_text(&panel, "");
    assert_eq!(panel.view.buffer().char_count(), 0);
    assert!(add_icon_visible(&panel, 0));
    assert_eq!(gutter_labels(&panel).len(), 1);
    panel.clone.emit_clicked();
    assert!(got.borrow().is_empty(), "the add row is not cloned");
}

fn plate_pixel(data: &[u8], stride: usize, x: i32, y: i32) -> [u8; 4] {
    let i = usize::try_from(y).unwrap_or(0) * stride + usize::try_from(x).unwrap_or(0) * 4;
    [
        data[i],
        data.get(i + 1).copied().unwrap_or(0),
        data.get(i + 2).copied().unwrap_or(0),
        data.get(i + 3).copied().unwrap_or(0),
    ]
}

fn plate_dist(a: [u8; 4], b: [u8; 4]) -> i32 {
    (0..3)
        .map(|channel| (i32::from(a[channel]) - i32::from(b[channel])).abs())
        .sum()
}

#[gtk::test]
fn clone_panel_selected_line_keeps_a_dark_text_box() {
    use gtk::gdk::prelude::{PaintableExt, TextureExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let _css = crate::test_support::ScopedCssProvider::new(include_str!(
        "../../../data/theme-selector.css"
    ));
    let main = parent();
    let (panel, _) = open(&main);
    set_text(&panel, "https://github.com/o/a");
    place_line(&panel, 0);
    panel.depth.set_selected(1);
    let view = &panel.view;
    crate::test_support::pump_until("the URL box has a size", || {
        view.width() > 200
            && view.height() > 40
            && panel.marks.width() >= 22
            && view
                .buffer()
                .iter_at_line(0)
                .is_some_and(|iter| view.line_yrange(&iter).1 > 20)
    });
    let width = view.width();
    let iter = view.buffer().iter_at_line(0).expect("line");
    let (buf_y, line_h) = view.line_yrange(&iter);
    let above = view.pixels_above_lines();
    let below = view.pixels_below_lines();
    let gap = below - above;
    let glyph = line_h - above - below;
    assert!(above >= 4, "the row is taller than the text");
    assert!(gap >= 6, "a dark gap sits under the row");
    assert!(glyph > 8, "the text line has a height");
    let (_, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, buf_y);
    let pad_y = y + above / 2;
    let text_y = y + above + glyph / 2;
    let gap_y = y + line_h - gap / 2;
    let next = view.buffer().iter_at_line(1).expect("add row");
    let (next_buf, _) = view.line_yrange(&next);
    let (_, next_y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, 0, next_buf);
    assert!(next_y + above < view.height(), "the add row is in the box");
    let widget = view.upcast_ref::<gtk::Widget>();
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(view.height()));
    let node = snapshot.to_node().expect("drawn URL box");
    let renderer = widget
        .native()
        .and_then(|native| native.renderer())
        .expect("renderer");
    let viewport = gtk::graphene::Rect::new(0.0, 0.0, width as f32, view.height() as f32);
    let texture = renderer.render_texture(&node, Some(&viewport));
    let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
    downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let data = bytes.as_ref();
    let stride = stride as usize;
    let scale_x = texture.width() as f32 / width as f32;
    let scale_y = texture.height() as f32 / view.height() as f32;
    let at = |x: i32, y: i32| {
        plate_pixel(
            data,
            stride,
            (x as f32 * scale_x) as i32,
            (y as f32 * scale_y) as i32,
        )
    };
    let gutter_w = panel.gutter.width().max(1);
    let text_x = gutter_w + 8;
    let shoulder = [at(4, pad_y), at(text_x, pad_y), at(width / 2, pad_y)];
    for (index, sample) in shoulder.iter().enumerate().skip(1) {
        let gap = plate_dist(shoulder[0], *sample);
        assert!(
            gap < 40,
            "the accent band breaks at sample {index}: {shoulder:?}"
        );
    }
    #[allow(deprecated)]
    let accent = view
        .style_context()
        .lookup_color("accent_bg_color")
        .expect("accent");
    let solid = [
        (accent.red() * 255.0).round() as u8,
        (accent.green() * 255.0).round() as u8,
        (accent.blue() * 255.0).round() as u8,
        255,
    ];
    let typed = at(width / 2, text_y);
    let between = at(width / 2, gap_y);
    let add_pad = at(width / 2, next_y + above / 2);
    assert!(
        plate_dist(shoulder[2], solid) < 50,
        "the row shoulder is the Files accent: {:?} vs {solid:?}",
        shoulder[2]
    );
    assert!(
        plate_dist(typed, solid) > 80,
        "the URL sits on the accent: {typed:?} vs {solid:?}"
    );
    assert!(
        plate_dist(typed, between) < 40,
        "the URL field does not match the dark gap: {typed:?} vs {between:?}"
    );
    assert!(
        plate_dist(add_pad, solid) > 80,
        "the add row is painted: {add_pad:?}"
    );
    let clock = panel.marks.compute_bounds(view).expect("clock gutter");
    let beside = at(clock.x() as i32 + 4, text_y);
    let field_edge = at(clock.x() as i32 - 4, text_y);
    assert!(
        clock.width() >= 22.0,
        "the clock gutter has room beside the text box"
    );
    assert!(
        plate_dist(beside, solid) < 50,
        "the gap beside the clock is not accent: {beside:?}"
    );
    assert!(
        plate_dist(field_edge, solid) > 80,
        "the text box runs into the clock: {field_edge:?}"
    );
}

#[test]
fn clone_check_copy_follows_the_approved_wording() {
    use PublicCheck::{NotPublic, RateLimited, Unreachable};
    let public = || {
        PublicCheck::Public(GithubRepoRef {
            owner: "o".into(),
            name: "a".into(),
        })
    };
    assert_eq!(
        check_copy(&[(3, NotPublic), (4, public()), (5, NotPublic)]),
        Some((
            "Lines 3 and 5 can't be found or aren't public.".to_string(),
            vec![3, 5]
        ))
    );
    assert_eq!(
        check_copy(&[(2, NotPublic), (4, NotPublic), (5, NotPublic)]).map(|(copy, _)| copy),
        Some("Lines 2, 4 and 5 can't be found or aren't public.".to_string()),
        "no Oxford comma"
    );
    assert_eq!(
        check_copy(&[(1, RateLimited), (2, Unreachable("x".into()))]),
        Some((
            "GitHub is limiting checks right now. Try again in a few minutes.".to_string(),
            Vec::new()
        ))
    );
    assert_eq!(
        check_copy(&[(1, public()), (2, Unreachable("x".into()))]),
        Some((
            "Couldn't reach GitHub. Check your connection and try again.".to_string(),
            Vec::new()
        ))
    );
    assert_eq!(
        check_copy(&[(1, RateLimited), (2, NotPublic)]).map(|(_, bad)| bad),
        Some(vec![2]),
        "a line GitHub answered for comes first"
    );
    assert_eq!(check_copy(&[(1, public())]), None);
}

#[gtk::test]
fn clone_panel_private_lines_turn_red_and_nothing_queues() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let fake = Arc::new(Fake::default());
    let (panel, got) = open_with(&main, fake.clone());
    let text = "https://github.com/o/a\nhttps://github.com/o/gone\n\nhttps://github.com/o/gone2";
    set_text(&panel, text);
    submit(&panel);
    assert_eq!(
        panel.error.label(),
        "Lines 2 and 4 can't be found or aren't public."
    );
    assert!(panel.error.is_visible());
    assert_eq!(red_lines(&panel), [2, 4], "only the bad numbers");
    assert!(gutter_labels(&panel)[0].has_css_class("dim-label"));
    assert_eq!(cursor_line(&panel), 1, "cursor at the first bad line");
    assert!(
        got.borrow().is_empty(),
        "nothing queues until every line passes"
    );
    assert_eq!(
        panel.view.buffer().line_count(),
        5,
        "the box keeps the text and one add row"
    );
    assert_eq!(
        fake.urls.lock().expect("urls").as_slice(),
        [
            "https://api.github.com/repos/o/a",
            "https://api.github.com/repos/o/gone",
            "https://api.github.com/repos/o/gone2",
        ]
    );
    set_text(&panel, "https://github.com/o/a");
    assert!(red_lines(&panel).is_empty(), "red clears on an edit");
    assert!(!panel.error.is_visible());
}

#[gtk::test]
fn clone_panel_bad_url_number_turns_red() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let fake = Arc::new(Fake::default());
    let (panel, _) = open_with(&main, fake.clone());
    set_text(&panel, "https://github.com/o/a\nnope\n\ngit@github.com:o/b");
    panel.clone.emit_clicked();
    assert_eq!(red_lines(&panel), [2, 4]);
    assert!(!panel.checking(), "URL errors need no network");
    assert!(fake.urls.lock().expect("urls").is_empty());
}

#[gtk::test]
fn clone_panel_rate_limit_and_network_copy() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, got) = open(&main);
    set_text(&panel, "https://github.com/o/busy");
    submit(&panel);
    assert_eq!(panel.error.label(), RATE_LIMITED_COPY);
    assert!(red_lines(&panel).is_empty(), "not the line's fault");
    set_text(&panel, "https://github.com/o/down");
    submit(&panel);
    assert_eq!(panel.error.label(), UNREACHABLE_COPY);
    assert!(red_lines(&panel).is_empty());
    assert!(got.borrow().is_empty());
}

#[gtk::test]
fn clone_panel_spinner_keeps_clone_width_while_checking() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (fake, release) = gated();
    let (panel, got) = open_with(&main, fake.clone());
    set_text(&panel, "https://www.github.com/o/a");
    run_until(|| panel.clone.width() > 0);
    let width = panel.clone.width();
    panel.clone.emit_clicked();
    assert!(panel.checking());
    assert_eq!(
        panel.clone.child().as_ref(),
        Some(panel.spinner.upcast_ref::<gtk::Widget>()),
        "the spinner replaces the label"
    );
    assert_eq!(panel.spinner.width_request(), 16);
    assert_eq!(panel.clone.size_request().0, width, "Clone keeps its width");
    panel.clone.emit_clicked();
    release.send(()).expect("release");
    release
        .send(())
        .expect("a spare release for any second check");
    run_until(|| !panel.checking());
    crate::test_support::pump_for(200);
    assert_eq!(
        fake.urls.lock().expect("urls").len(),
        1,
        "a second press while checking runs no second check"
    );
    assert_eq!(panel.clone.label().as_deref(), Some("Clone"));
    assert_eq!(panel.clone.size_request(), (-1, -1));
    let slugs: Vec<String> = got.borrow().iter().map(GithubRepoRef::slug).collect();
    assert_eq!(slugs, ["o/a"], "www.github.com is accepted");
}

#[gtk::test]
fn clone_panel_edit_while_checking_drops_the_result() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (fake, release) = gated();
    let (panel, got) = open_with(&main, fake);
    set_text(&panel, "https://github.com/o/gone");
    panel.clone.emit_clicked();
    assert!(panel.checking());
    set_text(&panel, "https://github.com/o/a");
    assert!(!panel.checking(), "an edit stops the spinner");
    assert_eq!(panel.clone.label().as_deref(), Some("Clone"));
    release.send(()).expect("release");
    crate::test_support::pump_for(300);
    assert!(!panel.error.is_visible(), "the late answer is dropped");
    assert!(red_lines(&panel).is_empty());
    assert!(got.borrow().is_empty());
    assert_eq!(
        panel.view.buffer().line_count(),
        2,
        "the URL and the add row"
    );
}

#[gtk::test]
fn paint_gutter_reuses_existing_labels_on_same_line_edit() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _got) = open(&main);
    set_text(&panel, "https://github.com/o/a");
    let first = gutter_labels(&panel);
    assert_eq!(first.len(), 2);
    set_text(&panel, "https://github.com/o/abcdef");
    let second = gutter_labels(&panel);
    assert_eq!(second.len(), 2);
    assert_eq!(
        first[0], second[0],
        "same-line edit reuses the existing gutter label widget"
    );
}

#[test]
fn calendar_repo_and_month_math() {
    assert!(calendar_repo("").is_none());
    assert!(calendar_repo("https://gitlab.com/o/r").is_none());
    let repo = calendar_repo("nope\nhttps://github.com/o/r\nhttps://github.com/acme/app")
        .expect("first url");
    assert_eq!(repo.slug(), "o/r");
    assert_eq!(month_title(2026, 12).as_deref(), Some("December 2026"));
    assert!(month_title(2026, 13).is_none());
    assert_eq!(days_in_month(2024, 2), 29);
    assert_eq!(days_in_month(2026, 2), 28);
    assert_eq!(days_in_month(2026, 4), 30);
    assert_eq!(shift_month(2026, 12, 1), Some((2027, 1)));
    assert_eq!(shift_month(2026, 1, -1), Some((2025, 12)));
    assert_eq!(shift_month(1, 1, -1), None);
    assert_eq!(shift_month(9999, 12, 1), None);
    let (since, until) = day_bounds(2026, 12, 3).expect("day");
    assert!(since.contains("2026-12-"));
    assert_ne!(since, until);
    assert!(day_bounds(2026, 12, 32).is_none());
}

fn shown(widget: &impl gtk::glib::prelude::ObjectExt) -> bool {
    widget.property::<bool>("visible")
}

fn local_noon(year: i32, month: i32, day: i32) -> String {
    gtk::glib::DateTime::from_local(year, month, day, 12, 0, 0.0)
        .expect("local")
        .to_utc()
        .expect("utc")
        .format_iso8601()
        .expect("stamp")
        .to_string()
}

fn commit_json(date: &str) -> String {
    format!(r#"{{"commit":{{"committer":{{"date":"{date}"}}}}}}"#)
}

fn commits_json(dates: &[String]) -> String {
    format!("[{}]", dates.join(","))
}

struct HoldLookup {
    pending: Mutex<
        std::collections::VecDeque<(
            String,
            mpsc::Sender<Result<crate::github::AnonResponse, crate::github::GitHubError>>,
        )>,
    >,
}

impl crate::github::AnonymousLookup for HoldLookup {
    fn get_anonymous(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        let (tx, rx) = mpsc::channel();
        self.pending
            .lock()
            .expect("pending")
            .push_back((url.to_string(), tx));
        rx.recv()
            .unwrap_or(Err(crate::github::GitHubError::Transport("stopped".into())))
    }

    fn get_anonymous_no_redirect(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        self.get_anonymous(url)
    }
}

fn wait_request(
    lookup: &HoldLookup,
) -> (
    String,
    mpsc::Sender<Result<crate::github::AnonResponse, crate::github::GitHubError>>,
) {
    crate::test_support::pump_until_for(
        || "month request".to_string(),
        5_000,
        || !lookup.pending.lock().expect("pending").is_empty(),
    );
    lookup
        .pending
        .lock()
        .expect("pending")
        .pop_front()
        .expect("request")
}

fn answer(
    tx: &mpsc::Sender<Result<crate::github::AnonResponse, crate::github::GitHubError>>,
    status: u16,
    body: &str,
) {
    tx.send(Ok(crate::github::AnonResponse {
        status,
        rate_limit_remaining: Some(40),
        body: body.to_string(),
    }))
    .expect("answer");
}

fn dot_on(panel: &ClonePanel, day: u8) -> bool {
    panel
        .month_dot(day)
        .is_some_and(|dot| shown(&dot) && dot.has_css_class("files-row-change-dot"))
}

#[gtk::test]
fn clock_marks_commit_days_and_does_not_clone() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let lookup = Arc::new(HoldLookup {
        pending: Mutex::new(std::collections::VecDeque::new()),
    });
    let got = Rc::new(RefCell::new(Vec::new()));
    let sink = got.clone();
    let panel = present_clone_panel(
        &*main,
        |_| None,
        lookup.clone(),
        move |repos| sink.borrow_mut().extend(repos),
        true,
    );
    crate::test_support::track_window(&panel.window);
    assert!(!panel.clock.is_sensitive(), "idle until a GitHub URL");
    assert_eq!(panel.clock.parent(), panel.depth.parent(), "same URL row");
    assert!(panel.month_popover.has_css_class("snapshot-month"));
    set_text(&panel, "https://gitlab.com/o/r");
    assert!(!panel.clock.is_sensitive());
    set_text(
        &panel,
        "nope\nhttps://github.com/o/r\nhttps://github.com/acme/app",
    );
    assert!(
        panel.clock.is_sensitive(),
        "the cursor is on the last public URL"
    );
    let buffer = panel.view.buffer();
    buffer.place_cursor(&buffer.iter_at_line(1).expect("o/r"));
    assert!(panel.clock.is_sensitive());
    let now = gtk::glib::DateTime::now_local().expect("now");
    let (year, month) = (now.year(), now.month());
    panel.clock.emit_clicked();
    assert!(shown(&panel.month_popover), "the clock opens the month");
    assert_eq!(
        panel.month_title.label().as_str(),
        month_title(year, month).expect("title")
    );
    let (url, tx) = wait_request(&lookup);
    assert!(
        url.contains("/repos/o/r") && !url.contains("/commits?"),
        "{url}"
    );
    assert!(!url.contains("/repos/acme/app"), "the first URL only");
    answer(&tx, 200, r#"{"private":false,"default_branch":"trunk"}"#);
    let (url, tx) = wait_request(&lookup);
    let (since, until) = month_bounds(year, month).expect("bounds");
    let expected = crate::github::month_commits_url(
        &GithubRepoRef {
            owner: "o".into(),
            name: "r".into(),
        },
        "trunk",
        &since,
        &until,
        1,
    )
    .expect("commits url");
    assert_eq!(url, expected);
    let day3 = local_noon(year, month, 3);
    assert_eq!(
        local_day_in_month(&day3, year, month),
        Some(3),
        "stamp {day3} stays on day 3"
    );
    answer(&tx, 200, &commits_json(&vec![commit_json(&day3); 100]));
    let panel_state = panel.clone();
    crate::test_support::pump_until_for(
        move || {
            format!(
                "dot3 {} spinner {} error {} label {}",
                dot_on(&panel_state, 3),
                shown(&panel_state.month_spinner),
                shown(&panel_state.month_error),
                panel_state.month_error.label()
            )
        },
        3_000,
        {
            let panel = panel.clone();
            move || dot_on(&panel, 3) && shown(&panel.month_spinner)
        },
    );
    assert!(!dot_on(&panel, 4), "a later page has not arrived");
    assert!(!shown(&panel.month_error));
    assert!(!shown(&panel.error), "a loading month is not a clone error");
    let (url, tx) = wait_request(&lookup);
    assert!(url.contains("page=2"), "{url}");
    let day4 = local_noon(year, month, 4);
    answer(&tx, 200, &commits_json(&[commit_json(&day4)]));
    run_until(|| dot_on(&panel, 4) && !shown(&panel.month_spinner));
    assert!(dot_on(&panel, 3));
    assert!(
        !shown(&panel.month_error),
        "a finished month is not an error"
    );
    assert!(got.borrow().is_empty(), "the calendar does not clone");
    assert!(lookup.pending.lock().expect("pending").is_empty());
    assert_eq!(panel.month_dot(3).expect("dot").pixel_size(), 8);
}

fn row_line(row: &gtk::ListBoxRow) -> String {
    let mut text = String::new();
    let Some(child) = row.child() else {
        return text;
    };
    let mut next = child.first_child();
    while let Some(widget) = next {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            text.push_str(label.label().as_str());
            text.push('\n');
        }
        next = widget.next_sibling();
    }
    text
}

fn day_commit_json(sha: &str, message: &str, date: &str) -> String {
    format!(r#"{{"sha":"{sha}","commit":{{"message":{message},"committer":{{"date":"{date}"}}}}}}"#)
}

#[gtk::test]
fn choosing_a_dotted_day_lists_that_day_and_shows_the_message() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let lookup = Arc::new(HoldLookup {
        pending: Mutex::new(std::collections::VecDeque::new()),
    });
    let got = Rc::new(RefCell::new(Vec::new()));
    let sink = got.clone();
    let panel = present_clone_panel(
        &*main,
        |_| None,
        lookup.clone(),
        move |repos| sink.borrow_mut().extend(repos),
        true,
    );
    crate::test_support::track_window(&panel.window);
    set_text(&panel, "https://github.com/o/r");
    let now = gtk::glib::DateTime::now_local().expect("now");
    let (year, month) = (now.year(), now.month());
    panel.clock.emit_clicked();
    let (url, tx) = wait_request(&lookup);
    panel.choose_day(3);
    assert!(
        lookup.pending.lock().expect("pending").is_empty(),
        "a day without a dot does not ask"
    );
    assert!(url.contains("/repos/o/r") && !url.contains("/commits?"));
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (_, tx) = wait_request(&lookup);
    let day3 = local_noon(year, month, 3);
    let day4 = local_noon(year, month, 4);
    answer(
        &tx,
        200,
        &commits_json(&[commit_json(&day3), commit_json(&day4)]),
    );
    run_until(|| dot_on(&panel, 3) && dot_on(&panel, 4) && !shown(&panel.month_spinner));
    let sha = "abcdef1234567890abcdef1234567890abcdef12";
    let other = "1234567890abcdef1234567890abcdef12345678";
    panel.choose_day(3);
    let (url, tx) = wait_request(&lookup);
    assert!(
        url.contains("/repos/o/r") && !url.contains("/commits?"),
        "{url}"
    );
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (url, tx) = wait_request(&lookup);
    let (since, until) = day_bounds(year, month, 3).expect("day bounds");
    let expected = crate::github::day_commits_url(
        &GithubRepoRef {
            owner: "o".into(),
            name: "r".into(),
        },
        "main",
        &since,
        &until,
        1,
    )
    .expect("day url");
    assert_eq!(url, expected);
    let message = "Freeze the grid\n\nKeep the bytes.";
    let message_json = serde_json::to_string(message).expect("message");
    let other_json = serde_json::to_string("Other day").expect("other");
    answer(
        &tx,
        200,
        &format!(
            "[{},{}]",
            day_commit_json(sha, &message_json, &day3),
            day_commit_json(other, &other_json, &day4)
        ),
    );
    let panel_rows = panel.clone();
    crate::test_support::pump_until_for(
        move || format!("rows {}", panel_rows.day_list.observe_children().n_items()),
        3_000,
        {
            let panel = panel.clone();
            move || panel.day_list.row_at_index(0).is_some() && !shown(&panel.month_spinner)
        },
    );
    assert!(
        panel.day_list.row_at_index(1).is_none(),
        "the other day stays out"
    );
    let row = panel.day_list.row_at_index(0).expect("row");
    let line = row_line(&row);
    assert!(line.contains("Freeze the grid"), "{line}");
    assert!(line.contains("abcdef1"), "{line}");
    assert!(!line.contains("1234567"), "{line}");
    panel.day_list.select_row(Some(&row));
    assert_eq!(panel.day_message.label().as_str(), message);
    assert_eq!(
        panel.snapshot_sha_for(&GithubRepoRef {
            owner: "o".into(),
            name: "r".into(),
        }),
        Some(sha.to_string())
    );
    assert!(
        line_mark_on(&panel, 0),
        "a chosen commit marks the line at depth 0"
    );
    assert!(got.borrow().is_empty(), "choosing a commit does not clone");
    assert!(!shown(&panel.month_error));
    assert!(!shown(&panel.error));
}

#[gtk::test]
fn choosing_another_day_drops_the_previous_request() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let lookup = Arc::new(HoldLookup {
        pending: Mutex::new(std::collections::VecDeque::new()),
    });
    let panel = present_clone_panel(&*main, |_| None, lookup.clone(), |_| {}, true);
    crate::test_support::track_window(&panel.window);
    set_text(&panel, "https://github.com/o/r");
    let now = gtk::glib::DateTime::now_local().expect("now");
    let (year, month) = (now.year(), now.month());
    panel.clock.emit_clicked();
    let (_, tx) = wait_request(&lookup);
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (_, tx) = wait_request(&lookup);
    let day3 = local_noon(year, month, 3);
    let day4 = local_noon(year, month, 4);
    answer(
        &tx,
        200,
        &commits_json(&[commit_json(&day3), commit_json(&day4)]),
    );
    run_until(|| dot_on(&panel, 3) && dot_on(&panel, 4) && !shown(&panel.month_spinner));
    panel.choose_day(3);
    let (_, tx) = wait_request(&lookup);
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (_, old_tx) = wait_request(&lookup);
    panel.choose_day(4);
    let old_sha = "abcdef1234567890abcdef1234567890abcdef12";
    let new_sha = "fedcba0987654321fedcba0987654321fedcba09";
    answer(
        &old_tx,
        200,
        &format!("[{}]", day_commit_json(old_sha, "\"Old day\"", &day3)),
    );
    let (url, tx) = wait_request(&lookup);
    assert!(!url.contains("/commits?"), "{url}");
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (url, tx) = wait_request(&lookup);
    let (since, until) = day_bounds(year, month, 4).expect("day 4");
    let expected = crate::github::day_commits_url(
        &GithubRepoRef {
            owner: "o".into(),
            name: "r".into(),
        },
        "main",
        &since,
        &until,
        1,
    )
    .expect("url");
    assert_eq!(url, expected);
    answer(
        &tx,
        200,
        &format!("[{}]", day_commit_json(new_sha, "\"Fourth day\"", &day4)),
    );
    run_until(|| panel.day_list.row_at_index(0).is_some() && !shown(&panel.month_spinner));
    let line = row_line(&panel.day_list.row_at_index(0).expect("row"));
    assert!(line.contains("Fourth day"), "{line}");
    assert!(line.contains("fedcba0"), "{line}");
    assert!(!line.contains("abcdef1"), "{line}");
    assert!(panel.day_list.row_at_index(1).is_none());
    assert!(!shown(&panel.month_error));
}

#[gtk::test]
fn changing_month_drops_the_previous_request() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let lookup = Arc::new(HoldLookup {
        pending: Mutex::new(std::collections::VecDeque::new()),
    });
    let panel = present_clone_panel(&*main, |_| None, lookup.clone(), |_| {}, true);
    crate::test_support::track_window(&panel.window);
    set_text(&panel, "https://github.com/o/r");
    let now = gtk::glib::DateTime::now_local().expect("now");
    let (year, month) = (now.year(), now.month());
    panel.clock.emit_clicked();
    let (_, tx) = wait_request(&lookup);
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (old_url, old_tx) = wait_request(&lookup);
    panel.month_next.emit_clicked();
    let (next_year, next_month) = shift_month(year, month, 1).expect("next");
    assert_eq!(
        panel.month_title.label().as_str(),
        month_title(next_year, next_month).expect("title")
    );
    answer(
        &old_tx,
        200,
        &commits_json(&[commit_json(&local_noon(year, month, 3))]),
    );
    let (url, tx) = wait_request(&lookup);
    assert!(
        url.contains("/repos/o/r") && !url.contains("/commits?"),
        "{url}"
    );
    answer(&tx, 200, r#"{"private":false,"default_branch":"main"}"#);
    let (url, tx) = wait_request(&lookup);
    let (since, until) = month_bounds(next_year, next_month).expect("bounds");
    let expected = crate::github::month_commits_url(
        &GithubRepoRef {
            owner: "o".into(),
            name: "r".into(),
        },
        "main",
        &since,
        &until,
        1,
    )
    .expect("url");
    assert_eq!(url, expected);
    assert_ne!(url, old_url);
    answer(
        &tx,
        200,
        &commits_json(&[commit_json(&local_noon(next_year, next_month, 8))]),
    );
    run_until(|| dot_on(&panel, 8) && !shown(&panel.month_spinner));
    assert!(!dot_on(&panel, 3), "the dropped month does not mark a day");
    assert!(!shown(&panel.month_error));
}

struct ReadyLookup {
    fail: bool,
    body: String,
}

impl crate::github::AnonymousLookup for ReadyLookup {
    fn get_anonymous(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        if self.fail {
            return Err(crate::github::GitHubError::Transport("offline".into()));
        }
        let body = if url.contains("/commits?") {
            self.body.clone()
        } else {
            r#"{"private":false,"default_branch":"main"}"#.to_string()
        };
        Ok(crate::github::AnonResponse {
            status: 200,
            rate_limit_remaining: Some(20),
            body,
        })
    }

    fn get_anonymous_no_redirect(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        self.get_anonymous(url)
    }
}

#[gtk::test]
fn an_empty_month_has_no_dots_and_a_failed_month_is_the_error() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let empty = present_clone_panel(
        &*main,
        |_| None,
        Arc::new(ReadyLookup {
            fail: false,
            body: "[]".into(),
        }),
        |_| {},
        true,
    );
    crate::test_support::track_window(&empty.window);
    set_text(&empty, "https://github.com/o/r");
    assert!(empty.clock.is_sensitive(), "clock wakes for a GitHub URL");
    empty.clock.emit_clicked();
    assert!(shown(&empty.month_popover), "empty month still opens");
    run_until(|| !shown(&empty.month_spinner));
    assert!(!shown(&empty.month_error), "an empty month is not an error");
    assert!(!shown(&empty.error));
    assert!((1..=31).all(|day| !dot_on(&empty, day)));

    let failed = present_clone_panel(
        &*main,
        |_| None,
        Arc::new(ReadyLookup {
            fail: true,
            body: "[]".into(),
        }),
        |_| {},
        true,
    );
    crate::test_support::track_window(&failed.window);
    set_text(&failed, "https://github.com/o/r");
    failed.clock.emit_clicked();
    run_until(|| shown(&failed.month_error));
    assert_eq!(failed.month_error.label().as_str(), UNREACHABLE_COPY);
    assert!(failed.month_error.has_css_class("error"));
    assert!(!shown(&failed.month_spinner));
    assert!(!shown(&failed.error), "the clone line stays clear");
    assert!((1..=31).all(|day| !dot_on(&failed, day)));
}

#[gtk::test]
fn placeholder_and_empty_cursor_align_with_pasted_text() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _got) = open(&main);

    let overlay = panel
        .view
        .parent()
        .and_downcast::<gtk::Overlay>()
        .expect("overlay");
    let row = overlay
        .first_child()
        .and_then(|child| child.next_sibling())
        .and_downcast::<gtk::Box>()
        .expect("placeholder row");
    let placeholder = row
        .last_child()
        .and_downcast::<gtk::Label>()
        .expect("placeholder label");
    assert_eq!(placeholder.label().as_str(), PANEL_PLACEHOLDER);
    crate::test_support::pump_until("placeholder allocated", || {
        placeholder.width() > 0
            && panel.view.width() > 0
            && placeholder
                .compute_point(&panel.view, &gtk::graphene::Point::new(0.0, 0.0))
                .is_some_and(|pt| pt.x() > 0.0)
    });

    let empty_labels = gutter_labels(&panel);
    assert_eq!(empty_labels.len(), 1);
    assert_eq!(empty_labels[0].width_chars(), 1);
    let empty_gutter_width = empty_labels[0].measure(gtk::Orientation::Horizontal, -1).0;

    let start = panel.view.buffer().start_iter();
    let loc = panel.view.iter_location(&start);
    let (empty_x, empty_y) =
        panel
            .view
            .buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());

    let pt = placeholder
        .compute_point(&panel.view, &gtk::graphene::Point::new(0.0, 0.0))
        .expect("placeholder coordinates");
    assert_eq!(
        (pt.x().round() as i32, pt.y().round() as i32),
        (empty_x, empty_y),
        "placeholder text aligns with the TextView start coordinate"
    );

    set_text(&panel, PANEL_PLACEHOLDER);
    crate::test_support::pump_for(50);
    let pasted_labels = gutter_labels(&panel);
    assert_eq!(
        pasted_labels[0].measure(gtk::Orientation::Horizontal, -1).0,
        empty_gutter_width,
        "gutter width stays constant between empty and 1-digit line numbers"
    );
    let pasted_start = panel.view.buffer().start_iter();
    let pasted_loc = panel.view.iter_location(&pasted_start);
    let (pasted_x, pasted_y) = panel.view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        pasted_loc.x(),
        pasted_loc.y(),
    );
    assert_eq!(
        (pasted_x, pasted_y),
        (empty_x, empty_y),
        "pasted text starts at the exact same position as the placeholder"
    );
}
