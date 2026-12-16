# Stability, Editing, and Notification Audit (`stability-assessment-b`)

**Scope:** Code-level audit of `Git Manager` (`v0.7.1`, Rust `edition = "2021"`, GTK 4 + Libadwaita) across three reported problem areas:
1. Repository navigation lag and unexplained panic crashes.
2. File editing auto-save failures and side-by-side data loss.
3. Title-bar notification crashes under excessive, repeated, or tallied alerts.

All findings below are traced directly to current source files and line numbers; no assumptions are made outside verified code paths.

---

## 1. Stability — Repository Navigation Lag & Panic Crashes

### 1.1 Unpredictable Lag (Synchronous Main-Thread I/O on Switch)

Switching repositories runs heavy Git and filesystem work **synchronously on the GTK main thread**, blocking event handling and rendering until all I/O completes.

| Location | Verified Behavior | Impact |
|---|---|---|
| `src/app/window/repo_watch.rs:2548-2650` (`load_history_then`) | Synchronously runs `git::resolve_git_worktree` (L2568), `git::load_local_branches` (L2584), full `git::load_status` (L2593), `stamp_status_disk` (L2595), `refresh_recent_ui` (L2623), `start_repo_watch` (L2635), `apply_sidebar_mode` (L2641), and `restore_repo_view` (L2643). | Full worktree status walks (`git::load_status`) stall the UI thread on large repos or cold disk caches, even though background status polling (`request_live_status`, `repo_watch.rs:1126`) already exists. |
| `src/app/window/library_picker.rs:672-775` (`fill_library`) | Synchronously removes and recreates every row in `library_list` and `library_folders`, walks the projects folder (`list_worktrees_ordered`), calls `worktree_mtime` on every repo, and scans every nested plain directory (`list_plain_dirs_under` + nested `list_worktrees_ordered`). | Triggered both on every repository switch (`repo_watch.rs:2623`) **and** on every click of the repository picker button (`session_bind.rs:446`). |
| `src/app/window/session_bind.rs:452, 460` | Calls `start_library_watches(&reload)` synchronously when opening the picker, then calls it a **second time** in `glib::idle_add_local_once`. | Duplicate `gio::FileMonitor` teardown and creation on every picker open. |
| `src/app/window/repo_watch.rs:31-118` (`start_repo_watch`) | Calls `git::open_repository` **4 separate times** synchronously (`start_repo_watch`, `attach_info_exclude_watch`, `attach_git_config_watch`, `attach_global_excludes_watch`) and attaches ~10+ `gio::FileMonitor`s on the main thread. | Repeated synchronous repo opens and monitor setup on every switch. |

### 1.2 Unexplained Panic Crashes (Rust 2021 `RefCell` Temporary Lifetime Trap)

`Cargo.toml:11` compiles the workspace under **Rust `edition = "2021"`**. In Rust 2021, temporary `Ref` and `RefMut` guards created in an `if let` or `match` scrutinee (such as `if let Some(x) = cell.borrow_mut().take() { ... }` or `if let Some(x) = cell.borrow().clone() { ... }`) **remain borrowed until the closing brace of the `if let` / `match` block**.

A codebase scan found **122** such `if let`/`match` borrow patterns across 24 files in `src/app/window/` and **55** across 8 files in `src/host/linux/common/`, directly violating the repository's own `AGENTS.md` ("Signal borrows") rule. When GTK signals, selection changes, dialog closures, or re-entrant callbacks fire inside those blocks, Rust panics immediately with `BorrowError` / `BorrowMutError`.

**Highest-risk sites on the repository-navigation path:**
- **`src/app/window/files_changes.rs:1281`**:
  `if let Some(status) = reload.pending_status.borrow_mut().take() { fill_changes(&status, reload); return; }`
  Holds a **mutable borrow** on `reload.pending_status` for the entire duration of `fill_changes()` (which rebuilds `ListBox` rows, fires selection signals, and updates chrome).
- **`src/app/window/library_picker.rs:448, 499, 2836, 4348, 4359, 4379, 4426, 4453, 4474, 4889, 5961, 5996, 6010`**:
  Holds `Ref` borrows on `github_catalog_pane`, `github_catalog_list`, `github_catalog_empty`, `github_catalog_locals`, `github_archive_center`, `github_catalog_dialog`, and `github_catalog_footer` across full UI rebuilds (`fill_github_catalog_rows`, `paint_catalog_current`, `select_row`). Closing the catalog dialog (`library_picker.rs:2244-2259`) calls `.borrow_mut().take()` on all of those exact `RefCell`s—any re-entrant close or switch panics immediately.
