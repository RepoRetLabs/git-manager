---
title: "quality-v1 — order of operations"
description: Archived quality-v1 OOO: src/ directory indexes, extract residue, honest cargo test, remaining ≳1500 splits. Archaeology only.
version: "1.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/files.md
  - ../../../../kit/rules/continuity.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-11"
---

# quality-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology; quality-v1 is complete.  
**Annex index:** [README.md](./README.md)  
**Index law:** [files.md](../../../../kit/rules/files.md)  
**Continuity:** [docs/project_build/continuity.md](../../../project_build/continuity.md)  
**Predecessor:** [org-v1](../org-v1/OOO.md) (P7 `d5231dd`).

This program is **quality follow-through**, not a feature program. It keeps the 2026-09-11 QA and adds a user overlay: **every navigable directory under `src/` has a directory-index `README.md`**.

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | **Every navigable directory under `src/` has a directory-index `README.md`** (file → unique function). Shape: [files.md — Directory index](../../../../kit/rules/files.md)#directory-index) · [TEMPLATE-DIR-README](../../../../kit/templates/TEMPLATE-DIR-README.md). Kit remains forward-only for **other** adopters; this repo fills current `src/` because the user asked. |
| G2 | Later splits **update or add** that index in the **same change set** as the new path. |
| G3 | `docs/project_build/src-map.md` is **as-built** (`src/app/window/`, no `crates/` as a live destination). Continuity overlay paths match. |
| G4 | P4 extract residue is gone: per-leaf imports (no copied god `use` block); no file-level `clippy::needless_borrow` on `wire.rs`; unused nav-v1 helpers not compiled. |
| G5 | `cargo test --all-targets` is honest: no GTK two-thread flake (`t77` / `t30`); fixtures do not slice `title("Commits")` or teach `crates/app/src/window.rs`. |
| G6 | No compiled product file ≳ **1500** lines (tests may live in `#[cfg(test)]` modules or `*_test.rs` leaves). Window shell stays ≲ **800**. |
| G7 | `include_str` / `WINDOW_ORACLE` oracles shrink; new tests assert helpers, CSS, or parse behavior. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| New GitHub / Git / Files product features | Quality only |
| Rename `RepoTab::{Repository, Commits}` / `tab_commits` / “Changes mode” | Nav-v1 identifier debt; own program (continuity + UI grep) |
| Change kit `files.md` so missing historical READMEs fail complete for other adopters | User overlay is **this repo’s `src/`**; kit stays forward-only |
| Universe backfill of `docs/` / `kit/` / `data/` READMEs | User asked `./src` only |
| Make `cargo test` Domain A/B | Keep non-A/B verify row |
| Rewrite `### [0.1.0] - 2026-08-25` | Versioning law |
| Full-file rewrite of `window/mod.rs` or `editor.rs` | Continuity; surgical extracts |
| WebKit, vendored libgit2, `org.gnome.*`, `MimeType=inode/directory` | Unchanged invariants |
| Package 0.3.0 unless a public contract actually changes | Indexes and imports are not a version bump |
| Enable Agent Instruct | Bare adopt stays |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Every src/ directory has README.md before that phase is `done` (G1);
new dirs from later phases get one in the same change set (G2).
Directory README is file → function, not landing (no Overview / Operator prompts).
One protected surface per change set unless the user asked a multi-surface phase
(they did: this program; still one surface per commit inside a phase).
Surgical edits on continuity overlay surfaces.
No WebKit. Distro libgit2. `.git` stays jailed.
cargo test is required and is not Domain A/B.
```

---

## 2. Retained QA (2026-09-11)

Declared gates after org-v1: `cargo fmt --check` pass; kit clippy pass with **441 unused-import warnings**; `cargo test` **505 / 1 fail** (`t77` GTK main thread); `cargo audit` 5 allowed warnings; pylint 10.00; bandit clean.

| ID | Finding | Close in |
|----|---------|----------|
| Q1 | 9 of 11 `src/` dirs lack a directory-index README (`src/` and `src/nautilus/` exist; nautilus is package-style, not file → function) | **P1** |
| Q2 | `src-map.md` still says `window.rs (still whole)` and “remove `crates/` after P3” | **P1** |
| Q3 | Dirty uncommitted `certification/last_certification.*` | **P1** |
| Q4 | Every `window/` leaf copies the god `use` preamble (~30 lines); 441 clippy unused-import warnings | **P2** |
| Q5 | `wire.rs` `#![allow(clippy::needless_borrow)]`; `github/mod.rs` `#![allow(dead_code)]` on the whole module | **P2** / **P6** |
| Q6 | Dead compiled nav helpers: `SidebarDir`, `sidebar_neighbor`, parked `GitHubHomePane.sidebar`, `RepoSlot` | **P2** |
| Q7 | `t77` / `t30` call `gtk::init()`; default `cargo test` is multi-thread | **P3** |
| Q8 | Chrome overlay test still finds `title("Commits")`; `file_display_path` fixture still uses `crates/app/src/window.rs` | **P3** |
| Q9 | ~142 `include_str!` (104 in `markdown.rs`); `WINDOW_ORACLE` concat of 16 leaves | **P3–P4** |
| Q10 | Product files ≳ 1500: `git/mod.rs` (~2576 prod), `github/mod.rs` (~2205), `editor.rs` (~2682); `files_changes.rs` 1477 (picker tail 1229–1477) | **P4–P8** |
| Q11 | `spawn_window` still builds ~110 `HistoryReload` fields (inverted composition) | **P5** (picker tail first); later splits only as needed |
| Q12 | `wire.rs` is a verb-named module | **P2** (rename to a noun, or fold) |
| Q13 | Flattened `pub(crate) use` in `main.rs` (`crate::editor` not `crate::worktree::editor`) | **P2** optional; not a fail if imports still compile |

