//! Editor TextView ↔ preview [`ScrollAnchor`] mapping (GTK SourceView).

use gtk::prelude::*;

use super::scroll_sync::{self, ScrollAnchor};

const ALIGN: f64 = scroll_sync::ALIGN;

/// Destination adjustment so `target_y` sits at the current sample.
#[must_use]
pub fn place_align_scroll(target_y: f64, sample_y: f64, value: f64, max: f64) -> f64 {
    (value + (target_y - sample_y)).clamp(0.0, max.max(0.0))
}

/// Heading span (or ratio fallback) at the Editor sample point (20% cue).
#[must_use]
pub fn editor_scroll_anchor(view: &sourceview5::View, lines: &[u32]) -> ScrollAnchor {
    if let Some(adj) = view.vadjustment() {
        let max = (adj.upper() - adj.page_size()).max(0.0);
        if let Some(snap) = scroll_sync::snap_top(adj.value(), max) {
            return snap;
        }
        if let Some(snap) = scroll_sync::snap_bottom(adj.value(), max) {
            return snap;
        }
    }
    if lines.is_empty() {
        return editor_ratio(view);
    }
    let rect = view.visible_rect();
    if rect.height() <= 0 {
        return editor_ratio(view);
    }
    let y = f64::from(rect.y()) + f64::from(rect.height()) * ALIGN;
    let points = heading_points(view, lines);
    if points.is_empty() {
        return editor_ratio(view);
    }
    let buffer = view.buffer();
    let start_y = iter_top(view, &buffer.start_iter());
    let end_y = iter_bottom(view, &buffer.end_iter());
    let mut anchor = scroll_sync::anchor_at(y, &points, start_y, end_y);
    if let Some(adj) = view.vadjustment() {
        let max = (adj.upper() - adj.page_size()).max(0.0);
        let p = if max <= scroll_sync::END_EPS {
            0.0
        } else {
            scroll_sync::clamp_01(adj.value() / max)
        };
        anchor = anchor.with_progress(p);
    }
    anchor
}

/// Apply a [`ScrollAnchor`] to the SourceView adjustment (ALIGN placement).
pub fn apply_anchor_to_editor(
    view: &sourceview5::View,
    adj: &gtk::Adjustment,
    lines: &[u32],
    anchor: ScrollAnchor,
) {
    if anchor.is_ratio() {
        let max = (adj.upper() - adj.page_size()).max(0.0);
        adj.set_value(anchor.t * max);
        return;
    }
    if lines.is_empty() {
        return;
    }
    let points = heading_points(view, lines);
    let buffer = view.buffer();
    let start_y = iter_top(view, &buffer.start_iter());
    let end_y = iter_bottom(view, &buffer.end_iter());
    let Some(target_y) = scroll_sync::y_at(anchor, &points, start_y, end_y) else {
        return;
    };
    let rect = view.visible_rect();
    if rect.height() <= 0 {
        return;
    }
    let current = f64::from(rect.y()) + f64::from(rect.height()) * ALIGN;
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value(place_align_scroll(target_y, current, adj.value(), max));
}

fn editor_ratio(view: &sourceview5::View) -> ScrollAnchor {
    let Some(adj) = view.vadjustment() else {
        return ScrollAnchor::ratio(0.0);
    };
    let max = (adj.upper() - adj.page_size()).max(0.0);
    if max <= scroll_sync::END_EPS {
        return ScrollAnchor::ratio(0.0);
    }
    ScrollAnchor::ratio(scroll_sync::clamp_01(adj.value() / max))
}

fn heading_points(view: &sourceview5::View, lines: &[u32]) -> Vec<(u32, f64)> {
    let buffer = view.buffer();
    let mut points = Vec::with_capacity(lines.len());
    for &line in lines {
        if let Some(y) = line_top(view, &buffer, line) {
            points.push((line, y));
        }
    }
    points
}

fn line_top(view: &sourceview5::View, buffer: &gtk::TextBuffer, line: u32) -> Option<f64> {
    let line = i32::try_from(line.saturating_sub(1)).ok()?;
    let iter = buffer.iter_at_line(line)?;
    Some(iter_top(view, &iter))
}

fn iter_top(view: &sourceview5::View, iter: &gtk::TextIter) -> f64 {
    f64::from(view.iter_location(iter).y())
}

fn iter_bottom(view: &sourceview5::View, iter: &gtk::TextIter) -> f64 {
    let loc = view.iter_location(iter);
    f64::from(loc.y() + loc.height())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn t33_apply_places_y_at_align() {
        let target_y = 80.0;
        let viewport = 200.0;
        let value = 0.0;
        let sample = value + viewport * ALIGN;
        let next = place_align_scroll(target_y, sample, value, 1000.0);
        assert!((next + viewport * ALIGN - target_y).abs() < 1e-9);
        assert!((next - 40.0).abs() < 1e-9);
    }
}
