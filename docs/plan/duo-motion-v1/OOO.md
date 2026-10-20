---
title: "duo-motion-v1 — order of operations"
description: Owns the duo-motion order, the file map, and the duo-load brief. Open while duo-motion-v1 is the workboard program.
version: "1.0.1"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/rules/code-density.md
last_updated: "2026-10-19"
---

# Duo motion — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Density law:** [kit/rules/code-density.md](../../../kit/rules/code-density.md)  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)

---

## 1. Goals and non-goals

### Goals

| ID | Goal |
|----|------|
| G1 | Selecting two files paints the compare spring before either file is fully highlighted or turned into a Markdown widget tree. |
| G2 | Opening Tools with two files has one width owner for the whole spring. |
| G3 | On a narrow file area, file 1 keeps its width and file 2 tucks under it. The shared duo header stays through that motion. |
| G4 | On a wide file area, Tools and each file ease to one third on one clock. The sidebar width does not change between progress 0 and 1. |
| G5 | After that behavior is in the tree, move the task island off `tools_host.rs`, then move the two-file compare job off `editor.rs` if `EditorPane` can release it. |

### Non-goals

| Item | Why |
|------|-----|
| Split a file because it is over 800 or 1,500 lines | [code-density.md](../../../kit/rules/code-density.md): one job may stay over the soft budget. `density.py` exits 0. |
| Split `files_tree.rs`, `preview_host.rs`, `editor_tests.rs`, `markdown_tests.rs`, `pane_tests.rs` | Each is one job, or a test file. Length is listed, not a cut. |
| Split the Tools session switcher (`ensure_tools_busy_poll` through `sync_tools_tabs_on_repo_change`) | A third cluster in `tools_host.rs`. Not this program. |
| Reuse the already-open editor buffer for the left file | Higher risk (dirty text, stream phase, scroll). Revisit only if G1 is still short after `duo-load`. |
| Change `holds_preview_static` | That hold is single-file Markdown Split. Two files do not use it. |
| CSS width rules in `data/theme-selector.css` | GTK 4.18 rejects `max-width`. Column width stays in the layout managers. |
| Display soak, commit, or L4 edits during registration | Ship those with the phase that changes behavior. |

### Invariants

```text
CompareOpenPlan stays FirstSlice, Spring, FullBuffer, Markdown.
Tools rest stops stay 0, 1, and 2. TOOLS_FRACTION stays 0.5.
Wide room stays content_px >= 3 * clamp_px, leave band TOOLS_WIDE_LEAVE_PX.
A wide pair at rest is content/3 for Tools and for each file.
Narrow Tools does not leave a quarter-width file.
Overlay close still translates. Do not shrink max_sidebar_width on each close frame.
Word wrap still waits until Tools, the compare spring, and resize have all stopped.
Fail-first: a behavior phase proves the bug, then the fix. Policy, not a Domain A/B gate.
```

---

## 2. What the tree does today

### Two-file load

`show_tree_compare_files` → `open_tree_compare` (`src/app/window/files_tree.rs`) reads both files with `load_file_head`, then `EditorPane::show_compare_files` (`src/worktree/editor.rs`). A new pair forces Preview on both panes.

`CompareOpenPlan` defers the tail and Markdown until after the spring. A file at or under `FIRST_CHUNK_BYTES` (64 KiB) has no tail, so the slice is the whole file. `load_file` still reads the entire file, including the one already open. Highlight is turned on up to `EDITOR_HIGHLIGHT_MAX` (256 KiB) before `set_text`. `compare_open_paints_editor` skips that paint only for Markdown. Two source files therefore get two highlighted `set_text` calls on the click.

`finish_deferred_compare_load` then writes both buffers and calls `apply_compare_side` twice in one callback. A Viewer copies the buffer with `buf.text(...)` and runs `fill_markdown_preview` on the UI thread. The single-file preview was dropped in `show_compare_files` and is rebuilt from scratch. `settle_width_motion(Compare, true)` runs inside `play_compare_open_slide`, after that first insert. If `compare_split` is not mapped, the spring is skipped and the full load runs in the same call.

### Tools open

`apply_tools_pane_mode` starts `play_preview_slide`, then calls `sync_tools_pane_width` while progress is still 0. Progress 0 is a rest stop (`tools_slide_at_rest`), so `sync_tools_wide_room` runs and `sync_compare_collapse` calls `park_open_compare`. That calls `park_compare_pair` → `open_worktree_file` on the left path. The duo is replaced by the single-file page before the spring draws. File 1 becomes the full column, then the inset shrinks it. `sync_duo_header` drops the shared halves and the single-file path and toolbar come back. That is the second toolbar.

