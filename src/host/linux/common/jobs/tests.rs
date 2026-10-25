use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::*;

fn wait_for(why: &str, ready: impl FnMut() -> bool) {
    crate::test_support::pump_until_for(|| why.to_string(), 5_000, ready);
}

fn wait_idle() {
    wait_for("worker threads still running", || live_workers() == 0);
}

/// Unblocks a worker that waits on this flag if the test fails first.
struct Release(Arc<AtomicBool>);

impl Drop for Release {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

#[gtk::test]
fn same_key_cancels_the_older_job() {
    let runner = JobRunner::new();
    let older = Arc::new(AtomicBool::new(false));
    let older_entered = Arc::new(AtomicBool::new(false));
    let older_flag = Arc::new(AtomicBool::new(false));
    let entered = Arc::clone(&older_entered);
    let flag = Arc::clone(&older_flag);
    let saw = Arc::clone(&older);
    let first = runner.spawn(
        "walk",
        Arc::clone(&older_flag),
        move || {
            entered.store(true, Ordering::SeqCst);
            while !flag.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            saw.store(true, Ordering::SeqCst);
        },
        |_| {},
    );
    wait_for("older job entered", || older_entered.load(Ordering::SeqCst));
    let other_flag = Arc::new(AtomicBool::new(false));
    let other_entered = Arc::new(AtomicBool::new(false));
    let other_seen = Arc::clone(&other_entered);
    let other_cancel = Arc::clone(&other_flag);
    let other = runner.spawn(
        "other",
        Arc::clone(&other_flag),
        move || {
            other_seen.store(true, Ordering::SeqCst);
            while !other_cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
        },
        |_| {},
    );
    let newer_flag = Arc::new(AtomicBool::new(false));
    let newer_entered = Arc::new(AtomicBool::new(false));
    let newer_seen = Arc::clone(&newer_entered);
    let newer_cancel = Arc::clone(&newer_flag);
    let second = runner.spawn(
        "walk",
        Arc::clone(&newer_flag),
        move || {
            newer_seen.store(true, Ordering::SeqCst);
            while !newer_cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
        },
        |_| {},
    );
    wait_for("older job saw cancel", || older.load(Ordering::SeqCst));
    assert!(
        older_flag.load(Ordering::SeqCst),
        "replacing the key left the older flag clear"
    );
    assert!(
        !other_flag.load(Ordering::SeqCst),
        "a different key was cancelled"
    );
    drop(second);
    drop(other);
    drop(first);
    wait_for("newer job entered", || newer_entered.load(Ordering::SeqCst));
    wait_for("other job entered", || other_entered.load(Ordering::SeqCst));
    wait_idle();
}

#[gtk::test]
fn stale_generation_is_not_delivered() {
    let runner = JobRunner::new();
    let release = Arc::new(AtomicBool::new(false));
    let _release = Release(Arc::clone(&release));
    let entered = Arc::new(AtomicBool::new(false));
    let older_done = Arc::new(AtomicBool::new(false));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let go = Arc::clone(&release);
    let started = Arc::clone(&entered);
    let finished = Arc::clone(&older_done);
    let older_seen = Rc::clone(&seen);
    let older_flag = Arc::new(AtomicBool::new(false));
    let older = runner.spawn(
        "walk",
        Arc::clone(&older_flag),
        move || {
            started.store(true, Ordering::SeqCst);
            while !go.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            finished.store(true, Ordering::SeqCst);
            "old"
        },
        move |value| {
            let Some(value) = value else {
                return;
            };
            let mut slot = older_seen.borrow_mut();
            slot.push(value);
        },
    );
    wait_for("stale job entered", || entered.load(Ordering::SeqCst));
    let newer_flag = Arc::new(AtomicBool::new(false));
    let newer_cancel = Arc::clone(&newer_flag);
    let newer = runner.spawn(
        "walk",
        Arc::clone(&newer_flag),
        move || {
            while !newer_cancel.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            "new"
        },
        |_| {},
    );
    release.store(true, Ordering::SeqCst);
    wait_for("stale worker left", || {
        older_done.load(Ordering::SeqCst) && live_workers() == 1
    });
    // The 16 ms poll has to run after the worker sends.
    crate::test_support::pump_for(80);
    let delivered = {
        let slot = seen.borrow();
        slot.clone()
    };
    assert!(
        delivered.is_empty(),
        "stale result was delivered: {delivered:?}"
    );
    drop(newer);
    drop(older);
    wait_idle();
    crate::test_support::pump_for(80);
    let delivered = {
        let slot = seen.borrow();
        slot.clone()
    };
    assert!(
        delivered.is_empty(),
        "a replaced result arrived after the newer job ended: {delivered:?}"
    );
}

#[gtk::test]
fn dropping_the_handle_cancels() {
    let runner = JobRunner::new();
    let entered = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::new(AtomicBool::new(false));
    let flag = Arc::new(AtomicBool::new(false));
    let started = Arc::clone(&entered);
    let saw = Arc::clone(&cancelled);
    let watch = Arc::clone(&flag);
    let handle = runner.spawn(
        "walk",
        Arc::clone(&flag),
        move || {
            started.store(true, Ordering::SeqCst);
            while !watch.load(Ordering::SeqCst) {
                thread::sleep(Duration::from_millis(2));
            }
            saw.store(true, Ordering::SeqCst);
        },
        |_| {},
    );
    wait_for("job entered", || entered.load(Ordering::SeqCst));
    drop(handle);
    wait_for("drop set the cancel flag", || {
        cancelled.load(Ordering::SeqCst)
    });
    assert!(flag.load(Ordering::SeqCst));
    wait_idle();
}

#[gtk::test]
fn finished_job_leaves_no_worker() {
    let runner = JobRunner::new();
    let got = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&got);
    let flag = Arc::new(AtomicBool::new(false));
    let handle = runner.spawn(
        "walk",
        flag,
        || 7u32,
        move |value| {
            *slot.borrow_mut() = value;
        },
    );
    wait_for("result delivered", || got.borrow().is_some());
    let value = {
        let slot = got.borrow();
        *slot
    };
    assert_eq!(value, Some(7));
    wait_idle();
    drop(handle);
    assert_eq!(live_workers(), 0);
    let value = {
        let slot = got.borrow();
        *slot
    };
    assert_eq!(value, Some(7));
}

