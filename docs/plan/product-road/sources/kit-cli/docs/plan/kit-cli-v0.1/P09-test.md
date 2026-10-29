---
title: "P09 test: handoff (c) test matrix"
description: "Procedure and checklist for P09 of kit-cli-v0.1: confirm every test named in handoff artifact (c) exists, runs, and passes under cargo test on the pinned toolchain. Each (c) item maps to declared test names from P03–P08."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P03-normalize.md
  - P05-render.md
  - P06-validate.md
  - P07-adopt.md
  - P10-report.md
last_updated: "2026-10-25"
---

# P09 test: handoff (c) test matrix

Procedure and checklist for P09 of kit-cli-v0.1: confirm every test named in handoff artifact (c) exists, runs, and passes under cargo test on the pinned toolchain.

**Related:** [handoff](HANDOFF.md) · [P03](P03-normalize.md) · [P05](P05-render.md) · [P06](P06-validate.md) · [P07](P07-adopt.md) · [P10](P10-report.md)

## Scope

Handoff required artifact (c): "Tests: insta golden tests per template, run-twice byte-identical, regen idempotence, the three-way decision table, frontmatter strictness (dup keys, yes/no coercion, BOM), qa ordering and counts, exit codes, adopt plan/apply/undo on a fixture repo, and dirty-tree refusal." Dev crates: `insta`, `assert_cmd`.

The phases write these tests as they go. P09 audits that the full matrix is present and green, fills any gap, and captures the `cargo test` summary for P10.

## Matrix

| Handoff (c) item | Declared test | Command | Written in |
|------------------|---------------|---------|------------|
| insta golden tests per template | one snapshot per embedded template, `render_golden__<template-name>` | `cargo test --test render_golden` and `cargo insta test --check` | P05 |
| run-twice byte-identical | `run_twice_byte_identical` | `cargo test --test determinism` | P05 |
| regen idempotence | `regen_idempotent` | `cargo test --test regen regen_idempotent` | P05 |
| three-way decision table | `three_way_decision_table` (one case per row of the P05 table) | `cargo test --test regen three_way_decision_table` | P05 |
| frontmatter strictness: dup keys | `rejects_duplicate_keys` | `cargo test --test frontmatter_strict` | P03 |
| frontmatter strictness: yes/no coercion | `rejects_yes_no_coercion` | `cargo test --test frontmatter_strict` | P03 |
| frontmatter strictness: BOM | `rejects_bom` | `cargo test --test frontmatter_strict` | P03 |
| qa ordering | `qa_ordering` | `cargo test --test qa qa_ordering` | P06 |
| qa counts | `qa_counts` | `cargo test --test qa qa_counts` | P06 |
| exit codes | `qa_pass_exits_0`, `qa_agent_fix_exits_1`, `qa_conflict_exits_2`, `qa_operator_exits_2`, `qa_tool_error_exits_3_without_counts`, `qa_kit_defect_exits_3` | `cargo test --test exit_codes` | P06 |
| adopt plan/apply/undo on a fixture repo | `plan_apply_undo_fixture` | `cargo test --test adopt plan_apply_undo_fixture` | P07 |
| dirty-tree refusal | `apply_refuses_dirty_tree` | `cargo test --test adopt apply_refuses_dirty_tree` | P07 |

Other tests declared in P02–P08 checklists also run under `cargo test`; they support those phases and are not additional handoff requirements.

## Procedure

1. Confirm the pinned toolchain is active (`rustup show active-toolchain`).
2. Confirm every test in the matrix exists by name: `cargo test -- --list` and check each name appears.
3. Add any missing matrix test before running the suite.
4. Run `cargo test` for the whole workspace. Then run `cargo insta test --check` to confirm no pending or changed snapshots.
5. Run the full suite a second time to confirm results are stable (determinism).
6. Save the `cargo test` summary lines (passed / failed / ignored per test binary) for P10.

## Must not

- Accept new snapshots blindly (`cargo insta accept`) to make a run pass; a snapshot change is reviewed against the P01 specs.
- Mark a matrix test `#[ignore]`.

## Checklist (declared checks)

- [ ] `cargo test -- --list` output contains every declared test name in the matrix.
- [ ] `cargo test` exits 0 with 0 failed and 0 ignored matrix tests.
- [ ] `cargo insta test --check` exits 0 (no pending snapshots).
- [ ] The number of `render_golden__*` snapshots equals the number of embedded templates.
- [ ] A second `cargo test` run gives the same pass counts.
- [ ] The `cargo test` summary is saved for P10.

## Done when

All checklist items pass. Set P09 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
