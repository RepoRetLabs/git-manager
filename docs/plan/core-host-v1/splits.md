---
title: "core-host-v1 leaves to split"
description: "Product leaves that mix a core job and a Linux host job. Each row names the two halves. Files that only move or stay are not listed."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ./audit.md
  - ../../WORKBOARD.md
  - ../../research/core-host-architecture/layers.md
  - ../../research/core-host-architecture/structure.md
last_updated: "2026-10-24"
---

# core-host-v1 leaves to split

Product leaves that mix a core job and a Linux host job. Each row names the two halves. Files that only move or stay are not listed.

**Related:** [annex](./README.md) · [audit](./audit.md) · [WORKBOARD](../../WORKBOARD.md) · [layers](../../research/core-host-architecture/layers.md) · [structure](../../research/core-host-architecture/structure.md)

A split is required when one `.rs` file contains two jobs. Length is not a reason. No file below has been split yet.

## p5-github

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/github/secret.rs` | `MemoryTokenStore` and the token JSON codec | `LibsecretTokenStore` |
| `src/github/oauth.rs` | `GitHubClient` and the form and JSON parsers | `Soup3Transport` |
| `src/github/clone_url.rs` | `parse_clone_url`, `AnonymousLookup`, `check_public` | `AnonymousSoup3Lookup` |
| `src/github/chrome.rs` | Copy, allow-rules, and URL checks | `effective_client_id` and `sign_out_session` (`gio::Settings`) |
| `src/github/tests.rs` | Protocol tests (`MemoryTokenStore`, `MockTransport`) | Tests that construct the soup or libsecret adapters |

`TokenStore` and the device-flow types stay in `src/github/mod.rs`.

## p6-preview

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/preview/safety.rs` | Scheme deny, jail, SVG script and handler checks | `launch.rs`: `UriLauncher` and `gio::File` |
| `src/preview/pdf.rs` | `OpenMeasure`, `PageRaster`, hayro raster | `pdf_texture.rs`: `gdk::MemoryTexture` upload |
| `src/preview/paint.rs` | `decode.rs`: header, RGBA, SVG icon decode | `paint.rs`: `gtk::Picture` and texture upload |
| `src/preview/previewers/svg.rs` | `svg_raster.rs`: resvg raster | `svg.rs`: `SvgPreviewer` widget mount |

## p7-worktree

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/worktree/excludes.rs` | Read rules and `git config` lookup | `excludes_watch.rs`: `gio::FileMonitor` |
| `src/worktree/tracking_review.rs` | `review_model.rs`: `ReviewModel` and `from_plan` | `ReviewDialog` and Adwaita rows |

`editor.rs` is one host job. It moves whole. `policy.rs` and `pins.rs` are already GTK-free `#[path]` children and become real core modules. They are not splits.

## p8-library-jobs

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/library/recents.rs` | `merge_recent`, `basename_label`, `display_path` | `load` and `remember` (`gio::Settings`) |
| `src/library/archive_write.rs` | Zip and close policy | `trash_path` (`gio::File::trash`) |
| `src/library/identity_cache.rs` | Key, cap, and zip read | `platform_identity_cache_dir` (`glib::user_cache_dir`) |

`src/jobs/mod.rs` is one GTK-thread job. It moves to the Linux host. It is not a split.

## p9-app-shell

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/app/window/sync_chain.rs` | `AfterPull`, `after_pull`, `SyncToast` | `fresh_plan`, `start_pull_push`, `push_after_pull` |
| `src/app/window/files_changes.rs` | `github_sync_graph`, section and composer policy | Pane widgets and `run_with_github_https_auth` |
| `src/app/window/library_picker.rs` | Sort, path identity, and publish-for-open facts | Picker widgets and secret or soup construction |
| `src/app/window/github_home.rs` | `github_repo_for_path` | Home pane and secret or soup construction |

`files_tree.rs` calls `IgnoreSet` and does not reimplement ignore. It moves whole.

## p10-host-rest

| Leaf | Core half | Linux host half |
|------|-----------|-----------------|
| `src/tools/process.rs` | `task_notice.rs`: notice text and path-done dot | `/proc` and `TIOCGPGRP` busy probe |

`src/spell/check.rs` stays core. `broker.rs` (Enchant) and `bind.rs` (text tags) move whole. `src/tools/pane.rs` stays core. `terminal.rs` and `slide.rs` move whole to `src/host/linux/common/tools/`.

## Not splits

Markdown GTK leaves (`helper`, `index`, `link_panel`, `link_review`, `preview`, `printer`, `split`, `yaml_view`) move whole to `src/host/linux/common/markdown/`. Widget-free markdown leaves stay. `src/git/` and `src/pack/` stay core. `src/nautilus/` stays a separate package. `src/main.rs` moves whole as the Linux host entry. Desktop, metainfo, man, and the installed icon tree are payload under `p11-payload`, not splits.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Split list from the three read-only audits. No source moves (2026-10-24) |
