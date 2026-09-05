---
title: "library-v2 — order of operations"
description: Owns goals, constraints, QA contracts, and the phased order of operations for Ctrl+O repositories vs first-level folders and Initiate Git.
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
last_updated: "2026-09-05"
---

# library-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — listing stays `stat` of `.git`; Initiate Git is an explicit local write (no hooks, no global gitconfig, no credential store).

Predecessor: [library-v1](../library-v1/OOO.md) lists first-level worktrees (and expander rows for nested git) in one Ctrl+O list. This program splits **Repositories** from **Folders** (first-level directories with no `.git`) and adds **Initiate Git**.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current analysis](#2-current-analysis)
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
| G1 | Ctrl+O shows **Repositories** (first-level worktrees) separately from **Folders** (first-level directories with no `.git` data). Folders sit **below** the repository list and **above** **Change Repo Folder**. |
| G2 | A Folder row can **Initiate Git**: `git2` init in that directory, local `user.name` / `user.email`, no template hooks, no initial commit. |
| G3 | Initiate Git opens a dialog with **Name** and **Email** (required). Completing it stores those strings in GSettings for later autofill. Prefill: GSettings, else read-only Git default config. |
| G4 | Fixtures and tests a phase ships are **contracts** (qa-rules): same change set as the API/UI. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Write `~/.gitconfig` / system Git config | Identity for init is **local** to the new repo; autofill is GSettings |
| Store passwords, tokens, keys, or a credential helper | SECURITY: name/email are identity strings, not secrets |
| Execute hooks, smudge/clean, or `.git` scripts | Untrusted repo contents stay data |
| Initial commit, remote, or `origin` | Init only; first commit stays Changes |
| Recursive listing of all nested plain dirs | Depth 1, same as library-v1 |
| `MimeType=inode/directory` | Denied |
| Call the projects folder a sandbox | Honesty |
| Restore Session / auto-open last repo | Denied |
| Fetch / network from listing or init | Local only |
| Reopen pane-v1 or change Tools | Out of scope |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Listing: stat .git only; do not parse gitdir until Open.
Library paths: canonicalize; must stay under the grant prefix.
Repositories = first-level is_worktree_dir children (plus the grant if it is a worktree).
Folders = first-level directories that are not worktrees and not named .git.
Initiate Git only for a Folder path under the grant that is not already a worktree.
Init writes .git + local user.name/user.email only; external_template false; no commit.
GSettings git-user-name / git-user-email are identity autofill, not a secret store.
Do not write global Git config. Do not run hooks. Do not open sockets.
Tests/fixtures ship in the same change set as the behavior they pin.
```

---

## 2. Current analysis

`fill_library` builds **one** `gtk::ListBox`:

| Row | How it is chosen today |
|-----|------------------------|
| Worktree `ActionRow` | `list_worktrees_ordered` (depth 1) |
| `ExpanderRow` | First-level **non-worktree** dir that has nested worktrees |
| Skipped | First-level dir with **no** `.git` anywhere under it |

Order in the overlay: heading **Repository List**, that mixed list, empty label, **Change Repo Folder**. `collect_picker_nav_targets` walks `library_list` then the choose button.

Commit already requires Git identity (`repo.signature()`); missing identity toasts “Set user.name and user.email in Git.” There is no in-app identity store and no `Repository::init` on the product path (fixtures only).

GSettings today: style, line numbers, wrap, line-change-only, recent-repositories, projects-folder. Paths and UI state only.

---

## 3. Locked picker

```text
┌─ Ctrl+O overlay ─────────────────────────────────┐
│ Repositories                                     │
│   [first-level worktree rows]                    │
│   empty: "No Git repositories under this folder."│
│ Folders            ← hidden when there are none  │
│   [first-level dirs without .git]                │
│   nested git → ExpanderRow (children are repos)  │
│   no nested git → folder row + Initiate Git (S2) │
│ [ Change Repo Folder ]                           │
└──────────────────────────────────────────────────┘
```

Keyboard: existing Up/Down/Home/End/typeahead. Nav order is **repositories → folder rows (expanded nested ActionRows) → Change Repo Folder**. Enter on a repository opens it. Enter on an expander toggles it. Enter on a Folder row (S2) opens Initiate Git. Nested worktree children still open through `open_from_library`.

**Why Folders, not mixed expanders in Repositories:** a first-level directory without `.git` is not a repository. Nested git stays reachable by expanding that folder. After Initiate Git, the directory **moves** to Repositories (it is now a worktree).

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `is_worktree_dir` is `stat` of `path/.git` | Repositories vs Folders is that predicate at depth 1 |
| `list_worktrees_under` already omits plain dirs | S1 adds `list_plain_dirs_under`; do not change jail semantics |
| `open_from_library` refuses paths outside the grant | Initiate Git uses the same jail; extra grants (Open / Files) do not init |
| `repo.signature()` already refuses missing identity | Init must write **local** `user.name` / `user.email` so the new repo can commit |
| SECURITY: no app credential store; no global silent Git writes | GSettings stores name/email **strings**; `ConfigLevel::Local` only |
| `git2::Repository::init` copies template hooks unless disabled | `external_template(false)` |
| Python is Nautilus-only | No Python for this program |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures (qa-rules) |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Discovery | `crates/app/src/library.rs` |
| Git write | `crates/app/src/git.rs` (`init_repository` in S2) |
| Picker UI | `crates/app/src/window.rs` |
| Autofill | `crates/app/src/settings.rs` · `data/io.github.gitmanager.GitManager.gschema.xml` (S2) |
| Trust | `SECURITY.md` (S2) |
| L4 | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `data/git-mgr.1` |
| Execution | `docs/WORKBOARD.md` · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map row; PLAN-CONCEPT §8 pointer; README Operator prompts | Product Rust; gschema identity keys; CHANGELOG user-facing list claim; `git init` |
| **S1** | `list_plain_dirs_under` + two picker lists + nav walk; tests T1–T6; L4 list copy | `Repository::init`; identity dialog; gschema name/email; SECURITY write/identity sentences |
| **S2** | `init_repository` + `init_from_library`; AlertDialog Name/Email; GSettings autofill; SECURITY; tests T7–T12; L4 | Global gitconfig write; hooks; initial commit; credential store; network |

---

## 5. QA contracts

`cargo test` is **not** Domain A/B ([kit/RULES.md](../../../../kit/RULES.md) inventory). It **is** a product fixture check for this program. Helpers and their tests **ship in the same change set**. Do not invent `meson test`. Python gates: **skip** (Nautilus denied). Do not spawn a network helper. Do not write the developer’s `~/.gitconfig` in tests.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `list_plain_dirs_under` includes a first-level directory with no `.git`, omits a sibling worktree, omits a `.git` row | S1 | unit |
| T2 | Nested worktree `grant/a/repo`: `a` is a plain dir; `repo` is not a first-level plain dir; `list_worktrees_under(grant, 1)` still omits `repo` | S1 | unit |
| T3 | Symlink to a directory outside the grant is omitted from plain dirs | S1 | unit |
| T4 | When the grant itself is a worktree, it is **not** a plain-dir row | S1 | unit |
| T5 | Existing worktree list still omits plain dirs (`list_worktrees_under`) | S1 | unit (keep) |
| T6 | Picker nav helper walks repository widgets, then folder widgets, then Change Repo Folder | S1 | unit |
| T7 | `git_identity_ready` is true only when name and email are non-empty after trim and email contains a non-empty local and domain around one `@` | S2 | unit |
| T8 | `init_repository` on an empty directory creates `.git`, sets **local** `user.name` / `user.email`, leaves HEAD unborn (no commit) | S2 | unit |
| T9 | `init_repository` refuses an existing worktree, a non-directory, and an identity that fails T7 | S2 | unit |
| T10 | After init, Git default/global `user.name` is unchanged (local config only) | S2 | unit |
| T11 | `init_from_library` refuses a path outside the grant and a path that is already a worktree | S2 | unit |
| T12 | Identity autofill helpers persist trimmed name/email and treat empty as unset | S2 | unit |

Manual (not Domain A/B): after S1, Ctrl+O shows two sections; a folder with nested git expands; Change Repo Folder stays last. After S2, Initiate Git on a plain folder; dialog requires Name and Email; success moves the row to Repositories and opens the worktree; a second folder prefills the last name/email.

---

## 6. Master order of operations

```text
library-v1 P0–P3            [complete `7883afe`]
        │
        ▼
S0 Register annex + QA contracts
   → board Optional annex points here; T1–T12 named
        │
        ▼
S1 Split lists (no Git writes)
   → T1–T6; Folders below Repositories, above Change Repo Folder
        │
        ▼
S2 Initiate Git + identity dialog
   → T7–T12; local init; GSettings autofill; SECURITY
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Board + named QA contracts before listing or writes | Annex linked; S1 brief filled |
| **S1** | List | Cannot attach Initiate Git to rows that are not listed; listing is testable without `git init` | T1–T6; two sections; nav; Domain B/A + `cargo test --all-targets` |
| **S2** | Write | Init and identity need Folder rows and a jail | T7–T12; dialog; local config only; SECURITY; gates |

Defer S2 widget lists until S2 is `active`. S1 tracker: create `s1.md` when S1 work starts.

### Active phase brief

S0 is **`done`** (`8a12e24`). S1 is **`done`** (`1315ea6`). S2 is **`done`**. Tracker: **[s2.md](./s2.md)**.

### S1

| Field | Value |
|-------|--------|
| **Current state** | One `library_list`. Plain dirs with no nested git are skipped. Nested git uses expanders mixed into the repo list. |
| **Issue** | G1 requires a separate Folders section below Repositories and above Change Repo Folder. |
| **Fix** | `list_plain_dirs_under`; second `ListBox`; Repositories = first-level worktrees; Folders = first-level `!is_worktree_dir`; expanders live in Folders; `collect_picker_nav_targets` walks both; tests T1–T6. |
| **Allow** | `library.rs` list API; `window.rs` picker widgets/nav; this annex; workboard; L4 list sentences |
| **Deny** | `Repository::init`; identity dialog; gschema name/email keys; SECURITY identity/write sentences |
| **Exit** | T1–T6; fmt + kit clippy; `cargo test --all-targets`; `cargo audit`; Ctrl+O shows two sections |

### S2

| Field | Value |
|-------|--------|
| **Current state** | Folders are visible (after S1). No init. No in-app identity. |
| **Issue** | G2–G3 require Initiate Git with required Name/Email and autofill. |
| **Fix** | `git::init_repository` + `library::init_from_library`; `AdwAlertDialog` extra child (Name, Email); GSettings `git-user-name` / `git-user-email`; prefill GSettings then `Config::open_default()` (read); on success store autofill, refresh picker, `load_history`; tests T7–T12; SECURITY. |
| **Allow** | `git.rs` init; `library.rs` jail wrap; `settings.rs` + gschema keys; dialog in `window.rs`; SECURITY; L4; this annex; workboard |
| **Deny** | Global gitconfig write; hooks; initial commit; passwords/tokens; network; WebKit |
| **Exit** | T7–T12; SECURITY matches; fmt + kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 7. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (T1–T6) |
| **S2** | Same Domain B/A + tests T7–T12; SECURITY author checklist; gschema keys present |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | CHANGELOG + README + PLAN-CONCEPT chrome + `git-mgr(1)`: Repositories vs Folders |
| S2 | Initiate Git + Name/Email autofill on those owners; SECURITY writes + identity |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Folders mixed back into Repositories | S1: two lists; expanders only in Folders |
| Nav skips Folders or the choose button | T6; `collect_picker_nav_targets` walks repos → folders → choose |
| Init copies template hooks | `external_template(false)` |
| Init writes global gitconfig | `ConfigLevel::Local` only; T10 |
| GSettings treated as a password store | SECURITY: name/email are identity strings; never tokens |
| Init outside the grant | `init_from_library` jail; T11 |
| Half-init if local config set fails | Return the error; toast; do not delete `.git` silently |
| Autofill leaks into git commit of this repo | Keys are app GSettings, not this project’s config |

Rollback: revert the phase commit; library-v1 listing remains. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Archived after S0–S2 |
| 1.0.2 | S2 Initiate Git shipped |
| 1.0.1 | S1 two-list picker shipped; S2 Initiate Git brief active |
| 1.0.0 | S0: register library-v2; lock two-list picker, Initiate Git, identity dialog, QA T1–T12 |
