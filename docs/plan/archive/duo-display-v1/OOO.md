---
title: "duo-display-v1 — order of operations"
description: Archived duo-display order of operations. Not open work. The live board does not point here.
version: "1.0.2"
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

# Duo display — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md). There is no root `PLAN.md`.  
**Status:** archived. Not open work.

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Two open files relayout once, when Tools motion, the compare spring, or a window resize has stopped |
| G2 | The open spring starts from the first slice. The rest of a large file, and that pane's Markdown tree, arrive after the spring |
| G3 | One header. File 1's controls sit on the left half. File 2's controls sit at the right half. Each half has that file's name, Worklist, pin, and Viewer/Editor when the file is Markdown |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| A second highlight cap | Only if `duo-reflow` and `duo-load` still hitch. That follow-up is not a phase |
| Undo, Versions, Back/Forward, or Index on a pair | Compare buffers keep undo off. Those controls stay on a single file |
| Width thirds, the narrow-Tools collapse, or the dimmed Files row | Already in the working tree. This program does not retune them |
| `review-close` soak and commit | Deferred on the board until this program is done, or until asked |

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
| `freeze_wrap_for_slide` sets the freeze flag off and calls `apply_wrap` on the main view and both compare views | The reflow phase turns that into a real hold, then one wrap at rest |
| Tools open, the compare-open spring, and a window resize each change the host width on every frame | All three motions share one settle. A resize is not the Tools spring |
| `show_compare_files` writes both buffers, then `apply_compare_side` can build both Markdown trees, then the spring plays | The load phase splits that sequence. The spring is between the first slice and the rest |
| Markdown Split anchors Undo and Redo at `md_split_editor_x` inside the one header | The header phase reuses that anchor. It does not add a row |
| Each compare column has a `compare-pane-bar` (badge, name, load, Viewer/Editor, pin menu) and `show_compare_files` clears the shared path | That bar is removed only in the header phase, after motion is cheap |
| One pin list. Ctrl+B follows the focused pane | Two Worklist buttons, one list |

**Surfaces this program may touch:**

| Surface | Paths |
|---------|--------|
| Compare editor and wrap | `src/worktree/editor.rs`, `src/worktree/stream_load.rs`, `src/worktree/editor_tests.rs` |
| Tools and resize settle | `src/tools/slide.rs`, `src/app/window/tools_host.rs`, `src/app/window/preview_host.rs` |
| Header chrome | `src/worktree/editor.rs`, `data/theme-selector.css` |
| Shipped copy | `CLI-GUIDE.md`, `CHANGELOG.md`, `src/worktree/README.md` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **duo-reflow** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `src/tools/slide.rs`, `src/app/window/tools_host.rs`, `src/app/window/preview_host.rs`, `CHANGELOG.md` if the wait is visible | Compare bars, header layout, stream order, width thirds, Files dimming |
| **duo-load** | `src/worktree/editor.rs`, `src/worktree/stream_load.rs`, `src/worktree/editor_tests.rs`, `CHANGELOG.md` if the wait is visible | Header layout, compare bars, wrap-freeze logic except to keep the spring inside the hold |
| **duo-header** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `data/theme-selector.css`, `CLI-GUIDE.md`, `CHANGELOG.md`, `src/worktree/README.md` | Stream order, wrap freeze, Tools width |

---

## 3. Master order of operations

```text
duo-reflow   Hold wrap while the host width is moving. Wrap both files once at rest.
   → A test fails while wrap is applied on a spring frame, then passes when only the settle wraps.
        │
        ▼
duo-load     Open from the first 64 KiB. Play the spring. Then append the rest and build Markdown for the mode that pane is showing.
   → The spring starts before the full buffer and before either Markdown tree.
        │
        ▼
duo-header   Put file 1 on the left half of the existing header and file 2 at the right-half origin. Remove compare-pane-bar.
   → Each half has that file's name, Worklist, pin, and Viewer/Editor. The header does not grow a second row.
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **duo-reflow** | Motion | The header and the load both allocate during the same spring. Make that spring cheap first | Wrap runs at rest only |
| **duo-load** | Open | The full buffer and the Markdown tree are what the spring would otherwise carry | Spring starts on the first slice |
| **duo-header** | Chrome | A new split header reallocates on the same frames. Land it after the hold exists | One header, no per-file bar |

### Active phase brief

#### duo-reflow

| Field | Value |
|-------|--------|
| **Current state** | `freeze_wrap_for_slide` clears `slide_wrap_frozen` and calls `apply_wrap` on the main editor and both compare views. Tools motion, the compare spring, and window resize all change width while wrap is on |
| **Issue** | Each width frame lays out both buffers. Two large files make the Tools collapse and the window resize hitch |
| **Fix** | While any of those three motions is in progress, keep the last wrap width and do not relayout. When the last motion stops, wrap each visible compare view once. A window resize settles on its own; it is not the Tools spring |
| **Allow** | `src/worktree/editor.rs`, `src/worktree/editor_tests.rs`, `src/tools/slide.rs`, `src/app/window/tools_host.rs`, `src/app/window/preview_host.rs`, `CHANGELOG.md` if the wait is visible |
| **Deny** | Compare bars, header layout, stream order, width thirds, Files dimming |
| **Exit** | One test, run alone, fails while wrap is applied on a spring frame and passes when only the settle wraps |

#### duo-load

Shipped in the working tree with `duo-reflow`. `WidthMotionSet` and `settle_width_motion` hold wrap until the spring ends.

| Field | Value |
|-------|--------|
| **Current state** | `show_compare_files` writes both buffers, `apply_compare_side` can build both Markdown trees, then `play_compare_open_slide` runs |
| **Issue** | The spring starts after the expensive work, and later stream inserts can land inside it |
| **Fix** | Paint the first 64 KiB, start the spring, and append the remainder and the visible pane's Markdown only after the spring finishes |
| **Allow** | `src/worktree/editor.rs`, `src/worktree/stream_load.rs`, `src/worktree/editor_tests.rs` |
| **Deny** | Header layout, compare bars |
| **Exit** | The spring starts before the full buffer and before either Markdown tree |

---

## 4. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| duo-reflow | Fail-first test alone, then `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit` |
| duo-load | Same |
| duo-header | Same, plus the author checklist on `CLI-GUIDE.md` and `src/worktree/README.md` |

`python3 src/build/density.py` is a report. It does not fail the build. `meson test` is not a declared gate.

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| duo-reflow | `CHANGELOG.md` only if a person can tell the motion waited |
| duo-load | `CHANGELOG.md` only if a person can tell the file finished after the spring |
| duo-header | `CLI-GUIDE.md`, `CHANGELOG.md`, `src/worktree/README.md` |

The board row is updated in the same change set as each phase ship. Commit stays `—` until that commit exists. Do not invent a SHA.

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Holding wrap leaves lines stale until rest | One wrap on the settle path is the exit test. Revert the hold if the settle never runs |
| A resize settle fights the Tools spring | One shared "motion in progress" flag. The last motion to stop runs the single wrap |
| The header phase allocates during the spring | It stays third. The hold from `duo-reflow` is already in place |
| Two highlighters still hitch after both phases | Not a phase. Raise it on the board only with a trace |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Archived. The order is not open work (2026-10-19) |
| 1.0.1 | `duo-load` is the active brief. `duo-reflow` stays in the tree (2026-10-18) |
| 1.0.0 | Order: reflow, then load, then one split header (2026-10-18) |
