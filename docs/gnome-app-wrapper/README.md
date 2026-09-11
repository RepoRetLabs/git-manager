---
title: "GNOME application wrapper"
description: Retired copy-out starter. Git Manager lives at the product root; docs/ is not a second app.
version: "1.1.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../README.md
  - ../concept/PLAN-CONCEPT.md
  - ../../kit/RULES.md
  - ../../README.md
  - ../../CLI-GUIDE.md
last_updated: "2026-09-11"
---

# GNOME application wrapper

This folder **was** a copy-out GTK 4 + libadwaita starter (`tree/`). Git Manager already instantiated it at the product root. The copy-out tree is **removed** so `docs/` is not a second Cargo/meson app.

Do **not** compile anything under `docs/` as this product. Living code: [src/](../../src/). Architecture: [PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md). GUI/CLI: [CLI-GUIDE.md](../../CLI-GUIDE.md).

Working identity (never `org.gnome.*`, never the old dummy `io.example.App`): `io.github.gitmanager.GitManager` / `git-mgr` / `/io/github/gitmanager/GitManager/`.

For another native GNOME app, copy from **this** product root (`meson.build`, `src/`, `data/`), not from `docs/`.

**Related:** [docs index](../README.md) · [PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md) · [kit/RULES.md](../../kit/RULES.md) · [landing README](../../README.md)

---

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | Retired `tree/`; pointer only (org-v1 P7) (2026-09-11) |
| 1.0.0 | Initial extract from Markdown Editor application wrapper; Git Manager retargets related paths to this repo |
