//! Right tools pane: Temporary overlay vs Persistent dock, tabs, terminal spawn helpers.
//!
//! Nested `AdwOverlaySplitView` with `sidebar_position` End. VTE lives in `terminal.rs`.

use std::cmp::Ordering;
use std::path::{Path, PathBuf};

/// Overlay vs dock vs hidden. Click-away closes Temporary only.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsPaneMode {
    Hidden,
    Temporary,
    Persistent,
}

/// Fraction of the content region (file preview) the Tools pane covers.
pub const TOOLS_FRACTION: f64 = 0.5;
/// Builder stand-ins until allocation sets min=max to half the content width.
pub const TOOLS_MIN: f64 = 1.0;
pub const TOOLS_MAX: f64 = 8192.0;
/// Slide progress: After occupies the remaining half.
pub const TOOLS_SLIDE_HALF: f64 = 1.0;
/// Slide progress: pair is fully off (full-width overlay).
pub const TOOLS_SLIDE_FULL: f64 = 2.0;
/// Rest stops (closed / half / full). Mid-spring frames are not rest.
pub const TOOLS_SLIDE_REST_EPS: f64 = 0.001;

/// User scroll may record a heading span only at a Tools rest stop.
#[must_use]
pub fn tools_slide_at_rest(progress: f64) -> bool {
    if !progress.is_finite() {
        return true;
    }
    (progress - 0.0).abs() < TOOLS_SLIDE_REST_EPS
        || (progress - TOOLS_SLIDE_HALF).abs() < TOOLS_SLIDE_REST_EPS
        || (progress - TOOLS_SLIDE_FULL).abs() < TOOLS_SLIDE_REST_EPS
}

/// Mid-spring (not a rest stop). Sidebar max-width stays at the armed lock.
#[must_use]
pub fn tools_spring_skips_sidebar_resize(progress: f64) -> bool {
    progress.is_finite() && progress > TOOLS_SLIDE_REST_EPS && progress < TOOLS_SLIDE_HALF
}

/// Animated open is still on the closed rest (progress 0). Do not park or snap wide room yet.
#[must_use]
pub fn tools_opening_rest_defers_collapse(defer_open: bool, progress: f64) -> bool {
    defer_open && tools_slide_at_rest(progress) && progress < TOOLS_SLIDE_HALF
}

#[must_use]
pub fn tools_pane_show_sidebar(mode: ToolsPaneMode) -> bool {
    mode != ToolsPaneMode::Hidden
}

#[must_use]
pub fn tools_pane_collapsed(mode: ToolsPaneMode) -> bool {
    mode != ToolsPaneMode::Persistent
}

#[cfg(test)]
#[must_use]
pub fn tools_click_away_closes(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Temporary
}

#[must_use]
pub fn tools_shifts_layout(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Persistent
}

/// Overlay stays until the Tools toggle, last-tab close, or Esc on the pane
/// chrome. Esc in the terminal stays with the program running there.
/// No swipe/click-away.
#[must_use]
pub fn tools_enable_hide_gesture(_mode: ToolsPaneMode) -> bool {
    false
}

/// F4 hide keeps maximize width; Close Repository forgets it.
#[must_use]
pub fn tools_reset_expanded_on_hide(unload: bool) -> bool {
    unload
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

#[cfg(test)]
#[must_use]
pub fn tools_pin(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Temporary | ToolsPaneMode::Persistent => ToolsPaneMode::Persistent,
        ToolsPaneMode::Hidden => ToolsPaneMode::Hidden,
    }
}

#[cfg(test)]
#[must_use]
pub fn tools_unpin(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Persistent => ToolsPaneMode::Temporary,
        other => other,
    }
}

/// Tools toggle: Hidden opens as Temporary; any visible mode hides.
#[must_use]
pub fn tools_toggle(from: ToolsPaneMode) -> ToolsPaneMode {
    match from {
        ToolsPaneMode::Hidden => ToolsPaneMode::Temporary,
        ToolsPaneMode::Temporary | ToolsPaneMode::Persistent => ToolsPaneMode::Hidden,
    }
}

