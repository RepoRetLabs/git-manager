use crate::preview::media::{svg_external_denied, svg_output_size, PreviewKind, DECODE_PIXEL_MAX};

#[test]
fn t4_raster_decode_uses_image_not_from_bytes() {
    const DECODE: &str = include_str!("decode.rs");
    const PAINT: &str = include_str!("../host/linux/common/preview/paint.rs");
    let start = PAINT.find("fn raster_texture").expect("raster_texture");
    let raster = &PAINT[start..PAINT.find("fn svg_texture").expect("svg_texture")];
    let rgba_at = DECODE.find("fn raster_rgba").expect("raster_rgba");
    let rgba_end = DECODE[rgba_at..]
        .find("fn rgba_from_svg_icon")
        .expect("icon");
    let rgba = &DECODE[rgba_at..rgba_at + rgba_end];
    assert!(rgba.contains("image::"));
    assert!(rgba.contains("load_from_memory"));
    assert!(raster.contains("raster_rgba"));
    assert!(raster.contains("rgba8_texture"));
    assert!(PAINT.contains("MemoryTexture"));
    assert!(PAINT.contains("MemoryFormat::R8g8b8a8"));
    assert!(!raster.contains("Texture::from_bytes"));
    assert!(!DECODE.contains("Texture::from_bytes"));
    assert!(!PAINT.contains("for_filename("));
    assert!(!DECODE.contains("for_filename("));
    assert!(!PAINT.contains("gdk_pixbuf_new_from_file"));
    assert!(!DECODE.contains("gdk_pixbuf_new_from_file"));
}

#[test]
fn t14_texture_helper_is_bytes_not_filename() {
    const DECODE: &str = include_str!("decode.rs");
    const PAINT: &str = include_str!("../host/linux/common/preview/paint.rs");
    const SVG: &str = include_str!("svg_raster.rs");
    assert!(PAINT.contains("fn texture_from_media_bytes"));
    assert!(DECODE.contains("image::load_from_memory"));
    assert!(PAINT.contains("MemoryTexture::new"));
    assert!(SVG.contains("resvg::"));
    assert!(!PAINT.contains("PixbufLoader"));
    assert!(!DECODE.contains("PixbufLoader"));
    assert!(!PAINT.contains("for_filename("));
    assert!(!DECODE.contains("for_filename("));
    assert!(!PAINT.contains("gdk_pixbuf_new_from_file"));
    assert!(PAINT.contains("PreviewKind::Raster"));
    assert!(PAINT.contains("PreviewKind::Svg"));
    assert!(PAINT.contains("PreviewKind::Pdf"));
}

