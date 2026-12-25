//! Reserved `.git-mgr` directory at the worktree root.
//!
//! Continuity layout: [docs/project_build/git-mgr-dir.md]. Git status omits
//! this tree except `.git-mgr/data`. Files may list `.git-mgr`,
//! `.git-mgr/README.md`, and the `data/`, `keep/`, and `resource/` trees.
//! `github/`, `worklist/`, `log/`, `library.json`, and any other top-level
//! name stay hidden.
//! App-managed writes (`src/github/cache.rs`, `src/library/cache.rs`,
//! `src/library/archive_pref.rs`, `src/worktree/close_log.rs`,
//! `src/worktree/pins.rs`, `src/worktree/undo.rs`, `src/worktree/data.rs`)
//! do not use [`super::workdir::jail_abs`].

use std::path::{Component, Path, PathBuf};

/// Directory name at the worktree root. Not `.git`.
pub const GIT_MGR_DIR: &str = ".git-mgr";

/// Permanent data directory directly under [`GIT_MGR_DIR`].
pub const GIT_MGR_DATA: &str = "data";

/// Free-form user files directly under [`GIT_MGR_DIR`].
pub const GIT_MGR_KEEP: &str = "keep";

/// Categorized user files directly under [`GIT_MGR_DIR`].
pub const GIT_MGR_RESOURCE: &str = "resource";

/// Generated description of this directory, directly under [`GIT_MGR_DIR`].
pub const GIT_MGR_README: &str = "README.md";

/// Close-failure logs directly under [`GIT_MGR_DIR`]. Created on first write.
pub const GIT_MGR_LOG: &str = "log";

/// True when a single path component is the reserved app directory.
#[must_use]
pub fn is_mgr_name(name: &str) -> bool {
    name == GIT_MGR_DIR
}

/// True when `rel` is `.git-mgr` or a path under it.
#[must_use]
pub fn is_mgr_rel(rel: &Path) -> bool {
    rel.components().next().is_some_and(|c| match c {
        Component::Normal(name) => name == GIT_MGR_DIR,
        _ => false,
    })
}

/// Files may open this worktree-relative path.
///
/// Allowed app paths are `.git-mgr`, `.git-mgr/README.md`, and anything under
/// `data/`, `keep/`, or `resource/`. `library.json`, `github/`, `worklist/`,
/// `log/`, other siblings, and a nested `.git-mgr` are refused. A path that
/// does not touch `.git-mgr` is allowed here; `.git` stays a separate jail check.
#[must_use]
pub fn allow_files_rel(rel: &Path) -> bool {
    let Some(parts) = normal_parts(rel) else {
        return false;
    };
    let Some(at) = parts.iter().position(|name| *name == GIT_MGR_DIR) else {
        return true;
    };
    if at != 0 {
        return false;
    }
    match parts.as_slice() {
        [GIT_MGR_DIR] | [GIT_MGR_DIR, GIT_MGR_README] => true,
        [GIT_MGR_DIR, folder] if is_user_tree(folder) => true,
        [GIT_MGR_DIR, folder, rest @ ..] if is_user_tree(folder) => {
            rest.iter().all(|name| *name != GIT_MGR_DIR)
        }
        _ => false,
    }
}

/// `.git-mgr`, `data/`, `keep/`, and `resource/` themselves.
///
/// Files may open them and may create, rename, and delete files inside the
/// three folders. It may not create, rename, or delete these directory nodes.
#[must_use]
pub fn files_dir_locked(rel: &Path) -> bool {
    let Some(parts) = normal_parts(rel) else {
        return false;
    };
    matches!(
        parts.as_slice(),
        [GIT_MGR_DIR]
            | [GIT_MGR_DIR, GIT_MGR_DATA]
            | [GIT_MGR_DIR, GIT_MGR_KEEP]
            | [GIT_MGR_DIR, GIT_MGR_RESOURCE]
    )
}

/// `data`, `keep`, or `resource`.
#[must_use]
pub fn is_user_tree(name: &str) -> bool {
    matches!(name, GIT_MGR_DATA | GIT_MGR_KEEP | GIT_MGR_RESOURCE)
}

/// `{workdir}/.git-mgr`. Does not create the directory.
#[must_use]
pub fn mgr_root(workdir: &Path) -> PathBuf {
    workdir.join(GIT_MGR_DIR)
}

fn normal_parts(rel: &Path) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) => parts.push(name.to_str()?),
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => return None,
        }
    }
    Some(parts)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn files_allow_is_the_data_tree_only() {
        assert!(allow_files_rel(Path::new("")));
        assert!(allow_files_rel(Path::new("README.md")));
        assert!(allow_files_rel(Path::new("src/main.rs")));
        assert!(allow_files_rel(Path::new(".git-mgr")));
        assert!(allow_files_rel(Path::new(".git-mgr/data")));
        assert!(allow_files_rel(Path::new(".git-mgr/data/icon.svg")));
        assert!(allow_files_rel(Path::new(".git-mgr/data/nested/a.txt")));
        assert!(allow_files_rel(Path::new(".git-mgr/keep")));
        assert!(allow_files_rel(Path::new(".git-mgr/keep/note.txt")));
        assert!(allow_files_rel(Path::new(".git-mgr/resource/maps/a.png")));
        assert!(allow_files_rel(Path::new(".git-mgr/README.md")));
        assert!(!allow_files_rel(Path::new(".git-mgr/library.json")));
        assert!(!allow_files_rel(Path::new(".git-mgr/archive-auto.json")));
        assert!(!allow_files_rel(Path::new(".git-mgr/github")));
        assert!(!allow_files_rel(Path::new(".git-mgr/github/about.json")));
        assert!(!allow_files_rel(Path::new(".git-mgr/worklist/pins.json")));
        assert!(!allow_files_rel(Path::new(".git-mgr/log/x.log")));
        assert!(!allow_files_rel(Path::new(".git-mgr/other")));
        assert!(!allow_files_rel(Path::new(".git-mgr/NOTES.md")));
        assert!(!allow_files_rel(Path::new("src/.git-mgr/data/icon.svg")));
        assert!(!allow_files_rel(Path::new(
            ".git-mgr/data/../github/about.json"
        )));
        assert!(files_dir_locked(Path::new(".git-mgr")));
        assert!(files_dir_locked(Path::new(".git-mgr/data")));
        assert!(files_dir_locked(Path::new(".git-mgr/keep")));
        assert!(files_dir_locked(Path::new(".git-mgr/resource")));
        assert!(files_dir_locked(Path::new(".git-mgr/./data")));
        assert!(!files_dir_locked(Path::new(".git-mgr/data/icon.svg")));
        assert!(!files_dir_locked(Path::new(".git-mgr/keep/note.txt")));
        assert!(!files_dir_locked(Path::new(".git-mgr/README.md")));
        assert!(!files_dir_locked(Path::new("README.md")));
        assert!(!files_dir_locked(Path::new(".git-mgr/github")));
    }
}