/// Gio accel for maximize / restore (`Ctrl+Shift+}`).
pub const TOOLS_MAXIMIZE_ACCEL: &str = "<Control><Shift>braceright";
/// US QWERTY sends Shift+] as `bracketright`; same physical keys as `}`.
pub const TOOLS_MAXIMIZE_ACCEL_US: &str = "<Control><Shift>bracketright";

/// Maximize shortcut is live when a repository is open (pane may be hidden).
#[must_use]
pub fn tools_toggle_expanded_enabled(repo_open: bool) -> bool {
    repo_open
}

/// Next maximize step for Ctrl+Shift+}. Hidden opens covering; shown toggles.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsMaximizeNext {
    OpenMaximized,
    SetExpanded(bool),
}

#[must_use]
pub fn tools_maximize_shortcut(pane_shown: bool, expanded: bool) -> ToolsMaximizeNext {
    if pane_shown {
        ToolsMaximizeNext::SetExpanded(!expanded)
    } else {
        ToolsMaximizeNext::OpenMaximized
    }
}

/// Selecting a file that paints preview restores the half-width overlay.
#[must_use]
pub fn tools_file_preview_restores_half(pane_shown: bool, expanded: bool) -> bool {
    pane_shown && expanded
}

/// Esc hides a Temporary overlay when focus is in the pane chrome.
/// The terminal does not use this path (`tools_terminal_key` yields Esc).
#[must_use]
pub fn tools_escape_hides(mode: ToolsPaneMode, in_tools: bool) -> bool {
    in_tools && mode == ToolsPaneMode::Temporary
}

/// Adwaita expands a lone tab across the bar and drops its pill (`.single-tab`).
/// Keep the tab sized to its title so one open tab still looks like a tab.
#[must_use]
pub fn tools_tab_bar_expand_tabs() -> bool {
    false
}

/// Focus is inside the Tools pane (VTE, tab bar, or the pane chrome).
#[must_use]
pub fn tools_input_owns_keys(css_name: &str, css_classes: &[&str]) -> bool {
    css_name == "vte-terminal"
        || css_classes
            .iter()
            .any(|class| *class == "tools-pane" || *class == "tools-pane-tabs")
}

/// Sidebar capture must not steal arrows/Enter from the Tools pane.
/// Esc still hides a Temporary overlay when the pane chrome is focused.
/// The VTE path yields before this runs (`tools_terminal_key`).
#[must_use]
pub fn tools_sidebar_keys_proceed(in_tools: bool, is_escape: bool, mode: ToolsPaneMode) -> bool {
    in_tools && !(is_escape && tools_escape_hides(mode, true))
}

/// The focused widget is the Tools VTE (not the tab bar or pane chrome).
#[must_use]
pub fn tools_terminal_owns_keys(css_name: &str, css_classes: &[&str]) -> bool {
    css_name == "vte-terminal" || css_classes.contains(&"tools-terminal")
}

/// What to do with a key while the Tools terminal is the working space.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsTerminalKey {
    /// Focus is not the terminal. Use the normal key path.
    Pass,
    /// Give this key to the program in the terminal.
    Yield,
}

/// While the terminal has the keyboard, every key goes to it.
/// Ctrl+] stays an application accelerator (`tools_capture_accel_table`) and
/// closes the pane. A click on the preview, the left pane, or the toolbar
/// moves focus there. Clicking the terminal gives it keys again.
/// This function does not consume the close chord.
#[must_use]
pub fn tools_terminal_key(terminal_focused: bool) -> ToolsTerminalKey {
    if terminal_focused {
        ToolsTerminalKey::Yield
    } else {
        ToolsTerminalKey::Pass
    }
}

const TOOLS_CAPTURE_NONE: &[&str] = &[];

/// One application accelerator, and the binding used while the terminal owns keys.
pub struct ToolsCaptureAccel {
    pub action: &'static str,
    pub normally: &'static [&'static str],
    /// Empty yields the chord to the terminal. `win.toggle-tools` keeps Ctrl+].
    pub while_terminal: &'static [&'static str],
}

