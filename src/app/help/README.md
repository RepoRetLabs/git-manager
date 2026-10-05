---
title: "src/app/help/"
description: Icon info template compiled into the app. Icon info fills it and writes .git-mgr/data/README.md; the source file is not copied as-is.
version: "1.0.3"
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

Help text compiled into the binary with `include_str!`. **Icon info** fills `repository_icon.md` and writes `{workdir}/.git-mgr/data/README.md`. The source file is not copied as-is.

**Related:** [files.md](../../../kit/rules/files.md) · [src/app/](../README.md) · [git-mgr-dir.md](../../../docs/project_build/git-mgr-dir.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `repository_icon_help_body` strips the YAML header and returns the **Icon info** template |
| `repository_icon.md` | Template for `{workdir}/.git-mgr/data/README.md` (`{{name}}`, `{{workdir}}`, `{{icon_path}}`, `{{slug}}`), including **Change icon**, **Icon info**, and the fenced AI prompt |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md).
