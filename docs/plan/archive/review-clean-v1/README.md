---
title: "review-clean-v1 — program record"
description: "Archived review-clean-v1. Shipped behavior is in CLI-GUIDE, CHANGELOG, and SECURITY."
version: "1.0.0"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../../CLI-GUIDE.md
  - ../../../../CHANGELOG.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-12-19"
---

# review-clean-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; review-clean-v1 is complete.

**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)

**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)

| Field | Value |
|-------|--------|
| **Program id** | `review-clean-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **Annex while open** | none |
| **L4 owners** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md), [CHANGELOG.md](../../../../CHANGELOG.md), and [SECURITY.md](../../../../SECURITY.md) |

The live board does not point here. Shipped behavior stays on those L4 owners.

## Phases

| ID | Commit | Result |
|----|--------|--------|
| `recent-slot` | `a4078019` | The title bar keeps Clean beside Local branches when the worktree matches the last commit. Copy summary places the path, branch, and that commit on the clipboard |
| `clean-ignored` | `a53c7faa` | Clean… on the card menu, directly above Delete Repository…, deletes ignored untracked files on disk. `.git` and `.git-mgr` stay |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Program complete. `recent-slot` is `a4078019`. `clean-ignored` is `a53c7faa`. No open annex was moved (2026-12-19) |
