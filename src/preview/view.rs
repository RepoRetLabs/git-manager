//! GTK-free media Fit/Fill/Zoom and PDF page index. Paint is `media_view.rs`.

#![allow(dead_code)]

use super::media::PreviewKind;

/// How the texture is laid out in the viewport.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum MediaLayout {
    /// Contain; do not upscale. Default.
    #[default]
    Fit,
    /// Cover the viewport (GtkPicture Cover).
    Fill,
    /// Native pixels times an explicit zoom factor.
    Zoom,
}

pub const ZOOM_MIN: f64 = 0.25;
pub const ZOOM_MAX: f64 = 8.0;
pub const ZOOM_STEP: f64 = 1.25;
/// Fixed percents for Zoom in, Zoom out, and a touchscreen double-tap.
pub const ZOOM_LADDER: [u32; 14] = [
    25, 50, 75, 100, 125, 150, 175, 200, 250, 300, 400, 500, 600, 800,
];
/// Percents listed in the zoom menu. Each one is on [`ZOOM_LADDER`].
pub const ZOOM_MENU_PRESETS: [u32; 10] = [25, 50, 75, 100, 125, 150, 200, 300, 400, 800];
/// A shown percent within this distance of a step already sits on that step.
const LADDER_TOLERANCE: f64 = 0.5;
/// Gap between stacked PDF pages (px).
pub const PAGE_GAP: f64 = 12.0;
/// Tile origin snaps to this many full-resolution pixels.
pub const PDF_TILE_GRID: i32 = 512;
/// Extra fraction of the view, on each side, that a tile keeps ready.
pub const PDF_TILE_MARGIN: f64 = 0.25;
/// Longest edge of one sharp tile, in pixels.
pub const PDF_TILE_EDGE_MAX: i32 = 8192;
/// Raster this many pages on each side of the current page.
pub const LAZY_PAGE_RADIUS: u32 = 2;

#[must_use]
pub fn clamp_zoom(zoom: f64) -> f64 {
    if !zoom.is_finite() {
        return 1.0;
    }
    zoom.clamp(ZOOM_MIN, ZOOM_MAX)
}

#[must_use]
pub fn zoom_in(current: f64) -> f64 {
    clamp_zoom(clamp_zoom(current) * ZOOM_STEP)
}

#[must_use]
pub fn zoom_out(current: f64) -> f64 {
    clamp_zoom(clamp_zoom(current) / ZOOM_STEP)
}

/// Next ladder step strictly above (`dir > 0`) or below (`dir < 0`).
///
/// A step within [`LADDER_TOLERANCE`] of `shown_pct` counts as the current
/// step. `None` when `dir` is 0 or nothing remains on that side.
#[must_use]
pub fn ladder_step(shown_pct: f64, dir: i32) -> Option<u32> {
    if dir == 0 || !shown_pct.is_finite() {
        return None;
    }
    if dir > 0 {
        return ZOOM_LADDER
            .into_iter()
            .find(|&step| f64::from(step) > shown_pct + LADDER_TOLERANCE);
    }
    ZOOM_LADDER
        .into_iter()
        .rev()
        .find(|&step| f64::from(step) < shown_pct - LADDER_TOLERANCE)
}

/// True when `dir` has no further step, or that step's zoom would leave
/// `[ZOOM_MIN, ZOOM_MAX]`.
///
/// `raster_factor` is the zoom that shows 100%. An image passes its raster
/// factor. A PDF passes the zoom of actual size. The unclamped zoom of a
/// step is `step * raster_factor / 100`.
#[must_use]
pub fn at_ladder_limit(shown_pct: f64, dir: i32, raster_factor: f64) -> bool {
    let Some(step) = ladder_step(shown_pct, dir) else {
        return true;
    };
    let zoom = raw_percent_zoom(f64::from(step), raster_factor);
    zoom > ZOOM_MAX + 1e-6 || zoom < ZOOM_MIN - 1e-6
}

/// Image zoom for `percent` of `raster_factor` (1.0 is one texture pixel).
/// Clamped to `[ZOOM_MIN, ZOOM_MAX]`. A PDF uses [`pdf_zoom_for_percent`].
#[must_use]
pub fn image_zoom_for_percent(percent: f64, raster_factor: f64) -> f64 {
    clamp_zoom(raw_percent_zoom(percent, raster_factor))
}

fn raw_percent_zoom(percent: f64, raster_factor: f64) -> f64 {
    let factor = if raster_factor.is_finite() && raster_factor > 0.0 {
        raster_factor
    } else {
        1.0
    };
    let pct = if percent.is_finite() && percent > 0.0 {
        percent
    } else {
        0.0
    };
    factor * pct / 100.0
}

/// Page index in `0..count`. Empty documents stay at 0.
#[must_use]
pub fn clamp_page(index: u32, count: u32) -> u32 {
    if count == 0 {
        0
    } else {
        index.min(count - 1)
    }
}

#[must_use]
pub fn page_can_prev(index: u32) -> bool {
    index > 0
}

#[must_use]
pub fn page_can_next(index: u32, count: u32) -> bool {
    count > 1 && index + 1 < count
}

#[must_use]
pub fn prev_page(index: u32) -> u32 {
    index.saturating_sub(1)
}

#[must_use]
pub fn next_page(index: u32, count: u32) -> u32 {
    clamp_page(index.saturating_add(1), count)
}

#[must_use]
pub fn pdf_chrome_visible(kind: PreviewKind, page_count: u32) -> bool {
    kind == PreviewKind::Pdf && page_count > 1
}

