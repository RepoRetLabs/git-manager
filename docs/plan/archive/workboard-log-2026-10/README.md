---
title: "workboard-log-2026-10"
description: "Workboard progress-log lines and the finished Phase 8 plan, moved verbatim when the log was trimmed to the newest clone lines."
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
last_updated: "2026-10-14"
---

# workboard-log-2026-10

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology.
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md) (progress log: newest first, trim to ~15 lines)

Moved from the workboard on 2026-10-14. Lines are verbatim, newest first.

## Progress log lines

- 2026-10-13 **clone.** Clone step 1: anonymous clone access (1.523.0, `d7dea6b0`). A public clone sends no token, helper, prompt, or SSH key.
- 2026-10-13 **bug-fix.** BUG-23b is done (1.522.1, `644be152`). Undo, stash delete, and discard hunk use the tested builders. Enter in the Delete name field does not delete.
- 2026-10-13 **bug-fix.** BUG-23 is done (1.522.0, `3cfdcdeb`, `8c5a4e50`). Enter runs Save anyway, Push, Pull, Restore, and Commit. Other confirms stay on Cancel. Next is PV, then clone steps 1-14.
- 2026-10-13 **bug-fix.** BUG-22 is done (1.521.0, `09043ea1`). Caret refocus tests wait until the window is active. Next is PV, then BUG-23, then clone steps 1-14.
- 2026-10-13 **bug-fix.** BUG-20b is done (1.520.0, `30fac53d`). An open merge stays open when .git-mgr still has uncommitted changes. Next is PV, then BUG-22, BUG-23, then clone steps 1-14.
- 2026-10-13 **bug-fix.** Open-measure PDF waits and the Worklist pick wait are fixed (`266b2867`, `97fa606b`). The pump hang guard is 5s (`7a52145f`). PV stays open (1.519.0).
- 2026-10-13 **bug-fix.** Hollow scans match the real svg_risk_denied calls (`faf2517c`). PV stays open (1.518.0). Order: PV, BUG-20b, BUG-22, BUG-23, then clone steps 1-14. v2.1 is approved.
- 2026-10-13 **bug-fix.** Paint tests match the svg_risk_denied call (1.517.0, `f8b0693a`). The media allow is dead_code only. The approve step still waits on Shaine.
- 2026-10-13 **bug-fix.** BUG-21 scan and binary start are done (1.516.0, `8137e3a6`). A script or an event handler opens as binary. The approve step waits on Shaine.
- 2026-10-13 **bug-fix.** BUG-19 is done (1.515.0, `8f7cf6a9`). Enter starts Clone and Clone & Archive. Escape still cancels. Progress dialogs stay on Cancel.
- 2026-10-13 **bug-fix.** Conflicted .git-mgr paths stay in status (1.514.0, `95fb8c78`). Pull keeps that merge open. Dirty .git-mgr/data on Pull still waits on Shaine.
- 2026-10-13 **bug-fix.** FP-C is done (1.513.0). Dialog starting focus uses `focus_dialog_start`. The composer field captures its text view weakly.
- 2026-10-13 **bug-fix.** BUG-11 is done (1.512.0). Icon licence text names CC-BY-SA-4.0 and older copyright stanzas drop website lines. Commit `61e1fcec`. Three PV timing flakes are named.
- 2026-10-13 **bug-fix.** The plain path hides the Worklist bar (1.511.2). It stays unmapped until Worklist is in use. Dismiss follows the bar itself.
- 2026-10-13 **bug-fix.** Tests guard the open Worklist bar (1.511.1). It stays on the overlay, Versions keeps its place, and dismiss follows that rect.
- 2026-10-13 **bug-fix.** BUG-3 and BUG-18 are done (1.511.0). The open Worklist bar overlays the Tools pane and Versions. Commit `c90bb794`.

## Phase 8 plan (finished)

FP-C is done. The order below is kept as it stood on the board.

Shaine approved this order. The living list stays [bugs.md](../../../research/bugs.md).

| Order | Work |
|-------|------|
| 6 | FP-C. Dialog starting focus (C4). Done |
| parked | Files choosing media or binary themselves (B3), and the cached-status note (E1). A1 is already covered by B4c |
| after | PV flakes, then clone steps 1-14. BUG-23 is done. Dirty .git-mgr data on Pull is decided. BUG-21 approve is a later override warning |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Trimmed the workboard progress log to the newest clone lines and moved the finished Phase 8 plan here (2026-10-14) |
