---
title: "Icon transformation update"
description: "Map of markdown research glyphs already copied into data/icons/Adwaita, and the source that still loads them by GTK theme name."
version: "0.2.0"
status: archived
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../README.md
  - ../../../../data/icons/Adwaita/README.md
  - ../markdown-enhancement/docs/plan/p5-print.md
last_updated: "2026-10-24"
---

# Icon transformation update

Archived. The icons ship from `data/icons/Adwaita/`.

Decisions applied. Edit SVGs only under `data/icons/Adwaita/`. The app bundles that tree. Meson installs the same files into `share/icons/hicolor/` for the desktop. The Link Helper grip is `list-drag-handle-symbolic`.

**Related:** [research index](../../README.md) · [p5 print](../markdown-enhancement/docs/plan/p5-print.md) · [Adwaita catalog](../../../../data/icons/Adwaita/README.md)

The research asset tree and the in-repo hicolor tree were byte-for-byte copies of `data/icons/Adwaita/` and have been removed.

## P5 print

p5 is done (`b1cf0a04`). The job is `src/markdown/printer.rs` and `src/markdown/print.rs`. The chord is `win.print-markdown`.

| Glyph | Adwaita copy | hicolor install | Source today |
|-------|--------------|-----------------|--------------|
| `document-print-symbolic` | `data/icons/Adwaita/document/document-print-symbolic.svg` | `hicolor/scalable/actions/` symlink | Primary-menu Print icon in `src/app/window/mod.rs`. Action in `src/app/window/session_bind.rs`. Accel in `src/main.rs` and `src/app/window/sidebar.rs`. Job entry `EditorPane::print_markdown` in `src/worktree/editor.rs`. The helper still does not use this name |

## Icons the source already names

These names are the research set **and** a `from_icon_name` / `icon_name` call. The Adwaita file is a copy. The running glyph is still the theme lookup.

| Theme name | Adwaita | hicolor | Call sites | Note |
|------------|---------|---------|------------|------|
| `format-text-italic-symbolic` | `text/` | none | `src/markdown/helper.rs` | Helper Italic. Also listed in `src/markdown/insert_tests.rs` |
| `format-text-bold-symbolic` | `text/` | none | `src/markdown/helper.rs` | Helper Bold. Same test |
| `format-text-inlinecode-symbolic` | `object/` | `hicolor/scalable/actions/` symlink | `src/markdown/helper.rs` | Helper Inline code |
| `format-text-codeblock-symbolic` | `object/` | `hicolor/scalable/actions/` symlink | `src/markdown/helper.rs` | Helper Code block submenu |
| `view-list-bullet-round-symbolic` | `list/` | `hicolor/scalable/actions/` symlink | `src/markdown/helper.rs` | Helper Bullet |
| `view-list-ordered-symbolic` | `list/` | `hicolor/scalable/actions/` symlink | `src/markdown/helper.rs` | Helper numbered list |
| `view-list-checklist-symbolic` | `list/` | `hicolor/scalable/actions/` symlink | `src/markdown/helper.rs` | Helper Task |
| `view-list-symbolic` | `list/` | `hicolor/scalable/actions/` symlink | `src/worktree/editor.rs` `header_index_toggle` | Header Index (Ctrl+M) |
| `view-grid-symbolic` | `object/` | none | `src/markdown/helper.rs` | Helper Table |
| `insert-image-symbolic` | `image/` | none | `src/markdown/helper.rs` | Helper Picture parent |
| `insert-link-symbolic` | `link/` | none | `src/markdown/helper.rs` and `src/app/window/library_picker.rs` | Helper Link parent, and the library **Restore Link** row |
| `sidebar-show-symbolic` | `sidebar/` | `hicolor/scalable/actions/` symlink | `src/app/window/mod.rs` | History sidebar (left panel) |
| `list-drag-handle-symbolic` | `chrome/` | `hicolor/scalable/actions/` symlink | `src/markdown/link_panel.rs` `link_handle` | Link Helper grip. Drag behavior is unchanged |
| `dialog-warning-symbolic` | `alert/` | `hicolor/scalable/status/dialog-warning-symbolic.svg` | `src/worktree/tracking_review.rs`, `src/preview/link_review.rs`, `src/app/window/files_changes.rs`, `src/app/window/archive_center.rs` | Caution marks outside the markdown helper. Preview `[!WARNING]` is the CSS class `repo-md-alert-warning` in `src/markdown/preview.rs`, not this file |

`src/markdown/insert_tests.rs` also asserts the helper source does not contain `document-print-symbolic`, `sidebar-show-symbolic`, `format-indent-more-symbolic`, or `format-indent-less-symbolic`.

## Research glyphs with no call site

Copied into Adwaita. No `from_icon_name` in `src/`.

| Glyph | Adwaita | Research role |
|-------|---------|---------------|
| `view-list-group-symbolic` | `list/` | List parent. Not a helper button |
| `view-list-bullet-symbolic` | `list/` | Spare square markers. Helper Bullet no longer uses this name |
| `checkbox-symbolic` | `list/` | Spare |
| `view-list-theme-symbolic` | `list/` | Follow-on |
| `format-indent-more-symbolic` | `list/` | Tab nest. No button |
| `format-indent-less-symbolic` | `list/` | Enter demote. No button |
| `insert-text-symbolic` | `text/` | Text parent. Not a helper button |
| `format-text-group-symbolic` | `text/` | Follow-on |
| `format-text-strikethrough-symbolic` | `text/` | Preview paints `~~` with Pango, not this file |
| `format-text-underline-symbolic` | `text/` | No command |
| `format-text-normal-symbolic` | `text/` | No command |
| `insert-object-symbolic` | `object/` | Object parent. Not a helper button |
| `view-horizontal-line-symbolic` | `object/` | Thematic break. Preview paints `---`, not this file |
| `lang-function-symbolic` | `object/` | Code picture. Not loaded |
| `utilities-terminal-symbolic` | `object/` | Spare. Tools terminal does not use this name |
| `info-outline-symbolic` | `alert/` | `[!NOTE]`. Preview uses `repo-md-alert-note` |
| `dialog-information-symbolic` | `alert/` | `[!TIP]`. Preview uses `repo-md-alert-tip`. `src/tools/pane_tests.rs` asserts Versions does not contain this name |
| `emoji-people-symbolic` | `emoji/` | No command |
| `tools-check-spelling-symbolic` | `spell/` | No command. `src/spell/` has no icon |

## Decisions

| Topic | Choice |
|-------|--------|
| Source | `data/icons/Adwaita/` is the Linux icon source. `hicolor/` symlinks keep GTK lookup and Meson install. A Windows or Mac set can sit beside this tree later |
| Print | Primary-menu Print uses `document-print-symbolic` |
| Left panel | `sidebar-show-symbolic` stays the History sidebar |
| Index | `view-list-symbolic` stays the header Index button |
| Helper faces | Bullet is `view-list-bullet-round-symbolic`. Task is `view-list-checklist-symbolic` |
| Shared glyphs | `insert-link-symbolic` stays one file for the helper and Restore Link. `dialog-warning-symbolic` stays one file for caution marks |
| Grab handle | `list-drag-handle-symbolic` is the Link Helper grip. Drag behavior is unchanged |
