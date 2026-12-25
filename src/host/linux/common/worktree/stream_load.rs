//! Streaming load for a file that is larger than the first painted head.
//!
//! The head is painted on the main thread. The rest arrives one chunk at a
//! time. The view stays read-only until the last byte is in.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::glib;
#[cfg(test)]
use gtk::prelude::{ButtonExt, EntryExt};
use gtk::prelude::{TextBufferExt, TextViewExt, WidgetExt};
#[cfg(test)]
use sourceview5::prelude::SearchSettingsExt;

use crate::jobs::{JobHandle, JobRunner, StreamSpawn};
use crate::workdir::{self, StreamFail, StreamMsg};

use super::BUSY_FACE_WAIT;

// Tests use the production wait unless a test sets another wait.
#[cfg(test)]
thread_local! {
    static REVEAL_WAIT_MS: Cell<u64> = const { Cell::new(300) };
    static REVEAL_SOURCE_IDS: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    static REVEAL_REMOVE_COUNT: Cell<u32> = const { Cell::new(0) };
    static LABEL_VISIBLE_SEEN: Cell<bool> = const { Cell::new(false) };
    static TRACK_PANES: Cell<bool> = const { Cell::new(false) };
    static TRACKED_PANES: RefCell<Vec<super::EditorPane>> = const { RefCell::new(Vec::new()) };
}

fn reveal_wait() -> Duration {
    #[cfg(test)]
    {
        Duration::from_millis(REVEAL_WAIT_MS.with(Cell::get))
    }
    #[cfg(not(test))]
    {
        BUSY_FACE_WAIT
    }
}

/// Replace the busy-face wait. `None` restores [`BUSY_FACE_WAIT`].
#[cfg(test)]
pub(crate) fn set_reveal_wait_for_test(millis: Option<u64>) {
    let fallback = u64::try_from(BUSY_FACE_WAIT.as_millis()).unwrap_or(300);
    REVEAL_WAIT_MS.with(|slot| slot.set(millis.unwrap_or(fallback)));
}

#[cfg(test)]
fn note_reveal_source(raw: u32) {
    REVEAL_SOURCE_IDS.with(|ids| ids.borrow_mut().push(raw));
}

#[cfg(test)]
fn reveal_source_alive(raw: u32) -> bool {
    unsafe {
        let ctx = glib::ffi::g_main_context_default();
        !glib::ffi::g_main_context_find_source_by_id(ctx, raw).is_null()
    }
}

/// Remember panes created while a stream test is running.
#[cfg(test)]
pub(crate) fn set_track_panes_for_test(on: bool) {
    TRACK_PANES.with(|flag| flag.set(on));
}

/// Keep a clone so test cleanup can abort streams through the pane.
#[cfg(test)]
pub(crate) fn note_tracked_pane(pane: &super::EditorPane) {
    if TRACK_PANES.with(Cell::get) {
        TRACKED_PANES.with(|panes| panes.borrow_mut().push(pane.clone()));
    }
}

/// Abort every pane this test tracked. Uses [`EditorPane::abort_all_streams`].
#[cfg(test)]
pub(crate) fn abort_tracked_panes_for_test() {
    let panes = TRACKED_PANES.with(|panes| std::mem::take(&mut *panes.borrow_mut()));
    for pane in panes {
        pane.abort_all_streams();
    }
    set_track_panes_for_test(false);
}

/// How many reveal sources [`cancel_reveal_timer`] has removed.
#[cfg(test)]
pub(crate) fn reveal_remove_count_for_test() -> u32 {
    REVEAL_REMOVE_COUNT.with(Cell::get)
}

/// Zero the reveal-remove counter.
#[cfg(test)]
pub(crate) fn reset_reveal_remove_count_for_test() {
    REVEAL_REMOVE_COUNT.with(|count| count.set(0));
}

#[cfg(test)]
pub(crate) fn note_load_label_visible_for_test() {
    LABEL_VISIBLE_SEEN.with(|seen| seen.set(true));
}

#[cfg(test)]
pub(crate) fn load_label_visible_seen_for_test() -> bool {
    LABEL_VISIBLE_SEEN.with(Cell::get)
}

#[cfg(test)]
pub(crate) fn reset_load_label_visible_seen_for_test() {
    LABEL_VISIBLE_SEEN.with(|seen| seen.set(false));
}

const FADE_MS: u32 = 160;
const FILL_HOLD: Duration = Duration::from_millis(100);
const FRACTION_GAP: Duration = Duration::from_millis(100);
const LOADING_TEXT: &str = "Loading (read-only)";
const FAILED_TEXT: &str = "Read-only";
const LOADING_TIP: &str = "Editable once the whole file loads";
const FAILED_TIP: &str = "The whole file couldn't load, so it can't be edited";
const TOAST_FAIL: &str = "Couldn't load the whole file. It's read-only.";

/// Where a stream paints.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadSink {
    Editor,
    CompareLeft,
    CompareRight,
}

impl LoadSink {
    fn index(self) -> usize {
        match self {
            Self::Editor => 0,
            Self::CompareLeft => 1,
            Self::CompareRight => 2,
        }
    }

    fn key(self) -> &'static str {
        match self {
            Self::Editor => "stream-editor",
            Self::CompareLeft => "stream-compare-left",
            Self::CompareRight => "stream-compare-right",
        }
    }

    fn is_right(self) -> bool {
        matches!(self, Self::CompareRight)
    }
}

/// How far an open file's bytes have come in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LoadPhase {
    Complete,
    Loading { gen: u64 },
    Failed,
}

/// What `save_editor_file` should do with a loading or failed buffer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SaveLoadGuard {
    Write,
    StillLoading,
    ReadOnly,
}

/// Identity of a stream reserved before the paint.
#[derive(Clone, Copy, Debug)]
pub(crate) struct StreamTicket {
    pub(super) gen: u64,
    pub(super) size: u64,
    pub(super) head_bytes: u64,
}

