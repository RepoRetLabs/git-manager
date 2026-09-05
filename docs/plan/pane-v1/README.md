---
title: "pane-v1 — program annex"
description: Owns the pane-v1 annex index (right tools pane: temporary overlay, persistent dock, tabs, VTE). Open only while the workboard Optional annex field points here.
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

# pane-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `pane-v1` |
| **Status** | `active` |
| **Next phase** | S3 — VTE terminal + SECURITY + packaging |
| **L4 owners to update on ship** | `CHANGELOG.md` · `README.md` · `docs/concept/PLAN-CONCEPT.md` · `data/git-mgr.1` · `SECURITY.md` (S3) · `crates/app/` · meson / Debian Depends (S3) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, locked shell, QA contracts, master OOO, verify, risks |
| [s1.md](./s1.md) | S1 Progress Tracker (overlay vs dock) |
| [s2.md](./s2.md) | S2 Progress Tracker (TabView tabs) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/pane-v1/` and promote promises to L4.
