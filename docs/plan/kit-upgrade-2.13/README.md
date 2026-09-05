---
title: "kit-upgrade-2.13 — program annex"
description: Owns the kit-upgrade-2.13 annex index (README + OOO). Open only while the workboard Optional annex field points here.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/UPGRADE.md
  - ../../../kit/RULES.md
last_updated: "2026-09-04"
---

# kit-upgrade-2.13

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Upgrade:** [kit/UPGRADE.md](../../../kit/UPGRADE.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) *(mission peer; no root PLAN.md)*

| Field | Value |
|-------|--------|
| **Program id** | `kit-upgrade-2.13` |
| **Status** | `active` |
| **Next phase** | K3 |
| **L4 owners to update on ship** | `kit/RULES.md` · `kit/UPGRADE.md` · `CHANGELOG.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, constraints, master OOO, verify, risks |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/kit-upgrade-2.13/` and promote promises to L4.
