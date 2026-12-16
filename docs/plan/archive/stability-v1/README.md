---
title: "stability-v1 — program annex"
description: "Archived stability-v1 annex. Shipped behavior is in CLI-GUIDE, CHANGELOG, and SECURITY."
version: "1.0.5"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../research/stability-assessment-a.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../kit/rules/workboard.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-15"
---

# stability-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; stability-v1 is complete.

**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)

**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)

**Evidence:** [stability-assessment-a](../../../research/stability-assessment-a.md). [stability-assessment-b](../../../research/stability-assessment-b.md) is not the order of work.

| Field | Value |
|-------|--------|
| **Program id** | `stability-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) and [CHANGELOG.md](../../../../CHANGELOG.md). [SECURITY.md](../../../../SECURITY.md) only in `panic-record` |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, and the link back to the workboard |
| [compare-save.md](./compare-save.md) | Flush both Editor panes through `write_file` before leaving the pair |
| [autosave-arm.md](./autosave-arm.md) | Re-arm a dirty single-file buffer after thaw and load, and recover `ChangedOnDisk` |
| [notice-bound.md](./notice-bound.md) | Cap the repository-button queue and give a custom title one parent |
| [repo-open-async.md](./repo-open-async.md) | Apply branch, status, and monitors only for the open that is still current |
| [panic-record.md](./panic-record.md) | Write the next panic message and location to a local log |

## Order

Run the board’s `active` row only. The order is the dependency order:

1. `compare-save` — repository switch and selection already leave through `editor_needs_leave`. That check has to see both panes before the open path moves off the UI thread.
2. `autosave-arm` — same editor files, a different proof. It starts after `compare-save` so the two write paths are not edited together.
3. `notice-bound` — open failures already call `post_toast` on the repository button. Bound that queue before the open path starts posting from a worker.
4. `repo-open-async` — calls the flush from `compare-save`. It does not reimplement save, and it does not move `fill_library`.
5. `panic-record` — records the next exit. A crash during an earlier phase is captured with `RUST_BACKTRACE=1`. This phase does not fix an abort.

## Rules

1. Do not edit `docs/WORKBOARD.md` from a phase. The parent sets status and the commit SHA.
2. Start a brief only when its row is `active`.
3. One allow list per phase. A file shared with a later brief is edited only for this brief’s exit.
4. Promote shipped behavior to CLI-GUIDE and CHANGELOG in the same change set as the phase. This annex is not that contract.
5. Do not claim a phase fixed a panic. No abort site is identified.
6. This folder is archaeology under `docs/plan/archive/stability-v1/`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.5 | Program complete. Archived after panic-record `504679a9` (2026-12-15) |
| 1.0.4 | repo-open-async shipped in `ebda85b3`. Next phase is panic-record (2026-12-15) |
| 1.0.3 | notice-bound shipped in `ccbf8d26`. Next phase is repo-open-async (2026-12-15) |
| 1.0.2 | autosave-arm shipped in `8703cff4`. Next phase is notice-bound (2026-12-15) |
| 1.0.1 | compare-save shipped in `02d3b12e`. Next phase is autosave-arm (2026-12-15) |
| 1.0.0 | Open the annex. Next phase is compare-save (2026-12-15) |
