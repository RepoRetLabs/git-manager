---
title: "tests/fonts/"
description: "Fontconfig files that pin one UI family for repository-card height checks and review shots on Linux."
version: "1.0.1"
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

Fontconfig files that pin one UI family for repository-card height checks and review shots on Linux.

**Related:** [files.md](../../kit/rules/files.md) · [RULES.md](../../kit/RULES.md) · [picker_size.rs](../../src/app/window/picker_size.rs) · [card_shots.rs](../../src/app/window/card_shots.rs)

---

## How to run

Set `FONTCONFIG_FILE` on the command line. The Rust tests only read it. They never set it. See the note at the top of [picker_size.rs](../../src/app/window/picker_size.rs).

```text
FONTCONFIG_FILE=$PWD/tests/fonts/noto.conf xvfb-run -a cargo test picker_size
FONTCONFIG_FILE=$PWD/tests/fonts/dejavu.conf xvfb-run -a cargo test picker_size
FONTCONFIG_FILE=$PWD/tests/fonts/card.conf GM_VISUAL=1 xvfb-run -a cargo test -- --ignored card_shots
```

`card.conf` names Cantarell. If that family is not installed, point the same variable at `dejavu.conf` (DejaVu Sans). Windows and macOS run the same ignored `card_shots` test by hand. Those systems do not use these files, so the shots stay unpinned and the manifest compare allows a 2px shift.

## Files

| File | Function |
|------|----------|
| `dejavu.conf` | Prepends DejaVu Sans with a strong binding on top of the system fontconfig |
| `noto.conf` | Prepends Noto Sans Mono with a strong binding on top of the system fontconfig |
| `card.conf` | Prepends Cantarell, a Debian system font, for the review shots |

---

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
