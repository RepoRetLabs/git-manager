//! Sharp PDF pages. One job draws one page on the preview job runner.
//! The key is this document. The generation is the zoom generation.
//! Measure and link reads use another key, so a zoom does not cancel them.
//! Switching files drops both.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use super::{PDF_READ_FAIL_CAP, PDF_SHARP_CACHE_MAX, PDF_SHARP_WAIT};
use crate::host::linux::common::preview::paint;
use crate::host::linux::common::preview::pdf_texture;
use crate::preview::media::PreviewKind;
use crate::preview::media_view::MediaView;
use crate::preview::pdf;
use crate::preview::pdf_links::{self, PageLinks};
use crate::preview::view::{
    image_dest_rect, offset_for_page, pdf_px_per_pt, pdf_render_step, pdf_sharp_pages,
    tile_covers_view, tile_rect, PAGE_GAP, PDF_TILE_GRID, PDF_TILE_MARGIN,
};

pub(crate) struct SharpSlot {
    texture: gdk::Texture,
    bytes: usize,
    used: u64,
}

/// Origin and size of one sharp tile, in full-resolution page pixels.
pub(crate) type PdfTile = (i32, i32, u16, u16);

pub(crate) struct PdfJob {
    pub(crate) gen: u32,
    pub(crate) page: u32,
    pub(crate) step: i32,
    pub(crate) px_per_pt: f64,
    pub(crate) tile: Option<PdfTile>,
    pub(crate) bytes: Arc<[u8]>,
    /// Read the page count and every page size. No second parse.
    pub(crate) measure_all: bool,
    /// Read one page size only. No pixels.
    pub(crate) measure: bool,
    /// Parse link rectangles only. No pixels.
    pub(crate) links: bool,
}

pub(crate) struct PdfDone {
    pub(crate) gen: u32,
    pub(crate) page: u32,
    pub(crate) step: i32,
    pub(crate) tile: Option<PdfTile>,
    pub(crate) raster: Option<pdf::PageRaster>,
    /// The open job's page count and sizes. Empty for every other job.
    pub(crate) measure_all: bool,
    pub(crate) measured: Option<pdf::OpenMeasure>,
    pub(crate) measure: bool,
    pub(crate) links: bool,
    pub(crate) points: Option<(f64, f64)>,
    pub(crate) link_page: Option<PageLinks>,
}

/// What one sharp pass should draw. Missing page size waits for a measure.
pub(crate) enum SharpRegion {
    Wait,
    Page,
    Tile(PdfTile),
}

pub(crate) fn map_page_view(
    local_x: f64,
    local_y: f64,
    local_w: f64,
    local_h: f64,
    layout_w: f64,
    layout_h: f64,
    full: (f64, f64),
) -> (f64, f64, f64, f64) {
    let sx = if layout_w > 0.0 {
        full.0 / layout_w
    } else {
        1.0
    };
    let sy = if layout_h > 0.0 {
        full.1 / layout_h
    } else {
        1.0
    };
    (
        local_x.max(0.0) * sx,
        local_y.max(0.0) * sy,
        local_w.max(1.0) * sx,
        local_h.max(1.0) * sy,
    )
}
pub(crate) fn content_tile_rect(
    tile: PdfTile,
    full: (f64, f64),
    content: (f64, f64),
) -> (f64, f64, f64, f64) {
    let sx = if full.0 > 0.0 {
        content.0 / full.0
    } else {
        1.0
    };
    let sy = if full.1 > 0.0 {
        content.1 / full.1
    } else {
        1.0
    };
    (
        f64::from(tile.0) * sx,
        f64::from(tile.1) * sy,
        f64::from(tile.2) * sx,
        f64::from(tile.3) * sy,
    )
}
pub(crate) fn pdf_sharp_worker(
    job: PdfJob,
    cancel: &AtomicBool,
    gate: Option<&Arc<AtomicBool>>,
) -> PdfDone {
    if job.measure_all {
        let (measured, raster) = match pdf::measure_pages(&job.bytes) {
            Some((measured, raster)) => (Some(measured), raster),
            None => (None, None),
        };
        return PdfDone {
            gen: job.gen,
            page: 0,
            step: 0,
            tile: None,
            raster,
            measure_all: true,
            measured,
            measure: false,
            links: false,
            points: None,
            link_page: None,
        };
    }
    if job.measure {
        let points = pdf::page_point_size(&job.bytes, job.page);
        return PdfDone {
            gen: job.gen,
            page: job.page,
            step: job.step,
            tile: None,
            raster: None,
            measure_all: false,
            measured: None,
            measure: true,
            links: false,
            points,
            link_page: None,
        };
    }
    if job.links {
        let link_page = pdf_links::read_link_page(&job.bytes, job.page);
        return PdfDone {
            gen: job.gen,
            page: job.page,
            step: job.step,
            tile: None,
            raster: None,
            measure_all: false,
            measured: None,
            measure: false,
            links: true,
            points: None,
            link_page,
        };
    }
    if !raster_allowed(cancel, gate) {
        return PdfDone {
            gen: job.gen,
            page: job.page,
            step: job.step,
            tile: job.tile,
            raster: None,
            measure_all: false,
            measured: None,
            measure: false,
            links: false,
            points: None,
            link_page: None,
        };
    }
    let raster = match job.tile {
        Some((x, y, w, h)) => pdf::page_region_at(
            &job.bytes,
            job.page,
            job.px_per_pt,
            (f64::from(x), f64::from(y)),
            (w, h),
        ),
        None => pdf::page_texture_at(&job.bytes, job.page, job.px_per_pt),
    };
    let raster = if cancel.load(Ordering::SeqCst) {
        None
    } else {
        raster
    };
    PdfDone {
        gen: job.gen,
        page: job.page,
        step: job.step,
        tile: job.tile,
        raster,
        measure_all: false,
        measured: None,
        measure: false,
        links: false,
        points: None,
        link_page: None,
    }
}

