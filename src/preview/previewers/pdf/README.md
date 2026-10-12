---
title: "src/preview/previewers/pdf/"
description: "PDF preview state. The sharp draw, the open measure, and link review live here. Each draw is a keyed job."
version: "1.0.1"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../../../kit/rules/files.md
  - ../../../../kit/RULES.md
  - ../README.md
last_updated: "2026-10-12"
---

# src/preview/previewers/pdf/

PDF state for one open file. The registry row is `pdf.rs` beside this folder. Fit, Fill, and the zoom chrome stay on the media page.

**Related:** [files.md](../../../../kit/rules/files.md) · [RULES.md](../../../../kit/RULES.md) · [previewers](../README.md)

## Files

| File | Function |
|------|----------|
| `sharp.rs` | Sharp PDF pages. One keyed job per draw. The generation is the zoom |
| `measure.rs` | Open measure and the read-fail cap. A failed open falls back to the binary page |
| `links.rs` | Link rectangles, focus, and the review pop-up. A link opens only through preview safety |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../kit/rules/files.md).
