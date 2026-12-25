//! Zip one file or folder beside itself. The library archive writer is not used.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use super::workdir::{self, WorkdirError};

/// Hidden sibling suffix. The Files list does not show this name.
pub const PARTIAL_SUFFIX: &str = ".gm-partial";

/// A file name that ends in `.zip`, in any case. `.zip` alone does not count.
#[must_use]
pub fn is_zip_name(path: &Path) -> bool {
    zip_stem(path).is_some()
}

fn zip_stem(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_str()?;
    let (stem, ext) = name.rsplit_once('.')?;
    if stem.is_empty() || stem == "." || stem == ".." || !ext.eq_ignore_ascii_case("zip") {
        return None;
    }
    Some(stem.to_string())
}

const BODY_INTRO: &str = "The zip is saved next to this item.";

/// Why Compress does not open the name prompt.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SourceBlock {
    OutsideLink,
    GitFolder,
    Missing,
}

/// Why the typed name is not reserved.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum NameFault {
    Empty,
    Path,
    Reserved,
    IsSource,
    Exists { name: String },
    InsideSource,
}

/// Reserved output and the hidden partial beside it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Reserved {
    pub dest_rel: PathBuf,
    pub temp_rel: PathBuf,
}

/// Bytes the row bar and the preview card read.
#[derive(Clone, Copy, Debug)]
pub struct Progress {
    pub known: bool,
    pub total: u64,
    pub read: u64,
    pub zip_bytes: u64,
    pub writing: bool,
    pub write_at: Option<Instant>,
}

impl Default for Progress {
    fn default() -> Self {
        Self {
            known: false,
            total: 0,
            read: 0,
            zip_bytes: 0,
            writing: false,
            write_at: None,
        }
    }
}

/// The worker stopped before the reserved name became a finished zip.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Stop {
    Canceled { partial_left: bool },
    Failed { message: String, partial_left: bool },
}

#[derive(Clone, Debug)]
enum Planned {
    Dir(String),
    File {
        zip_path: String,
        abs: PathBuf,
        len: u64,
    },
    Link {
        zip_path: String,
        target: String,
    },
}

#[must_use]
pub fn is_partial_name(name: &str) -> bool {
    name.ends_with(PARTIAL_SUFFIX)
}

#[must_use]
pub fn prompt_intro() -> &'static str {
    BODY_INTRO
}

#[must_use]
pub fn source_block_toast(block: SourceBlock) -> &'static str {
    match block {
        SourceBlock::OutsideLink => "That link points outside this repository.",
        SourceBlock::GitFolder => "That folder is not compressed.",
        SourceBlock::Missing => "Could not compress: not found.",
    }
}

#[must_use]
pub fn name_fault_body(fault: &NameFault) -> String {
    match fault {
        NameFault::Empty => "Type a file name.".to_string(),
        NameFault::Path => "Use a file name, not a path.".to_string(),
        NameFault::Reserved => "That name is not allowed.".to_string(),
        NameFault::IsSource => "That name is the item you are compressing.".to_string(),
        NameFault::Exists { name } => format!("Something named {name} is already there."),
        NameFault::InsideSource => {
            "The zip has to sit next to the folder, not inside it.".to_string()
        }
    }
}

/// `<basename>.zip` for the prompt. A name that already ends in `.zip` stays.
#[must_use]
pub fn default_zip_name(source: &Path) -> String {
    let base = source
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("archive");
    ensure_zip_suffix(base)
}

/// `None` when the selection can be compressed.
#[must_use]
pub fn source_block(root: &Path, rel: &Path) -> Option<SourceBlock> {
    if rel.as_os_str().is_empty() {
        return Some(SourceBlock::Missing);
    }
    let joined = root.join(rel);
    let meta = match fs::symlink_metadata(&joined) {
        Ok(meta) => meta,
        Err(_) => return Some(SourceBlock::Missing),
    };
    if meta.file_type().is_symlink() {
        return match link_stays_inside(root, &joined) {
            Some(_) => None,
            None => Some(SourceBlock::OutsideLink),
        };
    }
    match workdir::jail_abs(root, rel) {
        Ok(_) => None,
        Err(WorkdirError::GitDir) => Some(SourceBlock::GitFolder),
        Err(WorkdirError::NotFound) => Some(SourceBlock::Missing),
        Err(WorkdirError::Outside) => Some(SourceBlock::OutsideLink),
        Err(_) => Some(SourceBlock::Missing),
    }
}

