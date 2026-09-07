---
title: "repo-v1 — order of operations"
description: Owns QA contracts and the order of operations for a Repository|Commits hybrid sidebar, worktree file tree, and jailed create/copy/delete/drop.
version: "1.0.1"
status: current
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
last_updated: "2026-09-06"
---

# repo-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — browse stays local; file-tree writes are explicit and jailed to the open worktree (never `.git`).

Predecessor: [work-v2](../work-v2/OOO.md) (GitHub / Changes / History switcher). The middle mode’s **label** becomes **Repository**. Inside it, **Commits** is today’s Changes (status, stage, composer). **Repository** is a worktree file manager.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [QA contracts](#2-qa-contracts)
3. [Master order of operations](#3-master-order-of-operations)
4. [Verification](#4-verification)
5. [Document history](#document-history)

---

## 1. Goals and non-goals

| ID | Goal |
|----|------|
| G1 | Relabel the middle sidebar switcher from **Changes** to **Repository**. `SidebarMode::Changes` stays the internal mode. |
| G2 | That pane has a tab header **Repository \| Commits**. Commits is unstaged/staged/composer as shipped. |
| G3 | A clean tree does not leave an empty Commits list. Live refresh that becomes clean selects **Repository**. Open: dirty/conflicted → Commits; clean → Repository. |
| G4 | Repository lists the worktree as a hierarchy (skip `.git`). Up/Down/Home/End/Page move rows; Right expands a folder; Left collapses or goes to the parent. |
| G5 | Create file, create folder, and delete are explicit (dialog). Copy/Paste and drag-drop copy into a jailed dest. Paths outside the worktree or under `.git` are refused. |

### Non-goals

| Item | Why |
|------|-----|
| Rename `SidebarMode::Changes` | Internal; tests and live-refresh keep the enum |
| Cut/move, rename, or undo | Copy-only this program |
| Recursive directory watches | 1s status refresh plus rebuild after writes |
| Opening `.git` or executing files | Trust |
| Hunk / partial stage | Still later |
| `MimeType=inode/directory` | Denied |

### Invariants

```text
Do not start a phase until it is `active` on the workboard.
Switcher buttons say Repository; win.show-changes and SidebarMode::Changes stay.
Clean Commits does not occupy the sidebar as an empty list.
File-tree dest is worktree-relative, never `.git`, never `..`.
Create, delete, paste, and drop do not run hooks or smudge/clean.
Listing the tree does not open sockets.
Conflicts wizard still replaces the pane (tabs hidden).
F9, Ctrl+Up/Down, composer, and History accordion stay.
```

---

## 2. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `open_repo_tab`: clean → Repository; dirty or conflicts → Commits | S1 | unit |
| T2 | `live_repo_tab`: dirty→clean → Repository; dirty + user on Repository stays; clean + user chose Commits stays | S1 | unit |
| T3 | Switcher accessible label is `Repository` (not `Changes`) | S1 | unit |
| T4 | Jail refuses `..`, absolute paths, and anything under `.git` | S1 | unit |
| T5 | `list_children` omits `.git`; directories sort before files | S1 | unit |
| T6 | `flatten_visible` shows only expanded folders; Right expands; Left collapses or parent | S1 | unit |
| T7 | `create_file` / `create_dir` refuse `.git`, `..`, empty names, and overwrite | S1 | unit |
| T8 | `delete_path` refuses `.git` and paths outside the worktree | S1 | unit |
| T9 | `copy_path` refuses dest inside src and dest under `.git` | S1 | unit |
| T10 | `paste_external` copies into a jailed dest; symlink that canonicalizes outside is refused | S1 | unit |
| T11 | Collision uses `name (1).ext` then `name (2).ext` | S1 | unit |
| T12 | `paste_dest`: folder → itself; file → parent; none → root | S1 | unit |
| T13 | Tree nav length is file count + 2 (GitHub, History) | S1 | unit |
| T14 | Copy/Paste/Delete keys parse only with the documented modifiers | S1 | unit |
| T15 | Listing and jail helpers do not take a network type | S1 | unit |
| T16 | SECURITY: writes are create/delete/copy/drop; `.git` is never a dest | S1 | unit |

---

## 3. Master order of operations

```text
work-v2  GitHub / Changes / History switcher   [archived]
        │
        ▼
S0 Register annex + QA T1–T16
        │
        ▼
S1 Hybrid shell + jailed file tree
   → T1–T16; SECURITY; L4
```

### S0 brief

S0 is **`done`** (`358705a`). Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | Middle mode is labeled Changes. A clean tree still shows that pane as empty lists. |
| **Issue** | After the last commit the sidebar is wasted space. Changes is status-only. |
| **Fix** | Register the hybrid Repository \| Commits map and QA T1–T16. No product Rust. |
| **Allow** | `docs/plan/repo-v1/`; `docs/WORKBOARD.md`; `docs/README.md`; `docs/plan/README.md`; PLAN-CONCEPT live-execution line |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior claims; renaming `SidebarMode` |
| **Exit** | Board Optional annex points here; T1–T16 listed; author checklist |

### S1 brief

S1 is **`done`** this change set. Tracker: **[s1.md](./s1.md)**.

| Field | Value |
|-------|--------|
| **Current state** | Annex registered; chrome still says Changes. |
| **Issue** | Empty Commits; no file manager. |
| **Fix** | Relabel; tabs; tree + keys; create/delete; copy/paste; drop; jail. |
| **Allow** | `workdir.rs`; `window.rs`; `chrome.rs`; `main.rs`; tests T1–T16; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY · `kit/RULES.md` map; annex; workboard |
| **Deny** | Cut/move; hook execution; dest outside worktree; silent writes; `MimeType=inode/directory` |
| **Exit** | T1–T16; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 4. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` |

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **S0** | Workboard + annex indexes; PLAN-CONCEPT live-execution line only |
| **S1** | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY · `kit/RULES.md` (map row for `workdir.rs`) |

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Large worktrees stall the 1s refresh | Rebuild only when flattened rows change; do not recurse unexpanded dirs |
| Drop from Files writes outside the tree | Jail + unique name; toast on refuse |
| User loses Commits after a commit | Intended: clean → Repository; tab still reachable |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | S1: hybrid shell + jailed file tree + T1–T16 (2026-09-06) |
| 1.0.0 | S0: Repository \| Commits map + QA T1–T16 (2026-09-06) |
