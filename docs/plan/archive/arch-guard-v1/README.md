---
title: "arch-guard-v1"
description: "Archived record of the 2026-10-17 code-shape program. Density report, ignore split, and DBG18 save are in the prepared change set."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/code-density.md
  - ../README.md
last_updated: "2026-10-19"
---

# arch-guard-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md). This pack is archaeology.
**Registered:** 2026-10-17. Moved off the live board 2026-10-18. Ships in 0.5.0.

## What landed

| ID | Result |
|---|---|
| `ag-rules` | `kit/rules/code-density.md` lists line budgets. It does not fail a build |
| `ag-check` | `src/build/density.py` exits 0 |
| `ag-test` | `src/build/test_scope.py` lists changed test modules |
| `ag-plan` / `ag-review` | A step names the module and its one job. A listed file is not a failed build |
| `ag-split` | `ignore.rs` re-exports. `ignore_rules.rs` matches. `excludes.rs` holds the seal |
| `ag-baseline` | `src/build/density-baseline.txt` is a snapshot. Growth is not frozen |
| Stop-tracking scopes | Shared, repository, machine, and app notes |
| DBG18 | A save replaces the file. `*.git-mgr-tmp-*` is an app ignore rule |

`ignore_rules.rs` is one job and may stay over 800 lines.

## Parked

`ag-refactor` stays deferred. It would split `src/app/window/` and `src/worktree/` later. It is not the next task.

## Still open elsewhere

DBG16 stays open in [FAILURE-HISTORY.md](../../../FAILURE-HISTORY.md). The excludes path is private to `excludes.rs`. The write proof is still a text scanner, and `repo_watch.rs` is allowlisted.
