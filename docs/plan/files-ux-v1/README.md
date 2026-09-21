---
title: "files-ux-v1 — program annex"
description: Owns the open files-ux-v1 annex (path done-dot baseline, Files drag/paste, markdown Preview images, Tools-open covering Preview). Linked from the workboard Optional annex field.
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
last_updated: "2026-09-21"
---

# files-ux-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessors:** [files-preview-v1](../archive/files-preview-v1/) · [md-v1](../archive/md-v1/) · [md-v3](../archive/md-v3/) · [pane-v2](../archive/pane-v2/)

| Field | Value |
|-------|--------|
| **Program id** | `files-ux-v1` |
| **Status** | `active` |
| **Next phase** | S5 — Files drag hover, 1 s expand, placement marker |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [SECURITY.md](../../../SECURITY.md) only if jail/paste trust copy changes |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked models, QA contracts, master order of operations, phase briefs |

## Rules

1. Do not start a product phase until it is `active` on the workboard.  
2. One child per `active` phase. Parent owns the board SHA, CHANGELOG, and Progress Tracker.  
3. Preview stays GTK, not WebKit. Image bytes stay jailed. OS paste copies; it does not move.  
4. Surgical edits on window shell, worktree editor, and markdown IR ([continuity](../../project_build/continuity.md)).  
5. On program complete: `git mv` this folder to `docs/plan/archive/files-ux-v1/` and promote promises to L4.
