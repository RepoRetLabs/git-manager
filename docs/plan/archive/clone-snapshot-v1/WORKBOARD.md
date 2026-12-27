# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-12-26
**Primary program:** clone-snapshot-v1
**Rules:** [kit/RULES.md](../../../../kit/RULES.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

Primary program `—` means no program is registered.

An authorized commit updates this file before that commit is created, and files it only for a named program with no phase `open`, `active`, or `blocked`. The boundary rule is the one [kit/RULES.md](../../../../kit/RULES.md) names.

## Instruct

| When | Procedure |
|------|-----------|
| No program is registered, and the work has phases | [register](../../../../kit/skills/kit-workboard-register/SKILL.md) |
| A phase is the work about to start | [advance](../../../../kit/skills/kit-workboard-advance/SKILL.md) |
| A phase is finished, dropped, or parked | [close](../../../../kit/skills/kit-workboard-close/SKILL.md) |
| An authorized commit is about to be created | [archive](../../../../kit/skills/kit-workboard-archive/SKILL.md) |

Open the procedure that row links. It does that edit and stops. [kit/RULES.md](../../../../kit/RULES.md) requires these links.

## Active program

| Field | Value |
|-------|--------|
| **Goal** | A linked clone keeps one source snapshot and a history depth the user sets, default 0, and an archive restore keeps that choice |
| **Base** | `main` |
| **Docs** | [git-mgr-dir.md](../../../project_build/git-mgr-dir.md) |
| **Annex** | [docs/plan/archive/clone-snapshot-v1](./README.md) |
| **Checks** | `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `cargo test --all-targets` |

### Decisions

| Rule | Owner |
|------|--------|
| A linked clone records one snapshot and a history depth. A new clone defaults to depth 0. | [clone_record.rs](../../../../src/worktree/clone_record.rs) |
| A missing `depth` stays a full history. Existing clones are not rewritten. | [clone_record.rs](../../../../src/worktree/clone_record.rs) |
| `depth` 0 stores the snapshot commit and no parents. `depth` N stores that commit plus N parents. All omits `depth` and stays a full fetch. | [resolve.rs](../../../../src/git/resolve.rs) |
| Depth, pin, snapshot subject, and snapshot time live in `.git/git-manager/clone.json`. `.git-mgr/github/` stays an unpacked cache. | [git-mgr-dir.md](../../../project_build/git-mgr-dir.md) |
| A limited clone fetches the default branch only and does not download tags. | [resolve.rs](../../../../src/git/resolve.rs) |
| A pinned clone shows no update badge. Update from source asks before it leaves the pin. An unpinned update fetches the new tip at the stored depth and does not walk commits that were never stored. | [repo_panel.rs](../../../../src/app/window/repo_panel.rs) |
| The calendar loads the visible month, then the chosen day, then that commit's message. Each step drops the previous request. | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) |
| The clone dialog edits depth and snapshot on the selected public GitHub URL line. Each line clones with its own choice. | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) |
| The History dropdown sets depth. Its label is Commit history. A higher step uses commits already stored, and fetches only the rest. A lower step asks, then the list drops commits outside the limit. Files, the snapshot, and the pin stay. A locked date turns the clock blue. | [history_list.rs](../../../../src/app/window/history_list.rs) |
| The snapshot calendar checks out a chosen date from at most two commit pages. A day with no loaded commit uses the newest loaded commit before it. Use current follows the latest source. An older commit is pinned. The depth stays. | [snapshot_calendar.rs](../../../../src/app/window/snapshot_calendar.rs) |
| Detach still only removes the link. Choose Snapshot Date sits above it and opens the same calendar. | [library_picker.rs](../../../../src/app/window/library_picker.rs) |
| A repository the user can edit stays a full clone. Local-only files and the cannot-commit rule stay as they are. | [resolve.rs](../../../../src/git/resolve.rs) |

### Phases

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| p1 | Record depth and pin on the private clone record | [clone_record.rs](../../../../src/worktree/clone_record.rs) | [p1-record.md](./p1-record.md) | done | Absent depth stays a full history |
| p2 | Fetch a new linked clone at that depth | [resolve.rs](../../../../src/git/resolve.rs) | [p2-limit.md](./p2-limit.md) | done | Default branch only. No tags |
| p3 | Choose the depth on the clone URL row | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) | [p3-choose.md](./p3-choose.md) | done | Default selection is 0 |
| p4 | Update from source at the stored depth | [remote.rs](../../../../src/git/remote.rs) | [p4-update.md](./p4-update.md) | done | No walk of commits that were never stored |
| p5 | Mark the visible month with commit days | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) | [p5-month.md](./p5-month.md) | done | One month per request |
| p6 | Pick one day's commit and pin the snapshot | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) | [p6-pin.md](./p6-pin.md) | done | Clone still waits for the confirm press |
| p7 | Load earlier commits from History | [history_list.rs](../../../../src/app/window/history_list.rs) | [p7-earlier.md](./p7-earlier.md) | done | Commit history sets depth. The clock locks a snapshot date. Depth changes leave the files |
| p8 | Offer the same depth control on Detach | [library_picker.rs](../../../../src/app/window/library_picker.rs) | [p8-detach.md](./p8-detach.md) | done | Detach only removes the link. Choose Snapshot Date sits above it |
| p9 | Choose depth and snapshot on the selected URL line | [clone_panel.rs](../../../../src/app/window/clone_panel.rs) | [p9-lines.md](./p9-lines.md) | done | The selected line is a Files row. The accent band leaves the URL on the text-box fill. A short gap sits between that box and the clock mark. A dark gap sits under each entry. The add row uses `list-add-symbolic` |

The File cell is the product file. The Draft cell is the phase document at `docs/plan/<program>/<id>-<verb>.md`. Notes do not repeat either path.

### Progress log (newest first, max ~15 lines)

- 2026-12-26 — A history step no longer fails when another ref points at a missing parent. Stored commits satisfy the step. A locked snapshot turns the History clock blue. A clean linked clone shows that commit's date, with a padlock when the date is locked. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2564 passed, 0 failed, 3 ignored.
- 2026-12-26 — An empty snapshot date uses the newest loaded commit before it. The day mark is centered on the number. Lowering Commit history, including to 0, removes those rows from History. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2561 passed, 2 failed, 3 ignored. `s3_select_and_copy_during_load` missed a clipboard format, and `returning_to_a_repo_keeps_both_files_scrolled` read scroll 0. Both pass alone and do not read the calendar or the history depth.
- 2026-12-26 — Refined the snapshot date dialog. The actions match the 34px buttons. The month stops after two commit pages, and a dotted day confirms that date. Use current follows the latest source. A rate limit keeps the days already shown. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2562 passed, 0 failed, 3 ignored.
- 2026-12-26 — Refined `p7` and `p8`. Commit history names the depth dropdown. The snapshot calendar locks a date from History and from the menu above Detach. An older date is pinned. The latest commit stays unpinned. Detach still only removes the link. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2561 passed, 0 failed, 3 ignored.
- 2026-12-26 — Refined `p7` and `p8`. History uses the depth dropdown. A higher step fetches. A lower step asks, then hides commits outside the limit. Detach only removes the link. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2560 passed, 0 failed, 3 ignored.
- 2026-12-26 — Refined `p9`. A short accent gap sits between the text box and the line clock. `cargo fmt` was applied. The clone panel tests were 59 passed, 0 failed.
- 2026-12-26 — Refined `p9`. The selected URL line is a Files row. The accent band leaves the URL on the text-box fill, and a dark gap sits under each entry. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2559 passed, 0 failed, 3 ignored.
- 2026-12-26 — Refined `p9`. The selected URL line is one quiet row plate across the URL box. The URL keeps the normal text color. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2559 passed, 0 failed, 3 ignored.
- 2026-12-26 — Refined `p9`. The selected URL line is a full-width Files row band, and the URL stays a normal text entry. One add row with `list-add-symbolic` sits under the last line. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2558 passed, 0 failed, 3 ignored.
- 2026-12-26 — `p9` is done. The clone dialog edits depth and snapshot on the selected public GitHub URL line. The History dropdown and the clock sit on the help row. The URL box is full width. No selection leaves those controls inactive. A line that is not at depth 0, or that has a chosen commit, shows a clock mark on its right. Each line clones with its own depth and snapshot. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2556 passed, 1 failed, 3 ignored. `collapsed_edit_waits_for_focus_and_an_unfocused_window_does_not_poll` armed the status poll while unfocused. It passes alone and does not read the clone dialog.
- 2026-12-26 — Advanced `p9`. The clone dialog edits depth and snapshot on the selected URL line.
- 2026-12-26 — Added `p9`. The clone dialog will edit depth and snapshot on the selected URL line. The phase stays open.
- 2026-12-26 — `p8` is done. Detach from GitHub source shows the history-depth dropdown. Set depth raises with the same fetch as Load earlier commits, or records a lower limit and leaves the commits on disk. Files, `base`, and `pinned` stay. Cancel leaves the depth the dialog opened with. Detach still only removes the link. Restore Link keeps the pin and the depth. `cargo fmt --check` and kit clippy passed. `cargo test --all-targets` was 2555 passed, 1 failed, 3 ignored. `source_update_rejects_tracking_change_during_tip_check` left the branch lookup at 0 calls. It passes alone and does not read the Detach depth.
- 2026-12-26 — Advanced `p8`. The Detach dialog gains the history-depth dropdown. Cancel leaves the depth. Detach still only removes the link.






## Deferred

| ID | Note |
|----|------|
| — | — |

## Not on this board

| Concern | Where |
|---------|--------|
| Session order | `AGENTS.md` |
| Agent notepad | `MEMORY.md` |
| Purpose and framework | `ARCHITECTURE.md` |
| Kit law | `kit/RULES.md` |

Check a phase off by setting its status. A registered program replaces the `—` rows.
