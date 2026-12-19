---
title: "Git Manager - Active Workboard"
description: "switch-quiet-v1 is the active program. data-button is current."
version: "1.766.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/testing.md
  - ../SECURITY.md
  - ../CLI-GUIDE.md
  - ../CHANGELOG.md
  - ./plan/switch-quiet-v1/README.md
  - ./plan/archive/stability-v1/README.md
last_updated: "2026-12-19"
---

# Workboard

**Updated:** 2026-12-19

**Primary program:** `switch-quiet-v1`

**Rules:** [workboard lifecycle](../kit/rules/workboard.md).

Status: `open` not started; `active` current; `blocked` waiting; `done` shipped;
`cancelled` dropped; `deferred` parked. Prefer one `active` row.

## Active program

**switch-quiet-v1** makes a repository switch drop stale work before it paints,
moves the open walks off the UI thread, then stops idle wakeups and drops
buffers the user is not looking at. The last two phases clear header chrome.

**Evidence:** source named in [the annex](./plan/switch-quiet-v1/README.md). No
panic site is identified. A stalled main loop is enough for the desktop to
report a crash.

**L4 docs:** [CLI-GUIDE](../CLI-GUIDE.md) and [CHANGELOG](../CHANGELOG.md) on
each ship. [SECURITY](../SECURITY.md) only if a phase changes the trust
write-up. No package bump.

**Optional annex:** [docs/plan/switch-quiet-v1/](./plan/switch-quiet-v1/README.md)

**Smoke / gates:** `cargo fmt --check`; kit clippy in [RULES.md](../kit/RULES.md);
focused `cargo test` for a phase. Fail-first follows
[testing.md](../kit/rules/testing.md). No package bump.

## Decisions

| Decision | Required implementation boundary |
|----------|----------------------------------|
| Switch tokens move together | In `load_history_then`, the same moment as `bump_open_generation` also moves `history_gen` and `changes.line_stat_gen`, calls `invalidate_live_status`, and disarms `files_debounce`, `debounce`, and `files_pending`. No second history fetch |
| Open payload stays on the existing worker | No new crate, no `git` subprocess, no fetch on switch, no killed threads. One in-flight `read_repository_open` only if rapid switches still peg CPU after `switch-io` |
| Idle stays offline | Open, timers, tab enter, and FileMonitor do not open sockets. `GithubNetworkReason` denials `OpenRepo`, `Timer`, `ModeEnter`, and `PickerOpen` stay. No token timer |
| Unfocused archive waits | A due 120s archive while unfocused re-arms 120s. It packs when the window is focused |
| Header notices use the toast overlay | `toast-overlay` removes the island queue. Notices use the existing `AdwToastOverlay`. This does not replace the deferred panic-abort row |
| Header data button is chrome | `data-button` removes `repo_data` from the header. It does not resume the deferred repository-data census |

## Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| switch-guard | Invalidate stale switch tokens at the start of `load_history_then` | `src/app/window/repo_watch.rs` | [switch-guard.md](./plan/switch-quiet-v1/switch-guard.md) | done | `b7deeb8e` | A previous repository's history page does not apply after the open generation moves |
| switch-io | Build the open view from the worker payload | `src/app/window/repo_watch.rs` | [switch-io.md](./plan/switch-quiet-v1/switch-io.md) | done | `8f388c0f` | `apply_finished_open` does not walk stashes, the tree, or the ignore set on the UI thread |
| idle-wake | Stop idle clocks | `src/app/window/repo_watch.rs` | [idle-wake.md](./plan/switch-quiet-v1/idle-wake.md) | done | `b5e8cdba` | An unfocused window does not poll status or Tools. The history drain runs only while a page is in flight |
| idle-retain | Drop unused buffers and defer the unfocused archive | `src/app/window/archive_auto.rs` | [idle-retain.md](./plan/switch-quiet-v1/idle-retain.md) | done | `c138dfb1` | Unfocus drops non-visible undo, preview, and search buffers and does not start the archive pack |
| toast-overlay | Park notices on the toast overlay | `src/app/window/island.rs` | [toast-overlay.md](./plan/switch-quiet-v1/toast-overlay.md) | done | `8c035e46` | The repository button no longer shows a notice queue |
| data-button | Remove the Repository data header button | `src/app/window/mod.rs` | [data-button.md](./plan/switch-quiet-v1/data-button.md) | active | — | The header has no `repo_data` control beside Tools |

