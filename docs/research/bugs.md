---
title: "Git Manager — bugs backlog"
description: Living defect list, including the preview-view timing flakes. Add as found; revisit after Phases 6 and 7. Not kit law.
version: "1.0.46"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./git-manager-feature-enhancement-list.md
  - ./README.md
  - ../WORKBOARD.md
last_updated: "2026-10-15"
---

# Git Manager — bugs backlog

Living list of defects found during use. **Revisit after Phases 6 and 7** (Archive / export, Media viewers). Phase 8 (Bug fix) in the [enhancement list](./git-manager-feature-enhancement-list.md) points here.

Not kit law. No secrets. One row per issue; expand under the table when needed.

## How to add

Tell Tarz (or edit this file): next `BUG-#` ID (never bare `B#`, which Phase 6 uses for slices), short title, where it shows up, expected vs actual, and severity if known (`blocker` / `major` / `minor` / `nit`).

## Open

| ID | Title | Area | Severity | Notes | Found |
|----|-------|------|----------|-------|-------|
| BUG-20 | .git-mgr stuck merge and hidden data | Pull / .git-mgr | major | Hidden conflicts done in `95fb8c78`. Dirty data: Pull goes ahead, no warning. Guard done in `30fac53d`. | 2026-10-12 |
| BUG-21 | SVG security scan | SVG preview | major | Scan and binary start done in `8137e3a6`. Call guards in `f8b0693a`. Approve step is a warning the user can override. Design later. | 2026-10-12 |
| BUG-30 | Right-click selects the Files row | Files tree | major | Right-click should leave the selection and the open page alone. A left click on a folder still toggles. Queued on `files-pair-v1` (`tree-right-click`). | 2026-10-15 |
| BUG-31 | Folder drag toggles instead of moving | Files tree | major | `move_path` shipped under BUG-24. The press still rebuilds the folder row, so the drag does not run. Queued on `files-pair-v1` (`drag-folder-gesture`). | 2026-10-15 |

BUG-30. `show_tree_context` in `src/app/window/files_changes.rs` calls `select_tree_path` when the row is not already in `tree_picks`. The policy is `TreeSecondary::SelectOnly` in `src/worktree/workdir.rs`: a right-click does not open a file or toggle a folder, and it does select. A file opens. A folder replaces `tree_picks` and shows the Folder empty page. Expected: button 3 opens the menu, and `tree_picks`, the highlight, and the open page stay. Menu actions read `current_tree_rel` in `handle_tree_menu`, so the row under the pointer is stored beside the selection. A left click stays on `on_tree_row_click` and `tree_click` → `ToggleDir`.

BUG-31. BUG-24's `move_path` and `apply_drop_paths` move a folder when a drop arrives. The press is the same `GestureClick` as a file, and for a folder `on_tree_row_click` sets `activate` and calls `toggle_tree_dir`, which calls `apply_tree_rows` and destroys the row that owns the `DragSource`. A file press does not toggle, so a file drop still moves. Expected: a drag of a folder drops through `move_path` the same way a file drop does. A click that is not a drag still opens the folder.

BUG-24. The move helper shipped in `ui-inbox-v1` (`drag-folder`). In-tree drops that reach `apply_drop_paths` move files and folders alike via `workdir::move_path` (`src/worktree/workdir.rs`) and retarget open editor paths, undo history, expanded folders, and selections (`src/app/window/files_tree.rs`). The folder press still never becomes that drop. That gesture is BUG-31.

BUG-25. Fixed in `ui-inbox-v1` (`drag-cancel`). Pressing Escape during an active tree drag (`cancel_active_tree_drag` in `src/app/window/sidebar.rs`) or hovering back over the source row (`tree_drag_hover_cancels_on_source`) aborts the drag and leaves the tree and selection unchanged.

BUG-26. Fixed in `ui-inbox-v1` (`drag-copy`). `DragSource` and `DropTarget` advertise `DragAction::MOVE | DragAction::COPY`; `tree_drop_op(ctrl_held)` copies only while Control is held and moves on a plain drop.

BUG-27. Fixed in `ui-inbox-v1` (`large-file`). `workdir::load_file_head` reads and trims the first 64 KiB UTF-8 slice immediately on open, then `spawn_full_worktree_file_load` finishes `workdir::load_file` on a background thread and updates the buffer via `complete_background_file_load`.

