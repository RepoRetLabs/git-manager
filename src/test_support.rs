//! Test-only window gate and main-loop waits. Release builds omit this module.
//!
//! Settings tests open the schema compiled in the build directory. This module
//! does not change the process environment.

use std::cell::RefCell;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, OnceLock};
use std::thread::ThreadId;

use gtk::glib::object::Cast;
use gtk::prelude::{GtkWindowExt, IsA, WidgetExt};

struct Slot {
    id: u64,
    window: gtk::Window,
    open: bool,
}

thread_local! {
    static OPEN_WINDOWS: RefCell<Vec<Slot>> = const { RefCell::new(Vec::new()) };
}

static NEXT_WINDOW: AtomicU64 = AtomicU64::new(1);

#[must_use = "hold the provider for the duration of the test"]
pub struct ScopedCssProvider {
    display: gtk::gdk::Display,
    provider: gtk::CssProvider,
}

impl ScopedCssProvider {
    pub fn new(css: &str) -> Self {
        let display = gtk::gdk::Display::default().expect("display");
        let provider = gtk::CssProvider::new();
        provider.load_from_string(css);
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
        Self { display, provider }
    }
}

impl Drop for ScopedCssProvider {
    fn drop(&mut self) {
        gtk::style_context_remove_provider_for_display(&self.display, &self.provider);
    }
}

struct GateState {
    /// Threads holding a permit, and how many times that thread re-entered.
    owners: HashMap<ThreadId, usize>,
}

static GATE: LazyLock<Mutex<GateState>> = LazyLock::new(|| {
    Mutex::new(GateState {
        owners: HashMap::new(),
    })
});
static GATE_WAIT: Condvar = Condvar::new();

fn gate_lock() -> MutexGuard<'static, GateState> {
    GATE.lock().unwrap_or_else(|err| err.into_inner())
}

/// How many window tests may show windows at once. `GIT_MGR_TEST_WINDOWS`
/// overrides the default of 1. Values outside 1..=8 stay at 1.
fn window_slots() -> usize {
    static SLOTS: OnceLock<usize> = OnceLock::new();
    *SLOTS.get_or_init(|| {
        let Ok(raw) = std::env::var("GIT_MGR_TEST_WINDOWS") else {
            return 1;
        };
        match raw.trim().parse::<usize>() {
            Ok(count) if (1..=8).contains(&count) => count,
            _ => 1,
        }
    })
}

/// Hold for the whole window-test body. The outermost guard closes any window
/// still open, then lets the next waiting test present.
#[must_use = "drop the permit only when the test body ends"]
pub struct WindowPermit {
    active: bool,
}

pub fn window_permit() -> WindowPermit {
    static PROGRAM_NAME: OnceLock<()> = OnceLock::new();
    PROGRAM_NAME.get_or_init(|| {
        if gtk::glib::prgname().is_none() {
            gtk::glib::set_prgname(Some("git-mgr-test"));
        }
    });
    let id = std::thread::current().id();
    let mut state = gate_lock();
    loop {
        if let Some(depth) = state.owners.get_mut(&id) {
            *depth += 1;
            return WindowPermit { active: true };
        }
        if state.owners.len() < window_slots() {
            state.owners.insert(id, 1);
            return WindowPermit { active: true };
        }
        state = GATE_WAIT.wait(state).unwrap_or_else(|err| err.into_inner());
    }
}

impl Drop for WindowPermit {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let id = std::thread::current().id();
        let outermost = {
            let mut state = gate_lock();
            let Some(depth) = state.owners.get_mut(&id) else {
                return;
            };
            if *depth > 1 {
                *depth -= 1;
                false
            } else {
                // Stay in the map until the windows are gone so the next test waits.
                true
            }
        };
        if !outermost {
            return;
        }
        close_open_slots();
        {
            let mut state = gate_lock();
            state.owners.remove(&id);
        }
        GATE_WAIT.notify_all();
    }
}

/// Remember a window the test did not wrap in [`TestWindow`]. The active
/// permit closes it when the test ends, including after a failed assert.
pub fn track_window(window: &impl IsA<gtk::Window>) {
    let window = window.clone().upcast::<gtk::Window>();
    OPEN_WINDOWS.with(|cell| {
        let mut slots = cell.borrow_mut();
        if slots.iter().any(|slot| slot.open && slot.window == window) {
            return;
        }
        slots.push(Slot {
            id: NEXT_WINDOW.fetch_add(1, Ordering::Relaxed),
            window,
            open: true,
        });
    });
}

/// Closes and destroys the window when dropped.
#[must_use = "the window stays open until this guard drops"]
pub struct TestWindow {
    id: u64,
    window: gtk::Window,
}

impl TestWindow {
    /// Take a window the test already presented.
    pub fn adopt(window: gtk::Window) -> Self {
        let id = NEXT_WINDOW.fetch_add(1, Ordering::Relaxed);
        OPEN_WINDOWS.with(|cell| {
            cell.borrow_mut().push(Slot {
                id,
                window: window.clone(),
                open: true,
            });
        });
        Self { id, window }
    }
}

impl std::ops::Deref for TestWindow {
    type Target = gtk::Window;

    fn deref(&self) -> &gtk::Window {
        &self.window
    }
}

impl Drop for TestWindow {
    fn drop(&mut self) {
        let close = OPEN_WINDOWS.with(|cell| {
            let mut slots = cell.borrow_mut();
            let Some(slot) = slots.iter_mut().find(|slot| slot.id == self.id) else {
                return false;
            };
            if !slot.open {
                return false;
            }
            slot.open = false;
            true
        });
        if close {
            close_now(&self.window);
        }
    }
}