#[must_use]
pub fn contain_scale(tex_w: f64, tex_h: f64, view_w: f64, view_h: f64) -> f64 {
    if tex_w <= 0.0 || tex_h <= 0.0 || view_w <= 0.0 || view_h <= 0.0 {
        return 1.0;
    }
    let scale = (view_w / tex_w).min(view_h / tex_h);
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

#[must_use]
pub fn cover_scale(tex_w: f64, tex_h: f64, view_w: f64, view_h: f64) -> f64 {
    if tex_w <= 0.0 || tex_h <= 0.0 || view_w <= 0.0 || view_h <= 0.0 {
        return 1.0;
    }
    let scale = (view_w / tex_w).max(view_h / tex_h);
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Fit: contain, never larger than 1. A smaller image stays at actual size.
#[must_use]
pub fn fit_displayed_scale(tex_w: f64, tex_h: f64, view_w: f64, view_h: f64) -> f64 {
    contain_scale(tex_w, tex_h, view_w, view_h).min(1.0)
}

/// Whole percent of `displayed / raster_factor`. Never 0.
///
/// Raster images use factor 1 (one texture pixel is one image pixel).
/// SVG uses source pixels per texture pixel. A PDF passes the zoom that
/// shows actual size (page points × 96/72). The monitor scale is not part
/// of that size.
#[must_use]
pub fn zoom_percent(displayed: f64, raster_factor: f64) -> u32 {
    let factor = if raster_factor.is_finite() && raster_factor > 0.0 {
        raster_factor
    } else {
        1.0
    };
    let shown = if displayed.is_finite() && displayed > 0.0 {
        displayed
    } else {
        0.0
    };
    let pct = (shown / factor * 100.0).round();
    if !pct.is_finite() || pct < 1.0 {
        1
    } else if pct >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        pct as u32
    }
}

/// True when one image pixel lands on a whole number of device pixels.
///
/// `displayed_per_tex` is destination CSS pixels divided by texture pixels.
/// `scale_factor` is the monitor scale. 100% on a 2× display is 2. A
/// fractional fit stays smooth.
#[must_use]
pub fn texture_scale_is_pixel_grid(displayed_per_tex: f64, scale_factor: i32) -> bool {
    if scale_factor <= 0 || !displayed_per_tex.is_finite() || displayed_per_tex <= 0.0 {
        return false;
    }
    let device = displayed_per_tex * f64::from(scale_factor);
    let whole = device.round();
    (device - whole).abs() < 1.0e-3 && whole >= 1.0
}

/// Move a paint origin onto a device pixel. The size stays as given.
#[must_use]
pub fn snap_device_origin(x: f64, y: f64, scale_factor: i32) -> (f64, f64) {
    let scale = f64::from(scale_factor.max(1));
    let snap = |value: f64| {
        if value.is_finite() {
            (value * scale).round() / scale
        } else {
            0.0
        }
    };
    (snap(x), snap(y))
}

/// Drop float dust that would otherwise ceil a fitted edge one pixel past the view.
///
/// `width * (view / width)` can sit a hair above `view`. Values that are not
/// that close to an integer stay put so a real fraction still ceils.
#[must_use]
pub fn snap_layout_px(value: f64) -> f64 {
    if !value.is_finite() || value <= 0.0 {
        return 1.0;
    }
    let nearest = value.round();
    if (value - nearest).abs() < 1.0e-4 {
        nearest.max(1.0)
    } else {
        value
    }
}

#[must_use]
pub fn zoom_request(tex_w: f64, tex_h: f64, zoom: f64) -> (i32, i32) {
    let z = clamp_zoom(zoom);
    let w = (tex_w * z).round().max(1.0);
    let h = (tex_h * z).round().max(1.0);
    (w.min(i32::MAX as f64) as i32, h.min(i32::MAX as f64) as i32)
}

/// Zoom in from the current layout. Fit/Fill start from the displayed scale.
#[must_use]
pub fn zoom_in_from(
    layout: MediaLayout,
    zoom: f64,
    fit_scale: f64,
    fill_scale: f64,
) -> (MediaLayout, f64) {
    let current = match layout {
        MediaLayout::Fit => fit_scale,
        MediaLayout::Fill => fill_scale,
        MediaLayout::Zoom => zoom,
    };
    (MediaLayout::Zoom, zoom_in(current))
}

/// Zoom out. Snap back to Fit when we reach the fitted scale.
#[must_use]
pub fn zoom_out_from(layout: MediaLayout, zoom: f64, fit_scale: f64) -> (MediaLayout, f64) {
    match layout {
        MediaLayout::Fit | MediaLayout::Fill => {
            (MediaLayout::Fit, clamp_zoom(fit_scale.max(ZOOM_MIN)))
        }
        MediaLayout::Zoom => {
            let next = zoom_out(zoom);
            if next <= fit_scale + 0.001 {
                (MediaLayout::Fit, clamp_zoom(fit_scale.max(ZOOM_MIN)))
            } else {
                (MediaLayout::Zoom, next)
            }
        }
    }
}

/// Pinch: `base_zoom * scale_delta` (GTK GestureZoom). Clamp to `[min, ZOOM_MAX]`.
#[must_use]
pub fn pinch_apply_clamped(base_zoom: f64, scale_delta: f64, min: f64) -> f64 {
    let z = if !scale_delta.is_finite() || scale_delta <= 0.0 {
        clamp_zoom(base_zoom)
    } else {
        clamp_zoom(clamp_zoom(base_zoom) * scale_delta)
    };
    let min = if min.is_finite() && min > 0.0 {
        min.min(ZOOM_MAX)
    } else {
        ZOOM_MIN
    };
    z.max(min)
}

/// Pinch: `base_zoom * scale_delta` (GTK GestureZoom).
#[must_use]
pub fn pinch_apply(base_zoom: f64, scale_delta: f64) -> f64 {
    pinch_apply_clamped(base_zoom, scale_delta, ZOOM_MIN)
}

/// Centering pad when content is smaller than the viewport (contain Fit).
#[must_use]
pub fn axis_pad(view: f64, content: f64) -> f64 {
    (view - content).max(0.0) * 0.5
}

/// Dest origin on one axis: center when the image is smaller than the viewport.
#[must_use]
pub fn image_axis_origin(view: f64, dest: f64, pan: f64) -> f64 {
    if dest <= view {
        axis_pad(view, dest)
    } else {
        let max = (dest - view).max(0.0);
        let pan = if pan.is_finite() {
            pan.clamp(0.0, max)
        } else {
            0.0
        };
        -pan
    }
}

/// Viewport-space dest rect `(x, y, w, h)` for a single image.
/// Fit/Fill ignore pan and center (contain / cover). Zoom uses pan when larger.
#[must_use]
pub fn image_dest_rect(
    tex_w: f64,
    tex_h: f64,
    view_w: f64,
    view_h: f64,
    layout: MediaLayout,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
) -> (f64, f64, f64, f64) {
    if tex_w <= 0.0 || tex_h <= 0.0 || view_w <= 0.0 || view_h <= 0.0 {
        return (0.0, 0.0, view_w.max(0.0), view_h.max(0.0));
    }
    let (dw, dh) = match layout {
        MediaLayout::Fit => {
            let s = fit_displayed_scale(tex_w, tex_h, view_w, view_h);
            (tex_w * s, tex_h * s)
        }
        MediaLayout::Fill => {
            let s = cover_scale(tex_w, tex_h, view_w, view_h);
            (tex_w * s, tex_h * s)
        }
        MediaLayout::Zoom => {
            let s = clamp_zoom(zoom);
            (tex_w * s, tex_h * s)
        }
    };
    (
        image_axis_origin(view_w, dw, pan_x),
        image_axis_origin(view_h, dh, pan_y),
        dw,
        dh,
    )
}

/// Pan after a uniform zoom about a viewport `cursor` on one axis.
#[must_use]
pub fn image_zoom_pan(
    tex: f64,
    view: f64,
    old_zoom: f64,
    new_zoom: f64,
    old_pan: f64,
    cursor: f64,
) -> f64 {
    let old_z = if old_zoom.is_finite() && old_zoom > 0.0 {
        old_zoom
    } else {
        1.0
    };
    let new_z = if new_zoom.is_finite() && new_zoom > 0.0 {
        new_zoom
    } else {
        old_z
    };
    let old_d = tex.max(0.0) * old_z;
    let new_d = tex.max(0.0) * new_z;
    let old_x = image_axis_origin(view, old_d, old_pan);
    let img = cursor - old_x;
    let new_img = img * (new_z / old_z);
    let new_x = cursor - new_img;
    if new_d <= view {
        0.0
    } else {
        (-new_x).clamp(0.0, new_d - view)
    }
}

/// Cover crop pan so the overflow is centered in the viewport.
#[must_use]
pub fn image_center_pan(tex: f64, view: f64, zoom: f64) -> f64 {
    let dest = tex.max(0.0)
        * if zoom.is_finite() && zoom > 0.0 {
            zoom
        } else {
            1.0
        };
    ((dest - view).max(0.0)) * 0.5
}

/// Drag the image with the pointer: dest follows the mouse (`start - offset`).
#[must_use]
pub fn image_drag_pan(start: f64, offset: f64, max: f64) -> f64 {
    let start = if start.is_finite() { start } else { 0.0 };
    let offset = if offset.is_finite() { offset } else { 0.0 };
    (start - offset).clamp(0.0, max.max(0.0))
}

/// iOS `UIScrollViewDecelerationRateNormal` ≈ 0.998 per ms → ln ≈ 2 / s.
pub const KINETIC_LN: f64 = 2.0;
/// Stop coasting below 20 px/s (0.02 px/ms).
pub const KINETIC_STOP_PX_MS: f64 = 0.02;
/// Cap so a bad unit (GTK decelerate is px/s, not px/ms) cannot slam to an edge.
pub const KINETIC_MAX_PX_MS: f64 = 2.5;

#[must_use]
pub fn kinetic_clamp_vel(vel: f64) -> f64 {
    if !vel.is_finite() {
        0.0
    } else {
        vel.clamp(-KINETIC_MAX_PX_MS, KINETIC_MAX_PX_MS)
    }
}

/// GTK `::decelerate` is `(Δpx * 1000) / Δt_ms` → px/s, not px/ms.
#[must_use]
pub fn kinetic_from_gtk_decelerate(vel: f64) -> f64 {
    kinetic_clamp_vel(vel / 1000.0)
}

/// One vsync of kinetic pan. `vel` is px/ms (GTK scroll decelerate).
#[must_use]
pub fn kinetic_step(pan: f64, vel: f64, dt_s: f64, max: f64) -> (f64, f64, bool) {
    let max = max.max(0.0);
    let pan = if pan.is_finite() {
        pan.clamp(0.0, max)
    } else {
        0.0
    };
    if !vel.is_finite() || vel == 0.0 || max <= 0.0 {
        return (pan, 0.0, false);
    }
    let dt_s = if dt_s.is_finite() {
        dt_s.clamp(0.0, 0.05)
    } else {
        0.0
    };
    if dt_s <= 0.0 {
        return (pan, vel, vel.abs() >= KINETIC_STOP_PX_MS);
    }
    let vel = kinetic_clamp_vel(vel);
    let next = pan + vel * dt_s * 1000.0;
    if next <= 0.0 || next >= max {
        let hit = next.clamp(0.0, max);
        return (hit, 0.0, false);
    }
    let vel = vel * (-KINETIC_LN * dt_s).exp();
    let moving = vel.abs() >= KINETIC_STOP_PX_MS;
    (next, if moving { vel } else { 0.0 }, moving)
}

/// Keep the image point under `cursor` (viewport) fixed while zoom and pad change.
#[must_use]
pub fn zoom_scroll_padded(
    scroll: f64,
    cursor: f64,
    old_pad: f64,
    old_zoom: f64,
    new_zoom: f64,
    new_pad: f64,
) -> f64 {
    let old_z = if old_zoom.is_finite() && old_zoom > 0.0 {
        old_zoom
    } else {
        1.0
    };
    let new_z = if new_zoom.is_finite() && new_zoom > 0.0 {
        new_zoom
    } else {
        old_z
    };
    let img = scroll + cursor - old_pad.max(0.0);
    let new_img = img * (new_z / old_z);
    new_img - cursor + new_pad.max(0.0)
}

/// iOS/UIScrollView: keep `scroll + cursor` fixed in content space.
#[must_use]
pub fn zoom_about(scroll: f64, cursor: f64, old_zoom: f64, new_zoom: f64) -> f64 {
    let old = if old_zoom.is_finite() && old_zoom > 0.0 {
        old_zoom
    } else {
        1.0
    };
    let new = if new_zoom.is_finite() && new_zoom > 0.0 {
        new_zoom
    } else {
        old
    };
    (scroll + cursor) * (new / old) - cursor
}

/// Stacked document height when page sizes **and** gaps scale together.
#[must_use]
pub fn content_height(page_h: f64, n: u32, zoom: f64, gap: f64) -> f64 {
    let z = clamp_zoom(zoom);
    let h = page_h.max(0.0) * z;
    if n <= 1 {
        return h;
    }
    h * f64::from(n) + gap.max(0.0) * z * f64::from(n - 1)
}

/// Ctrl+scroll: exponential (Loupe). `surface` is touchpad pixel units.
#[must_use]
pub fn wheel_zoom_multiplier(dy: f64, surface: bool) -> f64 {
    if !dy.is_finite() || dy == 0.0 {
        return 1.0;
    }
    let ln = if surface {
        ZOOM_PIXEL_LN
    } else {
        ZOOM_WHEEL_LN
    };
    (-dy * ln).exp()
}

/// ln(1.2) — one mouse-wheel notch.
pub const ZOOM_WHEEL_LN: f64 = 0.182_321_556_793_954_6;
/// ln(1.003) — one touchpad pixel.
pub const ZOOM_PIXEL_LN: f64 = 0.002_995_508_979_792;

/// PDF Fit Width: page width equals the viewport. May exceed actual size.
#[must_use]
pub fn stack_fit_scale(tex_w: f64, view_w: f64) -> f64 {
    if tex_w <= 0.0 || view_w <= 0.0 {
        return 1.0;
    }
    let scale = view_w / tex_w;
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Logical pixels for one PDF edge at 100% (actual size).
///
/// `points × 96/72`. One point is 1/72 inch and 96 CSS pixels are one inch.
/// GTK sizes are already logical pixels, so `display_scale` is ignored.
/// Render resolution uses the monitor scale on its own.
#[must_use]
pub fn pdf_actual_px(points: f64, display_scale: f64) -> f64 {
    let _ = display_scale;
    if !points.is_finite() || points <= 0.0 {
        return 0.0;
    }
    points * (96.0 / 72.0)
}

/// Zoom on a raster so the page is `percent` of actual size.
#[must_use]
pub fn pdf_zoom_for_percent(tex_px: f64, points: f64, display_scale: f64, percent: f64) -> f64 {
    let actual = pdf_actual_px(points, display_scale);
    if !tex_px.is_finite() || tex_px <= 0.0 {
        return 1.0;
    }
    let pct = if percent.is_finite() && percent > 0.0 {
        percent
    } else {
        100.0
    };
    let zoom = actual * (pct / 100.0) / tex_px;
    if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    }
}

/// How Automatic sizes a PDF. Stored as `pdf-default-zoom`. Default is 100%.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PdfAutomaticChoice {
    /// Fit the width, and never pass this percent of actual size.
    Percent(u16),
    /// Fit the width with no cap.
    FitWidth,
    /// Always show the whole page.
    FitPage,
}

