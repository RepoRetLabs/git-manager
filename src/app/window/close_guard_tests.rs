//! Close-gate and log-writer tests. The module path is close_guard::tests.

use std::cell::Cell;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::AlertDialogExt;
use gtk::prelude::{ButtonExt, GtkWindowExt, WidgetExt};

use super::*;

struct LogDirs {
    _state: tempfile::TempDir,
    _home: tempfile::TempDir,
}

impl LogDirs {
    fn arm() -> Self {
        let state = tempfile::tempdir().expect("state");
        let home = tempfile::tempdir().expect("home");
        set_log_dirs_for_test(
            Some(state.path().as_os_str()),
            Some(home.path().as_os_str()),
        );
        Self {
            _state: state,
            _home: home,
        }
    }

    fn state(&self) -> &Path {
        self._state.path()
    }
}

impl Drop for LogDirs {
    fn drop(&mut self) {
        clear_log_dirs_for_test();
    }
}

struct HoldGuard;

impl HoldGuard {
    fn arm() -> Self {
        crate::workdir::set_stream_hold(true);
        Self
    }
}

impl Drop for HoldGuard {
    fn drop(&mut self) {
        crate::workdir::reset_stream_gates();
    }
}

fn init_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Tester").expect("name");
    config
        .set_str("user.email", "tester@example.com")
        .expect("email");
    let excludes = dir.with_extension("excludes");
    std::fs::write(&excludes, b"").expect("excludes");
    config
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludes");
    std::fs::create_dir_all(repo.path().join("info")).expect("info");
    std::fs::write(repo.path().join("info").join("exclude"), b"").expect("exclude");
    let work = repo.workdir().expect("work");
    std::fs::write(work.join("keep.txt"), "keep\n").expect("keep");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("keep.txt")).expect("add");
    index.write().expect("index");
    let tree = repo
        .find_tree(index.write_tree().expect("tree"))
        .expect("tree");
    let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
    repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
        .expect("commit");
    drop(tree);
    repo
}

fn new_work() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    let work = repo.workdir().expect("work").to_path_buf();
    drop(repo);
    (tmp, work)
}

fn host(reload: &super::super::session::HistoryReload) -> adw::ApplicationWindow {
    reload
        .overlay
        .root()
        .and_then(|root| root.downcast().ok())
        .expect("window")
}

fn open_file(work: &Path, rel: &str) -> super::super::session::HistoryReload {
    let reload = crate::window::center_open::test_reload();
    super::super::load_history(work, &reload);
    super::super::stop_status_poll(&reload);
    super::super::show_repo_tab(&reload, crate::workdir::RepoTab::Repository, false);
    crate::test_support::pump_until("repo opened", || reload.opened_repo.borrow().is_some());
    super::super::select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("file open", || {
        reload.editor.current_rel().as_deref() == Some(Path::new(rel)) && !reload.editor.is_dirty()
    });
    reload
}

fn app_of(window: &adw::ApplicationWindow) -> adw::Application {
    window
        .application()
        .and_then(|app| app.downcast().ok())
        .expect("app")
}

fn second_window(app: &adw::Application) -> super::super::session::HistoryReload {
    super::super::spawn_window(app, &[]);
    let reload = crate::window::center_open::take_stashed_reload();
    for window in app.windows() {
        window.set_visible(false);
        crate::test_support::track_window(&window);
    }
    reload
}

fn fake_busy(reload: &super::super::session::HistoryReload, repo: &Path) {
    if let Some(id) = reload.tools_busy_tick.borrow_mut().take() {
        id.remove();
    }
    let page = reload
        .tools_tabs
        .append(&gtk::Box::new(gtk::Orientation::Vertical, 0));
    page.set_keyword(&crate::pane::tools_tab_id(9, repo));
    reload.tools_busy.borrow_mut().insert(9);
}

fn walk(widget: &gtk::Widget, visit: &mut dyn FnMut(&gtk::Widget)) {
    visit(widget);
    let mut child = widget.first_child();
    while let Some(node) = child {
        walk(&node, visit);
        child = node.next_sibling();
    }
}

