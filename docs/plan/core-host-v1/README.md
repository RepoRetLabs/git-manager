---
title: "core-host-v1 placement map"
description: "Placement map, rewire order, and the audit of which leaves must split. Phases stay open. No source moves."
version: "1.2.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../WORKBOARD.md
  - ../../research/core-host-architecture/README.md
  - ../../research/core-host-architecture/map.md
  - ../../../kit/rules/architecture.md
  - ../../../kit/rules/files.md
last_updated: "2026-10-24"
---

# core-host-v1 placement map

High-level remap of current trees onto core, Linux host, payload, and the separate Nautilus package. No source moves.

**Related:** [WORKBOARD](../../WORKBOARD.md) · [core-host-architecture](../../research/core-host-architecture/README.md) · [target trees](../../research/core-host-architecture/map.md) · [architecture](../../../kit/rules/architecture.md) · [files](../../../kit/rules/files.md)

**Program:** `core-host-v1` on [docs/WORKBOARD.md](../../WORKBOARD.md).  
**Move now:** no. `p3-fence` through `p11-payload` are `open` and none is `active`.

## Rewire order

The live status table is the board. This list matches those phase IDs.

| Phase | Order |
|-------|--------|
| `p3-fence` | Check `src/git/`, `src/pack/`, and markdown IR for GTK, Adwaita, SourceView, VTE, libsecret, and gio settings or trash |
| `p4-markdown` | Move whole GTK markdown leaves to `src/host/linux/common/markdown/`. No markdown leaf needs a split |
| `p5-github` | Split adapters out of `secret.rs`, `oauth.rs`, `clone_url.rs`, and `chrome.rs`. Device-flow and `TokenStore` stay core |
| `p6-preview` | Split `safety.rs`, `pdf.rs`, `paint.rs`, and `previewers/svg.rs`. Other preview widgets move whole |
| `p7-worktree` | Promote host-free leaves. Split `excludes.rs` and `tracking_review.rs`. `editor.rs` moves whole later to `host/linux/common` |
| `p8-library-jobs` | Split `recents.rs`, `archive_write.rs`, and `identity_cache.rs`. Jobs stay a Linux host runner until a host-free runner exists |
| `p9-app-shell` | Keep core-shaped facts. Split `sync_chain.rs`, `files_changes.rs`, `library_picker.rs`, and `github_home.rs` on job. `files_tree.rs` moves whole |
| `p10-host-rest` | Tools go to `host/linux/common/tools/`. Split `process.rs`. Spell: `check.rs` stays core; `broker.rs` and `bind.rs` move |
| `p11-payload` | Rename to `packaging/linux/debian/deb13/`. Host code stays `linux/common`. Desktop, metainfo, man, and icon install are payload |

Do not relocate `src/app/` as a block. Do not split a leaf on line count alone. Do not start `p4-markdown` while it still needs `link_panel.rs` and parked `m5` is unfinished. Do not empty-scaffold `src/host/windows` or `src/host/macos`.

The leaf-level split list is [splits.md](./splits.md). The fidelity check against the research pack is [audit.md](./audit.md).

## Files

| File | Function |
|------|----------|
| [README.md](./README.md) | Placement clusters and the rewire order |
| [audit.md](./audit.md) | Where `p3`–`p11` match the architecture pack, and the doc fixes applied |
| [splits.md](./splits.md) | Leaves that must be split into a core half and a Linux host half |

## Current `src/` segments

`app`, `build`, `git`, `github`, `jobs`, `library`, `markdown`, `nautilus`, `pack`, `preview`, `spell`, `tools`, `worktree`, plus `main.rs`.

## Placement

