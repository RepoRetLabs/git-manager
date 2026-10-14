---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.538.0"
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
last_updated: "2026-10-14"
---

# Workboard

**Updated:** 2026-10-13  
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

**Next:** Clone steps 1-10, 7c and 11a-11c and test pass T1 are done. Clone step 11d0 comes next, then 11d. The Clone panel is still not user-visible.
Dirty .git-mgr/data on Pull goes ahead with no warning. BUG-21 approve is a warning the user can override, designed later. FP-D is done. Step 9 stays parked.

### Phase 8 plan

Shaine approved this order. The living list stays [bugs.md](./research/bugs.md).

| Order | Work |
|-------|------|
| 6 | FP-C. Dialog starting focus (C4). Done |
| parked | Files choosing media or binary themselves (B3), and the cached-status note (E1). A1 is already covered by B4c |
| after | PV flakes, then clone steps 1-14. BUG-23 is done. Dirty .git-mgr data on Pull is decided. BUG-21 approve is a later override warning |

### Phases — preview-registry

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| PR1-PR8 | Steps 1 through 8 | `done` | `3e9f58b7` | Shipped from `55ab1142` through `3e9f58b7` |
| PR9 | Later preview types | `deferred` | — | CSV grids, Office, notebooks, zip and 7z, and video stay parked. They register the same way when a program starts them |

### Progress log (newest first, max ~15 lines)

- 2026-10-14 **tests.** T1: six tests that failed only in full runs now wait on conditions or count per window; no accepted flakes remain (1.538.0). Next is 11d0.
- 2026-10-14 **clone.** Clone step 11c: Pull shows the guided choice for staged app data that GitHub also changed, and the Push pause runs Pull off the UI thread (1.537.0). Next is 11d.
- 2026-10-14 **clone.** Clone step 11b: Pull on a linked clone fetches, refreshes clone.json with a 5 s anonymous lookup and logs that a pull update ran (1.536.0). Next is 11c.
- 2026-10-14 **clone.** Clone step 11a: Push goes through the push-back guard and shows the reason before any network step; clone.json reading is live (1.535.0). Next is 11b.
- 2026-10-14 **clone.** Clone step 10: a cloned repo never pushes back to its source, matched by URL and kept after Detach, test-only until step 11 (1.534.0). Next is clone step 11.
- 2026-10-14 **clone.** Clone step 9b: Pull refreshes clone.json on a linked clone, folded into the merge or one commit on top, no stars, test-only until step 11 (1.533.0). Next is clone step 10.
- 2026-10-14 **clone.** Clone step 9a: a staged file that also changed on GitHub gets Keep mine, Take theirs or Open in editor, test-only until step 11 (1.532.0). Next is clone step 9b.
- Clone step 9a copy: the buttons Keep mine / Take theirs / Open in editor and the side-by-side plain-label layout are Shaine-approved (2026-10-13, via Tarz);
  the column labels, heading, Take theirs warning and Cancel are Tarz defaults pending Shaine.
