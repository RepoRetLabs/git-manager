---
title: "P08 format: fmt"
description: "Procedure and checklist for P08 of kit-cli-v0.1: implement fmt as an agent-invoked whitespace and line-ending normalizer that never reorders frontmatter keys. No other command runs fmt implicitly."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P03-normalize.md
  - P09-test.md
last_updated: "2026-10-25"
---

# P08 format: fmt

Procedure and checklist for P08 of kit-cli-v0.1: implement fmt as an agent-invoked whitespace and line-ending normalizer that never reorders frontmatter keys.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P03](P03-normalize.md) · [P09](P09-test.md)

## Scope

Command `fmt`. Uses `normalize` (P03) and `fsio` atomic writes. The handoff lists no separate `fmt` module. Depends on P03.

## Approved positions copied

- **Position 6:** `fmt` is agent-invoked only. It normalizes whitespace and line endings, and does NOT reorder frontmatter keys (no canonical order until MARKDOWN-STANDARD defines one).
- **Resolution log, fmt:** Kit Auditor flagged that the CLI would become a second writer. RESOLVED: agent-invoked only, no key reordering.

## Procedure

1. Wire `fmt` to apply the P03 canonical normalization (UTF-8, LF, one trailing newline, no trailing whitespace) and write through the atomic path.
2. Leave frontmatter key order, values, and all non-whitespace content untouched.
3. Ensure no other command (`qa`, `regen`, `adopt`, `status`, `eject`, `answer`) calls `fmt`.
4. Which files `fmt` targets (for example whether it skips copied files, whose hash is fixed by the kit) is not specified by the handoff; record the chosen scope in `CLI-GUIDE.md` and report it in P10.

## Must not

- Reorder frontmatter keys or define a canonical key order.
- Run implicitly from another command.
- Change content beyond whitespace and line endings.

## Checklist (declared checks)

- [ ] `cargo test --test fmt fmt_normalizes_whitespace_and_line_endings` passes (CRLF to LF, trailing whitespace removed, one trailing newline).
- [ ] `cargo test --test fmt fmt_preserves_frontmatter_key_order` passes (insta snapshot `fmt__key_order_preserved` with deliberately non-alphabetical keys).
- [ ] `cargo test --test fmt fmt_is_idempotent` passes (second run changes no bytes).
- [ ] `cargo test --test fmt no_command_invokes_fmt_implicitly` passes (running `qa`, `regen --check`, `status` on a CRLF fixture leaves its bytes unchanged).

## Done when

All checklist items pass. Set P08 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
