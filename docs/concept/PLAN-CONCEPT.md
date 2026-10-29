---
title: "Git Manager — architecture"
description: Shipped GTK 4 stack, window layout (Files | GitHub | History), and Debian/Cargo dependencies. Not CLI-GUIDE and not SECURITY.
version: "1.2.11"
status: current
audience:
  - developers
  - ai-agents
doc_type: concept
related:
  - ../../README.md
  - ../../CLI-GUIDE.md
  - ../../SECURITY.md
  - ../../kit/RULES.md
  - ../WORKBOARD.md
  - ./branch-sessions.md
  - ../research/archive/windows-port.md
last_updated: "2026-10-24"
---

# Git Manager — architecture

Shipped native GNOME Git Manager on Debian 13: one GTK 4 + libadwaita process, distro libgit2, no WebKit. In-app verbs: [CLI-GUIDE.md](../../CLI-GUIDE.md). Trust: [SECURITY.md](../../SECURITY.md). Live work: [WORKBOARD.md](../WORKBOARD.md).

**Related:** [README](../../README.md) · [CLI-GUIDE](../../CLI-GUIDE.md) · [SECURITY](../../SECURITY.md) · [RULES](../../kit/RULES.md)

---

## 1. Stack

| Layer | Choice |
|-------|--------|
| Language | Rust (`src/`, binary `git-mgr`) |
| UI | GTK 4 + libadwaita (`gtk` 0.11 `v4_18`, `adw` 0.9 `v1_7`) |
| Diff / editor | GtkSourceView 5 (`sourceview5` `v5_16`) |
| Terminal | VTE GTK 4 (`vte4` `v0_80`) |
| Git | Distro libgit2 via `git2` 0.20.2 (`LIBGIT2_NO_VENDOR=1`); `auth-git2` for explicit Fetch/Push |
| HTTP | Distro libsoup 3 (`soup3`) for explicit GitHub JSON |
| Secrets | Distro libsecret (`libsecret` 0.9) |
| Markdown IR | `pulldown-cmark` 0.10 (GTK widgets, not WebKit) |

One process (explicit). Optional Nautilus extension is a **separate** package ([architecture overlay](../../kit/rules/architecture.md#this-repository)).

Do not use the crate versions in old notes as a pin — [Cargo.toml](../../Cargo.toml) is the contract.

## 2. Layout

```
┌─────────────────────────────────────────────────────────────┐
│  HeaderBar: F9 sidebar · branch · path (Ctrl+O) · Tools F4  │
│  ┌──────────────┬─────────────────────────────────────────┐ │
│  │ Files        │  Files: Index | Viewer | Editor         │ │
│  │ GitHub       │  GitHub/History: Before | After         │ │
│  │ History      │  Tools overlay (VTE tabs) when open     │ │
│  └──────────────┴─────────────────────────────────────────┘ │
└─────────────────────────────────────────────────────────────┘
```

Sidebar tabs **Files \| GitHub \| History**. Files is the jailed worktree tree (markdown Split can synchronize Editor/Viewer scroll). Files header **Versions** is a Before/After view of this path versus Current; History stays the whole-repo log. GitHub is status/stage/commit. The signed-in account slide-down paints About from `{workdir}/.git-mgr/` then refreshes GitHub off the UI thread. History is the commit list. Switching tabs does not open a socket. `.git-mgr` layout: [git-mgr-dir.md](../project_build/git-mgr-dir.md).

## 3. Build dependencies

```bash
sudo apt install \
  libgtk-4-dev libadwaita-1-dev libgtksourceview-5-dev \
  libvte-2.91-gtk4-dev libgit2-dev libsecret-1-dev libsoup-3.0-dev \
  pkg-config meson ninja-build build-essential
```

Uninstalled: `./src/build/run-dev.sh`. Vendor `.deb`: `./packaging/linux/debian/deb13/build-deb.sh`. Do not compile anything under `docs/` as this product.

## 4. Next

[docs/WORKBOARD.md](../WORKBOARD.md). Do not paste live phase tables here. Archaeology: [docs/plan/archive/](../plan/archive/). Deferred (not shipped): [branch-sessions.md](./branch-sessions.md). Windows as a second payload OS (research only): [windows-port.md](../research/archive/windows-port.md).
