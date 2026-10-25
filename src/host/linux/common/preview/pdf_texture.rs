//! `gdk::MemoryTexture` for one hayro page raster.
//!
//! Page pixels stay in [`crate::preview::pdf`]. This leaf only uploads them.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::Cast;

use crate::preview::pdf::{self, PageRaster};

/// First page. Fail closed (`None`) on error or oversize.
#[must_use]
pub fn first_page_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    page_texture(bytes, 0)
}

/// Raster one page at 96 CSS pixels per inch.
#[must_use]
pub fn page_texture(bytes: &[u8], index: u32) -> Option<gdk::Texture> {
    let raster = pdf::page_texture_at(bytes, index, 96.0 / 72.0)?;
    texture_from_raster(&raster)
}

/// Main-thread texture for a buffer from [`pdf::page_texture_at`].
#[must_use]
pub fn texture_from_raster(raster: &PageRaster) -> Option<gdk::Texture> {
    if raster.width <= 0 || raster.height <= 0 {
        return None;
    }
    let rows = usize::try_from(raster.height).ok()?;
    if raster.rgba.len() != raster.stride.checked_mul(rows)? {
        return None;
    }
    Some(
        gdk::MemoryTexture::new(
            raster.width,
            raster.height,
            gdk::MemoryFormat::R8g8b8a8,
            &glib::Bytes::from(raster.rgba.as_slice()),
            raster.stride,
        )
        .upcast(),
    )
}
