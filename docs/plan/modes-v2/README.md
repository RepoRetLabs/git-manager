---
title: "modes-v2 — program annex"
description: Three-mode product after History foundations. Live while the workboard Optional annex points here.
version: "1.9.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../WORKBOARD.md
  - ./OOO.md
  - ./m1.md
  - ./m2.md
  - ./m3.md
  - ./f1.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-08-26"
---

# Modes v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is the **Optional annex** while modes-v2 is primary.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `modes-v2` |
| **Status** | `current` / workboard **primary** (M0 + home recents + M1–M3 shipped) |
| **Next phase** | F1 Files / worktree discovery — **not** started until the board marks it `active` |
| **L4 owners to update on ship** | M0: `CHANGELOG.md` · PLAN-CONCEPT. Later: `SECURITY.md` · `README.md` · desktop/metainfo when Files integration ships |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, collision fence, master OOO, verify, risks |
| [m1.md](./m1.md) | Complete M1 Progress Tracker (status/stage/commit). Shipped |
| [m2.md](./m2.md) | Complete M2 Progress Tracker (merge conflicts). Shipped |
| [m3.md](./m3.md) | Complete M3 Progress Tracker (fetch/push + live refresh). Shipped |
| [f1.md](./f1.md) | Complete F1 Progress Tracker (worktree discovery). Not a start signal |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not start M1–F1 until that phase is `active` on the board.  
3. Do not implement staging, commit, push, conflict resolution, or a Nautilus extension until that phase is `active`. Home recents is shipped; it is not Restore Session.  
4. On program complete: `git mv` this folder to `docs/plan/archive/modes-v2/` and promote promises to L4.
