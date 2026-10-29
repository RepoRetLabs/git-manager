---
title: "A-export — coder prompt (A0–A3)"
description: Self-contained builder prompt for the Export track (add zip, pack engine, size gate, Export menu). Copy into a coder; do not start B-track.
version: "1.0.0"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../README.md
  - ../OOO.md
  - ../a0.md
  - ../a1.md
  - ../a2.md
  - ../a3.md
  - ../../../../WORKBOARD.md
  - ../../../../research/archive/git-manager-feature-enhancement-list.md
last_updated: "2026-10-05"
---

# Export track (A0–A3) — coder prompt

Summary: Ship **Export** for Git Manager: declare the `zip` crate, build `src/pack/`, add the 24.9 MB size gate + exclude-git + closed-archive copy paths, then wire `win.export-repository` with a Save dialog, off-thread pack, toasts, and errors. Do **not** start Archive + Center (B0–B4).

Repo: `/home/stubb/code/git-manager` (Rust / GTK 4 + Libadwaita).
Program annex: `docs/plan/archive/archive-export-v1/` (OOO + a0–a3 trackers).
Phase backlog: `docs/research/archive/git-manager-feature-enhancement-list.md` § Phase 6.

## First step (required)

The working tree has **unrelated uncommitted icon-README work**. **Commit or stash that work before touching Export.** Do not mix those files into A0–A3 commits. Do not stash/commit unless you are the coder executing this prompt (planning agents leave it untouched).

## Context

- **Export ≠ Archive.** This prompt is Export only (A0→A3). Archive folder, Center footer, Restore, and Archive & Close are B-track.
- kit law: `kit/RULES.md` (declared crates only; no secrets; Domain B/A gates; conventional commits + AI disclosure trailers when assisted).
- Continuity: `docs/project_build/git-mgr-dir.md` — forced include `.git-mgr/data/**`; never tokens / worklist undo / github caches in packages.
- Live board: `docs/WORKBOARD.md` — mark each Ai `active` then `done`+SHA in the same change set as ship (parent may own board SHA timing per workboard rules).

## Locked decisions (Export-relevant)

1. Membership = sanitized `.git/` (objects, refs, HEAD, packed-refs, minimal config; strip hooks, `logs/`, credential helpers/secrets; index optional) + push-parity worktree (honor `.gitignore`/exclude) + **forced** `.git-mgr/data/**` (`icon.svg`, `about.json`, `README.md`) even when untracked or in `.git/info/exclude`.
2. Never pack caches, `worklist/undo.json`, or OAuth tokens.
3. Zip layout: put `.git-mgr/data/*` **first** and **STORE** them.
4. Off-thread pack; **atomic** temp + rename.
5. Final zip **> 24.9 MB** (decimal bytes) → Cancel / Save anyway / Export without Git history (worktree + `.git-mgr/data` only).
6. Closed archive: no reopen. Full export = byte-copy. Without-git = stream entries excluding `.git/**` (raw copy, **no recompress**).
7. Crates: declared **`zip`** only. No shell `tar`/`zip`/`git`. Not `git archive` alone. No `git bundle` (git2 0.20.2 has no usable API).
8. Entry: main menu `win.export-repository` (+ Center link hook). Save dialog `{name}.zip`.

## Slices (in order)

### A0 — add `zip`
**Done when:** `zip` is on workspace + package deps; `cargo check` resolves.
**Allow:** `Cargo.toml`, `Cargo.lock` via cargo. **Deny:** product `src/` logic, UI.
**Tests:** dep present; check clean.

### A1 — `src/pack/` engine
**Done when:** Membership walk + sanitized `.git/` + forced data/ + STORE-first + off-thread API + atomic write; unit tests green.
**Anchors:** `workdir::list_children`, `mgr::allow_files_rel`, `git::status::load_status`, `worktree/data.rs`.
**Tests:** forced data/ even if excluded; no hooks/logs/tokens; STORE order; atomic failure leaves no partial final.

### A2 — size gate + exclude-git + closed-archive copy
**Done when:** 24.9 MB decimal gate; without-git path; closed full byte-copy; closed without-git stream exclude `.git/**` without recompress.
**Tests:** threshold constant; omit `.git/**` keep data/; byte-identical full copy; no recompress on filtered copy.

### A3 — Export UI
**Done when:** `win.export-repository` + Save dialog + off-thread pack + gate choices + toasts/errors; CLI-GUIDE + CHANGELOG Export notes.
**Anchors:** `actions.rs` FileDialog (open-only today — add Save), `session_bind.rs`, menu chrome; Center link stub OK if B1 absent.
**Tests:** action sensitive with a target; proposes `name.zip`; oversize three choices; cancel/failure leaves no partial final zip.

## Guardrails

- Follow `kit/RULES.md` + `SECURITY.md`. No tokens in zips or logs.
- **Declared crates only** — add `zip` in A0 before using it.
- **No shell-out** to tar/zip/git.
- Do not edit Archive/Center product surfaces beyond a minimal Export menu + optional Center link hook.
- Do not touch unrelated uncommitted icon-README files (`src/app/help/**`, icon README generators, etc.) unless they are already cleanly committed/stashed away.
- Do not commit, push, or force-reset unless Shaine’s coder workflow says so for *your* Export commits; never rewrite unrelated WIP.
- Run declared gates before claiming a slice done: `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit --no-fetch` (especially after A0 lock change).
- Update slice tracker + board status when shipping each Ai.
- Stop after **A3**. Leave B0–B4 pending.

## Out of scope

Archive folder, XDG identity cache, Center stack/footer, Archive & Close, Restore/Delete, Phase 7 viewers, `.7z`/`.rar`, LFS, submodules, external zip import, `git bundle`.

