//! Permanent app data under `{workdir}/.git-mgr/data/`.
//!
//! Not a GitHub cache. The About description is kept here and sent when the
//! repository is created on GitHub. A linked save that cannot reach GitHub
//! stays pending in this folder. Layout: [docs/project_build/git-mgr-dir.md].

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::SystemTime;

use crate::github::github_clamp_repo_description;
use crate::worktree::mgr;

/// Document version for `{workdir}/.git-mgr/data/about.json`.
pub const LOCAL_ABOUT_VERSION: u64 = 1;

/// Path under [mgr::GIT_MGR_DIR].
pub const LOCAL_ABOUT_REL: &str = "data/about.json";

/// Descriptions waiting to reach GitHub, keyed by `owner/name`.
///
/// Used when that repository is not cloned on this computer. A cloned
/// worktree keeps the same flag on [LOCAL_ABOUT_REL].
pub const PENDING_ABOUT_REL: &str = "data/about-pending.json";

/// Stored About text. `pending` means a linked repository still needs upload.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LocalAboutRecord {
    /// Clamped repository description.
    pub description: String,
    /// `true` after a save that could not reach GitHub.
    pub pending: bool,
}

const LOCAL_ABOUT_MAX_BYTES: u64 = 64 * 1024;
const PENDING_ABOUT_MAX_BYTES: u64 = 256 * 1024;

/// `{workdir}/.git-mgr/data/icon.svg`.
pub const REPO_ICON_REL: &str = "data/icon.svg";

/// `{workdir}/.git-mgr/data/README.md`. **Icon info** overwrites this file.
pub const REPO_ICON_README_REL: &str = "data/README.md";

/// Icon SVG cap. Same 64 KiB as the About file, not the preview image cap.
pub const REPO_ICON_MAX_BYTES: u64 = LOCAL_ABOUT_MAX_BYTES;

/// Ctrl+O library prefix raster (square).
pub const REPO_ICON_LIBRARY_PX: u32 = 16;

/// Repository Center list raster (square). The row header stays 50px.
pub const REPO_ICON_CATALOG_LIST_PX: u32 = 32;

/// Shared-card emblem raster (square). Wider than the list mark, short of the 300px preview.
pub const REPO_ICON_CATALOG_PX: u32 = 128;

const _: () = assert!(REPO_ICON_MAX_BYTES == LOCAL_ABOUT_MAX_BYTES);
const _: () = assert!(REPO_ICON_MAX_BYTES == crate::preview::media::REPO_ICON_BYTES_MAX);
const _: () = assert!(REPO_ICON_LIBRARY_PX < REPO_ICON_CATALOG_LIST_PX);
const _: () = assert!(REPO_ICON_CATALOG_LIST_PX < REPO_ICON_CATALOG_PX);
const _: () = assert!(REPO_ICON_CATALOG_PX == crate::preview::media::REPO_ICON_EDGE_MAX);

/// Demultiplied `R8G8B8A8` at a fixed square edge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepoIconPixels {
    /// Raster width. Equal to the requested edge.
    pub width: u32,
    /// Raster height. Equal to the requested edge.
    pub height: u32,
    /// Row-major demultiplied pixels. Length is `width * height * 4`.
    pub rgba: Vec<u8>,
}

enum IconOutcome {
    Denied,
    Ready(HashMap<u32, RepoIconPixels>),
}

struct IconCacheEntry {
    mtime: SystemTime,
    outcome: IconOutcome,
}

fn icon_cache() -> &'static Mutex<HashMap<PathBuf, IconCacheEntry>> {
    static CACHE: OnceLock<Mutex<HashMap<PathBuf, IconCacheEntry>>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn lock_icon_cache() -> std::sync::MutexGuard<'static, HashMap<PathBuf, IconCacheEntry>> {
    icon_cache().lock().unwrap_or_else(|err| err.into_inner())
}

/// `{workdir}/.git-mgr/data/icon.svg`.
#[must_use]
pub fn repo_icon_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(REPO_ICON_REL)
}

/// Load a cloned-repo icon. Missing, oversize, invalid, and external-ref files are `None`.
///
/// Hits are keyed by the absolute icon path and its mtime. A new mtime decodes again.
#[must_use]
pub fn load_repo_icon_pixels(workdir: &Path, edge: u32) -> Option<RepoIconPixels> {
    if !crate::preview::media::repo_icon_edge_allowed(edge) {
        return None;
    }
    let path = repo_icon_path(workdir);
    let Ok(meta) = fs::metadata(&path) else {
        forget_repo_icon(workdir);
        return None;
    };
    if !meta.is_file() {
        forget_repo_icon(workdir);
        return None;
    }
    let mtime = meta.modified().ok()?;
    let key = fs::canonicalize(&path).unwrap_or(path.clone());
    if meta.len() > REPO_ICON_MAX_BYTES {
        store_icon_outcome(&key, mtime, IconOutcome::Denied);
        return None;
    }
    match cached_icon(&key, mtime, edge) {
        IconCacheHit::Denied => return None,
        IconCacheHit::Ready(pixels) => return Some(pixels),
        IconCacheHit::Miss => {}
    }
    let bytes = fs::read(&path).ok()?;
    if u64::try_from(bytes.len()).unwrap_or(u64::MAX) > REPO_ICON_MAX_BYTES {
        store_icon_outcome(&key, mtime, IconOutcome::Denied);
        return None;
    }
    let Some((width, height, rgba)) = crate::preview::decode::rgba_from_svg_icon(&bytes, edge)
    else {
        store_icon_outcome(&key, mtime, IconOutcome::Denied);
        return None;
    };
    let pixels = RepoIconPixels {
        width,
        height,
        rgba,
    };
    let still = fs::metadata(&path)
        .ok()
        .and_then(|meta| meta.modified().ok());
    if still == Some(mtime) {
        store_ready_icon(&key, mtime, edge, pixels.clone());
    }
    Some(pixels)
}

enum IconCacheHit {
    Miss,
    Denied,
    Ready(RepoIconPixels),
}

fn cached_icon(key: &Path, mtime: SystemTime, edge: u32) -> IconCacheHit {
    let guard = lock_icon_cache();
    let Some(entry) = guard.get(key) else {
        return IconCacheHit::Miss;
    };
    if entry.mtime != mtime {
        return IconCacheHit::Miss;
    }
    match &entry.outcome {
        IconOutcome::Denied => IconCacheHit::Denied,
        IconOutcome::Ready(map) => match map.get(&edge) {
            Some(pixels) => IconCacheHit::Ready(pixels.clone()),
            None => IconCacheHit::Miss,
        },
    }
}