/// Check the typed name. This does not create the file.
pub fn accept_name(root: &Path, source_rel: &Path, raw: &str) -> Result<Reserved, NameFault> {
    let name = normalize_zip_name(raw)?;
    let parent = source_rel.parent().unwrap_or(Path::new(""));
    let dest_rel = if parent.as_os_str().is_empty() {
        PathBuf::from(&name)
    } else {
        parent.join(&name)
    };
    if dest_rel == source_rel {
        return Err(NameFault::IsSource);
    }
    if source_is_dir(root, source_rel) && dest_rel.starts_with(source_rel) {
        return Err(NameFault::InsideSource);
    }
    if workdir::jail_abs(root, &dest_rel).is_err() {
        return Err(NameFault::Path);
    }
    let dest_abs = root.join(&dest_rel);
    if fs::symlink_metadata(&dest_abs).is_ok() {
        return Err(NameFault::Exists { name });
    }
    let temp_rel = if parent.as_os_str().is_empty() {
        PathBuf::from(format!(".{name}{PARTIAL_SUFFIX}"))
    } else {
        parent.join(format!(".{name}{PARTIAL_SUFFIX}"))
    };
    Ok(Reserved { dest_rel, temp_rel })
}

/// Create the empty reserved name so nothing else takes it.
pub fn reserve_dest(root: &Path, dest_rel: &Path) -> Result<(), WorkdirError> {
    let abs = workdir::jail_abs(root, dest_rel)?;
    File::create_new(&abs).map_err(|err| {
        if err.kind() == io::ErrorKind::AlreadyExists {
            WorkdirError::Exists
        } else {
            WorkdirError::Io {
                kind: err.kind(),
                message: err.to_string(),
            }
        }
    })?;
    Ok(())
}

/// Write the zip. `progress` is updated as bytes are read. Cancel is polled between chunks.
pub fn run_compress(
    root: &Path,
    source_rel: &Path,
    reserved: &Reserved,
    cancel: &AtomicBool,
    progress: &Mutex<Progress>,
) -> Result<(), Stop> {
    let source_abs = root.join(source_rel);
    if cancel.load(Ordering::SeqCst) {
        return Err(discard(root, reserved, StopKind::Canceled));
    }
    let planned = match collect(root, &source_abs, source_rel, cancel) {
        Ok(planned) => planned,
        Err(message) => return Err(discard(root, reserved, StopKind::Failed(message))),
    };
    let total: u64 = planned
        .iter()
        .map(|entry| match entry {
            Planned::File { len, .. } => *len,
            Planned::Dir(_) | Planned::Link { .. } => 0,
        })
        .sum();
    {
        let mut snap = progress.lock().expect("compress progress");
        snap.known = true;
        snap.total = total;
        snap.read = 0;
        snap.writing = true;
        snap.write_at = Some(Instant::now());
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(discard(root, reserved, StopKind::Canceled));
    }
    let temp_abs = root.join(&reserved.temp_rel);
    let dest_abs = root.join(&reserved.dest_rel);
    let file = match File::create(&temp_abs) {
        Ok(file) => file,
        Err(err) => return Err(discard(root, reserved, StopKind::Failed(err.to_string()))),
    };
    let mut writer = zip::ZipWriter::new(file);
    let opts = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for entry in &planned {
        if cancel.load(Ordering::SeqCst) {
            drop(writer);
            return Err(discard(root, reserved, StopKind::Canceled));
        }
        let wrote = match entry {
            Planned::Dir(path) => writer
                .add_directory(path, opts)
                .map_err(|err| StopKind::Failed(err.to_string())),
            Planned::Link { zip_path, target } => writer
                .add_symlink(zip_path, target, opts)
                .map_err(|err| StopKind::Failed(err.to_string())),
            Planned::File { zip_path, abs, .. } => write_file(
                &mut writer,
                zip_path,
                abs,
                opts,
                cancel,
                progress,
                &temp_abs,
            ),
        };
        if let Err(stop) = wrote {
            drop(writer);
            let _ = fs::remove_file(&temp_abs);
            return Err(discard(root, reserved, stop));
        }
        publish_zip(progress, &temp_abs);
    }
    let finished = match writer.finish() {
        Ok(file) => file,
        Err(err) => {
            return Err(discard(root, reserved, StopKind::Failed(err.to_string())));
        }
    };
    if let Err(err) = finished.sync_all() {
        return Err(discard(root, reserved, StopKind::Failed(err.to_string())));
    }
    drop(finished);
    if cancel.load(Ordering::SeqCst) {
        return Err(discard(root, reserved, StopKind::Canceled));
    }
    if let Err(err) = fs::rename(&temp_abs, &dest_abs) {
        return Err(discard(root, reserved, StopKind::Failed(err.to_string())));
    }
    Ok(())
}

