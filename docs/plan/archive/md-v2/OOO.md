---
title: "md-v2 — order of operations"
description: Owns evaluation, visual mapping from Markdown Editor, QA contracts, and the order of operations for native GTK markdown Preview typography, GFM pipe tables, and fenced-code chrome (no WebKit). QA through T80.
version: "1.0.66"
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
  - ../md-v1/OOO.md
last_updated: "2026-09-08"
---

# md-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — file text is untrusted; WebKit is forbidden.  
**Predecessor:** [md-v1](../archive/md-v1/OOO.md) (Preview/Source, fences, jailed images).  
**Visual reference (sibling, not a crate):** `~/code/markdown-editor` — copy **look**, never HTML, WebKit, `base.css`, or `fence.js`.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current state evaluation](#2-current-state-evaluation)
3. [Visual map from Markdown Editor](#3-visual-map-from-markdown-editor)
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
| G1 | Parse GFM pipe tables into the GTK-free IR (`pulldown-cmark` 0.10 `Options::ENABLE_TABLES`). HTML stays dropped. |
| G2 | Preview headings `#` / `##` / `###` use document sizes plus underlines (H1/H2 stronger, H3 quieter). H4–H6 scale down with no rule. |
| G3 | Inline `` `code` `` is a padded monospace chip (background, radius), not bare Pango `<tt>`. |
| G4 | Fenced code is a rounded pre panel: preserve lines (`WrapMode::None`), horizontal scroll, compact leading, optional language label. |
| G5 | Tables paint as a `gtk::Grid` with header shade, cell padding, and delimiter alignment. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / HTML plan / `base.css` / `fence.js` / mermaid / KaTeX | [SECURITY.md](../../../SECURITY.md); workspace forbids WebKit |
| Wrap fence toolbar | Wrap stays off; Copy is a native GTK header control (T28) |
| GFM task lists, footnotes, autolinks | Not in the reported issues |
| Commits / History Before\|After as markdown | Those panes are diffs |
| Preview Find; desktop handler as viewer | md-v1 invariants |
| Switch parser to comrak, or float pulldown-cmark to 0.13 | Debian 13 pin stays **0.10** |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
No WebKit, Electron, Tauri, or HTML webview.
Preview never writes disk.
`.git` stays jailed; CSS uses named GTK colors (`@` / `alpha` / `color-mix`), never `#hex`.
Ctrl+F stays editor Find (Source buffer).
Do not copy Markdown Editor web sources into this tree.
```

---

## 2. Current state evaluation

md-v1 shipped a native Preview: `pulldown-cmark` 0.10 with **no** extra options, GTK labels for prose, GtkSourceView for fences, jailed `Picture` for local images. That is the right architecture. Paint does not yet match CommonMark/GitHub document expectations that the sibling Markdown Editor already shows.

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| No table render | `Parser::new` (CommonMark only); `Tag::Table` skipped | GFM tables never enter the IR | **S1** then **S3** |
| Headers inconsistent; no underlines for `#` `##` `###` | Adwaita `title-1` / `title-2` / `title-3` / `heading` | Window-title classes; no `border-bottom`; no document scale | **S2** |
| Inline backticks look poor | Pango `<tt>…</tt>` in one markup Label | No background, padding, radius, or code foreground | **S2** |
| Fenced code not industry-standard | `WrapMode::Char`, 8px pad, no radius, no language label | Char wrap splits tokens; missing pre-panel chrome | **S3** |

### Architecture facts (this repo)

| Fact | Detail |
|------|--------|
| Parse | `crates/app/src/markdown.rs` — `Parser::new(src)`; HTML events omitted |
| Paint | `editor.rs` `fill_markdown_preview` → `md_block_widget` |
| Headings | `md_text_label` + Adwaita title classes |
| Inlines | Single Label `set_markup`; images already split out of that run |
| Fences | Read-only GtkSourceView, `guess_language` on `snippet.{lang}`, class `repo-md-code` |
| CSS | `data/theme-selector.css` — `.repo-md`, `.repo-md-quote`, `.repo-md-code` only |
| Pin | Workspace `pulldown-cmark = { version = "0.10", default-features = false }` |

### Sibling facts (reference only)

Markdown Editor paints a WebKit Viewer from comrak HTML + `data/preview/base.css` + Adwaita `--md-*` tokens. **Do not import that stack.** The useful contract is the **look**: document type (shade, not Primer cards), H1/H2 rules, quieter H3 rule, inline code chip, rounded fence, rounded table grid, named theme colors.

`pulldown-cmark` 0.10 GFM tables: a **leading `\|`** is required to interrupt a paragraph (`firstpass.rs`). Pipeless pipe-rows at block start may still be tables. That is a crate fact, not a reason to switch parsers.

---

## 3. Visual map from Markdown Editor

Extrapolate **font, formatting, and visualization**. Re-implement with widgets + `theme-selector.css`. Never paste HTML/CSS/JS.

| Sibling visual | Native mapping | Not |
|----------------|----------------|-----|
| `h1`/`h2`: weight 600, line-height 1.3, 1.6em / 1.3em, `border-bottom` 1px `--md-border`, pad-bottom 0.35em, margin 1.35em / 0.45em | Classes `.repo-md-h1` / `.repo-md-h2`; `border-bottom: 1px solid @borders` | Adwaita `title-*` |
| `h3`: 1.12em, quieter rule (8% ink), pad-bottom 0.28em, same margins | `.repo-md-h3`; `border-bottom: 1px solid alpha(@theme_fg_color, 0.08)` | Same underline as H1 |
| `h4`–`h6`: 1em / 0.83em / 0.67em, no rule, same margins | `.repo-md-h4` … `.repo-md-h6`; no border | Underlines on H4+ |
| First heading in the Viewer: `margin-top: 0` | `.repo-md > .repo-md-h*:first-child` | Extra gap above the first title |
| Body leading 1.6; block margin ~0.9em; 46rem column, 12px pad, centered | `.repo-md` `max-width: 46rem` + `padding: 12px`; `adw::Clamp` 46×11pt; inherit document font; `.repo-md > *` 0.9em (GTK does not collapse) | Hardcoded Cantarell; `#hex` paper |
| Inline `code`: `--md-code-bg` 7% ink (`#ededee` / `#2d2d30`), pad, mono, `--md-code-fg` Adwaita orange (`#c64600` light / `#ffa348` dark) | Pango `font_family="Monospace"` span; 7% chip on `view_bg`; scheme orange_5 / dark `def:statement`; `&#160;` keeps spaces | Pango `<tt>` only; `#hex` CSS |
| Fence: radius 10px, `--md-code-bg`, `overflow: auto`, lang overlay | GtkSourceView `WrapMode::None` in a horizontal `ScrolledWindow`; paper/radius/pad on the SourceView (`.repo-md-code`); Label `.repo-md-code-lang` when info-string present; header Copy icon flashes Copied | Nested paper group around the view; `WrapMode::Char`; Wrap buttons; `fence.js` |
| Fence text: `--md-mono-family`, 0.9em, line-height 1.25; tokens from Editor scheme (`def:*` / Adwaita `md-syn-*` colors) | `.repo-md-code-view` type; `highlight_syntax` + `bind_sourceview_scheme`; no CSS `color` | syntect; `md-syn-*` HTML spans; `#hex` CSS |
| Strip one trailing newline on fence paint | Trim at paint, not in the IR | Changing `collect_text` for other blocks |
| Table: 8px radius, 1px `@borders`, header 6% ink, cell pad 0.4rem 0.75rem, `:` alignment | `gtk::Grid` `.repo-md-table`; `.repo-md-th` / `.repo-md-td`; `xalign` from `MdAlign` | HTML `<table>`; nested blocks in cells |
| Quote 3px start border at 18% ink, dim ink, 1rem pad, 0.9em gap | `.repo-md-quote`; `alpha(@theme_fg_color, 0.18)` bar; dim labels 0.55; no `color` on the box | Fence-flattening page `color` |
| `*em*` / `**strong**` same size and ink; `~~strike~~` strike + dim | Pango `<i>` / `<b>` / `strikethrough`; dim 0.44 light / 0.55 dark | A second font size |
| Links: accent, no underline, underline on hover | `.repo-md label link` `@accent_color`; `text-decoration: none` / `:hover` underline | Always-on underline |
| Lists: 0.9em block, 1.4em indent, 0.2em between items | `.repo-md-list` / `.repo-md-li` / `.repo-md-list-mark` | HTML `padding-inline-start` copy |
| Thematic break: 1px `--md-border`, 1.6em above/below | `.repo-md-hr`; `@borders`; next sibling `margin-top: 0` | Default Adwaita separator only |
| Jailed local images | Already S3 md-v1 | Remote `Picture` |
| `[text](#id)` / `[text](./a.md)` clickable | In-flow `<a href>` + `activate-link`; GitHub-style slugs; jailed worktree open | WebKit navigation; wiki `[[links]]` |
| YAML front matter: line-1 `---` … `---`; delimiters as hr; unboxed wrapping YAML | `MdBlock::FrontMatter`; GtkSourceView `yaml`; `.repo-md-fm-hr` / `.repo-md-yaml` | Fence chrome; Copy; parse YAML as Markdown |

**Inline split:** paragraphs with `MdInline::Code` split like images already do (`md_inlines_widget`): text runs stay markup Labels; each Code is its own chip Label. gtk4 0.11 has no `WrapBox`; wrap at run boundaries.

---

## 4. QA contracts

Each ID is a named test in the same phase change set. No coverage percent is declared; do not invent one. Fixtures are in-test strings.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `parse_markdown` uses `Parser::new_ext` with `ENABLE_TABLES` and `ENABLE_STRIKETHROUGH` | S1 | unit (`include_str`) |
| T2 | `\| A \| B \| C \|` + delimiter + body → `MdBlock::Table` with 3 columns, 1 body row | S1 | unit |
| T3 | Delimiter `\|:---\|:---:\|---:\|` → left, center, right | S1 | unit |
| T4 | Header/body cells keep strong and inline code | S1 | unit |
| T5 | Pipeless `a \| b` after a paragraph does not interrupt (0.10); no `MdBlock::Table` | S1 | unit |
| T6 | HTML blocks/inlines still absent from the IR | S1 | unit |
| T7 | ATX headings and fenced ` ```rust ` still parse (regression) | S1 | unit |
| T8 | Prod `markdown.rs` + Cargo pin `pulldown-cmark` 0.10; neither names `webkit` | S1 | unit (`include_str`) |
| T9 | Heading widgets use `repo-md-h1` / `h2` / `h3`; markdown path does not rely on `title-1` | S2 | unit (`include_str`) |
| T10 | CSS `border-bottom` on `.repo-md-h1`–`h3`; pad-bottom 0.35em / 0.28em; heading margin 1.35em / 0.45em; first heading `margin-top: 0`; H5 0.83em H6 0.67em | S2 | unit (`include_str`) |
| T11 | Inline code uses class `repo-md-code-inline` (not only `<tt>`) | S2 | unit (`include_str`) |
| T12 | Inline code chip uses Adwaita orange_5/orange_2 (`#c64600` / `#ffa348`) / scheme styles; 7% ink mix; no `.repo-md-code-inline` CSS | S2 | unit (`include_str`) |
| T13 | New `.repo-md*` rules use `@` / `alpha` / `color-mix` only | S2 | unit (`include_str`) |
| T14 | Preview / toggle still does not call `write_file` | S2 | unit (`include_str`) |
| T15 | Fence view sets `WrapMode::None` (not `Char`) | S3 | unit (`include_str`) |
| T16 | `.repo-md-code` has `border-radius`; language label class when info-string present | S3 | unit (`include_str`) |
| T17 | `MdBlock::Table` paints `gtk::Grid` | S3 | unit (`include_str`) |
| T18 | Header cells use `.repo-md-th`; body `.repo-md-td` | S3 | unit (`include_str`) |
| T19 | `MdAlign` maps to `xalign` (0.0 / 0.5 / 1.0) | S3 | unit (`include_str` or unit) |
| T20 | Table CSS has no `#` hex; image jail / no remote `Picture` unchanged | S3 | unit (`include_str`) |
| T21 | Table grid fills the preview; cells hexpand so text wraps at the column edge; no last-row ScrolledWindow stretch | polish | unit (`include_str`) |
| T25 | Fence group fill matches SourceView `text` paper; language header CSS unchanged | polish | unit (`include_str`) |
| T27 | `.repo-md-fence` (header group) `border` matches its `background-color`; language label has no border | polish | unit (`include_str`) |
| T28 | Fence header Copy icon (`edit-copy-symbolic`) copies fence text and flashes Copied; no WebKit | polish | unit (`include_str`) |
| T29 | Fence syntax maps info-string to GtkSourceView language id / glob like Source (`highlight_syntax`) | polish | unit (`include_str`) |
| T30 | `.repo-md` does not set `color` (would flatten SourceView tags); common fence langs resolve including `bash`→`sh` | polish | unit |
| T31 | Table column CSS uses `border-right` (GTK ignores `border-inline-end`); last column/row drop the inner edge | polish | unit (`include_str`) |
| T32 | Inline code is `Monospace`; no chip pads; IR keeps authored spaces between backticks | polish | unit |
| T33 | Inline-code markup refreshes on `notify::dark` in place (no Preview rebuild that destroys fences) | polish | unit (`include_str`) |
| T34 | Preview/Source remaps existing fences unless the buffer changed; GtkSourceView is parented before `set_text` and has a height request | polish | unit (`include_str`) |
| T35 | Heading slugs are GitHub-style (`Hello World` → `hello-world`); duplicates get `-1`, `-2` | polish | unit |
| T36 | `#fragment` and `http(s)`/`mailto:` classify; `javascript:` / `file:` denied | polish | unit |
| T37 | Relative / `/root` / `../` file hrefs jail to the worktree; `.git` and escape denied | polish | unit |
| T38 | Preview links are in-flow `<a href>`; `activate-link` handles fragment / worktree / UriLauncher; no `write_file` | polish | unit (`include_str`) |
| T39 | Link click clones RefCell values before nested Preview rebuild / jump; worktree open is idle-deferred | polish | unit (`include_str`) |
| T40 | Closed line-1 `---` … `---` is `FrontMatter`; YAML keys/lists/`# comment` are not headings/lists; Index skips the region; empty pair and BOM match | polish | unit |
| T41 | Unclosed line-1 `---`, mid-document `---`, `----`, and trailing-space `--- ` are not front matter | polish | unit |
| T42 | Front matter paints wrapping YAML (no fence chrome/Copy); delimiter hrs use `@borders` 0.55em; wrap height follows allocated width | polish | unit (`include_str`) |
| T43 | `~~strike~~` is `MdInline::Strikethrough`; parser enables `ENABLE_STRIKETHROUGH`; paint uses Pango strike + dim 0.44/0.55 | polish | unit |
| T44 | Body 1.6 leading, 0.9em block gaps, first-child 0, 46rem column + 12px pad, list 1.4em/0.2em, quote 18% bar, hr 1.6em `@borders` | polish | unit (`include_str`) |
| T45 | Links use `@accent_color`, no underline, underline on hover | polish | unit (`include_str`) |
| T46 | Fence text is `ui-monospace` 0.9em / 1.25 leading; chrome box unchanged; tokens from GtkSourceView scheme (no syntect / `md-syn-*`) | polish | unit (`include_str`) |
| T47 | Fence tokens bind Adwaita / Adwaita-dark; `def:*` mapping table matches Editor `md-syn-*` colors | polish | unit |
| T48 | Opening a file places the insert cursor at the start and resets Source/Preview scroll to the top (fragment jumps still run) | polish | unit (`include_str`) |
| T49 | Preview labels stay selectable but are not focusable, so the first heading is not auto-selected on open | polish | unit (`include_str`) |
| T50 | Fence paper/radius/pad sit on the GtkSourceView; the scroller is not a second rounded group | polish | unit (`include_str`) |
| T51 | File pane Save is `document-save-symbolic`; Discard is `edit-clear-all-symbolic` next to it; both follow dirty/editable | polish | unit (`include_str`) |
| T52 | Markdown header is Viewer/Split/Editor icons (`view-reveal` / `view-dual` / `document-edit`); default Split 50/50; Tools overlay forces Viewer and disables Split | polish | unit (`include_str`) |
| T53 | Tools overlay keeps Viewer static; Split Editor tucks underneath (progress 0 → half, 1 → 0) without insetting the markdown host | polish | unit |
| T54 | Split tuck never freezes wrap (hide, tucked, and slide-back) | polish | unit (`include_str`) |
| T55 | Tools overlay does not switch Editor-only markdown to Viewer | polish | unit (`include_str`) |
| T56 | Markdown Editor-only never freezes wrap during the Tools inset | polish | unit (`include_str`) |
| T57 | Split Tools overlay insets file header chrome so Viewer / Split / Editor stay uncovered | polish | unit (`include_str`) |
| T58 | Tools-from-Split selects Viewer in the header before disabling Split; layout stays the tuck | polish | unit (`include_str`) |
| T59 | Tools-from-Split Editor restacks in front of Viewer; covering_split stays; tuck does not collapse | polish | unit (`include_str`) |
| T60 | Tools-from-Split header chrome uses PreviewSlideLayout inset (same as Editor/Viewer-only); Split host stays full-width | polish | unit (`include_str`) |
| T61 | Closing Tools after covering Split restores Split; Editor-front slides out with the overlay | polish | unit (`include_str`) |
| T62 | Viewer pane (`.md-split-preview`) fills `@view_bg_color`; no `color` on the scroller | polish | unit (`include_str`) |
| T63 | Viewer / Split / Editor is a compact slider (peeks); hover/`md-mode-expanded` fans out | polish | unit (`include_str`) |
| T64 | Mode slider fan-out is centered on a compact sizer overlay (does not reflow left) | polish | unit (`include_str`) |
| T65 | Save is left of the path; hover/`file-actions-expanded` reveals Discard and grows the sizer so the path shifts right | polish | unit (`include_str`) |
| T66 | Compact Save keeps 24px after the icon (`set_margin_end` on the sizer); Discard fan-out requires dirty (`file-actions-dirty`) | polish | unit (`include_str`) |
| T67 | Dirty Save/Discard fan-out uses one `@view_bg_color` chip; Discard is `@error_color` `edit-clear-all-symbolic` | polish | unit (`include_str`) |
| T68 | Save/Discard share the `.md-mode` track; dirty Save is `@accent_color`; Discard is `@destructive_color` `error` | polish | unit (`include_str`) |
| T69 | Discard fan-out grows `.file-actions-sizer` to 72px; button hover/active fills are opaque `@theme_bg_color` | polish | unit (`include_str`) |
| T70 | Save/Discard hover/`file-actions-expanded` chip is opaque `color-mix` + `z-index: 1` so it paints above the path | polish | unit (`include_str`) |
| T71 | Inactive Save hover does not fan Discard or restyle the chip; hover animation requires `file-actions-dirty` | polish | unit (`include_str`) |
| T72 | Dirty Save hover fans Discard via `contains_pointer` + `file-actions-expanded`; compact is not `:not(:hover)` | polish | unit (`include_str`) |
| T73 | Dirty Save **button** `:hover +` Discard opens the slide-out (GTK `:hover` is on the icon, not the chip) | polish | unit (`include_str`) |
| T74 | Dirty Save/Discard **button** enter/leave sets `file-actions-expanded` (chip-only motion misses sensitive buttons) | polish | unit (`include_str`) |
| T75 | File-actions CSS uses GTK `min-width`/`opacity` only (no `max-width`, `overflow`, or `:has()`) | polish | unit (`include_str`) |
| T76 | Buffer `changed` calls `sync_dirty` (typing adds `file-actions-dirty`) | polish | unit (`include_str`) |
| T77 | GTK CssProvider loads the file-actions CSS slice with no parser errors | polish | unit (gtk init) |
| T78 | Discard fan-out does not grow `.file-actions-sizer`; chip PRELIGHT shows Discard over the path | polish | unit (`include_str`) |
| T79 | File header vertical pad is 2px/4px, same as `.repo-tab-bar` | polish | unit (`include_str`) |
| T80 | Viewer/Split/Editor overlay right-aligns to the sizer so Editor is not clipped | polish | unit (`include_str`) |

---

## 5. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `Parser::new` has no GFM flags | S1: `new_ext` + `ENABLE_TABLES`; polish adds `ENABLE_STRIKETHROUGH` |
| `Tag::Table(_)` is skipped today | S1: parse Table / TableHead / TableRow / TableCell |
| Debian pulldown-cmark **0.10.3** | Keep 0.10; a leading `\|` is required to **interrupt** a paragraph. Pipeless pipe-rows at block start may still be tables. |
| gtk4 0.11 has no `WrapBox` | S2: split Labels, wrap at runs |
| Pango markup cannot take CSS classes | S2: Code is a widget, not `<span class>` |
| GtkSourceView `Char` wrap | S3: `None` + horizontal scroll |
| Named GTK colors only (md-v1 T20) | All new CSS uses `@borders` / `@theme_fg_color` / `@warning_color` |
| Tools overlay insets `editor.stack` | Preview stays inside that box |
| File text is untrusted | No HTML passthrough; no remote images |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Parser IR | `crates/app/src/markdown.rs` |
| Preview paint | `crates/app/src/editor.rs` |
| Theme | `data/theme-selector.css` |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/md-v2/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | `markdown.rs` table IR; `ENABLE_TABLES`; T1–T8 | GTK widgets; `editor.rs` paint; WebKit; CHANGELOG user copy; other GFM flags |
| **S2** | Heading classes + underlines; inline code chips; `.repo-md*` CSS; T9–T14; S2 L4 | Table Grid; fence wrap/radius/lang; WebKit; `#hex` |
| **S3** | Fence `None` + radius + lang label; table Grid; T15–T20; S3 L4 | Remote images; Copy/Wrap; Preview Find; mermaid |

---

## 6. Master order of operations

```text
md-v1  Preview/Source, fences, jailed images   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T20
   → board Optional annex; no product Rust
        │
        ▼
S1 GFM table IR (ENABLE_TABLES)
   → T1–T8; G1
        │
        ▼
S2 Heading underlines + inline code chips
   → T9–T14; G2–G3
        │
        ▼
S3 Fence pre-panel + table Grid
   → T15–T20; G4–G5
```

S1 is GTK-free so S3 can paint the same IR. S2 is independent paint and can ship heading/code wins before tables appear.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | md-v1 Preview is labels + Char-wrapped fences; tables dropped |
| **Issue** | Visual mismatch vs expected markdown documents |
| **Fix** | Register evaluation, visual map, T1–T20. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T20 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | `Parser::new`; `Tag::Table` skipped; no `MdBlock::Table` |
| **Issue** | G1 |
| **Fix** | `Parser::new_ext(..., ENABLE_TABLES)`; IR `MdBlock::Table` + `MdAlign`; parse head/body cells as inlines |
| **Allow** | `crates/app/src/markdown.rs`; T1–T8; annex; workboard |
| **Deny** | `editor.rs` / CSS; other `Options` flags; WebKit; user-facing CHANGELOG |
| **Exit** | T1–T8; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | Tables in IR but unpainted; headings `title-*`; code `<tt>` |
| **Issue** | G2–G3 |
| **Fix** | `.repo-md-h1`–`h6` + underlines on H1–H3; split Code to `.repo-md-code-inline` |
| **Allow** | `editor.rs` heading/inline paint; `theme-selector.css`; T9–T14; S2 L4 |
| **Deny** | Table Grid; fence wrap/radius/lang; `#hex`; WebKit |
| **Exit** | T9–T14; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

### S3

S3 is **`done`**. Tracker: [s3.md](./s3.md).

| Field | Value |
|-------|--------|
| **Current state** | Headings/chips done; fences still Char-wrap; tables still IR-only |
| **Issue** | G4–G5 |
| **Fix** | Fence `WrapMode::None` + radius + lang label; `gtk::Grid` for tables |
| **Allow** | Fence chrome; table widgets; CSS; T15–T20; S3 L4 |
| **Deny** | Copy/Wrap; remote images; Preview Find; mermaid |
| **Exit** | T15–T20; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 7. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; no product Rust |
| S1 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| S2–S3 | Same as S1 plus certification pre/post |

Do not declare `meson test` as Domain A/B. Do not add a coverage-percent gate.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S1 | — (IR only; no user-facing copy) |
| S2 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` (heading rules, inline code) |
| S3 | CHANGELOG · `git-mgr(1)` (tables + fence chrome) |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| pulldown-cmark 0.10 table interrupt | T5: pipeless rows after a paragraph stay prose; do not switch to comrak |
| Enabling other GFM flags by accident | S1 deny list: `ENABLE_TABLES` only |
| `#hex` in CSS for code orange | T12/T13/T20: `@warning_color` / `alpha`; no RGB literals |
| Char wrap left on fences | T15: `WrapMode::None` |
| Wide tables overflow the pane | Cells wrap at the allocated column width; Preview keeps `hscrollbar_policy(Never)` |
| Inline split wraps mid-sentence | Accept run-boundary wrap; do not add WebKit to get CSS `span` |
| Copying sibling `base.css` | Deny; visual map is the contract |

Rollback: revert the phase commit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.66 | T80 mode slider right-aligns on hover (2026-09-08) |
| 1.0.65 | T79 file header pad matches repo tab bar (2026-09-08) |
| 1.0.64 | T78 Discard overlays the path; chip PRELIGHT (2026-09-08) |
| 1.0.63 | T76 typing calls sync_dirty; T77 GTK parses file-actions CSS (2026-09-08) |
| 1.0.62 | T75 file-actions CSS drops invalid max-width/overflow/:has (2026-09-08) |
| 1.0.61 | T74 dirty Save button enter sets file-actions-expanded (2026-09-08) |
| 1.0.60 | T73 dirty Save button hover opens adjacent Discard (2026-09-08) |
| 1.0.59 | T72 dirty Save hover fans Discard via contains_pointer (2026-09-08) |
| 1.0.58 | T71 inactive Save hover does not animate Discard (2026-09-08) |
| 1.0.57 | T70 Save/Discard hover chip paints above the path (2026-09-08) |
| 1.0.56 | T66 compact Save path pad is 24px widget `set_margin_end` (2026-09-08) |
| 1.0.55 | T66 compact Save 20px path pad is widget `set_margin_end` (2026-09-08) |
| 1.0.54 | T66 compact Save keeps 20px path pad after the icon (2026-09-08) |
| 1.0.53 | T66 compact Save keeps 8px path pad after the icon (2026-09-08) |
| 1.0.52 | T69 Discard fan-out shifts the path; opaque Save/Discard hover fills (2026-09-08) |
| 1.0.51 | T68 Save/Discard share Viewer-mode track; accent Save and destructive Discard (2026-09-08) |
| 1.0.50 | T67 unified Save/Discard paper chip; Discard error ink + `edit-clear-all-symbolic` (2026-09-08) |
| 1.0.49 | T66 compact Save pad/gap; Discard hover only when dirty (2026-09-08) |
| 1.0.48 | T65 Save left of path, hover fans out Discard (2026-09-08) |
| 1.0.47 | T64 mode slider fans out from center over the header (2026-09-08) |
| 1.0.46 | T63 compact Viewer / Split / Editor slider fans out on hover (2026-09-08) |
| 1.0.45 | T62 Viewer pane fills document paper so it is not transparent (2026-09-08) |
| 1.0.44 | T61 closing Tools after covering Split restores Split (2026-09-08) |
| 1.0.43 | T60 Tools-from-Split header uses the Editor/Viewer PreviewSlideLayout inset (2026-09-08) |
| 1.0.42 | T60 Tools-from-Split keeps Viewer/Editor mode icons live; header inset tracks overlay clip (2026-09-08) |
| 1.0.41 | T59 Tools-from-Split Editor restacks in front of Viewer without collapsing the tuck (2026-09-08) |
| 1.0.40 | T58 Tools-from-Split selects Viewer in the header without a layout switch (2026-09-08) |
| 1.0.39 | T57 Split Tools inset keeps Viewer / Split / Editor header buttons visible (2026-09-08) |
| 1.0.38 | T56 markdown Editor-only keeps wrap during the Tools inset (2026-09-08) |
| 1.0.37 | T55 Tools overlay keeps Editor-only markdown in Editor (2026-09-08) |
| 1.0.36 | T54 Split tuck keeps wrap at all times (2026-09-08) |
| 1.0.35 | T54 Split tuck keeps wrap; idle Editor once hidden; restore before slide-in (2026-09-08) |
| 1.0.34 | T53 Tools overlay tucks Split Editor under a static Viewer (2026-09-08) |
| 1.0.33 | T52 Viewer / Split / Editor; Tools overlay collapses Split (2026-09-07) |
| 1.0.32 | T51 file pane Save and Discard icons (2026-09-07) |
| 1.0.31 | T50 fence paper/radius/pad on the SourceView, not a nested group (2026-09-07) |
| 1.0.30 | T49 Preview labels are selectable but not auto-focused on open (2026-09-07) |
| 1.0.29 | T48 open file starts at the top of Source/Preview (2026-09-07) |
| 1.0.28 | T46–T47 fence text: 0.9em mono / 1.25 leading; Adwaita scheme tokens (2026-09-07) |
| 1.0.27 | T43–T45 Preview prose: 1.6 leading, 0.9em blocks, 46rem column, strike, lists, quotes, hrs (2026-09-07) |
| 1.0.26 | T40–T42 YAML front matter (line-1 `---` … `---`) (2026-09-07) |
| 1.0.25 | T10 heading type: 1.35em/0.45em, H1–H3 pad 0.35/0.28em, H5/H6 0.83/0.67em (2026-09-07) |
| 1.0.24 | T39 Preview link click does not reborrow RefCell in activate-link (2026-09-07) |
| 1.0.23 | T35–T38 Preview heading and worktree file links (2026-09-07) |
| 1.0.22 | T33/T34 keep GtkSourceView fences across Preview/Source and theme (2026-09-07) |
| 1.0.21 | T34 fenced code keeps height across Preview/Source and theme (2026-09-07) |
| 1.0.20 | T33 Preview inline code follows light/dark (2026-09-07) |
| 1.0.19 | T12/T32 inline code Adwaita orange_5/orange_2; 7% chip (2026-09-07) |
| 1.0.18 | T32 no chip pads; parse keeps authored backtick spaces (2026-09-07) |
| 1.0.17 | T32 skip chip pad on an edge that already has a space (2026-09-07) |
| 1.0.16 | Revert T32 pad-skip / forced `#f8e45c`; restore 1.0.14 paint (2026-09-07) |
| 1.0.14 | T12/T32 inline code Monospace + Adwaita amber (2026-09-07) |
| 1.0.13 | T12/T32 inline code theme ink, luma chip, keep spaces (2026-09-07) |
| 1.0.12 | T10 heading underline gap −25%; 4px extra below the rule (2026-09-07) |
| 1.0.11 | T10 heading underline gap halved; 4px extra above headings (2026-09-07) |
| 1.0.10 | T21/T31 table cells fill columns; wrap at the column edge (2026-09-07) |
| 1.0.9 | T30 `bash` fence flag maps to GtkSourceView `sh` (2026-09-07) |
| 1.0.8 | T30 fence syntax CSS must not flatten SourceView tags (2026-09-07) |
| 1.0.7 | T29 fence syntax uses SourceView language ids (2026-09-07) |
| 1.0.6 | T28 native fence header Copy + Copied flash (2026-09-07) |
| 1.0.5 | T27 header group (`.repo-md-fence`) border matches fill (2026-09-07) |
| 1.0.4 | T25 fence group fill matches code paper; header unchanged (2026-09-07) |
| 1.0.3 | S3 shipped (fence chrome, table Grid); archive next (2026-09-07) |
| 1.0.2 | S2 shipped (heading underlines, inline code chips); S3 next (2026-09-07) |
| 1.0.1 | S1 shipped (GFM table IR); S2 next (2026-09-07) |
| 1.0.0 | S0: evaluation, visual map, T1–T20 (2026-09-07) |
