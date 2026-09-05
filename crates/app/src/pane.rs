//! Right tools pane: Temporary overlay vs Persistent dock.
//!
//! Nested `AdwOverlaySplitView` with `sidebar_position` End. No VTE here (S3).

/// Overlay vs dock vs hidden. Click-away closes Temporary only.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsPaneMode {
    Hidden,
    Temporary,
    Persistent,
}

/// Overlay uses max width; docked uses fraction clamped to min..=max.
/// Equal min and max keep pin/unpin from resizing the pane.
pub const TOOLS_MIN: f64 = 360.0;
pub const TOOLS_MAX: f64 = 360.0;
pub const TOOLS_FRACTION: f64 = 0.32;

#[must_use]
pub fn tools_pane_show_sidebar(mode: ToolsPaneMode) -> bool {
    mode != ToolsPaneMode::Hidden
}

#[must_use]
pub fn tools_pane_collapsed(mode: ToolsPaneMode) -> bool {
    mode != ToolsPaneMode::Persistent
}

#[must_use]
pub fn tools_click_away_closes(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Temporary
}

#[must_use]
pub fn tools_shifts_layout(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Persistent
}

#[must_use]
pub fn tools_enable_hide_gesture(mode: ToolsPaneMode) -> bool {
    tools_click_away_closes(mode)
}

/// While the pane is visible, pin the OverlaySplitView sidebar so toggling
/// `collapsed` does not hide and re-show it (which replays the slide).
#[must_use]
pub fn tools_split_pin_sidebar(mode: ToolsPaneMode) -> bool {
    tools_pane_show_sidebar(mode)
}

#[must_use]
pub fn tools_open(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Hidden => ToolsPaneMode::Temporary,
        other => other,
    }
}

#[must_use]
pub fn tools_hide(_from: ToolsPaneMode) -> ToolsPaneMode {
    ToolsPaneMode::Hidden
}

#[must_use]
pub fn tools_pin(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Temporary | ToolsPaneMode::Persistent => ToolsPaneMode::Persistent,
        ToolsPaneMode::Hidden => ToolsPaneMode::Hidden,
    }
}

#[must_use]
pub fn tools_unpin(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Persistent => ToolsPaneMode::Temporary,
        other => other,
    }
}

/// F4: Hidden opens as Temporary; any visible mode hides.
#[must_use]
pub fn tools_toggle(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Hidden => ToolsPaneMode::Temporary,
        ToolsPaneMode::Temporary | ToolsPaneMode::Persistent => ToolsPaneMode::Hidden,
    }
}

#[must_use]
pub fn tools_escape_hides(mode: ToolsPaneMode, in_tools: bool) -> bool {
    in_tools && mode == ToolsPaneMode::Temporary
}

#[must_use]
pub fn tools_width_preset() -> (f64, f64, f64) {
    (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tools_pane_show_sidebar_hidden_is_false() {
        assert!(!tools_pane_show_sidebar(ToolsPaneMode::Hidden));
        assert!(tools_pane_show_sidebar(ToolsPaneMode::Temporary));
        assert!(tools_pane_show_sidebar(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_pane_collapsed_except_persistent() {
        assert!(tools_pane_collapsed(ToolsPaneMode::Hidden));
        assert!(tools_pane_collapsed(ToolsPaneMode::Temporary));
        assert!(!tools_pane_collapsed(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_click_away_closes_only_temporary() {
        assert!(!tools_click_away_closes(ToolsPaneMode::Hidden));
        assert!(tools_click_away_closes(ToolsPaneMode::Temporary));
        assert!(!tools_click_away_closes(ToolsPaneMode::Persistent));
        assert!(tools_enable_hide_gesture(ToolsPaneMode::Temporary));
        assert!(!tools_enable_hide_gesture(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_shifts_layout_only_persistent() {
        assert!(!tools_shifts_layout(ToolsPaneMode::Hidden));
        assert!(!tools_shifts_layout(ToolsPaneMode::Temporary));
        assert!(tools_shifts_layout(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_open_pin_unpin_cycle() {
        assert_eq!(tools_open(ToolsPaneMode::Hidden), ToolsPaneMode::Temporary);
        assert_eq!(
            tools_pin(ToolsPaneMode::Temporary),
            ToolsPaneMode::Persistent
        );
        assert_eq!(
            tools_unpin(ToolsPaneMode::Persistent),
            ToolsPaneMode::Temporary
        );
        assert_eq!(
            tools_open(ToolsPaneMode::Persistent),
            ToolsPaneMode::Persistent
        );
        assert_eq!(tools_pin(ToolsPaneMode::Hidden), ToolsPaneMode::Hidden);
    }

    #[test]
    fn tools_hide_clears_visible_modes() {
        assert_eq!(tools_hide(ToolsPaneMode::Temporary), ToolsPaneMode::Hidden);
        assert_eq!(tools_hide(ToolsPaneMode::Persistent), ToolsPaneMode::Hidden);
        assert_eq!(tools_hide(ToolsPaneMode::Hidden), ToolsPaneMode::Hidden);
        assert_eq!(
            tools_toggle(ToolsPaneMode::Hidden),
            ToolsPaneMode::Temporary
        );
        assert_eq!(
            tools_toggle(ToolsPaneMode::Temporary),
            ToolsPaneMode::Hidden
        );
        assert_eq!(
            tools_toggle(ToolsPaneMode::Persistent),
            ToolsPaneMode::Hidden
        );
    }

    #[test]
    fn tools_width_preset_locks_overlay_and_dock() {
        assert_eq!(tools_width_preset(), (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION));
        assert_eq!(TOOLS_MIN, TOOLS_MAX);
        assert_eq!(TOOLS_MIN, 360.0);
        assert_eq!(TOOLS_FRACTION, 0.32);
    }

    #[test]
    fn tools_split_pin_sidebar_while_visible() {
        assert!(!tools_split_pin_sidebar(ToolsPaneMode::Hidden));
        assert!(tools_split_pin_sidebar(ToolsPaneMode::Temporary));
        assert!(tools_split_pin_sidebar(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_escape_hides_only_temporary_when_focused() {
        assert!(tools_escape_hides(ToolsPaneMode::Temporary, true));
        assert!(!tools_escape_hides(ToolsPaneMode::Temporary, false));
        assert!(!tools_escape_hides(ToolsPaneMode::Persistent, true));
        assert!(!tools_escape_hides(ToolsPaneMode::Hidden, true));
    }
}
