---
title: "files-preview-v1 — program annex"
description: Archived files-preview-v1 annex (jailed image/PDF preview, Files paste/deselect, task-complete chrome, published Undo hide). Read CHANGELOG, CLI-GUIDE, and SECURITY for shipped copy.
version: "1.0.6"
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

# files-preview-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; files-preview-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessors:** [md-v1](../md-v1/) · [md-v2](../md-v2/) · [local-v1](../local-v1/) · [runtime-v1](../runtime-v1/)

| Field | Value |
|-------|--------|
| **Program id** | `files-preview-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) · [SECURITY.md](../../../../SECURITY.md) · [CHANGELOG.md](../../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked models, QA contracts, master order of operations |

## Rules

1. S0–S6 are shipped. This annex is archived.  
2. Preview stays GTK/cairo, not WebKit. Image/PDF bytes are jailed; SVG must not open sockets.  
3. **Undo last commit** stays unpublished-only and is hidden when the tip is on upstream.  
4. This folder is archaeology under `docs/plan/archive/files-preview-v1/`.
