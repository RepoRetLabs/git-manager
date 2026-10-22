---
title: "p1 — Helper width request"
description: "Remove the markdown helper width request so leaving full screen does not widen the window."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
last_updated: "2026-10-21"
---

# p1 — Helper width request

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Leaving full screen widens the window | `fit` sets `group.set_size_request` to the helper's button width. Bind also requests the full eight-button width before the first fit. GTK treats that request as a minimum. Full screen ignores it. Restoring the window cannot go under that minimum, so the window grows | Remove the helper's width request. The bar takes the width it is given. It does not tell the window a minimum |

## Waits on

Prefer `p0` so this pass does not also edit `syntax.rs`. The width request itself is only `src/worktree/md_helper.rs`.

## Unlocks

`p2` and `p3`. While the request remains, the center budget stays wide and the collapse count stays at 8.
