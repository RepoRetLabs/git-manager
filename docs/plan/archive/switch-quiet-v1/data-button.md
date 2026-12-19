---
title: "data-button"
description: "Brief for removing the Repository data button from the header without resuming the census."
version: "1.0.1"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./OOO.md
  - ./toast-overlay.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-19"
---

# data-button

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md). **Annex:** [README.md](./README.md). Fail-first follows [testing.md](../../../../kit/rules/testing.md).

**Board row:** `data-button` is `done` in `954cf142`.

**Order:** [OOO.md](./OOO.md) §4. [toast-overlay](./toast-overlay.md) shipped in `8c035e46`. This phase does not move notices.

## Current state

`spawn_window` in `src/app/window/mod.rs` builds `repo_data`, a `gtk::Button` with tooltip `Repository data` and icon `REPO_DATA_ICON` (`dialog-information-symbolic`). It is packed with `header.pack_end` immediately before Tools. The button starts hidden. `HistoryReload.repo_data` in `src/app/window/session.rs` holds it.

`sync_repo_chrome` in `src/app/window/sidebar.rs` shows the button when a repository is open. The click in `src/app/window/session_bind.rs` calls `present_repository_data_control`. That function, in `src/host/linux/common/ui/files_tree.rs`, is the only caller of the sheet. While the empty Files page is already the repository report, the click does nothing. Otherwise it presents `repo_sheet` and leaves the open file or compare in place.

Nothing selected still paints the Repository data page through the editor empty page. That page does not depend on the header button.

`files_tab_empty_selection_shows_repository_data` requires the button’s icon, that it is visible, and that `emit_clicked` does not close a compare. `src/tools/pane_tests.rs` requires `dialog-information-symbolic` to appear once in the window source.

## Issue

The header still has a Repository data button beside Tools. The census that filled that report is deferred and stays deferred.

## Fix

1. Remove `header.pack_end(&repo_data)` and the button built in `src/app/window/mod.rs`. Remove the `repo_data` field when nothing else holds the button.
2. Remove the click in `session_bind.rs` and the `set_visible` in `sidebar.rs`. Delete `present_repository_data_control` when that click is its only caller.
3. Leave the empty-selection Repository data page. Do not add another button. The sheet that opened while a file or compare stayed open becomes unreachable. Say that in CLI-GUIDE. Do not describe this as a crash fix.

Do not resume the repository-data census. Do not change the empty-page bands, the find list, or the tally walk.

## Allow

- `src/app/window/mod.rs`: the header button, `pack_end`, and the `repo_data` field on the reload value
- `src/app/window/session.rs`: the `repo_data` field
- `src/app/window/session_bind.rs`: the click
- `src/app/window/sidebar.rs`: the visibility toggle in `sync_repo_chrome`
- `present_repository_data_control` in `src/host/linux/common/ui/files_tree.rs`, only because the click is its only caller
- Tests that require the header button, including `files_tab_empty_selection_shows_repository_data` and the `dialog-information-symbolic` count in `src/tools/pane_tests.rs`
- The `session_bind.rs` function cell in `src/app/window/README.md`, only for the sentence that Repository data opens from the header
- `CLI-GUIDE.md` and `CHANGELOG.md` in the ship change set. `SECURITY.md` only if the trust text changes

## Deny

- Resuming the repository-data census, or editing the empty-page report, the find list, or the tally walk
- A replacement header control
- A claim that this fixes a panic
- `docs/WORKBOARD.md`

## Exit

The header has no control whose tooltip is `Repository data`.

## Fail-first

Name this assertion before editing the button. Run the test alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `header_has_no_repository_data_button` | The header widget tree built for a window has no child whose tooltip is `Repository data` |

Today `spawn_window` packs that button on `reload.header`.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Shipped in `954cf142`. Links retargeted for the archive (2026-12-19) |
| 1.0.0 | Brief for the active phase (2026-12-19) |
