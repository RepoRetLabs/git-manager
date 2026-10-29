---
title: "P02 scaffold: Cargo project and module skeleton"
description: "Procedure and checklist for P02 of kit-cli-v0.1: create the Cargo project with a rustup-pinned toolchain, the fifteen handoff modules, the README, the approved crate list, and the embedded kit 3.11.0 behind a version constant."
version: "0.1.0"
status: draft
doc_type: other
related:
  - HANDOFF.md
  - P01-specify.md
  - P03-normalize.md
  - P09-test.md
  - ../../../WORKBOARD.md
last_updated: "2026-10-25"
---

# P02 scaffold: Cargo project and module skeleton

Procedure and checklist for P02 of kit-cli-v0.1: create the Cargo project with a rustup-pinned toolchain, the fifteen handoff modules, the README, the approved crate list, and the embedded kit 3.11.0 behind a version constant.

**Related:** [handoff](HANDOFF.md) · [P01](P01-specify.md) · [P03](P03-normalize.md) · [P09](P09-test.md) · [workboard](../../../WORKBOARD.md)

## Scope

Handoff required artifact (b): "A Cargo project with rust-toolchain.toml pinned (use rustup; don't rely on Debian's rustc), the modules above, and a README." Plus the embed rule from OUT OF SCOPE: "Embed kit 3.11.0 @ 9b44f1a for now, behind a version constant so it can be swapped later."

Location: `/home/stubb/code/kit-cli` on Shaine's Debian laptop. Depends on P01 being `done`.

## Approved inputs

- **Modules:** `cli`, `config`, `lock`, `facts`, `interview`, `plan`, `journal`, `render`, `normalize`, `frontmatter`, `mdcheck`, `qa/integrity`, `qa/rules`, `qa/report`, `fsio`.
- **Crates:** `clap`, `serde`, `toml_edit`, `minijinja`, `include_dir` or `rust-embed`, `blake3` or `sha2`, `pulldown-cmark`, `ignore`, `similar`, `tempfile`, `thiserror`, `anyhow`. Dev: `insta`, `assert_cmd`.
- **Not a dependency:** `serde_yaml` (deprecated; position 5 prefers a small hand-rolled restricted parser).
- **Embedded kit:** repo-kit 3.11.0 = `main` @ `9b44f1a`, behind a version constant.
- **Binary name:** the handoff invokes `repo-kit answer <id> <value>`, so the binary is `repo-kit`.

## Procedure

1. Install or select the toolchain through rustup. Do not use Debian's packaged `rustc`. Write `rust-toolchain.toml` pinning an exact toolchain version (the handoff does not name one; record the chosen version for P10).
2. Create the Cargo project with a `repo-kit` binary.
3. Add exactly the approved crates. Where the handoff offers a choice (`include_dir` or `rust-embed`; `blake3` or `sha2`), pick one and record it for P10 and in the specs from P01 (hash algorithm goes in the lock format).
4. Create the fifteen module files as compiling stubs: `src/cli.rs`, `src/config.rs`, `src/lock.rs`, `src/facts.rs`, `src/interview.rs`, `src/plan.rs`, `src/journal.rs`, `src/render.rs`, `src/normalize.rs`, `src/frontmatter.rs`, `src/mdcheck.rs`, `src/qa/integrity.rs`, `src/qa/rules.rs`, `src/qa/report.rs`, `src/fsio.rs` (Rust module layout; `qa` is a parent module).
5. Embed the kit 3.11.0 @ `9b44f1a` content needed for copied, rendered, and seeded files, obtained read-only from the public repo. Expose its version and source commit through one constant so a later kit can be swapped in.
6. Wire `clap` subcommands for the v0.1 commands and flags as stubs that match `CLI-GUIDE.md` (no behavior yet).
7. Write the root `README.md`. Under kit 3.11.0 `MARKDOWN-STANDARD.md`, a root `README.md` is a landing README: no frontmatter, `## Overview` then `## Operator prompts`. Follow kit-cli's own conventions if they differ, and note it for P10.

## Must not

- Add crates outside the approved list (other than what the approved crates pull transitively).
- Depend on `serde_yaml`.
- Fetch the kit at runtime; it is embedded.
- Edit the repo-kit repository.

## Checklist (declared checks)

- [ ] `rustup show active-toolchain` reports the version pinned in `rust-toolchain.toml`, and the toolchain path is under `~/.rustup`, not `/usr/bin/rustc`.
- [ ] `test -f rust-toolchain.toml && test -f Cargo.toml && test -f README.md` exits 0.
- [ ] `cargo build` exits 0.
- [ ] All fifteen module files exist: `for m in cli config lock facts interview plan journal render normalize frontmatter mdcheck qa/integrity qa/rules qa/report fsio; do test -f src/$m.rs || echo missing $m; done` prints nothing.
- [ ] `cargo tree --depth 1` lists only approved crates (one of each either/or pair) and no `serde_yaml`.
- [ ] `cargo run -- --help` exits 0 and lists `adopt`, `answer`, `qa`, `status`, `regen`, `eject`, `fmt`.
- [ ] A test asserts the embedded kit constant reports version `3.11.0` and commit `9b44f1a` (declared name: `cargo test --lib embedded_kit_version`).
- [ ] `README.md` exists with one H1, and (if following the kit landing shape) has `## Overview` before `## Operator prompts`.

## Done when

All checklist items pass. Set P02 to `done` on the board in the same change set. Do not commit; commits wait for the P10 report.
