---
title: "repo-v2 — program annex"
description: Archived repo-v2 annex (Repository tree accent, click, single-pane file editor, Save, Find/Replace). Read CHANGELOG, README, PLAN-CONCEPT, and SECURITY for shipped copy.
version: "1.0.5"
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

# repo-v2

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; repo-v2 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Predecessor:** [repo-v1](../repo-v1/) (Repository \| Commits hybrid + jailed file tree).

| Field | Value |
|-------|--------|
| **Program id** | `repo-v2` |
| **Status** | complete / archived (S0–S4 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY · `kit/RULES.md` (`editor.rs`) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, QA T1–T20, master OOO |
| [s1.md](./s1.md) | S1 Progress Tracker (accent + click) |
| [s2.md](./s2.md) | S2 Progress Tracker (single-pane file) |
| [s3.md](./s3.md) | S3 Progress Tracker (edit + Save) |
| [s4.md](./s4.md) | S4 Progress Tracker (Find/Replace) |

## Rules

1. S0–S4 are shipped. This annex is archived.  
2. Repository files do not go through Before/After `PreviewPane`. Editor Save is jailed; Find/Replace is not a write.
