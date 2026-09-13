---
title: "local-v1 — program annex"
description: Open annex for local working-copy verbs (discard, open-in-Files, hunks, stash, soft undo, per-file history). Live only while the workboard Optional annex field points here.
version: "1.0.6"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ../../../SECURITY.md
  - ../../../CLI-GUIDE.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-13"
---

# local-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Predecessor:** [modes-v2 M1](../archive/modes-v2/m1.md) (whole-file stage/commit) · [work-v1](../archive/work-v1/) (Conflicts helper)

| Field | Value |
|-------|--------|
| **Program id** | `local-v1` |
| **Status** | `active` |
| **Next phase** | **P7** — must match the board `active` row (same change set) |
| **L4 owners to update on ship** | `SECURITY.md` · `CLI-GUIDE.md` · `CHANGELOG.md` · `README.md` · `data/git-mgr.1` · `kit/RULES.md` (new git leaves) · `src/git/README.md` · src-map |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, QA contracts, master OOO, verify, risks |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write a later-phase implementation tracker until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. One protected surface **per product commit** (git leaf, then window). Parent fills the active brief before spawn.  
5. On program complete: `git mv` this folder to `docs/plan/archive/local-v1/` and promote promises to L4.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | P6 shipped; next P7 (2026-09-13) |
| 1.0.5 | P5 shipped; next P6 (2026-09-13) |
| 1.0.4 | P4 shipped; next P5 (2026-09-13) |
| 1.0.3 | P3 shipped; next P4 (2026-09-13) |
| 1.0.2 | P2 shipped; next P3 (2026-09-13) |
| 1.0.1 | P1 shipped; next P2 (2026-09-13) |
| 1.0.0 | Annex opened; P0 active (2026-09-13) |
