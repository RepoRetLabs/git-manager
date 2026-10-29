---
title: "P02 funnel"
description: "Procedure and checklist for P02 of afs-fcn: the coarse-to-fine funnel, two-score re-ranking, and the 12-result cap."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P01-keyword-search.md
  - P03-metadata.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P02 funnel

Procedure and checklist for P02 of afs-fcn: the coarse-to-fine funnel, two-score re-ranking, and the 12-result cap.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P01](P01-keyword-search.md) · [P03](P03-metadata.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 2. Quick pass finds matching files and match counts. Parse phase reads top-ranked results in detail. Final score = frequency score + weighted structural hits, with a multiplier on structural matches. Visible results capped at 12. Weights tunable via the shared config owner.

## Dependencies

P01 (keyword search / frequency base). Structural parse inputs expand in P03–P04.

## Approved crates

- Continues in `src/scripts/advanced-file-search/`
- `ignore` for walking as needed

## Extension points

- OD-06: re-rank top 50–100 then cap to 12 (not adopted; default remains concept funnel + cap 12)

## Procedure

1. Add a quick-pass path that returns files with match counts from P01.
2. Add a parse phase that inspects top-ranked candidates for structural hits (function names, parameters, imports) as metadata becomes available.
3. Implement two-score re-ranking with tunable weights and structural multiplier from the shared config owner.
4. Apply the 12-result cap from the shared config owner (default 12).
5. Keep the candidate parse depth at the concept default; gate any 50–100 depth behind OD-06.
6. Prefer in-place result updates over full list rebuilds when the host consumes the funnel (review agreement on redraws).

## Checklist — declared checks

- [ ] Quick pass yields match counts without full structural parse
- [ ] Re-rank uses frequency + weighted structural bonus with multiplier
- [ ] Visible results ≤ configured cap (default 12)
- [ ] Cap and weights read from the shared config owner
- [ ] OD-06 behavior absent unless that decision is later adopted
- [ ] Funnel logic remains inside the search carve-out compile path
