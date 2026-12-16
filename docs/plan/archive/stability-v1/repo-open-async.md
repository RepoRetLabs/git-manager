---
title: "repo-open-async"
description: "Brief for moving repository-open Git work off the UI thread with a generation guard."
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

# repo-open-async

**Board row:** `repo-open-async` is `done` in `ebda85b3`.

**Evidence:** [stability-assessment-a](../../../research/stability-assessment-a.md) §1.

## Current state

`load_history_then` in `src/app/window/repo_watch.rs` runs on the UI thread through `git::resolve_git_worktree`, `adopt_pushable_clone`, `git::load_local_branches`, and `git::load_status`. `load_status` includes untracked files and recurses untracked directories. `start_repo_watch` then opens the repository for the main watch, the info-exclude watch, the config watch, and the global-excludes watch, and attaches the monitors before `restore_repo_view`.

`request_live_status` already reads status off the UI thread and drops a stale result with `status_gen`. `request_history_page` does the same with `history_gen`. Those counters own their own results. They do not cover `restore_repo_view` or the monitor set.

`session_switch_rebuilds_library` calls `fill_library` on a switch only when the repository list is open, and on the first open. That rebuild is not this phase.

The leave check at the start of `load_history_then` must keep calling the flush `compare-save` added. This phase does not reimplement that flush.

## Issue

A large or cold repository stalls the whole window, including the repository button, until status and the monitors finish on the UI thread.

## Fix

On the click, store the open path, show that repository’s name on the path button, and paint the existing load bar. Move branch listing, status, and file-monitor attachment off the UI thread. Give this open its own generation. Apply `restore_repo_view` and replace monitors only when that generation still matches the repository now open. Leave `status_gen` and `history_gen` as the owners of status and history results.

Record, in the phase’s CHANGELOG or the test note, which calls remain on the UI thread. Do not add a panic fix.

## Allow

- `src/app/window/repo_watch.rs`
- The test module that already covers repository open, or a test next to `repo_watch.rs`
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- Rewriting compare save, autosave arming, or the notice island
- Moving `fill_library` or deduplicating `start_library_watches`
- Collapsing the four repository opens into a new Git helper as the goal of the phase
- A RefCell sweep, a panic hook, or a claim that this change fixes a crash
- `docs/WORKBOARD.md`

## Exit

A worker result whose generation is older than the open now showing does not call `restore_repo_view` and does not replace the monitor set. The click returns to the UI loop before `git::load_status` finishes. The compare flush from `compare-save` still runs before the open proceeds.

## Fail-first

Name this test before editing the production path. Run it alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `stale_open_generation_skips_restore_and_monitors` | Applying a finished open whose generation does not match the current open leaves `restore_repo_view` uncalled and leaves the monitor set unchanged |

The assertion is the skipped restore and the unchanged monitor set. A sleep is not the proof. If the generation check cannot be reached without the worker, extract the match decision so the test calls it directly. Do not weaken the test to “the function returned.”

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Links retargeted for the archive (2026-12-15) |
| 1.0.2 | Shipped in `ebda85b3` (2026-12-15) |
| 1.0.1 | Board row is active (2026-12-15) |
| 1.0.0 | Brief for a generation-guarded repository open (2026-12-15) |