struct SinkSlot {
    phase: LoadPhase,
    gen: u64,
    bytes_read: u64,
    size: u64,
    streamed: String,
    rel: Option<PathBuf>,
    workdir: Option<PathBuf>,
    reveal: Option<glib::SourceId>,
    hold: Option<glib::SourceId>,
    fade: Option<adw::TimedAnimation>,
    fade_gen: u64,
    fade_running: bool,
    hold_fill: bool,
    bar_opacity: f64,
    last_paint: Option<Instant>,
    fraction: f64,
    bar_target: f64,
    label_opacity: f64,
    max_label_opacity: f64,
    max_bar_opacity: f64,
    pending_scroll: Option<(u32, u32)>,
    handle: Option<JobHandle>,
    cancel: Option<Arc<AtomicBool>>,
    revealed: bool,
    saw_terminal: bool,
    head_bytes: u64,
    start_mtime: Option<SystemTime>,
    armed: bool,
}

impl Default for SinkSlot {
    fn default() -> Self {
        Self {
            phase: LoadPhase::Complete,
            gen: 0,
            bytes_read: 0,
            size: 0,
            streamed: String::new(),
            rel: None,
            workdir: None,
            reveal: None,
            hold: None,
            fade: None,
            fade_gen: 0,
            fade_running: false,
            hold_fill: false,
            bar_opacity: 0.0,
            last_paint: None,
            fraction: 0.0,
            bar_target: 0.0,
            label_opacity: 0.0,
            max_label_opacity: 0.0,
            max_bar_opacity: 0.0,
            pending_scroll: None,
            handle: None,
            cancel: None,
            revealed: false,
            saw_terminal: false,
            head_bytes: 0,
            start_mtime: None,
            armed: false,
        }
    }
}

pub(super) struct LoadMachine {
    slots: RefCell<[SinkSlot; 3]>,
    seq: Cell<u64>,
    jobs: JobRunner,
    pending_editor: Cell<Option<StreamTicket>>,
    pending_sizes: Cell<Option<(Option<u64>, Option<u64>)>>,
}

impl LoadMachine {
    pub(super) fn new() -> Self {
        Self {
            slots: RefCell::new([
                SinkSlot::default(),
                SinkSlot::default(),
                SinkSlot::default(),
            ]),
            seq: Cell::new(0),
            jobs: JobRunner::new(),
            pending_editor: Cell::new(None),
            pending_sizes: Cell::new(None),
        }
    }
}

