//! Map split-view scroll by interpolating between Markdown headings.
//!
//! GTK-free formula (md-v3 S1). `from` / `to` are 1-based source lines.
//! `0` means the document start (`from`) or end (`to`). Both `0` is a
//! document-height ratio fallback for files with no headings.
//! Wired to Editor/Viewer in S3. Covering Tools does not live-pair; record
//! at rest and [`restore_peer`] apply the last span when the other pane shows.
//! [`restore_uncover`] places both Split panes after Tools closes.

#![allow(dead_code)]

use std::time::Duration;

/// Viewport y (0–1 from the top) used for heading alignment in both panes.
/// Top fifth: ~20% from the top. Always in the top half.
pub const ALIGN: f64 = 0.20;

/// Quiet after the latest edit before heading-span sync may run again.
/// A pause between keys is still typing. The old 200ms window was not.
pub const TYPING_QUIET: Duration = Duration::from_millis(1500);

/// 1.0 px, same order as `progress` span epsilon.
pub const END_EPS: f64 = 1.0;

/// Fraction of the scrollbar used as a magnetic zone at each end.
pub const MAGNET_FRAC: f64 = 0.12;
/// Floor for that zone (px) so short documents still ease in.
pub const MAGNET_MIN: f64 = 24.0;
/// Cap (px) so long documents do not drag headings for a full screen.
pub const MAGNET_MAX: f64 = 120.0;
/// Zone cannot exceed this fraction of `max` (keeps top/bottom from overlapping).
pub const MAGNET_CAP: f64 = 0.25;

const MAX_LINE: u32 = 10_000_000;

/// Pair of heading lines and how far the align point sits between them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollAnchor {
    pub from: u32,
    pub to: u32,
    pub t: f64,
    /// Source scrollbar fraction (0–1). Heading apply uses this only to pin
    /// the destination to max when the source scrollbar is at the end
    /// (`p >= 1`). Start is a ratio-0 snap, not `p == 0` on a heading span.
    pub p: f64,
}

impl ScrollAnchor {
    #[must_use]
    pub fn ratio(t: f64) -> Self {
        let t = clamp_01(t);
        Self {
            from: 0,
            to: 0,
            t,
            p: t,
        }
    }

    #[must_use]
    pub fn heading(from: u32, to: u32, t: f64) -> Self {
        Self {
            from,
            to,
            t: clamp_01(t),
            p: -1.0,
        }
    }

    #[must_use]
    pub fn with_progress(mut self, p: f64) -> Self {
        self.p = if p.is_finite() && p >= 0.0 {
            clamp_01(p)
        } else {
            -1.0
        };
        self
    }

    #[must_use]
    pub const fn is_ratio(self) -> bool {
        self.from == 0 && self.to == 0
    }

    /// Last heading at or above the align point (`None` before the first title).
    #[must_use]
    pub fn current_heading(self) -> Option<u32> {
        if self.from != 0 {
            return Some(self.from);
        }
        if self.to != 0 && self.t >= 1.0 {
            return Some(self.to);
        }
        None
    }

    #[must_use]
    #[cfg(test)]
    pub fn encode(self) -> String {
        let t = clamp_01(self.t);
        if self.is_ratio() {
            format!("{t:.6}")
        } else {
            format!("h:{}:{}:{t:.6}:{:.6}", self.from, self.to, clamp_01(self.p))
        }
    }
}

impl Default for ScrollAnchor {
    fn default() -> Self {
        Self::ratio(0.0)
    }
}

/// Pane that last produced a user-facing heading span.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub enum ScrollDriver {
    #[default]
    Viewer,
    Editor,
}

/// Which pane should receive the last recorded span.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RestoreTarget {
    None,
    Viewer,
    Editor,
    Both,
}

/// Covering Split with Viewer on top still records Viewer; tucked Editor pulses are layout.
#[must_use]
pub fn records_viewer_scroll(covering_split: bool, covering_editor_front: bool) -> bool {
    !covering_split || !covering_editor_front
}

/// Covering Split records Editor only while the Editor is stacked in front.
#[must_use]
pub fn records_editor_scroll(covering_split: bool, covering_editor_front: bool) -> bool {
    !covering_split || covering_editor_front
}

