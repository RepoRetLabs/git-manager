---
title: "src/git/"
description: Catalog of local git2 noun leaves (align, resolve, walk, status, commit, conflict, discard, file_restore, hunk, stash, remote, reset, restore). Open when changing Git contracts; not GitHub HTTP.
version: "1.2.80"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-12-26"
---

# src/git/

Local Git via distro libgit2. Continuity: [continuity.md](../../docs/project_build/continuity.md). Callers still use `crate::git::*`.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Crate docs, consts, re-exports |
| `align.rs` | Before/after line align and hunk marks. Show line changes keeps two lines above and below a change. Conflict compare records each display line's base anchor |
| `resolve.rs` | Worktree resolve, open, init, identity, `ensure_local_git_identity` (local name/email when signature missing), clone progress, anonymous public clone (no credentials). A chosen snapshot checks that commit out at the stored depth and records whether it is the tip |
| `walk.rs` | Commit/branch list, paged `CommitWalkPage`, preview, file sides, path log |
| `status.rs` | Worktree status, stage/unstage, sidebar default, HEAD time. Lists `.git-mgr/data` and hides the rest of `.git-mgr` |
| `line_stats.rs` | Unstaged and Staged line counts, and one worktree review against the last commit. The review skips `.git-mgr`. Unstaged and Staged still count `.git-mgr/data` |
| `staged_set.rs` | Staged set aside and restored byte for byte; Pull, creation commit |
| `staged_choice.rs` | R9.4 chooser at the git level: Keep mine, Take theirs, Open in editor (staged-only conflict), plus the two sides' sizes. |
| `commit.rs` | Commit message draft from staged paths, and the confirmed index commit. |
| `mgr_commit.rs` | `commit_mgr_data_paths` commits paths under `.git-mgr/data` only, restores the staged set, and ends with `Generated-by: Git Manager`. |
| `conflict.rs` | Merge-conflict regions, side choices, the Use both result, and side dates with or without MERGE_HEAD. |
| `discard.rs` | Unstaged worktree restore from the index (one path or all) |
| `file_restore.rs` | Copy blob at commit onto jailed worktree (unstaged); `load_commit_blob_bytes` for History media |
| `hunk.rs` | git2 hunk list; stage, unstage, and discard one hunk |
| `stash.rs` | git2 stash save (staged paths only), one or many status paths as one stash, list with files, pop, drop, one-path unstash, one-path drop, and bulk keep-side for selected Unstash |
| `remote.rs` | Remotes, fetch, push, pull (`PullError::StagedOverlap`), and unpublished ahead/behind. A stored depth fetches that tip and does not walk commits that were never stored. A pinned clone reports no behind count. The History dropdown uses parents already stored when they cover the new step, and fetches only the rest. A missing parent on another ref is sealed before that fetch, so the step does not stop on an object that was never stored. A lower step writes the shallow boundary. Files and the pin stay. Choosing a snapshot date checks that commit out, keeps the depth, and pins an older commit. Use current checks out the advertised tip and leaves it unpinned. The push button keeps the step name, such as Pushing 3 / 10. Clone lives in `resolve.rs`. |
| | A linked clone is `PushReadiness::Refused` before ahead/behind, so every remote stays blocked. |
| `reset.rs` | Soft undo last unpublished commit; `tip_unpublished_from_readiness` (Ahead / NoUpstream); preview of tip + subject, comment, and paths; stashes overlapping uncommitted edits |
| | A linked-clone `Refused` is not an unpublished tip, so soft undo stays hidden. |
| `restore.rs` | Restore local branch to a commit |
| `tests.rs` | git2 walk/status/restore/commit/discard/file_restore/hunk/stash/reset tests (`#[cfg(test)]`) |

In `resolve.rs`, a stop during transfer is reported as "clone cancelled".

`commit_mgr_data_paths` is the entry for an automatic `.git-mgr/data`
commit. A path outside that directory is an error and nothing is
written. It waits without writing when identity is unset, HEAD is
detached, or the repository is busy, conflicted, or index-locked.
Missing paths are skipped. The tree is HEAD plus those paths. The
user's staged set is restored byte for byte. Author and committer are
the repository signature.

In `status.rs`, a staged rename is one `Renamed` row with `renamed_from` (unstaging restores both).
Ignored paths are not collected. Files dimming reads the index and ignore rules.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.

## Document history

| Version | Notes |
|---------|--------|
| 1.2.80 | A history step uses commits already stored. A fetch seals missing parents first, so a hole in another ref does not fail the step (2026-12-26) |
| 1.2.79 | Use current checks out the advertised tip and leaves it unpinned (2026-12-26) |
| 1.2.78 | Choosing a snapshot date checks that commit out and pins it when it is not the tip (2026-12-26) |
| 1.2.77 | A lower history depth writes the shallow boundary. Restore Link still accepts that repository (2026-12-26) |
| 1.2.74 | A chosen snapshot clones that commit at the stored depth. The tip stays unpinned (2026-12-26) |
| 1.2.73 | Update from source fetches a stored depth and does not count commits that were never stored (2026-12-26) |
| 1.2.72 | Show line changes keeps two lines above and below a change (2026-12-08) |
| 1.2.71 | Show line changes keeps two lines above a change (2026-12-08) |
| 1.2.70 | The worktree review skips `.git-mgr`. Unstaged and Staged still count `.git-mgr/data` (2026-12-07) |
| 1.2.69 | Catalog `line_stats.rs`: side counts and one worktree review against the last commit (2026-12-07) |
