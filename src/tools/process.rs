//! Foreground-process busy detection for a Tools PTY.
//!
//! Layer 1: `/proc/<shell>/stat` `tpgid` vs `pgrp` (job control). The shell
//! owns the tty → idle. A leftover ioctl group is a fallback only.
//!
//! Layer 2: Grok CLI (`comm=grok`) never gives the tty back. While a turn is
//! running it holds `systemd-inhibit --why=agent turn in progress`. That child
//! is the turn flag — not TUI redraws, keepalive sockets, or VTE
//! contents-changed (the idle pager still writes). Other programs still use
//! timer/child/CPU/I/O.
//!
//! Trust: UI-only (the dial). Never executes `/proc` files or cmdlines, never
//! signals a process (no `kill`), never walks `/proc` except the shell's
//! descendant tree from the app-owned PTY. PIDs are numeric and bounded;
//! `/proc` reads are size-capped. Cmdline is untrusted bytes matched as argv
//! tokens (`systemd-inhibit` basename + `--who=grok` + `--why=…`), not a
//! substring of a joined line.

use std::io::Read;
use std::os::unix::io::{AsRawFd, RawFd};
use std::path::Path;
use std::time::{Duration, Instant};

/// Poll while any Tools shell PID is known (covers `sleep` with no output).
pub const TOOLS_BUSY_POLL_MS: u32 = 100;

/// Probe on the next main-loop idle after VTE contents-changed (prompt redraw).
pub const TOOLS_BUSY_CONTENT_MS: u32 = 0;

/// Keep the dial on this long after the last VTE write (streaming / thinking).
pub const TOOLS_OUTPUT_BUSY_MS: u32 = 800;

/// Ignore a single scheduler tick (idle Tokio/TUI loops).
pub const TOOLS_CPU_BUSY_TICKS: u64 = 4;

/// `rchar+wchar` delta that means the fg program is still transferring data.
pub const TOOLS_IO_BUSY_BYTES: u64 = 256;

/// Grok CLI inhibit child: `--why=agent turn in progress`.
pub const GROK_TURN_INHIBIT_WHY: &str = "agent turn in progress";

/// Ignore busy flicker shorter than this before notifying.
pub const TOOLS_NOTIFY_MIN_BUSY_MS: u32 = 500;

/// Freedesktop task-complete sound (system dir only; never a user path).
pub const TASK_COMPLETE_SOUND: &str = "/usr/share/sounds/freedesktop/stereo/complete.oga";

/// Never inspect pid 0/1. Linux `PID_MAX_LIMIT` is 2^22.
pub const PROC_PID_MIN: i32 = 2;
pub const PROC_PID_MAX: i32 = 4_194_304;
const PROC_READ_STAT: usize = 4096;
const PROC_READ_CMDLINE: usize = 4096;
const PROC_READ_SMALL: usize = 512;
const PROC_WALK_MAX: usize = 64;
const PROC_TASK_MAX: usize = 128;

/// GNOME Terminal: foreground pgrp is busy when it is a positive id other
/// than the spawned shell (pid or that shell's process group).
#[cfg(test)]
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
    if rc == 0 && valid_proc_pid(pgrp) {
        Some(pgrp)
    } else {
        None
    }
}

/// Numeric pid we will open under `/proc`. Never 0/1.
#[must_use]
pub fn valid_proc_pid(pid: i32) -> bool {
    (PROC_PID_MIN..=PROC_PID_MAX).contains(&pid)
}

fn proc_read_capped(path: &Path, max: usize) -> Option<Vec<u8>> {
    let mut file = std::fs::File::open(path).ok()?;
    let mut buf = vec![0_u8; max];
    let n = file.read(&mut buf).ok()?;
    buf.truncate(n);
    Some(buf)
}

