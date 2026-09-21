---
title: "github-sync-v1 — order of operations"
description: Owns goals, the locked combined Pull/Push model, QA contracts, and phased order of operations so the GitHub account slide-down (Ctrl+Shift+G) mirrors catalog Pull assist without silent network.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-20"
---

# github-sync-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests and fixtures a phase ships are contracts (same change set). Live github.com is manual, not Domain A/B.

The GitHub **tab** is still Unstaged/Staged. The **account slide-down** (username control / **Ctrl+Shift+G**) is the in-repo twin of the **GitHub repositories** catalog (**Ctrl+Shift+O**): About, Open from GitHub, and a **single** primary that runs Pull or Push in a fixed priority. Duplicate chrome on two surfaces is intentional.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked sync model](#3-locked-sync-model)
4. [Runtime order of operations](#4-runtime-order-of-operations)
5. [Constraint map](#5-constraint-map)
6. [QA contracts](#6-qa-contracts)
7. [Master order of operations](#7-master-order-of-operations)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Ctrl+Shift+G / the signed-in account slide-down exposes the **same Pull family** as the catalog: Checking for updates, Pull, Cannot pull (dirty file list), Resolve conflicts then the merge helper, Pull complete. |
| G2 | Pull and Push are **one primary** on that page (existing pill). Label and click follow [Locked sync model](#3-locked-sync-model). Never two independent suggested buttons. |
| G3 | Catalog (Ctrl+Shift+O) **keeps** Open / Clone / Pull. It does not gain Push. Shared assist helpers are parameterized (continue action), not copy-pasted dialogs. |
| G4 | Dirty + Pull needed uses the catalog **Cannot pull** chrome (title-2, Undo-style Files list, 630px). On the slide-down the primary continue is **Review changes** (close the cover, stay on this worktree’s Unstaged). Catalog continue stays **Open repository**. |
| G5 | Fixtures a phase ships are **contracts**. Tests never open github.com. |

### Non-goals (must not)

| Item | Why |
|------|-----|
| Clone / catalog Refresh / repo list on the slide-down | This tree is already local; list stays Ctrl+Shift+O |
| Auto-push after Pull | User confirms Push as a second click |
| Force-push, rebase, `--force-with-lease` | push-v1 / SECURITY |
| Silent `ls-remote`, fetch, or Pull on GitHub **tab** enter, timer, FileMonitor, or Ctrl+O open | SECURITY |
| Changing Ctrl+O GitHub-mark pulse | library-github-pulse-v1 shipped |
| Org create, Pages, PR/issue lists on the slide-down | Deferred |
| Full-file rewrite of `library_picker.rs` / `files_changes.rs` / `github_home.rs` | Continuity |

### Invariants (hard)

```text
Do not start a product phase until it is active on the workboard.
github_picker_open_uses_transport() == false
github_mode_enter_uses_transport() == false
Account ls-remote is UserAction | FirstEnter (Ctrl+Shift+G / opening the cover), not ModeEnter.
Pull is UserConfirm (button click). Fetch+merge is fetch_and_pull_upstream (same as catalog).
Push never force-updates a remote branch.
After Pull, reclassify; if ahead, the primary becomes Push (no auto-push).
Tests never open live github.com. Tokens never in git config, logs, or Debug.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| **Ctrl+Shift+O catalog** | About, Open/Clone/Pull, `ls-remote` on cloned row select, Cannot pull, Resolve conflicts, Pull complete | Keep. Extract shared assist so account can call it. |
| **Ctrl+Shift+G slide-down** | About + Edit, stats, Open from GitHub, **Push** / Create-and-push, Pushing… bar | No Pull, no check spinner, no Cannot pull. Push still pauses with a toast/dialog when behind (`PauseForPull`) instead of offering Pull on the same control. |
| **Push click** (`confirm_push`) | Diagnostic fetch → classify → Confirm / PauseForPull / even toast | PauseForPull should become the same Pull path (and dirty assist) as catalog, then Push if still ahead. |
| **Idle Push copy** | Disabled “All commits are Pushed” when ahead is 0 | Idle stays that copy only when tracking is even **and** Pull is not needed. If behind, label is **Pull**, suggested. |
| **GitHub tab lists** | Unstaged/Staged/Stash | Unchanged. Sync chrome stays on the account page. |

**Why not two buttons (Pull beside Push):** user asked to combine them because git order is dependent (cannot safely Push while behind/diverged; cannot Pull a dirty tree). One primary whose next verb is the next legal step.

**Why not auto-push after Pull:** Create-and-push is already one confirm for create+push. Pull+Push across a merge is two user intents (integrate vs publish).

**Why Review changes on the slide-down:** catalog Cannot pull must open a *different* worktree. The slide-down is already that worktree; Open repository would no-op. Closing the cover lands on Unstaged so the user can commit, stash, or discard, then Pull again.

---

## 3. Locked sync model

Classifier `github_sync_plan` (protocol, `src/github/chrome.rs`) from local facts plus optional `CatalogUpdateNeed`. **No sockets.** First matching row wins.

| Priority | `GithubSyncNeed` | When | Primary label | Click |
|----------|------------------|------|---------------|-------|
| 0 | `CreateAndPush` | Existing `PublishNeed::CreateAndPush` | Push N Commits (current create copy) | Create-and-push dialog |
| 1 | `Conflicts` | `status.has_conflicts()` | Resolve conflicts | Conflict assist → merge helper (already in this tree) |
| 2 | `PullDirty` | Pull needed **and** dirty/uncommitted | Pull | Cannot pull dialog; continue **Review changes** |
| 3 | `Pull` | Behind, diverged, or `CatalogUpdateNeed::Fetch`/`Pull` | Pull | Confirm → `fetch_and_pull_upstream` |
| 4 | `Push` | Ahead only (`unpublished_ahead > 0`) | Push N Commits | Existing confirm Push (not a force) |
| 5 | `Idle` | Even, not dirty-for-pull, not conflicts | All commits are Pushed | Disabled |

**Pull needed** (local, no fetch): `PushReadiness::Behind` or `Diverged`, or `unpublished_ahead_behind` behind > 0. After an explicit check, `CatalogUpdateNeed::Fetch` or `Pull` also counts.

**UI-only overlay** (not an enum row stored as need): while `ls-remote` runs, the primary is disabled **Checking for updates** with the same spinner pattern as the catalog (`GITHUB_CATALOG_CHECKING`). Do not overlay Checking on `CreateAndPush`.

Shared copy: reuse `GITHUB_CATALOG_PULL`, `GITHUB_CATALOG_CHECKING`, `GITHUB_CATALOG_PULL_COMPLETE`, dirty/conflict headings. New account continue label: **Review changes** (not Open repository).

Username Invertocat unpublished class stays **ahead-only** (Push). Do not recolor it for Pull in this program.

---

## 4. Runtime order of operations

Paint (no sockets):

```text
Open cover / Ctrl+Shift+G
  → paint About from about.json
  → paint primary from github_sync_plan(local graph, no remote oid)
  → if signed in and not CreateAndPush: ls-remote off GTK thread
        (UserAction | FirstEnter; same allowlist as catalog row select)
  → apply CatalogUpdateNeed; relabel Pull vs Push vs Idle
```

Click (UserConfirm):

```text
CreateAndPush → present Create and push
Conflicts     → Resolve conflicts assist → merge helper
PullDirty     → Cannot pull (file list) → Review changes (close cover)
Pull          → fetch_and_pull_upstream
                ├ success → toast Pull complete → reclassify
                │            if Push → suggested Push N (stop; no auto-push)
                ├ dirty error → Cannot pull
                └ merge in progress → Resolve conflicts
Push          → existing confirm_push / progress bar
Idle          → no-op (disabled)
```

Catalog row Pull is **unchanged** except it calls the shared assist with continue = Open repository.

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| `push_action` already PauseForPull on behind/diverged | Account primary must offer Pull instead of only pausing Push |
| Catalog Pull is `fetch_and_pull_upstream` | Reuse; do not add a second merge implementation |
| `present_github_catalog_pull_dirty` hard-codes Open repository | Parameterize continue label + callback |
| Sidebar max 300px | Primary stays heading/pill in `account_actions`; dialogs are AdwDialog like catalog |
| Window shell is continuity-protected | Surgical edits in `github_home.rs`, `library_picker.rs`, `files_changes.rs`, `repo_watch.rs` |
| About GET already FirstEnter on cover open | ls-remote may join that open; still not ModeEnter |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/github-sync-v1/` |
| Protocol | `src/github/chrome.rs`, `src/github/tests.rs`, `src/github/mod.rs` comments |
| Git classify | `src/git/remote.rs` only if a pure helper is missing (prefer chrome plan over new git verbs) |
| Account UI | `src/app/window/github_home.rs`, `files_changes.rs` (bar copy), `repo_watch.rs` (dispatch) |
| Catalog assist | `src/app/window/library_picker.rs` (parameterize, do not restyle) |
| L4 | CLI-GUIDE, SECURITY, CHANGELOG, window/github catalogs |

---

## 6. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `github_sync_plan` CreateAndPush wins over ahead/behind | S1 | unit |
| T2 | Conflicts wins over Pull/Push | S1 | unit |
| T3 | Dirty + behind → `PullDirty`; clean behind → `Pull` | S1 | unit |
| T4 | Diverged → `Pull` (not Push) | S1 | unit |
| T5 | Ahead only, even tracking → `Push`; even + ahead 0 → `Idle` | S1 | unit |
| T6 | `CatalogUpdateNeed::Fetch`/`Pull` with clean tree → `Pull`; Current + ahead 0 → `Idle` | S1 | unit |
| T7 | `github_sync_is_allowed(PickerOpen)` / `ModeEnter` / `Timer` / `OpenRepo` false; FirstEnter \| UserAction for check; UserConfirm for Pull | S1 | unit |
| T8 | `github_picker_open_uses_transport` and `github_mode_enter_uses_transport` stay false | S1 | unit (keep) |
| T9 | Catalog dirty dialog still `Dialog::builder`, title-2, `undo_path_list`, Open repository default | S2 | WINDOW |
| T10 | Shared assist takes continue id/label; catalog still Open repository; account path uses Review changes | S2 | WINDOW |
| T11 | Account primary source has Checking / Pull / Push N / All commits are Pushed; no second Pull button beside Push | S3 | WINDOW |
| T12 | Cover open / Ctrl+Shift+G starts `ls-remote` off thread; Ctrl+2 tab enter does not | S3 | WINDOW |
| T13 | Successful Pull toasts Pull complete and does not call push | S3 | WINDOW |
| T14 | `push_action` still has no force; confirm Push unchanged for `GithubSyncNeed::Push` | S3 | unit + WINDOW |
| T15 | CLI-GUIDE / SECURITY / CHANGELOG: check is FirstEnter; Pull/Push explicit; tab enter still no sockets | S3 | L4 |

---

## 7. Master order of operations

```text
S0  Register annex + board. No product Rust.
        │
        ▼
S1  github_sync_plan + T1–T8 (protocol only)
        │
        ▼
S2  Parameterize catalog Cannot pull / conflicts continue (T9–T10)
        │
        ▼
S3  Account combined primary + check + dispatch + L4 (T11–T15)
        │
        ▼
Done  Archive annex
```

### S0 brief

| Field | Value |
|-------|--------|
| **Current state** | Board primary none; catalog has Pull assist; slide-down has Push only |
| **Issue** | No execution contract for combined Pull/Push on Ctrl+Shift+G |
| **Fix** | Register this annex and point the board at it |
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/github-sync-v1/`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product Rust; L4 behavior claims |
| **Exit** | Board Optional annex links here; S0 `done` |

### S1 brief

| Field | Value |
|-------|--------|
| **Current state** | Slide-down Push uses `PublishNeed` / `unpublished_ahead` only. Catalog has `CatalogUpdateNeed`. No combined classifier. |
| **Issue** | Account primary cannot choose Pull vs Push vs Cannot pull without a socket-free plan. |
| **Fix** | Add `GithubSyncNeed` + `github_sync_plan` + check/pull allowlists. T1–T8 in `src/github/tests.rs`. |
| **Allow** | `src/github/chrome.rs`, `src/github/tests.rs`, `src/github/mod.rs` comments, `src/github/README.md` |
| **Deny** | GTK; catalog Pull rewrite; auto-push; `docs/WORKBOARD.md` |
| **Exit** | T1–T8; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2 brief

| Field | Value |
|-------|--------|
| **Current state** | Cannot pull hard-codes Open repository; conflict assist always `open_github_catalog_local`. |
| **Issue** | Account slide-down cannot reuse assist without opening a different worktree. |
| **Fix** | Parameterize continue label + callback. Catalog default remains Open repository. Add `GITHUB_SYNC_REVIEW_CHANGES`. T9–T10. |
| **Allow** | `src/app/window/library_picker.rs`, `src/app/window/picker_size.rs`, `src/github/chrome.rs` (Review changes constant only), `src/app/window/README.md` |
| **Deny** | Account Pull wiring; auto-push; `docs/WORKBOARD.md`; full rewrite of library_picker.rs |
| **Exit** | T9–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3 brief

| Field | Value |
|-------|--------|
| **Current state** | Classifier and parameterized assist exist. Slide-down still paints Push from ahead only; `win.push` is confirm_push. |
| **Issue** | Ctrl+Shift+G does not check, Pull, or Cannot pull. |
| **Fix** | Combined primary from `github_sync_plan`; ls-remote on cover open; dispatch Pull/Push/assist; L4 T11–T15. |
| **Allow** | `src/app/window/{github_home.rs,files_changes.rs,repo_watch.rs,session.rs,picker_size.rs}`, `src/tools/pane_tests.rs` if WINDOW oracles live there, L4 CLI-GUIDE/SECURITY/CHANGELOG, window/github READMEs |
| **Deny** | Second Pull button; auto-push; ModeEnter sockets; Ctrl+O pulse; workboard (parent); full rewrites |
| **Exit** | T11–T15; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 8. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; relative links; annex directory index |
| **S1–S3** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| **S3** | SECURITY: tab enter still no sockets; Pull/Push/check explicit |

Python Nautilus gates only if that surface is touched (it is not).

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 owners |
|-------|-----------|
| **S0** | — (board/annex only) |
| **S1** | github README if the classifier is public in that catalog |
| **S2** | window README if assist signatures are described |
| **S3** | CLI-GUIDE, SECURITY, CHANGELOG, window README, github README |

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| PauseForPull dialog leftover after combined primary | S3 must route behind/diverged through Pull; keep PauseForPull only if check fails |
| Catalog Open repository regresses | T9 string gates; S2 parameter default is catalog continue |
| ls-remote on every GitHub tab enter | T7/T12; allowlist excludes ModeEnter |
| Auto-push after Pull | T13; classifier returns Push for a **new** click |
| Continuity blast in `library_picker.rs` | Parameterize assist only; no full rewrite |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Register S0: combined Pull/Push on Ctrl+Shift+G (2026-09-20) |
