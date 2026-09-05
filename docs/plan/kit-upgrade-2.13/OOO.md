---
title: "kit-upgrade-2.13 — order of operations"
description: Owns goals, constraints, and the four-phase merge from repo-kit 2.8.2 to 2.13.0, including the tracked-certificate preserve. Open while kit-upgrade-2.13 is active on the workboard.
version: "1.0.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../kit/rules/workboard.md
  - ../../../kit/UPGRADE.md
  - ../../../kit/RULES.md
  - ../../../CHANGELOG.md
last_updated: "2026-09-04"
---

# kit-upgrade-2.13 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Procedure:** [kit/UPGRADE.md](../../../kit/UPGRADE.md)  
**Hub:** [kit/RULES.md](../../../kit/RULES.md)

Path: **routine upgrade** (baseline ≥ 2.0; standards already under `kit/`). Not a 1.x layout migration. Not first adopt (`SETUP.md` stays deleted).

---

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
| G1 | Merge kit source **2.9.0–2.13.0** into project `kit/` per [UPGRADE.md](../../../kit/UPGRADE.md) routine procedure. |
| G2 | Land new portable law: `kit/rules/files.md`, description identity (current-content summary), workboard sub-agent packet, commit-note identity. |
| G3 | Overlay the **filled** hub (`kit/RULES.md`) without clobbering product paths, inventory, verification commands, git recording, or the tracked-certificate Must. |
| G4 | Set Kit baseline to **2.13.0** (Adopted on `2026-09-04`) and note the upgrade in root `CHANGELOG.md` — do not paste kit release history. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Copy `kit/SETUP.md` | First adopt complete; SETUP stays deleted |
| Enable Agent Instruct / run BUILD | No root `PLAN.md` Agent models; generated packs empty |
| Overwrite filled `AGENTS.md` | Preserve list; merge HABITAT policy only |
| Restyle `README.md` / `SECURITY.md` / package docs | 2.8.0+ editorial; landing shape already Overview then Operator prompts |
| Replace `docs/WORKBOARD.md` with the empty template | Preserve live board; surgical register only |
| Directory-index backfill of historical folders | `files.md` is forward-only; not a failed complete |
| Universe sweep of YAML `description` values | Identity test is new/on-edit |
| Rewrite published git history | Commit-note identity is new commits only |
| Force-copy `kit/configs/clippy.toml` onto repo-root `clippy.toml` | Preserve adopter omission of `too-many-statements-threshold` |
| Product UI / Git behavior | Kit standards only |
| Invent Domain A/B or `meson test` / `cargo test` gates | Inventory unchanged |
| Compile / recertify | Docs-only change; do not stage pre-existing dirty `certification/last_certification.*` |

### Invariants (hard)

```text
Standards stay under kit/; product and project CHANGELOG stay outside.
Do not start a phase until it is active on the workboard.
Preserve filled authority-map product paths, inventory rows, and verify commands.
This repo tracks last_certification.* and gitignores only certification/logs/.
Do not create root ./rules/ as a compat tree.
Instruct stays dormant.
Do not overwrite a filled AGENTS.md or the live workboard with templates.
```

---

## 2. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Adopted kit version is `2.8.2` (2026-08-25); source https://github.com/shainemeister/repo-kit | Merge **only** `## repo-kit` releases after 2.8.2 |
| Layout is already `kit/` hub + `kit/rules/*` | Skip 1.x migration; routine merge |
| Filled `kit/RULES.md` is document 2.7.10 with product map, inventory, verify table, git recording | Overlay policy deltas; never replace the file with the kit-source hub |
| Local `kit/rules/security.md` and `verification-and-ops.md` **track** the cert pair | After copying upstream, re-apply the track-pair overlay (upstream gitignores outputs) |
| Root `clippy.toml` omits `too-many-statements-threshold` (this clippy rejects it) | Update `kit/configs/clippy.toml` catalog only |
| Coding agent is used (`AGENTS.md`); Instruct is **not** enabled | Merge HABITAT + remaining `kit/agents/` docs/templates; no BUILD |
| Root README already has `## Overview` then `## Operator prompts` | Check shape; do not paste upstream adopt fences |
| Uncommitted `AGENTS.md` and `certification/last_certification.*` exist in the worktree | Leave them unstaged; they are not this program |

**Surfaces this program may touch**

