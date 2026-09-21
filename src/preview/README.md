---
title: "src/preview/"
description: Catalog of Before/After GtkSourceView, GTK-free media kind/jail/caps, markdown IR (heading source lines), and collapsed-row gutters. Open when changing preview paint; not WebKit.
version: "1.0.3"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-09-20"
---

# src/preview/

History Before/After and markdown IR. GtkSourceView / GTK widgets — **not WebKit**. Continuity: [continuity.md](../../docs/project_build/continuity.md).

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `preview_view.rs` | Before/After view with hunk-separator paint |
| `line_gutter.rs` | Line numbers that skip zero-height collapsed rows |
| `markdown.rs` | pulldown-cmark IR (tables, strikethrough, heading `line`); GTK-free parse; image resolve jails in-tree `..` and worktree-root `/` |
| `markdown_tests.rs` | Markdown parse/oracle tests (`#[cfg(test)]`) |
| `media.rs` | GTK-free `preview_kind`, jail, caps, SVG external-href deny (no paint) |
| `media_tests.rs` | Media kind/jail/caps/SVG policy tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
