---
title: Testing gates
description: Fail-first proof for a behaviour fix, assertion-level failure, isolated runs, condition waits, spec-stage asserts, a sealed module for a sensitive external file, and one write test per route. Policy only; not a Domain A or Domain B gate, and not a product helper catalog.
version: "1.1.0"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../RULES.md
  - ./verification-and-ops.md
  - ./contracts.md
  - ./versioning-and-git.md
  - ./hygiene.md
  - ./files.md
last_updated: "2026-10-19"
---

# Testing gates

Portable rules for proving a behaviour fix. Product helper names, display servers, and bug stories stay in the adopter’s build notes. This module does not name them.

**Related:** [RULES.md](../RULES.md) · [verification-and-ops.md](./verification-and-ops.md) · [contracts.md](./contracts.md) · [versioning-and-git.md](./versioning-and-git.md) · [hygiene.md](./hygiene.md) · [files.md](./files.md)

**Enforcement:** Policy plus the [completion rule](./verification-and-ops.md#completion-rule). **Not** a Domain A or Domain B gate. A missing proof means the fix is not complete. It does not add an inventory row or a certification check. Historical tests that lack a recorded fail-first are not a failed complete. New fixes are.

---

## Summary

| Must | Must not |
|------|----------|
| Ship a behaviour fix with a **fail-first** proof: the test failed on the tree without the fix and passed with it, and the failure is that test’s own assertion | Count a setup-wait timeout, a compile error, a panic in setup, or a run of zero tests as a fail-first |
| Revert **only** the change under test when showing the failure | Skip or bypass the wider path around the fix |
| Run that test **alone**, and show the test name plus the assertion location and message | Depend on order or on leftover state from another test |
| Wait on the **real state**. The deadline is only a safety net | Raise a timeout, add a sleep, retry, or mark the test flaky, ignored, or skipped by environment |
| **Before the fix is written**, name the test, the assert the fix flips, and how the fail-first will be shown. Put that assert before any wait that can repair the state | Ship an assert that still passes with the fix reverted |

---

## Contents

1. [Testing gates](#testing-gates)
2. [Settle on state](#settle-on-state)
3. [Isolated run](#isolated-run)
4. [Proof log](#proof-log)
5. [Assert that can fail](#assert-that-can-fail)
6. [Review](#review)
7. [Where the names live](#where-the-names-live)
8. [Sealed module](#sealed-module)
9. [Per-route write tests](#per-route-write-tests)
10. [Document history](#document-history)

---

## Testing gates

1. **Fail-first.** Every behaviour fix ships with a test that was shown to fail on the tree without the fix and pass with it. A test written after the fix and never seen failing does not count. A test that still passes with the fix reverted blocks completion.
2. **The failure is the bug.** The run stops at the test’s own assertion. A setup-wait timeout, a compile error, a panic in setup, or a run of zero tests is not a fail-first.
3. **Revert only the fix.** The failing build removes the change under test. It does not skip or bypass the wider code path around that change.
4. **One isolated run per bug.** The test runs on its own and prints the test name and the assertion that tripped (location and message).
5. **No time-based flake fixes.** Do not raise a timeout, add a sleep, retry, mark the test flaky or ignored, or skip it by environment. Wait for the real state.
6. **Assert before anything can heal the state.** Assert the result before any wait that lets a timer, a watcher, or a reload repair it.
7. **Design at the spec stage.** Before the fix is written, name the tests that would catch the bug, the assert in each that the fix turns from fail to pass, and how the fail-first will be shown.
8. **Weak asserts are caught before the build.** An assert that would still pass with the fix reverted is flagged at spec or pre-build review.

A full-suite run may still be required by the project verify table. That run does not replace the fail-first proof. Do not declare the project test command as Domain A or Domain B ([inventory](./security.md#language-surface-inventory)).

---

## Settle on state

Keep **one shared helper per kind of wait**. Tests call the helper. They do not copy the wait.

A helper waits on a condition. Its deadline is only a safety net. A test that hits the deadline has a bug to find, not a deadline to raise.

Use a size or layout helper only for size and layout asserts. Do not use it to stand in for behaviour that genuinely needs a frame. When something animates, wait on the final state, not on a frame count.

The adopter’s build notes name the helpers. This file does not.

---

## Isolated run

One invocation per bug. It is single-threaded, selects that test alone, and does not depend on order or on leftover state.

Confirm the filter before trusting the run: the list step shows only the intended test. A second separator that the runner treats as a name filter can drop the thread and exact-match flags. Do not add a script tree under `scripts/` for these runs ([files.md](./files.md)).

---

## Proof log

A proof log shows the test name, that **one** test ran (never zero), and, for a fail-first, the assertion location and message, then a non-zero exit.

An exit that comes from the build tool before the test runs is not a proof. Check that the test ran.

Run the fail-first and the pass more than once. Where timing matters, repeat on the normal display and again in a frame-starved setting. Record the timings. A long first run is often a cold compile. Use the test harness’s own finished line, not the wall clock around the compile.

---

## Assert that can fail

Ask which line fails if the fix is reverted. If no line would, the test is weak.

Put the assert immediately after the action, before any pump or wait that can repair the state. Assert the specific effect (what was stored, what is clean, what is showing), not a fact that stays true either way.

Prove the assert by removing only the behaviour under test, not by skipping the whole path. Prefer a behaviour check (a counter, a real read) over a scan of source text.

Flag a weak assert at spec or pre-build review, before a build starts.

---

## Review

Review decides what to assert, whether a fail-first is genuine, and whether a flake fix waits on real state. Re-running a suite or measuring timings does not make that judgment. Those runs are mechanical.

---

## Where the names live

The bug note or the phase annex names the test, the flipping assert, and the revert **before** the fix is written. Root `PLAN.md` is not required. Instruct stays optional ([workboard](./workboard.md)).

Fixtures remain contracts ([contracts](./contracts.md#ownership-rules)). This file owns the proof procedure.

---

## Sealed module

A sensitive external file lives in one module. The path is a private field. Callers hold an opaque handle.

The module exposes one narrow read that returns the file contents. It does not return the path.

The handle does not implement `Debug` or `Display` that print the path. It does not implement `Clone` into a `PathBuf`, `AsRef`, `Deref`, `From`, `Into`, or serde. A `cfg(test)` constructor may accept a path. It does not hand that path back.

A caller outside the module fails to compile when it reads the field, calls a private method, or writes through the handle. Record that compiler error. A scan of write calls and helper names is a fixed backstop. It does not replace the compiler error. A folder path and a raw-path checker are routes too. They are not an accepted residual.

Before coding, list every pub or pub(crate) item that returns, stores, or accepts the protected path or its folder.

---

## Per-route write tests

Each route to a protected file has its own named test. The name says which route it covers.

The test isolates `HOME` and `XDG_CONFIG_HOME`, snapshots the file bytes, exercises that route, and asserts those bytes are unchanged. A route whose real call chain passes through another route's helper may also fail on that helper. Each route must still have at least one mutation that fails only its own test, or a documented shared chain.

Fail-first removes only that route's write protection, runs the route tests together, and shows this test's assertion failing. Put that write back before the next route.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Sealed-module pattern and per-route write tests. Sections sit above this history |
| 1.0.0 | Fail-first policy for a behaviour fix; not Domain A/B; historical tests are not a failed complete (kit 2.15.0) |
