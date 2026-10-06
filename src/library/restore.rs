//! Restore an archive zip under the projects folder.
//!
//! Entry names stay jailed. Absolute names, `..`, backslashes, and Windows
//! reserved names are refused. Symlink entries are skipped and counted.
//! Nothing in this module creates a symlink.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use zip::ZipArchive;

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
    Collision(String),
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
            Self::Collision(name) => write!(f, "a folder named {name} already exists"),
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
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index)?;
        let name = entry.name().to_string();
        if is_symlink_mode(entry.unix_mode()) {
            if let Some(rel) = safe_log_name(&name) {
                skipped_links.push(rel);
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
    Ok(RestoreReport {
        restored,
        skipped_links,
    })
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
    fn symlink_entries_are_skipped_and_not_created() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("link.zip");
        {
            let file = File::create(&zip_path).expect("create");
            let mut writer = ZipWriter::new(file);
            writer
                .add_symlink("alias", "target", SimpleFileOptions::default())
                .expect("symlink entry");
            writer
                .start_file("keep.txt", SimpleFileOptions::default())
                .expect("file");
            writer.write_all(b"yes").expect("bytes");
            writer.finish().expect("finish");
        }
        let dest = tmp.path().join("out");
        let report = extract_archive(&zip_path, &dest).expect("extract");
        assert_eq!(report.skipped_links, vec!["alias".to_string()]);
        assert!(!dest.join("alias").exists());
        assert_eq!(fs::read(dest.join("keep.txt")).expect("keep"), b"yes");
    }
}
