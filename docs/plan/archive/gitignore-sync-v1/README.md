---
title: "gitignore-sync-v1"
description: "Archived gitignore-sync-v1 phase table moved from the workboard, plus the never-built gray-by-pattern note."
version: "1.0.1"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../CHANGELOG.md
  - ../../../../CLI-GUIDE.md
last_updated: "2026-10-12"
---

# gitignore-sync-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology. Program complete.
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)
**Status:** done. **Next phase:** none.

Moved from the workboard on 2026-10-12. There was no open annex to move.

### Shipped program — gitignore-sync-v1

**gitignore-sync-v1.** One check compares the index with ignore rules before anything is written. Shipped.

### Phases — gitignore-sync-v1

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| B1s-a | Compare the index with ignore rules | `done` | `ee38d92` | Lists tracked files a rule covers and untracked files it leaves out. Nothing is written |
| B1s-b | Preview button, worker, and index write | `done` | `6f46c54` | A .gitignore preview compares on a worker. Apply and undo write the index. A lock writes nothing |
| B1s-c | Review dialog, warnings, and Undo | `done` | `aa5e280` | Stop tracking starts checked. Start tracking starts unchecked. Undo puts the index back |
| P42a | Apply refuses the app folder, and Undo checks the index | `done` | `5b6b033` | Apply writes nothing for .git-mgr. Undo writes nothing if the index changed after Apply |
| P42b | Measure PDF page sizes off the window and keep deeper folders open | `done` | `1b953b7` | Opening a PDF measures each page size on the worker. Expand keeps a folder already opened further down. The PDF fit test stays off X11 unless asked |
| P43 | Keep the Changes list live without refocus | `done` | `0fc66d2` | Edits in a closed folder show in Changes within a few seconds, even in the background. The list stays put when nothing changed. A minimised or hidden window pauses that check |
| P42b-fix | Measure every PDF page in one worker job | `done` | `ada3520` | Opening a PDF asks once for the page count and every page size. The window does not parse the file while it opens |
| P42c | Make tracking undo lock-safe | `done` | `636bc1dd` | Undo takes the index lock and writes nothing if that lock is held, the index changed, or the repository is different |
| P9 | Correct stale guides and drop unused branch helpers | `done` | `cefefd6b` | Ctrl+O opens the repository list. PDF pages are drawn one at a time. The idle button reads All commits Pushed. Unused branch helpers are gone in `c88db4af` |
| P44 | Cap PDF fit width at 100% | `done` | `233a78b3` | Fit-to-width now stops at 100% in large windows. A narrow window still fits the page width |
| P45 | Refit PDF pages right after a resize | `done` | `6f26e383` | PDF pages refit right away after leaving fullscreen |
| P43-fix | Steady live refresh and an open diff | `done` | `375ec5c0` | Editing a file that is already modified refreshes the open diff. A status read already running is left to finish, and its result is dropped |
| P42b-fix2 | Show the binary message for a corrupt PDF | `done` | `1f47be19` | A corrupt PDF says the file is binary and is not shown as text |
| P42c-fix | Lock before apply and keep index extensions | `done` | `ad87530c` | Apply takes the index lock first and checks the stamp again while that lock is held. TREE and REUC stay on Apply and Undo |
| P43-fix2 | Skip live refresh without a window manager | `done` | `d77587ff` | The live refresh test skips when X11 has no window manager. Changed, added, and new file times are read off the window |
| P46 | PDF settings gear and default zoom | `done` | `dffa317a` | A header gear sets the automatic size. Versions stays visible and does nothing on a PDF |
| P42c-fix2 | Drop stale untracked and fsmonitor extensions | `done` | `8e247445` | Untracked-cache and fsmonitor extensions are dropped on Apply and Undo. TREE and REUC stay. A stopped file still shows as untracked. A split index is left unchanged |
| P43-fix3 | Gate the X11 window-manager probe | `done` | `06934b41` | The live-refresh probe links libX11 only on Unix other than macOS. Windows and macOS return false |
| P46-tidy | Tidy the PDF settings gear | `done` | `ef6b0b92` | The gear icon ships with the app. Ctrl+Shift+V does nothing while a PDF is open. A file in a subfolder still shows as untracked |
| P47a | Put Sync tracking beside Versions | `done` | `7cd649e7` | Sync tracking sits beside Versions. The header gap follows the theme. Versions stays put |
| P47b | Highlight Sync tracking when tracking is stale | `done` | `99c6d5b2` | Sync tracking uses the accent colour while files would stop or start tracking. The hint says how many. Apply or a matching plan clears it |
| P47c | Review stop and start tracking side by side | `done` | `6b0b1126` | Sync tracking lists files to stop and start side by side. Each row shows the file and its folder. An empty list says there is nothing to change |
| P47b-fix | Cancel a tracking walk on its own | `done` | `03ddaa74` | Stopping Sync tracking and starting it again cancels the compare already running |
| P47c-fix | Fit the Sync tracking review in a narrow window | `done` | `954b73f8` | The review stays on screen in a narrow window. The header and buttons stay visible |
| P48 | Settle the Sync tracking review before layout | `done` | `78829cb4` | Shrinking the window keeps the Sync tracking review inside it. Each list shows whole rows. PDF tests wait for the sharp pass |
| P48-fix | Keep Sync tracking lists at three rows | `done` | `bcbb019b` | Each list stays at least three rows tall in a short window, and the page scrolls. A closed review does not follow a later resize |
| P48-fix2 | Free a closed Sync tracking review | `done` | `ddba1f7e` | Closing the Sync tracking review frees it |
| P48-fix3 | Free a closed Sync tracking review's lists | `done` | `063ed0f2` | Closing the Sync tracking review frees its lists and checks |
| P49 | Keep the Sync tracking review a fixed size | `done` | `a96b41b1` | The Sync tracking review is a fixed size. Stop and start stay side by side, and each list shows whole rows |
| P50 | Clear the Sync tracking description and show the accent | `done` | `59e8fd14` | Opening Sync tracking leaves the description clear, and Enter runs Apply when it can. The header button reads Sync tracking and shows the accent colour when tracking is stale |
| P50-fix | Keep the PDF page count out of release builds | `done` | `26b6561d` | Release builds omit the unused page-count helper. Tests still compare it with the open measure |
| P50b | Prove Sync tracking Enter and the stale accent | `done` | `93f34ef4` | Enter on the review uses the dialog Return path. The stale Sync tracking button matches a suggested button, and a clean one stays clear |

## Deprecated: gray-by-pattern

Shaine, 2026-10-12. Deprecated, never built, and not a board row.
It aimed to gray gitignore-matched files in the Files tab. Superseded
by the Sync tracking button, which brings tracking in line with
.gitignore as an extra step, so Files graying keeps mirroring git
exactly (tracked files stay undimmed). Never built.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | The phase table is described as moved off the workboard (2026-10-12) |
| 1.0.0 | Moved the shipped phase table off the workboard (2026-10-12) |
