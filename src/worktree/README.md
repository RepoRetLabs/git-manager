---
title: "src/worktree/"
description: Catalog of the jailed worktree tree, Files editor, gitignore matcher, tracking sync plan, the .gitignore sync review, and the split scroll re-export. Open when changing Save/tree writes; not History Before/After.
version: "1.0.154"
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
last_updated: "2026-10-21"
---

# src/worktree/

Open worktree on disk. Destinations canonicalize inside the worktree and never under `.git`. Files may open `.git-mgr/data/**` only. Continuity: [continuity.md](../../docs/project_build/continuity.md) (editor). `.git-mgr` layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `workdir.rs` | Jailed worktree list, first-chunk head load (`load_file_head`), create, delete, copy, move (`move_path`), and rename. |
| `mgr.rs` | Reserved `.git-mgr` directory name, root path, `is_mgr_rel`, and `allow_files_rel` (Files may open `.git-mgr`, `.git-mgr/data`, and paths under `data/` only; `files_dir_locked` refuses create/rename/delete of those two folders) |
| `data.rs` | Worktree About text, pending About, repository icon, and icon README. |
| `creation.rs` | Creation commit of app-written `.git-mgr/data` files when the README carries the app banner and HEAD tracks nothing under that tree. User files such as the icon and About stay out. |
| `clone_record.rs` | clone.json record; reading, writing, and the record commit are live |
| `clone_record_tests.rs` | `clone_record` unit tests (`#[cfg(test)]`) |
| `clone_refresh.rs` | clone.json refresh around Pull and the chooser's second Pull, live on linked clones: fetch first, fold or one commit, skip when unchanged, no stars, pull-update log |
| `clone_refresh_tests.rs` | `clone_refresh` unit tests (`#[cfg(test)]`) |
| `clone_refresh_pull_route_tests.rs` | Linked-clone Pull routing and auth-isolation tests (`#[cfg(test)]`) |
| `push_guard.rs` | Linked clone: clone.json on HEAD refuses every push to every remote until Detach, and refuses the original source remote after Detach. Commit and Pull stay allowed. Worker and status share one sentence. |
| `push_guard_tests.rs` | `push_guard` unit tests (`#[cfg(test)]`) |
| `pins.rs` | Worklist pin list at `.git-mgr/worklist/pins.json` (pin order, atomic write, missing files stay stored) |
| `undo.rs` | Per-file Undo and Redo stored for the next open of that file. |
| `workdir_tests.rs` | Worktree jail/tree tests (`#[cfg(test)]`) |
| `editor.rs` | Files editor and two-file side-by-side compare (`show_compare_files`). The pair uses the one header, split by file. Each name opens that half's Worklist. A pick replaces only that pane. A two-file open arms the spring before syntax highlighting and before either Markdown preview is built. Empty: `set_empty_copy`, `tree_empty_copy`. `show_work_page` shows work. Enter opens the highlight. Scrolls with Tools open. `set_tools_wide` keeps Markdown Split, Undo/Redo, Versions, and scroll-sync live beside a wide Tools column. On that wide window, two open files and Tools are each one third of the file area. Worklist bar and list share the overlay. |
| `policy.rs` | GTK-free rules for Files dirty state, auto-save, Undo, and the path menu. |
| `ignore.rs` | Re-exports the matcher and the excludes handle so callers keep `crate::worktree::ignore`. No function body |
| `ignore_rules.rs` | Git ignore pattern match and the Files dimming snapshot. `deciding_rule` names the pattern. A `.gitignore` drops that directory. The global file, `info/exclude`, or git config drops every shared rule. The index reloads tracked paths. Tracked files, tracked folders, and `.git-mgr` stay undimmed |
| `ignore_rules_tests.rs` | Pattern table, wildmatch, `git check-ignore`, and dimming snapshot tests (`#[cfg(test)]`) |
| `excludes.rs` | Read-only handle for the user's excludes file, the folder watch, and the worker `git config` lookup. Callers read bytes. The path stays in this file |
| `excludes_tests.rs` | Excludes lookup, watch, and route tests (`#[cfg(test)]`) |
| `tracking_sync.rs` | Diff of the index against those rules. Tracked files a rule covers, and untracked files no rule covers. No index write. `.git-mgr` and gitlinks are never candidates. A symlink is one file and is not followed. A cancel flag drops the partial plan. |
| `tracking_review.rs` | Review of that plan. Stop tracking starts checked. Start tracking starts unchecked. Lists show 500 rows. Apply's starting focus goes through `focus_dialog_start` |
| `gitignore_sync.rs` | **Sync tracking** on a `.gitignore` preview. The compare runs on a worker and a second click stops it. The button is off while that repository is busy. The review lists both sets. Apply and undo write the index on a worker. A toast names the counts, and Undo puts the index back. Undo writes nothing if the index lock is held, the index changed, or the undo is for a different repository. |
| `md_split.rs` | Viewer, Split, and Editor layout for the Files markdown page. |
| `md_preview.rs` | Markdown Preview widgets. A remote image is a placeholder and is not loaded. A local image uses the shared byte cap. A raster paints only when its header fits. A task checkbox click writes that marker in the source |
| `md_print.rs` | System print dialog for the open Markdown file. The page uses the light preview colors. The on-screen preview is not restyled |
| `md_link_review.rs` | Markdown link review shared by Preview and the editor. Copy stays in the app. Open is explicit. An executable opens in the editor and is not run. A script, file, or network link is copy-only |
| `md_link_tests.rs` | Markdown link click tests: nothing launches until Open, script and file links are copy-only, and an in-repo link still opens here (`#[cfg(test)]`) |
| `scroll_sync.rs` | Re-export of the heading-span scroll formula in `src/markdown/scroll.rs`. No function body |
| `scroll_gate.rs` | GTK-free 16ms Editor scroll coalesce |
| `editor_scroll.rs` | SourceView heading Y and ALIGN apply |
| `preview_scroll.rs` | Preview widget heading Y cache and ALIGN apply |
| `md_helper.rs` | Editor header helper centered in the free space after the path and the controls that stay, including Undo and Redo. In Viewer + Editor that space is the Editor column, not the Preview plus Editor width. Italic, bold, lists, a 5 by 5 table grid, and picture. Link opens Insert Blank or a caret helper. Blank is `[link](path)`. A heading fills both fields. A file fills only the address. Buttons that do not fit, including gray ones, move under the vertical ellipsis. Opening the Markdown Map recenters the group in the Editor column that remains. One group follows the focused editor |
| `md_index.rs` | Heading Index list (panel or temporary overlay; follow, click lock/flash). A left click still jumps. A right-click inserts an in-file link |
| `editor_tests.rs` | Editor policy and oracle tests (`#[cfg(test)]`) |

`tracking_review.rs`: Select all skips secrets, keys, certificates, files over 10 MB, build paths, and LFS adds. A personal rule starts unchecked. Lists count the rows past 500.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
