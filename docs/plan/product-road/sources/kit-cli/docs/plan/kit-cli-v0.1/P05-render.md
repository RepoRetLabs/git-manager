---
title: "P05 render: templates, three-way regen, eject, status"
description: "Procedure and checklist for P05 of kit-cli-v0.1: implement deterministic rendering, the regen three-way check with --check and --force, eject, and status [path]. Ownership is surfaced through status and CONFLICT wording, never in-file markers in markdown."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P04-configure.md
  - P06-validate.md
  - P09-test.md
last_updated: "2026-10-25"
---

# P05 render: templates, three-way regen, eject, status

Procedure and checklist for P05 of kit-cli-v0.1: implement deterministic rendering, the regen three-way check with --check and --force, eject, and status [path].

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P04](P04-configure.md) · [P06](P06-validate.md) · [P09](P09-test.md)

## Scope

Module `render`; commands `regen` (`--check`, `--force`), `eject`, `status [path]`. Depends on P03 and P04.

## Approved positions copied

- **Position 4:** Regen: three-way check. Overwrite atomically (tempfile then rename) only if the on-disk hash equals the lock; otherwise CONFLICT, then `eject` or `regen --force`. `regen --check` prints a diff (`similar`) and writes nothing. Deterministic: embedded templates, `minijinja` with no env/time/random, `BTreeMap`, sorted walks via `git ls-files` or `ignore`, normalize before hashing.
- **Position 2:** copied (hash-checked, verbatim kit copy set), rendered (rendered from toml values), seeded (written once; excluded from integrity and the three-way check).
- **Position 3:** No in-file markers in markdown. Headers are allowed only in non-markdown files. Ownership is surfaced through `status [path]` and QA wording.
- **Position 7 (CONFLICT wording):** CONFLICT messages always name the path, the class, what to edit instead, and the exact command.
- **Resolution log:** UI/UX concurred with no markdown markers on the condition of `status <path>` plus full CONFLICT wording.

## Three-way decision table

This is the table P09 tests. It restates position 4; it does not add outcomes.

| Class | On-disk hash vs lock hash | Flag | Outcome |
|-------|---------------------------|------|---------|
| copied / rendered | equal | none | Atomic overwrite with the fresh output (byte-identical when nothing changed) |
| copied / rendered | differs | none | CONFLICT; nothing written; message names path, class, what to edit instead, and the exact `repo-kit eject <path>` / `repo-kit regen --force` command |
| copied / rendered | differs | `--force` | Atomic overwrite |
| copied / rendered | any | `--check` | Print diff (`similar`); write nothing |
| seeded | any | any | Excluded from the three-way check; not regenerated |

Not specified by the handoff, recorded as open items for P01 and P10: behavior when a lock entry's file is missing on disk; the exit code `regen` uses on CONFLICT (position 7 defines exit codes for qa, where CONFLICT is 2).

## Procedure

1. `render`: load templates from the embedded kit only. Configure `minijinja` with no environment, time, or random sources. Feed values from `repo-kit.toml` through `BTreeMap`. Normalize (P03) before hashing.
2. Copied files: emit the verbatim kit copy and hash its canonical form.
3. Non-markdown rendered or copied files may carry an ownership header; markdown files never carry a marker.
4. `regen`: implement the decision table above. All writes use the P03 atomic path. Update the lock entry hash after a successful write.
5. `regen --check`: print the diff with `similar`; write nothing (no file, no lock, no state).
6. `eject`: the handoff names it only as the CONFLICT resolution path beside `regen --force`. Implement the narrowest reading recorded in `CLI-GUIDE.md` at P01 and report it in P10.
7. `status [path]`: print the path's class, source, kit version, and whether the on-disk hash matches the lock; with no path, print the same for every lock entry in sorted order.
8. CONFLICT text: always the path, the class, what to edit instead (for a rendered file, the `repo-kit.toml` value), and the exact command.

## Must not

- Read environment variables, the clock, or randomness during rendering.
- Write markers into markdown.
- Overwrite when the on-disk hash differs from the lock, unless `--force`.
- Run `git commit`.

## Checklist (declared checks)

- [ ] `cargo test --test render_golden` passes with one insta snapshot per embedded template, named `render_golden__<template-name>`; `cargo insta test --check` reports no pending snapshots.
- [ ] `cargo test --test determinism run_twice_byte_identical` passes (two full renders of a fixture produce identical bytes).
- [ ] `cargo test --test regen regen_idempotent` passes (regen twice; second run writes no changed bytes and lock is unchanged).
- [ ] `cargo test --test regen three_way_decision_table` passes, with one case per row of the table above.
- [ ] `cargo test --test regen check_writes_nothing` passes (tree and lock byte-identical before and after `regen --check`).
- [ ] `cargo test --test regen conflict_message_names_path_class_edit_and_command` passes.
- [ ] `cargo test --test status` passes, including `status_path_shows_class_and_hash_state`.
- [ ] A test asserts no rendered markdown file contains an ownership marker (declared name: `no_markers_in_markdown`).

## Done when

All checklist items pass. Set P05 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
