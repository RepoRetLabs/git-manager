//! Live Clone panel: openers, window queue, Pull wait, and catalog chooser.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use adw::prelude::{AdwDialogExt, AlertDialogExt, PreferencesRowExt};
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

fn linked_stale_repo(root: &Path) -> PathBuf {
    let dest = overlap_repo(root);
    let record = crate::worktree::clone_record::CloneRecord {
        source: crate::github::GithubRepoRef {
            owner: "acme".to_string(),
            name: "notes".to_string(),
        },
        about: None,
        stars: None,
    };
    crate::worktree::clone_record::record_clone(&dest, &record).expect("record clone");
    dest
}

fn require_signed_out(settings: Option<&gtk::gio::Settings>) {
    if settings.is_some() {
        crate::app::settings::store_github_login(settings, "").expect("signed out");
    }
}

fn assert_refresh_fetched_without_checkout(dest: &Path, head: git2::Oid) {
    let repo = git2::Repository::open(dest).expect("repository");
    let tracking = repo
        .refname_to_id("refs/remotes/origin/main")
        .expect("tracking ref");
    assert_ne!(tracking, head, "the newer source tip was fetched");
    assert_eq!(repo.head().expect("HEAD").target(), Some(head));
    assert_eq!(
        std::fs::read_to_string(dest.join(".git-mgr/data/about.json")).expect("local file"),
        "{\"mine\":true}\n"
    );
}

#[gtk::test]
fn signed_out_linked_management_refresh_fetches() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let root = tempfile::tempdir().expect("root");
    let dest = linked_stale_repo(root.path());
    let head = git2::Repository::open(&dest)
        .expect("repository")
        .head()
        .expect("HEAD")
        .target()
        .expect("head oid");
    require_signed_out(reload.settings.as_ref());
    assert!(crate::app::settings::load_github_login(reload.settings.as_ref()).is_empty());
    reload.changes.github_account_open.set(true);
    *reload.opened_repo.borrow_mut() = Some(dest.clone());
    crate::app::window::library_picker::activate_github_refresh(&reload);
    assert!(
        reload.github_home.sync_check_inflight.get(),
        "signed-out linked Management Refresh starts a check"
    );
    crate::test_support::pump_until_for(
        || "Management Refresh did not complete".to_string(),
        8_000,
        || !reload.github_home.sync_check_inflight.get(),
    );
    assert_refresh_fetched_without_checkout(&dest, head);
}

#[gtk::test]
fn signed_out_linked_center_selection_fetches() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let root = tempfile::tempdir().expect("root");
    let dest = linked_stale_repo(root.path());
    let head = git2::Repository::open(&dest)
        .expect("repository")
        .head()
        .expect("HEAD")
        .target()
        .expect("head oid");
    require_signed_out(reload.settings.as_ref());
    assert!(crate::app::settings::load_github_login(reload.settings.as_ref()).is_empty());
    crate::app::settings::store_projects_folder(reload.settings.as_ref(), Some(root.path()))
        .expect("store projects folder");
    let window = present_center(&reload);
    assert_eq!(
        reload.github_catalog_sync_inflight.borrow().as_deref(),
        Some(dest.as_path()),
        "selecting a signed-out linked Center row starts a check"
    );
    crate::test_support::pump_until_for(
        || "Center check did not complete".to_string(),
        8_000,
        || reload.github_catalog_sync_inflight.borrow().is_none(),
    );
    assert_refresh_fetched_without_checkout(&dest, head);
    window.set_visible(false);
}

