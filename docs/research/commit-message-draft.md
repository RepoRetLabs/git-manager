---
title: "Commit subject and comment draft from staged files"
description: Research map for a Rust-only draft shown as the GitHub composer's gray subject and comment placeholders. An untouched field commits that suggestion. Not a product promise and not an AI feature.
version: "1.3.2"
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
- Each empty field shows a `dim-label` label from [`composer_placeholder`](../../src/app/window/composer.rs), at the same size as typed text. The label is visible only while the buffer trim is empty. It is not part of the buffer until the edit icon copies it in. Reset clears that text.
- The subject field paints characters past [`COMMIT_SUBJECT_LIMIT`](../../src/git/mod.rs) (50) in red. That paint reads the buffer, not the placeholder. The comment is wrapped to [`COMMIT_BODY_WIDTH`](../../src/git/mod.rs) (72) at commit time.
- [`StatusEntry`](../../src/git/status.rs) records `Added`, `Modified`, `Renamed`, `Deleted`, or `Conflicted` for the index. `INDEX_RENAMED` is `Renamed`, with `renamed_from` set to the old path. A separate add and delete stay two rows.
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

Typing does not edit the suggestion in place. The first character hides that field's hint. The other field stays gray. Promoting the hint into the buffer on focus would make it look typed, so the draft stays a label until the user types or clicks that field's edit icon. The icon copies only that field's suggestion. A field with no suggestion shows an add icon, which places the cursor and does not write the field name.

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

`INDEX_RENAMED` is [`StatusKind::Renamed`](../../src/git/status.rs). The draft verb is `rename`, and the subject names the old file and the new file when `renamed_from` is set. A separate add and a separate delete stay `add` and `remove`. Those two rows can be unrelated files. Worktree renames stay a delete plus an untracked file until they are staged, so stage and discard still see both paths.

## Suggested pure functions

Keep the draft out of GTK. Suggested home: `src/git/commit.rs`, next to `format_commit_message`.

| Function | Role |
|----------|------|
| `commit_draft(staged) -> CommitDraft` | Returns a committable subject and a comment. Empty strings mean there is no draft |
| `commit_path_class(path) -> Docs / Test / Chore / Source` | Path rules above |
| `commit_scope(paths) -> Option<&str>` | Shared area token, or none |

`CommitDraft` is plain strings. Tests can use tables of `StatusEntry` values and assert the subject, with no repository and no network.

## Order of operations

Two shippable steps. Do not start the second until the first exits. Do not split the second into a release that commits the hint while the gray label still says **Commit subject**.

Rename detection stays out of both steps. `INDEX_RENAMED` remains `Modified`.

### Step 1 — pure draft

No GTK. No composer change. A commit still ignores the gray labels.

1. Add `commit_path_class`, `commit_scope`, and `commit_draft` in [`src/git/commit.rs`](../../src/git/commit.rs). Input is staged [`StatusEntry`](../../src/git/status.rs) values only. Drop unstaged-only rows. `Conflicted` returns no draft.
2. Subject rules in [Subject](#subject). Comment rules in [Comment](#comment). Subject is never empty when a draft exists. Cap the subject at 50 characters. Cap the comment to the lines that fit the comment box, with `and N more` inside that cap.
3. Table tests in [`src/git/tests.rs`](../../src/git/tests.rs), no repository and no network. Minimum rows:
   - one doc added, modified, and removed
   - one test file
   - one chore file (`Cargo.toml`)
   - one product `.rs` file, no `feat` / `fix` / `refactor`
   - three docs in one area, one verb
   - add plus update, comment lists both verbs
   - product source plus a markdown file, no guessed type
   - two top-level areas
   - subject longer than 50 characters shortens without going empty
   - 20 paths, comment ends with `and N more` inside the line cap
   - conflict, and a set with nothing staged, return no draft
4. One row in [`src/git/README.md`](../../src/git/README.md) for the new functions.

**Exit.** `cargo test --all-targets` covers `commit_draft`. The composer text is unchanged. Do not edit CLI-GUIDE yet.

**Deny.** Guessing `feat`, `fix`, or `refactor`. Treating a delete plus an add as a rename. Reading file bytes. Calling a model.

### Step 2 — placeholder and commit, one change set

The gray label and the saved message start in the same commit. [`update_commit_sensitive`](../../src/app/window/files_changes.rs) currently disables **Commit** when the subject buffer is empty. Wiring the message without that check leaves the hint visible and the button dead.

1. Placeholder visibility in [`composer.rs`](../../src/app/window/composer.rs) follows trim-empty, not raw character count. Spaces alone keep the gray label.
2. Comment placeholder wraps to the field width, starts at the top, and uses `dim-label` at the same size as typed text. Subject placeholder stays one line.
3. On each `refresh_changes`, stage rows only. If the index has a conflict, or [`merge_in_progress`](../../src/git/mod.rs) is true, or nothing is staged, set the labels back to **Commit subject** and **Commit comment**. Otherwise set them from `commit_draft`. Do not write the buffers.
4. `commit_message` uses the buffer when its trim is non-empty, otherwise that field's draft, recomputed from the current index. Do not reuse a string saved at paint time.
5. `update_commit_sensitive` treats a non-empty draft subject as a subject. **Commit** and Ctrl+Enter enable when files are staged and the effective subject is non-empty.
6. [`confirm_commit`](../../src/app/window/repo_watch.rs) uses `commit_message` only to refuse an empty subject. The dialog body does not quote that message. After step 4, the empty check must use the effective message, and the dialog body must quote the subject and comment that will be written. The empty-subject toast stays for a staged set that has no draft and no typed subject.
7. Undo last commit still writes the buffers. The gray labels hide because the buffers are non-empty.
8. Source tests: placeholder hides only when trim is non-empty; `commit_message` substitutes the draft; sensitivity allows an empty buffer when the draft subject is non-empty; refresh does not call `set_text` on the composer buffers.
9. Same change set: [CLI-GUIDE](../../CLI-GUIDE.md) composer paragraph, `CHANGELOG.md`, and the window catalog row for `files_changes.rs` / `composer.rs`.

**Exit.** An empty subject and comment commit the gray text. Typing in one field keeps the other gray and commits the mix. A conflict, a merge, and an empty index keep the field names. Undo last commit still restores the old message. Declared gates: `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit --no-fetch`.

**Deny.** Inserting the hint into the buffer on focus. A release where the commit uses the hint before the label shows it. A comment longer than the visible box. AI disclosure trailers on a path draft.

### Step 3 — rename kind

`INDEX_RENAMED` is `Renamed`. `commit_draft` uses `rename`. This change set is the status flag plus that verb. It does not pair an add with a delete.

## Document history

| Version | Notes |
|---------|--------|
| 1.3.2 | The suggestion matches typed size. Reset clears an edited field. Commit stays at the bottom right (2026-10-03) |
| 1.3.1 | An edit icon copies one field's suggestion into the buffer. An add icon only places the cursor (2026-10-03) |
| 1.3.0 | Step 3: `INDEX_RENAMED` is `Renamed` and the draft verb is `rename` (2026-10-03) |
| 1.2.0 | Implementation order: pure draft, then placeholder and commit together (2026-10-03) |
| 1.1.0 | The draft is the gray placeholder. An untouched field is what the commit saves (2026-10-03) |
| 1.0.0 | Map a Rust draft of subject and comment from staged paths (2026-10-03) |
