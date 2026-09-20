---
title: "warn-hygiene-v1 — order of operations"
description: Owns the evaluation of git-mgr release unused warnings, locked keep versus cfg(test) classes, kit Domain A/B security check, QA T1–T20, and phased surgical cleanup.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-20"
---

# warn-hygiene-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Style / SAST:** [kit/RULES.md](../../../kit/RULES.md) language inventory — Domain B rustfmt + kit clippy; Domain A `cargo audit` + bandit.  
**Continuity:** [docs/project_build/continuity.md](../../project_build/continuity.md)  
**Predecessor:** [quality-v1](../archive/quality-v1/OOO.md) (441 unused-import warnings then; this program is the **bin** unused budget, not directory indexes).

`./src/build/run-dev.sh` (2026-09-20) finished `release` `git-mgr` with **64 rustc unused warnings**, then **certify OverallPass=true** (fmt, kit clippy, audit, pylint, bandit, ELF hardening). Kit clippy does **not** deny rustc `unused`. This log is not a UI navigation profile.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (log vs gap)](#2-evaluation-log-vs-gap)
3. [Locked warning classes](#3-locked-warning-classes)
4. [Security compliance](#4-security-compliance)
5. [Navigation and load](#5-navigation-and-load)
6. [Constraint map](#6-constraint-map)
7. [QA contracts](#7-qa-contracts)
8. [Master order of operations](#8-master-order-of-operations)
9. [Verification](#9-verification)
10. [Docs and CHANGELOG on ship](#10-docs-and-changelog-on-ship)
11. [Risks and rollback](#11-risks-and-rollback)
12. [Document history](#12-document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Classify every `git-mgr` release unused warning: **import**, **test-only helper**, **keep-set** (security/policy/GTK hold), or **unwired product API**. |
| G2 | Drop **unused imports** and **redundant `pub(crate)` re-exports** without breaking `#[cfg(test)]` modules that import via `super::`. |
| G3 | Stop compiling **test-only** helpers into the release binary (`#[cfg(test)]` on the same leaf). Product History stays on **paged** walks. |
| G4 | Keep security and policy catalogs compiled: `GithubNetworkReason` deny variants, GitHub parsers, `refresh_tokens`, `StashKeepAll::Newest`. |
| G5 | Domain A/B and `cargo test --all-targets` stay green. Fixtures and source oracles (`WINDOW` / `WALK` / `PROCESS`) update in the **same change set** (qa-rules). |
| G6 | Surgical edits on continuity surfaces. No lib+bin split, no `crates/`, no new Domain A/B gates. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| UI navigation / Tools / markdown Split redesign | The log is rustc unused, not a frame profile |
| Promote rustc `unused` into kit clippy `-D` | Would fail every bin build until G3/G4 finish; kit gate already passes |
| Split `src/lib.rs` + `src/main.rs` | Larger than hygiene; quality-v1 forbids a live `crates/` destination |
| Delete `stash_pop` / `stash_drop` / full `load_commits` | Tests own them; product already uses inspect + paged APIs |
| Wire GUI token refresh | Behavior + [SECURITY.md](../../../SECURITY.md); own program (see S3) |
| Enable Agent Instruct, WebKit, vendored libgit2, `org.gnome.*`, `MimeType=inode/directory` | Unchanged invariants |
| Stage `certification/last_certification.*` | Overlay is regenerable; do not mix with product commits |
| Package 0.3.0 bump | No public CLI/GUI contract in this program unless a keep-set item is promoted |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Do not cargo fix a re-export tests reach via super::.
Do not delete GithubNetworkReason deny variants or refresh/token parsers.
Do not call load_commits / list_commits (full walk) from UI; History stays paged.
Tests never open github.com. Token never in git config, logs, or Debug.
One protected continuity surface per commit unless the phase allow-list names more.
cargo test --all-targets is required and is not Domain A/B.
Do not stage certification/last_certification.*.
```

---

## 2. Evaluation (log vs gap)

### Why the bin warns

`git-manager` is a **binary crate only** (`[[bin]]` `src/main.rs`, no `[lib]`). `run-dev.sh` compiles **release `git-mgr`**, not `cargo test`. `pub` / `pub(crate)` items used only from `#[cfg(test)]` modules are unused in that graph. `github/mod.rs` already notes that device-flow parsers and `MemoryTokenStore` have no extra bin callers.

Kit clippy (`-D clippy::correctness,suspicious,style -A clippy::complexity`) **passed**. These 64 lines are rustc `unused_imports` / `dead_code`, not Domain B failures.

`cargo fix --bin git-mgr` suggesting **7** edits is **not** a safe apply: at least `pub(crate) use align::split_display_lines` is how `src/git/tests.rs` calls `super::split_display_lines`.

### Warning inventory (64)

Grouped as rustc emits them (one diagnostic can name several methods/variants).

| Class | Count | Examples | Disposition |
|-------|------:|----------|-------------|
| **I — unused import / redundant re-export** | 7 | `align.rs` / `resolve.rs` `use super::*`; `remote.rs` `PathBuf`; `editor.rs` `MdInline`; `git/mod.rs` `split_display_lines` re-export; `github/mod.rs` `github_user_agent`, `github_viewer_private_repos_body` | P1: remove true unused imports. **cfg(test)** the re-exports tests still need. |
| **T — test-only helper compiled into the bin** | ~40 | Copy helpers in `files_changes.rs`; `history_nav_*`; `load_commits` / `list_commits` full walks; `stash_pop` / `stash_drop` / `load_stash_file_sides` / `refuse_missing_stash`; GitHub page-URL and publish-copy helpers; `MemoryTokenStore`; `TEST_CLIENT_ID`; parse helpers used only from `github/tests.rs`; `tools_session_repo_cmp`; `pty_foreground_is_busy`; worktree `RepoSlot` / `repo_pane_slots` / `unix_*` | P2: `#[cfg(test)]` **on the same leaf**. Do not move files if `WINDOW`/`WALK` oracles grep the name. |
| **K — keep-set (must stay in the bin)** | ~10 | `GithubNetworkReason::{OpenRepo,Timer,ModeEnter,PickerOpen}`; `github_picker_open_uses_transport`; `StashKeepAll::Newest`; `GitHubError::BadRefreshToken`; `GitHubClient::{client_id,is_configured,refresh_tokens}` + `refresh_tokens` / parse_refresh_*; GTK `account_page` / `stash_wrap` | P3: `#[allow(dead_code)]` with a one-line reason, or a trivial product read. **Do not delete.** |
| **U — unwired product API** | (subset of K) | GUI never calls `refresh_tokens` (`src/app/` has no match) | P4 documents; **do not cfg(test)**; do not implement refresh here |

### Import rows (P1, surgical)

| Path | Warning | Safe fix |
|------|---------|----------|
| `src/git/align.rs:3` | `use super::*` unused | Delete the import |
| `src/git/remote.rs:5` | `PathBuf` unused | Drop `PathBuf` from the use list |
| `src/git/resolve.rs:3` | `use super::*` unused | Delete if still unused after a compile; keep `Path`/`PathBuf` that the leaf uses |
| `src/worktree/editor.rs:21` | `MdInline` unused in the leaf | `use crate::markdown;` only; tests already `use super::*` and name `MdInline` |
| `src/git/mod.rs:89` | `pub(crate) use align::split_display_lines` | **Keep**, wrap `#[cfg(test)]` (P1 if isolated, else P2) |
| `src/github/mod.rs:60,63` | `pub(crate) use` of `github_user_agent`, `github_viewer_private_repos_body` | Tests use `super::*`. Wrap those names `#[cfg(test)]` or drop if `pub use oauth::*` / `repo::*` already re-exports **pub** items — these two are `pub(crate)`, so **cfg(test) re-export**, do not delete |

### Test-only rows (P2)

Product already has the live path; the warned name is the test/full-walk/copy helper.

| Surface | Unused in bin | Live product path |
|---------|---------------|-------------------|
| History walk | `load_commits`, `list_commits`, `load_commits_for_branch`, `list_commits_for_branch`, `load_all_branch_commits`, `list_all_branch_commits` | `load_commits_page` / `load_commits_for_branch_page` / `load_all_branch_commits_page` (`history_list.rs`) |
| Stash | `stash_pop`, `stash_drop`, `load_stash_file_sides`, `needs_resolution`, `resolution_count` | `inspect_stash_pop`, `stash_pop_resolved`, one-path unstash/drop |
| Stash copy | `stash_pop_heading`, `stash_pop_body`, `stash_drop_body`, `unstash_all_heading`, `unstash_all_body`, `github_publish_bar_visible` | Dialog builders; tests assert the strings |
| History nav | `history_nav_len`, `history_nav_items_from` | Windowed History list (history-list-v1) |
| GitHub chrome | `github_picker_uncloned`, `github_user_repos_page_url`, `github_user_repos_private_page_url`, `github_publish_*` copy/enabled helpers, `github_repo_about_stats_copy`, `parse_user_repos`, device/poll parsers | Soup3 list/create/about in `github_home.rs`; `parse_user_repos_keep_valid` for live pages |
| Tools / worktree | `tools_session_repo_cmp`, `pty_foreground_is_busy`, `line_change_only_check_label`, `is_mgr_rel`, `repo_view_default`, `RepoSlot`, `repo_pane_slots`, `combined_or_mixed`, `format_unix_mode`, `unix_user_name`, `unix_group_name` | Live comparators/busy probe/properties use sibling functions |

### Keep-set rows (P3)

| Item | Why it stays in the bin |
|------|-------------------------|
| `GithubNetworkReason::{OpenRepo,Timer,ModeEnter,PickerOpen}` | Deny catalog. Allow-lists must compile. Tests construct the deny variants. [SECURITY.md](../../../SECURITY.md) forbids sockets on open / timer / mode enter / picker open. |
| `github_picker_open_uses_transport() -> false` | Trust contract function |
| `StashKeepAll::Newest` | Policy + tests; UI Unstash-all uses `Stashed` / `Current` (“Latest”) |
| `GitHubError::BadRefreshToken`, refresh parsers, `GitHubClient::refresh_tokens` | Token lifecycle API; GUI does not call it yet (class U) |
| `account_page`, `stash_wrap` on session structs | GTK widgets built and packed; rustc “never read” is field-read, not unused UI. Oracles grep `account_page.append` / `stash_wrap.append` |

---

## 3. Locked warning classes

| Class | Rule |
|-------|------|
| **I** | Remove unused `use` lines. Never `cargo fix --bin git-mgr` blindly. |
| **T** | `#[cfg(test)]` on the existing function/type in the **same file**. Update source oracles in the same commit if a grep string would vanish. |
| **K** | `#[allow(dead_code)]` on the field/variant/fn with a factual comment (`deny catalog`, `GTK hold`, `token refresh API`). |
| **U** | Record on the board / this OOO. New program to wire GUI refresh. Not a delete. |

**Exit shape for the program:** `run-dev.sh` rustc unused is **only** class K allows (ideally zero I and zero T). Kit clippy deny set unchanged.

---

## 4. Security compliance

Evaluated against [SECURITY.md](../../../SECURITY.md) and [kit/rules/security.md](../../../kit/rules/security.md). Evidence: `certification/last_certification.txt` post 2026-09-20 `OverallPass=true`.

| Check | Result | This program |
|-------|--------|--------------|
| Domain B rustfmt + kit clippy | Pass (clippy 122 ms in that cert) | Keep; unused is not clippy `-D` |
| Domain A `cargo audit` | Pass; **5 allowed warnings** (git2 unsound, `certify.py`) | Do not “fix” by vendoring libgit2 |
| Domain A bandit + pylint 10.00 | Pass | Nautilus untouched |
| ELF GNU_RELRO / BIND_NOW / PIE | Pass | Untouched |
| Secrets inventory | **Not declared** (no Gitleaks row) | Do not add a surface this program |
| Tokens | libsecret only; no `client_secret` | Do not move `MemoryTokenStore` into production |
| Silent GitHub HTTP | Forbidden on open / timer / GitHub tab enter / Ctrl+O open | Keep deny variants (class K) |
| Distro libgit2 | `LIBGIT2_NO_VENDOR=1` | Unchanged |
| Unwired `refresh_tokens` | Implemented + tested; **GUI never calls** | Class U — expired access tokens may fail Fetch/Push until Sign in again. **Do not** add silent refresh. Document only unless a later program is registered |
| Dead full-history walks in the bin | Compiled but uncalled | P2 `cfg(test)` so UI cannot start calling them by accident |

**Not a finding:** rustc unused on test helpers is not a privilege, network, or secret-store defect.

**Must not in P2/P3:** `cfg(test)` on `refresh_tokens`, `Soup3Transport` production paths, or `github_*_is_allowed`.

---

## 5. Navigation and load

The compile log has **no** timings for tab switch, History paint, or Tools overlay.

| Fact | Implication |
|------|-------------|
| History already uses `HISTORY_PAGE_SIZE` + `load_*_page` ([history-list-v1](../archive/history-list-v1/)) | Do not reopen History hosting |
| Full `load_commits` / `list_commits` exist for tests | P2 `cfg(test)` is the only load-related win: they cannot be wired into the UI by mistake |
| Unused GTK fields | Not extra widgets; parents already pack them |
| Release LLVM DCE | Uncalled `pub` items may still compile; `cfg(test)` is the honest cut |

UI/UX navigation work stays **deferred** until a measured stall exists. Do not mix Tools/markdown spring fixes into this program.

---

## 6. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Binary crate, tests in-tree | Unused ≠ untested |
| Continuity overlay on `src/app/window/`, `src/git/`, `src/github/`, `src/worktree/` | Surgical; one surface per commit inside a phase when practical |
| Source oracles in `pane_tests.rs` / `picker_size.rs` | Keep names in the same leaf or update oracles same change set |
| Kit clippy allows complexity; does not deny rustc unused | Hygiene, not a new inventory row |
| quality-v1: no live `crates/` | No package split |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Git leaf | `src/git/{mod,align,remote,resolve,walk,stash}.rs` |
| GitHub protocol | `src/github/{mod,chrome,oauth,repo,secret,about}.rs` |
| Window / session | `src/app/window/{files_changes,sidebar,session}.rs` |
| Tools / worktree | `src/tools/{pane,process}.rs`; `src/worktree/{editor,policy,mgr,workdir}.rs` |
| Tests / oracles | matching `*_tests.rs`, `src/git/tests.rs`, `src/github/tests.rs` |
| Docs | this annex, [docs/WORKBOARD.md](../../WORKBOARD.md), [CHANGELOG.md](../../../CHANGELOG.md) |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | `docs/plan/warn-hygiene-v1/`, `docs/WORKBOARD.md`, `docs/README.md`, `docs/plan/README.md`, `CHANGELOG.md` | `src/**`, certification pair |
| **P1** | unused `use` lines + `#[cfg(test)]` on the two `mod.rs` re-export lists named above | Behavior, SECURITY, GTK layout, `cargo fix` whole-bin |
| **P2** | `#[cfg(test)]` on class T items; oracle updates | Deleting keep-set; moving helpers to new files without oracle updates; calling full walks from UI |
| **P3** | `#[allow(dead_code)]` on class K; optional unused-field prefix only if oracles still match | Removing GTK fields that construction still names; deleting deny variants |
| **P4** | SECURITY/CHANGELOG note if a keep-set comment is promoted; audit still 5 allowed git2 | Implementing token refresh; adding Gitleaks; vendoring libgit2 |
| **P5** | verify commands; workboard close-out | New features |

---

## 7. QA contracts

Same-change-set tests (qa-rules). Live GUI is manual, not Domain A/B.

| ID | Contract |
|----|----------|
| T1 | `cargo fmt --check` exits 0 |
| T2 | Kit clippy (`-D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`) exits 0 |
| T3 | `cargo test --all-targets` exits 0 |
| T4 | `cargo audit` exits 0; git2 unsound **warnings** still allowed |
| T5 | pylint 10.00 + bandit on `src/nautilus/` when that tree is untouched may skip; run if P2/P3 do not touch Python |
| T6 | P1 does not change GUI/CLI verbs ([CLI-GUIDE.md](../../../CLI-GUIDE.md) unchanged) |
| T7 | `src/git/tests.rs` still calls `split_display_lines` (via `super::` or `align::`) |
| T8 | `src/github/tests.rs` still reaches `github_user_agent` and `github_viewer_private_repos_body` |
| T9 | History UI still contains `load_commits_page` / `load_commits_for_branch_page` / `load_all_branch_commits_page`, not `load_commits(` |
| T10 | `github_clone_is_allowed(OpenRepo/Timer/ModeEnter/PickerOpen)` stays false in tests |
| T11 | `MemoryTokenStore` is not constructed from `src/app/` |
| T12 | After P1, the 7 import diagnostics are gone from `cargo build --release --bin git-mgr` |
| T13 | After P2, class T diagnostics are gone; class K may remain |
| T14 | `WINDOW` / `WALK` / `PROCESS` oracles that grep helper **names** still pass |
| T15 | `stash_pop` / `stash_drop` tests in `src/git/tests.rs` still compile (cfg(test) keeps them) |
| T16 | No new `unsafe`, no vendored libgit2, no token in Debug |
| T17 | `refresh_tokens` remains in the non-test `oauth.rs` graph |
| T18 | Do not stage `certification/last_certification.*` |
| T19 | `run-dev.sh` post `OverallPass=true` after product phases |
| T20 | Unstash-all product path still uses `StashKeepAll::Stashed` / `Current`, not a deleted `Newest` |

---

## 8. Master order of operations

```text
P0 Lock classes + annex
   → this OOO + board Optional annex
        │
        ▼
P1 Unused imports / cfg(test) re-exports
   → T1–T8, T12; 7 import diagnostics gone
        │
        ▼
P2 cfg(test) class T helpers (same leaf)
   → T3, T9, T11, T13–T15; no full walk in UI
        │
        ▼
P3 Keep-set allows (deny enums, GTK holds, refresh API)
   → T10, T17, T20; remaining unused is documented allow
        │
        ▼
P4 Security follow-through (no silent net; refresh deferred)
   → T4, T16; SECURITY unchanged unless a promise is added
        │
        ▼
P5 Verify + archive
   → T1–T4, T18–T19; annex git mv
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Evaluation | Must not delete keep-set while cleaning imports | Annex linked; classes I/T/K/U locked |
| **P1** | Imports | Lowest blast radius; proves `super::` re-export rule | Zero class I diagnostics; tests T7–T8 |
| **P2** | Test-only cfg | Needs the re-export rule from P1 | Zero class T diagnostics; History still paged |
| **P3** | Keep-set | After T is gone, remaining unused is intentional | Allows only on K; deny variants remain |
| **P4** | Trust | Separate from rustc allows so refresh is not “fixed” by cfg(test) | Audit policy unchanged; U recorded deferred |
| **P5** | Close | Gates + archive | Board complete; CHANGELOG if product comments shipped |

Defer per-phase implementation detail until that phase is `active`.

### Active phase brief

### P2

| Field | Value |
|-------|--------|
| **Current state** | Class I imports are gone. Release `git-mgr` still emits **57** rustc `dead_code` warnings (test-only helpers plus keep-set). |
| **Issue** | Test-only full walks and copy helpers compile into the bin. Source oracles grep those names in the same leaf. |
| **Fix** | `#[cfg(test)]` on class **T** items in the **same file**. Do not move files. Update `WINDOW` / `WALK` / `PROCESS` oracles in the same change set only if a grep string would vanish (it should not). |
| **Allow** | Class T leaves: `src/git/walk.rs`, `src/git/stash.rs`, `src/app/window/files_changes.rs`, `src/app/window/sidebar.rs`, `src/github/{chrome,oauth,repo,about,secret}.rs`, `src/tools/{pane,process}.rs`, `src/worktree/{policy,mgr,workdir}.rs`; matching `*_tests.rs` / `src/git/tests.rs` / `src/github/tests.rs` / oracles |
| **Deny** | Class K/U: `GithubNetworkReason` deny variants, `github_picker_open_uses_transport`, `StashKeepAll::Newest`, `GitHubError::BadRefreshToken`, `refresh_tokens` / parse_refresh_* / `GitHubClient::{client_id,is_configured,refresh_tokens}`, GTK `account_page` / `stash_wrap`. No `src/lib.rs`. No certification pair. |
| **Exit** | T1–T4, T9, T11, T13–T15. Class T diagnostics gone; class K may remain. History UI still uses `load_*_page`. |

---

## 9. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| P0 | Author checklist on annex + board + indexes; relative links |
| P1 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; T12 via `cargo build --release --bin git-mgr` 2>&1 |
| P2 | Same as P1 plus T9, T13–T15 |
| P3 | Same as P1 plus T10, T17, T20 |
| P4 | T4, T16; [SECURITY.md](../../../SECURITY.md) still matches if untouched |
| P5 | T1–T4, T18–T19; workboard archive checklist |

Do not invent `meson test` or rustc-unused-as-Domain-B.

---

## 10. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| P0 | [CHANGELOG.md](../../../CHANGELOG.md) (program registered); this annex; board; `docs/README.md`; `docs/plan/README.md` |
| P1–P3 | CHANGELOG one line if a developer-facing warning budget is worth recording; catalog README only if a listed helper moves |
| P4 | [SECURITY.md](../../../SECURITY.md) **only** if token refresh is promised or explicitly deferred as a trust sentence |
| P5 | Board archive; CHANGELOG program complete |

No CLI-GUIDE bump unless a verb changes (it must not).

---

## 11. Risks and rollback

| Risk | Mitigation |
|------|------------|
| `cargo fix` drops a `super::` re-export | P1 allow-list; T7–T8 |
| `cfg(test)` moves a helper and `WINDOW.contains("fn_name")` fails | Same leaf; update oracle same commit |
| `cfg(test)` on `refresh_tokens` hides an unwired trust path | Class U / P3 keep-set; T17 |
| Deleting `OpenRepo` makes allow-lists vacuously true | Class K; T10 |
| Full `load_commits` accidentally used in UI later | P2 removes it from the bin graph (T9) |
| Mixing Tools/markdown work | Non-goal; continuity overlay |
| Certification dirty tree | Never stage the pair |

Rollback: revert the phase commit. P0 is docs-only.

---

## 12. Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | P1: unused imports gone; cfg(test) re-exports; P2 brief (2026-09-20) |
| 1.0.0 | P0: classify 64 `git-mgr` release unused warnings; lock I/T/K/U; security and load eval (2026-09-20) |
