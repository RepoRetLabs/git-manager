---
title: "docs/resources/"
description: Curated Debian policy maps, the cargo command sheet, and external citations for Git Manager. Guidance only; not L4 product contracts.
version: "1.0.2"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/ai-docs-workspace.md
  - ./debian-application-policy.md
  - ./debian-os-policy.md
  - ../../SECURITY.md
last_updated: "2026-12-24"
---

# docs/resources/

Curated resources for AI: in-repo paths and external citations with purpose.

**Policy:** [ai-docs-workspace](../../kit/rules/ai-docs-workspace.md)

**Related:** [ai-docs-workspace](../../kit/rules/ai-docs-workspace.md) · [debian-application-policy.md](./debian-application-policy.md) · [debian-os-policy.md](./debian-os-policy.md) · [SECURITY.md](../../SECURITY.md)

## Conventions

- Prefer few high-signal links over large dumps.
- External URLs are **citations (guidance only)**—L4 wins on conflict.
- No secrets; no remote overlays as law.

## In-repo

| Path | Purpose |
|------|---------|
| [cargo.md](./cargo.md) | Cargo compile, certify, and the `git-mgr` test report |
| [debian-application-policy.md](./debian-application-policy.md) | Debian application packaging map (not L4 for this product) |
| [debian-os-policy.md](./debian-os-policy.md) | Debian OS / FHS / archive map (not L4 for this product) |
| [kit/RULES.md](../../kit/RULES.md) | Maintenance hub / authority map |
| [SECURITY.md](../../SECURITY.md) | Product trust boundary |
| [certification/README.md](../../certification/README.md) | Pre/post compile self-attestation (pair when recipes exist) |
| [docs/concept/PLAN-CONCEPT.md](../concept/PLAN-CONCEPT.md) | Planned architecture |
| [docs/gnome-app-wrapper/README.md](../gnome-app-wrapper/README.md) | Retired wrapper pointer (not a second app) |

## External (citations)

| URL | Purpose | Trust note |
|-----|---------|------------|
| https://www.debian.org/doc/debian-policy/ | Debian Policy Manual | Guidance; packs above cite specific chapters |
