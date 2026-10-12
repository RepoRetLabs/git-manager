---
title: "src/preview/previewers/"
description: "Registered previewers. The raster previewer decodes pixels off the window and shows a too-large page past the cap."
version: "1.0.0"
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

One module per registered preview kind. The registry mounts these rows. Raster pixels are read off the window.

**Related:** [files.md](../../../kit/rules/files.md) · [RULES.md](../../../kit/RULES.md) · [WORKBOARD.md](../../../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Previewers module. Exports the raster row |
| `raster.rs` | Raster preview. One decode job per preview slot. Switching files cancels the older job. Past the byte or pixel cap, the too-large page opens the file through preview safety |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md).