/// Drop a cached decode for `{workdir}/.git-mgr/data/icon.svg`.
pub fn forget_repo_icon(workdir: &Path) {
    let mut guard = lock_icon_cache();
    guard.retain(|key, _| !repo_icon_cache_key(workdir, key));
}

fn repo_icon_cache_key(workdir: &Path, key: &Path) -> bool {
    key.starts_with(workdir) && key.ends_with(".git-mgr/data/icon.svg")
}

fn store_icon_outcome(key: &Path, mtime: SystemTime, outcome: IconOutcome) {
    let mut guard = lock_icon_cache();
    guard.insert(key.to_path_buf(), IconCacheEntry { mtime, outcome });
}

/// Why **Choose SVG…** did not write `icon.svg`.
#[derive(Debug)]
pub enum RepoIconInstallError {
    /// The bytes are not an SVG document.
    NotSvg,
    /// Larger than [REPO_ICON_MAX_BYTES].
    Oversize,
    /// The SVG references a file or network resource, or has a script or an event handler.
    External,
    /// resvg could not draw it.
    Invalid,
    /// The fixed destination could not be written.
    Io(io::Error),
}

/// Source file name must end in `.svg`. The destination is still [repo_icon_path].
#[must_use]
pub fn repo_icon_source_name_allowed(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("svg"))
}

/// Copy SVG bytes to `{workdir}/.git-mgr/data/icon.svg` only.
///
/// `workdir` chooses the repository. There is no caller-supplied destination.
pub fn install_repo_icon(workdir: &Path, bytes: &[u8]) -> Result<(), RepoIconInstallError> {
    let dest = repo_icon_path(workdir);
    if !repo_icon_dest_is_fixed(&dest) {
        return Err(RepoIconInstallError::Io(io::Error::new(
            io::ErrorKind::InvalidInput,
            "icon path is not .git-mgr/data/icon.svg",
        )));
    }
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if len == 0 || len > REPO_ICON_MAX_BYTES {
        return Err(if len == 0 {
            RepoIconInstallError::NotSvg
        } else {
            RepoIconInstallError::Oversize
        });
    }
    let markup = std::str::from_utf8(bytes).map_err(|_| RepoIconInstallError::NotSvg)?;
    if !markup.to_ascii_lowercase().contains("<svg") {
        return Err(RepoIconInstallError::NotSvg);
    }
    if crate::preview::media::svg_risk_denied(markup) {
        return Err(RepoIconInstallError::External);
    }
    if crate::preview::decode::rgba_from_svg_icon(bytes, REPO_ICON_LIBRARY_PX).is_none() {
        return Err(RepoIconInstallError::Invalid);
    }
    crate::git::with_worktree_operation_io(workdir, "save repository icon", || {
        write_atomic_bytes(&dest, bytes)
    })
    .map_err(RepoIconInstallError::Io)
}

/// Read a local `.svg` and install it. A non-SVG name is refused before the bytes are kept.
pub fn install_repo_icon_from(workdir: &Path, source: &Path) -> Result<(), RepoIconInstallError> {
    if !repo_icon_source_name_allowed(source) {
        return Err(RepoIconInstallError::NotSvg);
    }
    let meta = fs::metadata(source).map_err(RepoIconInstallError::Io)?;
    if !meta.is_file() || meta.len() == 0 {
        return Err(RepoIconInstallError::NotSvg);
    }
    if meta.len() > REPO_ICON_MAX_BYTES {
        return Err(RepoIconInstallError::Oversize);
    }
    let bytes = fs::read(source).map_err(RepoIconInstallError::Io)?;
    install_repo_icon(workdir, &bytes)
}

fn repo_icon_dest_is_fixed(dest: &Path) -> bool {
    let Some(file_name) = dest.file_name().and_then(|name| name.to_str()) else {
        return false;
    };
    if file_name != "icon.svg" {
        return false;
    }
    let Some(data) = dest.parent() else {
        return false;
    };
    if data.file_name().and_then(|name| name.to_str()) != Some("data") {
        return false;
    }
    let Some(mgr) = data.parent() else {
        return false;
    };
    mgr.file_name().and_then(|name| name.to_str()) == Some(mgr::GIT_MGR_DIR)
}

fn store_ready_icon(key: &Path, mtime: SystemTime, edge: u32, pixels: RepoIconPixels) {
    let mut guard = lock_icon_cache();
    let entry = guard
        .entry(key.to_path_buf())
        .or_insert_with(|| IconCacheEntry {
            mtime,
            outcome: IconOutcome::Ready(HashMap::new()),
        });
    if entry.mtime != mtime {
        *entry = IconCacheEntry {
            mtime,
            outcome: IconOutcome::Ready(HashMap::new()),
        };
    }
    match &mut entry.outcome {
        IconOutcome::Ready(map) => {
            map.insert(edge, pixels);
        }
        IconOutcome::Denied => {
            let mut map = HashMap::new();
            map.insert(edge, pixels);
            entry.outcome = IconOutcome::Ready(map);
        }
    }
}

/// `{workdir}/.git-mgr/data/about.json`.
#[must_use]
pub fn local_about_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(LOCAL_ABOUT_REL)
}

/// JSON for [store_local_about]. Description only. Never tokens.
#[must_use]
pub fn local_about_body(description: &str, pending: bool) -> String {
    serde_json::json!({
        "version": LOCAL_ABOUT_VERSION,
        "description": github_clamp_repo_description(description),
        "pending": pending,
    })
    .to_string()
}

/// Parse a local About file. Unknown versions are ignored. Missing `pending` is false.
#[must_use]
pub fn parse_local_about(body: &str) -> Option<LocalAboutRecord> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let map = value.as_object()?;
    let version = map.get("version")?.as_u64()?;
    if version != LOCAL_ABOUT_VERSION {
        return None;
    }
    let description = map.get("description")?.as_str().unwrap_or("");
    Some(LocalAboutRecord {
        description: github_clamp_repo_description(description),
        pending: map
            .get("pending")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    })
}

/// Load the stored description. Missing or unreadable files are `None`.
#[must_use]
pub fn load_local_about(workdir: &Path) -> Option<String> {
    load_local_about_record(workdir).map(|record| record.description)
}

