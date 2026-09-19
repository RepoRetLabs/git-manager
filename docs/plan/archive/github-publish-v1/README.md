---
title: "github-publish-v1 — program annex"
description: Archived github-publish-v1 annex (dynamic Push create-if-missing and express GitHub create). Read CLI-GUIDE, SECURITY, and CHANGELOG for shipped copy.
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
last_updated: "2026-09-19"
---

# github-publish-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; github-publish-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessors:** [push-v1](../push-v1/) (safe Push) · [github-v3](../github-v3/) S3 (create, no push)

| Field | Value |
|-------|--------|
| **Program id** | `github-publish-v1` |
| **Status** | complete / archived (S0–S3 shipped) |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) · [SECURITY.md](../../../../SECURITY.md) · [CHANGELOG.md](../../../../CHANGELOG.md) · [src/github/README.md](../../../../src/github/README.md) |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link **back** to the board |
| [OOO.md](./OOO.md) | Evaluation, locked match model, express create fields, QA T1–T19, master OOO |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. This program is complete. Read L4 owners for shipped Push / Create.  
3. Never force-push. Never silent GitHub HTTP. Do not open `github.com` in tests.  
4. Folder basename is a **name suggestion** only — not a match key.