| Current cluster | Target | Why |
|-----------------|--------|-----|
| `src/git/` | Core | Host-free Git operations |
| `src/github/` models, traits, `panel.rs` | Core | Facts and `TokenStore`; panel is not widgets |
| `src/github/secret.rs`, `oauth.rs`, `clone_url.rs`, `chrome.rs` | Linux host services | libsecret, libsoup, GSettings mixed with protocol |
| `src/library/` most leaves | Core | Catalog and queue facts |
| `src/library/recents.rs`, `archive_write.rs` | Linux host (`settings` / `fs`) | GSettings and gio trash |
| `src/markdown/` widget-free leaves | Core | IR, marks, lists, links, paths, print model, scroll math |
| `src/markdown/` GTK leaves | `host/linux/common/markdown/` | Preview, helper, link panel, printer dialog, split, index |
| `src/worktree/` GTK-free leaves | Core | Jail, ignore, clone record, policy |
| `src/worktree/` GTK leaves | Linux host UI | Editor, dialogs, tracking review |
| `src/app/` | Linux host UI | Window shell. A few leaves (`identity`, `sync_chain`, `repo_facts`, `card_menu_gate`) are core-shaped and still live here |
| `src/preview/` parsers and caps | Core | Fit math, kind caps, PDF link parse |
| `src/preview/` widgets; `safety.rs` | Linux host (split `safety.rs`) | Mounts plus `UriLauncher` beside jail rules |
| `src/tools/` | Linux host | VTE and Unix busy probe |
| `src/jobs/` | Core only after a glib split | Today the runner is glib |
| `src/spell/` | Linux host | Enchant plus text tags |
| `src/pack/` | Core | Zip membership; not Debian packaging |
| `src/build/` | Payload | Certify and dev launchers |
| `src/nautilus/` | Separate package | Join at Files Open |
| `src/main.rs` | Linux host entry | Adwaita application |
| `packaging/linux/debian/deb13/` | Payload `deb13` | Debian recipe. Was `packaging/debian/` |
| `data/` schema, CSS, sourceview xml | Linux host assets | GSettings and widget styling |
| `data/` desktop, metainfo, man, meson icons install | Payload | `.deb` install set |
| `certification/` | Payload | ELF certify for this channel |

## Markdown cut (visible today)

**Core (no `use gtk`):** `front_matter`, `insert`, `links`, `lists`, `marks`, `paths`, `print`, `scroll`, `syntax`, `tasks`, and their tests.

**Linux host:** `helper`, `index`, `link_panel`, `link_review`, `preview`, `printer`, `split`, `yaml_view`, and their tests.

## Hard mixes (do not split on size alone)

| Lines (approx.) | Path | Audit verdict |
|----------------:|------|-----|
| 11565 | `src/worktree/editor.rs` | Move whole. `policy.rs` and `pins.rs` are already separate `#[path]` children |
| 9106 | `src/app/window/files_tree.rs` | Move whole. Ignore stays in `IgnoreSet` |
| 7983 | `src/app/window/library_picker.rs` | Split. Sort and path facts stay core |
| 6427 | `src/app/window/files_changes.rs` | Split. Section policy stays core |
| 3820 | `src/app/window/github_home.rs` | Split. `github_repo_for_path` stays core |

The full split list is [splits.md](./splits.md). `src/jobs/mod.rs` moves whole. It is not a split.

## Rust names

Directories may be kebab. Rust leaves stay **snake_case** (`link_review.rs`). Verbs are functions. See [structure.md](../../research/core-host-architecture/structure.md).

## Not in this annex

Code moves, empty `src/host/windows` or `src/host/macos`, kit baseline replacement with upstream RULES 3.5, and the `md-modular-v1` Link Helper phase (parked on the board).

## Document history

| Version | Notes |
|---------|--------|
| 1.2.0 | Audit versus the architecture pack. Split list recorded. Phase lines corrected. No source moves (2026-10-24) |
| 1.1.0 | Rewire order `p3-fence` through `p11-payload` recorded. Still no source moves (2026-10-24) |
| 1.0.0 | High-level placement from the tree survey (2026-10-24) |