fn problem_dialogs() -> Vec<adw::AlertDialog> {
    let mut found = Vec::new();
    let mut consider = |widget: &gtk::Widget| {
        if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
            let heading = dialog.heading().unwrap_or_default();
            if heading.contains("Close window") || heading.contains("Quit Git Manager") {
                found.push(dialog);
            }
        }
    };
    for widget in gtk::Window::list_toplevels() {
        walk(&widget, &mut consider);
    }
    found
}

fn has_button(dialog: &adw::AlertDialog, text: &str) -> bool {
    let hit = Rc::new(Cell::new(false));
    let flag = hit.clone();
    walk(dialog.upcast_ref(), &mut move |widget| {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(text) {
                flag.set(true);
            }
        }
    });
    hit.get()
}

fn press_response(dialog: &adw::AlertDialog, id: &str) {
    let label = dialog.response_label(id);
    assert!(!label.is_empty(), "missing {id}");
    let hit = Rc::new(Cell::new(false));
    let flag = hit.clone();
    let text = label.to_string();
    walk(dialog.upcast_ref(), &mut |widget| {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(text.as_str()) {
                button.emit_clicked();
                flag.set(true);
            }
        }
    });
    assert!(hit.get(), "clicked {text}");
    crate::test_support::drain_pending();
}

fn request_close(window: &adw::ApplicationWindow) {
    window.present();
    crate::test_support::drain_pending();
    window.close();
}

fn disk(work: &Path, rel: &str) -> String {
    std::fs::read_to_string(work.join(rel)).expect("disk")
}

fn toast_widget_count(reload: &super::super::session::HistoryReload) -> usize {
    let mut count = 0;
    let mut note = |widget: &gtk::Widget| {
        let name = widget.type_().name();
        if name.contains("Toast") && !name.contains("Overlay") {
            count += 1;
        }
    };
    walk(reload.overlay.upcast_ref(), &mut note);
    walk(reload.island_toast_sink.upcast_ref(), &mut note);
    count
}

fn toast_text(reload: &super::super::session::HistoryReload) -> String {
    let mut text = String::new();
    let mut note = |widget: &gtk::Widget| {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            if !label.text().is_empty() {
                text.push_str(label.text().as_str());
                text.push('\n');
            }
        }
    };
    walk(reload.overlay.upcast_ref(), &mut note);
    walk(reload.island_toast_sink.upcast_ref(), &mut note);
    text
}

fn present_editor(reload: &super::super::session::HistoryReload) {
    let window = host(reload);
    window.present();
    crate::test_support::drain_pending();
}

#[gtk::test]
fn close_dirty_buffer_saves_and_closes() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("edited\n");
    assert!(reload.editor.is_dirty());
    let window = host(&reload);
    request_close(&window);
    crate::test_support::pump_until("closed", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(!window.is_visible(), "window closes");
    assert!(problem_dialogs().is_empty(), "no dialog");
    assert_eq!(disk(&work, "keep.txt"), "edited\n");
    let shown = toast_text(&reload);
    assert_eq!(
        toast_widget_count(&reload),
        0,
        "a successful close showed a toast: {shown}"
    );
}

#[gtk::test]
fn quit_action_routes_through_close_gate() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("edited\n");
    let window = host(&reload);
    let app = app_of(&window);
    window.present();
    crate::test_support::drain_pending();
    app.activate_action("quit", None);
    crate::test_support::pump_until("quit", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(!window.is_visible(), "quit closes");
    assert!(problem_dialogs().is_empty());
    assert_eq!(disk(&work, "keep.txt"), "edited\n");
}

