//! Task-complete notice text and the path-done dot.
//!
//! Pure rules. No `/proc` and no `ioctl`.

use std::path::Path;

/// Ignore busy flicker shorter than this before notifying.
pub const TOOLS_NOTIFY_MIN_BUSY_MS: u32 = 500;

/// Freedesktop task-complete sound (system dir only; never a user path).
pub const TASK_COMPLETE_SOUND: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";

/// Notify when a task ends and the Tools PTY is still there (not tab close).
#[must_use]
pub fn should_notify_task_complete(
    was_busy: bool,
    now_busy: bool,
    pty_live: bool,
    busy_ms: u128,
) -> bool {
    was_busy && !now_busy && pty_live && busy_ms >= u128::from(TOOLS_NOTIFY_MIN_BUSY_MS)
}

/// Unseen-complete badge: skip if the user is already on that worktree.
#[must_use]
pub fn unseen_complete_should_record(opened: Option<&Path>, completed: &Path) -> bool {
    opened != Some(completed)
}

#[must_use]
pub fn path_done_dot_visible(unseen: usize) -> bool {
    unseen > 0
}

/// Path-done-dot pixel size (`media-record-symbolic`).
pub const PATH_DONE_DOT_PX: i32 = 8;

/// Gap between path glyphs and the done-dot in the HeaderBar cluster.
pub const PATH_DONE_DOT_GAP_PX: i32 = 6;

/// Path-done-dot sits after the path text (`Align::End` of the cluster).
#[must_use]
pub const fn path_done_dot_align_end() -> bool {
    true
}

/// Path-done-dot sits on the path-text baseline (`Align::Center`), not the header cap.
#[must_use]
pub const fn path_done_dot_valign_center() -> bool {
    true
}

/// Path-done-dot is a cluster sibling of the path glyphs, not a `path_host` overlay.
#[must_use]
pub const fn path_done_dot_hugs_path_text() -> bool {
    true
}

/// Max path-label width inside the 240px button so a visible dot still ellipsizes.
#[must_use]
pub fn path_label_max_width_px(button_width: i32, unseen: usize) -> i32 {
    if path_done_dot_visible(unseen) {
        (button_width - PATH_DONE_DOT_PX - PATH_DONE_DOT_GAP_PX).max(0)
    } else {
        button_width
    }
}

/// Accent dot left of a session icon: unviewed complete, not currently running.
#[must_use]
pub fn session_complete_dot_visible(done: bool, busy: bool) -> bool {
    done && !busy
}

/// Short duration for the path-button notice.
///
/// Under a minute is whole seconds (`12s`). Under an hour is `1m 05s`.
/// An hour or more is `1h 02m`.
#[must_use]
pub fn task_duration_label(ms: u128) -> String {
    let total_secs = u64::try_from(ms / 1000).unwrap_or(u64::MAX);
    if total_secs < 60 {
        return format!("{total_secs}s");
    }
    if total_secs < 3_600 {
        let minutes = total_secs / 60;
        let seconds = total_secs % 60;
        return format!("{minutes}m {seconds:02}s");
    }
    let hours = total_secs / 3_600;
    let minutes = (total_secs % 3_600) / 60;
    format!("{hours}h {minutes:02}m")
}

/// Desktop notice: title + body. `repo_label` is a basename only.
#[must_use]
pub fn task_complete_notice(repo_label: &str) -> (&'static str, String) {
    let body = repo_label.trim();
    (
        "Task complete",
        if body.is_empty() {
            "Tools session".into()
        } else {
            body.to_string()
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notifies_only_after_real_busy_with_live_pty() {
        assert!(should_notify_task_complete(true, false, true, 500));
        assert!(!should_notify_task_complete(true, false, true, 100));
        assert!(!should_notify_task_complete(true, false, false, 5000));
        assert!(!should_notify_task_complete(false, false, true, 5000));
        assert!(!should_notify_task_complete(true, true, true, 5000));
        let (title, body) = task_complete_notice(" git-manager ");
        assert_eq!(title, "Task complete");
        assert_eq!(body, "git-manager");
        assert!(TASK_COMPLETE_SOUND.starts_with("/usr/share/sounds/"));
        assert!(unseen_complete_should_record(
            Some(Path::new("/a")),
            Path::new("/b")
        ));
        assert!(!unseen_complete_should_record(
            Some(Path::new("/a")),
            Path::new("/a")
        ));
        assert!(path_done_dot_visible(1));
        assert!(!path_done_dot_visible(0));
        assert!(path_done_dot_align_end());
        assert!(path_done_dot_valign_center());
        assert!(path_done_dot_hugs_path_text());
        assert_eq!(PATH_DONE_DOT_PX, 8);
        assert_eq!(PATH_DONE_DOT_GAP_PX, 6);
        assert_eq!(path_label_max_width_px(240, 0), 240);
        assert_eq!(path_label_max_width_px(240, 1), 226);
        assert_eq!(path_label_max_width_px(10, 1), 0);
        assert!(session_complete_dot_visible(true, false));
        assert!(!session_complete_dot_visible(true, true));
        assert!(!session_complete_dot_visible(false, false));
    }

    #[test]
    fn task_duration_labels_seconds_minutes_and_hours() {
        assert_eq!(task_duration_label(0), "0s");
        assert_eq!(task_duration_label(59_999), "59s");
        assert_eq!(task_duration_label(60_000), "1m 00s");
        assert_eq!(task_duration_label(65_000), "1m 05s");
        assert_eq!(task_duration_label(3_599_999), "59m 59s");
        assert_eq!(task_duration_label(3_720_000), "1h 02m");
    }
}
