---
title: "p15 — One preview writer"
description: "One markdown preview tree has one painted record. Moving it between one file and two does not rebuild it, and an empty box is not treated as already painted."
version: "0.1.0"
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
  - ../../../../../../kit/rules/testing.md
  - ../../../../../../kit/rules/code-density.md
last_updated: "2026-10-28"
---

# p15 — One preview writer

The kept markdown preview has one widget tree and one painted record. Moving that tree between the single-file pane and a compare column does not parse it again. An empty box is not "already painted." Edits stay in `src/host/linux/common/worktree/editor.rs`. Touch `src/host/linux/common/ui/files_tree.rs` only if the kept compare buffer is empty and the next open would read the file again. Touch `src/host/linux/common/markdown/preview.rs` only to copy the block cache with the widgets. No new leaf until a structure ruling.

**Related:** [PLAN](../../PLAN.md) · [research board](../../WORKBOARD.md) · [live board](../../../../../WORKBOARD.md) · [p14](./p14-duo-pane-reuse.md) · [testing](../../../../../../kit/rules/testing.md) · [code-density](../../../../../../kit/rules/code-density.md)

## Current state

Three writers can change the same preview.

| Writer | Where it paints | What it trusts |
|--------|-----------------|----------------|
| Single-file paint | `paint_markdown_preview` fills `md_box` | `md_painted` equals the buffer text, so it returns even when `md_box` is empty |
| Compare paint | `finish_compare_side_after_spring` and `apply_compare_side` fill a compare column | `preview_from_rest`. Otherwise `fill_markdown_preview` clears the column. The compare nav's `painted_blocks` is empty, so the fill cannot patch |
| Handoff | `move_main_preview_into_compare_left` and `detach_compare_preview` reparent the widgets | `preserve_main_preview`, `md_painted`, and `preview_from_rest`. `copy_preview_nav` copies headings and the YAML fold, not `painted_blocks` or `source` |

`keep_carried_left_preview` then marks the deferred side painted and clears its remainder. The compare buffer can be empty while the widgets still show the old preview. `compare_memory` treats an empty buffer as a miss and the next open reads the file again.

`show_file` records `carried_back` and sets `md_painted` before `clear_compare_page`. `clear_compare_page` calls `stop_compare_slide`, which runs the pending "open the next file" callback. That callback can clear `md_box`. The outer `show_file` still skips the rebuild because `carried_back` was already `Some`.

`place_carried_scroll` writes the saved offset once and then drops its listeners. A later clear-and-fill scrolls to the top and nothing puts the offset back.

Ctrl+Click inside an open pair does not use this handoff. `replace_compare_side` replaces only the other column, which is why scroll holds after the pair is already up.

`second_file_reuses_the_open_preview` and `second_file_keeps_the_preview_scroll` pass on a direct `show_compare_files`. They do not cover the spring's later fill, the first return after a third file, or a second Ctrl+Click after that return. A passing run of those two tests is not this phase's fail-first.

## Issue

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| First Ctrl+Click refreshes the open preview to the top | The handoff suppresses a repaint, then the compare spring can still `fill_markdown_preview` on a nav whose `painted_blocks` is empty. That clears the moved widgets and builds a new tree at the top. The scroll hook has already disconnected | Copy the block cache with the widgets. A kept side does not enter the viewer fill |
| Cross-nav inside the pair already holds scroll | `replace_compare_side` never moves the kept column and never fills it | Leave that path alone |
| First return to the original file is blank. The second return paints, and only then does Ctrl+Click hold scroll | `md_painted` still matches the file after the widgets were destroyed, or `carried_back` skips the rebuild after a nested `show_file` cleared the box | Paint when the box is empty. Decide the skip only after cleanup, and only when the carried widgets are still in `md_box` |
| The kept compare buffer can be empty | `arm_compare_open_defer` stores an empty viewer slice, then `keep_carried_left_preview` drops the remainder | A kept side keeps the text already loaded. It does not start another stream |

## Fix

Do these in order. Each behavior step has a fail-first before the production edit. [testing.md](../../../../../../kit/rules/testing.md): the failure is that test's own assertion, run alone, and the assert is named before the fix. A setup timeout is not the proof. Do not raise a timeout.

1. **Prove the blank return.** Add `return_to_kept_file_paints_the_preview` in `editor_tests.rs`. Present the editor. `show_file` a long markdown file, `paint_markdown_preview`, scroll the preview, `show_compare_files` with a second markdown file, wait until the open spring is idle (`compare_anim` is empty and `compare_open_pending` is false), `show_file` a third markdown file, then `show_file` the original again. Assert the original preview label is inside `md_box`. Message: `the first return to the open file paints its preview`. Run that test alone. This assert is the fail-first if the box is empty. If it passes on the unfixed tree, the blank is only on the close-slide callback: repeat the same assert after `show_file` of the third file has taken the slide path (`compare_exit_can_slide`), and use that failing assert. Do not keep a test that already passes as the proof.

