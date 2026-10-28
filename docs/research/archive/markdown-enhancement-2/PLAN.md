---
title: "Markdown enhancement 2"
description: "Implementation order for the observation log: parser nouns, helper geometry, link helper, picture paths, YAML frontmatter, offscreen print, two-file slides, Ctrl+Click other-pane links, one-to-two pane reuse, and one preview writer."
version: "0.1.10"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - WORKBOARD.md
  - docs/plan/README.md
  - ../markdown-enhancement/LOG.md
  - ../../README.md
last_updated: "2026-10-28"
---

# Markdown enhancement 2

Implementation order for the findings in [LOG.md](../markdown-enhancement/LOG.md). Nothing in that log is dropped. A phase brief repeats the rows it owns.

**Version:** 0.1.9  
**Location:** `docs/research/archive/markdown-enhancement-2/PLAN.md`  
**Related:** [WORKBOARD](WORKBOARD.md) · [phase briefs](docs/plan/README.md) · [log](../markdown-enhancement/LOG.md) · [docs/research/](../../README.md)

## Mission

Repair the shipped markdown surface in an order that does not pile new work onto the wrong file, and does not print or enable a bar that is still broken.

`p4` through `p16` are done on the [live board](../../../WORKBOARD.md). The note is [LOG.md](../markdown-enhancement/LOG.md).

## Relations

| Later work | Waits because |
|------------|----------------|
| Picture paths (`p6`) | `resolve_md_image` moves to `paths.rs` in `p0`. The preview fix belongs in that noun, not another function in `syntax.rs` |
| YAML layout (`p7`) | `split_yaml_front_matter` moves to `front_matter.rs` in `p0`. The fold itself stays in the preview |
| Helper center (`p2`) and collapse (`p3`) | Both read the width the bar is given. `p1` must drop the size request first, or the window stays wide and the count stays at 8 |
| Link-helper chrome and the 2 px gap (`p5`) | The panel must already stay open across a file choice and a heading list (`p4`). Styling it first would be restyled again |
| Table, Picture, and Link menu chrome | Same pass as the link panel (`p5`). One popover style |
| Print (`p10`) | The page is a snapshot of the preview. Picture climbs (`p6`) and YAML height (`p7`) have to be true on screen first, or the page copies those gaps and missing images |
| YAML slide (`p9`) | The height lock (`p7`) must not run during the slide |
| YAML words (`p8`) | After the fold layout, so the labels are not mid-animation |
| Two-file Editor (`p12`) | The helper geometry (`p1`–`p3`) and the link panel (`p4`, `p5`) are what that pane will enable. A read-only view stays read-only until then |
| Two-file slide (`p11`) | Does not wait on the helper. It does wait on one spring. Open, wide Tools, close file 2, and close file 1 are four directions of that spring, in that order inside the phase |
| One preview writer (`p15`) | `p14` already moves the widgets. This phase stops the other painters from clearing them or from skipping an empty box |
| One scroller per slot (`p16`) | `p15` keeps the preview tree. This phase keeps the scroller that holds it. The editor scroller follows only after the preview scroller move is proven |

## Order

| Phase | Owns these log rows |
|-------|---------------------|
| `p0` | `syntax.rs` jobs and the two new noun files |
| `p1` | Helper geometry row 1, the width request |
| `p2` | Helper geometry row 2, live Editor-column center |
| `p3` | Helper geometry row 3, right-hand collapse |
| `p4` | Link Helper rows 3 and 4, file choice and Markdown Map |
| `p5` | Helper geometry row 4, and Link Helper rows 1 and 2 |
| `p6` | `![Screenshot](../../../Screenshot.png)` in the preview |
| `p7` | YAML rows 1 and 2, hidden gap and shown gap |
| `p8` | YAML row 3, the words |
| `p9` | YAML row 4, the slide |
| `p10` | Print rows 1, 2, and 3, one offscreen preview |
| `p11` | Two-file rows 1, 2, 3, and 4 |
| `p12` | Two-file row 5, Editor mode edits |
| `p13` | Ctrl+Click on a link opens the target in the other pane |
| `p14` | Reuse the open pane between one file and two |
| `p15` | One preview writer. The painted record travels with the widgets |
| `p16` | One scroller per slot. File 1 keeps the scroller already on screen |

## File shape

