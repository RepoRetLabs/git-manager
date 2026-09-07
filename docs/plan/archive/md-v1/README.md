---
title: "md-v1 — program annex"
description: Archived md-v1 annex (native GTK markdown Preview/Source, fenced code, jailed local images). Read CHANGELOG, README, PLAN-CONCEPT, git-mgr(1), and SECURITY for shipped copy.
version: "1.0.4"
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

# md-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; md-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v6](../repo-v6/) (tree filter polish).

| Field | Value |
|-------|--------|
| **Program id** | `md-v1` |
| **Status** | complete / archived (S0–S3 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY.md |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, evaluation, QA T1–T20, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (parser IR) |
| [s2.md](./s2.md) | S2 Progress Tracker (Preview/Source) |
| [s3.md](./s3.md) | S3 Progress Tracker (fences + jailed images) |

## Rules

1. S0–S3 are shipped. This annex is archived.  
2. No WebKit. Preview never writes disk. Ctrl+F stays editor Find.
