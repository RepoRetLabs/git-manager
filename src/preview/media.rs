//! GTK-free media kind and caps for Files/GitHub/History preview.
//! Jail and SVG external-ref checks live in [`super::safety`] and are
//! re-exported here. Scheme denial is re-exported for tests. Paint lives in
//! `paint.rs`; PDF hayro in `pdf.rs`. Untrusted bytes are data.

// `svg_external_denied` stays re-exported. Gates call `svg_risk_denied`.
#![allow(dead_code, unused_imports)]

use std::path::Path;

#[cfg(test)]
pub use super::safety::preview_scheme_denied;
pub use super::safety::{jail_preview_src, svg_external_denied, svg_risk_denied, MediaDeny};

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

/// Extension first. Header bytes confirm that kind and are never executed.
/// Magic that names a different kind refuses the heavy decoder. Magic that
/// names nothing leaves the extension, so a silent header is not a veto.
/// Magic without a matching extension never selects a decoder.
#[must_use]
pub fn preview_kind(rel: &Path, sniff: Option<&[u8]>) -> Option<PreviewKind> {
    let ext = kind_from_extension(rel)?;
    let Some(bytes) = sniff else {
        return Some(ext);
    };
    match magic_kind(bytes) {
        Some(found) if found == ext => Some(ext),
        Some(_) => None,
        None => Some(ext),
    }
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
///
/// A BMP header is a disagreement only at offset 0 when the file-header
/// length is real. `%PDF` anywhere in the first 1024 bytes is a PDF, so
/// leading junk that starts with `BM` does not take a PDF away.
pub fn magic_kind(bytes: &[u8]) -> Option<PreviewKind> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) || bytes.starts_with(&[0x89, b'P', b'N', b'G']) {
        return Some(PreviewKind::Raster);
    }
    if pdf_marker_within(bytes) {
        return Some(PreviewKind::Pdf);
    }
    if bmp_header_at_start(bytes) {
        return Some(PreviewKind::Raster);
    }
    let trimmed = bytes.trim_ascii_start();
    if trimmed.starts_with(b"<svg") || trimmed.starts_with(b"<SVG") {
        return Some(PreviewKind::Svg);
    }
    None
}

/// BITMAPFILEHEADER is 14 bytes. The size at offset 2 is the file length,
/// and the pixel offset at 10 has to sit inside that length.
fn bmp_header_at_start(bytes: &[u8]) -> bool {
    if bytes.len() < 14 || !bytes.starts_with(b"BM") {
        return false;
    }
    let mut size_bytes = [0u8; 4];
    let mut offset_bytes = [0u8; 4];
    size_bytes.copy_from_slice(&bytes[2..6]);
    offset_bytes.copy_from_slice(&bytes[10..14]);
    let size = u32::from_le_bytes(size_bytes);
    let offset = u32::from_le_bytes(offset_bytes);
    size >= 14 && offset >= 14 && offset <= size
}

fn pdf_marker_within(bytes: &[u8]) -> bool {
    let window = bytes.get(..1024).unwrap_or(bytes);
    window.windows(4).any(|chunk| chunk == b"%PDF")
}

#[must_use]
pub fn media_byte_cap(kind: PreviewKind) -> u64 {
    super::registry::byte_cap_for_media(kind)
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

#[cfg(test)]
#[path = "media_tests.rs"]
mod tests;
