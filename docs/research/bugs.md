---
title: "Git Manager — bugs backlog"
description: Living defect list. Add as found; revisit after Phases 6 and 7. Not kit law.
version: "1.0.6"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./git-manager-feature-enhancement-list.md
  - ./README.md
  - ../WORKBOARD.md
last_updated: "2026-10-07"
---

# Git Manager — bugs backlog

Living list of defects found during use. **Revisit after Phases 6 and 7** (Archive / export, Media viewers). Phase 8 (Bug fix) in the [enhancement list](./git-manager-feature-enhancement-list.md) points here.

Not kit law. No secrets. One row per issue; expand under the table when needed.

## How to add

Tell Tarz (or edit this file): next `BUG-#` ID (never bare `B#`, which Phase 6 uses for slices), short title, where it shows up, expected vs actual, and severity if known (`blocker` / `major` / `minor` / `nit`).

## Open

| ID | Title | Area | Severity | Notes | Found |
|----|-------|------|----------|-------|-------|
| BUG-1 | F2 / rename: select basename only | Files | major | Rename should auto-select the field name (not the extension) so the user can type and press Enter to finish. | 2026-10-05 |
| BUG-2 | Esc closes GitHub Center | GitHub Center | minor | Allow Esc to dismiss / close GitHub Center (Ctrl+Shift+O). | 2026-10-05 |
| BUG-3 | Worklist dropdown clipped over Tools pane | Worklist / Tools | major | With Tools pane open, Worklist (Ctrl+B) dropdown top (file name + clear-all pin) is cut off and does not overlay the Tools pane. | 2026-10-05 |
| BUG-4 | GitHub tab empty-click preview flicker | GitHub / preview | major | Selecting empty space cycles preview between “No local changes” and “Select a file”; harden for a stable empty selection state. | 2026-10-05 |
| BUG-5 | Expand/Collapse all: selection-scoped + freeze guard | Files | major | Expand/Collapse all should expand only the selected directory when one is selected. Guard against freezing when expanding many / thousands of directories. | 2026-10-05 |
| BUG-6 | Ctrl+B then Enter rapid: wrong Worklist navigation | Worklist | major | Rapid Ctrl+B then Enter sometimes fails to navigate to the intended selection. | 2026-10-05 |
| BUG-7 | Scroll lock on selected files | Files / Tools | major | Some files prevent scrolling when selected; can happen with Tools pane open, or after external file update (temporary scroll lock). Cause unknown. | 2026-10-05 |
| BUG-8 | Click-outside to leave Tools pane focus | Tools | major | Deselection while Tools pane is active: clicking outside the terminal/Tools pane should deactivate it so other shortcuts work again. | 2026-10-05 |
| BUG-9 | SVG fixtures/assets carry xmlns/URL attributes | Preview / icons | minor | `src/preview/paint_tests.rs` (and `media_tests.rs`, `worktree/data.rs`, `pack/tests.rs`) embed `xmlns="http://www.w3.org/2000/svg"` and some `href`/`xlink:href` URL strings. All 51 bundled `data/icons/**/*.svg` carry xmlns. Conflicts with icon help (`repository_icon.md`: no xmlns or URL attributes) and SECURITY Untrusted content (no http(s)/file/data/javascript from SVG; external hrefs omitted). Scan (`src/`/`data/`/`tests/`/`kit/`): **(a)** SVG xmlns/URL fixtures+assets **63** hits / **55** files (12 src fixture lines + 51 icons); **(b)** GitHub API/OAuth functional **155** hits / **16** files (expected — `src/github/*` plus window/git helpers); **(c)** kit/doc/comment links **43** hits / **20** files; **(d)** other test/deny URLs **21** hits / **6** files. Fix: strip xmlns/xlink from SVG fixtures and bundled icons; confirm `usvg::Tree::from_data` still parses without xmlns (default Options, no `resources_dir`); add a no-xmlns decode test if missing. Cite SECURITY Untrusted content + `repository_icon.md`. | 2026-10-05 |
| BUG-10 | Release binary embeds build path for GSettings schema lookup | Settings / packaging | major | `src/app/settings.rs:276-295` `schema_search_dirs()` always pushes `concat!(env!("CARGO_MANIFEST_DIR"), "/../../data")`, so release binaries carry `/home/stubb/code/git-manager/../../data`. Candidates also miss installed layouts (`share/glib-2.0/schemas`, macOS `Contents/Resources/share/glib-2.0/schemas`). `compile_if_needed` shells out to `glib-compile-schemas` (absent on stock Windows/macOS). Fix: mirror `src/app/theme.rs` (B6.2), with the dev path behind `cfg(debug_assertions)` and a pure `schema_dirs_for(exe)` using per-component joins, tested for Linux, Windows and macOS; ship precompiled `gschemas.compiled` instead of compiling at runtime, or gate the compile to dev. Found in B6.2 review (19e6c93). | 2026-10-06 |
| BUG-11 | Icon licence text and leftover website URLs | Packaging / docs | nit | `data/icons/README.md:19` says `CC-BY-SA-3.0 or LGPL-3` and should add `and CC-BY-SA-4.0` to match upstream Adwaita. Older stanzas in `packaging/debian/copyright` (`:24`, `:66`) still carry gnome.org / creativecommons URLs. Scrub them per the no-website-URLs rule, keeping the licence names. Fold into the BUG-9 cleanup. | 2026-10-06 |

