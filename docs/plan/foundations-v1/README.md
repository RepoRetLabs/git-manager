---
title: "foundations-v1 — program annex"
description: Optional deep order-of-operations pack. Not active unless linked from the workboard.
version: "1.3.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./preview-hunk-separators.md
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
| **Next phase** | P4 — certification harness (`active` on the board, not started). P3 path + recents shipped. Three-mode product is [modes-v2](../modes-v2/) (`deferred`) |
| **L4 owners to update on ship** | `kit/RULES.md` · `SECURITY.md` · `README.md` · `CHANGELOG.md` · `certification/README.md` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Program OOO; remaining work is P3 path + recents |
| [preview-hunk-separators.md](./preview-hunk-separators.md) | Line change only hunk rules + gutter — **shipped archaeology; do not execute** |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not start later-phase code until that phase is `active` on the board.  
3. Do not re-execute shipped phases (P0–P2b) or shipped P3 branch/View-all/Restore chrome.  
4. Do not start [modes-v2](../modes-v2/) (switcher, staging, Conflicts, Files plugin) in P3–P5.  
5. On program complete: `git mv` this folder to `docs/plan/archive/foundations-v1/` and promote promises to L4.