impl super::EditorPane {
    pub(crate) fn connect_load_indicator(&self, f: impl Fn(Option<(f64, f64)>) + 'static) {
        *self.on_load_indicator.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_stream_toast(&self, f: impl Fn(String, bool) + 'static) {
        *self.on_stream_toast.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_stream_rejected(&self, f: impl Fn(PathBuf, bool) + 'static) {
        *self.on_stream_rejected.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn connect_stream_refresh(&self, f: impl Fn() + 'static) {
        *self.on_stream_refresh.borrow_mut() = Some(Rc::new(f));
    }

    pub(crate) fn note_compare_sizes(&self, left: Option<u64>, right: Option<u64>) {
        self.loads.pending_sizes.set(Some((left, right)));
    }

    pub(super) fn take_compare_sizes(&self) -> Option<(Option<u64>, Option<u64>)> {
        self.loads.pending_sizes.take()
    }

    pub(crate) fn begin_editor_stream(
        &self,
        rel: &Path,
        workdir: &Path,
        size: u64,
        head_bytes: u64,
    ) -> StreamTicket {
        let ticket = self.begin_sink(LoadSink::Editor, rel, workdir, size, head_bytes);
        self.loads.pending_editor.set(Some(ticket));
        ticket
    }

    pub(super) fn take_editor_stream(&self) -> Option<StreamTicket> {
        self.loads.pending_editor.take()
    }

    pub(crate) fn begin_compare_stream(
        &self,
        sink: LoadSink,
        rel: &Path,
        workdir: &Path,
        size: u64,
        head_bytes: u64,
    ) -> StreamTicket {
        self.begin_sink(sink, rel, workdir, size, head_bytes)
    }

    pub(crate) fn cancel_editor_stream(&self) {
        self.cancel_load_sink(LoadSink::Editor);
    }

    pub(crate) fn cancel_load_sink(&self, sink: LoadSink) {
        if sink == LoadSink::Editor {
            self.loads.pending_editor.set(None);
        }
        self.abort_sink(sink);
    }

    pub(crate) fn launch_stream(&self, sink: LoadSink, path: PathBuf, ticket: StreamTicket) {
        let cancel = {
            let slots = self.loads.slots.borrow();
            let slot = &slots[sink.index()];
            if slot.gen != ticket.gen {
                return;
            }
            slot.cancel.clone()
        };
        let Some(cancel) = cancel else {
            return;
        };
        let head = ticket.head_bytes;
        let cancel_work = Arc::clone(&cancel);
        let pane = self.clone();
        let pane_end = self.clone();
        let gen = ticket.gen;
        let handle = self.loads.jobs.spawn_stream(
            sink.key(),
            cancel,
            StreamSpawn {
                work: move |tx| {
                    workdir::read_file_stream(&path, head, &cancel_work, &tx);
                },
                on_msg: move |msg| pane.on_stream_msg(sink, gen, msg),
                on_end: move |clean| pane_end.on_stream_end(sink, gen, clean),
                _msg: std::marker::PhantomData,
            },
        );
        let mut slots = self.loads.slots.borrow_mut();
        let slot = &mut slots[sink.index()];
        if slot.gen == ticket.gen {
            slot.handle = Some(handle);
        }
    }

    pub(super) fn abort_all_streams(&self) {
        self.abort_sink(LoadSink::Editor);
        self.abort_sink(LoadSink::CompareLeft);
        self.abort_sink(LoadSink::CompareRight);
    }

    pub(super) fn abort_compare_streams(&self) {
        self.abort_sink(LoadSink::CompareLeft);
        self.abort_sink(LoadSink::CompareRight);
    }

    pub(super) fn remember_stream_head(&self, text: &str) {
        let mut slots = self.loads.slots.borrow_mut();
        let slot = &mut slots[LoadSink::Editor.index()];
        if matches!(slot.phase, LoadPhase::Loading { .. }) && slot.streamed.is_empty() {
            slot.streamed.push_str(text);
        }
    }

    pub(super) fn blocks_edit(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        self.phase_of(&rel)
            .is_some_and(|phase| matches!(phase, LoadPhase::Loading { .. } | LoadPhase::Failed))
    }

    /// Loading or failed, and the user has not forced an edit in.
    pub(crate) fn load_is_clean_partial(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        let map = self.undo_files.borrow();
        let Some(entry) = map.get(&rel) else {
            return false;
        };
        matches!(entry.load, LoadPhase::Loading { .. } | LoadPhase::Failed)
            && !entry.user_edit_during_load
    }

    /// `true` when this change happened while the file was not fully loaded.
    pub(super) fn mark_user_edit_during_load(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        let mut map = self.undo_files.borrow_mut();
        let Some(entry) = map.get_mut(&rel) else {
            return false;
        };
        if matches!(entry.load, LoadPhase::Loading { .. } | LoadPhase::Failed) {
            entry.user_edit_during_load = true;
            true
        } else {
            false
        }
    }

    pub(crate) fn load_blocks_refresh(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        // A failed stream stays partial and read-only. A status refresh must
        // not replace that buffer with the whole file.
        matches!(
            self.phase_of(&rel),
            Some(LoadPhase::Loading { .. } | LoadPhase::Failed)
        )
    }

    pub(super) fn compare_side_streaming(&self, right: bool) -> bool {
        let sink = if right {
            LoadSink::CompareRight
        } else {
            LoadSink::CompareLeft
        };
        let slots = self.loads.slots.borrow();
        matches!(slots[sink.index()].phase, LoadPhase::Loading { .. })
    }

    pub(crate) fn save_load_guard(&self) -> SaveLoadGuard {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return SaveLoadGuard::Write;
        };
        let map = self.undo_files.borrow();
        let Some(entry) = map.get(&rel) else {
            return SaveLoadGuard::Write;
        };
        match entry.load {
            LoadPhase::Complete => SaveLoadGuard::Write,
            LoadPhase::Loading { .. } => SaveLoadGuard::StillLoading,
            LoadPhase::Failed => SaveLoadGuard::ReadOnly,
        }
    }

    pub(super) fn entry_skips_flush(load: LoadPhase) -> bool {
        matches!(load, LoadPhase::Loading { .. } | LoadPhase::Failed)
    }

    pub(super) fn set_view_loading(&self, on: bool) {
        if !on && self.editing_frozen.get() {
            self.set_editable_view(false);
            return;
        }
        let editable = !on && !self.editing_frozen.get();
        self.view.set_editable(editable);
        self.view.set_cursor_visible(true);
        self.sync_file_actions();
    }

    pub(super) fn stash_stream_scroll(&self, place: Option<(u32, u32)>) {
        let Some(place) = place else {
            return;
        };
        if place.0 == 0 && place.1 == 0 {
            return;
        }
        self.loads.slots.borrow_mut()[LoadSink::Editor.index()].pending_scroll = Some(place);
        self.scroll_apply_pending.set(true);
    }

    pub(super) fn phase_for_new_entry(&self, ticket: Option<StreamTicket>) -> LoadPhase {
        match ticket {
            Some(ticket) => LoadPhase::Loading { gen: ticket.gen },
            None => LoadPhase::Complete,
        }
    }

    fn begin_sink(
        &self,
        sink: LoadSink,
        rel: &Path,
        workdir: &Path,
        size: u64,
        head_bytes: u64,
    ) -> StreamTicket {
        self.abort_sink(sink);
        let gen = self.loads.seq.get().wrapping_add(1).max(1);
        self.loads.seq.set(gen);
        let cancel = Arc::new(AtomicBool::new(false));
        let fraction = if size == 0 {
            0.0
        } else {
            (head_bytes as f64 / size as f64).clamp(0.0, 0.999)
        };
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            slot.phase = LoadPhase::Loading { gen };
            slot.gen = gen;
            slot.bytes_read = head_bytes;
            slot.size = size;
            slot.streamed.clear();
            slot.rel = Some(rel.to_path_buf());
            slot.workdir = Some(workdir.to_path_buf());
            slot.fraction = fraction;
            slot.bar_target = 0.0;
            slot.bar_opacity = 0.0;
            slot.hold_fill = false;
            slot.label_opacity = 0.0;
            slot.pending_scroll = None;
            slot.cancel = Some(cancel);
            slot.revealed = false;
            slot.saw_terminal = false;
            slot.head_bytes = head_bytes;
            slot.start_mtime = None;
            slot.armed = true;
            slot.fade_running = false;
            slot.last_paint = None;
        }
        self.arm_reveal(sink, gen);
        self.paint_label(sink);
        StreamTicket {
            gen,
            size,
            head_bytes,
        }
    }

    fn abort_sink(&self, sink: LoadSink) {
        let handle = {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            Self::cancel_reveal_timer(slot);
            Self::cancel_hold_timer(slot);
            if let Some(anim) = slot.fade.take() {
                anim.pause();
            }
            if let Some(flag) = slot.cancel.take() {
                flag.store(true, Ordering::SeqCst);
            }
            slot.fade_running = false;
            slot.hold_fill = false;
            slot.bar_opacity = 0.0;
            slot.phase = LoadPhase::Complete;
            slot.bar_target = 0.0;
            slot.label_opacity = 0.0;
            slot.revealed = false;
            slot.saw_terminal = true;
            slot.gen = slot.gen.wrapping_add(1);
            slot.handle.take()
        };
        drop(handle);
        self.paint_label(sink);
        self.sync_load_bar();
    }

    fn arm_reveal(&self, sink: LoadSink, gen: u64) {
        {
            let mut slots = self.loads.slots.borrow_mut();
            Self::cancel_reveal_timer(&mut slots[sink.index()]);
        }
        let pane = self.clone();
        let id = glib::timeout_add_local_once(reveal_wait(), move || {
            // The one-shot source dies when this callback returns.
            // Take the id out so a later cancel cannot remove it again.
            // The id is already stale, so it must not be remove()'d.
            pane.loads.slots.borrow_mut()[sink.index()].reveal.take();
            pane.reveal_now(sink, gen);
        });
        #[cfg(test)]
        note_reveal_source(id.as_raw());
        self.loads.slots.borrow_mut()[sink.index()].reveal = Some(id);
    }

    fn reveal_now(&self, sink: LoadSink, gen: u64) {
        let (from, fade_gen) = {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            if slot.gen != gen || !matches!(slot.phase, LoadPhase::Loading { .. }) {
                return;
            }
            slot.revealed = true;
            slot.label_opacity = 1.0;
            slot.max_label_opacity = slot.max_label_opacity.max(1.0);
            if self.focused_sink() == sink {
                slot.bar_target = 1.0;
            }
            slot.fade_gen = slot.fade_gen.wrapping_add(1);
            let fade_gen = slot.fade_gen;
            let from = slot.bar_opacity;
            if let Some(anim) = slot.fade.take() {
                anim.pause();
            }
            (from, fade_gen)
        };
        self.paint_label(sink);
        self.play_bar_fade(sink, fade_gen, from, 1.0, false);
        self.announce_loading(sink);
    }

    fn announce_loading(&self, sink: LoadSink) {
        let label = self.label_for(sink);
        // GTK names this Medium. There is no Polite variant.
        label.announce(
            "Loading, read-only",
            gtk::AccessibleAnnouncementPriority::Medium,
        );
    }

    fn on_stream_msg(&self, sink: LoadSink, gen: u64, msg: StreamMsg) {
        if !self.sink_is(sink, gen) {
            return;
        }
        match msg {
            StreamMsg::Chunk {
                text,
                bytes_through,
            } => {
                self.append_stream_chunk(sink, gen, &text, bytes_through);
            }
            StreamMsg::Done {
                len: _,
                mtime,
                changed,
            } => {
                self.finish_stream_load(sink, gen, mtime, changed);
            }
            StreamMsg::Fail(StreamFail::Io(_)) => self.fail_stream_io(sink, gen),
            StreamMsg::Fail(StreamFail::Binary) => self.fail_stream_kind(sink, gen, true),
            StreamMsg::Fail(StreamFail::NotUtf8 | StreamFail::TooLarge) => {
                self.fail_stream_kind(sink, gen, false);
            }
        }
    }

    fn on_stream_end(&self, sink: LoadSink, gen: u64, _clean: bool) {
        let needs_fail = {
            let slots = self.loads.slots.borrow();
            let slot = &slots[sink.index()];
            slot.gen == gen && matches!(slot.phase, LoadPhase::Loading { .. }) && !slot.saw_terminal
        };
        // A panic, a dropped sender, or a clean end that never sent Done all leave the
        // buffer mid-load. Treat every unfinished generation as a failed read.
        if needs_fail {
            self.fail_stream_io(sink, gen);
        }
    }

    fn sink_is(&self, sink: LoadSink, gen: u64) -> bool {
        let slots = self.loads.slots.borrow();
        let slot = &slots[sink.index()];
        slot.gen == gen
            && matches!(slot.phase, LoadPhase::Loading { gen: slot_gen } if slot_gen == gen)
    }

    fn append_stream_chunk(&self, sink: LoadSink, gen: u64, text: &str, through: u64) {
        if !self.chunk_applies(sink, gen) {
            return;
        }
        if sink != LoadSink::Editor && self.compare_open_pending.get() {
            self.park_compare_stream_chunk(sink, gen, text, through);
            return;
        }
        let buf = self.sink_buffer(sink);
        if sink == LoadSink::Editor {
            self.disk_reload.set(true);
        }
        insert_keeping_end(&buf, text);
        if sink == LoadSink::Editor {
            self.disk_reload.set(false);
        }
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            if slot.gen != gen {
                return;
            }
            slot.streamed.push_str(text);
            slot.bytes_read = through;
            slot.fraction = if slot.size == 0 {
                0.0
            } else {
                (through as f64 / slot.size as f64).clamp(0.0, 0.999)
            };
        }
        self.note_fraction(sink, false);
    }