BUG-28. Fixed in `ui-inbox-v1` (`tools-tab`). `add_tools_terminal_tab` (`src/app/window/tools_host.rs`) selects the newly appended `adw::TabPage` via `reload.tools_tabs.set_selected_page(&page)` before calling `grab_tools_terminal_focus`.

BUG-29. Fixed in `ui-inbox-v1` (`file-search`). `tree_filter.connect_changed` coalesces filter passes on idle (`schedule_tree_filter`) and spawns `workdir::list_all_files` on a background thread on the first active query so typing never blocks on the worktree walk.

BUG-20. The hidden-conflict part is done in `95fb8c78`: a conflicted .git-mgr path is a status row, so the resolver can show it and Pull keeps the merge open.
Uncommitted .git-mgr/data still does not block Pull when no merge is open. A dirty or staged, non-conflicted .git-mgr change passes is_clean() because worktree_status drops it
(src/git/status.rs:158-160 and :174-176, skip_app_metadata_path :231; is_clean :89-91).
(a) During an open merge, a resolved and staged but uncommitted .git-mgr change used to let pull_upstream reach repo.cleanup_state() and drop MERGE_HEAD.
Pull then merged again, so the resolution could be lost or folded into the next merge. That path is blocked in `30fac53d`.
(b) With no merge open, a dirty .git-mgr/data can be swept into the merge commit (remote.rs:~952-960, repo.commit then cleanup_state) or make repo.merge (~935) fail with no reason shown.
Shaine (2026-10-13): Pull goes ahead when nothing conflicts with incoming commits. No warning and no refuse.
Her words: "go with your recommendation only with the exception that I don't think a warning is necessary
since the commit isn't doing anything with the dirty data. They'll just be sitting there for the user to manage themselves."
(a) is BUG-20b, done in `30fac53d`. During an open merge (MERGE_HEAD present), any uncommitted .git-mgr change,
including one that is resolved and staged, blocks Pull just like a conflict, so cleanup_state never drops MERGE_HEAD.
Untracked github/, worklist/, and library.json do not count. Untracked files under data/ do.

BUG-21. The scan flags script tags, event-handler attributes such as onload, and external hrefs. A risky SVG starts as binary. Scan and binary start are done in `8137e3a6`.

Shaine (2026-10-13): a blocked SVG shows a warning the user can override. Her words: "A warning a user can override." It is not a hard refuse.
What gets shown, the temp file, and the scope are designed later. Not built.

External hrefs were already refused. Scripts and event handlers are refused too.

The media allow is dead_code again (`f8b0693a`). `svg_external_denied` is re-exported for tests. Paint tests count the `svg_risk_denied` calls, so a doc comment cannot satisfy them.

BUG-22. Fixed in `09043ea1`. The test is files_tree::open_in_files_tests::refocus_after_end_keeps_the_caret at files_tree.rs:3746.

The refocus assert is at :3786. It failed 1 of 3 full runs when another window held activation.
GtkText selected all and has-focus did not fire, so selection_bounds() stayed Some((0, 9)). Passed 5/5 alone.

The test waits until its window is active before that refocus.
refocus_after_another_window_was_active_keeps_the_caret steals activation first. Its assert is at :3834.
The rename caret keeper is unchanged.

BUG-23. Fixed in `3cfdcdeb`, `8c5a4e50`, and `644be152`. Five safe confirms run their main button on Enter.
Fifteen stay on Cancel. Tab or the arrow keys reach the other button. Escape cancels.
Open text is not selected. Enter in a delete field does not delete.

## Clone decisions 2026-10-13

Shaine approved these. They are not built here.

