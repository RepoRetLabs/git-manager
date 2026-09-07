---
title: "md-v2 — program annex"
description: Open md-v2 annex (native GTK markdown Preview typography, GFM pipe tables, fenced-code chrome). Live only while the workboard Optional annex field points here.
version: "1.0.6"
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
last_updated: "2026-09-07"
---

# md-v2

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Predecessor:** [archive/md-v1](../archive/md-v1/) (native Preview/Source).

| Field | Value |
|-------|--------|
| **Program id** | `md-v2` |
| **Status** | active (S3 shipped; archive next) |
| **Next phase** | archive |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Goals, evaluation, visual map, QA T1–T20 + T25 + T27 + T28, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (GFM table IR) |
| [s2.md](./s2.md) | S2 Progress Tracker (heading underlines, inline code chips) |
| [s3.md](./s3.md) | S3 Progress Tracker (fence chrome, table Grid) |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. No WebKit, mermaid, KaTeX, or HTML webview. Preview never writes disk.  
3. Extrapolate paint from Markdown Editor **visual contracts**, not its WebKit/CSS/JS sources.  
4. On program complete: `git mv` this folder to `docs/plan/archive/md-v2/` and promote promises to L4.
