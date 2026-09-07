---
title: "repo-v3 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for Repository chrome: History last on Commits, New file/folder/trash on their own row, unchanged Repository|Commits tabs, and a jailed tree context menu.
version: "1.0.2"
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

# repo-v3 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — context-menu actions reuse jailed create/copy/delete/paste (never `.git`, no hooks).  
**Predecessor:** [repo-v2](../repo-v2/OOO.md) (accent, click, editor). This program is the **chrome** around that tree.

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
| G1 | On **Commits**, the **History** switcher sits at the **bottom** of the pane, the same slot as on **Repository**. The commit composer is above History, not below it. |
| G2 | **New file**, **New folder**, and **Delete** (trash) sit on their **own row** below the tab header. They do not share a row with the tabs. |
| G3 | **Repository** and **Commits** tab buttons stay where they are: linked pair, full-width under GitHub, same labels and toggle behavior. |
| G4 | **Right-click** in the Repository file tree selects the row (no open / no folder toggle) and offers New file, New folder, Copy, Paste, Delete. Empty-area click offers create + Paste. Actions are the existing jailed helpers. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Cut, move, rename, Properties | repo-v1 copy-only; not requested |
| Context menu on Commits / History lists | Request is Repository / files view |
| Changing `SidebarMode` or tab auto-select | Internal; keep `Changes` / `live_repo_tab` |
| New write paths or hook execution | Trust; reuse create/copy/delete/paste |
| `MimeType=inode/directory` | Denied |
| Editor Find/Replace / Save changes | repo-v2 shipped |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Repository|Commits tabs stay a linked pair under GitHub.
History is the last chrome slot on both tabs.
Composer is never below History.
Tree dest stays worktree-relative, never `.git`, never `..`.
Secondary click does not open a file or toggle a folder.
Context menu is not a write; Save/create/delete/paste still are.
```

---

## 2. Current state evaluation

Live GTK was exercised by the user after repo-v2. This evaluation is from that report plus the as-built code (not a second in-window run).

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| Commits: History not at the bottom like Repository | `add_bottom_bar(&to_history)` then `add_bottom_bar(&composer)` | libadwaita **1.7.6** `add_bottom_bar` **appends**. First bar is the **top** of the bottom stack. Composer visible on Commits pushes History **up**; on Repository composer is hidden so History looks bottom-aligned. Older PLAN-CONCEPT copy (“above the commit composer”) matches this bug, not the requested slot. | **S1** |
| New file / folder / trash on the tab row | `tab_bar` = `tabs` + `tree_actions` horizontal | repo-v1 packed icons beside the linked tabs to save a row. Tabs shrink; icons sit on G3’s row. | **S1** |
| Tabs must not move | `tab_files` / `tab_commits` linked, `hexpand`, under GitHub | Keep that top bar; only remove `tree_actions` from it. | **S1** |
| No right-click in the tree | `GestureClick` default button **1** on `pressed`; `DragSource` COPY | No button-3 controller. Keyboard Copy/Paste/Delete and toolbar buttons exist; pointer has no menu. | **S2** |

### Code anchors (do not “fix” here)

| Surface | Path |
|---------|------|
| Bottom bars | `crates/app/src/window.rs` `build_changes_pane` — `add_bottom_bar(&to_history)` then `add_bottom_bar(&composer)` |
| Tab + icons | same — `tab_bar.append(&tabs); tab_bar.append(&tree_actions)` |
| Tab switch hide | `show_repo_tab_apply` — `tree_actions.set_visible` / `composer.set_visible` |
| Primary click | `append_tree_row` — `GestureClick` after `DragSource`; `n_press==1`; `tree_click` |
| Jailed actions | `prompt_tree_create` / `tree_copy` / `tree_paste` / `confirm_tree_delete` |

### Target chrome

```text
Repository                          Commits
[ GitHub ]                          [ GitHub ]
[ Repository | Commits ]            [ Repository | Commits ]
[ New file  New folder  Trash ]     [ lists (vexpand) ]
[ tree (vexpand) ]                  [ composer (when dirty) ]
[ History ]                         [ History ]
```

Tabs occupy the same top-bar slot on both pages. Tree actions live on the **files** page (hidden with that page). Composer lives on the **commits** page, **above** History. History is the **only** `add_bottom_bar`.

### Right-click policy (G4)

| Target | Menu | Pointer |
|--------|------|---------|
| File | New file, New folder, Copy, Paste, Delete | Select; do **not** open |
| Folder | same | Select; do **not** toggle |
| Empty list | New file, New folder, Paste | Leave current place |

Paste is listed always; sensitive iff the tree clipboard (or GDK file list) is non-empty. New file/folder still use `paste_dest` of the selected row. Delete stays confirmed. No new jail.

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `repo_pane_slots(Repository)` is Tabs, TreeActions, Tree, History. Last is History. | S1 | unit |
| T2 | `repo_pane_slots(Commits)` is Tabs, CommitLists, Composer, History. Last is History. No TreeActions. | S1 | unit |
| T3 | `tabs_row_is_switcher_only()` is true (tree actions are not on the tab row) | S1 | unit |
| T4 | `tree_nav_len` stays file count + 2 (GitHub, History) | S1 | unit (regression) |
| T5 | `tree_context_button()` is 3 (right click) | S2 | unit |
| T6 | `tree_secondary_click()` is SelectOnly (not OpenFile / ToggleDir) | S2 | unit |
| T7 | File/Folder menus include Copy and Delete; Empty does not include Delete or Copy | S2 | unit |
| T8 | `tree_menu_paste_sensitive(has_clipboard)` is true iff clipboard | S2 | unit |
| T9 | Each `TreeMenuItem` maps to an existing action (create file/dir, Copy, Paste, Delete) — no new write helper | S2 | unit |
| T10 | SECURITY: context menu is not a write; dest still refuses `.git` / `..` | S2 | unit |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| libadwaita 1.7 `add_bottom_bar` **appends** | Do not rely on “first bar is bottom-most”. History must be the last added bottom bar, or the only one. |
| Composer is a bottom bar today | S1 moves it into the Commits inner page so History is the sole bottom bar (same as Repository). |
| `tab_bar` is one top bar | S1: tabs stay; `tree_actions` leave that box. |
| `DragSource` on every row; primary click on **pressed** | S2: button **3** only; do not change button-1 press/open. |
| Jail already owns create/copy/delete/paste | S2 GTK calls those functions; policy enums in `workdir.rs`. |
| `window.rs` is the shell | Slot/menu policy in `workdir.rs`; thin GTK in `window.rs`. |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Shell layout + menu | `crates/app/src/window.rs` |
| Slot / menu policy | `crates/app/src/workdir.rs` |
| Shortcuts overlay | `crates/app/src/chrome.rs` (S2 if a Menu accelerator is documented) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/repo-v3/`; workboard; `docs/README.md`; `docs/plan/README.md`; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior claims |
| **S1** | `window.rs` chrome (tabs/actions/composer/History); `workdir.rs` T1–T4; L4 listed for S1; annex; workboard | Context menu; editor/Save; `SidebarMode` rename; `.git` writes |
| **S2** | Tree button-3 `PopoverMenu`; `workdir.rs` T5–T10; chrome if Menu key; L4; SECURITY if copy changes | Cut/rename; menu on Commits/History; new jail; button-1 behavior change |

