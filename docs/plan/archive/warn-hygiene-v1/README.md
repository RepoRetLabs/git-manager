---
title: "warn-hygiene-v1 — program annex"
description: Archived warn-hygiene-v1 annex (git-mgr release unused warnings, test-only vs keep-set, kit Domain A/B). Read CHANGELOG and SECURITY for shipped notes.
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
last_updated: "2026-09-20"
---

# warn-hygiene-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; warn-hygiene-v1 is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**Predecessor:** [quality-v1](../quality-v1/) (indexes and extract residue; not this warning budget)

| Field | Value |
|-------|--------|
| **Program id** | `warn-hygiene-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CHANGELOG.md](../../../../CHANGELOG.md); [SECURITY.md](../../../../SECURITY.md) (GUI does not POST refresh) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Warning classes, security eval, QA T1–T20, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. This program is complete. Read L4 owners for the unused-warning budget and token-refresh deferral.  
3. Do not `cargo fix` a re-export that tests reach via `super::`. Do not delete deny-list enum variants or token-refresh parsers.  
4. Do not stage `certification/last_certification.*`.  
5. This folder is archaeology under `docs/plan/archive/warn-hygiene-v1/`.
