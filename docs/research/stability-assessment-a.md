---
title: "Stability assessment A"
description: Source assessment of repository-switch lag, two-file edit loss, and title-bar notices. Causes are named only where the current source supports them.
version: "1.0.2"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ../../src/app/window/repo_watch.rs
  - ../../src/app/window/island.rs
  - ../../src/host/linux/common/ui/files_tree.rs
  - ../../src/host/linux/common/worktree/editor.rs
  - ../../SECURITY.md
last_updated: "2026-12-15"
---

# Stability assessment A

Findings from a source read on 2026-12-15. **Not** a product promise and **not** an implementation. No runtime trace, crash log, or `RUST_BACKTRACE` was available. A cause is stated only where the current source supports it.

**Execution:** [stability-v1](../plan/archive/stability-v1/README.md) is complete. Shipped behavior is in [CLI-GUIDE](../../CLI-GUIDE.md), [CHANGELOG](../../CHANGELOG.md), and [SECURITY](../../SECURITY.md). The prompts at the bottom of this note are the evidence those briefs were written from.

The three reports are three mechanisms. Repository-switch lag and two-file edit loss have causes in the source. The crashes do not: this pass does not identify an abort site.

**Related:** [research index](./README.md) · [repo_watch.rs](../../src/app/window/repo_watch.rs) · [island.rs](../../src/app/window/island.rs) · [files_tree.rs](../../src/host/linux/common/ui/files_tree.rs) · [editor.rs](../../src/host/linux/common/worktree/editor.rs) · [SECURITY.md](../../SECURITY.md)

## How the reports sort

| Report | Subject | What the source supports |
|--------|---------|--------------------------|
| Lag and unexplained crashes while changing repositories | Session continuity on repository open | The open path blocks the UI thread. The abort site is unidentified. |
| Autosave misses work; two files side by side drop typed text | Editor write path | Two-file panes are separate buffers. Save, autosave, and leave look only at the single-file buffer. |
| Repeated notices appear to crash; they sit on the repository-list button | Notice presentation | Every main-window toast rewrites that button. A panic from the tally is not in the source. Desktop notifications are a retired key, not the live path. |

Changing repositories is also where two-file text is dropped. The leave check cannot see those buffers, so the switch continues and the buffers are replaced from disk. Notices share the same button that opens the repository list, so a burst and a switch contend for one control. That is coupling. It is not a shared panic.

## 1. Repository switch

### What the report describes

Navigating between repositories sometimes lags without warning, and sometimes the process ends with no explanation. The exits look like panics.

### What runs on the click

`load_history_then` in `src/app/window/repo_watch.rs` handles the open. On the UI thread, before the window can paint, it:

1. Resolves the worktree (`git::resolve_git_worktree`).
2. Adopts a pushable clone record.
3. Loads local branches (`git::load_local_branches`).
4. Loads worktree status (`git::load_status`). `worktree_status` in `src/git/status.rs` asks libgit2 for a status that includes untracked files and recurses untracked directories.
5. Stores the open path, and may rebuild the repository list when the picker is open (`refresh_recent_ui`).
6. Fills the branch control.
7. Starts history on a background thread (`request_history_page` uses `history_gen` and drops a stale page).
8. Calls `start_repo_watch`, which opens the repository again, clears the previous `gio::FileMonitor` set, and attaches monitors for `.git`, the worktree root, and folders that are already open.
9. Restores the previous view (`restore_repo_view` in `src/host/linux/common/ui/files_tree.rs`), including a two-file selection.

Later status polling is already off the UI thread (`request_live_status` spawns `git::load_status` and applies the result on a timer). The open itself is not.

A large or cold repository makes the status walk and the monitor rebuild stall the whole window, including the repository button. That matches the lag.

### What is not established

The abort site is unidentified. This read found no `RefCell` borrow held across a callback on the open path. The application has aborted that way before: BUG-12, the archive-icon click, held `worktree.borrow()` while `paint_archive_state_button` called `borrow_mut`. That history does not name the current crash.

A file-monitor callback arriving while `start_repo_watch` clears `reload.monitors` is a place to capture a trace. It is not a cause assigned here.

### Direction

Keep the click handler to swapping the open path and painting a busy state. Move branch listing, status, and monitor attachment off the UI thread. Apply a worker result only when its generation still matches the repository now open. History already does this with `history_gen`.

