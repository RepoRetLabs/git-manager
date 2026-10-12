//! PDF link rectangles, focus, and the review pop-up.

use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::AdwDialogExt;
use gtk::gdk;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::*;

use super::sharp::PdfJob;
use super::PDF_READ_FAIL_CAP;
use crate::preview::link_review;
use crate::preview::media::PreviewKind;
use crate::preview::media_view::MediaView;
use crate::preview::media_view::{
    drag_threshold_px, picture_box_rect, px_rect, rect_visible, widget_size,
};
use crate::preview::pdf_links::{self, LinkOutcome, LinkReview, OpenChoice, PageLinks};
use crate::preview::view::image_dest_rect;

pub(crate) struct LinkShell {
    pub(crate) popover: Option<gtk::Popover>,
    pub(crate) dialog: Option<adw::Dialog>,
    pub(crate) copy: Option<gtk::Button>,
    pub(crate) copy_label: String,
    pub(crate) original: String,
    pub(crate) review: LinkReview,
    pub(crate) timer: Option<glib::SourceId>,
    pub(crate) anchor_link: Option<(u32, usize)>,
}

pub(crate) fn hit_set(
    set: &PageLinks,
    lx: f64,
    ly: f64,
    pw: f64,
    ph: f64,
    px: f64,
    scale: f64,
) -> Option<usize> {
    let (fw, fh) = pdf_links::page_css_size(set.width_pt, set.height_pt, px, scale)?;
    if fw <= 0.0 || fh <= 0.0 {
        return None;
    }
    hit_set_at(set, lx * fw / pw, ly * fh / ph, px, scale)
}
pub(crate) fn hit_set_at(set: &PageLinks, x: f64, y: f64, px: f64, scale: f64) -> Option<usize> {
    set.links
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, link)| {
            pdf_links::hit_link(&link.geom, set.transform, px, scale, x, y).then_some(index)
        })
}

