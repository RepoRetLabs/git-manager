---
title: "switch-quiet-v1 — program annex"
description: "Archived switch-quiet-v1 annex. Shipped behavior is in CLI-GUIDE and CHANGELOG."
version: "1.0.6"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ./OOO.md
  - ./idle-retain.md
  - ./toast-overlay.md
  - ./data-button.md
  - ../../../../kit/rules/workboard.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# switch-quiet-v1

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; switch-quiet-v1 is complete.

**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md). Fail-first follows [kit/rules/testing.md](../../../../kit/rules/testing.md).

**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md) (no root `PLAN.md`)

| Field | Value |
|-------|--------|
| **Program id** | `switch-quiet-v1` |
| **Status** | complete / archived |
| **Next phase** | none |
| **L4 owners to update on ship** | [CLI-GUIDE.md](../../../../CLI-GUIDE.md) and [CHANGELOG.md](../../../../CHANGELOG.md). [SECURITY.md](../../../../SECURITY.md) only when a phase changes the trust write-up |

## Contents of this annex

| File | Function |
|------|----------|
| [README.md](./README.md) | Annex status, next phase, and the link back to the workboard |
| [OOO.md](./OOO.md) | Goals, order, allow lists, and the steps for every phase |
| [switch-guard.md](./switch-guard.md) | Shipped brief for moving history and file tokens with the open |
| [switch-io.md](./switch-io.md) | Shipped brief for building the open view off the UI thread |
| [idle-wake.md](./idle-wake.md) | Shipped brief for stopping unfocused polls, header ticks, and the idle history drain |
| [idle-retain.md](./idle-retain.md) | Shipped brief for dropping off-screen undo, preview, and search buffers, and for re-arming the unfocused archive |
| [toast-overlay.md](./toast-overlay.md) | Shipped brief for moving notices onto the window toast overlay and off the repository button |
| [data-button.md](./data-button.md) | Shipped brief for removing the Repository data button beside Tools |

Every phase brief is in this folder. The live board does not point here.

## Order

Run the board’s `active` row only.

1. `switch-guard` — drop stale history, line stats, status, and debounced file work at the moment the open generation moves.
2. `switch-io` — the open worker returns the stash list, the root rows, and the ignore snapshot. The UI thread only builds widgets.
3. `idle-wake` — stop the clocks that still fire while the user is away. The history drain waits for `switch-guard`.
4. `idle-retain` — drop buffers that are not on screen, and defer the 120s archive while unfocused.
5. `toast-overlay` — remove the notice queue on the repository button. Toasts stay on the existing overlay.
6. `data-button` — remove the Repository data button beside Tools.

## Rules

1. Do not edit `docs/WORKBOARD.md` from a phase. The parent sets status and the commit SHA.
2. Start a brief only when its row is `active`.
3. One allow list per phase. A file shared with a later brief is edited only for this brief’s exit.
4. Promote shipped behavior to CLI-GUIDE and CHANGELOG in the same change set as the phase. This annex is not that contract.
5. Do not claim a phase fixed a panic. No abort site is identified.
6. Do not add a crate, shell out to `git`, fetch on switch, or open a socket from a timer.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | Program complete. data-button shipped in `954cf142`. Archived (2026-12-19) |
| 1.0.5 | toast-overlay shipped in `8c035e46`. Next phase is data-button (2026-12-19) |
| 1.0.4 | idle-retain shipped in `c138dfb1`. Next phase is toast-overlay (2026-12-19) |
| 1.0.3 | idle-wake shipped in `b5e8cdba`. Next phase is idle-retain (2026-12-18) |
| 1.0.2 | switch-io shipped in `8f388c0f`. Next phase is idle-wake (2026-12-18) |
| 1.0.1 | switch-guard shipped in `b7deeb8e`. Next phase is switch-io (2026-12-18) |
| 1.0.0 | Open the annex. Next phase is switch-guard (2026-12-18) |
