---
title: "src/preview/"
description: Catalog of Before/After GtkSourceView, GTK-free media kind/jail/caps, Raster/Svg/Pdf paint, Fit/Fill/Zoom layout, markdown IR, and collapsed-row gutters. Raster uses image crate MemoryTexture; SVG uses resvg; PDF uses hayro. Open when changing preview paint; not WebKit.
version: "1.0.23"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-10-05"
---

# src/preview/

History Before/After, markdown IR, and jailed image/PDF paint. GtkSourceView / GTK widgets / crate rasters — **not WebKit**. Continuity: [continuity.md](../../docs/project_build/continuity.md). Raster jpg/jpeg/png/bmp decodes with `image` 0.25 into `gdk::MemoryTexture` (`R8g8b8a8`). SVG rasterizes with `resvg` / `usvg` / `tiny-skia` into the same `R8g8b8a8` texture (`svg_external_denied` first; no `resources_dir`). PDF pages rasterize one at a time with `hayro` 0.7 into the same `R8g8b8a8` texture (`rust-version` 1.92). The media page Fit/Fill/Zoom, pinch-zoom, and stacked PDF scroll live in `media_view.rs` (layout math in `view.rs`). Single images paint on `canvas.rs` from the live allocation (contain is centered; pinch zooms that dest). Zoomed images click-drag pan and kinetic-coast (`kinetic_step`). Touchpad two-finger pan samples pan velocity (GTK `::decelerate` is px/s). Multi-page PDFs stay a stacked ScrolledWindow.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `preview_view.rs` | Before/After view with hunk-separator paint and the hunk **+** / **-** column |
| `line_gutter.rs` | Line numbers for the Files editor, Versions, and other source views; skips zero-height collapsed rows; ink is the scheme `line-numbers` color. Conflict hunk choices add a **+** / **-** column (`HunkChoiceMarks`) beside those numbers. A **Merge Order** hunk paints the accent behind the line numbers of the commit written first only (`set_merge_order_lines`, `merge_order_fill_rect` uses the line top); the commit text stays unmarked |
| `markdown.rs` | pulldown-cmark IR (tables, strikethrough, heading `line`); GTK-free parse; `md_blocks_same_shape` is the live-preview patch key (text may change; kind, images, and code language may not); image dest keeps the path when a CommonMark title is present; image resolve jails in-tree `..` and worktree-root `/` |
| `markdown_tests.rs` | Markdown parse/oracle tests (`#[cfg(test)]`); t9 jailed image paint hugs dest (`md_image_height_request` -1) |
| `media.rs` | GTK-free `preview_kind`, jail (`allow_files_rel`: `.git-mgr/data/**` only), caps, SVG external-href deny, SVG/PDF size helpers, and the repository-icon square fit (`svg_icon_fit`, 64 KiB, edge at most 64) |
| `media_tests.rs` | Media kind/jail/caps/SVG policy and T8–T10 / T13–T15 oracles (`#[cfg(test)]`) |
| `view.rs` | GTK-free Fit/Fill/Zoom scales, pinch, image dest/pan, stacked PDF page offsets |
| `view_tests.rs` | Layout/page unit tests (`#[cfg(test)]`) |
| `canvas.rs` | Single-image snapshot widget (allocation dest, not size_request) |
| `media_view.rs` | GTK media page chrome (Fit/Fill/Zoom, pinch, stacked PDF scroll) |
| `paint.rs` | Raster/Svg/Pdf texture from capped bytes (`image` / `resvg` / `hayro` → `MemoryTexture`; not `Picture::for_filename`). `rgba_from_svg_icon` reuses that SVG parse for a fixed square icon |
| `paint_tests.rs` | Paint helper oracles and PDF hayro fixture (`#[cfg(test)]`) |
| `pdf.rs` | Hayro PDF page count and one-page raster (no JS; fail closed) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