impl PdfAutomaticChoice {
    /// GSettings token. Unknown values are 100%.
    #[must_use]
    pub fn from_token(raw: &str) -> Self {
        match raw {
            "fit-width" => Self::FitWidth,
            "fit-page" => Self::FitPage,
            "125" => Self::Percent(125),
            "150" => Self::Percent(150),
            "200" => Self::Percent(200),
            _ => Self::Percent(100),
        }
    }

    /// Token written to `pdf-default-zoom`.
    #[must_use]
    pub fn token(self) -> &'static str {
        match self {
            Self::FitWidth => "fit-width",
            Self::FitPage => "fit-page",
            Self::Percent(125) => "125",
            Self::Percent(150) => "150",
            Self::Percent(200) => "200",
            Self::Percent(_) => "100",
        }
    }
}

/// Automatic size for one page.
///
/// [`PdfAutomaticChoice::FitPage`] always contains the page. A landscape page
/// (`points_w > points_h`) also contains the page. Any other page uses the
/// width. [`PdfAutomaticChoice::FitWidth`] has no cap. A percent caps that
/// width at that much of actual size. The default percent is 100.
#[must_use]
pub fn pdf_automatic_zoom(
    tex_w: f64,
    tex_h: f64,
    points_w: f64,
    points_h: f64,
    view_w: f64,
    view_h: f64,
    display_scale: f64,
    choice: PdfAutomaticChoice,
) -> f64 {
    let contain = contain_scale(tex_w, tex_h, view_w, view_h);
    if matches!(choice, PdfAutomaticChoice::FitPage) || points_w > points_h {
        return contain;
    }
    let fit_w = stack_fit_scale(tex_w, view_w);
    if matches!(choice, PdfAutomaticChoice::FitWidth) {
        return if fit_w.is_finite() { fit_w } else { 1.0 };
    }
    let percent = match choice {
        PdfAutomaticChoice::Percent(pct) if pct > 0 => f64::from(pct),
        _ => 100.0,
    };
    let cap = pdf_zoom_for_percent(tex_w, points_w, display_scale, percent);
    if fit_w.is_finite() && cap.is_finite() {
        fit_w.min(cap)
    } else if fit_w.is_finite() {
        fit_w
    } else {
        1.0
    }
}