| Surface | Paths (from authority map) |
|---------|----------------------------|
| Portable kit payload | `kit/**` except filled overlay notes below |
| Filled hub | `kit/RULES.md` |
| Execution board / annex | `docs/WORKBOARD.md` · `docs/plan/kit-upgrade-2.13/` · `docs/plan/README.md` · `docs/README.md` |
| Project history | `CHANGELOG.md` |
| L0 | `AGENTS.md` (read/preserve only) |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **K0** | `docs/WORKBOARD.md` · `docs/plan/kit-upgrade-2.13/` · `docs/plan/README.md` · `docs/README.md` | `kit/` · product code · `CHANGELOG.md` · `AGENTS.md` · `SECURITY.md` · `certification/` |
| **K1** | Portable `kit/**` except `kit/RULES.md`; new `kit/rules/files.md` · `kit/templates/TEMPLATE-DIR-README.md`; cert-track overlay on `security.md` + `verification-and-ops.md` | `kit/SETUP.md` · filled `kit/RULES.md` · root `clippy.toml` / `.pylintrc` / `rustfmt.toml` · `AGENTS.md` · live board template replace · product docs |
| **K2** | `kit/RULES.md` (overlay) | Inventory rewrite · product path clobber · certification Must rewrite to gitignore · `SETUP.md` resurrection · README/SECURITY restyle |
| **K3** | `CHANGELOG.md` · `docs/WORKBOARD.md` · `docs/plan/**` (archive) · `docs/README.md` | Product crates · Domain A/B invention · cert compile · history rewrite |

---

## 3. Master order of operations

