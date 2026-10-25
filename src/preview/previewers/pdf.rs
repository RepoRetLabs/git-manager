//! PDF preview state. The sharp worker, the open measure, and link review live here.
//! Fit, Fill, and the zoom menu stay on the media page.

pub(crate) mod links;
mod measure;
pub(crate) mod sharp;

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
#[cfg(test)]
use std::sync::atomic::AtomicBool;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk::glib;

use super::super::media::{self, PreviewKind};
use super::super::pdf_links::PageLinks;
use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};
use super::super::view::PdfAutomaticChoice;
use crate::jobs::{JobHandle, JobRunner};
use links::LinkShell;
use sharp::{PdfTile, SharpSlot};

static NEXT_PDF_SLOT: AtomicU64 = AtomicU64::new(1);

/// Quiet time after a zoom before a sharp PDF raster starts.
pub(crate) const PDF_SHARP_WAIT: Duration = Duration::from_millis(200);

/// Failed size or link reads for one page of this file. After this many,
/// that page is not asked again until the file changes.
pub(crate) const PDF_READ_FAIL_CAP: u8 = 3;
/// Sharp textures, counted by their RGBA bytes.
pub(crate) const PDF_SHARP_CACHE_MAX: usize = 256 * 1024 * 1024;

/// PDF fields for one open file. The media page keeps the shared zoom chrome.
pub(crate) struct PdfSession {
    /// Automatic cap from PDF settings. Default 100% until a gear choice arrives.
    pub(in crate::preview) auto: Rc<Cell<PdfAutomaticChoice>>,
    /// Page 1 size in PDF points. `(0, 0)` when the open file is not a PDF.
    pub(in crate::preview) page_pt: Rc<Cell<(f64, f64)>>,
    /// Logical CSS pixels per page, from the page's point size at 96 dpi.
    pub(in crate::preview) page_layout: Rc<RefCell<Vec<Option<(f64, f64)>>>>,
    /// Page size in PDF points. Page 1 also lives in [`Self::page_pt`].
    pub(in crate::preview) page_pts: Rc<RefCell<Vec<Option<(f64, f64)>>>>,
    pub(in crate::preview) sharp_timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// Cache key: page, zoom step, and the tile rect. `None` is a full page.
    pub(in crate::preview) sharp_cache:
        Rc<RefCell<HashMap<(u32, i32, Option<PdfTile>), SharpSlot>>>,
    pub(in crate::preview) sharp_bytes: Rc<Cell<usize>>,
    pub(in crate::preview) sharp_clock: Rc<Cell<u64>>,
    pub(in crate::preview) shown_step: Rc<RefCell<Vec<Option<i32>>>>,
    pub(in crate::preview) shown_tile: Rc<RefCell<Vec<Option<PdfTile>>>>,
    pub(in crate::preview) sharp_step: Rc<Cell<Option<i32>>>,
    pub(in crate::preview) zoom_gen: Arc<AtomicU64>,
    /// Draws and reads for this open file. Preview owns this runner.
    pub(in crate::preview) runner: JobRunner,
    /// Sharp draws at the current zoom. Dropping one cancels that draw.
    pub(in crate::preview) sharp_jobs: Rc<RefCell<Vec<JobHandle>>>,
    /// Page-size and link reads. A zoom does not cancel these.
    pub(in crate::preview) read_jobs: Rc<RefCell<Vec<JobHandle>>>,
    pub(in crate::preview) sharp_key: String,
    pub(in crate::preview) read_key: String,
    /// Draws and reads still waiting. Tests use this to wait. Release builds omit it.
    #[cfg(test)]
    pub(in crate::preview) inflight: Rc<Cell<usize>>,
    /// Render jobs handed to the worker. Measure and link jobs are not counted.
    #[cfg(test)]
    pub(in crate::preview) jobs_sent: Rc<Cell<u64>>,
    /// When set, a sharp draw waits until the flag clears or the job is cancelled.
    #[cfg(test)]
    pub(in crate::preview) gate: Rc<RefCell<Option<Arc<AtomicBool>>>>,
    /// Zoom generations whose sharp results the runner delivered.
    #[cfg(test)]
    pub(in crate::preview) delivered: Rc<RefCell<Vec<u64>>>,
    /// The open-file measure is already in flight.
    pub(in crate::preview) open_measure: Rc<Cell<bool>>,
    /// Failed open measures for this file. Cleared when the file changes.
    pub(in crate::preview) open_fails: Rc<Cell<u8>>,
    /// Last open-measure failure. The editor shows the binary page.
    pub(in crate::preview) on_unreadable: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Open measures handed to the worker. One per open, not per page.
    #[cfg(test)]
    pub(in crate::preview) measure_sent: Rc<Cell<u64>>,
    /// Pages that already have a size read in flight.
    pub(in crate::preview) measure: Rc<RefCell<Vec<u32>>>,
    /// Failed size reads for one page of this file. The key is page and generation.
    pub(in crate::preview) measure_failed: Rc<RefCell<HashMap<(u32, u32), u8>>>,
    /// Pages whose link parse is already in flight.
    pub(in crate::preview) link_jobs: Rc<RefCell<Vec<u32>>>,
    /// Failed link parses for one page of this file. The key is page and generation.
    pub(in crate::preview) link_failed: Rc<RefCell<HashMap<(u32, u32), u8>>>,
    pub(in crate::preview) link_pages: Rc<RefCell<Vec<Option<PageLinks>>>>,
    pub(in crate::preview) link_focus: Rc<Cell<Option<(u32, usize)>>>,
    pub(in crate::preview) link_hover: Rc<Cell<bool>>,
    pub(in crate::preview) link_press: Rc<Cell<Option<(f64, f64)>>>,
    pub(in crate::preview) link_pending: Rc<RefCell<Option<glib::SourceId>>>,
    pub(in crate::preview) link_shell: Rc<RefCell<Option<LinkShell>>>,
    pub(in crate::preview) link_rings: Rc<RefCell<Vec<gtk::Fixed>>>,
    #[cfg(test)]
    pub(in crate::preview) link_launches: Rc<RefCell<Vec<String>>>,
}