#[gtk::test]
fn signed_out_non_linked_refresh_does_not_start_check() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let root = tempfile::tempdir().expect("root");
    let dest = overlap_repo(root.path());
    require_signed_out(reload.settings.as_ref());
    assert!(crate::app::settings::load_github_login(reload.settings.as_ref()).is_empty());
    reload.changes.github_account_open.set(true);
    *reload.opened_repo.borrow_mut() = Some(dest.clone());
    crate::app::window::library_picker::activate_github_refresh(&reload);
    assert!(!reload.github_home.sync_check_inflight.get());
    crate::app::window::library_picker::request_github_catalog_sync_check(&reload, &dest);
    assert!(reload.github_catalog_sync_inflight.borrow().is_none());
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
    if let Some(owner) = reload.clone_owner.borrow().as_ref() {
        owner.panel.window.set_visible(false);
    }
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
fn opening_clone_queue_preserves_existing_staging() {
    let _windows = crate::test_support::window_permit();
    let projects = tempfile::tempdir().expect("projects");
    let staging = projects.path().join(".gm-clone-a");
    std::fs::create_dir(&staging).expect("existing staging directory");
    let keep = staging.join("keep");
    std::fs::write(&keep, b"user data").expect("existing file");
    let reload = crate::app::window::center_open::test_reload();
    let previous = crate::settings::load_projects_folder(reload.settings.as_ref());
    crate::settings::store_projects_folder(reload.settings.as_ref(), Some(projects.path()))
        .expect("projects folder");
    let owner = crate::app::window::github_home::ensure_clone_owner(&reload);
    crate::test_support::track_window(&owner.panel.window);
    assert!(
        keep.exists(),
        "opening the clone queue deleted an existing staging directory"
    );
    crate::settings::store_projects_folder(reload.settings.as_ref(), previous.as_deref())
        .expect("restore projects folder");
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
    let watch = include_str!("repo_watch.rs");
    let picker = include_str!("library_picker.rs");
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
    assert!(
        first.panel.window.hides_on_close(),
        "window hides on close so re-presenting never hits a destroyed GtkWindow"
    );
    first.panel.cancel.emit_clicked();
    assert!(
        !first.panel.window.is_visible(),
        "first Cancel closes the panel"
    );
    let second = crate::app::window::github_home::open_clone_panel(&reload);
    assert!(
        second.panel.window.is_visible(),
        "re-opening presents the panel again"
    );
    assert!(
        Rc::ptr_eq(&first.queue_handle(), &reload.clone_queue),
        "the first panel uses the window queue"
    );
    assert!(
        Rc::ptr_eq(&second.queue_handle(), &reload.clone_queue),
        "a second panel reuses the window queue"
    );
    gtk::prelude::WidgetExt::activate_action(&second.panel.window, "window.close", None)
        .expect("window.close action");
    assert!(
        !second.panel.window.is_visible(),
        "headerbar close button (window.close) still closes after re-present"
    );
    let third = crate::app::window::github_home::open_clone_panel(&reload);
    assert!(third.panel.window.is_visible());
    third.panel.cancel.emit_clicked();
    assert!(
        !third.panel.window.is_visible(),
        "Cancel still closes on subsequent re-presents"
    );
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

    fn get_anonymous_no_redirect(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        self.get_anonymous(url)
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
    crate::test_support::pump_until_for(
        || "finish hooks record and land".to_string(),
        20_000,
        || recorded.load(Ordering::SeqCst) && toasted.get(),
    );
    assert!(dest.join(".git").exists(), "the clone lands on its dest");
    assert!(
        !bound.panel.window.is_visible(),
        "the panel closes automatically once the queued clone finishes cleanly"
    );
    let home = include_str!("github_home.rs");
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
    let picker = include_str!("library_picker.rs");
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
    let src = include_str!("../../worktree/clone_record.rs");
    assert!(
        !src.contains("#[cfg(test)]\n///"),
        "no test gate sits above a doc comment"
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
    assert!(record.contains("record_clone_locked"));
    assert!(src.contains("write_private_state"));
    assert!(!record.contains("commit_mgr_data_paths"));
}

#[gtk::test]
fn linked_clone_populates_clone_group_card_and_right_panel() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let root = tempfile::tempdir().expect("root");
    let dest = root.path().join("widget");
    std::fs::create_dir_all(&dest).expect("dest");
    git(&dest, &["init", "--initial-branch=main"]);
    git(&dest, &["config", "user.name", "Tester"]);
    git(&dest, &["config", "user.email", "t@example.test"]);
    std::fs::write(dest.join("README.md"), "# Widget\n").expect("readme");
    let data_dir = dest.join(".git-mgr/data");
    std::fs::create_dir_all(&data_dir).expect("data dir");
    std::fs::write(
        data_dir.join("README.md"),
        format!(
            "{}\n\n# Repository icon\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        ),
    )
    .expect("icon readme");
    git(&dest, &["add", "README.md"]);
    git(&dest, &["commit", "-m", "initial"]);

    let source = crate::github::GithubRepoRef {
        owner: "acme".to_string(),
        name: "widget".to_string(),
    };
    let record = crate::worktree::clone_record::CloneRecord {
        source: source.clone(),
        about: Some("Cloned library summary".to_string()),
        stars: Some(42),
    };
    crate::worktree::clone_record::record_clone(&dest, &record).expect("record clone");
    git(
        root.path(),
        &["init", "--bare", "--initial-branch=main", "origin.git"],
    );
    let origin = root.path().join("origin.git");
    git(
        &dest,
        &["remote", "add", "origin", &origin.display().to_string()],
    );
    git(&dest, &["push", "-u", "origin", "main"]);

    crate::app::settings::store_projects_folder(reload.settings.as_ref(), Some(root.path()))
        .expect("store projects folder");
    let window = present_center(&reload);
    let pane = reload
        .github_catalog_pane
        .borrow()
        .clone()
        .expect("center pane");
    let github_list = reload
        .github_catalog_list
        .borrow()
        .clone()
        .expect("github list");

    assert!(
        pane.clone_list.is_visible(),
        "Clone from GitHub list is visible when a linked clone is present"
    );
    assert!(
        !pane.clone_empty.is_visible(),
        "empty label hides when a linked clone is present"
    );
    assert!(
        !pane.clone_group_button.is_visible(),
        "empty Clone button hides when a linked clone is present"
    );
    let clone_row = pane
        .clone_list
        .row_at_index(0)
        .expect("row in Clone from GitHub");
    let clone_title = clone_row
        .downcast_ref::<adw::ActionRow>()
        .expect("action row")
        .title();
    assert_eq!(clone_title.as_str(), "acme/widget");
    assert!(
        github_list.row_at_index(0).is_none(),
        "linked clone is not duplicated in On GitHub"
    );
    assert!(
        pane.local_list.row_at_index(0).is_none(),
        "linked clone is not in Local while linked"
    );

    pane.clone_list.select_row(Some(&clone_row));
    let buf = pane.about.buffer();
    let about_text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
    assert_eq!(about_text.as_str(), "Cloned library summary");
    assert_eq!(pane.stars.text().as_str(), "42");
    assert!(
        !pane.about_edit.is_visible(),
        "linked clone About is read-only on the center card"
    );
    let expected_mirror =
        "This repository mirrors github.com/acme/widget, so it can't push. Detach it to push your own changes.";
    assert!(
        pane.about_source_info.is_visible(),
        "Center card shows info icon beside About for linked clone"
    );
    assert_eq!(
        pane.about_source_info.icon_name().as_deref(),
        Some("help-about-symbolic")
    );
    assert_eq!(
        pane.about_source_info.tooltip_text().as_deref(),
        Some(expected_mirror)
    );
    let center_header = pane
        .about_source_info
        .parent()
        .and_downcast::<gtk::Box>()
        .expect("about header");
    let center_heading = center_header
        .first_child()
        .and_downcast::<gtk::Label>()
        .expect("About heading");
    assert_eq!(center_heading.text().as_str(), "About");
    assert_eq!(
        center_heading.next_sibling().as_ref(),
        Some(pane.about_source_info.upcast_ref::<gtk::Widget>()),
        "info icon sits immediately to the right of the About heading"
    );
    assert!(
        pane.panel.push_status.parent().is_none(),
        "push_status label is no longer mounted below the dynamic button"
    );
    assert_eq!(
        crate::app::window::github_home::github_repo_for_path(&dest),
        Some(source.clone()),
        "source link resolves from clone.json"
    );
    assert_eq!(
        pane.panel.primary.label().as_deref(),
        Some("Up to date"),
        "an even linked clone does not offer an update"
    );
    assert!(!pane.panel.primary.is_sensitive());

    *reload.opened_repo.borrow_mut() = Some(dest.clone());
    crate::app::window::github_home::sync_github_about_chrome(&reload, false);
    crate::app::window::github_home::paint_github_about(&reload, true);
    let home_buf = reload.github_home.about_text.buffer();
    let home_about = home_buf.text(&home_buf.start_iter(), &home_buf.end_iter(), false);
    assert_eq!(home_about.as_str(), "Cloned library summary");
    assert_eq!(reload.github_home.about_stars.text().as_str(), "42");
    assert!(
        !reload.github_home.about_edit.is_visible(),
        "Right Panel About edit button is hidden on a linked clone"
    );
    assert!(
        reload.github_home.about_source_info.is_visible(),
        "Repository Management card shows info icon beside About for linked clone"
    );
    assert_eq!(
        reload
            .github_home
            .about_source_info
            .tooltip_text()
            .as_deref(),
        Some(expected_mirror)
    );
    assert!(
        reload.github_home.panel.push_status.parent().is_none(),
        "Repository Management does not mount push_status below the dynamic button"
    );
    assert_eq!(
        crate::app::window::github_home::github_home_repo(&reload),
        Some(source),
        "Right Panel source link uses clone.json source"
    );

    *reload.opened_repo.borrow_mut() = None;
    crate::app::window::library_picker::execute_detach_source(&reload, &dest);
    assert!(
        pane.clone_list.row_at_index(0).is_none(),
        "detaching moves the clone out of Clone from GitHub"
    );
    assert!(
        pane.local_list.row_at_index(0).is_some(),
        "detaching moves the clone into Local"
    );
    assert!(pane.clone_empty.is_visible());
    assert!(pane.clone_group_button.is_visible());

    crate::app::window::library_picker::execute_restore_link(&reload, &dest);
    assert!(
        pane.clone_list.row_at_index(0).is_some(),
        "restoring the link moves the clone back into Clone from GitHub"
    );
    assert!(
        pane.local_list.row_at_index(0).is_none(),
        "restoring the link removes the clone from Local"
    );

    crate::app::window::library_picker::close_github_catalog(&reload);
    window.set_visible(false);
}