#[test]
fn t6_svg_decode_uses_resvg_not_pixbuf_loader() {
    const PAINT: &str = include_str!("../host/linux/common/preview/paint.rs");
    const SVG_FILE: &str = include_str!("svg_raster.rs");
    const WIDGET: &str = include_str!("../host/linux/common/preview/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    let widget = WIDGET.split("mod tests").next().expect("module");
    assert!(PAINT.contains("fn svg_texture"));
    assert!(svg.contains("resvg::"));
    assert!(svg.contains("usvg::Tree::from_data"));
    assert!(svg.contains("resvg::render"));
    assert!(svg.contains("tiny_skia"));
    assert!(svg.contains("svg_output_size"));
    assert_eq!(
        svg.matches("safety::svg_risk_denied(").count()
            + widget.matches("safety::svg_risk_denied(").count(),
        2
    );
    assert!(PAINT.contains("fn rgba8_texture"));
    assert!(!PAINT.contains("PixbufLoader"));
    assert!(!svg.contains("PixbufLoader"));
    assert!(!widget.contains("PixbufLoader"));
    assert!(!PAINT.contains("for_pixbuf"));
    assert!(!svg.contains("resources_dir"));
    assert!(!widget.contains("resources_dir"));
    assert!(!PAINT.contains("resources_dir"));
}

#[test]
fn t15_svg_external_and_caps_fail_closed() {
    assert!(svg_external_denied(
        r#"<svg><image href="https://example.com/a.png"/></svg>"#
    ));
    assert!(svg_output_size(DECODE_PIXEL_MAX + 1, 1).is_some());
    const PAINT: &str = include_str!("../host/linux/common/preview/paint.rs");
    const SVG_FILE: &str = include_str!("svg_raster.rs");
    const WIDGET: &str = include_str!("../host/linux/common/preview/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    let widget = WIDGET.split("mod tests").next().expect("module");
    assert_eq!(
        svg.matches("safety::svg_risk_denied(").count()
            + widget.matches("safety::svg_risk_denied(").count(),
        2
    );
    assert!(PAINT.contains("media_load_kind") || svg.contains("media_load_kind"));
    const PDF: &str = include_str!("pdf.rs");
    const PDF_TEX: &str = include_str!("../host/linux/common/preview/pdf_texture.rs");
    assert!(PDF.contains("PDF_BYTES_MAX"));
    assert!(PDF.contains("pdf_page_pixel_size"));
    assert!(PDF.contains("PDF_PREVIEW_PAGES"));
    assert!(PDF_TEX.contains("fn page_texture"));
    assert!(PDF.contains("fn page_count"));
}

#[test]
fn media_kind_match_covers_pdf() {
    match PreviewKind::Pdf {
        PreviewKind::Raster | PreviewKind::Svg | PreviewKind::Pdf => {}
    }
}

#[test]
fn repo_icon_rgba_is_fixed_square_and_denies_external() {
    const DECODE: &str = include_str!("decode.rs");
    const SVG_FILE: &str = include_str!("svg_raster.rs");
    const WIDGET: &str = include_str!("../host/linux/common/preview/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    let widget = WIDGET.split("mod tests").next().expect("module");
    assert!(DECODE.contains("fn rgba_from_svg_icon"));
    assert_eq!(
        svg.matches("safety::svg_risk_denied(").count()
            + widget.matches("safety::svg_risk_denied(").count(),
        2
    );
    assert!(DECODE.contains("svg_icon_fit"));
    assert!(!DECODE.contains("resources_dir"));
    assert!(!svg.contains("resources_dir"));
    let local = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
    let (width, height, rgba) = super::rgba_from_svg_icon(local, 16).expect("icon");
    assert_eq!((width, height), (16, 16));
    assert_eq!(rgba.len(), 16 * 16 * 4);
    let mid = (8 * 16 + 8) * 4;
    assert!(
        rgba[mid] > rgba[mid + 2].saturating_add(80),
        "icon red channel must stay red: {:?}",
        &rgba[mid..mid + 4]
    );
    let external =
        br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>"#;
    assert!(super::rgba_from_svg_icon(external, 16).is_none());
    let oversize =
        vec![0u8; usize::try_from(crate::preview::media::REPO_ICON_BYTES_MAX).unwrap() + 1];
    assert!(super::rgba_from_svg_icon(&oversize, 16).is_none());
    assert!(super::rgba_from_svg_icon(local, 0).is_none());
    assert!(
        super::rgba_from_svg_icon(local, crate::preview::media::REPO_ICON_EDGE_MAX + 1).is_none()
    );
}

#[test]
fn t8_pdf_source_is_hayro() {
    const PDF: &str = include_str!("pdf.rs");
    assert!(PDF.contains("hayro"));
    assert!(!PDF.contains("extern \"C\""));
    assert!(!PDF.to_ascii_lowercase().contains("poppler"));
}

#[test]
fn pdf_garbage_bytes_are_none() {
    assert!(
        crate::host::linux::common::preview::pdf_texture::first_page_texture(b"not a pdf")
            .is_none()
    );
    assert!(
        crate::host::linux::common::preview::pdf_texture::first_page_texture(b"%PDF-1.4\ngarbage")
            .is_none()
    );
    let oversize = vec![0u8; usize::try_from(crate::preview::media::PDF_BYTES_MAX).unwrap() + 1];
    assert!(
        crate::host::linux::common::preview::pdf_texture::first_page_texture(&oversize).is_none()
    );
}
