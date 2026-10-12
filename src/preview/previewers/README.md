---
title: "src/preview/previewers/"
description: "Registered previewers. Raster pixels and SVG pictures are drawn off the window. An SVG external reference is refused and is not fetched."
version: "1.0.1"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../kit/rules/files.md
  - ../../../kit/RULES.md
  - ../../../docs/WORKBOARD.md
last_updated: "2026-10-12"
---

# src/preview/previewers/

One module per registered preview kind. The registry mounts these rows. Raster pixels and SVG pictures are drawn off the window. An SVG external reference is refused before parse and is not fetched.

**Related:** [files.md](../../../kit/rules/files.md) · [RULES.md](../../../kit/RULES.md) · [WORKBOARD.md](../../../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Previewers module. Exports the raster and SVG rows |
| `raster.rs` | Raster preview. One decode job per preview slot. Switching files cancels the older job. Past the byte or pixel cap, the too-large page opens the file through preview safety |
| `svg.rs` | SVG preview. One raster job per preview slot. External references are refused before parse and are not fetched. The long edge stays within 4096 pixels. Switching files cancels the older job |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md).
