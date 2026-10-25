//! resvg raster for SVG bytes.
//!
//! External references are refused before parse and are not fetched.
//! The image resolver records a fetch and returns nothing. It does not
//! open a file and it does not open a network connection.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use super::media::{self, PreviewKind};
use super::safety;

/// Counts resolver hits. Production and tests share this.
/// A hit means the parser asked for an external image. The resolver
/// still returns nothing.
#[derive(Clone)]
pub(crate) struct SvgFetcher {
    hits: Arc<AtomicU64>,
}

impl SvgFetcher {
    #[must_use]
    pub(crate) fn noop() -> Self {
        Self {
            hits: Arc::new(AtomicU64::new(0)),
        }
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn hits(&self) -> u64 {
        self.hits.load(Ordering::SeqCst)
    }

    fn record(&self, _href: &str) {
        self.hits.fetch_add(1, Ordering::SeqCst);
    }
}

/// Pixels from an SVG raster, or why it was not painted.
pub(crate) enum SvgRaster {
    Image {
        width: u32,
        height: u32,
        rgba: Vec<u8>,
        factor: f64,
    },
    Denied,
    Unreadable,
}

enum SvgFail {
    Denied,
    Unreadable,
}

/// Source pixels per texture pixel. 1 when the SVG is missing or unscaled.
#[cfg(test)]
#[must_use]
pub(crate) fn raster_factor(bytes: &[u8]) -> f64 {
    parse_tree(bytes, &SvgFetcher::noop())
        .map(|tree| factor_of(&tree))
        .unwrap_or(1.0)
}

/// Parse for a repository icon. External markup is omitted. The resolver
/// does not open a file.
#[must_use]
pub(crate) fn tree_from_bytes(bytes: &[u8]) -> Option<resvg::usvg::Tree> {
    parse_tree(bytes, &SvgFetcher::noop()).ok()
}

/// Rasterize `tree` into unpremultiplied RGBA.
#[must_use]
pub(crate) fn render_tree(
    tree: &resvg::usvg::Tree,
    width: u32,
    height: u32,
    transform: resvg::tiny_skia::Transform,
) -> Option<Vec<u8>> {
    let mut pixmap = resvg::tiny_skia::Pixmap::new(width, height)?;
    resvg::render(tree, transform, &mut pixmap.as_mut());
    Some(pixmap.take_demultiplied())
}

/// Refuse external markup before `usvg` parses, then rasterize.
/// `fetch` records each image the parser asks for. Those calls stay at
/// zero when the markup is refused. The resolver returns no bytes.
pub(crate) fn rasterize(bytes: &[u8], fetch: &SvgFetcher) -> SvgRaster {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if media::media_load_kind(PreviewKind::Svg, len).is_err() {
        return SvgRaster::Unreadable;
    }
    let tree = match parse_tree(bytes, fetch) {
        Ok(tree) => tree,
        Err(SvgFail::Denied) => return SvgRaster::Denied,
        Err(SvgFail::Unreadable) => return SvgRaster::Unreadable,
    };
    let size = tree.size();
    let src_w = size.width();
    let src_h = size.height();
    let Some(out) = media::svg_output_size(src_w as u32, src_h as u32) else {
        return SvgRaster::Unreadable;
    };
    let sx = out.0 as f32 / src_w;
    let sy = out.1 as f32 / src_h;
    let Some(rgba) = render_tree(
        &tree,
        out.0,
        out.1,
        resvg::tiny_skia::Transform::from_scale(sx, sy),
    ) else {
        return SvgRaster::Unreadable;
    };
    let width = out.0;
    let height = out.1;
    if !media::decode_pixels_allowed(width, height)
        || !media::svg_raster_edge_allowed(width.max(height))
    {
        return SvgRaster::Unreadable;
    }
    SvgRaster::Image {
        width,
        height,
        rgba,
        factor: factor_of(&tree),
    }
}

/// `svg_risk_denied` runs before `Tree::from_data`. It also covers scripts
/// and event handlers (`svg_external_denied` stays the href check). Default
/// options leave the local-file search unset. The resolver does not read a path.
fn parse_tree(bytes: &[u8], fetch: &SvgFetcher) -> Result<resvg::usvg::Tree, SvgFail> {
    let Ok(markup) = std::str::from_utf8(bytes) else {
        return Err(SvgFail::Unreadable);
    };
    if safety::svg_risk_denied(markup) {
        return Err(SvgFail::Denied);
    }
    let opt = href_options(fetch.clone());
    resvg::usvg::Tree::from_data(bytes, &opt).map_err(|_| SvgFail::Unreadable)
}

fn href_options(fetch: SvgFetcher) -> resvg::usvg::Options<'static> {
    let mut opt = resvg::usvg::Options::default();
    let data_fetch = fetch.clone();
    let string_fetch = fetch;
    opt.image_href_resolver = resvg::usvg::ImageHrefResolver {
        resolve_data: Box::new(move |mime, _data, _opt| {
            data_fetch.record(mime);
            None
        }),
        resolve_string: Box::new(move |href, _opt| {
            string_fetch.record(href);
            None
        }),
    };
    opt
}