[files.md](../../../../kit/rules/files.md) allows three layers: `src/<segment>/<module>`. The segment and the module are nouns. A verb is a function inside the module. [code-density.md](../../../../kit/rules/code-density.md) asks for one job per module and does not split a file only because it is over 800 lines. It is not a placement rule.

| Phase | New path | Why it is allowed | Must not |
|-------|----------|-------------------|----------|
| `p0` | `src/markdown/paths.rs` | Noun. Path jail and link class. Evidence: editor, preview, print, and `links.rs` already call these functions | `src/markdown/paths/resolve.rs`, `classify_link.rs`, or any verb leaf |
| `p0` | `src/markdown/front_matter.rs` | Noun. The leading `---` block. Evidence: `parse_markdown` and `tasks.rs` both need that split | `split_yaml.rs` |
| `p1`–`p5`, `p7`–`p9` | None | Edits stay in `src/markdown/helper.rs`, `src/markdown/link_panel.rs`, `src/markdown/preview.rs`, and `data/theme-selector.css` | A new widget file per button or per popover |
| `p6` | None | Edits `paths.rs` from `p0` and the preview call | A second resolver beside `paths.rs` |
| `p10` | None | The snapshot is a function in `src/markdown/printer.rs`. `print.rs` stays the item list | `print_snapshot.rs`, `show_text.rs`, or a typesetter module |
| `p11` | None | The spring stays in `src/markdown/split.rs` and `editor.rs` | `slide_file.rs` |
| `p12` | None | The compare views already exist. This phase turns editing on | `duo_edit.rs` |
| `p13` | None | Edits stay in `src/host/linux/common/markdown/preview.rs`. No new leaf until a structure ruling | A new leaf without a structure ruling |
| `p14` | None | Edits stay in `src/host/linux/common/worktree/editor.rs` and `src/host/linux/common/ui/files_tree.rs`. No new leaf until a structure ruling | A new leaf without a structure ruling |
| `p15` | None | Edits stay in `editor.rs`. `files_tree.rs` and `preview.rs` only for the empty kept buffer and the block-cache copy | A new leaf, or a second painted flag that does not travel with the widgets |
| `p16` | None | File 1's existing scroller becomes the left column. Edits stay in `editor.rs` | A scroll table, a timer, or moving only the preview children |

`p0` updates `src/markdown/mod.rs` and `src/markdown/README.md` in the same change. Tests are `paths_tests.rs` and `front_matter_tests.rs`, the same noun-plus-tests shape as `links_tests.rs`. `syntax.rs` keeps the form, the slugs, the outline, the shape compare, and the copy span. Those walk `MdBlock` or are written while it is built. They are one remaining job, not a size split.

No new leaf is added in `p13`, `p14`, `p15`, or `p16` until a structure ruling (one job per module) for `preview.rs`, `editor.rs`, and `files_tree.rs`. Size alone is not a split reason ([code-density.md](../../../../kit/rules/code-density.md): "It is not split on size alone").

## Non-goals

- A file per function.
- Splitting `syntax.rs` only because it is over 800 lines.
- A pure-Rust typesetter in this order. That remains the later choice if an offscreen preview is refused.
- Changing the on-screen preview theme when printing.
- Making a two-file Viewer pane editable.

## Document history

| Version | Notes |
|---------|--------|
| 0.1.10 | `p16` done. File 1 keeps its scroller (2026-10-28) |
| 0.1.9 | `p16` open. One scroller per slot (2026-10-28) |
| 0.1.8 | `p15` done. The kept buffer stays loaded. An empty preview box paints (2026-10-28) |
| 0.1.7 | `p15` in Order and File-shape. One preview writer. No new leaf (2026-10-28) |
| 0.1.6 | `p13` and `p14` in Order and File-shape. Mission points at the live board. No new leaf until a structure ruling (2026-10-27) |
| 0.1.5 | Markdown GTK views live in `src/markdown/<noun>.rs` (2026-10-22) |
| 0.1.4 | p2 and p3 done. Next is p4 (2026-10-22) |
| 0.1.3 | Pill tracks the editor host. Full screen and collapse remain (2026-10-22) |
| 0.1.2 | Pause at p2 and p3. The overlay slot is not the Editor toolbar (2026-10-21) |
| 0.1.1 | File-shape table for the phase order (2026-10-21) |
| 0.1.0 | Implementation order for the observation log (2026-10-21) |
