---
title: "P09 context"
description: "Procedure and checklist for P09 of afs-fcn: context retention with a pinned search header and a second preview pane."
version: "0.1.0"
status: draft
doc_type: other
related:
  - README.md
  - ARCHITECTURE.md
  - DECISIONS.md
  - P08-visual.md
  - P10-highlight.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-28"
---

# P09 context

Procedure and checklist for P09 of afs-fcn: context retention with a pinned search header and a second preview pane.

**Related:** [plan](README.md) · [architecture](ARCHITECTURE.md) · [decisions](DECISIONS.md) · [P08](P08-visual.md) · [P10](P10-highlight.md) · [workboard](../../../WORKBOARD.md)

## Scope

Concept layer 9. Search header stays pinned. A second preview pane is available.

## Dependencies

Surfaces from P05 and P08.

## Approved crates

- Host GTK / libadwaita stack already in the app

## Extension points

- OD-09 outline/keyboard may share selection with the preview when adopted

## Procedure

1. Pin the search header so it remains visible during graph/result navigation.
2. Provide a second preview pane for the selected file.
3. Avoid redrawing the header or rebuilding unrelated widgets when only the selection changes (standing no-needless-redraw principle).
4. Leave outline/keyboard additions to OD-09.

## Checklist — declared checks

- [ ] Search header remains visible during navigation
- [ ] Second preview pane can show a selected file
- [ ] Selection changes do not needlessly rebuild the search header