fn factor_of(tree: &resvg::usvg::Tree) -> f64 {
    let size = tree.size();
    let width = size.width().round();
    let height = size.height().round();
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return 1.0;
    }
    media::svg_raster_factor(width as u32, height as u32)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::media::SVG_RASTER_LONG_EDGE_MAX;

    fn local_rect(width: u32, height: u32) -> String {
        format!(
            r#"<svg width="{width}" height="{height}"><rect width="{width}" height="{height}" fill="rgb(226,27,36)"/></svg>"#
        )
    }

    #[test]
    fn external_href_and_url_are_refused_with_no_fetch() {
        let href = br#"<svg width="8" height="8"><image href="file:///picture.png" width="8" height="8"/></svg>"#;
        let href_fetch = SvgFetcher::noop();
        assert!(matches!(rasterize(href, &href_fetch), SvgRaster::Denied));
        assert_eq!(href_fetch.hits(), 0);

        let url_fn = br#"<svg width="8" height="8"><rect width="8" height="8" fill="url(file:///picture.png)"/></svg>"#;
        let url_fetch = SvgFetcher::noop();
        assert!(matches!(rasterize(url_fn, &url_fetch), SvgRaster::Denied));
        assert_eq!(url_fetch.hits(), 0);

        let url_style = br#"<svg width="8" height="8"><rect width="8" height="8" style="fill:url(file:///picture.png)"/></svg>"#;
        let style_fetch = SvgFetcher::noop();
        assert!(matches!(
            rasterize(url_style, &style_fetch),
            SvgRaster::Denied
        ));
        assert_eq!(style_fetch.hits(), 0);

        let relative = br#"<svg width="8" height="8"><image href="picture.png" width="8" height="8"/><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
        let relative_fetch = SvgFetcher::noop();
        let painted = rasterize(relative, &relative_fetch);
        assert!(
            matches!(painted, SvgRaster::Image { .. }),
            "a local drawing should rasterize"
        );
        assert!(
            relative_fetch.hits() >= 1,
            "the image resolver was not asked, hits {}",
            relative_fetch.hits()
        );
    }

    #[test]
    fn the_long_edge_stays_within_4096_pixels() {
        assert_eq!(SVG_RASTER_LONG_EDGE_MAX, 4096);
        let wide = local_rect(SVG_RASTER_LONG_EDGE_MAX * 2, 8);
        let fetch = SvgFetcher::noop();
        let SvgRaster::Image {
            width,
            height,
            factor,
            ..
        } = rasterize(wide.as_bytes(), &fetch)
        else {
            panic!("wide svg should rasterize");
        };
        assert_eq!(fetch.hits(), 0);
        assert_eq!(width, SVG_RASTER_LONG_EDGE_MAX);
        assert_eq!(height, 4);
        assert!(width.max(height) <= SVG_RASTER_LONG_EDGE_MAX);
        assert!((factor - 2.0).abs() < 1e-6, "factor {factor}");
        let exact = local_rect(SVG_RASTER_LONG_EDGE_MAX, 16);
        let SvgRaster::Image {
            width: exact_w,
            height: exact_h,
            ..
        } = rasterize(exact.as_bytes(), &SvgFetcher::noop())
        else {
            panic!("4096 svg should rasterize");
        };
        assert_eq!(exact_w, SVG_RASTER_LONG_EDGE_MAX);
        assert_eq!(exact_h, 16);
    }

    #[test]
    fn the_check_is_textually_before_the_parse() {
        const SVG: &str = include_str!("svg_raster.rs");
        let svg = SVG.split("mod tests").next().expect("module");
        let start = svg.find("fn parse_tree").expect("parse_tree");
        let body = &svg[start..svg.find("fn href_options").expect("href_options")];
        let denied = body.find("safety::svg_risk_denied(").expect("check");
        let parse = body.find("Tree::from_data").expect("parse");
        assert!(denied < parse);
        assert!(body.contains("usvg::"));
        assert!(svg.contains("resvg::render"));
        assert!(svg.contains("tiny_skia"));
        assert!(svg.contains("svg_output_size"));
        assert!(!svg.contains("resources_dir"));
        assert!(!svg.contains("PixbufLoader"));
    }
}
