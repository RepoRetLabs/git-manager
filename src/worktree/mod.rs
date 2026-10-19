//! Open worktree: jailed file tree and single-pane editor.

pub(crate) mod app_ignore;

pub(crate) mod clone_record;
pub(crate) mod clone_refresh;
pub(crate) mod close_log;
pub(crate) mod creation;
pub(crate) mod data;
pub(crate) mod editor;
pub(crate) mod editor_scroll;
pub(crate) mod excludes;
pub(crate) mod gitignore_sync;
pub(crate) mod ignore;
pub(crate) mod ignore_rules;
pub(crate) mod md_index;
pub(crate) mod mgr;
pub(crate) mod preview_scroll;
pub(crate) mod push_guard;
pub(crate) mod scroll_gate;
pub(crate) mod scroll_sync;
pub(crate) mod tracking_review;
pub(crate) mod tracking_sync;
pub(crate) mod undo;
pub(crate) mod workdir;
