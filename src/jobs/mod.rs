//! Keyed background jobs whose results return on the GTK main thread.
//!
//! Dropping a handle cancels that job. [`JobRunner::spawn`] keeps one job
//! on a key and bumps its generation, so a result that arrives late is not
//! delivered. [`JobRunner::spawn_at`] keeps several jobs at one generation.
//! A newer generation cancels that key. Sync tracking uses `spawn`.
//! Preview uses `spawn_at` for PDF draws and PDF reads. Apply and undo
//! stay on their own threads.
//!
//! glib 0.22 has no `MainContext::channel`. The worker sends on a channel.
//! A glib timeout on the main context delivers that value, every 16 ms,
//! matching the walk that used to poll here. A panic, or a channel that
//! closes with no value, still runs `done` with an empty outcome while
//! that generation is current.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::marker::PhantomData;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::Arc;
use std::time::Duration;

use gtk::glib;

/// How often the main thread checks a worker channel.
const DELIVER_EVERY: Duration = Duration::from_millis(16);

#[cfg(test)]
static LIVE_WORKERS: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
static STREAM_DELIVERED: AtomicUsize = AtomicUsize::new(0);

#[cfg(test)]
static STREAM_DROPPED: AtomicUsize = AtomicUsize::new(0);

/// Stream messages delivered to a current generation.
#[cfg(test)]
#[must_use]
pub(crate) fn stream_delivered() -> usize {
    STREAM_DELIVERED.load(Ordering::SeqCst)
}

/// Stream messages dropped because their generation was stale.
#[cfg(test)]
#[must_use]
pub(crate) fn stream_dropped() -> usize {
    STREAM_DROPPED.load(Ordering::SeqCst)
}

/// Zero the stream delivery counters.
#[cfg(test)]
pub(crate) fn reset_stream_counts() {
    STREAM_DELIVERED.store(0, Ordering::SeqCst);
    STREAM_DROPPED.store(0, Ordering::SeqCst);
}

/// Workers still inside a spawned job, including one that has not exited yet.
#[cfg(test)]
#[must_use]
pub(crate) fn live_workers() -> usize {
    LIVE_WORKERS.load(Ordering::SeqCst)
}

#[cfg(test)]
struct LiveGuard;

#[cfg(test)]
impl LiveGuard {
    fn enter() -> Self {
        LIVE_WORKERS.fetch_add(1, Ordering::SeqCst);
        Self
    }
}

