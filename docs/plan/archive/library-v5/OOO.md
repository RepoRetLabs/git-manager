---
title: "library-v5 — order of operations"
description: Owns goals, QA contracts, and the phased order of operations for a signed-in Ctrl+O GitHub catalog button on the Repositories heading.
version: "1.0.1"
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

# library-v5 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — opening Ctrl+O still does not open sockets. Listing GitHub repos is explicit (button → catalog). Clone is confirmed `auth-git2` into the projects grant.

library-v4 shipped a collapsed `AdwExpanderRow` titled GitHub between Repositories and Folders. That nested dropdown is the failure mode this program replaces.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Constraint map](#2-constraint-map)
3. [QA contracts](#3-qa-contracts)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Risks](#6-risks)
7. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | When signed in, a **GitHub** button (`github-symbolic` + label) sits on the **right of the Repositories heading**, same line. Hidden when signed out. |
| G2 | The button is not an expander and not a MenuButton. Click opens an `adw::Dialog` catalog. |
| G3 | Opening Ctrl+O still does not `GET /user/repos`, clone, or fetch. |
| G4 | Opening the catalog is explicit: empty cache may `FirstEnter` list; dialog **Refresh** is `UserRefresh`. |
| G5 | Catalog lists all cached remotes. Cloned rows are highlighted and **Open**. Uncloned rows confirm **Clone** into `{grant}/{name}` (`auth-git2`). |
| G6 | Overlay sections: **Repositories** (heading+button, worktrees) → **Folders** → **Change Repo Folder**. No GitHub expander or GitHub boxed-list in the overlay. |
| G7 | Tests that locked expander collapse / GitHub-between-nav retarget in the same change set. |

### Non-goals (must not)

| Item | Why |
|------|-----|
| `git pull` / fetch from catalog rows | Uncloned has no worktree; cloned already Open; Push owns Pull-when-ahead |
| Silent list on Ctrl+O, sign-in, timer, FileMonitor, tab enter | SECURITY |
| OAuth token as clone credentials | library-v3/v4 |
| Matching cloned by folder basename | chrome.rs slug contract |
| Create repository, PRs, issues inside the catalog | GitHub tab / Create-and-push |
| GTK-illegal CSS (`max-width`, `margin-end`, `padding-end`, `overflow:`, `border-inline-*`, `padding-inline-*`, `0%`) | GTK 4.18 |
| Full-file rewrite of `library_picker.rs` / `mod.rs` | Continuity |

### Invariants (hard)

```text
github_picker_open_uses_transport() == false
github_list_repos_is_allowed(PickerOpen) == false
github_list_repos_is_allowed(FirstEnter | UserRefresh) == true
github_clone_is_allowed(UserConfirm) == true
Clone dest = {canonical grant}/{repo.name}
Match key = github.com owner/name (ASCII case-insensitive)
Signed out: no GitHub button, no catalog
Tests never open live github.com
Do not start a product phase until it is active on the workboard
```

“Clone or pull into the designated Repo folder” means **clone**. `src/github/pull.rs` is open PRs, not `git pull`.

---

## 2. Constraint map

| Fact | Implication |
|------|-------------|
| `github_picker_open_uses_transport()` is always false | Catalog open is FirstEnter, not PickerOpen |
| Clone is `confirm_github_clone` / `auth-git2` | Reuse; do not add a second clone path |
| `pull_upstream` is Push pause only | Deny in `library_picker.rs` |
| Overlay picker is 400px | Catalog is an `adw::Dialog` (Properties family), not a popover in the overlay |
| `PickerNavSection::GitHub` walks expander + items | Remove the overlay section; GitHub button is a Repositories nav target |
| `picker_activate_cursor` treats any Button as Change Repo Folder | Emit `clicked` on the actual button |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/library-v5/` |
| GitHub protocol | `src/github/chrome.rs`, `src/github/tests.rs` |
| Window shell | `src/app/window/{mod.rs,session.rs,library_picker.rs,picker.rs,session_bind.rs,github_home.rs}` |
| Library nav | `src/library/mod.rs` |
| Theme | `data/theme-selector.css` |
| L4 | CLI-GUIDE, SECURITY, CHANGELOG, README, catalogs |

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | List URL still has `visibility=all` + `affiliation=owner`; no `type=` | S1 | unit (keep) |
| T2 | `github_picker_should_read_remotes(&[])` is false | S1 | unit (keep) |
| T3 | `FirstEnter` may list; `PickerOpen` may not; picker open uses no transport | S1 | unit |
| T4 | `github_catalog_button_visible` follows signed-in; catalog does not open on picker open | S1 | unit |
| T5 | Private rows parse; cloned match is slug, not basename | S1 | unit (keep) |
| T6 | SECURITY: Ctrl+O open still no transport | S1 | unit |
| T7 | Overlay source has no `ExpanderRow` titled GitHub; heading row has `github-symbolic` | S2 | WINDOW |
| T8 | `picker_nav_sections` has no GitHub overlay section | S2 | library unit |
| T9 | Clone is UserConfirm; dest under grant | S1 | keep t10/t11 |
| T10 | Catalog row copy: cloned Open, uncloned Clone; highlight class | S3 | unit + WINDOW |
| T11 | Highlight CSS has no GTK-illegal tokens | S3 | `theme_css_is_gtk_legal` |
| T12 | `confirm_github_clone` remains the clone path; no `pull_upstream` in `library_picker.rs` | S3 | WINDOW |

---

## 4. Master order of operations

```text
library-v4  Collapsed Ctrl+O GitHub expander   [archived]
        │
        ▼
S0  Register annex + board. No product Rust.
        │
        ▼
S1  Protocol helpers + T1–T6, T9
        │
        ▼
S2  Overlay heading button; remove expander; nav T7–T8
        │
        ▼
S3  Catalog dialog + clone/open/highlight + L4 T10–T12
        │
        ▼
Done  Archive annex
```

Do not ship S2 without S3 in a release.

### S0 brief

| Field | Value |
|-------|--------|
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/library-v5/`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product Rust; L4 behavior claims |
| **Exit** | Board Optional annex links here; S0 `done` |

### S1 brief

| Field | Value |
|-------|--------|
| **Allow** | `src/github/chrome.rs`, `src/github/tests.rs`, `src/github/mod.rs` comments, `src/github/README.md` |
| **Deny** | GTK; clone dest; pull |
| **Exit** | T1–T6, T9; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

Add `github_catalog_button_visible`. Retarget FirstEnter comments to catalog open. Keep `github_picker_group_starts_collapsed` until S2 deletes the call site.

### S2 brief

| Field | Value |
|-------|--------|
| **Allow** | `src/app/window/{mod.rs,session.rs,library_picker.rs,picker.rs,session_bind.rs}`, `src/library/mod.rs`, window/library catalogs, WINDOW oracles |
| **Deny** | `pull_upstream`; GitHub-tab account chrome |
| **Exit** | T7–T8; no expander titled GitHub; button hidden when signed out |

Wrap the Repositories label in a horizontal box; pack a flat `github-symbolic` + GitHub button at end. Remove overlay GitHub lists. Keyboard: GitHub button then worktree rows.

### S3 brief

| Field | Value |
|-------|--------|
| **Allow** | `library_picker.rs`, `github_home.rs` (clone/refresh reuse), `data/theme-selector.css`, L4 owners |
| **Deny** | OAuth on clone; list on picker open; second clone implementation |
| **Exit** | Dialog lists cache; cloned highlight+Open; uncloned Clone confirm; CLI-GUIDE/SECURITY/CHANGELOG match |

`adw::Dialog` title **GitHub repositories**, prefer 400px, scrolled boxed-list, Refresh in the header. `rebuild_picker: false` on catalog list so refresh does not destroy the dialog.

---

## 5. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; relative links; annex directory index |
| **S1–S3** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| **S3** | SECURITY: no sockets on Ctrl+O open; clone confirmed |

Python Nautilus gates only if that surface is touched (it is not).

---

## 6. Risks

| Risk | Mitigation |
|------|------------|
| S2 without a dialog | Do not stop on S2 |
| `rebuild_picker: true` destroys dialog | Catalog Refresh uses `false` |
| `picker_activate_cursor` fires Change Repo Folder | Click the targeted button |
| GTK 4.18 CSS reject | Highlight class vs `theme_css_is_gtk_legal` |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Archived after S0–S3 (2026-09-20) |
| 1.0.0 | S0: catalog-button map + QA T1–T12 (2026-09-20) |
