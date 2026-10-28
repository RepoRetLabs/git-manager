//! PDF raster via hayro. One page at a time. No JS, no browser engine, no C FFI.
//! The texture upload lives on the Linux host.

use hayro::hayro_interpret::InterpreterSettings;
use hayro::hayro_syntax::Pdf;
use hayro::vello_cpu::color::palette::css::WHITE;
use hayro::{render, render_region, RenderCache, RenderSettings};

use super::media::{self, PDF_PREVIEW_PAGES};

/// Page count and every page size from one parse.
///
/// A page whose size is not usable is `None` in `sizes` and does not drop the rest.
#[derive(Clone, Debug)]
pub struct OpenMeasure {
    pub pages: u32,
    pub sizes: Vec<Option<(f64, f64)>>,
}

fn preview_bytes_held(bytes: &[u8]) -> bool {
    matches!(
        crate::preview::safety::classify_open_bytes("page.pdf", bytes, false),
        crate::preview::safety::OpenClass::Hold(_)
    )
}

/// One parse of `bytes`: the page count, every page size, and page 1's pixels.
///
/// The pixel buffer is optional. A render miss still returns the sizes.
#[must_use]
pub fn measure_pages(bytes: &[u8]) -> Option<(OpenMeasure, Option<PageRaster>)> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX || preview_bytes_held(bytes) {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let pages = pdf.pages();
    let count = u32::try_from(pages.len()).ok().filter(|n| *n > 0)?;
    let mut sizes = Vec::with_capacity(pages.len());
    for page in pages.iter() {
        sizes.push(finite_page_points(page.render_dimensions()));
    }
    let first = if PDF_PREVIEW_PAGES < 1 {
        None
    } else {
        pages
            .first()
            .and_then(|page| raster_parsed_page(page, 96.0 / 72.0))
    };
    Some((
        OpenMeasure {
            pages: count,
            sizes,
        },
        first,
    ))
}

/// Page size in PDF points (1/72 inch). `None` on oversize, invalid, or a bad index.
#[must_use]
pub fn page_point_size(bytes: &[u8], index: u32) -> Option<(f64, f64)> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX || preview_bytes_held(bytes) {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    finite_page_points(page.render_dimensions())
}

fn finite_page_points(dim: (f32, f32)) -> Option<(f64, f64)> {
    let width_pt = f64::from(dim.0);
    let height_pt = f64::from(dim.1);
    if width_pt > 0.0 && height_pt > 0.0 && width_pt.is_finite() && height_pt.is_finite() {
        Some((width_pt, height_pt))
    } else {
        None
    }
}

/// Page count after a successful parse. `None` on oversize or invalid PDF.
///
/// Tests compare this with [`measure_pages`]. Release builds omit it.
#[cfg(test)]
#[must_use]
pub fn page_count(bytes: &[u8]) -> Option<u32> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX || preview_bytes_held(bytes) {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    u32::try_from(pdf.pages().len()).ok().filter(|n| *n > 0)
}

/// RGBA pixels for one page. No GTK types, so a worker thread can build it.
#[derive(Clone, Debug)]
pub struct PageRaster {
    pub width: i32,
    pub height: i32,
    pub stride: usize,
    pub rgba: Vec<u8>,
    pub width_pt: f64,
    pub height_pt: f64,
}

/// Pixel size for `px_per_pt`, capped on each edge by [`media::pdf_page_pixel_size`].
#[must_use]
pub fn pdf_raster_pixels(width_pt: f64, height_pt: f64, px_per_pt: f64) -> Option<(i32, i32)> {
    let base: f64 = 96.0 / 72.0;
    if !px_per_pt.is_finite() || px_per_pt <= 0.0 || !base.is_finite() {
        return None;
    }
    media::pdf_page_pixel_size(
        width_pt * (px_per_pt / base),
        height_pt * (px_per_pt / base),
    )
}

/// Uncapped page size at `px_per_pt` device pixels per point.
fn pdf_raw_pixels(width_pt: f64, height_pt: f64, px_per_pt: f64) -> Option<(f64, f64)> {
    if !width_pt.is_finite() || !height_pt.is_finite() || width_pt <= 0.0 || height_pt <= 0.0 {
        return None;
    }
    if !px_per_pt.is_finite() || px_per_pt <= 0.0 {
        return None;
    }
    let width = width_pt * px_per_pt;
    let height = height_pt * px_per_pt;
    if width.is_finite() && height.is_finite() && width > 0.0 && height > 0.0 {
        Some((width, height))
    } else {
        None
    }
}

