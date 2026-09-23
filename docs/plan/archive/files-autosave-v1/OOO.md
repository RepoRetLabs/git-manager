---
title: "files-autosave-v1 — order of operations"
description: Owns goals, locked auto-save and undo models, QA contracts, and the phased order for Files auto-save, Discard removal, per-file undo until commit, and uncommitted-file color.
version: "1.0.1"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-22"
---

# files-autosave-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests a phase ships are contracts in that same change set. `cargo test --all-targets` is required on product edits and is not Domain A/B.

Editor text stays in GtkSourceView. Preview stays GTK widgets. Writes stay inside the worktree jail. No hooks. No network.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked models](#3-locked-models)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [S1 brief](#7-s1-brief)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal | User item |
|----|------|-----------|
| G1 | The open Files buffer writes itself to the jailed worktree file while the user types, without a save confirm and without a disk write on every keystroke. | Auto-save, efficient |
| G2 | The Files header **Discard** button is removed. Undo is how a user walks edits back. | Remove Discard |
| G3 | Undo and redo are per file. Switching to another file and coming back still undoes, including after auto-save, until that path is part of a successful commit. | Undo continuity until commit |
| G4 | A Files-tree file that is not in `HEAD` (unstaged, staged, or untracked) uses the theme warning color on its name. | Uncommitted color |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Undo across quitting the app | The stack is the in-memory `GtkSourceBuffer`. Reconstructing keystrokes from disk is a later program. |
| Undo back to `HEAD` for edits made before this session opened the file | There is no keystroke log for those bytes. The floor is the text at first open this session. |
| `git add` on auto-save | Save today is `write_file` (worktree only). Commit stays an explicit index commit. |
| GitHub-tab Discard unstaged, Discard hunk, Discard all, Stash, Restore, soft undo | Different writes. They stay confirmed. |
| Green (`@success_color`) or accent blue for uncommitted names | Green reads as success. Accent blue is already the unpublished-commit mark. |
| Folder tint, per-keystroke `git status`, WebKit | Cost and trust. |
| Serializing undo into `.git-mgr` | Session lifetime is the promise. |

### Invariants (hard)

```text
Do not start a product phase until it is active on the workboard.
Auto-save calls workdir::write_file only. No git2, no hooks, no index write.
Auto-save never runs inside the buffer changed handler. It runs after a quiet period, or on an explicit flush.
Switching files must not drop that file's undo stack.
A successful commit_index clears undo only for paths that commit included.
Close Repository clears every retained buffer.
Header Discard and the editor "Save changes?" dialog leave with auto-save, not before.
If the file on disk changed since our last write, skip the write and toast. Do not clobber it.
Named GTK colors only. No hex, no max-width, no :has() in theme CSS.
Tests never open live github.com.
Do not stage certification/last_certification.* or .git-mgr/ in a plan commit.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| **Save** | `save_editor_file` calls `workdir::write_file` after Ctrl+S or the header button. `write_file` overwrites a jailed file and does not touch git. Dirty means buffer text ≠ last loaded/saved text. | Writes wait for a gesture. Every keystroke must not become a write. |
| **Discard** | Header button and `discard_edits` copy `original` back into the buffer. Leave dialog is Save / Discard / Cancel while `leave_editor` says Stay. | After auto-save, "discard unsaved buffer" has no job. Undo replaces it. |
| **Undo** | `EditorPane::new` builds one `sourceview5::Buffer` with `enable_undo(true)`. `show_file` wraps `set_text` in `begin_irreversible_action`, which clears that stack. One buffer is shared by every file. No Ctrl+Z accel. `editor_undo_enabled()` is `true` and tested. | Leaving a file destroys undo. Auto-save would make that loss permanent on disk unless the stack survives the switch. |
| **Commit** | `git::commit_index` commits the index. It does not commit unstaged auto-saved bytes. | "Until commit" means a successful commit that contains that path, not opening the composer and not auto-save. |
| **Color** | Files rows use `selected` / `nav-cursor` / drop classes. No status tint. GitHub already lists unstaged and staged paths. | Tree names need one warning tint for "not in HEAD", fed by a status set that already exists, not a new status walk per key. |
| **Trust** | [SECURITY.md](../../../../SECURITY.md) lists editor Save among **confirmed** writes. | G1 makes the editor write continuous. SECURITY must change in the same change set as G1, not in this plan commit. |

---

## 3. Locked models

### 3.1 Auto-save (G1, phase S3)

```text
quiet period = 600ms after the last buffer change
on change:    record last_edit; arm one idle; do not write
on idle:      if no newer edit and text ≠ last successful write → write_file
on leave, Ctrl+S, commit confirm, close repo:
              flush immediately (same write path)
on write ok:  remember bytes + mtime we just wrote; clear editor dirty
on mtime ≠ our stamp before write:
              do not write; toast that the file changed on disk
```

Markdown preview stays on its 16ms debounce. That tick must not write the file.

Ctrl+S remains a flush, not a confirm dialog.

### 3.2 Undo continuity (G2, G3, phase S2 then S3)

```text
session map: rel path → GtkSourceBuffer (undo on)
open file:   show the stored buffer, or create one from the worktree text
switch away: keep the buffer in the map; do not set_text on it
undo/redo:   the visible buffer's undo() / redo(); header buttons when can-undo / can-redo
auto-save:   writes bytes; does not begin_irreversible_action
commit ok:   drop buffers for paths in that commit; reload them fresh if still open
close repo:  clear the map
delete path: drop that buffer
```

The undo floor is the text at first open this session. Edits from before the session are already on disk and are not undo steps.

Header Undo / Redo are standard 34px circular buttons on the left of the path (the slot Discard leaves). They show when that action can run, including when the file matches disk. Versions stays on the right of the path.

Suggested accels, if still free at S2: Ctrl+Z undo, Ctrl+Shift+Z and Ctrl+Y redo.

### 3.3 Uncommitted color (G4, phase S4)

Use `@warning_color` (amber / orange), not green and not accent blue.

A file row gets CSS class `files-uncommitted` when that path is unstaged, staged, or untracked versus `HEAD`. The class colors the name. Selection and drop classes stay as they are.

The set is refreshed when an auto-save completes, a commit completes, or the GitHub status refresh that already loads status completes. The buffer `changed` handler must not call `worktree_status`.

Folders are not tinted in this program.

### 3.4 What "until commit" means

| Event | Undo stack | Tree color |
|-------|------------|------------|
| Keystroke | Grows | Unchanged until a status refresh |
| Auto-save | Kept | Path becomes unstaged if it differs from HEAD |
| Switch file and return | Kept | Unchanged |
| Stage the path | Kept | Still colored (not committed) |
| `commit_index` succeeds and the path is in that commit | Cleared | Clears when the path matches HEAD |
| Commit of other paths | Kept | This path stays colored if it still differs |
| Close Repository | Cleared | — |

---

## 4. Constraint map

| Fact | Implication |
|------|-------------|
| One `EditorPane` buffer today | S2 must swap buffers. `begin_irreversible_action` + `set_text` on the live buffer is what erases undo. |
| `write_file` is not git | Auto-save does not stage. Users still stage on the GitHub tab, then confirm commit. |
| `leave_editor(dirty, confirmed)` blocks navigation | S3 flushes first. A failed write still blocks leave. A successful flush does not show Save / Discard / Cancel. |
| No editor `FileMonitor` today | The mtime stamp in §3.1 is the clobber guard. |
| Theme CSS rejects `max-width` and `:has()` | Color is a class on the row label using `@warning_color`. |
| Header chrome is 34px circles, 16px icons | Undo / Redo match Index. No hover fan. |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Editor policy | `src/worktree/policy.rs`, `src/worktree/editor_tests.rs` |
| Editor widget | `src/worktree/editor.rs` |
| Leave / save | `src/app/window/files_tree.rs`, `src/app/window/session_bind.rs` |
| Accels | `src/main.rs`, shortcuts overlay |
| Tree paint | Files tree row paint, `data/theme-selector.css` |
| Status | Existing worktree status used by the GitHub tab; read it, do not fork a second walker |
| L4 | `CLI-GUIDE.md`, `CHANGELOG.md`, `SECURITY.md` on the phase that changes the promise |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex, `docs/WORKBOARD.md`, `docs/plan/README.md`, `docs/README.md` | `src/`, `SECURITY.md`, `CLI-GUIDE.md`, `CHANGELOG.md` |
| **S1** | `policy.rs`, `editor_tests.rs`, `src/worktree/README.md` | GTK widgets, disk writes, CSS, L4 behavior text |
| **S2** | Editor buffer map, Undo/Redo chrome, accels, CLI-GUIDE, CHANGELOG, tests | `write_file` policy, SECURITY writes row, tree color, removing Discard |
| **S3** | Debounced `write_file`, flush points, remove header Discard and the editor leave dialog, SECURITY, CLI-GUIDE, CHANGELOG, tests | `git add`, hooks, `commit_index` rules, GitHub Discard |
| **S4** | Tree name class, theme CSS, status-set refresh, CLI-GUIDE, CHANGELOG, tests | Auto-save timing, undo map, folder tint |

---

## 5. QA contracts

Each product phase updates tests in the same change set. Oracles stay `include_str` / pure helpers. Do not add `meson test` or treat `cargo test` as Domain A/B.

| Phase | Contract the tests must lock |
|-------|------------------------------|
| S1 | Quiet-period helper does not write at 0ms or at 599ms; it is due at 600ms. A newer edit postpones it. Identical bytes are not a write. Undo is retained across save and file switch. Undo is dropped only when that path was committed. Color token is the warning class, not success and not accent. |
| S2 | `show_file` of a second path does not call `begin_irreversible_action` on the first buffer. Returning restores that buffer. `editor_undo_enabled` stays true. Preview buffers stay `enable_undo(false)`. |
| S3 | The buffer `changed` handler does not call `write_file`. Header Discard and `discard_edits` are gone. GitHub discard strings stay. Leave does not present "Save changes?" after a successful flush. Mtime mismatch skips the write. |
| S4 | Unstaged, staged, and untracked paths take `files-uncommitted`. A clean HEAD path does not. CSS uses `@warning_color` and no hex. `changed` does not call `worktree_status`. |

**Gates on S1–S4:** `cargo fmt --check`; kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo audit --no-fetch`; `cargo test --all-targets`. Certify pre/post when a phase compiles the binary. Python pylint/bandit only if `src/nautilus/` changes (it must not).

---

## 6. Master order of operations

Dependency, not the order the request was listed. Undo has to survive a file switch before auto-save, or the write would freeze edits that can no longer be undone. Discard leaves with auto-save because that is when "unsaved buffer" stops existing.

```text
S0  Register this annex and the locked models
      → board links docs/plan/files-autosave-v1/; no product code
        │
        ▼
S1  GTK-free helpers (quiet period, undo lifetime, color token)
      → unit tests in §5 pass; no widgets, no disk
        │
        ▼
S2  Per-file buffer map, Undo/Redo buttons, accels
      → switch away and back still undoes; commit of that path clears it
        │
        ▼
S3  Debounced auto-save, flush on leave / Ctrl+S / commit
      remove header Discard and the editor Save/Discard/Cancel dialog
      → changed handler does not write; SECURITY writes row updated here
        │
        ▼
S4  Files-tree warning color for paths not in HEAD
      → name color only; status refresh is not on the keystroke path
```

S2 exit: open `a`, type, open `b`, return to `a`, undo restores the pre-edit text of `a`. Auto-save is not on yet, so this is still an unsaved buffer. A successful `commit_index` that contains `a` clears `a`'s stack and leaves `b`'s stack if `b` was not in the commit.

S3 exit: after the quiet period the worktree file matches the buffer, the header has Undo/Redo and no Discard, and switching files flushes first. Undo still works after that flush. A disk mtime we did not write blocks the write.

S4 exit: a path that differs from HEAD shows `@warning_color` on the name. A path that matches HEAD does not. Typing alone does not run status.

---

## 7. S1 brief

**Current:** Save, discard, undo, and row color are widget behavior with no pure helper for a quiet period, for "keep this undo stack", or for the row class.

**Issue:** Later phases need one place to test those rules without GTK.

**Fix:** Add helpers in `src/worktree/policy.rs` and tests in `editor_tests.rs`. Suggested names: `autosave_due`, `autosave_skips_identical`, `undo_retained`, `files_uncommitted_class`. Constants: quiet period 600ms, class `files-uncommitted`. `undo_retained(path_in_commit)` is false only when that path was in the successful commit.

**Allow:** `src/worktree/policy.rs`, `src/worktree/editor_tests.rs`, `src/worktree/README.md`.

**Deny:** `editor.rs` widget changes, CSS, SECURITY, CLI-GUIDE behavior paragraphs, any `write_file` call.

**Exit:** The S1 row in §5 is green. `cargo test --all-targets` passes. No user-visible change.

---

## 8. Verification

| Change | Minimum |
|--------|---------|
| S0 (this annex) | Author checklist. Relative links resolve. No product gate. |
| S1–S4 | [QA contracts](#5-qa-contracts) plus the declared Rust gates in §5 |
| S3 trust | SECURITY **Writes** no longer calls editor Save a per-save confirm. Commit, GitHub discard, and Restore stay confirmed. |
| GUI | These phases change GTK chrome. Run the header and tree oracles. Opening the window is extra confirmation, not a substitute for those tests. |

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 |
|-------|----|
| S0 | None. This annex is not a product promise. |
| S1 | `src/worktree/README.md` catalog line only. |
| S2 | CLI-GUIDE Files tab and shortcuts (Undo / Redo). CHANGELOG Unreleased. |
| S3 | CLI-GUIDE (auto-save, no header Discard, no leave dialog). CHANGELOG. SECURITY Writes and the summary line that lists editor Save as confirmed. |
| S4 | CLI-GUIDE Files tree (warning color = not in HEAD). CHANGELOG. |

Do not put the behavior contract only in this annex.

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Auto-save overwrites an external edit | Mtime stamp. Skip and toast. |
| Undo memory for many large files | Retain until commit or close repo. Do not LRU-drop a stack; that breaks G3. Text files already have the editor's load cap. |
| User expects auto-save to commit or stage | Copy must say the file is saved locally and still needs Stage and Commit. The warning color is that state. |
| Leave dialog removal strands a failed write | Failed `write_file` still blocks leave and toasts, same as Save does now. |
| Rollback | S2 can ship without S3. Reverting S3 restores the Discard button, the leave dialog, and the confirmed-save sentence. |

---

## Document history

| Version | Change |
|---------|--------|
| 1.0.0 | Initial order: S1 helpers, S2 undo continuity, S3 auto-save and Discard removal, S4 warning color (2026-09-22) |
