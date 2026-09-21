---
title: "files-preview-v1 — program annex"
description: Owns the files-preview-v1 annex index (jailed media preview, Files paste/deselect, task-complete chrome, published Undo hide). Open only while the workboard Optional annex field points here.
version: "1.0.4"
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

# files-preview-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessors:** [md-v1](../archive/md-v1/) · [md-v2](../archive/md-v2/) · [local-v1](../archive/local-v1/) · [runtime-v1](../archive/runtime-v1/)

| Field | Value |
|-------|--------|
| **Program id** | `files-preview-v1` |
| **Status** | `active` |
| **Next phase** | S5 — path done-dot right; no Ctrl+O prefix complete-dot |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked models, QA contracts, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Parent fills the active brief before spawn. Children do not edit the workboard or start the next phase.  
5. On program complete: `git mv` this folder to `docs/plan/archive/files-preview-v1/` and promote promises to L4.
