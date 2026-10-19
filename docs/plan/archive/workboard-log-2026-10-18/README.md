---
title: "workboard-log-2026-10-18"
description: "Workboard progress-log lines moved when the 2026-10-18 diary was trimmed. Archaeology only."
version: "1.0.0"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../README.md
last_updated: "2026-10-19"
---

# workboard-log-2026-10-18

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology.  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md) (progress log: newest first, trim to ~15 lines)

Moved from the workboard on 2026-10-19. Lines are verbatim, newest first. Commit column was `—` because nothing in this diary had been committed.

## Active phases as they stood

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| `duo-mark` | Number circle and the mode cluster | `done` | — | 34px Versions circle, centered. Mode cluster grows toward the name |
| `duo-keep` | Keep Editor across a Worklist pick and Tools | `done` | — | A one-side replace skips the spring. A narrow Tools park keeps the left Editor |
| `duo-tuck` | Right file follows the Markdown Split rule | `done` | — | Wide stays at progress 0. Narrow tucks on the Markdown Split progress |
| `duo-hold` | Do not relayout a large file on each tuck frame | `done` | — | Tuck frames keep the last wrap width. One wrap at rest |
| `duo-dim` | Dim the Files selection, not the name | `done` | — | File 2 stays full color. The selected row background dims |

## Progress log lines

- 2026-10-18 **duo-polish-v1 complete.** Five phases in the tree. Annex archived. Commits `—`.
- 2026-10-18 **duo-polish-v1.** Registered. Annex now [docs/plan/archive/duo-polish-v1/](../duo-polish-v1/).
- 2026-10-18 **duo-display-v1 complete.** Three phases in the tree. Annex archived. Commits `—`.
- 2026-10-18 **Release warnings.** `SCHEMA_XML` is debug/test only. Right uses `tree_right`: a collapsed folder expands, an open folder stays open, and the selection does not change. Uncommitted.
- 2026-10-18 **Folder arrow shape.** Square, transparent, 16px. A click expands or collapses and does not select. Uncommitted.
- 2026-10-18 **Summary layout.** The counts are one line under the title (`files · folders · size`). That line keeps its height while a small spinner shows, so the icon and the title do not jump. Uncommitted.
- 2026-10-18 **Summary page.** One status page for a folder, a mixed set, and three or more files. Three lines: files, folders, size. Two files still compare. `CHANGELOG.md` and `CLI-GUIDE.md` are in the same tree. Uncommitted.
- 2026-10-18 **Folder chrome.** The expand arrow is 16px again. A selected folder keeps the folder icon on the status page. Three or more files show their count and total size, with the same loading icon. Uncommitted.
- 2026-10-18 **Folder row.** The arrow only expands or collapses. A single click selects the folder and shows files, folders, and size from a child process, with a loading icon until it finishes. A double-click expands. Uncommitted.
- 2026-10-18 **Notice length and switch lag.** A notice is one line of at most 80 characters. The width animation no longer measures the full text on every frame. The height card is only for an action such as **Undo**. Uncommitted.
- 2026-10-18 **Notice height.** A short line such as `git-manager · bash · 5s` was opening the height card and drawing a second outline over the text. The card opens only when the line still does not fit at the widest button, or when the notice has an action. Uncommitted.
- 2026-10-18 **All window notices.** Commit, pull, and the other main-window toasts now use the repository button through `post_toast`. Preferences toasts stay on that dialog. A long notice stays one line; hover or focus opens a card on the window overlay and the header height stays put. Uncommitted.
- 2026-10-18 **Task notice.** The hole before the duration was `island_command` hexpanding. The launch ring was hidden for that notice. The line is now centered and tight, the button widens into the round shape, and the launch border pulses until the notice closes. Uncommitted.
- 2026-10-18 **Path button shape.** `header-island` was always on, with `border-radius: 999px` and `padding: 0 12px`, so the resting control was a short capsule. That class is now only while a finished task widens the button. The hint ring is 6px at rest and fully round with the notice. Height is unchanged. Uncommitted.
- 2026-10-18 **Compare polish.** Two files show 1 and 2. Worklist can open the chosen row beside the open file. Uncommitted. Soak not run.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Verbatim 2026-10-18 progress log and the duo-polish phase table (2026-10-19) |
