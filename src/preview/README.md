---
title: "src/preview/"
description: Catalog of Before/After GtkSourceView, GTK-free media kind/jail/caps, Raster/Svg/Pdf paint, markdown IR, and collapsed-row gutters. S1 declared image/resvg/hayro; paint still pixbuf/poppler. Open when changing preview paint; not WebKit.
version: "1.0.5"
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

History Before/After, markdown IR, and jailed image/PDF paint. GtkSourceView / GTK widgets / cairo — **not WebKit**. Continuity: [continuity.md](../../docs/project_build/continuity.md). S1 declared `image` 0.25, `resvg` 0.48, and `hayro` 0.7 (`rust-version` 1.92); paint still uses pixbuf and poppler-glib until later phases.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `preview_view.rs` | Before/After view with hunk-separator paint |
| `line_gutter.rs` | Line numbers that skip zero-height collapsed rows |
| `markdown.rs` | pulldown-cmark IR (tables, strikethrough, heading `line`); GTK-free parse; image resolve jails in-tree `..` and worktree-root `/` |
| `markdown_tests.rs` | Markdown parse/oracle tests (`#[cfg(test)]`) |
| `media.rs` | GTK-free `preview_kind`, jail, caps, SVG external-href deny, SVG/PDF size helpers |
| `media_tests.rs` | Media kind/jail/caps/SVG policy and T13–T16 oracles (`#[cfg(test)]`) |
| `paint.rs` | Raster/Svg/Pdf texture from capped bytes (`Texture::from_bytes` / pixbuf; not `Picture::for_filename`) |
| `paint_tests.rs` | Paint helper oracles (`#[cfg(test)]`) |
| `pdf.rs` | First-page PDF cairo via distro poppler-glib (no JS) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
