//! Reserved `.git-mgr` directory at the worktree root.
//!
//! Continuity layout: [docs/project_build/git-mgr-dir.md]. Files tab listing
//! and git status omit this name. User jailed writes refuse it. App cache
//! writes (`src/github/cache.rs` About and catalog list, `src/library/cache.rs`,
//! `src/worktree/pins.rs` Worklist pins, `src/worktree/undo.rs` Worklist undo)
//! do not use
//! [`super::workdir::jail_abs`].

#[cfg(test)]
use std::path::Component;
use std::path::{Path, PathBuf};

/// Directory name at the worktree root. Not `.git`.
pub const GIT_MGR_DIR: &str = ".git-mgr";

/// True when a single path component is the reserved app directory.
#[must_use]
pub fn is_mgr_name(name: &str) -> bool {
    name == GIT_MGR_DIR
}

/// True when `rel` is `.git-mgr` or a path under it.
#[cfg(test)]
#[must_use]
pub fn is_mgr_rel(rel: &Path) -> bool {
    rel.components().next().is_some_and(|c| match c {
        Component::Normal(name) => name == GIT_MGR_DIR,
        _ => false,
    })
}

/// `{workdir}/.git-mgr`. Does not create the directory.
#[must_use]
pub fn mgr_root(workdir: &Path) -> PathBuf {
    workdir.join(GIT_MGR_DIR)
}
