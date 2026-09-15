---
title: "Stashed files + GitHub composer — OOO"
description: Analysis of stacked stash-view patches, why Review each does not leave the view, why the commit composer still leaks, and the single-owner layout fix.
version: "3.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../../CLI-GUIDE.md
  - ../../../SECURITY.md
  - ../../../src/app/window/files_changes.rs
  - ../../../src/app/window/sidebar.rs
  - ../../../src/app/window/history_list.rs
last_updated: "2026-09-14"
---

# Stashed files + GitHub composer — OOO

## What is wrong

GitHub **Stashed files** was patched as a series of flags (`stash_compare`, `stash_review`, `stash_review_continue`, `stash_files_open`) that each paper over a refresh race. Those flags fight:

| Symptom | Cause |
|---------|--------|
| After the last Keep, Stashed files stays open (empty / ghost rows) | `fill_stashes` **skips rebuild** while `stash_files_open`. `files == 0` never runs, so the view never closes. |
| Commit composer still appears in Stashed files | Composer is a **sibling** of `stash_files_stack` on `commits_page`. Hiding it is a `set_visible` race against `sync_changes_layout` (`composer.set_visible(true)` on a dirty tree). The widget is still in the same column as the stash list. |
| Click select dies after ~300ms | Opening git2 queues `schedule_local_refresh`. `fill_changes` always calls `fill_stashes`, which `clear_listbox` + `stash_current.replace(None)`. New rows have no `selected` class. |

The skip-rebuild hold (v2.1) fixed select at the cost of never exiting. Composer `set_visible(false)` in `set_stash_files_open` cannot win if a later layout sets it true, and cannot win structurally while composer is not inside the “changes” stack page.

## GitHub layout (today)

```text
commits_page
  stash_files_stack
    "changes"  → Unstaged / Staged lists
    "stashed"  → stash file list + Unstash all
  undo_bar     → Undo last commit | Stashed files
  composer     → commit card   ← always a sibling
```

Stashed files only swaps the **list**. Composer and undo_bar stay. Visibility is a boolean fight, not a parent.

## GitHub layout (must)

```text
commits_page
  stash_files_stack
    "changes"  → Unstaged / Staged lists + composer
    "stashed"  → stash file list + Unstash all
  undo_bar     → Undo last commit | Stashed files (return)
```

Composer cannot paint in Stashed files. No `set_visible` race.

## Composer owner

One function, `sync_composer_visible`:

Show only when GitHub tab, sidebar is Changes, status is dirty and not conflicted, and Stashed files is **not** open.

Call from `sync_changes_layout` and `set_stash_files_open`. Do not scatter `composer.set_visible(true)` elsewhere on that pane.

## `fill_stashes` policy

| State | Rebuild list? |
|-------|----------------|
| `stash_review` is Some (Keep in progress) | **No.** Keep removes rows. |
| Stashed files open, browse only | **Yes.** Preserve `stash_current` and re-highlight that path. |
| Stashed files closed | **Yes.** |
| After rebuild, `files == 0` | **Leave** Stashed files (`leave_stash_files_view`). |

Do **not** skip rebuild solely because `stash_files_open`. That is what trapped the user after the last Keep.

## Leave Stashed files

`leave_stash_files_view`:

- `stash_review = None`, `stash_review_continue = false`
- `clear_stash_compare_chrome`
- `set_stash_files_open(false)` (stack → `changes`)
- `sync_changes_layout` so GitHub lists + composer match status

Call when:

- `fill_stashes` counts zero paths
- Unstash-all chain has no stashes left
- User toggles Stashed files off (already)

After the last Keep, `stash_review` is cleared **before** `stash_pop_resolved` → `refresh_changes` → `fill_stashes` rebuilds from disk → zero paths → leave.

## Must

| # | Change |
|---|--------|
| 1 | Composer is a child of the GitHub **changes** stack page, not a sibling of Stashed files. |
| 2 | `sync_composer_visible` is the only GitHub-tab owner of composer visibility. |
| 3 | `fill_stashes` skips rebuild only while `stash_review` is Some. Browse rebuilds and re-highlights `stash_current`. |
| 4 | `leave_stash_files_view` after empty stash list, empty unstash-all chain, or user toggle off. Last Keep therefore returns to GitHub lists. |
| 5 | `sync_changes_layout` still must not `restore_change_preview` / `show_none` while Stashed files is open. |
| 6 | Same-changeset tests (layout oracle, fill skip, leave, composer owner). Domain A/B + `cargo test --all-targets`. |

## Must not

- Skip `fill_stashes` for the whole time Stashed files is open.
- `composer.set_visible(true)` from a path that does not go through `sync_composer_visible`.
- Leave `stash_files_open` true after the last stash is applied.
- Restore a GitHub Before/After over Stashed vs Latest while that view is open.

## Order of operations

| Step | Work | Verify |
|------|------|--------|
| 1 | Move composer under `changes` stack page | Oracle: `changes_page.append(&composer)`; not `commits_page.append(&composer)` |
| 2 | `sync_composer_visible` | Oracle: GitHub dirty, not stashed, not conflicted |
| 3 | `fill_stashes` review-only skip; preserve `stash_current` | Oracle + unit path |
| 4 | `leave_stash_files_view`; call from empty fill and unstash-all end | Oracle: apply path / `files == 0` |
| 5 | Layout skip restore while stashed | `stash_files_view_open` in `sync_changes_layout` / `restore_change_preview` |
| 6 | CLI-GUIDE / CHANGELOG; fmt, clippy, audit, `cargo test --all-targets` | Gates |

---

## Document history

| Version | Notes |
|---------|--------|
| 3.0.0 | Composer parent + fill policy + leave view (2026-09-14) |
| 2.1.0 | Stashed files browse: list rebuild deselect + delayed composer |
| 2.0.0 | Live-refresh wipe after SM already in tree |
| 1.0.0 | Keep click-through / empty remaining |
