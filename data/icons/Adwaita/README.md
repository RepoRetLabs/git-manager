---
title: "data/icons/Adwaita/"
description: "Noun-folder icon source for Linux. Meson installs these files into the hicolor layout."
version: "1.0.7"
status: current
audience:
  - developers
  - maintainers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../../../kit/rules/files.md
  - ../../meson.build
  - ../../../packaging/linux/debian/deb13/copyright
last_updated: "2026-12-26"
---

# data/icons/Adwaita/

Icon source for Linux. Folder names are **nouns** ([files.md](../../../kit/rules/files.md)), grouped by product concern. Meson installs these files into Freedesktop contexts (`actions/`, `places/`, `status/`).

**Related:** [data/icons](../README.md) · [files.md](../../../kit/rules/files.md) · [debian/copyright](../../../packaging/linux/debian/deb13/copyright)

## Rules

| Must | Must not |
|------|----------|
| Edit icon bytes in these noun folders | Keep a second SVG tree in the repo |
| Add an `install_data` row in `data/meson.build` when a new file must be installed | Point the desktop package at a noun path without a hicolor install directory |
| Add a noun folder README in the same change set as new SVGs here | Invent verb-named folders |

License for Adwaita-origin symbolics stays [debian/copyright](../../../packaging/linux/debian/deb13/copyright) (CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0; attribute GNOME Project). Original Git Manager artwork stays project-owned.

## Noun folders

| Folder | SVGs | Function |
|--------|------|----------|
| [ai/](ai/README.md) | 2 | AI mark and generated-content sparkle. |
| [alert/](alert/README.md) | 3 | Markdown alert and caution glyphs. |
| [app/](app/README.md) | 3 | Application identity rings (full-color, symbolic, busy). |
| [archive/](archive/README.md) | 4 | Archive, package, export, and update marks. |
| [branch/](branch/README.md) | 9 | Version-control branch, merge, and Git marks. |
| [chrome/](chrome/README.md) | 9 | Window, tab, menu, search, and interactive UI chrome (including drag handle). |
| [document/](document/README.md) | 8 | Document open/save/edit/revert, recent, and print. |
| [edit/](edit/README.md) | 3 | Edit and selection helpers on GitHub and Icon menus. |
| [emoji/](emoji/README.md) | 1 | Emoji candidate; no command yet. |
| [folder/](folder/README.md) | 7 | Files-tree and place folder glyphs. |
| [github/](github/README.md) | 3 | GitHub marks and stash-return mail glyph. |
| [image/](image/README.md) | 1 | Markdown Picture parent dropdown. |
| [library/](library/README.md) | 3 | Ctrl+O library status and Icon Info glyphs. |
| [link/](link/README.md) | 1 | Markdown Link parent dropdown. |
| [list/](list/README.md) | 12 | Markdown list parents/commands and list add/remove. |
| [navigation/](navigation/README.md) | 5 | Up, down, next, and pan disclose controls. |
| [object/](object/README.md) | 8 | Markdown object inserts (table, rule, code) and object-select. |
| [python/](python/README.md) | 1 | Python source mime mark (`text-x-python` for `.py`). |
| [settings/](settings/README.md) | 4 | System, display, browser, and diagnostics glyphs. |
| [sidebar/](sidebar/README.md) | 2 | Left/right sidebar show controls and Markdown Map. |
| [spell/](spell/README.md) | 1 | Spell-check candidate glyph. |
| [text/](text/README.md) | 7 | Markdown text-format parent and mark glyphs. |
| [view/](view/README.md) | 9 | Viewer mode, pin, overflow, Versions delta, the still-image Measure ruler, and the locked-date padlock. |

## Coverage

| Source | Role in this catalog |
|--------|----------------------|
| This tree | The only SVG copies in the repo |
| Installed `share/icons/git-manager/` | Meson writes these files into the `git-manager` icon theme. The app selects that theme, so these files win over Adwaita. `python/text-x-python.svg` installs under `scalable/mimetypes`. `object/lang-function-symbolic.svg` is not installed |
| Installed `share/icons/hicolor/` | Application icon only, so the desktop shell can find it |

## When to add a sibling

1. Add or change the SVG in the matching noun folder.
2. Update that folder’s README and this index in the same change set.
3. Add the file to the matching `install_data` list in `data/meson.build` when the desktop package must ship it.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.7 | `view/padlock-closed-symbolic.svg` marks a locked snapshot date (2026-12-26) |
| 1.0.6 | `python/text-x-python.svg` is the `.py` mime mark. Simple Icons path, Python blue fill (2026-12-25) |
| 1.0.5 | `view/ruler-right-symbolic.svg` is the still-image Measure button. Original glyph (2026-12-24) |
| 1.0.4 | Six Adwaita names used by the app join the catalog. Install goes to the `git-manager` theme (2026-10-28) |
| 1.0.3 | `object/lang-function-symbolic.svg` stays in the catalog and is not installed (2026-10-28) |
| 1.0.2 | Catalogued version-control, AI, diagnostics, and public-share symbolics (2026-10-27) |
| 1.0.1 | Debian copyright link is `packaging/linux/debian/deb13/copyright` (2026-10-24) |
| 1.0.0 | Initial noun catalog: copies from hicolor and markdown research assets (2026-10-24) |
