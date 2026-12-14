---
title: "Repository search enhancement"
description: Implementor reference for moving Repository search parameters onto the Files tab and splitting the preview into the result table and a read-only file.
version: "1.0.1"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./repository-search-presentation.md
  - ../../src/host/linux/common/ui/files_tree.rs
  - ../../src/host/linux/common/worktree/editor.rs
  - ../../src/app/window/files_changes.rs
  - ../../src/tools/pane.rs
  - ../../src/app/window/sidebar.rs
last_updated: "2026-12-11"
---

# Repository search enhancement

Recommendation for an implementor. **Not** a product promise and **not** an implementation.

Repository search keeps its result table. The parameter column leaves the preview and covers the file tree. The preview is a fixed two-pane split: the table, and a read-only file. This note supersedes [repository-search-presentation.md](./repository-search-presentation.md).

**Related:** [research index](./README.md) · [repository-search-presentation.md](./repository-search-presentation.md) · [files_tree.rs](../../src/host/linux/common/ui/files_tree.rs) · [editor.rs](../../src/host/linux/common/worktree/editor.rs) · [files_changes.rs](../../src/app/window/files_changes.rs) · [pane.rs](../../src/tools/pane.rs) · [sidebar.rs](../../src/app/window/sidebar.rs)

Build in the order below. The locked values are in [Locked behavior](#locked-behavior).

## 1. Activate

The sidebar toggle stays the switch. It is `repo_tree_sync` in [files_changes.rs](../../src/app/window/files_changes.rs): icon `system-search-symbolic`, label **Repository search**.

**Ctrl+Alt+F** toggles that switch, switches to the Files tab, and focuses Filter files (`tree_filter`). Pressing it again closes the search. From the GitHub tab or the History tab it still switches to Files and opens the search. With no repository open it does nothing.

**Ctrl+Shift+F** stays `win.filter-files`. It focuses Filter files and does not open the search.

While the Tools terminal has the keyboard, **Ctrl+Alt+F** stays with the terminal. `win.filter-files` is already listed that way in `tools_capture_accel_table` ([pane.rs](../../src/tools/pane.rs)): `while_terminal` is empty. Add this chord the same way. The tooltip on the sidebar button names **Ctrl+Alt+F**.

## 2. Parameter cover

Turning the switch on covers the file tree from the top. The tree is hidden for the duration. Closing the cover shows the tree again.

The cover replaces `files_host` only. Filter files and the toggle stay in the row above it.

Use `github_account_stack_transition` in [files_changes.rs](../../src/app/window/files_changes.rs). That is the Repository Management cover: `OverDownUp` while animations are on, and `None` while they are off. The cover stack measures the visible child.

The parameter list scrolls inside the cover. That scroll does not publish its natural height. The preview halves do the same.

The cover holds Sort, Longest line, Lines, Size, From, To, Text search, and Reset. It does not hold a name field.

The preview does not use this transition. `show_repo_search` still switches the editor `pages` child to `search` immediately.

## 3. One name field

Filter files is the only name field. Remove the sheet name entry `repo-search-name`.

While the cover is open, the text is only the result table’s name query. The hidden tree is not rebuilt on each keystroke. `files_tree_rows` linked mode, which rewrites the tree from search hits, stays off during the cover.

When the cover closes, the same text filters the tree again as a normal Files filter.

Sort, Longest line, Lines, Size, From, To, and Text search keep their values for the session. Reset sets Longest line to `REPO_FIND_LONGEST_DEFAULT` (120), Lines to `REPO_FIND_LINES_DEFAULT` (1,000), Size to 0, and clears From, To, and Text search. Reset does not clear Filter files.

## 4. The preview table

The result table leaves the parameter column behind and occupies its half of the preview. Columns keep the accepted rule: full figure widths, and a sideways scroll when the half is narrow. No new fitter, no compact figures, and no width handler. Hidden columns are not part of this design.

The match count (`repo-search-count`) and **Copy as Markdown** move to the file bar. Copy still pastes the current result list.

## 5. The preview split

The split is showing for the whole time the search is open. Each half is half the document area. The fraction is fixed. Nothing measures a row to choose it.

The right half reads **Select to preview** until a row is selected. A click selects that row and replaces the text with the file. Another row replaces only that file. The click does not open the file and does not change the covered document.

The result list is `repo-search-list`. It is `SelectionMode::None` today, and `row-activated` calls `open_repo_find_row`. Selection becomes single. Turn single-click activation off. A selection change previews. Double-click and Enter activate, and that activation is Open. A click does not call `open_repo_find_row`.

Moving through the list changes the selection. The preview read waits until the selection settles, and it stays off the UI thread’s borrow. That read is separate from column measurement.

## 6. What the right half shows

The right half builds its own read-only view, its own media view, and its own fallback. It does not reparent the covered document and does not write `repo_search_return`.

| File | Right half |
|------|------------|
| Text the app can show | Its own read-only view |
| Image or PDF | Its own media view |
| Anything else | Its own fallback. The sentence is `{path} is binary and is not shown as text.` |

## 7. Open

**Open** sits at the top right of the right half. Double-click and Enter do the same thing. Open stays insensitive until a row is selected.

Run the existing leave first. Park the search page only after the save succeeds. A refused save stays on the search page and keeps the row. Open then uses `open_repo_find_row`, which selects that path in Files. Clear Filter files only when that text would hide the row. A covered pair is replaced by this one file. An unsaved covered file follows the save that already runs when a file is left.

## 8. Tools

When search opens, snapshot `ToolsPaneMode` (`Hidden`, `Temporary`, or `Persistent`), whether the slide was maximized (`TOOLS_SLIDE_FULL`, progress 2), and `tools_wide_closed_latch`. Take that snapshot in every room, including the ultra-wide case that leaves Tools up. Restore all three when the search closes. Hiding Tools must not record a user close.

`tools_wide` is the room flag from `tools_wide_room`: the file area fits three document columns (`TOOLS_WIDE_COLUMNS` times the 46rem clamp, with the `TOOLS_WIDE_LEAVE_PX` leave band).

| Room | Tools |
|------|--------|
| Standard and compact (`tools_wide` is off) | Close Tools for the search. Restore the snapshot when the search closes. |
| Ultra-wide (`tools_wide` is on) | Leave Tools where it is. The split stays in the document area. |

While the search is up in the standard or compact room, F4 and Ctrl+] do nothing. `maybe_auto_open_tools_when_wide` stays quiet for the whole search. Resizing into the ultra-wide room does not open Tools. Resizing out of the ultra-wide room closes Tools and keeps the saved state for the restore.

