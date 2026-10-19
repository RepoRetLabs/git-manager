---
title: "Wide-window Tools column"
description: "Research spec for a three-column width budget that keeps every document split visible when Tools opens on a wide file area, plus a default-off preference to open Tools once."
version: "1.0.4"
status: archived
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ../../src/tools/pane.rs
  - ../../src/worktree/editor.rs
  - ../../src/app/window/tools_host.rs
  - ../../src/app/window/preview_host.rs
  - ../../src/app/preferences.rs
last_updated: "2026-10-19"
---

# Wide-window Tools column

Status: shipped. The column rules live in [CLI-GUIDE](../../CLI-GUIDE.md). The numbered steps below are the original build order. They are not open work.

The file area gets a width budget of three document columns. When that budget fits, opening Tools keeps every visible document pane on screen.

Markdown Split hides a pane on a narrow window. History and change Before/After follow that.

While the window is wide and both files are showing, Tools and each file are one third of the file area. Width past three document columns is shared across those three columns. A width that does not divide by three leaves at most one pixel. Under three columns, opening Tools parks the right file. That park follows the Markdown Split tuck. The Files row stays selected, the selection background dims, and the name stays full color. Closing Tools brings the file back when the selection is unchanged and the left edit is saved. There is no quarter-width pair.

**Related:** [docs/research/](./README.md) · [pane.rs](../../src/tools/pane.rs) · [editor.rs](../../src/worktree/editor.rs) · [tools_host.rs](../../src/app/window/tools_host.rs) · [preview_host.rs](../../src/app/window/preview_host.rs) · [preferences.rs](../../src/app/preferences.rs)

## Column budget

The allowance is one document column. Its size is the markdown Preview cap, because that cap is already the widest readable column in the app: `AdwClamp` at `MD_PREVIEW_CLAMP_PT` (`46 * 11` = 506pt, `LengthUnit::Pt`) in `src/worktree/editor.rs`. At 96 DPI that is 675px. The cap stays on `AdwClamp`. It is the column measure for the whole file area, including files that are not markdown.

Three of those columns is the budget: two panes of a document, plus Tools. The measured width is `tools_split.width()` in `sync_tools_pane_width` (`src/app/window/tools_host.rs`). That region is the document area plus Tools. The Files tree is outside it.

This is a width budget. It is not a monitor aspect ratio and not a window aspect ratio. Do not read `GdkMonitor` or `GdkDisplay` geometry for this feature.

Enter the wide layout when `content_px >= clamp_px * 3`. Leave it only when `content_px` drops more than 48px below that line, so a resize along the boundary does not flip every pixel. Maximize (`TOOLS_SLIDE_FULL`, progress 2) still covers the document area.

## Document panes

A document pane is any side-by-side pair the file area can show:

- Markdown Viewer and Editor (`MdViewMode::Split`).
- History, change, and stash Before and After (`src/app/window/preview_host.rs`).
- Two selected files. While the window is wide and both are showing, each file and Tools are one third of the file area. Under three columns, Tools closes the right file. That Files row is dimmed. Closing Tools brings it back when the selection is unchanged.

A one-pane document (plain editor, media, binary, Viewer-only, Editor-only) has no second pane to hide. It still gets the leftover width instead of half the window.

Tools owns two facts only: whether the room is wide, and the deployed column width. Document pages read those facts. Tools does not learn each document type.

## Wide room

Tools is one column of `clamp_px`. The document host is `content_px - clamp_px`. Each document divides that leftover the way it does with Tools closed.

Markdown Split stays 50/50 at progress 0. Before and After stay side by side.

Two selected files, while this wide room holds and Files is showing both, give Tools `content_px / 3` and split the rest in half, so each file matches Tools within one pixel. Under three columns, Tools closes the right file instead of shrinking the pair. The Files row for that file is dimmed. It returns when the room is wide again, or when Tools closes and the selection is unchanged.

