//! One close and quit gate. Save first, then list problems.
//!
//! A clean close proceeds. A failed save or a running Tools task holds the
//! window until the dialog resolves. Nothing here writes a git ignore file.

use std::cell::RefCell;
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::prelude::WidgetExt;

use super::session::HistoryReload;
use super::{
    apply_confirm_keys, collect_tools_busy_repos, try_save_editor_file, ConfirmDefault, EditorSave,
    SaveFailKind,
};
use crate::pack::manifest::APP_VERSION;
use crate::recents;
use crate::worktree::close_log::{self, LogEntry};

/// Shown when neither the repository log nor the state-home log can be written.
pub(crate) const BOTH_WRITES_FAILED: &str = "The report couldn't be saved anywhere.";

const RESPONSE_FORCE: &str = "force";
const RESPONSE_LOG: &str = "open-log";

/// Whose windows this dialog is closing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CloseScope {
    /// One window, and another stays open.
    Window,
    /// The last window, or Ctrl+Q.
    LastWindowOrQuit,
}

/// One line in the problems dialog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CloseProblem {
    /// The silent save did not write.
    SaveFailed { repo: PathBuf },
    /// A Tools task is still running in this repository.
    TaskRunning { repo: PathBuf },
}

impl CloseProblem {
    fn repo(&self) -> &Path {
        match self {
            Self::SaveFailed { repo } | Self::TaskRunning { repo } => repo,
        }
    }

    fn is_save(&self) -> bool {
        matches!(self, Self::SaveFailed { .. })
    }
}

#[cfg(test)]
thread_local! {
    static LOG_DIRS: RefCell<Option<(Option<OsString>, Option<OsString>)>> =
        const { RefCell::new(None) };
}

/// Tests pass a temp state home. Production reads the process environment.
#[cfg(test)]
pub(crate) fn set_log_dirs_for_test(
    state: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
) {
    LOG_DIRS.with(|slot| {
        *slot.borrow_mut() = Some((
            state.map(std::ffi::OsStr::to_os_string),
            home.map(std::ffi::OsStr::to_os_string),
        ));
    });
}

#[cfg(test)]
pub(crate) fn clear_log_dirs_for_test() {
    LOG_DIRS.with(|slot| *slot.borrow_mut() = None);
}

fn log_dirs() -> (Option<OsString>, Option<OsString>) {
    #[cfg(test)]
    {
        if let Some(pair) = LOG_DIRS.with(|slot| slot.borrow().clone()) {
            return pair;
        }
    }
    (std::env::var_os("XDG_STATE_HOME"), std::env::var_os("HOME"))
}

thread_local! {
    static BOUND: RefCell<Vec<(glib::WeakRef<adw::ApplicationWindow>, HistoryReload)>> =
        const { RefCell::new(Vec::new()) };
}

/// Remember which session belongs to `window`.
pub(crate) fn bind_window(window: &adw::ApplicationWindow, reload: &HistoryReload) {
    BOUND.with(|slot| {
        let mut rows = slot.borrow_mut();
        rows.retain(|(weak, _)| weak.upgrade().is_some());
        let known = rows
            .iter()
            .any(|(weak, _)| weak.upgrade().is_some_and(|live| live == *window));
        if !known {
            rows.push((window.downgrade(), reload.clone()));
        }
    });
}

/// `app.quit` for this process. A second call does nothing.
pub(crate) fn install_quit_action(app: &adw::Application) {
    if app.lookup_action("quit").is_some() {
        return;
    }
    let quit = gio::SimpleAction::new("quit", None);
    quit.connect_activate(glib::clone!(
        #[weak]
        app,
        move |_, _| request_quit(&app)
    ));
    app.add_action(&quit);
}

/// Ctrl+Q. Save every window, then one dialog if anything is wrong.
pub(crate) fn request_quit(app: &adw::Application) {
    let rows = live_bound(app);
    if rows.is_empty() || rows.iter().any(|(_, reload)| reload.close_pending.get()) {
        return;
    }
    let (problems, logs) = gather(&rows);
    if problems.is_empty() {
        for (window, reload) in &rows {
            reload.close_approved.set(true);
            window.close();
        }
        return;
    }
    let host = app
        .active_window()
        .and_then(|window| window.downcast::<adw::ApplicationWindow>().ok())
        .unwrap_or_else(|| rows[0].0.clone());
    present_problems(&host, CloseScope::LastWindowOrQuit, &problems, &logs, rows);
}

