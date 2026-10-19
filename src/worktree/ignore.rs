//! Crate path for gitignore matching and the sealed excludes file.
//!
//! Pattern matching lives in [`super::ignore_rules`]. The excludes file,
//! its watch, and the git lookup live in [`super::excludes`]. This file
//! re-exports those items. It has no function body.

pub(crate) use super::excludes::{
    excludes_answer_current, spawn_git_excludes_lookup, watch_global_excludes, ExcludesWatch,
    GitExcludesAnswer, GlobalIgnoreFile,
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
