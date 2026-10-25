---
title: "src/host/linux/common/"
description: "Shared Linux host code. Markdown GTK views, GitHub adapters, preview launch, the Files tree, library settings and trash, the job runner, Tools, and spell tags. Not a Debian payload."
version: "1.5.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../README.md
  - ../../../../kit/rules/files.md
  - ./github/README.md
  - ./preview/README.md
  - ./worktree/README.md
  - ./library/README.md
  - ./ui/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/

Shared Linux host code. Markdown GTK views, GitHub adapters, preview launch, the Files tree, the Files editor, library settings and trash, the job runner, Tools, and spell tags live here. Debian packaging stays outside this tree.

**Related:** [src/README.md](../../../README.md) · [files.md](../../../../kit/rules/files.md) · [github/](./github/README.md) · [preview/](./preview/README.md) · [worktree/](./worktree/README.md) · [library/](./library/README.md) · [ui/](./ui/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Common face. Declares Markdown, GitHub, preview, spell, Tools, the Files tree, worktree, library, and jobs |
| [markdown/](./markdown/README.md) | Markdown GTK views moved whole from `src/markdown/` |
| [github/](./github/README.md) | libsecret, libsoup, and GSettings adapters for GitHub |
| [preview/](./preview/README.md) | URI launcher, texture upload, and the SVG preview widget |
| [ui/](./ui/README.md) | Files tree. Moved whole from `src/app/window/files_tree.rs` |
| [worktree/](./worktree/README.md) | Files editor, excludes watch, and the tracking review dialog |
| [library/](./library/README.md) | GSettings recent paths, desktop trash, and the archive identity cache directory |
| [jobs/](./jobs/README.md) | Keyed job runner. Results return on the GTK main thread. Moved whole |
| [spell/](./spell/README.md) | Enchant and text-view spell tags. The checker stays in `src/spell/` |
| [tools/](./tools/README.md) | VTE, the overlay slide, and the PTY busy probe. Notice text stays in `src/tools/` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../kit/rules/files.md). A new area is a noun directory with its own index.

## Document history

| Version | Notes |
|---------|--------|
| 1.5.0 | Tools VTE, slide, and busy probe, plus Enchant and spell tags (2026-10-24) |
| 1.4.1 | Files tree moved whole under `ui/` (2026-10-24) |
| 1.4.0 | Library settings, trash, cache directory, and the job runner (2026-10-24) |
| 1.3.0 | Files editor, excludes watch, and tracking review dialog (2026-10-24) |
| 1.2.0 | Preview launcher, texture upload, and SVG widget (2026-10-24) |
| 1.1.0 | GitHub libsecret, libsoup, and GSettings adapters (2026-10-24) |
| 1.0.0 | Shared Linux host area for Markdown GTK views (2026-10-24) |
