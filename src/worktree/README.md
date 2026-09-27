---
title: "src/worktree/"
description: Catalog of the jailed worktree tree, Files editor, and GTK-free split scroll formula. Open when changing Save/tree writes; not History Before/After.
version: "1.0.99"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../docs/project_build/git-mgr-dir.md
  - ../../SECURITY.md
last_updated: "2026-09-27"
---

# src/worktree/

Open worktree on disk. Destinations canonicalize inside the worktree and never under `.git` or `.git-mgr`. Continuity: [continuity.md](../../docs/project_build/continuity.md) (editor). `.git-mgr` layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `workdir.rs` | List/create/delete/copy/rename jail (no hooks); omits `.git` and `.git-mgr`; `paste_external` copies files and folders; `paths_from_uri_list` skips non-file URIs; `tree_menu_paste_sensitive` is internal or OS FileList/uri-list; `paste_selection_rel` ignores leftover cursor (empty selection is worktree root); `tree_drop_hover` / `tree_drop_hover_dest` (folder vs file parent vs root, same as `paste_dest`); `TREE_DROP_EXPAND_MS` 1000 and expand-hold helpers; drop CSS class names (`files-drop-target`, `drop-hover`, insert markers); per-worktree `RepoView` (tab, file, scroll); session-switch defer helpers; Ctrl+1/2/3 tab map and Ctrl+Shift+G account-open signed in or out; Files-tab multi-select pick helpers, many-pick menu, combined Properties; Parent Folder as `~/…`; `file_path_tooltip` / `home_dot_path` are the Files header hover path (`./…` from `$HOME` through the open worktree); Open Repository row paths use `home_dot_path` (`./code/git-manager`); `load_capped_bytes` for jailed media; `tree_scroll_after_rebuild` / `tree_scroll_row_into_view` keep the Files list place when a folder opens |
| `mgr.rs` | Reserved `.git-mgr` directory name and root path (not jailed user writes) |
| `data.rs` | Permanent `{workdir}/.git-mgr/data/about.json` (`description`, `pending`) and `{workdir}/.git-mgr/data/about-pending.json` (owner/name text waiting to reach GitHub when that repository is not cloned) |
| `pins.rs` | Worklist pin list at `.git-mgr/worklist/pins.json` (pin order, atomic write, missing files stay stored) |
| `undo.rs` | Worklist undo document at `.git-mgr/worklist/undo.json` (versioned per-file floor, baseline, undo and redo text; atomic write; missing or bad files load empty). Settled editor edits write it; open does not restore it |
| `workdir_tests.rs` | Worktree jail/tree tests (`#[cfg(test)]`) |
| `editor.rs` | Files-tab `EditorPane`, jailed auto-save after a quiet period and on leave (header Save stays hidden; path has no dirty dot; the path opens a menu of uncommitted files when two or more can be opened; Ctrl+S flushes), per-file Undo/Redo that stay visible in the file header, including when no file is selected, and disable when that stack is empty (stacks survive a file switch until that path is in a successful commit), find/replace; Versions packed at the far right, after Viewer/Split/Editor (that cluster grows toward the path; Versions is not a Tools control; header icon buttons, the view-mode segments, and the image toolbar share a 160ms hover fill, and a disabled button does not brighten); media page for jpg/png/bmp/svg/pdf (Fit/Fill/Zoom, PDF pages); markdown+Tools stores Split and keeps the tucked Viewer when a file opens, including a Preview link; opening or closing Tools on Split holds the Viewer and slides the Editor; leaving that hold insets the file column again, including the empty Select a file page, and opening a markdown file with Tools already open restores the hold on the full host (`sync_tools_column`); Preview prose uses the pane width up to `MD_PREVIEW_CLAMP_PX` so Split is not tightened into a narrow column, and Tools open/close keeps wrap so lines reflow (`freeze_wrap_for_slide`); line numbers use the same gutter as Versions (`line_gutter::install`); Viewer-only and Editor-only fill the inset file column (a prior Editor visit still puts the viewer above the editor; Editor-only stays Editor; Preview, Split, and Editor are one mode for every markdown file, written by the header and by Ctrl+Alt+1/2/3, and kept across files and Ctrl+=); Split Preview patches a stable block tree while typing and holds scroll on a full rebuild of the same file (16ms); a different file opens at the top (`preview_fill_held`, `schedule_open_top`; `open_top_done` holds line 1 through a coasting scroll); Tools close restores that mode and untucks with the overlay spring (no last-frame restack/restore snap); Undo and Redo stay hidden until that editor half is in place; Back and Forward show on the header in markdown Preview and in Split (Editor and other files keep them hidden; Alt+Left / Alt+Right and mouse buttons still walk links outside Editor, which also hides Index); Preview scroll follows the stacked Editor so mode switch does not snap. Worklist pin writes notify `connect_pins_changed`. Open Worklist shows **Copy path** (`edit-copy-symbolic`, `file-edited-copy-path`) left of Clear all Pins; **Ctrl+C** copies `./<rel>` while that list is open and the icon crossfades to **Copied** (`copy_worklist_path`, `flash_copy_path`, `connect_worklist_open`) |
| `policy.rs` | GTK-free dirty/leave/search-replace helpers; `file_actions_shown` (header Save stays hidden; auto-save writes; Ctrl+S still flushes); `editor_highlights` / `fence_highlights` / `markdown_preview_yields` (files over 256KB and code blocks over 24KB skip syntax coloring; a heavy preview fills in slices); `autosave_due`, `autosave_skips_identical`, `autosave_mtime_matches`, `autosave_refuses_stale_disk` (mtime drift with the same bytes still saves), `undo_retained`, `undo_redo_header_shown` (Preview and Tools-while-viewing hide Undo/Redo; Editor under Tools keeps them; they stay hidden while Split is sliding out from under Tools; `undo_redo_shown_with_worklist` hides them while Worklist is open), `undo_redo_anchors_editor_half`, `versions_header_shown` (Preview and Tools hide Versions; no selected file hides it), `undo_redo_header_sensitive`, `undo_redo_reading_settled`, `undo_flag_apply` (a both-clear undo reading waits for idle; a live step applies immediately), `undo_redo_steps` (opened-document floor: manual undo leaves Redo, not Undo), `files_uncommitted_class`, `row_is_uncommitted` (directories never), `files_row_pin_visible`, and `files_row_change_dot_visible` (pin and change-dot columns; directories show neither); `worklist_copy_text` (`./<rel>`) and `worklist_copy_accel` (Ctrl+C only while Worklist is open and the Tools terminal is not focused); `edited_file_menu` / `edited_menu_button_label` (`Worklist (Ctrl+B)` when no file is selected; dimmed with `recent-edits-idle` when nothing can be opened and nothing is pinned; one or more uncommitted files, or any stored pin, open that menu; a selected file with no pins still needs two; pins stay first in pin order, including a clean file; other rows are newest worktree modification first, path order when the time matches; Up/Down/Enter move and open, Delete unpins, the menu scroller fills the list and follows the highlight, Escape closes) / `file_path_max_px` (path menu active at two or more while a file is open; width stops at the viewer half, or uses the Tools-inset header while Tools covers; list is an overlay of the window above the preview and grows like Open Repository (`edited_menu_placement`; scroll content clears its minimum before a smaller maximum); a second click on the path closes it; left join is square; Ctrl+B toggles it); markdown-link Back and Forward (header buttons in markdown Preview and Split; shortcuts and mouse buttons work outside markdown Editor; a different file clears Forward); Versions stays-open, Close label, and Copy/Commit-message icon names |
| `md_split.rs` | Viewer/Split/Editor layout manager (not WebKit); markdown-open covers a stored Split as Viewer while Tools is showing; `md_view_shared` is one mode for every markdown file; Split under Tools keeps Preview at half width so it can hold while Editor slides; Viewer-only and Editor-only fill the inset column; Preview/Editor stack both panes full-width when Tools is closed too |
| `md_preview.rs` | Markdown Preview widgets (GTK; not WebKit); a keystroke that keeps block shape updates those widgets in place and holds scroll across a full rebuild; `![alt](src "title")` from jailed capped bytes; raster and SVG via `paint::texture_from_media_bytes`; Picture hugs scaled dest (`md_image_height_request` unset); fence line-height 1 |
| `scroll_sync.rs` | GTK-free heading-span `ScrollAnchor` (ALIGN 0.20, magnet); uncover restores both Split panes; stacked Preview follows Editor |
| `scroll_gate.rs` | GTK-free 16ms Editor scroll coalesce |
| `editor_scroll.rs` | SourceView heading Y and ALIGN apply |
| `preview_scroll.rs` | Preview widget heading Y cache and ALIGN apply |
| `md_index.rs` | Heading Index list (panel or temporary overlay; follow, click lock/flash) |
| `editor_tests.rs` | Editor policy and oracle tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
