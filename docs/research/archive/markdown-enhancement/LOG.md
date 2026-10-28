---
title: "Markdown enhancement observation log"
description: "Running log of issues found after the markdown programs. Each entry names the subject, the core cause, and the reason."
version: "0.15.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - README.md
  - ../../../../kit/rules/files.md
  - ../../../../kit/rules/code-density.md
  - ../../../../src/markdown/README.md
last_updated: "2026-10-22"
---

# Markdown enhancement observation log

Observations after the shipped markdown work. This file is not a workboard and not a product contract. The implementation order is [markdown-enhancement-2](../markdown-enhancement-2/PLAN.md).

**Version:** 0.15.0  
**Location:** `docs/research/archive/markdown-enhancement/LOG.md`  
**Related:** [folder index](README.md) · [files.md](../../../../kit/rules/files.md) · [code-density.md](../../../../kit/rules/code-density.md) · [src/markdown](../../../../src/markdown/README.md)

## 2026-10-21 — `src/markdown/syntax.rs` is one file doing several jobs

**Subject.** `src/markdown/syntax.rs` is 1,364 lines. The test module is four lines at the end and points at `src/preview/markdown_tests.rs`, so almost all of those lines are product code. The folder README says this file is the intermediate form: tables, strikethrough, task lists, footnotes, five alerts, and a two-space nest.

**What the rule actually says.** [files.md](../../../../kit/rules/files.md) gives source three layers. The segment is a noun (`src/markdown/`). The module file is a noun (`syntax.rs`). The verb is a function inside that file. A function does not get its own script file. [code-density.md](../../../../kit/rules/code-density.md) asks for one job per module. The product soft budget is 800 non-test lines. The hard budget is 1,500. A file over the soft budget is listed. `density.py` still exits 0. Size alone is not a reason to split, and it is not a Domain A/B failure.

**Core issue.** The file is over the soft budget and under the hard budget, and it is no longer one job. The parse of the intermediate form is the job the README names. These other jobs landed in the same file because later features needed a helper next to the types:

| Job | Examples in this file | Sibling that already exists |
|-----|------------------------|-----------------------------|
| Intermediate form | `MdBlock`, `parse_markdown`, tables, lists, inlines, alerts, footnotes, two-space nest | This file |
| Link and image targets | `classify_md_link`, `resolve_md_file`, `resolve_md_image`, `sanitize_md_ref` | `links.rs` writes the link and picture text and does not resolve a path |
| Heading names | `heading_slug`, `unique_heading_slug`, `outline_heading_lines` | Used by `links.rs` and by the outline |
| YAML front matter | `split_yaml_front_matter` | Called from `tasks.rs`. The preview only hides the block |
| Same-shape compare | `md_blocks_same_shape` | Used so the preview can skip a redraw |
| Copy span | `take_markdown_copy_span` | A side channel for one copy action |

**Reason.** Each new behavior was added as more functions in `syntax.rs` instead of a noun file beside it. That matches the layer rule for a single job, and it breaks the one-job rule once path resolution, YAML, slugs, and shape compare sit with the parser. Splitting every function into its own file would break the layer rule. A later split, if one is wanted, is one noun per job: the form stays here, and path resolution is the clearest piece to move next to `links.rs`.

**Not a violation.** The file is not over 1,500 lines. Density does not fail the build. The file name is still a noun.

## 2026-10-21 — How to split `syntax.rs` without a file per function

**Recommendation.** Keep `syntax.rs` as the intermediate form. Add two noun files beside it. Do not add a file per function, and do not split the parser because it is over 800 lines.

| File | Owns | Leaves `syntax.rs` |
|------|------|--------------------|
| `src/markdown/paths.rs` | Whether a path is markdown, link class, file jail, image jail, remote image, and the sanitizer those four share | `is_markdown_path`, `sanitize_md_ref`, `classify_md_link`, `resolve_md_file`, `resolve_md_image`, `remote_md_image`, and the private helpers only they use |
| `src/markdown/front_matter.rs` | The closed `---` block at the start of a file | `split_yaml_front_matter` and its three private helpers |

`syntax.rs` keeps `MdBlock`, `parse_markdown`, tables, lists, inlines, alerts, footnotes, the two-space nest, heading slugs, outline lines, the same-shape compare, and the copy span. Those walk the form or are written while the form is built. `parse_markdown` would call `front_matter::split_yaml_front_matter` and then parse the rest. `links.rs` keeps writing the link and picture strings and would call `paths` for a class or a slug check.

