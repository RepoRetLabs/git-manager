//! Restore an archive zip under the projects folder.
//!
//! Entry names stay jailed. Absolute names, `..`, backslashes, and Windows
//! reserved names are refused. A symlink entry is written as real file bytes
//! when its target stays inside the restored folder. Nothing here creates a
//! symlink or changes GitHub.

use std::collections::BTreeMap;
use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::ZipArchive;

use crate::git;
use crate::github;
use crate::library::{self, archives};

/// Uncompressed cap for one restored entry.
pub const RESTORE_ENTRY_CAP: u64 = 64 * 1024 * 1024;
/// How many entries a restore will accept.
pub const RESTORE_ENTRY_LIMIT: usize = 100_000;

#[derive(Debug)]
pub enum RestoreError {
    Io(io::Error),
    Zip(zip::result::ZipError),
    UnsafeName,
    Outside,
    Oversize,
    TooMany,
    Collision,
}

impl std::fmt::Display for RestoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "restore failed: {err}"),
            Self::Zip(err) => write!(f, "restore failed: {err}"),
            Self::UnsafeName => write!(f, "restore refused an unsafe path"),
            Self::Outside => write!(f, "restore path leaves the projects folder"),
            Self::Oversize => write!(f, "restore entry is too large"),
            Self::TooMany => write!(f, "restore has too many entries"),
            Self::Collision => write!(f, "a folder with that name already exists"),
        }
    }
}

impl From<io::Error> for RestoreError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<zip::result::ZipError> for RestoreError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err)
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RestoreReport {
    pub restored: usize,
    pub skipped_links: Vec<String>,
}

/// Folder name taken from the zip file name.
#[must_use]
pub fn restore_folder_name(zip: &Path) -> String {
    zip.file_stem()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("archive")
        .to_string()
}

/// True when `{projects}/{name}` already exists.
#[must_use]
pub fn restore_name_collides(projects: &Path, name: &str) -> bool {
    projects.join(name).exists()
}

/// A folder name that can be created under the projects folder.
#[must_use]
pub fn restore_folder_ok(name: &str) -> bool {
    if name.is_empty() || name == "." || name == ".." || name == ".git" {
        return false;
    }
    if name.contains('/') || name.contains('\\') || name.contains('\0') {
        return false;
    }
    if archives::is_archives_dir_name(name) {
        return false;
    }
    !is_windows_reserved(name)
}

/// Recorded identity for one archive.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveIdentity {
    pub folder_name: String,
    pub slug: String,
    pub remote_url: String,
}

/// Identity of one local worktree.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeIdentity {
    pub folder_name: String,
    pub slug: String,
    pub remote_url: String,
}

/// Folder name, slug, or remote URL. An empty field does not match.
#[must_use]
pub fn identities_match(archive: &ArchiveIdentity, work: &WorktreeIdentity) -> bool {
    let folder = !archive.folder_name.is_empty()
        && archive.folder_name.eq_ignore_ascii_case(&work.folder_name);
    let slug = !archive.slug.trim().is_empty()
        && archive.slug.trim().eq_ignore_ascii_case(work.slug.trim());
    folder || slug || remote_urls_match(&archive.remote_url, &work.remote_url)
}

/// Restore is offered when nothing active matches the archive.
#[must_use]
pub fn restore_offered(has_match: bool) -> bool {
    !has_match
}

/// What to do with the recorded remote after a restore.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RelinkNeed {
    /// Origin already matches, or the manifest has no remote URL.
    Ready,
    /// The manifest has a URL and the worktree has no origin.
    Missing,
    /// Origin is present and its URL differs.
    Mismatch,
}

/// Relink is offered only when origin is missing or mismatched.
#[must_use]
pub fn relink_need(origin_url: Option<&str>, manifest_url: &str) -> RelinkNeed {
    let wanted = manifest_url.trim();
    if wanted.is_empty() {
        return RelinkNeed::Ready;
    }
    match origin_url.map(str::trim).filter(|url| !url.is_empty()) {
        None => RelinkNeed::Missing,
        Some(current) if remote_urls_match(current, wanted) => RelinkNeed::Ready,
        Some(_) => RelinkNeed::Mismatch,
    }
}

