---
title: "library-github-pulse-v1 — order of operations"
description: Owns goals, QA contracts, and the phased order of operations for Ctrl+O GitHub-mark accent pulse on Pull or Push need.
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

# library-github-pulse-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — opening Ctrl+O still does not open sockets.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Constraint map](#2-constraint-map)
3. [QA contracts](#3-qa-contracts)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Opening Ctrl+O still paints immediately from `{workdir}/.git-mgr/library.json`, then a worker refreshes local git2 facts off the GTK thread. |
| G2 | When a visible GitHub worktree has unpublished commits (**Push**) or cached GitHub `pushed_at` newer than HEAD (**Pull** hint), its Invertocat turns `@accent_color` and pulses. |
| G3 | The Repositories heading GitHub button pulses the same way when any worktree mark is pulsing. |
| G4 | Tooltips keep “GitHub has newer commits” / “N unpublished commit(s)” / “GitHub repository”. |
| G5 | `github_picker_open_uses_transport()` stays false. No `ls-remote`, fetch, or GitHub HTTP on picker open. |

### Non-goals (must not)

| Item | Why |
|------|-----|
| Silent `ls-remote` / fetch / `GET /user/repos` on Ctrl+O | SECURITY |
| Catalog dialog Pull/Open/Clone chrome | Already shipped; this program is overlay marks |
| Different colors for Pull vs Push | One system accent pulse |
| GTK-illegal CSS | GTK 4.18 |
| Full-file rewrite of `library_picker.rs` | Continuity |

### Invariants (hard)

```text
github_picker_open_uses_transport() == false
github_list_repos_is_allowed(PickerOpen) == false
github_catalog_update_check_is_allowed(PickerOpen) == false
Pulse class is library-github-sync
Needs-sync = unpublished_ahead > 0 OR github_remote_is_newer(head, pushed_at)
Do not start a product phase until it is active on the workboard
```

---

## 2. Constraint map

| Fact | Implication |
|------|-------------|
| `apply_library_hints` already snapshots off-thread | Reuse; do not add a second worker or sockets |
| `github_remote_is_newer` is a date compare | Pull hint is cache, not live fetch |
| GtkImage `box-shadow` does not paint | Reuse `-gtk-icon-shadow` `tools-done-glow` |
| Heading button is `library-github-catalog` | Pulse the `image` inside that button, not list wash |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/library-github-pulse-v1/` |
| Library cache | `src/library/cache.rs` |
| Overlay paint | `src/app/window/library_picker.rs`, `picker_size.rs` |
| Theme | `data/theme-selector.css` |
| L4 | CLI-GUIDE, SECURITY, CHANGELOG, window/library catalogs |

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `library_github_needs_sync` is true for ahead>0 or remote newer; false when both idle | S1 | unit |
| T2 | `github_picker_open_uses_transport()` is false; PickerOpen still denies list and `ls-remote` | S1 | unit (keep) |
| T3 | `paint_library_github_mark` toggles `library-github-sync`; heading helper reads that class | S1 | WINDOW |
| T4 | CSS: mark and heading-button image use `@accent_color` + `tools-done-glow`; no GTK-illegal tokens | S1 | CSS + `theme_css_is_gtk_legal` |
| T5 | CLI-GUIDE / SECURITY / CHANGELOG: pulse is local; Ctrl+O open still no sockets | S1 | L4 |

---

## 4. Master order of operations

```text
S0  Register annex + board. No product Rust.
        │
        ▼
S1  Helper + CSS + paint + tests + L4
        │
        ▼
Done  Archive annex
```

### S0 brief

| Field | Value |
|-------|--------|
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/library-github-pulse-v1/`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product Rust; L4 behavior claims |
| **Exit** | Board Optional annex links here; S0 `done` |

### S1 brief

| Field | Value |
|-------|--------|
| **Allow** | `src/library/cache.rs`, `src/app/window/library_picker.rs`, `picker_size.rs`, `data/theme-selector.css`, L4 owners, catalogs |
| **Deny** | GitHub HTTP; `ls-remote` on picker open; catalog Pull rewrite |
| **Exit** | T1–T5; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 5. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; relative links; annex directory index |
| **S1** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

Python Nautilus gates only if that surface is touched (it is not).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Register S0: Ctrl+O GitHub-mark accent pulse (2026-09-20) |
