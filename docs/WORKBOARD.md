---
title: "Git Manager - Active Workboard"
description: "review-clean-v1 is active. clean-ignored is current."
version: "1.769.0"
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
  - ./plan/archive/switch-quiet-v1/README.md
  - ./plan/archive/stability-v1/README.md
last_updated: "2026-12-19"
---

# Workboard

**Updated:** 2026-12-19

**Primary program:** `review-clean-v1`

**Rules:** [workboard lifecycle](../kit/rules/workboard.md).

Status: `open` not started; `active` current; `blocked` waiting; `done` shipped;
`cancelled` dropped; `deferred` parked. Prefer one `active` row.

## Active program

**review-clean-v1.** The title-bar worktree total stays when the tree is clean.
The card menu can remove ignored files an archive would leave out.

**Evidence:** `recent-slot` is `a4078019`. `clean-ignored` is current.

**L4 docs:** [CLI-GUIDE](../CLI-GUIDE.md) and [CHANGELOG](../CHANGELOG.md) with
each phase. [SECURITY](../SECURITY.md) with `clean-ignored` only.

**Optional annex:** none

**Smoke / gates:** `cargo fmt --check`; kit clippy in [RULES.md](../kit/RULES.md);
focused `cargo test` for a phase. Fail-first follows
[testing.md](../kit/rules/testing.md). No package bump.

## Decisions

| Decision | Required implementation boundary |
|----------|----------------------------------|
| Title-bar slot | Stays beside Local branches. Dirty tooltip is Recent changes. The clean face reads Clean, and its tooltip is Worktree matches the last commit. Copy keeps the diff. Copy summary is the path, branch, last commit, and clean state |
| Clean set | Ignored untracked worktree paths only, the set an archive omits. `.git`, `.git-mgr`, tracked files, and untracked files that are not ignored stay. A link is not followed outside the worktree |
| Clean removal | Deleted on disk after a confirm that names the space. Not the system trash. Nothing to remove is a toast. Refused while that repository is busy or an archive is written |

## Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| recent-slot | Title-bar total stays, with a clean face and a summary copy | `src/app/window/branch_review.rs` | — | done | `a4078019` | Slot stays. Clean face is Clean. Copy summary when the total is zero |
| clean-ignored | Yellow Clean… above Delete Repository… | `src/app/window/library_picker.rs` | — | active | — | Deletes ignored untracked files on disk. `.git-mgr` stays |

## Progress log

- 2026-12-19 **recent-slot** shipped in `a4078019`. The title bar keeps Clean when the worktree matches the last commit. `clean-ignored` is current.
- 2026-12-19 **review-clean-v1** is registered. Ignored untracked files are deleted on disk. `.git-mgr` stays. No annex.
- 2026-12-19 **switch-quiet-v1** is complete. `switch-guard` is `b7deeb8e`, `switch-io` is `8f388c0f`, `idle-wake` is `b5e8cdba`, `idle-retain` is `c138dfb1`, `toast-overlay` is `8c035e46`, and `data-button` is `954cf142`. The annex is archived. No program is active.
- 2026-12-19 **toast-overlay** shipped in `8c035e46`. A notice is a toast on the window. The repository button no longer shows a notice queue.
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
| switch-quiet-v1 | 2026-12-19 | [archive](./plan/archive/switch-quiet-v1/README.md) · `954cf142` |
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
| 1.769.0 | recent-slot is done in `a4078019`. clean-ignored is current (2026-12-19) |
| 1.768.0 | Register review-clean-v1. recent-slot is active. clean-ignored deletes ignored untracked files on disk and keeps `.git-mgr` (2026-12-19) |
| 1.767.0 | switch-quiet-v1 is complete. data-button is `954cf142`. The annex is archived. No program is active (2026-12-19) |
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
