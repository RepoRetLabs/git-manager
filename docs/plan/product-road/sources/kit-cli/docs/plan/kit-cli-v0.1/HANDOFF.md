---
title: "kit-cli-v0.1 handoff (verbatim)"
description: "Verbatim copy of the Tars handoff for repo-kit CLI v0.1, human-approved by Shaine on 2026-10-25 at 3:11 PM PT. Every phase draft in this folder traces to a line in this file."
version: "1.0.0"
status: current
doc_type: other
related:
  - README.md
  - ../../../WORKBOARD.md
  - P01-specify.md
  - P10-report.md
last_updated: "2026-10-25"
---

# kit-cli-v0.1 handoff (verbatim)

Verbatim copy of the Tars handoff for repo-kit CLI v0.1, human-approved by Shaine on 2026-10-25 at 3:11 PM PT.

**Related:** [index](README.md) · [workboard](../../../WORKBOARD.md) · [P01 specs](P01-specify.md) · [P10 report](P10-report.md)

The fenced block below is the handoff text exactly as approved. Do not edit it. A change in scope or position needs a new handoff, not an edit here.

```text
Tars HANDOFF — human-approved by Shaine on 2026-10-25 at 3:11 PM PT ("Approved. Have Executor build v0.1 in kit-cli as resolved, and I'll handle the repo-kit defects and 3.12.0 tag separately.").

PROGRAM: repo-kit CLI v0.1 (Rust), the CLI for the repo-kit standards kit (https://github.com/shainemeister/repo-kit, kit 3.11.0 = main @ 9b44f1a).
TARGET: /home/stubb/code/kit-cli on Shaine's Debian laptop.
OUT OF SCOPE: fixing repo-kit kit defects, cutting or tagging 3.12.0, and editing the repo-kit repo (Shaine owns these). Embed kit 3.11.0 @ 9b44f1a for now, behind a version constant so it can be swapped later.

APPROVED POSITIONS (Kit Auditor, Coding Expert, UI/UX Advisor; all concur after resolution):
1. Files: root repo-kit.toml is agent/human-owned (fill values, declared check, skill set, [answers] keyed by question id with question_set_version, and AI-adapted criteria mappings). Root repo-kit.lock is CLI-owned only: lock_version, kit version and source commit, detected facts, and one sorted entry per path {class, source, kit_version, hash of canonical form, regen_cmd}. A gitignored .repo-kit/ holds state (repeat counters), plan.json and journal; none of it goes in the lock.
2. Classes v0.1: copied (hash-checked, verbatim kit copy set), rendered (rendered from toml values), seeded (written once; hash recorded for upgrade diffs only, excluded from integrity and the three-way check). REGION is deferred to v0.2. kit/RULES.md is SEEDED, and qa checks that its required rows are present.
3. No in-file markers in markdown. Headers are allowed only in non-markdown files. Ownership is surfaced through `status [path]` and QA wording.
4. Regen: three-way check. Overwrite atomically (tempfile then rename) only if the on-disk hash equals the lock; otherwise CONFLICT, then `eject` or `regen --force`. `regen --check` prints a diff (similar) and writes nothing. Deterministic: embedded templates, minijinja with no env/time/random, BTreeMap, sorted walks via git ls-files or ignore, normalize (UTF-8, LF, one trailing newline, no trailing whitespace) before hashing.
5. Validation: one validator for both population modes. One schema per file kind: durable docs get exactly the MARKDOWN-STANDARD fields (title, description, version, status draft|current|deprecated, doc_type readme|other, last_updated YYYY-MM-DD, optional related); SKILL.md gets the pack schema; copied files are checked by hash only, and a schema failure there is a kit-defect. Strict frontmatter: starts at byte 0, no BOM, one doc, no dup keys, anchors or tags, no YAML 1.1 coercion. A small hand-rolled restricted parser is preferred (serde_yaml is deprecated). Body checks via pulldown-cmark AST: one H1, lead equals the first sentence of description, relative links resolve, index README is a file-to-function table. `related` on substantial docs is a WARNING only. version is checked for format only.
6. fmt is agent-invoked only. It normalizes whitespace and line endings, and does NOT reorder frontmatter keys (no canonical order until MARKDOWN-STANDARD defines one).
7. QA: read-only, full rescan each run, deterministic order (integrity first, then path, then rule). Action classes REGENERATE / AGENT_FIX / CONFLICT / OPERATOR, plus tool error and kit-defect. Stable error id = rule + path + anchor (never a line number). The same id 3 times in a row escalates to OPERATOR (counter in .repo-kit/state). Text prints the current error in full plus the trailer; --format json and --only <id>. JSON error fields: id, action, class, path, line (nullable), message, fix_hint, next_command. Trailer: schema_version, total, remaining (after a fresh rescan), current_id, next_command, exit_code. Zero errors: next_command none, exit 0. Exit codes: 0 pass, 1 agent-fixable errors remain, 2 CONFLICT/OPERATOR, 3 tool error or kit defect. A tool error never reports repo counts. CONFLICT messages always name the path, the class, what to edit instead, and the exact command.
8. Adopt (create-only in v0.1): non-interactive interview. `adopt --questions` emits the next unanswered question with the QA-style trailer. The agent answers via `repo-kit answer <id> <value>` or the toml. Embedded versioned question schema: id, prompt, type (bool/enum/string/path/list), options, default, required, validate, depends_on, maps_to, evidence. Answers carry source (agent-inferred|operator|default) and basis; `unknown` becomes OPERATOR. `adopt --plan` is read-only and writes .repo-kit/plan.json (create ops only, each with path, class, cause, pre-state), with a summary first and the diff to a file. `adopt --apply <plan-hash>` refuses if the hash mismatches, the repo changed, or the tree is dirty; it never overwrites existing targets, never deletes, never moves, never rewrites history; it writes an append-only journal, and `adopt --undo` replays it in reverse. Plan approval in v0.1 = Shaine approves the plan hash in chat via Tars and the agent passes that exact hash. Any restructure the AI proposes is output as a WORKBOARD program proposal, not applied.
9. The CLI never runs git commit. It prints a suggested commit type/scope, with no new trailer.
10. Facts for v0.1: declared in the toml plus simple file-presence detection, persisted in the lock. No smart detection.

v0.1 COMMANDS: adopt (--questions, --plan, --apply <hash>, --undo), answer, qa (--format json, --only), status [path], regen (--check, --force), eject, fmt.
MODULES: cli, config, lock, facts, interview, plan, journal, render, normalize, frontmatter, mdcheck, qa/integrity, qa/rules, qa/report, fsio.
CRATES: clap, serde, toml_edit, minijinja, include_dir or rust-embed, blake3 or sha2, pulldown-cmark, ignore, similar, tempfile, thiserror, anyhow; dev: insta, assert_cmd.
DEFERRED: REGION merge, moves/deletes/content rewrites, link rewriting, --remap, cross-version upgrade, smart detection, CLI commits, partial apply, accept command.

RESOLUTION LOG (Tars):
- In-file markers: UI/UX wanted headers and fences; Kit Auditor said none in markdown; Coding Expert said fences only for mixed files. RESOLVED: the lock enforces ownership; no markdown markers; UI/UX concurred on the condition of status <path> plus full CONFLICT wording.
- RULES.md: Kit Auditor said copied plus CONFLICT on edit; Coding Expert said seeded plus row check. RESOLVED seeded, because adopters must add rows, so copied would conflict on every adopt. REGION deferred.
- Writer field: dropped for v0.1 (implied by class; Kit Auditor and Coding Expert agreed).
- fmt: Kit Auditor flagged that the CLI would become a second writer. RESOLVED: agent-invoked only, no key reordering.
- Restructure: Kit Auditor said add-only; Coding Expert said moves with journal/undo; UI/UX said plan/review gate. RESOLVED: create-only plan/apply with journal/undo; restructure goes to a WORKBOARD program.
- Plan approval: TTY rejected (agents drive via shell) and an approval file rejected (agent-forgeable). RESOLVED: Shaine approves the plan hash in chat.

REQUIRED ARTIFACTS:
a) Specs first, before code: a machine-readable frontmatter schema per file kind; a canonical normalization spec; the repo-kit.lock / repo-kit.toml formats; the question schema; and CLI-GUIDE.md (the public contract: commands, flags, error classes, JSON schema, exit codes, versioned).
b) A Cargo project with rust-toolchain.toml pinned (use rustup; don't rely on Debian's rustc), the modules above, and a README.
c) Tests: insta golden tests per template, run-twice byte-identical, regen idempotence, the three-way decision table, frontmatter strictness (dup keys, yes/no coercion, BOM), qa ordering and counts, exit codes, adopt plan/apply/undo on a fixture repo, and dirty-tree refusal.
d) Report back to Tars: what was built, test results (cargo test output summary), anything deviating from this spec and why, and open items. Do not commit or push without reporting first unless kit-cli's own conventions say otherwise; ask Tars if unsure.
```
