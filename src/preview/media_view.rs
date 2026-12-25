//! Files/GitHub/History media page: Fit/Fill/Zoom, a zoom menu, pinch, stacked PDF scroll.
//! A PDF opens in Automatic. The default cap is 100% of actual size. The
//! PDF settings gear can cap that at 125%, 150%, or 200%, fit the width
//! with no cap, or fit the page. 100% is actual size. Zoom in and out use fixed steps.
//! Leaving fullscreen or resizing the window refits Automatic, Fit Width, and Fit Page right away.
//! A mouse double-click chooses Fit Width on a PDF and toggles 100% and Fit on an image.
//! A touchscreen double-tap zooms in one step and returns to fit at the top step.
//! After zooming or scrolling stops, PDF text is redrawn sharp and the page stays where it was.
//! A sharp texture keeps the fitted page size. Automatic waits for a real view
//! width and uses the widest page, so a landscape page stays centered.
//! At a very high zoom, the visible part is a sharp tile over the low-resolution page.
//! Opening a PDF asks that worker once for the page count and every page
//! size. The file is not parsed on the window. When that measure fails,
//! the editor is asked to show the file as binary. The open starts as a
//! placeholder until that job answers. Page sizes for a tile
//! come from that worker, or from sizes it already stored. A tile keeps the
//! scroll position and a page size that is already known. A size read that returns
//! nothing can be tried a few more times, then it is left alone. Scrolling
//! right after a zoom keeps the place you moved to.
//! PDF link rectangles are parsed on that same worker. A link is not clickable
//! until the parse is stored. A parse that returns nothing can be tried a few
//! more times, then it is left alone.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;

use gtk::gdk;
use gtk::gdk::prelude::{DeviceExt, PaintableExt};
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::*;

use super::canvas::MediaCanvas;
use super::link_review;
use super::media::{self, PreviewKind};
use super::pdf;
use super::previewers::pdf::PdfSession;
use super::previewers::raster::{LimitPage, RasterJobs};
use super::view::{
    at_ladder_limit, clamp_scroll, clamp_zoom, contain_scale, content_height, cover_scale,
    fit_displayed_scale, image_center_pan, image_dest_rect, image_drag_pan, image_zoom_for_percent,
    image_zoom_pan, kinetic_clamp_vel, kinetic_step, ladder_step, measure_grip_at,
    measure_margin_pixels, measure_pixel_span, measure_rect_pixels, measure_resize,
    measure_translate, page_can_next, page_can_prev, page_label, pdf_chrome_visible,
    pdf_zoom_for_percent, pinch_apply_clamped, snap_measure_rect, stack_fill_scale,
    stack_fit_scale, texture_rect_to_view, view_point_to_texture, wheel_zoom_multiplier,
    zoom_percent, MeasureGrip, MeasureReadout, MediaLayout, MEASURE_GRIP_PX, PAGE_GAP,
    ZOOM_MENU_PRESETS, ZOOM_MIN,
};
use crate::host::linux::common::preview::paint;
use crate::host::linux::common::preview::pdf_texture;
use crate::host::linux::common::preview::svg as svg_preview;

/// Tooltip on Zoom in. Plain, Shift, and Ctrl all take the next ladder step.
const ZOOM_IN_TIP: &str = "Zoom in (Ctrl++)";
/// Tooltip on Zoom out. The minus is U+2212, matching the shortcut label.
const ZOOM_OUT_TIP: &str = "Zoom out (Ctrl+−)";

/// What the zoom menu checks. A free zoom uses [`ZoomMode::Scale`].
/// [`ZoomMode::Automatic`] is the size a PDF uses until the user zooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZoomMode {
    Scale,
    FitWidth,
    FitPage,
    Automatic,
}

/// What Escape does while Measure is on.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum MeasureEscape {
    /// Measure is off, or the image menu is open.
    Pass,
    /// The rectangle was cleared. The image stays open.
    Cleared,
    /// No rectangle remains. The open image should be deselected.
    ReleaseFile,
}

/// Open and Properties for the image on screen. Versions stays on the Files menu.
pub(crate) struct ImageFileCommands {
    pub open: Rc<dyn Fn()>,
    pub properties: Rc<dyn Fn()>,
}

/// What the current measure drag is doing.
#[derive(Clone, Copy)]
enum ImageMeasureDrag {
    Create,
    Move {
        origin: (f64, f64, f64, f64),
        grab: (f64, f64),
    },
    Resize {
        origin: (f64, f64, f64, f64),
        grip: MeasureGrip,
    },
}

/// Shared page body. Clones of [`MediaView`] share it. A callback keeps a
/// [`WeakMediaView`] so a closed page can be freed while work is still running.
pub struct MediaBody {
    pub root: gtk::Overlay,
    pub(in crate::preview) stack: gtk::Stack,
    pub(in crate::preview) canvas: MediaCanvas,
    pub(in crate::preview) pages_box: gtk::Box,
    pub(in crate::preview) scroll: gtk::ScrolledWindow,
    fit: gtk::ToggleButton,
    pub(in crate::preview) fill: gtk::ToggleButton,
    actual: gtk::ToggleButton,
    zoom_out: gtk::Button,
    zoom_label: gtk::Label,
    zoom_menu: gtk::MenuButton,
    zoom_menu_has_automatic: Cell<bool>,
    zoom_action: gio::SimpleAction,
    zoom_in: gtk::Button,
    page_prev: gtk::Button,
    page_next: gtk::Button,
    page_label: gtk::Label,
    page_box: gtk::Box,
    /// One `Arc` of the open file. Sharp jobs clone it instead of copying.
    pub(in crate::preview) bytes: Rc<RefCell<Option<Arc<[u8]>>>>,
    pub(in crate::preview) kind: Rc<Cell<Option<PreviewKind>>>,
    pub(in crate::preview) page: Rc<Cell<u32>>,
    pub(in crate::preview) pages: Rc<Cell<u32>>,
    pub(in crate::preview) layout: Rc<Cell<MediaLayout>>,
    pub(in crate::preview) zoom: Rc<Cell<f64>>,
    pub(in crate::preview) raster_factor: Rc<Cell<f64>>,
    pinch_base: Rc<Cell<f64>>,
    pub(in crate::preview) pinching: Rc<Cell<bool>>,
    pub(in crate::preview) pending_scroll: Rc<Cell<Option<(f64, f64)>>>,
    kinetic_vx: Rc<Cell<f64>>,
    kinetic_vy: Rc<Cell<f64>>,
    kinetic_t: Rc<Cell<i64>>,
    kinetic_ticking: Rc<Cell<bool>>,
    pub(in crate::preview) dragging: Rc<Cell<bool>>,
    drag_start_x: Rc<Cell<f64>>,
    drag_start_y: Rc<Cell<f64>>,
    drag_last_t: Rc<Cell<i64>>,
    drag_last_x: Rc<Cell<f64>>,
    drag_last_y: Rc<Cell<f64>>,
    last_scroll_surface: Rc<Cell<bool>>,
    scroll_panning: Rc<Cell<bool>>,
    pub(in crate::preview) pictures: Rc<RefCell<Vec<gtk::Picture>>>,
    /// Sharp tile laid over each stacked page. Empty for a single page.
    pub(in crate::preview) tiles: Rc<RefCell<Vec<gtk::Picture>>>,
    pub(in crate::preview) textures: Rc<RefCell<Vec<Option<gdk::Texture>>>>,
    pub(in crate::preview) gen: Rc<Cell<u32>>,
    pub(in crate::preview) idle_queued: Rc<Cell<bool>>,
    chrome_queued: Rc<Cell<bool>>,
    pub(in crate::preview) syncing: Rc<Cell<bool>>,
    pub(in crate::preview) zoom_mode: Rc<Cell<ZoomMode>>,
    pub(in crate::preview) pdf: PdfSession,
    pub(in crate::preview) chrome: gtk::Box,
    pub(crate) jobs: RasterJobs,
    pub(in crate::preview) limit: LimitPage,
    image_menu: gtk::PopoverMenu,
    measure_on: Rc<Cell<bool>>,
    measure_changed: RefCell<Option<Rc<dyn Fn(bool)>>>,
    measure_origin: Rc<Cell<(f64, f64)>>,
    measure_tex: Rc<Cell<Option<(f64, f64, f64, f64)>>>,
    measure_pixels: Rc<Cell<Option<(u32, u32)>>>,
    measure_drag: Cell<Option<ImageMeasureDrag>>,
    measure_pointer: Cell<Option<(f64, f64)>>,
    image_commands: Rc<RefCell<Option<ImageFileCommands>>>,
    image_measure: gio::SimpleAction,
}

/// Image and PDF page. Clones share one [`MediaBody`].
#[derive(Clone)]
pub struct MediaView {
    body: Rc<MediaBody>,
}

/// Weak page. [`Upgrade`](glib::clone::Upgrade) returns nothing after the last
/// strong page is dropped.
pub struct WeakMediaView {
    body: std::rc::Weak<MediaBody>,
}

impl MediaView {
    /// Weak handle for a callback that must not keep a closed page alive.
    #[must_use]
    pub(crate) fn downgrade(&self) -> WeakMediaView {
        WeakMediaView {
            body: Rc::downgrade(&self.body),
        }
    }
}

impl WeakMediaView {
    /// The page, when it is still open.
    #[must_use]
    pub(crate) fn upgrade(&self) -> Option<MediaView> {
        upgrade_media(&self.body)
    }
}

pub(crate) fn upgrade_media(body: &std::rc::Weak<MediaBody>) -> Option<MediaView> {
    body.upgrade().map(|body| MediaView { body })
}

impl std::ops::Deref for MediaView {
    type Target = MediaBody;

    fn deref(&self) -> &MediaBody {
        &self.body
    }
}

impl glib::clone::Downgrade for MediaView {
    type Weak = WeakMediaView;

    fn downgrade(&self) -> Self::Weak {
        MediaView::downgrade(self)
    }
}

impl glib::clone::Upgrade for WeakMediaView {
    type Strong = MediaView;

    fn upgrade(&self) -> Option<Self::Strong> {
        upgrade_media(&self.body)
    }
}

