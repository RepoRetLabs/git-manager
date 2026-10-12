//! Keyed background jobs whose results return on the GTK main thread.
//!
//! Dropping a handle cancels that job. Starting another job with the same
//! key cancels the older one and bumps its generation, so a result that
//! arrives late is not delivered. Sync tracking's compare and its quiet
//! probe are the first callers. Apply, undo, and the other workers stay
//! on their own threads.
//!
//! glib 0.22 has no `MainContext::channel`. The worker sends on a channel.
//! A glib timeout on the main context delivers that value, every 16 ms,
//! matching the walk that used to poll here.

use std::cell::RefCell;
use std::collections::HashMap;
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

/// Workers still inside `spawn`, including a job that has not exited yet.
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

struct Inner {
    jobs: RefCell<HashMap<JobKey, Slot>>,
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
            }),
        }
    }

    /// Run `work` off the main thread.
    ///
    /// `cancel` is set if this handle is dropped or a newer job uses `key`.
    /// `done` runs on the main thread only while this generation is current.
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
        H: FnOnce(T) + 'static,
    {
        let key = key.into();
        let generation = self.install(&key, &cancel);
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            #[cfg(test)]
            let _live = LiveGuard::enter();
            let value = work();
            let _ = sender.send(value);
        });
        self.deliver(key.clone(), generation, receiver, done);
        JobHandle {
            runner: Rc::downgrade(&self.inner),
            key,
            generation,
            cancel,
        }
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

    fn deliver<T, H>(&self, key: JobKey, generation: u64, receiver: mpsc::Receiver<T>, done: H)
    where
        T: Send + 'static,
        H: FnOnce(T) + 'static,
    {
        let receiver = Rc::new(RefCell::new(Some(receiver)));
        let done = Rc::new(RefCell::new(Some(done)));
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
                    let mut slot = done.borrow_mut();
                    slot.take();
                    return glib::ControlFlow::Break;
                }
                return glib::ControlFlow::Continue;
            };
            let current = {
                let jobs = inner.jobs.borrow();
                jobs.get(&key).map(|slot| slot.generation)
            };
            let callback = {
                let mut slot = done.borrow_mut();
                slot.take()
            };
            if current == Some(generation) {
                if let Some(callback) = callback {
                    callback(message);
                }
            }
            glib::ControlFlow::Break
        });
    }
}

/// Cancels its job when dropped, unless a newer generation already replaced it.
#[must_use = "dropping the handle cancels the job"]
pub(crate) struct JobHandle {
    runner: std::rc::Weak<Inner>,
    key: JobKey,
    generation: u64,
    cancel: Arc<AtomicBool>,
}

impl Drop for JobHandle {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::SeqCst);
        let Some(inner) = self.runner.upgrade() else {
            return;
        };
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
