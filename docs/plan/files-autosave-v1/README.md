---
title: "files-autosave-v1 — program annex"
description: Open annex for Files auto-save, header Discard removal, per-file undo until commit, and uncommitted-file warning color. Execution status lives on the workboard.
version: "1.0.0"
status: draft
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
last_updated: "2026-09-22"
---

# files-autosave-v1

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) — this pack is active only while that board’s Optional annex field points here.  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

| Field | Value |
|-------|--------|
| **Program id** | `files-autosave-v1` |
| **Status** | `draft` |
| **Next phase** | S1 — GTK-free helpers (board row `open`; no product code in S0) |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../CLI-GUIDE.md) · [CHANGELOG.md](../../../CHANGELOG.md) · [SECURITY.md](../../../SECURITY.md) (S3, when editor writes stop being a per-save confirm) |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, link back to the workboard |
| [OOO.md](./OOO.md) | Goals, locked models, QA contracts, master order of operations, S1 brief |

## Rules

1. Do not start S1 product code until that row is `active` on the board. S0 only registers this annex.  
2. Undo continuity ships before auto-save. Auto-save must not clear a file’s undo stack.  
3. Header Discard goes away with auto-save. GitHub-tab Discard unstaged / Discard hunk / Discard all stay confirmed and unchanged.  
4. Editor bytes stay jailed (`write_file`: no git2, no hooks, no `git add`). Commit stays the confirmed index commit.  
5. Promote shipped behavior to CLI-GUIDE, CHANGELOG, and SECURITY in the same change set as the phase that changes it. This annex is not that contract.
