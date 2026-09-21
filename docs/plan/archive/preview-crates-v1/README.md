---
title: "preview-crates-v1 — program annex"
description: Archived preview-crates-v1 annex (image/resvg/hayro decode; poppler-glib FFI removed). Read CHANGELOG, CLI-GUIDE, and SECURITY for shipped copy.
version: "1.0.4"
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

# preview-crates-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; preview-crates-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessor:** [files-preview-v1](../files-preview-v1/)

| Field | Value |
|-------|--------|
| **Program id** | `preview-crates-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) · [SECURITY.md](../../../../SECURITY.md) · [CHANGELOG.md](../../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked crate model, QA contracts, master order of operations |

## Rules

1. S0–S4 are shipped. This annex is archived.  
2. Preview decode is `image` / `resvg` / `hayro` into GTK `MemoryTexture`. Not poppler-glib, not WebKit.  
3. This folder is archaeology under `docs/plan/archive/preview-crates-v1/`.
