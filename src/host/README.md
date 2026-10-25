---
title: "src/host/"
description: "Native host tree. The shipped family is Linux. Foreign hosts are not scaffolded here."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../kit/rules/files.md
  - ./linux/README.md
last_updated: "2026-10-24"
---

# src/host/

Native host modules. The shipped family is Linux. This directory does not scaffold Windows or macOS.

**Related:** [src/README.md](../README.md) · [files.md](../../kit/rules/files.md) · [linux/](./linux/README.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Host face. Declares the Linux family |
| [linux/](./linux/README.md) | Linux host. Shared code is under `common/` |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). Do not add an empty foreign OS family.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Linux host root for Markdown GTK views (2026-10-24) |
