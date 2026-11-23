//! DBG17 streaming load: read-only until the last byte, progress, and save guard.

use std::path::{Path, PathBuf};
use std::time::Duration;

use gtk::glib::MainContext;
use gtk::prelude::{DisplayExt, GtkWindowExt, WidgetExt};

use super::*;

const MARK: &str = "<<USER_EDIT_MARK>>\n";
const SECOND: &str = "SECOND\n";
const KIB: usize = 1024;

struct GateGuard;

impl GateGuard {
    fn arm() -> Self {
        editor::set_track_panes_for_test(true);
        Self
    }
}

impl Drop for GateGuard {
    fn drop(&mut self) {
        editor::abort_tracked_panes_for_test();
        workdir::reset_stream_gates();
        editor::set_reveal_wait_for_test(None);
        editor::reset_load_label_visible_seen_for_test();
    }
}

fn big_text(target: usize) -> String {
    let mut text = String::with_capacity(target + 64);
    let mut n = 0u64;
    while text.len() < target {
        text.push_str(&format!(
            "line {n:08} distinct payload {:016x}\n",
            n.wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ));
        n += 1;
    }
    text
}

fn init_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Tester").expect("name");
    config
        .set_str("user.email", "tester@example.com")
        .expect("email");
    let _ = config.set_bool("core.autocrlf", false);
    let excludes = dir.with_extension("excludes");
    std::fs::write(&excludes, b"").expect("excludes");
    config
        .set_str(
            "core.excludesFile",
            excludes.to_str().expect("excludes path"),
        )
        .expect("excludes");
    std::fs::create_dir_all(repo.path().join("info")).expect("info dir");
    let work = repo.workdir().expect("worktree").to_path_buf();
    std::fs::write(work.join("keep.txt"), "keep\n").expect("keep");
    {
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("keep.txt")).expect("add");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "keep", &tree, &[])
            .expect("commit");
    }
    repo
}

fn new_work() -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("tempdir");
    let main = tmp.path().join("main");
    std::fs::create_dir(&main).expect("main");
    let repo = init_repo(&main);
    let work = repo.workdir().expect("work").to_path_buf();
    drop(repo);
    (tmp, work)
}

fn open_repo(work: &Path) -> HistoryReload {
    let reload = crate::window::center_open::test_reload();
    load_history(work, &reload);
    stop_status_poll(&reload);
    show_repo_tab(&reload, workdir::RepoTab::Repository, false);
    crate::test_support::pump_until("repo opened", || {
        reload.opened_repo.borrow().is_some() && reload.editor.edited_root_for_test().is_some()
    });
    reload
}

fn disk(work: &Path, rel: &str) -> String {
    std::fs::read_to_string(work.join(rel)).expect("read disk")
}

fn mtime(work: &Path, rel: &str) -> std::time::SystemTime {
    std::fs::metadata(work.join(rel))
        .expect("meta")
        .modified()
        .expect("mtime")
}

fn write_file(work: &Path, rel: &str, text: &str) {
    std::fs::write(work.join(rel), text).expect("write");
}

fn phase(reload: &HistoryReload) -> editor::LoadPhase {
    reload.editor.load_phase_for_test()
}

fn loading(reload: &HistoryReload) -> bool {
    matches!(phase(reload), editor::LoadPhase::Loading { .. })
}

/// This load's indicator and its own reveal, hold, and fade sources are clear.
fn owned_fast_load_clear(reload: &HistoryReload) -> bool {
    reload.editor.dbg17_sources_for_test() == (false, false, false, false, false)
        && reload.editor.max_label_opacity_seen_for_test() == 0.0
        && reload.editor.max_bar_opacity_seen_for_test() == 0.0
        && !editor::load_label_visible_seen_for_test()
        && !reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
        && !reload.editor.reveal_timer_pending_for_test()
}

/// Wait until this load's own indicator and timers are clear.
///
/// Other suite work can leave ready main-context sources. Those are not this load.
/// The bound is only the ceiling. Global idle is not required.
fn settle_owned_fast_load(reload: &HistoryReload) {
    let start = std::time::Instant::now();
    let ctx = MainContext::default();
    while start.elapsed() < Duration::from_millis(500) {
        if owned_fast_load_clear(reload) {
            return;
        }
        if !ctx.pending() {
            return;
        }
        let _ = ctx.iteration(true);
    }
}

fn wait_complete(reload: &HistoryReload) {
    crate::test_support::pump_until_for(
        || format!("load complete phase={:?}", phase(reload)),
        30_000,
        || matches!(phase(reload), editor::LoadPhase::Complete),
    );
}

fn undo_has(work: &Path, rel: &str) -> bool {
    crate::worktree::undo::load_undo(work).contains_key(rel)
}

fn settle_edit(reload: &HistoryReload, work: &Path, rel: &str) {
    crate::test_support::pump_until_for(
        || format!("autosave {rel} disk={}", disk(work, rel).len()),
        30_000,
        || {
            let on_disk = disk(work, rel);
            let record = crate::worktree::undo::load_undo(work);
            record
                .get(rel)
                .is_some_and(|row| row.original == on_disk && !row.undo.is_empty())
        },
    );
    let _ = reload;
}

fn clipboard_text() -> String {
    // GTK 4 copy publishes the text buffer. `value(STRING)` errors with
    // "Cannot provide contents as gchararray". `read_text_future` is the read.
    let clipboard = gtk::gdk::Display::default().expect("display").clipboard();
    let slot = std::rc::Rc::new(std::cell::RefCell::new(None::<String>));
    let out = std::rc::Rc::clone(&slot);
    gtk::glib::MainContext::ref_thread_default().spawn_local(async move {
        let text = match clipboard.read_text_future().await {
            Ok(Some(value)) => value.to_string(),
            Ok(None) => String::new(),
            Err(err) => format!("clipboard-error:{err}"),
        };
        *out.borrow_mut() = Some(text);
    });
    crate::test_support::pump_until("clipboard text", || slot.borrow().is_some());
    let text = slot.borrow().clone().unwrap_or_default();
    text
}

fn focus_ptr(reload: &HistoryReload) -> Option<usize> {
    let root = reload.stack.root()?;
    let window = root.downcast::<gtk::Window>().ok()?;
    gtk::prelude::GtkWindowExt::focus(&window).map(|widget| widget.as_ptr() as usize)
}

