---
title: "runtime-v1 — program annex"
description: Owns the live runtime-v1 annex (GTK CSS parser errors that break Tools pulse/glow, History Pango `&` markup). Open only while the workboard Optional annex field points here.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../CLI-GUIDE.md
  - ../../../SECURITY.md
  - ./OOO.md
last_updated: "2026-09-12"
---

# runtime-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**OOO:** [OOO.md](./OOO.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`).

| Field | Value |
|-------|--------|
| **Program id** | `runtime-v1` |
| **Status** | `active` |
| **Next phase** | **P1** — GTK-legal `data/theme-selector.css` (activate on the board before code) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) (Tools pulse/glow still true); [CHANGELOG.md](../../../CHANGELOG.md); `src/preview/markdown_tests.rs` CSS contracts; window leaves that own inline CSS / History markup |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Log classification, goals, QA, master OOO, phase briefs |

## Rules

1. Do not paste live phase tables into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/runtime-v1/` and promote promises to L4.
