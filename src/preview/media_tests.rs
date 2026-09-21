use super::*;
use std::fs;

fn tree() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("temp");
    fs::create_dir_all(tmp.path().join(".git")).expect("git");
    fs::create_dir_all(tmp.path().join(".git-mgr")).expect("mgr");
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::write(tmp.path().join("README.md"), "hi\n").expect("readme");
    fs::write(tmp.path().join("photo.png"), b"\x89PNG").expect("png");
    tmp
}

#[test]
fn t1_preview_kind_raster_svg_pdf() {
    assert_eq!(
        preview_kind(Path::new("a.jpg"), None),
        Some(PreviewKind::Raster)
    );
    assert_eq!(
        preview_kind(Path::new("a.JPEG"), None),
        Some(PreviewKind::Raster)
    );
    assert_eq!(
        preview_kind(Path::new("a.Png"), None),
        Some(PreviewKind::Raster)
    );
    assert_eq!(
        preview_kind(Path::new("a.bmp"), None),
        Some(PreviewKind::Raster)
    );
    assert_eq!(
        preview_kind(Path::new("a.svg"), None),
        Some(PreviewKind::Svg)
    );
    assert_eq!(
        preview_kind(Path::new("A.PDF"), None),
        Some(PreviewKind::Pdf)
    );
    assert_eq!(
        preview_kind(Path::new("a.jpg"), Some(&[0xFF, 0xD8, 0xFF, 0xE0])),
        Some(PreviewKind::Raster)
    );
    assert_eq!(IMAGE_BYTES_MAX, 20 * 1024 * 1024);
    assert_eq!(PDF_BYTES_MAX, 30 * 1024 * 1024);
    assert_eq!(DECODE_PIXEL_MAX, 8192);
    assert_eq!(SVG_RASTER_LONG_EDGE_MAX, 4096);
    assert_eq!(PDF_PREVIEW_PAGES, 1);
    assert!(decode_pixels_allowed(1, DECODE_PIXEL_MAX));
    assert!(!decode_pixels_allowed(DECODE_PIXEL_MAX + 1, 1));
    assert!(svg_raster_edge_allowed(SVG_RASTER_LONG_EDGE_MAX));
    assert!(!svg_raster_edge_allowed(SVG_RASTER_LONG_EDGE_MAX + 1));
}

#[test]
fn t2_preview_kind_not_raster_for_text() {
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0];
    assert_eq!(preview_kind(Path::new("README.md"), None), None);
    assert_eq!(preview_kind(Path::new("src/main.rs"), Some(&jpeg)), None);
    assert_eq!(preview_kind(Path::new("LICENSE"), None), None);
    assert_eq!(preview_kind(Path::new("noext"), Some(&jpeg)), None);
    assert_eq!(preview_kind(Path::new("notes.txt"), None), None);
}

#[test]
fn t3_jail_denies_scheme_git_absolute_dotdot() {
    let tmp = tree();
    let root = tmp.path();
    assert_eq!(
        jail_preview_src(root, "https://example.com/a.png"),
        Err(MediaDeny::Scheme)
    );
    assert_eq!(
        jail_preview_src(root, "http://example.com/a.png"),
        Err(MediaDeny::Scheme)
    );
    assert_eq!(
        jail_preview_src(root, "file:///etc/passwd"),
        Err(MediaDeny::Scheme)
    );
    assert_eq!(
        jail_preview_src(root, "data:image/png;base64,xx"),
        Err(MediaDeny::Scheme)
    );
    assert_eq!(
        jail_preview_src(root, "javascript:alert(1)"),
        Err(MediaDeny::Scheme)
    );
    assert!(preview_scheme_denied("HTTPS://x"));
    assert_eq!(
        jail_preview_src(root, "/etc/passwd"),
        Err(MediaDeny::Absolute)
    );
    assert_eq!(
        jail_preview_src(root, ".git/config"),
        Err(MediaDeny::GitDir)
    );
    assert_eq!(
        jail_preview_src(root, ".git-mgr/github/about.json"),
        Err(MediaDeny::AppDir)
    );
    assert_eq!(
        jail_preview_src(root, "../escape.png"),
        Err(MediaDeny::Outside)
    );
    assert_eq!(
        jail_preview_src(root, "docs/../../escape.png"),
        Err(MediaDeny::Outside)
    );
    assert!(jail_preview_src(root, "photo.png").is_ok());
    assert!(jail_preview_src(root, "docs/../photo.png").is_ok());
}

#[test]
fn t4_oversize_is_not_media_load() {
    assert_eq!(
        media_load_kind(PreviewKind::Raster, IMAGE_BYTES_MAX),
        Ok(PreviewKind::Raster)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Raster, IMAGE_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Svg, IMAGE_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Pdf, PDF_BYTES_MAX),
        Ok(PreviewKind::Pdf)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Pdf, PDF_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
    assert!(!media_bytes_allowed(
        PreviewKind::Raster,
        IMAGE_BYTES_MAX + 1
    ));
    assert!(!media_bytes_allowed(PreviewKind::Pdf, PDF_BYTES_MAX + 1));
}

#[test]
fn t5_svg_policy_denies_external_href() {
    let local = r##"<svg xmlns="http://www.w3.org/2000/svg"><use href="#icon"/></svg>"##;
    assert!(!svg_external_denied(local));
    assert!(svg_external_denied(
        r#"<svg><image href="https://example.com/a.png"/></svg>"#
    ));
    assert!(svg_external_denied(
        r#"<svg><image xlink:href="http://example.com/a.png"/></svg>"#
    ));
    assert!(svg_external_denied(
        r#"<svg><image href="file:///tmp/a.png"/></svg>"#
    ));
    assert!(svg_external_denied(
        r#"<svg><image href="data:image/png;base64,xx"/></svg>"#
    ));
    assert!(svg_external_denied(
        r#"<svg><a href="javascript:alert(1)"/></svg>"#
    ));
    assert!(svg_external_denied(
        r#"<svg><rect style="fill:url(https://example.com/x)"/></svg>"#
    ));
}
