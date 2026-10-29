---
title: "SQL Notebook (.sqlbook) Plan"
description: "Comprehensive plan for the lightweight pure-Rust data aggregation notebook inside the Git Manager workbench."
version: "0.1.0"
status: current
doc_type: other
related:
  - WORKBOARD.md
  - docs/plan/README.md
last_updated: "2026-10-19"
---

# SQL Notebook (.sqlbook) Plan

Comprehensive plan for the lightweight pure-Rust data aggregation notebook inside the Git Manager workbench.

**Summary.** A self-contained `.sqlbook` format and runtime that lets users perform multi-stage SQL-style aggregations on large CSV/TSV/custom-delimited files (and optionally JSON) without leaving the workbench, without an external Python runtime, and with interactive inspection of intermediate results in the existing tools pane.

## Mission

Give the Git Manager a first-class, local-first data exploration surface that:
- Uses ordinary notebook-style cells (Markdown + SQL) stored in a simple, owned `.sqlbook` JSON format.
- Runs aggregations with an embedded pure-Rust engine (Polars + polars-sql).
- Keeps intermediate results in RAM under user-friendly names.
- Surfaces those results in the tools pane for interactive viewing, filtering, and side-by-side reference while writing the next query.
- Stays minimal: no full IDE debugger, no baked-in PDF engine, no heavy external dependencies.

## Non-goals

- Full Jupyter protocol compatibility or `.ipynb` interchange.
- Supporting every `.sqlnb` variant in the wild.
- Building a custom SQL parser/engine from scratch.
- Shipping a complete BI/dashboard layer.
- Embedding a full PDF renderer (use OS print/PDF path instead).
- Making the application a general-purpose Python notebook.

## Architecture pointers

| Concern | Owner (inside this plan set) | Notes |
|---------|------------------------------|-------|
| File format | `.sqlbook` JSON schema (documented here) | Minimal cells: markdown / sql |
| Query engine | Polars (default-features = false; sql, csv, lazy, streaming) | Custom delimiter via separator; streaming for large files |
| Intermediate state | Named RAM results (Polars DataFrame/LazyFrame) | Registered in notebook context |
| Interactive view | Tools pane tabular tab | Bound to a named RAM result |
| UX entry | File select / drag-drop + cell dropdown | Low-friction; SQL remains optional |
| Size control | Feature flags + release profile (strip, opt-level=z, lto) | Target: add ~10-20 MB, not hundreds |

## Core concepts (from design discussion)

### Format
- Extension: `.sqlbook`
- Simple JSON:
  ```json
  {
    "version": 1,
    "cells": [
      {"type": "markdown", "source": "..."},
      {"type": "sql", "source": "SELECT ... FROM source_name"}
    ]
  }
  ```
- Owned and documented so it can be published as a lightweight open specification later if desired.

### Runtime
- Polars with minimal features: `sql`, `csv`, `lazy`, `streaming`.
- Custom delimiter (comma, tab, pipe, user-declared single byte).
- Optional `json` feature for NDJSON if size impact is acceptable.
- Lazy + streaming for files larger than RAM.
- SQL cells reference registered names (`FROM raw_sales`, `FROM agg_a`).

### Multi-stage workflow
1. User selects or drag-drops a large file → registered as a named source.
2. SQL cells produce named intermediates (`agg_a`, `agg_b`) stored in RAM.
3. Later cells join/aggregate those names into final results.
4. Tools pane opens any named result for interactive navigation/filtering while the notebook stays open for the next query.

### Lightweight helpers (phased)
- Quick schema peek (column names + types).
- Session pin for RAM results (re-uses existing pin/work-list mental model).
- Basic parameterization (`:param` substitution).
- Simple result export (CSV / Markdown table).
- Intent helper that suggests next SQL skeleton from available names/schemas.
- Print path: pure-Rust Markdown renderer → OS print/PDF (no embedded PDF engine).

## Stages

| Stage | Focus | Outcome |
|-------|--------|---------|
| 0 | Format + minimal engine | `.sqlbook` open/save, Polars SQL on a single file, basic cell run |
| 1 | Named sources + RAM results | Drag-drop/register, named intermediates, dropdown reference |
| 2 | Tools pane viewer | Open result in tools pane tab, filter/sort/page |
| 3 | Polish helpers | Schema peek, pin, export, parameterization |
| 4 | Optional extensions | JSON feature, print path, intent helper |

## Verification notes

- Binary size measured with `cargo bloat` after each stage.
- Large-file smoke: multi-hundred-MB CSV with streaming aggregation stays responsive.
- Re-run of upstream cell updates dependent RAM result and marks downstream stale.
- No external runtime or network required for core path.

## Related

- [WORKBOARD.md](WORKBOARD.md) — phase tracking
- [docs/plan/](docs/plan/README.md) — detailed phase briefs