impl PdfSession {
    pub(crate) fn new() -> Self {
        let slot = NEXT_PDF_SLOT.fetch_add(1, Ordering::Relaxed);
        Self {
            auto: Rc::new(Cell::new(PdfAutomaticChoice::Percent(100))),
            page_pt: Rc::new(Cell::new((0.0, 0.0))),
            page_layout: Rc::new(RefCell::new(Vec::new())),
            page_pts: Rc::new(RefCell::new(Vec::new())),
            sharp_timer: Rc::new(RefCell::new(None)),
            sharp_cache: Rc::new(RefCell::new(HashMap::new())),
            sharp_bytes: Rc::new(Cell::new(0)),
            sharp_clock: Rc::new(Cell::new(0)),
            shown_step: Rc::new(RefCell::new(Vec::new())),
            shown_tile: Rc::new(RefCell::new(Vec::new())),
            sharp_step: Rc::new(Cell::new(None)),
            zoom_gen: Arc::new(AtomicU64::new(0)),
            runner: JobRunner::new(),
            sharp_jobs: Rc::new(RefCell::new(Vec::new())),
            read_jobs: Rc::new(RefCell::new(Vec::new())),
            sharp_key: format!("pdf-sharp-{slot}"),
            read_key: format!("pdf-read-{slot}"),
            #[cfg(test)]
            inflight: Rc::new(Cell::new(0)),
            #[cfg(test)]
            jobs_sent: Rc::new(Cell::new(0)),
            #[cfg(test)]
            gate: Rc::new(RefCell::new(None)),
            #[cfg(test)]
            delivered: Rc::new(RefCell::new(Vec::new())),
            open_measure: Rc::new(Cell::new(false)),
            open_fails: Rc::new(Cell::new(0)),
            on_unreadable: Rc::new(RefCell::new(None)),
            #[cfg(test)]
            measure_sent: Rc::new(Cell::new(0)),
            measure: Rc::new(RefCell::new(Vec::new())),
            measure_failed: Rc::new(RefCell::new(HashMap::new())),
            link_jobs: Rc::new(RefCell::new(Vec::new())),
            link_failed: Rc::new(RefCell::new(HashMap::new())),
            link_pages: Rc::new(RefCell::new(Vec::new())),
            link_focus: Rc::new(Cell::new(None)),
            link_hover: Rc::new(Cell::new(false)),
            link_press: Rc::new(Cell::new(None)),
            link_pending: Rc::new(RefCell::new(None)),
            link_shell: Rc::new(RefCell::new(None)),
            link_rings: Rc::new(RefCell::new(Vec::new())),
            #[cfg(test)]
            link_launches: Rc::new(RefCell::new(Vec::new())),
        }
    }
}

