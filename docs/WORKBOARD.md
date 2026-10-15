---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.549.0"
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
**Primary program:** none  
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

No active program. Latest completed program: **clone** ([archive/clone-v1](./plan/archive/clone-v1/)).

### Phases

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `1..10` | Anonymous clone, URL check, staged set-aside, `.git-mgr/data` commit, progress area, Clone panel, queue/cancel/retry, `clone.json` record, Pull choice & refresh, push-back guard | `done` | `d7dea6b0`..`00301173` | Archived log: [workboard-log-2026-10](./plan/archive/workboard-log-2026-10/) |
| `11a..11c` | Live push-back guard, linked-clone Pull refresh, staged-overlap chooser on Pull | `done` | `b0359342`..`36da20b2` | — |
| `T1` | Six full-run tests wait on conditions or count per window | `done` | `0ab92ad3` | — |
| `11d0` | Linked clone blocks every push until Detach | `done` | `ad9a1d6e` | Supersedes v2.1 L433, R10.3, R10.4 own-remotes-while-linked |
| `11d` | Clone panel opens from header, sidebar, and Ctrl+D on window-owned queue | `done` | `708ac07c` · `4b48f2ab` | — |
| `11e-T2` | **Step A:** Fix 4 T2 PDF/UI flakes (`pdf_huge_zoom`, `pdf_tile`, `f2_rename`, `closed_reviews_are_freed`), update `WINDOW_ORACLE`, verify 11e + revert-checks | `done` | `17f65555` · `47efec12` · `dac95367` | 1,688 passed, 0 failed; all 3 11e revert-checks verified |
| `11e-qa` | **Step B:** Clone/Pull QA & perf fixes (`ensure_clone_owner` dynamic `known` & `github_catalog_locals`, real queue progress, gutter redraw reuse, `clone_refresh` repo handle reuse) | `done` | `f7af3f47` | Audit findings on landed 1–11e code fixed & tested |
| `11f` | **Step C:** Header slots (`Refresh` 16px icon-only, `Clone`, `Fix sign-in`), Clone-button condensed progress & shared progress area | `done` | `b8f83067` | Icon-only Refresh, 16px `list-add-symbolic` Clone button with condensed progress, `Fix sign-in` label, `CloneProgressArea` mounted in `ClonePanel` |
| `12` | **Step D1:** Detach from GitHub Source / Restore Link menu, confirmations, `clone.json` link commit, section move, invalid-URL banner | `done` | `61dcaeb5` | Detach/Restore Link menus, dialogs, `linked: false/true` commit, `Original source` popover, own-remote push guard, `source_banner` + `Detach` primary action |
| `12b` | **Step D2:** Full-resolution conflict resolver for overlapping paths / `OpenInEditor` staged conflicts | `done` | `61dcaeb5` | `write_staged_conflict` writes conflict markers for `OpenInEditor` so `Conflict 1 of N`, `Local`/`Pull`/`Use Both`/Hunk selection, and `Stage resolution` work end-to-end |
| `13` | **Step E1:** Clone from GitHub group rows, card & right-panel integration (read-only About, stars, source link, Pull default) | `done` | — | `clone_list` in `GithubCatalogPane`, `clone_record_about`, `github_repo_for_path`, `Pull` default action on linked clones |
| `14` | **Step E2:** Flatten 4th-layer test dirs, certify/move `clone-from-github.md`, update L4 owners & `CHANGELOG.md` | `done` | — | 6 4th-layer test dirs flattened, `clone-v1` archived, L4 owners & `CHANGELOG.md` updated, certified |

### Progress log (newest first, max ~15 lines)

