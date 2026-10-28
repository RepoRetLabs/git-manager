---
title: "p16 — One scroller per slot"
description: "File 1 keeps the scroller already on screen when a second file opens. File 2 is the only new column. Scroll is not copied onto a second scroller."
version: "0.1.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ../../../../../WORKBOARD.md
  - ./p14-duo-pane-reuse.md
  - ./p15-preview-owner.md
  - ../../../../../../kit/rules/code-density.md
last_updated: "2026-10-28"
---

# p16 — One scroller per slot

One document slot owns one preview and one scroller. One file means that slot is full width. Two files means the same slot is the left half and a new slot opens on the right. Scroll changes only when the file in that slot changes.

Ctrl+Click in Files and Ctrl+Click on a link both end in `show_compare_files`. This phase does not add a scroll table. It stops moving file 1 onto a different scroller.

**Related:** [PLAN](../../PLAN.md) · [research board](../../WORKBOARD.md) · [live board](../../../../../WORKBOARD.md) · [p14](./p14-duo-pane-reuse.md) · [p15](./p15-preview-owner.md) · [code-density](../../../../../../kit/rules/code-density.md)

## Current map

Both views live in one `EditorPane`. They are two pages of `pages`, built once at startup.

| | Single file | Side by side, file 1 | Side by side, file 2 |
|--|-------------|----------------------|----------------------|
| Page | `work` | `compare` | `compare` |
| Preview widgets | `md_box` | `compare_left_md_box` | `compare_right_md_box` |
| Preview scroller | `md_nav.md_scroll` | `compare_left_md_scroll` | `compare_right_md_scroll` |
| Editor scroller | `file_scroll` | `compare_left_scroll` | `compare_right_scroll` |
| Text buffer | the open buffer | `compare_left_buf` | `compare_right_buf` |

`keep_left` reparents the preview **children** from `md_box` into `compare_left_md_box`. The scroll offset stays on the scroller. `compare_left_md_scroll` is never destroyed. `clear_compare_page` clears its children and does not zero its adjustment. The next keep-left open does not scroll it to the top, so the old value is what comes back.

`arm_carried_preview` is the glue that tries to copy the single-file offset onto that other scroller once. A short first layout is skipped, so the first Ctrl+Click shows the top. A later visit shows whatever the compare scroller still holds.

Back and Forward store one hop. They are not the pair memory.

## Target

| Moment | What changes | What does not |
|--------|----------------|---------------|
| Ctrl+Click opens file 2 | File 2's column is created. File 1's existing scroller becomes the left half | File 1's preview tree, its scroller, and its offset |
| Scroll file 1 in the pair | That same adjustment | File 2 |
| Close the pair | File 2 leaves. File 1's scroller is full width again | File 1's offset |
| Scroll file 1 alone, then open the same pair | The scroller already has the new offset | A value remembered from an earlier pair |
| Replace file 2 | File 2's column only | File 1's scroller |
| Replace file 1 | File 1's slot loads the new file and starts at the top | File 2 |

## Solution

Do these in order. One step is done before the next starts. No new leaf. No scroll cache. No timer.

| Step | Change | Stops | Done when |
|------|--------|-------|-----------|
| 1 | Prove the split. A test records the `md_nav.md_scroll` pointer and its value, then opens file 2. Assert the widget now showing file 1's preview is that same pointer, and the value is unchanged. Message: `file 1 changed scrollers` | Treating a copied offset as success | The assert fails on the current tree because the preview is inside `compare_left_md_scroll` |
| 2 | Move file 1's preview **scroller** into the left column. Do not move its children into `compare_left_md_scroll`. `arm_carried_preview` is not called on this path | The first-layout clamp, the leftover pair offset, and a second measure of the same preview | The step 1 assert passes. Scrolling file 1 after Ctrl+Click changes that same adjustment and is not written back |
| 3 | Closing the pair puts that same scroller back in the single-file page and does not set its value. Delete `arm_carried_preview` and `carried_preview_scroll_value` once nothing calls them | A restore hook that can run after the file in the slot has changed | Leave the pair, scroll file 1 to a new place, open the same second file. The new place is what shows. The previous pair's place does not |
| 4 | File 2 stays a new column. Its scroller starts at the top. Replacing file 2 does not touch file 1's scroller. Replacing file 1 is the only reset of file 1 | A shared scroll store between the two files | A test opens A+B, scrolls A, replaces B, and A's value is unchanged. Replacing A scrolls A to the top |
| 5 | Apply the same rule to the editor scroller: `file_scroll` is file 1's editor, `compare_left_scroll` is not a second memory. Do this only after steps 2–4 hold for the preview | Split mode jumping the editor while the preview is already correct | In Split, the editor offset survives the first Ctrl+Click on the same widget |
| 6 | Ship. `CHANGELOG.md` and `CLI-GUIDE.md`: the open file keeps its scroller when a second file opens. Gates: `cargo fmt --check`, kit clippy, and the step tests run alone, then `second_file_reuses_the_open_preview` and `ctrl_activation_opens_the_other_pane_from_each_preview` | — | Live board row `done` with the commit SHA |

## Allow

- `src/host/linux/common/worktree/editor.rs`
- `src/host/linux/common/worktree/editor_tests.rs`
- `CHANGELOG.md` and `CLI-GUIDE.md` on ship
- This brief and the boards when status changes

## Deny

- A map from file pair to scroll offset
- A timer, or a listener that writes the offset more than once
- Moving only the preview children and then copying the value
- Merging `compare_left_buf` with the open buffer, or changing Tools tuck, in the same step as the scroller move
- A new leaf
- The parked-pair overwrite and the pre-existing header-row test

## Shipped

File 1's preview scroller is the left column while the second file is open. Its children stay in that scroller. File 2 is a new column and starts at the top. Closing the pair puts the same scroller back. A header tick captured before the pair opened does not refill that preview from the empty scratch buffer. The editor stays on its own scroller. The empty scratch buffer is not installed while file 1 stays, because that shrinks the adjustment and drops the offset. Mouse Back and Forward on that preview still belong to the left file. Commit `f621512a`.

## Exit

- Step 1 failed on the unfixed tree and passed after step 2.
- The first Ctrl+Click and a later return to the same pair use the same scroller. The value is whatever the user last scrolled on that file, including scrolls made while it was the only file.
- File 1 can be scrolled after Ctrl+Click. Opening another file in file 1's slot does not restore a previous pair offset.
- File 2 still starts at the top. Replacing file 2 leaves file 1's offset alone.

## Waits on

`p15`. The preview tree is already kept. This phase keeps the scroller that holds it. Editor-scroller parity is step 5, after the preview scroller move is proven.
