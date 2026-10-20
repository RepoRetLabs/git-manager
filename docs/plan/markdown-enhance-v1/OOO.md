---
title: "markdown-enhance-v1 — order of operations"
description: "Owns the markdown-enhance order, the file map, and the md-marks brief. Open while markdown-enhance-v1 is the workboard program."
version: "1.0.1"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../research/markdown-enhancement/PLAN.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/code-density.md
last_updated: "2026-10-20"
---

# Markdown enhance — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Decisions:** [research PLAN.md](../../research/markdown-enhancement/PLAN.md)  
**Placement:** [files.md](../../../kit/rules/files.md) · [code-density.md](../../../kit/rules/code-density.md)

---

## 1. Goals and non-goals

### Goals

| ID | Goal |
|----|------|
| G1 | Asterisk italic and bold toggle from the caret span or a selection, including `***text***`. |
| G2 | **Ctrl+I** and **Ctrl+B** become those marks. **Ctrl+E** is the Edited-files List. **Ctrl+M** is the Markdown Map. Versions follows those two chords. |
| G3 | The preview, still on `pulldown-cmark` 0.10 and GTK widgets, gains task lists, footnotes, five alerts, and a two-space nest. Web drawing engines stay labeled source. |
| G4 | Enter continues a list and drops one level in place. Tab inserts two spaces in app-owned text. The Tools terminal still receives Tab. |
| G5 | A caret insert starts a list or a table. A selection keeps the mark commands. |
| G6 | In-file, repository-relative, and web links insert as Markdown. A click shows the full target before it leaves the file. |
| G7 | **Ctrl+P** prints from the same intermediate form through the operating-system dialog. |

### Non-goals

| Item | Why |
|------|-----|
| Float `pulldown-cmark` past 0.10, or add WebKit | Debian pin and the existing preview tests |
| Draw Mermaid, maps, STL, or math | No browser runtime in this program |
| A fourth directory under `src/markdown/`, or a new crate | [files.md](../../../kit/rules/files.md). A crate waits for a second application |
| Split `editor.rs` or `md_preview.rs` to get under 800 lines | One job may stay over the soft budget. `density.py` exits 0 |
| Move every `md_*.rs` file before `md-marks` | Paint and Index stay put. The intermediate form moves at the start of `md-render` |
| Preview task checkbox writes the buffer | `md-render` paints `- [ ]` and `- [x]`. A click-to-toggle waits on a later decision |
| `duo-link` | Ctrl+click into the other of two files waits until `md-links` has shipped |
| Display soak or a commit during registration | Ship those with the phase that changes behavior |

### Invariants

```text
src/markdown/ has no gtk, gio, adw, vte, or git2, and no #[cfg(unix)].
Relative link text from that segment uses /.
A mark or list command edits the caret paragraph and is one undo step.
Preview reparse stays off the keystroke. Print is its own pass.
Enter still inserts a newline when Ctrl+M is bound.
The Tools terminal still receives Tab.
```

---

## 2. Order

`md-marks` is active. `md-render` starts by moving `src/preview/markdown.rs` into `src/markdown/` and leaving a re-export. `md-lists` waits on that preview. `md-insert` waits on list continuation. `md-links` waits on **Ctrl+M**. `md-print` waits on the intermediate form from `md-render`.

| ID | Work | Status | Allow until the phase is active |
|----|------|--------|----------------------------------|
| `md-marks` | Chords and asterisk marks | `done` `589b41fc` | Brief below. Shipped. |
| `md-render` | Move the intermediate form, then task lists, footnotes, alerts, labeled fences, two-space nests | `active` | `src/markdown/`, `src/preview/markdown.rs` as a re-export, `src/preview/markdown_tests.rs`, `Cargo.toml` pin check. No paint rewrite in `md_preview.rs` beyond a new widget call |
| `md-lists` | Enter continuation and in-place demotion. Tab is two spaces outside the Tools terminal | `open` | `src/markdown/lists.rs`, a surgical hook in `src/worktree/editor.rs`, `src/tools/terminal.rs` only to prove Tab still reaches the shell |
| `md-insert` | Caret inserts for a list or a table. Selection menu calls `md-marks` | `open` | `src/markdown/` insert helpers, the Files text menu. No second mark implementation |
| `md-links` | In-file, repository, and web links. Drag-drop. Hover caution. Click dialog | `open` | `src/markdown/links.rs`, Index paste, Files drop, `SECURITY.md` in the same ship as the dialog |
| `md-print` | **Ctrl+P** walks the intermediate form into the GTK print dialog | `open` | Print sink beside the preview. No PDF crate. `CLI-GUIDE.md` when the chord works |

