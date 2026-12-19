//! Test counter for [`super::stash::list_stashes`].
//!
//! Kept out of `stash.rs` so that file's source seal does not see the
//! atomic bump.

use std::sync::atomic::{AtomicUsize, Ordering};

static LIST_STASHES_CALLS: AtomicUsize = AtomicUsize::new(0);

pub(crate) fn note_list_stashes() {
    LIST_STASHES_CALLS.fetch_add(1, Ordering::SeqCst);
}

#[must_use]
pub(crate) fn list_stashes_calls() -> usize {
    LIST_STASHES_CALLS.load(Ordering::SeqCst)
}

pub(crate) fn reset_list_stashes_calls() {
    LIST_STASHES_CALLS.store(0, Ordering::SeqCst);
}