/// Load description and whether GitHub still needs this text.
#[must_use]
pub fn load_local_about_record(workdir: &Path) -> Option<LocalAboutRecord> {
    let path = local_about_path(workdir);
    let meta = fs::metadata(&path).ok()?;
    if !meta.is_file() || meta.len() > LOCAL_ABOUT_MAX_BYTES {
        return None;
    }
    let body = fs::read_to_string(&path).ok()?;
    parse_local_about(&body)
}

/// Write the description (create dirs; atomic rename). `pending` is the upload flag.
pub fn store_local_about(workdir: &Path, description: &str, pending: bool) -> io::Result<()> {
    let dest = local_about_path(workdir);
    crate::git::with_worktree_operation_io(workdir, "save repository About", || {
        write_atomic(&dest, &local_about_body(description, pending))
    })
}

/// `{workdir}/.git-mgr/data/about-pending.json`.
#[must_use]
pub fn pending_about_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(PENDING_ABOUT_REL)
}

/// Local description while a linked repository still needs upload.
#[must_use]
pub fn pending_local_description(workdir: &Path) -> Option<String> {
    let record = load_local_about_record(workdir)?;
    record.pending.then_some(record.description)
}

/// Pending text wins, including an empty clear. `None` keeps the server text.
#[must_use]
pub fn about_description_with_pending(server: &str, pending: Option<&str>) -> String {
    match pending {
        Some(text) => text.to_string(),
        None => server.to_string(),
    }
}

/// One waiting description. Missing files and unknown slugs are `None`.
#[must_use]
pub fn load_pending_about(workdir: &Path, slug: &str) -> Option<String> {
    let key = pending_about_key(slug)?;
    read_pending_map(workdir).ok()?.get(&key).cloned()
}

/// Remember a description that still needs `PATCH`. Unknown slugs are refused.
pub fn store_pending_about(workdir: &Path, slug: &str, description: &str) -> io::Result<()> {
    let key = pending_about_key(slug)
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "invalid repository name"))?;
    crate::git::with_worktree_operation_io(workdir, "save pending repository About", || {
        let mut repos = read_pending_map(workdir)?;
        repos.insert(key, github_clamp_repo_description(description));
        write_pending_map(workdir, &repos)
    })
}

/// Drop one waiting description. An empty map removes the file.
pub fn clear_pending_about(workdir: &Path, slug: &str) -> io::Result<()> {
    let Some(key) = pending_about_key(slug) else {
        return Ok(());
    };
    crate::git::with_worktree_operation_io(workdir, "clear pending repository About", || {
        let path = pending_about_path(workdir);
        if !path.exists() {
            return Ok(());
        }
        let mut repos = read_pending_map(workdir)?;
        if repos.remove(&key).is_none() {
            return Ok(());
        }
        if repos.is_empty() {
            fs::remove_file(path)?;
            return Ok(());
        }
        write_pending_map(workdir, &repos)
    })
}

fn pending_about_segment(part: &str) -> bool {
    if part.is_empty() || part == "." || part == ".." || part.len() > 100 {
        return false;
    }
    part.chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_' || c == '.')
}

fn pending_about_key(slug: &str) -> Option<String> {
    let slug = slug.trim().to_ascii_lowercase();
    let (owner, name) = slug.split_once('/')?;
    if !pending_about_segment(owner) || !pending_about_segment(name) {
        return None;
    }
    Some(format!("{owner}/{name}"))
}

fn read_pending_map(workdir: &Path) -> io::Result<BTreeMap<String, String>> {
    let path = pending_about_path(workdir);
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let meta = fs::metadata(&path)?;
    if !meta.is_file() || meta.len() > PENDING_ABOUT_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "pending About file is unreadable",
        ));
    }
    let body = fs::read_to_string(&path)?;
    parse_pending_about(&body).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            "pending About file is unreadable",
        )
    })
}

fn parse_pending_about(body: &str) -> Option<BTreeMap<String, String>> {
    let value: serde_json::Value = serde_json::from_str(body).ok()?;
    let map = value.as_object()?;
    let version = map.get("version")?.as_u64()?;
    if version != LOCAL_ABOUT_VERSION {
        return None;
    }
    let repos = map.get("repos")?.as_object()?;
    let mut out = BTreeMap::new();
    for (key, value) in repos {
        let Some(key) = pending_about_key(key) else {
            continue;
        };
        let Some(text) = value.as_str() else {
            continue;
        };
        out.insert(key, github_clamp_repo_description(text));
    }
    Some(out)
}

fn write_pending_map(workdir: &Path, repos: &BTreeMap<String, String>) -> io::Result<()> {
    let body = serde_json::json!({
        "version": LOCAL_ABOUT_VERSION,
        "repos": repos,
    })
    .to_string();
    write_atomic(&pending_about_path(workdir), &body)
}

fn write_atomic(dest: &Path, body: &str) -> io::Result<()> {
    write_atomic_bytes(dest, body.as_bytes())
}

fn write_atomic_bytes(dest: &Path, bytes: &[u8]) -> io::Result<()> {
    let Some(parent) = dest.parent() else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid data path",
        ));
    };
    let Some(tmp) = atomic_tmp(dest) else {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid data path",
        ));
    };
    fs::create_dir_all(parent)?;
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    fs::rename(&tmp, dest)
}

fn atomic_tmp(dest: &Path) -> Option<PathBuf> {
    let name = dest.file_name()?;
    let mut tmp_name = name.to_os_string();
    tmp_name.push(".tmp");
    Some(dest.with_file_name(tmp_name))
}

/// Fields **Icon info** fills into the repository-icon template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepoIconReadmeFields<'a> {
    /// Worktree folder name.
    pub name: &'a str,
    /// Worktree path. Not a token and not a cache path.
    pub workdir: &'a str,
    /// `{workdir}/.git-mgr/data/icon.svg`.
    pub icon_path: &'a str,
    /// `owner/name` when this worktree is on GitHub.
    pub slug: Option<&'a str>,
    /// About description, or a placeholder when none is stored.
    pub purpose: &'a str,
}

/// About text for the Icon info prompt. Empty and missing files use a placeholder.
#[must_use]
pub fn repo_icon_readme_purpose(workdir: &Path) -> String {
    load_local_about(workdir)
        .map(|text| text.trim().to_string())
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| "(describe the repository purpose)".to_string())
}

