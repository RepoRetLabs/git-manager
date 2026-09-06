---
title: "library-v3 — program annex"
description: Archived library-v3 annex (Ctrl+O GitHub match: cloned indicator, uncloned group, confirm clone). Read CHANGELOG, README, PLAN-CONCEPT, and SECURITY for shipped copy.
version: "1.0.3"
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
last_updated: "2026-09-06"
---

# library-v3

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; library-v3 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessor:** [library-v2](../library-v2/) (Repositories vs Folders). GitHub pane clone list: [github-v3](../github-v3/) S2.

| Field | Value |
|-------|--------|
| **Program id** | `library-v3` |
| **Status** | complete / archived (S0–S2 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | S2: CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, locked picker, QA contracts, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (match / uncloned partition) |
| [s2.md](./s2.md) | S2 Progress Tracker (picker GitHub group + clone) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Opening Ctrl+O must not `GET /user/repos`. Clone stays confirmed `auth-git2` into the projects grant.  
5. Do not call the projects folder a sandbox. Do not store tokens in GSettings.  
6. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
7. S0–S2 are shipped. This annex is archived.
