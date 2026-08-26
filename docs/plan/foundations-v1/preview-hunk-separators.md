---
title: "Line change only — hunk separators OOO"
description: Diagnosis and ordered fix for split-view hunk rules (scroll + line numbers) without overlay widgets or dual gutters.
version: "1.1.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./OOO.md
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/rules/verification-and-ops.md
  - ../../../SECURITY.md
last_updated: "2026-08-26"
---

# Line change only — hunk separators OOO

Shipped: `snapshot_layer` double rule in the vspace band plus one custom gutter (`PreviewDiffView`). Overlay widgets are gone.

Ordered fix for Before/After **Line change only**: one scrolling blank + double rule + blank between non-adjacent hunks, and a **single** line-number painter that honors Preferences.

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Program OOO:** [OOO.md](./OOO.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

## Contents

1. [User contract](#1-user-contract)
2. [Diagnosis](#2-diagnosis)
3. [Decision](#3-decision)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Risks](#6-risks)
7. [Document history](#document-history)

---

## 1. User contract

| Must | Must not |
|------|----------|
| Non-adjacent changed rows (non-consecutive **aligned** line numbers) get: one line of empty space, a **double** horizontal rule, one line of empty space | Rules on consecutive changed rows |
| The same gap on Before and After | Extra numbered buffer lines for the separator |
| Rules **scroll with the text**; no leftover static copy | Overlay widgets that leak or sit in window space |
| **One** gutter painter; Preferences **Display Line Numbers** shows/hides it | Builtin + custom both painting |
| Collapsed context unnumbered; visible rows keep original aligned numbers (e.g. 2 then 5, not 1 then 2) | Drop context from the buffer (`keep_changed_lines`) in production |

`keep_changed_lines` stays `#[cfg(test)]` as the **drop** oracle (wrong numbering).

---

## 2. Diagnosis

Four read-only probes (overlay scroll, dual gutters, GTK options, QA contracts) agree. This section is the **overlay-era** failure (commits `613fd54` / `11f2ad6`), not the shipped path.

### 2.1 Scrolling rules **and** leftover static rules

Overlay path (`crates/app/src/window.rs` then): `pixels_below_lines` (`diff-vspace-*`) opens a blank band; a `GtkBox` with **two** `GtkSeparator`s is `add_overlay`’d and `move_overlay`’d on vscroll using `buffer_to_window_coords`.

GTK 4.18 `add_overlay` stores **buffer** coordinates and already subtracts scroll (`y - yoffset`). The code converts to **window** coordinates, so the **tracked** copy is scrolled twice (appears static). `place_hunk_gap_overlays` is called immediately **and** again after 50ms; `align_preview_heights` always places.

**Clear is a no-op:** `overlay.widget.parent()` is `GtkTextViewChild`, not `sourceview5::View`, so `parent() == view` fails. The `Vec` is still **drained**. Old widgets stay in the text view and **scroll with GTK**. New tracked widgets sit in window space.

That is: **scrolling orphans + static tracked copies**.

`pixels_below_lines` does not paint a rule. CSS `.preview-hunk-gap` only styles overlay separators.

### 2.2 Two line-number logics vs Preferences

| Painter | Owner | Prefs | Collapsed rows |
|---------|--------|--------|----------------|
| Builtin `GtkSourceGutterRendererLines` (extends `GutterRendererText`) | `View:show-line-numbers` | Yes | Always numbered → stack at hunk gaps |
| Custom `VisibleLineNumbers` (`crates/app/src/line_gutter.rs`) | `install()` | **No** | Skips `height <= 0` |

`preview_source_view` builds with `show_line_numbers(true)`, then `install()` **hides** (does not remove) `GutterRendererText` and inserts a second renderer at `-30`. `bind_preview_display` still calls `set_show_line_numbers`, which **unhides the builtin** when the switch is on. Custom never hides. Result: stacked numbers, and Display Line Numbers cannot turn numbers off.

### 2.3 Rejected approaches (this fix)

| Option | Why not |
|--------|---------|
| Keep overlay + “fix coords” | Widget allocate-on-scroll, leak, gutter width; user already saw dual rules |
| `TextChildAnchor` | In-flow widget; a pane-wide gap wants a new paragraph → extra buffer line |
| Pango `Underline::DoubleLine` only | Follows glyphs, not a full-width rule in the vspace band (already reversed once) |
| Insert blank/rule/blank **text** lines | Renumbers unless a custom map (drop model) |
| Production `keep_changed_lines` | Visible rows become 1..k; contradicts hide-in-place |

---

## 3. Decision

**Paint the double rule in `snapshot_layer` (AboveText).** Keep hide-in-place + existing vspace gap on hunk-end rows. **No overlay widgets.**

**One gutter:** `VisibleLineNumbers` only. Never `set_show_line_numbers(true)` after install. Preferences bind **custom** `set_visible`. Skip `height <= 0` when Line change only is on.

---

## 4. Master order of operations

Do not start a later step until the previous is in the tree (or explicitly bundled in one commit if small). Prefer **one** ship commit for the visual contract if the diff stays one surface.

| Step | Work | Done when |
|------|------|-----------|
| **S0 Strip overlays** | Remove `GapOverlay`, `place_*`, `relocate_*`, `hunk_gap_marker`, `add_gap_on_view`, vadjustment relocate. Keep `hunk_ends`, `gap_px`, and adding `gap` into wrap extras / `diff-vspace-*` on hunk-end rows (both panes). | No `add_overlay` in preview; `git grep add_overlay` clean in `window.rs` |
| **S1 Single gutter** | Build views with `show_line_numbers(false)`. `install()` **remove** or permanently hide builtin; never call `set_show_line_numbers(true)`. Return/store the custom renderer; `KEY_SHOW_LINE_NUMBERS` sets **its** `visible`. Skip `height <= 0` when change-only is on. | Toggle Display Line Numbers hides/shows **one** column; off = no digits |
| **S2 Snapshot paint** | Subclass `sourceview5::View` (`ViewImpl` / `TextViewImpl`) **or** a focused snapshot hook if one exists without a second View type. On `snapshot_layer(AboveText)`: if change-only, for each hunk-end `line_yrange`; draw **two** 1px (or `HUNK_RULE_PX`) horizontals in the bottom `gap` band (`row + rule + row`), full **text** width (`visible_rect`), buffer x/y. `queue_draw` after vspace. | Rules live in the vspace band; scroll every frame; no leftover widgets |
| **S3 Sync** | Same `changed_hunks` / `hunk_ends` on both panes. Do not combine overlay + snapshot. Do not insert separator `\n`. | Before and After gaps match |
| **S4 Contracts** | `git.rs` fixtures (below). CHANGELOG wording. Workboard log. No SECURITY change unless GSettings meaning changes (it does not). | Gates + tests green |

Do **not** implement drop-context (F) in the same change set.

---

## 5. Verification

Declared inventory ([kit/RULES.md](../../../kit/RULES.md)): Domain B and Domain A only. `cargo test` is **not** Domain A/B but **must** run (qa-rules: fixtures are contracts).

| Gate | Command | Pass |
|------|---------|------|
| Product tests | `cargo test --all-targets -- --test-threads=1` | exit 0; new cases below |
| Domain B | `cargo fmt --check` | exit 0 |
| Domain B | `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity` | exit 0 |
| Domain A | `cargo audit` | exit 0 (existing git2 unsound warnings allowed) |
| Environment | `meson compile -C build` | exit 0 |
| Docs | [author checklist](../../../kit/MARKDOWN-STANDARD.md#author-checklist) if this annex / CHANGELOG / WORKBOARD edited | links resolve |

### Unit (no display) — add in `crates/app/src/git.rs`

| Test | Assert |
|------|--------|
| Two non-adjacent hunks | flags `[F,T,F,F,T,F]`; hunks `[(1,1),(4,4)]`; separator after `1` only |
| Hide vs drop numbers | hide visible numbers `[2,5]`; drop would be `[1,2]` |
| Hide keeps `align_sides` line count | drop shortens text |
| No separator | consecutive trues; single hunk with context; all-true; empty |
| Pad rows stay inside the hunk | uneven delete/insert; one hunk, no separator |

Keep `keep_changed_lines_*` as the drop anti-contract.

### Smoke (not Domain A/B)

Use a file with **two non-adjacent** edits (`note.txt` two→three is a **single** hunk — cannot prove separators). `./build-aux/run-dev.sh`. Toggle Line change only.

| Check |
|-------|
| Blank, double rule, blank, both panes |
| Scroll: rule glued to the hunk; **no** second static rule |
| Display Line Numbers off: **no** digits; on: one column, original numbers (2 then 5), no stack |
| Line change only off: full file, no rules |
| Wrap + height-sync: no flicker |

---

## 6. Risks

| Risk | Mitigation |
|------|------------|
| `sourceview5::View` subclass is extra type surface | Isolate in one module; two instances (before/after) share hunk-end data via `PreviewAlign` |
| `snapshot_layer` clip vs gutter | Draw only in text `visible_rect`; never `view.width()` at x=0 overlay |
| Vspace tag vs snapshot y | Always read `line_yrange` after tags; `queue_draw` |
| Builtin recreated | Never `set_show_line_numbers(true)` |
| Custom gutter width 0 | `VisibleLineNumbers` must `Widget::measure` digit width + xpad (GtkSourceGutter sums renderer measures) |
| Operator reverts again | Do not reintroduce overlays; visual is paint-in-vspace |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.1.1 | Custom gutter must measure digit width or GtkSourceGutter allocates 0 |
| 1.1.0 | Shipped S0–S4: snapshot paint, one gutter, `hunk_separator_lines` fixtures |
| 1.0.0 | Diagnosis from overlay/gutter/GTK/QA probes; winner is snapshot_layer + single custom gutter |