- 2026-10-14 **clone.** Step E (`13` & `14`) done (1.549.0): `Clone from GitHub` sidebar group (`clone_list`, `clone_empty`, `clone_group_button`) in `GithubCatalogPane`, read-only About & stars from `clone.json` (`clone_record_about`), GitHub source link (`github_repo_for_path`), `Pull` default action on linked clones, 6 4th-layer test directories flattened into 3rd-layer `*_tests.rs` files, `clone-from-github.md` certified and archived to `docs/plan/archive/clone-v1/`, and L4 owners (`README.md`, `CLI-GUIDE.md`, `SECURITY.md`, `kit/RULES.md`, `git-mgr-dir.md`, `src-map.md`, `CHANGELOG.md`) updated. Program complete.
- 2026-10-14 **clone.** Step D (`12` & `12b`) done (1.548.0, `61dcaeb5`): `CloneState` (`linked: true/false`), `detach_clone_source` / `restore_clone_source`, `Detach from GitHub Source` / `Restore Link` context menu items & confirmation dialogs, detached `Original source` info popover (`help-about-symbolic`), `check_remote` push guard (allows own remotes after Detach while blocking the original `github.com/{owner}/{name}` source), unreachable-source banner (`The source repository can't be reached.`) + `Detach` button in right panel, and full-resolution staged conflict markers (`write_staged_conflict` + `OpenFollowup::ResolveConflicts`) for `OpenInEditor`. Step E (`13` & `14`) active.
- 2026-10-14 **clone.** Step C (`11f`) done (1.547.0, `b8f83067`): icon-only 16px `Refresh` button, `Clone` header button (`list-add-symbolic` 16px + label + 6px gap, tooltip `"Clone public GitHub repositories by URL"`, accessible label `"Clone from GitHub"`, condensed `Clone (current/total)` progress), `Fix sign-in` label (`GITHUB_FIX_SIGN_IN`), and `CloneProgressArea` mounted inside `ClonePanel`. Step D (`12` & `12b`) active.
- 2026-10-14 **clone.** Step B (`11e-qa`) done (1.546.0, `f7af3f47`): dynamic `known` + `github_catalog_locals` update in `ensure_clone_owner`, live `CloneProgress` ticks wired into `PanelQueue` and `present_queue_progress`, gutter label reuse in `paint_gutter`, and `git2::Repository::open` deduplication in `clone_refresh.rs`. Step C (`11f`) active.
- 2026-10-14 **clone.** Step A (`11e-T2`) done (1.545.0, `dac95367`): root-cause fixes in `sharp.rs`, `media_view.rs`, `files_tree.rs`, `tracking_review.rs`, `clone_panel`, `github_home.rs`, `staged_chooser`, and `WINDOW_ORACLE`; 11e revert-checks 1–3 verified; full `cargo test --all-targets` passed (1,688 passed, 0 failed, 3 ignored) + all Domain A/B gates green.
- 2026-10-14 **clone.** Board cleaned (1.544.0): completed steps `8..11d` and Phase 8 bug-fix summary archived to `workboard-log-2026-10`; Step A (`11e-T2`) active.
- 2026-10-14 **clone.** Combined build landed through 11e (`17f65555`, `83cac5c9`, `47efec12`); 11e full-suite verification and revert-checks tracked under `11e-T2`.

### Planned documents

| Doc | Status |
|-----|--------|
| `docs/research/clone-from-github.md` | Clone spec, untracked, not certified. Certified and moved per `files.md` at step 14 |
| Step 14 user docs | Clone sections of `README.md`, `CLI-GUIDE.md`, `SECURITY.md`, `kit/RULES.md`, `git-mgr-dir.md`, `src-map.md`, and `CHANGELOG.md`; written at step 14 |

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
| image-video-security | After `clone` and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after `clone`, video support, and security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |

Explored items: see docs/research/ (archive-browsing.md, data-utility.md, jupyter-notebooks.md, multi-user.md, office-preview.md, pdf-text-selection-search.md, sql-syntax.md).

Maintenance: docs/research/ and this board are checked each weekday for archive candidates (finished, superseded, parked); packs follow the 1.509.0 pass (304 to ~134 lines).

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| clone | 2026-10-14 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [git-mgr-dir.md](./project_build/git-mgr-dir.md) · [clone-v1](./plan/archive/clone-v1/) |
| preview-registry-v1 | 2026-10-14 | [CHANGELOG.md](../CHANGELOG.md) · [SECURITY.md](../SECURITY.md) · [preview-registry-v1](./plan/archive/preview-registry-v1/) |
| gitignore-sync-v1 | 2026-10-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [kit/RULES.md](../kit/RULES.md) · [gitignore-sync-v1](./plan/archive/gitignore-sync-v1/) |
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/repository-panel-unify-v1](./plan/archive/repository-panel-unify-v1/) |
| repository-center-unify-v1 | 2026-10-07 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repository-center-unify-v1](./plan/archive/repository-center-unify-v1/) |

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