- **`src/host/linux/common/ui/files_tree.rs:257`** (`unload_repository`):
  Holds `reload.opened_repo.borrow()` across `capture_repo_view(reload, &repo)`.
- **`src/app/window/files_changes.rs:2941, 3005, 3051, 4336`** & **`src/app/window/session_bind.rs:770`**:
  Hold `reload.changes.last.borrow()` across `sync_changes_layout` and `update_commit_sensitive`.
- **`src/app/window/picker.rs:787`** & **`src/host/linux/common/worktree/editor.rs:2346, 2360, 5702, 5877, 6373, 6379, 6500, 6576, 6680, 6869, 7310`**:
  Hold `Ref`/`RefMut` guards across animation `.pause()`, `SourceId::remove()`, and window-level callback hooks (`on_autosave`, `on_dirty`, `on_undo`, `on_worklist_split`, `on_worklist_github`, `on_compare_swapped`).

### 1.3 Absence of Crash Diagnostics

`src/main.rs:44-58` installs **no panic hook** (`std::panic::set_hook`). When launched from the desktop environment, stderr is not shown to the user, so any Rust panic terminates the application immediately with no log artifact or indication of cause.

### 1.4 Recommended Solutions (Issue 1)

1. **Eliminate all `if let` / `match` `RefCell` scrutinee borrows** across `src/app/window/` and `src/host/` by binding the cloned/taken value to a `let` local on its own statement before branching (and enforce via a repo test or clippy/lint check).
2. **Move repository-switch I/O off the main thread:**
   - Have `load_history_then` switch chrome immediately and delegate `git::load_status` + `stamp_status_disk` to the existing background `request_live_status` pipeline (keyed by generation counter so stale results from rapid switching are discarded).
   - Move `fill_library` directory enumeration and `worktree_mtime` scanning onto a background worker thread, caching results and updating the picker incrementally instead of rebuilding synchronously on every repo switch and every button click.
   - Deduplicate `start_library_watches` in `session_bind.rs` and reuse a single `git2::Repository` handle in `start_repo_watch`.
3. **Install a lightweight panic hook in `src/main.rs`** that writes the panic message, location, and backtrace to a local crash log (e.g. under `$XDG_STATE_HOME/git-manager/last-panic.log`) in addition to stderr so any future panic leaves actionable evidence.

---

## 2. Editing Save Failure & Side-by-Side Data Loss

### 2.1 Side-by-Side View (`compare` Mode) Permits Typing Without Saving (Confirmed Data Loss)

The side-by-side compare surface is **explicitly editable**, yet its buffers are completely disconnected from dirty tracking, undo persistence, manual Save, and auto-save:

1. **Views are enabled for typing (`src/host/linux/common/worktree/editor.rs:8117-8124`, `apply_compare_side`)**:
   ```rust
   let editable = !is_md || mode == MdViewMode::Editor;
   view.set_editable(editable);
   view.set_cursor_visible(editable);
   ```
   `build_compare_page` (`editor.rs:12266-12286`) also attaches `enable_undo(true)`, spellcheck, and Markdown editing keybindings (`bind_mark_keys`, `bind_list_keys`) to `compare_left_view` and `compare_right_view`.
2. **Buffers have zero save/dirty/autosave wiring (`editor.rs:403-404, 12266`)**:
   Neither `compare_left_buf` nor `compare_right_buf` is ever passed to `watch_file_buffer()` (`editor.rs:10283`), nor do they have any `connect_changed` handler that calls `arm_autosave()`, `note_history()`, or `sync_dirty()`.
3. **Save pipeline ignores compare buffers (`src/host/linux/common/ui/files_tree.rs:1441-1520`, `classify_editor_save`)**:
   `classify_editor_save` only reads `reload.editor.buffer_text()` (single-pane `self.buf.current()`). Manual Save (`Ctrl+S` / Save button), auto-save (`save_editor_file_auto`), and close-guard (`try_save_editor_file`) never inspect or write `compare_left_buf` or `compare_right_buf`.
4. **Exiting compare unconditionally wipes both buffers (`editor.rs:7324-7329`, `clear_compare_page`)**:
   Closing compare mode, selecting another file, or switching repositories runs `set_text("")` on both `compare_left_buf` and `compare_right_buf`, silently destroying all typed work.
5. **Entering or replacing a compare side does not flush pending single-file edits (`files_tree.rs:3828-3870`, `open_worklist_in_split`; `files_tree.rs:2902-2945`, `replace_compare_side`)**:
   Neither function checks `editor_needs_leave(reload)` or calls `save_editor_file(reload)`. If the user edits a file and triggers Worklist **Open in split view** within the 1.5s `AUTOSAVE_QUIET` window, `compare_side_head` (`files_tree.rs:3678-3695`) copies the unsaved text into the non-saving `compare_left_buf` and `show_compare_files` (`editor.rs:7431-7439`) tears down single-file editing.

