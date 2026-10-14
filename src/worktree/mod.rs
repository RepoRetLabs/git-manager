//! Open worktree: jailed file tree and single-pane editor.

// Compiled in at clone step 11, when the header button opens the panel.
#[cfg(test)]
pub(crate) mod clone_record;
// Compiled in at clone step 11, when Pull runs on a linked clone.
#[cfg(test)]
pub(crate) mod clone_refresh;
pub(crate) mod creation;
pub(crate) mod data;
pub(crate) mod editor;
pub(crate) mod editor_scroll;
pub(crate) mod gitignore_sync;
pub(crate) mod ignore;
pub(crate) mod md_index;
pub(crate) mod mgr;
// Compiled in at clone step 11, when Push runs on a cloned repository.
pub(crate) mod preview_scroll;
#[cfg(test)]
pub(crate) mod push_guard;
pub(crate) mod scroll_gate;
pub(crate) mod scroll_sync;
pub(crate) mod tracking_review;
pub(crate) mod tracking_sync;
pub(crate) mod undo;
pub(crate) mod workdir;
