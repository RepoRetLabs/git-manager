---
title: "library-github-pulse-v1 — program annex"
description: Archived library-github-pulse-v1 annex (Ctrl+O GitHub-mark accent pulse when a worktree needs Pull or Push). Read CHANGELOG, CLI-GUIDE, and SECURITY for shipped copy.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./OOO.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-20"
---

# library-github-pulse-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; library-github-pulse-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `library-github-pulse-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) · [SECURITY.md](../../../../SECURITY.md) · [CHANGELOG.md](../../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, QA contracts, master order of operations |

## Rules

1. S0–S1 are shipped. This annex is archived.  
2. Opening Ctrl+O must not `GET /user/repos`, `ls-remote`, fetch, or clone.  
3. Pulse uses local `library.json` facts (unpublished ahead, cached `pushed_at` vs HEAD).  
4. This folder is archaeology under `docs/plan/archive/library-github-pulse-v1/`.
