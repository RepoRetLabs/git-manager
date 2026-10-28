---
title: "p13 — Ctrl+Click opens the other pane"
description: "Ctrl+Click on a Markdown link opens the target in the other pane. Read CONTROL_MASK on press; fall back to the seat keyboard device."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ../../../../../WORKBOARD.md
  - ./p14-duo-pane-reuse.md
  - ../../../../../../kit/rules/code-density.md
last_updated: "2026-10-27"
---

# p13 — Ctrl+Click opens the other pane

A link in the left pane opens in the right; a link in the right pane opens in the left. In Preview | Editor, Ctrl+Click replaces the Editor pane with the target in the two-file view (existing intended behavior). All of it is in `src/host/linux/common/markdown/preview.rs`. Do not add a new leaf until a structure ruling.

**Related:** [PLAN](../../PLAN.md) · [research board](../../WORKBOARD.md) · [live board](../../../../../WORKBOARD.md) · [p14](./p14-duo-pane-reuse.md) · [code-density](../../../../../../kit/rules/code-density.md)

## From the log

| Issue | Explanation | Recommendation |
|-------|-------------|----------------|
| Ctrl is lost at link activation | The link label's own GTK click gesture claims the sequence on press, which denies the capture-phase `GestureClick`, so `released` never fires and the Ctrl flag stays false | Read `CONTROL_MASK` in the capture gesture's `pressed` handler. Treat `n_press` 1 as authoritative. Consume and clear the flag in `activate-link` |
| The fallback never sees Ctrl | The fallback reads `seat.pointer().modifier_state()`, which is always 0 | Fall back to the seat's keyboard device. That also covers Ctrl+Enter |
| Inside a compare, Ctrl+Click replaces the clicked pane | Same root cause as the lost Ctrl flag. No separate downstream change | With the press-time Ctrl flag fixed, a link in the left pane opens in the right, and a link in the right pane opens in the left |

## Acceptance

- A fail-first pure-function test: press modifiers, `n_press`, and fallback in; Ctrl bool out.
- A headless test where Ctrl activation from the main nav, compare-left, and compare-right calls `on_open_other` with the correct side and never calls `on_open_path`.
- A source-shape guard against `seat.pointer()` in the fallback.
- A manual Wayland check covering single Preview, Preview | Editor, and both compare panes.
- A manual check that a Ctrl+Click from the parked single view with Tools narrow does not dismiss the parked pair.
- Gates: `cargo fmt --check`, kit clippy, `cargo test` for the phase filter, plus `CLI-GUIDE.md` and `CHANGELOG.md` updates when a click changes.

## File size

| File | Total lines | Note |
|------|-------------|------|
| `src/host/linux/common/markdown/preview.rs` | 1,749 (about 1,740 product) | Soft 800 / hard 1,500 non-test ([code-density.md](../../../../../../kit/rules/code-density.md)). Report only; not a gate. It is not split on size alone |

## Open items (blocked)

- Structure ruling (one job per module) for `preview.rs` before any new leaf.
- Narrow-Tools parked-pair manual check: confirm that `apply_duo_link` (which branches on `compare_paths()`, not `compare_showing()`) does not dismiss or overwrite a parked pair.
- Whether `p13` stays as an ID in markdown-enhancement-2.

## Waits on

Nothing in the helper chain. Pair with `p14` for the one-to-two reuse path. No new leaf until the structure ruling.