/// Folder beside `zip_rel`. The first free name is the stem, then `<stem>-1`, `<stem>-2`, …
pub fn extract_dest(root: &Path, zip_rel: &Path) -> Result<PathBuf, String> {
    let stem = zip_stem(zip_rel).ok_or_else(|| "not a zip".to_string())?;
    let parent = zip_rel.parent().unwrap_or(Path::new(""));
    for n in 0..10_000u32 {
        let folder = if n == 0 {
            stem.clone()
        } else {
            format!("{stem}-{n}")
        };
        if !extract_folder_ok(&folder) {
            continue;
        }
        let rel = if parent.as_os_str().is_empty() {
            PathBuf::from(&folder)
        } else {
            parent.join(&folder)
        };
        if workdir::jail_abs(root, &rel).is_err() {
            continue;
        }
        if fs::symlink_metadata(root.join(&rel)).is_err() {
            return Ok(rel);
        }
    }
    Err("no free folder name".to_string())
}

fn extract_folder_ok(name: &str) -> bool {
    name != ".git"
        && name != ".git-mgr"
        && !is_partial_name(name)
        && !name.contains('/')
        && !name.contains('\\')
}

/// Create the empty destination folder. The worker fills it.
pub fn prepare_extract_dir(root: &Path, dest_rel: &Path) -> Result<(), String> {
    let abs = workdir::jail_abs(root, dest_rel).map_err(|err| err.to_string())?;
    fs::create_dir(&abs).map_err(|err| err.to_string())
}

/// Unpack `zip_rel` into `dest_rel`. An unsafe entry removes `dest_rel`.
pub fn run_extract(
    root: &Path,
    zip_rel: &Path,
    dest_rel: &Path,
    cancel: &AtomicBool,
) -> Result<(), Stop> {
    let dest_abs = root.join(dest_rel);
    let opened = match File::open(root.join(zip_rel)) {
        Ok(file) => file,
        Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
    };
    let mut archive = match zip::ZipArchive::new(opened) {
        Ok(archive) => archive,
        Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
    };
    for index in 0..archive.len() {
        if cancel.load(Ordering::SeqCst) {
            return Err(wipe_extract(&dest_abs, StopKind::Canceled));
        }
        let mut entry = match archive.by_index(index) {
            Ok(entry) => entry,
            Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
        };
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(wipe_extract(
                &dest_abs,
                StopKind::Failed("the archive has an unsafe path".to_string()),
            ));
        };
        let rel = dest_rel.join(&enclosed);
        if !stays_in_folder(dest_rel, &rel) {
            return Err(wipe_extract(
                &dest_abs,
                StopKind::Failed("the archive has an unsafe path".to_string()),
            ));
        }
        if let Some(parent) = rel.parent() {
            if let Err(err) = fs::create_dir_all(root.join(parent)) {
                return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string())));
            }
        }
        let abs = match workdir::jail_abs(root, &rel) {
            Ok(abs) => abs,
            Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
        };
        if entry.is_dir() {
            if let Err(err) = fs::create_dir_all(&abs) {
                return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string())));
            }
            continue;
        }
        if entry.is_symlink() {
            let target = match io::read_to_string(&mut entry) {
                Ok(target) => target,
                Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
            };
            if !symlink_stays(&abs, &target, &dest_abs) {
                return Err(wipe_extract(
                    &dest_abs,
                    StopKind::Failed("the archive has an unsafe path".to_string()),
                ));
            }
            if let Err(err) = std::os::unix::fs::symlink(&target, &abs) {
                return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string())));
            }
            continue;
        }
        let mut out = match File::create_new(&abs) {
            Ok(file) => file,
            Err(err) => return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string()))),
        };
        if let Err(err) = io::copy(&mut entry, &mut out) {
            return Err(wipe_extract(&dest_abs, StopKind::Failed(err.to_string())));
        }
    }
    if cancel.load(Ordering::SeqCst) {
        return Err(wipe_extract(&dest_abs, StopKind::Canceled));
    }
    Ok(())
}

fn stays_in_folder(folder: &Path, child: &Path) -> bool {
    child.starts_with(folder)
        && child.components().all(|part| {
            !matches!(part, std::path::Component::ParentDir)
                && part.as_os_str() != ".git"
                && part.as_os_str() != ".git-mgr"
        })
}

fn symlink_stays(link_abs: &Path, target: &str, dest_abs: &Path) -> bool {
    if target.is_empty() || target.starts_with('/') || target.contains('\\') {
        return false;
    }
    let parent = link_abs.parent().unwrap_or(dest_abs);
    let mut out = parent.to_path_buf();
    for part in Path::new(target).components() {
        match part {
            std::path::Component::Normal(name) => out.push(name),
            std::path::Component::CurDir => {}
            std::path::Component::ParentDir => {
                if !out.pop() {
                    return false;
                }
            }
            std::path::Component::RootDir | std::path::Component::Prefix(_) => return false,
        }
    }
    out.starts_with(dest_abs)
}

