---
title: "modes-v2 — order of operations"
description: Three-mode shell (Changes, History, Conflicts), write ops, and GNOME Files launch — after History foundations.
version: "1.8.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./m1.md
  - ./m2.md
  - ./m3.md
  - ../../WORKBOARD.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
last_updated: "2026-08-26"
---

# Modes v2 — order of operations

Live program. Execution stays on [docs/WORKBOARD.md](../../WORKBOARD.md). This annex is **not** a second board and **not** a license to start write ops, network Git, or Files MIME hijack in M0.

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md) (primary; M0 + home recents + M1–M3 shipped)  
**Annex index:** [README.md](./README.md)  
**History OOO:** [foundations-v1/OOO.md](../foundations-v1/OOO.md) (complete)  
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
| Land in remaining P3 | **No.** P3 was HeaderBar **repo path** + XDG recents. M0 starts **after** foundations-v1 P5. |

### GNOME Files / `.git` “hyperlink”

The product idea is: a Git worktree should feel like a **document this app can open** (discovery + replay), without stealing the folder handler from Nautilus.

| Approach | Policy | Verdict |
|----------|--------|---------|
| `MimeType=inode/directory` on the desktop file | Policy 9.7 allows listing types you can open; Debian GNOME pins Nautilus as the directory default (`gnome-mimeapps.list`). Shipping `inode/directory` still puts this app in **Open With** and has **hijacked the file manager** on some desktops (editors that did this; Debian bugs against Amberol). Policy 9.6: do **not** ship `mimeapps.list` that hijacks defaults. | **Must not** in P5, M0, Home, or F1. |
| Register the hidden `.git` **directory** as a document type | `.git` is usually a **directory**, hidden in Files. There is no Debian-owned media type “git repository folder.” Clicking `.git` in Files is a poor default. | **Must not** as the Files default. If Files or the CLI hands us a gitdir, **F1** opens the **worktree** (parent). |
| Treat a `.git` **file** (gitdir pointer) as an app hyperlink | Linked worktrees use a `.git` *file* (`gitdir: …`). That is a real file, not `inode/directory`. Opening it must resolve to the worktree, never execute it. | **F1.** Optional owned MIME only if we ship `/usr/share/mime/packages/` (Policy 9.7) and do not mailcap-register. Default remains the Nautilus action. |
| In-app Open dialog as worktree discovery | After the app is running, Open can treat a Git worktree as the compatible target: a folder that contains `.git`, or a `.git` gitdir resolved to its worktree. This is a **repo picker**, not a generic folder hijack and not Markdown Editor Restore Session. | **F1.** v1 keeps `select_folder`. |
| Restore Session (reopen last repo on launch) | Markdown Editor Behavior preference. Git Manager’s empty home is a StatusPage plus **five** recents; the user picks. | **Must not.** Home recents shipped; no auto-open. |
| `Exec` `%F` + `HANDLES_OPEN` (already shipped) | Desktop entry spec; app already accepts folder args. | **Keep.** `git-mgr /path/to/repo` and Open Repository stay the v1 launch path. Recents store paths only (cap 10; home shows 5). |
| Nautilus extension or script: “Open in Git Manager” when the folder is a Git worktree | Optional **separate** binary package so the core `.deb` does not Depends a GNOME-only extension. Do not Depends a desktop meta-package ([debian-application-policy.md](../../resources/debian-application-policy.md)). | **F1.** The Files “hyperlink”: right-click the **worktree**, not the hidden `.git` dir. |
| Shared-MIME custom type we invent | Only if we **own** the type and ship `/usr/share/mime/packages/` (Policy 9.7). Do not also mailcap-register. | Optional research in F1; default is the extension + gitdir resolution, not a new world-writable type. |

**Launch for v1:** app menu, Open Repository, CLI folder args, P3 recents menu, **home list of 5**. **Not** Files-as-default-folder-app. **Not** Restore Session.

---

