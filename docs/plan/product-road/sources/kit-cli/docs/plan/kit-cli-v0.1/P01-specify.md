---
title: "P01 specify: specs before code"
description: "Procedure and checklist for P01 of kit-cli-v0.1: write the frontmatter schemas, normalization spec, toml and lock formats, question schema, and CLI-GUIDE.md before any code. No Rust is written in this phase."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - README.md
  - P02-scaffold.md
  - P06-validate.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-25"
---

# P01 specify: specs before code

Procedure and checklist for P01 of kit-cli-v0.1: write the frontmatter schemas, normalization spec, toml and lock formats, question schema, and CLI-GUIDE.md before any code.

**Related:** [handoff](HANDOFF.md) · [index](README.md) · [P02](P02-scaffold.md) · [P06](P06-validate.md) · [workboard](../../../WORKBOARD.md)

## Scope

Handoff required artifact (a): "Specs first, before code." Five deliverables:

1. A machine-readable frontmatter schema per file kind.
2. A canonical normalization spec.
3. The `repo-kit.lock` and `repo-kit.toml` formats.
4. The question schema.
5. `CLI-GUIDE.md`, the public contract: commands, flags, error classes, JSON schema, exit codes, versioned.

The handoff names only `CLI-GUIDE.md` by filename. The location and serialization of the other four specs are not set by the handoff; the executor chooses them, lists them in `CLI-GUIDE.md`, and reports the choice in P10.

## Approved positions this phase must encode

Copied from the handoff; the specs state these, they do not re-decide them.

### Frontmatter schema per file kind (position 5)

- One schema per file kind.
- Durable docs get exactly the MARKDOWN-STANDARD fields: `title`, `description`, `version`, `status` (`draft` | `current` | `deprecated`), `doc_type` (`readme` | `other`), `last_updated` (`YYYY-MM-DD`), optional `related`.
- `SKILL.md` gets the pack schema.
- Copied files are checked by hash only; a schema failure there is a kit-defect.
- Strict frontmatter: starts at byte 0, no BOM, one doc, no dup keys, anchors or tags, no YAML 1.1 coercion.
- `related` on substantial docs is a WARNING only. `version` is checked for format only.
- Body checks (for the contract, enforced in P06): one H1, lead equals the first sentence of `description`, relative links resolve, index README is a file-to-function table.

Source for the durable-doc field table and omit list: `kit/MARKDOWN-STANDARD.md` in kit 3.11.0 @ 9b44f1a. Source for the pack schema: the `SKILL.md` frontmatter shape in the same kit commit.

### Canonical normalization spec (position 4)

Normalize before hashing: UTF-8, LF, one trailing newline, no trailing whitespace. The spec states this as the canonical form whose hash goes in the lock.

### `repo-kit.toml` format (position 1)

Root `repo-kit.toml` is agent/human-owned. It holds: fill values, declared check, skill set, `[answers]` keyed by question id with `question_set_version`, and AI-adapted criteria mappings. Facts are declared here (position 10). Answers carry `source` (`agent-inferred` | `operator` | `default`) and `basis` (position 8).

### `repo-kit.lock` format (positions 1, 2, 10)

Root `repo-kit.lock` is CLI-owned only. It holds: `lock_version`, kit version and source commit, detected facts, and one sorted entry per path `{class, source, kit_version, hash of canonical form, regen_cmd}`. `class` is one of `copied`, `rendered`, `seeded` (REGION deferred to v0.2). No writer field (dropped for v0.1; implied by class). The gitignored `.repo-kit/` holds state (repeat counters), `plan.json`, and journal; none of it goes in the lock.

### Question schema (position 8)

Embedded, versioned. Fields: `id`, `prompt`, `type` (`bool` / `enum` / `string` / `path` / `list`), `options`, `default`, `required`, `validate`, `depends_on`, `maps_to`, `evidence`. An answer of `unknown` becomes OPERATOR.

### `CLI-GUIDE.md` public contract (positions 3, 4, 6, 7, 8, 9)

