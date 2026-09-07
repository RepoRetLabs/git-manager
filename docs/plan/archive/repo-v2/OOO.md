---
title: "repo-v2 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for Repository tree accent selection, mouse click, and a jailed single-pane editor (undo/redo, find/replace, save, path).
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
last_updated: "2026-09-06"
---

# repo-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — editor save is an explicit jailed worktree write (never `.git`, no hooks).  
**Predecessor:** [repo-v1](../repo-v1/OOO.md) (tabs + tree + copy/drop). This program is the file *surface*, not another file manager.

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
| G1 | Repository tree rows show **which** path is current. Fill uses Adwaita `@accent_bg_color` / `@accent_fg_color` (follow / light / dark). Keyboard and pointer share that paint. |
| G2 | Pointer **click** selects a file and opens it; click on a folder toggles expand. Drag-copy still starts after the GTK threshold. |
| G3 | Opening a Repository file does **not** use Before \| After, hunk paint, or Preferences **Line change only**. Commits and History keep that pane. |
| G4 | That file is **editable**: GtkSourceView undo/redo, Find/Replace, explicit Save. Binary and invalid UTF-8 stay non-editable. |
| G5 | The editor header shows a **display path** rooted at the open worktree folder name (`<repo>/<rel>`), the same worktree Settings / Ctrl+O opened. Tooltip may show the absolute path. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| LSP, minimap, git blame, hex editor | Not requested; keep GtkSourceView |
| Autosave | Writes stay explicit ([SECURITY.md](../../../SECURITY.md)) |
| Cut / move / rename | repo-v1 copy-only |
| Editing Commits or History A/B | Separate logic (G3) |
| `SidebarMode` rename | Internal; still `Changes` |
| Opening or writing `.git` | Trust |
| `MimeType=inode/directory` | Denied |
| GtkSource `FileSaver` / `FileLoader` | Bypass the worktree jail |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Repository files never go through FileSides / align_sides / diff tags.
Commits and History still use PreviewPane Before|After.
Editor save is jailed, confirmed-by-keystroke (Ctrl+S or Save), no hooks.
A dirty buffer is not replaced by the 1s status refresh.
Sidebar Up/Down do not steal keys while the editor (or find bar) is focused.
Tree dest stays worktree-relative, never `.git`, never `..`.
```

---

## 2. Current state evaluation

Live GTK was exercised by the user after repo-v1. This evaluation is from that report plus the as-built code (not a second in-window run).

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| No highlight on navigate or click | `highlight_tree_place` adds CSS `selected` / `nav-cursor` | Paint rules are `.boxed-list > row.commit-file.selected`. Commits lists have `boxed-list`. The tree `ListBox` is only `history-list`. `SelectionMode::None` so GTK has no native selection fill. | **S1** |
| No mouse click | `GestureClick` `released` → `select_tree_path(..., false)`; `connect_activate` for Enter | (1) Highlight missing, so a click that *does* load After still looks dead. (2) `DragSource` is added **after** the click controller; GTK4 capture runs last-added first, so drag can claim the sequence and `released` never fires. (3) Folder click uses `activate=false`, so folders never toggle from the pointer. | **S1** |
| Before \| After + line changes | `select_tree_path` → `workdir::load_preview` → `PreviewPane::show_sides` | `load_preview` returns `FileSides { old_text: None, new_text: Some(text) }`. `align_sides(None, Some(text))` treats **every line as Added**. Headers stay “Before” / “After”. `after_only` is only the Tools dock, not Repository. Line-change-only still applies. Buffers are `enable_undo(false)`; `PreviewDiffView` is `editable: false`. | **S2** |
| Undo / redo / Find / Replace / Save | None on this surface | Conflicts **Result** is the only editable SourceView (`enable_undo(true)`). `sourceview5` 0.11 has `SearchContext` / `SearchSettings`, not a SearchBar widget. No `editor.rs`. Save would be a new jailed write. | **S3** **S4** |
| Full path from the source folder | Row tooltip is worktree-relative `rel` only | After header is the word “After” plus **Open**. HeaderBar path button is the worktree, not the file. Settings `projects-folder` + Ctrl+O choose that worktree. | **S2** |

### Code anchors (do not “fix” here)

| Surface | Path |
|---------|------|
| Tree list CSS class | `crates/app/src/window.rs` `build_changes_pane` — `css_classes(["history-list"])`, `SelectionMode::None` |
| Accent CSS | `data/theme-selector.css` — `.boxed-list > row.commit-file.selected` uses `@accent_bg_color` |
| Click + drag | `append_tree_row` — `GestureClick` then `DragSource` |
| Folder click | `select_tree_path(..., activate)` — toggle only when `activate` |
| File open | `select_tree_path` → `workdir::load_preview` → `preview.show_sides` |
| After-only | `PreviewPane::set_after_only` from Tools dock only (`pane::tools_preview_after_only`) |
| Preview buffers | `build_preview_pane` — `enable_undo(false)`; `preview_view.rs` `editable: false` |
| Content stack | `content_host`: `preview` \| `wizard` \| `github` — no editor page |
| Path | `FileSides.path` is `rel`; labeled pane titles are literal `Before` / `After` |

### Path contract (G5)

**Display path** is rooted at the **open worktree** (the folder Settings / Ctrl+O selected), not `/home/…` and not the projects-folder parent unless that parent *is* the worktree.

```text
workdir = /home/stubb/code/git-manager
rel     = crates/app/src/window.rs
show    = git-manager/crates/app/src/window.rs
```

If the worktree is a first-level child of `projects-folder`, that string is also grant-relative. Repos opened outside the grant still use `<worktree-name>/<rel>`. Tooltip: absolute path. Do not put the file path in the HeaderBar path button (that control is still the repository picker).

### Why a separate editor (G3)

repo-v1 reused History’s `FileSides` so the right column would not be empty. That is the wrong type: no “before”, so the diff engine paints a full-file add. **Line change only** then hides “unchanged” lines — with `old_text: None` there are none, so the user still sees a green After column. Tools `after_only` only hides Before when the dock is open; it does not drop diff tags.

**Do not** set `after_only` on `PreviewPane` for Repository. Add a `content_host` page and a noun module `crates/app/src/editor.rs`.

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `tree_highlight(current, cursor, row)`: current match → Selected; else cursor match → Cursor; else None | S1 | unit |
| T2 | `tree_click(is_dir)`: file → OpenFile; dir → ToggleDir | S1 | unit |
| T3 | Selected/nav-cursor CSS for `list.repo-tree > row.commit-file` uses `@accent_bg_color` (and selected name uses `@accent_fg_color`), not a hardcoded RGB | S1 | unit (`include_str` CSS) |
| T4 | Pointer press selects; drag is COPY after threshold (policy: click handled on **pressed**, not only `released`) | S1 | unit + GTK note |
| T5 | `tree_nav_len` stays file count + 2 (GitHub, History) | S1 | unit (regression) |
| T6 | `load_file` returns `WorktreeFile` (rel, text, binary). Type has **no** `old_text` | S2 | unit |
| T7 | `load_file` does not call `align_sides`; `file_uses_diff_tags() == false` | S2 | unit |
| T8 | `file_display_path(workdir, rel)` is `<workdir.file_name()>/<rel>` with `/`; refuses `..` and `.git` | S2 | unit |
| T9 | Directory → not a file; NUL bytes → binary; invalid UTF-8 → not editable | S2 | unit |
| T10 | Line-change-only GSettings does not change `WorktreeFile` (no flags to hide) | S2 | unit |
| T11 | `write_file` overwrites a jailed file; refuses `.git`, `..`, directories, dest outside worktree | S3 | unit |
| T12 | `write_file` / load helpers do not take a git2 type | S3 | unit |
| T13 | `buffer_dirty(original, now)` is true iff bytes differ | S3 | unit |
| T14 | `reload_allowed(dirty)` is false while dirty (1s refresh must not `set_text`) | S3 | unit |
| T15 | `leave_editor(dirty, confirmed)`: dirty + not confirmed → stay; else leave | S3 | unit |
| T16 | Editor undo is enabled (`editor_undo_enabled() == true`); preview buffers stay false | S3 | unit |
| T17 | Find/Replace does not call `write_file` (buffer only until Save) | S4 | unit |
| T18 | Search defaults: wrap on, case-insensitive off-by-default matches GNOME Text Editor wrap; case-sensitive is a toggle | S4 | unit |
| T19 | Replace in a `&str` helper applies one match / all matches without touching disk | S4 | unit |
| T20 | SECURITY: editor save is the write; `.git` is never a dest; Find/Replace is not a write | S3–S4 | unit |

Commits/History `FileSides` tests stay green (no rewrite of `PreviewPane` for this program).

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Tree `ListBox` is `history-list` only; accent CSS requires `.boxed-list` | S1 adds class `repo-tree` and scoped `list.repo-tree >` rules (History expander children untouched) |
| `DragSource` on every row | S1: select on **pressed**; keep COPY drag after threshold |
| `load_preview` → `FileSides` | S2 replaces tree open with `load_file` / `WorktreeFile` |
| `content_host` has no editor page | S2 adds `editor`; wizard/github/preview unchanged |
| `window.rs` is already the shell | Logic in `workdir.rs` (jail, path, write) + new `editor.rs` (dirty, search policy). Thin GTK in `window.rs` |
| sourceview5 has `SearchContext`, not SearchBar | S4: `gtk::SearchBar` (or overlay) + `SearchContext` |
| 1s `refresh_changes` calls `refresh_tree` | Must not reload a dirty buffer (T14) |
| Sidebar key handler swallows arrows unless composer-focused | S3: proceed when focus is in `.repo-editor` or the find bar |
| Conflicts Result already edits + confirms write | Pattern only; do not reuse the wizard stack |
| Projects folder is a **grant**, not the file path root | G5 uses the **open worktree** name |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Tree + shell | `crates/app/src/window.rs` |
| Jail / tree policy | `crates/app/src/workdir.rs` |
| Editor policy | `crates/app/src/editor.rs` (create S2) |
| Accent CSS | `data/theme-selector.css` |
| Shortcuts | `crates/app/src/chrome.rs` |
| Map | `kit/RULES.md` (`editor.rs` on S2 ship) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/repo-v2/`; workboard; `docs/README.md`; `docs/plan/README.md`; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior claims |
| **S1** | `window.rs` (tree controllers/highlight); `workdir.rs` T1–T5; `theme-selector.css`; chrome if click copy; L4 listed for S1; annex; workboard | Editor page; `PreviewPane` edits; FileSides for tree |
| **S2** | `editor.rs`; `workdir.rs` `load_file` / display path; `window.rs` `content_host` editor page; T6–T10; L4 | Save/write; Find/Replace chrome; diff tags on editor |
| **S3** | `write_file`; dirty/leave; Save + Ctrl+S; undo; focus-proceed; T11–T16; SECURITY | Autosave; `FileSaver`; writing `.git`; clobber dirty |
| **S4** | Find/Replace bar + T17–T20; chrome shortcuts | Disk writes from Replace; a second editor |