fn wipe_extract(dest_abs: &Path, kind: StopKind) -> Stop {
    let _ = fs::remove_dir_all(dest_abs);
    let partial_left = dest_abs.exists();
    match kind {
        StopKind::Canceled => Stop::Canceled { partial_left },
        StopKind::Failed(message) => Stop::Failed {
            message,
            partial_left,
        },
    }
}

#[must_use]
pub fn status_label(progress: &Progress) -> &'static str {
    if progress.writing {
        "Compressing…"
    } else {
        "Scanning…"
    }
}

#[must_use]
pub fn read_label(progress: &Progress) -> String {
    if !progress.known {
        return "Scanning…".to_string();
    }
    format!(
        "{} of {}",
        workdir::format_byte_size(progress.read),
        workdir::format_byte_size(progress.total)
    )
}

/// Zip bytes written against the bytes read so far. "—" until both exist.
#[must_use]
pub fn written_label(progress: &Progress) -> String {
    if progress.zip_bytes == 0 || progress.read == 0 {
        return "—".to_string();
    }
    format!(
        "{} of {}",
        workdir::format_byte_size(progress.zip_bytes),
        workdir::format_byte_size(progress.read)
    )
}

/// Percent of the original size. "—" until both exist.
#[must_use]
pub fn size_share_label(part: u64, whole: u64) -> String {
    if part == 0 || whole == 0 {
        return "—".to_string();
    }
    let pct = part.saturating_mul(100) / whole;
    if pct < 1 {
        "Under 1%".to_string()
    } else {
        format!("{pct}%")
    }
}

/// Percent of the bytes read so far. "—" until both exist.
#[must_use]
pub fn ratio_share_label(progress: &Progress) -> String {
    size_share_label(progress.zip_bytes, progress.read)
}

/// What a finished zip shows in the preview. Read from the central directory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ZipFacts {
    pub files: u64,
    pub saved: u64,
    pub source: String,
    pub uncompressed: u64,
    pub compressed: u64,
}

#[must_use]
pub fn files_label(count: u64) -> String {
    workdir::format_grouped_count(count)
}

#[must_use]
pub fn saved_label(facts: &ZipFacts) -> String {
    if facts.uncompressed == 0 {
        "—".to_string()
    } else {
        workdir::format_byte_size(facts.saved)
    }
}

/// File count, bytes saved, the stored folder or file, and the two sizes.
///
/// `compressed` is the zip on disk. `uncompressed` is the sum of stored file sizes.
pub fn read_zip_facts(root: &Path, rel: &Path) -> Result<ZipFacts, String> {
    let abs = workdir::jail_abs(root, rel).map_err(|err| err.to_string())?;
    let compressed = fs::metadata(&abs).map_err(|err| err.to_string())?.len();
    let file = File::open(&abs).map_err(|err| err.to_string())?;
    let mut archive = zip::ZipArchive::new(file).map_err(|err| err.to_string())?;
    let mut files = 0u64;
    let mut uncompressed = 0u64;
    let mut names = Vec::new();
    for index in 0..archive.len() {
        let entry = archive.by_index(index).map_err(|err| err.to_string())?;
        let name = entry.name().map_err(|err| err.to_string())?.to_string();
        let directory = entry.is_dir() || name.ends_with('/');
        if !directory {
            files += 1;
            uncompressed = uncompressed.saturating_add(entry.size());
        }
        names.push(name);
    }
    let stem = zip_stem(rel).unwrap_or_else(|| "zip".to_string());
    Ok(ZipFacts {
        files,
        saved: uncompressed.saturating_sub(compressed),
        source: archive_source(&names, &stem),
        uncompressed,
        compressed,
    })
}

/// Folder name when the archive has one root. A single file uses that file's name.
fn archive_source(names: &[String], stem: &str) -> String {
    let mut common: Option<&str> = None;
    let mut shared = true;
    for name in names {
        let Some(first) = name.split(['/', '\\']).next() else {
            continue;
        };
        if first.is_empty() {
            continue;
        }
        match common {
            None => common = Some(first),
            Some(have) if have == first => {}
            Some(_) => {
                shared = false;
                break;
            }
        }
    }
    let nested = names
        .iter()
        .any(|name| name.contains('/') || name.contains('\\'));
    if shared && nested {
        if let Some(first) = common {
            return format!("{first}/");
        }
    }
    let files: Vec<&str> = names
        .iter()
        .map(String::as_str)
        .filter(|name| !name.ends_with('/'))
        .collect();
    if let [only] = files.as_slice() {
        return Path::new(only)
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or(only)
            .to_string();
    }
    stem.to_string()
}