2. **Prove the cold handoff survives the spring.** Add `kept_preview_survives_the_open_spring`. Same setup through `show_compare_files`. After the spring is idle, assert the label captured before the compare is still inside `compare_left_md_box`, and the compare-left preview scroll is within 24px of the saved value. Messages: `the open spring rebuilt the kept preview` and `the open spring returned the kept preview to the top`. If both asserts pass on the unfixed tree, record that in the progress log and do not treat them as the fail-first. Step 1 remains the proof. If either fails, fix that assert before the blank one.

3. **Carry the painted record with the widgets.** Extend `copy_preview_nav` so `painted_blocks` and `source` move with the headings and the YAML fold, in both directions. Set `md_painted` or `compare_*_md_painted` only for the box that actually holds those widgets. `clear_box` on a preview column clears that column's painted cell in the same function. `preserve_main_preview` must not leave `md_painted` set after the widgets have left `md_box`.

4. **A kept side does not enter the viewer fill.** For keep-left, do not replace the loaded buffer with the empty viewer slice, and do not drop that text in `keep_carried_left_preview`. `finish_compare_side_after_spring` returns without `fill_markdown_preview` on a kept side. `apply_compare_side` skips the fill when that nav's `painted_blocks` already match the box. A kept side still does not start a `CompareLeft` or `CompareRight` stream.

5. **An empty box is not already painted.** `paint_markdown_preview` fills when `md_box` has no preview children, even if `md_painted` equals the buffer text. In `show_file`, set `md_painted` and skip the rebuild only after `clear_compare_page` has returned and the carried widgets are still inside `md_box`. The close-slide callback must not clear `md_box` and then return to an outer `show_file` that still skips the paint. Run that callback after the pair's widgets have been moved home or deleted, then choose paint or skip from the box that remains.

6. **Hold the scroll through the handoff.** `place_carried_scroll` writes the saved offset once the compare preview is the visible child and `upper - page` can hold it, and it stays armed until the open spring's done handler. It does not scroll a side that step 4 did not rebuild. Preview-only and Split both. `hold_left` for Preview \| Editor stays. The narrow Tools tuck stays. The leave slide stays the full-width exit.

7. **Re-run the session in one GTK test** after the edits: one file scrolled, second file after the spring (same label, scroll held), third file paints, first return to the original paints, second file again (same label as that return, scroll held). The assert from step 1 is the one that had to fail first.

8. **Ship docs.** `CHANGELOG.md` and `CLI-GUIDE.md`: opening a second file does not rebuild the preview already on screen, and the first return to that file paints it. Gates: `cargo fmt --check`, kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`), and `cargo test --bin git-mgr -- <full path> --exact` for the new test, then `second_file_reuses_the_open_preview`, `second_file_keeps_the_preview_scroll`, and `ctrl_activation_opens_the_other_pane_from_each_preview`. Do not commit unless asked. Set this phase `done` with the SHA in the same change set as the ship.

## Allow

- `src/host/linux/common/worktree/editor.rs`
- `src/host/linux/common/worktree/editor_tests.rs`
- `src/host/linux/common/ui/files_tree.rs` only for the empty kept-buffer read
- `src/host/linux/common/markdown/preview.rs` only for the block-cache copy
- `CHANGELOG.md` and `CLI-GUIDE.md` on ship
- This brief and the boards when status changes

## Deny

- A new leaf (`duo_preview.rs`, `slide_file.rs`, or a second painted-record type in a new file)
- A second "already painted" flag that does not travel with the widgets
- Changing `duo_enter_columns`, `md_split_editor_x`, the narrow Tools tuck, or the leave slide's full-width exit
- The parked-pair overwrite and the pre-existing `compare_files_opens_two_files_side_by_side_without_scroll_sync` header failure
- Raising a test timeout or marking the new test ignored

## Exit

- Step 1's assert failed on the unfixed tree and passed after the fix, in an isolated run, with the assertion location and message recorded.
- After the open spring, the kept preview is the same widget and the scroll is held.
- The first return after a third file paints the original preview.
- A second open of the pair from that return does not rebuild it.
- A third Files pick still summarizes. `p13` and `p14` tests listed in step 8 still pass.
- Live board row is `done` with the commit SHA. `CHANGELOG.md` and `CLI-GUIDE.md` mention the kept preview and the first return.

## File size

| File | Note |
|------|------|
| `src/host/linux/common/worktree/editor.rs` | Soft 800 / hard 1,500 non-test ([code-density.md](../../../../../../kit/rules/code-density.md)). Report only; not a gate. It is not split on size alone |

## Waits on

`p14`. That phase moves the widgets. This phase stops the other two writers from clearing them or from skipping the paint when the box is empty. No new leaf until the structure ruling.
