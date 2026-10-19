---
title: "duo-polish-v1 — order of operations"
description: Archived duo-polish order of operations. Not open work. The live board does not point here.
version: "1.0.1"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-10-19"
---

# Duo polish — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md). There is no root `PLAN.md`.  
**Status:** archived. Not open work.

Wide means the file area fits three document columns (`tools_wide_room` in `src/tools/pane.rs`). Narrow means it does not.

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Each file number is the Versions circle, vertically centered on the name, and is not a button |
| G2 | Viewer and Editor are one cluster on the right of that half. Growth moves toward the name so the set stays inside the pane |
| G3 | A Worklist pick replaces that pane with no open spring. The other pane keeps Viewer or Editor. A new Markdown file starts in Preview |
| G4 | Opening or closing Tools does not put a Markdown Editor back into Preview, including the left file when the right file is parked |
| G5 | Wide: both files stay beside Tools. Narrow: the left file holds and the right file slides under it, then back out, on the same progress Markdown Split uses |
| G6 | A large file is not laid out on every frame of that motion. One layout runs when the motion stops |
| G7 | While file 2 is hidden, its name and number stay full color. The selected row's background dims |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| A second Worklist button or the hamburger | Already removed. Pin and Copy path stay on the open list |
| Both lists open at once | One list at a time stays |
| Retuning the three-column width or the narrow collapse rule | Already in the tree. This program uses that rule |
| `review-close` soak and commit | Deferred until asked |

### Invariants (hard)

```text
One active phase. Fail-first for each behaviour change (kit/rules/testing.md).
L4 and CHANGELOG land in the same change set as the behaviour they describe.
Inside connect_* closures, bind a RefCell guard to a local before any call.
```

---

## 2. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Versions is `button.flat.circular.file-versions`, about 34px | The number copies that circle in CSS. It stays a `gtk::Label` |
| `.compare-duo-half` is `halign: Start` and the name button expands | The mode cluster does not reach the right edge until the half fills its column |
| `.md-mode` grows the unchecked button on hover. The single-file cluster grows toward the path | The duo cluster is at the right of its half, so the same growth must run left. Preview selected means the rest position sits left of the pane edge |
| `show_compare_files` plays `play_compare_open_slide` when the pair is not the same pair, and sets both modes to Preview | A Worklist replace is a new pair today, so it springs and resets Editor. `duo-keep` splits "new pair" from "replace one side" |
| `on_tools_overlay` returns immediately while a compare is showing. Parking the right file opens the left file as a single page and can call `apply_markdown_tools_preview` | The Editor loss on Tools is that single-file path, not the compare buttons. Keep the pane mode that was showing |
| `set_tools_progress` drives `md_split_layout`, not `compare_layout`. The compare spring is a separate progress | Narrow Tools must drive the compare split with that same progress. Wide leaves compare progress at 0. Do not also translate the whole pair |
| `WrapWidthHold` already pins source width during Tools, compare, and resize | `duo-hold` starts only after `duo-tuck` is one motion. The remaining cost is the moving pane still being measured |
| `.compare-parked` sets opacity 0.45 on the name and the badge | `duo-dim` removes that and dims the selected row background |

**Surfaces this program may touch:**

| Surface | Paths |
|---------|--------|
| Duo header | `src/worktree/editor.rs`, `data/theme-selector.css` |
| Worklist replace | `src/worktree/editor.rs`, `src/app/window/files_tree.rs` |
| Tools slide | `src/worktree/editor.rs`, `src/worktree/md_split.rs`, `src/app/window/tools_host.rs` |
| Files row | `data/theme-selector.css`, `src/app/window/files_tree.rs` |
| Shipped copy | `CLI-GUIDE.md`, `CHANGELOG.md` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **duo-mark** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `data/theme-selector.css`, `CLI-GUIDE.md`, `CHANGELOG.md` | Compare spring, Tools progress, Files dim CSS, stream order |
| **duo-keep** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `src/app/window/files_tree.rs`, `CHANGELOG.md` | Header chrome, Tools tuck geometry, Files dim CSS |
| **duo-tuck** | `src/worktree/editor.rs`, `src/worktree/md_split.rs`, `src/worktree/editor_tests.rs`, `src/app/window/tools_host.rs`, `CLI-GUIDE.md`, `CHANGELOG.md` | Header chrome, Worklist pick path, wrap-hold internals except to call the existing hold |
| **duo-hold** | `src/worktree/editor.rs`, `src/tools/slide.rs`, `src/worktree/editor_tests.rs`, `CHANGELOG.md` if the wait is visible | Header chrome, tuck geometry, Files dim |
| **duo-dim** | `data/theme-selector.css`, `src/app/window/files_tree.rs`, `CLI-GUIDE.md`, `CHANGELOG.md` | Header, motion, mode |

