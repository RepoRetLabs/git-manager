# AGENTS.md

Instructions for **coding agents** working in this repository. Humans use the root README.

This project uses **repo-kit**. Portable law is under `kit/`. This file is a **pointer** (L0). Do not treat it as a second RULES tree.

## Open first

1. `kit/RULES.md` — authority map, Must / Must not, operator checklist, kit baseline.
2. Language surface inventory in that hub — **declared** style and SAST gates only. Rust is declared: `cargo fmt --check`, kit clippy, `cargo audit`. Do not invent undeclared gates (`meson test` / `cargo test` are not Domain A/B). Wrapper under `docs/` is not a declared surface.
3. `kit/rules/contracts.md` — one canonical owner; update that owner in the **same change set** as behavior.
4. `SECURITY.md` — privacy, credentials, v1 local-only; Restore is confirmed. Do not paste the trust table here.
5. `docs/concept/PLAN-CONCEPT.md` — planned architecture (not a substitute for shipped L4).
6. `docs/gnome-app-wrapper/README.md` — GNOME application starter; copy-out, do not compile as this product.

## Working memory

- Multi-phase work: `docs/WORKBOARD.md`. **foundations-v1 is complete** (P0–P5). Annex `docs/plan/foundations-v1/OOO.md` is archaeology. **modes-v2** is the primary program ([modes-v2 OOO](docs/plan/modes-v2/OOO.md)); **M0–M2 are shipped**; empty home lists 5 recents (not Restore Session). Changes is local status/stage/confirmed commit. Conflicts is ours/theirs/result + confirmed write. **M3 tracker:** [docs/plan/modes-v2/m3.md](docs/plan/modes-v2/m3.md) (explicit fetch/push + live local refresh) — do not start until the board marks M3 `active`. Do not start F1 unless `active`. F1 is planned as worktree discovery (not `inode/directory`). Do not keep the only plan in chat.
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
- **Application ID / schema / icon:** `io.github.gitmanager.GitManager` (working ID; never `org.gnome.*`)
- **Project:** `git-manager`  
- **CLI binary:** `git-mgr`
- **GSettings path:** `/io/github/gitmanager/GitManager/`
- **Git:** default branch `main`; commit law `kit/rules/versioning-and-git.md`
- **Verify (if declared):** `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`; `cargo audit`. Docs: author checklist in `kit/MARKDOWN-STANDARD.md`; trust edits also check `SECURITY.md`; certification: `build-aux/certify.py` / [certification/README.md](certification/README.md)
