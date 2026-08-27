---
title: "modes-v2 — order of operations"
description: Deferred three-mode shell (Changes, History, Conflicts), write ops, and GNOME Files launch — after History foundations.
version: "1.0.0"
status: draft
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../foundations-v1/OOO.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../resources/debian-application-policy.md
last_updated: "2026-08-26"
---

# Modes v2 — order of operations

Deferred program. Live execution stays on [docs/WORKBOARD.md](../../WORKBOARD.md) under **foundations-v1** until P5 ships. This annex is **not** a second board and **not** a license to start write ops, network Git, or Files MIME hijack.

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) (`deferred`)  
**Annex index:** [README.md](./README.md)  
**Current History OOO:** [foundations-v1/OOO.md](../foundations-v1/OOO.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Desktop/MIME:** [debian-application-policy.md](../../resources/debian-application-policy.md) §7 · [debian-os-policy.md](../../resources/debian-os-policy.md) Policy 9.7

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

What to keep, what to rename, and what must wait so this does not collide with remaining P3–P5.

### Application outline

| Proposed name | Role | Verdict |
|---------------|------|---------|
| **Git Manager** (mode) | Staging, commits, push | **Keep the work; rename the mode.** The **application** is already Git Manager. Calling a toolbar mode the same name collides with the window title and app ID. Mode label: **Changes**. Push is **not** in the first write slice (see M1 vs M3). |
| **Git History** | Review, restore, evaluate commits | **Keep as-is.** This is the shipped v1 surface. Default mode after M0. Do not rebuild the accordion/split as part of this program. |
| **Git CR** | File / commit / branch / repo conflicts | **Keep the work; drop the acronym in chrome.** Mode label: **Conflicts**. Start with **worktree/index merge conflicts**. Commit/branch/repo “conflicts” (diverged refs, dirty Restore, unrelated histories) are later slices, not M2 exit. |

### Toolbar

| Proposal | Adjustment |
|----------|------------|
| Three **menus** on the top toolbar | Use **icon toggle buttons** (or `AdwViewSwitcher`) on the **window** HeaderBar, not menus and not the Git History sidebar header. GNOME pattern: mutually exclusive `GtkToggleButton`s in a group, symbolic icons, tooltips with the mode name. |
| Icons only | Icon **plus** accessible name / tooltip. Do not rely on unlabeled icons. Custom app icons wait for design; M0 may use Adwaita symbolic names. |
| Land in remaining P3 | **No.** P3 remaining is HeaderBar **repo path** + XDG recents. A three-button switcher with two empty modes is chrome debt and collides with path placement. M0 starts **after** foundations-v1 P5. |

### GNOME Files / `.git` “hyperlink”

| Approach | Policy | Verdict |
|----------|--------|---------|
| `MimeType=inode/directory` on the desktop file | Policy 9.7 allows listing types you can open; Debian GNOME pins Nautilus as the directory default (`gnome-mimeapps.list`). Shipping `inode/directory` still puts this app in **Open With** and has **hijacked the file manager** on some desktops (editors that did this; Debian bugs against Amberol). Policy 9.6: do **not** ship `mimeapps.list` that hijacks defaults. | **Must not** in P5 or M0. |
| Treat `.git` as a file type / hyperlink | `.git` is a **directory**, usually **hidden** in Files. There is no Debian-owned media type “git repository folder.” Clicking `.git` is a poor default; open the **worktree** (parent) when the argument is a gitdir. | **Must not** register `.git` as a document handler. |
| `Exec` `%F` + `HANDLES_OPEN` (already shipped) | Desktop entry spec; app already accepts folder args. | **Keep.** `git-mgr /path/to/repo` and Open Repository stay the v1 launch path. Recents (P3) store paths only. |
| Nautilus extension or script: “Open in Git Manager” when the folder is a Git worktree | Optional **separate** binary package so the core `.deb` does not Depends a GNOME-only extension. Do not Depends a desktop meta-package ([debian-application-policy.md](../../resources/debian-application-policy.md)). | **F1**, after P5. Not a hyperlink overlay inside Files. |
| Shared-MIME custom type we invent | Only if we **own** the type and ship `/usr/share/mime/packages/` (Policy 9.7). Do not also mailcap-register. | Optional research in F1; default is the extension, not a new world-writable type. |

**Launch for v1 (foundations-v1):** app menu, Open Repository, CLI folder args, then P3 recents. **Not** Files-as-default-folder-app.

---

## 2. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Window HeaderBar **mode switcher**: Changes · History · Conflicts (icons + accessible names). History is the default and the only live mode until M1/M2. |
| G2 | **Changes**: local `git status`, stage/unstage, **confirmed** commit. No fetch/push in this goal. |
| G3 | **Conflicts**: detect and resolve **index/worktree merge conflicts** in GtkSourceView (untrusted text). Confirmed write of resolved files + index. |
| G4 | **Fetch/push** only as M3: explicit user action, then `auth-git2` — [SECURITY.md](../../../SECURITY.md) in the **same change set**. |
| G5 | **Files launch (F1):** optional Nautilus “Open in Git Manager” on a Git **worktree** folder. Core desktop file still must not default-handle `inode/directory`. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Start while foundations-v1 P3–P5 are `active`/`open` | Collision with remaining History chrome, certify, `.deb` |
| Re-implement History accordion / before-after / hunk rules | Shipped; do not redo |
| Mode named “Git Manager” | App name collision; use **Changes** |
| Chrome acronym “Git CR” | Use **Conflicts** |
| Silent commit, merge, checkout, or Restore | Confirmed writes only; Restore stays the History confirmed one-branch move |
| `MimeType=inode/directory` or shipped `mimeapps.list` | Hijacks Files / Policy 9.6–9.7 |
| Execute hooks, smudge/clean, `.git/` scripts | Untrusted repo is data |
| WebKit / Electron / Tauri | GtkSourceView only |
| `org.gnome.*` | Not official GNOME core |
| Flathub / GNOME Circle / official NEW | Not this program |
| Nautilus C extension as a new language surface | Prefer a later optional package; do not declare C/Python Domain A/B in this draft |

### Invariants (hard)

```text
Do not start this program until the workboard Optional annex moves here.
SECURITY.md v1 stays local-only read+Restore until M1 (writes) / M3 (network).
Update SECURITY.md in the same change set as the first write or the first socket.
Do not construct WebKit. Never execute repo hooks to show or apply Git.
Application ID / schema / desktop / icon stay in lockstep.
git2 https/ssh features stay off until M3.
Tests and fixtures that a phase ships are contracts (qa-rules): same change set.
Core .deb must not steal inode/directory from Nautilus.
```

---

## 3. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| History v1 is in tree | M0 wraps existing `window` stack; do not fork a second app ID |
| [SECURITY.md](../../../SECURITY.md) writes = Restore only | M1/M2 are a **trust-boundary change**, not a CSS tweak |
| fetch-push is already workboard **`deferred`** | M3 **is** that row; do not invent a parallel network program |
| Desktop `Exec=@binary@ %F` | Folder args already work; F1 is Files UX, not a new CLI |
| P5 owns metainfo / man / `.deb` | Do not grow P5 into Nautilus or mode chrome |
| No MIME type for “git repo folder” | Do not invent P5 as a document handler ([foundations-v1 OOO](../foundations-v1/OOO.md) P5) |
| PATH uniqueness | Keep CLI `git-mgr`; optional `git-manager-nautilus` package name later |

**Surfaces this program may touch** (when `active`):

| Surface | Paths |
|---------|--------|
| Product crates | `crates/app/` — never under `kit/` or `docs/` |
| Meson / data | `meson.build` · `data/` (desktop, metainfo, icons) · `build-aux/` |
| Trust | [SECURITY.md](../../../SECURITY.md) |
| Landing / history | `README.md` · `CHANGELOG.md` |
| Optional Files plugin | new optional package path only at F1 — map it in `kit/RULES.md` the same change set |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **M0** | HeaderBar view switcher; History existing UI; empty-state pages for other modes | Staging, commit, merge, push, Nautilus, stealing P3 path/recents |
| **M1** | Local status/stage/commit; confirmed dialogs; fixtures | Network; `https`/`ssh` features; hooks; silent commit |
| **M2** | Merge-conflict file list + GtkSourceView resolve; confirmed stage | Repo-level “conflict” product; rebase UI unless a later slice |
| **M3** | Explicit fetch/push; `auth-git2`; SECURITY network rewrite | Silent fetch on open; app-side secret store |
| **F1** | Optional Nautilus action on worktrees; open worktree path | `MimeType=inode/directory`; `mimeapps.list`; treating `.git` as a file |

---

## 4. Master order of operations

```text
foundations-v1 P3 → P4 → P5     [current program — finish first]
        │
        ▼
M0 Mode shell                    [after P5]
   → HeaderBar icons: Changes | History | Conflicts; only History is live
        │
        ▼
M1 Changes (local commit)        [SECURITY writes]
   → status + stage + confirmed commit; fixture repo
        │
        ├──────────────────► M2 Conflicts (local merge)
        │                      → conflict fixture; GtkSourceView; no hooks
        │
        ▼
M3 Fetch / push                  [was deferred fetch-push]
   → explicit action; auth-git2; no silent network
        │
        ▼
F1 Files integration             [optional package]
   → Open in Git Manager on a worktree; core desktop does not own inode/directory
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **M0** | Shell | Chrome before features so History does not regress | Three icon buttons; History unchanged; other modes are honest empty states |
| **M1** | Local writes | Commit before push; trust boundary first | Fixture: modified file → stage → commit; `git log` / git2 walk matches; no sockets |
| **M2** | Conflicts | Needs index writes from M1 doctrine | Fixture merge conflict resolves; no hook execution |
| **M3** | Network | Needs commits to push; SECURITY same change set | Explicit push/fetch; no credential store in-app |
| **F1** | Files | Needs a shipped `.desktop` (P5) | Right-click worktree opens **History**; Nautilus remains default for folders |

Board policy: **do not implement** until this program is `active`. M1–F1 Do lists are contracts, not a start signal.

### Active phase brief

**None.** Program is `deferred`. Continue foundations-v1 **P3** (path + recents).

### M0 — Mode shell *(not active)*

**Do:** window HeaderBar cluster of three toggles (Changes, History, Conflicts); `AdwViewStack`; History shows the existing split; other modes `AdwStatusPage` (“not in this version” until M1/M2). Keep P3 path/recents widgets. Symbolic icons + tooltips.

**Do not:** menus; unlabeled icons only; hide History; start M1 code in the same commit unless the board bundles it (default: do not bundle).

**QA:** existing History fixture still lists commits; Domain B/A; no new git writes.

### M1 — Changes *(not active)*

**Do:** working-tree status list; stage/unstage; commit message + **confirm**; git2 index + commit on the current local branch.

**Do not:** push; amend unless a later slice; run hooks; enable `https`/`ssh`.

**QA (contracts, same change set):** temp git2 repo; one modified file; after commit, walk tip matches subject; `keep` no network. Domain B/A.

### M2 — Conflicts *(not active)*

**Do:** list conflicted paths; show ours/theirs/result in GtkSourceView; confirmed write + `index.add` / continue merge.

**Do not:** execute mergetool from the repo; WebKit; silently checkout.

**QA:** fixture with a two-file merge conflict; after resolve, `index.has_conflicts()` is false. Domain B/A.

### M3 — Fetch / push *(not active)*

**Do:** absorb workboard `fetch-push`. Explicit buttons. `auth-git2`. Rewrite [SECURITY.md](../../../SECURITY.md) network + secrets rows in the **same change set**.

**Do not:** fetch on open; app-side passwords.

**QA:** SECURITY verify row; Domain A `cargo audit` (git2 features named). No fixture that talks to the network in unit tests.

### F1 — GNOME Files *(not active)*

**Do:** optional `git-manager-nautilus` (or a `nautilus-python` script) offering **Open in Git Manager** when `<folder>/.git` exists **or** the folder is a gitdir (then open the worktree). Map the new path in `kit/RULES.md` if a package appears. `desktop-file-validate` on any new `.desktop`.

**Do not:** `MimeType=inode/directory` on the core desktop file; ship `mimeapps.list`; show hidden `.git` as the primary target; Depends `nautilus` on the core `.deb`.

**QA:** document a manual Files probe (not Domain A/B). Core `.desktop` still has no `inode/directory`.

---

## 5. Verification

Do not invent gates that are not in [RULES — Verification](../../../kit/RULES.md#verification-before-ship).

| Phase | Declared gates / checks |
|-------|-------------------------|
| **M0** | Domain B/A; History fixture still passes; no git write assertions needed |
| **M1** | Domain B/A; stage/commit fixture (qa-rules: contract in the same change set) |
| **M2** | Domain B/A; merge-conflict fixture |
| **M3** | Domain B/A; SECURITY network/secrets rows; no live network in unit tests |
| **F1** | `desktop-file-validate`; core desktop grep must not list `inode/directory`; author checklist |
| **Every phase** | [SECURITY.md](../../../SECURITY.md) matches shipped writes/network; no hooks |

`cargo test` is **not** Domain A/B and **must** still run when a phase ships fixtures (qa-rules).

---

## 6. Docs and CHANGELOG on ship

| Phase | L4 owners |
|-------|-----------|
| **M0** | `CHANGELOG.md` · PLAN-CONCEPT layout (modes) |
| **M1** | `SECURITY.md` writes · `CHANGELOG.md` · README use case |
| **M2** | `SECURITY.md` if merge wording · `CHANGELOG.md` |
| **M3** | `SECURITY.md` network + secrets · `CHANGELOG.md` |
| **F1** | `kit/RULES.md` map if a new package · desktop/metainfo · `CHANGELOG.md` |

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Starting M0 during P3 | Workboard keeps this **`deferred`**; P3 Do-not lists the switcher |
| Empty Changes/Conflicts looking like broken History | StatusPage copy names the future mode; History remains default |
| `inode/directory` hijacks Files | F1 deny; P5 deny; no `mimeapps.list` |
| Hidden `.git` as the Files target | Open worktree; extension matches worktree folders |
| Write ops without SECURITY | Same-change-set rule on M1/M3 |
| Nautilus C/Python as undeclared inventory | F1 either stays a script documented as optional or declares the language in RULES the same change set |
| Push in M1 | Push is M3 only |

Rollback: revert the phase commit; leave this program `deferred`/`active` as the board says. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Evaluation of three-mode product + Files launch; deferred until foundations-v1 P5 (2026-08-26) |
