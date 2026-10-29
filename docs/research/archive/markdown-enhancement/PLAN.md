---
title: "Markdown enhancement plan"
description: "Order of operations for a Rust-only markdown renderer in src/markdown/, editor marks and lists, repository hyperlinks, and operating-system print."
version: "0.1.4"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - WORKBOARD.md
  - docs/plan/README.md
  - ../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md
  - ../../README.md
  - ../../../../SECURITY.md
last_updated: "2026-10-20"
---

# Markdown enhancement plan

Order of operations for a Rust-only markdown renderer in `src/markdown/`, editor marks and lists, repository hyperlinks, and operating-system print.

**Summary.** Keep the Files preview on `pulldown-cmark` 0.10 and GTK widgets. Pure markdown code lives in `src/markdown/`. Add editor commands that rewrite the source buffer, then teach the same intermediate form the syntax those commands write. Print walks that form into the operating-system print dialog. Website drawing engines stay labeled source fences.

**Version:** 0.1.4  
**Location:** `docs/research/archive/markdown-enhancement/PLAN.md`  
**Related:** [WORKBOARD](WORKBOARD.md) · [phase briefs](docs/plan/README.md) · [parametric catalog](../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md) · [docs/research/](../../README.md) · [SECURITY.md](../../../../SECURITY.md)

---

## Mission

Give the Files markdown surface a faster editing loop and a wider Rust render set:

- Italic and bold are asterisks only, toggled from the caret span or from a selection.
- Lists continue on Enter and drop one indent level in place. Tab inserts two spaces in app-owned text.
- The preview gains task lists, footnotes, and the five alerts. Tables and strikethrough stay. The color engine stays.
- Hyperlinks are inserted as Markdown. In-repository targets are relative to the open repository. A click always asks before it follows an address that leaves the file.
- Print uses the same intermediate form and the operating-system dialog. **Ctrl+P** is reserved for that dialog.

## Non-goals

- Replacing `pulldown-cmark` 0.10, or floating it to 0.13.
- A WebKit, Mermaid, MathJax, map, or STL runtime.
- Changing the preview color engine.
- Running an executable, script, or repository hook from a Markdown click.
- Rewriting links that are already in a file when this work starts.
- A heading anchor on another file (`../Guide.md#install`) in the first hyperlink slice.
- Shift+Tab as the way out of a list. Exit is Enter on an empty marker.
- A fourth directory under `src/markdown/`.
- A separate Cargo crate, or a `crates/` tree, before another application consumes this segment.
- Ctrl+click to open a link in the other of two side-by-side files. That is `duo-link`, the last phase of `markdown-enhance-v2`.

## Current base

| Fact | Where it stands |
|------|-----------------|
| Parser | `pulldown-cmark` 0.10, `default-features = false`, Debian 13 pin in `Cargo.toml` |
| Enabled syntax | Tables and strikethrough (`src/preview/markdown.rs`) |
| Present and switched off | Task lists, footnotes, smart punctuation |
| Paint | GTK widgets from a GTK-free intermediate form. Tests forbid WebKit |
| Heading slugs | GitHub style in `heading_slug` / `unique_heading_slug` (`Hello World` → `hello-world`, a repeat → `hello-world-1`) |
| Index | **Ctrl+M** toggles the heading Index in Viewer and Split. Hidden in Editor. While Versions is open, **Ctrl+M** opens Commit message. Tooltip **Markdown Map (Ctrl+M)** |
| Worklist | **Ctrl+E**. Tooltip **Edited-files List (Ctrl+E)**. While Versions is open, **Ctrl+E** opens the commit list |
| Marks | **Ctrl+I** italic and **Ctrl+B** bold in the Files editor. Shipped in `589b41fc` |
| Link click | `SECURITY.md` 0.1.149: a file in this repository opens in the app. A link outside it shows the address and waits for Open. A script or file link is copy-only |
| Parametric catalog | [markdown-syntax-parametric-research.md](../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md), measured 2026-10-20. Reference only |