/// First line of an app-written `{workdir}/.git-mgr/data/README.md`.
pub const REPO_ICON_README_BANNER_LINE: &str = "> This file is written by Git Manager. The app may refresh it. It stores no tokens and no GitHub cache.";

/// True when the file starts with the app banner, including an older Icon info banner.
#[must_use]
pub fn repo_icon_readme_app_managed(body: &str) -> bool {
    body.trim_start_matches(['\u{feff}', ' ', '\n', '\r'])
        .starts_with("> This file is written by Git Manager.")
}

/// What [`ensure_repo_icon_readme`] did.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RepoIconReadmeEnsure {
    /// Missing, or an app-managed file, was written.
    Wrote,
    /// An existing or tracked file was left alone.
    KeptUser,
}

/// `{workdir}/.git-mgr/data/README.md`.
#[must_use]
pub fn repo_icon_readme_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(REPO_ICON_README_REL)
}

/// Fill `{{name}}` / `{{REPO_NAME}}`, `{{REPO_PURPOSE}}`, `{{workdir}}`, `{{icon_path}}`, and `{{slug}}`.
#[must_use]
pub fn fill_repo_icon_fields(template: &str, fields: &RepoIconReadmeFields<'_>) -> String {
    let slug = fields.slug.unwrap_or("Not on GitHub");
    let name = readme_field(fields.name);
    template
        .replace("{{REPO_NAME}}", &name)
        .replace("{{name}}", &name)
        .replace("{{REPO_PURPOSE}}", &readme_field(fields.purpose))
        .replace("{{workdir}}", &readme_field(fields.workdir))
        .replace("{{icon_path}}", &readme_field(fields.icon_path))
        .replace("{{slug}}", &readme_field(slug))
}

/// Prompt body inside the filled README fence. No opening or closing backtick lines.
#[must_use]
pub fn repo_icon_gen_prompt(template: &str, fields: &RepoIconReadmeFields<'_>) -> Option<String> {
    let readme = render_repo_icon_readme(template, fields);
    let fence = repo_icon_prompt_fence(&readme)?;
    fence_interior(&fence)
}

fn fence_interior(fence: &str) -> Option<String> {
    let open_end = fence.find('\n')?;
    let after = &fence[open_end + 1..];
    let trimmed = after.trim_end_matches(['\n', '\r']);
    let close_at = trimmed.rfind('\n').map(|index| index + 1).unwrap_or(0);
    if !fence_close(&trimmed[close_at..], 3) {
        return None;
    }
    Some(after[..close_at].to_string())
}

/// The `text` fence under the AI prompt heading, including its opening and closing lines.
#[must_use]
pub fn repo_icon_prompt_fence(markdown: &str) -> Option<String> {
    let offset = if let Some(at) = markdown.find("\n## AI prompt\n") {
        at + 1
    } else if markdown.starts_with("## AI prompt\n") {
        0
    } else {
        return None;
    };
    let mut offset = offset;
    while offset < markdown.len() {
        let rest = &markdown[offset..];
        let line_end = rest
            .find('\n')
            .map(|i| offset + i)
            .unwrap_or(markdown.len());
        let line = &markdown[offset..line_end];
        if let Some(ticks) = text_fence_open(line) {
            let mut cursor = if line_end < markdown.len() {
                line_end + 1
            } else {
                line_end
            };
            while cursor < markdown.len() {
                let rest = &markdown[cursor..];
                let next = rest
                    .find('\n')
                    .map(|i| cursor + i)
                    .unwrap_or(markdown.len());
                if fence_close(&markdown[cursor..next], ticks) {
                    let end = if next < markdown.len() {
                        next + 1
                    } else {
                        next
                    };
                    return Some(markdown[offset..end].to_string());
                }
                if next >= markdown.len() {
                    break;
                }
                cursor = next + 1;
            }
        }
        if line_end >= markdown.len() {
            break;
        }
        offset = line_end + 1;
    }
    None
}

fn text_fence_open(line: &str) -> Option<usize> {
    let (ticks, info) = fence_open(line)?;
    if info == "text" {
        Some(ticks)
    } else {
        None
    }
}

fn fence_open(line: &str) -> Option<(usize, &str)> {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return None;
    }
    let ticks = rest.chars().take_while(|ch| *ch == '`').count();
    if ticks < 3 {
        return None;
    }
    let info = rest[ticks..].trim();
    if info.contains('`') {
        return None;
    }
    Some((ticks, info))
}

fn fence_close(line: &str, ticks: usize) -> bool {
    let rest = line.trim_start_matches(' ');
    if line.len() - rest.len() > 3 {
        return false;
    }
    let count = rest.chars().take_while(|ch| *ch == '`').count();
    count >= ticks && rest.len() == count
}

/// Banner plus the filled template.
#[must_use]
pub fn render_repo_icon_readme(template: &str, fields: &RepoIconReadmeFields<'_>) -> String {
    let body = fill_repo_icon_fields(template, fields);
    let mut out = String::with_capacity(REPO_ICON_README_BANNER_LINE.len() + body.len() + 2);
    out.push_str(REPO_ICON_README_BANNER_LINE);
    out.push_str("\n\n");
    out.push_str(body.trim_start_matches(['\n', '\r']));
    if !out.ends_with('\n') {
        out.push('\n');
    }
    out
}

/// Create `.git-mgr`, `data/`, `keep/`, and `resource/` when opening a repository.
///
/// A path that is already a real directory stays. A symlink or a file at one of
/// those names is refused, and nothing is written through it.
pub fn ensure_user_pockets(workdir: &Path) -> io::Result<()> {
    crate::git::with_worktree_operation_io(workdir, "ensure .git-mgr pockets", || {
        ensure_user_pocket_dirs(workdir)?;
        ensure_mgr_readme_file(workdir)?;
        Ok(())
    })
}

/// Create the pocket directories. The caller holds the worktree operation.
pub(crate) fn ensure_user_pocket_dirs(workdir: &Path) -> io::Result<()> {
    let mgr = mgr::mgr_root(workdir);
    ensure_real_dir(&mgr)?;
    for name in [mgr::GIT_MGR_DATA, mgr::GIT_MGR_KEEP, mgr::GIT_MGR_RESOURCE] {
        ensure_real_dir(&mgr.join(name))?;
    }
    Ok(())
}

