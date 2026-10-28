---
title: "p12 — Two-file Editor"
description: "Make a two-file Markdown Editor pane editable and enable the helper with the same rules as one open file."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p3-helper-collapse.md
  - ./p4-link-helper-open.md
  - ./p5-popover-chrome.md
  - ./p11-duo-slide.md
last_updated: "2026-10-21"
---

# p12 — Two-file Editor

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Editor mode on a two-file Markdown pane leaves the helper off | `build_compare_page` builds each source view with `editable(false)`, `cursor_visible(false)`, and `enable_undo(false)`. It does not bind the mark keys, the list keys, or spell check. `apply_compare_side` shows the editor stack and never calls `set_editable`. `sync_buttons` enables the helper only when `view.is_editable()` is true, so every button stays gray | When that pane's mode is Editor and the file is Markdown, make that view editable with a blinking caret, undo, the same chords, and spell check. Viewer mode stays read-only. The helper then follows the focused pane with the same rules as one open file |

Use the views from `build_compare_page`. Do not add `duo_edit.rs`.

## Waits on

`p3`, `p4`, and `p5`, so the bar that becomes enabled is the centered, collapsing bar with a link helper that stays open. `p11`, so this does not land on the tuck that is being replaced.

Viewer mode on either pane stays read-only.
