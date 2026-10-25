---
title: "git-manager — as-built src map"
description: Current src/<segment>/<module> layout after org-v1 (window/ leaves; github and editor still oversized). Open before adding or splitting a source path; not a git mv log.
version: "1.1.33"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./continuity.md
  - ../plan/archive/quality-v1/OOO.md
  - ../../kit/rules/files.md
  - ../../kit/rules/architecture.md
last_updated: "2026-10-24"
---

# git-manager — as-built src map

Living destinations under `src/`. Law: [files.md](../../kit/rules/files.md) (`src/<segment>/<module>`). Overlay: [architecture.md](../../kit/rules/architecture.md#this-repository). Continuity: [continuity.md](./continuity.md).

**Cargo:** package at repo root; `[[bin]]` `git-mgr` `path = src/main.rs`. `src/build/` and `src/nautilus/` are **not** Cargo `mod`s.

**Not source:** `data/`, `packaging/linux/debian/deb13/`, `kit/`, `docs/`. Archaeology of `crates/` / `build-aux/` / `extensions/`: [archive/org-v1](../plan/archive/org-v1/).

Every navigable directory under `src/` has a directory-index `README.md` (quality-v1).

## Programming source

| Path | Role |
|------|------|
| `src/main.rs` | AdwApplication entry |
| `src/host/linux/common/jobs/` | Keyed background jobs. The same key cancels the older job. Results return on the GTK main thread |
| `src/app/identity.rs` | Lockstep application ID |
| `src/app/about.rs` | About dialog |
| `src/app/chrome.rs` | Tooltips, accels, shortcuts overlay (Files/GitHub/History tabs) |
| `src/app/settings.rs` | GSettings + uninstalled schema |
| `src/app/preferences.rs` | Preferences dialog |
| `src/app/theme.rs` | Light / follow / dark |
| `src/app/window/` | `tree_empty_copy`, `history_empty_copy`, `show_commit_tab`, `hold_dirty_files_tab`, `clear_version_chrome`, `show_media_page`, `leave_center_and_account`, `show_conflicts_tab`, `clone_panel`, `staged_chooser` |
| `src/git/` | align, resolve, walk, status, staged_set, staged_choice, commit, mgr_commit, conflict, discard, file_restore, hunk, stash, remote, reset, restore |
| `src/github/` | OAuth, secret, repo list, About cache, pull, issue, clone, chrome leaves |
| `src/pack/` | Zip export: push-parity worktree, sanitized `.git/`, forced `.git-mgr/data/**`, atomic temp rename |
| `src/worktree/workdir.rs` | Jailed tree writes (skips `.git` and `.git-mgr`) |
| `src/worktree/mgr.rs` | Reserved worktree `.git-mgr` name and root path |
| `src/worktree/clone_record.rs` | `.git-mgr/data/clone.json` schema, `0600` atomic write, `CloneState`, detach/restore mutators, and pull-update log |
| `src/worktree/clone_refresh.rs` | Linked-clone Pull metadata refresh (5 s `GET /repos/{owner}/{repo}`), merge-commit fold or fallback commit, and staged-overlap detection |
| `src/worktree/push_guard.rs` | Linked-clone push refusal (`check_push_allowed`, `check_remote`: blocks all remotes while `linked: true` and blocks the original `source` remote after Detach) |
| `src/host/linux/common/worktree/editor.rs` | Files editor, jailed Save and Discard. `show_work_page` shows the work page. Empty state uses `set_empty_copy` |
| `src/worktree/policy.rs` | GTK-free dirty/leave/replace helpers; markdown-link Back stack |
| `src/worktree/pins.rs` | Worklist pin file. GTK-free |
| `src/worktree/review_model.rs` | Tracking review lists, row cap, and Select all skips |
| `src/host/linux/common/worktree/tracking_review.rs` | Tracking review dialog |
| `src/markdown/split.rs` | Markdown Viewer, Split, and Editor layout |
| `src/markdown/preview.rs` | Markdown preview widgets. A remote image is not loaded |
| `src/markdown/yaml_view.rs` | Collapsible YAML front matter in the preview |
| `src/markdown/printer.rs` | System print dialog for the open Markdown file |
| `src/markdown/helper.rs` | Editor header helper |
| `src/markdown/link_panel.rs` | Link Helper popover |
| `src/markdown/index.rs` | Markdown heading index |
| `src/markdown/link_review.rs` | Markdown link review. Copy stays in the app. Open goes through preview safety |
| `src/markdown/scroll.rs` | GTK-free Split `ScrollAnchor` formula |
| `src/worktree/scroll_sync.rs` | Re-export of that formula. No function body |
| `src/worktree/scroll_gate.rs` | GTK-free Editor scroll 16ms coalesce |
| `src/host/linux/common/worktree/editor_scroll.rs` | SourceView heading-span sample/apply |
| `src/host/linux/common/worktree/preview_scroll.rs` | Preview heading Y cache and apply |
| `src/preview/markdown.rs` | pulldown-cmark IR (not WebKit) |
| `src/preview/registry.rs` | Preview registry and host. Raster, SVG, PDF, read-only Markdown, text, and a binary fallback mount through one table |
| `src/preview/previewers/markdown.rs` | Read-only Markdown row. Painting stays in the editor preview |
| `src/preview/previewers/text.rs` | Read-only text row. Editing, undo, and scroll stay in the editor |
| `src/preview/previewers/binary.rs` | Binary fallback. It matches nothing. `binary_message` is the display-path sentence |
| `src/preview/previewers/raster.rs` | Raster preview. Pixels decode off the window, one job per slot. A file past the cap shows the too-large page |
| `src/preview/svg_raster.rs` | SVG resvg raster. External references are refused before parse and are not fetched |
| `src/host/linux/common/preview/svg.rs` | SVG preview widget. One raster job per preview slot |
| `src/preview/previewers/pdf.rs` | PDF preview state. The sharp worker, the open measure, and link review live here |
| `src/preview/previewers/pdf/sharp.rs` | PDF sharp draw. One keyed job per page. The generation is the zoom |
| `src/preview/previewers/pdf/measure.rs` | PDF open measure and the read-fail cap |
| `src/preview/previewers/pdf/links.rs` | PDF link rectangles and the review pop-up |
| `src/preview/preview_view.rs` | Before/After view |
| `src/preview/line_gutter.rs` | Collapsed-row gutter |
| `src/tools/pane.rs` | Tools overlay model. No GTK |
| `src/tools/task_notice.rs` | Task-complete notice text and the path-done dot |
| `src/host/linux/common/tools/process.rs` | PTY foreground busy (`/proc` and `TIOCGPGRP`) |
| `src/host/linux/common/tools/terminal.rs` | VTE PTY |
| `src/host/linux/common/tools/slide.rs` | Shared overlay clip/translate layout and spring (Preview, chrome, Index row) |
| `src/spell/check.rs` | Spell checker. Byte spans and suggestions. No widgets |
| `src/host/linux/common/spell/` | Enchant broker and text-view spell tags |
| `src/host/linux/common/library/` | GSettings recent paths, desktop trash, and the archive identity cache directory |
| `src/library/mod.rs` | Projects-folder list |
| `src/library/clone_url.rs` | Public GitHub URL parsing, normalization, and collision destination suffixing |
| `src/library/clone_queue.rs` | Shared clone progress area and FIFO queue state |
| `src/library/clone_batch.rs` | Serial FIFO clone batch runner shared across panel, catalog, and archive clones |
| `src/library/recents.rs` | Recent-path merge, basename, and display label |
| `src/build/cargo.sh` | Meson cargo wrapper |
| `src/build/certify.py` | Pre/post certificates |
| `src/build/run-dev.sh` | Uninstalled run |
| `src/nautilus/git_manager_nautilus.py` | Optional Files extension |

`src/README.md` indexes segments. Child READMEs index files in that folder.

## Tooling paths

| Tool | Path |
|------|------|
| Meson cargo | `src/build/cargo.sh` |
| Developer run | `./src/build/run-dev.sh` |
| Certify | `src/build/certify.py` |
| pylint | `src/nautilus/git_manager_nautilus.py` |
| bandit | `-r src/nautilus` |
| Debian nautilus install | copy from `src/nautilus/` |

## Gone (do not recreate as source homes)

`crates/`, `build-aux/`, `extensions/` — removed in org-v1 P3.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.33 | Debian packaging is not source. It lives at `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.1.32 | Tools VTE, slide, and the busy probe are Linux host leaves. Notice text and the spell checker stay core (2026-10-24) |
| 1.1.31 | Job runner, GSettings recents, desktop trash, and the identity cache directory are Linux host leaves (2026-10-24) |
| 1.1.30 | Files editor and scroll apply are Linux host leaves. Review lists and pin rules stay in `src/worktree/` (2026-10-24) |
| 1.1.29 | SVG raster stays in `src/preview/svg_raster.rs`. The widget mount is `src/host/linux/common/preview/svg.rs` (2026-10-24) |
| 1.1.28 | Split scroll formula lives in `src/markdown/scroll.rs`. `src/worktree/scroll_sync.rs` re-exports it (2026-10-20) |
| 1.1.27 | Add `clone_record.rs`, `clone_refresh.rs`, `push_guard.rs`, `clone_url.rs`, `clone_queue.rs`, `clone_batch.rs`, `clone_panel.rs`, `staged_set.rs`, `staged_choice.rs`, `mgr_commit.rs`, and `staged_chooser.rs` (2026-10-14) |
| 1.1.26 | Markdown image cap and header check. Media, work, Center, and conflict switches each have one helper (2026-10-12) |
| 1.1.25 | Files and History empty copy, and the tab-switch helpers (2026-10-12) |
| 1.1.24 | Empty-page copy, the binary sentence, and the binary page switch (2026-10-12) |
| 1.1.23 | Text, read-only Markdown, the binary fallback, and the Markdown link review (2026-10-12) |
| 1.1.22 | `src/preview/previewers/pdf/sharp.rs` draws one page per keyed job. The generation is the zoom (2026-10-12) |
| 1.1.21 | `src/preview/previewers/pdf.rs` owns PDF state, the sharp worker, the measure, and link review (2026-10-12) |
| 1.1.20 | `src/preview/previewers/svg.rs` rasterizes SVG pictures off the window (2026-10-12) |
| 1.1.19 | `src/preview/previewers/raster.rs` decodes raster pixels off the window (2026-10-12) |
| 1.1.18 | `src/preview/registry.rs` preview host for raster, SVG, PDF, and read-only Markdown (2026-10-12) |
| 1.1.16 | `src/pack/` zip export engine (2026-10-05) |
| 1.1.15 | chrome.rs Files/GitHub/History tab accels (2026-09-19) |
| 1.1.14 | `mgr.rs` + GitHub About cache leaf (2026-09-19) |
| 1.1.13 | `policy.rs` markdown-link Back stack (2026-09-18) |
| 1.1.12 | `window/hunk_nav.rs` opt-in GitHub hunk staging nav (2026-09-16) |
| 1.1.11 | `src/git/file_restore.rs` copy blob at commit onto worktree (2026-09-13) |
| 1.1.10 | `src/git/reset.rs` soft undo last unpublished commit (2026-09-13) |
| 1.1.9 | `src/git/stash.rs` git2 stash save/list/pop/drop (2026-09-13) |
| 1.1.8 | `src/git/hunk.rs` git2 hunk stage/unstage/discard (2026-09-13) |
| 1.1.7 | `src/git/discard.rs` unstaged worktree restore (2026-09-13) |
| 1.1.5 | `tools/slide.rs` span-row remainder (Index + Preview) (2026-09-11) |
| 1.1.4 | `tools/slide.rs` shared overlay layout (2026-09-11) |
| 1.1.3 | `md_index` heading Index (md-v3 S5) (2026-09-11) |
| 1.1.2 | `editor_scroll` / `preview_scroll` Split adapters (md-v3 S3) (2026-09-11) |
| 1.1.1 | `scroll_sync` / `scroll_gate` worktree leaves (md-v3 S1) (2026-09-11) |
| 1.1.0 | As-built after org-v1; `window/` leaves; no live `crates/` destinations (2026-09-11) |
| 1.0.0 | Frozen P3 destination table |