fn accessible_name_is(widget: &gtk::Widget, expected: &str) -> bool {
    use gtk::glib::translate::ToGlibPtr;
    let expected = std::ffi::CString::new(expected).expect("name");
    let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget);
    unsafe {
        let msg = gtk::ffi::gtk_test_accessible_check_property(
            stash.0.cast(),
            gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
            expected.as_ptr(),
        );
        let matched = msg.is_null();
        if !matched {
            gtk::glib::ffi::g_free(msg.cast());
        }
        matched
    }
}

fn bounds_x(widget: &gtk::Widget, host: &gtk::Widget) -> f32 {
    widget
        .compute_bounds(host)
        .map(|bounds| bounds.x())
        .unwrap_or(0.0)
}

fn app_window(reload: &HistoryReload) -> gtk::Window {
    reload
        .stack
        .root()
        .and_then(|root| root.downcast().ok())
        .expect("window")
}

fn toast_of(reload: &HistoryReload) -> adw::Toast {
    reload.last_load_toast.borrow().clone().expect("load toast")
}

#[gtk::test]
fn r1_stream_read_only_until_complete() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let sizes = [100 * KIB, 300 * KIB, 1024 * KIB, 2 * 1024 * KIB - 4 * KIB];
    let mut files = Vec::new();
    for &size in &sizes {
        for i in 0..5 {
            let rel = format!("r1_{size}_{i}.txt");
            let full = big_text(size);
            write_file(&work, &rel, &full);
            files.push((size, rel, full));
        }
    }
    let reload = open_repo(&work);
    for (size, rel, full) in &files {
        let started = std::time::Instant::now();
        select_tree_path(&reload, Path::new(rel), true);
        let editable = reload.editor.view_editable_for_test();
        assert!(!editable, "editable during load size={size} file={rel}");
        wait_complete(&reload);
        assert_eq!(
            reload.editor.buffer_text(),
            *full,
            "buffer at complete {rel}"
        );
        assert!(
            reload.editor.view_editable_for_test(),
            "editable after {rel}"
        );
        eprintln!(
            "R1 size={size} file={rel} open_to_complete_ms={:.1}",
            started.elapsed().as_secs_f64() * 1000.0
        );
    }
}

fn step_then_type(reload: &HistoryReload, rel: &str, chunks: i64) {
    workdir::reset_stream_gates();
    workdir::set_stream_step(chunks);
    // 300 KiB is one 256 KiB chunk, so two releases would already be Done.
    workdir::set_stream_chunk_bytes(64 * KIB);
    select_tree_path(reload, Path::new(rel), true);
    if chunks > 0 {
        let need = chunks as usize;
        crate::test_support::pump_until("released chunks", || {
            editor::EditorPane::stream_delivered_for_test() >= need
        });
    }
    reload.editor.type_at_cursor_for_test(MARK);
    assert!(
        loading(reload) && !reload.editor.buffer_text().contains(MARK),
        "keystroke landed phase={:?} editable={}",
        phase(reload),
        reload.editor.view_editable_for_test()
    );
    assert!(
        !reload.editor.autosave_pending_for_test(),
        "autosave armed during load"
    );
}

fn finish_clean(reload: &HistoryReload, work: &Path, rel: &str, full: &str) {
    workdir::set_stream_step(-1);
    workdir::set_stream_hold(false);
    wait_complete(reload);
    assert_eq!(disk(work, rel), *full, "disk truncated {rel}");
    assert!(!disk(work, rel).contains(MARK), "mark on disk {rel}");
    assert_eq!(reload.editor.buffer_text(), *full);
}

#[gtk::test]
fn r2_autosave_cannot_cut_a_loading_file() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let sizes = [300 * KIB, 1024 * KIB];
    let steps = [0i64, 1, 2];
    for &size in &sizes {
        for &step in &steps {
            let rel = format!("r2_{size}_{step}.txt");
            write_file(&work, &rel, &big_text(size));
        }
    }
    let reload = open_repo(&work);
    for &size in &sizes {
        for &step in &steps {
            let rel = format!("r2_{size}_{step}.txt");
            let full = big_text(size);
            editor::EditorPane::reset_stream_counts_for_test();
            step_then_type(&reload, &rel, step);
            finish_clean(&reload, &work, &rel, &full);
        }
    }
}

#[gtk::test]
fn r3_watch_write_cannot_cut_a_loading_file() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let reload = open_repo(&work);
    let rel = "r3_watch.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(
        reload.editor.buffer_text().len() < full.len(),
        "refresh replaced the partial buffer"
    );
    reload.editor.type_at_cursor_for_test(MARK);
    assert!(
        !reload.editor.buffer_text().contains(MARK),
        "keystroke landed"
    );
    assert_eq!(disk(&work, rel), full);
    finish_clean(&reload, &work, rel, &full);
}

#[gtk::test]
fn r4_ctrl_s_during_load_does_not_truncate() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    for &size in &[300 * KIB, 1024 * KIB] {
        write_file(&work, &format!("r4_{size}.txt"), &big_text(size));
    }
    let reload = open_repo(&work);
    for &size in &[300 * KIB, 1024 * KIB] {
        let rel = format!("r4_{size}.txt");
        let full = big_text(size);
        let stamp = mtime(&work, &rel);
        workdir::set_stream_hold(true);
        select_tree_path(&reload, Path::new(&rel), true);
        reload.editor.type_at_cursor_for_test(MARK);
        assert!(
            !reload.editor.buffer_text().contains(MARK),
            "keystroke landed"
        );
        assert!(
            !save_editor_file(&reload),
            "explicit save while loading must be refused"
        );
        assert!(
            reload.last_load_toast.borrow().is_some(),
            "explicit Ctrl+S while loading shows the still-loading toast"
        );
        let toast = toast_of(&reload);
        assert_eq!(
            toast.title().as_deref(),
            Some("Not saved. The file is still loading."),
            "explicit save while loading"
        );
        assert_eq!(toast.timeout(), 4);
        assert_eq!(toast.priority(), adw::ToastPriority::Normal);
        assert_eq!(disk(&work, &rel), full, "Ctrl+S wrote the slice");
        assert_eq!(mtime(&work, &rel), stamp);
        finish_clean(&reload, &work, &rel, &full);
        reload.editor.type_at_cursor_for_test(MARK);
        assert!(save_editor_file(&reload), "edit save");
        let saved = disk(&work, &rel);
        assert!(saved.contains(MARK), "saved edit missing");
        assert_eq!(saved.len(), full.len() + MARK.len());
        select_tree_path(&reload, Path::new("keep.txt"), true);
    }
}

