---
title: "GNOME application wrapper"
description: Extracted GTK 4 + Libadwaita application shell from Markdown Editor, for starting other native GNOME apps.
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../concept/PLAN-CONCEPT.md
  - ../../kit/RULES.md
  - ../../README.md
  - ../resources/debian-application-policy.md
last_updated: "2026-08-25"
---

# GNOME application wrapper

Copy-out starter for a **native GNOME application** on Debian 13: Meson + Cargo, lockstep desktop identity, uninstalled GSettings, and an Adwaita window shell. Distilled from this repo’s application wrapper; **not** a second home for Markdown Editor contracts.

**Related:** [docs index](../README.md) · [PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md) · [kit/RULES.md](../../kit/RULES.md) · [landing README](../../README.md)

Extract origin is Markdown Editor. Paths such as `../../meson.build`, `NATIVE-GNOME-MARKDOWN.md`, and `LOCKED-DECISIONS.md` are **not** in this repository. Use [PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md) for Git Manager architecture. Copy `tree/` to the **product root** when instantiating; do not compile this `docs/` tree as the Git Manager binary.

## Summary

| Must | Must not |
|------|----------|
| Keep application ID, GSettings schema id, desktop file, and icon name in lockstep | Use `org.gnome.*` unless the app is official GNOME core |
| Put product logic in the new app’s crates after copy-out | Compile this `docs/` tree as product code in Markdown Editor |
| Test uninstalled (`run-dev.sh` / `meson devenv`) | Treat `data/` as the installed FHS layout |
| GTK 4 + Libadwaita; WebKit is a renderer, never the shell | Invent Electron, Tauri, or GTK 3 |

Dummy identity in [tree/](./tree/): **Example App** / `example-app` / `io.example.App`. Rename before shipping.

## Contents

