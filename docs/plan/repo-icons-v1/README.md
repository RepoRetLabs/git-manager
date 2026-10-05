---
title: "repo-icons-v1 — program annex"
description: Owns the open repo-icons-v1 annex (per-repo `.git-mgr/data/icon.svg` for Ctrl+O and catalog logos). Linked from docs/WORKBOARD.md.
version: "1.0.3"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./change-icon-help.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../kit/rules/workboard.md
  - ../../project_build/git-mgr-dir.md
last_updated: "2026-10-04"
---

# repo-icons-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Layout:** [git-mgr-dir.md](../../project_build/git-mgr-dir.md)

| Field | Value |
|-------|--------|
| **Program id** | `repo-icons-v1` |
| **Status** | `active` |
| **Next phase** | S3 — optional **Choose SVG…** writes only `.git-mgr/data/icon.svg` |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [SECURITY.md](../../../SECURITY.md) (cite icon.svg under Untrusted content if needed) · [git-mgr-dir.md](../../project_build/git-mgr-dir.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, constraints, master order of operations |
| [change-icon-help.md](./change-icon-help.md) | Pointer. Shipped how-to is [repository_icon.md](../../../src/app/help/repository_icon.md) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Uncloned GitHub icons stay deferred until Phase 4.  
5. On program complete: `git mv` this folder to `docs/plan/archive/repo-icons-v1/` and promote promises to L4.
