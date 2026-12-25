---
title: "data/icons/"
description: Hicolor install tree for the app ring and vendored symbolics, plus Adwaita noun-folder portability catalog. Open when adding a symbolic; not desktop or gschema.
version: "1.1.7"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../meson.build
  - ../../packaging/linux/debian/deb13/copyright
  - ./Adwaita/README.md
last_updated: "2026-12-25"
---

# data/icons/

Installable icons. App artwork is original. Symbolic copies come from Adwaita (`/usr/share/icons/Adwaita/symbolic`); license [debian/copyright](../../packaging/linux/debian/deb13/copyright)
(CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0; attribute GNOME Project).

**Related:** [files.md](../../kit/rules/files.md) · [data/meson.build](../meson.build) · [Adwaita catalog](./Adwaita/README.md)

## Files

| File | Function |
|------|----------|
| [Adwaita/](./Adwaita/README.md) | Icon files. Meson installs copies into the `git-manager` theme |
| [git-manager/](./git-manager/README.md) | Theme index. The app selects this theme so lookup uses the repo SVGs |

## Install vs catalog

| Tree | Role |
|------|------|
| `Adwaita/` | The only SVG tree in the repo. Windows and Mac sets can sit beside this folder later |
| `git-manager/` | Theme index. Installed beside the copied SVGs under `share/icons/git-manager/` |
| Installed `share/icons/git-manager/` | In-app lookup. The theme inherits Adwaita for a name this package does not ship. `text-x-python` is installed under `scalable/mimetypes`. `Adwaita/object/lang-function-symbolic.svg` is not installed |
| Installed `share/icons/hicolor/` | Application icon for the desktop shell |

## When to add a sibling

Add the SVG under the matching [Adwaita noun folder](./Adwaita/README.md), list it in that folder’s README, and add an `install_data` row in [data/meson.build](../meson.build) for the `git-manager` theme context GTK should install. Keep the application icon in `hicolor` as well. Record the license in [debian/copyright](../../packaging/linux/debian/deb13/copyright). Bundled SVG icons may keep an xmlns attribute because that address is never fetched. A real link (href or an external reference) stays forbidden.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.1.7 | `text-x-python` joins the catalog and installs as a mime icon (2026-12-25) |
| 1.1.6 | Original `ruler-right-symbolic` for the still-image Measure button (2026-12-24) |
| 1.1.5 | In-app icons install into the `git-manager` theme. Six Adwaita names join the catalog (2026-10-28) |
| 1.1.4 | Do not install `lang-function-symbolic.svg`; GtkSourceView owns that hicolor path (2026-10-28) |
| 1.1.3 | Debian copyright link is `packaging/linux/debian/deb13/copyright` (2026-10-24) |
| 1.1.2 | Removed the in-repo `hicolor/` tree. Adwaita is the only icon source; Meson still installs a hicolor layout (2026-10-24) |
| 1.1.0 | Added `Adwaita/` noun portability catalog (copies from hicolor + markdown research). hicolor stays install source (2026-10-24) |
| 1.0.22 | Bundled SVG icons may keep xmlns because it is never fetched. A real link stays forbidden (2026-10-12) |
| 1.0.21 | `applications-system-symbolic` copied from Adwaita categories for the PDF settings gear. Attribution: GNOME Project (2026-10-11) |
| 1.0.19 | `software-update-available-symbolic` copied from Adwaita. Attribution: GNOME Project (2026-10-07) |
| 1.0.18 | `package-x-generic-symbolic` and `document-send-symbolic`: License CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0. Attribution: GNOME Project (2026-10-06) |
| 1.0.17 | `package-x-generic-symbolic` and `document-send-symbolic` copied from Adwaita. Original `io.github.gitmanager.archive-close-symbolic` (2026-10-05) |
| 1.0.16 | `github-symbolic` uses currentColor so CSS can recolor (2026-09-19) |
| 1.0.15 | Official GitHub Mark `github.svg` (Invertocat; regular, not flattened) (2026-09-19) |
| 1.0.14 | GitHub-tab Push identity `github-symbolic` (Octicons mark-github-16) (2026-09-19) |
| 1.0.13 | Stashed files Unstash `document-revert-symbolic` (2026-09-14) |
| 1.0.12 | GitHub Discard unstaged `edit-clear-all-symbolic`; Stash `document-revert-rtl-symbolic` (2026-09-14) |
| 1.0.11 | GitHub Hunks `edit-select-symbolic` (2026-09-14) |
| 1.0.10 | GitHub Stash `mail-reply-sender-symbolic` (reversed return) (2026-09-13) |
| 1.0.9 | Original `delta-symbolic` for Files Versions Changes (2026-09-13) |
| 1.0.8 | Tools maximize glyph mirrored at rest, original when covering (2026-09-12) |
| 1.0.7 | Tools maximize `focus-legacy-systray-symbolic` (2026-09-12) |
| 1.0.6 | Busy dial symbolic (notched ring) for a running Tools command (2026-09-12) |
| 1.0.5 | Ctrl+O Tools session tints the ring accent; hole stays empty (2026-09-12) |
| 1.0.4 | Ctrl+O Tools session fills the ring hole (2026-09-12) |
| 1.0.3 | App icon is a ring; symbolic is currentColor for in-app recolor (2026-09-12) |
| 1.0.2 | Ctrl+O worktree rows use the full-color application icon (2026-09-12) |
| 1.0.1 | Ctrl+O status symbolics: selection-mode, help-about, mail-mark-junk (2026-09-12) |
| 1.0.0 | Vendored Adwaita symbolics; Files tree folder-visiting / folder-open (2026-09-12) |