const KINDS: &[RegisteredKind] = &[RegisteredKind::Pdf];

/// Registered PDF row. The media page still draws Fit and the zoom menu.
pub struct PdfPreviewer;

impl Previewer for PdfPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, rel: &std::path::Path, sniff: Option<&[u8]>) -> bool {
        media::preview_kind(rel, sniff) == Some(PreviewKind::Pdf)
    }

    fn byte_cap(&self) -> u64 {
        media::PDF_BYTES_MAX
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_media(PreviewKind::Pdf, bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_media(PreviewKind::Pdf);
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_media(PreviewKind::Pdf, bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_media(PreviewKind::Pdf);
    }
}

use gtk::prelude::*;

use crate::host::linux::common::preview::paint;
use crate::preview::media_view::{MediaView, ZoomMode};
use crate::preview::view::{
    clamp_scroll, lazy_range, next_page, offset_for_page, page_at_center, pdf_automatic_zoom,
    pdf_zoom_for_percent, prev_page, snap_layout_px, stack_fit_scale, zoom_about, zoom_request,
    MediaLayout, LAZY_PAGE_RADIUS, PAGE_GAP,
};

impl MediaView {
    /// One page, no pixels, until the open measure answers.
    pub(crate) fn show_pdf(&self, bytes: &[u8]) -> bool {
        let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
        if byte_len > media::PDF_BYTES_MAX {
            self.clear();
            return false;
        }
        self.chrome.set_visible(true);
        self.gen.set(self.gen.get().wrapping_add(1));
        self.reset_pdf_sharp();
        self.bytes.replace(Some(Arc::<[u8]>::from(bytes)));
        self.kind.set(Some(PreviewKind::Pdf));
        self.page.set(0);
        self.pages.set(1);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(1.0);
        self.zoom_mode.set(ZoomMode::Automatic);
        self.pdf.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.stack.set_visible_child_name("image");
        self.canvas.set_texture(None);
        self.clear_pages();
        self.sync_pdf_canvas_content();
        self.queue_measure_all();
        self.install_zoom_menu();
        self.sync_chrome();
        true
    }
    pub(crate) fn queue_neighbors(&self) {
        if self.pinching.get() || self.idle_queued.get() || !self.is_pdf_stack() {
            return;
        }
        self.idle_queued.set(true);
        let gen = self.gen.get();
        let current = self.page.get();
        let count = self.pages.get();
        let (lo, hi) = lazy_range(current, count, LAZY_PAGE_RADIUS);
        let view = self.clone();
        glib::idle_add_local(move || {
            view.idle_queued.set(false);
            if view.gen.get() != gen {
                return glib::ControlFlow::Break;
            }
            for i in lo..hi {
                if i == current {
                    continue;
                }
                let _ = view.raster_page(i);
            }
            view.drop_far_pages(lo, hi);
            view.apply_page_sizes();
            glib::ControlFlow::Break
        });
    }
    pub(crate) fn drop_far_pages(&self, lo: u32, hi: u32) {
        let pictures = self.pictures.borrow();
        let mut textures = self.textures.borrow_mut();
        let mut dropped = Vec::new();
        for (i, slot) in textures.iter_mut().enumerate() {
            let idx = i as u32;
            if (idx < lo || idx >= hi) && slot.take().is_some() {
                if let Some(picture) = pictures.get(i) {
                    paint::clear_media_picture(picture);
                }
                dropped.push(i);
            }
        }
        drop(textures);
        drop(pictures);
        for i in dropped {
            if let Some(tile) = self.tiles.borrow().get(i).cloned() {
                paint::clear_media_picture(&tile);
                tile.set_visible(false);
            }
        }
        self.drop_far_sharp(lo, hi);
    }
    pub(crate) fn is_pdf_stack(&self) -> bool {
        self.kind.get() == Some(PreviewKind::Pdf) && self.pages.get() > 1
    }
    pub(crate) fn turn_page(&self, forward: bool) {
        if !self.is_pdf_stack() {
            return;
        }
        let count = self.pages.get();
        let index = self.page.get();
        let next = if forward {
            next_page(index, count)
        } else {
            prev_page(index)
        };
        if next == index {
            return;
        }
        self.page.set(next);
        let _ = self.raster_page(next);
        self.scroll_to_page(next);
        self.queue_neighbors();
        self.sync_chrome();
    }
    pub(crate) fn scroll_to_page(&self, index: u32) {
        let z = self.displayed_scale();
        let heights = self.page_heights();
        let y = offset_for_page(index, &heights, PAGE_GAP * z);
        // A later flush would otherwise restore the place from before this jump.
        if let Some((x, _)) = self.pending_scroll.take() {
            self.pending_scroll.set(Some((x, y)));
        }
        self.scroll.vadjustment().set_value(y);
    }
    pub(crate) fn page_heights(&self) -> Vec<f64> {
        let z = self.displayed_scale();
        let n = self.pictures.borrow().len();
        let mut out = Vec::with_capacity(n);
        let fallback = self.first_tex_size().map(|(_, th)| th * z).unwrap_or(1.0);
        for i in 0..n {
            let h = self
                .tex_size_at(i)
                .map(|(_, th)| th * z)
                .unwrap_or(fallback);
            out.push(h.max(1.0));
        }
        out
    }
    pub(crate) fn on_scroll(&self) {
        if !self.is_pdf_stack() || self.syncing.get() {
            return;
        }
        let y = self.scroll.vadjustment().value();
        if let Some((x, _)) = self.pending_scroll.get() {
            self.pending_scroll.set(Some((x, y)));
        }
        let heights = self.page_heights();
        let adj = self.scroll.vadjustment();
        let z = self.displayed_scale();
        let next = page_at_center(adj.value(), adj.page_size(), &heights, PAGE_GAP * z);
        if next != self.page.get() {
            self.page.set(next);
            let _ = self.raster_page(next);
            self.queue_neighbors();
            self.sync_chrome();
        }
        self.schedule_pdf_sharp();
    }
    pub(crate) fn apply_pdf_layout(
        &self,
        reset_scroll: bool,
        focus: Option<(f64, f64)>,
        old_scale: f64,
    ) {
        self.syncing.set(true);
        let z = self.displayed_scale();
        let hadj = self.scroll.hadjustment();
        let vadj = self.scroll.vadjustment();
        let (vw, vh) = self.viewport();
        let (fx, fy) = focus.unwrap_or_else(|| (hadj.value() + vw * 0.5, vadj.value() + vh * 0.5));
        let view_x = fx - hadj.value();
        let view_y = fy - vadj.value();
        let old_scale = if old_scale.is_finite() && old_scale > 0.0 {
            old_scale
        } else {
            z
        };
        self.scroll
            .set_policy(gtk::PolicyType::Automatic, gtk::PolicyType::Automatic);
        self.pages_box.set_hexpand(false);
        self.pages_box.set_vexpand(false);
        self.pages_box.set_halign(gtk::Align::Center);
        self.apply_page_sizes();
        let (cw, ch) = self.content_size(z);
        let cw = snap_layout_px(cw);
        let ch = snap_layout_px(ch);
        let upper_x = cw.max(vw);
        let upper_y = ch.max(vh);
        if reset_scroll {
            let y = offset_for_page(self.page.get(), &self.page_heights(), PAGE_GAP * z);
            let x = clamp_scroll((upper_x - vw) * 0.5, upper_x, vw);
            hadj.configure(x, 0.0, upper_x, vw * 0.1, vw * 0.9, vw);
            vadj.configure(
                clamp_scroll(y, upper_y, vh),
                0.0,
                upper_y,
                vh * 0.1,
                vh * 0.9,
                vh,
            );
            self.pending_scroll.set(None);
        } else {
            let x = zoom_about(hadj.value(), view_x, old_scale, z);
            let y = zoom_about(vadj.value(), view_y, old_scale, z);
            hadj.configure(
                clamp_scroll(x, upper_x, vw),
                0.0,
                upper_x,
                vw * 0.1,
                vw * 0.9,
                vw,
            );
            vadj.configure(
                clamp_scroll(y, upper_y, vh),
                0.0,
                upper_y,
                vh * 0.1,
                vh * 0.9,
                vh,
            );
            self.pending_scroll.set(Some((
                clamp_scroll(x, upper_x, vw),
                clamp_scroll(y, upper_y, vh),
            )));
        }
        self.sync_chrome();
        self.syncing.set(false);
        self.schedule_pdf_sharp();
        // The adjustment notify during this configure is ignored while syncing.
        // Flush on the next idle so a sharp texture does not have to resize the
        // page before the place is kept.
        if self.pending_scroll.get().is_some() {
            let view = self.clone();
            glib::idle_add_local_once(move || {
                view.flush_pending_scroll();
            });
        }
    }
    pub(crate) fn apply_page_sizes(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf)
            && self.pdf_mode_tracks_viewport()
            && !self.viewport_width_ready()
        {
            return;
        }
        let z = self.displayed_scale();
        self.pages_box
            .set_spacing((PAGE_GAP * z).round().max(0.0) as i32);
        let pictures = self.pictures.borrow();
        let n = pictures.len();
        for i in 0..n {
            let Some(picture) = pictures.get(i) else {
                continue;
            };
            let Some((tw, th)) = self.tex_size_at(i).or_else(|| self.first_tex_size()) else {
                continue;
            };
            let (w, h) = zoom_request(tw, th, z);
            // A sharp texture is larger than the fitted page. Without
            // shrinking, that texture becomes the minimum and the page grows.
            picture.set_can_shrink(true);
            picture.set_content_fit(gtk::ContentFit::Fill);
            picture.set_hexpand(false);
            picture.set_vexpand(false);
            picture.set_halign(gtk::Align::Center);
            picture.set_valign(gtk::Align::Start);
            picture.set_size_request(w, h);
        }
        let (cw, ch) = self.content_size(z);
        let cw = snap_layout_px(cw);
        let ch = snap_layout_px(ch);
        self.pages_box
            .set_size_request(cw.ceil().max(1.0) as i32, ch.ceil().max(1.0) as i32);
    }
    /// Fit Width scale: view width / page width. May exceed actual size.
    pub(crate) fn pdf_width_scale(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, _) = self.viewport();
        stack_fit_scale(tw, vw)
    }
    pub(crate) fn page_points(&self) -> (f64, f64) {
        let pt = self.pdf.page_pt.get();
        if pt.0 > 0.0 && pt.1 > 0.0 && pt.0.is_finite() && pt.1.is_finite() {
            return pt;
        }
        self.first_tex_size()
            .map(|(tw, th)| (tw * 72.0 / 96.0, th * 72.0 / 96.0))
            .unwrap_or((72.0, 72.0))
    }
    /// Zoom that shows the page at actual size.
    pub(crate) fn pdf_actual_zoom(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (pt_w, _) = self.page_points();
        pdf_zoom_for_percent(tw, pt_w, self.display_scale(), 100.0)
    }
    /// Automatic zoom from the widest page, so a landscape page fits with the rest.
    pub(crate) fn automatic_pdf_scale(&self) -> f64 {
        if !self.viewport_width_ready() {
            return self.zoom.get();
        }
        let (vw, vh) = self.viewport();
        let scale = self.display_scale();
        let n = self.pages.get().max(1) as usize;
        let mut choice: Option<(f64, f64, f64, f64)> = None;
        for i in 0..n {
            let Some((tw, th)) = self.tex_size_at(i) else {
                continue;
            };
            let Some((pt_w, pt_h)) = self.stored_points(i) else {
                continue;
            };
            let take = match choice {
                None => true,
                Some((width, _, _, _)) => tw > width,
            };
            if take {
                choice = Some((tw, th, pt_w, pt_h));
            }
        }
        if let Some((tw, th, pt_w, pt_h)) = choice {
            return pdf_automatic_zoom(tw, th, pt_w, pt_h, vw, vh, scale, self.pdf.auto.get());
        }
        let Some((tw, th)) = self.first_tex_size() else {
            return 1.0;
        };
        let (pt_w, pt_h) = self.page_points();
        pdf_automatic_zoom(tw, th, pt_w, pt_h, vw, vh, scale, self.pdf.auto.get())
    }
    /// Store the PDF settings choice. An open PDF in Automatic refits now.
    pub(crate) fn set_pdf_automatic_choice(&self, choice: PdfAutomaticChoice) {
        self.pdf.auto.set(choice);
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return;
        }
        if self.zoom_mode.get() != ZoomMode::Automatic {
            return;
        }
        if !self.viewport_width_ready() {
            return;
        }
        self.reapply_pdf_zoom(false);
    }
    pub(crate) fn stored_points(&self, index: usize) -> Option<(f64, f64)> {
        if let Some(pt) = self.pdf.page_pts.borrow().get(index).copied().flatten() {
            return Some(pt);
        }
        if index == 0 {
            let pt = self.pdf.page_pt.get();
            if pt.0 > 0.0 && pt.1 > 0.0 && pt.0.is_finite() && pt.1.is_finite() {
                return Some(pt);
            }
        }
        None
    }
    pub(crate) fn pdf_mode_tracks_viewport(&self) -> bool {
        matches!(
            self.zoom_mode.get(),
            ZoomMode::Automatic | ZoomMode::FitWidth | ZoomMode::FitPage
        )
    }
    pub(crate) fn scale_for_pdf_mode(&self) -> f64 {
        match self.zoom_mode.get() {
            ZoomMode::Automatic => self.automatic_pdf_scale(),
            ZoomMode::FitWidth => self.pdf_width_scale(),
            ZoomMode::FitPage => self.page_contain_scale(),
            ZoomMode::Scale => self.zoom.get(),
        }
    }
    pub(crate) fn apply_open_pdf(&self) {
        if self.zoom_mode.get() != ZoomMode::Automatic {
            self.reapply_pdf_zoom(false);
            return;
        }
        // Width 1 is the unallocated viewport. Automatic there shows 1%.
        if !self.viewport_width_ready() {
            self.queue_chrome_sync();
            return;
        }
        let z = self.automatic_pdf_scale();
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        if self.is_pdf_stack() {
            self.apply_pdf_layout(true, None, z);
        } else {
            self.canvas.set_view(MediaLayout::Zoom, z, 0.0, 0.0);
            self.set_canvas_cursor(false);
            self.sync_chrome();
        }
        self.schedule_pdf_sharp();
    }
    pub(crate) fn on_pdf_viewport(&self) {
        if !self.is_pdf_stack() || self.syncing.get() {
            return;
        }
        if self.pdf_mode_tracks_viewport() {
            if !self.viewport_width_ready() {
                return;
            }
            self.reapply_pdf_zoom(false);
            // set_size_request ran inside this page-size notify, so GTK does
            // not schedule another pass. One idle resize applies the new width.
            let boxed = self.pages_box.clone();
            glib::idle_add_local_once(move || boxed.queue_resize());
            return;
        }
        if self.layout.get() == MediaLayout::Zoom {
            self.sync_chrome();
            return;
        }
        let scale = self.displayed_scale();
        self.apply_pdf_layout(false, None, scale);
    }
    pub(crate) fn reapply_pdf_zoom(&self, force_reset: bool) {
        let old = self.displayed_scale();
        let z = self.scale_for_pdf_mode();
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        if self.is_pdf_stack() {
            let at_top = self.scroll.vadjustment().value().abs() < 1.0;
            let reset = force_reset || (self.zoom_mode.get() == ZoomMode::Automatic && at_top);
            self.apply_pdf_layout(reset, None, old);
        } else {
            self.refresh_view(force_reset, None, old);
        }
    }
    pub(crate) fn apply_automatic(&self) {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            self.sync_chrome();
            return;
        }
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::Automatic);
        let z = self.automatic_pdf_scale();
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        self.refresh_view(true, None, old);
    }
    /// Fit Width for a PDF: view width / page width. May exceed actual size.
    /// A double-click and the Fit Width menu item both use this.
    pub(crate) fn apply_pdf_page_width(&self) {
        if self.kind.get() != Some(PreviewKind::Pdf) || self.first_tex_size().is_none() {
            return;
        }
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::FitWidth);
        let z = self.pdf_width_scale();
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        if self.is_pdf_stack() {
            self.apply_pdf_layout(false, None, old);
        } else {
            self.refresh_view(true, None, old);
        }
    }
    pub(crate) fn note_pdf_zoom_idle(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.schedule_pdf_sharp();
        }
    }
    pub(crate) fn sync_pdf_canvas_content(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) && !self.is_pdf_stack() {
            if let Some((w, h)) = self.tex_size_at(0) {
                self.canvas.set_content_px(w, h);
                return;
            }
        }
        self.canvas.set_content_px(0.0, 0.0);
    }
}
