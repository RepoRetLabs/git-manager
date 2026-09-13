---
title: "Git Manager — branch sessions (deferred)"
description: >-
  Parked design: a branch session is one Git worktree (HEAD, Files, Tools, Grok cwd),
  not the History ref dropdown. Open before revisiting multi-branch edit; not shipped
  and not CLI-GUIDE or SECURITY.
version: "1.0.0"
status: draft
audience:
  - developers
  - ai-agents
doc_type: concept
related:
  - ./PLAN-CONCEPT.md
  - ./README.md
  - ../WORKBOARD.md
  - ../../CLI-GUIDE.md
  - ../../SECURITY.md
  - ../../kit/RULES.md
last_updated: "2026-09-13"
keywords:
  - branch persona
  - linked worktree
  - grok continuity
---

# Git Manager — branch sessions (deferred)

Parked: treat “work on this branch” as a Git worktree session (disk + `HEAD` + Tools cwd), not as the HeaderBar History walk.

**Document version:** 1.0.0  
**Status:** deferred (no program; do not implement until registered on [WORKBOARD.md](../WORKBOARD.md))  
**Related:** [PLAN-CONCEPT.md](./PLAN-CONCEPT.md) · [WORKBOARD.md](../WORKBOARD.md) · [CLI-GUIDE.md](../../CLI-GUIDE.md) · [SECURITY.md](../../SECURITY.md) · [kit/RULES.md](../../kit/RULES.md)

Shipped stack stays in [PLAN-CONCEPT.md](./PLAN-CONCEPT.md). Trust and verbs stay on L4. This file is working memory so a later session can reopen the idea without re-deriving it from chat.

---

## Shared principles

| Principle | Description |
|-----------|-------------|
| Objects vs checkout | A branch is `refs/heads/<name>` → a commit. Files, Save, the index, and `$SHELL` are the **worktree** whose `HEAD` points at that ref. |
| One persona, one cwd | Editor, GitHub stage/commit, Tools PTY, and an in-PTY Grok Build CLI session must share that worktree. A label on the History dropdown is not a session. |
| Continuity | Switching the UI away from a session **parks** it (PTYs live). Never `git switch` / reset the folder a Grok turn is using. |
| Git’s parallel checkout | Two branches in use at once means `git worktree add` (shared object store, two `HEAD`s). Git already refuses the same branch in two worktrees. |
| Inspect ≠ work | History (and a possible read-only tree-at-tip) may walk any ref. Work (edit, terminal, agent) only on a checkout. |

Uncommitted files belong to the **worktree**, not to the selected History branch.

---

## Current shape

**Goal:** Record what already ships so a revisit does not rebuild it.

| Surface | Behavior |
|---------|----------|
| HeaderBar branch dropdown | Walks a local ref (or View all). Does **not** checkout or fetch ([CLI-GUIDE.md](../../CLI-GUIDE.md)). |
| History | Commits and first-parent file diffs for that ref. Before/After reads blobs. Read-only. |
| Files | On-disk tree of the **opened** worktree (`src/worktree/workdir.rs`). Save is a jailed overwrite. Independent of the dropdown. |
| GitHub tab | Status, stage, confirmed commit on **this** `HEAD` / index. Dirty trees snap the dropdown to the checkout. |
| Tools | `$SHELL` cwd = opened worktree. Tabs are keyed to that path; switching repos parks PTYs. Ctrl+= cycles those sessions. |
| Grok in Tools | Busy probe is UI-only: `systemd-inhibit --who=grok --why=agent turn in progress` ([SECURITY.md](../../SECURITY.md)). Close-tab confirms if a command is running. |
| Restore | Non-HEAD Restore moves the ref only; hard reset only when that branch is `HEAD`. |
| Linked worktrees | `gitdir:` resolve and Ctrl+O first-level folders exist. Rows are not grouped as checkouts of one repo. |

`blob_text_at` can read a path from any commit tree. Nothing lists that tree into Files or binds Save to a non-HEAD ref.

---

## Intended shape (not shipped)

**Goal:** If a branch is the **session** branch, Files, Tools, and Grok operate only in that branch’s checkout until the user leaves it.

| Verb | Meaning |
|------|---------|
| Inspect `topic` | Keep today’s dropdown: walk the ref. Optional later: read-only `ls-tree` / `show topic:path`. |
| Work on `topic` | Enter the worktree whose `HEAD` is `topic` (create it once if missing). |
| Leave `topic` | Park Files place + Tools PTYs; do not kill Grok; do not rewrite that tree. |

Selecting **View all**, detached `HEAD`, or an unborn repo is History-only — not a session persona.

### How (when a program is registered)

1. **Map** local branch → worktree via `git worktree list` (libgit2). At most one checkout per branch.
2. **Select a branch that already has a checkout** — same as today’s session switch: snapshot Files, park Tools, open that path. No `git switch`.
3. **Select a branch with no checkout** — confirmed **Add worktree** into the projects grant (sibling directory, not Files-tab writes under `.git`). Open the new path; first Tools tab cwd is that tree.
4. **Busy Grok / foreground command** — refuse checkout/reset of **that** path. Creating or switching to **another** worktree is allowed (leave the turn running).
5. **Ctrl+O / Ctrl+=** — treat linked worktrees as sessions of one repository (show which `HEAD` each row is), not as unrelated projects.

Trust overlay (cite, do not fork): confirmed write; dest inside the projects grant; bytes as data; no hooks/smudge; no silent checkout; PTY still user-started ([SECURITY.md](../../SECURITY.md)).

### Rejected (still rejected on revisit)

| Approach | Why |
|----------|-----|
| Files follows the History dropdown while Tools stays on the old cwd | Editor and Grok disagree; not a persona |
| `git switch` in the open folder during a Grok turn | Agent files, `git status`, and next commit change mid-session |
| Save as `commit-tree` onto a non-HEAD ref with no worktree | Plumbing, not porcelain; Files/GitHub/Tools are worktree+index |
| Overlay / sparse fake tree in the same directory | Two trees, one index, one PTY |

---

## Revisit

Do not start code from this file. Register a program on [WORKBOARD.md](../WORKBOARD.md) first. On ship, promote unique verbs to [CLI-GUIDE.md](../../CLI-GUIDE.md) and unique trust to [SECURITY.md](../../SECURITY.md) in the **same change set** ([contracts](../../kit/rules/contracts.md)).

| Check | Pass when |
|-------|-----------|
| Persona | One worktree path owns Files + GitHub + Tools + Grok cwd |
| Continuity | Park, don’t kill; no `HEAD` move under a busy PTY |
| History | Dropdown still walks refs unless the program **explicitly** redefines it |
| Create | Worktree add is confirmed; sibling under the projects grant |
| L4 | No dual home in this file after ship |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Parked after design talk (2026-09-13). Not a program. |
