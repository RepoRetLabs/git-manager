---
title: "library-github-pulse-v1 — program annex"
description: Owns the program annex index for Ctrl+O GitHub-mark accent pulse when a worktree needs Pull or Push. Open only while the workboard Optional annex field points here.
version: "1.0.0"
status: active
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

# library-github-pulse-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — opening Ctrl+O still does not open sockets.

| Field | Value |
|-------|--------|
| **Program id** | `library-github-pulse-v1` |
| **Status** | `active` |
| **Next phase** | S1 — must match the board `active` or `blocked` row (same change set) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, QA contracts, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Opening Ctrl+O must not `GET /user/repos`, `ls-remote`, fetch, or clone.  
3. Pulse uses local `library.json` facts (unpublished ahead, cached `pushed_at` vs HEAD).  
4. On program complete: `git mv` this folder to `docs/plan/archive/library-github-pulse-v1/` and promote promises to L4.
