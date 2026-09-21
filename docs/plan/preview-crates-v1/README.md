---
title: "preview-crates-v1 — program annex"
description: Owns the preview-crates-v1 annex index (replace poppler-glib and pixbuf decode with image, resvg, and hayro). Open only while the workboard Optional annex field points here.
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

# preview-crates-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [files-preview-v1](../archive/files-preview-v1/)

| Field | Value |
|-------|--------|
| **Program id** | `preview-crates-v1` |
| **Status** | `active` |
| **Next phase** | S1 — declare crates + rust-version |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked crate model, QA contracts, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Parent fills the active brief before spawn. Children do not edit the workboard.  
3. On program complete: `git mv` this folder to `docs/plan/archive/preview-crates-v1/` and promote promises to L4.