/// Apply the last heading span to the pane that was hidden or covered.
#[must_use]
pub fn restore_peer(
    scroll_sync: bool,
    driver: ScrollDriver,
    showing_viewer: bool,
    showing_editor: bool,
) -> RestoreTarget {
    if !scroll_sync {
        return RestoreTarget::None;
    }
    match driver {
        ScrollDriver::Viewer if showing_editor => RestoreTarget::Editor,
        ScrollDriver::Editor if showing_viewer => RestoreTarget::Viewer,
        _ => RestoreTarget::None,
    }
}

/// Preview/Editor stack: keep the hidden peer on the recorded span (no snap on mode switch).
#[must_use]
pub fn follow_stacked_peer(scroll_sync: bool, live: bool, record: bool) -> bool {
    scroll_sync && !live && record
}

/// Closing Tools changes Viewer wrap width; re-place the stored span on both panes.
#[must_use]
pub fn restore_uncover(
    scroll_sync: bool,
    showing_viewer: bool,
    showing_editor: bool,
) -> RestoreTarget {
    if !scroll_sync {
        return RestoreTarget::None;
    }
    match (showing_viewer, showing_editor) {
        (true, true) => RestoreTarget::Both,
        (true, false) => RestoreTarget::Viewer,
        (false, true) => RestoreTarget::Editor,
        (false, false) => RestoreTarget::None,
    }
}

#[must_use]
pub fn clamp_01(value: f64) -> f64 {
    if !value.is_finite() {
        0.0
    } else {
        value.clamp(0.0, 1.0)
    }
}

/// True while both panes should follow the caret.
/// `None` means no edit. A user scroll resumes heading sync immediately.
#[must_use]
pub fn follow_caret_while_typing(
    elapsed_since_edit: Option<Duration>,
    user_scrolled: bool,
) -> bool {
    if user_scrolled {
        return false;
    }
    elapsed_since_edit.is_some_and(|elapsed| elapsed < TYPING_QUIET)
}

/// Caret span while typing. `end_snap` is the scrollbar magnet and does not
/// win. Progress stays unset so [`apply_scroll`] does not pull to the ends.
/// The last line still pins the end. Heading sync does not call this.
#[must_use]
pub fn typing_caret_anchor(
    end_snap: Option<ScrollAnchor>,
    caret_on_last_line: bool,
    caret_span: ScrollAnchor,
) -> ScrollAnchor {
    let _ = end_snap;
    if caret_on_last_line {
        return ScrollAnchor::ratio(1.0);
    }
    if caret_span.is_ratio() {
        return caret_span;
    }
    ScrollAnchor::heading(caret_span.from, caret_span.to, caret_span.t)
}

/// True when the caret is on the last line or at the document bottom.
#[must_use]
pub fn caret_snaps_bottom(caret_line: i32, line_count: i32, caret_y: f64, end_y: f64) -> bool {
    if line_count > 0 && caret_line + 1 >= line_count {
        return true;
    }
    caret_y.is_finite() && end_y.is_finite() && caret_y >= end_y - END_EPS
}

/// If the scrollbar is at the document start, ratio 0. Otherwise `None`.
#[must_use]
pub fn snap_top(value: f64, max: f64) -> Option<ScrollAnchor> {
    if max > END_EPS && value <= END_EPS {
        Some(ScrollAnchor::ratio(0.0))
    } else {
        None
    }
}

/// If the scrollbar is at the document end, ratio 1. Otherwise `None`.
#[must_use]
pub fn snap_bottom(value: f64, max: f64) -> Option<ScrollAnchor> {
    if max > END_EPS && value >= max - END_EPS {
        Some(ScrollAnchor::ratio(1.0))
    } else {
        None
    }
}

/// Magnetic zone width in destination pixels.
#[must_use]
pub fn magnet_zone(max: f64) -> f64 {
    if max <= END_EPS {
        return 0.0;
    }
    let zone = (max * MAGNET_FRAC).clamp(MAGNET_MIN, MAGNET_MAX);
    zone.min(max * MAGNET_CAP)
}

/// Hermite smoothstep, 0 at `t=0` and 1 at `t=1`.
#[must_use]
pub fn smoothstep(t: f64) -> f64 {
    let t = clamp_01(t);
    t * t * (3.0 - 2.0 * t)
}