    /// Keep a compare chunk off the buffer until the open spring has finished.
    fn park_compare_stream_chunk(&self, sink: LoadSink, gen: u64, text: &str, through: u64) {
        let live = {
            let slots = self.loads.slots.borrow();
            slots[sink.index()].gen == gen
        };
        if !live {
            return;
        }
        self.hold_compare_stream_chunk(sink.is_right(), text);
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            if slot.gen != gen {
                return;
            }
            slot.streamed.push_str(text);
            slot.bytes_read = through;
            slot.fraction = if slot.size == 0 {
                0.0
            } else {
                (through as f64 / slot.size as f64).clamp(0.0, 0.999)
            };
        }
        self.note_fraction(sink, false);
    }

    fn chunk_applies(&self, sink: LoadSink, gen: u64) -> bool {
        if !self.sink_is(sink, gen) {
            return false;
        }
        let rel = self.loads.slots.borrow()[sink.index()].rel.clone();
        let Some(rel) = rel else {
            return false;
        };
        if sink == LoadSink::Editor {
            if self.current_rel.borrow().as_deref() != Some(rel.as_path()) {
                return false;
            }
            let map = self.undo_files.borrow();
            let Some(entry) = map.get(&rel) else {
                return false;
            };
            let phase_ok = matches!(entry.load, LoadPhase::Loading { gen: g } if g == gen);
            phase_ok && super::same_buffer(&entry.buf, &self.live())
        } else if !self.compare_showing() {
            false
        } else {
            self.compare_bar_rel(sink.is_right()).as_deref() == Some(rel.as_path())
        }
    }

    fn sink_buffer(&self, sink: LoadSink) -> sourceview5::Buffer {
        match sink {
            LoadSink::Editor => self.live(),
            LoadSink::CompareLeft => self.compare_left_buf.clone(),
            LoadSink::CompareRight => self.compare_right_buf.clone(),
        }
    }

    fn finish_stream_load(&self, sink: LoadSink, gen: u64, mtime: SystemTime, changed: bool) {
        if !self.sink_is(sink, gen) {
            return;
        }
        let (streamed, rel, workdir, pending, size) = {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            slot.saw_terminal = true;
            slot.phase = LoadPhase::Complete;
            slot.fraction = 1.0;
            slot.start_mtime = Some(mtime);
            (
                std::mem::take(&mut slot.streamed),
                slot.rel.clone(),
                slot.workdir.clone(),
                slot.pending_scroll.take(),
                slot.size,
            )
        };
        let revealed = self.loads.slots.borrow()[sink.index()].revealed;
        self.note_fraction(sink, true);
        if revealed {
            self.snap_visible_fill(sink);
        } else {
            self.hide_loading_label(sink);
        }
        if sink == LoadSink::Editor {
            self.finish_editor_text(&rel, workdir.as_deref(), streamed, mtime, pending);
        } else {
            self.finish_compare_text(sink, rel.as_deref(), workdir.as_deref(), &streamed, changed);
        }
        let _ = size;
        if changed && sink == LoadSink::Editor {
            let hook = self.on_stream_refresh.borrow().clone();
            if let Some(hook) = hook {
                hook();
            }
        }
        self.drop_stream_handle(sink);
    }

    fn finish_editor_text(
        &self,
        rel: &Option<PathBuf>,
        workdir: Option<&Path>,
        streamed: String,
        mtime: SystemTime,
        pending: Option<(u32, u32)>,
    ) {
        let Some(rel) = rel else {
            return;
        };
        if self.current_rel.borrow().as_deref() != Some(rel.as_path()) {
            return;
        }
        {
            let mut map = self.undo_files.borrow_mut();
            if let Some(entry) = map.get_mut(rel) {
                entry.floor.clone_from(&streamed);
                entry.original.clone_from(&streamed);
                entry.captured.clone_from(&streamed);
                entry.load = LoadPhase::Complete;
                entry.user_edit_during_load = false;
                entry.mtime = Some(mtime);
            }
        }
        self.original.replace(Some(streamed.clone()));
        self.set_view_loading(false);
        let plan = workdir.and_then(|root| self.take_undo_restore(root, rel, &streamed));
        if let Some(plan) = plan {
            let buf = self.live();
            let saved = self.file_scroll.vadjustment().value();
            let saved_upper = self.file_scroll.vadjustment().upper();
            self.disk_reload.set(true);
            self.history_applying.set(true);
            buf.begin_irreversible_action();
            buf.set_text(&plan.floor);
            buf.end_irreversible_action();
            super::replay_undo_plan(&buf, &plan);
            self.history_applying.set(false);
            self.disk_reload.set(false);
            if let Some(entry) = self.undo_files.borrow_mut().get_mut(rel) {
                entry.floor.clone_from(&plan.floor);
                entry.original.clone_from(&plan.original);
                entry.captured.clone_from(&streamed);
                entry.undo.clone_from(&plan.undo);
                entry.redo.clone_from(&plan.redo);
                entry.load = LoadPhase::Complete;
            }
            self.original.replace(Some(plan.original));
            let gen = self.begin_reload_scroll();
            super::restore_editor_scroll(
                self.file_scroll.downgrade(),
                super::ReloadScroll {
                    value: saved,
                    upper_before: saved_upper,
                    gen,
                    reload_gen: self.reload_scroll_gen.clone(),
                    open_top_gen: self.open_top_gen.clone(),
                },
            );
        }
        if self.preview_visible() {
            self.rebuild_markdown_preview();
        } else if !crate::markdown::paths::is_markdown_path(rel) {
            let bytes = streamed.into_bytes();
            let _opened = self
                .preview_host
                .open(self, rel, Some(&bytes), &bytes, false);
        }
        if let Some((editor, viewer)) = pending {
            self.viewer_ignore.set(2);
            self.schedule_editor_scroll_place(editor);
            if crate::markdown::paths::is_markdown_path(rel) {
                super::schedule_scrolled_place(self.md_nav.md_scroll.clone(), viewer);
            }
            self.clear_scroll_pending_later();
        } else {
            self.scroll_apply_pending.set(false);
        }
        self.sync_dirty();
        self.sync_undo_redo();
        self.sync_file_actions();
    }

    fn finish_compare_text(
        &self,
        sink: LoadSink,
        rel: Option<&Path>,
        workdir: Option<&Path>,
        _streamed: &str,
        changed: bool,
    ) {
        let Some(rel) = rel else {
            return;
        };
        let right = sink.is_right();
        if self.compare_open_pending.get() {
            if changed {
                self.mark_compare_reload(right);
            }
            return;
        }
        self.compare_applying.set(true);
        if changed {
            if let Some(root) = workdir {
                if let Ok(file) = workdir::load_file(root, rel) {
                    if let Some(text) = file.text {
                        let buf = self.sink_buffer(sink);
                        buf.set_text(&text);
                        self.compare_applying.set(false);
                        self.capture_compare_baseline(right);
                        self.apply_compare_side(right);
                        return;
                    }
                }
            }
        }
        self.compare_applying.set(false);
        self.capture_compare_baseline(right);
        self.apply_compare_side(right);
    }

    fn fail_stream_io(&self, sink: LoadSink, gen: u64) {
        if !self.sink_is(sink, gen) {
            return;
        }
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            Self::cancel_reveal_timer(slot);
            slot.saw_terminal = true;
            slot.phase = LoadPhase::Failed;
            slot.label_opacity = 1.0;
            slot.max_label_opacity = slot.max_label_opacity.max(1.0);
            slot.revealed = true;
        }
        if sink == LoadSink::Editor {
            if let Some(rel) = self.current_rel.borrow().clone() {
                if let Some(entry) = self.undo_files.borrow_mut().get_mut(&rel) {
                    entry.load = LoadPhase::Failed;
                }
            }
            self.set_view_loading(true);
        }
        self.paint_failed_label(sink);
        self.start_fade_out(sink);
        self.toast(TOAST_FAIL, true);
        self.drop_stream_handle(sink);
    }

    fn fail_stream_kind(&self, sink: LoadSink, gen: u64, binary: bool) {
        if !self.sink_is(sink, gen) {
            return;
        }
        let rel = self.loads.slots.borrow()[sink.index()].rel.clone();
        {
            let mut slots = self.loads.slots.borrow_mut();
            slots[sink.index()].saw_terminal = true;
        }
        if let Some(rel) = rel.clone() {
            if sink == LoadSink::Editor {
                self.undo_files.borrow_mut().remove(&rel);
            }
        }
        self.abort_sink(sink);
        let Some(rel) = rel else {
            return;
        };
        let hook = self.on_stream_rejected.borrow().clone();
        if let Some(hook) = hook {
            hook(rel, binary);
        }
    }

    fn hide_loading_label(&self, sink: LoadSink) {
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            Self::cancel_reveal_timer(slot);
            slot.label_opacity = 0.0;
            slot.revealed = false;
        }
        self.paint_label(sink);
    }

    fn paint_failed_label(&self, sink: LoadSink) {
        let label = self.label_for(sink);
        label.set_text(FAILED_TEXT);
        label.set_tooltip_text(Some(FAILED_TIP));
        label.set_visible(true);
    }

    /// Paint fraction 1 at full opacity, then hold before the fade-out.
    ///
    /// Read-only lifts in the caller on this same turn. The hold and the
    /// fade do not gate editing.
    fn snap_visible_fill(&self, sink: LoadSink) {
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            slot.fraction = 1.0;
            slot.bar_opacity = 1.0;
            slot.bar_target = 1.0;
            slot.max_bar_opacity = slot.max_bar_opacity.max(1.0);
            slot.hold_fill = true;
            slot.fade_running = false;
            slot.fade_gen = slot.fade_gen.wrapping_add(1);
            if let Some(anim) = slot.fade.take() {
                anim.pause();
            }
        }
        self.publish_bar();
        self.arm_fill_hold(sink);
    }

    fn arm_fill_hold(&self, sink: LoadSink) {
        let gen = self.loads.slots.borrow()[sink.index()].gen;
        {
            let mut slots = self.loads.slots.borrow_mut();
            Self::cancel_hold_timer(&mut slots[sink.index()]);
        }
        let pane = self.clone();
        let id = glib::timeout_add_local_once(FILL_HOLD, move || {
            pane.loads.slots.borrow_mut()[sink.index()].hold.take();
            let current = pane.loads.slots.borrow()[sink.index()].gen;
            if current != gen {
                return;
            }
            pane.hide_loading_label(sink);
            pane.start_fade_out(sink);
        });
        self.loads.slots.borrow_mut()[sink.index()].hold = Some(id);
    }

    fn start_fade_out(&self, sink: LoadSink) {
        let (from, fade_gen) = {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            slot.hold_fill = false;
            slot.bar_target = 0.0;
            slot.fade_running = true;
            slot.fade_gen = slot.fade_gen.wrapping_add(1);
            let fade_gen = slot.fade_gen;
            let from = slot.bar_opacity;
            if let Some(anim) = slot.fade.take() {
                anim.pause();
            }
            (from, fade_gen)
        };
        if from <= 0.0 {
            self.finish_bar_fade(sink, fade_gen);
            return;
        }
        self.play_bar_fade(sink, fade_gen, from, 0.0, true);
    }

    fn play_bar_fade(&self, sink: LoadSink, fade_gen: u64, from: f64, to: f64, fade_out: bool) {
        let pane = self.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            {
                let mut slots = pane.loads.slots.borrow_mut();
                let slot = &mut slots[sink.index()];
                if slot.fade_gen != fade_gen {
                    return;
                }
                slot.bar_opacity = value;
                slot.max_bar_opacity = slot.max_bar_opacity.max(value);
            }
            pane.publish_bar();
        });
        let anim = adw::TimedAnimation::new(&self.view, from, to, FADE_MS, target);
        if fade_out {
            let pane = self.clone();
            anim.connect_done(move |_| pane.finish_bar_fade(sink, fade_gen));
        }
        anim.play();
        let mut slots = self.loads.slots.borrow_mut();
        let slot = &mut slots[sink.index()];
        if slot.fade_gen == fade_gen {
            slot.fade = Some(anim);
        }
    }

    fn finish_bar_fade(&self, sink: LoadSink, fade_gen: u64) {
        {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            if slot.fade_gen != fade_gen {
                return;
            }
            slot.fade_running = false;
            slot.hold_fill = false;
            slot.bar_opacity = 0.0;
            slot.bar_target = 0.0;
            slot.fraction = 0.0;
            slot.fade = None;
        }
        self.publish_bar();
    }

    /// Take the reveal source out of `slot` and remove it once.
    ///
    /// A fired callback takes the id and does not call this. GLib destroys
    /// that one-shot when the callback returns. There is no test-only skip:
    /// a second remove is the same programmer error as in production.
    fn cancel_reveal_timer(slot: &mut SinkSlot) {
        let Some(id) = slot.reveal.take() else {
            return;
        };
        #[cfg(test)]
        {
            REVEAL_REMOVE_COUNT.with(|count| count.set(count.get().saturating_add(1)));
        }
        id.remove();
    }

    fn cancel_hold_timer(slot: &mut SinkSlot) {
        let Some(id) = slot.hold.take() else {
            return;
        };
        id.remove();
    }

    fn note_fraction(&self, sink: LoadSink, force: bool) {
        let paint = {
            let mut slots = self.loads.slots.borrow_mut();
            let slot = &mut slots[sink.index()];
            if !force {
                if let Some(last) = slot.last_paint {
                    if last.elapsed() < FRACTION_GAP {
                        return;
                    }
                }
            }
            slot.last_paint = Some(Instant::now());
            true
        };
        if paint {
            self.sync_load_bar();
        }
    }

    pub(super) fn sync_load_bar(&self) {
        let sink = self.focused_sink();
        {
            let mut slots = self.loads.slots.borrow_mut();
            for (index, slot) in slots.iter_mut().enumerate() {
                let focused = index == sink.index();
                let loading = matches!(slot.phase, LoadPhase::Loading { .. });
                if slot.hold_fill {
                    slot.bar_target = 1.0;
                } else if slot.fade_running {
                    slot.bar_target = 0.0;
                } else if focused && loading && slot.revealed {
                    slot.bar_target = 1.0;
                    slot.max_bar_opacity = slot.max_bar_opacity.max(1.0);
                } else {
                    slot.bar_target = 0.0;
                }
            }
        }
        self.publish_bar();
    }

    fn publish_bar(&self) {
        let sink = self.focused_sink();
        let state = {
            let slots = self.loads.slots.borrow();
            let slot = &slots[sink.index()];
            let loading = matches!(slot.phase, LoadPhase::Loading { .. });
            let show = slot.hold_fill || slot.fade_running || (loading && slot.revealed);
            if show {
                (slot.fraction, slot.bar_opacity)
            } else {
                (0.0, 0.0)
            }
        };
        let hook = self.on_load_indicator.borrow().clone();
        if let Some(hook) = hook {
            hook(Some(state));
        }
    }

    fn focused_sink(&self) -> LoadSink {
        if self.compare_showing() {
            if self.compare_focus_right.get() {
                LoadSink::CompareRight
            } else {
                LoadSink::CompareLeft
            }
        } else {
            LoadSink::Editor
        }
    }

    fn paint_label(&self, sink: LoadSink) {
        let (opacity, failed) = {
            let slots = self.loads.slots.borrow();
            let slot = &slots[sink.index()];
            (slot.label_opacity, matches!(slot.phase, LoadPhase::Failed))
        };
        if failed {
            self.paint_failed_label(sink);
            return;
        }
        let label = self.label_for(sink);
        label.set_text(LOADING_TEXT);
        label.set_tooltip_text(Some(LOADING_TIP));
        label.set_visible(opacity > 0.0);
    }

    fn label_for(&self, sink: LoadSink) -> gtk::Label {
        match sink {
            LoadSink::Editor => self.editor_load_label.clone(),
            LoadSink::CompareLeft => self.compare_left_bar.load_label.clone(),
            LoadSink::CompareRight => self.compare_right_bar.load_label.clone(),
        }
    }

    fn toast(&self, text: &str, error: bool) {
        let hook = self.on_stream_toast.borrow().clone();
        if let Some(hook) = hook {
            hook(text.to_string(), error);
        }
    }

    fn drop_stream_handle(&self, sink: LoadSink) {
        let handle = self.loads.slots.borrow_mut()[sink.index()].handle.take();
        drop(handle);
    }

    fn phase_of(&self, rel: &Path) -> Option<LoadPhase> {
        self.undo_files.borrow().get(rel).map(|entry| entry.load)
    }

    fn clear_scroll_pending_later(&self) {
        let flag = self.scroll_apply_pending.clone();
        let left = Rc::new(Cell::new(8u8));
        glib::idle_add_local(move || {
            let next = left.get().saturating_sub(1);
            left.set(next);
            if next == 0 {
                flag.set(false);
                glib::ControlFlow::Break
            } else {
                glib::ControlFlow::Continue
            }
        });
    }

    pub(crate) fn editor_phase_loading(&self) -> bool {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return false;
        };
        matches!(self.phase_of(&rel), Some(LoadPhase::Loading { .. }))
    }
}