/// Render scale as `(step, 1.25^step)`.
///
/// `step` is the smallest integer whose power of 1.25 is at least
/// `zoom × widget_scale`. Zoom 1 on a 1x monitor is step 0.
#[must_use]
pub fn pdf_render_level(zoom: f64, widget_scale: f64) -> (i32, f64) {
    let scale = if widget_scale.is_finite() && widget_scale > 0.0 {
        widget_scale
    } else {
        1.0
    };
    let zoom = if zoom.is_finite() && zoom > 0.0 {
        zoom
    } else {
        1.0
    };
    let target = (zoom * scale).clamp(1.25_f64.powi(-16), 1.25_f64.powi(24));
    let mut step_i: i32 = 0;
    let mut step = 1.0_f64;
    if target >= 1.0 {
        while step < target - 1e-9 && step_i < 24 {
            step *= 1.25;
            step_i += 1;
        }
    } else {
        while step / 1.25 >= target - 1e-9 && step_i > -16 {
            step /= 1.25;
            step_i -= 1;
        }
    }
    (step_i, step)
}

/// `1.25^step` from [`pdf_render_level`].
#[must_use]
pub fn pdf_render_multiplier(zoom: f64, widget_scale: f64) -> f64 {
    pdf_render_level(zoom, widget_scale).1
}

/// Cache key for a zoom and a monitor scale. See [`pdf_render_level`].
#[must_use]
pub fn pdf_render_step(zoom: f64, widget_scale: f64) -> i32 {
    pdf_render_level(zoom, widget_scale).0
}

/// Device pixels per PDF point for a zoom and a monitor scale.
#[must_use]
pub fn pdf_px_per_pt(zoom: f64, widget_scale: f64) -> f64 {
    pdf_render_multiplier(zoom, widget_scale) * (96.0 / 72.0)
}