/// The dialog is the missing and mismatched cases.
#[must_use]
pub fn relink_offered(need: RelinkNeed) -> bool {
    matches!(need, RelinkNeed::Missing | RelinkNeed::Mismatch)
}

/// Compare remote URLs without a trailing slash or `.git`.
#[must_use]
pub fn remote_urls_match(left: &str, right: &str) -> bool {
    let left = normalize_remote(left);
    let right = normalize_remote(right);
    !left.is_empty() && left == right
}

fn normalize_remote(url: &str) -> String {
    url.trim()
        .trim_end_matches('/')
        .trim_end_matches(".git")
        .to_ascii_lowercase()
}

/// The first worktree under `projects`, or `opened`, that matches `archive`.
#[must_use]
pub fn matching_worktree(
    projects: &Path,
    archive: &ArchiveIdentity,
    opened: Option<&Path>,
) -> Option<PathBuf> {
    if let Some(path) = opened {
        if let Some(identity) = worktree_identity(path) {
            if identities_match(archive, &identity) {
                return Some(path.to_path_buf());
            }
        }
    }
    let entries = fs::read_dir(projects).ok()?;
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| {
                archives::is_archives_dir_name(name) || library::is_hidden_work_dir(name)
            })
        {
            continue;
        }
        if let Some(identity) = worktree_identity(&path) {
            if identities_match(archive, &identity) {
                return Some(path);
            }
        }
    }
    None
}

/// True when a projects worktree or the open repository matches.
#[must_use]
pub fn active_worktree_matches(
    projects: &Path,
    archive: &ArchiveIdentity,
    opened: Option<&Path>,
) -> bool {
    matching_worktree(projects, archive, opened).is_some()
}

fn worktree_identity(path: &Path) -> Option<WorktreeIdentity> {
    if !library::is_worktree_dir(path) {
        return None;
    }
    let folder_name = path.file_name()?.to_str()?.to_string();
    let remotes = git::list_remotes(path).unwrap_or_default();
    let prefer = git::default_remote_name(&remotes);
    let slug = github::github_repo_from_remotes(
        remotes
            .iter()
            .map(|remote| (remote.name.as_str(), remote.url.as_str())),
        prefer,
    )
    .map(|repo| repo.slug())
    .unwrap_or_default();
    let remote_url = remotes
        .iter()
        .find(|remote| Some(remote.name.as_str()) == prefer)
        .or(remotes.first())
        .map(|remote| remote.url.clone())
        .unwrap_or_default();
    Some(WorktreeIdentity {
        folder_name,
        slug,
        remote_url,
    })
}

/// Extract into a temporary folder, then rename it to `{projects}/{name}`.
pub fn restore_into_projects(
    zip_path: &Path,
    projects: &Path,
    name: &str,
) -> Result<(PathBuf, RestoreReport), RestoreError> {
    if !restore_folder_ok(name) {
        return Err(RestoreError::UnsafeName);
    }
    let dest = projects.join(name);
    if dest.exists() {
        return Err(RestoreError::Collision);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|dur| dur.as_nanos())
        .unwrap_or(0);
    let temp = projects.join(format!(".{name}.restore-{nanos}"));
    if temp.exists() {
        let _ = fs::remove_dir_all(&temp);
    }
    fs::create_dir(&temp)?;
    let extracted = extract_archive(zip_path, &temp);
    let report = match extracted {
        Ok(report) => report,
        Err(err) => {
            let _ = fs::remove_dir_all(&temp);
            return Err(err);
        }
    };
    if dest.exists() {
        let _ = fs::remove_dir_all(&temp);
        return Err(RestoreError::Collision);
    }
    if let Err(err) = fs::rename(&temp, &dest) {
        let _ = fs::remove_dir_all(&temp);
        if dest.exists() {
            return Err(RestoreError::Collision);
        }
        return Err(err.into());
    }
    Ok((dest, report))
}