---

## 5. Master order of operations

```text
repo-v2  accent + click + editor   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T10
   → board Optional annex; no product Rust
        │
        ▼
S1 History last + tree-action row
   → T1–T4; G1 G2 G3
        │
        ▼
S2 Right-click context menu
   → T5–T10; G4
```

S1 before S2: the tree-action row is the same verbs the menu will expose; layout must settle so the menu is not compensating for a packed tab bar.

Defer per-phase implementation notes until that phase is `active`. Later phases: table only.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | repo-v2 editor ships; Commits History sits above composer; icons share the tab row; no tree context menu |
| **Issue** | Chrome slot and missing right-click |
| **Fix** | Register evaluation + T1–T10. No product Rust |
| **Allow** | Annex; workboard; docs indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T10 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | Annex registered; History still above composer on Commits; icons on the tab row |
| **Issue** | G1–G3 |
| **Fix** | Tabs-only tab bar; tree actions on the files page; composer on the commits page; History sole bottom bar |
| **Allow** | `window.rs` chrome; `workdir.rs` T1–T4; S1 L4; annex; workboard |
| **Deny** | Context menu; editor/Save; `SidebarMode` rename |
| **Exit** | T1–T4; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | Chrome slots match G1–G3 |
| **Issue** | No right-click |
| **Fix** | Button 3 + SelectOnly + PopoverMenu → existing jailed actions |
| **Allow** | Tree menu; T5–T10; L4; SECURITY if needed |
| **Deny** | Cut/rename; Commits/History menus; new write helper; button-1 change |
| **Exit** | T5–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; board Optional annex; no product Rust |
| **S1–S2** | `cargo fmt --check`; kit clippy (`-D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit` |
| **S2** | Certification pre/post compile pair when recipes run (`build-aux/certify.py`) |

Do not invent gates. Live GTK layout/menu is **not** a Domain A/B gate; closest check is T1–T10 plus a manual `./build-aux/run-dev.sh` note on ship.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **S0** | Workboard + annex indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map row |
| **S1** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` (History slot + action row) |
| **S2** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · chrome if Menu key |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Composer in content loses ToolbarView spacing | Keep composer CSS; lists_scroll still `vexpand` |
| Hidden tree_actions top bar still takes height | Put actions **inside** the files page, not a second top bar |
| Button 3 vs DragSource | Separate gesture, `set_button(3)`; primary click unchanged on **pressed** |
| Right-click opens the file | T6 SelectOnly; `select_tree_path(..., false)` |
| Menu invents a write | T9–T10; call existing helpers |

Rollback: revert the phase commit. Do not leave History below the composer after S1.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | S2: right-click context menu + T5–T10; program complete pending archive (2026-09-06) |
| 1.0.1 | S1: History last + tree-action row + T1–T4; S2 brief filled (2026-09-06) |
| 1.0.0 | S0: evaluation + Repository chrome map + QA T1–T10 (2026-09-06) |
