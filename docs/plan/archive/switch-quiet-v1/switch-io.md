---
title: "switch-io"
description: "Brief for building the open view from the worker payload so the UI thread does not walk stashes, the tree, or the ignore set."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ./switch-guard.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# switch-io

**Board row:** `switch-io` is `done` in `8f388c0f`.

**Order:** [OOO.md](./OOO.md) §4. `switch-guard` shipped in `b7deeb8e`.

## Current state

`read_repository_open` in `src/app/window/repo_watch.rs` returns branches, status, the selected branch name, and a watch plan. It does not return the stash list, the root visible rows, or an `IgnoreSet`.

`load_history_then` calls `reset_repo_view` before `show_open_load_bar` when the open isolates the view. `reset_repo_view` in `src/host/linux/common/ui/files_tree.rs` calls `rebuild_ignore_set` on the UI thread.

`apply_finished_open` fills the branch list, may request history, installs watches, stores `pending_status`, then calls `apply_sidebar_mode` and `restore_repo_view`. Changes mode calls `refresh_changes`. That calls `sync_ignore_index`, and `fill_stashes` calls `git::list_stashes`. Files mode calls `refresh_tree`, which calls `git::source_owned_paths`, `workdir::flatten_visible`, and `workdir::list_children`.

`refresh_ignore_surfaces` calls `refresh_changes` after it has already noted the open repository.

## Issue

Stale tokens already move before the open worker starts. The UI thread still lists stashes, lists children, and rebuilds the ignore set in order to finish the open. A large index freezes the window before the load bar paints.

## Fix

1. Extend `read_repository_open` so the finished value carries the stash list, the root visible rows, and the `IgnoreSet` snapshot. `apply_finished_open` builds the sidebar and the tree from those values.
2. Remove the UI-thread calls that `refresh_changes` makes on this path: `sync_ignore_index`, `git::list_stashes`, and `refresh_tree` → `git::source_owned_paths` / `workdir::flatten_visible`. Leave stage and commit callers of `refresh_changes` unchanged.
3. `refresh_ignore_surfaces` calls `request_live_status`. It does not call `refresh_changes` after `pending_status` was taken. Ignore dimming still paints from data already in memory when `changes_status_unchanged` is true.
4. Move `rebuild_ignore_set` out of `reset_repo_view`. The open worker owns it. `show_open_load_bar` can paint before that walk finishes.
5. If rapid switches still peg CPU after the exit holds, keep a single in-flight `read_repository_open`. `schedule_repository_read` may store its timeout id for that. Do not kill threads.

## Allow

- `src/app/window/repo_watch.rs`
- `src/host/linux/common/ui/files_tree.rs` only for `rebuild_ignore_set` / `refresh_tree` call sites this exit names
- `src/git/stash.rs` if the worker must return the existing stash list
- Tests beside those files
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- A new crate, a `git` subprocess, a fetch, or killing threads
- Stage and commit callers of `refresh_changes`
- The history poll period
- `src/app/window/island.rs`, `repo_data`, or a claim that this fixes a panic
- `docs/WORKBOARD.md`

## Exit

`apply_finished_open` does not walk stashes, the tree, or the ignore set on the UI thread.

## Fail-first

Name this test before editing the production path. Run it alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `finished_open_does_not_list_stashes_or_children` | A finished open whose payload already contains the stash list and the root rows does not call `git::list_stashes` or `list_children` on the thread that applies it |

A sleep is not the proof. The current tree still lists stashes and children from `apply_sidebar_mode` and `refresh_tree` on the UI thread, so that assertion fails.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Links retargeted for the archive (2026-12-19) |
| 1.0.1 | Shipped in `8f388c0f` (2026-12-18) |
| 1.0.0 | Brief for the active phase (2026-12-18) |