Tools does not tuck, translate off, or drop any other pane because it opened. Extra pixels past the budget stay in the document host.

The Preview cap centers markdown prose once a pane is wider than 506pt.

Lock the Tools width before `set_show_sidebar(true)` and translate the pane at that constant width. Do not change `max_sidebar_width` on spring frames. Shrinking it reflows VTE and stalls.

The file column insets by the deployed Tools width, not by half the content width. Today `holds_preview_static` forces `editor_slide` progress to 0 on markdown Split, and `tools_empty_inset` at progress 1 is `content_width / 2` (`src/tools/pane.rs`, `src/tools/slide.rs`, the slide hook in `src/app/window/mod.rs`). On a wide host that half-width inset leaves a gap beside a one-column Tools pane, and the diff translate of half the host slides Before off screen. At progress 1 the inset and the diff shift equal the deployed width (`clamp_px` when wide, half the host otherwise). From progress 1 to 2 they grow from that width to the full content width, matching `tools_overlay_lock_width`. On the wide path `set_tools_progress` does not copy the Tools progress into `md_split_layout`. The Before/After pair is laid out inside the leftover host. RTL stays as it is.

The wide path is one inset for every content page (`Editor`, `PreviewDiff`, `GitHub`, and `Wizard`). GitHub and the wizard are not document splits. They share this inset.

Live scroll-sync currently requires Tools to be closed (`scroll_sync_live` in `src/worktree/editor.rs`). On the wide layout both markdown panes stay on screen, so live sync stays on while Tools is open. Before/After keeps its own scroll binding.

## Narrow room

Keep today's per-surface motion.

- Markdown Split sets `covering_split`, holds the host full width, and slides the Editor under the Viewer.
- Before and After translate by half the host (`tools_preview_slide_x`).
- Persistent dock still shows After only (`tools_preview_after_only`).
- One-pane files still inset by half.
- The narrow tuck does not live-sync markdown scrolling. Viewer-only and Editor-only do not live-sync either.

## Preference

Add a Display switch in `src/app/preferences.rs`, with Show Index and Wrap Lines Automatically.

| Field | Value |
|-------|--------|
| Title | Open Tools on a wide window |
| Subtitle | When the file area fits the document column three times, open Tools beside the document. |
| GSettings key | `open-tools-when-wide`, boolean, default false, in `data/io.github.gitmanager.GitManager.gschema.xml` |
| Settings constant | `KEY_OPEN_TOOLS_WHEN_WIDE` in `src/app/settings.rs`, included in `REQUIRED_KEYS`, bound with `bind_active` |

The switch does not change F4, Esc, or maximize. It only auto-opens Tools. Default off, because opening Tools starts the terminal and takes the keyboard.

Copy the boolean into a `Cell` on the settings change. The frame tick does not read GSettings.

Latch, per process:

- Auto-open when the preference is on, the latch is clear, Tools is hidden, and the content width is at or above the enter line. That includes the window first becoming wide, a later crossing upward, and turning the switch from off to on.
- Turning the switch from off to on clears the latch and evaluates once.
- A user hide sets the latch: F4, Esc on the pane chrome, and closing the last Tools tab. Close Repository counts as a hide and sets the latch, so the next repository does not pop Tools open again.
- Shrinking the window never closes Tools. If Tools is still open below the leave line, the narrow motion applies.
- Do not auto-open during a slide. Evaluate only at a rest stop (`tools_slide_at_rest`).
- Do not add a second focus grab. The existing idle grab in `apply_tools_pane_mode` is enough.

## Order of work

