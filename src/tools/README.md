---
title: "src/tools/"
description: Catalog of the Tools overlay (AdwOverlaySplitView, VTE tabs, slide inset). Open when changing the pane; not Git network.
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../SECURITY.md
  - ../app/window/README.md
last_updated: "2026-09-11"
---

# src/tools/

User-opened Tools pane. The app does not start a PTY until the user opens it.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `pane.rs` | Overlay vs dock, tab model, spawn helpers (VTE is `terminal.rs`) |
| `pane_tests.rs` | Tools pane mode/slide tests (`#[cfg(test)]`) |
| `terminal.rs` | VTE `$SHELL` in the worktree |
| `slide.rs` | Inset remaining content / translate Before\|After with the overlay |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
