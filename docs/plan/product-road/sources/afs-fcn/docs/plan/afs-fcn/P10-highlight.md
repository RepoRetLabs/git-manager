---
title: "P10 highlight"
description: "Procedure and checklist for P10 of afs-fcn: highlighting matched keywords in the app and in CLI markdown."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P09-context.md
  - P11-trail.md
  - P12-cli.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P10 highlight

Procedure and checklist for P10 of afs-fcn: highlighting matched keywords in the app and in CLI markdown.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P09](P09-context.md) · [P11](P11-trail.md) · [P12](P12-cli.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 10. Matched keywords highlighted in color. Review agreement: color tags in the app with a non-color cue; bold in CLI markdown; no ANSI unless outputting to a terminal (terminal pretty-print not required by concept).

## Dependencies

P05 cards; app text views; CLI render path (P12).

## Approved crates

- None beyond host UI / markdown render already in use

## Procedure

1. Apply match highlighting in the app using theme-aware color plus a non-color cue (bold or underline).
2. In CLI markdown, emphasize matches with bold, consistent with text-only output.
3. Do not embed custom icons or base64 for highlights.
4. Keep highlighting driven by the same match offsets the engine already knows.

## Checklist — declared checks

- [ ] App highlights matched keywords with color and a non-color cue
- [ ] CLI markdown uses bold (or equivalent markdown emphasis) for matches
- [ ] No custom icons or base64 introduced for highlighting