impl MediaView {
    #[must_use]
    pub fn new() -> Self {
        let canvas = MediaCanvas::new();
        let pages_box = gtk::Box::new(gtk::Orientation::Vertical, PAGE_GAP as i32);
        pages_box.set_halign(gtk::Align::Center);
        pages_box.set_hexpand(false);
        pages_box.set_vexpand(false);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Automatic)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .overlay_scrolling(true)
            .hexpand(true)
            .vexpand(true)
            .child(&pages_box)
            .build();
        let stack = gtk::Stack::new();
        stack.set_hexpand(true);
        stack.set_vexpand(true);
        stack.set_transition_type(gtk::StackTransitionType::None);
        stack.add_named(&canvas, Some("image"));
        stack.add_named(&scroll, Some("pdf"));
        let limit = LimitPage::new();
        stack.add_named(limit.widget(), Some("limit"));
        let fit = chrome_toggle("zoom-fit-best-symbolic", "Fit to window", "Fit");
        let fill = chrome_toggle("view-fullscreen-symbolic", "Fill window", "Fill");
        let actual = chrome_toggle("zoom-original-symbolic", "Actual size", "Actual size");
        let zoom_out = chrome_button("zoom-out-symbolic", ZOOM_OUT_TIP, "Zoom out");
        let zoom_in = chrome_button("zoom-in-symbolic", ZOOM_IN_TIP, "Zoom in");
        let zoom_label = zoom_percent_label();
        let zoom_menu = zoom_percent_menu(&zoom_label);
        let zoom_action = gio::SimpleAction::new_stateful(
            "zoom",
            Some(glib::VariantTy::STRING),
            &"".to_variant(),
        );
        let zoom_group = gio::SimpleActionGroup::new();
        zoom_group.add_action(&zoom_action);
        zoom_menu.insert_action_group("media", Some(&zoom_group));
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
        zoom_box.append(&zoom_menu);
        zoom_box.append(&zoom_in);
        let mode_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        mode_box.add_css_class("linked");
        mode_box.append(&fit);
        mode_box.append(&fill);
        mode_box.append(&actual);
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
        root.set_child(Some(&stack));
        root.add_overlay(&chrome);
        let image_menu = gtk::PopoverMenu::from_model(Some(&image_context_menu(false)));
        image_menu.set_has_arrow(false);
        image_menu.set_position(gtk::PositionType::Bottom);
        image_menu.set_parent(&canvas);
        let image_measure = gio::SimpleAction::new("image-measure", None);
        let menu_for_destroy = image_menu.clone();
        root.connect_destroy(move |_| {
            menu_for_destroy.unparent();
        });
        let view = Self {
            body: Rc::new(MediaBody {
                root,
                stack,
                canvas,
                pages_box,
                scroll,
                fit,
                fill,
                actual,
                zoom_out,
                zoom_label,
                zoom_menu,
                zoom_menu_has_automatic: Cell::new(false),
                zoom_action,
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
                raster_factor: Rc::new(Cell::new(1.0)),
                pinch_base: Rc::new(Cell::new(1.0)),
                pinching: Rc::new(Cell::new(false)),
                pending_scroll: Rc::new(Cell::new(None)),
                kinetic_vx: Rc::new(Cell::new(0.0)),
                kinetic_vy: Rc::new(Cell::new(0.0)),
                kinetic_t: Rc::new(Cell::new(0)),
                kinetic_ticking: Rc::new(Cell::new(false)),
                dragging: Rc::new(Cell::new(false)),
                drag_start_x: Rc::new(Cell::new(0.0)),
                drag_start_y: Rc::new(Cell::new(0.0)),
                drag_last_t: Rc::new(Cell::new(0)),
                drag_last_x: Rc::new(Cell::new(0.0)),
                drag_last_y: Rc::new(Cell::new(0.0)),
                last_scroll_surface: Rc::new(Cell::new(false)),
                scroll_panning: Rc::new(Cell::new(false)),
                pictures: Rc::new(RefCell::new(Vec::new())),
                tiles: Rc::new(RefCell::new(Vec::new())),
                textures: Rc::new(RefCell::new(Vec::new())),
                gen: Rc::new(Cell::new(0)),
                idle_queued: Rc::new(Cell::new(false)),
                chrome_queued: Rc::new(Cell::new(false)),
                syncing: Rc::new(Cell::new(false)),
                zoom_mode: Rc::new(Cell::new(ZoomMode::Scale)),
                pdf: PdfSession::new(),
                chrome,
                jobs: RasterJobs::new(),
                limit,
                image_menu,
                measure_on: Rc::new(Cell::new(false)),
                measure_changed: RefCell::new(None),
                measure_origin: Rc::new(Cell::new((0.0, 0.0))),
                measure_tex: Rc::new(Cell::new(None)),
                measure_pixels: Rc::new(Cell::new(None)),
                measure_drag: Cell::new(None),
                measure_pointer: Cell::new(None),
                image_commands: Rc::new(RefCell::new(None)),
                image_measure,
            }),
        };
        view.install_image_actions(&zoom_group);
        view.bind();
        view
    }

    fn install_image_actions(&self, group: &gio::SimpleActionGroup) {
        let fit = gio::SimpleAction::new("image-fit", None);
        fit.connect_activate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.apply_fit()
        ));
        let actual = gio::SimpleAction::new("image-actual", None);
        actual.connect_activate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.zoom_to_actual()
        ));
        self.image_measure.connect_activate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.set_measure_mode(!view.measure_on.get())
        ));
        let open = gio::SimpleAction::new("image-open", None);
        open.connect_activate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.run_image_command(|commands| &commands.open)
        ));
        let properties = gio::SimpleAction::new("image-properties", None);
        properties.connect_activate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _| view.run_image_command(|commands| &commands.properties)
        ));
        group.add_action(&fit);
        group.add_action(&actual);
        group.add_action(&self.image_measure);
        group.add_action(&open);
        group.add_action(&properties);
        self.image_menu.insert_action_group("media", Some(group));
        let measure = gtk::GestureDrag::new();
        measure.set_button(gdk::BUTTON_PRIMARY);
        measure.set_propagation_phase(gtk::PropagationPhase::Capture);
        measure.connect_drag_begin(clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, x, y| view.begin_measure_drag(gesture, x, y)
        ));
        measure.connect_drag_update(clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, _, _| view.update_measure_drag(gesture)
        ));
        measure.connect_drag_end(clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, _, _| view.end_measure_drag(gesture)
        ));
        self.canvas.add_controller(measure);
        let hover = gtk::EventControllerMotion::new();
        hover.connect_motion(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, x, y| {
                view.measure_pointer.set(Some((x, y)));
                if view.measure_on.get() {
                    view.set_canvas_cursor(false);
                }
            }
        ));
        hover.connect_leave(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| {
                view.measure_pointer.set(None);
                if view.measure_on.get() {
                    view.set_canvas_cursor(false);
                }
            }
        ));
        self.canvas.add_controller(hover);
        let right = gtk::GestureClick::new();
        right.set_button(gdk::BUTTON_SECONDARY);
        right.connect_released(clone!(
            #[weak(rename_to = view)]
            self,
            move |_gesture, _n_press, x, y| view.popup_image_menu(x, y)
        ));
        self.canvas.add_controller(right);
    }

    /// File actions for the image right-click. Fit, Actual size, and Measure stay either way.
    pub(crate) fn set_image_file_commands(&self, commands: ImageFileCommands) {
        self.image_commands.replace(Some(commands));
        self.image_menu
            .set_menu_model(Some(&image_context_menu(true)));
    }

    fn run_image_command(&self, pick: impl Fn(&ImageFileCommands) -> &Rc<dyn Fn()>) {
        let commands = self.image_commands.borrow();
        if let Some(commands) = commands.as_ref() {
            pick(commands)();
        }
    }

    fn image_can_measure(&self) -> bool {
        self.is_still_image() && self.first_tex_size().is_some()
    }

    /// Jpeg, png, bmp, or svg. PDF and other pages are not measured from the header.
    pub(crate) fn is_still_image(&self) -> bool {
        matches!(
            self.kind.get(),
            Some(PreviewKind::Raster | PreviewKind::Svg)
        )
    }

    #[must_use]
    pub(crate) fn measure_is_on(&self) -> bool {
        self.measure_on.get()
    }

    /// The header button follows this. A still image with no texture stays off.
    pub(crate) fn set_measure_mode(&self, on: bool) {
        let on = on && self.image_can_measure();
        self.measure_on.set(on);
        if !on {
            self.measure_drag.set(None);
            self.clear_measure_span();
        }
        self.set_canvas_cursor(false);
        self.notify_measure_mode();
    }

    pub(crate) fn connect_measure_mode(&self, f: impl Fn(bool) + 'static) {
        *self.measure_changed.borrow_mut() = Some(Rc::new(f));
    }

    fn notify_measure_mode(&self) {
        let on = self.measure_on.get();
        let hook = self.measure_changed.borrow().clone();
        if let Some(hook) = hook {
            hook(on);
        }
    }

    fn clear_measure(&self) {
        self.measure_on.set(false);
        self.measure_drag.set(None);
        self.clear_measure_span();
        self.canvas.set_cursor(None);
        self.notify_measure_mode();
    }

    fn clear_measure_span(&self) {
        self.measure_tex.set(None);
        self.measure_pixels.set(None);
        self.canvas.set_measure(None);
    }

    fn begin_measure_drag(&self, gesture: &gtk::GestureDrag, x: f64, y: f64) {
        if !self.measure_on.get() || !self.image_can_measure() {
            return;
        }
        let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
        self.stop_kinetic();
        self.measure_pointer.set(Some((x, y)));
        self.measure_origin.set((x, y));
        let drag = match self
            .selection_view_rect()
            .and_then(|rect| measure_grip_at(rect, x, y, MEASURE_GRIP_PX))
        {
            Some(MeasureGrip::Body) => {
                let origin = self.measure_tex.get().unwrap_or((0.0, 0.0, 1.0, 1.0));
                let grab = self.texture_point(x, y).unwrap_or((origin.0, origin.1));
                ImageMeasureDrag::Move { origin, grab }
            }
            Some(grip) => {
                let origin = self.measure_tex.get().unwrap_or((0.0, 0.0, 1.0, 1.0));
                ImageMeasureDrag::Resize { origin, grip }
            }
            None => {
                self.clear_measure_span();
                ImageMeasureDrag::Create
            }
        };
        self.measure_drag.set(Some(drag));
        self.set_canvas_cursor(false);
    }

    fn update_measure_drag(&self, gesture: &gtk::GestureDrag) {
        if !self.measure_on.get() {
            return;
        }
        let Some((x, y)) = drag_point(gesture) else {
            return;
        };
        self.measure_pointer.set(Some((x, y)));
        self.apply_measure_interaction(x, y);
    }

    fn end_measure_drag(&self, gesture: &gtk::GestureDrag) {
        if !self.measure_on.get() {
            self.measure_drag.set(None);
            return;
        }
        if let Some((x, y)) = drag_point(gesture) {
            self.measure_pointer.set(Some((x, y)));
            self.apply_measure_interaction(x, y);
        }
        self.measure_drag.set(None);
        self.set_canvas_cursor(false);
    }

    fn apply_measure_interaction(&self, x: f64, y: f64) {
        let Some(drag) = self.measure_drag.get() else {
            return;
        };
        match drag {
            ImageMeasureDrag::Create => {
                let (x0, y0) = self.measure_origin.get();
                if self.apply_measure_drag(x0, y0, x, y).is_none() {
                    self.clear_measure_span();
                }
            }
            ImageMeasureDrag::Move { origin, grab } => {
                let Some((px, py)) = self.texture_point(x, y) else {
                    return;
                };
                let Some((tex_w, tex_h)) = self.first_tex_size() else {
                    return;
                };
                self.commit_measure_rect(measure_translate(
                    origin,
                    px - grab.0,
                    py - grab.1,
                    tex_w,
                    tex_h,
                ));
            }
            ImageMeasureDrag::Resize { origin, grip } => {
                let Some((px, py)) = self.texture_point(x, y) else {
                    return;
                };
                let Some((tex_w, tex_h)) = self.first_tex_size() else {
                    return;
                };
                self.commit_measure_rect(measure_resize(origin, grip, px, py, tex_w, tex_h));
            }
        }
    }

    fn commit_measure_rect(&self, rect: (f64, f64, f64, f64)) {
        let Some((tex_w, tex_h)) = self.first_tex_size() else {
            return;
        };
        let rect = snap_measure_rect(rect, tex_w, tex_h);
        let pixels = measure_rect_pixels(rect, self.raster_factor.get());
        self.measure_tex.set(Some(rect));
        self.measure_pixels.set(Some((pixels.width, pixels.height)));
        self.canvas.set_measure(Some(rect));
        self.sync_measure_label();
    }

    /// Escape clears a rectangle first. The next press releases the open image.
    pub(crate) fn measure_escape(&self) -> MeasureEscape {
        if !self.measure_on.get() || self.image_menu.is_visible() {
            return MeasureEscape::Pass;
        }
        if self.measure_tex.get().is_some() {
            self.clear_measure_span();
            MeasureEscape::Cleared
        } else {
            self.clear_measure();
            MeasureEscape::ReleaseFile
        }
    }

    fn texture_point(&self, x: f64, y: f64) -> Option<(f64, f64)> {
        let (tex_w, tex_h) = self.first_tex_size()?;
        let (view_w, view_h) = self.viewport();
        let (pan_x, pan_y) = self.canvas.pan();
        let (origin_x, origin_y, dest_w, dest_h) = image_dest_rect(
            tex_w,
            tex_h,
            view_w,
            view_h,
            self.layout.get(),
            self.displayed_scale(),
            pan_x,
            pan_y,
        );
        view_point_to_texture(x, y, origin_x, origin_y, dest_w, dest_h, tex_w, tex_h)
    }

    fn selection_view_rect(&self) -> Option<(f64, f64, f64, f64)> {
        let tex = self.measure_tex.get()?;
        let (tex_w, tex_h) = self.first_tex_size()?;
        let (view_w, view_h) = self.viewport();
        let (pan_x, pan_y) = self.canvas.pan();
        let (origin_x, origin_y, dest_w, dest_h) = image_dest_rect(
            tex_w,
            tex_h,
            view_w,
            view_h,
            self.layout.get(),
            self.displayed_scale(),
            pan_x,
            pan_y,
        );
        texture_rect_to_view(tex, origin_x, origin_y, dest_w, dest_h, tex_w, tex_h)
    }

    fn apply_measure_drag(&self, x0: f64, y0: f64, x1: f64, y1: f64) -> Option<(u32, u32)> {
        let (tex_w, tex_h) = self.first_tex_size()?;
        let (view_w, view_h) = self.viewport();
        let (pan_x, pan_y) = self.canvas.pan();
        let (_, rect) = measure_pixel_span(
            tex_w,
            tex_h,
            view_w,
            view_h,
            self.layout.get(),
            self.displayed_scale(),
            pan_x,
            pan_y,
            self.raster_factor.get(),
            x0,
            y0,
            x1,
            y1,
        )?;
        let rect = snap_measure_rect(rect, tex_w, tex_h);
        let pixels = measure_rect_pixels(rect, self.raster_factor.get());
        self.measure_tex.set(Some(rect));
        self.measure_pixels.set(Some((pixels.width, pixels.height)));
        self.canvas.set_measure(Some(rect));
        self.sync_measure_label();
        Some((pixels.width, pixels.height))
    }

    fn sync_measure_label(&self) {
        let Some((width, height)) = self.measure_pixels.get() else {
            self.canvas.set_measure_labels(None);
            return;
        };
        let Some(rect) = self.measure_tex.get() else {
            self.canvas.set_measure_labels(None);
            return;
        };
        let Some((tex_w, tex_h)) = self.first_tex_size() else {
            self.canvas.set_measure_labels(None);
            return;
        };
        let gaps = measure_margin_pixels(rect, tex_w, tex_h, self.raster_factor.get());
        self.canvas.set_measure_labels(Some(MeasureReadout {
            width: width.to_string(),
            height: height.to_string(),
            top: Self::gap_text(gaps.top),
            right: Self::gap_text(gaps.right),
            bottom: Self::gap_text(gaps.bottom),
            left: Self::gap_text(gaps.left),
        }));
    }

    fn gap_text(px: u32) -> Option<String> {
        (px > 0).then(|| px.to_string())
    }

    fn measure_cursor_name(&self) -> &'static str {
        let Some((x, y)) = self.measure_pointer.get() else {
            return "crosshair";
        };
        let Some(rect) = self.selection_view_rect() else {
            return "crosshair";
        };
        match measure_grip_at(rect, x, y, MEASURE_GRIP_PX) {
            Some(MeasureGrip::NorthWest | MeasureGrip::SouthEast) => "nwse-resize",
            Some(MeasureGrip::NorthEast | MeasureGrip::SouthWest) => "nesw-resize",
            Some(MeasureGrip::North | MeasureGrip::South) => "ns-resize",
            Some(MeasureGrip::East | MeasureGrip::West) => "ew-resize",
            Some(MeasureGrip::Body) => "move",
            None => "crosshair",
        }
    }

    fn popup_image_menu(&self, x: f64, y: f64) {
        if !matches!(
            self.kind.get(),
            Some(PreviewKind::Raster | PreviewKind::Svg)
        ) || self.first_tex_size().is_none()
        {
            return;
        }
        self.image_menu
            .set_pointing_to(Some(&gtk::gdk::Rectangle::new(x as i32, y as i32, 1, 1)));
        self.image_menu.popup();
    }

    pub(crate) fn bind(&self) {
        let seen_scale = Rc::new(Cell::new(self.root.scale_factor()));
        self.root.connect_notify_local(
            Some("scale-factor"),
            clone!(
                #[weak(rename_to = view)]
                self,
                #[strong]
                seen_scale,
                move |_, _| {
                    let now = view.root.scale_factor();
                    if now == seen_scale.get() {
                        return;
                    }
                    seen_scale.set(now);
                    view.schedule_pdf_sharp();
                }
            ),
        );
        self.fit.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| {
                if view.syncing.get() {
                    return;
                }
                view.apply_fit();
            }
        ));
        self.fill.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| {
                if view.syncing.get() {
                    return;
                }
                view.zoom_mode.set(ZoomMode::Scale);
                view.layout.set(MediaLayout::Fill);
                view.refresh_view(true, None, 1.0);
            }
        ));
        self.actual.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| {
                if view.syncing.get() {
                    return;
                }
                view.zoom_to_actual();
            }
        ));
        self.zoom_action.connect_change_state(clone!(
            #[weak(rename_to = view)]
            self,
            move |action, param| {
                let Some(choice) = param.and_then(|value| value.str()).map(str::to_string) else {
                    return;
                };
                action.set_state(&choice.to_variant());
                if view.syncing.get() {
                    return;
                }
                view.apply_zoom_menu(&choice);
            }
        ));
        self.zoom_in.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.step_zoom(1, None)
        ));
        self.zoom_out.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.step_zoom(-1, None)
        ));
        self.page_prev.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.turn_page(false)
        ));
        self.page_next.connect_clicked(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.turn_page(true)
        ));
        let wheel = gtk::EventControllerScroll::new(
            gtk::EventControllerScrollFlags::VERTICAL
                | gtk::EventControllerScrollFlags::HORIZONTAL
                | gtk::EventControllerScrollFlags::KINETIC,
        );
        wheel.connect_scroll(clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |ctl, dx, dy| {
                if view.pinching.get() || view.dragging.get() {
                    return glib::Propagation::Stop;
                }
                let state = ctl.current_event_state();
                if state.contains(gdk::ModifierType::CONTROL_MASK) {
                    view.stop_kinetic();
                    let surface = ctl.unit() == gdk::ScrollUnit::Surface;
                    let focus = view.pointer_focus(ctl);
                    view.multiply_zoom(wheel_zoom_multiplier(dy, surface), focus);
                    return glib::Propagation::Stop;
                }
                if view.is_pdf_stack() {
                    return glib::Propagation::Proceed;
                }
                let surface = ctl.unit() == gdk::ScrollUnit::Surface;
                view.last_scroll_surface.set(surface);
                if surface {
                    view.pan_surface(dx, dy);
                } else {
                    view.scroll_panning.set(false);
                    view.pan_image(dx, dy);
                }
                glib::Propagation::Stop
            }
        ));
        wheel.connect_scroll_end(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.finish_surface_pan()
        ));
        wheel.connect_decelerate(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, _, _| view.finish_surface_pan()
        ));
        self.canvas.add_controller(wheel);
        let drag = gtk::GestureDrag::new();
        drag.set_button(1);
        drag.connect_drag_begin(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _, _| {
                if view.pinching.get() || view.measure_on.get() || !view.can_pan() {
                    return;
                }
                let _ = g.set_state(gtk::EventSequenceState::Claimed);
                view.stop_kinetic();
                view.dragging.set(true);
                let (px, py) = view.canvas.pan();
                view.drag_start_x.set(px);
                view.drag_start_y.set(py);
                view.drag_last_x.set(px);
                view.drag_last_y.set(py);
                view.drag_last_t.set(glib::monotonic_time());
                view.set_canvas_cursor(true);
            }
        ));
        drag.connect_drag_update(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _, _| {
                if !view.dragging.get() {
                    return;
                }
                let Some((ox, oy)) = g.offset() else {
                    return;
                };
                let Some((max_x, max_y)) = view.pan_max() else {
                    return;
                };
                let px = image_drag_pan(view.drag_start_x.get(), ox, max_x);
                let py = image_drag_pan(view.drag_start_y.get(), oy, max_y);
                let now = glib::monotonic_time();
                let dt_us = now - view.drag_last_t.get();
                if dt_us > 0 {
                    let dt_ms = dt_us as f64 / 1000.0;
                    view.kinetic_vx
                        .set(kinetic_clamp_vel((px - view.drag_last_x.get()) / dt_ms));
                    view.kinetic_vy
                        .set(kinetic_clamp_vel((py - view.drag_last_y.get()) / dt_ms));
                }
                view.drag_last_x.set(px);
                view.drag_last_y.set(py);
                view.drag_last_t.set(now);
                view.set_pan(px, py);
            }
        ));
        drag.connect_drag_end(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _, _| {
                if !view.dragging.get() {
                    return;
                }
                view.dragging.set(false);
                view.set_canvas_cursor(false);
                let Some((ox, oy)) = g.offset() else {
                    return;
                };
                let Some((max_x, max_y)) = view.pan_max() else {
                    return;
                };
                let px = image_drag_pan(view.drag_start_x.get(), ox, max_x);
                let py = image_drag_pan(view.drag_start_y.get(), oy, max_y);
                view.set_pan(px, py);
                let age_us = glib::monotonic_time() - view.drag_last_t.get();
                if age_us < 80_000 {
                    view.start_kinetic(view.kinetic_vx.get(), view.kinetic_vy.get());
                }
            }
        ));
        self.canvas.add_controller(drag);
        // Capture, and only claim on the second press, so a drag that can
        // pan at 100% does not cancel the double-click. This click stays
        // out of the drag group. Grouped, the click takes the sequence:
        // the pan never moves, and dragging stays true.
        let canvas_click = gtk::GestureClick::new();
        canvas_click.set_button(gdk::BUTTON_PRIMARY);
        canvas_click.set_propagation_phase(gtk::PropagationPhase::Capture);
        canvas_click.connect_pressed(clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, n_press, x, y| {
                let moved = n_press >= 2 && view.press_moved_past_drag(x, y);
                view.note_link_press(n_press, x, y);
                if n_press == 2 && !moved {
                    view.on_canvas_double(gesture, x, y);
                }
            }
        ));
        canvas_click.connect_released(clone!(
            #[weak(rename_to = view)]
            self,
            move |_gesture, n_press, x, y| view.release_link(false, n_press, x, y)
        ));
        self.canvas.add_controller(canvas_click);
        let pdf_wheel = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
        pdf_wheel.connect_scroll(clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |ctl, _dx, dy| {
                if view.pinching.get() {
                    return glib::Propagation::Stop;
                }
                let state = ctl.current_event_state();
                if !state.contains(gdk::ModifierType::CONTROL_MASK) {
                    return glib::Propagation::Proceed;
                }
                let surface = ctl.unit() == gdk::ScrollUnit::Surface;
                let focus = view.pointer_focus(ctl);
                view.multiply_zoom(wheel_zoom_multiplier(dy, surface), focus);
                glib::Propagation::Stop
            }
        ));
        self.scroll.add_controller(pdf_wheel);
        let pinch = gtk::GestureZoom::new();
        pinch.set_propagation_phase(gtk::PropagationPhase::Capture);
        pinch.connect_begin(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _| {
                let _ = g.set_state(gtk::EventSequenceState::Claimed);
                view.begin_pinch();
            }
        ));
        pinch.connect_scale_changed(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, delta| view.pinch_scale(pinch_focus(g), delta)
        ));
        pinch.connect_end(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _| view.end_pinch(pinch_focus(g))
        ));
        self.canvas.add_controller(pinch);
        let pdf_pinch = gtk::GestureZoom::new();
        pdf_pinch.set_propagation_phase(gtk::PropagationPhase::Capture);
        pdf_pinch.connect_begin(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _| {
                let _ = g.set_state(gtk::EventSequenceState::Claimed);
                view.begin_pinch();
            }
        ));
        pdf_pinch.connect_scale_changed(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, delta| view.pinch_scale(pinch_focus(g), delta)
        ));
        pdf_pinch.connect_end(clone!(
            #[weak(rename_to = view)]
            self,
            move |g, _| view.end_pinch(pinch_focus(g))
        ));
        self.pages_box.add_controller(pdf_pinch);
        // Stacked pages have no drag. A double-click uses the same path as
        // the canvas. It does not claim, so scroll panning and pinch stay free.
        let pages_click = gtk::GestureClick::new();
        pages_click.set_button(gdk::BUTTON_PRIMARY);
        pages_click.set_propagation_phase(gtk::PropagationPhase::Capture);
        pages_click.connect_pressed(clone!(
            #[weak(rename_to = view)]
            self,
            move |gesture, n_press, x, y| {
                view.note_link_press(n_press, x, y);
                if n_press == 2 {
                    view.on_pages_double(gesture, x, y);
                }
            }
        ));
        pages_click.connect_released(clone!(
            #[weak(rename_to = view)]
            self,
            move |_gesture, n_press, x, y| view.release_link(true, n_press, x, y)
        ));
        self.pages_box.add_controller(pages_click);
        let page_motion = gtk::EventControllerMotion::new();
        page_motion.connect_motion(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, x, y| view.hover_link(true, x, y)
        ));
        page_motion.connect_leave(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.clear_link_hover(true)
        ));
        self.pages_box.add_controller(page_motion);
        let canvas_motion = gtk::EventControllerMotion::new();
        canvas_motion.connect_motion(clone!(
            #[weak(rename_to = view)]
            self,
            move |_, x, y| view.hover_link(false, x, y)
        ));
        canvas_motion.connect_leave(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.clear_link_hover(false)
        ));
        self.canvas.add_controller(canvas_motion);
        let keys = gtk::EventControllerKey::new();
        keys.connect_key_pressed(clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::Propagation::Proceed,
            move |_, key, _, mods| {
                let mods = shortcut_mods(mods);
                if view.on_link_key(key, mods) {
                    return glib::Propagation::Stop;
                }
                match (mods, key) {
                    (_, gdk::Key::Page_Up | gdk::Key::KP_Page_Up) => {
                        view.turn_page(false);
                        glib::Propagation::Stop
                    }
                    (_, gdk::Key::Page_Down | gdk::Key::KP_Page_Down) => {
                        view.turn_page(true);
                        glib::Propagation::Stop
                    }
                    (mods, gdk::Key::plus | gdk::Key::equal | gdk::Key::KP_Add)
                        if zoom_chord(mods) =>
                    {
                        view.step_zoom(1, None);
                        glib::Propagation::Stop
                    }
                    (mods, gdk::Key::minus | gdk::Key::KP_Subtract) if zoom_chord(mods) => {
                        view.step_zoom(-1, None);
                        glib::Propagation::Stop
                    }
                    (mods, gdk::Key::_0 | gdk::Key::KP_0)
                        if mods == gdk::ModifierType::CONTROL_MASK =>
                    {
                        view.zoom_to_actual();
                        glib::Propagation::Stop
                    }
                    (mods, gdk::Key::_9 | gdk::Key::KP_9)
                        if mods == gdk::ModifierType::CONTROL_MASK =>
                    {
                        view.apply_fit();
                        glib::Propagation::Stop
                    }
                    (mods, gdk::Key::_0 | gdk::Key::KP_0) if mods.is_empty() => {
                        view.apply_fit();
                        glib::Propagation::Stop
                    }
                    _ => glib::Propagation::Proceed,
                }
            }
        ));
        self.root.add_controller(keys);
        self.root.set_focusable(true);
        self.zoom_label.connect_realize(lock_zoom_label_width);
        {
            let view = self.downgrade();
            self.canvas.set_resized(Rc::new(move |_width, _height| {
                let Some(view) = view.upgrade() else {
                    return;
                };
                if !view.is_pdf_stack() {
                    view.queue_chrome_sync();
                }
            }));
        }
        self.scroll.hadjustment().connect_notify_local(
            Some("page-size"),
            clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| view.on_pdf_viewport()
            ),
        );
        self.scroll.vadjustment().connect_value_changed(clone!(
            #[weak(rename_to = view)]
            self,
            move |_| view.on_scroll()
        ));
        self.scroll.vadjustment().connect_notify_local(
            Some("page-size"),
            clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| view.on_pdf_viewport()
            ),
        );
        self.scroll.vadjustment().connect_notify_local(
            Some("upper"),
            clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| view.flush_pending_scroll()
            ),
        );
        self.scroll.hadjustment().connect_notify_local(
            Some("upper"),
            clone!(
                #[weak(rename_to = view)]
                self,
                move |_, _| view.flush_pending_scroll()
            ),
        );
    }

    pub fn clear(&self) {
        self.dismiss_links();
        super::previewers::raster::cancel(self);
        svg_preview::cancel(self);
        self.chrome.set_visible(true);
        self.stack.set_visible_child_name("image");
        self.gen.set(self.gen.get().wrapping_add(1));
        self.reset_pdf_sharp();
        self.bytes.replace(None);
        self.kind.set(None);
        self.page.set(0);
        self.pages.set(0);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.zoom_mode.set(ZoomMode::Scale);
        self.pdf.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.canvas.set_texture(None);
        self.canvas.clear_tile();
        self.canvas.set_view(MediaLayout::Fit, 1.0, 0.0, 0.0);
        self.clear_pages();
        self.clear_measure();
        self.install_zoom_menu();
        self.sync_chrome();
    }

    #[must_use]
    pub fn same_bytes(&self, bytes: &[u8]) -> bool {
        self.bytes.borrow().as_deref() == Some(bytes)
    }

    /// Search preview must not publish a natural size through this scroll.
    pub(crate) fn quiet_natural_size(&self) {
        self.scroll.set_propagate_natural_width(false);
        self.scroll.set_propagate_natural_height(false);
    }

    pub fn show(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        self.dismiss_links();
        super::previewers::raster::cancel(self);
        svg_preview::cancel(self);
        match kind {
            PreviewKind::Pdf => self.show_pdf(bytes),
            PreviewKind::Raster => super::previewers::raster::open(self, bytes),
            PreviewKind::Svg => svg_preview::open(self, bytes),
        }
    }

    pub(crate) fn begin_still_image(&self, kind: PreviewKind, bytes: &[u8]) -> u32 {
        self.chrome.set_visible(true);
        let gen = self.gen.get().wrapping_add(1);
        self.gen.set(gen);
        self.reset_pdf_sharp();
        self.bytes.replace(Some(Arc::<[u8]>::from(bytes)));
        self.kind.set(Some(kind));
        self.page.set(0);
        self.pages.set(1);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.zoom_mode.set(ZoomMode::FitPage);
        self.pdf.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.clear_measure();
        self.stack.set_visible_child_name("image");
        self.clear_pages();
        self.canvas.set_texture(None);
        gen
    }

    pub(crate) fn finish_still_image(&self, texture: gdk::Texture) {
        self.sync_pdf_canvas_content();
        self.textures.replace(vec![Some(texture.clone())]);
        self.canvas.set_texture(Some(texture));
        self.canvas.set_view(MediaLayout::Fit, 1.0, 0.0, 0.0);
        self.set_canvas_cursor(false);
        self.sync_chrome();
        self.install_zoom_menu();
    }

    pub(crate) fn present_raster_limit(&self) {
        self.limit.present(self);
    }

    /// Shared chrome for the too-large page. Stack, canvas, and zoom stay here.
    pub(crate) fn show_raster_limit(&self) {
        self.gen.set(self.gen.get().wrapping_add(1));
        self.reset_pdf_sharp();
        self.bytes.replace(None);
        self.kind.set(Some(PreviewKind::Raster));
        self.page.set(0);
        self.pages.set(1);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.zoom_mode.set(ZoomMode::FitPage);
        self.pdf.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.canvas.set_texture(None);
        self.clear_pages();
        self.stack.set_visible_child_name("limit");
        self.chrome.set_visible(false);
        self.install_zoom_menu();
        self.sync_chrome();
    }

    pub(crate) fn paint_svg_image(
        &self,
        gen: u32,
        width: u32,
        height: u32,
        rgba: &[u8],
        factor: f64,
    ) {
        if self.gen.get() != gen {
            return;
        }
        let factor = if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        };
        self.raster_factor.set(factor);
        self.paint_raster_image(gen, width, height, rgba);
    }

    pub(crate) fn paint_raster_image(&self, gen: u32, width: u32, height: u32, rgba: &[u8]) {
        if self.gen.get() != gen {
            return;
        }
        let Some(texture) = paint::texture_from_rgba(width, height, rgba) else {
            return;
        };
        #[cfg(test)]
        self.jobs.record(gen);
        self.finish_still_image(texture);
    }

    pub(crate) fn note_raster_target(&self, root: Option<&Path>, rel: Option<&Path>) {
        self.limit.note(root, rel);
    }

    #[must_use]
    pub(crate) fn raster_generation(&self) -> u32 {
        self.gen.get()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn raster_factor(&self) -> f64 {
        self.raster_factor.get()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn raster_limit_visible(&self) -> bool {
        self.stack.visible_child_name().as_deref() == Some("limit")
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn raster_pixel0(&self) -> Option<[u8; 4]> {
        let texture = self.textures.borrow().first().cloned().flatten()?;
        let mut downloader = gdk::TextureDownloader::new(&texture);
        downloader.set_format(gdk::MemoryFormat::R8g8b8a8);
        let (bytes, _) = downloader.download_bytes();
        let pixel = bytes.as_ref().get(..4)?;
        Some([pixel[0], pixel[1], pixel[2], pixel[3]])
    }

    pub(crate) fn clear_pages(&self) {
        while let Some(child) = self.pages_box.first_child() {
            self.pages_box.remove(&child);
        }
        self.pictures.borrow_mut().clear();
        self.tiles.borrow_mut().clear();
        self.textures.borrow_mut().clear();
        self.pdf.page_layout.borrow_mut().clear();
        self.pdf.page_pts.borrow_mut().clear();
        self.pdf.shown_step.borrow_mut().clear();
        self.pdf.shown_tile.borrow_mut().clear();
        self.pdf.link_rings.borrow_mut().clear();
        self.pdf.link_focus.set(None);
    }

    pub(crate) fn build_pages(&self, count: u32) {
        self.clear_pages();
        let n = count.max(1) as usize;
        let mut pictures = Vec::with_capacity(n);
        let mut tiles = Vec::with_capacity(n);
        let mut textures = Vec::with_capacity(n);
        for _ in 0..n {
            let picture = paint::media_picture();
            picture.set_hexpand(false);
            picture.set_vexpand(false);
            picture.set_halign(gtk::Align::Center);
            picture.set_valign(gtk::Align::Start);
            let tile = gtk::Picture::new();
            tile.set_can_target(false);
            tile.set_focusable(false);
            tile.set_visible(false);
            tile.set_can_shrink(true);
            tile.set_content_fit(gtk::ContentFit::Fill);
            tile.set_halign(gtk::Align::Start);
            tile.set_valign(gtk::Align::Start);
            tile.set_hexpand(false);
            tile.set_vexpand(false);
            let overlay = gtk::Overlay::new();
            overlay.set_child(Some(&picture));
            overlay.add_overlay(&tile);
            let fixed = gtk::Fixed::new();
            fixed.set_can_target(false);
            overlay.add_overlay(&fixed);
            self.pdf.link_rings.borrow_mut().push(fixed);
            overlay.set_halign(gtk::Align::Center);
            overlay.set_valign(gtk::Align::Start);
            overlay.set_hexpand(false);
            overlay.set_vexpand(false);
            self.pages_box.append(&overlay);
            pictures.push(picture);
            tiles.push(tile);
            textures.push(None);
        }
        self.pictures.replace(pictures);
        self.tiles.replace(tiles);
        self.textures.replace(textures);
    }

    pub(crate) fn raster_page(&self, index: u32) -> bool {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return false;
        }
        self.ensure_link_page(index);
        let bytes = self.bytes.borrow();
        let Some(bytes) = bytes.as_deref() else {
            return false;
        };
        let i = index as usize;
        {
            let textures = self.textures.borrow();
            if textures.get(i).is_some_and(Option::is_some) {
                return true;
            }
        }
        let Some(raster) = pdf::page_texture_at(bytes, index, 96.0 / 72.0) else {
            return false;
        };
        self.note_page_layout(index, raster.width_pt, raster.height_pt);
        if self
            .pdf
            .shown_step
            .borrow()
            .get(i)
            .copied()
            .flatten()
            .is_none()
        {
            self.set_shown_step(index, Some(0));
        }
        let Some(texture) = pdf_texture::texture_from_raster(&raster) else {
            return false;
        };
        let pictures = self.pictures.borrow();
        if let Some(picture) = pictures.get(i) {
            paint::set_media_texture(picture, &texture);
        }
        drop(pictures);
        if let Some(slot) = self.textures.borrow_mut().get_mut(i) {
            *slot = Some(texture);
        }
        true
    }

    pub(crate) fn viewport(&self) -> (f64, f64) {
        if self.is_pdf_stack() {
            (
                f64::from(self.scroll.width().max(1)),
                f64::from(self.scroll.height().max(1)),
            )
        } else {
            self.canvas.viewport()
        }
    }

    pub(crate) fn first_tex_size(&self) -> Option<(f64, f64)> {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            if let Some(size) = self.tex_size_at(0) {
                return Some(size);
            }
        }
        self.texture_px_any()
    }

    pub(crate) fn tex_size_at(&self, index: usize) -> Option<(f64, f64)> {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            let known = self.pdf.page_layout.borrow().get(index).copied().flatten();
            if let Some(size) = known {
                return Some(size);
            }
            if index == 0 {
                let (w, h) = self.pdf.page_pt.get();
                if let Some((pw, ph)) = media::pdf_page_pixel_size(w, h) {
                    return Some((f64::from(pw), f64::from(ph)));
                }
            }
        }
        self.texture_px(index)
    }

    pub(crate) fn texture_px(&self, index: usize) -> Option<(f64, f64)> {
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

    pub(crate) fn texture_px_any(&self) -> Option<(f64, f64)> {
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

    /// Pixel size of the texture on screen, not the logical page size.
    #[cfg(test)]
    pub(crate) fn shown_texture_px(&self, index: usize) -> Option<(i32, i32)> {
        let textures = self.textures.borrow();
        let tex = textures.get(index)?.as_ref()?;
        let w = tex.intrinsic_width();
        let h = tex.intrinsic_height();
        if w <= 0 || h <= 0 {
            None
        } else {
            Some((w, h))
        }
    }

    pub(crate) fn fit_scale(&self) -> f64 {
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

    pub(crate) fn displayed_scale(&self) -> f64 {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            match self.zoom_mode.get() {
                ZoomMode::Automatic => return self.automatic_pdf_scale(),
                ZoomMode::FitWidth => return self.pdf_width_scale(),
                ZoomMode::FitPage => return self.page_contain_scale(),
                ZoomMode::Scale => {}
            }
        }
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

    pub(crate) fn pointer_focus(&self, ctl: &impl IsA<gtk::EventController>) -> Option<(f64, f64)> {
        let widget = ctl.widget()?;
        let event = ctl.current_event()?;
        let (x, y) = event.position()?;
        let p = gtk::graphene::Point::new(x as f32, y as f32);
        let target: &gtk::Widget = if self.is_pdf_stack() {
            self.pages_box.upcast_ref()
        } else {
            self.canvas.upcast_ref()
        };
        let out = widget.compute_point(target, &p)?;
        Some((f64::from(out.x()), f64::from(out.y())))
    }

    pub(crate) fn begin_pinch(&self) {
        self.cancel_link_pending();
        self.stop_kinetic();
        self.dragging.set(false);
        self.zoom_mode.set(ZoomMode::Scale);
        self.pinching.set(true);
        if self.is_pdf_stack() {
            self.scroll.set_kinetic_scrolling(false);
        }
        let from_fill = self.layout.get() == MediaLayout::Fill;
        let s = self.displayed_scale();
        self.pinch_base.set(s);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(s);
        if self.is_pdf_stack() {
            self.apply_pdf_layout(false, None, s);
        } else {
            let (px, py) = if from_fill {
                if let Some((tw, th)) = self.first_tex_size() {
                    let (vw, vh) = self.viewport();
                    (image_center_pan(tw, vw, s), image_center_pan(th, vh, s))
                } else {
                    (0.0, 0.0)
                }
            } else {
                self.canvas.pan()
            };
            self.canvas.set_view(MediaLayout::Zoom, s, px, py);
        }
        self.sync_chrome();
    }

    pub(crate) fn pinch_scale(&self, focus: Option<(f64, f64)>, delta: f64) {
        let old = self.displayed_scale();
        let min = self.zoom_min_scale();
        let z = pinch_apply_clamped(self.pinch_base.get(), delta, min);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        self.refresh_view(false, focus, old);
    }

    pub(crate) fn end_pinch(&self, focus: Option<(f64, f64)>) {
        self.pinching.set(false);
        if self.is_pdf_stack() {
            self.scroll.set_kinetic_scrolling(true);
        }
        if self.kind.get() == Some(PreviewKind::Pdf) {
            let fit = self.pdf_width_scale();
            if (self.zoom.get() - fit).abs() <= 0.02 {
                let old = self.displayed_scale();
                self.zoom_mode.set(ZoomMode::FitWidth);
                self.layout.set(MediaLayout::Zoom);
                self.zoom.set(fit);
                self.refresh_view(false, focus, old);
            }
            self.queue_neighbors();
            self.schedule_pdf_sharp();
            return;
        }
        let fit = self.fit_scale();
        if self.zoom.get() <= fit + 0.02 {
            let old = self.displayed_scale();
            self.zoom_mode.set(self.today_fit_mode());
            self.layout.set(MediaLayout::Fit);
            self.zoom.set(fit);
            self.refresh_view(false, focus, old);
        }
        self.queue_neighbors();
        self.schedule_pdf_sharp();
    }

    pub(crate) fn multiply_zoom(&self, multiplier: f64, focus: Option<(f64, f64)>) {
        if !multiplier.is_finite() || (multiplier - 1.0).abs() < 1e-9 {
            return;
        }
        self.zoom_mode.set(ZoomMode::Scale);
        let old = self.displayed_scale();
        let min = self.zoom_min_scale();
        let z = pinch_apply_clamped(old, multiplier, min);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        self.refresh_view(false, focus, old);
    }

    /// One ladder step. `focus` is none at the view centre. A step is a plain
    /// scale: it leaves Automatic and the fit modes, and asks for a sharp pass.
    /// At either end, or when the next step would leave the zoom range, it
    /// does nothing.
    pub(crate) fn step_zoom(&self, dir: i32, focus: Option<(f64, f64)>) {
        if self.first_tex_size().is_none() {
            return;
        }
        let shown = self.shown_zoom_percent();
        let factor = self.percent_factor();
        if at_ladder_limit(shown, dir, factor) {
            return;
        }
        let Some(step) = ladder_step(shown, dir) else {
            return;
        };
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::Scale);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(self.zoom_for_percent(f64::from(step)));
        self.refresh_view(false, focus, old);
    }

    pub(crate) fn on_canvas_double(&self, gesture: &gtk::GestureClick, x: f64, y: f64) {
        if self.pinching.get() {
            return;
        }
        let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
        let touch = source_is_touch(gesture.current_event_device().map(|device| device.source()));
        self.on_double(touch, Some((x, y)));
    }

    /// Pages-box coordinates are inside the scrolled child. The focus point
    /// adds the scroll offset so the tap stays put in the viewport.
    pub(crate) fn on_pages_double(&self, gesture: &gtk::GestureClick, x: f64, y: f64) {
        if self.pinching.get() {
            return;
        }
        let touch = source_is_touch(gesture.current_event_device().map(|device| device.source()));
        self.on_double(touch, Some(self.pages_double_focus(x, y)));
    }

    pub(crate) fn pages_double_focus(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x + self.scroll.hadjustment().value(),
            y + self.scroll.vadjustment().value(),
        )
    }

    /// Touch zooms in one step about `at`, or returns to fit at the top.
    /// A mouse double-click keeps the image toggle and the PDF Fit Width.
    pub(crate) fn on_double(&self, touch: bool, at: Option<(f64, f64)>) {
        if self.pinching.get() {
            return;
        }
        if !touch {
            self.on_canvas_double_click();
            return;
        }
        let shown = self.shown_zoom_percent();
        if at_ladder_limit(shown, 1, self.percent_factor()) {
            if self.kind.get() == Some(PreviewKind::Pdf) {
                self.apply_pdf_page_width();
            } else {
                self.apply_fit();
            }
            return;
        }
        self.step_zoom(1, at);
    }

    pub(crate) fn pan_max(&self) -> Option<(f64, f64)> {
        if self.layout.get() != MediaLayout::Zoom {
            return None;
        }
        let (tw, th) = self.first_tex_size()?;
        let (vw, vh) = self.viewport();
        let z = self.zoom.get();
        Some(((tw * z - vw).max(0.0), (th * z - vh).max(0.0)))
    }

    pub(crate) fn can_pan(&self) -> bool {
        self.pan_max().is_some_and(|(mx, my)| mx > 0.0 || my > 0.0)
    }

    pub(crate) fn set_pan(&self, px: f64, py: f64) {
        let Some((max_x, max_y)) = self.pan_max() else {
            return;
        };
        let z = self.zoom.get();
        self.canvas.set_view(
            MediaLayout::Zoom,
            z,
            px.clamp(0.0, max_x),
            py.clamp(0.0, max_y),
        );
    }

    pub(crate) fn pan_image(&self, dx: f64, dy: f64) {
        self.stop_kinetic();
        let (px, py) = self.canvas.pan();
        self.set_pan(px + dx, py + dy);
    }

    pub(crate) fn pan_surface(&self, dx: f64, dy: f64) {
        let now = glib::monotonic_time();
        if !self.scroll_panning.get() {
            self.stop_kinetic();
            self.scroll_panning.set(true);
            let (px, py) = self.canvas.pan();
            self.drag_last_x.set(px);
            self.drag_last_y.set(py);
            self.drag_last_t.set(now);
        }
        let (px, py) = self.canvas.pan();
        self.set_pan(px + dx, py + dy);
        let (px, py) = self.canvas.pan();
        let dt_us = now - self.drag_last_t.get();
        if dt_us > 0 {
            let dt_ms = dt_us as f64 / 1000.0;
            self.kinetic_vx
                .set(kinetic_clamp_vel((px - self.drag_last_x.get()) / dt_ms));
            self.kinetic_vy
                .set(kinetic_clamp_vel((py - self.drag_last_y.get()) / dt_ms));
        }
        self.drag_last_x.set(px);
        self.drag_last_y.set(py);
        self.drag_last_t.set(now);
    }

    pub(crate) fn finish_surface_pan(&self) {
        if !self.scroll_panning.get() && !self.last_scroll_surface.get() {
            return;
        }
        self.scroll_panning.set(false);
        self.last_scroll_surface.set(false);
        let age_us = glib::monotonic_time() - self.drag_last_t.get();
        if age_us < 80_000 {
            self.start_kinetic(self.kinetic_vx.get(), self.kinetic_vy.get());
        }
    }

    pub(crate) fn stop_kinetic(&self) {
        self.kinetic_ticking.set(false);
        self.kinetic_vx.set(0.0);
        self.kinetic_vy.set(0.0);
        self.kinetic_t.set(0);
        self.scroll_panning.set(false);
        self.last_scroll_surface.set(false);
    }

    pub(crate) fn start_kinetic(&self, vx: f64, vy: f64) {
        if self.pinching.get() || self.dragging.get() || !self.can_pan() {
            return;
        }
        if !vx.is_finite() || !vy.is_finite() {
            return;
        }
        let vx = kinetic_clamp_vel(vx);
        let vy = kinetic_clamp_vel(vy);
        if vx.abs() < super::view::KINETIC_STOP_PX_MS && vy.abs() < super::view::KINETIC_STOP_PX_MS
        {
            return;
        }
        self.kinetic_vx.set(vx);
        self.kinetic_vy.set(vy);
        self.kinetic_t.set(0);
        if self.kinetic_ticking.get() {
            return;
        }
        self.kinetic_ticking.set(true);
        self.canvas.add_tick_callback(clone!(
            #[weak(rename_to = view)]
            self,
            #[upgrade_or]
            glib::ControlFlow::Break,
            move |_, clock| view.on_kinetic_tick(clock)
        ));
    }

    pub(crate) fn on_kinetic_tick(&self, clock: &gdk::FrameClock) -> glib::ControlFlow {
        if !self.kinetic_ticking.get() || self.pinching.get() || self.dragging.get() {
            self.stop_kinetic();
            return glib::ControlFlow::Break;
        }
        let Some((max_x, max_y)) = self.pan_max() else {
            self.stop_kinetic();
            self.set_canvas_cursor(false);
            return glib::ControlFlow::Break;
        };
        let t = clock.frame_time();
        let last = self.kinetic_t.get();
        self.kinetic_t.set(t);
        if last == 0 {
            return glib::ControlFlow::Continue;
        }
        let dt_s = ((t - last) as f64 / 1_000_000.0).clamp(0.0, 0.05);
        let (px, py) = self.canvas.pan();
        let (px, vx, mx) = kinetic_step(px, self.kinetic_vx.get(), dt_s, max_x);
        let (py, vy, my) = kinetic_step(py, self.kinetic_vy.get(), dt_s, max_y);
        self.kinetic_vx.set(vx);
        self.kinetic_vy.set(vy);
        self.set_pan(px, py);
        if mx || my {
            glib::ControlFlow::Continue
        } else {
            self.stop_kinetic();
            glib::ControlFlow::Break
        }
    }

    pub(crate) fn set_canvas_cursor(&self, grabbing: bool) {
        if self.measure_on.get() {
            self.canvas
                .set_cursor(gdk::Cursor::from_name(self.measure_cursor_name(), None).as_ref());
            return;
        }
        if self.is_pdf_stack() {
            return;
        }
        if self.pdf.link_hover.get() && !grabbing {
            self.canvas.set_cursor(link_review::hand_cursor().as_ref());
            return;
        }
        let name = if grabbing && self.can_pan() {
            "grabbing"
        } else if self.can_pan() {
            "grab"
        } else {
            self.canvas.set_cursor(None::<&gdk::Cursor>);
            return;
        };
        self.canvas
            .set_cursor(gdk::Cursor::from_name(name, None).as_ref());
    }

    pub(crate) fn refresh_view(&self, reset: bool, focus: Option<(f64, f64)>, old_scale: f64) {
        if self.is_pdf_stack() {
            self.apply_pdf_layout(reset, focus, old_scale);
        } else {
            self.apply_image(reset, focus, old_scale);
        }
        self.sync_link_chrome();
        self.sync_measure_label();
    }

    pub(crate) fn apply_image(&self, reset: bool, focus: Option<(f64, f64)>, old_scale: f64) {
        self.stop_kinetic();
        let layout = self.layout.get();
        let z = self.displayed_scale();
        if layout != MediaLayout::Zoom || reset {
            self.canvas.set_view(layout, z, 0.0, 0.0);
            self.set_canvas_cursor(false);
            self.sync_chrome();
            self.note_pdf_zoom_idle();
            return;
        }
        let Some((tw, th)) = self.first_tex_size() else {
            self.paint_image();
            self.sync_chrome();
            self.note_pdf_zoom_idle();
            return;
        };
        let (vw, vh) = self.viewport();
        let (cx, cy) = focus.unwrap_or((vw * 0.5, vh * 0.5));
        let (px, py) = self.canvas.pan();
        let old = if old_scale.is_finite() && old_scale > 0.0 {
            old_scale
        } else {
            z
        };
        let px = image_zoom_pan(tw, vw, old, z, px, cx);
        let py = image_zoom_pan(th, vh, old, z, py, cy);
        self.canvas.set_view(layout, z, px, py);
        self.set_canvas_cursor(self.dragging.get());
        self.sync_chrome();
        self.note_pdf_zoom_idle();
    }

    pub(crate) fn paint_image(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) && self.pdf_mode_tracks_viewport() {
            if !self.viewport_width_ready() {
                return;
            }
            let z = self.scale_for_pdf_mode();
            self.layout.set(MediaLayout::Zoom);
            self.zoom.set(z);
            let (px, py) = self.canvas.pan();
            self.canvas.set_view(MediaLayout::Zoom, z, px, py);
            self.set_canvas_cursor(self.dragging.get());
            self.sync_chrome();
            self.schedule_pdf_sharp();
            return;
        }
        if self.zoom_mode.get() == ZoomMode::FitWidth && self.kind.get() != Some(PreviewKind::Pdf) {
            self.layout.set(MediaLayout::Zoom);
            self.zoom.set(self.image_width_scale());
            self.center_image_pan();
            self.set_canvas_cursor(self.dragging.get());
            self.sync_chrome();
            return;
        }
        let layout = self.layout.get();
        let z = self.displayed_scale();
        if layout == MediaLayout::Zoom {
            let Some((tw, th)) = self.first_tex_size() else {
                self.canvas.set_view(layout, z, 0.0, 0.0);
                return;
            };
            let (vw, vh) = self.viewport();
            let (px, py) = self.canvas.pan();
            let max_x = (tw * z - vw).max(0.0);
            let max_y = (th * z - vh).max(0.0);
            self.canvas
                .set_view(layout, z, px.clamp(0.0, max_x), py.clamp(0.0, max_y));
        } else {
            self.canvas.set_view(layout, z, 0.0, 0.0);
        }
        self.set_canvas_cursor(self.dragging.get());
        self.sync_chrome();
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.schedule_pdf_sharp();
        }
    }

    pub(crate) fn flush_pending_scroll(&self) {
        if self.syncing.get() || !self.is_pdf_stack() {
            return;
        }
        let Some((x, y)) = self.pending_scroll.take() else {
            return;
        };
        let hadj = self.scroll.hadjustment();
        let vadj = self.scroll.vadjustment();
        hadj.set_value(clamp_scroll(x, hadj.upper(), hadj.page_size()));
        vadj.set_value(clamp_scroll(y, vadj.upper(), vadj.page_size()));
    }

    pub(crate) fn content_size(&self, zoom: f64) -> (f64, f64) {
        let Some((tw, th)) = self.first_tex_size() else {
            return (1.0, 1.0);
        };
        let width = self.max_tex_width().unwrap_or(tw);
        let n = self.pages.get().max(1);
        (width * zoom, content_height(th, n, zoom, PAGE_GAP))
    }

    pub(crate) fn max_tex_width(&self) -> Option<f64> {
        let n = self.pages.get().max(1) as usize;
        let mut best: Option<f64> = None;
        for i in 0..n {
            let Some((w, _)) = self.tex_size_at(i) else {
                continue;
            };
            best = Some(best.map_or(w, |have| have.max(w)));
        }
        best
    }

    /// Width notifies can run before the allocation settles. One idle read
    /// picks up the size Fit and the PDF percent actually use.
    pub(crate) fn queue_chrome_sync(&self) {
        if self.chrome_queued.get() {
            return;
        }
        self.chrome_queued.set(true);
        let view = self.clone();
        glib::idle_add_local_once(move || {
            view.chrome_queued.set(false);
            if view.is_pdf_stack() {
                view.on_pdf_viewport();
            } else {
                view.paint_image();
            }
        });
    }

    pub(crate) fn install_zoom_menu(&self) {
        let pdf = self.kind.get() == Some(PreviewKind::Pdf);
        if self.zoom_menu_has_automatic.replace(pdf) != pdf {
            self.zoom_menu.set_menu_model(Some(&zoom_preset_menu(pdf)));
        }
    }

    pub(crate) fn sync_chrome(&self) {
        let layout = self.layout.get();
        let pdf = self.kind.get() == Some(PreviewKind::Pdf);
        self.fit.set_active(if pdf {
            self.zoom_mode.get() == ZoomMode::FitWidth
        } else {
            layout == MediaLayout::Fit
        });
        self.fill.set_active(layout == MediaLayout::Fill);
        self.actual.set_active(self.at_shown_actual());
        let kind = self.kind.get().unwrap_or(PreviewKind::Raster);
        let pages = self.pages.get();
        let index = self.page.get();
        let pdf = pdf_chrome_visible(kind, pages);
        self.page_box.set_visible(pdf);
        self.page_label.set_label(&page_label(index, pages));
        self.page_prev.set_sensitive(page_can_prev(index));
        self.page_next.set_sensitive(page_can_next(index, pages));
        let has_texture = self.textures.borrow().iter().any(Option::is_some);
        let has_pdf_size =
            self.kind.get() == Some(PreviewKind::Pdf) && self.first_tex_size().is_some();
        let has = has_texture || has_pdf_size;
        self.fit.set_sensitive(has);
        self.fill.set_sensitive(has);
        self.actual.set_sensitive(has);
        let shown = self.shown_zoom_percent();
        let factor = self.percent_factor();
        let in_limit = !has || at_ladder_limit(shown, 1, factor);
        let out_limit = !has || at_ladder_limit(shown, -1, factor);
        self.zoom_in.set_sensitive(!in_limit);
        self.zoom_out.set_sensitive(!out_limit);
        self.zoom_menu.set_sensitive(has);
        set_access_label(&self.zoom_in, &zoom_step_access(has, true, shown, factor));
        set_access_label(&self.zoom_out, &zoom_step_access(has, false, shown, factor));
        let (text, access, dim) = if has {
            let pct = self.current_zoom_percent();
            (format!("{pct}%"), format!("Zoom {pct}%"), false)
        } else {
            ("–%".to_string(), "Zoom –%".to_string(), true)
        };
        self.zoom_label.set_label(&text);
        self.zoom_label
            .update_property(&[gtk::accessible::Property::Label(access.as_str())]);
        self.zoom_menu
            .update_property(&[gtk::accessible::Property::Label(access.as_str())]);
        if dim {
            self.zoom_label.add_css_class("dim-label");
        } else {
            self.zoom_label.remove_css_class("dim-label");
        }
        let state = self.zoom_menu_state(has);
        let current = self
            .zoom_action
            .state()
            .and_then(|value| value.str().map(str::to_string))
            .unwrap_or_default();
        if current != state {
            self.zoom_action.set_state(&state.to_variant());
        }
    }

    pub(crate) fn zoom_menu_state(&self, has: bool) -> String {
        if !has {
            return String::new();
        }
        match self.zoom_mode.get() {
            ZoomMode::Automatic => "auto".to_string(),
            ZoomMode::FitWidth => "fit-width".to_string(),
            ZoomMode::FitPage => "fit-page".to_string(),
            ZoomMode::Scale => preset_state_for_percent(self.current_zoom_percent()),
        }
    }

    pub(crate) fn today_fit_mode(&self) -> ZoomMode {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            ZoomMode::FitWidth
        } else {
            ZoomMode::FitPage
        }
    }

    /// Whole page in the viewport. May be larger than actual size.
    pub(crate) fn page_contain_scale(&self) -> f64 {
        let Some((tw, th)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, vh) = self.viewport();
        contain_scale(tw, th, vw, vh)
    }

    /// Image width fits the viewport. Does not upscale.
    pub(crate) fn image_width_scale(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, _) = self.viewport();
        stack_fit_scale(tw, vw).min(1.0)
    }

    pub(crate) fn display_scale(&self) -> f64 {
        let factor = self.root.scale_factor();
        if factor > 0 {
            f64::from(factor)
        } else {
            1.0
        }
    }

    /// Shown scale. Tests compare it with [`Self::automatic_pdf_scale`].
    #[cfg(test)]
    pub(crate) fn displayed_scale_for_test(&self) -> f64 {
        self.displayed_scale()
    }

    /// Viewport width the automatic size uses. Zero before the first allocate.
    #[cfg(test)]
    pub(crate) fn viewport_width_for_test(&self) -> i32 {
        if self.is_pdf_stack() {
            self.scroll.width()
        } else {
            self.canvas.width()
        }
    }

    /// True while the PDF zoom menu is on Automatic.
    #[cfg(test)]
    pub(crate) fn automatic_for_test(&self) -> bool {
        self.zoom_mode.get() == ZoomMode::Automatic
    }

    /// Open file is a PDF. The header gear uses this.
    pub(crate) fn is_open_pdf(&self) -> bool {
        self.kind.get() == Some(PreviewKind::Pdf)
    }

    /// A first paint can report width 1. That is not a real viewport.
    pub(crate) fn viewport_width_ready(&self) -> bool {
        let width = if self.is_pdf_stack() {
            self.scroll.width()
        } else {
            self.canvas.width()
        };
        width > 1
    }

    pub(crate) fn zoom_min_scale(&self) -> f64 {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            ZOOM_MIN
        } else {
            self.fit_scale()
        }
    }

    pub(crate) fn center_image_pan(&self) {
        let Some((tw, th)) = self.first_tex_size() else {
            return;
        };
        let (vw, vh) = self.viewport();
        let z = self.displayed_scale();
        self.canvas.set_view(
            MediaLayout::Zoom,
            z,
            image_center_pan(tw, vw, z),
            image_center_pan(th, vh, z),
        );
    }

    pub(crate) fn apply_zoom_menu(&self, choice: &str) {
        if choice == "1" {
            self.zoom_to_actual();
            return;
        }
        if let Some(factor) = preset_zoom_factor(choice) {
            self.apply_preset_zoom(factor);
            return;
        }
        match choice {
            "auto" => self.apply_automatic(),
            "fit-width" => self.apply_fit_width(),
            "fit-page" => self.apply_fit_page(),
            _ => {}
        }
    }

    pub(crate) fn apply_preset_zoom(&self, factor: f64) {
        if self.first_tex_size().is_none() {
            return;
        }
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::Scale);
        let z = if self.kind.get() == Some(PreviewKind::Pdf) {
            factor * self.pdf_actual_zoom()
        } else {
            let raster = self.raster_factor.get();
            let raster = if raster.is_finite() && raster > 0.0 {
                raster
            } else {
                1.0
            };
            factor * raster
        };
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(clamp_zoom(z));
        self.refresh_view(false, None, old);
    }

    pub(crate) fn apply_fit_width(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.apply_pdf_page_width();
            return;
        }
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::FitWidth);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(self.image_width_scale());
        self.refresh_view(true, None, old);
        self.center_image_pan();
    }

    pub(crate) fn apply_fit_page(&self) {
        let old = self.displayed_scale();
        self.zoom_mode.set(ZoomMode::FitPage);
        if self.kind.get() == Some(PreviewKind::Pdf) {
            let z = self.page_contain_scale();
            self.layout.set(MediaLayout::Zoom);
            self.zoom.set(z);
            if self.is_pdf_stack() {
                self.apply_pdf_layout(false, None, old);
            } else {
                self.refresh_view(true, None, old);
            }
            return;
        }
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(self.fit_scale());
        self.refresh_view(true, None, old);
    }

    pub(crate) fn current_zoom_percent(&self) -> u32 {
        zoom_percent(self.displayed_scale(), self.percent_factor())
    }

    /// Unrounded shown percent. The ladder tolerance needs the fraction.
    pub(crate) fn shown_zoom_percent(&self) -> f64 {
        let factor = self.percent_factor();
        let shown = self.displayed_scale();
        if !shown.is_finite() || shown <= 0.0 || factor <= 0.0 {
            return 100.0;
        }
        shown / factor * 100.0
    }

    /// Zoom that shows 100%. Images use the raster factor. A PDF uses actual size.
    pub(crate) fn percent_factor(&self) -> f64 {
        let factor = if self.kind.get() == Some(PreviewKind::Pdf) {
            self.pdf_actual_zoom()
        } else {
            self.raster_factor.get()
        };
        if factor.is_finite() && factor > 0.0 {
            factor
        } else {
            1.0
        }
    }

    /// A PDF percent goes through [`pdf_zoom_for_percent`]. An image is
    /// `percent * raster_factor / 100`, then clamped.
    pub(crate) fn zoom_for_percent(&self, percent: f64) -> f64 {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            let Some((tw, _)) = self.first_tex_size() else {
                return 1.0;
            };
            let (pt_w, _) = self.page_points();
            return clamp_zoom(pdf_zoom_for_percent(
                tw,
                pt_w,
                self.display_scale(),
                percent,
            ));
        }
        image_zoom_for_percent(percent, self.raster_factor.get())
    }

    pub(crate) fn apply_fit(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.apply_pdf_page_width();
            return;
        }
        self.zoom_mode.set(self.today_fit_mode());
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(self.fit_scale());
        self.refresh_view(true, None, 1.0);
    }

    /// Images at 100% (the raster factor, Zoom layout) toggle back to Fit.
    /// Anything else, including Fit, goes to the 100% preset. A PDF chooses Fit Width.
    pub(crate) fn on_canvas_double_click(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.apply_pdf_page_width();
            return;
        }
        if self.at_raster_actual() {
            self.apply_fit();
            return;
        }
        self.apply_zoom_menu("1");
    }

    pub(crate) fn at_raster_actual(&self) -> bool {
        if self.layout.get() != MediaLayout::Zoom {
            return false;
        }
        let factor = self.raster_factor.get();
        factor.is_finite() && factor > 0.0 && (self.zoom.get() - factor).abs() < 0.02
    }

    /// The Actual size toggle. Zoom at the size the percent label calls 100%.
    /// Fit, Fill, Fit Width, and Fit Page keep their own button.
    fn at_shown_actual(&self) -> bool {
        if self.layout.get() != MediaLayout::Zoom {
            return false;
        }
        if matches!(self.zoom_mode.get(), ZoomMode::FitWidth | ZoomMode::FitPage) {
            return false;
        }
        (self.shown_zoom_percent() - 100.0).abs() < 0.5
    }

    /// Ctrl+0 and the 100% preset. A PDF shows actual size; an image uses its raster factor.
    pub(crate) fn zoom_to_actual(&self) {
        if self.first_tex_size().is_none() {
            return;
        }
        self.zoom_mode.set(ZoomMode::Scale);
        let old = self.displayed_scale();
        let z = if self.kind.get() == Some(PreviewKind::Pdf) {
            self.pdf_actual_zoom()
        } else {
            self.raster_factor.get()
        };
        let z = clamp_zoom(z);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        self.refresh_view(false, None, old);
    }
}