#[gtk::test]
fn r5_leave_during_load_does_not_truncate() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "r5_leave.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    editor::EditorPane::reset_stream_counts_for_test();
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    reload.editor.type_at_cursor_for_test(MARK);
    select_tree_path(&reload, Path::new("keep.txt"), true);
    assert_eq!(
        reload.editor.current_rel().as_deref(),
        Some(Path::new("keep.txt")),
        "leaving the file wrote the slice"
    );
    assert_eq!(disk(&work, rel), full, "leaving the file wrote the slice");
    workdir::set_stream_hold(false);
    crate::test_support::pump_until("workers drained", || crate::jobs::live_workers() == 0);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(!reload.editor.view_editable_for_test(), "reopen editable");
    finish_clean(&reload, &work, rel, &full);
    assert!(reload.editor.view_editable_for_test());
}

#[gtk::test]
fn r6_second_edit_saves_the_full_file() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let cases = ["hold_auto", "step_auto", "hold_save", "done_auto"];
    for name in cases {
        write_file(&work, &format!("r6_{name}.txt"), &big_text(300 * KIB));
    }
    let reload = open_repo(&work);
    for name in cases {
        let rel = format!("r6_{name}.txt");
        let full = big_text(300 * KIB);
        workdir::reset_stream_gates();
        if name.starts_with("hold") {
            workdir::set_stream_hold(true);
        } else if name.starts_with("step") {
            workdir::set_stream_step(1);
        }
        select_tree_path(&reload, Path::new(&rel), true);
        if name.starts_with("step") {
            crate::test_support::pump_until("one chunk", || {
                editor::EditorPane::stream_delivered_for_test() >= 1
            });
        }
        if name != "done_auto" {
            reload.editor.type_at_cursor_for_test(MARK);
            assert!(
                !reload.editor.buffer_text().contains(MARK),
                "keystroke landed"
            );
            if name.ends_with("save") {
                assert!(!save_editor_file(&reload), "explicit save while loading");
            }
            assert!(disk(&work, &rel).len() >= full.len());
            workdir::set_stream_hold(false);
            workdir::set_stream_step(-1);
            wait_complete(&reload);
        } else {
            wait_complete(&reload);
        }
        assert!(
            disk(&work, &rel).len() >= full.len(),
            "disk shorter than full"
        );
        reload.editor.type_at_cursor_for_test(SECOND);
        crate::test_support::pump_until_for(
            || format!("second save {}", disk(&work, &rel).len()),
            30_000,
            || disk(&work, &rel).contains(SECOND),
        );
        let saved = disk(&work, &rel);
        assert!(saved.len() >= full.len(), "edit lost after late swap");
        assert!(saved.contains(SECOND));
        assert_eq!(reload.editor.buffer_text(), saved);
        select_tree_path(&reload, Path::new("keep.txt"), true);
    }
}

fn seed_undo(work: &Path, rel: &str, size: usize) -> String {
    let full = big_text(size);
    write_file(work, rel, &full);
    let reload = open_repo(work);
    select_tree_path(&reload, Path::new(rel), true);
    if size > workdir::FIRST_CHUNK_BYTES {
        wait_complete(&reload);
    }
    reload.editor.type_at_cursor_for_test("alpha ");
    settle_edit(&reload, work, rel);
    select_tree_path(&reload, Path::new("keep.txt"), true);
    assert!(undo_has(work, rel), "session 1 stored no undo for {rel}");
    disk(work, rel)
}

#[gtk::test]
fn r7_reopen_keeps_undo_for_a_streamed_file() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    for (size, label) in [(40 * KIB, "40"), (150 * KIB, "150"), (250 * KIB, "250")] {
        let (_tmp, work) = new_work();
        let rel = format!("r7_{label}.txt");
        let saved = seed_undo(&work, &rel, size);
        let reload = open_repo(&work);
        if size > workdir::FIRST_CHUNK_BYTES {
            workdir::set_stream_hold(true);
        }
        select_tree_path(&reload, Path::new(&rel), true);
        assert!(
            undo_has(&work, &rel),
            "undo.json entry deleted on reopen ({} bytes)",
            saved.len()
        );
        workdir::set_stream_hold(false);
        if size > workdir::FIRST_CHUNK_BYTES {
            wait_complete(&reload);
        }
        assert_eq!(reload.editor.buffer_text(), saved);
        assert!(reload.editor.can_undo(), "can_undo after reopen {label}");
        assert!(undo_has(&work, &rel), "record dropped at complete {label}");
    }
}

#[gtk::test]
fn r8_watch_then_ctrl_s_keeps_the_full_file() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let reload = open_repo(&work);
    let rel = "r8_guard.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    reload.editor.type_at_cursor_for_test(MARK);
    assert!(
        !reload.editor.buffer_text().contains(MARK),
        "keystroke landed"
    );
    finish_clean(&reload, &work, rel, &full);
    assert!(save_editor_file(&reload));
    assert_eq!(disk(&work, rel), full);
    assert!(!disk(&work, rel).contains(MARK));
}

#[gtk::test]
fn s1_progress_is_monotonic() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s1_prog.txt";
    let full = big_text(1024 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    workdir::set_stream_chunk_bytes(64 * KIB);
    workdir::set_stream_step(0);
    editor::EditorPane::reset_stream_counts_for_test();
    select_tree_path(&reload, Path::new(rel), true);
    let sink = editor::LoadSink::Editor;
    let mut previous = reload.editor.load_fraction_for_test(sink);
    assert!(previous.is_some(), "no indicator");
    let mut guard = 0;
    while loading(&reload) {
        guard += 1;
        assert!(guard < 64, "too many chunks");
        let before = editor::EditorPane::stream_delivered_for_test();
        workdir::release_stream_steps(1);
        crate::test_support::pump_until("next chunk or done", || {
            editor::EditorPane::stream_delivered_for_test() > before || !loading(&reload)
        });
        if !loading(&reload) {
            break;
        }
        let fraction = reload
            .editor
            .load_fraction_for_test(sink)
            .expect("fraction");
        assert!(fraction < 1.0, "fraction hit 1 before complete");
        assert!(fraction + f64::EPSILON >= previous.unwrap_or(0.0));
        let through = reload.editor.bytes_read_for_test(sink) as f64;
        let expect = through / full.len() as f64;
        assert!((fraction - expect).abs() < (64.0 * KIB as f64) / full.len() as f64);
        previous = Some(fraction);
    }
    wait_complete(&reload);
    let done = reload.editor.load_fraction_for_test(sink).expect("final");
    assert!((done - 1.0).abs() < f64::EPSILON);
}

