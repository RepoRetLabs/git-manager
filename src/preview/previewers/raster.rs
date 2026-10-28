//! Raster previewer. Pixel decode runs on the shared job runner.
//! One job is keyed to the preview slot. A newer file cancels the older job.
//! A late result paints only when its generation is still current.
//! The callback holds a weak page, so a closed preview is freed while the
//! decode is still running.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant};

#[cfg(test)]
static GATE_ENTRIES: AtomicU64 = AtomicU64::new(0);

static NEXT_SLOT: AtomicU64 = AtomicU64::new(1);

use gtk::prelude::*;

use super::super::decode::{self, RasterDecode};
use super::super::media::{self, PreviewKind};
use super::super::media_view::{MediaView, WeakMediaView};
use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};
use super::super::safety;
use crate::jobs::{JobHandle, JobRunner};

/// One decode at a time for this preview slot.
/// The runner, the handle, and the slot key live here.
pub(crate) struct RasterJobs {
    runner: JobRunner,
    job: Rc<RefCell<Option<JobHandle>>>,
    slot: u64,
    #[cfg(test)]
    probe: jobs_probe::Probe,
}

impl RasterJobs {
    pub(crate) fn new() -> Self {
        Self {
            runner: JobRunner::new(),
            job: Rc::new(RefCell::new(None)),
            slot: NEXT_SLOT.fetch_add(1, Ordering::Relaxed),
            #[cfg(test)]
            probe: jobs_probe::Probe::new(),
        }
    }

    #[must_use]
    pub(crate) fn runner(&self) -> &JobRunner {
        &self.runner
    }

    pub(crate) fn replace(&self, job: Option<JobHandle>) {
        *self.job.borrow_mut() = job;
    }

    #[must_use]
    pub(crate) fn key(&self) -> String {
        format!("raster-{}", self.slot)
    }

    #[must_use]
    pub(crate) fn gate(&self) -> Option<Arc<AtomicBool>> {
        #[cfg(test)]
        {
            self.probe.gate()
        }
        #[cfg(not(test))]
        {
            None
        }
    }
}

/// Test-only gate and painted generations. Release builds omit them.
#[cfg(test)]
mod jobs_probe {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::AtomicBool;
    use std::sync::Arc;

    pub(super) struct Probe {
        gate: Rc<RefCell<Option<Arc<AtomicBool>>>>,
        gens: Rc<RefCell<Vec<u32>>>,
    }

    impl Probe {
        pub(super) fn new() -> Self {
            Self {
                gate: Rc::new(RefCell::new(None)),
                gens: Rc::new(RefCell::new(Vec::new())),
            }
        }

        pub(super) fn gate(&self) -> Option<Arc<AtomicBool>> {
            self.gate.borrow().clone()
        }

        fn set_gate(&self, gate: Option<Arc<AtomicBool>>) {
            *self.gate.borrow_mut() = gate;
        }

        fn record(&self, gen: u32) {
            self.gens.borrow_mut().push(gen);
        }

        fn painted(&self) -> Vec<u32> {
            self.gens.borrow().clone()
        }
    }

    impl super::RasterJobs {
        pub(crate) fn set_gate(&self, gate: Option<Arc<AtomicBool>>) {
            self.probe.set_gate(gate);
        }

        pub(crate) fn record(&self, gen: u32) {
            self.probe.record(gen);
        }

        #[must_use]
        pub(crate) fn painted(&self) -> Vec<u32> {
            self.probe.painted()
        }
    }
}

/// Too-large page. Open externally goes through preview safety.
pub(crate) struct LimitPage {
    page: adw::StatusPage,
    open: gtk::Button,
    root: Rc<RefCell<Option<PathBuf>>>,
    rel: Rc<RefCell<Option<PathBuf>>>,
}

impl LimitPage {
    pub(crate) fn new() -> Self {
        let page = adw::StatusPage::new();
        page.set_title("Too large");
        page.set_description(Some(safety::RASTER_TOO_LARGE));
        let open = gtk::Button::with_label("Open externally");
        open.set_sensitive(false);
        open.add_css_class("pill");
        let root: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        let rel: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        {
            let root_slot = Rc::clone(&root);
            let rel_slot = Rc::clone(&rel);
            open.connect_clicked(move |button| {
                let root = root_slot.borrow().clone();
                let rel = rel_slot.borrow().clone();
                if let (Some(root), Some(rel)) = (root, rel) {
                    crate::host::linux::common::preview::launch::present_native_open(
                        button.upcast_ref(),
                        &root,
                        &rel,
                        None,
                    );
                }
            });
        }
        page.set_child(Some(&open));
        Self {
            page,
            open,
            root,
            rel,
        }
    }

    #[must_use]
    pub(crate) fn widget(&self) -> &adw::StatusPage {
        &self.page
    }