#[cfg(test)]
impl Drop for LiveGuard {
    fn drop(&mut self) {
        LIVE_WORKERS.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Replace the flag in `slot` and return the new one. The previous flag
/// stays with any worker that already captured it.
pub(crate) fn install_flag(slot: &Rc<RefCell<Arc<AtomicBool>>>) -> Arc<AtomicBool> {
    let cancel = Arc::new(AtomicBool::new(false));
    let mut current = slot.borrow_mut();
    *current = Arc::clone(&cancel);
    cancel
}

/// Set the flag currently stored in `slot`.
pub(crate) fn cancel_flag(slot: &Rc<RefCell<Arc<AtomicBool>>>) {
    let flag = {
        let current = slot.borrow();
        Arc::clone(&current)
    };
    flag.store(true, Ordering::SeqCst);
}

/// Whether the flag currently stored in `slot` is set.
#[must_use]
pub(crate) fn flag_is_set(slot: &Rc<RefCell<Arc<AtomicBool>>>) -> bool {
    let current = slot.borrow();
    current.load(Ordering::SeqCst)
}

/// Identity of a replaceable job. Equal keys cancel each other.
#[derive(Clone, Debug, Eq, Hash, PartialEq)]
pub(crate) struct JobKey(Arc<str>);

impl From<&str> for JobKey {
    fn from(value: &str) -> Self {
        Self(Arc::from(value))
    }
}

struct Slot {
    generation: u64,
    cancel: Arc<AtomicBool>,
}

struct Group {
    generation: u64,
    live: HashMap<u64, Arc<AtomicBool>>,
}

struct Inner {
    jobs: RefCell<HashMap<JobKey, Slot>>,
    groups: RefCell<HashMap<JobKey, Group>>,
    seq: Cell<u64>,
}

enum StreamWire<M> {
    Msg(M),
    End { clean: bool },
}

/// Work and callbacks for [`JobRunner::spawn_stream`].
pub(crate) struct StreamSpawn<M, W, H, E> {
    pub(crate) work: W,
    pub(crate) on_msg: H,
    pub(crate) on_end: E,
    pub(crate) _msg: PhantomData<fn() -> M>,
}

/// Main-thread owner of the keyed jobs.
#[derive(Clone)]
pub(crate) struct JobRunner {
    inner: Rc<Inner>,
}

impl JobRunner {
    #[must_use]
    pub(crate) fn new() -> Self {
        Self {
            inner: Rc::new(Inner {
                jobs: RefCell::new(HashMap::new()),
                groups: RefCell::new(HashMap::new()),
                seq: Cell::new(0),
            }),
        }
    }

    /// Run `work` off the main thread.
    ///
    /// `cancel` is set if this handle is dropped or a newer job uses `key`.
    /// `done` runs on the main thread only while this generation is current.
    /// `None` means the worker panicked or sent nothing.
    pub(crate) fn spawn<T, F, H>(
        &self,
        key: impl Into<JobKey>,
        cancel: Arc<AtomicBool>,
        work: F,
        done: H,
    ) -> JobHandle
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
        H: FnOnce(Option<T>) + 'static,
    {
        let key = key.into();
        let generation = self.install(&key, &cancel);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(test)]
            let _live = LiveGuard::enter();
            if let Ok(value) = catch_unwind(AssertUnwindSafe(work)) {
                let _ = sender.send(value);
            }
        });
        self.deliver(key.clone(), generation, None, receiver, done, || {});
        JobHandle {
            runner: Rc::downgrade(&self.inner),
            key,
            generation,
            seq: None,
            cancel,
        }
    }

    /// Run `work` for `key` at `generation`.
    ///
    /// Several jobs may share one generation. A newer generation cancels
    /// the older jobs, and their results are not delivered. A lower
    /// generation does not start. `settle` runs on the main thread when the
    /// worker finishes, including when the result is dropped.
    #[must_use]
    pub(crate) fn spawn_at<T, F, H, S>(
        &self,
        key: impl Into<JobKey>,
        generation: u64,
        cancel: Arc<AtomicBool>,
        name: Option<&str>,
        work: F,
        done: H,
        settle: S,
    ) -> Option<JobHandle>
    where
        T: Send + 'static,
        F: FnOnce() -> T + Send + 'static,
        H: FnOnce(Option<T>) + 'static,
        S: FnOnce() + 'static,
    {
        let key = key.into();
        let seq = self.install_at(&key, generation, &cancel)?;
        let (sender, receiver) = mpsc::channel();
        let mut builder = std::thread::Builder::new();
        if let Some(name) = name {
            builder = builder.name(name.to_string());
        }
        let spawned = builder.spawn(move || {
            #[cfg(test)]
            let _live = LiveGuard::enter();
            if let Ok(value) = catch_unwind(AssertUnwindSafe(work)) {
                let _ = sender.send(value);
            }
        });
        if spawned.is_err() {
            self.forget_at(&key, seq);
            return None;
        }
        self.deliver(key.clone(), generation, Some(seq), receiver, done, settle);
        Some(JobHandle {
            runner: Rc::downgrade(&self.inner),
            key,
            generation,
            seq: Some(seq),
            cancel,
        })
    }

    /// Run a multi-message job. One message is delivered per tick.
    ///
    /// A panic or a channel that closes early calls `on_end(false)`.
    /// Messages from a stale generation are dropped and do not call `on_end`.
    pub(crate) fn spawn_stream<M, W, H, E>(
        &self,
        key: impl Into<JobKey>,
        cancel: Arc<AtomicBool>,
        spawn: StreamSpawn<M, W, H, E>,
    ) -> JobHandle
    where
        M: Send + 'static,
        W: FnOnce(mpsc::Sender<M>) + Send + 'static,
        H: FnMut(M) + 'static,
        E: FnOnce(bool) + 'static,
    {
        let StreamSpawn {
            work,
            on_msg,
            on_end,
            _msg: _,
        } = spawn;
        let key = key.into();
        let generation = self.install(&key, &cancel);
        let (wire_tx, rx) = mpsc::channel::<StreamWire<M>>();
        let (user_tx, user_rx) = mpsc::channel::<M>();
        let end_tx = wire_tx.clone();
        std::thread::spawn(move || {
            #[cfg(test)]
            let _live = LiveGuard::enter();
            let bridge = std::thread::spawn(move || {
                while let Ok(msg) = user_rx.recv() {
                    if wire_tx.send(StreamWire::Msg(msg)).is_err() {
                        break;
                    }
                }
            });
            let panicked = catch_unwind(AssertUnwindSafe(|| work(user_tx))).is_err();
            let _ = bridge.join();
            let _ = end_tx.send(StreamWire::End { clean: !panicked });
        });
        self.deliver_stream(key.clone(), generation, rx, on_msg, on_end);
        JobHandle {
            runner: Rc::downgrade(&self.inner),
            key,
            generation,
            seq: None,
            cancel,
        }
    }

    fn deliver_stream<M, H, E>(
        &self,
        key: JobKey,
        generation: u64,
        receiver: mpsc::Receiver<StreamWire<M>>,
        on_msg: H,
        on_end: E,
    ) where
        M: Send + 'static,
        H: FnMut(M) + 'static,
        E: FnOnce(bool) + 'static,
    {
        let receiver = Rc::new(RefCell::new(Some(receiver)));
        let on_msg = Rc::new(RefCell::new(on_msg));
        let on_end = Rc::new(RefCell::new(Some(on_end)));
        let inner = Rc::clone(&self.inner);
        glib::timeout_add_local(DELIVER_EVERY, move || {
            let incoming = {
                let slot = receiver.borrow();
                slot.as_ref().and_then(|rx| match rx.try_recv() {
                    Ok(wire) => Some(wire),
                    Err(TryRecvError::Empty) => None,
                    Err(TryRecvError::Disconnected) => Some(StreamWire::End { clean: false }),
                })
            };
            let Some(wire) = incoming else {
                return glib::ControlFlow::Continue;
            };
            let current = job_is_current(&inner, &key, generation, None);
            if !current {
                #[cfg(test)]
                STREAM_DROPPED.fetch_add(1, Ordering::SeqCst);
                if matches!(wire, StreamWire::End { .. }) {
                    receiver.borrow_mut().take();
                    return glib::ControlFlow::Break;
                }
                return glib::ControlFlow::Continue;
            }
            match wire {
                StreamWire::Msg(msg) => {
                    #[cfg(test)]
                    STREAM_DELIVERED.fetch_add(1, Ordering::SeqCst);
                    let mut hook = on_msg.borrow_mut();
                    hook(msg);
                    glib::ControlFlow::Continue
                }
                StreamWire::End { clean } => {
                    receiver.borrow_mut().take();
                    if let Some(end) = on_end.borrow_mut().take() {
                        end(clean);
                    }
                    glib::ControlFlow::Break
                }
            }
        });
    }

    /// Move `key` to `generation` when that generation is newer.
    ///
    /// Older jobs on the key are cancelled and are not delivered. The same
    /// generation is left as it is, so a sibling can still finish.
    pub(crate) fn advance(&self, key: impl Into<JobKey>, generation: u64) {
        let key = key.into();
        let mut groups = self.inner.groups.borrow_mut();
        let group = groups.entry(key).or_insert_with(|| Group {
            generation,
            live: HashMap::new(),
        });
        if generation <= group.generation {
            return;
        }
        for flag in group.live.values() {
            flag.store(true, Ordering::SeqCst);
        }
        group.live.clear();
        group.generation = generation;
    }

    fn install_at(&self, key: &JobKey, generation: u64, cancel: &Arc<AtomicBool>) -> Option<u64> {
        let seq = self.inner.seq.get().wrapping_add(1);
        self.inner.seq.set(seq);
        let mut groups = self.inner.groups.borrow_mut();
        let group = groups.entry(key.clone()).or_insert_with(|| Group {
            generation,
            live: HashMap::new(),
        });
        if generation < group.generation {
            return None;
        }
        if generation > group.generation {
            for flag in group.live.values() {
                flag.store(true, Ordering::SeqCst);
            }
            group.live.clear();
            group.generation = generation;
        }
        group.live.insert(seq, Arc::clone(cancel));
        Some(seq)
    }

    fn forget_at(&self, key: &JobKey, seq: u64) {
        let mut groups = self.inner.groups.borrow_mut();
        let Some(group) = groups.get_mut(key) else {
            return;
        };
        group.live.remove(&seq);
    }

    fn install(&self, key: &JobKey, cancel: &Arc<AtomicBool>) -> u64 {
        let (generation, previous) = {
            let jobs = self.inner.jobs.borrow();
            match jobs.get(key) {
                Some(previous) => (
                    previous.generation.wrapping_add(1),
                    Some(Arc::clone(&previous.cancel)),
                ),
                None => (1, None),
            }
        };
        if let Some(previous) = previous {
            previous.store(true, Ordering::SeqCst);
        }
        let mut jobs = self.inner.jobs.borrow_mut();
        jobs.insert(
            key.clone(),
            Slot {
                generation,
                cancel: Arc::clone(cancel),
            },
        );
        generation
    }

    fn deliver<T, H, S>(
        &self,
        key: JobKey,
        generation: u64,
        seq: Option<u64>,
        receiver: mpsc::Receiver<T>,
        done: H,
        settle: S,
    ) where
        T: Send + 'static,
        H: FnOnce(Option<T>) + 'static,
        S: FnOnce() + 'static,
    {
        let receiver = Rc::new(RefCell::new(Some(receiver)));
        let done = Rc::new(RefCell::new(Some(done)));
        let settle = Rc::new(RefCell::new(Some(settle)));
        let inner = Rc::clone(&self.inner);
        glib::timeout_add_local(DELIVER_EVERY, move || {
            let message = {
                let mut slot = receiver.borrow_mut();
                let status = slot.as_ref().map(|incoming| incoming.try_recv());
                match status {
                    Some(Ok(value)) => Some(value),
                    Some(Err(TryRecvError::Empty)) => None,
                    Some(Err(TryRecvError::Disconnected)) | None => {
                        slot.take();
                        None
                    }
                }
            };
            let Some(message) = message else {
                let gone = receiver.borrow().is_none();
                if gone {
                    finish(true, None, &inner, &key, generation, seq, &done, &settle);
                    return glib::ControlFlow::Break;
                }
                return glib::ControlFlow::Continue;
            };
            finish(
                false,
                Some(message),
                &inner,
                &key,
                generation,
                seq,
                &done,
                &settle,
            );
            glib::ControlFlow::Break
        });
    }
}

