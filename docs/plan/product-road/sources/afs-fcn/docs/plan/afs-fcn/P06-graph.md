---
title: "P06 graph"
description: "Procedure and checklist for P06 of afs-fcn: repo graph construction with nodes, labeled links, loops, broken-link nubs, and caps."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P05-result-cards.md
  - P07-walk.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P06 graph

Procedure and checklist for P06 of afs-fcn: repo graph construction with nodes, labeled links, loops, broken-link nubs, and caps.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P05](P05-result-cards.md) · [P07](P07-walk.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 6. Files are nodes; markdown references are labeled one-way connections. Detect loops; mark broken links with a nub; cap heavily referenced files. No crawler.

## Dependencies

Markdown link extraction (via `pulldown-cmark`); pairs with P07.

## Approved crates

- `petgraph`
- `pulldown-cmark`

## Extension points

- OD-08 text markers for BROKEN/LOOP

## Procedure

1. Build a directed labeled graph of file nodes and markdown reference edges.
2. Detect reference loops.
3. Mark broken links with a nub (marker vocabulary per concept unless OD-08).
4. Cap files with very many references using the shared config owner.
5. Do not introduce a crawler; only references already in files.

## Checklist — declared checks

- [ ] Graph encodes nodes and one-way labeled connections
- [ ] Loops are detected
- [ ] Broken links are marked
- [ ] Heavy-reference cap applied from shared config
- [ ] Uses `petgraph` (and `pulldown-cmark` for links); no layout crate here
