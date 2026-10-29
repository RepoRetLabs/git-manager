---
title: "Identify dirty SVG research"
description: "How to pick the seven Serif exports in data/icons/Adwaita without treating the rest of the symbolic catalog as dirty."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ../../data/icons/Adwaita/README.md
  - ../../data/icons/README.md
  - ./archive/icon-transformation-update/README.md
last_updated: "2026-10-25"
---

# Identify dirty SVG research

How to pick the seven Serif exports in `data/icons/Adwaita/` without treating the rest of the symbolic catalog as dirty.

**Version:** 1.0.0
**Location:** `docs/research/archive/identify-dirty-svg-research.md`
**Related:** [docs/research/](./README.md) · [Adwaita catalog](../../data/icons/Adwaita/README.md) · [data/icons](../../data/icons/README.md) · [icon transformation update](./archive/icon-transformation-update/README.md)

This note is working memory. It is not a product contract. The icon source remains [data/icons/Adwaita/](../../data/icons/Adwaita/README.md).

## Finding

The dirty files are the Serif exports. One string, `xmlns:serif`, selects exactly those seven SVGs and none of the other 76. A check that asks "is this already in symbolic form?" is a different question. That question is why `svg-clean --check` has reported 47 `change` lines against this tree.

Counted on 2026-10-25 against 83 SVGs under `data/icons/Adwaita/`.

## The marker

All seven files carry the same export header. None of the other 76 SVGs do.

| Marker | Files |
|--------|------:|
| `<!DOCTYPE svg` with the SVG 1.1 DTD | 7 |
| `xmlns:serif="http://www.serif.com/"` | 7 |
| `standalone="no"` | 7 |
| `xml:space="preserve"` | 7 |
| `xmlns:xlink` | 7 |
| `width="100%"` | 7 |
| `version="1.1"` | 7 |

`xmlns:serif` is the key. It names the editor, it does not appear on a normal Adwaita symbolic, and it matches the same seven files as the DOCTYPE. `serif:id` is too narrow: only three of the seven have it.

The seven files are:

- `text/format-text-normal-symbolic.svg`
- `object/format-text-codeblock-symbolic.svg`
- `object/view-horizontal-line-symbolic.svg`
- `list/view-list-bullet-round-symbolic.svg`
- `list/view-list-checklist-symbolic.svg`
- `list/view-list-group-symbolic.svg`
- `list/view-list-theme-symbolic.svg`

## What not to treat as dirty

These show up in the other 76 files and are already accepted artwork. A check that flags them will not settle at seven.

| Signal | Where it already lives | Why it is not this job |
|--------|------------------------|------------------------|
| `viewBox` other than `0 0 16 16` | App ring `0 0 128 128`, GitHub marks `0 0 98 96` | Full-color and brand art, not a 16 px symbolic |
| `currentColor` | App symbolic, busy ring, both GitHub marks | Theme fill, meant to stay |
| Other fills (`#3584e4`, `#2e3434`, `#222222`, `#474747`) | App ring, checkbox, pan arrows, terminal, browser | Real paint, not export noise |
| A comment | App rings, GitHub marks, `view/delta-symbolic.svg` | Harmless. Removing it is not a failed file |
| Missing `viewBox`, or a long `style` | `lang-function`, `utilities-terminal`, `web-browser`, `preferences-desktop-display` | Different sources. None of them have the Serif header |
| `inkscape:` or `sodipodi:` | None of the 83 | Not the dirt in this tree |

## How to separate the work

1. **Find.** A file is dirty when its text contains `xmlns:serif`. That is the whole classifier. Expect seven hits in this tree. Anything else is out of scope for this pass.
2. **Clean only those.** Drop the DOCTYPE, the extra namespaces, `xml:space`, empty groups, and the `style` wrapper. Move the paint to `fill="#2e3436"`. Bake a transform or a `circle` only when that file still has one.
3. **Leave `d` alone** when the file has neither a non-identity transform nor a basic shape. `view-horizontal-line-symbolic.svg` is that case.
4. **Prove it with a raster, not with a second style check.** Each cleaned file must match its original drawing. The other 76 files must stay byte-for-byte unchanged, so a viewBox scale or a `currentColor` rewrite cannot sneak back in.

A check built this way reports the seven names and nothing else. A symbolic-form formatter can stay as a separate tool. Mixing the two is why the count keeps leaving 7.

Raster compares of the cleaner against `/home/stubb/Documents/build_files/dirty` (2026-10-25, `svg-clean` 0.1.0, 256 px) still split that set. `format-text-group-symbolic.svg`, `view-horizontal-line-symbolic.svg`, and `format-text-codeblock-symbolic.svg` matched. `format-text-normal-symbolic.svg` and the four `view-list-*` exports did not. The line-only code-block rewrite, including its `translate(0, 1)`, did match. The cubic and circle bakes did not.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Marker is `xmlns:serif`. Seven files. Symbolic-form check stays a separate question (2026-10-25) |
