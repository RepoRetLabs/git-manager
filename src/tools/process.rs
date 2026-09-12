//! Foreground-process busy detection for a Tools PTY.
//!
//! Layer 1: `/proc/<shell>/stat` `tpgid` vs `pgrp` (job control). The shell
//! owns the tty → idle. A leftover ioctl group is a fallback only.
//!
//! Layer 2: a long-lived foreground program (Grok Build, REPL, editor) is
//! still the tty owner after it finishes a request. Treat it as idle when it
//! is only waiting for the user (no recent PTY output, no CPU, wait is poll
//! or tty-read). `sleep` / compile stay busy via nanosleep or running state.
//!
//! Read-only `/proc` (`stat`, `wchan`, `syscall`) and ioctl; no `/proc`
//! execution, no hooks.

use std::os::unix::io::{AsRawFd, RawFd};
use std::time::{Duration, Instant};

/// Poll while any Tools shell PID is known (covers `sleep` with no output).
pub const TOOLS_BUSY_POLL_MS: u32 = 100;

/// Probe on the next main-loop idle after VTE contents-changed (prompt redraw).
pub const TOOLS_BUSY_CONTENT_MS: u32 = 0;

/// Keep the dial on this long after the last VTE write (streaming / thinking).
pub const TOOLS_OUTPUT_BUSY_MS: u32 = 800;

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
    pub utime: u64,
    pub stime: u64,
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
    let _flags = fields.next();
    let _minflt = fields.next();
    let _cminflt = fields.next();
    let _majflt = fields.next();
    let _cmajflt = fields.next();
    let utime = fields.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    let stime = fields.next().and_then(|s| s.parse().ok()).unwrap_or(0);
    Some(ProcTty {
        state,
        pgrp,
        tpgid,
        utime,
        stime,
    })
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

/// Why a thread is blocked (from `wchan` / syscall).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    /// Timer, network, disk — a command is still doing work (`sleep`, HTTP).
    Work,
    /// Blocked on the tty — waiting for a key.
    User,
    /// `poll`/`epoll` — TUI idle or multiplexed I/O; combine with output/CPU.
    Poll,
    Unknown,
}

/// Observed activity of the foreground program (not the shell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FgActivity {
    pub recent_output: bool,
    pub cpu_ticks_delta: u64,
    pub thread_running: bool,
    pub wait: WaitKind,
}

/// After job control says a fg program exists: is it working or waiting?
#[must_use]
pub fn fg_program_is_busy(activity: FgActivity) -> bool {
    if activity.recent_output || activity.thread_running || activity.cpu_ticks_delta > 0 {
        return true;
    }
    matches!(activity.wait, WaitKind::Work | WaitKind::Unknown)
}

#[must_use]
pub fn classify_wchan(wchan: &str) -> WaitKind {
    let w = wchan.trim();
    if w.is_empty() || w == "0" {
        return WaitKind::Unknown;
    }
    let w = w.to_ascii_lowercase();
    if w.contains("n_tty") || w.contains("tty_read") || w.contains("read_chan") {
        return WaitKind::User;
    }
    if w.contains("nanosleep")
        || w.contains("hrtimer")
        || w.contains("sock")
        || w.contains("tcp_")
        || w.contains("unix_stream")
        || w.contains("io_schedule")
        || w.contains("wait_on_page")
    {
        return WaitKind::Work;
    }
    if w.contains("ep_poll")
        || w.contains("epoll")
        || w.contains("do_sys_poll")
        || w.contains("poll_schedule")
        || w.contains("do_select")
        || w.contains("pipe_wait")
        || w.contains("futex")
    {
        return WaitKind::Poll;
    }
    WaitKind::Unknown
}

#[must_use]
pub fn classify_syscall(nr: i64) -> WaitKind {
    if nr < 0 {
        return WaitKind::Unknown;
    }
    #[cfg(target_arch = "x86_64")]
    let kind = match nr {
        0 | 17 => WaitKind::User,
        7 | 23 | 202 | 232 | 270 | 271 | 281 | 441 => WaitKind::Poll,
        34 | 35 | 44 | 45 | 46 | 47 | 230 | 299 => WaitKind::Work,
        _ => WaitKind::Unknown,
    };
    #[cfg(target_arch = "aarch64")]
    let kind = match nr {
        63 | 67 => WaitKind::User,
        22 | 72 | 73 | 98 | 441 => WaitKind::Poll,
        101 | 115 | 206 | 207 | 211 | 212 => WaitKind::Work,
        _ => WaitKind::Unknown,
    };
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let kind = WaitKind::Unknown;
    kind
}

