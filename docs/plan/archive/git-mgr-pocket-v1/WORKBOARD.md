# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-12-25
**Primary program:** `git-mgr-pocket-v1`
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
| **Goal** | Give each repository a `keep/` and `resource/` pocket under `.git-mgr`, a generated README, a per-repository tracking switch, and archive coverage for those paths. The idle and navigation pass is cancelled. The package is 0.7.6 |
| **Base** | `main` |
| **Docs** | [ARCHITECTURE.md](../../../../ARCHITECTURE.md) |
| **Annex** | [docs/plan/archive/git-mgr-pocket-v1](./README.md) |
| **Checks** | `cargo fmt --all -- --check`; `cargo clippy --offline --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `python3 src/build/test_git_mgr.py` |

### Decisions

| Rule | Owner |
|------|--------|
| The app creates `.git-mgr/keep/` and `.git-mgr/resource/` with `data/`. `keep/` is free-form. Every file under `resource/` follows that folder. Any other new top-level name under `.git-mgr/` is junk. | [mgr.rs](../../../../src/worktree/mgr.rs) |
| Files shows `.git-mgr/`, `README.md`, `data/`, `keep/`, and `resource/`. `github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`, and junk top-level names stay hidden. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |
| `.git-mgr/README.md` is generated in the kit shape. The app rewrites it only while its bytes still match. A different file is left alone. | [data.rs](../../../../src/worktree/data.rs) |
| Tracking is one right-click row on the `.git-mgr` folder, labeled `Tracking: on \| off`. The inactive word and the bar are gray. The row has no check and stays clickable. Default is off, including a clone. The GSettings ignore list stays unchanged. Off omits all of `.git-mgr/` from stage, commit, and push. On admits only `data/**`, `keep/**`, `resource/**`, and `.git-mgr/README.md`. The app writes the same split to `.git/info/exclude` and does not write `.gitignore`. Turning the switch on does not commit or push. | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) |
| Archives always pack `data/`, `keep/`, `resource/`, and `.git-mgr/README.md` for a clone and for an owned repository. A change in those four, or in the tracking switch, marks the archive stale. Junk top-level names are not packed. `github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`, and `track.json` stay unpacked. Restore unpacks the zip as it does now and sets the switch from `.git-mgr/archive.json`. | [membership.rs](../../../../src/pack/membership.rs) |
| A path stays inside the worktree. A symlink that leaves is refused. Secrets stay out of these folders. | [workdir.rs](../../../../src/worktree/workdir.rs) |
| `CHANGELOG.md` and `CLI-GUIDE.md` stay absent. The 0.7.6 bump touches only surfaces that still exist. | [Cargo.toml](../../../../Cargo.toml) |

### Phases

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| p1 | Create `keep/` and `resource/` and show them in Files | [mgr.rs](../../../../src/worktree/mgr.rs) | [p1-place.md](./p1-place.md) | done | Junk top-level names stay hidden |
| p2 | Generate `.git-mgr/README.md` and keep a matching copy fresh | [data.rs](../../../../src/worktree/data.rs) | [p2-readme.md](./p2-readme.md) | done | A custom copy is left alone |
| p3 | Add the `.git-mgr` tracking toggle and the Git split | [files_tree.rs](../../../../src/host/linux/common/ui/files_tree.rs) | [p3-track.md](./p3-track.md) | done | Idle word and bar are gray. No check column |
| p4 | Pack the four paths and record the tracking switch | [membership.rs](../../../../src/pack/membership.rs) | [p4-pack.md](./p4-pack.md) | done | Switch is in `archive.json`. A pocket edit or a flip marks the archive stale |
| p5 | Remedy idle CPU, navigation lag, and crash causes | — | [p5-speed.md](./p5-speed.md) | cancelled | Dropped before a measurement. The user will check the running app |
| p6 | Set the package version to 0.7.6 | [Cargo.toml](../../../../Cargo.toml) | [p6-version.md](./p6-version.md) | done | Live surfaces read 0.7.6. The deprecated guides stay absent |

The File cell is the product file. The Draft cell is the phase document at `docs/plan/<program>/<id>-<verb>.md`. Notes do not repeat either path.

### Progress log (newest first, max ~15 lines)

- 2026-12-25 — p6 is done. Package version is 0.7.6.
- 2026-12-25 — p6 is active. Set the package version to 0.7.6.
- 2026-12-25 — p5 is cancelled. The speed pass is dropped. The user will check the app.
- 2026-12-25 — p4 is done. Archives pack the four paths. `archive.json` records the tracking switch.
- 2026-12-25 — p4 is active. Pack the four paths and record the tracking switch.
- 2026-12-25 — `.git-mgr` tracking row grays the idle word and the bar. The menu has no check column.
- 2026-12-25 — `.git-mgr` menu starts with a tracking check. New file, New folder, and Paste are omitted.
- 2026-12-25 — `.git-mgr` menu opens with a tracking switch. New file, New folder, and Paste stay disabled. The folder is first in Files.
- 2026-12-25 — p3 is done. `.git-mgr` tracking defaults off. The menu row is `Tracking: on | off`.
- 2026-12-25 — p3 is active. Add the `.git-mgr` tracking toggle and the Git split.
- 2026-12-25 — p2 is done. `.git-mgr/README.md` is generated on open and replaced only while it still matches.
- 2026-12-25 — p2 is active. Generate `.git-mgr/README.md` and keep a matching copy fresh.
- 2026-12-25 — p1 is done. Opening a repository creates `keep/` and `resource/`, and Files lists those trees.
- 2026-12-25 — p1 is active. Create `keep/` and `resource/` and show them in Files.
- 2026-12-25 — Registered `git-mgr-pocket-v1`. No phase is active.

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