A cloned repo must never push back to the repo it was cloned from.
If the source already has .git-mgr, clone.json is still auto-committed on that history. It is never left uncommitted, and it is not a fresh root commit.
Clone is the public-repo entry only. It works anonymously, sends no token, and matches git clone URL behavior. Signed-in users reach private and org repos through the existing download path.
Clone from GitHub sits next to Refresh. Cancel all sits top-right on the progress area. The Clone button shows condensed progress. Each queued repo has a small X.
Cancelling a download stops the network work and removes the partial folder. Cloning runs in the background, and the queue panel is non-modal.
The queue is serial and FIFO, with no reordering. It is not kept across a restart, and partial temp folders are wiped at startup.
Clone & Archive queues while clones run. Failed items stay listed with Retry.
After Detach, pushes to the user's own repo are allowed, and pushes to the original source stay blocked. Clone accepts HTTPS GitHub URLs only.
Restore asks first only when local history and the source have diverged. With no divergence it runs without a prompt.
That confirm is destructive-class, so Cancel is the default and arrows and Tab reach the main button (BUG-23).
When Detach or Restore rewrites the source link in clone.json, the change is committed. It is never left dirty.
Build order v2.1 is approved. Clone step 1 starts once PV has passed review. One step at a time. No push. Clone is 14 build steps (1-14).

## PV flakes

T1 (2026-10-14): pdf_automatic_size_actual_size_and_resize and pdf_pages_refit_after_leaving_fullscreen are fixed; no test is accepted as flaky (Shaine 2026-10-14).
T2 (2026-10-14): pdf_huge_zoom_draws_a_tile_and_drops_it_on_zoom, pdf_tile_keeps_scroll_and_page_size, f2_rename_selects_the_basename_and_keeps_typing, and closed_reviews_are_freed are fixed at root cause (`sharp_step` cancellation guard, `tile.set_can_shrink(true)`, rename caret-keeper initial bounds + focus/edit tick guard, dialog unmap wait + tracked `ClonePanel` windows + `test_support` pump serialization). Full `cargo test --all-targets` passes 1,688/1,688.

The preview-view flaky-test batch is GTK timing. A full `cargo test` run can fail one of these. The same test passes when run alone.

Measured 2026-10-13. Baseline had 4 timeouts at test_support.rs:293.
Two are the 10s PDF wait, now media_view.rs:4267 (pdf_automatic_size_actual_size_and_resize, "50% stays after the window grows").
The other two were moved_excludes_file_still_dims_after_the_watch_moves and canvas_and_picture_map_the_rotated_letter_link, each at 2000ms.
Step 2 recorded 2 PVLATE waits in changing_owner_runs_the_lookup_again, ready after 2414ms and 2783ms (max 2783ms).
pdf_tile_keeps_scroll_and_page_size and pdf_huge_zoom_draws_a_tile_and_drops_it_on_zoom returned once page points were known, while the open measure was still in flight.
The wait now stays false until that measure finishes (`266b2867`).
enter_during_worklist_open_keeps_the_highlighted_file slept a fixed 80ms. The pick is an idle, so the test waits for it (`97fa606b`). The assert is editor_tests.rs:3933.
PUMP_DEADLINE_MS is 5000 (`7a52145f`). A passing wait still returns as soon as its predicate holds.
The after-fix loops for those three tests were 40 idle and 40 at 2x load, with 0 failures.
None failed outside test_support.rs:293, so those three are fixed. The PV batch stays open. The other rows were not in that loop.
Three full cargo test runs after the fix passed: 1525 passed, 0 failed, 3 ignored.

| Wait | Before (deadline 2000) | After (deadline 5000) |
|------|------------------------|------------------------|
| the lookup for the first owner starts | Ready at 2414ms and 2783ms (2 of 30 full runs). | No timeout in 3 full runs. |
| the page is laid out | Timeout at 2000ms in canvas_and_picture (1 of 30). | No timeout in 3 full runs. |
| the moved excludes file dims noise.txt | Timeout at 2000ms (1 of 30). | No timeout in 3 full runs. |
| the big scroll queues one tile | Timeout at 2000ms in one full run, and 2 of 6 at 2x load. | No timeout in 3 full runs. Not in the 40x loops. |
| open-measure laid out | Corrected predicate needed up to 3070ms at 2x load. | pdf_tile and pdf_huge_zoom: 0/40 idle and 0/40 load. |
| 50% stays after the window grows | Timeout at 10000ms (2 of 60 filtered runs). Not the shared guard. | Still 10000ms. Did not fail in 3 full runs. |