pub(super) fn insert_keeping_end(buf: &sourceview5::Buffer, text: &str) {
    let end_off = buf.end_iter().offset();
    let insert_off = buf.iter_at_mark(&buf.get_insert()).offset();
    let bound_off = buf.iter_at_mark(&buf.selection_bound()).offset();
    let insert_at_end = insert_off == end_off;
    let bound_at_end = bound_off == end_off;
    buf.begin_irreversible_action();
    let mut end = buf.end_iter();
    buf.insert(&mut end, text);
    buf.end_irreversible_action();
    if insert_at_end || bound_at_end {
        let insert_at = if insert_at_end {
            insert_off
        } else {
            buf.iter_at_mark(&buf.get_insert()).offset()
        };
        let bound_at = if bound_at_end {
            bound_off
        } else {
            buf.iter_at_mark(&buf.selection_bound()).offset()
        };
        let insert_iter = buf.iter_at_offset(insert_at);
        let bound_iter = buf.iter_at_offset(bound_at);
        buf.select_range(&insert_iter, &bound_iter);
    }
}

/// Caption shared by the editor path header and each compare pane.
pub(super) fn load_caption() -> gtk::Label {
    let label = gtk::Label::new(Some(LOADING_TEXT));
    label.add_css_class("dim-label");
    label.add_css_class("caption");
    label.set_halign(gtk::Align::End);
    label.set_margin_start(6);
    label.set_visible(false);
    label.set_tooltip_text(Some(LOADING_TIP));
    label
}