1. Add GTK-free helpers in `src/tools/pane.rs` and tests in `src/tools/pane_tests.rs` before any widget wiring. Names: `TOOLS_WIDE_COLUMNS` = 3, `TOOLS_WIDE_LEAVE_PX` = 48, `tools_wide_room(content_px, clamp_px, currently_wide) -> bool`, and one deployed-column width shared by the sidebar lock, the file inset, and the Before/After shift. `tools_sidebar_extent`, `tools_overlay_lock_width`, `tools_extent_sig`, `tools_empty_inset`, and `tools_preview_slide_x` take that deployed width so the existing early return in `sync_tools_pane_width` still skips unchanged frames. Existing expectations for content widths under the budget stay true. Add cases at exactly `3 * clamp`, just below it, inside the 48px leave band, above it, and for a two-pane host whose leftover is `content_px - clamp_px`. Full cover still spans the whole content width. Persistent dock stays on `TOOLS_FRACTION` and still shows After only.

2. Cache `clamp_px` on the window. Convert `MD_PREVIEW_CLAMP_PT` with the libadwaita 1.7 length-unit API that `AdwClamp` uses for `LengthUnit::Pt` (the crate enables `v1_7`). Refresh the cache when the widget scale or `gtk-xft-dpi` changes. Do not hardcode 675. Pass the cache into the helpers. A DPI change must change `tools_extent_sig` so the sidebar width updates.

3. Wire the Temporary overlay width in `sync_tools_pane_width`. When the room is wide and the pane is not maximized, the sidebar max is `clamp_px` for the whole open and close spring. When the room is narrow, keep today's half lock. Set the lock before showing the sidebar.

4. Wire document pages so a wide room keeps every visible pane. Narrow markdown Split still sets `covering_split`, holds the host full width, and tucks the Editor (`on_tools_overlay`, `apply_markdown_tools_preview`, `set_tools_progress`, `holds_preview_static`). Wide markdown Split does not set `covering_split`, insets by the deployed column, and keeps split progress at 0 with `stack_full` false. Wide Before/After stays side by side in the leftover host. Narrow Before/After still translates by half. Re-check the boolean only when it flips and only at a slide rest. Crossing the line while Tools is closed does nothing. Update the source-oracle tests in `src/preview/markdown_tests.rs`, `src/worktree/editor_tests.rs`, and `src/tools/pane_tests.rs` so they still require the narrow motion and also require the wide path to keep both panes. Keep those oracles.

5. Allow live markdown scroll-sync on the wide Split while Tools is open. Keep it off for the narrow tuck, for Viewer-only, and for Editor-only. Update `t30_sync_only_in_split_without_tools_overlay` to describe that.

6. Add the schema key, the settings constant, `REQUIRED_KEYS`, the Display switch, the `Cell`, and the session latch. Prefer a pure helper for "should auto-open" and test that helper without GTK: preference off, latch set, Tools already visible, width under the line, width on the line, and the off-to-on edge.

7. Document the column budget, the narrow motion that remains, the fixed Tools column, and the preference in the same change set as the code. Say that the budget covers every document split, including history and change Before/After, and that a future two-file view keeps both files in the leftover width. Bump the next `CLI-GUIDE.md` entry. Add the Unreleased `CHANGELOG` note. Update the worktree and window READMEs that already describe the 506pt cap and the Tools cover. Do not add a new design doc for the ship.

8. Run `cargo fmt --check`, the repo's kit clippy, `cargo test --all-targets`, and `cargo audit`. Fix failures. Then make one commit under `kit/rules/versioning-and-git.md` (Assisted-by, Compliance: RULES.md, Instructed-by: shainemeister). Inside `connect_*` closures, bind a `RefCell` guard to a local before any call. Read `kit/RULES.md` and `kit/rules/contracts.md` before editing product code.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | Shipped. A narrow Tools park tucks the right file. The selection dims and the name stays full color (2026-10-19) |
| 1.0.3 | A pair under three columns closes the right file while Tools is open. That Files row is dimmed (2026-10-18) |
| 1.0.2 | Wide two-file compare shares the file area in thirds with Tools (2026-10-18) |
| 1.0.0 | Width budget for every document split, plus the wide-window Tools preference (2026-10-15) |