## Parked / deferred

| ID | Title | Area | Why parked | Found |
|----|-------|------|------------|-------|
| | | | | |

## Done

| ID | Title | Fixed in | Notes |
|----|-------|----------|-------|
| BUG-12 | Kind-row archive icon aborts on click | P0a | Introduced in `23cab42`. Clicking the archive icon on Repository Center or Repository Management aborted with `RefCell already borrowed` at `archive_freshness.rs` (the click still held `worktree.borrow()` while `paint_archive_state_button` called `borrow_mut`). Archive, Update Archive, and Archive current each repaint that icon. The click now copies the action and the path into locals before the handler runs. Archive still calls `present_archive_repository(reload, false)`. |
| BUG-13 | Center Open Folder opens the wrong folder | P0b | **Open Folder** used the repository open in the main window. It now uses the Center target path: the unlinked Local row, then the selected GitHub row's local copy. A GitHub-only row with no copy does nothing. |
| BUG-14 | Row push publishes the wrong repository | P0b | When a fetch said the GitHub repository was missing, the publish dialog ran on the open repository. The dialog opens only when that path is the one being pushed. Otherwise the toast says to open it, then use **Create & Push**. |
| BUG-15 | Create & Push offered for a non-GitHub remote | P0b | A repository whose origin is not github.com was treated as local and offered **Create & Push**, then told it already had a remote. `repository_remote_offer` is the one decision. That repository gets **Pull / Push** for its remote. |
| BUG-16 | A failed open stages files in the previous repository | P0b | After a refused open, staging still ran in the repository that stayed open. The open must match the target (`open_took`) or nothing is staged. |
| BUG-17 | Publish follows a repository opened during create | P0b | The publish dialog read the open repository again on submit, and again after create, for About, origin, and push. The path is captured when the dialog opens and kept through those steps. |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | BUG-13–BUG-17: actions follow the repository on screen (P0b, 2026-10-07) |
| 1.0.5 | BUG-12 kind-row archive icon `RefCell` abort, introduced in `23cab42`, fixed in P0a (2026-10-07) |
| 1.0.4 | Added BUG-10 (settings schema build path) and BUG-11 (licence text and URLs) from B6.2 review (2026-10-06) |
| 1.0.3 | Renamed bug IDs B# → BUG-# to avoid clash with Phase 6 slice IDs (2026-10-05) |
| 1.0.2 | Added BUG-9 SVG xmlns/URL fixtures scan (2026-10-05) |
| 1.0.1 | Added BUG-1–BUG-8 from Shaine (2026-10-05) |
| 1.0.0 | Scaffold for post–Phase 6/7 revisit (2026-10-05) |
