---
title: "history-list-v1 — program annex"
description: Owns the open history-list-v1 annex index (windowed History rows, paged git walk). Linked from the workboard Optional annex field.
version: "1.0.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../CLI-GUIDE.md
  - ../../../SECURITY.md
  - ./OOO.md
last_updated: "2026-09-18"
---

# history-list-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**OOO:** [OOO.md](./OOO.md)

| Field | Value |
|-------|--------|
| **Program id** | `history-list-v1` |
| **Status** | `active` |
| **Next phase** | **P2** — must match the board `active` or `blocked` row (same change set) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) History paragraph; [CHANGELOG.md](../../../CHANGELOG.md); [src/git/README.md](../../../src/git/README.md) / [src/app/window/README.md](../../../src/app/window/README.md) if public helpers are named; [SECURITY.md](../../../SECURITY.md) only if Writes/network change (not planned) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, QA contracts, diagnosis, master OOO, verify, risks |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/history-list-v1/` and promote promises to L4.