Parked, not rows on the active table: a heading on another file, a Rust math crate, diagram drawing, Open for `javascript:` / `data:` / `file:` / a network share, rewriting links already in a file, and `duo-link`.

---

## 3. File map

| Path | Role in this program |
|------|----------------------|
| `src/markdown/` | New segment. Noun leaves: `marks.rs`, then `syntax.rs`, `lists.rs`, `links.rs`. `mod.rs` is the segment face. README in the same change as the first file |
| `src/main.rs` | `mod markdown` and the accel table |
| `src/preview/markdown.rs` | Stays the call-site module until `md-render`, then a re-export |
| `src/preview/markdown_tests.rs` | Render oracles. Do not split |
| `src/worktree/md_preview.rs` | Paint only. Surgical widget hook in `md-render`. Do not split |
| `src/worktree/md_index.rs` | Markdown Map. Chord moves in `md-marks`. Paste in `md-links` |
| `src/worktree/editor.rs` | One key hook per phase that edits the buffer. Do not split |
| `src/app/window/sidebar.rs` | Versions reuse of **Ctrl+M** and **Ctrl+E** |
| `src/app/chrome.rs` | Tooltips **Edited-files List (Ctrl+E)** and **Markdown Map (Ctrl+M)** |
| `src/tools/terminal.rs` | Tab stays with the shell |
| `CLI-GUIDE.md`, `CHANGELOG.md` | Same change set as the shortcut or click that ships |
| `SECURITY.md` | Same change set as the `md-links` dialog |
| `src/README.md` | Segment row when `src/markdown/` is created |

---

## 4. Active brief — `md-marks`

### Current state

**Ctrl+I** toggles the heading Index and, while Versions is open, Commit message. **Ctrl+B** toggles Worklist and, while Versions is open, the commit list. Both accels are set in `src/main.rs`. The preview already paints `*text*` and `**text**`. There is no `src/markdown/` segment. Italic and bold are typed by hand.

### Issue

The mark chords are occupied, and the editor cannot add or remove a mark from the caret span.

### Fix

Add `src/markdown/marks.rs` with a pure toggle. The caret changes only its span. A selection is required for more than one span. Both marks are `***text***`. A caret on plain text inserts `*italic*` or `**bold**`. A caret or selection inside inline code or a fence is unchanged. One undo step. No full-file parse.

Bind **Ctrl+I** to italic and **Ctrl+B** to bold. Bind **Ctrl+M** to Index and **Ctrl+E** to Worklist. While Versions is open, **Ctrl+M** opens Commit message and **Ctrl+E** opens the commit list. Tooltips use the names above.

### Allow

- `src/markdown/mod.rs`, `src/markdown/marks.rs`, `src/markdown/marks_tests.rs`, `src/markdown/README.md`
- `src/main.rs` for `mod markdown` and the four accels
- `src/README.md` for the segment row
- `src/app/window/sidebar.rs` for the Versions chord swap
- `src/app/chrome.rs` for the two tooltips
- A surgical key hook in `src/worktree/editor.rs` that calls `markdown::marks`
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

### Deny

- Parser options, preview paint, list Enter, Tab, inserts, links, and print
- GTK, VTE, or git2 inside `src/markdown/`
- A new crate or a folder under `src/markdown/`
- Splitting `editor.rs`
- Moving `src/preview/markdown.rs` in this phase

### Exit

- The caret map in the research plan holds in `marks_tests`: plain, italic, bold, and `***text***`, including peel-one-mark
- A selection across two italic words becomes one span. A second italic command clears it
- Enter still inserts a newline after **Ctrl+M** is bound
- Worklist opens on **Ctrl+E**. Index opens on **Ctrl+M**. Versions follows those chords
- `cargo fmt --check`, kit clippy, and `cargo test --all-targets` for this change. `cargo audit` stays the declared Domain A gate and is not required to prove the toggle

---

## 5. What stays where it is

`src/preview/markdown.rs` still owns the intermediate form until `md-render`. `src/worktree/md_preview.rs` still paints it. The color engine is unchanged. `duo-motion-v1` is in the tree and waits on review. It is not this program.