The slide hook in `src/app/window/mod.rs` sets `editor_slide` from the raw progress, then `set_tools_progress`. `duo_tools_motion` would pin that slide at 0 on a narrow duo (`host_follows` false) and tuck with compare progress. The park has already cleared `compare_showing()`, so the pin never runs.

On a wide room the thirds math is `tools_deployed_width` = `content/3`. File 1 is supposed to move from about half the file area to about one third. It should move once, with the inset. Today the overlay sidebar also reveals on Adwaita’s clock, `set_pair_thirds` can flip at the starting rest tick, and the right toolbar is placed from `split.width()` on every frame.

`WidthMotionSet` only freezes wrap. `holds_preview_static` is not this path.

### Line budgets

Product soft 800, hard 1,500. Tests soft 1,500, hard 2,500. Inline `#[cfg(test)]` counts as test lines. Report from `src/build/density.py` (exit 0):

| File | Product or test lines | Over hard | This program |
|------|----------------------:|-----------|----------------|
| `src/worktree/editor.rs` | 9,157 product | yes | Change the compare open and duo motion in place. Extract only in `compare-home`. |
| `src/app/window/files_tree.rs` | 8,379 product | yes | Change park and the compare open call. Do not split. |
| `src/app/window/preview_host.rs` | 2,711 product | yes | Change the slide clock only if `duo-clock` must. Do not split. |
| `src/app/window/tools_host.rs` | 2,357 product | yes | Change the rest tick and width sync. Island moves in `host-island`. |
| `src/worktree/editor_tests.rs` | 6,484 test | yes | Update oracles. Do not split. |
| `src/preview/markdown_tests.rs` | 3,011 test | yes | Keep `holds_preview_static` and `fill_markdown_preview` phrases. Do not split. |
| `src/tools/pane.rs` | 1,012 product | no (over soft) | Parse. Change a predicate only in `duo-rest` if the rest tick cannot be fixed at the call site. |
| `src/worktree/policy.rs` | 1,203 product | no (over soft) | Leave. One GTK-free policy module. |
| `src/worktree/md_preview.rs` | 1,464 product | no (over soft) | Leave the parser. `duo-load` may pass the held string in. |
| `src/tools/pane_tests.rs` | 2,474 test | no (over soft) | Update the collapse oracle in `duo-tuck`. Do not split. |
| `src/tools/slide.rs` | 427 product | no | Parse. The inset formula stays unless `duo-clock` finds a second writer inside `allocate`. |
| `src/worktree/md_split.rs`, scroll helpers | under 800 | no | Leave. |
| `data/theme-selector.css` | 2,189, outside the Rust budget | — | Leave. |

`editor.rs` states one job: the repository single-pane file, not Before/After and not hunk paint. Two-file compare is a second job woven through `EditorPane`. `tools_host.rs` states “tools host helpers” and then carries pane width, terminals, the task island (`sync_island_count` through `play_task_complete_sound`), and the session switcher. The island is the cut this program makes. The session switcher stays.

---

## 3. Order

```text
duo-load
   click paints the spring before full highlight and Markdown
        │
        ▼
duo-rest
   animated open does not take the progress-0 rest path
        │
        ▼
duo-tuck
   narrow: file 1 holds, file 2 tucks, duo header stays
        │
        ▼
duo-clock
   wide: one inset, flat sidebar width from 0 to 1, one toolbar
        │
        ▼
host-island
   island notice and card leave tools_host.rs
        │
        ▼
compare-home
   compare open, duo header, and duo motion leave editor.rs
   or the phase is cancelled
```

Load is first because it does not change column geometry, and the later phases need the duo to stay on screen. Rest is next because tuck cannot run if `park_open_compare` has already called `open_worktree_file`. Tuck is next so the narrow hold is locked before the wide thirds animation. The island moves after the motion edits, so those functions are not relocated and then rewritten. Compare moves last, and only if the single-file pane can stay in `editor.rs`.

Each behavior phase is fail-first: the new test fails on the current tree, then the fix makes it pass. Gates for every phase that edits Rust: `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`. Same change set updates `CLI-GUIDE.md` and `CHANGELOG.md` when the phase changes what the window does. Catalog rows in `src/worktree/README.md` and `src/app/window/README.md` update with the phase that moves or renames a job.

---

## 4. File map

