---
title: "files-ux-v1 — order of operations"
description: Owns goals, locked chrome and paste/drag models, QA contracts, and phased order of operations for path done-dot baseline, Files drag/paste, markdown Preview images, and Tools-open covering Preview.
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
last_updated: "2026-09-21"
---

# files-ux-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests and fixtures a phase ships are contracts (same change set). `cargo test --all-targets` is required on product edits and is not Domain A/B.

Untrusted bytes stay **data**. Preview is GTK widgets / crate rasters — **not WebKit**. Markdown `![](…)` is jailed worktree only. Files paste/drop copies into the jail; destinations never land under `.git` or `.git-mgr`.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked models](#3-locked-models)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [Active phase brief](#7-active-phase-brief)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal | User item |
|----|------|-----------|
| G1 | HeaderBar unviewed-complete **dot sits on the right of the path control, vertically on the same baseline as the path text** (not above the label). | UI Item 1 |
| G2 | Files-tab **drag over a folder** paints that row as selected. Holding the pointer over the folder for **1 s** expands it. Drop shows a **clear insertion/placement marker** for the copy destination. | UI Item 2 |
| G3 | Files-tab **right-click Paste** is listed and enabled when the OS or in-app clipboard has files/folders. After **deselect** (empty list), Paste lands in the **worktree root**. | UI Item 3 |
| G4 | Markdown **Preview** paints CommonMark `![alt](./file.jpg "title")` (title optional) from jailed worktree bytes. Remote / `file:` / `data:` / HTML `<img>` stay omitted. | Bug Issue 1 |
| G5 | Clicking a markdown file **while Tools is open** stores Split under the hood and **displays Preview/Viewer first** (not a visible split). Closing Tools still restores Split. | Bug Issue 2 |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / HTML preview | SECURITY untrusted content |
| Remote markdown images | md-v1 T19; no HTTP image fetch |
| Move-on-drop / trash / Nautilus extension paste | Copy into jail only; Files tab is in-app |
| Rebind Ctrl+] / Tools maximize | pane-v2 already owns that |
| Full-file rewrite of `editor.rs` / `files_tree.rs` / `mod.rs` | Continuity |
| Certification as a product launcher; commit `certification/` or `.git-mgr/` | Tracked overlay is operator-owned; leave unstaged |

### Invariants (hard)

```text
Do not start a product phase until it is active on the workboard.
One child per active phase. Parent owns board SHA, CHANGELOG, Progress Tracker.
Preview never uses WebKit. HTML blocks stay dropped.
Image bytes load only after workdir::jail_abs (or equivalent) succeeds.
http(s):, file:, data:, javascript:, .git, .git-mgr, and worktree-escaping .. are Deny.
OS paste/drop copies into the jail; it does not move the source; dest symlink escape is refused.
Path done-dot remains Align::End (right). Vertical align matches the path label.
Markdown-open while Tools is showing stores Split and displays Viewer/Preview.
Tests never open live github.com. Tokens never in git config, logs, or Debug.
Do not stage certification/last_certification.* or .git-mgr/.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| **Path done-dot** | Overlay on `path_host`, `halign` End via `path_done_dot_align_end()`, `valign` **Start**, `margin_top` 2. Oracle `path_done_dot_aligns_end_on_path_host` in `picker_size.rs`. | Right side is correct; the dot sits **above** the path text. Need **Center** (same line as the heading label). |
| **Files drag** | `DragSource` COPY per row; list `DropTarget` COPY; enter/motion CSS `files-drop-target` on the **whole** list; dest from `tree_drop_dest(y)` only on drop. | No per-folder selected highlight, no 1 s hover expand, no insertion marker while dragging. |
| **Files paste menu** | `tree_menu_items` includes Paste for Empty/File/Folder/Many. Enable uses `tree_menu_paste_sensitive(has_clipboard)` on **in-app** `changes.clipboard` only (`show_tree_context`). | OS Nautilus copy does not enable Paste, so the item looks missing/dead. Probe `FileList` / `text/uri-list` when the menu opens. |
| **Paste dest after deselect** | `deselect_tree_editor` clears `tree_current` and `tree_picks`, **not** `tree_cursor`. `current_tree_rel` falls back to cursor. `paste_dest(None)` is root. | After empty-list deselect, paste still targets the last folder. Paste dest must ignore stale cursor when nothing is selected. |
| **Markdown `![alt](src "title")`** | IR `MdInline::Image { src, alt }` from pulldown `dest_url`; `resolve_md_image` + jailed capped bytes + `texture_from_media_bytes`. No title field. Picture `ContentFit::ScaleDown`, hexpand, no height request. Tests cover `./a.png` without a title. | Titled dest may fail resolve or paint at 0 height. Pin parse of dest vs title, jail, and a visible texture widget. |
| **Tools-open markdown** | `md_open_covers_as_preview` + `apply_markdown_tools_preview` store Split and call `set_covering_split_view(Preview)`. Wired from `show_file` and `present_worktree_file`. | User still sees Split while Tools (Ctrl+]) is open. Diagnose overlay flag / covering restack / `set_md_view(Split)` winning. Display must be Preview until Tools closes. |

---

## 3. Locked models

### 3.1 Path done-dot (S1)

```text
halign = End          // already shipped; keep path_done_dot_align_end()
valign = Center       // same line as path_label; drop Start + margin_top 2
pixel_size = 8
can_target = false
```

Helper lives in `src/tools/process.rs` (GTK-free). Overlay stays on `path_host` (not a sibling that reflows the path button). Do not move the dot into the label string.

### 3.2 Markdown images (S2)

`![Sample](./IMAGE_1.jpg "Sample diagram")` → `src == "./IMAGE_1.jpg"` (title is not part of the path). Load jailed capped bytes; paint raster/SVG via `paint::texture_from_media_bytes`. Picture (or equivalent) must have a **non-zero** allocated height when the texture has size. Deny schemes and jail escapes unchanged. HTML `<img>` stays omitted.

### 3.3 Tools-open covering Preview (S3)

```text
tools_overlay && markdown open
  → md_view stored Split
  → covering_split true
  → covering_editor_front false
  → visible mode Preview (Viewer)
