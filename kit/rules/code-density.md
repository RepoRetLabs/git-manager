---
title: Code density
description: "Diagnostic report of one job per module, product line budgets (800 soft, 1,500 hard, non-test lines), and test-file budgets (1,500 soft, 2,500 hard). A file over the soft budget is listed; density.py exits 0. Not a placement rule and not a Domain A/B gate."
version: "1.0.0"
status: current
audience:
  - developers
  - maintainers
  - ai-agents
doc_type: other
related:
  - ../RULES.md
  - ./files.md
  - ./testing.md
last_updated: "2026-10-18"
---

# Code density

Diagnostic report of one job per module, product line budgets (800 soft, 1,500 hard, non-test lines), and test-file budgets (1,500 soft, 2,500 hard).

**Related:** [RULES.md](../RULES.md) · [files.md](./files.md) · [testing.md](./testing.md)

**Enforcement:** Report only. `density.py` exits 0. **Not** a Domain A/B gate. A listed file is not a failed build.

---

## Budgets

| Kind | Soft | Hard | What counts |
|------|------|------|-------------|
| Product module | 800 | 1,500 | Non-test lines |
| Test file | 1,500 | 2,500 | Test lines |

An inline `#[cfg(test)]` module counts as test lines, not toward the product budget.

A file over the soft budget is listed in the report. It is not a failed build. The same list may include a file over the hard budget. `density.py` still exits 0.

## One job

One job per module, stated in the first `//!` line. The file name is a noun. Functions are verbs. Do not add a fourth path layer. Path shape stays `src/<segment>/<module>` ([files.md](./files.md#path-shape-and-naming)).

One job may exceed the soft budget. That file is listed. It is not split on size alone. For example, `src/worktree/ignore_rules.rs` is one job (pattern match and the Files dimming snapshot) and may exceed 800 lines. Do not require splitting it.

## Report

`density.py` prints the list and exits 0. This module does not add a certification check, a Domain A/B row, or a command that fails the build. Growth past a listed size is not frozen here.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Diagnostic report; over-soft files are listed; `density.py` exits 0; not a gate |