Capture one crash with `RUST_BACKTRACE=1` before changing code to fix a panic. The lag work does not depend on that trace. The abort fix does.

## 2. Editor save

### What the report describes

Autosave sometimes does not update, and typed work is gone afterward. Selecting two files side by side appears to turn editing or saving off, and text typed there vanishes.

### The single-file path

One open file is the buffer autosave knows.

- `watch_file_buffer` in `src/host/linux/common/worktree/editor.rs` connects `changed` on that buffer and calls `arm_autosave`.
- `AUTOSAVE_QUIET` in `src/worktree/policy.rs` is 1500 ms.
- `fire_autosave` compares `buffer_text()` with `original` and calls the hook.
- `save_editor_file` / `save_editor_file_auto` in `src/host/linux/common/ui/files_tree.rs` write `buffer_text()` to `current_rel` through `workdir::write_file`.
- `editor_needs_leave` is `is_dirty()` on that same buffer. `request_leave_editor` saves it before a selection change, a tab change, or a repository change.

`is_dirty` is false when `original` is empty. `clear_buffer` sets `original` to empty and detaches the view.

### Two files side by side

`show_compare_files` takes the two texts as strings and copies them into `compare_left_buf` and `compare_right_buf`. It then calls `clear_buffer` or `clear_buffer_keep_place` on the single-file editor and sets `current_rel` to the left path. `compare_pair` records the two paths. No `connect_changed` on either compare buffer calls `arm_autosave`.

Ctrl+S still calls `save_editor_file`, which reads the detached single-file buffer. After the pair opens, that buffer is clear and `is_dirty()` is false, so the save is `EditorSave::Nothing`. The next selection, repository change, or close calls `show_compare_files` again, or clears the pair, and replaces the compare buffers from disk.

`tree_picks_leave_editor` asks for a save only when `editor_needs_leave` is true. With a pair on screen that flag is false, so the picks are applied and the compare text is discarded.

Markdown makes the pair look frozen. For a new pair, `show_compare_files` sets the right pane to Preview. The left pane stays in Editor only when that file was already in Editor; Preview and Split both become Preview. `set_compare_pane_mode` sets the view editable only when the file is not Markdown or the pane mode is Editor. A Markdown pair in Preview accepts no typing. Switching a pane to Editor allows typing, and that typing still never reaches autosave or Ctrl+S.

The archived pair plan recorded the same split and left it in place: the open buffer and `compare_left_buf` / `compare_right_buf` are different buffers (`docs/research/archive/markdown-enhancement-2/docs/plan/p16-one-scroller.md`). Merging them was out of that step.

### Single-file stalls that do not delete the buffer

These leave text in the single-file buffer. They are not the disappearance described for two files.

- An outside change that differs from the last saved text cancels the quiet timer in `refresh_open_file_from_disk` and toasts “This file changed on disk and was not saved.” The next keystroke can arm the timer again. A leave still sees `is_dirty()`.
- A save while the stream is still loading returns `SaveFailKind::StillLoading`. The automatic path shows no toast. An explicit save does.
- `finish_editor_text` clears `user_edit_during_load` and sets `original` from the streamed bytes. During loading, `set_view_loading` marks the single-file view read-only, so this is not the path a person uses to type into a finished file.

### Direction

Give each compare pane the same per-file buffer, dirty flag, and `write_file` path as the single file. A pane in Editor arms autosave for its own path. Changing the selection, switching repository, and closing flush both panes first. A refused save stays on that pair and names the file. Preview stays read-only.

## 3. Notices on the repository button

### What the report describes

Excessive, repeated, or tallied notifications appear to crash the application. Notices are built into the title-bar repository-list button. The suggestion is to return to the notification system GNOME and GTK already provide.

### What the button does

`HistoryReload::post_toast` in `src/app/window/island.rs` is documented as showing a main-window toast on the repository button. For every non-empty toast it:

1. Connects `dismissed` to `on_message_dismissed`.
2. Calls `add_toast` on `island_toast_sink`.
3. Pushes the toast onto `island_queue` with no cap.
4. Calls `show_island_latest`.

`show_island_latest` paints the latest title onto the button (`concise_notice`, 80 characters), sets a `+N` badge for the rest of the queue (`paint_island_badge`), announces the line on the button, and animates the button width. The button is the `gtk::ToggleButton` that opens the repository list (`path_button` in `src/app/window/mod.rs`). Its accessible label is replaced with the notice for as long as the island is showing.

