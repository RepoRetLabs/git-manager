---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.551.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/files.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
  - ../CLI-GUIDE.md
  - ./research/bugs.md
last_updated: "2026-10-15"
---

# Workboard

**Updated:** 2026-10-15  
**Primary program:** `files-pair-v1`  
**Optional annex:** none  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history) · [bugs.md](./research/bugs.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on user / decision |
| `done` | Shipped + verified + L4/CHANGELOG as required |
| `cancelled` | Explicitly dropped |
| `deferred` | Parked |

---

## Active program

**`files-pair-v1`** — Files tree right-click and folder-drag gesture, then the two-file pair: one toolbar, own panes, and markdown preview mode. Registered 2026-10-15. No code in this registration. Detail: [bugs.md](./research/bugs.md) BUG-30 and BUG-31. Predecessor `ui-inbox-v1` stays in Recently completed.

**Goal:** A right-click leaves the selection alone, a folder drag moves the folder, and two selected files keep one toolbar, one pane each, and the markdown preview controls.

**Next:** `tree-right-click`

**L4 on ship:** [CLI-GUIDE.md](../CLI-GUIDE.md), [CHANGELOG.md](../CHANGELOG.md). Touch [SECURITY.md](../SECURITY.md) only if a read path changes what the viewer is allowed to do.

**Annex:** none. **Gates when a phase edits code:** `cargo fmt --check`, kit clippy, `cargo audit`, `cargo test --all-targets`.

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `tree-right-click` | Right-click leaves the selection (BUG-30) | `active` | — | Exit: button 3 opens the menu and does not write `tree_picks` or the open page; a left click still toggles a folder (`on_tree_row_click` / `ToggleDir`); the menu acts on the row under the pointer, stored apart from the selection |
| `drag-folder-gesture` | Folder drag survives the press (BUG-31) | `open` | — | Exit: a press that becomes a drag does not call `toggle_tree_dir` before the drop; the drop moves the folder through `move_path` the same way a file drop does; a click that is not a drag still toggles |
| `pair-toolbar` | One toolbar, two panes | `open` | — | Exit: the pair uses `header_row` only; `build_compare_page` has no per-column title or separator; each file keeps its own scrolled column; nothing calls `bind_preview_scroll` |
| `pair-markdown` | Markdown mode on the pair | `open` | — | Exit: each markdown pane is the real preview or editor; Viewer / Editor stay on `header_row`; opening the pair leaves markdown in Preview and does not call `show_file`; Decisions 2026-10-15 |

### Progress log (newest first, max ~15 lines)

- 2026-10-15 **files-pair-v1 registered (1.551.0).** Phases `tree-right-click` through `pair-markdown` are open; `tree-right-click` is `active`. No code. BUG-30 and BUG-31 are in [bugs.md](./research/bugs.md). Pair chrome and markdown mode are phases, not defect rows.
- 2026-10-15 **ui-inbox-v1 complete (1.550.0).** Shipped `drag-folder` (BUG-24), `drag-cancel` (BUG-25), `drag-copy` (BUG-26), `large-file` (BUG-27), `tools-tab` (BUG-28), `file-search` (BUG-29), and `file-compare` (two-file side-by-side compare with independent scrolling and Tools spring slide). Updated [CLI-GUIDE.md](../CLI-GUIDE.md) and [CHANGELOG.md](../CHANGELOG.md).
- 2026-10-14 **clone.** Program complete (1.549.0). Archive: [clone-v1](./plan/archive/clone-v1/). Log: [workboard-log-2026-10](./plan/archive/workboard-log-2026-10/).

## Decisions 2026-10-15

- A right-click on a file or a folder does not select it. A left click on a folder still opens it.
- Folder move via `move_path` shipped in `ui-inbox-v1`. The drag gesture is still open: the press rebuilds the folder row before the drop.
- Two selected files share `header_row`, the toolbar Preview and Editor already share. No per-file title and no per-file tab background.
- Each file is its own pane and scrolls on its own. Versions links its two adjustments in `bind_preview_scroll`. The pair does not.
- Viewer, Split, and Editor stay one window setting, `md_view_session`. The mode buttons stay on that toolbar while the pair is open, the way they stay while Tools is open.
- Markdown next to another file: Preview and Editor change the markdown pane only. Split stays off. The other file owns the second column, the same limit as narrow Tools.
- Two markdown files share that one setting. Preview renders both panes. Editor shows both as source. One file cannot stay in Preview while the other is in Editor. Split stays off.
- Opening the pair leaves each markdown pane in Preview. A selection click does not call `show_file`. Only the mode buttons call `choose_md_view`.
- Undo, Versions, live preview, and link hops belong to the real file page of each markdown pane. The read-only compare buffers do not carry them.

## Decisions 2026-10-10

- `.git-mgr/data` stays locked. Files inside it stay deletable.
- The PDF link pop-up defaults to Copy link.
- File, script, and unknown links are copy-only.
- PDF annotations stay drawn, display only.

## Deferred

| ID | Note |
|----|------|
| history-listview | `GtkListView` History host — only if history-list-v1 G2+G5 still fail after P3. Do not start in this program |
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |
| publish-kit-2.14.0 | In-tree kit payload is 2.15.0 (`rules/testing.md` 1.0.0 and `files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish that baseline there as a **kit** release, not in this program |

---

## Future / planned

| ID | Note |
|----|------|
| preview-registry PR9 | `deferred`. CSV grids, Office, notebooks, zip and 7z, and video register the same way when a program starts them. PR1-PR8: [archive](./plan/archive/preview-registry-v1/) |
| image-video-security | After `clone` and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after `clone`, video support, and security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |

Explored items: see docs/research/ (archive-browsing.md, data-utility.md, jupyter-notebooks.md, multi-user.md, office-preview.md, pdf-text-selection-search.md, sql-syntax.md).

Maintenance: docs/research/ and this board are checked each weekday for archive candidates (finished, superseded, parked); packs follow the 1.509.0 pass (304 to ~134 lines).

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| ui-inbox-v1 | 2026-10-15 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [bugs.md](./research/bugs.md) |
| clone | 2026-10-14 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [git-mgr-dir.md](./project_build/git-mgr-dir.md) · [clone-v1](./plan/archive/clone-v1/) |
| preview-registry-v1 | 2026-10-14 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · [preview-registry-v1](./plan/archive/preview-registry-v1/) |
| gitignore-sync-v1 | 2026-10-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [gitignore-sync-v1](./plan/archive/gitignore-sync-v1/) |
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/repository-panel-unify-v1](./plan/archive/repository-panel-unify-v1/) |

---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | [docs/plan/archive/](./plan/archive/) |
| Placement / `src/` law | [files.md](../kit/rules/files.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
