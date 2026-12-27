---
title: "src/worktree/"
description: Catalog of the jailed worktree tree, gitignore matcher, tracking review lists, and GTK-free editor policy. The Files editor lives under the Linux host.
version: "1.0.164"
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
last_updated: "2026-12-26"
---

# src/worktree/

Open worktree on disk. Destinations canonicalize inside the worktree and never under `.git`. Files may open `.git-mgr/data/**` only. Continuity: [continuity.md](../../docs/project_build/continuity.md) (editor). `.git-mgr` layout: [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md).

**Related:** [files.md](../../kit/rules/files.md) · [continuity.md](../../docs/project_build/continuity.md) · [git-mgr-dir.md](../../docs/project_build/git-mgr-dir.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `workdir.rs` | Jailed worktree list, first-chunk head load (`load_file_head`), create, delete, copy, move (`move_path`), and rename. A repository tally counts size, text, and listed files. Copy can write that as Markdown. |
| `mgr.rs` | Reserved `.git-mgr` directory name, root path, `is_mgr_rel`, and `allow_files_rel` (Files may open `.git-mgr`, `.git-mgr/data`, and paths under `data/` only; `files_dir_locked` refuses create/rename/delete of those two folders) |
| `data.rs` | Worktree About text, pending About, repository icon, and icon README. |
| `creation.rs` | Creation commit of app-written `.git-mgr/data` files when the README carries the app banner and HEAD tracks nothing under that tree. User files such as the icon and About stay out. |
| `clone_record.rs` | clone.json record; reading, writing, and removing the private record when a list row can push. A pinned snapshot stores that commit, its subject, and its time. Raising depth writes the new number and leaves the pin. A lower depth records the limit after History writes the shallow file. Choosing a snapshot date writes that commit and the pin and leaves the depth. Remotes stay |
| `clone_record_tests.rs` | `clone_record` unit tests (`#[cfg(test)]`) |
| `clone_refresh.rs` | clone.json refresh around Pull and the chooser's second Pull, live on linked clones: fetch first, fold or one commit, skip when unchanged, no stars, pull-update log |
| `clone_refresh_tests.rs` | `clone_refresh` unit tests (`#[cfg(test)]`) |
| `clone_refresh_pull_route_tests.rs` | Linked-clone Pull routing and auth-isolation tests (`#[cfg(test)]`) |
| `push_guard.rs` | Linked clone: clone.json on HEAD refuses every push to every remote until Detach, and refuses the original source remote after Detach. Commit and Pull stay allowed. Worker and status share one sentence. |
| `push_guard_tests.rs` | `push_guard` unit tests (`#[cfg(test)]`) |
| `pins.rs` | Worklist pin list at `.git-mgr/worklist/pins.json` (pin order, atomic write, missing files stay stored). Real module, not an editor `#[path]` child |
| `undo.rs` | Per-file Undo and Redo stored for the next open of that file. |
| `workdir_tests.rs` | Worktree jail/tree tests (`#[cfg(test)]`) |
| `policy.rs` | GTK-free rules for Files dirty state, auto-save, Undo, and the path menu. Real module. The Files editor calls it from `src/host/linux/common/worktree/editor.rs` |
| `ignore.rs` | Re-exports the matcher and the excludes handle so callers keep `crate::worktree::ignore`. No function body |
| `ignore_rules.rs` | Git ignore pattern match and the Files dimming snapshot. `deciding_rule` names the pattern. A `.gitignore` drops that directory. The global file, `info/exclude`, or git config drops every shared rule. The index reloads tracked paths. Tracked files, tracked folders, and `.git-mgr` stay undimmed |
| `ignore_rules_tests.rs` | Pattern table, wildmatch, `git check-ignore`, and dimming snapshot tests (`#[cfg(test)]`) |
| `excludes.rs` | Read-only handle for the user's excludes file, path resolve, read rules, and the worker `git config` lookup. Callers read bytes. The path stays in this file. The folder watch is `src/host/linux/common/worktree/excludes_watch.rs` |
| `excludes_tests.rs` | Excludes lookup and route tests (`#[cfg(test)]`). The three watch tests live with the host half |
| `tracking_sync.rs` | Diff of the index against those rules. Tracked files a rule covers, and untracked files no rule covers. No index write. `.git-mgr` and gitlinks are never candidates. A symlink is one file and is not followed. A cancel flag drops the partial plan. |
| `review_model.rs` | Review lists for that plan. Stop tracking starts checked. Start tracking starts unchecked. Select all skips secrets, keys, certificates, files over 10 MB, build paths, and LFS adds. Lists keep 500 rows. The Adwaita dialog is `src/host/linux/common/worktree/tracking_review.rs` |
| `scroll_sync.rs` | Re-export of the heading-span scroll formula in `src/markdown/scroll.rs`. No function body |
| `scroll_gate.rs` | GTK-free 16ms Editor scroll coalesce |

The Files editor, scroll apply, **Sync tracking**, the excludes folder watch, and the review dialog live under [src/host/linux/common/worktree/](../host/linux/common/worktree/README.md).

`review_model.rs`: Select all skips secrets, keys, certificates, files over 10 MB, build paths, and LFS adds. A personal rule starts unchecked. Lists count the rows past 500.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
