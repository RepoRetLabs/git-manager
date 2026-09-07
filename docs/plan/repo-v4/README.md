---
title: "repo-v4 — program annex"
description: Owns the open repo-v4 annex index (tree menu host, jailed Rename, New file/folder accels, Tools content slide). Active only while the workboard Optional annex field points here.
version: "1.0.4"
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
last_updated: "2026-09-07"
---

# repo-v4

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v3](../archive/repo-v3/) (History last, action row, right-click). This program is menu host, Rename, accels, and Tools content slide.

| Field | Value |
|-------|--------|
| **Program id** | `repo-v4` |
| **Status** | `active` |
| **Next phase** | none — S4 last phase; archive after ship |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY (Rename) · chrome shortcuts |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, QA T1–T16, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (menu host) |
| [s2.md](./s2.md) | S2 Progress Tracker (Rename + F2) |
| [s3.md](./s3.md) | S3 Progress Tracker (New file/folder accels) |
| [s4.md](./s4.md) | S4 Progress Tracker (Tools content slide) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/repo-v4/` and promote promises to L4.
