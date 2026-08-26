---
title: "foundations-v1 — program annex"
description: Optional deep order-of-operations pack. Not active unless linked from the workboard.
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
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-08-26"
---

# Foundations v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `foundations-v1` |
| **Status** | `active` |
| **Next phase** | P3 |
| **L4 owners to update on ship** | `kit/RULES.md` · `SECURITY.md` · `README.md` · `CHANGELOG.md` · `certification/README.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, non-goals, master OOO, verify, risks |
| [preview-hunk-separators.md](./preview-hunk-separators.md) | Line change only hunk rules + gutter (draft OOO) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not start later-phase code until that phase is `active` on the board.  
3. On program complete: `git mv` this folder to `docs/plan/archive/foundations-v1/` and promote promises to L4.
