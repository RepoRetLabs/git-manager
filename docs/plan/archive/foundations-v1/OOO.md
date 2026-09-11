---
title: "foundations-v1 — order of operations"
description: Goals, constraints, phased OOO, verification, QA contracts, and risks for the first Git Manager implementation program.
version: "1.5.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ./preview-hunk-separators.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/verification-and-ops.md
last_updated: "2026-09-04"
---

# Foundations v1 — order of operations

Phased execution for the first implementation program. Live status lives on the [workboard](../../WORKBOARD.md); this annex is not a second board.

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)  
**Shipped sidecar:** [preview-hunk-separators.md](./preview-hunk-separators.md) (do not execute)

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Constraint map](#2-constraint-map)
3. [Master order of operations](#3-master-order-of-operations)
4. [Verification](#4-verification)
5. [Docs and CHANGELOG on ship](#5-docs-and-changelog-on-ship)
6. [Risks and rollback](#6-risks-and-rollback)
7. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal | Status |
|----|------|--------|
| G1 | Empty native Adw window on Debian 13 from the GNOME wrapper copy-out | shipped (`bcef55e`) |
| G2 | Open a **local** Git repo and list commits (read-only) | shipped (`9bcc4c7`) |
| G3 | Preview commit message and unified diff in GtkSourceView | shipped (`c49aef8`); per-file before/after is P2b (`05d6edb`) |
| G4 | HeaderBar shows repo path; recents store **paths** only | shipped (`2172223`). Branch dropdown + View all `236f7c2` `3eb1a31` |
| G5 | Uninstalled run recipe writes tracked pre/post certification pairs | shipped (`4895688`) |
| G6 | Vendor `.deb` with desktop/metainfo/man page (Policy when producing the `.deb`) | shipped (`1f7150b`) |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Fetch / push / pull / `auth-git2` | [SECURITY.md](../../../SECURITY.md) — later program ([modes-v2](../archive/modes-v2/OOO.md) M3) |
| Commit, merge, silent checkout | Browse is read-only; Restore is a confirmed one-branch move (hard reset only if HEAD) |
| Three-mode switcher (Changes / History / Conflicts) | [modes-v2](../archive/modes-v2/OOO.md) after P5 |
| Nautilus / `.git` MIME as default folder handler | [modes-v2](../archive/modes-v2/OOO.md) F1; P5 must not set `MimeType=inode/directory` |
| Execute hooks, smudge/clean, `.git/` scripts | Untrusted repo is data |
| WebKit / Electron / Tauri / GTK 3 | GtkSourceView only |
| `org.gnome.*` application ID | Not official GNOME core |
| Compile `docs/gnome-app-wrapper/tree/` in place | Copy-out to product root |
| Product code under `kit/` or `docs/` | Authority map |
| Flathub / GNOME Circle | Not this program |
| GitHub CLI as auth | Not v1 |
| `git2` `https`/`ssh` features | Would open a network surface |

### Invariants (hard)

```text
SECURITY.md v1: current user; local-only; no app credential store; Restore is confirmed and one-branch.
Do not construct WebKit. Diffs and messages render in GtkSourceView.
Application ID, GSettings schema, desktop file, and icon name stay in lockstep.
Do not enable git2 network features (https/ssh) in this program.
Do not declare Rust Domain A/B until the first product Cargo.toml exists;
  then add inventory + rustfmt/clippy/cargo audit in the same change set.
Tests and fixtures that a phase ships are contracts (qa-rules): update them
  in the same change set as the behavior they pin.
Product crates live at repo root (crates/), never under kit/ or docs/.
Link distro libgit2 / GTK. No vendored TLS.
```

---

## 2. Constraint map

Facts that **bound** the OOO (as-built architecture, not a wish list).

| Fact | Implication for the OOO |
|------|-------------------------|
| Wrapper copied at P0 | Product lives at repo root; GTK 0.11 / libadwaita 0.9 from the wrapper, **not** the stale 0.9/0.7 example in PLAN-CONCEPT. Do not copy-out again. |
| Lockstep identity shipped | `io.github.gitmanager.GitManager` / `git-manager` / `git-mgr` / GSettings `/io/github/gitmanager/GitManager/`. Never `org.gnome.*`. |
| v1 local-only | `git2` without `https`/`ssh` crate features (P1) |
| Rust inventory declared | Domain B `cargo fmt --check` + kit clippy; Domain A `cargo audit` |
| Certification operator guide + harness | `build-aux/certify.py`; `run-dev.sh` runs `--pre` / compile / `--post`. Do not invent the pair by hand |
| `run-dev.sh` exists from P0 | P4 wired certify around compile; `--no-build` still launch-only |
| Metainfo `.in` is a wrapper stub | P5 still owns real summary, man page, vendor `.deb` |
| No MIME type for “git history” | P5 is desktop launch + man + `.deb`, not a document handler. Do **not** add `MimeType=inode/directory` (hijacks GNOME Files). Folder args already work via `%F` |
| Three-mode product is deferred | [modes-v2](../archive/modes-v2/OOO.md); do not land switcher, staging, or Files plugins in P3–P5 |
| PATH uniqueness (Debian Policy 10.1) | Binary name must not clash with `/usr/bin` / `/usr/sbin` |

**Surfaces this program may touch:**

| Surface | Paths (from authority map) |
|---------|----------------------------|
| Product crates | `crates/app/` (crate `git-manager`, CLI `git-mgr`) — **never** under `kit/` or `docs/` |
| Meson / data | `meson.build` · `data/` · `build-aux/` |
| Kit overlay (P0 crates) | `kit/RULES.md` inventory + verify; copy `kit/configs/rustfmt.toml` + `clippy.toml` to product root |
| Trust | [SECURITY.md](../../../SECURITY.md) |
| Certification | [certification/README.md](../../../certification/README.md) |
| Packaging | `packaging/debian/` (not repo-root `debian/`) |
| Landing / history | `README.md` · `CHANGELOG.md` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** *(shipped)* | — | Do not re-instantiate the wrapper or re-declare inventory |
| **P1** *(shipped)* | — | Do not re-walk history as a new phase |
| **P2** *(shipped)* | — | WebKit, HTML render, fetch |
| **P2b** *(shipped)* | Follow-on preview polish only if the user asks | WebKit; whole-commit unified as the main split; re-run accordion/split as P2b |
| **P3** *(shipped)* | — | Re-doing path/recents/branch chrome; storing file contents or credentials; **mode switcher** |
| **P4** *(shipped)* | — | Inventing certificate files by hand; product binary reading `certification/`; treating `--no-build` as a certify skip that still must not invent the pair |
| **P5** *(shipped)* | — | `org.gnome.*`; NEW upload; `MimeType=inode/directory`; `mimeapps.list`; Nautilus extension |

---

## 3. Master order of operations

```text
P0 Identity and empty shell          [done bcef55e]
   → meson compile && git-mgr shows an Adw window with lockstep app ID
        │
        ▼
P1 Local history list                [done 9bcc4c7]
   → open a fixture git repo; list commits; no sockets; no writes
        │
        ▼
P2 Preview pane                      [done c49aef8]
   → selection shows message + unified diff in GtkSourceView
        │
        ▼
P2b File split layout                [done 05d6edb]
   → one-line accordion commits; file before/after SourceViews
        │
        ▼
P3 Chrome and recents                [done — path + recents]
   → HeaderBar repo path; recents are GSettings paths only
        │
        ▼
P4 Uninstalled certify               [done]
   → run-dev.sh writes tracked last_certification.pre.* then last_certification.*
        │
        ▼
P5 Desktop ship                      [done]
   → vendor .deb installs; desktop-file-validate; lintian on the .deb
```

| Phase | Theme | Status | Exit criterion |
|-------|--------|--------|----------------|
| **P0** | Scaffold | `done` `bcef55e` | Window runs; About shows lockstep ID; Rust inventory declared |
| **P1** | History | `done` `9bcc4c7` | Fixture repo lists commits; `git2` has no https/ssh features |
| **P2** | Preview | `done` `c49aef8` | Message + diff API; no WebKit |
| **P2b** | Layout | `done` `05d6edb` | Accordion + file sides |
| **P3** | Session | `done` `2172223` | Recents replay a path; HeaderBar shows the open path; no secrets in GSettings |
| **P4** | Attest | `done` `4895688` | Tracked pre/post pair; `OverallPass`; logs gitignored |
| **P5** | Ship | `done` `1f7150b` | `apt install` local `.deb`; man page present |

Board policy defers **implementation coding** until a phase is `active`. Later-phase Do lists (P4–P5) are **program contracts (not yet active)** — not a license to start those phases. **Do not re-execute shipped phases.**

### Active phase brief

Live status is on the [workboard](../../WORKBOARD.md).

**P0–P5 shipped.** Program complete. Do not start [modes-v2](../archive/modes-v2/OOO.md) unless the board marks it `active`.

Already shipped **under P3** — do not redo: Git History branch dropdown (`236f7c2`), View all + lanes (`3eb1a31`), Restore one-branch scope (`9909dae`), HeaderBar repo path, recents paths only.

P5 stays `open`. Line-change-only hunk rules + one gutter are shipped archaeology ([preview-hunk-separators.md](./preview-hunk-separators.md)) — do not execute that OOO.

Three-mode shell, staging/commit/push, Conflicts, and GNOME Files integration are **[modes-v2](../archive/modes-v2/OOO.md)** (`deferred`). **Do not start them in P3–P5.**

### P0 — Identity and empty shell *(shipped `bcef55e`)*

Copy-out of `docs/gnome-app-wrapper/tree/` to product root; lockstep ID `io.github.gitmanager.GitManager`; CLI `git-mgr`; Rust inventory + Domain B/A. **Do not re-run.**

### P1 — Local git2 open + commit list *(shipped `9bcc4c7`)*

Local `git2::Repository::open`; commit list; in-tree walk fixture; no `https`/`ssh`. **Do not re-run.**

### P2 — GtkSourceView preview *(shipped `c49aef8`)*

Commit message and unified diff in `sourceview5`; untrusted text; no WebKit. **Do not re-run.**

### P2b — Accordion + per-file before/after *(shipped `05d6edb`)*

One-line `AdwExpanderRow`s; file before/after SourceViews; fixture `note.txt` two→three. Follow-on polish (50/50 split, line-change-only hide-in-place, hunk paint, custom gutter) is **in tree** — not remaining P3. **Do not re-run P2b as a phase.**

### P3 — Chrome and recents *(shipped)*

**Shipped (do not redo)**

| Item | SHA |
|------|-----|
| Git History title + F9 toggle | `5311a46` |
| Local branch dropdown on the History header | `236f7c2` |
| Default `main`/`master`; View all + side-branch lanes | `3eb1a31` |
| Restore moves only the selected local branch | `9909dae` |
| Window HeaderBar repo path; window title stays Git Manager | `2172223` |
| Recents: GSettings paths only; menu replay | `2172223` |

**Do not**

- Store file contents, diffs, or credentials in recents.
- Re-implement branch dropdown, View all, path, or Restore scoping.
- Add Changes / History / Conflicts mode buttons (modes-v2 M0).
- Start P4 certification recipes.

**QA:** [SECURITY.md](../../../SECURITY.md) recents row: paths only; no secrets.

### P4 — Certification recipes *(shipped)*

**Do (as-built):** `build-aux/certify.py --pre` then meson compile then `--post` from `run-dev.sh`. Track `last_certification.pre.*` and `last_certification.*`. `--no-build` skips certify.

**Do not:** invent certificates by hand; make the binary read `certification/`; re-declare Python as a product inventory surface for this helper; start P5.

**QA:** `OverallPass`; pair staged; `logs/` not staged ([certification/README.md](../../../certification/README.md)).

### P5 — Desktop ship *(shipped)*

**Do (as-built):** honest metainfo/desktop; `git-mgr(1)`; `packaging/debian/build-deb.sh`; `desktop-file-validate`; host lintian on the `.deb`. Daily tests stay uninstalled. `Exec` `%F`. No `MimeType`.

**Do not:** NEW upload; `org.gnome.*`; treat `data/` as FHS; `MimeType=inode/directory`; `mimeapps.list`; Nautilus plugin (modes-v2 F1).

**QA:** packaging README; Domain A remains `cargo audit`. `.deb` is gitignored.

---

## 4. Verification

Do not invent gates that are not in [RULES — Verification](../../../kit/RULES.md#verification-before-ship) / inventory.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0–P2b** *(shipped)* | Already ran Domain B/A at ship; do not re-open as a phase |
| **P3** | Declared Domain B/A; SECURITY recents row after recents ship |
| **P4** | Domain B/A + tracked pre/post pair; do not stage `logs/` |
| **P5** | Domain B/A; `desktop-file-validate`; `lintian` on `.deb` (packaging, not Domain A/B) |
| **Every phase** | [SECURITY.md](../../../SECURITY.md) still matches (local-only, no credential store; Restore is confirmed) |
| **Tests / fixtures** | Same change set as the behavior they pin (qa-rules). No coverage number until RULES declares one |

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **P0–P3** | Shipped |
| **P4** | `certification/README.md` (recipes exist) · `CHANGELOG.md` · `kit/RULES.md` verify overlay |
| **P0–P5** | Shipped |

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Re-doing shipped P0–P2b or P3 branch chrome | Remaining P3 is path + recents only; shipped table above |
| Folding modes-v2 into P3–P5 | Switcher / staging / Files plugin stay [modes-v2](../archive/modes-v2/OOO.md) |
| Re-executing hunk-separator S0–S4 | Sidecar is shipped; no overlays; no dual gutters |
| Inventing `org.gnome.GitManager` | Working ID `io.github.gitmanager.GitManager`; deny `org.gnome.*` |
| `git2` default features pull HTTPS | Explicit crate features in P1 (shipped); no `https`/`ssh` this program |
| Silent network from libgit2 remotes | Do not call fetch/push; no `auth-git2`; SECURITY verify row |
| Executing hooks via libgit2 | Walk commits with read APIs only; no checkout/merge |
| Hand-written certificates | Only `build-aux/certify.py` writes `last_certification.*` |
| Coverage number invented in chat | None until RULES inventory/verify declares it |

Rollback: revert the phase commit; board row stays `open`/`active` as appropriate. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.5.1 | YAML `status` `done` → `current` (closed status set) (2026-09-04) |
| 1.5.0 | P5 man page, metainfo/desktop, vendor `.deb` recipe; program complete (2026-08-26) |
| 1.4.0 | P4 certify harness + tracked pair shipped; P5 not started (2026-08-26) |
| 1.3.0 | P3 HeaderBar path + recents paths-only shipped; P4 not started (2026-08-26) |
| 1.2.0 | Fence P3–P5 against three-mode shell, write ops, and Files `inode/directory`; point at deferred [modes-v2](../archive/modes-v2/OOO.md) (2026-08-26) |
| 1.1.0 | Remaining P3 is HeaderBar path + XDG recents; branch/View all and P0–P2b are shipped records, not todos (2026-08-26) |
| 1.0.0 | Initial comprehensive OOO from PLAN-CONCEPT + SECURITY + wrapper; P2 shipped 2026-08-26; P3 active |
