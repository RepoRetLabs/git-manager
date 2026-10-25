---
title: "src/host/linux/common/tools/"
description: "Linux host Tools. VTE, the overlay slide, and the PTY busy probe. Notice text and the pane model stay in src/tools/."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../tools/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/tools/

Linux host Tools. The pane model and the task-complete notice stay in [src/tools/](../../../../tools/README.md). This directory does not add ConPTY or WinUI.

**Related:** [common/](../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/tools/](../../../../tools/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares the busy probe, the overlay slide, and VTE |
| `process.rs` | `/proc` and `TIOCGPGRP` busy probe. Grok turn via `systemd-inhibit`; else timer, CPU, and I/O |
| `slide.rs` | Shared clip/translate layout and clamped overlay spring. Moved whole |
| `terminal.rs` | VTE `$SHELL` in the worktree. Moved whole |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun. Do not split these files on length.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | VTE, slide, and the busy probe moved from `src/tools/` (2026-10-24) |