### 2.2 Single-File Auto-Save Failure Paths

Even in single-file editing mode, three verified paths can leave dirty edits un-flushed:

1. **Archive freeze cancels autosave and thaw never re-arms it (`src/host/linux/common/worktree/editor.rs:6358-6370`, `set_editing_frozen`)**:
   Calling `set_editing_frozen(true)` (e.g., during automatic archive) calls `self.cancel_autosave()`. When `set_editing_frozen(false)` runs afterward, it re-enables the view (`set_editable_view(true)`) but **never checks `self.is_dirty()` to re-arm autosave**. If the user does not type another character, the edits stay unsaved.
2. **Silent autosave drop on `StillLoading` / `ReadOnly` (`src/host/linux/common/ui/files_tree.rs:1414-1427, 1451-1467`)**:
   `classify_editor_save` calls `reload.editor.cancel_autosave()` *before* checking `save_load_guard()`. For `explicit == false` (autosave), `StillLoading` and `ReadOnly` return `false` with **no toast** and **no retry/re-arm**.
3. **External disk change dead-end (`src/host/linux/common/ui/files_tree.rs:1798-1819, 1487-1510`)**:
   When `DiskRefresh::KeepDirty` detects an outside edit, it cancels autosave (`L1808`) and posts a transient toast. Subsequent manual saves also fail with `SaveFailKind::ChangedOnDisk` (`L1497-1503`), leaving no in-UI recovery action (e.g. Save Anyway / Reload from Disk).

### 2.3 Recommended Solutions (Issue 2)

1. **Decide and enforce one clear contract for side-by-side (`compare`) editing:**
   - **Option A (Full side-by-side editing — recommended if editing in split view is desired):** Back `compare_left_view` and `compare_right_view` with the same per-path `FileUndo` buffers in `undo_files` (wired via `watch_file_buffer`), track dirty state and autosave timers per path, flush both compare paths on `Ctrl+S`, side replacement, compare exit, repo switch, and window close.
   - **Option B (Read-only compare — safe immediate mitigation):** Explicitly set `compare_left_view` and `compare_right_view` to `editable = false` / `cursor_visible = false` with a clear read-only indicator, and flush `save_editor_file` before entering compare via `open_worklist_in_split` or `replace_compare_side` so users can never type into a buffer that discards their work.
2. **Fix single-file autosave gaps:**
   - In `set_editing_frozen(false)` (`editor.rs:6363`), re-arm autosave whenever `self.is_dirty()` is true.
   - In `open_worklist_in_split` and `replace_compare_side`, flush dirty edits via `save_editor_file` (or `request_leave_editor`) before changing buffers.
   - Do not silently swallow `StillLoading` autosave attempts—re-arm autosave once loading completes (`LoadPhase::Ready`).
   - Provide an explicit recovery path when `ChangedOnDisk` blocks saving so user edits cannot be stranded.

---

## 3. Alerts — Title-Bar Notification Island (`island.rs`) Crashes & Architecture

### 3.1 Verified Defects in the Title-Bar Island

All `reload.post_toast(...)` calls (~324 sites across 28 files) are intercepted and rendered inside the HeaderBar's Repository Picker `ToggleButton` (`path_button`) via `src/app/window/island.rs`, bypassing the standard `reload.overlay: adw::ToastOverlay` that already exists in the window body (`src/app/window/session.rs:277`).

Under excessive, repeated, or tallied (`+N` badge, `island.rs:180-192`) notifications, five compounding defects trigger instability and crashes:

1. **Dual competing queues and timers with opposite ordering (`island.rs:93-106, 269-286, 358-391`; `mod.rs:970`)**:
   - `post_toast` adds every `adw::Toast` to an **unparented** `self.island_toast_sink: adw::ToastOverlay` (which runs libadwaita's internal **FIFO** queue and 5-second timeout) **and** pushes it onto `self.island_queue` (a **LIFO** stack with `island.rs`'s own 5-second `island_collapse` timer).
   - Neither queue has a size cap or message deduplication.
   - When many toasts pile up, `island_toast_sink` dismisses from the front (FIFO) while `expire_island` dismisses from the back (LIFO), firing cascading `on_message_dismissed` -> `show_island_latest` -> `play_island_width` cycles that repeatedly measure (`row.measure`), cancel/recreate `TimedAnimation`s, and re-arm timers.
