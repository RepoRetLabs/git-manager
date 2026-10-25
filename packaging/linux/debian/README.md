---
title: "packaging/linux/debian/"
description: "Debian-family .deb payloads. Debian 13 is deb13/. Not a repo-root debian/ source tree."
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../README.md
  - ../../../kit/rules/files.md
  - ./deb13/README.md
last_updated: "2026-10-24"
---

# packaging/linux/debian/

Debian-family `.deb` payloads. Debian 13 is `deb13/`. This is not a dpkg source tree named `debian/` at the repo root.

**Related:** [packaging/linux](../README.md) · [files.md](../../../kit/rules/files.md) · [deb13/](./deb13/README.md)

## Files

| File | Function |
|------|----------|
| [deb13/](./deb13/README.md) | Debian 13 vendor `.deb` recipe, including the Nautilus control file |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../kit/rules/files.md). Another Debian release waits until that payload is in progress.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Debian family index for the Debian 13 recipe (2026-10-24) |