---

## 5. Master order of operations

```text
repo-v1  Repository|Commits + jailed tree   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T20
   → board Optional annex; no product Rust
        │
        ▼
S1 Accent highlight + pointer click
   → T1–T5; G1 G2
        │
        ▼
S2 Single-pane file surface + display path
   → T6–T10; G3 G5 (read-only editor widget OK)
        │
        ▼
S3 Edit + undo/redo + Save
   → T11–T16; G4 minus Find/Replace
        │
        ▼
S4 Find/Replace
   → T17–T20; G4 complete
```

S1 before S2: without a visible, clickable current row the editor has no input.  
S2 before S3: must leave `PreviewPane` before enabling undo on a diff view.  
S3 before S4: search binds the same buffer Save already owns.

Defer per-phase implementation notes until that phase is `active`. Later phases: table only.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | repo-v1 tree lists; open uses After-only `FileSides`; no accent on tree rows; click unreliable |
| **Issue** | Empty highlight, dead click, wrong preview type, no editor |
| **Fix** | Register evaluation + T1–T20. No product Rust |
| **Allow** | Annex; workboard; docs indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior; `SidebarMode` rename |
| **Exit** | Optional annex points here; T1–T20 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | Annex registered; tree CSS still misses accent; click vs drag still wrong |
| **Issue** | User cannot see or reliably click the current file |
| **Fix** | Accent CSS for `repo-tree` rows; select on press; folder click toggles; keep COPY drag |
| **Allow** | `window.rs` (tree); `workdir.rs` T1–T5; `data/theme-selector.css`; S1 L4; annex; workboard |
| **Deny** | `editor.rs`; Save; changing Commits/History preview |
| **Exit** | T1–T5; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | Tree accent + click ship. Open still uses `FileSides` After-only `PreviewPane` |
| **Issue** | Repository files show Before \| After and line-change paint |
| **Fix** | `WorktreeFile` + `editor.rs` + `content_host` editor page; display path `<repo>/<rel>`; no diff tags |
| **Allow** | `editor.rs`; `workdir.rs` `load_file` / display path; `window.rs` editor page; T6–T10; L4 listed for S2; annex; workboard |
| **Deny** | Save/write; Find/Replace chrome; diff tags on the editor; changing Commits/History `PreviewPane` |
| **Exit** | T6–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3