fn ensure_real_dir(path: &Path) -> io::Result<()> {
    match fs::symlink_metadata(path) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_dir() => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "pocket path is not a directory",
        )),
        Ok(_) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            fs::create_dir(path)?;
            let meta = fs::symlink_metadata(path)?;
            if meta.file_type().is_symlink() || !meta.is_dir() {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    "pocket path is not a directory",
                ));
            }
            Ok(())
        }
        Err(err) => Err(err),
    }
}

/// What to do with `.git-mgr/README.md`.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MgrReadmePlan {
    /// Missing, or an older generated copy. Write the current text.
    Write,
    /// The file is already the current text.
    Current,
    /// The bytes differ from every generated copy. Leave them.
    Keep,
}

/// Current `.git-mgr/README.md`. A byte-for-byte copy of an entry in `earlier`
/// is still the app's file and is replaced by this text. Any other bytes stay.
#[must_use]
pub fn mgr_readme_plan(existing: Option<&str>, current: &str, earlier: &[&str]) -> MgrReadmePlan {
    match existing {
        None => MgrReadmePlan::Write,
        Some(text) if text == current => MgrReadmePlan::Current,
        Some(text) if earlier.contains(&text) => MgrReadmePlan::Write,
        Some(_) => MgrReadmePlan::Keep,
    }
}

/// Full texts of older generated READMEs. Add the previous body here when
/// [`mgr_readme_body`] changes, so an untouched copy is refreshed.
const MGR_README_EARLIER: &[&str] = &[];

/// Kit index for `{workdir}/.git-mgr/README.md`.
#[must_use]
pub fn mgr_readme_body() -> String {
    "\
---
title: \".git-mgr\"
description: \"Folders Git Manager keeps for this repository.\"
version: \"1.0.0\"
status: current
doc_type: index
last_updated: \"2026-12-25\"
---

# .git-mgr

Folders Git Manager keeps for this repository.

## Files

| File | Function |
|------|----------|
| README.md | Generated by Git Manager. Replaced only while every byte still matches a generated copy |
| data/ | App files for this repository, such as the icon and the local description. You may edit the files inside. This folder stays |
| keep/ | Anything you want kept with this repository. You choose the files inside. This folder stays |
| resource/ | Categorized files you add, including folders you create inside. This folder stays |
| github/ | GitHub cache. Hidden from Files. Git Manager writes it |
| worklist/ | Pins and undo. Hidden from Files. Git Manager writes it |
| log/ | A report when a save fails. Hidden from Files. Git Manager writes it |
| library.json | A snapshot of this repository for the repository list. Hidden from Files. Git Manager writes it |
| archive-auto.json | Whether this repository updates its archive on its own. Hidden from Files. Git Manager writes it |
"
    .to_string()
}

/// `{workdir}/.git-mgr/README.md`.
#[must_use]
pub fn mgr_readme_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join(mgr::GIT_MGR_README)
}

/// Write the generated README when it is missing or still a generated copy.
///
/// A file whose bytes differ is left in place. `{workdir}/.git-mgr/data/README.md`
/// is a different file and is not touched. The caller holds the worktree operation.
pub(crate) fn ensure_mgr_readme_file(workdir: &Path) -> io::Result<MgrReadmePlan> {
    apply_mgr_readme(workdir, &mgr_readme_body(), MGR_README_EARLIER)
}

/// Write `current` when the file is missing or equal to one of `earlier`.
pub(crate) fn apply_mgr_readme(
    workdir: &Path,
    current: &str,
    earlier: &[&str],
) -> io::Result<MgrReadmePlan> {
    let dest = mgr_readme_path(workdir);
    if !mgr_readme_dest_is_fixed(&dest) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "readme path is not .git-mgr/README.md",
        ));
    }
    let existing = match fs::symlink_metadata(&dest) {
        Ok(meta) if meta.file_type().is_symlink() || !meta.is_file() => {
            return Ok(MgrReadmePlan::Keep);
        }
        Ok(meta) if meta.len() > LOCAL_ABOUT_MAX_BYTES => return Ok(MgrReadmePlan::Keep),
        Ok(_) => {
            let bytes = fs::read(&dest)?;
            match String::from_utf8(bytes) {
                Ok(text) => Some(text),
                Err(_) => return Ok(MgrReadmePlan::Keep),
            }
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => None,
        Err(err) => return Err(err),
    };
    let plan = mgr_readme_plan(existing.as_deref(), current, earlier);
    if plan == MgrReadmePlan::Write {
        write_atomic(&dest, current)?;
    }
    Ok(plan)
}

fn mgr_readme_dest_is_fixed(dest: &Path) -> bool {
    dest.file_name().and_then(|name| name.to_str()) == Some(mgr::GIT_MGR_README)
        && dest
            .parent()
            .and_then(|parent| parent.file_name())
            .and_then(|name| name.to_str())
            == Some(mgr::GIT_MGR_DIR)
}

/// Write the README when it is missing or already app-managed. A user file is kept.
pub fn ensure_repo_icon_readme(workdir: &Path, body: &str) -> io::Result<RepoIconReadmeEnsure> {
    crate::git::with_worktree_operation_io(workdir, "ensure repository icon README", || {
        let dest = repo_icon_readme_path(workdir);
        if dest.is_file() {
            let meta = fs::metadata(&dest)?;
            if meta.len() > LOCAL_ABOUT_MAX_BYTES {
                return Ok(RepoIconReadmeEnsure::KeptUser);
            }
            let existing = fs::read_to_string(&dest)?;
            if !repo_icon_readme_app_managed(&existing) {
                return Ok(RepoIconReadmeEnsure::KeptUser);
            }
        }
        store_repo_icon_readme(workdir, body)?;
        Ok(RepoIconReadmeEnsure::Wrote)
    })
}

/// Create an automatic README without replacing an existing file.
pub fn create_repo_icon_readme(workdir: &Path, body: &str) -> io::Result<RepoIconReadmeEnsure> {
    if body.is_empty() || u64::try_from(body.len()).unwrap_or(u64::MAX) > LOCAL_ABOUT_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "icon readme is empty or larger than 64 KiB",
        ));
    }
    crate::git::with_worktree_operation_io(workdir, "create repository icon README", || {
        ensure_user_pocket_dirs(workdir)?;
        ensure_mgr_readme_file(workdir)?;
        let path = repo_icon_readme_path(workdir);
        let mut file = match fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(path)
        {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::AlreadyExists => {
                return Ok(RepoIconReadmeEnsure::KeptUser);
            }
            Err(err) => return Err(err),
        };
        file.write_all(body.as_bytes()).map_err(|error| {
            io::Error::new(
                error.kind(),
                format!("icon README may be incomplete: {error}"),
            )
        })?;
        Ok(RepoIconReadmeEnsure::Wrote)
    })
}