/// True when a full-page raster would pass [`media::DECODE_PIXEL_MAX`] on an
/// edge, or would be larger than the size [`pdf_raster_pixels`] clamps to.
#[must_use]
pub fn pdf_needs_tile(width_pt: f64, height_pt: f64, px_per_pt: f64) -> bool {
    let Some((raw_w, raw_h)) = pdf_raw_pixels(width_pt, height_pt, px_per_pt) else {
        return false;
    };
    let cap = f64::from(media::DECODE_PIXEL_MAX);
    if raw_w > cap || raw_h > cap {
        return true;
    }
    let Some((width, height)) = pdf_raster_pixels(width_pt, height_pt, px_per_pt) else {
        return true;
    };
    // `pdf_raster_pixels` rounds to whole pixels. That is not a smaller budget.
    // It is a smaller budget only when the long edge was scaled down to the cap.
    let raw_long = raw_w.max(raw_h);
    let clamped_long = f64::from(width.max(height));
    raw_long > clamped_long + 1.0
}

/// Raster one page at `px_per_pt` device pixels per PDF point.
///
/// Fail closed on error, oversize, or a bad index. The buffer is plain bytes.
/// The Linux host builds the texture on the main thread.
#[must_use]
pub fn page_texture_at(bytes: &[u8], index: u32, px_per_pt: f64) -> Option<PageRaster> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX || preview_bytes_held(bytes) {
        return None;
    }
    if PDF_PREVIEW_PAGES < 1 {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    raster_parsed_page(page, px_per_pt)
}

fn raster_parsed_page(
    page: &hayro::hayro_syntax::page::Page<'_>,
    px_per_pt: f64,
) -> Option<PageRaster> {
    let (width_pt, height_pt) = finite_page_points(page.render_dimensions())?;
    let (width, height) = pdf_raster_pixels(width_pt, height_pt, px_per_pt)?;
    let pix_w = u16::try_from(width).ok()?;
    let pix_h = u16::try_from(height).ok()?;
    let x_scale = width as f32 / width_pt as f32;
    let y_scale = height as f32 / height_pt as f32;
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
    // Annotations stay drawn. Link actions are not run from this raster.
    let pixmap = render(page, &cache, &interp, &settings);
    raster_from_pixmap(pixmap, width_pt, height_pt)
}

/// Raster one region of a page at `px_per_pt` device pixels per PDF point.
///
/// `origin` is the region's top-left in those pixels. `size` is the region
/// in pixels. Fail closed on error, oversize, or a bad index. Each edge stays
/// at or below [`media::DECODE_PIXEL_MAX`].
#[must_use]
pub fn page_region_at(
    bytes: &[u8],
    index: u32,
    px_per_pt: f64,
    origin: (f64, f64),
    size: (u16, u16),
) -> Option<PageRaster> {
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if byte_len > media::PDF_BYTES_MAX || preview_bytes_held(bytes) {
        return None;
    }
    if PDF_PREVIEW_PAGES < 1 {
        return None;
    }
    if size.0 == 0
        || size.1 == 0
        || u32::from(size.0) > media::DECODE_PIXEL_MAX
        || u32::from(size.1) > media::DECODE_PIXEL_MAX
    {
        return None;
    }
    if !origin.0.is_finite() || !origin.1.is_finite() || origin.0 < 0.0 || origin.1 < 0.0 {
        return None;
    }
    if !px_per_pt.is_finite() || px_per_pt <= 0.0 {
        return None;
    }
    let x_scale = px_per_pt as f32;
    let y_scale = x_scale;
    if !x_scale.is_finite() || x_scale <= 0.0 {
        return None;
    }
    let pdf = Pdf::new(bytes.to_vec()).ok()?;
    let page = pdf.pages().get(index as usize)?;
    let (width_pt, height_pt) = page.render_dimensions();
    let width_pt = f64::from(width_pt);
    let height_pt = f64::from(height_pt);
    if !(width_pt > 0.0 && height_pt > 0.0) || !width_pt.is_finite() || !height_pt.is_finite() {
        return None;
    }
    let settings = RenderSettings {
        x_scale,
        y_scale,
        width: Some(size.0),
        height: Some(size.1),
        bg_color: WHITE,
        ..Default::default()
    };
    let interp = InterpreterSettings::default();
    let cache = RenderCache::new();
    let pixmap = render_region(page, &cache, &interp, &settings, origin);
    raster_from_pixmap(pixmap, width_pt, height_pt)
}

