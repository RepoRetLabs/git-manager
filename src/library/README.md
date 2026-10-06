---
title: "src/library/"
description: Catalog of the projects-folder worktree list, recents, Ctrl+O needs-work status icons, picker keyboard sections, and .git-mgr library row cache. Open when changing library listing; not a sandbox.
version: "1.0.16"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../SECURITY.md
  - ../app/window/README.md
last_updated: "2026-10-06"
---

# src/library/

Projects-folder listing (`stat` of `.git` only) and recents. Path grant, not a sandbox.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [window/](../app/window/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | First-level worktrees under the projects grant; prefix jail on library-origin open; `create_repository_folder` makes one child of that grant for **Create New** (refuses `.`, `..`, `.git`, `.git-mgr`, separators, and an existing path); Ctrl+O skips `{projects}/archives/`; `NeedsWorkHint` icon/color for Ctrl+O (row map, not hidden suffix); picker nav sections Repositories / Folders / Change Repo Folder |
| `archives.rs` | Visible `{projects}/archives/` create and zip list |
| `archive_write.rs` | Pack a repository into `archives/{name}.zip` with `.git-mgr/archive.json`. Close reuses a current zip that verifies. Update rewrites and does not trash. A dirty close stops. Background updates are push-debounced and idle-only when out of date. A busy pack rearms the auto-update instead of dropping it. `write_verified_archive_named` is the same writer with an explicit zip file name |
| `clone_archive.rs` | **Clone & Archive**: hidden temp clone, verified `{name}.zip`, then the temp folder is removed. Hidden when a local slug or remote already matches |
| `delete_copy.rs` | Other copies before Delete: GitHub remote or catalog match, a worktree matched by folder name or by slug or remote, and an archive zip. The last copy requires the repository name. Removal is the system trash |
| `restore.rs` | Jailed atomic extract into the projects folder. Restore is offered when no matching worktree is open. A symlink entry is written as real file bytes. Relink sets the local origin. A name clash does not overwrite |
| `identity_cache.rs` | Platform-cache identity for an archive zip (realpath, mtime, size, version); essentials via `by_name`; size cap before read |
| `cache.rs` | Ctrl+O row snapshot `{workdir}/.git-mgr/library.json` (local status, github.com slug, HEAD time, unpublished ahead, upstream behind, optional GitHub `pushed_at`); `library_github_needs_sync` (ahead or behind, not `pushed_at`); never tokens; never sockets |
| `recents.rs` | Recent repository **paths** in GSettings (not contents or tokens) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