## 2. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Window HeaderBar **mode switcher**: Changes · History · Conflicts (icons + accessible names). History is the default and the only live mode until M1/M2. |
| G2 | **Changes**: local `git status`, stage/unstage, **confirmed** commit. No fetch/push in this goal. |
| G3 | **Conflicts**: detect and resolve **index/worktree merge conflicts** in GtkSourceView (untrusted text). Confirmed write of resolved files + index. |
| G4 | **Fetch/push** only as M3: explicit user action, then `auth-git2` — [SECURITY.md](../../../SECURITY.md) in the **same change set**. |
| G5 | **Files / discovery (F1):** optional Nautilus “Open in Git Manager” on a Git **worktree**; gitdir / `.git` file arguments resolve to that worktree; in-app Open can discover worktrees as the compatible target. Core desktop file still must not default-handle `inode/directory`. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Start while foundations-v1 P3–P5 were `active`/`open` | Collision with remaining History chrome, certify, `.deb` (P5 is shipped) |
| Re-implement History accordion / before-after / hunk rules | Shipped; do not redo |
| Mode named “Git Manager” | App name collision; use **Changes** |
| Chrome acronym “Git CR” | Use **Conflicts** |
| Silent commit, merge, checkout, or Restore | Confirmed writes only; Restore stays the History confirmed one-branch move |
| `MimeType=inode/directory` or shipped `mimeapps.list` | Hijacks Files / Policy 9.6–9.7 |
| Restore Session (auto-open last repo) | Home is five recents + Open; user picks |
| Hidden `.git` **directory** as the Files default document | Open the worktree; F1 may resolve a gitdir argument |
| Execute hooks, smudge/clean, `.git/` scripts | Untrusted repo is data |
| WebKit / Electron / Tauri | GtkSourceView only |
| `org.gnome.*` | Not official GNOME core |
| Flathub / GNOME Circle / official NEW | Not this program |
| Nautilus C extension as a new language surface | Prefer a later optional package; do not declare C/Python Domain A/B in this draft |

### Invariants (hard)

```text
Do not start M1–F1 until that phase is `active` on the workboard.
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
| **M3** | Explicit fetch/push; `auth-git2`; live local FileMonitor refresh; SECURITY network rewrite | Silent fetch on open/timer/monitor; app-side secret store; vendored libgit2 |
| **F1** | Optional Nautilus action on worktrees; gitdir→worktree; in-app worktree picker | `MimeType=inode/directory`; `mimeapps.list`; `.git` directory as Files default; Restore Session |

---

## 4. Master order of operations

```text
foundations-v1 P3 → P4 → P5     [complete]
        │
        ▼
M0 Mode shell                    [shipped]
   → HeaderBar icons: Changes | History | Conflicts; only History is live
        │
        ▼
Home recents (5)                 [shipped]
   → Empty History StatusPage lists up to five GSettings paths; not Restore Session
        │
        ▼
M1 Changes (local commit)        [shipped `3c69137`]
   → status + stage + confirmed commit; fixture repo
        │
        ├──────────────────► M2 Conflicts (local merge)  [shipped `55ed57d`]
        │                      → conflict fixture; GtkSourceView; no hooks
        │
        ▼
M3 Fetch / push + live refresh   [shipped `3741190`]
   → explicit action; auth-git2; local FileMonitor; no silent network
        │
        ▼
F1 Files / discovery             [optional package]
   → Nautilus on a worktree; gitdir→worktree; in-app repo picker; core desktop does not own inode/directory
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **M0** | Shell | Chrome before features so History does not regress | Three icon buttons; History unchanged; other modes are honest empty states |
| **Home** | Recents | Empty launch needs replay without Restore Session | StatusPage lists ≤5 existing paths; store cap 10; no auto-open |
| **M1** | Local writes | Commit before push; trust boundary first | Fixture: modified file → stage → commit; `git log` / git2 walk matches; no sockets |
| **M2** | Conflicts | Needs index writes from M1 doctrine | Fixture merge conflict resolves; no hook execution |
| **M3** | Network + live UI | Needs commits to push; SECURITY same change set | Explicit push/fetch; live local refresh; no credential store in-app |
| **F1** | Files / discovery | Needs a shipped `.desktop` (P5) | Right-click worktree opens **History**; gitdir args open the worktree; in-app picker finds worktrees; Nautilus remains default for folders |

