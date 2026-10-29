---
title: "P03 normalize: canonical form, strict frontmatter, atomic writes"
description: "Procedure and checklist for P03 of kit-cli-v0.1: implement the normalize, frontmatter, and fsio modules to the P01 specs. These three are the base every hash, check, and write depends on."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P05-render.md
  - P06-validate.md
  - P09-test.md
last_updated: "2026-10-25"
---

# P03 normalize: canonical form, strict frontmatter, atomic writes

Procedure and checklist for P03 of kit-cli-v0.1: implement the normalize, frontmatter, and fsio modules to the P01 specs.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P05](P05-render.md) · [P06](P06-validate.md) · [P09](P09-test.md)

## Scope

Modules `normalize`, `frontmatter`, `fsio`. Depends on P01 (normalization spec, frontmatter schemas) and P02 (skeleton).

## Approved positions copied

- **Normalize (position 4):** normalize (UTF-8, LF, one trailing newline, no trailing whitespace) before hashing. The lock stores the hash of the canonical form (position 1).
- **Strict frontmatter (position 5):** starts at byte 0, no BOM, one doc, no dup keys, anchors or tags, no YAML 1.1 coercion. A small hand-rolled restricted parser is preferred (`serde_yaml` is deprecated).
- **Atomic write (position 4):** overwrite atomically (tempfile then rename).
- **Determinism (position 4):** `BTreeMap`; sorted walks via `git ls-files` or `ignore`.

## Procedure

1. `normalize`: implement the canonical form exactly as the P01 spec states. Expose one function that returns canonical bytes and one that returns the hash of canonical bytes (algorithm chosen in P02).
2. `frontmatter`: implement the restricted parser. Reject, with a stable rule id per failure: content not starting at byte 0, a BOM, more than one document, duplicate keys, anchors, aliases or tags, and any scalar that YAML 1.1 would coerce (for example `yes`, `no`, `on`, `off` as booleans). Parsed maps use `BTreeMap`. Values the schema expects as strings stay strings.
3. `fsio`: implement atomic write (write to a `tempfile` in the same directory, then rename over the target) and a sorted file walk (via `git ls-files` or the `ignore` crate). Every write path in later phases goes through `fsio`.
4. Unit tests per module, plus the frontmatter strictness tests that P09 lists.

## Must not

- Use `serde_yaml` or any full YAML 1.1 parser.
- Silently coerce values.
- Write any file except through the `fsio` atomic path.

## Checklist (declared checks)

- [ ] `cargo test --test frontmatter_strict` passes, including `rejects_duplicate_keys`, `rejects_yes_no_coercion`, `rejects_bom`, `rejects_not_at_byte_zero`, `rejects_multiple_documents`, `rejects_anchors_and_aliases`, `rejects_tags`, and `accepts_minimal_durable_doc`.
- [ ] `cargo test --test normalize` passes, including `crlf_becomes_lf`, `trailing_whitespace_stripped`, `exactly_one_trailing_newline`, `rejects_non_utf8`, and `normalize_is_idempotent` (normalize twice equals normalize once).
- [ ] `cargo test --test fsio_atomic` passes, including `write_is_tempfile_then_rename` (no partial target on simulated failure) and `walk_is_sorted`.
- [ ] `cargo tree | grep -c serde_yaml` prints `0`.
- [ ] `cargo build` emits no warnings for these three modules.

## Done when

All checklist items pass. Set P03 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
