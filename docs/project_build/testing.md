---
title: Git Manager test practice
description: As-built settle helpers, the isolated git-mgr test invocation, proof-log repeats, and assert-before-heal examples. Development runs may list changed test modules with src/build/test_scope.py. Open before writing a GUI test. The fail-first gates stay in kit/rules/testing.md.
version: "1.0.1"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/testing.md
  - ../../kit/RULES.md
  - ./README.md
  - ../../src/test_support.rs
  - ../research/archive/kit-testing-rules-prompt.md
last_updated: "2026-10-18"
---

# Git Manager test practice

As-built practice for GUI tests. The gates (fail-first, assertion-level failure, no timeout bumps) live in [testing.md](../../kit/rules/testing.md). This note names the helpers and the command. It does not restate those gates.

**Related:** [testing.md](../../kit/rules/testing.md) · [RULES.md](../../kit/RULES.md) · [project build](./README.md) · [test_support.rs](../../src/test_support.rs) · [handoff](../research/archive/kit-testing-rules-prompt.md)

---

## Settle helpers

One shared helper per kind of wait. Tests call the helper. They do not copy the wait. A deadline is only a safety net.

| Kind | Helper | Home |
|------|--------|------|
| Window size | `layout_now` measures and allocates the window at its real size, or the default size before the first frame. Size and position asserts then hold with no frame-clock tick. Use it only for size and layout, not for behaviour that needs a frame. | `src/test_support.rs` |
| Scroll position | `open_long_source_at` opens a long file at a known offset without waiting on the open-top pin’s frame ticks. | `src/worktree/editor_tests.rs` |
| Animated end state | `try_pump_until_for` waits until the condition holds. Do not wait on a frame count. | `src/test_support.rs` |

---

## Isolated run

One bug, one invocation, one `--`:

```text
cargo test --bin git-mgr <test_name> -- --test-threads=1 --exact
```

Anything after a second `--` is read as a test-name filter, so a second `--` drops `--test-threads=1` and `--exact`. Before trusting the command, run it with `--list` and confirm only the intended test is listed.

The run does not depend on order or on leftover state from another test.

Development runs may use `python3 src/build/test_scope.py` to list changed test modules. `--run` executes only those filters.

---

## Proof logs

The log shows the test name, `running 1 test` (never 0), and for a fail-first the panicked location plus the assertion message, then a non-zero exit.

`EXIT:101` from a cargo error is not a proof. Check that the test ran.

Run the fail-first and the pass three times. Where timing matters, run three times on the native display (`:0`) and three times frame-starved on headless Broadway. Record the timings. A long first run is usually a cold compile. Use libtest’s own “finished in” line.

---

## Assert before heal

Put the assert immediately after the action, before any pump or wait that lets autosave (`AUTOSAVE_QUIET` in `src/worktree/policy.rs`), a file watcher, or a timer repair the state.

A narrow-window case passed with its fix removed because a one-second slide wait let autosave write the file. A click case checked that the edit was still in the buffer, which stays true whether or not it was saved. Assert the specific effect (on-disk content, a clean buffer, which file is showing).

Prove the assert by removing only the behaviour under test (for example only the save), not by skipping the whole path. Prefer a runtime counter or a real disk read over a source-text scan.

---

## Review

The reviewer is the auditor. The reviewer keeps every judgment call: what to assert, whether a fail-first is genuine, and whether a flake fix waits on real state. Mechanical checks (running suites, measuring timings) can be delegated. The reviewer does not edit production or test code in that role.

Weak asserts are flagged at spec or pre-build review, before a build starts.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | Development runs may list changed test modules with `src/build/test_scope.py` (2026-10-18) |
| 1.0.0 | As-built helpers, isolated `git-mgr` invocation, and assert-before-heal examples (2026-10-16) |
