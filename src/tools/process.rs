//! Foreground-process busy detection for a Tools PTY.
//!
//! Primary: read `/proc/<shell>/stat` `tpgid` vs `pgrp` (the kernel's view of
//! which process group owns the shell's tty). Idle when they match, when
//! `tpgid` is ≤ 0, or when the shell is a zombie. That is the reliable
//! "command finished, prompt is back" signal.
//!
//! Fallback: `TIOCGPGRP` on the PTY master vs the shell pid/pgrp, same as
//! GNOME Terminal. A dead fg group is idle. Read-only `/proc` and ioctl; no
//! `/proc` execution, no hooks.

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

/// Kernel tty fields from `/proc/<pid>/stat` (after the `comm` field).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ProcTty {
    pub state: char,
    pub pgrp: i32,
    pub tpgid: i32,
}

/// Parse `/proc/<pid>/stat`. `comm` may contain spaces and `)`; split after
/// the last `)`.
#[must_use]
pub fn parse_proc_stat(body: &str) -> Option<ProcTty> {
    let rest = body.rsplit_once(')')?.1;
    let mut fields = rest.split_whitespace();
    let state = fields.next()?.chars().next()?;
    let _ppid = fields.next()?;
    let pgrp: i32 = fields.next()?.parse().ok()?;
    let _session = fields.next()?;
    let _tty_nr = fields.next()?;
    let tpgid: i32 = fields.next()?.parse().ok()?;
    Some(ProcTty { state, pgrp, tpgid })
}

/// Busy when the tty's foreground group is a live group other than the shell.
#[must_use]
pub fn proc_tty_is_busy(stat: ProcTty) -> bool {
    if stat.state == 'Z' || stat.state == 'X' {
        return false;
    }
    stat.tpgid > 0 && stat.tpgid != stat.pgrp
}

/// Read `/proc/<pid>/stat`. `None` if the process is gone or unreadable.
#[must_use]
pub fn read_proc_stat(pid: i32) -> Option<ProcTty> {
    if pid <= 0 {
        return None;
    }
    let body = std::fs::read_to_string(format!("/proc/{pid}/stat")).ok()?;
    parse_proc_stat(&body)
}

/// Busy when the shell's tty foreground group is not the shell itself.
///
/// `/proc/<shell>/stat` is preferred. Ioctl is only a fallback when that
/// file cannot be read.
#[must_use]
pub fn pty_fd_is_busy(fd: impl AsRawFd, shell_pid: i32) -> bool {
    if let Some(stat) = read_proc_stat(shell_pid) {
        return proc_tty_is_busy(stat);
    }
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

    #[test]
    fn parse_proc_stat_idle_when_tpgid_matches_pgrp() {
        let body = "10 (bash) S 1 10 10 34817 10 0 0 0 0 0 0 0 0 20 0 1 0";
        let stat = parse_proc_stat(body).expect("idle stat");
        assert_eq!(stat.state, 'S');
        assert_eq!(stat.pgrp, 10);
        assert_eq!(stat.tpgid, 10);
        assert!(!proc_tty_is_busy(stat));
    }

    #[test]
    fn parse_proc_stat_busy_when_tpgid_is_another_group() {
        let body = "10 (bash) S 1 10 10 34817 99 0 0 0 0 0 0 0 0 20 0 1 0";
        let stat = parse_proc_stat(body).expect("busy stat");
        assert_eq!(stat.tpgid, 99);
        assert!(proc_tty_is_busy(stat));
    }

    #[test]
    fn parse_proc_stat_idle_when_no_tty_or_zombie() {
        let no_tty = "10 (bash) S 1 10 10 0 -1 0 0";
        assert!(!proc_tty_is_busy(parse_proc_stat(no_tty).expect("no tty")));
        let zombie = "10 (bash) Z 1 10 10 34817 99 0 0";
        assert!(!proc_tty_is_busy(parse_proc_stat(zombie).expect("zombie")));
    }

    #[test]
    fn parse_proc_stat_comm_may_contain_spaces_and_parens() {
        let body = "10 (bash (extra)) S 1 22 22 34817 22 0 0";
        let stat = parse_proc_stat(body).expect("comm");
        assert_eq!(stat.pgrp, 22);
        assert_eq!(stat.tpgid, 22);
        assert!(!proc_tty_is_busy(stat));
    }
}
