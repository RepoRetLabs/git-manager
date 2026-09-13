---
title: "runtime-v1 — order of operations"
description: Archived runtime-v1 OOO: GTK-legal pulse/glow CSS, done-glow halo, History expander plain-text `&` subtitles. Archaeology only.
version: "1.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../CLI-GUIDE.md
  - ../../../../SECURITY.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-12"
---

# runtime-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; runtime-v1 is complete.  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — no new `/proc`, network, or hook execution.  
**Trigger:** `./src/build/run-dev.sh` log (pid 164112, 2026-09-12) plus the user report that the completed-task **pulsating** ring does not paint.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Log classification](#2-log-classification)
3. [Root-cause evidence](#3-root-cause-evidence)
4. [QA contracts](#4-qa-contracts)
5. [Constraint map](#5-constraint-map)
6. [Master order of operations](#6-master-order-of-operations)
7. [Verification](#7-verification)
8. [Docs and CHANGELOG on ship](#8-docs-and-changelog-on-ship)
9. [Risks and rollback](#9-risks-and-rollback)
10. [Document history](#10-document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | `GtkCssProvider` loads application CSS **without** `Theme parser error` for properties or `@keyframes` this product owns. |
| G2 | `@keyframes tools-busy-pulse` and `tools-done-glow` parse on GTK 4.18 so **Switch session** opacity pulse and the unviewed-complete ring animation exist as CSS. |
| G3 | The unviewed-complete ring **paints** a pulsing outer glow or border (not only a class name). If `box-shadow` on `GtkImage` still does not show after G2, wrap or use a GTK-legal icon shadow in **P3**. |
| G4 | History commit subtitles with `&` (and `<`, `>`) no longer emit `Failed to set text … from markup`. |
| G5 | Same-change-set tests so the illegal CSS tokens and the expander builder order cannot regress silently. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Cargo `unused` / `dead_code` (git leaves, GitHub oauth/repo/chrome, `pty_foreground_is_busy`, `RepoSlot`) | Compile warnings; `certify` Domain A/B already **OverallPass**. Quality leftover, not the pulse bug |
| MESA-INTEL `FINISHME` YUV / multi-planar | Driver; not product CSS |
| Mute prefs, click-notification-to-switch, GSettings for unseen-complete | Not in the log; wait for a product ask |
| Changing busy-dial `from`/`to` timing or the `/proc` probe | Dial already parses; idle detection is shipped |
| `#![allow(dead_code)]` to hide GitHub residue | Masks inventory; out of scope |
| Web CSS logical properties as a “fix” (`margin-end`, `border-inline-*`) | GTK 4.18 CSS does not implement them (reproduced) |
| `gtk::init` tests on the default `cargo test` harness | quality-v1; string/oracle contracts only |
| `MimeType=inode/directory`, credentials in-app, executing repo hooks | Unchanged invariants |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
GTK CSS is not web CSS: physical margin/padding/border; min-width/min-height;
no max-width/width/height/overflow/margin-end in stylesheets.
@keyframes: one selector per block (`0%` then `100%`, or from/to). Never `0%, 100%`.
One protected window surface per product commit unless the phase brief names both.
Surgical edits. No WebKit. Distro libgit2. `.git` stays jailed.
cargo test --all-targets is required and is not Domain A/B.
```

---

## 2. Log classification

Source: `./src/build/run-dev.sh` after `certify` pre **OverallPass=true**, ninja wrap, cargo **29 warnings**, post **OverallPass=true**, then GTK on pid **164112**.

| ID | Log signal | Owner | In program? | Phase |
|----|------------|-------|-------------|-------|
| L1 | `Theme parser error: <data>:358` and `:383` `Expected '{'` / `Expected '}' after declarations` | `data/theme-selector.css` `@keyframes tools-busy-pulse` and `tools-done-glow` (`0%,` / `100%` combined selectors) | **Yes — pulse/glow do not parse** | **P1** |
| L2 | `No property named "margin-end"` (`:86`, `:187`) | `.history-branch`, `.commit-lane-chip` | Yes (parser noise; physical `margin-right`) | **P1** |
| L3 | `No property named "padding-end"` (`:111`) | `list.boxed-list.history-list` | Yes | **P1** |
| L4 | `No property named "overflow"` (`:122`, `:173`) | History expander `overflow: visible` / `hidden` | Yes (drop CSS; widget `set_overflow` only if a clip bug appears) | **P1** |
| L5 | `No property named "max-width"` (`:638`) | `.repo-md { max-width: 46rem; }` | Yes (ignored today; Preview already uses `adw::Clamp`) | **P1** |
| L6 | `No property named "border-inline-start"` / `"padding-inline-start"` (`:717–718`) | `.repo-md-quote` | Yes (tables already use physical `border-right`; quotes were missed) | **P1** |
| L7 | `No property named "max-width"` / `"width"` on a **second** `<data>` blob (`:3–4`, `:30`) | `src/app/window/picker.rs` `install_picker_css` (`max-width`/`width` 240 and 400) | Yes | **P2** |
| L8 | `No property named "max-width"` / `"max-height"` on a **third** blob (`:7–8`) | `src/app/window/tools_host.rs` `TOOLS_PANE_CSS` 34px tab buttons | Yes | **P2** |
| L9 | `Failed to set text '… & …' from markup` / `Entity did not end with a semicolon` (History load ~18:45:37 and again ~18:46:45) | `history_list.rs` `ExpanderRow` `.subtitle(commit.subject)` **before** `.use_markup(false)` | **Yes** | **P4** |
| L10 | 29 cargo unused/dead_code warnings | git/github/tools/worktree leaves after quality-v1 splits | **No** — defer | — |
| L11 | `MESA-INTEL: warning: … FINISHME` | Intel Vulkan driver | **No** | — |
| L12 | `certify` pre/post OverallPass=true | Domain A/B | Keep green; not a defect | — |

**Not in the log, still in G3:** even after L1 parses, `box-shadow` on `GtkImage` often does not allocate a CSS box. Confirm with a run-dev after **P1**. If the class applies and nothing pulses, **P3** changes the paint target.

---

## 3. Root-cause evidence

Reproduced on this host: **GTK 4.18.6** (`Gtk.get_*_version`), `CssProvider.load_from_string` (warnings, no exception).

| Snippet | Result |
|---------|--------|
| `@keyframes k { 0%, 100% { opacity: 1; } 50% { … } }` | `Expected '{'` at the comma — **same as L1** |
| `@keyframes k { 0% {…} 50% {…} 100% {…} }` | Clean |
| `@keyframes k { from { -gtk-icon-transform: rotate(0deg); } to { rotate(360deg); } }` | Clean — explains why the **dial** works |
| `margin-end`, `padding-end`, `overflow`, `max-width`, `width`, `max-height`, `height`, `border-inline-start`, `padding-inline-start` | `No property named "…"` — **L2–L8** |
| `min-width`, `min-height`, `margin-right`, `padding-left`, `border-left`, `box-shadow`, `opacity`, `-gtk-icon-transform`, `-gtk-icon-shadow`, `outline` | No parser warning |

`TOOLS_PANE_CSS` already says `animation: tools-busy-pulse 1.2s …` on **Switch session**. That name is the **broken** keyframes block, so the session button pulse is the same L1 bug as done-glow.

History: `adw::ExpanderRow::builder()` sets `.subtitle(commit.subject)` while `use-markup` still defaults **true**, then `.use_markup(false)`. Libadwaita applies Pango markup at **set** time. Subjects containing `&` (the log’s `APIs & AI`, `Roles & Responsibilities`, `File Interlinking & Continuity`, `Document & Apply`) match L9 exactly.

---

## 4. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `data/theme-selector.css` contains **no** `margin-end`, `padding-end`, `overflow:`, `max-width`, `border-inline-`, `padding-inline-`, or combined keyframe `0%,` | **P1** | unit (string) |
| T2 | `tools-busy-pulse` and `tools-done-glow` each have separate `0%` / `50%` / `100%` (or `from`/`to`) blocks; `tools-busy-dial` stays `from`/`to` | **P1** | unit |
| T3 | `.repo-md-quote` uses physical `border-left` + `padding-left` (and `:dir(rtl)` if a flip is required). `t44` updated in the **same** change set | **P1** | unit |
| T4 | `.repo-md` does not claim CSS `max-width`; Clamp remains the measure (`md_preview` still contains `adw::Clamp`) | **P1** | unit |
| T5 | `install_picker_css` string has no `max-width` / `width:`; path button still `width_request(PATH_BUTTON_WIDTH_PX)` | **P2** | unit |
| T6 | `TOOLS_PANE_CSS` has no `max-width` / `max-height`; tab buttons keep `min-width`/`min-height` 34px | **P2** | unit |
| T7 | After P1, if glow still does not paint: `library-session-done` animates `-gtk-icon-shadow` **or** a wrapping `GtkBox` (not `box-shadow` on the bare `GtkImage`) | **P3** | unit + run-dev |
| T8 | `commit_expander` calls `.use_markup(false)` **before** `.subtitle`; subject is `glib::markup_escape_text` | **P4** | unit |
| T9 | Fixture subject containing `&` does not require markup parse (oracle or helper) | **P4** | unit |
| T10 | Declared Domain A/B + `cargo test --all-targets` green on each product phase | each | gates |

Do not add `meson test` or a `gtk::init` CSS parse test to Domain A/B.

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| GTK 4.18 CSS ≠ CSS3 | Replace logical / max-size / overflow / combined keyframes; do not “upgrade GTK” in this program |
| `CssProvider` warns and **continues** | Illegal declarations are dropped; combined keyframes abort that animation name |
| Preview `adw::Clamp` already exists | Dropping `.repo-md { max-width: 46rem }` must not invent a second measure |
| Path button already `width_request(240)` | Picker CSS `max-width`/`width` are redundant |
| Continuity: `src/app/window/` is protected | P2–P4 surgical; one leaf family per commit |
| `t44` asserts `max-width: 46rem` and `padding-inline-start` | P1 **must** rewrite those asserts |
| `picker_size.rs` asserts `@keyframes tools-done-glow` exists | Keep the name; change the **body** |
| Unseen-complete HashSet / notify / sound | Do not retouch unless P3 needs a wrapper widget in `paint_library_session` |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Theme CSS | `data/theme-selector.css` |
| Markdown CSS contracts | `src/preview/markdown_tests.rs` (`t44`, any quote/max-width oracle) |
| Picker CSS | `src/app/window/picker.rs` (`install_picker_css` only) |
| Tools pane CSS | `src/app/window/tools_host.rs` (`TOOLS_PANE_CSS` only) |
| Library ring paint | `src/app/window/library_picker.rs` + CSS classes (P3 only) |
| History expanders | `src/app/window/history_list.rs` (P4 only) |
| Picker CSS tests | `src/app/window/picker_size.rs` |
| L4 | `CLI-GUIDE.md`, `CHANGELOG.md` when behavior is user-visible |
| Board / annex | `docs/WORKBOARD.md`, this pack |

### Allow / deny (master)

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | Annex, workboard, plan indexes | Product `.rs` / `.css` |
| **P1** | `data/theme-selector.css`; markdown CSS tests that those rules own | Window widget trees; picker/tools inline CSS; History markup |
| **P2** | `picker.rs` CSS string; `TOOLS_PANE_CSS`; matching oracles | Theme file (already P1); `paint_library_session`; History |
| **P3** | Done-glow **paint** target (icon-shadow and/or 16px wrapper box + CSS); `paint_library_session` if the wrapper is required | Busy probe; notify/sound; markup |
| **P4** | `history_list.rs` expander title/subtitle markup; tests | CSS; library ring |

---

## 6. Master order of operations

```text
P0  Open this annex (log classified)
   → Board primary runtime-v1; OOO linked; no product code
        │
        ▼
P1  GTK-legal theme-selector.css
   → Combined keyframes gone; physical properties; t44/T1–T4 green
        │  run-dev: L1–L6 warnings gone; note whether glow paints
        ▼
P2  Inline CssProvider blobs
   → picker + TOOLS_PANE_CSS; L7–L8 gone
        │
        ▼
P3  Done-glow paints (only if P1 run-dev still shows no pulse)
   → T7; unviewed ring pulses until viewed
        │  skip with board note if P1 already paints
        ▼
P4  History Pango
   → L9 gone; `&` subjects display; T8–T9
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Classify | Plan before CSS surgery | Annex + board; this OOO |
| **P1** | Theme CSS | L1 is why pulse/glow never start; L2–L6 share the same file | `gtk-launch`/run-dev theme warnings for this file gone; T1–T4 |
| **P2** | Inline CSS | Separate `<data>` blobs; window leaf | L7–L8 gone; T5–T6 |
| **P3** | Paint | Parser ≠ pixels on `GtkImage` | User-visible pulse **or** skipped if P1 already pulses |
| **P4** | Markup | Independent of CSS; same log | L9 gone on a repo whose subjects contain `&` |

Defer per-phase implementation detail until that phase is `active`.

### P0

| Field | Value |
|-------|--------|
| **Current state** | `run-dev.sh` is green on certify and noisy on GTK. Pulse/glow CSS does not parse. |
| **Issue** | No classified OOO; workboard primary was `none`. |
| **Fix** | This annex + board row. |
| **Allow** | `docs/plan/runtime-v1/`, `docs/WORKBOARD.md`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product `.rs` / `.css` |
| **Exit** | Board Optional annex points here; P0 `done`; P1 `open` until activated |

### P1

| Field | Value |
|-------|--------|
| **Current state** | `theme-selector.css` lines 357–390 use `0%,` / `100%`; history/md rules use web logical and max-width/overflow. |
| **Issue** | GTK 4.18 drops those animations and properties (L1–L6). |
| **Fix** | Split keyframes; `margin-right`/`padding-right`/`border-left`/`padding-left`; drop `overflow` and `.repo-md` `max-width`; update `t44` and add T1/T2 string guards. |
| **Allow** | `data/theme-selector.css`; `src/preview/markdown_tests.rs`; `src/app/window/picker_size.rs` CSS string asserts only |
| **Deny** | `picker.rs` / `tools_host.rs` inline CSS (P2); widget wrappers (P3) |
| **Exit** | T1–T4; Domain A/B + `cargo test --all-targets`; run-dev no longer prints L1–L6 |

### P2

| Field | Value |
|-------|--------|
| **Current state** | `install_picker_css` sets `max-width`/`width` on the path button and dropdown; `TOOLS_PANE_CSS` sets `max-width`/`max-height` 34px. GTK 4.18 logs L7–L8 and drops those declarations. Path button already has `width_request(PATH_BUTTON_WIDTH_PX)`. |
| **Issue** | Second and third `<data>` CssProvider blobs still warn after P1. |
| **Fix** | Keep `min-width`/`min-height`; drop `max-width`/`width`/`max-height`. T5–T6 in `picker_size.rs`. |
| **Allow** | `src/app/window/picker.rs` CSS string; `TOOLS_PANE_CSS`; `picker_size.rs` oracles |
| **Deny** | `theme-selector.css`; `paint_library_session`; History markup |
| **Exit** | T5–T6; Domain A/B + `cargo test --all-targets`; those blobs parse without `Theme parser error` |

### P3

| Field | Value |
|-------|--------|
| **Current state** | `image.library-session-done` animates `box-shadow`. GTK 4.18 parses that after P1, but `GtkImage` has no CSS box so the glow does not paint. |
| **Issue** | Combined keyframes were the parse bug; the paint target is still wrong. |
| **Fix** | Wrap the 16px ring in `library_session_halo` (`Overflow::Visible`). Animate `-gtk-icon-shadow` on the image and `box-shadow` on `.library-session-halo.library-session-done`. Paint halo class from `paint_library_session`. Same wrap on Switch session rows. |
| **Allow** | `library_picker.rs`; `theme-selector.css` done-glow rules; `tools_host.rs` session-list wrap only; `picker_size.rs` T7 |
| **Deny** | Busy probe; notify/sound; History markup |
| **Exit** | T7; Domain A/B + `cargo test --all-targets` |

### P4

| Field | Value |
|-------|--------|
| **Current state** | `commit_expander` sets `.subtitle(subject)` then `.use_markup(false)`. Adw 1.7.6 default `use-markup` is true, so `&` in the subject warns and the subtitle is stored empty. |
| **Issue** | L9 History markup Gtk-WARNING; captions with `&` vanish. |
| **Fix** | `.use_markup(false)` first; `history_expander_subtitle` is the raw subject. Do **not** `markup_escape_text` while markup is off (Adw 1.7.6 then shows `&amp;`). T8 order oracle; T9 `&` stays `&`. |
| **Allow** | `history_list.rs`; `picker_size.rs` T8 oracle |
| **Deny** | CSS; library ring |
| **Exit** | T8–T9; Domain A/B + `cargo test --all-targets` |

---

## 7. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| P0 | Author checklist on new markdown; no product compile |
| P1–P4 | `cargo fmt --check`; kit clippy; `cargo audit`; pylint + bandit on `src/nautilus/` if untouched skip with “no py edit”; `cargo test --all-targets`; `src/build/certify.py` pair when a compile happens |
| P1 + P2 | `./src/build/run-dev.sh` once: **no** `Theme parser error` for application `<data>` blobs this product owns |
| P3 | Manual: finish a Tools task on a **other** worktree → Ctrl+O ring pulses until that repo is opened |
| P4 | Open History on a repo whose subjects contain `&` → no markup Gtk-WARNING |

Do not invent Domain A/B rows.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| P0 | Board + annex only |
| P1 | CHANGELOG if pulse/glow start working from CSS alone; CLI-GUIDE already describes pulse/glow — keep it true |
| P2 | CHANGELOG only if picker/tools sizing visibly changes (should be no-op: `width_request` / min-size remain) |
| P3 | CLI-GUIDE if the glow mechanism is user-visible and the sentence needs a tighter verb; CHANGELOG |
| P4 | CHANGELOG (History subjects with `&`) |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Split keyframes parse but `box-shadow` still invisible on `GtkImage` | P3; do not keep stacking CSS on the image |
| Dropping `.repo-md` `max-width` widens Preview | Clamp already owns measure; T4 asserts `adw::Clamp` |
| `overflow: hidden` was hiding expander bleed | Drop CSS only; if clip returns, `WidgetExt::set_overflow` in History code in a follow-up, not web CSS |
| Escaping subtitle **and** `use_markup(false)` double-encodes | After `use_markup(false)` first, escape is optional; prefer **both** (false first, then escaped text) so a future default-true cannot regress |
| P3 wrapper changes 16px prefix alignment | Keep `LIBRARY_PREFIX_ICON_PX`; wrapper must not add margin |
| Scope creep into GitHub dead_code | L10 stay deferred |

Rollback: revert the phase commit; CSS and markup are independent.

---

## 10. Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Archived after P4 (2026-09-12) |
| 1.0.3 | P4 brief filled (History markup; no escape with markup off) (2026-09-12) |
| 1.0.2 | P3 brief filled (done-glow paint target) (2026-09-12) |
| 1.0.1 | P2 brief filled (picker + Tools pane CSS) (2026-09-12) |
| 1.0.0 | Opened from `run-dev.sh` pid 164112 log; GTK 4.18.6 CssProvider probe (2026-09-12) |
