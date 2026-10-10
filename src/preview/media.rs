//! GTK-free media kind, jail, and caps for Files/GitHub/History preview.
//! Paint lives in `paint.rs`; PDF hayro in `pdf.rs`. Untrusted bytes are data.

#![allow(dead_code)]

use std::path::{Component, Path, PathBuf};

use crate::workdir::{self, WorkdirError};

/// Image (raster + SVG) file-size cap.
pub const IMAGE_BYTES_MAX: u64 = 20 * 1024 * 1024;
/// PDF file-size cap.
pub const PDF_BYTES_MAX: u64 = 30 * 1024 * 1024;
/// Decode pixel cap on width or height.
pub const DECODE_PIXEL_MAX: u32 = 8192;
/// SVG raster long-edge cap.
pub const SVG_RASTER_LONG_EDGE_MAX: u32 = 4096;
/// Repository icon file cap. Same 64 KiB order as about.json, not [`IMAGE_BYTES_MAX`].
pub const REPO_ICON_BYTES_MAX: u64 = 64 * 1024;
/// Repository icon raster is a square at most this many pixels.
/// Matches the shared-card emblem. List rasters stay at or under this edge.
pub const REPO_ICON_EDGE_MAX: u32 = 128;

const _: () = assert!(REPO_ICON_BYTES_MAX < IMAGE_BYTES_MAX);
const _: () = assert!(REPO_ICON_BYTES_MAX == 64 * 1024);
/// PDF pages decoded for preview.
pub const PDF_PREVIEW_PAGES: u32 = 1;

/// Media classifier result. Text / Markdown / Binary stay other owners.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum PreviewKind {
    Raster,
    Svg,
    Pdf,
}

/// Why a media src is not a jailed load.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaDeny {
    Scheme,
    Absolute,
    GitDir,
    AppDir,
    Outside,
    Oversize,
}

/// Extension-first kind. `sniff` is optional header bytes and is never executed.
#[must_use]
pub fn preview_kind(rel: &Path, sniff: Option<&[u8]>) -> Option<PreviewKind> {
    let kind = kind_from_extension(rel)?;
    let _ = sniff.and_then(magic_kind);
    Some(kind)
}

fn kind_from_extension(rel: &Path) -> Option<PreviewKind> {
    let ext = rel.extension()?.to_str()?.to_ascii_lowercase();
    match ext.as_str() {
        "jpg" | "jpeg" | "png" | "bmp" => Some(PreviewKind::Raster),
        "svg" => Some(PreviewKind::Svg),
        "pdf" => Some(PreviewKind::Pdf),
        _ => None,
    }
}

/// Header prefixes only. Do not decode, script, or follow refs.
pub fn magic_kind(bytes: &[u8]) -> Option<PreviewKind> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some(PreviewKind::Raster);
    }
    if bytes.starts_with(b"BM") {
        return Some(PreviewKind::Raster);
    }
    if bytes.starts_with(b"%PDF") {
        return Some(PreviewKind::Pdf);
    }
    let trimmed = bytes.trim_ascii_start();
    if trimmed.starts_with(b"<svg") || trimmed.starts_with(b"<SVG") {
        return Some(PreviewKind::Svg);
    }
    None
}

#[must_use]
pub fn preview_scheme_denied(src: &str) -> bool {
    scheme_denied(src.trim())
}

fn scheme_denied(src: &str) -> bool {
    let lower = src.to_ascii_lowercase();
    lower.starts_with("http:")
        || lower.starts_with("https:")
        || lower.starts_with("file:")
        || lower.starts_with("data:")
        || lower.starts_with("javascript:")
}

fn host_absolute(src: &str) -> bool {
    if Path::new(src).is_absolute() || src.starts_with('\\') || src.starts_with("//") {
        return true;
    }
    let bytes = src.as_bytes();
    bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/')
}

fn normalize_preview_rel(rel: &Path) -> Result<PathBuf, MediaDeny> {
    let mut out = PathBuf::new();
    for component in rel.components() {
        match component {
            Component::CurDir => {}
            Component::Normal(name) if name == ".git" => return Err(MediaDeny::GitDir),
            Component::Normal(name) => out.push(name),
            Component::ParentDir => {
                if !out.pop() {
                    return Err(MediaDeny::Outside);
                }
            }
            Component::Prefix(_) | Component::RootDir => return Err(MediaDeny::Absolute),
        }
    }
    if !crate::worktree::mgr::allow_files_rel(&out) {
        return Err(MediaDeny::AppDir);
    }
    Ok(out)
}

