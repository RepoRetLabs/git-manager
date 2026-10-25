---
title: "src/tools/"
description: Catalog of the Tools pane model and task-complete notice text. VTE, the overlay slide, and the PTY busy probe are the Linux host.
version: "1.1.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../SECURITY.md
  - ../app/window/README.md
  - ../host/linux/common/tools/README.md
last_updated: "2026-10-24"
---

# src/tools/

User-opened Tools pane model. The app does not start a PTY until the user opens it. VTE, the overlay slide, and the `/proc` busy probe live on the Linux host.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [window/](../app/window/README.md) · [host tools](../host/linux/common/tools/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods. The pane model and task notice stay here |
| `pane.rs` | Tools overlay model: tabs, maximize, slide, and terminal key capture. No GTK |
| `pane_tests.rs` | Tools pane mode/slide tests (`#[cfg(test)]`) |
| `task_notice.rs` | Task-complete notice text and the path-done dot. No `/proc` and no `ioctl` |
| [process.rs](../host/linux/common/tools/process.rs) | Linux host busy probe: `/proc` and `TIOCGPGRP` |
| [terminal.rs](../host/linux/common/tools/terminal.rs) | VTE `$SHELL` in the worktree; records the shell pid; GNOME Terminal context menu |
| [slide.rs](../host/linux/common/tools/slide.rs) | Shared clip/translate layout + clamped overlay spring (Preview fill-span, chrome, Index overlay) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Notice text stays. VTE, slide, and the busy probe moved to the Linux host (2026-10-24) |
