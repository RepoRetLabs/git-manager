---
title: "Commit subject and comment draft from staged files"
description: Research map for a Rust-only draft of the GitHub composer subject and comment from staged paths. Not a product promise and not an AI feature.
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ../../kit/rules/versioning-and-git.md
  - ../../src/git/commit.rs
  - ../../src/git/status.rs
  - ../../CLI-GUIDE.md
last_updated: "2026-10-03"
---

# Commit subject and comment draft from staged files

The GitHub composer has **Commit subject** and **Commit comment**. A draft of both can be built in Rust from the staged index. No model call is required. The draft can follow the conventional `type(scope): summary` shape in [versioning-and-git](../../kit/rules/versioning-and-git.md#commit-message-format) when the staged paths make the type obvious. It cannot honestly choose `feat`, `fix`, or `refactor`.

This note is **not** L4 and **not** a workboard program. Promote a product promise to [CLI-GUIDE](../../CLI-GUIDE.md) in the same change set as the composer behavior.

**Related:** [versioning-and-git](../../kit/rules/versioning-and-git.md) · [commit.rs](../../src/git/commit.rs) · [status.rs](../../src/git/status.rs) · [CLI-GUIDE](../../CLI-GUIDE.md)

## What the composer has today

- Subject and comment are plain text. Commit joins them with [`format_commit_message`](../../src/git/commit.rs) and commits the **index** only.
- The subject field paints characters past [`COMMIT_SUBJECT_LIMIT`](../../src/git/mod.rs) (50) in red. The comment is wrapped to [`COMMIT_BODY_WIDTH`](../../src/git/mod.rs) (72) at commit time.
- [`StatusEntry`](../../src/git/status.rs) already records `Added`, `Modified`, `Deleted`, or `Conflicted` for the index. `INDEX_RENAMED` is stored as `Modified`.
- Undo last commit writes the undone subject and comment back into the composer. A draft must not replace that text.

## What can be decided from paths

Use **staged** rows only. Unstaged and untracked files are not in the commit.

| Question | Signal | Result |
|----------|--------|--------|
| Type `docs` | Every staged path is a doc path | Yes |
| Type `test` | Every staged path is a test path | Yes |
| Type `chore` | Every staged path is packaging, lockfile, or ignore hygiene | Yes |
| Type `feat` / `fix` / `refactor` | A product source file is staged | No. The diff does not say whether behavior is new, wrong, or unchanged |
| Scope | Longest shared directory, mapped to a short token | Yes when one area owns the set |
| Verb | All added, all removed, or all modified | Yes |
| One file vs many | Staged count | Yes |
| Why the edit exists | File bytes or names | No |

Doc paths: `*.md`, `docs/`, `kit/`, root `README.md`, `CLI-GUIDE.md`, `SECURITY.md`, `CHANGELOG.md`, `AGENTS.md`.

Test paths: `**/tests.rs`, `*_tests.rs`, `tests/`, `src/**/tests/`.

Chore paths: `Cargo.toml`, `Cargo.lock`, `meson.build`, `debian/`, `.gitignore`, `clippy.toml`, `rustfmt.toml`. A `CHANGELOG.md` edit that only records a version stays `docs`, matching the kit rule that docs-only changes use `docs`.

Product source is everything else under `src/` that is not a test path. One product source file in the set blocks `docs`, `test`, and `chore`.

## Subject

Shape when the type is known:

```text
type(scope): verb name
```

Shape when the type is not known: leave the subject **empty** and fill only the comment. A guessed `fix` or `feat` would fail the kit rule that the type matches the staged files.

| Staged set | Subject |
|------------|---------|
| One doc added | `docs(scope): add name` |
| One doc modified | `docs(scope): update name` |
| One doc removed | `docs(scope): remove name` |
| One test file, any single verb | `test(scope): add name` (or `update` / `remove`) |
| Several files, one verb, one scope | `docs(git): update 3 files` |
| Several areas, or any product source | subject left empty |
| Any conflict staged | no draft. Commit already refuses a conflicted index |

`name` is the file name, not the full path. Scope comes from the parent area: `src/git/` → `git`, `src/github/` → `github`, `src/app/window/` → `window`, `kit/rules/` → `rules`. Omit scope when the files do not share one area.

The whole subject must fit in 50 characters. If `type(scope): verb name` is longer, drop the scope first, then shorten to `type: verb name`. If it still does not fit, leave the subject empty and keep the detail in the comment.

## Comment

The comment lists what the subject cannot name. One file whose subject already says `add name` gets an **empty** comment. That matches the kit rule that a body is optional when the subject alone names the staged action.

| Staged set | Comment |
|------------|---------|
| One file, subject filled | empty |
| One file, subject empty (product source) | `update src/git/remote.rs` |
| Many files | one line per path, `add`, `update`, or `remove`, then the repo-relative path |
| More than 12 paths | the first 12 lines, then `and N more` |

Lines wrap at 72 characters when the commit is saved. The draft should already use short lines so the composer matches the saved message.

Do not paste a diff. Do not add `Assisted-by`. A path draft is not AI assistance. Trailers stay the caller's job when a model actually edits the tree.

## When to write it into the composer

| Composer state | Action |
|----------------|--------|
| Subject and comment both empty, and the staged set just changed | Fill from this draft |
| Text still equals the previous draft, and the staged set changed | Replace with the new draft |
| User typed anything else, including an undone commit message | Leave it |
| Nothing staged, or a conflict is staged | Clear a previous draft only. Leave typed text |

Recompute from `load_status` when the index changes. Do not recompute on a timer.

## Single file and many files

One file is the case the subject can finish: type if known, one verb, one name.

Many files share a subject only when they share one verb and one scope **and** the type is `docs`, `test`, or `chore`. The comment then names each path. Mixed verbs (`add` plus `update`) keep the comment as the list and use a subject only when one verb covers every path.

Product source plus its docs in one commit is a normal same-change-set pair. The type is still unknown, because the source file might be a fix, a feat, or a refactor. The comment lists both paths. The subject stays empty until the user chooses the type.

## Rename

A rename is predictable once `INDEX_RENAMED` is its own kind. Today it arrives as `Modified`, so the draft would say `update`. Splitting that flag is a small status change and does not need a model. Until then, do not invent `rename` from two separate add and delete rows: those can be unrelated files.

## Suggested pure functions

Keep the draft out of GTK. Suggested home: `src/git/commit.rs`, next to `format_commit_message`.

| Function | Role |
|----------|------|
| `commit_draft(staged) -> CommitDraft` | Returns subject and comment. Empty subject means the type is not known |
| `commit_path_class(path) -> Docs / Test / Chore / Source` | Path rules above |
| `commit_scope(paths) -> Option<&str>` | Shared area token, or none |

`CommitDraft` is plain strings. Tests can use tables of `StatusEntry` values and assert the subject, with no repository and no network.

## What a later product change would touch

- `src/git/commit.rs` and `src/git/tests.rs` for the draft.
- `src/git/status.rs` only if rename becomes its own kind.
- The GitHub composer refresh in `src/app/window/files_changes.rs`, and only when the fields are empty or still hold the last draft.
- [CLI-GUIDE](../../CLI-GUIDE.md) and `CHANGELOG.md` when the composer starts filling text. Not before.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.0 | Map a Rust draft of subject and comment from staged paths (2026-10-03) |
