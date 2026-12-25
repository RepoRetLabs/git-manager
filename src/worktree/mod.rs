//! Open worktree: jailed file tree and single-pane editor.

pub(crate) mod app_ignore;

pub(crate) mod clone_record;
pub(crate) mod clone_refresh;
pub(crate) mod close_log;
pub(crate) mod compress;
pub(crate) mod data;
pub(crate) mod excludes;
pub(crate) mod ignore;
pub(crate) mod ignore_rules;
pub(crate) mod mgr;
pub(crate) mod mgr_track;
pub(crate) mod pins;
pub(crate) mod policy;
pub(crate) mod push_guard;
pub(crate) mod review_model;
pub(crate) mod scroll_gate;
pub(crate) mod scroll_sync;
pub(crate) mod tracking_sync;
pub(crate) mod undo;
pub(crate) mod workdir;
