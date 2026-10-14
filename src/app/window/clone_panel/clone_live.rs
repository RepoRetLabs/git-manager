//! Live Clone panel: openers, window queue, Pull wait, and catalog chooser.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use adw::prelude::{AdwDialogExt, AlertDialogExt};
use gtk::prelude::*;

use super::{present_queue_panel, production_clone_source, CloneSource, PANEL_TITLE};
use crate::library::clone_queue::{CloneItem, CloneQueue};

fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    if root.widget_name().as_str() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_named(&node, name) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn child_index(parent: &gtk::Widget, target: &gtk::Widget) -> Option<usize> {
    let mut index = 0;
    let mut child = parent.first_child();
    while let Some(node) = child {
        if &node == target {
            return Some(index);
        }
        index += 1;
        child = node.next_sibling();
    }
    None
}

fn root_window(reload: &crate::app::window::session::HistoryReload) -> gtk::Window {
    reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .expect("window")
}

fn present_center(reload: &crate::app::window::session::HistoryReload) -> gtk::Window {
    let window = root_window(reload);
    window.present();
    crate::app::window::library_picker::present_github_catalog(reload);
    window
}

fn clone_panel_visible() -> bool {
    for widget in gtk::Window::list_toplevels() {
        let Ok(window) = widget.downcast::<adw::Window>() else {
            continue;
        };
        if window.is_visible() && window.title().as_deref() == Some(PANEL_TITLE) {
            return true;
        }
    }
    false
}

fn press_ctrl_d(dialog: &impl IsA<gtk::Widget>) -> bool {
    use gtk::glib::translate::IntoGlib;
    let keyval = gtk::gdk::Key::d.into_glib();
    let state = gtk::gdk::ModifierType::CONTROL_MASK;
    let model = dialog.observe_controllers();
    for index in 0..model.n_items() {
        let Some(item) = model.item(index) else {
            continue;
        };
        let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
            continue;
        };
        if controller.propagation_phase() != gtk::PropagationPhase::Capture {
            continue;
        }
        let _ = controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
        return true;
    }
    false
}

fn alert_heading_has(fragment: &str) -> bool {
    fn walk(widget: &gtk::Widget, fragment: &str) -> bool {
        if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
            if dialog
                .heading()
                .is_some_and(|heading| heading.contains(fragment))
            {
                return true;
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if walk(&node, fragment) {
                return true;
            }
            child = node.next_sibling();
        }
        false
    }
    for widget in gtk::Window::list_toplevels() {
        if walk(&widget, fragment) {
            return true;
        }
    }
    false
}

fn git(dir: &Path, args: &[&str]) {
    let out = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_AUTHOR_NAME", "Tester")
        .env("GIT_AUTHOR_EMAIL", "t@example.test")
        .env("GIT_COMMITTER_NAME", "Tester")
        .env("GIT_COMMITTER_EMAIL", "t@example.test")
        .output()
        .expect("git");
    assert!(
        out.status.success(),
        "git {args:?} in {} failed: {}",
        dir.display(),
        String::from_utf8_lossy(&out.stderr)
    );
}

