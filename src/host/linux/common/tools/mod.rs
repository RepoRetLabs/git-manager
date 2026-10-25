//! Linux host Tools. VTE, the overlay slide, and the PTY busy probe.
//!
//! Notice text and the path-done dot stay in `crate::tools::task_notice`.
//! The pane model stays in `crate::tools::pane`.

pub(crate) mod process;
pub(crate) mod slide;
pub(crate) mod terminal;