**Reason.** The editor, the preview, print, and `links.rs` all ask the parser file where a path points. `tasks.rs` asks it where the YAML block ends. Those calls are not parsing. A `paths` module is the one new file that removes that cross-use. Front matter is the other, because hiding YAML and skipping it before parse are the same split and neither is the block parser. Heading slugs stay with the form: the preview and `links.rs` already share that naming with the outline, and a third file would only move two functions.

Move the tests that cover paths and front matter with those files. Callers change in the same change. `syntax.rs` does not keep a second copy of the functions.

## 2026-10-21 — Header helper geometry, then insert-menu chrome

Rows are in fix order. The first three share one layout pass in `src/worktree/md_helper.rs`. The menus are separate.

| # | Issue | Explanation | Recommendation |
|---|-------|-------------|----------------|
| 1 | Leaving full screen widens the window | `fit` sets `group.set_size_request` to the helper's button width. Bind also requests the full eight-button width before the first fit. GTK treats that request as a minimum. Full screen ignores it. Restoring the window cannot go under that minimum, so the window grows | Remove the helper's width request. The bar takes the width it is given. It does not tell the window a minimum |
| 2 | The bar leaves center when the window is resized | The first open often runs before a preview width exists, so the bar is centered in the header and looks right. On a resize, `preview_column_px` keeps the editor bounds only when they already match the header within 8 px. Otherwise it uses half of Preview plus Editor, and the margins follow that half | On every resize, center in the Editor column's live allocation. Do not fall back to half the header |
| 3 | Right-hand buttons do not collapse | `helper_inline_count` moves a button only when the free width is under eight slots of 34 px. That free width is the same budget as the center pass. The size request keeps the window wide, so the count stays at 8, `refill` never runs, and the ellipsis stays hidden. `refill` already takes buttons from the right | After the width request is gone, let that count move the right-hand buttons into a vertical ellipsis. A gray button still counts as a slot |
| 4 | Table, Picture, and Link menus do not match the app | They are raw popovers. Table cells use a frame and an 18 px size. Picture and Link rows use 6 px by 12 px padding. Header buttons are flat, 34 px, and round. `popover.file-pdf-settings` is the chrome these menus do not use | Style the three popovers with that existing popover content. Do not give the cells a button frame |

## 2026-10-21 — `![Screenshot](../../../Screenshot.png)` does not show in the preview

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| A picture written as `![Screenshot](../../../Screenshot.png)` does not appear in the Markdown preview | `picture-menu` did not change the preview. `md_image_picture` in `src/worktree/md_preview.rs` still asks `resolve_md_image`. That function joins the target onto the open file's directory, then `normalize_md_rel` returns nothing as soon as a `..` would climb above the repository. From `docs/note.md`, `../root.png` is allowed and `../../escape.png` is refused. The test that passed only checked that a deep file's climb still resolves. It never built a preview. The writer can still emit `../../Screenshot.png` through `repo_link` | Make the preview open an in-repository picture even when the written target climbs with `..`, and add a preview test for `../../Screenshot.png` from the file that actually contains that line. Do not treat `resolve_md_image(...).is_some()` on a deeper file as proof the preview paints |

## 2026-10-21 — Link Helper closes itself

The panel is one `gtk::Popover` with `autohide` on. `connect_closed` removes it from the editor. There is no CSS for `md-link-panel`.

| # | Issue | Explanation | Recommendation |
|---|-------|-------------|----------------|
| 1 | Border and padding do not match the app | The panel adds the class `md-link-panel` and that class has no rules. The popover keeps the default frame. The inner box adds its own 8 px margin. Picture and Link rows already use a private `.md-link-menu` instead of `popover.file-pdf-settings` | Style this panel with that existing popover content. Drop the extra 8 px margin |
| 2 | The handle sits on the caret, and the caret stops blinking | `place_link_panel` points the popover at the caret rectangle with no offset. `has_arrow` is false, so the handle is flush with the caret. `display.grab_focus()` then moves focus into the text field, and a text view stops blinking when it does not have focus | Offset the panel by 2 px. Leave focus in the display field. The caret does not need to keep blinking once the gap shows where the handle belongs |
| 3 | Choosing a file hides the helper and the editor ignores keys until Esc | Opening the file dialog takes focus, so the autohide popover closes. `choosing` skips `unparent` and tries to `popup` again after the dialog. The hidden panel still owns the key grab. Esc is handled on that panel and calls `popdown`, which is why Esc is the only way back | Keep the helper open for the whole file choice. Do not close it when the dialog opens, and do not leave a hidden panel holding keys. After a choice, focus returns to the address field |
| 4 | Markdown Map dismisses the helper | The button labeled Markdown Map only shows a list inside this same popover. Showing that list resizes the popover. Autohide treats the resize as a click outside, `closed` runs, and `unparent` destroys the panel. The same destroy happens if the header Markdown Map is clicked, because that click is outside the popover | The heading list stays inside the helper and must not close it. A click on the header map may hide the helper, and that click must not destroy it or take the keyboard |