/// GTK 4.18 `bounding_box_center` calls `gdk_event_get_event_type` on a
/// null last-event (three CRITICALs). Use the last sequence point instead.
pub(crate) fn pinch_focus(g: &impl IsA<gtk::Gesture>) -> Option<(f64, f64)> {
    let g = g.as_ref();
    let seq = g.last_updated_sequence();
    let Some(ev) = g.last_event(seq.as_ref()) else {
        return g.point(seq.as_ref());
    };
    match ev.event_type() {
        gdk::EventType::TouchpadPinch
        | gdk::EventType::TouchpadSwipe
        | gdk::EventType::TouchpadHold => g.point(seq.as_ref()),
        _ => {
            let seqs = g.sequences();
            if seqs.len() >= 2 {
                let a = g.point(Some(&seqs[0]))?;
                let b = g.point(Some(&seqs[1]))?;
                Some(((a.0 + b.0) * 0.5, (a.1 + b.1) * 0.5))
            } else {
                g.point(seq.as_ref())
            }
        }
    }
}

/// Widest label is 800%. Lock that request so 25% and 100% stay put.
pub(crate) fn lock_zoom_label_width(label: &gtk::Label) {
    let saved = label.label().to_string();
    label.set_label("800%");
    let (min, natural, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
    label.set_size_request(min.max(natural).max(1), -1);
    if let Some(button) = label
        .parent()
        .and_then(|parent| parent.downcast::<gtk::MenuButton>().ok())
    {
        let (bmin, bnat, _, _) = button.measure(gtk::Orientation::Horizontal, -1);
        button.set_size_request(bmin.max(bnat).max(1), -1);
    }
    label.set_label(&saved);
}

pub(crate) fn zoom_percent_label() -> gtk::Label {
    let label = gtk::Label::builder()
        .label("–%")
        .css_classes(["media-zoom-label", "dim-label"])
        .width_chars(4)
        .max_width_chars(4)
        .xalign(0.5)
        .valign(gtk::Align::Center)
        .can_focus(false)
        .focusable(false)
        .can_target(false)
        .build();
    label.update_property(&[gtk::accessible::Property::Label("Zoom –%".into())]);
    label
}

pub(crate) fn zoom_percent_menu(label: &gtk::Label) -> gtk::MenuButton {
    let button = gtk::MenuButton::builder()
        .child(label)
        .has_frame(false)
        .always_show_arrow(false)
        .direction(gtk::ArrowType::Up)
        .css_classes(["flat", "media-zoom-menu"])
        .valign(gtk::Align::Center)
        .can_focus(true)
        .focusable(true)
        .build();
    button.set_menu_model(Some(&zoom_preset_menu(false)));
    button
}

fn image_context_menu(file_commands: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    menu.append(Some("Fit"), Some("media.image-fit"));
    menu.append(Some("Actual size"), Some("media.image-actual"));
    let tools = gio::Menu::new();
    // A plain item. A check would reserve a column and leave a gap on every row.
    tools.append(Some("Measure"), Some("media.image-measure"));
    menu.append_section(None, &tools);
    if file_commands {
        let open = gio::Menu::new();
        open.append(Some("Open"), Some("media.image-open"));
        menu.append_section(None, &open);
        let properties = gio::Menu::new();
        properties.append(Some("Properties"), Some("media.image-properties"));
        menu.append_section(None, &properties);
    }
    menu
}

fn drag_point(gesture: &gtk::GestureDrag) -> Option<(f64, f64)> {
    let (x0, y0) = gesture.start_point()?;
    let (dx, dy) = gesture.offset()?;
    Some((x0 + dx, y0 + dy))
}

pub(crate) fn zoom_preset_menu(include_automatic: bool) -> gio::Menu {
    let menu = gio::Menu::new();
    if include_automatic {
        menu.append(Some("Automatic"), Some("media.zoom::auto"));
    }
    menu.append(Some("Fit Width"), Some("media.zoom::fit-width"));
    menu.append(Some("Fit Page"), Some("media.zoom::fit-page"));
    let presets = gio::Menu::new();
    for pct in ZOOM_MENU_PRESETS {
        let label = format!("{pct}%");
        let action = format!("media.zoom::{}", preset_zoom_token(pct));
        presets.append(Some(&label), Some(&action));
    }
    menu.append_section(None, &presets);
    menu
}

pub(crate) fn preset_zoom_token(pct: u32) -> String {
    format!("{}", f64::from(pct) / 100.0)
}

pub(crate) fn preset_zoom_factor(choice: &str) -> Option<f64> {
    let factor = choice.parse::<f64>().ok()?;
    if !factor.is_finite() || factor <= 0.0 {
        return None;
    }
    let pct = (factor * 100.0).round();
    if !(1.0..f64::from(u32::MAX)).contains(&pct) {
        return None;
    }
    let pct = pct as u32;
    if ZOOM_MENU_PRESETS.contains(&pct) {
        Some(f64::from(pct) / 100.0)
    } else {
        None
    }
}

pub(crate) fn preset_state_for_percent(pct: u32) -> String {
    if ZOOM_MENU_PRESETS.contains(&pct) {
        preset_zoom_token(pct)
    } else {
        String::new()
    }
}

pub(crate) fn zoom_step_access(has: bool, zoom_in: bool, shown: f64, factor: f64) -> String {
    if !has {
        return if zoom_in {
            "Zoom in".to_string()
        } else {
            "Zoom out".to_string()
        };
    }
    let dir = if zoom_in { 1 } else { -1 };
    if at_ladder_limit(shown, dir, factor) {
        return if zoom_in {
            "Zoom in (at maximum)".to_string()
        } else {
            "Zoom out (at minimum)".to_string()
        };
    }
    let Some(step) = ladder_step(shown, dir) else {
        return if zoom_in {
            "Zoom in (at maximum)".to_string()
        } else {
            "Zoom out (at minimum)".to_string()
        };
    };
    if zoom_in {
        format!("Zoom in to {step}%")
    } else {
        format!("Zoom out to {step}%")
    }
}

pub(crate) fn set_access_label(widget: &impl IsA<gtk::Accessible>, label: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}

/// GTK's drag threshold, in CSS pixels. Eight matches the settings default.
pub(crate) fn drag_threshold_px() -> f64 {
    gtk::Settings::default()
        .map(|settings| f64::from(settings.gtk_dnd_drag_threshold()))
        .filter(|px| px.is_finite() && *px >= 1.0)
        .unwrap_or(8.0)
}

/// A touchscreen pointer. A mouse, pen, or touchpad click stays on the mouse path.
pub(crate) fn source_is_touch(source: Option<gdk::InputSource>) -> bool {
    matches!(source, Some(gdk::InputSource::Touchscreen))
}

/// Drop Lock and Num Lock so Ctrl+0 still matches while those are on.
pub(crate) fn shortcut_mods(mods: gdk::ModifierType) -> gdk::ModifierType {
    mods & (gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::SHIFT_MASK
        | gdk::ModifierType::ALT_MASK
        | gdk::ModifierType::SUPER_MASK)
}

/// Plain, Shift, or Ctrl. Alt and Super stay with the rest of the window.
pub(crate) fn zoom_chord(mods: gdk::ModifierType) -> bool {
    !mods.contains(gdk::ModifierType::ALT_MASK) && !mods.contains(gdk::ModifierType::SUPER_MASK)
}

pub(crate) fn chrome_button(icon: &str, tooltip: &str, label: &str) -> gtk::Button {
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

pub(crate) fn chrome_toggle(icon: &str, tooltip: &str, label: &str) -> gtk::ToggleButton {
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

pub(crate) fn widget_size(widget: &impl IsA<gtk::Widget>) -> (f64, f64) {
    let widget = widget.as_ref();
    let width = widget.width();
    let height = widget.height();
    if width > 0 && height > 0 {
        (f64::from(width), f64::from(height))
    } else {
        (0.0, 0.0)
    }
}

pub(crate) fn px_rect(x: f64, y: f64, w: f64, h: f64) -> gdk::Rectangle {
    gdk::Rectangle::new(
        x.round() as i32,
        y.round() as i32,
        w.round().max(1.0) as i32,
        h.round().max(1.0) as i32,
    )
}

pub(crate) fn picture_box_rect(
    picture: &gtk::Picture,
    pages: &gtk::Widget,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
) -> Option<(f64, f64, f64, f64)> {
    let origin = picture.compute_point(pages, &gtk::graphene::Point::new(x as f32, y as f32))?;
    Some((f64::from(origin.x()), f64::from(origin.y()), w, h))
}

pub(crate) fn rect_visible(rect: Option<(f64, f64, f64, f64)>, view: (f64, f64, f64, f64)) -> bool {
    let Some((x, y, w, h)) = rect else {
        return false;
    };
    let (vx, vy, vw, vh) = view;
    x < vx + vw && x + w > vx && y < vy + vh && y + h > vy
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use super::*;
    use crate::preview::pdf_links::{self, OpenChoice};
    use crate::preview::previewers::pdf::sharp::PdfDone;
    use crate::preview::previewers::pdf::{PDF_READ_FAIL_CAP, PDF_SHARP_CACHE_MAX};
    use crate::preview::view::{
        contain_scale, content_height, image_axis_origin, image_dest_rect, pdf_automatic_zoom,
        pdf_px_per_pt, pdf_render_step, zoom_request, PdfAutomaticChoice, PAGE_GAP,
    };

    fn pump_ms(ms: u64) {
        crate::test_support::pump_for(ms);
    }

    /// Wait until the open measure has finished and the page has a size.
    /// Page points can be known first. A stack uses the scroll port.
    /// One page uses the canvas. The deadline is the shared pump guard.
    fn wait_pdf_laid_out(view: &MediaView) {
        crate::test_support::pump_until("the page is laid out", || pdf_page_is_laid_out(view));
    }

    /// True once the open measure has stored the page count and the low-res
    /// texture. `page_pt` alone is not enough: the points job sets it first.
    fn pdf_page_is_laid_out(view: &MediaView) -> bool {
        if view.pdf.open_measure.get() || view.chrome_queued.get() {
            return false;
        }
        if view.pages.get() > 1 {
            view.is_pdf_stack() && view.scroll.width() > 200 && view.first_tex_size().is_some()
        } else {
            view.kind.get() == Some(PreviewKind::Pdf)
                && view.canvas.width() > 200
                && view.first_tex_size().is_some()
        }
    }

    fn wait_image_laid_out(view: &MediaView) {
        crate::test_support::pump_until("the image is laid out", || {
            let scale = view.displayed_scale();
            view.first_tex_size().is_some()
                && view.canvas.width() > 100
                && view.canvas.height() > 8
                && !view.chrome_queued.get()
                && view.zoom_label.label().as_str() == format!("{}%", zoom_percent(scale, 1.0))
        });
    }

    fn pdf_sharp_wait(view: &MediaView, why: &str) -> String {
        let timer = if view.pdf.sharp_timer.borrow().is_some() {
            "armed"
        } else {
            "idle"
        };
        let steps = view.pdf.shown_step.borrow().clone();
        format!(
            "{why}; pdf_inflight={} sharp_timer={timer} zoom_gen={} shown_step={steps:?}",
            view.pdf.inflight.get(),
            view.pdf.zoom_gen.load(Ordering::Acquire)
        )
    }

    fn pump_pdf(view: &MediaView, ms: u64, why: &str, mut ready: impl FnMut() -> bool) {
        let wait = view.clone();
        let label = why.to_string();
        crate::test_support::pump_until_for(move || pdf_sharp_wait(&wait, &label), ms, &mut ready);
    }

    fn png(width: u32, height: u32) -> Vec<u8> {
        let img = image::RgbImage::from_pixel(width, height, image::Rgb([0xE2, 0x1B, 0x24]));
        let mut out = Vec::new();
        image::DynamicImage::ImageRgb8(img)
            .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
            .expect("png");
        out
    }

    fn push_pdf_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
        let offset = u32::try_from(body.len()).expect("offset");
        body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
        body.extend_from_slice(payload);
        body.extend_from_slice(b"\nendobj\n");
        offset
    }

    /// Two tall pages so Fit Width and Fit Page land on different scales.
    fn two_page_tall_pdf() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>",
        );
        let page =
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 90 360] /Contents 4 0 R /Resources << >> >>";
        let o3 = push_pdf_obj(&mut body, 3, page);
        let stream = b"1 0 0 rg 0 0 90 90 re f\n";
        let o4 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream);
        body.extend_from_slice(b"endstream\nendobj\n");
        let page2 =
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 90 360] /Contents 6 0 R /Resources << >> >>";
        let o5 = push_pdf_obj(&mut body, 5, page2);
        let o6 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"6 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream);
        body.extend_from_slice(b"endstream\nendobj\n");
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 7\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4, o5, o6] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    /// Four tall pages so a 200% zoom leaves page 4 outside the first view.
    fn four_page_pdf() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 5 0 R 6 0 R 7 0 R] /Count 4 >>",
        );
        let page =
            b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 90 360] /Contents 4 0 R /Resources << >> >>";
        let o3 = push_pdf_obj(&mut body, 3, page);
        let stream = b"1 0 0 rg 0 0 90 90 re f\n";
        let o4 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream);
        body.extend_from_slice(b"endstream\nendobj\n");
        let o5 = push_pdf_obj(&mut body, 5, page);
        let o6 = push_pdf_obj(&mut body, 6, page);
        let o7 = push_pdf_obj(&mut body, 7, page);
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 8\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4, o5, o6, o7] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 8 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    fn present(view: &MediaView, width: i32, height: i32) -> crate::test_support::TestWindow {
        let _ = adw::init();
        let win = gtk::Window::new();
        win.set_default_size(width, height);
        win.set_child(Some(&view.root));
        win.present();
        let win = crate::test_support::TestWindow::adopt(win);
        wait_root_shown(view);
        win
    }

    /// The preview root is mapped with a size. A fixed pump window can end
    /// first on a loaded run.
    fn wait_root_shown(view: &MediaView) {
        crate::test_support::pump_until("the preview is shown", || {
            view.root.is_mapped() && view.root.width() > 0 && view.root.height() > 0
        });
    }

    /// The open zoom matches the automatic choice for the current viewport.
    fn open_matches_automatic(view: &MediaView) -> bool {
        let Some((tw, th)) = view.first_tex_size() else {
            return false;
        };
        let (pt_w, pt_h) = view.page_points();
        let (vw, vh) = view.viewport();
        let expect = pdf_automatic_zoom(
            tw,
            th,
            pt_w,
            pt_h,
            vw,
            vh,
            view.display_scale(),
            view.pdf.auto.get(),
        );
        zoom_state(view) == "auto" && (view.displayed_scale() - expect).abs() < 0.04
    }

    /// Laid out, chrome settled, and the automatic zoom applied. Layout can
    /// finish before the viewport stops changing.
    fn wait_pdf_automatic(view: &MediaView) {
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the automatic zoom settled (scale {}, view {:?})",
                    view.displayed_scale(),
                    view.viewport()
                )
            },
            30_000,
            || {
                pdf_page_is_laid_out(view)
                    && !view.chrome_queued.get()
                    && open_matches_automatic(view)
            },
        );
    }

    /// The pages box fits the view and the first page took its size request.
    fn pdf_pages_fit(view: &MediaView) -> bool {
        let pictures = view.pictures.borrow();
        let Some(picture) = pictures.first() else {
            return false;
        };
        let (ask, _) = picture.size_request();
        !view.chrome_queued.get()
            && view.pages_box.width() <= view.scroll.width()
            && picture.width() == ask
    }

    #[gtk::test]
    fn showing_a_pdf_does_not_launch_a_link() {
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        pump_ms(200);
        assert!(
            view.pdf.link_launches.borrow().is_empty(),
            "opening a PDF must not launch a link"
        );
        let model = view.pages_box.observe_controllers();
        let mut motion = false;
        for i in 0..model.n_items() {
            let Some(item) = model.item(i) else {
                continue;
            };
            if item.downcast::<gtk::EventControllerMotion>().is_ok() {
                motion = true;
            }
        }
        assert!(motion, "stacked pages listen for the pointer");
        let canvas = view.canvas.observe_controllers();
        let mut canvas_motion = false;
        for i in 0..canvas.n_items() {
            let Some(item) = canvas.item(i) else {
                continue;
            };
            if item.downcast::<gtk::EventControllerMotion>().is_ok() {
                canvas_motion = true;
            }
        }
        assert!(
            canvas_motion,
            "the single-page canvas listens for the pointer"
        );
    }

    #[test]
    fn media_view_does_not_call_the_link_parser() {
        const VIEW: &str = include_str!("media_view.rs");
        const PAGE: &str = include_str!("previewers/pdf.rs");
        const LINKS: &str = include_str!("previewers/pdf/links.rs");
        const MEASURE: &str = include_str!("previewers/pdf/measure.rs");
        const SHARP: &str = include_str!("previewers/pdf/sharp.rs");
        let mut needle = String::from("page");
        needle.push('_');
        needle.push_str("links");
        needle.push('(');
        let mut call = String::from("pdf_links::read_link_");
        call.push_str("page(");
        let mut parse = String::from("page_point_");
        parse.push_str("size");
        let mut open_measure = String::from("measure_");
        open_measure.push_str("pages");
        let view_prod = VIEW.split("mod tests").next().expect("media page");
        for src in [view_prod, PAGE, LINKS, MEASURE] {
            assert!(
                !src.contains(&needle),
                "link parsing stays on the sharp worker"
            );
            assert_eq!(
                src.matches(&call).count(),
                0,
                "read_link_page stays off the main thread"
            );
            assert_eq!(
                src.matches(&parse).count(),
                0,
                "page size parsing stays on the sharp worker"
            );
            assert_eq!(
                src.matches(&open_measure).count(),
                0,
                "the open measure stays on the sharp worker"
            );
        }
        let worker = SHARP.find("fn pdf_sharp_worker").expect("worker");
        assert_eq!(SHARP[..worker].matches(&call).count(), 0);
        assert_eq!(
            SHARP.matches(&call).count(),
            1,
            "only the sharp worker reads a link page"
        );
        assert_eq!(SHARP[..worker].matches(&parse).count(), 0);
        assert_eq!(SHARP[..worker].matches(&open_measure).count(), 0);
        let show_at = VIEW.find("pub fn show(").expect("show");
        let show_end = VIEW[show_at + 1..].find("\n    pub").expect("show end") + 1;
        let show_body = &VIEW[show_at..show_at + show_end];
        assert!(!show_body.contains("pdf::"), "show() makes no pdf call");
    }

    #[gtk::test]
    fn opening_a_pdf_queues_one_measure() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        let before = view.pdf.measure_sent.get();
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        assert_eq!(view.pdf.measure_sent.get(), before + 1);
        wait_pdf_laid_out(&view);
        assert_eq!(view.pages.get(), 1);
        assert_eq!(view.pdf.measure_sent.get(), before + 1);

        let before = view.pdf.measure_sent.get();
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        assert_eq!(view.pdf.measure_sent.get(), before + 1);
        wait_pdf_laid_out(&view);
        assert_eq!(view.pages.get(), 4);
        assert_eq!(view.pdf.measure_sent.get(), before + 1);
    }

    #[gtk::test]
    fn corrupt_and_truncated_pdfs_still_fail_closed() {
        let _windows = crate::test_support::window_permit();
        let mut truncated = one_page_pdf(72, 72);
        truncated.truncate(truncated.len() / 2);
        let samples = [
            b"not a pdf".to_vec(),
            b"%PDF-1.4\ngarbage".to_vec(),
            truncated,
        ];
        for bytes in samples {
            let failed = pdf::measure_pages(&bytes).is_none();
            assert_eq!(failed, pdf::page_count(&bytes).is_none());
            let view = MediaView::new();
            let _win = present(&view, 320, 200);
            assert!(view.show(PreviewKind::Pdf, &bytes));
            if failed {
                crate::test_support::pump_until("a bad pdf is cleared", || {
                    view.kind.get().is_none()
                });
                assert!(view.kind.get().is_none());
                assert_eq!(view.pages.get(), 0);
                assert!(view.bytes.borrow().is_none());
            } else {
                wait_pdf_laid_out(&view);
                let pages = pdf::page_count(&bytes).expect("count");
                assert_eq!(view.pages.get(), pages);
            }
        }
    }

    fn two_page_pdf_without_media_box() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        );
        let page = b"<< /Type /Page /Parent 2 0 R /Resources << >> >>";
        let o3 = push_pdf_obj(&mut body, 3, page);
        let o4 = push_pdf_obj(&mut body, 4, page);
        finish_pdf_objects(&mut body, &[o1, o2, o3, o4]);
        body
    }

    #[gtk::test]
    fn pdf_without_a_media_box_stays_inside_the_view() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 400);
        assert!(view.show(PreviewKind::Pdf, &two_page_pdf_without_media_box()));
        let wait = view.clone();
        crate::test_support::pump_until("the pages box is inside the view", || {
            let view_w = wait.scroll.width();
            let box_w = wait.pages_box.width();
            wait.is_pdf_stack() && view_w > 200 && box_w > 0 && box_w <= view_w
        });
        let view_w = view.scroll.width();
        let box_w = view.pages_box.width();
        assert!(box_w <= view_w, "pages box {box_w} view {view_w}");
        let (ask, _) = view.pages_box.size_request();
        assert!(ask > 0 && ask <= view_w, "request {ask} view {view_w}");
    }

    fn one_link_pdf() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        let page = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 160] /Resources << >> /Annots [4 0 R] >>";
        let o3 = push_pdf_obj(&mut body, 3, page);
        let annot = b"<< /Type /Annot /Subtype /Link /Rect [20 110 90 145] /Border [0 0 0] /A << /S /URI /URI (https://example.com/a) >> >>";
        let o4 = push_pdf_obj(&mut body, 4, annot);
        finish_pdf_objects(&mut body, &[o1, o2, o3, o4]);
        body
    }

    fn letter_rotated_pdf(count: u32) -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let kids: &[u8] = if count == 1 {
            b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>"
        } else {
            b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>"
        };
        let o2 = push_pdf_obj(&mut body, 2, kids);
        let page = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 612 792] /Rotate 90 /Resources << >> /Annots [4 0 R] >>";
        let o3 = push_pdf_obj(&mut body, 3, page);
        let annot = b"<< /Type /Annot /Subtype /Link /Rect [72 100 180 160] /Border [0 0 0] /A << /S /URI /URI (https://example.com/) >> >>";
        let o4 = push_pdf_obj(&mut body, 4, annot);
        let mut offs = vec![o1, o2, o3, o4];
        if count > 1 {
            offs.push(push_pdf_obj(&mut body, 5, page));
        }
        finish_pdf_objects(&mut body, &offs);
        body
    }

    fn finish_pdf_objects(body: &mut Vec<u8>, offsets: &[u32]) {
        let xref_start = body.len();
        let size = offsets.len() + 1;
        body.extend_from_slice(format!("xref\n0 {size}\n").as_bytes());
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size {size} /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
    }

    fn two_link_pdf() -> Vec<u8> {
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
        );
        let page1 = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 160] /Resources << >> /Annots [5 0 R 6 0 R] >>";
        let o3 = push_pdf_obj(&mut body, 3, page1);
        let page2 = b"<< /Type /Page /Parent 2 0 R /MediaBox [0 0 200 160] /Resources << >> >>";
        let o4 = push_pdf_obj(&mut body, 4, page2);
        let first = b"<< /Type /Annot /Subtype /Link /Rect [20 110 90 145] /Border [0 0 0] /A << /S /URI /URI (https://example.com/a) >> >>";
        let o5 = push_pdf_obj(&mut body, 5, first);
        let second = b"<< /Type /Annot /Subtype /Link /Rect [100 110 180 145] /Border [0 0 0] /A << /S /URI /URI (https://example.com/b) >> >>";
        let o6 = push_pdf_obj(&mut body, 6, second);
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 7\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4, o5, o6] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    fn focus_ring_shown(view: &MediaView) -> bool {
        let rings = view.pdf.link_rings.borrow();
        rings.iter().any(|fixed| {
            let mut child = fixed.first_child();
            while let Some(widget) = child {
                if widget.has_css_class("pdf-link-focus") {
                    return true;
                }
                child = widget.next_sibling();
            }
            false
        })
    }

    #[gtk::test]
    fn link_tab_leaves_the_cycle_and_escape_restores_the_ring() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 640);
        assert!(view.show(PreviewKind::Pdf, &two_link_pdf()));
        wait_pdf_laid_out(&view);
        pump_pdf(&view, 4_000, "two links are on screen", || {
            let count = view
                .pdf
                .link_pages
                .borrow()
                .first()
                .and_then(|slot| slot.as_ref())
                .map(|set| set.links.len());
            count == Some(2) && view.visible_links().len() == 2
        });
        view.root.grab_focus();
        let plain = gdk::ModifierType::empty();
        assert!(view.pdf.link_launches.borrow().is_empty());
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.pdf.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view), "Tab shows the focus mark");
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.pdf.link_focus.get(), Some((0, 1)));
        assert!(focus_ring_shown(&view), "the next link keeps the mark");
        assert!(
            !view.on_link_key(gdk::Key::Tab, plain),
            "Tab past the last link leaves the cycle"
        );
        assert!(view.pdf.link_focus.get().is_none());
        assert!(
            !focus_ring_shown(&view),
            "leaving the cycle clears the mark"
        );
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.pdf.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view));
        assert!(
            !view.on_link_key(gdk::Key::Tab, gdk::ModifierType::SHIFT_MASK),
            "Shift+Tab past the first link leaves the cycle"
        );
        assert!(view.pdf.link_focus.get().is_none());
        assert!(!focus_ring_shown(&view));

        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert!(focus_ring_shown(&view));
        assert!(view.on_link_key(gdk::Key::Return, plain));
        pump_ms(50);
        assert!(
            view.pdf.link_launches.borrow().is_empty(),
            "Enter opens the review and does not launch"
        );
        let (popover, copy) = {
            let shell = view.pdf.link_shell.borrow();
            let shell = shell.as_ref().expect("review");
            (shell.popover.clone(), shell.copy.clone())
        };
        let popover = popover.expect("popover");
        let copy = copy.expect("copy");
        let copy_widget: gtk::Widget = copy.upcast();
        assert_eq!(popover.default_widget().as_ref(), Some(&copy_widget));
        assert!(view.on_link_key(gdk::Key::Escape, plain));
        assert!(
            view.pdf.link_shell.borrow().is_none(),
            "Escape closes the review"
        );
        assert_eq!(view.pdf.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view), "Escape draws the focus ring");
        assert!(
            view.scroll.is_focus() || view.canvas.is_focus() || view.root.is_focus(),
            "Escape returns focus to the page"
        );
        assert!(
            view.pdf.link_launches.borrow().is_empty(),
            "closing the review does not launch"
        );
    }

    fn wait_stored_links(view: &MediaView, count: usize) {
        pump_pdf(view, 4_000, "links are stored", || {
            view.pdf
                .link_pages
                .borrow()
                .first()
                .and_then(|slot| slot.as_ref())
                .is_some_and(|set| set.links.len() == count)
        });
    }

    fn canvas_link_point(view: &MediaView, index: usize) -> (f64, f64) {
        let set = view
            .pdf
            .link_pages
            .borrow()
            .first()
            .and_then(|slot| slot.clone())
            .expect("canvas links");
        let scale = view.display_scale();
        let px = pdf_links::px_per_pt_for(view.displayed_scale(), scale);
        let (x, y, w, h) = view
            .canvas_link_rect(&set.links[index].geom, &set, px, scale)
            .expect("canvas link rect");
        (x + w * 0.5, y + h * 0.5)
    }

    fn pages_link_point(view: &MediaView, page: u32, index: usize) -> (f64, f64) {
        let set = view
            .pdf
            .link_pages
            .borrow()
            .get(page as usize)
            .and_then(|slot| slot.clone())
            .expect("page links");
        let (x, y, w, h) = view
            .picture_link_rect(page, &set.links[index].geom, &set)
            .expect("picture link rect");
        let pictures = view.pictures.borrow();
        let picture = pictures.get(page as usize).expect("picture");
        let local = gtk::graphene::Point::new((x + w * 0.5) as f32, (y + h * 0.5) as f32);
        let origin = picture
            .compute_point(&view.pages_box, &local)
            .expect("link on the page");
        (f64::from(origin.x()), f64::from(origin.y()))
    }

    fn emit_click(gesture: &gtk::GestureClick, presses: i32, x: f64, y: f64) {
        gesture.emit_by_name::<()>("pressed", &[&presses, &x, &y]);
        gesture.emit_by_name::<()>("released", &[&presses, &x, &y]);
    }

    fn review_original(view: &MediaView) -> String {
        view.pdf
            .link_shell
            .borrow()
            .as_ref()
            .expect("review")
            .original
            .clone()
    }

    /// A touchscreen double-tap. `emit_by_name` does not attach a device, so
    /// this runs the calls the gesture makes when the source is a touchscreen.
    fn touch_double_tap(view: &MediaView, stacked: bool, x: f64, y: f64) {
        view.note_link_press(1, x, y);
        view.release_link(stacked, 1, x, y);
        view.note_link_press(2, x, y);
        let at = if stacked {
            Some(view.pages_double_focus(x, y))
        } else {
            Some((x, y))
        };
        view.on_double(true, at);
        view.release_link(stacked, 2, x, y);
    }

    fn assert_tap_opens_review(view: &MediaView, gesture: &gtk::GestureClick, at: (f64, f64)) {
        assert!(view.pdf.link_launches.borrow().is_empty());
        emit_click(gesture, 1, at.0, at.1);
        let wait = view.clone();
        crate::test_support::pump_until_for(
            move || format!("tap review; launches {:?}", wait.pdf.link_launches.borrow()),
            2_000,
            || view.pdf.link_shell.borrow().is_some(),
        );
        assert_eq!(review_original(view), "https://example.com/a");
        assert_eq!(
            view.pdf
                .link_shell
                .borrow()
                .as_ref()
                .expect("review")
                .review
                .open,
            Some(OpenChoice::Browser)
        );
        assert!(
            view.pdf.link_launches.borrow().is_empty(),
            "a tap opens the review and does not launch"
        );
        assert!(view.on_link_key(gdk::Key::Escape, gdk::ModifierType::empty()));
        assert!(view.pdf.link_shell.borrow().is_none());
    }

    static FINALIZE_WATCH: std::sync::atomic::AtomicBool =
        std::sync::atomic::AtomicBool::new(false);
    static FINALIZE_NOTES: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());

    fn arm_finalize_watch() -> FinalizeWatch {
        static READY: std::sync::Once = std::sync::Once::new();
        READY.call_once(|| {
            gtk::glib::log_set_writer_func(|level, fields| {
                if FINALIZE_WATCH.load(std::sync::atomic::Ordering::SeqCst) {
                    for field in fields {
                        let Some(message) = field.value_str() else {
                            continue;
                        };
                        if message.contains("still has children") {
                            let mut found =
                                FINALIZE_NOTES.lock().unwrap_or_else(|err| err.into_inner());
                            found.push(message.to_string());
                        }
                    }
                }
                gtk::glib::log_writer_default(level, fields)
            });
        });
        FINALIZE_NOTES
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clear();
        FINALIZE_WATCH.store(true, std::sync::atomic::Ordering::SeqCst);
        FinalizeWatch
    }

    struct FinalizeWatch;

    impl Drop for FinalizeWatch {
        fn drop(&mut self) {
            FINALIZE_WATCH.store(false, std::sync::atomic::Ordering::SeqCst);
        }
    }

    #[gtk::test]
    fn a_closed_page_is_freed_while_link_review_is_open() {
        let windows = crate::test_support::window_permit();
        let watch = arm_finalize_watch();
        let view = MediaView::new();
        let win = present(&view, 480, 640);
        assert!(view.show(PreviewKind::Pdf, &one_link_pdf()));
        wait_pdf_laid_out(&view);
        wait_stored_links(&view, 1);
        pump_pdf(&view, 4_000, "the open sharp pass is idle", || {
            view.pdf.sharp_timer.borrow().is_none() && view.pdf.inflight.get() == 0
        });
        let at = canvas_link_point(&view, 0);
        let (click, _) = canvas_gestures(&view);
        emit_click(&click, 1, at.0, at.1);
        let weak = view.downgrade();
        crate::test_support::pump_until("the link review is open", || view.link_popup_open());
        assert!(
            view.pdf
                .link_shell
                .borrow()
                .as_ref()
                .is_some_and(|shell| shell.popover.is_some()),
            "the review is a popover on the page"
        );
        drop(click);
        drop(win);
        drop(view);
        drop(windows);
        crate::test_support::pump_for(50);
        assert!(
            weak.upgrade().is_none(),
            "a strong capture kept the page alive while link review was open"
        );
        let leaked = FINALIZE_NOTES
            .lock()
            .unwrap_or_else(|err| err.into_inner())
            .clone();
        drop(watch);
        assert!(
            leaked.is_empty(),
            "freeing the page with review open logged {leaked:?}"
        );
    }

    #[gtk::test]
    fn tap_opens_the_review_and_double_tap_zooms() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 640);
        assert!(view.show(PreviewKind::Pdf, &one_link_pdf()));
        wait_pdf_laid_out(&view);
        wait_stored_links(&view, 1);
        let (click, _) = canvas_gestures(&view);
        assert_tap_opens_review(&view, &click, canvas_link_point(&view, 0));

        set_zoom(&view, view.pdf_actual_zoom());
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        let at = canvas_link_point(&view, 0);
        touch_double_tap(&view, false, at.0, at.1);
        pump_ms(double_click_wait());
        assert!(
            view.pdf.link_shell.borrow().is_none(),
            "a double-tap stays closed"
        );
        assert!(view.pdf.link_launches.borrow().is_empty());
        assert_eq!(view.zoom_label.label().as_str(), "125%");

        assert!(view.show(PreviewKind::Pdf, &two_link_pdf()));
        wait_pdf_laid_out(&view);
        pump_pdf(&view, 4_000, "two links are on screen", || {
            view.pdf
                .link_pages
                .borrow()
                .first()
                .and_then(|slot| slot.as_ref())
                .is_some_and(|set| set.links.len() == 2)
                && view.visible_links().len() == 2
        });
        let (click, _) = pages_gestures(&view);
        assert_tap_opens_review(&view, &click, pages_link_point(&view, 0, 0));
        set_zoom(&view, view.pdf_actual_zoom());
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        let at = pages_link_point(&view, 0, 0);
        touch_double_tap(&view, true, at.0, at.1);
        pump_ms(double_click_wait());
        assert!(
            view.pdf.link_shell.borrow().is_none(),
            "a stacked double-tap stays closed"
        );
        assert!(view.pdf.link_launches.borrow().is_empty());
        assert_eq!(view.zoom_label.label().as_str(), "125%");
    }

    fn double_click_wait() -> u64 {
        gtk::Settings::default()
            .map(|settings| u64::try_from(settings.gtk_double_click_time()).unwrap_or(400))
            .unwrap_or(400)
            .saturating_add(80)
    }

    /// Device box for rect `[72 100 180 160]` on a 612×792 page at rotation 90.
    const ROT90_LINK_DEV: (f64, f64, f64, f64) = (100.0, 72.0, 60.0, 108.0);
    const ROT90_PAGE_PT: (f64, f64) = (792.0, 612.0);

    fn rot90_letter_links() -> pdf_links::PageLinks {
        pdf_links::PageLinks {
            links: vec![pdf_links::Link {
                geom: pdf_links::LinkGeom {
                    rect: pdf_links::UserRect {
                        x0: 72.0,
                        y0: 100.0,
                        x1: 180.0,
                        y1: 160.0,
                    },
                    quads: Vec::new(),
                },
                action: pdf_links::PdfAction::Uri("https://example.com/".into()),
                contents: None,
            }],
            transform: [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
            width_pt: ROT90_PAGE_PT.0,
            height_pt: ROT90_PAGE_PT.1,
            uri_base: None,
        }
    }

    fn css_per_point(view: &MediaView) -> f64 {
        let scale = view.display_scale();
        pdf_links::px_per_pt_for(view.displayed_scale(), scale) / scale
    }

    fn dev_css(view: &MediaView, dev: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        let css = css_per_point(view);
        (dev.0 * css, dev.1 * css, dev.2 * css, dev.3 * css)
    }

    fn assert_widget_box(got: (f64, f64, f64, f64), expect: (f64, f64, f64, f64), label: &str) {
        let delta = [
            got.0 - expect.0,
            got.1 - expect.1,
            got.2 - expect.2,
            got.3 - expect.3,
        ];
        assert!(
            delta.iter().all(|d| d.abs() < 1e-3),
            "{label}: got {got:?} expect {expect:?}"
        );
    }

    #[gtk::test]
    fn canvas_and_picture_map_the_rotated_letter_link() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 640);
        let one = letter_rotated_pdf(1);
        let parsed = rot90_letter_links();
        assert!(view.show(PreviewKind::Pdf, &one));
        wait_pdf_laid_out(&view);
        set_zoom(&view, 2.37);
        assert!((view.displayed_scale() - 2.37).abs() < 1e-9);
        assert!((view.zoom.get() - 2.37).abs() < 1e-9);
        let scale = view.display_scale();
        let px = pdf_links::px_per_pt_for(view.displayed_scale(), scale);
        let (lx, ly, lw, lh) = dev_css(&view, ROT90_LINK_DEV);
        let (fw, fh) = (
            ROT90_PAGE_PT.0 * css_per_point(&view),
            ROT90_PAGE_PT.1 * css_per_point(&view),
        );
        let (cw, ch) = view.tex_size_at(0).expect("texture");
        let (vw, vh) = view.canvas.viewport();
        let (pan_x, pan_y) = view.canvas.pan();
        let (dx, dy, dw, dh) = image_dest_rect(
            cw,
            ch,
            vw,
            vh,
            view.layout.get(),
            view.displayed_scale(),
            pan_x,
            pan_y,
        );
        let expect = (
            dx + lx * dw / fw,
            dy + ly * dh / fh,
            lw * dw / fw,
            lh * dh / fh,
        );
        let got = view
            .canvas_link_rect(&parsed.links[0].geom, &parsed, px, scale)
            .expect("canvas link");
        assert_widget_box(got, expect, "canvas_link_rect");

        let two = letter_rotated_pdf(2);
        let parsed = rot90_letter_links();
        assert!(view.show(PreviewKind::Pdf, &two));
        wait_pdf_laid_out(&view);
        set_zoom(&view, 2.37);
        crate::test_support::pump_until("the stacked page has a size", || {
            view.pictures
                .borrow()
                .first()
                .is_some_and(|picture| picture.width() > 20)
        });
        let (lx, ly, lw, lh) = dev_css(&view, ROT90_LINK_DEV);
        let (fw, fh) = (
            ROT90_PAGE_PT.0 * css_per_point(&view),
            ROT90_PAGE_PT.1 * css_per_point(&view),
        );
        let (pw, ph) = {
            let pictures = view.pictures.borrow();
            widget_size(pictures.first().expect("picture"))
        };
        let expect = (lx * pw / fw, ly * ph / fh, lw * pw / fw, lh * ph / fh);
        let got = view
            .picture_link_rect(0, &parsed.links[0].geom, &parsed)
            .expect("picture link");
        assert_widget_box(got, expect, "picture_link_rect");
    }

    fn accessible_matches(widget: &impl IsA<gtk::Widget>, expected: &str) -> bool {
        use gtk::glib::translate::ToGlibPtr;
        let expected = std::ffi::CString::new(expected).expect("label");
        let widget_ref: &gtk::Widget = widget.upcast_ref();
        let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget_ref);
        unsafe {
            let msg = gtk::ffi::gtk_test_accessible_check_property(
                stash.0.cast(),
                gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
                expected.as_ptr(),
            );
            let matched = msg.is_null();
            if !matched {
                gtk::glib::ffi::g_free(msg.cast());
            }
            matched
        }
    }

    fn place_x(widget: &impl IsA<gtk::Widget>, base: &gtk::Widget) -> i32 {
        widget.compute_bounds(base).expect("bounds").x().round() as i32
    }

    fn set_zoom(view: &MediaView, zoom: f64) {
        let old = view.displayed_scale();
        view.zoom_mode.set(ZoomMode::Scale);
        view.layout.set(MediaLayout::Zoom);
        view.zoom.set(zoom);
        view.refresh_view(false, None, old);
    }

    fn focus_is_inside(root: &impl IsA<gtk::Root>, widget: &impl IsA<gtk::Widget>) -> bool {
        let Some(mut current) = gtk::prelude::RootExt::focus(root.as_ref()) else {
            return false;
        };
        let widget = widget.upcast_ref::<gtk::Widget>();
        loop {
            if current == *widget {
                return true;
            }
            let Some(parent) = current.parent() else {
                return false;
            };
            current = parent;
        }
    }

    fn choose_zoom(view: &MediaView, choice: &str) {
        view.zoom_action.change_state(&choice.to_variant());
    }

    fn zoom_state(view: &MediaView) -> String {
        view.zoom_action
            .state()
            .and_then(|value| value.str().map(str::to_string))
            .unwrap_or_default()
    }

    fn menu_entries(model: &gio::MenuModel) -> Vec<(String, Option<String>)> {
        let mut rows = Vec::new();
        for index in 0..model.n_items() {
            let label = model
                .item_attribute_value(
                    index,
                    gio::MENU_ATTRIBUTE_LABEL,
                    Some(glib::VariantTy::STRING),
                )
                .and_then(|value| value.str().map(str::to_string));
            let target = model
                .item_attribute_value(
                    index,
                    gio::MENU_ATTRIBUTE_TARGET,
                    Some(glib::VariantTy::STRING),
                )
                .and_then(|value| value.str().map(str::to_string));
            if let Some(label) = label {
                rows.push((label, target));
            }
            if let Some(section) = model.item_link(index, gio::MENU_LINK_SECTION) {
                rows.push(("—".to_string(), None));
                rows.extend(menu_entries(&section));
            }
        }
        rows
    }

    fn menu_targets(model: &gio::MenuModel) -> Vec<String> {
        menu_entries(model)
            .into_iter()
            .filter_map(|(_, target)| target)
            .collect()
    }

    fn assert_zoom_label_has_no_gesture(view: &MediaView) {
        let model = view.zoom_label.observe_controllers();
        for i in 0..model.n_items() {
            let Some(item) = model.item(i) else {
                continue;
            };
            assert!(
                item.downcast::<gtk::Gesture>().is_err(),
                "zoom label has a gesture"
            );
        }
    }

    fn canvas_gestures(view: &MediaView) -> (gtk::GestureClick, gtk::GestureDrag) {
        let model = view.canvas.observe_controllers();
        let mut click = None;
        let mut drag = None;
        for i in 0..model.n_items() {
            let Some(item) = model.item(i) else {
                continue;
            };
            if let Ok(gesture) = item.clone().downcast::<gtk::GestureClick>() {
                if gesture.button() == gdk::BUTTON_PRIMARY {
                    click = Some(gesture);
                }
            } else if let Ok(gesture) = item.downcast::<gtk::GestureDrag>() {
                if gesture.propagation_phase() != gtk::PropagationPhase::Capture {
                    drag = Some(gesture);
                }
            }
        }
        (
            click.expect("canvas double-click"),
            drag.expect("canvas drag"),
        )
    }

    fn double_click_canvas(view: &MediaView) {
        let (click, drag) = canvas_gestures(view);
        assert_eq!(click.button(), gdk::BUTTON_PRIMARY);
        assert_eq!(click.propagation_phase(), gtk::PropagationPhase::Capture);
        assert!(
            !click.is_grouped_with(&drag),
            "the canvas click stays off the drag"
        );
        click.emit_by_name::<()>("pressed", &[&2i32, &1.0f64, &1.0f64]);
    }

    fn pages_gestures(view: &MediaView) -> (gtk::GestureClick, gtk::GestureZoom) {
        let model = view.pages_box.observe_controllers();
        let mut click = None;
        let mut pinch = None;
        for i in 0..model.n_items() {
            let Some(item) = model.item(i) else {
                continue;
            };
            if let Ok(gesture) = item.clone().downcast::<gtk::GestureClick>() {
                click = Some(gesture);
            } else if let Ok(gesture) = item.downcast::<gtk::GestureZoom>() {
                pinch = Some(gesture);
            }
        }
        (
            click.expect("pages double-click"),
            pinch.expect("pages pinch"),
        )
    }

    fn double_click_pages(view: &MediaView) {
        let (click, pinch) = pages_gestures(view);
        assert_eq!(click.button(), gdk::BUTTON_PRIMARY);
        assert_eq!(click.propagation_phase(), gtk::PropagationPhase::Capture);
        assert!(
            !click.is_grouped_with(&pinch),
            "pages double-click stays off the pinch"
        );
        click.emit_by_name::<()>("pressed", &[&2i32, &1.0f64, &1.0f64]);
    }

    fn press_viewer_key(view: &MediaView, key: gdk::Key, mods: gdk::ModifierType) -> bool {
        use gtk::glib::translate::IntoGlib;

        let model = view.root.observe_controllers();
        let keyval = key.into_glib();
        for index in 0..model.n_items() {
            let Some(item) = model.item(index) else {
                continue;
            };
            let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
                continue;
            };
            return controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &mods]);
        }
        panic!("viewer key controller is missing");
    }

    #[gtk::test]
    fn zoom_label_tracks_input_and_keeps_its_place() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        assert_eq!(view.zoom_label.label().as_str(), "–%");
        assert!(view.zoom_label.has_css_class("dim-label"));
        assert!(!view.zoom_label.is_focusable());
        assert!(!view.zoom_label.can_focus());
        assert!(!view.zoom_label.can_target());
        assert!(view.zoom_menu.can_target());
        assert!(view.zoom_menu.has_css_class("flat"));
        assert!(view.zoom_menu.has_css_class("media-zoom-menu"));
        assert!(view.zoom_label.has_css_class("media-zoom-label"));
        assert_eq!(view.zoom_label.width_chars(), 4);
        assert_eq!(view.zoom_label.max_width_chars(), 4);
        assert_eq!(view.zoom_label.xalign(), 0.5);
        assert_eq!(view.zoom_label.tooltip_text(), None);
        assert_zoom_label_has_no_gesture(&view);
        assert!(accessible_matches(&view.zoom_label, "Zoom –%"));

        let win = present(&view, 420, 320);
        assert!(view.show(PreviewKind::Raster, &png(8, 8)));
        wait_image_laid_out(&view);
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        assert!(!view.zoom_label.has_css_class("dim-label"));
        assert!((view.displayed_scale() - 1.0).abs() < 1e-6);
        let (vw, vh) = view.canvas.viewport();
        assert!(vw > 8.0, "viewport {vw}");
        let (_, _, dw, dh) = image_dest_rect(8.0, 8.0, vw, vh, MediaLayout::Fit, 1.0, 0.0, 0.0);
        assert!((dw - 8.0).abs() < 0.01 && (dh - 8.0).abs() < 0.01);
        assert!(dw + 1.0 < vw);

        view.zoom_in.emit_clicked();
        let after_button = view.zoom_label.label().to_string();
        assert_ne!(after_button, "100%");
        assert!(accessible_matches(
            &view.zoom_label,
            &format!("Zoom {after_button}")
        ));

        view.multiply_zoom(1.2, None);
        let after_wheel = view.zoom_label.label().to_string();
        assert_ne!(after_wheel, after_button);

        view.begin_pinch();
        view.pinch_scale(None, 1.35);
        assert_ne!(view.zoom_label.label().as_str(), after_wheel.as_str());

        set_zoom(&view, 0.25);
        assert_eq!(view.zoom_label.label().as_str(), "25%");
        crate::test_support::pump_until("the zoom label is allocated", || {
            view.zoom_label.width() > 0
        });
        let label_w = view.zoom_label.width();
        let menu_w = view.zoom_menu.width();
        let bar = view
            .zoom_out
            .parent()
            .and_then(|zoom_box| zoom_box.parent())
            .expect("chrome bar");
        let bar_w = bar.width();
        let out_x = place_x(&view.zoom_out, &bar);
        let in_x = place_x(&view.zoom_in, &bar);
        assert!(label_w > 0, "label allocated");
        assert!(menu_w >= label_w, "menu {menu_w} label {label_w}");
        assert!(out_x < in_x);

        set_zoom(&view, 1.0);
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        set_zoom(&view, 8.0);
        assert_eq!(view.zoom_label.label().as_str(), "800%");
        crate::test_support::pump_until("the zoom chrome keeps its width", || {
            view.zoom_label.width() == label_w
                && view.zoom_menu.width() == menu_w
                && bar.width() == bar_w
        });
        assert_eq!(view.zoom_label.width(), label_w);
        assert_eq!(view.zoom_menu.width(), menu_w);
        assert_eq!(bar.width(), bar_w);
        assert_eq!(place_x(&view.zoom_out, &bar), out_x);
        assert_eq!(place_x(&view.zoom_in, &bar), in_x);

        // 800% turns Zoom in off, so Tab cannot land on it. 100% leaves both on.
        set_zoom(&view, 1.0);
        assert!(view.zoom_in.is_sensitive());
        assert!(view.zoom_out.grab_focus());
        assert!(!view.zoom_label.grab_focus());
        assert!(view.zoom_menu.grab_focus());
        assert!(
            focus_is_inside(&*win, &view.zoom_menu),
            "the zoom menu can take focus"
        );
        assert!(view.zoom_out.grab_focus());
        assert!(win.child_focus(gtk::DirectionType::TabForward));
        assert!(
            focus_is_inside(&*win, &view.zoom_menu),
            "Tab from Zoom out lands on the zoom menu"
        );
        assert!(win.child_focus(gtk::DirectionType::TabForward));
        assert!(
            view.zoom_in.is_focus(),
            "Tab from the zoom menu lands on Zoom in"
        );
        assert!(!view.zoom_label.is_focus());

        view.raster_factor.set(2.0);
        set_zoom(&view, 2.0);
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        set_zoom(&view, 1.0);
        assert_eq!(view.zoom_label.label().as_str(), "50%");

        view.clear();
        assert_eq!(view.zoom_label.label().as_str(), "–%");
        assert!(view.zoom_label.has_css_class("dim-label"));
        assert!(accessible_matches(&view.zoom_label, "Zoom –%"));
    }

    #[gtk::test]
    fn image_menu_offers_fit_actual_size_and_measure() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let labels = |view: &MediaView| {
            menu_entries(&view.image_menu.menu_model().expect("image menu"))
                .into_iter()
                .map(|(label, _)| label)
                .collect::<Vec<_>>()
        };
        assert_eq!(
            labels(&view),
            vec![
                "Fit".to_string(),
                "Actual size".to_string(),
                "—".to_string(),
                "Measure".to_string()
            ]
        );
        view.set_image_file_commands(ImageFileCommands {
            open: Rc::new(|| {}),
            properties: Rc::new(|| {}),
        });
        assert_eq!(
            labels(&view),
            vec![
                "Fit".to_string(),
                "Actual size".to_string(),
                "—".to_string(),
                "Measure".to_string(),
                "—".to_string(),
                "Open".to_string(),
                "—".to_string(),
                "Properties".to_string(),
            ]
        );
    }

    #[gtk::test]
    fn measure_drag_labels_the_pixel_span() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 240, 160);
        assert!(view.show(PreviewKind::Raster, &png(100, 50)));
        wait_image_laid_out(&view);
        view.set_measure_mode(true);
        assert!(view.measure_on.get());
        let (view_w, view_h) = view.viewport();
        let span = view
            .apply_measure_drag(0.0, 0.0, view_w, view_h)
            .expect("span");
        assert_eq!(span, (100, 50));
        let full = view.canvas.measure_labels().expect("full-image labels");
        assert_eq!((full.width.as_str(), full.height.as_str()), ("100", "50"));
        assert!(full.top.is_none() && full.right.is_none());
        assert!(full.bottom.is_none() && full.left.is_none());
        view.commit_measure_rect((10.0, 4.0, 30.0, 20.0));
        let gaps = view.canvas.measure_labels().expect("inset labels");
        assert_eq!((gaps.width.as_str(), gaps.height.as_str()), ("30", "20"));
        assert_eq!(gaps.left.as_deref(), Some("10"));
        assert_eq!(gaps.top.as_deref(), Some("4"));
        assert_eq!(gaps.right.as_deref(), Some("60"));
        assert_eq!(gaps.bottom.as_deref(), Some("26"));
        view.commit_measure_rect((0.0, 0.0, 40.0, 50.0));
        let flush = view.canvas.measure_labels().expect("flush labels");
        assert!(flush.left.is_none() && flush.top.is_none() && flush.bottom.is_none());
        assert_eq!(flush.right.as_deref(), Some("60"));
        view.set_measure_mode(false);
        assert!(view.canvas.measure_labels().is_none());
        assert!(!view.measure_on.get());
    }

    #[gtk::test]
    fn escape_clears_the_measure_then_releases_the_file() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 240, 160);
        assert_eq!(view.measure_escape(), MeasureEscape::Pass);
        assert!(view.show(PreviewKind::Raster, &png(100, 50)));
        wait_image_laid_out(&view);
        view.set_measure_mode(true);
        let (view_w, view_h) = view.viewport();
        assert!(view.apply_measure_drag(0.0, 0.0, view_w, view_h).is_some());
        assert_eq!(view.measure_escape(), MeasureEscape::Cleared);
        assert!(view.measure_tex.get().is_none());
        assert!(view.measure_on.get());
        assert_eq!(view.measure_escape(), MeasureEscape::ReleaseFile);
        assert!(!view.measure_on.get());
        assert_eq!(view.measure_escape(), MeasureEscape::Pass);
    }

    #[gtk::test]
    fn clearing_media_reuses_the_image_zoom_menu() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let menu = view.zoom_menu.menu_model().expect("image menu");
        view.clear();
        assert_eq!(view.zoom_menu.menu_model().as_ref(), Some(&menu));
    }

    #[gtk::test]
    fn zoom_menu_presets_fit_and_free_percent() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let model = view.zoom_menu.menu_model().expect("zoom menu");
        assert_eq!(model.n_items(), 3);
        assert!(model.item_link(2, gio::MENU_LINK_SECTION).is_some());
        let rows = menu_entries(&model);
        assert_eq!(
            rows.iter()
                .map(|(label, _)| label.as_str())
                .collect::<Vec<_>>(),
            vec![
                "Fit Width",
                "Fit Page",
                "—",
                "25%",
                "50%",
                "75%",
                "100%",
                "125%",
                "150%",
                "200%",
                "300%",
                "400%",
                "800%",
            ]
        );
        assert_eq!(
            rows.iter()
                .filter_map(|(_, target)| target.as_deref())
                .collect::<Vec<_>>(),
            vec![
                "fit-width",
                "fit-page",
                "0.25",
                "0.5",
                "0.75",
                "1",
                "1.25",
                "1.5",
                "2",
                "3",
                "4",
                "8",
            ]
        );
        assert!(
            !rows.iter().any(|(label, _)| label == "Automatic"),
            "an image menu has no Automatic row"
        );
        let targets = menu_targets(&model);

        let win = present(&view, 360, 240);
        assert!(view.show(PreviewKind::Raster, &png(80, 400)));
        wait_image_laid_out(&view);
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_eq!(zoom_state(&view), "fit-page");
        let (tw, th) = view.first_tex_size().expect("image");
        let (vw, vh) = view.viewport();
        let page = fit_displayed_scale(tw, th, vw, vh);
        assert!((view.displayed_scale() - page).abs() < 0.02);
        let width = (vw / tw).min(1.0);
        assert!(
            page + 0.05 < width,
            "tall image page {page} should be below width {width}"
        );

        choose_zoom(&view, "fit-width");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert_eq!(zoom_state(&view), "fit-width");
        let (vw, _) = view.viewport();
        let width = (vw / tw).min(1.0);
        assert!((view.zoom.get() - width).abs() < 0.02);
        assert_ne!(zoom_state(&view), "1");

        choose_zoom(&view, "0.5");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!((view.zoom.get() - 0.5).abs() < 1e-9);
        assert_eq!(view.zoom_label.label().as_str(), "50%");
        assert_eq!(zoom_state(&view), "0.5");

        choose_zoom(&view, "fit-page");
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_eq!(zoom_state(&view), "fit-page");
        let (vw, vh) = view.viewport();
        let page = fit_displayed_scale(tw, th, vw, vh);
        assert!((view.displayed_scale() - page).abs() < 0.02);

        set_zoom(&view, 1.0);
        view.begin_pinch();
        view.pinch_scale(None, 1.37);
        assert_eq!(view.zoom_label.label().as_str(), "137%");
        let state = zoom_state(&view);
        assert!(
            !targets.iter().any(|target| target == &state),
            "pinch state {state} is checked"
        );
        drop(win);

        let view = MediaView::new();
        let _win = present(&view, 520, 280);
        assert!(view.show(PreviewKind::Pdf, &two_page_tall_pdf()));
        crate::test_support::pump_until("the pdf stack is allocated", || {
            view.is_pdf_stack()
                && view.scroll.width() > 200
                && view.scroll.height() > 100
                && view.first_tex_size().is_some()
        });
        let pdf_rows = menu_entries(&view.zoom_menu.menu_model().expect("pdf zoom menu"));
        assert_eq!(
            pdf_rows.first().map(|(label, _)| label.as_str()),
            Some("Automatic")
        );
        assert_eq!(pdf_rows[1].0, "Fit Width");
        assert!(view.is_pdf_stack(), "two-page pdf uses the stack");
        assert_eq!(zoom_state(&view), "auto");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!(view.scroll.vadjustment().value().abs() < 1.0);
        let (tw, th) = view.first_tex_size().expect("page");
        let (vw, vh) = view.viewport();
        let (pt_w, pt_h) = view.page_points();
        let automatic = pdf_automatic_zoom(
            tw,
            th,
            pt_w,
            pt_h,
            vw,
            vh,
            view.display_scale(),
            view.pdf.auto.get(),
        );
        assert!(
            (view.displayed_scale() - automatic).abs() < 0.04,
            "open scale {} automatic {automatic}",
            view.displayed_scale()
        );
        let width = stack_fit_scale(tw, vw);
        let page = contain_scale(tw, th, vw, vh);
        assert!(
            page + 0.05 < width,
            "pdf page {page} should be below width {width} (tex {tw}x{th} view {vw}x{vh})"
        );

        choose_zoom(&view, "fit-page");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert_eq!(zoom_state(&view), "fit-page");
        let (vw, vh) = view.viewport();
        let page = contain_scale(tw, th, vw, vh);
        assert!((view.zoom.get() - page).abs() < 0.03);
        let (expect_w, expect_h) = zoom_request(tw, th, view.zoom.get());
        let pictures = view.pictures.borrow();
        let picture = pictures.first().expect("page picture");
        assert_eq!(picture.size_request(), (expect_w, expect_h));
        drop(pictures);

        choose_zoom(&view, "fit-width");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert_eq!(zoom_state(&view), "fit-width");
        let (vw, _) = view.viewport();
        assert!((view.displayed_scale() - stack_fit_scale(tw, vw)).abs() < 0.03);
        assert!(
            view.displayed_scale() > 1.0,
            "fit width may pass actual size"
        );
    }

    #[gtk::test]
    fn fit_label_matches_the_displayed_scale() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let win = present(&view, 200, 160);
        assert!(view.show(PreviewKind::Raster, &png(400, 200)));
        crate::test_support::pump_until_for(
            || "the image is laid out".to_string(),
            10_000,
            || {
                let scale = view.displayed_scale();
                view.first_tex_size().is_some()
                    && view.canvas.width() > 100
                    && view.canvas.height() > 8
                    && !view.chrome_queued.get()
                    && view.zoom_label.label().as_str() == format!("{}%", zoom_percent(scale, 1.0))
            },
        );
        let first = view.displayed_scale();
        assert!(first < 1.0, "a large image fits down, scale {first}");
        assert_eq!(
            view.zoom_label.label().as_str(),
            format!("{}%", zoom_percent(first, 1.0))
        );
        let narrow = view.canvas.width();
        win.set_default_size(520, 400);
        crate::test_support::pump_until_for(
            || "the canvas is allocated wider".to_string(),
            10_000,
            || view.canvas.width() > narrow,
        );
        // The zoom label follows the idle that queue_chrome_sync posts.
        crate::test_support::pump_until_for(
            || "the zoom label follows the new size".to_string(),
            10_000,
            || {
                let second = view.displayed_scale();
                view.canvas.width() > narrow
                    && view.zoom_label.label().as_str() == format!("{}%", zoom_percent(second, 1.0))
            },
        );
        let second = view.displayed_scale();
        assert!(
            view.canvas.width() > narrow,
            "window grew from {narrow} to {}",
            view.canvas.width()
        );
        assert!(second > first);
        assert_eq!(
            view.zoom_label.label().as_str(),
            format!("{}%", zoom_percent(second, 1.0))
        );
        view.fit.emit_clicked();
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_eq!(
            view.zoom_label.label().as_str(),
            format!("{}%", zoom_percent(view.displayed_scale(), 1.0))
        );
    }

    #[gtk::test]
    fn pdf_double_click_fills_the_page_width() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        let pdf = crate::preview::pdf::tiny_red_pdf();
        assert!(view.show(PreviewKind::Pdf, &pdf));
        wait_pdf_laid_out(&view);
        assert!(view.canvas.width() > 200, "canvas {}", view.canvas.width());
        let (tw, _) = view.first_tex_size().expect("page");
        assert_eq!(zoom_state(&view), "auto");
        double_click_canvas(&view);
        let (vw, _) = view.viewport();
        assert!(vw > 200.0);
        assert_eq!(zoom_state(&view), "fit-width");
        assert_ne!(zoom_state(&view), "1");
        assert_ne!(view.zoom_label.label().as_str(), "100%");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        let shown = tw * view.zoom.get() / vw;
        assert!(
            (shown - 1.0).abs() < 0.02,
            "page width {shown} of the view (zoom {} view {vw} page {tw})",
            view.zoom.get()
        );
        assert_zoom_label_has_no_gesture(&view);
        let fitted = view.zoom.get();
        choose_zoom(&view, "1");
        assert_eq!(zoom_state(&view), "1");
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        choose_zoom(&view, "fit-width");
        assert_eq!(zoom_state(&view), "fit-width");
        assert!((view.zoom.get() - fitted).abs() < 0.02);
        double_click_canvas(&view);
        assert_eq!(zoom_state(&view), "fit-width");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!((view.zoom.get() - fitted).abs() < 0.02);
    }

    #[gtk::test]
    fn pdf_stack_double_click_fits_the_page_width() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &two_page_tall_pdf()));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack(), "two-page pdf uses the stack");
        assert!(view.scroll.width() > 200, "scroll {}", view.scroll.width());
        assert!(view.scroll.is_kinetic_scrolling());
        assert_eq!(zoom_state(&view), "auto");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        let opened = view.zoom_label.label().to_string();
        assert_eq!(opened, "100%");
        let (tw, th) = view.first_tex_size().expect("page");

        let (click, pinch) = pages_gestures(&view);
        assert_eq!(pinch.propagation_phase(), gtk::PropagationPhase::Capture);
        click.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
        assert_eq!(view.zoom_label.label().as_str(), opened);
        assert_eq!(zoom_state(&view), "auto");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);

        double_click_pages(&view);
        assert_eq!(zoom_state(&view), "fit-width");
        assert_ne!(zoom_state(&view), "1");
        assert_ne!(view.zoom_label.label().as_str(), "100%");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        let (vw, _) = view.viewport();
        let shown = tw * view.zoom.get() / vw;
        assert!(
            (shown - 1.0).abs() < 0.02,
            "page width {shown} of the view (zoom {} view {vw} page {tw})",
            view.zoom.get()
        );
        let (expect_w, expect_h) = zoom_request(tw, th, view.zoom.get());
        let pictures = view.pictures.borrow();
        let picture = pictures.first().expect("page picture");
        assert_eq!(picture.size_request(), (expect_w, expect_h));
        assert!(expect_w as f64 + 1.0 > vw * 0.98);
        drop(pictures);
        assert!(view.scroll.is_kinetic_scrolling());
        let fitted_label = view.zoom_label.label().to_string();
        assert!(accessible_matches(
            &view.zoom_label,
            &format!("Zoom {fitted_label}")
        ));

        let fitted = view.zoom.get();
        choose_zoom(&view, "1");
        assert_eq!(zoom_state(&view), "1");
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        choose_zoom(&view, "fit-width");
        assert_eq!(zoom_state(&view), "fit-width");
        assert!((view.zoom.get() - fitted).abs() < 0.02);
        double_click_pages(&view);
        assert_eq!(zoom_state(&view), "fit-width");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!((view.zoom.get() - fitted).abs() < 0.02);

        let seq: Option<&gdk::EventSequence> = None;
        pinch.emit_by_name::<()>("begin", &[&seq]);
        assert!(!view.scroll.is_kinetic_scrolling());
        pinch.emit_by_name::<()>("scale-changed", &[&1.35f64]);
        assert!(
            view.zoom.get() > fitted + 0.05,
            "pinch zoom {} from {fitted}",
            view.zoom.get()
        );
        assert_ne!(view.zoom_label.label().as_str(), "100%");
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        pinch.emit_by_name::<()>("end", &[&seq]);
        assert!(view.scroll.is_kinetic_scrolling());
    }

    /// Fit Width must follow the window. The restore does not scroll.
    /// A viewport that never changes means there is no window manager.
    #[gtk::test]
    fn pdf_pages_refit_after_leaving_fullscreen() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let win = gtk::Window::new();
        win.set_default_size(600, 450);
        win.set_child(Some(&view.root));
        win.present();
        let win = crate::test_support::TestWindow::adopt(win);
        wait_root_shown(&view);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        wait_pdf_laid_out(&view);
        view.apply_fit_width();
        crate::test_support::pump_until("the pages fit the width", || pdf_pages_fit(&view));
        let narrow = view.scroll.width();

        // Without a window manager the size never changes, so these two waits
        // may run out; that path skips below.
        win.fullscreen();
        let widened = || view.scroll.width() > narrow;
        let mut restore_size = false;
        if !crate::test_support::try_pump_until_for(5_000, widened) {
            win.unfullscreen();
            win.set_default_size(1300, 950);
            crate::test_support::try_pump_until_for(5_000, widened);
            restore_size = true;
        }
        let wide = view.scroll.width();
        if wide <= narrow {
            eprintln!(
                "pdf_pages_refit_after_leaving_fullscreen: no window manager \
                 (scroll width stayed {narrow}); skipping"
            );
            return;
        }
        if restore_size {
            win.set_default_size(600, 450);
        } else {
            win.unfullscreen();
        }
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the pages refit after leaving fullscreen (view {}, box {})",
                    view.scroll.width(),
                    view.pages_box.width()
                )
            },
            30_000,
            || view.scroll.width() < wide && pdf_pages_fit(&view),
        );
        let view_w = view.scroll.width();
        let box_w = view.pages_box.width();
        assert!(
            box_w <= view_w,
            "pages box {box_w} is wider than the view {view_w}"
        );
        let pictures = view.pictures.borrow();
        let picture = pictures.first().expect("first page");
        let (ask, _) = picture.size_request();
        assert_eq!(
            picture.width(),
            ask,
            "first page width {} size request {ask}",
            picture.width()
        );
    }

    #[gtk::test]
    fn canvas_double_click_toggles_fit_and_actual() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 200, 160);
        assert!(view.show(PreviewKind::Raster, &png(400, 200)));
        wait_image_laid_out(&view);
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        let fitted = view.zoom_label.label().to_string();
        assert_ne!(fitted, "100%");
        assert_zoom_label_has_no_gesture(&view);

        double_click_canvas(&view);
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!((view.zoom.get() - view.raster_factor.get()).abs() < 0.02);
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        assert!(view.can_pan(), "100% of a large image can drag");

        let (click, _drag) = canvas_gestures(&view);
        click.emit_by_name::<()>("pressed", &[&1i32, &1.0f64, &1.0f64]);
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert_eq!(view.zoom_label.label().as_str(), "100%");

        double_click_canvas(&view);
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_eq!(view.zoom_label.label().as_str(), fitted);
    }

    /// On Wayland, xdotool cannot reach the window. Set `GIT_MGR_X11_DRAG_TEST=1`
    /// to re-run this test under `GDK_BACKEND=x11`. That re-run is off by
    /// default because it holds the shared window permit for the child.
    fn drag_test_relaunched_on_x11() -> bool {
        if std::env::var_os("GIT_MGR_PAN_DRAG_CHILD").is_some() {
            return false;
        }
        let wayland =
            gdk::Display::default().is_some_and(|display| display.name().contains("wayland"));
        if !wayland {
            return false;
        }
        let opted_in =
            std::env::var_os("GIT_MGR_X11_DRAG_TEST").as_deref() == Some(std::ffi::OsStr::new("1"));
        if !opted_in {
            eprintln!(
                "canvas_click_drag_pans_a_zoomed_image: Wayland cannot drive xdotool; \
                 set GIT_MGR_X11_DRAG_TEST=1 to re-run on X11; skipping"
            );
            return true;
        }
        let name = "preview::media_view::tests::canvas_click_drag_pans_a_zoomed_image";
        let exe = std::env::current_exe().expect("test executable");
        let output = std::process::Command::new(exe)
            .args([name, "--test-threads=1"])
            .env("GDK_BACKEND", "x11")
            .env("GIT_MGR_PAN_DRAG_CHILD", "1")
            .output()
            .expect("x11 drag test");
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        if !err.is_empty() {
            eprint!("{err}");
        }
        assert!(
            output.status.success() && (out.contains(name) || err.contains(name)),
            "x11 drag child failed\n{out}\n{err}"
        );
        true
    }

    fn xdotool_output(args: &[&str]) -> std::process::Output {
        std::process::Command::new("xdotool")
            .args(args)
            .output()
            .unwrap_or_else(|err| panic!("xdotool {args:?}: {err}"))
    }

    fn xdotool_ok(args: &[&str]) {
        let output = xdotool_output(args);
        assert!(
            output.status.success(),
            "xdotool {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    fn xdotool_text(args: &[&str]) -> String {
        let output = xdotool_output(args);
        assert!(
            output.status.success(),
            "xdotool {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    }

    /// `windowactivate` asks for `_NET_ACTIVE_WINDOW` and panics here when no
    /// window manager is running. Focus and raise instead, and skip if that fails.
    fn focus_drag_window(window_id: &str) -> bool {
        for args in [
            &["windowfocus", window_id][..],
            &["windowraise", window_id][..],
        ] {
            let output = xdotool_output(args);
            if output.status.success() {
                continue;
            }
            eprintln!(
                "canvas_click_drag_pans_a_zoomed_image: xdotool {args:?} failed ({}); skipping",
                String::from_utf8_lossy(&output.stderr).trim()
            );
            return false;
        }
        true
    }

    fn window_geometry(id: &str) -> (i32, i32, i32, i32) {
        let text = xdotool_text(&["getwindowgeometry", "--shell", id]);
        let mut x = 0;
        let mut y = 0;
        let mut width = 0;
        let mut height = 0;
        for line in text.lines() {
            let Some((key, value)) = line.split_once('=') else {
                continue;
            };
            let Ok(number) = value.trim().parse::<i32>() else {
                continue;
            };
            match key {
                "X" => x = number,
                "Y" => y = number,
                "WIDTH" => width = number,
                "HEIGHT" => height = number,
                _ => {}
            }
        }
        assert!(width > 20 && height > 20, "window geometry {text}");
        (x, y, width, height)
    }

    #[gtk::test]
    fn canvas_click_drag_pans_a_zoomed_image() {
        if std::process::Command::new("xdotool")
            .arg("version")
            .output()
            .is_err()
        {
            eprintln!("canvas_click_drag_pans_a_zoomed_image: xdotool is not on PATH; skipping");
            return;
        }
        // Hold the window permit across the opt-in X11 child
        // (GIT_MGR_X11_DRAG_TEST=1, off by default) so other window tests in
        // this process wait until the pointer drag has finished.
        let _windows = crate::test_support::window_permit();
        if drag_test_relaunched_on_x11() {
            return;
        }
        let view = MediaView::new();
        let win = present(&view, 320, 240);
        let title = format!("GitManagerPanDrag{}", std::process::id());
        win.set_title(Some(&title));
        assert!(view.show(PreviewKind::Raster, &png(800, 600)));
        wait_image_laid_out(&view);
        double_click_canvas(&view);
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        assert!(view.can_pan(), "100% of a large image can drag");
        let (click, drag) = canvas_gestures(&view);
        assert!(!click.is_grouped_with(&drag));
        win.present();
        let title_for_wait = title.clone();
        let title_for_search = title.clone();
        let mut window_id = String::new();
        crate::test_support::pump_until_for(
            move || format!("xdotool can see {title_for_wait}"),
            4_000,
            || {
                let output =
                    xdotool_output(&["search", "--onlyvisible", "--name", &title_for_search]);
                let text = String::from_utf8_lossy(&output.stdout);
                if let Some(found) = text.lines().find(|line| !line.trim().is_empty()) {
                    window_id = found.trim().to_string();
                    true
                } else {
                    false
                }
            },
        );
        if !focus_drag_window(&window_id) {
            return;
        }
        let (x, y, width, height) = window_geometry(&window_id);
        let start_x = x + width / 2;
        let start_y = y + height / 2;
        let (pan_x, pan_y) = view.canvas.pan();
        xdotool_ok(&[
            "mousemove",
            "--sync",
            &start_x.to_string(),
            &start_y.to_string(),
        ]);
        xdotool_ok(&["mousedown", "1"]);
        for step in 1..=6 {
            let px = start_x + step * 24;
            let py = start_y + step * 16;
            xdotool_ok(&["mousemove", "--sync", &px.to_string(), &py.to_string()]);
        }
        xdotool_ok(&["mouseup", "1"]);
        let view_wait = view.clone();
        crate::test_support::pump_until_for(
            move || {
                let (nx, ny) = view_wait.canvas.pan();
                format!(
                    "pan {pan_x},{pan_y} -> {nx},{ny} dragging={}",
                    view_wait.dragging.get()
                )
            },
            3_000,
            || {
                let (nx, ny) = view.canvas.pan();
                !view.dragging.get() && ((nx - pan_x).abs() > 1.0 || (ny - pan_y).abs() > 1.0)
            },
        );
        assert!(!view.dragging.get(), "dragging stays clear after the drag");
        let (nx, ny) = view.canvas.pan();
        assert!(
            (nx - pan_x).abs() > 1.0 || (ny - pan_y).abs() > 1.0,
            "pan moved from {pan_x},{pan_y} to {nx},{ny}"
        );
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        xdotool_ok(&[
            "mousemove",
            "--sync",
            &start_x.to_string(),
            &start_y.to_string(),
        ]);
        xdotool_ok(&["click", "--repeat", "2", "--delay", "80", "1"]);
        pump_ms(double_click_wait());
        assert_eq!(
            view.layout.get(),
            MediaLayout::Fit,
            "a double-click still returns to Fit"
        );
    }

    #[gtk::test]
    fn viewer_keys_actual_size_fit_and_zoom() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 200, 160);
        assert!(view.show(PreviewKind::Raster, &png(400, 200)));
        wait_image_laid_out(&view);
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        let fitted = view.displayed_scale();

        assert!(press_viewer_key(
            &view,
            gdk::Key::_0,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        assert!((view.zoom.get() - 1.0).abs() < 0.02);
        assert_eq!(view.zoom_label.label().as_str(), "100%");

        assert!(press_viewer_key(
            &view,
            gdk::Key::_9,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert!((view.displayed_scale() - fitted).abs() < 0.02);

        assert!(press_viewer_key(
            &view,
            gdk::Key::plus,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert_eq!(view.layout.get(), MediaLayout::Zoom);
        let zoomed = view.zoom.get();
        assert!(zoomed > fitted);

        assert!(press_viewer_key(
            &view,
            gdk::Key::minus,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert!(view.zoom.get() < zoomed || view.layout.get() == MediaLayout::Fit);

        set_zoom(&view, 2.0);
        assert_eq!(view.zoom_label.label().as_str(), "200%");
        assert!(press_viewer_key(
            &view,
            gdk::Key::_0,
            gdk::ModifierType::empty()
        ));
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert!((view.displayed_scale() - fitted).abs() < 0.02);

        let before = view.layout.get();
        assert!(!press_viewer_key(
            &view,
            gdk::Key::_9,
            gdk::ModifierType::empty()
        ));
        assert_eq!(view.layout.get(), before);
    }

    fn one_page_pdf(width: i32, height: i32) -> Vec<u8> {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << >> >>"
        );
        let stream = format!("1 0 0 rg 0 0 {width} {height} re f\n");
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
        let o3 = push_pdf_obj(&mut body, 3, page.as_bytes());
        let o4 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream.as_bytes());
        body.extend_from_slice(b"endstream\nendobj\n");
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 5\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    fn assert_open_matches_automatic(view: &MediaView) {
        let (tw, th) = view.first_tex_size().expect("page");
        let (pt_w, pt_h) = view.page_points();
        let (vw, vh) = view.viewport();
        let expect = pdf_automatic_zoom(
            tw,
            th,
            pt_w,
            pt_h,
            vw,
            vh,
            view.display_scale(),
            view.pdf.auto.get(),
        );
        assert_eq!(zoom_state(view), "auto");
        assert!(
            (view.displayed_scale() - expect).abs() < 0.04,
            "scale {} expect {expect} tex {tw}x{th} view {vw}x{vh} pt {pt_w}x{pt_h}",
            view.displayed_scale()
        );
    }

    #[gtk::test]
    fn pdf_automatic_size_actual_size_and_resize() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let win = present(&view, 480, 360);
        let portrait = one_page_pdf(72, 144);
        assert!(view.show(PreviewKind::Pdf, &portrait));
        wait_pdf_automatic(&view);
        assert!(!view.is_pdf_stack(), "one page stays on the canvas");
        assert_open_matches_automatic(&view);
        let actual = view.pdf_actual_zoom();
        let width = view.pdf_width_scale();
        assert!(
            width > actual * 1.25 + 0.05,
            "wide view width {width} would pass 125% of actual {actual}"
        );
        assert!((view.displayed_scale() - actual).abs() < 0.04);
        assert!((view.displayed_scale() - actual * 1.25).abs() > 0.05);
        crate::test_support::pump_until_for(
            || format!("the zoom label shows 100%, now {}", view.zoom_label.label()),
            10_000,
            || view.zoom_label.label().as_str() == "100%",
        );
        assert_eq!(view.zoom_label.label().as_str(), "100%");

        let wide_page = one_page_pdf(360, 90);
        assert!(view.show(PreviewKind::Pdf, &wide_page));
        wait_pdf_automatic(&view);
        assert_open_matches_automatic(&view);
        let (tw, th) = view.first_tex_size().expect("landscape");
        let (vw, vh) = view.viewport();
        let z = view.displayed_scale();
        assert!(tw * z <= vw + 1.5, "width {} view {vw}", tw * z);
        assert!(th * z <= vh + 1.5, "height {} view {vh}", th * z);
        assert!(
            tw * z >= vw - 2.0 || th * z >= vh - 2.0,
            "landscape fills an edge"
        );

        let tall = two_page_tall_pdf();
        assert!(view.show(PreviewKind::Pdf, &tall));
        wait_pdf_automatic(&view);
        assert!(view.is_pdf_stack());
        assert_open_matches_automatic(&view);
        assert!(
            view.scroll.vadjustment().value().abs() < 1.0,
            "opens at the top"
        );
        assert!(view.scroll.hadjustment().value().abs() < 1.0);
        let z = view.displayed_scale();
        let (_, th) = view.first_tex_size().expect("page");
        let n = view.pages.get().max(1);
        let content = content_height(th, n, z, PAGE_GAP);
        let vadj = view.scroll.vadjustment();
        if content > vadj.page_size() {
            assert!(
                (vadj.upper() - content).abs() < 2.0,
                "upper {} content {content}",
                vadj.upper()
            );
        }

        let wide = view.scroll.width();
        let narrow_page = one_page_pdf(500, 700);
        win.set_default_size(420, 320);
        assert!(view.show(PreviewKind::Pdf, &narrow_page));
        crate::test_support::pump_until_for(
            || "the page is laid out".to_string(),
            10_000,
            || {
                !view.is_pdf_stack()
                    && view.first_tex_size().is_some()
                    && view.canvas.width() > 200
                    && view.canvas.width() + 40 < wide
            },
        );
        assert!(!view.is_pdf_stack());
        assert_open_matches_automatic(&view);
        let actual = view.pdf_actual_zoom();
        let width = view.pdf_width_scale();
        assert!(
            width + 0.05 < actual,
            "narrow view width {width} stays under 100% of actual {actual}"
        );
        assert!((view.displayed_scale() - width).abs() < 0.04);
        let fitted = view.displayed_scale();

        let before = view.canvas.width();
        win.set_default_size(220, 200);
        crate::test_support::pump_until_for(
            || "the preview gets narrower".to_string(),
            10_000,
            || view.canvas.width() + 20 < before,
        );
        crate::test_support::pump_until_for(
            || "automatic follows the narrower window".to_string(),
            10_000,
            || {
                !view.chrome_queued.get()
                    && zoom_state(&view) == "auto"
                    && view.displayed_scale() + 0.03 < fitted
            },
        );
        assert_eq!(zoom_state(&view), "auto");
        assert_open_matches_automatic(&view);
        let shrunk = view.displayed_scale();
        assert!(
            shrunk + 0.03 < fitted,
            "automatic recomputed from {fitted} to {shrunk}"
        );

        choose_zoom(&view, "0.5");
        let half = view.pdf_actual_zoom() * 0.5;
        assert!(
            (view.zoom.get() - half).abs() < 0.04,
            "50% zoom {}",
            view.zoom.get()
        );
        crate::test_support::pump_until_for(
            || format!("the zoom label shows 50%, now {}", view.zoom_label.label()),
            10_000,
            || view.zoom_label.label().as_str() == "50%",
        );
        assert_eq!(view.zoom_label.label().as_str(), "50%");
        assert_eq!(zoom_state(&view), "0.5");
        let narrow_w = view.canvas.width();
        win.set_default_size(640, 480);
        crate::test_support::pump_until_for(
            || "the preview gets wider".to_string(),
            10_000,
            || view.canvas.width() > narrow_w + 20,
        );
        crate::test_support::pump_until_for(
            || {
                format!(
                    "50% stays after the window grows (zoom {} half {half} state {} chrome {})",
                    view.zoom.get(),
                    zoom_state(&view),
                    view.chrome_queued.get()
                )
            },
            10_000,
            || {
                !view.chrome_queued.get()
                    && zoom_state(&view) == "0.5"
                    && (view.zoom.get() - half).abs() < 0.04
            },
        );
        assert_eq!(zoom_state(&view), "0.5");
        assert!(
            (view.zoom.get() - half).abs() < 0.04,
            "50% stays {} after resize (automatic was {shrunk})",
            view.zoom.get()
        );

        choose_zoom(&view, "1");
        let (tw, _) = view.first_tex_size().expect("page");
        let shown = tw * view.zoom.get();
        let expect = 500.0 * 96.0 / 72.0;
        assert!(
            (shown - expect).abs() < 1.5,
            "100% shows {shown}px, actual size is {expect} (tex {tw})"
        );
        crate::test_support::pump_until_for(
            || format!("the zoom label shows 100%, now {}", view.zoom_label.label()),
            10_000,
            || view.zoom_label.label().as_str() == "100%",
        );
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        assert_eq!(zoom_state(&view), "1");

        assert!(press_viewer_key(
            &view,
            gdk::Key::_0,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert_eq!(zoom_state(&view), "1");
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the zoom label stays 100% after Ctrl+0, now {}",
                    view.zoom_label.label()
                )
            },
            10_000,
            || view.zoom_label.label().as_str() == "100%",
        );
        assert_eq!(view.zoom_label.label().as_str(), "100%");
    }

    /// Portrait then landscape. The second page is the wide one.
    fn mixed_pages_pdf() -> Vec<u8> {
        sized_pages_pdf(&[(200, 480), (720, 200)])
    }

    fn sized_pages_pdf(sizes: &[(i32, i32)]) -> Vec<u8> {
        let n = sizes.len();
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let mut offsets = Vec::new();
        offsets.push(push_pdf_obj(
            &mut body,
            1,
            b"<< /Type /Catalog /Pages 2 0 R >>",
        ));
        let mut kids = String::from("<< /Type /Pages /Kids [");
        for i in 0..n {
            let obj = 3 + i * 2;
            kids.push_str(&format!("{obj} 0 R "));
        }
        kids.push_str(&format!("] /Count {n} >>"));
        offsets.push(push_pdf_obj(&mut body, 2, kids.as_bytes()));
        for (i, (w, h)) in sizes.iter().copied().enumerate() {
            let page_obj = 3 + i * 2;
            let content_obj = page_obj + 1;
            let page = format!(
                "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {w} {h}] /Contents {content_obj} 0 R /Resources << >> >>"
            );
            offsets.push(push_pdf_obj(&mut body, page_obj, page.as_bytes()));
            let stream = format!("1 0 0 rg 0 0 {w} {h} re f\n");
            let content_off = u32::try_from(body.len()).expect("offset");
            body.extend_from_slice(format!("{content_obj} 0 obj\n").as_bytes());
            body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
            body.extend_from_slice(stream.as_bytes());
            body.extend_from_slice(b"endstream\nendobj\n");
            offsets.push(content_off);
        }
        let xref_start = body.len();
        let count = offsets.len() + 1;
        body.extend_from_slice(format!("xref\n0 {count}\n").as_bytes());
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in offsets {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size {count} /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    /// Re-runs this test under X11 at two monitor scales only when
    /// `GIT_MGR_X11_DRAG_TEST=1`. That re-run is off by default.
    fn run_pdf_fit_at_scale(scale: &str) {
        let name = "preview::media_view::tests::pdf_sharp_pages_stay_fitted_and_centered";
        let exe = std::env::current_exe().expect("test executable");
        let output = std::process::Command::new(exe)
            .args([name, "--test-threads=1"])
            .env("GDK_BACKEND", "x11")
            .env("GDK_SCALE", scale)
            .env("GIT_MGR_PDF_FIT_CHILD", scale)
            .output()
            .expect("scale child");
        let out = String::from_utf8_lossy(&output.stdout);
        let err = String::from_utf8_lossy(&output.stderr);
        assert!(
            output.status.success() && (out.contains(name) || err.contains(name)),
            "GDK_SCALE={scale} child failed\n{out}\n{err}"
        );
    }

    /// Portrait and landscape pages stay inside the view and centered.
    ///
    /// Set `GIT_MGR_X11_DRAG_TEST=1` to re-run under `GDK_BACKEND=x11` at
    /// scales 1 and 2. That re-run launches two children and is off by default.
    #[gtk::test]
    fn pdf_sharp_pages_stay_fitted_and_centered() {
        let opted_in =
            std::env::var_os("GIT_MGR_X11_DRAG_TEST").as_deref() == Some(std::ffi::OsStr::new("1"));
        if std::env::var_os("GIT_MGR_PDF_FIT_CHILD").is_none() && opted_in {
            run_pdf_fit_at_scale("1");
            run_pdf_fit_at_scale("2");
            return;
        }
        let expect_from_child = std::env::var("GIT_MGR_PDF_FIT_CHILD")
            .ok()
            .and_then(|raw| raw.parse::<i32>().ok());
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let saw_one = Rc::new(Cell::new(false));
        {
            let saw = Rc::clone(&saw_one);
            view.zoom_label
                .connect_notify_local(Some("label"), move |label, _| {
                    if label.label().as_str() == "1%" {
                        saw.set(true);
                    }
                });
        }
        assert!(view.show(PreviewKind::Pdf, &mixed_pages_pdf()));
        assert_ne!(view.zoom_label.label().as_str(), "1%", "open before layout");
        let _win = present(&view, 480, 400);
        let expect_scale = expect_from_child.unwrap_or(view.display_scale() as i32);
        assert_eq!(
            view.display_scale() as i32,
            expect_scale,
            "GDK_SCALE={expect_scale}"
        );
        let max_box = Rc::new(Cell::new(0));
        let wait = view.clone();
        let box_watch = Rc::clone(&max_box);
        pump_pdf(&view, 8_000, "sharp pages stay inside the view", || {
            let view_w = wait.scroll.width();
            let box_w = wait.pages_box.width();
            if view_w > 200 && box_w > box_watch.get() {
                box_watch.set(box_w);
            }
            let step = pdf_render_step(wait.displayed_scale(), wait.display_scale());
            let landscape_wide = wait.pictures.borrow().get(1).is_some_and(|picture| {
                let (ask, _) = picture.size_request();
                ask > 20 && picture.width() > 20
            });
            view_w > 200
                && box_w > 0
                && landscape_wide
                && wait.pdf.sharp_timer.borrow().is_none()
                && wait.pdf.inflight.get() == 0
                && wait.shown_step_is(0, step)
                && wait.zoom_label.label().as_str() != "–%"
                && wait.zoom_label.label().as_str() != "1%"
        });
        let view_w = view.scroll.width();
        let box_w = view.pages_box.width();
        assert!(
            box_w <= view_w,
            "pages box {box_w} view {view_w} scale {expect_scale}"
        );
        assert!(
            max_box.get() <= view_w,
            "pages box peaked at {} view {view_w} scale {expect_scale}",
            max_box.get()
        );
        let landscape = view.pictures.borrow().get(1).expect("landscape").clone();
        let bounds = landscape
            .compute_bounds(&view.scroll)
            .expect("landscape bounds");
        let mid = bounds.x() + bounds.width() * 0.5;
        let view_mid = view_w as f32 * 0.5;
        assert!(
            (mid - view_mid).abs() <= 3.0,
            "landscape mid {mid} view mid {view_mid} bounds {}x{} at {},{} scale {expect_scale}",
            bounds.width(),
            bounds.height(),
            bounds.x(),
            bounds.y()
        );
        assert!(
            landscape.width() <= view_w,
            "landscape width {} view {view_w}",
            landscape.width()
        );
        assert!(
            !saw_one.get(),
            "zoom label showed 1% (now {})",
            view.zoom_label.label()
        );
        assert_ne!(view.zoom_label.label().as_str(), "1%");
        assert_eq!(zoom_state(&view), "auto");
    }

    #[gtk::test]
    fn pdf_text_sharpens_after_zoom_without_moving() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &two_page_tall_pdf()));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack());
        choose_zoom(&view, "2");
        let scale = view.display_scale();
        let (pt_w, _) = view.page_points();
        let pictures = view.pictures.borrow();
        let picture = pictures.first().expect("page");
        let request = picture.size_request();
        drop(pictures);
        let (before_w, _) = view.shown_texture_px(0).expect("base raster");
        let min_w = pt_w * (4.0 / 3.0) * 2.0 * scale;
        pump_pdf(&view, 5_000, "the 200% raster is sharp", || {
            view.shown_texture_px(0)
                .is_some_and(|(w, _)| f64::from(w) + 0.5 >= min_w)
        });
        let (sharp_w, sharp_h) = view.shown_texture_px(0).expect("sharp page");
        assert!(
            f64::from(sharp_w) + 0.5 >= min_w,
            "texture {sharp_w}px, need {min_w} (was {before_w}, scale {scale})"
        );
        assert!(sharp_w <= 8192 && sharp_h <= 8192);
        let pictures = view.pictures.borrow();
        assert_eq!(pictures.first().expect("page").size_request(), request);
        drop(pictures);
    }

    #[gtk::test]
    fn pdf_scrolled_page_sharpens_after_zoom() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack());
        assert_eq!(view.pages.get(), 4);
        choose_zoom(&view, "2");
        assert_eq!(view.zoom_label.label().as_str(), "200%");
        let vadj = view.scroll.vadjustment();
        assert!(
            vadj.upper() > vadj.page_size() * 3.0,
            "upper {} page {}",
            vadj.upper(),
            vadj.page_size()
        );
        let step = pdf_render_step(view.displayed_scale(), view.display_scale());
        pump_pdf(&view, 10_000, "the zoom sharp pass finishes", || {
            view.pdf.sharp_timer.borrow().is_none()
                && view.shown_step_is(0, step)
                && view.pdf.inflight.get() == 0
        });
        assert!(
            step != 0 && !view.shown_step_is(3, step),
            "page 4 stays coarse after the zoom pass (step {step})"
        );
        view.scroll_to_page(3);
        assert_eq!(view.page.get(), 3);
        assert_eq!(view.page_label.label().as_str(), "4 / 4");
        assert!(
            !view.shown_step_is(3, step),
            "page 4 is still coarse right after the scroll (step {step})"
        );
        pump_pdf(&view, 10_000, "page 4 sharpens after the scroll", || {
            view.pdf.sharp_timer.borrow().is_none() && view.shown_step_is(3, step)
        });
        assert!(view.shown_step_is(3, step));
    }

    #[gtk::test]
    fn pdf_failed_size_read_can_be_asked_again() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        view.request_page_points(3);
        assert!(
            view.pdf.measure.borrow().contains(&3),
            "the missing page is waiting on a size read"
        );
        crate::test_support::pump_until("a failed size read is cleared", || {
            !view.pdf.measure.borrow().contains(&3)
        });
        assert!(
            view.pdf
                .page_pts
                .borrow()
                .get(3)
                .copied()
                .flatten()
                .is_none(),
            "a missing page stores no size"
        );
        let inflight = view.pdf.inflight.get();
        view.request_page_points(3);
        assert!(
            view.pdf.measure.borrow().contains(&3),
            "the page can be measured again"
        );
        assert!(view.pdf.inflight.get() > inflight);
        crate::test_support::pump_until("the second failed size read is cleared", || {
            !view.pdf.measure.borrow().contains(&3)
        });
        view.request_page_points(3);
        assert!(
            view.pdf.measure.borrow().contains(&3),
            "the third ask is still sent"
        );
        crate::test_support::pump_until("the third failed size read is cleared", || {
            !view.pdf.measure.borrow().contains(&3)
        });
        assert_eq!(
            view.pdf
                .measure_failed
                .borrow()
                .get(&(3, view.gen.get()))
                .copied(),
            Some(3)
        );
        let inflight = view.pdf.inflight.get();
        view.request_page_points(3);
        assert!(
            !view.pdf.measure.borrow().contains(&3),
            "the fourth ask sends no job"
        );
        assert_eq!(view.pdf.inflight.get(), inflight);
    }

    #[gtk::test]
    fn pdf_failed_link_parse_is_not_resent() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        crate::test_support::pump_until("the open page links are stored", || {
            view.pdf
                .link_pages
                .borrow()
                .first()
                .is_some_and(Option::is_some)
                && view.pdf.inflight.get() == 0
        });
        for try_n in 1..=PDF_READ_FAIL_CAP {
            let inflight = view.pdf.inflight.get();
            view.ensure_link_page(3);
            assert!(
                view.pdf.link_jobs.borrow().contains(&3),
                "try {try_n} sends a link parse"
            );
            assert!(view.pdf.inflight.get() > inflight, "try {try_n}");
            crate::test_support::pump_until("the failed link parse is cleared", || {
                !view.pdf.link_jobs.borrow().contains(&3)
            });
        }
        assert_eq!(
            view.pdf
                .link_failed
                .borrow()
                .get(&(3, view.gen.get()))
                .copied(),
            Some(PDF_READ_FAIL_CAP)
        );
        let inflight = view.pdf.inflight.get();
        assert!(!view.raster_page(3), "a missing page has no raster");
        assert!(
            !view.pdf.link_jobs.borrow().contains(&3),
            "raster does not send another link parse after the cap"
        );
        assert_eq!(view.pdf.inflight.get(), inflight);
    }

    #[gtk::test]
    fn pdf_page_jump_right_after_zoom_keeps_its_place() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack());
        assert_eq!(view.pages.get(), 4);
        choose_zoom(&view, "2");
        assert_eq!(view.zoom_label.label().as_str(), "200%");
        assert!(
            view.pending_scroll.get().is_some(),
            "zoom stores a pending scroll"
        );
        view.scroll_to_page(3);
        crate::test_support::pump_until("the pending scroll is applied", || {
            view.pending_scroll.get().is_none()
        });
        assert_eq!(view.page.get(), 3);
        assert_eq!(view.page_label.label().as_str(), "4 / 4");
        let step = pdf_render_step(view.displayed_scale(), view.display_scale());
        pump_pdf(&view, 5_000, "page 4 is sharp after the jump", || {
            view.shown_step_is(3, step)
        });
        assert!(view.shown_step_is(3, step), "page 4 is sharp");
        assert_eq!(view.page.get(), 3);
        assert_eq!(view.page_label.label().as_str(), "4 / 4");
    }

    #[gtk::test]
    fn pdf_wheel_scroll_right_after_zoom_stays_put() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        wait_pdf_laid_out(&view);
        choose_zoom(&view, "2");
        let Some((_, zoom_y)) = view.pending_scroll.get() else {
            panic!("zoom stores a pending scroll");
        };
        let vadj = view.scroll.vadjustment();
        let room = (vadj.upper() - vadj.page_size()).max(0.0);
        let wheel = (zoom_y + 90.0).min(room);
        assert!(
            (wheel - zoom_y).abs() > 1.0,
            "the wheel can move; upper {} page {} zoom {zoom_y}",
            vadj.upper(),
            vadj.page_size()
        );
        vadj.set_value(wheel);
        let landed = vadj.value();
        let pending_y = view.pending_scroll.get().map(|(_, y)| y);
        assert!(
            pending_y.is_some_and(|y| (y - landed).abs() < 0.5),
            "the wheel replaces the pending place; pending {pending_y:?} landed {landed}"
        );
        crate::test_support::pump_until("the pending scroll is applied", || {
            view.pending_scroll.get().is_none()
        });
        assert!(
            (vadj.value() - landed).abs() < 1.0,
            "the view stays at {landed}, now {}",
            vadj.value()
        );
    }

    #[gtk::test]
    fn pdf_quick_zooms_keep_only_the_newest() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 320);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 72)));
        wait_pdf_laid_out(&view);
        choose_zoom(&view, "2");
        wait_pdf_laid_out(&view);
        choose_zoom(&view, "4");
        let scale = view.display_scale();
        let min_w = 72.0 * (4.0 / 3.0) * 4.0 * scale;
        crate::test_support::pump_until("the later zoom is the one that lands", || {
            view.shown_texture_px(0)
                .is_some_and(|(w, h)| f64::from(w) + 0.5 >= min_w && h <= 8192)
        });
        let (w, h) = view.shown_texture_px(0).expect("newest raster");
        assert!(
            f64::from(w) + 0.5 >= min_w && h <= 8192,
            "newest texture {w}x{h}, need width {min_w}"
        );
        set_zoom(&view, view.pdf_actual_zoom() * 8.0);
        let step = pdf_render_step(view.zoom.get(), view.display_scale());
        crate::test_support::pump_until("800% stays inside the pixel cap", || {
            view.shown_step_is(0, step)
                && view
                    .shown_texture_px(0)
                    .is_some_and(|(w, h)| w <= 8192 && h <= 8192)
        });
        let (w, h) = view.shown_texture_px(0).expect("800% page");
        assert!(w <= 8192 && h <= 8192, "800% texture {w}x{h}");
    }

    #[gtk::test]
    fn pdf_pinch_or_key_ends_automatic() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        wait_pdf_laid_out(&view);
        assert_eq!(zoom_state(&view), "auto");
        view.begin_pinch();
        assert_ne!(zoom_state(&view), "auto");
        view.end_pinch(None);
        assert_ne!(zoom_state(&view), "auto");

        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        wait_pdf_laid_out(&view);
        assert_eq!(zoom_state(&view), "auto");
        assert!(press_viewer_key(
            &view,
            gdk::Key::plus,
            gdk::ModifierType::empty()
        ));
        assert_ne!(zoom_state(&view), "auto");
    }

    #[gtk::test]
    fn pdf_sharp_cache_stays_under_the_cap() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let tex =
            pdf_texture::first_page_texture(&crate::preview::pdf::tiny_red_pdf()).expect("page");
        let big = 200 * 1024 * 1024;
        view.store_sharp(0, 3, Some((0, 0, 32, 32)), tex.clone(), 1024);
        view.store_sharp(0, 3, Some((512, 0, 32, 32)), tex.clone(), 1024);
        assert_eq!(view.pdf.sharp_cache.borrow().len(), 1);
        assert_eq!(
            view.pdf.sharp_cache.borrow().keys().next().copied(),
            Some((0, 3, Some((512, 0, 32, 32))))
        );
        view.store_sharp(0, 0, None, tex.clone(), big);
        view.store_sharp(1, 0, None, tex, big);
        assert!(view.pdf.sharp_bytes.get() <= PDF_SHARP_CACHE_MAX);
        assert!(view.pdf.sharp_bytes.get() > 0);
        assert!(view.pdf.sharp_cache.borrow().len() <= 1);
    }

    #[gtk::test]
    fn pdf_huge_zoom_draws_a_tile_and_drops_it_on_zoom() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        let bytes = one_page_pdf(800, 900);
        assert!(view.show(PreviewKind::Pdf, &bytes));
        wait_pdf_laid_out(&view);
        assert!(!view.is_pdf_stack());
        let (base_w, base_h) = view.shown_texture_px(0).expect("low-res page");
        let px = pdf_px_per_pt(view.pdf_actual_zoom() * 8.0, view.display_scale());
        let (pt_w, pt_h) = view.page_points();
        assert!(pdf::pdf_needs_tile(pt_w, pt_h, px));
        set_zoom(&view, view.pdf_actual_zoom() * 8.0);
        pump_pdf(&view, 30_000, "a sharp tile is on the page", || {
            view.canvas.tile_px().is_some() && view.pdf.inflight.get() == 0
        });
        let (tile_w, tile_h) = view.canvas.tile_px().expect("tile");
        assert!(tile_w <= 8192 && tile_h <= 8192, "tile {tile_w}x{tile_h}");
        assert!(tile_w > 0 && tile_h > 0);
        let (still_w, still_h) = view.shown_texture_px(0).expect("low-res stays");
        assert_eq!((still_w, still_h), (base_w, base_h));
        let stale_gen = view.pdf.zoom_gen.load(Ordering::Acquire);
        let stale_step = pdf_render_step(view.displayed_scale(), view.display_scale());
        set_zoom(&view, view.pdf_actual_zoom() * 2.0);
        assert!(view.canvas.tile_px().is_none(), "zoom drops the sharp tile");
        let offered = view.offer_sharp(
            stale_gen,
            PdfDone {
                gen: view.gen.get(),
                page: 0,
                step: stale_step,
                tile: Some((0, 0, 32, 32)),
                raster: Some(solid_raster(32, 32)),
                measure_all: false,
                measured: None,
                measure: false,
                links: false,
                points: None,
                link_page: None,
            },
        );
        assert!(!offered, "a stale generation does not start");
        crate::test_support::pump_for(80);
        assert!(
            view.canvas.tile_px().is_none(),
            "a stale tile is not applied"
        );
    }

    #[gtk::test]
    fn pdf_switch_mid_render_leaves_no_worker() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        view.park_pdf_sharp();
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        wait_pdf_laid_out(&view);
        // The open raster already matches the fit step, so zoom until a new
        // draw is actually in flight.
        set_zoom(&view, view.pdf_actual_zoom() * 2.0);
        view.cancel_pdf_sharp();
        view.sharpen_visible();
        crate::test_support::pump_until("a sharp worker is running", || {
            crate::jobs::live_workers() >= 1
        });
        let old_draw = view.pdf.zoom_gen.load(Ordering::Acquire);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(90, 160)));
        view.release_pdf_sharp();
        wait_pdf_laid_out(&view);
        pump_pdf(&view, 5_000, "the new file is idle", || {
            view.pdf.inflight.get() == 0
                && view.pdf.sharp_timer.borrow().is_none()
                && crate::jobs::live_workers() == 0
        });
        assert_eq!(crate::jobs::live_workers(), 0);
        let delivered = view.pdf.delivered.borrow().clone();
        assert!(
            !delivered.contains(&old_draw),
            "the old document's draw was applied: {delivered:?}"
        );
        let (width, height) = view.page_points();
        assert!(
            (width - 90.0).abs() < 1.0 && (height - 160.0).abs() < 1.0,
            "the old page stayed on screen: {width}x{height}"
        );
    }

    #[gtk::test]
    fn pdf_zoom_spam_delivers_only_the_last_generation() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        view.park_pdf_sharp();
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        wait_pdf_laid_out(&view);
        let base = view.pdf_actual_zoom();
        for factor in [2.0, 3.0, 4.0] {
            set_zoom(&view, base * factor);
            view.cancel_pdf_sharp();
            view.sharpen_visible();
        }
        let last = view.pdf.zoom_gen.load(Ordering::Acquire);
        view.release_pdf_sharp();
        pump_pdf(&view, 5_000, "the newest zoom is drawn", || {
            view.pdf.inflight.get() == 0 && view.pdf.sharp_timer.borrow().is_none()
        });
        let delivered = view.pdf.delivered.borrow().clone();
        assert_eq!(delivered, vec![last], "zoom spam delivered {delivered:?}");
    }

    #[derive(Clone, Debug, PartialEq)]
    struct PdfSnap {
        scroll: (f64, f64),
        points: Vec<Option<(f64, f64)>>,
        layout: Vec<Option<(f64, f64)>>,
    }

    fn pdf_snap(view: &MediaView) -> PdfSnap {
        PdfSnap {
            scroll: (
                view.scroll.vadjustment().value(),
                view.scroll.hadjustment().value(),
            ),
            points: view.pdf.page_pts.borrow().clone(),
            layout: view.pdf.page_layout.borrow().clone(),
        }
    }

    #[gtk::test]
    fn pdf_tile_keeps_scroll_and_page_size() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 320);
        assert!(view.show(PreviewKind::Pdf, &two_page_box_pdf(800, 900)));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack());
        set_zoom(&view, view.pdf_actual_zoom() * 8.0);
        crate::test_support::pump_until("zoom scroll settles", || {
            view.pending_scroll.get().is_none() && !view.chrome_queued.get()
        });
        let before = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&before);
        let wait = view.clone();
        crate::test_support::pump_until_for(
            move || pdf_sharp_wait(&wait, "a sharp tile lands"),
            30_000,
            || {
                let ready = view.pdf.sharp_timer.borrow().is_none()
                    && view.pdf.inflight.get() == 0
                    && view.tiles.borrow().first().is_some_and(|tile| {
                        tile.paintable().is_some_and(|paint| {
                            let w = paint.intrinsic_width();
                            let h = paint.intrinsic_height();
                            w > 0 && h > 0 && w <= 8192 && h <= 8192
                        })
                    });
                if !ready {
                    *slot.borrow_mut() = Some(pdf_snap(&view));
                    return false;
                }
                true
            },
        );
        let after = pdf_snap(&view);
        let prev = before
            .borrow()
            .clone()
            .expect("a sample from before the tile");
        assert_eq!(after.scroll, prev.scroll, "scroll position");
        assert_eq!(after.points, prev.points, "page sizes");
        assert_eq!(after.layout, prev.layout, "page layout");
    }

    #[gtk::test]
    fn pdf_small_scroll_queues_nothing_and_a_big_scroll_queues_one() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 480, 320);
        assert!(view.show(PreviewKind::Pdf, &two_page_box_pdf(800, 900)));
        wait_pdf_laid_out(&view);
        assert!(view.is_pdf_stack());
        set_zoom(&view, view.pdf_actual_zoom() * 8.0);
        pump_pdf(&view, 5_000, "the stacked tile is ready", || {
            view.pdf.sharp_timer.borrow().is_none()
                && view.pdf.inflight.get() == 0
                && view.tiles.borrow().first().is_some_and(|tile| {
                    tile.paintable().is_some_and(|paint| {
                        let w = paint.intrinsic_width();
                        let h = paint.intrinsic_height();
                        w > 0 && h > 0 && w <= 8192 && h <= 8192
                    })
                })
        });
        let tile = view.tiles.borrow().first().cloned().expect("tile picture");
        let paint = tile.paintable().expect("tile texture");
        assert!(paint.intrinsic_width() <= 8192 && paint.intrinsic_height() <= 8192);
        let pictures = view.pictures.borrow();
        let request = pictures.first().expect("page").size_request();
        drop(pictures);
        let sent = view.pdf.jobs_sent.get();
        let vadj = view.scroll.vadjustment();
        let start = vadj.value();
        vadj.set_value(start + 24.0);
        crate::test_support::pump_until("the small scroll's sharp pass finished", || {
            view.pdf.sharp_timer.borrow().is_none() && view.pdf.inflight.get() == 0
        });
        assert_eq!(
            view.pdf.jobs_sent.get(),
            sent,
            "a scroll inside the tile queues nothing"
        );
        let pictures = view.pictures.borrow();
        assert_eq!(pictures.first().expect("page").size_request(), request);
        drop(pictures);
        view.scroll.vadjustment().set_value(start + 3000.0);
        crate::test_support::pump_until("the big scroll queues one tile", || {
            view.pdf.sharp_timer.borrow().is_none()
                && view.pdf.inflight.get() == 0
                && view.pdf.jobs_sent.get() > sent
        });
        assert_eq!(
            view.pdf.jobs_sent.get(),
            sent + 1,
            "a scroll that leaves the tile queues one job"
        );
    }

    fn solid_raster(width: i32, height: i32) -> pdf::PageRaster {
        let stride = usize::try_from(width).expect("width") * 4;
        let rows = usize::try_from(height).expect("height");
        pdf::PageRaster {
            width,
            height,
            stride,
            rgba: vec![180; stride * rows],
            width_pt: 800.0,
            height_pt: 900.0,
        }
    }

    fn two_page_box_pdf(width: i32, height: i32) -> Vec<u8> {
        let page = format!(
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << >> >>"
        );
        let stream = format!("1 0 0 rg 0 0 {width} {height} re f\n");
        let mut body = Vec::new();
        body.extend_from_slice(b"%PDF-1.4\n");
        let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
        let o2 = push_pdf_obj(
            &mut body,
            2,
            b"<< /Type /Pages /Kids [3 0 R 5 0 R] /Count 2 >>",
        );
        let o3 = push_pdf_obj(&mut body, 3, page.as_bytes());
        let o4 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"4 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream.as_bytes());
        body.extend_from_slice(b"endstream\nendobj\n");
        let o5 = push_pdf_obj(&mut body, 5, page.as_bytes());
        let o6 = u32::try_from(body.len()).expect("stream offset");
        body.extend_from_slice(b"6 0 obj\n");
        body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
        body.extend_from_slice(stream.as_bytes());
        body.extend_from_slice(b"endstream\nendobj\n");
        let xref_start = body.len();
        body.extend_from_slice(b"xref\n0 7\n");
        body.extend_from_slice(b"0000000000 65535 f \n");
        for off in [o1, o2, o3, o4, o5, o6] {
            body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
        }
        body.extend_from_slice(
            format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n")
                .as_bytes(),
        );
        body
    }

    fn image_tex_at(view: &MediaView, x: f64, y: f64) -> (f64, f64) {
        let (tw, th) = view.first_tex_size().expect("image");
        let (vw, vh) = view.viewport();
        let z = view.displayed_scale();
        let (px, py) = view.canvas.pan();
        let ox = image_axis_origin(vw, tw * z, px);
        let oy = image_axis_origin(vh, th * z, py);
        ((x - ox) / z, (y - oy) / z)
    }

    #[test]
    fn touch_source_is_only_a_touchscreen() {
        assert!(source_is_touch(Some(gdk::InputSource::Touchscreen)));
        assert!(!source_is_touch(None));
        assert!(!source_is_touch(Some(gdk::InputSource::Mouse)));
        assert!(!source_is_touch(Some(gdk::InputSource::Touchpad)));
        assert!(!source_is_touch(Some(gdk::InputSource::Pen)));
    }

    #[gtk::test]
    fn zoom_ladder_keys_buttons_and_touch() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 320, 240);
        assert_eq!(
            view.zoom_in.tooltip_text().as_deref(),
            Some("Zoom in (Ctrl++)")
        );
        assert_eq!(
            view.zoom_out.tooltip_text().as_deref(),
            Some("Zoom out (Ctrl+−)")
        );
        assert!(view.show(PreviewKind::Raster, &png(1600, 1200)));
        crate::test_support::pump_until_for(
            || "the image is laid out".to_string(),
            10_000,
            || {
                let scale = view.displayed_scale();
                view.first_tex_size().is_some()
                    && view.canvas.width() > 100
                    && view.canvas.height() > 8
                    && !view.chrome_queued.get()
                    && view.zoom_label.label().as_str() == format!("{}%", zoom_percent(scale, 1.0))
            },
        );
        let image_rows = menu_entries(&view.zoom_menu.menu_model().expect("image menu"));
        assert!(image_rows.iter().all(|(label, _)| label != "Automatic"));

        set_zoom(&view, 1.37);
        assert_eq!(view.zoom_label.label().as_str(), "137%");
        assert!(press_viewer_key(
            &view,
            gdk::Key::plus,
            gdk::ModifierType::CONTROL_MASK
        ));
        assert_eq!(view.zoom_label.label().as_str(), "150%");
        assert!((view.zoom.get() - 1.5).abs() < 1e-6);
        assert_eq!(zoom_state(&view), "1.5");
        assert_eq!(view.zoom_mode.get(), ZoomMode::Scale);

        assert!(press_viewer_key(
            &view,
            gdk::Key::KP_Add,
            gdk::ModifierType::SHIFT_MASK
        ));
        assert_eq!(view.zoom_label.label().as_str(), "175%");
        assert_eq!(zoom_state(&view), "");
        assert!(accessible_matches(&view.zoom_label, "Zoom 175%"));

        set_zoom(&view, 8.0);
        assert_eq!(view.zoom_label.label().as_str(), "800%");
        assert!(!view.zoom_in.is_sensitive());
        assert!(view.zoom_out.is_sensitive());
        assert!(accessible_matches(&view.zoom_in, "Zoom in (at maximum)"));
        assert!(accessible_matches(&view.zoom_out, "Zoom out to 600%"));
        view.zoom_in.emit_clicked();
        assert!((view.zoom.get() - 8.0).abs() < 1e-9);

        set_zoom(&view, 0.25);
        assert_eq!(view.zoom_label.label().as_str(), "25%");
        assert!(!view.zoom_out.is_sensitive());
        assert!(view.zoom_in.is_sensitive());
        assert!(accessible_matches(&view.zoom_out, "Zoom out (at minimum)"));
        assert!(accessible_matches(&view.zoom_in, "Zoom in to 50%"));
        view.zoom_out.emit_clicked();
        assert!((view.zoom.get() - 0.25).abs() < 1e-9);

        set_zoom(&view, 1.0);
        let tap = (70.0, 50.0);
        let before = image_tex_at(&view, tap.0, tap.1);
        view.on_double(true, Some(tap));
        assert_eq!(view.zoom_label.label().as_str(), "125%");
        assert!((view.zoom.get() - 1.25).abs() < 1e-6);
        let after = image_tex_at(&view, tap.0, tap.1);
        assert!(
            (after.0 - before.0).abs() < 0.75 && (after.1 - before.1).abs() < 0.75,
            "canvas point {before:?} moved to {after:?}"
        );

        set_zoom(&view, 8.0);
        view.on_double(true, Some(tap));
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_ne!(view.zoom_label.label().as_str(), "800%");

        set_zoom(&view, 1.0);
        double_click_canvas(&view);
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert_ne!(view.zoom_label.label().as_str(), "125%");

        set_zoom(&view, 1.5);
        view.begin_pinch();
        let pinched = view.zoom.get();
        view.on_double(true, Some(tap));
        let (click, _) = canvas_gestures(&view);
        click.emit_by_name::<()>("pressed", &[&2i32, &tap.0, &tap.1]);
        assert!((view.zoom.get() - pinched).abs() < 1e-9);
        assert!(view.pinching.get());
        view.end_pinch(None);

        let svg = br#"<svg xmlns="http://www.w3.org/2000/svg" width="8192" height="64"><rect width="8192" height="64" fill="red"/></svg>"#;
        assert!(view.show(PreviewKind::Svg, svg));
        crate::test_support::pump_until_for(
            || "the svg is laid out".to_string(),
            10_000,
            || {
                let factor = view.raster_factor.get();
                view.first_tex_size().is_some()
                    && view.canvas.width() > 100
                    && !view.chrome_queued.get()
                    && (factor - 2.0).abs() < 1e-6
                    && view.zoom_label.label().as_str()
                        == format!("{}%", zoom_percent(view.displayed_scale(), factor))
            },
        );
        assert!(
            (view.raster_factor.get() - 2.0).abs() < 1e-6,
            "factor {}",
            view.raster_factor.get()
        );
        set_zoom(&view, 6.0);
        assert_eq!(view.zoom_label.label().as_str(), "300%");
        assert!(view.zoom_in.is_sensitive());
        view.zoom_in.emit_clicked();
        assert_eq!(view.zoom_label.label().as_str(), "400%");
        assert!((view.zoom.get() - 8.0).abs() < 1e-6);
        assert!(!view.zoom_in.is_sensitive());
        assert!(accessible_matches(&view.zoom_in, "Zoom in (at maximum)"));
        view.zoom_in.emit_clicked();
        assert!((view.zoom.get() - 8.0).abs() < 1e-9);
        view.on_double(true, Some((40.0, 40.0)));
        assert_eq!(view.layout.get(), MediaLayout::Fit);
        assert!(view.zoom.get() < 8.0);
        drop(_win);

        let view = MediaView::new();
        let _win = present(&view, 480, 360);
        assert!(view.show(PreviewKind::Pdf, &two_page_tall_pdf()));
        crate::test_support::pump_until_for(
            || "the stack is laid out".to_string(),
            10_000,
            || view.is_pdf_stack() && view.scroll.width() > 200 && view.first_tex_size().is_some(),
        );
        assert!(view.is_pdf_stack());
        assert_eq!(zoom_state(&view), "auto");
        choose_zoom(&view, "1");
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        let vadj = view.scroll.vadjustment();
        assert!(
            vadj.upper() > vadj.page_size() + 40.0,
            "upper {} page {}",
            vadj.upper(),
            vadj.page_size()
        );
        vadj.set_value(40.0);
        let scrolled = vadj.value();
        assert!(scrolled > 20.0, "scroll landed at {scrolled}");
        let tap_x = 24.0;
        let tap_y = 55.0;
        let (fx, fy) = view.pages_double_focus(tap_x, tap_y);
        assert!((fy - (scrolled + tap_y)).abs() < 0.5);
        let old = view.displayed_scale();
        view.on_double(true, Some((fx, fy)));
        assert_eq!(view.zoom_label.label().as_str(), "125%");
        assert_eq!(zoom_state(&view), "1.25");
        let new = view.displayed_scale();
        let after = view.scroll.vadjustment().value() + tap_y;
        let expect = fy * (new / old);
        assert!(
            (after - expect).abs() < 2.0,
            "stack point {after} expected {expect}"
        );

        set_zoom(&view, view.pdf_actual_zoom() * 8.0);
        assert_eq!(view.zoom_label.label().as_str(), "800%");
        assert!(!view.zoom_in.is_sensitive());
        view.on_double(true, Some((fx, fy)));
        assert_eq!(zoom_state(&view), "fit-width");
        drop(_win);

        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        crate::test_support::pump_until_for(
            || {
                format!(
                    "the page is at 100% automatic, state {} label {}",
                    zoom_state(&view),
                    view.zoom_label.label()
                )
            },
            10_000,
            || {
                !view.is_pdf_stack()
                    && view.canvas.width() > 200
                    && view.first_tex_size().is_some()
                    && zoom_state(&view) == "auto"
                    && view.zoom_label.label().as_str() == "100%"
            },
        );
        assert_eq!(zoom_state(&view), "auto");
        assert_eq!(view.zoom_label.label().as_str(), "100%");
        assert!(press_viewer_key(
            &view,
            gdk::Key::equal,
            gdk::ModifierType::empty()
        ));
        assert_ne!(zoom_state(&view), "auto");
        assert_eq!(view.zoom_label.label().as_str(), "125%");
        let step = pdf_render_step(view.displayed_scale(), view.display_scale());
        crate::test_support::pump_until_for(
            || format!("a ladder step sharpens to {step}"),
            10_000,
            || view.shown_step_is(0, step),
        );
        assert!(view.shown_step_is(0, step));
        double_click_canvas(&view);
        assert_eq!(zoom_state(&view), "fit-width");
    }

    #[gtk::test]
    fn pdf_setting_changes_automatic_and_leaves_a_chosen_zoom() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let win = present(&view, 900, 700);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        wait_pdf_laid_out(&view);
        assert!(view.automatic_for_test());
        let capped = view.displayed_scale_for_test();
        view.set_pdf_automatic_choice(PdfAutomaticChoice::Percent(200));
        let wider = view.displayed_scale_for_test();
        assert!(
            wider > capped + 0.05,
            "200% cap {wider} should pass the 100% cap {capped}"
        );
        assert!(view.automatic_for_test());
        view.set_pdf_automatic_choice(PdfAutomaticChoice::FitWidth);
        let fit_w = view.displayed_scale_for_test();
        assert!(
            fit_w + 0.02 >= wider,
            "fit width {fit_w} should be at least the 200% cap {wider}"
        );
        view.set_pdf_automatic_choice(PdfAutomaticChoice::FitPage);
        let page = view.displayed_scale_for_test();
        assert!(view.automatic_for_test());
        assert!(
            (page - view.page_contain_scale()).abs() < 0.05,
            "fit page {page} should contain the page"
        );
        choose_zoom(&view, "fit-width");
        assert!(!view.automatic_for_test());
        let chosen = view.displayed_scale_for_test();
        view.set_pdf_automatic_choice(PdfAutomaticChoice::Percent(100));
        assert!(!view.automatic_for_test());
        assert!(
            (view.displayed_scale_for_test() - chosen).abs() < 0.04,
            "a chosen zoom stays put when the setting changes"
        );
        drop(win);
    }
}