/// Overwrite `{workdir}/.git-mgr/data/README.md` only.
pub fn store_repo_icon_readme(workdir: &Path, body: &str) -> io::Result<()> {
    let dest = repo_icon_readme_path(workdir);
    if !repo_icon_readme_dest_is_fixed(&dest) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "readme path is not .git-mgr/data/README.md",
        ));
    }
    let len = u64::try_from(body.len()).unwrap_or(u64::MAX);
    if len == 0 || len > LOCAL_ABOUT_MAX_BYTES {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "icon readme is empty or larger than 64 KiB",
        ));
    }
    crate::git::with_worktree_operation_io(workdir, "save repository icon README", || {
        write_atomic(&dest, body)
    })
}

fn repo_icon_readme_dest_is_fixed(dest: &Path) -> bool {
    if dest.file_name().and_then(|name| name.to_str()) != Some("README.md") {
        return false;
    }
    let Some(data) = dest.parent() else {
        return false;
    };
    if data.file_name().and_then(|name| name.to_str()) != Some("data") {
        return false;
    }
    let Some(mgr) = data.parent() else {
        return false;
    };
    mgr.file_name().and_then(|name| name.to_str()) == Some(mgr::GIT_MGR_DIR)
}

fn readme_field(text: &str) -> String {
    text.replace(['\n', '\r'], " ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_about_round_trip_clamps_and_rejects_unknown_version() {
        let body = local_about_body("  Hello  ", true);
        let parsed = parse_local_about(&body).expect("parse");
        assert_eq!(parsed.description, "Hello");
        assert!(parsed.pending);
        let older = parse_local_about(r#"{"version":1,"description":"kept"}"#).expect("old");
        assert_eq!(older.description, "kept");
        assert!(!older.pending);
        assert!(parse_local_about(r#"{"version":2,"description":"x"}"#).is_none());
        assert!(parse_local_about("not json").is_none());
        let tmp = tempfile::tempdir().expect("temp");
        store_local_about(tmp.path(), "Saved here", false).expect("store");
        assert_eq!(
            local_about_path(tmp.path()),
            tmp.path().join(".git-mgr/data/about.json")
        );
        assert_eq!(load_local_about(tmp.path()).as_deref(), Some("Saved here"));
        assert!(pending_local_description(tmp.path()).is_none());
        store_local_about(tmp.path(), "Waiting", true).expect("pending");
        assert_eq!(
            pending_local_description(tmp.path()).as_deref(),
            Some("Waiting")
        );
        assert_eq!(about_description_with_pending("server", Some("")), "");
        assert_eq!(
            about_description_with_pending("server", Some("local")),
            "local"
        );
        assert_eq!(about_description_with_pending("server", None), "server");
    }

    #[test]
    fn pending_about_map_round_trip_clears_and_rejects_bad_slugs() {
        let tmp = tempfile::tempdir().expect("temp");
        store_pending_about(tmp.path(), "Owner/Name", "  Cloud  ").expect("store");
        store_pending_about(tmp.path(), "other/repo", "Keep").expect("second");
        assert_eq!(
            pending_about_path(tmp.path()),
            tmp.path().join(".git-mgr/data/about-pending.json")
        );
        assert_eq!(
            load_pending_about(tmp.path(), "owner/name").as_deref(),
            Some("Cloud")
        );
        assert_eq!(
            load_pending_about(tmp.path(), "other/repo").as_deref(),
            Some("Keep")
        );
        assert!(load_pending_about(tmp.path(), "no-slash").is_none());
        assert!(store_pending_about(tmp.path(), "../etc", "no").is_err());
        clear_pending_about(tmp.path(), "owner/name").expect("clear");
        assert!(load_pending_about(tmp.path(), "owner/name").is_none());
        assert_eq!(
            load_pending_about(tmp.path(), "other/repo").as_deref(),
            Some("Keep")
        );
        clear_pending_about(tmp.path(), "other/repo").expect("clear last");
        assert!(!pending_about_path(tmp.path()).exists());
        assert!(parse_pending_about(r#"{"version":2,"repos":{}}"#).is_none());
    }

    const RED_ICON: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;

    fn write_icon(dir: &Path, body: &[u8]) -> PathBuf {
        let path = repo_icon_path(dir);
        fs::create_dir_all(path.parent().expect("parent")).expect("dir");
        fs::write(&path, body).expect("icon");
        path
    }

    fn stamp_after(path: &Path, base: SystemTime, secs: u64) {
        fs::File::options()
            .write(true)
            .open(path)
            .expect("open")
            .set_modified(base + std::time::Duration::from_secs(secs))
            .expect("mtime");
    }

    fn center_red(pixels: &RepoIconPixels) -> bool {
        let x = pixels.width / 2;
        let y = pixels.height / 2;
        let i = usize::try_from((y * pixels.width + x) * 4).expect("index");
        pixels.rgba[i] > pixels.rgba[i + 2].saturating_add(80)
    }

    #[test]
    fn repo_icon_loads_valid_svg_and_falls_back() {
        let tmp = tempfile::tempdir().expect("temp");
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).is_none());
        let path = write_icon(tmp.path(), RED_ICON.as_bytes());
        assert_eq!(path, tmp.path().join(".git-mgr/data/icon.svg"));
        let pixels = load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).expect("icon");
        assert_eq!(pixels.width, REPO_ICON_LIBRARY_PX);
        assert_eq!(pixels.height, REPO_ICON_LIBRARY_PX);
        assert!(center_red(&pixels));
        let mtime = fs::metadata(&path)
            .expect("meta")
            .modified()
            .expect("mtime");
        fs::write(&path, b"not an svg").expect("replace");
        fs::File::options()
            .write(true)
            .open(&path)
            .expect("open")
            .set_modified(mtime)
            .expect("mtime");
        let cached = load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).expect("cached");
        assert_eq!(cached, pixels);
        let later = mtime + std::time::Duration::from_secs(5);
        fs::File::options()
            .write(true)
            .open(&path)
            .expect("open")
            .set_modified(later)
            .expect("later");
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).is_none());
        write_icon(
            tmp.path(),
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>"#,
        );
        stamp_after(&path, later, 10);
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_CATALOG_PX).is_none());
        let oversize = vec![b'x'; usize::try_from(REPO_ICON_MAX_BYTES).expect("cap") + 1];
        write_icon(tmp.path(), &oversize);
        stamp_after(&path, later, 20);
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).is_none());
        write_icon(tmp.path(), RED_ICON.as_bytes());
        stamp_after(&path, later, 30);
        let again = load_repo_icon_pixels(tmp.path(), REPO_ICON_CATALOG_PX).expect("again");
        assert_eq!(again.width, REPO_ICON_CATALOG_PX);
        assert!(center_red(&again));
        assert!(load_repo_icon_pixels(tmp.path(), 0).is_none());
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_CATALOG_PX + 1).is_none());
        fs::remove_file(&path).expect("delete icon");
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).is_none());
        write_icon(tmp.path(), b"not an svg");
        stamp_after(&path, later, 30);
        assert!(
            load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).is_none(),
            "a deleted icon must not keep the previous decode"
        );
    }

    #[test]
    fn install_repo_icon_writes_only_the_fixed_svg() {
        let tmp = tempfile::tempdir().expect("temp");
        let red = RED_ICON.as_bytes();
        install_repo_icon(tmp.path(), red).expect("install");
        let dest = repo_icon_path(tmp.path());
        assert_eq!(dest, tmp.path().join(".git-mgr/data/icon.svg"));
        assert_eq!(fs::read(&dest).expect("read"), red);
        assert!(!tmp.path().join("icon.svg").exists());
        assert!(!tmp.path().join(".git-mgr/icon.svg").exists());
        assert!(!tmp.path().join(".git-mgr/data/other.svg").exists());
        let pixels = load_repo_icon_pixels(tmp.path(), REPO_ICON_LIBRARY_PX).expect("paint");
        assert!(center_red(&pixels));
        assert!(install_repo_icon(tmp.path(), b"not svg").is_err());
        assert_eq!(fs::read(&dest).expect("kept"), red);
        assert!(install_repo_icon(tmp.path(), b"\x89PNG\r\n").is_err());
        assert!(install_repo_icon(
            tmp.path(),
            br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>"#,
        )
        .is_err());
        assert_eq!(fs::read(&dest).expect("still"), red);
        let oversize = vec![b'x'; usize::try_from(REPO_ICON_MAX_BYTES).expect("cap") + 1];
        assert!(install_repo_icon(tmp.path(), &oversize).is_err());
        assert!(!repo_icon_source_name_allowed(Path::new("icon.png")));
        assert!(!repo_icon_source_name_allowed(Path::new("icon.svg.bak")));
        assert!(repo_icon_source_name_allowed(Path::new(
            "/tmp/elsewhere/Icon.SVG"
        )));
        let png = tmp.path().join("pic.png");
        fs::write(&png, b"\x89PNG\r\n").expect("png");
        assert!(install_repo_icon_from(tmp.path(), &png).is_err());
        assert_eq!(fs::read(&dest).expect("untouched"), red);
        let blue = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(20,40,220)"/></svg>"#;
        let outside = tmp.path().join("escape.svg");
        fs::write(&outside, blue).expect("outside");
        install_repo_icon_from(tmp.path(), &outside).expect("from svg");
        assert_eq!(fs::read(&dest).expect("copied"), blue);
        assert!(outside.exists());
        install_repo_icon(tmp.path(), blue).expect("replace");
        assert_eq!(fs::read(&dest).expect("blue"), blue);
        assert!(load_repo_icon_pixels(tmp.path(), REPO_ICON_CATALOG_PX).is_some());
    }

    #[test]
    fn mgr_readme_is_written_kept_and_refreshed() {
        let body = mgr_readme_body();
        assert!(body.starts_with("---\n"));
        assert!(body.contains("doc_type: index\n"));
        assert!(!body.contains("\nrelated:"));
        assert!(body.contains("# .git-mgr\n"));
        assert!(body.contains("| github/ |"));
        assert!(body.contains("| keep/ |"));
        assert!(body.contains("| resource/ |"));
        assert!(body.contains("| log/ |"));
        let old = body.replace("version: \"1.0.0\"", "version: \"0.9.0\"");
        assert_ne!(old, body);
        assert_eq!(mgr_readme_plan(None, &body, &[&old]), MgrReadmePlan::Write);
        assert_eq!(
            mgr_readme_plan(Some(&body), &body, &[&old]),
            MgrReadmePlan::Current
        );
        assert_eq!(
            mgr_readme_plan(Some(&old), &body, &[&old]),
            MgrReadmePlan::Write
        );
        let mut custom = body.clone();
        custom.push('x');
        assert_eq!(
            mgr_readme_plan(Some(&custom), &body, &[&old]),
            MgrReadmePlan::Keep
        );

        let tmp = tempfile::tempdir().expect("temp");
        fs::create_dir_all(tmp.path().join(".git-mgr/data")).expect("data");
        fs::write(tmp.path().join(".git-mgr/data/README.md"), "icon how-to\n").expect("icon");
        assert_eq!(
            apply_mgr_readme(tmp.path(), &body, &[]).expect("create"),
            MgrReadmePlan::Write
        );
        assert_eq!(
            fs::read_to_string(mgr_readme_path(tmp.path())).expect("read"),
            body
        );
        assert_eq!(
            fs::read_to_string(tmp.path().join(".git-mgr/data/README.md")).expect("icon read"),
            "icon how-to\n"
        );
        assert_eq!(
            ensure_mgr_readme_file(tmp.path()).expect("current"),
            MgrReadmePlan::Current
        );
        fs::write(mgr_readme_path(tmp.path()), &old).expect("old");
        assert_eq!(
            apply_mgr_readme(tmp.path(), &body, &[&old]).expect("refresh"),
            MgrReadmePlan::Write
        );
        assert_eq!(
            fs::read_to_string(mgr_readme_path(tmp.path())).expect("refreshed"),
            body
        );
        fs::write(mgr_readme_path(tmp.path()), &custom).expect("custom");
        assert_eq!(
            ensure_mgr_readme_file(tmp.path()).expect("keep"),
            MgrReadmePlan::Keep
        );
        assert_eq!(
            fs::read_to_string(mgr_readme_path(tmp.path())).expect("still custom"),
            custom
        );
    }

    #[test]
    fn user_pockets_are_real_directories() {
        let tmp = tempfile::tempdir().expect("temp");
        ensure_user_pocket_dirs(tmp.path()).expect("pockets");
        for name in ["data", "keep", "resource"] {
            let path = tmp.path().join(".git-mgr").join(name);
            let meta = fs::symlink_metadata(&path).expect("meta");
            assert!(meta.is_dir());
            assert!(!meta.file_type().is_symlink());
        }
        ensure_user_pocket_dirs(tmp.path()).expect("again");
        let outside = tempfile::tempdir().expect("outside");
        let linked = tempfile::tempdir().expect("linked");
        std::os::unix::fs::symlink(outside.path(), linked.path().join(".git-mgr")).expect("link");
        assert!(ensure_user_pocket_dirs(linked.path()).is_err());
        assert!(!outside.path().join("keep").exists());
    }

    #[test]
    fn bug21_icon_install_refuses_onload() {
        let tmp = tempfile::tempdir().expect("temp");
        let bytes = br#"<svg width="8" height="8" onload="alert(1)"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
        let err = install_repo_icon(tmp.path(), bytes);
        assert!(matches!(err, Err(RepoIconInstallError::External)));
        assert!(!repo_icon_path(tmp.path()).exists());
    }

    #[test]
    fn repo_icon_does_not_replace_conflict_marks() {
        const HOST: &str = include_str!("../app/window/preview_host.rs");
        assert!(HOST.contains("from_icon_name(crate::identity::APP_ICON_SYMBOLIC)"));
        assert!(HOST.contains("from_icon_name(\"github-symbolic\")"));
        assert!(!HOST.contains("load_repo_icon_pixels"));
        assert!(!HOST.contains("icon.svg"));
    }

    #[test]
    fn icon_readme_overwrites_only_the_fixed_path() {
        let template = "# Repository icon\n\n**Repository:** {{name}}\n**Folder:** {{workdir}}\n**Icon file:** {{icon_path}}\n**GitHub:** {{slug}}\n";
        let fields = RepoIconReadmeFields {
            name: "git-manager",
            workdir: "/home/stubb/code/git-manager",
            icon_path: "/home/stubb/code/git-manager/.git-mgr/data/icon.svg",
            slug: Some("shainemeister/git-manager"),
            purpose: "a Git history viewer",
        };
        let body = render_repo_icon_readme(template, &fields);
        assert!(body.starts_with("> This file is written by Git Manager."));
        assert!(body.contains("The app may refresh it."));
        assert!(body.contains("**Repository:** git-manager"));
        assert!(body.contains("**Folder:** /home/stubb/code/git-manager"));
        assert!(body.contains(".git-mgr/data/icon.svg"));
        assert!(body.contains("**GitHub:** shainemeister/git-manager"));
        assert!(!body.contains("{{"));
        assert!(!body.contains("library.json"));
        assert!(!body.contains("worklist"));
        assert!(!body.contains("github/about"));
        assert!(!body.contains("Authorization"));
        let plain = render_repo_icon_readme(
            template,
            &RepoIconReadmeFields {
                slug: None,
                ..fields
            },
        );
        assert!(plain.contains("**GitHub:** Not on GitHub"));
        let prompted = render_repo_icon_readme(
            "what single silhouette reads as {{REPO_NAME}} ({{REPO_PURPOSE}})?",
            &fields,
        );
        assert!(prompted.contains("git-manager (a Git history viewer)"));
        assert!(!prompted.contains("{{REPO_"));
        let tmp = tempfile::tempdir().expect("temp");
        assert_eq!(
            repo_icon_readme_purpose(tmp.path()),
            "(describe the repository purpose)"
        );
        store_repo_icon_readme(tmp.path(), &body).expect("write");
        let dest = repo_icon_readme_path(tmp.path());
        assert_eq!(dest, tmp.path().join(".git-mgr/data/README.md"));
        assert_eq!(fs::read_to_string(&dest).expect("read"), body);
        assert!(!tmp.path().join(".git-mgr/README.md").exists());
        assert!(!dest.with_extension("md.tmp").exists());
        store_repo_icon_readme(tmp.path(), &plain).expect("overwrite");
        assert_eq!(fs::read_to_string(&dest).expect("again"), plain);
        assert!(store_repo_icon_readme(tmp.path(), "").is_err());
        assert_eq!(fs::read_to_string(&dest).expect("kept"), plain);
        fs::write(&dest, "# My notes\n").expect("user");
        assert_eq!(
            ensure_repo_icon_readme(tmp.path(), &body).expect("skip"),
            RepoIconReadmeEnsure::KeptUser
        );
        assert_eq!(
            fs::read_to_string(&dest).expect("untouched"),
            "# My notes\n"
        );
        fs::remove_file(&dest).expect("remove");
        assert_eq!(
            ensure_repo_icon_readme(tmp.path(), &body).expect("create"),
            RepoIconReadmeEnsure::Wrote
        );
        assert!(repo_icon_readme_app_managed(
            &fs::read_to_string(&dest).expect("app")
        ));
        let older =
            format!("> This file is written by Git Manager. **Icon info** overwrites it.\n\nold\n");
        fs::write(&dest, &older).expect("old banner");
        assert_eq!(
            ensure_repo_icon_readme(tmp.path(), &plain).expect("refresh"),
            RepoIconReadmeEnsure::Wrote
        );
        let template =
            "intro\n## AI prompt\n\n```text\nreads as {{REPO_NAME}} ({{REPO_PURPOSE}})\n```\n";
        let readme = render_repo_icon_readme(template, &fields);
        let prompt = repo_icon_gen_prompt(template, &fields).expect("fence");
        let fence = repo_icon_prompt_fence(&readme).expect("readme fence");
        assert!(fence.contains(&prompt));
        assert!(!prompt.contains('`'));
        assert_eq!(prompt, "reads as git-manager (a Git history viewer)\n");
        let wide = "before\n## AI prompt\n\n````text\n{{REPO_NAME}}\n````\n";
        let wide_readme = render_repo_icon_readme(wide, &fields);
        let wide_prompt = repo_icon_gen_prompt(wide, &fields).expect("wide");
        assert!(wide_readme.contains(&wide_prompt));
        assert_eq!(wide_prompt, "git-manager\n");
        assert!(repo_icon_gen_prompt("no fence", &fields).is_none());
    }
}
