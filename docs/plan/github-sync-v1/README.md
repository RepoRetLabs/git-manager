---
title: "github-sync-v1 — program annex"
description: Owns the program annex index for combining Pull/Push on the GitHub account slide-down (Ctrl+Shift+G) using the same assist chrome as the Ctrl+Shift+O catalog. Open only while the workboard Optional annex field points here.
version: "1.0.0"
status: active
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
last_updated: "2026-09-20"
---

# github-sync-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active **only** while that board’s **Optional annex** field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — no sockets on GitHub **tab** enter; Pull/Push/ls-remote stay explicit.  
**Predecessors:** [archive/github-publish-v1](../archive/github-publish-v1/) · [archive/library-v5](../archive/library-v5/) · [archive/push-v1](../archive/push-v1/)

| Field | Value |
|-------|--------|
| **Program id** | `github-sync-v1` |
| **Status** | `active` |
| **Next phase** | S2 — must match the board `active` or `blocked` row (same change set) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [SECURITY.md](../../../SECURITY.md) · [CHANGELOG.md](../../../CHANGELOG.md) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked sync model, QA contracts, master order of operations |

## Rules

1. Do not duplicate the live phase table into PLAN-CONCEPT.  
2. Do not write implementation OOOs for later phases until that phase is `active` on the board.  
3. Catalog (Ctrl+Shift+O) and the account slide-down (Ctrl+Shift+G) **intentionally** share Pull assist; they stay two surfaces.  
4. On program complete: `git mv` this folder to `docs/plan/archive/github-sync-v1/` and promote promises to L4.
