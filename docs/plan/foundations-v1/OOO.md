---
title: "foundations-v1 — order of operations"
description: Goals, constraints, phased OOO, verification, QA contracts, and risks for the first Git Manager implementation program.
version: "1.0.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/verification-and-ops.md
last_updated: "2026-08-26"
---

# Foundations v1 — order of operations

Phased execution for the first implementation program. Live status lives on the [workboard](../../WORKBOARD.md); this annex is not a second board.

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Architecture:** [PLAN-CONCEPT.md](../../concept/PLAN-CONCEPT.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)  
**Policy:** [kit/rules/workboard.md](../../../kit/rules/workboard.md)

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

| ID | Goal |
|----|------|
| G1 | Empty native Adw window on Debian 13 from the GNOME wrapper copy-out |
| G2 | Open a **local** Git repo and list commits (read-only) |
| G3 | Preview commit message and unified diff in GtkSourceView |
| G4 | HeaderBar shows repo path and branch; recents store **paths** only |
| G5 | Uninstalled run recipe writes tracked pre/post certification pairs |
| G6 | Vendor `.deb` with desktop/metainfo/man page (Policy when producing the `.deb`) |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Fetch / push / pull / `auth-git2` | [SECURITY.md](../../../SECURITY.md) — later program |
| Commit, merge, silent checkout | Browse is read-only; Restore is a confirmed one-branch move (hard reset only if HEAD) |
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

Facts that **bound** the OOO (current architecture, not a wish list).

| Fact | Implication for the OOO |
|------|-------------------------|
| Wrapper is the shell | P0 copies [gnome-app-wrapper/tree/](../../gnome-app-wrapper/tree/) to product root; GTK 0.11 / libadwaita 0.9 from the wrapper, **not** the stale 0.9/0.7 example in PLAN-CONCEPT |
| Dummy identity `io.example.App` | P0 must replace all four lockstep strings |
| Application ID not locked yet | Working ID allowed; record in README + SECURITY same change set; never `org.gnome.*` |
| v1 local-only | P1 git2 without `https`/`ssh` crate features |
| Empty language inventory | P0 first `Cargo.toml` **is** the inventory event |
| Certification operator guide exists | Pair generation waits for compile recipes (P4) |
| No MIME type for “git history” | P5 is desktop launch + man + `.deb`, not a document handler |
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
| **P0** | Wrapper copy-out, lockstep IDs, empty Adw window, Rust inventory + fmt/clippy/audit | git2, SourceView, network, packaging polish, compiling `docs/` tree |
| **P1** | Local `git2::Repository`, commit walk, list UI, fixture repo tests | Preview, write ops, hooks, `https`/`ssh` features, `auth-git2` |
| **P2** | GtkSourceView, commit message, unified diff, language spec for diff | WebKit, HTML render, fetch |
| **P2b** | Accordion commit list; per-file before/after SourceView split | WebKit, HTML, whole-commit unified as the main split |
| **P3** | HeaderBar path/branch, XDG recents (paths) | Storing file contents or credentials in GSettings |
| **P4** | `certify.py` + wire `run-dev.sh`; track pre/post pair | Inventing certificate files by hand; product binary reading `certification/` |
| **P5** | metainfo, man page, `packaging/debian/` `.deb`, lintian | Feature creep; `org.gnome.*`; NEW upload |

---

## 3. Master order of operations

