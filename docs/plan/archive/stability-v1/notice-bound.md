---
title: "notice-bound"
description: "Brief for one capped notice on the repository button and a single parent for a custom title."
version: "1.0.3"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../research/stability-assessment-a.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-15"
---

# notice-bound

**Board row:** `notice-bound` is `done` in `ccbf8d26`.

**Evidence:** [stability-assessment-a](../../../research/stability-assessment-a.md) §3. The custom-title parent was confirmed in `island.rs` `fill_island_card` and `present_github_session_invalid`.

## Current state

`post_toast` in `src/app/window/island.rs` adds every non-empty toast to `island_toast_sink` and pushes it onto `island_queue`. The sink is an `adw::ToastOverlay` that is never placed in the window. `add_toast` still starts that toast’s dismiss timer. The queue has no cap and no coalesce.

`show_island_latest` paints the latest title on `path_button`, sets the `+N` badge, replaces the button’s accessible label, announces, and animates the width. Dismiss runs that path again. `path_button` is the repository-list toggle. `island_take_activate` consumes the click while a notice is showing.

`present_github_session_invalid` in `src/app/window/github_auth.rs` sets a custom title. `fill_island_card` appends that same widget onto `island_card_custom` after `add_toast` has parented it.

`os-notifications` is the retained terminal key. It does not gate `post_toast`. The window’s parented `reload.overlay` is a different surface. A few call sites already use it. This phase does not move notices there.

No panic from the queue length or the badge is in the source.

## Issue

Every notice rewrites the control that opens the repository list, and a burst schedules one hidden-overlay timer per toast. The invalid-session notice also attaches one widget in two parents.

## Fix

Show one current notice on the existing island. Coalesce identical titles. Cap `island_queue`. Drop the per-toast hidden-overlay timer and keep a single island timeout. Parent a custom title in one place so the invalid-session control has one parent. `path_button` still opens the repository list while a notice is showing.

Choose a small cap and record it next to the queue. Do not read the cap from `os-notifications`.

## Allow

- `src/app/window/island.rs`
- `src/app/window/island_tests.rs`
- `present_github_session_invalid` in `src/app/window/github_auth.rs`, and the test that already covers that toast
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set

## Deny

- Replacing the island with `reload.overlay` or with a desktop notification
- Reading or writing the `os-notifications` key
- Editor save and `load_history_then`
- A claim, in CLI-GUIDE or CHANGELOG, that this change fixes a panic
- `docs/WORKBOARD.md`

## Exit

Posting more than the cap does not grow `island_queue` past the cap. A second toast with the same title does not add a second row. The invalid-session custom title has one parent. The repository button still toggles the list while a notice is showing.

## Fail-first

Name these tests before editing the production path. Run each one alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `island_queue_stops_at_cap` | After more distinct titles than the cap, `island_queue.len()` is at most the cap |
| `identical_title_does_not_add_a_second_row` | Two `post_toast` calls with the same title leave `island_queue.len()` at 1 |
| `session_invalid_custom_title_has_one_parent` | After the invalid-session toast is posted and the card is filled, the custom title is a descendant of `island_card_custom` and is not a descendant of `island_toast_sink` |

Assert queue length and parent directly. Do not use the dismiss timer as the proof.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | Links retargeted for the archive (2026-12-15) |
| 1.0.2 | Shipped in `ccbf8d26` (2026-12-15) |
| 1.0.1 | Board row is active (2026-12-15) |
| 1.0.0 | Brief for a capped repository-button notice (2026-12-15) |