/// A sharp draw waits while `gate` is set. Cancel leaves without drawing.
fn raster_allowed(cancel: &AtomicBool, gate: Option<&Arc<AtomicBool>>) -> bool {
    if let Some(gate) = gate {
        while gate.load(Ordering::SeqCst) {
            if cancel.load(Ordering::SeqCst) {
                return false;
            }
            std::thread::sleep(Duration::from_millis(2));
        }
    }
    !cancel.load(Ordering::SeqCst)
}

impl MediaView {
    pub(crate) fn set_shown_step(&self, index: u32, step: Option<i32>) {
        let i = index as usize;
        let mut steps = self.pdf.shown_step.borrow_mut();
        if steps.len() <= i {
            steps.resize(i + 1, None);
        }
        steps[i] = step;
    }
    pub(crate) fn shown_step_is(&self, index: u32, step: i32) -> bool {
        self.pdf
            .shown_step
            .borrow()
            .get(index as usize)
            .copied()
            .flatten()
            == Some(step)
    }
    pub(crate) fn reset_pdf_sharp(&self) {
        self.cancel_pdf_sharp();
        self.clear_pdf_jobs();
        let zoom_gen = self.pdf.zoom_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.pdf
            .runner
            .advance(self.pdf.sharp_key.as_str(), zoom_gen);
        self.pdf.sharp_cache.borrow_mut().clear();
        self.pdf.sharp_bytes.set(0);
        self.pdf.sharp_clock.set(0);
        self.pdf.shown_step.borrow_mut().clear();
        self.pdf.shown_tile.borrow_mut().clear();
        self.pdf.page_layout.borrow_mut().clear();
        self.pdf.page_pts.borrow_mut().clear();
        self.pdf.measure.borrow_mut().clear();
        self.pdf.measure_failed.borrow_mut().clear();
        self.pdf.open_measure.set(false);
        self.pdf.open_fails.set(0);
        self.pdf.link_jobs.borrow_mut().clear();
        self.pdf.link_failed.borrow_mut().clear();
        self.canvas.set_content_px(0.0, 0.0);
        self.canvas.clear_tile();
    }
    pub(crate) fn cancel_pdf_sharp(&self) {
        if let Some(id) = self.pdf.sharp_timer.borrow_mut().take() {
            id.remove();
        }
    }
    pub(crate) fn schedule_pdf_sharp(&self) {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return;
        }
        self.cancel_pdf_sharp();
        if self.pinching.get() {
            return;
        }
        self.drop_stale_tiles();
        let view = self.clone();
        let id = glib::timeout_add_local_once(PDF_SHARP_WAIT, move || {
            view.pdf.sharp_timer.borrow_mut().take();
            view.sharpen_visible();
        });
        *self.pdf.sharp_timer.borrow_mut() = Some(id);
    }
    pub(crate) fn sharpen_visible(&self) {
        if self.kind.get() != Some(PreviewKind::Pdf) || self.pinching.get() {
            return;
        }
        let scale = self.display_scale();
        let zoom = self.displayed_scale();
        let step = pdf_render_step(zoom, scale);
        let px = pdf_px_per_pt(zoom, scale);
        let pages = self.sharp_page_order();
        self.pdf.zoom_gen.fetch_add(1, Ordering::AcqRel);
        self.enqueue_sharp(&pages, step, px);
    }
    pub(crate) fn sharp_page_order(&self) -> Vec<u32> {
        if !self.is_pdf_stack() {
            return vec![0];
        }
        let heights = self.page_heights();
        let adj = self.scroll.vadjustment();
        let gap = PAGE_GAP * self.displayed_scale();
        pdf_sharp_pages(adj.value(), adj.page_size(), &heights, gap)
    }
    pub(crate) fn enqueue_sharp(&self, pages: &[u32], step: i32, px: f64) {
        let owned = {
            let borrowed = self.bytes.borrow();
            let Some(bytes) = borrowed.as_ref() else {
                return;
            };
            Arc::clone(bytes)
        };
        let generation = self.pdf.zoom_gen.load(Ordering::Acquire);
        self.clear_sharp_jobs();
        self.pdf.sharp_step.set(Some(step));
        self.pdf
            .runner
            .advance(self.pdf.sharp_key.as_str(), generation);
        let gen = self.gen.get();
        let count = self.pages.get();
        for page in pages {
            if *page >= count && count > 0 {
                continue;
            }
            let tile = match self.sharp_region(*page, px) {
                SharpRegion::Wait => continue,
                SharpRegion::Page => None,
                SharpRegion::Tile(rect) => Some(rect),
            };
            if self.sharp_covers(*page, step, tile, px) {
                continue;
            }
            if let Some(texture) = self.take_cached_sharp(*page, step, tile) {
                self.show_sharp(*page, step, tile, &texture, px);
                continue;
            }
            let job = PdfJob {
                gen,
                page: *page,
                step,
                px_per_pt: px,
                tile,
                bytes: Arc::clone(&owned),
                measure_all: false,
                measure: false,
                links: false,
            };
            if self.submit_pdf(true, generation, job) {
                #[cfg(test)]
                self.pdf
                    .inflight
                    .set(self.pdf.inflight.get().saturating_add(1));
                #[cfg(test)]
                self.pdf
                    .jobs_sent
                    .set(self.pdf.jobs_sent.get().saturating_add(1));
            }
        }
    }
    pub(crate) fn drop_stale_tiles(&self) {
        let step = pdf_render_step(self.displayed_scale(), self.display_scale());
        let stale: Vec<u32> = {
            let tiles = self.pdf.shown_tile.borrow();
            tiles
                .iter()
                .enumerate()
                .filter_map(|(i, tile)| {
                    if tile.is_some() && !self.shown_step_is(i as u32, step) {
                        Some(i as u32)
                    } else {
                        None
                    }
                })
                .collect()
        };
        let stale_inflight =
            !self.pdf.sharp_jobs.borrow().is_empty() && self.pdf.sharp_step.get() != Some(step);
        if stale.is_empty() && !stale_inflight {
            return;
        }
        self.clear_sharp_jobs();
        let zoom_gen = self.pdf.zoom_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.pdf
            .runner
            .advance(self.pdf.sharp_key.as_str(), zoom_gen);
        for page in stale {
            self.clear_page_tile(page);
        }
    }
    pub(crate) fn sharp_region(&self, page: u32, px: f64) -> SharpRegion {
        let Some((width_pt, height_pt)) = self.points_for(page) else {
            return SharpRegion::Wait;
        };
        if !pdf::pdf_needs_tile(width_pt, height_pt, px) {
            return SharpRegion::Page;
        }
        let full = (width_pt * px, height_pt * px);
        let Some(view) = self.page_view_rect(page, full) else {
            return SharpRegion::Page;
        };
        SharpRegion::Tile(tile_rect(view, full, PDF_TILE_GRID, PDF_TILE_MARGIN))
    }
    pub(crate) fn sharp_covers(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
        px: f64,
    ) -> bool {
        if !self.shown_step_is(page, step) {
            return false;
        }
        match (tile, self.shown_tile_at(page)) {
            (None, None) => true,
            (Some(wanted), Some(shown)) => {
                if wanted == shown {
                    return true;
                }
                let Some((width_pt, height_pt)) = self.points_for(page) else {
                    return false;
                };
                let full = (width_pt * px, height_pt * px);
                self.page_view_rect(page, full)
                    .is_some_and(|view| tile_covers_view(view, shown))
            }
            _ => false,
        }
    }
    pub(crate) fn page_view_rect(
        &self,
        page: u32,
        full: (f64, f64),
    ) -> Option<(f64, f64, f64, f64)> {
        if !self.is_pdf_stack() {
            return self.canvas_view_rect(full);
        }
        let heights = self.page_heights();
        let page_h = *heights.get(page as usize)?;
        let z = self.displayed_scale();
        let gap = PAGE_GAP * z;
        let page_top = offset_for_page(page, &heights, gap);
        let layout_w = self
            .tex_size_at(page as usize)
            .or_else(|| self.first_tex_size())
            .map(|(w, _)| w * z)
            .filter(|w| *w > 0.0)?;
        let hadj = self.scroll.hadjustment();
        let vadj = self.scroll.vadjustment();
        let vx = hadj.value();
        let vy = vadj.value();
        let vw = hadj.page_size().max(1.0);
        let vh = vadj.page_size().max(1.0);
        let local_x = vx.clamp(0.0, (layout_w - 1.0).max(0.0));
        let vis_w = vw.min(layout_w);
        let vis_h = vh.min(page_h).max(1.0);
        let (local_y, local_h) = if vy + vh <= page_top {
            (0.0, vis_h)
        } else if vy >= page_top + page_h {
            ((page_h - vis_h).max(0.0), vis_h)
        } else {
            let y0 = vy.max(page_top);
            let y1 = (vy + vh).min(page_top + page_h);
            (y0 - page_top, (y1 - y0).max(1.0))
        };
        Some(map_page_view(
            local_x,
            local_y,
            vis_w.min((layout_w - local_x).max(1.0)),
            local_h,
            layout_w,
            page_h,
            full,
        ))
    }
    pub(crate) fn canvas_view_rect(&self, full: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
        let (cw, ch) = self.tex_size_at(0)?;
        let (vw, vh) = self.canvas.viewport();
        let (pan_x, pan_y) = self.canvas.pan();
        let (dx, dy, dw, dh) = image_dest_rect(
            cw,
            ch,
            vw,
            vh,
            self.layout.get(),
            self.displayed_scale(),
            pan_x,
            pan_y,
        );
        if dw <= 0.0 || dh <= 0.0 {
            return None;
        }
        let ix0 = dx.max(0.0);
        let iy0 = dy.max(0.0);
        let ix1 = (dx + dw).min(vw);
        let iy1 = (dy + dh).min(vh);
        if ix1 <= ix0 || iy1 <= iy0 {
            return Some((0.0, 0.0, full.0.max(1.0), full.1.max(1.0)));
        }
        let lx = (ix0 - dx) / dw * cw;
        let ly = (iy0 - dy) / dh * ch;
        let lw = (ix1 - ix0) / dw * cw;
        let lh = (iy1 - iy0) / dh * ch;
        Some(map_page_view(lx, ly, lw, lh, cw, ch, full))
    }
    pub(crate) fn show_sharp(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
        texture: &gdk::Texture,
        px: f64,
    ) {
        if let Some(rect) = tile {
            self.place_tile(page, texture, rect, px);
            self.set_shown_tile(page, Some(rect));
        } else {
            self.clear_page_tile(page);
            self.swap_sharp_texture(page, texture);
        }
        self.set_shown_step(page, Some(step));
    }
    pub(crate) fn place_tile(&self, page: u32, texture: &gdk::Texture, tile: PdfTile, px: f64) {
        if self.is_pdf_stack() {
            self.place_stack_tile(page, texture, tile, px);
        } else if page == 0 {
            self.place_canvas_tile(texture, tile, px);
        }
    }
    pub(crate) fn place_canvas_tile(&self, texture: &gdk::Texture, tile: PdfTile, px: f64) {
        let (cw, ch) = self.tex_size_at(0).unwrap_or((1.0, 1.0));
        let (full_w, full_h) = self.page_full_px(0, px).unwrap_or((cw, ch));
        let rect = content_tile_rect(tile, (full_w, full_h), (cw, ch));
        self.canvas.set_tile(Some(texture.clone()), rect);
    }
    pub(crate) fn place_stack_tile(
        &self,
        page: u32,
        texture: &gdk::Texture,
        tile: PdfTile,
        px: f64,
    ) {
        let tile_pic = self.tiles.borrow().get(page as usize).cloned();
        let page_pic = self.pictures.borrow().get(page as usize).cloned();
        let Some(tile_pic) = tile_pic else {
            return;
        };
        let Some(page_pic) = page_pic else {
            return;
        };
        let (pw, ph) = page_pic.size_request();
        let (pw, ph) = if pw > 0 && ph > 0 {
            (f64::from(pw), f64::from(ph))
        } else {
            self.tex_size_at(page as usize)
                .map(|(w, h)| {
                    let z = self.displayed_scale();
                    (w * z, h * z)
                })
                .unwrap_or((1.0, 1.0))
        };
        let (full_w, full_h) = self.page_full_px(page, px).unwrap_or((pw, ph));
        let (x, y, w, h) = content_tile_rect(tile, (full_w, full_h), (pw, ph));
        tile_pic.set_margin_start(x.round().max(0.0) as i32);
        tile_pic.set_margin_top(y.round().max(0.0) as i32);
        tile_pic.set_size_request(w.round().max(1.0) as i32, h.round().max(1.0) as i32);
        paint::set_media_texture(&tile_pic, texture);
        tile_pic.set_visible(true);
    }
    pub(crate) fn page_full_px(&self, page: u32, px: f64) -> Option<(f64, f64)> {
        let (width_pt, height_pt) = self.points_for(page)?;
        let w = width_pt * px;
        let h = height_pt * px;
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            Some((w, h))
        } else {
            None
        }
    }
    pub(crate) fn clear_page_tile(&self, page: u32) {
        if let Some(pic) = self.tiles.borrow().get(page as usize).cloned() {
            paint::clear_media_picture(&pic);
            pic.set_visible(false);
        }
        if page == 0 {
            self.canvas.clear_tile();
        }
        self.set_shown_tile(page, None);
    }
    pub(crate) fn set_shown_tile(&self, index: u32, tile: Option<PdfTile>) {
        let i = index as usize;
        let mut tiles = self.pdf.shown_tile.borrow_mut();
        if tiles.len() <= i {
            tiles.resize(i + 1, None);
        }
        tiles[i] = tile;
    }
    pub(crate) fn shown_tile_at(&self, index: u32) -> Option<PdfTile> {
        self.pdf
            .shown_tile
            .borrow()
            .get(index as usize)
            .copied()
            .flatten()
    }
    fn clear_pdf_jobs(&self) {
        self.clear_sharp_jobs();
        self.clear_read_jobs();
    }
    fn clear_sharp_jobs(&self) {
        self.pdf.sharp_step.set(None);
        let jobs = {
            let mut slot = self.pdf.sharp_jobs.borrow_mut();
            std::mem::take(&mut *slot)
        };
        drop(jobs);
    }
    fn clear_read_jobs(&self) {
        let jobs = {
            let mut slot = self.pdf.read_jobs.borrow_mut();
            std::mem::take(&mut *slot)
        };
        drop(jobs);
    }
    fn note_sharp_delivery(&self, generation: u64) {
        #[cfg(test)]
        self.pdf.delivered.borrow_mut().push(generation);
        #[cfg(not(test))]
        let _ = generation;
    }
    /// Start one PDF job. A draw uses the zoom generation. A read uses the file generation.
    pub(crate) fn submit_pdf(&self, sharp: bool, generation: u64, job: PdfJob) -> bool {
        let cancel = Arc::new(AtomicBool::new(false));
        let watch = Arc::clone(&cancel);
        #[cfg(test)]
        let gate = if sharp {
            self.pdf.gate.borrow().clone()
        } else {
            None
        };
        #[cfg(not(test))]
        let gate: Option<Arc<AtomicBool>> = None;
        self.spawn_pdf(sharp, generation, cancel, move || {
            pdf_sharp_worker(job, &watch, gate.as_ref())
        })
    }
    fn spawn_pdf(
        &self,
        sharp: bool,
        generation: u64,
        cancel: Arc<AtomicBool>,
        work: impl FnOnce() -> PdfDone + Send + 'static,
    ) -> bool {
        let key = if sharp {
            self.pdf.sharp_key.clone()
        } else {
            self.pdf.read_key.clone()
        };
        let done_view = self.downgrade();
        let settle_view = self.downgrade();
        let handle = self.pdf.runner.spawn_at(
            key.as_str(),
            generation,
            cancel,
            Some("pdf-sharp"),
            work,
            move |done| {
                let Some(done) = done else {
                    return;
                };
                let Some(view) = done_view.upgrade() else {
                    return;
                };
                if sharp {
                    view.note_sharp_delivery(generation);
                }
                view.accept_sharp(done);
            },
            move || {
                #[cfg(test)]
                {
                    let Some(view) = settle_view.upgrade() else {
                        return;
                    };
                    let left = view.pdf.inflight.get().saturating_sub(1);
                    view.pdf.inflight.set(left);
                }
                #[cfg(not(test))]
                {
                    let _ = &settle_view;
                }
            },
        );
        let Some(handle) = handle else {
            return false;
        };
        if sharp {
            self.pdf.sharp_jobs.borrow_mut().push(handle);
        } else {
            self.pdf.read_jobs.borrow_mut().push(handle);
        }
        true
    }
    #[cfg(test)]
    pub(crate) fn park_pdf_sharp(&self) {
        let gate = Arc::new(AtomicBool::new(true));
        *self.pdf.gate.borrow_mut() = Some(gate);
    }
    #[cfg(test)]
    pub(crate) fn release_pdf_sharp(&self) {
        let gate = self.pdf.gate.borrow().clone();
        if let Some(gate) = gate {
            gate.store(false, Ordering::SeqCst);
        }
    }
    /// Hand a finished draw to the runner. A stale generation does not start.
    #[cfg(test)]
    pub(crate) fn offer_sharp(&self, generation: u64, done: PdfDone) -> bool {
        let started = self.spawn_pdf(
            true,
            generation,
            Arc::new(AtomicBool::new(false)),
            move || done,
        );
        if started {
            self.pdf
                .inflight
                .set(self.pdf.inflight.get().saturating_add(1));
        }
        started
    }
    pub(crate) fn accept_sharp(&self, done: PdfDone) {
        if done.links {
            let page = done.page;
            self.pdf
                .link_jobs
                .borrow_mut()
                .retain(|queued| *queued != page);
            if let Some(parsed) = done.link_page {
                self.pdf.link_failed.borrow_mut().remove(&(page, done.gen));
                self.store_link_page(page, parsed);
            } else {
                let mut failed = self.pdf.link_failed.borrow_mut();
                let key = (page, done.gen);
                let count = failed.get(&key).copied().unwrap_or(0);
                failed.insert(key, count.saturating_add(1));
            }
            return;
        }
        if done.measure_all {
            self.pdf.open_measure.set(false);
            if let Some(measured) = done.measured {
                self.pdf.open_fails.set(0);
                self.apply_open_measure(measured, done.raster);
            } else {
                let fails = self.pdf.open_fails.get().saturating_add(1);
                self.pdf.open_fails.set(fails);
                if fails >= PDF_READ_FAIL_CAP {
                    self.signal_unreadable();
                } else {
                    self.queue_measure_all();
                }
            }
            return;
        }
        if done.measure {
            let page = done.page;
            self.pdf
                .measure
                .borrow_mut()
                .retain(|queued| *queued != page);
            if let Some((width_pt, height_pt)) = done.points {
                let known = self
                    .pdf
                    .page_pts
                    .borrow()
                    .get(done.page as usize)
                    .copied()
                    .flatten()
                    .is_some();
                if !known {
                    self.note_page_layout(done.page, width_pt, height_pt);
                    if self.pdf_mode_tracks_viewport() && self.viewport_width_ready() {
                        self.reapply_pdf_zoom(false);
                    } else {
                        self.schedule_pdf_sharp();
                    }
                }
            } else {
                let mut failed = self.pdf.measure_failed.borrow_mut();
                let key = (page, done.gen);
                let count = failed.get(&key).copied().unwrap_or(0);
                failed.insert(key, count.saturating_add(1));
            }
            return;
        }
        let Some(raster) = done.raster else {
            return;
        };
        if raster.width > 8192 || raster.height > 8192 {
            return;
        }
        let nbytes = raster.rgba.len();
        self.note_page_layout(done.page, raster.width_pt, raster.height_pt);
        let Some(texture) = pdf_texture::texture_from_raster(&raster) else {
            return;
        };
        self.store_sharp(done.page, done.step, done.tile, texture.clone(), nbytes);
        if done.step != pdf_render_step(self.displayed_scale(), self.display_scale()) {
            return;
        }
        let px = pdf_px_per_pt(self.displayed_scale(), self.display_scale());
        self.show_sharp(done.page, done.step, done.tile, &texture, px);
    }
    pub(crate) fn swap_sharp_texture(&self, page: u32, texture: &gdk::Texture) {
        let i = page as usize;
        if self.is_pdf_stack() {
            let pictures = self.pictures.borrow();
            if let Some(picture) = pictures.get(i) {
                let request = picture.size_request();
                paint::set_media_texture(picture, texture);
                picture.set_size_request(request.0, request.1);
            }
        } else if page == 0 {
            self.canvas.set_texture(Some(texture.clone()));
        }
        if let Some(slot) = self.textures.borrow_mut().get_mut(i) {
            *slot = Some(texture.clone());
        }
    }
    pub(crate) fn take_cached_sharp(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
    ) -> Option<gdk::Texture> {
        let mut cache = self.pdf.sharp_cache.borrow_mut();
        let slot = cache.get_mut(&(page, step, tile))?;
        let used = self.pdf.sharp_clock.get().wrapping_add(1);
        self.pdf.sharp_clock.set(used);
        slot.used = used;
        Some(slot.texture.clone())
    }
    pub(crate) fn store_sharp(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
        texture: gdk::Texture,
        nbytes: usize,
    ) {
        let mut cache = self.pdf.sharp_cache.borrow_mut();
        if tile.is_some() {
            let old_tiles: Vec<_> = cache
                .keys()
                .filter(|(cached_page, _, cached_tile)| {
                    *cached_page == page && cached_tile.is_some()
                })
                .copied()
                .collect();
            for key in old_tiles {
                if let Some(old) = cache.remove(&key) {
                    self.pdf
                        .sharp_bytes
                        .set(self.pdf.sharp_bytes.get().saturating_sub(old.bytes));
                }
            }
        } else if let Some(old) = cache.remove(&(page, step, None)) {
            self.pdf
                .sharp_bytes
                .set(self.pdf.sharp_bytes.get().saturating_sub(old.bytes));
        }
        let used = self.pdf.sharp_clock.get().wrapping_add(1);
        self.pdf.sharp_clock.set(used);
        self.pdf
            .sharp_bytes
            .set(self.pdf.sharp_bytes.get().saturating_add(nbytes));
        cache.insert(
            (page, step, tile),
            SharpSlot {
                texture,
                bytes: nbytes,
                used,
            },
        );
        while self.pdf.sharp_bytes.get() > PDF_SHARP_CACHE_MAX && !cache.is_empty() {
            let Some(oldest) = cache
                .iter()
                .min_by_key(|(_, slot)| slot.used)
                .map(|(key, _)| *key)
            else {
                break;
            };
            let Some(slot) = cache.remove(&oldest) else {
                break;
            };
            self.pdf
                .sharp_bytes
                .set(self.pdf.sharp_bytes.get().saturating_sub(slot.bytes));
        }
    }
    pub(crate) fn drop_far_sharp(&self, lo: u32, hi: u32) {
        let mut cache = self.pdf.sharp_cache.borrow_mut();
        let far: Vec<(u32, i32, Option<PdfTile>)> = cache
            .keys()
            .filter(|(page, _, _)| *page < lo || *page >= hi)
            .copied()
            .collect();
        for key in far {
            if let Some(slot) = cache.remove(&key) {
                self.pdf
                    .sharp_bytes
                    .set(self.pdf.sharp_bytes.get().saturating_sub(slot.bytes));
            }
        }
        drop(cache);
        let mut steps = self.pdf.shown_step.borrow_mut();
        for (i, step) in steps.iter_mut().enumerate() {
            let idx = i as u32;
            if idx < lo || idx >= hi {
                *step = None;
            }
        }
        drop(steps);
        let mut tiles = self.pdf.shown_tile.borrow_mut();
        for (i, tile) in tiles.iter_mut().enumerate() {
            let idx = i as u32;
            if idx < lo || idx >= hi {
                *tile = None;
            }
        }
    }
}