tools close
  → uncover Split (existing spring / sync_md_view_buttons)
```

Do not change the stored mode to Preview. Do not show Editor beside Viewer while Tools covers.

### 3.4 Paste dest and menu (S4)

```text
tree_menu_paste_sensitive(internal || os_file_list || os_uri_list)
paste_dest after empty selection = PathBuf::new()   // worktree root
current_tree_rel for paste must not use tree_cursor when tree_current and tree_picks are empty
```

Copy, not move. Destinations still `paste_dest` / `copy_path` jail. Empty-list right-click remains `TreeMenuTarget::Empty` (Paste listed).

### 3.5 Drag hover / expand / marker (S5)

| Pointer over | While dragging (COPY) |
|--------------|------------------------|
| Folder row | Row uses the same `selected` CSS as a click-selected folder |
| Folder row ≥ 1000 ms without leaving | Expand that folder (`expanded` set + `apply_tree_rows`); timer resets on leave or dest change |
| File row or gap | Insertion marker (row edge or list-end line) showing `paste_dest` for that y |
| Leave list | Clear hover CSS, cancel timer, hide marker |

Drop still COPY into jailed `tree_drop_dest`. Do not auto-open files. Whole-list `files-drop-target` outline may stay as a fallback; folder hover is the primary affordance.

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Window shell and worktree editor are continuity protected | Surgical edits; one protected concern per phase |
| `files_tree.rs` owns tree GTK (drop, menu, paste) | S4 then S5; do not parallel those phases |
| Markdown IR is GTK-free in `src/preview/markdown.rs` | S2 parse tests do not need GTK |
| `tools_overlay` flag on `EditorPane` | S3 must use the live overlay flag, not “Tools widget mapped” guesses |
| Agent Instruct is dormant | No packs; hub + this annex only |
| `certification/` tracked but operator-owned | Regenerate after critical gates if required; **do not stage** |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Path chrome | `src/app/window/mod.rs`, `src/app/window/picker.rs`, `src/app/window/picker_size.rs`, `src/tools/process.rs`, `data/theme-selector.css` |
| Files tree | `src/app/window/files_tree.rs`, `src/app/window/files_changes.rs`, `src/worktree/workdir.rs`, `src/worktree/workdir_tests.rs` |
| Markdown | `src/preview/markdown.rs`, `src/preview/markdown_tests.rs`, `src/worktree/md_preview.rs`, `src/worktree/md_split.rs`, `src/worktree/editor.rs` |
| L4 | `CLI-GUIDE.md`, `CHANGELOG.md`; catalogs under `src/app/window/`, `src/worktree/`, `src/preview/`, `src/tools/` |
| Board | `docs/WORKBOARD.md`, this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/WORKBOARD.md`, `docs/plan/files-ux-v1/`, `docs/plan/README.md`, `docs/README.md` | Product Rust, L4 contracts, `certification/`, `.git-mgr/` |
| **S1** | Path overlay + `process.rs` helper + CSS + path-dot oracle + CLI-GUIDE/CHANGELOG/catalogs that name the dot | `files_tree.rs`, markdown, Tools pane layout |
| **S2** | Markdown IR + `md_preview.rs` image paint + markdown tests + L4/catalogs for Preview images | Files tree, path overlay, Tools maximize |
| **S3** | `editor.rs` / `md_split.rs` covering + `files_tree.rs` open wiring (cover call sites only) + tests + L4 | DnD/paste, path overlay, WebKit |
| **S4** | Paste menu enable, dest after deselect, workdir paste helpers + tests + L4 | DnD hover timer (S5), markdown |
| **S5** | Drag motion hover/expand/marker + CSS + tests + L4 | Path overlay, markdown parse |