/// Which production replace control a test drives.
#[cfg(test)]
#[derive(Clone, Copy)]
pub(crate) enum ReplaceDrive {
    One,
    All,
    Activate,
}

#[cfg(test)]
impl super::EditorPane {
    pub(crate) fn type_at_cursor_for_test(&self, text: &str) {
        self.view.emit_insert_at_cursor(text);
    }

    pub(crate) fn view_editable_for_test(&self) -> bool {
        self.view.is_editable()
    }

    pub(crate) fn cursor_visible_for_test(&self) -> bool {
        self.view.is_cursor_visible()
    }

    pub(crate) fn autosave_pending_for_test(&self) -> bool {
        self.autosave_source.borrow().is_some()
    }

    pub(crate) fn load_phase_for_test(&self) -> LoadPhase {
        let Some(rel) = self.current_rel.borrow().clone() else {
            return LoadPhase::Complete;
        };
        self.phase_of(&rel).unwrap_or(LoadPhase::Complete)
    }

    pub(crate) fn edited_root_for_test(&self) -> Option<PathBuf> {
        self.edited_root.borrow().clone()
    }

    pub(crate) fn copy_clipboard_for_test(&self) {
        self.view.emit_copy_clipboard();
    }

    pub(crate) fn focus_compare_pane_for_test(&self, right: bool) {
        self.set_compare_focus(right);
        if right {
            self.compare_right_view.grab_focus();
        } else {
            self.compare_left_view.grab_focus();
        }
    }