fn job_is_current(inner: &Inner, key: &JobKey, generation: u64, seq: Option<u64>) -> bool {
    match seq {
        Some(seq) => {
            let groups = inner.groups.borrow();
            groups.get(key).is_some_and(|group| {
                group.generation == generation && group.live.contains_key(&seq)
            })
        }
        None => {
            let jobs = inner.jobs.borrow();
            jobs.get(key).map(|slot| slot.generation) == Some(generation)
        }
    }
}

fn finish<T, H, S>(
    empty: bool,
    message: Option<T>,
    inner: &Inner,
    key: &JobKey,
    generation: u64,
    seq: Option<u64>,
    done: &RefCell<Option<H>>,
    settle: &RefCell<Option<S>>,
) where
    H: FnOnce(Option<T>),
    S: FnOnce(),
{
    let current = job_is_current(inner, key, generation, seq);
    let settle_fn = {
        let mut slot = settle.borrow_mut();
        slot.take()
    };
    if let Some(settle_fn) = settle_fn {
        settle_fn();
    }
    let callback = {
        let mut slot = done.borrow_mut();
        slot.take()
    };
    if !current {
        return;
    }
    let Some(callback) = callback else {
        return;
    };
    if empty {
        callback(None);
    } else if let Some(message) = message {
        callback(Some(message));
    }
}

/// Cancels its job when dropped, unless a newer generation already replaced it.
#[must_use = "dropping the handle cancels the job"]
pub(crate) struct JobHandle {
    runner: std::rc::Weak<Inner>,
    key: JobKey,
    generation: u64,
    seq: Option<u64>,
    cancel: Arc<AtomicBool>,
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        let Some(inner) = self.runner.upgrade() else {
            return;
        };
        if let Some(seq) = self.seq {
            let mut groups = inner.groups.borrow_mut();
            let Some(group) = groups.get_mut(&self.key) else {
                return;
            };
            group.live.remove(&seq);
            return;
        }
        let mut jobs = inner.jobs.borrow_mut();
        let Some(slot) = jobs.get_mut(&self.key) else {
            return;
        };
        if slot.generation == self.generation {
            slot.generation = slot.generation.wrapping_add(1);
        }
    }
}

#[cfg(test)]
mod tests;