fn proc_read_string(path: &Path, max: usize) -> Option<String> {
    let bytes = proc_read_capped(path, max)?;
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// Process group for `pid`, if it still exists. Read-only; no signals.
#[must_use]
pub fn process_group(pid: i32) -> Option<i32> {
    if !valid_proc_pid(pid) {
        return None;
    }
    // SAFETY: getpgid is a kernel table read for a validated pid.
    let pg = unsafe { libc::getpgid(pid) };
    valid_proc_pid(pg).then_some(pg)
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
    if !valid_proc_pid(pid) {
        return None;
    }
    let body = proc_read_string(Path::new(&format!("/proc/{pid}/stat")), PROC_READ_STAT)?;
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
    if !valid_proc_pid(fg) {
        return false;
    }
    pty_foreground_is_busy_with_shell_pgrp(fg, shell_pid, process_group(shell_pid))
}

/// Why a thread is blocked (from `wchan` / syscall).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WaitKind {
    /// `nanosleep` / `clock_nanosleep` — `sleep 5` with no output.
    Timer,
    /// Blocked in `wait(2)` on a child (Grok running a tool).
    Child,
    /// Disk / page wait.
    Disk,
    /// Idle HTTP keepalive — not work by itself.
    Net,
    /// Blocked on the tty — waiting for a key.
    User,
    /// `poll`/`epoll`/`futex` — TUI idle unless I/O or CPU says otherwise.
    Poll,
    Unknown,
}

/// Observed activity of the foreground program (not the shell).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FgActivity {
    pub recent_output: bool,
    pub cpu_ticks_delta: u64,
    pub io_bytes_delta: u64,
    pub wait: WaitKind,
}

/// CPU + I/O snapshot of the foreground process group.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FgSample {
    pub cpu: u64,
    pub io: u64,
}

/// Split `/proc/<pid>/cmdline` NULs into argv (lossy UTF-8, no shell).
#[must_use]
pub fn parse_argv(raw: &[u8]) -> Vec<String> {
    raw.split(|b| *b == 0)
        .filter(|s| !s.is_empty())
        .map(|s| String::from_utf8_lossy(s).into_owned())
        .collect()
}

#[must_use]
pub fn comm_is_grok(comm: &str) -> bool {
    comm.trim() == "grok"
}

fn argv0_basename(argv0: &str) -> &str {
    argv0.rsplit('/').next().unwrap_or(argv0)
}

/// Exact argv: basename `systemd-inhibit`, `--who=grok`, `--why=agent turn in progress`.
#[must_use]
pub fn argv_is_grok_turn_inhibit(argv: &[String]) -> bool {
    let Some(bin) = argv.first() else {
        return false;
    };
    if argv0_basename(bin) != "systemd-inhibit" {
        return false;
    }
    let mut who_ok = false;
    let mut why_ok = false;
    let mut i = 1;
    while i < argv.len() {
        let arg = argv[i].as_str();
        if let Some(v) = arg.strip_prefix("--who=") {
            who_ok = v == "grok";
        } else if arg == "--who" {
            i += 1;
            who_ok = argv.get(i).is_some_and(|v| v == "grok");
        } else if let Some(v) = arg.strip_prefix("--why=") {
            why_ok = v == GROK_TURN_INHIBIT_WHY;
        } else if arg == "--why" {
            i += 1;
            why_ok = argv.get(i).is_some_and(|v| v == GROK_TURN_INHIBIT_WHY);
        }
        i += 1;
    }
    who_ok && why_ok
}

/// Foreground program name (`comm` of the shell tty's `tpgid`). Never argv.
#[must_use]
pub fn fg_command_label(shell_pid: i32) -> Option<String> {
    let stat = read_proc_stat(shell_pid)?;
    read_comm(stat.tpgid)
}

fn read_comm(pid: i32) -> Option<String> {
    if !valid_proc_pid(pid) {
        return None;
    }
    proc_read_string(Path::new(&format!("/proc/{pid}/comm")), PROC_READ_SMALL)
        .map(|s| s.trim().to_string())
}

fn read_argv(pid: i32) -> Option<Vec<String>> {
    if !valid_proc_pid(pid) {
        return None;
    }
    let raw = proc_read_capped(
        Path::new(&format!("/proc/{pid}/cmdline")),
        PROC_READ_CMDLINE,
    )?;
    Some(parse_argv(&raw))
}

