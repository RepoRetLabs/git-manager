//! Worktree membership: push-parity files plus forced `.git-mgr/data/**`.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use super::{Body, PackError, Planned};
use crate::git;
use crate::worktree::{mgr, workdir};

/// Files to zip, not including sanitized `.git/`.
pub(crate) fn collect(
    workdir: &Path,
    repo: &git2::Repository,
    dest: &Path,
) -> Result<BTreeMap<String, Planned>, PackError> {
    let mut planned = BTreeMap::new();
    // Changed and untracked paths. `load_status` omits `.git-mgr` and ignored
    // files, so data/ is collected separately.
    let listed = git::load_status(workdir)?;
    for entry in listed.entries {
        insert_worktree(workdir, &entry.path, dest, false, &mut planned)?;
    }
    insert_status_paths(workdir, repo, dest, &mut planned)?;
    insert_data(workdir, &mut planned)?;
    Ok(planned)
}

fn insert_status_paths(
    workdir: &Path,
    repo: &git2::Repository,
    dest: &Path,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    let mut opts = git2::StatusOptions::new();
    opts.include_untracked(true)
        .recurse_untracked_dirs(true)
        .include_ignored(false)
        .include_unmodified(true)
        .exclude_submodules(true)
        .disable_pathspec_match(true);
    let statuses = repo.statuses(Some(&mut opts))?;
    for entry in statuses.iter() {
        if entry.status().contains(git2::Status::IGNORED) {
            continue;
        }
        let Some(path) = entry.path() else {
            continue;
        };
        insert_worktree(workdir, path, dest, false, planned)?;
    }
    Ok(())
}

fn insert_worktree(
    workdir: &Path,
    rel: &str,
    dest: &Path,
    store: bool,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    if rel == mgr::GIT_MGR_DIR || rel.starts_with(&format!("{}/", mgr::GIT_MGR_DIR)) {
        return Ok(());
    }
    let rel_path = Path::new(rel);
    if !mgr::allow_files_rel(rel_path) {
        return Ok(());
    }
    let zip_path = zip_path(rel_path)?;
    let abs = workdir.join(rel_path);
    if same_file(&abs, dest) {
        return Ok(());
    }
    let Some(body) = body_at(&abs)? else {
        return Ok(());
    };
    planned.entry(zip_path.clone()).or_insert(Planned {
        zip_path,
        body,
        store,
    });
    Ok(())
}

fn insert_data(workdir: &Path, planned: &mut BTreeMap<String, Planned>) -> Result<(), PackError> {
    let rel = PathBuf::from(mgr::GIT_MGR_DIR).join(mgr::GIT_MGR_DATA);
    if !workdir.join(&rel).exists() {
        return Ok(());
    }
    walk_data(workdir, &rel, planned)
}

fn walk_data(
    workdir: &Path,
    rel: &Path,
    planned: &mut BTreeMap<String, Planned>,
) -> Result<(), PackError> {
    let children = match workdir::list_children(workdir, rel) {
        Ok(children) => children,
        Err(workdir::WorkdirError::NotFound) => return Ok(()),
        Err(err) => return Err(PackError::Walk(err.to_string())),
    };
    for child in children {
        if !mgr::allow_files_rel(&child.rel) {
            continue;
        }
        if child.is_dir {
            walk_data(workdir, &child.rel, planned)?;
            continue;
        }
        let zip_path = zip_path(&child.rel)?;
        let abs = workdir.join(&child.rel);
        let Some(body) = body_at(&abs)? else {
            continue;
        };
        planned.insert(
            zip_path.clone(),
            Planned {
                zip_path,
                body,
                store: true,
            },
        );
    }
    Ok(())
}

fn body_at(abs: &Path) -> Result<Option<Body>, PackError> {
    let meta = match fs::symlink_metadata(abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        let target = fs::read_link(abs)?;
        let Some(text) = target.to_str() else {
            return Err(PackError::UnsafePath);
        };
        if text.chars().any(char::is_control) {
            return Err(PackError::UnsafePath);
        }
        return Ok(Some(Body::Link(text.to_string())));
    }
    if file_type.is_file() {
        return Ok(Some(Body::File(abs.to_path_buf())));
    }
    Ok(None)
}

pub(crate) fn zip_path(rel: &Path) -> Result<String, PackError> {
    let mut parts = Vec::new();
    for component in rel.components() {
        match component {
            Component::Normal(name) => {
                let Some(name) = name.to_str() else {
                    return Err(PackError::UnsafePath);
                };
                if name.is_empty() || name == "." || name == ".." || name.contains('\\') {
                    return Err(PackError::UnsafePath);
                }
                parts.push(name);
            }
            Component::CurDir => {}
            Component::ParentDir | Component::Prefix(_) | Component::RootDir => {
                return Err(PackError::UnsafePath);
            }
        }
    }
    if parts.is_empty() {
        return Err(PackError::UnsafePath);
    }
    Ok(parts.join("/"))
}

fn same_file(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (fs::canonicalize(left), fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}
