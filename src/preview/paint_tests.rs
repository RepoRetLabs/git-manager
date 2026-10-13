use gtk::gdk::prelude::TextureExt;

use crate::preview::media::{
    media_load_kind, svg_external_denied, svg_output_size, MediaDeny, PreviewKind,
    DECODE_PIXEL_MAX, IMAGE_BYTES_MAX,
};

#[test]
fn t4_raster_decode_uses_image_not_from_bytes() {
    const PAINT: &str = include_str!("paint.rs");
    let start = PAINT.find("fn raster_texture").expect("raster_texture");
    let raster = &PAINT[start..PAINT.find("fn svg_texture").expect("svg_texture")];
    assert!(raster.contains("image::"));
    assert!(raster.contains("load_from_memory"));
    assert!(raster.contains("rgba8_texture"));
    assert!(PAINT.contains("MemoryTexture"));
    assert!(PAINT.contains("MemoryFormat::R8g8b8a8"));
    assert!(!raster.contains("Texture::from_bytes"));
    assert!(!PAINT.contains("for_filename("));
    assert!(!PAINT.contains("gdk_pixbuf_new_from_file"));
}

#[test]
fn t14_texture_helper_is_bytes_not_filename() {
    const PAINT: &str = include_str!("paint.rs");
    assert!(PAINT.contains("fn texture_from_media_bytes"));
    assert!(PAINT.contains("image::load_from_memory"));
    assert!(PAINT.contains("MemoryTexture::new"));
    assert!(PAINT.contains("resvg::"));
    assert!(!PAINT.contains("PixbufLoader"));
    assert!(!PAINT.contains("for_filename("));
    assert!(!PAINT.contains("gdk_pixbuf_new_from_file"));
    assert!(PAINT.contains("PreviewKind::Raster"));
    assert!(PAINT.contains("PreviewKind::Svg"));
    assert!(PAINT.contains("PreviewKind::Pdf"));
}

fn tiny_rgb(format: image::ImageFormat) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(8, 8, image::Rgb([0xE2, 0x1B, 0x24]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), format)
        .expect("encode raster");
    out
}

fn rgba8_pixel(texture: &gtk::gdk::Texture) -> [u8; 4] {
    let mut downloader = gtk::gdk::TextureDownloader::new(texture);
    downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
    let (bytes, _) = downloader.download_bytes();
    let p = bytes.as_ref();
    [p[0], p[1], p[2], p[3]]
}