/// Selected item on the live card. A folder keeps a trailing slash.
#[must_use]
pub fn preview_source_name(root: &Path, rel: &Path) -> String {
    let directory = workdir::jail_abs(root, rel)
        .ok()
        .and_then(|abs| fs::metadata(abs).ok())
        .is_some_and(|meta| meta.is_dir());
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(if directory { "folder" } else { "item" });
    if directory && !name.ends_with('/') {
        format!("{name}/")
    } else {
        name.to_string()
    }
}

#[must_use]
pub fn eta_label(progress: &Progress, now: Instant) -> String {
    let Some(started) = progress.write_at else {
        return "Estimating…".to_string();
    };
    if !progress.known || progress.total == 0 || progress.read == 0 {
        return "Estimating…".to_string();
    }
    let elapsed = now.saturating_duration_since(started);
    if elapsed < Duration::from_secs(1) {
        return "Estimating…".to_string();
    }
    let fraction = progress.read as f64 / progress.total as f64;
    if fraction <= 0.0 {
        return "Estimating…".to_string();
    }
    let remain = elapsed.as_secs_f64() * (1.0 - fraction) / fraction;
    if remain < 1.0 {
        "Less than a second".to_string()
    } else if remain < 60.0 {
        format!("About {} seconds", remain.round() as u64)
    } else if remain < 3600.0 {
        format!("About {} minutes", (remain / 60.0).round() as u64)
    } else {
        format!("About {} hours", (remain / 3600.0).round() as u64)
    }
}

#[must_use]
pub fn bar_fraction(progress: &Progress) -> Option<f64> {
    if !progress.known {
        return None;
    }
    if progress.total == 0 {
        return Some(1.0);
    }
    Some((progress.read as f64 / progress.total as f64).clamp(0.0, 1.0))
}

enum StopKind {
    Canceled,
    Failed(String),
}

fn discard(root: &Path, reserved: &Reserved, kind: StopKind) -> Stop {
    let temp = root.join(&reserved.temp_rel);
    let dest = root.join(&reserved.dest_rel);
    let _ = fs::remove_file(&temp);
    let _ = fs::remove_file(&dest);
    let partial_left = temp.exists() || dest.exists();
    match kind {
        StopKind::Canceled => Stop::Canceled { partial_left },
        StopKind::Failed(message) => Stop::Failed {
            message,
            partial_left,
        },
    }
}

fn normalize_zip_name(raw: &str) -> Result<String, NameFault> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err(NameFault::Empty);
    }
    if trimmed.contains('/') || trimmed.contains('\\') {
        return Err(NameFault::Path);
    }
    if matches!(trimmed, "." | ".." | ".git" | ".git-mgr") {
        return Err(NameFault::Reserved);
    }
    let name = ensure_zip_suffix(trimmed);
    if matches!(name.as_str(), "." | ".." | ".git" | ".git-mgr") {
        return Err(NameFault::Reserved);
    }
    Ok(name)
}

fn ensure_zip_suffix(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".zip") {
        name.to_string()
    } else {
        format!("{name}.zip")
    }
}

fn source_is_dir(root: &Path, rel: &Path) -> bool {
    fs::symlink_metadata(root.join(rel)).is_ok_and(|meta| meta.is_dir())
}

fn link_stays_inside(root: &Path, link_abs: &Path) -> Option<PathBuf> {
    let target = fs::read_link(link_abs).ok()?;
    let joined = if target.is_absolute() {
        target
    } else {
        link_abs.parent()?.join(target)
    };
    let canon = fs::canonicalize(joined).ok()?;
    let root = fs::canonicalize(root).ok()?;
    if canon == root || canon.starts_with(&root) {
        Some(canon)
    } else {
        None
    }
}

fn collect(
    root: &Path,
    source_abs: &Path,
    source_rel: &Path,
    cancel: &AtomicBool,
) -> Result<Vec<Planned>, String> {
    let meta =
        fs::symlink_metadata(source_abs).map_err(|_| "the item is no longer there".to_string())?;
    let name = source_rel
        .file_name()
        .and_then(|name| name.to_str())
        .ok_or_else(|| "the item is no longer there".to_string())?;
    let mut planned = Vec::new();
    if meta.file_type().is_symlink() {
        push_link(&mut planned, root, source_abs, name);
        return Ok(planned);
    }
    if meta.is_dir() {
        planned.push(Planned::Dir(name.to_string()));
        walk_dir(root, source_abs, name, cancel, &mut planned)?;
        return Ok(planned);
    }
    let len = meta.len();
    planned.push(Planned::File {
        zip_path: name.to_string(),
        abs: source_abs.to_path_buf(),
        len,
    });
    Ok(planned)
}