#[gtk::test]
fn close_saves_before_task_popup() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("edited\n");
    fake_busy(&reload, &work);
    let window = host(&reload);
    request_close(&window);
    crate::test_support::pump_until("dialog", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(window.is_visible(), "window stays");
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    assert_eq!(disk(&work, "keep.txt"), "edited\n");
    let body = dialog.body().to_string();
    assert!(body.contains("task running"), "{body}");
    assert!(!body.contains("couldn't be saved"), "{body}");
    let force = dialog.response_label("force");
    assert!(force == "Close anyway" || force == "Quit anyway", "{force}");
    press_response(&dialog, "cancel");
    assert!(!reload.close_pending.get());
    assert!(window.is_visible());
}

#[gtk::test]
fn close_save_failure_blocks_and_logs() {
    let _windows = crate::test_support::window_permit();
    let logs = LogDirs::arm();
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "chmod is ineffective as root"
    );
    let (_tmp, work) = new_work();
    let file = work.join("keep.txt");
    let before = disk(&work, "keep.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).expect("chmod");
    let reload = open_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("edited\n");
    let window = host(&reload);
    request_close(&window);
    crate::test_support::pump_until("failure dialog", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(window.is_visible());
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    let body = dialog.body().to_string();
    let name = crate::recents::basename_label(&work);
    assert!(
        body.contains(&format!("{name}: file couldn't be saved")),
        "{body}"
    );
    assert!(has_button(&dialog, "Open Log"));
    assert_eq!(
        dialog.response_label("force").as_str(),
        "Quit without saving"
    );
    assert!(reload.editor.is_dirty());
    let log = work
        .join(".git-mgr")
        .join(crate::worktree::mgr::GIT_MGR_LOG);
    let written = std::fs::read_dir(&log)
        .expect("log dir")
        .next()
        .expect("log file")
        .expect("entry")
        .path();
    let text = std::fs::read_to_string(&written).expect("log");
    assert!(text.contains("kind=write"), "{text}");
    assert!(text.contains("keep.txt"), "{text}");
    assert!(
        text.contains(&format!("version={}", crate::pack::manifest::APP_VERSION)),
        "{text}"
    );
    assert!(!text.contains("edited"), "{text}");
    press_response(&dialog, "cancel");
    assert!(window.is_visible());
    let after_cancel = std::fs::read_to_string(&written).expect("log");
    assert!(after_cancel.contains("outcome=cancel"), "{after_cancel}");
    request_close(&window);
    crate::test_support::pump_until("second dialog", || !problem_dialogs().is_empty());
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    press_response(&dialog, "force");
    crate::test_support::pump_until("forced", || !window.is_visible());
    assert_eq!(disk(&work, "keep.txt"), before);
    assert!(logs.state().is_dir());
}

#[gtk::test]
fn close_missing_file_is_a_failure() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("edited\n");
    assert!(reload.editor.is_dirty());
    let window = host(&reload);
    window.present();
    crate::test_support::drain_pending();
    std::fs::remove_file(work.join("keep.txt")).expect("unlink");
    window.close();
    crate::test_support::pump_until("missing dialog", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(window.is_visible(), "missing file keeps the window");
    assert!(!problem_dialogs().is_empty());
}

#[gtk::test]
fn log_falls_back_when_repo_unwritable() {
    let _windows = crate::test_support::window_permit();
    let logs = LogDirs::arm();
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "chmod is ineffective as root"
    );
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("Repo");
    std::fs::create_dir_all(&work).expect("work");
    let mgr = crate::worktree::mgr::mgr_root(&work);
    std::fs::create_dir_all(&mgr).expect("mgr");
    std::fs::set_permissions(&mgr, std::fs::Permissions::from_mode(0o555)).expect("mode");
    let entry = crate::worktree::close_log::LogEntry {
        at: "2026-10-17T10:00:00-07:00",
        version: "0.4.0",
        file: Some("keep.txt"),
        kind: "write",
        error: "Permission denied (os error 13)",
        outcome: "pending",
    };
    let path = crate::worktree::close_log::write_save_failure(
        &work,
        Some(logs.state().as_os_str()),
        None,
        &entry,
    )
    .expect("fallback");
    let expect = logs
        .state()
        .join("git-manager")
        .join(crate::worktree::mgr::GIT_MGR_LOG)
        .join("git-mgr-Repo.log");
    assert_eq!(path, expect);
    assert!(path.is_file());
    let dialog = build_close_problems_dialog(
        CloseScope::LastWindowOrQuit,
        &[CloseProblem::SaveFailed { repo: work.clone() }],
        Some(&path),
    );
    assert_eq!(dialog.response_label("open-log").as_str(), "Open Log");
    assert!(!dialog.body().to_string().contains(BOTH_WRITES_FAILED));
    std::fs::set_permissions(&mgr, std::fs::Permissions::from_mode(0o755)).expect("restore");
}

