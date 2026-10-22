---
title: "p11 — Two-file slide"
description: "Slide file 2 in from the right, and play the reverse when a file leaves, including file 1."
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

# p11 — Two-file slide

One spring, four directions, in this order. The current player is `play_compare_open_slide`. The layout is `MdSplitLayout`. File 2 is the `md-split-editor` child. File 1 is the `md-split-preview` child.

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Opening file 2 does not match the Tools slide | `play_compare_open_slide` runs the Markdown Split tuck from progress 1 to 0. At 1, file 2 sits under file 1. At 0, it is the right half. The comment in `build_compare_page` says the right column slides out from underneath. Tools moves the new column in from the right edge (`tools_preview_slide_x` is negative). This spring does the other motion | File 1's right edge moves left until file 1 is the left half. File 2 enters from the right edge of the pair, the same direction as Tools. One spring, inside the column the pair already occupies |
| A wide Tools column skips that idea | `duo_tools_motion(true, …)` sets compare progress to 0 and `host_follows`. `tuck_owns` is then false, so a new pair still plays the tuck spring from underneath. The pair is also translated by the Tools inset | When Tools is already open, run the same right-edge slide in the space left of Tools. Do not tuck file 2 under file 1, and do not add a second translation |
| Closing file 2, or replacing it, does not reverse | `show_compare_files` calls `stop_compare_slide`. A one-side change then sets progress to 0 with no spring (`side.is_some()`). There is no animation from the side-by-side stop back to a single file | Closing or replacing file 2 plays the open spring backward. File 2 leaves through the right edge. File 1's right edge moves back to the full width |
| Closing file 1 does not hand the space to file 2 | The same stop-and-snap path runs when the left path changes. File 1 is the `md-split-preview` child and is not given an exit. File 2 does not grow into the left column | File 1 leaves toward the left. File 2 stays on the right and widens until it fills the pair. Do not reuse the tuck that parks file 2 under file 1 |

The spring stays in `src/worktree/md_split.rs` and `play_compare_open_slide`. Do not add `slide_file.rs`.

## Waits on

Nothing in the helper chain. Do this before `p12` so the editable pane is not enabled during a tuck that is about to be replaced.
