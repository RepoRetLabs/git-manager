//! Test-only window gate and GSettings pin. Release builds omit this module.
//!
//! `#[gtk::test]` initializes GTK before the test body, and that first init
//! freezes the process schema source. The pin below runs at process start so a
//! plain `cargo test` reads `data/` and never the installed schema.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Condvar, LazyLock, Mutex, MutexGuard, Once, OnceLock};
use std::thread::ThreadId;

use gtk::glib::object::Cast;
use gtk::prelude::{GtkWindowExt, IsA, WidgetExt};

const SCHEMA_XML: &str = "io.github.gitmanager.GitManager.gschema.xml";

struct Slot {
    id: u64,
    window: gtk::Window,
    open: bool,
}

thread_local! {
    static OPEN_WINDOWS: RefCell<Vec<Slot>> = const { RefCell::new(Vec::new()) };
}

static NEXT_WINDOW: AtomicU64 = AtomicU64::new(1);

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

/// Point `GSETTINGS_SCHEMA_DIR` at `data/` once, before any test opens GSettings.
pub fn ensure_test_schema() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_some() {
            return;
        }
        let dir = PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/data"));
        compile_data_schema(&dir);
        std::env::set_var("GSETTINGS_SCHEMA_DIR", &dir);
    });
}

fn compile_data_schema(dir: &Path) {
    let xml = dir.join(SCHEMA_XML);
    let compiled = dir.join("gschemas.compiled");
    if !xml.is_file() {
        return;
    }
    let xml_mtime = xml.metadata().and_then(|meta| meta.modified()).ok();
    let compiled_mtime = compiled.metadata().and_then(|meta| meta.modified()).ok();
    let stale = match (xml_mtime, compiled_mtime) {
        (Some(src), Some(dst)) => src > dst,
        (_, None) => true,
        (None, Some(_)) => false,
    };
    if !stale {
        return;
    }
    let _status = std::process::Command::new("glib-compile-schemas")
        .arg(dir)
        .status();
}

const SCHEMA_ENV_NAME: &[u8] = b"GSETTINGS_SCHEMA_DIR\0";
const SCHEMA_DIR_C: &[u8] = concat!(env!("CARGO_MANIFEST_DIR"), "/data\0").as_bytes();
const COMPILE_SCHEMA_CMD: &[u8] = concat!(
    "glib-compile-schemas '",
    env!("CARGO_MANIFEST_DIR"),
    "/data'\0"
)
.as_bytes();

extern "C" {
    fn getenv(name: *const i8) -> *const i8;
    fn setenv(name: *const i8, value: *const i8, overwrite: i32) -> i32;
    fn system(command: *const i8) -> i32;
}

/// Runs before `main` and before `#[gtk::test]` initializes GTK. Rust is not
/// up yet, so this uses libc only. A later `ensure_test_schema` sees the
/// variable and does not point anywhere else.
#[used]
#[link_section = ".init_array"]
static PIN_TEST_SCHEMA: unsafe extern "C" fn() = pin_test_schema;

unsafe extern "C" fn pin_test_schema() {
    if !getenv(SCHEMA_ENV_NAME.as_ptr().cast()).is_null() {
        return;
    }
    let _compiled = system(COMPILE_SCHEMA_CMD.as_ptr().cast());
    let _set = setenv(
        SCHEMA_ENV_NAME.as_ptr().cast(),
        SCHEMA_DIR_C.as_ptr().cast(),
        0,
    );
}

/// Hold for the whole window-test body. The outermost guard closes any window
/// still open, then lets the next waiting test present.
#[must_use = "drop the permit only when the test body ends"]
pub struct WindowPermit {
    active: bool,
}

pub fn window_permit() -> WindowPermit {
    ensure_test_schema();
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

#[cfg(test)]
mod tests {
    use super::ensure_test_schema;

    #[test]
    fn schema_dir_points_at_the_data_directory() {
        ensure_test_schema();
        let dir = std::env::var("GSETTINGS_SCHEMA_DIR").expect("schema dir");
        let data = concat!(env!("CARGO_MANIFEST_DIR"), "/data");
        assert_eq!(dir, data);
    }

    #[gtk::test]
    fn app_schema_has_the_archive_key() {
        use gtk::gio::prelude::SettingsExt;

        ensure_test_schema();
        let settings = crate::settings::load().expect("app settings");
        let _value = settings.boolean(crate::settings::KEY_STOP_AUTOMATIC_ARCHIVE_UPDATES);
    }
}
