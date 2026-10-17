---
title: Testing-gates handoff
description: Research handoff that asked for fail-first testing gates. Promoted; portable law is kit/rules/testing.md and Git Manager practice is docs/project_build/testing.md. This file is not law.
version: "1.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../kit/rules/testing.md
  - ../../kit/RULES.md
  - ../project_build/testing.md
  - ./README.md
last_updated: "2026-10-16"
---

# Prompt: add testing gates to kit/RULES.md and a new kit/TESTING.md

Promoted. This file is the research hand-off, not law. Portable gates: [kit/rules/testing.md](../../kit/rules/testing.md). Git Manager practice: [docs/project_build/testing.md](../project_build/testing.md). Do not paste the text below into the hub.

**Related:** [testing.md](../../kit/rules/testing.md) · [RULES.md](../../kit/RULES.md) · [project test practice](../project_build/testing.md) · [research index](./README.md)

The original request follows, unchanged, as the record of what was asked.

---

You are adding two testing enhancements to the git-manager target kit: a set of mandates in `kit/RULES.md` and a new how-to file `kit/TESTING.md`. Place the content below exactly as given. Nothing gets committed until it has been reviewed and signed off; leave the current HEAD untouched and report the diffs when the files are in place.

## Purpose

These additions exist to fix three recurring problems in the bug/debug workflow:

- **Weak tests slipping through.** Tests have shipped (or nearly shipped) that pass whether or not the fix is present, so a review bounce is the first time anyone notices. These gates stop that at the source.
- **Time lost chasing flakes.** Timing-sensitive tests have been "fixed" by raising timeouts or marking them flaky, which hides the real race instead of settling it. Condition-based waits replace that.
- **Test design happening after the code.** Tests written to match an already-built fix don't prove anything. Moving test design to the spec stage makes it proactive instead of reactive.

## What this accomplishes

- **Hard gates that keep bad tests from shipping:** a fix only lands with a test proven to fail without it and pass with it.
- **Isolated per-bug scripts with clear debug output:** one script per bug, run on its own, naming the exact assertion that tripped.
- **Condition-based waits instead of timeout bumps:** shared settle helpers that wait for the real state, not a duration.
- **Spec-stage test design:** the tests, their asserts, and the fail-first proof are named before any code is written.

## kit/RULES.md — add under the testing rules (mandates only)

### Testing gates
1. **Fail-first is a hard gate.** Every fix ships with a test that was shown to FAIL on the tree without the fix and PASS with it. A test written after the fix and never seen failing doesn't count. A test that still passes with the fix reverted blocks the build.
2. **The failure must be the bug.** A fail-first only counts if it stops at the test's own assertion. A setup-wait timeout, a compile error, a panic in setup, or a run of 0 tests is not a fail-first.
3. **Revert only the fix.** The fail-first build removes just the change under test. It never skips or bypasses the wider code path around it.
4. **One isolated script per bug.** It runs on its own and prints the test name and the exact assertion that tripped (file:line and message).
5. **No time-based fixes for flaky tests.** Never raise a timeout, add a sleep, retry, mark a test flaky or ignored, or skip it by environment. Wait for the real state (window sized, scroll settled, load finished).
6. **Check before anything can heal the state.** Assert the result before any wait that lets autosave, timers or reloads run and quietly repair it.
7. **Tests are designed at the spec stage.** Before any code is written, the spec names the tests that would catch the bug, the assert in each that the fix turns from fail to pass, and how the fail-first will be shown.
8. **Weak asserts are caught before the build.** Any assert that would still pass with the fix reverted is flagged at spec or pre-build review, not after a build bounces.

## kit/TESTING.md — new file (how-to)

# Testing how-to

## 1. Settle helpers (wait for state, not time)
- Keep one shared helper per kind of settle in `src/test_support.rs`. Tests call the helper; they never copy the wait.
- A helper waits on a condition. Its deadline is only a safety net; a test that hits the deadline has a bug to find, not a deadline to raise.
- **Window size:** `layout_now(&window)` measures and allocates the window at its real size (or default size before the first frame). Size and position asserts then hold with no frame-clock tick, even when the compositor is slow or frames are starved. Use it only for size and layout asserts, not to stand in for behaviour that genuinely needs a frame.
- **Scroll:** `open_long_source_at` opens a long file at a known position without waiting on the open-top pin's frame ticks. It's the scroll counterpart of `layout_now`.
- **Animated end states:** when a widget animates (for example a scroll ease), wait on the final state with `try_pump_until_for`, not on a frame count.

## 2. Per-bug isolated scripts
- One script per bug, single-threaded, with exactly ONE `--`: `cargo test --bin git-mgr <test_name> -- --test-threads=1 --exact`
- Anything after a second `--` is read as a test-name filter, so a second `--` silently drops `--test-threads=1` and `--exact`. Before trusting a script, run its command with `--list` and confirm only the intended test is listed.
- Every script runs on its own, with no dependence on order or leftover state from other tests.

## 3. Proof logs
- Every proof log shows: the test name, `running 1 test` (never 0), and for a fail-first the panicked `file:line` plus the assertion message, then a non-zero exit.
- An `EXIT:101` from a cargo error is not a proof. Check that the test actually ran.
- Fail-first and pass proofs run x3. Where timing matters, run x3 on the native display (:0) AND x3 frame-starved on headless broadway.
- Record the timings. A sudden long first run is usually a cold compile, so check libtest's own "finished in" line.

## 4. Writing an assert that can fail
- Design the tests in the spec, before code: for each bug, name the test, the assert that flips, and the fail-first revert.
- Ask: "If the fix were reverted, which line fails?" If no line would, the test is weak.
- Put the assert right after the action, before any pump or wait that lets autosave (`AUTOSAVE_QUIET`), file watchers or timers repair the state. Example: the DBG13b narrow-window test passed with its fix removed because a 1 s slide wait let autosave save the file.
- Assert the specific effect (on-disk content, a clean buffer, which file is showing), not something that's true either way. Example: the DBG13b Ctrl+click test checked that the edit was still there, which is true whether or not it was saved.
- Prove the assert with a mutation that removes only the behaviour under test (for example only the save call), not a broader skip of the whole code path.
- Prefer behaviour checks (a runtime counter, real disk reads) over source-text scans.

## 5. Roles in testing
- **The reviewer is the auditor and advisor, not the implementer.** The reviewer keeps every judgment call: what to assert, whether a fail-first is genuine, whether a flaky-test fix is proper. It delegates only mechanical checks (running suites, measuring timings) to the build tooling, and it never edits production or test code.
- The reviewer flags weak asserts (ones that would still pass with the fix reverted) at spec or pre-build review, before a build starts.