#[gtk::test]
fn s2_editable_only_after_the_last_byte() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s2_edit.txt";
    write_file(&work, rel, &big_text(1024 * KIB));
    let reload = open_repo(&work);
    workdir::set_stream_chunk_bytes(4 * KIB);
    workdir::set_stream_step(0);
    select_tree_path(&reload, Path::new(rel), true);
    let mut guard = 0;
    while loading(&reload) {
        guard += 1;
        assert!(guard < 400, "too many chunks");
        assert!(!reload.editor.view_editable_for_test());
        assert!(reload.editor.cursor_visible_for_test());
        let before = editor::EditorPane::stream_delivered_for_test();
        workdir::release_stream_steps(1);
        crate::test_support::pump_until("chunk", || {
            editor::EditorPane::stream_delivered_for_test() > before || !loading(&reload)
        });
    }
    assert!(reload.editor.view_editable_for_test());
    let frozen = "s2_frozen.txt";
    write_file(&work, frozen, &big_text(300 * KIB));
    workdir::reset_stream_gates();
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(frozen), true);
    reload.editor.set_editing_frozen(true);
    workdir::set_stream_hold(false);
    wait_complete(&reload);
    assert!(
        !reload.editor.view_editable_for_test(),
        "thaw rule made a frozen file editable"
    );
    reload.editor.set_editing_frozen(false);
}

#[gtk::test]
fn s3_select_and_copy_during_load() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s3_copy.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    // 300 KiB minus the 64 KiB head is one 256 KiB chunk. Smaller chunks
    // leave a second append so the end-iter selection can be checked.
    workdir::set_stream_chunk_bytes(4 * KIB);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    let head = reload.editor.buffer_text();
    reload.editor.select_range_for_test(10, 5000);
    reload.editor.copy_clipboard_for_test();
    crate::test_support::pump_until("clipboard", || {
        gtk::gdk::Display::default()
            .and_then(|display| display.clipboard().content())
            .is_some()
    });
    assert_eq!(clipboard_text(), full[10..5000]);
    let selected = reload.editor.selection_offsets_for_test();
    workdir::set_stream_step(0);
    workdir::set_stream_hold(false);
    workdir::release_stream_steps(1);
    crate::test_support::pump_until("one more chunk", || {
        reload.editor.buffer_text().len() > head.len()
    });
    assert_eq!(reload.editor.selection_offsets_for_test(), selected);
    let end = reload.editor.buffer_text().len() as i32;
    reload
        .editor
        .select_range_for_test(end.saturating_sub(20), end);
    let at_end = reload.editor.selection_offsets_for_test();
    workdir::release_stream_steps(1);
    crate::test_support::pump_until("chunk after end selection", || {
        reload.editor.buffer_text().len() > end as usize
    });
    assert_eq!(reload.editor.selection_offsets_for_test(), at_end);
    let prefix = reload.editor.buffer_text();
    reload.editor.select_range_for_test(0, prefix.len() as i32);
    reload.editor.copy_clipboard_for_test();
    crate::test_support::pump_until("select-all clipboard", || {
        gtk::gdk::Display::default()
            .and_then(|display| display.clipboard().content())
            .is_some()
    });
    assert_eq!(clipboard_text(), prefix);
    workdir::set_stream_step(-1);
    wait_complete(&reload);
}

#[gtk::test]
fn s4_new_open_cancels_the_old_stream() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel_a = "s4_a.txt";
    let rel_b = "s4_b.txt";
    let full_b = big_text(300 * KIB);
    write_file(&work, rel_a, &big_text(1024 * KIB));
    write_file(&work, rel_b, &full_b);
    let reload = open_repo(&work);
    editor::EditorPane::reset_stream_counts_for_test();
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel_a), true);
    assert_eq!(editor::EditorPane::stream_delivered_for_test(), 0);
    assert_eq!(editor::EditorPane::stream_dropped_for_test(), 0);
    select_tree_path(&reload, Path::new(rel_b), true);
    workdir::set_stream_hold(false);
    wait_complete(&reload);
    crate::test_support::pump_until("workers drained", || crate::jobs::live_workers() == 0);
    assert_eq!(reload.editor.buffer_text(), full_b);
    let left = "s4_left.txt";
    let right = "s4_right.txt";
    write_file(&work, left, &big_text(300 * KIB));
    write_file(&work, right, &big_text(300 * KIB));
    workdir::set_stream_hold(true);
    show_tree_compare_files(&reload, Path::new(left), Path::new(right));
    assert!(reload.editor.compare_showing());
    select_tree_path(&reload, Path::new("keep.txt"), true);
    assert!(!reload.editor.compare_showing());
    workdir::set_stream_hold(false);
    crate::test_support::pump_until("compare workers drained", || {
        crate::jobs::live_workers() == 0
    });
}

#[gtk::test]
fn s5_chunk_boundaries_round_trip() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let chunk = 4096usize;
    let stream_start = workdir::FIRST_CHUNK_BYTES - 1;
    let mut bytes = vec![b'a'; stream_start];
    bytes.extend_from_slice("é".as_bytes());
    let emoji_at = stream_start + chunk - 1;
    while bytes.len() < emoji_at {
        bytes.push(b'b');
    }
    bytes.extend_from_slice("😀".as_bytes());
    let crlf_at = stream_start + chunk * 2;
    while bytes.len() < crlf_at - 1 {
        bytes.push(b'c');
    }
    bytes.push(b'\r');
    bytes.push(b'\n');
    bytes.extend_from_slice(b"tail\n");
    let rel = "s5_bounds.txt";
    std::fs::write(work.join(rel), &bytes).expect("write");
    let reload = open_repo(&work);
    workdir::set_stream_chunk_bytes(chunk);
    select_tree_path(&reload, Path::new(rel), true);
    wait_complete(&reload);
    let text = reload.editor.buffer_text();
    assert_eq!(text.as_bytes(), bytes.as_slice());
    let newlines = bytes.iter().filter(|byte| **byte == b'\n').count();
    assert_eq!(reload.editor.live_line_count_for_test(), newlines + 1);
}