/// Jail a preview src: deny schemes, host-absolute paths, `.git`, hidden
/// `.git-mgr` paths, and `..` that leaves the worktree. `.git-mgr/data/**`
/// is allowed ([`crate::worktree::mgr::allow_files_rel`]). Then [`workdir::jail_abs`].
pub fn jail_preview_src(workdir: &Path, src: &str) -> Result<PathBuf, MediaDeny> {
    let src = src.trim();
    if src.is_empty() {
        return Err(MediaDeny::Outside);
    }
    if scheme_denied(src) {
        return Err(MediaDeny::Scheme);
    }
    if host_absolute(src) {
        return Err(MediaDeny::Absolute);
    }
    let normalized = normalize_preview_rel(Path::new(src))?;
    workdir::jail_abs(workdir, &normalized).map_err(|err| match err {
        WorkdirError::GitDir => MediaDeny::GitDir,
        WorkdirError::AppDir => MediaDeny::AppDir,
        WorkdirError::Outside | WorkdirError::NotFound | WorkdirError::InvalidName => {
            MediaDeny::Outside
        }
        WorkdirError::Exists | WorkdirError::InsideSource | WorkdirError::Io(_) => {
            MediaDeny::Outside
        }
    })
}

#[must_use]
pub fn media_byte_cap(kind: PreviewKind) -> u64 {
    match kind {
        PreviewKind::Raster | PreviewKind::Svg => IMAGE_BYTES_MAX,
        PreviewKind::Pdf => PDF_BYTES_MAX,
    }
}

#[must_use]
pub fn media_bytes_allowed(kind: PreviewKind, byte_len: u64) -> bool {
    byte_len <= media_byte_cap(kind)
}

/// Successful media load requires a kind and a byte length within the cap.
pub fn media_load_kind(kind: PreviewKind, byte_len: u64) -> Result<PreviewKind, MediaDeny> {
    if media_bytes_allowed(kind, byte_len) {
        Ok(kind)
    } else {
        Err(MediaDeny::Oversize)
    }
}

#[must_use]
pub fn decode_pixels_allowed(width: u32, height: u32) -> bool {
    width > 0 && height > 0 && width <= DECODE_PIXEL_MAX && height <= DECODE_PIXEL_MAX
}

#[must_use]
pub fn svg_raster_edge_allowed(long_edge: u32) -> bool {
    long_edge > 0 && long_edge <= SVG_RASTER_LONG_EDGE_MAX
}

/// Source pixels per texture pixel. 1 when the SVG is not scaled down.
#[must_use]
pub fn svg_raster_factor(src_w: u32, src_h: u32) -> f64 {
    let Some((out_w, out_h)) = svg_output_size(src_w, src_h) else {
        return 1.0;
    };
    if out_w == 0 || out_h == 0 {
        return 1.0;
    }
    let sx = f64::from(src_w) / f64::from(out_w);
    let sy = f64::from(src_h) / f64::from(out_h);
    let factor = sx.max(sy);
    if factor.is_finite() && factor > 0.0 {
        factor
    } else {
        1.0
    }
}

/// Scale SVG raster output to the long-edge cap. `None` when the size is unusable.
#[must_use]
pub fn svg_output_size(width: u32, height: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 {
        return None;
    }
    let long = width.max(height);
    let (mut out_w, mut out_h) = (width, height);
    if long > SVG_RASTER_LONG_EDGE_MAX {
        let scale = f64::from(SVG_RASTER_LONG_EDGE_MAX) / f64::from(long);
        out_w = ((f64::from(width) * scale).round() as u32).max(1);
        out_h = ((f64::from(height) * scale).round() as u32).max(1);
    }
    if !decode_pixels_allowed(out_w, out_h) || !svg_raster_edge_allowed(out_w.max(out_h)) {
        return None;
    }
    Some((out_w, out_h))
}

/// Repository icon edge. Not the preview long-edge cap.
#[must_use]
pub fn repo_icon_edge_allowed(edge: u32) -> bool {
    edge > 0 && edge <= REPO_ICON_EDGE_MAX
}

/// Fit an SVG inside a square `edge`, preserving aspect. Scale is uniform.
#[must_use]
pub fn svg_icon_fit(src_w: f32, src_h: f32, edge: u32) -> Option<(u32, u32, f32)> {
    if !repo_icon_edge_allowed(edge) || !(src_w > 0.0 && src_h > 0.0) {
        return None;
    }
    if !src_w.is_finite() || !src_h.is_finite() {
        return None;
    }
    let edge_f = edge as f32;
    let scale = (edge_f / src_w).min(edge_f / src_h);
    if !scale.is_finite() || scale <= 0.0 {
        return None;
    }
    let out_w = (src_w * scale).round().max(1.0);
    let out_h = (src_h * scale).round().max(1.0);
    if !out_w.is_finite() || !out_h.is_finite() {
        return None;
    }
    let out_w = out_w as u32;
    let out_h = out_h as u32;
    if out_w == 0 || out_h == 0 || out_w > edge || out_h > edge {
        return None;
    }
    Some((out_w, out_h, scale))
}

