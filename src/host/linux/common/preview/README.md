---
title: "src/host/linux/common/preview/"
description: "Linux host preview adapters: system launch, GDK texture upload, and the SVG preview widget."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../preview/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/preview/

Linux host half of preview. Scheme checks, the repo jail, hayro rasters, and resvg pixels stay in [src/preview/](../../../../preview/README.md).

**Related:** [src/README.md](../../../../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/preview/](../../../../preview/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares launch, paint, PDF texture, and the SVG widget |
| `launch.rs` | System handler for a jailed preview file or an allowed URI. Tests can record the address instead |
| `paint.rs` | `gtk::Picture` and texture upload for raster, SVG, and PDF bytes |
| `paint_tests.rs` | GTK paint oracles (`#[cfg(test)]`) |
| `pdf_texture.rs` | Texture upload for one hayro page raster |
| `svg.rs` | `SvgPreviewer` widget. One raster job per preview slot. Switching files cancels the older job |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Split launch, texture upload, and the SVG widget out of `src/preview/` (2026-10-24) |
