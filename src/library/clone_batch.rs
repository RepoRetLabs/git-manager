//! Clone panel queue rows (clone step 7, doc L77/L134, decisions 7d-7f).
//!
//! GTK-free. Each URL the panel queues is one row: waiting, cloning or
//! failed. Rows share their cancel flag with the [`CloneQueue`] item, so
//! **Cancel all** and the small X stop the same work. Serial and FIFO
//! (B3/B4); failed rows stay with Retry (B8).

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

use crate::library::clone_queue::{CloneItem, CloneQueue};

/// Where one row is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RowState {
    Waiting,
    Cloning,
    /// The clone ended with this reason. Retry queues it again.
    Failed(String),
}

/// One queued repository, by `owner/name`.
#[derive(Clone, Debug)]
pub struct BatchRow {
    pub slug: String,
    pub cancel: Arc<AtomicBool>,
    pub state: RowState,
}

/// The panel's rows, oldest first.
#[derive(Debug, Default)]
pub struct CloneBatch {
    rows: Vec<BatchRow>,
}

impl CloneBatch {
    #[must_use]
    pub fn rows(&self) -> &[BatchRow] {
        &self.rows
    }

    /// `slug` is waiting or cloning (R6.2: already in the queue).
    #[must_use]
    pub fn holds(&self, slug: &str) -> bool {
        self.rows.iter().any(|row| {
            row.slug.eq_ignore_ascii_case(slug) && !matches!(row.state, RowState::Failed(_))
        })
    }

    /// Queue `slug` at the end. Refused while it is already queued (R6.2).
    pub fn add(&mut self, queue: &mut CloneQueue, slug: &str) -> bool {
        if self.holds(slug) {
            return false;
        }
        self.rows.retain(|row| !row.slug.eq_ignore_ascii_case(slug));
        let cancel = Arc::new(AtomicBool::new(false));
        queue.enqueue(CloneItem {
            cancel: cancel.clone(),
        });
        self.rows.push(BatchRow {
            slug: slug.to_string(),
            cancel,
            state: RowState::Waiting,
        });
        true
    }

    /// Start the oldest waiting row when nothing runs. Returns its slug
    /// and cancel flag for the worker.
    pub fn next(&mut self, queue: &mut CloneQueue) -> Option<(String, Arc<AtomicBool>)> {
        self.sweep();
        let row = self
            .rows
            .iter_mut()
            .find(|row| row.state == RowState::Waiting)?;
        let item = queue.take_pending(&row.cancel)?;
        if !queue.start(item) {
            queue.enqueue(CloneItem {
                cancel: row.cancel.clone(),
            });
            return None;
        }
        row.state = RowState::Cloning;
        Some((row.slug.clone(), row.cancel.clone()))
    }

    /// The running row ended. Cloned or cancelled rows leave the list; a
    /// failure stays with its reason and does not stop the rest.
    pub fn done(
        &mut self,
        queue: &mut CloneQueue,
        cancel: &Arc<AtomicBool>,
        result: Result<(), String>,
    ) {
        queue.finish();
        let cancelled = cancel.load(Ordering::SeqCst);
        let Some(at) = self
            .rows
            .iter()
            .position(|row| Arc::ptr_eq(&row.cancel, cancel))
        else {
            return;
        };
        match result {
            Err(reason) if !cancelled => self.rows[at].state = RowState::Failed(reason),
            _ => {
                self.rows.remove(at);
            }
        }
    }

    /// The row's X: stop that clone only. A waiting row leaves at once; a
    /// cloning row leaves when its worker stops (7d, 7e).
    pub fn cancel(&mut self, queue: &mut CloneQueue, slug: &str) {
        let Some(at) = self.position(slug) else {
            return;
        };
        let row = &self.rows[at];
        row.cancel.store(true, Ordering::SeqCst);
        match row.state {
            RowState::Waiting => {
                let _ = queue.take_pending(&row.cancel);
                self.rows.remove(at);
            }
            RowState::Failed(_) => {
                self.rows.remove(at);
            }
            RowState::Cloning => {}
        }
    }

    /// Queue a failed row again with a fresh cancel flag (B8).
    pub fn retry(&mut self, queue: &mut CloneQueue, slug: &str) -> bool {
        let Some(at) = self.position(slug) else {
            return false;
        };
        if !matches!(self.rows[at].state, RowState::Failed(_)) {
            return false;
        }
        let row = self.rows.remove(at);
        self.add(queue, &row.slug)
    }

    /// Drop waiting rows **Cancel all** flagged.
    pub fn sweep(&mut self) {
        self.rows
            .retain(|row| row.state != RowState::Waiting || !row.cancel.load(Ordering::SeqCst));
    }

    fn position(&self, slug: &str) -> Option<usize> {
        self.rows
            .iter()
            .position(|row| row.slug.eq_ignore_ascii_case(slug))
    }
}

#[cfg(test)]
#[path = "clone_batch_tests.rs"]
mod tests;
