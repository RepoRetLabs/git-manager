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
        jail_preview_src(root, ".git-mgr/library.json"),
        Err(MediaDeny::AppDir)
    );
    assert_eq!(
        jail_preview_src(root, ".git-mgr/worklist/undo.json"),
        Err(MediaDeny::AppDir)
    );
    fs::create_dir_all(root.join(".git-mgr/data")).expect("data");
    assert!(jail_preview_src(root, ".git-mgr/data/icon.svg").is_ok());
    assert!(jail_preview_src(root, ".git-mgr/data").is_ok());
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

#[test]
fn repo_icon_fit_is_a_capped_square() {
    use super::{repo_icon_edge_allowed, svg_icon_fit, REPO_ICON_EDGE_MAX};
    assert!(repo_icon_edge_allowed(16));
    assert!(repo_icon_edge_allowed(REPO_ICON_EDGE_MAX));
    assert!(!repo_icon_edge_allowed(0));
    assert!(!repo_icon_edge_allowed(REPO_ICON_EDGE_MAX + 1));
    assert_eq!(svg_icon_fit(8.0, 8.0, 16), Some((16, 16, 2.0)));
    assert_eq!(svg_icon_fit(32.0, 8.0, 16), Some((16, 4, 0.5)));
    assert!(svg_icon_fit(0.0, 8.0, 16).is_none());
    assert!(svg_icon_fit(8.0, 8.0, REPO_ICON_EDGE_MAX + 1).is_none());
}

#[test]
fn t15_svg_pdf_caps_and_traversal_deny() {
    assert_eq!(svg_output_size(8192, 4096), Some((4096, 2048)));
    assert_eq!(svg_output_size(100, 50), Some((100, 50)));
    assert!(svg_output_size(0, 10).is_none());
    assert!(pdf_page_pixel_size(72.0, 72.0).is_some());
    let huge = pdf_page_pixel_size(f64::from(DECODE_PIXEL_MAX) * 10.0, 72.0).expect("cap");
    assert!(huge.0 as u32 <= DECODE_PIXEL_MAX);
    assert!(pdf_page_pixel_size(0.0, 10.0).is_none());
    let tmp = tree();
    let root = tmp.path();
    assert_eq!(
        jail_preview_src(root, "../escape.pdf"),
        Err(MediaDeny::Outside)
    );
    assert_eq!(
        jail_preview_src(root, ".git/secret.png"),
        Err(MediaDeny::GitDir)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Svg, IMAGE_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
    assert_eq!(
        media_load_kind(PreviewKind::Pdf, PDF_BYTES_MAX + 1),
        Err(MediaDeny::Oversize)
    );
}

#[test]
fn t13_files_github_history_use_preview_kind() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const EDITOR: &str = include_str!("../host/linux/common/worktree/editor.rs");
    let paint = WINDOW
        .find("fn paint_worktree_file")
        .expect("paint_worktree_file");
    let paint_body = &WINDOW[paint..paint + 1600];
    assert!(paint_body.contains("preview_kind"));
    assert!(paint_body.contains("show_media"));
    assert!(
        paint_body.find("preview_kind").expect("kind")
            < paint_body.find("show_binary").expect("binary after kind")
    );
    let sides = WINDOW
        .find("fn show_sides_with_bytes")
        .expect("show_sides_with_bytes");
    let sides_body = &WINDOW[sides..sides + 1200];
    assert!(sides_body.contains("preview_kind"));
    assert!(
        sides_body.find("preview_kind").expect("kind")
            < sides_body.find("show_binary").expect("binary fallback")
    );
    assert!(WINDOW.contains("load_commit_blob_bytes"));
    assert!(WINDOW.contains("stage_media_blob"));
    assert!(EDITOR.contains("set_visible_child_name(\"media\")"));
}

#[test]
fn t14_raster_opens_media_not_binary_copy() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const EDITOR: &str = include_str!("../host/linux/common/worktree/editor.rs");
    let paint = WINDOW
        .find("fn paint_worktree_file")
        .expect("paint_worktree_file");
    let paint_body = &WINDOW[paint..paint + 1600];
    assert!(paint_body.contains("preview_kind"));
    assert!(paint_body.contains("show_media"));
    assert!(EDITOR.contains("pages.add_named(&media.root, Some(\"media\"))"));
    const VIEW: &str = include_str!("media_view.rs");
    const PDF_PAGE: &str = include_str!("previewers/pdf.rs");
    const CANVAS: &str = include_str!("canvas.rs");
    assert!(VIEW.contains("MediaLayout::Fit"));
    assert!(VIEW.contains("MediaLayout::Fill"));
    assert!(VIEW.contains("turn_page"));
    assert!(VIEW.contains("step_zoom"));
    assert!(VIEW.contains("GestureZoom"));
    assert!(VIEW.contains("GestureDrag"));
    assert!(VIEW.contains("start_kinetic"));
    assert!(VIEW.contains("pan_surface"));
    assert!(VIEW.contains("finish_surface_pan"));
    assert!(VIEW.contains("KINETIC"));
    assert!(VIEW.contains("MediaCanvas"));
    assert!(VIEW.contains("image_zoom_pan"));
    assert!(VIEW.contains("image_dest_rect") || CANVAS.contains("image_dest_rect"));
    assert!(VIEW.contains("pages_box"));
    assert!(VIEW.contains("page_at_center") || PDF_PAGE.contains("page_at_center"));
    assert!(VIEW.contains("pinch_apply"));
    assert!(VIEW.contains("pinch_focus"));
    assert!(VIEW.contains("last_event"));
    assert!(!VIEW.contains("g.bounding_box_center()"));
    assert!(!VIEW.contains(".bounding_box_center("));
    assert!(VIEW.contains("zoom_about") || PDF_PAGE.contains("zoom_about"));
    assert!(VIEW.contains("wheel_zoom_multiplier"));
    assert!(VIEW.contains("configure") || PDF_PAGE.contains("configure"));
    assert!(VIEW.contains("set_kinetic_scrolling"));
    assert!(VIEW.contains("zoom-original-symbolic"));
    assert!(VIEW.contains("zoom_to_actual"));
    assert!(CANVAS.contains("append_scaled_texture"));
    assert!(CANVAS.contains("ScalingFilter::Nearest"));
    assert!(CANVAS.contains("texture_scale_is_pixel_grid"));
    let show = EDITOR.find("pub(crate) fn show_media").expect("show_media");
    let rest = &EDITOR[show..];
    let end = rest
        .find("\n    pub(crate) fn show_file")
        .expect("show_file");
    let show_body = &rest[..end];
    assert!(show_body.contains("set_visible_child_name(\"media\")"));
    assert!(show_body.contains("preview_host"));
    assert!(!show_body.contains("is binary and is not shown as text"));
}

