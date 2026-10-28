---
title: "p2 — Helper center"
description: "Center the markdown helper on the Editor column's live allocation on every resize."
version: "0.1.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p1-helper-width.md
last_updated: "2026-10-22"
---

# p2 — Helper center

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| The bar leaves center when the window is resized | The first open often runs before a preview width exists, so the bar is centered in the header and looks right. On a resize, `preview_column_px` keeps the editor bounds only when they already match the header within 8 px. Otherwise it uses half of Preview plus Editor, and the margins follow that half | On every resize, center in the Editor column's live allocation. Do not fall back to half the header |

## Waits on

`p1`. A width request that forces the window wider makes a centered bar look correct while the window is the wrong width.

## Unlocks

`p3` measures the same free width.

## Resume

Reopened 2026-10-21. See [LOG.md](../../../markdown-enhancement/LOG.md) 0.15.0.

Done 2026-10-22. The pill is an overlay on the header and is positioned from the editor host during allocate. `helper_pill_stays_centered_on_the_editor_column_after_resize` keeps the midpoint. The helper hides with Undo and Redo when Tools covers the editor.
