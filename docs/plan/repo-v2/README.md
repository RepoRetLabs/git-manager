---
title: "repo-v2 — program annex"
description: Owns the open repo-v2 annex (tree accent, click, single-pane file, edit + undo + Save, and Find/Replace shipped; program complete pending archive). Live board is docs/WORKBOARD.md.
version: "1.0.4"
status: draft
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

# repo-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [archive/repo-v1](../archive/repo-v1/) (Repository \| Commits hybrid + jailed file tree).  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`).

| Field | Value |
|-------|--------|
| **Program id** | `repo-v2` |
| **Status** | `active` (S0–S4 done; pending archive) |
| **Next phase** | none (program complete pending archive) |
| **L4 owners to update on ship** | S4: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · chrome shortcuts · SECURITY (Find/Replace is not a write) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, goals, QA T1–T20, master OOO, verify, risks |
| [s1.md](./s1.md) | S1 Progress Tracker (accent + pointer click; T1–T5) |
| [s2.md](./s2.md) | S2 Progress Tracker (single-pane file + display path; T6–T10) |
| [s3.md](./s3.md) | S3 Progress Tracker (edit + undo + Save; T11–T16) |
| [s4.md](./s4.md) | S4 Progress Tracker (Find/Replace; T17–T20) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/repo-v2/` and promote promises to L4.  
5. Do not feed Repository files through Before \| After `PreviewPane` / `FileSides`.