#[gtk::test]
fn quit_combines_all_windows() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp_a, work_a) = new_work();
    let (_tmp_b, work_b) = new_work();
    let reload_a = open_file(&work_a, "keep.txt");
    reload_a.editor.set_buffer_text_for_test("edited\n");
    let window_a = host(&reload_a);
    let app = app_of(&window_a);
    let reload_b = second_window(&app);
    super::super::load_history(&work_b, &reload_b);
    super::super::stop_status_poll(&reload_b);
    crate::test_support::pump_until("second repo", || reload_b.opened_repo.borrow().is_some());
    fake_busy(&reload_b, &work_b);
    let window_b = host(&reload_b);
    window_a.present();
    window_b.present();
    crate::test_support::drain_pending();
    app.activate_action("quit", None);
    crate::test_support::pump_until("combined", || {
        !problem_dialogs().is_empty() || !window_a.is_visible()
    });
    assert_eq!(problem_dialogs().len(), 1);
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    let body = dialog.body().to_string();
    assert_eq!(body.matches("task running").count(), 1, "{body}");
    assert!(!body.contains("couldn't be saved"), "{body}");
    assert_eq!(dialog.response_label("force").as_str(), "Quit anyway");
    assert!(!has_button(&dialog, "Open Log"));
    assert_eq!(disk(&work_a, "keep.txt"), "edited\n");
    press_response(&dialog, "cancel");
    assert!(window_a.is_visible() && window_b.is_visible());
    assert!(!reload_a.close_pending.get());
    assert!(!reload_b.close_pending.get());
}

#[gtk::test]
fn close_headings_follow_scope() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    assert_eq!(close_heading(CloseScope::Window), "Close window?");
    assert_eq!(
        close_heading(CloseScope::LastWindowOrQuit),
        "Quit Git Manager?"
    );
    assert_eq!(force_label(CloseScope::Window, false), "Close anyway");
    assert_eq!(
        force_label(CloseScope::LastWindowOrQuit, false),
        "Quit anyway"
    );
    let (_tmp_a, work_a) = new_work();
    let (_tmp_b, _work_b) = new_work();
    let reload_a = open_file(&work_a, "keep.txt");
    let window_a = host(&reload_a);
    let app = app_of(&window_a);
    let reload_b = second_window(&app);
    let window_b = host(&reload_b);
    fake_busy(&reload_a, &work_a);
    window_b.present();
    crate::test_support::drain_pending();
    request_close(&window_a);
    crate::test_support::pump_until("non-last", || !problem_dialogs().is_empty());
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    assert_eq!(dialog.heading().as_deref(), Some("Close window?"));
    assert_eq!(dialog.response_label("force").as_str(), "Close anyway");
    press_response(&dialog, "cancel");
    request_close(&window_b);
    crate::test_support::pump_until("other closed", || !window_b.is_visible());
    request_close(&window_a);
    crate::test_support::pump_until("last", || !problem_dialogs().is_empty());
    let dialog = problem_dialogs().into_iter().next().expect("dialog");
    assert_eq!(dialog.heading().as_deref(), Some("Quit Git Manager?"));
    assert_eq!(dialog.response_label("force").as_str(), "Quit anyway");
}

