---
title: "data/"
description: "Catalog of installable desktop, schema, AppStream, man page, theme CSS, and icon sources (file → unique role). Open when adding a data sibling; not CLI-GUIDE or SECURITY."
version: "1.0.12"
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
last_updated: "2026-12-26"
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
| [theme-selector.css](./theme-selector.css) | In-app pane-rule and chrome CSS (Files sidebar, Tools, pulse). The clone calendar and the snapshot date dialog use the same 8px accent dot. A locked snapshot turns the History clock and the title padlock accent blue. The selected clone line is a Files row. The URL stays on the text-box fill |
| [icons/](./icons/README.md) | Adwaita SVG catalog, `git-manager` theme index, and the hicolor application icon |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../kit/rules/files.md). Do not reprint icon files here; catalog them in [icons/README.md](./icons/README.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.12 | A locked snapshot turns the History clock and the title padlock accent blue (2026-12-26) |
| 1.0.11 | The snapshot day mark is a square centered on the number (2026-12-26) |
| 1.0.10 | Snapshot date actions use the 34px button height. The selected day uses the accent (2026-12-26) |
| 1.0.9 | The snapshot date dialog uses the same 8px accent dot as the clone calendar (2026-12-26) |
| 1.0.8 | The selected clone line is a Files row. The URL stays on the text-box fill (2026-12-26) |
| 1.0.7 | The selected clone line is one quiet row plate. The URL keeps the normal text color (2026-12-26) |
| 1.0.6 | The selected clone line is a full-width row band (2026-12-26) |
| 1.0.5 | The selected clone line uses the selected-row accent (2026-12-26) |
| 1.0.4 | The clone calendar uses the Files 8px accent dot (2026-12-26) |
| 1.0.3 | Icons row names the `git-manager` theme (2026-10-28) |
| 1.0.2 | Debian packaging link is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.0.0 | Directory index (2026-09-18) |
