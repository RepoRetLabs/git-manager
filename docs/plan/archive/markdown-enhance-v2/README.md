---
title: "markdown-enhance-v2 — program annex"
description: "Archived index for markdown-enhance-v2. The live board no longer points here."
version: "1.0.3"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./OOO.md
  - ../../../../kit/rules/workboard.md
  - ../../../research/archive/markdown-enhancement/ENHANCEMENTS.md
last_updated: "2026-10-20"
---

# Markdown enhance v2

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — this pack is archived. The program is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Decisions:** [ENHANCEMENTS.md](../../../research/archive/markdown-enhancement/ENHANCEMENTS.md). This annex is the execution map, not a second mission.

| Field | Value |
|-------|--------|
| **Program id** | `markdown-enhance-v2` |
| **Status** | archived |
| **Next phase** | none — program complete |
| **L4 owners to update on ship** | `CLI-GUIDE.md`, `CHANGELOG.md`, `SECURITY.md` when a click or a write changes, `src/README.md` when a new segment appears |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link back to the board |
| [OOO.md](./OOO.md) | Full pending map and the `md-bar` brief |

## Rules

1. Do not paste this phase table into [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md).
2. **Next phase** stays aligned with the board. The active row is `md-bar`.
3. Later phases get a full brief when they become `active`. The map in [OOO.md](./OOO.md) is the allow list until then.
4. Promises ship on the L4 owners. This annex is not a product contract.
5. `density.py` is a report. A file over 800 or 1,500 lines is not a failed phase.
6. New pure markdown functions are born in `src/markdown/`. GTK, VTE, and git2 stay out of that segment. Spell check is the exception: its own segment under `src/`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Pending map includes the header helper and a drawn print page (2026-10-20) |
| 1.0.1 | `duo-link` is the last phase (2026-10-20) |
| 1.0.0 | Open annex. Active phase `md-bar` (2026-10-20) |
