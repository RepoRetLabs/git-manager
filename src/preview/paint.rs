//! Shared Raster/Svg/Pdf paint from capped jailed bytes. GTK widgets; not WebKit.

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::{Cast, WidgetExt};

use super::media::{self, PreviewKind};
use super::pdf;

/// Picture used on the Files and GitHub/History media pages.
#[must_use]
pub fn media_picture() -> gtk::Picture {
    let picture = gtk::Picture::new();
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::ScaleDown);
    picture.set_halign(gtk::Align::Center);
    picture.set_valign(gtk::Align::Center);
    picture.set_hexpand(true);
    picture.set_vexpand(true);
    picture
}

pub fn set_media_texture(picture: &gtk::Picture, texture: &gdk::Texture) {
    picture.set_paintable(Some(texture));
}

pub fn clear_media_picture(picture: &gtk::Picture) {
    picture.set_paintable(Option::<&gdk::Paintable>::None);
}

/// Decode capped bytes into a texture. SVG with an external href is omitted.
#[must_use]
pub fn texture_from_media_bytes(kind: PreviewKind, bytes: &[u8]) -> Option<gdk::Texture> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    media::media_load_kind(kind, byte_len).ok()?;
    match kind {
        PreviewKind::Raster => raster_texture(bytes),
        PreviewKind::Svg => svg_texture(bytes),
        PreviewKind::Pdf => pdf::first_page_texture(bytes),
    }
}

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

fn raster_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let (width, height, rgba) = raster_rgba(bytes)?;
    // image::RgbaImage is unpremultiplied R,G,B,A. GDK MemoryFormat::R8g8b8a8
    // matches that layout; do not swizzle to cairo B8g8r8a8Premultiplied.
    rgba8_texture(width, height, &rgba)
}

fn raster_rgba(bytes: &[u8]) -> Option<(u32, u32, Vec<u8>)> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if !media::decode_pixels_allowed(width, height) {
        return None;
    }
    Some((width, height, rgba.into_raw()))
}

/// Source pixels per raster pixel. 1 for a missing or unscaled SVG.
#[must_use]
pub fn svg_raster_factor_bytes(bytes: &[u8]) -> f64 {
    let Some(tree) = svg_tree(bytes) else {
        return 1.0;
    };
    let size = tree.size();
    let width = size.width().round();
    let height = size.height().round();
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    media::svg_raster_factor(width as u32, height as u32)
}

fn svg_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let tree = svg_tree(bytes)?;
    let size = tree.size();
    let src_w = size.width();
    let src_h = size.height();
    let out = media::svg_output_size(src_w as u32, src_h as u32)?;
    let sx = out.0 as f32 / src_w;
    let sy = out.1 as f32 / src_h;
    let rgba = render_svg_tree(
        &tree,
        out.0,
        out.1,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
    )?;
    let width = out.0;
    let height = out.1;
    if !media::decode_pixels_allowed(width, height)
        || !media::svg_raster_edge_allowed(width.max(height))
    {
        return None;
    }
    rgba8_texture(width, height, &rgba)
}

/// Parse an SVG. External hrefs are omitted. Local-file search stays unset.
fn svg_tree(bytes: &[u8]) -> Option<resvg::usvg::Tree> {
    let markup = std::str::from_utf8(bytes).ok()?;
    if media::svg_external_denied(markup) {
        return None;
    }
    // Default Options leave the local-file search directory unset. Do not set it.
    let opt = resvg::usvg::Options::default();
    resvg::usvg::Tree::from_data(bytes, &opt).ok()
}

fn render_svg_tree(
    tree: &resvg::usvg::Tree,
    width: u32,
    height: u32,
    transform: resvg::tiny_skia::Transform,
) -> Option<Vec<u8>> {
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(pixmap.take_demultiplied())
}

/// Rasterize an icon SVG to a square of `edge` pixels. Oversize and external refs are `None`.
#[must_use]
pub fn rgba_from_svg_icon(bytes: &[u8], edge: u32) -> Option<(u32, u32, Vec<u8>)> {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if len > media::REPO_ICON_BYTES_MAX || !media::repo_icon_edge_allowed(edge) {
        return None;
    }
    let tree = svg_tree(bytes)?;
    let size = tree.size();
    let (fit_w, fit_h, scale) = media::svg_icon_fit(size.width(), size.height(), edge)?;
    let tx = (edge as f32 - fit_w as f32) * 0.5;
    let ty = (edge as f32 - fit_h as f32) * 0.5;
    let rgba = render_svg_tree(
        &tree,
        edge,
        edge,
        resvg::tiny_skia::Transform::from_scale(scale, scale).post_translate(tx, ty),
    )?;
    Some((edge, edge, rgba))
}

pub(crate) fn texture_from_rgba(width: u32, height: u32, rgba: &[u8]) -> Option<gdk::Texture> {
    rgba8_texture(width, height, rgba)
}

/// Catalog-size texture for an archive identity SVG.
/// Oversize bytes and invalid markup are omitted.
#[must_use]
pub fn catalog_svg_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if len > media::REPO_ICON_BYTES_MAX {
        return None;
    }
    let edge = crate::worktree::data::REPO_ICON_CATALOG_PX;
    let (width, height, rgba) = rgba_from_svg_icon(bytes, edge)?;
    texture_from_rgba(width, height, &rgba)
}

fn rgba8_texture(width: u32, height: u32, rgba: &[u8]) -> Option<gdk::Texture> {
    let w = i32::try_from(width).ok()?;
    let h = i32::try_from(height).ok()?;
    let stride = usize::try_from(width).ok()?.checked_mul(4)?;
    let rows = usize::try_from(height).ok()?;
    if rgba.len() != stride.checked_mul(rows)? {
        return None;
    }
    Some(
        gdk::MemoryTexture::new(
            w,
            h,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from(rgba),
            stride,
        )
        .upcast(),
    )
}

#[allow(dead_code)]
fn _no_filename_load() {
    // Jail is bytes after workdir::jail_abs. Never a path-based Picture load.
    let _ = gio::MemoryInputStream::from_bytes;
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;

#[cfg(test)]
pub(crate) use tests::tiny_red_pdf;
