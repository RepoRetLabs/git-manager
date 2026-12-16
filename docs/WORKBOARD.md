---
title: "Git Manager - Active Workboard"
description: "stability-v1 execution board: two-file save, single-file re-arm, bounded notices, open-path stall, then a panic log."
version: "1.756.0"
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
  - ./plan/stability-v1/README.md
  - ./research/stability-assessment-a.md
last_updated: "2026-12-15"
---

# Workboard

**Updated:** 2026-12-15

**Primary program:** `stability-v1`

**Rules:** [workboard lifecycle](../kit/rules/workboard.md).

Status: `open` not started; `active` current; `blocked` waiting; `done` shipped;
`cancelled` dropped; `deferred` parked. Prefer one `active` row.

## Active program

**Goal:** Stop two-file edits from disappearing, re-arm single-file autosave
where the timer is dropped, keep repository-button notices bounded, and take
repository-open Git work off the UI thread. Record the next panic. Do not
treat any of that as an identified abort fix.

**Evidence:** [stability-assessment-a](./research/stability-assessment-a.md).
[stability-assessment-b](./research/stability-assessment-b.md) is a broader
defect list and is not this program.

**L4 docs to update:** [CLI-GUIDE](../CLI-GUIDE.md) and [CHANGELOG](../CHANGELOG.md)
when a phase ships. [SECURITY](../SECURITY.md) changes only in `panic-record`.

**Optional annex:** [docs/plan/stability-v1/](./plan/stability-v1/README.md)

**Smoke / gates:** `cargo fmt --check`; kit clippy in [RULES.md](../kit/RULES.md);
focused `cargo test` for the phase. Fail-first follows
[testing.md](../kit/rules/testing.md). No package bump.

## Decisions

| Decision | Required implementation boundary |
|----------|----------------------------------|
| Two-file Editor panes persist | Each Editor pane writes its own path through the existing jailed `write_file`. Preview stays read-only. Flush both panes before a selection change, a repository switch, and close |
| Single-file gaps stay on that buffer | Thaw and the end of loading re-arm autosave when the buffer is dirty. `ChangedOnDisk` keeps the typed text and offers write or reload |
| Notices stay on the repository button | One current notice, identical titles coalesce, the queue has a cap, and one timeout owns dismissal. A custom title has one parent. `os-notifications` stays unused |
| Open path leaves the UI thread | The click stores the path and paints the existing load bar. Branch listing, status, and monitors apply only when that open's generation still matches. `fill_library` stays where it is |
| Crashes stay unassigned | No abort site is in the evidence. `panic-record` writes a local log. It does not change editor, notice, or open behavior |
| One phase at a time | The child edits the active brief's allow list only, and does not edit this board. The parent records status and the commit SHA |

## Phases

| ID | Work | File | Draft | Status | Commit | Notes |
|----|------|------|-------|--------|--------|-------|
| compare-save | Flush both Editor panes through `write_file` | `src/host/linux/common/worktree/editor.rs` | [brief](./plan/stability-v1/compare-save.md) | done | `02d3b12e` | Preview does not write. Selection, repository switch, and close flush both panes |
| autosave-arm | Re-arm a dirty single-file buffer and recover `ChangedOnDisk` | `src/host/linux/common/worktree/editor.rs` | [brief](./plan/stability-v1/autosave-arm.md) | done | `8703cff4` | Thaw and end of load re-arm. The quiet interval stays 1500 ms |
| notice-bound | Cap the repository-button queue and parent a custom title once | `src/app/window/island.rs` | [brief](./plan/stability-v1/notice-bound.md) | done | `ccbf8d26` | The button still opens the list. This phase does not fix a panic |
| repo-open-async | Apply branch, status, and monitors only for the current open | `src/app/window/repo_watch.rs` | [brief](./plan/stability-v1/repo-open-async.md) | done | `ebda85b3` | A stale generation does not restore the view or replace monitors. This phase does not fix a panic |
| panic-record | Write the next panic message and location to a local log | `src/main.rs` | [brief](./plan/stability-v1/panic-record.md) | active | — | No file bytes. SECURITY names the log. This phase does not fix a panic |

## Progress log

- 2026-12-15 **repo-open-async** shipped in `ebda85b3`. Choosing a repository shows its name and a load bar while branches and status finish. An older open does not replace the view or the file watches. **panic-record** is next.
- 2026-12-15 **notice-bound** shipped in `ccbf8d26`. The repository button still opens the list while a notice is showing. The same notice is not repeated, and waiting notices stay within a small cap. **repo-open-async** is next.
- 2026-12-15 **autosave-arm** shipped in `8703cff4`. A dirty file keeps auto-save after thaw and after loading. A file changed on disk asks to write or reload. **notice-bound** is next.
- 2026-12-15 **compare-save** shipped in `02d3b12e`. Both Editor panes flush through the jailed write. **autosave-arm** is next.
- 2026-12-15 Registered **stability-v1**. Evidence is stability-assessment-a. Assessment B is not the contract.
- 2026-12-15 Removed the **repository-data** phase table and its log. That work stays in the tree, uncommitted, and is deferred below. Board 1.751.0 was the last census row.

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
| Test-failure triage | 2026-11-22 | `d3ab9611` |

## Not on this board

Shipped stack: [PLAN-CONCEPT](./concept/PLAN-CONCEPT.md). Product behavior:
[CLI-GUIDE](../CLI-GUIDE.md). Trust: [SECURITY](../SECURITY.md). Release notes:
[CHANGELOG](../CHANGELOG.md). Historical plans: [archive](./plan/archive/).

## Document history

| Version | Notes |
|---------|--------|
| 1.756.0 | repo-open-async is done in `ebda85b3`. panic-record is current (2026-12-15) |
| 1.755.0 | notice-bound is done in `ccbf8d26`. repo-open-async is current (2026-12-15) |
| 1.754.0 | autosave-arm is done in `8703cff4`. notice-bound is current (2026-12-15) |
| 1.753.0 | compare-save is done in `02d3b12e`. autosave-arm is current (2026-12-15) |
| 1.752.0 | Register stability-v1. repository-data leaves the phase table (2026-12-15) |
| 1.751.0 | Last repository-data row. census-sync was current and uncommitted (2026-12-08) |
| 1.737.0 | repository-data replaced the source-managed clone phases (2026-12-08). Versions 1.738.0–1.750.0 were that program's diary |
