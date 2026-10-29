---
title: Active workboard
description: Open multi-phase work for the SQL Notebook (.sqlbook) feature.
version: "0.1.0"
status: current
audience:
  - ai-agents
  - maintainers
doc_type: other
related:
  - PLAN.md
  - docs/plan/README.md
last_updated: "2026-10-19"
---

# Workboard

This is the Git Manager 0.17.0 annex. Not the live board. Live status stays on [docs/WORKBOARD.md](../../../WORKBOARD.md). Phases and bug sessions for `.sqlbook` stay in this file.

Open multi-phase work for the SQL Notebook (.sqlbook) feature inside the Git Manager.

**Updated:** 2026-10-19  
**Primary program:** sqlbook  
**Rules:** Follow repo-kit style (one owner per concern, same-change-set, conventional commits when this plan is adopted into a real repo).

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Lightweight pure-Rust `.sqlbook` notebook for multi-stage aggregation on large delimited files, with RAM intermediates and tools-pane inspection |
| **Base** | Existing Git Manager (pure Rust, tools pane, pins, Markdown renderer, multi-repo) |
| **L4 docs to update** | This PLAN.md + phase briefs when behavior lands |
| **Optional annex** | docs/plan/ |
| **Smoke / gates** | Binary size check, large-file streaming smoke, no external runtime |

### Decisions

| Rule | Owner |
|------|--------|
| Format is owned `.sqlbook` JSON (not chasing external `.sqlnb`) | PLAN.md |
| Engine is Polars with minimal features | PLAN.md |
| Intermediates live in RAM under names; tools pane is the interactive viewer | PLAN.md |
| Print uses OS path; no baked PDF engine | PLAN.md |
| Size discipline: feature flags + release profile | PLAN.md |

### Phases

| ID | Work | File | Status | Notes |
|----|------|------|--------|-------|
| p0 | Format + minimal Polars SQL cell | docs/plan/p0-format-engine.md | open | Single file, basic run |
| p1 | Named sources + RAM results + dropdown | docs/plan/p1-named-results.md | open | Drag-drop + reference |
| p2 | Tools pane interactive viewer | docs/plan/p2-tools-pane.md | open | Filter/sort on RAM frame |
| p3 | Lightweight helpers | docs/plan/p3-helpers.md | open | Schema peek, pin, export, params |
| p4 | Optional extensions | docs/plan/p4-extensions.md | deferred | JSON, print path, intent helper |

Each phase has a brief under `docs/plan/`.

### Progress log (newest first, max ~15 lines)

- 2026-10-19: Initial workboard created from design discussion. All phases open.

## Deferred

| ID | Note |
|----|------|
| full-bi | Charts, dashboards, scheduled reports |
| ipynb-interop | Direct .ipynb round-trip |
| custom-sql-engine | Building a SQL parser from scratch |

## Not on this board

| Concern | Where |
|---------|--------|
| Overall Git Manager architecture | Existing product docs |
| Multi-repo / background agents | Existing product docs |
| Pure-Rust Markdown renderer | Existing product docs |
