---
title: "Debug queue 2026-10-15"
description: "Archived 2026-10-15 defect queue. The build rules below are closed. Product behavior lives in CLI-GUIDE and CHANGELOG."
version: "1.2.0"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../README.md
  - ../../../../CHANGELOG.md
last_updated: "2026-10-19"
---

# Debug queue 2026-10-15

Archived 2026-10-19. The queue was the source list for the Files and Tools work now in the working tree. The rules under this heading are the original session rules. They are not open instructions.

Reported by Shaine on 2026-10-15.

## Rules for this queue

- Analysis only: no code changes, no commits, no pushes.
- One bug at a time, in order.
- After each analysis, flag any UI/UX gaps before anything is executed.
- Do not touch the 24 uncommitted working-tree files or the stale
  docs/plan/README.md.
- Shaine said nine bugs but listed ten; all ten are kept here.

## Bugs

1. **Drag-drop cancel.** Dragging a folder cancels when the pointer
   crosses the folder's own home path mid-drag. It should cancel only
   when dropped over its current (residing) placement.
2. **Right-click target.** Right-click shows no border highlight on
   the target item.
3. **Split divider missing.** Split preview has no divider between
   the two panes.
4. **Stale preview.** Deselecting the second file leaves its preview
   on screen.
5. **Split divider style and toolbar.** The split divider should look
   like the Markdown one, and each toolbar stays inside its own pane.
6. **Two Markdown files.** Two Markdown files render identically; the
   view/editor toggle should be available in both panes.
7. **Pane background mismatch.** The first-selected pane's background
   differs from the second's (mostly with Markdown).
8. **Worklist per split.** Each split has its own worklist; switching
   syncs to the files view; the dropdown gets an "Open in split view"
   item.
9. **Non-ultrawide tools.** On non-ultrawide screens, activating Tools
   collapses the right pane. Past the Markdown max-width multiplier,
   Tools plus both files should fit. (A second-display feature was
   mentioned but not described yet.)
10. **Dynamic island notifications.** The repo-list button becomes a
    notification center when a terminal job completes. Today it shows
    no details and no animation, and the toolbar height doubles. The
    height must not change: only the width animates, fully rounded.
    Clicking it returns to the repo-name button, animating to the
    relevant repo.

## Decisions (Shaine, 2026-10-16)

Status: approved; build in the working tree, no commits until all
items are finished, nothing pushed. File:line pointers are from
Coding Bot's read-only analysis at HEAD 844ca699 plus the dirty tree.

### Build order

1. Stage 1: bugs 3, 4, 9a, then 1 and 2.
2. Stage 2: bugs 5, 6, 7 as one change.
3. Stage 3: bug 9b.
4. Stage 4: bug 8.
5. Stage 5: bug 10.

### Bug 1, drag-drop

- Home path = the dragged folder's own row.
- No-drop cursor (DragAction::empty) over: the own row, the parent
  row, sibling rows, the list-end gap, and own subfolders (hover-time).
- Remove the left_source mid-drag cancel (files_tree.rs ~3545-3549
  and the left_source cell); Escape is the only mid-drag cancel.
- Keep the drop-time guards as a backstop. Flip workdir_tests.rs:2688.
- Update the BUG-25 wording in bugs.md, CHANGELOG and CLI-GUIDE.

### Bug 2, right-click border

- Inset 2px accent ring, rounded corners ('menu-target' class), with
  a .selected variant. Files tree only; right-click still does not
  select. Only the clicked row, even with multi-select.
- Empty-space right-click: no border.
- Shown only while the menu is open; cleared when an action is picked,
  on Escape, tab switch, and tree_menu connect_closed.
- Paint it in highlight_tree_place (files_tree.rs:1869) from
  tree_menu_rel. Remove the dead tree_secondary_click call and stale
  TreeSecondary enum.

### Bug 3, divider