/// Destination scrollTop. Near the ends, blend heading follow into 0 / `max`
/// (smoothstep) so Split reaches the top and bottom without a 1px jump.
#[must_use]
pub fn apply_scroll(heading_value: f64, max: f64, p: f64) -> f64 {
    let max = max.max(0.0);
    let heading_value = heading_value.clamp(0.0, max);
    if !p.is_finite() || p < 0.0 {
        return heading_value;
    }
    let p = clamp_01(p);
    let value = p * max;
    let zone = magnet_zone(max);
    if zone <= 0.0 {
        return if p >= 1.0 { max } else { heading_value };
    }
    if value <= zone {
        let weight = smoothstep(1.0 - value / zone);
        return lerp(heading_value, 0.0, weight);
    }
    if value >= max - zone {
        let weight = smoothstep((value - (max - zone)) / zone);
        return lerp(heading_value, max, weight);
    }
    heading_value
}

/// Locate the heading span that contains `y` (document coordinates).
#[must_use]
pub fn anchor_at(y: f64, points: &[(u32, f64)], start_y: f64, end_y: f64) -> ScrollAnchor {
    if points.is_empty() {
        return ScrollAnchor::ratio(progress(y, start_y, end_y));
    }
    let first = points[0];
    if y <= first.1 {
        return ScrollAnchor::heading(0, first.0, progress(y, start_y, first.1));
    }
    for pair in points.windows(2) {
        let left = pair[0];
        let right = pair[1];
        if y <= right.1 {
            return ScrollAnchor::heading(left.0, right.0, progress(y, left.1, right.1));
        }
    }
    let last = points[points.len() - 1];
    ScrollAnchor::heading(last.0, 0, progress(y, last.1, end_y))
}

/// Inverse of [`anchor_at`]. `None` if a named heading is missing from `points`.
#[must_use]
pub fn y_at(anchor: ScrollAnchor, points: &[(u32, f64)], start_y: f64, end_y: f64) -> Option<f64> {
    if anchor.is_ratio() {
        return Some(lerp(start_y, end_y, anchor.t));
    }
    let from_y = line_y(anchor.from, points, start_y)?;
    let to_y = line_y(anchor.to, points, end_y)?;
    Some(lerp(from_y, to_y, anchor.t))
}

fn line_y(line: u32, points: &[(u32, f64)], sentinel: f64) -> Option<f64> {
    if line == 0 {
        return Some(sentinel);
    }
    points
        .iter()
        .find(|(candidate, _)| *candidate == line)
        .map(|(_, y)| *y)
}

fn progress(y: f64, start: f64, end: f64) -> f64 {
    let span = end - start;
    if span.abs() <= 1.0 {
        0.0
    } else {
        clamp_01((y - start) / span)
    }
}

fn lerp(start: f64, end: f64, t: f64) -> f64 {
    start + clamp_01(t) * (end - start)
}

/// Parse test payloads: `h:<from>:<to>:<t>:<p>` or a finite 0–1 ratio.
#[must_use]
pub fn parse_scroll_message(raw: &str) -> Option<ScrollAnchor> {
    let raw = raw.trim();
    if let Some(rest) = raw.strip_prefix("h:") {
        return parse_heading_message(rest);
    }
    parse_ratio(raw).map(ScrollAnchor::ratio)
}

#[must_use]
pub fn parse_ratio(raw: &str) -> Option<f64> {
    let value: f64 = raw.trim().parse().ok()?;
    if !value.is_finite() {
        return None;
    }
    Some(clamp_01(value))
}

fn parse_heading_message(rest: &str) -> Option<ScrollAnchor> {
    let mut parts = rest.splitn(4, ':');
    let from = parse_line(parts.next()?)?;
    let to = parse_line(parts.next()?)?;
    let t = parse_ratio(parts.next()?)?;
    let p = match parts.next() {
        Some(raw) => parse_ratio(raw)?,
        None if from == 0 && to == 0 => t,
        None => -1.0,
    };
    if from == 0 && to == 0 {
        return Some(ScrollAnchor::ratio(t).with_progress(p));
    }
    Some(ScrollAnchor::heading(from, to, t).with_progress(p))
}

