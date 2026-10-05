---
title: "src/app/help/"
description: Embedded in-app help pages. Open when adding a help topic; these files are not written into a worktree.
version: "1.0.2"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../kit/rules/files.md
  - ../README.md
  - ../../../docs/project_build/git-mgr-dir.md
last_updated: "2026-10-05"
---

# src/app/help/

Help text compiled into the binary with `include_str!`. The Files preview paints the body. Nothing here is written under `.git-mgr/` or the worktree.

**Related:** [files.md](../../../kit/rules/files.md) · [src/app/](../README.md) · [git-mgr-dir.md](../../../docs/project_build/git-mgr-dir.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `repository_icon_help_body` strips the YAML header and returns the embedded how-to |
| `repository_icon.md` | **Change icon** how-to for `{workdir}/.git-mgr/data/icon.svg`, including the logo / **⋯** menu, Files `data/` access, and the fenced AI prompt |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md).