/// Upstream changes `.git-mgr/data/about.json`. The clone stages its own copy.
fn overlap_repo(root: &Path) -> PathBuf {
    let dest = root.join("app");
    let origin = root.join("origin.git");
    std::fs::create_dir_all(&dest).expect("dest");
    git(&dest, &["init", "--initial-branch=main"]);
    git(&dest, &["config", "user.name", "Tester"]);
    git(&dest, &["config", "user.email", "t@example.test"]);
    let rel = ".git-mgr/data/about.json";
    std::fs::create_dir_all(dest.join(".git-mgr/data")).expect("data");
    std::fs::write(dest.join(rel), "{\"base\":true}\n").expect("base");
    git(&dest, &["add", rel]);
    git(&dest, &["commit", "-m", "base"]);
    git(
        root,
        &["init", "--bare", "--initial-branch=main", "origin.git"],
    );
    git(
        &dest,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    git(&dest, &["push", "-u", "origin", "main"]);
    std::fs::write(dest.join(rel), "{\"theirs\":true}\n").expect("theirs");
    git(&dest, &["add", rel]);
    git(&dest, &["commit", "-m", "theirs"]);
    git(&dest, &["push", "origin", "main"]);
    git(&dest, &["reset", "--hard", "HEAD~1"]);
    std::fs::write(dest.join(rel), "{\"mine\":true}\n").expect("mine");
    git(&dest, &["add", rel]);
    dest
}

fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
    let at = src.find(name).expect(name);
    let body = &src[at..];
    let mut end = body.len();
    for marker in ["\nfn ", "\npub fn ", "\npub(crate) fn ", "\n#[cfg(test)]"] {
        if let Some(found) = body[name.len()..].find(marker) {
            end = end.min(name.len() + found);
        }
    }
    &body[..end]
}

#[gtk::test]
fn ctrl_d_opens_clone_dialog_from_search_focus() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let window = present_center(&reload);
    let pane = reload
        .github_catalog_pane
        .borrow()
        .clone()
        .expect("center pane");
    pane.search.grab_focus();
    let dialog = reload
        .github_catalog_dialog
        .borrow()
        .clone()
        .expect("catalog dialog");
    let focused = crate::test_support::try_pump_until_for(2_000, || {
        let focus = dialog.focus();
        crate::app::window::center_search::focus_is_entry(focus.as_ref(), &pane.search)
    });
    assert!(focused, "search is focused before Ctrl+D");
    assert!(press_ctrl_d(&dialog), "center key controller is missing");
    let opened = crate::test_support::try_pump_until_for(2_000, clone_panel_visible);
    assert!(
        opened,
        "Ctrl+D from the focused search box opens Clone from GitHub"
    );
    window.set_visible(false);
}

#[test]
fn clone_dest_is_projects_name() {
    let projects = PathBuf::from("/projects");
    let source = production_clone_source(&projects);
    assert_eq!(
        (source.url_for)("acme/widget"),
        "https://github.com/acme/widget.git"
    );
    assert_eq!((source.dest_for)("acme/widget"), projects.join("widget"));
    assert!(
        (source.dest_for)("acme/widget").starts_with(&projects),
        "a clone lands inside the projects folder"
    );
}

#[gtk::test]
fn pull_waits_for_clone_creation_commit() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let path = PathBuf::from("/tmp/coder-bot/clone-record-wait");
    reload
        .clone_record_busy
        .lock()
        .expect("busy")
        .insert(path.clone());
    let started = Rc::new(Cell::new(false));
    let flag = Rc::clone(&started);
    let waiting =
        crate::app::window::repo_watch::wait_for_clone_record(&reload, &path, move || {
            flag.set(true);
        });
    assert!(
        waiting,
        "Pull waits while the clone-record commit is still running"
    );
    assert!(
        !started.get(),
        "Pull does not start until the clone record finishes"
    );
    reload.clone_record_busy.lock().expect("busy").remove(&path);
    let watch = include_str!("../repo_watch.rs");
    let picker = include_str!("../library_picker.rs");
    for (src, name) in [
        (watch, "fn start_github_sync_pull"),
        (picker, "fn run_github_catalog_pull_with"),
    ] {
        let body = fn_body(src, name);
        assert!(
            body.contains("wait_for_clone_record"),
            "{name} waits for the clone record"
        );
        let after = &body[body.find("wait_for_clone_record").expect("call")..];
        assert!(
            after.contains("return"),
            "{name} returns while the record is still committing"
        );
    }
}

