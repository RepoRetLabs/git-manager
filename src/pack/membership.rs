//! Worktree membership: push-parity files plus the packed `.git-mgr` pockets.
//!
//! Archives and exports always include `.git-mgr/data/**`, `.git-mgr/keep/**`,
//! `.git-mgr/resource/**`, and `.git-mgr/README.md`, whether or not tracking
//! is on. `github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`,
//! `track.json`, and any other top-level name stay out.
//!
//! A worktree symlink is followed and stored as the target's bytes under the
//! link's path. Directory links copy the target tree. The canonical path of
//! each directory link is remembered so a cycle stops. A target is skipped
//! when it lies outside the worktree, under `.git/`, under `.git-mgr/`
//! (the pockets are packed by their own walk), or when push-parity
//! ignore rules would omit it. Broken and unreadable links are skipped.
//! Zip names use `/`.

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
        repo,
    };
    // Changed and untracked paths. `load_status` omits `.git-mgr` unless
    // tracking is on, and `insert_worktree` skips that tree either way.
    // The pockets are collected by their own walk.
    let listed = git::load_status(workdir)?;
    for entry in listed.entries {
        insert_worktree(workdir, &entry.path, dest, false, &mut bag)?;
    }
    insert_status_paths(workdir, repo, dest, &mut bag)?;
    insert_pockets(workdir, &mut bag)?;
    let skipped = bag.skipped.into_iter().collect();
    Ok((bag.planned, skipped))
}

struct Bag<'a> {
    planned: BTreeMap<String, Planned>,
    skipped: BTreeSet<String>,
    root: PathBuf,
    repo: &'a git2::Repository,
}

fn insert_status_paths(
    workdir: &Path,
    repo: &git2::Repository,
    dest: &Path,
    bag: &mut Bag<'_>,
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
    bag: &mut Bag<'_>,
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
    place(bag, &zip_path, &abs, store, &mut stack, false)
}

/// `data/**`, `keep/**`, `resource/**`, and `.git-mgr/README.md`.
///
/// Directory nodes are not zip entries. `data/**` stays stored. The other
/// pocket files are deflated with the rest of the worktree.
fn insert_pockets(workdir: &Path, bag: &mut Bag<'_>) -> Result<(), PackError> {
    insert_tree(workdir, mgr::GIT_MGR_DATA, true, bag)?;
    insert_tree(workdir, mgr::GIT_MGR_KEEP, false, bag)?;
    insert_tree(workdir, mgr::GIT_MGR_RESOURCE, false, bag)?;
    insert_readme(workdir, bag)
}

fn insert_tree(
    workdir: &Path,
    folder: &str,
    store: bool,
    bag: &mut Bag<'_>,
) -> Result<(), PackError> {
    let rel = PathBuf::from(mgr::GIT_MGR_DIR).join(folder);
    let abs = workdir.join(&rel);
    if !mgr::allow_files_rel(&rel) {
        return Ok(());
    }
    let zip_path = zip_path(&rel)?;
    let mut stack = HashSet::new();
    let meta = match fs::symlink_metadata(&abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() {
        return place(bag, &zip_path, &abs, store, &mut stack, false);
    }
    if meta.is_dir() {
        walk_dir(bag, &abs, &zip_path, store, &mut stack, false)?;
    }
    Ok(())
}

fn insert_readme(workdir: &Path, bag: &mut Bag<'_>) -> Result<(), PackError> {
    let rel = PathBuf::from(mgr::GIT_MGR_DIR).join(mgr::GIT_MGR_README);
    let abs = workdir.join(&rel);
    if !mgr::allow_files_rel(&rel) {
        return Ok(());
    }
    let zip_path = zip_path(&rel)?;
    let mut stack = HashSet::new();
    let meta = match fs::symlink_metadata(&abs) {
        Ok(meta) => meta,
        Err(err) if err.kind() == ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.is_file() || meta.file_type().is_symlink() {
        place(bag, &zip_path, &abs, false, &mut stack, false)?;
    }
    Ok(())
}

fn place(
    bag: &mut Bag<'_>,
    zip_path: &str,
    abs: &Path,
    store: bool,
    stack: &mut HashSet<PathBuf>,
    via_link: bool,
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
        return walk_dir(bag, abs, zip_path, store, stack, via_link);
    }
    Ok(())
}

fn materialize_link(
    bag: &mut Bag<'_>,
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
    if link_target_denied(bag, &canon) {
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
        let walked = walk_dir(bag, &canon, zip_path, store, stack, true);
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
    bag: &mut Bag<'_>,
    dir: &Path,
    zip_dir: &str,
    store: bool,
    stack: &mut HashSet<PathBuf>,
    via_link: bool,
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
        let child = entry.path();
        let child_meta = match fs::symlink_metadata(&child) {
            Ok(meta) => meta,
            Err(err) if err.kind() == ErrorKind::NotFound => continue,
            Err(err) => return Err(err.into()),
        };
        // A symlink's target is judged in `materialize_link`. A real file or
        // directory reached through a link uses the same deny rules.
        if via_link && !child_meta.file_type().is_symlink() {
            let canon = match fs::canonicalize(&child) {
                Ok(path) => path,
                Err(_) => {
                    note_skip(bag, &child_zip);
                    continue;
                }
            };
            if link_target_denied(bag, &canon) {
                note_skip(bag, &child_zip);
                continue;
            }
        }
        place(bag, &child_zip, &child, store, stack, via_link)?;
    }
    Ok(())
}

/// True when a resolved link target must not be packed.
///
/// `.git/**` would bypass sanitized config. `.git-mgr/**` would pack caches
/// or a second copy of a pocket. Ignored and excluded paths stay out, matching
/// push-parity status. A tracked file that happens to match an ignore rule
/// is kept.
fn link_target_denied(bag: &Bag<'_>, canon: &Path) -> bool {
    if !inside_root(&bag.root, canon) {
        return true;
    }
    let Ok(rel) = canon.strip_prefix(&bag.root) else {
        return true;
    };
    if rel.as_os_str().is_empty() {
        return false;
    }
    let Ok(rel_zip) = zip_path(rel) else {
        return true;
    };
    if rel_zip == ".git" || rel_zip.starts_with(".git/") {
        return true;
    }
    let mgr_prefix = format!("{}/", mgr::GIT_MGR_DIR);
    if rel_zip == mgr::GIT_MGR_DIR || rel_zip.starts_with(&mgr_prefix) {
        return true;
    }
    match bag.repo.status_file(rel) {
        Ok(status) if status.contains(git2::Status::IGNORED) => true,
        Ok(_) => false,
        Err(_) => bag.repo.is_path_ignored(rel).unwrap_or(false),
    }
}

fn put_file(bag: &mut Bag<'_>, zip_path: &str, abs: &Path, store: bool) {
    bag.planned.entry(zip_path.to_string()).or_insert(Planned {
        zip_path: zip_path.to_string(),
        body: Body::File(abs.to_path_buf()),
        store,
    });
}

fn note_skip(bag: &mut Bag<'_>, zip_path: &str) {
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
