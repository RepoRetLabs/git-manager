---
title: "packaging/linux/"
description: "Linux payload family. The Debian 13 recipe is debian/deb13/. Not host source."
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../README.md
  - ../../kit/rules/files.md
  - ./debian/README.md
last_updated: "2026-10-24"
---

# packaging/linux/

Linux payload family. The Debian 13 `.deb` recipe is under `debian/deb13/`. Host code stays in `src/host/linux/common/`.

**Related:** [landing README](../../README.md) · [files.md](../../kit/rules/files.md) · [debian/](./debian/README.md)

## Files

| File | Function |
|------|----------|
| [debian/](./debian/README.md) | Debian-family `.deb` payloads |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). Another distro waits until that payload is in progress.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Linux payload family for the Debian 13 recipe (2026-10-24) |
