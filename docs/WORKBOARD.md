---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.509.0"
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
last_updated: "2026-10-12"
---

# Workboard

**Updated:** 2026-10-12  
**Primary program:** preview-registry  
**Optional annex:** none  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history)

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

**preview-registry.** Steps 1 through 8 are done. Text and Markdown are read-only rows. The editor keeps editing, undo, and scroll. A remote image shows a placeholder and is not loaded. A local image stays inside the repository. A file nothing else matches shows the binary page. Step 9, later preview types, stays parked.

**Next:** BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work. FP-D is done. Step 9 stays parked.

### Phase 8 plan

Shaine approved this order. The living list stays [bugs.md](./research/bugs.md).

| Order | Work |
|-------|------|
| 6 | FP-C. Dialog starting focus (C4). Optional |
| parked | Files choosing media or binary themselves (B3), and the cached-status note (E1). A1 is already covered by B4c |
| after | BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work |

### Phases — preview-registry

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| PR1-PR8 | Steps 1 through 8 | `done` | `3e9f58b7` | Shipped from `55ab1142` through `3e9f58b7` |
| PR9 | Later preview types | `deferred` | — | CSV grids, Office, notebooks, zip and 7z, and video stay parked. They register the same way when a program starts them |

### Progress log (newest first, max ~15 lines)

- 2026-10-12 **archive.** gitignore-sync-v1 and repository-panel-unify-v1 are archived (1.509.0). Explore rows moved to docs/research/. PR1-PR8 are one row. Phase 8 done rows are gone.
- 2026-10-12 **bug-fix.** BUG-22 is the caret refocus flake (1.508.0). Failed 1 of 3 full runs, passed 5/5 alone. Queue ends with the PV flakes, BUG-18, BUG-22, then clone work.
- 2026-10-12 **bug-fix.** BUG-20 is the stuck merge (1.507.0). The SVG security scan is BUG-21. The queue is FP-C, BUG-20, BUG-19, BUG-21, then clone work.
- 2026-10-12 **bug-fix.** BUG-20 is open (1.506.0). An SVG security scan flags scripts, event handlers, and external hrefs. Logged after BUG-19, ahead of clone work. Not built.
- 2026-10-12 **bug-fix.** FP-D is done (1.505.0). Markdown images share the byte cap and the raster header check. Direct page switches share one helper each.
- 2026-10-12 **bug-fix.** FP-B is done (1.504.0). Files and History empty copy each have one owner. Tab switches share one helper each.
- 2026-10-12 **bug-fix.** P-SYNC is done (1.503.0). A short Sync tracking compare stays on Sync tracking. The review keeps Cancel and Apply at the bottom, with the file lists just above them.
- 2026-10-12 **bug-fix.** BUG-19 is open (1.502.0). The GitHub clone confirm dialog defaults to Cancel. Log only, not scheduled.
- 2026-10-12 **github-clone.** Exploration row (1.501.0). Clone from GitHub sits beside Refresh and follows sign-in. Coding Bot evaluates it before any build.
- 2026-10-12 **bug-fix.** FP-A is done (1.500.0). The editor empty state, the binary sentence, and the binary page each use one shared path.
- 2026-10-12 **bug-fix.** BUG-18 is open (1.499.0). The Worklist dropdown pushes Versions out of view. Future fix, not urgent.
- 2026-10-12 **bug-fix.** BUG-7 is done (1.498.0). A source file scrolls with Tools open, and an outside save keeps that scroll. Commit `58b21980`.
- 2026-10-12 **bug-fix.** BUG-6 is done (1.497.0). Enter during the Worklist open opens the highlighted file. A dialog or a text field keeps Enter. Commit `b5201524`.
- 2026-10-12 **bug-fix.** BUG-8 is done (1.496.0). A click on the preview, left pane, or toolbar leaves the terminal. One focus list and one text check. Commit `19b4704d`.
- 2026-10-12 **bug-fix.** Phase 8 order is on the board (1.495.0): BUG-8, BUG-6, BUG-7, then FP-A, FP-B, optional FP-C, parked FP-D. Then BUG-3, BUG-11, and the PV flaky-test batch.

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
| publish-kit-2.14.0 | In-tree kit payload is 2.14.0 (`files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish 2.14.0 there as a **kit** release, not in this program |

---

## Future / planned

| ID | Note |
|----|------|
| preview-registry | Steps 1 through 8 are done. Step 9 stays parked. Text and read-only Markdown are registered, and a file nothing else matches shows the binary page. The editor keeps editing, undo, and scroll. A remote image shows a placeholder and is not loaded. A local image stays inside the repository. PDF draws run on a keyed job. A newer zoom drops the older draw, and switching files cancels it. Fit, Fill, and the zoom chrome stay on the media page. A corrupt PDF still falls back to the binary page. A link still opens only after the review. SVG pictures rasterize off the window. An external reference is refused before the picture is read and is not fetched. The long edge stays within 4096 pixels. Raster images decode off the window, and switching files cancels the older decode. Closing the preview frees it while that decode is still running. A file past the cap says it is too large and can be opened outside the app. Files, History, and Markdown mount through one host. A header that names a different kind is not decoded as the extension. Later types (CSV grids, Office, notebooks, zip and 7z, and video) stay parked as step 9. Open, close, resize, and refresh stay on that host. Preview never executes embedded content. A Markdown link outside the repository waits for Open. |
| bug-fix | FP-D is done (B2, D2, D2b). Next is BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work. |
| github-clone | Exploration, not yet scoped. Coding Bot evaluates it before any build. A Clone from GitHub button next to Refresh in Repository Center changes with sign-in state (Clone / Sign in / Fix Sign In) and reuses the shared clone and sign-in paths. A detach/reattach header. A provenance file is committed on clone. A .git-manager directory holds restore info, synced through the data directory. |
| image-video-security | After the bug-fix phase, github-clone, and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after the bug-fix phase, github-clone, video support, and the security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |

Explored items: see docs/research/ (archive-browsing.md, data-utility.md, jupyter-notebooks.md, multi-user.md, office-preview.md, pdf-settings-gear.md, sql-syntax.md).

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| gitignore-sync-v1 | 2026-10-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · annex [archive/gitignore-sync-v1](./plan/archive/gitignore-sync-v1/) |
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [src/app/window/README.md](../src/app/window/README.md) · annex [archive/repository-panel-unify-v1](./plan/archive/repository-panel-unify-v1/) |
| repository-center-unify-v1 | 2026-10-07 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repository-center-unify-v1](./plan/archive/repository-center-unify-v1/) |
| archive-export-v1 | 2026-10-06 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/archive-export-v1](./plan/archive/archive-export-v1/) |
| repo-icons-ux-v1 | 2026-10-05 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-ux-v1](./plan/archive/repo-icons-ux-v1/) |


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
