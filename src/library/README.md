---
title: "src/library/"
description: Catalog of the projects-folder worktree list, recent-path labels, picker sort and path identity, Ctrl+O needs-work status icons, and .git-mgr library row cache. Open when changing library listing; not a sandbox.
version: "1.0.29"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../SECURITY.md
  - ../app/window/README.md
last_updated: "2026-10-24"
---

# src/library/

Projects-folder listing (`stat` of `.git` only) and recent-path labels. Path grant, not a sandbox. GSettings load, desktop trash, and the identity cache directory are the Linux host.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [window/](../app/window/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Projects-folder worktree list, Create New, and the Ctrl+O status icons. |
| `archives.rs` | Visible `{projects}/archives/` create and zip list |
| `archive_pref.rs` | Per-repository Update archive automatically in `.git-mgr/archive-auto.json`. Absent means follow Preferences. Not packed |
| `archive_write.rs` | Pack a repository into the projects archives folder and keep a current zip. Desktop trash is the Linux host |
| `clone_archive.rs` | **Clone & Archive**: hidden temp clone, verified `{name}.zip`, then the temp folder is removed. It enqueues behind other clones |
| `clone_batch.rs` | Serial FIFO clone rows: add, next, done, cancel, retry, and sweep. Failed rows stay for Retry. Panel, catalog, and archive share it |
| `clone_batch_tests.rs` | `clone_batch` unit tests (`#[cfg(test)]`) |
| `clone_queue.rs` | Shared clone progress: line 1, remaining time, line 2 as N of T and pending, Cancel all. Start refuses while a clone runs (G2). Between items N counts finished clones only (G3) |
| `clone_url.rs` | Public GitHub URL parsing, normalization, and destination folder collision suffix (`-2`, `-3`, …) |
| `delete_copy.rs` | Other copies before Delete: GitHub remote or catalog match, a worktree matched by folder name or by slug or remote, and an archive zip. Worktree delete facts (a current archive counts, uncommitted changes or unpushed commits need the name). The last copy requires the repository name. Removal is the system trash |
| `restore.rs` | Jailed atomic extract into the projects folder. Restore is offered when no matching worktree is open. A symlink entry is written as real file bytes. Relink sets the local origin. A name clash does not overwrite |
| `identity_cache.rs` | Identity for an archive zip (realpath, mtime, size, version); essentials via `by_name`; size cap before read. The caller passes the cache directory |
| `name_search.rs` | Case-insensitive repository name ranking. Every word must match. Contiguous matches rank first, including a term that starts on a repeated letter |
| `picker_facts.rs` | Repository list sort, same-path identity, and whether publish-for-open applies. No widgets |
| `cache.rs` | Ctrl+O row snapshot under the worktree. Tokens and sockets stay out. |
| `recents.rs` | Recent-path merge, basename, and display label. Not contents or tokens. GSettings load and remember are the Linux host |

`finish_clone_archive` checks cancel again before the zip is published. A cancel during packing discards the staged zip and writes nothing (G1).

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.0.29 | Picker sort, path identity, and publish-for-open facts (2026-10-24) |
| 1.0.28 | GSettings recents, desktop trash, and the identity cache directory are Linux host leaves (2026-10-24) |