## 9. Leave

**Close** on the file bar, the sidebar switch, and **Ctrl+Alt+F** call the same leave. `close_repo_search` already runs `park_repo_on_data` and `focus_covered_preview`. The page stored in `repo_search_return` comes back: one file, a pair, or the repository report. Scroll and unsaved state stay as they were.

**Alt+Left** keeps closing the search. The key controller stays on the search page, so Alt+Left still closes search when the right half is focused. While search is up, clear the Back and Older-version accelerators. On leave, run `sync_version_step_accels` in [sidebar.rs](../../src/app/window/sidebar.rs) so the covered page gets its own chord back.

While the cover is open, Escape on Filter files clears the text, and closes search when the text is already empty. From, To, and Text search are not that handler. When the cover is closed, Escape on Filter files stays the Files behavior.

## 10. The file bar

While `search` is the visible `pages` child, the file bar shows:

- The title **Repository search**.
- The match count.
- **Copy as Markdown**.
- **Close** at the far right.

Back, forward, the Worklist path, the pin, and Versions stay in the header and are hidden on this page. They return when the search closes.

## Covered documents

`show_repo_search` stores the visible `pages` child in `repo_search_return` and shows `search`. While that page is up, `present_preview_page` writes the return slot and leaves the stack on `search`. The right-half preview is parented only under the search page. It does not write `repo_search_return`.

## Locked behavior

| Item | Value |
|------|--------|
| Chord | Ctrl+Alt+F toggles, switches to Files, focuses Filter files |
| Ctrl+Shift+F | Focus Filter files only |
| No repository | Ctrl+Alt+F does nothing |
| Cover | `files_host` only, under Filter files and the toggle |
| Cover transition | `github_account_stack_transition` |
| Cover stack | Measures the visible child |
| Parameter scroll | Does not publish its natural height. The preview halves do the same |
| Preview switch | Immediate `pages` child `search` |
| Name field | Filter files only |
| Hidden tree | Not rebuilt while the cover is open |
| Text after close | Stays, and filters the tree |
| Reset | Longest line 120, Lines 1,000, Size 0, clear From, To, and Text search. Filter files stays |
| Session | Sort and the other parameters stay until Reset |
| Split | Both halves for the whole search. Each half is half the document area |
| Empty right half | **Select to preview** |
| List activation | Single-click activation off. Selection change previews. Double-click and Enter are Open |
| Open button | Insensitive until a row is selected |
| Preview read | Waits until the selection settles. Stays off the UI thread’s borrow. Separate from column measurement |
| Right half | Own read-only view, own media view, own fallback. Fallback sentence is `{path} is binary and is not shown as text.` Does not reparent the covered document or write `repo_search_return` |
| Open | Existing leave first. Park only after the save succeeds. A refused save stays on the search page and keeps the row. Then `open_repo_find_row`. Clear Filter files only when that text would hide the row |
| Tools snapshot | On open, in every room: `ToolsPaneMode`, maximized (`TOOLS_SLIDE_FULL`), and `tools_wide_closed_latch`. Restore all three on leave. Hiding Tools does not record a user close |
| Ultra-wide | Tools stays |
| Standard and compact | Tools closes, then restores |
| During search | Wide auto-open stays quiet. F4 and Ctrl+] do nothing unless the room is ultra-wide |
| Alt+Left | Closes search. Key controller stays on the search page. Back and Older version are cleared while search is up. Leave runs `sync_version_step_accels` |
| Escape | While the cover is open, Filter files clears the text, and closes search when the text is already empty. From, To, and Text search are not that handler. A closed cover keeps the Files behavior |
| File bar | Title, count, Copy as Markdown, Close |
| Copy | Current result list, as Markdown |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Lock activation, the right-half views, cover measurement, Alt+Left, the Tools snapshot, refused save, Escape, and the settled preview read (2026-12-11) |
| 1.0.0 | Implementor reference for the Files cover, the fixed preview split, and the locked values (2026-12-11) |
