//! Foreground-process busy detection for a Tools PTY.
//!
//! Same method as GNOME Terminal / Console: `TIOCGPGRP` on the PTY master.
//! Busy when the foreground process group is a live group other than the
//! spawned `$SHELL`. Idle prompt, `exit`, and background jobs (`&`) are not
//! busy. Read-only ioctl on the app-owned PTY; no `/proc` execution, no hooks.

use std::os::unix::io::{AsRawFd, RawFd};

/// Poll while any Tools shell PID is known (covers `sleep` with no output).
pub const TOOLS_BUSY_POLL_MS: u32 = 250;

/// Extra probe after VTE contents-changed (snappier than the poll alone).
pub const TOOLS_BUSY_CONTENT_MS: u32 = 50;

/// GNOME Terminal: foreground pgrp is busy when it is a positive id other
/// than the spawned shell.
#[must_use]
pub fn pty_foreground_is_busy(fg_pgrp: i32, shell_pid: i32) -> bool {
    fg_pgrp > 0 && shell_pid > 0 && fg_pgrp != shell_pid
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

/// Busy when the PTY master has a foreground group other than `shell_pid`.
#[must_use]
pub fn pty_fd_is_busy(fd: impl AsRawFd, shell_pid: i32) -> bool {
    pty_foreground_pgrp(fd.as_raw_fd()).is_some_and(|fg| pty_foreground_is_busy(fg, shell_pid))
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
        const { assert!(TOOLS_BUSY_CONTENT_MS > 0) };
        const { assert!(TOOLS_BUSY_CONTENT_MS < TOOLS_BUSY_POLL_MS) };
    }
}
