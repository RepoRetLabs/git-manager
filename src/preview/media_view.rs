//! Files/GitHub/History media page: Fit/Fill/Zoom, pinch, stacked PDF scroll.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::gdk::prelude::PaintableExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::*;

use super::media::PreviewKind;
use super::paint;
use super::pdf;
use super::view::{
    self, clamp_scroll, cover_scale, fit_displayed_scale, lazy_range, next_page, offset_for_page,
    page_at_center, page_can_next, page_can_prev, page_label, pdf_chrome_visible, pinch_apply,
    prev_page, remap_stack_pos, stack_fill_scale, stack_fit_scale, zoom_focus_scroll, zoom_in_from,
    zoom_out_from, zoom_request, MediaLayout, LAZY_PAGE_RADIUS, PAGE_GAP,
};

#[derive(Clone)]
pub struct MediaView {
    pub root: gtk::Overlay,
    pages_box: gtk::Box,
    scroll: gtk::ScrolledWindow,
    fit: gtk::ToggleButton,
    fill: gtk::ToggleButton,
    zoom_out: gtk::Button,
    zoom_in: gtk::Button,
    page_prev: gtk::Button,
    page_next: gtk::Button,
    page_label: gtk::Label,
    page_box: gtk::Box,
    bytes: Rc<RefCell<Option<Vec<u8>>>>,
    kind: Rc<Cell<Option<PreviewKind>>>,
    page: Rc<Cell<u32>>,
    pages: Rc<Cell<u32>>,
    layout: Rc<Cell<MediaLayout>>,
    zoom: Rc<Cell<f64>>,
    pinch_base: Rc<Cell<f64>>,
    pictures: Rc<RefCell<Vec<gtk::Picture>>>,
    textures: Rc<RefCell<Vec<Option<gdk::Texture>>>>,
    gen: Rc<Cell<u32>>,
    idle_queued: Rc<Cell<bool>>,
    syncing: Rc<Cell<bool>>,
}

