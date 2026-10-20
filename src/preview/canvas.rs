//! Single-image canvas: snapshot dest from the live allocation (not size_request).

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

use super::view::{image_dest_rect, snap_device_origin, texture_scale_is_pixel_grid, MediaLayout};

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