fn grok_turn_active(leader: i32) -> bool {
    collect_group_pids(leader)
        .into_iter()
        .filter_map(read_argv)
        .any(|argv| argv_is_grok_turn_inhibit(&argv))
}

/// After job control says a fg program exists: is it working or waiting?
///
/// Grok Build waiting at a prompt is poll/net with no I/O. `sleep` is Timer.
#[must_use]
pub fn fg_program_is_busy(activity: FgActivity) -> bool {
    if activity.recent_output
        || activity.cpu_ticks_delta >= TOOLS_CPU_BUSY_TICKS
        || activity.io_bytes_delta >= TOOLS_IO_BUSY_BYTES
    {
        return true;
    }
    matches!(
        activity.wait,
        WaitKind::Timer | WaitKind::Child | WaitKind::Disk
    )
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
    if w.contains("nanosleep") || w.contains("hrtimer") {
        return WaitKind::Timer;
    }
    if w.contains("do_wait") || w.contains("wait_consider") || w.contains("wait_task_zombie") {
        return WaitKind::Child;
    }
    if w.contains("io_schedule") || w.contains("wait_on_page") {
        return WaitKind::Disk;
    }
    if w.contains("sock") || w.contains("tcp_") || w.contains("unix_stream") {
        return WaitKind::Net;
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
        34 | 35 | 230 => WaitKind::Timer,
        61 | 247 => WaitKind::Child,
        44 | 45 | 46 | 47 | 299 => WaitKind::Net,
        _ => WaitKind::Unknown,
    };
    #[cfg(target_arch = "aarch64")]
    let kind = match nr {
        63 | 67 => WaitKind::User,
        22 | 72 | 73 | 98 | 441 => WaitKind::Poll,
        101 | 115 => WaitKind::Timer,
        260 => WaitKind::Child,
        206 | 207 | 211 | 212 => WaitKind::Net,
        _ => WaitKind::Unknown,
    };
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    let kind = WaitKind::Unknown;
    kind
}

fn fold_wait(kinds: impl IntoIterator<Item = WaitKind>) -> WaitKind {
    let mut found_timer = false;
    let mut found_child = false;
    let mut found_disk = false;
    let mut found_poll = false;
    let mut found_user = false;
    let mut found_net = false;
    for kind in kinds {
        match kind {
            WaitKind::Timer => found_timer = true,
            WaitKind::Child => found_child = true,
            WaitKind::Disk => found_disk = true,
            WaitKind::Poll => found_poll = true,
            WaitKind::User => found_user = true,
            WaitKind::Net => found_net = true,
            WaitKind::Unknown => {}
        }
    }
    if found_timer {
        WaitKind::Timer
    } else if found_child {
        WaitKind::Child
    } else if found_disk {
        WaitKind::Disk
    } else if found_poll {
        WaitKind::Poll
    } else if found_user {
        WaitKind::User
    } else if found_net {
        WaitKind::Net
    } else {
        WaitKind::Unknown
    }
}

fn wait_kind_for_pid(pid: i32) -> WaitKind {
    if !valid_proc_pid(pid) {
        return WaitKind::Unknown;
    }
    let wchan = proc_read_string(Path::new(&format!("/proc/{pid}/wchan")), PROC_READ_SMALL)
        .unwrap_or_default();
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
    if !valid_proc_pid(pid) {
        return None;
    }
    let body = proc_read_string(Path::new(&format!("/proc/{pid}/syscall")), PROC_READ_SMALL)?;
    let tok = body.split_whitespace().next()?;
    tok.parse().ok()
}

fn collect_group_pids(leader: i32) -> Vec<i32> {
    if !valid_proc_pid(leader) {
        return Vec::new();
    }
    let mut found = Vec::new();
    let mut stack = vec![leader];
    while let Some(pid) = stack.pop() {
        if !valid_proc_pid(pid) || found.contains(&pid) {
            continue;
        }
        found.push(pid);
        if found.len() >= PROC_WALK_MAX {
            break;
        }
        let path = format!("/proc/{pid}/task/{pid}/children");
        let Some(body) = proc_read_string(Path::new(&path), PROC_READ_SMALL) else {
            continue;
        };
        for tok in body.split_whitespace() {
            if let Ok(child) = tok.parse::<i32>() {
                if valid_proc_pid(child) {
                    stack.push(child);
                }
            }
        }
    }
    found
}