impl MediaView {
    #[must_use]
    pub fn new() -> Self {
        let pages_box = gtk::Box::new(gtk::Orientation::Vertical, PAGE_GAP as i32);
        pages_box.set_halign(gtk::Align::Center);
        pages_box.set_hexpand(true);
        pages_box.set_vexpand(false);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&pages_box)
            .build();
        let fit = chrome_toggle("zoom-fit-best-symbolic", "Fit to window", "Fit");
        let fill = chrome_toggle("view-fullscreen-symbolic", "Fill window", "Fill");
        let zoom_out = chrome_button("zoom-out-symbolic", "Zoom out", "Zoom out");
        let zoom_in = chrome_button("zoom-in-symbolic", "Zoom in", "Zoom in");
        let page_prev = chrome_button("go-up-symbolic", "Previous page", "Previous page");
        let page_next = chrome_button("go-down-symbolic", "Next page", "Next page");
        let page_label = gtk::Label::builder()
            .css_classes(["media-page-label"])
            .valign(gtk::Align::Center)
            .build();
        let page_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        page_box.add_css_class("linked");
        page_box.append(&page_prev);
        page_box.append(&page_label);
        page_box.append(&page_next);
        let zoom_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        zoom_box.add_css_class("linked");
        zoom_box.append(&zoom_out);
        zoom_box.append(&zoom_in);
        let mode_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mode_box.add_css_class("linked");
        mode_box.append(&fit);
        mode_box.append(&fill);
        let bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        bar.add_css_class("media-chrome-bar");
        bar.set_valign(gtk::Align::Center);
        bar.set_halign(gtk::Align::Center);
        bar.append(&mode_box);
        bar.append(&zoom_box);
        bar.append(&page_box);
        let chrome = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        chrome.add_css_class("media-chrome");
        chrome.set_halign(gtk::Align::Center);
        chrome.set_valign(gtk::Align::End);
        chrome.set_can_target(true);
        chrome.append(&bar);
        let root = gtk::Overlay::new();
        root.set_hexpand(true);
        root.set_vexpand(true);
        root.set_child(Some(&scroll));
        root.add_overlay(&chrome);
        let view = Self {
            root,
            pages_box,
            scroll,
            fit,
            fill,
            zoom_out,
            zoom_in,
            page_prev,
            page_next,
            page_label,
            page_box,
            bytes: Rc::new(RefCell::new(None)),
            kind: Rc::new(Cell::new(None)),
            page: Rc::new(Cell::new(0)),
            pages: Rc::new(Cell::new(0)),
            layout: Rc::new(Cell::new(MediaLayout::Fit)),
            zoom: Rc::new(Cell::new(1.0)),
            pinch_base: Rc::new(Cell::new(1.0)),
            pictures: Rc::new(RefCell::new(Vec::new())),
            textures: Rc::new(RefCell::new(Vec::new())),
            gen: Rc::new(Cell::new(0)),
            idle_queued: Rc::new(Cell::new(false)),
            syncing: Rc::new(Cell::new(false)),
        };
        view.bind();
        view
    }

    fn bind(&self) {
        self.fit.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| {
                if view.syncing.get() {
                    return;
                }
                view.layout.set(MediaLayout::Fit);
                view.apply_layout(true, None, 1.0);
            }
        ));
        self.fill.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| {
                if view.syncing.get() {
                    return;
                }
                view.layout.set(MediaLayout::Fill);
                view.apply_layout(true, None, 1.0);
            }
        ));
        self.zoom_in.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.nudge_zoom(true, None)
        ));
        self.zoom_out.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.nudge_zoom(false, None)
        ));
        self.page_prev.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.turn_page(false)
        ));
        self.page_next.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.turn_page(true)
        ));
        let wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        wheel.connect_scroll(clone!(
            #[strong(rename_to = view)]
            self,
            move |ctl, _dx, dy| {
                let state = ctl.current_event_state();
                if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                let focus = view.pointer_in_pages(ctl);
                if dy < 0.0 {
                    view.nudge_zoom(true, focus);
                } else if dy > 0.0 {
                    view.nudge_zoom(false, focus);
                }
                glib::Propagation::Stop
            }
        ));
        self.scroll.add_controller(wheel);
        let pinch = gtk::GestureZoom::new();
        pinch.connect_begin(clone!(
            #[strong(rename_to = view)]
            self,
            move |_, _| {
                let s = view.displayed_scale();
                view.pinch_base.set(s);
                if view.layout.get() != MediaLayout::Zoom {
                    view.layout.set(MediaLayout::Zoom);
                    view.zoom.set(s);
                    view.apply_layout(false, None, s);
                }
            }
        ));
        pinch.connect_scale_changed(clone!(
            #[strong(rename_to = view)]
            self,
            move |g, delta| {
                let old = view.displayed_scale();
                let z = pinch_apply(view.pinch_base.get(), delta);
                let focus = g.bounding_box_center();
                view.layout.set(MediaLayout::Zoom);
                view.zoom.set(z);
                view.apply_layout(false, focus, old);
            }
        ));
        pinch.connect_end(clone!(
            #[strong(rename_to = view)]
            self,
            move |g, _| {
                let fit = view.fit_scale();
                if view.zoom.get() <= fit + 0.001 {
                    let old = view.displayed_scale();
                    let focus = g.bounding_box_center();
                    view.layout.set(MediaLayout::Fit);
                    view.apply_layout(false, focus, old);
                }
            }
        ));
        self.pages_box.add_controller(pinch);
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(clone!(
            #[strong(rename_to = view)]
            self,
            move |_, key, _, _| {
                match key {
                    gdk::Key::Page_Up | gdk::Key::KP_Page_Up => {
                        view.turn_page(false);
                        glib::Propagation::Stop
                    }
                    gdk::Key::Page_Down | gdk::Key::KP_Page_Down => {
                        view.turn_page(true);
                        glib::Propagation::Stop
                    }
                    gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add => {
                        view.nudge_zoom(true, None);
                        glib::Propagation::Stop
                    }
                    gdk::Key::minus | gdk::Key::KP_Subtract => {
                        view.nudge_zoom(false, None);
                        glib::Propagation::Stop
                    }
                    gdk::Key::_0 | gdk::Key::KP_0 => {
                        view.layout.set(MediaLayout::Fit);
                        view.apply_layout(true, None, 1.0);
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            }
        ));
        self.root.add_controller(keys);
        self.root.set_focusable(true);
        self.scroll.connect_notify_local(
            Some("width"),
            clone!(
                #[strong(rename_to = view)]
                self,
                move |_, _| {
                    if view.layout.get() != MediaLayout::Zoom {
                        view.apply_layout(false, None, view.displayed_scale());
                    }
                }
            ),
        );
        self.scroll.vadjustment().connect_value_changed(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.on_scroll()
        ));
    }

    pub fn clear(&self) {
        self.gen.set(self.gen.get().wrapping_add(1));
        self.bytes.replace(None);
        self.kind.set(None);
        self.page.set(0);
        self.pages.set(0);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.clear_pages();
        self.sync_chrome();
    }

    pub fn show(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        let pages = if kind == PreviewKind::Pdf {
            pdf::page_count(bytes).unwrap_or(1)
        } else {
            1
        };
        self.gen.set(self.gen.get().wrapping_add(1));
        self.bytes.replace(Some(bytes.to_vec()));
        self.kind.set(Some(kind));
        self.page.set(0);
        self.pages.set(pages);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.build_pages(pages.max(1));
        if !self.raster_page(0) {
            self.clear();
            return false;
        }
        self.apply_layout(true, None, 1.0);
        self.queue_neighbors();
        true
    }

    fn clear_pages(&self) {
        while let Some(child) = self.pages_box.first_child() {
            self.pages_box.remove(&child);
        }
        self.pictures.borrow_mut().clear();
        self.textures.borrow_mut().clear();
    }

    fn build_pages(&self, count: u32) {
        self.clear_pages();
        let n = count.max(1) as usize;
        let mut pictures = Vec::with_capacity(n);
        let mut textures = Vec::with_capacity(n);
        for _ in 0..n {
            let picture = paint::media_picture();
            picture.set_hexpand(false);
            picture.set_vexpand(false);
            picture.set_halign(gtk::Align::Center);
            picture.set_valign(gtk::Align::Start);
            self.pages_box.append(&picture);
            pictures.push(picture);
            textures.push(None);
        }
        self.pictures.replace(pictures);
        self.textures.replace(textures);
    }

    fn raster_page(&self, index: u32) -> bool {
        let bytes = self.bytes.borrow();
        let Some(bytes) = bytes.as_deref() else {
            return false;
        };
        let Some(kind) = self.kind.get() else {
            return false;
        };
        let i = index as usize;
        {
            let textures = self.textures.borrow();
            if textures.get(i).is_some_and(Option::is_some) {
                return true;
            }
        }
        let texture = if kind == PreviewKind::Pdf {
            pdf::page_texture(bytes, index)
        } else {
            paint::texture_from_media_bytes(kind, bytes)
        };
        let Some(texture) = texture else {
            return false;
        };
        let pictures = self.pictures.borrow();
        let Some(picture) = pictures.get(i) else {
            return false;
        };
        paint::set_media_texture(picture, &texture);
        if let Some(slot) = self.textures.borrow_mut().get_mut(i) {
            *slot = Some(texture);
        }
        true
    }

    fn queue_neighbors(&self) {
        if self.idle_queued.get() {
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

    fn drop_far_pages(&self, lo: u32, hi: u32) {
        let pictures = self.pictures.borrow();
        let mut textures = self.textures.borrow_mut();
        for (i, slot) in textures.iter_mut().enumerate() {
            let idx = i as u32;
            if (idx < lo || idx >= hi) && slot.take().is_some() {
                if let Some(picture) = pictures.get(i) {
                    paint::clear_media_picture(picture);
                }
            }
        }
    }

    fn viewport(&self) -> (f64, f64) {
        (
            f64::from(self.scroll.width().max(1)),
            f64::from(self.scroll.height().max(1)),
        )
    }

    fn first_tex_size(&self) -> Option<(f64, f64)> {
        let textures = self.textures.borrow();
        let tex = textures.iter().flatten().next()?;
        let w = f64::from(tex.intrinsic_width());
        let h = f64::from(tex.intrinsic_height());
        if w <= 0.0 || h <= 0.0 {
            None
        } else {
            Some((w, h))
        }
    }

    fn tex_size_at(&self, index: usize) -> Option<(f64, f64)> {
        let textures = self.textures.borrow();
        let tex = textures.get(index)?.as_ref()?;
        let w = f64::from(tex.intrinsic_width());
        let h = f64::from(tex.intrinsic_height());
        if w <= 0.0 || h <= 0.0 {
            None
        } else {
            Some((w, h))
        }
    }

    fn is_pdf_stack(&self) -> bool {
        self.kind.get() == Some(PreviewKind::Pdf) && self.pages.get() > 1
    }

    fn fit_scale(&self) -> f64 {
        let Some((tw, th)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, vh) = self.viewport();
        if self.is_pdf_stack() {
            stack_fit_scale(tw, vw)
        } else {
            fit_displayed_scale(tw, th, vw, vh)
        }
    }

    fn displayed_scale(&self) -> f64 {
        match self.layout.get() {
            MediaLayout::Fit => self.fit_scale(),
            MediaLayout::Fill => {
                let Some((tw, th)) = self.first_tex_size() else {
                    return 1.0;
                };
                let (vw, vh) = self.viewport();
                if self.is_pdf_stack() {
                    stack_fill_scale(tw, vw)
                } else {
                    cover_scale(tw, th, vw, vh)
                }
            }
            MediaLayout::Zoom => self.zoom.get(),
        }
    }

    fn pointer_in_pages(&self, ctl: &impl IsA<gtk::EventController>) -> Option<(f64, f64)> {
        let widget = ctl.widget()?;
        let event = ctl.current_event()?;
        let (x, y) = event.position()?;
        let p = gtk::graphene::Point::new(x as f32, y as f32);
        let out = widget.compute_point(&self.pages_box, &p)?;
        Some((f64::from(out.x()), f64::from(out.y())))
    }

    fn nudge_zoom(&self, zoom_in: bool, focus: Option<(f64, f64)>) {
        let Some((tw, th)) = self.first_tex_size() else {
            return;
        };
        let (vw, vh) = self.viewport();
        let old = self.displayed_scale();
        let fit = self.fit_scale();
        let fill = if self.is_pdf_stack() {
            stack_fill_scale(tw, vw)
        } else {
            cover_scale(tw, th, vw, vh)
        };
        let (layout, zoom) = if zoom_in {
            zoom_in_from(self.layout.get(), self.zoom.get(), fit, fill)
        } else {
            zoom_out_from(self.layout.get(), self.zoom.get(), fit)
        };
        self.layout.set(layout);
        self.zoom.set(zoom);
        self.apply_layout(false, focus, old);
    }

    fn turn_page(&self, forward: bool) {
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

    fn scroll_to_page(&self, index: u32) {
        let heights = self.page_heights();
        let y = offset_for_page(index, &heights, PAGE_GAP);
        self.scroll.vadjustment().set_value(y);
    }

    fn page_heights(&self) -> Vec<f64> {
        let n = self.pictures.borrow().len();
        let mut out = Vec::with_capacity(n);
        let fallback = self
            .first_tex_size()
            .map(|(tw, th)| {
                let scale = self.page_scale(tw, th);
                th * scale
            })
            .unwrap_or(1.0);
        for i in 0..n {
            let h = self
                .tex_size_at(i)
                .map(|(tw, th)| th * self.page_scale(tw, th))
                .unwrap_or(fallback);
            out.push(h.max(1.0));
        }
        out
    }

    fn page_scale(&self, tw: f64, th: f64) -> f64 {
        let (vw, vh) = self.viewport();
        match self.layout.get() {
            MediaLayout::Fit if self.is_pdf_stack() => stack_fit_scale(tw, vw),
            MediaLayout::Fit => fit_displayed_scale(tw, th, vw, vh),
            MediaLayout::Fill if self.is_pdf_stack() => stack_fill_scale(tw, vw),
            MediaLayout::Fill => cover_scale(tw, th, vw, vh),
            MediaLayout::Zoom => view::clamp_zoom(self.zoom.get()),
        }
    }

    fn on_scroll(&self) {
        if !self.is_pdf_stack() || self.syncing.get() {
            return;
        }
        let heights = self.page_heights();
        let adj = self.scroll.vadjustment();
        let next = page_at_center(adj.value(), adj.page_size(), &heights, PAGE_GAP);
        if next != self.page.get() {
            self.page.set(next);
            let _ = self.raster_page(next);
            self.queue_neighbors();
            self.sync_chrome();
        }
    }

    fn apply_layout(&self, reset_scroll: bool, focus: Option<(f64, f64)>, old_scale: f64) {
        self.syncing.set(true);
        let hadj = self.scroll.hadjustment();
        let vadj = self.scroll.vadjustment();
        let (fx, fy) = focus.unwrap_or_else(|| {
            (
                hadj.value() + hadj.page_size() * 0.5,
                vadj.value() + vadj.page_size() * 0.5,
            )
        });
        let view_x = fx - hadj.value();
        let view_y = fy - vadj.value();
        let old_heights = self.page_heights();
        let old_scale = if old_scale.is_finite() && old_scale > 0.0 {
            old_scale
        } else {
            1.0
        };
        self.pages_box.set_vexpand(!self.is_pdf_stack());
        self.apply_page_sizes();
        if reset_scroll {
            vadj.set_value(offset_for_page(
                self.page.get(),
                &self.page_heights(),
                PAGE_GAP,
            ));
        } else {
            let ratio = self.displayed_scale() / old_scale;
            let new_x = zoom_focus_scroll(fx, view_x, ratio);
            let new_y = if self.is_pdf_stack() {
                remap_stack_pos(fy, &old_heights, PAGE_GAP, ratio) - view_y
            } else {
                zoom_focus_scroll(fy, view_y, ratio)
            };
            self.pages_box.queue_resize();
            self.set_scroll_later(new_x, new_y);
        }
        self.sync_chrome();
        self.syncing.set(false);
    }

    fn set_scroll_later(&self, x: f64, y: f64) {
        let view = self.clone();
        glib::idle_add_local_once(move || {
            let hadj = view.scroll.hadjustment();
            let vadj = view.scroll.vadjustment();
            hadj.set_value(clamp_scroll(x, hadj.upper(), hadj.page_size()));
            vadj.set_value(clamp_scroll(y, vadj.upper(), vadj.page_size()));
        });
    }

    fn apply_page_sizes(&self) {
        let pictures = self.pictures.borrow();
        let n = pictures.len();
        let stacked = self.is_pdf_stack();
        for i in 0..n {
            let Some(picture) = pictures.get(i) else {
                continue;
            };
            let Some((tw, th)) = self.tex_size_at(i).or_else(|| self.first_tex_size()) else {
                continue;
            };
            let scale = self.page_scale(tw, th);
            match self.layout.get() {
                MediaLayout::Fit if !stacked => {
                    picture.set_can_shrink(true);
                    picture.set_content_fit(gtk::ContentFit::ScaleDown);
                    picture.set_hexpand(true);
                    picture.set_vexpand(true);
                    picture.set_halign(gtk::Align::Center);
                    picture.set_valign(gtk::Align::Center);
                    picture.set_size_request(-1, -1);
                }
                MediaLayout::Fill if !stacked => {
                    picture.set_can_shrink(true);
                    picture.set_content_fit(gtk::ContentFit::Cover);
                    picture.set_hexpand(true);
                    picture.set_vexpand(true);
                    picture.set_halign(gtk::Align::Fill);
                    picture.set_valign(gtk::Align::Fill);
                    picture.set_size_request(-1, -1);
                }
                _ => {
                    let (w, h) = zoom_request(tw, th, scale);
                    picture.set_can_shrink(false);
                    picture.set_content_fit(gtk::ContentFit::Fill);
                    picture.set_hexpand(false);
                    picture.set_vexpand(false);
                    picture.set_halign(gtk::Align::Center);
                    picture.set_valign(gtk::Align::Start);
                    picture.set_size_request(w, h);
                }
            }
        }
    }

    fn sync_chrome(&self) {
        let layout = self.layout.get();
        self.fit.set_active(layout == MediaLayout::Fit);
        self.fill.set_active(layout == MediaLayout::Fill);
        let kind = self.kind.get().unwrap_or(PreviewKind::Raster);
        let pages = self.pages.get();
        let index = self.page.get();
        let pdf = pdf_chrome_visible(kind, pages);
        self.page_box.set_visible(pdf);
        self.page_label.set_label(&page_label(index, pages));
        self.page_prev.set_sensitive(page_can_prev(index));
        self.page_next.set_sensitive(page_can_next(index, pages));
        let has = self.textures.borrow().iter().any(Option::is_some);
        self.fit.set_sensitive(has);
        self.fill.set_sensitive(has);
        self.zoom_in.set_sensitive(has);
        self.zoom_out.set_sensitive(has);
    }
}

fn chrome_button(icon: &str, tooltip: &str, label: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let btn = gtk::Button::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label(label.into())]);
    btn
}

fn chrome_toggle(icon: &str, tooltip: &str, label: &str) -> gtk::ToggleButton {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let btn = gtk::ToggleButton::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular"])
        .valign(gtk::Align::Center)
        .build();
    btn.update_property(&[gtk::accessible::Property::Label(label.into())]);
    btn
}
