---
title: "p14 — Reuse the open pane"
description: "Between one file and two, reuse the kept preview widget and scroller. No rebuild and no disk re-read of the kept file, in both directions."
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
  - ./p13-duo-link-ctrl.md
  - ../../../../../../kit/rules/code-density.md
last_updated: "2026-10-27"
---

# p14 — Reuse the open pane

A feature that does not need to redraw or refresh does not. The kept file reuses its existing preview widget and scroller, with no rebuild and no disk re-read or re-stream, in both directions (one file to two, and two back to one). Mainly in `src/host/linux/common/worktree/editor.rs` and `src/host/linux/common/ui/files_tree.rs`. Do not add a new leaf until a structure ruling.

**Related:** [PLAN](../../PLAN.md) · [research board](../../WORKBOARD.md) · [live board](../../../../../WORKBOARD.md) · [p13](./p13-duo-link-ctrl.md) · [code-density](../../../../../../kit/rules/code-density.md)

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| One file to two rebuilds the open file | `open_tree_compare` re-reads both sides, and `show_compare_files` treats a no-pair open as a new pair (`clear_buffer`, `drop_markdown_preview`, both sides reset to top and Preview) | Detect "no pair, current is left" as keep-left. Move the single view's preview widget and scroller into compare-left. Load only the right side |
| Two to one rebuilds the kept file | Un-pick calls `open_worktree_file`, whose skip-reload applies only when compare is not showing | Move the kept widget back. Do not re-read |
| A one-side replace still re-reads the kept side | A one-side replace restarts a large-file stream on the kept side | Skip the kept-side re-read and stream restart when a one-side replace is armed |

## Acceptance

- A fail-first test that a no-pair open with current == left resets only the right side.
- The kept file keeps scroll, YAML fold, selection, headings, editor cursor, and mode in both directions, with no disk read.
- No kept-side `CompareLeft` stream.
- A third Files pick still shows the selection summary.
- Gates: `cargo fmt --check`, kit clippy, `cargo test` for the phase filter, plus `CLI-GUIDE.md` and `CHANGELOG.md` updates when a click changes.

## File size

| File | Total lines | Note |
|------|-------------|------|
| `src/host/linux/common/worktree/editor.rs` | 11,902 | Soft 800 / hard 1,500 non-test ([code-density.md](../../../../../../kit/rules/code-density.md)). Report only; not a gate. It is not split on size alone |
| `src/host/linux/common/ui/files_tree.rs` | 9,114 | Same budget. Structure ruling required before any new leaf |

## Open items (blocked)

- Structure ruling (one job per module) for `editor.rs` and `files_tree.rs` before any new leaf.
- Whether `p14` stays as an ID in markdown-enhancement-2.

## Waits on

Nothing in the helper chain. Pair with `p13` for the Ctrl+Click other-pane path. No new leaf until the structure ruling. With two files picked, a third Ctrl+Click in Files still adds a third pick and does not replace a side.