---

## 5. QA contracts

Comply with `/qa-rules` and [verification-and-ops](../../../kit/rules/verification-and-ops.md).

| Rule | Detail |
|------|--------|
| Tests are contracts | New helpers get GTK-free unit tests; GTK wiring gets oracle `include_str!` tests in the same change set |
| Product edit gates | `cargo fmt --check`; kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit` |
| Do not invent gates | No `meson test` as Domain A/B. Python pylint/bandit only if `src/nautilus/` is touched (this program should not) |
| Same change set | Behavior + tests + L4 (`CLI-GUIDE.md`) + `CHANGELOG.md` Unreleased + directory catalogs if the leaf’s Function cell changes |
| Completion | Child must not claim complete if a declared gate was skipped or failed. Parent records SHA on the board |
| Manual | Live GTK hover/expand/paste from Nautilus is not Domain A/B; oracles + helpers must still pin policy |

### Required tests (minimum)

| Phase | Contract tests |
|-------|----------------|
| S1 | `path_done_dot` valign Center (not Start); `margin_top` 2 gone; End helper unchanged; CSS still `image.path-done-dot` |
| S2 | `parse_markdown` titled image keeps dest without title; `resolve_md_image` of that dest; oracle that paint uses jailed bytes and a sized paintable |
| S3 | `md_open_covers_as_preview(true)`; `apply_markdown_tools_preview` still sets covering Preview; oracle that tree-open while overlay does not call visible `set_md_view(Split)` as the displayed mode |
| S4 | Paste sensitive true for OS-or-internal; `paste_dest` root when selection empty even if cursor remains; Empty target still lists Paste |
| S5 | Hover-folder highlight policy; 1000 ms expand constant; drop dest unchanged jail; insertion-marker helper for y |

---

## 6. Master order of operations

```text
S0  Register annex + board
      → workboard primary files-ux-v1; Optional annex linked; S1 active
        │
        ▼
S1  Path done-dot on the path-text baseline (Item 1)
      → End + valign Center; oracle green; CLI-GUIDE/CHANGELOG
        │
        ▼
S2  Markdown Preview titled images (Issue 1)
      → ![alt](./file.jpg "title") paints; jail/deny unchanged
        │
        ▼
S3  Tools-open markdown displays Preview (Issue 2)
      → covering Preview on tree-open; Split stored; uncover restores Split
        │
        ▼
S4  Files OS Paste menu + empty dest root (Item 3)
      → Paste enabled for OS clipboard; deselect paste → worktree root
        │
        ▼
S5  Files drag hover, 1 s expand, placement marker (Item 2)
      → folder selected CSS; 1 s expand; insertion marker; COPY jail
        │
        ▼
Program complete  Archive annex; Recently completed; primary none
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Board + OOO | Workboard law: register before phase code | Annex linked; S1 `active` |
| **S1** | Path chrome | Independent; unblocks the last done-dot miss | Dot End + Center; tests; L4 |
| **S2** | Markdown images | Independent of Files tree; S3 must not fight a broken Preview | Titled dest paints; tests; L4 |
| **S3** | Covering Preview | Depends on S2 paint remaining visible in Viewer | Tools-open shows Preview only; tests; L4 |
| **S4** | Paste dest/menu | Shared dest helpers; S5 drop dest reuses them | OS Paste enabled; empty dest root; tests; L4 |
| **S5** | Drag affordances | Largest GTK interaction; needs S4 dest/highlight truth | Hover/expand/marker; tests; L4 |