/// Extract `zip` into `dest`, which must already be the chosen folder.
pub fn extract_archive(zip_path: &Path, dest: &Path) -> Result<RestoreReport, RestoreError> {
    fs::create_dir_all(dest)?;
    let dest_root = fs::canonicalize(dest)?;
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    if archive.len() > RESTORE_ENTRY_LIMIT {
        return Err(RestoreError::TooMany);
    }
    let mut restored = 0usize;
    let mut skipped_links = Vec::new();
    let mut links = BTreeMap::new();
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name()?.to_string();
        if is_symlink_mode(entry.unix_mode()) {
            if entry.size() > RESTORE_ENTRY_CAP {
                return Err(RestoreError::Oversize);
            }
            let mut target = Vec::new();
            entry.read_to_end(&mut target)?;
            let Ok(target) = String::from_utf8(target) else {
                if let Some(rel) = safe_log_name(&name) {
                    skipped_links.push(rel);
                }
                continue;
            };
            if let Some(rel) = safe_log_name(&name) {
                links.insert(rel, target);
            }
            continue;
        }
        if entry.size() > RESTORE_ENTRY_CAP {
            return Err(RestoreError::Oversize);
        }
        let Some(target) = jailed_entry_path(&dest_root, &name)? else {
            continue;
        };
        if name.ends_with('/') {
            fs::create_dir_all(&target)?;
            continue;
        }
        if let Some(parent) = target.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut out = File::create(&target)?;
        let mut left = entry.size();
        let mut buf = [0u8; 64 * 1024];
        while left > 0 {
            let want = usize::try_from(left.min(buf.len() as u64)).unwrap_or(buf.len());
            let read = entry.read(&mut buf[..want])?;
            if read == 0 {
                break;
            }
            out.write_all(&buf[..read])?;
            left = left.saturating_sub(read as u64);
        }
        restored += 1;
    }
    let link_names: Vec<String> = links.keys().cloned().collect();
    for name in link_names {
        let mut stack = Vec::new();
        if place_member(&dest_root, &name, &name, &links, &mut stack)? {
            restored += 1;
        } else if let Some(rel) = safe_log_name(&name) {
            skipped_links.push(rel);
        }
    }
    seal_private_clone_dir(&dest_root)?;
    // A zip without a manifest keeps the current unpack and does not write a switch.
    if let Ok(manifest) = crate::pack::manifest::read_manifest(zip_path) {
        crate::worktree::mgr_track::apply(dest, manifest.tracking)?;
    }
    Ok(RestoreReport {
        restored,
        skipped_links,
    })
}

/// The operation lock refuses a group- or other-writable `.git/git-manager`.
/// Unpack creates that directory with the process umask, so seal it owner-only
/// before the restored clone is asked to reach its source.
fn seal_private_clone_dir(dest: &Path) -> Result<(), RestoreError> {
    let root = dest.join(".git").join("git-manager");
    let meta = match fs::symlink_metadata(&root) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() || !meta.is_dir() {
        return Ok(());
    }
    seal_owner_only(&root)
}

