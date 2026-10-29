---
title: "P06 validate: mdcheck and qa"
description: "Procedure and checklist for P06 of kit-cli-v0.1: implement mdcheck and the qa integrity, rules, and report modules with the escalation counter, exit codes, and JSON output. QA is one validator for both population modes."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P03-normalize.md
  - P05-render.md
  - P09-test.md
last_updated: "2026-10-25"
---

# P06 validate: mdcheck and qa

Procedure and checklist for P06 of kit-cli-v0.1: implement mdcheck and the qa integrity, rules, and report modules with the escalation counter, exit codes, and JSON output.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P03](P03-normalize.md) · [P05](P05-render.md) · [P09](P09-test.md)

## Scope

Modules `mdcheck`, `qa/integrity`, `qa/rules`, `qa/report`; command `qa` (`--format json`, `--only <id>`). Depends on P03, P04, P05.

## Approved positions copied

- **Position 5:** One validator for both population modes. One schema per file kind: durable docs get exactly the MARKDOWN-STANDARD fields; `SKILL.md` gets the pack schema; copied files are checked by hash only, and a schema failure there is a kit-defect. Body checks via `pulldown-cmark` AST: one H1, lead equals the first sentence of `description`, relative links resolve, index README is a file-to-function table. `related` on substantial docs is a WARNING only. `version` is checked for format only.
- **Position 2:** seeded files are excluded from integrity. `kit/RULES.md` is SEEDED, and qa checks that its required rows are present.
- **Position 7:** QA: read-only, full rescan each run, deterministic order (integrity first, then path, then rule). Action classes REGENERATE / AGENT_FIX / CONFLICT / OPERATOR, plus tool error and kit-defect. Stable error id = rule + path + anchor (never a line number). The same id 3 times in a row escalates to OPERATOR (counter in `.repo-kit/state`). Text prints the current error in full plus the trailer; `--format json` and `--only <id>`. JSON error fields: `id`, `action`, `class`, `path`, `line` (nullable), `message`, `fix_hint`, `next_command`. Trailer: `schema_version`, `total`, `remaining` (after a fresh rescan), `current_id`, `next_command`, `exit_code`. Zero errors: `next_command` none, exit 0. Exit codes: 0 pass, 1 agent-fixable errors remain, 2 CONFLICT/OPERATOR, 3 tool error or kit defect. A tool error never reports repo counts. CONFLICT messages always name the path, the class, what to edit instead, and the exact command.
- **Position 3:** ownership is surfaced through QA wording.

## Procedure

1. `mdcheck`: parse bodies with `pulldown-cmark`. Implement: one H1; lead paragraph equals the first sentence of `description`; relative links resolve from the file; a directory index README is a file-to-function table. Apply the durable-doc schema or the `SKILL.md` pack schema by file kind (P01). Files on the MARKDOWN-STANDARD omit list carry no frontmatter check.
2. `qa/integrity`: for copied and rendered lock entries, compare the on-disk canonical hash with the lock. On-disk hash differing from the lock is CONFLICT (P05 table). On-disk hash equal to the lock while a fresh render differs (toml values changed) is REGENERATE. This mapping of action classes to the three-way states is the plan's reading of positions 4 and 7; confirm it in `CLI-GUIDE.md` at P01. A copied file failing its schema is a kit-defect. Seeded files are skipped.
3. `qa/rules`: schema and body rules from step 1; `related` missing on a substantial doc is a WARNING; `version` format only; `kit/RULES.md` required-row check (the required rows come from kit 3.11.0 @ `9b44f1a`; list them in `CLI-GUIDE.md`).
4. `qa/report`: sort errors integrity first, then path, then rule. Assign each error its stable id (rule + path + anchor). Text mode prints the current error in full plus the trailer. `--format json` emits the error fields and trailer by exact name. `--only <id>` limits output to that id. `remaining` comes from a fresh rescan.
5. Escalation: keep a repeat counter per id in `.repo-kit/state`; the same id as current 3 runs in a row becomes OPERATOR. This counter is the only write qa makes, and it is to gitignored state, not to tracked files; record this reading of "read-only" for P10.
6. Exit codes: 0, 1, 2, 3 as above. On a tool error, print no repo counts.
7. Every CONFLICT message names the path, the class, what to edit instead, and the exact command.

## Must not

- Write any tracked file.
- Use a line number in an error id.
- Report repo counts on a tool error.
- Treat `related` as an error.
- Check `version` beyond its format.

## Checklist (declared checks)

- [ ] `cargo test --test qa qa_ordering` passes (integrity errors first, then by path, then by rule, stable across runs).
- [ ] `cargo test --test qa qa_counts` passes (`total` and `remaining` correct; `remaining` reflects a fresh rescan after a fix).
- [ ] `cargo test --test qa error_id_has_no_line_number` passes (id unchanged when lines are inserted above the error).
- [ ] `cargo test --test qa escalates_after_three_repeats` passes (third consecutive run on the same id reports OPERATOR, exit 2).
- [ ] `cargo test --test qa json_error_and_trailer_fields` passes, with insta snapshot `qa__json_output` showing exactly the 8 error fields and 6 trailer fields.
- [ ] `cargo test --test qa zero_errors_next_command_none` passes (`next_command` none, exit 0).
- [ ] `cargo test --test exit_codes` passes: `qa_pass_exits_0`, `qa_agent_fix_exits_1`, `qa_conflict_exits_2`, `qa_operator_exits_2`, `qa_tool_error_exits_3_without_counts`, `qa_kit_defect_exits_3`.
- [ ] `cargo test --test mdcheck` passes, including `one_h1`, `lead_equals_first_sentence_of_description`, `relative_links_resolve`, `index_readme_is_file_function_table`, `related_missing_is_warning_only`, `version_format_only`.
- [ ] `cargo test --test qa rules_md_required_rows` passes (seeded `kit/RULES.md` missing a required row is reported; extra adopter rows are not).
- [ ] `cargo test --test qa qa_is_read_only` passes (tracked tree byte-identical before and after `qa`).

## Done when

All checklist items pass. Set P06 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
