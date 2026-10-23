---
title: "md-modular-v1 — program annex"
description: "Owns the program annex index for moving Markdown GTK modules into src/markdown/ as single-job noun files before resuming P4."
version: "1.0.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/rules/files.md
last_updated: "2026-10-22"
---

# md-modular-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
Depth is `docs/plan/<id>/`; after archive, apply the substitution table in the [workboard archive checklist](../../../kit/rules/workboard.md#archive-annex-checklist).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md) · [kit/rules/files.md](../../../kit/rules/files.md)

| Field | Value |
|-------|-------|
| **Program id** | `md-modular-v1` |
| **Status** | `active` |
| **Next phase** | `m5-p4-link-panel-fix` — matches the board `active` row |
| **L4 owners to update on ship** | `kit/RULES.md`, `src/README.md`, `src/markdown/README.md`, `src/worktree/README.md`, `docs/project_build/src-map.md`, `docs/project_build/continuity.md`, `CHANGELOG.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, non-goals, master OOO, target `src/markdown/` layout, verify, risks |

## Rules

1. Do not paste this phase table into [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md).
2. Keep **Next phase** matched to the board `active` or `blocked` row.
3. All Markdown feature work (including `p4` Link Helper) stays paused until `src/markdown/` owns its GTK modules and each leaf complies with [kit/rules/files.md](../../../kit/rules/files.md) and [kit/rules/code-density.md](../../../kit/rules/code-density.md).
4. On program complete: `git mv` this folder to `docs/plan/archive/md-modular-v1/` and promote promises to L4.
