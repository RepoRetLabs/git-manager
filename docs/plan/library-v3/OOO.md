---
title: "library-v3 — order of operations"
description: Owns the Ctrl+O GitHub integration map, QA contracts, and phased order of operations for matching cloned remotes and listing uncloned GitHub repos.
version: "1.0.0"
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
last_updated: "2026-09-06"
---

# library-v3 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — Ctrl+O does not open GitHub sockets; clone is confirmed `auth-git2` into the projects grant; tokens stay in libsecret.  
**Predecessor:** [library-v2](../archive/library-v2/OOO.md) (Repositories vs Folders). GitHub clone list: [github-v3](../archive/github-v3/OOO.md) S2 (GitHub pane only).

Once signed in, GitHub repositories are listed only under the GitHub sidebar. This program puts that list into **Ctrl+O**: cloned matches get an indicator; uncloned repos sit in their own group below Repositories and above Folders; activating an uncloned row confirms clone and moves the worktree into Repositories.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current behavior](#2-current-behavior)
3. [Locked picker](#3-locked-picker)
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
| G1 | Ctrl+O **Repositories** rows that match a signed-in GitHub repo (local `github.com` remote slug equals a cached `GET /user/repos` slug) show an **indicator** that the worktree is that GitHub repository. |
| G2 | GitHub repos that are **not** cloned locally appear in their own **GitHub** group: below Repositories, above Folders, above **Change Repo Folder**. |
| G3 | Activating an uncloned GitHub row **confirms** clone into `{projects-folder}/{name}` (`auth-git2`, existing grant jail). After success the worktree is in Repositories (with indicator) and is gone from the GitHub group. |
| G4 | Fixtures a phase ships are **contracts** (qa-rules): same change set. Live github.com is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Silent `GET /user/repos` on Ctrl+O, repo open, timer, FileMonitor, or GitHub mode enter | SECURITY (github-v2 / github-v3) |
| Listing GitHub repos on Sign in or app start | Sign in already does `GET /user`; list stays **Refresh** |
| Using the OAuth token as git clone credentials | github-v3 S2: clone is `auth-git2`; S6 is Fetch/Push only |
| Removing the GitHub-pane repo list / Refresh | Pane remains the Refresh source and can still Clone |
| Matching by folder name only | Slug comes from local remotes (`github_repo_from_remotes`) |
| PKCE, loopback, WebKit, `gh`, `client_secret` | github-v1 |
| Writing the token into a remote URL, git config, or logs | SECURITY |
| `MimeType=inode/directory` | Denied |
| Calling the projects folder a sandbox | Honesty |
| Reopening pane-v1, github-v3 features, or Initiate Git | Out of scope |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Opening Ctrl+O does not GET /user/repos, clone, or fetch.
github_picker_open_uses_transport() == false.
github.rs partition does not fetch, clone, or write.
git.rs must not import github.rs.
Clone is UserConfirm into the projects grant; dest name is the GitHub repo name.
Uncloned group membership is slug match, not folder-name match.
Signed out (empty cache): no indicators, no GitHub group.
Tests never open github.com. Tests never write the developer keyring unless skipped.
```

---

## 2. Current behavior

| Surface | Today |
|---------|--------|
| Ctrl+O | **Repositories** (first-level worktrees) then **Folders** then **Change Repo Folder**. Session-dot prefix for an open Tools terminal. No GitHub chrome. |
| Listing | `stat` of `.git` only. Does not parse gitdir or read remotes until Open. |
| GitHub pane | Signed in: **Refresh repositories** (`GET /user/repos`) fills `github_repos`. Rows Clone after confirm into `{grant}/{name}` via `auth-git2`. |
| Match | None. A local clone of `owner/name` is a plain Repositories row. The same repo still appears on the GitHub pane. |
| Network allow | `github_list_repos_is_allowed` is **UserRefresh** only. `github_clone_is_allowed` is **UserConfirm** only. Mode enter does not use transport. |

The gap: after Sign in, the GitHub repository list exists only in the GitHub sidebar. Ctrl+O cannot show which local worktrees are those GitHub repos, and cannot clone an uncloned GitHub repo without leaving the picker.

---

## 3. Locked picker

```text
┌─ Ctrl+O overlay ─────────────────────────────────────────┐
│ Repositories                                             │
│   [worktree rows]                                        │
│   match (local github.com slug in cache) → prefix mark   │
│ GitHub     ← signed in and uncloned (or empty Refresh)   │
│   [owner/name rows]  Enter → confirm Clone               │
│ Folders            ← hidden when there are none          │
│ [ Change Repo Folder ]                                   │
└──────────────────────────────────────────────────────────┘
```

Keyboard: existing Up/Down/Home/End/typeahead. Nav order is **repositories → GitHub rows → folder rows → Change Repo Folder**. Enter on a repository opens it. Enter on a GitHub row starts confirm-clone (S2). Enter on a Folder row is still Initiate Git.

**Match (locked):**

| Local remotes | Slug in `github_repos` cache | Repositories row | GitHub group |
|---------------|------------------------------|------------------|--------------|
| `github.com` owner/name | yes | indicator | omit that slug |
| `github.com` owner/name | no | no indicator | — |
| no `github.com` remote | — | no indicator | — |
| — | not among local slugs | — | uncloned row |

Slug compare is ASCII case-insensitive on owner and name. Prefer `origin` when it is github.com, else the first github.com remote ([`github_repo_from_remotes`](../../../crates/app/src/github.rs)). Folder basename is **not** a match key.

**Cache:** in-memory `github_repos` from GitHub-pane **Refresh** (existing). Opening Ctrl+O reads that cache; it does not refresh it. Signed out or empty cache: no indicators and no uncloned rows. S2 may show one **Refresh repositories** row in the GitHub group when signed in and the cache is empty (still **UserRefresh**, not picker-open).

**Clone:** reuse `resolve_clone_destination` + `confirm_github_clone` / `github_clone_is_allowed(UserConfirm)`. After success, `fill_library` again: dest is a worktree in Repositories with indicator; slug leaves the GitHub group.

**GitHub pane:** keep Refresh + list + Clone. This program does not delete that list.

---

## 4. Constraint map

| Fact | Implication |
|------|-------------|
| `github_list_repos_is_allowed` is UserRefresh only | Add `PickerOpen`; it stays denied. Do not fetch on fill_library |
| `github_repos` already cached after pane Refresh | S2 paints from that Vec; no second HTTP helper |
| `list_worktrees_ordered` does not open git2 | S2 may `list_remotes` per worktree (local config; no fetch). Open failure → no badge |
| `git.rs` must not import `github.rs` | Partition lives in `github.rs`; nav section in `library.rs` |
| Clone dest jail already T9 (github-v3) | Reuse; do not clone outside the grant |
| Clone uses `auth-git2`, not OAuth | Do not pass libsecret into `clone_repository` |
| `picker_nav_sections` is repos → folders → choose | S2 inserts **GitHub** between repos and folders |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures |

**Surfaces**

| Surface | Paths |
|---------|--------|
| Partition | `crates/app/src/github.rs` |
| Picker nav | `crates/app/src/library.rs` (`PickerNavSection`; S2) |
| Remotes (local) | existing `git::list_remotes` (S2 callers; no new git.rs GitHub types) |
| Picker UI | `crates/app/src/window.rs` `fill_library` (S2) |
| Trust | `SECURITY.md` (S2) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY (S2) |
| Execution | workboard · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map; PLAN-CONCEPT §8; README Operator prompts | Product Rust; CHANGELOG user-facing picker rewrite; SECURITY rewrite |
| **S1** | `github.rs` match/uncloned + `PickerOpen` deny + T1–T8 | `window.rs` picker widgets; clone-from-picker; SECURITY rewrite; live github.com |
| **S2** | `library.rs` nav GitHub section; `window.rs` indicator + group + clone; T9–T12; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY | Silent list on picker open; OAuth as clone creds; remove GitHub-pane list; live github.com |

---

## 5. QA contracts

`cargo test` is **not** Domain A/B ([kit/RULES.md](../../../kit/RULES.md) inventory). It **is** a product fixture check for this program. Helpers and their tests **ship in the same change set**. Python gates: **skip** (Nautilus denied). Do not spawn a network helper. Do not write the developer keyring unless a test is `#[ignore]`.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Local `GithubRepoRef` whose owner/name equals a `GithubRemoteRepo` slug (ASCII case-insensitive) → badge `true` | S1 | unit |
| T2 | Local github.com remote whose slug is **not** in the list → badge `false` | S1 | unit |
| T3 | No local github.com remote → badge `false` even when the folder basename equals a listed repo name | S1 | unit |
| T4 | Uncloned list is remotes whose slug is not in the local slug set; a cloned slug is omitted | S1 | unit |
| T5 | Two local paths with the same slug: both badge; slug still omitted from uncloned | S1 | unit |
| T6 | Empty remote list → no uncloned rows; all badges `false` | S1 | unit |
| T7 | Partition does not fetch, clone, or write | S1 | unit |
| T8 | `github_list_repos_is_allowed(PickerOpen)` is false; `github_clone_is_allowed(PickerOpen)` is false; `github_picker_open_uses_transport()` is false | S1 | unit |
| T9 | `picker_nav_sections` order is Repositories, GitHub, Folders, ChangeFolder; GitHub omitted when that section is empty | S2 | unit |
| T10 | Clone from the picker is `UserConfirm`; not on picker open, timer, or mode enter | S2 | unit |
| T11 | Picker clone destination still canonicalizes under the projects grant; outside / existing dest refused | S2 | unit |
| T12 | SECURITY Network rewritten in the same change set: Ctrl+O does not `GET /user/repos`; clone remains confirmed `auth-git2` | S2 | unit |

T9–T12 are **named** now. Fill widget shapes when S2 is `active`. Do not implement them in S0/S1.

Manual (not Domain A/B), after S2:

1. Signed out: Ctrl+O unchanged (no GitHub group, no badges).  
2. Sign in, **Refresh repositories** in the GitHub pane, then Ctrl+O: cloned matches show the indicator; uncloned sit between Repositories and Folders.  
3. Opening Ctrl+O does not list GitHub (no toast, no HTTP).  
4. Enter on an uncloned row confirms clone into the grant; success opens/lists it under Repositories with the indicator.  
5. Cancel on clone leaves disk and lists unchanged.  
6. GitHub pane Refresh + Clone still work. Initiate Git on Folders still works.

---

## 6. Master order of operations

```text
library-v2  Repositories vs Folders + Initiate Git   [archived]
github-v3   GET /user/repos + pane Clone             [archived]
        │
        ▼
S0 Register annex + QA T1–T12
   → Board Optional annex points here
        │
        ▼
S1 Match / uncloned partition (no GTK)
   → T1–T8
        │
        ▼
S2 Picker indicator + GitHub group + clone
   → T9–T12; SECURITY rewrite; L4
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA before picker HTTP/clone wiring | Annex linked; S1 brief filled |
| **S1** | Partition | Badge and uncloned membership are the S2 paint input; no GTK | T1–T8 |
| **S2** | Picker | Indicator + group + confirm clone in one `fill_library` rewrite; one SECURITY rewrite | T9–T12 |

Tracker for S1 is filled when S1 is `active`.

### Active phase brief

S0 is **`done`** this change set. S1 is **`open`**.

### S1

| Field | Value |
|-------|--------|
| **Current state** | `parse_user_repos` / `GithubRemoteRepo` exist. `github_repo_from_remotes` exists. No badge predicate. No uncloned filter. `GithubNetworkReason` has no `PickerOpen`. |
| **Issue** | S2 cannot paint indicators or a GitHub group without a locked partition. |
| **Fix** | `github.rs`: badge from local slug × remote list; uncloned = remotes not in the local slug set; `PickerOpen` denied for list and clone; `github_picker_open_uses_transport() == false`; tests T1–T8. |
| **Allow** | `github.rs` + T1–T8; this annex; workboard |
| **Deny** | `window.rs` picker widgets; `library.rs` nav rewrite; clone-from-picker; SECURITY; live github.com |
| **Exit** | T1–T8; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 7. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1–S2** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (that phase’s T-ids) |
| **S2** | SECURITY author checklist (network) |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | None (no user-visible change) |
| S2 | CHANGELOG + README + PLAN-CONCEPT + `git-mgr(1)` + SECURITY Network |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Silent GitHub HTTP on Ctrl+O | T8 / T10 / T12; `PickerOpen` denied |
| Folder-name false match | T3; remotes only |
| Clone with OAuth token | Non-goal; keep `auth-git2` |
| Empty GitHub group until pane Refresh | S2 may add a Refresh row when signed in and cache empty (UserRefresh) |
| `fill_library` opening git2 for remotes | Local config only; failure → no badge; no fetch |
| Removing GitHub-pane list | Non-goal; keep Refresh as cache source |
| `git.rs` importing `github.rs` | Partition in `github.rs` only |

Rollback: S1 unused if S2 never ships. S2 unused if the user still clones only from the GitHub pane.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | S0: Ctrl+O GitHub match map + QA T1–T12 (2026-09-06) |
