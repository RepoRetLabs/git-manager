//! First-page PDF raster via distro poppler-glib + cairo. No JS, no browser engine.

use std::os::raw::{c_char, c_int};
use std::ptr;

use gtk::cairo;
use gtk::gdk;
use gtk::glib;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::Cast;

use super::media::{self, DECODE_PIXEL_MAX, PDF_PREVIEW_PAGES};

#[repr(C)]
struct PopplerDocument {
    _private: [u8; 0],
}

#[repr(C)]
struct PopplerPage {
    _private: [u8; 0],
}

#[link(name = "libpoppler-glib.so.8", kind = "dylib", modifiers = "+verbatim")]
unsafe extern "C" {
    fn poppler_document_new_from_bytes(
        bytes: *mut glib::ffi::GBytes,
        password: *const c_char,
        error: *mut *mut glib::ffi::GError,
    ) -> *mut PopplerDocument;
    fn poppler_document_get_n_pages(document: *mut PopplerDocument) -> c_int;
    fn poppler_document_get_page(document: *mut PopplerDocument, index: c_int) -> *mut PopplerPage;
    fn poppler_page_get_size(page: *mut PopplerPage, width: *mut f64, height: *mut f64);
    fn poppler_page_render(page: *mut PopplerPage, cairo: *mut cairo::ffi::cairo_t);
}

/// First page only, capped pixels. Fail closed (`None`) on error or oversize.
#[must_use]
pub fn first_page_texture(bytes: &[u8]) -> Option<gdk::Texture> {
    if bytes.len() as u64 > media::PDF_BYTES_MAX {
        return None;
    }
    let gbytes = glib::Bytes::from(bytes);
    let mut error = ptr::null_mut();
    let document = unsafe {
        poppler_document_new_from_bytes(gbytes.to_glib_none().0, ptr::null(), &mut error)
    };
    if !error.is_null() {
        unsafe {
            glib::translate::from_glib_full::<_, glib::Error>(error);
        }
        return None;
    }
    if document.is_null() {
        return None;
    }
    let texture = unsafe { raster_first_page(document) };
    unsafe {
        glib::gobject_ffi::g_object_unref(document.cast());
    }
    texture
}

unsafe fn raster_first_page(document: *mut PopplerDocument) -> Option<gdk::Texture> {
    let n_pages = unsafe { poppler_document_get_n_pages(document) };
    if n_pages < 1 || PDF_PREVIEW_PAGES < 1 {
        return None;
    }
    let page = unsafe { poppler_document_get_page(document, 0) };
    if page.is_null() {
        return None;
    }
    let texture = unsafe { raster_page(page) };
    unsafe {
        glib::gobject_ffi::g_object_unref(page.cast());
    }
    texture
}

unsafe fn raster_page(page: *mut PopplerPage) -> Option<gdk::Texture> {
    let mut width_pt = 0.0;
    let mut height_pt = 0.0;
    unsafe { poppler_page_get_size(page, &mut width_pt, &mut height_pt) };
    let (width, height) = media::pdf_page_pixel_size(width_pt, height_pt)?;
    let surface = cairo::ImageSurface::create(cairo::Format::ARgb32, width, height).ok()?;
    let cr = cairo::Context::new(&surface).ok()?;
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.paint().ok()?;
    let scale_x = f64::from(width) / width_pt;
    let scale_y = f64::from(height) / height_pt;
    cr.scale(scale_x, scale_y);
    unsafe { poppler_page_render(page, cr.to_raw_none()) };
    drop(cr);
    surface.flush();
    if width as u32 > DECODE_PIXEL_MAX || height as u32 > DECODE_PIXEL_MAX {
        return None;
    }
    let stride = surface.stride();
    if stride <= 0 {
        return None;
    }
    let mut pixels = Vec::new();
    surface
        .with_data(|data| pixels.extend_from_slice(data))
        .ok()?;
    Some(
        gdk::MemoryTexture::new(
            width,
            height,
            gdk::MemoryFormat::B8g8r8a8Premultiplied,
            &glib::Bytes::from(&pixels),
            stride as usize,
        )
        .upcast(),
    )
}
