# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-12-25
**Primary program:** files-tree-v1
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
| **Goal** | Files tree guide lines, plus menu actions to open a path in the Tools terminal, open it in GNOME Files, show still-image size on Properties, zip one path, and activate a Python virtual environment |
| **Base** | `main` |
| **Docs** | [ARCHITECTURE.md](../../../../ARCHITECTURE.md) |
| **Annex** | [docs/plan/archive/files-tree-v1](./README.md) |
| **Checks** | `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `cargo test --all-targets` |

### Decisions

| Rule | Owner |
|------|--------|
| A folder click uses that folder. An empty-area click uses the open repository root. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| A many-row selection does not gain these verbs. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| Open in terminal and Activate each open a new Tools terminal tab. An existing tab keeps its directory. | [terminal.rs](../../../../src/host/linux/common/tools/terminal.rs) |
| GNOME Files opens through `gio open` on the jailed absolute path. Open in Files and Open in Terminal share one section. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |
| A file menu Open asks, then hands that jailed file to the system handler. A held file is not launched. | [launch.rs](../../../../src/host/linux/common/preview/launch.rs) |
| Every path stays inside the worktree. A symlink that leaves the worktree is refused. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| Compress asks for one zip name, writes that zip beside one file or folder, skips `.git`, and refuses when that zip already exists. The row shows progress while the write stays off the GTK thread. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| A virtual environment is a visible directory that contains `pyvenv.cfg`. The name does not matter. The result is remembered with that directory's mtime, and an unchanged directory is not checked again. `└─ /activate` sits under Open in Terminal when `bin/activate` is there. It opens a new terminal in the parent and types `source <name>/bin/activate` into that shell. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |
| Properties adds width and height for still images the linked `image` and `resvg` crates can read, and created time when the filesystem has a birth time. No new media crate. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| Lines, Characters, and Longest line stay off a non-text file. A still image has a GNOME comment. An image right-click offers Fit, Actual size, and Measure. Measure drags a pixel span on the image. A gap on any side shows that side's pixel count in the margin. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |
| Guide lines run from each expanded folder arrow through its visible descendants, with a horizontal stroke to each direct child. A collapsed folder draws none. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |

### Phases

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| p1 | Draw tree guide lines on expanded folders | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | [p1-guide.md](./p1-guide.md) | done | Lines follow visible descendants only |
| p2 | Open the target path in a new Tools terminal | [terminal.rs](../../../../src/host/linux/common/tools/terminal.rs) | [p2-terminal.md](./p2-terminal.md) | done | Empty area uses the repository root |
| p3 | Open the target path in GNOME Files | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | [p3-reveal.md](./p3-reveal.md) | done | Same target rule as the terminal |
| p4 | Add still-image size and created time on Properties | [workdir.rs](../../../../src/worktree/workdir.rs) | [p4-properties.md](./p4-properties.md) | done | Side gaps sit in the margin. Measure ruler and M |
| p5 | Zip one file or folder beside itself | [workdir.rs](../../../../src/worktree/workdir.rs) | [p5-compress.md](./p5-compress.md) | done | Extract sits at the bottom. Ratio is the percent. A folder source ends with / |
| p6 | Mark a Python virtual environment and add Activate | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | [p6-venv.md](./p6-venv.md) | done | `pyvenv.cfg` is remembered with the directory mtime |

The File cell is the product file. The Draft cell is the phase document at `docs/plan/<program>/<id>-<verb>.md`. Notes do not repeat either path.

### Subset

Suite repair for the 2026-12-24 run (`2477/2477`, 13 failed, 3 ignored, exit 101). This is not a second program. Those 13 are fixed.

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| s1 | Clear the shared GitHub login after the Center key test and before the signed-out checks | [center_keys.rs](../../../../src/app/window/center_keys.rs) | — | done | `octocat` stayed on the GTK thread |
| s2 | Expect Up to date when that linked clone is already even with its remote | [clone_panel_live_tests.rs](../../../../src/app/window/clone_panel_live_tests.rs) | — | done | Same rule as `linked_current_disables_update` |
| s3 | Upgrade `serde_json` and `url` past the four advisories | [Cargo.lock](../../../../Cargo.lock) | — | done | `git2` stays 0.20.2 for Debian libgit2 |
| s4 | Close the editor path when the open file has been deleted | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | — | done | That path only. A failed stream is not reloaded from disk |
| s5 | Drop Local only when Detach removes the source link | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | — | done | The source-path cache survived Detach |
| s6 | Read the search-page clipboard again when the text format is not ready | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | — | done | The markdown text was already correct |
| s7 | Slice the path label at `fn paint_header(` | [editor_tests.rs](../../../../src/host/linux/common/worktree/editor_tests.rs) | — | done | `fn paint_header_pin` matched first |
| s8 | Find `show_change_sides` and the stash decision in the real functions | [pane_tests.rs](../../../../src/tools/pane_tests.rs) | — | done | The oracle hit a search string in `preview_host.rs` |
| s9 | Ignore `load_preview` inside the name `reload_preview` | [workdir_tests.rs](../../../../src/worktree/workdir_tests.rs) | — | done | The identifier is the preview reload |

### Progress log (newest first, max ~15 lines)

- 2026-12-25 — `p4` stays done. A measure gap on the top, right, bottom, or left shows that side's pixel count in the margin. A side that touches the image shows none. Width and height stay inside the selection. The suite was `2500/2500`, passed 2497, failed 0, ignored 3, 254.75s.
- 2026-12-25 — `p6` stays done. `└─ /activate` sits under Open in Terminal. The new Tools tab types `source <name>/bin/activate` into the interactive shell. The suite was `2498/2498`, passed 2495, failed 0, ignored 3, 253.51s.
- 2026-12-25 — `p6` is done. A visible directory with `pyvenv.cfg` uses the terminal icon. Activate sits above Open in Terminal when `bin/activate` is there, and sources it in a new Tools tab opened in the parent. The mark stays in session memory with the directory mtime. The suite was `2498/2498`, passed 2495, failed 0, ignored 3, 254.11s.
- 2026-12-25 — `p6` stays active. `pyvenv.cfg` is stat'd once per directory. The result stays with that directory's mtime, so an unchanged folder is not checked again. Activate still needs `bin/activate`.
- 2026-12-25 — `p6` is active. A visible directory with `pyvenv.cfg` is a virtual environment, whatever its name. Activate is offered when `bin/activate` is there. The check is one stat while that row is listed.
- 2026-12-25 — `p5` is done. Extract and Cancel sit at the bottom of the preview, so the zipper figures stay centered with Repository data. Ratio is the percent only. A folder source ends with `/`. The release build has no warnings. The suite was `2497/2497`, passed 2494, failed 0, ignored 3, 243.82s.
- 2026-12-25 — `p5` is done. A finished zip keeps the figure bands: Files, Saved, and Source, then Uncompressed, Compressed, and Ratio, with Extract under them. The suite was `2497/2497`, passed 2494, failed 0, ignored 3, 267.72s.
- 2026-12-24 — `p5` is done. The accent line leaves when the zip finishes, even if that path was already listed. The preview uses the repository figure bands, and a status refresh keeps the zip selected. The suite was `2496/2496`, passed 2493, failed 0, ignored 3, 244.77s.
- 2026-12-24 — `p5` is done. The accent line clears when the zip finishes. A `.zip` file offers Extract instead of Compress, including the preview button, and writes a folder named after the zip. The suite was `2496/2496`, passed 2493, failed 0, ignored 3, 258.64s.
- 2026-12-24 — `p5` is active again. The accent line clears when the zip finishes. A `.zip` file offers Extract instead of Compress, including the preview button, and writes a folder named after the zip.
- 2026-12-24 — `p5` is done. Compress asks for one zip name, writes it beside one file or folder, and shows a gray row and a preview card while that write stays off the GTK thread. The suite was `2494/2494`, passed 2491, failed 0, ignored 3, 256.29s.
- 2026-12-24 — `p5` is active. Compress asks for the zip name, then writes it beside one file or folder while a gray row and a preview card show progress.
- 2026-12-24 — `p4` is done. The measure tint stays on the image. The readouts stay inside the selection. A still image uses a Measure button, and M toggles it. The suite was `2489/2489`, passed 2486, failed 0, ignored 3, 256.29s.
- 2026-12-24 — `p4` is done. Measure numbers stay inside the rectangle. The tint and border sit outside the counted pixels. Escape clears the rectangle, and the next Escape deselects the image. The suite was `2489/2489`, passed 2486, failed 0, ignored 3, 245.43s.
- 2026-12-24 — `p4` is done. The image menu drops Versions and the check column. Open and Properties are separate sections. Measure handles resize the span, a drag inside moves it, and width and height sit on the edges. The suite was `2487/2487`, passed 2484, failed 0, ignored 3, 244.34s.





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
