---
title: "stash-ui-v1 — order of operations"
description: Owns diagnosis, QA contracts, phased OOO, verification, and risks for Stashed files click lag and one-file Unstash dialog consistency.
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
last_updated: "2026-09-16"
---

# stash-ui-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Verbs:** [CLI-GUIDE.md](../../../CLI-GUIDE.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — confirmed stash pop/drop; bytes as data; no hooks  
**Continuity:** [docs/project_build/continuity.md](../../project_build/continuity.md)  
**Prior archaeology:** [stash-ab-review-ooo](../archive/stash-ab-review-ooo.md) (composer parent + fill skip while Review each; **not** this lag)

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

GitHub **Stashed files** must stay clickable under live refresh, and **Unstash** on one listed file must always present the same conflict chrome.

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Clicking listed stash files in quick succession always selects and previews that path. No ~1s list flash, no dropped clicks. |
| G2 | Live status refresh (1s poll and `.git` FileMonitor) does not destroy stash list widgets when the stash listing is unchanged. |
| G3 | Row **Unstash** on one file always uses the same conflict dialog when that path **Diverges**: heading = that path; extra child Stashed vs Latest (date + size); **Which file to keep?**; Cancel / Stashed / Latest (Latest default). |
| G4 | Row **Unstash** never opens the batch **Which files to keep?** dialog. Preview **Unstash** (Keep stashed) does not open a second, different dialog for the same path. |
| G5 | **Unstash** of one listed file must not drop sibling paths in the same stash commit. Last path in that stash may drop the entry. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Unstash all chrome | Already contracted: always batch keep dialog |
| Stash save / Stash this file / Delete | Untouched unless a compile break |
| Removing the 1s worktree poll | Unstaged/Staged still need it; `.git` watch does not see worktree edits |
| Skip `fill_stashes` for the whole time Stashed files is open | That trapped empty lists after last Keep ([stash-ab-review-ooo](../archive/stash-ab-review-ooo.md)) |
| Composer parent / Review each session machine | Shipped; do not reopen |
| Abort merge, branches, github.com, Nautilus, History Restore | Unrelated |
| `MimeType=inode/directory`, hooks/smudge/clean, silent network | Unchanged invariants |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
One protected surface per product commit (src/git/* then src/app/window/*).
Writes: confirmed; dest inside the open worktree; never under .git from Files jail
  (git2 may update index / refs / stash as the Git verb).
Bytes as data; no hooks; no silent stash pop/drop.
Do not skip fill_stashes solely because stash_files_open.
cargo test --all-targets is required on product phases and is not Domain A/B.
Declared Domain B: cargo fmt --check + kit clippy. Domain A: cargo audit.
Python / Nautilus: skip.
```

---

## 2. QA contracts

`cargo test` is **not** Domain A/B. It **is** a product fixture check. Python: **skip**. Do not add `meson test` or `gtk::init` to Domain A/B.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `fill_stashes` with the same `(stash index, path)` listing as the current list does **not** call `clear_listbox` on `stashes` | **P1** | oracle (`include_str` / helper) |
| T2 | `fill_changes` when `last == status` and stash fingerprint unchanged returns without rebuilding stash rows | **P1** | oracle |
| T3 | 1s poll still calls `refresh_changes` (worktree Unstaged/Staged stay live). Oracle still contains `from_secs(1)` → `refresh_changes` | **P1** | oracle |
| T4 | `stash_review` Some still skips stash list rebuild (Keep removes rows) | **P1** | oracle (existing skip stays) |
| T5 | After a no-op refresh, `stash_current` and `selected` class remain on the same path | **P1** | unit path / oracle |
| T6 | `show_stash_file_sides` ignores a click whose row is no longer the current child of `stashes` (generation / parent check) | **P2** | oracle |
| T7 | Same-path re-click while preview already shows that stash file is a no-op (existing early return stays) | **P2** | oracle |
| T8 | In-flight preview load for path A does not apply sides for path B if B was selected later | **P2** | unit helper (token) |
| T9 | `confirm_stash_pop(path)` when `inspect_stash_path` is Diverge always calls `present_stash_file_conflict_dialog` for **that** path | **P3** | oracle |
| T10 | `confirm_stash_pop` body does not call `present_stash_batch_conflict_dialog` or `present_stash_conflict_dialog` | **P3** | oracle |
| T11 | Multi-file stash: Unstash on path A → dialog heading is A, not B, even if B also Diverges | **P3** | oracle + git inspect |
| T12 | Head / Identical / Apply: row Unstash does not present a conflict dialog | **P3** | oracle |
| T13 | Preview Keep stashed (`decide_stash_compare` without Review each) does not call `confirm_stash_pop` (no second dialog) | **P3** | oracle |
| T14 | `unstash_path` (name lock in P4) writes only that relative path; other stash blobs remain in `list_stashes` | **P4** | unit |
| T15 | Last remaining path: `unstash_path` writes then `stash_drop` that index | **P4** | unit |
| T16 | `unstash_path` does not call `Remote` / fetch / `commit`; dest not under `.git` | **P4** | review + unit |
| T17 | Domain A/B + `cargo test --all-targets` green on each product phase | P1–P4 | gates |
| T18 | CLI-GUIDE GitHub stash paragraph matches G3–G5 in the same change set as first user-visible change | P3, P4 | doc |
| T19 | SECURITY Writes names one-path unstash if that write ships | P4 | doc |

---

## 3. Diagnosis (locked)

Facts from the tree at program open. Do not “fix” a different cause without updating this table in the same phase.

### 3.1 ~1s lag and missed clicks

| Fact | Where | Implication |
|------|-------|-------------|
| Every 1s, `timeout_add_local(from_secs(1))` calls `refresh_changes` while a repo is open | `session_bind.rs` | UI thread re-enters Changes fill on a timer. This **is** the ~1s the user feels |
| `refresh_changes` → `fill_changes` → **`fill_stashes` first, always** | `files_changes.rs` | Stash list work runs even when Unstaged/Staged status is unchanged |
| `fill_stashes` skips rebuild **only** while `stash_review` is Some | `fill_stashes` | Browse (Stashed files open, no Keep session) **always** `clear_listbox` + new rows |
| `fill_changes` early-out `last == status` runs **after** `fill_stashes` | `fill_changes` | Identical worktree status still destroys stash widgets |
| New `ListBoxRow`s drop the old `GestureClick` target | `stash_file_row` | A click in flight hits a disposed row → occasional no response |
| `.git` FileMonitor debounces 300ms then `run_local_refresh` → `refresh_changes` | `repo_watch.rs` | Opening git2 for a preview can queue a second rebuild on top of the 1s poll |
| Browse rebuild already re-highlights `stash_current` | `fill_stashes` keep/highlight | Selection paint was fixed; **widget identity** was not. That is why lag remains after stash-ab-review |

`reload_history_scope` still `preview.show_none()` unless `stash_review_holds_preview`. Browse sets `stash_compare`, so an in-progress A/B should hold. List rebuild, not preview wipe, is the click bug.

### 3.2 Inconsistent Unstash popup

Two **Unstash** affordances exist:

| Control | Widget | Today |
|---------|--------|-------|
| Row Unstash | `change-stash-unstash` → `confirm_stash_pop` | Inspects the **whole** stash (`inspect_stash_pop`), then routes on **all** diverging paths |
| Preview Unstash | `keep_stashed` label `"Unstash"` → `decide_stash_compare` | If no Review each session: calls `confirm_stash_pop` **again** (second chrome) |

`confirm_stash_pop` routing:

```text
inspect_stash_pop(whole stash)
  diverges empty     → apply whole stash, no dialog
  clicked path is Diverge → present_stash_file_conflict_dialog (dates + sizes)
  else               → present_stash_conflict_dialog
                         n == 1 → file dialog for the *first* diverge (may be another path)
                         n  > 1 → present_stash_batch_conflict_dialog (no dates/sizes)
```

That is why the popup **looks different** for the same row button: one-file vs batch vs another file’s heading, depending on sibling paths in the stash commit.

CLI-GUIDE already promises: row Unstash on a diverging file always shows Stashed vs Latest date and size; several files is **Unstash all** only.

### 3.3 Whole-stash drop under one-file Unstash

`stash_pop_resolved` writes **every** path in that stash index (using the keep map) then `stash_drop`. Choosing Stashed/Latest on one file therefore applies `resolutions_from_keep_all` to **siblings** and deletes their stashed copies.

G5 is in this program because G3 without G5 would ship a consistent dialog that still destroys other files.

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Window shell is a protected surface | Surgical edits in `files_changes.rs` / `session_bind.rs` / `preview_host.rs` / `repo_watch.rs` |
| Stash leaf is a protected surface | One-path apply is `src/git/stash.rs` + tests, **then** window, separate commits |
| 1s poll is the worktree live-update | Keep the timer; make fill cheap. Do not replace it with only `.git` monitors |
| `stash_review` skip must remain | Identity skip is **in addition**, not a replacement |
| `leave_stash_files_view` on `files == 0` must remain | Empty listing still returns to Unstaged/Staged |
| Composer lives on the changes stack page | Do not move it; `sync_composer_visible` stays the owner |
| Continuity: one protected surface per commit | P4: git commit then window commit |

**Surfaces this program may touch**

| Surface | Paths (from authority map) |
|---------|----------------------------|
| Window | `src/app/window/files_changes.rs`, `session_bind.rs`; oracles in `src/tools/pane_tests.rs`; `preview_host.rs` only if Keep/Unstash wiring requires it |
| Local Git | `src/git/stash.rs`, `src/git/tests.rs`, `src/git/mod.rs` re-export if a new name is public |
| L4 | `CLI-GUIDE.md`, `CHANGELOG.md`; `SECURITY.md` on P4 write |
| Board / annex | `docs/WORKBOARD.md`, this pack, `docs/README.md`, `docs/plan/README.md`, `kit/RULES.md` map row |

**Do not touch:** `src/github/` protocol, Tools PTY, History Restore, Nautilus, composer parent, hunk nav.

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | This annex, workboard, plan indexes, RULES map row | Product `.rs` |
| **P1** | `files_changes.rs` (`fill_stashes` / `fill_changes` identity); `session_bind.rs` only if the poll must gate; pane_tests / files_changes tests | Dialog routing; `stash.rs` writes; removing the 1s poll |
| **P2** | `files_changes.rs` click generation / in-flight token; pane_tests | Git writes; Unstash dialog |
| **P3** | `files_changes.rs` `confirm_stash_pop` / `decide_stash_compare`; pane_tests; CLI-GUIDE if the dialog sentence changes | `stash_drop` of siblings; batch dialog for Unstash all |
| **P4** | `src/git/stash.rs` + tests; then window apply call; SECURITY Writes; CLI-GUIDE | Network; hooks; checkout filters |

---

## 5. Master order of operations

```text
P0  Open this annex
   → Board primary stash-ui-v1; OOO linked; no product code
        │
        ▼
P1  Stash list identity
   → T1–T5, T17; 1s refresh does not rebuild unchanged stash rows
        │
        ▼
P2  Click generation
   → T6–T8, T17; rapid clicks cannot target a disposed row or paint stale sides
        │
        ▼
P3  One-file Unstash dialog
   → T9–T13, T17–T18; row Unstash chrome is one dialog; preview Unstash is not a second dialog
        │
        ▼
P4  One-path unstash write
   → T14–T19; sibling stash blobs survive
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Annex | Law before code | Board + this pack; no `.rs` |
| **P1** | List identity | Lag is widget destroy, not preview I/O. Fix this before click tokens | T1–T5 green; 1s poll still present |
| **P2** | Click token | Residual races after identity skip (FileMonitor + in-flight git2) | T6–T8; same-path early return kept |
| **P3** | Dialog | Chrome only after the list is stable (dialog present on a live row) | T9–T13; Unstash all still batch |
| **P4** | Git write | Dialog without one-path apply still drops siblings | T14–T16; SECURITY Writes |

Defer per-phase implementation trackers until that phase is `active`. Ordered commits inside a phase: **git leaf + fixtures**, then **window + L4** (P4 only).

### Product verbs (lock)

| Verb | Git | Confirm | Result |
|------|-----|---------|--------|
| Click stash file | `inspect_stash_path` + load sides | No | Preview; A/B + Keep chrome if Diverge |
| Row Unstash (clean) | one-path apply (P4) | No extra dialog | That path restored; stash kept if siblings remain |
| Row Unstash (Diverge) | one-path apply (P4) | File conflict dialog (G3) | Keep Stashed or Latest for **that path only** |
| Preview Unstash / Keep | same one-path apply | No second dialog | Same as the matching KeepSide |
| Unstash all | existing `unstash_all` | Batch dialog if any Diverge | Unchanged |
| Delete this stash | `stash_drop` | Existing confirm | Unchanged |

### Active phase brief

Fill **only** the phase that is `active` on the board, plus the next `open` if needed to start it.

### P0 *(shipped `9dd8a4b`)*

| Field | Value |
|-------|--------|
| **Current state** | No open program. Stash list rebuilds every 1s; row Unstash dialog depends on sibling diverges. |
| **Issue** | Multi-phase work was not on the board. |
| **Fix** | Register `stash-ui-v1`; annex + OOO; indexes; RULES map row. |
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/stash-ui-v1/`, `docs/README.md`, `docs/plan/README.md`, `kit/RULES.md` map row |
| **Deny** | Product `.rs`, CHANGELOG (no user-visible behavior yet) |
| **Exit** | Board primary `stash-ui-v1`; Optional annex this folder; Next phase **P1** |

### P1 *(shipped `0d6b534`)*

Fingerprint skip in `fill_stashes` before `clear_listbox`. 1s poll kept. Review-each skip kept.

### P2 *(shipped `0cc8f3b`)*

Live-row check + `stash_preview_apply_allowed` token. Same-path re-click still a no-op.

### P3 *(shipped this change set)*

Row Unstash inspects that path only; Diverge → file conflict dialog. Preview Keep does not call `confirm_stash_pop`.

### P4

| Field | Value |
|-------|--------|
| **Current state** | Row Unstash dialog is consistent. Apply still uses `stash_pop_resolved` (writes every path in that stash index, then `stash_drop`). |
| **Issue** | Unstash of one listed file can drop sibling stash blobs. |
| **Fix** | New git leaf `unstash_path`: write only that relative path; drop the stash only when it was the last remaining path. Window then calls it from row Unstash / preview Keep. |
| **Allow** | `src/git/stash.rs` + `src/git/tests.rs` first; then `src/app/window/files_changes.rs`; SECURITY Writes; CLI-GUIDE; CHANGELOG; `src/git/README.md` / src-map if the name is public |
| **Deny** | Network; hooks; checkout filters; Unstash all redesign |
| **Exit** | T14–T16, T17, T19 green |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | Author checklist; relative links; last citations remain. No cargo. |
| **P1–P4** | `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `cargo audit`; `cargo test --all-targets`; phase T-ids green |
| Trust | [SECURITY.md](../../../SECURITY.md) Writes/network still match; no new sockets |
| Docs | [CLI-GUIDE.md](../../../CLI-GUIDE.md) GitHub stash paragraph; CHANGELOG; SECURITY on P4 |

Do not invent `meson test` as Domain A/B. `certify.py` is optional smoke, not a phase exit. Python/Nautilus: skip.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 / catalog |
|-------|----------------|
| **P0** | Workboard, annex, plan index, docs README, RULES annex row |
| **P1** | CHANGELOG if the flash was user-visible (yes: Fixed). CLI-GUIDE only if it claimed skip-rebuild |
| **P2** | CHANGELOG Fixed (missed clicks) if still a separate user-visible ship |
| **P3** | CLI-GUIDE one-file dialog; CHANGELOG |
| **P4** | SECURITY Writes (one-path unstash); CLI-GUIDE; CHANGELOG; `src/git/README.md` / src-map if the public name is new |

README use-case row already names Stash; do not add a second row.

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Identity skip traps empty list after last Keep | Still rebuild when fingerprint **changes** (including to empty) → `files == 0` → `leave_stash_files_view` |
| Skipping `fill_stashes` while Stashed files is open | **Denied.** That is the stash-ab-review failure |
| Removing the 1s poll “to go faster” | **Denied.** Unstaged/Staged would go stale |
| P3 ships without P4 | Dialog is consistent but siblings still drop. Do not call program complete; P4 is required |
| One-path apply implemented as checkout of the whole stash tree | P4 unit T14; write only that relative path; bytes as data |
| Two Unstash buttons diverge again | P3 T13: preview Keep does not call `confirm_stash_pop` |
| Two protected surfaces in one commit | Split git then window; parent tracker lists both SHAs |
| Scope creep (Unstash all redesign, hunks) | Non-goals |

Rollback: revert the phase commit(s). Do not leave a fingerprint skip that ignores empty listings.

---

## 9. Document history

| Version | Notes |
|---------|--------|
| 1.0.3 | P3 shipped: one-file Unstash dialog (2026-09-16) |
| 1.0.2 | P2 shipped: live-row click + preview token (2026-09-16) |
| 1.0.1 | P1 shipped: stash list identity skip (2026-09-16) |
| 1.0.0 | Open annex: 1s list rebuild + one-file Unstash dialog + one-path apply (2026-09-16) |