```text
P0 Identity and empty shell
   → meson compile && git-mgr shows an Adw window with lockstep app ID
        │
        ▼
P1 Local history list
   → open a fixture git repo; list commits; no sockets; no writes
        │
        ▼
P2 Preview pane
   → selection shows message + unified diff in GtkSourceView
        │
        ▼
P2b File split layout
   → one-line accordion commits; file before/after SourceViews
        │
        ▼
P3 Chrome and recents
   → HeaderBar path/branch; recents are XDG paths only
        │
        ▼
P4 Uninstalled certify
   → run-dev.sh writes tracked last_certification.pre.* then last_certification.*
        │
        ▼
P5 Desktop ship
   → vendor .deb installs; desktop-file-validate; lintian on the .deb
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Scaffold | IDs and build graph before Git | Window runs; About shows lockstep ID; Rust inventory declared |
| **P1** | History | Cannot preview what you cannot list | Fixture repo lists commits; `git2` has no https/ssh features |
| **P2** | Preview | Needs a selected commit from P1 | Message + diff API; no WebKit |
| **P2b** | Layout | Operator: split is per-file before/after, not list vs unified | Accordion + file sides; P3 still path/branch |
| **P3** | Session | Needs a real open-repo path from P1 | Recents replay a path; no secrets in GSettings |
| **P4** | Attest | Needs a compile recipe from P0 | Tracked pre/post pair; `OverallPass`; logs gitignored |
| **P5** | Ship | Needs ID from P0 and a window that works | `apt install` local `.deb`; man page present |

Board policy defers **implementation coding** until a phase is `active`. This annex is the **program’s comprehensive OOO**: later-phase Do lists are **program contracts (not yet active)** — not a license to start those phases.

### Active phase brief

Live status is on the [workboard](../../WORKBOARD.md). **P0–P2b shipped.** **P3 is `active`.** P4–P5 stay `open`.

### P0 — Identity and empty shell *(shipped)*

**Do**

- Copy `docs/gnome-app-wrapper/tree/` to the **product root** (Meson, Cargo workspace, `crates/app`, `data/`, `build-aux/`). Do not compile the tree under `docs/`.
- Replace dummy identity everywhere (`io.example`, `example-app`, `Example App`). Keep **four strings equal**: application ID, GSettings schema id, desktop `Icon`, icon filename.
- Working ID (replace when a real GitHub/GitLab owner exists): **`io.github.gitmanager.GitManager`**. Project: **`git-manager`**. CLI binary: **`git-mgr`**. Display name: **Git Manager**. GSettings path: `/io/github/gitmanager/GitManager/`. Never `org.gnome.*`.
- Record those four strings in root `README.md` and a one-line note in `SECURITY.md` (XDG/GSettings still hold no secrets).
- `AdwApplication` + `AdwApplicationWindow` + `AdwToolbarView`; About dialog shows display name + application ID.
- Placeholder hicolor icons (replace later; do not ship as final art).
- **Same change set as first product `Cargo.toml`:** add the **Rust** row to [language surface inventory](../../../kit/RULES.md#language-surface-inventory); copy `kit/configs/rustfmt.toml` and `clippy.toml` to the product path; set rustfmt `edition` **2021**; fill Domain B + Domain A in the RULES verify overlay ([Rust style gate](../../../kit/rules/authoring-and-style.md#rust-style-gate-rustfmt--clippy)).
- Leave GtkSourceView and `git2` **out** of P0 crate deps.

**Do not**

- Open a Git repository.
- Construct GtkSourceView or WebKit.
- Enable `git2` network features or add `auth-git2`.
- Put product code under `kit/` or `docs/`.
- Hand-write `last_certification.*`.

**QA (P0)**

- After inventory: `cargo fmt --check`; kit clippy; `cargo audit` (declared Domain B/A).
- Phase smoke: `meson setup` / `meson compile` (or wrapper `run-dev.sh`); window appears. **Not** Domain A/B.
- No coverage threshold until one is declared in RULES.

### P1 — Local git2 open + commit list *(shipped)*

**Do:** local `git2::Repository::open`; walk commits into a list (GtkListView/ListBox); error toast on non-repo; **in-tree git fixture** for the walk (qa-rules: fixture is a contract, same change set).  
**Do not:** fetch, credentials, hooks, write, `https`/`ssh` features.  
**QA:** Domain B/A as declared; phase smoke = list matches `git log` on the fixture (test or documented probe). `cargo test` stays phase smoke unless later declared.

### P2 — GtkSourceView preview *(shipped)*

**Do:** on selection, show commit message and unified diff in `sourceview5`; treat text as untrusted data.  
**Do not:** WebKit, HTML, auto-open URLs as an in-app browser.  
**QA:** fixture commit produces a stable diff string (contract). Domain B/A.

### P2b — Accordion + per-file before/after *(shipped)*

**Do:** one-line commit summaries; expanding a commit (AdwExpanderRow, system animation) lists changed files then the message in monospace on an isolated background; selecting a file shows **before | after** GtkSourceViews. Treat text as untrusted data.  
**Do not:** WebKit; use the main split for whole-commit unified diff; start P3 chrome.  
**QA:** fixture `note.txt` two→three has one file and matching before/after text. Domain B/A.

### P3 — Chrome and recents *(active)*

**Do:** HeaderBar repo path + branch; recents in XDG as **paths only**.  
**Do not:** store file contents, diffs, or credentials.  
**QA:** SECURITY recents row still true.

### P4 — Certification recipes *(not active)*

**Do:** harness (typical `build-aux/certify.py`) from `run-dev.sh`; pre Domain A/B; post declared hardening; track pair; gitignore `logs/` only.  
**Do not:** invent certificates by hand; make the binary read `certification/`.  
**QA:** `OverallPass`; pair staged; `logs/` not staged ([certification/README.md](../../../certification/README.md)).

### P5 — Desktop ship *(not active)*

**Do:** metainfo, man page, `packaging/debian/` vendor `.deb`; `desktop-file-validate`; host `lintian` when producing the `.deb`. Daily tests stay **uninstalled**.  
**Do not:** NEW upload; `org.gnome.*`; treat `data/` as FHS.  
**QA:** packaging README Policy gates; Domain A for the recipe remains `cargo audit`.

---

## 4. Verification

Do not invent gates that are not in [RULES — Verification](../../../kit/RULES.md#verification-before-ship) / inventory.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0 (until first crate)** | [Author checklist](../../../kit/MARKDOWN-STANDARD.md#author-checklist) |
| **P0 (with crates)** | `cargo fmt --check`; kit clippy; `cargo audit`; meson/window smoke (not Domain A/B) |
| **P1–P3** | Declared Domain B/A; phase fixture/probe as named in that phase brief |
| **P4** | Domain B/A + tracked pre/post pair; do not stage `logs/` |
| **P5** | Domain B/A; `desktop-file-validate`; `lintian` on `.deb` (packaging, not Domain A/B) |
| **Every phase** | [SECURITY.md](../../../SECURITY.md) still matches (local-only, no credential store; Restore is confirmed) |
| **Tests / fixtures** | Same change set as the behavior they pin (qa-rules). No coverage number until RULES declares one |

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **P0** | `kit/RULES.md` inventory + verify · `README.md` identity · `SECURITY.md` (XDG/ID note) · `CHANGELOG.md` |
| **P1** | `SECURITY.md` if Git surface wording changes · `CHANGELOG.md` · fixture path on authority map |
| **P2** | `CHANGELOG.md` · PLAN-CONCEPT if preview contract hardens |
| **P2b** | `CHANGELOG.md` · PLAN-CONCEPT layout · `SECURITY.md` if preview wording changes |
| **P3** | `SECURITY.md` recents · `CHANGELOG.md` |
| **P4** | `certification/README.md` (recipes exist) · `CHANGELOG.md` |
| **P5** | packaging README · `README.md` install · `CHANGELOG.md` · lockstep versions |

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Inventing `org.gnome.GitManager` | Working ID `io.github.gitmanager.GitManager`; deny `org.gnome.*` |
| `git2` default features pull HTTPS | Explicit crate features in P1; no `https`/`ssh` this program |
| Compiling the wrapper under `docs/` | P0 copy-out first; deny in-place `docs/` builds |
| Silent network from libgit2 remotes | Do not call fetch/push; no `auth-git2`; SECURITY verify row |
| Executing hooks via libgit2 | Walk commits with read APIs only; no checkout/merge |
| Declaring Rust gates without crates | Inventory in the **same** change set as first `Cargo.toml` |
| Hand-written certificates | P4 harness only; P0–P3 must not invent `last_certification.*` |
| Coverage number invented in chat | None until RULES inventory/verify declares it |

Rollback: revert the phase commit; board row stays `open`/`active` as appropriate. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Initial comprehensive OOO from PLAN-CONCEPT + SECURITY + wrapper; P2 shipped 2026-08-26; P3 active |
