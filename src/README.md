---
title: "src/ (git-manager)"
description: Directory index of programming source under src/ (one README per navigable child). Open when adding a segment or module.
version: "1.1.16"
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
last_updated: "2026-10-20"
---

# src/ (git-manager)

Programming source home ([files.md](../kit/rules/files.md)). Every navigable directory here has a directory-index `README.md` (quality-v1). `src/build/` and `src/nautilus/` are not Cargo `mod`s.

**Related:** [files.md](../kit/rules/files.md) · [architecture.md](../kit/rules/architecture.md) · [src-map](../docs/project_build/src-map.md) · [WORKBOARD.md](../docs/WORKBOARD.md)

## Files

| File | Function |
|------|----------|
| `main.rs` | AdwApplication entry; `git-mgr` binary (`HANDLES_OPEN`) |
| [jobs/](./jobs/README.md) | Keyed background jobs. The same key cancels the older job. Sync tracking's compare and quiet probe use it |
| [app/](./app/README.md) | Identity, chrome, settings, theme, window shell |
| [git/](./git/README.md) | Local git2 walk, status, restore, commit, conflicts, discard, hunk, stash, reset, fetch/push |
| [github/](./github/README.md) | Device-flow Sign in, REST/GraphQL, libsecret |
| [worktree/](./worktree/README.md) | Jailed file tree and single-pane Files editor |
| [preview/](./preview/README.md) | Before/After SourceView, safety opener and jail, media kind, preview registry and host, raster and SVG preview off the window, PDF preview state, markdown re-export, line gutter |
| [markdown/](./markdown/README.md) | List continuation, caret inserts, asterisk marks, link text, task-marker flips, the GTK-free intermediate form, and the split scroll formula. Paint stays in the Files preview |
| [spell/](./spell/README.md) | Operating-system spell check for editable text. A missing dictionary does not block editing |
| [tools/](./tools/README.md) | Tools overlay, VTE tabs, slide layout |
| [library/](./library/README.md) | Projects-folder listing, recents, clone dest |
| [pack/](./pack/README.md) | Zip export engine (membership, sanitized `.git/`, atomic write) |
| [build/](./build/README.md) | `cargo.sh`, `certify.py`, `run-dev.sh` (verb scripts allowed) |
| [nautilus/](./nautilus/README.md) | Optional GNOME Files extension source |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../kit/rules/files.md). New navigable dirs get a directory-index `README.md` in the same change set.