    pub(crate) fn bytes_read_for_test(&self, sink: LoadSink) -> u64 {
        self.loads.slots.borrow()[sink.index()].bytes_read
    }

    pub(crate) fn load_fraction_for_test(&self, sink: LoadSink) -> Option<f64> {
        let slots = self.loads.slots.borrow();
        let slot = &slots[sink.index()];
        if slot.size == 0 {
            None
        } else {
            Some(slot.fraction)
        }
    }

    pub(crate) fn load_label_for_test(&self, sink: LoadSink) -> Option<(String, bool)> {
        let armed = {
            let slots = self.loads.slots.borrow();
            let slot = &slots[sink.index()];
            slot.armed || slot.size > 0 || matches!(slot.phase, LoadPhase::Failed)
        };
        if !armed {
            return None;
        }
        let label = self.label_for(sink);
        Some((label.text().to_string(), label.get_visible()))
    }

    pub(crate) fn load_bar_for_test(&self) -> (f64, f64) {
        let sink = self.focused_sink();
        let slots = self.loads.slots.borrow();
        let slot = &slots[sink.index()];
        (slot.fraction, slot.bar_target)
    }

    pub(crate) fn max_label_opacity_seen_for_test(&self) -> f64 {
        let slots = self.loads.slots.borrow();
        slots
            .iter()
            .map(|slot| slot.max_label_opacity)
            .fold(0.0, f64::max)
    }