fn walk_dir(
    root: &Path,
    dir_abs: &Path,
    zip_prefix: &str,
    cancel: &AtomicBool,
    planned: &mut Vec<Planned>,
) -> Result<(), String> {
    if cancel.load(Ordering::SeqCst) {
        return Err("canceled".to_string());
    }
    let entries = fs::read_dir(dir_abs).map_err(|err| err.to_string())?;
    let mut names = Vec::new();
    for entry in entries {
        let entry = entry.map_err(|err| err.to_string())?;
        let name = entry.file_name();
        let Some(name) = name.to_str() else {
            continue;
        };
        if name == ".git" || is_partial_name(name) {
            continue;
        }
        names.push(name.to_string());
    }
    names.sort();
    for name in names {
        if cancel.load(Ordering::SeqCst) {
            return Err("canceled".to_string());
        }
        let abs = dir_abs.join(&name);
        let zip_path = format!("{zip_prefix}/{name}");
        let meta = match fs::symlink_metadata(&abs) {
            Ok(meta) => meta,
            Err(_) => continue,
        };
        if meta.file_type().is_symlink() {
            push_link(planned, root, &abs, &zip_path);
            continue;
        }
        if meta.is_dir() {
            planned.push(Planned::Dir(zip_path.clone()));
            walk_dir(root, &abs, &zip_path, cancel, planned)?;
            continue;
        }
        planned.push(Planned::File {
            zip_path,
            abs,
            len: meta.len(),
        });
    }
    Ok(())
}

fn push_link(planned: &mut Vec<Planned>, root: &Path, abs: &Path, zip_path: &str) {
    if link_stays_inside(root, abs).is_none() {
        return;
    }
    let Ok(target) = fs::read_link(abs) else {
        return;
    };
    planned.push(Planned::Link {
        zip_path: zip_path.to_string(),
        target: target.to_string_lossy().into_owned(),
    });
}

fn write_file<W: Write + io::Seek>(
    writer: &mut zip::ZipWriter<W>,
    zip_path: &str,
    abs: &Path,
    opts: zip::write::SimpleFileOptions,
    cancel: &AtomicBool,
    progress: &Mutex<Progress>,
    temp_abs: &Path,
) -> Result<(), StopKind> {
    writer
        .start_file(zip_path, opts)
        .map_err(|err| StopKind::Failed(err.to_string()))?;
    let mut file = File::open(abs).map_err(|err| StopKind::Failed(err.to_string()))?;
    let mut buf = [0_u8; 64 * 1024];
    loop {
        if cancel.load(Ordering::SeqCst) {
            return Err(StopKind::Canceled);
        }
        let count = file
            .read(&mut buf)
            .map_err(|err| StopKind::Failed(err.to_string()))?;
        if count == 0 {
            break;
        }
        writer
            .write_all(&buf[..count])
            .map_err(|err| StopKind::Failed(err.to_string()))?;
        {
            let mut snap = progress.lock().expect("compress progress");
            snap.read = snap.read.saturating_add(count as u64);
        }
        publish_zip(progress, temp_abs);
    }
    Ok(())
}

