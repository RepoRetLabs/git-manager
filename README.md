# Git Manager

Native GNOME Git history viewer for Debian — a split commit list and syntax-highlighted preview, not a full IDE.

## Overview

Git Manager is planned as a lightweight GTK 4 + libadwaita application: walk a local Git repository, show commits, and preview messages and diffs in GtkSourceView. It is privacy-first and local; the trust boundary is [SECURITY.md](./SECURITY.md). This repository currently holds the architecture concept, a GNOME application wrapper starter, Debian policy maps, and repo-kit standards under `kit/` and `docs/`. There is no installable binary yet.

| You want to… | Start here |
|--------------|------------|
| Understand the product idea | [docs/concept/PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) |
| Security and privacy | [SECURITY.md](./SECURITY.md) |
| Maintenance policy | [kit/RULES.md](./kit/RULES.md) |
| GNOME application wrapper | [docs/gnome-app-wrapper/README.md](./docs/gnome-app-wrapper/README.md) |
| Debian packaging / OS rules (resources, not product law) | [debian-application-policy.md](./docs/resources/debian-application-policy.md) · [debian-os-policy.md](./docs/resources/debian-os-policy.md) |

### Use cases

| Use case | What you get | Start here |
|----------|--------------|------------|
| Read the concept | Stack, layout, and Git access | [PLAN-CONCEPT.md](./docs/concept/PLAN-CONCEPT.md) |
| Trust boundary | Privacy, credentials, v1 local-only | [SECURITY.md](./SECURITY.md) |
| Start from the GNOME shell | Copy-out GTK 4 + libadwaita wrapper | [gnome-app-wrapper](./docs/gnome-app-wrapper/README.md) |
| Maintain this repo | Authority map, empty inventory, kit baseline | [kit/RULES.md](./kit/RULES.md) |
| Later kit upgrades | Merge procedure after first adopt | [kit/UPGRADE.md](./kit/UPGRADE.md) |

### What’s included

| Path | Role |
|------|------|
| `SECURITY.md` | Privacy and trust boundary (L4) |
| `kit/` | Portable standards (RULES hub, domain modules, templates) |
| `docs/concept/` | Planned architecture |
| `docs/gnome-app-wrapper/` | Native GNOME app starter (not the product binary) |
| `docs/resources/` | Curated Debian maps (not L4 for this product) |
| `CHANGELOG.md` | Project history |

### Quick start

Clone or open this repository and read the concept, then the maintenance hub:

```bash
less docs/concept/PLAN-CONCEPT.md
less docs/gnome-app-wrapper/README.md
less kit/RULES.md
```

Product build and run commands land when Rust crates exist. Language gates stay off until Rust is declared in the [inventory](./kit/RULES.md#language-surface-inventory).

### For maintainers

Canonical policy: [kit/RULES.md](./kit/RULES.md). Trust: [SECURITY.md](./SECURITY.md). Certificates: [certification/README.md](./certification/README.md). Project history: [CHANGELOG.md](./CHANGELOG.md). License: GPL-3.0-or-later ([LICENSE](./LICENSE)).

---

## Operator prompts

Session load path for **this** repository. Law stays in [kit/RULES.md](./kit/RULES.md). This section is not a second RULES tree and not a product CLI/API contract.

1. Open `kit/RULES.md` — authority map, inventory, operator checklist.
2. Use **declared** inventory rows only (empty ⇒ no language gates).
3. If a coding agent is used: `kit/agents/HABITAT.md` and root `AGENTS.md` (do not clobber a filled file).
4. If Instruct (PLAN Agent models or `kit/agents/generated/` packs): `kit/agents/OPS.md`. Instruct is **not** enabled.
5. Multi-phase: `docs/WORKBOARD.md` (foundations-v1). Annex OOO: `docs/plan/foundations-v1/OOO.md`. Workspace index: `docs/README.md`. Concept: `docs/concept/PLAN-CONCEPT.md`. Wrapper: `docs/gnome-app-wrapper/`. Debian maps: `docs/resources/` (not L4). Trust: `SECURITY.md` (do not paste into the landing).
