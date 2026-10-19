---
title: "Failure history"
description: Repeat-failure notes for Git Manager. DBG16 stays open. DBG17-s7 is closed. Not kit law.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./WORKBOARD.md
  - ./research/bugs.md
last_updated: "2026-10-19"
---

# Failure history (prior failure warnings)

Owner: Tarz (router). Coder Bot reads this file but never edits it.
Prepared with the 2026-10-19 change set. DBG16 stays open.

## When an item is logged

Log an item when it failed gate or review, got a fix, and failed again
(2 or more failed rounds) before it passed. Log it at PASS, when the root
cause is known. An entry seeded before PASS is marked `status: open`
and is finalized at PASS.

## Root-cause categories (fixed list)

- `proof-method`: the test can't prove its claim (vacuous, masked, or
  bypassable check).
- `multiple-access-paths`: more than one route reaches the same file,
  state or resource, and a route was missed.
- `timing/main-loop`: GLib main-loop, timer, idle or frame timing.
- `global-state-isolation`: a test asserts on global or shared state that
  other work pollutes.
- `missed-regression`: a fix broke something that already worked.
- `spec-gap`: the spec didn't say what was required.
- `monolithic-module`: one file grew to mix several concerns or blew its size
  budget, so fixes and reviews had to reason across unrelated code
  (kit/rules/code-density.md).

## Tag vocabulary

Reuse these tags so matching works; add a new tag here before using it.
`protected-file`, `multi-access-path`, `global-git-config`,
`git-excludes`, `never-writes-guarantee`, `ignore-pipeline`,
`main-loop`, `glib-source`, `timer`, `ui-reveal`, `global-idle`,
`test-hook`, `autosave`, `file-write`, `atomic-save`, `preferences`,
`oversized-module`, `mixed-concerns`.

## How matching works (Tarz, at every build prompt)

1. List the spec's touched files, their parent modules (directory, for
   example `src/worktree/`) and the spec's tags.
2. An entry matches when any of these hit its `areas` or `tags`:
   the same file path, the same parent module, or a shared tag.
3. It also matches on root cause when the spec's test plan makes the same
   kind of claim. Any "never writes", "always routes" or "only through X"
   guarantee matches `proof-method` and `multiple-access-paths`. Any
   timer, idle, reveal or "settles within" claim matches
   `timing/main-loop` and `global-state-isolation`.
4. Each match becomes one line at the top of the coder prompt:
   `- [<entry id>] <WARNING>`, under the heading `Prior failure warnings`.
   No matches means no block.
5. The block is advisory and never blocks the run. Coder Bot's plan must
   answer each line in one line (how it is addressed, or why it doesn't
   apply). Coding Bot's review checks those answers.

## Entries

### DBG16: git-excludes "app never writes Git ignore/excludes files"

- date: 2026-10-17
- status: open (write proof is still a text scanner in app_ignore_tests.rs;
  repo_watch.rs, files_tree.rs, session.rs, and session_bind.rs are
  allowlisted; the ignore.rs facade split does not close the scanner gaps;
  finalize at PASS)
- areas: `src/worktree/ignore.rs`, `src/worktree/app_ignore.rs`,
  `src/app/window/repo_watch.rs`, `src/app/window/files_tree.rs`,
  `src/app/window/session_bind.rs`, `src/git/resolve.rs`,
  `src/app/window/close_guard.rs`
- tags: `protected-file`, `multi-access-path`, `global-git-config`,
  `git-excludes`, `never-writes-guarantee`, `ignore-pipeline`, `autosave`,
  `oversized-module`, `mixed-concerns`
- rounds: 5+ (rv16, rv16b, rv16c, rv16d, rv16e); rv16e: the seal missed the
  folder route (global_excludes_dirs) and the raw-path checker routes
- root cause: `multiple-access-paths`, `proof-method`; contributing:
  `monolithic-module` (ignore.rs ~3,100 lines mixing matching, sealed access,
  folder watcher and git-answer lookup; split planned as DBG16i)
- what fixed it: `GlobalIgnoreFile`'s path is private to
  `src/worktree/excludes.rs`. Callers read bytes with `read_rules()`.
  `path()` and `parent_dir()` are not `pub(crate)`. Route tests in
  `src/worktree/app_ignore_tests.rs` (`route_write_*`) are runtime byte
  checks. The excludes watcher filters by basename
  (`unrelated_folder_churn_does_not_refresh_excludes_watch`). Repeat events
  fold into one idle (`repeat_excludes_writes_refresh_once`). The write
  proof is still a text scanner in `app_ignore_tests.rs`. `ignore.rs` is a
  re-export facade; the seal lives in `excludes.rs`. That split does not
  close the scanner gaps.
- WARNING: This touches a protected file with multiple access paths.
  Earlier items in this class needed compile-time sealing of every route
  and a separate can't-write test per path; a pattern-matching scan was
  bypassed 3 times.
- kit rule: kit/RULES.md sealed-module rule and per-route test rule
  (Shaine, 2026-10-17).

### DBG17-s7: streaming load fast-path "indicator never shows"

- date: 2026-10-17
- status: closed (passed after cont10; Coding Bot verified by mutation)
- areas: `src/worktree/stream_load.rs`, `src/app/window/dlstream_tests.rs`,
  `src/test_support.rs`
- tags: `main-loop`, `glib-source`, `timer`, `ui-reveal`, `global-idle`,
  `test-hook`
- rounds: 6+ (s7 reworked in cont4, still failing through cont9b,
  passed after cont10)
- root cause: `timing/main-loop`, `global-state-isolation`
- what fixed it: s7 asserts only DBG17-owned state (reveal, hold, fade,
  fade_running, hold_fill all clear; indicator never visible) with a
  bounded condition settle, instead of a global main-context-idle drain.
- WARNING: This touches main-loop timers or a reveal path. An earlier
  test here failed for 6+ rounds because it asserted global main-context
  idle, which other suite work pollutes; assert only the state your
  feature owns, with a condition-based settle.
- kit rule: kit/RULES.md condition-based waits (no timeout bumps, no
  known-flaky marks); kit/rules/testing.md settle-helper pattern.
