---
title: "data/icons/git-manager"
description: "Freedesktop theme index. In-app icon lookup uses this theme so names resolve to the repo SVGs."
version: "1.0.1"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../README.md
  - ../Adwaita/README.md
  - ../../meson.build
last_updated: "2026-12-25"
---

# data/icons/git-manager

Theme `git-manager` inherits Adwaita. Meson installs the [Adwaita](../Adwaita/README.md) SVGs into this theme, and the app selects it at startup. A name this package does not ship still comes from Adwaita. The desktop shell keeps using the application icon in `hicolor`.

**Related:** [data/icons](../README.md) · [Adwaita catalog](../Adwaita/README.md) · [data/meson.build](../../meson.build)

## Files

| File | Function |
|------|----------|
| [index.theme](./index.theme) | Lists the scalable and symbolic directories the package installs, including `scalable/mimetypes` |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | `index.theme` lists `scalable/mimetypes` for `text-x-python` (2026-12-25) |
| 1.0.0 | Theme index so in-app icons resolve to the repo SVGs (2026-10-28) |