fn fold_wait(kinds: impl IntoIterator<Item = WaitKind>) -> WaitKind {
    let mut found_poll = false;
    let mut found_user = false;
    let mut found_unknown = false;
    for kind in kinds {
        match kind {
            WaitKind::Work => return WaitKind::Work,
            WaitKind::Unknown => found_unknown = true,
            WaitKind::Poll => found_poll = true,
            WaitKind::User => found_user = true,
        }
    }
    if found_unknown {
        WaitKind::Unknown
    } else if found_poll {
        WaitKind::Poll
    } else if found_user {
        WaitKind::User
    } else {
        WaitKind::Unknown
    }
}

fn wait_kind_for_pid(pid: i32) -> WaitKind {
    let wchan = std::fs::read_to_string(format!("/proc/{pid}/wchan")).unwrap_or_default();
    let from_wchan = classify_wchan(&wchan);
    if from_wchan != WaitKind::Unknown {
        return from_wchan;
    }
    match read_syscall_nr(pid) {
        Some(nr) => classify_syscall(nr),
        None => WaitKind::Unknown,
    }
}

fn read_syscall_nr(pid: i32) -> Option<i64> {
    let body = std::fs::read_to_string(format!("/proc/{pid}/syscall")).ok()?;
    let tok = body.split_whitespace().next()?;
    tok.parse().ok()
}

fn sample_fg_group(tpgid: i32) -> (u64, WaitKind, bool) {
    if tpgid <= 0 {
        return (0, WaitKind::Unknown, false);
    }
    let mut cpu = 0;
    let mut running = false;
    let mut kinds = Vec::new();
    let task_dir = format!("/proc/{tpgid}/task");
    let tids: Vec<i32> = match std::fs::read_dir(&task_dir) {
        Ok(entries) => entries
            .filter_map(|e| e.ok()?.file_name().to_str()?.parse().ok())
            .collect(),
        Err(_) => vec![tpgid],
    };
    for tid in tids {
        if let Some(st) = read_proc_stat(tid) {
            cpu += st.utime + st.stime;
            if st.state == 'R' || st.state == 'D' {
                running = true;
            }
        }
        kinds.push(wait_kind_for_pid(tid));
    }
    (cpu, fold_wait(kinds), running)
}

/// Job control plus TUI idle: Grok Build waiting at a prompt is not busy.
#[must_use]
pub fn tab_command_is_busy(
    shell_pid: i32,
    pty_fd: impl AsRawFd,
    last_output: Option<Instant>,
    now: Instant,
    prev_cpu: Option<u64>,
) -> (bool, Option<u64>) {
    let Some(stat) = read_proc_stat(shell_pid) else {
        return (pty_fd_is_busy(pty_fd, shell_pid), prev_cpu);
    };
    if !proc_tty_is_busy(stat) {
        return (false, None);
    }
    let recent_output = last_output.is_some_and(|stamp| {
        now.saturating_duration_since(stamp)
            < Duration::from_millis(u64::from(TOOLS_OUTPUT_BUSY_MS))
    });
    let (cpu, wait, running) = sample_fg_group(stat.tpgid);
    let cpu_ticks_delta = prev_cpu.map_or(0, |prev| cpu.saturating_sub(prev));
    let busy = fg_program_is_busy(FgActivity {
        recent_output,
        cpu_ticks_delta,
        thread_running: running,
        wait,
    });
    (busy, Some(cpu))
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

    #[test]
    fn classify_wchan_user_work_and_poll() {
        assert_eq!(classify_wchan("n_tty_read"), WaitKind::User);
        assert_eq!(classify_wchan("hrtimer_nanosleep"), WaitKind::Work);
        assert_eq!(classify_wchan("tcp_recvmsg"), WaitKind::Work);
        assert_eq!(classify_wchan("ep_poll"), WaitKind::Poll);
        assert_eq!(classify_wchan("0"), WaitKind::Unknown);
    }

    #[test]
    fn grok_idle_prompt_is_not_busy() {
        assert!(!fg_program_is_busy(FgActivity {
            recent_output: false,
            cpu_ticks_delta: 0,
            thread_running: false,
            wait: WaitKind::Poll,
        }));
        assert!(!fg_program_is_busy(FgActivity {
            recent_output: false,
            cpu_ticks_delta: 0,
            thread_running: false,
            wait: WaitKind::User,
        }));
    }

    #[test]
    fn grok_thinking_or_sleep_stays_busy() {
        assert!(fg_program_is_busy(FgActivity {
            recent_output: true,
            cpu_ticks_delta: 0,
            thread_running: false,
            wait: WaitKind::Poll,
        }));
        assert!(fg_program_is_busy(FgActivity {
            recent_output: false,
            cpu_ticks_delta: 0,
            thread_running: false,
            wait: WaitKind::Work,
        }));
        assert!(fg_program_is_busy(FgActivity {
            recent_output: false,
            cpu_ticks_delta: 3,
            thread_running: false,
            wait: WaitKind::Poll,
        }));
    }
}
