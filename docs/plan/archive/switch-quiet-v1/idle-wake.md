---
title: "idle-wake"
description: "Brief for stopping unfocused status and Tools polls, perpetual header ticks, and the history drain when no page is in flight."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ./switch-io.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# idle-wake

**Board row:** `idle-wake` is `done` in `b5e8cdba`.

**Order:** [OOO.md](./OOO.md) §4. `switch-guard` shipped in `b7deeb8e`. `switch-io` shipped in `8f388c0f`.

## Current state

`status_poll_delay` in `src/app/window/repo_watch.rs` returns `None` when the window is hidden or minimized. A visible unfocused window still gets `STATUS_POLL_BLURRED` (5s). A focused window gets `STATUS_POLL_FOCUSED` (2s). `arm_status_poll` uses that delay. `connect_is_active_notify` in `src/app/window/session_bind.rs` already calls `arm_status_poll`, and it calls `request_live_status` when the window becomes active and a repository is open.

`ensure_tools_busy_poll` in `src/app/window/tools_host.rs` arms a repeating timeout while `tools_busy_tick` is empty. The tick breaks when `tools_shell_pid` is empty. It does not look at focus.

`src/host/linux/common/worktree/editor.rs` keeps two ticks that always return `ControlFlow::Continue`: the `header_row` callback that samples the column, and `start_index_width_watch`. `src/host/linux/common/markdown/helper.rs` keeps a `header_row` tick that always continues. Width and map handlers in those files already call `fit` or `start_index_width_watch`. `schedule_preview_after_column` already returns `ControlFlow::Break`. Leave that one.

`src/app/window/mod.rs` arms a 20ms history drain for the life of the window. The source id is not stored. The callback returns `ControlFlow::Continue` until the channel disconnects, including while `history_inflight` is false. `switch-guard` sets `history_inflight` false at the start of `load_history_then`. `request_history_page` and `request_history_refresh` in `src/app/window/history_list.rs` set it true when a page is requested.

## Issue

An unfocused window still polls status and Tools, and the header ticks and the history drain keep waking the process after the user has stopped working. The history drain is safe to stop only because `history_gen` already moves at the start of `load_history_then`.

## Fix

1. The `header_row` column tick and `start_index_width_watch` in `editor.rs`, and the `header_row` tick in `markdown/helper.rs`, return `ControlFlow::Break` once width and column are unchanged. The width and map handlers those files already connect re-arm them. A tick does not call `buffer_text`, markdown fill, diff render, or spell `check_text`.
2. `status_poll_delay` returns `None` when the window is unfocused, as it already does when hidden or minimized. Keep the 2s poll only while focused. Do not add a second focus handler. The existing `connect_is_active_notify` still requests one status when focus returns.
3. `ensure_tools_busy_poll` stops on focus loss and starts again on focus. It does not copy terminal text into logs. The only new call is from the existing `connect_is_active_notify` in `session_bind.rs` that already calls `arm_status_poll`.
4. Store the 20ms history-drain source id in `mod.rs`. Arm it only while `history_inflight` is true. `request_history_page` and `request_history_refresh` arm it when they set that flag. When `history_inflight` becomes false, leave one drain so a late `HistoryPageEvent` is dropped by `history_page_is_current`, then break. Do not lengthen the 20ms period while a page is in flight.

Leave `git_excludes_poll` and the channel polls that already stop when their channel ends. Leave spellcheck (200ms after an edit) and autosave (1500ms after an edit). They are already one-shot.

## Allow

- `status_poll_delay` and its tests in `src/app/window/repo_watch.rs`
- `ensure_tools_busy_poll` in `src/app/window/tools_host.rs`
- The existing `connect_is_active_notify` in `src/app/window/session_bind.rs`, only to start or stop that Tools poll
- The header ticks named above in `src/host/linux/common/worktree/editor.rs` and `src/host/linux/common/markdown/helper.rs`
- The 20ms history drain in `src/app/window/mod.rs`
- `request_history_page` and `request_history_refresh` in `src/app/window/history_list.rs`, only to arm that drain
- Tests beside those files
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set. `SECURITY.md` only if the trust text changes

## Deny

- Scroll, link-map, and media ticks
- A slower history poll, or stopping the drain before the one late event can be dropped
- Clearing the GitHub catalog
- A new idle timer
- `git_excludes_poll`, spellcheck, and autosave
- `src/app/window/island.rs`, `repo_data`, or a claim that this fixes a panic
- `docs/WORKBOARD.md`

## Exit

An unfocused window does not poll status or Tools. The history drain runs only while a page is in flight.

## Fail-first

Name this assertion before editing `status_poll_delay`. Run the test alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `status_poll_delay_follows_focus_and_pauses_when_hidden` | `status_poll_delay(false, true, false)` is `None` |

Today that call is `Some(STATUS_POLL_BLURRED)` (5s). A sleep is not the proof.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-19) |
| 1.0.1 | Shipped in `b5e8cdba` (2026-12-18) |
| 1.0.0 | Brief for the active phase (2026-12-18) |
