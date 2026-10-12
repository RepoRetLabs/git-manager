---
title: "src/preview/previewers/"
description: "Registered previewers. Raster, SVG, and PDF draw off the window. Markdown and text are read-only. The binary row is the fallback when nothing else matches."
version: "1.0.4"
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

One module per registered preview kind. The registry mounts these rows. Raster pixels and SVG pictures are drawn off the window. An SVG external reference is refused before parse and is not fetched. PDF state, the sharp draw, the open measure, and link review live in `pdf.rs` and its modules. Each draw is a keyed job. A newer zoom drops the older draw, and switching files cancels it. Fit, Fill, and the zoom chrome stay on the media page. Markdown and text are read-only. The editor keeps editing, undo, and scroll. The binary row matches nothing and mounts only when the caller asks for the fallback.

**Related:** [files.md](../../../kit/rules/files.md) · [RULES.md](../../../kit/RULES.md) · [WORKBOARD.md](../../../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Previewers module. Exports the raster, SVG, PDF, Markdown, text, and binary rows |
| `markdown.rs` | Read-only Markdown row. Mounting paints the preview. Editing, undo, and scroll stay in the editor |
| `text.rs` | Read-only text row. The source view stays in the editor. A zero byte is not text |
| `binary.rs` | Fallback page. It matches nothing, so a header that disagrees with the name does not become this page |
| `raster.rs` | Raster preview. One decode job per preview slot. Switching files cancels the older job. Past the byte or pixel cap, the too-large page opens the file through preview safety |
| `svg.rs` | SVG preview. One raster job per preview slot. External references are refused before parse and are not fetched. The long edge stays within 4096 pixels. Switching files cancels the older job |
| `pdf.rs` | PDF preview state for one open file. The registry row mounts it |
| `pdf/sharp.rs` | Sharp PDF pages. One keyed job per draw. The generation is the zoom |
| `pdf/measure.rs` | Open measure and the read-fail cap |
| `pdf/links.rs` | Link rectangles, focus, and the review pop-up. A link opens only through preview safety |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md).