fn publish_zip(progress: &Mutex<Progress>, temp_abs: &Path) {
    let zip_bytes = fs::metadata(temp_abs).map(|meta| meta.len()).unwrap_or(0);
    if let Ok(mut snap) = progress.lock() {
        snap.zip_bytes = zip_bytes;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::unix::fs::symlink;
    use std::sync::atomic::AtomicBool;

    fn root() -> tempfile::TempDir {
        let tmp = tempfile::tempdir().expect("temp");
        fs::create_dir_all(tmp.path().join(".git")).expect("git");
        fs::write(tmp.path().join("notes.txt"), "hello").expect("notes");
        fs::create_dir_all(tmp.path().join("docs")).expect("docs");
        fs::write(tmp.path().join("docs/a.txt"), "abc").expect("a");
        fs::create_dir_all(tmp.path().join("docs/.git")).expect("nested git");
        fs::write(tmp.path().join("docs/.git/config"), "secret").expect("config");
        tmp
    }

    #[test]
    fn prompt_name_rules() {
        let tmp = root();
        assert_eq!(default_zip_name(Path::new("docs")), "docs.zip");
        assert_eq!(default_zip_name(Path::new("Readme.ZIP")), "Readme.ZIP");
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt"), "  pack  ").expect("name"),
            Reserved {
                dest_rel: PathBuf::from("pack.zip"),
                temp_rel: PathBuf::from(".pack.zip.gm-partial"),
            }
        );
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt"), ""),
            Err(NameFault::Empty)
        );
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt"), "a/b"),
            Err(NameFault::Path)
        );
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt"), ".git"),
            Err(NameFault::Reserved)
        );
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt"), "notes.txt").expect("suffix"),
            Reserved {
                dest_rel: PathBuf::from("notes.txt.zip"),
                temp_rel: PathBuf::from(".notes.txt.zip.gm-partial"),
            }
        );
        assert_eq!(
            accept_name(tmp.path(), Path::new("notes.txt.zip"), "notes.txt"),
            Err(NameFault::IsSource)
        );
        fs::write(tmp.path().join("taken.zip"), "x").expect("taken");
        assert!(matches!(
            accept_name(tmp.path(), Path::new("notes.txt"), "taken.zip"),
            Err(NameFault::Exists { .. })
        ));
        assert_eq!(
            name_fault_body(&NameFault::InsideSource),
            "The zip has to sit next to the folder, not inside it."
        );
    }

    #[test]
    fn outside_link_and_git_do_not_start() {
        let tmp = root();
        symlink("/etc/hostname", tmp.path().join("out")).expect("link");
        assert_eq!(
            source_block(tmp.path(), Path::new("out")),
            Some(SourceBlock::OutsideLink)
        );
        assert_eq!(
            source_block(tmp.path(), Path::new(".git")),
            Some(SourceBlock::GitFolder)
        );
        assert_eq!(source_block(tmp.path(), Path::new("notes.txt")), None);
    }

    #[test]
    fn zip_stores_the_folder_skips_git_and_outside_links() {
        let tmp = root();
        symlink("a.txt", tmp.path().join("docs/inside")).expect("inside");
        symlink("/etc/hostname", tmp.path().join("docs/out")).expect("out");
        let reserved = accept_name(tmp.path(), Path::new("docs"), "docs.zip").expect("name");
        reserve_dest(tmp.path(), &reserved.dest_rel).expect("reserve");
        let progress = Mutex::new(Progress::default());
        let cancel = AtomicBool::new(false);
        run_compress(tmp.path(), Path::new("docs"), &reserved, &cancel, &progress).expect("zip");
        assert!(!tmp.path().join(&reserved.temp_rel).exists());
        let file = File::open(tmp.path().join(&reserved.dest_rel)).expect("open");
        let mut archive = zip::ZipArchive::new(file).expect("archive");
        let mut names = Vec::new();
        for index in 0..archive.len() {
            names.push(
                archive
                    .by_index(index)
                    .expect("entry")
                    .name()
                    .expect("name")
                    .to_string(),
            );
        }
        assert!(names.iter().any(|name| name == "docs/" || name == "docs"));
        assert!(names.iter().any(|name| name == "docs/a.txt"));
        assert!(names.iter().any(|name| name == "docs/inside"));
        assert!(!names.iter().any(|name| name.contains(".git")));
        assert!(!names.iter().any(|name| name.contains("out")));
        let snap = progress.lock().expect("snap");
        assert!(snap.known);
        assert_eq!(snap.read, 3);
    }

    #[test]
    fn labels_wait_for_a_real_sample() {
        let scanning = Progress::default();
        assert_eq!(status_label(&scanning), "Scanning…");
        assert_eq!(read_label(&scanning), "Scanning…");
        assert_eq!(ratio_share_label(&scanning), "—");
        assert_eq!(eta_label(&scanning, Instant::now()), "Estimating…");
        assert_eq!(bar_fraction(&scanning), None);
        let writing = Progress {
            known: true,
            total: 1000,
            read: 250,
            zip_bytes: 100,
            writing: true,
            write_at: Some(Instant::now()),
        };
        assert_eq!(eta_label(&writing, Instant::now()), "Estimating…");
        assert_eq!(ratio_share_label(&writing), "40%");
        assert_eq!(written_label(&writing), "100 bytes of 250 bytes");
        assert_eq!(size_share_label(1, 1000), "Under 1%");
        assert_eq!(bar_fraction(&writing), Some(0.25));
        let empty = Progress {
            known: true,
            total: 0,
            ..Progress::default()
        };
        assert_eq!(bar_fraction(&empty), Some(1.0));
    }

    #[test]
    fn finished_zip_reports_the_file_and_the_folder() {
        let tmp = root();
        let reserved = accept_name(tmp.path(), Path::new("notes.txt"), "notes.zip").expect("name");
        reserve_dest(tmp.path(), &reserved.dest_rel).expect("reserve");
        run_compress(
            tmp.path(),
            Path::new("notes.txt"),
            &reserved,
            &AtomicBool::new(false),
            &Mutex::new(Progress::default()),
        )
        .expect("zip");
        let facts = read_zip_facts(tmp.path(), &reserved.dest_rel).expect("facts");
        assert_eq!(facts.files, 1);
        assert_eq!(facts.uncompressed, 5);
        assert_eq!(facts.source, "notes.txt");
        assert_eq!(
            preview_source_name(tmp.path(), Path::new("notes.txt")),
            "notes.txt"
        );
        assert_eq!(preview_source_name(tmp.path(), Path::new("docs")), "docs/");
        assert!(facts.compressed > 0);
        assert_eq!(files_label(facts.files), "1");
        assert_eq!(saved_label(&facts), workdir::format_byte_size(facts.saved));
        fs::write(tmp.path().join("docs/b.txt"), "world!").expect("b");
        let reserved = accept_name(tmp.path(), Path::new("docs"), "docs.zip").expect("name");
        reserve_dest(tmp.path(), &reserved.dest_rel).expect("reserve");
        run_compress(
            tmp.path(),
            Path::new("docs"),
            &reserved,
            &AtomicBool::new(false),
            &Mutex::new(Progress::default()),
        )
        .expect("zip");
        let facts = read_zip_facts(tmp.path(), &reserved.dest_rel).expect("facts");
        assert_eq!(facts.files, 2);
        assert_eq!(facts.uncompressed, 9);
        assert_eq!(facts.source, "docs/");
        assert_eq!(
            size_share_label(facts.compressed, facts.uncompressed),
            ratio_share_label(&Progress {
                zip_bytes: facts.compressed,
                read: facts.uncompressed,
                ..Progress::default()
            })
        );
    }

    #[test]
    fn partial_names_stay_out_of_the_list() {
        let tmp = root();
        fs::write(tmp.path().join(".notes.zip.gm-partial"), "x").expect("partial");
        let listed = workdir::list_children(tmp.path(), Path::new("")).expect("list");
        assert!(listed.iter().all(|node| !is_partial_name(&node.name)));
        assert!(is_partial_name(".notes.zip.gm-partial"));
    }

    #[test]
    fn extract_uses_the_stem_then_a_numbered_folder() {
        let tmp = root();
        assert!(is_zip_name(Path::new("docs.zip")));
        assert!(is_zip_name(Path::new("Readme.ZIP")));
        assert!(!is_zip_name(Path::new("docs")));
        assert!(!is_zip_name(Path::new(".zip")));
        let reserved = accept_name(tmp.path(), Path::new("notes.txt"), "notes.zip").expect("name");
        reserve_dest(tmp.path(), &reserved.dest_rel).expect("reserve");
        run_compress(
            tmp.path(),
            Path::new("notes.txt"),
            &reserved,
            &AtomicBool::new(false),
            &Mutex::new(Progress::default()),
        )
        .expect("zip");
        assert_eq!(
            extract_dest(tmp.path(), Path::new("notes.zip")).expect("dest"),
            PathBuf::from("notes")
        );
        fs::create_dir(tmp.path().join("notes")).expect("notes");
        assert_eq!(
            extract_dest(tmp.path(), Path::new("notes.zip")).expect("numbered"),
            PathBuf::from("notes-1")
        );
        fs::write(tmp.path().join("notes-1"), "taken").expect("file");
        assert_eq!(
            extract_dest(tmp.path(), Path::new("notes.zip")).expect("next"),
            PathBuf::from("notes-2")
        );
    }

    #[test]
    fn extract_writes_the_file_and_drops_an_unsafe_archive() {
        let tmp = root();
        let reserved = accept_name(tmp.path(), Path::new("notes.txt"), "notes.zip").expect("name");
        reserve_dest(tmp.path(), &reserved.dest_rel).expect("reserve");
        run_compress(
            tmp.path(),
            Path::new("notes.txt"),
            &reserved,
            &AtomicBool::new(false),
            &Mutex::new(Progress::default()),
        )
        .expect("zip");
        let dest = extract_dest(tmp.path(), &reserved.dest_rel).expect("dest");
        prepare_extract_dir(tmp.path(), &dest).expect("dir");
        run_extract(
            tmp.path(),
            &reserved.dest_rel,
            &dest,
            &AtomicBool::new(false),
        )
        .expect("extract");
        assert_eq!(
            fs::read_to_string(tmp.path().join(&dest).join("notes.txt")).expect("body"),
            "hello"
        );

        let mut writer =
            zip::ZipWriter::new(File::create(tmp.path().join("bad.zip")).expect("bad"));
        writer
            .start_file("../outside.txt", zip::write::SimpleFileOptions::default())
            .expect("entry");
        writer.write_all(b"no").expect("bytes");
        writer.finish().expect("finish");
        let bad = extract_dest(tmp.path(), Path::new("bad.zip")).expect("bad dest");
        prepare_extract_dir(tmp.path(), &bad).expect("bad dir");
        let err = run_extract(
            tmp.path(),
            Path::new("bad.zip"),
            &bad,
            &AtomicBool::new(false),
        )
        .expect_err("unsafe");
        assert!(matches!(
            err,
            Stop::Failed {
                partial_left: false,
                ..
            }
        ));
        assert!(!tmp.path().join(&bad).exists());
    }
}
