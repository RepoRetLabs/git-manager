---
title: "p2 — Tools pane interactive viewer"
description: "Open any named RAM result in a tools-pane tab for filtering, sorting, and side-by-side reference while writing the next query."
version: "0.1.0"
status: current
doc_type: other
related:
  - ../PLAN.md
  - ../WORKBOARD.md
last_updated: "2026-10-19"
---

# p2 — Tools pane interactive viewer

**Goal.** Turn the existing tools pane into the place where users actually look at intermediate aggregation results.

## Scope

- From a result name (notebook or results list) choose “Open in tools pane.”
- New tab bound to the in-memory Polars frame.
- Basic interactions: paging, column sort, simple filter, column visibility.
- Tab remains open while the user writes the next SQL cell that references the same name.
- Closing the tab does not destroy the RAM result.

## Out of scope

- Editing the underlying data.
- Charts.
- Persisting the view state into the `.sqlbook`.

## Acceptance

- User runs an aggregation, opens it in the tools pane, filters/sorts, and simultaneously writes a follow-on SQL cell that uses the same name.
- Interaction stays responsive on multi-million-row results that fit in RAM (or streamed windows).

## Notes

The tools pane already has a tabular style; this is an extension of that surface rather than a new window.
