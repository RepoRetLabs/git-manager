# AGENTS.md

Instructions for **coding agents** working in this repository. Humans use the root README.

This project uses **repo-kit**. Portable law is under `kit/`. This file is a **pointer** (L0). Do not treat it as a second RULES tree.

## Open first

1. `kit/RULES.md` — authority map, Must / Must not, operator checklist, kit baseline.
2. Language surface inventory in that hub — **declared** style and SAST gates only. Empty inventory ⇒ no pylint / rustfmt / clang / Bandit / cargo-audit / cppcheck.
3. `kit/rules/contracts.md` — one canonical owner; update that owner in the **same change set** as behavior.
4. `SECURITY.md` — privacy, credentials, v1 local-only and read-only. Do not paste the trust table here.
5. `docs/concept/PLAN-CONCEPT.md` — planned architecture (not L4 product behavior until crates exist).
6. `docs/gnome-app-wrapper/README.md` — GNOME application starter; copy-out, do not compile as this product.

## Working memory

- Multi-phase work: `docs/WORKBOARD.md`. Primary program **foundations-v1**; annex `docs/plan/foundations-v1/OOO.md`. Continue the `active` phase. Do not keep the only plan in chat.
- Research / build notes: root `docs/` (`kit/rules/ai-docs-workspace.md`). Index: `docs/README.md`. Promote durable promises to L4 owners.
- Debian maps under `docs/resources/` are resources, not L4.

## Agent Instruct (only if present)

If root `PLAN.md` has an **Agent models** section **or** `kit/agents/generated/` has packs:

- Follow `kit/agents/OPS.md` (one primary pack; L4 wins).
- If work is isolated to a helper: parent owns complete, CHANGELOG, Progress Tracker, and the workboard; child returns files and gates only.
- `compose_with` means at most one extra concern — never the full catalog.

If neither PLAN Agent models nor generated packs exist: **skip Instruct**. Use `kit/RULES.md` only.

## Do not

- Invent tools, folders, or gates that are not in the inventory / verification table.
- Paste `kit/rules/*` or pack bodies into this file.
- Create host trees (`.claude/`, `.cursor/`, Copilot instruction matrices, …) without evidence that host is in use.
- Claim complete if a **declared** Domain A/B gate was skipped or failed.
- Gitignore `certification/last_certification.*` when the folder is maintained; treat certification as a product launcher.
- Treat `docs/resources/debian-*-policy.md`, `docs/concept/PLAN-CONCEPT.md`, or `docs/gnome-app-wrapper/` as shipping product contracts.
- Store credentials in the app, open Git network in v1, or execute repo hooks to render history.

## Project

- **Name:** Git Manager
- **Git:** default branch `main`; commit law `kit/rules/versioning-and-git.md`
- **Verify (if declared):** author checklist in `kit/MARKDOWN-STANDARD.md` (empty language inventory); trust edits also check `SECURITY.md`; certification: `certification/README.md`