/// Pages to redraw after zoom settles: visible ones, then the page before
/// and the page after that span.
#[must_use]
pub fn pdf_sharp_pages(scroll: f64, view_h: f64, heights: &[f64], gap: f64) -> Vec<u32> {
    if heights.is_empty() {
        return Vec::new();
    }
    let scroll = if scroll.is_finite() {
        scroll.max(0.0)
    } else {
        0.0
    };
    let view_h = if view_h.is_finite() && view_h > 0.0 {
        view_h
    } else {
        0.0
    };
    let gap = gap.max(0.0);
    let mut visible = Vec::new();
    let mut y = 0.0;
    for (i, h) in heights.iter().enumerate() {
        let h = h.max(0.0);
        let top = y;
        let bottom = y + h;
        if bottom > scroll && top < scroll + view_h {
            visible.push(i as u32);
        }
        y = bottom + gap;
    }
    if visible.is_empty() {
        visible.push(page_at_center(scroll, view_h, heights, gap));
    }
    let first = visible[0];
    let last = visible[visible.len() - 1];
    let mut out = visible;
    if first > 0 {
        let prev = first - 1;
        if !out.contains(&prev) {
            out.push(prev);
        }
    }
    let next = last.saturating_add(1);
    if (next as usize) < heights.len() && !out.contains(&next) {
        out.push(next);
    }
    out
}

/// Sharp tile covering `view` on a page of `page_px`, in full-resolution pixels.
///
/// `view` is `(x, y, width, height)`. The tile grows by `margin` times the
/// view size on every side, snaps outward to `grid`, and stays inside the
/// page. Each edge is at most [`PDF_TILE_EDGE_MAX`].
#[must_use]
pub fn tile_rect(
    view: (f64, f64, f64, f64),
    page_px: (f64, f64),
    grid: i32,
    margin: f64,
) -> (i32, i32, u16, u16) {
    let grid = grid.max(1);
    let margin = if margin.is_finite() && margin > 0.0 {
        margin
    } else {
        0.0
    };
    let (mut vx, mut vy, mut vw, mut vh) = view;
    if !vx.is_finite() {
        vx = 0.0;
    }
    if !vy.is_finite() {
        vy = 0.0;
    }
    if !vw.is_finite() || vw < 0.0 {
        vw = 0.0;
    }
    if !vh.is_finite() || vh < 0.0 {
        vh = 0.0;
    }
    let page_w = if page_px.0.is_finite() && page_px.0 >= 1.0 {
        page_px.0
    } else {
        1.0
    };
    let page_h = if page_px.1.is_finite() && page_px.1 >= 1.0 {
        page_px.1
    } else {
        1.0
    };
    if vx < 0.0 {
        vw = (vw + vx).max(0.0);
        vx = 0.0;
    }
    if vy < 0.0 {
        vh = (vh + vy).max(0.0);
        vy = 0.0;
    }
    vw = vw.min((page_w - vx).max(0.0)).max(1.0);
    vh = vh.min((page_h - vy).max(0.0)).max(1.0);
    if vx >= page_w {
        vx = (page_w - 1.0).max(0.0);
    }
    if vy >= page_h {
        vy = (page_h - 1.0).max(0.0);
    }
    let x_end = vx + vw + vw * margin;
    let y_end = vy + vh + vh * margin;
    let mut x0 = vx - vw * margin;
    let mut y0 = vy - vh * margin;
    let g = f64::from(grid);
    x0 = (x0 / g).floor() * g;
    y0 = (y0 / g).floor() * g;
    let mut x1 = (x_end / g).ceil() * g;
    let mut y1 = (y_end / g).ceil() * g;
    x0 = x0.max(0.0);
    y0 = y0.max(0.0);
    x1 = x1.min(page_w).max(x0);
    y1 = y1.min(page_h).max(y0);
    let mut x = x0.floor() as i32;
    let mut y = y0.floor() as i32;
    let mut w = (x1 - x0).ceil() as i32;
    let mut h = (y1 - y0).ceil() as i32;
    if w < 1 {
        w = 1;
    }
    if h < 1 {
        h = 1;
    }
    let page_wi = page_w.floor() as i32;
    let page_hi = page_h.floor() as i32;
    if w > PDF_TILE_EDGE_MAX {
        let center = vx + vw * 0.5;
        let mut nx = (center - f64::from(PDF_TILE_EDGE_MAX) * 0.5).floor() as i32;
        if nx < 0 {
            nx = 0;
        }
        nx = (nx / grid) * grid;
        if nx + PDF_TILE_EDGE_MAX > page_wi {
            nx = ((page_wi - PDF_TILE_EDGE_MAX) / grid) * grid;
        }
        if nx < 0 {
            nx = 0;
        }
        x = nx;
        w = PDF_TILE_EDGE_MAX.min((page_wi - nx).max(1));
    }
    if h > PDF_TILE_EDGE_MAX {
        let center = vy + vh * 0.5;
        let mut ny = (center - f64::from(PDF_TILE_EDGE_MAX) * 0.5).floor() as i32;
        if ny < 0 {
            ny = 0;
        }
        ny = (ny / grid) * grid;
        if ny + PDF_TILE_EDGE_MAX > page_hi {
            ny = ((page_hi - PDF_TILE_EDGE_MAX) / grid) * grid;
        }
        if ny < 0 {
            ny = 0;
        }
        y = ny;
        h = PDF_TILE_EDGE_MAX.min((page_hi - ny).max(1));
    }
    if x < 0 {
        x = 0;
    }
    if y < 0 {
        y = 0;
    }
    if page_wi > 0 && x >= page_wi {
        x = page_wi - 1;
    }
    if page_hi > 0 && y >= page_hi {
        y = page_hi - 1;
    }
    w = w
        .min(page_wi.saturating_sub(x))
        .min(PDF_TILE_EDGE_MAX)
        .max(1);
    h = h
        .min(page_hi.saturating_sub(y))
        .min(PDF_TILE_EDGE_MAX)
        .max(1);
    (x, y, w as u16, h as u16)
}

/// True when `view` `(x, y, width, height)` sits inside `tile`.
#[must_use]
pub fn tile_covers_view(view: (f64, f64, f64, f64), tile: (i32, i32, u16, u16)) -> bool {
    let (x, y, w, h) = view;
    if !x.is_finite() || !y.is_finite() || !w.is_finite() || !h.is_finite() || w < 0.0 || h < 0.0 {
        return false;
    }
    let left = f64::from(tile.0);
    let top = f64::from(tile.1);
    let right = left + f64::from(tile.2);
    let bottom = top + f64::from(tile.3);
    x >= left - 1.0 && y >= top - 1.0 && x + w <= right + 1.0 && y + h <= bottom + 1.0
}

/// PDF stack Fill: page width equals viewport (may upscale).
#[must_use]
pub fn stack_fill_scale(tex_w: f64, view_w: f64) -> f64 {
    if tex_w <= 0.0 || view_w <= 0.0 {
        return 1.0;
    }
    let scale = view_w / tex_w;
    if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    }
}

