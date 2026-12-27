---
title: "src/app/window/"
description: Catalog of window noun leaves (spawn in mod.rs; picker, sidebar, composer, GitHub changes pane, shared repo card, hunk_nav, history, tools). The Files tree moved whole to the Linux host.
version: "1.1.294"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../kit/rules/files.md
  - ../../../docs/project_build/continuity.md
  - ../README.md
  - ../../host/linux/common/ui/README.md
last_updated: "2026-12-26"
---

# src/app/window/

Editor window. `mod.rs` is spawn/present only (≲ 800). Continuity: [continuity.md](../../../docs/project_build/continuity.md).

**Related:** [files.md](../../../kit/rules/files.md) · [continuity.md](../../../docs/project_build/continuity.md) · [src/app/](../README.md) · [Files tree](../../host/linux/common/ui/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Window spawn, primary menu, path-button task pill, and the Tools column hold for markdown Split. History's first page reads `history_empty_copy`. Local branches and the worktree total sit on the start side of the header. |
| `session.rs` | Window session state: History reload, panes, the Files list scroll hold, and the one clone queue owner. |
| `actions.rs` | Window actions for export, open, toasts, fullscreen, and the GitHub catalog. |
| `archive_center.rs` | Archived Repositories page. The preview is the shared card: colour app logo, archived date, passive freshness mark, fixed About, Restore, and the zip size. Restore shows Restoring…, then Open, and does not open the repository by itself. Export, Show in Files, and Delete Archive are under **⋯**. Rows show each repository's icon. An archive with no folder on this computer has Restore. Back stays visible. Arrows move the list. Enter follows Restore or Open. Escape returns to Repository Center. |
| `archive_freshness.rs` | Archive freshness for the open worktree, the selected clone, and the archives preview. The kind-row icon shows the status and opens its own archive popover |
| `archive_popover.rs` | The card's archive icon popover: a status line, then Auto-update with the standard checkbox, then Archive locally or Update Archive, Archive & Close, and Open Archive. Opens at the icon with the first live row focused |
| `card_archive_menu.rs` | Archive popover rows: status, then Auto-update with the standard checkbox, then Archive locally or Update Archive, Archive & Close, and Open Archive. Painted with the kind-row icon from the same freshness and busy state |
| `archive_auto.rs` | Background archive rewrite 10 seconds after a commit or push, and after two quiet minutes when out of date. Each repository's setting overrides the Preferences default. Busy work waits. A toast names the repository |
| `composer.rs` | GitHub-tab commit message, empty-field suggestion, and confirm. |
| `confirm_keys.rs` | Confirm defaults. Enter runs Save anyway, Push, Pull, Restore, or Commit. Other confirms stay on Cancel. Escape cancels. Dialog text is not selected when it opens. |
| `snapshot_calendar.rs` | Snapshot date for a linked clone. History's clock and Choose Snapshot Date open the same month. Two commit pages mark the newest days. Any day can be selected. A day with no loaded commit uses the newest loaded commit before it. The day mark is a square centered on the number. Use current follows the latest source. Cancel does not fetch. The link and the depth stay. |
| `sidebar.rs` | Files, GitHub, History tabs. `history_empty_copy` is the History empty page. One focus list and one text check. A click on the preview, left pane, or toolbar leaves the terminal. |
| `files_reveal.rs` | Show in Files for a repository and an archive. Both open the parent folder in the file manager |
| [files_tree.rs](../../host/linux/common/ui/files_tree.rs) | Moved whole to the Linux host. Files tree, background filter walk, in-tree move/copy/cancel drag, first-chunk and background file load, and two-file side-by-side compare. `tree_empty_copy` is the empty page. `hold_dirty_files_tab` and `clear_version_chrome` switch tabs. |
| `files_changes.rs` | GitHub-tab file lists, suggestions, conflicts, and Repository Management. Long lists keep every path and draw on-screen rows. GitHub keeps the scroll. Unstaged and Staged show lined-up added and removed counts. A clean linked clone shows the last commit's date in the title, and a padlock when that date is locked. |
| `branch_review.rs` | Title-bar worktree total. A clean worktree reads Clean and Copy summary. Each file shows its icon. A path opens on GitHub with Show line changes. All changes fills the preview. Copy pastes that diff. |
| | The publish bar applies the linked-clone push block. |
| `changes_menu.rs` | GitHub/Stashed multi-select (Ctrl/Shift click), N-files-selected empty preview, and right-click Stage/Unstage/Discard/Stash/Unstash (keep dialog on many)/Delete/Edit |
| `github_home.rs` | GitHub-tab home and Repository Management. Shared card and fixed About box. Card padding matches the Center. Catalog clone and Clone & Archive enqueue on the window queue. `github_repo_for_path` is `src/github/repo_path.rs` |
| `card_menu_gate.rs` | When the card shows Open and its menu, and when Archive & Close may run. Missing projects, unknown status, or a busy or dirty repository turns it off |
| `card_open_links.rs` | The card's last line, Open Link: GitHub and Local Folder. Same in both panels. A missing link stays in place, dimmed. Local Folder opens the repository folder |
| `repo_card.rs` | Shared card: colour app logo, title, centred kind with the archive icon, a fixed About box, one action, and the Open Link line. Repository Center, Repository Management, and Archived Repositories share the width and padding. Long About text wraps and is clipped |
| `repo_delete.rs` | Delete Repository… from the card ⋯ menu. Optional Archive & Close first. Otherwise a confirm, or the typed name for the last copy or uncommitted changes, then the system trash. Never GitHub |
| `repo_clean.rs` | Clean… above Delete Repository… deletes ignored untracked files on disk while .git and .git-mgr stay |
| `repo_facts.rs` | One sync classify (`classify_repo_sync`) and one archive offer (`repo_archive_offer`). Both take a path and cached facts. Neither calls `git::load_status` |
| `repo_busy.rs` | Which repositories are busy, keyed by their real path. Pull, Push, Create & Push, and Archive hold only their own repository; a second action on it is refused by name. The hold clears when the work ends or fails. |
| `repo_panel.rs` | Shared panel chrome and `dispatch_repo_panel`. One fixed slot shows one button or the progress bar. Enter runs that button. Pull & Push pulls, then pushes, on one click. A plain Pull never pushes. A pinned clone keeps Update from source and asks before the files move. Create & Push from Repository Center stays there |
| | A linked clone keeps Push visible and insensitive, with the long status line and the short tooltip. |
| `publish_dialog.rs` | Shared Create & Push dialog. Name shows a live check or stop mark. Publish waits until that name is free |
| `center_panel.rs` | Center facts and paint. A closed row shows the same button as an open one. Work state comes from status, the snapshot, or saved row facts. A closed local row reads local remotes before its offer. Clicks and Ctrl+Enter use `dispatch_repo_panel` |
| | A path row paints the linked-clone push block after the card. |
| `center_keys.rs` | Repository Center keys: Enter opens or clones the highlighted row, or opens Archived Repositories from the footer. On that page, arrows move the list and Enter follows Restore or Open. Ctrl+Enter runs the card button |
| `clone_open.rs` | Clone and Open: carries the open-after flag from the Center card button, Enter, or Ctrl+Enter to the clone finish, and opens only if the Center still shows that row selected. The row icon only clones |
| `clone_panel.rs` | Clone from GitHub panel (`Ctrl+D`): numbered URL box, history-depth dropdown (0, 5, 10, 20, 50, 100, All), a clock for the current month, queue rows, X, Retry, Detach from GitHub Source, and Restore Link. The dropdown and the clock sit on the help row and edit the selected public GitHub URL line. No selection leaves them inactive. That line is a Files row: bright accent on the band, a dark gap under it, and the URL on the text-box fill. One add row with `list-add-symbolic` sits under the last line. A line that is not at depth 0, or that has a chosen commit, shows a clock mark on its right. Each line clones with its own depth and snapshot. Days with a commit get the accent dot. Choosing a dotted day lists that day's commits. Choosing a row shows its message and becomes that line's snapshot. Clone is a separate press and pins that commit when it is not the tip. Changing month or day drops the previous request. One worker; catalog and archive jobs share it |
| `clone_panel_tests.rs` | `clone_panel` dialog, action-bar, and detach/restore GTK tests (`#[cfg(test)]`) |
| `clone_panel_live_tests.rs` | `clone_panel` live local-clone and `Clone from GitHub` sidebar group GTK tests (`#[cfg(test)]`) |
| `clone_panel_join_queue_tests.rs` | `clone_panel` active-batch join-queue and retry GTK tests (`#[cfg(test)]`) |
| `center_open.rs` | Opening from Repository Center rows: the named open button on each local row, double-click, Enter on the highlighted row, and Ctrl+O while the list has focus. Elsewhere Ctrl+O still opens the repository list. |
| `center_row_status.rs` | Status on Repository Center rows: work state beside the open button, and a check when the archive matches the latest commit and the tree is clean. Loaded in the background. Fixed width |
| `center_search.rs` | Header search in Repository Center. Typed words narrow the lists, and matching archives appear under Archived. Accented letters stay in the box. On Archived Repositories the search stays inactive |
| `github_auth.rs` | Sign-in and sign-out chrome, including the invalid-session toast. |
| `history_list.rs` | History-tab windowed commit list and its file preview. A linked clone, including a full history, shows Commit history and the depth dropdown. A higher step fetches parents. A lower step asks, then the list drops commits outside the new limit, including a drop to 0. Files and the pin stay. Cancel returns the dropdown. The clock opens the snapshot calendar and turns blue while a date is locked. |
| `hunk_nav.rs` | Opt-in GitHub hunk staging toggle and floating Prev/Next/Stage nav |
| `library_picker.rs` | Repository Center overlay. Signed-in GitHub repositories are one section per owner, signed-in account first. Refresh keeps the selection. Search keeps keys. Sort and publish facts are `src/library/picker_facts.rs`. Choose Snapshot Date sits above Detach from GitHub source. Detach only removes the link. Cancel leaves the link and the depth. |
| `open_followup.rs` | `leave_center_and_account` closes Center, then the account page. `show_conflicts_tab` opens conflicts. `show_commit_tab` shows GitHub. Nothing is staged until that follow-up. |
| `picker.rs` | Open Repository geometry, keyboard navigation, and the path-button label. |
| `picker_size.rs` | Picker geometry unit tests (`#[cfg(test)]`) |
| `card_shots.rs` | Ignored review shots of the repository card (`#[cfg(test)]`). `GM_VISUAL=1` writes `target/visual/` |
| `version_menu.rs` | Versions commit list. Same overlay, placement, and Up/Down/Enter/Escape motion as Worklist. Ctrl+E opens it while Versions is open |
| `preview_host.rs` | Before/After preview, Versions, media, and the worktree review. Removed lines sit on Before. Added lines match the summary. Two lines stay above and below each change. `set_empty_copy` sets the empty title and body. |
| `staged_chooser.rs` | Pull's guided choice for staged app data GitHub also changed: side-by-side sizes, Keep mine / Take theirs / Open in editor, Cancel by default. |
| `staged_chooser_tests.rs` | `staged_chooser` modal dialog GTK tests (`#[cfg(test)]`) |
| `repo_watch.rs` | Worktree file watch, GitHub sync Pull on a worker (also from the Push pause). |
| | A gitignore, each global ignore file's folder, exclude, git config, or the index drops the affected rules, clears the cache, rebuilds, and refreshes the Files list. |
| | Several of those in one moment all apply. Moving the global ignore file moves that watch. The index matches the open repository's git directory. |
| | Config matches that directory or the common git directory. Both are cached when the repository opens. The extra excludes path is read on a worker and applied when it returns. |
| | Git status is read off the main thread about every 2 seconds while the window is focused and about every 5 seconds when it is not. A minimised or hidden window pauses that read. |
| | File watches share it, one at a time, and it waits while a git operation is running. Focusing the window reads again immediately. Commit confirm and Pull / Push progress. |
| | A linked clone returns from Push before any fetch. Every remote is refused until Detach. Pull still refreshes clone.json. |
| `sync_chain.rs` | Pull & Push: pulls, then pushes the same repository on one click. Stops on conflicts or changes. A plain Pull never pushes. After-pull and the success toast are `src/github/sync_plan.rs` |
| `island.rs` | Task-complete island notice and card on the path button. |
| `tools_host.rs` | Tools overlay host: tabs, width, busy poll, and terminal focus. |
| `session_bind.rs` | Window signal wiring for tabs, Tools, Worklist, and markdown. The open Worklist bar shares the list overlay. Worklist and repository-list keys yield for a dialog or text field. |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md). Update `WINDOW_ORACLE` in the same change set if a compiled leaf is added.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.294 | A locked snapshot turns the History clock blue. A clean linked clone shows that commit's date, with a padlock when the date is locked (2026-12-26) |
| 1.1.293 | An empty snapshot date uses the newest loaded commit before it. The day mark is centered on the number. A lower history depth removes those rows (2026-12-26) |
| 1.1.292 | The snapshot date dialog uses the 34px actions. A date confirms from the month page. Use current follows the source (2026-12-26) |
| 1.1.291 | Commit history names the depth dropdown. The snapshot calendar locks a date from History and from Repository Management (2026-12-26) |
| 1.1.290 | History uses the depth dropdown. A lower step hides commits outside the limit. Detach no longer sets depth (2026-12-26) |
| 1.1.289 | The selected clone line is a Files row. The URL stays on the text-box fill (2026-12-26) |
| 1.1.288 | The selected clone line is one quiet row plate. The URL keeps the normal text color (2026-12-26) |
| 1.1.287 | The selected clone line is a full-width row band. One add row sits under the last line (2026-12-26) |
| 1.1.283 | Choosing a dotted day lists that day's commits. Clone pins that snapshot when it is not the tip (2026-12-26) |
| 1.1.282 | The clone URL row has a clock. It marks commit days in the visible month (2026-12-26) |
| 1.1.281 | A pinned clone keeps Update from source and asks before leaving that snapshot (2026-12-26) |
| 1.1.280 | The Clone from GitHub URL row has a history-depth dropdown. The selected step is 0 (2026-12-26) |
| 1.1.279 | Clean… on the card menu deletes ignored files an archive would leave out (2026-12-19) |
| 1.1.278 | A clean worktree keeps Clean beside Local branches. Copy summary places the path, branch, and last commit on the clipboard (2026-12-19) |
| 1.1.277 | The header no longer has a Repository data control (2026-12-19) |
| 1.1.276 | Repository data opens from the header, immediately left of Tools (2026-12-08) |
| 1.1.275 | Show line changes also keeps the two unchanged lines below each change (2026-12-08) |
| 1.1.274 | Show line changes keeps the two unchanged lines above each change (2026-12-08) |
| 1.1.273 | An open file uses the same added and removed counts as its summary (2026-12-08) |
| 1.1.272 | Removed lines sit on Before in red. Added lines sit on After in green, just left of Edit or Close (2026-12-08) |
| 1.1.271 | The GitHub Before/After bar and Versions show added and removed lines just left of Edit or Close (2026-12-08) |
| 1.1.270 | Each file in the title-bar panel shows its icon. A path opens on GitHub with Show line changes (2026-12-08) |
| 1.1.269 | The title-bar review leaves out `.git-mgr` (2026-12-07) |
| 1.1.268 | The title-bar total matches the Local branches button height. The short id copies the full commit id. The date opens History (2026-12-07) |
| 1.1.267 | The title-bar panel is one fixed-width All changes list. Counts share one edge. A cut-off path shows its full name (2026-12-07) |
| 1.1.266 | The title-bar total opens the last commit, Copy, Recent changes, and All changes. A path opens on Files. All changes uses preview stack child `review` (2026-12-07) |
| 1.1.265 | The title bar, to the right of Local branches, shows one worktree total against the last commit (2026-12-07) |
| 1.1.264 | Switching to GitHub leaves the changes list where it was. A row does not slide under Repository Management (2026-12-07) |
| 1.1.263 | Line counts use a monospace face, a slash, and a shared right edge. Hover icons keep their gap (2026-12-07) |
| 1.1.262 | Unstaged and Staged rows show added and removed lines. File actions appear on hover (2026-12-07) |
| 1.1.261 | A long Unstaged, Staged, or Conflicts list keeps every path and draws only the rows on screen, plus a short margin (2026-12-07) |
| 1.1.260 | Repository Center groups signed-in GitHub repositories by owner (2026-12-06) |
| 1.1.259 | Files tree moved whole. Sync plan, sync graph, picker facts, and repo path are core (2026-10-24) |