#[must_use]
pub fn parse_proc_io(body: &str) -> Option<u64> {
    let mut rchar: Option<u64> = None;
    let mut wchar: Option<u64> = None;
    for line in body.lines() {
        if let Some(rest) = line.strip_prefix("rchar:") {
            rchar = rest.trim().parse().ok();
        } else if let Some(rest) = line.strip_prefix("wchar:") {
            wchar = rest.trim().parse().ok();
        }
    }
    Some(rchar? + wchar?)
}

fn read_proc_io(pid: i32) -> u64 {
    if !valid_proc_pid(pid) {
        return 0;
    }
    proc_read_string(Path::new(&format!("/proc/{pid}/io")), PROC_READ_SMALL)
        .and_then(|body| parse_proc_io(&body))
        .unwrap_or(0)
}

fn sample_fg_group(tpgid: i32) -> (FgSample, WaitKind) {
    if tpgid <= 0 {
        return (FgSample::default(), WaitKind::Unknown);
    }
    let mut cpu: u64 = 0;
    let mut io: u64 = 0;
    let mut kinds = Vec::new();
    for pid in collect_group_pids(tpgid) {
        if let Some(st) = read_proc_stat(pid) {
            cpu += st.utime + st.stime;
        }
        io = io.saturating_add(read_proc_io(pid));
        kinds.push(wait_kind_for_pid(pid));
        if let Ok(tasks) = std::fs::read_dir(format!("/proc/{pid}/task")) {
            let mut n_tasks = 0_usize;
            for tid in tasks.filter_map(|e| {
                let name = e.ok()?.file_name();
                let tid: i32 = name.to_str()?.parse().ok()?;
                valid_proc_pid(tid).then_some(tid)
            }) {
                n_tasks += 1;
                if n_tasks > PROC_TASK_MAX {
                    break;
                }
                if tid != pid {
                    kinds.push(wait_kind_for_pid(tid));
                }
            }
        }
    }
    (FgSample { cpu, io }, fold_wait(kinds))
}