## Decisions

| Rule | Detail |
|------|--------|
| Performance first | A mark or list command edits the caret paragraph. Preview reparse stays off the keystroke. Print is its own pass |
| One undo step | Each mark, list, insert, and link command is one buffer edit |
| Italic | `*text*` only. Underscores are left as typed characters |
| Bold | `**text**` only |
| Both | `***text***`. Removing italic leaves `**text**`. Removing bold leaves `*text*` |
| Caret | Toggles the span that contains the caret |
| Selection | Required to change more than one span. If the whole selection already has that mark, the mark comes off. Otherwise one pair wraps the selection and same-kind markers inside it are removed |
| Empty caret | Inserts `*italic*` or `**bold**` with the placeholder word |
| Code | A caret or selection inside inline code or a fence is left unchanged |
| Chords | **Ctrl+I** italic. **Ctrl+B** bold. **Ctrl+E** Worklist, tooltip **Edited-files List (Ctrl+E)**. **Ctrl+M** heading Index, tooltip **Markdown Map (Ctrl+M)**. **Ctrl+P** stays free for print |
| Versions | **Ctrl+M** opens Commit message. **Ctrl+E** opens the commit list |
| Tab | Two spaces in text buffers the app owns. The Tools terminal still receives Tab for the shell |
| List indent | A child list is two spaces beyond its parent. The renderer treats that gap as a nest when the parent marker is wider than two columns, as with `10.` |
| Enter in a list | A filled item gains the next marker at the same indent. An empty marker drops one level and the cursor stays on that line. A plain line then grows blank lines as it does today |
| Numbers | The first marker wins. `3.` continues `4.`, `5.` |
| First render additions | Task lists, footnotes, and `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`, `[!CAUTION]` |
| Isolated fences | `mermaid`, `geojson`, `topojson`, `stl`, and math stay labeled source. They print as that source |
| In-file link | `[label](#slug)`. A selection is the label. With no selection the heading text is the label. The Markdown Map picks the heading |
| Repository link | Relative to the file being edited. The root is the open repository. A drop from the Files tab fills the name and that relative path. A folder link expands that folder in the Files tab |
| Outside drop | The user is told the link may break if the repository moves. They can keep a full filesystem path, or copy the file into `docs/import/` (created on first use) and link the copy. A name already there gains `-2`, then `-3` |
| Hover | A link looks normal until hover. `http://`, `https://`, and an executable then use the caution color and a tooltip |
| Click | The dialog shows the full target. Copy is always offered. Open for a website is explicit. An executable is copied or opened in the editor. It is not run |
| Other schemes | The dialog runs before any follow. `mailto:` may Open after the user confirms. `javascript:`, `data:`, `file:`, and a network share stay copy-only until a later review allows Open |

## Architecture

| Concern | Owner in the product | This plan |
|---------|----------------------|-----------|
| Parse and intermediate form | `src/markdown/` after p1 starts | `pulldown-cmark` 0.10 plus a Rust pass for alerts and for a two-space nest. `src/preview/markdown.rs` re-exports that module |
| Paint and color | Existing preview widgets and theme tokens | Unchanged tokens. New blocks use widgets already in that paint path. GTK stays out of `src/markdown/` |
| Editor commands | Files source buffer calls `src/markdown/` | String edits for marks, lists, and link targets live in the segment. Shortcuts and the popup stay in the app |
| Heading list | Existing Index | Same list, new chord, and a paste action for an in-file link |
| Path jail and click trust | `SECURITY.md` | Insert rules live here. The click dialog extends the 0.1.149 row when the behavior lands |
| Print | Operating-system dialog | A walk of the intermediate form. No PDF crate. The dialog stays in the app |

## Placement

Portable markdown code lives in `src/markdown/`. Every phase follows this cut. The shape is `src/<segment>/<module>` from [files.md](../../../../kit/rules/files.md). Line budgets are the diagnostic in [code-density.md](../../../../kit/rules/code-density.md).

