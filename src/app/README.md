---
title: "src/app/"
description: Catalog of the GTK application shell (identity, chrome, settings, theme, window/). Open when adding a shell module; not the Git or GitHub protocol.
version: "1.0.15"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ./window/README.md
  - ../../docs/project_build/continuity.md
last_updated: "2026-10-06"
---

# src/app/

GTK 4 + libadwaita application shell. Window noun leaves: [window/](./window/README.md).

**Related:** [files.md](../../kit/rules/files.md) · [window/](./window/README.md) · [continuity.md](../../docs/project_build/continuity.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods; not spawn |
| [help/](./help/README.md) | **Icon info** template (`include_str!`); written to `.git-mgr/data/README.md`, not copied as-is |
| `identity.rs` | Lockstep `APP_ID` / `APP_ICON_SYMBOLIC` / `APP_ICON_BUSY_SYMBOLIC` / `APP_NAME` / `BINARY` |
| `about.rs` | `AdwAboutDialog` (no markdown credits) |
| `chrome.rs` | Header tooltips, menu accels, shortcuts overlay (Files/GitHub/History tabs, Filter files Ctrl+Shift+F, Repository Management, Pull / Push Ctrl+Shift+P, **Create New** Ctrl+Shift+N while Open Repository is open, Tools maximize, Worklist copy path) |
| `settings.rs` | GSettings keys + uninstalled schema compile |
| `preferences.rs` | `AdwPreferencesDialog` (display / wrap / **Stop automatic archive updates**) |
| `theme.rs` | `style-variant` and hamburger theme selector |
| [window/](./window/README.md) | Spawn/present and Files \| GitHub \| History chrome |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