fn parse_line(raw: &str) -> Option<u32> {
    let line: u32 = raw.parse().ok()?;
    if line > MAX_LINE {
        return None;
    }
    Some(line)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PTS: &[(u32, f64)] = &[(10, 40.0), (20, 80.0)];

    #[test]
    fn t1_align_is_fixed_top_fifth() {
        const {
            assert!(ALIGN > 0.0);
            assert!(ALIGN <= 0.5);
            assert!(ALIGN == 0.20);
        }
    }

    #[test]
    fn t2_empty_points_is_ratio() {
        let a = anchor_at(50.0, &[], 0.0, 100.0);
        assert!(a.is_ratio());
        assert!((a.t - 0.5).abs() < 1e-9);
    }

    #[test]
    fn t3_heading_spans() {
        let before = anchor_at(20.0, PTS, 0.0, 120.0);
        assert_eq!(before.from, 0);
        assert_eq!(before.to, 10);
        assert!((before.t - 0.5).abs() < 1e-9);

        let on_first = anchor_at(40.0, PTS, 0.0, 120.0);
        assert_eq!(on_first.from, 0);
        assert_eq!(on_first.to, 10);
        assert!((on_first.t - 1.0).abs() < 1e-9);

        let between = anchor_at(50.0, PTS, 0.0, 120.0);
        assert_eq!(between.from, 10);
        assert_eq!(between.to, 20);
        assert!((between.t - 0.25).abs() < 1e-9);

        let after = anchor_at(100.0, PTS, 0.0, 120.0);
        assert_eq!(after.from, 20);
        assert_eq!(after.to, 0);
        assert!((after.t - 0.5).abs() < 1e-9);
    }

    #[test]
    fn t4_y_at_roundtrip() {
        for y in [0.0, 20.0, 40.0, 50.0, 80.0, 100.0, 120.0] {
            let a = anchor_at(y, PTS, 0.0, 120.0);
            let got = y_at(a, PTS, 0.0, 120.0).unwrap();
            assert!((got - y).abs() < 1e-9, "y={y} got={got} anchor={a:?}");
        }
    }

    #[test]
    fn t5_current_heading_from_span() {
        assert_eq!(ScrollAnchor::ratio(0.5).current_heading(), None);
        assert_eq!(ScrollAnchor::heading(0, 10, 0.5).current_heading(), None);
        assert_eq!(
            ScrollAnchor::heading(0, 10, 1.0).current_heading(),
            Some(10)
        );
        assert_eq!(
            ScrollAnchor::heading(10, 20, 0.25).current_heading(),
            Some(10)
        );
        assert_eq!(
            ScrollAnchor::heading(20, 0, 0.5).current_heading(),
            Some(20)
        );
        assert_eq!(anchor_at(20.0, PTS, 0.0, 120.0).current_heading(), None);
        assert_eq!(anchor_at(40.0, PTS, 0.0, 120.0).current_heading(), Some(10));
        assert_eq!(anchor_at(50.0, PTS, 0.0, 120.0).current_heading(), Some(10));
        assert_eq!(
            anchor_at(100.0, PTS, 0.0, 120.0).current_heading(),
            Some(20)
        );
    }

    #[test]
    fn t6_y_at_missing_heading() {
        let a = ScrollAnchor::heading(99, 100, 0.5);
        assert_eq!(y_at(a, PTS, 0.0, 120.0), None);
    }

    #[test]
    fn t7_parse_scroll_message() {
        assert_eq!(
            parse_scroll_message("h:10:20:0.25"),
            Some(ScrollAnchor::heading(10, 20, 0.25))
        );
        assert_eq!(
            parse_scroll_message(" h:0:12:0.5 "),
            Some(ScrollAnchor::heading(0, 12, 0.5))
        );
        assert_eq!(
            parse_scroll_message("h:10:20:0.25:0.800000"),
            Some(ScrollAnchor::heading(10, 20, 0.25).with_progress(0.8))
        );
        assert_eq!(parse_scroll_message("0.5"), Some(ScrollAnchor::ratio(0.5)));
        assert_eq!(
            parse_scroll_message("h:0:0:0.3"),
            Some(ScrollAnchor::ratio(0.3))
        );
        assert_eq!(parse_ratio("0"), Some(0.0));
        assert_eq!(parse_ratio("1"), Some(1.0));
        assert_eq!(parse_ratio("2"), Some(1.0));
        assert_eq!(parse_ratio("-1"), Some(0.0));
        assert_eq!(parse_ratio("NaN"), None);
        assert_eq!(parse_ratio("inf"), None);
        assert_eq!(parse_scroll_message("h:1:2:NaN"), None);
        assert_eq!(parse_scroll_message("h:1:2:"), None);
        assert_eq!(parse_scroll_message("h:1:2"), None);
        assert_eq!(parse_scroll_message("h:x:2:0.5"), None);
        assert_eq!(parse_scroll_message("h:1:2:0.5:extra"), None);
        assert_eq!(parse_scroll_message("h:10000001:2:0.5"), None);
        assert_eq!(parse_scroll_message("<h1>"), None);
    }

    #[test]
    fn t8_encode_roundtrip() {
        let a = ScrollAnchor::heading(10, 20, 0.25).with_progress(0.4);
        assert_eq!(parse_scroll_message(&a.encode()), Some(a));
        let r = ScrollAnchor::ratio(0.5);
        assert_eq!(parse_scroll_message(&r.encode()), Some(r));
    }

    #[test]
    fn t9_y_at_ignores_scrollbar_progress() {
        let a = ScrollAnchor::heading(10, 20, 0.25).with_progress(0.99);
        assert!((y_at(a, PTS, 0.0, 120.0).unwrap() - 50.0).abs() < 1e-9);
        let b = ScrollAnchor::heading(10, 20, 0.25);
        assert_eq!(y_at(a, PTS, 0.0, 120.0), y_at(b, PTS, 0.0, 120.0));
    }

    #[test]
    fn t10_snap_ends_within_one_px() {
        assert_eq!(snap_bottom(100.0, 100.0), Some(ScrollAnchor::ratio(1.0)));
        assert_eq!(snap_bottom(99.5, 100.0), Some(ScrollAnchor::ratio(1.0)));
        assert_eq!(snap_bottom(50.0, 100.0), None);
        assert_eq!(snap_bottom(0.0, 100.0), None);
        assert_eq!(snap_bottom(0.5, 200.0), None);
        assert_eq!(snap_bottom(0.0, 0.5), None);
        assert_eq!(snap_top(0.0, 100.0), Some(ScrollAnchor::ratio(0.0)));
        assert_eq!(snap_top(0.5, 100.0), Some(ScrollAnchor::ratio(0.0)));
        assert_eq!(snap_top(1.0, 100.0), Some(ScrollAnchor::ratio(0.0)));
        assert_eq!(snap_top(1.5, 100.0), None);
        assert_eq!(snap_top(50.0, 100.0), None);
        assert_eq!(snap_top(0.0, 0.5), None);
    }

    #[test]
    fn t11_apply_scroll_magnets_at_ends() {
        assert!((apply_scroll(50.0, 100.0, 1.0) - 100.0).abs() < 1e-9);
        assert!((apply_scroll(50.0, 100.0, 0.0) - 0.0).abs() < 1e-9);
        assert!((apply_scroll(50.0, 100.0, 0.5) - 50.0).abs() < 1e-9);
        assert!((apply_scroll(50.0, 100.0, -1.0) - 50.0).abs() < 1e-9);
        let near_end = apply_scroll(50.0, 100.0, 0.95);
        assert!(near_end > 50.0, "magnetic pull toward max, got {near_end}");
        assert!(near_end < 100.0);
        let near_top = apply_scroll(50.0, 100.0, 0.05);
        assert!(near_top < 50.0, "magnetic pull toward 0, got {near_top}");
        assert!(near_top > 0.0);
    }

    #[test]
    fn t12_magnet_zone_is_bounded() {
        assert_eq!(magnet_zone(0.5), 0.0);
        let mid = magnet_zone(1000.0);
        assert!(mid <= MAGNET_MAX);
        assert!(mid <= 1000.0 * MAGNET_CAP);
        let short = magnet_zone(80.0);
        assert!(short <= 80.0 * MAGNET_CAP);
    }

    #[test]
    fn t13_smoothstep_ends_and_mid() {
        assert!((smoothstep(0.0) - 0.0).abs() < 1e-12);
        assert!((smoothstep(1.0) - 1.0).abs() < 1e-12);
        assert!((smoothstep(0.5) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn t18_clamp_01_non_finite_and_range() {
        assert_eq!(clamp_01(f64::NAN), 0.0);
        assert_eq!(clamp_01(f64::INFINITY), 0.0);
        assert_eq!(clamp_01(f64::NEG_INFINITY), 0.0);
        assert_eq!(clamp_01(-0.5), 0.0);
        assert_eq!(clamp_01(1.5), 1.0);
        assert_eq!(clamp_01(0.25), 0.25);
    }

    #[test]
    fn user_scroll_resumes_heading_sync_while_the_quiet_is_open() {
        assert!(follow_caret_while_typing(
            Some(Duration::from_millis(0)),
            false
        ));
        assert!(!follow_caret_while_typing(
            Some(Duration::from_millis(0)),
            true
        ));
        assert!(!follow_caret_while_typing(
            Some(TYPING_QUIET - Duration::from_millis(1)),
            true
        ));
        assert!(!follow_caret_while_typing(Some(TYPING_QUIET), false));
        assert!(!follow_caret_while_typing(None, false));
    }

    #[test]
    fn typing_caret_span_beats_end_snap() {
        let caret = ScrollAnchor::heading(12, 40, 0.3).with_progress(0.02);
        let got = typing_caret_anchor(Some(ScrollAnchor::ratio(0.0)), false, caret);
        assert_eq!(got.from, 12, "top snap must not replace the typed line");
        assert_eq!(got.to, 40);
        assert!(got.p < 0.0, "typing must not arm the end magnet");
        let bottom = typing_caret_anchor(Some(ScrollAnchor::ratio(1.0)), false, caret);
        assert_eq!(
            bottom.from, 12,
            "bottom snap must not replace the typed line"
        );
        assert!(bottom.p < 0.0);
        let last = typing_caret_anchor(Some(ScrollAnchor::ratio(0.0)), true, caret);
        assert!(last.is_ratio());
        assert!((last.t - 1.0).abs() < 1e-9);
    }

    #[test]
    fn t19_caret_snaps_bottom() {
        assert!(caret_snaps_bottom(9, 10, 0.0, 100.0));
        assert!(caret_snaps_bottom(0, 1, 0.0, 10.0));
        assert!(!caret_snaps_bottom(8, 10, 50.0, 100.0));
        assert!(caret_snaps_bottom(5, 20, 99.5, 100.0));
        assert!(!caret_snaps_bottom(5, 20, 50.0, 100.0));
    }

    #[test]
    fn t20_s1_modules_have_no_webview() {
        const SYNC: &str = include_str!("scroll.rs");
        const GATE: &str = include_str!("../worktree/scroll_gate.rs");
        let engine = ["web", "kit"].concat();
        let eval_js = ["evaluate_", "javascript"].concat();
        let fence = ["fence", ".js"].concat();
        for body in [SYNC, GATE] {
            let lower = body.to_ascii_lowercase();
            assert!(!lower.contains(&engine), "forbidden engine token");
            assert!(!body.contains(&eval_js), "forbidden script eval");
            assert!(!body.contains(&fence), "forbidden fence script");
        }
    }

    #[test]
    fn heading_apply_offset_is_align_times_viewport() {
        let y = 80.0;
        let viewport = 200.0;
        let top = y - viewport * ALIGN;
        assert!((top - 40.0).abs() < 1e-9);
    }

    #[test]
    fn t21_covering_records_the_front_pane_only() {
        assert!(records_viewer_scroll(false, false));
        assert!(records_editor_scroll(false, false));
        assert!(records_viewer_scroll(true, false));
        assert!(!records_editor_scroll(true, false));
        assert!(!records_viewer_scroll(true, true));
        assert!(records_editor_scroll(true, true));
        assert!(records_viewer_scroll(false, true));
        assert!(records_editor_scroll(false, true));
    }

    #[test]
    fn t22_restore_peer_applies_to_the_other_visible_pane() {
        assert_eq!(
            restore_peer(false, ScrollDriver::Viewer, true, true),
            RestoreTarget::None
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Viewer, true, true),
            RestoreTarget::Editor
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Viewer, false, true),
            RestoreTarget::Editor
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Viewer, true, false),
            RestoreTarget::None
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Editor, true, true),
            RestoreTarget::Viewer
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Editor, true, false),
            RestoreTarget::Viewer
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Editor, false, true),
            RestoreTarget::None
        );
        assert_eq!(
            restore_peer(true, ScrollDriver::Viewer, false, false),
            RestoreTarget::None
        );
    }

    #[test]
    fn t23_restore_uncover_places_both_split_panes() {
        assert_eq!(restore_uncover(false, true, true), RestoreTarget::None);
        assert_eq!(restore_uncover(true, true, true), RestoreTarget::Both);
        assert_eq!(restore_uncover(true, true, false), RestoreTarget::Viewer);
        assert_eq!(restore_uncover(true, false, true), RestoreTarget::Editor);
        assert_eq!(restore_uncover(true, false, false), RestoreTarget::None);
    }

    #[test]
    fn t24_follow_stacked_peer_when_not_live() {
        assert!(follow_stacked_peer(true, false, true));
        assert!(!follow_stacked_peer(true, true, true));
        assert!(!follow_stacked_peer(false, false, true));
        assert!(!follow_stacked_peer(true, false, false));
    }
}

#[cfg(test)]
#[path = "scroll_tests.rs"]
mod scroll_place;
