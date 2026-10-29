---
title: Active workboard
description: Open multi-phase work. One program is active at a time.
version: "1.5.0"
status: current
audience:
  - ai-agents
  - maintainers
doc_type: other
related:
  - kit/RULES.md
  - kit/CHANGELOG.md
  - docs/README.md
last_updated: "2026-10-25"
---

# Workboard

Open multi-phase work. One program is active at a time.

**Updated:** 2026-10-25
**Primary program:** kit-cli-v0.1
**Rules:** [kit/RULES.md](kit/RULES.md)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on a decision |
| `done` | Finished |
| `cancelled` | Dropped |
| `deferred` | Parked |

Primary program `—` means no program is registered.

An authorized commit updates this file before that commit is created, and files it only for a named program with no phase `open`, `active`, or `blocked` ([contracts](kit/rules/contracts.md#boundaries)).

## Active program

| Field | Value |
|-------|--------|
| **Goal** | Build repo-kit CLI v0.1 (Rust) as resolved in the Tars handoff approved by Shaine on 2026-10-25 at 3:11 PM PT: commands `adopt` (`--questions`, `--plan`, `--apply <hash>`, `--undo`), `answer`, `qa` (`--format json`, `--only`), `status [path]`, `regen` (`--check`, `--force`), `eject`, `fmt`. |
| **Base** | Target repo `/home/stubb/code/kit-cli` on Shaine's Debian laptop. Embeds repo-kit kit 3.11.0 = `main` @ `9b44f1a` (https://github.com/shainemeister/repo-kit) behind a version constant so it can be swapped later. |
| **L4 docs to update** | `CLI-GUIDE.md` (public contract, versioned), `README.md` |
| **Optional annex** | [docs/plan/kit-cli-v0.1/](docs/plan/kit-cli-v0.1/README.md) (index, verbatim handoff, one draft per phase) |
| **Smoke / gates** | Specs (P01) land before any code. `cargo test` green on the rustup-pinned toolchain, covering the P09 matrix. Report back to Tars (P10) before any commit or push. |

### Decisions

| Rule | Owner |
|------|--------|
| Root `repo-kit.toml` is agent/human-owned; root `repo-kit.lock` is CLI-owned only; gitignored `.repo-kit/` holds state, `plan.json`, and journal, none of it in the lock (position 1) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| Classes v0.1: copied, rendered, seeded. REGION deferred to v0.2. `kit/RULES.md` is seeded and qa checks its required rows (position 2; resolution log: RULES.md) | Tars resolution; approved by Shaine |
| No in-file markers in markdown; headers only in non-markdown files; ownership surfaced through `status [path]` and QA wording (position 3; resolution log: in-file markers) | Tars resolution; UI/UX concurred on condition of `status <path>` plus full CONFLICT wording |
| Regen is a three-way check, atomic overwrite only when on-disk hash equals the lock, otherwise CONFLICT; deterministic rendering (position 4) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| One validator for both population modes; one schema per file kind; strict frontmatter via a small hand-rolled restricted parser; pulldown-cmark body checks (position 5) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| `fmt` is agent-invoked only and does not reorder frontmatter keys (position 6; resolution log: fmt) | Tars resolution; approved by Shaine |
| QA is read-only, full rescan, deterministic order; action classes, stable ids, escalation after 3 repeats, JSON fields, trailer, exit codes 0/1/2/3 (position 7) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| Adopt is create-only in v0.1 with non-interactive interview, read-only plan, hash-gated apply, append-only journal, undo; restructure goes to a WORKBOARD program proposal (position 8; resolution log: restructure) | Tars resolution; approved by Shaine |
| Plan approval = Shaine approves the plan hash in chat via Tars; the agent passes that exact hash. TTY and approval file rejected (resolution log: plan approval) | Tars resolution; approved by Shaine |
| The CLI never runs `git commit`; it prints a suggested commit type/scope with no new trailer (position 9) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| Facts v0.1: declared in toml plus simple file-presence detection, persisted in the lock; no smart detection (position 10) | Kit Auditor, Coding Expert, UI/UX Advisor; approved by Shaine |
| Writer field dropped for v0.1 (implied by class) (resolution log: writer field) | Kit Auditor, Coding Expert |
| Out of scope for this program: fixing repo-kit kit defects, cutting or tagging 3.12.0, editing the repo-kit repo | Shaine |
| No commit or push without reporting to Tars first, unless kit-cli's own conventions say otherwise; ask Tars if unsure | Tars; approved by Shaine |

### Phases

| ID | Work | File | Draft | Status | Notes |
|----|------|------|-------|--------|-------|
| P01 | Specs before code: machine-readable frontmatter schema per file kind, canonical normalization spec, `repo-kit.toml` and `repo-kit.lock` formats, question schema, `CLI-GUIDE.md` public contract | [CLI-GUIDE.md](CLI-GUIDE.md) | [P01-specify](docs/plan/kit-cli-v0.1/P01-specify.md) | `open` | Must precede all code phases. Handoff artifact (a). |
| P02 | Cargo project, rustup-pinned `rust-toolchain.toml`, module skeleton, README, crate list, embedded kit 3.11.0 @ 9b44f1a behind a version constant | [Cargo.toml](Cargo.toml) | [P02-scaffold](docs/plan/kit-cli-v0.1/P02-scaffold.md) | `open` | Handoff artifact (b). Depends on P01. |
| P03 | `normalize`, strict `frontmatter` parser, `fsio` atomic writes | [src/frontmatter.rs](src/frontmatter.rs) | [P03-normalize](docs/plan/kit-cli-v0.1/P03-normalize.md) | `open` | Positions 4, 5. |
| P04 | `config`, `lock`, `facts` | [src/lock.rs](src/lock.rs) | [P04-configure](docs/plan/kit-cli-v0.1/P04-configure.md) | `open` | Positions 1, 2, 10. |
| P05 | `render`, `regen` three-way check, `eject`, `status [path]` | [src/render.rs](src/render.rs) | [P05-render](docs/plan/kit-cli-v0.1/P05-render.md) | `open` | Positions 3, 4. |
| P06 | `mdcheck` and qa: integrity, rules, report, escalation counter, exit codes, JSON | [src/qa/report.rs](src/qa/report.rs) | [P06-validate](docs/plan/kit-cli-v0.1/P06-validate.md) | `open` | Positions 2, 5, 7. |
| P07 | `interview` / `answer`, `adopt --questions` / `--plan` / `--apply` / `--undo`, `journal` | [src/plan.rs](src/plan.rs) | [P07-adopt](docs/plan/kit-cli-v0.1/P07-adopt.md) | `open` | Positions 8, 9. |
| P08 | `fmt` | [src/normalize.rs](src/normalize.rs) | [P08-format](docs/plan/kit-cli-v0.1/P08-format.md) | `open` | Position 6. |
| P09 | Test matrix: every test listed in handoff (c) | [tests/](tests) | [P09-test](docs/plan/kit-cli-v0.1/P09-test.md) | `open` | Handoff artifact (c). |
| P10 | Report back to Tars: built, `cargo test` summary, deviations, open items | — | [P10-report](docs/plan/kit-cli-v0.1/P10-report.md) | `open` | Handoff artifact (d). No commit or push before this report. |
| D01 | REGION merge | — | — | `deferred` | Deferred to v0.2 per handoff. |
| D02 | Moves, deletes, content rewrites | — | — | `deferred` | v0.1 adopt is create-only. |
| D03 | Link rewriting | — | — | `deferred` | Handoff DEFERRED list. |
| D04 | `--remap` | — | — | `deferred` | Handoff DEFERRED list. |
| D05 | Cross-version upgrade | — | — | `deferred` | Seeded hashes are recorded for later upgrade diffs only. |
| D06 | Smart detection | — | — | `deferred` | v0.1 facts are declared plus file presence only. |
| D07 | CLI commits | — | — | `deferred` | v0.1 CLI never runs `git commit`. |
| D08 | Partial apply | — | — | `deferred` | Handoff DEFERRED list. |
| D09 | `accept` command | — | — | `deferred` | Handoff DEFERRED list. |

The File cell is the product file. The Draft cell is the phase document at `docs/plan/<program>/<id>-<verb>.md`. Notes do not repeat either path.

### Progress log (newest first, max ~15 lines)

- 2026-10-25 — Program `kit-cli-v0.1` registered from the Tars handoff (approved by Shaine 2026-10-25 3:11 PM PT). P01–P10 `open`; D01–D09 `deferred`. Next task: set P01 `active` (kit-workboard-advance).

## Deferred

| ID | Note |
|----|------|
| D01–D09 | Handoff DEFERRED list, parked as `deferred` rows in the phase table above. None is v0.1 work. |

## Not on this board

| Concern | Where |
|---------|--------|
| Session order | `AGENTS.md` |
| Agent notepad | `MEMORY.md` |
| Kit law | `kit/RULES.md` |

Check a phase off by setting its status. A registered program replaces the `—` rows.
