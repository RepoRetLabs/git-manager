---
title: "stash-ui-v1 — program annex"
description: Owns the stash-ui-v1 annex index. Open only while the workboard Optional annex field points here.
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
last_updated: "2026-09-16"
---

# stash-ui-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/stash-ui-v1/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**OOO:** [OOO.md](./OOO.md)

| Field | Value |
|-------|--------|
| **Program id** | `stash-ui-v1` |
| **Status** | `active` |
| **Next phase** | **P2** — must match the board `active` row (same change set) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md); [CHANGELOG.md](../../../CHANGELOG.md); [SECURITY.md](../../../SECURITY.md) only if Writes change (P4) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Diagnosis, goals, QA contracts, master OOO, verify, risks |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/stash-ui-v1/` and promote promises to L4.