    pub(crate) fn note(&self, root: Option<&Path>, rel: Option<&Path>) {
        *self.root.borrow_mut() = root.map(Path::to_path_buf);
        *self.rel.borrow_mut() = rel.map(Path::to_path_buf);
        let has_root = self.root.borrow().is_some();
        let has_rel = self.rel.borrow().is_some();
        self.open.set_sensitive(has_root && has_rel);
    }

    /// Show the too-large page. The view still owns stack, canvas, and chrome.
    pub(crate) fn present(&self, view: &MediaView) {
        cancel(view);
        crate::host::linux::common::preview::svg::cancel(view);
        view.show_raster_limit();
    }
}

#[cfg(test)]
mod limit_probe {
    use gtk::prelude::*;

    impl super::LimitPage {
        #[must_use]
        pub(crate) fn text(&self) -> String {
            self.page
                .description()
                .map(|text| text.to_string())
                .unwrap_or_default()
        }

        #[must_use]
        pub(crate) fn open_sensitive(&self) -> bool {
            self.open.is_sensitive()
        }

        pub(crate) fn activate_open(&self) {
            self.open.emit_clicked();
        }
    }
}

const KINDS: &[RegisteredKind] = &[RegisteredKind::Raster];
const JOB_WAIT: Duration = Duration::from_secs(5);

/// Registered raster row. The slot's media page owns the job.
pub struct RasterPreviewer;

