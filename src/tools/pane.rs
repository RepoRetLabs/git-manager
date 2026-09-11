//! Right tools pane: Temporary overlay vs Persistent dock, tabs, terminal spawn helpers.
//!
//! Nested `AdwOverlaySplitView` with `sidebar_position` End. VTE lives in `terminal.rs`.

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

/// Overlay stays until the Tools toggle, last-tab close, or Esc in the pane. No swipe/click-away.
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

#[must_use]
pub fn tools_escape_hides(mode: ToolsPaneMode, in_tools: bool) -> bool {
    in_tools && mode == ToolsPaneMode::Temporary
}

/// Focus is inside the Tools pane (VTE, tab bar, or the pane chrome).
#[must_use]
pub fn tools_input_owns_keys(css_name: &str, css_classes: &[&str]) -> bool {
    css_name == "vte-terminal"
        || css_classes
            .iter()
            .any(|class| *class == "tools-pane" || *class == "tools-pane-tabs")
}

/// Sidebar capture must not steal arrows/Enter from the Tools terminal.
/// Esc still hides a Temporary overlay.
#[must_use]
pub fn tools_sidebar_keys_proceed(in_tools: bool, is_escape: bool, mode: ToolsPaneMode) -> bool {
    in_tools && !(is_escape && tools_escape_hides(mode, true))
}

#[must_use]
pub fn tools_width_preset() -> (f64, f64, f64) {
    (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
}

/// Half the content-region width. Overlay uses max; dock clamps to min..=max,
/// so callers set min=max to this value.
#[must_use]
pub fn tools_half_width(content_width: i32) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    (f64::from(content_width) * TOOLS_FRACTION).round().max(1.0) as i32
}

/// Overlay width: half at slide progress 1, full preview at progress 2.
#[must_use]
pub fn tools_overlay_lock_width(progress: f64, content_width: i32) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    let half = tools_half_width(content_width);
    if progress <= 1.0 {
        return half;
    }
    let t = (progress - 1.0).clamp(0.0, 1.0);
    let extra = f64::from(content_width.saturating_sub(half)) * t;
    (f64::from(half) + extra).round() as i32
}

/// Whether cover progress is the full-preview overlay (not half).
#[must_use]
pub fn tools_cover_is_full(cover_progress: f64) -> bool {
    cover_progress + 0.001 >= TOOLS_SLIDE_FULL
}

/// Overlay min stays small so the window can shrink. Half locks max to half
/// the split; full uses TOOLS_MAX so collapsed Adwaita clamps to the split
/// width and tracks live resize. Docked keeps a wide clamp + fraction 0.5.
#[must_use]
pub fn tools_sidebar_extent(
    mode: ToolsPaneMode,
    content_width: i32,
    cover_progress: f64,
) -> (f64, f64, f64) {
    match mode {
        ToolsPaneMode::Persistent => (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION),
        ToolsPaneMode::Temporary => {
            let max = if tools_cover_is_full(cover_progress) {
                TOOLS_MAX
            } else {
                f64::from(tools_overlay_lock_width(cover_progress, content_width))
            };
            (TOOLS_MIN, max, TOOLS_FRACTION)
        }
        ToolsPaneMode::Hidden => tools_width_preset(),
    }
}

