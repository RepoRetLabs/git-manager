//! PDF raster via hayro. One page at a time. No JS, no browser engine, no C FFI.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::Cast;
use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, RenderCache, RenderSettings};

use super::media::{self, PDF_PREVIEW_PAGES};

/// Page size in PDF points (1/72 inch). `None` on oversize, invalid, or a bad index.
#[must_use]
pub fn page_point_size(bytes: &[u8], index: u32) -> Option<(f64, f64)> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    let (width_pt, height_pt) = page.render_dimensions();
    let width_pt = f64::from(width_pt);
    let height_pt = f64::from(height_pt);
    if width_pt > 0.0 && height_pt > 0.0 && width_pt.is_finite() && height_pt.is_finite() {
        Some((width_pt, height_pt))
    } else {
        None
    }
}

/// Page count after a successful parse. `None` on oversize or invalid PDF.
#[must_use]
pub fn page_count(bytes: &[u8]) -> Option<u32> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    u32::try_from(pdf.pages().len()).ok().filter(|n| *n > 0)
}

/// First page. Fail closed (`None`) on error or oversize.
#[must_use]
pub fn first_page_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    page_texture(bytes, 0)
}

/// Raster one page (0-based). Fail closed on error, oversize, or bad index.
#[must_use]
pub fn page_texture(bytes: &[u8], index: u32) -> Option<gdk::Texture> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX {
        return None;
    }
    if PDF_PREVIEW_PAGES < 1 {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    let (width_pt, height_pt) = page.render_dimensions();
    let (width, height) = media::pdf_page_pixel_size(f64::from(width_pt), f64::from(height_pt))?;
    let pix_w = u16::try_from(width).ok()?;
    let pix_h = u16::try_from(height).ok()?;
    let x_scale = width as f32 / width_pt;
    let y_scale = height as f32 / height_pt;
    if !x_scale.is_finite() || !y_scale.is_finite() || x_scale <= 0.0 || y_scale <= 0.0 {
        return None;
    }
    let settings = RenderSettings {
        x_scale,
        y_scale,
        width: Some(pix_w),
        height: Some(pix_h),
        bg_color: WHITE,
        ..Default::default()
    };
    let interp = InterpreterSettings::default();
    let cache = RenderCache::new();
    let pixmap = render(page, &cache, &interp, &settings);
    let pw = u32::from(pixmap.width());
    let ph = u32::from(pixmap.height());
    if pw == 0 || ph == 0 || !media::decode_pixels_allowed(pw, ph) {
        return None;
    }
    let rgba: Vec<u8> = pixmap
        .take_unpremultiplied()
        .into_iter()
        .flat_map(|p| [p.r, p.g, p.b, p.a])
        .collect();
    let w = i32::try_from(pw).ok()?;
    let h = i32::try_from(ph).ok()?;
    let stride = usize::try_from(pw).ok()?.checked_mul(4)?;
    let rows = usize::try_from(ph).ok()?;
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