| Path | Action | Phase | What changes |
|------|--------|-------|----------------|
| `src/worktree/editor.rs` `paint_compare_open_text`, `arm_compare_open_defer`, `compare_open_paints_editor`, `finish_deferred_compare_load`, `apply_compare_side`, `play_compare_open_slide` | change | `duo-load` | Viewer panes do not `set_text` a highlighted buffer. Markdown is filled from the held string. Wrap freezes before the first insert. Unmapped compare still finishes in the same call. |
| `src/worktree/stream_load.rs` compare chunk hold | change only if the defer drops a chunk | `duo-load` | Keep `compare_open_pending` as the hold. No second loader. |
| `src/worktree/md_preview.rs` `fill_markdown_preview` | parse; call-site change only | `duo-load` | Do not rename `parse_markdown` or move `show_source_page` above the fill. |
| `src/app/window/files_tree.rs` `open_tree_compare` | parse | `duo-load` | Both `load_file_head` calls stay. Buffer reuse is out. |
| `src/app/window/tools_host.rs` `apply_tools_pane_mode`, `sync_tools_pane_width`, `sync_tools_wide_room`, `sync_compare_collapse` | change | `duo-rest` | Rest side effects run when the spring finishes, not while progress is still 0 at the start. |
| `src/tools/pane.rs` `tools_slide_at_rest` | parse | `duo-rest` | Keep 0, 1, and 2 as rests. Prefer a caller flag over a new progress value. |
| `src/app/window/files_tree.rs` `park_open_compare`, `park_compare_pair` | change | `duo-tuck` | Narrow open no longer replaces the duo with `open_worktree_file`. The right row may still take `compare-parked`. |
| `src/app/window/mod.rs` slide hook | change | `duo-tuck` | `editor_slide` follows `duo_tools_motion`, not the raw progress, when a duo is showing. |
| `src/worktree/editor.rs` `duo_tools_motion`, `apply_duo_tools_motion`, `set_tools_progress` | change | `duo-tuck` | Narrow: compare progress tracks Tools, host slide stays 0. |
| `src/app/window/preview_host.rs` `play_preview_slide`, `set_editor_pair_thirds` | change | `duo-clock` | One spring. `pair_thirds` is not applied on the starting rest frame. |
| `src/tools/slide.rs` `PreviewSlideLayout::allocate` | parse | `duo-clock` | Inset uses the deployed width already chosen. No second formula. |
| `src/worktree/editor.rs` duo header `get_child_position`, `compare_duo_right_x`, `sync_duo_header` | change | `duo-clock` | The right half and its mode cluster follow the same progress as the columns. |
| `src/app/window/tools_host.rs` `sync_island_count` through `play_task_complete_sound` | split | `host-island` | New module `src/app/window/island.rs`. One job: task-complete island notice and card. |
| `src/worktree/editor.rs` compare open, duo header, `duo_tools_motion`, `CompareOpenPlan`, `WidthMotionSet` | split or cancel | `compare-home` | New module `src/worktree/compare.rs` only if those pieces can leave `EditorPane`. `show_file` and `holds_preview_static` stay. |

Leave untouched unless a phase above names them: `policy.rs`, `md_split.rs`, `editor_scroll.rs`, `preview_scroll.rs`, `scroll_sync.rs`, `data/theme-selector.css`, and the Tools session-switcher functions.

---

## 5. Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| `duo-load` | `editor.rs` compare-open functions, `stream_load.rs` compare hold, `md_preview.rs` only as a callee, `editor_tests.rs`, `markdown_tests.rs` if an oracle string must stay | Tools width, park, `pane.rs`, file splits, buffer reuse, renaming `fill_markdown_preview` |
| `duo-rest` | `tools_host.rs` width sync and `apply_tools_pane_mode`, `pane.rs` only if the caller cannot tell “opening” from “at rest”, tests that assert the rest tick | Tuck geometry, header placement, island move, `editor.rs` compare load |
| `duo-tuck` | `files_tree.rs` park, `mod.rs` slide hook, `editor.rs` `duo_tools_motion` and `set_tools_progress`, `pane_tests.rs`, `editor_tests.rs` | Wide thirds math, sidebar `max_sidebar_width` animation, `holds_preview_static` |
| `duo-clock` | `preview_host.rs` slide, `slide.rs` allocate, `tools_host.rs` deployed width, duo header placement in `editor.rs`, matching tests | Narrow tuck, island move, a second slide clock |
| `host-island` | island functions and their tests, new `src/app/window/island.rs`, window README row | Pane width, terminal tabs, session switcher, compare |
| `compare-home` | compare functions named in the map, new `src/worktree/compare.rs`, oracles that `include` the old path, worktree README row | Single-file `show_file`, a split that exists only to drop the line count, `files_tree.rs` as a new home |

---

## 6. Active brief — `duo-load`

**Current state.** `show_compare_files` highlights and `set_text`s every non-Markdown side before `play_compare_open_slide`. Markdown sides keep the full string in `CompareOpenDefer` and fill the preview after the spring, both panes in one callback, by reading the buffer back. Wrap is frozen only after the first insert.

**Issue.** The spring has nothing left to defer for a normal source file, and a Markdown pair still pays for a highlighted buffer plus a second copy of the text.

