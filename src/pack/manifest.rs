//! `.git-mgr/archive.json` inside an archive zip, and freshness against the live tree.
//!
//! The fingerprint is a git blob id of `path\0oid\n` lines. Each line's oid is
//! `Oid::hash_file` of that member's bytes. Paths use `/`. There is no mtime,
//! size, or newline conversion. The walk is the archive membership set, minus
//! `.git/` and this manifest.

use std::collections::BTreeMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use zip::ZipArchive;

use super::membership;
use super::{Body, PackError, Planned};
use crate::git;
use crate::github;
use crate::library::archives;

/// Zip entry. Stored, not deflated. Not part of the fingerprint.
pub const MANIFEST_ZIP_PATH: &str = ".git-mgr/archive.json";

/// Uncompressed cap. Checked before the entry is read.
pub const MANIFEST_ENTRY_CAP: u64 = 64 * 1024;

/// Same string the About dialog shows.
pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

/// What an archive zip recorded.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ArchiveManifest {
    pub head: String,
    pub fingerprint: String,
    pub slug: String,
    pub remote_url: String,
    pub date: String,
    pub app_version: String,
}

/// How the live worktree compares with its archive zip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ArchiveFreshness {
    /// No zip for this repository.
    NotArchived,
    /// HEAD and the fingerprint both match.
    Current,
    /// The zip exists and something does not match, or the manifest cannot be read.
    OutOfDate,
}

/// Visible Archive action names for one freshness state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ArchiveActionLabels {
    /// `win.archive`. Absent when that row is hidden.
    pub archive: Option<&'static str>,
    /// `win.archive-close`. Absent when that row is hidden.
    pub close: Option<&'static str>,
}

#[derive(Debug)]
pub enum ManifestError {
    Io(io::Error),
    Zip(zip::result::ZipError),
    Oversize,
    Unreadable,
}

impl std::fmt::Display for ManifestError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Io(err) => write!(f, "archive manifest failed: {err}"),
            Self::Zip(err) => write!(f, "archive manifest failed: {err}"),
            Self::Oversize => write!(f, "archive manifest is too large"),
            Self::Unreadable => write!(f, "archive manifest is unreadable"),
        }
    }
}

impl From<io::Error> for ManifestError {
    fn from(err: io::Error) -> Self {
        Self::Io(err)
    }
}

impl From<zip::result::ZipError> for ManifestError {
    fn from(err: zip::result::ZipError) -> Self {
        Self::Zip(err)
    }
}

/// Badge text for the three states.
#[must_use]
pub fn badge_text(state: ArchiveFreshness) -> &'static str {
    match state {
        ArchiveFreshness::NotArchived => "Not archived",
        ArchiveFreshness::Current => "Current",
        ArchiveFreshness::OutOfDate => "Out of date",
    }
}

/// First archive. The zip stays on this computer.
pub const ARCHIVE_FIRST_LABEL: &str = "Archive locally";
/// An existing zip is out of date.
pub const ARCHIVE_UPDATE_LABEL: &str = "Update Archive";
/// Tooltip for [`ARCHIVE_FIRST_LABEL`]. The card and the menu share it.
pub const ARCHIVE_FIRST_TOOLTIP: &str = "Write this repository to a zip in the archives folder";
/// Tooltip for [`ARCHIVE_UPDATE_LABEL`]. The card and the menu share it.
pub const ARCHIVE_UPDATE_TOOLTIP: &str = "Rewrite this repository's out-of-date zip";

/// Not archived keeps [`ARCHIVE_FIRST_LABEL`] and Archive & Close.
/// Current keeps Close Repository. Out of date keeps [`ARCHIVE_UPDATE_LABEL`]
/// and Close Repository.
#[must_use]
pub fn action_labels(state: ArchiveFreshness) -> ArchiveActionLabels {
    match state {
        ArchiveFreshness::NotArchived => ArchiveActionLabels {
            archive: Some(ARCHIVE_FIRST_LABEL),
            close: Some("Archive & Close"),
        },
        ArchiveFreshness::Current => ArchiveActionLabels {
            archive: None,
            close: Some("Close Repository"),
        },
        ArchiveFreshness::OutOfDate => ArchiveActionLabels {
            archive: Some(ARCHIVE_UPDATE_LABEL),
            close: Some("Close Repository"),
        },
    }
}