---

## 3. Master order of operations

```text
duo-mark   Number matches the Versions circle and is centered. Mode cluster sits on the right and grows left.
   → The number is not a button. Preview selected does not clip the cluster on the pane edge.
        │
        ▼
duo-keep   Worklist replace skips the open spring. The other pane keeps its mode. Tools does not reset Editor.
   → A new Markdown file still starts in Preview.
        │
        ▼
duo-tuck   Wide: both files stay. Narrow: left holds, right slides under it on the Markdown Split progress, then back out.
   → No second translate of the whole pair.
        │
        ▼
duo-hold   While that one motion runs, the moving pane keeps its last text width. One layout at rest.
   → A large file does not lay out on every frame.
        │
        ▼
duo-dim    File 2's name and number stay full color. The selected row background dims.
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **duo-mark** | Header | Paint does not depend on motion. Later phases allocate this header | Number matches Versions. Cluster grows toward the name |
| **duo-keep** | Mode | The tuck and the hold must not be judged while Tools is also flipping Editor | Worklist pick does not spring. Tools leaves Editor |
| **duo-tuck** | Motion | One progress, matching Markdown Split, before optimizing it | Wide stays. Narrow tucks the right file only |
| **duo-hold** | Cost | Optimizing two motions would hide which frame still measures the buffer | One layout when that tuck stops |
| **duo-dim** | Files row | Independent paint. Last so it is not restyled under a motion change | Selection dims. Text does not |

### Active phase brief

#### duo-mark

| Field | Value |
|-------|--------|
| **Current state** | `.compare-pick-badge` is 16px and 11px type. `.compare-duo-half` is start-aligned, so Viewer and Editor sit next to the name. `.md-mode` grows the unchecked button in place |
| **Issue** | The number is smaller than the name and is not centered on it. The mode cluster is not on the right edge. When Preview is selected, growth toward the edge clips |
| **Fix** | Paint the number as the Versions circle (about 34px, same radius, vertically centered on the heading). It stays a label. Make the half fill its column and pack the mode cluster at the end. Growth moves toward the name. With Preview checked, the rest position is inset so the Editor end stays inside the half |
| **Allow** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `data/theme-selector.css`, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | Compare spring, Tools progress, Files dim CSS, stream order |
| **Exit** | The number matches Versions and is centered. Viewer and Editor grow toward the name and stay inside the pane |

#### duo-keep

Active on the board. `duo-mark` is in the tree. Do not restyle the number or the mode cluster.

| Field | Value |
|-------|--------|
| **Current state** | `show_compare_files` calls `play_compare_open_slide` and sets both modes to Preview when `same_pair` is false. Parking the right file opens the left file through the single-file Tools path |
| **Issue** | Every Worklist replace springs. Tools can show Preview for a pane that was in Editor |
| **Fix** | A one-side replace skips the spring and keeps the untouched pane's mode. The new Markdown file starts in Preview. Tools open and close keep Editor, including the parked left file |
| **Allow** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `src/app/window/files_tree.rs`, `CHANGELOG.md` |
| **Deny** | Header chrome, tuck geometry |
| **Exit** | A Worklist pick does not spring. Tools does not reset Editor to Preview |

---

## 4. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| duo-mark | Fail-first test alone, then `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit` |
| duo-keep | Same |
| duo-tuck | Same |
| duo-hold | Same |
| duo-dim | Same, plus the author checklist on `CLI-GUIDE.md` when that phase edits it |

`meson test` is not a declared gate.

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| duo-mark | `CLI-GUIDE.md`, `CHANGELOG.md` |
| duo-keep | `CHANGELOG.md` |
| duo-tuck | `CLI-GUIDE.md`, `CHANGELOG.md` |
| duo-hold | `CHANGELOG.md` only if a person can tell the motion waited |
| duo-dim | `CLI-GUIDE.md`, `CHANGELOG.md` |

The board row is updated in the same change set as each phase ship. Commit stays `—` until that commit exists. Do not invent a SHA.

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| The number circle changes the Files-list badge too | Scope the circle to `.compare-duo-half .compare-pick-badge`. The list badge stays 16px |
| Right-aligned growth still clips on a short half | Inset is part of the exit. Revert the pack if the checked button leaves the half |
| Narrow tuck and the column inset both move the right file | `duo-tuck` uses one progress. Drop the second translate in that same phase |
| `duo-hold` freezes a pane that the tuck no longer moves | Do not start `duo-hold` until `duo-tuck` is `done` |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Archived. The order is not open work (2026-10-19) |
| 1.0.0 | Order: mark, keep, tuck, hold, dim. Wide stays side by side (2026-10-18) |
