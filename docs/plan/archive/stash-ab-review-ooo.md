---
title: "Stashed vs Latest review close-out — OOO"
description: Debug of Unstash Review each closing immediately after a passing run-dev certify, and the order of operations that keeps Stashed vs Latest on screen until Keep.
version: "2.1.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../CLI-GUIDE.md
  - ../../../SECURITY.md
  - ../../../src/app/window/files_changes.rs
  - ../../../src/app/window/history_list.rs
  - ../../../src/app/window/repo_watch.rs
last_updated: "2026-09-14"
---

# Stashed vs Latest review close-out — OOO

## Debug (from `./src/build/run-dev.sh`)

Certify pre/post **OverallPass=true**. Meson wraps **release** cargo; CSS/UI is compiled in. The binary the operator launched therefore includes the session SM (current / remaining / done / armed). Close-out after that launch is **not** a Domain A/B miss.

| Warning | Meaning for this bug |
|---------|----------------------|
| `stashed` unused in the duplicate dialog | Bulk “Keep stashed” is easy to miss; not the close-out |
| `stash_duplicate_file_body` unused | Per-file AlertDialog review was replaced by A/B; leftover |
| `stash_wrap` unused | Layout holder; not the close-out |
| `stash_pop` unused | UI uses `stash_pop_resolved` only |
| Other unused GitHub / Tools symbols | Unrelated |

Those do not fail the build. Two **independent** close-out mechanisms exist. v1.0.0 covered only the first. The operator still seeing a flash after the SM landed is the second.

## Failure sequence

### A — Session SM (v1; Keep click-through)

1. Unstash → `inspect_stash_pop` finds ≥1 `Diverge`.
2. Dialog **Review each** → `start_stash_ab_review`.
3. First `show_next` takes the only path (`remaining` empty) and paints A/B.
4. A second `show_next` (Keep as window default, or leftover `preview.current_path`) treated empty remaining as **done** and called `stash_pop_resolved`.

Mitigation in tree: `stash_review_should_apply(!current, remaining==0, decided>0)`; Keep uses `session.current`; Keep hidden until `armed` (200ms).

### B — Live refresh wipe (v2; still open after A)

1. Unstash click runs `inspect_stash_pop` (git2 opens `.git` + worktree reads). `start_repo_watch` monitors the git dir. That read often queues `schedule_local_refresh` (**300ms**).
2. Duplicate dialog is on screen. Refresh may already have run `restore_change_preview` behind it (GitHub Before/After or `show_none`).
3. **Review each** → `load_stash_vs_worktree_sides` (another git2 open) → paint Stashed vs Latest → **another** 300ms debounce.
4. `run_local_refresh` → `reload_history_scope` (`show_none` when History was ever loaded) → `refresh_changes` → `fill_changes` → `sync_changes_layout` → **`restore_change_preview`**.
5. `restore_change_preview` ignores stash state:
   - `changes.current` is None → **`show_none()`** (empty canvas = “closed immediately”).
   - `changes.current` is the last GitHub path → **`show_sides` of that file** (A/B replaced).
6. `fill_stashes` on every fill also `stash_current.replace(None)`, so the stash row highlight dies even if preview survived.

Keep never runs. The stash is still in `.git`. The comparison is gone. This matches certify-green + “last issue not fixed.”

Click-through (A) can still fire if Keep is a default widget. v2 also sets `sensitive` / `can-target` false until armed.

### C — Stashed files browse (select dies; composer delayed)

Opening **Stashed files** or clicking a row runs git2 (`list_stashes` / `load_stash_vs_worktree_sides`). That queues the same 300ms `schedule_local_refresh`. `fill_changes` **always** calls `fill_stashes` first. Skip was only `stash_review.is_some()`, so browse (no review session) still:

1. `clear_listbox(stashes)` — new row widgets, CSS `selected` gone.
2. `stash_current.replace(None)` — next click is treated as a first click; activate+GestureClick can look dead for a frame.
3. `sync_changes_layout` on a dirty tree does `composer.set_visible(true)` — commit box appears ~300ms after entering Stashed files (set_stash_files_open had hidden it).
4. Clean tree path can `show_none()` unless `stash_compare` is already set.

Hold while `stash_files_open`: skip `fill_stashes` rebuild; `sync_changes_layout` keeps composer hidden and does not restore GitHub preview.

## Must

| # | Change |
|---|--------|
| 1 | Session has `current` (on screen), `remaining` (not shown), `done`, `armed`. Apply only when `current` is none, `remaining` is empty, and `done` is non-empty. |
| 2 | Keep uses `session.current.path`. Ignore Keep until `armed`. Buttons `visible` + `sensitive` + `can-target` only when armed. No GTK `suggested-action` on Keep. |
| 3 | Set `preview.stash_compare` **before** the git2 load that paints A/B (so a queued 300ms refresh cannot win). |
| 4 | `stash_review_holds_preview`: `stash_compare` **or** `stash_review` is Some. `restore_change_preview` returns. `reload_history_scope` skips `show_none`. Clean-tree `sync_changes_layout` skips `show_none`. `show_change_sides` does not steal the pane. |
| 5 | Duplicate dialog: **Review each** is the suggested default. Bulk Unstash stays available. Use the Keep-stashed checkbutton. |
| 6 | Stash file click paints **Stashed vs Latest** (`load_stash_vs_worktree_sides`). Same hold while `stash_compare`. |
| 7 | Repo switch / unload clears `stash_review` and stash chrome, then `show_none`. |
| 8 | Same-changeset tests for apply/keep predicates **and** the hold helper; Domain A/B + `cargo test --all-targets`. |
| 9 | While `stash_files_open`, do not rebuild the stash list or show the commit composer. |

## Must not

- Call `stash_pop_resolved` from the first `show_next`.
- Use GTK `suggested-action` on Keep (window default after the dialog).
- Apply a review with `done` empty.
- Let GFileMonitor / History reload / GitHub reselect dismiss an in-progress Stashed vs Latest view.
- Rebuild the Stashed files list or show the commit composer while that view is open.
- Treat certify unused-import warnings as the close-out.

## Order of operations

| Step | Work | Verify |
|------|------|--------|
| 1 | Policy: `stash_review_should_apply`, `stash_review_keep_allowed`, `stash_review_holds_preview` | Unit tests |
| 2 | `StashReview { current, remaining, done, armed }`; set `stash_compare` before load | Remaining empty + current Some ⇒ stay |
| 3 | `restore_change_preview` / `reload_history_scope` / clean layout / `show_change_sides` honor the hold | Oracle strings |
| 4 | Keep `set_stash_keep_visible` also `sensitive` + `can-target`; 200ms arm | No apply on Review click |
| 5 | Dialog default **review**; Keep CSS only; `stashed` checkbutton used | Oracle |
| 6 | File row → stash vs worktree A/B | `load_stash_vs_worktree_sides` |
| 7 | L4 CLI-GUIDE/CHANGELOG; gates | fmt, clippy, audit, `cargo test --all-targets` |

---

## Document history

| Version | Notes |
|---------|--------|
| 2.1.0 | Stashed files browse: list rebuild deselect + delayed composer (2026-09-14) |
| 2.0.0 | Live-refresh wipe (restore / `show_none` / 300ms git dir watch) after SM already in tree (2026-09-14) |
| 1.0.0 | Close-out debug + OOO (Keep click-through / empty remaining) |
