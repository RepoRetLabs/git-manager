//! Crate path for gitignore matching and the sealed excludes file.
//!
//! Pattern matching lives in [`super::ignore_rules`]. The excludes file and
//! the git lookup live in [`super::excludes`]. The folder watch is
//! [`crate::host::linux::common::worktree::excludes_watch`]. This file
//! re-exports the core items. It has no function body.

pub(crate) use super::excludes::{
    excludes_answer_current, spawn_git_excludes_lookup, GitExcludesAnswer, GlobalIgnoreFile,
};
#[cfg(test)]
pub(crate) use super::excludes::{global_excludes_files, global_excludes_path};
pub(crate) use super::ignore_rules::{
    classify_ignore_source, IgnoreMatch, IgnoreRules, IgnoreScope, IgnoreSet, IgnoreSource,
};

#[cfg(test)]
pub(crate) use super::excludes::resolved_xdg_git_ignore;
#[cfg(test)]
pub(crate) use super::ignore_rules::IgnoreMatchSource;