/// No zip is not archived. A missing manifest is out of date. Both fields must match.
#[must_use]
pub fn freshness(
    zip_present: bool,
    manifest: Option<&ArchiveManifest>,
    head: &str,
    fingerprint: &str,
) -> ArchiveFreshness {
    if !zip_present {
        return ArchiveFreshness::NotArchived;
    }
    let Some(manifest) = manifest else {
        return ArchiveFreshness::OutOfDate;
    };
    if manifest.head == head && manifest.fingerprint == fingerprint {
        ArchiveFreshness::Current
    } else {
        ArchiveFreshness::OutOfDate
    }
}

/// `{projects}/archives/{name}.zip` against the live worktree. Never panics.
#[must_use]
pub fn classify(workdir: &Path, projects: &Path) -> ArchiveFreshness {
    let zip = archives::archives_dir(projects).join(super::export_archive_name(workdir));
    if !zip.is_file() {
        return ArchiveFreshness::NotArchived;
    }
    let Ok(manifest) = read_manifest(&zip) else {
        return ArchiveFreshness::OutOfDate;
    };
    let Ok(repo) = git::open_repository(workdir) else {
        return ArchiveFreshness::OutOfDate;
    };
    let Ok(fingerprint) = live_fingerprint(workdir) else {
        return ArchiveFreshness::OutOfDate;
    };
    freshness(true, Some(&manifest), &head_sha(&repo), &fingerprint)
}

/// List-row check. The zip's recorded HEAD matches this repository, and the
/// work state is clean. No content fingerprint.
#[must_use]
pub fn fast_current(workdir: &Path, projects: &Path, work: crate::library::NeedsWorkHint) -> bool {
    if work != crate::library::NeedsWorkHint::Clean {
        return false;
    }
    let zip = archives::archives_dir(projects).join(super::export_archive_name(workdir));
    if !zip.is_file() {
        return false;
    }
    let Ok(manifest) = read_manifest(&zip) else {
        return false;
    };
    let Ok(repo) = git::open_repository(workdir) else {
        return false;
    };
    manifest.head == head_sha(&repo)
}

/// Read `.git-mgr/archive.json`. An oversize entry is refused before its bytes are read.
pub fn read_manifest(zip_path: &Path) -> Result<ArchiveManifest, ManifestError> {
    let file = File::open(zip_path)?;
    let mut archive = ZipArchive::new(file)?;
    let mut entry = archive.by_name(MANIFEST_ZIP_PATH)?;
    if entry.size() > MANIFEST_ENTRY_CAP {
        return Err(ManifestError::Oversize);
    }
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf)?;
    if (buf.len() as u64) > MANIFEST_ENTRY_CAP {
        return Err(ManifestError::Oversize);
    }
    parse_manifest(&buf)
}

/// Manifest for one pack. `fingerprint` is the membership hash already computed.
pub(crate) fn compose(
    workdir: &Path,
    repo: &git2::Repository,
    fingerprint: &str,
) -> ArchiveManifest {
    let (slug, remote_url) = slug_and_remote(workdir);
    let unix = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_secs())
        .unwrap_or(0);
    ArchiveManifest {
        head: head_sha(repo),
        fingerprint: fingerprint.to_string(),
        slug,
        remote_url,
        date: format_utc(unix),
        app_version: APP_VERSION.to_string(),
    }
}

pub(crate) fn to_json(manifest: &ArchiveManifest) -> Result<String, PackError> {
    let body = serde_json::json!({
        "head": manifest.head,
        "fingerprint": manifest.fingerprint,
        "slug": manifest.slug,
        "remote_url": manifest.remote_url,
        "date": manifest.date,
        "app_version": manifest.app_version,
    });
    serde_json::to_string(&body)
        .map_err(|err| PackError::Io(io::Error::new(io::ErrorKind::InvalidData, err.to_string())))
}

/// Fingerprint of the files [`membership::collect`] would pack.
pub fn live_fingerprint(workdir: &Path) -> Result<String, PackError> {
    let repo = git::open_repository(workdir)?;
    let (planned, _) = membership::collect(workdir, &repo, Path::new(""))?;
    fingerprint_of(&planned)
}

