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

fn raster_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let img = image::load_from_memory(bytes).ok()?;
    let rgba = img.to_rgba8();
    let width = rgba.width();
    let height = rgba.height();
    if !media::decode_pixels_allowed(width, height) {
        return None;
    }
    // image::RgbaImage is unpremultiplied R,G,B,A. GDK MemoryFormat::R8g8b8a8
    // matches that layout; do not swizzle to cairo B8g8r8a8Premultiplied.
    rgba8_texture(width, height, rgba.into_raw())
}

fn svg_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let markup = std::str::from_utf8(bytes).ok()?;
    if media::svg_external_denied(markup) {
        return None;
    }
    // Default Options leave the local-file search directory unset. Do not set it.
    let opt = resvg::usvg::Options::default();
    let tree = resvg::usvg::Tree::from_data(bytes, &opt).ok()?;
    let size = tree.size();
    let src_w = size.width();
    let src_h = size.height();
    let out = media::svg_output_size(src_w as u32, src_h as u32)?;
    let mut pixmap = resvg::tiny_skia::Pixmap::new(out.0, out.1)?;
    let sx = out.0 as f32 / src_w;
    let sy = out.1 as f32 / src_h;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
        &mut pixmap.as_mut(),
    );
    let width = pixmap.width();
    let height = pixmap.height();
    if !media::decode_pixels_allowed(width, height)
        || !media::svg_raster_edge_allowed(width.max(height))
    {
        return None;
    }
    rgba8_texture(width, height, pixmap.take_demultiplied())
}

fn rgba8_texture(width: u32, height: u32, rgba: Vec<u8>) -> Option<gdk::Texture> {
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
            &glib::Bytes::from(rgba.as_slice()),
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
