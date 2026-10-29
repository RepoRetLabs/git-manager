---
title: "P08 visual"
description: "Procedure and checklist for P08 of afs-fcn: the visual navigation layer and hand-written tree layout carve-out."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P07-walk.md
  - P09-context.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P08 visual

Procedure and checklist for P08 of afs-fcn: the visual navigation layer and hand-written tree layout carve-out.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P07](P07-walk.md) · [P09](P09-context.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 8. Root left to leaves right. File of interest as a node; connection count as a line with a nub. Hover shows details; interactive and animated. Branches alphabetical; nodes sized by connection count. At most 12 branches; expand loads the next batch in order of value. Hand-written tidy-tree layout in `src/scripts/fluid-context-navigation/`. No layout crate. Animate only on user action (review agreement).

## Dependencies

P06, P07.

## Approved crates

- Hand-written layout only (AP-2)
- Host GTK drawing stack assumed; specific widget API is an open point

## Extension points

- OD-09 outline view + keyboard navigation
- OD-10 first-12-by-value then A–Z groups

## Procedure

1. Create `src/scripts/fluid-context-navigation/` for the hand-written tree layout; wire it into the main build as a path module or path dependency.
2. Lay out root-to-leaf left-to-right.
3. Render nubs for connection counts; broken-link marking remains per P06.
4. Sort visible branches alphabetically; size nodes by connection count.
5. Enforce the 12-branch cap from the shared config owner; on expand, load the next batch in order of value.
6. Animate only in response to user actions; keep existing node positions stable on expand (review agreement).
7. Do not implement OD-09/OD-10 unless adopted.

## Checklist — declared checks

- [ ] `src/scripts/fluid-context-navigation/` exists and holds the layout technique
- [ ] No third-party layout crate dependency
- [ ] Left-to-right root-to-leaf reading order
- [ ] Branches alphabetical; nodes sized by connection count
- [ ] Branch cap default 12 with expand-in-order-of-value
- [ ] Animation only on user action; existing nodes stay put on expand
- [ ] OD-09/OD-10 behavior absent unless adopted