Run the `active` row only. `switch-guard`, `switch-io`, `idle-wake`,
`idle-retain`, and `toast-overlay` are done. `data-button` removes the
Repository data control beside Tools. It does not resume the deferred
repository-data census.

## Progress log

- 2026-12-19 **toast-overlay** shipped in `8c035e46`. A notice is a toast on the window. The repository button no longer shows a notice queue. **data-button** is next.
- 2026-12-19 **idle-retain** shipped in `c138dfb1`. Leaving the window keeps the open file's undo, drops other undo after writing it, and drops preview text that is not on screen. An unfocused automatic archive waits another 2 minutes.
- 2026-12-18 **idle-wake** shipped in `b5e8cdba`. An unfocused window stops the status refresh and the Tools busy poll. The history drain runs only while a page is loading.
- 2026-12-18 **switch-io** shipped in `8f388c0f`. Opening a repository paints the load bar before ignore rules, the stash list, and the file list are read off the UI thread. Returning shows the folders that were already open.
- 2026-12-18 **switch-guard** shipped in `b7deeb8e`. Choosing another repository drops the previous repository's in-flight history page and waiting file refresh before the new open finishes.
- 2026-12-16 **files-refresh** is complete. `pair-disk-refresh` is `b301fdcf`. No program is active.
- 2026-12-15 **stability-v1** is complete. The annex is archived. Its phase table left this board.

## Deferred

| Concern | Disposition |
|---------|-------------|
| repository-data | Census phases census-measure through census-sync were on board 1.751.0. They remain in the tree, uncommitted. Not this program |
| PDF settings popover | Explicitly deferred: intermittent `pdf_settings_gear_sets_zoom_and_leaves_versions_put` failure |
| Streaming clipboard | Earlier `s3_select_and_copy_during_load` transfer-format failure remains unexplained |
| Panic abort fix | No `RUST_BACKTRACE` and no abort site. Do not schedule a RefCell sweep or an island replacement as that fix |

## Recently completed

| Program | Ended | Pointer |
|---------|-------|---------|
| files-refresh | 2026-12-16 | `pair-disk-refresh` · `b301fdcf` |
| stability-v1 | 2026-12-15 | [archive](./plan/archive/stability-v1/README.md) · `504679a9` |
| Test-failure triage | 2026-11-22 | `d3ab9611` |

## Not on this board

Shipped stack: [PLAN-CONCEPT](./concept/PLAN-CONCEPT.md). Product behavior:
[CLI-GUIDE](../CLI-GUIDE.md). Trust: [SECURITY](../SECURITY.md). Release notes:
[CHANGELOG](../CHANGELOG.md). Historical plans: [archive](./plan/archive/).

## Document history

| Version | Notes |
|---------|--------|
| 1.766.0 | toast-overlay is done in `8c035e46`. data-button is current (2026-12-19) |
| 1.765.0 | idle-retain is done in `c138dfb1`. toast-overlay is current (2026-12-19) |
| 1.764.0 | idle-wake is done in `b5e8cdba`. idle-retain is current (2026-12-18) |
| 1.763.0 | switch-io is done in `8f388c0f`. idle-wake is current (2026-12-18) |
| 1.762.0 | switch-guard is done in `b7deeb8e`. switch-io is current (2026-12-18) |
| 1.761.0 | switch-guard is in the tree and verified. The row stays active until a commit SHA (2026-12-18) |
| 1.760.0 | Register switch-quiet-v1. switch-guard is active (2026-12-18) |
| 1.759.0 | files-refresh is complete. pair-disk-refresh is `b301fdcf`. No program is active (2026-12-16) |
| 1.758.0 | Prune the shipped stability-v1 table. Register files-refresh (`pair-disk-refresh`) (2026-12-16) |
| 1.757.0 | stability-v1 is complete in `504679a9`. The annex is archived. No program is active (2026-12-15) |
| 1.756.0 | repo-open-async is done in `ebda85b3`. panic-record is current (2026-12-15) |
| 1.755.0 | notice-bound is done in `ccbf8d26`. repo-open-async is current (2026-12-15) |
| 1.754.0 | autosave-arm is done in `8703cff4`. notice-bound is current (2026-12-15) |
| 1.753.0 | compare-save is done in `02d3b12e`. autosave-arm is current (2026-12-15) |
| 1.752.0 | Register stability-v1. repository-data leaves the phase table (2026-12-15) |
| 1.751.0 | Last repository-data row. census-sync was current and uncommitted (2026-12-08) |
| 1.737.0 | repository-data replaced the source-managed clone phases (2026-12-08). Versions 1.738.0–1.750.0 were that program's diary |