struct ToolbarTheme {
    _css: crate::test_support::ScopedCssProvider,
    manager: adw::StyleManager,
    previous: adw::ColorScheme,
}

impl Drop for ToolbarTheme {
    fn drop(&mut self) {
        self.manager.set_color_scheme(self.previous);
    }
}

fn install_toolbar_theme() -> ToolbarTheme {
    let css = crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS);
    let manager = adw::StyleManager::default();
    let previous = manager.color_scheme();
    manager.set_color_scheme(crate::theme::color_scheme_for_variant(
        &crate::settings::style_variant(None),
    ));
    ToolbarTheme {
        _css: css,
        manager,
        previous,
    }
}

#[gtk::test]
fn stream_toolbar_theme_does_not_leak() {
    use adw::prelude::*;

    struct RestoreScheme(adw::StyleManager, adw::ColorScheme);
    impl Drop for RestoreScheme {
        fn drop(&mut self) {
            self.0.set_color_scheme(self.1);
        }
    }

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let manager = adw::StyleManager::default();
    let previous = manager.color_scheme();
    let _restore = RestoreScheme(manager.clone(), previous);
    manager.set_color_scheme(adw::ColorScheme::ForceDark);
    let widget = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    widget.add_css_class("md-index-toggle-sizer");
    let window = gtk::Window::new();
    window.set_child(Some(&widget));
    let window = crate::test_support::TestWindow::adopt(window);
    window.present();
    crate::test_support::pump_until("theme probe is mapped", || widget.is_mapped());
    let baseline = widget.measure(gtk::Orientation::Horizontal, -1).0;
    {
        let _theme = install_toolbar_theme();
        crate::test_support::pump_until("toolbar theme is applied", || {
            widget.measure(gtk::Orientation::Horizontal, -1).0 == 38
        });
        assert_eq!(manager.color_scheme(), adw::ColorScheme::Default);
    }
    let updated = std::rc::Rc::new(std::cell::Cell::new(false));
    let frame = updated.clone();
    window.add_tick_callback(move |_, _| {
        frame.set(true);
        gtk::glib::ControlFlow::Break
    });
    window.queue_draw();
    crate::test_support::pump_until("theme removal is rendered", || updated.get());
    let after = widget.measure(gtk::Orientation::Horizontal, -1).0;
    let scheme = manager.color_scheme();
    assert_eq!(after, baseline, "toolbar theme CSS leaked");
    assert_eq!(scheme, adw::ColorScheme::ForceDark, "color scheme leaked");
}

#[gtk::test]
fn s6_toolbar_bar_is_an_overlay() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s6_bar.txt";
    write_file(&work, rel, &big_text(300 * KIB));
    let reload = open_repo(&work);
    let _theme = install_toolbar_theme();
    let window = app_window(&reload);
    window.present();
    select_tree_path(&reload, Path::new("keep.txt"), true);
    crate::test_support::pump_until("editor header up", || {
        reload.editor.header_row_for_test().is_visible()
            && reload.editor.current_rel().as_deref() == Some(Path::new("keep.txt"))
    });
    crate::test_support::layout_now(&window);
    let label = reload.editor.path_label_for_test();
    let host = window.clone().upcast::<gtk::Widget>();
    let idle_header_h = reload.header.height();
    let idle_row_h = reload.editor.header_row_for_test().height();
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("label revealed", || {
        reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
            && reload
                .editor
                .load_label_for_test(editor::LoadSink::Editor)
                .is_some_and(|(text, shown)| shown && text == "Loading (read-only)")
    });
    crate::test_support::layout_now(&window);
    let loading_x = bounds_x(label.upcast_ref(), &host);
    assert_eq!(reload.header.height(), idle_header_h);
    assert_eq!(reload.editor.header_row_for_test().height(), idle_row_h);
    let parent = reload.load_bar.parent().expect("bar parent");
    assert_eq!(parent, reload.header_host.clone().upcast::<gtk::Widget>());
    assert_eq!(
        reload.header_host.child().expect("overlay child"),
        reload.header.clone().upcast::<gtk::Widget>()
    );
    assert!(!reload.load_bar.can_target());
    assert_eq!(reload.load_bar.valign(), gtk::Align::End);
    assert!(
        accessible_name_is(reload.load_bar.upcast_ref(), "Loading file"),
        "progress bar name"
    );
    let bar_h = reload.load_bar.height();
    assert!(bar_h <= 3, "load bar height {bar_h}");
    workdir::set_stream_hold(false);
    wait_complete(&reload);
    crate::test_support::pump_until("label hides when the bar fades", || {
        !reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
    });
    crate::test_support::layout_now(&window);
    assert_eq!(
        bounds_x(label.upcast_ref(), &host),
        loading_x,
        "path start moved when the loading bar disappeared"
    );
    assert_eq!(reload.header.height(), idle_header_h);
    assert!(!reload
        .editor
        .load_label_visible_for_test(editor::LoadSink::Editor));
}

