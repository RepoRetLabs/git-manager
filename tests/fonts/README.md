---
title: "tests/fonts/"
description: "Fontconfig files that pin one UI family for repository-card height checks on Linux."
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../kit/RULES.md
  - ../../src/app/window/picker_size.rs
last_updated: "2026-10-09"
---

# tests/fonts/

Fontconfig files that pin one UI family for repository-card height checks on Linux.

**Related:** [files.md](../../kit/rules/files.md) · [RULES.md](../../kit/RULES.md) · [picker_size.rs](../../src/app/window/picker_size.rs)

---

## Files

| File | Function |
|------|----------|
| `dejavu.conf` | Prepends DejaVu Sans with a strong binding on top of the system fontconfig |
| `noto.conf` | Prepends Noto Sans Mono with a strong binding on top of the system fontconfig |

---

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
