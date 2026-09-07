---
title: "pane-v2 — program annex"
description: Owns the pane-v2 annex index (Tools overlay file-view spring, editor input, no drop shadow). Open only while the workboard Optional annex field points here.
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

# pane-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [pane-v1](../archive/pane-v1/) (overlay vs dock, tabs, VTE) and [repo-v4](../archive/repo-v4/) (Tools content slide).

| Field | Value |
|-------|--------|
| **Program id** | `pane-v2` |
| **Status** | `active` (S0–S3 shipped; archive next) |
| **Next phase** | none |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, evaluation, QA T1–T10, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (file-view spring) |
| [s2.md](./s2.md) | S2 Progress Tracker (editor input) |
| [s3.md](./s3.md) | S3 Progress Tracker (no drop shadow) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Preview Before\|After stays a translate. Do not restore click-away hide.