pub(crate) fn fingerprint_of(planned: &BTreeMap<String, Planned>) -> Result<String, PackError> {
    let mut rows = Vec::new();
    for (path, planned) in planned {
        let norm = normalize_rel(path);
        if skip_member(&norm) {
            continue;
        }
        let Body::File(disk) = &planned.body else {
            continue;
        };
        let oid = git2::Oid::hash_file(git2::ObjectType::Blob, disk)?;
        rows.push((norm, oid.to_string()));
    }
    fingerprint_rows(&rows).map_err(PackError::from)
}

/// Sort `path` + blob id lines and hash them. `\` and `/` are the same path.
pub fn fingerprint_rows(rows: &[(String, String)]) -> Result<String, git2::Error> {
    let mut norm: Vec<(String, &str)> = rows
        .iter()
        .map(|(path, oid)| (normalize_rel(path), oid.as_str()))
        .collect();
    norm.sort_by(|left, right| left.0.cmp(&right.0));
    let mut body = Vec::new();
    for (path, oid) in &norm {
        body.extend(path.as_bytes());
        body.push(0);
        body.extend(oid.as_bytes());
        body.push(b'\n');
    }
    Ok(git2::Oid::hash_object(git2::ObjectType::Blob, &body)?.to_string())
}

fn skip_member(path: &str) -> bool {
    path == MANIFEST_ZIP_PATH || path == ".git" || path.starts_with(".git/")
}

fn normalize_rel(path: &str) -> String {
    path.replace('\\', "/")
}

fn head_sha(repo: &git2::Repository) -> String {
    repo.head()
        .ok()
        .and_then(|head| head.target())
        .map(|oid| oid.to_string())
        .unwrap_or_default()
}

fn slug_and_remote(workdir: &Path) -> (String, String) {
    let Ok(remotes) = git::list_remotes(workdir) else {
        return (String::new(), String::new());
    };
    let prefer = git::default_remote_name(&remotes);
    let slug = github::github_repo_from_remotes(
        remotes
            .iter()
            .map(|remote| (remote.name.as_str(), remote.url.as_str())),
        prefer,
    )
    .map(|repo| repo.slug())
    .unwrap_or_default();
    let url = remotes
        .iter()
        .find(|remote| Some(remote.name.as_str()) == prefer)
        .or(remotes.first())
        .map(|remote| public_remote_url(&remote.url))
        .unwrap_or_default();
    (slug, url)
}

/// Drop userinfo and refuse values that look like a token.
#[must_use]
pub fn public_remote_url(url: &str) -> String {
    if url.chars().any(char::is_control) || value_is_secret(url) {
        return String::new();
    }
    let Some((scheme, rest)) = url.split_once("://") else {
        return url.to_string();
    };
    let hostpath = match rest.split_once('@') {
        Some((userinfo, host))
            if !userinfo.contains('/') && (userinfo.contains(':') || value_is_secret(userinfo)) =>
        {
            host
        }
        _ => rest,
    };
    let cleaned = format!("{scheme}://{hostpath}");
    if value_is_secret(&cleaned) {
        String::new()
    } else {
        cleaned
    }
}

fn value_is_secret(value: &str) -> bool {
    let lower = value.to_ascii_lowercase();
    lower.contains("x-access-token")
        || lower.contains("bearer ")
        || lower.contains("authorization:")
        || value.contains("ghp_")
        || value.contains("gho_")
        || value.contains("github_pat_")
        || value.contains("glpat-")
}

fn parse_manifest(buf: &[u8]) -> Result<ArchiveManifest, ManifestError> {
    let text = std::str::from_utf8(buf).map_err(|_| ManifestError::Unreadable)?;
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| ManifestError::Unreadable)?;
    let field = |name: &str| {
        value
            .get(name)
            .and_then(|item| item.as_str())
            .map(str::to_string)
    };
    Ok(ArchiveManifest {
        head: field("head").ok_or(ManifestError::Unreadable)?,
        fingerprint: field("fingerprint").ok_or(ManifestError::Unreadable)?,
        slug: field("slug").ok_or(ManifestError::Unreadable)?,
        remote_url: field("remote_url").ok_or(ManifestError::Unreadable)?,
        date: field("date").ok_or(ManifestError::Unreadable)?,
        app_version: field("app_version").ok_or(ManifestError::Unreadable)?,
    })
}

