---
title: "Code Continuity and Quality (Git Manager)"
description: Filled overlay for surgical edits of high-blast-radius Git Manager surfaces (window, git, github, editor, markdown). Open before editing a named protected surface.
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/RULES.md
  - ../../kit/rules/continuity.md
  - ../WORKBOARD.md
  - ../../kit/rules/architecture.md
  - ./src-map.md
  - ../../kit/rules/verification-and-ops.md
last_updated: "2026-09-10"
---

# Code Continuity and Quality (Git Manager)

Project overlay on repo-kit continuity policy ([kit/rules/continuity.md](../../kit/rules/continuity.md)). Generic kit rules still apply. Preserve this file on kit upgrade.

**Document version:** 1.0.0

**Related:** [RULES](../../kit/RULES.md) · [continuity policy](../../kit/rules/continuity.md) · [WORKBOARD](../WORKBOARD.md) · [architecture](../../kit/rules/architecture.md) · [src-map](./src-map.md)

---

## Summary

| Must | Must not |
|------|----------|
| Prefer **surgical** edits | Full-file rewrite of a named protected surface unless the user explicitly requests restore |
| Leave History/GitHub/Files chrome, git2 walk, and OAuth token handling alone unless the task names them | “While I’m here” refactors of other protected surfaces |
| Run declared verification before “done” | Claim complete on a shallow probe alone |
| Update L4 + CHANGELOG when contracts change | Behavior-only commits for release-worthy surfaces |
| Update [docs/WORKBOARD.md](../WORKBOARD.md) when multi-phase work advances | Claim phase complete only in chat |

Paths below use **today’s** homes. After org-v1 **P3**, use [src-map.md](./src-map.md) (same nouns under `src/`).

---

## Protected surfaces

Touch only when the user task **names** them. One protected surface per change set unless the user requests a multi-surface fix and each step is committed.

| Surface | Paths (canonical) | Risk if mishandled |
|---------|-------------------|--------------------|
| Window shell | `crates/app/src/window.rs` | Sidebar, picker, composer, History/Files/GitHub chrome, Restore, and tests live here (~12.7k lines) |
| Local Git | `crates/app/src/git.rs` | History walk, status, restore, commit, conflicts |
| GitHub protocol | `crates/app/src/github.rs` | Device flow, libsecret, REST/GraphQL; silent sockets forbidden |
| Worktree editor | `crates/app/src/editor.rs` | Jailed Save/Discard; not Before/After |
| Markdown preview | `crates/app/src/markdown.rs` | GTK widgets only; no WebKit |
| Trust | `SECURITY.md` | Privilege / network / secrets |

---

## Quality gates (this project)

Declared inventory: **Rust** (fmt, kit clippy, `cargo audit`) and **Python** Nautilus (pylint 10.00, bandit). `cargo test --all-targets` is required here and is **not** Domain A/B.

| After changing… | Run at least |
|-----------------|--------------|
| Rust product | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| Nautilus extension | `python3 -m pylint --rcfile=.pylintrc extensions/nautilus/git_manager_nautilus.py` (after P3: `src/nautilus/…`); `python3 -m bandit -r extensions/nautilus` (after P3: `src/nautilus`) |
| Trust / Git credentials | [SECURITY.md](../../SECURITY.md) still matches |

Do **not** mark complete if a **declared** Domain A/B gate failed or was skipped, or if `cargo test --all-targets` failed after a product edit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Filled from kit TEMPLATE-CONTINUITY for org-v1 P2 |
