---
title: "files-ux-v2 — program annex"
description: Owns the files-ux-v2 annex (path done-dot hugs path text; markdown Preview image block spacing). Open only while the workboard Optional annex field points here.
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
last_updated: "2026-09-21"
---

# files-ux-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessors:** [archive/files-ux-v1](../archive/files-ux-v1/) · [archive/md-v1](../archive/md-v1/) · [archive/md-v2](../archive/md-v2/)

| Field | Value |
|-------|--------|
| **Program id** | `files-ux-v2` |
| **Status** | `active` |
| **Next phase** | S1 — must match the board `active` row (same change set) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked models, QA contracts, master order of operations, phase briefs |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Preview stays GTK, not WebKit. Image bytes stay jailed.  
3. Path done-dot sits immediately after the path glyphs (not the 240px button End).  
4. Markdown Preview images use the same block gap as prose; they do not reserve native pixel height.  
5. On program complete: `git mv` this folder to `docs/plan/archive/files-ux-v2/` and promote promises to L4.
