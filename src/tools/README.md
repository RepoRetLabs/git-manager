---
title: "src/tools/"
description: Catalog of the Tools overlay (AdwOverlaySplitView, VTE tabs, PTY busy probe, path-done-dot hug helpers, shared slide layout). Open when changing the pane; not Git network.
version: "1.0.18"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../SECURITY.md
  - ../app/window/README.md
last_updated: "2026-10-03"
---

# src/tools/

User-opened Tools pane. The app does not start a PTY until the user opens it.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md) · [window/](../app/window/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `pane.rs` | Overlay vs dock, tab model, close-tab confirm gate, maximize shortcut (`Ctrl+Shift+}` opens covering), file-preview half-width restore, Tools slide rest stops, close translates at rest width, wrap stays on while the column moves (`tools_slide_holds_editor_wrap`), terminal key capture (`tools_terminal_key` yields every key, including Esc; Ctrl+] stays on `win.toggle-tools`; a click outside the terminal leaves that working space), spawn helpers (VTE is `terminal.rs`) |
| `pane_tests.rs` | Tools pane mode/slide tests (`#[cfg(test)]`) |
| `process.rs` | Busy check: Grok turn via `systemd-inhibit`; else timer/CPU/I/O; task-complete notify gate; path-done-dot hug helpers (`path_done_dot_hugs_path_text`, End after the path text, Center valign, `path_label_max_width_px`) |
| `terminal.rs` | VTE `$SHELL` in the worktree; records the shell pid; GNOME Terminal context menu |
| `slide.rs` | Shared clip/translate layout + clamped overlay spring (Preview fill-span, chrome, Index overlay) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
