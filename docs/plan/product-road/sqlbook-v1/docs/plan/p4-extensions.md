---
title: "p4 — Optional extensions"
description: "JSON support, OS print path, and a simple intent helper — deferred until core is solid."
version: "0.1.0"
status: current
doc_type: other
related:
  - ../PLAN.md
  - ../WORKBOARD.md
last_updated: "2026-10-19"
---

# p4 — Optional extensions

**Goal.** Add useful but non-essential capabilities once the core notebook is stable.

## Scope (pick as needed)

- Enable Polars `json` feature for NDJSON; measure size impact.
- Print path: walk the pure-Rust Markdown renderer’s document model and emit a representation the OS can turn into PDF/print. No embedded PDF library.
- Intent helper: given current registered names and schemas, suggest a one-line next-step SQL skeleton (“join agg_a and agg_b on id?”) and insert it.

## Out of scope

- Full language-model integration.
- Complex charting.
- Cloud data sources.

## Acceptance

- JSON feature can be toggled and size delta is known.
- Print action produces something the OS print dialog can handle.
- Intent helper inserts valid SQL that references existing names.

## Notes

All items in this phase are independently deferrable. Do not block earlier phases on them.