S3 is **`done`**. Tracker: [s3.md](./s3.md).

| Field | Value |
|-------|--------|
| **Current state** | Single-pane read-only editor + display path ship |
| **Issue** | Buffer is not editable; no undo; no Save |
| **Fix** | `write_file`; dirty/leave; Save + Ctrl+S; undo; focus-proceed; T11–T16 |
| **Allow** | `write_file`; dirty/leave; Save + Ctrl+S; `enable_undo(true)` / `editable(true)`; focus-proceed; T11–T16; SECURITY; L4 listed for S3; annex; workboard |
| **Deny** | Autosave; GtkSource `FileSaver` / `FileLoader`; writing `.git`; clobber dirty; Find/Replace chrome |
| **Exit** | T11–T16; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S4

S4 is **`done`**. Tracker: [s4.md](./s4.md).

| Field | Value |
|-------|--------|
| **Current state** | Edit + undo/redo + Save ship |
| **Issue** | No Find/Replace on the Repository editor |
| **Fix** | Find/Replace bar + `SearchContext`; T17–T20 remaining |
| **Allow** | Find/Replace bar; T17–T20; chrome shortcuts; L4 listed for S4; annex; workboard |
| **Deny** | Disk writes from Replace (buffer only until Save); a second editor; Autosave; GtkSource `FileSaver` / `FileLoader`; writing `.git` |
| **Exit** | T17–T20; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; board Optional annex; no product Rust |
| **S1–S4** | `cargo fmt --check`; kit clippy (`-D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit` |
| **S3–S4** | Certification pre/post compile pair when recipes run (`build-aux/certify.py`) |

Do not invent gates. Live GTK click/accent is **not** a Domain A/B gate; closest check is T1–T4 plus a manual `./build-aux/run-dev.sh` note on ship.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **S0** | Workboard + annex indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map row |
| **S1** | CHANGELOG · README · PLAN-CONCEPT (selection + click) |
| **S2** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · `kit/RULES.md` (`editor.rs`) |
| **S3** | CHANGELOG · README · PLAN-CONCEPT · SECURITY (editor save) · `git-mgr(1)` |
| **S4** | CHANGELOG · README · PLAN-CONCEPT · chrome shortcuts · `git-mgr(1)` |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Drag no longer starts after click-on-press | Keep `DragSource` COPY; threshold still GTK default; do not use `released` as the only select |
| Accent CSS fights `.boxed-list` History files | Scope new rules to `list.repo-tree >` (Repository tree only), not expander children |
| Huge files stall the UI | S2: size cap → status page (not editable); do not `set_text` tens of MB |
| Invalid UTF-8 round-trip | S2: not editable (same bucket as binary) |
| 1s refresh wipes edits | T14; skip `load_file` while dirty |
| Ctrl+S vs composer Ctrl+Return | Separate actions; Save enabled only on editor page |
| Find bar vs sidebar keys | Same proceed-on-focus as composer |

Rollback: revert the phase commit. Do not leave Repository files on `show_sides` after S2 ships.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | S4: Find/Replace + T17–T20; program complete pending archive (2026-09-06) |
| 1.0.3 | S3: edit + undo/redo + Save + T11–T16; S4 brief filled (2026-09-06) |
| 1.0.2 | S2: single-pane file + display path + T6–T10; S3 brief filled (2026-09-06) |
| 1.0.1 | S1: tree accent + pointer press select + T1–T5; S2 brief filled (2026-09-06) |
| 1.0.0 | S0: evaluation + Repository editor map + QA T1–T20 (2026-09-06) |