**Fix.** Keep `CompareOpenPlan` as it is. In `arm_compare_open_defer`, leave the editor buffer empty unless that pane is actually Editor. Pass the held `rest` string into `fill_markdown_preview` from `apply_compare_side` after the spring, without `buf.text(...)`. Call `set_highlight_syntax` when the user switches that pane to Editor. Call `settle_width_motion(WidthMotion::Compare, true)` before `paint_compare_open_text`. The unmapped path still calls `finish_deferred_compare_load` synchronously. Do not add a second loader.

**Allow.** The `duo-load` row above.

**Deny.** The `duo-load` row above. Also do not split `editor.rs` in this phase.

**Exit.** A test selects two files and shows the spring target is armed before either buffer holds the full highlighted text and before either Markdown box is filled. The existing unmapped test may still see both buffers filled when `show_compare_files` returns, because that path finishes inline. `play_compare_open_slide` still contains `overlay_spring` and `TOOLS_SLIDE_FULL`. `fill_markdown_preview` still starts with `parse_markdown`.

**Tests that lock today’s phrases.** `duo_load_spring_starts_before_full_buffer_and_markdown`, `duo_reflow_wrap_holds_while_motion_runs_once_at_settle`, `compare_files_opens_two_files_side_by_side_without_scroll_sync` in `editor_tests.rs`. `markdown_tests.rs` scans `rebuild_markdown_preview` and the start of `fill_markdown_preview`. Update the compare-open oracle. Do not retarget the single-file preview oracle.

---

## 7. Later phases (brief when active)

### `duo-rest`

Progress 0 at the start of `play_preview_slide` must not call `sync_tools_wide_room` or `sync_compare_collapse`. Those run from the spring `done` handler, and from a real rest (already open, resize, auto-open). Mid-spring width ticks may keep the deployed width from before the open. They must not park the duo.

### `duo-tuck`

With the duo still showing, narrow `duo_tools_motion` is the only writer: compare progress follows Tools, `editor_slide` stays 0. File 1 keeps the width it had. File 2 and its mode cluster slide under it on that same progress. `park_open_compare` no longer calls `open_worktree_file` during this open. Closing Tools sets compare progress back to 0 and shows file 2 again. Tests that require an immediate single-file replace are updated in this phase. `holds_preview_static` stays the single-file Split hold.

### `duo-clock`

Wide motion is the inset only. Compare progress stays 0. `tools_overlay_lock_width` already returns the deployed width for progress at or under 1; the open must not also animate `max_sidebar_width` or Adwaita’s reveal as a second move of file 2. `set_editor_pair_thirds(true)` is applied with the settled thirds, and the spring eases the inset from the old column to that width. File 1 is allowed to change from half to about one third. It changes once. The duo header places file 2 from that same width.

### `host-island`

Move `sync_island_count` through `play_task_complete_sound` into `src/app/window/island.rs`. The module’s first `//!` line states the island job. `tools_host.rs` keeps pane mode, width, terminals, and the session switcher. Call sites stay on the window. This phase does not change Tools motion. `tools_host.rs` may still be over the hard budget when it ends.

### `compare-home` — cancelled

The compare page is fields on `EditorPane`: the two buffers, the split, the duo header cells, and `show_compare_files`. Those are built in the same `new()` as the single-file header. `WidthMotionSet` is one set for Tools, the compare spring, and window resize, and the Tools and resize arms are the single-file wrap hold. Moving that set, or the compare fields, either takes `show_file` with it or leaves a second copy. The free helpers (`duo_tools_motion`, `CompareOpenPlan`, the duo geometry) could move alone. That would be a split to drop the line count. `editor.rs` stays one file. `editor_tests.rs` stays with it. No `src/worktree/compare.rs`.

---

## 8. Risks

| Risk | Mitigation |
|------|------------|
| Unmapped compare tests expect both buffers filled when `show_compare_files` returns | Keep that path synchronous. The new test covers the mapped spring. |
| `markdown_tests.rs` source oracles miss a later rule when the needle is shared | Match the unique phrase. Do not move `parse_markdown` or `show_source_page`. |
| Narrow park tests and `tools_compare_collapses_unless_the_room_is_wide` encode today’s replace | Update them in `duo-tuck` with the tuck contract. Do not weaken them in `duo-rest`. |
| Changing `max_sidebar_width` during the spring reflows VTE | `duo-clock` keeps the lock flat from 0 to 1. Close stays translate. |
| `compare-home` breaks `include` oracles | Update the path in the same phase, or cancel. |
| Two phases edit `editor.rs` and `tools_host.rs` | One `active` phase. The allow table is the fence. |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | `compare-home` cancelled. Compare stays on `EditorPane` (2026-10-19) |
| 1.0.0 | Order, file map, and `duo-load` brief (2026-10-19) |
