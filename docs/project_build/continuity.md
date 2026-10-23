---
title: "Code Continuity and Quality (Git Manager)"
description: Filled overlay for surgical edits of high-blast-radius Git Manager surfaces (window, git, github, editor, markdown). Open before editing a named protected surface.
version: "1.2.1"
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
last_updated: "2026-09-19"
---

# Code Continuity and Quality (Git Manager)

Project overlay on repo-kit continuity policy ([kit/rules/continuity.md](../../kit/rules/continuity.md)). Generic kit rules still apply. Preserve this file on kit upgrade.

**Related:** [RULES](../../kit/RULES.md) · [continuity policy](../../kit/rules/continuity.md) · [WORKBOARD](../WORKBOARD.md) · [architecture](../../kit/rules/architecture.md) · [src-map](./src-map.md) · [verification-and-ops.md](../../kit/rules/verification-and-ops.md)

---

## Summary

| Must | Must not |
|------|----------|
| Prefer **surgical** edits | Full-file rewrite of a named protected surface unless the user explicitly requests restore |
| Leave History/GitHub/Files chrome, git2 walk, and OAuth token handling alone unless the task names them | “While I’m here” refactors of other protected surfaces |
| Run declared verification before “done” | Claim complete on a shallow probe alone |
| Update L4 + CHANGELOG when contracts change | Behavior-only commits for release-worthy surfaces |
| Update [docs/WORKBOARD.md](../WORKBOARD.md) when multi-phase work advances | Claim phase complete only in chat |

Paths match [src-map.md](./src-map.md) (as-built after org-v1). Every `src/` directory has a directory-index README (quality-v1).

---

## Protected surfaces

Touch only when the user task **names** them. One protected surface per change set unless the user requests a multi-surface fix and each step is committed.

| Surface | Paths (canonical) | Risk if mishandled |
|---------|-------------------|--------------------|
| Window shell | `src/app/window/` (`mod.rs` spawn ≲ 800; picker, sidebar, composer, files_*, github_*, hunk_nav, history, tools, session_bind) | High-blast-radius GTK chrome; surgical edits only |
| Local Git | `src/git/` (`mod.rs` re-exports; align, resolve, walk, status, commit, conflict, discard, file_restore, hunk, stash, remote, reset, restore) | History walk, status, restore, commit, conflicts |
| GitHub protocol | `src/github/` (`mod.rs` types; oauth, secret, repo, about, cache, pull, issue, clone, chrome) | Device flow, libsecret, REST/GraphQL; silent sockets forbidden; About cache is public JSON only |
| Worktree editor | `src/worktree/` (`editor.rs` pane; `policy.rs`; `mgr.rs`) and `src/markdown/` (`split.rs`; `preview.rs`; `helper.rs`; `link_panel.rs`) | Jailed Save/Discard; not Before/After; `.git-mgr` reserved |
| Worktree `.git-mgr` | [git-mgr-dir.md](./git-mgr-dir.md) | Layout for app files at the worktree root; not XDG |
| Markdown preview | `src/preview/markdown.rs` | GTK widgets only; no WebKit |
| Trust | `SECURITY.md` | Privilege / network / secrets |

---

## Quality gates (this project)

Declared inventory: **Rust** (fmt, kit clippy, `cargo audit`) and **Python** Nautilus (pylint 10.00, bandit). `cargo test --all-targets` is required here and is **not** Domain A/B.

| After changing… | Run at least |
|-----------------|--------------|
| Rust product | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| Nautilus extension | `python3 -m pylint --rcfile=.pylintrc src/nautilus/git_manager_nautilus.py`; `python3 -m bandit -r src/nautilus` |
| Trust / Git credentials | [SECURITY.md](../../SECURITY.md) still matches |

Do **not** mark complete if a **declared** Domain A/B gate failed or was skipped, or if `cargo test --all-targets` failed after a product edit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.2.1 | `.git-mgr` layout + GitHub About cache (2026-09-19) |
| 1.2.0 | Git leaves + window hunk_nav; drop duplicate Document version line (2026-09-16) |
| 1.1.0 | As-built src-map; src/ directory indexes (quality-v1 P1) (2026-09-11) |
| 1.0.0 | Filled from kit TEMPLATE-CONTINUITY for org-v1 P2 |
