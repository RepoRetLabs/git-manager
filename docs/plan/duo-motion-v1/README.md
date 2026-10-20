---
title: "duo-motion-v1 — program annex"
description: Owns the duo-motion annex index. Open only while the workboard Optional annex field points here.
version: "1.0.6"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-10-20"
---

# Duo motion

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — the live primary is `markdown-enhance-v1`. This pack waits on review and is linked from that board’s Deferred table.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission (not todos):** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md). There is no root `PLAN.md`.

| Field | Value |
|-------|--------|
| **Program id** | `duo-motion-v1` |
| **Status** | review — not the live primary |
| **Next phase** | none — `compare-home` cancelled |
| **L4 owners to update on ship** | `CLI-GUIDE.md`, `CHANGELOG.md`, `src/worktree/README.md`, `src/app/window/README.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link back to the board |
| [OOO.md](./OOO.md) | Order of operations, file map, active-phase brief |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.
2. **Next phase** stays aligned with the board. None is open after `compare-home` was cancelled.
3. Later phases get a full brief when they become `active`. The map in [OOO.md](./OOO.md) is the allow list until then.
4. Promises ship on the L4 owners. This annex is not a product contract.
5. `density.py` is a report. A file over 800 or 1,500 lines is not a failed phase.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | Live primary moved to `markdown-enhance-v1`. This pack waits on review (2026-10-20) |
| 1.0.5 | `compare-home` cancelled. No next phase (2026-10-19) |
| 1.0.4 | Next phase `compare-home`. `host-island` is in the tree, commit `—` (2026-10-19) |
| 1.0.3 | Next phase `host-island`. `duo-clock` is in the tree, commit `—` (2026-10-19) |
| 1.0.2 | Next phase `duo-clock`. `duo-load`, `duo-rest`, and `duo-tuck` are in the tree, commit `—` (2026-10-19) |
| 1.0.1 | Next phase `duo-rest`. `duo-load` is in the tree, commit `—` (2026-10-19) |
| 1.0.0 | Open annex. Next phase `duo-load` (2026-10-19) |
