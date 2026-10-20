---
title: "p0 — Format + minimal engine"
description: "Define .sqlbook JSON and wire a minimal Polars SQL execution path for a single file."
version: "0.1.0"
status: current
doc_type: other
related:
  - ../PLAN.md
  - ../WORKBOARD.md
last_updated: "2026-10-19"
---

# p0 — Format + minimal engine

**Goal.** Open, edit, save, and run a `.sqlbook` that can execute one SQL cell against a CSV/TSV.

## Scope

- Document and implement the minimal JSON schema (`version`, `cells[]` with `type` + `source`).
- Add Polars dependency with `default-features = false` and features `sql`, `csv`, `lazy`.
- Register a single file (path or in-memory) under a fixed name for the notebook.
- Run a SQL cell via `SQLContext` / polars-sql and display a simple result preview.
- Measure binary size impact.

## Out of scope

- Named intermediates across cells.
- Tools pane integration.
- Streaming / very large files (can be added in same phase if trivial).
- Custom delimiter UI (hard-code comma first; expose later).

## Acceptance

- A `.sqlbook` with one markdown cell and one SQL cell opens and runs.
- Result of `SELECT … FROM registered_file` appears.
- Release binary size increase is documented.
- No external runtime required.

## Notes

Prefer `scan_csv` + lazy collect so the path to streaming is short.
