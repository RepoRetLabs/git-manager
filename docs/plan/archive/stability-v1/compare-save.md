---
title: "compare-save"
description: "Brief for flushing two-file Editor panes through write_file before the selection changes."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../research/stability-assessment-a.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-15"
---

# compare-save

**Board row:** `compare-save` is `done` in `02d3b12e`.

**Evidence:** [stability-assessment-a](../../../research/stability-assessment-a.md) §2.

## Current state

`watch_file_buffer` in `src/host/linux/common/worktree/editor.rs` arms autosave for the single-file buffer only. `show_compare_files` copies the two texts into `compare_left_buf` and `compare_right_buf`, then calls `clear_buffer` or `clear_buffer_keep_place`. `clear_buffer` sets `original` to `None`. `is_dirty` is false when `original` is `None`.

`classify_editor_save`, `save_editor_file`, and `editor_needs_leave` in `src/host/linux/common/ui/files_tree.rs` read that single-file buffer. `tree_picks_leave_editor` therefore does not save while a pair is showing. `open_worklist_in_split` and `replace_compare_side` apply the new picks without `request_leave_editor`. For the left path, `compare_side_head` copies the open buffer, including text that is not on disk, into the compare buffer. `clear_compare_page` then sets both compare buffers to empty text.

A new Markdown pair sets the right pane to Preview. The left pane stays in Editor only when that file was already in Editor. `set_compare_pane_mode` sets the view editable only when the file is not Markdown or the pane is in Editor. `AUTOSAVE_QUIET` is 1500 ms and stays there.

## Issue

Text typed in an Editor pane never reaches `write_file`. The next selection, repository change, or close replaces or clears the compare buffers. Preview looks frozen because it is read-only. That is a separate fact from the lost Editor keystrokes.

## Fix

Give each compare pane that is in Editor its own dirty flag and the existing jailed `write_file` for that pane’s path. Arm autosave from that pane’s `changed` signal. Flush both panes before a selection change, a repository switch, and close, by extending the leave path the callers already use. A refused save stays on the pair and names the file. Preview stays read-only and does not write.

Do not merge the compare buffers into the single-file buffer.

## Allow

- `src/host/linux/common/worktree/editor.rs`
- `src/host/linux/common/worktree/editor_tests.rs`
- `src/host/linux/common/ui/files_tree.rs`
- The test module that already covers `files_tree.rs`, if the new assert belongs there
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- `src/app/window/island.rs`, `src/app/window/repo_watch.rs`, and `os-notifications`
- `set_editing_frozen`, the `StillLoading` autosave path, and `ChangedOnDisk` recovery (`autosave-arm`)
- A new write path beside `workdir::write_file`
- Making Preview editable
- `docs/WORKBOARD.md`

## Exit

Typing in the right pane while it is in Editor, without Ctrl+S, then changing the selection, leaves those bytes on disk for the right path. A Markdown pane left in Preview does not write. A refused save does not clear the pair.

## Fail-first

Name these tests before editing the production path. Run each one alone. The failure is that test’s assertion.

| Test | Role |
|------|------|
| `compare_editor_pane_flush_writes_right_file` | Fail-first. After typing into the right Editor pane and running the same leave the selection uses, the right path’s bytes on disk equal the typed text. This assertion fails on the current tree |
| `compare_preview_pane_does_not_write` | Guard. A Markdown pane left in Preview, then flushed, leaves that path’s bytes unchanged. The current tree already passes this. It is not the fail-first |

Show the Editor-pane assertion fail with the fix reverted, then the pass with the fix. Do not wait on the 1500 ms timer to heal the result. Assert the bytes before any quiet-timer wait.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-15) |
| 1.0.1 | Shipped in `02d3b12e` (2026-12-15) |
| 1.0.0 | Active brief for two-file Editor flush (2026-12-15) |