#[gtk::test]
fn same_generation_delivers_each_job() {
    let runner = JobRunner::new();
    let seen = Rc::new(RefCell::new(Vec::new()));
    let first_seen = Rc::clone(&seen);
    let second_seen = Rc::clone(&seen);
    let first = runner
        .spawn_at(
            "draw",
            4,
            Arc::new(AtomicBool::new(false)),
            None,
            || "a",
            move |value| {
                let Some(value) = value else {
                    return;
                };
                first_seen.borrow_mut().push(value);
            },
            || {},
        )
        .expect("first sibling");
    let second = runner
        .spawn_at(
            "draw",
            4,
            Arc::new(AtomicBool::new(false)),
            None,
            || "b",
            move |value| {
                let Some(value) = value else {
                    return;
                };
                second_seen.borrow_mut().push(value);
            },
            || {},
        )
        .expect("second sibling");
    wait_for("both jobs delivered", || seen.borrow().len() == 2);
    let mut delivered = seen.borrow().clone();
    delivered.sort_unstable();
    assert_eq!(delivered, vec!["a", "b"]);
    drop(first);
    drop(second);
    wait_idle();
}

#[gtk::test]
fn newer_generation_drops_the_older() {
    let runner = JobRunner::new();
    let release = Arc::new(AtomicBool::new(false));
    let _release = Release(Arc::clone(&release));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let entered = Arc::new(AtomicBool::new(false));
    let started = Arc::clone(&entered);
    let go = Arc::clone(&release);
    let older_flag = Arc::new(AtomicBool::new(false));
    let older_seen = Rc::clone(&seen);
    let older = runner
        .spawn_at(
            "draw",
            1,
            Arc::clone(&older_flag),
            None,
            move || {
                started.store(true, Ordering::SeqCst);
                while !go.load(Ordering::SeqCst) {
                    thread::sleep(Duration::from_millis(2));
                }
                "old"
            },
            move |value| {
                let Some(value) = value else {
                    return;
                };
                older_seen.borrow_mut().push(value);
            },
            || {},
        )
        .expect("older generation");
    wait_for("older job entered", || entered.load(Ordering::SeqCst));
    let newer_seen = Rc::clone(&seen);
    let newer = runner
        .spawn_at(
            "draw",
            2,
            Arc::new(AtomicBool::new(false)),
            None,
            || "new",
            move |value| {
                let Some(value) = value else {
                    return;
                };
                newer_seen.borrow_mut().push(value);
            },
            || {},
        )
        .expect("newer generation");
    let stale = runner.spawn_at(
        "draw",
        1,
        Arc::new(AtomicBool::new(false)),
        None,
        || "stale",
        |_| {},
        || {},
    );
    assert!(stale.is_none(), "an older generation started");
    release.store(true, Ordering::SeqCst);
    wait_for("only the newer job is delivered", || {
        seen.borrow().as_slice() == ["new"]
    });
    crate::test_support::pump_for(80);
    assert_eq!(seen.borrow().as_slice(), ["new"]);
    assert!(
        older_flag.load(Ordering::SeqCst),
        "the newer generation left the older job running"
    );
    drop(newer);
    drop(older);
    wait_idle();
}

