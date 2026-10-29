---
title: "P04 configure: repo-kit.toml, repo-kit.lock, facts"
description: "Procedure and checklist for P04 of kit-cli-v0.1: implement the config, lock, and facts modules to the P01 formats. The toml stays agent/human-owned and the lock stays CLI-owned."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P05-render.md
  - P07-adopt.md
  - P09-test.md
last_updated: "2026-10-25"
---

# P04 configure: repo-kit.toml, repo-kit.lock, facts

Procedure and checklist for P04 of kit-cli-v0.1: implement the config, lock, and facts modules to the P01 formats.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P05](P05-render.md) · [P07](P07-adopt.md) · [P09](P09-test.md)

## Scope

Modules `config`, `lock`, `facts`. Depends on P01 and P03.

## Approved positions copied

- **Position 1:** Root `repo-kit.toml` is agent/human-owned (fill values, declared check, skill set, `[answers]` keyed by question id with `question_set_version`, and AI-adapted criteria mappings). Root `repo-kit.lock` is CLI-owned only: `lock_version`, kit version and source commit, detected facts, and one sorted entry per path `{class, source, kit_version, hash of canonical form, regen_cmd}`. A gitignored `.repo-kit/` holds state (repeat counters), `plan.json` and journal; none of it goes in the lock.
- **Position 2:** classes `copied`, `rendered`, `seeded`. Seeded: written once; hash recorded for upgrade diffs only, excluded from integrity and the three-way check. REGION deferred to v0.2.
- **Position 10:** Facts for v0.1 are declared in the toml plus simple file-presence detection, persisted in the lock. No smart detection.
- **Resolution log:** writer field dropped for v0.1 (implied by class).

## Procedure

1. `config`: read `repo-kit.toml` with `toml_edit`, preserving the human's formatting and comments. Expose fill values, declared check, skill set, `[answers]` (with `question_set_version`, and per-answer `source` and `basis` from position 8), and criteria mappings. The CLI writes to the toml only through `repo-kit answer` (P07).
2. `lock`: read and write `repo-kit.lock` to the P01 format. Entries are sorted by path (`BTreeMap`). Hashes are of the canonical form from P03. Writes go through `fsio` atomic write. Never put `.repo-kit/` content in the lock.
3. `facts`: merge facts declared in the toml with simple file-presence detection, and persist the result in the lock. The set of presence checks is the executor's choice; list it in `CLI-GUIDE.md` and report it in P10.
4. `.repo-kit/` layout: create the state directory for repeat counters, `plan.json`, and journal. How `.repo-kit/` becomes gitignored in an adopted repo is not specified by the handoff (adopt is create-only and never overwrites an existing `.gitignore`); record the chosen approach as an open item for P10.

## Must not

- Add a writer field or a REGION class.
- Put state, plan, or journal data in the lock.
- Detect facts beyond file presence.
- Reformat or reorder a human-edited `repo-kit.toml`.

## Checklist (declared checks)

- [ ] `cargo test --test lock_format` passes, including `entries_sorted_by_path`, `lock_has_required_top_level_fields` (`lock_version`, kit version, source commit, facts), `entry_has_required_fields` (`class`, `source`, `kit_version`, hash, `regen_cmd`), `class_enum_is_copied_rendered_seeded`, and `lock_roundtrip_byte_identical`.
- [ ] `cargo test --test config` passes, including `toml_edit_preserves_comments_and_order` and `answers_keyed_by_question_id_with_question_set_version`.
- [ ] `cargo test --test facts` passes, including `declared_facts_persist_to_lock` and `presence_detection_only`.
- [ ] A test asserts the lock contains no key referring to `.repo-kit/` state, plan, or journal (declared name: `lock_excludes_repo_kit_state`).
- [ ] Insta snapshot `lock_format__fixture_lock` matches the P01 lock example.

## Done when

All checklist items pass. Set P04 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