#[gtk::test]
fn panel_queue_is_window_owned() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let first = crate::app::window::github_home::open_clone_panel(&reload);
    let second = crate::app::window::github_home::open_clone_panel(&reload);
    assert!(
        Rc::ptr_eq(&first.queue_handle(), &reload.clone_queue),
        "the first panel uses the window queue"
    );
    assert!(
        Rc::ptr_eq(&second.queue_handle(), &reload.clone_queue),
        "a second panel reuses the window queue"
    );
    first.panel.window.set_visible(false);
    second.panel.window.set_visible(false);
}

#[test]
fn cancel_all_empties_queue() {
    let mut queue = CloneQueue::default();
    queue.enqueue(CloneItem {
        cancel: Arc::new(AtomicBool::new(false)),
    });
    queue.enqueue(CloneItem {
        cancel: Arc::new(AtomicBool::new(false)),
    });
    assert_eq!(queue.pending_count(), 2);
    assert_eq!(queue.cancel_all(), 2);
    assert_eq!(queue.pending_count(), 0, "Cancel all empties the queue");
    assert!(!queue.busy());
}

struct PublicFake;

impl crate::github::AnonymousLookup for PublicFake {
    fn get_anonymous(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        let full = url.trim_start_matches("https://api.github.com/repos/");
        Ok(crate::github::AnonResponse {
            status: 200,
            rate_limit_remaining: Some(50),
            body: format!(r#"{{"full_name":"{full}","private":false}}"#),
        })
    }
}

fn seed_repo(dir: &Path) {
    std::fs::create_dir_all(dir).expect("dir");
    let repo = git2::Repository::init(dir).expect("init");
    std::fs::write(dir.join("keep.txt"), "keep\n").expect("file");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("keep.txt")).expect("add");
    let tree_id = index.write_tree().expect("tree");
    let tree = repo.find_tree(tree_id).expect("tree");
    let sig = git2::Signature::now("T", "t@example.test").expect("sig");
    repo.commit(Some("HEAD"), &sig, &sig, "seed", &tree, &[])
        .expect("commit");
}

#[gtk::test]
fn finish_hooks_fill_library_toast_and_record() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tracked = crate::test_support::TestWindow::adopt(adw::Window::new().upcast());
    tracked.present();
    let src = tempfile::tempdir().expect("src");
    let dst = tempfile::tempdir().expect("dst");
    seed_repo(&src.path().join("app"));
    let from = src.path().join("app");
    let dest = dst.path().join("app");
    let bound = present_queue_panel(
        &*tracked,
        Rc::new(RefCell::new(CloneQueue::default())),
        CloneSource {
            url_for: Box::new(move |_| format!("file://{}", from.display())),
            dest_for: Box::new({
                let dest = dest.clone();
                move |_| dest.clone()
            }),
        },
        Arc::new(PublicFake),
        |_| false,
        true,
    );
    crate::test_support::track_window(&bound.panel.window);
    let recorded = Arc::new(AtomicBool::new(false));
    let recorded_flag = Arc::clone(&recorded);
    bound.set_record(Arc::new(move |slug, landed| {
        assert_eq!(slug, "o/app");
        assert!(landed.join(".git").exists(), "record runs after the clone");
        recorded_flag.store(true, Ordering::SeqCst);
        Ok(())
    }));
    let toasted = Rc::new(Cell::new(false));
    let toast_flag = Rc::clone(&toasted);
    bound.set_on_landed(Rc::new(move |slug, _| {
        assert_eq!(slug, "o/app");
        toast_flag.set(true);
    }));
    bound
        .panel
        .view
        .buffer()
        .set_text("https://github.com/o/app");
    bound.panel.clone.emit_clicked();
    let start = Instant::now();
    while !recorded.load(Ordering::SeqCst) || !toasted.get() {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "finish hooks did not record and land"
        );
        let _ = gtk::glib::MainContext::default().iteration(true);
    }
    assert!(dest.join(".git").exists(), "the clone lands on its dest");
    let home = include_str!("../github_home.rs");
    let open = fn_body(home, "fn ensure_clone_owner");
    assert!(open.contains("fill_library"), "landing fills the library");
    assert!(open.contains("Cloned "), "landing toasts the clone");
    assert!(
        open.contains("record_finished_clone"),
        "landing records the clone"
    );
    let record = fn_body(home, "fn record_finished_clone");
    assert!(
        record.contains("record_clone"),
        "the record hook writes clone.json"
    );
    assert!(
        record.contains("AnonymousSoup3Lookup"),
        "the record uses the anonymous lookup"
    );
}

