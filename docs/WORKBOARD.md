---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.542.0"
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

**Updated:** 2026-10-14  
**Primary program:** clone  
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

**clone.** Clone from GitHub, built in the v2.1 order (steps 1-14). Scope: docs/research/clone-from-github.md (not yet certified).
preview-registry is archived in [preview-registry-v1](./plan/archive/preview-registry-v1/).

**Next:** Clone steps 1-10, 7c, 11a-11e, and test pass T1 are done. Clone step 11f comes next.
Unstaged dirty .git-mgr/data on Pull goes ahead with no warning. Staged overlapping data prompts via the chooser. BUG-21 approve is a warning the user can override, designed later.

### Progress log (newest first, max ~15 lines)

- 2026-10-14 **clone.** Step 11e: catalog clone and Clone & Archive enqueue on the window queue and run one at a time (1.542.0). Next is 11f.
- 2026-10-14 **clone.** Step 11d: the Clone panel opens from the header, the sidebar, and Ctrl+D on a window-owned queue (1.541.0). Next is 11e.
- 2026-10-14 **clone.** Step 11d0: a linked clone blocks every push until Detach. Supersedes build-order v2.1 L433, R10.3, and R10.4 own-remotes-while-linked (1.540.0). Next is 11d.
- 2026-10-14 **docs.** Workboard archive pack: preview-registry PR1-PR8 archived, Primary is clone, older log lines moved to workboard-log-2026-10 (1.539.0).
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
| preview-registry PR9 | `deferred`. CSV grids, Office, notebooks, zip and 7z, and video register the same way when a program starts them. PR1-PR8: [archive](./plan/archive/preview-registry-v1/) |
| bug-fix | FP-D is done (B2, D2, D2b). BUG-20b, BUG-22 and BUG-23 are done. Clone steps 1-10, 7c, and 11a-11d are done. PV is closed. Next is clone step 11e. Build order v2.1 is approved 2026-10-13 |
| github-clone | Scoped in docs/research/clone-from-github.md 1.32 (not yet certified). 14 build steps (1-14) in the v2.1 order; BUG-19, once step 0, moved to the bug-fix phase. Approved 2026-10-13. |
| image-video-security | After the bug-fix phase, github-clone, and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after the bug-fix phase, github-clone, video support, and the security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |

Explored items: see docs/research/ (archive-browsing.md, data-utility.md, jupyter-notebooks.md, multi-user.md, office-preview.md, pdf-text-selection-search.md, sql-syntax.md).

Maintenance: docs/research/ and this board are checked each weekday for archive candidates (finished, superseded, parked); packs follow the 1.509.0 pass (304 to ~134 lines).

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| preview-registry-v1 | 2026-10-14 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · [preview-registry-v1](./plan/archive/preview-registry-v1/) |
| gitignore-sync-v1 | 2026-10-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [gitignore-sync-v1](./plan/archive/gitignore-sync-v1/) |
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/repository-panel-unify-v1](./plan/archive/repository-panel-unify-v1/) |
| repository-center-unify-v1 | 2026-10-07 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repository-center-unify-v1](./plan/archive/repository-center-unify-v1/) |
| archive-export-v1 | 2026-10-06 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/archive-export-v1](./plan/archive/archive-export-v1/) |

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
