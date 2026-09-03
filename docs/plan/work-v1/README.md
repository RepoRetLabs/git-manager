---
title: "work-v1 — program annex"
description: Sidebar Changes/History switcher, per-mode sidebar width, and a Conflicts wizard under Changes.
version: "1.0.0"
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
last_updated: "2026-09-02"
---

# work-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Architecture:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `work-v1` |
| **Status** | `active` |
| **Next phase** | **W3** (`active`) |
| **L4 owners to update on ship** | `CHANGELOG.md` · `README.md` · `docs/concept/PLAN-CONCEPT.md` · `data/git-mgr.1` · `SECURITY.md` (chrome wording only) · `crates/app/src/chrome.rs` shortcuts |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, locked decisions, master OOO, verify, risks |
| [w0.md](./w0.md) | W0 Progress Tracker (worktree `FileSides` + default mode rule) |
| [w1.md](./w1.md) | W1 Progress Tracker (sidebar dropdown + one split) |
| [w2.md](./w2.md) | W2 Progress Tracker (Changes A/B) |
| [w3.md](./w3.md) | W3 Progress Tracker (Conflicts wizard) |

## Rules

1. Do not paste the live phase table into PLAN-CONCEPT.  
2. Do not start a phase until it is `active` on the workboard.  
3. Dropdown items are **Changes** and **History** only. Conflicts is not a mode.  
4. Do not auto-open the last repository. Auto-mode runs **on repo open only**.  
5. Durable promises live on L4 when a phase ships.
