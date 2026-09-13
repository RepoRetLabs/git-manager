---
title: "src/app/window/"
description: Catalog of window noun leaves (spawn in mod.rs; picker, sidebar, composer, files, GitHub chrome, tools). Open when splitting a leaf; not git2 or OAuth.
version: "1.0.16"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../kit/rules/files.md
  - ../../../docs/project_build/continuity.md
  - ../README.md
last_updated: "2026-09-12"
---

# src/app/window/

Editor window. `mod.rs` is spawn/present only (≲ 800). Continuity: [continuity.md](../../../docs/project_build/continuity.md).

**Related:** [files.md](../../../kit/rules/files.md) · [src/app/](../README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | `present` / `spawn_window`; `WINDOW_ORACLE` concat for tests |
| `session.rs` | `HistoryReload` and pane structs |
| `actions.rs` | Open, toast, fullscreen actions |
| `composer.rs` | GitHub-tab commit message + Ctrl+Enter confirm |
| `sidebar.rs` | Files \| GitHub \| History tab row and stack |
| `files_tree.rs` | Files-tab tree GTK (open, keys, drop; visiting/open folder icons); per-repo view snapshot |
| `files_changes.rs` | GitHub-tab unstaged/staged/conflicts lists (not picker geometry) |
| `github_home.rs` | GitHub-tab home, PR/issue paint, refresh |
| `github_auth.rs` | Sign in / Sign out chrome on the window |
| `history_list.rs` | History-tab commit expander list (lazy `ensure_history_rows`) |
| `library_picker.rs` | Ctrl+O Repositories / GitHub / Folders overlay widgets; accent ring session + left complete-dot + status icons |
| `picker.rs` | Picker CSS, geometry, open/close/size, nav |
| `picker_size.rs` | Picker geometry unit tests (`#[cfg(test)]`) |
| `preview_host.rs` | Before/After host, hunk gap, line-height |
| `repo_watch.rs` | FileMonitor live refresh and confirm-commit |
| `tools_host.rs` | Tools overlay; PTY busy poll, Switch session (MRU list, complete-first jump, Ctrl+= hold-to-cycle), single-tab pill, close-tab confirm, task-complete notify/sound |
| `session_bind.rs` | Signal connect after `HistoryReload` is built |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md). Update `WINDOW_ORACLE` in the same change set if a compiled leaf is added.
