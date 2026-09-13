---
title: "local-v1 — order of operations"
description: Owns goals, QA contracts, phased OOO, verification, and risks for local discard, open-in-Files, hunks, stash, soft undo, and per-file history. Open while local-v1 is active on the workboard.
version: "1.0.6"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../CLI-GUIDE.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-13"
---

# local-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — confirmed writes; bytes as data; no hooks; no silent checkout/fetch; no github.com in this program.  
**Verbs:** [CLI-GUIDE.md](../../../CLI-GUIDE.md)  
**Continuity:** [docs/project_build/continuity.md](../../project_build/continuity.md)

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [QA contracts](#2-qa-contracts)
3. [Constraint map](#3-constraint-map)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Docs and CHANGELOG on ship](#6-docs-and-changelog-on-ship)
7. [Risks and rollback](#7-risks-and-rollback)
8. [Document history](#8-document-history)

---

## 1. Goals and non-goals

File-centric local Git on the **GitHub** tab (working copy) and **Files** tab (this path’s past). Users edit, compare, shelf, and copy an old version forward without operating branches or github.com.

### Goals (must)

| ID | Goal |
|----|------|
| G1 | **Discard unstaged:** confirmed restore of one path’s worktree bytes from the index (untracked: confirmed delete). Index unchanged. |
| G2 | **Open in Files:** from a GitHub-tab change row, show that path in the Files editor (existing leave/save prompt). Click still opens Before/After. |
| G3 | **Hunk stage / unstage / discard:** act on one changed block in Before/After. Whole-file + / − stay. Binary and conflicts stay whole-file / wizard. |
| G4 | **Stash:** confirmed stash (include untracked), list, pop, drop. Same worktree. No branch switch. |
| G5 | **Soft undo last commit:** confirmed `reset --soft HEAD~1` when the tip is unpublished. Work stays staged. Not History Restore. |
| G6 | **Per-file history:** from Files, list commits that touched the open path; compare to a chosen version; confirmed **copy that blob onto disk** as a new uncommitted change (not rewrite, not whole-commit revert). |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Abort merge | User deprioritized; Pull/conflicts already have a helper |
| Branch create / switch / worktree add / branch-sessions | Parked ([branch-sessions.md](../../concept/branch-sessions.md)) |
| Amend, rebase, cherry-pick, force reset `--hard` of HEAD | Destructive rewrite; Restore already hard-resets when the restored branch is HEAD |
| Sign in, clone, in-app PRs/issues, Fetch/Push chrome | github.com; parked nav-v1 §3 |
| Hunk UI on History Before/After | History stays commit diffs; hunk verbs are working-copy |
| Auto-commit after file restore | User writes the commit message on the GitHub tab |
| `MimeType=inode/directory`, WebKit, hooks/smudge/clean, silent network | Unchanged invariants |
| Python / Nautilus | Untouched |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
One protected surface per product commit (src/git/* then src/app/window/*).
Writes: confirmed; dest inside the open worktree; never under .git from Files jail
  (git2 may update index / refs / stash as the Git verb).
Bytes as data: CheckoutBuilder::disable_filters(true); add_frombuffer; no hooks.
No silent checkout, fetch, push, commit, stash, or reset.
No github.com HTTP. Tab enter / FileMonitor still local only.
cargo test --all-targets is required on product phases and is not Domain A/B.
Declared Domain B: cargo fmt --check + kit clippy. Domain A: cargo audit.
```

---

## 2. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Python: **skip**. Do not add `meson test` or `gtk::init` to Domain A/B.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Modified tracked file, nothing staged: discard restores HEAD bytes; index OID unchanged; path clean | **P1** | unit |
| T2 | Staged then extra unstaged edit: discard keeps staged blob; worktree matches index | **P1** | unit |
| T3 | Unstaged delete of a tracked file: discard restores the file from the index | **P1** | unit |
| T4 | Untracked file: discard deletes it (API); missing path is success; `.git` path refused | **P1** | unit |
| T5 | Conflicted path: discard errors; Conflicts wizard still owns the path | **P1** | unit |
| T6 | Discard does not call `Remote` / fetch / `commit` | **P1** | review + unit |
| T7 | GitHub-tab discard control is confirmed (`AlertDialog`); Cancel leaves bytes | **P1** | unit (`include_str` / oracle) |
| T8 | `select_tree_path` (or named helper) opens `rel` on Files after GitHub-tab “Edit” | **P2** | unit |
| T9 | Dirty Files buffer still hits existing leave prompt before the jump | **P2** | unit (reuse `PendingLeave`) |
| T10 | Change-row primary click still loads Before/After (`show_change_sides`) | **P2** | unit |
| T11 | `list_hunks` on a two-hunk unstaged file returns two hunks; binary → empty + `binary` | **P3** | unit |
| T12 | Stage hunk 1 only: index contains hunk 1; worktree still has hunk 2 unstaged | **P3** | unit |
| T13 | Unstage one staged hunk: that hunk returns to unstaged; other staged hunks stay | **P3** | unit |
| T14 | Discard one unstaged hunk: worktree loses that hunk; other unstaged hunks remain | **P3** | unit |
| T15 | Conflicted / missing path: hunk verbs error; no index write | **P3** | unit |
| T16 | Stash save (with untracked) clears WT+index of those paths; `stash_foreach` count +1 | **P4** | unit |
| T17 | Stash pop restores files; drop removes the entry; pop of empty errors | **P4** | unit |
| T18 | Stash does not checkout a branch or open a socket | **P4** | review + unit |
| T19 | Soft undo: after one unpublished commit, HEAD is parent; index+WT still have the commit’s tree; reflog-able | **P5** | unit |
| T20 | Soft undo refused: unborn, detached, no parent, `Even`/`Behind`/`Diverged` vs upstream | **P5** | unit |
| T21 | Soft undo allowed: `Ahead` and `NoUpstream` | **P5** | unit |
| T22 | Soft undo is not `Restore` (`restore_branch_to_commit` unchanged; no `ResetType::Hard`) | **P5** | unit |
| T23 | `list_commits_touching_path` returns only commits that change that path; newest first; missing path → empty | **P6** | unit |
| T24 | Compare loads `blob_text_at` at that commit vs worktree (or HEAD) without checkout | **P6** | unit |
| T25 | File restore writes that blob to the jailed worktree path; HEAD and branch tip unchanged | **P7** | unit |
| T26 | File restore of a deleted-in-history path recreates the file; restore never under `.git` | **P7** | unit |
| T27 | File restore does not `commit`; status shows unstaged (or staged if the phase documents index add — default **unstaged**) | **P7** | unit |
| T28 | Dirty editor: restore uses existing leave prompt; Cancel does not write | **P7** | unit |
| T29 | Domain A/B + `cargo test --all-targets` green on each product phase | each P1–P7 | gates |
| T30 | SECURITY Writes names each new confirmed verb in the same change set as first use | P1, P3–P5, P7 | doc |

---

## 3. Constraint map

| Fact | Implication |
|------|-------------|
| GitHub tab is `RepoTab::Commits` / `files_changes.rs` | Discard, hunk, stash, soft undo chrome live there, not `src/github/` |
| Files tab editor is worktree bytes | Open-in-Files and per-file restore reuse `select_tree_path` / jailed Save |
| `align.rs` `changed_hunks` is display rows | P3 needs **git2 diff hunks** (`@@`), not only paint spans — new leaf `hunk.rs` |
| `restore.rs` hard-resets when the branch is HEAD | P5 must not call it; P7 must not move a ref |
| `classify_push_readiness` is local (no fetch) | P5 uses it to refuse published tips |
| After-bar **Open** is the desktop handler | P2 is a different verb: Files tab, not `UriLauncher` |
| Index overlay (md-v3) is markdown headings | Per-file history is a **sibling** Files chrome (Versions), not Index |
| Stash refs live under `.git` | App Files jail never lists them; git2 stash API is the write |
| Continuity: `src/git/` and `src/app/window/` are protected | Git commit then window commit inside the phase |
| M1 out-of-scope listed discard/stash/hunks | This program is that “later” |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Local Git | `src/git/` — new nouns `discard.rs`, `hunk.rs`, `stash.rs`, `reset.rs`; `walk.rs` path log; `mod.rs` re-exports; `tests.rs` |
| Window | `files_changes.rs`, `files_tree.rs`, `preview_host.rs` (hunk actions), `composer.rs` only if soft-undo sits with Commit, `session.rs` if a Versions pane is added |
| Worktree | `editor.rs` / `policy.rs` only if leave/restore must see a new `PendingLeave` |
| Catalog | `src/git/README.md`, `docs/project_build/src-map.md`, `kit/RULES.md` map |
| L4 | `SECURITY.md`, `CLI-GUIDE.md`, `CHANGELOG.md`, `README.md`, `data/git-mgr.1` |
| Board / annex | `docs/WORKBOARD.md`, this pack |

**Do not touch:** `src/github/` protocol, OAuth, Tools PTY, History Restore, branch dropdown semantics, Nautilus.

### Allow / deny (master)

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | Annex, workboard, plan indexes, RULES map row for this annex | Product `.rs` |
| **P1** | `src/git/discard.rs` (+ `mod`/`tests`); then `files_changes.rs` discard control + confirm; SECURITY/CLI-GUIDE/CHANGELOG | Hunks, stash, reset, window Files jump |
| **P2** | `files_changes.rs` + `files_tree.rs` jump helper; CLI-GUIDE | git2 writes |
| **P3** | `src/git/hunk.rs` + tests; then Changes preview hunk actions | Stash, reset, file log |
| **P4** | `src/git/stash.rs` + tests; then GitHub-tab stash list/pop/drop | Soft undo, file history |
| **P5** | `src/git/reset.rs` (`soft_undo_last_commit`) + tests; then confirm chrome | `restore.rs` Hard; Even/Behind/Diverged success path |
| **P6** | `walk.rs` path log + blob compare; Files Versions list (read-only) | Worktree write, commit |
| **P7** | `src/git/file_restore.rs` (or `discard.rs` source-from-oid); confirm write; SECURITY | `commit_index`, branch Restore, auto-stage unless T27 stays unstaged |

---

## 4. Master order of operations

```text
P0  Open this annex
   → Board primary local-v1; OOO linked; no product code
        │
        ▼
P1  Discard unstaged (G1)
   → T1–T7, T29–T30; GitHub tab can put a file back
        │
        ▼
P2  Open change row in Files (G2)
   → T8–T10; compare vs edit without a new Git verb
        │
        ▼
P3  Hunk stage / unstage / discard (G3)
   → T11–T15; whole-file + / − unchanged
        │
        ▼
P4  Stash (G4)
   → T16–T18; shelf work on this worktree
        │
        ▼
P5  Soft undo last commit (G5)
   → T19–T22; unpublished tip only
        │
        ▼
P6  Per-file history list + compare (G6 read)
   → T23–T24; Files Versions, no write
        │
        ▼
P7  Per-file restore as new change (G6 write)
   → T25–T28, T30; blob → disk; user commits on GitHub tab
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Annex | Law before code | Board + this pack; no `.rs` |
| **P1** | Discard | Completes whole-file loop; hunk discard reuses it | T1–T7 green; L4 Writes names discard |
| **P2** | Jump | No git; unblocks Files-centric flow before hunks | T8–T10; CLI-GUIDE verb |
| **P3** | Hunks | Needs stable discard + Before/After host | T11–T15; whole-file still works |
| **P4** | Stash | Independent of hunks but after discard so users can empty WT two ways | T16–T18 |
| **P5** | Soft undo | Needs status/composer; after stash so “undo commit” ≠ “shelf WT” | T19–T22; Restore tests still pass |
| **P6** | File log | Read-only; Files chrome | T23–T24 |
| **P7** | File restore | Write on top of P6 list | T25–T28; HEAD unmoved |

Defer per-phase implementation trackers until that phase is `active`. Ordered commits inside a phase: **git leaf + fixtures**, then **window + L4**.

### Product verbs (lock)

| Verb | Git | Confirm | Result |
|------|-----|---------|--------|
| Discard unstaged | Worktree ← index (or unlink untracked) | Yes | Path clean vs index |
| Edit in Files | none | Leave prompt if dirty | Files tab + editor |
| Stage hunk | Index blob += that unstaged hunk | No (same as today’s +) | Partial index |
| Unstage hunk | Index blob − that staged hunk | No (same as −) | Partial unstage |
| Discard hunk | Worktree ← index for that hunk only | Yes | Rest of file kept |
| Stash | `stash_save` include untracked | Yes | Clean tree + stash entry |
| Stash pop / drop | `stash_pop` / `stash_drop` | Yes | Restore or delete entry |
| Undo last commit | `ResetType::Soft` to `HEAD~1` | Yes | Tip undone; changes staged |
| File versions | revwalk filtered by path | No | List + Before/After |
| Restore this version | Worktree ← blob at commit | Yes | Unstaged new change; no commit |

### Active phase brief

Fill **only** the phase that is `active` on the board.

### P1 *(shipped `12f54ab` + `9b995d9`)*

Discard unstaged: worktree ← index; untracked unlink; GitHub-tab confirm.

### P2 *(shipped `7b185eb`)*

Edit in Files from GitHub-tab change rows; click still Before/After.

### P3 *(shipped `0e5eaef` + `45a3572`)*

Hunk stage / unstage / discard on GitHub-tab After header.

### P4 *(shipped `3896ee2` + `dd8c5f3`)*

Stash save / Restore (pop) / Delete (drop) on the GitHub tab.

### P5 *(shipped `7af2bbe` + `6e279d3`)*

Soft undo last unpublished commit; files stay staged.

### P6 *(shipped `52de7a1` + `8db5661`)*

Files Versions: path log + compare to worktree (read-only).

### P7

| Field | Value |
|-------|--------|
| **Current state** | Versions compare is read-only. |
| **Issue** | Cannot copy an old version onto disk as a new change. |
| **Fix** | Confirmed write of that blob to the jailed worktree path; no commit; HEAD unmoved. |
| **Allow** | `src/git/file_restore.rs` (or discard source-from-oid); window confirm; SECURITY |
| **Deny** | `commit_index`, branch Restore, auto-commit |
| **Exit** | T25–T28, T30 |

---

## 5. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | Author checklist; relative links; last citations remain. No cargo. |
| **P1–P7** | `cargo fmt --check`; kit clippy (`-D correctness -D suspicious -D style -A complexity`); `cargo audit`; `cargo test --all-targets`; phase T-ids green |
| Trust | [SECURITY.md](../../../SECURITY.md) Writes/network still match; no new sockets |
| Docs | [CLI-GUIDE.md](../../../CLI-GUIDE.md) verbs; CHANGELOG; `data/git-mgr.1` on user-visible ship |

Do not invent `meson test` as Domain A/B. `certify.py` is optional smoke, not a phase exit.

---

## 6. Docs and CHANGELOG on ship

| Phase | L4 / catalog |
|-------|----------------|
| **P0** | Workboard, annex, plan index, RULES annex row, PLAN-CONCEPT Next (pointer only) |
| **P1** | SECURITY Writes (discard); CLI-GUIDE; CHANGELOG; `git-mgr.1`; `src/git/README.md`; src-map; RULES leaf |
| **P2** | CLI-GUIDE; CHANGELOG; `git-mgr.1` |
| **P3** | CLI-GUIDE hunk verbs; CHANGELOG; git README + RULES `hunk.rs` |
| **P4** | SECURITY (stash refs via git2); CLI-GUIDE; CHANGELOG; RULES `stash.rs` |
| **P5** | SECURITY (soft reset ≠ Restore); CLI-GUIDE; CHANGELOG; RULES `reset.rs` |
| **P6** | CLI-GUIDE Files Versions; CHANGELOG; PLAN-CONCEPT layout if chrome is visible |
| **P7** | SECURITY Writes (path restore); CLI-GUIDE; CHANGELOG |

README use-case row when the first user-visible write ships (P1) and when Files versions ship (P6/P7).

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Discard confused with Files editor Discard | GitHub-tab copy: “Discard unstaged changes” / untracked “Delete untracked file”; not the buffer icon |
| Hunk apply corrupts the file | Fixtures for insert/delete/context; refuse binary; abort on apply error; no index write |
| Soft undo of a published commit | Refuse unless `Ahead` or `NoUpstream`; confirm copy names the parent subject |
| Soft undo vs History Restore | Different chrome; P5 tests assert no Hard reset |
| Stash pop conflicts | Error toast; leave stash; Conflicts helper already exists |
| File restore mistaken for revert | Copy: “Replace file with this version” → unstaged; does not move HEAD |
| Two protected surfaces in one commit | Split git then window; parent tracker lists both SHAs |
| Scope creep (abort merge, branches) | Non-goals; board Deferred already has branch-sessions |

Rollback: revert the phase commit(s). Do not leave half-wired hunk buttons on whole-file-only diffs.

---

## 8. Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | P6 shipped (`52de7a1` + `8db5661`) (2026-09-13) |
| 1.0.5 | P5 shipped (`7af2bbe` + `6e279d3`) (2026-09-13) |
| 1.0.4 | P4 shipped (`3896ee2` + `dd8c5f3`) (2026-09-13) |
| 1.0.3 | P3 shipped (`0e5eaef` + `45a3572`) (2026-09-13) |
| 1.0.2 | P2 shipped (`7b185eb`) (2026-09-13) |
| 1.0.1 | P1 shipped (`12f54ab` + `9b995d9`) (2026-09-13) |
| 1.0.0 | Program opened; P0 active (2026-09-13) |