Kit ceremony that stays: baseline 2.14.0; inventory Rust + Nautilus Python; Instruct off; `cargo test` not Domain A/B.

---

## 3. Constraint map

| Fact | Implication |
|------|-------------|
| [files.md](../../../../kit/rules/files.md)) indexes are **forward-only**; missing historical READMEs are not a kit complete-fail | P1 is a **user overlay** for this `src/` tree, not a kit law change |
| Continuity overlay names `src/app/window/`, `git/mod.rs`, `github/mod.rs`, `editor.rs`, `markdown.rs` | One protected surface per commit; surgical extract |
| `WINDOW_ORACLE` + `include_str` tests break on every extract | **P3–P4 before P6–P8** or each split must rewrite oracles in the same commit |
| GTK `CssProvider` / `LanguageManager` are main-thread | Do not keep two `gtk::init()` tests on the default test harness |
| `git2 = "=0.20.2"` for Debian 13 libgit2 1.9.0 | Do not “fix” RUSTSEC unsound by floating git2 in this program |
| Window shell ≲ 800 already (`mod.rs` ~708) | Do not grow `spawn_window`; move construction into leaf `build_*` |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Directory indexes | `src/**/README.md` (every navigable dir under `src/`) |
| As-built map | `docs/project_build/src-map.md`, `continuity.md`, `docs/project_build/README.md` |
| Certificates | `certification/last_certification.*` (tracked pair) |
| Window | `src/app/window/` (imports, rename `wire.rs`, dead helpers, picker tail) |
| Tests | `editor.rs` t30/t77; `workdir.rs` fixtures; `markdown.rs` Cargo.toml duplicate; `chrome.rs` overlay slice; `pane.rs` adjacency oracles |
| GitHub protocol | `src/github/mod.rs` → noun leaves |
| Editor | `src/worktree/editor.rs` → policy / md widgets |
| Git | `src/git/mod.rs` → noun leaves after test extract |
| Board / annex | `docs/WORKBOARD.md`, this pack |

### Allow / deny (master)

| Phase | Allow | Deny |
|-------|--------|------|
| **P0** | Annex, workboard, plan indexes | Product `.rs`; filling `src/` READMEs (P1) |
| **P1** | `src/**/README.md`; src-map; continuity; cert pair; `src/README.md`; nautilus README shape | Product behavior; kit `files.md` complete-fail rewrite |
| **P2** | `src/app/window/*` imports/allows/dead code; `wire.rs` noun rename; optional `main.rs` re-exports | Splits of github/editor/git; test oracle rewrite |
| **P3** | Named tests/fixtures in Q7–Q9 that are **wrong or flaky**; CSS string checks | Mass delete of all 104 markdown oracles |
| **P4** | Move `#[cfg(test)]` blocks into `tests.rs` / `*_test.rs` under the same segment; update WINDOW_ORACLE if needed | Product logic moves |
| **P5** | `files_changes.rs` picker tail → `picker.rs`; `spawn_window` library overlay → `library_picker` if small | github/editor/git splits |
| **P6** | `src/github/` noun leaves + README rows | Feature HTTP; silent sockets |
| **P7** | `src/worktree/editor.rs` policy + md widget extract | WebKit; mixing Save/Discard into preview |
| **P8** | `src/git/` noun leaves + README rows | Changing restore/commit/push contracts |

