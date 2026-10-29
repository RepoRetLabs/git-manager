---
title: "Grok review 3a7e5555"
description: "Archived review of the files-pair and menu-notify tree. The five issues are marked fixed. Not open work."
version: "1.0.0"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../README.md
  - ../../WORKBOARD.md
  - ../../../CHANGELOG.md
last_updated: "2026-10-19"
---

# Grok review 3a7e5555

Archived 2026-10-19. This review read an earlier dirty tree (parent around `844ca699`). Each issue below is marked fixed. Do not treat the file and line numbers as the current tree.

## Summary

The uncommitted tree claims `files-pair-v1` and `menu-notify-v1` are done. Menu close, the path-button toast overlay, the OS-notification switch, and the shared compare toolbar match their exits. The Files gesture work and the markdown pair do not: a folder drag still expands on the wrong GTK signal, a right-click target outlives the menu, and the pair preview still navigates like the real file page. Certification timestamps and hashes look like a certify rerun (`GitDirty: true`, commit moved to `844ca699`), not a hand-edited contract.

Phase verdicts: `tree-right-click` partial — the right-click no longer writes the selection or the open page, but `tree_menu_rel` is not cleared on every close, so later actions still use that row; `drag-folder-gesture` missed — `GtkGestureClick::stopped` is the click-counter reset, not button release, so a drag still toggles before `DragSource` prepares and a stationary click toggles only after the double-click timeout; `pair-toolbar` met — no per-column title or separator, one `header_row`, and the two scrolled windows are not passed to `bind_preview_scroll`; `pair-markdown` partial — panes are real preview or source, Split’s button is insensitive, and open does not call `show_file`, but preview links and Back/Forward still hop, and Ctrl+Alt+2 stores Split while the panes stay in Preview; `menu-close` met — `file_section` adds `win.close-repository` beside Open Repository and the action runs `unload_repository`; `toast-island` met — `toast_overlay` wraps `path_button` inside `path_host`, and Preferences toasts stay on the dialog; `os-notify-switch` met — `os-notifications` defaults true in the schema and in Rust, and the desktop notice is gated while the in-app toast is not.

## Issues

### Issue 1 -- Severity: bug
- File: src/app/window/files_tree.rs:1626
- Description: `tree-right-click` stores the row in `tree_menu_rel` (`src/app/window/files_changes.rs:1027`) and `current_tree_rel` (`src/app/window/files_changes.rs:1082`) prefers it over `tree_picks`. That value is cleared by `dismiss_tree_menu` and after `handle_tree_menu`, but not when the menu actually closes. Escape calls `hide_tree_menu` (`src/app/window/sidebar.rs:1626`), and switching to GitHub or History does the same (`src/app/window/files_tree.rs:1244` and `:1266`). A later left click only calls `hide_tree_menu` again (`src/app/window/files_tree.rs:1814`) and does not clear the cell, because the capture dismiss handler returns when the popover is already hidden (`src/app/window/files_tree.rs:504`). `tree_delete_targets` (`src/app/window/files_tree.rs:4055`), `current_paste_dest` (`src/app/window/files_tree.rs:3248`), and `show_tree_properties` then keep acting on the right-clicked path after the selection and the open page have moved on. `docs/research/archive/bugs.md:34` says the target is cleared when the menu closes.
- Suggestion: Clear `tree_menu_rel` inside `hide_tree_menu`, or make every close path call `dismiss_tree_menu`. Do not let `current_tree_rel`, delete, paste, or properties read that cell unless the popover is visible.
- Status: fixed

