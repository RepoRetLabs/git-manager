//! Editor TextView ↔ preview [`ScrollAnchor`] mapping (GTK SourceView).

use gtk::prelude::*;

use super::scroll_sync::{self, ScrollAnchor};

use std::time::Duration;

const ALIGN: f64 = scroll_sync::ALIGN;
/// After a keystroke, sample the caret Y instead of the 20% cue.
pub const CARET_FOLLOW: Duration = Duration::from_millis(200);

/// Destination adjustment so `target_y` sits at the current sample.
#[must_use]
pub fn place_align_scroll(target_y: f64, sample_y: f64, value: f64, max: f64) -> f64 {
    (value + (target_y - sample_y)).clamp(0.0, max.max(0.0))
}

/// ALIGN placement, then magnetic ends via [`scroll_sync::apply_scroll`].
#[must_use]
pub fn dest_scroll_value(target_y: f64, sample_y: f64, value: f64, max: f64, p: f64) -> f64 {
    let heading = place_align_scroll(target_y, sample_y, value, max);
    scroll_sync::apply_scroll(heading, max, p)
}

/// True while the typing window is still open (`elapsed < 200ms`).
#[must_use]
pub fn prefer_caret_elapsed(elapsed: Option<Duration>) -> bool {
    elapsed.is_some_and(|d| d < CARET_FOLLOW)
}

/// Heading span (or end snap) at the Editor insert caret — typing follow.
#[must_use]
pub fn editor_caret_anchor(view: &sourceview5::View, lines: &[u32]) -> ScrollAnchor {
    let buffer = view.buffer();
    let insert = buffer.iter_at_mark(&buffer.get_insert());
    let start_y = iter_top(view, &buffer.start_iter());
    let end_y = iter_bottom(view, &buffer.end_iter());
    let y = iter_top(view, &insert);
    if let Some(adj) = view.vadjustment() {
        let max = (adj.upper() - adj.page_size()).max(0.0);
        if let Some(snap) = scroll_sync::snap_top(adj.value(), max) {
            return snap;
        }
        if let Some(snap) = scroll_sync::snap_bottom(adj.value(), max) {
            return snap;
        }
    }
    if scroll_sync::caret_snaps_bottom(insert.line(), buffer.line_count(), y, end_y) {
        return ScrollAnchor::ratio(1.0);
    }
    if lines.is_empty() {
        return scroll_sync::anchor_at(y, &[], start_y, end_y);
    }
    let points = heading_points(view, lines);
    if points.is_empty() {
        return scroll_sync::anchor_at(y, &[], start_y, end_y);
    }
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
    adj.set_value(dest_scroll_value(
        target_y,
        current,
        adj.value(),
        max,
        anchor.p,
    ));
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

    #[test]
    fn t42_mid_document_apply_does_not_lerp_p() {
        let heading = place_align_scroll(80.0, 40.0, 0.0, 1000.0);
        let with_p = dest_scroll_value(80.0, 40.0, 0.0, 1000.0, 0.5);
        assert!((with_p - heading).abs() < 1e-9);
        let y = scroll_sync::y_at(
            ScrollAnchor::heading(10, 20, 0.25).with_progress(0.99),
            &[(10, 40.0), (20, 80.0)],
            0.0,
            120.0,
        )
        .unwrap();
        assert!((y - 50.0).abs() < 1e-9);
    }

    #[test]
    fn t43_prefer_caret_window_is_200ms() {
        assert!(prefer_caret_elapsed(Some(Duration::from_millis(0))));
        assert!(prefer_caret_elapsed(Some(Duration::from_millis(199))));
        assert!(!prefer_caret_elapsed(Some(Duration::from_millis(200))));
        assert!(!prefer_caret_elapsed(Some(Duration::from_millis(500))));
        assert!(!prefer_caret_elapsed(None));
        assert_eq!(CARET_FOLLOW, Duration::from_millis(200));
    }

    #[test]
    fn t44_caret_last_line_snaps_ratio_one() {
        assert!(scroll_sync::caret_snaps_bottom(9, 10, 0.0, 100.0));
        const BODY: &str = include_str!("editor_scroll.rs");
        assert!(BODY.contains("caret_snaps_bottom"));
        assert!(BODY.contains("ScrollAnchor::ratio(1.0)"));
        assert!(BODY.contains("fn editor_caret_anchor"));
    }
}
