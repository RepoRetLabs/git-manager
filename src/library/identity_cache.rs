//! App-global identity cache for archive zips.
//!
//! One JSON file per key under the platform cache directory. The key is the
//! zip realpath, mtime, size, and a version stamp. Essentials are read with
//! `ZipArchive::by_name`. An entry larger than the cap is refused before its
//! bytes are read. There is no sidecar next to the zip.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use zip::ZipArchive;

use crate::worktree::data::{LOCAL_ABOUT_REL, REPO_ICON_README_REL, REPO_ICON_REL};
use crate::worktree::mgr::GIT_MGR_DIR;

/// Bump when the cached JSON shape changes.
pub const IDENTITY_CACHE_VERSION: u32 = 1;

/// Uncompressed size cap for one essentials entry. Checked before reading.
pub const IDENTITY_ENTRY_CAP: u64 = 256 * 1024;

/// Cached public identity. No tokens.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveIdentity {
    pub name: String,
    pub description: String,
    pub readme: String,
    pub icon_svg: Option<String>,
}

#[derive(Debug)]
pub enum IdentityError {
    Io(io::Error),
    Zip(zip::result::ZipError),
    Oversize,
    NotJson,
}

impl std::fmt::Display for IdentityError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "archive identity failed: {err}"),
            Self::Zip(err) => write!(f, "archive identity failed: {err}"),
            Self::Oversize => write!(f, "archive identity entry is too large"),
            Self::NotJson => write!(f, "archive identity cache is unreadable"),
        }
    }
}

impl From<io::Error> for IdentityError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<zip::result::ZipError> for IdentityError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err)
    }
}

/// `{user cache}/git-manager/archive-identity`.
#[must_use]
pub fn platform_identity_cache_dir() -> PathBuf {
    glib::user_cache_dir()
        .join("git-manager")
        .join("archive-identity")
}

/// Filename key. Changes when mtime, size, or the version stamp changes.
#[must_use]
pub fn identity_cache_key(realpath: &Path, mtime_secs: u64, size: u64) -> String {
    format!(
        "v{IDENTITY_CACHE_VERSION}-{:016x}-{mtime_secs}-{size}",
        path_hash(realpath)
    )
}

/// Load identity, reading the zip only when the cache key is missing.
pub fn load_identity(zip_path: &Path, cache_root: &Path) -> Result<ArchiveIdentity, IdentityError> {
    let canon = fs::canonicalize(zip_path)?;
    let meta = fs::metadata(&canon)?;
    let mtime = meta
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    let key = identity_cache_key(&canon, mtime, meta.len());
    let cached = cache_root.join(format!("{key}.json"));
    if cached.is_file() {
        if let Ok(identity) = read_cache_json(&cached) {
            return Ok(identity);
        }
    }
    let identity = read_zip_essentials(&canon)?;
    fs::create_dir_all(cache_root)?;
    write_cache_json(&cached, &identity)?;
    Ok(identity)
}

/// Sequential load. One zip at a time.
#[cfg(test)]
pub fn load_identities(
    zips: &[PathBuf],
    cache_root: &Path,
) -> Vec<Result<ArchiveIdentity, IdentityError>> {
    zips.iter()
        .map(|zip| load_identity(zip, cache_root))
        .collect()
}

/// True when an uncompressed entry may be read.
#[cfg(test)]
#[must_use]
pub fn entry_within_cap(uncompressed: u64) -> bool {
    uncompressed <= IDENTITY_ENTRY_CAP
}

fn read_zip_essentials(path: &Path) -> Result<ArchiveIdentity, IdentityError> {
    let file = File::open(path)?;
    let mut archive = ZipArchive::new(file)?;
    let about = read_capped_entry(&mut archive, &zip_data(LOCAL_ABOUT_REL), IDENTITY_ENTRY_CAP)?;
    let readme = read_capped_entry(
        &mut archive,
        &zip_data(REPO_ICON_README_REL),
        IDENTITY_ENTRY_CAP,
    )?;
    let icon = read_capped_entry(&mut archive, &zip_data(REPO_ICON_REL), IDENTITY_ENTRY_CAP)?;
    let description = about
        .as_deref()
        .and_then(description_from_about)
        .unwrap_or_default();
    let name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("archive")
        .to_string();
    Ok(ArchiveIdentity {
        name,
        description,
        readme: readme.unwrap_or_default(),
        icon_svg: icon,
    })
}

fn zip_data(rel: &str) -> String {
    format!("{GIT_MGR_DIR}/{rel}")
}

fn read_capped_entry<R: Read + io::Seek>(
    archive: &mut ZipArchive<R>,
    name: &str,
    cap: u64,
) -> Result<Option<String>, IdentityError> {
    let mut entry = match archive.by_name(name) {
        Ok(entry) => entry,
        Err(zip::result::ZipError::FileNotFound) => return Ok(None),
        Err(err) => return Err(err.into()),
    };
    if entry.size() > cap {
        return Err(IdentityError::Oversize);
    }
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    if (buf.len() as u64) > cap {
        return Err(IdentityError::Oversize);
    }
    Ok(Some(String::from_utf8_lossy(&buf).into_owned()))
}

