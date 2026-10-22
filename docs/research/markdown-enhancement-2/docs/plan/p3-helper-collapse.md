---
title: "p3 — Helper collapse"
description: "Move right-hand helper buttons into a vertical ellipsis when the Editor column is narrow."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./p1-helper-width.md
  - ./p2-helper-center.md
last_updated: "2026-10-21"
---

# p3 — Helper collapse

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Right-hand buttons do not collapse | `helper_inline_count` moves a button only when the free width is under eight slots of 34 px. That free width is the same budget as the center pass. The size request keeps the window wide, so the count stays at 8, `refill` never runs, and the ellipsis stays hidden. `refill` already takes buttons from the right | After the width request is gone, let that count move the right-hand buttons into a vertical ellipsis. A gray button still counts as a slot |

## Waits on

`p1` and `p2`. Changing the icon without dropping the size request still leaves all eight buttons in the bar.

## Unlocks

`p4` and `p12`. The Link button and the two-file Editor use this bar.