### Segment

The segment noun is `markdown`. A leaf is a noun one layer down, such as `syntax.rs`, `marks.rs`, `lists.rs`, and `links.rs`. A verb is a function inside that file. There is no `src/markdown/<folder>/` layer. Procedure scripts stay in `src/build/`.

This folder is the shared code. It is not a new crate and it does not move under `crates/`. A crate waits until another application is a real consumer.

### Cut

`src/markdown/` compiles with no GTK, VTE, or git2, and with no `#[cfg(unix)]`.

| In `src/markdown/` | In this application |
|--------------------|---------------------|
| Parse, intermediate form, heading slugs | Preview widgets and theme tokens |
| Alerts and the two-space nest rule | Chords, Index, Worklist, Versions |
| String edits for marks, lists, and link targets | Files drag-drop, the `docs/import/` copy, the click dialog |
| A relative link from three strings: repository root, current file, target | The print dialog |

A relative link from that function uses `/`. An operating-system path separator does not appear in the Markdown target.

### When

New pure functions are born in `src/markdown/` starting with p0. At the start of p1, `src/preview/markdown.rs` moves into that segment, and the preview file re-exports it so paint call sites stay put for that commit. Leaving the intermediate form in `src/preview/` until the end would keep the portable code outside the segment for the whole program. Moving every `md_*.rs` file before p0 would rename a continuity-protected surface with no behavior change. Paint, Index, and link-review widgets stay in `src/worktree/` and `src/preview/`.

### Budgets

One job per module, stated on the first `//!` line. The density report lists a product file over 800 lines and a test file over 1,500. The hard lines are 1,500 and 2,500. The report exits 0. A file is not split only to get under 800. A file is split when it has a second job.

## Stages

| Stage | Focus | Outcome |
|-------|--------|---------|
| 0 | Chords and marks | Italic, bold, and the `***text***` map, with the string edits born in `src/markdown/`. Index and Worklist move. Versions follows those chords |
| 1 | Renderer | Move the intermediate form into `src/markdown/` first. Then task lists, footnotes, five alerts, labeled isolated fences, and two-space nests. Color engine unchanged |
| 2 | Lists and Tab | Enter continuation and in-place demotion. Tab inserts two spaces in app-owned text |
| 3 | Insert templates | Right-click or popup inserts a table, bullet list, or numbered list at the caret. A selection keeps the mark commands |
| 4 | Hyperlinks | In-file, repository, and web insert. Drag-drop. Hover caution. Click dialog |
| 5 | Print | **Ctrl+P** opens the operating-system dialog from the same intermediate form |

Stages run in this order. Stage 1 lands before stage 2 so a two-space nest and a task marker preview as the editor writes them. Stage 0 lands before stage 4 so Markdown Map already has **Ctrl+M**.

## Verification notes

- A mark or list command does not reparse the file on the keystroke.
- **Ctrl+M** is bound as Control plus the letter M. Enter still inserts a newline. On some stacks Control-M is the same signal as Return, so the bind has to be checked on device.
- The Tools terminal still receives Tab.
- `Cargo.toml` still pins `pulldown-cmark` 0.10 and still does not name WebKit. `src/markdown/` does not name GTK, VTE, or git2, and it has no `#[cfg(unix)]`.
- A relative link written by `src/markdown/` uses `/`.
- A click on `https://`, `javascript:`, and a `+x` file each shows the full target and does not fetch or run it.
- Print of a `mermaid` fence shows the source and the fence label.

## Related

- [WORKBOARD.md](WORKBOARD.md) tracks phase status.
- [docs/plan/](docs/plan/README.md) holds the phase briefs.
- [markdown-syntax-parametric-research.md](../../../../plan/product-road/files-search-v1/markdown-syntax-parametric-research.md) holds the light-theme sizes and colors.