## 2026-10-21 — YAML frontmatter in the preview

The fold lives in `md_front_matter_view`. The button is above the body. The next block is the first heading. `yaml-fold-gap` only cleared a height request. It did not change the heading margin, the labels, or add motion.

| # | Issue | Explanation | Recommendation |
|---|-------|-------------|----------------|
| 1 | A large gap sits between the hidden YAML button and `# Header` | Hiding sets the body box invisible. The frontmatter host stays the first child of `.repo-md`, so the heading is not `:first-child`. It still takes `margin-top: 1.35em` at 2em, plus `0.9em` on `.repo-md > *`. With the body gone, that space is the whole gap under the button | When the body is hidden, the following heading uses the first-child top margin, which is 0. The button keeps its own `0.15em` |
| 2 | Showing the block again leaves a large gap before the closing `---` and the heading | The YAML text view still locks `height_request` from `md_yaml_sync_height`. A just-shown view is measured at a narrow width. The guard only refuses a measure above one and a half times the text plus 16 px, so a tall measure under that line is stored. The same width is then remembered and not measured again | Size the text view to the text height at the width it is actually shown. Do not keep a height from a narrower pass. The closing rule sits under that text |
| 3 | The words are `YAML`, `Hide`, and "front matter" | The hidden label is `YAML`. The shown label is `Hide`. Tooltips, the accessibility name, and the Preferences switch say "front matter" | Hidden label is `YAML - Frontmatter`. Shown label is `Hide - Frontmatter`. Visible copy uses `frontmatter`, including the Preferences switch and its tooltip |
| 4 | Hide and show are instant | `apply_yaml_fold` calls `set_visible`. There is no revealer | Slide the body open and closed. The height lock must not run while the slide is in progress |

## 2026-10-21 — Print is a second typesetter

`print-match` only swapped in light hex colors. `src/worktree/md_print.rs` still places each glyph with Cairo `show_text`. The preview is a widget tree and CSS. Those are not the same layout.

| # | Issue | Explanation | Recommendation |
|---|-------|-------------|----------------|
| 1 | Lines do not wrap | `span_tokens` breaks only on whitespace. A token wider than the page stays on one line. `show_text` never wraps. A code fence is one run per source line, so a long line runs off the page | Stop placing glyphs by hand. Give the page width to a layout that wraps |
| 2 | Text overlaps | Widths are summed per token, then `coalesce_line` joins the tokens and `show_text` draws the joined string. The joined width is not the sum. The next span starts at the old sum and lands on the previous glyphs. Line spacing uses a different font extent than the draw | Measure the string that is drawn. Advance by that width and by one line height |
| 3 | The page does not look like the preview | Colors are copied hex values. Sizes, rules, and code blocks are Cairo strokes and fills, not `.repo-md-h1`, `.repo-md-hr`, or `.repo-md-fence`. The preview's line height, padding, and heading rule are not in this painter | Paint the same preview the screen uses, at the page width, with the light stylesheet only on that offscreen page. Do not keep a second painter |

**Pure Rust.** A Rust typesetter can fix wrap and overlap. `cosmic-text` wraps and shapes, and `tiny-skia` can rasterize a page image for the print dialog. It would read `MdPrintItem` and a table of the light sizes. It will not be the preview. Every CSS rule would have to be written again, which is how this painter drifted.

**Recommendation.** Use the existing preview offscreen for the print job. Build `fill_markdown_preview` at the printable width, apply the light preview CSS only to that widget, snapshot each page, and hand the image to the system dialog. The on-screen preview keeps the user's theme. Leave Cairo `show_text` out of print. A pure-Rust typesetter is a later choice only if an offscreen widget is refused.

## 2026-10-21 — Two open files: slide direction, then the Editor helper

