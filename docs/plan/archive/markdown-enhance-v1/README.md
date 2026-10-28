---
title: "markdown-enhance-v1 — program annex"
description: "Archived index for markdown-enhance-v1. The live board no longer points here."
version: "1.0.6"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./OOO.md
  - ../../../../kit/rules/workboard.md
  - ../../../research/archive/markdown-enhancement/PLAN.md
last_updated: "2026-10-20"
---

# Markdown enhance

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — this pack is archived. The program is complete.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Decisions:** [research PLAN.md](../../../research/archive/markdown-enhancement/PLAN.md). This annex is the execution map, not a second mission.

| Field | Value |
|-------|--------|
| **Program id** | `markdown-enhance-v1` |
| **Status** | archived |
| **Next phase** | none — program complete. `md-print` is `b1cf0a04` |
| **L4 owners to update on ship** | `CLI-GUIDE.md`, `CHANGELOG.md`, `SECURITY.md` when a click rule changes, `src/README.md` when `src/markdown/` appears |

## Contents of this annex

| File | Role |
|------|------|
| This README | Status, next phase, link back to the board |
| [OOO.md](./OOO.md) | Full order, file map, and the `md-marks` brief |

## Rules

1. Do not paste this phase table into [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md).
2. **Next phase** stays aligned with the board. The active row is `md-print`. `md-links` is `d9eb43e1`.
3. Later phases get a full brief when they become `active`. The map in [OOO.md](./OOO.md) is the allow list until then.
4. Promises ship on the L4 owners. This annex is not a product contract.
5. `density.py` is a report. A file over 800 or 1,500 lines is not a failed phase.
6. New pure markdown functions are born in `src/markdown/`. GTK, VTE, and git2 stay out of that segment.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.5 | `md-links` done at `d9eb43e1`. Next phase `md-print` (2026-10-20) |
| 1.0.4 | `md-insert` done at `db7995e3`. Next phase `md-links` (2026-10-20) |
| 1.0.3 | `md-lists` done at `66c6d281`. Next phase `md-insert` (2026-10-20) |
| 1.0.2 | `md-render` done at `315ff4e9`. Next phase `md-lists` (2026-10-20) |
| 1.0.1 | `md-marks` done at `589b41fc`. Next phase `md-render` (2026-10-20) |
| 1.0.0 | Open annex. Next phase `md-marks` (2026-10-20) |
