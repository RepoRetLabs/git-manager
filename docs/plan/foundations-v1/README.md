---
title: "foundations-v1 — program annex"
description: Archaeology for the first Git Manager implementation program (P0–P5 shipped). Not an active annex.
version: "1.5.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./preview-hunk-separators.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-04"
---

# Foundations v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — archaeology; program complete (not an Optional annex).  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `foundations-v1` |
| **Status** | `done` |
| **Next phase** | none — program complete. [modes-v2](../archive/modes-v2/) is also complete |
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
4. Do not start [modes-v2](../archive/modes-v2/) (switcher, staging, Conflicts, Files plugin) in P3–P5. Program is complete (archived).  
5. On program complete: `git mv` this folder to `docs/plan/archive/foundations-v1/` and promote promises to L4.
