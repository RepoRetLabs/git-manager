---
title: "idle-retain"
description: "Brief for dropping off-screen undo, preview, and search buffers on unfocus, and for re-arming the archive instead of packing."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ./idle-wake.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# idle-retain

**Board row:** `idle-retain` is `done` in `c138dfb1`.

**Order:** [OOO.md](./OOO.md) §4. `idle-wake` shipped in `b5e8cdba`. An unfocused window no longer refills these buffers from the status poll.

## Current state

`flush_undo_store` in `src/host/linux/common/worktree/editor.rs` writes every `undo_files` entry through `crate::worktree::undo::store_undo` and discards the `Result`. `undo_files` keeps a `FileUndo` (buffer, undo, redo) for paths other than the visible file. The visible path is `current_rel`. The live buffer is `buf`. `flush_undo_now` calls `flush_undo_store`. Nothing drops those stacks when the window loses focus.

`PreviewPane` in `src/app/window/preview_host.rs` keeps `before_buf`, `after_buf`, `media_blob`, and `last_sides`. `show_none` clears the buffers and `last_sides`, and it does not read the file. Markdown paint text sits on `EditorPane` as `md_painted`, `compare_left_md_painted`, and `compare_right_md_painted`. Unfocus does not clear them.

`repo_search_cover` in `src/app/window/session.rs` shows `parameters` while repository search is open and `files` when it is closed. `close_repo_search` in `src/host/linux/common/ui/files_tree.rs` is the close path. `tree_index`, `repo_deep_hits`, and `repo_find_hits` stay after search closes. The tree-index wait is a 16ms timeout that breaks when the walk ends.

`note_archive_activity` in `src/app/window/archive_auto.rs` arms one `archive_idle_timer` for `AUTO_ARCHIVE_IDLE_DELAY` (120s) from `note_idle_archive`. When that timer fires and the repository is not busy, it calls `spawn_automatic_archive` with `AutoArchiveKind::Idle`. The callback clears the timer first. It does not look at focus. A busy repository sets `archive_idle_held` and packs later from `note_archive_hold_cleared`. That held path is not the unfocused path.

`connect_is_active_notify` in `src/app/window/session_bind.rs` already runs on focus changes. It arms the status poll and the Tools busy poll. It does not flush undo, drop buffers, or touch the archive timer.

## Issue

After `idle-wake`, an unfocused window still keeps undo stacks, preview text, and search hits for files that are not on screen. A due archive still packs while the user is away.

## Fix

1. On unfocus, call `flush_undo_store`, then drop undo and redo for paths that are not `current_rel`. Keep that path and the live `buf`. When `store_undo` returns `Err`, keep every stack. Do not drop them after a failed write.
2. When the preview is not the visible page, clear `md_painted`, `compare_left_md_painted`, and `compare_right_md_painted`. Clear `before_buf`, `after_buf`, `media_blob`, and `last_sides` by dropping the stored bytes. Do not call a loader, `show_sides`, or anything that reads the file.
3. Clear `tree_index`, `repo_deep_hits`, and `repo_find_hits` only when `repo_search_cover` is not showing `parameters`. Leave the 16ms tree-index timeout as it is. Do not start another poll.
4. If the idle archive callback runs while the window is unfocused, or while it has no window, call `note_archive_activity` again. Do not call `spawn_automatic_archive`. Do not set `archive_idle_held` for that reason. Do not log the path. Do not start this from a FileMonitor. A focused window keeps today's pack.

The only new call is from the existing `connect_is_active_notify` in `session_bind.rs`, and only when the window becomes inactive. Do not add a second focus handler.

## Allow

- `src/app/window/archive_auto.rs` and its tests
- `flush_undo_store` and the `undo_files` drop in `src/host/linux/common/worktree/editor.rs`
- Preview buffer clears in `src/app/window/preview_host.rs` and the markdown paint cells on `EditorPane`
- `tree_index`, `repo_deep_hits`, and `repo_find_hits` when search is closed, in `src/host/linux/common/ui/files_tree.rs`
- The existing `connect_is_active_notify` in `src/app/window/session_bind.rs`, only to run those steps when the window becomes inactive
- Tests beside those files
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set. `SECURITY.md` only if the trust text changes

## Deny

- Clearing `github_repos`, `github_pulls`, or `github_issues`
- Dropping the visible editor buffer or `current_rel`
- Removing FileMonitors
- A new idle timer, or packing from a FileMonitor
- Logging the repository path when the archive waits
- `src/app/window/island.rs`, `repo_data`, or a claim that this fixes a panic
- `docs/WORKBOARD.md`

## Exit

Unfocus drops non-visible undo, preview, and search buffers and does not start the archive pack.

## Fail-first

Name this assertion before editing the idle archive callback. Run the test alone. Do not sleep 120 seconds. Drive the decision the callback makes from focus.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `unfocused_idle_archive_rearms_without_packing` | A due idle archive while unfocused does not call `spawn_automatic_archive`, and `archive_idle_timer` is armed again |

Today the timeout clears `archive_idle_timer` and calls `spawn_automatic_archive` with `AutoArchiveKind::Idle`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-19) |
| 1.0.1 | Shipped in `c138dfb1` (2026-12-19) |
| 1.0.0 | Brief for the active phase (2026-12-18) |
