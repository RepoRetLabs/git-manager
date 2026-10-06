---
title: "Git Manager — bugs backlog"
description: Living defect list. Add as found; revisit after Phases 6 and 7. Not kit law.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./git-manager-feature-enhancement-list.md
  - ./README.md
  - ../WORKBOARD.md
last_updated: "2026-10-05"
---

# Git Manager — bugs backlog

Living list of defects found during use. **Revisit after Phases 6 and 7** (Archive / export, Media viewers). Phase 8 (Bug fix) in the [enhancement list](./git-manager-feature-enhancement-list.md) points here.

Not kit law. No secrets. One row per issue; expand under the table when needed.

## How to add

Tell Tarz (or edit this file): short title, where it shows up, expected vs actual, and severity if known (`blocker` / `major` / `minor` / `nit`).

## Open

| ID | Title | Area | Severity | Notes | Found |
|----|-------|------|----------|-------|-------|
| B1 | F2 / rename: select basename only | Files | major | Rename should auto-select the field name (not the extension) so the user can type and press Enter to finish. | 2026-10-05 |
| B2 | Esc closes GitHub Center | GitHub Center | minor | Allow Esc to dismiss / close GitHub Center (Ctrl+Shift+O). | 2026-10-05 |
| B3 | Worklist dropdown clipped over Tools pane | Worklist / Tools | major | With Tools pane open, Worklist (Ctrl+B) dropdown top (file name + clear-all pin) is cut off and does not overlay the Tools pane. | 2026-10-05 |
| B4 | GitHub tab empty-click preview flicker | GitHub / preview | major | Selecting empty space cycles preview between “No local changes” and “Select a file”; harden for a stable empty selection state. | 2026-10-05 |
| B5 | Expand/Collapse all: selection-scoped + freeze guard | Files | major | Expand/Collapse all should expand only the selected directory when one is selected. Guard against freezing when expanding many / thousands of directories. | 2026-10-05 |
| B6 | Ctrl+B then Enter rapid: wrong Worklist navigation | Worklist | major | Rapid Ctrl+B then Enter sometimes fails to navigate to the intended selection. | 2026-10-05 |
| B7 | Scroll lock on selected files | Files / Tools | major | Some files prevent scrolling when selected; can happen with Tools pane open, or after external file update (temporary scroll lock). Cause unknown. | 2026-10-05 |
| B8 | Click-outside to leave Tools pane focus | Tools | major | Deselection while Tools pane is active: clicking outside the terminal/Tools pane should deactivate it so other shortcuts work again. | 2026-10-05 |

## Parked / deferred

| ID | Title | Area | Why parked | Found |
|----|-------|------|------------|-------|
| | | | | |

## Done

| ID | Title | Fixed in | Notes |
|----|-------|----------|-------|
| | | | |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Added B1–B8 from Shaine (2026-10-05) |
| 1.0.0 | Scaffold for post–Phase 6/7 revisit (2026-10-05) |
