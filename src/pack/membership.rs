//! Worktree membership: push-parity files plus forced `.git-mgr/data/**`.
//!
//! A worktree symlink is followed and stored as the target's bytes under the
//! link's path. Directory links copy the target tree. The canonical path of
//! each directory link is remembered so a cycle stops. A target outside the
//! worktree, or a broken or unreadable link, is skipped. Zip names use `/`.

use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

use super::{Body, PackError, Planned};
use crate::git;
use crate::worktree::mgr;

/// Files to zip, not including sanitized `.git/`, plus skipped link paths.
pub(crate) fn collect(
    workdir: &Path,
    repo: &git2::Repository,
    dest: &Path,
) -> Result<(BTreeMap<String, Planned>, Vec<String>), PackError> {
    let root = fs::canonicalize(workdir)?;
    let mut bag = Bag {
        planned: BTreeMap::new(),
        skipped: BTreeSet::new(),
        root,
    };
    // Changed and untracked paths. `load_status` omits `.git-mgr` and ignored
    // files, so data/ is collected separately.
    let listed = git::load_status(workdir)?;
    for entry in listed.entries {
        insert_worktree(workdir, &entry.path, dest, false, &mut bag)?;
    }
    insert_status_paths(workdir, repo, dest, &mut bag)?;
    insert_data(workdir, &mut bag)?;
    let skipped = bag.skipped.into_iter().collect();
    Ok((bag.planned, skipped))
}

struct Bag {
    planned: BTreeMap<String, Planned>,
    skipped: BTreeSet<String>,
    root: PathBuf,
}

fn insert_status_paths(
    workdir: &Path,
    repo: &git2::Repository,
    dest: &Path,
    bag: &mut Bag,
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
        insert_worktree(workdir, path, dest, false, bag)?;
    }
    Ok(())
}

fn insert_worktree(
    workdir: &Path,
    rel: &str,
    dest: &Path,
    store: bool,
    bag: &mut Bag,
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
    let mut stack = HashSet::new();
    place(bag, &zip_path, &abs, store, &mut stack)
}

fn insert_data(workdir: &Path, bag: &mut Bag) -> Result<(), PackError> {
    let rel = PathBuf::from(mgr::GIT_MGR_DIR).join(mgr::GIT_MGR_DATA);
    let abs = workdir.join(&rel);
    if !mgr::allow_files_rel(&rel) {
        return Ok(());
    }
    let zip_path = zip_path(&rel)?;
    let mut stack = HashSet::new();
    // The data directory itself is not a zip entry. Walk its children.
    let meta = match fs::symlink_metadata(&abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() {
        return place(bag, &zip_path, &abs, true, &mut stack);
    }
    if meta.is_dir() {
        walk_dir(bag, &abs, &zip_path, true, &mut stack)?;
    }
    Ok(())
}

fn place(
    bag: &mut Bag,
    zip_path: &str,
    abs: &Path,
    store: bool,
    stack: &mut HashSet<PathBuf>,
) -> Result<(), PackError> {
    let meta = match fs::symlink_metadata(abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    let file_type = meta.file_type();
    if file_type.is_symlink() {
        return materialize_link(bag, zip_path, abs, store, stack);
    }
    if file_type.is_file() {
        put_file(bag, zip_path, abs, store);
        return Ok(());
    }
    if file_type.is_dir() {
        return walk_dir(bag, abs, zip_path, store, stack);
    }
    Ok(())
}

fn materialize_link(
    bag: &mut Bag,
    zip_path: &str,
    link: &Path,
    store: bool,
    stack: &mut HashSet<PathBuf>,
) -> Result<(), PackError> {
    let canon = match fs::canonicalize(link) {
        Ok(path) => path,
        Err(_) => {
            note_skip(bag, zip_path);
            return Ok(());
        }
    };
    if !inside_root(&bag.root, &canon) {
        note_skip(bag, zip_path);
        return Ok(());
    }
    let meta = match fs::symlink_metadata(&canon) {
        Ok(meta) => meta,
        Err(_) => {
            note_skip(bag, zip_path);
            return Ok(());
        }
    };
    if meta.is_file() {
        put_file(bag, zip_path, &canon, store);
        return Ok(());
    }
    if meta.is_dir() {
        if !stack.insert(canon.clone()) {
            note_skip(bag, zip_path);
            return Ok(());
        }
        let walked = walk_dir(bag, &canon, zip_path, store, stack);
        stack.remove(&canon);
        if walked.is_err() {
            note_skip(bag, zip_path);
            return Ok(());
        }
        return Ok(());
    }
    note_skip(bag, zip_path);
    Ok(())
}

fn walk_dir(
    bag: &mut Bag,
    dir: &Path,
    zip_dir: &str,
    store: bool,
    stack: &mut HashSet<PathBuf>,
) -> Result<(), PackError> {
    let entries = fs::read_dir(dir)?;
    for entry in entries {
        let entry = entry?;
        let os_name = entry.file_name();
        let Some(name) = os_name.to_str() else {
            continue;
        };
        let Some(child_zip) = zip_child(zip_dir, name) else {
            continue;
        };
        let child_rel = Path::new(&child_zip);
        if !mgr::allow_files_rel(child_rel) {
            continue;
        }
        place(bag, &child_zip, &entry.path(), store, stack)?;
    }
    Ok(())
}

fn put_file(bag: &mut Bag, zip_path: &str, abs: &Path, store: bool) {
    bag.planned.entry(zip_path.to_string()).or_insert(Planned {
        zip_path: zip_path.to_string(),
        body: Body::File(abs.to_path_buf()),
        store,
    });
}

fn note_skip(bag: &mut Bag, zip_path: &str) {
    if zip_path.is_empty() || zip_path.starts_with('/') || zip_path.contains('\\') {
        return;
    }
    bag.skipped.insert(zip_path.to_string());
}

fn inside_root(root: &Path, path: &Path) -> bool {
    path == root || path.starts_with(root)
}

/// `parent/name` with a forward slash. `None` when `name` is not a single segment.
fn zip_child(parent: &str, name: &str) -> Option<String> {
    if name.is_empty() || name == "." || name == ".." || name.contains('/') || name.contains('\\') {
        return None;
    }
    if parent.is_empty() {
        Some(name.to_string())
    } else {
        Some(format!("{parent}/{name}"))
    }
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
