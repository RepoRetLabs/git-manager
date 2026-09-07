---
title: "repo-v4 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for Repository tree menu host (no list autoscroll), jailed Rename (F2), New file/folder accelerators, and Tools overlay sliding editor/GitHub/wizard content.
version: "1.0.4"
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

# repo-v4 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — Rename is a jailed `fs::rename` (never `.git`, no overwrite, no hooks).  
**Predecessor:** [repo-v3](../repo-v3/OOO.md) (menu verbs). This program is *where* the menu lives, Rename, accels, and Tools content motion.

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
| G1 | A Repository tree context menu that would leave the window does **not** scroll the file list when the pointer moves toward it. The popover is parented **outside** the files `ScrolledWindow` and opens to the **right** (into the content column). |
| G2 | **Rename** is on the file/folder context menu and **F2**. Same-parent basename change; jailed `fs::rename`; no overwrite; never `.git`. |
| G3 | **Ctrl+N** creates a new file; **Ctrl+Shift+N** a new folder; **Delete** still deletes in the tree. **Ctrl+N** is no longer New Window (menu item stays, no accelerator). |
| G4 | When the Tools overlay slides in, **editor**, **GitHub**, and **conflict wizard** content move with it (inset, same spring as preview empty/binary). Preview Before\|After keeps its existing translate. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Cut / move to another folder | Rename is basename-only |
| Context menu on Commits / History | Still Repository tree only |
| New Window accelerator | Explicitly removed (G3) |
| `MimeType=inode/directory` | Denied |
| Autosave / hooks on rename | Trust |
| Changing `SidebarMode` | Internal |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Popover parent is not a descendant of the files ScrolledWindow.
Rename dest is worktree-relative, never `.git`, never `..`, never an existing name.
Delete is not a window-wide accelerator (editor and composer keep Delete).
Ctrl+N does not open a new window.
Tools slide progress is one value; preview translate and other pages inset.
```

---

## 2. Current state evaluation

Live GTK after repo-v3. This evaluation is from the report plus as-built code.

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| Menu outside the window; moving toward it scrolls the file list | `show_tree_context` `popover.set_parent(parent)` on the **row** or list (inside `files_scroll`) | GTK4 `GtkPopover` attached inside a `ScrolledWindow` with `scroll-to-focus` (default on) scrolls the viewport when the popover presents or the pointer approaches an overflow. Position default is **Bottom**, so a menu near the window edge leaves the window. | **S1** |
| No Rename | repo-v1 non-goal; menu is New/Copy/Paste/Delete | No `rename_path`; no F2 | **S2** |
| New file / folder / Delete shortcuts | Delete is tree-key only; Ctrl+N is `app.new-window`; no New folder accel | `main.rs` `set_accels_for_action("app.new-window", &["<Control>n"])`; chrome General “New window” | **S3** |
| Right panel should slide content | `apply_tools_pane_mode` only `preview.play_preview_slide` | `content_host` editor / github / wizard are not on `PreviewSlideLayout`. Overlay covers them instead of pushing. | **S4** |

### Code anchors (do not “fix” here)

| Surface | Path |
|---------|------|
| Menu parent | `window.rs` `show_tree_context` — `set_parent(parent)` |
| Accels | `crates/app/src/main.rs` `app.new-window` |
| Menu item accel | `window.rs` `accel_item("_New Window", …, "<Control>n")` |
| Delete key | `workdir::tree_edit_key` + `handle_changes_sidebar_key` when tree active |
| Preview slide | `PreviewSlideLayout` on preview/empty/binary clips only |
| Tools apply | `apply_tools_pane_mode` → `play_preview_slide` |

### Target menu host (G1)

```text
files_page (Box)          ← popover parent
  tree_actions
  files_scroll            ← do not parent here or on rows
    ListBox
```

Click coordinates translate from the row/list onto `files_page`. `GtkPopover::position` is **Right**.

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `tree_menu_host_kind()` is OutsideScroll | S1 | unit |
| T2 | `tree_menu_position()` is Right | S1 | unit |
| T3 | `show_tree_context` parents onto the ScrolledWindow’s **parent**, not the click widget | S1 | unit (`include_str`) |
| T4 | `tree_nav_len` stays file count + 2 | S1 | unit (regression) |
| T5 | `rename_path` changes basename; refuses `.git`, `..`, empty, existing dest, outside | S2 | unit |
| T6 | `rename_path` does not take git2; no hooks | S2 | unit |
| T7 | File/Folder menus include Rename; Empty does not | S2 | unit |
| T8 | `tree_command_key` F2 (no mods) is Rename | S2 | unit |
| T9 | SECURITY: rename is jailed `fs::rename`; `.git` never dest | S2 | unit |
| T10 | Ctrl+N (no Shift) is NewFile; Ctrl+Shift+N is NewFolder | S3 | unit |
| T11 | Delete without Ctrl is still Delete; Ctrl+Delete is not | S3 | unit |
| T12 | `app.new-window` is not bound to `<Control>n` | S3 | unit (`include_str` main.rs) |
| T13 | Shortcuts overlay lists New file Ctrl+N, New folder Ctrl+Shift+N, Rename F2; not New window Ctrl+N | S3 | unit (`include_str` chrome.rs) |
| T14 | `tools_content_slide(Editor\|GitHub\|Wizard)` is Inset | S4 | unit |
| T15 | `tools_content_slide(PreviewDiff)` is Translate | S4 | unit |
| T16 | `apply_tools_pane_mode` updates editor/github/wizard slide progress, not only preview | S4 | unit (`include_str`) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Popover parent today is the row | S1: ancestor `ScrolledWindow` → **parent** Box (`files_page`) |
| `scroll-to-focus` on ScrolledWindow | Do not disable it (keyboard nav). Fix the parent. |
| `create_file` / `validate_name` / `jail_abs` | S2 `rename_path` reuses those |
| Editor `current_rel` | S2 retargets open file / prefix when a folder is renamed |
| Delete in TextView | S3: Delete stays **tree-key only**, not `win` accel |
| Preview clips already slide | S4 wraps editor/github/wizard with **inset** clips; do not double-translate preview |
| `wrap_preview_idle` already takes any widget | S4 reuses it |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Menu host + Rename UI + accels + slides | `crates/app/src/window.rs` |
| Jail / keys / menu items | `crates/app/src/workdir.rs` |
| Editor retarget | `crates/app/src/editor.rs` |
| Slide kind | `crates/app/src/pane.rs` |
| Accels | `crates/app/src/main.rs` · `chrome.rs` |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/repo-v4/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | `window.rs` menu host; `workdir.rs` T1–T4; S1 L4; annex | Rename; accels; Tools slide |
| **S2** | `rename_path`; F2; menu Rename; editor retarget; T5–T9; SECURITY | Cut/move; Ctrl+N rebind; Tools slide |
| **S3** | Ctrl+N / Ctrl+Shift+N; unbind New Window accel; T10–T13; chrome | Global Delete accel; restoring Ctrl+N to New Window |
| **S4** | Inset clips + slide progress on editor/github/wizard; T14–T16 | Changing preview translate math; dock After-only |

---

## 5. Master order of operations

```text
repo-v3  menu verbs + History last   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T16
   → board Optional annex; no product Rust
        │
        ▼
