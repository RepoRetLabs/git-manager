---
title: "Repository search presentation"
description: Earlier recommendation for a result preview inside the Repository search sheet. Superseded by repository-search-enhancement.md.
version: "1.0.1"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./repository-search-enhancement.md
  - ../../src/host/linux/common/worktree/editor.rs
  - ../../src/host/linux/common/ui/files_tree.rs
  - ../../src/tools/pane.rs
last_updated: "2026-12-11"
---

# Repository search presentation

Superseded by [repository-search-enhancement.md](./repository-search-enhancement.md). That note is the implementor reference. This file keeps the earlier sheet recommendation.

Recommendation only. **Not** a product promise and **not** an implementation.

Repository search fills the preview pane. The file bar above it still names the covered document and still offers that document’s Worklist (Ctrl+E), pin, and Versions. A result row is not selectable. The improvement keeps the bar in place, makes it speak for the search, and lets a row open a read-only preview inside the search sheet.

The open documents stay covered. Close puts back the page that was showing when search opened.

**Related:** [research index](./README.md) · [editor.rs](../../src/host/linux/common/worktree/editor.rs) · [files_tree.rs](../../src/host/linux/common/ui/files_tree.rs) · [pane.rs](../../src/tools/pane.rs)

## Covered documents

`show_repo_search` stores the visible `pages` child in `repo_search_return` and shows `search`. While that page is up, `present_preview_page` writes the return slot and leaves the stack on `search`. `park_repo_on_data` shows the stored child again. `close_repo_search` calls that and returns focus to the covered preview.

The result preview is a separate widget, parented only under the search sheet. It does not take the open document’s view, a side-by-side pair, the editor, or the Files selection. It does not write `repo_search_return`. Close hides the preview and reveals the remembered page, including one file, two files, or the repository report, with scroll and unsaved state left as they were.

## File bar

While search is the visible page, the bar is the page title. Back, forward, the Worklist path, the pin, and Versions leave the bar for this page and return when search closes. Those controls stay in the header; this page does not show them.

The bar then shows:

- The title **Repository search**.
- The match count that now sits at the bottom of the filter column (`repo-search-count`, a dim caption such as “670 of 940”). The filter column already shows the query.
- **Copy as Markdown**, moved from the filter heading to the trailing end of the bar.
- A flat **Close** button at the far right.

Close calls `close_repo_search`. Escape does the same. The file bar is already hidden when the document column is thinner than the header margin, so Escape is the leave control in that room.

## Result preview

The result list (`repo-search-list`) uses `SelectionMode::None`. This change selects a single row. A click shows that file in the search sheet’s preview. The next row replaces only that preview.

The preview is read-only. Preview, Split, and Editor stay on the covered document. The inspection does not add a second set of those radios.

Closing the preview, when the room has one, restores the result table in that room. Closing search hides the preview and restores the covered page.

## Width rooms

The file area already flags the room. Search reads those flags. The arrangement lives next to the search sheet, in the code that builds it (`ensure_repo_search` and the search methods on the editor). It does not add a mode, a new file, or a measure pass.

`set_tools_wide` is already the moment the wide flag flips. When search is showing, that same call updates the sheet.

| Room | Flag | What a click does |
|------|------|-------------------|
| Ultra-wide | `tools_wide`, set from `tools_wide_room`: the file area fits three document columns (`TOOLS_WIDE_COLUMNS` × the 46rem clamp, with the `TOOLS_WIDE_LEAVE_PX` leave band) | Filters stay 250px. The table keeps its columns. The preview takes a column to the right of the table, inside the sheet. Tools keeps its own column. When Tools is open and the sheet’s content side is under one document column, use the standard arrangement. |
| Standard | `tools_wide` is off and the file bar is visible | No third column. The name list stays. The metric columns give way to the preview. Closing the preview brings the metrics back. A narrow pair already refuses a quarter-width pane (`tools_compare_collapses`); the table follows that. |
| Small | `tools_column_below_header`: the document column is under `FILE_HEADER_MARGIN_X` (16px) and the file bar is hidden | The click only selects the row. Close is Escape until the bar returns. |

## Constraint

One existing flag flip updates the sheet. The recommendation adds no idle, no resize handler, and no second layout pass over the result columns.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Point implementors at repository-search-enhancement.md (2026-12-11) |
| 1.0.0 | Draft the file-bar and result-preview recommendation (2026-12-11) |
