//! A preservation-only journal. Inspection never authorizes repair or deletion:
//! external Git and filesystem writers cannot be excluded by these primitives.

use git2::{Oid, Repository};
use serde_json::{json, Value};
use std::collections::HashSet;
use std::ffi::CString;
use std::fs::File;
use std::io::{self, Read, Write};
use std::os::fd::{AsRawFd, FromRawFd};
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::MetadataExt;

const INDEX_LIMIT: u64 = 32 * 1024 * 1024;
const CLONE_LIMIT: u64 = 1024 * 1024;
const JOURNAL_LIMIT: u64 = 160 * 1024 * 1024;
const PRIVATE: &str = "git-manager";
const JOURNAL: &str = "repair-journal.json";
const OPERATION_LOCK: &str = "operation.lock";
pub(super) const V2_DIR: &str = "repair-v2";

#[allow(dead_code)]
fn generate_repair_v2_target_index(
    repo: &Repository,
    lock: &RepairOperationLock,
) -> Result<Vec<u8>, String> {
    let inner = || -> Result<Vec<u8>, Box<dyn std::error::Error>> {
        let (marker, snapshot) = verify_v2_snapshot(repo, lock)?;
        let target = Oid::from_str(snapshot["target"].as_str().ok_or("invalid target")?)?;
        let tree = repo.find_commit(target)?.tree()?;
        if !super::divergence::target_tree_is_readable(repo, &tree)? {
            return Err(invalid("target tree contains unsupported entries").into());
        }
        ensure_absent(&marker, "generated-index")?;
        ensure_absent(&marker, "generated-index.lock")?;
        let mut empty_index = b"DIRC\x00\x00\x00\x02\x00\x00\x00\x00".to_vec();
        empty_index.extend_from_slice(&super::status::sha1(&empty_index));
        write_v2_file(&marker, "generated-index", &empty_index, INDEX_LIMIT)?;
        let path = format!("/proc/self/fd/{}/generated-index", marker.as_raw_fd());
        let mut index = git2::Index::open(std::path::Path::new(&path))?;
        index.read_tree(&tree)?;
        index.write()?;
        ensure_absent(&marker, "generated-index.lock")?;
        let file = open_at(
            &marker,
            "generated-index",
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        let meta = file.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if !meta.is_file() || meta.nlink() != 1 || meta.uid() != unsafe { libc::geteuid() } {
            return Err(invalid("generated index is unsafe").into());
        }
        // SAFETY: file is an owned descriptor to the generated index.
        if unsafe { libc::fchmod(file.as_raw_fd(), 0o400) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        file.sync_all()?;
        marker.sync_all()?;
        let bytes = read_v2_file(&marker, "generated-index", INDEX_LIMIT, false)?
            .ok_or("missing generated index")?;
        let linked = open_at(
            &marker,
            "generated-index",
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        if !same_file(&file.metadata()?, &linked.metadata()?) {
            return Err(invalid("generated index was replaced").into());
        }
        let disk_index = git2::Index::open(std::path::Path::new(&path))?;
        if !super::divergence::supported_repair_index_bytes(&bytes)
            || disk_index.has_conflicts()
            || repo
                .diff_tree_to_index(Some(&tree), Some(&disk_index), None)?
                .deltas()
                .next()
                .is_some()
        {
            return Err(invalid("generated index does not match target tree").into());
        }
        let (again, again_snapshot) = verify_v2_snapshot(repo, lock)?;
        if !same_directory(&marker.metadata()?, &again.metadata()?) || snapshot != again_snapshot {
            return Err(invalid("recovery snapshot changed during index generation").into());
        }
        if read_v2_file(&marker, "generated-index", INDEX_LIMIT, false)? != Some(bytes.clone()) {
            return Err(invalid("generated index changed during verification").into());
        }
        Ok(bytes)
    };
    inner().map_err(|err| {
        format!("cannot safely generate target index; preserve all recovery artifacts: {err}")
    })
}

#[allow(dead_code)]
fn create_repair_v2_snapshot(
    repo: &Repository,
    target: Oid,
    backup: &str,
    lock: &RepairOperationLock,
) -> Result<(), String> {
    let inner = || -> Result<(), Box<dyn std::error::Error>> {
        if lock.operation != libc::LOCK_EX {
            return Err(invalid("exclusive repair lock is required").into());
        }
        lock.verify(repo)?;
        let root = root(repo)?;
        ensure_absent(&root, "commondir")?;
        ensure_absent(&root, "index.lock")?;
        let private = private_dir(&root, false)?;
        ensure_absent(&private, JOURNAL)?;
        ensure_absent(&private, V2_DIR)?;
        let (branch, head) = current_refs(repo, backup)?;
        repo.find_commit(head)?;
        repo.find_commit(target)?;
        let index = read_file(&root, "index", INDEX_LIMIT, false)?.ok_or("missing index")?;
        let clone = read_file(&private, "clone.json", CLONE_LIMIT, true)?;
        if let Some(bytes) = &clone {
            validate_clone(bytes)?;
        }
        let workdir = repo.workdir().ok_or("bare repository")?;
        let workdir_meta = std::fs::metadata(workdir)?;
        let git_meta = root.metadata()?;
        let value = json!({
            "version": 2,
            "operation_id": glib::uuid_string_random().to_string(),
            "original_head": head.to_string(),
            "target": target.to_string(),
            "branch": branch,
            "backup_ref": backup,
            "index": index,
            "clone": clone,
            "git_dir_dev": git_meta.dev(),
            "git_dir_ino": git_meta.ino(),
            "workdir_dev": workdir_meta.dev(),
            "workdir_ino": workdir_meta.ino(),
        });
        let bytes = serde_json::to_vec(&value)?;
        if bytes.len() as u64 > JOURNAL_LIMIT {
            return Err(invalid("recovery snapshot is oversized").into());
        }
        lock.verify(repo)?;
        ensure_absent(&root, "index.lock")?;
        let name = c_name(V2_DIR);
        // SAFETY: private and name are valid for mkdirat.
        if unsafe { libc::mkdirat(private.as_raw_fd(), name.as_ptr(), 0o700) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        private.sync_all()?;
        let marker = open_at(
            &private,
            V2_DIR,
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
            0,
        )?;
        let marker_meta = marker.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if marker_meta.uid() != unsafe { libc::geteuid() } || marker_meta.mode() & 0o7777 != 0o700 {
            return Err(invalid("recovery directory is unsafe").into());
        }
        let mut file = open_at(
            &marker,
            "snapshot.json",
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
            0o600,
        )?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        // SAFETY: file is still the exclusively created snapshot descriptor.
        if unsafe { libc::fchmod(file.as_raw_fd(), 0o400) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        file.sync_all()?;
        let written = file.metadata()?;
        let copied = read_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?;
        let linked = open_at(
            &marker,
            "snapshot.json",
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        if copied.as_deref() != Some(bytes.as_slice())
            || written.nlink() != 1
            || !same_file(&written, &linked.metadata()?)
        {
            return Err(invalid("recovery snapshot verification failed").into());
        }
        marker.sync_all()?;
        private.sync_all()?;
        root.sync_all()?;
        check_directory(&private, V2_DIR, &marker)?;
        lock.verify(repo)?;
        ensure_absent(&root, "index.lock")?;
        if current_refs(repo, backup)? != (branch, head)
            || read_file(&root, "index", INDEX_LIMIT, false)? != Some(index)
            || read_file(&private, "clone.json", CLONE_LIMIT, true)? != clone
        {
            return Err(invalid("repository changed during recovery snapshot").into());
        }
        let current_workdir = std::fs::metadata(workdir)?;
        if current_workdir.dev() != workdir_meta.dev()
            || current_workdir.ino() != workdir_meta.ino()
        {
            return Err(invalid("worktree changed during recovery snapshot").into());
        }
        Ok(())
    };
    inner().map_err(|err| {
        format!("cannot safely create recovery snapshot; preserve any recovery artifacts: {err}")
    })
}

#[allow(dead_code)]
fn prepare_repair_v2_target(
    repo: &Repository,
    lock: &RepairOperationLock,
    target_index: &[u8],
    target_clone: &crate::worktree::clone_record::CloneState,
) -> Result<(), String> {
    let inner = || -> Result<(), Box<dyn std::error::Error>> {
        let (marker, snapshot) = verify_v2_snapshot(repo, lock)?;
        if let Some(generated) = read_v2_file(&marker, "generated-index", INDEX_LIMIT, true)? {
            if generated != target_index {
                return Err(invalid("generated target index changed").into());
            }
        }
        let snapshot_bytes = read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?
            .ok_or("missing recovery snapshot")?;
        if parse_v2_snapshot(&snapshot_bytes)? != snapshot {
            return Err(invalid("recovery snapshot changed").into());
        }
        if target_index.len() as u64 > INDEX_LIMIT
            || !super::divergence::supported_repair_index_bytes(target_index)
        {
            return Err(invalid("unsupported target index").into());
        }
        let target = Oid::from_str(snapshot["target"].as_str().ok_or("invalid target")?)?;
        let tree = repo.find_commit(target)?.tree()?;
        if !super::divergence::target_tree_is_readable(repo, &tree)? {
            return Err(invalid("target tree contains unsupported entries").into());
        }
        let workdir = repo.workdir().ok_or("bare repository")?;
        let current = crate::worktree::clone_record::read_clone_state_checked(workdir)?
            .ok_or("missing linked clone state")?;
        if !current.linked
            || !target_clone.linked
            || target_clone.record != current.record
            || target_clone.base != Some(target)
        {
            return Err(invalid("target clone state does not preserve the link").into());
        }
        let clone_bytes = target_clone.body().into_bytes();
        validate_clone(&clone_bytes)?;
        ensure_absent(&marker, "target-index")?;
        ensure_absent(&marker, "target-clone.json")?;
        ensure_absent(&marker, "prepared.json")?;
        write_v2_file(&marker, "target-index", target_index, INDEX_LIMIT)?;
        let index_path = format!("/proc/self/fd/{}/target-index", marker.as_raw_fd());
        let index = git2::Index::open(std::path::Path::new(&index_path))?;
        if index.has_conflicts()
            || index.iter().any(|entry| {
                entry.flags & libgit2_sys::GIT_INDEX_ENTRY_VALID as u16 != 0
                    || entry.flags_extended != 0
            })
        {
            return Err(invalid("target index has unsupported entries").into());
        }
        if repo
            .diff_tree_to_index(Some(&tree), Some(&index), None)?
            .deltas()
            .next()
            .is_some()
        {
            return Err(invalid("target index does not match target tree").into());
        }
        write_v2_file(&marker, "target-clone.json", &clone_bytes, CLONE_LIMIT)?;
        let prepared = json!({
            "version": 2,
            "operation_id": snapshot["operation_id"],
            "target": target.to_string(),
            "snapshot_oid": Oid::hash_object(git2::ObjectType::Blob, &snapshot_bytes)?.to_string(),
            "target_index_oid": Oid::hash_object(git2::ObjectType::Blob, target_index)?.to_string(),
            "target_clone_oid": Oid::hash_object(git2::ObjectType::Blob, &clone_bytes)?.to_string(),
        });
        let prepared_bytes = serde_json::to_vec(&prepared)?;
        write_v2_file(&marker, "prepared.json", &prepared_bytes, CLONE_LIMIT)?;
        marker.sync_all()?;
        let (reopened, again) = verify_v2_snapshot(repo, lock)?;
        if !same_directory(&marker.metadata()?, &reopened.metadata()?)
            || again != snapshot
            || read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?.as_deref()
                != Some(snapshot_bytes.as_slice())
            || read_file(&marker, "target-index", INDEX_LIMIT, false)?.as_deref()
                != Some(target_index)
            || read_file(&marker, "target-clone.json", CLONE_LIMIT, false)?.as_deref()
                != Some(clone_bytes.as_slice())
            || read_file(&marker, "prepared.json", CLONE_LIMIT, false)?.as_deref()
                != Some(prepared_bytes.as_slice())
        {
            return Err(invalid("target preparation changed during verification").into());
        }
        Ok(())
    };
    inner().map_err(|err| {
        format!("cannot safely prepare recovery target; preserve all recovery artifacts: {err}")
    })
}

#[derive(Clone, Copy, PartialEq, Eq)]
#[allow(dead_code)]
enum RepairV2Step {
    LinkIntent,
    LinkComplete,
    CheckoutIntent,
    CheckoutComplete,
    RefIntent,
    RefComplete,
    IndexIntent,
    IndexComplete,
    CloneIntent,
    CloneComplete,
}

#[derive(Debug, PartialEq, Eq)]
#[allow(dead_code)]
enum RepairV2RecoveryState {
    Original,
    Target,
}

#[allow(dead_code)]
fn inspect_repair_v2_recovery_locked(
    repo: &Repository,
    lock: &RepairOperationLock,
    git_locks: &[RecoveryGitLock],
) -> Result<RepairV2RecoveryState, String> {
    inspect_repair_v2_recovery_inner(repo, lock, Some(git_locks))
}

#[allow(dead_code)]
/// Advisory only: this observation does not hold Git locks or authorize removal.
fn inspect_repair_v2_recovery(
    repo: &Repository,
    lock: &RepairOperationLock,
) -> Result<RepairV2RecoveryState, String> {
    inspect_repair_v2_recovery_inner(repo, lock, None)
}

fn inspect_repair_v2_recovery_inner(
    repo: &Repository,
    lock: &RepairOperationLock,
    git_locks: Option<&[RecoveryGitLock]>,
) -> Result<RepairV2RecoveryState, String> {
    let inner = || -> Result<RepairV2RecoveryState, Box<dyn std::error::Error>> {
        let (marker, operation, count) = inspect_v2_records(repo, lock)?;
        let root = root(repo)?;
        let private = private_dir(&root, false)?;
        if repo.state() != git2::RepositoryState::Clean {
            return Err(invalid("a Git operation is active").into());
        }
        let snapshot_bytes = read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?
            .ok_or("missing recovery snapshot")?;
        let snapshot = parse_v2_snapshot(&snapshot_bytes)?;
        let branch = snapshot["branch"].as_str().ok_or("invalid branch")?;
        let backup = snapshot["backup_ref"]
            .as_str()
            .ok_or("invalid backup ref")?;
        check_recovery_git_locks(&root, branch, backup, git_locks)?;
        let original = Oid::from_str(snapshot["original_head"].as_str().ok_or("invalid HEAD")?)?;
        let target = Oid::from_str(snapshot["target"].as_str().ok_or("invalid target")?)?;
        let original_index: Vec<u8> = serde_json::from_value(snapshot["index"].clone())?;
        let original_clone: Option<Vec<u8>> = serde_json::from_value(snapshot["clone"].clone())?;
        let target_index = read_v2_file(&marker, "target-index", INDEX_LIMIT, false)?
            .ok_or("missing target index")?;
        let target_clone = read_v2_file(&marker, "target-clone.json", CLONE_LIMIT, false)?
            .ok_or("missing target clone")?;
        let actual_index = read_file(&root, "index", INDEX_LIMIT, false)?;
        let actual_clone = read_file(&private, "clone.json", CLONE_LIMIT, true)?;
        let observed = observed_refs(repo, backup)?;
        if observed.0 != branch || observed.2 != Some(original) {
            return Err(invalid("branch or backup does not match").into());
        }
        super::divergence::validate_backup_objects(repo)?;
        super::divergence::verify_backup_history(repo, original)?;
        let original_tree = repo.find_commit(original)?.tree()?;
        let target_tree = repo.find_commit(target)?.tree()?;
        if !super::divergence::target_tree_is_readable(repo, &target_tree)? {
            return Err(invalid("target tree is incomplete or unsupported").into());
        }
        let state = if observed.1 == Some(original)
            && actual_index.as_ref() == Some(&original_index)
            && actual_clone == original_clone
        {
            RepairV2RecoveryState::Original
        } else if observed.1 == Some(target)
            && actual_index.as_ref() == Some(&target_index)
            && actual_clone.as_ref() == Some(&target_clone)
        {
            let original_clone_bytes = match original_clone.as_ref() {
                Some(bytes) => bytes.clone(),
                None => {
                    let entry = original_tree.get_path(std::path::Path::new(
                        crate::worktree::clone_record::CLONE_JSON_REL,
                    ))?;
                    if entry.filemode() != 0o100644 || entry.kind() != Some(git2::ObjectType::Blob)
                    {
                        return Err(invalid("legacy clone source is unsupported").into());
                    }
                    let blob = repo.find_blob(entry.id())?;
                    if blob.content().len() as u64 > CLONE_LIMIT
                        || Oid::hash_object(git2::ObjectType::Blob, blob.content())? != entry.id()
                    {
                        return Err(invalid("legacy clone source is oversized or corrupt").into());
                    }
                    blob.content().to_vec()
                }
            };
            validate_clone(&original_clone_bytes)?;
            let source = crate::worktree::clone_record::CloneRecord::parse_state(
                std::str::from_utf8(&original_clone_bytes)?,
            )
            .ok_or("invalid original clone source")?;
            let prepared = crate::worktree::clone_record::CloneRecord::parse_state(
                std::str::from_utf8(&target_clone)?,
            )
            .ok_or("invalid target clone source")?;
            if !source.linked
                || !prepared.linked
                || source.record != prepared.record
                || prepared.base != Some(target)
            {
                return Err(invalid("target clone source does not match original").into());
            }
            RepairV2RecoveryState::Target
        } else {
            return Err(invalid("repository is in a mixed recovery state").into());
        };
        let mut index = repo.index()?;
        index.read(true)?;
        let tree = match state {
            RepairV2RecoveryState::Original => &original_tree,
            RepairV2RecoveryState::Target => &target_tree,
        };
        if index.has_conflicts()
            || repo
                .diff_tree_to_index(Some(tree), Some(&index), None)?
                .deltas()
                .next()
                .is_some()
            || !super::divergence::tracked_worktree_matches(repo, &index)?
        {
            return Err(invalid("index or tracked worktree differs from the selected tree").into());
        }
        if read_file(&root, "index", INDEX_LIMIT, false)? != actual_index
            || read_file(&private, "clone.json", CLONE_LIMIT, true)? != actual_clone
            || observed_refs(repo, backup)? != observed
            || repo.state() != git2::RepositoryState::Clean
        {
            return Err(invalid("repository changed during recovery inspection").into());
        }
        check_recovery_git_locks(&root, branch, backup, git_locks)?;
        let (again, again_operation, again_count) = inspect_v2_records(repo, lock)?;
        if !same_directory(&marker.metadata()?, &again.metadata()?)
            || again_operation != operation
            || again_count != count
            || read_v2_file(&again, "snapshot.json", JOURNAL_LIMIT, false)? != Some(snapshot_bytes)
        {
            return Err(invalid("recovery artifacts changed during inspection").into());
        }
        Ok(state)
    };
    inner().map_err(|err| format!("cannot verify recovery state; retain all artifacts: {err}"))
}

fn check_recovery_git_locks(
    root: &File,
    branch: &str,
    backup: &str,
    held: Option<&[RecoveryGitLock]>,
) -> io::Result<()> {
    if let Some(held) = held {
        let expected = [
            "index.lock".to_owned(),
            "HEAD.lock".to_owned(),
            "packed-refs.lock".to_owned(),
            format!("{branch}.lock"),
            format!("{backup}.lock"),
        ];
        if held.len() != expected.len() {
            return Err(invalid("recovery Git lock set is incomplete"));
        }
        for (guard, path) in held.iter().zip(expected) {
            if guard.path != path || !same_directory(&root.metadata()?, &guard.root.metadata()?) {
                return Err(invalid("recovery Git lock set changed"));
            }
            guard.verify()?;
        }
    } else {
        ensure_absent(root, "index.lock")?;
        ensure_absent(root, "HEAD.lock")?;
        ensure_absent(root, "packed-refs.lock")?;
        ensure_ref_lock_absent(root, branch)?;
        ensure_ref_lock_absent(root, backup)?;
    }
    Ok(())
}

fn ensure_ref_lock_absent(root: &File, name: &str) -> io::Result<()> {
    let mut parts = name.split('/').peekable();
    let mut dir = root.try_clone()?;
    while let Some(part) = parts.next() {
        if parts.peek().is_none() {
            return ensure_absent(&dir, &format!("{part}.lock"));
        }
        match open_at(
            &dir,
            part,
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
            0,
        ) {
            Ok(next) => dir = next,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
            Err(err) => return Err(err),
        }
    }
    Err(invalid("invalid reference name"))
}

#[allow(dead_code)]
fn record_repair_v2_step(
    repo: &Repository,
    lock: &RepairOperationLock,
    step: RepairV2Step,
) -> Result<(), String> {
    let inner = || -> Result<(), Box<dyn std::error::Error>> {
        let (marker, operation, count) = inspect_v2_records(repo, lock)?;
        let steps = repair_v2_steps();
        let Some((expected, name)) = steps.get(count) else {
            return Err(invalid("all recovery stages already recorded").into());
        };
        if *expected != step {
            return Err(invalid("recovery stages must be recorded in order").into());
        }
        let record = json!({"version": 2, "operation_id": operation, "stage": name});
        let bytes = serde_json::to_vec(&record)?;
        write_v2_file(&marker, name, &bytes, CLONE_LIMIT)?;
        let (again, again_operation, again_count) = inspect_v2_records(repo, lock)?;
        if !same_directory(&marker.metadata()?, &again.metadata()?)
            || again_operation != operation
            || again_count != count + 1
        {
            return Err(invalid("recovery record changed during verification").into());
        }
        Ok(())
    };
    inner().map_err(|err| {
        format!("cannot safely record recovery stage; preserve all recovery artifacts: {err}")
    })
}

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, message)
}

fn c_name(name: &str) -> CString {
    CString::new(name).expect("fixed path component")
}

pub(super) fn open_at(dir: &File, name: &str, flags: i32, mode: libc::mode_t) -> io::Result<File> {
    let name = c_name(name);
    // SAFETY: dir and name remain valid for the duration of openat.
    let fd = unsafe {
        libc::openat(
            dir.as_raw_fd(),
            name.as_ptr(),
            flags | libc::O_CLOEXEC,
            mode,
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: openat returned a new, owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}

pub(super) fn root(repo: &Repository) -> io::Result<File> {
    if repo.is_bare() || repo.is_worktree() {
        return Err(invalid(
            "bare repositories and linked worktrees are unsupported",
        ));
    }
    let path = repo.path().as_os_str().as_bytes();
    let path = path.strip_suffix(b"/").unwrap_or(path);
    let path = CString::new(path).map_err(|_| invalid("invalid git directory"))?;
    // SAFETY: path is a NUL-terminated string and the descriptor is owned below.
    let fd = unsafe {
        libc::open(
            path.as_ptr(),
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC,
        )
    };
    if fd < 0 {
        Err(io::Error::last_os_error())
    } else {
        // SAFETY: open returned a new, owned descriptor.
        Ok(unsafe { File::from_raw_fd(fd) })
    }
}

pub(super) fn same_file(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.dev() == b.dev()
        && a.ino() == b.ino()
        && a.len() == b.len()
        && a.mtime() == b.mtime()
        && a.mtime_nsec() == b.mtime_nsec()
        && a.ctime() == b.ctime()
        && a.ctime_nsec() == b.ctime_nsec()
}

fn check_directory(parent: &File, name: &str, opened: &File) -> io::Result<()> {
    let current = open_at(
        parent,
        name,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )?;
    let a = opened.metadata()?;
    let b = current.metadata()?;
    if a.dev() != b.dev() || a.ino() != b.ino() {
        return Err(invalid("private directory changed"));
    }
    Ok(())
}

pub(super) fn private_dir(root: &File, create: bool) -> io::Result<File> {
    if create {
        let name = c_name(PRIVATE);
        // SAFETY: root and name remain valid during mkdirat.
        let rc = unsafe { libc::mkdirat(root.as_raw_fd(), name.as_ptr(), 0o700) };
        if rc == 0 {
            root.sync_all()?;
        } else {
            let err = io::Error::last_os_error();
            if err.kind() != io::ErrorKind::AlreadyExists {
                return Err(err);
            }
        }
    }
    let dir = open_at(
        root,
        PRIVATE,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )?;
    let meta = dir.metadata()?;
    // SAFETY: geteuid has no arguments or side effects.
    if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o022 != 0 {
        return Err(invalid("private directory is not safely owned"));
    }
    Ok(dir)
}

pub(crate) struct RepairOperationLock {
    root: File,
    private: File,
    file: File,
    operation: i32,
    worktree: Option<super::WorktreeBufferLease>,
}

impl RepairOperationLock {
    pub(crate) fn verify(&self, repo: &Repository) -> io::Result<()> {
        if let Some(worktree) = &self.worktree {
            worktree.verify(repo.workdir().ok_or_else(|| invalid("missing worktree"))?)?;
        }
        let current_root = root(repo)?;
        let original = self.root.metadata()?;
        let current = current_root.metadata()?;
        if original.dev() != current.dev() || original.ino() != current.ino() {
            return Err(invalid("git directory changed"));
        }
        let current_private = private_dir(&self.root, false)?;
        let original = self.private.metadata()?;
        let current = current_private.metadata()?;
        if original.dev() != current.dev() || original.ino() != current.ino() {
            return Err(invalid("private directory changed"));
        }
        let current_file = open_at(
            &self.private,
            OPERATION_LOCK,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        let original = self.file.metadata()?;
        let current = current_file.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if !original.is_file()
            || original.nlink() != 1
            || original.len() != 0
            || original.uid() != unsafe { libc::geteuid() }
            || original.mode() & 0o7777 != 0o600
            || !same_file(&original, &current)
        {
            return Err(invalid("operation lock is unsafe or changed"));
        }
        Ok(())
    }
}

fn lock_operation(repo: &Repository, operation: i32) -> io::Result<RepairOperationLock> {
    let worktree = if operation == libc::LOCK_EX {
        Some(super::WorktreeBufferLease::exclusive(
            repo.workdir().ok_or_else(|| invalid("missing worktree"))?,
        )?)
    } else {
        None
    };
    let root = root(repo)?;
    ensure_absent(&root, "commondir")?;
    let private = private_dir(&root, true)?;
    let file = open_at(
        &private,
        OPERATION_LOCK,
        libc::O_RDWR | libc::O_CREAT | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0o600,
    )?;
    let lock = RepairOperationLock {
        root,
        private,
        file,
        operation,
        worktree,
    };
    lock.verify(repo)?;
    // SAFETY: the descriptor stays owned by lock until it is dropped.
    if unsafe { libc::flock(lock.file.as_raw_fd(), operation | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    lock.verify(repo)?;
    lock.file.sync_all()?;
    lock.private.sync_all()?;
    Ok(lock)
}

pub(crate) fn lock_repair_operation(repo: &Repository) -> io::Result<RepairOperationLock> {
    lock_operation(repo, libc::LOCK_EX)
}

pub(super) struct RecoveryGitLock {
    root: File,
    dir: File,
    file: File,
    name: String,
    parent: Vec<String>,
    path: String,
    active: bool,
}

impl RecoveryGitLock {
    pub(super) fn create(root: &File, path: &str) -> io::Result<Self> {
        let mut parts = path.split('/').peekable();
        let mut dir = root.try_clone()?;
        let mut parent = Vec::new();
        let name = loop {
            let part = parts
                .next()
                .ok_or_else(|| invalid("invalid Git lock path"))?;
            if part.is_empty() || part == "." || part == ".." {
                return Err(invalid("invalid Git lock path"));
            }
            if parts.peek().is_none() {
                break part.to_owned();
            }
            dir = open_at(
                &dir,
                part,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
                0,
            )?;
            parent.push(part.to_owned());
        };
        let owned_root = root.try_clone()?;
        let file = open_at(
            &dir,
            &name,
            libc::O_RDWR | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
            0o600,
        )?;
        Ok(Self {
            root: owned_root,
            dir,
            file,
            name,
            parent,
            path: path.to_owned(),
            active: true,
        })
    }

    pub(super) fn verify(&self) -> io::Result<()> {
        self.verify_size(0)
    }

    fn verify_size(&self, size: u64) -> io::Result<()> {
        let mut parent = self.root.try_clone()?;
        for component in &self.parent {
            parent = open_at(
                &parent,
                component,
                libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
                0,
            )?;
        }
        if !same_directory(&self.dir.metadata()?, &parent.metadata()?) {
            return Err(invalid("Git lock directory changed"));
        }
        let current = open_at(
            &self.dir,
            &self.name,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        let owned = self.file.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if !owned.is_file()
            || owned.nlink() != 1
            || owned.len() != size
            || owned.uid() != unsafe { libc::geteuid() }
            || !same_file(&owned, &current.metadata()?)
        {
            return Err(invalid("owned Git lock changed"));
        }
        Ok(())
    }

    pub(super) fn release(&mut self) -> io::Result<()> {
        self.active = false;
        self.verify()?;
        let name = c_name(&self.name);
        // SAFETY: dir and name remain valid for unlinkat.
        if unsafe { libc::unlinkat(self.dir.as_raw_fd(), name.as_ptr(), 0) } != 0 {
            return Err(io::Error::last_os_error());
        }
        Ok(())
    }

    pub(super) fn install(&mut self, bytes: &[u8]) -> io::Result<()> {
        if self.path != "index.lock" || !self.parent.is_empty() {
            return Err(invalid(
                "only an owned root index lock can install an index",
            ));
        }
        self.verify()?;
        self.file.write_all(bytes)?;
        self.file.sync_all()?;
        if let Err(err) = self.verify_size(bytes.len() as u64) {
            self.active = false;
            return Err(err);
        }
        if read_file(&self.dir, &self.name, bytes.len() as u64, false)?.as_deref() != Some(bytes) {
            self.active = false;
            return Err(invalid("index lock bytes changed before installation"));
        }
        let old = c_name(&self.name);
        let new = c_name("index");
        self.active = false;
        // SAFETY: both names and the owned directory remain valid.
        if unsafe {
            libc::renameat(
                self.dir.as_raw_fd(),
                old.as_ptr(),
                self.dir.as_raw_fd(),
                new.as_ptr(),
            )
        } != 0
        {
            return Err(io::Error::last_os_error());
        }
        self.dir.sync_all()
    }
}

impl Drop for RecoveryGitLock {
    fn drop(&mut self) {
        if self.active {
            if let Err(err) = self.release() {
                eprintln!("could not release owned recovery Git lock: {err}");
            }
        }
    }
}

fn recovery_ref_lock(root: &File, name: &str) -> io::Result<RecoveryGitLock> {
    if !git2::Reference::is_valid_name(name) {
        return Err(invalid("invalid recovery reference"));
    }
    RecoveryGitLock::create(root, &format!("{name}.lock"))
}

#[allow(dead_code)]
fn with_recovery_git_locks<T>(
    repo: &Repository,
    lock: &RepairOperationLock,
    branch: &str,
    backup: &str,
    action: impl FnOnce(&[RecoveryGitLock]) -> Result<T, String>,
) -> Result<T, String> {
    if lock.operation != libc::LOCK_EX
        || !branch.starts_with("refs/heads/")
        || !backup.starts_with("refs/git-manager/repair-backups/")
    {
        return Err("invalid recovery lock request".into());
    }
    lock.verify(repo).map_err(|err| err.to_string())?;
    let root = root(repo).map_err(|err| err.to_string())?;
    let mut guards = Vec::new();
    let acquire = (|| -> io::Result<()> {
        for name in ["index.lock", "HEAD.lock", "packed-refs.lock"] {
            guards.push(RecoveryGitLock::create(&root, name)?);
        }
        guards.push(recovery_ref_lock(&root, branch)?);
        guards.push(recovery_ref_lock(&root, backup)?);
        for guard in &guards {
            guard.verify()?;
        }
        Ok(())
    })();
    let result = match acquire {
        Ok(()) => match lock.verify(repo) {
            Ok(()) => action(&guards),
            Err(err) => Err(err.to_string()),
        },
        Err(err) => Err(format!("cannot acquire recovery Git locks: {err}")),
    };
    let mut release_errors = Vec::new();
    for mut guard in guards.into_iter().rev() {
        if let Err(err) = guard.release() {
            release_errors.push(err.to_string());
        }
    }
    if !release_errors.is_empty() {
        return Err(format!(
            "cannot safely release recovery Git locks: {}; operation result: {}",
            release_errors.join("; "),
            result.as_ref().err().map_or("completed", String::as_str)
        ));
    }
    result
}

pub(crate) fn lock_repository_write(repo: &Repository) -> io::Result<RepairOperationLock> {
    lock_operation(repo, libc::LOCK_SH)
}

fn lock_existing_for_observation(repo: &Repository) -> io::Result<RepairOperationLock> {
    let root = root(repo)?;
    ensure_absent(&root, "commondir")?;
    let private = private_dir(&root, false)?;
    let file = open_at(
        &private,
        OPERATION_LOCK,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    let lock = RepairOperationLock {
        root,
        private,
        file,
        operation: libc::LOCK_SH,
        worktree: None,
    };
    lock.verify(repo)?;
    // SAFETY: the descriptor stays owned by lock until it is dropped.
    if unsafe { libc::flock(lock.file.as_raw_fd(), libc::LOCK_SH | libc::LOCK_NB) } != 0 {
        return Err(io::Error::last_os_error());
    }
    lock.verify(repo)?;
    Ok(lock)
}

pub(super) fn lock_sync_operation(
    repo: &Repository,
    action: &str,
) -> Result<Option<RepairOperationLock>, git2::Error> {
    if repo.is_bare() || repo.is_worktree() {
        return Ok(None);
    }
    lock_repository_write(repo).map(Some).map_err(|error| {
        git2::Error::from_str(&format!("cannot coordinate {action} with repair: {error}"))
    })
}

pub(super) fn verify_sync_lock(
    lock: Option<&RepairOperationLock>,
    repo: &Repository,
    uncertainty: &str,
) -> Result<(), git2::Error> {
    if let Some(lock) = lock {
        lock.verify(repo).map_err(|error| {
            git2::Error::from_str(&format!(
                "{uncertainty}, but its operation lock changed: {error}"
            ))
        })?;
    }
    Ok(())
}

pub(super) fn read_file(
    dir: &File,
    name: &str,
    max: u64,
    optional: bool,
) -> io::Result<Option<Vec<u8>>> {
    let file = match open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    ) {
        Ok(file) => file,
        Err(err) if optional && err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let before = file.metadata()?;
    if !before.is_file() || before.nlink() != 1 || before.len() > max {
        return Err(invalid("unsafe or oversized recovery input"));
    }
    let mut bytes = Vec::new();
    (&file).take(max + 1).read_to_end(&mut bytes)?;
    let after = file.metadata()?;
    let reopened = open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    let current = reopened.metadata()?;
    if bytes.len() as u64 > max || !same_file(&before, &after) || !same_file(&before, &current) {
        return Err(invalid("recovery input changed during inspection"));
    }
    Ok(Some(bytes))
}

pub(super) fn read_index_for_preview(repo: &Repository) -> io::Result<Vec<u8>> {
    let root = root(repo)?;
    read_file(&root, "index", INDEX_LIMIT, false)?.ok_or_else(|| invalid("missing index"))
}

fn same_directory(a: &std::fs::Metadata, b: &std::fs::Metadata) -> bool {
    a.is_dir() && b.is_dir() && a.dev() == b.dev() && a.ino() == b.ino()
}

fn repair_v2_steps() -> [(RepairV2Step, &'static str); 10] {
    [
        (RepairV2Step::LinkIntent, "01-link-intent.json"),
        (RepairV2Step::LinkComplete, "02-link-complete.json"),
        (RepairV2Step::CheckoutIntent, "03-checkout-intent.json"),
        (RepairV2Step::CheckoutComplete, "04-checkout-complete.json"),
        (RepairV2Step::RefIntent, "05-ref-intent.json"),
        (RepairV2Step::RefComplete, "06-ref-complete.json"),
        (RepairV2Step::IndexIntent, "07-index-intent.json"),
        (RepairV2Step::IndexComplete, "08-index-complete.json"),
        (RepairV2Step::CloneIntent, "09-clone-intent.json"),
        (RepairV2Step::CloneComplete, "10-clone-complete.json"),
    ]
}

fn read_v2_file(dir: &File, name: &str, limit: u64, optional: bool) -> io::Result<Option<Vec<u8>>> {
    let file = match open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    ) {
        Ok(file) => file,
        Err(err) if optional && err.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(err) => return Err(err),
    };
    let meta = file.metadata()?;
    // SAFETY: geteuid has no arguments or side effects.
    if !meta.is_file()
        || meta.nlink() != 1
        || meta.uid() != unsafe { libc::geteuid() }
        || meta.mode() & 0o7777 != 0o400
    {
        return Err(invalid("recovery file permissions or identity are unsafe"));
    }
    let bytes = read_file(dir, name, limit, false)?;
    let reopened = open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    if !same_file(&meta, &reopened.metadata()?) {
        return Err(invalid("recovery file was replaced"));
    }
    Ok(bytes)
}

fn parse_v2_snapshot(bytes: &[u8]) -> Result<Value, Box<dyn std::error::Error>> {
    validate_distinct_keys(bytes)?;
    let value: Value = serde_json::from_slice(bytes)?;
    let fields = value.as_object().ok_or("invalid recovery snapshot")?;
    let names = [
        "version",
        "operation_id",
        "original_head",
        "target",
        "branch",
        "backup_ref",
        "index",
        "clone",
        "git_dir_dev",
        "git_dir_ino",
        "workdir_dev",
        "workdir_ino",
    ];
    if fields.len() != names.len()
        || !names.iter().all(|name| fields.contains_key(*name))
        || value["version"] != 2
        || !value["operation_id"]
            .as_str()
            .is_some_and(glib::uuid_string_is_valid)
    {
        return Err(invalid("unsupported recovery snapshot").into());
    }
    let branch = value["branch"].as_str().ok_or("invalid branch")?;
    let backup = value["backup_ref"].as_str().ok_or("invalid backup ref")?;
    if !branch.starts_with("refs/heads/")
        || !git2::Reference::is_valid_name(branch)
        || !backup.starts_with("refs/git-manager/repair-backups/")
        || !git2::Reference::is_valid_name(backup)
    {
        return Err(invalid("invalid recovery references").into());
    }
    for key in ["original_head", "target"] {
        let text = value[key].as_str().ok_or("invalid recovery OID")?;
        if text.len() != 40 || Oid::from_str(text).is_err() {
            return Err(invalid("invalid recovery OID").into());
        }
    }
    let index: Vec<u8> = serde_json::from_value(value["index"].clone())?;
    let clone: Option<Vec<u8>> = serde_json::from_value(value["clone"].clone())?;
    if index.len() as u64 > INDEX_LIMIT
        || !super::divergence::supported_repair_index_bytes(&index)
        || clone
            .as_ref()
            .is_some_and(|bytes| bytes.len() as u64 > CLONE_LIMIT)
    {
        return Err(invalid("unsupported recovery snapshot data").into());
    }
    if let Some(bytes) = &clone {
        validate_clone(bytes)?;
    }
    Ok(value)
}

fn inspect_v2_records(
    repo: &Repository,
    lock: &RepairOperationLock,
) -> Result<(File, String, usize), Box<dyn std::error::Error>> {
    if lock.operation != libc::LOCK_EX {
        return Err(invalid("exclusive repair lock is required").into());
    }
    lock.verify(repo)?;
    let root = root(repo)?;
    ensure_absent(&root, "commondir")?;
    let private = private_dir(&root, false)?;
    ensure_absent(&private, JOURNAL)?;
    let marker = open_at(
        &private,
        V2_DIR,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )?;
    let marker_meta = marker.metadata()?;
    // SAFETY: geteuid has no arguments or side effects.
    if marker_meta.uid() != unsafe { libc::geteuid() } || marker_meta.mode() & 0o7777 != 0o700 {
        return Err(invalid("recovery directory is unsafe").into());
    }
    let snapshot_bytes = read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?
        .ok_or("missing recovery snapshot")?;
    let snapshot = parse_v2_snapshot(&snapshot_bytes)?;
    let operation = snapshot["operation_id"]
        .as_str()
        .ok_or("invalid operation")?
        .to_owned();
    let target = snapshot["target"].as_str().ok_or("invalid target")?;
    let original = snapshot["original_head"]
        .as_str()
        .ok_or("invalid original tip")?;
    if target.len() != 40 || original.len() != 40 {
        return Err(invalid("invalid recovery OID").into());
    }
    let target_oid = Oid::from_str(target)?;
    let original_oid = Oid::from_str(original)?;
    let backup = snapshot["backup_ref"]
        .as_str()
        .ok_or("invalid backup ref")?;
    if !backup.starts_with("refs/git-manager/repair-backups/")
        || !git2::Reference::is_valid_name(backup)
        || repo.find_reference(backup)?.target() != Some(original_oid)
    {
        return Err(invalid("recovery backup is missing or changed").into());
    }
    let git_meta = root.metadata()?;
    let workdir_meta = std::fs::metadata(repo.workdir().ok_or("bare repository")?)?;
    if !workdir_meta.is_dir()
        || snapshot["git_dir_dev"].as_u64() != Some(git_meta.dev())
        || snapshot["git_dir_ino"].as_u64() != Some(git_meta.ino())
        || snapshot["workdir_dev"].as_u64() != Some(workdir_meta.dev())
        || snapshot["workdir_ino"].as_u64() != Some(workdir_meta.ino())
    {
        return Err(invalid("repository identity changed").into());
    }
    let target_index =
        read_v2_file(&marker, "target-index", INDEX_LIMIT, false)?.ok_or("missing target index")?;
    if let Some(generated) = read_v2_file(&marker, "generated-index", INDEX_LIMIT, true)? {
        if generated != target_index {
            return Err(invalid("generated target index changed").into());
        }
    }
    let target_clone = read_v2_file(&marker, "target-clone.json", CLONE_LIMIT, false)?
        .ok_or("missing target clone")?;
    validate_clone(&target_clone)?;
    let target_state = crate::worktree::clone_record::CloneRecord::parse_state(
        std::str::from_utf8(&target_clone)?,
    )
    .ok_or("invalid target clone")?;
    if !target_state.linked
        || target_state.base != Some(target_oid)
        || !super::divergence::supported_repair_index_bytes(&target_index)
    {
        return Err(invalid("invalid prepared target state").into());
    }
    let prepared_bytes =
        read_v2_file(&marker, "prepared.json", CLONE_LIMIT, false)?.ok_or("missing preparation")?;
    validate_distinct_keys(&prepared_bytes)?;
    let prepared: Value = serde_json::from_slice(&prepared_bytes)?;
    let expected = json!({
        "version": 2,
        "operation_id": operation,
        "target": target,
        "snapshot_oid": Oid::hash_object(git2::ObjectType::Blob, &snapshot_bytes)?.to_string(),
        "target_index_oid": Oid::hash_object(git2::ObjectType::Blob, &target_index)?.to_string(),
        "target_clone_oid": Oid::hash_object(git2::ObjectType::Blob, &target_clone)?.to_string(),
    });
    if prepared != expected {
        return Err(invalid("prepared recovery state changed").into());
    }
    let steps = repair_v2_steps();
    let allowed = [
        "snapshot.json",
        "target-index",
        "target-clone.json",
        "prepared.json",
        "generated-index",
    ];
    let dir_path = format!("/proc/self/fd/{}", marker.as_raw_fd());
    for entry in std::fs::read_dir(dir_path)? {
        let name = entry?.file_name();
        if !allowed.iter().any(|allowed| name == *allowed)
            && !steps.iter().any(|(_, step)| name == *step)
        {
            return Err(invalid("unknown recovery artifact").into());
        }
    }
    let mut count = 0usize;
    let mut gap = false;
    for (_, name) in steps {
        match read_v2_file(&marker, name, CLONE_LIMIT, true)? {
            None => gap = true,
            Some(bytes) => {
                if gap {
                    return Err(invalid("recovery stages are out of order").into());
                }
                validate_distinct_keys(&bytes)?;
                let record: Value = serde_json::from_slice(&bytes)?;
                if record != json!({"version": 2, "operation_id": operation, "stage": name}) {
                    return Err(invalid("invalid recovery stage").into());
                }
                count += 1;
            }
        }
    }
    check_directory(&private, V2_DIR, &marker)?;
    lock.verify(repo)?;
    Ok((marker, operation, count))
}

fn write_v2_file(dir: &File, name: &str, bytes: &[u8], limit: u64) -> io::Result<()> {
    if bytes.len() as u64 > limit {
        return Err(invalid("recovery file is oversized"));
    }
    let mut file = open_at(
        dir,
        name,
        libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
        0o600,
    )?;
    file.write_all(bytes)?;
    file.sync_all()?;
    // SAFETY: file is still the exclusively created descriptor.
    if unsafe { libc::fchmod(file.as_raw_fd(), 0o400) } != 0 {
        return Err(io::Error::last_os_error());
    }
    file.sync_all()?;
    let written = file.metadata()?;
    let linked = open_at(
        dir,
        name,
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    if written.nlink() != 1
        || !same_file(&written, &linked.metadata()?)
        || read_file(dir, name, limit, false)?.as_deref() != Some(bytes)
    {
        return Err(invalid("recovery file changed"));
    }
    dir.sync_all()
}

fn verify_v2_snapshot(
    repo: &Repository,
    lock: &RepairOperationLock,
) -> Result<(File, Value), Box<dyn std::error::Error>> {
    if lock.operation != libc::LOCK_EX {
        return Err(invalid("exclusive repair lock is required").into());
    }
    lock.verify(repo)?;
    let root = root(repo)?;
    ensure_absent(&root, "commondir")?;
    ensure_absent(&root, "index.lock")?;
    let private = private_dir(&root, false)?;
    ensure_absent(&private, JOURNAL)?;
    let marker = open_at(
        &private,
        V2_DIR,
        libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
        0,
    )?;
    let marker_meta = marker.metadata()?;
    // SAFETY: geteuid has no arguments or side effects.
    if marker_meta.uid() != unsafe { libc::geteuid() } || marker_meta.mode() & 0o7777 != 0o700 {
        return Err(invalid("recovery directory is unsafe").into());
    }
    let snapshot = open_at(
        &marker,
        "snapshot.json",
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    let meta = snapshot.metadata()?;
    // SAFETY: geteuid has no arguments or side effects.
    if meta.uid() != unsafe { libc::geteuid() } || meta.mode() & 0o7777 != 0o400 {
        return Err(invalid("recovery snapshot is unsafe").into());
    }
    let bytes = read_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?
        .ok_or("missing recovery snapshot")?;
    let value = parse_v2_snapshot(&bytes)?;
    let backup = value["backup_ref"].as_str().ok_or("invalid backup ref")?;
    let (branch, head) = current_refs(repo, backup)?;
    if value["branch"].as_str() != Some(branch.as_str())
        || value["original_head"].as_str() != Some(head.to_string().as_str())
    {
        return Err(invalid("branch changed since recovery snapshot").into());
    }
    let target = value["target"].as_str().ok_or("invalid target")?;
    if target.len() != 40 {
        return Err(invalid("invalid target").into());
    }
    repo.find_commit(Oid::from_str(target)?)?;
    let index: Vec<u8> = serde_json::from_value(value["index"].clone())?;
    let clone: Option<Vec<u8>> = serde_json::from_value(value["clone"].clone())?;
    if index.len() as u64 > INDEX_LIMIT
        || !super::divergence::supported_repair_index_bytes(&index)
        || clone
            .as_ref()
            .is_some_and(|bytes| bytes.len() as u64 > CLONE_LIMIT)
        || read_file(&root, "index", INDEX_LIMIT, false)? != Some(index)
        || read_file(&private, "clone.json", CLONE_LIMIT, true)? != clone
    {
        return Err(invalid("repository changed since recovery snapshot").into());
    }
    if let Some(bytes) = &clone {
        validate_clone(bytes)?;
    }
    let git_meta = root.metadata()?;
    let workdir_meta = std::fs::metadata(repo.workdir().ok_or("bare repository")?)?;
    if !workdir_meta.is_dir()
        || value["git_dir_dev"].as_u64() != Some(git_meta.dev())
        || value["git_dir_ino"].as_u64() != Some(git_meta.ino())
        || value["workdir_dev"].as_u64() != Some(workdir_meta.dev())
        || value["workdir_ino"].as_u64() != Some(workdir_meta.ino())
    {
        return Err(invalid("repository identity changed").into());
    }
    let reopened = open_at(
        &marker,
        "snapshot.json",
        libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
        0,
    )?;
    if !same_file(&meta, &reopened.metadata()?) {
        return Err(invalid("recovery snapshot changed").into());
    }
    check_directory(&private, V2_DIR, &marker)?;
    lock.verify(repo)?;
    Ok((marker, value))
}

pub(super) fn ensure_absent(dir: &File, name: &str) -> io::Result<()> {
    let name = c_name(name);
    let mut stat = std::mem::MaybeUninit::<libc::stat>::uninit();
    // SAFETY: stat points to writable memory and name is NUL terminated.
    let rc = unsafe {
        libc::fstatat(
            dir.as_raw_fd(),
            name.as_ptr(),
            stat.as_mut_ptr(),
            libc::AT_SYMLINK_NOFOLLOW,
        )
    };
    if rc == 0 {
        Err(invalid(
            "an existing recovery or Git lock artifact blocks the operation",
        ))
    } else {
        let err = io::Error::last_os_error();
        if err.kind() == io::ErrorKind::NotFound {
            Ok(())
        } else {
            Err(err)
        }
    }
}

fn validate_clone(bytes: &[u8]) -> io::Result<()> {
    let bad_clone = || invalid("private clone state has an unsupported or malformed schema");
    let text = std::str::from_utf8(bytes).map_err(|_| bad_clone())?;
    let value: Value = serde_json::from_str(text).map_err(|_| bad_clone())?;
    let state =
        crate::worktree::clone_record::CloneRecord::parse_state(text).ok_or_else(bad_clone)?;
    let canonical: Value = serde_json::from_str(&state.body()).map_err(|_| bad_clone())?;
    if value != canonical {
        return Err(bad_clone());
    }

    validate_distinct_keys(bytes).map_err(|_| bad_clone())
}

// Both supported schemas have distinct keys across all their objects.
// The caller must parse the JSON before scanning it.
pub(super) fn validate_distinct_keys(bytes: &[u8]) -> io::Result<()> {
    let mut keys = HashSet::new();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] != b'"' {
            pos += 1;
            continue;
        }
        let start = pos;
        pos += 1;
        while pos < bytes.len() {
            match bytes[pos] {
                b'\\' => pos += 2,
                b'"' => {
                    pos += 1;
                    break;
                }
                _ => pos += 1,
            }
        }
        let end = pos;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if bytes.get(pos) == Some(&b':') {
            let key: String = serde_json::from_slice(&bytes[start..end])
                .map_err(|_| invalid("invalid JSON key"))?;
            if !keys.insert(key) {
                return Err(invalid("duplicate JSON key"));
            }
        }
    }
    Ok(())
}

fn current_refs(repo: &Repository, backup: &str) -> Result<(String, Oid), String> {
    if !backup.starts_with("refs/git-manager/repair-backups/")
        || !git2::Reference::is_valid_name(backup)
    {
        return Err("invalid backup ref".into());
    }
    let head = repo.head().map_err(|err| err.to_string())?;
    let branch = head.name().ok_or("non-UTF8 branch name")?;
    if repo.head_detached().map_err(|err| err.to_string())? || !branch.starts_with("refs/heads/") {
        return Err("HEAD is not an attached branch".into());
    }
    let oid = head.target().ok_or("branch has no direct target")?;
    let reference = repo.find_reference(backup).map_err(|err| err.to_string())?;
    if reference.target() != Some(oid) {
        return Err("backup does not preserve HEAD".into());
    }
    Ok((branch.to_owned(), oid))
}

/// Preserve a snapshot; it must not be used as permission to mutate a repository.
pub(crate) fn create_repair_journal(
    repo: &Repository,
    target: Oid,
    backup: &str,
) -> Result<(), String> {
    let inner = || -> Result<(), Box<dyn std::error::Error>> {
        let root = root(repo)?;
        ensure_absent(&root, "commondir")?;
        ensure_absent(&root, "index.lock")?;
        let private = private_dir(&root, true)?;
        ensure_absent(&private, JOURNAL)?;
        let (branch, head) = current_refs(repo, backup)?;
        repo.find_commit(head)?;
        repo.find_commit(target)?;
        let index = read_file(&root, "index", INDEX_LIMIT, false)?.ok_or("missing index")?;
        let clone = read_file(&private, "clone.json", CLONE_LIMIT, true)?;
        if let Some(bytes) = &clone {
            validate_clone(bytes)?;
        }
        let value = json!({
            "version": 1,
            "original_head": head.to_string(),
            "target": target.to_string(),
            "branch": branch,
            "backup_ref": backup,
            "index": index,
            "clone": clone,
        });
        let bytes = serde_json::to_vec(&value)?;
        check_directory(&root, PRIVATE, &private)?;
        ensure_absent(&root, "index.lock")?;
        let mut file = open_at(
            &private,
            JOURNAL,
            libc::O_WRONLY | libc::O_CREAT | libc::O_EXCL | libc::O_NOFOLLOW,
            0o600,
        )?;
        file.write_all(&bytes)?;
        file.sync_all()?;
        // SAFETY: fchmod acts on the still-open, exclusively created file.
        if unsafe { libc::fchmod(file.as_raw_fd(), 0o400) } != 0 {
            return Err(io::Error::last_os_error().into());
        }
        file.sync_all()?;
        let written = file.metadata()?;
        let linked = open_at(
            &private,
            JOURNAL,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        if !same_file(&written, &linked.metadata()?) || written.nlink() != 1 {
            return Err(invalid("journal file was replaced").into());
        }
        private.sync_all()?;
        root.sync_all()?;
        check_directory(&root, PRIVATE, &private)?;
        let now_root = root_for_recheck(repo)?;
        let before = root.metadata()?;
        let after = now_root.metadata()?;
        if before.dev() != after.dev() || before.ino() != after.ino() {
            return Err(invalid("git directory changed").into());
        }
        if inspect_repair_journal(repo)? != value {
            return Err(invalid("journal verification failed").into());
        }
        Ok(())
    };
    inner().map_err(|err| {
        format!("cannot safely create repair journal; any existing journal is retained: {err}")
    })
}

fn root_for_recheck(repo: &Repository) -> io::Result<File> {
    root(repo)
}

pub(super) struct RepairInspection {
    record: Value,
    original: Oid,
    target: Oid,
    current: Option<Oid>,
    branch_matches: bool,
    backup_matches: bool,
    index_matches: bool,
    clone_matches: bool,
    worktree: WorktreeObservation,
}

enum WorktreeObservation {
    Matches,
    Differs,
    Unavailable(String),
}

impl RepairInspection {
    pub(super) fn guidance(&self) -> String {
        let branch = if self.branch_matches {
            "branch and HEAD match"
        } else {
            "branch or HEAD changed"
        };
        let backup = if self.backup_matches {
            "backup ref points to the original tip"
        } else {
            "backup ref is missing or changed"
        };
        let index = if self.index_matches {
            "index matches"
        } else {
            "index changed"
        };
        let clone = if self.clone_matches {
            "private clone state matches"
        } else {
            "private clone state changed"
        };
        let current = self
            .current
            .map_or_else(|| "(unavailable)".to_string(), |oid| oid.to_string());
        let worktree = match &self.worktree {
            WorktreeObservation::Matches => "tracked worktree matches the index".to_string(),
            WorktreeObservation::Differs => {
                "tracked worktree differs from the index or contains unsupported files".to_string()
            }
            WorktreeObservation::Unavailable(reason) => {
                format!("tracked worktree could not be inspected: {reason}")
            }
        };
        format!(
            "At inspection (state may change): {branch}; {backup}; {index}; {clone}. \
             Recorded original tip {}; intended target {}; current HEAD {current}. \
             At inspection, {worktree}; untracked and unsaved work was not inspected. \
             This does not authorize removing the journal or changing the repository.",
            self.original, self.target
        )
    }

    fn matches_original(&self) -> bool {
        self.branch_matches && self.backup_matches && self.index_matches && self.clone_matches
    }
}

fn observed_refs(
    repo: &Repository,
    backup: &str,
) -> Result<(String, Option<Oid>, Option<Oid>), git2::Error> {
    let head = repo.head()?;
    let name = head.name().unwrap_or("").to_string();
    let head_oid = head.target();
    let backup_oid = match repo.find_reference(backup) {
        Ok(reference) => reference.target(),
        Err(err) if err.code() == git2::ErrorCode::NotFound => None,
        Err(err) => return Err(err),
    };
    Ok((name, head_oid, backup_oid))
}

fn observe_worktree(repo: &Repository) -> WorktreeObservation {
    match super::divergence::supported_repair_index(repo) {
        Ok(true) => match repo.index().and_then(|mut index| {
            index.read(true)?;
            super::divergence::tracked_worktree_matches(repo, &index)
        }) {
            Ok(true) => WorktreeObservation::Matches,
            Ok(false) => WorktreeObservation::Differs,
            Err(err) => WorktreeObservation::Unavailable(err.to_string()),
        },
        Ok(false) => WorktreeObservation::Unavailable("unsupported index".to_string()),
        Err(err) => WorktreeObservation::Unavailable(err.to_string()),
    }
}

/// Read-only observation of a v2 snapshot; never authorizes repair or deletion.
pub(super) fn inspect_repair_v2_state(repo: &Repository) -> Result<String, String> {
    let inner = || -> Result<String, Box<dyn std::error::Error>> {
        let lock = lock_existing_for_observation(repo)?;
        let root = &lock.root;
        let private = &lock.private;
        ensure_absent(root, "index.lock")?;
        ensure_absent(private, JOURNAL)?;
        let marker = open_at(
            private,
            V2_DIR,
            libc::O_RDONLY | libc::O_DIRECTORY | libc::O_NOFOLLOW,
            0,
        )?;
        let marker_meta = marker.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if marker_meta.uid() != unsafe { libc::geteuid() } || marker_meta.mode() & 0o7777 != 0o700 {
            return Err(invalid("recovery directory is unsafe").into());
        }
        let bytes = read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)?
            .ok_or("missing recovery snapshot")?;
        let value = parse_v2_snapshot(&bytes)?;
        let backup = value["backup_ref"]
            .as_str()
            .ok_or("invalid backup ref")?
            .to_owned();
        let branch = value["branch"].as_str().ok_or("invalid branch")?;
        let original = Oid::from_str(value["original_head"].as_str().ok_or("invalid HEAD")?)?;
        let target = Oid::from_str(value["target"].as_str().ok_or("invalid target")?)?;
        let git_meta = root.metadata()?;
        let workdir_meta = std::fs::metadata(repo.workdir().ok_or("bare repository")?)?;
        if !workdir_meta.is_dir()
            || value["git_dir_dev"].as_u64() != Some(git_meta.dev())
            || value["git_dir_ino"].as_u64() != Some(git_meta.ino())
            || value["workdir_dev"].as_u64() != Some(workdir_meta.dev())
            || value["workdir_ino"].as_u64() != Some(workdir_meta.ino())
        {
            return Err(invalid("repository identity changed").into());
        }
        let observed = observed_refs(repo, &backup)?;
        let index: Vec<u8> = serde_json::from_value(value["index"].clone())?;
        let clone: Option<Vec<u8>> = serde_json::from_value(value["clone"].clone())?;
        let actual_index = read_file(root, "index", INDEX_LIMIT, false)?;
        let actual_clone = read_file(private, "clone.json", CLONE_LIMIT, true)?;
        let worktree = observe_worktree(repo);
        if read_file(root, "index", INDEX_LIMIT, false)? != actual_index
            || read_file(private, "clone.json", CLONE_LIMIT, true)? != actual_clone
            || read_v2_file(&marker, "snapshot.json", JOURNAL_LIMIT, false)? != Some(bytes)
            || observed_refs(repo, &backup)? != observed
        {
            return Err(invalid("repository changed during inspection").into());
        }
        ensure_absent(root, "index.lock")?;
        check_directory(private, V2_DIR, &marker)?;
        lock.verify(repo)?;
        let inspection = RepairInspection {
            branch_matches: observed.0 == branch && observed.1 == Some(original),
            backup_matches: observed.2 == Some(original),
            original,
            target,
            current: observed.1,
            index_matches: actual_index.as_ref() == Some(&index),
            clone_matches: actual_clone == clone,
            worktree,
            record: value,
        };
        Ok(format!(
            "Compared with the saved original. Backup ref: {backup}. {}",
            inspection.guidance()
        ))
    };
    inner().map_err(|err| format!("cannot safely inspect recovery state; retain all data: {err}"))
}

/// Read-only, advisory comparison. It does not authorize repair or deletion.
pub(super) fn inspect_repair_state(repo: &Repository) -> Result<RepairInspection, String> {
    let inner = || -> Result<RepairInspection, Box<dyn std::error::Error>> {
        let root = root(repo)?;
        ensure_absent(&root, "commondir")?;
        ensure_absent(&root, "index.lock")?;
        let private = private_dir(&root, false)?;
        let journal = open_at(
            &private,
            JOURNAL,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        let metadata = journal.metadata()?;
        // SAFETY: geteuid has no arguments or side effects.
        if metadata.uid() != unsafe { libc::geteuid() } || metadata.mode() & 0o777 != 0o400 {
            return Err(invalid("journal permissions or owner changed").into());
        }
        let bytes = read_file(&private, JOURNAL, JOURNAL_LIMIT, false)?.ok_or("missing journal")?;
        let value: Value = serde_json::from_slice(&bytes)?;
        validate_distinct_keys(&bytes)?;
        let fields = value.as_object().ok_or("invalid journal")?;
        if fields.len() != 7
            || ![
                "version",
                "original_head",
                "target",
                "branch",
                "backup_ref",
                "index",
                "clone",
            ]
            .iter()
            .all(|key| fields.contains_key(*key))
        {
            return Err(invalid("unsupported journal schema").into());
        }
        if value["version"] != 1 {
            return Err(invalid("unsupported journal version").into());
        }
        let backup = value["backup_ref"].as_str().ok_or("invalid backup ref")?;
        if !backup.starts_with("refs/git-manager/repair-backups/")
            || !git2::Reference::is_valid_name(backup)
        {
            return Err(invalid("invalid backup ref").into());
        }
        let branch = value["branch"].as_str().ok_or("invalid branch")?;
        if !branch.starts_with("refs/heads/") || !git2::Reference::is_valid_name(branch) {
            return Err(invalid("invalid branch").into());
        }
        let original_head = value["original_head"].as_str().ok_or("invalid HEAD")?;
        if original_head.len() != 40 {
            return Err(invalid("invalid original HEAD").into());
        }
        let original = Oid::from_str(original_head)?;
        repo.find_commit(original)?;
        let observed = observed_refs(repo, backup)?;
        let target = value["target"].as_str().ok_or("invalid target")?;
        if target.len() != 40 {
            return Err(invalid("invalid target").into());
        }
        let target = Oid::from_str(target)?;
        repo.find_commit(target)?;
        let index: Vec<u8> = serde_json::from_value(value["index"].clone())?;
        let clone: Option<Vec<u8>> = serde_json::from_value(value["clone"].clone())?;
        if index.len() as u64 > INDEX_LIMIT
            || clone
                .as_ref()
                .is_some_and(|bytes| bytes.len() as u64 > CLONE_LIMIT)
        {
            return Err(invalid("oversized journal snapshot").into());
        }
        if let Some(bytes) = &clone {
            validate_clone(bytes)?;
        }
        let actual_index = read_file(&root, "index", INDEX_LIMIT, false)?;
        let index_matches = actual_index.as_ref() == Some(&index);
        let actual_clone = read_file(&private, "clone.json", CLONE_LIMIT, true)?;
        let clone_matches = actual_clone == clone;
        let worktree = observe_worktree(repo);
        if read_file(&root, "index", INDEX_LIMIT, false)? != actual_index
            || read_file(&private, "clone.json", CLONE_LIMIT, true)? != actual_clone
        {
            return Err(invalid("index or clone state changed during inspection").into());
        }
        check_directory(&root, PRIVATE, &private)?;
        ensure_absent(&root, "index.lock")?;
        if read_file(&private, JOURNAL, JOURNAL_LIMIT, false)? != Some(bytes) {
            return Err(invalid("journal changed during inspection").into());
        }
        let current = open_at(
            &private,
            JOURNAL,
            libc::O_RDONLY | libc::O_NOFOLLOW | libc::O_NONBLOCK,
            0,
        )?;
        if !same_file(&metadata, &current.metadata()?) {
            return Err(invalid("journal was replaced during inspection").into());
        }
        if observed_refs(repo, backup)? != observed {
            return Err(invalid("references changed during inspection").into());
        }
        Ok(RepairInspection {
            branch_matches: observed.0 == branch && observed.1 == Some(original),
            backup_matches: observed.2 == Some(original),
            original,
            target,
            current: observed.1,
            index_matches,
            clone_matches,
            worktree,
            record: value,
        })
    };
    inner().map_err(|err| format!("cannot safely inspect repair journal; retain all data: {err}"))
}

/// Compare against the original snapshot; success never authorizes mutation.
pub(crate) fn inspect_repair_journal(repo: &Repository) -> Result<Value, String> {
    let inspection = inspect_repair_state(repo)?;
    if !inspection.matches_original() {
        return Err("cannot safely inspect repair journal; recorded state changed".into());
    }
    Ok(inspection.record)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::os::unix::fs::{symlink, PermissionsExt};
    use tempfile::{Builder, TempDir};

    const VALID_CLONE: &[u8] = br#"{
        "version": 1,
        "source": {"host":"github.com","owner":"example","name":"repo","url":"https://github.com/example/repo"},
        "about": "quoted \"token\": value",
        "stars": null
    }"#;

    struct Fixture {
        _dir: TempDir,
        repo: Repository,
        head: Oid,
        backup: String,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = Builder::new()
                .prefix(".repair-test-")
                .tempdir_in(std::env::current_dir().unwrap())
                .unwrap();
            let repo = Repository::init(dir.path()).unwrap();
            fs::write(dir.path().join("file"), b"original\n").unwrap();
            let mut index = repo.index().unwrap();
            index.add_path(std::path::Path::new("file")).unwrap();
            index.write().unwrap();
            let tree_id = index.write_tree().unwrap();
            let tree = repo.find_tree(tree_id).unwrap();
            let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
            let head = repo
                .commit(Some("HEAD"), &sig, &sig, "initial", &tree, &[])
                .unwrap();
            drop(tree);
            let backup = format!("refs/git-manager/repair-backups/{head}-1");
            repo.reference(&backup, head, false, "test backup").unwrap();
            Self {
                _dir: dir,
                repo,
                head,
                backup,
            }
        }

        fn journal(&self) -> std::path::PathBuf {
            self.repo.path().join("git-manager/repair-journal.json")
        }
    }

    fn private_directory(path: &std::path::Path) {
        fs::create_dir(path).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o700)).unwrap();
    }

    fn add_stash_fixture_file(f: &Fixture, name: &str) {
        let path = f._dir.path().join(name);
        fs::write(&path, b"before\n").unwrap();
        let mut index = f.repo.index().unwrap();
        index.add_path(std::path::Path::new(name)).unwrap();
        index.write().unwrap();
        let tree_id = index.write_tree().unwrap();
        let tree = f.repo.find_tree(tree_id).unwrap();
        let parent = f.repo.head().unwrap().peel_to_commit().unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        f.repo
            .commit(
                Some("HEAD"),
                &sig,
                &sig,
                "add stash fixture",
                &tree,
                &[&parent],
            )
            .unwrap();
    }

    fn set_test_identity(f: &Fixture) {
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config
            .set_str("user.email", "test@example.invalid")
            .unwrap();
        drop(config);
    }

    fn create_test_stash(f: &Fixture) {
        set_test_identity(f);
        fs::write(f._dir.path().join("file"), b"stashed\n").unwrap();
        super::super::status::stage_path(f._dir.path(), std::path::Path::new("file")).unwrap();
        let mut repo = Repository::open(f._dir.path()).unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        repo.stash_save(&sig, "saved", None).unwrap();
    }

    fn add_test_conflict(f: &Fixture, include_theirs: bool) {
        let base = f.repo.blob(b"base\n").unwrap();
        let ours = f.repo.blob(b"ours\n").unwrap();
        let theirs = f.repo.blob(b"theirs\n").unwrap();
        let entry = |id, stage: u16| git2::IndexEntry {
            ctime: git2::IndexTime::new(0, 0),
            mtime: git2::IndexTime::new(0, 0),
            dev: 0,
            ino: 0,
            mode: 0o100644,
            uid: 0,
            gid: 0,
            file_size: 0,
            id,
            flags: stage << 12,
            flags_extended: 0,
            path: b"file".to_vec(),
        };
        let mut index = f.repo.index().unwrap();
        index.add(&entry(base, 1)).unwrap();
        index.add(&entry(ours, 2)).unwrap();
        if include_theirs {
            index.add(&entry(theirs, 3)).unwrap();
        }
        index.write().unwrap();
    }

    fn stash_count(f: &Fixture) -> usize {
        super::super::stash::list_stashes(f._dir.path())
            .unwrap()
            .len()
    }

    #[test]
    fn repair_v2_reinspects_original_under_git_locks() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let mut clone = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(f.repo.path().join("git-manager/clone.json"), clone.body()).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let target_index = generate_repair_v2_target_index(&f.repo, &lock).unwrap();
        clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &target_index, &clone).unwrap();
        let branch = f.repo.head().unwrap().name().unwrap().to_owned();
        with_recovery_git_locks(&f.repo, &lock, &branch, &f.backup, |guards| {
            assert_eq!(
                inspect_repair_v2_recovery_locked(&f.repo, &lock, guards),
                Ok(RepairV2RecoveryState::Original),
                "original state must be verified while Git locks are held"
            );
            Ok(())
        })
        .unwrap();
        let index_lock = f.repo.path().join("index.lock");
        let result = with_recovery_git_locks(&f.repo, &lock, &branch, &f.backup, |guards| {
            fs::rename(&index_lock, f.repo.path().join("displaced-index.lock")).unwrap();
            fs::write(&index_lock, b"other process").unwrap();
            assert!(inspect_repair_v2_recovery_locked(&f.repo, &lock, guards).is_err());
            Ok(())
        });
        assert!(result.is_err(), "replaced lock must report uncertainty");
        assert_eq!(fs::read(index_lock).unwrap(), b"other process");
    }

    #[test]
    fn repair_v2_recovery_locks_exclude_git_writers() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let branch = f.repo.head().unwrap().name().unwrap().to_owned();
        fs::write(f._dir.path().join("file"), b"new staged content\n").unwrap();
        let run = |args: &[&str]| {
            std::process::Command::new("git")
                .current_dir(f._dir.path())
                .args(args)
                .output()
                .unwrap()
                .status
                .success()
        };
        with_recovery_git_locks(&f.repo, &lock, &branch, &f.backup, |_| {
            assert!(
                !run(&["update-ref", &branch, &f.head.to_string()]),
                "branch updates must be excluded while recovery locks are held"
            );
            assert!(
                !run(&["symbolic-ref", "HEAD", &branch]),
                "HEAD must be locked"
            );
            assert!(
                !run(&["update-ref", &f.backup, &f.head.to_string()]),
                "backup must be locked"
            );
            assert!(
                !run(&["update-index", "--add", "--", "file"]),
                "index must be locked"
            );
            assert!(!run(&["pack-refs", "--all"]), "packed refs must be locked");
            Ok(())
        })
        .unwrap();
        assert!(run(&["update-index", "--add", "--", "file"]));
        let existing = f.repo.path().join("index.lock");
        fs::write(&existing, b"other process").unwrap();
        assert!(
            with_recovery_git_locks(&f.repo, &lock, &branch, &f.backup, |_| Ok(())).is_err(),
            "existing Git lock must block recovery"
        );
        assert_eq!(fs::read(existing).unwrap(), b"other process");
        fs::remove_file(f.repo.path().join("index.lock")).unwrap();
        let packed = f.repo.path().join("packed-refs.lock");
        fs::write(&packed, b"other process").unwrap();
        assert!(with_recovery_git_locks(&f.repo, &lock, &branch, &f.backup, |_| Ok(())).is_err());
        assert_eq!(fs::read(packed).unwrap(), b"other process");
        assert!(!f.repo.path().join("index.lock").exists());
        assert!(!f.repo.path().join("HEAD.lock").exists());
    }

    #[test]
    fn repair_operation_lock_excludes_other_processes() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).expect("lock");
        let path = f.repo.path().join("git-manager").join(OPERATION_LOCK);
        let attempt = || {
            std::process::Command::new("flock")
                .args(["-n"])
                .arg(&path)
                .arg("true")
                .status()
                .expect("flock")
        };
        assert!(
            !attempt().success(),
            "another process acquired the held lock"
        );
        drop(lock);
        assert!(attempt().success(), "lock was not released");
        assert!(path.is_file(), "stable lock file must remain");
    }

    #[test]
    fn repair_operation_lock_allows_shared_writers_but_excludes_repair() {
        let f = Fixture::new();
        let first = lock_repository_write(&f.repo).expect("first writer");
        let second = lock_repository_write(&f.repo);
        assert!(second.is_ok(), "a second writer must share the lock");
        let second = second.unwrap();
        assert!(lock_repair_operation(&f.repo).is_err());
        drop(first);
        assert!(lock_repair_operation(&f.repo).is_err());
        drop(second);
        let repair = lock_repair_operation(&f.repo).expect("repair lock");
        assert!(lock_repository_write(&f.repo).is_err());
        drop(repair);
        assert!(lock_repository_write(&f.repo).is_ok());
    }

    #[test]
    fn repair_lock_blocks_worktree_editor_write() {
        let f = Fixture::new();
        let repair = lock_repair_operation(&f.repo).expect("repair lock");
        let path = std::path::Path::new("file");
        let saved = fs::read(f._dir.path().join(path)).unwrap();
        assert!(
            crate::worktree::workdir::write_file(f._dir.path(), path, "changed\n").is_err(),
            "editor save must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join(path)).unwrap(), saved);
        drop(repair);
        crate::worktree::workdir::write_file(f._dir.path(), path, "changed\n")
            .expect("save after release");
        assert_eq!(fs::read(f._dir.path().join(path)).unwrap(), b"changed\n");
    }

    fn assert_repair_lock_blocks_fetch(observed: bool) {
        let f = Fixture::new();
        let remote_path = f._dir.path().join("remote.git");
        Repository::init_bare(&remote_path).unwrap();
        f.repo
            .remote("origin", remote_path.to_str().unwrap())
            .unwrap();
        let branch = f.repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = f.repo.config().unwrap();
        config
            .set_str(&format!("branch.{branch}.remote"), "origin")
            .unwrap();
        config
            .set_str(&format!("branch.{branch}.merge"), "refs/heads/main")
            .unwrap();
        drop(config);
        let repair = lock_repair_operation(&f.repo).unwrap();
        let fetch = || {
            if observed {
                super::super::remote::fetch_for_pull(f._dir.path(), "origin", None).map(|_| ())
            } else {
                super::super::remote::fetch_remote(f._dir.path(), "origin", None)
            }
        };
        assert!(
            fetch().is_err(),
            "fetch must refuse while repair holds the lock"
        );
        assert!(
            !f.repo.path().join("FETCH_HEAD").exists(),
            "fetch changed FETCH_HEAD"
        );
        drop(repair);
        assert!(
            fetch().is_ok(),
            "fetch must resume after repair releases the lock"
        );
    }

    #[test]
    fn repair_journal_blocks_worktree_editor_write() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let path = std::path::Path::new("file");
        let saved = fs::read(f._dir.path().join(path)).unwrap();
        assert!(
            crate::worktree::workdir::write_file(f._dir.path(), path, "changed\n").is_err(),
            "editor save must refuse while a repair journal exists"
        );
        assert_eq!(fs::read(f._dir.path().join(path)).unwrap(), saved);
    }

    #[test]
    fn repair_lock_blocks_stage_path() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"staged\n").unwrap();
        let index_path = f.repo.path().join("index");
        let before_index = fs::read(&index_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::status::stage_path(f._dir.path(), file).is_err(),
            "staging must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&index_path).unwrap(), before_index);
        drop(repair);
        super::super::status::stage_path(f._dir.path(), file).expect("stage after release");
    }

    #[test]
    fn repair_lock_blocks_unstage_path() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"staged\n").unwrap();
        super::super::status::stage_path(f._dir.path(), file).unwrap();
        let index_path = f.repo.path().join("index");
        let before_index = fs::read(&index_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::status::unstage_path(f._dir.path(), file).is_err(),
            "unstage must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&index_path).unwrap(), before_index);
        drop(repair);
        super::super::status::unstage_path(f._dir.path(), file).expect("unstage after release");
    }

    #[test]
    fn repair_lock_blocks_unstage_staged() {
        let f = Fixture::new();
        fs::write(f._dir.path().join("file"), b"staged\n").unwrap();
        super::super::status::stage_path(f._dir.path(), std::path::Path::new("file")).unwrap();
        let index_path = f.repo.path().join("index");
        let before_index = fs::read(&index_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::status::unstage_staged(f._dir.path()).is_err(),
            "unstage-all must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&index_path).unwrap(), before_index);
        drop(repair);
        super::super::status::unstage_staged(f._dir.path()).expect("unstage after release");
    }

    #[test]
    fn repair_lock_blocks_commit_index() {
        let f = Fixture::new();
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config
            .set_str("user.email", "test@example.invalid")
            .unwrap();
        drop(config);
        fs::write(f._dir.path().join("file"), b"staged\n").unwrap();
        super::super::status::stage_path(f._dir.path(), std::path::Path::new("file")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::commit::commit_index(f._dir.path(), "change").is_err(),
            "commit must refuse while repair holds the lock"
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        drop(repair);
        super::super::commit::commit_index(f._dir.path(), "change").expect("commit after release");
        assert_ne!(f.repo.head().unwrap().target(), Some(f.head));
    }

    #[test]
    fn repair_lock_blocks_commit_workdir_file() {
        let f = Fixture::new();
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config
            .set_str("user.email", "test@example.invalid")
            .unwrap();
        drop(config);
        fs::write(f._dir.path().join("file"), b"committed\n").unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::commit::commit_workdir_file(
                f._dir.path(),
                std::path::Path::new("file"),
                "change"
            )
            .is_err(),
            "worktree-file commit must refuse while repair holds the lock"
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        drop(repair);
        super::super::commit::commit_workdir_file(
            f._dir.path(),
            std::path::Path::new("file"),
            "change",
        )
        .expect("commit after release");
        assert_ne!(f.repo.head().unwrap().target(), Some(f.head));
    }

    #[test]
    fn repair_lock_blocks_stage_hunk() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"changed\n").unwrap();
        let index_path = f.repo.path().join("index");
        let before_index = fs::read(&index_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::hunk::stage_hunk(f._dir.path(), file, 0).is_err(),
            "stage hunk must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&index_path).unwrap(), before_index);
        drop(repair);
        super::super::hunk::stage_hunk(f._dir.path(), file, 0).expect("stage after release");
    }

    #[test]
    fn repair_lock_blocks_unstage_hunk() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"changed\n").unwrap();
        super::super::status::stage_path(f._dir.path(), file).unwrap();
        let index_path = f.repo.path().join("index");
        let before_index = fs::read(&index_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::hunk::unstage_hunk(f._dir.path(), file, 0).is_err(),
            "unstage hunk must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&index_path).unwrap(), before_index);
        drop(repair);
        super::super::hunk::unstage_hunk(f._dir.path(), file, 0).expect("unstage after release");
    }

    #[test]
    fn repair_lock_blocks_discard_hunk() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"changed\n").unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::hunk::discard_hunk(f._dir.path(), file, 0).is_err(),
            "discard hunk must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join(file)).unwrap(), b"changed\n");
        drop(repair);
        super::super::hunk::discard_hunk(f._dir.path(), file, 0).expect("discard after release");
        assert_eq!(fs::read(f._dir.path().join(file)).unwrap(), b"original\n");
    }

    #[test]
    fn repair_lock_blocks_discard_unstaged() {
        let f = Fixture::new();
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"changed\n").unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::discard::discard_unstaged(f._dir.path(), file).is_err(),
            "discard must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join(file)).unwrap(), b"changed\n");
        drop(repair);
        super::super::discard::discard_unstaged(f._dir.path(), file)
            .expect("discard after release");
        assert_eq!(fs::read(f._dir.path().join(file)).unwrap(), b"original\n");
    }

    #[test]
    fn repair_lock_blocks_discard_unstaged_all() {
        let f = Fixture::new();
        fs::write(f._dir.path().join("file"), b"changed\n").unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::discard::discard_unstaged_all(f._dir.path()).is_err(),
            "discard all must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"changed\n");
        drop(repair);
        super::super::discard::discard_unstaged_all(f._dir.path())
            .expect("discard all after release");
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
    }

    #[test]
    fn repair_lock_blocks_stash_save_path() {
        let f = Fixture::new();
        set_test_identity(&f);
        let file = std::path::Path::new("file");
        fs::write(f._dir.path().join(file), b"changed\n").unwrap();
        super::super::status::stage_path(f._dir.path(), file).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_save_path(f._dir.path(), file, "save").is_err(),
            "single-path stash must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join(file)).unwrap(), b"changed\n");
        drop(repair);
        super::super::stash::stash_save_path(f._dir.path(), file, "save")
            .expect("stash after release");
        assert_eq!(stash_count(&f), 1);
    }

    #[test]
    fn repair_lock_blocks_stash_save_paths() {
        let f = Fixture::new();
        set_test_identity(&f);
        add_stash_fixture_file(&f, "other");
        let paths = [std::path::Path::new("file"), std::path::Path::new("other")];
        fs::write(f._dir.path().join("file"), b"changed\n").unwrap();
        fs::write(f._dir.path().join("other"), b"changed\n").unwrap();
        super::super::status::stage_path(f._dir.path(), paths[0]).unwrap();
        super::super::status::stage_path(f._dir.path(), paths[1]).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_save_paths(f._dir.path(), &paths, "save").is_err(),
            "multi-path stash must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"changed\n");
        assert_eq!(fs::read(f._dir.path().join("other")).unwrap(), b"changed\n");
        drop(repair);
        super::super::stash::stash_save_paths(f._dir.path(), &paths, "save")
            .expect("stash after release");
        assert_eq!(stash_count(&f), 1);
    }

    #[test]
    fn repair_lock_blocks_stash_save_staged() {
        let f = Fixture::new();
        let mut config = f.repo.config().unwrap();
        config.set_str("user.name", "test").unwrap();
        config
            .set_str("user.email", "test@example.invalid")
            .unwrap();
        drop(config);
        fs::write(f._dir.path().join("file"), b"staged\n").unwrap();
        super::super::status::stage_path(f._dir.path(), std::path::Path::new("file")).unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_save(f._dir.path(), "save").is_err(),
            "staged stash must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
        drop(repair);
        super::super::stash::stash_save(f._dir.path(), "save").expect("stash after release");
        assert_eq!(stash_count(&f), 1);
    }

    #[test]
    fn repair_lock_blocks_stash_pop_resolved() {
        let f = Fixture::new();
        create_test_stash(&f);
        let resolutions = std::collections::HashMap::from([(
            "file".to_string(),
            super::super::stash::KeepSide::Stashed,
        )]);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_pop_resolved(f._dir.path(), 0, &resolutions).is_err(),
            "resolved stash pop must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
        drop(repair);
        super::super::stash::stash_pop_resolved(f._dir.path(), 0, &resolutions)
            .expect("pop after release");
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"stashed\n");
    }

    #[test]
    fn repair_lock_blocks_unstash_path() {
        let f = Fixture::new();
        create_test_stash(&f);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::unstash_path(
                f._dir.path(),
                0,
                "file",
                super::super::stash::KeepSide::Stashed
            )
            .is_err(),
            "path unstash must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
        drop(repair);
        super::super::stash::unstash_path(
            f._dir.path(),
            0,
            "file",
            super::super::stash::KeepSide::Stashed,
        )
        .expect("unstash after release");
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"stashed\n");
    }

    #[test]
    fn repair_lock_blocks_stash_drop_path() {
        let f = Fixture::new();
        create_test_stash(&f);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_drop_path(f._dir.path(), 0, "file").is_err(),
            "stash path drop must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        drop(repair);
        super::super::stash::stash_drop_path(f._dir.path(), 0, "file")
            .expect("drop path after release");
        assert_eq!(stash_count(&f), 0);
    }

    #[test]
    fn repair_lock_blocks_stash_pop() {
        let f = Fixture::new();
        create_test_stash(&f);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_pop(f._dir.path(), 0).is_err(),
            "stash pop must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
        drop(repair);
        super::super::stash::stash_pop(f._dir.path(), 0).expect("pop after release");
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"stashed\n");
    }

    #[test]
    fn repair_lock_blocks_stash_drop() {
        let f = Fixture::new();
        create_test_stash(&f);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::stash_drop(f._dir.path(), 0).is_err(),
            "stash drop must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        drop(repair);
        super::super::stash::stash_drop(f._dir.path(), 0).expect("drop after release");
        assert_eq!(stash_count(&f), 0);
    }

    #[test]
    fn repair_lock_blocks_unstash_all() {
        let f = Fixture::new();
        create_test_stash(&f);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::stash::unstash_all(
                f._dir.path(),
                super::super::stash::StashKeepAll::Stashed
            )
            .is_err(),
            "unstash all must refuse while repair holds the lock"
        );
        assert_eq!(stash_count(&f), 1);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
        drop(repair);
        super::super::stash::unstash_all(f._dir.path(), super::super::stash::StashKeepAll::Stashed)
            .expect("unstash all after release");
        assert_eq!(stash_count(&f), 0);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"stashed\n");
    }

    #[test]
    fn repair_lock_blocks_restore_path_from_commit() {
        let f = Fixture::new();
        fs::write(f._dir.path().join("file"), b"newer\n").unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::file_restore::restore_path_from_commit(
                f._dir.path(),
                std::path::Path::new("file"),
                &f.head.to_string()
            )
            .is_err(),
            "file restore must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"newer\n");
        drop(repair);
        super::super::file_restore::restore_path_from_commit(
            f._dir.path(),
            std::path::Path::new("file"),
            &f.head.to_string(),
        )
        .expect("restore after release");
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
    }

    #[test]
    fn repair_lock_blocks_restore_branch_to_commit() {
        let f = Fixture::new();
        add_stash_fixture_file(&f, "added");
        let branch = f.repo.head().unwrap().shorthand().unwrap().to_string();
        let current = f.repo.head().unwrap().target().unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::restore::restore_branch_to_commit(
                f._dir.path(),
                &branch,
                &f.head.to_string()
            )
            .is_err(),
            "branch restore must refuse while repair holds the lock"
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(current));
        drop(repair);
        super::super::restore::restore_branch_to_commit(
            f._dir.path(),
            &branch,
            &f.head.to_string(),
        )
        .expect("restore after release");
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        assert!(!f._dir.path().join("added").exists());
    }

    #[test]
    fn repair_lock_blocks_write_resolution() {
        let f = Fixture::new();
        add_test_conflict(&f, true);
        let before = fs::read(f._dir.path().join("file")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::conflict::write_resolution(
                f._dir.path(),
                std::path::Path::new("file"),
                b"resolved\n"
            )
            .is_err(),
            "conflict resolution must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), before);
        assert!(f.repo.index().unwrap().has_conflicts());
        drop(repair);
        super::super::conflict::write_resolution(
            f._dir.path(),
            std::path::Path::new("file"),
            b"resolved\n",
        )
        .expect("resolve after release");
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"resolved\n");
        assert!(!Repository::open(f._dir.path())
            .unwrap()
            .index()
            .unwrap()
            .has_conflicts());
    }

    #[test]
    fn repair_lock_blocks_conflict_pick_absent_side() {
        let f = Fixture::new();
        add_test_conflict(&f, false);
        let before = fs::read(f._dir.path().join("file")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::conflict::write_conflict_pick(
                f._dir.path(),
                std::path::Path::new("file"),
                super::super::conflict::ConflictPick::Pull
            )
            .is_err(),
            "conflict pick must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), before);
        assert!(f.repo.index().unwrap().has_conflicts());
        drop(repair);
        super::super::conflict::write_conflict_pick(
            f._dir.path(),
            std::path::Path::new("file"),
            super::super::conflict::ConflictPick::Pull,
        )
        .expect("pick after release");
        assert!(!f._dir.path().join("file").exists());
        assert!(!Repository::open(f._dir.path())
            .unwrap()
            .index()
            .unwrap()
            .has_conflicts());
    }

    #[test]
    fn repair_lock_blocks_soft_undo() {
        let f = Fixture::new();
        add_stash_fixture_file(&f, "added");
        let current = f.repo.head().unwrap().target().unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::reset::soft_undo_last_commit(f._dir.path()).is_err(),
            "soft undo must refuse while repair holds the lock"
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(current));
        drop(repair);
        super::super::reset::soft_undo_last_commit(f._dir.path()).expect("undo after release");
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        assert!(f
            .repo
            .index()
            .unwrap()
            .get_path(std::path::Path::new("added"), 0)
            .is_some());
    }

    #[test]
    fn repair_lock_blocks_tracking_sync_apply_and_undo() {
        let f = Fixture::new();
        fs::write(f._dir.path().join("new"), b"new\n").unwrap();
        let before = fs::read(f.repo.path().join("index")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::status::apply_tracking_sync_checked(
                &f.repo,
                super::super::status::index_stamp(&f.repo),
                &[],
                &[std::path::PathBuf::from("new")]
            )
            .is_err(),
            "tracking sync apply must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), before);
        drop(repair);

        let outcome = super::super::status::apply_tracking_sync_checked(
            &f.repo,
            super::super::status::index_stamp(&f.repo),
            &[],
            &[std::path::PathBuf::from("new")],
        )
        .expect("apply after release");
        let applied = fs::read(f.repo.path().join("index")).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            super::super::status::undo_tracking_sync(&f.repo, &outcome.undo).is_err(),
            "tracking sync undo must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), applied);
        drop(repair);
        super::super::status::undo_tracking_sync(&f.repo, &outcome.undo)
            .expect("undo after release");
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_record_clone() {
        let f = Fixture::new();
        let record = crate::worktree::clone_record::CloneRecord {
            source: crate::github::GithubRepoRef {
                owner: "example".into(),
                name: "repo".into(),
            },
            about: None,
            stars: None,
        };
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::clone_record::record_clone(f._dir.path(), &record).is_err(),
            "clone recording must refuse while repair holds the lock"
        );
        assert!(
            !f.repo.path().join("git-manager/clone.json").exists(),
            "clone metadata changed while repair held the lock"
        );
        drop(repair);
        crate::worktree::clone_record::record_clone(f._dir.path(), &record)
            .expect("record after release");
        assert!(
            crate::worktree::clone_record::read_clone_state_checked(f._dir.path())
                .unwrap()
                .unwrap()
                .linked
        );
    }

    #[test]
    fn repair_lock_blocks_detach_and_restore_clone_source() {
        let f = Fixture::new();
        let record = crate::worktree::clone_record::CloneRecord {
            source: crate::github::GithubRepoRef {
                owner: "example".into(),
                name: "repo".into(),
            },
            about: None,
            stars: None,
        };
        crate::worktree::clone_record::record_clone(f._dir.path(), &record).unwrap();

        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::clone_record::detach_clone_source(f._dir.path()).is_err(),
            "detach must refuse while repair holds the lock"
        );
        assert!(
            crate::worktree::clone_record::read_clone_state_checked(f._dir.path())
                .unwrap()
                .unwrap()
                .linked,
            "clone link changed while repair held the lock"
        );
        drop(repair);
        crate::worktree::clone_record::detach_clone_source(f._dir.path())
            .expect("detach after release");

        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::clone_record::restore_clone_source(f._dir.path()).is_err(),
            "restore link must refuse while repair holds the lock"
        );
        assert!(
            !crate::worktree::clone_record::read_clone_state_checked(f._dir.path())
                .unwrap()
                .unwrap()
                .linked,
            "clone link changed while repair held the lock"
        );
        drop(repair);
        crate::worktree::clone_record::restore_clone_source(f._dir.path())
            .expect("restore link after release");
        assert!(
            crate::worktree::clone_record::read_clone_state_checked(f._dir.path())
                .unwrap()
                .unwrap()
                .linked
        );
    }

    #[test]
    fn repair_lock_blocks_archive_staging() {
        let f = Fixture::new();
        let projects = tempfile::tempdir().unwrap();
        let dest = projects.path().join("archive.zip");
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::pack::stage_archive(f._dir.path(), &dest).is_err(),
            "archive staging must refuse while repair holds the lock"
        );
        assert!(!dest.exists());
        drop(repair);
        let staged = crate::pack::stage_archive(f._dir.path(), &dest).expect("stage after release");
        staged.discard();
    }

    #[test]
    fn repair_lock_blocks_export_staging() {
        let f = Fixture::new();
        let projects = tempfile::tempdir().unwrap();
        let dest = projects.path().join("export.zip");
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::pack::stage_worktree_scope(
                f._dir.path(),
                &dest,
                crate::pack::PackScope::WithoutGit
            )
            .is_err(),
            "worktree export must refuse while repair holds the lock"
        );
        assert!(!dest.exists());
        drop(repair);
        let staged = crate::pack::stage_worktree_scope(
            f._dir.path(),
            &dest,
            crate::pack::PackScope::WithoutGit,
        )
        .expect("stage after release");
        staged.discard();
    }

    #[test]
    fn archive_write_holds_repair_lock_through_publish() {
        use std::cell::Cell;

        let f = Fixture::new();
        let projects = tempfile::tempdir().unwrap();
        let lock_was_held_at_publish = Cell::new(false);
        let archive = crate::library::archive_write::write_verified_archive_named_unless(
            f._dir.path(),
            projects.path(),
            "archive.zip",
            &|| {
                lock_was_held_at_publish.set(lock_repair_operation(&f.repo).is_err());
                false
            },
        )
        .unwrap()
        .expect("published");
        assert!(
            lock_was_held_at_publish.get(),
            "archive writer released the operation lock before publish"
        );
        assert!(archive.is_file());
    }

    #[test]
    fn repair_lock_blocks_worktree_trash() {
        use std::cell::Cell;

        let f = Fixture::new();
        let called = Cell::new(false);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::app::window::repo_delete::trash_worktree_with(f._dir.path(), |_| {
                called.set(true);
                Ok(())
            })
            .is_err(),
            "worktree trash must refuse while repair holds the lock"
        );
        assert!(!called.get(), "trash callback ran while repair was held");
        drop(repair);
        crate::app::window::repo_delete::trash_worktree_with(f._dir.path(), |_| {
            called.set(true);
            Ok(())
        })
        .expect("trash after release");
        assert!(called.get());
    }

    #[test]
    fn repair_lock_blocks_store_local_about() {
        let f = Fixture::new();
        let path = crate::worktree::data::local_about_path(f._dir.path());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"before\n").unwrap();
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::store_local_about(f._dir.path(), "after", false).is_err(),
            "About writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::data::store_local_about(f._dir.path(), "after", false).unwrap();
        assert_ne!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_store_pending_about() {
        let f = Fixture::new();
        crate::worktree::data::store_pending_about(f._dir.path(), "owner/repo", "before").unwrap();
        let path = crate::worktree::data::pending_about_path(f._dir.path());
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::store_pending_about(f._dir.path(), "owner/repo", "after")
                .is_err(),
            "pending About writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::data::store_pending_about(f._dir.path(), "owner/repo", "after").unwrap();
        assert_ne!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_clear_pending_about() {
        let f = Fixture::new();
        crate::worktree::data::store_pending_about(f._dir.path(), "owner/repo", "before").unwrap();
        let path = crate::worktree::data::pending_about_path(f._dir.path());
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::clear_pending_about(f._dir.path(), "owner/repo").is_err(),
            "pending About deletion must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::data::clear_pending_about(f._dir.path(), "owner/repo").unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn repair_lock_blocks_install_repo_icon() {
        const RED: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
        const BLUE: &[u8] = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(20,40,220)"/></svg>"#;
        let f = Fixture::new();
        crate::worktree::data::install_repo_icon(f._dir.path(), RED).unwrap();
        let path = crate::worktree::data::repo_icon_path(f._dir.path());
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::install_repo_icon(f._dir.path(), BLUE).is_err(),
            "icon writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::data::install_repo_icon(f._dir.path(), BLUE).unwrap();
        assert_ne!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_store_repo_icon_readme() {
        let f = Fixture::new();
        let path = crate::worktree::data::repo_icon_readme_path(f._dir.path());
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(&path, b"before\n").unwrap();
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::store_repo_icon_readme(f._dir.path(), "after\n").is_err(),
            "icon README writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::data::store_repo_icon_readme(f._dir.path(), "after\n").unwrap();
        assert_ne!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_ensure_repo_icon_readme() {
        let f = Fixture::new();
        let path = crate::worktree::data::repo_icon_readme_path(f._dir.path());
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::data::ensure_repo_icon_readme(f._dir.path(), "managed\n").is_err(),
            "icon README ensure must refuse while repair holds the lock"
        );
        assert!(!path.exists());
        drop(repair);
        crate::worktree::data::ensure_repo_icon_readme(f._dir.path(), "managed\n").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"managed\n");
    }

    #[test]
    fn repair_lock_blocks_store_pins() {
        let f = Fixture::new();
        crate::worktree::pins::store_pins(f._dir.path(), &["before.rs".to_string()]).unwrap();
        let path = crate::worktree::pins::pins_path(f._dir.path());
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::pins::store_pins(f._dir.path(), &["after.rs".to_string()]).is_err(),
            "worklist pin writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::pins::store_pins(f._dir.path(), &["after.rs".to_string()]).unwrap();
        assert_ne!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_store_undo() {
        let f = Fixture::new();
        crate::worktree::undo::store_undo(f._dir.path(), &std::collections::BTreeMap::new())
            .unwrap();
        let path = crate::worktree::undo::undo_path(f._dir.path());
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::undo::store_undo(f._dir.path(), &std::collections::BTreeMap::new())
                .is_err(),
            "worklist undo writes must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::undo::store_undo(f._dir.path(), &std::collections::BTreeMap::new())
            .unwrap();
        assert_eq!(fs::read(&path).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_ensure_local_git_identity() {
        let f = Fixture::new();
        let config_path = f.repo.path().join("config");
        let before = fs::read(&config_path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::git::ensure_local_git_identity(
                f._dir.path(),
                "Repair Test",
                "repair@example.invalid"
            )
            .is_err(),
            "local identity config must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&config_path).unwrap(), before);
        drop(repair);
        crate::git::ensure_local_git_identity(
            f._dir.path(),
            "Repair Test",
            "repair@example.invalid",
        )
        .unwrap();
    }

    #[test]
    fn repair_lock_blocks_remove_named_remotes() {
        let f = Fixture::new();
        f.repo
            .remote("origin", "https://example.test/old.git")
            .unwrap();
        let branch = f.repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = f.repo.config().unwrap();
        config
            .set_str(&format!("branch.{branch}.remote"), "origin")
            .unwrap();
        config
            .set_str(&format!("branch.{branch}.merge"), "refs/heads/main")
            .unwrap();
        drop(config);

        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::git::remove_named_remotes(f._dir.path(), &["origin"]).is_err(),
            "remote removal must refuse while repair holds the lock"
        );
        assert_eq!(
            f.repo.find_remote("origin").unwrap().url(),
            Some("https://example.test/old.git")
        );
        let config = f.repo.config().unwrap();
        assert_eq!(
            config
                .get_string(&format!("branch.{branch}.remote"))
                .unwrap(),
            "origin"
        );
        assert_eq!(
            config
                .get_string(&format!("branch.{branch}.merge"))
                .unwrap(),
            "refs/heads/main"
        );
        drop(repair);

        assert_eq!(
            crate::git::remove_named_remotes(f._dir.path(), &["origin"]).unwrap(),
            vec!["origin"]
        );
        assert!(f.repo.find_remote("origin").is_err());
    }

    #[test]
    fn repair_lock_blocks_set_origin_and_upstream() {
        let f = Fixture::new();
        f.repo
            .remote("origin", "https://example.test/old.git")
            .unwrap();
        let branch = f.repo.head().unwrap().shorthand().unwrap().to_string();
        let mut config = f.repo.config().unwrap();
        config
            .set_str(&format!("branch.{branch}.remote"), "origin")
            .unwrap();
        config
            .set_str(&format!("branch.{branch}.merge"), "refs/heads/main")
            .unwrap();
        drop(config);

        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::git::set_origin_and_upstream(f._dir.path(), "https://example.test/new.git")
                .is_err(),
            "origin and upstream writes must refuse while repair holds the lock"
        );
        assert_eq!(
            f.repo.find_remote("origin").unwrap().url(),
            Some("https://example.test/old.git")
        );
        assert_eq!(
            f.repo
                .config()
                .unwrap()
                .get_string(&format!("branch.{branch}.remote"))
                .unwrap(),
            "origin"
        );
        drop(repair);

        crate::git::set_origin_and_upstream(f._dir.path(), "https://example.test/new.git").unwrap();
        assert_eq!(
            f.repo.find_remote("origin").unwrap().url(),
            Some("https://example.test/new.git")
        );
    }

    #[test]
    fn repair_lock_blocks_create_file() {
        let f = Fixture::new();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::create_file(
                f._dir.path(),
                std::path::Path::new(""),
                "new.txt"
            )
            .is_err(),
            "file creation must refuse while repair holds the lock"
        );
        assert!(!f._dir.path().join("new.txt").exists());
        drop(repair);
        crate::worktree::workdir::create_file(f._dir.path(), std::path::Path::new(""), "new.txt")
            .unwrap();
        assert!(f._dir.path().join("new.txt").is_file());
    }

    #[test]
    fn repair_lock_blocks_create_dir() {
        let f = Fixture::new();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::create_dir(
                f._dir.path(),
                std::path::Path::new(""),
                "new-dir"
            )
            .is_err(),
            "directory creation must refuse while repair holds the lock"
        );
        assert!(!f._dir.path().join("new-dir").exists());
        drop(repair);
        crate::worktree::workdir::create_dir(f._dir.path(), std::path::Path::new(""), "new-dir")
            .unwrap();
        assert!(f._dir.path().join("new-dir").is_dir());
    }

    #[test]
    fn repair_lock_blocks_delete_path() {
        let f = Fixture::new();
        let path = f._dir.path().join("file");
        let before = fs::read(&path).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::delete_path(f._dir.path(), std::path::Path::new("file"))
                .is_err(),
            "file deletion must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&path).unwrap(), before);
        drop(repair);
        crate::worktree::workdir::delete_path(f._dir.path(), std::path::Path::new("file")).unwrap();
        assert!(!path.exists());
    }

    #[test]
    fn repair_lock_blocks_files_trash() {
        use std::cell::Cell;

        let f = Fixture::new();
        let source = f._dir.path().join("file");
        let before = fs::read(&source).unwrap();
        let destination_dir = f._dir.path().join("trash-temp");
        fs::create_dir(&destination_dir).unwrap();
        let destination = destination_dir.join("trashed");
        let called = Cell::new(false);
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::host::linux::common::ui::files_tree::trash_or_delete_with(
                f._dir.path(),
                std::path::Path::new("file"),
                |path| {
                    called.set(true);
                    fs::rename(path, &destination).unwrap();
                    true
                }
            )
            .is_err(),
            "Files trash must refuse while repair holds the lock"
        );
        assert!(!called.get(), "trash callback ran while repair was held");
        assert_eq!(fs::read(&source).unwrap(), before);
        assert!(!destination.exists());
        drop(repair);
        crate::host::linux::common::ui::files_tree::trash_or_delete_with(
            f._dir.path(),
            std::path::Path::new("file"),
            |path| {
                called.set(true);
                fs::rename(path, &destination).unwrap();
                true
            },
        )
        .unwrap();
        assert!(called.get());
        assert!(!source.exists());
        assert_eq!(fs::read(&destination).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_restore_trashed_single_item_batch() {
        let f = Fixture::new();
        let trash = f._dir.path().join("trash");
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        fs::write(trash.join("files/restored.txt"), b"trashed\n").unwrap();
        fs::write(trash.join("info/restored.txt.trashinfo"), b"metadata\n").unwrap();
        let original = f._dir.path().join("restored.txt");
        let item = crate::worktree::workdir::TrashedItem {
            original: original.clone(),
            name: "restored.txt".to_string(),
        };
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::restore_trashed_items(
                f._dir.path(),
                &trash,
                std::slice::from_ref(&item),
            )
            .is_err(),
            "trash restoration must refuse while repair holds the lock"
        );
        assert!(!original.exists());
        assert_eq!(
            fs::read(trash.join("files/restored.txt")).unwrap(),
            b"trashed\n"
        );
        assert!(trash.join("info/restored.txt.trashinfo").exists());
        drop(repair);
        crate::worktree::workdir::restore_trashed_items(
            f._dir.path(),
            &trash,
            std::slice::from_ref(&item),
        )
        .unwrap();
        assert_eq!(fs::read(&original).unwrap(), b"trashed\n");
        assert!(!trash.join("files/restored.txt").exists());
    }

    #[test]
    fn repair_lock_blocks_restore_trashed_batch() {
        let f = Fixture::new();
        let trash = f._dir.path().join("trash");
        fs::create_dir_all(trash.join("files")).unwrap();
        fs::create_dir_all(trash.join("info")).unwrap();
        let items: Vec<_> = ["first", "second"]
            .into_iter()
            .map(|name| {
                fs::write(trash.join("files").join(name), name.as_bytes()).unwrap();
                fs::write(
                    trash.join("info").join(format!("{name}.trashinfo")),
                    b"metadata\n",
                )
                .unwrap();
                crate::worktree::workdir::TrashedItem {
                    original: f._dir.path().join(format!("{name}.txt")),
                    name: name.to_string(),
                }
            })
            .collect();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::restore_trashed_items(f._dir.path(), &trash, &items).is_err(),
            "trash batch restore must refuse while repair holds the lock"
        );
        for item in &items {
            assert!(!item.original.exists());
            assert!(trash.join("files").join(&item.name).exists());
            assert!(trash
                .join("info")
                .join(format!("{}.trashinfo", item.name))
                .exists());
        }
        drop(repair);
        crate::worktree::workdir::restore_trashed_items(f._dir.path(), &trash, &items).unwrap();
        for item in &items {
            assert!(item.original.is_file());
            assert!(!trash.join("files").join(&item.name).exists());
            assert!(!trash
                .join("info")
                .join(format!("{}.trashinfo", item.name))
                .exists());
        }
    }

    #[test]
    fn repair_lock_blocks_rename_path() {
        let f = Fixture::new();
        let source = f._dir.path().join("file");
        let before = fs::read(&source).unwrap();
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::rename_path(
                f._dir.path(),
                std::path::Path::new("file"),
                "renamed.txt"
            )
            .is_err(),
            "rename must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&source).unwrap(), before);
        assert!(!f._dir.path().join("renamed.txt").exists());
        drop(repair);
        crate::worktree::workdir::rename_path(
            f._dir.path(),
            std::path::Path::new("file"),
            "renamed.txt",
        )
        .unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(f._dir.path().join("renamed.txt")).unwrap(), before);
    }

    #[test]
    fn repair_lock_blocks_move_path() {
        let f = Fixture::new();
        fs::create_dir_all(f._dir.path().join("from")).unwrap();
        fs::create_dir_all(f._dir.path().join("to")).unwrap();
        fs::write(f._dir.path().join("from/file.txt"), b"move\n").unwrap();
        let source = f._dir.path().join("from/file.txt");
        let dest = f._dir.path().join("to/file.txt");
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::move_path(
                f._dir.path(),
                std::path::Path::new("from/file.txt"),
                std::path::Path::new("to")
            )
            .is_err(),
            "move must refuse while repair holds the lock"
        );
        assert_eq!(fs::read(&source).unwrap(), b"move\n");
        assert!(!dest.exists());
        drop(repair);
        crate::worktree::workdir::move_path(
            f._dir.path(),
            std::path::Path::new("from/file.txt"),
            std::path::Path::new("to"),
        )
        .unwrap();
        assert!(!source.exists());
        assert_eq!(fs::read(&dest).unwrap(), b"move\n");
    }

    #[test]
    fn repair_lock_blocks_copy_path() {
        let f = Fixture::new();
        fs::create_dir_all(f._dir.path().join("source/nested")).unwrap();
        fs::write(f._dir.path().join("source/nested/file.txt"), b"copy\n").unwrap();
        let dest = f._dir.path().join("destination");
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::copy_path(
                f._dir.path(),
                std::path::Path::new("source"),
                std::path::Path::new(""),
                "destination"
            )
            .is_err(),
            "directory copy must refuse while repair holds the lock"
        );
        assert!(!dest.exists());
        drop(repair);
        crate::worktree::workdir::copy_path(
            f._dir.path(),
            std::path::Path::new("source"),
            std::path::Path::new(""),
            "destination",
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("nested/file.txt")).unwrap(), b"copy\n");
    }

    #[test]
    fn repair_lock_blocks_paste_external() {
        let f = Fixture::new();
        let external = tempfile::tempdir().unwrap();
        fs::create_dir_all(external.path().join("nested")).unwrap();
        fs::write(external.path().join("nested/file.txt"), b"paste\n").unwrap();
        let dest = f._dir.path().join("pasted");
        let repair = lock_repair_operation(&f.repo).unwrap();
        assert!(
            crate::worktree::workdir::paste_external(
                f._dir.path(),
                std::path::Path::new(""),
                external.path(),
                "pasted"
            )
            .is_err(),
            "external directory paste must refuse while repair holds the lock"
        );
        assert!(!dest.exists());
        drop(repair);
        crate::worktree::workdir::paste_external(
            f._dir.path(),
            std::path::Path::new(""),
            external.path(),
            "pasted",
        )
        .unwrap();
        assert_eq!(fs::read(dest.join("nested/file.txt")).unwrap(), b"paste\n");
    }

    #[test]
    fn repair_lock_blocks_plain_fetch() {
        assert_repair_lock_blocks_fetch(false);
    }

    #[test]
    fn repair_lock_blocks_observed_fetch() {
        assert_repair_lock_blocks_fetch(true);
    }

    #[test]
    fn fetch_keeps_bare_and_linked_worktree_support() {
        let f = Fixture::new();
        let source_path = f._dir.path().join("remote.git");
        Repository::init_bare(&source_path).unwrap();
        let bare_path = f._dir.path().join("bare.git");
        let bare = Repository::init_bare(&bare_path).unwrap();
        bare.remote("origin", source_path.to_str().unwrap())
            .unwrap();
        super::super::remote::fetch_remote(&bare_path, "origin", None).expect("bare fetch");
        assert!(!bare.path().join(PRIVATE).join(OPERATION_LOCK).exists());

        f.repo
            .remote("origin", source_path.to_str().unwrap())
            .unwrap();
        let linked_path = f._dir.path().join("linked");
        f.repo.worktree("linked", &linked_path, None).unwrap();
        super::super::remote::fetch_remote(&linked_path, "origin", None).expect("worktree fetch");
        let linked = Repository::open(&linked_path).unwrap();
        assert!(!linked.path().join(PRIVATE).join(OPERATION_LOCK).exists());
        assert!(!f.repo.path().join(PRIVATE).join(OPERATION_LOCK).exists());
    }

    #[test]
    fn repair_lock_blocks_push_before_remote_update() {
        let f = Fixture::new();
        let remote_path = f._dir.path().join("remote.git");
        let remote = Repository::init_bare(&remote_path).unwrap();
        f.repo
            .remote("origin", remote_path.to_str().unwrap())
            .unwrap();
        let branch = f.repo.head().unwrap().shorthand().unwrap().to_string();
        let reference = format!("refs/heads/{branch}");
        let repair = lock_repair_operation(&f.repo).unwrap();
        let push = || {
            super::super::remote::push_current_branch_with_progress(f._dir.path(), None, None, None)
        };
        assert!(
            push().is_err(),
            "Push must refuse while repair holds the lock"
        );
        assert!(
            remote.find_reference(&reference).is_err(),
            "remote branch changed"
        );
        drop(repair);
        assert!(
            push().is_ok(),
            "Push must resume after repair releases the lock"
        );
        assert_eq!(remote.refname_to_id(&reference).unwrap(), f.head);
    }

    #[test]
    fn repair_operation_lock_refuses_unsafe_file() {
        for kind in ["symlink", "hardlink", "permissions", "nonempty"] {
            let f = Fixture::new();
            let private = f.repo.path().join("git-manager");
            private_directory(&private);
            let target = f._dir.path().join("untouched");
            fs::write(&target, b"preserve").unwrap();
            let path = private.join(OPERATION_LOCK);
            match kind {
                "symlink" => symlink(&target, &path).unwrap(),
                "hardlink" => fs::hard_link(&target, &path).unwrap(),
                "permissions" => {
                    fs::write(&path, b"preserve").unwrap();
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o644)).unwrap();
                }
                "nonempty" => {
                    fs::write(&path, b"preserve").unwrap();
                    fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
                }
                _ => unreachable!(),
            }
            assert!(lock_repair_operation(&f.repo).is_err(), "{kind}");
            assert_eq!(fs::read(&target).unwrap(), b"preserve");
            if kind == "nonempty" {
                assert_eq!(fs::read(&path).unwrap(), b"preserve");
            }
        }
    }

    #[test]
    fn repair_operation_lock_detects_replaced_private_directory() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).expect("lock");
        let private = f.repo.path().join("git-manager");
        fs::rename(&private, f.repo.path().join("old-private")).unwrap();
        private_directory(&private);
        assert!(lock.verify(&f.repo).is_err(), "replacement went unnoticed");
    }

    #[test]
    fn repair_operation_lock_detects_replaced_file() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).expect("lock");
        let private = f.repo.path().join("git-manager");
        let path = private.join(OPERATION_LOCK);
        fs::rename(&path, private.join("old-lock")).unwrap();
        fs::write(&path, b"new").unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        assert!(lock.verify(&f.repo).is_err(), "replacement went unnoticed");
    }

    #[test]
    fn journal_captures_original_index_and_clone_state() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        let clone = VALID_CLONE;
        fs::write(private.join("clone.json"), clone).unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let tree = parent.tree().unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(None, &sig, &sig, "target", &tree, &[&parent])
            .unwrap();
        let result = create_repair_journal(&f.repo, target, &f.backup);
        assert!(result.is_ok(), "journal creation failed: {result:?}");
        let record = inspect_repair_journal(&f.repo).unwrap();
        assert_eq!(record["version"], 1);
        assert_eq!(record["original_head"], f.head.to_string());
        assert_eq!(record["target"], target.to_string());
        assert_eq!(record["branch"], f.repo.head().unwrap().name().unwrap());
        assert_eq!(record["backup_ref"], f.backup);
        assert_eq!(record["index"], serde_json::json!(index));
        assert_eq!(record["clone"], serde_json::json!(clone));
        assert_eq!(fs::metadata(f.journal()).unwrap().mode() & 0o777, 0o400);
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
        assert_eq!(fs::read(private.join("clone.json")).unwrap(), clone);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
    }

    #[test]
    fn journal_guard_does_not_expose_malformed_index() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let mut record = inspect_repair_journal(&f.repo).unwrap();
        record["index"] = serde_json::json!(["private-marker-for-test"]);
        fs::set_permissions(f.journal(), fs::Permissions::from_mode(0o600)).unwrap();
        let bytes = serde_json::to_vec(&record).unwrap();
        fs::write(f.journal(), &bytes).unwrap();
        fs::set_permissions(f.journal(), fs::Permissions::from_mode(0o400)).unwrap();

        let err = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("cannot safely inspect repair journal"),
            "{err}"
        );
        assert!(!err.contains("private-marker-for-test"), "{err}");
        assert_eq!(fs::read(f.journal()).unwrap(), bytes);
    }

    fn assert_ambiguous_journal_refused(prefix: &[u8]) {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let original = fs::read(f.journal()).unwrap();
        assert_eq!(original.first(), Some(&b'{'));
        let mut bytes = vec![b'{'];
        bytes.extend_from_slice(prefix);
        bytes.extend_from_slice(&original[1..]);
        fs::set_permissions(f.journal(), fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(f.journal(), &bytes).unwrap();
        fs::set_permissions(f.journal(), fs::Permissions::from_mode(0o400)).unwrap();

        let err = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("cannot safely inspect repair journal"),
            "ambiguous journal was accepted: {err}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), bytes);
    }

    #[test]
    fn journal_guard_refuses_duplicate_journal_fields() {
        assert_ambiguous_journal_refused(br#""version":1,"#);
    }

    #[test]
    fn journal_guard_refuses_unknown_journal_fields() {
        assert_ambiguous_journal_refused(br#""unexpected":"do-not-copy","#);
    }

    #[test]
    fn journal_guard_explains_missing_worktree_file() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let journal = fs::read(f.journal()).unwrap();
        fs::remove_file(f._dir.path().join("file")).unwrap();

        let err = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            err.contains("tracked worktree could not be inspected"),
            "{err}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), journal);
        assert!(!f._dir.path().join("file").exists());
    }

    #[test]
    fn journal_guard_reports_modified_tracked_bytes() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let journal = fs::read(f.journal()).unwrap();
        fs::write(f._dir.path().join("file"), b"user changes\n").unwrap();
        let message = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("tracked worktree differs from the index"),
            "inspection must identify changed tracked bytes: {message}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), journal);
        assert_eq!(
            fs::read(f._dir.path().join("file")).unwrap(),
            b"user changes\n"
        );
    }

    #[test]
    fn journal_guard_does_not_report_match_for_conflicted_index() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let mut index = f.repo.index().unwrap();
        let entry = index.get_path(std::path::Path::new("file"), 0).unwrap();
        index.remove_path(std::path::Path::new("file")).unwrap();
        for stage in 1..=3 {
            let conflicted = git2::IndexEntry {
                ctime: entry.ctime,
                mtime: entry.mtime,
                dev: entry.dev,
                ino: entry.ino,
                mode: entry.mode,
                uid: entry.uid,
                gid: entry.gid,
                file_size: entry.file_size,
                id: entry.id,
                flags: (entry.flags & !0x3000) | (stage << 12),
                flags_extended: entry.flags_extended,
                path: entry.path.clone(),
            };
            index.add(&conflicted).unwrap();
        }
        index.write().unwrap();
        assert!(index.has_conflicts(), "fixture must have conflict stages");
        let message = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            !message.contains("tracked worktree matches the index"),
            "conflicted index must not be reported as a match: {message}"
        );
    }

    #[test]
    fn journal_guard_reports_changed_branch_and_index() {
        let f = Fixture::new();
        let parent = f.repo.find_commit(f.head).unwrap();
        let tree = parent.tree().unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(None, &sig, &sig, "target", &tree, &[&parent])
            .unwrap();
        create_repair_journal(&f.repo, target, &f.backup).unwrap();
        let journal = fs::read(f.journal()).unwrap();
        let branch = f.repo.head().unwrap().name().unwrap().to_string();
        f.repo
            .find_reference(&branch)
            .unwrap()
            .set_target(target, "simulate interrupted branch update")
            .unwrap();
        let index = f.repo.path().join("index");
        let mut bytes = fs::read(&index).unwrap();
        bytes.push(0);
        fs::write(&index, &bytes).unwrap();

        let message = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(message.contains("branch or HEAD changed"), "{message}");
        assert!(message.contains("index changed"), "{message}");
        assert!(
            message.contains("backup ref points to the original tip"),
            "{message}"
        );
        assert!(
            message.contains("tracked worktree could not be inspected"),
            "{message}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), journal);
        assert_eq!(fs::read(index).unwrap(), bytes);
        assert_eq!(f.repo.refname_to_id(&branch).unwrap(), target);
    }

    #[test]
    fn journal_guard_reports_expected_and_current_tips() {
        let f = Fixture::new();
        let parent = f.repo.find_commit(f.head).unwrap();
        let tree = parent.tree().unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(None, &sig, &sig, "target", &tree, &[&parent])
            .unwrap();
        create_repair_journal(&f.repo, target, &f.backup).unwrap();
        let journal = fs::read(f.journal()).unwrap();
        let branch = f.repo.head().unwrap().name().unwrap().to_string();
        f.repo
            .find_reference(&branch)
            .unwrap()
            .set_target(target, "simulate interrupted branch update")
            .unwrap();

        let message = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains(&format!("original tip {}", f.head)),
            "original tip missing: {message}"
        );
        assert!(
            message.contains(&format!("intended target {target}"))
                && message.contains(&format!("current HEAD {target}")),
            "target or current tip missing: {message}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), journal);
    }

    #[test]
    fn journal_guard_reports_missing_backup_and_changed_clone() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let journal = fs::read(f.journal()).unwrap();
        f.repo.find_reference(&f.backup).unwrap().delete().unwrap();
        let clone = f.repo.path().join("git-manager/clone.json");
        fs::write(&clone, VALID_CLONE).unwrap();

        let message = super::super::divergence::require_no_repair_journal(&f.repo)
            .unwrap_err()
            .to_string();
        assert!(
            message.contains("backup ref is missing or changed"),
            "{message}"
        );
        assert!(message.contains("private clone state changed"), "{message}");
        assert!(
            message.contains("tracked worktree matches the index"),
            "{message}"
        );
        assert!(
            message.contains("untracked and unsaved work was not inspected"),
            "{message}"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), journal);
        assert_eq!(fs::read(clone).unwrap(), VALID_CLONE);
    }

    #[test]
    fn journal_refuses_existing_artifact() {
        let f = Fixture::new();
        private_directory(&f.repo.path().join("git-manager"));
        fs::write(f.journal(), b"existing user data").unwrap();
        assert!(
            create_repair_journal(&f.repo, f.head, &f.backup).is_err(),
            "existing journal was accepted"
        );
        assert_eq!(fs::read(f.journal()).unwrap(), b"existing user data");
    }

    #[test]
    fn repair_v2_marker_blocks_repository_writes() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        let marker = private.join("repair-v2");
        fs::create_dir(&marker).unwrap();
        fs::write(f._dir.path().join("file"), b"local change\n").unwrap();
        let before = fs::read(f.repo.path().join("index")).unwrap();
        let result = super::super::status::stage_path(f._dir.path(), std::path::Path::new("file"));
        assert!(result.is_err(), "v2 marker must block staging");
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), before);
        assert!(marker.is_dir(), "recovery marker must remain");
    }

    #[test]
    fn repair_v2_pending_guidance_observes_original_and_changed_state() {
        let f = Fixture::new();
        {
            let lock = lock_repair_operation(&f.repo).unwrap();
            create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        }
        let index = fs::read(f.repo.path().join("index")).unwrap();
        let guidance = crate::git::repair_pending_message(&f.repo)
            .unwrap()
            .unwrap();
        assert!(
            guidance.contains("branch and HEAD match")
                && guidance.contains("backup ref points to the original tip")
                && guidance.contains("index matches")
                && guidance.contains("private clone state matches")
                && guidance.contains("tracked worktree matches the index"),
            "guidance must report checked original state: {guidance}"
        );
        fs::write(f._dir.path().join("file"), b"unsaved on disk\n").unwrap();
        let guidance = crate::git::repair_pending_message(&f.repo)
            .unwrap()
            .unwrap();
        assert!(
            guidance.contains("tracked worktree differs"),
            "guidance must report changed tracked data: {guidance}"
        );
        assert!(guidance.contains("does not authorize"));
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        assert!(f.repo.path().join("git-manager").join(V2_DIR).is_dir());
    }

    #[test]
    fn repair_v2_pending_guidance_preserves_uncertain_artifacts() {
        let f = Fixture::new();
        {
            let lock = lock_repair_operation(&f.repo).unwrap();
            create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        }
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let snapshot = fs::read(marker.join("snapshot.json")).unwrap();
        let git_lock = f.repo.path().join("index.lock");
        fs::write(&git_lock, b"other process").unwrap();
        let guidance = crate::git::repair_pending_message(&f.repo)
            .unwrap()
            .unwrap();
        assert!(guidance.contains("cannot safely inspect"));
        assert_eq!(fs::read(&git_lock).unwrap(), b"other process");
        assert_eq!(fs::read(marker.join("snapshot.json")).unwrap(), snapshot);
        fs::remove_file(&git_lock).unwrap();
        let operation_lock = f.repo.path().join("git-manager/operation.lock");
        fs::remove_file(&operation_lock).unwrap();
        let guidance = crate::git::repair_pending_message(&f.repo)
            .unwrap()
            .unwrap();
        assert!(guidance.contains("cannot safely inspect"));
        assert!(
            !operation_lock.exists(),
            "inspection must not create a lock"
        );
        assert_eq!(fs::read(marker.join("snapshot.json")).unwrap(), snapshot);
    }

    #[test]
    fn repair_v2_snapshot_preserves_original_state() {
        let f = Fixture::new();
        let before = fs::read(f.repo.path().join("index")).unwrap();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let result = create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock);
        assert!(result.is_ok(), "v2 snapshot must be created: {result:?}");
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let snapshot: Value =
            serde_json::from_slice(&fs::read(marker.join("snapshot.json")).unwrap()).unwrap();
        assert_eq!(snapshot["version"], 2);
        assert_eq!(snapshot["original_head"], f.head.to_string());
        assert_eq!(snapshot["target"], f.head.to_string());
        assert_eq!(snapshot["backup_ref"], f.backup);
        assert_eq!(
            serde_json::from_value::<Vec<u8>>(snapshot["index"].clone()).unwrap(),
            before
        );
        drop(lock);
        fs::write(f._dir.path().join("file"), b"local change\n").unwrap();
        assert!(
            super::super::status::stage_path(f._dir.path(), std::path::Path::new("file")).is_err()
        );
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), before);
    }

    #[test]
    fn repair_v2_snapshot_refuses_shared_lock() {
        let f = Fixture::new();
        let lock = lock_repository_write(&f.repo).unwrap();
        let result = create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock);
        assert!(
            result.is_err(),
            "snapshot must require an exclusive repair lock"
        );
        assert!(!f.repo.path().join("git-manager").join(V2_DIR).exists());
    }

    #[test]
    fn repair_v2_preparation_verifies_target_index() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        let result = prepare_repair_v2_target(&f.repo, &lock, &original_index, &target_clone);
        assert!(
            result.is_ok(),
            "target preparation must succeed: {result:?}"
        );
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        assert_eq!(
            fs::read(marker.join("target-index")).unwrap(),
            original_index
        );
        assert_eq!(
            fs::read_to_string(marker.join("target-clone.json")).unwrap(),
            target_clone.body()
        );
        assert!(marker.join("prepared.json").is_file());
        assert_eq!(
            fs::read(f.repo.path().join("index")).unwrap(),
            original_index
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
    }

    #[test]
    fn repair_v2_preparation_refuses_wrong_tree() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let old_tree = parent.tree().unwrap();
        let mut builder = f.repo.treebuilder(Some(&old_tree)).unwrap();
        let changed = f.repo.blob(b"target content\n").unwrap();
        builder.insert("file", changed, 0o100644).unwrap();
        let target_tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(
                None,
                &signature,
                &signature,
                "target",
                &target_tree,
                &[&parent],
            )
            .unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(target);
        let result = prepare_repair_v2_target(&f.repo, &lock, &original_index, &target_clone);
        assert!(
            result.is_err(),
            "preparation must reject an index for the wrong tree"
        );
        assert!(!f
            .repo
            .path()
            .join("git-manager")
            .join(V2_DIR)
            .join("prepared.json")
            .exists());
        assert_eq!(
            fs::read(f.repo.path().join("index")).unwrap(),
            original_index
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
    }

    #[test]
    fn repair_v2_preparation_refuses_wrong_clone_baseline() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let result = prepare_repair_v2_target(&f.repo, &lock, &index, &original);
        assert!(
            result.is_err(),
            "target clone baseline must match the target commit"
        );
        assert!(!f
            .repo
            .path()
            .join("git-manager")
            .join(V2_DIR)
            .join("target-index")
            .exists());
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
    }

    #[test]
    fn repair_v2_preparation_refuses_missing_target_blob() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let old_tree = parent.tree().unwrap();
        let mut builder = f.repo.treebuilder(Some(&old_tree)).unwrap();
        let changed = f.repo.blob(b"target content\n").unwrap();
        builder.insert("file", changed, 0o100644).unwrap();
        let target_tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(
                None,
                &signature,
                &signature,
                "target",
                &target_tree,
                &[&parent],
            )
            .unwrap();
        let temp_index = f._dir.path().join("temporary-index");
        fs::write(&temp_index, &original_index).unwrap();
        let mut index = git2::Index::open(&temp_index).unwrap();
        index.read_tree(&target_tree).unwrap();
        index.write().unwrap();
        let target_index = fs::read(&temp_index).unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        assert!(f.repo.find_blob(changed).is_ok(), "fixture blob must exist");
        let text = changed.to_string();
        fs::remove_file(
            f.repo
                .path()
                .join("objects")
                .join(&text[..2])
                .join(&text[2..]),
        )
        .unwrap();
        let reopened = Repository::open(f._dir.path()).unwrap();
        assert!(
            reopened.find_blob(changed).is_err(),
            "target blob must be missing"
        );
        let mut target_clone = original;
        target_clone.base = Some(target);
        let result = prepare_repair_v2_target(&reopened, &lock, &target_index, &target_clone);
        assert!(
            result.is_err(),
            "preparation must refuse a missing target blob"
        );
        assert!(!f
            .repo
            .path()
            .join("git-manager")
            .join(V2_DIR)
            .join("prepared.json")
            .exists());
        assert_eq!(
            fs::read(f.repo.path().join("index")).unwrap(),
            original_index
        );
    }

    #[test]
    fn repair_v2_prepares_a_different_target_tree_without_changing_head() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let old_tree = parent.tree().unwrap();
        let mut builder = f.repo.treebuilder(Some(&old_tree)).unwrap();
        let changed = f.repo.blob(b"target content\n").unwrap();
        builder.insert("file", changed, 0o100644).unwrap();
        let target_tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(
                None,
                &signature,
                &signature,
                "target",
                &target_tree,
                &[&parent],
            )
            .unwrap();
        let temp_index = f._dir.path().join("temporary-index");
        fs::write(&temp_index, &original_index).unwrap();
        let mut index = git2::Index::open(&temp_index).unwrap();
        index.read_tree(&target_tree).unwrap();
        index.write().unwrap();
        let target_index = fs::read(&temp_index).unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(target);
        prepare_repair_v2_target(&f.repo, &lock, &target_index, &target_clone).unwrap();
        assert_eq!(
            fs::read(f.repo.path().join("index")).unwrap(),
            original_index
        );
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), b"original\n");
    }

    #[test]
    fn repair_v2_generates_target_index_without_touching_worktree() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let clone = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(f.repo.path().join("git-manager/clone.json"), clone.body()).unwrap();
        let index_path = f.repo.path().join("index");
        let original_index = fs::read(&index_path).unwrap();
        let original_file = fs::read(f._dir.path().join("file")).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let mut builder = f.repo.treebuilder(Some(&parent.tree().unwrap())).unwrap();
        let blob = f.repo.blob(b"target content\n").unwrap();
        builder.insert("file", blob, 0o100755).unwrap();
        builder.insert("new-file", blob, 0o100644).unwrap();
        let tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(None, &signature, &signature, "target", &tree, &[&parent])
            .unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        let generated_path = f.repo.path().join("git-manager/repair-v2/generated-index");
        fs::write(&generated_path, b"preserve").unwrap();
        assert!(
            generate_repair_v2_target_index(&f.repo, &lock).is_err(),
            "existing generated index must block generation"
        );
        assert_eq!(fs::read(&generated_path).unwrap(), b"preserve");
        fs::remove_file(&generated_path).unwrap();
        let generated = generate_repair_v2_target_index(&f.repo, &lock);
        assert!(
            generated.is_ok(),
            "target index generation must succeed: {generated:?}"
        );
        let generated = generated.unwrap();
        assert_eq!(fs::read(&index_path).unwrap(), original_index);
        assert_eq!(fs::read(f._dir.path().join("file")).unwrap(), original_file);
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
        let test_index = f._dir.path().join("verify-target-index");
        fs::write(&test_index, &generated).unwrap();
        let index = git2::Index::open(&test_index).unwrap();
        assert!(f
            .repo
            .diff_tree_to_index(Some(&tree), Some(&index), None)
            .unwrap()
            .deltas()
            .next()
            .is_none());
        let mut target_clone = clone;
        target_clone.base = Some(target);
        prepare_repair_v2_target(&f.repo, &lock, &generated, &target_clone).unwrap();
        assert_eq!(
            inspect_repair_v2_recovery(&f.repo, &lock),
            Ok(RepairV2RecoveryState::Original)
        );
        fs::set_permissions(&generated_path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&generated_path, b"changed").unwrap();
        fs::set_permissions(&generated_path, fs::Permissions::from_mode(0o400)).unwrap();
        assert!(
            inspect_repair_v2_recovery(&f.repo, &lock).is_err(),
            "modified generated index must be refused"
        );
    }

    #[test]
    fn repair_v2_recovery_distinguishes_original_target_and_mixed() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        let clone_path = f.repo.path().join("git-manager/clone.json");
        fs::write(&clone_path, original.body()).unwrap();
        let index_path = f.repo.path().join("index");
        let original_index = fs::read(&index_path).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let old_tree = parent.tree().unwrap();
        let mut builder = f.repo.treebuilder(Some(&old_tree)).unwrap();
        let changed = f.repo.blob(b"target content\n").unwrap();
        builder.insert("file", changed, 0o100644).unwrap();
        let target_tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let target = f
            .repo
            .commit(
                None,
                &signature,
                &signature,
                "target",
                &target_tree,
                &[&parent],
            )
            .unwrap();
        let temp_index = f._dir.path().join("temporary-index");
        fs::write(&temp_index, &original_index).unwrap();
        let mut index = git2::Index::open(&temp_index).unwrap();
        index.read_tree(&target_tree).unwrap();
        index.write().unwrap();
        let target_index = fs::read(&temp_index).unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(target);
        prepare_repair_v2_target(&f.repo, &lock, &target_index, &target_clone).unwrap();
        assert_eq!(
            inspect_repair_v2_recovery(&f.repo, &lock),
            Ok(RepairV2RecoveryState::Original),
            "complete original state must be recognized"
        );
        fs::write(f._dir.path().join("file"), b"target content\n").unwrap();
        fs::write(&index_path, &target_index).unwrap();
        fs::write(&clone_path, target_clone.body()).unwrap();
        let mut branch = f.repo.head().unwrap();
        branch.set_target(target, "test target").unwrap();
        assert_eq!(
            inspect_repair_v2_recovery(&f.repo, &lock),
            Ok(RepairV2RecoveryState::Target),
            "complete target state must be recognized"
        );
        let branch_name = f.repo.head().unwrap().name().unwrap().to_owned();
        with_recovery_git_locks(&f.repo, &lock, &branch_name, &f.backup, |guards| {
            assert_eq!(
                inspect_repair_v2_recovery_locked(&f.repo, &lock, guards),
                Ok(RepairV2RecoveryState::Target),
                "complete target must be recognized while Git locks are held"
            );
            Ok(())
        })
        .unwrap();
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let target_path = marker.join("target-clone.json");
        let prepared_path = marker.join("prepared.json");
        let saved_target = fs::read(&target_path).unwrap();
        let saved_prepared = fs::read(&prepared_path).unwrap();
        let mut alien = target_clone.clone();
        alien.record.source.owner = "other".into();
        let alien = alien.body().into_bytes();
        let mut prepared: Value = serde_json::from_slice(&saved_prepared).unwrap();
        prepared["target_clone_oid"] = json!(Oid::hash_object(git2::ObjectType::Blob, &alien)
            .unwrap()
            .to_string());
        for path in [&target_path, &prepared_path] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::write(&target_path, &alien).unwrap();
        fs::write(&prepared_path, serde_json::to_vec(&prepared).unwrap()).unwrap();
        for path in [&target_path, &prepared_path] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o400)).unwrap();
        }
        fs::write(&clone_path, &alien).unwrap();
        assert!(
            inspect_repair_v2_recovery(&f.repo, &lock).is_err(),
            "changed target clone source must be refused"
        );
        for path in [&target_path, &prepared_path] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o600)).unwrap();
        }
        fs::write(&target_path, &saved_target).unwrap();
        fs::write(&prepared_path, &saved_prepared).unwrap();
        for path in [&target_path, &prepared_path] {
            fs::set_permissions(path, fs::Permissions::from_mode(0o400)).unwrap();
        }
        fs::write(&clone_path, &saved_target).unwrap();
        fs::write(f._dir.path().join("file"), b"local edit\n").unwrap();
        assert!(
            inspect_repair_v2_recovery(&f.repo, &lock).is_err(),
            "changed target worktree must be refused"
        );
        assert_eq!(fs::read(&index_path).unwrap(), target_index);
        assert_eq!(f.repo.head().unwrap().target(), Some(target));
        assert!(f.repo.path().join("git-manager").join(V2_DIR).is_dir());
    }

    #[test]
    fn repair_v2_recovery_uses_original_legacy_source() {
        let mut f = Fixture::new();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        let legacy = f
            ._dir
            .path()
            .join(crate::worktree::clone_record::CLONE_JSON_REL);
        fs::create_dir_all(legacy.parent().unwrap()).unwrap();
        fs::write(&legacy, original.body()).unwrap();
        let mut index = f.repo.index().unwrap();
        index
            .add_path(std::path::Path::new(
                crate::worktree::clone_record::CLONE_JSON_REL,
            ))
            .unwrap();
        index.write().unwrap();
        let metadata_tree = f.repo.find_tree(index.write_tree().unwrap()).unwrap();
        let parent = f.repo.find_commit(f.head).unwrap();
        let signature = git2::Signature::now("test", "test@example.invalid").unwrap();
        let metadata_tip = f
            .repo
            .commit(
                Some("HEAD"),
                &signature,
                &signature,
                "legacy metadata",
                &metadata_tree,
                &[&parent],
            )
            .unwrap();
        f.repo
            .find_reference(&f.backup)
            .unwrap()
            .set_target(metadata_tip, "test backup")
            .unwrap();
        f.head = metadata_tip;
        let mut builder = f.repo.treebuilder(Some(&metadata_tree)).unwrap();
        builder.remove(".git-mgr").unwrap();
        let target_tree = f.repo.find_tree(builder.write().unwrap()).unwrap();
        let target = f
            .repo
            .commit(
                None,
                &signature,
                &signature,
                "target",
                &target_tree,
                &[&parent],
            )
            .unwrap();
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        let temp_index = f._dir.path().join("temporary-index");
        fs::write(&temp_index, &original_index).unwrap();
        let mut target_index = git2::Index::open(&temp_index).unwrap();
        target_index.read_tree(&target_tree).unwrap();
        target_index.write().unwrap();
        let target_index = fs::read(&temp_index).unwrap();
        let lock = lock_repair_operation(&f.repo).unwrap();
        create_repair_v2_snapshot(&f.repo, target, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(target);
        prepare_repair_v2_target(&f.repo, &lock, &target_index, &target_clone).unwrap();
        fs::remove_file(legacy).unwrap();
        fs::write(f.repo.path().join("index"), &target_index).unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            target_clone.body(),
        )
        .unwrap();
        f.repo
            .head()
            .unwrap()
            .set_target(target, "test target")
            .unwrap();
        assert_eq!(
            inspect_repair_v2_recovery(&f.repo, &lock),
            Ok(RepairV2RecoveryState::Target),
            "target must retain the original legacy source"
        );
    }

    #[test]
    fn repair_v2_recovery_refuses_branch_lock() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &index, &target_clone).unwrap();
        let branch = f.repo.head().unwrap().name().unwrap().to_string();
        let branch_lock = f.repo.path().join(format!("{branch}.lock"));
        fs::write(&branch_lock, b"other Git process").unwrap();
        assert!(
            inspect_repair_v2_recovery(&f.repo, &lock).is_err(),
            "recovery inspection must refuse an existing branch lock"
        );
        assert_eq!(fs::read(&branch_lock).unwrap(), b"other Git process");
        fs::remove_file(branch_lock).unwrap();
        let packed_lock = f.repo.path().join("packed-refs.lock");
        fs::write(&packed_lock, b"other Git process").unwrap();
        assert!(
            inspect_repair_v2_recovery(&f.repo, &lock).is_err(),
            "recovery inspection must refuse an existing packed-refs lock"
        );
        assert_eq!(fs::read(packed_lock).unwrap(), b"other Git process");
        assert!(f.repo.path().join("git-manager").join(V2_DIR).is_dir());
    }

    #[test]
    fn repair_v2_records_ordered_intents() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &index, &target_clone).unwrap();
        let first = record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkIntent);
        assert!(
            first.is_ok(),
            "first recovery intent must persist: {first:?}"
        );
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        assert!(marker.join("01-link-intent.json").is_file());
        assert!(record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkIntent).is_err());
        assert!(record_repair_v2_step(&f.repo, &lock, RepairV2Step::CheckoutIntent).is_err());
        assert!(record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkComplete).is_ok());
        assert!(marker.join("02-link-complete.json").is_file());
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
        assert_eq!(f.repo.head().unwrap().target(), Some(f.head));
    }

    #[test]
    fn repair_v2_records_refuse_tampered_preparation() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &index, &target_clone).unwrap();
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let path = marker.join("prepared.json");
        let mut prepared: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        prepared["target_index_oid"] =
            Value::String("0000000000000000000000000000000000000000".to_string());
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, serde_json::to_vec(&prepared).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let result = record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkIntent);
        assert!(
            result.is_err(),
            "tampered preparation must block recovery stages"
        );
        assert!(!marker.join("01-link-intent.json").exists());
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
    }

    #[test]
    fn repair_v2_preparation_refuses_original_index_v4() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let target_index = fs::read(f.repo.path().join("index")).unwrap();
        let status = std::process::Command::new("git")
            .args(["update-index", "--index-version", "4"])
            .current_dir(f._dir.path())
            .status()
            .unwrap();
        assert!(status.success(), "fixture must create a v4 index");
        let original_index = fs::read(f.repo.path().join("index")).unwrap();
        assert_eq!(&original_index[4..8], &4u32.to_be_bytes());
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        let result = prepare_repair_v2_target(&f.repo, &lock, &target_index, &target_clone);
        assert!(
            result.is_err(),
            "unsupported original index must prevent preparation"
        );
        assert!(!f
            .repo
            .path()
            .join("git-manager")
            .join(V2_DIR)
            .join("target-index")
            .exists());
        assert_eq!(
            fs::read(f.repo.path().join("index")).unwrap(),
            original_index
        );
    }

    #[test]
    fn repair_v2_records_refuse_malformed_original_index() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &index, &target_clone).unwrap();
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let path = marker.join("snapshot.json");
        let mut snapshot: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        snapshot["index"] = json!([]);
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let result = record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkIntent);
        assert!(
            result.is_err(),
            "malformed original index must block recovery stages"
        );
        assert!(!marker.join("01-link-intent.json").exists());
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
    }

    #[test]
    fn repair_v2_records_refuse_changed_snapshot() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let index = fs::read(f.repo.path().join("index")).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        prepare_repair_v2_target(&f.repo, &lock, &index, &target_clone).unwrap();
        let marker = f.repo.path().join("git-manager").join(V2_DIR);
        let path = marker.join("snapshot.json");
        let mut snapshot: Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
        snapshot["clone"] = Value::Null;
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).unwrap();
        fs::write(&path, serde_json::to_vec(&snapshot).unwrap()).unwrap();
        fs::set_permissions(&path, fs::Permissions::from_mode(0o400)).unwrap();
        let result = record_repair_v2_step(&f.repo, &lock, RepairV2Step::LinkIntent);
        assert!(
            result.is_err(),
            "changed original snapshot must block recovery stages"
        );
        assert!(!marker.join("01-link-intent.json").exists());
        assert_eq!(fs::read(f.repo.path().join("index")).unwrap(), index);
    }

    #[test]
    fn repair_v2_preparation_refuses_corrupt_original_index() {
        let f = Fixture::new();
        let lock = lock_repair_operation(&f.repo).unwrap();
        let original = crate::worktree::clone_record::CloneRecord::parse_state(
            std::str::from_utf8(VALID_CLONE).unwrap(),
        )
        .unwrap();
        fs::write(
            f.repo.path().join("git-manager/clone.json"),
            original.body(),
        )
        .unwrap();
        let path = f.repo.path().join("index");
        let target_index = fs::read(&path).unwrap();
        let mut corrupt = target_index.clone();
        *corrupt.last_mut().unwrap() ^= 1;
        fs::write(&path, &corrupt).unwrap();
        create_repair_v2_snapshot(&f.repo, f.head, &f.backup, &lock).unwrap();
        let mut target_clone = original;
        target_clone.base = Some(f.head);
        let result = prepare_repair_v2_target(&f.repo, &lock, &target_index, &target_clone);
        assert!(
            result.is_err(),
            "corrupt original index must prevent preparation"
        );
        assert!(!f
            .repo
            .path()
            .join("git-manager")
            .join(V2_DIR)
            .join("prepared.json")
            .exists());
        assert_eq!(fs::read(path).unwrap(), corrupt);
    }

    #[test]
    fn journal_refuses_private_directory_symlink() {
        let f = Fixture::new();
        let outside = f._dir.path().join("external");
        private_directory(&outside);
        fs::write(outside.join("sentinel"), b"keep").unwrap();
        symlink(&outside, f.repo.path().join("git-manager")).unwrap();
        assert!(
            create_repair_journal(&f.repo, f.head, &f.backup).is_err(),
            "private directory symlink was accepted"
        );
        assert_eq!(fs::read(outside.join("sentinel")).unwrap(), b"keep");
        assert!(!outside.join("repair-journal.json").exists());
    }

    fn symlink_input(component: &str) {
        let f = Fixture::new();
        let outside = f._dir.path().join("external");
        fs::write(&outside, b"do not touch").unwrap();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        let path = if component == "index" {
            let path = f.repo.path().join("index");
            fs::remove_file(&path).unwrap();
            path
        } else {
            private.join(component)
        };
        symlink(&outside, path).unwrap();
        let result = create_repair_journal(&f.repo, f.head, &f.backup);
        assert!(result.is_err(), "{component} symlink was accepted");
        assert_eq!(fs::read(&outside).unwrap(), b"do not touch");
    }

    #[test]
    fn journal_refuses_index_symlink() {
        symlink_input("index");
    }

    #[test]
    fn journal_refuses_clone_symlink() {
        symlink_input("clone.json");
    }

    #[test]
    fn journal_refuses_unknown_clone_fields() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        let clone = br#"{"version":1,"source":{"host":"github.com","owner":"example","name":"repo","url":"https://github.com/example/repo"},"about":null,"stars":null,"token":"private-token-marker"}"#;
        fs::write(private.join("clone.json"), clone).unwrap();
        let result = create_repair_journal(&f.repo, f.head, &f.backup);
        assert!(result.is_err(), "unknown clone field was accepted");
        assert!(!result.unwrap_err().contains("private-token-marker"));
        assert!(!f.journal().exists(), "unknown token was persisted");
        assert_eq!(fs::read(private.join("clone.json")).unwrap(), clone);
    }

    #[test]
    fn journal_refuses_duplicate_clone_fields() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        let clone = br#"{"version":1,"source":{"host":"github.com","owner":"example","name":"repo","url":"https://github.com/example/repo"},"about":"private-token-marker","about":null,"stars":null}"#;
        fs::write(private.join("clone.json"), clone).unwrap();
        assert!(
            create_repair_journal(&f.repo, f.head, &f.backup).is_err(),
            "duplicate clone field was accepted"
        );
        assert!(!f.journal().exists(), "duplicate token was persisted");
    }

    #[test]
    fn journal_refuses_malformed_clone_state() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        fs::write(private.join("clone.json"), b"{broken").unwrap();
        assert!(
            create_repair_journal(&f.repo, f.head, &f.backup).is_err(),
            "malformed clone state was accepted"
        );
        assert!(!f.journal().exists());
    }

    #[test]
    fn journal_refuses_journal_symlink() {
        symlink_input("repair-journal.json");
    }

    #[test]
    fn inspection_refuses_changed_index() {
        let f = Fixture::new();
        let result = create_repair_journal(&f.repo, f.head, &f.backup);
        assert!(result.is_ok(), "journal creation failed: {result:?}");
        assert!(inspect_repair_journal(&f.repo).is_ok());
        let index_path = f.repo.path().join("index");
        fs::write(&index_path, b"changed index").unwrap();
        assert!(
            inspect_repair_journal(&f.repo).is_err(),
            "changed index was accepted"
        );
        assert!(f.journal().exists());
    }

    #[test]
    fn inspection_refuses_changed_backup_ref() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let commit = f.repo.find_commit(f.head).unwrap();
        let tree = commit.tree().unwrap();
        let sig = git2::Signature::now("test", "test@example.invalid").unwrap();
        let other = f
            .repo
            .commit(None, &sig, &sig, "other", &tree, &[&commit])
            .unwrap();
        f.repo.reference(&f.backup, other, true, "changed").unwrap();
        assert!(
            inspect_repair_journal(&f.repo).is_err(),
            "changed backup ref was accepted"
        );
        assert!(f.journal().exists());
    }

    #[test]
    fn inspection_refuses_changed_branch() {
        let f = Fixture::new();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        let commit = f.repo.find_commit(f.head).unwrap();
        f.repo.branch("other", &commit, false).unwrap();
        f.repo.set_head("refs/heads/other").unwrap();
        assert!(
            inspect_repair_journal(&f.repo).is_err(),
            "changed branch was accepted"
        );
        assert!(f.journal().exists());
    }

    #[test]
    fn inspection_refuses_changed_clone() {
        let f = Fixture::new();
        let private = f.repo.path().join("git-manager");
        private_directory(&private);
        fs::write(private.join("clone.json"), VALID_CLONE).unwrap();
        create_repair_journal(&f.repo, f.head, &f.backup).unwrap();
        fs::write(
            private.join("clone.json"),
            br#"{"version":1,"source":{"host":"github.com","owner":"example","name":"repo","url":"https://github.com/example/repo"},"about":"changed","stars":null}"#,
        )
        .unwrap();
        assert!(
            inspect_repair_journal(&f.repo).is_err(),
            "changed clone state was accepted"
        );
        assert!(f.journal().exists());
    }
}
