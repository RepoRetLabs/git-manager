# Memory
Notepad for this repository. Rewrite it freely. Keep it short. Track the user's intent and the direction of the work. Leave out phase logs.

Law: [kit/RULES.md](kit/RULES.md).

## Direction

`kit/` is a swappable module. `AGENTS.md`, `MEMORY.md`, `WORKBOARD.md`, and `ARCHITECTURE.md` keep their pointers. Purpose and framework stay in `ARCHITECTURE.md`.

## User Intent Notes

The user approved copying the matched module unchanged. Root `ARCHITECTURE.md` is `docs/library/frameworks/dev/rust_app/ARCHITECTURE.md` (Developer `dev/`, Rust native desktop). The module is a multi-crate egui workspace for Windows, macOS, and Linux. This tree is one GTK 4 crate, Debian only. Extra wishes stay in the summary sentence only.

The user then asked for an audit that the root file be inline with this repository. The audit found it is not: it still describes the generic module.

The user then said this is a Debian application and needs no Apple or Windows carveouts. Recommendation: leave `docs/library/frameworks/dev/rust_app/ARCHITECTURE.md` unchanged, and replace the root file with a Debian-only map after a reviewed draft. No empty Windows or macOS seats.

The user approved and authorized the draft. Root `ARCHITECTURE.md` is that Debian map. The research copy was removed. `docs/library/frameworks/dev/rust_app/ARCHITECTURE.md` stays the generic module. `docs/concept/PLAN-CONCEPT.md` stays the shipped UI note.

The user pointed at `docs/library/frameworks/dev/core-principles-of-application-architecture.md` (untracked). It orders work as vision (purpose, audience), then UI (feature, function), then work tree (codebase, dependencies). A feature or a behavior-changing refactor returns to purpose and audience before the tree changes. No edit was requested.

`kit/rules/git-commit.md` is the commit brief. The message procedure is `kit/skills/kit-commit/SKILL.md`. Citations now match: rules index 1.0.1, versioning 2.3.1, and `kit/RULES.md` 4.2.1. The commit-message owner in the authority map is the procedure.

The user instructed a commit of the kit adoption and root framework files, and not a merge. Leave `.git-mgr/` untracked. The in-progress merge of `9b44f1a` was aborted. Local `main` and `origin/main` remain diverged. That remote commit is still on GitHub.

Use `ai-toolkit` in this repository's document branding. Preserve actual repository names in catalog metadata.

Ctrl+Z follows `undo_chord`: the Files list restores the newest trash batch, and any other focus steps the open document. Ctrl+Y stays on the document. The user asked for this fix. `cargo check --bin git-mgr` passed. The test binary did not compile because `SECURITY.md`, `CLI-GUIDE.md`, and `CHANGELOG.md` are missing.
