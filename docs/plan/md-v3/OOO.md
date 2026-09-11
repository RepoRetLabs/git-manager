---
title: "md-v3 — order of operations"
description: Owns goals, native GTK mapping of heading-span scroll-sync, QA T1–T53, and the phased order of operations for Files-tab Split (Rust only; no WebKit).
version: "1.0.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../archive/md-v2/OOO.md
last_updated: "2026-09-11"
---

# md-v3 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — file text is untrusted; WebKit is forbidden.  
**Predecessor:** [md-v2](../archive/md-v2/OOO.md) (native Preview typography, GFM tables, fence chrome).  
**Formula reference (sibling, not a crate):** `~/code/markdown-editor` `crates/md-app/src/scroll_sync.rs` · `scroll_gate.rs` · `editor_scroll.rs` — copy **math and timing**, never WebKit, `fence.js`, `data-line` HTML, mermaid, or KaTeX.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current state evaluation](#2-current-state-evaluation)
3. [Native map from the sibling formula](#3-native-map-from-the-sibling-formula)
4. [QA contracts](#4-qa-contracts)
5. [Constraint map](#5-constraint-map)
6. [Master order of operations](#6-master-order-of-operations)
7. [Verification](#7-verification)
8. [Docs and CHANGELOG on ship](#8-docs-and-changelog-on-ship)
9. [Risks and rollback](#9-risks-and-rollback)
10. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | One GTK-free `ScrollAnchor` (heading span `from`/`to`/`t` plus scrollbar fraction `p`) shared by Editor, Viewer, and Index. |
| G2 | Split only. GSettings `scroll-sync` (boolean, **default on**). Viewer-only and Editor-only do not drive the other pane. Tools overlay that forces Viewer is not Split. |
| G3 | Sample Y is 20% down the visible pane (`ALIGN = 0.20`). Inverse lerp puts that Y at 20% of the other pane. Mid-document does **not** mix `p` into the heading interpolation. |
| G4 | Within 1px of min/max, snap the other pane to 0 or 1. Near the ends, a magnet zone (12% of scroll max, 24–120px, cap 25%) smoothsteps heading follow into 0 / max. |
| G5 | Editor wheel is `ScrollGate`-coalesced: one `heading_points` pass per 16ms frame; that sample drives Viewer and Index. Viewer scroll is idle-coalesced; a lock blocks echo; programmatic Viewer scroll ignores the next event (two idle frames). |
| G6 | For 200ms after a keystroke, the sample is the caret Y, not the 20% cue. Caret on the last line (or at document bottom) snaps Viewer to the end. |
| G7 | Index uses `current_heading` from the same sample. Click locks 280ms, places that heading at 20% in both visible panes, flashes 1s. Index scrolling does not move the document. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / HTML plan / `base.css` / `fence.js` / mermaid / KaTeX / `evaluate_javascript` | [SECURITY.md](../../../SECURITY.md); this product paints GTK widgets |
| Markdown Syntax helper window | Git Manager has no `syntax-help` surface; same formula modules can be reused later |
| Copying sibling sources into this tree | Re-implement; do not `include` or vendor `md-app` |
| History Before/After scroll pairing | Those panes are diffs, not markdown Split |
| Remote Git / credentials | Unrelated; trust table stays in SECURITY |
| `MimeType=inode/directory` | Denied |
| Switching `pulldown-cmark` off 0.10 | Debian 13 pin stays |
| Mixing `p` into mid-document heading lerp | Sibling C5; `y_at` ignores `p` |
| Executing repo hooks to measure layout | Forbidden |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Language is Rust. Proof-of-concept JS/HTML is mapping only — never shipped here.
No WebKit, Electron, Tauri, or HTML webview.
Preview never writes disk. `.git` stays jailed.
Runtime passes ScrollAnchor in-process; the `h:<from>:<to>:<t>:<p>` string is a test payload, not a URI handler.
Ctrl+F stays editor Find (Source buffer).
Surgical edits on protected surfaces (editor, markdown IR). New math lives in new worktree leaves.
```

---

## 2. Current state evaluation

md-v1/md-v2 shipped a native Files-tab markdown surface: pulldown-cmark IR, GTK Preview, GtkSourceView Editor, default Split 50/50 (`MdViewMode`), heading slugs for `#fragment` jumps. **Panes do not share a scroll formula.** There is no GSettings `scroll-sync`, no heading source line on `MdBlock::Heading`, no Index list, and no echo lock.

### Issue map

| User / concept item | As-built | Root cause | Phase |
|---------------------|----------|------------|-------|
| Split scroll independent | Editor `ScrolledWindow` and Preview `md_scroll` have separate adjustments | No shared anchor | **S3** |
| Heading cue | Fragment jump scrolls a widget to **top** (`md_scroll_to_widget` sets `bounds.y()`) | No 20% ALIGN | **S3** |
| Source lines | `MdBlock::Heading { level, children }` — no line | Offsets used only for inline-code spans | **S2** |
| GSettings | No `scroll-sync` / `show-index` | Schema never declared the keys | **S3** / **S5** |
| Index | Slug→widget map for links only | No heading list UI | **S5** |
| Typing follow | Buffer `changed` rebuilds Preview; scroll stays put | No caret sample window | **S4** |
| End snap / magnet | Open-file resets both to top; live scroll unbounded | No `snap_*` / `apply_scroll` | **S1** math, **S3**/**S4** apply |

### Architecture facts (this repo)

| Fact | Detail |
|------|--------|
| Preview | `src/worktree/md_preview.rs` — GTK box of widgets; `MdPreviewNav.headings: HashMap<slug, Widget>` |
| Editor | `src/worktree/editor.rs` — GtkSourceView in `file_scroll`; markdown host `md_split` |
| Split | `src/worktree/md_split.rs` — Viewer left, Editor right; Tools overlay tucks Editor |
| IR | `src/preview/markdown.rs` — `Parser::new_ext` + `into_offset_iter()` already (code spans); headings drop the offset |
| YAML | Front matter stripped before parse; heading offsets today are relative to **rest**, not the Editor buffer |
| GSettings | `data/io.github.gitmanager.GitManager.gschema.xml`; keys in `src/app/settings.rs` |
| Tests | `include_str` oracles + GTK-free unit tests; `cargo test --all-targets` required on product edits, **not** Domain A/B |
| Continuity | Editor + markdown IR are protected surfaces ([continuity](../../project_build/continuity.md)) |

### Sibling facts (formula only)

Markdown Editor maps Editor `iter_location` and Viewer `[data-line]` into `ScrollAnchor`, posts `mdScroll` through WebKit, and evals JS (`setHeadingScroll`). **Do not import that stack.** The useful contract is the **numbers and state machine** in §3.

---

## 3. Native map from the sibling formula

Extrapolate **cue, span, magnet, gates, typing, Index**. Re-implement with GTK adjustments and widgets. Never paste JS or HTML.

### Constants (identical)

| Name | Value | Role |
|------|-------|------|
| `ALIGN` | `0.20` | Sample / place Y in the top fifth of the visible pane |
| `END_EPS` | `1.0` | 1px snap to min/max |
| `MAGNET_FRAC` | `0.12` | Zone as a fraction of scroll max |
| `MAGNET_MIN` | `24.0` | Floor (px) |
| `MAGNET_MAX` | `120.0` | Cap (px) |
| `MAGNET_CAP` | `0.25` | Zone cannot exceed 25% of max |
| `SCROLL_FRAME` | 16ms | One `heading_points` per flush |
| `CARET_FOLLOW` | 200ms | After a keystroke, sample caret Y |
| `REVEAL_LOCK` | 280ms | Index click / programmatic apply |
| `OUTLINE_FLASH` | 1000ms | Index row flash |

### Cue and span

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| Sample Y = 20% down the visible pane | Editor: `visible_rect.y + height * ALIGN`. Viewer: `vadj.value() + page_size * ALIGN` in **document** coordinates (widget Y in `md_box`) | Mixing scrollbar ratio into the sample |
| Headings = (source line, document Y) | Editor: 1-based buffer line → `iter_location`. Viewer: same line → heading widget `compute_bounds(md_box)` | HTML `[data-line]`; guessing by slug only |
| Line 0 = document start (`from`) or end (`to`) | Same `ScrollAnchor` fields | A fake heading at 0 |
| `anchor_at` / `y_at` lerp | Port verbatim in `src/worktree/scroll_sync.rs` | A second interpolator per pane |
| `p` = scrollbar 0–1 | `vadj.value() / max`; `with_progress`. No headings: ratio only | Using `p` as the mid-document Y |
| Payload `h:<from>:<to>:<t>:<p>` or bare ratio | **Tests** keep encode/parse. Runtime: pass `ScrollAnchor` on a Rust callback | `mdScroll` URI; `evaluate_javascript` |

### Ends

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| `snap_top` / `snap_bottom` within 1px | Before heading sample, if `value <= END_EPS` or `>= max - END_EPS`, `ScrollAnchor::ratio(0 or 1)` | Snapping when a nearby heading exists mid-doc |
| `apply_scroll(heading_value, max, p)` magnet | After inverse-Y → adjustment, blend with smoothstep in the zone | Mixing `p` into `y_at` |
| Mid-doc stays on 20% heading cue | `y_at` ignores `p` (T9) | Ratio ramp of ALIGN |

### Editor → Viewer

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| Wheel `value-changed` → `ScrollGate` | Connect Editor `vadjustment` `value-changed`; `on_pulse` arms one 16ms timer | Calling `heading_points` on every pulse |
| One sample drives Viewer **and** Index | `flush_editor_scroll` computes one anchor; apply Viewer; `current_heading` → Index | A second layout pass for Index |
| Identical JS not re-eval’d | Skip apply when `anchor == last_anchor` (field equality) | Stringifying to JS |
| Viewer heading Y cached until morph / mermaid / theme / resize | Cache `(line, y)` until `fill_markdown_preview`, theme markup refresh, or `md_scroll` size-allocate | Mermaid (absent); rebuilding Y every frame |

### Viewer → Editor

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| rAF-coalesced `postScroll` → `mdScroll` | Viewer `vadjustment` `value-changed` → `glib::idle_add_local_once` (or timeout 0 twice) → `apply_anchor_to_editor` | WebKit script messages |
| Echo lock | `scroll_lock` while applying; ignore nested `value-changed` | Letting Viewer apply re-enter Editor sample |
| Programmatic Viewer scroll ignores next event (double rAF) | After `vadj.set_value`, ignore the next **two** Viewer scroll events (two idle frames) | A long debounce that drops user wheel |

### Typing

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| 200ms after keystroke → caret Y | `buffer.connect_changed` / insert-text sets `last_edit = Instant::now()`; `prefer_caret()` if elapsed < 200ms | Mapping the 20% cue while typing |
| Last line or `caret_y >= end_y - END_EPS` → Viewer ratio 1 | `caret_snaps_bottom` then `ScrollAnchor::ratio(1.0)` | Scrolling Preview to the caret widget top |

### Index

| Sibling | Native mapping | Not |
|---------|----------------|-----|
| List from AST headings | `gtk::ListBox` from IR headings (skip YAML front matter); indent by level | WebKit outline; Files tree |
| `current_heading` selects row; center once past mid-list | Port `centered_scroll_value`; do **not** move `md_scroll` / Editor adj | Scrolling the document when the Index list moves |
| Click: lock 280ms, heading at 20% both visible panes, flash 1s | `REVEAL_LOCK`; `apply_anchor` with `heading(line, line, 0)` (or span t=0 at that line) at ALIGN; CSS/class flash 1s | Driving only Viewer |
| Placement | Column **inside** the markdown work page, left of `md_split`, not the Files tree. Hidden in Editor-only and for non-markdown | A second window; replacing the worktree tree |
| Show | GSettings `show-index` default **on**; **Ctrl+I** toggles and writes the key | Always-on with no off switch |

### Mode matrix

| Mode | Scroll-sync | Index follow |
|------|-------------|--------------|
| Split (both visible, Tools overlay **off**) | On when GSettings true | Yes |
| Viewer only | Off | Yes (Viewer sample) |
| Editor only | Off | Hidden |
| Split + Tools overlay (Editor tucked) | Off (not a dual-pane Split) | Viewer sample |
| Non-markdown file | N/A | Hidden |

---

## 4. QA contracts

Each ID is a named test in the **same phase change set**. No coverage percent is declared; do not invent one. Formula tests are GTK-free (`#[cfg(test)]` in the new leaves). Wiring tests may be `include_str` oracles (existing editor/markdown style) plus GTK-free helpers. Fixtures are in-test strings.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `ALIGN == 0.20` (compile-time); `ALIGN` in `(0, 0.5]` | S1 | unit |
| T2 | `anchor_at` with empty `points` is ratio `(y - start) / (end - start)` | S1 | unit |
| T3 | Before first heading: `from=0`; on first heading `t=1` and `to=line`; between headings lerp; after last `to=0` | S1 | unit |
| T4 | `y_at(anchor_at(y))` round-trips for start, mid, headings, end | S1 | unit |
| T5 | `current_heading`: ratio → `None`; `heading(0, n, t<1)` → `None`; `t>=1` or `from!=0` → that line | S1 | unit |
| T6 | `y_at` with a missing line returns `None` | S1 | unit |
| T7 | `parse_scroll_message`: `h:10:20:0.25`, `h:10:20:0.25:0.8`, `0.5`, `h:0:0:0.3`; reject NaN / extra / line > 10_000_000 | S1 | unit |
| T8 | `encode` round-trips through `parse_scroll_message` (test-only payload) | S1 | unit |
| T9 | `y_at` with `p=0.99` equals `y_at` without `p` | S1 | unit |
| T10 | `snap_top` / `snap_bottom` only within `END_EPS` of 0 / max; `max <= END_EPS` → `None` | S1 | unit |
| T11 | `apply_scroll`: `p=0` → 0; `p=1` → max; `p=0.5` → heading_value; `p<0` → heading_value; near ends pull toward 0/max | S1 | unit |
| T12 | `magnet_zone(0.5)==0`; long docs cap at `MAGNET_MAX` and `max * MAGNET_CAP` | S1 | unit |
| T13 | `smoothstep(0)==0`, `smoothstep(1)==1`, `smoothstep(0.5)==0.5` | S1 | unit |
| T14 | `ScrollGate::on_pulse` first → `Flush`; later pulses → `None` and stay dirty | S1 | unit |
| T15 | 64 pulses before timer → exactly one `Flush`; `on_timer` then false | S1 | unit |
| T16 | After flush, next pulse arms again | S1 | unit |
| T17 | Timer with `scheduled` but not `dirty` does not flush | S1 | unit |
| T18 | `clamp_01` maps non-finite to 0 and clamps to `[0,1]` | S1 | unit |
| T19 | `caret_snaps_bottom`: last line true; `caret_y >= end_y - END_EPS` true; mid-doc false | S1 | unit |
| T20 | New S1 modules do not contain `webkit`, `evaluate_javascript`, or `fence.js` | S1 | unit (`include_str`) |
| T21 | `MdBlock::Heading` carries 1-based `line` | S2 | unit |
| T22 | ATX `# Title` on source line 3 → `line == 3` | S2 | unit |
| T23 | Setext heading line is the text line (not only the underline) | S2 | unit |
| T24 | Closed YAML front matter: first markdown heading `line` is counted from the **full buffer** (FM lines included) | S2 | unit |
| T25 | Headings inside the YAML region are not IR headings (existing front-matter skip) | S2 | unit |
| T26 | HTML blocks/inlines still absent; tables and strikethrough still parse | S2 | unit |
| T27 | `outline_heading_lines` skips `line == 0` | S2 | unit |
| T28 | Schema key `scroll-sync` type `b` default `true`; `KEY_SCROLL_SYNC` in settings | S3 | unit (`include_str`) |
| T29 | Preferences binds Synchronize scrolling to that key | S3 | unit (`include_str`) |
| T30 | `push_scroll_sync` / Viewer apply run only when `MdViewMode::Split` and Tools overlay is not covering | S3 | unit (`include_str`) |
| T31 | Editor `heading_points` uses `iter_location` (not widget allocate of the SourceView chrome) | S3 | unit (`include_str`) |
| T32 | Viewer `heading_points` uses heading widget bounds in `md_box` keyed by source line | S3 | unit (`include_str`) |
| T33 | Apply path: `y_at` then place that Y at `ALIGN` of the destination viewport | S3 | unit |
| T34 | Identical `ScrollAnchor` is not applied twice (`last_anchor`) | S3 | unit (`include_str`) |
| T35 | Viewer heading Y cache invalidates on Preview rebuild, theme refresh, and `md_scroll` resize — not on every wheel pulse | S3 | unit (`include_str`) |
| T36 | `scroll_lock` blocks echo while applying | S3 | unit (`include_str`) |
| T37 | Programmatic Viewer `set_value` ignores the next two Viewer scroll events | S3 | unit (`include_str`) |
| T38 | Editor wheel uses `ScrollGate` + 16ms; comment or const `SCROLL_FRAME` | S3 | unit (`include_str`) |
| T39 | Prod markdown/editor/scroll modules do not name `webkit` / `fence.js` / `setHeadingScroll` | S3 | unit (`include_str`) |
| T40 | `md_jump_fragment` still works; open-file still resets both panes to top (md-v2 T48) | S3 | unit (`include_str`) |
| T41 | `apply_scroll` is used on the destination adjustment (magnet), not only `snap_*` | S4 | unit (`include_str`) |
| T42 | Mid-document apply does not lerp ALIGN with `p` | S4 | unit |
| T43 | `prefer_caret` true for `< 200ms` after edit; false after | S4 | unit |
| T44 | Caret on last line / document bottom → Viewer ratio 1 | S4 | unit |
| T45 | After caret window, wheel uses the 20% cue again | S4 | unit (`include_str`) |
| T46 | Index rows match IR headings (text + level indent); empty state “No headings” | S5 | unit (`include_str`) |
| T47 | Follow uses `current_heading` from the **same** flush sample as Viewer | S5 | unit (`include_str`) |
| T48 | `centered_scroll_value`: above mid stays 0; past mid centers; clamps to max | S5 | unit |
| T49 | Index list `value-changed` does not call `apply_anchor` / `set_value` on document panes | S5 | unit (`include_str`) |
| T50 | Click: `REVEAL_LOCK` 280ms; both visible panes place that line at ALIGN | S5 | unit (`include_str`) |
| T51 | Click flash duration 1s | S5 | unit (`include_str`) |
| T52 | Schema `show-index` default true; Ctrl+I writes the key; Editor-only hides Index | S5 | unit (`include_str`) |
| T53 | Index is a child of the markdown work page, not `files_tree` | S5 | unit (`include_str`) |

---

## 5. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Rust + GTK 4 + GtkSourceView; no WebKit | Formula is a Rust struct; Y comes from `iter_location` / `compute_bounds` |
| `editor.rs` ≳ 1400 lines, protected | New leaves under `src/worktree/`; editor only wires signals |
| IR already has `into_offset_iter` | S2 adds heading line; must add YAML byte/line offset so Editor lines match |
| Preview rebuilds from the buffer | Rebuild invalidates Viewer Y cache; do not read disk |
| Default Split 50/50 | Sync is meaningful on day one of S3 |
| Tools overlay tucks Editor | Treat as Viewer-only for sync |
| Continuity overlay | Surgical edits; no full-file rewrite of editor/markdown |
| Declared gates | rustfmt, kit clippy, `cargo audit`; product edits also `cargo test --all-targets` (not Domain A/B) |
| Instruct dormant | No agent packs; this hub + domain modules only |

**Surfaces this program may touch**

| Surface | Paths (from authority map) |
|---------|----------------------------|
| Worktree editor | `src/worktree/editor.rs` (wire only) · new `scroll_sync.rs` · `scroll_gate.rs` · `editor_scroll.rs` · `preview_scroll.rs` · `md_index.rs` |
| Markdown IR | `src/preview/markdown.rs` · `markdown_tests.rs` |
| Preview widgets | `src/worktree/md_preview.rs` (line→widget; cache; no WebKit) |
| GSettings / prefs | `data/io.github.gitmanager.GitManager.gschema.xml` · `src/app/settings.rs` · `src/app/preferences.rs` |
| Chrome | `src/app/chrome.rs` (Ctrl+I on S5) |
| Indexes / map | `src/worktree/README.md` · `src/preview/README.md` · `docs/project_build/src-map.md` · `kit/RULES.md` authority map |
| L4 verbs | `CLI-GUIDE.md` · `CHANGELOG.md` · `PLAN-CONCEPT.md` · `data/git-mgr.1` |
| Tests | `src/worktree/editor_tests.rs` (oracles) · tests inside new leaves |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S1** | `src/worktree/scroll_sync.rs` · `scroll_gate.rs` · `mod.rs` · `README.md` · `docs/project_build/src-map.md` · `kit/RULES.md` (map row) · `docs/WORKBOARD.md` · this annex | GTK widgets, schema, editor.rs rewrites, WebKit, Index UI |
| **S2** | `src/preview/markdown.rs` · `markdown_tests.rs` · `src/preview/README.md` · board/annex | Scroll wiring, GSettings, Index |
| **S3** | `editor.rs` (wire) · `editor_scroll.rs` · `preview_scroll.rs` · `md_preview.rs` · schema · `settings.rs` · `preferences.rs` · `editor_tests.rs` · L4 listed for S3 · board/annex | Index UI, caret window, magnet *apply* if still in S4, History preview |
| **S4** | `editor.rs` / `editor_scroll.rs` / `preview_scroll.rs` (caret + `apply_scroll` on adj) · tests · L4 if behavior copy changes · board/annex | Index, schema keys other than existing `scroll-sync` |
| **S5** | `md_index.rs` · editor host · chrome Ctrl+I · `show-index` schema · prefs · L4 · board/annex | Files tree rewrite, WebKit, Syntax helper |

---

## 6. Master order of operations

```text
S0 Annex (this pack)
   → board Optional annex points here; S1 brief filled
        │
        ▼
S1 GTK-free formula
   → T1–T20 green; scroll_sync + scroll_gate compile; no GTK
        │
        ▼
S2 Heading source lines
   → T21–T27; Heading.line is 1-based full-buffer; FM offset correct
        │
        ▼
S3 Split wiring
   → T28–T40; GSettings; Editor↔Viewer; gate; lock; cache; Split only
        │
        ▼
S4 Ends + typing
   → T41–T45; magnet on adj; 200ms caret; last-line snap
        │
        ▼
S5 Index
   → T46–T53; follow; click lock/flash; list does not move document
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Annex | Board cannot hold the formula map + QA | Pack linked; S1 brief filled |
| **S1** | Math + gate | Formula is GTK-free and testable without widgets | T1–T20; `cargo test` those modules; Domain B on new Rust |
| **S2** | IR lines | Adapters need a stable 1-based line that matches the Editor buffer | T21–T27 |
| **S3** | Dual-pane apply | Product behavior; needs S1+S2 | T28–T40; Split wheel follows headings at 20% |
| **S4** | Ends + caret | Magnet/caret are apply-path polish on a working S3 | T41–T45 |
| **S5** | Index | Consumes `current_heading` from the same sample | T46–T53 |

Defer per-phase implementation detail until that phase is `active` on the board.

Body cites: prefer repo-root `kit/…` (or product L4) so they survive archive. Keep `related:` and the Board line relative.

### Active phase brief

Fill **only** the phase that is `active` on the board, plus the next `open` if needed to start it.

### S3

| Field | Value |
|-------|--------|
| **Current state** | `ScrollAnchor` / `ScrollGate` compile (S1). Headings have 1-based `line` (S2). Split panes still scroll independently. No `scroll-sync` GSettings key. |
| **Issue** | Formula and lines are unused; Editor and Viewer do not share a cue. |
| **Fix** | Wire Split-only apply: GSettings `scroll-sync` default on; Editor `heading_points` from `iter_location`; Viewer from widget bounds keyed by `line`; `ScrollGate` 16ms; `last_anchor` skip; Viewer Y cache until rebuild/theme/resize; echo lock; ignore next two Viewer events. T28–T40. New leaves `editor_scroll.rs` / `preview_scroll.rs`. `editor.rs` wire-only. |
| **Allow** | `src/worktree/editor.rs` (wire) · `editor_scroll.rs` · `preview_scroll.rs` · `md_preview.rs` · `editor_tests.rs` · `src/app/settings.rs` · `src/app/preferences.rs` · `data/io.github.gitmanager.GitManager.gschema.xml` · `src/worktree/README.md` · src-map · authority map · CLI-GUIDE · CHANGELOG · `docs/WORKBOARD.md` · `docs/plan/md-v3/` |
| **Deny** | Index UI · caret 200ms window (S4) · WebKit · History preview · `docs/gnome-app-wrapper/` |
| **Exit** | T28–T40 pass; Split wheel follows headings at 20%; declared Rust gates; board S3 `done` + SHA; S4 `active` |

---

## 7. Verification

Declared inventory only ([kit/RULES.md](../../../kit/RULES.md) verification table). Do not invent `meson test` as Domain A/B.

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Docs author checklist; links resolve; last citations remain |
| S1–S5 | `cargo fmt --check`; kit clippy (`-D correctness,suspicious,style -A complexity`); `cargo test --all-targets` (**not** Domain A/B); `cargo audit`; named T-IDs in that phase; directory-index if new files; certify pre/post pair when recipes run on product compile |
| S2+ | Markdown IR tests still omit HTML |
| S3+ | `include_str` oracles still assert no `webkit` on the markdown path |
| Every phase ship | `docs/WORKBOARD.md` status + SHA in the **same change set**; L4 + CHANGELOG when behavior/contracts change |

Python Nautilus gates apply **only** if `src/nautilus/` is edited (not in this program’s allow lists).

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S0 | Workspace indexes only (`docs/WORKBOARD.md`, `docs/README.md`, `docs/plan/README.md`) — not product CHANGELOG |
| S1 | Authority map + src-map + `src/worktree/README.md` (new leaves). No public verb yet |
| S2 | — unless parse contract is user-visible (it is not) |
| S3 | [CLI-GUIDE.md](../../../CLI-GUIDE.md) (Split + Preferences Synchronize scrolling) · [CHANGELOG.md](../../../CHANGELOG.md) · schema comments · optional PLAN-CONCEPT one line · `data/git-mgr.1` if the man page lists in-app verbs |
| S4 | CHANGELOG (caret / magnet) if user-visible |
| S5 | CLI-GUIDE (Index, Ctrl+I) · CHANGELOG · PLAN-CONCEPT layout sketch · chrome shortcuts · `show-index` schema |

Promote durable promises to L4; do not leave the only contract in this annex ([contracts](../../../kit/rules/contracts.md)).

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Porting WebKit `data-line` mentally onto widgets and drifting Y | Document coords only: Editor `iter_location`, Viewer `compute_bounds(md_box)`; T4 round-trip on fixtures |
| YAML front matter shifts heading lines vs the Editor buffer | S2 T24: add FM offset; never use `rest`-relative lines at runtime |
| Echo loops (Editor sets Viewer sets Editor) | `scroll_lock` + ignore next two Viewer events; T36–T37 |
| `heading_points` on every wheel pulse janks GTK | `ScrollGate` 16ms; T14–T16, T38 |
| Tools overlay looks like Split but Editor is tucked | Mode matrix: sync off; T30 |
| Magnet feels like the heading cue is lost at mid-doc | `y_at` ignores `p` (T9, T42); magnet only in `apply_scroll` |
| Index list scroll moves the document | T49; follow is selection-only |
| Full-file rewrite of `editor.rs` | Continuity: new leaves; wire-only diffs |
| Shipping JS “for the concept” | T20, T39; SECURITY forbids WebKit |
| Sibling `Markdown Syntax` expected | Non-goal; same modules remain reusable |

Rollback: revert the phase commit. Formula (S1) has no runtime callers until S3.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | S2 heading lines; S3 brief filled (2026-09-11) |
| 1.0.1 | S1 formula leaves; S2 brief filled (2026-09-11) |
| 1.0.0 | Open annex: native map, QA T1–T53, phases S0–S5 (2026-09-11) |