#[gtk::test]
fn s7_fast_load_shows_no_indicator() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    write_file(&work, "s7_fast.txt", &big_text(100 * KIB));
    write_file(&work, "s7_slow.txt", &big_text(300 * KIB));
    write_file(&work, "s7_timer.txt", &big_text(300 * KIB));
    let reload = open_repo(&work);
    assert_eq!(crate::editor::BUSY_FACE_WAIT, Duration::from_millis(300));
    editor::set_reveal_wait_for_test(Some(60_000));
    editor::reset_load_label_visible_seen_for_test();
    let load_label = reload
        .editor
        .load_label_widget_for_test(editor::LoadSink::Editor);
    load_label.set_visible(false);
    load_label.connect_visible_notify(|label| {
        if label.get_visible() {
            editor::note_load_label_visible_for_test();
        }
    });
    select_tree_path(&reload, Path::new("s7_fast.txt"), true);
    let gen = match phase(&reload) {
        editor::LoadPhase::Loading { gen } => gen,
        other => panic!("fast open phase={other:?}"),
    };
    assert!(
        reload.editor.reveal_timer_pending_for_test(),
        "reveal timer missing"
    );
    wait_complete(&reload);
    assert!(
        !reload.editor.reveal_timer_pending_for_test(),
        "reveal timer still pending"
    );
    assert_eq!(reload.editor.max_label_opacity_seen_for_test(), 0.0);
    assert_eq!(reload.editor.max_bar_opacity_seen_for_test(), 0.0);
    assert!(
        !editor::load_label_visible_seen_for_test(),
        "label became visible"
    );
    reload
        .editor
        .reveal_check_for_test(editor::LoadSink::Editor, gen);
    settle_owned_fast_load(&reload);
    assert_eq!(
        reload.editor.max_label_opacity_seen_for_test(),
        0.0,
        "backstop raised the label"
    );
    assert_eq!(
        reload.editor.max_bar_opacity_seen_for_test(),
        0.0,
        "backstop raised the bar"
    );
    assert!(
        !editor::load_label_visible_seen_for_test(),
        "label became visible"
    );
    assert!(!reload
        .editor
        .load_label_visible_for_test(editor::LoadSink::Editor));
    assert_eq!(
        reload.editor.dbg17_sources_for_test(),
        (false, false, false, false, false),
        "dbg17 sources still armed"
    );
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new("s7_slow.txt"), true);
    let gen2 = match phase(&reload) {
        editor::LoadPhase::Loading { gen } => gen,
        other => panic!("held open phase={other:?}"),
    };
    reload
        .editor
        .reveal_check_for_test(editor::LoadSink::Editor, gen2);
    let (text, shown) = reload
        .editor
        .load_label_for_test(editor::LoadSink::Editor)
        .expect("held label");
    assert!(
        shown && text == "Loading (read-only)",
        "held reveal text={text} shown={shown}"
    );
    assert!(
        editor::load_label_visible_seen_for_test(),
        "visible signal fired"
    );
    assert_eq!(reload.editor.max_label_opacity_seen_for_test(), 1.0);
    editor::set_reveal_wait_for_test(None);
    select_tree_path(&reload, Path::new("s7_timer.txt"), true);
    crate::test_support::pump_until("held load reveals", || {
        reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
            && reload
                .editor
                .load_label_for_test(editor::LoadSink::Editor)
                .is_some_and(|(text, shown)| shown && text == "Loading (read-only)")
    });
    workdir::set_stream_hold(false);
    wait_complete(&reload);
}

#[gtk::test]
fn s8_bar_follows_compare_focus() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let left = "s8_left.txt";
    let right = "s8_right.txt";
    write_file(&work, left, &big_text(40 * KIB));
    write_file(&work, right, &big_text(1024 * KIB));
    let reload = open_repo(&work);
    // A status refresh calls show_repository_editor. With no tree picks that
    // paints the empty page and aborts the compare stream.
    reload
        .changes
        .tree_picks
        .replace(vec![PathBuf::from(left), PathBuf::from(right)]);
    reload
        .changes
        .tree_current
        .replace(Some(PathBuf::from(left)));
    workdir::set_stream_hold(true);
    show_tree_compare_files(&reload, Path::new(left), Path::new(right));
    crate::test_support::pump_until_for(
        || {
            format!(
                "right {:?} showing={} page={}",
                reload
                    .editor
                    .load_label_for_test(editor::LoadSink::CompareRight),
                reload.editor.compare_showing(),
                reload.editor.visible_page_for_test()
            )
        },
        5_000,
        || {
            reload.editor.compare_showing()
                && reload
                    .editor
                    .load_label_visible_for_test(editor::LoadSink::CompareRight)
                && reload
                    .editor
                    .load_label_for_test(editor::LoadSink::CompareRight)
                    .is_some_and(|(text, shown)| shown && text == "Loading (read-only)")
        },
    );
    reload.editor.focus_compare_pane_for_test(false);
    assert_eq!(reload.editor.load_bar_for_test().1, 0.0);
    reload.editor.focus_compare_pane_for_test(true);
    assert_eq!(reload.editor.load_bar_for_test().1, 1.0);
    reload.editor.focus_compare_pane_for_test(false);
    assert_eq!(reload.editor.load_bar_for_test().1, 0.0);
    workdir::set_stream_hold(false);
    crate::test_support::pump_until("right finished", || {
        !reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::CompareRight)
            && reload.editor.load_bar_for_test().1 == 0.0
    });
}

#[gtk::test]
fn s9_read_only_lifts_at_fade_start() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s9_fade.txt";
    write_file(&work, rel, &big_text(300 * KIB));
    let reload = open_repo(&work);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("revealed", || reload.editor.load_bar_for_test().1 == 1.0);
    let focused = focus_ptr(&reload);
    *reload.last_load_toast.borrow_mut() = None;
    workdir::set_stream_hold(false);
    crate::test_support::pump_until("fraction filled", || {
        (reload.load_bar.fraction() - 1.0).abs() < 1e-6
    });
    assert!(
        (reload.load_bar.opacity() - 1.0).abs() < 1e-6,
        "fill visible opacity={}",
        reload.load_bar.opacity()
    );
    assert!(
        reload.editor.view_editable_for_test(),
        "editable at complete"
    );
    assert!(
        reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor),
        "label stays up through the fill"
    );
    assert_eq!(focus_ptr(&reload), focused);
    assert!(reload.last_load_toast.borrow().is_none(), "success toast");
}

#[gtk::test]
fn s10_mid_stream_failure_stays_read_only() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s10_fail.txt";
    let full = big_text(1024 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    let stamp = mtime(&work, rel);
    workdir::set_stream_fail_after(2);
    select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("failed", || {
        matches!(phase(&reload), editor::LoadPhase::Failed)
    });
    let text = reload.editor.buffer_text();
    assert!(full.starts_with(&text), "buffer is not a prefix");
    assert!(text.len() > workdir::FIRST_CHUNK_BYTES);
    assert!(text.len() < full.len());
    assert!(!reload.editor.view_editable_for_test());
    assert!(reload.editor.cursor_visible_for_test());
    let toast = toast_of(&reload);
    assert_eq!(
        toast.title().as_deref(),
        Some("Couldn't load the whole file. It's read-only.")
    );
    assert_eq!(toast.timeout(), 0);
    assert_eq!(toast.priority(), adw::ToastPriority::High);
    let (label, shown) = reload
        .editor
        .load_label_for_test(editor::LoadSink::Editor)
        .expect("no indicator");
    assert_eq!(label, "Read-only");
    assert!(shown, "failure label hidden");
    assert_eq!(
        reload
            .editor
            .load_label_tooltip_for_test(editor::LoadSink::Editor),
        "The whole file couldn't load, so it can't be edited"
    );
    toast.dismiss();
    assert!(reload
        .editor
        .load_label_visible_for_test(editor::LoadSink::Editor));
    assert_eq!(reload.editor.load_bar_for_test().1, 0.0);
    reload.editor.type_at_cursor_for_test(MARK);
    let _ = save_editor_file(&reload);
    assert_eq!(disk(&work, rel), full);
    assert!(!disk(&work, rel).contains(MARK));
    assert_eq!(mtime(&work, rel), stamp);
    workdir::reset_stream_gates();
    select_tree_path(&reload, Path::new("keep.txt"), true);
    select_tree_path(&reload, Path::new(rel), true);
    wait_complete(&reload);
    assert!(reload.editor.view_editable_for_test());
    assert_eq!(reload.editor.buffer_text(), full);
}

