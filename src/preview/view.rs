//! GTK-free media Fit/Fill/Zoom and PDF page index. Paint is `media_view.rs`.

use super::media::PreviewKind;

/// How the texture is laid out in the viewport.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MediaLayout {
    /// Contain; do not upscale (GtkPicture ScaleDown). Default.
    Fit,
    /// Cover the viewport (GtkPicture Cover).
    Fill,
    /// Native pixels times an explicit zoom factor.
    Zoom,
}

pub const ZOOM_MIN: f64 = 0.25;
pub const ZOOM_MAX: f64 = 8.0;
pub const ZOOM_STEP: f64 = 1.25;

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

/// ScaleDown fit: contain, never larger than 1.
#[must_use]
pub fn fit_displayed_scale(tex_w: f64, tex_h: f64, view_w: f64, view_h: f64) -> f64 {
    contain_scale(tex_w, tex_h, view_w, view_h).min(1.0)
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
