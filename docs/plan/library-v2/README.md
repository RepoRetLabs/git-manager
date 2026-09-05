---
title: "library-v2 — program annex"
description: Owns the open library-v2 annex index (Ctrl+O repositories vs first-level folders and Initiate Git). Linked from the workboard Optional annex field.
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
last_updated: "2026-09-05"
---

# library-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `library-v2` |
| **Status** | `active` |
| **Next phase** | none — S0–S2 shipped; archive on program complete |
| **L4 owners to update on ship** | S1: `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `data/git-mgr.1`. S2: those plus `SECURITY.md` · gschema |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, locked picker layout, QA contracts, master OOO, verify, risks |
| [s1.md](./s1.md) | S1 Progress Tracker (two-list picker) |
| [s2.md](./s2.md) | S2 Progress Tracker (Initiate Git) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. Do not call the projects folder a sandbox. Do not store passwords or tokens. Do not write `~/.gitconfig`. Do not execute hooks.  
5. Tests and fixtures a phase ships are contracts (qa-rules): same change set.  
6. On program complete: `git mv` this folder to `docs/plan/archive/library-v2/` and promote promises to L4.
