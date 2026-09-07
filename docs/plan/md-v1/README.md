---
title: "md-v1 — program annex"
description: Owns the md-v1 annex index (native GTK markdown Preview/Source on the Repository editor, no WebKit). Open only while the workboard Optional annex field points here.
version: "1.0.3"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
last_updated: "2026-09-07"
---

# md-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v6](../archive/repo-v6/) (tree filter polish).

| Field | Value |
|-------|--------|
| **Program id** | `md-v1` |
| **Status** | `active` (S0–S3 shipped; archive next) |
| **Next phase** | none |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY.md |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, evaluation, QA T1–T20, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (parser IR) |
| [s2.md](./s2.md) | S2 Progress Tracker (Preview/Source) |
| [s3.md](./s3.md) | S3 Progress Tracker (fences + jailed images) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. No WebKit. Preview never writes disk. Ctrl+F stays editor Find.