/// Accelerators set once at startup. Editor, Versions, and Worklist copy
/// bindings are cleared by their own focus syncs, which already treat the
/// terminal as Tools focus.
#[must_use]
pub fn tools_capture_accel_table() -> &'static [ToolsCaptureAccel] {
    &[
        ToolsCaptureAccel {
            action: "win.tree-new-file",
            normally: &["<Control>n"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.tree-new-folder",
            normally: &["<Control><Shift>n"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.open-repository-list",
            normally: &["<Control>o"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.github-catalog",
            normally: &["<Control><Shift>o"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-files-tab",
            normally: &["<Control>1"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.filter-files",
            normally: &["<Control><Shift>f"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-github-tab",
            normally: &["<Control>2"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-history-tab",
            normally: &["<Control>3"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-github-account",
            normally: &["<Control><Shift>g"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.push",
            normally: &["<Control><Shift>p"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.github-refresh",
            normally: &["<Control>r", "F5"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.toggle-history",
            normally: &["F9", "<Control>bracketleft"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.toggle-tools",
            normally: &["F4", "<Control>bracketright"],
            while_terminal: &["<Control>bracketright"],
        },
        ToolsCaptureAccel {
            action: "win.toggle-tools-expanded",
            normally: &[TOOLS_MAXIMIZE_ACCEL, TOOLS_MAXIMIZE_ACCEL_US],
            while_terminal: &[TOOLS_MAXIMIZE_ACCEL, TOOLS_MAXIMIZE_ACCEL_US],
        },
        ToolsCaptureAccel {
            action: "win.new-tools-tab",
            normally: &["<Control><Shift>t"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.close-tools-tab",
            normally: &["<Control><Shift>w"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.cycle-tools-session",
            normally: &["<Control>equal"],
            while_terminal: &["<Control>equal"],
        },
        ToolsCaptureAccel {
            action: "win.md-view-preview",
            normally: &["<Control><Alt>1"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.md-view-split",
            normally: &["<Control><Alt>2"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.md-view-editor",
            normally: &["<Control><Alt>3"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.edited-files",
            normally: &["<Control>e"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.print-markdown",
            normally: &["<Control>p"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.preferences",
            normally: &["<Control>comma"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.toggle-fullscreen",
            normally: &["F11"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-primary-menu",
            normally: &["F10"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "win.show-help-overlay",
            normally: &["<Control>question"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "app.about",
            normally: &["F1"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
        ToolsCaptureAccel {
            action: "app.quit",
            normally: &["<Control>q"],
            while_terminal: TOOLS_CAPTURE_NONE,
        },
    ]
}

#[must_use]
pub fn tools_width_preset() -> (f64, f64, f64) {
    (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
}

/// Half the content-region width. Overlay uses max; dock clamps to min..=max,
/// so callers set min=max to this value.
/// Three document columns: two for a side-by-side document and one for Tools.
pub const TOOLS_WIDE_COLUMNS: i32 = 3;
/// Hysteresis band (px) below `TOOLS_WIDE_COLUMNS * clamp_px` before leaving the wide layout.
pub const TOOLS_WIDE_LEAVE_PX: i32 = 48;

#[must_use]
pub fn tools_half_width(content_width: i32) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    (f64::from(content_width) * TOOLS_FRACTION).round().max(1.0) as i32
}

/// Whether `content_px` fits three document columns (`clamp_px`), with a
/// [`TOOLS_WIDE_LEAVE_PX`] leave band so resizing on the boundary does not flip every pixel.
#[must_use]
pub fn tools_wide_room(content_px: i32, clamp_px: i32, currently_wide: bool) -> bool {
    if content_px <= 0 || clamp_px <= 0 {
        return false;
    }
    let enter = clamp_px.saturating_mul(TOOLS_WIDE_COLUMNS);
    if currently_wide {
        content_px >= enter.saturating_sub(TOOLS_WIDE_LEAVE_PX)
    } else {
        content_px >= enter
    }
}

/// Deployed Tools column width at rest (progress 1).
///
/// A wide room uses one document column (`clamp_px`). A wide compare or any
/// open Files document (`thirds`) shares the file area in thirds. A width
/// that is not a multiple of three leaves at most one pixel in the host.
/// A narrow room uses half of `content_width`, thirds or not.
///
/// `thirds` is a wide compare or a wide markdown Split ([`tools_shares_thirds`]).
#[must_use]
pub fn tools_deployed_width(content_width: i32, clamp_px: i32, wide: bool, thirds: bool) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    if wide && thirds {
        return (content_width / 3).max(1);
    }
    if wide && clamp_px > 0 {
        clamp_px.min(content_width).max(1)
    } else {
        tools_half_width(content_width)
    }
}

/// Wide compare and any Files page, including no file, share the file area in thirds.
/// History and GitHub stay on the document-column cap.
#[must_use]
pub fn tools_shares_thirds(pair: bool, markdown_split: bool) -> bool {
    pair || markdown_split
}

/// The right file is under the left one, so its Files row dims the selection.
/// A wide room keeps both files on screen, so neither row dims.
#[must_use]
pub fn tucked_file_row_dims(tools_open: bool, wide: bool) -> bool {
    tools_open && !wide
}

/// `true` when the file area is under three columns. A pair is never left at a
/// quarter width.
///
/// `wide` is [`tools_wide_room`] for this room. The leave band counts as wide.
/// A narrow Tools open tucks the right file. It does not park. A pair parked
/// by an older session comes back once the room is wide on the enter line, or
/// when Tools closes.
#[must_use]
pub fn tools_compare_collapses(wide: bool) -> bool {
    !wide
}

/// Whether Tools should auto-open on a wide window at rest.
#[must_use]
pub fn tools_should_auto_open(
    open_when_wide: bool,
    user_closed_latch: bool,
    mode: ToolsPaneMode,
    wide_room: bool,
    slide_progress: f64,
) -> bool {
    open_when_wide
        && !user_closed_latch
        && mode == ToolsPaneMode::Hidden
        && wide_room
        && tools_slide_at_rest(slide_progress)
}

/// Turning `open-tools-when-wide` from off to on clears the session latch.
#[must_use]
pub fn tools_wide_pref_clears_latch(was_on: bool, now_on: bool) -> bool {
    !was_on && now_on
}

/// Overlay width: deployed column at slide progress 1, full preview at progress 2.
#[must_use]
pub fn tools_overlay_lock_width(progress: f64, content_width: i32, deployed_width: i32) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    let base = deployed_width.clamp(1, content_width);
    if progress <= 1.0 {
        return base;
    }
    let t = (progress - 1.0).clamp(0.0, 1.0);
    let extra = f64::from(content_width.saturating_sub(base)) * t;
    (f64::from(base) + extra).round() as i32
}

/// Close translates the rest-width overlay off-screen. Shrinking width reflows
/// VTE and then stalls on the pane's child min-width (a pause around half).
#[must_use]
pub fn tools_overlay_closes_by_translate() -> bool {
    true
}

/// Overlay pixel lock follows progress only while Temporary is showing.
#[must_use]
pub fn tools_overlay_width_follows_progress(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Temporary
}

/// Whether cover progress is the full-preview overlay (not half).
#[must_use]
pub fn tools_cover_is_full(cover_progress: f64) -> bool {
    cover_progress + 0.001 >= TOOLS_SLIDE_FULL
}

/// Overlay min stays small so the window can shrink. Rest locks max to the
/// deployed column; full uses TOOLS_MAX so collapsed Adwaita clamps to the split
/// width and tracks live resize. Docked keeps a wide clamp + fraction 0.5.
#[must_use]
pub fn tools_sidebar_extent(
    mode: ToolsPaneMode,
    content_width: i32,
    deployed_width: i32,
    cover_progress: f64,
) -> (f64, f64, f64) {
    match mode {
        ToolsPaneMode::Persistent => (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION),
        ToolsPaneMode::Temporary => {
            let max = if tools_cover_is_full(cover_progress) {
                TOOLS_MAX
            } else {
                f64::from(tools_overlay_lock_width(
                    cover_progress,
                    content_width,
                    deployed_width,
                ))
            };
            (TOOLS_MIN, max, TOOLS_FRACTION)
        }
        ToolsPaneMode::Hidden => tools_width_preset(),
    }
}

/// Skip redundant min/max writes. Full overlay and dock ignore pixel width
/// (max is TOOLS_MAX). Temporary overlay follows the deployed lock width.
#[must_use]
pub fn tools_extent_sig(
    mode: ToolsPaneMode,
    content_width: i32,
    deployed_width: i32,
    cover_progress: f64,
) -> u64 {
    let tag = match mode {
        ToolsPaneMode::Hidden => 0_u64,
        ToolsPaneMode::Temporary => {
            if tools_cover_is_full(cover_progress) {
                3
            } else {
                1
            }
        }
        ToolsPaneMode::Persistent => 2,
    };
    let width = if mode == ToolsPaneMode::Persistent || tools_cover_is_full(cover_progress) {
        0
    } else {
        tools_overlay_lock_width(cover_progress, content_width, deployed_width).max(0) as u64
    };
    (tag << 32) | width
}

/// Docked pane fills the remaining preview with After only.
/// Overlay keeps both columns and translates them instead.
#[must_use]
pub fn tools_preview_after_only(mode: ToolsPaneMode) -> bool {
    mode == ToolsPaneMode::Persistent
}

/// How Tools overlay motion applies to a content_host page.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsContentKind {
    PreviewDiff,
    Editor,
    GitHub,
    Wizard,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsContentSlide {
    Translate,
    Inset,
}

#[must_use]
pub fn tools_content_slide(kind: ToolsContentKind) -> ToolsContentSlide {
    match kind {
        ToolsContentKind::PreviewDiff => ToolsContentSlide::Translate,
        ToolsContentKind::Editor | ToolsContentKind::GitHub | ToolsContentKind::Wizard => {
            ToolsContentSlide::Inset
        }
    }
}

/// Live layout every spring frame so the file view tracks the overlay.
#[must_use]
pub fn tools_content_slide_live(kind: ToolsContentKind) -> bool {
    matches!(
        kind,
        ToolsContentKind::PreviewDiff
            | ToolsContentKind::Editor
            | ToolsContentKind::GitHub
            | ToolsContentKind::Wizard
    )
}

/// The Tools spring changes the column width. Wrap stays on so lines reflow
/// with that width instead of waiting until the pane stops.
#[must_use]
pub fn tools_slide_holds_editor_wrap() -> bool {
    false
}

/// Cover (half ↔ full) uses the same spring as open/close.
#[must_use]
pub fn tools_cover_animates() -> bool {
    true
}

/// Overlay open/close uses the same spring as AdwOverlaySplitView
/// (`adw_spring_params_new (1, 0.5, 500)`).
pub const TOOLS_SLIDE_DAMPING_RATIO: f64 = 1.0;
pub const TOOLS_SLIDE_MASS: f64 = 0.5;
pub const TOOLS_SLIDE_STIFFNESS: f64 = 500.0;

#[must_use]
pub fn tools_preview_slide_to(mode: ToolsPaneMode, expanded: bool) -> f64 {
    match mode {
        ToolsPaneMode::Temporary => {
            if expanded {
                TOOLS_SLIDE_FULL
            } else {
                TOOLS_SLIDE_HALF
            }
        }
        ToolsPaneMode::Hidden | ToolsPaneMode::Persistent => 0.0,
    }
}

/// Overlay open and close animate the pair; pin/unpin and dock hide snap.
#[must_use]
pub fn tools_preview_slide_animates(from: ToolsPaneMode, to: ToolsPaneMode) -> bool {
    matches!(
        (from, to),
        (ToolsPaneMode::Hidden, ToolsPaneMode::Temporary)
            | (ToolsPaneMode::Temporary, ToolsPaneMode::Hidden)
    )
}

fn tools_slide_px(progress: f64, content_width: i32, deployed_width: i32) -> f64 {
    let progress = progress.clamp(0.0, TOOLS_SLIDE_FULL);
    let full = f64::from(content_width.max(1));
    let base = f64::from(deployed_width.clamp(1, content_width.max(1)));
    if progress <= 1.0 {
        progress * base
    } else {
        base + (progress - 1.0) * (full - base)
    }
}

/// Horizontal offset for the Before|After pair (LTR: negative is left).
#[must_use]
pub fn tools_preview_slide_x(progress: f64, content_width: i32, deployed_width: i32) -> f64 {
    let px = tools_slide_px(progress, content_width, deployed_width);
    if px == 0.0 {
        0.0
    } else {
        -px
    }
}

/// File header horizontal margins (`8` start plus `FILE_CHROME_END_PAD`).
/// A document column thinner than this cannot hold the header.
pub const FILE_HEADER_MARGIN_X: i32 = 16;

/// `true` when Maximize has left less room than the file header's margins.
#[must_use]
pub fn tools_column_below_header(remain_px: i32) -> bool {
    remain_px < FILE_HEADER_MARGIN_X
}

/// End inset so an empty StatusPage or wide document host fits the remaining overlay space.
/// Docked mode uses progress 0 (the split already shrinks the content).
#[must_use]
pub fn tools_empty_inset(progress: f64, content_width: i32, deployed_width: i32) -> i32 {
    if content_width <= 0 {
        return 0;
    }
    let inset = tools_slide_px(progress, content_width, deployed_width).round() as i32;
    inset.clamp(0, content_width)
}

#[must_use]
pub fn tools_preview_slide_settled(from: f64, to: f64) -> bool {
    (from - to).abs() < 0.001
}

#[must_use]
pub fn tools_slide_progress_is_rest(progress: f64) -> bool {
    tools_preview_slide_settled(progress, 0.0)
        || tools_preview_slide_settled(progress, TOOLS_SLIDE_HALF)
        || tools_preview_slide_settled(progress, TOOLS_SLIDE_FULL)
}

/// OverlaySplitView's click-away gizmo is a `widget` node with no child.
/// Content and sidebar bins use the same node name but have children.
#[must_use]
pub fn tools_overlay_is_click_shield(css_name: &str, has_child: bool) -> bool {
    css_name == "widget" && !has_child
}

/// Collapsed overlay still lets the file view take focus (not a modal).
#[must_use]
pub fn tools_overlay_keeps_content_input(mode: ToolsPaneMode) -> bool {
    tools_pane_show_sidebar(mode)
}

/// Content bin: `widget` with a child, not the overlay sidebar.
#[must_use]
pub fn tools_overlay_is_content_bin(css_name: &str, has_child: bool, classes: &[&str]) -> bool {
    css_name == "widget"
        && has_child
        && !classes
            .iter()
            .any(|class| *class == "background" || *class == "sidebar-pane")
}

/// Opening from Hidden with no pages must create the first tab.
#[must_use]
pub fn tools_open_creates_first_tab(count: u32) -> bool {
    count == 0
}

#[must_use]
pub fn tools_tab_count_after_new(count: u32) -> u32 {
    count.saturating_add(1)
}

#[must_use]
pub fn tools_tab_count_after_close(count: u32) -> u32 {
    count.saturating_sub(1)
}

/// Last remaining page closed → hide the pane (mode Hidden).
#[must_use]
pub fn tools_close_last_hides(remaining: u32) -> bool {
    remaining == 0
}

/// Close tab (Ctrl+Shift+W) is live when Tools is showing at least one tab.
#[must_use]
pub fn tools_close_tab_enabled(pane_shown: bool, n_pages: u32) -> bool {
    pane_shown && n_pages > 0
}

/// Confirm close when a foreground command is still using a live PTY.
/// Shell `exit` drops the pid first, so it does not confirm.
#[must_use]
pub fn tools_close_tab_needs_confirm(busy: bool, pty_live: bool) -> bool {
    busy && pty_live
}

#[must_use]
pub fn tools_close_busy_tab_heading() -> &'static str {
    "Close tab?"
}

/// No cmdline: basename-only notices elsewhere; this is a generic warning.
#[must_use]
pub fn tools_close_busy_tab_body() -> &'static str {
    "A command is still running in this terminal. Closing the tab will end it."
}

/// Monotonic serial so titles stay unique after a close (not `n_pages`).
#[must_use]
pub fn tools_next_tab_serial(last_serial: u32) -> u32 {
    last_serial.saturating_add(1)
}

#[must_use]
pub fn tools_tab_title(serial: u32) -> String {
    format!("Tab {serial}")
}

/// VTE `window-title` (OSC 0/2) when non-empty; otherwise the serial fallback.
#[must_use]
pub fn tools_tab_label(window_title: Option<&str>, fallback: &str) -> String {
    match window_title.map(str::trim) {
        Some(title) if !title.is_empty() => title.to_string(),
        _ => fallback.to_string(),
    }
}

/// Hidden TabPage keyword: serial plus worktree (`12:/home/me/repo`).
#[must_use]
pub fn tools_tab_id(serial: u32, repo: &Path) -> String {
    format!("{serial}:{}", repo.to_string_lossy())
}

#[must_use]
pub fn tools_tab_id_serial(id: &str) -> Option<u32> {
    id.split_once(':')?.0.parse().ok()
}

#[must_use]
pub fn tools_tab_id_repo(id: &str) -> Option<&Path> {
    let repo = id.split_once(':')?.1;
    if repo.is_empty() {
        None
    } else {
        Some(Path::new(repo))
    }
}

/// Prefer the last selected tab for this repo; otherwise the newest live tab.
#[must_use]
pub fn tools_tab_to_restore(last: Option<u32>, live: &[u32]) -> Option<u32> {
    if let Some(id) = last {
        if live.contains(&id) {
            return Some(id);
        }
    }
    live.last().copied()
}

/// Create a tab for `next` when leaving a repo that already had Tools sessions.
#[must_use]
pub fn tools_should_create_tab_on_repo_switch(
    previous: Option<&Path>,
    next: &Path,
    previous_has_tabs: bool,
    next_has_tabs: bool,
) -> bool {
    matches!(
        previous,
        Some(prev) if prev != next && previous_has_tabs && !next_has_tabs
    )
}

/// Reset the serial counter only when no visible or parked tabs remain.
#[must_use]
pub fn tools_reset_serial_on_last_close(visible_remaining: u32, parked: u32) -> bool {
    visible_remaining == 0 && parked == 0
}

/// Insert index for [`adw::TabView::transfer_page`]. Append is `dest_n_pages`.
/// Adwaita requires `0 <= position <= dest_n_pages` (`-1` is not append).
#[must_use]
pub fn tools_tab_transfer_append_at(dest_n_pages: u32) -> i32 {
    i32::try_from(dest_n_pages).unwrap_or(i32::MAX).max(0)
}

/// An idle `$SHELL` at the worktree prompt is not a session until the user types.
#[must_use]
pub fn tools_tab_is_session(user_input: bool) -> bool {
    user_input
}

/// Move `path` to the front of last-access order (Alt+Tab). No duplicates.
pub fn tools_session_touch(mru: &mut Vec<PathBuf>, path: &Path) {
    mru.retain(|item| item.as_path() != path);
    mru.insert(0, path.to_path_buf());
}

/// Lower MRU index is more recent. Unknown paths sort last, then by path.
#[must_use]
pub fn tools_session_mru_cmp(left: &Path, right: &Path, mru: &[PathBuf]) -> Ordering {
    let left_rank = mru.iter().position(|item| item.as_path() == left);
    let right_rank = mru.iter().position(|item| item.as_path() == right);
    match (left_rank, right_rank) {
        (Some(left_i), Some(right_i)) => left_i.cmp(&right_i),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => left.cmp(right),
    }
}

/// Completed (unviewed) sessions sort before idle ones; ties use path order.
#[cfg(test)]
#[must_use]
pub fn tools_session_repo_cmp(
    left: &Path,
    left_complete: bool,
    right: &Path,
    right_complete: bool,
) -> Ordering {
    match (left_complete, right_complete) {
        (true, false) => Ordering::Less,
        (false, true) => Ordering::Greater,
        _ => left.cmp(right),
    }
}

/// First unviewed-complete session that is not `current`, in `active` order.
#[must_use]
pub fn tools_preferred_complete_session<'a>(
    current: Option<&Path>,
    active: &'a [PathBuf],
    complete: &[PathBuf],
) -> Option<&'a Path> {
    active.iter().find_map(|path| {
        let is_complete = complete.iter().any(|done| done == path);
        if is_complete && current != Some(path.as_path()) {
            Some(path.as_path())
        } else {
            None
        }
    })
}

/// Next worktree with an active session. Unviewed-complete sessions win.
/// Otherwise wraps. None when there is nowhere to go.
#[must_use]
pub fn tools_next_session_repo<'a>(
    current: Option<&Path>,
    active: &'a [PathBuf],
    complete: &[PathBuf],
) -> Option<&'a Path> {
    if let Some(done) = tools_preferred_complete_session(current, active, complete) {
        return Some(done);
    }
    match active {
        [] => None,
        [only] => {
            if current == Some(only.as_path()) {
                None
            } else {
                Some(only.as_path())
            }
        }
        rest => {
            let next = current
                .and_then(|cur| rest.iter().position(|path| path.as_path() == cur))
                .map_or(0, |i| (i + 1) % rest.len());
            Some(rest[next].as_path())
        }
    }
}

/// How **Switch session** (Ctrl+=) should act.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ToolsSessionActivate {
    /// Jump to an unviewed-complete session (even when a dropdown exists).
    Switch,
    /// Open the session list (more than two sessions, none unviewed-complete).
    Dropdown,
    /// Cycle to the next session (one or two sessions).
    Cycle,
    /// Nowhere to go.
    None,
}

/// Pick the Switch session action. Completed tasks outrank the dropdown.
#[must_use]
pub fn tools_session_activate(
    current: Option<&Path>,
    active: &[PathBuf],
    complete: &[PathBuf],
) -> ToolsSessionActivate {
    if tools_next_session_repo(current, active, complete).is_none() {
        return ToolsSessionActivate::None;
    }
    if tools_preferred_complete_session(current, active, complete).is_some() {
        ToolsSessionActivate::Switch
    } else if tools_session_shows_dropdown(active.len() as u32) {
        ToolsSessionActivate::Dropdown
    } else {
        ToolsSessionActivate::Cycle
    }
}

/// A dropdown picker is used when more than two worktrees have sessions.
#[must_use]
pub fn tools_session_shows_dropdown(active_count: u32) -> bool {
    active_count > 2
}

/// First Ctrl+= highlight: the session after `current`, wrapping.
#[must_use]
pub fn tools_session_hold_start(current_index: Option<usize>, count: usize) -> usize {
    match (count, current_index) {
        (0, _) => 0,
        (_, Some(index)) => (index + 1) % count,
        (_, None) => 0,
    }
}

/// Later Ctrl+= while Ctrl is held: next row, wrapping.
#[must_use]
pub fn tools_session_hold_advance(selected: usize, count: usize) -> usize {
    if count == 0 {
        0
    } else {
        (selected + 1) % count
    }
}

/// Ctrl release confirms the hold-to-cycle picker (left or right Control).
#[must_use]
pub fn tools_session_hold_is_ctrl(name: &str) -> bool {
    name == "Control_L" || name == "Control_R"
}

/// Further presses of `=` while Ctrl is held (GDK key names).
#[must_use]
pub fn tools_session_hold_is_equal(name: &str) -> bool {
    name == "equal" || name == "KP_Equal"
}

const DEFAULT_SHELL: &str = "/bin/bash";

/// Worktree path used as the terminal cwd. None when no repository is open.
#[must_use]
pub fn terminal_cwd(repo: Option<&Path>) -> Option<PathBuf> {
    repo.map(Path::to_path_buf)
}

/// `$SHELL` when non-empty, else `/bin/bash`.
#[must_use]
pub fn terminal_shell(shell_env: Option<&str>) -> PathBuf {
    match shell_env {
        Some(shell) if !shell.is_empty() => PathBuf::from(shell),
        _ => PathBuf::from(DEFAULT_SHELL),
    }
}

/// Spawn a PTY only when a worktree cwd is present.
#[must_use]
pub fn terminal_should_spawn(cwd: Option<&Path>) -> bool {
    cwd.is_some()
}

/// Close Repository destroys remaining PTYs.
#[must_use]
pub fn tools_live_pty_after_unload(_count: u32) -> u32 {
    0
}

#[cfg(test)]
#[path = "pane_tests.rs"]
mod tests;
