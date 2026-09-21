use crate::preview::media::{svg_external_denied, svg_output_size, PreviewKind, DECODE_PIXEL_MAX};

#[test]
fn t14_texture_helper_is_bytes_not_filename() {
    const PAINT: &str = include_str!("paint.rs");
    assert!(PAINT.contains("fn texture_from_media_bytes"));
    assert!(PAINT.contains("Texture::from_bytes"));
    assert!(PAINT.contains("PixbufLoader::with_mime_type"));
    assert!(!PAINT.contains("for_filename("));
    assert!(!PAINT.contains("gdk_pixbuf_new_from_file"));
    assert!(PAINT.contains("PreviewKind::Raster"));
    assert!(PAINT.contains("PreviewKind::Svg"));
    assert!(PAINT.contains("PreviewKind::Pdf"));
}

#[test]
fn t15_svg_external_and_caps_fail_closed() {
    assert!(svg_external_denied(
        r#"<svg><image href="https://example.com/a.png"/></svg>"#
    ));
    assert!(svg_output_size(DECODE_PIXEL_MAX + 1, 1).is_some());
    const PAINT: &str = include_str!("paint.rs");
    assert!(PAINT.contains("svg_external_denied"));
    assert!(PAINT.contains("media_load_kind"));
    const PDF: &str = include_str!("pdf.rs");
    assert!(PDF.contains("PDF_BYTES_MAX"));
    assert!(PDF.contains("pdf_page_pixel_size"));
    assert!(PDF.contains("PDF_PREVIEW_PAGES"));
}

#[test]
fn media_kind_match_covers_pdf() {
    match PreviewKind::Pdf {
        PreviewKind::Raster | PreviewKind::Svg | PreviewKind::Pdf => {}
    }
}
