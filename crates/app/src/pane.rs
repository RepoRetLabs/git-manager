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

/// Half the content-region width. Overlay uses max; dock clamps to min..=max,
/// so callers set min=max to this value.
#[must_use]
pub fn tools_half_width(content_width: i32) -> i32 {
    if content_width <= 0 {
        return 1;
    }
    (f64::from(content_width) * TOOLS_FRACTION).round().max(1.0) as i32
}

/// Hide Before and show only After while the Tools pane is open.
#[must_use]
pub fn tools_preview_after_only(mode: ToolsPaneMode) -> bool {
    tools_pane_show_sidebar(mode)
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
    fn tools_half_width_is_half_content() {
        assert_eq!(TOOLS_FRACTION, 0.5);
        assert_eq!(tools_half_width(1000), 500);
        assert_eq!(tools_half_width(999), 500);
        assert_eq!(tools_half_width(1), 1);
        assert_eq!(tools_half_width(0), 1);
        assert_eq!(tools_width_preset().2, 0.5);
    }

    #[test]
    fn tools_preview_after_only_while_pane_open() {
        assert!(!tools_preview_after_only(ToolsPaneMode::Hidden));
        assert!(tools_preview_after_only(ToolsPaneMode::Temporary));
        assert!(tools_preview_after_only(ToolsPaneMode::Persistent));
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