#[gtk::test]
fn cancelled_close_keeps_auto_archive_armed() {
    let _windows = crate::test_support::window_permit();
    let _logs = LogDirs::arm();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    fake_busy(&reload, &work);
    assert!(!reload
        .archive_quit
        .load(std::sync::atomic::Ordering::SeqCst));
    let window = host(&reload);
    request_close(&window);
    crate::test_support::pump_until("archive dialog", || !problem_dialogs().is_empty());
    press_response(
        &problem_dialogs().into_iter().next().expect("dialog"),
        "cancel",
    );
    assert!(!reload
        .archive_quit
        .load(std::sync::atomic::Ordering::SeqCst));
    assert!(!reload.close_pending.get());
}

#[gtk::test]
fn loading_file_close_is_clean() {
    let _windows = crate::test_support::window_permit();
    let logs = LogDirs::arm();
    let _hold = HoldGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "big.txt";
    let body = "x".repeat(80 * 1024);
    std::fs::write(work.join(rel), &body).expect("big");
    let stamp = std::fs::metadata(work.join(rel))
        .expect("meta")
        .modified()
        .expect("mtime");
    let reload = open_file(&work, "keep.txt");
    crate::workdir::set_stream_hold(true);
    super::super::select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("loading", || {
        matches!(
            reload.editor.load_phase_for_test(),
            crate::editor::LoadPhase::Loading { .. }
        )
    });
    assert!(!reload.editor.is_dirty());
    let window = host(&reload);
    request_close(&window);
    crate::test_support::pump_until("loading close", || {
        !window.is_visible() || !problem_dialogs().is_empty()
    });
    assert!(!window.is_visible(), "clean load closes");
    assert!(problem_dialogs().is_empty());
    let now = std::fs::metadata(work.join(rel))
        .expect("meta")
        .modified()
        .expect("mtime");
    assert_eq!(now, stamp);
    assert!(std::fs::read_dir(logs.state())
        .expect("state")
        .next()
        .is_none());
    assert!(!work
        .join(".git-mgr")
        .join(crate::worktree::mgr::GIT_MGR_LOG)
        .exists());
}

#[test]
fn problems_dialog_lists_saves_before_tasks() {
    let alpha = PathBuf::from("/tmp/alpha");
    let zeta = PathBuf::from("/tmp/zeta");
    let problems = [
        CloseProblem::TaskRunning { repo: zeta.clone() },
        CloseProblem::SaveFailed {
            repo: alpha.clone(),
        },
        CloseProblem::TaskRunning {
            repo: alpha.clone(),
        },
        CloseProblem::SaveFailed { repo: zeta.clone() },
    ];
    let ordered = ordered_problems(&problems);
    let lines: Vec<String> = ordered.iter().map(problem_line).collect();
    assert_eq!(
        lines,
        vec![
            "alpha: file couldn't be saved".to_string(),
            "zeta: file couldn't be saved".to_string(),
            "alpha: task running".to_string(),
            "zeta: task running".to_string(),
        ]
    );
}

#[gtk::test]
fn both_writes_failed_line() {
    let _windows = crate::test_support::window_permit();
    let dialog = build_close_problems_dialog(
        CloseScope::LastWindowOrQuit,
        &[CloseProblem::SaveFailed {
            repo: PathBuf::from("/tmp/demo"),
        }],
        None,
    );
    let body = dialog.body().to_string();
    assert!(body.contains(BOTH_WRITES_FAILED), "{body}");
    assert!(!has_button(&dialog, "Open Log"));
    assert_eq!(BOTH_WRITES_FAILED, "The report couldn't be saved anywhere.");
}