Board policy: **do not implement M1–F1** until that phase is `active`. Those Do lists are contracts, not a start signal.

### Active phase brief

**M0, home recents, and M1–M3 shipped.** Next is **F1** (`open`, not `active`). Do not start Files discovery in this change set.

### M0 — Mode shell *(shipped)*

**Do:** window HeaderBar cluster of three toggles (Changes, History, Conflicts); `AdwViewStack`; History shows the existing split; other modes `AdwStatusPage` (“not in this version” until M1/M2). Keep P3 path/recents widgets. Symbolic icons + tooltips.

**Do not:** menus; unlabeled icons only; hide History; start M1 code in the same commit unless the board bundles it (default: do not bundle).

**QA:** existing History fixture still lists commits; Domain B/A; no new git writes.

### Home recents *(shipped)*

**Do:** empty History StatusPage lists up to **five** recent repository paths (basename + `display_path`) from the P3 GSettings store (`recent-repositories`, cap 10). Same `win.open-repository-path` replay as the primary menu. Skip missing directories on display. Refresh after a successful Open.

**Do not:** auto-open the last repo (Restore Session); store contents, diffs, or credentials; change the store cap; implement F1 MIME or Nautilus in this slice.

**QA:** `HOME_CAP` + `visible_home_paths` tests; Domain B/A; SECURITY recents row still paths only.

### M1 — Changes *(shipped `3c69137`)*

Complete ordered tracker: **[m1.md](./m1.md)** (M1-0 … M1-12).

**Do:** working-tree status list; whole-file stage/unstage; commit message + **confirm**; git2 index + commit on the current local branch; [SECURITY.md](../../../SECURITY.md) writes in the same change set.

**Do not:** push; amend; run hooks/filters; enable `https`/`ssh`; hunk staging; Conflicts editor; F1.

**QA (contracts, same change set):** temp git2 repo; one modified file; after commit, walk tip matches subject; refusals (empty message, nothing staged, detached, missing signature, conflicted index). Domain B/A.

### M2 — Conflicts *(shipped `55ed57d`)*

Complete ordered tracker: **[m2.md](./m2.md)** (M2-0 … M2-12).

**Do:** list index/worktree merge-conflict paths; Ours / Theirs / Result in GtkSourceView (untrusted text); confirmed worktree write + `add_frombuffer` + `conflict_remove`; when `MERGE_HEAD` exists, Changes commit uses two parents. [SECURITY.md](../../../SECURITY.md) writes in the same change set.

**Do not:** mergetool from the repo; WebKit; silent `checkout --ours/--theirs`; auto-commit; rebase/cherry-pick sequencer; abort-merge; F1.

**QA (contracts, same change set):** two-file merge fixture; after both resolutions `index.has_conflicts()` is false; merge commit has two parents. Domain B/A.

### M3 — Fetch / push *(shipped `3741190`)*

Complete ordered tracker: **[m3.md](./m3.md)** (M3-0 … M3-13).

**Do:** HeaderBar Fetch and Push (explicit); `auth-git2`; git2 `https`/`ssh` without vendoring; **live local refresh** (`GFileMonitor` on `.git` + Changes idle status) with **no sockets**; rewrite [SECURITY.md](../../../SECURITY.md) Network + Secrets in the same change set.

**Do not:** fetch on open, on a timer, or from FileMonitor; app-side password store; force push; pull/auto-merge; `vendored-libgit2`.

**QA:** `file://` fetch/push fixtures (no TCP); Domain B/A; `cargo audit` names git2 features.

