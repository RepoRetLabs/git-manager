---
title: "github-publish-v1 — program annex"
description: Owns the open github-publish-v1 annex index (dynamic Push create-if-missing and express GitHub create). Open only while the workboard Optional annex field points here.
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
last_updated: "2026-09-19"
---

# github-publish-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/github-publish-v1/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessors:** [push-v1](../archive/push-v1/) (safe Push) · [github-v3](../archive/github-v3/) S3 (create, no push)

| Field | Value |
|-------|--------|
| **Program id** | `github-publish-v1` |
| **Status** | `active` (S0–S2 shipped; S3 next) |
| **Next phase** | S3 — `open` on the board until implementation starts |
| **L4 owners to update on ship** | S3: [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [src/github/README.md](../../../src/github/README.md) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, locked match model, express create fields, QA T1–T19, master OOO |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active`, `blocked`, or (after S0) the next `open` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/github-publish-v1/` and promote promises to L4.  
5. Never force-push. Never silent GitHub HTTP. Do not open `github.com` in tests.  
6. Folder basename is a **name suggestion** only — not a match key.