| Test | File | Note |
|------|------|------|
| pdf_automatic_size_actual_size_and_resize | src/preview/media_view.rs:4136 | Hardened with condition waits. Seen 2/9 on base once and 0/27 on a later true revert. |
| archive_icon_click_opens_the_archive_section | src/app/window/archive_freshness.rs:1192 | Timing flake. Failed in full cold-build runs after 17efd8ea. Passed alone. |
| card_toggle_follows_default_and_override | src/app/window/card_archive_menu.rs:469 | Timing flake. Failed in full cold-build runs after 17efd8ea. Passed alone. |
| pdf_pages_refit_after_leaving_fullscreen | src/preview/media_view.rs:3723 | Hardened with condition waits. Seen 2/9 on base once and 0/27 on a later true revert. |
| pdf_settings_gear_sets_zoom_and_leaves_versions_put | src/worktree/editor_tests.rs:3261 | Timing flake. Failed in full cold-build runs after 17efd8ea. Passed alone. |
| pdf_scrolled_page_sharpens_after_zoom | src/preview/media_view.rs:4528 | PV timing flake. wait_pdf_laid_out timed out at 2000ms. The shared guard is now 5000ms. Passed alone. |
| viewer_keys_actual_size_fit_and_zoom | src/preview/media_view.rs:4024 | Accepted as PV-class by Tarz during BUG-11. Same pump_until deadline, now 5000ms (test_support.rs:293). Passed alone. |
| pdf_tile_keeps_scroll_and_page_size | src/preview/media_view.rs:4944 | Fixed in `266b2867`. Wrong-state race on the stack assert. 0/40 idle and 0/40 load. |
| worklist_open_bar_matches_list_and_follows_dismiss | src/worktree/editor_tests.rs:3940 | PV wait class. Shared pump guard is now 5000ms (test_support.rs:293). |
| a_closed_page_is_freed_while_link_review_is_open | src/preview/media_view.rs:2859 | 10th PV test. Hang guard is test_support.rs:293. Did not fail in 3 full runs. |
| pdf_huge_zoom_draws_a_tile_and_drops_it_on_zoom | src/preview/media_view.rs:4815 | Same open-measure race. Fixed in `266b2867`. 0/40 idle and 0/40 load. |
| pdf_small_scroll_queues_nothing_and_a_big_scroll_queues_one | src/preview/media_view.rs:4986 | Real predicate. Timed out at 2000ms (one full run, and 2 of 6 at 2x load). No timeout in 3 full runs. |

The `fpc_` dialog tests crashed on teardown with SIGSEGV. Each dialog was still mapped when the window guard dropped, and a stale Wayland event used that destroyed surface.

The tests now pump until the dialog is unmapped, then drain events already queued. The guard then hides, detaches, and destroys the window, in the same order as `close_now`.

## repo_watch / focus timing

GTK focus timing, outside the preview-view batch. A full `cargo test` run can fail this test. It passes when run alone.

| Test | File | Note |
|------|------|------|
| collapsed_edit_shows_without_refocus_and_a_quiet_tick_does_not_repaint | src/app/window/repo_watch.rs:2855 | 7000ms wait at :2976. Showed assert at :2991. Passed alone. |

## Parked / deferred

| ID | Title | Area | Why parked | Found |
|----|-------|------|------------|-------|
| | | | | |

## Done

