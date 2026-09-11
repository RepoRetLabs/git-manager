---
title: "src/ (git-manager)"
description: Directory index of programming source under src/ (app, git, github, worktree, preview, tools, library, build, nautilus). Open when adding a segment or module.
version: "1.0.0"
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
last_updated: "2026-09-10"
---

# src/ (git-manager)

Programming source home ([files.md](../kit/rules/files.md)). `src/build/` and `src/nautilus/` are not Cargo `mod`s.

| Path | Function |
|------|----------|
| `main.rs` | AdwApplication entry; `git-mgr` binary |
| `app/` | Identity, chrome, settings, theme, window shell (`window/` noun leaves) |
| `git/` | Local git2 walk, status, restore, commit, conflicts |
| `github/` | Device-flow Sign in, REST/GraphQL, libsecret |
| `worktree/` | Jailed file tree and single-pane editor |
| `preview/` | Before/After SourceView, markdown widgets, line gutter |
| `tools/` | Tools overlay, VTE tabs, slide layout |
| `library/` | Projects-folder listing, recents, clone dest |
| `build/` | `cargo.sh`, `certify.py`, `run-dev.sh` |
| `nautilus/` | Optional GNOME Files extension source |
