---
title: "switch-quiet-v1 — order of operations"
description: "Goals, constraints, and the six-phase order for repository-switch reliability and idle quiet."
version: "1.0.6"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./data-button.md
  - ./toast-overlay.md
  - ./idle-retain.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# switch-quiet-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)

**Annex index:** [README.md](./README.md)

**Policy:** [workboard](../../../../kit/rules/workboard.md). Fail-first follows [testing.md](../../../../kit/rules/testing.md).

The program is complete. [data-button](./data-button.md) shipped in `954cf142`. `switch-guard` shipped in `b7deeb8e`. `switch-io` shipped in `8f388c0f`. [idle-wake](./idle-wake.md) shipped in `b5e8cdba`. [idle-retain](./idle-retain.md) shipped in `c138dfb1`. [toast-overlay](./toast-overlay.md) shipped in `8c035e46`.

## 1. Goals and non-goals

### Goals

| ID | Goal |
|----|------|
| G1 | A repository switch does not paint the previous repository’s history, line stats, or status |
| G2 | The UI thread does not walk stashes, the work tree, or the ignore set in order to finish an open |
| G3 | An unfocused window does not keep a frame tick, a status poll, or a Tools busy poll running |
| G4 | Memory retained for files the user is not looking at is dropped on unfocus, after a flush that can restore it |
| G5 | Notices do not occupy the repository control. The Repository data button leaves the header |

### Non-goals

| Item | Why |
|------|-----|
| A proven panic fix | No abort site and no `RUST_BACKTRACE`. The deferred panic-abort row stays |
| A new crate, a `git` subprocess, or a fetch on switch | The open worker and gix/git2 calls that already exist are enough |
| Killing the open thread | `apply_finished_open` already drops a stale generation |
| Silent token refresh, or clearing the GitHub catalog on blur | The next account view may use the network. An empty cache would turn that into a surprise request |
| Resuming the repository-data census | That work is deferred and uncommitted. `data-button` only removes the header control |
| Replacing `AdwToastOverlay` with a dialog or a `GtkInfoBar` | The overlay already exists. The island is the extra surface |

### Invariants

```text
Open, timers, tab enter, and FileMonitor do not open sockets.
GithubNetworkReason denials OpenRepo, Timer, ModeEnter, and PickerOpen stay.
Tokens stay in libsecret. Idle work does not log paths or token-bearing URLs.
History, merge, and push stay on gix. Do not vendor libgit2.
```

## 2. Constraint map

| Fact | Implication |
|------|-------------|
| `load_history_then` in `src/app/window/repo_watch.rs` publishes `opened_repo`, then `bump_open_generation` | Stale-open checks already exist. History and line-stat generations move later, inside their own requests |
| `history_page_is_current` compares generation and `repo_open`. It does not compare the path | A history event from the previous repository applies until `history_gen` moves |
| `read_repository_open` already runs off the UI thread | Extend that payload. Do not add a second worker family |
| `reset_repo_view` calls `rebuild_ignore_set` before `show_open_load_bar` | A large index freezes the window before the load bar paints. `switch-io` moves that work |
| `status_poll_delay` returns 2s when focused and `None` when unfocused (`b5e8cdba`) | A collapsed-folder edit waits until focus. Expanded folders and git metadata stay on FileMonitors |
| Header ticks in `editor.rs` and `markdown/helper.rs` reschedule every frame | Break them when width is unchanged. Re-arm from the width and map signals those files already connect |
| `note_archive_activity` is one 120s shot. An unfocused due shot re-arms (`c138dfb1`) | It does not pack, and it does not log the path |
| `post_toast` adds the toast to the window overlay (`8c035e46`) | The repository button has no notice queue |

**Surfaces this program may touch:**