/// Inclusive start, exclusive end.
#[must_use]
pub fn lazy_range(current: u32, count: u32, radius: u32) -> (u32, u32) {
    if count == 0 {
        return (0, 0);
    }
    let start = current.saturating_sub(radius);
    let end = current.saturating_add(radius).saturating_add(1).min(count);
    (start, end)
}

#[must_use]
pub fn offset_for_page(index: u32, heights: &[f64], gap: f64) -> f64 {
    let mut y = 0.0;
    let n = index as usize;
    for (i, h) in heights.iter().enumerate() {
        if i >= n {
            break;
        }
        y += h.max(0.0) + gap.max(0.0);
    }
    y
}

/// Page whose vertical span contains the viewport center.
#[must_use]
pub fn page_at_center(scroll_y: f64, view_h: f64, heights: &[f64], gap: f64) -> u32 {
    if heights.is_empty() {
        return 0;
    }
    let center = scroll_y.max(0.0) + (view_h.max(0.0) * 0.5);
    let mut y = 0.0;
    let last = heights.len() - 1;
    for (i, h) in heights.iter().enumerate() {
        let bottom = y + h.max(0.0);
        if center < bottom || i == last {
            return i as u32;
        }
        y = bottom + gap.max(0.0);
    }
    last as u32
}

/// Keep `content` under the same viewport pixel after a uniform scale about origin.
#[must_use]
pub fn zoom_focus_scroll(content: f64, viewport: f64, ratio: f64) -> f64 {
    let ratio = if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        1.0
    };
    content * ratio - viewport
}

/// Map a stacked-page coordinate through a zoom. Page sizes scale; `gap` does not.
#[must_use]
pub fn remap_stack_pos(pos: f64, sizes: &[f64], gap: f64, ratio: f64) -> f64 {
    let ratio = if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        1.0
    };
    if sizes.is_empty() {
        return pos * ratio;
    }
    let gap = gap.max(0.0);
    let mut y = 0.0;
    let mut new_y = 0.0;
    let last = sizes.len() - 1;
    for (i, h) in sizes.iter().enumerate() {
        let h = h.max(0.0);
        let bottom = y + h;
        if pos <= bottom {
            return new_y + (pos - y).max(0.0) * ratio;
        }
        if pos < bottom + gap || i == last {
            return new_y + h * ratio + (pos - bottom).max(0.0);
        }
        y = bottom + gap;
        new_y += h * ratio + gap;
    }
    pos * ratio
}

#[must_use]
pub fn clamp_scroll(value: f64, upper: f64, page_size: f64) -> f64 {
    let max = (upper - page_size).max(0.0);
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(0.0, max)
    }
}

#[must_use]
pub fn preserve_scroll(
    value: f64,
    upper: f64,
    page_size: f64,
    new_upper: f64,
    new_page: f64,
) -> f64 {
    let span = (upper - page_size).max(0.0);
    let frac = if span <= 0.0 {
        0.0
    } else {
        (value / span).clamp(0.0, 1.0)
    };
    let new_span = (new_upper - new_page).max(0.0);
    frac * new_span
}

/// Pixel size of a drag on an image. Not a crop.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeasuredPixels {
    pub width: u32,
    pub height: u32,
}

/// A point on the measure rectangle. [`MeasureGrip::Body`] moves it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasureGrip {
    NorthWest,
    North,
    NorthEast,
    West,
    East,
    SouthWest,
    South,
    SouthEast,
    Body,
}

/// Hit size of a handle, in view pixels.
pub const MEASURE_GRIP_PX: f64 = 8.0;

/// Which edge carries a readout. Width uses the horizontal edges. Height uses the vertical edges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MeasureLabelSide {
    Top,
    Bottom,
    Left,
    Right,
}

/// Top-left of each readout, in view pixels. The label center sits on the chosen edge.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureLabels {
    pub width_side: MeasureLabelSide,
    pub height_side: MeasureLabelSide,
    pub width_at: (f64, f64),
    pub height_at: (f64, f64),
}

/// Logical pixel size of a texture-space rectangle.
#[must_use]
pub fn measure_rect_pixels(rect: (f64, f64, f64, f64), logical_per_tex: f64) -> MeasuredPixels {
    let factor = if logical_per_tex.is_finite() && logical_per_tex > 0.0 {
        logical_per_tex
    } else {
        1.0
    };
    MeasuredPixels {
        width: (rect.2.abs() * factor).round().max(1.0) as u32,
        height: (rect.3.abs() * factor).round().max(1.0) as u32,
    }
}

/// Map a texture rectangle into the view. `None` when the destination is empty.
#[must_use]
pub fn texture_rect_to_view(
    rect: (f64, f64, f64, f64),
    origin_x: f64,
    origin_y: f64,
    dest_w: f64,
    dest_h: f64,
    tex_w: f64,
    tex_h: f64,
) -> Option<(f64, f64, f64, f64)> {
    if dest_w <= 0.0 || dest_h <= 0.0 || tex_w <= 0.0 || tex_h <= 0.0 {
        return None;
    }
    let sx = dest_w / tex_w;
    let sy = dest_h / tex_h;
    Some((
        origin_x + rect.0 * sx,
        origin_y + rect.1 * sy,
        rect.2 * sx,
        rect.3 * sy,
    ))
}

/// Map a view point into texture pixels, clamped to the image.
#[must_use]
pub fn view_point_to_texture(
    x: f64,
    y: f64,
    origin_x: f64,
    origin_y: f64,
    dest_w: f64,
    dest_h: f64,
    tex_w: f64,
    tex_h: f64,
) -> Option<(f64, f64)> {
    if dest_w <= 0.0 || dest_h <= 0.0 || tex_w <= 0.0 || tex_h <= 0.0 {
        return None;
    }
    Some((
        ((x - origin_x) / dest_w * tex_w).clamp(0.0, tex_w),
        ((y - origin_y) / dest_h * tex_h).clamp(0.0, tex_h),
    ))
}