1. [What this wrapper is](#what-this-wrapper-is)
2. [Identity lockstep](#identity-lockstep)
3. [Source map](#source-map)
4. [Template tree](#template-tree)
5. [Instantiating](#instantiating)
6. [What was not extracted](#what-was-not-extracted)
7. [Daily uninstalled run](#daily-uninstalled-run)
8. [Debian packaging](#debian-packaging)
9. [Document history](#document-history)

---

## What this wrapper is

In this repository the **application wrapper** is the GNOME/GTK shell that any document or utility app needs, plus the Meson wrap that builds a Rust binary without Meson compiling Rust itself.

| Layer | Role |
|-------|------|
| **Identity** | Reverse-DNS application ID on the binary, desktop file, schema, metainfo, and icons |
| **Meson + Cargo** | Probe toolkit `.pc` files; `build-aux/cargo.sh` builds and copies the binary |
| **AdwApplication** | `HANDLES_OPEN`, app actions (`about`, `quit`, `new-window`), accelerators |
| **Window chrome** | `AdwApplicationWindow` → `AdwToastOverlay` → `AdwToolbarView` (RAISED) → `AdwHeaderBar` |
| **Settings** | Compile `gschemas.compiled` for uninstalled runs; `style-variant` → `AdwStyleManager` |
| **About / Preferences / shortcuts** | Libadwaita dialogs; Text Editor–style theme selector in the primary menu |

After copy-out, replace the dummy StatusPage with Git Manager’s commit list and preview. Product crates belong at the **repository root**, not under `docs/`.

Nativeness (Adwaita chrome; GtkSourceView for diffs): [PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md). Dummy identity is `io.example.App` until lockstep strings are chosen.

---

## Identity lockstep

Four strings must stay equal. Changing one without the others breaks GSettings, the icon, and `StartupWMClass`.

| Surface | Dummy in this template | Markdown Editor (do not copy as-is) |
|---------|------------------------|-------------------------------------|
| Application ID / schema / icon | `io.example.App` | `io.github.mdedit.MarkdownEditor` |
| Binary | `example-app` | `md-edit` |
| Display name | `Example App` | `Markdown Editor` |
| GSettings path | `/io/example/App/` | `/io/github/mdedit/MarkdownEditor/` |

Do not use `org.gnome.Example` unless the project becomes an official GNOME core app.

---

## Source map

Each template file is distilled from Markdown Editor. Those origin paths are **not** in this repository.

| Extract origin | Template | Kept |
|----------------|----------|------|
| `meson.build` | [tree/meson.build](tree/meson.build) | Project, `application_id`, gtk4/libadwaita probes, cargo `custom_target`, devenv, no `gnome.post_install` |
| `data/meson.build` | [tree/data/meson.build](tree/data/meson.build) | desktop, metainfo, gschema, hicolor icons, `glib-compile-schemas` |
| `build-aux/cargo.sh` | [tree/build-aux/cargo.sh](tree/build-aux/cargo.sh) | Meson → `cargo build` → copy binary |
| `build-aux/run-dev.sh` | [tree/build-aux/run-dev.sh](tree/build-aux/run-dev.sh) | Uninstalled launch, `XDG_DATA_DIRS`, schema dir (no WebKit overlay, no certify) |
| `Cargo.toml` | [tree/Cargo.toml](tree/Cargo.toml) | Workspace gtk4 0.11 / libadwaita 0.9 |
| `crates/md-app/Cargo.toml` | [tree/crates/app/Cargo.toml](tree/crates/app/Cargo.toml) | Binary crate; gtk + adw only |
| `identity.rs` | [tree/crates/app/src/identity.rs](tree/crates/app/src/identity.rs) | `APP_ID` / `APP_NAME` / `BINARY` |
| `main.rs` | [tree/crates/app/src/main.rs](tree/crates/app/src/main.rs) | `AdwApplication`, startup actions, accels |
| `window.rs` | [tree/crates/app/src/window.rs](tree/crates/app/src/window.rs) | ToolbarView, menu, fullscreen, toasts |
| `about.rs` | [tree/crates/app/src/about.rs](tree/crates/app/src/about.rs) | `AdwAboutDialog` (no Markdown credits) |
| `settings.rs` | [tree/crates/app/src/settings.rs](tree/crates/app/src/settings.rs) | Uninstalled schema compile + `style-variant` |
| `theme.rs` | [tree/crates/app/src/theme.rs](tree/crates/app/src/theme.rs) | Light / follow / dark selector |
| `preferences.rs` | [tree/crates/app/src/preferences.rs](tree/crates/app/src/preferences.rs) | `AdwPreferencesDialog` stub |
| `helpers.rs` tooltip + `window.rs` shortcuts | [tree/crates/app/src/chrome.rs](tree/crates/app/src/chrome.rs) | Tooltip accels, `ShortcutsWindow` |
| `desktop.in` | [tree/data/io.example.App.desktop.in](tree/data/io.example.App.desktop.in) | Desktop Entry (no Markdown Actions) |
| `gschema.xml` | [tree/data/io.example.App.gschema.xml](tree/data/io.example.App.gschema.xml) | `style-variant` only |
| `metainfo.xml.in` | [tree/data/io.example.App.metainfo.xml.in](tree/data/io.example.App.metainfo.xml.in) | AppStream skeleton |
| `theme-selector.css` | [tree/data/theme-selector.css](tree/data/theme-selector.css) | Text Editor 48 theme selector |
| `data/icons/` | [tree/data/icons/](tree/data/icons/) | Placeholder hicolor + symbolic (replace) |
| `rustfmt.toml` · `clippy.toml` | [tree/rustfmt.toml](tree/rustfmt.toml) · [tree/clippy.toml](tree/clippy.toml) | Kit Domain B configs |
| `packaging/debian/` | [tree/packaging/debian/](tree/packaging/debian/) | Thin vendor-`.deb` skeleton |

---

## Template tree

```text
docs/gnome-app-wrapper/tree/
  meson.build
  Cargo.toml
  rustfmt.toml
  clippy.toml
  .gitignore
  build-aux/cargo.sh
  build-aux/run-dev.sh
  crates/app/
    Cargo.toml
    src/{main,identity,settings,about,window,theme,preferences,chrome}.rs
  data/
    meson.build
    io.example.App.{desktop.in,gschema.xml,metainfo.xml.in}
    theme-selector.css
    icons/hicolor/{scalable,symbolic}/apps/
  packaging/debian/{control,copyright,changelog,README.md}
```

This tree is **working memory**. This repository does not compile it. Copy `tree/` to the **product root**, then rename identity.

---

## Instantiating

1. Copy `docs/gnome-app-wrapper/tree/` to the new project root.  
2. Replace dummy identity everywhere (grep `io.example`, `example-app`, `Example App`). Keep the four lockstep strings equal.  
3. Copy a `LICENSE` (this product uses GPL-3.0-or-later).  
4. Draw real hicolor icons; do not ship the placeholder SVGs.  
5. Replace the StatusPage in `window.rs` with the app’s widgets. Add GSettings keys in the schema **and** `settings.rs` in the same change.  
6. `meson setup build && meson compile -C build` or `./build-aux/run-dev.sh`.  
7. Optional `.deb`: fill [tree/packaging/debian/](tree/packaging/debian/) and follow [debian-application-policy.md](../resources/debian-application-policy.md) (Policy/FHS apply when producing an installable `.deb`).

Host packages for the wrapper (Debian 13): `meson`, `cargo`, `libgtk-4-dev`, `libadwaita-1-dev`, `desktop-file-utils`, `libglib2.0-dev`. Add GtkSourceView / WebKit / libspelling only when the new app needs them.

---

## What was not extracted

Markdown-specific (stay in this repo):

| Surface | Why |
|---------|-----|
| `md-core`, `md-theme` | Parser, HTML plan, Adwaita preview tokens |
| `preview.rs`, `document.rs`, `page.rs`, `parse_gate.rs` | Editor/Viewer/Split |
| `data/preview/`, mermaid, KaTeX | Bundled preview assets |
| `syntax_help.rs`, `syntax_cli.rs`, `catalog/` | Markdown Syntax helper |
| MIME `text/markdown`, desktop Actions view/edit/split | Document-handler contract |
| `build-aux/certify.py` | This repo’s Domain A/B compile certificate |
| `kit/` | Portable law, not an app template |

Copy those only if the new app is another Markdown Editor.

---

## Daily uninstalled run

Uninstalled is the daily test surface. The wrapper preserves:

- `meson.add_devenv` so `XDG_DATA_DIRS` sees `data/` and `GSETTINGS_SCHEMA_DIR` sees the compiled schema  
- `settings::prepare_schema()` so `cargo run` still finds GSettings when Meson devenv is absent  
- No `gnome.post_install` in Meson (a user `PKG_CONFIG_SYSROOT_DIR` rewrites `gio-2.0.pc` and breaks compile; installed caches are dpkg triggers)

```bash
./build-aux/run-dev.sh
```

---

## Debian packaging

The extracted [tree/packaging/debian/](tree/packaging/debian/) is a **vendor binary** skeleton (`packaging/debian/`, not repo-root `debian/`). Toolkit libraries stay Debian Depends. When the deliverable is an installable `.deb`, Debian Policy and FHS apply; see [debian-application-policy.md](../resources/debian-application-policy.md) and [debian-os-policy.md](../resources/debian-os-policy.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Initial extract from Markdown Editor application wrapper; Git Manager retargets related paths to this repo |