| Surface | Paths |
|---------|--------|
| Open and status | `src/app/window/repo_watch.rs`, `src/app/window/history_list.rs`, `src/git/stash.rs`, `src/git/status.rs` |
| Files tree and ignore | `src/host/linux/common/ui/files_tree.rs` |
| Idle clocks | `src/host/linux/common/worktree/editor.rs`, `src/host/linux/common/markdown/helper.rs`, `src/app/window/tools_host.rs`, `src/app/window/mod.rs` |
| Retain and archive | `src/app/window/archive_auto.rs`, `src/library/archive_write.rs`, preview and undo owners named when `idle-retain` is briefed |
| Header chrome | `src/app/window/island.rs`, `src/app/window/mod.rs`, `src/app/window/session.rs`, `src/app/window/session_bind.rs` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| switch-guard | `src/app/window/repo_watch.rs` and its existing tests. `CLI-GUIDE.md`, `CHANGELOG.md` on ship | `island.rs`, the header button, moving `rebuild_ignore_set`, a second history fetch, `docs/WORKBOARD.md` |
| switch-io | `repo_watch.rs`, `files_tree.rs` only for `rebuild_ignore_set` / `refresh_tree` call sites this exit names, `src/git/stash.rs` if the worker must return the existing stash list. Tests beside those files. CLI-GUIDE, CHANGELOG | New crates, `git` subprocess, fetch, killing threads, stage/commit callers of `refresh_changes`, the history poll period |
| idle-wake | `status_poll_delay` in `repo_watch.rs`, `ensure_tools_busy_poll` in `tools_host.rs`, the header ticks in `editor.rs` and `markdown/helper.rs`, the 20ms history drain in `mod.rs`. Tests. CLI-GUIDE, CHANGELOG. SECURITY if the trust text changes | Scroll, link-map, and media ticks. A slower history poll before `history_gen` moves. GitHub catalog clears. New idle timers |
| idle-retain | `archive_auto.rs`, the undo flush, preview buffers, and the search-hit vectors named in the brief. Tests. CLI-GUIDE, CHANGELOG | Clearing `github_repos`, `github_pulls`, or `github_issues` on blur. Dropping the visible editor buffer. Removing FileMonitors |
| toast-overlay | `island.rs` and the `post_toast` call sites that park on the island. Tests that lock the island queue. CLI-GUIDE, CHANGELOG | A RefCell sweep. Claiming a panic fix. A new dialog or `GtkInfoBar` |
| data-button | `mod.rs` header packing, `session.rs` `repo_data`, `session_bind.rs` click, `sidebar.rs` visibility. Tests. CLI-GUIDE, CHANGELOG | The repository-data census. Repository data pages under the editor |

## 3. Master order

```text
switch-guard
   → history_gen, line_stat_gen, live status, and the file debounces
     move with the open generation. No second history fetch.
        │
        ▼
switch-io
   → apply_finished_open builds widgets from the worker payload.
     The UI thread does not list stashes, list children, or rebuild the ignore set.
        │
        ▼
idle-wake
   → unfocused: no status poll, no Tools busy poll, no perpetual header tick.
     History drain runs only while history_inflight is true.
        │
        ▼
idle-retain
   → unfocus flushes and drops non-visible undo, preview, and search buffers.
     A due archive re-arms for 120s instead of packing.
        │
        ▼
toast-overlay
   → the repository button has no notice queue.
     post_toast still shows on AdwToastOverlay.
        │
        ▼
data-button
   → the header has no Repository data button beside Tools.
```

Each phase’s exit is the board Notes cell. The steps below are the order inside that phase.

## 4. Phase steps

### switch-guard

See [switch-guard.md](./switch-guard.md). This phase does not remove the stall. It makes a late result from the previous repository harmless before `switch-io` moves more work onto the worker.

### switch-io

1. Extend `read_repository_open` so the finished value carries the stash list, the root visible rows, and the `IgnoreSet` snapshot. `apply_finished_open` builds the sidebar and the tree from those values.
2. Remove the UI-thread calls that `refresh_changes` makes on this path: `sync_ignore_index`, `git::list_stashes`, and `refresh_tree` → `git::source_owned_paths` / `workdir::flatten_visible`. Leave stage and commit callers of `refresh_changes` unchanged.
3. `refresh_ignore_surfaces` calls `request_live_status`. It does not call `refresh_changes` after `pending_status` was taken. Ignore dimming still paints from data already in memory when `changes_status_unchanged` is true.
4. Move `rebuild_ignore_set` out of `reset_repo_view`. The open worker owns it. `show_open_load_bar` can paint before that walk finishes.
5. If rapid switches still peg CPU after the exit holds, keep a single in-flight `read_repository_open`. `schedule_repository_read` may store its timeout id for that. Do not kill threads.

Fail-first, named when this row becomes `active`: a finished open whose payload already contains the stash list and the root rows does not call `git::list_stashes` or `list_children` on the thread that applies it.

### idle-wake

Depends on `switch-guard`. The history drain change is step 4 and is unsafe before `history_gen` moves at the start of `load_history_then`.

1. Header ticks on `editor.rs` `header_row` and `start_index_width_watch`, and on `markdown/helper.rs` `header_row`, return `ControlFlow::Break` once width and column are unchanged. The width and map handlers those files already connect re-arm them. A tick does not call `buffer_text`, markdown fill, diff render, or spell `check_text`.
2. `status_poll_delay` returns `None` when the window is unfocused, as it already does when hidden or minimized. `connect_is_active_notify` already requests one status when focus returns. Keep the 2s poll only while focused.
3. `ensure_tools_busy_poll` stops on focus loss and starts again on focus. It does not copy terminal text into logs.
4. Store the 20ms history-drain source id in `mod.rs`. Arm it only while `history_inflight` is true. When `switch-guard` clears that flag, leave one drain so a late `HistoryPageEvent` is dropped by `history_page_is_current`, then break. Do not lengthen the 20ms period while a page is in flight.