#[gtk::test]
fn s11_load_does_not_copy_the_buffer() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s11_copies.txt";
    write_file(&work, rel, &big_text(2 * 1024 * KIB - 4 * KIB));
    let reload = open_repo(&work);
    reload.editor.reset_watch_copies_for_test();
    workdir::set_stream_chunk_bytes(4 * KIB);
    select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until_for(
        || format!("s11 copies={}", reload.editor.watch_copies_for_test()),
        30_000,
        || {
            assert_eq!(reload.editor.watch_copies_for_test(), 0);
            assert!(!reload.editor.autosave_pending_for_test());
            !loading(&reload)
        },
    );
    assert_eq!(reload.editor.watch_copies_for_test(), 0);
}

#[gtk::test]
fn s12_save_refusals() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s12_save.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    write_file(&work, "s12_small.txt", "small\n");
    let reload = open_repo(&work);
    let stamp = mtime(&work, rel);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    *reload.last_load_toast.borrow_mut() = None;
    assert!(!save_editor_file(&reload), "explicit save while loading");
    assert_eq!(mtime(&work, rel), stamp);
    let early = toast_of(&reload);
    assert_eq!(
        early.title().as_deref(),
        Some("Not saved. The file is still loading.")
    );
    assert_eq!(early.timeout(), 4, "loading refusal is timed");
    assert_eq!(early.priority(), adw::ToastPriority::Normal);
    select_tree_path(&reload, Path::new("keep.txt"), true);
    assert_eq!(
        reload.editor.current_rel().as_deref(),
        Some(Path::new("keep.txt"))
    );
    assert_eq!(disk(&work, rel), full);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    reload.editor.set_buffer_text_for_test("forced\n");
    assert!(!save_editor_file(&reload));
    let toast = toast_of(&reload);
    assert_eq!(
        toast.title().as_deref(),
        Some("Not saved. The file is still loading.")
    );
    assert_eq!(toast.timeout(), 4, "loading refusal is timed");
    assert_eq!(toast.priority(), adw::ToastPriority::Normal);
    let first = toast;
    let replaced = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = std::rc::Rc::clone(&replaced);
    first.connect_dismissed(move |_| flag.set(true));
    assert!(!save_editor_file(&reload), "second explicit save");
    assert!(replaced.get(), "refusal toast replaced");
    let again = toast_of(&reload);
    assert_eq!(again.timeout(), 4);
    assert_eq!(
        again.title().as_deref(),
        Some("Not saved. The file is still loading.")
    );
    assert_eq!(disk(&work, rel), full);
    let failed = open_repo(&work);
    workdir::reset_stream_gates();
    workdir::set_stream_fail_after(0);
    select_tree_path(&failed, Path::new(rel), true);
    crate::test_support::pump_until("failed load", || {
        matches!(phase(&failed), editor::LoadPhase::Failed)
    });
    failed.editor.set_buffer_text_for_test("forced-fail\n");
    assert!(!save_editor_file(&failed));
    let toast = toast_of(&failed);
    assert_eq!(
        toast.title().as_deref(),
        Some("Not saved. The file is read-only.")
    );
    assert_eq!(toast.timeout(), 4, "read-only refusal is timed");
    assert_eq!(toast.priority(), adw::ToastPriority::Normal);
    assert_eq!(disk(&work, rel), full);
}

#[gtk::test]
fn s13_replace_and_undo_during_load() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s13_repl.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    write_file(&work, "s13_small.txt", "alpha beta\n");
    let reload = open_repo(&work);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    let before = reload.editor.buffer_text();
    reload
        .editor
        .drive_replace_for_test("line", "NOPE", editor::ReplaceDrive::All);
    reload
        .editor
        .drive_replace_for_test("line", "NOPE", editor::ReplaceDrive::One);
    reload
        .editor
        .drive_replace_for_test("line", "NOPE", editor::ReplaceDrive::Activate);
    reload.editor.edit_undo();
    assert!(
        reload.editor.buffer_text() == before,
        "replace changed a loading file"
    );
    assert_eq!(disk(&work, rel), full);
    workdir::set_stream_hold(false);
    wait_complete(&reload);
    select_tree_path(&reload, Path::new("s13_small.txt"), true);
    reload.editor.type_at_cursor_for_test("Z");
    let edited = reload.editor.buffer_text();
    reload.editor.set_editing_frozen(true);
    reload.editor.edit_undo();
    reload
        .editor
        .drive_replace_for_test("alpha", "NOPE", editor::ReplaceDrive::All);
    reload
        .editor
        .drive_replace_for_test("alpha", "NOPE", editor::ReplaceDrive::One);
    reload
        .editor
        .drive_replace_for_test("alpha", "NOPE", editor::ReplaceDrive::Activate);
    assert!(
        reload.editor.buffer_text() == edited,
        "replace changed a frozen file"
    );
    assert!(!edited.contains("NOPE"));
    reload.editor.set_editing_frozen(false);
}

