---
title: "p3 — Lightweight helpers"
description: "Schema peek, session pin for results, simple export, and basic parameterization."
version: "0.1.0"
status: current
doc_type: other
related:
  - ../PLAN.md
  - ../WORKBOARD.md
last_updated: "2026-10-19"
---

# p3 — Lightweight helpers

**Goal.** Remove the small frictions that appear once the core loop works, without adding heavy subsystems.

## Scope

- **Schema peek:** hover or small popup showing column names and types for any registered source or result.
- **Session pin:** pin a RAM result (re-using the existing pin/work-list concept) so it survives notebook re-runs and short context switches.
- **Export:** one-click export of the current tools-pane view (or full result) as CSV or Markdown table.
- **Parameterization:** support `:param` placeholders in SQL; prompt or pull values before execution.

## Out of scope

- Full query builder.
- Scheduled exports.
- Complex parameter UI (simple prompt is enough).

## Acceptance

- User can pin `agg_a`, re-run the notebook, and still see it in the dropdown and tools pane.
- Schema peek appears without running a query.
- Export produces a usable CSV.
- A cell with `:start_date` prompts and substitutes correctly.

## Notes

Keep each helper independently optional so size and complexity stay controlled.
