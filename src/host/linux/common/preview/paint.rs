//! `gtk::Picture` and `gdk::MemoryTexture` upload. Pixel decode stays in `crate::preview::decode`.

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::{Cast, WidgetExt};

use crate::preview::decode;
use crate::preview::media::{self, PreviewKind};
use crate::preview::svg_raster::{self, SvgRaster};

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
        PreviewKind::Pdf => super::pdf_texture::first_page_texture(bytes),
    }
}

fn raster_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let (width, height, rgba) = decode::raster_rgba(bytes)?;
    // image::RgbaImage is unpremultiplied R,G,B,A. GDK MemoryFormat::R8g8b8a8
    // matches that layout; do not swizzle to cairo B8g8r8a8Premultiplied.
    rgba8_texture(width, height, &rgba)
}

fn svg_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let SvgRaster::Image {
        width,
        height,
        rgba,
        ..
    } = svg_raster::rasterize(bytes, &svg_raster::SvgFetcher::noop())
    else {
        return None;
    };
    rgba8_texture(width, height, &rgba)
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
    let (width, height, rgba) = decode::rgba_from_svg_icon(bytes, edge)?;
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
