---
title: "Repository search performance"
description: Source-level assessment of Repository search performance and opportunities to optimize it without changing features.
version: "1.0.0"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./repository-search-enhancement.md
  - ../../src/host/linux/common/ui/files_tree.rs
  - ../../src/host/linux/common/ui/repo_columns.rs
  - ../../src/worktree/workdir.rs
last_updated: "2026-12-12"
---

# Repository search performance

## My assessment

I've reviewed the current implementation, including the uncommitted changes, the custom split layout, result virtualization, preview rendering, and search filtering.

**I would keep the current UX and optimize the work happening behind it.** The adaptive split is a good design for compact displays. I don't think replacing it with a standard GTK split view is necessary.

There are several opportunities to improve responsiveness without removing features.

This is a source-level performance review, not a measured runtime profile. The priorities below reflect the likely cost of the implementation.

## 1. How Repository search currently works

The implementation has several good optimizations already:

- **Adaptive layout:** Below 78rem, the active side occupies two-thirds of the available width. Above it, both sides share equally.
- **Animation:** A 220ms transition freezes the inner content widths and moves clipping containers instead of continuously reflowing the content.
- **Virtualization:** The results list renders a window of rows rather than the entire repository.
- **Asynchronous reads:** Preview file reads happen outside the GTK main thread.
- **Stale-result protection:** Generation counters prevent outdated previews from replacing newer selections.
- **Long-line protection:** Source previews use a 512-character horizontal rendering window.

These are worth preserving. The problem is that several expensive operations still compete with those optimizations on the GTK main thread.

## 2. Performance opportunities

| Priority | Area | Likely impact | Effort |
|---|---|---|---|
| P0 | Preview preparation and rendering | Very high | Medium |
| P0 | Split transition and column visibility | High | Medium |
| P1 | Result row recycling | High | Medium |
| P1 | Search filtering and sorting | High on large repositories | Medium |
| P1 | Preview worker management | Medium–high | Medium |
| P2 | Pointer tracking and timers | Medium | Low |
| P2 | Layout allocation overhead | Medium | Low |
| P2 | Source file decomposition | Maintainability | Medium |

### A. Preview rendering — my first optimization

**Location:** `files_tree.rs:6744–7082`

Although file reading happens on a background thread, substantial preparation still happens on the UI thread:

- Binary detection.
- UTF-8 validation.
- Text duplication.
- Longest-line calculation.
- Character counting.
- Construction of the initial preview window.
- GTK text buffer population.

There is also a particularly expensive operation in `show_repo_search_text_window()`:

```rust
let raw = state.borrow().raw.clone();
```

Every time the horizontal rendering window needs repositioning, the entire source string is cloned. The subsequent `replace_repo_search_lines()` then iterates over every line in the document.

For a large source file, this can become expensive even though only a small portion is visible.

**Recommendation:**

- Move text preparation and statistics into the existing background read operation.
- Use immutable shared text storage rather than cloning the entire document.
- Cache line boundaries and character statistics.
- Update only affected preview content.
- Keep GTK widget and buffer mutations on the main thread.

This is especially relevant because Repository search is designed to help identify unusually large files and long lines.

### B. Split animation — reduce work around the animation

**Location:** `files_tree.rs:4662–5500`

The frozen-width clipping approach is sensible. I would retain it.

The concern is what happens immediately before and after the animation.

When the active side changes, `set_preview_side()` calls:

```rust
self.sync_figures(clock);
self.retarget(clock);
```

`sync_repo_search_figures()` subsequently:

- Searches the widget hierarchy for the header and results list.
- Traverses every instantiated result row.
- Changes the visibility of five metric widgets per row.
- Requests header resizing.

That can invalidate layout immediately before an animation begins, potentially producing a noticeable hitch on the first frame.

The toolbar is also explicitly repositioned on animation ticks.

**Recommendation:**

- Cache references to the header, list, clips, and toolbar layout.
- Avoid recursive widget discovery during transitions.
- Coordinate column visibility changes with the frozen-layout lifecycle.
- Avoid redundant allocations when the calculated pixel geometry hasn't changed.
- Preserve the existing clipping animation and single final content reflow.

The goal should be:

| Transition stage | Work |
|---|---|
| Start | Capture geometry and prepare column state |
| During | Move clipping boundaries and toolbar |
| Finish | Perform one coordinated content layout |

At 60Hz, the application has approximately **16.7ms per frame**. At 120Hz, that drops to **8.3ms**.

### C. Result virtualization — recycle less aggressively

**Location:** `files_tree.rs:6467–6647`

The existing virtualization is a good foundation, but row reuse still performs unnecessary work.

When the rendered window shifts, `reuse_repo_find_window()` rewrites every row in the new window:

```rust
for (row, file) in rows.iter().zip(hits[range].iter()) {
    write_repo_find_row(row, file, counts.as_ref());
}
```

Each rewrite includes formatting values, updating labels, changing tooltips, and assigning widget names.

The viewport coverage check already avoids doing this on every scroll event. However, when the window does shift, overlapping results are still rewritten.

**Recommendation:** Implement incremental row recycling.

For example, when a 60-row window moves forward by 10 rows:

| Operation | Current approach | Optimized approach |
|---|---:|---:|
| Rows retained unchanged | 0 | 50 |
| Rows rewritten | 60 | 10 |

Also avoid scanning the entire result collection to confirm whether an offscreen selected file still exists whenever the viewport changes. That check belongs primarily to result-set changes.

### D. Search filtering — separate computation from presentation

**Locations:**

- `files_tree.rs:4299–4316`
- `files_tree.rs:6219–6289`
- `src/worktree/workdir.rs:3159`