/// PDF page size in points → preview pixels at 96 dpi, capped.
#[must_use]
pub fn pdf_page_pixel_size(width_pt: f64, height_pt: f64) -> Option<(i32, i32)> {
    if !(width_pt > 0.0 && height_pt > 0.0) || !width_pt.is_finite() || !height_pt.is_finite() {
        return None;
    }
    const DPI: f64 = 96.0;
    let mut width = width_pt * (DPI / 72.0);
    let mut height = height_pt * (DPI / 72.0);
    let long = width.max(height);
    let cap = f64::from(DECODE_PIXEL_MAX);
    if long > cap {
        let scale = cap / long;
        width *= scale;
        height *= scale;
    }
    let width = width.round() as i32;
    let height = height.round() as i32;
    if width <= 0 || height <= 0 {
        return None;
    }
    let Ok(w) = u32::try_from(width) else {
        return None;
    };
    let Ok(h) = u32::try_from(height) else {
        return None;
    };
    if !decode_pixels_allowed(w, h) {
        return None;
    }
    Some((width, height))
}

/// External href / network in SVG markup. Local fragment refs stay allowed.
/// Does not rasterize or execute.
#[must_use]
pub fn svg_external_denied(svg: &str) -> bool {
    svg_ref_values(svg)
        .iter()
        .any(|value| ref_is_external(value))
}

fn ref_is_external(value: &str) -> bool {
    let value = value.trim();
    if value.is_empty() || value.starts_with('#') {
        return false;
    }
    scheme_denied(value) || value.starts_with("//") || host_absolute(value)
}

fn svg_ref_values(svg: &str) -> Vec<String> {
    let mut out = Vec::new();
    let lower = svg.to_ascii_lowercase();
    collect_attr_values(&lower, svg, "href=", &mut out);
    collect_attr_values(&lower, svg, "src=", &mut out);
    collect_url_values(&lower, svg, &mut out);
    out
}

fn collect_attr_values(lower: &str, orig: &str, needle: &str, out: &mut Vec<String>) {
    let mut from = 0;
    while let Some(idx) = lower[from..].find(needle) {
        let start = from + idx + needle.len();
        if let Some((value, consumed)) = quoted_or_token(&orig[start..]) {
            out.push(value);
            from = start + consumed;
        } else {
            from = start;
        }
    }
}

fn collect_url_values(lower: &str, orig: &str, out: &mut Vec<String>) {
    let mut from = 0;
    while let Some(idx) = lower[from..].find("url(") {
        let start = from + idx + 4;
        let rest = orig[start..].trim_start();
        let skipped = orig[start..].len() - rest.len();
        if let Some((value, consumed)) = url_inner(rest) {
            out.push(value);
            from = start + skipped + consumed;
        } else {
            from = start + 1;
        }
    }
}

fn quoted_or_token(s: &str) -> Option<(String, usize)> {
    let trimmed = s.trim_start();
    let lead = s.len() - trimmed.len();
    let bytes = trimmed.as_bytes();
    if bytes.first().is_some_and(|b| *b == b'"' || *b == b'\'') {
        let quote = bytes[0];
        let end = trimmed.as_bytes()[1..]
            .iter()
            .position(|b| *b == quote)
            .map(|i| i + 1)?;
        let value = trimmed[1..end].to_string();
        return Some((value, lead + end + 1));
    }
    let end = trimmed
        .find(|c: char| c.is_whitespace() || c == '>' || c == '/')
        .unwrap_or(trimmed.len());
    if end == 0 {
        return None;
    }
    Some((trimmed[..end].to_string(), lead + end))
}

fn url_inner(s: &str) -> Option<(String, usize)> {
    let bytes = s.as_bytes();
    if bytes.first().is_some_and(|b| *b == b'"' || *b == b'\'') {
        let quote = bytes[0];
        let end = s.as_bytes()[1..]
            .iter()
            .position(|b| *b == quote)
            .map(|i| i + 1)?;
        let value = s[1..end].to_string();
        let after = end + 1;
        let close = s[after..].find(')').map(|i| after + i + 1).unwrap_or(after);
        return Some((value, close));
    }
    let end = s.find(')')?;
    Some((s[..end].trim().to_string(), end + 1))
}

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
