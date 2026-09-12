//! Foreground-process busy detection for a Tools PTY.
//!
//! Same method as GNOME Terminal / Console: `TIOCGPGRP` on the PTY master.
//! Busy when the foreground process group is a live group other than the
//! spawned `$SHELL`. Idle prompt, `exit`, and background jobs (`&`) are not
//! busy. Read-only ioctl on the app-owned PTY; no `/proc` execution, no hooks.

use std::os::unix::io::{AsRawFd, RawFd};

/// Poll while any Tools shell PID is known (covers `sleep` with no output).
pub const TOOLS_BUSY_POLL_MS: u32 = 100;

/// Probe on the next main-loop idle after VTE contents-changed (prompt redraw).
pub const TOOLS_BUSY_CONTENT_MS: u32 = 0;

/// GNOME Terminal: foreground pgrp is busy when it is a positive id other
/// than the spawned shell (pid or that shell's process group).
#[must_use]
pub fn pty_foreground_is_busy(fg_pgrp: i32, shell_pid: i32) -> bool {
    pty_foreground_is_busy_with_shell_pgrp(fg_pgrp, shell_pid, None)
}

/// `shell_pgrp` is `getpgid(shell_pid)` when known. A dead fg group is idle.
#[must_use]
pub fn pty_foreground_is_busy_with_shell_pgrp(
    fg_pgrp: i32,
    shell_pid: i32,
    shell_pgrp: Option<i32>,
) -> bool {
    if fg_pgrp <= 0 || shell_pid <= 0 {
        return false;
    }
    if fg_pgrp == shell_pid || shell_pgrp == Some(fg_pgrp) {
        return false;
    }
    true
}

/// `ioctl(TIOCGPGRP)` on a PTY master. `None` on error or no foreground group.
#[must_use]
pub fn pty_foreground_pgrp(fd: RawFd) -> Option<i32> {
    let mut pgrp: libc::pid_t = 0;
    // SAFETY: `fd` is the app-owned PTY master. `TIOCGPGRP` writes one pid_t.
    let rc = unsafe { libc::ioctl(fd, libc::TIOCGPGRP, &mut pgrp) };
    if rc == 0 && pgrp > 0 {
        Some(pgrp)
    } else {
        None
    }
}

/// Whether process group `pgrp` still has members (`kill(-pgrp, 0)`).
#[must_use]
pub fn pgrp_is_alive(pgrp: i32) -> bool {
    if pgrp <= 0 {
        return false;
    }
    // SAFETY: signal 0 never delivers; it only tests whether the group exists.
    let rc = unsafe { libc::kill(-pgrp, 0) };
    if rc == 0 {
        return true;
    }
    std::io::Error::last_os_error().raw_os_error() == Some(libc::EPERM)
}

/// Process group for `pid`, if it still exists.
#[must_use]
pub fn process_group(pid: i32) -> Option<i32> {
    if pid <= 0 {
        return None;
    }
    // SAFETY: getpgid is a read of the kernel process table for `pid`.
    let pg = unsafe { libc::getpgid(pid) };
    (pg > 0).then_some(pg)
}

/// Busy when the PTY master has a live foreground group other than `$SHELL`.
#[must_use]
pub fn pty_fd_is_busy(fd: impl AsRawFd, shell_pid: i32) -> bool {
    let Some(fg) = pty_foreground_pgrp(fd.as_raw_fd()) else {
        return false;
    };
    if !pgrp_is_alive(fg) {
        return false;
    }
    pty_foreground_is_busy_with_shell_pgrp(fg, shell_pid, process_group(shell_pid))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_when_shell_is_foreground() {
        assert!(!pty_foreground_is_busy(100, 100));
    }

    #[test]
    fn busy_when_other_pgrp_owns_the_tty() {
        assert!(pty_foreground_is_busy(200, 100));
        assert!(pty_foreground_is_busy_with_shell_pgrp(200, 100, Some(100)));
    }

    #[test]
    fn idle_when_fg_matches_shell_process_group() {
        assert!(!pty_foreground_is_busy_with_shell_pgrp(200, 100, Some(200)));
    }

    #[test]
    fn idle_when_pgrp_or_shell_missing() {
        assert!(!pty_foreground_is_busy(-1, 100));
        assert!(!pty_foreground_is_busy(0, 100));
        assert!(!pty_foreground_is_busy(200, 0));
        assert!(!pty_foreground_is_busy(200, -1));
    }

    #[test]
    fn poll_is_slower_than_content_probe() {
        const { assert!(TOOLS_BUSY_POLL_MS >= 100) };
        const { assert!(TOOLS_BUSY_CONTENT_MS < TOOLS_BUSY_POLL_MS) };
    }
}