fn seal_owner_only(path: &Path) -> Result<(), RestoreError> {
    use std::os::unix::fs::PermissionsExt;

    let meta = fs::symlink_metadata(path)?;
    if meta.file_type().is_symlink() {
        return Ok(());
    }
    if meta.is_dir() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o700))?;
        for entry in fs::read_dir(path)? {
            seal_owner_only(&entry?.path())?;
        }
        return Ok(());
    }
    if meta.is_file() {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn place_member(
    root: &Path,
    dest_rel: &str,
    src_rel: &str,
    links: &BTreeMap<String, String>,
    stack: &mut Vec<String>,
) -> Result<bool, RestoreError> {
    if stack.iter().any(|seen| seen == src_rel) {
        return Ok(false);
    }
    stack.push(src_rel.to_string());
    let placed = if let Some(target) = links.get(src_rel) {
        let parent = src_rel
            .rsplit_once('/')
            .map(|(parent, _)| parent)
            .unwrap_or("");
        match resolve_link_target(parent, target) {
            Some(resolved) => place_member(root, dest_rel, &resolved, links, stack)?,
            None => false,
        }
    } else {
        copy_real_member(root, dest_rel, src_rel, links, stack)?
    };
    stack.pop();
    Ok(placed)
}

fn copy_real_member(
    root: &Path,
    dest_rel: &str,
    src_rel: &str,
    links: &BTreeMap<String, String>,
    stack: &mut Vec<String>,
) -> Result<bool, RestoreError> {
    let Some(src) = jailed_entry_path(root, src_rel)? else {
        return Ok(false);
    };
    let Some(dest) = jailed_entry_path(root, dest_rel)? else {
        return Ok(false);
    };
    let meta = match fs::symlink_metadata(&src) {
        Ok(meta) => meta,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err.into()),
    };
    if meta.file_type().is_symlink() {
        return Ok(false);
    }
    if meta.is_file() {
        if let Some(parent) = dest.parent() {
            fs::create_dir_all(parent)?;
        }
        fs::copy(&src, &dest)?;
        return Ok(true);
    }
    if meta.is_dir() {
        fs::create_dir_all(&dest)?;
        let children = fs::read_dir(&src)?;
        for child in children {
            let child = child?;
            let child_meta = match fs::symlink_metadata(child.path()) {
                Ok(meta) => meta,
                Err(_) => continue,
            };
            if child_meta.file_type().is_symlink() {
                continue;
            }
            let Some(child_name) = child.file_name().to_str().map(str::to_string) else {
                continue;
            };
            let child_src = join_rel(src_rel, &child_name);
            let child_dest = join_rel(dest_rel, &child_name);
            let _ = place_member(root, &child_dest, &child_src, links, stack)?;
        }
        for link_rel in links.keys() {
            let Some((parent, child_name)) = link_rel.rsplit_once('/') else {
                continue;
            };
            if parent != src_rel {
                continue;
            }
            let child_dest = join_rel(dest_rel, child_name);
            let _ = place_member(root, &child_dest, link_rel, links, stack)?;
        }
        return Ok(true);
    }
    Ok(false)
}

fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

fn resolve_link_target(parent: &str, target: &str) -> Option<String> {
    let target = target.trim().replace('\\', "/");
    if target.is_empty() || target.starts_with('/') || target.contains(':') {
        return None;
    }
    let mut stack = Vec::new();
    if !parent.is_empty() {
        for part in parent.split('/') {
            if part.is_empty() || part == "." {
                continue;
            }
            if part == ".." || is_windows_reserved(part) {
                return None;
            }
            stack.push(part.to_string());
        }
    }
    for part in target.split('/') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." {
            stack.pop()?;
            continue;
        }
        if is_windows_reserved(part) {
            return None;
        }
        stack.push(part.to_string());
    }
    if stack.is_empty() {
        return None;
    }
    Some(stack.join("/"))
}

fn is_symlink_mode(mode: Option<u32>) -> bool {
    mode.is_some_and(|mode| mode & 0o170000 == 0o120000)
}

fn safe_log_name(name: &str) -> Option<String> {
    let name = name.replace('\\', "/");
    if name.starts_with('/')
        || name
            .split('/')
            .any(|part| part.is_empty() || part == "." || part == "..")
    {
        return None;
    }
    Some(name)
}