Leave `git_excludes_poll` and the channel polls that already stop when their channel ends. Leave spellcheck (200ms after an edit) and autosave (1500ms after an edit). They are already one-shot.

Fail-first, named when this row becomes `active`: `status_poll_delay(false, true, false)` is `None`. Today it is `STATUS_POLL_BLURRED` (5s). That assertion fails on the current tree.

### idle-retain

Depends on `switch-guard` for any clear of `line_stat_gen` consumers, and on `idle-wake` so an unfocused poll is not refilling the buffers this phase drops.

1. On unfocus, `flush_undo_store`, then drop undo and redo vectors for paths that are not the visible buffer. Keep the open buffer. A failed store write is a reason to keep those stacks, not to drop them silently.
2. Clear markdown paint state when the preview is hidden. Clear preview before/after buffers and `media_blob` without a call that re-reads the file.
3. Clear `tree_index`, `repo_deep_hits`, and `repo_find_hits` only when repository search is closed. The 16ms tree-index poll already stops when that walk ends.
4. If `note_archive_activity` fires while unfocused, re-arm `AUTO_ARCHIVE_IDLE_DELAY` (120s). Do not call `spawn_automatic_archive`. Do not log the path. Do not start this from a FileMonitor.

Do not clear `github_repos`, `github_pulls`, or `github_issues` on blur. Do not remove FileMonitors.

Fail-first, named when this row becomes `active`: an archive shot that becomes due while the window is unfocused does not call `spawn_automatic_archive`, and the shot is armed again.

### toast-overlay

1. `post_toast` adds the toast to the window `AdwToastOverlay` only.
2. Remove the island queue on the repository button (`src/app/window/island.rs` notice child, park, and the “more notices” affordance).
3. Update tests that require the island to hold a toast. Do not describe this as a crash fix.

Fail-first, named when this row becomes `active`: a toast posted while a repository is open is parented by the overlay, and the repository button’s notice child stays hidden.

### data-button

1. Remove `header.pack_end(&repo_data)` and the button built in `src/app/window/mod.rs`.
2. Remove the click in `session_bind.rs` and the visibility toggle in `sidebar.rs` if nothing else references `repo_data`.
3. Keep the repository-data page that the button used to open reachable only if another control already opens it. This phase does not add a replacement button. If the page becomes unreachable, record that in CLI-GUIDE rather than inventing a new control.

Fail-first, named when this row becomes `active`: the header widget tree built for a window has no child whose tooltip is `Repository data`.

## 5. Verification

Each phase: name the fail-first test, run it red, then implement, then `cargo fmt --check`, kit clippy, and the focused `cargo test`. Full `cargo test --all-targets` on the phase ship. `cargo audit --no-fetch` when dependencies do not change is still the declared audit. No package bump.

## 6. Risks

| Risk | Bound |
|------|--------|
| Unfocused status `None` hides edits in collapsed folders until focus | Focus already requests one status. Expanded folders and git metadata stay on FileMonitors |
| Stopping the history drain in the same change that clears `history_inflight`, without one last drain, leaves a stale event in the channel | Step 4 of `idle-wake` keeps that one drain, and only after `switch-guard` |
| Breaking header ticks before the width handler re-arms them leaves overflow wrong until the next resize | The existing width and map handlers re-arm. This is part of the `idle-wake` exit |
| Dropping background undo after a failed flush loses stacks that were only in memory | Keep the stacks when the store write fails |
| Widget construction can still stall after the directory walk moves off the UI thread when a root has tens of thousands of entries | Out of `switch-io`. Do not paginate the tree in that phase |
| `refresh_ignore_surfaces` skipping `refresh_changes` can skip a dim repaint | Paint dimming from in-memory status inside `switch-io` |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | Program complete. data-button shipped in `954cf142`. Links retargeted for the archive (2026-12-19) |
| 1.0.5 | Active packet is data-button. toast-overlay shipped in `8c035e46` (2026-12-19) |
| 1.0.4 | Active packet is toast-overlay. idle-retain shipped in `c138dfb1` (2026-12-19) |
| 1.0.3 | Active packet is idle-retain. idle-wake shipped in `b5e8cdba` (2026-12-18) |
| 1.0.2 | Active packet is idle-wake. switch-io shipped in `8f388c0f` (2026-12-18) |
| 1.0.1 | Active packet is switch-io. switch-guard shipped in `b7deeb8e` (2026-12-18) |
| 1.0.0 | Order for switch-guard through data-button (2026-12-18) |
