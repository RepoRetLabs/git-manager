---
title: "toast-overlay"
description: "Brief for showing main-window toasts on the existing overlay and removing the repository-button notice queue."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ./idle-retain.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# toast-overlay

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md). **Annex:** [README.md](./README.md). Fail-first follows [testing.md](../../../../kit/rules/testing.md).

**Board row:** `toast-overlay` is `done` in `8c035e46`.

**Order:** [OOO.md](./OOO.md) §4. [idle-retain](./idle-retain.md) shipped in `c138dfb1`. This phase does not drop buffers and it does not remove the Repository data button.

## Current state

`post_toast` in `src/app/window/island.rs` remembers the title, drops a duplicate already in `island_queue`, and calls `park_notice`. That stores the text, the timeout, and any custom title on the toast, sets the timeout to 0, and clears the custom title. The toast is then added to `island_toast_sink`, a separate `adw::ToastOverlay` created in `spawn_window` and stored on `HistoryReload`. It is not `reload.overlay`.

`reload.overlay` is the window overlay. `src/app/window/mod.rs` builds it around the main stack and sets it as the toolbar content.

`show_island_latest` then sets `island_stack` to the child named `notice`. That stack sits on the repository button. The `notice` child is the message label plus `island_badge`. `paint_island_badge` shows “N more notices” when more than one notice is queued. The cap is `ISLAND_QUEUE_CAP` (8). `island_notice_visible` in `src/app/window/picker.rs` is true when that visible child is `notice`.

`body_toast_keeps_the_header_height` in `src/app/window/island_tests.rs` requires the notice text on the path button, the `header-island` class, a visible notice child, and no copy of that text under `reload.overlay`.

## Issue

A notice still occupies the repository button. The window already has a toast overlay.

## Fix

1. `post_toast` adds the toast to `reload.overlay` only. Do not call `park_notice`. Do not add the toast to `island_toast_sink`.
2. Remove the notice queue on the repository button: the `notice` child, `park_notice`, the queue, and the “more notices” badge. The button stays on its path child.
3. Update tests that require the island to hold a toast, including `body_toast_keeps_the_header_height`. Do not describe this as a crash fix.

Do not add a dialog or a `GtkInfoBar`. Do not remove `repo_data`.

## Allow

- `src/app/window/island.rs`: `post_toast`, park, the queue, and the badge
- The `notice` child of `island_stack` in `src/app/window/mod.rs`, and `island_toast_sink` / `island_queue` on `HistoryReload` in `src/app/window/session.rs`, only so the button no longer shows that queue
- Tests that require the island to hold a toast, in `src/app/window/island_tests.rs` and any source oracle that requires the notice child
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set. `SECURITY.md` only if the trust text changes

## Deny

- A RefCell sweep
- A claim that this fixes a panic
- A new dialog or a `GtkInfoBar`
- Removing `repo_data` or resuming the repository-data census
- `docs/WORKBOARD.md`

## Exit

The repository button no longer shows a notice queue. A toast still appears on the window overlay.

## Fail-first

Name this assertion before editing `post_toast`. Run the test alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `open_repo_toast_uses_the_window_overlay` | A toast posted while a repository is open is parented by `reload.overlay`, and `island_notice_visible` stays false |

Today `post_toast` adds the toast to `island_toast_sink`, and `show_island_latest` sets the stack child to `notice`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-19) |
| 1.0.1 | Shipped in `8c035e46` (2026-12-19) |
| 1.0.0 | Brief for the active phase (2026-12-19) |
