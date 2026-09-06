---
title: "push-v1 — program annex"
description: Owns the push-v1 annex index (safe Push: fetch, compare HEAD to origin, pause before overwrite). Open only while the workboard Optional annex field points here.
version: "1.0.2"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ./OOO.md
  - ./s1.md
last_updated: "2026-09-06"
---

# push-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/push-v1/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [github-v3](../archive/github-v3/) parked Git Pull / ahead-behind as a Git program.

| Field | Value |
|-------|--------|
| **Program id** | `push-v1` |
| **Status** | `active` (S0–S1 shipped; S2 next) |
| **Next phase** | S2 — must match the board `open` / `active` / `blocked` row (same change set) |
| **L4 owners to update on ship** | S1: none (API + tests). S2: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Safe-Push feature map, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (classify HEAD vs upstream) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` (or next `open`) row.  
4. This is a **Git** program (primary-menu Push). It is not GitHub-pane work.  
5. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
6. Never force-push. Never silent fetch. Do not open `github.com` in tests.