2. **Rust 2021 `RefCell` borrow violations inside alert handling**:
   - `island.rs:142, 169, 214, 557, 752, 755` hold `RefMut` guards on `island_anim`, `island_collapse`, `island_card_anim`, and `island_card_delay` across `.pause()` and `SourceId::remove()`.
   - `src/host/linux/common/ui/files_tree.rs:1261` (`add_refusal_toast`):
     `if let Some(old) = reload.refusal_toast.borrow_mut().take() { old.dismiss(); }`
     synchronously emits `dismissed` while `reload.refusal_toast` is mutably borrowed.
3. **GTK widget single-parent violation (`island.rs:99, 500-503`; `github_auth.rs:367`)**:
   `island_toast_sink.add_toast(toast.clone())` attaches any `custom_title` widget to an internal `AdwToastWidget` inside `island_toast_sink`. When the user hovers/focuses the island, `fill_island_card` calls `reload.island_card_custom.append(&custom)` on the already-parented widget, violating GTK's single-parent invariant.
4. **Per-frame HeaderBar & overlay layout mutation (`island.rs:235-241, 564-570, 590-613`; `session_bind.rs:161`)**:
   Every frame of `play_island_width` and `play_island_card_height` mutates `path_button.set_width_request(...)`, calls `path_button.compute_bounds(&picker_host)`, stores raw `(i32, i32, i32, i32)` data via `unsafe { island_card.set_data(...) }`, and calls `picker_host.queue_allocate()`.
5. **Tight coupling to the Repository Picker button (`session_bind.rs:437-476`; `island.rs:116-133`)**:
   Overloading `path_button` as both the Repository List trigger and the notification pill requires click interception (`island_take_activate`), forced animation teardown (`island_collapse_now`), and state handoffs (`show_queued_island` on picker close), directly intertwining notification bursts with repository navigation stability.

### 3.2 Recommendation: Return to Standard GNOME / Libadwaita Notifications

**Yes — returning to the standard Libadwaita `adw::ToastOverlay` (`reload.overlay`) is strongly recommended.**

- **Already wired in the widget tree:** `reload.overlay: adw::ToastOverlay` already wraps the main window content (`session.rs:277`, `island_tests.rs:172-182`). Routing `HistoryReload::post_toast` directly to `self.overlay.add_toast(toast)` removes the entire unparented `island_toast_sink`, `island_queue`, `island_card`, `unsafe` `ISLAND_CARD_RECT` overlay positioning, per-frame HeaderBar width animations, and `path_button` click interception.
- **Native GNOME HIG compliance:** `adw::ToastOverlay` natively manages single-queue FIFO ordering, timeouts, action buttons (`Undo`, etc.), `custom_title` widgets, and screen-reader announcements without disturbing the HeaderBar or Repository Picker.
- **Add burst protection / coalescing:** Pair the switch with a small deduplication/rate-limit layer in `post_toast` (e.g., if a toast with the same title is already active or queued, avoid stacking dozens of identical alerts, and cap pending non-critical toasts) so repeated failures (such as network/auth/disk errors) cannot flood the overlay.

---

## 4. Suggested Implementation Order

1. **Priority 1 — Crash Elimination & Diagnostics (Issues 1 & 3):**
   - Replace the title-bar island (`island.rs`) with standard `reload.overlay.add_toast(...)` + burst coalescing, removing `island_toast_sink` and `island_card`.
   - Fix all Rust 2021 `if let`/`match` `RefCell` scrutinee borrows in `src/app/window/` and `src/host/` (starting with `files_changes.rs:1281`, `library_picker.rs`, `files_tree.rs:257, 1261`, and `editor.rs` callback hooks).
   - Add a panic hook in `src/main.rs` logging to `$XDG_STATE_HOME/git-manager/last-panic.log`.
2. **Priority 2 — Data-Loss Prevention (Issue 2):**
   - Resolve side-by-side (`compare`) editing (either wire `compare_left_buf`/`compare_right_buf` to full per-path `FileUndo` + save/autosave, or make compare read-only until full multi-buffer editing is implemented).
   - Flush dirty edits in `open_worklist_in_split` and `replace_compare_side`.
   - Re-arm autosave on `set_editing_frozen(false)` and after `LoadPhase::Ready` when dirty; add a recovery choice for `ChangedOnDisk`.
3. **Priority 3 — Repository Navigation Performance (Issue 1):**
   - Offload `git::load_status` in `load_history_then` to the background `request_live_status` path.
   - Offload `fill_library` directory/mtime scanning to a background worker with caching, remove duplicate `start_library_watches`, and reuse a single `git2::Repository` in `start_repo_watch`.