### F1 — GNOME Files / worktree discovery *(not active)*

**Do:**

1. Optional `git-manager-nautilus` (or a `nautilus-python` script) offering **Open in Git Manager** when `<folder>/.git` exists **or** the folder is a gitdir (then open the worktree). Map the new path in `kit/RULES.md` if a package appears. `desktop-file-validate` on any new `.desktop`.
2. Resolve launch arguments: if the path is a `.git` directory or a `.git` gitdir *file*, open the **worktree**. Do not execute gitdir contents.
3. In-app Open as a **discovery** tool: treat a Git worktree as the compatible target (folder with `.git`, or gitdir resolved to worktree). v1 `select_folder` may stay until this phase; F1 may add a repo-aware picker. After a repo is chosen, History opens as today.

**Do not:** `MimeType=inode/directory` on the core desktop file; ship `mimeapps.list`; show hidden `.git` **directories** as the Files default target; Depends `nautilus` on the core `.deb`; Restore Session auto-open; invent a world-writable MIME type without owning `/usr/share/mime/packages/`.

**QA:** document a manual Files probe (not Domain A/B). Core `.desktop` still has no `inode/directory`. Fixture: gitdir file and `.git` directory args both open the worktree.

---

## 5. Verification

Do not invent gates that are not in [RULES — Verification](../../../kit/RULES.md#verification-before-ship).

| Phase | Declared gates / checks |
|-------|-------------------------|
| **M0** | Domain B/A; History fixture still passes; no git write assertions needed |
| **Home** | Domain B/A; `HOME_CAP` / `visible_home_paths` tests; recents still paths only |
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
| **Home** | `CHANGELOG.md` · PLAN-CONCEPT · gschema recents description · `git-mgr(1)` |
| **M1** | `SECURITY.md` writes · `CHANGELOG.md` · README use case |
| **M2** | `SECURITY.md` if merge wording · `CHANGELOG.md` |
| **M3** | `SECURITY.md` network + secrets · `CHANGELOG.md` |
| **F1** | `kit/RULES.md` map if a new package · desktop/metainfo · `CHANGELOG.md` |

---

## 7. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Starting M1 during M0 | Workboard keeps M1 **`open`** until explicitly `active` |
| Empty Changes/Conflicts looking like broken History | StatusPage copy names the future mode; History remains default |
| `inode/directory` hijacks Files | F1 deny; P5 deny; no `mimeapps.list` |
| Hidden `.git` directory as the Files target | Open worktree; extension matches worktree folders; gitdir *file* may resolve in F1 |
| Restore Session vs home recents | Home lists five paths; never auto-open last repo |
| Write ops without SECURITY | Same-change-set rule on M1/M3 |
| Nautilus C/Python as undeclared inventory | F1 either stays a script documented as optional or declares the language in RULES the same change set |
| Push in M1 | Push is M3 only |

Rollback: revert the phase commit; leave this program `deferred`/`active` as the board says. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.8.0 | M3 Fetch/Push + live local refresh shipped `3741190` (2026-08-26) |
| 1.7.0 | M3 complete Progress Tracker in [m3.md](./m3.md) including live local refresh; M3 still `open` (2026-08-26) |
| 1.6.0 | M2 Conflicts shipped `55ed57d` (2026-08-26) |
| 1.5.0 | M2 complete Progress Tracker in [m2.md](./m2.md); M2 still `open` (2026-08-26) |
| 1.4.0 | M1 Changes shipped `3c69137` (2026-08-26) |
| 1.3.0 | M1 complete Progress Tracker in [m1.md](./m1.md); M1 still `open` (2026-08-26) |
| 1.2.0 | Home recents (5) shipped; F1 expanded to worktree discovery / gitdir hyperlink (2026-08-26) |
| 1.1.0 | Program `active`; M0 mode shell shipped (2026-08-26) |
| 1.0.0 | Evaluation of three-mode product + Files launch; deferred until foundations-v1 P5 (2026-08-26) |
