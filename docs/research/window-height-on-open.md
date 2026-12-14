---
title: "Window height on repository open"
description: Why the main window grows a few pixels after a repository opens, and the one stack property that keeps that height out of the size request.
version: "1.0.0"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ../../src/host/linux/common/worktree/editor.rs
  - ../../src/host/linux/common/ui/files_tree.rs
last_updated: "2026-12-11"
---

# Window height on repository open

Findings only. **Not** a product promise and **not** an implementation.

Opening a repository shows the Files report. When the tally returns, the Repository search sheet is built on an idle. That sheet is a child of the editor `pages` stack. The stack turns horizontal homogeneous off and leaves vertical homogeneous at the GTK default. A vertically homogeneous stack reports the tallest child, including a child that is not showing.

The search sheet’s filter column measures 571px. The report also shows the file header, which measures 40px and sits above the page, outside the scroll. Together with the window header, the minimum is 657px. The default window is 1120×640, so GTK grows it by 17px and stores that height. The window stays at the new size after the minimum drops.

**Related:** [research index](./README.md) · [editor.rs](../../src/host/linux/common/worktree/editor.rs) · [files_tree.rs](../../src/host/linux/common/ui/files_tree.rs)

## What open does

`schedule_repo_search_build` runs from `apply_repo_tally` and calls `ensure_repo_search` once the census is cached. The sheet is appended to `repo_search_host`, which is the `search` child of `pages`. The visible page stays the report (`none`).

```rust
let pages = gtk::Stack::new();
pages.set_hhomogeneous(false);
pages.add_named(&tally_overlay, Some("none"));
pages.add_named(&work_page, Some("work"));
```

That is `EditorPane::new` in [editor.rs](../../src/host/linux/common/worktree/editor.rs) (around the `pages` stack). `search` is added later on the same stack.

`show_repo_loading` / `show_repo_counts` call `prepare_empty_page`, which calls `set_path_header`. That shows `header_row` through `sync_header_for_tools_cover`. The row’s margins are `FILE_CHROME_TOP_PAD` (2) and `FILE_CHROME_BOTTOM_PAD` (4).

The filter column is a vertical box, spacing 12, margin 12. Each control has a caption above it. Reset starts hidden. At 250px and unconstrained, the column’s minimum and natural height are both 571px.

## Measured window

GTK 4.18.6 and libadwaita 1.7.6. A 1120×640 `Adw.ApplicationWindow` with the report as the visible `pages` child, the search sheet already parented, and the real filter structure:

| State | Window minimum | Allocated height |
|-------|----------------|------------------|
| Search sheet counted, file header shown | 657 | 657 |
| Same sheet, file header hidden | 617 | 657 |
| `pages` vertically homogeneous off | 200 | 657 |

617 fits in 640. The 40px file header makes 657, so the allocated window moves from 640 to 657. GTK writes that size back into the default size (`should_remember_size` in GTK 4.18 `gtkwindow.c`). Hiding the header or turning vertical homogeneous off lowers the minimum and leaves the allocated height at 657 for that same window.

The report class `statuspage.repo-data-hero` sets `margin-bottom: 72px` (`data/theme-selector.css`). With the tally bands mounted, that status page’s minimum goes from 58px to 130px. The search column is already 571px, so the stack’s minimum is the column.

## Recommendation

On the existing `pages` stack, set vertical homogeneous off beside the horizontal flag that is already there. The search sheet is not on screen, so its filter column should not be the window’s minimum. That is one property on the stack. It does not add a measure pass, an idle, or a resize handler.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Record the open-time height measurement and the homogeneous-stack recommendation (2026-12-11) |