```text
K0 Register annex + focused merge inventory
   → Board primary program kit-upgrade-2.13; annex linked; delta table names 2.9.0–2.13.0
        │
        ▼
K1 Merge portable kit payload
   → files.md + TEMPLATE-DIR-README present; SETUP absent; cert-track overlay restored
        │
        ▼
K2 Overlay filled hub
   → files.md map row; description-identity label; commit-note Must; baseline 2.13.0
        │
        ▼
K3 CHANGELOG + verify + archive
   → Root CHANGELOG notes 2.13.0; docs-only gates pass; annex under docs/plan/archive/
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **K0** | Register | Workboard before phase code | Annex + board row; focused delta inventory in this OOO |
| **K1** | Portable merge | Payload before filled overlay so hub cites exist | New modules on disk; SETUP not copied; cert-track preserved |
| **K2** | Filled hub | Overlay needs K1 files (`files.md`, commit-note module) | Baseline 2.13.0; product map/inventory/verify intact |
| **K3** | Ship record | Baseline + project CHANGELOG same program; then archive | CHANGELOG note; author checklist; annex archived |

Defer per-phase implementation detail until that phase is `active` on the board.

<!-- Body cites: prefer repo-root kit/… (or product L4) so they survive archive. Keep related: and the Board line relative. -->

### Active phase brief

Fill **only** the phase that is `active` on the board, plus the next `open` if needed to start it.

### K0

| Field | Value |
|-------|--------|
| **Current state** | Baseline `2.8.2`. No active program. Upstream `main` is **2.13.0**. |
| **Issue** | Multi-phase upgrade has no board row or annex, so it is not active work. |
| **Fix** | Add `docs/plan/kit-upgrade-2.13/` (README + this OOO) and register the program on `docs/WORKBOARD.md`. |
| **Allow** | `docs/WORKBOARD.md` · `docs/plan/kit-upgrade-2.13/` · `docs/plan/README.md` · `docs/README.md` |
| **Deny** | `kit/` merge · product code · `CHANGELOG.md` · `AGENTS.md` |
| **Exit** | Board **Primary program** is `kit-upgrade-2.13`; Optional annex points here; K0 `active`; delta inventory in §2 and below is filled. |

### Focused merge inventory (K0 deliverable)

Releases **after** `2.8.2` at Kit source (do not paste this table into project `CHANGELOG.md`):

| Kit | Merge | Preserve / skip |
|-----|--------|-----------------|
| **2.9.0** | `kit/rules/files.md`; `TEMPLATE-DIR-README.md`; cite `files.md` from hygiene, security, contracts, authoring, HABITAT, examples | No directory-README backfill; no root `./rules/` |
| **2.10.0** | MARKDOWN-STANDARD **1.4.0** YAML except omit list; optional `keywords` | No complete-fail for historical missing YAML |
| **2.11.0** | Description **identity test** (MARKDOWN-STANDARD **1.5.0**) | No sweep of tautological historical blurbs |
| **2.11.1** | workboard **1.2.0** sub-agent packet; TEMPLATE-OOO six-field brief | No complete-fail for historical annexes; keep Progress Tracker |
| **2.11.2** | Board/OOO/YAML template chrome | Workboard unique rules unchanged |
| **2.12.0** | Description **current-content summary** (MARKDOWN-STANDARD **1.6.0**) | No universe description backfill |
| **2.13.0** | versioning-and-git **1.1.0** commit-note identity; RULES Must + Operator step 5 | New commits only; no history rewrite |

**Copy as catalog (rsync-class), excluding filled overlay:** `kit/CHANGELOG.md`, `kit/UPGRADE.md` **1.8.9**, `kit/MARKDOWN-STANDARD.md` **1.6.0**, `kit/rules/*` (except restore cert-track on security + verification-and-ops), `kit/templates/**`, `kit/examples/**`, `kit/agents/**` (HABITAT + Instruct docs/templates; no BUILD), `kit/configs/**`.

**Do not copy:** `kit/SETUP.md`, empty `docs/` templates onto live `docs/`, `TEMPLATE-AGENTS.md` onto root `AGENTS.md`, `kit/configs/clippy.toml` onto root `clippy.toml`.

**Filled overlay (K2, not K1):** `kit/RULES.md` — add `files.md` authority-map + domain-index rows; rename MARKDOWN-STANDARD concern to description identity (current-content summary); commit Must + Operator step 5 name staged-change notes; bump document history; set baseline `2.13.0` / `2026-09-04`; keep product rows, inventory, verify commands, git recording, tracked-cert Must, SECURITY Must.

### K1 *(next; brief for spawn)*

| Field | Value |
|-------|--------|
| **Current state** | Local `kit/` is 2.8.2 payload; `files.md` absent; security/vops track certs. |
| **Issue** | Portable modules, templates, and kit CHANGELOG are behind 2.13.0. |
| **Fix** | Copy upstream `kit/` except `RULES.md` and `SETUP.md`; restore tracked-certificate text on `security.md` and `verification-and-ops.md`. |
| **Allow** | Portable `kit/**` except `kit/RULES.md` |
| **Deny** | `kit/SETUP.md` · `kit/RULES.md` · root style configs · `AGENTS.md` · product docs |
| **Exit** | `kit/rules/files.md` and `TEMPLATE-DIR-README.md` exist; `kit/UPGRADE.md` is 1.8.9; SETUP absent; cert pair still **tracked** in security + vops. |

---

## 4. Verification

Declared rows only ([kit/RULES.md — Verification before ship](../../../kit/RULES.md#verification-before-ship)). This program does **not** touch Rust or Python product code.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **K0** | Docs-only author checklist on new annex files; relative links resolve; workboard same change set |
| **K1** | Docs-only on merged kit files; last citations remain; `files.md` linked from hub in K2 (cite may land K1); no Domain A/B |
| **K2** | Docs-only; authority map lists `files.md`; baseline table is 2.13.0; inventory/verify command strings unchanged |
| **K3** | Docs-only + kit-adopt row (baseline filled, SETUP deleted, UPGRADE retained, CHANGELOG notes 2.13.0); git commit identity on **new** commits; do not run cargo/pylint/bandit/audit; do not recertify |

Do not invent gates that are not in the project inventory / verification table.

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| **K0** | — (execution surfaces only) |
| **K1** | Portable kit owners (`kit/UPGRADE.md`, `kit/rules/*`, `kit/MARKDOWN-STANDARD.md`) |
| **K2** | `kit/RULES.md` |
| **K3** | `CHANGELOG.md` (one kit-upgrade note); board + archive; `docs/plan/README.md` |

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Clobber filled hub | K1 excludes `kit/RULES.md`; K2 is surgical overlay |
| Lose tracked-certificate policy | After copy, restore track-pair Must / tree / anti-pattern; never take upstream “gitignore last_certification” |
| Enable Instruct by accident | No PLAN Agent models; no BUILD; generated stays `.gitkeep` |
| Force clippy field the toolchain rejects | Catalog-only merge of `kit/configs/clippy.toml` |
| Mix unrelated dirty worktree files | Do not stage `AGENTS.md` or `certification/last_certification.*` |
| Claim complete without docs-only checklist | K3 runs author checklist + link pass before archive |

`git revert` of the phase commit(s) restores the previous kit tree. Do not rewrite published history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Program registered; K0 active (2026-09-04) |
