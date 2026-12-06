//! Catalog clone and Clone & Archive join the window queue (clone step 11e).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk::prelude::*;

use super::CloneJob;
use crate::app::window::github_home::{do_clone_archive, do_github_clone, ensure_clone_owner};
use crate::app::window::session::HistoryReload;
use crate::library::clone_batch::RowState;

fn pump_until(why: &str, ready: impl Fn() -> bool) {
    crate::test_support::pump_until_for(|| why.to_string(), 20_000, ready);
}

fn harness() -> (HistoryReload, gtk::Window) {
    let _ = adw::init();
    let reload = crate::app::window::center_open::test_reload();
    let window = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .expect("window");
    window.present();
    (reload, window)
}

fn fast_job(label: &str, fail_first: bool) -> CloneJob {
    let label = label.to_string();
    let tries = Arc::new(AtomicUsize::new(0));
    let run = Arc::new(move |_cancel: &Arc<std::sync::atomic::AtomicBool>| {
        let n = tries.fetch_add(1, Ordering::SeqCst);
        std::thread::sleep(Duration::from_millis(30));
        if fail_first && n == 0 {
            Err(format!("Couldn't clone: {label}"))
        } else {
            Ok(PathBuf::from(format!("/tmp/{label}")))
        }
    });
    CloneJob {
        run,
        on_ok: Rc::new(|_, _| {}),
        on_end: None,
    }
}

#[gtk::test]
fn clone_success_callback_ignores_failure_and_cancellation() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let owner = ensure_clone_owner(&reload);
    let calls = Rc::new(std::cell::Cell::new(0));
    let counted = calls.clone();
    owner.set_on_success(Rc::new(move || counted.set(counted.get() + 1)));
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));
    owner.finish(&cancel, Err("failure".into()));
    assert_eq!(calls.get(), 0, "failure played success sound");
    cancel.store(true, Ordering::SeqCst);
    owner.finish(&cancel, Ok(PathBuf::from("/tmp/cancelled")));
    assert_eq!(calls.get(), 0, "cancelled clone played success sound");
    cancel.store(false, Ordering::SeqCst);
    owner.finish(&cancel, Ok(PathBuf::from("/tmp/success")));
    assert_eq!(calls.get(), 1, "successful clone did not play exactly once");
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[gtk::test]
fn catalog_clone_enqueues_while_busy() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let root = tempfile::tempdir().expect("temp");
    let owner = ensure_clone_owner(&reload);
    owner.defer_start.set(true);
    do_github_clone(
        &reload,
        "acme/one",
        "file:///tmp/acme-one",
        &root.path().join("one"),
        crate::app::window::clone_open::CloneThen::Stay,
    );
    do_github_clone(
        &reload,
        "acme/two",
        "file:///tmp/acme-two",
        &root.path().join("two"),
        crate::app::window::clone_open::CloneThen::Stay,
    );
    assert_eq!(
        owner.batch.borrow().rows().len(),
        2,
        "a second catalog clone enqueues while one is already waiting"
    );
    assert!(owner.batch.borrow().holds("acme/two"));
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[gtk::test]
fn clone_and_archive_enqueues() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let root = tempfile::tempdir().expect("temp");
    let owner = ensure_clone_owner(&reload);
    owner.defer_start.set(true);
    do_github_clone(
        &reload,
        "acme/one",
        "file:///tmp/acme-one",
        &root.path().join("one"),
        crate::app::window::clone_open::CloneThen::Stay,
    );
    do_clone_archive(
        &reload,
        "acme/app",
        "app",
        "https://github.com/acme/app",
        root.path(),
    );
    assert!(
        owner.batch.borrow().holds("acme/app"),
        "Clone & Archive enqueues behind the catalog clone"
    );
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[gtk::test]
fn queue_runs_serial_fifo() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let owner = ensure_clone_owner(&reload);
    owner.defer_start.set(true);
    assert!(owner.enqueue_with("acme/a", Some(fast_job("a", false))));
    assert!(owner.enqueue_with("acme/b", Some(fast_job("b", false))));
    owner.defer_start.set(false);
    owner.changed();
    pump_until("both clones finish in order", || {
        owner.trace.lock().expect("trace").len() >= 4
    });
    let trace = owner.trace.lock().expect("trace").clone();
    assert_eq!(
        trace,
        vec![
            "start acme/a".to_string(),
            "finish acme/a".to_string(),
            "start acme/b".to_string(),
            "finish acme/b".to_string(),
        ],
        "the queue runs the older slug first, and the two runs do not overlap"
    );
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[gtk::test]
fn failed_item_keeps_retry() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let owner = ensure_clone_owner(&reload);
    assert!(owner.enqueue_with("acme/bad", Some(fast_job("bad", true))));
    pump_until("the failed row stays", || {
        owner
            .batch
            .borrow()
            .rows()
            .iter()
            .any(|row| matches!(row.state, RowState::Failed(_)) && row.slug == "acme/bad")
    });
    assert!(
        owner.retry_slug("acme/bad"),
        "Retry queues the failed clone again"
    );
    pump_until("retry finishes", || owner.batch.borrow().rows().is_empty());
    let trace = owner.trace.lock().expect("trace").clone();
    assert!(
        trace
            .iter()
            .filter(|line| line.starts_with("start "))
            .count()
            >= 2,
        "retry ran the clone again: {trace:?}"
    );
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[test]
fn no_already_in_progress_message() {
    let src = include_str!("github_home.rs");
    assert!(
        !src.contains("A clone is already in progress."),
        "the inflight refusal toast is gone"
    );
    assert!(
        !src.contains("github_clone_inflight"),
        "the inflight flag is gone"
    );
}

