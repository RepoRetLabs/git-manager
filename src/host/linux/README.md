---
title: "src/host/linux/"
description: "Linux host family. Shared UI lives under common/. Distro payload is not this directory."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../README.md
  - ../../../kit/rules/files.md
  - ./common/README.md
last_updated: "2026-10-24"
---

# src/host/linux/

Linux host family. Shared modules live under `common/`. Packaging for a distro is not this directory.

**Related:** [src/README.md](../../README.md) · [files.md](../../../kit/rules/files.md) · [common/](./common/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Linux face. Declares `common` |
| [common/](./common/README.md) | Shared Linux host code, not a distro tree |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md). A distro directory waits until that payload is in progress.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Linux family directory for shared host code (2026-10-24) |