/// `YYYY-MM-DDTHH:MM:SSZ` from Unix seconds.
#[must_use]
pub fn format_utc(unix: u64) -> String {
    let days = (unix / 86_400) as i64;
    let tod = unix % 86_400;
    let hour = tod / 3_600;
    let minute = (tod % 3_600) / 60;
    let second = tod % 60;
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Howard Hinnant civil_from_days. `days` is Unix days.
fn civil_from_days(days: i64) -> (i32, u32, u32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = (z - era * 146_097) as u64;
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { y + 1 } else { y };
    (year as i32, month as u32, day as u32)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn sample(head: &str, fingerprint: &str) -> ArchiveManifest {
        ArchiveManifest {
            head: head.to_string(),
            fingerprint: fingerprint.to_string(),
            slug: "acme/app".to_string(),
            remote_url: "ssh://example.invalid/acme/app.git".to_string(),
            date: "2026-10-06T00:00:00Z".to_string(),
            app_version: APP_VERSION.to_string(),
        }
    }

    #[test]
    fn manifest_round_trip() {
        let manifest = sample("abc", "def");
        let json = to_json(&manifest).expect("json");
        let file = tempfile::NamedTempFile::new().expect("temp");
        {
            let mut writer = zip::ZipWriter::new(File::create(file.path()).expect("create"));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file(MANIFEST_ZIP_PATH, opts).expect("start");
            use std::io::Write;
            writer.write_all(json.as_bytes()).expect("write");
            writer.finish().expect("finish");
        }
        let read = read_manifest(file.path()).expect("read");
        assert_eq!(read, manifest);
    }

    fn quiet_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let hooks = dir.join(".git").join("hooks-disabled");
        std::fs::create_dir_all(&hooks).expect("hooks");
        let mut config = repo.config().expect("config");
        if let Some(path) = hooks.to_str() {
            let _ = config.set_str("core.hooksPath", path);
        }
        let _ = config.set_str("user.name", "Tester");
        let _ = config.set_str("user.email", "tester@invalid");
        repo
    }

    fn commit_note(repo: &git2::Repository) -> String {
        let work = repo.workdir().expect("work");
        std::fs::write(work.join("note.txt"), b"one\n").expect("note");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("note.txt")).expect("stage");
        index.write().expect("index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find");
        let sig = git2::Signature::now("Tester", "tester@invalid").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "note", &tree, &[])
            .expect("commit")
            .to_string()
    }

    fn write_head_zip(path: &Path, head: &str) {
        let json = serde_json::json!({
            "head": head,
            "fingerprint": "not-used",
            "slug": "acme/app",
            "remote_url": "",
            "date": "2026-10-09T00:00:00Z",
            "app_version": APP_VERSION,
        });
        let mut writer = zip::ZipWriter::new(File::create(path).expect("create"));
        let opts = zip::write::SimpleFileOptions::default();
        writer.start_file(MANIFEST_ZIP_PATH, opts).expect("start");
        use std::io::Write;
        writer
            .write_all(json.to_string().as_bytes())
            .expect("write");
        writer.finish().expect("finish");
    }

    #[test]
    fn fast_current() {
        use crate::library::NeedsWorkHint;
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path().join("projects");
        let repo_dir = tmp.path().join("demo");
        std::fs::create_dir(&repo_dir).expect("repo");
        let repo = quiet_repo(&repo_dir);
        let head = commit_note(&repo);
        assert!(
            !super::fast_current(&repo_dir, &projects, NeedsWorkHint::Clean),
            "a missing zip is not current"
        );
        let zip_dir = archives::ensure_archives_dir(&projects).expect("archives");
        let zip = zip_dir.join(super::super::export_archive_name(&repo_dir));
        write_head_zip(&zip, "0123456789abcdef0123456789abcdef01234567");
        assert!(
            !super::fast_current(&repo_dir, &projects, NeedsWorkHint::Clean),
            "a different HEAD is not current"
        );
        write_head_zip(&zip, &head);
        assert!(
            super::fast_current(&repo_dir, &projects, NeedsWorkHint::Clean),
            "matching HEAD and a clean tree is current"
        );
        std::fs::write(repo_dir.join("dirty.txt"), b"x").expect("dirty");
        assert!(
            !super::fast_current(&repo_dir, &projects, NeedsWorkHint::Dirty),
            "uncommitted changes are not current"
        );
    }

    #[test]
    fn freshness_matrix() {
        let manifest = sample("aaa", "bbb");
        assert_eq!(
            freshness(false, None, "aaa", "bbb"),
            ArchiveFreshness::NotArchived
        );
        assert_eq!(
            freshness(false, Some(&manifest), "aaa", "bbb"),
            ArchiveFreshness::NotArchived
        );
        assert_eq!(
            freshness(true, Some(&manifest), "aaa", "bbb"),
            ArchiveFreshness::Current
        );
        assert_eq!(
            freshness(true, Some(&manifest), "zzz", "bbb"),
            ArchiveFreshness::OutOfDate
        );
        assert_eq!(
            freshness(true, Some(&manifest), "aaa", "zzz"),
            ArchiveFreshness::OutOfDate
        );
        assert_eq!(
            freshness(true, None, "aaa", "bbb"),
            ArchiveFreshness::OutOfDate
        );
    }

    #[test]
    fn corrupt_manifest_is_out_of_date() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path().join("projects");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        std::fs::write(repo.join("keep.txt"), b"one").expect("file");
        let zip_dir = archives::ensure_archives_dir(&projects).expect("archives");
        let zip = zip_dir.join(super::super::export_archive_name(&repo));
        {
            let mut writer = zip::ZipWriter::new(File::create(&zip).expect("create"));
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file(MANIFEST_ZIP_PATH, opts).expect("start");
            use std::io::Write;
            writer.write_all(b"{").expect("write");
            writer.finish().expect("finish");
        }
        assert_eq!(classify(&repo, &projects), ArchiveFreshness::OutOfDate);
        assert!(read_manifest(&zip).is_err());
    }

    #[test]
    fn missing_manifest_inside_a_zip_is_out_of_date() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path().join("projects");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        let zip_dir = archives::ensure_archives_dir(&projects).expect("archives");
        let zip = zip_dir.join(super::super::export_archive_name(&repo));
        {
            let mut writer = zip::ZipWriter::new(File::create(&zip).expect("create"));
            let opts = zip::write::SimpleFileOptions::default();
            writer.start_file("keep.txt", opts).expect("start");
            use std::io::Write;
            writer.write_all(b"one").expect("write");
            writer.finish().expect("finish");
        }
        assert_eq!(classify(&repo, &projects), ArchiveFreshness::OutOfDate);
    }

    #[test]
    fn oversize_manifest_is_refused_before_use() {
        let tmp = tempfile::tempdir().expect("temp");
        let zip = tmp.path().join("big.zip");
        {
            let mut writer = zip::ZipWriter::new(File::create(&zip).expect("create"));
            let opts = zip::write::SimpleFileOptions::default()
                .compression_method(zip::CompressionMethod::Stored);
            writer.start_file(MANIFEST_ZIP_PATH, opts).expect("start");
            use std::io::Write;
            let big = vec![b' '; (MANIFEST_ENTRY_CAP as usize) + 1];
            writer.write_all(&big).expect("write");
            writer.finish().expect("finish");
        }
        match read_manifest(&zip) {
            Err(ManifestError::Oversize) => {}
            other => panic!("expected oversize, got {other:?}"),
        }
    }

    #[test]
    fn path_separators_do_not_change_the_fingerprint() {
        let oid = "0123456789abcdef0123456789abcdef01234567".to_string();
        let slash = fingerprint_rows(&[("a/b.txt".to_string(), oid.clone())]).expect("slash");
        let back = fingerprint_rows(&[("a\\b.txt".to_string(), oid)]).expect("back");
        assert_eq!(slash, back);
        let swapped = fingerprint_rows(&[
            ("b.txt".to_string(), "bbbb".to_string()),
            ("a.txt".to_string(), "aaaa".to_string()),
        ])
        .expect("order");
        let ordered = fingerprint_rows(&[
            ("a.txt".to_string(), "aaaa".to_string()),
            ("b.txt".to_string(), "bbbb".to_string()),
        ])
        .expect("ordered");
        assert_eq!(swapped, ordered);
    }

    #[test]
    fn labels_follow_the_three_states() {
        assert_eq!(
            action_labels(ArchiveFreshness::NotArchived),
            ArchiveActionLabels {
                archive: Some(ARCHIVE_FIRST_LABEL),
                close: Some("Archive & Close"),
            }
        );
        assert_eq!(
            action_labels(ArchiveFreshness::Current),
            ArchiveActionLabels {
                archive: None,
                close: Some("Close Repository"),
            }
        );
        assert_eq!(
            action_labels(ArchiveFreshness::OutOfDate),
            ArchiveActionLabels {
                archive: Some("Update Archive"),
                close: Some("Close Repository"),
            }
        );
        assert_eq!(badge_text(ArchiveFreshness::NotArchived), "Not archived");
        assert_eq!(badge_text(ArchiveFreshness::Current), "Current");
        assert_eq!(badge_text(ArchiveFreshness::OutOfDate), "Out of date");
    }

    #[test]
    fn public_remote_url_drops_userinfo_and_tokens() {
        assert_eq!(
            public_remote_url("ssh://user:secret@example.invalid/acme/app.git"),
            "ssh://example.invalid/acme/app.git"
        );
        assert!(public_remote_url("ssh://user:ghp_example@example.invalid/a.git").is_empty());
        assert_eq!(
            public_remote_url("ssh://example.invalid/acme/app.git"),
            "ssh://example.invalid/acme/app.git"
        );
        assert_eq!(
            public_remote_url("https://user:token@example.invalid/acme/app.git"),
            "https://example.invalid/acme/app.git"
        );
    }

    #[test]
    fn utc_epoch_formats_without_a_clock_crate() {
        assert_eq!(format_utc(0), "1970-01-01T00:00:00Z");
        assert_eq!(format_utc(86_400), "1970-01-02T00:00:00Z");
    }

    #[test]
    fn touching_a_file_stays_current_and_one_byte_does_not() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        let file = repo.join("keep.txt");
        std::fs::write(&file, b"one").expect("file");
        let projects = tmp.path().join("projects");
        let zip = crate::library::archive_write::write_verified_archive(&repo, &projects)
            .expect("archive");
        let manifest = read_manifest(&zip).expect("manifest");
        assert!(!manifest.fingerprint.is_empty());
        assert_eq!(manifest.app_version, APP_VERSION);
        assert!(manifest.date.ends_with('Z'));
        assert!(manifest.date.contains('T'));
        {
            let mut archive = ZipArchive::new(File::open(&zip).expect("open")).expect("zip");
            let entry = archive.by_name(MANIFEST_ZIP_PATH).expect("entry");
            assert_eq!(entry.compression(), zip::CompressionMethod::Stored);
            assert!(entry.size() <= MANIFEST_ENTRY_CAP);
        }
        assert_eq!(classify(&repo, &projects), ArchiveFreshness::Current);
        let opened = File::options().write(true).open(&file).expect("open");
        opened
            .set_modified(SystemTime::now() + std::time::Duration::from_secs(90))
            .expect("mtime");
        drop(opened);
        assert_eq!(
            classify(&repo, &projects),
            ArchiveFreshness::Current,
            "mtime is not part of the fingerprint"
        );
        std::fs::write(&file, b"onz").expect("byte");
        assert_eq!(classify(&repo, &projects), ArchiveFreshness::OutOfDate);
        let _ = std::fs::remove_file(&zip);
        assert_eq!(classify(&repo, &projects), ArchiveFreshness::NotArchived);
    }

    #[test]
    fn export_pack_omits_the_archive_manifest() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = tmp.path().join("demo");
        std::fs::create_dir(&repo).expect("repo");
        git2::Repository::init(&repo).expect("init");
        std::fs::write(repo.join("keep.txt"), b"one").expect("file");
        let dest = tmp.path().join("out.zip");
        let staged = super::super::stage_worktree(&repo, &dest).expect("stage");
        let mut archive =
            ZipArchive::new(File::open(staged.staged_path()).expect("open")).expect("zip");
        assert!(archive.by_name(MANIFEST_ZIP_PATH).is_err());
    }
}
