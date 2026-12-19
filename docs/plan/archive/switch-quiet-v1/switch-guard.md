---
title: "switch-guard"
description: "Brief for invalidating history, line-stat, status, and file-debounce tokens at the start of a repository open."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# switch-guard

**Board row:** `switch-guard` is `done` in `b7deeb8e`.

**Order:** [OOO.md](./OOO.md) §4.

## Current state

`load_history_then` in `src/app/window/repo_watch.rs` stores `opened_repo`, may call `reset_repo_view`, paints `show_open_load_bar`, then calls `bump_open_generation` and `schedule_repository_read`.

`apply_finished_open` drops a finished open when `open_still_current` fails. `apply_live_status` drops a stale `status_gen` or path. `history_page_is_current` in `src/app/window/history_list.rs` is `repo_open && event_gen == current_gen`. It does not compare the path.

`history_gen` moves inside `request_history_page` and `request_history_refresh`, which run from the finished open. Until then, the 20ms drain in `src/app/window/mod.rs` can `replace_rows` with the previous repository’s commits. `apply_history_page_event` returns on a generation mismatch without clearing `history_inflight`.

`changes.line_stat_gen` is checked by the line-stat apply and is not moved here. `files_debounce`, `debounce`, and `files_pending` keep running across the switch. `unload_repository` in `src/host/linux/common/ui/files_tree.rs` already clears those timers on a full unload. This open path does not call it.

## Issue

The open generation moves. The history generation, the line-stat generation, and the file debounces do not. A result that belongs to the repository the user just left can still paint, and a mismatch can leave `history_inflight` true.

## Fix

At the `bump_open_generation` call in `load_history_then`, before `schedule_repository_read`:

1. `history_gen` advances by one. `history_inflight` becomes false. Do not call `request_history_page` or `request_history_refresh`.
2. `changes.line_stat_gen` advances by one. Remove `changes.line_stat_poll` if it is set.
3. Call `invalidate_live_status`.
4. Remove `files_debounce` and `debounce`. Clear `files_pending`.

`branch_error` in `apply_finished_open` never requests history. Clearing `history_inflight` at this bump covers that return. The open worker still requests history later, through the existing `apply_finished_open` path, and that request bumps `history_gen` again.

## Allow

- `src/app/window/repo_watch.rs` (the open path and the tests already in that file)
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- Moving `rebuild_ignore_set`, `list_stashes`, or `refresh_tree` (`switch-io`)
- Changing the 20ms history period (`idle-wake`)
- `src/app/window/island.rs`, `repo_data`, or a claim that this fixes a panic
- A second history fetch, a new crate, a `git` subprocess, or a fetch
- `docs/WORKBOARD.md`

## Exit

After `load_history_then` returns to the UI loop and before the open worker is released, `history_gen` and `changes.line_stat_gen` have moved, `history_inflight` is false, and `files_pending` is empty. A `HistoryPageEvent` captured at the old `history_gen` fails `history_page_is_current`.

## Fail-first

Name this test before editing the production path. Run it alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `switch_drops_stale_history_before_the_open_read` | With `hold_open_runs` set, `load_history_then` on a real repository returns with `history_gen` and `changes.line_stat_gen` greater than the values sampled before the call, `history_inflight` false, and `files_pending` empty. `history_page_is_current(old_gen, history_gen, true)` is false |

Place it next to `open_returns_before_status_and_paints_the_load_bar` in `src/app/window/repo_watch.rs`. Use `hold_open_runs` so the worker cannot bump `history_gen` by finishing. A sleep is not the proof.

The current tree only calls `bump_open_generation` there, so the history and line-stat assertions fail.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-19) |
| 1.0.1 | Shipped in `b7deeb8e` (2026-12-18) |
| 1.0.0 | Brief for the active phase (2026-12-18) |