fn raster_from_pixmap(
    pixmap: hayro::vello_cpu::Pixmap,
    width_pt: f64,
    height_pt: f64,
) -> Option<PageRaster> {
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
    Some(PageRaster {
        width: w,
        height: h,
        stride,
        rgba,
        width_pt,
        height_pt,
    })
}

#[cfg(test)]
pub(crate) fn tiny_red_pdf() -> Vec<u8> {
    fn push_pdf_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
        let offset = u32::try_from(body.len()).expect("offset");
        body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        body.extend_from_slice(payload);
        body.extend_from_slice(b"\nendobj\n");
        offset
    }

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn page_texture_at_keeps_each_edge_within_8192() {
        let pdf = super::tiny_red_pdf();
        let px = crate::preview::view::pdf_px_per_pt(8.0, 1.0);
        let raster = page_texture_at(&pdf, 0, px).expect("800% page");
        assert!(raster.width <= 8192 && raster.height <= 8192);
        assert!(raster.width > 0 && raster.height > 0);
        let (expect_w, expect_h) = pdf_raster_pixels(72.0, 72.0, px).expect("pixels");
        assert_eq!((raster.width, raster.height), (expect_w, expect_h));
    }

    #[test]
    fn hayro_does_not_parse_an_execution_prefix() {
        let src = include_str!("pdf.rs");
        let prod = src.split("mod tests").next().expect("production");
        let mut from = 0;
        let mut saw = false;
        while let Some(rel) = prod[from..].find("Pdf::new") {
            let at = from + rel;
            let fn_at = prod[..at].rfind("\nfn ");
            let pub_at = prod[..at].rfind("\npub fn ");
            let start = fn_at.into_iter().chain(pub_at).max().unwrap_or(0);
            assert!(
                prod[start..at].contains("preview_bytes_held"),
                "an ELF or shebang prefix can reach hayro"
            );
            saw = true;
            from = at + "Pdf::new".len();
        }
        assert!(saw, "pdf.rs has no hayro parse");
        assert!(
            measure_pages(b"\x7fELF").is_none(),
            "an ELF prefix returned pages"
        );
        assert!(
            measure_pages(b"#!/bin/sh\n").is_none(),
            "a shebang returned pages"
        );
        assert!(
            measure_pages(&super::tiny_red_pdf()).is_some(),
            "a real PDF did not return a page"
        );
    }

    #[test]
    fn measure_pages_matches_page_count_and_rejects_bad_files() {
        let pdf = super::tiny_red_pdf();
        let (measured, first) = measure_pages(&pdf).expect("one page");
        assert_eq!(measured.pages, page_count(&pdf).expect("count"));
        assert_eq!(measured.sizes.len(), measured.pages as usize);
        assert_eq!(
            measured.sizes.first().copied().flatten(),
            Some((72.0, 72.0))
        );
        assert!(first.is_some());
        assert!(measure_pages(b"not a pdf").is_none());
        assert!(page_count(b"not a pdf").is_none());
        assert!(measure_pages(b"%PDF-1.4\ngarbage").is_none());
        assert!(page_count(b"%PDF-1.4\ngarbage").is_none());
        let mut truncated = pdf.clone();
        truncated.truncate(truncated.len() / 2);
        assert_eq!(
            measure_pages(&truncated).is_none(),
            page_count(&truncated).is_none()
        );
    }

    #[test]
    fn vendored_hayro_patch_rebuilds_lib_rs() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/build/vendor");
        let orig = std::fs::read_to_string(root.join("lib.rs.orig")).expect("orig");
        let vendored = std::fs::read_to_string(root.join("hayro/src/lib.rs")).expect("vendored");
        match std::process::Command::new("git").arg("--version").status() {
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
                eprintln!("vendored_hayro_patch_rebuilds_lib_rs: git is not on PATH; skipping");
                return;
            }
            Err(err) => panic!("git --version: {err}"),
            Ok(status) => assert!(status.success(), "git --version failed"),
        }
        let tmp = tempfile::tempdir().expect("tmp");
        std::process::Command::new("git")
            .args(["init", "-q"])
            .current_dir(tmp.path())
            .status()
            .expect("git init");
        std::fs::write(tmp.path().join("lib.rs"), &orig).expect("write orig");
        let applied = std::process::Command::new("git")
            .arg("-C")
            .arg(tmp.path())
            .args(["apply", concat!("--", "un", "safe-paths")])
            .arg(root.join("hayro.patch"))
            .status()
            .expect("git apply");
        assert!(applied.success(), "hayro.patch did not apply");
        let got = std::fs::read_to_string(tmp.path().join("lib.rs")).expect("patched");
        assert_eq!(got, vendored);
    }

    #[test]
    fn vendored_hayro_is_0_7_1() {
        let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let crate_toml = std::fs::read_to_string(root.join("src/build/vendor/hayro/Cargo.toml"))
            .expect("hayro Cargo.toml");
        assert!(
            crate_toml
                .lines()
                .any(|line| line.trim() == "version = \"0.7.1\""),
            "vendored hayro is not 0.7.1"
        );
        let workspace = std::fs::read_to_string(root.join("Cargo.toml")).expect("Cargo.toml");
        assert!(
            workspace.lines().any(|line| {
                let line = line.trim();
                line.starts_with("hayro") && line.contains("=0.7.1")
            }),
            "workspace hayro pin is not =0.7.1"
        );
    }

    #[test]
    fn render_region_tile_matches_full_render_crop() {
        use hayro::render_region;

        let bytes = dense_text_pdf();
        let pdf = Pdf::new(bytes).expect("dense text pdf");
        let page = pdf.pages().first().expect("page");
        let scale = 2.0f32;
        let (width_pt, height_pt) = page.render_dimensions();
        let full_w = ((width_pt * scale) as f64).floor() as u16;
        let full_h = ((height_pt * scale) as f64).floor() as u16;
        assert!(full_w > 0 && full_h > 0);
        assert!(u32::from(full_w) <= 8192 && u32::from(full_h) <= 8192);
        let interp = InterpreterSettings::default();
        let full_settings = RenderSettings {
            x_scale: scale,
            y_scale: scale,
            width: Some(full_w),
            height: Some(full_h),
            bg_color: WHITE,
        };
        let full = render(page, &RenderCache::new(), &interp, &full_settings);
        let origin = (36.0f64, 40.0f64);
        let tile_w = 128u16;
        let tile_h = 96u16;
        assert!(u32::from(tile_w) <= 8192 && u32::from(tile_h) <= 8192);
        assert!(origin.0 as u16 + tile_w <= full_w);
        assert!(origin.1 as u16 + tile_h <= full_h);
        let tile_settings = RenderSettings {
            x_scale: scale,
            y_scale: scale,
            width: Some(tile_w),
            height: Some(tile_h),
            bg_color: WHITE,
        };
        let tile = render_region(page, &RenderCache::new(), &interp, &tile_settings, origin);
        assert_eq!((tile.width(), tile.height()), (tile_w, tile_h));
        let full_px = full.take_unpremultiplied();
        let tile_px = tile.take_unpremultiplied();
        let mut ink = 0u32;
        let mut max_diff = 0i16;
        for y in 0..usize::from(tile_h) {
            for x in 0..usize::from(tile_w) {
                let tile_i = y * usize::from(tile_w) + x;
                let full_i =
                    (y + origin.1 as usize) * usize::from(full_w) + (x + origin.0 as usize);
                let got = &tile_px[tile_i];
                let expect = &full_px[full_i];
                for (left, right) in [
                    (got.r, expect.r),
                    (got.g, expect.g),
                    (got.b, expect.b),
                    (got.a, expect.a),
                ] {
                    max_diff = max_diff.max((i16::from(left) - i16::from(right)).abs());
                }
                if got.r < 250 || got.g < 250 || got.b < 250 {
                    ink += 1;
                }
            }
        }
        assert!(ink > 40, "tile missed the dense text, ink pixels {ink}");
        assert!(
            max_diff <= 2,
            "render_region drifted from the full crop by {max_diff}"
        );
    }

    #[test]
    fn pdf_needs_tile_when_the_full_raster_passes_the_cap() {
        let px = crate::preview::view::pdf_px_per_pt(8.0, 1.0);
        assert!(!pdf_needs_tile(72.0, 72.0, px), "a small page at 800% fits");
        assert!(
            pdf_needs_tile(800.0, 900.0, px),
            "a large page at 800% passes the cap"
        );
        let at_cap = f64::from(media::DECODE_PIXEL_MAX) * 72.0 / 96.0;
        assert!(!pdf_needs_tile(at_cap, 72.0, 96.0 / 72.0));
        assert!(pdf_needs_tile(at_cap + 2.0, 72.0, 96.0 / 72.0));
    }

    #[test]
    fn page_region_at_matches_the_full_render_crop() {
        let bytes = dense_text_pdf();
        let px = 2.0;
        let full = page_texture_at(&bytes, 0, px).expect("full page");
        assert!(full.width <= 8192 && full.height <= 8192);
        let origin = (36.0, 40.0);
        let tile_w = 128u16;
        let tile_h = 96u16;
        let tile = page_region_at(&bytes, 0, px, origin, (tile_w, tile_h)).expect("tile");
        assert_eq!(
            (tile.width, tile.height),
            (i32::from(tile_w), i32::from(tile_h))
        );
        assert!(tile.width <= 8192 && tile.height <= 8192);
        let mut ink = 0u32;
        let mut max_diff = 0i16;
        for y in 0..usize::from(tile_h) {
            for x in 0..usize::from(tile_w) {
                let tile_i = (y * usize::from(tile_w) + x) * 4;
                let full_i =
                    ((y + origin.1 as usize) * full.width as usize + (x + origin.0 as usize)) * 4;
                for channel in 0..4 {
                    let left = i16::from(tile.rgba[tile_i + channel]);
                    let right = i16::from(full.rgba[full_i + channel]);
                    max_diff = max_diff.max((left - right).abs());
                }
                if tile.rgba[tile_i] < 250
                    || tile.rgba[tile_i + 1] < 250
                    || tile.rgba[tile_i + 2] < 250
                {
                    ink += 1;
                }
            }
        }
        assert!(
            ink > 40,
            "app-path tile missed the dense text, ink pixels {ink}"
        );
        assert!(
            max_diff <= 2,
            "page_region_at drifted from the full crop by {max_diff}"
        );
    }

    /// A page of Helvetica lines. No parentheses, so the PDF strings stay literal.
    fn dense_text_pdf() -> Vec<u8> {
        let mut lines = String::new();
        lines.push_str("BT\n/F1 7 Tf\n0 0 0 rg\n10 228 Td\n9 TL\n");
        let samples = [
            "The quick brown fox jumps over the lazy dog 0123456789.",
            "Pack my box with five dozen liquor jugs, then count 9876543210.",
            "Sphinx of black quartz, judge my vow, and render every glyph.",
            "How vexingly quick daft zebras jump. Bright vixens jump high.",
            "Sixty zippers were quickly picked from the woven jute bag.",
            "Amazingly few discotheques provide jukeboxes. Tile 36,40.",
            "The five boxing wizards jump quickly. Scale two stays sharp.",
            "Grumpy wizards make toxic brew for the evil queen and jack.",
            "Sympathizing would fix Quaker objectives. Dense line nine.",
            "Jim quickly realized the big fax machine was broken again.",
            "A quivering jaguar vexes the bold fox who jumps at midnight.",
            "Twelve flowing lines of black type fill this small PDF page.",
        ];
        for (index, line) in samples.iter().enumerate() {
            if index > 0 {
                lines.push_str("T*\n");
            }
            lines.push('(');
            lines.push_str(line);
            lines.push_str(") Tj\n");
        }
        lines.push_str("ET\n");
        let stream = lines.into_bytes();
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        let o3 = push_pdf_obj(
            &mut body,
            3,
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 220 240] /Contents 4 0 R /Resources << /Font << /F1 << /Type /Font /Subtype /Type1 /BaseFont /Helvetica >> >> >> >>",
        );
        let o4 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(&stream);
        body.extend_from_slice(b"endstream\nendobj\n");
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 5\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    fn push_pdf_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
        let offset = u32::try_from(body.len()).expect("offset");
        body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        body.extend_from_slice(payload);
        body.extend_from_slice(b"\nendobj\n");
        offset
    }
}
