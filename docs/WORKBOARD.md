---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.236.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/files.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
  - ../CLI-GUIDE.md
last_updated: "2026-09-18"
---

# Workboard

**Updated:** 2026-09-18  
**Primary program:** kit-hygiene-v1  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on user / decision |
| `done` | Shipped + verified + L4/CHANGELOG as required |
| `cancelled` | Explicitly dropped |
| `deferred` | Parked |

---

## Active program

**Goal:** Close the repo-kit / organization audit: unfork portable cert law, record 2.14.0 vs published source, bump the product version for post-0.2.0 ships, trim this log, promote stash Review-each to L4, add `data/README.md`.

**L4 to update:** `kit/RULES.md` · `kit/rules/security.md` · `kit/rules/verification-and-ops.md` · `certification/README.md` · `CHANGELOG.md` · `CLI-GUIDE.md` · `SECURITY.md` · `Cargo.toml` · `meson.build` · `packaging/debian/changelog` · `data/README.md` · this board

**Optional annex:** none (board-only)

**Gates:** docs author checklist; restore dirty `certification/last_certification.*` to HEAD (do not invent a pair). No Rust/Python product edits ⇒ skip Domain A/B unless a later phase touches `src/`.

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0 | Register this program; trim stale history-list “next” lines | `active` | — | Exit: board primary is kit-hygiene-v1 |
| P1 | Restore portable cert gitignore in `kit/rules/*`; keep tracking overlay in hub + `certification/README.md`; record 2.14.0 vs GitHub 2.13.0; drop duplicate RULES 2.7.112; note cargo-audit warnings; checkout dirty certs | `open` | — | Allow: kit/rules/security.md, kit/rules/verification-and-ops.md, kit/RULES.md, certification/README.md, certification/last_certification.* |
| P2 | Product **0.3.0**: move post-2026-09-11 CHANGELOG bullets; bump Cargo/meson/debian/AppStream/CLI-GUIDE/SECURITY | `open` | — | Allow: CHANGELOG.md, Cargo.toml, meson.build, packaging/debian/changelog, packaging/debian/README.md, data/io.github.gitmanager.GitManager.metainfo.xml.in, CLI-GUIDE.md, SECURITY.md |
| P3 | Promote stash Review-each from archive OOO into CLI-GUIDE; drop CHANGELOG annex-only cite; add `data/README.md`; shorten CLI-GUIDE/SECURITY YAML descriptions | `open` | — | Allow: CLI-GUIDE.md, CHANGELOG.md, data/README.md, SECURITY.md, docs/plan/archive/README.md |
| P4 | Close program: board SHA, recently completed | `open` | — | Parent owns complete |

### Progress log (newest first, max ~15 lines)

- 2026-09-18 Registered **kit-hygiene-v1**. P0 active. No annex.
- 2026-09-18 **history-list-v1 complete.** Annex [archive/history-list-v1](./plan/archive/history-list-v1/).
- 2026-09-16 **stash-ui-v1 complete.** Annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/).
- 2026-09-13 **local-v1 complete.** Annex [archive/local-v1](./plan/archive/local-v1/).
- 2026-09-13 Parked **branch-sessions** (not a program). Concept [branch-sessions.md](./concept/branch-sessions.md).

---

## Deferred

| ID | Note |
|----|------|
| history-listview | `GtkListView` History host — only if history-list-v1 G2+G5 still fail after P3. Do not start in this program |
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |
| publish-kit-2.14.0 | In-tree kit payload is 2.14.0 (`files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish 2.14.0 there as a **kit** release, not in this program |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| history-list-v1 | 2026-09-18 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/history-list-v1](./plan/archive/history-list-v1/) |
| stash-ui-v1 | 2026-09-16 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/stash-ui-v1](./plan/archive/stash-ui-v1/) |
| local-v1 | 2026-09-13 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/local-v1](./plan/archive/local-v1/) |
| runtime-v1 | 2026-09-12 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · annex [archive/runtime-v1](./plan/archive/runtime-v1/) |
| md-v3 | 2026-09-11 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) · `data/git-mgr.1` · annex [archive/md-v3](./plan/archive/md-v3/) |


---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | [docs/plan/archive/](./plan/archive/) |
| Placement / `src/` law | [files.md](../kit/rules/files.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