/// Handle under a view point. Corners win, then edges, then the interior.
#[must_use]
pub fn measure_grip_at(
    rect: (f64, f64, f64, f64),
    x: f64,
    y: f64,
    radius: f64,
) -> Option<MeasureGrip> {
    let (rx, ry, rw, rh) = rect;
    if rw <= 0.0 || rh <= 0.0 || !radius.is_finite() || radius < 0.0 {
        return None;
    }
    let corners = [
        (MeasureGrip::NorthWest, rx, ry),
        (MeasureGrip::NorthEast, rx + rw, ry),
        (MeasureGrip::SouthWest, rx, ry + rh),
        (MeasureGrip::SouthEast, rx + rw, ry + rh),
    ];
    if let Some(grip) = nearest_grip(&corners, x, y, radius) {
        return Some(grip);
    }
    let edges = [
        (MeasureGrip::North, rx + rw * 0.5, ry),
        (MeasureGrip::South, rx + rw * 0.5, ry + rh),
        (MeasureGrip::West, rx, ry + rh * 0.5),
        (MeasureGrip::East, rx + rw, ry + rh * 0.5),
    ];
    if let Some(grip) = nearest_grip(&edges, x, y, radius) {
        return Some(grip);
    }
    if x >= rx && x <= rx + rw && y >= ry && y <= ry + rh {
        Some(MeasureGrip::Body)
    } else {
        None
    }
}

fn nearest_grip(
    points: &[(MeasureGrip, f64, f64)],
    x: f64,
    y: f64,
    radius: f64,
) -> Option<MeasureGrip> {
    let mut best: Option<(MeasureGrip, f64)> = None;
    for &(grip, px, py) in points {
        let distance = (px - x).hypot(py - y);
        if distance > radius {
            continue;
        }
        if best.is_none_or(|(_, best_distance)| distance < best_distance) {
            best = Some((grip, distance));
        }
    }
    best.map(|(grip, _)| grip)
}

/// Move a rectangle and keep it inside the image. The size stays the same.
#[must_use]
pub fn measure_translate(
    origin: (f64, f64, f64, f64),
    dx: f64,
    dy: f64,
    bounds_w: f64,
    bounds_h: f64,
) -> (f64, f64, f64, f64) {
    let (_, _, w, h) = origin;
    let w = w.clamp(1.0, bounds_w.max(1.0));
    let h = h.clamp(1.0, bounds_h.max(1.0));
    let x = (origin.0 + dx).clamp(0.0, (bounds_w - w).max(0.0));
    let y = (origin.1 + dy).clamp(0.0, (bounds_h - h).max(0.0));
    (x, y, w, h)
}

/// Resize from the grip. The opposite edges stay put. The result stays inside the image.
#[must_use]
pub fn measure_resize(
    origin: (f64, f64, f64, f64),
    grip: MeasureGrip,
    pointer_x: f64,
    pointer_y: f64,
    bounds_w: f64,
    bounds_h: f64,
) -> (f64, f64, f64, f64) {
    let (x, y, w, h) = origin;
    let mut left = x;
    let mut top = y;
    let mut right = x + w;
    let mut bottom = y + h;
    let pointer_x = pointer_x.clamp(0.0, bounds_w.max(0.0));
    let pointer_y = pointer_y.clamp(0.0, bounds_h.max(0.0));
    match grip {
        MeasureGrip::North | MeasureGrip::NorthEast | MeasureGrip::NorthWest => top = pointer_y,
        MeasureGrip::South | MeasureGrip::SouthEast | MeasureGrip::SouthWest => bottom = pointer_y,
        MeasureGrip::West | MeasureGrip::East | MeasureGrip::Body => {}
    }
    match grip {
        MeasureGrip::West | MeasureGrip::NorthWest | MeasureGrip::SouthWest => left = pointer_x,
        MeasureGrip::East | MeasureGrip::NorthEast | MeasureGrip::SouthEast => right = pointer_x,
        MeasureGrip::North | MeasureGrip::South | MeasureGrip::Body => {}
    }
    if right < left {
        std::mem::swap(&mut left, &mut right);
    }
    if bottom < top {
        std::mem::swap(&mut top, &mut bottom);
    }
    if right - left < 1.0 {
        right = (left + 1.0).min(bounds_w.max(1.0));
        left = (right - 1.0).max(0.0);
    }
    if bottom - top < 1.0 {
        bottom = (top + 1.0).min(bounds_h.max(1.0));
        top = (bottom - 1.0).max(0.0);
    }
    (left, top, right - left, bottom - top)
}

/// Inset of a readout from the inside of the selection edge, in view pixels.
pub const MEASURE_LABEL_INSET: f64 = 6.0;

/// Snap a measure rectangle onto whole image pixels. The size stays at least one pixel.
#[must_use]
pub fn snap_measure_rect(
    rect: (f64, f64, f64, f64),
    bounds_w: f64,
    bounds_h: f64,
) -> (f64, f64, f64, f64) {
    let (x, y, w, h) = rect;
    let bounds_w = bounds_w.max(1.0);
    let bounds_h = bounds_h.max(1.0);
    let w = w.round().clamp(1.0, bounds_w);
    let h = h.round().clamp(1.0, bounds_h);
    let x = x.round().clamp(0.0, bounds_w - w);
    let y = y.round().clamp(0.0, bounds_h - h);
    (x, y, w, h)
}

/// Width and height stay inside the selection. A side string is the pixel gap
/// on that side, and it is absent when the selection touches the image.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MeasureReadout {
    pub width: String,
    pub height: String,
    pub top: Option<String>,
    pub right: Option<String>,
    pub bottom: Option<String>,
    pub left: Option<String>,
}

/// Pixel gaps between a snapped rectangle and the image edges.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct MeasureMargins {
    pub top: u32,
    pub right: u32,
    pub bottom: u32,
    pub left: u32,
}

/// Gaps around `rect`, in the same pixels as [`measure_rect_pixels`]. A side that
/// touches the image is `0`.
#[must_use]
pub fn measure_margin_pixels(
    rect: (f64, f64, f64, f64),
    bounds_w: f64,
    bounds_h: f64,
    logical_per_tex: f64,
) -> MeasureMargins {
    let factor = if logical_per_tex.is_finite() && logical_per_tex > 0.0 {
        logical_per_tex
    } else {
        1.0
    };
    let (x, y, w, h) = rect;
    MeasureMargins {
        top: margin_px(y, factor),
        right: margin_px(bounds_w - (x + w), factor),
        bottom: margin_px(bounds_h - (y + h), factor),
        left: margin_px(x, factor),
    }
}

fn margin_px(span: f64, factor: f64) -> u32 {
    if !span.is_finite() || span <= 0.0 {
        return 0;
    }
    let px = (span * factor).round();
    if !px.is_finite() || px <= 0.0 {
        0
    } else {
        px as u32
    }
}

/// Where a gap chip sits. `None` means that side is not drawn.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MeasureGapPlaces {
    pub top: Option<(f64, f64)>,
    pub right: Option<(f64, f64)>,
    pub bottom: Option<(f64, f64)>,
    pub left: Option<(f64, f64)>,
}

