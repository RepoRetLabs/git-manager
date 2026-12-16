---
title: "panic-record"
description: "Brief for a local panic log that records the next exit and does not change editor or open behavior."
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../research/stability-assessment-a.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/testing.md
last_updated: "2026-12-15"
---

# panic-record

**Board row:** `panic-record` is `done` in `504679a9`. The four behavior phases are already `done`.

**Evidence:** `src/main.rs` installs no `std::panic::set_hook`. A desktop launch can exit with nothing recorded. [stability-assessment-a](../../../research/stability-assessment-a.md) leaves the abort site unidentified.

## Current state

`main` in `src/main.rs` builds the `adw::Application` and runs it. There is no panic hook. stderr from a desktop launch is not shown.

No source site has been tied to the reported exits. This phase does not search for one and does not change a `RefCell` borrow.

## Issue

The next panic still ends the process without a file the following session can read.

## Fix

Install a hook that writes the panic message and location to `$XDG_STATE_HOME/git-manager/last-panic.log`, or to `$HOME/.local/state/git-manager/last-panic.log` when `XDG_STATE_HOME` is unset. Replace the previous file. Also write the same text to stderr.

Store only what Rust’s panic payload already carries: the message and the location. Do not read an open buffer, a toast, a path from the editor, or a credential. If the standard hook’s backtrace is included, say so in SECURITY and keep it as the hook’s own text. Do not append file contents.

Update SECURITY in the same change set. The log is local state, next to the other path and UI state the trust note already allows, and it holds no secrets and no file bytes.

A unit test formats the line. Do not install a hook that aborts the test process.

## Allow

- `src/main.rs`
- One existing `src/app/` module if the formatter cannot live in `main.rs` without breaking the test build, plus that module’s existing test file
- `SECURITY.md`, `CLI-GUIDE.md`, and `CHANGELOG.md` in the ship change set

## Deny

- Editor save, the notice island, and `load_history_then`
- A `RefCell` sweep or any change described as a crash fix
- Logging buffer text, toast bodies beyond the panic payload, or credentials
- `docs/WORKBOARD.md`

## Exit

The formatter test shows the message and location in the log text and shows that an editor-buffer string passed only as a decoy argument is absent. SECURITY names `last-panic.log` and states that it holds the panic payload, not file contents or credentials. Editor, notice, and open behavior are unchanged.

## Fail-first

Name this test before editing the production path. Run it alone.

| Test | Assertion the current tree fails |
|------|----------------------------------|
| `panic_log_line_keeps_message_and_location` | The formatted line contains the panic message and the source location, and it does not contain a buffer string that was not part of the payload |

Add the formatter as a function that returns an empty string, and show this assertion fail, before writing the real formatter. A compile error is not the fail-first. Call the formatter. Do not panic the test binary to prove the hook.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Shipped in `504679a9` (2026-12-15) |
| 1.0.1 | Board row is active (2026-12-15) |
| 1.0.0 | Brief for a local panic log (2026-12-15) |