fn table_row<'a>(doc: &'a str, label: &str) -> &'a str {
    let needle = format!("| **{label}** |");
    let start = doc.find(&needle).unwrap_or_else(|| panic!("{label}"));
    doc[start..].lines().next().expect("row")
}

fn changelog_top(doc: &str) -> &str {
    let mut rest = doc;
    loop {
        let start = rest.find("\n### [").expect("changelog section") + 1;
        let from = &rest[start..];
        let (section, next) = match from.find("\n### [") {
            Some(end) => (&from[..end], &from[end..]),
            None => (from, ""),
        };
        if !section.starts_with("### [Unreleased]") || next.is_empty() {
            return section;
        }
        rest = next;
    }
}

#[test]
fn t8_pdf_uses_hayro_not_poppler_ffi() {
    const PDF: &str = include_str!("pdf.rs");
    const PDF_TEX: &str = include_str!("../host/linux/common/preview/pdf_texture.rs");
    const CARGO: &str = include_str!("../../Cargo.toml");
    assert!(PDF.contains("hayro"));
    assert!(PDF.contains("hayro::render") || PDF.contains("render("));
    assert!(PDF.contains("Pdf::new"));
    assert!(PDF.contains("InterpreterSettings"));
    assert!(PDF.contains("RenderSettings"));
    assert!(PDF_TEX.contains("MemoryFormat::R8g8b8a8"));
    assert!(!PDF.contains("extern \"C\""));
    assert!(!PDF.contains("unsafe"));
    assert!(!PDF.to_ascii_lowercase().contains("poppler"));
    assert!(!PDF.to_ascii_lowercase().contains("webkit"));
    assert!(!CARGO.to_ascii_lowercase().contains("webkit"));
}

#[test]
fn t9_meson_debian_drop_poppler() {
    const MESON: &str = include_str!("../../meson.build");
    const DEB: &str = include_str!("../../packaging/linux/debian/deb13/control");
    assert!(!MESON.contains("poppler-glib"));
    assert!(!MESON.to_ascii_lowercase().contains("poppler"));
    assert!(!DEB.contains("libpoppler-glib8t64"));
    assert!(!DEB.to_ascii_lowercase().contains("poppler"));
}

#[test]
fn bug11_icon_licence_text_has_no_website_urls() {
    const COPYRIGHT: &str = include_str!("../../packaging/linux/debian/deb13/copyright");
    const README: &str = include_str!("../../data/icons/README.md");
    for (index, line) in COPYRIGHT.lines().enumerate() {
        if index == 0 {
            continue;
        }
        assert!(!line.contains("://"), "line {} has a url marker", index + 1);
    }
    assert!(!COPYRIGHT.contains("gnome.org"));
    assert!(!COPYRIGHT.contains("creativecommons.org"));
    assert!(COPYRIGHT.contains("License: CC-BY-SA-3.0 or LGPL-3\n"));
    assert!(COPYRIGHT.contains("License: CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0"));
    assert!(README.contains("CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0; attribute GNOME Project"));
}

#[test]
fn t10_l4_crates_not_poppler_no_webkit() {
    const SECURITY: &str = include_str!("../../SECURITY.md");
    const GUIDE: &str = include_str!("../../CLI-GUIDE.md");
    const CHANGELOG: &str = include_str!("../../CHANGELOG.md");
    let untrusted = table_row(SECURITY, "Untrusted content");
    let libraries = table_row(SECURITY, "Libraries");
    let notes = changelog_top(CHANGELOG);
    for (name, text) in [
        ("untrusted", untrusted),
        ("libraries", libraries),
        ("changelog", notes),
        ("cli-guide", GUIDE),
    ] {
        assert!(
            !text.to_ascii_lowercase().contains("poppler"),
            "{name} still names poppler"
        );
    }
    assert!(untrusted.contains("hayro"));
    assert!(untrusted.contains("`image`") || untrusted.contains("image"));
    assert!(untrusted.contains("resvg"));
    assert!(untrusted.to_ascii_lowercase().contains("webkit"));
    assert!(libraries.contains("hayro"));
    assert!(libraries.contains("image") || libraries.contains("`image`"));
    assert!(libraries.contains("resvg"));
    assert!(GUIDE.to_ascii_lowercase().contains("hayro"));
    assert!(!GUIDE.to_ascii_lowercase().contains("webkit"));
    assert!(CHANGELOG.contains("Image and PDF"));
    assert!(!notes.to_ascii_lowercase().contains("webkit"));
}
