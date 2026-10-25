---
title: "data/icons/"
description: Hicolor ring app icon (full-color, currentColor symbolic, notched busy dial) plus vendored Adwaita copies (PDF settings gear, Files tree folder-visiting/open; Ctrl+O status selection-mode, help-about, mail-mark-junk; Tools maximize focus-legacy-systray). Open when adding a symbolic; not desktop or gschema.
version: "1.0.23"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../meson.build
  - ../../packaging/linux/debian/deb13/copyright
last_updated: "2026-10-13"
---

# data/icons/

Installable hicolor icons. App artwork is original. Symbolic copies come from Adwaita (`/usr/share/icons/Adwaita/symbolic`); license [debian/copyright](../../packaging/linux/debian/deb13/copyright)
(CC-BY-SA-3.0 or LGPL-3, and CC-BY-SA-4.0; attribute GNOME Project).

**Related:** [files.md](../../kit/rules/files.md) · [data/meson.build](../meson.build)

## Files

| File | Function |
|------|----------|
| `hicolor/scalable/apps/io.github.gitmanager.GitManager.svg` | Full-color ring (About, desktop) |
| `hicolor/symbolic/apps/io.github.gitmanager.GitManager-symbolic.svg` | Recolorable ring (`currentColor`; Ctrl+O worktree rows, empty page). Tools session tints the ring accent |
| `hicolor/symbolic/apps/io.github.gitmanager.GitManager-busy-symbolic.svg` | Same ring with a notch; CSS-rotated while a Tools command runs |
| `hicolor/scalable/actions/` | Vendored Adwaita action icons, original Git Manager symbolics, and the GitHub mark. |
| `hicolor/scalable/categories/applications-system-symbolic.svg` | Vendored Adwaita gear for the PDF settings button. |
| `hicolor/scalable/places/` | Vendored Adwaita place symbolics |
| `hicolor/scalable/status/` | Vendored Adwaita status symbolics (`folder-visiting-symbolic`, `folder-open-symbolic`, `software-update-available-symbolic` for an outdated archive) |
| `hicolor/scalable/apps/web-browser-symbolic.svg` | Vendored Adwaita (legacy) browser glyph |
| `hicolor/scalable/apps/preferences-desktop-display-symbolic.svg` | Vendored Adwaita (legacy) display glyph |

## When to add a sibling

Copy from `/usr/share/icons/Adwaita/symbolic/<context>/` into the matching hicolor `scalable/` context (`ui/` → `actions/`, `legacy/` → `apps/`). Install in [data/meson.build](../meson.build). Record the Adwaita license in [debian/copyright](../../packaging/linux/debian/deb13/copyright). Bundled SVG icons may keep an xmlns attribute because that address is never fetched. A real link (href or an external reference) stays forbidden.

---

## Document history

| Version | Notes |
|---------|--------|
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