- Move pane-rule-start from the right stack to the left
  (md-split-preview) stack (editor.rs ~6821). Fixed 50/50, 1px line,
  same behaviour as Markdown Split at narrow widths and under Tools.

### Bug 4, stale preview

- files_tree.rs:2638: `shows(rel) && !compare_showing()`. The file
  still selected stays open, instant switch, no unsaved warning, back
  to its normal single-file view; a pair with a folder keeps
  "Select one file". Cover the deleted-right-file refresh case.

### Bugs 5-7, per-pane bars

- Each compare side is a col (bar + stack); layout classes move to the
  cols. Bar: file name, middle-ellipsized; Viewer/Editor toggle only
  for Markdown panes (no Split); pin and copy-path menu in each bar.
- Shared header stays empty in compare (no jump). Divider runs full
  height. Bar uses the pane colour.
- Per-pane mode (compare_left_mode / compare_right_mode), remembered
  only while the pair is open; Ctrl+Alt+1/3 act on the focused pane;
  background loads reapply each pane's own mode.
- Both panes share one compare-pane background = single-file Markdown
  @view_bg_color.
- Reverses WORKBOARD pair-toolbar notes (:65, :80, :84); update docs.

### Bug 8, Worklist per split

- Shared pins; each pane picks its own file from the same list.
- "Open in split view" on the Worklist row right-click menu: current
  file left, chosen file right; with a pair open, replace the right.
- Picking syncs to the Files tab, clears the filter, reveals the file.
- Shared header Worklist hidden in compare. Ctrl+B and Delete-to-unpin
  act on the focused pane. Pins update both panes at once. A pane's
  Worklist goes away with its pane.

### Bug 9, Tools on smaller screens

- 9a: clear covering_split / covering_editor_front before the
  `if any_md` branch in show_compare_files.
- 9b: tools_compare_room (pane.rs): Tools takes clamp width when both
  files keep at least clamp/2 (~340px) each, with the 48px leave band.
  Below that keep narrow panes; Tools stays at half; history sidebar
  unchanged; thresholds may scale with text size.
- Second-display feature: not described yet; out of scope.

### Bug 10, notification island

- Drop the header ToastOverlay; other toasts go back to a body-level
  overlay at the bottom of the window.
- path_button becomes a fully rounded pill with path and notice pages.
  Only width animates (short, eased), up to ~480px; height never
  changes. Notice: repo, command, duration. Auto-collapse after a few
  seconds; several jobs show a count.
- Click: collapse, switch to the job's repo (or just dismiss if it is
  already open), mark it viewed. OS notification switch unchanged.

### Bug 9b, revised (Shaine, 2026-10-16 12:14-12:15 PT)

- Supersedes the clamp rule above. On laptop widths, when each file
  would get under ~340px beside Tools, opening Tools collapses the
  right file out of compare. The pair returns when Tools closes.
- Test: a laptop-width window (e.g. 1366) squeezes before the fix and
  collapses after it.

### Item 11, numbered compare badges (Shaine, 2026-10-16 12:21 PT)

- Build after bugs 1-10. Spec by UI/UX Bot, approved in full.
- 1 = left pane, 2 = right pane (tree_picks index), not click order.
- Own 16px circle (compare-pick-badge, modelled on .stash-files-count,
  alpha(currentColor, 0.18), 11px bold numeric digit). Far left of each
  pane bar, before the name; in the file row's empty 16px expander
  spacer in the Files tree, so nothing shifts.
- Shown only while exactly two files are compared. Repaint from
  tree_picks when picks change. Tree badges stay during the 9b collapse.
- Badge is presentation-only for screen readers; name labels and rows
  get 'Compare file 1, left' / 'Compare file 2, right'; tooltip
  'Left file in compare' / 'Right file in compare'.

## Document history

| Version | Notes |
|---------|--------|
| 1.2.0 | Archived. The session rules are closed. The list stays as the original queue (2026-10-19) |
| 1.1.0 | Queue as approved on 2026-10-16, including the revised Tools collapse and numbered badges |
