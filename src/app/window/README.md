---
title: "src/app/window/"
description: Catalog of window noun leaves (spawn in mod.rs; picker, sidebar, composer, files, GitHub chrome, hunk_nav, history, tools). Open when splitting a leaf; not git2 or OAuth.
version: "1.1.32"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../kit/rules/files.md
  - ../../../docs/project_build/continuity.md
  - ../README.md
last_updated: "2026-09-23"
---

# src/app/window/

Editor window. `mod.rs` is spawn/present only (≲ 800). Continuity: [continuity.md](../../../docs/project_build/continuity.md).

**Related:** [files.md](../../../kit/rules/files.md) · [continuity.md](../../../docs/project_build/continuity.md) · [src/app/](../README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `present` / `spawn_window`; primary menu theme then **Open Repository**; path cluster `[path_label][path_done_dot]` centered in the 240px path button (dot hugs the path text, not overlay End on `path_host`); `WINDOW_ORACLE` concat for tests |
| `session.rs` | `HistoryReload` and pane structs; disabled window-action helper (`toggle-tools-expanded`) |
| `actions.rs` | Open, toast, fullscreen actions; primary-menu GitHub catalog (Ctrl+Shift+O) replaces Signed in as … |
| `composer.rs` | GitHub-tab commit message + Ctrl+Enter confirm; restore subject/comment after undo |
| `sidebar.rs` | Files \| GitHub \| History tab row and stack |
| `files_tree.rs` | Files-tab tree GTK (open, keys, drop; visiting/open folder icons); OS paste/drop of `FileList` and `text/uri-list` folders through `paste_external`; COPY drag over a folder uses `drop-hover` (same paint as selected) and expands that folder after 1s (`TREE_DROP_EXPAND_MS`; DropTarget stays on the list; hover CSS reapplied after `apply_tree_rows`); file/gap shows a 2px insertion marker for `paste_dest`; leave/drop clear hover, timer, and marker; right-click Paste enabled from clipboard formats (FileList or uri-list) as well as in-app copy; empty-selection paste dest is worktree root (not leftover cursor); empty-list click deselects; `files-drop-target` wraps the full list; per-repo view snapshot; switching worktree (Ctrl+O) closes the GitHub account slide-down and Stashed files so GitHub shows Unstaged/Staged; Ctrl+1/2/3 Files/GitHub/History; Ctrl+Shift+G GitHub account slide-down; Ctrl/Shift multi-select with N-files-selected empty editor; many-pick menu Copy/Paste/Delete/Properties; Properties dialog matches GNOME Files (icon header, preference groups, 400px); opening a tree file restores Tools from maximize to half width; markdown while Tools is open stores Split and displays Viewer; jpg/png/bmp/svg/pdf use `preview_kind` then the media page; header path tooltip is `file_path_tooltip` (`./…` from `$HOME` through the Ctrl+O worktree); Versions closes when the tree selection is no longer that file; file names not in HEAD use `files-uncommitted` (warning color; folders are not tinted) |
| `files_changes.rs` | Files path menu is filled from status via `set_edited_candidates`; GitHub-tab unstaged/staged/conflicts lists, confirmed Discard all under Unstaged, Stashed files (slides up over the lists; Undo last commit hidden while open, while conflicted, and when the tip is published or classify fails; shown for Ahead/NoUpstream), stash save on the button (Name and Email form when a clone has no identity on file), A/B Unstash/Keep and row Delete apply one path then the next row, per-file Unstash keep dialog stacked (not picker geometry); Undo last commit confirm dialog shows a message snapshot with Files | Stash lists to the right (`undo_path_list` reused by catalog Cannot pull); signed-in username button always at the top slides down GitHub account contents over Undo last commit and Stashed (those controls stay laid out; opaque sidebar fill; Ctrl+Shift+G); username GitHub mark matches heading text and turns accent blue when unpublished (64px slide-down logo stays text color); combined Pull/Push primary from `github_sync_plan` (Checking for updates overlay; suggested-action on Pull/Push/Create/conflicts; disabled **All commits are Pushed** when idle); first cover open may `ls-remote`; selecting a change or stash file restores Tools from maximize to half width; Files tree context Paste enable syncs OS clipboard formats |
| `changes_menu.rs` | GitHub/Stashed multi-select (Ctrl/Shift click), N-files-selected empty preview, and right-click Stage/Unstage/Discard/Stash/Unstash (keep dialog on many)/Delete/Edit |
| `github_home.rs` | GitHub-tab home, PR/issue paint, refresh (repo list off the UI thread; catalog hydrates `.git-mgr/github/repos.json`); clone confirm (destination only) plus progress bar; shared Create / Create-and-push dialog (About not Description; 400px capped to the window; Name `document-edit-symbolic` pencil hidden; Name lookup starts on open (set_text after connect_changed) then debounce while typing; reserved Name suffix slots; `selection-mode-symbolic` / `action-unavailable-symbolic`; taken/invalid copy is the icon tooltip); username slide-down top-aligned inside the left pane width (64px github-symbolic, heading/text color), Create-and-push hint under the logo when there is no github.com remote, **About** as wrapping plain text plus **Edit** (growing text field; Save PATCHes GitHub description), Stars / Watching / Forks from `.git-mgr` then a background GET, Open from GitHub (above the combined primary), one Pull/Push pill (Checking spinner in front; no second Pull button; no Sign out / Signed in as / repository line); first cover open `ls-remote` off the UI thread; Push/Pull progress bar |
| `github_auth.rs` | Sign in / Sign out chrome on the window |
| `history_list.rs` | History-tab commit expander list (lazy `ensure_history_rows`; windowed `AdwExpanderRow`s; paged worker walk; next page keeps the viewport first index and appends rows); file click restores Tools from maximize to half width; media files load commit blob bytes for the preview |
| `hunk_nav.rs` | Opt-in GitHub hunk staging toggle and floating Prev/Next/Stage nav |
| `library_picker.rs` | Ctrl+O Repositories / Folders overlay widgets; repository row subtitle is `home_dot_path` (`./code/git-manager`); signed-in GitHub catalog button on the Repositories heading (same framed 34px style as Files Versions Close / Open; `win.github-catalog` enabled with the button); worktree GitHub mark on the right of the row (left of status); unpublished ahead or tracking behind turns that mark (and the heading GitHub button) accent and pulses it (3s; not `pushed_at`); row facts paint from `.git-mgr/library.json` then refresh off the UI thread; catalog paints `.git-mgr/github/repos.json` then lists off the UI thread (Ctrl+Shift+O selects the opened GitHub worktree when it is listed; Refresh uses view-refresh-symbolic then a spinner in the header button while the list loads; About is selectable but not the initial focus; catalog Pull conflicts present a resolve dialog then the merge helper; a dirty worktree presents Cannot pull (title-2; Enter continues; catalog continue is Open repository) with an Undo-style Files list; continue label and callback are parameters so the account slide-down can reuse the dialog); About preview (About from `.git-mgr/github/catalog-about.json`, spinner while a missing slug GETs, About wraps to the preview width, preview height capped); arrow keys keep the selected catalog row in view; selecting a cloned row `ls-remote`s off the UI thread (Open becomes Checking for updates with a spinner, then Open or Pull; Pull fetches then merges and toasts Pull complete.); Open closes the dialog / Clone; local rows use object-select-symbolic, cloud rows folder-download-symbolic; accent ring session glow + status icons (no prefix complete-dot) |
| `picker.rs` | Picker CSS, geometry, open/close/size, nav (first worktree is the initial cursor so Enter opens it; GitHub catalog button follows the repository rows); `sync_path_done_dot` toggles the cluster dot and caps path-label width; Open Repository button label is **Open Repository** or the open repository name; tooltip is `home_dot_path` (`./…` from `$HOME`) |
| `picker_size.rs` | Picker geometry unit tests (`#[cfg(test)]`) |
| `preview_host.rs` | Before/After host, Stashed vs Latest Unstash/Keep, stash-only Unstash on the visible Stashed header, hunk-separator gap, line-height (hunk nav is hunk_nav.rs); jailed jpg/png/bmp/svg/pdf media page (`preview_kind` before the binary StatusPage; Fit/Fill/Zoom and PDF pages); Versions Older/Newer/dropdown pack on the left of Before; Commit message, Copy, and framed Close pack on the right; Copy `application-exit-symbolic`, Commit message `help-about-symbolic`; Close/Open 34px; dropdown min-width 0 so the Files tree does not shrink |
| `repo_watch.rs` | FileMonitor live refresh, confirm-commit, and account primary dispatch (`github_sync_plan`: Create-and-push, Pull, Cannot pull Review changes, confirm Push); pull/push run on a worker with a GitHub-tab progress bar; Pull success does not auto-push |
| `tools_host.rs` | Tools overlay; PTY busy poll, Switch session (MRU list, complete-first jump, Ctrl+= hold-to-cycle), single-tab pill, close-tab confirm, task-complete notify/sound; Ctrl+Shift+} opens Tools maximized (toggles half when already covering); file-preview restore to half width; close translates the overlay at rest width |
| `session_bind.rs` | Signal connect after `HistoryReload` is built; Files/GitHub/History tab and GitHub account actions; Tools maximize action |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md). Update `WINDOW_ORACLE` in the same change set if a compiled leaf is added.