/// Job control plus TUI idle: Grok Build waiting at a prompt is not busy.
#[must_use]
pub fn tab_command_is_busy(
    shell_pid: i32,
    pty_fd: impl AsRawFd,
    last_output: Option<Instant>,
    now: Instant,
    prev: Option<FgSample>,
) -> (bool, Option<FgSample>) {
    if !valid_proc_pid(shell_pid) {
        return (false, None);
    }
    let Some(stat) = read_proc_stat(shell_pid) else {
        return (pty_fd_is_busy(pty_fd, shell_pid), prev);
    };
    if !proc_tty_is_busy(stat) {
        return (false, None);
    }
    let (sample, wait) = sample_fg_group(stat.tpgid);
    let cpu_ticks_delta = prev.map_or(0, |p| sample.cpu.saturating_sub(p.cpu));
    let io_bytes_delta = prev.map_or(0, |p| sample.io.saturating_sub(p.io));
    let comm = read_comm(stat.tpgid).unwrap_or_default();
    if comm_is_grok(&comm) {
        let busy = grok_turn_active(stat.tpgid) || cpu_ticks_delta >= TOOLS_CPU_BUSY_TICKS;
        return (busy, Some(sample));
    }
    let recent_output = last_output.is_some_and(|stamp| {
        now.saturating_duration_since(stamp)
            < Duration::from_millis(u64::from(TOOLS_OUTPUT_BUSY_MS))
    });
    let busy = fg_program_is_busy(FgActivity {
        recent_output,
        cpu_ticks_delta,
        io_bytes_delta,
        wait,
    });
    (busy, Some(sample))
}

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
        assert_eq!(classify_wchan("hrtimer_nanosleep"), WaitKind::Timer);
        assert_eq!(classify_wchan("tcp_recvmsg"), WaitKind::Net);
        assert_eq!(classify_wchan("do_wait"), WaitKind::Child);
        assert_eq!(classify_wchan("ep_poll"), WaitKind::Poll);
        assert_eq!(classify_wchan("0"), WaitKind::Unknown);
    }

    #[test]
    fn grok_idle_prompt_is_not_busy() {
        let idle = FgActivity {
            recent_output: false,
            cpu_ticks_delta: 0,
            io_bytes_delta: 0,
            wait: WaitKind::Poll,
        };
        assert!(!fg_program_is_busy(idle));
        assert!(!fg_program_is_busy(FgActivity {
            wait: WaitKind::Net,
            ..idle
        }));
        assert!(!fg_program_is_busy(FgActivity {
            wait: WaitKind::User,
            ..idle
        }));
        assert!(!fg_program_is_busy(FgActivity {
            wait: WaitKind::Unknown,
            ..idle
        }));
        assert!(
            !fg_program_is_busy(FgActivity {
                cpu_ticks_delta: 1,
                wait: WaitKind::Poll,
                ..idle
            }),
            "a single scheduler tick is idle TUI noise"
        );
    }

    #[test]
    fn grok_thinking_or_sleep_stays_busy() {
        let idle = FgActivity {
            recent_output: false,
            cpu_ticks_delta: 0,
            io_bytes_delta: 0,
            wait: WaitKind::Poll,
        };
        assert!(fg_program_is_busy(FgActivity {
            recent_output: true,
            ..idle
        }));
        assert!(fg_program_is_busy(FgActivity {
            wait: WaitKind::Timer,
            ..idle
        }));
        assert!(fg_program_is_busy(FgActivity {
            wait: WaitKind::Child,
            ..idle
        }));
        assert!(fg_program_is_busy(FgActivity {
            cpu_ticks_delta: TOOLS_CPU_BUSY_TICKS,
            ..idle
        }));
        assert!(fg_program_is_busy(FgActivity {
            io_bytes_delta: TOOLS_IO_BUSY_BYTES,
            ..idle
        }));
    }

    #[test]
    fn parse_proc_io_sums_rchar_and_wchar() {
        let body = "rchar: 100\nwchar: 50\nsyscr: 1\n";
        assert_eq!(parse_proc_io(body), Some(150));
    }

    #[test]
    fn grok_turn_inhibit_matches_live_cli_child() {
        let argv = parse_argv(
            b"systemd-inhibit\0--what=idle\0--who=grok\0--why=agent turn in progress\0sleep\0infinity\0",
        );
        assert!(argv_is_grok_turn_inhibit(&argv));
        assert!(comm_is_grok("grok"));
        assert!(!comm_is_grok("bash"));
        assert!(!argv_is_grok_turn_inhibit(&parse_argv(
            b"systemd-inhibit\0--what=idle\0--who=other\0sleep\0infinity\0"
        )));
        assert!(
            !argv_is_grok_turn_inhibit(&parse_argv(
                b"echo\0systemd-inhibit\0--who=grok\0--why=agent turn in progress\0"
            )),
            "argv0 must be systemd-inhibit, not a substring in later args"
        );
        assert!(!argv_is_grok_turn_inhibit(&parse_argv(
            b"not-systemd-inhibit\0--who=grok\0--why=agent turn in progress\0"
        )));
    }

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

    #[test]
    fn fg_command_label_rejects_a_kernel_pid() {
        assert!(fg_command_label(0).is_none());
        assert!(fg_command_label(1).is_none());
    }

    #[test]
    fn proc_pid_rejects_init_and_non_numeric_range() {
        assert!(!valid_proc_pid(0));
        assert!(!valid_proc_pid(1));
        assert!(!valid_proc_pid(-1));
        assert!(valid_proc_pid(2));
        assert!(!valid_proc_pid(PROC_PID_MAX + 1));
    }
}