/// Close-request handler. Proceed only when the close is clean or approved.
pub(crate) fn on_close_request(
    reload: &HistoryReload,
    window: &adw::ApplicationWindow,
) -> glib::Propagation {
    if reload.close_approved.get() {
        finish_close(reload);
        return glib::Propagation::Proceed;
    }
    if reload.close_pending.get() {
        return glib::Propagation::Stop;
    }
    let row = (window.clone(), reload.clone());
    let (problems, logs) = gather(std::slice::from_ref(&row));
    if problems.is_empty() {
        reload.close_approved.set(true);
        finish_close(reload);
        return glib::Propagation::Proceed;
    }
    let scope = if other_app_windows(window) {
        CloseScope::Window
    } else {
        CloseScope::LastWindowOrQuit
    };
    present_problems(window, scope, &problems, &logs, vec![row]);
    glib::Propagation::Stop
}

/// Heading for `scope`.
#[must_use]
pub(crate) fn close_heading(scope: CloseScope) -> &'static str {
    match scope {
        CloseScope::Window => "Close window?",
        CloseScope::LastWindowOrQuit => "Quit Git Manager?",
    }
}

/// One body line. Save failures and tasks use the repository's folder name.
#[must_use]
pub(crate) fn problem_line(problem: &CloseProblem) -> String {
    let name = recents::basename_label(problem.repo());
    if problem.is_save() {
        format!("{name}: file couldn't be saved")
    } else {
        format!("{name}: task running")
    }
}

/// Save failures first, then running tasks. Each group is by folder name.
#[must_use]
pub(crate) fn ordered_problems(problems: &[CloseProblem]) -> Vec<CloseProblem> {
    let mut saves = Vec::new();
    let mut tasks = Vec::new();
    for problem in problems {
        if problem.is_save() {
            saves.push(problem.clone());
        } else {
            tasks.push(problem.clone());
        }
    }
    let by_name = |left: &CloseProblem, right: &CloseProblem| {
        recents::basename_label(left.repo())
            .cmp(&recents::basename_label(right.repo()))
            .then_with(|| left.repo().cmp(right.repo()))
    };
    saves.sort_by(by_name);
    tasks.sort_by(by_name);
    saves.extend(tasks);
    saves
}

/// Red-button label for `scope` when `save_failed` is known.
#[must_use]
pub(crate) fn force_label(scope: CloseScope, save_failed: bool) -> &'static str {
    match (scope, save_failed) {
        (CloseScope::Window, true) => "Close without saving",
        (CloseScope::Window, false) => "Close anyway",
        (CloseScope::LastWindowOrQuit, true) => "Quit without saving",
        (CloseScope::LastWindowOrQuit, false) => "Quit anyway",
    }
}

/// The problems dialog. `log` is the file Open Log launches, when one was written.
#[must_use]
pub(crate) fn build_close_problems_dialog(
    scope: CloseScope,
    problems: &[CloseProblem],
    log: Option<&Path>,
) -> adw::AlertDialog {
    let ordered = ordered_problems(problems);
    let save_failed = ordered.iter().any(CloseProblem::is_save);
    let mut lines: Vec<String> = ordered.iter().map(problem_line).collect();
    if save_failed && log.is_none() {
        lines.push(BOTH_WRITES_FAILED.to_string());
    }
    let dialog = adw::AlertDialog::builder()
        .heading(close_heading(scope))
        .body(lines.join("\n"))
        .build();
    dialog.add_response("cancel", "Cancel");
    if save_failed && log.is_some() {
        dialog.add_response(RESPONSE_LOG, "Open Log");
    }
    dialog.add_response(RESPONSE_FORCE, force_label(scope, save_failed));
    dialog.set_response_appearance(RESPONSE_FORCE, adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    clear_body_selection(&dialog);
    dialog
}

fn clear_body_selection(dialog: &adw::AlertDialog) {
    dialog.connect_map(|dialog| {
        let dialog = dialog.clone();
        glib::idle_add_local_once(move || {
            clear_labels(dialog.upcast_ref());
            if let Some(extra) = dialog.extra_child() {
                clear_labels(&extra);
            }
        });
    });
}

fn clear_labels(widget: &gtk::Widget) {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        label.set_selectable(false);
        label.select_region(0, 0);
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        clear_labels(&node);
        child = node.next_sibling();
    }
}

fn present_problems(
    host: &adw::ApplicationWindow,
    scope: CloseScope,
    problems: &[CloseProblem],
    logs: &[PathBuf],
    involved: Vec<(adw::ApplicationWindow, HistoryReload)>,
) {
    for (_, reload) in &involved {
        reload.close_pending.set(true);
    }
    let dialog = build_close_problems_dialog(scope, problems, logs.first().map(PathBuf::as_path));
    let logs = logs.to_vec();
    dialog.connect_response(None, move |_, response| {
        let outcome = match response {
            "cancel" => "cancel",
            RESPONSE_LOG => "open-log",
            RESPONSE_FORCE => "quit",
            _ => return,
        };
        let at = now_stamp();
        for path in &logs {
            let _ = close_log::append_outcome(path, &at, outcome);
        }
        if response == RESPONSE_FORCE {
            for (window, reload) in &involved {
                reload.close_pending.set(false);
                reload.close_approved.set(true);
                window.close();
            }
            return;
        }
        for (_, reload) in &involved {
            reload.close_pending.set(false);
        }
        if response == RESPONSE_LOG {
            if let (Some(path), Some((_, reload))) = (logs.first(), involved.first()) {
                launch_log(reload, path);
            }
        }
    });
    dialog.present(Some(host));
}

