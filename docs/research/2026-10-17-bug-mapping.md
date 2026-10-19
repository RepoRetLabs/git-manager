---
title: "2026-10-17 bug mapping: Git Excludes File Seal and Safe Saving"
description: Superseded handoff for the excludes seal and Safe Saving. Both are in the working tree. The body is the original 2026-10-17 prompt.
version: "1.3.0"
status: archived
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ../FAILURE-HISTORY.md
  - ../WORKBOARD.md
  - ../../kit/rules/code-density.md
last_updated: "2026-10-19"
---

# Bug mapping, 2026-10-17

Superseded 2026-10-19. The excludes seal lives in `src/worktree/excludes.rs`. Safe Saving is the replace-on-save path, with `*.git-mgr-tmp-*` on the app ignore list. DBG16 stays open in [FAILURE-HISTORY.md](../FAILURE-HISTORY.md) because the write proof is still a text scanner. The sections below are the original handoff. Do not follow the order as open work.

## 1. Summary

This document covers two open bugs in git-manager:

- **Git Excludes File Seal** is built and tested but not finished.
- **Safe Saving** has not been started.

Fix them in order, then fix the kit rule violations, then build the arch-guard guards. Nothing is committed. HEAD is `dbaee7fa`, about 65 files are changed, and the index is empty. Keep all changes uncommitted until one formal commit pass.

## 2. Issue summary

### Git Excludes File Seal

- **Goal:** The app must never write to the user's personal Git excludes file.
- **Issue:** The code had several routes to that file. Closing one route revealed another.
- **Fix:** A read-only wrapper with opaque handles. Code that tries to write the file does not compile.
- **Proof:** 19 seal-breaking tests. All of them must fail to compile.
- **Watcher hang:** The watcher re-read the file, and the read triggered the watcher again. It is fixed by watching exact file names only and bundling repeat refreshes into one.
- **Status:** 1,849 tests pass and none fail. A final review is still needed.
- **Rule:** Every new path to the excludes file goes through the wrapper.

### Safe Saving

- **Goal:** A crash during a save never leaves a half-written file.
- **Approach:** Do this on every autosave:
  1. Write to `.<filename>.git-mgr-tmp-<random>` in the same folder.
  2. Flush the temp file to disk.
  3. Rename it over the original.
  4. Flush the parent folder.
- **Crash leftovers:** A default ignore rule hides leftover temp files. They are never deleted automatically and stay visible.
- **Tips:**
  - Same folder only, because a rename can't cross filesystems.
  - Copy the original file's permissions onto the temp file.
  - Resolve symlinks first, or the rename replaces the link.
  - Make the watcher skip temp file names.
- **Dependency:** The temp-file ignore rule is in the seal work's default rule list.

## 3. Order of operation

1. **Git Excludes File Seal.** Finish and review it.
2. **`ignore.rs` split (optional).** See section 4.
3. **Safe Saving.** Build it.
4. **Arch-guard work.** See section 5.

## 4. Kit rule violations

### `ignore.rs`

The file is 3,261 lines in `src/worktree/` and does four jobs:

1. Rule matching
2. Sealed excludes access
3. Folder watcher
4. Git lookup

Split it into `src/worktree/ignore/` without duplicating code:

| File | Holds |
|---|---|
| `mod.rs` | Re-exports only, no aliases |
| `rules.rs` | Rule matching |
| `excludes_file.rs` | Sealed excludes access |
| `excludes_watch.rs` | Folder watcher |
| `git_answer.rs` | Git lookup |
| `app_rules.rs` | From `app_ignore.rs` |
| `sync_compare.rs` | From `gitignore_sync.rs` |

Add one test file per job and a folder README. `policy.rs` stays put, because it is editor code. If the split needs wider `pub(super)` access, the boundary is wrong.

### Related files

- **`app_ignore.rs`** (246 lines) holds the app's own ignore rules. They live in GSettings and in memory and are never written to any ignore file.
- **`gitignore_sync.rs`** (1,269 lines) is the Sync tracking preview button for `.gitignore`. It writes only the index.

### Crowded folders

- **`src/app/window/`** has 54 files, about 74k lines.
- **`src/worktree/`** has 35 files, about 40k lines, with mixed jobs.

## 5. Arch-guard phases

These are tracked in `docs/WORKBOARD.md` as `arch-guard-v1`, version 1.554.0. All are on hold.

1. **Density caps:** New files stay under 800 lines. Files over 1,500 lines are flagged.
2. **Pre-gate check:** Density runs right after lint and fails fast.
3. **Planning gate:** Each build plan names the module and the job before any code is written.
4. **Dynamic testing:** Tests run for changed files and their dependents only, with one full run at the end.
5. **Wider review charter:** Reviewers also check file shape and test scope.
6. **`ignore.rs` split:** As described in section 4.
7. **Baseline:** Record the 25 oversized files once, after the split, so they can't grow.
8. **Refactor backlog:** Split the `window` and `worktree` folders later.

## Document history

| Version | Notes |
|---------|--------|
| 1.3.0 | Marked superseded. Seal and Safe Saving are in the tree. DBG16 stays open (2026-10-19) |
| 1.2.0 | Original handoff while HEAD was `dbaee7fa` and the index was empty |
