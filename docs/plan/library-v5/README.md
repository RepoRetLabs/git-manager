---
title: "library-v5 — program annex"
description: Open library-v5 annex (Ctrl+O GitHub catalog button on the Repositories heading). Linked from the workboard Optional annex field.
version: "1.0.0"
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
last_updated: "2026-09-20"
---

# library-v5

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [library-v4](../archive/library-v4/) (collapsed Ctrl+O GitHub expander)

| Field | Value |
|-------|--------|
| **Program id** | `library-v5` |
| **Status** | `active` |
| **Next phase** | S1 — must match the board `active` row (same change set after S0) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [README.md](../../../README.md) · [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · catalogs `src/app/window/README.md` · `src/github/README.md` · `src/library/README.md` |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, QA contracts, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Keep **Next phase** matched to the board `active` or `blocked` row.  
3. Opening Ctrl+O must not `GET /user/repos`. Opening the GitHub catalog is explicit.  
4. Clone is confirmed `auth-git2` into the projects grant. This program does not `git pull`.  
5. On program complete: `git mv` this folder to `docs/plan/archive/library-v5/` and promote promises to L4.