#[gtk::test]
fn rule_change_refreshes_open_window() {
    let _windows = crate::test_support::window_permit();
    let _lock = crate::worktree::app_ignore::snapshot_test_lock();
    let settings = crate::settings::load().expect("schema");
    let _ = crate::settings::reset_global_ignore_rules(&settings);
    crate::worktree::app_ignore::set_snapshot(crate::worktree::app_ignore::default_rules());
    let (_tmp, work) = new_work();
    let probe = "git-mgr-dbg16-probe.txt";
    std::fs::write(work.join(probe), "probe\n").expect("probe");
    let reload = open_file(&work, "keep.txt");
    super::super::show_repo_tab(&reload, crate::workdir::RepoTab::Repository, false);
    super::super::files_changes::refresh_changes(&reload);
    assert!(status_has(&reload, probe), "probe starts visible");
    let live = reload.settings.clone().expect("settings");
    crate::settings::store_global_ignore_rules(&live, &[probe.to_string()]).expect("store");
    crate::test_support::drain_pending();
    let reload_wait = reload.clone();
    crate::test_support::pump_until("probe ignored", move || {
        !status_has(&reload_wait, probe) && files_dimmed(&reload_wait, probe)
    });
    let _ = crate::settings::reset_global_ignore_rules(&live);
    crate::worktree::app_ignore::set_snapshot(crate::worktree::app_ignore::default_rules());
}

fn status_has(reload: &super::super::session::HistoryReload, probe: &str) -> bool {
    if reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_some_and(|status| status.entries.iter().any(|entry| entry.path == probe))
    {
        return true;
    }
    let listed = reload.changes.change_rows.borrow();
    let in_model = listed
        .unstaged
        .iter()
        .chain(listed.staged.iter())
        .chain(listed.conflicts.iter())
        .any(|row| row.path == probe);
    drop(listed);
    if in_model {
        return true;
    }
    let mut index = 0;
    while let Some(row) = reload.changes.unstaged.row_at_index(index) {
        if super::super::files_changes::change_row_path(&row).as_deref() == Some(probe) {
            return true;
        }
        index += 1;
    }
    false
}

fn files_listed(reload: &super::super::session::HistoryReload, probe: &str) -> bool {
    let mut index = 0;
    while let Some(row) = reload.changes.files.row_at_index(index) {
        if super::super::files_changes::change_row_path(&row).as_deref() == Some(probe) {
            return true;
        }
        index += 1;
    }
    false
}

fn files_dimmed(reload: &super::super::session::HistoryReload, probe: &str) -> bool {
    let mut index = 0;
    while let Some(row) = reload.changes.files.row_at_index(index) {
        if super::super::files_changes::change_row_path(&row).as_deref() == Some(probe) {
            return name_dimmed(row.upcast_ref());
        }
        index += 1;
    }
    false
}

fn name_dimmed(widget: &gtk::Widget) -> bool {
    if widget.has_css_class("files-ignored") {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if name_dimmed(&node) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

#[gtk::test]
fn autosave_failure_toasts_on_unwritable_file() {
    let _windows = crate::test_support::window_permit();
    assert_ne!(
        unsafe { libc::geteuid() },
        0,
        "chmod is ineffective as root"
    );
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    present_editor(&reload);
    let file = work.join("keep.txt");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o444)).expect("chmod");
    reload.editor.set_buffer_text_for_test("edited\n");
    let before = toast_widget_count(&reload);
    assert!(
        !super::super::save_editor_file_auto(&reload),
        "autosave wrote a read-only file"
    );
    crate::test_support::drain_pending();
    let after = toast_widget_count(&reload);
    assert!(
        after > before,
        "toast widgets before {before}, after {after}"
    );
    let text = toast_text(&reload);
    assert!(
        text.contains("Could not save file:"),
        "permission toast missing: {text}"
    );
    assert_eq!(disk(&work, "keep.txt"), "keep\n");
}

#[gtk::test]
fn autosave_failure_toasts_when_file_changed_on_disk() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    present_editor(&reload);
    let file = work.join("keep.txt");
    let older = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(10);
    std::fs::write(&file, "other\n").expect("outside");
    std::fs::File::options()
        .write(true)
        .open(&file)
        .expect("open")
        .set_modified(older)
        .expect("mtime");
    reload.editor.set_buffer_text_for_test("edited\n");
    let before = toast_widget_count(&reload);
    assert!(
        !super::super::save_editor_file_auto(&reload),
        "autosave wrote over an outside edit"
    );
    crate::test_support::drain_pending();
    let after = toast_widget_count(&reload);
    assert!(
        after > before,
        "toast widgets before {before}, after {after}"
    );
    let text = toast_text(&reload);
    assert!(
        text.contains("This file changed on disk and was not saved."),
        "disk toast missing: {text}"
    );
    assert_eq!(disk(&work, "keep.txt"), "other\n");
}

