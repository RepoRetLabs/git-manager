---
title: "repo-v3 — program annex"
description: Owns the open repo-v3 annex index (History last on Commits, tree-action row, Repository right-click). Active only while the workboard Optional annex field points here.
version: "1.0.2"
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

# repo-v3

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v2](../archive/repo-v2/) (tree accent, click, jailed editor). This program is sidebar **chrome**, not another editor.

| Field | Value |
|-------|--------|
| **Program id** | `repo-v3` |
| **Status** | `active` |
| **Next phase** | none — S2 last phase; archive after ship |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, QA T1–T10, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (History last + action row) |
| [s2.md](./s2.md) | S2 Progress Tracker (right-click menu) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/repo-v3/` and promote promises to L4.