#[gtk::test]
fn s14_flush_during_load_keeps_undo() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s14_undo.txt";
    let saved = seed_undo(&work, rel, 150 * KIB);
    let reload = open_repo(&work);
    editor::reset_reveal_remove_count_for_test();
    // Hold the reveal off the wall clock so the cancel below is the removal.
    editor::set_reveal_wait_for_test(Some(60_000));
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    select_tree_path(&reload, Path::new("keep.txt"), true);
    assert_eq!(
        editor::reveal_remove_count_for_test(),
        1,
        "reveal timer removed once"
    );
    editor::set_reveal_wait_for_test(None);
    reload.editor.type_at_cursor_for_test("note ");
    assert!(save_editor_file(&reload));
    assert!(undo_has(&work, rel), "flush dropped the loading record");
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    crate::test_support::pump_until("reload revealed", || {
        reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
    });
    workdir::set_stream_hold(false);
    wait_complete(&reload);
    assert_eq!(reload.editor.buffer_text(), saved);
    assert!(reload.editor.can_undo());
}

#[gtk::test]
fn s15_oversize_mid_read() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s15_grow.txt";
    write_file(&work, rel, &big_text(300 * KIB));
    let control = "s15_control.txt";
    let grown = vec![b'z'; (workdir::EDITOR_TEXT_MAX as usize) + 4096];
    std::fs::write(work.join(control), &grown).expect("control");
    let reload = open_repo(&work);
    select_tree_path(&reload, Path::new(control), true);
    assert_eq!(reload.editor.visible_page_for_test(), "binary");
    assert!(!reload.editor.view_editable_for_test());
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(loading(&reload));
    std::fs::write(work.join(rel), &grown).expect("grow");
    workdir::set_stream_hold(false);
    crate::test_support::pump_until("too large page", || {
        reload.editor.visible_page_for_test() == "binary"
    });
    assert_eq!(
        std::fs::metadata(work.join(rel)).expect("meta").len(),
        grown.len() as u64
    );
    assert!(!reload.editor.view_editable_for_test());
}

#[gtk::test]
fn s16_disk_change_during_load() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s16_change.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    let mut changed = full.clone().into_bytes();
    let at = changed.len() - 8;
    changed[at] = b'Q';
    std::fs::write(work.join(rel), &changed).expect("rewrite");
    workdir::set_stream_hold(false);
    let expect = String::from_utf8(changed).expect("utf8");
    crate::test_support::pump_until_for(
        || format!("adopted {}", reload.editor.buffer_text().len()),
        30_000,
        || {
            matches!(phase(&reload), editor::LoadPhase::Complete)
                && reload.editor.buffer_text() == expect
                && !reload.editor.is_dirty()
                && reload.editor.view_editable_for_test()
        },
    );
    assert!(reload.editor.view_editable_for_test());
}

#[gtk::test]
fn s17_pending_scroll_after_complete() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s17_scroll.txt";
    let full = big_text(1024 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    let window = app_window(&reload);
    window.present();
    crate::test_support::layout_now(&window);
    let place = (f64::from(workdir::SCROLL_PLACE_MAX) * 0.70).round() as u32;
    workdir::set_stream_hold(true);
    reload.editor.queue_scroll_place(place, 0);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(reload.editor.scroll_place_pending_for_test() || loading(&reload));
    workdir::set_stream_hold(false);
    crate::test_support::pump_until_for(
        || "scroll settled".into(),
        30_000,
        || {
            matches!(phase(&reload), editor::LoadPhase::Complete)
                && !reload.editor.scroll_place_pending_for_test()
        },
    );
    crate::test_support::layout_now(&window);
    let (value, upper, page) = reload.editor.scroll_metrics_for_test();
    let target = workdir::scroll_value(place, upper, page);
    let lines = full.matches('\n').count().max(1) as f64;
    let line_px = ((upper - page).max(1.0)) / lines;
    assert!(
        (value - target).abs() <= line_px.max(1.0),
        "scroll value={value} target={target} upper={upper} page={page}"
    );
}

#[gtk::test]
fn s18_small_file_control() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s18_small.txt";
    let full = big_text(40 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    editor::reset_load_label_visible_seen_for_test();
    let load_label = reload
        .editor
        .load_label_widget_for_test(editor::LoadSink::Editor);
    load_label.set_visible(false);
    load_label.connect_visible_notify(|label| {
        if label.get_visible() {
            editor::note_load_label_visible_for_test();
        }
    });
    select_tree_path(&reload, Path::new(rel), true);
    assert!(reload.editor.view_editable_for_test());
    assert_eq!(reload.editor.max_label_opacity_seen_for_test(), 0.0);
    assert_eq!(reload.editor.max_bar_opacity_seen_for_test(), 0.0);
    assert!(
        !editor::load_label_visible_seen_for_test(),
        "label became visible"
    );
    reload.editor.type_at_cursor_for_test(MARK);
    crate::test_support::pump_until_for(
        || format!("small autosave {}", disk(&work, rel).len()),
        30_000,
        || disk(&work, rel).len() == full.len() + MARK.len(),
    );
    select_tree_path(&reload, Path::new("keep.txt"), true);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(reload.editor.can_undo());
    assert_eq!(reload.editor.max_label_opacity_seen_for_test(), 0.0);
    assert!(
        !editor::load_label_visible_seen_for_test(),
        "label became visible"
    );
}

#[gtk::test]
fn s19_reselect_same_loading_file_finishes() {
    let _windows = crate::test_support::window_permit();
    let _gates = GateGuard::arm();
    let (_tmp, work) = new_work();
    let rel = "s19_same.txt";
    let full = big_text(300 * KIB);
    write_file(&work, rel, &full);
    let reload = open_repo(&work);
    workdir::set_stream_hold(true);
    select_tree_path(&reload, Path::new(rel), true);
    assert!(loading(&reload), "first open not loading");
    let partial = reload.editor.buffer_text().len();
    select_tree_path(&reload, Path::new(rel), true);
    assert!(loading(&reload), "reselect left the load");
    assert_eq!(
        reload.editor.buffer_text().len(),
        partial,
        "reselect replaced the partial buffer"
    );
    workdir::set_stream_hold(false);
    let done = crate::test_support::try_pump_until_for(5_000, || {
        matches!(phase(&reload), editor::LoadPhase::Complete)
            && reload.editor.view_editable_for_test()
            && reload.editor.buffer_text() == full
    });
    assert!(
        done,
        "reselect stuck: phase={:?} editable={} len={} of {} label_visible={}",
        phase(&reload),
        reload.editor.view_editable_for_test(),
        reload.editor.buffer_text().len(),
        full.len(),
        reload
            .editor
            .load_label_visible_for_test(editor::LoadSink::Editor)
    );
}
