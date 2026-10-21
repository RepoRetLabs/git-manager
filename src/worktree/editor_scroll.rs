//! Editor TextView ↔ preview [`ScrollAnchor`] mapping (GTK SourceView).

use gtk::prelude::*;

use super::scroll_sync::{self, ScrollAnchor};

const ALIGN: f64 = scroll_sync::ALIGN;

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

/// Heading span at the Editor insert caret — typing follow.
/// Scrollbar end snaps stay on the heading path so they do not pull the typed line.
#[must_use]
pub fn editor_caret_anchor(view: &sourceview5::View, lines: &[u32]) -> ScrollAnchor {
    let buffer = view.buffer();
    let insert = buffer.iter_at_mark(&buffer.get_insert());
    let start_y = iter_top(view, &buffer.start_iter());
    let end_y = iter_bottom(view, &buffer.end_iter());
    let y = iter_top(view, &insert);
    let end_snap = view.vadjustment().and_then(|adj| {
        let max = (adj.upper() - adj.page_size()).max(0.0);
        scroll_sync::snap_top(adj.value(), max)
            .or_else(|| scroll_sync::snap_bottom(adj.value(), max))
    });
    let span = if lines.is_empty() {
        scroll_sync::anchor_at(y, &[], start_y, end_y)
    } else {
        let points = heading_points(view, lines);
        if points.is_empty() {
            scroll_sync::anchor_at(y, &[], start_y, end_y)
        } else {
            scroll_sync::anchor_at(y, &points, start_y, end_y)
        }
    };
    scroll_sync::typing_caret_anchor(
        end_snap,
        scroll_sync::caret_snaps_bottom(insert.line(), buffer.line_count(), y, end_y),
        span,
    )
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
    use std::time::Duration;

    use super::*;

    fn prefer_caret_elapsed(elapsed: Option<Duration>) -> bool {
        scroll_sync::follow_caret_while_typing(elapsed, false)
    }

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
    fn t43_prefer_caret_until_typing_stops() {
        assert!(prefer_caret_elapsed(Some(Duration::from_millis(0))));
        assert!(prefer_caret_elapsed(Some(Duration::from_millis(200))));
        assert!(prefer_caret_elapsed(Some(
            scroll_sync::TYPING_QUIET - Duration::from_millis(1)
        )));
        assert!(!prefer_caret_elapsed(Some(scroll_sync::TYPING_QUIET)));
        assert!(!prefer_caret_elapsed(None));
        assert_eq!(scroll_sync::TYPING_QUIET, Duration::from_millis(1500));
    }

    /// A gap after a key is still typing. Heading sync must not resume at 200ms.
    #[test]
    fn typing_stays_on_the_caret_past_200ms() {
        assert!(
            prefer_caret_elapsed(Some(Duration::from_millis(200))),
            "200ms is still typing; heading sync must not resume"
        );
        assert!(
            prefer_caret_elapsed(Some(Duration::from_millis(500))),
            "a pause between keys is still typing"
        );
        assert!(
            prefer_caret_elapsed(Some(Duration::from_millis(1499))),
            "typing has not stopped"
        );
        assert!(
            !prefer_caret_elapsed(Some(Duration::from_millis(1500))),
            "heading sync resumes once typing has stopped"
        );
        assert!(!prefer_caret_elapsed(None));
        const EDITOR: &str = include_str!("editor.rs");
        let flush = EDITOR.find("fn flush_viewer_scroll").expect("viewer flush");
        let body = &EDITOR[flush..EDITOR.find("fn apply_anchor_to_editor").expect("apply")];
        assert!(
            body.contains("prefer_caret"),
            "preview heading sync must wait while typing"
        );
        let prefer = EDITOR.find("fn prefer_caret").expect("prefer");
        let prefer_body = &EDITOR[prefer..prefer + 360];
        assert!(
            prefer_body.contains("user_scrolled"),
            "a scroll ends caret follow before the quiet period"
        );
        assert!(prefer_body.contains("follow_caret_while_typing"));
    }

    #[test]
    fn t44_caret_last_line_snaps_ratio_one() {
        assert!(scroll_sync::caret_snaps_bottom(9, 10, 0.0, 100.0));
        const BODY: &str = include_str!("editor_scroll.rs");
        assert!(BODY.contains("caret_snaps_bottom"));
        assert!(BODY.contains("typing_caret_anchor"));
        assert!(BODY.contains("fn editor_caret_anchor"));
        assert!(include_str!("scroll_sync.rs").contains("ScrollAnchor::ratio(1.0)"));
    }
}
