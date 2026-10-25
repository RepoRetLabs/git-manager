---
title: "src/host/linux/common/worktree/"
description: "Linux host Files editor, excludes folder watch, and the tracking review dialog. Widget-free rules stay in src/worktree/."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../worktree/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/worktree/

Linux host half of the open worktree UI. Jail, ignore rules, pin files, and the review lists stay in [src/worktree/](../../../../worktree/README.md).

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/worktree/](../../../../worktree/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares the editor, scroll apply, excludes watch, sync button, and review dialog |
| `editor.rs` | Files editor and two-file compare. Moved whole. `stream_load.rs` and `editor_tests.rs` are its modules |
| `stream_load.rs` | Streaming file load. Child of `editor` so it can see private editor state |
| `editor_tests.rs` | Editor oracles (`#[cfg(test)]`). Child of `editor` |
| `editor_scroll.rs` | SourceView heading Y and ALIGN apply |
| `preview_scroll.rs` | Preview widget heading Y cache and ALIGN apply |
| `gitignore_sync.rs` | **Sync tracking** on a `.gitignore` preview. Compare, apply, and undo run on a worker |
| `excludes_watch.rs` | `gio::FileMonitor` for the global excludes folders. Rules stay in `src/worktree/excludes.rs` |
| `tracking_review.rs` | Adwaita review dialog and check rows. The lists are `src/worktree/review_model.rs` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Files editor moved whole. Excludes watch and the review dialog split out of `src/worktree/` (2026-10-24) |
