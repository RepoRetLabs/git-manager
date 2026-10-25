---
title: Architecture and Boundaries
description: Package composition, entry points, runtime separation, dependency policy, and source layout (cite files.md).
version: "1.3.1"
status: current
audience:
  - developers
  - architects
doc_type: other
related:
  - ../RULES.md
  - ./contracts.md
  - ./security.md
  - ./files.md
last_updated: "2026-10-24"
---

# Architecture and Boundaries

Package composition, entry points, runtime separation, dependency policy, and source layout (cite [files.md](./files.md)).

**Related:** [RULES.md](../RULES.md) · [contracts.md](./contracts.md) · [security.md](./security.md) · [files.md](./files.md)

---

## Summary

Keep packages composable at the workflow layer. Document intentional cross-stack boundaries. Prefer schema- and config-driven behavior over buried hard-coding.

---

## Architecture rules

| Rule | Detail |
|------|--------|
| **Clear entry points** | Prefer documented CLI launchers, `__main__` modules, or public package APIs over ad-hoc scripts as the primary surface |
| **Composition** | Join packages at the **workflow** layer (files, CLI, messages), not by merging unrelated engines into one process unless that is an explicit design |
| **Runtime separation** | Do not call one stack from another in product code without an intentional, documented boundary |
| **Dependencies** | Declare the dependency policy in README and security docs (e.g. stdlib-only, locked set, or full package index). No hidden downloads or telemetry in product paths unless documented ([security baseline](./security.md#security-baseline) when that file exists) |
| **Domain hard-coding** | Prefer schema-, config-, or interface-driven behavior over hard-coded business field lists buried in engines |
| **Source layout** | Programming source home and path shape: [files.md](./files.md) |

Fill project-specific rows (runtimes, “never do X”) in a thin overlay or by expanding this table for the repo.

Public automation surfaces (CLI, API, schema fields) must follow [contracts.md](./contracts.md#same-change-set-rule) for co-updates and versioning.

---

## This repository

| Rule | This product |
|------|----------------|
| **Entry** | CLI binary `git-mgr`. Meson wraps Cargo. Entry `src/main.rs`. |
| **Composition** | Shipped Debian binary: one GTK 4 + libadwaita process (explicit design for that channel). Optional Nautilus extension is a **separate** package (`git-manager-nautilus`); join at GNOME Files Open, not in-process Python. |
| **Runtime separation** | Do not import Python from the Rust binary. Nautilus is GI inside Files. |
| **Dependencies** | Shipped `deb13`: distro shared libraries; `LIBGIT2_NO_VENDOR=1`; no WebKit / Electron / vendored libgit2. |
| **Layers** | **Core** — Git and domain logic; no native widgets. **Host** — native chrome and OS APIs, one family per UI. **Payload** — packaging, certify, and channel trust; one payload OS per ship artifact. Working map: [core-host-architecture](../../docs/research/core-host-architecture/README.md). |
| **Shipped channel** | Debian 13 (`deb13`) on the Linux host (GTK 4 + libadwaita). Packaging is [packaging/linux/debian/deb13/](../../packaging/linux/debian/deb13/). Do not empty-scaffold `windows/` or `macos/` until that payload is in progress. |
| **Source layout** | [files.md](./files.md). Shipped segments include `app`, `git`, `github`, `worktree`, `preview`, `tools`, `library`, `markdown`, `build`, `nautilus` (not a closed catalog). Allowed host shape, not a tree that must exist yet: `src/host/<os-family>/<qualifier>/[<area>/]<noun>.rs` where qualifier is `common` or a distro family. Live program: [docs/WORKBOARD.md](../../docs/WORKBOARD.md). |
| **Never** | Product source under `docs/`; compile anything under `docs/` as this binary |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.3.1 | Shipped `deb13` packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 1.3.0 | This repository: core / host / payload; shipped `deb13` GTK host; host path allowed, not scaffolded (2026-10-24) |
| 1.2.1 | Never: no product compile under `docs/` (wrapper tree retired) (2026-09-11) |
| 1.2.0 | Source-layout row cites files.md (kit 2.14.0); **This repository** overlay (one GTK process; Nautilus separate; historical crates/ until P3) |
| 1.1.0 | Density restyle; rules unchanged |
| 1.0.0 | Extracted from RULES 1.4.1 for kit 2.0; data/contract rules moved to contracts.md |
