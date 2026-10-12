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
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::AdwDialogExt;
use gtk::gdk;
use gtk::gdk::prelude::{DeviceExt, PaintableExt};
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::*;

use super::canvas::MediaCanvas;
use super::link_review;
use super::media::{self, PreviewKind};
use super::paint;
use super::pdf;
use super::pdf_links::{self, LinkOutcome, LinkReview, OpenChoice, PageLinks};
use super::safety;
use super::view::{
    at_ladder_limit, clamp_scroll, clamp_zoom, contain_scale, content_height, cover_scale,
    fit_displayed_scale, image_center_pan, image_dest_rect, image_drag_pan, image_zoom_for_percent,
    image_zoom_pan, kinetic_clamp_vel, kinetic_step, ladder_step, lazy_range, next_page,
    offset_for_page, page_at_center, page_can_next, page_can_prev, page_label, pdf_automatic_zoom,
    pdf_chrome_visible, pdf_px_per_pt, pdf_render_step, pdf_sharp_pages, pdf_zoom_for_percent,
    pinch_apply_clamped, prev_page, snap_layout_px, stack_fill_scale, stack_fit_scale,
    tile_covers_view, tile_rect, wheel_zoom_multiplier, zoom_about, zoom_percent, zoom_request,
    MediaLayout, PdfAutomaticChoice, LAZY_PAGE_RADIUS, PAGE_GAP, PDF_TILE_GRID, PDF_TILE_MARGIN,
    ZOOM_MENU_PRESETS, ZOOM_MIN,
};
use crate::jobs::{JobHandle, JobRunner};

/// Tooltip on Zoom in. Plain, Shift, and Ctrl all take the next ladder step.
const ZOOM_IN_TIP: &str = "Zoom in (Ctrl++)";
/// Tooltip on Zoom out. The minus is U+2212, matching the shortcut label.
const ZOOM_OUT_TIP: &str = "Zoom out (Ctrl+−)";

/// Quiet time after a zoom before a sharp PDF raster starts.
const PDF_SHARP_WAIT: Duration = Duration::from_millis(200);

/// Failed size or link reads for one page of this file. After this many,
/// that page is not asked again until the file changes.
const PDF_READ_FAIL_CAP: u8 = 3;
/// Sharp textures, counted by their RGBA bytes.
const PDF_SHARP_CACHE_MAX: usize = 256 * 1024 * 1024;

static NEXT_RASTER_SLOT: AtomicU64 = AtomicU64::new(1);

struct SharpSlot {
    texture: gdk::Texture,
    bytes: usize,
    used: u64,
}

/// Origin and size of one sharp tile, in full-resolution page pixels.
type PdfTile = (i32, i32, u16, u16);

struct PdfJob {
    gen: u32,
    zoom_gen: u64,
    page: u32,
    step: i32,
    px_per_pt: f64,
    tile: Option<PdfTile>,
    bytes: Arc<[u8]>,
    /// Read the page count and every page size. No second parse.
    measure_all: bool,
    /// Read one page size only. No pixels.
    measure: bool,
    /// Parse link rectangles only. No pixels.
    links: bool,
}

struct PdfDone {
    gen: u32,
    zoom_gen: u64,
    page: u32,
    step: i32,
    tile: Option<PdfTile>,
    raster: Option<pdf::PageRaster>,
    /// The open job's page count and sizes. Empty for every other job.
    measure_all: bool,
    measured: Option<pdf::OpenMeasure>,
    measure: bool,
    links: bool,
    points: Option<(f64, f64)>,
    link_page: Option<PageLinks>,
}

/// What one sharp pass should draw. Missing page size waits for a measure.
enum SharpRegion {
    Wait,
    Page,
    Tile(PdfTile),
}

struct PdfBridge {
    tx: mpsc::Sender<PdfJob>,
    rx: mpsc::Receiver<PdfDone>,
}

/// What the zoom menu checks. A free zoom uses [`ZoomMode::Scale`].
/// [`ZoomMode::Automatic`] is the size a PDF uses until the user zooms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ZoomMode {
    Scale,
    FitWidth,
    FitPage,
    Automatic,
}

