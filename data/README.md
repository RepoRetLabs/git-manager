---
title: "data/"
description: "Catalog of installable desktop, schema, AppStream, man page, theme CSS, and icon sources (file → unique role). Open when adding a data sibling; not CLI-GUIDE or SECURITY."
version: "1.0.3"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../kit/rules/files.md
  - ../kit/RULES.md
  - ../kit/MARKDOWN-STANDARD.md
  - ./icons/README.md
  - ./icons/Adwaita/README.md
  - ../CLI-GUIDE.md
  - ../packaging/linux/debian/deb13/README.md
  - ../meson.build
last_updated: "2026-10-28"
---

# data/

Catalog of intentional files in this folder (file → unique role).

**Related:** [files.md](../kit/rules/files.md) · [RULES.md](../kit/RULES.md) · [MARKDOWN-STANDARD.md](../kit/MARKDOWN-STANDARD.md) · [icons](./icons/README.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [Debian packaging](../packaging/linux/debian/deb13/README.md)

---

## Files

| File | Function |
|------|----------|
| [git-mgr.1](./git-mgr.1) | Man page for launch and PATH args (in-app verbs: [CLI-GUIDE.md](../CLI-GUIDE.md)) |
| [io.github.gitmanager.GitManager.desktop.in](./io.github.gitmanager.GitManager.desktop.in) | Desktop entry; not the default folder handler |
| [io.github.gitmanager.GitManager.gschema.xml](./io.github.gitmanager.GitManager.gschema.xml) | GSettings schema (`/io/github/gitmanager/GitManager/`) |
| [io.github.gitmanager.GitManager.metainfo.xml.in](./io.github.gitmanager.GitManager.metainfo.xml.in) | AppStream metainfo (release dates; `@version@` from meson) |
| [meson.build](./meson.build) | Installs desktop, AppStream, schema, icons, and `git-mgr(1)` |
| [theme-selector.css](./theme-selector.css) | In-app pane-rule and chrome CSS (Files sidebar, Tools, pulse) |
| [icons/](./icons/README.md) | Adwaita SVG catalog, `git-manager` theme index, and the hicolor application icon |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../kit/rules/files.md). Do not reprint icon files here; catalog them in [icons/README.md](./icons/README.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Icons row names the `git-manager` theme (2026-10-28) |
| 1.0.2 | Debian packaging link is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.0.0 | Directory index (2026-09-18) |
