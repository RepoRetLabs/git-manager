---
title: "p10 — Print the preview"
description: "Replace the Cairo show_text print painter with an offscreen light preview at the page width."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p6-picture-climb.md
  - ./p7-yaml-gaps.md
last_updated: "2026-10-21"
---

# p10 — Print the preview

`print-match` only swapped in light hex colors. `src/worktree/md_print.rs` still places each glyph with Cairo `show_text`.

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Lines do not wrap | `span_tokens` breaks only on whitespace. A token wider than the page stays on one line. `show_text` never wraps. A code fence is one run per source line, so a long line runs off the page | Stop placing glyphs by hand. Give the page width to a layout that wraps |
| Text overlaps | Widths are summed per token, then `coalesce_line` joins the tokens and `show_text` draws the joined string. The joined width is not the sum. The next span starts at the old sum and lands on the previous glyphs. Line spacing uses a different font extent than the draw | Measure the string that is drawn. Advance by that width and by one line height |
| The page does not look like the preview | Colors are copied hex values. Sizes, rules, and code blocks are Cairo strokes and fills, not `.repo-md-h1`, `.repo-md-hr`, or `.repo-md-fence`. The preview's line height, padding, and heading rule are not in this painter | Paint the same preview the screen uses, at the page width, with the light stylesheet only on that offscreen page. Do not keep a second painter |

Build `fill_markdown_preview` at the printable width. Apply the light preview CSS only to that widget. Snapshot each page into the system dialog. The on-screen preview keeps the user's theme. Leave Cairo `show_text` out of print. The snapshot function stays in `src/worktree/md_print.rs`. Do not add a module. GTK stays out of `src/markdown/`.

A pure-Rust typesetter (`cosmic-text` and `tiny-skia`) can wrap and stop overlap, and it would still be a second layout. It is not this phase.

## Waits on

`p6` and `p7`. The snapshot would otherwise print the missing picture and the YAML gaps.