Do not run S4 and S5 in parallel (`files_tree.rs`). Do not run S2 and S3 in parallel (`md_preview` / `editor.rs`). S1 may not overlap S2 on `CLI-GUIDE.md` / `CHANGELOG.md` — sequence L4 in each phase ship.

---

## 7. Active phase brief

Fill **only** the `active` phase (and the next `open` needed to start it) before spawn. Later briefs stay in §6 until activated.

### S0

| Field | Value |
|-------|--------|
| **Current state** | Board primary is `none`. No open annex. |
| **Issue** | Multi-phase work must not start only in chat. |
| **Fix** | Register `files-ux-v1`, write this annex, index `docs/plan/` and `docs/README.md`. |
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/files-ux-v1/`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product Rust, L4 behavior copy, `certification/`, `.git-mgr/` |
| **Exit** | Board primary `files-ux-v1`; Optional annex linked; S1 `active`; S0 `done` with SHA |

### S1

| Field | Value |
|-------|--------|
| **Current state** | `path_done_dot` overlay `halign` End, `valign` Start, `margin_top` 2 on `path_host` in `src/app/window/mod.rs`. Helper `path_done_dot_align_end()` in `src/tools/process.rs`. Oracle `path_done_dot_aligns_end_on_path_host`. |
| **Issue** | After the right-side move, the completion dot still sits **above** the repository path text. |
| **Fix** | `valign` Center; remove the top margin that parks it on the header cap. Keep End. Pin in process helper + oracle. |
| **Allow** | `src/app/window/mod.rs`, `src/app/window/picker_size.rs`, `src/app/window/README.md`, `src/tools/process.rs`, `src/tools/README.md`, `data/theme-selector.css` (only if needed), `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | `files_tree.rs`, markdown, Tools overlay geometry, `certification/`, `.git-mgr/`, board (parent updates SHA) |
| **Exit** | Dot is End + Center; tests; `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`; L4 Unreleased; catalogs if Function cells change. Child returns files + gates; does not edit the workboard. |

### S2

| Field | Value |
|-------|--------|
| **Current state** | `MdInline::Image { src, alt }` from pulldown `dest_url`. `resolve_md_image` + jailed capped bytes + `texture_from_media_bytes`. Tests cover `./a.png` without a title. Picture uses `ContentFit::ScaleDown` and hexpand with no height request. |
| **Issue** | `![Sample](./IMAGE_1.jpg "Sample diagram")` does not display in Preview. |
| **Fix** | Pin dest vs title in parse; resolve/jail the dest only; paint a non-zero-height paintable from jailed bytes. Remote/`file:`/`data:`/HTML `<img>` stay omitted. |
| **Allow** | `src/preview/markdown.rs`, `src/preview/markdown_tests.rs`, `src/preview/README.md`, `src/worktree/md_preview.rs`, `src/worktree/README.md`, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | Files tree, path overlay, Tools maximize, WebKit, `certification/`, `.git-mgr/`, workboard |
| **Exit** | Titled image paints; tests; declared Rust gates; L4 Fixed. Child does not edit the workboard. |

### S3

| Field | Value |
|-------|--------|
| **Current state** | `md_open_covers_as_preview` + `apply_markdown_tools_preview` store Split and `set_covering_split_view(Preview)`. Wired from `show_file` and `present_worktree_file`. User still sees Split while Tools (Ctrl+]) is open. |
| **Issue** | Clicking a markdown file with Tools open shows Split instead of Preview-only. |
| **Fix** | Display covering Preview on tree-open while `tools_overlay`; keep stored Split; uncover restores Split. Do not show Editor beside Viewer while Tools covers. |
| **Allow** | `src/worktree/editor.rs`, `src/worktree/md_split.rs`, `src/worktree/README.md`, `src/app/window/files_tree.rs` (cover call sites only), `src/preview/markdown_tests.rs` (oracles), `src/tools/pane_tests.rs` if WINDOW_ORACLE already names covering, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | DnD/paste, path overlay, WebKit, `certification/`, `.git-mgr/`, workboard |
| **Exit** | Tools-open markdown displays Preview; tests; declared Rust gates; L4. Child does not edit the workboard. |