S1 Menu host outside scroll
   → T1–T4; G1
        │
        ▼
S2 Rename + F2
   → T5–T9; G2
        │
        ▼
S3 New file/folder accels; drop New Window Ctrl+N
   → T10–T13; G3
        │
        ▼
S4 Tools overlay slides remaining content
   → T14–T16; G4
```

S1 before S2: Rename adds a menu row on the same popover S1 reparents.  
S2 before S3: F2 is a tree command next to the S3 accels.  
S4 is independent of S2/S3 but last so chrome/jail settle first.

Defer per-phase implementation notes until that phase is `active`.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | repo-v3 menu on the row; no Rename; Ctrl+N is New Window; only preview slides |
| **Issue** | Four chrome/trust items |
| **Fix** | Register evaluation + T1–T16. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T16 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | Popover parent is the click widget inside the scroll |
| **Issue** | G1 |
| **Fix** | Parent on ScrolledWindow parent; position Right; translate coords |
| **Allow** | `window.rs` menu host; `workdir.rs` T1–T4; S1 L4 |
| **Deny** | Rename; accel rebind; Tools slide |
| **Exit** | T1–T4; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S1) menu host correct; no Rename |
| **Issue** | G2 |
| **Fix** | `rename_path`; dialog; F2; menu item; retarget editor |
| **Allow** | Jail rename; T5–T9; SECURITY; L4 |
| **Deny** | Cut/move; Ctrl+N; Tools slide |
| **Exit** | T5–T9; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3

S3 is **`done`**. Tracker: [s3.md](./s3.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S2) Rename exists; Ctrl+N still New Window |
| **Issue** | G3 |
| **Fix** | Window accels New file / New folder; unbind New Window; chrome overlay |
| **Allow** | `main.rs` accels; chrome; T10–T13 |
| **Deny** | Global Delete; restoring New Window Ctrl+N |
| **Exit** | T10–T13; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S4

S4 is **`done`**. Tracker: [s4.md](./s4.md).

| Field | Value |
|-------|--------|
| **Current state** | Preview slides; editor/GitHub/wizard do not |
| **Issue** | G4 |
| **Fix** | Inset clips + shared slide progress |
| **Allow** | window wrap + `pane.rs` kind; T14–T16 |
| **Deny** | Changing preview translate; After-only overlay |
| **Exit** | T14–T16; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certify |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; board Optional annex; no product Rust |
| **S1–S4** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| **S2 / S4** | Certification pre/post when recipes run |

Live GTK menu/slide is **not** a Domain A/B gate.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **S0** | Workboard + annex indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **S1** | CHANGELOG · README · PLAN-CONCEPT (menu host) |
| **S2** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY |
| **S3** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · chrome shortcuts |
| **S4** | CHANGELOG · README · PLAN-CONCEPT |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Menu clipped on the right | Sidebar is left; Right opens into content. Flip is GTK’s job if no room. |
| Keyboard nav no longer scrolls the current row | Do not set `scroll-to-focus` false |
| F2 / Ctrl+N while the editor is focused | Intended: rename/create in the tree dest. Delete stays tree-only |
| Rename of the open dirty file | Retarget `current_rel`; dirty bytes stay; Save writes the new path |
| Double-sliding preview | S4 does not wrap the preview stack |

Rollback: revert the phase commit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | S4: Tools content slide + T14–T16; program complete pending archive (2026-09-07) |
| 1.0.3 | S3: New file/folder accels + T10–T13; S4 brief filled (2026-09-07) |
| 1.0.2 | S2: Rename + F2 + T5–T9; S3 brief filled (2026-09-07) |
| 1.0.1 | S1: menu host outside scroll + T1–T4; S2 brief filled (2026-09-07) |
| 1.0.0 | S0: evaluation + QA T1–T16 (2026-09-07) |
