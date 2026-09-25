//! Versions commit list. Same overlay, keys, and motion as Recent Edits.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use adw::prelude::*;

use crate::chrome;
use crate::editor::{
    edited_menu_heights, edited_menu_initial_index, edited_menu_nav_index, edited_menu_placement,
    edited_overlay_rect, scroll_content_needs_reset, FILE_EDITED_JOIN, FILE_EDITED_MENU_MAX_H,
    FILE_EDITED_MENU_MS,
};
use crate::workdir::tree_scroll_row_into_view;

struct VersionMenuInner {
    label: gtk::Label,
    rows: gtk::Box,
    scroll: gtk::ScrolledWindow,
    panel: gtk::Box,
    open: Cell<bool>,
    nav: Cell<Option<usize>>,
    alloc: Cell<Option<(i32, i32, i32, i32)>>,
    labels: RefCell<Vec<String>>,
    current: Cell<usize>,
    host: RefCell<Option<gtk::Overlay>>,
    anim: RefCell<Option<adw::TimedAnimation>>,
    anim_gen: Cell<u32>,
    full: Cell<i32>,
    target: Cell<i32>,
    rows_n: Cell<i32>,
    on_pick: RefCell<Option<Rc<dyn Fn(usize)>>>,
}

#[derive(Clone)]
pub(crate) struct VersionMenu {
    pub(crate) button: gtk::Button,
    inner: Rc<VersionMenuInner>,
}