### S4

| Field | Value |
|-------|--------|
| **Current state** | Paste is in the menu for Empty/File/Folder/Many. Enable uses in-app `changes.clipboard` only. `deselect_tree_editor` clears `tree_current`/`tree_picks` not `tree_cursor`. `current_tree_rel` falls back to cursor. `paste_dest(None)` is root. |
| **Issue** | Right-click Paste missing/dead for OS copy. After deselect, paste still lands in the last folder. |
| **Fix** | Enable Paste when internal **or** OS FileList/uri-list. Paste dest after empty selection is worktree root (do not use stale cursor). |
| **Allow** | `src/worktree/workdir.rs`, `src/worktree/workdir_tests.rs`, `src/worktree/README.md`, `src/app/window/files_tree.rs`, `src/app/window/files_changes.rs`, `src/app/window/README.md`, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | DnD hover timer (S5), markdown, path overlay, `certification/`, `.git-mgr/`, workboard |
| **Exit** | OS Paste enabled; empty dest root; tests; declared Rust gates; L4. Child does not edit the workboard. |

### S5

| Field | Value |
|-------|--------|
| **Current state** | List `DropTarget` COPY; whole-list `files-drop-target` CSS; dest from `tree_drop_dest(y)` only on drop. No per-folder selected hover, no 1 s expand, no insertion marker. |
| **Issue** | Drag over a folder does not highlight like selection, does not auto-expand, and drop placement is unclear. |
| **Fix** | Folder row uses `selected` CSS while the pointer is over it; 1000 ms hold expands; insertion marker shows `paste_dest` for that y. COPY jail unchanged. |
| **Allow** | `src/app/window/files_tree.rs`, `src/worktree/workdir.rs`, `src/worktree/workdir_tests.rs`, `src/app/window/README.md`, `src/worktree/README.md`, `data/theme-selector.css`, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | Path overlay, markdown parse, `certification/`, `.git-mgr/`, workboard, auto-open files |
| **Exit** | Hover/expand/marker; tests; declared Rust gates; L4. Child does not edit the workboard. |

---

## 8. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; directory index for the new annex |
| S1–S5 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; author checklist on touched markdown |

Python Nautilus gates: skip unless `src/nautilus/` is edited (deny list).

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S0 | None (execution docs only) |
| S1 | `CLI-GUIDE.md` HeaderBar / Files chrome; `CHANGELOG.md` Unreleased Changed; `src/app/window/README.md`; `src/tools/README.md` |
| S2 | `CLI-GUIDE.md` Files markdown Preview images; `CHANGELOG.md` Fixed; `src/preview/README.md`; `src/worktree/README.md` |
| S3 | `CLI-GUIDE.md` Tools + markdown covering; `CHANGELOG.md` Fixed; catalogs for editor/files_tree if needed |
| S4 | `CLI-GUIDE.md` Files paste; `CHANGELOG.md` Fixed; `src/app/window/README.md`; `src/worktree/README.md` |
| S5 | `CLI-GUIDE.md` Files drag; `CHANGELOG.md` Added/Changed; catalogs + CSS note |

Bump `CLI-GUIDE.md` frontmatter `version` / `last_updated` when that file changes. Catalog frontmatter versions when Function cells change.

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Overlay Center still looks high if the path button is taller than the label | Align to the label: Center on the overlay that sizes to the button; if still off, wrap label+dot in a horizontal box **inside** the button without changing button width |
| 1 s expand during drag rebuilds rows and drops the gesture | Keep DropTarget on the list; restore hover CSS after `apply_tree_rows`; cancel timer on leave |
| OS clipboard probe is async so Paste flashes disabled | Enable when internal is non-empty immediately; async enable if OS has files; do not hide the Paste row |
| Picture height 0 | Set paintable intrinsic size / request height from texture |
| Covering Split still paints both panes | `set_covering_split_view(Preview)` must hide Editor targeting; oracle the displayed child |
| Parallel children on `files_tree.rs` | Forbidden; S4 then S5 |

Rollback: revert the phase commit. Do not rewrite shared `main` history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | S4/S5 briefs; program archived (2026-09-21) |
| 1.0.0 | Open annex: path done-dot baseline, Files drag/paste, markdown images, Tools-open Preview (2026-09-21) |
