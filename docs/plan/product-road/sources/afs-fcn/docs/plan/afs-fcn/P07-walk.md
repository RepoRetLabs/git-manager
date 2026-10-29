---
title: "P07 walk"
description: "Procedure and checklist for P07 of afs-fcn: graph walk, PageRank blend, documentation hubs, and connection counts."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P06-graph.md
  - P08-visual.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P07 walk

Procedure and checklist for P07 of afs-fcn: graph walk, PageRank blend, documentation hubs, and connection counts.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P06](P06-graph.md) · [P08](P08-visual.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 7. Walk starts from files with the most matches; follows connections outward; blends simplified PageRank; counts connections. Documentation hubs pass link weight to referenced files (including two hops).

## Dependencies

P06 graph; P01/P02 match scores as seeds.

## Approved crates

- `petgraph`

## Extension points

- OD-05 merged personalized PageRank (not adopted)

## Procedure

1. Seed the walk from highest-match files.
2. Follow labeled connections outward.
3. Blend a simplified PageRank with connection counts as settled (separate from OD-05 merge).
4. Apply documentation-hub link-weight pass-through, including two hops.
5. Expose connection counts and walk order to P08.
6. Keep hub/walk/PageRank as the settled separate mechanisms unless OD-05 is adopted.

## Checklist — declared checks

- [ ] Walk starts from high-match files
- [ ] Hub weight reaches referenced files (including two hops)
- [ ] Connection counts available to the visual layer
- [ ] OD-05 single personalized PageRank not implemented unless adopted
