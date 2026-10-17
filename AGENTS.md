# AGENTS.md

Instructions for **coding agents** working in this repository. Humans use the root README.

This project uses **repo-kit**. Portable law is under `kit/`. This file is a **pointer** (L0). Do not treat it as a second RULES tree.

## Open first

1. `kit/RULES.md` — authority map, Must / Must not, operator checklist, kit baseline.
2. Language surface inventory in that hub — **declared** style and SAST gates only. Rust is declared: `cargo fmt --check`, kit clippy, `cargo audit`. Python (Nautilus extension): pylint + bandit. Do not invent undeclared gates (`meson test` / `cargo test` are not Domain A/B). A behaviour fix follows `kit/rules/testing.md` (fail-first proof; policy, not Domain A/B). Wrapper under `docs/` is not a declared surface.
3. `kit/rules/contracts.md` — one canonical owner; update that owner in the **same change set** as behavior.
4. `SECURITY.md` — privacy, credentials, v1 local-only; Restore is confirmed. Do not paste the trust table here.
5. `docs/concept/PLAN-CONCEPT.md` — shipped stack/layout (not CLI-GUIDE or SECURITY). GUI/CLI: `CLI-GUIDE.md`.
6. `docs/gnome-app-wrapper/README.md` — retired pointer; do not compile `docs/` as this product.

## Working memory

- Multi-phase work: `docs/WORKBOARD.md` (what is open). Archaeology: `docs/plan/archive/`. Never `MimeType=inode/directory`. Never call the projects folder a sandbox. Do not keep the only plan in chat.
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

## Signal borrows

Inside `connect_*` or other signal and callback closures, never pass `cell.borrow()` or `borrow_mut()` as a call argument or as an `if let` or `match` scrutinee. The guard lives until the end of the statement, so the cell stays borrowed while the call runs. Bind the value to a local first, then call.

## Project

- **Name:** Git Manager
- **Application ID / schema / icon:** `io.github.gitmanager.GitManager` (working ID; never `org.gnome.*`)
- **Project:** `git-manager`  
- **CLI binary:** `git-mgr`
- **GSettings path:** `/io/github/gitmanager/GitManager/`
- **Git:** default branch `main`; commit law `kit/rules/versioning-and-git.md`
- **Verify (if declared):** `cargo fmt --check`; kit clippy; `cargo audit`; pylint + bandit on `src/nautilus/`. Product edits also run `cargo test --all-targets` (**not** Domain A/B). A behaviour fix also follows [kit/rules/testing.md](kit/rules/testing.md) (policy, not Domain A/B). Docs: author checklist; GUI/CLI [CLI-GUIDE.md](CLI-GUIDE.md); trust [SECURITY.md](SECURITY.md); certification `src/build/certify.py`