impl VersionMenu {
    pub(crate) fn new() -> Self {
        let label = gtk::Label::builder()
            .label("Jump to a version")
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(28)
            .build();
        let arrow = gtk::Image::from_icon_name("pan-down-symbolic");
        arrow.set_pixel_size(12);
        arrow.set_valign(gtk::Align::Center);
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 4);
        row.set_hexpand(false);
        row.append(&label);
        row.append(&arrow);
        let button = gtk::Button::builder()
            .child(&row)
            .hexpand(false)
            .halign(gtk::Align::Start)
            .valign(gtk::Align::Center)
            .has_frame(false)
            .tooltip_text(chrome::tooltip_with_shortcut(
                "Jump to a version",
                "<Control>b",
            ))
            .css_classes(["flat", "file-edited-menu", "file-versions-menu"])
            .build();
        button.update_property(&[gtk::accessible::Property::Label("Jump to a version".into())]);
        let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
        rows.add_css_class("file-edited-menu-rows");
        let scroll = gtk::ScrolledWindow::builder()
            .child(&rows)
            .hexpand(true)
            .vexpand(true)
            .propagate_natural_width(false)
            .propagate_natural_height(false)
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .build();
        let panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
        panel.add_css_class("file-edited-dropdown");
        panel.add_css_class("file-versions-list");
        panel.set_overflow(gtk::Overflow::Hidden);
        panel.set_can_target(false);
        panel.set_opacity(0.0);
        panel.set_visible(false);
        panel.append(&scroll);
        Self {
            button,
            inner: Rc::new(VersionMenuInner {
                label,
                rows,
                scroll,
                panel,
                open: Cell::new(false),
                nav: Cell::new(None),
                alloc: Cell::new(None),
                labels: RefCell::new(Vec::new()),
                current: Cell::new(0),
                host: RefCell::new(None),
                anim: RefCell::new(None),
                anim_gen: Cell::new(0),
                full: Cell::new(1),
                target: Cell::new(1),
                rows_n: Cell::new(-1),
                on_pick: RefCell::new(None),
            }),
        }
    }

    pub(crate) fn bind_host(&self, host: &gtk::Overlay) {
        if self.inner.host.borrow().is_some() {
            return;
        }
        host.add_overlay(&self.inner.panel);
        host.set_clip_overlay(&self.inner.panel, false);
        *self.inner.host.borrow_mut() = Some(host.clone());
    }

    pub(crate) fn set_on_pick(&self, pick: impl Fn(usize) + 'static) {
        *self.inner.on_pick.borrow_mut() = Some(Rc::new(pick));
    }

    pub(crate) fn set_rows(&self, labels: Vec<String>) {
        self.inner.labels.replace(labels);
        self.inner.rows_n.set(-1);
        self.rebuild_rows();
    }

    pub(crate) fn show_current(&self, index: usize) {
        self.inner.current.set(index);
        let text = self
            .inner
            .labels
            .borrow()
            .get(index)
            .cloned()
            .unwrap_or_else(|| "Jump to a version".to_string());
        self.inner.label.set_label(&text);
        self.rebuild_rows();
        if self.inner.open.get() {
            self.paint_nav(Some(index));
        }
    }

    pub(crate) fn is_open(&self) -> bool {
        self.inner.open.get()
    }

    pub(crate) fn rect(&self) -> (i32, i32, i32, i32) {
        edited_overlay_rect(self.inner.alloc.get())
    }

    pub(crate) fn dismiss_bounds(
        &self,
        host: &impl IsA<gtk::Widget>,
    ) -> (Option<(f32, f32, f32, f32)>, Option<(f32, f32, f32, f32)>) {
        let button = self
            .button
            .compute_bounds(host)
            .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
        let list = self
            .inner
            .panel
            .compute_bounds(host)
            .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
        (button, list)
    }

    pub(crate) fn toggle(&self) {
        if self.inner.open.get() {
            self.dismiss();
        } else {
            self.open();
        }
    }

    pub(crate) fn dismiss(&self) {
        self.close(true);
    }

    pub(crate) fn move_nav(&self, delta: i32) {
        if !self.inner.open.get() {
            return;
        }
        let len = self.inner.labels.borrow().len();
        let Some(index) = edited_menu_nav_index(len, self.inner.nav.get(), delta) else {
            return;
        };
        self.paint_nav(Some(index));
    }

    pub(crate) fn activate(&self) {
        if !self.inner.open.get() {
            return;
        }
        let index = match self.inner.nav.get() {
            Some(index) => index,
            None => {
                let Some(index) = edited_menu_initial_index(
                    self.inner.labels.borrow().len(),
                    Some(self.inner.current.get()),
                ) else {
                    return;
                };
                self.paint_nav(Some(index));
                index
            }
        };
        self.pick(index);
    }

    fn open(&self) {
        if self.inner.open.get() || self.inner.labels.borrow().is_empty() {
            return;
        }
        let Some(host) = self.inner.host.borrow().clone() else {
            return;
        };
        let rows = self.inner.labels.borrow().len() as i32;
        self.prepare_body(rows);
        let Some(bounds) = self.button.compute_bounds(&host) else {
            return;
        };
        let Some((x, y, width, target_h)) = edited_menu_placement(
            bounds.x(),
            bounds.y(),
            bounds.width(),
            bounds.height(),
            self.inner.target_w(),
            self.inner.target.get().max(1),
            host.width(),
            host.height(),
            FILE_EDITED_MENU_MAX_H,
            FILE_EDITED_JOIN,
        ) else {
            return;
        };
        self.inner.target.set(target_h);
        self.assign_scroll(width, target_h);
        self.inner
            .scroll
            .set_vscrollbar_policy(gtk::PolicyType::Never);
        self.inner.open.set(true);
        self.button.add_css_class("file-edited-open");
        self.inner.panel.set_can_target(true);
        self.inner.panel.set_opacity(1.0);
        self.inner.panel.set_visible(true);
        self.show_frame(x, y, width, 1);
        self.play_height(1, target_h, false);
        let initial = edited_menu_initial_index(
            self.inner.labels.borrow().len(),
            Some(self.inner.current.get()),
        );
        self.paint_nav(initial);
    }

    fn pick(&self, index: usize) {
        self.close(true);
        if let Some(hook) = self.inner.on_pick.borrow().clone() {
            hook(index);
        }
    }

    fn close(&self, animate: bool) {
        if !self.inner.open.get() && !self.inner.panel.is_visible() {
            return;
        }
        self.inner.open.set(false);
        self.paint_nav(None);
        let from = self.inner.alloc.get().map(|alloc| alloc.3).unwrap_or(1);
        if animate {
            self.play_height(from.max(1), 1, true);
        } else {
            self.finish_height(1, true, self.inner.anim_gen.get());
        }
    }

    fn rebuild_rows(&self) {
        while let Some(child) = self.inner.rows.first_child() {
            self.inner.rows.remove(&child);
        }
        let labels = self.inner.labels.borrow().clone();
        let current = self.inner.current.get();
        for (index, text) in labels.iter().enumerate() {
            let label = gtk::Label::builder()
                .label(text)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::Middle)
                .build();
            let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
            line.append(&label);
            if index == current {
                let mark = gtk::Image::from_icon_name("object-select-symbolic");
                mark.set_pixel_size(16);
                line.append(&mark);
            }
            let item = gtk::Button::builder()
                .child(&line)
                .has_frame(false)
                .hexpand(true)
                .css_classes(["flat", "file-edited-row"])
                .build();
            let menu = self.clone();
            item.connect_clicked(move |_| menu.pick(index));
            self.inner.rows.append(&item);
        }
    }

    fn paint_nav(&self, index: Option<usize>) {
        self.inner.nav.set(index);
        let mut at = 0usize;
        let mut child = self.inner.rows.first_child();
        while let Some(widget) = child {
            if Some(at) == index {
                widget.add_css_class("edited-nav-current");
            } else {
                widget.remove_css_class("edited-nav-current");
            }
            at += 1;
            child = widget.next_sibling();
        }
        if let Some(index) = index {
            self.reveal_row(index);
        }
    }

    fn reveal_row(&self, index: usize) {
        let Some((top, height)) = row_span(&self.inner.rows, index) else {
            return;
        };
        if self.inner.full.get() > self.inner.scroll.height().max(1) {
            self.inner
                .scroll
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
        }
        let adj = self.inner.scroll.vadjustment();
        let y = tree_scroll_row_into_view(adj.value(), adj.page_size(), adj.upper(), top, height);
        if (adj.value() - y).abs() > 0.5 {
            adj.set_value(y);
        }
    }

    fn prepare_body(&self, rows: i32) {
        let width = self.inner.target_w().max(1);
        if width <= 1 {
            return;
        }
        if rows == self.inner.rows_n.get() && self.inner.target.get() > 1 {
            return;
        }
        let (_, measured, _, _) = self.inner.rows.measure(gtk::Orientation::Vertical, width);
        let (full, visible) = edited_menu_heights(rows, measured, FILE_EDITED_MENU_MAX_H);
        self.inner.rows_n.set(rows);
        self.inner.full.set(full);
        self.inner.target.set(visible);
        if self.inner.rows.size_request().1 != full {
            self.inner.rows.set_size_request(-1, full);
        }
        self.assign_scroll(width, visible);
    }

    fn assign_scroll(&self, width: i32, max_h: i32) {
        let scroll = &self.inner.scroll;
        if scroll_content_needs_reset(
            scroll.min_content_width(),
            scroll.max_content_width(),
            width,
        ) {
            scroll.set_max_content_width(-1);
            scroll.set_min_content_width(-1);
        }
        if scroll_content_needs_reset(
            scroll.min_content_height(),
            scroll.max_content_height(),
            max_h,
        ) {
            scroll.set_max_content_height(-1);
            scroll.set_min_content_height(-1);
        }
        if width < 0 || max_h < 0 {
            return;
        }
        scroll.set_min_content_width(width.max(1));
        scroll.set_max_content_width(width.max(1));
        scroll.set_max_content_height(max_h.max(1));
    }

    fn show_frame(&self, x: i32, y: i32, width: i32, height: i32) {
        let height = height.max(1);
        let width = width.max(1);
        let next = (x, y, width, height);
        self.inner.panel.set_size_request(width, height);
        if height < self.inner.target.get().max(1) {
            self.inner
                .scroll
                .set_vscrollbar_policy(gtk::PolicyType::Never);
        } else if self.inner.full.get() > height {
            self.inner
                .scroll
                .set_vscrollbar_policy(gtk::PolicyType::Automatic);
        }
        if self.inner.alloc.get() == Some(next) {
            return;
        }
        self.inner.alloc.set(Some(next));
        if let Some(host) = self.inner.host.borrow().as_ref() {
            host.queue_allocate();
        }
    }

    fn play_height(&self, from: i32, to: i32, close: bool) {
        if let Some(anim) = self.inner.anim.borrow_mut().take() {
            anim.pause();
        }
        self.inner
            .anim_gen
            .set(self.inner.anim_gen.get().saturating_add(1));
        let gen = self.inner.anim_gen.get();
        if from == to {
            self.finish_height(to, close, gen);
            return;
        }
        let menu = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            if menu.inner.anim_gen.get() != gen {
                return;
            }
            let Some((x, y, width, _)) = menu.inner.alloc.get() else {
                return;
            };
            menu.show_frame(x, y, width, value.round().max(1.0) as i32);
        });
        let anim = adw::TimedAnimation::new(
            &self.inner.panel,
            f64::from(from),
            f64::from(to),
            FILE_EDITED_MENU_MS,
            target,
        );
        anim.set_easing(adw::Easing::EaseOutCubic);
        let menu = self.clone();
        anim.connect_done(move |_| {
            if menu.inner.anim_gen.get() != gen {
                return;
            }
            menu.inner.anim.borrow_mut().take();
            menu.finish_height(to, close, gen);
        });
        *self.inner.anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    fn finish_height(&self, to: i32, close: bool, gen: u32) {
        if self.inner.anim_gen.get() != gen {
            return;
        }
        if let Some((x, y, width, _)) = self.inner.alloc.get() {
            self.show_frame(x, y, width, to.max(1));
        }
        if !close {
            return;
        }
        self.inner.panel.set_visible(false);
        self.inner.panel.set_can_target(false);
        self.inner.panel.set_opacity(0.0);
        self.inner.alloc.set(None);
        self.assign_scroll(-1, -1);
        self.inner
            .scroll
            .set_vscrollbar_policy(gtk::PolicyType::Never);
        self.button.remove_css_class("file-edited-open");
        if let Some(host) = self.inner.host.borrow().as_ref() {
            host.queue_allocate();
        }
    }
}

impl VersionMenuInner {
    fn target_w(&self) -> i32 {
        let button_w = self.label.parent().map(|p| p.width()).unwrap_or(1).max(1);
        let (_, nat, _, _) = self.rows.measure(gtk::Orientation::Horizontal, -1);
        nat.max(button_w).max(1)
    }
}

fn row_span(rows: &gtk::Box, index: usize) -> Option<(f64, f64)> {
    let mut top = 0.0;
    let mut at = 0usize;
    let mut child = rows.first_child();
    while let Some(widget) = child {
        let height = f64::from(widget.height());
        if at == index {
            if height <= 0.0 {
                return None;
            }
            return Some((top, height));
        }
        if height > 0.0 {
            top += height;
        }
        at += 1;
        child = widget.next_sibling();
    }
    None
}