fn launch_log(reload: &HistoryReload, path: &Path) {
    super::card_open_links::launch_path(reload, path, |err| {
        format!("Couldn't open the log: {err}")
    });
}

fn gather(rows: &[(adw::ApplicationWindow, HistoryReload)]) -> (Vec<CloseProblem>, Vec<PathBuf>) {
    let mut problems = Vec::new();
    let mut logs = Vec::new();
    for (_, reload) in rows {
        let (failure, log) = save_if_dirty(reload);
        if let Some(path) = log {
            logs.push(path);
        }
        if let Some(failure) = failure {
            let repo = failure
                .repo
                .clone()
                .unwrap_or_else(|| PathBuf::from("repository"));
            problems.push(CloseProblem::SaveFailed { repo });
        }
        let tasks = collect_tools_busy_repos(reload);
        for repo in tasks {
            problems.push(CloseProblem::TaskRunning { repo });
        }
    }
    (problems, logs)
}

fn save_if_dirty(reload: &HistoryReload) -> (Option<super::SaveFailure>, Option<PathBuf>) {
    if !reload.editor.is_dirty() {
        return (None, None);
    }
    match try_save_editor_file(reload) {
        EditorSave::Failed(failure) => {
            let log = write_failure(&failure);
            (Some(failure), log)
        }
        EditorSave::Saved | EditorSave::Nothing => (None, None),
    }
}

fn write_failure(failure: &super::SaveFailure) -> Option<PathBuf> {
    let repo = failure.repo.as_deref()?;
    let file = failure
        .rel
        .as_ref()
        .map(|rel| rel.to_string_lossy().into_owned());
    let at = now_stamp();
    let kind = kind_token(&failure.kind);
    let entry = LogEntry {
        at: &at,
        version: APP_VERSION,
        file: file.as_deref(),
        kind,
        error: &failure.detail,
        outcome: "pending",
    };
    let (state, home) = log_dirs();
    close_log::write_save_failure(repo, state.as_deref(), home.as_deref(), &entry).ok()
}

fn kind_token(kind: &SaveFailKind) -> &'static str {
    match kind {
        SaveFailKind::ArchiveHold => "archive-hold",
        SaveFailKind::NoRepo => "no-repo",
        SaveFailKind::NoFile => "no-file",
        SaveFailKind::ChangedOnDisk => "changed-on-disk",
        SaveFailKind::NotFound => "not-found",
        SaveFailKind::Write(_) => "write",
        SaveFailKind::StillLoading => "loading",
        SaveFailKind::ReadOnly => "read-only",
    }
}

fn now_stamp() -> String {
    glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format_iso8601().ok())
        .map(|text| text.to_string())
        .unwrap_or_else(|| "1970-01-01T00:00:00Z".to_string())
}

fn finish_close(reload: &HistoryReload) {
    if !crate::library::archive_write::quit_schedules_archive() {
        super::archive_auto::cancel_auto_archive(reload);
    }
    reload.editor.flush_undo_now();
}

fn other_app_windows(window: &adw::ApplicationWindow) -> bool {
    let Some(app) = window.application() else {
        return false;
    };
    let Ok(app) = app.downcast::<gtk::Application>() else {
        return false;
    };
    app.windows()
        .iter()
        .filter(|live| live.is_visible())
        .filter(|live| live.downcast_ref::<adw::ApplicationWindow>().is_some())
        .count()
        > 1
}

fn live_bound(app: &adw::Application) -> Vec<(adw::ApplicationWindow, HistoryReload)> {
    let wanted: Vec<adw::ApplicationWindow> = app
        .windows()
        .into_iter()
        .filter(|window| window.is_visible())
        .filter_map(|window| window.downcast().ok())
        .collect();
    BOUND.with(|slot| {
        let rows = slot.borrow();
        let mut out = Vec::new();
        for window in wanted {
            if let Some((_, reload)) = rows
                .iter()
                .find(|(weak, _)| weak.upgrade().is_some_and(|live| live == window))
            {
                out.push((window, reload.clone()));
            }
        }
        out
    })
}

#[cfg(test)]
#[path = "close_guard_tests.rs"]
mod tests;
