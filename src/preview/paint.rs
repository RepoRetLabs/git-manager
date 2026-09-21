//! Shared Raster/Svg/Pdf paint from capped jailed bytes. GTK widgets; not WebKit.

use std::cell::Cell;
use std::rc::Rc;

use gtk::gdk;
use gtk::gdk_pixbuf::prelude::PixbufLoaderExt;
use gtk::gdk_pixbuf::PixbufLoader;
use gtk::gio;
use gtk::glib;
use gtk::prelude::{PaintableExt, WidgetExt};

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
    let texture = gdk::Texture::from_bytes(&glib::Bytes::from(bytes)).ok()?;
    let width = u32::try_from(texture.intrinsic_width()).ok()?;
    let height = u32::try_from(texture.intrinsic_height()).ok()?;
    if !media::decode_pixels_allowed(width, height) {
        return None;
    }
    Some(texture)
}

fn svg_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    let markup = std::str::from_utf8(bytes).ok()?;
    if media::svg_external_denied(markup) {
        return None;
    }
    let loader = PixbufLoader::with_mime_type("image/svg+xml").ok()?;
    let failed = Rc::new(Cell::new(false));
    loader.connect_size_prepared({
        let failed = failed.clone();
        move |loader, width, height| {
            let Some(out) = media::svg_output_size(width as u32, height as u32) else {
                failed.set(true);
                loader.set_size(1, 1);
                return;
            };
            loader.set_size(out.0 as i32, out.1 as i32);
        }
    });
    if loader.write(bytes).is_err() {
        let _ = loader.close();
        return None;
    }
    if loader.close().is_err() || failed.get() {
        return None;
    }
    let pixbuf = loader.pixbuf()?;
    let width = u32::try_from(pixbuf.width()).ok()?;
    let height = u32::try_from(pixbuf.height()).ok()?;
    if !media::decode_pixels_allowed(width, height)
        || !media::svg_raster_edge_allowed(width.max(height))
    {
        return None;
    }
    Some(gdk::Texture::for_pixbuf(&pixbuf))
}

#[allow(dead_code)]
fn _no_filename_load() {
    // Jail is bytes after workdir::jail_abs. Never a path-based Picture load.
    let _ = gio::MemoryInputStream::from_bytes;
}

#[cfg(test)]
#[path = "paint_tests.rs"]
mod tests;
