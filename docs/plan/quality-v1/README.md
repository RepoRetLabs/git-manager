---
title: "quality-v1 — program annex"
description: Index of the quality-v1 annex (src/ directory indexes, P4 extract residue, test honesty, remaining ≳1500 splits). Live only while the workboard Optional annex field points here.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/continuity.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-11"
---

# quality-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Index law:** [kit/rules/files.md](../../../kit/rules/files.md) (directory README shape). This program fills **every** navigable dir under `src/` (user overlay; kit stays forward-only for other adopters).  
**Predecessor:** [archive/org-v1](../archive/org-v1/) (`src/` home, P4 split, P7 wrapper). QA of 2026-09-11 is retained in [OOO.md](./OOO.md).

| Field | Value |
|-------|--------|
| **Program id** | `quality-v1` |
| **Status** | `active` |
| **Next phase** | **P6** — must match the board `active` row |
| **L4 owners to update on ship** | Phase-specific: directory READMEs + src-map/continuity (P1); window continuity (P2–P3); CHANGELOG on behavior (P5–P8) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, retained QA, master OOO, phase briefs |

## Rules

1. Do not paste live phase tables into PLAN-CONCEPT.  
2. Do not write extra per-phase files until that phase is `active` on the board (briefs live in OOO.md).  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. New or split dirs under `src/` get a directory-index `README.md` in the **same change set**.  
5. On program complete: `git mv` this folder to `docs/plan/archive/quality-v1/` and promote promises to L4.
