//! Open measure and the read-fail cap.

use std::rc::Rc;
use std::sync::atomic::Ordering;
use std::sync::Arc;

use gtk::gdk;

use super::sharp::PdfJob;
use super::PDF_READ_FAIL_CAP;
use crate::preview::media::{self};
use crate::preview::media_view::MediaView;
use crate::preview::paint;
use crate::preview::pdf;

impl MediaView {
    /// One worker job reads the page count and every page size.
    pub(crate) fn queue_measure_all(&self) {
        if self.pdf.open_measure.get() || self.pdf.open_fails.get() >= PDF_READ_FAIL_CAP {
            return;
        }
        let owned = {
            let borrowed = self.bytes.borrow();
            let Some(bytes) = borrowed.as_ref() else {
                return;
            };
            Arc::clone(bytes)
        };
        self.ensure_pdf_bridge();
        let tx = {
            let bridge = self.pdf.bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
        let job = PdfJob {
            gen: self.gen.get(),
            zoom_gen: self.pdf.zoom_gen.load(Ordering::Acquire),
            page: 0,
            step: 0,
            px_per_pt: 0.0,
            tile: None,
            bytes: owned,
            measure_all: true,
            measure: false,
            links: false,
        };
        if tx.send(job).is_ok() {
            self.pdf.open_measure.set(true);
            self.pdf
                .inflight
                .set(self.pdf.inflight.get().saturating_add(1));
            #[cfg(test)]
            self.pdf
                .measure_sent
                .set(self.pdf.measure_sent.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }
    /// Replace the hook the editor uses when the open measure fails for the last time.
    pub(crate) fn connect_unreadable(&self, hook: impl Fn() + 'static) {
        *self.pdf.on_unreadable.borrow_mut() = Some(Rc::new(hook));
    }
    pub(crate) fn clear_unreadable(&self) {
        self.pdf.on_unreadable.borrow_mut().take();
    }
    pub(crate) fn signal_unreadable(&self) {
        let hook = self.pdf.on_unreadable.borrow().clone();
        if let Some(hook) = hook {
            hook();
        } else {
            self.clear();
        }
    }
    pub(crate) fn apply_open_measure(
        &self,
        measured: pdf::OpenMeasure,
        raster: Option<pdf::PageRaster>,
    ) {
        let count = measured.pages.max(1);
        self.pages.set(count);
        if count > 1 {
            self.stack.set_visible_child_name("pdf");
            self.canvas.set_texture(None);
            self.build_pages(count);
        } else {
            self.stack.set_visible_child_name("image");
            self.clear_pages();
        }
        for (index, size) in measured.sizes.iter().enumerate() {
            if let Some((width_pt, height_pt)) = *size {
                self.note_page_layout(index as u32, width_pt, height_pt);
            }
        }
        if let Some(texture) = raster.and_then(|raster| pdf::texture_from_raster(&raster)) {
            self.store_base_texture(0, texture);
        }
        for (index, size) in measured.sizes.iter().enumerate() {
            if size.is_none() {
                self.request_page_points(index as u32);
            }
        }
        self.sync_pdf_canvas_content();
        self.apply_open_pdf();
        self.ensure_link_page(0);
    }
    pub(crate) fn store_base_texture(&self, index: u32, texture: gdk::Texture) {
        let i = index as usize;
        if self.is_pdf_stack() {
            if let Some(picture) = self.pictures.borrow().get(i) {
                paint::set_media_texture(picture, &texture);
            }
        } else if index == 0 {
            self.canvas.set_texture(Some(texture.clone()));
        }
        let mut textures = self.textures.borrow_mut();
        if textures.len() <= i {
            textures.resize(i + 1, None);
        }
        textures[i] = Some(texture);
        drop(textures);
        self.set_shown_step(index, Some(0));
    }
    pub(crate) fn note_page_layout(&self, index: u32, width_pt: f64, height_pt: f64) {
        if self
            .pdf
            .page_pts
            .borrow()
            .get(index as usize)
            .copied()
            .flatten()
            .is_some()
        {
            return;
        }
        self.remember_points(index, width_pt, height_pt);
        let Some((w, h)) = media::pdf_page_pixel_size(width_pt, height_pt) else {
            return;
        };
        let i = index as usize;
        let mut layout = self.pdf.page_layout.borrow_mut();
        if layout.len() <= i {
            layout.resize(i + 1, None);
        }
        layout[i] = Some((f64::from(w), f64::from(h)));
    }
    pub(crate) fn remember_points(&self, index: u32, width_pt: f64, height_pt: f64) {
        if !(width_pt > 0.0 && height_pt > 0.0) || !width_pt.is_finite() || !height_pt.is_finite() {
            return;
        }
        let i = index as usize;
        let mut pts = self.pdf.page_pts.borrow_mut();
        if pts.len() <= i {
            pts.resize(i + 1, None);
        }
        pts[i] = Some((width_pt, height_pt));
        drop(pts);
        if index == 0 {
            self.pdf.page_pt.set((width_pt, height_pt));
        }
    }
    pub(crate) fn points_for(&self, page: u32) -> Option<(f64, f64)> {
        if let Some(pt) = self
            .pdf
            .page_pts
            .borrow()
            .get(page as usize)
            .copied()
            .flatten()
        {
            return Some(pt);
        }
        if page == 0 {
            let pt = self.pdf.page_pt.get();
            if pt.0 > 0.0 && pt.1 > 0.0 && pt.0.is_finite() && pt.1.is_finite() {
                self.remember_points(page, pt.0, pt.1);
                return Some(pt);
            }
        }
        self.request_page_points(page);
        None
    }
    /// Ask the sharp worker for one page size. A second ask waits until that
    /// read finishes. A read that returns no size can be asked again, up to
    /// three times for this page and this file generation.
    pub(crate) fn request_page_points(&self, page: u32) {
        if self.pdf.measure.borrow().contains(&page) {
            return;
        }
        let failed = self
            .pdf
            .measure_failed
            .borrow()
            .get(&(page, self.gen.get()))
            .copied()
            .unwrap_or(0);
        if failed >= PDF_READ_FAIL_CAP {
            return;
        }
        let owned = {
            let borrowed = self.bytes.borrow();
            let Some(bytes) = borrowed.as_ref() else {
                return;
            };
            Arc::clone(bytes)
        };
        self.ensure_pdf_bridge();
        let tx = {
            let bridge = self.pdf.bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
        let job = PdfJob {
            gen: self.gen.get(),
            zoom_gen: self.pdf.zoom_gen.load(Ordering::Acquire),
            page,
            step: 0,
            px_per_pt: 0.0,
            tile: None,
            bytes: owned,
            measure_all: false,
            measure: true,
            links: false,
        };
        if tx.send(job).is_ok() {
            self.pdf.measure.borrow_mut().push(page);
            self.pdf
                .inflight
                .set(self.pdf.inflight.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }
}
