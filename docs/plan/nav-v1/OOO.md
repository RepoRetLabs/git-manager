---
title: "nav-v1 — order of operations"
description: Owns QA contracts, parked GitHub-section inventory, and the order of operations for Files | GitHub | History tab navigation (History as a tab, GitHub section removed, Commits relabeled, Ctrl+Up/Down removed).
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
last_updated: "2026-09-08"
---

# nav-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — browse stays local; GitHub HTTP stays explicit (Sign in, Refresh, clone, create, PR/issue list). Removing the GitHub **section** must not add sockets.  
**Predecessor:** [repo-v1](../archive/repo-v1/OOO.md) (Repository \| Commits) · [github-v2](../archive/github-v2/OOO.md) (GitHub section) · [github-v3](../archive/github-v3/OOO.md) (workspace features).

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current state](#2-current-state)
3. [Parked GitHub section](#3-parked-github-section)
4. [QA contracts](#4-qa-contracts)
5. [Constraint map](#5-constraint-map)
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
| G1 | One tab row at the top of the left pane: **Files \| GitHub \| History**. History is the far-right tab. |
| G2 | **Files** is today’s Repository tab (worktree tree, filter, create/delete/copy/rename). |
| G3 | **GitHub** is today’s **Commits** tab (unstaged/staged/conflicts, composer). Relabel only; no GitHub-section features in this program. |
| G4 | **History** keeps today’s commit expander list, Before/After, branch dropdown, and live-refresh rules, hosted as that tab (not a stacked section). |
| G5 | The GitHub **section** (mode above Repository, right-pane GitHub home, switcher buttons) is removed from the sidebar. Features are parked in §3. |
| G6 | **Ctrl+Up** / **Ctrl+Down** section navigation is removed. Arrow keys stay inside the active tab. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Moving Open/Compare/PR, clone, create, in-app PRs/issues into the GitHub tab | Parked; revisit later |
| Removing Ctrl+O GitHub expander, primary-menu Sign in, or Fetch/Push OAuth | Not the sidebar section |
| Renaming `SidebarMode::Changes` in git.rs | Internal; live refresh still History vs Changes |
| Tab accels (Ctrl+1/2/3) | Not requested |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
No WebKit. No silent GitHub HTTP on tab enter, open, timer, or FileMonitor.
Ctrl+O GitHub expander, Sign in, and Fetch/Push stay.
History Before/After and Files editor stay as shipped.
Conflicts wizard still replaces the pane (tabs hidden).
`.git` stays jailed.
```

---

## 2. Current state

```text
Sidebar stack (Ctrl+Up / Ctrl+Down, switcher buttons)
  GitHub page  → right pane GitHub home (not Before/After)
  Repository   → tabs Repository | Commits
  History page → commit list; Repository switcher on top
```

| Surface | As-built |
|---------|----------|
| Inner tabs | `Repository` · `Commits` (`RepoTab`) |
| Sections | `SidebarMode::{GitHub, Changes, History}` |
| Open | Dirty → Changes + Commits tab; clean → History **section** |
| Live | Idle History ↔ Changes; GitHub section stays; becoming clean also selects Repository tab |
| Keys | Up/Down include GitHub and History switcher rows (`tree_nav_len` / `changes_nav_len` = count + 2) |

Target:

```text
One pane, one tab row
  Files | GitHub | History
```

---

## 3. Parked GitHub section

**Scope:** the sidebar **GitHub mode** (stack page + right-pane home). Not Sign in, not Ctrl+O GitHub expander, not Fetch/Push.

Revisit these when implementing GitHub-tab product work. Canonical archaeology: [github-v2](../archive/github-v2/OOO.md) · [github-v3](../archive/github-v3/OOO.md). Helpers stay in `crates/app/src/github.rs`.

| ID | Feature | Behavior to restore later | Trust |
|----|---------|---------------------------|-------|
| P1 | GitHub stack page | Own sidebar child above Repository; slide from the GitHub switcher | Entering the page must not open a socket |
| P2 | Right pane home | `content_host` child `github` (not Before/After); Tools overlay still insets it | Local paint only |
| P3 | Hide branch dropdown | Local-branch DropDown hidden while GitHub page shows | — |
| P4 | Signed-out CTA | Pane Sign in uses the same device flow as the primary menu | Explicit; libsecret |
| P5 | Signed-in copy | Public login + locally parsed `github.com` remote, or honest “no github.com remote” | No HTTP |
| P6 | Open on GitHub | Browser `https://github.com/{owner}/{repo}` from local remotes | UriLauncher allowlist; no API |
| P7 | Compare | `…/compare/{base}...{head}`; hide if detached/unborn or no remote | Local `primary_branch` |
| P8 | Open pull request | Compare URL + `?expand=1` | Same as P7 |
| P9 | Refresh repositories | Explicit (or first Ctrl+O GitHub expand when the in-memory list is empty): `GET /user/repos` all + private, installations, GraphQL private viewer | Not on tab enter |
| P10 | Private-empty hint | If the list has no private rows: install the App (All repositories, Metadata read); may open GitHub Apps settings | Honest copy |
| P11 | Clone | Confirm into `{projects-folder}/{name}` via `auth-git2` (not the OAuth token) | Grant jail |
| P12 | Create repository | Confirmed `POST /user/repos` (no README); optional origin HTTPS without token, no overwrite | Confirm |
| P13 | Pull requests | Explicit refresh: `GET /repos/…/pulls`; right pane title/body; Open in browser `/pull/{n}` | Pull requests read |
| P14 | Issues | Same shell; skip PR items; `/issues/{n}` | Issues read |
| P15 | Switcher + keys | GitHub button at top of Repository/Commits/Conflicts; Down/Enter from GitHub opened Repository | Removed with the section |
| P16 | HeaderBar actions | Open/Compare/New PR enabled only while GitHub page shows | Stay disabled until restored |

**Keep live (not parked):** primary-menu Sign in / Sign out; Preferences Client ID; Ctrl+O GitHub expander (list, clone, cloned mark); Fetch/Push HTTPS `x-access-token`; `github.rs` URL/API helpers and tests.

S1 may leave `GitHubHomePane` constructed (easier restore) but **must not** show it as a sidebar section or steal the right pane.

---

## 4. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Python: **skip**.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Tab accessible labels are `Files`, `GitHub`, `History` | S1 | unit (`include_str` / constants) |
| T2 | Tab order is Files, GitHub, History (History last) | S1 | unit |
| T3 | `open_repo_tab`: clean → History; dirty or conflicts → Commits (GitHub tab) | S1 | unit |
| T4 | `live_repo_tab`: Files stays when the user chose it; idle Commits becoming clean → History; idle History becoming dirty → Commits | S1 | unit |
| T5 | `repo_pane_slots` has no History **switcher** slot; History tab is Tabs + HistoryList | S1 | unit |
| T6 | `tree_nav_len` equals file count (no +2 switchers) | S1 | unit |
| T7 | `changes_nav_len` equals file count (no GitHub/History switcher indices) | S1 | unit |
| T8 | `history_nav_len` equals row count (no Repository switcher index) | S1 | unit |
| T9 | `default_sidebar_mode` never lands on `GitHub`; clean → History, dirty → Changes | S1 | unit (existing) |
| T10 | No `win.sidebar-up` / `win.sidebar-down` accels; shortcuts overlay omits Ctrl+Up/Down | S1 | unit (`include_str`) |
| T11 | `build_changes_pane` has no `add_top_bar(&to_github)` / `add_bottom_bar(&to_history)` | S1 | unit (`include_str`) |
| T12 | Sidebar stack does not add a `github` **page** (section gone) | S1 | unit (`include_str`) |
| T13 | `sidebar_live_target` still History ↔ Changes; does not require a GitHub section | S1 | unit |
| T14 | Conflicts wizard has no GitHub/History switcher bars | S1 | unit (`include_str`) |
| T15 | SECURITY: tab enter does not call `GitHubTransport`; Ctrl+O expander unchanged | S1 | unit / doc |
| T16 | SWITCHER_LABEL is unused or gone; Files/GitHub/History are the tab labels | S1 | unit |

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| History list is a separate sidebar stack child | S1 moves the scroller into the inner tab stack |
| `SidebarMode` drives live refresh and keys | Keep History vs Changes; stop applying `GitHub` |
| `RepoTab::{Repository, Commits}` | Keep variants; labels Files / GitHub; add `History` |
| Conflicts hides tabs | Unchanged |
| `pane.rs` T16 source-scans `github_home.content` wrap | Keep the parked pane widget if that scan stays, or retarget the test |
| Tools overlay insets GitHub content | Parked page may stay in `content_host` unused, or drop the child and update T16 |

**Surfaces**

| Surface | Paths |
|---------|-------|
| Tabs, slots, nav lengths | `crates/app/src/workdir.rs` |
| Chrome, stack, keys | `crates/app/src/window.rs` · `chrome.rs` · `main.rs` |
| Open default | `crates/app/src/git.rs` (`default_sidebar_mode` stays) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY if the network list names “GitHub mode enter” |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map; PLAN-CONCEPT live-execution | Product Rust; CHANGELOG user-facing chrome; migrating P1–P16 into the GitHub tab |
| **S1** | Tab chrome; History tab; remove GitHub **section** from the stack; remove Ctrl+Up/Down; nav lengths; T1–T16; L4 | Implementing parked P1–P16 in the GitHub tab; WebKit; silent GitHub HTTP; `MimeType=inode/directory` |

---

## 6. Master order of operations

```text
repo-v1  Repository | Commits          [archived]
github-v2  GitHub section + Ctrl+Up/Down [archived]
        │
        ▼
S0 Register annex + parked inventory + QA T1–T16
   → board Optional annex; no product Rust
        │
        ▼
S1 Files | GitHub | History
   → History tab; Commits relabel; GitHub section gone; no Ctrl+Up/Down; T1–T16
```

### S0

S0 is **`done`** this change set. Tracker: this OOO.

### S1

| Field | Value |
|-------|--------|
| **Current state** | Stacked GitHub / Repository / History sections; inner tabs Repository \| Commits; Ctrl+Up/Down |
| **Issue** | Four surfaces for three jobs; GitHub section duplicates the name of the future Commits home |
| **Fix** | One tab row Files \| GitHub \| History; park GitHub section; drop section keys |
| **Allow** | `workdir.rs` tabs/slots/nav; `window.rs` chrome/keys/stack; `chrome.rs`; `main.rs` accels; tests T1–T16; L4 |
| **Deny** | P1–P16 product restore; GitHub HTTP on tab enter; WebKit |
| **Exit** | T1–T16; declared gates; L4 same change set |

---

## 7. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Docs only — markdown author checklist; no cargo |
| S1 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S0 | WORKBOARD · this annex · docs indexes · `kit/RULES.md` map · PLAN-CONCEPT §8 |
| S1 | CHANGELOG · README · PLAN-CONCEPT chrome · `data/git-mgr.1` · SECURITY “GitHub mode enter” wording if the section is gone |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Users look for the GitHub **section** | README + CHANGELOG: GitHub tab is Commits; section parked in this OOO |
| Keyboard users lose Ctrl+Up/Down | Tabs replace sections; arrows stay in-list |
| Dead GitHubHomePane | Allowed if unused in the stack; restore from §3 + `github.rs` |

---

## Document history

| Version | Notes |
|---------|-------|
| 1.0.0 | S0: annex, parked GitHub inventory, QA T1–T16 |
