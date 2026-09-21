//! Files/GitHub/History media page: Fit/Fill/Zoom and PDF page chrome.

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
    cover_scale, fit_displayed_scale, next_page, page_can_next, page_can_prev, page_label,
    pdf_chrome_visible, prev_page, zoom_in_from, zoom_out_from, zoom_request, MediaLayout,
};

#[derive(Clone)]
pub struct MediaView {
    pub root: gtk::Overlay,
    picture: gtk::Picture,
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
    texture: Rc<RefCell<Option<gdk::Texture>>>,
    syncing: Rc<Cell<bool>>,
}

impl MediaView {
    #[must_use]
    pub fn new() -> Self {
        let picture = paint::media_picture();
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&picture)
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
            picture,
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
            texture: Rc::new(RefCell::new(None)),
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
                view.apply_layout();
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
                view.apply_layout();
            }
        ));
        self.zoom_in.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.nudge_zoom(true)
        ));
        self.zoom_out.connect_clicked(clone!(
            #[strong(rename_to = view)]
            self,
            move |_| view.nudge_zoom(false)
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
        let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        scroll.connect_scroll(clone!(
            #[strong(rename_to = view)]
            self,
            move |ctl, _dx, dy| {
                let state = ctl.current_event_state();
                if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                if dy < 0.0 {
                    view.nudge_zoom(true);
                } else if dy > 0.0 {
                    view.nudge_zoom(false);
                }
                glib::Propagation::Stop
            }
        ));
        self.scroll.add_controller(scroll);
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
                        view.nudge_zoom(true);
                        glib::Propagation::Stop
                    }
                    gdk::Key::minus | gdk::Key::KP_Subtract => {
                        view.nudge_zoom(false);
                        glib::Propagation::Stop
                    }
                    gdk::Key::_0 | gdk::Key::KP_0 => {
                        view.layout.set(MediaLayout::Fit);
                        view.apply_layout();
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
                        view.apply_layout();
                    }
                }
            ),
        );
    }

    pub fn clear(&self) {
        self.bytes.replace(None);
        self.kind.set(None);
        self.page.set(0);
        self.pages.set(0);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.texture.replace(None);
        paint::clear_media_picture(&self.picture);
        self.sync_chrome();
    }

    pub fn show(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        let pages = if kind == PreviewKind::Pdf {
            pdf::page_count(bytes).unwrap_or(1)
        } else {
            1
        };
        self.bytes.replace(Some(bytes.to_vec()));
        self.kind.set(Some(kind));
        self.page.set(0);
        self.pages.set(pages);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        if !self.reload_texture() {
            self.clear();
            return false;
        }
        self.apply_layout();
        true
    }

    fn reload_texture(&self) -> bool {
        let bytes = self.bytes.borrow();
        let Some(bytes) = bytes.as_deref() else {
            return false;
        };
        let Some(kind) = self.kind.get() else {
            return false;
        };
        let texture = if kind == PreviewKind::Pdf {
            pdf::page_texture(bytes, self.page.get())
        } else {
            paint::texture_from_media_bytes(kind, bytes)
        };
        let Some(texture) = texture else {
            return false;
        };
        paint::set_media_texture(&self.picture, &texture);
        self.texture.replace(Some(texture));
        true
    }

    fn viewport(&self) -> (f64, f64) {
        let w = f64::from(self.scroll.width().max(1));
        let h = f64::from(self.scroll.height().max(1));
        (w, h)
    }

    fn tex_size(&self) -> Option<(f64, f64)> {
        let tex = self.texture.borrow();
        let tex = tex.as_ref()?;
        let w = f64::from(tex.intrinsic_width());
        let h = f64::from(tex.intrinsic_height());
        if w <= 0.0 || h <= 0.0 {
            None
        } else {
            Some((w, h))
        }
    }

    fn nudge_zoom(&self, zoom_in: bool) {
        let Some((tw, th)) = self.tex_size() else {
            return;
        };
        let (vw, vh) = self.viewport();
        let fit = fit_displayed_scale(tw, th, vw, vh);
        let fill = cover_scale(tw, th, vw, vh);
        let (layout, zoom) = if zoom_in {
            zoom_in_from(self.layout.get(), self.zoom.get(), fit, fill)
        } else {
            zoom_out_from(self.layout.get(), self.zoom.get(), fit)
        };
        self.layout.set(layout);
        self.zoom.set(zoom);
        self.apply_layout();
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
        if self.reload_texture() {
            self.apply_layout();
        }
    }

    fn apply_layout(&self) {
        self.syncing.set(true);
        match self.layout.get() {
            MediaLayout::Fit => {
                self.picture.set_can_shrink(true);
                self.picture.set_content_fit(gtk::ContentFit::ScaleDown);
                self.picture.set_hexpand(true);
                self.picture.set_vexpand(true);
                self.picture.set_halign(gtk::Align::Center);
                self.picture.set_valign(gtk::Align::Center);
                self.picture.set_size_request(-1, -1);
            }
            MediaLayout::Fill => {
                self.picture.set_can_shrink(true);
                self.picture.set_content_fit(gtk::ContentFit::Cover);
                self.picture.set_hexpand(true);
                self.picture.set_vexpand(true);
                self.picture.set_halign(gtk::Align::Fill);
                self.picture.set_valign(gtk::Align::Fill);
                self.picture.set_size_request(-1, -1);
            }
            MediaLayout::Zoom => {
                if let Some((tw, th)) = self.tex_size() {
                    let (w, h) = zoom_request(tw, th, self.zoom.get());
                    self.picture.set_can_shrink(false);
                    self.picture.set_content_fit(gtk::ContentFit::Fill);
                    self.picture.set_hexpand(false);
                    self.picture.set_vexpand(false);
                    self.picture.set_halign(gtk::Align::Center);
                    self.picture.set_valign(gtk::Align::Start);
                    self.picture.set_size_request(w, h);
                }
            }
        }
        self.sync_chrome();
        self.syncing.set(false);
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
        let has = self.texture.borrow().is_some();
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
