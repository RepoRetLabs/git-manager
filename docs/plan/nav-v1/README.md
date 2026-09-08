---
title: "nav-v1 — program annex"
description: Open nav-v1 annex (left sidebar Files | GitHub | History tabs, History as a tab, GitHub section parked, Ctrl+Up/Down removed). Live only while the workboard Optional annex field points here.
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
last_updated: "2026-09-08"
---

# nav-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [archive/md-v2](../archive/md-v2/) (Preview typography). Chrome predecessor: [archive/repo-v1](../archive/repo-v1/) (Repository \| Commits) · [archive/github-v2](../archive/github-v2/) (GitHub section).

| Field | Value |
|-------|--------|
| **Program id** | `nav-v1` |
| **Status** | active (S0–S1 shipped; archive next) |
| **Next phase** | archive |
| **L4 owners to update on ship** | S1: CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY · shortcuts overlay |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, parked GitHub inventory, QA T1–T16, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not migrate parked GitHub-section features into the GitHub tab in this program.  
3. Keep **Next phase** matched to the board `active` or `blocked` row.  
4. On program complete: `git mv` this folder to `docs/plan/archive/nav-v1/` and promote promises to L4.