#[gtk::test]
fn done_runs_on_the_main_thread() {
    let runner = JobRunner::new();
    let main = thread::current().id();
    let saw = Rc::new(RefCell::new(None));
    let slot = Rc::clone(&saw);
    let handle = runner.spawn(
        "walk",
        Arc::new(AtomicBool::new(false)),
        || 1u8,
        move |value| {
            *slot.borrow_mut() = Some((thread::current().id(), value));
        },
    );
    wait_for("main-thread result", || saw.borrow().is_some());
    let (thread_id, value) = saw.borrow().expect("done ran");
    assert_eq!(thread_id, main);
    assert_eq!(value, Some(1));
    drop(handle);
    wait_idle();
}

#[gtk::test]
fn panic_still_runs_done_with_nothing() {
    let runner = JobRunner::new();
    let saw = Rc::new(RefCell::new(false));
    let slot = Rc::clone(&saw);
    let handle = runner.spawn(
        "walk",
        Arc::new(AtomicBool::new(false)),
        || -> u8 { panic!("compare worker failed") },
        move |value| {
            assert!(value.is_none());
            *slot.borrow_mut() = true;
        },
    );
    wait_for("empty outcome delivered", || *saw.borrow());
    drop(handle);
    wait_idle();
}

#[gtk::test]
fn dropping_one_of_three_delivers_the_other_two() {
    let runner = JobRunner::new();
    let release = Arc::new(AtomicBool::new(false));
    let _release = Release(Arc::clone(&release));
    let seen = Rc::new(RefCell::new(Vec::new()));
    let settled = Rc::new(Cell::new(0u8));
    let mut handles = Vec::new();
    for name in ["a", "b", "c"] {
        let go = Arc::clone(&release);
        let seen = Rc::clone(&seen);
        let settled = Rc::clone(&settled);
        let handle = runner
            .spawn_at(
                "draw",
                7,
                Arc::new(AtomicBool::new(false)),
                None,
                move || {
                    while !go.load(Ordering::SeqCst) {
                        thread::sleep(Duration::from_millis(2));
                    }
                    name
                },
                move |value| {
                    let Some(value) = value else {
                        return;
                    };
                    seen.borrow_mut().push(value);
                },
                move || {
                    settled.set(settled.get().saturating_add(1));
                },
            )
            .expect("sibling");
        handles.push(handle);
    }
    drop(handles.remove(1));
    release.store(true, Ordering::SeqCst);
    wait_for("every sibling settled", || settled.get() == 3);
    crate::test_support::pump_for(80);
    let mut delivered = seen.borrow().clone();
    delivered.sort_unstable();
    assert_eq!(delivered, vec!["a", "c"]);
    assert_eq!(settled.get(), 3);
    drop(handles);
    wait_idle();
}
