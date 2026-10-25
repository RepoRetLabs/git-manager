---
title: "src/host/linux/common/spell/"
description: "Linux host spell check. Enchant supplies the word list. Text-view tags paint the spans. The checker stays in src/spell/."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../../../../kit/rules/files.md
  - ../../../../spell/README.md
last_updated: "2026-10-24"
---

# src/host/linux/common/spell/

Linux host spell check. The checker stays in [src/spell/](../../../../spell/README.md). A missing dictionary does not block editing.

**Related:** [common/](../README.md) · [files.md](../../../../../kit/rules/files.md) · [src/spell/](../../../../spell/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares Enchant and the text-view tags. Re-exports `attach` |
| `broker.rs` | Enchant 2 opened at runtime (`libenchant-2.so.2`). A missing library or word list is unavailable. Moved whole |
| `bind.rs` | Error underline and the suggestion section on a GTK text view. Ignore stays in that buffer. Moved whole |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../../kit/rules/files.md). A new leaf is a noun.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Enchant and text-view tags moved from `src/spell/`. The checker stayed (2026-10-24) |