| ID | Title | Fixed in | Notes |
|----|-------|----------|-------|
| BUG-23 | Confirm dialog defaults | `3cfdcdeb`, `8c5a4e50`, `644be152` | Enter runs the safe button. Other confirms stay on Cancel. Tab and arrows reach it. Open text is not selected. |
| BUG-22 | Caret refocus flake | `09043ea1` | Rename tests wait until the window is active before refocus. A second window that takes activation is covered too. |
| BUG-20b | Open-merge .git-mgr guard | `30fac53d` | An open merge stays open when .git-mgr has uncommitted changes, including a resolved staged file. Untracked cache files do not count. |
| BUG-19 | GitHub clone confirm dialog defaults to Cancel | `8f7cf6a9` | Enter runs Clone (github_home.rs:2287) and Clone & Archive (:2300). Escape cancels. Progress stays Cancel. |
| BUG-11 | Icon licence text and leftover website URLs | `61e1fcec` | The icon README names CC-BY-SA-4.0. Older copyright stanzas drop the website lines and keep the licence names. |
| BUG-3 | Worklist dropdown clipped over Tools pane | `c90bb794` | The open bar sits on the window overlay with the list, so Tools no longer cuts off the file name, Copy path, or Clear all Pins. |
| BUG-18 | Worklist dropdown pushes Versions out of view | `c90bb794` | The open bar overlays Versions. A slot keeps the closed width, so Versions returns when the list closes. |
| BUG-7 | Scroll lock on selected files | `58b21980` | Tools cover left the source view unable to take the wheel. An outside save clamped that scroll. The open-top pin was not re-armed. |
| BUG-6 | Ctrl+B then Enter during the open animation | `b5201524` | Enter during the Worklist open opens the highlighted file. A dialog or a text field keeps Enter. |
| BUG-8 | Click-outside to leave Tools pane focus | `19b4704d` | Clicking the preview, the left pane, or the toolbar takes keys from the Tools terminal. Clicking the terminal gives them back. |
| BUG-1 | F2 / rename: select basename only | `2e34e21d` | F2 focuses the name. A file selects the name before the extension. A folder or a dotfile selects the whole name. Letters, Delete, and Enter reach that field. `fc524d52` leaves the caret where you put it after you leave that field. |
| BUG-4 | GitHub tab empty-click preview flicker | `a00606ad`, `08272d10`, `237df710` | Empty space on Repository Management names the local changes. One change reads "1 local change". More than one reads "N local changes". A clean tree stays "No local changes". A matching title still replaces a stale description. |
| BUG-2 | Esc closes GitHub Center | `c0595f3f` | Esc dismisses GitHub Center (2026-09-26). Refined by `6b8d9fe3`. |
| BUG-5 | Expand/Collapse all: selection-scoped + freeze guard | `22f78131` | Expand and Collapse act on the selected folder. Expand opens that folder and the folders directly inside it. Collapse closes that folder and everything under it. |
| BUG-10 | Release binary embeds build path for GSettings schema lookup | `057a7441` | Release builds use an installed schema and do not compile one at startup. Debug builds still search the crate data directory and the current directory. A macOS bundle looks in Contents/Resources/share/glib-2.0/schemas beside the executable. |
| BUG-12 | Kind-row archive icon aborts on click | P0a | Introduced in `23cab42`. Clicking the archive icon on Repository Center or Repository Management aborted with `RefCell already borrowed` at `archive_freshness.rs` (the click still held `worktree.borrow()` while `paint_archive_state_button` called `borrow_mut`). Archive, Update Archive, and Archive current each repaint that icon. The click now copies the action and the path into locals before the handler runs. Archive still calls `present_archive_repository(reload, false)`. |
| BUG-13 | Center Open Folder opens the wrong folder | P0b | **Open Folder** used the repository open in the main window. It now uses the Center target path: the unlinked Local row, then the selected GitHub row's local copy. A GitHub-only row with no copy does nothing. |
| BUG-14 | Row push publishes the wrong repository | P0b | When a fetch said the GitHub repository was missing, the publish dialog ran on the open repository. The dialog opens only when that path is the one being pushed. Otherwise the toast says to open it, then use **Create & Push**. |
| BUG-15 | Create & Push offered for a non-GitHub remote | P0b | A repository whose origin is not github.com was treated as local and offered **Create & Push**, then told it already had a remote. `repository_remote_offer` is the one decision. That repository gets **Pull / Push** for its remote. |
| BUG-16 | A failed open stages files in the previous repository | P0b | After a refused open, staging still ran in the repository that stayed open. The open must match the target (`open_took`) or nothing is staged. |
| BUG-17 | Publish follows a repository opened during create | P0b | The publish dialog read the open repository again on submit, and again after create, for About, origin, and push. The path is captured when the dialog opens and kept through those steps. |

## Closed

