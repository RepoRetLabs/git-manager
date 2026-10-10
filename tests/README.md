---
title: "tests/"
description: "Linux-only fixtures for checks that the Rust suite runs through an environment variable, not through code."
version: "1.0.1"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../kit/rules/files.md
  - ../kit/RULES.md
  - ./fonts/README.md
last_updated: "2026-10-09"
---

# tests/

Linux-only fixtures for checks that the Rust suite runs through an environment variable, not through code.

No .rs files here; cargo would build them as integration tests.

Windows and macOS run the ignored card-shot test by hand. The font stays unpinned there. The manifest compare allows a 2px shift. The Linux command is in [fonts/README.md](./fonts/README.md).

**Related:** [files.md](../kit/rules/files.md) · [RULES.md](../kit/RULES.md) · [fonts](./fonts/README.md)

---

## Files

| File | Function |
|------|----------|
| [fonts/](./fonts/README.md) | Fontconfig files that pin one family for the repository-card height checks |

---

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../kit/rules/files.md).