impl Previewer for RasterPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, rel: &std::path::Path, sniff: Option<&[u8]>) -> bool {
        media::preview_kind(rel, sniff) == Some(PreviewKind::Raster)
    }

    fn byte_cap(&self) -> u64 {
        media::IMAGE_BYTES_MAX
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_media(PreviewKind::Raster, bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_media(PreviewKind::Raster);
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_media(PreviewKind::Raster, bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_media(PreviewKind::Raster);
    }

    fn over_limit(&self, slot: &dyn PreviewSlot) -> bool {
        slot.show_over_limit(RegisteredKind::Raster)
    }
}

/// Start a raster preview. Over the byte or pixel cap, show the limit page.
/// An unreadable header does not mount. A readable image decodes off the UI thread.
pub(crate) fn open(view: &MediaView, bytes: &[u8]) -> bool {
    match decode::raster_header(bytes) {
        decode::RasterHeader::OverLimit => {
            view.limit.present(view);
            true
        }
        decode::RasterHeader::Unreadable => false,
        decode::RasterHeader::Ready => {
            let gen = view.begin_still_image(PreviewKind::Raster, bytes);
            spawn(view, gen, bytes);
            true
        }
    }
}

fn spawn(view: &MediaView, gen: u32, bytes: &[u8]) {
    let cancel = Arc::new(AtomicBool::new(false));
    let gate = view.jobs.gate();
    let owned: Arc<[u8]> = Arc::from(bytes);
    let runner = view.jobs.runner().clone();
    let key = view.jobs.key();
    view.jobs.replace(None);
    let paint_on = view.downgrade();
    let handle = runner.spawn(
        key.as_str(),
        Arc::clone(&cancel),
        move || {
            if !wait_for_gate(gate.as_ref(), &cancel) {
                return RasterDecode::Unreadable;
            }
            decode::decode_raster(&owned)
        },
        move |decoded| {
            let Some(decoded) = decoded else {
                apply(paint_on, gen, RasterDecode::Unreadable);
                return;
            };
            apply(paint_on, gen, decoded);
        },
    );
    view.jobs.replace(Some(handle));
}

fn apply(paint_on: WeakMediaView, gen: u32, decoded: RasterDecode) {
    let Some(view) = paint_on.upgrade() else {
        return;
    };
    if view.raster_generation() != gen {
        return;
    }
    match decoded {
        RasterDecode::Image {
            width,
            height,
            rgba,
        } => view.paint_raster_image(gen, width, height, &rgba),
        RasterDecode::OverLimit => view.limit.present(&view),
        RasterDecode::Unreadable => view.clear(),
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

/// Drop the slot's raster job so a file switch cancels it.
pub(crate) fn cancel(view: &MediaView) {
    view.jobs.replace(None);
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::fs;
    use std::path::Path;
    use std::rc::Rc;

    use image::{DynamicImage, Rgb, RgbImage};

    use super::*;
    use crate::preview::media::IMAGE_BYTES_MAX;
    use crate::preview::registry::{Opened, PreviewHost, PreviewSlot};
    use crate::preview::safety::RASTER_TOO_LARGE;

    fn over_limit_alert(fragment: &str) -> Option<adw::AlertDialog> {
        use adw::prelude::AlertDialogExt;
        use gtk::prelude::{Cast, WidgetExt};

        fn walk(widget: &gtk::Widget, fragment: &str) -> Option<adw::AlertDialog> {
            if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
                if dialog
                    .heading()
                    .is_some_and(|heading| heading.contains(fragment))
                {
                    return Some(dialog);
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(found) = walk(&node, fragment) {
                    return Some(found);
                }
                child = node.next_sibling();
            }
            None
        }
        for widget in gtk::Window::list_toplevels() {
            if let Some(found) = walk(widget.upcast_ref(), fragment) {
                return Some(found);
            }
        }
        None
    }

    fn over_limit_click_open(dialog: &adw::AlertDialog) {
        use adw::prelude::{AlertDialogExt, AlertDialogExtManual};
        use gtk::prelude::{ButtonExt, WidgetExt};

        assert!(dialog.has_response("open"), "missing open");
        let text = dialog.response_label("open").to_string();
        fn walk(widget: &gtk::Widget, text: &str) -> bool {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button.label().as_deref() == Some(text) {
                    button.emit_clicked();
                    return true;
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if walk(&node, text) {
                    return true;
                }
                child = node.next_sibling();
            }
            false
        }
        assert!(walk(dialog.upcast_ref(), &text), "clicked {text}");
    }

    struct Flag {
        limits: Cell<u32>,
    }

    impl Flag {
        fn new() -> Self {
            Self {
                limits: Cell::new(0),
            }
        }
    }

    impl PreviewSlot for Flag {
        fn mount_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
            false
        }

        fn refresh_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
            false
        }

        fn resize_media(&self, _kind: PreviewKind) {}

        fn teardown_media(&self, _kind: PreviewKind) {}

        fn show_over_limit(&self, kind: RegisteredKind) -> bool {
            if kind != RegisteredKind::Raster {
                return false;
            }
            self.limits.set(self.limits.get().saturating_add(1));
            true
        }
    }

    fn png(width: u32, height: u32, color: [u8; 3]) -> Vec<u8> {
        let img = RgbImage::from_pixel(width, height, Rgb(color));
        let mut out = Vec::new();
        DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("png");
        out
    }

    #[test]
    fn the_host_routes_an_over_cap_raster_to_the_limit_page() {
        let host = PreviewHost::new();
        let slot = Flag::new();
        let bytes = vec![0u8; (IMAGE_BYTES_MAX as usize).saturating_add(1)];
        let opened = host.open(&slot, Path::new("wide.png"), Some(&bytes), &bytes, false);
        assert_eq!(
            opened,
            Opened {
                shown: true,
                sides: false
            }
        );
        assert_eq!(slot.limits.get(), 1);
        assert!(host.is_mounted(RegisteredKind::Raster));
    }

    #[gtk::test]
    fn byte_and_pixel_caps_show_the_over_limit_page() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let wide = png(media::DECODE_PIXEL_MAX + 1, 1, [0x11, 0x22, 0x33]);
        assert!(view.show(PreviewKind::Raster, &wide));
        assert!(view.raster_limit_visible());
        assert_eq!(view.limit.text(), RASTER_TOO_LARGE);
        assert!(!view.limit.open_sensitive());

        let tmp = tempfile::tempdir().expect("temp");
        fs::write(tmp.path().join("photo.png"), &wide).expect("photo");
        view.note_raster_target(Some(tmp.path()), Some(Path::new("photo.png")));
        assert!(view.limit.open_sensitive());
        let sink = Rc::new(RefCell::new(Vec::new()));
        let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
        view.limit.activate_open();
        assert!(
            sink.borrow().is_empty(),
            "Open externally launched before confirm"
        );
        let dialog = over_limit_alert("Open photo.png");
        assert!(
            dialog.is_some(),
            "Open externally did not ask before a system launch"
        );
        over_limit_click_open(&dialog.expect("dialog"));
        let recorded = sink.borrow().clone();
        assert_eq!(recorded.len(), 1, "confirm did not ask the OS");
        assert!(recorded[0].contains("photo.png"), "opened {}", recorded[0]);
        assert!(!recorded[0].contains("http"));

        let huge = vec![0u8; (IMAGE_BYTES_MAX as usize).saturating_add(1)];
        assert!(view.show(PreviewKind::Raster, &huge));
        assert!(view.raster_limit_visible());
        assert_eq!(view.limit.text(), RASTER_TOO_LARGE);
    }

    #[gtk::test]
    fn fast_switching_paints_only_the_latest_image() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let hold = Arc::new(AtomicBool::new(true));
        let _release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let red = png(2, 2, [0xE2, 0x1B, 0x24]);
        let blue = png(2, 2, [0x20, 0x40, 0xC0]);
        assert!(view.show(PreviewKind::Raster, &red));
        assert!(view.show(PreviewKind::Raster, &blue));
        assert!(view.show(PreviewKind::Raster, &red));
        let expected = view.raster_generation();
        hold.store(false, Ordering::SeqCst);
        let wait = view.clone();
        crate::test_support::pump_until("the latest raster is painted", move || {
            wait.jobs.painted().last().copied() == Some(expected)
        });
        assert_eq!(view.jobs.painted(), vec![expected]);
        let pixel = view.raster_pixel0().expect("pixel");
        assert_eq!(pixel, [0xE2, 0x1B, 0x24, 0xFF]);
    }

    struct Release(Arc<AtomicBool>);

    impl Drop for Release {
        fn drop(&mut self) {
            self.0.store(false, Ordering::SeqCst);
        }
    }

    /// Damage the pixel data and leave the header readable.
    fn corrupt_png_pixels(mut bytes: Vec<u8>) -> Vec<u8> {
        let at = bytes.len().saturating_sub(24);
        assert!(at > 40, "png too small to corrupt");
        bytes[at] ^= 0x5A;
        bytes
    }

    #[gtk::test]
    fn a_closed_preview_is_freed_before_its_decode_finishes() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let weak = view.root.downgrade();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let red = png(2, 2, [0xE2, 0x1B, 0x24]);
        assert!(view.show(PreviewKind::Raster, &red));
        crate::test_support::pump_until("raster decode is waiting on the gate", || {
            crate::jobs::live_workers() == 1
        });
        drop(view);
        crate::test_support::pump_until("closed preview is freed during decode", || {
            weak.upgrade().is_none()
        });
        assert!(
            weak.upgrade().is_none(),
            "a closed preview stayed alive until decode finished"
        );
        assert!(
            hold.load(Ordering::SeqCst),
            "the decode gate was released before the preview was freed"
        );
        drop(release);
        crate::test_support::pump_until("raster decode finished after close", || {
            crate::jobs::live_workers() == 0
        });
    }

    #[gtk::test]
    fn a_stale_decode_does_not_apply_after_the_generation_moves() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let bad = corrupt_png_pixels(png(2, 2, [0x11, 0x22, 0x33]));
        assert_eq!(decode::raster_header(&bad), decode::RasterHeader::Ready);
        assert!(matches!(
            decode::decode_raster(&bad),
            RasterDecode::Unreadable
        ));
        assert!(view.show(PreviewKind::Raster, &bad));
        crate::test_support::pump_until("stale raster decode is waiting", || {
            crate::jobs::live_workers() == 1
        });
        let good = png(2, 2, [0x20, 0x40, 0xC0]);
        let gen = view.begin_still_image(PreviewKind::Raster, &good);
        assert!(view.same_bytes(&good));
        hold.store(false, Ordering::SeqCst);
        crate::test_support::pump_until("stale raster decode finished", || {
            crate::jobs::live_workers() == 0
        });
        assert_eq!(view.raster_generation(), gen);
        assert!(view.same_bytes(&good));
        assert!(
            view.jobs.painted().is_empty(),
            "a stale decode painted {:?}",
            view.jobs.painted()
        );
        assert!(!view.raster_limit_visible());
        drop(release);
    }

    #[gtk::test]
    fn switching_files_cancels_the_older_raster_job() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let view = MediaView::new();
        let hold = Arc::new(AtomicBool::new(true));
        let release = Release(Arc::clone(&hold));
        view.jobs.set_gate(Some(Arc::clone(&hold)));
        let red = png(2, 2, [0xE2, 0x1B, 0x24]);
        let blue = png(2, 2, [0x20, 0x40, 0xC0]);
        let first = super::GATE_ENTRIES.load(Ordering::SeqCst);
        assert!(view.show(PreviewKind::Raster, &red));
        crate::test_support::pump_until("first raster job is in the gate", || {
            super::GATE_ENTRIES.load(Ordering::SeqCst) > first && crate::jobs::live_workers() == 1
        });
        let before_switch = super::GATE_ENTRIES.load(Ordering::SeqCst);
        assert!(view.show(PreviewKind::Raster, &blue));
        crate::test_support::pump_until("newer raster job reached the gate", || {
            super::GATE_ENTRIES.load(Ordering::SeqCst) > before_switch
        });
        crate::test_support::pump_until("older raster job left the gate", || {
            crate::jobs::live_workers() == 1
        });
        assert_eq!(crate::jobs::live_workers(), 1);
        assert!(
            hold.load(Ordering::SeqCst),
            "the gate was released before the older job was cancelled"
        );
        drop(release);
        let expected = view.raster_generation();
        crate::test_support::pump_until("the newer raster is painted", || {
            view.jobs.painted().last().copied() == Some(expected)
        });
        assert_eq!(view.jobs.painted(), vec![expected]);
    }
}
