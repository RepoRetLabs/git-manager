---
title: "Commit subject and comment draft from staged files"
description: Research map for a Rust-only draft shown as the GitHub composer's gray subject and comment placeholders. An untouched field commits that suggestion. Not a product promise and not an AI feature.
version: "1.1.0"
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

The GitHub composer has **Commit subject** and **Commit comment**. A draft of both can be built in Rust from the staged index and shown in the gray placeholder already drawn over an empty field. No model call is required. If the user types nothing, that placeholder is the committed text. The draft can follow the conventional `type(scope): summary` shape in [versioning-and-git](../../kit/rules/versioning-and-git.md#commit-message-format) when the staged paths make the type obvious. It cannot honestly choose `feat`, `fix`, or `refactor`.

This note is **not** L4 and **not** a workboard program. Promote a product promise to [CLI-GUIDE](../../CLI-GUIDE.md) in the same change set as the composer behavior.

**Related:** [versioning-and-git](../../kit/rules/versioning-and-git.md) · [commit.rs](../../src/git/commit.rs) · [status.rs](../../src/git/status.rs) · [CLI-GUIDE](../../CLI-GUIDE.md)

## What the composer has today

- Subject and comment are plain text. Commit joins them with [`format_commit_message`](../../src/git/commit.rs) and commits the **index** only.
- Each empty field shows a `dim-label` `caption` label from [`composer_placeholder`](../../src/app/window/composer.rs). The label is visible only while the buffer has no characters. It is not part of the buffer, so a commit today ignores it.
- The subject field paints characters past [`COMMIT_SUBJECT_LIMIT`](../../src/git/mod.rs) (50) in red. That paint reads the buffer, not the placeholder. The comment is wrapped to [`COMMIT_BODY_WIDTH`](../../src/git/mod.rs) (72) at commit time.
- [`StatusEntry`](../../src/git/status.rs) already records `Added`, `Modified`, `Deleted`, or `Conflicted` for the index. `INDEX_RENAMED` is stored as `Modified`.
- Undo last commit writes the undone subject and comment into the buffers. Those are real characters, so the gray label hides.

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

Shape when the type is not known: a verb and a name, with no `feat`, `fix`, or `refactor`. An empty subject cannot be the commit. [`format_commit_message`](../../src/git/commit.rs) would keep the comment and the first comment line would become the subject.

| Staged set | Subject |
|------------|---------|
| One doc added | `docs(scope): add name` |
| One doc modified | `docs(scope): update name` |
| One doc removed | `docs(scope): remove name` |
| One test file, any single verb | `test(scope): add name` (or `update` / `remove`) |
| Several files, one verb, one scope | `docs(git): update 3 files` |
| One product source file | `update name` with no type |
| Several areas, or mixed product source and docs | `update 4 files` only when one verb covers every path. The comment names the paths |
| Any conflict staged | field-name placeholders. Commit already refuses a conflicted index |

`name` is the file name, not the full path. Scope comes from the parent area: `src/git/` → `git`, `src/github/` → `github`, `src/app/window/` → `window`, `kit/rules/` → `rules`. Omit scope when the files do not share one area.

The whole subject must fit in 50 characters. The red overflow paint does not run on the gray label, so a long suggestion would be committed without looking too long. If `type(scope): verb name` is longer, drop the scope first, then shorten to `type: verb name`. The last resort is `update name` with no type. The subject placeholder is never empty while a draft exists.

## Comment

The comment lists what the subject cannot name. One file whose subject already says `add name` gets an **empty** comment. That matches the kit rule that a body is optional when the subject alone names the staged action.

| Staged set | Comment |
|------------|---------|
| One file, subject filled | empty |
| One product source file | empty. The subject already says `update name` |
| Many files | one line per path, `add`, `update`, or `remove`, then the repo-relative path |
| More than 12 paths | the first 12 lines, then `and N more` |

Lines wrap at 72 characters when the commit is saved. The draft should already use short lines so the composer matches the saved message.

Do not paste a diff. Do not add `Assisted-by`. A path draft is not AI assistance. Trailers stay the caller's job when a model actually edits the tree.

## Placeholder, not typed text

The suggestion replaces the gray **Commit subject** and **Commit comment** labels. It uses that same `dim-label` color. It is not written into the buffer.

| Field | What the user sees | What a commit uses |
|-------|--------------------|--------------------|
| Buffer trim is empty | Gray suggestion, or the field name when there is no draft | The suggestion, recomputed from the index at commit time |
| Buffer trim is not empty | The typed characters, normal color | Those characters |

The two fields are separate. A typed subject keeps a gray comment, and the commit uses the typed subject plus the comment suggestion. Spaces alone count as empty: the gray label stays, and the commit uses the suggestion.

The confirm dialog must show that same pair. A dialog that reads only the buffers would ask to commit a blank subject while the gray text is what will be saved.

Typing does not edit the suggestion in place. The first character hides that field's hint. The other field stays gray. Promoting the hint into the buffer on focus would make it look typed, so the draft stays a label until the user types.

Undo last commit fills the buffers. The gray labels hide, and the commit uses the restored message.

Nothing staged, a conflict, or a merge in progress (`MERGE_HEAD`) keeps the field-name placeholders. A merge message is not a list of paths.

## What the user must be able to see

The gray comment is a `GtkLabel` over the text view. It does not scroll with the comment. A 12-line suggestion would commit lines the box never showed.

The comment suggestion is capped to the lines that fit in the comment area, and `and N more` is inside that cap. The subject suggestion is one line of at most 50 characters. The string on screen for an empty field is the string in the commit.

Recompute the draft when the staged set changes. Paint it into the labels. At commit time, call the same function again so a refresh that has not painted yet cannot save a stale hint. Do not recompute on a timer.

## Single file and many files

One file is the case the subject can finish: type if known, one verb, one name.

Many files share a subject only when they share one verb and one scope **and** the type is `docs`, `test`, or `chore`. The comment then names each path. Mixed verbs (`add` plus `update`) keep the comment as the list and use a subject only when one verb covers every path.

Product source plus its docs in one commit is a normal same-change-set pair. The type is still unknown, because the source file might be a fix, a feat, or a refactor. The subject is the shared verb and a count. The comment lists both paths. The user can type a `fix` or `feat` subject over the hint.

## Rename

A rename is predictable once `INDEX_RENAMED` is its own kind. Today it arrives as `Modified`, so the draft would say `update`. Splitting that flag is a small status change and does not need a model. Until then, do not invent `rename` from two separate add and delete rows: those can be unrelated files.

## Suggested pure functions

Keep the draft out of GTK. Suggested home: `src/git/commit.rs`, next to `format_commit_message`.

| Function | Role |
|----------|------|
| `commit_draft(staged) -> CommitDraft` | Returns a committable subject and a comment. Empty strings mean there is no draft |
| `commit_path_class(path) -> Docs / Test / Chore / Source` | Path rules above |
| `commit_scope(paths) -> Option<&str>` | Shared area token, or none |

`CommitDraft` is plain strings. Tests can use tables of `StatusEntry` values and assert the subject, with no repository and no network.

## What a later product change would touch

- `src/git/commit.rs` and `src/git/tests.rs` for the draft.
- `src/git/status.rs` only if rename becomes its own kind.
- The placeholder labels in `src/app/window/composer.rs` and `src/app/window/files_changes.rs`. Empty buffers stay empty. Commit and the confirm dialog substitute the draft for a field whose trim is empty.
- [CLI-GUIDE](../../CLI-GUIDE.md) and `CHANGELOG.md` when the composer starts filling text. Not before.

## Document history

| Version | Notes |
|---------|--------|
| 1.1.0 | The draft is the gray placeholder. An untouched field is what the commit saves (2026-10-03) |
| 1.0.0 | Map a Rust draft of subject and comment from staged paths (2026-10-03) |
