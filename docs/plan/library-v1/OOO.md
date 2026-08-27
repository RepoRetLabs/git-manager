---
title: "library-v1 — order of operations"
description: User-chosen projects folder, in-app worktree library, and local needs-work hints — after modes-v2.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./p0.md
  - ../../WORKBOARD.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-08-27"
---

# library-v1 — order of operations

Live program. Execution stays on [docs/WORKBOARD.md](../../WORKBOARD.md). This annex is **not** a second board and **not** a license to start P0 code in this change set.

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) (primary; no phase `active` until the user starts execution)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Shipped discovery:** [F1](../archive/modes-v2/f1.md) — gitdir resolve, Open, optional Nautilus. Do not redo.

## Contents

1. [Evaluation](#1-evaluation)
2. [Goals and non-goals](#2-goals-and-non-goals)
3. [Constraint map](#3-constraint-map)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Docs and CHANGELOG on ship](#6-docs-and-changelog-on-ship)
7. [Risks and rollback](#7-risks-and-rollback)
8. [Document history](#document-history)

---

## 1. Evaluation

The user wants a **user-first** library of Git worktrees under a folder they chose, with honest copy, security-first code, and **no** claim that the app is sandboxed or “truly secure.” OS-level `.git` hyperlinks and MIME mapping were rejected as contract and exploit surface.

### What the product is

| Name | Role | Verdict |
|------|------|---------|
| **Projects folder** | One absolute directory the user grants (GSettings path only) | **Keep.** Default browse root for the in-app library. Empty = library empty until they pick. |
| **Worktree row** | A **directory** that contains `.git` (dir or gitdir file) | **Keep.** The selectable object is the project folder (name + real path + Git badge). |
| **`.git` as the row** | Hidden plumbing / gitdir pointer | **Must not** as the listed document. Listing uses `stat(path/.git)` only. |
| **Needs-work hint** | Local dirty / conflict / detached / unborn | **P3.** Reuse [load_status](../../../crates/app/src/git.rs) on **visible** rows. No fetch. |
| **Sandbox** | Kernel/Flatpak confinement | **Must not claim.** Path prefix after canonicalize is a **guardrail**. |

### Discovery that already exists (do not rebuild)

| Surface | Shipped | Library relationship |
|---------|---------|----------------------|
| Open folder dialog | `select_folder` then `resolve_git_worktree` | Extra **grant**. May set `initial_folder` to the projects folder when set. |
| Recents (cap 10 / home 5) | GSettings paths only | Last opened. Not Restore Session. May include paths **outside** the projects folder. |
| CLI / HANDLES_OPEN / Nautilus | F1 | Extra grants. Do not disable. |
| `resolve_git_worktree` | F1 | Open from the library still goes through it. Never execute gitdir. |

### Rejected approaches (this program)

| Approach | Why |
|----------|-----|
| `MimeType=inode/directory` or `.git` MIME / `mimeapps.list` | Hijacks Files; maps untrusted gitdir files as documents — [modes-v2 OOO](../archive/modes-v2/OOO.md) |
| Fake `git` file in `GtkFileDialog` | Portal/Files owns the listing; cannot inject or hide by child `.git` |
| Index every `.git` on the machine | Walks outside the grant; gitdir parse on untrusted media |
| Recursive inotify on the whole projects tree | Noise, network mounts, not a declared need |
| Silent fetch to show ahead/behind | Violates [SECURITY.md](../../../SECURITY.md) Network |
| Auto-open last repo | Restore Session — denied |

---

## 2. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | User picks **one** projects folder. Store the canonical absolute path only. UI states the grant in plain language (not “sandbox”). |
| G2 | In-app library lists **worktrees under that folder** (stat `.git` only). Rows show basename + real path. Click opens History via existing `load_history` / resolve. |
| G3 | Listing and library-open **refuse** canonical paths outside the grant (symlink / `gitdir:` / `..` escape). Open / CLI / Nautilus remain extra grants. |
| G4 | **Needs-work** on visible rows: local status only (dirty, staged, untracked, conflict, detached, unborn). No sockets. |
| G5 | Fixtures and tests a phase ships are **contracts** (qa-rules): same change set as the API/UI. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Call it a sandbox / Flatpak / Landlock / AppArmor | Honesty; those are later packaging if ever |
| MIME, `mimeapps.list`, fake portal files | Denied in F1; exploit class |
| List or default-open the hidden `.git` object | Plumbing, not the document |
| Restore Session | Home recents + library; user picks |
| Fetch / pull / ahead-behind vs the network | M3 stays explicit HeaderBar Fetch |
| Multiple projects roots | One folder in this program |
| Deep recursive walk of `~/` or `/` | Grant is the chosen folder; default **depth 1**, expand on demand |
| Store status, diffs, or credentials in GSettings | Paths only |
| `org.gnome.*`, Flathub, official-NEW | Deferred / identity |

### Invariants (hard)

```text
Do not start P0–P3 until that phase is `active` on the workboard.
Do not write “sandbox” in UI, SECURITY, CHANGELOG, or metainfo.
Library listing: stat .git only; do not read gitdir until Open.
Library paths: canonicalize; must stay under the grant prefix.
Repo contents remain data; no hooks, smudge/clean, or exec.
Network: no sockets from library walk, status, or FileMonitor.
Tests/fixtures ship in the same change set as the behavior they pin.
```

---

## 3. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| History / Changes / Conflicts already open one `opened_repo` | Library **selects** a path; it does not fork a second Git stack |
| [SECURITY.md](../../../SECURITY.md) browse is local; Fetch/Push explicit | Library refresh must not fetch |
| `resolve_git_worktree` already exists | P1 jail **wraps** it for library-origin opens; do not rewrite F1 |
| Recents cap 10 / home 5 | Do not replace recents with the library; they coexist |
| `GtkFileDialog` is portal-backed | Cannot filter “folders that contain `.git`”; library UI is **ours** |
| GSettings recents are `as` paths | New key `projects-folder` type `s`, default empty |
| Python is Nautilus-only | Do not add Python for the library; Rust + existing GTK |
| Current user, no setuid | Guardrail is prefix check, not a LSM |

**Surfaces this program may touch** (when a phase is `active`):

| Surface | Paths |
|---------|--------|
| Product crate | `crates/app/src/` — git list/jail; window library; preferences; settings |
| GSettings | `data/io.github.gitmanager.GitManager.gschema.xml` |
| Trust | [SECURITY.md](../../../SECURITY.md) |
| Landing / history | `README.md` · `CHANGELOG.md` · PLAN-CONCEPT · `data/git-mgr.1` when the library is user-visible |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | gschema + Preferences pick folder; SECURITY honesty | Explorer grid; walk; status; sandbox wording |
| **P1** | `list_worktrees_under` + `path_is_under_grant`; fixtures | UI grid; fetch; following gitdir for listing |
| **P2** | Library list UI; click → open; depth-1 + expand | Needs-work badges; recursive inotify on the grant |
| **P3** | Visible-row `load_status` hints + capped `.git` watches | Fetch; ahead/behind vs remotes; persist hints |

---

## 4. Master order of operations

```text
modes-v2 F1                 [complete `166751b`]
        │
        ▼
P0 Projects-folder grant    [open — not active]
   → GSettings path; Preferences; SECURITY copy
        │
        ▼
P1 Discover + path jail     [open]
   → list_worktrees_under; prefix check; fixtures
        │
        ▼
P2 Explorer UI              [open]
   → worktree rows; open History; empty / no-grant states
        │
        ▼
P3 Local needs-work         [open]
   → visible-row status; no sockets; capped watches
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Grant | Copy and schema before a walk that could look like a scan | User can set/clear one folder; SECURITY says guardrail not sandbox |
| **P1** | APIs | Jail + list are testable without GTK | Fixtures: worktree listed; `.git` not a row; symlink/`..`/gitdir escape refused |
| **P2** | UI | Needs P1 list; opens via shipped History | Click a row opens that worktree; empty states honest |
| **P3** | Hints | Needs visible rows; must not teach silent network | Dirty/conflict badges match `load_status`; no fetch in tests |

Board policy: **do not implement P0–P3** until that phase is `active`. Phase Do lists are contracts, not a start signal.

### Active phase brief

**P2 shipped (`2a194d8`).** Next is **P3** (`open`). Complete tracker: **[p3.md](./p3.md)**. Do not start P3 badges in this change set.

### P0 — Projects-folder grant *(shipped `b2b0c18`)*

Complete tracker: **[p0.md](./p0.md)**.

**Do:** GSettings `projects-folder` (`s`, default empty). Preferences: folder picker to set or clear. Canonicalize when set. UI copy: this folder is where the library looks; it is **not** a sandbox; Open / Files can still open another path.

**Do not:** walk the tree; list repos; FileMonitor the grant; MIME; “sandbox” / “secure app.”

**QA:** empty vs set vs missing path; Domain B/A; SECURITY paragraph in the same change set as the key.

### P1 — Discover + path jail *(shipped `641a56a`)*

Complete tracker: **[p1.md](./p1.md)**.

**Do:** `list_worktrees_under(root, depth)` — immediate children by default; a child is a worktree iff `child/.git` exists (file or dir). Skip listing `.git` itself. `path_is_under_grant(root, path)` after canonicalize (including trailing-slash / `..` / symlink). Library-origin open: resolve then jail. Extra grants skip the jail.

**Do not:** `git2::Repository::open` on every child just to list; parse gitdir on list; recurse by default; follow a symlink out and still list it.

**QA (contracts, same change set):** temp tree with (1) worktree child, (2) plain folder, (3) nested repo one level down — depth 1 omits nested, expand lists it, (4) symlink to `/tmp/outside` omitted, (5) gitdir file pointing outside — **listed** as the child folder (stat only) but **open** refuses after resolve+jail. `cargo test --all-targets`.

### P2 — Explorer UI *(shipped `2a194d8`)*

Complete tracker: **[p2.md](./p2.md)**.

**Do:** Library view (home or a dedicated page): if grant empty, prompt to pick (P0). If set, show worktree rows (basename, `display_path`, Git icon). Click → existing open. Banner with the grant path. Depth 1; expanding a **non-repo** folder lists its children (P1). Cap listed rows (document the cap, e.g. 200) and toast if truncated.

**Do not:** fake filesystem names (`git` without the real path); hide the path; needs-work badges (P3); Nautilus changes.

**QA:** no GTK in unit tests required; P1 fixtures still pass; Domain B/A; manual: set grant, see rows, click opens History.

### P3 — Local needs-work *(open)*

Complete tracker: **[p3.md](./p3.md)**.

**Do:** For **visible** rows only, `load_status` (already local). Badge: clean / dirty / conflicted / detached / unborn. Refresh: debounce; optional `GFileMonitor` on that row’s `.git` metadata (same relatives as M3) while visible; drop watches when scrolled away or grant cleared. Never fetch.

**Do not:** ahead/behind vs origin; persist badges; watch the whole grant recursively; status idle that opens sockets.

**QA:** fixture dirty child shows dirty; clean stays clean; conflicted matches `has_conflicts`; a test that **does not** call fetch (reuse M3 file:// only if explicitly opening Fetch — not from library). Domain B/A; `cargo test --all-targets`.

---

## 5. Verification

Do not invent gates that are not in [RULES — Verification](../../../kit/RULES.md#verification-before-ship).

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | Domain B fmt/clippy; Domain A `cargo audit`; SECURITY author checklist; gschema key present |
| **P1** | Domain B/A; **qa-rules:** list/jail fixtures in the same change set; `cargo test --all-targets` |
| **P2** | Domain B/A; P1 tests still pass |
| **P3** | Domain B/A; needs-work fixtures; `cargo test --all-targets`; no fetch in library code paths (grep/review) |
| **Every phase** | [SECURITY.md](../../../SECURITY.md) matches; no hooks; no “sandbox” in shipped copy |

`cargo test` is **not** Domain A/B and **must** still run when a phase ships fixtures (qa-rules).

Python pylint/bandit only if this program edits `extensions/nautilus/` (it should not).

---

## 6. Docs and CHANGELOG on ship

| Phase | L4 owners |
|-------|-----------|
| **P0** | `SECURITY.md` (projects folder = grant, not sandbox) · gschema description · `CHANGELOG.md` if the preference is user-visible |
| **P1** | `CHANGELOG.md` only if APIs are user-visible; otherwise P2 |
| **P2** | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `git-mgr(1)` if home/library is documented |
| **P3** | `CHANGELOG.md` · SECURITY Network still “no sockets from library refresh” |

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Copy says “sandbox” | P0 SECURITY + UI strings; grep `sandbox` on ship |
| Walk looks like indexing the home directory | Grant required; depth 1 default; cap rows |
| gitdir listing opens an escaped repo | List by stat; **open** uses resolve + jail (P1 fixture 5) |
| Needs-work silently fetches | P3 deny; review `fetch_remote` call sites |
| Extra grants (Nautilus) feel “broken” by the jail | Jail is library-origin only (G3) |
| Huge `~/code` stall | Cap; no recursive inotify on the grant |
| Restore Session via “always open grant” | Library lists; does **not** auto-open a repo on launch |

Rollback: revert the phase commit; leave this program `open`/`active` as the board says. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Complete library-v1 OOO; P0–P3 `open` (2026-08-27) |
