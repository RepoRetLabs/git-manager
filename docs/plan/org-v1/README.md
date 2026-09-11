---
title: "org-v1 — program annex"
description: Index of the org-v1 annex (src/ home for programming source, noun segments, evaluation remediations). Live only while the workboard Optional annex field points here.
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
  - ../../../kit/rules/architecture.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-10"
---

# org-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Placement law:** [kit/rules/files.md](../../../kit/rules/files.md) · [kit/rules/architecture.md](../../../kit/rules/architecture.md)  
**Predecessor:** [archive/nav-v1](../archive/nav-v1/) (Files \| GitHub \| History). Evaluation of 2026-09-10 is retained in [OOO.md](./OOO.md).

| Field | Value |
|-------|--------|
| **Program id** | `org-v1` |
| **Status** | `active` |
| **Next phase** | **P3** — must match the board `active` row |
| **L4 owners to update on ship** | Phase-specific: files/architecture (P1); continuity + src map (P2); meson/Cargo/inventory (P3–P4); CLI-GUIDE · README · SECURITY · PLAN-CONCEPT · `git-mgr.1` · RULES map (P5); CHANGELOG + package version (P6); wrapper (P7) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, retained evaluation, `src/` law, master OOO, P0 brief |

## Rules

1. Do not paste live phase tables into PLAN-CONCEPT.  
2. Do not write per-phase implementation OOOs until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/org-v1/` and promote promises to L4.
