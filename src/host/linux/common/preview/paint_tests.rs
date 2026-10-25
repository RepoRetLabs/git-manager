use gtk::gdk::prelude::TextureExt;

use crate::preview::media::{
    media_load_kind, svg_external_denied, svg_output_size, MediaDeny, PreviewKind,
    DECODE_PIXEL_MAX, IMAGE_BYTES_MAX,
};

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
    const SVG_FILE: &str = include_str!("../../../../preview/svg_raster.rs");
    let svg = SVG_FILE.split("mod tests").next().expect("module");
    assert!(svg.contains("svg_output_size"));
    assert!(svg.contains("svg_raster_edge_allowed"));
}

#[gtk::test]
fn pdf_tiny_hayro_fixture_is_some() {
    let pdf = crate::preview::pdf::tiny_red_pdf();
    let tex = crate::host::linux::common::preview::pdf_texture::first_page_texture(&pdf)
        .expect("hayro first page");
    assert!(tex.width() > 0);
    assert!(tex.height() > 0);
    let px = rgba8_pixel(&tex);
    assert!(
        px[0] > px[2].saturating_add(80),
        "pdf red fill must stay red, not BGR-swizzled: {px:?}"
    );
}