fn description_from_about(text: &str) -> Option<String> {
    let value = serde_json::from_str::<serde_json::Value>(text).ok()?;
    value
        .get("description")
        .and_then(|item| item.as_str())
        .map(str::to_string)
}

fn write_cache_json(path: &Path, identity: &ArchiveIdentity) -> Result<(), IdentityError> {
    let body = serde_json::json!({
        "version": IDENTITY_CACHE_VERSION,
        "name": identity.name,
        "description": identity.description,
        "readme": identity.readme,
        "icon_svg": identity.icon_svg,
    });
    let text = serde_json::to_string(&body).map_err(|_| IdentityError::NotJson)?;
    fs::write(path, text)?;
    Ok(())
}

fn read_cache_json(path: &Path) -> Result<ArchiveIdentity, IdentityError> {
    let text = fs::read_to_string(path)?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|_| IdentityError::NotJson)?;
    if value.get("version").and_then(|item| item.as_u64())
        != Some(u64::from(IDENTITY_CACHE_VERSION))
    {
        return Err(IdentityError::NotJson);
    }
    let icon = value
        .get("icon_svg")
        .and_then(|item| item.as_str())
        .map(str::to_string);
    Ok(ArchiveIdentity {
        name: value
            .get("name")
            .and_then(|item| item.as_str())
            .unwrap_or("archive")
            .to_string(),
        description: value
            .get("description")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string(),
        readme: value
            .get("readme")
            .and_then(|item| item.as_str())
            .unwrap_or("")
            .to_string(),
        icon_svg: icon,
    })
}

fn path_hash(path: &Path) -> u64 {
    let mut hash = 0xcbf29ce484222325u64;
    for byte in path.to_string_lossy().as_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use zip::write::SimpleFileOptions;
    use zip::CompressionMethod;
    use zip::ZipWriter;

    fn write_zip(path: &Path, about: &str, huge: bool) {
        let file = File::create(path).expect("create");
        let mut writer = ZipWriter::new(file);
        let stored = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
        let about_name = format!("{GIT_MGR_DIR}/{LOCAL_ABOUT_REL}");
        writer.start_file(about_name, stored).expect("about");
        if huge {
            writer
                .write_all(&vec![b'a'; (IDENTITY_ENTRY_CAP as usize) + 8])
                .expect("huge");
        } else {
            writer.write_all(about.as_bytes()).expect("about bytes");
        }
        writer.finish().expect("finish");
    }

    #[test]
    fn cache_key_changes_with_mtime_and_size() {
        let path = Path::new("/tmp/repo.zip");
        let first = identity_cache_key(path, 10, 100);
        let mtime = identity_cache_key(path, 11, 100);
        let size = identity_cache_key(path, 10, 101);
        assert_ne!(first, mtime);
        assert_ne!(first, size);
        assert!(first.starts_with(&format!("v{IDENTITY_CACHE_VERSION}-")));
    }

    #[test]
    fn miss_loads_essentials_and_second_read_uses_cache() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("demo.zip");
        write_zip(&zip_path, "{\"description\":\"Hello archive\"}", false);
        let cache = tmp.path().join("cache");
        let loaded = load_identity(&zip_path, &cache).expect("load");
        assert_eq!(loaded.name, "demo");
        assert_eq!(loaded.description, "Hello archive");
        assert_eq!(fs::read_dir(&cache).expect("cache").count(), 1);
        let again = load_identity(&zip_path, &cache).expect("hit");
        assert_eq!(again, loaded);
    }

    #[test]
    fn oversize_entry_is_refused_before_accept() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip_path = tmp.path().join("big.zip");
        write_zip(&zip_path, "", true);
        let err = load_identity(&zip_path, &tmp.path().join("cache")).expect_err("cap");
        assert!(matches!(err, IdentityError::Oversize));
        assert!(!entry_within_cap(IDENTITY_ENTRY_CAP + 1));
        assert!(entry_within_cap(IDENTITY_ENTRY_CAP));
    }

    #[test]
    fn bulk_import_is_sequential() {
        let tmp = tempfile::tempdir().expect("temp");
        let first = tmp.path().join("a.zip");
        let second = tmp.path().join("b.zip");
        write_zip(&first, "{\"description\":\"A\"}", false);
        write_zip(&second, "{\"description\":\"B\"}", false);
        let loaded = load_identities(&[first, second], &tmp.path().join("cache"));
        assert_eq!(loaded.len(), 2);
        assert_eq!(loaded[0].as_ref().expect("a").description, "A");
        assert_eq!(loaded[1].as_ref().expect("b").description, "B");
    }
}
