---
title: "workboard-log-2026-10"
description: "Workboard progress-log lines and the finished Phase 8 plan, moved verbatim when the log was trimmed to the newest clone lines."
version: "1.2.0"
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

- 2026-10-14 **clone.** Step 11d: the Clone panel opens from the header, the sidebar, and Ctrl+D on a window-owned queue (1.541.0). Next is 11e.
- 2026-10-14 **clone.** Step 11d0: a linked clone blocks every push until Detach. Supersedes build-order v2.1 L433, R10.3, and R10.4 own-remotes-while-linked (1.540.0). Next is 11d.
- 2026-10-14 **docs.** Workboard archive pack: preview-registry PR1-PR8 archived, Primary is clone, older log lines moved to workboard-log-2026-10 (1.539.0).
- 2026-10-14 **tests.** T1: six tests that failed only in full runs now wait on conditions or count per window; no accepted flakes remain (1.538.0). Next is 11d0.
- 2026-10-14 **clone.** Clone step 11c: Pull shows the guided choice for staged app data that GitHub also changed, and the Push pause runs Pull off the UI thread (1.537.0). Next is 11d.
- 2026-10-14 **clone.** Clone step 11b: Pull on a linked clone fetches, refreshes clone.json with a 5 s anonymous lookup and logs that a pull update ran (1.536.0). Next is 11c.
- 2026-10-14 **clone.** Clone step 11a: Push goes through the push-back guard and shows the reason before any network step; clone.json reading is live (1.535.0). Next is 11b.
- 2026-10-14 **clone.** Clone step 10: a cloned repo never pushes back to its source, matched by URL and kept after Detach, test-only until step 11 (1.534.0). Next is clone step 11.
- 2026-10-14 **clone.** Clone step 9b: Pull refreshes clone.json on a linked clone, folded into the merge or one commit on top, no stars, test-only until step 11 (1.533.0). Next is clone step 10.
- 2026-10-14 **clone.** Clone step 9a: a staged file that also changed on GitHub gets Keep mine, Take theirs or Open in editor, test-only until step 11 (1.532.0). Next is clone step 9b.
- Clone step 9a copy: the buttons Keep mine / Take theirs / Open in editor and the side-by-side plain-label layout are Shaine-approved (2026-10-13, via Tarz);
  the column labels, heading, Take theirs warning and Cancel are Tarz defaults pending Shaine.
- 2026-10-14 **clone.** Clone step 8: a clone writes .git-mgr/data/clone.json (source, About, stars), committed once with the creation commit or on top (1.531.0). Next is clone steps 9-14.
- 2026-10-14 **clone.** Clone step 7c: Clone checks each line anonymously with a spinner, and bad line numbers turn red (1.530.0). Next is clone steps 8-14.
- 2026-10-13 **clone.** Clone steps 1-7 are done (1.529.0). The panel queues every URL with per-item cancel and retry, still test-only until step 11. Next is clone steps 8-14.
- 2026-10-13 **clone.** Clone step 7a: cancel stops Clone & Archive before the zip is published (1.528.0). Next is clone step 7b, then steps 8-14.
- 2026-10-13 **clone.** Clone step 6: the Clone panel is in place but not yet user-visible (wired in step 11) (1.527.0). Next is clone steps 7-14.
- 2026-10-13 **clone.** Clone step 5: shared progress area and Cancel all (1.526.0, `345c53a6`). Next is clone steps 6-14.
- 2026-10-13 **clone.** Clone step 4: a new .git-mgr/data is committed once, app-written files only (1.525.0, `bb423bda`, `04298a7d`, `bd64b52c`). Next is clone steps 5-14.
- 2026-10-13 **clone.** Clone step 3: `.git-mgr/data` is normal repo content and staged data is set aside on Pull (1.525.0, `02d877c4`).
- 2026-10-13 **clone.** Clone step 2: URL parser and anonymous public check (1.524.0, `00998c72`). HTTPS github.com only; private, missing and rate-limited lines are told apart. PVd and PVb PASS.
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

FP-C is done. FP-D is done (B2, D2, D2b). BUG-20b, BUG-22, and BUG-23 are done. PV is closed. Build order v2.1 is approved 2026-10-13. The order below is kept as it stood on the board.

Shaine approved this order. The living list stays [bugs.md](../../../research/archive/bugs.md).

| Order | Work |
|-------|------|
| 6 | FP-C. Dialog starting focus (C4). Done |
| parked | Files choosing media or binary themselves (B3), and the cached-status note (E1). A1 is already covered by B4c |
| after | PV flakes, then clone steps 1-14. BUG-23 is done. Dirty .git-mgr data on Pull is decided. BUG-21 approve is a later override warning |

## Document history

| Version | Notes |
|---------|--------|
| 1.2.0 | Moved completed clone steps 8-11d log lines and finished bug-fix note verbatim from WORKBOARD 1.544.0 (2026-10-14) |
| 1.1.0 | Moved eight more clone lines (steps 2-7c) verbatim when 1.543.0 trimmed the log (2026-10-14) |
| 1.0.0 | Trimmed the workboard progress log to the newest clone lines and moved the finished Phase 8 plan here (2026-10-14) |
