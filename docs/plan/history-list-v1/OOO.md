---
title: "history-list-v1 — order of operations"
description: Owns diagnosis, QA contracts, phased OOO, verification, and risks for History-tab commit-list performance (windowed rows, paged walk).
version: "1.0.3"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../CLI-GUIDE.md
  - ../../../SECURITY.md
last_updated: "2026-09-18"
---

# history-list-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Verbs:** [CLI-GUIDE.md](../../../CLI-GUIDE.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — local git2; no hooks; Restore confirmed  
**Continuity:** [docs/project_build/continuity.md](../../project_build/continuity.md)

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [QA contracts](#2-qa-contracts)
3. [Diagnosis (locked)](#3-diagnosis-locked)
4. [Constraint map](#4-constraint-map)
5. [Master order of operations](#5-master-order-of-operations)
6. [Verification](#6-verification)
7. [Docs and CHANGELOG on ship](#7-docs-and-changelog-on-ship)
8. [Risks and rollback](#8-risks-and-rollback)
9. [Document history](#9-document-history)

---

## 1. Goals and non-goals

History must stay an accordion of commits (one open, lazy files, confirmed Restore) while opening and scrolling a large local repo stays on the GTK frame.

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Opening the History tab does not walk **every** reachable commit on the GTK thread before first paint. First paint is a **page** of newest commits (`git log` order). |
| G2 | The sidebar does not instantiate an `AdwExpanderRow` for every loaded commit. Widgets exist for the **visible range plus overscan** only. |
| G3 | Arrow-key History navigation, one-open accordion, file rows, Before/After, and confirmed **Restore** keep working. `HistoryCursor.commit` is a **stored** index, not a widget index. |
| G4 | **View all** lists the union of local branches (lanes on non-trunk commits) without building `CommitInfo` once per branch and again for the union. |
| G5 | Scrolling (or an honest “older” sentinel) **appends** the next walk page without dropping the current cursor or rebuilding the pages already shown. |
| G6 | Live refresh does not `remove_all` + rebuild when the painted oid prefix is unchanged. |
| G7 | git2 work for listing commits may run on a **worker** that opened its **own** `Repository`. GTK and expander fill stay on the main loop. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| `GtkListView` / `ColumnView` rewrite | `AdwExpanderRow` is a `ListBoxRow`. ListView is a later program if G2+G5 still fail |
| Silent `--first-parent` default | Tests pin History to `git log` subjects, not `--first-parent` |
| Loading more history into RAM “to go faster” | Opposite of G1/G2 |
| Sharing one `git2::Repository` across threads | libgit2 is not a shared handle |
| History search / graph / remote refs | Unrelated |
| Files Versions path log, GitHub lists, Nautilus | Different walks |
| Changing Restore confirm, hooks, or network | Trust unchanged |
| `MimeType=inode/directory` | Unchanged invariant |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
One protected surface per product commit (src/git/* then src/app/window/*).
History walk stays local git2; no hooks; no silent network.
Restore stays confirmed; dest is one local branch (worktree only if that branch is HEAD).
Unbounded git log helpers used by tests remain; GUI listing uses the paged API after P3.
cargo test --all-targets is required on product phases and is not Domain A/B.
Declared Domain B: cargo fmt --check + kit clippy. Domain A: cargo audit.
Python / Nautilus: skip.
Do not add meson test or gtk::init to Domain A/B.
```

---

## 2. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Tests, fixtures, and helper names in this table are contracts: they land in the **same change set** as the behavior. Python: **skip**. Do not add `meson test` or `gtk::init` to Domain A/B.

GTK-free tests only: extract pure helpers (page, window range, nav). Window oracles may `include_str` / `WINDOW_ORACLE`. Do **not** require linux.git in CI.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Unbounded `list_commits` / `load_commits` on the 3-commit fixture still match `git log` subjects, authors, and ids (existing fixture contract kept) | **P1** | unit (existing + still green) |
| T2 | Paged list from a tip with `limit = n` returns the first `n` commits of the unbounded walk (newest first). `n = 0` → empty. `n ≥ len` → full list, exhausted | **P1** | unit |
| T3 | Page after the last oid of page 1 continues the walk with **no duplicate and no skip** versus the unbounded slice | **P1** | unit (fixture ≥ 5 commits, `limit = 2`) |
| T4 | Unborn / missing HEAD: paged list is empty and exhausted | **P1** | unit |
| T5 | `list_all_branch_commits` on the topic-lane fixture still: 4 commits, side subject first with lane `topic` / index 0, trunk commits `lane = None` | **P1** | unit (existing `view_all_lanes_side_branch_commits_only`) |
| T6 | View-all membership uses **oid sets** (or equivalent), not a second `CommitInfo` walk per branch. Oracle: `list_all_branch_commits` body does not call `list_commits_for_branch` in a per-branch `CommitInfo` loop | **P1** | oracle (`include_str` of `walk.rs`) |
| T7 | Paged View-all first page preserves lane assignment for commits on that page | **P1** | unit |
| T8 | `list_commits_touching_path` (Files Versions) is unchanged | **P1** | unit (existing) + deny list |
| T9 | `history_window_range(first_visible, visible_count, overscan, stored_len)` returns a half-open index range clamped to `0..stored_len`, covering the viewport plus overscan | **P2** | unit (GTK-free) |
| T10 | Collapsed nav length equals `stored_len`, not the number of live expander widgets. `HistoryCursor.commit` may be larger than `expanders.len()` | **P2** | unit (`history_nav_items_from` / sibling helper) |
| T11 | Stepping Up/Down does **not** allocate a `Vec` of every commit cursor. Oracle: History arrow path does not rebuild `history_nav_items` as `0..stored_len` on each key | **P2** | oracle + unit step helper |
| T12 | Only the window range is appended to the `ListBox`. Oracle: `replace_rows` / window apply does not `for commit in commits { list.append(expander) }` over the full slice after P2 | **P2** | oracle (`WINDOW_ORACLE` / `history_list.rs`) |
| T13 | Expanding a windowed row still lazy-fills files/message/meta once (`filled` set). Unrelated expanders stay collapsed | **P2** | oracle (existing expand path stays) |
| T14 | Worker listing does not use `gtk::` / `glib::` types. Oracle: spawn path is `std::thread` (or equivalent) + `glib::idle_add_local` / channel onto the main loop | **P3** | oracle |
| T15 | Worker opens its **own** `git2::Repository` from the path; it does not receive a `&Repository` from the UI thread | **P3** | oracle + unit (second open on fixture path) |
| T16 | Stale page (branch changed or repo closed before the idle lands) is dropped; it does not `append` onto another branch’s list | **P3** | unit helper (generation / token) |
| T17 | Next page **appends** after the last stored id; first page still newest-first; cursor index is preserved | **P3** | unit (page concat) + oracle (UI calls append, not full `replace_rows`) |
| T18 | `reload_history_scope` / live refresh skips `remove_all` when the new first-page oids equal `stored` prefix (and branch unchanged) | **P4** | oracle + unit fingerprint |
| T19 | Domain A/B + `cargo test --all-targets` green on each product phase | P1–P4 | gates |
| T20 | CLI-GUIDE History sentence: tab-open load **and** windowed/paged listing, same change set as first user-visible GUI change | **P3** (P2 if widget window is already user-visible) | doc |
| T21 | SECURITY Writes/network/hooks still match; no new sockets; Restore still confirmed | P1–P4 | doc / review |
| T22 | Default walk is **not** `--first-parent`. Oracle: paged walk does not set first-parent simplify unless a later program names it | **P1** | oracle + T1 |

**Manual (not Domain A/B, not a phase-complete blocker):** on a large local repo, time `list_commits_*` vs first History paint before P1 and after P3. Record in the phase Progress Tracker note if surprising; do not add a CI repo.

---

## 3. Diagnosis (locked)

Facts from the tree at program open. Do not “fix” a different cause without updating this table in the same phase.

### 3.1 Two independent costs

| Fact | Where | Implication |
|------|-------|-------------|
| `list_commits_from_oid` walks **all** reachable commits (`TOPOLOGICAL \| TIME`), no limit | `src/git/walk.rs` | Opening History on a large repo allocates a full `Vec<CommitInfo>` before paint |
| That walk runs on the GTK thread | `ensure_history_rows`, `apply_branch_filter`, `reload_history_scope` | UI freeze equals walk + widget build |
| `replace_rows` `remove_all` then one `AdwExpanderRow` per commit, pushed to `expanders` | `history_list.rs` | `gtk::ListBox` is not virtualized; `bind_model` still instantiates every row |
| `AdwExpanderRow` is a `ListBoxRow` | libadwaita | Not a legal `GtkListView` item. Window the ListBox; do not swap widgets in this program |
| Expander **children** (files, message, Restore) fill only on expand | `fill_expander` + `filled` set | Keep this; it is not the list-open cost |
| History is already deferred until the tab is shown | `history_ready`, `ensure_history_rows`, CLI-GUIDE | Keep this; it is not enough for a large tab-open |
| `history_nav_items` builds a `Vec` of every commit (plus files if open) on each arrow | `sidebar.rs` | Coupled to `expanders.len()`; breaks if widgets are windowed unless cursor is stored-based |
| Live refresh calls `replace_rows` whenever `history_ready` | `repo_watch.rs` `reload_history_scope` | Re-walk + destroy every expander on `.git` events |

### 3.2 View all

| Fact | Where | Implication |
|------|-------|-------------|
| Per local branch: full `list_commits_for_branch` → `HashSet` of ids; then a union `revwalk` builds `CommitInfo` again | `list_all_branch_commits` | **O(branches × commits)** plus a second union walk |
| Lane only when the commit is **not** on trunk (`default_history_branch`) | same | Membership can be oid-only; `CommitInfo` only on the union (paged) walk |
| Tests pin 4-commit topic lane | `view_all_lanes_side_branch_commits_only` | G4 must keep that result |

### 3.3 What is *not* the bug

| Fact | Implication |
|------|-------------|
| Session switch skipping history until the History tab | Keep |
| First-parent **diff** for files/preview | Keep; that is not the log walk |
| Files Versions `list_commits_touching_path` | Out of scope (T8) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Window shell is a protected surface | Surgical edits in `history_list.rs`, `sidebar.rs` nav, `session.rs` fields, `repo_watch.rs` reload, `session_bind.rs` if signals |
| Local Git is a protected surface | Paged walk + View-all membership in `walk.rs` + `tests.rs` **before** the UI consumes the API |
| Continuity: one protected surface per commit | P1 git; P2–P4 window (P4 fingerprint may stay window-only if git returns the page) |
| Accordion + Restore are L4 | Do not replace expanders with a master-detail pane in this program |
| `WINDOW_ORACLE` concat includes `history_list.rs` / `sidebar.rs` / `repo_watch.rs` | Oracle tests update in the same window commit |
| Collapsed expander height is roughly uniform | Index ↔ scroll mapping is viable without ListView |
| libgit2 `Repository` is not shared across threads | Worker `open`s the path; UI keeps using its own opens for expand/Restore |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Local Git | `src/git/walk.rs`, `src/git/tests.rs`, `src/git/mod.rs` (re-export / crate docs if a public page type is named), `src/git/README.md` |
| Window | `src/app/window/history_list.rs`, `sidebar.rs` (History nav only), `session.rs` (stored / window / generation fields), `repo_watch.rs` (`reload_history_scope` / open path), `session_bind.rs` only if the worker idle must connect; `src/app/window/README.md` |
| L4 | `CLI-GUIDE.md` History paragraph; `CHANGELOG.md`; `SECURITY.md` only if Writes/network change |
| Board / annex | `docs/WORKBOARD.md`, this pack, `docs/README.md`, `docs/plan/README.md`, `kit/RULES.md` map row |

**Do not touch:** `src/github/` protocol, Tools PTY, Files tree, GitHub stash/hunk, Nautilus, Restore dialog copy unless a compile break, `list_commits_touching_path`.

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | This annex, workboard, plan indexes, docs README, RULES map row | Product `.rs`, CHANGELOG |
| **P1** | `src/git/walk.rs`, `tests.rs`, `mod.rs` / git README if a public page type is named | Window; changing Files Versions; `--first-parent` default; removing unbounded helpers |
| **P2** | `history_list.rs`, `sidebar.rs` History nav, `session.rs` window fields, window README, pane/window oracles | git2 walk API; worker threads; ListView; Restore leaf |
| **P3** | Window consume of P1 page API; worker + generation token; `repo_watch` / `session_bind` as needed; CLI-GUIDE History sentence; CHANGELOG | Sharing `Repository`; `gtk::` on the worker; first-parent log |
| **P4** | `reload_history_scope` fingerprint skip; CHANGELOG if still a separate user-visible ship | Removing `.git` watch; skipping refresh when oids **changed** |

---

## 5. Master order of operations

```text
P0  Open this annex
   → Board primary history-list-v1; OOO linked; no product code
        │
        ▼
P1  Paged git walk + View-all oid membership
   → T1–T8, T19, T22; GUI still may call unbounded helpers
        │
        ▼
P2  Windowed ExpanderRow projection
   → T9–T13, T19; stored index is cursor truth; ListBox still the host
        │
        ▼
P3  Worker + append pages into History
   → T14–T17, T19–T21; first paint is a page; older commits on scroll/sentinel
        │
        ▼
P4  Live-refresh identity
   → T18–T21; unchanged oid prefix does not destroy rows
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Annex | Law before code | Board + this pack; no `.rs` |
| **P1** | Git page API | Window and worker need a resumable walk; View-all fix is git-only | T1–T8, T22; unbounded tests still green |
| **P2** | Widget window | ListBox explosion is independent of git; nav must move to stored indices **before** stored is a partial page | T9–T13; accordion/Restore chrome unchanged |
| **P3** | Async + append | Needs P1 API and P2 stored cursor so a short `stored` is not “end of history” | T14–T17; CLI-GUIDE |
| **P4** | Refresh skip | Cheap only after replace is not the only apply path | T18; still refresh when oids change |

Defer per-phase implementation trackers until that phase is `active`. Ordered commits inside a phase: **git leaf + fixtures**, then **window + L4**.

**Planning defaults** (tune in the phase; keep T-ids): first page **256** commits; overscan **24** rows; collapsed row height measured once from a live expander (fallback constant if unmapped). Worker owns the `revwalk` (or equivalent cursor) for that generation; the UI does not re-walk from the tip on every page.

**Deferred (not this program):** `GtkListView` host; optional `--first-parent` filter.

### Product verbs (lock)

| Verb | Git | Confirm | Result |
|------|-----|---------|--------|
| Open History tab | Paged walk (P3) | No | Newest page of expanders; older not in RAM yet |
| Scroll / older sentinel | Next page append | No | More rows; cursor kept |
| Expand commit | `load_commit_files` + preview message (main thread, lazy) | No | Files + message + Restore row |
| Select file | `load_file_sides` | No | Before/After |
| Restore | `restore_branch_to_commit` | Existing confirm | Unchanged |
| Branch dropdown / View all | New walk generation | No | Replace `stored`; window rebuilds |
| Live `.git` refresh | Compare oid prefix (P4) | No | No-op or new generation |

### Active phase brief

Fill **only** the phase that is `active` on the board, plus the next `open` if needed to start it.

### P0

| Field | Value |
|-------|--------|
| **Current state** | No open program. History walks all reachable commits on the GTK thread and builds one expander per commit. |
| **Issue** | Multi-phase work was not on the board. |
| **Fix** | Register `history-list-v1`; annex + OOO; indexes; RULES map row. |
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/history-list-v1/`, `docs/README.md`, `docs/plan/README.md`, `kit/RULES.md` map row |
| **Deny** | Product `.rs`, CHANGELOG (no user-visible behavior yet) |
| **Exit** | Board primary `history-list-v1`; Optional annex this folder; Next phase **P1** |

### P1 *(shipped this phase)*

Paged `CommitWalkPage` (`list_commits_page`, `list_commits_for_branch_page`, `list_all_branch_commits_page`). View-all membership is `collect_reachable_oids`. Unbounded helpers remain. GUI still calls unbounded loaders.

### P2 *(shipped this phase)*

Windowed `AdwExpanderRow` projection with spacers; `HistoryCursor.commit` is a stored index; arrows use `history_cursor_step`.

### P3 *(shipped this phase)*

Worker `fetch_commit_page` + `HistoryPageEvent` generation token; first paint is a page; older pages append. CLI-GUIDE History sentence + CHANGELOG.

### P4

| Field | Value |
|-------|--------|
| **Current state** | Live refresh calls `request_history_page(..., true)` which clears rows before the new page lands. |
| **Issue** | Unchanged oid prefix still destroys History widgets. |
| **Fix** | Refresh without clearing; skip `replace_rows` when first-page oids match `stored` prefix (branch unchanged). |
| **Allow** | `reload_history_scope` fingerprint skip; CHANGELOG if skip-rebuild is user-visible |
| **Deny** | Removing `.git` watch; skipping refresh when oids **changed** |
| **Exit** | T18–T21 green |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | Author checklist; relative links; last citations remain. No cargo. |
| **P1–P4** | `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `cargo audit`; `cargo test --all-targets`; phase T-ids green |
| Trust | [SECURITY.md](../../../SECURITY.md) Writes/network/hooks still match; Restore confirmed; worker is still local git2 |
| Docs | [CLI-GUIDE.md](../../../CLI-GUIDE.md) History paragraph on first user-visible GUI ship (P3; P2 if windowing is already user-visible); CHANGELOG; git/window READMEs if public names are new |

Do not invent `meson test` as Domain A/B. `certify.py` is optional smoke, not a phase exit. Python/Nautilus: skip. Do not add `gtk::init` unit tests to complete a phase.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 / catalog |
|-------|----------------|
| **P0** | Workboard, annex, plan index, docs README, RULES annex row |
| **P1** | `src/git/README.md` if a public page type is named. No CLI-GUIDE until GUI uses it. CHANGELOG only if a public git helper is user-facing (usually **no**) |
| **P2** | CHANGELOG if users feel faster first paint with a full `stored` (optional). CLI-GUIDE only if it claims “one row per commit in the widget tree” |
| **P3** | CLI-GUIDE: History still loads when the tab is shown; listing is paged/windowed. CHANGELOG. window README |
| **P4** | CHANGELOG if skip-rebuild is user-visible (no list flash). CLI-GUIDE only if it claimed full rebuild on watch |

README use-case row already names History accordion; do not add a second row.

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| P1 pages the GUI without P2/P3 “load older” | **Denied** for GUI callers until P3. P1 adds API only; unbounded helpers stay |
| Windowing with widget-index cursors | T10–T11: stored index; do not use `expanders.len()` as history length |
| `AdwExpanderRow` in `GtkListView` | **Denied** this program |
| Sharing `Repository` with a worker | T15; open path on the worker |
| Stale worker paints the wrong branch | T16 generation token |
| `--first-parent` “to go faster” | T22; product change belongs in a later program |
| P4 skip traps a real new commit | Fingerprint is oid prefix **and** branch; mismatch rebuilds |
| Two protected surfaces in one commit | Split git then window; parent tracker lists both SHAs |
| Scope creep (search, graph, ListView) | Non-goals; ListView is deferred |

Rollback: revert the phase commit(s). Do not leave a paged GUI with no way to see older commits.

---

## 9. Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | P3 shipped: worker paged History walk, CLI-GUIDE (2026-09-18) |
| 1.0.2 | P2 shipped: windowed History expanders, stored-index nav (2026-09-18) |
| 1.0.1 | P1 shipped: paged `CommitWalkPage`, View-all oid membership (2026-09-18) |
| 1.0.0 | Open annex: windowed History rows, paged walk, View-all oid membership, worker list (2026-09-18) |
