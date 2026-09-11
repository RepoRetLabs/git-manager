---
title: "git-manager — src destination map"
description: Frozen today-to-src path table for org-v1 P3 (Cargo at repo root, meson/certify/pylint successors). Not a git mv log and not L4.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./continuity.md
  - ../plan/archive/org-v1/OOO.md
  - ../../kit/rules/files.md
  - ../../kit/rules/architecture.md
last_updated: "2026-09-10"
---

# git-manager — src destination map

Frozen destinations for **P3**. Law: [files.md](../../kit/rules/files.md) (`src/<segment>/<module>`). Overlay: [architecture.md](../../kit/rules/architecture.md#this-repository).

**Cargo (P3):** drop workspace member `crates/app`. Package at repo root; `[[bin]]` `git-mgr` `path = src/main.rs`. `src/build/` and `src/nautilus/` are **not** `mod`s.

**Not moved:** `data/`, `packaging/debian/` (including `build-deb.sh`), `kit/`, `docs/`, `meson.build` (update the `cargo.sh` path only).

## Programming source

| Today | After P3 | P4 (noun leaves; optional) |
|-------|----------|----------------------------|
| `crates/app/src/main.rs` | `src/main.rs` | stay thin |
| `crates/app/src/identity.rs` | `src/app/identity.rs` | — |
| `crates/app/src/about.rs` | `src/app/about.rs` | — |
| `crates/app/src/chrome.rs` | `src/app/chrome.rs` | — |
| `crates/app/src/window.rs` | `src/app/window.rs` (still whole) | picker, sidebar, composer, shell |
| `crates/app/src/settings.rs` | `src/app/settings.rs` | — |
| `crates/app/src/preferences.rs` | `src/app/preferences.rs` | — |
| `crates/app/src/theme.rs` | `src/app/theme.rs` | — |
| `crates/app/src/git.rs` | `src/git/mod.rs` | walk, status, restore, commit, conflict if still oversized |
| `crates/app/src/github.rs` | `src/github/mod.rs` | oauth, repos, pull, issue if still oversized |
| `crates/app/src/workdir.rs` | `src/worktree/workdir.rs` | — |
| `crates/app/src/editor.rs` | `src/worktree/editor.rs` | split if still oversized |
| `crates/app/src/markdown.rs` | `src/preview/markdown.rs` | parser vs widgets if needed |
| `crates/app/src/preview_view.rs` | `src/preview/preview_view.rs` | — |
| `crates/app/src/line_gutter.rs` | `src/preview/line_gutter.rs` | — |
| `crates/app/src/pane.rs` | `src/tools/pane.rs` | — |
| `crates/app/src/terminal.rs` | `src/tools/terminal.rs` | — |
| `crates/app/src/slide.rs` | `src/tools/slide.rs` | — |
| `crates/app/src/library.rs` | `src/library/mod.rs` | — |
| `crates/app/src/recents.rs` | `src/library/recents.rs` | — |
| `crates/app/Cargo.toml` | merge into root `Cargo.toml`; delete crate | — |
| `build-aux/cargo.sh` | `src/build/cargo.sh` | — |
| `build-aux/certify.py` | `src/build/certify.py` | — |
| `build-aux/run-dev.sh` | `src/build/run-dev.sh` | — |
| `extensions/nautilus/git_manager_nautilus.py` | `src/nautilus/git_manager_nautilus.py` | — |
| `extensions/nautilus/README.md` | `src/nautilus/README.md` | — |

`src/README.md` (directory index) ships in the **same change set** as creating `src/` segments. `src/app/mod.rs`, `src/worktree/mod.rs`, `src/preview/mod.rs`, `src/tools/mod.rs`, `src/library/mod.rs` are implied by the leaves (P3).

## Tooling paths after P3

| Tool | Successor |
|------|-----------|
| Meson `find_program('build-aux/cargo.sh')` | `src/build/cargo.sh` |
| `./build-aux/run-dev.sh` | `./src/build/run-dev.sh` |
| `build-aux/certify.py` | `src/build/certify.py` |
| pylint `extensions/nautilus/git_manager_nautilus.py` | `src/nautilus/git_manager_nautilus.py` |
| bandit `-r extensions/nautilus` | `-r src/nautilus` |
| Debian nautilus install source | copy from `src/nautilus/` |
| Inventory notes in `kit/RULES.md` | same command strings with new paths |

## Empty after P3 (remove or pointer README)

| Path | Action |
|------|--------|
| `crates/` | remove after Cargo merge |
| `build-aux/` | remove after meson/certify/run-dev point at `src/build/` |
| `extensions/` | remove after nautilus source and README live under `src/nautilus/` |