`island_toast_sink` is an `adw::ToastOverlay` created with `ToastOverlay::new()` and never placed in the window. `add_toast` still starts that toast’s dismiss timer. `expire_island` and `dismiss_top_message` call `toast.dismiss()`, and the dismissed handler calls `show_island_latest` again. Each message therefore schedules a hidden-overlay timeout, a width animation, and an accessibility announce, all on the UI thread, on the control used to switch repositories.

A burst can stall that button. That is a load and re-entry hazard on the open path. A panic from the tally, the badge, or the queue length is not in this source.

### Desktop notifications are not this path

`os-notifications` in `data/io.github.gitmanager.GitManager.gschema.xml` is described as “Deprecated terminal notifications” and “Retained for compatibility; terminal completion notifications are no longer sent.” `SECURITY.md` records the key as retained and unused. The preference does not gate `post_toast`. Turning on a GNOME notification would be a new decision. It would not, by itself, name or remove a crash.

CLI-GUIDE history row 0.1.552 records the current choice: main-window notices show on the repository button. Row 0.1.541 records the overlay and the preferences switch that later became the unused key.

### Direction

Keep the repository button as the list toggle. Show one current notice, coalesce identical titles, and cap the queue. Drop the hidden overlay’s per-message timer and keep a single island timeout. Decide separately whether any notice should also be a desktop notification. Do not treat the old GSettings key as that switch, and do not claim the queue change fixes a panic.

## Implementer prompts

These are handoff drafts. They are not started work.

### Prompt A — repository open stays on the UI thread

```
Context: Git Manager. load_history_then in src/app/window/repo_watch.rs runs resolve, adopt_pushable_clone, load_local_branches, and git::load_status on the UI thread, then start_repo_watch and restore_repo_view. History pages already use history_gen and a worker.

Task: Move branch listing, status, and file-monitor attachment off the UI thread. Paint the newly chosen repository immediately. Apply a worker result only when its generation still matches the open path. Do not invent a panic fix. Do not change the editor save path.

Proof: A fail-first test that a stale generation does not call restore_repo_view or replace monitors. Record the UI-thread calls that remain.
```

### Prompt B — two-file edits never reach save

```
Context: show_compare_files copies text into compare_left_buf and compare_right_buf and detaches the single-file buffer. arm_autosave runs only from watch_file_buffer. save_editor_file and editor_needs_leave use buffer_text, current_rel, and is_dirty on that detached buffer. A new Markdown pair sets panes to Preview, and set_compare_pane_mode sets editable false unless the pane is in Editor. AUTOSAVE_QUIET is 1500 ms.

Task: Persist each compare pane through the existing jailed write_file path. Editor mode arms autosave for that pane’s path. Selection change, repository switch, and close flush both panes. A refused save stays on the pair and names the file. Preview stays read-only. Do not treat the hidden toast overlay or os-notifications.

Proof: Fail first. Type into the right pane in Editor, do not press Ctrl+S, change selection, and show the new bytes are on disk. A second test shows a Markdown pane left in Preview does not write.
```

### Prompt C — notices overload the repository button

```
Context: post_toast in src/app/window/island.rs pushes every adw::Toast onto island_queue with no cap, calls add_toast on island_toast_sink (an unparented ToastOverlay), rewrites path_button, announces, and animates width. Dismiss calls show_island_latest. os-notifications is the deprecated terminal key and is unused. The crash site is not known. Do not claim this change fixes a panic.

Task: One visible notice on the existing island. Coalesce identical titles. Cap the queue. Remove the per-toast hidden-overlay timer and keep a single island timeout. The repository button must still open the list while a notice is showing.

Proof: Fail first. Posting more than the cap does not grow island_queue past the cap, and a second identical title does not add a second row.
```

## What would change the crash conclusion

A terminal excerpt or `RUST_BACKTRACE` from one exit decides the abort site. The annex shipped two-file save, single-file re-arm, the bounded repository-button notice, the open-path stall, and a local panic log. The log does not fix an abort. The annex is archived.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | stability-v1 is complete and archived (2026-12-15) |
| 1.0.1 | Point execution at the stability-v1 annex (2026-12-15) |
| 1.0.0 | Source assessment of repository-switch lag, two-file edit loss, and title-bar notices (2026-12-15) |
