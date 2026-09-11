---
title: "org-v1 — order of operations"
description: Owns goals, src/ placement law (category / segment-noun / module-noun / verb-as-function), retained 2026-09-10 evaluation findings, and the phased OOO to reorganize Git Manager. Open while org-v1 is the workboard primary.
version: "1.2.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/files.md
  - ../../../kit/rules/architecture.md
  - ../../../kit/rules/contracts.md
last_updated: "2026-09-11"
---

# org-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Placement:** [files.md](../../../kit/rules/files.md) · [architecture.md](../../../kit/rules/architecture.md)  
**Contracts:** [contracts.md](../../../kit/rules/contracts.md)  
**Predecessor:** [nav-v1](../archive/nav-v1/OOO.md) (S1 `8154e3f`).

This program keeps the 2026-09-10 evaluation and adds the intended **`src/` home** plus **segment / noun / verb** discovery. It does not start a second product feature.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Retained evaluation](#2-retained-evaluation)
3. [Placement law (category / noun / verb)](#3-placement-law-category--noun--verb)
4. [Proposed `src/` tree](#4-proposed-src-tree)
5. [Constraint map](#5-constraint-map)
6. [Master order of operations](#6-master-order-of-operations)
7. [Active phase brief](#7-active-phase-brief)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#11-document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | **Programming source lives under repo-root `src/`.** Rust product, Nautilus extension source, and developer/build helper scripts (today `build-aux/`) move there. Not `crates/`, not `extensions/`, not `docs/`. |
| G2 | **Discovery shape** under `src/`: kit **category** (Language/source) → **segment noun** → **module noun** → **verb as function** (procedure scripts may use verb filenames only under `src/build/`). |
| G3 | Encode that home in **kit law** (`files.md` + `architecture.md` + examples) so it is enforceable, then apply it here. Greenfield Must; historical `crates/` is not a failed complete for other adopters. |
| G4 | Split oversized modules (`window.rs` ~12.7k, then `git.rs` / `github.rs` / `editor.rs` / `markdown.rs`) into noun leaves **after** the mechanical move. |
| G5 | One canonical owner for GUI/CLI verbs (`CLI-GUIDE.md`); landing, SECURITY, PLAN-CONCEPT, and `git-mgr.1` cite it instead of reprinting. |
| G6 | Honest versioning: stop appending every ship to `### [0.1.0] - 2026-08-25`. New work gets a new dated section. |
| G7 | Honest workboard: one primary, SHA on `done`, annexes archived, board under ~200 lines, no annex catalog on the RULES map. |
| G8 | Fill a **continuity overlay** before splitting protected surfaces. Fill a thin **architecture overlay** for this app (one GTK process, `src/` segments, Python Nautilus as a separate package). |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| New GitHub/Git product features | Organization only |
| Enable Agent Instruct / root `PLAN.md` | Bare adopt stays |
| `FILE-CATALOG.md` | Optional; directory README is the catalog |
| Universe backfill of historical folder READMEs | Forward-only ([files.md](../../../kit/rules/files.md)) |
| Moving `kit/`, `data/`, `docs/`, or Debian **metadata** into `src/` | Wrong category |
| Sentence-paths (`src/git/history/walk/do_commit.rs`) | files.md Must not |
| Verb-named Rust/Python **modules** | Noun module; verb function |
| Making `cargo test` Domain A/B | Keep as a **non-A/B** verify row |
| Rewrite published git history or the dated `0.1.0` CHANGELOG heading | New version sections only |
| Full-file rewrite of `window.rs` as one paste | Surgical split (G4, G8) |
| Compiling `docs/gnome-app-wrapper/tree/` as this product | P7 retires or pointer-only |
| WebKit / Electron / vendored libgit2 | Unchanged invariants |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Law before moves: P1 (kit files/architecture) before P3 (git mv).
Map before moves: P2 freezes destinations; P3 does not invent paths.
Split after move: P4 does not split files that still live under crates/.
Code leaves are nouns. Verbs are functions (exception: src/build/ procedure scripts).
No WebKit. No silent GitHub HTTP. Distro libgit2 (LIBGIT2_NO_VENDOR=1).
`.git` stays jailed. Restore/Commit/Push remain confirmed.
Do not mix packaging metadata, kit law, or working memory into src/.
Unique rules only: cite L4; do not reprint CLI/trust into README.
```

---

## 2. Retained evaluation

2026-09-10 audit vs repo-kit **2.13.0**. Hygiene packaging **passed** (`.deb` / `build/` / `target/` ignored, not tracked). Failures to close in this program:

| ID | Finding | Close in |
|----|---------|----------|
| E1 | Workboard novel; nav-v1 `done` without SHA; foundations-v1 unarchived; surfaces disagree on what is open | **P0** |
| E2 | `files.md` allows `src/` **or** `packages/` **or** `crates/` and says the kit adds no extra taxonomy — so `./src` was intended, not enforced | **P1** |
| E3 | `crates/app/src` + `build-aux/` + `extensions/nautilus/` scatter programming source | **P3** |
| E4 | `window.rs` ~12.7k god module; inverted composition | **P4** |
| E5 | Five homes for GUI/CLI law (README, SECURITY, PLAN-CONCEPT, `git-mgr.1`, CHANGELOG); no CLI-GUIDE; man page still says Commits in places | **P5** |
| E6 | RULES map is a 25-row annex catalog; hub history 2.7.57–2.7.91 is a second CHANGELOG | **P5** |
| E7 | Package frozen at `0.1.0` / 2026-08-25 while docs versions ran away | **P6** |
| E8 | `docs/gnome-app-wrapper/tree/` is a second app; extra icon SVGs | **P7** |
| E9 | No continuity overlay; architecture.md still the empty kit table | **P1** overlay + **P2** continuity |
| E10 | Workboard requires `cargo test`; hub/AGENTS tell agents not to invent it as Domain A/B | **P5** (non-A/B verify row) |
| E11 | PLAN-CONCEPT used as L4 while labeled “planned” | **P5** |

Kit **ceremony** that stays: baseline 2.13.0 until P1 ships a kit bump; inventory Rust + Nautilus Python; Instruct off; L0 thin; certification pair tracked.

---

## 3. Placement law (category / noun / verb)

This is the intended reading of [files.md](../../../kit/rules/files.md) path shape. **P1 writes it into kit law** so later phases are not improvising.

### Three layers (do not add a fourth)

| Layer | What it is | Git Manager example |
|-------|------------|---------------------|
| **1. Kit category** | The files.md **Categories** row. Programming source is **Language/source**. Its **home is `src/`** (required). | `src/` |
| **2. Segment (noun)** | First directory **under** `src/`. A product concern, not a kit category, not a sentence. | `src/git/`, `src/app/`, `src/build/` |
| **3. Module (noun)** | Code **leaf**. A thing. `mod.rs` or `window.rs`. | `src/app/chrome.rs` |
| **Verb** | **Function** inside the noun module. Procedure **scripts** may use a verb filename **only** in a procedure segment (`src/build/certify.py`). | `fn present(…)`, `fn stage_path(…)` |

```text
src/                      ← kit category home (Language/source)
  <segment-noun>/         ← product concern (git, app, worktree, …)
    <module-noun>.rs      ← thing
      fn verb_name()      ← action
  build/                  ← procedure segment (scripts, not a Cargo module)
    certify.py            ← verb filename allowed here only
```

**Must not:** `src/do_parse_the_config.py`; `src/git/history/walk/do_commit.rs` (taxonomy at every layer); product `.rs`/`.py` at repo root; compiled source under `docs/`.

### What is **not** `src/`

| Kit category | Home (unchanged) |
|--------------|------------------|
| Law | `kit/` |
| Landing / history / habitat | Root `README.md`, `CHANGELOG.md`, `AGENTS.md` |
| Product **data** (desktop, schema, icons, man) | `data/` |
| Debian **metadata** + `build-deb.sh` | `packaging/debian/` (recipe sits with `control`; P2 may move the script if the freeze says so — default **keep**) |
| Working memory | `docs/` |
| Regenerable | `build/`, `target/`, `packaging/staging/`, `*.deb` |

`meson.build` at root is the GNOME entry (not a programming script tree). It **points at** `src/`.

### Cargo shape (P2 freezes; P3 implements)

Single crate at **repository root** so there is no `crates/app/src/src/` nesting:

```text
Cargo.toml          [package] git-manager; [[bin]] git-mgr path = src/main.rs
src/main.rs         mods only; no product logic beyond Application wiring
src/<segment>/…
```

`src/build/` and `src/nautilus/` are **not** `mod`s in `main.rs`. `src/README.md` (directory index, same change set as creating `src/` segments) says which children Cargo compiles.

---

## 4. Proposed `src/` tree

**P2 freezes this table.** P3 must not invent rows. P4 may **add noun leaves** under a segment; it must not invent new top-level segments without a board note.

| Today | Segment | After P3 (mechanical) | P4 split (noun leaves) |
|-------|---------|------------------------|------------------------|
| `crates/app/src/main.rs` | `src/` (entry) | `src/main.rs` | stays thin |
| `identity.rs`, `about.rs`, `chrome.rs`, `window.rs`, `settings.rs`, `preferences.rs`, `theme.rs` | `app` | `src/app/*.rs` (`window.rs` still whole) | picker, sidebar, composer, window shell |
| `git.rs` | `git` | `src/git/mod.rs` | walk, status, restore, commit, conflict — only if still oversized |
| `github.rs` | `github` | `src/github/mod.rs` | oauth, repos, pull, issue |
| `workdir.rs`, `editor.rs` | `worktree` | `src/worktree/*.rs` | keep nouns; split editor if still oversized |
| `markdown.rs`, `preview_view.rs`, `line_gutter.rs` | `preview` | `src/preview/*.rs` | parser vs widgets if needed |
| `pane.rs`, `terminal.rs`, `slide.rs` | `tools` | `src/tools/*.rs` | — |
| `library.rs`, `recents.rs` | `library` | `src/library/*.rs` | — |
| `build-aux/{cargo.sh,certify.py,run-dev.sh}` | `build` | `src/build/` | — |
| `extensions/nautilus/git_manager_nautilus.py` | `nautilus` | `src/nautilus/` | — |

Line-count **target** after P4 (not a Domain A/B gate): no compiled module ≳ **1 500** lines; `window` shell ≲ **800**. Helpers already under 400 stay.

---

## 5. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Kit `files.md` 1.0.3 lists `src/`, `packages/`, **crates** as equivalent homes | P1 must change law **before** P3 or the move looks optional |
| Existing-adopt mode: do not demand rewrite of `src/` / packages as a complete-fail | P1 is **forward** Must + this program; not a universe fail for other repos |
| Meson wraps Cargo; `build-aux/cargo.sh` is the compile entry | P3 updates `meson.build` + certify + `run-dev.sh` in the same change set |
| Nautilus is a **separate .deb**, Python inventory row | Source moves to `src/nautilus/`; packaging still installs to `share/nautilus-python/extensions/` |
| One GTK process is explicit product design | Legal under architecture **composition**; P1 overlay must **say so** |
| `window.rs` is high-blast-radius | Continuity overlay **before** P4; surgical edits |
| Dual-home docs | P5 after paths stabilize (P3–P4) so CLI-GUIDE links are final |
| `0.1.0` CHANGELOG already published | P6 adds a **new** version section; does not rewrite the 2026-08-25 heading |
| nav-v1 S1 work commit | `8154e3f` (equal-width follow-up `c9c6cb0` is not S1) |
| repo-kit and git-manager both in this workspace | P1 lands in **repo-kit** then merges into this `kit/` (UPGRADE, not SETUP) |

**Surfaces this program may touch** (later phases stay off until `active`):

| Surface | Paths |
|---------|--------|
| Execution board | `docs/WORKBOARD.md`, `docs/plan/`, `docs/README.md` |
| Kit law (P1) | `../repo-kit/kit/rules/files.md`, `architecture.md`, examples, `kit/CHANGELOG.md`, `UPGRADE.md`; then this repo `kit/` |
| Continuity / map (P2) | `docs/project_build/` (scaffold), authority map row |
| Product source (P3–P4) | `crates/app/`, `build-aux/`, `extensions/`, new `src/`, `Cargo.toml`, `meson.build`, inventory commands |
| L4 docs (P5–P6) | `CLI-GUIDE.md` (new), `README.md`, `SECURITY.md`, `PLAN-CONCEPT.md`, `data/git-mgr.1`, `CHANGELOG.md`, `kit/RULES.md` map |
| Leftover (P7) | `docs/gnome-app-wrapper/`, unused icons |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | Workboard, plan indexes, archive chrome, AGENTS working-memory pointer, README **Operator prompts** only, RULES operator step 4 + broken annex map **paths**, PLAN-CONCEPT inbound path retargets, CHANGELOG historical foundations link | Product `.rs`/`.py`; full README Overview rewrite; CLI-GUIDE; version bump; `src/` tree |
| **P1** | repo-kit files/architecture/examples/UPGRADE/kit CHANGELOG; this `kit/` merge; thin architecture overlay rows | Code move; window.rs split |
| **P2** | `docs/project_build/` map + continuity overlay; authority map overlay path | `git mv` of source |
| **P3** | Mechanical `git mv` + Cargo/meson/inventory/packaging install paths + `src/README.md` | Splitting `window.rs`; L4 dumps |
| **P4** | Noun-leaf splits under frozen segments; tests | New top-level segments; docs dump rewrite |
| **P5** | CLI-GUIDE; thin landing; SECURITY trust-only; PLAN-CONCEPT shape; man page; RULES map density; non-A/B test row | Feature work |
| **P6** | Version surfaces + CHANGELOG new section | Rewriting `### [0.1.0] - 2026-08-25` |
| **P7** | Wrapper tree retire/pointer; extra SVGs | Source layout churn |

---

## 6. Master order of operations

```text
P0  Close leftover execution + register this program
   → Board primary org-v1; nav-v1 S1 SHA recorded; foundations-v1 archived;
     Operator prompts / AGENTS point at WORKBOARD only
        │
        ▼
P1  Encode src/ home + segment/noun/verb in kit law
   → files.md Language/source home is src/; architecture overlay names
     this app’s process + segments; git-manager kit merged; kit CHANGELOG dated
        │
        ▼
P2  Freeze target map + continuity overlay
   → Every current script has a destination; protected surfaces named;
     Cargo/meson/certify/pylint paths listed; no code moved
        │
        ▼
P3  Mechanical move into src/
   → App runs; declared gates green; no product source in crates/,
     build-aux/, or extensions/
        │
        ▼
P4  Split oversized modules into noun leaves
   → Line-count targets; behavior unchanged; continuity honored
        │
        ▼
P5  One L4 owner for GUI/CLI; density
   → CLI-GUIDE exists and is mapped; README Overview is a landing;
     SECURITY is trust; RULES map is concerns not annexes
        │
        ▼
P6  Version honesty
   → New dated CHANGELOG section + matching package/meson/debian/metainfo
        │
        ▼
P7  Dual tree and leftover files
   → Wrapper not a second app; unused icons gone or justified
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Board hygiene | Cannot run a second primary; nav-v1 archive was overdue | Primary `org-v1`; S1 SHA `8154e3f`; foundations under `docs/plan/archive/`; board scannable |
| **P1** | Law | files.md: open the map then files when **moving**; law must require `src/` first | Kit Must: programming source home is `src/`; segment/noun/verb spelled; UPGRADE notes existing `crates/` |
| **P2** | Map | Avoid moving twice; continuity before blast-radius edits | Frozen table in `docs/project_build/`; continuity overlay recorded on the map |
| **P3** | Move | Mechanical `git mv` while files still match today’s modules | `src/` compiles; inventory paths updated; old homes gone or pointer-only |
| **P4** | Split | Split **in** the new homes so imports are not rewritten twice | God module gone; nouns; tests + fmt/clippy/audit |
| **P5** | Docs owners | Paths in CLI-GUIDE must be post-move | One GUI/CLI owner; landing not a spec dump |
| **P6** | Version | Docs contract change is release-worthy **after** the owner exists | New `### [X.Y.Z]`; package aligned |
| **P7** | Leftovers | Do not fight wrapper paths during the Cargo move | Dual tree gone or README-only pointer |

Defer per-phase implementation detail until that phase is `active`. P2+ get a brief on activation.

---

## 7. Active phase brief

### P0

| Field | Value |
|-------|--------|
| **Current state** | nav-v1 S0–S1 shipped; annex still open until this phase; foundations-v1 complete since 2026-08-26 under `docs/plan/foundations-v1/`; board held 10 prior-program tables; README Operator prompts said “no active program”; AGENTS.md listed five early programs only; RULES operator step 4 still named library-v4 |
| **Issue** | Execution surfaces disagree; cannot register org-v1 as a second primary; `src/` work must not start on a dishonest board |
| **Fix** | `git mv` nav-v1 + foundations-v1 into `docs/plan/archive/`; record S1 `8154e3f`; slim WORKBOARD; open this annex; point AGENTS + Operator prompts at the board; retarget inbound `docs/plan/nav-v1` and `docs/plan/foundations-v1` |
| **Allow** | `docs/WORKBOARD.md`; `docs/plan/**`; `docs/README.md`; `AGENTS.md` working-memory lines; `README.md` Operator prompts; `kit/RULES.md` operator step 4 + annex path cells that would 404; `docs/concept/PLAN-CONCEPT.md` inbound paths only; `CHANGELOG.md` historical foundations link |
| **Deny** | `crates/`; `src/` create; Overview dump rewrite; SECURITY; version bump; wrapper delete |
| **Exit** | Board primary **org-v1**, P0 `done` with this commit SHA; archives in place; Operator prompts has no archive path list; AGENTS.md does not name a stale completed-set |

### P1

| Field | Value |
|-------|--------|
| **Current state** | `files.md` Language/source home is “`src/`, `packages/`, crates”; “kit does not add extra taxonomy.” `architecture.md` is the empty kit table. git-manager source is `crates/app/src` + `build-aux/` + `extensions/nautilus/`. |
| **Issue** | `./src` was intended, not a Must. P3 would look optional. Segment/noun/verb is not spelled (code leaves are nouns; verbs are functions; procedure scripts only under a procedure segment). |
| **Fix** | In **repo-kit**: Language/source home **`src/`**; path-shape layers; greenfield Must; existing `crates/` not a complete-fail; UPGRADE + examples + kit CHANGELOG. Merge into this `kit/`. Thin architecture overlay: one GTK process, `src/` segments, Nautilus separate package. |
| **Allow** | `../repo-kit/kit/rules/files.md`, `architecture.md`, `examples/*`, `UPGRADE.md`, `kit/CHANGELOG.md`; this repo `kit/` merge; `kit/RULES.md` baseline if the kit version bumps; project CHANGELOG **kit-upgrade note only** |
| **Deny** | `git mv` of product source; `window.rs` split; CLI-GUIDE; package 0.2.0 |
| **Exit** | files.md Must: programming source home is `src/`; three layers documented; UPGRADE notes historical crates/; git-manager `kit/` matches; architecture overlay names this app |

### P2

| Field | Value |
|-------|--------|
| **Current state** | Law is 2.14.0. Product source still in `crates/app/src/`, `build-aux/`, `extensions/nautilus/`. No continuity overlay. No frozen destination table. |
| **Issue** | P3 must not invent paths. `window.rs` is high-blast-radius; continuity is required before P4 and useful for P3 path list. |
| **Fix** | Scaffold `docs/project_build/` (index + `src-map.md` + continuity overlay from TEMPLATE-CONTINUITY). Every current `.rs` / Nautilus `.py` / `build-aux` helper gets a destination row. Record overlay path on the authority map. Cargo/meson/certify/pylint successor paths listed. No `git mv`. |
| **Allow** | `docs/project_build/`; `docs/README.md` module row; `kit/RULES.md` authority-map row for continuity + project_build; TEMPLATE copy only |
| **Deny** | `git mv` of source; splitting `window.rs`; CLI-GUIDE; package bump; wrapper delete |
| **Exit** | Map complete (every current script has a row); continuity overlay names protected surfaces; `docs/README.md` project_build on; map recorded |

### P3

| Field | Value |
|-------|--------|
| **Current state** | Destinations frozen in [src-map.md](../../project_build/src-map.md). Source still under `crates/app/src/`, `build-aux/`, `extensions/nautilus/`. |
| **Issue** | Law requires new source under `src/`; P4 cannot split files that still live under `crates/`. |
| **Fix** | Mechanical `git mv` + Cargo root package + meson/certify/pylint/inventory path updates per the map. `src/README.md` index. No window.rs split. Behavior unchanged. |
| **Allow** | Paths listed in src-map; `Cargo.toml`; `meson.build`; `kit/RULES.md` inventory command strings; `packaging/debian/` install source path; `src/README.md` |
| **Deny** | Splitting `window.rs`; CLI-GUIDE; package 0.2.0; wrapper delete; inventing segments not on the map |
| **Exit** | App runs; declared gates + `cargo test --all-targets`; no product source left in `crates/`, `build-aux/`, or `extensions/` |

### P4

| Field | Value |
|-------|--------|
| **Current state** | Source is under `src/<segment>/`. `src/app/window.rs` is still ~12.7k lines. Continuity overlay names it. |
| **Issue** | God module; inverted composition. |
| **Fix** | Surgical noun-leaf splits under frozen segments only (picker, sidebar, composer, shell; git/github/editor/markdown if still oversized). Continuity: one protected surface per change set. |
| **Allow** | `src/app/`, `src/git/`, `src/github/`, `src/worktree/`, `src/preview/`; continuity overlay path updates; tests |
| **Deny** | New top-level segments; CLI-GUIDE; package 0.2.0; wrapper delete; full-file rewrite of window.rs |
| **Exit** | No compiled module ≳ 1 500 lines; window shell ≲ 800; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; behavior unchanged |

### P5

| Field | Value |
|-------|--------|
| **Current state** | GUI/CLI law dumped in README, SECURITY, PLAN-CONCEPT, and `git-mgr.1`. RULES map listed every annex. |
| **Issue** | No single L4 owner; landing is a spec; man page still said Commits/Repository. |
| **Fix** | Add `CLI-GUIDE.md`. Thin landing and SECURITY. Align man page. PLAN-CONCEPT is stack/layout. Drop annex catalog; add cargo test verify row. |
| **Allow** | `CLI-GUIDE.md`; `README.md`; `SECURITY.md`; `docs/concept/PLAN-CONCEPT.md`; `data/git-mgr.1`; `kit/RULES.md` map/verify; `AGENTS.md` verify line; CHANGELOG note |
| **Deny** | Package version bump (P6); wrapper delete (P7); source splits |
| **Exit** | CLI-GUIDE mapped; Overview is a landing; SECURITY is trust; man page Files \| GitHub \| History; no annex catalog on the map |

### P6

| Field | Value |
|-------|--------|
| **Current state** | Package/meson/debian still `0.1.0` dated 2026-08-25; all ships dumped in that section. |
| **Issue** | Versioning frozen while behavior shipped. |
| **Fix** | New dated CHANGELOG section and matching package/meson/debian/metainfo. Do not rewrite the 2026-08-25 heading. |
| **Allow** | `CHANGELOG.md`; `Cargo.toml`; `meson.build`; `packaging/debian/changelog`; AppStream metainfo; SECURITY package version line |
| **Deny** | Rewriting `### [0.1.0] - 2026-08-25`; wrapper delete |
| **Exit** | New `### [X.Y.Z]`; package surfaces match |

### P7

| Field | Value |
|-------|--------|
| **Current state** | `docs/gnome-app-wrapper/tree/` is a second Cargo/meson app; extra icon SVGs sit beside the shipped icon. |
| **Issue** | Dual product tree; leftover assets. |
| **Fix** | Wrapper is pointer-only (or delete the copy-out tree per freeze). Remove or justify extra SVGs. |
| **Allow** | `docs/gnome-app-wrapper/`; leftover icons under `data/icons/`; `docs/README.md` wrapper row |
| **Deny** | Source layout churn; rewriting `### [0.1.0] - 2026-08-25` |
| **Exit** | No second Cargo/meson tree under `docs/` unless the freeze keeps a documented template; unused icons gone or justified |

---

## 8. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | [Author checklist](../../../kit/MARKDOWN-STANDARD.md#author-checklist); relative links from **retargeted chrome** resolve; last citations remain |
| **P1** | Author checklist on kit files; kit CHANGELOG dated section; git-manager Kit baseline if this repo merges the bump |
| **P2** | Author checklist; map completeness (every current script has a row) |
| **P3–P4** | `cargo fmt --check`; kit clippy; `cargo test --all-targets` (**not** Domain A/B); `cargo audit`; after Python move: pylint + bandit on `src/nautilus/`; `./src/build/run-dev.sh` (or successor) smoke; certify pre/post if recipes run |
| **P5** | Author checklist; landing Overview not a CLI paste; SECURITY required core only; man page Files \| GitHub \| History |
| **P6** | Package / meson / debian / metainfo / CHANGELOG versions match |
| **P7** | No second Cargo/meson tree under `docs/` unless the freeze keeps a documented template |

Do not invent undeclared Domain A/B gates. `meson test` stays undeclared.

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **P0** | WORKBOARD · plan indexes · AGENTS · Operator prompts · RULES pointers. **No** product CHANGELOG (execution only) |
| **P1** | Kit `files.md` · `architecture.md` · examples · kit CHANGELOG · UPGRADE; this `kit/RULES.md` baseline if merged; project CHANGELOG **kit upgrade note** (not full kit history) |
| **P2** | Authority map continuity + `docs/project_build/` index |
| **P3** | Inventory paths · meson/Cargo · packaging nautilus install · What’s included · map crate path `crates/app/` → `src/` |
| **P4** | Continuity overlay paths; map if named files change |
| **P5** | **New** `CLI-GUIDE.md`; README; SECURITY; PLAN-CONCEPT; `git-mgr.1`; RULES map (drop annex catalog; add CLI-GUIDE row; non-A/B test row) |
| **P6** | CHANGELOG new section · Cargo workspace version · meson · debian changelog · metainfo |
| **P7** | `docs/README.md` wrapper row; delete or pointer |

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| P1 kit change is treated as a failed complete for other `crates/` adopters | Forward-only; UPGRADE notes migration; complete-fail only for **new** source placed outside `src/` after the kit date |
| Cargo `mod` graph breaks on segment dirs | P2 lists every `mod` / `path =`; P3 is mechanical; `cargo test` before “done” |
| Meson still calls `build-aux/cargo.sh` | Same change set as the `git mv` |
| P4 full-file rewrite of `window.rs` | Continuity overlay; surgical extract; deny unless user asks restore |
| Dual-home docs rewritten **before** paths exist | P5 after P3–P4 |
| Board grows again | Cap ~200; no prior-program tables; no RULES annex rows for org-v1 |
| Wrapper edited as if it were the product | P7; deny compile of `docs/` tree |

Rollback: P0–P2 are docs/`kit` — revert those commits. P3–P4: `git revert` the move/split; do not hand-copy back to `crates/`.

---

## 11. Document history

| Version | Notes |
|---------|--------|
| 1.2.0 | P7 implementation brief (2026-09-11) |
| 1.1.0 | P5 and P6 implementation briefs (2026-09-11) |
| 1.0.0 | Initial org-v1 OOO (src/ home, evaluation retained, P0–P7) |
