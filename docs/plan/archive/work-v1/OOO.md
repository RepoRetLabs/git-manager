---
title: "work-v1 — order of operations"
description: Two sidebar modes (Changes / History), Conflicts as a Changes wizard, per-mode sidebar width, worktree A/B preview.
version: "1.0.4"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./w2.md
  - ./w3.md
  - ../../../WORKBOARD.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-04"
---

# work-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)

Locked operator decisions (2026-09-02): dropdown is Changes / History; Conflicts is a wizard under Changes; HeaderBar three-mode cluster is removed; auto-mode on repo open only; Before / After labels stay; conflicted paths are omitted from the Changes file list.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Locked shell](#2-locked-shell)
3. [Constraint map](#3-constraint-map)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Docs and CHANGELOG on ship](#6-docs-and-changelog-on-ship)
7. [Risks and rollback](#7-risks-and-rollback)
8. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | One `AdwOverlaySplitView` for an open repository. Sidebar title is a **DropDown**: **Changes** · **History**. The HeaderBar Changes · History · Conflicts cluster is **removed**. |
| G2 | **History** accordion, before/after preview, hunk rules, and sidebar width **228–289px / 0.272** stay as shipped when History is selected. Branch dropdown is History-only. |
| G3 | **Changes** uses a wider sidebar. Rows are clickable. Content is the existing A/B `PreviewPane` (`FileSides` → `show_sides`). Commit composer is a **content** bottom bar, not the sidebar. |
| G4 | **Conflicts** is not a dropdown item and not a HeaderBar mode. When the index has conflicted paths, Changes shows a **wizard helper** (conflict list + existing 3-way editor). When none remain, Changes returns to Unstaged / Staged + A/B. |
| G5 | On **repository open** only: conflicted → Changes (wizard); else dirty → Changes; else History. FileMonitor and the Changes idle timer **must not** switch the dropdown. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Third dropdown item “Conflicts” | Operator: wizard under Changes |
| Auto-open last repository | Denied (home-v1 / library-v1) |
| Auto-switch mode on live refresh | Steals History; same class as Restore Session |
| Hunk / partial stage | M1 out of scope; still later |
| Abort merge, rebase, cherry-pick UI | M2 out of scope |
| Retitle Before / After | Operator: keep History labels |
| `MimeType=inode/directory` | Denied |
| New Git write classes | Confirmed resolution and commit stay as shipped |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Dropdown has exactly two items: Changes, History.
Conflicts is a Changes state, not a mode.
F9 still shows/hides the one sidebar; it is not a mode switch.
Close repository still returns the empty canvas; it does not quit.
Do not auto-open the last repository.
Do not execute repo hooks or a mergetool.
Do not auto-commit after the last resolution.
History width and accordion must restore when History is selected.
```

---

## 2. Locked shell

```
┌─ sidebar (width by dropdown) ─────┬─ content ──────────────────┐
│ [ Changes ▾ | History ▾ ] [branch]│                            │
│                                   │  History  → A/B preview    │
│ History  → commit accordion       │  Changes  → A/B + Commit   │
│ Changes  → Unstaged / Staged      │  wizard   → Ours/Theirs/   │
│ wizard   → remaining conflicts    │             Result         │
└───────────────────────────────────┴────────────────────────────┘
```

Branch `DropDown` is packed on the inner HeaderBar **only while History is selected**.

### Sidebar widths

| Dropdown | min | max | fraction |
|----------|-----|-----|----------|
| History | **228** | **289** | **0.272** (unchanged) |
| Changes (idle or wizard) | ~320 | ~400 | own fraction |

On switch: set min/max/fraction, then `queue_allocate`. Snap to the mode preset. Do not keep a Changes drag as History width.

### Auto-mode (pure rule)

```text
default_sidebar_mode(has_conflicts, has_changes):
  if has_conflicts or has_changes → Changes
  else → History
```

Apply in the successful **open repository** path only. Conflicts win by sending the user to Changes with the wizard active. `MERGE_HEAD` with zero remaining conflicts is idle Changes (merge commit).

### Changes idle (no conflicted paths)

- Sidebar: Unstaged, Staged. **No Conflicts section.**
- Row click → `load_worktree_sides` / index sides → `preview.show_sides`.
- Stage / Unstage stay row suffixes.
- Composer on the content bottom bar. Existing commit rules (identity, detached HEAD, nothing staged).

### Conflicts wizard (helper under Changes)

Not a modal and not a third `ViewStack` page.

| Element | Behavior |
|---------|----------|
| When | `index.has_conflicts()` while the dropdown is Changes |
| Sidebar | Helper heading (count remaining) + **only** conflicted paths |
| Content | Existing Ours / Theirs / Result + Use ours / Use theirs / Write and stage… |
| Composer | Hidden or insensitive until the helper ends |
| After each confirmed write | Select the next remaining path; if none, leave the helper |
| History | Dropdown still switches to History mid-wizard; returning to Changes resumes the helper if conflicts remain |
| Last file | No auto-commit. Idle Changes shows the staged resolutions. Toast must not say “open Conflicts mode” |

### A/B data (W0)

`load_file_sides` stays commit-scoped. New loaders return `FileSides` (untrusted bytes; NUL → binary):

| Row | `old_text` | `new_text` |
|-----|------------|------------|
| Unstaged modified | index blob (HEAD if missing) | worktree |
| Unstaged deleted | index / HEAD | `None` |
| Untracked | `None` | worktree |
| Staged | HEAD | index |
| Conflicted | **refuse** — wizard only | |

---

## 3. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Three `AdwViewStack` pages (changes / history / conflicts) | W1 collapses to one split; Conflicts pane widgets move into the Changes wizard |
| History split is 228–289px with branch `DropDown` on the same bar | Mode `DropDown` replaces the “Git History” label; hide branch outside History |
| `PreviewPane::show_sides` already aligns and paints hunks | W2 reuses it; do not fork a second A/B widget |
| `load_file_sides` is parent-tree vs commit | W0 adds worktree/index sides |
| Changes lists conflicted paths but rows are not activatable | W3 **omits** them from idle lists; wizard owns them |
| Commit tooltip still says Conflicts is not in this version | W3 deletes that copy |
| F9 is bound to History `OverlaySplitView` only | After W1 it toggles the one split; tooltip is Sidebar |
| H2 hides F9 + mode cluster until a repo is open | Cluster goes away; F9 still hidden until open |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Window chrome | `crates/app/src/window.rs` |
| Git loaders | `crates/app/src/git.rs` |
| Shortcuts | `crates/app/src/chrome.rs` |
| L4 | `CHANGELOG.md` · `README.md` · `PLAN-CONCEPT.md` · `data/git-mgr.1` · `SECURITY.md` (chrome wording) |
| Execution | `docs/WORKBOARD.md` · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **W0** | Worktree/index `FileSides`; `default_sidebar_mode`; fixtures | Chrome; HeaderBar; wizard UI |
| **W1** | One split; two-item dropdown; per-mode width; remove mode cluster; F9 copy | Worktree A/B click; wizard; Restore Session |
| **W2** | Changes rows → `show_sides`; composer on content bar | Wizard; third dropdown item |
| **W3** | Wizard helper; auto-mode on open; stale copy | Auto-switch on refresh; auto-commit; mergetool |

---

## 4. Master order of operations

```text
W0 Worktree FileSides + mode rule     [shipped `4cde197`]
   → fixtures green; no chrome
        │
        ▼
W1 Sidebar dropdown + one split       [shipped `1635823`]
   → History unchanged; cluster gone
        │
        ▼
W2 Changes A/B + composer             [shipped `fd530cb`]
   → click a changed file; Before/After
        │
        ▼
W3 Conflicts wizard + auto-open       [shipped `bcadca7`]
   → helper under Changes; open-only auto-mode
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **W0** | Data | UI must not call `load_file_sides` for the worktree | T1–T8 green; History fixtures still pass |
| **W1** | Shell | One switcher before filling Changes | Two dropdown items; History width restored; no HeaderBar cluster |
| **W2** | Changes | A/B needs W0 + a Changes sidebar | Click unstaged/staged → existing preview engine |
| **W3** | Wizard | Helper needs Changes as the host | Conflicts not a mode; auto-mode on open only |

Defer per-phase implementation lists until that phase is `active`. W0 tracker: [w0.md](./w0.md).

---

## 5. Verification

Declared: `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets`. No `meson test` Domain A/B.

| Phase | Checks |
|-------|--------|
| W0 | T1–T8; existing History / Restore / commit / conflict fixtures |
| W1 | Gates + visual: History 228–289; dropdown two items; F9 toggles split |
| W2 | Gates + T4–T7 through the UI path |
| W3 | Gates + T1–T3 on open; T8; wizard ends without auto-commit |

| ID | Contract |
|----|----------|
| T1 | `default_sidebar_mode(false, false) → History` |
| T2 | Dirty, no conflicts → Changes |
| T3 | Conflicts (with or without other dirty files) → Changes |
| T4 | Unstaged modified: old HEAD/index, new worktree |
| T5 | Untracked: old `None`, new worktree |
| T6 | Deleted: new `None` |
| T7 | Staged-only: old HEAD, new index |
| T8 | Conflicted path refused by the A/B loader |
| T9 | Existing `load_file_sides` fixtures still pass |
| T10 | `commit_index` still refuses conflicts; merge commit still two parents |

---

## 6. Docs and CHANGELOG on ship

| Phase | L4 |
|-------|-----|
| W0 | None required (internal API + tests) |
| W1 | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `git-mgr(1)` · shortcuts overlay (F9) |
| W2 | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT (Changes A/B) |
| W3 | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `SECURITY.md` chrome wording · `git-mgr(1)` |

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Two switchers desync | W1 **removes** the HeaderBar cluster |
| History sidebar stays at Changes width | Restore 228–289 on History select |
| Refresh steals History | Auto-mode only on successful open |
| `load_file_sides` used for worktree | W0 loader; T8 refuses conflicted paths |
| Wizard reintroduces a Conflicts page | No `ViewStack` child named `conflicts` after W3 |
| Branch + mode dropdown in 228px | Hide branch outside History |

Rollback: revert the phase commit; three-mode HeaderBar remains until W1 ships.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | W3 shipped `bcadca7` (2026-09-02) |
| 1.0.3 | W2 shipped `fd530cb` (2026-09-02) |
| 1.0.2 | W1 shipped `1635823` (2026-09-02) |
| 1.0.1 | W0 shipped `4cde197` (2026-09-02) |
| 1.0.0 | Program opened from locked operator decisions (2026-09-02) |
