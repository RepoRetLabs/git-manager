//! SVG previewer. External references are refused before parse.
//! The raster runs on the shared job runner, one job per preview slot.
//! A newer file cancels the older job. The callback holds a weak page,
//! so a closed preview is freed while the raster is still running.
//! The image resolver records a fetch and returns nothing. It does not
//! open a file and it does not open a network connection.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
static GATE_ENTRIES: AtomicU64 = AtomicU64::new(0);

use super::super::media::{self, PreviewKind};
use super::super::media_view::{MediaView, WeakMediaView};
use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};
use super::super::safety;

const KINDS: &[RegisteredKind] = &[RegisteredKind::Svg];
const JOB_WAIT: Duration = Duration::from_secs(5);

/// Registered SVG row. The slot's media page owns the job.
pub struct SvgPreviewer;

impl Previewer for SvgPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, rel: &std::path::Path, sniff: Option<&[u8]>) -> bool {
        media::preview_kind(rel, sniff) == Some(PreviewKind::Svg)
    }

    fn byte_cap(&self) -> u64 {
        media::IMAGE_BYTES_MAX
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_media(PreviewKind::Svg, bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_media(PreviewKind::Svg);
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_media(PreviewKind::Svg, bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_media(PreviewKind::Svg);
    }
}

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

/// Start an SVG preview. External markup and a file past the byte cap do not mount.
/// A local drawing rasterizes off the UI thread.
pub(crate) fn open(view: &MediaView, bytes: &[u8]) -> bool {
    if !can_schedule(bytes) {
        view.clear();
        return false;
    }
    let gen = view.begin_still_image(PreviewKind::Svg, bytes);
    spawn(view, gen, bytes);
    true
}

/// Drop the slot's image job so a file switch cancels an SVG raster.
pub(crate) fn cancel(view: &MediaView) {
    view.jobs.replace(None);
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

fn can_schedule(bytes: &[u8]) -> bool {
    let len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if media::media_load_kind(PreviewKind::Svg, len).is_err() {
        return false;
    }
    let Ok(markup) = std::str::from_utf8(bytes) else {
        return false;
    };
    !safety::svg_risk_denied(markup)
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

fn spawn(view: &MediaView, gen: u32, bytes: &[u8]) {
    let cancel = Arc::new(AtomicBool::new(false));
    let gate = view.jobs.gate();
    let owned: Arc<[u8]> = Arc::from(bytes);
    let runner = view.jobs.runner().clone();
    let key = view.jobs.key();
    view.jobs.replace(None);
    let paint_on = view.downgrade();
    let fetch = SvgFetcher::noop();
    let handle = runner.spawn(
        key.as_str(),
        Arc::clone(&cancel),
        move || {
            if !wait_for_gate(gate.as_ref(), &cancel) {
                return SvgRaster::Unreadable;
            }
            rasterize(&owned, &fetch)
        },
        move |decoded| {
            let Some(decoded) = decoded else {
                apply(paint_on, gen, SvgRaster::Unreadable);
                return;
            };
            apply(paint_on, gen, decoded);
        },
    );
    view.jobs.replace(Some(handle));
}

fn apply(paint_on: WeakMediaView, gen: u32, decoded: SvgRaster) {
    let Some(view) = paint_on.upgrade() else {
        return;
    };
    if view.raster_generation() != gen {
        return;
    }
    match decoded {
        SvgRaster::Image {
            width,
            height,
            rgba,
            factor,
        } => view.paint_svg_image(gen, width, height, &rgba, factor),
        SvgRaster::Denied | SvgRaster::Unreadable => view.clear(),
    }
}

fn wait_for_gate(gate: Option<&Arc<AtomicBool>>, cancel: &AtomicBool) -> bool {
    #[cfg(test)]
    if gate.is_some_and(|gate| gate.load(Ordering::SeqCst)) {
        GATE_ENTRIES.fetch_add(1, Ordering::SeqCst);
    }
    let started = Instant::now();
    loop {
        if cancel.load(Ordering::SeqCst) {
            return false;
        }
        let held = gate.is_some_and(|gate| gate.load(Ordering::SeqCst));
        if !held || started.elapsed() > JOB_WAIT {
            return !cancel.load(Ordering::SeqCst);
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    use gtk::prelude::*;

    use super::*;
    use crate::jobs;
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
    fn bug21_script_and_event_handler_svgs_are_refused() {
        let samples: [&[u8]; 3] = [
            br#"<svg width="8" height="8"><script>alert(1)</script><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#,
            br#"<svg width="8" height="8" onload="alert(1)"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#,
            br#"<svg width="8" height="8"><rect width="8" height="8" ONCLICK = "x()" fill="rgb(226,27,36)"/></svg>"#,
        ];
        for bytes in samples {
            assert!(
                matches!(rasterize(bytes, &SvgFetcher::noop()), SvgRaster::Denied),
                "risky svg should be denied"
            );
            assert!(!can_schedule(bytes));
        }
        let local = local_rect(8, 8);
        assert!(matches!(
            rasterize(local.as_bytes(), &SvgFetcher::noop()),
            SvgRaster::Image { .. }
        ));
        let plain = r#"<svg width="8" height="8" font-family="a" version="1.1"><rect width="8" height="8" fill="rgb(226,27,36)"/></svg>"#;
        assert!(!safety::svg_risk_denied(plain));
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
        const SVG: &str = include_str!("svg.rs");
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

    struct Release(Arc<AtomicBool>);

    impl Drop for Release {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    #[gtk::test]
    fn a_local_svg_paints_off_the_ui_thread_and_an_external_one_does_not_start() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let external = br#"<svg width="8" height="8"><image href="file:///picture.png" width="8" height="8"/></svg>"#;
        assert!(!view.show(PreviewKind::Svg, external));
        assert_eq!(jobs::live_workers(), 0);
        assert!(view.jobs.painted().is_empty());

        let local = local_rect(8, 8);
        assert!(view.show(PreviewKind::Svg, local.as_bytes()));
        let expected = view.raster_generation();
        let wait = view.clone();
        crate::test_support::pump_until("the svg is painted", move || {
            wait.jobs.painted().last().copied() == Some(expected)
        });
        let pixel = view.raster_pixel0().expect("pixel");
        assert!(
            pixel[0] > pixel[2].saturating_add(80),
            "svg red channel must stay red: {pixel:?}"
        );
        assert!((view.raster_factor() - 1.0).abs() < 1e-6);
    }

    #[gtk::test]
    fn a_closed_preview_is_freed_before_its_svg_raster_finishes() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let weak = view.root.downgrade();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let local = local_rect(8, 8);
        assert!(view.show(PreviewKind::Svg, local.as_bytes()));
        crate::test_support::pump_until("svg raster is waiting on the gate", || {
            jobs::live_workers() == 1
        });
        drop(view);
        crate::test_support::pump_until("closed preview is freed during the svg raster", || {
            weak.upgrade().is_none()
        });
        assert!(weak.upgrade().is_none());
        assert!(hold.load(Ordering::SeqCst));
        drop(release);
        crate::test_support::pump_until("svg raster finished after close", || {
            jobs::live_workers() == 0
        });
    }

    #[gtk::test]
    fn a_stale_raster_does_not_apply_after_the_generation_moves() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let bad = br#"<svg width="8" height="8"><rect"#;
        assert!(matches!(
            rasterize(bad, &SvgFetcher::noop()),
            SvgRaster::Unreadable
        ));
        assert!(view.show(PreviewKind::Svg, bad));
        crate::test_support::pump_until("stale svg raster is waiting", || {
            jobs::live_workers() == 1
        });
        let good = local_rect(8, 8);
        let gen = view.begin_still_image(PreviewKind::Svg, good.as_bytes());
        assert!(view.same_bytes(good.as_bytes()));
        hold.store(false, Ordering::SeqCst);
        crate::test_support::pump_until("stale svg raster finished", || jobs::live_workers() == 0);
        assert_eq!(view.raster_generation(), gen);
        assert!(view.same_bytes(good.as_bytes()));
        assert!(
            view.jobs.painted().is_empty(),
            "a stale raster painted {:?}",
            view.jobs.painted()
        );
        drop(release);
    }

    #[gtk::test]
    fn switching_files_cancels_the_older_svg_job() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let first_svg = local_rect(8, 8);
        let second_svg = local_rect(9, 9);
        let first = GATE_ENTRIES.load(Ordering::SeqCst);
        assert!(view.show(PreviewKind::Svg, first_svg.as_bytes()));
        crate::test_support::pump_until("first svg job is in the gate", || {
            GATE_ENTRIES.load(Ordering::SeqCst) > first && jobs::live_workers() == 1
        });
        let before_switch = GATE_ENTRIES.load(Ordering::SeqCst);
        assert!(view.show(PreviewKind::Svg, second_svg.as_bytes()));
        crate::test_support::pump_until("newer svg job reached the gate", || {
            GATE_ENTRIES.load(Ordering::SeqCst) > before_switch
        });
        crate::test_support::pump_until("older svg job left the gate", || {
            jobs::live_workers() == 1
        });
        assert_eq!(jobs::live_workers(), 1);
        drop(release);
        let expected = view.raster_generation();
        crate::test_support::pump_until("the newer svg is painted", || {
            view.jobs.painted().last().copied() == Some(expected)
        });
        assert_eq!(view.jobs.painted(), vec![expected]);
    }
}