#[gtk::test]
fn ensure_clone_owner_tracks_live_locals_and_progress_ticks() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    let owner = ensure_clone_owner(&reload);
    reload
        .github_catalog_locals
        .borrow_mut()
        .insert("acme/later".to_string(), PathBuf::from("/tmp/later"));
    owner
        .panel
        .view
        .buffer()
        .set_text("https://github.com/acme/later");
    owner.panel.clone.emit_clicked();
    assert_eq!(
        owner.panel.error.label().as_str(),
        "Line 1 is already cloned.",
        "known closure reads live github_catalog_locals"
    );
    owner
        .tick_sender()
        .send(crate::git::CloneProgress {
            current: 4,
            total: 10,
        })
        .expect("send tick");
    let (tick, elapsed) = owner.current_progress();
    assert_eq!(tick.current, 4);
    assert_eq!(tick.total, 10);
    assert!(elapsed.is_some());
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}

#[gtk::test]
fn header_clone_button_shows_condensed_progress_and_panel_mounts_progress_area() {
    let _windows = crate::test_support::window_permit();
    let (reload, window) = harness();
    crate::app::window::library_picker::present_github_catalog(&reload);
    let pane = reload.github_catalog_pane.borrow().clone().expect("pane");
    assert_eq!(pane.clone_header_label.label().as_str(), "Clone");

    let owner = ensure_clone_owner(&reload);
    owner.panel.window.present();
    assert!(!owner.panel.progress_slot.is_visible());
    owner.defer_start.set(true);
    assert!(owner.enqueue_with("acme/one", Some(fast_job("one", false))));
    assert!(owner.enqueue_with("acme/two", Some(fast_job("two", false))));
    assert!(
        owner.panel.progress_slot.is_visible(),
        "ClonePanel shows the shared progress area while queued"
    );
    assert!(owner.progress.cancel_all.is_visible());
    assert_eq!(
        owner.progress.queue_label.label().as_str(),
        "1 of 2 · 2 pending"
    );
    assert_eq!(
        pane.clone_header_label.label().as_str(),
        "Clone (1/2)",
        "Repository Center header Clone button shows condensed progress"
    );

    owner.progress.cancel_all.emit_clicked();
    assert!(!owner.panel.progress_slot.is_visible());
    assert!(owner.batch.borrow().rows().is_empty());
    assert_eq!(
        pane.clone_header_label.label().as_str(),
        "Clone",
        "Cancel all returns the header Clone button to idle"
    );

    crate::app::window::library_picker::close_github_catalog(&reload);
    window.set_visible(false);
    owner.panel.window.set_visible(false);
}
