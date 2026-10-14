//! Catalog clone and Clone & Archive join the window queue (clone step 11e).

use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

use gtk::prelude::*;

use super::CloneJob;
use crate::app::window::github_home::{do_clone_archive, do_github_clone, ensure_clone_owner};
use crate::app::window::session::HistoryReload;
use crate::library::clone_batch::RowState;

fn pump_until(why: &str, ready: impl Fn() -> bool) {
    let start = Instant::now();
    while !ready() {
        assert!(start.elapsed() < Duration::from_secs(20), "{why} timed out");
        let _ = gtk::glib::MainContext::default().iteration(true);
    }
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
        "file:///tmp/acme-app",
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
    let src = include_str!("../github_home.rs");
    assert!(
        !src.contains("A clone is already in progress."),
        "the inflight refusal toast is gone"
    );
    assert!(
        !src.contains("github_clone_inflight"),
        "the inflight flag is gone"
    );
}
