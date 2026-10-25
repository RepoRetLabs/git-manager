---
title: "src/ (git-manager)"
description: Directory index of programming source under src/ (one README per navigable child). Open when adding a segment or module.
version: "1.1.24"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../kit/rules/files.md
  - ../kit/rules/architecture.md
  - ../docs/project_build/src-map.md
  - ../docs/WORKBOARD.md
last_updated: "2026-10-24"
---

# src/ (git-manager)

Programming source home ([files.md](../kit/rules/files.md)). Every navigable directory here has a directory-index `README.md` (quality-v1). `src/build/` and `src/nautilus/` are not Cargo `mod`s.

**Related:** [files.md](../kit/rules/files.md) · [architecture.md](../kit/rules/architecture.md) · [src-map](../docs/project_build/src-map.md) · [WORKBOARD.md](../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `main.rs` | AdwApplication entry; `git-mgr` binary (`HANDLES_OPEN`) |
| [app/](./app/README.md) | Identity, chrome, settings, theme, window shell |
| [git/](./git/README.md) | Local git2 walk, status, restore, commit, conflicts, discard, hunk, stash, reset, fetch/push |
| [github/](./github/README.md) | Device-flow Sign in, REST/GraphQL, libsecret |
| [host/](./host/README.md) | Linux host. Markdown GTK views, GitHub adapters, preview launch, the Files tree and editor, library settings and trash, the job runner, Tools, and spell tags |
| [worktree/](./worktree/README.md) | Jailed file tree, ignore rules, and GTK-free editor policy |
| [preview/](./preview/README.md) | Before/After SourceView, jail and SVG checks, media kind, preview registry, raster and SVG decode, PDF hayro raster, markdown re-export, line gutter |
| [markdown/](./markdown/README.md) | Widget-free Markdown text: marks, lists, links, paths, print items, tasks, and scroll math |
| [spell/](./spell/README.md) | Spell checker. Enchant and text-view tags are the Linux host |
| [tools/](./tools/README.md) | Tools pane model and task-complete notice text. VTE, slide, and the busy probe are the Linux host |
| [library/](./library/README.md) | Projects-folder listing, recents, clone dest |
| [pack/](./pack/README.md) | Zip export engine (membership, sanitized `.git/`, atomic write) |
| [build/](./build/README.md) | `cargo.sh`, `certify.py`, `run-dev.sh` (verb scripts allowed) |
| [nautilus/](./nautilus/README.md) | Optional GNOME Files extension source |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../kit/rules/files.md). New navigable dirs get a directory-index `README.md` in the same change set.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.24 | Tools busy probe, VTE, and slide, plus Enchant and spell tags, are indexed under `host/` (2026-10-24) |
| 1.1.23 | Linux host also indexes the Files tree under `host/linux/common/ui/` (2026-10-24) |
| 1.1.22 | Job runner and library host adapters are indexed under `host/`. `jobs/` is no longer a segment (2026-10-24) |
| 1.1.21 | Linux host also indexes the Files editor, excludes watch, and tracking review (2026-10-24) |
| 1.1.20 | Linux host also indexes preview launch, texture upload, and the SVG widget (2026-10-24) |
| 1.1.19 | Linux host also indexes GitHub libsecret, libsoup, and GSettings adapters (2026-10-24) |
| 1.1.18 | `host/` indexes the Linux tree. `markdown/` keeps widget-free text (2026-10-24) |