fn jailed_entry_path(root: &Path, name: &str) -> Result<Option<PathBuf>, RestoreError> {
    if name.is_empty() {
        return Ok(None);
    }
    if name.starts_with('/') || name.starts_with('\\') || name.contains('\\') || name.contains(':')
    {
        return Err(RestoreError::UnsafeName);
    }
    let mut dest = root.to_path_buf();
    let trimmed = name.trim_end_matches('/');
    if trimmed.is_empty() {
        return Ok(None);
    }
    for part in trimmed.split('/') {
        if part.is_empty() || part == "." || part == ".." {
            return Err(RestoreError::UnsafeName);
        }
        if is_windows_reserved(part) {
            return Err(RestoreError::UnsafeName);
        }
        dest.push(part);
    }
    if dest != root && !dest.starts_with(root) {
        return Err(RestoreError::Outside);
    }
    Ok(Some(dest))
}

fn is_windows_reserved(part: &str) -> bool {
    let stem = part.split('.').next().unwrap_or(part);
    let upper = stem.to_ascii_uppercase();
    matches!(
        upper.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::ZipWriter;

    fn zip_with(path: &Path, name: &str, bytes: &[u8]) {
        let file = File::create(path).expect("create");
        let mut writer = ZipWriter::new(file);
        writer
            .start_file(name, SimpleFileOptions::default())
            .expect("start");
        writer.write_all(bytes).expect("bytes");
        writer.finish().expect("finish");
    }

    #[test]
    fn traversal_and_reserved_names_are_refused() {
        let tmp = tempfile::tempdir().expect("temp");
        let root = fs::canonicalize(tmp.path()).expect("canon");
        assert!(matches!(
            jailed_entry_path(&root, "../x"),
            Err(RestoreError::UnsafeName)
        ));
        assert!(matches!(
            jailed_entry_path(&root, "/etc/passwd"),
            Err(RestoreError::UnsafeName)
        ));
        assert!(matches!(
            jailed_entry_path(&root, "a\\b"),
            Err(RestoreError::UnsafeName)
        ));
        assert!(matches!(
            jailed_entry_path(&root, "CON"),
            Err(RestoreError::UnsafeName)
        ));
        assert!(matches!(
            jailed_entry_path(&root, "aux.txt"),
            Err(RestoreError::UnsafeName)
        ));
    }

    #[test]
    fn extract_writes_a_normal_file_under_the_dest() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("demo.zip");
        zip_with(&zip_path, "keep.txt", b"yes");
        let dest = tmp.path().join("out");
        let report = extract_archive(&zip_path, &dest).expect("extract");
        assert_eq!(report.restored, 1);
        assert_eq!(fs::read(dest.join("keep.txt")).expect("read"), b"yes");
        assert!(report.skipped_links.is_empty());
        assert!(!dest.join(".git-mgr").join("track.json").exists());
    }

    #[test]
    fn restore_applies_the_recorded_tracking_switch() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("demo.zip");
        let manifest = r#"{"head":"abc","fingerprint":"def","slug":"","remote_url":"","date":"2026-12-25T00:00:00Z","app_version":"0.7.5","tracking":true}"#;
        {
            let file = File::create(&zip_path).expect("create");
            let mut writer = ZipWriter::new(file);
            writer
                .start_file(".git-mgr/archive.json", SimpleFileOptions::default())
                .expect("manifest");
            writer.write_all(manifest.as_bytes()).expect("json");
            writer
                .start_file(".git-mgr/keep/note.txt", SimpleFileOptions::default())
                .expect("note");
            writer.write_all(b"keep-note").expect("bytes");
            writer.finish().expect("finish");
        }
        let dest = tmp.path().join("out");
        extract_archive(&zip_path, &dest).expect("extract");
        assert_eq!(
            fs::read(dest.join(".git-mgr/keep/note.txt")).expect("note"),
            b"keep-note"
        );
        assert!(crate::worktree::mgr_track::enabled(&dest));
        assert!(!dest.join(".git-mgr/github").exists());
    }

    #[test]
    fn collision_sees_an_existing_folder() {
        let tmp = tempfile::tempdir().expect("temp");
        fs::create_dir(tmp.path().join("demo")).expect("dir");
        assert!(restore_name_collides(tmp.path(), "demo"));
        assert!(!restore_name_collides(tmp.path(), "other"));
        assert_eq!(restore_folder_name(Path::new("demo.zip")), "demo");
    }

    #[test]
    fn symlink_entries_become_real_files() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("link.zip");
        {
            let file = File::create(&zip_path).expect("create");
            let mut writer = ZipWriter::new(file);
            writer
                .start_file("keep.txt", SimpleFileOptions::default())
                .expect("file");
            writer.write_all(b"yes").expect("bytes");
            writer
                .add_symlink("alias", "keep.txt", SimpleFileOptions::default())
                .expect("symlink entry");
            writer
                .add_symlink("outside", "../outside.txt", SimpleFileOptions::default())
                .expect("outside");
            writer.finish().expect("finish");
        }
        let dest = tmp.path().join("out");
        let report = extract_archive(&zip_path, &dest).expect("extract");
        let alias = dest.join("alias");
        let meta = fs::symlink_metadata(&alias).expect("alias");
        assert!(meta.is_file());
        assert!(!meta.file_type().is_symlink());
        assert_eq!(fs::read(&alias).expect("bytes"), b"yes");
        assert_eq!(report.skipped_links, vec!["outside".to_string()]);
        assert!(!tmp.path().join("outside.txt").exists());
    }

    #[test]
    fn restore_hidden_for_stem_and_identity_shown_for_zip_only() {
        let archive = ArchiveIdentity {
            folder_name: "demo".to_string(),
            slug: "acme/app".to_string(),
            remote_url: "configured-remote".to_string(),
        };
        assert!(identities_match(
            &archive,
            &WorktreeIdentity {
                folder_name: "demo".to_string(),
                slug: String::new(),
                remote_url: String::new(),
            }
        ));
        assert!(identities_match(
            &archive,
            &WorktreeIdentity {
                folder_name: "renamed".to_string(),
                slug: "acme/app".to_string(),
                remote_url: String::new(),
            }
        ));
        assert!(identities_match(
            &archive,
            &WorktreeIdentity {
                folder_name: "renamed".to_string(),
                slug: String::new(),
                remote_url: "configured-remote".to_string(),
            }
        ));
        assert!(!identities_match(
            &archive,
            &WorktreeIdentity {
                folder_name: "other".to_string(),
                slug: "other/lib".to_string(),
                remote_url: "other-remote".to_string(),
            }
        ));
        assert!(!restore_offered(true));
        assert!(restore_offered(false));

        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let stem = projects.join("demo");
        fs::create_dir(&stem).expect("dir");
        git2::Repository::init(&stem).expect("init");
        assert!(active_worktree_matches(projects, &archive, None));
        assert!(!restore_offered(active_worktree_matches(
            projects, &archive, None
        )));
        let _ = fs::remove_dir_all(&stem);
        let renamed = projects.join("renamed");
        fs::create_dir(&renamed).expect("dir");
        let repo = git2::Repository::init(&renamed).expect("init");
        repo.remote("origin", "configured-remote").expect("remote");
        drop(repo);
        assert!(active_worktree_matches(projects, &archive, None));
        let empty = tempfile::tempdir().expect("empty");
        let zip_only = ArchiveIdentity {
            folder_name: "demo".to_string(),
            slug: String::new(),
            remote_url: String::new(),
        };
        assert!(!active_worktree_matches(empty.path(), &zip_only, None));
        assert!(restore_offered(active_worktree_matches(
            empty.path(),
            &zip_only,
            None
        )));
    }

    #[test]
    fn clash_renames_and_never_overwrites() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let zip_path = projects.join("demo.zip");
        zip_with(&zip_path, "keep.txt", b"new");
        let existing = projects.join("demo");
        fs::create_dir(&existing).expect("dir");
        fs::write(existing.join("stay.txt"), b"keep").expect("stay");
        assert!(restore_name_collides(projects, "demo"));
        assert!(matches!(
            restore_into_projects(&zip_path, projects, "demo"),
            Err(RestoreError::Collision)
        ));
        assert_eq!(fs::read(existing.join("stay.txt")).expect("stay"), b"keep");
        assert!(!existing.join("keep.txt").exists());
        let (dest, _) = restore_into_projects(&zip_path, projects, "demo-restored").expect("new");
        assert_eq!(fs::read(dest.join("keep.txt")).expect("new"), b"new");
        let leftovers: Vec<_> = fs::read_dir(projects)
            .expect("list")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".restore-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn failed_unpack_leaves_no_folder() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let zip_path = projects.join("demo.zip");
        zip_with(&zip_path, "../x", b"no");
        assert!(restore_into_projects(&zip_path, projects, "demo").is_err());
        assert!(!projects.join("demo").exists());
        let leftovers: Vec<_> = fs::read_dir(projects)
            .expect("list")
            .flatten()
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .filter(|name| name.contains(".restore-"))
            .collect();
        assert!(leftovers.is_empty());
    }

    #[test]
    fn relink_only_when_missing_or_mismatched() {
        assert_eq!(relink_need(None, "configured-remote"), RelinkNeed::Missing);
        assert_eq!(
            relink_need(Some("other-remote"), "configured-remote"),
            RelinkNeed::Mismatch
        );
        assert_eq!(
            relink_need(Some("configured-remote.git"), "configured-remote"),
            RelinkNeed::Ready
        );
        assert_eq!(relink_need(None, ""), RelinkNeed::Ready);
        assert!(relink_offered(RelinkNeed::Missing));
        assert!(relink_offered(RelinkNeed::Mismatch));
        assert!(!relink_offered(RelinkNeed::Ready));
    }

    #[test]
    fn origin_is_set_from_the_manifest_url() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = git2::Repository::init(tmp.path()).expect("init");
        {
            let mut config = repo.config().expect("config");
            config.set_str("user.name", "Tester").expect("name");
            config
                .set_str("user.email", "tester@localhost")
                .expect("email");
            std::fs::write(tmp.path().join("keep.txt"), b"yes").expect("file");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("keep.txt")).expect("add");
            let tree_id = index.write_tree().expect("tree");
            let tree = repo.find_tree(tree_id).expect("tree");
            let sig = repo.signature().expect("sig");
            repo.commit(Some("HEAD"), &sig, &sig, "init", &tree, &[])
                .expect("commit");
        }
        drop(repo);
        git::set_origin_and_upstream(tmp.path(), "configured-remote").expect("set");
        let remotes = git::list_remotes(tmp.path()).expect("list");
        assert_eq!(remotes[0].name, "origin");
        assert_eq!(remotes[0].url, "configured-remote");
        let repo = git2::Repository::open(tmp.path()).expect("open");
        let branch = repo.head().expect("head").shorthand().unwrap().to_string();
        let config = repo.config().expect("config");
        assert_eq!(
            config
                .get_string(&format!("branch.{branch}.remote"))
                .expect("remote"),
            "origin"
        );
        assert_eq!(
            config
                .get_string(&format!("branch.{branch}.merge"))
                .expect("merge"),
            format!("refs/heads/{branch}")
        );
        assert!(git::set_origin_and_upstream(tmp.path(), "user:secret@host").is_err());
        let remotes = git::list_remotes(tmp.path()).expect("list");
        assert_eq!(remotes[0].url, "configured-remote");
    }

    #[test]
    fn restore_ui_relinks_locally_and_does_not_touch_github() {
        let src = include_str!("../app/window/library_picker.rs");
        let start = src.find("fn restore_selected_archive").expect("restore");
        let end = src[start..]
            .find("fn delete_selected_archive")
            .expect("after")
            + start;
        let body = &src[start..end];
        assert!(body.contains("restore_into_projects"));
        assert!(body.contains("set_origin_and_upstream"));
        assert!(body.contains("Relink"));
        assert!(body.contains("relink_offered"));
        assert!(!body.contains("remote_delete"));
        assert!(!body.contains("remove_dir"));
    }
}
