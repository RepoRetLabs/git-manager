---
title: "H1b — Panel list order Progress Tracker"
description: Drop the recents section; sort projects last-opened then mtime; Choose Folder at the bottom.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./OOO.md
  - ./README.md
  - ./h1.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-04"
---

# H1b — Panel list order Progress Tracker

Executable contract for **H1b**. Live status is [docs/WORKBOARD.md](../../../WORKBOARD.md).

**Board row:** H1b · `done` · `3d35496`  
**Program OOO:** [OOO.md](./OOO.md)  
**Depends on:** H1 path button + panel  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — paths only; mtime is local `stat`; no fetch

## 1. Goal

The header panel is **one** projects list. Last-opened worktrees (GSettings recents order) come first; the rest sort by local `.git` / directory mtime, newest first. Choose / Change Folder sits under the list. No Restore Session.

### Suggested commit stack

| Commit | Scope |
|--------|--------|
| 1 | Sort helper + panel UI + tests |
| 2 | CHANGELOG · README · PLAN-CONCEPT · man · gschema; board SHA |

Do not start H2 in these commits.

---

## 2. Progress Tracker

| # | ID | Task | Status | Commit |
|---|----|------|--------|--------|
| 1 | H1b-0 | Mark workboard H1b `active`. | done | `3d35496` |
| 2 | H1b-1 | Remove the panel **Recent repositories** section. Keep recents store + primary-menu Recent. | done | `3d35496` |
| 3 | H1b-2 | Order library rows: recents index first, then mtime descending. Truncate **after** that sort. | done | `3d35496` |
| 4 | H1b-3 | Nested folder expanders use the same child order; groups sort with worktrees (best child rank / mtime). | done | `3d35496` |
| 5 | H1b-4 | Choose / Change Folder under the list (and empty label). | done | `3d35496` |
| 6 | H1b-5 | Fixtures for opened-then-mtime order. mtime is `stat`, not `git2` walk. | done | `3d35496` |
| 7 | H1b-6 | L4 copy; Domain B/A; `cargo test --all-targets`. | done | `3d35496` |
| 8 | H1b-7 | Board H1b `done` + SHA. Do not start H2. | done | `160b779` |

### Do not

Restore Session. Hide menu Recent. Fetch. “Sandbox.” H2 chrome. Nautilus.

---

## 3. Sort contract

| Rank | Rule |
|------|------|
| 1 | Path appears in `recent-repositories` (canonical match): recents index, most recent first |
| 2 | Else `stat` mtime of `path/.git`, else `path`; **newer first** |
| 3 | Path `cmp` for stability |

Opened paths **outside** the grant do not appear in the panel.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | H1b shipped `3d35496` (2026-09-02) |
| 1.0.0 | H1b opened (2026-09-02) |