impl MediaView {
    pub(crate) fn dismiss_links(&self) {
        self.cancel_link_pending();
        self.close_link_popup();
        self.pdf.link_pages.borrow_mut().clear();
        self.pdf.link_jobs.borrow_mut().clear();
        self.pdf.link_failed.borrow_mut().clear();
        self.pdf.link_focus.set(None);
        self.pdf.link_hover.set(false);
        self.canvas.set_link_ring(None);
    }
    pub(crate) fn cancel_link_pending(&self) {
        if let Some(id) = self.pdf.link_pending.borrow_mut().take() {
            id.remove();
        }
    }
    pub(crate) fn ensure_link_page(&self, index: u32) {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return;
        }
        let loaded = self
            .pdf
            .link_pages
            .borrow()
            .get(index as usize)
            .is_some_and(Option::is_some);
        if loaded || self.pdf.link_jobs.borrow().contains(&index) {
            return;
        }
        let failed = self
            .pdf
            .link_failed
            .borrow()
            .get(&(index, self.gen.get()))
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
            page: index,
            step: 0,
            px_per_pt: 0.0,
            tile: None,
            bytes: owned,
            measure_all: false,
            measure: false,
            links: true,
        };
        if tx.send(job).is_ok() {
            self.pdf.link_jobs.borrow_mut().push(index);
            self.pdf
                .inflight
                .set(self.pdf.inflight.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }
    pub(crate) fn store_link_page(&self, index: u32, parsed: PageLinks) {
        let mut pages = self.pdf.link_pages.borrow_mut();
        let slot = index as usize;
        if pages.len() <= slot {
            pages.resize_with(slot + 1, || None);
        }
        if pages[slot].is_none() {
            pages[slot] = Some(parsed);
        }
    }
    pub(crate) fn note_link_press(&self, n_press: i32, x: f64, y: f64) {
        self.pdf.link_press.set(Some((x, y)));
        if n_press >= 2 {
            self.cancel_link_pending();
        }
    }
    /// A second press that has already travelled past the drag threshold is a
    /// pan, not a double-click. No stored press means this event stands alone.
    pub(crate) fn press_moved_past_drag(&self, x: f64, y: f64) -> bool {
        self.pdf.link_press.get().is_some_and(|(sx, sy)| {
            let dx = x - sx;
            let dy = y - sy;
            dx.hypot(dy) > drag_threshold_px()
        })
    }
    pub(crate) fn release_link(&self, stacked: bool, n_press: i32, x: f64, y: f64) {
        let (dx, dy) = self
            .pdf
            .link_press
            .get()
            .map(|(sx, sy)| (x - sx, y - sy))
            .unwrap_or((0.0, 0.0));
        let dragging = self.dragging.get();
        let pinching = self.pinching.get();
        if !pdf_links::release_activates_link(n_press, dx, dy, dragging, pinching) {
            return;
        }
        let Some((page, index)) = self.hit_link_at(stacked, x, y) else {
            return;
        };
        self.schedule_link_click(page, index);
    }
    pub(crate) fn schedule_link_click(&self, page: u32, index: usize) {
        self.cancel_link_pending();
        let ms = gtk::Settings::default()
            .map(|settings| u64::try_from(settings.gtk_double_click_time()).unwrap_or(400))
            .unwrap_or(400);
        let view = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            view.pdf.link_pending.borrow_mut().take();
            view.activate_link(page, index);
        });
        *self.pdf.link_pending.borrow_mut() = Some(id);
    }
    pub(crate) fn hover_link(&self, stacked: bool, x: f64, y: f64) {
        let Some((page, index)) = self.hit_link_at(stacked, x, y) else {
            self.clear_link_hover(stacked);
            return;
        };
        self.pdf.link_hover.set(true);
        let tip = self.link_tooltip(page, index);
        if stacked {
            self.pages_box
                .set_cursor(link_review::hand_cursor().as_ref());
            self.pages_box.set_tooltip_text(tip.as_deref());
        } else {
            self.canvas.set_cursor(link_review::hand_cursor().as_ref());
            self.canvas.set_tooltip_text(tip.as_deref());
        }
    }
    pub(crate) fn clear_link_hover(&self, stacked: bool) {
        self.pdf.link_hover.set(false);
        if stacked {
            self.pages_box.set_cursor(None::<&gdk::Cursor>);
            self.pages_box.set_tooltip_text(None);
        } else {
            self.canvas.set_tooltip_text(None);
            self.set_canvas_cursor(self.dragging.get());
        }
    }
    pub(crate) fn link_tooltip(&self, page: u32, index: usize) -> Option<String> {
        let pages = self.pdf.link_pages.borrow();
        let set = pages.get(page as usize)?.as_ref()?;
        let link = set.links.get(index)?;
        Some(
            match pdf_links::link_outcome(
                &link.action,
                link.contents.as_deref(),
                set.uri_base.as_deref(),
            ) {
                LinkOutcome::Review(review) => review.tooltip,
                LinkOutcome::Jump(n) => format!("Page {}", n + 1),
            },
        )
    }
    pub(crate) fn hit_link_at(&self, stacked: bool, x: f64, y: f64) -> Option<(u32, usize)> {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return None;
        }
        if stacked != self.is_pdf_stack() {
            return None;
        }
        let scale = self.display_scale();
        let px = pdf_links::px_per_pt_for(self.displayed_scale(), scale);
        let pages = self.pdf.link_pages.borrow();
        if stacked {
            let pictures = self.pictures.borrow();
            for (i, picture) in pictures.iter().enumerate() {
                let point = gtk::graphene::Point::new(x as f32, y as f32);
                let Some(local) = self.pages_box.compute_point(picture, &point) else {
                    continue;
                };
                let lx = f64::from(local.x());
                let ly = f64::from(local.y());
                let (pw, ph) = widget_size(picture);
                if pw <= 0.0 || ph <= 0.0 || lx < 0.0 || ly < 0.0 || lx > pw || ly > ph {
                    continue;
                }
                let Some(set) = pages.get(i).and_then(Option::as_ref) else {
                    continue;
                };
                if let Some(index) = hit_set(set, lx, ly, pw, ph, px, scale) {
                    return Some((i as u32, index));
                }
            }
            None
        } else {
            let set = pages.first().and_then(Option::as_ref)?;
            let (fx, fy) = self.canvas_formula(x, y, set, px, scale)?;
            hit_set_at(set, fx, fy, px, scale).map(|index| (0, index))
        }
    }
    pub(crate) fn canvas_formula(
        &self,
        x: f64,
        y: f64,
        set: &PageLinks,
        px: f64,
        scale: f64,
    ) -> Option<(f64, f64)> {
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
        if dw <= 0.0 || dh <= 0.0 || x < dx || y < dy || x > dx + dw || y > dy + dh {
            return None;
        }
        let (fw, fh) = pdf_links::page_css_size(set.width_pt, set.height_pt, px, scale)?;
        Some((((x - dx) * fw / dw), ((y - dy) * fh / dh)))
    }
    pub(crate) fn activate_link(&self, page: u32, index: usize) {
        let (outcome, anchor) = {
            let pages = self.pdf.link_pages.borrow();
            let Some(set) = pages.get(page as usize).and_then(Option::as_ref) else {
                return;
            };
            let Some(link) = set.links.get(index) else {
                return;
            };
            let outcome = pdf_links::link_outcome(
                &link.action,
                link.contents.as_deref(),
                set.uri_base.as_deref(),
            );
            let anchor = match &outcome {
                LinkOutcome::Review(_) => self.link_anchor(page, &link.geom, set),
                LinkOutcome::Jump(_) => None,
            };
            (outcome, anchor)
        };
        match outcome {
            LinkOutcome::Jump(next) => self.jump_to_pdf_page(next),
            LinkOutcome::Review(review) => self.present_review(review, anchor, Some((page, index))),
        }
    }
    pub(crate) fn jump_to_pdf_page(&self, index: u32) {
        if self.kind.get() != Some(PreviewKind::Pdf) || index >= self.pages.get() {
            return;
        }
        self.close_link_popup();
        self.page.set(index);
        let _ = self.raster_page(index);
        if self.is_pdf_stack() {
            self.scroll_to_page(index);
        }
        self.sync_chrome();
        self.sync_link_chrome();
    }
    pub(crate) fn link_anchor(
        &self,
        page: u32,
        geom: &pdf_links::LinkGeom,
        set: &PageLinks,
    ) -> Option<(gtk::Widget, gdk::Rectangle, bool)> {
        let scale = self.display_scale();
        let px = pdf_links::px_per_pt_for(self.displayed_scale(), scale);
        if self.is_pdf_stack() {
            let (x, y, w, h) = self.picture_link_rect(page, geom, set)?;
            let pictures = self.pictures.borrow();
            let picture = pictures.get(page as usize)?;
            let on_screen = rect_visible(
                picture_box_rect(picture, self.pages_box.upcast_ref(), x, y, w, h),
                self.scroll_viewport(),
            );
            let rect = px_rect(x, y, w, h);
            Some((picture.clone().upcast(), rect, on_screen))
        } else {
            let (x, y, w, h) = self.canvas_link_rect(geom, set, px, scale)?;
            let (vw, vh) = self.canvas.viewport();
            let on_screen = rect_visible(Some((x, y, w, h)), (0.0, 0.0, vw, vh));
            Some((self.canvas.clone().upcast(), px_rect(x, y, w, h), on_screen))
        }
    }
    pub(crate) fn picture_link_rect(
        &self,
        page: u32,
        geom: &pdf_links::LinkGeom,
        set: &PageLinks,
    ) -> Option<(f64, f64, f64, f64)> {
        let pictures = self.pictures.borrow();
        let picture = pictures.get(page as usize)?;
        let (pw, ph) = widget_size(picture);
        if pw <= 0.0 || ph <= 0.0 {
            return None;
        }
        let scale = self.display_scale();
        let px = pdf_links::px_per_pt_for(self.displayed_scale(), scale);
        let (x, y, w, h) = pdf_links::link_css_bounds(geom, set.transform, px, scale)?;
        let (fw, fh) = pdf_links::page_css_size(set.width_pt, set.height_pt, px, scale)?;
        Some((x * pw / fw, y * ph / fh, w * pw / fw, h * ph / fh))
    }
    pub(crate) fn canvas_link_rect(
        &self,
        geom: &pdf_links::LinkGeom,
        set: &PageLinks,
        px: f64,
        scale: f64,
    ) -> Option<(f64, f64, f64, f64)> {
        let (x, y, w, h) = pdf_links::link_css_bounds(geom, set.transform, px, scale)?;
        let (fw, fh) = pdf_links::page_css_size(set.width_pt, set.height_pt, px, scale)?;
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
        if fw <= 0.0 || fh <= 0.0 || dw <= 0.0 || dh <= 0.0 {
            return None;
        }
        Some((dx + x * dw / fw, dy + y * dh / fh, w * dw / fw, h * dh / fh))
    }
    pub(crate) fn present_review(
        &self,
        review: pdf_links::LinkReview,
        anchor: Option<(gtk::Widget, gdk::Rectangle, bool)>,
        anchor_link: Option<(u32, usize)>,
    ) {
        self.close_link_popup();
        let widgets = link_review::review_widgets(&review);
        let copy = widgets.copy.clone();
        let open = widgets.open.clone();
        let on_screen = anchor.as_ref().is_some_and(|(_, _, on)| *on);
        link_review::bind_review_keys(
            widgets.root.upcast_ref(),
            clone!(
                #[weak(rename_to = view)]
                self,
                move || view.close_link_popup()
            ),
            clone!(
                #[weak(rename_to = view)]
                self,
                move || view.copy_reviewed()
            ),
        );
        if let Some(button) = copy.as_ref() {
            button.connect_clicked(clone!(
                #[weak(rename_to = view)]
                self,
                move |_| view.copy_reviewed()
            ));
        }
        if let Some(button) = open.as_ref() {
            button.connect_clicked(clone!(
                #[weak(rename_to = view)]
                self,
                move |_| view.open_reviewed()
            ));
        }
        let mut shell = LinkShell {
            popover: None,
            dialog: None,
            copy: copy.clone(),
            copy_label: review.copy_label.to_string(),
            original: review.url_original.clone(),
            review: review.clone(),
            timer: None,
            anchor_link,
        };
        if on_screen {
            if let Some((parent, rect, _)) = anchor {
                let popover = gtk::Popover::new();
                popover.add_css_class("pdf-link-popover");
                popover.set_autohide(true);
                popover.set_has_arrow(true);
                popover.set_child(Some(&widgets.root));
                if let Some(button) = copy.as_ref() {
                    popover.set_default_widget(Some(button));
                }
                popover.set_parent(&parent);
                popover.set_pointing_to(Some(&rect));
                link_review::describe(popover.upcast_ref(), &review);
                link_review::popup_review(&popover, copy.as_ref());
                popover.connect_closed(clone!(
                    #[weak(rename_to = view)]
                    self,
                    move |_| view.close_link_popup()
                ));
                shell.popover = Some(popover);
            }
        } else {
            let dialog = adw::Dialog::new();
            dialog.set_title(review.title);
            dialog.set_content_width(360);
            dialog.set_follows_content_size(true);
            dialog.set_child(Some(&widgets.root));
            if let Some(button) = copy.as_ref() {
                dialog.set_default_widget(Some(button));
                let _ = button.grab_focus();
            }
            link_review::describe(dialog.upcast_ref(), &review);
            dialog.present(Some(&self.root));
            dialog.connect_closed(clone!(
                #[weak(rename_to = view)]
                self,
                move |_| view.close_link_popup()
            ));
            shell.dialog = Some(dialog);
        }
        *self.pdf.link_shell.borrow_mut() = Some(shell);
    }
    pub(crate) fn close_link_popup(&self) {
        let Some(mut shell) = self.pdf.link_shell.borrow_mut().take() else {
            return;
        };
        if let Some(id) = shell.timer.take() {
            id.remove();
        }
        if let Some(popover) = shell.popover.take() {
            popover.popdown();
            popover.unparent();
        }
        if let Some(dialog) = shell.dialog.take() {
            dialog.close();
        }
        let anchor_link = shell.anchor_link;
        if let Some(link) = anchor_link {
            self.pdf.link_focus.set(Some(link));
            self.sync_link_chrome();
        }
        if self.kind.get() == Some(PreviewKind::Pdf) {
            if self.is_pdf_stack() {
                self.scroll.grab_focus();
            } else {
                self.canvas.grab_focus();
            }
        } else if self.root.is_visible() {
            self.root.grab_focus();
        }
    }
    pub(crate) fn link_popup_open(&self) -> bool {
        self.pdf.link_shell.borrow().is_some()
    }
    pub(crate) fn copy_reviewed(&self) {
        let (original, button) = {
            let shell = self.pdf.link_shell.borrow();
            let Some(shell) = shell.as_ref() else {
                return;
            };
            (shell.original.clone(), shell.copy.clone())
        };
        self.root.clipboard().set_text(&original);
        if let Some(button) = button.as_ref() {
            button.set_label("Copied");
        }
        {
            let mut shell = self.pdf.link_shell.borrow_mut();
            if let Some(shell) = shell.as_mut() {
                if let Some(id) = shell.timer.take() {
                    id.remove();
                }
            }
        }
        let view = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let label = {
                let shell = view.pdf.link_shell.borrow();
                shell.as_ref().map(|shell| shell.copy_label.clone())
            };
            let button = {
                let shell = view.pdf.link_shell.borrow();
                shell.as_ref().and_then(|shell| shell.copy.clone())
            };
            if let Some(button) = button {
                if let Some(label) = label {
                    button.set_label(&label);
                }
            }
            if let Some(shell) = view.pdf.link_shell.borrow_mut().as_mut() {
                shell.timer = None;
            }
        });
        if let Some(shell) = self.pdf.link_shell.borrow_mut().as_mut() {
            shell.timer = Some(id);
        }
    }
    pub(crate) fn open_reviewed(&self) {
        let review = {
            let shell = self.pdf.link_shell.borrow();
            let Some(shell) = shell.as_ref() else {
                return;
            };
            shell.review.clone()
        };
        self.launch_reviewed(&review);
    }
    pub(crate) fn launch_reviewed(&self, review: &LinkReview) {
        struct AppLauncher<'a> {
            view: &'a MediaView,
        }
        impl pdf_links::LinkLauncher for AppLauncher<'_> {
            fn open_browser(&mut self, uri: &str) {
                self.record(OpenChoice::Browser, uri);
            }
            fn open_mail(&mut self, uri: &str) {
                self.record(OpenChoice::Mail, uri);
            }
        }
        impl AppLauncher<'_> {
            fn record(&self, choice: OpenChoice, uri: &str) {
                #[cfg(test)]
                self.view
                    .pdf
                    .link_launches
                    .borrow_mut()
                    .push(format!("{choice:?}:{uri}"));
                #[cfg(not(test))]
                {
                    let _ = choice;
                    let parent = self
                        .view
                        .root
                        .root()
                        .and_then(|root| root.downcast::<gtk::Window>().ok());
                    crate::preview::safety::launch_allowed_uri(parent.as_ref(), uri);
                }
            }
        }
        let mut launcher = AppLauncher { view: self };
        let _opened = pdf_links::perform_open(&mut launcher, review);
    }
    pub(crate) fn pdf_link_keys(&self) -> bool {
        self.kind.get() == Some(PreviewKind::Pdf)
            && (self.root.is_focus() || self.canvas.is_focus() || self.scroll.is_focus())
    }
    pub(crate) fn on_link_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        if self.link_popup_open() {
            if key == gdk::Key::Escape {
                self.close_link_popup();
                return true;
            }
            if (key == gdk::Key::c || key == gdk::Key::C) && mods == gdk::ModifierType::CONTROL_MASK
            {
                self.copy_reviewed();
                return true;
            }
            return false;
        }
        if !self.pdf_link_keys() {
            return false;
        }
        match key {
            gdk::Key::Tab | gdk::Key::ISO_Left_Tab | gdk::Key::KP_Tab => {
                let back =
                    mods.contains(gdk::ModifierType::SHIFT_MASK) || key == gdk::Key::ISO_Left_Tab;
                self.cycle_links(back)
            }
            gdk::Key::Return | gdk::Key::KP_Enter | gdk::Key::space | gdk::Key::KP_Space => {
                let Some((page, index)) = self.pdf.link_focus.get() else {
                    return false;
                };
                self.activate_link(page, index);
                true
            }
            _ => false,
        }
    }
    pub(crate) fn cycle_links(&self, backward: bool) -> bool {
        let visible = self.visible_links();
        if visible.is_empty() {
            return false;
        }
        let current = self.pdf.link_focus.get();
        let pos = current.and_then(|id| visible.iter().position(|item| *item == id));
        let next = match (pos, backward) {
            (None, true) => Some(visible.len() - 1),
            (None, false) => Some(0),
            (Some(0), true) => None,
            (Some(i), true) => Some(i - 1),
            (Some(i), false) if i + 1 >= visible.len() => None,
            (Some(i), false) => Some(i + 1),
        };
        let Some(next) = next else {
            self.pdf.link_focus.set(None);
            self.sync_link_chrome();
            return false;
        };
        self.pdf.link_focus.set(Some(visible[next]));
        self.sync_link_chrome();
        true
    }
    pub(crate) fn visible_links(&self) -> Vec<(u32, usize)> {
        let pages = self.pdf.link_pages.borrow();
        let mut out = Vec::new();
        for (i, set) in pages.iter().enumerate() {
            let Some(set) = set.as_ref() else {
                continue;
            };
            for (index, link) in set.links.iter().enumerate() {
                let on_screen = self
                    .link_anchor(i as u32, &link.geom, set)
                    .is_some_and(|(_, _, on)| on);
                if on_screen {
                    out.push((i as u32, index));
                }
            }
        }
        out
    }
    pub(crate) fn sync_link_chrome(&self) {
        {
            let rings = self.pdf.link_rings.borrow();
            for fixed in rings.iter() {
                while let Some(child) = fixed.first_child() {
                    fixed.remove(&child);
                }
            }
        }
        let Some((page, index)) = self.pdf.link_focus.get() else {
            self.canvas.set_link_ring(None);
            return;
        };
        let pages = self.pdf.link_pages.borrow();
        let Some(set) = pages.get(page as usize).and_then(Option::as_ref) else {
            drop(pages);
            self.canvas.set_link_ring(None);
            return;
        };
        let Some(link) = set.links.get(index) else {
            return;
        };
        if self.is_pdf_stack() {
            self.canvas.set_link_ring(None);
            if let Some((x, y, w, h)) = self.picture_link_rect(page, &link.geom, set) {
                let rings = self.pdf.link_rings.borrow();
                if let Some(fixed) = rings.get(page as usize) {
                    let mark = link_review::focus_mark();
                    let width = w.round().max(1.0) as i32;
                    let height = h.round().max(1.0) as i32;
                    mark.set_size_request(width, height);
                    fixed.put(&mark, x, y);
                }
            }
        } else {
            let scale = self.display_scale();
            let px = pdf_links::px_per_pt_for(self.displayed_scale(), scale);
            self.canvas
                .set_link_ring(self.canvas_link_rect(&link.geom, set, px, scale));
        }
    }
    pub(crate) fn scroll_viewport(&self) -> (f64, f64, f64, f64) {
        let hadj = self.scroll.hadjustment();
        let vadj = self.scroll.vadjustment();
        (
            hadj.value(),
            vadj.value(),
            hadj.page_size(),
            vadj.page_size(),
        )
    }
}
