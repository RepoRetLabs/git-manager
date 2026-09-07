---
title: "repo-v1 — program annex"
description: Open repo-v1 annex (Repository|Commits hybrid sidebar). Live board is docs/WORKBOARD.md; L4 owners stay README, PLAN-CONCEPT, SECURITY, and git-mgr(1).
version: "1.0.1"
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
last_updated: "2026-09-06"
---

# repo-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [work-v2](../archive/work-v2/) (unified Changes/History switcher).

| Field | Value |
|-------|--------|
| **Program id** | `repo-v1` |
| **Status** | `active` (S1 shipping) |
| **Next phase** | none (S1 last) |
| **L4 owners to update on ship** | S1: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY · `kit/RULES.md` (authority map) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/repo-v1/` and promote promises to L4.