| ID | Title | Status | Notes |
|----|-------|--------|-------|
| BUG-9 | SVG fixtures/assets carry xmlns/URL attributes | Closed (won't fix) | xmlns in the bundled SVG icons is allowed because it is never fetched. Real links (href or external refs) stay forbidden. The https test fixtures stay on purpose as refusal fixtures. Revisit if a security issue is found. |

## Forked paths

Phase 8 FP-B, FP-C and FP-D. One owner each.

| ID | Owner | Status |
|----|-------|--------|
| A3 | `tree_empty_copy` in `src/app/window/files_tree.rs` | done |
| A4 | `history_empty_copy` in `src/app/window/sidebar.rs` | done |
| D1 | `show_commit_tab`, `hold_dirty_files_tab`, `clear_version_chrome` | done |
| B2 | `load_capped_bytes` and `raster_header` in `src/worktree/md_preview.rs` | done |
| D2 | `show_media_page` and `show_work_page` | done |
| D2b | `leave_center_and_account` and `show_conflicts_tab` | done |
| C4 | `focus_dialog_start` in `src/preview/link_review.rs` | done |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.46 | BUG-30 and BUG-31. Right-click selects; folder drag still toggles. Queued on `files-pair-v1`. Pair chrome and markdown mode stay workboard phases (2026-10-15) |
| 1.0.44 | BUG-24..BUG-29 from the 2026-10-15 notes. Queued on `ui-inbox-v1` (`drag-folder` through `file-search`). Side-by-side file view is a workboard phase, not a defect row (2026-10-15) |
| 1.0.43 | T2 done: root-cause fixes for PDF sharp-step cancellation, tile shrink/scroll layout, F2 rename caret/focus tick, `closed_reviews_are_freed` unmap wait, and `clone_panel` window tracking / pump serialization; 1,688/1,688 full-suite pass (2026-10-14) |
| 1.0.42 | PDF size and fullscreen-refit rows record 2/9 on base once and 0/27 on a later true revert, after condition waits (2026-10-14) |
| 1.0.41 | BUG-23b. Undo last commit, stash file delete and discard hunk use the tested builders. Enter in the Delete repository name field is tested (2026-10-13) |
| 1.0.40 | BUG-23 is done (`3cfdcdeb`, `8c5a4e50`). Safe confirms run their main button. Destructive confirms stay on Cancel. Clone step 1 waits on PV only (2026-10-13) |
| 1.0.39 | BUG-22 is done (`09043ea1`). Caret refocus tests wait for an active window. BUG-20 cites status.rs:231 and remote.rs:~952-960 (2026-10-13) |
| 1.0.38 | BUG-20b is done (`30fac53d`). An open merge stays open when .git-mgr still has uncommitted changes. Untracked github/, worklist/, and library.json do not count (2026-10-13) |
| 1.0.37 | Open-measure PDF waits and the Worklist pick wait are fixed (`266b2867`, `97fa606b`). Pump hang guard is 5000ms (`7a52145f`). Late-wait table recorded. PV batch stays open (2026-10-13) |
| 1.0.36 | Shaine's 2026-10-13 decisions. PV measure stays open. BUG-23 is 20 confirm dialogs, split approved. Build order v2.1 is approved. Clone is 14 steps (1-14) (2026-10-13) |
| 1.0.35 | Paint tests count the svg_risk_denied calls (`f8b0693a`). The media allow is dead_code only. Approve step stays open (2026-10-13) |
| 1.0.34 | BUG-21 scan and binary start done (`8137e3a6`). Approve step stays open, waiting on Shaine. The worklist open bar is a PV flake (2026-10-13) |
| 1.0.33 | BUG-19 done (`8f7cf6a9`). Clone and Clone & Archive confirms default to the primary button. Progress dialogs stay Cancel (2026-10-13) |
| 1.0.32 | Dirty non-conflicted .git-mgr paths pass is_clean() (status.rs:158-160, :174-176, :197, :89-91). Pull may drop MERGE_HEAD or fold them. Waiting on Shaine (2026-10-13) |
| 1.0.31 | BUG-20 hidden conflicts are done (`95fb8c78`). Dirty .git-mgr/data on Pull stays open for Shaine. pdf_tile row re-checked at media_view.rs:4932 (2026-10-13) |
| 1.0.30 | The fpc_ teardown crash is fixed: pump until the dialog is unmapped before the window drops. The viewer_keys row says Accepted (2026-10-13) |
| 1.0.29 | viewer_keys was accepted as PV-class by Tarz during BUG-11. pdf_tile_keeps_scroll_and_page_size is a PV wait (2026-10-13) |
| 1.0.28 | FP-C done. C4 is `focus_dialog_start`. repo_watch focus timing is its own flake group. viewer_keys stays PV-class from BUG-11 (2026-10-13) |
| 1.0.27 | BUG-11 done (`61e1fcec`). Icon README names CC-BY-SA-4.0. Older copyright stanzas drop website lines. Named three PV timing flakes (2026-10-13) |
| 1.0.26 | The plain path hides the Worklist bar, and dismiss uses that bar's bounds (2026-10-13) |
| 1.0.25 | Tests guard the open Worklist bar: overlay parent, Versions stays put, and dismiss follows that rect (2026-10-13) |
| 1.0.24 | BUG-3 and BUG-18 done. The open Worklist bar overlays Tools and Versions (`c90bb794`, 2026-10-13) |
| 1.0.23 | Named four PV timing flakes. BUG-22 and the PDF size test stay members of that batch (2026-10-12) |
| 1.0.22 | Named the preview-view flake batch. Added pdf_automatic_size_actual_size_and_resize at media_view.rs:4131. BUG-22 test is files_tree.rs:3746; assert is :3784 (2026-10-12) |
| 1.0.21 | Restored the 1.0.19 SVG row as BUG-20. BUG-20 cites remote.rs:891 and :881-896. Added BUG-22, the caret refocus flake (2026-10-12) |
| 1.0.20 | BUG-20 is the .git-mgr stuck merge and hidden data. The SVG security scan is BUG-21 (2026-10-12) |
| 1.0.19 | Added BUG-20. SVG security scan for scripts, event handlers, and external hrefs. Not built (2026-10-12) |
| 1.0.18 | FP-D done. B2, D2, and D2b each have one owner (2026-10-12) |
| 1.0.17 | FP-B done. A3, A4, and D1 each have one owner (2026-10-12) |
| 1.0.16 | Added BUG-19. The GitHub clone confirm dialog defaults to Cancel. Log only, not scheduled (2026-10-12) |
| 1.0.15 | Added BUG-18. The Worklist dropdown pushes Versions out of view. Future fix, not urgent (2026-10-12) |
| 1.0.14 | BUG-7 done. A source file scrolls with Tools open, and an outside save keeps that scroll (`58b21980`, 2026-10-12) |
| 1.0.13 | BUG-6 done. Enter during the Worklist open opens the highlighted file (`b5201524`, 2026-10-12) |
| 1.0.12 | BUG-8 done. Clicking the preview, left pane, or toolbar leaves the Tools terminal (`19b4704d`, 2026-10-12) |
| 1.0.11 | BUG-4 credits `08272d10`. A matching title still replaces a stale description (2026-10-12) |
| 1.0.10 | BUG-4 names the local changes on Repository Management. A clean tree stays on no local changes (2026-10-12) |
| 1.0.9 | BUG-4 done. Empty space on Repository Management keeps no local changes (2026-10-12) |
| 1.0.8 | BUG-1 done. BUG-2 is `c0595f3f` (2026-09-26), refined by `6b8d9fe3`. `22f78131` is BUG-5 only (2026-10-12) |
| 1.0.7 | BUG-10, BUG-2, and BUG-5 done. BUG-9 closed, won't fix: bundled xmlns stays (2026-10-12) |
| 1.0.6 | BUG-13–BUG-17: actions follow the repository on screen (P0b, 2026-10-07) |
| 1.0.5 | BUG-12 kind-row archive icon `RefCell` abort, introduced in `23cab42`, fixed in P0a (2026-10-07) |
| 1.0.4 | Added BUG-10 (settings schema build path) and BUG-11 (licence text and URLs) from B6.2 review (2026-10-06) |
| 1.0.3 | Renamed bug IDs B# → BUG-# to avoid clash with Phase 6 slice IDs (2026-10-05) |
| 1.0.2 | Added BUG-9 SVG xmlns/URL fixtures scan (2026-10-05) |
| 1.0.1 | Added BUG-1–BUG-8 from Shaine (2026-10-05) |
| 1.0.0 | Scaffold for post–Phase 6/7 revisit (2026-10-05) |
