---
title: "repo-v6 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for prefix glob matching in the Repository tree filter (`*.m` hits `.md`) and Expand All / Collapse All on the tree context menu without auto-expanding filtered folders.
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

# repo-v6 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — filter stays a local path index.  
**Predecessor:** [repo-v5](../repo-v5/OOO.md) (tree file filter).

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
| G1 | Glob tokens are **prefix-friendly** while typing: `*.m` matches `README.md`; a glob that does not end in `*` also tries `pattern*`. |
| G2 | Filtered folders are **not** auto-expanded. Nested hits stay behind collapsed ancestors until the user expands them. |
| G3 | Right-click offers **Expand All** and **Collapse All** (File, Folder, and empty area). |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Regex | Still `*` / `?` glob only |
| Commits list filter | Repository tab only |
| Ctrl+F rebind | Editor Find |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
`.git` is never indexed.
Empty query still uses flatten_visible + the expanded set.
```

---

## 2. Current state evaluation

Live GTK after repo-v5.

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| `*.m` misses `.md` | `glob_match("*.m", "readme.md")` requires the name to **end** with `.m` | Exact glob, no typeahead prefix | **S1** |
| All folders expand while filtering | `filter_tree_rows` sets `expanded: is_dir` | Auto-expand every ancestor | **S2** |
| No Expand All / Collapse All | Menu is New/Copy/Rename/Delete | No items | **S2** |

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `*.m` matches `README.md` and `docs/a.md` | S1 | unit |
| T2 | `*.md` still matches `.md` and not `main.rs` | S1 | unit |
| T3 | `*.rs` does not match `.md` | S1 | unit |
| T4 | Ordered substrings from repo-v5 still hold | S1 | unit |
| T5 | `filter_tree_rows` with empty expanded shows ancestor dirs collapsed (no nested files) | S2 | unit |
| T6 | With the ancestor in `expanded`, nested hits appear | S2 | unit |
| T7 | File, Folder, and Empty menus include Expand All and Collapse All | S2 | unit |
| T8 | `tree_menu_action_name` maps those items to `tree.expand-all` / `tree.collapse-all` | S2 | unit |
| T9 | `apply_tree_rows` passes the expanded set into `filter_tree_rows` | S2 | unit (`include_str`) |
| T10 | `wire_tree_context_menu` adds expand-all and collapse-all | S2 | unit (`include_str`) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `glob_match` is exact | S1: also try `token*` when the token has no trailing `*` |
| `filter_tree_rows` marks every dir expanded | S2: take `&HashSet<PathBuf>` like `flatten_visible` |
| Menu sections are 0/1/2 | S2: Expand All / Collapse All as section 3 |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Match + filter rows + menu items | `crates/app/src/workdir.rs` |
| Expand/collapse all + pass expanded | `crates/app/src/window.rs` |
| L4 | CHANGELOG · `data/git-mgr.1` · PLAN-CONCEPT |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/repo-v6/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | `tree_path_matches` glob prefix; T1–T4 | Menu items; expanded set |
| **S2** | `filter_tree_rows` expanded; Expand All / Collapse All; T5–T10; S2 L4 | Auto-expand; Ctrl+F rebind |

---

## 5. Master order of operations

```text
repo-v5  tree file filter   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T10
   → board Optional annex; no product Rust
        │
        ▼
S1 Prefix glob while typing
   → T1–T4; G1
        │
        ▼
S2 No auto-expand; Expand All / Collapse All on right-click
   → T5–T10; G2–G3
```

S1 is match-only so S2 can keep the same tokens.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | Exact glob; filtered dirs all expanded; no Expand All |
| **Issue** | Two filter UX items |
| **Fix** | Register evaluation + T1–T10. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T10 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | `*.m` does not match `.md` |
| **Issue** | G1 |
| **Fix** | Glob tokens also match `token*` when they do not already end in `*` |
| **Allow** | `workdir.rs` match; T1–T4 |
| **Deny** | Menu; expanded set |
| **Exit** | T1–T4; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S1) prefix glob works; filtered dirs still auto-expand |
| **Issue** | G2–G3 |
| **Fix** | `filter_tree_rows` takes expanded; Expand All / Collapse All on the menu |
| **Allow** | `workdir.rs` rows + menu; `window.rs` actions; T5–T10; S2 L4 |
| **Deny** | Auto-expand; Ctrl+F rebind |
| **Exit** | T5–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; no product Rust |
| S1–S2 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post on S2 |

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S1 | CHANGELOG (`*.m` typeahead) |
| S2 | CHANGELOG · `git-mgr(1)` · PLAN-CONCEPT |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| `*.md*` also matches `.mdx` | Acceptable while typing; `*.md` still matches `.md` |
| Collapse All hides nested hits | Intended; Expand All restores |

Rollback: revert the phase commit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Archived after S0–S2 (2026-09-07) |
| 1.0.2 | S2 shipped (no auto-expand; Expand All / Collapse All); archive next (2026-09-07) |
| 1.0.1 | S1 shipped (prefix glob); S2 next (2026-09-07) |
| 1.0.0 | S0: evaluation + T1–T10 (2026-09-07) |
