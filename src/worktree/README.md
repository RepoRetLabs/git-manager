---
title: "src/worktree/"
description: Catalog of the jailed worktree tree and single-pane Files editor. Open when changing Save/tree writes; not History Before/After.
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-09-11"
---

# src/worktree/

Open worktree on disk. Destinations canonicalize inside the worktree and never under `.git`. Continuity: [continuity.md](../../docs/project_build/continuity.md) (editor).

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `workdir.rs` | List/create/delete/copy/rename jail (no hooks) |
| `workdir_tests.rs` | Worktree jail/tree tests (`#[cfg(test)]`) |
| `editor.rs` | Files-tab single pane, jailed Save/Discard, markdown Preview widgets |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
