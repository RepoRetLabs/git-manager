---
title: "warn-hygiene-v1 — program annex"
description: Owns the open warn-hygiene-v1 annex (git-mgr release unused warnings, test-only vs keep-set, kit Domain A/B). Live while the workboard Optional annex field points here.
version: "1.0.3"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-20"
---

# warn-hygiene-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [quality-v1](../archive/quality-v1/) (indexes and extract residue; not this warning budget)

| Field | Value |
|-------|--------|
| **Program id** | `warn-hygiene-v1` |
| **Status** | `active` |
| **Next phase** | P4 — security follow-through; GUI token refresh deferred |
| **L4 owners to update on ship** | [CHANGELOG.md](../../../CHANGELOG.md); [SECURITY.md](../../../SECURITY.md) only if an unwired trust path is promoted; catalog READMEs only if a listed `src/` leaf’s public helpers move |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Warning classes, security eval, QA T1–T20, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write a later phase’s implementation brief until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Do not `cargo fix` a re-export that tests reach via `super::`. Do not delete deny-list enum variants or token-refresh parsers.  
5. Do not stage `certification/last_certification.*`.  
6. On program complete: `git mv` this folder to `docs/plan/archive/warn-hygiene-v1/` and promote promises to L4.
