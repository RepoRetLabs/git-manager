---
title: "archive-export-v1 — order of operations"
description: Goals, locked decisions, phased order of operations, verification, and risks for Archive and Export (Phase 6).
version: "1.0.6"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./prompts/A-export.md
  - ../../WORKBOARD.md
  - ../../research/git-manager-feature-enhancement-list.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../project_build/git-mgr-dir.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-10-05"
---

# archive-export-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Backlog:** [Phase 6](../../research/git-manager-feature-enhancement-list.md#phase-6--archive--export)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — no tokens in packages; zip paths jailed; no silent network.

Locked operator decisions (Shaine, 2026-10-05).

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Locked decisions](#2-locked-decisions)
3. [Constraint map](#3-constraint-map)
4. [Master order of operations](#4-master-order-of-operations)
5. [Verification](#5-verification)
6. [Docs and CHANGELOG on ship](#6-docs-and-changelog-on-ship)
7. [Risks and rollback](#7-risks-and-rollback)
8. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | **Export** any repo (open or archived) to a user-chosen `{name}.zip` via `win.export-repository` (main menu + Center link), off-thread pack, atomic rename. |
| G2 | If the final zip exceeds **24.9 MB** (decimal bytes), offer Cancel / Save anyway / Export without Git history. |
| G3 | Zip membership = sanitized `.git/` + push-parity worktree + forced `.git-mgr/data/**`. Never caches, `worklist/undo.json`, or OAuth tokens. |
| G4 | **Archive** = local backup package in one `.zip` under `{projects}/archives/` (visible, non-hidden). Full atomic rewrite on refresh (temp + rename). |
| G5 | **Archive & Close** verifies the zip, then trashes the worktree and removes it from the working set. Dirty trees warn; never auto-commit. |
| G6 | **GitHub Center** archives UI: footer ActionRow, stack pages, `archive_center.rs` preview, row actions, signed-out entry, always-on `win.archives`. |
| G7 | Crates: declared `zip` only. No shell `tar`/`zip`/`git`; not `git archive` alone; no `git bundle` in v1. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Phase 7 archive viewers | Later phase |
| `.7z` / `.rar` | Out of scope |
| LFS / submodules | Refuse or warn later |
| GitHub API archive | Local only |
| Import external zips | Later; v1 lists app archives folder only |
| Incremental archive rewrite | v1 is full atomic rewrite only |
| Permanent sidecar identity files | XDG cache only |
| Shell-out or undeclared crates | kit/RULES + Cargo.toml comment |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Export ≠ Archive (separate actions; Export works on open or archived).
No OAuth tokens, no worklist/undo.json, no github/ caches in any zip.
Forced include: .git-mgr/data/** (icon.svg, about.json, README.md) even if untracked/excluded.
Sanitized .git/: objects, refs, HEAD, packed-refs, minimal config; strip hooks, logs/, credential helpers/secrets.
Atomic write: temp + rename. Off-thread pack.
24.9 MB gate uses decimal bytes of the final zip.
archives/ lives inside the selected projects folder; Ctrl+O library scan excludes {projects}/archives/.
slug-in-title invariant: Archived Repositories footer is never in the GitHub ListBox.
Declared zip crate only; no shell tar/zip/git; no git bundle in v1.
```

---

## 2. Locked decisions

### Archive vs Export

| Concern | Decision |
|---------|----------|
| **Archive** | Local backup `.zip` acting like a local push that can be refreshed (full atomic rewrite). |
| **Export** | Separate; available for any repo (open or archived). Save dialog → off-thread pack. |
| **Archive location** | Visible `archives/` inside the selected projects folder (e.g. `~/code/archives/`), created on first archive. |
| **Ctrl+O** | Library scan must exclude `{projects}/archives/`. Projects-folder change handling is an **open item**. |
| **Archive & Close** | Write + verify zip → trash worktree (only after verify) → remove from working set. Dirty OK with warning; never auto-commit. |
| **GitHub API** | No remote archive. v1 lists the app archives folder only. |

### Membership with git

| Include | Details |
|---------|---------|
| Sanitized `.git/` | objects, refs, HEAD, packed-refs, minimal config. Strip hooks, `logs/` reflogs, credential helpers/secrets. Index optional. |
| Push-parity worktree | Honor `.gitignore` / exclude (what GitHub would get). |
| Forced `.git-mgr/data/**` | `icon.svg`, `about.json`, `README.md` — always, even when untracked or in `.git/info/exclude`. |
| Never | caches, `worklist/undo.json`, OAuth tokens. |

### Export specifics

| Rule | Detail |
|------|--------|
| Entry | Main menu `win.export-repository` (+ Center link) → Save dialog `{name}.zip` → off-thread pack. |
| Size gate | Final zip > **24.9 MB** (decimal) → Cancel / Save anyway / Export without Git history (worktree + `.git-mgr/data` only). |
| Closed archive | No reopen. Full export = byte-copy. Without-git = stream entries excluding `.git/**` (raw copy, no recompress). |
| Atomic | Temp + rename. |
| Zip layout | Put `.git-mgr/data/*` first and **STORE** them. |
| Symlinks | Follow an in-worktree link and store the target bytes under the link path. No zip symlink entries. Skip outside, broken, looping, `.git/**`, `.git-mgr/**`, and ignored or excluded targets. |

### Identity browse cache

| Rule | Detail |
|------|--------|
| Location | App-global XDG cache dir. |
| Key | realpath + mtime + size + version stamp. |
| Read | Selective `ZipArchive::by_name` of essentials. Miss → auto-load. |
| Bulk import | Sequential (optionally 2–4 concurrent). |
| Sidecars | No permanent sidecar files. Cap entry sizes before inflate. |

### Crates / tooling

| Allow | Deny |
|-------|------|
| Declared `zip` crate | Shell `tar` / `zip` / `git`; `git archive` alone; `git bundle` (git2 0.20.2 has no usable API) |

### GitHub Center (`library_picker.rs`, Ctrl+Shift+O)

| Element | Behavior |
|---------|----------|
| Footer | Pinned outside scrolled list: `Archived Repositories` ActionRow (subtitle `N archives`, go-next) in its **own** ListBox — never in the GitHub list (slug-in-title invariant). |
| Stack | Inner `gtk::Stack` pages: `github`, `archives`. |
| Archives header | GitHub Center back only when signed in; Refresh rescans archives. |
| Nav | Up/Down reaches the footer. |
| Preview | New `archive_center.rs`: logo row (no overflow), read-only About, stats. |
| Row actions | Restore (extract under projects grant → `open_from_library`; rename prompt on collision), Export…, Show in Files, Delete Archive… (confirm → trash), optionally Open on GitHub. |
| Signed out | Ctrl+Shift+O opens archives view (replaces AlertDialog) with Sign in header button. Account off → shortcut stays disabled. Always-on main-menu `Archived Repositories…` (`win.archives`) under Open Repository. Signing out while dialog open switches to archives. |

### Out of scope / risks (pin)

Phase 7 viewers; `.7z`/`.rar`; LFS; submodules (refuse/warn later). Risks: path traversal, symlink escape, entry-count/size caps on restore; `picker_size.rs` archive-aware updates; fixed 800×480 dialog; 24.9 MB is tight (this repo’s objects alone gzip ≈ 22.7 MB).

---

## 3. Constraint map

| Fact | Implication |
|------|-------------|
| No `src/pack/` yet | A1 creates the engine module + index |
| `zip` not in Cargo.toml | A0 declares it (workspace + package) |
| FileDialog sites are open-only today | A3 adds Save for Export (`actions.rs` / menu wiring) |
| `library_picker.rs` owns Ctrl+Shift+O | B1 stack/footer; B3 row actions; keep slug-in-title |
| `.git-mgr/data/**` via `mgr::allow_files_rel` + `workdir::list_children` | Forced include walks must reuse jail/allow helpers |
| `git::status::load_status` omits `.git-mgr` | Membership must not rely on status alone for data/ |
| `worktree/data.rs` owns icon/about/README | Essentials for STORE-first layout and identity cache |
| `picker_size.rs` assumes GitHub-only chrome | B1 needs archive-aware size tests |
| Unrelated uncommitted icon-README work in tree | Coders must commit/stash first; do not mix |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/archive-export-v1/`, `docs/plan/README.md`, `docs/README.md`, research Phase 6 |
| Continuity | `docs/project_build/git-mgr-dir.md` (archives/ + cache notes on ship) |
| Pack engine | `src/pack/` (new), Cargo.toml / workspace deps |
| Worktree / git | `workdir::list_children`, `mgr::allow_files_rel`, `git::status::load_status`, `worktree/data.rs` |
| UI | `library_picker.rs`, new `archive_center.rs`, menu/`session_bind` / `actions.rs`, `picker_size.rs` |
| L4 on ship | CLI-GUIDE, CHANGELOG, SECURITY |

### Allow / deny (by track)

| Phase | Allow | Deny |
|-------|--------|------|
| **A0** | `Cargo.toml` / workspace `zip`; lockfile via cargo | Product UI; pack engine body beyond dep |
| **A1** | `src/pack/**`, unit tests, module indexes | Menu actions; size-gate UX; Center |
| **A2** | Size gate + exclude-git + closed-archive filtered copy in pack/UI helpers | Archive folder; Center stack |
| **A3** | `win.export-repository`, Save dialog, toasts/errors, L4 Export copy | Archive & Close; Restore |
| **A4** | Materialize in-worktree symlinks in `src/pack/`; skip count on the toast | Zip symlink entries; B-track |
| **B0** | `archives/` path helpers; XDG identity cache | Center chrome |
| **B1** | Center stack/footer/archives view; `win.archives`; Ctrl+O exclude | Archive write; Restore extract |
| **B2** | Archive + Archive & Close (verify → trash) | External zip import |
| **B3** | Restore / Export / Show in Files / Delete row actions | Phase 7 viewers |
| **B4** | L4 + continuity + CHANGELOG; annex close-out notes | New product behavior |

---

## 4. Master order of operations

```text
A0  Add declared `zip` crate
        │
        ▼
A1  src/pack/ engine (membership, sanitized .git, forced data/, STORE first, off-thread, atomic)
        │
        ▼
A2  Size gate 24.9 MB · exclude-git · closed-archive filtered copy
        │
        ▼
A3  Export menu action · Save dialog · toasts / errors
        │
        ▼
B0  archives/ folder · XDG identity cache
        │
        ▼
B1  Center stack · footer · archives view · signed-out · win.archives · Ctrl+O exclude
        │
        ▼
B2  Archive · Archive & Close (verify → trash)
        │
        ▼
B3  Row actions: Restore · Export · Show in Files · Delete
        │
        ▼
B4  Docs / L4
        │
        ▼
Done  Archive annex
```

| Phase | Theme | Status | Why this order | Exit criterion |
|-------|--------|--------|----------------|----------------|
| **A0** | `zip` crate | **done** | Engine needs the dep | `zip` declared; `cargo check` resolves |
| **A1** | Pack engine | **done** | Membership before UX | Round-trip fixtures; STORE essentials first; atomic write |
| **A2** | Size / filter | **done** | Gate before menu | 24.9 MB choices; without-git; closed-archive copy |
| **A3** | Export UI | **done** | Engine ready | Menu → dialog → toast; errors surfaced |
| **A4** | Symlink materialize | **done** | Zip must stay cross-platform | In-worktree links stored as bytes; outside and broken links skipped |
| **B0** | Archives + cache | **pending** | Needs pack | Folder create; cache key hit/miss |
| **B1** | Center chrome | pending | Needs B0 list | Footer + stack + signed-out; Ctrl+O exclude |
| **B2** | Archive actions | pending | Needs B0+B1 | Verify then trash; dirty warning |
| **B3** | Row actions | pending | Needs archives UI | Restore/Export/Files/Delete |
| **B4** | Docs | pending | After behavior | L4 + continuity; program ready to archive |

### Active phase brief

#### A0

| Field | Value |
|-------|--------|
| **Current state** | `zip` is declared (A0). Pack engine is next. |
| **Issue** | Pack engine cannot compile without a declared zip crate. |
| **Fix** | Add `zip` to workspace + package dependencies (features minimal for read/write/STORE). |
| **Allow** | `Cargo.toml`, `Cargo.lock` (via cargo), annex tracker status |
| **Deny** | `src/**` product logic; UI; unrelated uncommitted icon-README files |
| **Exit** | `zip` on the declared list; `cargo check` / Domain gates for the dep change |

Coder prompt for the Export track: [prompts/A-export.md](./prompts/A-export.md).

### Later phases (outline)

See slice trackers [a1.md](./a1.md)–[b4.md](./b4.md). Fill active briefs when each row becomes `active` on the board.

---

## 5. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **A0** | `cargo check`; Domain A `cargo audit --no-fetch` after lock change |
| **A1–A3** | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit --no-fetch` |
| **B0–B4** | Same Domain B/A; plus `picker_size` archive-aware tests when B1 touches chrome |

QA contracts (product): membership include/exclude; no tokens; STORE order; atomic rename; 24.9 MB gate; closed-archive paths; archives folder visibility; Ctrl+O exclude; footer not in GitHub list; restore jail (path traversal / symlink / size caps).

---

## 6. Docs and CHANGELOG on ship

| Phase | L4 / continuity owners |
|-------|------------------------|
| **A0** | None (dep only) |
| **A1** | Module indexes under `src/pack/`; optional continuity note |
| **A2** | — |
| **A3** | CLI-GUIDE · CHANGELOG (Export) |
| **A4** | CLI-GUIDE · CHANGELOG · git-mgr-dir cross-platform note |
| **B0** | `git-mgr-dir.md` or projects-folder continuity for `archives/` + XDG cache |
| **B1–B3** | CLI-GUIDE · CHANGELOG as chrome ships |
| **B4** | SECURITY cite if needed; annex archive checklist |

Do not treat this annex as the product contract.

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Path traversal / symlink escape on restore | Jail under projects grant; refuse `..` / absolute / symlink escape; entry count + size caps |
| Zip bomb / huge entries | Cap before inflate; selective `by_name` |
| 24.9 MB too tight | Gate UX (Cancel / Save anyway / without git); measure final zip decimal bytes |
| Footer pollutes GitHub list | Own ListBox; slug-in-title invariant |
| `picker_size.rs` / 800×480 | Archive-aware updates in B1 |
| Dirty Archive & Close data loss | Warn; verify zip before trash; never auto-commit |
| Mixing icon-README WIP | Coder commits/stashes first; deny those paths in Export commits |

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | A5: link targets skip `.git/**`, `.git-mgr/**`, and ignored paths (2026-10-05) |
| 1.0.5 | A4: materialize in-worktree symlinks; no zip symlink entries (2026-10-05) |
| 1.0.4 | A3 done: Export menu. B0–B4 still pending (2026-10-05) |
| 1.0.3 | A2 done: size gate and closed-archive copy (2026-10-05) |
| 1.0.2 | A1 done: `src/pack/` engine (2026-10-05) |
| 1.0.1 | A0 done: `zip` declared (2026-10-05) |
| 1.0.0 | Register annex: locked decisions (Shaine 2026-10-05); slices A0–A3 next, B0–B4 pending |
