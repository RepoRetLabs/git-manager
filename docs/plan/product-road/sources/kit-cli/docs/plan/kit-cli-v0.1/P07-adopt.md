---
title: "P07 adopt: interview, answer, plan, apply, undo, journal"
description: "Procedure and checklist for P07 of kit-cli-v0.1: implement the non-interactive interview, repo-kit answer, and create-only adopt --questions, --plan, --apply <hash>, and --undo with an append-only journal. Plan approval is Shaine approving the plan hash in chat via Tars."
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

# P07 adopt: interview, answer, plan, apply, undo, journal

Procedure and checklist for P07 of kit-cli-v0.1: implement the non-interactive interview, repo-kit answer, and create-only adopt --questions, --plan, --apply <hash>, and --undo with an append-only journal.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P04](P04-configure.md) · [P06](P06-validate.md) · [P09](P09-test.md)

## Scope

Modules `interview`, `plan`, `journal`; commands `adopt` (`--questions`, `--plan`, `--apply <hash>`, `--undo`) and `answer`. Depends on P04, P05, P06.

## Approved positions copied

- **Position 8:** Adopt (create-only in v0.1): non-interactive interview. `adopt --questions` emits the next unanswered question with the QA-style trailer. The agent answers via `repo-kit answer <id> <value>` or the toml. Embedded versioned question schema: `id`, `prompt`, `type` (`bool`/`enum`/`string`/`path`/`list`), `options`, `default`, `required`, `validate`, `depends_on`, `maps_to`, `evidence`. Answers carry `source` (`agent-inferred`|`operator`|`default`) and `basis`; `unknown` becomes OPERATOR. `adopt --plan` is read-only and writes `.repo-kit/plan.json` (create ops only, each with `path`, `class`, `cause`, `pre-state`), with a summary first and the diff to a file. `adopt --apply <plan-hash>` refuses if the hash mismatches, the repo changed, or the tree is dirty; it never overwrites existing targets, never deletes, never moves, never rewrites history; it writes an append-only journal, and `adopt --undo` replays it in reverse. Plan approval in v0.1 = Shaine approves the plan hash in chat via Tars and the agent passes that exact hash. Any restructure the AI proposes is output as a WORKBOARD program proposal, not applied.
- **Position 9:** The CLI never runs `git commit`. It prints a suggested commit type/scope, with no new trailer.
- **Position 1:** `plan.json` and the journal live in gitignored `.repo-kit/`, never in the lock.
- **Resolution log, plan approval:** TTY rejected (agents drive via shell); approval file rejected (agent-forgeable).
- **Resolution log, restructure:** create-only plan/apply with journal/undo; restructure goes to a WORKBOARD program.

## Procedure

1. `interview`: load the embedded, versioned question set. Resolve `depends_on`. Find the next unanswered required question from `[answers]` in `repo-kit.toml`.
2. `adopt --questions`: print that one question (id, prompt, type, options, default, evidence) followed by the QA-style trailer (P06), with `next_command` set to the matching `repo-kit answer <id> <value>`. When all are answered, `next_command` points at `adopt --plan`.
3. `answer <id> <value>`: validate against the question's `type`, `options`, and `validate`; write to `[answers]` in `repo-kit.toml` with `toml_edit`, recording `source` and `basis` and `question_set_version`. An answer of `unknown` produces an OPERATOR item (exit 2 under the P06 exit scheme).
4. `adopt --plan`: read-only on the tracked tree. Compute create ops only, each with `path`, `class`, `cause`, `pre-state`. Write `.repo-kit/plan.json`. Print the summary first, then the plan hash; write the full diff to a file under `.repo-kit/` and print its path. A target that already exists is not a create op.
5. Restructure: the CLI has no restructure op. Any restructure the AI proposes is output by the agent as a WORKBOARD program proposal, not applied, and never enters `plan.json`.
6. Approval handoff: the agent sends the plan hash to Tars; Shaine approves that hash in chat; the agent runs `adopt --apply <that exact hash>`. The CLI has no TTY prompt and reads no approval file.
7. `adopt --apply <hash>`: refuse (no writes) if the hash does not match `plan.json`, if the repo changed since the plan, or if the git tree is dirty. Otherwise create each target via the P03 atomic path, never overwriting an existing target, never deleting, never moving, never rewriting history. Append each op to the journal before and after it is applied. Update the lock. Print the suggested commit type/scope; do not commit; add no new trailer.
8. `journal`: append-only file under `.repo-kit/`.
9. `adopt --undo`: replay the journal in reverse to return the tree to its pre-apply state. Removing files that apply created is the reversal of a create, not a delete op in the plan; note this reading for P10.

## Must not

- Prompt on a TTY or accept an approval file.
- Include any op other than create in `plan.json`.
- Overwrite, delete, or move an existing target on apply; rewrite git history.
- Run `git commit` or add a commit trailer.
- Apply a restructure.
- Implement partial apply or an `accept` command (deferred).

## Checklist (declared checks)

- [ ] `cargo test --test adopt questions_emits_next_unanswered_with_trailer` passes (insta snapshot `adopt__questions_first`).
- [ ] `cargo test --test adopt answer_records_source_basis_and_question_set_version` passes.
- [ ] `cargo test --test adopt unknown_answer_is_operator` passes (exit 2).
- [ ] `cargo test --test adopt plan_is_read_only_and_create_only` passes (tracked tree byte-identical; every op in `plan.json` is a create with `path`, `class`, `cause`, `pre-state`).
- [ ] `cargo test --test adopt plan_apply_undo_fixture` passes on the fixture repo: plan, apply with the printed hash, tree matches expected snapshot `adopt__applied_tree`, undo returns the tree byte-identical to the pre-apply state.
- [ ] `cargo test --test adopt apply_refuses_hash_mismatch` passes (non-zero exit, no writes).
- [ ] `cargo test --test adopt apply_refuses_repo_changed` passes (non-zero exit, no writes).
- [ ] `cargo test --test adopt apply_refuses_dirty_tree` passes (non-zero exit, no writes).
- [ ] `cargo test --test adopt apply_never_overwrites_existing_target` passes.
- [ ] `cargo test --test adopt journal_is_append_only` passes.
- [ ] `cargo test --test adopt apply_does_not_commit` passes (`git rev-parse HEAD` unchanged; suggested commit type/scope printed; no trailer).

## Done when

All checklist items pass. Set P07 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