- 2026-10-14 **clone.** Clone step 8: a clone writes .git-mgr/data/clone.json (source, About, stars), committed once with the creation commit or on top (1.531.0). Next is clone steps 9-14.
- 2026-10-14 **clone.** Clone step 7c: Clone checks each line anonymously with a spinner, and bad line numbers turn red (1.530.0). Next is clone steps 8-14.
- 2026-10-13 **clone.** Clone steps 1-7 are done (1.529.0). The panel queues every URL with per-item cancel and retry, still test-only until step 11. Next is clone steps 8-14.
- 2026-10-13 **clone.** Clone step 7a: cancel stops Clone & Archive before the zip is published (1.528.0). Next is clone step 7b, then steps 8-14.
- 2026-10-13 **clone.** Clone step 6: the Clone panel is in place but not yet user-visible (wired in step 11) (1.527.0). Next is clone steps 7-14.
- 2026-10-13 **clone.** Clone step 5: shared progress area and Cancel all (1.526.0, `345c53a6`). Next is clone steps 6-14.
- 2026-10-13 **clone.** Clone step 4: a new .git-mgr/data is committed once, app-written files only (1.525.0, `bb423bda`, `04298a7d`, `bd64b52c`). Next is clone steps 5-14.
- 2026-10-13 **clone.** Clone step 3: `.git-mgr/data` is normal repo content and staged data is set aside on Pull (1.525.0, `02d877c4`).
- 2026-10-13 **clone.** Clone step 2: URL parser and anonymous public check (1.524.0, `00998c72`). HTTPS github.com only; private, missing and rate-limited lines are told apart. PVd and PVb PASS.
- 2026-10-13 **clone.** Clone step 1: anonymous clone access (1.523.0, `d7dea6b0`). A public clone sends no token, helper, prompt, or SSH key.
- 2026-10-13 **bug-fix.** BUG-23b is done (1.522.1, `644be152`). Undo, stash delete, and discard hunk use the tested builders. Enter in the Delete name field does not delete.
- 2026-10-13 **bug-fix.** BUG-23 is done (1.522.0, `3cfdcdeb`, `8c5a4e50`). Enter runs Save anyway, Push, Pull, Restore, and Commit. Other confirms stay on Cancel. Next is PV, then clone steps 1-14.
- 2026-10-13 **bug-fix.** BUG-22 is done (1.521.0, `09043ea1`). Caret refocus tests wait until the window is active. Next is PV, then BUG-23, then clone steps 1-14.
- 2026-10-13 **bug-fix.** BUG-20b is done (1.520.0, `30fac53d`). An open merge stays open when .git-mgr still has uncommitted changes. Next is PV, then BUG-22, BUG-23, then clone steps 1-14.
- 2026-10-13 **bug-fix.** Open-measure PDF waits and the Worklist pick wait are fixed (`266b2867`, `97fa606b`). The pump hang guard is 5s (`7a52145f`). PV stays open (1.519.0).
- 2026-10-13 **bug-fix.** Hollow scans match the real svg_risk_denied calls (`faf2517c`). PV stays open (1.518.0). Order: PV, BUG-20b, BUG-22, BUG-23, then clone steps 1-14. v2.1 is approved.
- 2026-10-13 **bug-fix.** Paint tests match the svg_risk_denied call (1.517.0, `f8b0693a`). The media allow is dead_code only. The approve step still waits on Shaine.
- 2026-10-13 **bug-fix.** BUG-21 scan and binary start are done (1.516.0, `8137e3a6`). A script or an event handler opens as binary. The approve step waits on Shaine.
- 2026-10-13 **bug-fix.** BUG-19 is done (1.515.0, `8f7cf6a9`). Enter starts Clone and Clone & Archive. Escape still cancels. Progress dialogs stay on Cancel.
- 2026-10-13 **bug-fix.** Conflicted .git-mgr paths stay in status (1.514.0, `95fb8c78`). Pull keeps that merge open. Dirty .git-mgr/data on Pull still waits on Shaine.
- 2026-10-13 **bug-fix.** FP-C is done (1.513.0). Dialog starting focus uses `focus_dialog_start`. The composer field captures its text view weakly.
- 2026-10-13 **bug-fix.** BUG-11 is done (1.512.0). Icon licence text names CC-BY-SA-4.0 and older copyright stanzas drop website lines. Commit `61e1fcec`. Three PV timing flakes are named.
- 2026-10-13 **bug-fix.** The plain path hides the Worklist bar (1.511.2). It stays unmapped until Worklist is in use. Dismiss follows the bar itself.
- 2026-10-13 **bug-fix.** Tests guard the open Worklist bar (1.511.1). It stays on the overlay, Versions keeps its place, and dismiss follows that rect.
- 2026-10-13 **bug-fix.** BUG-3 and BUG-18 are done (1.511.0). The open Worklist bar overlays the Tools pane and Versions. Commit `c90bb794`.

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
| bug-fix | FP-D is done (B2, D2, D2b). BUG-20b, BUG-22 and BUG-23 are done. Clone steps 1-10, 7c, 11a and 11b are done. PV is closed. Next is clone step 11c. Build order v2.1 is approved 2026-10-13 |
| github-clone | Scoped in docs/research/clone-from-github.md 1.32 (not yet certified). 14 build steps (1-14) in the v2.1 order; BUG-19, once step 0, moved to the bug-fix phase. Approved 2026-10-13. |
| image-video-security | After the bug-fix phase, github-clone, and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after the bug-fix phase, github-clone, video support, and the security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |

Explored items: see docs/research/ (archive-browsing.md, data-utility.md, jupyter-notebooks.md, multi-user.md, office-preview.md, pdf-settings-gear.md, pdf-text-selection-search.md, sql-syntax.md).

Maintenance: docs/research/ and this board are checked each weekday for archive candidates (finished, superseded, parked); packs follow the 1.509.0 pass (304 to ~134 lines).

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| gitignore-sync-v1 | 2026-10-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [gitignore-sync-v1](./plan/archive/gitignore-sync-v1/) |
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/repository-panel-unify-v1](./plan/archive/repository-panel-unify-v1/) |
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