fn close_open_slots() {
    let windows = OPEN_WINDOWS.with(|cell| {
        let mut slots = cell.borrow_mut();
        let mut windows = Vec::new();
        for slot in slots.iter_mut() {
            if slot.open {
                slot.open = false;
                windows.push(slot.window.clone());
            }
        }
        slots.retain(|slot| slot.open);
        windows
    });
    if windows.is_empty() {
        return;
    }
    for window in &windows {
        close_now(window);
    }
}

fn close_now(window: &gtk::Window) {
    // Hide, detach, then destroy. A main-loop flush here dispatches a GTK
    // path message for the dying window and aborts the process.
    window.set_visible(false);
    window.set_child(None::<&gtk::Widget>);
    window.destroy();
}

const PUMP_DEADLINE_MS: u64 = 5_000;

struct PumpOwner {
    id: Option<ThreadId>,
    depth: usize,
}

static PUMP: LazyLock<Mutex<PumpOwner>> =
    LazyLock::new(|| Mutex::new(PumpOwner { id: None, depth: 0 }));
static PUMP_WAIT: Condvar = Condvar::new();

/// One thread iterates the process-wide main context at a time.
///
/// The guard is re-entrant on that thread. The mutex is not held while GTK runs.
struct PumpGuard {
    active: bool,
}

fn enter_pump() -> PumpGuard {
    let id = std::thread::current().id();
    let mut state = PUMP.lock().unwrap_or_else(|err| err.into_inner());
    loop {
        if state.id == Some(id) {
            state.depth = state.depth.saturating_add(1);
            return PumpGuard { active: true };
        }
        if state.id.is_none() {
            state.id = Some(id);
            state.depth = 1;
            return PumpGuard { active: true };
        }
        state = PUMP_WAIT.wait(state).unwrap_or_else(|err| err.into_inner());
    }
}

impl Drop for PumpGuard {
    fn drop(&mut self) {
        if !self.active {
            return;
        }
        self.active = false;
        let mut state = PUMP.lock().unwrap_or_else(|err| err.into_inner());
        state.depth = state.depth.saturating_sub(1);
        if state.depth == 0 {
            state.id = None;
            PUMP_WAIT.notify_all();
        }
    }
}

struct Wake(Option<gtk::glib::SourceId>);

impl Wake {
    fn arm() -> Self {
        Self(Some(gtk::glib::timeout_add_local(
            std::time::Duration::from_millis(16),
            || gtk::glib::ControlFlow::Continue,
        )))
    }
}

impl Drop for Wake {
    fn drop(&mut self) {
        if let Some(id) = self.0.take() {
            id.remove();
        }
    }
}

/// Measure and allocate `window` at its current size.
///
/// Before the first frame the window is still 0×0, so the size is
/// `default_size`. A test can then read child widths without a frame.
pub fn layout_now(window: &gtk::Window) {
    let (fallback_width, fallback_height) = window.default_size();
    let width = if window.width() > 0 {
        window.width()
    } else {
        fallback_width
    };
    let height = if window.height() > 0 {
        window.height()
    } else {
        fallback_height
    };
    window.measure(gtk::Orientation::Horizontal, -1);
    window.measure(gtk::Orientation::Vertical, width);
    window.allocate(width, height, -1, None);
}

/// Block until `ready`, or until about five seconds pass.
///
/// A fixed sleep can return before GTK allocates when earlier tests left the
/// main context busy. The wake keeps `iteration(true)` moving. `ready` runs
/// before that iteration, so a `RefCell` guard inside `ready` ends first.
pub fn pump_until(why: &str, ready: impl FnMut() -> bool) {
    let message = why.to_string();
    pump_until_for(move || message.clone(), PUMP_DEADLINE_MS, ready);
}

/// Block until `ready`, or until `ms` pass. `why` runs only when the wait ends.
pub fn pump_until_for(mut why: impl FnMut() -> String, ms: u64, ready: impl FnMut() -> bool) {
    if try_pump_until_for(ms, ready) {
        return;
    }
    let message = why();
    panic!("timed out after {ms}ms: {message}");
}

/// Same wait as [`pump_until_for`], without panicking when the time runs out.
pub fn try_pump_until_for(ms: u64, mut ready: impl FnMut() -> bool) -> bool {
    let _pump = enter_pump();
    let ctx = gtk::glib::MainContext::default();
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let _wake = Wake::arm();
    while std::time::Instant::now() < end {
        if ready() {
            return true;
        }
        let _ = ctx.iteration(true);
    }
    ready()
}

/// Run the main loop for about `ms` milliseconds.
///
/// Use this when the wait itself is the assertion, such as a lookup that must
/// not have started yet. The wake keeps `iteration(true)` moving.
pub fn pump_for(ms: u64) {
    pump_for_each(ms, || {});
}

/// Like [`pump_for`], calling `step` before each iteration.
pub fn pump_for_each(ms: u64, mut step: impl FnMut()) {
    let _pump = enter_pump();
    let ctx = gtk::glib::MainContext::default();
    let end = std::time::Instant::now() + std::time::Duration::from_millis(ms);
    let _wake = Wake::arm();
    while std::time::Instant::now() < end {
        step();
        let _ = ctx.iteration(true);
    }
}

/// Dispatch events that are already queued. This does not wait for new timers.
///
/// A wake would keep the context pending, so an idle drain cannot use one.
pub fn drain_pending() {
    let _pump = enter_pump();
    let ctx = gtk::glib::MainContext::default();
    for _ in 0..80 {
        if !ctx.pending() {
            return;
        }
        let _ = ctx.iteration(false);
    }
    // A source that queues itself again would otherwise look finished.
    debug_assert!(
        !ctx.pending(),
        "drain_pending left queued main-context work after 80 iterations"
    );
}
