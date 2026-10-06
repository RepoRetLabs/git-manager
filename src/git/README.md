---
title: "src/git/"
description: Catalog of local git2 noun leaves (align, resolve, walk, status, commit, conflict, discard, file_restore, hunk, stash, remote, reset, restore). Open when changing Git contracts; not GitHub HTTP.
version: "1.2.55"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-10-06"
---

# src/git/

Local Git via distro libgit2. Continuity: [continuity.md](../../docs/project_build/continuity.md). Callers still use `crate::git::*`.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Crate docs, consts, re-exports |
| `align.rs` | Before/after line align and hunk marks; conflict compare (`align_commit_record`) highlights one commit against the merge base and records each display line's base anchor |
| `resolve.rs` | Worktree resolve, open, init, identity, `ensure_local_git_identity` (local name/email when signature missing), clone with object/checkout progress |
| `walk.rs` | Commit/branch list, paged `CommitWalkPage`, preview, file sides, path log |
| `status.rs` | Worktree status, stage/unstage, sidebar default, HEAD commit Unix time; omits `.git-mgr/`; a staged rename (`INDEX_RENAMED`) is one `Renamed` row with `renamed_from`, and unstaging that row restores both paths |
| `commit.rs` | Message wrap, split, and confirmed `commit_index`; `commit_draft` suggests a subject and comment from staged paths (a conflicted row is skipped so the other staged files still get a note) (`docs` / `test` / `chore` when every path is that class; no `feat` / `fix` / `refactor`); `commit_field_text` keeps typed text and uses that suggestion when the field is blank; `merge_commit_detail` adds `merge commit <local> & <pull>` to the comment when a Use both path is still staged (`staged_includes_merge_path`); a staged rename uses the verb `rename` (`renamed_from` to the new name) and an add plus a delete stays add and remove |
| `conflict.rs` | Conflict list, sides, marker blocks (`conflict_regions`, `render_conflict_choices`), optional hunk keep (`conflict_keep_hunks`, `render_kept_hunks` `starts` are byte offsets of each hunk in Result, `render_use_both`, `hunk_discard`, `next_hunk_index`, `hunk_line_sign`; a **-** line is gray and italic in the compare); **Use Both** rebuilds from the merge base through `render_use_both` even when hunk selection is off and keeps both edits (`local_both` / `pull_both` omit a merge-base line the other side removed unless that side changed the line); **Local** and **Pull** still replace one marker block through `render_conflict_choices`; **Use Both** writes the newer or older commit first (`MergeOrder`, `both_choice_for_dates`, `both_highlighted_date`, `both_line_number_marked`, `merge_commit_times`; `BothPullFirst` is pull text first), write resolution, and `write_conflict_pick` |
| `discard.rs` | Unstaged worktree restore from the index (one path or all) |
| `file_restore.rs` | Copy blob at commit onto jailed worktree (unstaged); `load_commit_blob_bytes` for History media |
| `hunk.rs` | git2 hunk list; stage, unstage, and discard one hunk |
| `stash.rs` | git2 stash save (staged paths only), one or many status paths as one stash, list with files, pop, drop, one-path unstash, one-path drop, and bulk keep-side for selected Unstash |
| `remote.rs` | Remotes, fetch, push, pull, clone, origin, unpublished ahead/behind; Push pack/transfer progress (`push_progress_copy` for the window, `push_progress_button_copy` is `1 / 10` on the inactive Push button); `ls-remote` catalog update check (`catalog_sync_facts_for_path` adds ahead/behind when the remote tip is local; `catalog_sync_facts_counted` fetches without merging when it is not, so the pull count is exact); catalog Pull is fetch then merge; a fast-forward checks that tree out before the branch moves; a clean open merge with no conflicted files is cleared and the pull continues; `continue_pull` after a resolution commit leaves an already-merged tip untouched and conflicts only overlapping paths; `set_origin_and_upstream` writes local origin and the current branch upstream and does not connect; `remove_named_remotes` deletes named remotes and their branch upstream keys without connecting |
| `reset.rs` | Soft undo last unpublished commit; `tip_unpublished_from_readiness` (Ahead / NoUpstream); preview of tip + subject, comment, and paths; stashes overlapping uncommitted edits |
| `restore.rs` | Restore local branch to a commit |
| `tests.rs` | git2 walk/status/restore/commit/discard/file_restore/hunk/stash/reset tests (`#[cfg(test)]`) |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md). New `.rs` leaves get a row in this table in the same change set.
