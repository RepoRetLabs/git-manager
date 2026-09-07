---
title: "repo-v5 — program annex"
description: Archived repo-v5 annex (Repository tree file filter with word-sequence and glob tokens). Read CHANGELOG, README, PLAN-CONCEPT, and git-mgr(1) for shipped copy.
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
last_updated: "2026-09-07"
---

# repo-v5

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; repo-v5 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v4](../repo-v4/) (tree menu host, Rename, accels).

| Field | Value |
|-------|--------|
| **Program id** | `repo-v5` |
| **Status** | complete / archived (S0–S2 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · chrome |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, evaluation, QA T1–T12, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (filter helpers) |
| [s2.md](./s2.md) | S2 Progress Tracker (SearchEntry) |

## Rules

1. S0–S2 are shipped. This annex is archived.  
2. Filter is in-memory over a jailed file index; never `.git`; Ctrl+F stays editor Find.