The current refill path filters cached repository rows, sorts matches, clones matching records, compares them against previous results, and potentially rebuilds the rendered list.

The name filter additionally lowercases paths during each filtering operation.

Deep-search hit maps are also cloned when constructing the query.

**Recommendation:**

- Represent results using indices into an immutable repository snapshot.
- Cache normalized searchable paths.
- Share deep-search hit maps instead of cloning them.
- Move expensive filtering and sorting off the UI thread for large repositories.
- Apply only the latest completed query.
- Preserve the existing immediate name filter and 750ms parameter delay.

Virtualizing the visible widgets addresses rendering cost, but it doesn't address the cost of computing the complete result set.

### E. Preview worker management

**Location:** `files_tree.rs:6744–6774`

Every preview read that reaches `begin_repo_search_read()` creates a new operating-system thread.

Generation checks correctly prevent stale results from being displayed, but they don't stop an already running read from consuming resources.

Rapid keyboard navigation through files can therefore generate unnecessary concurrent work.

**Recommendation:** Use a bounded preview worker with a latest-request-wins queue.

```text
Selection changes
        │
        ▼
 Latest pending request
        │
        ▼
 Preview worker
        │
        ├── Read
        ├── Classify
        ├── Prepare text
        └── Calculate metadata
        │
        ▼
 GTK applies current result
```

This preserves responsive navigation while limiting redundant work and memory pressure.

### F. Pointer tracking

**Location:** `files_tree.rs:4980–5020, 5223–5250`

Every pointer motion currently disarms and recreates the three-second resting timer.

That's relatively small compared with preview processing, but it is unnecessary churn during continuous mouse movement.

I would retain the three-second behavior while using a reusable deadline mechanism, and avoid arming a transition when the target side already has the requested weight or the layout is evenly split.

## 3. `files_tree.rs` definitely needs splitting

The file is currently **16,968 lines**, with over 400 function, module, type, and constant declarations.

Approximately 7,500 lines are in the trailing test-heavy section. The Repository search implementation alone occupies roughly 2,800 contiguous lines, excluding related tests and integration points.

Its responsibilities now include:

- Repository lifecycle and restoration.
- Files tree management.
- Context menus.
- File operations.
- Repository statistics.
- Repository search.
- Custom GTK layout managers.
- Result virtualization.
- Preview rendering.
- Search animation.
- Integration tests.

That's too many responsibilities for one source file.

However, **splitting a Rust source file does not inherently improve runtime performance**. Its value is making the performance-sensitive components easier to understand, profile, test, and optimize independently.

### Recommended structure

I would follow the existing Linux UI architecture and retain the existing `repo_columns.rs` implementation.

```text
src/host/linux/common/ui/
├── files_tree.rs
├── repo_columns.rs
└── repo_search/
    ├── mod.rs
    ├── split.rs
    ├── bar.rs
    ├── interaction.rs
    ├── results.rs
    ├── preview.rs
    ├── filters.rs
    └── tests.rs
```

| Module | Responsibility |
|---|---|
| `mod.rs` | Search lifecycle, construction and integration |
| `split.rs` | Adaptive sizing, clipping, animation |
| `bar.rs` | Synchronized toolbar layout |
| `interaction.rs` | Pointer, keyboard, scrolling and resting |
| `results.rs` | Row construction, virtualization and selection |
| `preview.rs` | Preview loading, preparation and rendering |
| `filters.rs` | Query scheduling and result coordination |
| `tests.rs` | Repository search regression coverage |

Keep platform-independent filtering, sorting, and file-processing logic in the existing worktree layer rather than moving it into GTK modules.

I would also extract the remaining Files tree integration tests separately. That alone would substantially improve the navigability of `files_tree.rs`.

## 4. How I would approach the optimization

I recommend treating this as a dedicated **Repository Search Performance** workstream, with a strict no-feature-change constraint.

| Phase | Objective |
|---|---|
| 1 | Establish performance baselines using Sysprof and GTK frame timings |
| 2 | Extract Repository search into focused modules without behavioral changes |
| 3 | Optimize preview preparation, memory usage and worker scheduling |
| 4 | Optimize split animation and column layout invalidation |
| 5 | Implement incremental row recycling |
| 6 | Optimize filtering, sorting and result storage |
| 7 | Compare performance against the baseline and verify UX parity |

### Suggested performance targets

These are proposed engineering targets, not measurements of the current implementation.

| Metric | Target |
|---|---|
| Animation frame time at 60Hz | Under 16.7ms |
| Animation frame time at 120Hz | Under 8.3ms |
| Full content reflows during slide | Zero |
| Final content reflows | One coordinated pass |
| Full-document clones during horizontal scrolling | Zero |
| Unchanged result rows rewritten during scrolling | Zero |
| Concurrent preview reads | Bounded |
| Stale previews displayed | Zero |

I would benchmark compact and wide windows separately, using small repositories, large repositories, large Markdown documents, unusually long source lines, and rapid row selection.

## 5. What I would not change

- The two-thirds active-side weighting.
- The 78rem breakpoint and its hysteresis.
- The 220ms animation duration.
- The three-second pointer-rest behavior.
- Immediate wheel and keyboard interaction.
- Automatic metric-column visibility.
- The synchronized file bar.
- Preview fidelity and syntax highlighting.
- Existing search semantics.
- Restoration of the previously covered document.

**My overall recommendation:** Keep the custom split. Its design is already heading in the right direction. Concentrate on reducing main-thread work, memory copying, widget invalidation, and redundant processing around it.

The most promising improvement is making sure that preview preparation, result updates, and split animation no longer compete for the same frame budget.

No files were modified during this review.