/// Shared page body. Clones of [`MediaView`] share it. A callback keeps a
/// [`WeakMediaView`] so a closed page can be freed while work is still running.
pub struct MediaBody {
    pub root: gtk::Overlay,
    stack: gtk::Stack,
    canvas: MediaCanvas,
    pages_box: gtk::Box,
    scroll: gtk::ScrolledWindow,
    fit: gtk::ToggleButton,
    fill: gtk::ToggleButton,
    zoom_out: gtk::Button,
    zoom_label: gtk::Label,
    zoom_menu: gtk::MenuButton,
    zoom_action: gio::SimpleAction,
    zoom_in: gtk::Button,
    page_prev: gtk::Button,
    page_next: gtk::Button,
    page_label: gtk::Label,
    page_box: gtk::Box,
    /// One `Arc` of the open file. Sharp jobs clone it instead of copying.
    bytes: Rc<RefCell<Option<Arc<[u8]>>>>,
    kind: Rc<Cell<Option<PreviewKind>>>,
    page: Rc<Cell<u32>>,
    pages: Rc<Cell<u32>>,
    layout: Rc<Cell<MediaLayout>>,
    zoom: Rc<Cell<f64>>,
    raster_factor: Rc<Cell<f64>>,
    pinch_base: Rc<Cell<f64>>,
    pinching: Rc<Cell<bool>>,
    pending_scroll: Rc<Cell<Option<(f64, f64)>>>,
    kinetic_vx: Rc<Cell<f64>>,
    kinetic_vy: Rc<Cell<f64>>,
    kinetic_t: Rc<Cell<i64>>,
    kinetic_ticking: Rc<Cell<bool>>,
    dragging: Rc<Cell<bool>>,
    drag_start_x: Rc<Cell<f64>>,
    drag_start_y: Rc<Cell<f64>>,
    drag_last_t: Rc<Cell<i64>>,
    drag_last_x: Rc<Cell<f64>>,
    drag_last_y: Rc<Cell<f64>>,
    last_scroll_surface: Rc<Cell<bool>>,
    scroll_panning: Rc<Cell<bool>>,
    pictures: Rc<RefCell<Vec<gtk::Picture>>>,
    /// Sharp tile laid over each stacked page. Empty for a single page.
    tiles: Rc<RefCell<Vec<gtk::Picture>>>,
    textures: Rc<RefCell<Vec<Option<gdk::Texture>>>>,
    gen: Rc<Cell<u32>>,
    idle_queued: Rc<Cell<bool>>,
    chrome_queued: Rc<Cell<bool>>,
    syncing: Rc<Cell<bool>>,
    zoom_mode: Rc<Cell<ZoomMode>>,
    /// Automatic cap from PDF settings. Default 100% until a gear choice arrives.
    pdf_auto: Rc<Cell<PdfAutomaticChoice>>,
    /// Page 1 size in PDF points. `(0, 0)` when the open file is not a PDF.
    page_pt: Rc<Cell<(f64, f64)>>,
    /// Logical CSS pixels per page, from the page's point size at 96 dpi.
    page_layout: Rc<RefCell<Vec<Option<(f64, f64)>>>>,
    /// Page size in PDF points. Page 1 also lives in [`Self::page_pt`].
    page_pts: Rc<RefCell<Vec<Option<(f64, f64)>>>>,
    sharp_timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// Cache key: page, zoom step, and the tile rect. `None` is a full page.
    sharp_cache: Rc<RefCell<HashMap<(u32, i32, Option<PdfTile>), SharpSlot>>>,
    sharp_bytes: Rc<Cell<usize>>,
    sharp_clock: Rc<Cell<u64>>,
    shown_step: Rc<RefCell<Vec<Option<i32>>>>,
    shown_tile: Rc<RefCell<Vec<Option<PdfTile>>>>,
    zoom_gen: Arc<AtomicU64>,
    pdf_bridge: Rc<RefCell<Option<PdfBridge>>>,
    pdf_inflight: Rc<Cell<usize>>,
    /// Render jobs handed to the worker. Measure and link jobs are not counted.
    #[cfg(test)]
    pdf_jobs_sent: Rc<Cell<u64>>,
    pdf_polling: Rc<Cell<bool>>,
    /// The open-file measure is already in flight.
    pdf_open_measure: Rc<Cell<bool>>,
    /// Failed open measures for this file. Cleared when the file changes.
    pdf_open_fails: Rc<Cell<u8>>,
    /// Last open-measure failure. The editor shows the binary page.
    on_unreadable: Rc<RefCell<Option<Rc<dyn Fn()>>>>,
    /// Open measures handed to the worker. One per open, not per page.
    #[cfg(test)]
    pdf_measure_sent: Rc<Cell<u64>>,
    /// Pages that already have a size read in flight.
    pdf_measure: Rc<RefCell<Vec<u32>>>,
    /// Failed size reads for one page of this file. The key is page and generation.
    pdf_measure_failed: Rc<RefCell<HashMap<(u32, u32), u8>>>,
    /// Pages whose link parse is already in flight.
    pdf_link_jobs: Rc<RefCell<Vec<u32>>>,
    /// Failed link parses for one page of this file. The key is page and generation.
    pdf_link_failed: Rc<RefCell<HashMap<(u32, u32), u8>>>,
    link_pages: Rc<RefCell<Vec<Option<PageLinks>>>>,
    link_focus: Rc<Cell<Option<(u32, usize)>>>,
    link_hover: Rc<Cell<bool>>,
    link_press: Rc<Cell<Option<(f64, f64)>>>,
    link_pending: Rc<RefCell<Option<glib::SourceId>>>,
    link_shell: Rc<RefCell<Option<LinkShell>>>,
    link_rings: Rc<RefCell<Vec<gtk::Fixed>>>,
    #[cfg(test)]
    link_launches: Rc<RefCell<Vec<String>>>,
    chrome: gtk::Box,
    raster_runner: JobRunner,
    raster_job: Rc<RefCell<Option<JobHandle>>>,
    raster_slot: u64,
    limit_open: gtk::Button,
    external_root: Rc<RefCell<Option<PathBuf>>>,
    external_rel: Rc<RefCell<Option<PathBuf>>>,
    #[cfg(test)]
    raster_gate: Rc<RefCell<Option<Arc<AtomicBool>>>>,
    #[cfg(test)]
    raster_gens: Rc<RefCell<Vec<u32>>>,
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

fn upgrade_media(body: &std::rc::Weak<MediaBody>) -> Option<MediaView> {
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

struct LinkShell {
    popover: Option<gtk::Popover>,
    dialog: Option<adw::Dialog>,
    copy: Option<gtk::Button>,
    copy_label: String,
    original: String,
    review: LinkReview,
    timer: Option<glib::SourceId>,
    anchor_link: Option<(u32, usize)>,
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
        let limit_page = adw::StatusPage::new();
        limit_page.set_title("Too large");
        limit_page.set_description(Some(safety::RASTER_TOO_LARGE));
        let limit_open = gtk::Button::with_label("Open externally");
        limit_open.set_sensitive(false);
        limit_open.add_css_class("pill");
        let external_root: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        let external_rel: Rc<RefCell<Option<PathBuf>>> = Rc::new(RefCell::new(None));
        {
            let root_slot = Rc::clone(&external_root);
            let rel_slot = Rc::clone(&external_rel);
            limit_open.connect_clicked(move |_| {
                let root = root_slot.borrow().clone();
                let rel = rel_slot.borrow().clone();
                if let (Some(root), Some(rel)) = (root, rel) {
                    safety::launch_jailed_file(None, &root, &rel);
                }
            });
        }
        limit_page.set_child(Some(&limit_open));
        stack.add_named(&limit_page, Some("limit"));
        let fit = chrome_toggle("zoom-fit-best-symbolic", "Fit to window", "Fit");
        let fill = chrome_toggle("view-fullscreen-symbolic", "Fill window", "Fill");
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
        let view = Self {
            body: Rc::new(MediaBody {
                root,
                stack,
                canvas,
                pages_box,
                scroll,
                fit,
                fill,
                zoom_out,
                zoom_label,
                zoom_menu,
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
                pdf_auto: Rc::new(Cell::new(PdfAutomaticChoice::Percent(100))),
                page_pt: Rc::new(Cell::new((0.0, 0.0))),
                page_layout: Rc::new(RefCell::new(Vec::new())),
                page_pts: Rc::new(RefCell::new(Vec::new())),
                sharp_timer: Rc::new(RefCell::new(None)),
                sharp_cache: Rc::new(RefCell::new(HashMap::new())),
                sharp_bytes: Rc::new(Cell::new(0)),
                sharp_clock: Rc::new(Cell::new(0)),
                shown_step: Rc::new(RefCell::new(Vec::new())),
                shown_tile: Rc::new(RefCell::new(Vec::new())),
                zoom_gen: Arc::new(AtomicU64::new(0)),
                pdf_bridge: Rc::new(RefCell::new(None)),
                pdf_inflight: Rc::new(Cell::new(0)),
                #[cfg(test)]
                pdf_jobs_sent: Rc::new(Cell::new(0)),
                pdf_polling: Rc::new(Cell::new(false)),
                pdf_open_measure: Rc::new(Cell::new(false)),
                pdf_open_fails: Rc::new(Cell::new(0)),
                on_unreadable: Rc::new(RefCell::new(None)),
                #[cfg(test)]
                pdf_measure_sent: Rc::new(Cell::new(0)),
                pdf_measure: Rc::new(RefCell::new(Vec::new())),
                pdf_measure_failed: Rc::new(RefCell::new(HashMap::new())),
                pdf_link_jobs: Rc::new(RefCell::new(Vec::new())),
                pdf_link_failed: Rc::new(RefCell::new(HashMap::new())),
                link_pages: Rc::new(RefCell::new(Vec::new())),
                link_focus: Rc::new(Cell::new(None)),
                link_hover: Rc::new(Cell::new(false)),
                link_press: Rc::new(Cell::new(None)),
                link_pending: Rc::new(RefCell::new(None)),
                link_shell: Rc::new(RefCell::new(None)),
                link_rings: Rc::new(RefCell::new(Vec::new())),
                #[cfg(test)]
                link_launches: Rc::new(RefCell::new(Vec::new())),
                chrome,
                raster_runner: JobRunner::new(),
                raster_job: Rc::new(RefCell::new(None)),
                raster_slot: NEXT_RASTER_SLOT.fetch_add(1, Ordering::Relaxed),
                limit_open,
                external_root,
                external_rel,
                #[cfg(test)]
                raster_gate: Rc::new(RefCell::new(None)),
                #[cfg(test)]
                raster_gens: Rc::new(RefCell::new(Vec::new())),
            }),
        };
        view.bind();
        view
    }

    fn bind(&self) {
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
                if view.pinching.get() || !view.can_pan() {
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
        super::previewers::svg::cancel(self);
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
        self.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.canvas.set_texture(None);
        self.canvas.clear_tile();
        self.canvas.set_view(MediaLayout::Fit, 1.0, 0.0, 0.0);
        self.clear_pages();
        self.install_zoom_menu();
        self.sync_chrome();
    }

    #[must_use]
    pub fn same_bytes(&self, bytes: &[u8]) -> bool {
        self.bytes.borrow().as_deref() == Some(bytes)
    }

    pub fn show(&self, kind: PreviewKind, bytes: &[u8]) -> bool {
        self.dismiss_links();
        super::previewers::raster::cancel(self);
        super::previewers::svg::cancel(self);
        match kind {
            PreviewKind::Pdf => self.show_pdf(bytes),
            PreviewKind::Raster => super::previewers::raster::open(self, bytes),
            PreviewKind::Svg => super::previewers::svg::open(self, bytes),
        }
    }

    /// One page, no pixels, until the open measure answers.
    fn show_pdf(&self, bytes: &[u8]) -> bool {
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
        self.page_pt.set((0.0, 0.0));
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
        self.page_pt.set((0.0, 0.0));
        self.raster_factor.set(1.0);
        self.stop_kinetic();
        self.dragging.set(false);
        self.stack.set_visible_child_name("image");
        self.clear_pages();
        self.canvas.set_texture(None);
        gen
    }

    fn finish_still_image(&self, texture: gdk::Texture) {
        self.sync_pdf_canvas_content();
        self.textures.replace(vec![Some(texture.clone())]);
        self.canvas.set_texture(Some(texture));
        self.canvas.set_view(MediaLayout::Fit, 1.0, 0.0, 0.0);
        self.set_canvas_cursor(false);
        self.sync_chrome();
        self.install_zoom_menu();
    }

    pub(crate) fn present_raster_limit(&self) {
        super::previewers::raster::cancel(self);
        super::previewers::svg::cancel(self);
        self.gen.set(self.gen.get().wrapping_add(1));
        self.reset_pdf_sharp();
        self.bytes.replace(None);
        self.kind.set(Some(PreviewKind::Raster));
        self.page.set(0);
        self.pages.set(1);
        self.layout.set(MediaLayout::Fit);
        self.zoom.set(1.0);
        self.zoom_mode.set(ZoomMode::FitPage);
        self.page_pt.set((0.0, 0.0));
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
        self.raster_gens.borrow_mut().push(gen);
        self.finish_still_image(texture);
    }

    pub(crate) fn note_raster_target(&self, root: Option<&Path>, rel: Option<&Path>) {
        *self.external_root.borrow_mut() = root.map(Path::to_path_buf);
        *self.external_rel.borrow_mut() = rel.map(Path::to_path_buf);
        let has_root = self.external_root.borrow().is_some();
        let has_rel = self.external_rel.borrow().is_some();
        self.limit_open.set_sensitive(has_root && has_rel);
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

    #[must_use]
    pub(crate) fn raster_runner(&self) -> &JobRunner {
        &self.raster_runner
    }

    pub(crate) fn replace_raster_job(&self, job: Option<JobHandle>) {
        *self.raster_job.borrow_mut() = job;
    }

    #[must_use]
    pub(crate) fn raster_job_key(&self) -> String {
        format!("raster-{}", self.raster_slot)
    }

    #[must_use]
    pub(crate) fn raster_gate(&self) -> Option<Arc<AtomicBool>> {
        #[cfg(test)]
        {
            return self.raster_gate.borrow().clone();
        }
        #[cfg(not(test))]
        {
            None
        }
    }

    #[cfg(test)]
    pub(crate) fn set_raster_gate(&self, gate: Option<Arc<AtomicBool>>) {
        *self.raster_gate.borrow_mut() = gate;
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn painted_raster_gens(&self) -> Vec<u32> {
        self.raster_gens.borrow().clone()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn raster_limit_visible(&self) -> bool {
        self.stack.visible_child_name().as_deref() == Some("limit")
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn raster_limit_text(&self) -> String {
        let Some(child) = self.stack.child_by_name("limit") else {
            return String::new();
        };
        let Ok(page) = child.downcast::<adw::StatusPage>() else {
            return String::new();
        };
        page.description()
            .map(|text| text.to_string())
            .unwrap_or_default()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn limit_open_sensitive(&self) -> bool {
        self.limit_open.is_sensitive()
    }

    #[cfg(test)]
    pub(crate) fn activate_limit_open(&self) {
        self.limit_open.emit_clicked();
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

    fn clear_pages(&self) {
        while let Some(child) = self.pages_box.first_child() {
            self.pages_box.remove(&child);
        }
        self.pictures.borrow_mut().clear();
        self.tiles.borrow_mut().clear();
        self.textures.borrow_mut().clear();
        self.page_layout.borrow_mut().clear();
        self.page_pts.borrow_mut().clear();
        self.shown_step.borrow_mut().clear();
        self.shown_tile.borrow_mut().clear();
        self.link_rings.borrow_mut().clear();
        self.link_focus.set(None);
    }

    fn build_pages(&self, count: u32) {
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
            tile.set_can_shrink(false);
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
            self.link_rings.borrow_mut().push(fixed);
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

    fn raster_page(&self, index: u32) -> bool {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.ensure_link_page(index);
        }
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
            let Some(raster) = pdf::page_texture_at(bytes, index, 96.0 / 72.0) else {
                return false;
            };
            self.note_page_layout(index, raster.width_pt, raster.height_pt);
            if self.shown_step.borrow().get(i).copied().flatten().is_none() {
                self.set_shown_step(index, Some(0));
            }
            let Some(texture) = pdf::texture_from_raster(&raster) else {
                return false;
            };
            texture
        } else {
            let Some(texture) = paint::texture_from_media_bytes(kind, bytes) else {
                return false;
            };
            texture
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

    fn queue_neighbors(&self) {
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

    fn drop_far_pages(&self, lo: u32, hi: u32) {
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

    fn viewport(&self) -> (f64, f64) {
        if self.is_pdf_stack() {
            (
                f64::from(self.scroll.width().max(1)),
                f64::from(self.scroll.height().max(1)),
            )
        } else {
            self.canvas.viewport()
        }
    }

    fn first_tex_size(&self) -> Option<(f64, f64)> {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            if let Some(size) = self.tex_size_at(0) {
                return Some(size);
            }
        }
        self.texture_px_any()
    }

    fn tex_size_at(&self, index: usize) -> Option<(f64, f64)> {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            let known = self.page_layout.borrow().get(index).copied().flatten();
            if let Some(size) = known {
                return Some(size);
            }
            if index == 0 {
                let (w, h) = self.page_pt.get();
                if let Some((pw, ph)) = media::pdf_page_pixel_size(w, h) {
                    return Some((f64::from(pw), f64::from(ph)));
                }
            }
        }
        self.texture_px(index)
    }

    fn texture_px(&self, index: usize) -> Option<(f64, f64)> {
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

    fn texture_px_any(&self) -> Option<(f64, f64)> {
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
    fn shown_texture_px(&self, index: usize) -> Option<(i32, i32)> {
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

    fn pointer_focus(&self, ctl: &impl IsA<gtk::EventController>) -> Option<(f64, f64)> {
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

    fn begin_pinch(&self) {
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

    fn pinch_scale(&self, focus: Option<(f64, f64)>, delta: f64) {
        let old = self.displayed_scale();
        let min = self.zoom_min_scale();
        let z = pinch_apply_clamped(self.pinch_base.get(), delta, min);
        self.layout.set(MediaLayout::Zoom);
        self.zoom.set(z);
        self.refresh_view(false, focus, old);
    }

    fn end_pinch(&self, focus: Option<(f64, f64)>) {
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

    fn multiply_zoom(&self, multiplier: f64, focus: Option<(f64, f64)>) {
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
    fn step_zoom(&self, dir: i32, focus: Option<(f64, f64)>) {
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

    fn on_canvas_double(&self, gesture: &gtk::GestureClick, x: f64, y: f64) {
        if self.pinching.get() {
            return;
        }
        let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
        let touch = source_is_touch(gesture.current_event_device().map(|device| device.source()));
        self.on_double(touch, Some((x, y)));
    }

    /// Pages-box coordinates are inside the scrolled child. The focus point
    /// adds the scroll offset so the tap stays put in the viewport.
    fn on_pages_double(&self, gesture: &gtk::GestureClick, x: f64, y: f64) {
        if self.pinching.get() {
            return;
        }
        let touch = source_is_touch(gesture.current_event_device().map(|device| device.source()));
        self.on_double(touch, Some(self.pages_double_focus(x, y)));
    }

    fn pages_double_focus(&self, x: f64, y: f64) -> (f64, f64) {
        (
            x + self.scroll.hadjustment().value(),
            y + self.scroll.vadjustment().value(),
        )
    }

    /// Touch zooms in one step about `at`, or returns to fit at the top.
    /// A mouse double-click keeps the image toggle and the PDF Fit Width.
    fn on_double(&self, touch: bool, at: Option<(f64, f64)>) {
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

    fn pan_max(&self) -> Option<(f64, f64)> {
        if self.layout.get() != MediaLayout::Zoom {
            return None;
        }
        let (tw, th) = self.first_tex_size()?;
        let (vw, vh) = self.viewport();
        let z = self.zoom.get();
        Some(((tw * z - vw).max(0.0), (th * z - vh).max(0.0)))
    }

    fn can_pan(&self) -> bool {
        self.pan_max().is_some_and(|(mx, my)| mx > 0.0 || my > 0.0)
    }

    fn set_pan(&self, px: f64, py: f64) {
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

    fn pan_image(&self, dx: f64, dy: f64) {
        self.stop_kinetic();
        let (px, py) = self.canvas.pan();
        self.set_pan(px + dx, py + dy);
    }

    fn pan_surface(&self, dx: f64, dy: f64) {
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

    fn finish_surface_pan(&self) {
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

    fn stop_kinetic(&self) {
        self.kinetic_ticking.set(false);
        self.kinetic_vx.set(0.0);
        self.kinetic_vy.set(0.0);
        self.kinetic_t.set(0);
        self.scroll_panning.set(false);
        self.last_scroll_surface.set(false);
    }

    fn start_kinetic(&self, vx: f64, vy: f64) {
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
        let view = self.clone();
        self.canvas
            .add_tick_callback(move |_, clock| view.on_kinetic_tick(clock));
    }

    fn on_kinetic_tick(&self, clock: &gdk::FrameClock) -> glib::ControlFlow {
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

    fn set_canvas_cursor(&self, grabbing: bool) {
        if self.is_pdf_stack() {
            return;
        }
        if self.link_hover.get() && !grabbing {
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

    fn refresh_view(&self, reset: bool, focus: Option<(f64, f64)>, old_scale: f64) {
        if self.is_pdf_stack() {
            self.apply_pdf_layout(reset, focus, old_scale);
        } else {
            self.apply_image(reset, focus, old_scale);
        }
        self.sync_link_chrome();
    }

    fn apply_image(&self, reset: bool, focus: Option<(f64, f64)>, old_scale: f64) {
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

    fn paint_image(&self) {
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

    fn turn_page(&self, forward: bool) {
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

    fn scroll_to_page(&self, index: u32) {
        let z = self.displayed_scale();
        let heights = self.page_heights();
        let y = offset_for_page(index, &heights, PAGE_GAP * z);
        // A later flush would otherwise restore the place from before this jump.
        if let Some((x, _)) = self.pending_scroll.take() {
            self.pending_scroll.set(Some((x, y)));
        }
        self.scroll.vadjustment().set_value(y);
    }

    fn page_heights(&self) -> Vec<f64> {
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

    fn on_scroll(&self) {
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

    fn apply_pdf_layout(&self, reset_scroll: bool, focus: Option<(f64, f64)>, old_scale: f64) {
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

    fn flush_pending_scroll(&self) {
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

    fn content_size(&self, zoom: f64) -> (f64, f64) {
        let Some((tw, th)) = self.first_tex_size() else {
            return (1.0, 1.0);
        };
        let width = self.max_tex_width().unwrap_or(tw);
        let n = self.pages.get().max(1);
        (width * zoom, content_height(th, n, zoom, PAGE_GAP))
    }

    fn max_tex_width(&self) -> Option<f64> {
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

    fn apply_page_sizes(&self) {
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

    /// Width notifies can run before the allocation settles. One idle read
    /// picks up the size Fit and the PDF percent actually use.
    fn queue_chrome_sync(&self) {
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

    fn install_zoom_menu(&self) {
        let pdf = self.kind.get() == Some(PreviewKind::Pdf);
        self.zoom_menu.set_menu_model(Some(&zoom_preset_menu(pdf)));
    }

    fn sync_chrome(&self) {
        let layout = self.layout.get();
        let pdf = self.kind.get() == Some(PreviewKind::Pdf);
        self.fit.set_active(if pdf {
            self.zoom_mode.get() == ZoomMode::FitWidth
        } else {
            layout == MediaLayout::Fit
        });
        self.fill.set_active(layout == MediaLayout::Fill);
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

    fn zoom_menu_state(&self, has: bool) -> String {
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

    fn today_fit_mode(&self) -> ZoomMode {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            ZoomMode::FitWidth
        } else {
            ZoomMode::FitPage
        }
    }

    /// Whole page in the viewport. May be larger than actual size.
    fn page_contain_scale(&self) -> f64 {
        let Some((tw, th)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, vh) = self.viewport();
        contain_scale(tw, th, vw, vh)
    }

    /// Image width fits the viewport. Does not upscale.
    fn image_width_scale(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, _) = self.viewport();
        stack_fit_scale(tw, vw).min(1.0)
    }

    /// Fit Width scale: view width / page width. May exceed actual size.
    fn pdf_width_scale(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (vw, _) = self.viewport();
        stack_fit_scale(tw, vw)
    }

    fn display_scale(&self) -> f64 {
        let factor = self.root.scale_factor();
        if factor > 0 {
            f64::from(factor)
        } else {
            1.0
        }
    }

    fn page_points(&self) -> (f64, f64) {
        let pt = self.page_pt.get();
        if pt.0 > 0.0 && pt.1 > 0.0 && pt.0.is_finite() && pt.1.is_finite() {
            return pt;
        }
        self.first_tex_size()
            .map(|(tw, th)| (tw * 72.0 / 96.0, th * 72.0 / 96.0))
            .unwrap_or((72.0, 72.0))
    }

    /// Zoom that shows the page at actual size.
    fn pdf_actual_zoom(&self) -> f64 {
        let Some((tw, _)) = self.first_tex_size() else {
            return 1.0;
        };
        let (pt_w, _) = self.page_points();
        pdf_zoom_for_percent(tw, pt_w, self.display_scale(), 100.0)
    }

    /// Automatic zoom from the widest page, so a landscape page fits with the rest.
    fn automatic_pdf_scale(&self) -> f64 {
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
            return pdf_automatic_zoom(tw, th, pt_w, pt_h, vw, vh, scale, self.pdf_auto.get());
        }
        let Some((tw, th)) = self.first_tex_size() else {
            return 1.0;
        };
        let (pt_w, pt_h) = self.page_points();
        pdf_automatic_zoom(tw, th, pt_w, pt_h, vw, vh, scale, self.pdf_auto.get())
    }

    /// Store the PDF settings choice. An open PDF in Automatic refits now.
    pub(crate) fn set_pdf_automatic_choice(&self, choice: PdfAutomaticChoice) {
        self.pdf_auto.set(choice);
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

    fn stored_points(&self, index: usize) -> Option<(f64, f64)> {
        if let Some(pt) = self.page_pts.borrow().get(index).copied().flatten() {
            return Some(pt);
        }
        if index == 0 {
            let pt = self.page_pt.get();
            if pt.0 > 0.0 && pt.1 > 0.0 && pt.0.is_finite() && pt.1.is_finite() {
                return Some(pt);
            }
        }
        None
    }

    /// A first paint can report width 1. That is not a real viewport.
    fn viewport_width_ready(&self) -> bool {
        let width = if self.is_pdf_stack() {
            self.scroll.width()
        } else {
            self.canvas.width()
        };
        width > 1
    }

    fn pdf_mode_tracks_viewport(&self) -> bool {
        matches!(
            self.zoom_mode.get(),
            ZoomMode::Automatic | ZoomMode::FitWidth | ZoomMode::FitPage
        )
    }

    fn scale_for_pdf_mode(&self) -> f64 {
        match self.zoom_mode.get() {
            ZoomMode::Automatic => self.automatic_pdf_scale(),
            ZoomMode::FitWidth => self.pdf_width_scale(),
            ZoomMode::FitPage => self.page_contain_scale(),
            ZoomMode::Scale => self.zoom.get(),
        }
    }

    fn zoom_min_scale(&self) -> f64 {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            ZOOM_MIN
        } else {
            self.fit_scale()
        }
    }

    fn apply_open_pdf(&self) {
        self.zoom_mode.set(ZoomMode::Automatic);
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

    fn on_pdf_viewport(&self) {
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

    fn reapply_pdf_zoom(&self, force_reset: bool) {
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

    fn center_image_pan(&self) {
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

    fn apply_zoom_menu(&self, choice: &str) {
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

    fn apply_automatic(&self) {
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

    fn apply_preset_zoom(&self, factor: f64) {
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

    fn apply_fit_width(&self) {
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

    /// Fit Width for a PDF: view width / page width. May exceed actual size.
    /// A double-click and the Fit Width menu item both use this.
    fn apply_pdf_page_width(&self) {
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

    fn apply_fit_page(&self) {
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

    fn current_zoom_percent(&self) -> u32 {
        zoom_percent(self.displayed_scale(), self.percent_factor())
    }

    /// Unrounded shown percent. The ladder tolerance needs the fraction.
    fn shown_zoom_percent(&self) -> f64 {
        let factor = self.percent_factor();
        let shown = self.displayed_scale();
        if !shown.is_finite() || shown <= 0.0 || factor <= 0.0 {
            return 100.0;
        }
        shown / factor * 100.0
    }

    /// Zoom that shows 100%. Images use the raster factor. A PDF uses actual size.
    fn percent_factor(&self) -> f64 {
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
    fn zoom_for_percent(&self, percent: f64) -> f64 {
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

    fn apply_fit(&self) {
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
    fn on_canvas_double_click(&self) {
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

    fn at_raster_actual(&self) -> bool {
        if self.layout.get() != MediaLayout::Zoom {
            return false;
        }
        let factor = self.raster_factor.get();
        factor.is_finite() && factor > 0.0 && (self.zoom.get() - factor).abs() < 0.02
    }

    /// Ctrl+0 and the 100% preset. A PDF shows actual size; an image uses its raster factor.
    fn zoom_to_actual(&self) {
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

    fn note_pdf_zoom_idle(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) {
            self.schedule_pdf_sharp();
        }
    }

    /// One worker job reads the page count and every page size.
    fn queue_measure_all(&self) {
        if self.pdf_open_measure.get() || self.pdf_open_fails.get() >= PDF_READ_FAIL_CAP {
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
            let bridge = self.pdf_bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
        let job = PdfJob {
            gen: self.gen.get(),
            zoom_gen: self.zoom_gen.load(Ordering::Acquire),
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
            self.pdf_open_measure.set(true);
            self.pdf_inflight
                .set(self.pdf_inflight.get().saturating_add(1));
            #[cfg(test)]
            self.pdf_measure_sent
                .set(self.pdf_measure_sent.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }

    /// Replace the hook the editor uses when the open measure fails for the last time.
    pub(crate) fn connect_unreadable(&self, hook: impl Fn() + 'static) {
        *self.on_unreadable.borrow_mut() = Some(Rc::new(hook));
    }

    pub(crate) fn clear_unreadable(&self) {
        self.on_unreadable.borrow_mut().take();
    }

    fn signal_unreadable(&self) {
        let hook = self.on_unreadable.borrow().clone();
        if let Some(hook) = hook {
            hook();
        } else {
            self.clear();
        }
    }

    fn apply_open_measure(&self, measured: pdf::OpenMeasure, raster: Option<pdf::PageRaster>) {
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

    fn store_base_texture(&self, index: u32, texture: gdk::Texture) {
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

    fn note_page_layout(&self, index: u32, width_pt: f64, height_pt: f64) {
        if self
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
        let mut layout = self.page_layout.borrow_mut();
        if layout.len() <= i {
            layout.resize(i + 1, None);
        }
        layout[i] = Some((f64::from(w), f64::from(h)));
    }

    fn remember_points(&self, index: u32, width_pt: f64, height_pt: f64) {
        if !(width_pt > 0.0 && height_pt > 0.0) || !width_pt.is_finite() || !height_pt.is_finite() {
            return;
        }
        let i = index as usize;
        let mut pts = self.page_pts.borrow_mut();
        if pts.len() <= i {
            pts.resize(i + 1, None);
        }
        pts[i] = Some((width_pt, height_pt));
        drop(pts);
        if index == 0 {
            self.page_pt.set((width_pt, height_pt));
        }
    }

    fn points_for(&self, page: u32) -> Option<(f64, f64)> {
        if let Some(pt) = self.page_pts.borrow().get(page as usize).copied().flatten() {
            return Some(pt);
        }
        if page == 0 {
            let pt = self.page_pt.get();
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
    fn request_page_points(&self, page: u32) {
        if self.pdf_measure.borrow().contains(&page) {
            return;
        }
        let failed = self
            .pdf_measure_failed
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
            let bridge = self.pdf_bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
        let job = PdfJob {
            gen: self.gen.get(),
            zoom_gen: self.zoom_gen.load(Ordering::Acquire),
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
            self.pdf_measure.borrow_mut().push(page);
            self.pdf_inflight
                .set(self.pdf_inflight.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }

    fn set_shown_step(&self, index: u32, step: Option<i32>) {
        let i = index as usize;
        let mut steps = self.shown_step.borrow_mut();
        if steps.len() <= i {
            steps.resize(i + 1, None);
        }
        steps[i] = step;
    }

    fn shown_step_is(&self, index: u32, step: i32) -> bool {
        self.shown_step
            .borrow()
            .get(index as usize)
            .copied()
            .flatten()
            == Some(step)
    }

    fn sync_pdf_canvas_content(&self) {
        if self.kind.get() == Some(PreviewKind::Pdf) && !self.is_pdf_stack() {
            if let Some((w, h)) = self.tex_size_at(0) {
                self.canvas.set_content_px(w, h);
                return;
            }
        }
        self.canvas.set_content_px(0.0, 0.0);
    }

    fn reset_pdf_sharp(&self) {
        self.cancel_pdf_sharp();
        self.zoom_gen.fetch_add(1, Ordering::AcqRel);
        self.sharp_cache.borrow_mut().clear();
        self.sharp_bytes.set(0);
        self.sharp_clock.set(0);
        self.shown_step.borrow_mut().clear();
        self.shown_tile.borrow_mut().clear();
        self.page_layout.borrow_mut().clear();
        self.page_pts.borrow_mut().clear();
        self.pdf_measure.borrow_mut().clear();
        self.pdf_measure_failed.borrow_mut().clear();
        self.pdf_open_measure.set(false);
        self.pdf_open_fails.set(0);
        self.pdf_link_jobs.borrow_mut().clear();
        self.pdf_link_failed.borrow_mut().clear();
        self.canvas.set_content_px(0.0, 0.0);
        self.canvas.clear_tile();
    }

    fn cancel_pdf_sharp(&self) {
        if let Some(id) = self.sharp_timer.borrow_mut().take() {
            id.remove();
        }
    }

    fn schedule_pdf_sharp(&self) {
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
            view.sharp_timer.borrow_mut().take();
            view.sharpen_visible();
        });
        *self.sharp_timer.borrow_mut() = Some(id);
    }

    fn sharpen_visible(&self) {
        if self.kind.get() != Some(PreviewKind::Pdf) || self.pinching.get() {
            return;
        }
        let scale = self.display_scale();
        let zoom = self.displayed_scale();
        let step = pdf_render_step(zoom, scale);
        let px = pdf_px_per_pt(zoom, scale);
        let pages = self.sharp_page_order();
        let zoom_gen = self.zoom_gen.fetch_add(1, Ordering::AcqRel) + 1;
        self.enqueue_sharp(&pages, step, px, zoom_gen);
    }

    fn sharp_page_order(&self) -> Vec<u32> {
        if !self.is_pdf_stack() {
            return vec![0];
        }
        let heights = self.page_heights();
        let adj = self.scroll.vadjustment();
        let gap = PAGE_GAP * self.displayed_scale();
        pdf_sharp_pages(adj.value(), adj.page_size(), &heights, gap)
    }

    fn enqueue_sharp(&self, pages: &[u32], step: i32, px: f64, zoom_gen: u64) {
        let owned = {
            let borrowed = self.bytes.borrow();
            let Some(bytes) = borrowed.as_ref() else {
                return;
            };
            Arc::clone(bytes)
        };
        self.ensure_pdf_bridge();
        let tx = {
            let bridge = self.pdf_bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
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
                zoom_gen,
                page: *page,
                step,
                px_per_pt: px,
                tile,
                bytes: Arc::clone(&owned),
                measure_all: false,
                measure: false,
                links: false,
            };
            if tx.send(job).is_ok() {
                self.pdf_inflight
                    .set(self.pdf_inflight.get().saturating_add(1));
                #[cfg(test)]
                self.pdf_jobs_sent
                    .set(self.pdf_jobs_sent.get().saturating_add(1));
            }
        }
        if self.pdf_inflight.get() > 0 {
            self.ensure_pdf_poll();
        }
    }

    fn drop_stale_tiles(&self) {
        let step = pdf_render_step(self.displayed_scale(), self.display_scale());
        let stale: Vec<u32> = {
            let tiles = self.shown_tile.borrow();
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
        if stale.is_empty() {
            return;
        }
        self.zoom_gen.fetch_add(1, Ordering::AcqRel);
        for page in stale {
            self.clear_page_tile(page);
        }
    }

    fn sharp_region(&self, page: u32, px: f64) -> SharpRegion {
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

    fn sharp_covers(&self, page: u32, step: i32, tile: Option<PdfTile>, px: f64) -> bool {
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

    fn page_view_rect(&self, page: u32, full: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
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

    fn canvas_view_rect(&self, full: (f64, f64)) -> Option<(f64, f64, f64, f64)> {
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

    fn show_sharp(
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

    fn place_tile(&self, page: u32, texture: &gdk::Texture, tile: PdfTile, px: f64) {
        if self.is_pdf_stack() {
            self.place_stack_tile(page, texture, tile, px);
        } else if page == 0 {
            self.place_canvas_tile(texture, tile, px);
        }
    }

    fn place_canvas_tile(&self, texture: &gdk::Texture, tile: PdfTile, px: f64) {
        let (cw, ch) = self.tex_size_at(0).unwrap_or((1.0, 1.0));
        let (full_w, full_h) = self.page_full_px(0, px).unwrap_or((cw, ch));
        let rect = content_tile_rect(tile, (full_w, full_h), (cw, ch));
        self.canvas.set_tile(Some(texture.clone()), rect);
    }

    fn place_stack_tile(&self, page: u32, texture: &gdk::Texture, tile: PdfTile, px: f64) {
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

    fn page_full_px(&self, page: u32, px: f64) -> Option<(f64, f64)> {
        let (width_pt, height_pt) = self.points_for(page)?;
        let w = width_pt * px;
        let h = height_pt * px;
        if w.is_finite() && h.is_finite() && w > 0.0 && h > 0.0 {
            Some((w, h))
        } else {
            None
        }
    }

    fn clear_page_tile(&self, page: u32) {
        if let Some(pic) = self.tiles.borrow().get(page as usize).cloned() {
            paint::clear_media_picture(&pic);
            pic.set_visible(false);
        }
        if page == 0 {
            self.canvas.clear_tile();
        }
        self.set_shown_tile(page, None);
    }

    fn set_shown_tile(&self, index: u32, tile: Option<PdfTile>) {
        let i = index as usize;
        let mut tiles = self.shown_tile.borrow_mut();
        if tiles.len() <= i {
            tiles.resize(i + 1, None);
        }
        tiles[i] = tile;
    }

    fn shown_tile_at(&self, index: u32) -> Option<PdfTile> {
        self.shown_tile
            .borrow()
            .get(index as usize)
            .copied()
            .flatten()
    }

    fn ensure_pdf_bridge(&self) {
        if self.pdf_bridge.borrow().is_some() {
            return;
        }
        let (job_tx, job_rx) = mpsc::channel();
        let (done_tx, done_rx) = mpsc::channel();
        let zoom_gen = Arc::clone(&self.zoom_gen);
        if std::thread::Builder::new()
            .name("pdf-sharp".to_string())
            .spawn(move || pdf_sharp_worker(job_rx, done_tx, zoom_gen))
            .is_err()
        {
            return;
        }
        *self.pdf_bridge.borrow_mut() = Some(PdfBridge {
            tx: job_tx,
            rx: done_rx,
        });
    }

    fn ensure_pdf_poll(&self) {
        if self.pdf_polling.get() {
            return;
        }
        self.pdf_polling.set(true);
        let view = self.clone();
        glib::timeout_add_local(Duration::from_millis(16), move || {
            let more = view.drain_pdf_results();
            if more {
                glib::ControlFlow::Continue
            } else {
                view.pdf_polling.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn drain_pdf_results(&self) -> bool {
        let batch = {
            let bridge = self.pdf_bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return false;
            };
            let mut batch = Vec::new();
            loop {
                match bridge.rx.try_recv() {
                    Ok(done) => batch.push(done),
                    Err(mpsc::TryRecvError::Empty) => break,
                    Err(mpsc::TryRecvError::Disconnected) => break,
                }
            }
            batch
        };
        for done in batch {
            self.pdf_inflight
                .set(self.pdf_inflight.get().saturating_sub(1));
            self.accept_sharp(done);
        }
        self.pdf_inflight.get() > 0
    }

    fn accept_sharp(&self, done: PdfDone) {
        if done.links {
            let page = done.page;
            self.pdf_link_jobs
                .borrow_mut()
                .retain(|queued| *queued != page);
            if done.gen == self.gen.get() {
                if let Some(parsed) = done.link_page {
                    self.pdf_link_failed.borrow_mut().remove(&(page, done.gen));
                    self.store_link_page(page, parsed);
                } else {
                    let mut failed = self.pdf_link_failed.borrow_mut();
                    let key = (page, done.gen);
                    let count = failed.get(&key).copied().unwrap_or(0);
                    failed.insert(key, count.saturating_add(1));
                }
            }
            return;
        }
        if done.gen != self.gen.get() {
            return;
        }
        if done.measure_all {
            self.pdf_open_measure.set(false);
            if let Some(measured) = done.measured {
                self.pdf_open_fails.set(0);
                self.apply_open_measure(measured, done.raster);
            } else {
                let fails = self.pdf_open_fails.get().saturating_add(1);
                self.pdf_open_fails.set(fails);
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
            self.pdf_measure
                .borrow_mut()
                .retain(|queued| *queued != page);
            if let Some((width_pt, height_pt)) = done.points {
                let known = self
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
                let mut failed = self.pdf_measure_failed.borrow_mut();
                let key = (page, done.gen);
                let count = failed.get(&key).copied().unwrap_or(0);
                failed.insert(key, count.saturating_add(1));
            }
            return;
        }
        if done.zoom_gen != self.zoom_gen.load(Ordering::Acquire) {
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
        let Some(texture) = pdf::texture_from_raster(&raster) else {
            return;
        };
        self.store_sharp(done.page, done.step, done.tile, texture.clone(), nbytes);
        let px = pdf_px_per_pt(self.displayed_scale(), self.display_scale());
        self.show_sharp(done.page, done.step, done.tile, &texture, px);
    }

    fn swap_sharp_texture(&self, page: u32, texture: &gdk::Texture) {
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

    fn take_cached_sharp(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
    ) -> Option<gdk::Texture> {
        let mut cache = self.sharp_cache.borrow_mut();
        let slot = cache.get_mut(&(page, step, tile))?;
        let used = self.sharp_clock.get().wrapping_add(1);
        self.sharp_clock.set(used);
        slot.used = used;
        Some(slot.texture.clone())
    }

    fn store_sharp(
        &self,
        page: u32,
        step: i32,
        tile: Option<PdfTile>,
        texture: gdk::Texture,
        nbytes: usize,
    ) {
        let mut cache = self.sharp_cache.borrow_mut();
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
                    self.sharp_bytes
                        .set(self.sharp_bytes.get().saturating_sub(old.bytes));
                }
            }
        } else if let Some(old) = cache.remove(&(page, step, None)) {
            self.sharp_bytes
                .set(self.sharp_bytes.get().saturating_sub(old.bytes));
        }
        let used = self.sharp_clock.get().wrapping_add(1);
        self.sharp_clock.set(used);
        self.sharp_bytes
            .set(self.sharp_bytes.get().saturating_add(nbytes));
        cache.insert(
            (page, step, tile),
            SharpSlot {
                texture,
                bytes: nbytes,
                used,
            },
        );
        while self.sharp_bytes.get() > PDF_SHARP_CACHE_MAX && !cache.is_empty() {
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
            self.sharp_bytes
                .set(self.sharp_bytes.get().saturating_sub(slot.bytes));
        }
    }

    fn drop_far_sharp(&self, lo: u32, hi: u32) {
        let mut cache = self.sharp_cache.borrow_mut();
        let far: Vec<(u32, i32, Option<PdfTile>)> = cache
            .keys()
            .filter(|(page, _, _)| *page < lo || *page >= hi)
            .copied()
            .collect();
        for key in far {
            if let Some(slot) = cache.remove(&key) {
                self.sharp_bytes
                    .set(self.sharp_bytes.get().saturating_sub(slot.bytes));
            }
        }
        drop(cache);
        let mut steps = self.shown_step.borrow_mut();
        for (i, step) in steps.iter_mut().enumerate() {
            let idx = i as u32;
            if idx < lo || idx >= hi {
                *step = None;
            }
        }
        drop(steps);
        let mut tiles = self.shown_tile.borrow_mut();
        for (i, tile) in tiles.iter_mut().enumerate() {
            let idx = i as u32;
            if idx < lo || idx >= hi {
                *tile = None;
            }
        }
    }
    fn dismiss_links(&self) {
        self.cancel_link_pending();
        self.close_link_popup();
        self.link_pages.borrow_mut().clear();
        self.pdf_link_jobs.borrow_mut().clear();
        self.pdf_link_failed.borrow_mut().clear();
        self.link_focus.set(None);
        self.link_hover.set(false);
        self.canvas.set_link_ring(None);
    }

    fn cancel_link_pending(&self) {
        if let Some(id) = self.link_pending.borrow_mut().take() {
            id.remove();
        }
    }

    fn ensure_link_page(&self, index: u32) {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return;
        }
        let loaded = self
            .link_pages
            .borrow()
            .get(index as usize)
            .is_some_and(Option::is_some);
        if loaded || self.pdf_link_jobs.borrow().contains(&index) {
            return;
        }
        let failed = self
            .pdf_link_failed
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
            let bridge = self.pdf_bridge.borrow();
            let Some(bridge) = bridge.as_ref() else {
                return;
            };
            bridge.tx.clone()
        };
        let job = PdfJob {
            gen: self.gen.get(),
            zoom_gen: self.zoom_gen.load(Ordering::Acquire),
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
            self.pdf_link_jobs.borrow_mut().push(index);
            self.pdf_inflight
                .set(self.pdf_inflight.get().saturating_add(1));
            self.ensure_pdf_poll();
        }
    }

    fn store_link_page(&self, index: u32, parsed: PageLinks) {
        let mut pages = self.link_pages.borrow_mut();
        let slot = index as usize;
        if pages.len() <= slot {
            pages.resize_with(slot + 1, || None);
        }
        if pages[slot].is_none() {
            pages[slot] = Some(parsed);
        }
    }

    fn note_link_press(&self, n_press: i32, x: f64, y: f64) {
        self.link_press.set(Some((x, y)));
        if n_press >= 2 {
            self.cancel_link_pending();
        }
    }

    /// A second press that has already travelled past the drag threshold is a
    /// pan, not a double-click. No stored press means this event stands alone.
    fn press_moved_past_drag(&self, x: f64, y: f64) -> bool {
        self.link_press.get().is_some_and(|(sx, sy)| {
            let dx = x - sx;
            let dy = y - sy;
            dx.hypot(dy) > drag_threshold_px()
        })
    }

    fn release_link(&self, stacked: bool, n_press: i32, x: f64, y: f64) {
        let (dx, dy) = self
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

    fn schedule_link_click(&self, page: u32, index: usize) {
        self.cancel_link_pending();
        let ms = gtk::Settings::default()
            .map(|settings| u64::try_from(settings.gtk_double_click_time()).unwrap_or(400))
            .unwrap_or(400);
        let view = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(ms), move || {
            view.link_pending.borrow_mut().take();
            view.activate_link(page, index);
        });
        *self.link_pending.borrow_mut() = Some(id);
    }

    fn hover_link(&self, stacked: bool, x: f64, y: f64) {
        let Some((page, index)) = self.hit_link_at(stacked, x, y) else {
            self.clear_link_hover(stacked);
            return;
        };
        self.link_hover.set(true);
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

    fn clear_link_hover(&self, stacked: bool) {
        self.link_hover.set(false);
        if stacked {
            self.pages_box.set_cursor(None::<&gdk::Cursor>);
            self.pages_box.set_tooltip_text(None);
        } else {
            self.canvas.set_tooltip_text(None);
            self.set_canvas_cursor(self.dragging.get());
        }
    }

    fn link_tooltip(&self, page: u32, index: usize) -> Option<String> {
        let pages = self.link_pages.borrow();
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

    fn hit_link_at(&self, stacked: bool, x: f64, y: f64) -> Option<(u32, usize)> {
        if self.kind.get() != Some(PreviewKind::Pdf) {
            return None;
        }
        if stacked != self.is_pdf_stack() {
            return None;
        }
        let scale = self.display_scale();
        let px = pdf_links::px_per_pt_for(self.displayed_scale(), scale);
        let pages = self.link_pages.borrow();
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

    fn canvas_formula(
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

    fn activate_link(&self, page: u32, index: usize) {
        let (outcome, anchor) = {
            let pages = self.link_pages.borrow();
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

    fn jump_to_pdf_page(&self, index: u32) {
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

    fn link_anchor(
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

    fn picture_link_rect(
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

    fn canvas_link_rect(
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

    fn present_review(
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
            {
                let view = self.clone();
                move || view.close_link_popup()
            },
            {
                let view = self.clone();
                move || view.copy_reviewed()
            },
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
                let view = self.clone();
                popover.connect_closed(move |_| view.close_link_popup());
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
            let view = self.clone();
            dialog.connect_closed(move |_| view.close_link_popup());
            shell.dialog = Some(dialog);
        }
        *self.link_shell.borrow_mut() = Some(shell);
    }

    fn close_link_popup(&self) {
        let Some(mut shell) = self.link_shell.borrow_mut().take() else {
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
            self.link_focus.set(Some(link));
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

    fn link_popup_open(&self) -> bool {
        self.link_shell.borrow().is_some()
    }

    fn copy_reviewed(&self) {
        let (original, button) = {
            let shell = self.link_shell.borrow();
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
            let mut shell = self.link_shell.borrow_mut();
            if let Some(shell) = shell.as_mut() {
                if let Some(id) = shell.timer.take() {
                    id.remove();
                }
            }
        }
        let view = self.clone();
        let id = glib::timeout_add_local_once(Duration::from_millis(1500), move || {
            let label = {
                let shell = view.link_shell.borrow();
                shell.as_ref().map(|shell| shell.copy_label.clone())
            };
            let button = {
                let shell = view.link_shell.borrow();
                shell.as_ref().and_then(|shell| shell.copy.clone())
            };
            if let Some(button) = button {
                if let Some(label) = label {
                    button.set_label(&label);
                }
            }
            if let Some(shell) = view.link_shell.borrow_mut().as_mut() {
                shell.timer = None;
            }
        });
        if let Some(shell) = self.link_shell.borrow_mut().as_mut() {
            shell.timer = Some(id);
        }
    }

    fn open_reviewed(&self) {
        let review = {
            let shell = self.link_shell.borrow();
            let Some(shell) = shell.as_ref() else {
                return;
            };
            shell.review.clone()
        };
        self.launch_reviewed(&review);
    }

    fn launch_reviewed(&self, review: &LinkReview) {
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
                    super::safety::launch_allowed_uri(parent.as_ref(), uri);
                }
            }
        }
        let mut launcher = AppLauncher { view: self };
        let _opened = pdf_links::perform_open(&mut launcher, review);
    }

    fn pdf_link_keys(&self) -> bool {
        self.kind.get() == Some(PreviewKind::Pdf)
            && (self.root.is_focus() || self.canvas.is_focus() || self.scroll.is_focus())
    }

    fn on_link_key(&self, key: gdk::Key, mods: gdk::ModifierType) -> bool {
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
                let Some((page, index)) = self.link_focus.get() else {
                    return false;
                };
                self.activate_link(page, index);
                true
            }
            _ => false,
        }
    }

    fn cycle_links(&self, backward: bool) -> bool {
        let visible = self.visible_links();
        if visible.is_empty() {
            return false;
        }
        let current = self.link_focus.get();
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
            self.link_focus.set(None);
            self.sync_link_chrome();
            return false;
        };
        self.link_focus.set(Some(visible[next]));
        self.sync_link_chrome();
        true
    }

    fn visible_links(&self) -> Vec<(u32, usize)> {
        let pages = self.link_pages.borrow();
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

    fn sync_link_chrome(&self) {
        {
            let rings = self.link_rings.borrow();
            for fixed in rings.iter() {
                while let Some(child) = fixed.first_child() {
                    fixed.remove(&child);
                }
            }
        }
        let Some((page, index)) = self.link_focus.get() else {
            self.canvas.set_link_ring(None);
            return;
        };
        let pages = self.link_pages.borrow();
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
                let rings = self.link_rings.borrow();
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

    fn scroll_viewport(&self) -> (f64, f64, f64, f64) {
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

fn map_page_view(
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

fn content_tile_rect(tile: PdfTile, full: (f64, f64), content: (f64, f64)) -> (f64, f64, f64, f64) {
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

fn pdf_sharp_worker(
    rx: mpsc::Receiver<PdfJob>,
    tx: mpsc::Sender<PdfDone>,
    zoom_gen: Arc<AtomicU64>,
) {
    while let Ok(job) = rx.recv() {
        if job.measure_all {
            let (measured, raster) = match pdf::measure_pages(&job.bytes) {
                Some((measured, raster)) => (Some(measured), raster),
                None => (None, None),
            };
            let _ = tx.send(PdfDone {
                gen: job.gen,
                zoom_gen: job.zoom_gen,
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
            });
            continue;
        }
        if job.measure {
            let points = pdf::page_point_size(&job.bytes, job.page);
            let _ = tx.send(PdfDone {
                gen: job.gen,
                zoom_gen: job.zoom_gen,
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
            });
            continue;
        }
        if job.links {
            let link_page = pdf_links::read_link_page(&job.bytes, job.page);
            let _ = tx.send(PdfDone {
                gen: job.gen,
                zoom_gen: job.zoom_gen,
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
            });
            continue;
        }
        let current = zoom_gen.load(Ordering::Acquire);
        if job.zoom_gen != current {
            let _ = tx.send(PdfDone {
                gen: job.gen,
                zoom_gen: job.zoom_gen,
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
            });
            continue;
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
        let current = zoom_gen.load(Ordering::Acquire);
        let raster = if job.zoom_gen == current {
            raster
        } else {
            None
        };
        let _ = tx.send(PdfDone {
            gen: job.gen,
            zoom_gen: job.zoom_gen,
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
        });
    }
}

/// GTK 4.18 `bounding_box_center` calls `gdk_event_get_event_type` on a
/// null last-event (three CRITICALs). Use the last sequence point instead.
fn pinch_focus(g: &impl IsA<gtk::Gesture>) -> Option<(f64, f64)> {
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
fn lock_zoom_label_width(label: &gtk::Label) {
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

fn zoom_percent_label() -> gtk::Label {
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

fn zoom_percent_menu(label: &gtk::Label) -> gtk::MenuButton {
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

fn zoom_preset_menu(include_automatic: bool) -> gio::Menu {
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

fn preset_zoom_token(pct: u32) -> String {
    format!("{}", f64::from(pct) / 100.0)
}

fn preset_zoom_factor(choice: &str) -> Option<f64> {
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

fn preset_state_for_percent(pct: u32) -> String {
    if ZOOM_MENU_PRESETS.contains(&pct) {
        preset_zoom_token(pct)
    } else {
        String::new()
    }
}

fn zoom_step_access(has: bool, zoom_in: bool, shown: f64, factor: f64) -> String {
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

fn set_access_label(widget: &impl IsA<gtk::Accessible>, label: &str) {
    widget.update_property(&[gtk::accessible::Property::Label(label)]);
}

/// GTK's drag threshold, in CSS pixels. Eight matches the settings default.
fn drag_threshold_px() -> f64 {
    gtk::Settings::default()
        .map(|settings| f64::from(settings.gtk_dnd_drag_threshold()))
        .filter(|px| px.is_finite() && *px >= 1.0)
        .unwrap_or(8.0)
}

/// A touchscreen pointer. A mouse, pen, or touchpad click stays on the mouse path.
fn source_is_touch(source: Option<gdk::InputSource>) -> bool {
    matches!(source, Some(gdk::InputSource::Touchscreen))
}

/// Drop Lock and Num Lock so Ctrl+0 still matches while those are on.
fn shortcut_mods(mods: gdk::ModifierType) -> gdk::ModifierType {
    mods & (gdk::ModifierType::CONTROL_MASK
        | gdk::ModifierType::SHIFT_MASK
        | gdk::ModifierType::ALT_MASK
        | gdk::ModifierType::SUPER_MASK)
}

/// Plain, Shift, or Ctrl. Alt and Super stay with the rest of the window.
fn zoom_chord(mods: gdk::ModifierType) -> bool {
    !mods.contains(gdk::ModifierType::ALT_MASK) && !mods.contains(gdk::ModifierType::SUPER_MASK)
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

fn hit_set(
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

fn hit_set_at(set: &PageLinks, x: f64, y: f64, px: f64, scale: f64) -> Option<usize> {
    set.links
        .iter()
        .enumerate()
        .rev()
        .find_map(|(index, link)| {
            pdf_links::hit_link(&link.geom, set.transform, px, scale, x, y).then_some(index)
        })
}

fn widget_size(widget: &impl IsA<gtk::Widget>) -> (f64, f64) {
    let widget = widget.as_ref();
    let width = widget.width();
    let height = widget.height();
    if width > 0 && height > 0 {
        (f64::from(width), f64::from(height))
    } else {
        (0.0, 0.0)
    }
}

fn px_rect(x: f64, y: f64, w: f64, h: f64) -> gdk::Rectangle {
    gdk::Rectangle::new(
        x.round() as i32,
        y.round() as i32,
        w.round().max(1.0) as i32,
        h.round().max(1.0) as i32,
    )
}

fn picture_box_rect(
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

fn rect_visible(rect: Option<(f64, f64, f64, f64)>, view: (f64, f64, f64, f64)) -> bool {
    let Some((x, y, w, h)) = rect else {
        return false;
    };
    let (vx, vy, vw, vh) = view;
    x < vx + vw && x + w > vx && y < vy + vh && y + h > vy
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::preview::view::{
        contain_scale, content_height, image_axis_origin, image_dest_rect, pdf_automatic_zoom,
        pdf_render_step, PdfAutomaticChoice, PAGE_GAP,
    };

    fn pump_ms(ms: u64) {
        crate::test_support::pump_for(ms);
    }

    /// Wait until a shown PDF has a real allocation and a known page size.
    /// The open measure can still be in flight, so the page count is read
    /// on each pump. A stack uses the scroll port. One page uses the canvas.
    fn wait_pdf_laid_out(view: &MediaView) {
        wait_pdf_laid_out_ms(view, 2_000);
    }

    fn wait_pdf_laid_out_ms(view: &MediaView, ms: u64) {
        crate::test_support::pump_until_for(
            || "the page is laid out".to_string(),
            ms,
            || {
                if view.pages.get() > 1 {
                    view.is_pdf_stack()
                        && view.scroll.width() > 200
                        && view.first_tex_size().is_some()
                } else {
                    view.kind.get() == Some(PreviewKind::Pdf)
                        && view.canvas.width() > 200
                        && view.first_tex_size().is_some()
                }
            },
        );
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
        let timer = if view.sharp_timer.borrow().is_some() {
            "armed"
        } else {
            "idle"
        };
        let steps = view.shown_step.borrow().clone();
        format!(
            "{why}; pdf_inflight={} sharp_timer={timer} zoom_gen={} shown_step={steps:?}",
            view.pdf_inflight.get(),
            view.zoom_gen.load(Ordering::Acquire)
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
        pump_ms(180);
        win
    }

    #[gtk::test]
    fn showing_a_pdf_does_not_launch_a_link() {
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        pump_ms(200);
        assert!(
            view.link_launches.borrow().is_empty(),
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
        const SRC: &str = include_str!("media_view.rs");
        let mut needle = String::from("page");
        needle.push('_');
        needle.push_str("links");
        needle.push('(');
        assert!(
            !SRC.contains(&needle),
            "link parsing stays on the sharp worker"
        );
        let worker = SRC.find("fn pdf_sharp_worker").expect("worker");
        let mut call = String::from("pdf_links::read_link_");
        call.push_str("page(");
        assert_eq!(
            SRC[..worker].matches(&call).count(),
            0,
            "read_link_page stays off the main thread"
        );
        assert_eq!(
            SRC.matches(&call).count(),
            1,
            "only the sharp worker reads a link page"
        );
        let show_at = SRC.find("pub fn show(").expect("show");
        let show_end = SRC[show_at..].find("\n    fn ").expect("show end");
        let show_body = &SRC[show_at..show_at + show_end];
        assert!(!show_body.contains("pdf::"), "show() makes no pdf call");
        let mut parse = String::from("page_point_");
        parse.push_str("size");
        assert_eq!(
            SRC[..worker].matches(&parse).count(),
            0,
            "page size parsing stays on the sharp worker"
        );
        let mut open_measure = String::from("measure_");
        open_measure.push_str("pages");
        assert_eq!(
            SRC[..worker].matches(&open_measure).count(),
            0,
            "the open measure stays on the sharp worker"
        );
    }

    #[gtk::test]
    fn opening_a_pdf_queues_one_measure() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        let before = view.pdf_measure_sent.get();
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        assert_eq!(view.pdf_measure_sent.get(), before + 1);
        wait_pdf_laid_out(&view);
        assert_eq!(view.pages.get(), 1);
        assert_eq!(view.pdf_measure_sent.get(), before + 1);

        let before = view.pdf_measure_sent.get();
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        assert_eq!(view.pdf_measure_sent.get(), before + 1);
        wait_pdf_laid_out(&view);
        assert_eq!(view.pages.get(), 4);
        assert_eq!(view.pdf_measure_sent.get(), before + 1);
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
        let rings = view.link_rings.borrow();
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
                .link_pages
                .borrow()
                .first()
                .and_then(|slot| slot.as_ref())
                .map(|set| set.links.len());
            count == Some(2) && view.visible_links().len() == 2
        });
        view.root.grab_focus();
        let plain = gdk::ModifierType::empty();
        assert!(view.link_launches.borrow().is_empty());
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view), "Tab shows the focus mark");
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.link_focus.get(), Some((0, 1)));
        assert!(focus_ring_shown(&view), "the next link keeps the mark");
        assert!(
            !view.on_link_key(gdk::Key::Tab, plain),
            "Tab past the last link leaves the cycle"
        );
        assert!(view.link_focus.get().is_none());
        assert!(
            !focus_ring_shown(&view),
            "leaving the cycle clears the mark"
        );
        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert_eq!(view.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view));
        assert!(
            !view.on_link_key(gdk::Key::Tab, gdk::ModifierType::SHIFT_MASK),
            "Shift+Tab past the first link leaves the cycle"
        );
        assert!(view.link_focus.get().is_none());
        assert!(!focus_ring_shown(&view));

        assert!(view.on_link_key(gdk::Key::Tab, plain));
        assert!(focus_ring_shown(&view));
        assert!(view.on_link_key(gdk::Key::Return, plain));
        pump_ms(50);
        assert!(
            view.link_launches.borrow().is_empty(),
            "Enter opens the review and does not launch"
        );
        let (popover, copy) = {
            let shell = view.link_shell.borrow();
            let shell = shell.as_ref().expect("review");
            (shell.popover.clone(), shell.copy.clone())
        };
        let popover = popover.expect("popover");
        let copy = copy.expect("copy");
        let copy_widget: gtk::Widget = copy.upcast();
        assert_eq!(popover.default_widget().as_ref(), Some(&copy_widget));
        assert!(view.on_link_key(gdk::Key::Escape, plain));
        assert!(
            view.link_shell.borrow().is_none(),
            "Escape closes the review"
        );
        assert_eq!(view.link_focus.get(), Some((0, 0)));
        assert!(focus_ring_shown(&view), "Escape draws the focus ring");
        assert!(
            view.scroll.is_focus() || view.canvas.is_focus() || view.root.is_focus(),
            "Escape returns focus to the page"
        );
        assert!(
            view.link_launches.borrow().is_empty(),
            "closing the review does not launch"
        );
    }

    fn wait_stored_links(view: &MediaView, count: usize) {
        pump_pdf(view, 4_000, "links are stored", || {
            view.link_pages
                .borrow()
                .first()
                .and_then(|slot| slot.as_ref())
                .is_some_and(|set| set.links.len() == count)
        });
    }

    fn canvas_link_point(view: &MediaView, index: usize) -> (f64, f64) {
        let set = view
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
        view.link_shell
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
        assert!(view.link_launches.borrow().is_empty());
        emit_click(gesture, 1, at.0, at.1);
        let wait = view.clone();
        crate::test_support::pump_until_for(
            move || format!("tap review; launches {:?}", wait.link_launches.borrow()),
            2_000,
            || view.link_shell.borrow().is_some(),
        );
        assert_eq!(review_original(view), "https://example.com/a");
        assert_eq!(
            view.link_shell
                .borrow()
                .as_ref()
                .expect("review")
                .review
                .open,
            Some(super::OpenChoice::Browser)
        );
        assert!(
            view.link_launches.borrow().is_empty(),
            "a tap opens the review and does not launch"
        );
        assert!(view.on_link_key(gdk::Key::Escape, gdk::ModifierType::empty()));
        assert!(view.link_shell.borrow().is_none());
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
            view.link_shell.borrow().is_none(),
            "a double-tap stays closed"
        );
        assert!(view.link_launches.borrow().is_empty());
        assert_eq!(view.zoom_label.label().as_str(), "125%");

        assert!(view.show(PreviewKind::Pdf, &two_link_pdf()));
        wait_pdf_laid_out(&view);
        pump_pdf(&view, 4_000, "two links are on screen", || {
            view.link_pages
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
            view.link_shell.borrow().is_none(),
            "a stacked double-tap stays closed"
        );
        assert!(view.link_launches.borrow().is_empty());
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
                click = Some(gesture);
            } else if let Ok(gesture) = item.downcast::<gtk::GestureDrag>() {
                drag = Some(gesture);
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
            view.pdf_auto.get(),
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
        let pdf = crate::preview::paint::tiny_red_pdf();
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
        pump_ms(300);
        assert!(view.show(PreviewKind::Pdf, &four_page_pdf()));
        pump_ms(800);
        view.apply_fit_width();
        pump_ms(600);
        let narrow = view.scroll.width();

        win.fullscreen();
        pump_ms(800);
        let mut wide = view.scroll.width();
        let mut restore_size = false;
        if wide <= narrow {
            win.unfullscreen();
            win.set_default_size(1300, 950);
            pump_ms(800);
            wide = view.scroll.width();
            restore_size = true;
        }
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
        pump_ms(300);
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
            view.pdf_auto.get(),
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
        wait_pdf_laid_out_ms(&view, 10_000);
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
        wait_pdf_laid_out_ms(&view, 10_000);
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
        wait_pdf_laid_out_ms(&view, 10_000);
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
            || "50% stays after the window grows".to_string(),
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
                && wait.sharp_timer.borrow().is_none()
                && wait.pdf_inflight.get() == 0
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
            view.sharp_timer.borrow().is_none()
                && view.shown_step_is(0, step)
                && view.pdf_inflight.get() == 0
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
            view.sharp_timer.borrow().is_none() && view.shown_step_is(3, step)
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
            view.pdf_measure.borrow().contains(&3),
            "the missing page is waiting on a size read"
        );
        crate::test_support::pump_until("a failed size read is cleared", || {
            !view.pdf_measure.borrow().contains(&3)
        });
        assert!(
            view.page_pts.borrow().get(3).copied().flatten().is_none(),
            "a missing page stores no size"
        );
        let inflight = view.pdf_inflight.get();
        view.request_page_points(3);
        assert!(
            view.pdf_measure.borrow().contains(&3),
            "the page can be measured again"
        );
        assert!(view.pdf_inflight.get() > inflight);
        crate::test_support::pump_until("the second failed size read is cleared", || {
            !view.pdf_measure.borrow().contains(&3)
        });
        view.request_page_points(3);
        assert!(
            view.pdf_measure.borrow().contains(&3),
            "the third ask is still sent"
        );
        crate::test_support::pump_until("the third failed size read is cleared", || {
            !view.pdf_measure.borrow().contains(&3)
        });
        assert_eq!(
            view.pdf_measure_failed
                .borrow()
                .get(&(3, view.gen.get()))
                .copied(),
            Some(3)
        );
        let inflight = view.pdf_inflight.get();
        view.request_page_points(3);
        assert!(
            !view.pdf_measure.borrow().contains(&3),
            "the fourth ask sends no job"
        );
        assert_eq!(view.pdf_inflight.get(), inflight);
    }

    #[gtk::test]
    fn pdf_failed_link_parse_is_not_resent() {
        let _windows = crate::test_support::window_permit();
        let view = MediaView::new();
        let _win = present(&view, 360, 280);
        assert!(view.show(PreviewKind::Pdf, &one_page_pdf(72, 144)));
        crate::test_support::pump_until("the open page links are stored", || {
            view.link_pages
                .borrow()
                .first()
                .is_some_and(Option::is_some)
                && view.pdf_inflight.get() == 0
        });
        for try_n in 1..=PDF_READ_FAIL_CAP {
            let inflight = view.pdf_inflight.get();
            view.ensure_link_page(3);
            assert!(
                view.pdf_link_jobs.borrow().contains(&3),
                "try {try_n} sends a link parse"
            );
            assert!(view.pdf_inflight.get() > inflight, "try {try_n}");
            crate::test_support::pump_until("the failed link parse is cleared", || {
                !view.pdf_link_jobs.borrow().contains(&3)
            });
        }
        assert_eq!(
            view.pdf_link_failed
                .borrow()
                .get(&(3, view.gen.get()))
                .copied(),
            Some(PDF_READ_FAIL_CAP)
        );
        let inflight = view.pdf_inflight.get();
        assert!(!view.raster_page(3), "a missing page has no raster");
        assert!(
            !view.pdf_link_jobs.borrow().contains(&3),
            "raster does not send another link parse after the cap"
        );
        assert_eq!(view.pdf_inflight.get(), inflight);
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
        let tex = pdf::first_page_texture(&crate::preview::paint::tiny_red_pdf()).expect("page");
        let big = 200 * 1024 * 1024;
        view.store_sharp(0, 3, Some((0, 0, 32, 32)), tex.clone(), 1024);
        view.store_sharp(0, 3, Some((512, 0, 32, 32)), tex.clone(), 1024);
        assert_eq!(view.sharp_cache.borrow().len(), 1);
        assert_eq!(
            view.sharp_cache.borrow().keys().next().copied(),
            Some((0, 3, Some((512, 0, 32, 32))))
        );
        view.store_sharp(0, 0, None, tex.clone(), big);
        view.store_sharp(1, 0, None, tex, big);
        assert!(view.sharp_bytes.get() <= PDF_SHARP_CACHE_MAX);
        assert!(view.sharp_bytes.get() > 0);
        assert!(view.sharp_cache.borrow().len() <= 1);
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
        pump_pdf(&view, 5_000, "a sharp tile is on the page", || {
            view.canvas.tile_px().is_some() && view.pdf_inflight.get() == 0
        });
        let (tile_w, tile_h) = view.canvas.tile_px().expect("tile");
        assert!(tile_w <= 8192 && tile_h <= 8192, "tile {tile_w}x{tile_h}");
        assert!(tile_w > 0 && tile_h > 0);
        let (still_w, still_h) = view.shown_texture_px(0).expect("low-res stays");
        assert_eq!((still_w, still_h), (base_w, base_h));
        let stale_gen = view.zoom_gen.load(Ordering::Acquire);
        let stale_step = pdf_render_step(view.displayed_scale(), view.display_scale());
        set_zoom(&view, view.pdf_actual_zoom() * 2.0);
        assert!(view.canvas.tile_px().is_none(), "zoom drops the sharp tile");
        view.accept_sharp(PdfDone {
            gen: view.gen.get(),
            zoom_gen: stale_gen,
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
        });
        assert!(
            view.canvas.tile_px().is_none(),
            "a stale tile is not applied"
        );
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
            points: view.page_pts.borrow().clone(),
            layout: view.page_layout.borrow().clone(),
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
        let before = Rc::new(RefCell::new(None));
        let slot = Rc::clone(&before);
        let wait = view.clone();
        crate::test_support::pump_until_for(
            move || pdf_sharp_wait(&wait, "a sharp tile lands"),
            5_000,
            || {
                let ready = view.sharp_timer.borrow().is_none()
                    && view.pdf_inflight.get() == 0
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
            view.sharp_timer.borrow().is_none()
                && view.pdf_inflight.get() == 0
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
        let sent = view.pdf_jobs_sent.get();
        let vadj = view.scroll.vadjustment();
        let start = vadj.value();
        vadj.set_value(start + 24.0);
        crate::test_support::pump_until("the small scroll's sharp pass finished", || {
            view.sharp_timer.borrow().is_none() && view.pdf_inflight.get() == 0
        });
        assert_eq!(
            view.pdf_jobs_sent.get(),
            sent,
            "a scroll inside the tile queues nothing"
        );
        let pictures = view.pictures.borrow();
        assert_eq!(pictures.first().expect("page").size_request(), request);
        drop(pictures);
        view.scroll.vadjustment().set_value(start + 3000.0);
        crate::test_support::pump_until("the big scroll queues one tile", || {
            view.sharp_timer.borrow().is_none()
                && view.pdf_inflight.get() == 0
                && view.pdf_jobs_sent.get() > sent
        });
        assert_eq!(
            view.pdf_jobs_sent.get(),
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