- Commands and flags: `adopt` (`--questions`, `--plan`, `--apply <hash>`, `--undo`), `answer <id> <value>`, `qa` (`--format json`, `--only <id>`), `status [path]`, `regen` (`--check`, `--force`), `eject`, `fmt`.
- Action classes: REGENERATE / AGENT_FIX / CONFLICT / OPERATOR, plus tool error and kit-defect.
- Stable error id = rule + path + anchor (never a line number). The same id 3 times in a row escalates to OPERATOR (counter in `.repo-kit/state`).
- JSON error fields: `id`, `action`, `class`, `path`, `line` (nullable), `message`, `fix_hint`, `next_command`.
- Trailer: `schema_version`, `total`, `remaining` (after a fresh rescan), `current_id`, `next_command`, `exit_code`. Zero errors: `next_command` none, exit 0.
- Exit codes: 0 pass, 1 agent-fixable errors remain, 2 CONFLICT/OPERATOR, 3 tool error or kit defect. A tool error never reports repo counts.
- CONFLICT messages always name the path, the class, what to edit instead, and the exact command.
- Ownership is surfaced through `status [path]` and QA wording; no in-file markers in markdown; headers only in non-markdown files.
- `fmt` is agent-invoked only and does not reorder frontmatter keys.
- Plan approval: Shaine approves the plan hash in chat via Tars and the agent passes that exact hash.
- The CLI never runs `git commit`; it prints a suggested commit type/scope, with no new trailer.
- The guide is versioned.

## Procedure

1. Read `kit/MARKDOWN-STANDARD.md` and the `SKILL.md` frontmatter shape from repo-kit at `9b44f1a` (read-only; do not edit the repo-kit repo).
2. Write one machine-readable schema per file kind (durable doc, `SKILL.md` pack, copied-by-hash). Encode the strictness rules above as schema-level or validator-level constraints and say which.
3. Write the canonical normalization spec (the four rules above, the order they apply, and that the hash is taken after normalization).
4. Write the `repo-kit.toml` format and the `repo-kit.lock` format with every field listed above, including sort order of lock entries (sorted by path) and that `.repo-kit/` content never appears in the lock.
5. Write the question schema with every field listed above and its version field.
6. Write `CLI-GUIDE.md`: commands, flags, action classes, error id rule, JSON error schema, trailer schema, exit codes, CONFLICT wording rule, plan-hash approval rule, no-commit rule, contract version. Give it MARKDOWN-STANDARD frontmatter.
7. Where the handoff leaves a behavior unspecified (for example exact `eject` semantics, behavior when a lock entry's file is missing on disk, which commands print the suggested commit type/scope), write the narrowest reading consistent with the positions, mark it as an executor choice in the guide, and carry it to P10 as a deviation or open item.
8. Do not write code in this phase.

## Must not

- Re-decide any approved position or add commands, flags, classes, or fields not in the handoff.
- Define a canonical frontmatter key order (none until MARKDOWN-STANDARD defines one).
- Add a REGION class or writer field.
- Edit the repo-kit repository.

## Checklist (declared checks)

- [ ] `test -f CLI-GUIDE.md` exits 0, and the file has MARKDOWN-STANDARD frontmatter (`title`, `description`, `version`, `status`, `doc_type`, `last_updated`) and one H1.
- [ ] `CLI-GUIDE.md` lists every v0.1 command and flag: `grep -E -c 'adopt|answer|qa|status|regen|eject|fmt' CLI-GUIDE.md` is non-zero for each term, and `--questions`, `--plan`, `--apply`, `--undo`, `--format json`, `--only`, `--check`, `--force` each appear.
- [ ] `CLI-GUIDE.md` states exit codes 0, 1, 2, 3 with the meanings in position 7, and states that a tool error never reports repo counts.
- [ ] `CLI-GUIDE.md` lists the 8 JSON error fields and the 6 trailer fields by exact name.
- [ ] `CLI-GUIDE.md` carries a contract version (a `schema_version` value and the doc `version`).
- [ ] Frontmatter schemas exist for durable doc and `SKILL.md`; each parses in its declared format (for example `python3 -c 'import json,sys; json.load(open(sys.argv[1]))' <file>` for JSON, or the equivalent for the chosen format).
- [ ] Durable-doc schema allows exactly the seven MARKDOWN-STANDARD keys, `status` enum `draft|current|deprecated`, `doc_type` enum `readme|other`, `last_updated` pattern `YYYY-MM-DD`.
- [ ] Normalization spec states UTF-8, LF, one trailing newline, no trailing whitespace, hash after normalization.
- [ ] Lock format lists `lock_version`, kit version, source commit, detected facts, and per-path `class`, `source`, `kit_version`, hash, `regen_cmd`; class enum is exactly `copied|rendered|seeded`.
- [ ] Toml format lists fill values, declared check, skill set, `[answers]` with `question_set_version`, criteria mappings.
- [ ] Question schema lists the 10 fields and the 5 types, and is versioned.
- [ ] No Rust source exists yet: `test ! -d src` exits 0 at P01 close (specs precede code).
- [ ] Every executor choice made under step 7 is listed for P10.

## Done when

All checklist items pass. Set P01 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
