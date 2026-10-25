//! SVG previewer widget. The resvg raster stays in [`crate::preview::svg_raster`].
//! The raster runs on the shared job runner, one job per preview slot.
//! A newer file cancels the older job. The callback holds a weak page,
//! so a closed preview is freed while the raster is still running.

#[cfg(test)]
use std::sync::atomic::AtomicU64;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
static GATE_ENTRIES: AtomicU64 = AtomicU64::new(0);

use crate::preview::media::{self, PreviewKind};
use crate::preview::media_view::{MediaView, WeakMediaView};
use crate::preview::registry::{PreviewSlot, Previewer, RegisteredKind};
use crate::preview::safety;
use crate::preview::svg_raster::{self, SvgFetcher, SvgRaster};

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
            svg_raster::rasterize(&owned, &fetch)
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
    use crate::preview::svg_raster::rasterize;

    fn local_rect(width: u32, height: u32) -> String {
        format!(
            r#"<svg width="{width}" height="{height}"><rect width="{width}" height="{height}" fill="rgb(226,27,36)"/></svg>"#
        )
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
