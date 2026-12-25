//! Single-image canvas: snapshot dest from the live allocation (not size_request).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::view::{
    image_dest_rect, measure_gap_places, measure_label_places, snap_device_origin,
    texture_scale_is_pixel_grid, MeasureReadout, MediaLayout,
};

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct MediaCanvas {
        pub texture: RefCell<Option<gdk::Texture>>,
        pub layout: Cell<MediaLayout>,
        pub zoom: Cell<f64>,
        pub pan_x: Cell<f64>,
        pub pan_y: Cell<f64>,
        /// Logical page size. `(0, 0)` uses the texture's own pixel size.
        pub content_px: Cell<(f64, f64)>,
        /// Sharp tile drawn over the low-resolution page, in content pixels.
        pub tile: RefCell<Option<gdk::Texture>>,
        pub tile_rect: Cell<(f64, f64, f64, f64)>,
        /// Focus ring in canvas coordinates. `(x, y, width, height)`.
        pub link_ring: Cell<Option<(f64, f64, f64, f64)>>,
        /// Measure rectangle in texture pixels. `(x, y, width, height)`.
        pub measure: Cell<Option<(f64, f64, f64, f64)>>,
        /// Width, height, and the gap on each side that does not touch the image.
        pub measure_labels: RefCell<Option<MeasureReadout>>,
        pub resized: RefCell<Option<Rc<dyn Fn(i32, i32)>>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for MediaCanvas {
        const NAME: &'static str = "GitManagerMediaCanvas";
        type Type = super::MediaCanvas;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for MediaCanvas {
        fn constructed(&self) {
            self.parent_constructed();
            self.zoom.set(1.0);
            let obj = self.obj();
            obj.set_hexpand(true);
            obj.set_vexpand(true);
            obj.set_overflow(gtk::Overflow::Hidden);
            obj.set_focusable(false);
        }

        fn dispose(&self) {
            let obj = self.obj();
            while let Some(child) = obj.first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for MediaCanvas {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();
            let vw = f64::from(obj.width());
            let vh = f64::from(obj.height());
            if vw <= 0.0 || vh <= 0.0 {
                return;
            }
            let Some(texture) = self.texture.borrow().clone() else {
                return;
            };
            let (cw, ch) = self.content_px.get();
            let (tw, th) = if cw > 0.0 && ch > 0.0 {
                (cw, ch)
            } else {
                (
                    f64::from(texture.intrinsic_width()),
                    f64::from(texture.intrinsic_height()),
                )
            };
            if tw <= 0.0 || th <= 0.0 {
                return;
            }
            let (x, y, dw, dh) = image_dest_rect(
                tw,
                th,
                vw,
                vh,
                self.layout.get(),
                self.zoom.get(),
                self.pan_x.get(),
                self.pan_y.get(),
            );
            let scale = obj.scale_factor();
            let filter = texture_paint_filter(dw / tw, scale);
            let (x, y) = if texture_scale_is_pixel_grid(dw / tw, scale) {
                snap_device_origin(x, y, scale)
            } else {
                (x, y)
            };
            snapshot.push_clip(&gtk::graphene::Rect::new(0.0, 0.0, vw as f32, vh as f32));
            append_filtered_texture(snapshot, &texture, filter, x, y, dw, dh);
            let tile = self.tile.borrow().clone();
            let (tile_x, tile_y, tile_w, tile_h) = self.tile_rect.get();
            if let Some(tile) = tile {
                if tile_w > 0.0 && tile_h > 0.0 {
                    let sx = dw / tw;
                    let sy = dh / th;
                    append_filtered_texture(
                        snapshot,
                        &tile,
                        filter,
                        x + tile_x * sx,
                        y + tile_y * sy,
                        tile_w * sx,
                        tile_h * sy,
                    );
                }
            }
            if let Some((mx, my, mw, mh)) = self.measure.get() {
                if mw > 0.0 && mh > 0.0 {
                    let sx = dw / tw;
                    let sy = dh / th;
                    let labels = self.measure_labels.borrow().clone();
                    paint_measure_on_image(
                        snapshot,
                        obj.as_ref(),
                        scale.max(1),
                        (x, y, dw, dh),
                        x + mx * sx,
                        y + my * sy,
                        mw * sx,
                        mh * sy,
                        labels.as_ref(),
                    );
                }
            }
            if let Some((rx, ry, rw, rh)) = self.link_ring.get() {
                if rw > 0.0 && rh > 0.0 {
                    stroke_rect(snapshot, rx, ry, rw, rh);
                }
            }
            snapshot.pop();
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            self.parent_size_allocate(width, height, baseline);
            let resized = self.resized.borrow().clone();
            if let Some(resized) = resized {
                resized(width, height);
            }
        }
    }
}

fn texture_paint_filter(displayed_per_tex: f64, scale_factor: i32) -> gtk::gsk::ScalingFilter {
    if texture_scale_is_pixel_grid(displayed_per_tex, scale_factor) {
        gtk::gsk::ScalingFilter::Nearest
    } else {
        gtk::gsk::ScalingFilter::Linear
    }
}

fn append_filtered_texture(
    snapshot: &gtk::Snapshot,
    texture: &gdk::Texture,
    filter: gtk::gsk::ScalingFilter,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) {
    snapshot.append_scaled_texture(
        texture,
        filter,
        &gtk::graphene::Rect::new(x as f32, y as f32, w as f32, h as f32),
    );
}

/// Tint the image outside the selection. The border, handles, and readouts stay on the image.
fn paint_measure_on_image(
    snapshot: &gtk::Snapshot,
    widget: &impl gtk::prelude::WidgetExt,
    scale: i32,
    image: (f64, f64, f64, f64),
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    labels: Option<&MeasureReadout>,
) {
    let (ix, iy, iw, ih) = image;
    if iw <= 0.0 || ih <= 0.0 {
        return;
    }
    let scale = f64::from(scale.max(1));
    let left = (x * scale).floor() / scale;
    let top = (y * scale).floor() / scale;
    let right = ((x + w) * scale).ceil() / scale;
    let bottom = ((y + h) * scale).ceil() / scale;
    let width = (right - left).max(1.0 / scale);
    let height = (bottom - top).max(1.0 / scale);
    let hole = (left, top, width, height);
    snapshot.push_clip(&gtk::graphene::Rect::new(
        ix as f32, iy as f32, iw as f32, ih as f32,
    ));
    let tint = gdk::RGBA::new(0.21, 0.52, 0.96, 0.28);
    fill_outside(snapshot, &tint, image, hole);
    let px = 1.0 / scale;
    let white = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let black = gdk::RGBA::new(0.0, 0.0, 0.0, 1.0);
    stroke_outside(snapshot, &white, left, top, width, height, px);
    stroke_outside(
        snapshot,
        &black,
        left - px,
        top - px,
        width + px * 2.0,
        height + px * 2.0,
        px,
    );
    draw_measure_handles(snapshot, left, top, width, height);
    if let Some(labels) = labels {
        paint_gap_labels(widget, snapshot, image, hole, labels);
        snapshot.push_clip(&gtk::graphene::Rect::new(
            left as f32,
            top as f32,
            width as f32,
            height as f32,
        ));
        paint_measure_labels(widget, snapshot, hole, &labels.width, &labels.height);
        snapshot.pop();
    }
    snapshot.pop();
}

/// Fill `bounds` outside `hole`. The two rectangles may overlap or miss each other.
fn fill_outside(
    snapshot: &gtk::Snapshot,
    color: &gdk::RGBA,
    bounds: (f64, f64, f64, f64),
    hole: (f64, f64, f64, f64),
) {
    let (bx, by, bw, bh) = bounds;
    if bw <= 0.0 || bh <= 0.0 {
        return;
    }
    let bright = bx + bw;
    let bbottom = by + bh;
    let (hx, hy, hw, hh) = hole;
    let top = hy.clamp(by, bbottom);
    let bottom = (hy + hh).clamp(by, bbottom);
    let left = hx.clamp(bx, bright);
    let right = (hx + hw).clamp(bx, bright);
    fill_rect(snapshot, color, bx, by, bw, top - by);
    fill_rect(snapshot, color, bx, bottom, bw, bbottom - bottom);
    let mid_h = bottom - top;
    fill_rect(snapshot, color, bx, top, left - bx, mid_h);
    fill_rect(snapshot, color, right, top, bright - right, mid_h);
}

fn paint_gap_labels(
    widget: &impl gtk::prelude::WidgetExt,
    snapshot: &gtk::Snapshot,
    image: (f64, f64, f64, f64),
    selection: (f64, f64, f64, f64),
    labels: &MeasureReadout,
) {
    let top = readout_chip(widget, labels.top.as_deref());
    let right = readout_chip(widget, labels.right.as_deref());
    let bottom = readout_chip(widget, labels.bottom.as_deref());
    let left = readout_chip(widget, labels.left.as_deref());
    let places = measure_gap_places(
        image,
        selection,
        top.as_ref().map(|chip| chip.1),
        right.as_ref().map(|chip| chip.1),
        bottom.as_ref().map(|chip| chip.1),
        left.as_ref().map(|chip| chip.1),
    );
    let bg = gdk::RGBA::new(0.05, 0.05, 0.05, 0.88);
    let fg = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    paint_placed_chip(snapshot, top.as_ref(), places.top, &bg, &fg);
    paint_placed_chip(snapshot, right.as_ref(), places.right, &bg, &fg);
    paint_placed_chip(snapshot, bottom.as_ref(), places.bottom, &bg, &fg);
    paint_placed_chip(snapshot, left.as_ref(), places.left, &bg, &fg);
}

fn readout_chip(
    widget: &impl gtk::prelude::WidgetExt,
    text: Option<&str>,
) -> Option<(gtk::pango::Layout, (f64, f64))> {
    let text = text.filter(|text| !text.is_empty())?;
    let layout = widget.create_pango_layout(Some(text));
    let (w, h) = layout.pixel_size();
    if w <= 0 || h <= 0 {
        return None;
    }
    let pad_x = 4.0;
    let pad_y = 1.0;
    Some((
        layout,
        (f64::from(w) + pad_x * 2.0, f64::from(h) + pad_y * 2.0),
    ))
}

fn paint_placed_chip(
    snapshot: &gtk::Snapshot,
    chip: Option<&(gtk::pango::Layout, (f64, f64))>,
    at: Option<(f64, f64)>,
    bg: &gdk::RGBA,
    fg: &gdk::RGBA,
) {
    let (Some((layout, size)), Some(at)) = (chip, at) else {
        return;
    };
    paint_one_readout(snapshot, layout, bg, fg, at, *size, 4.0, 1.0);
}

fn paint_measure_labels(
    widget: &impl gtk::prelude::WidgetExt,
    snapshot: &gtk::Snapshot,
    selection: (f64, f64, f64, f64),
    width_text: &str,
    height_text: &str,
) {
    let width_layout = widget.create_pango_layout(Some(width_text));
    let height_layout = widget.create_pango_layout(Some(height_text));
    let (ww, wh) = width_layout.pixel_size();
    let (hw, hh) = height_layout.pixel_size();
    if ww <= 0 || wh <= 0 || hw <= 0 || hh <= 0 {
        return;
    }
    let pad_x = 4.0;
    let pad_y = 1.0;
    let width_size = (f64::from(ww) + pad_x * 2.0, f64::from(wh) + pad_y * 2.0);
    let height_size = (f64::from(hw) + pad_x * 2.0, f64::from(hh) + pad_y * 2.0);
    let places = measure_label_places(selection, width_size, height_size);
    let bg = gdk::RGBA::new(0.05, 0.05, 0.05, 0.88);
    let fg = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    paint_one_readout(
        snapshot,
        &width_layout,
        &bg,
        &fg,
        places.width_at,
        width_size,
        pad_x,
        pad_y,
    );
    paint_one_readout(
        snapshot,
        &height_layout,
        &bg,
        &fg,
        places.height_at,
        height_size,
        pad_x,
        pad_y,
    );
}

fn paint_one_readout(
    snapshot: &gtk::Snapshot,
    layout: &gtk::pango::Layout,
    bg: &gdk::RGBA,
    fg: &gdk::RGBA,
    at: (f64, f64),
    size: (f64, f64),
    pad_x: f64,
    pad_y: f64,
) {
    fill_rect(snapshot, bg, at.0, at.1, size.0, size.1);
    snapshot.save();
    snapshot.translate(&gtk::graphene::Point::new(
        (at.0 + pad_x) as f32,
        (at.1 + pad_y) as f32,
    ));
    snapshot.append_layout(layout, fg);
    snapshot.restore();
}

fn fill_rect(snapshot: &gtk::Snapshot, color: &gdk::RGBA, x: f64, y: f64, w: f64, h: f64) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    snapshot.append_color(
        color,
        &gtk::graphene::Rect::new(x as f32, y as f32, w as f32, h as f32),
    );
}

fn stroke_outside(
    snapshot: &gtk::Snapshot,
    color: &gdk::RGBA,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    thickness: f64,
) {
    fill_rect(
        snapshot,
        color,
        x - thickness,
        y - thickness,
        w + thickness * 2.0,
        thickness,
    );
    fill_rect(
        snapshot,
        color,
        x - thickness,
        y + h,
        w + thickness * 2.0,
        thickness,
    );
    fill_rect(snapshot, color, x - thickness, y, thickness, h);
    fill_rect(snapshot, color, x + w, y, thickness, h);
}

fn draw_measure_handles(snapshot: &gtk::Snapshot, x: f64, y: f64, w: f64, h: f64) {
    let points = [
        (x, y),
        (x + w * 0.5, y),
        (x + w, y),
        (x, y + h * 0.5),
        (x + w, y + h * 0.5),
        (x, y + h),
        (x + w * 0.5, y + h),
        (x + w, y + h),
    ];
    let size = 8.0_f32;
    let fill = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let edge = gdk::RGBA::new(0.0, 0.0, 0.0, 1.0);
    for (px, py) in points {
        let left = px as f32 - size * 0.5;
        let top = py as f32 - size * 0.5;
        snapshot.append_color(&fill, &gtk::graphene::Rect::new(left, top, size, size));
        snapshot.append_color(&edge, &gtk::graphene::Rect::new(left, top, size, 1.0));
        snapshot.append_color(
            &edge,
            &gtk::graphene::Rect::new(left, top + size - 1.0, size, 1.0),
        );
        snapshot.append_color(&edge, &gtk::graphene::Rect::new(left, top, 1.0, size));
        snapshot.append_color(
            &edge,
            &gtk::graphene::Rect::new(left + size - 1.0, top, 1.0, size),
        );
    }
}

fn stroke_rect(snapshot: &gtk::Snapshot, x: f64, y: f64, w: f64, h: f64) {
    // Black inside a white ring, so one of the two clears 3:1 on a light or dark page.
    let color = gdk::RGBA::new(0.0, 0.0, 0.0, 1.0);
    let halo = gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let x = x as f32;
    let y = y as f32;
    let w = w as f32;
    let h = h as f32;
    let draw = |color: gdk::RGBA, t: f32| {
        snapshot.append_color(&color, &gtk::graphene::Rect::new(x, y, w, t));
        snapshot.append_color(&color, &gtk::graphene::Rect::new(x, y + h - t, w, t));
        snapshot.append_color(&color, &gtk::graphene::Rect::new(x, y, t, h));
        snapshot.append_color(&color, &gtk::graphene::Rect::new(x + w - t, y, t, h));
    };
    draw(halo, 4.0);
    draw(color, 2.0);
}

glib::wrapper! {
    pub struct MediaCanvas(ObjectSubclass<imp::MediaCanvas>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl MediaCanvas {
    #[must_use]
    pub fn new() -> Self {
        glib::Object::new()
    }

    pub fn set_resized(&self, resized: Rc<dyn Fn(i32, i32)>) {
        *self.imp().resized.borrow_mut() = Some(resized);
    }

    pub fn set_texture(&self, texture: Option<gdk::Texture>) {
        self.imp().texture.replace(texture);
        self.queue_draw();
    }

    /// Draw `texture` over the page. `rect` is `(x, y, width, height)` in the
    /// same logical pixels as [`Self::set_content_px`].
    pub fn set_tile(&self, texture: Option<gdk::Texture>, rect: (f64, f64, f64, f64)) {
        let (x, y, w, h) = rect;
        let rect = if [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0 {
            (x.max(0.0), y.max(0.0), w, h)
        } else {
            (0.0, 0.0, 0.0, 0.0)
        };
        self.imp().tile_rect.set(rect);
        let texture = texture.filter(|_| rect.2 > 0.0 && rect.3 > 0.0);
        self.imp().tile.replace(texture);
        self.queue_draw();
    }

    pub fn clear_tile(&self) {
        self.set_tile(None, (0.0, 0.0, 0.0, 0.0));
    }

    /// `rect` is `(x, y, width, height)` in texture pixels. `None` clears it.
    pub fn set_measure(&self, rect: Option<(f64, f64, f64, f64)>) {
        let rect = rect.and_then(|(x, y, w, h)| {
            if [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0 {
                Some((x.max(0.0), y.max(0.0), w, h))
            } else {
                None
            }
        });
        self.imp().measure.set(rect);
        if rect.is_none() {
            self.imp().measure_labels.replace(None);
        }
        self.queue_draw();
    }

    /// Width, height, and any side gaps. `None` clears them.
    pub fn set_measure_labels(&self, labels: Option<MeasureReadout>) {
        self.imp().measure_labels.replace(labels);
        self.queue_draw();
    }

    #[cfg(test)]
    #[must_use]
    pub fn measure_labels(&self) -> Option<MeasureReadout> {
        self.imp().measure_labels.borrow().clone()
    }

    pub fn set_link_ring(&self, rect: Option<(f64, f64, f64, f64)>) {
        let rect = rect.and_then(|(x, y, w, h)| {
            if [x, y, w, h].iter().all(|v| v.is_finite()) && w > 0.0 && h > 0.0 {
                Some((x, y, w, h))
            } else {
                None
            }
        });
        self.imp().link_ring.set(rect);
        self.queue_draw();
    }

    #[cfg(test)]
    #[must_use]
    pub fn tile_px(&self) -> Option<(i32, i32)> {
        let tile = self.imp().tile.borrow().clone()?;
        let w = tile.intrinsic_width();
        let h = tile.intrinsic_height();
        if w <= 0 || h <= 0 {
            None
        } else {
            Some((w, h))
        }
    }

    /// Keep the drawn page at this logical size when the texture pixels change.
    pub fn set_content_px(&self, width: f64, height: f64) {
        let width = if width.is_finite() && width > 0.0 {
            width
        } else {
            0.0
        };
        let height = if height.is_finite() && height > 0.0 {
            height
        } else {
            0.0
        };
        self.imp().content_px.set((width, height));
        self.queue_draw();
    }

    pub fn set_view(&self, layout: MediaLayout, zoom: f64, pan_x: f64, pan_y: f64) {
        let imp = self.imp();
        imp.layout.set(layout);
        imp.zoom.set(zoom);
        imp.pan_x.set(pan_x);
        imp.pan_y.set(pan_y);
        self.queue_draw();
    }

    #[must_use]
    pub fn pan(&self) -> (f64, f64) {
        let imp = self.imp();
        (imp.pan_x.get(), imp.pan_y.get())
    }

    #[must_use]
    pub fn viewport(&self) -> (f64, f64) {
        (
            f64::from(self.width().max(1)),
            f64::from(self.height().max(1)),
        )
    }
}

impl Default for MediaCanvas {
    fn default() -> Self {
        Self::new()
    }
}
