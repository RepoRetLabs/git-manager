//! Raster header and RGBA decode, and the square SVG icon decode. No GTK texture.

use std::io::{BufReader, Read};
use std::path::Path;

use super::media::{self, PreviewKind};
use super::svg_raster;

/// What the header says before a pixel decode.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RasterHeader {
    Ready,
    OverLimit,
    Unreadable,
}

/// Pixels from a raster decode, or why it was not painted.
pub(crate) enum RasterDecode {
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
    },
    OverLimit,
    Unreadable,
}

/// Byte cap and pixel cap from the header. Does not expand the pixels.
pub(crate) fn raster_header(bytes: &[u8]) -> RasterHeader {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if media::media_load_kind(PreviewKind::Raster, len).is_err() {
        return RasterHeader::OverLimit;
    }
    let Ok(reader) = image::ImageReader::new(std::io::Cursor::new(bytes)).with_guessed_format()
    else {
        return RasterHeader::Unreadable;
    };
    let Ok((width, height)) = reader.into_dimensions() else {
        return RasterHeader::Unreadable;
    };
    if media::decode_pixels_allowed(width, height) {
        RasterHeader::Ready
    } else {
        RasterHeader::OverLimit
    }
}

/// Decode on a worker. The texture is built later on the UI thread.
pub(crate) fn decode_raster(bytes: &[u8]) -> RasterDecode {
    match raster_header(bytes) {
        RasterHeader::OverLimit => RasterDecode::OverLimit,
        RasterHeader::Unreadable => RasterDecode::Unreadable,
        RasterHeader::Ready => match raster_rgba(bytes) {
            Some((width, height, rgba)) => RasterDecode::Image {
                width,
                height,
                rgba,
            },
            None => RasterDecode::Unreadable,
        },
    }
}

pub(crate) fn raster_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if !media::decode_pixels_allowed(width, height) {
        return None;
    }
    Some((width, height, rgba.into_raw()))
}

/// Pixel size of a jpeg, png, bmp, or svg. Pdf and every other kind are `None`.
/// SVG markup that [`svg_raster::tree_from_bytes`] refuses has no size.
pub(crate) fn still_pixel_size(rel: &Path, file: std::fs::File) -> Option<(u32, u32)> {
    match media::preview_kind(rel, None)? {
        PreviewKind::Raster => raster_pixel_size(file),
        PreviewKind::Svg => svg_pixel_size(file),
        PreviewKind::Pdf => None,
    }
}

fn raster_pixel_size(file: std::fs::File) -> Option<(u32, u32)> {
    let reader = image::ImageReader::new(BufReader::new(file))
        .with_guessed_format()
        .ok()?;
    match reader.format()? {
        image::ImageFormat::Jpeg | image::ImageFormat::Png | image::ImageFormat::Bmp => {}
        _ => return None,
    }
    let (width, height) = reader.into_dimensions().ok()?;
    if width == 0 || height == 0 {
        None
    } else {
        Some((width, height))
    }
}

fn svg_pixel_size(mut file: std::fs::File) -> Option<(u32, u32)> {
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let tree = svg_raster::tree_from_bytes(&bytes)?;
    let size = tree.size();
    Some((pixel_edge(size.width())?, pixel_edge(size.height())?))
}

fn pixel_edge(value: f32) -> Option<u32> {
    if !value.is_finite() || value <= 0.0 {
        return None;
    }
    let rounded = value.round();
    if rounded <= 0.0 || rounded > u32::MAX as f32 {
        return None;
    }
    Some(rounded as u32)
}

/// Rasterize an icon SVG to a square of `edge` pixels. Oversize and external refs are `None`.
#[must_use]
pub fn rgba_from_svg_icon(bytes: &[u8], edge: u32) -> Option<(u32, u32, Vec<u8>)> {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if len > media::REPO_ICON_BYTES_MAX || !media::repo_icon_edge_allowed(edge) {
        return None;
    }
    let tree = svg_raster::tree_from_bytes(bytes)?;
    let size = tree.size();
    let (fit_w, fit_h, scale) = media::svg_icon_fit(size.width(), size.height(), edge)?;
    let tx = (edge as f32 - fit_w as f32) * 0.5;
    let ty = (edge as f32 - fit_h as f32) * 0.5;
    let rgba = svg_raster::render_tree(
        &tree,
        edge,
        edge,
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty),
    )?;
    Some((edge, edge, rgba))
}

#[cfg(test)]
#[path = "decode_tests.rs"]
mod tests;
