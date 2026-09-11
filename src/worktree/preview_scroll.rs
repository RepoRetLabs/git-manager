//! Viewer ScrolledWindow ↔ [`ScrollAnchor`] mapping (GTK widgets).

use gtk::prelude::*;

use super::scroll_sync::{self, ScrollAnchor};

const ALIGN: f64 = scroll_sync::ALIGN;

/// Heading document Y from widget bounds in `md_box`.
#[must_use]
pub fn heading_points(md_box: &gtk::Box, widgets: &[(u32, gtk::Widget)]) -> Vec<(u32, f64)> {
    let mut points = Vec::with_capacity(widgets.len());
    for (line, widget) in widgets {
        if *line == 0 {
            continue;
        }
        if let Some(bounds) = widget.compute_bounds(md_box) {
            points.push((*line, f64::from(bounds.y())));
        }
    }
    points
}

/// Cached heading Y, or compute and store.
pub fn cached_heading_points(
    cache: &mut Option<Vec<(u32, f64)>>,
    md_box: &gtk::Box,
    widgets: &[(u32, gtk::Widget)],
) -> Vec<(u32, f64)> {
    if let Some(points) = cache.as_ref() {
        return points.clone();
    }
    let points = heading_points(md_box, widgets);
    *cache = Some(points.clone());
    points
}

/// Heading span at 20% of the Viewer pane.
#[must_use]
pub fn preview_scroll_anchor(
    scroll: &gtk::ScrolledWindow,
    md_box: &gtk::Box,
    points: &[(u32, f64)],
) -> ScrollAnchor {
    let adj = scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    if let Some(snap) = scroll_sync::snap_top(adj.value(), max) {
        return snap;
    }
    if let Some(snap) = scroll_sync::snap_bottom(adj.value(), max) {
        return snap;
    }
    if points.is_empty() {
        return preview_ratio(&adj);
    }
    let page = adj.page_size();
    if page <= 0.0 {
        return preview_ratio(&adj);
    }
    let y = adj.value() + page * ALIGN;
    let start_y = 0.0;
    let end_y = f64::from(md_box.height().max(0));
    let mut anchor = scroll_sync::anchor_at(y, points, start_y, end_y);
    let p = if max <= scroll_sync::END_EPS {
        0.0
    } else {
        scroll_sync::clamp_01(adj.value() / max)
    };
    anchor = anchor.with_progress(p);
    anchor
}

/// Place an anchor so that Y sits at ALIGN in the Viewer.
pub fn apply_anchor_to_preview(
    scroll: &gtk::ScrolledWindow,
    md_box: &gtk::Box,
    points: &[(u32, f64)],
    anchor: ScrollAnchor,
) {
    let adj = scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    if anchor.is_ratio() {
        adj.set_value(anchor.t * max);
        return;
    }
    if points.is_empty() {
        return;
    }
    let start_y = 0.0;
    let end_y = f64::from(md_box.height().max(0));
    let Some(target_y) = scroll_sync::y_at(anchor, points, start_y, end_y) else {
        return;
    };
    let page = adj.page_size();
    if page <= 0.0 {
        return;
    }
    let current = adj.value() + page * ALIGN;
    adj.set_value(super::editor_scroll::dest_scroll_value(
        target_y,
        current,
        adj.value(),
        max,
        anchor.p,
    ));
}

fn preview_ratio(adj: &gtk::Adjustment) -> ScrollAnchor {
    let max = (adj.upper() - adj.page_size()).max(0.0);
    if max <= scroll_sync::END_EPS {
        return ScrollAnchor::ratio(0.0);
    }
    ScrollAnchor::ratio(scroll_sync::clamp_01(adj.value() / max))
}