/// Skip redundant min/max writes. Full overlay and dock ignore pixel width
/// (max is TOOLS_MAX). Half overlay follows live half-width.
#[must_use]
pub fn tools_extent_sig(mode: ToolsPaneMode, content_width: i32, cover_progress: f64) -> u64 {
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
        tools_overlay_lock_width(cover_progress, content_width).max(0) as u64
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

/// SourceView wrap is frozen while the editor clip insets with the spring.
#[must_use]
pub fn tools_slide_holds_editor_wrap() -> bool {
    true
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

/// Horizontal offset for the Before|After pair (LTR: negative is left).
#[must_use]
pub fn tools_preview_slide_x(progress: f64, content_width: i32) -> f64 {
    -progress.clamp(0.0, TOOLS_SLIDE_FULL) * f64::from(tools_half_width(content_width))
}

/// End inset so an empty StatusPage recenters in the remaining overlay space.
/// Docked mode uses progress 0 (the split already shrinks the content).
#[must_use]
pub fn tools_empty_inset(progress: f64, content_width: i32) -> i32 {
    let inset = (progress.clamp(0.0, TOOLS_SLIDE_FULL) * f64::from(tools_half_width(content_width)))
        .round() as i32;
    inset.min(content_width.max(0)).max(0)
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

/// Next worktree with an active session. Wraps. None when there is nowhere to go.
#[must_use]
pub fn tools_next_session_repo<'a>(
    current: Option<&Path>,
    active: &'a [PathBuf],
) -> Option<&'a Path> {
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

/// A dropdown picker is used when more than two worktrees have sessions.
#[must_use]
pub fn tools_session_shows_dropdown(active_count: u32) -> bool {
    active_count > 2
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
        assert!(!tools_enable_hide_gesture(ToolsPaneMode::Temporary));
        assert!(!tools_enable_hide_gesture(ToolsPaneMode::Persistent));
        assert!(!tools_enable_hide_gesture(ToolsPaneMode::Hidden));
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
    fn tools_reset_expanded_only_on_unload() {
        assert!(!tools_reset_expanded_on_hide(false));
        assert!(tools_reset_expanded_on_hide(true));
    }

    #[test]
    fn tools_half_width_is_half_content() {
        assert_eq!(TOOLS_FRACTION, 0.5);
        assert_eq!(tools_half_width(1000), 500);
        assert_eq!(tools_half_width(999), 500);
        assert_eq!(tools_half_width(1), 1);
        assert_eq!(tools_half_width(0), 1);
        assert_eq!(tools_width_preset().2, 0.5);
    }

    #[test]
    fn tools_sidebar_extent_overlay_locks_half_dock_uses_fraction() {
        assert_eq!(
            tools_sidebar_extent(ToolsPaneMode::Temporary, 1000, 1.0),
            (TOOLS_MIN, 500.0, 0.5)
        );
        assert_eq!(
            tools_sidebar_extent(ToolsPaneMode::Temporary, 800, 1.0),
            (TOOLS_MIN, 400.0, 0.5)
        );
        assert_eq!(
            tools_sidebar_extent(ToolsPaneMode::Temporary, 1000, 2.0),
            (TOOLS_MIN, TOOLS_MAX, 0.5)
        );
        assert!(tools_cover_is_full(2.0));
        assert!(!tools_cover_is_full(1.0));
        assert_eq!(
            tools_extent_sig(ToolsPaneMode::Temporary, 800, 2.0),
            tools_extent_sig(ToolsPaneMode::Temporary, 1000, 2.0)
        );
        assert_eq!(
            tools_sidebar_extent(ToolsPaneMode::Persistent, 1000, 1.0),
            (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
        );
        assert_eq!(
            tools_sidebar_extent(ToolsPaneMode::Persistent, 800, 1.0),
            (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
        );
        assert_eq!(
            tools_extent_sig(ToolsPaneMode::Persistent, 800, 1.0),
            tools_extent_sig(ToolsPaneMode::Persistent, 1000, 1.0)
        );
        assert_ne!(
            tools_extent_sig(ToolsPaneMode::Temporary, 800, 1.0),
            tools_extent_sig(ToolsPaneMode::Temporary, 1000, 1.0)
        );
        assert_ne!(
            tools_extent_sig(ToolsPaneMode::Temporary, 1000, 1.0),
            tools_extent_sig(ToolsPaneMode::Temporary, 1000, 2.0)
        );
    }

    #[test]
    fn tools_overlay_lock_width_grows_from_half_to_full() {
        assert_eq!(tools_overlay_lock_width(0.0, 1000), 500);
        assert_eq!(tools_overlay_lock_width(1.0, 1000), 500);
        assert_eq!(tools_overlay_lock_width(1.5, 1000), 750);
        assert_eq!(tools_overlay_lock_width(2.0, 1000), 1000);
        assert_eq!(tools_overlay_lock_width(2.0, 0), 1);
    }

    #[test]
    fn tools_preview_after_only_while_docked() {
        assert!(!tools_preview_after_only(ToolsPaneMode::Hidden));
        assert!(!tools_preview_after_only(ToolsPaneMode::Temporary));
        assert!(tools_preview_after_only(ToolsPaneMode::Persistent));
    }

    #[test]
    fn tools_preview_slide_overlay_not_dock() {
        assert_eq!(tools_preview_slide_to(ToolsPaneMode::Hidden, false), 0.0);
        assert_eq!(tools_preview_slide_to(ToolsPaneMode::Temporary, false), 1.0);
        assert_eq!(tools_preview_slide_to(ToolsPaneMode::Temporary, true), 2.0);
        assert_eq!(tools_preview_slide_to(ToolsPaneMode::Persistent, true), 0.0);
        assert!(tools_preview_slide_animates(
            ToolsPaneMode::Hidden,
            ToolsPaneMode::Temporary
        ));
        assert!(tools_preview_slide_animates(
            ToolsPaneMode::Temporary,
            ToolsPaneMode::Hidden
        ));
        assert!(!tools_preview_slide_animates(
            ToolsPaneMode::Temporary,
            ToolsPaneMode::Persistent
        ));
        assert!(!tools_preview_slide_animates(
            ToolsPaneMode::Persistent,
            ToolsPaneMode::Temporary
        ));
        assert!(!tools_preview_slide_animates(
            ToolsPaneMode::Persistent,
            ToolsPaneMode::Hidden
        ));
        assert_eq!(TOOLS_SLIDE_DAMPING_RATIO, 1.0);
        assert_eq!(TOOLS_SLIDE_MASS, 0.5);
        assert_eq!(TOOLS_SLIDE_STIFFNESS, 500.0);
    }

    #[test]
    fn tools_preview_slide_x_pushes_after_left() {
        assert_eq!(tools_preview_slide_x(0.0, 1000), 0.0);
        assert_eq!(tools_preview_slide_x(1.0, 1000), -500.0);
        assert_eq!(tools_preview_slide_x(0.5, 1000), -250.0);
        assert_eq!(tools_preview_slide_x(2.0, 1000), -1000.0);
        assert!(tools_preview_slide_settled(1.0, 1.0));
        assert!(!tools_preview_slide_settled(0.0, 1.0));
    }

    #[test]
    fn t14_tools_content_slide_editor_github_wizard_inset() {
        assert_eq!(
            tools_content_slide(ToolsContentKind::Editor),
            ToolsContentSlide::Inset
        );
        assert_eq!(
            tools_content_slide(ToolsContentKind::GitHub),
            ToolsContentSlide::Inset
        );
        assert_eq!(
            tools_content_slide(ToolsContentKind::Wizard),
            ToolsContentSlide::Inset
        );
    }

    #[test]
    fn t15_tools_content_slide_preview_diff_translate() {
        assert_eq!(
            tools_content_slide(ToolsContentKind::PreviewDiff),
            ToolsContentSlide::Translate
        );
    }

    #[test]
    fn t16_apply_tools_pane_mode_slides_extra_content() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("add_content_slide"));
        assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
        assert!(WINDOW.contains("wrap_preview_idle(&conflicts.editor_stack"));
        assert!(WINDOW.contains("wrap_preview_idle(&github_home.content"));
        let start = WINDOW
            .find("fn apply_preview_slide")
            .expect("apply_preview_slide");
        let rest = &WINDOW[start..];
        let end = rest
            .find("fn add_content_slide")
            .unwrap_or(rest.len().min(800));
        let body = &rest[..end];
        assert!(body.contains("extra_slides"));
    }

    #[test]
    fn t1_play_preview_slide_uses_tools_split_clock() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("set_slide_clock(tools_split.clone().upcast())"));
        let start = WINDOW
            .find("fn play_preview_slide")
            .expect("play_preview_slide");
        let rest = &WINDOW[start..];
        let end = rest.find("fn refresh_open_button").unwrap_or(900);
        let body = &rest[..end];
        assert!(body.contains("slide_clock_widget"));
        assert!(!body.contains("self.stack.is_mapped()"));
    }

    #[test]
    fn t2_tools_content_slide_live_all_pages() {
        assert!(tools_content_slide_live(ToolsContentKind::Editor));
        assert!(tools_content_slide_live(ToolsContentKind::GitHub));
        assert!(tools_content_slide_live(ToolsContentKind::Wizard));
        assert!(tools_content_slide_live(ToolsContentKind::PreviewDiff));
        assert!(tools_slide_holds_editor_wrap());
        assert!(tools_slide_progress_is_rest(0.0));
        assert!(tools_slide_progress_is_rest(1.0));
        assert!(tools_slide_progress_is_rest(2.0));
        assert!(!tools_slide_progress_is_rest(0.5));
        assert!(!tools_slide_progress_is_rest(1.5));
    }

    #[test]
    fn t3_editor_github_wizard_clips_live_inset() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(!WINDOW.contains("inset_at_rest"));
        assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
        let editor = WINDOW.find("let editor_slide").expect("editor_slide");
        let chunk = &WINDOW[editor..editor + 120];
        assert!(chunk.contains("PreviewSlideLayout::inset()"));
        let wizard = WINDOW.find("let wizard_slide").expect("wizard_slide");
        assert!(WINDOW[wizard..wizard + 80].contains("PreviewSlideLayout::inset()"));
        let github = WINDOW.find("let github_slide").expect("github_slide");
        assert!(WINDOW[github..github + 80].contains("PreviewSlideLayout::inset()"));
        assert!(WINDOW.contains("freeze_wrap_for_slide"));
        assert!(WINDOW.contains("hold_slide_wrap(true)"));
        assert!(WINDOW.contains("let empty_slide = PreviewSlideLayout::inset();"));
        assert!(WINDOW.contains("let binary_slide = PreviewSlideLayout::inset();"));
    }

    #[test]
    fn t4_apply_tools_expanded_plays_cover_spring() {
        assert!(tools_cover_animates());
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn apply_tools_expanded")
            .expect("apply_tools_expanded");
        let rest = &WINDOW[start..];
        let end = rest.find("fn sync_tools_full_button").unwrap_or(700);
        let body = &rest[..end];
        assert!(body.contains("tools_cover_animates"));
        assert!(body.contains("play_preview_slide"));
    }

    #[test]
    fn t5_tools_overlay_keeps_content_input_while_shown() {
        assert!(!tools_overlay_keeps_content_input(ToolsPaneMode::Hidden));
        assert!(tools_overlay_keeps_content_input(ToolsPaneMode::Temporary));
        assert!(tools_overlay_keeps_content_input(ToolsPaneMode::Persistent));
    }

    #[test]
    fn t6_tools_overlay_is_content_bin() {
        assert!(tools_overlay_is_content_bin("widget", true, &[]));
        assert!(!tools_overlay_is_content_bin("widget", false, &[]));
        assert!(!tools_overlay_is_content_bin(
            "widget",
            true,
            &["background"]
        ));
        assert!(!tools_overlay_is_content_bin(
            "widget",
            true,
            &["sidebar-pane"]
        ));
        assert!(!tools_overlay_is_content_bin("dimming", true, &[]));
    }

    #[test]
    fn t7_apply_tools_pane_mode_restores_content_input() {
        const WINDOW: &str = include_str!("../app/window.rs");
        let start = WINDOW
            .find("fn apply_tools_pane_mode")
            .expect("apply_tools_pane_mode");
        let rest = &WINDOW[start..];
        let end = rest.find("fn sync_tools_pane_width").unwrap_or(1200);
        let body = &rest[..end];
        assert!(body.contains("tools_split_enable_content"));
        assert!(WINDOW.contains("widget.set_can_focus(true)"));
    }

    #[test]
    fn t8_click_shield_still_untargetable() {
        assert!(tools_overlay_is_click_shield("widget", false));
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("fn tools_split_passthrough_preview"));
        let start = WINDOW
            .find("fn tools_split_enable_content")
            .expect("tools_split_enable_content");
        let rest = &WINDOW[start..];
        let end = rest.find("fn apply_tools_expanded").unwrap_or(600);
        let body = &rest[..end];
        assert!(body.contains("tools_split_passthrough_preview"));
        assert!(body.contains("set_can_focus(true)"));
    }

    #[test]
    fn t9_tools_split_css_hides_overlay_shadow() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("overlay-split-view.tools-split > shadow"));
        assert!(WINDOW.contains("overlay-split-view.tools-split > border"));
        assert!(WINDOW.contains("overlay-split-view.tools-split > outline"));
        assert!(WINDOW.contains("overlay-split-view.tools-split > widget.background"));
    }

    #[test]
    fn t10_tools_split_dimming_stays_transparent() {
        const WINDOW: &str = include_str!("../app/window.rs");
        assert!(WINDOW.contains("overlay-split-view.tools-split > dimming"));
        assert!(WINDOW.contains("background-color: transparent"));
    }

    #[test]
    fn tools_empty_inset_recenters_in_remaining_half() {
        assert_eq!(tools_empty_inset(0.0, 1000), 0);
        assert_eq!(tools_empty_inset(1.0, 1000), 500);
        assert_eq!(tools_empty_inset(0.5, 1000), 250);
        assert_eq!(tools_empty_inset(2.0, 1000), 1000);
        assert_eq!(tools_empty_inset(1.0, 0), 0);
    }

    #[test]
    fn tools_overlay_click_shield_is_empty_widget_node() {
        assert!(tools_overlay_is_click_shield("widget", false));
        assert!(!tools_overlay_is_click_shield("widget", true));
        assert!(!tools_overlay_is_click_shield("dimming", false));
        assert!(!tools_overlay_is_click_shield("shadow", false));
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

    #[test]
    fn tools_input_owns_keys_terminal_and_pane() {
        assert!(tools_input_owns_keys("vte-terminal", &[]));
        assert!(tools_input_owns_keys("widget", &["tools-pane"]));
        assert!(tools_input_owns_keys("centerbox", &["tools-pane-tabs"]));
        assert!(!tools_input_owns_keys("listbox", &["history-list"]));
        assert!(!tools_input_owns_keys("textview", &["changes-composer"]));
    }

    #[test]
    fn tools_sidebar_keys_yield_to_terminal_except_escape_hide() {
        assert!(tools_sidebar_keys_proceed(
            true,
            false,
            ToolsPaneMode::Temporary
        ));
        assert!(!tools_sidebar_keys_proceed(
            true,
            true,
            ToolsPaneMode::Temporary
        ));
        assert!(tools_sidebar_keys_proceed(
            true,
            true,
            ToolsPaneMode::Persistent
        ));
        assert!(!tools_sidebar_keys_proceed(
            false,
            false,
            ToolsPaneMode::Temporary
        ));
    }

    /// T9: New tab increases count by 1.
    #[test]
    fn t9_tools_tab_count_after_new_increments() {
        assert!(tools_open_creates_first_tab(0));
        assert!(!tools_open_creates_first_tab(1));
        assert_eq!(tools_tab_count_after_new(0), 1);
        assert_eq!(tools_tab_count_after_new(3), 4);
    }

    /// T10: Close last tab → count 0 and mode Hidden.
    #[test]
    fn t10_tools_close_last_hides() {
        let remaining = tools_tab_count_after_close(1);
        assert_eq!(remaining, 0);
        assert!(tools_close_last_hides(remaining));
        assert_eq!(tools_hide(ToolsPaneMode::Temporary), ToolsPaneMode::Hidden);
        assert_eq!(tools_hide(ToolsPaneMode::Persistent), ToolsPaneMode::Hidden);
    }

    /// Shell `exit` (VTE child-exited) uses the same close-tab rules as the tab X.
    #[test]
    fn tools_shell_exit_closes_tab_last_hides_pane() {
        assert!(tools_close_last_hides(tools_tab_count_after_close(1)));
        assert!(!tools_close_last_hides(tools_tab_count_after_close(2)));
    }

    /// T11: Close non-last tab decrements and does not force Hidden.
    #[test]
    fn t11_tools_close_non_last_does_not_hide() {
        let remaining = tools_tab_count_after_close(2);
        assert_eq!(remaining, 1);
        assert!(!tools_close_last_hides(remaining));
        assert!(!tools_close_last_hides(2));
    }

    /// T12: Titles are non-empty and unique; next serial after a close does not collide.
    #[test]
    fn t12_tools_tab_titles_nonempty_and_unique() {
        let first = tools_tab_title(1);
        let second = tools_tab_title(2);
        assert!(!first.is_empty());
        assert!(!second.is_empty());
        assert_ne!(first, second);
        let after_close = tools_tab_title(tools_next_tab_serial(2));
        assert_ne!(first, after_close);
        assert_ne!(second, after_close);
        assert_eq!(tools_next_tab_serial(0), 1);
    }

    #[test]
    fn tools_tab_label_prefers_terminal_window_title() {
        assert_eq!(tools_tab_label(Some("vim"), "Tab 1"), "vim");
        assert_eq!(tools_tab_label(Some("  htop  "), "Tab 1"), "htop");
        assert_eq!(tools_tab_label(Some(""), "Tab 1"), "Tab 1");
        assert_eq!(tools_tab_label(Some("   "), "Tab 2"), "Tab 2");
        assert_eq!(tools_tab_label(None, "Tab 3"), "Tab 3");
    }

    #[test]
    fn tools_tab_id_round_trips_serial_and_repo() {
        let id = tools_tab_id(3, Path::new("/home/me/repo"));
        assert_eq!(id, "3:/home/me/repo");
        assert_eq!(tools_tab_id_serial(&id), Some(3));
        assert_eq!(tools_tab_id_repo(&id), Some(Path::new("/home/me/repo")));
        assert_eq!(tools_tab_id_serial("x:/tmp"), None);
        assert_eq!(tools_tab_id_repo("4:"), None);
    }

    #[test]
    fn tools_tab_to_restore_prefers_last_then_newest() {
        assert_eq!(tools_tab_to_restore(Some(2), &[1, 2, 3]), Some(2));
        assert_eq!(tools_tab_to_restore(Some(9), &[1, 2, 3]), Some(3));
        assert_eq!(tools_tab_to_restore(None, &[1, 2]), Some(2));
        assert_eq!(tools_tab_to_restore(Some(1), &[]), None);
    }

    #[test]
    fn tools_should_create_tab_when_leaving_a_repo_that_had_sessions() {
        let a = Path::new("/a");
        let b = Path::new("/b");
        assert!(tools_should_create_tab_on_repo_switch(
            Some(a),
            b,
            true,
            false
        ));
        assert!(!tools_should_create_tab_on_repo_switch(
            Some(a),
            b,
            false,
            false
        ));
        assert!(!tools_should_create_tab_on_repo_switch(
            Some(a),
            b,
            true,
            true
        ));
        assert!(!tools_should_create_tab_on_repo_switch(
            Some(a),
            a,
            true,
            false
        ));
        assert!(!tools_should_create_tab_on_repo_switch(
            None, b, false, false
        ));
    }

    #[test]
    fn tools_reset_serial_only_when_nothing_is_parked() {
        assert!(tools_reset_serial_on_last_close(0, 0));
        assert!(!tools_reset_serial_on_last_close(0, 2));
        assert!(!tools_reset_serial_on_last_close(1, 0));
    }

    #[test]
    fn tools_tab_transfer_append_is_never_negative() {
        assert_eq!(tools_tab_transfer_append_at(0), 0);
        assert_eq!(tools_tab_transfer_append_at(1), 1);
        assert_eq!(tools_tab_transfer_append_at(4), 4);
        assert!(tools_tab_transfer_append_at(0) >= 0);
    }

    #[test]
    fn tools_tab_is_session_only_after_user_input() {
        assert!(!tools_tab_is_session(false));
        assert!(tools_tab_is_session(true));
    }

    #[test]
    fn tools_next_session_repo_cycles_and_skips_when_alone() {
        let a = PathBuf::from("/a");
        let b = PathBuf::from("/b");
        let c = PathBuf::from("/c");
        assert_eq!(tools_next_session_repo(Some(&a), &[]), None);
        let only_a = [a.clone()];
        assert_eq!(tools_next_session_repo(Some(&a), &only_a), None);
        let only_b = [b.clone()];
        assert_eq!(
            tools_next_session_repo(Some(&a), &only_b),
            Some(b.as_path())
        );
        assert_eq!(tools_next_session_repo(None, &only_a), Some(a.as_path()));
        let two = [a.clone(), b.clone()];
        assert_eq!(tools_next_session_repo(Some(&a), &two), Some(b.as_path()));
        assert_eq!(tools_next_session_repo(Some(&b), &two), Some(a.as_path()));
        let three = [a.clone(), b.clone(), c.clone()];
        assert_eq!(tools_next_session_repo(Some(&b), &three), Some(c.as_path()));
        assert_eq!(tools_next_session_repo(Some(&c), &three), Some(a.as_path()));
    }

    #[test]
    fn tools_session_shows_dropdown_after_two_sessions() {
        assert!(!tools_session_shows_dropdown(0));
        assert!(!tools_session_shows_dropdown(1));
        assert!(!tools_session_shows_dropdown(2));
        assert!(tools_session_shows_dropdown(3));
        assert!(tools_session_shows_dropdown(8));
    }

    /// T13: cwd None → None; Some(p) → Some(p).
    #[test]
    fn t13_terminal_cwd_tracks_worktree() {
        assert_eq!(terminal_cwd(None), None);
        let worktree = PathBuf::from("/tmp/worktree");
        assert_eq!(terminal_cwd(Some(&worktree)), Some(worktree));
    }

    /// T14: Some("/bin/zsh") → zsh; None or "" → /bin/bash.
    #[test]
    fn t14_terminal_shell_uses_env_or_bash() {
        assert_eq!(terminal_shell(Some("/bin/zsh")), PathBuf::from("/bin/zsh"));
        assert_eq!(terminal_shell(None), PathBuf::from("/bin/bash"));
        assert_eq!(terminal_shell(Some("")), PathBuf::from("/bin/bash"));
    }

    /// T15: spawn only when cwd is Some.
    #[test]
    fn t15_terminal_should_spawn_only_with_cwd() {
        assert!(!terminal_should_spawn(None));
        assert!(terminal_should_spawn(Some(Path::new("/tmp/worktree"))));
    }

    /// T16: unload repository implies no live PTY.
    #[test]
    fn t16_tools_live_pty_after_unload_is_zero() {
        assert_eq!(tools_live_pty_after_unload(0), 0);
        assert_eq!(tools_live_pty_after_unload(4), 0);
    }
}
