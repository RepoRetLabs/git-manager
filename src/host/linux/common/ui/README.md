---
title: "src/host/linux/common/ui/"
description: "Linux host Files tree. Moved whole from the window shell. Ignore rules stay in IgnoreSet."
version: "1.0.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../app/window/README.md
last_updated: "2026-12-26"
---

# src/host/linux/common/ui/

Linux host UI leaves that are one job. The Files tree calls `IgnoreSet` and does not reimplement ignore.

**Related:** [common/](../README.md) · [files.md](../../../../../kit/rules/files.md) · [window/](../../../../app/window/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares the Files tree |
| `files_tree.rs` | Files tree, background filter walk, in-tree move/copy/cancel drag, first-chunk and background file load, and two-file side-by-side compare. Dims ignored paths; tracked folders and `.git-mgr` stay normal. `tree_empty_copy` is the empty page. `hold_dirty_files_tab` and `clear_version_chrome` switch tabs. Closing the repository hides the History depth dropdown. Moved whole. `dlstream_tests.rs` stays a `#[path]` child under `src/app/window/` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun. Do not split `files_tree.rs` on length.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Closing a repository hides the History depth dropdown (2026-12-26) |
| 1.0.1 | Closing a repository hides Load earlier commits (2026-12-26) |
| 1.0.0 | Files tree moved whole from `src/app/window/files_tree.rs` (2026-10-24) |