### Issue 2 -- Severity: bug
- File: src/app/window/files_tree.rs:1827
- Description: `drag-folder-gesture` treats `GtkGestureClick::stopped` as “pointer released and no drag.” In GTK that signal is only the click-counter reset: `gtk_gesture_click_update` emits it when the pointer passes `gtk-dnd-drag-threshold`, and a timeout emits it after `gtk-double-click-time` if the pointer never moved. Controllers are prepended and run from the head of the list, and this click is added after the `DragSource` (`src/app/window/files_tree.rs:1795`), so on that motion the click runs first. `tree_drag_source` is still `None`, `connect_stopped` calls `toggle_tree_dir` (`src/app/window/files_tree.rs:1843`), and `apply_tree_rows` destroys the row that owns the drag. A click that stays inside the threshold does not toggle until the double-click timeout, and a second press disarms `folder_toggle_armed` because `n_press != 1` (`src/app/window/files_tree.rs:1810`), so a double-click never opens the folder. Enter still toggles (`src/app/window/sidebar.rs:1615`); the left click does not. `CLI-GUIDE.md:171` says the drag waits until release, and `docs/research/archive/bugs.md:39` still says the folder press never becomes a drop.
- Suggestion: Toggle from `released` only when the pointer never crossed the drag threshold and no drag was prepared. Do not use `stopped`. Keep `toggle_tree_dir` off the path that runs before `DragSource::prepare`.
- Status: fixed

### Issue 3 -- Severity: bug
- File: src/worktree/editor.rs:2784
- Description: `pair-markdown` says undo, Versions, live preview, and link hops stay on the real file page and the read-only compare buffers do not carry them. `connect_open_path` copies the real open hook onto both compare `MdPreviewNav`s. `fill_markdown_preview` then handles worktree links through that hook (`src/worktree/md_preview.rs:1305`), and `open_md_link` (`src/app/window/files_tree.rs:2168`) records a hop and calls `select_tree_path_apply`, leaving the pair. `show_compare_files` also sets `current_rel` to the left path only (`src/worktree/editor.rs:4654`), so a link in the right pane is recorded as a hop from the left file. Turning `md_mode` on for the pair makes `markdown_nav_preview_on_screen` (`src/worktree/editor.rs:2092`) true, so Back/Forward and Alt+Left/Alt+Right show via `sync_file_nav` (`src/worktree/editor.rs:2443`) even though Versions is suppressed. Those controls were hidden before, when compare kept `md_mode` off.
- Suggestion: Leave `on_open_path` empty on the compare navs (in-pane `#fragment` jumps can stay). Hide Back/Forward, and ignore file-nav actions, while `compare_showing` is true.
- Status: fixed

### Issue 4 -- Severity: bug
- File: src/worktree/editor.rs:2412
- Description: Viewer, Split, and Editor are one `md_view_session`. During the pair, Split must stay off. `choose_md_view` always calls `remember_md_view` before `set_md_view`. The compare branch then maps Split to Preview (`src/worktree/editor.rs:5261`) and `sync_md_view_buttons` lights Viewer. Ctrl+Alt+2 is `win.md-view-split` (`src/app/window/session_bind.rs:1285`) and is not disabled with `split_btn`. The shortcut stores Split and the panes and buttons stay on Preview. The next single markdown file opens in Split (`md_view_for_markdown` at `src/worktree/editor.rs:5061`) even though the pair never showed Split as the active choice.
- Suggestion: While compare is showing, ignore Split in `choose_md_view` before `remember_md_view`, and disable `win.md-view-split` for that time. Do not write `md_view_session` for a mode the pair cannot show.
- Status: fixed

### Issue 5 -- Severity: suggestion
- File: src/worktree/workdir_tests.rs:2755
- Description: The new checks green-wash the misses above. `folder_press_arms_toggle_until_gesture_stops_without_drag` only asserts that `append_tree_row` contains `connect_stopped` and `toggle_tree_dir`. `menu_notify_v1_close_repo_toast_island_and_os_notifications` (`src/tools/pane_tests.rs:2379`) asserts that the notify function’s source contains both `settings::os_notifications` and `app.send_notification`, not that the send is inside the flag. `compare_files_opens_two_files_side_by_side_without_scroll_sync` searches from `build_compare_page` to end of file for the absence of `Separator` and `bind_preview_scroll` (`src/worktree/editor_tests.rs:4821`) and never opens a compare link or sends Ctrl+Alt+2. Those tests pass if the folder still expands on drag and if Escape leaves `tree_menu_rel` set.
- Suggestion: Assert release-versus-drag on the gesture, assert `tree_menu_rel` is empty after Escape and after a tab change, and assert a compare preview link does not call the open-path hook and that Split does not change `md_view_session`.
- Status: fixed

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Archived review. Five issues marked fixed. Line numbers are from that review (2026-10-19) |
