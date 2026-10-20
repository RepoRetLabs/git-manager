---
title: "p1 — Named sources + RAM results"
description: "Drag-drop or select files into named sources; store cell outputs as named RAM results selectable from a dropdown."
version: "0.1.0"
status: current
doc_type: other
related:
  - ../PLAN.md
  - ../WORKBOARD.md
last_updated: "2026-10-19"
---

# p1 — Named sources + RAM results

**Goal.** Support multi-stage aggregation where each SQL cell can produce a named result that later cells can reference, all kept in RAM.

## Scope

- File select / drag-drop into the notebook registers a source under a user-visible name.
- On successful cell execution, store the Polars frame under an automatic name (`cell_N`) or user alias.
- Dropdown (or autocomplete) when creating/editing a SQL cell lists available names and inserts `FROM name`.
- Simple sidebar or status list of registered sources and results (name, source cell, row count).
- Re-run of an upstream cell updates the stored frame and marks dependent cells stale.

## Out of scope

- Full interactive viewer (next phase).
- Persistence of RAM results across application restart (session-only is fine).
- Automatic spill-to-disk (add only if memory pressure is observed).

## Acceptance

- User can load a large CSV, run an aggregation that creates `agg_a`, then write a second cell that does `SELECT … FROM agg_a`.
- Dropdown shows both the file source and `agg_a`.
- No disk write required for the intermediate.

## Notes

Reuse the existing pin/work-list mental model later for “session pin.”
