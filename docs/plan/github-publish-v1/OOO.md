---
title: "github-publish-v1 — order of operations"
description: Owns the evaluation, locked PublishNeed model, express create field set, QA T1–T19, and phased order of operations for dynamic Push (create-if-missing) then push.
version: "1.0.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-19"
---

# github-publish-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — Fetch/Push/Create explicit; tokens in libsecret; no force.  
**Predecessors:** [push-v1](../archive/push-v1/OOO.md) (fetch-then-classify) · [github-v3](../archive/github-v3/OOO.md) S3 (`POST /user/repos`, optional origin, no push).

Primary-menu **Push** publishes the open worktree to github.com. When this tree has **no matching GitHub remote**, one confirmed dialog creates the repository and pushes. Create stays thorough (name, visibility, description, owner) and one-screen.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked publish model](#3-locked-publish-model)
4. [Express create field set](#4-express-create-field-set)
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
| G1 | **Push** is dynamic: existing [push-v1](../archive/push-v1/OOO.md) path when a usable remote exists; otherwise a signed-in **Create and push** path. |
| G2 | “No matching repository” is a **local remotes** fact (no github.com remote, or that remote’s repo is missing), not folder-name equality. |
| G3 | Create is **one Adwaita dialog**: required name, visibility (default Private), optional description, read-only owner. `auto_init` stays false. Then origin (if missing) and push in that same confirm. |
| G4 | Standalone **Create repository** keeps create-without-push. It shares the form; it does not auto-push. |
| G5 | Fixtures a phase ships are **contracts** (qa-rules): same change set. Live github.com is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| GitHub Pages / Actions deploy | “Site” here is github.com, not Pages |
| Force-push, `--force-with-lease`, rebase | push-v1 / SECURITY |
| Org `POST /orgs/{org}/repos` | v1 is `POST /user/repos` under the signed-in login |
| Templates, `gitignore_template`, `license_template`, `auto_init: true` | Extra blobs; first-push conflicts |
| Silent list/create/push on open, timer, FileMonitor, or GitHub tab enter | SECURITY |
| Overwriting `origin` | github-v3 T12 |
| Auto-push after standalone Create, or after Pull | User must confirm publish |
| Push chrome on Unstaged/Staged (GitHub **tab** = local changes) | Wrong surface; primary menu + GitHub **home** |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Push never force-updates a remote branch.
Create-and-push is UserConfirm only. Diagnostic fetch stays UserAction.
Folder basename is never a match key (github picker T1–T6).
auto_init is always false when the open tree will be pushed.
Origin URL is github.com HTTPS with no userinfo or token.
Unborn HEAD refuses Create-and-push (need a commit).
Tests never open github.com. Token never in git config, logs, or Debug.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| Primary-menu **Push** | Requires remotes. Empty remotes → toast “No remotes configured.” Else fetch → classify → confirm / pause Pull. | Cannot publish a local-only tree. Fetch failure (including 404) aborts; no create. |
| **Create repository** (GitHub home, signed-in) | `POST /user/repos` `{name, private, auto_init:false}`. Optional origin (no overwrite) or empty projects folder. **Does not push.** Private switch defaults **off** (public). No description. | Express publish needs create **and** push; privacy-first default; description. |
| Match | `github_picker_badge` / `github_picker_uncloned`: ASCII case-insensitive `owner/name` vs cached list. Folder basename is not a key. | Push does not call this. Cache miss is not treated as “create”. |
| GitHub **tab** | Unstaged / Staged / Stash / commit (`RepoTab::Commits`). No Push. | Do not add Push here. |
| GitHub **home** | Sign-in, Open/Compare/PR, Refresh, Create, PR/issue lists. | May show Push / Create and push in S3; not a second classifier. |
| Auth | HTTPS github.com Fetch/Push may use libsecret `x-access-token`. Create needs Repository Administration (write). | Reuse. No new App secret. |

**Why not “always Refresh then GET /repos on Push”:** listing is `UserRefresh` / first Ctrl+O expand. Push must not grow a silent inventory GET. Existence is: local github.com remote present, or POST 422 if the name is taken.

**Why not folder-name match:** a folder `git-manager` must not be treated as `login/git-manager` on github.com. Suggestion only.

**Why `auto_init` stays false:** a README commit on GitHub makes the first push non-fast-forward. push-v1 would then pause for Pull against an unrelated root.

---

## 3. Locked publish model

Pure function (S1). Inputs: local remotes, signed-in login (public string), optional cached `GithubRemoteRepo` list, optional folder basename. **No transport.**

| `PublishNeed` | When | Push does |
|---------------|------|-----------|
| `PushExisting` | Any remote exists **and** it is not the missing-on-site create case below | Existing push-v1 (`confirm_push`) |
| `CreateAndPush` | No remotes, **or** github.com origin whose `owner` equals the login and fetch/classify cannot see a repo (404 / no tracking after a failed fetch that is “not found”) | Express dialog → POST → `add_origin` if missing → `push_current_branch` (skip diagnostic fetch) |
| `SignInFirst` | `CreateAndPush` would apply but login/token is empty | Toast Sign in; no POST |
| `RefuseUnborn` | `CreateAndPush` would apply but HEAD is unborn/detached | Toast; no POST |
| `RefuseOtherOwner` | github.com remote owner ≠ login | Do not POST as that owner. Toast: create under your account (new name) or keep PushExisting if fetch works |

Cache list is **advisory**: if it already contains `login/name`, the dialog still opens but Create stays enabled only after the user changes the name (T15). Cache empty is not “no match.”

**Name suggestion (not identity):** origin repo name if a github.com remote parses; else folder basename if `is_clone_folder_name`; else empty (user types).

**Owner (v1):** signed-in login, read-only. Not orgs.

Classifier vs UI:

```text
Push clicked
  │
  ├─ remotes usable → push-v1 (fetch / Even / Ahead / Pull)
  ├─ no remotes + signed in + born HEAD → Create and push
  ├─ github.com origin, owner==login, fetch not-found → Create (keep origin)
  ├─ signed out + no remotes → Sign in
  └─ unborn / other-owner → refuse as locked
```

---

## 4. Express create field set

One `AlertDialog` extra child (`boxed-list`). Not a wizard.

| Field | Control | Default | POST |
|-------|---------|---------|------|
| Name | `AdwEntryRow` | Suggestion above | `name` (required; `github_path_segment` / `is_clone_folder_name`) |
| Owner | Dim label | Signed-in login | Not sent (`/user/repos`) |
| Description | `AdwEntryRow` | Empty | `description` if non-empty; omit if blank |
| Visibility | `AdwSwitchRow` **Private** | **On** (private) | `private: true/false` |
| `auto_init` | Hidden | `false` | Always `false` |
| License / gitignore / template | Hidden | — | Omit |
| Set origin | Hidden on Create-and-push | On iff no origin | `add_origin` after 201; never overwrite |
| Create empty folder | Standalone Create only | Unchanged | Not on the Push path |

**Primary response**

| Entry | Suggested button | After 201 |
|-------|------------------|-----------|
| Push → Create-and-push | **Create and push** | origin if needed; `push_current_branch`; no second Push dialog |
| GitHub home **Create repository** | **Create** | origin / folder as today; **no** push |

Private default **on** is a visible change for the shared form (today Create defaults public). Privacy-first; S3 L4.

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| `confirm_push` toasts on empty remotes | S3 rewrites that branch only; do not fork a second Push action |
| `create_user_repo` is name+private+optional description | S3 posts that body; keep parse/error T11 shape |
| `add_origin` refuses existing and `@` | Create-and-push with origin already set skips add |
| Diagnostic fetch fails closed | Missing github.com repo must not use fetch-then-classify; skip fetch after 201 |
| `github_create_repo_is_allowed` is `UserConfirm` | Create-and-push uses that; diagnostic fetch stays `UserAction` |
| GitHub tab is local changes | Push stays primary menu; optional GitHub **home** button in S3 |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures |

**Surfaces**

| Surface | Paths |
|---------|--------|
| PublishNeed / suggestion | `src/github/chrome.rs` (S1) |
| Create JSON | `src/github/clone.rs` · `GitHubClient::create_user_repo` (S2) |
| Origin | `src/git/resolve.rs` `add_origin` (reuse) |
| Push / fetch / classify | `src/git/remote.rs` · `src/app/window/repo_watch.rs` (S3) |
| Dialogs | `src/app/window/github_home.rs` (S3; share extra child) |
| Protocol tests | `src/github/tests.rs` |
| Catalog | `src/github/README.md` (new helper names) |
| Trust / verbs | `SECURITY.md` · `CLI-GUIDE.md` (S3) |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map | Product Rust; user-facing CHANGELOG; SECURITY rewrite |
| **S1** | `chrome.rs` PublishNeed + suggestion + T1–T6; tests | POST; fetch; GTK; live github.com |
| **S2** | `clone.rs` body/parse + optional description; client signature; T7–T8 | GTK; Push rewrite; templates; `auto_init true`; live github.com |
| **S3** | `confirm_push` branch; shared dialog; create-then-push; GitHub home Push optional; T9–T19; L4 + SECURITY | Force; origin overwrite; org POST; silent list on Push; GitHub-tab Push; auto-push after standalone Create |

---

## 6. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Helpers and tests **ship in the same change set**. Python: **skip**. Do not open `github.com` in tests.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | No remotes + non-empty login + born HEAD → `CreateAndPush` | S1 | unit |
| T2 | github.com remote present → `PushExisting` even if the cache is empty or lacks that slug | S1 | unit |
| T3 | Only non-github remotes → `PushExisting` (no create) | S1 | unit |
| T4 | Folder basename is the name suggestion only; it does not flip `PublishNeed` | S1 | unit |
| T5 | github.com remote owner ≠ login → not `CreateAndPush` | S1 | unit |
| T6 | Unborn/detached + no remotes → `RefuseUnborn` (not create) | S1 | unit |
| T7 | Body: `name`, `private`, `auto_init: false`; `description` only when non-empty; no license/gitignore keys | S2 | unit |
| T8 | Empty or `a/b` name is error (existing path-segment rule) | S2 | unit |
| T9 | Create-and-push allowed only for `UserConfirm`; not open, timer, mode enter, or picker open | S3 | unit |
| T10 | After create, origin is github.com HTTPS; no `@`; existing origin is not replaced | S3 | unit |
| T11 | After 201, diagnostic fetch is not called; `push_current_branch` may run (no force) | S3 | unit |
| T12 | Fetch not-found + origin github.com + owner==login → create keeps origin (`add_origin` not called) | S3 | unit |
| T13 | Empty login + no remotes → no POST | S3 | unit |
| T14 | SECURITY Network / Writes name Create-and-push in the same change set as first create-then-push | S3 | docs+unit |
| T15 | Suggested name already in the cache → Create disabled until the name changes; 422 `message` shown; no automatic second POST | S3 | unit |
| T16 | Publish dialog Private switch defaults on | S3 | unit |
| T17 | One confirm covers create + origin-if-needed + push (no second Push dialog) | S3 | unit |
| T18 | Standalone Create still does not call `push_current_branch` | S3 | unit |
| T19 | With remotes, `push_action` / Even / Ahead / Pull still match push-v1 (no force) | S3 | unit |

T9–T19 are **named** now. Fill fixture shapes when S3 is `active`. Do not implement them in S0–S2.

Manual (not Domain A/B), after S3:

1. Local-only tree, signed in, one commit: Push → Create and push → repo on github.com, origin set, branch published.  
2. Cancel leaves GitHub and git config unchanged.  
3. Signed out, no remotes: Sign in toast; no POST.  
4. Existing origin: Push still fetch-then-classify (ahead publishes; behind pauses).  
5. Standalone Create still does not push.  
6. Name taken: error; origin not set.  
7. Entering the GitHub tab still does not open a socket.

---

## 7. Master order of operations

```text
S0 Register annex + QA T1–T19
   → Board + this file
        │
        ▼
S1 PublishNeed classify
   → T1–T6
        │
        ▼
S2 Create JSON (description, auto_init false)
   → T7–T8
        │
        ▼
S3 Dynamic Push + shared express dialog
   → T9–T19; SECURITY; L4
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA before network writes | Annex linked; S1 brief filled |
| **S1** | Classify | Push branch condition with no GTK | T1–T6 |
| **S2** | Protocol | Dialog must POST a locked body | T7–T8 |
| **S3** | Chrome | One `confirm_push` rewrite; one SECURITY rewrite | T9–T19 |

Defer per-phase implementation detail until that phase is `active` on the board.

### Active phase brief

S0 is **`done`** (`b83d3d8`). S1 is **`done`** (`a9d9dce`). S2 is **`done`** this change set. S3 is **`open`**.

### S3

| Field | Value |
|-------|--------|
| **Current state** | Push toasts on empty remotes. Create dialog is name+private (public default), no description, no push. `github_publish_plan` and create JSON are ready. |
| **Issue** | Push does not branch on `PublishNeed`. Create-and-push is not one confirm. |
| **Fix** | `confirm_push` uses `PublishNeed`; shared express dialog (Private default on, optional description); 201 then origin-if-needed and push, skip diagnostic fetch. T9–T19; SECURITY + CLI-GUIDE. |
| **Allow** | `src/app/window/repo_watch.rs` · `src/app/window/github_home.rs` · tests T9–T19 · CLI-GUIDE · SECURITY · CHANGELOG · this annex · workboard |
| **Deny** | Force; origin overwrite; org POST; silent list on Push; GitHub-tab Push; auto-push after standalone Create; live github.com |
| **Exit** | T9–T19; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 8. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1–S3** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (that phase’s T-ids) |
| **S3** | SECURITY author checklist (network + writes); CLI-GUIDE verbs |

Do not claim complete if a **declared** gate was skipped or failed. Do not invent `meson test` as Domain A/B.

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | RULES map + workboard + this annex; no user-facing CHANGELOG list claim |
| S1 | `src/github/README.md` if a public helper is named |
| S2 | `src/github/README.md` create-body fields |
| S3 | CHANGELOG · CLI-GUIDE (Push + Create) · SECURITY Network/Writes · `src/github/README.md` · window catalog if chrome helpers are named |

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Folder name treated as GitHub identity | T4 |
| `auto_init` README vs first push | Hidden false; T7 |
| Org / other-owner create | T5; non-goal |
| Silent GET /user/repos on Push | Match is local remotes; T9 |
| Second Push dialog after create | T17 |
| Standalone Create starts pushing | T18 |
| Private default surprise | T16; CLI-GUIDE |
| Fetch 404 vs auth failure | Only not-found + owner==login enters create; other fetch errors stay toasts |
| Force via new refspec | T11 / T19; `push_current_branch` stays no-force |

Rollback: S1 unused if S3 never ships. S3 unused if the user still Creates then Pushes by hand.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | S2: create-repo optional description + T7–T8 (2026-09-19) |
| 1.0.1 | S1: `PublishNeed` + `github_publish_plan` + T1–T6 (2026-09-19) |
| 1.0.0 | S0: evaluation, PublishNeed, express fields, QA T1–T19 (2026-09-19) |
