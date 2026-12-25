---
title: "Draw tree guide lines"
description: "Working text for vertical guide lines on expanded Files folders."
version: "1.0.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-12-24"
---

# Draw tree guide lines

Working text for vertical guide lines on expanded Files folders.

## Do

Draw a vertical line from the center of each expanded folder arrow down through that folder's visible descendants. Draw a short horizontal stroke from that line to each direct child. A nested expanded folder gets its own line at its own depth.

A collapsed folder draws no descendant line. A file row draws no arrow line of its own. The lines do not take clicks. They use the theme border color and stay aligned with the existing indent (`4 + depth × 12`).

## Done when

- Expanding a folder shows a continuous line from its arrow to its last visible descendant.
- Each direct child meets that line with a horizontal stroke.
- Collapsing the folder removes its line and the lines of folders inside it.
- Scrolling and filtering keep the lines on the rows that are still visible.
- The checks named on the workboard pass for this edit.