#[gtk::test]
fn t5_raster_png_jpeg_texture_oversize_none() {
    let png = tiny_rgb(image::ImageFormat::Png);
    let jpeg = tiny_rgb(image::ImageFormat::Jpeg);
    let png_tex = super::texture_from_media_bytes(PreviewKind::Raster, &png).expect("png texture");
    let jpeg_tex =
        super::texture_from_media_bytes(PreviewKind::Raster, &jpeg).expect("jpeg texture");
    assert_eq!(png_tex.width(), 8);
    assert_eq!(png_tex.height(), 8);
    assert_eq!(jpeg_tex.width(), 8);
    assert_eq!(jpeg_tex.height(), 8);
    assert_eq!(rgba8_pixel(&png_tex), [0xE2, 0x1B, 0x24, 0xFF]);
    let jpeg_px = rgba8_pixel(&jpeg_tex);
    assert!(
        jpeg_px[0] > jpeg_px[2].saturating_add(80),
        "jpeg red channel must stay red, not BGR-swizzled: {jpeg_px:?}"
    );
    assert_eq!(
        media_load_kind(PreviewKind::Raster, IMAGE_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
    let oversize = vec![0u8; usize::try_from(IMAGE_BYTES_MAX).unwrap() + 1];
    assert!(super::texture_from_media_bytes(PreviewKind::Raster, &oversize).is_none());
}

#[test]
fn t6_svg_decode_uses_resvg_not_pixbuf_loader() {
    const PAINT: &str = include_str!("paint.rs");
    const SVG_FILE: &str = include_str!("previewers/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    assert!(PAINT.contains("fn svg_texture"));
    assert!(svg.contains("resvg::"));
    assert!(svg.contains("usvg::Tree::from_data"));
    assert!(svg.contains("resvg::render"));
    assert!(svg.contains("tiny_skia"));
    assert!(svg.contains("svg_output_size"));
    assert_eq!(svg.matches("safety::svg_risk_denied(").count(), 2);
    assert!(PAINT.contains("fn rgba8_texture"));
    assert!(!PAINT.contains("PixbufLoader"));
    assert!(!svg.contains("PixbufLoader"));
    assert!(!PAINT.contains("for_pixbuf"));
    assert!(!svg.contains("resources_dir"));
    assert!(!PAINT.contains("resources_dir"));
}

#[gtk::test]
fn catalog_svg_texture_rejects_oversize_and_invalid() {
    let oversize =
        vec![b'<'; usize::try_from(crate::preview::media::REPO_ICON_BYTES_MAX).unwrap() + 1];
    assert!(super::catalog_svg_texture(&oversize).is_none());
    assert!(super::catalog_svg_texture(b"not an svg").is_none());
    let icon = br##"<svg width="16" height="16"><rect width="16" height="16" fill="#c00"/></svg>"##;
    let texture = super::catalog_svg_texture(icon).expect("catalog icon");
    assert_eq!(
        texture.width(),
        crate::worktree::data::REPO_ICON_CATALOG_PX as i32
    );
    assert_eq!(texture.height(), texture.width());
}

#[gtk::test]
fn t7_svg_external_omitted_local_rectangle_long_edge_cap() {
    let external = br#"<svg xmlns="http://www.w3.org/2000/svg"><image href="https://example.com/a.png"/></svg>"#;
    assert!(svg_external_denied(std::str::from_utf8(external).unwrap()));
    assert!(super::texture_from_media_bytes(PreviewKind::Svg, external).is_none());
    let local = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8" height="8"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
    let tex = super::texture_from_media_bytes(PreviewKind::Svg, local).expect("local svg");
    assert_eq!(tex.width(), 8);
    assert_eq!(tex.height(), 8);
    let px = rgba8_pixel(&tex);
    assert!(
        px[0] > px[2].saturating_add(80),
        "svg red channel must stay red, not BGR-swizzled: {px:?}"
    );
    let wide = format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="{w}" height="10"><rect width="{w}" height="10" fill="rgb(226,27,36)"/></svg>"#,
        w = DECODE_PIXEL_MAX + 1
    );
    let capped = svg_output_size(DECODE_PIXEL_MAX + 1, 10).expect("cap");
    let wide_tex =
        super::texture_from_media_bytes(PreviewKind::Svg, wide.as_bytes()).expect("capped svg");
    assert_eq!(wide_tex.width() as u32, capped.0);
    assert_eq!(wide_tex.height() as u32, capped.1);
    assert!(capped.0.max(capped.1) <= crate::preview::media::SVG_RASTER_LONG_EDGE_MAX);
    const SVG_FILE: &str = include_str!("previewers/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    assert!(svg.contains("svg_output_size"));
    assert!(svg.contains("svg_raster_edge_allowed"));
}

#[test]
fn t15_svg_external_and_caps_fail_closed() {
    assert!(svg_external_denied(
        r#"<svg><image href="https://example.com/a.png"/></svg>"#
    ));
    assert!(svg_output_size(DECODE_PIXEL_MAX + 1, 1).is_some());
    const PAINT: &str = include_str!("paint.rs");
    const SVG_FILE: &str = include_str!("previewers/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    assert_eq!(svg.matches("safety::svg_risk_denied(").count(), 2);
    assert!(PAINT.contains("media_load_kind") || svg.contains("media_load_kind"));
    const PDF: &str = include_str!("pdf.rs");
    assert!(PDF.contains("PDF_BYTES_MAX"));
    assert!(PDF.contains("pdf_page_pixel_size"));
    assert!(PDF.contains("PDF_PREVIEW_PAGES"));
    assert!(PDF.contains("fn page_texture"));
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
    const PAINT: &str = include_str!("paint.rs");
    const SVG_FILE: &str = include_str!("previewers/svg.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    assert!(PAINT.contains("fn rgba_from_svg_icon"));
    assert_eq!(svg.matches("safety::svg_risk_denied(").count(), 2);
    assert!(PAINT.contains("svg_icon_fit"));
    assert!(!PAINT.contains("resources_dir"));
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

fn push_pdf_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
    let offset = u32::try_from(body.len()).expect("offset");
    body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
    body.extend_from_slice(payload);
    body.extend_from_slice(b"\nendobj\n");
    offset
}

pub(crate) fn tiny_red_pdf() -> Vec<u8> {
    let mut body = Vec::new();
    body.extend_from_slice(b"%PDF-1.4\n");
    let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    let o2 = push_pdf_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let o3 = push_pdf_obj(
        &mut body,
        3,
        b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 72 72] /Contents 4 0 R /Resources << >> >>",
    );
    let stream = b"1 0 0 rg 0 0 72 72 re f\n";
    let o4 = u32::try_from(body.len()).expect("stream offset");
    body.extend_from_slice(b"4 0 obj\n");
    body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
    body.extend_from_slice(stream);
    body.extend_from_slice(b"endstream\nendobj\n");
    let xref_start = body.len();
    body.extend_from_slice(b"xref\n0 5\n");
    body.extend_from_slice(b"0000000000 65535 f \n");
    for off in [o1, o2, o3, o4] {
        body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    body.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n").as_bytes(),
    );
    body
}

#[test]
fn pdf_garbage_bytes_are_none() {
    assert!(crate::preview::pdf::first_page_texture(b"not a pdf").is_none());
    assert!(crate::preview::pdf::first_page_texture(b"%PDF-1.4\ngarbage").is_none());
    let oversize = vec![0u8; usize::try_from(crate::preview::media::PDF_BYTES_MAX).unwrap() + 1];
    assert!(crate::preview::pdf::first_page_texture(&oversize).is_none());
}

#[gtk::test]
fn pdf_tiny_hayro_fixture_is_some() {
    let pdf = tiny_red_pdf();
    let tex = crate::preview::pdf::first_page_texture(&pdf).expect("hayro first page");
    assert!(tex.width() > 0);
    assert!(tex.height() > 0);
    let px = rgba8_pixel(&tex);
    assert!(
        px[0] > px[2].saturating_add(80),
        "pdf red fill must stay red, not BGR-swizzled: {px:?}"
    );
}