Two subjects. The slide is `MdSplitLayout` in `src/worktree/md_split.rs`, played by `play_compare_open_slide`. The helper is `sync_buttons` in `src/worktree/md_helper.rs`. The compare source views are built in `build_compare_page`.

| # | Issue | Explanation | Recommendation |
|---|-------|-------------|----------------|
| 1 | Opening file 2 does not match the Tools slide | File 2 is the `md-split-editor` child. `play_compare_open_slide` runs the Markdown Split tuck from progress 1 to 0. At 1, file 2 sits under file 1. At 0, it is the right half. The comment in `build_compare_page` says the right column slides out from underneath. Tools moves the new column in from the right edge (`tools_preview_slide_x` is negative). This spring does the other motion | File 1's right edge moves left until file 1 is the left half. File 2 enters from the right edge of the pair, the same direction as Tools. One spring, inside the column the pair already occupies |
| 2 | A wide Tools column skips that idea | `duo_tools_motion(true, …)` sets compare progress to 0 and `host_follows`. `tuck_owns` is then false, so a new pair still plays the tuck spring from underneath. The pair is also translated by the Tools inset | When Tools is already open, run the same right-edge slide in the space left of Tools. Do not tuck file 2 under file 1, and do not add a second translation |
| 3 | Closing file 2, or replacing it, does not reverse | `show_compare_files` calls `stop_compare_slide`. A one-side change then sets progress to 0 with no spring (`side.is_some()`). There is no animation from the side-by-side stop back to a single file | Closing or replacing file 2 plays the open spring backward. File 2 leaves through the right edge. File 1's right edge moves back to the full width |
| 4 | Closing file 1 does not hand the space to file 2 | The same stop-and-snap path runs when the left path changes. File 1 is the `md-split-preview` child and is not given an exit. File 2 does not grow into the left column | File 1 leaves toward the left. File 2 stays on the right and widens until it fills the pair. Do not reuse the tuck that parks file 2 under file 1 |
| 5 | Editor mode on a two-file Markdown pane leaves the helper off | `build_compare_page` builds each source view with `editable(false)`, `cursor_visible(false)`, and `enable_undo(false)`. It does not bind the mark keys, the list keys, or spell check. `apply_compare_side` shows the editor stack and never calls `set_editable`. `sync_buttons` enables the helper only when `view.is_editable()` is true, so every button stays gray | When that pane's mode is Editor and the file is Markdown, make that view editable with a blinking caret, undo, the same chords, and spell check. Viewer mode stays read-only. The helper then follows the focused pane with the same rules as one open file |

## 2026-10-21 — Helper screenshots after p1–p3

Observed on `README.md` in Viewer + Editor. No code was changed from these shots. All three show every syntax button plus a trailing chevron. Nothing has collapsed.

| Shot | What is on screen | What it means |
|------|-------------------|---------------|
| First load, windowed | The helper pill sits in the header over the editor, without Undo and Redo in that cluster. The chevron is at the right end of the full button row | This is the placement that looks closest to centered. The overflow control is visible even though every button already fits |
| Full screen | Undo and Redo sit left of the split, over the preview. The helper sits just right of the split, with empty header space between it and the index button | The bar did not stay in the center of the Editor column. Undo and Redo left the helper and moved onto the preview side |
| Restore from full screen | Undo and Redo are joined to the left of the helper. That cluster sits toward the editor, not where the first load put the helper | The window did not return to the first-load arrangement. The chevron is still beside the full set of buttons |

**Cause.** The helper and Undo/Redo are not in the same layout.

The helper is a box in `header_bar`. `fit` pushes that box with start and end margins from `center_in_free`. Undo and Redo are overlays on `header_row`. When `undo_anchor_half` is set, `connect_get_child_position` places them at `md_split_editor_x(0.0, overlay.width())`, which is half the header overlay, not the helper's margin box. Full screen makes those two widths disagree, so Undo and Redo land over the preview and the helper sits at the left of the editor. Restore runs both layouts again at the smaller width, so they meet in a third place. They never return to the first-load arrangement.

Collapse does not run at these widths. `helper_inline_count` keeps all eight buttons until the free width is under `8 * 34` px. The Editor column in the shots is wider than that, so `refill` does not move the right-hand buttons. The trailing chevron is the More button sitting beside a full row.

**Why p1–p3 did not change the window.** `build` already parents the group into `md-helper-center`. `EditorPane::new` then appends that same group to `header_bar`. GTK rejects it (`gtk_widget_get_parent (child) == NULL`). `place` later inserts the center box, so the group does end up in the header. The tests never construct `EditorPane`, so they never see this.