---

## 4. Master order of operations

```text
P0  Open this annex
   → Board primary quality-v1; OOO linked
        │
        ▼
P1  Directory indexes + as-built map + cert pair
   → Every src/ dir has README.md; src-map describes window/
        │
        ▼
P2  Window extract residue
   → Per-leaf imports; no needless_borrow allow; dead helpers gone
        │
        ▼
P3  Test honesty
   → cargo test --all-targets green without GTK two-thread flake
        │
        ▼
P4  Extract tests out of oversized files
   → git/markdown/workdir product files drop; tests still run
        │
        ▼
P5  files_changes picker tail + thin spawn
   → files_changes < 1500; picker owns geometry
        │
        ▼
P6  github noun leaves
   → src/github/*.rs; product github/mod.rs ≲ 1500
        │
        ▼
P7  editor noun leaves
   → editor.rs ≲ 1500; md widgets not a second preview parser
        │
        ▼
P8  git noun leaves
   → src/git/*.rs; product git/mod.rs ≲ 1500
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **P0** | Board | Cannot run quality work only in chat | Primary `quality-v1`; annex linked |
| **P1** | Indexes | User overlay; later splits must know the README contract | 11/11 `src/` dirs indexed; src-map as-built |
| **P2** | Residue | Imports are noise; do before reading leaves to split | Clippy unused-import count on `window/` is near zero; no file-level needless_borrow |
| **P3** | Tests | Flake fails the verify row; oracles block splits | `cargo test --all-targets` pass; t77 not racing GTK |
| **P4** | Test files | `git`/`markdown` size is tests; extract before product split | Those product files ≲ 1500 **or** tests no longer in the same leaf as prod |
| **P5** | Borderline window | Picker tail is the cheap 1500-line save | `files_changes.rs` ≲ 1500 prod |
| **P6–P8** | P4 leftover gods | Oracles and indexes exist so extracts do not guess paths | Each named module ≲ 1500 prod |

### P1 directory inventory (must fill)

| Directory | Today | P1 |
|-----------|-------|-----|
| `src/` | Segment table exists | Refresh; point at child READMEs |
| `src/app/` | none | Create file → function (`about.rs` … `window/`) |
| `src/app/window/` | none | Create; one row per noun leaf including `picker_size.rs` (tests) |
| `src/build/` | none | Create (`cargo.sh`, `certify.py`, `run-dev.sh`) |
| `src/git/` | none | Create (`mod.rs`) |
| `src/github/` | none | Create (`mod.rs`) |
| `src/library/` | none | Create (`mod.rs`, `recents.rs`) |
| `src/nautilus/` | Package-style README | Add **Files** table (file → function); keep unique probe; not landing H2s |
| `src/preview/` | none | Create |
| `src/tools/` | none | Create |
| `src/worktree/` | none | Create |

Shape: YAML + H1 + Related + **Files** table. Function cells: uniqueness tests 2–3, one line, not a filename restatement. Cite [files.md](../../../../kit/rules/files.md)). Do not use Overview / Operator prompts.

---

## 5. Phase briefs

Defer extra files. Briefs below are the implementation contract once that row is `active`.

### P0

| Field | Value |
|-------|--------|
| **Current state** | org-v1 archived; board primary none. |
| **Issue** | QA findings and the src/ README overlay have no execution home. |
| **Fix** | Annex + board primary `quality-v1`; P1 next. |
| **Allow** | `docs/plan/quality-v1/`; `docs/WORKBOARD.md`; plan/docs indexes |
| **Deny** | Product `.rs`; `src/` READMEs |
| **Exit** | Annex linked; P0 `done`; P1 `active` |

### P1

| Field | Value |
|-------|--------|
| **Current state** | `src/` and `src/nautilus/` have READMEs; nine sibling dirs do not. src-map still describes P3 as future. Cert pair dirty. |
| **Issue** | Agents and humans cannot catalog `src/app/window/`. Kit forward-only does not excuse skipping a user-asked fill. |
| **Fix** | Directory-index README in **every** navigable `src/` dir (table above). Rewrite src-map as as-built. Stage a consistent cert pair (`src/build/certify.py` or honest current pair). |
| **Allow** | All `src/**/README.md`; `docs/project_build/*`; `certification/last_certification.*`; CHANGELOG note only if we call indexes release-worthy (prefer skip) |
| **Deny** | Product behavior; editing `kit/rules/files.md` to complete-fail other adopters; `docs/` / `kit/` backfill |
| **Exit** | `find src -type d` each has `README.md`; author checklist; src-map has no live `crates/app/src/window.rs` destination; cert pair matches HEAD or is regenerated |

### P2

| Field | Value |
|-------|--------|
| **Current state** | Each window leaf repeats ~30 `use` lines. `wire.rs` is a verb + clippy allow. Dead `SidebarDir` / `RepoSlot` / parked GitHub sidebar still compile. |
| **Issue** | 441 warnings hide real issues; files.md wants noun modules. |
| **Fix** | Per-leaf imports (`use super::*` + what the leaf uses). Drop `needless_borrow` allow or fix borrows. Rename `wire.rs` → noun (`session_bind.rs` or fold into `actions.rs`). Delete unused helpers if tests do not require them. |
| **Allow** | `src/app/window/`; `src/main.rs` re-exports if required by the rename; window README rows |
| **Deny** | github/editor/git splits; oracle rewrite except paths renamed in this commit |
| **Exit** | Kit clippy; `cargo test --all-targets`; no `#![allow(clippy::needless_borrow)]`; `wire.rs` gone or justified as a noun |

### P3

| Field | Value |
|-------|--------|
| **Current state** | `t77` fails GTK main-thread; `t30` same init. Overlay test cuts at `title("Commits")`. Display-path fixture uses `crates/app/src/window.rs`. |
| **Issue** | Declared `cargo test` row is flaky; fixtures teach old chrome and old layout. |
| **Fix** | One GTK lock or drop GTK from t77 (string CSS checks already exist) and t30 (t29 covers langs). Cut overlay at `title("GitHub")`. Fixture path `src/app/window/mod.rs` (or any nested path). Dedup markdown `APP`/`WS` `Cargo.toml` include. |
| **Allow** | Named test fns and their fixtures; `src/app/chrome.rs` only if the overlay titles are wrong (they are not — fix the test) |
| **Deny** | Deleting the markdown parser tests; product CSS redesign |
| **Exit** | `cargo test --all-targets` pass on a default parallel run (repeat once); no `title("Commits")` in live tests |

### P4

| Field | Value |
|-------|--------|
| **Current state** | `markdown.rs` ~2072 test lines; `workdir.rs` ~1250; `git/mod.rs` tests mixed with ~2576 prod. |
| **Issue** | Line-count target and reviewability fail because tests live in the product leaf. |
| **Fix** | Mechanical `mod tests` → `tests.rs` or `foo_test.rs` **in the same segment**. Keep behavior. Update `WINDOW_ORACLE` / `include_str` paths in that commit. |
| **Allow** | `src/git/`, `src/preview/`, `src/worktree/`, `src/tools/pane.rs` tests; sibling README rows |
| **Deny** | Changing Git/markdown contracts; starting P6 github split |
| **Exit** | Product `markdown.rs` / `workdir.rs` ≲ 1500; git prod still may exceed 1500 (P8); `cargo test` pass |

### P5

| Field | Value |
|-------|--------|
| **Current state** | `files_changes.rs` 1477; lines ~1229–1477 are picker open/close/size. `spawn_window` still inlines library overlay. |
| **Issue** | Next feature blows the 1500 cap; picker already has `picker.rs`. |
| **Fix** | Move picker runtime into `picker.rs`. Optionally `library_picker::build_*` from spawn. Do not invert all 110 fields in this phase. |
| **Allow** | `files_changes.rs`, `picker.rs`, `library_picker.rs`, `mod.rs` spawn only as required; window README |
| **Deny** | github/editor/git; full spawn rewrite |
| **Exit** | `files_changes.rs` ≲ 1500; `mod.rs` ≲ 800; fmt, clippy, test, audit |

### P6

| Field | Value |
|-------|--------|
| **Current state** | `src/github/mod.rs` ~2205 prod + ~1579 tests (tests may already be extracted in P4). |
| **Issue** | One protocol godfile. |
| **Fix** | Noun leaves: `oauth.rs`, `secret.rs`, `repo.rs`, `pull.rs` / `issue.rs`, `clone.rs`, chrome helpers. Thin `mod.rs`. Drop module-level `dead_code` allow; fix real unused. README rows. |
| **Allow** | `src/github/`; continuity github surface; tests moved with the nouns |
| **Deny** | New HTTP verbs; silent sockets; JWT |
| **Exit** | No github product file ≳ 1500; clippy; test; audit; README lists new files |

### P7

| Field | Value |
|-------|--------|
| **Current state** | `editor.rs` ~2682 prod: policy fns + `EditorPane` + `md_*` widgets. Parser already in `preview/markdown.rs`. |
| **Issue** | Markdown paint lives in the Files editor. |
| **Fix** | `policy.rs` (GTK-free, already tested). `md_split.rs` (existing private mod). `md_preview.rs` widgets — prefer `src/preview/` if that avoids an editor↔preview cycle; otherwise `src/worktree/md_preview.rs`. `EditorPane` keeps Save/Discard. README rows. |
| **Allow** | `src/worktree/`, `src/preview/`; continuity editor + markdown |
| **Deny** | WebKit; changing jailed Save |
| **Exit** | `editor.rs` ≲ 1500 prod; tests; no WebKit |

### P8

| Field | Value |
|-------|--------|
| **Current state** | `git/mod.rs` ~2576 prod after P4 test extract. |
| **Issue** | Walk/status/remote/align in one leaf. |
| **Fix** | Noun leaves: `align.rs`, `resolve.rs`, `walk.rs`, `status.rs`, `commit.rs`, `conflict.rs`, `remote.rs`, `restore.rs`. Thin `mod.rs`. README rows. |
| **Allow** | `src/git/`; continuity local Git |
| **Deny** | Changing Restore/commit/push/pull contracts |
| **Exit** | No git product file ≳ 1500; fmt, clippy, test, audit |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| **P0** | Author checklist; relative links from annex chrome; board Optional annex points here |
| **P1** | Author checklist on every new/edited README; `find src -type d` → each `README.md`; function cells unique in that folder; src-map as-built; cert pair tracked |
| **P2–P8** | `cargo fmt --check`; kit clippy; `cargo test --all-targets` (**not** Domain A/B); `cargo audit`; after Nautilus README-only, no pylint unless `.py` changes |
| **P3** | Repeat `cargo test --all-targets` once after a green run (flake hunt) |
| **P6–P8** | Line count: no **product** `.rs` in that segment ≳ 1500; window `mod.rs` ≲ 800; README updated same commit |

Do not invent `meson test` or Domain A/B `cargo test`. Do not fail complete on kit “historical README” language — this program’s G1 is the overlay.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 / indexes |
|-------|----------------|
| **P0** | WORKBOARD · plan indexes · docs/README. **No** product CHANGELOG |
| **P1** | Every `src/**/README.md`; src-map; continuity; `src/README.md`; nautilus README. Optional CHANGELOG skip (indexes) |
| **P2** | Window README if files renamed; CHANGELOG skip unless public chrome names change |
| **P3** | CHANGELOG skip (test-only) unless a user-visible fixture was documenting chrome |
| **P4** | Segment READMEs |
| **P5–P8** | Segment README; continuity overlay paths if named files change; CHANGELOG **Changed** only if behavior/chrome names change (prefer not) |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| P1 treated as a kit complete-fail for other `crates/` adopters | Do not edit `files.md` Must-not; state overlay in this OOO and `src/README.md` |
| README Function cells restate filenames | Identity tests 2–3; review P1 as docs-only |
| Oracle tests fail every extract | P3–P4 before P6–P8; same-commit oracle path updates |
| GTK flake still red | P3 exit is a **passing** default parallel `cargo test`, not “skip if init fails” |
| P6–P8 full-file rewrite | Continuity; surgical `git mv` of items; deny paste of whole `mod.rs` |
| Board grows | Cap ~200; no RULES annex catalog row |
| Import cleanup breaks compile | One window commit; `cargo check` before test |

Rollback: P0–P1 docs/certs — revert those commits. P2–P8: `git revert` the phase work commit; do not hand-merge godfiles back.

---

## 9. Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Initial quality-v1 OOO (src/ READMEs overlay, extract residue, tests, remaining splits) |
