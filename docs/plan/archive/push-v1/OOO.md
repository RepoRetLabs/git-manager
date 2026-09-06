---
title: "push-v1 — order of operations"
description: Owns the safe-Push feature map, QA contracts, and phased order of operations for fetch-then-compare-then-pause before push.
version: "1.0.3"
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
last_updated: "2026-09-06"
---

# push-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — Fetch/Push explicit; Push fetches first; Pull is explicit merge; no force.  
**Predecessor:** [github-v3](../github-v3/OOO.md) (workspace features; archived). Git Pull / ahead-behind were parked here.

One **Push** action runs a diagnostic, then pushes only when that cannot overwrite remote commits.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current behavior](#2-current-behavior)
3. [Feature map](#3-feature-map)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [Verification](#7-verification)
8. [Docs and CHANGELOG on ship](#8-docs-and-changelog-on-ship)
9. [Risks and rollback](#9-risks-and-rollback)
10. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | **Push** is one primary-menu action. After local commits that are ahead of the remote branch, it publishes them. |
| G2 | Before a formal push, the action **fetches** the default remote, compares **HEAD** to the upstream tip (log HEAD / log origin), and **pauses** if a push would not fast-forward. |
| G3 | On pause, the user may **Pull** (merge upstream into HEAD) or **Cancel**. Existing Changes conflict chrome handles a conflicted merge. Force is not offered. |
| G4 | Fixtures a phase ships are **contracts** (qa-rules): same change set. Live github.com is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Force-push, `--force-with-lease`, rebase | Overwrite; M3 deny |
| Silent fetch on open, timer, FileMonitor, or GitHub mode enter | SECURITY |
| Auto-push after a successful Pull | User must see the merge first; click Push again |
| Removing standalone **Fetch** | Fetch-only remains useful; Push *also* fetches |
| GitHub-pane chrome, GitHub merge API | Git program, not github-v3 |
| Abort-merge as new chrome, stash | Later Git work |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Push never force-updates a remote branch.
Diagnostic fetch runs only from explicit Push (or existing Fetch).
Pull is merge of upstream into HEAD; no rebase; no hook execution.
Dirty or conflicted worktree refuses Pull.
After Pull, Push is not automatic.
Classify uses git2 graph (merge-base / descendant); not `git log` CLI.
Tests never open github.com. Token never in git config or logs.
```

---

## 2. Current behavior

| Surface | Today |
|---------|--------|
| Fetch | Primary menu. `fetch_remote` via `auth-git2`. Updates remote-tracking refs only. No merge. |
| Push | Confirm dialog, then `push_current_branch` (no force). Does **not** fetch first. libgit2 may still reject a non-fast-forward after the network round-trip. |
| Ahead / behind | Not computed. No pause. |
| Pull | Not implemented (M3 and github-v3 parked it). |
| Conflicts | Changes helper after a merge that already set `MERGE_HEAD`. |
| Auth | S6: HTTPS github.com may use libsecret `x-access-token` for Fetch/Push. SSH agent unchanged. |

The gap: a user can confirm Push while origin has commits they have not fetched, and only then see a git2 error — or, if they never fetched, push a stale picture of the remote.

---

## 3. Feature map

```text
M3         Explicit Fetch / Push (no pull)          [archived]
github-v3  Parked Pull / ahead-behind               [archived]
        │
        ▼
push-v1    Safe Push (this program)
        │
        ├─ S0  Annex + QA T1–T12                    [shipped]
        ├─ S1  Classify HEAD vs upstream            [shipped]
        └─ S2  Push diagnostic + Pull + SECURITY    [shipped]
```

| Phase | In the Push action | Needs | Must not |
|-------|--------------------|-------|----------|
| **S1** | Pure function: even / ahead / behind / diverged from two tips (and no-upstream). | `git.rs` graph; `file://` fixtures | Fetch, push, GTK |
| **S2** | Push: fetch → classify → even: toast; ahead: confirm then push; behind/diverged: pause with **Pull** or **Cancel** (no push). Pull = merge upstream into HEAD. Dirty/conflicted worktree refused. Merge conflict → existing Changes helper. Success does **not** auto-push. SECURITY Network/Writes **same change set**. | S1; existing Fetch auth helper | Rebase; force; auto-push; silent fetch |

**Classifier (locked):**

| Result | Meaning | Push? |
|--------|---------|-------|
| `Even` | HEAD == upstream tip | No (already published) |
| `Ahead` | Upstream is an ancestor of HEAD | Yes, after confirm |
| `Behind` | HEAD is an ancestor of upstream | No; offer Pull (fast-forward) |
| `Diverged` | Neither is an ancestor | No; offer Pull (merge) |
| `NoUpstream` | No remote-tracking ref yet | Yes, after confirm (same as today for first push) |

“log HEAD” / “log origin” in v1 is those two tips (id + subject) on the pause dialog, not a History list.

---

## 4. Constraint map

| Fact | Implication |
|------|-------------|
| `fetch_remote` does not merge | Diagnostic fetch is safe; Pull is a separate merge in the same S2 action |
| `push_current_branch` has no force | Keep as last line of defense after classify |
| No ahead/behind API yet | S1 is graph-only; no GTK |
| Merge exists in tests, not as product Pull | S2 is the first user merge-from-upstream |
| Conflicts helper already exists | S2 must not invent a second resolver |
| S6 HTTPS OAuth on Fetch/Push | Diagnostic fetch and Pull reuse that helper |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures |

**Surfaces**

| Surface | Paths |
|---------|--------|
| Graph / fetch / push / merge | `crates/app/src/git.rs` |
| Push / Pull chrome | `crates/app/src/window.rs` primary menu |
| Auth | existing `github_https_auth_for_fetch_push` |
| Trust | `SECURITY.md` (S2) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY (S2) |
| Execution | workboard · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map; PLAN-CONCEPT §8; README Operator prompts | Product Rust; CHANGELOG user-facing Push rewrite; SECURITY rewrite |
| **S1** | `git.rs` classify + T1–T4; `file://` fixtures | Fetch-from-Push; Pull; GTK; live github.com |
| **S2** | `window.rs` Push diagnostic fetch + pause; `git.rs` merge-from-upstream; T5–T12; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY | Rebase; auto-push; force; stash; silent fetch; live github.com |

---

## 5. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Helpers and tests **ship in the same change set**. Python: **skip**. Do not open `github.com` in tests.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Two `file://` tips: even, ahead, behind, diverged match the locked table | S1 | unit |
| T2 | Detached HEAD, unborn HEAD, or missing upstream are not classified as `Ahead` | S1 | unit |
| T3 | Classify does not fetch, push, or merge | S1 | unit |
| T4 | Readiness Debug/Display includes short ids; never token material | S1 | unit |
| T5 | Diagnostic fetch runs only from explicit Push (or existing Fetch). Not on open, timer, FileMonitor, or GitHub mode enter | S2 | unit |
| T6 | `Behind` or `Diverged` → `push_current_branch` is not called | S2 | unit |
| T7 | `Ahead` may push (no force). `Even` does not push | S2 | unit |
| T8 | Pause offers Pull and Cancel only (no Force). Pull is implemented in this phase, not a stub | S2 | unit |
| T9 | Pull refuses a dirty or conflicted worktree | S2 | unit |
| T10 | Pull is merge of upstream into HEAD; no rebase; conflict sets `MERGE_HEAD` | S2 | unit |
| T11 | Successful Pull does not call `push_current_branch` | S2 | unit |
| T12 | SECURITY Network / Writes rewritten in the same change set as first diagnostic fetch and first Pull | S2 | unit |

T5–T12 are **named** now. Fill fixture shapes when S2 is `active`. Do not implement them in S0/S1.

Manual (not Domain A/B), after S2:

1. Local ahead of origin: Push fetches, confirms, publishes.  
2. Origin has a commit you lack: Push fetches, pauses, does not push.  
3. Cancel on pause leaves HEAD and the remote unchanged.  
4. Pause → Pull with a clean tree fast-forwards or merges. Push is a new click.  
5. Dirty tree: Pull refused.  
6. Diverged merge conflict: Changes helper; Push still refused until resolved.  
7. Standalone Fetch still works. Entering GitHub mode still does not fetch.

---

## 6. Master order of operations

```text
S0 Register annex + QA T1–T12
   → Board + this file
        │
        ▼
S1 Classify HEAD vs upstream
   → T1–T4
        │
        ▼
S2 Push diagnostic + Pull
   → T5–T12; SECURITY rewrite; L4
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA before merge-from-upstream | Annex linked; S1 brief filled |
| **S1** | Graph | Classifier is the pause condition; no network in the unit | T1–T4 |
| **S2** | Push + Pull | One `confirm_push` rewrite; Pull is not a stub; one SECURITY rewrite | T5–T12 |

Tracker for S1 is filled when S1 is `active`.

### Active phase brief

S0 is **`done`** (`216fdf8`). S1 is **`done`** (`122c93d`). S2 is **`done`** this change set.

### S1

| Field | Value |
|-------|--------|
| **Current state** | `classify_push_readiness` returns Even / Ahead / Behind / Diverged / NoUpstream. Push UI still does not call it. |
| **Issue** | Pause and Pull need a single locked classifier. |
| **Fix** | `git.rs` function: given repo path (or two Oids + ancestry), return Even / Ahead / Behind / Diverged / NoUpstream / error. `file://` fixtures T1–T4. |
| **Allow** | `git.rs` classify + tests; this annex; workboard |
| **Deny** | Fetch-from-Push; Pull; window.rs Push rewrite; SECURITY; live github.com |
| **Exit** | T1–T4; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 7. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1–S2** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (that phase’s T-ids) |
| **S2** | SECURITY author checklist (network + writes) |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | None (no user-visible change) |
| S2 | CHANGELOG + README + PLAN-CONCEPT + `git-mgr(1)` + SECURITY Network / Writes |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Pull scope explosion (rebase, abort, stash) | Non-goals; merge only |
| Auto-push after pull hides the merge | T11 |
| Dirty pull overwrites worktree | T9 |
| SECURITY drift on first merge | T12 same change set |
| Removing Fetch menu | Non-goal; keep it |
| Classifier vs libgit2 push disagreement | Push stays no-force |

Rollback: S1 unused if S2 never ships. S2 unused if the user still Fetches by hand and never Pulls.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | S2: Push diagnostic + Pull + T5–T12 + SECURITY (2026-09-06) |
| 1.0.2 | S1: classify HEAD vs upstream + T1–T4 (2026-09-06) |
| 1.0.1 | Merge former S3 into S2 (Pull + SECURITY same set as diagnostic fetch; no stub Pull) (2026-09-06) |
| 1.0.0 | S0: safe-Push map + QA T1–T12 (2026-09-06) |