The pill still sits at the left of its slot. `md-helper-center` is a horizontal `GtkBox` with `hexpand` set. The group inside it has `hexpand` false and `halign` center. A `GtkBox` gives a non-expanding child an allocation only as wide as the child. `halign: center` then has nothing to center inside. The extra space stays empty after the pill. `margin_start` moves that left edge: 0 on the first open (no bounds yet, `fit` returns), then the Editor column x after a resize. The pill follows the left edge. It is never placed at the midpoint.

Undo uses that same left edge plus `FILE_CHROME_END_PAD`, as an overlay. It therefore sits just left of the pill, and moves whenever the left edge moves. Full screen and restore are two different left edges.

Collapse uses `right - left`. That gap is the Editor column, wider than `8 * 34` px in these windows, so `helper_inline_count` stays 8. `refill` does not move a button. A trailing chevron beside the full row is the More button shown without a button leaving the bar, or the last icon read as a chevron. The count itself is not collapsing.

## 2026-10-21 — Overlay slot, then a pause

**Subject.** A direct edit of `src/worktree/md_helper.rs` and `src/worktree/editor.rs` after the screenshot entry above. The window is somewhat better. The same two problems remain: the pill is not reliably in the middle of the Editor toolbar, and the right-hand buttons do not collapse into the vertical ellipsis. No new screenshot was saved with this entry. Stop here. Resume from this entry, not from another margin change.

**What the edit did.** `md-helper-center` is a `gtk::Overlay`. The pill is an overlay child with `halign` center, and `measure_overlay` is false, so the eight buttons are not the slot's minimum width. `EditorPane::new` no longer appends that group to `header_bar` (that append was the `gtk_box_append` critical). `place` still inserts the overlay before the mode sizer. A tick follows the slot width until that width repeats, then stops, and calls `collapse_to_slot`. That function will not put buttons back. `fit` still owns a wider column. `note_window_resize` calls `fit`. `GtkWidget` has no `width` notification, so the existing `connect_notify_local(Some("width"))` handlers do not run.

**What passed, and what it does not prove.** `helper_pill_sits_in_the_middle_of_the_editor_slot` centers the pill in a bare slot. Before the overlay, the midpoint was 160 px left of a 620 px slot. `helper_narrow_slot_moves_the_right_hand_buttons_under_the_ellipsis` uses a 460 px bar and moves the right-hand buttons under More. Neither test builds `EditorPane`. Neither one is the Viewer + Editor window.

**Still open.** `fit` still insets the overlay with `margin_start` and `margin_end` from `center_in_free`. Those margins can center the pill in the header gap, or on the editor's left edge, instead of in the Editor column. Undo and Redo are still a separate overlay on `header_row`. `helper_inline_count` still keeps all eight buttons until the content width is under `8 * 34` px. The Picture and Link icons include their own downward arrow, which is easy to read as the overflow control. The real overflow icon is `view-more-symbolic`, and it stays hidden while the count is 8. The tick stops after the first stable width, so a later resize depends on `fit`.

**Do not repeat.** Do not put the pill back in a horizontal `GtkBox` and set `halign` center. Do not treat `margin_start` as the center. Do not append the group to `header_bar` while the overlay already parents it. Do not accept a source scan of `md_helper.rs`, or a slot built without `EditorPane`, as proof the Editor toolbar is fixed.

**Next.** `p2` and `p3` in [markdown-enhancement-2](../markdown-enhancement-2/WORKBOARD.md) are open again. `p4` waits. The change is in the working tree and is not a finished phase.

## 2026-10-22 — Pill position follows the Editor column

**Subject.** The helper pill was centered with `margin_start` on the full header bar. That margin was computed before the split allocated, and nothing read the column again after a resize. Undo was already placed from the editor host during header allocate.

**What changed.** The pill is an overlay on `header_row`, the same kind of child as Undo. `get_child_position` puts its midpoint on the editor host's midpoint. A frame tick allocates the header again after the split moves, because the header is allocated first. The spacer stays in the bar and its margins stay 0. Compare mode still uses the bar slot.

**Proof.** `helper_pill_stays_centered_on_the_editor_column_after_resize` failed with the pill 204 px left of the column, then passed for the first layout and for a wider split. Collapse (`p3`) is still open. Full screen was not watched in a window.