#[gtk::test]
fn autosave_failure_toasts_on_archive_hold() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    present_editor(&reload);
    reload.editor.set_buffer_text_for_test("edited\n");
    reload.editor.set_editing_frozen(true);
    let before = toast_widget_count(&reload);
    assert!(
        !super::super::save_editor_file_auto(&reload),
        "autosave wrote while archiving"
    );
    crate::test_support::drain_pending();
    let after = toast_widget_count(&reload);
    assert!(
        after > before,
        "toast widgets before {before}, after {after}"
    );
    let text = toast_text(&reload);
    assert!(
        text.contains(crate::library::archive_write::ARCHIVE_HOLD_NOTICE),
        "archive hold toast missing: {text}"
    );
    assert_eq!(disk(&work, "keep.txt"), "keep\n");
}

#[gtk::test]
fn autosave_failure_toasts_when_no_repo_is_open() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = new_work();
    let reload = open_file(&work, "keep.txt");
    present_editor(&reload);
    reload.editor.set_buffer_text_for_test("edited\n");
    reload.opened_repo.replace(None);
    let before = toast_widget_count(&reload);
    assert!(
        !super::super::save_editor_file_auto(&reload),
        "autosave wrote with no repository"
    );
    crate::test_support::drain_pending();
    let after = toast_widget_count(&reload);
    assert!(
        after > before,
        "toast widgets before {before}, after {after}"
    );
    let text = toast_text(&reload);
    assert!(
        text.contains("Could not save file: no repository is open."),
        "no-repo toast missing: {text}"
    );
    assert_eq!(disk(&work, "keep.txt"), "keep\n");
}

#[gtk::test]
fn user_app_rule_reaches_sync_and_files_row() {
    let _windows = crate::test_support::window_permit();
    let _lock = crate::worktree::app_ignore::snapshot_test_lock();
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            crate::worktree::app_ignore::set_snapshot(crate::worktree::app_ignore::default_rules());
        }
    }
    let _restore = Restore;
    let hidden = "note.dbg16b-hide";
    let visible = "visible.txt";
    crate::worktree::app_ignore::set_snapshot(vec![
        ".git-mgr/log/".to_string(),
        "*.dbg16b-hide".to_string(),
    ]);
    let (_tmp, work) = new_work();
    std::fs::write(work.join(hidden), "hide\n").expect("hide");
    std::fs::write(work.join(visible), "show\n").expect("show");
    let reload = open_file(&work, "keep.txt");
    super::super::rebuild_ignore_set(&reload);
    super::super::apply_tree_rows(&reload);
    assert!(files_listed(&reload, hidden), "files row missing");
    assert!(
        files_dimmed(&reload, hidden),
        "files row was not dimmed by the app rule"
    );
    assert!(files_listed(&reload, visible), "visible row missing");
    assert!(
        !files_dimmed(&reload, visible),
        "an unmatched file was dimmed"
    );

    let sync = crate::host::linux::common::worktree::gitignore_sync::GitignoreSync::new();
    sync.note_open(Some(Path::new("keep.txt")), Some(&work));
    sync.wire();
    sync.button.emit_clicked();
    crate::test_support::pump_until("sync compare finished", || sync.plan().is_some());
    let plan = sync.plan();
    assert!(plan.is_some(), "sync compare produced no plan");
    let plan = plan.unwrap();
    let add: Vec<&str> = plan.add.iter().map(|row| row.rel.as_str()).collect();
    assert!(
        add.contains(&visible),
        "sync compare did not walk {visible}: {add:?}"
    );
    assert!(
        !add.contains(&hidden),
        "sync compare still wants to add {hidden}: {add:?}"
    );
}