#[gtk::test]
fn sidebar_clone_entry_order() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let window = present_center(&reload);
    let pane = reload
        .github_catalog_pane
        .borrow()
        .clone()
        .expect("center pane");
    let group = find_named(window.upcast_ref(), "clone-from-github-group").expect("clone group");
    let parent = group.parent().expect("sections");
    let github_at = child_index(&parent, pane.github_box.upcast_ref()).expect("On GitHub");
    let clone_at = child_index(&parent, &group).expect("clone group");
    let local_at = child_index(&parent, pane.local_box.upcast_ref()).expect("Local");
    assert!(
        github_at < clone_at && clone_at < local_at,
        "Clone from GitHub sits after On GitHub and before Local"
    );
    window.set_visible(false);
}

#[gtk::test]
fn empty_group_shows_clone_button() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let window = present_center(&reload);
    let group = find_named(window.upcast_ref(), "clone-from-github-group").expect("clone group");
    let button = find_named(&group, "clone-from-github-empty")
        .expect("empty clone button")
        .downcast::<gtk::Button>()
        .expect("button");
    assert_eq!(button.label().as_deref(), Some("Clone"));
    assert!(button.is_visible());
    let mut saw_empty = false;
    let mut child = group.first_child();
    while let Some(node) = child {
        if let Ok(label) = node.clone().downcast::<gtk::Label>() {
            if label.text().as_str() == "No cloned repositories" && label.is_visible() {
                saw_empty = true;
            }
        }
        child = node.next_sibling();
    }
    assert!(saw_empty, "an empty group says No cloned repositories");
    window.set_visible(false);
}

#[gtk::test]
fn catalog_pull_overlap_opens_chooser() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let root = tempfile::tempdir().expect("root");
    let dest = overlap_repo(root.path());
    reload
        .github_catalog_locals
        .borrow_mut()
        .insert("acme/notes".to_string(), dest);
    crate::app::window::library_picker::run_github_catalog_pull(&reload, "acme/notes");
    let opened = crate::test_support::try_pump_until_for(8_000, || {
        alert_heading_has("also changed on GitHub")
    });
    assert!(
        opened,
        "catalog Pull opens the staged chooser for an overlapping file"
    );
    let picker = include_str!("../library_picker.rs");
    let body = fn_body(picker, "fn run_github_catalog_pull_with");
    assert!(
        body.contains("present_staged_chooser"),
        "the overlap path presents the chooser"
    );
    assert!(
        body.contains("pull_with_choices_and_refresh"),
        "the chooser retries Pull with the picked choices"
    );
}

#[test]
fn clone_record_attrs_below_docs() {
    let src = include_str!("../../../worktree/clone_record.rs");
    assert!(
        !src.contains("#[cfg(test)]\n///"),
        "no test gate sits above a doc comment"
    );
    let at = src.find("fn clone_record_message").expect("message");
    let before = &src[at.saturating_sub(280)..at];
    assert!(
        before.contains("The R8.3 commit message"),
        "the commit-message docs stay on clone_record_message"
    );
    assert!(
        !before.contains("#[cfg(test)]"),
        "clone_record_message is live, with no gate above its docs"
    );
    let record = fn_body(src, "fn record_clone");
    assert!(
        record.starts_with("fn record_clone"),
        "record_clone is live"
    );
    assert!(
        src.contains("pub fn record_clone"),
        "record_clone stays public"
    );
    assert!(!record.contains("#[cfg(test)]"));
}
