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
}

/// Press Clone and wait for the public check to finish.
fn submit(panel: &ClonePanel) {
    panel.clone.emit_clicked();
    run_until(|| !panel.checking());
}

/// The gutter labels, one per buffer line.
fn gutter_labels(panel: &ClonePanel) -> Vec<gtk::Label> {
    let mut out = Vec::new();
    let mut child = panel.gutter.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        out.push(widget.downcast::<gtk::Label>().expect("label"));
    }
    out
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
    assert_eq!(gutter_numbers(&panel), "\n\n");
    set_text(&panel, "\nhttps://github.com/o/r");
    assert!(panel.clone.is_sensitive());
    assert_eq!(gutter_numbers(&panel), "\n1");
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
        4,
        "the box keeps the text"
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
    assert_eq!(panel.view.buffer().line_count(), 1);
}

#[gtk::test]
fn paint_gutter_reuses_existing_labels_on_same_line_edit() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let main = parent();
    let (panel, _got) = open(&main);
    set_text(&panel, "https://github.com/o/a");
    let first = gutter_labels(&panel);
    assert_eq!(first.len(), 1);
    set_text(&panel, "https://github.com/o/abcdef");
    let second = gutter_labels(&panel);
    assert_eq!(second.len(), 1);
    assert_eq!(
        first[0], second[0],
        "same-line edit reuses the existing gutter label widget"
    );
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
