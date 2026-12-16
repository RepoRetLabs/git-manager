---
title: "autosave-arm"
description: "Brief for re-arming single-file autosave after thaw and load, and for ChangedOnDisk recovery."
version: "1.0.3"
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

# autosave-arm

**Board row:** `autosave-arm` is `done` in `8703cff4`.

**Evidence:** [stability-assessment-a](../../../research/stability-assessment-a.md) §2, plus the three single-file paths checked against `editor.rs` and `files_tree.rs` on 2026-12-15. These paths leave the text in the buffer. They are not the two-file disappearance.

## Current state

`set_editing_frozen(true)` calls `cancel_autosave`. `set_editing_frozen(false)` enables the view again and does not call `arm_autosave` when `is_dirty` is true.

`classify_editor_save` cancels autosave before `save_load_guard`. For an automatic save, `StillLoading` and `ReadOnly` return without a toast and without arming the timer again. An explicit save still toasts.

`refresh_open_file_from_disk` on `DiskRefresh::KeepDirty`, when the disk text is a real outside edit, cancels autosave and toasts “This file changed on disk and was not saved.” A later save returns `SaveFailKind::ChangedOnDisk`. `request_leave_editor` stops when the save returns false, so the buffer stays on screen. There is no write-or-reload choice.

`AUTOSAVE_QUIET` in `src/worktree/policy.rs` is 1500 ms.

## Issue

A dirty single-file buffer can lose its timer across archive thaw and across a save attempted while the file is still loading. An outside edit then blocks every save, and the only exit that would flush the buffer refuses to leave.

## Fix

When `set_editing_frozen(false)` runs and `is_dirty` is true, arm autosave. When an automatic save returns `StillLoading`, arm autosave again once the load reaches ready if the buffer is still dirty. Keep the explicit-save toast.

When save returns `ChangedOnDisk`, keep the buffer text. Offer two outcomes through the existing alert-dialog confirm pattern: write the buffer with the existing `write_file` path, or replace the buffer from the disk text and clear dirty. Do not drop the text on cancel.

Leave the 1500 ms quiet interval as it is.

## Allow

- `src/host/linux/common/worktree/editor.rs`
- `src/host/linux/common/worktree/editor_tests.rs`
- `src/host/linux/common/ui/files_tree.rs`
- The test module that already covers `files_tree.rs`, if the new assert belongs there
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- Compare-pane save (`compare-save` owns that)
- `src/app/window/island.rs`, `src/app/window/repo_watch.rs`, and `os-notifications`
- Changing `AUTOSAVE_QUIET`
- A second write helper beside `workdir::write_file`
- `docs/WORKBOARD.md`

## Exit

Thaw of a dirty buffer arms autosave without another keystroke. An automatic save during load arms again when the load is ready and the buffer is still dirty. `ChangedOnDisk` leaves the typed text in the buffer until the user writes it or reloads the disk copy.

## Fail-first

Name these tests before editing the production path. Run each one alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `thaw_rearms_autosave_when_dirty` | After freeze and thaw of a dirty buffer, with no further edit, the autosave source is armed |
| `still_loading_autosave_rearms_when_ready` | After an automatic `StillLoading` save, the load reaching ready while `is_dirty` stays true leaves the autosave source armed |
| `changed_on_disk_keeps_buffer_until_choice` | A `ChangedOnDisk` refusal leaves the typed buffer text in place and exposes a write choice and a reload choice |

Assert the armed source and the buffer text directly. Do not sleep for 1500 ms and treat a later write as the proof.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Links retargeted for the archive (2026-12-15) |
| 1.0.2 | Shipped in `8703cff4` (2026-12-15) |
| 1.0.1 | Board row is active (2026-12-15) |
| 1.0.0 | Brief for single-file re-arm and ChangedOnDisk recovery (2026-12-15) |