/// Center each gap chip in the margin on that side of the selection.
/// A side is omitted when its margin is not positive. The chip stays on the image.
#[must_use]
pub fn measure_gap_places(
    image: (f64, f64, f64, f64),
    selection: (f64, f64, f64, f64),
    top: Option<(f64, f64)>,
    right: Option<(f64, f64)>,
    bottom: Option<(f64, f64)>,
    left: Option<(f64, f64)>,
) -> MeasureGapPlaces {
    let (ix, iy, iw, ih) = image;
    let (sx, sy, sw, sh) = selection;
    if iw <= 0.0 || ih <= 0.0 || sw <= 0.0 || sh <= 0.0 {
        return MeasureGapPlaces {
            top: None,
            right: None,
            bottom: None,
            left: None,
        };
    }
    let sel_right = sx + sw;
    let sel_bottom = sy + sh;
    MeasureGapPlaces {
        top: top.and_then(|size| {
            place_chip(
                (ix, iw, sx, sw, size.0),
                (iy, ih, iy, sy - iy, size.1),
                false,
            )
        }),
        bottom: bottom.and_then(|size| {
            place_chip(
                (ix, iw, sx, sw, size.0),
                (iy, ih, sel_bottom, iy + ih - sel_bottom, size.1),
                false,
            )
        }),
        left: left.and_then(|size| {
            place_chip(
                (ix, iw, ix, sx - ix, size.0),
                (iy, ih, sy, sh, size.1),
                true,
            )
        }),
        right: right.and_then(|size| {
            place_chip(
                (ix, iw, sel_right, ix + iw - sel_right, size.0),
                (iy, ih, sy, sh, size.1),
                true,
            )
        }),
    }
}

/// Each axis is `(image origin, image span, band origin, band span, label)`.
/// `margin_on_x` names the axis that must have a positive gap.
fn place_chip(
    x: (f64, f64, f64, f64, f64),
    y: (f64, f64, f64, f64, f64),
    margin_on_x: bool,
) -> Option<(f64, f64)> {
    let margin = if margin_on_x { x.3 } else { y.3 };
    if !margin.is_finite() || margin <= 0.0 {
        return None;
    }
    Some((
        clamp_on_span(x.2 + (x.3 - x.4) * 0.5, x.0, x.1, x.4),
        clamp_on_span(y.2 + (y.3 - y.4) * 0.5, y.0, y.1, y.4),
    ))
}

fn clamp_on_span(pos: f64, origin: f64, span: f64, label: f64) -> f64 {
    if !pos.is_finite() || !origin.is_finite() || !span.is_finite() || span <= 0.0 {
        return origin;
    }
    let room = span - label;
    let far = if room > 0.0 { origin + room } else { origin };
    pos.clamp(origin, far)
}

/// Width stays inside under the top edge. Height stays inside beside the left edge.
/// A label larger than its span starts at the span origin. The painter clips the rest.
#[must_use]
pub fn measure_label_places(
    rect: (f64, f64, f64, f64),
    width_size: (f64, f64),
    height_size: (f64, f64),
) -> MeasureLabels {
    let (rx, ry, rw, rh) = rect;
    MeasureLabels {
        width_side: MeasureLabelSide::Top,
        height_side: MeasureLabelSide::Left,
        width_at: (
            inside_span(rx, rw, width_size.0, true),
            inside_span(ry, rh, width_size.1, false),
        ),
        height_at: (
            inside_span(rx, rw, height_size.0, false),
            inside_span(ry, rh, height_size.1, true),
        ),
    }
}

/// `center` uses the middle of the span. Otherwise the label sits `MEASURE_LABEL_INSET` inside the start edge.
/// The returned origin is always inside the span, even when the label is larger than it.
fn inside_span(origin: f64, span: f64, label: f64, center: bool) -> f64 {
    if !span.is_finite() || span <= 0.0 || !label.is_finite() || label < 0.0 {
        return origin;
    }
    let room = span - label;
    let pos = if center {
        origin + room * 0.5
    } else {
        origin + MEASURE_LABEL_INSET
    };
    let far = if room > 0.0 { origin + room } else { origin };
    pos.clamp(origin, far)
}

/// Map a viewport drag to image pixels and a texture-space rectangle.
///
/// `logical_per_tex` is the raster factor: logical pixels per texture pixel.
/// A click that does not cross half a texture pixel returns `None`.
#[must_use]
pub fn measure_pixel_span(
    tex_w: f64,
    tex_h: f64,
    view_w: f64,
    view_h: f64,
    layout: MediaLayout,
    zoom: f64,
    pan_x: f64,
    pan_y: f64,
    logical_per_tex: f64,
    x0: f64,
    y0: f64,
    x1: f64,
    y1: f64,
) -> Option<(MeasuredPixels, (f64, f64, f64, f64))> {
    if tex_w <= 0.0 || tex_h <= 0.0 {
        return None;
    }
    let factor = if logical_per_tex.is_finite() && logical_per_tex > 0.0 {
        logical_per_tex
    } else {
        1.0
    };
    let (origin_x, origin_y, dest_w, dest_h) =
        image_dest_rect(tex_w, tex_h, view_w, view_h, layout, zoom, pan_x, pan_y);
    if dest_w <= 0.0 || dest_h <= 0.0 {
        return None;
    }
    let to_tex = |point: f64, origin: f64, dest: f64, tex: f64| {
        ((point - origin) / dest * tex).clamp(0.0, tex)
    };
    let ax = to_tex(x0, origin_x, dest_w, tex_w);
    let ay = to_tex(y0, origin_y, dest_h, tex_h);
    let bx = to_tex(x1, origin_x, dest_w, tex_w);
    let by = to_tex(y1, origin_y, dest_h, tex_h);
    let span_w = (ax - bx).abs();
    let span_h = (ay - by).abs();
    if span_w < 0.5 && span_h < 0.5 {
        return None;
    }
    let width = (span_w * factor).round().max(1.0) as u32;
    let height = (span_h * factor).round().max(1.0) as u32;
    Some((
        MeasuredPixels { width, height },
        (ax.min(bx), ay.min(by), span_w, span_h),
    ))
}

#[must_use]
pub fn page_label(index: u32, count: u32) -> String {
    if count == 0 {
        "0 / 0".into()
    } else {
        format!("{} / {count}", index + 1)
    }
}

#[cfg(test)]
#[path = "view_tests.rs"]
mod tests;