    pub(crate) fn max_bar_opacity_seen_for_test(&self) -> f64 {
        let slots = self.loads.slots.borrow();
        slots
            .iter()
            .map(|slot| slot.max_bar_opacity)
            .fold(0.0, f64::max)
    }

    pub(crate) fn stream_delivered_for_test() -> usize {
        crate::jobs::stream_delivered()
    }

    pub(crate) fn stream_dropped_for_test() -> usize {
        crate::jobs::stream_dropped()
    }

    pub(crate) fn reset_stream_counts_for_test() {
        crate::jobs::reset_stream_counts();
    }

    pub(crate) fn watch_copies_for_test(&self) -> u64 {
        self.watch_copies.get()
    }

    pub(crate) fn reset_watch_copies_for_test(&self) {
        self.watch_copies.set(0);
    }

    pub(crate) fn visible_page_for_test(&self) -> String {
        self.pages
            .visible_child_name()
            .map(|name| name.to_string())
            .unwrap_or_default()
    }

    pub(crate) fn path_label_for_test(&self) -> gtk::Label {
        self.header.clone()
    }

    pub(crate) fn header_row_for_test(&self) -> gtk::Overlay {
        self.header_row.clone()
    }

    pub(crate) fn scroll_place_pending_for_test(&self) -> bool {
        self.scroll_apply_pending.get()
    }

    pub(crate) fn live_line_count_for_test(&self) -> usize {
        usize::try_from(self.live().line_count()).unwrap_or(0)
    }

    pub(crate) fn scroll_metrics_for_test(&self) -> (f64, f64, f64) {
        let adj = self.file_scroll.vadjustment();
        (adj.value(), adj.upper(), adj.page_size())
    }

    pub(crate) fn select_range_for_test(&self, start: i32, end: i32) {
        let buf = self.live();
        let a = buf.iter_at_offset(start);
        let b = buf.iter_at_offset(end);
        buf.select_range(&a, &b);
    }

    pub(crate) fn selection_offsets_for_test(&self) -> (i32, i32) {
        let buf = self.live();
        (
            buf.iter_at_mark(&buf.get_insert()).offset(),
            buf.iter_at_mark(&buf.selection_bound()).offset(),
        )
    }

    pub(crate) fn drive_replace_for_test(
        &self,
        find: &str,
        replacement: &str,
        which: ReplaceDrive,
    ) {
        self.open_replace();
        self.find_entry.set_text(find);
        self.replace_entry.set_text(replacement);
        // set_text does not emit search-changed, so the production handler
        // would see an empty search and return before the editable guard.
        self.search_settings.set_search_text(Some(find));
        match which {
            ReplaceDrive::One => self.click_replace_button("Replace"),
            ReplaceDrive::All => self.click_replace_button("Replace All"),
            ReplaceDrive::Activate => self.replace_entry.emit_activate(),
        }
    }

    fn click_replace_button(&self, label: &str) {
        let row = self.replace_entry.parent().expect("replace row");
        let mut child = row.first_child();
        while let Some(widget) = child {
            let next = widget.next_sibling();
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                if button.label().as_deref() == Some(label) {
                    button.emit_clicked();
                    return;
                }
            }
            child = next;
        }
        panic!("missing replace button {label}");
    }

    pub(crate) fn load_label_tooltip_for_test(&self, sink: LoadSink) -> String {
        self.label_for(sink)
            .tooltip_text()
            .map(|text| text.to_string())
            .unwrap_or_default()
    }

    pub(crate) fn load_label_visible_for_test(&self, sink: LoadSink) -> bool {
        self.label_for(sink).get_visible()
    }

    pub(crate) fn load_label_widget_for_test(&self, sink: LoadSink) -> gtk::Label {
        self.label_for(sink)
    }

    pub(crate) fn reveal_check_for_test(&self, sink: LoadSink, gen: u64) {
        self.reveal_now(sink, gen);
    }

    pub(crate) fn reveal_timer_pending_for_test(&self) -> bool {
        let held = self
            .loads
            .slots
            .borrow()
            .iter()
            .any(|slot| slot.reveal.is_some());
        held || REVEAL_SOURCE_IDS.with(|ids| ids.borrow().iter().copied().any(reveal_source_alive))
    }

    /// Folded reveal, hold, fade, fade_running, and hold_fill across sinks.
    ///
    /// Each flag is true when any sink still has that source or flag set.
    pub(crate) fn dbg17_sources_for_test(&self) -> (bool, bool, bool, bool, bool) {
        let slots = self.loads.slots.borrow();
        (
            slots.iter().any(|slot| slot.reveal.is_some()),
            slots.iter().any(|slot| slot.hold.is_some()),
            slots.iter().any(|slot| slot.fade.is_some()),
            slots.iter().any(|slot| slot.fade_running),
            slots.iter().any(|slot| slot.hold_fill),
        )
    }
}
