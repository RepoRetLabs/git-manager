---
title: "repo-v5 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for a Repository tree file filter (word-sequence tokens, `*` globs, ancestor folders only, live SearchEntry left of New file / New folder / Delete).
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
last_updated: "2026-09-07"
---

# repo-v5 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — listing stays local FS; `.git` never indexed.  
**Predecessor:** [repo-v4](../repo-v4/OOO.md) (tree chrome).

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current state evaluation](#2-current-state-evaluation)
3. [QA contracts](#3-qa-contracts)
4. [Constraint map](#4-constraint-map)
5. [Master order of operations](#5-master-order-of-operations)
6. [Verification](#6-verification)
7. [Docs and CHANGELOG on ship](#7-docs-and-changelog-on-ship)
8. [Risks and rollback](#8-risks-and-rollback)
9. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | A **file filter** on the Repository tree. Whitespace tokens are an **ordered word sequence** on the worktree-relative path (case-insensitive). Tokens with `*` or `?` are globs (`*.md` matches `docs/README.md`). |
| G2 | Matching **files** stay; **ancestor folders** stay so structure remains; folders with **no matching descendant file** are omitted. |
| G3 | Filter is **in-memory** over a jailed file index (full walk only on tree refresh, not each keystroke). |
| G4 | Search field sits **left** of New file / New folder / Delete; those icons sit **right**. Typing in the field does not Delete files or steal editor Ctrl+F. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Content search inside file bytes | Editor Find (Ctrl+F) already owns that |
| Commits list filter | Repository tab only |
| Regex beyond `*` / `?` glob | User asked `*` wildcards |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Index skips `.git`; same jail as list_children.
Empty / whitespace query shows the normal expanded tree.
Ctrl+F remains editor Find.
```

---

## 2. Current state evaluation

Live GTK after pane-v2.

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| No file filter | `flatten_visible` lists expanded dirs only | No query; no index of all files | **S1** |
| Search left of the three icons | `tree_actions` is New file, New folder, Delete at `Align::Start` | No SearchEntry | **S2** |

### Code anchors (do not “fix” here)

| Surface | Path |
|---------|------|
| Flatten | `workdir.rs` `flatten_visible` |
| Action row | `window.rs` `tree_actions` append new_file / new_folder / delete_file |
| Refresh | `window.rs` `refresh_tree` |
| Sidebar keys | `window.rs` `handle_sidebar_key` skip list for `repo-editor` / `repo-find` |

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Whitespace-only query is inactive | S1 | unit |
| T2 | Ordered substrings: `src main` matches `src/main.rs`; `main src` does not | S1 | unit |
| T3 | `*.md` matches `README.md` and `docs/a.md`; not `main.rs` | S1 | unit |
| T4 | Combined `readme *.md` matches `docs/README.md` | S1 | unit |
| T5 | Match is case-insensitive | S1 | unit |
| T6 | `filter_tree_rows` keeps ancestor dirs of matches; drops dirs with no matching file | S1 | unit |
| T7 | Filtered rows sort dirs first (same as `list_children`) | S1 | unit |
| T8 | `list_all_files` is files only, skips `.git`, no git2 | S1 | unit |
| T9 | SearchEntry is packed before the icon box in `tree_actions` | S2 | unit (`include_str`) |
| T10 | Sidebar keys Proceed when focus is `repo-tree-filter` | S2 | unit (`include_str`) |
| T11 | `refresh_tree` uses the in-memory index when the query is active | S2 | unit (`include_str`) |
| T12 | Shortcuts overlay does not bind tree filter to Ctrl+F | S2 | unit (`include_str` chrome) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `flatten_visible` is expanded-only | S1 indexes **all** files when filtering so collapsed `*.md` still hits |
| Idle refresh already re-lists | S2 rebuilds the index on `refresh_tree`, re-filters the cache on search-changed |
| Ctrl+F is editor Find | S2: no accel steal; skip tree Delete while the entry is focused |
| Action row is its own Box | S2: SearchEntry hexpand left; icon Box End |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Filter helpers | `crates/app/src/workdir.rs` |
| Search row + live apply | `crates/app/src/window.rs` |
| Shortcuts (no Ctrl+F steal) | `crates/app/src/chrome.rs` |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/repo-v5/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | `workdir.rs` match/index/filter rows; T1–T8 | SearchEntry; chrome; git2 |
| **S2** | SearchEntry left of icons; live apply; key skip; T9–T12; S2 L4 | Content search; Commits filter; Ctrl+F rebind |

---

## 5. Master order of operations

```text
repo-v4  tree chrome   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T12
   → board Optional annex; no product Rust
        │
        ▼
S1 Jailed file index + match/filter rows
   → T1–T8; G1–G3 helpers
        │
        ▼
S2 SearchEntry left of tree action icons; live filter
   → T9–T12; G4
```

S1 before S2: the entry only calls tested helpers.

Defer per-phase implementation notes until that phase is `active`.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | Expanded-only flatten; three icons at start of the action row |
| **Issue** | No file filter |
| **Fix** | Register evaluation + T1–T12. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T12 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | No match helpers |
| **Issue** | G1–G3 |
| **Fix** | `list_all_files`; `tree_path_matches`; `filter_tree_rows` |
| **Allow** | `workdir.rs`; T1–T8 |
| **Deny** | SearchEntry; chrome |
| **Exit** | T1–T8; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S1) helpers exist; action row is three icons |
| **Issue** | G4 |
| **Fix** | SearchEntry left of icons; live in-memory filter; skip tree keys while focused |
| **Allow** | `window.rs` search row; T9–T12; S2 L4 |
| **Deny** | Content search; Commits filter; Ctrl+F rebind |
| **Exit** | T9–T12; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; no product Rust |
| S1–S2 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post on S2 |

Do not invent gates that are not in the project inventory / verification table.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S1 | none (helpers only) |
| S2 | CHANGELOG · `git-mgr(1)` · chrome if a shortcut is added · PLAN-CONCEPT live |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Huge trees, keystroke lag | Walk only on refresh; filter the cached path list |
| Glob vs substring confusion | `*` / `?` in a token selects glob |
| Delete while typing in the field | Proceed sidebar keys for `repo-tree-filter` |

Rollback: revert the phase commit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Archived under docs/plan/archive/repo-v5/ (2026-09-07) |
| 1.0.2 | S2 shipped (SearchEntry); archive next (2026-09-07) |
| 1.0.1 | S1 shipped (filter helpers); S2 next (2026-09-07) |
| 1.0.0 | S0: evaluation + T1–T12 (2026-09-07) |
