---
title: "GitHub and local merge conflicts"
description: Findings on merge conflicts between a GitHub repository and the local one, a notice before create when the destination owner and repository name both differ, and the open questions for create, push, and conflict resolution.
version: "1.0.2"
status: draft
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./README.md
  - ../../src/git/remote.rs
  - ../../src/github/clone.rs
  - ../../src/github/license.rs
  - ../../src/app/window/publish_dialog.rs
  - ../../src/app/window/repo_watch.rs
last_updated: "2026-12-25"
---

# GitHub and local merge conflicts

Findings on merge conflicts between a GitHub repository and the local one, a notice before create when the destination owner and repository name both differ, and the open questions for create, push, and conflict resolution.

This note is an investigation. It is not a product contract. The subject is any history on GitHub that the local branch does not contain, and any conflict that appears when those histories are joined. A `LICENSE` file was the path that conflicted in the example. The same gap covers a README, a `.gitignore`, and any other path both sides touch.

**Related:** [research index](./README.md) · [remote.rs](../../src/git/remote.rs) · [clone.rs](../../src/github/clone.rs) · [license.rs](../../src/github/license.rs) · [publish_dialog.rs](../../src/app/window/publish_dialog.rs) · [repo_watch.rs](../../src/app/window/repo_watch.rs)

## What happened

On 2026-12-25 local `main` (`c77d222f`) was pushed to `https://github.com/RepoRetLabs/git-manager.git`. The app reported:

```text
Could not push: cannot push because a reference that you are trying to update on the remote contains commits that are not present locally.; class=Reference (4); code=NotFastForward (-11)
```

That sentence is the general refusal. GitHub `main` held commit `c6fbbc06` (`Initial commit`, committer `GitHub <noreply@github.com>`, 2026-12-25 11:15 -0800). The repository had been created on github.com with a license, so that commit's tree was only `LICENSE` (the MIT template). Local `main` had 1639 commits and no ancestor in common with it. The remote had no other branches.

The file contents mattered only after the histories were merged. Until then the failure was: the remote branch contained a commit the local branch did not have, so a non-force push could not update it.

## How this repository was joined

Merging `c6fbbc06` into local `main` stopped on one unmerged path, `LICENSE`, both added. The local side was the GPL-3 text this project already names in `Cargo.toml`, `README.md`, `ARCHITECTURE.md`, and `packaging/linux/debian/deb13/copyright`. The GitHub side was the 21-line MIT template. The GPL text was kept.

That path is an instance. Both sides adding `README`, or both sides editing the same file after a shared ancestor, stops in the same conflict machinery. The view is a text conflict. It does not say that one parent is a GitHub commit and the other is the local branch, and it does not say whether the two tips ever shared a parent.

The merge commit is local `1a72cccc` (`Merge commit 'c6fbbc06712c8e505c34d4bce9546d83370745da'`), parents `c77d222f` and `c6fbbc06`. As of this note, GitHub `main` is still `c6fbbc06`. That merge is what makes a later push a fast-forward. It also keeps the GitHub commit in history permanently.

`branch.main` has no upstream entry. Classify still sees no tracking tip until a fetch writes `refs/remotes/origin/main`.

## What the app does today

| Step | Behavior | Where |
|------|----------|--------|
| Create | `POST /user/repos` or `POST /orgs/{org}/repos`. Body sets `auto_init` to false. A known license key is sent as `license_template`. | [clone.rs](../../src/github/clone.rs) `github_create_repo_body_with_license` |
| Files written before push | A missing `LICENSE` is filled from the chosen template and committed as `Add LICENSE`. An existing `LICENSE` is left unchanged. Other paths are not part of that step. | [publish_dialog.rs](../../src/app/window/publish_dialog.rs) `prepare_publish_license` |
| Push | No force. The refspec updates the upstream branch, or `{default remote}/refs/heads/{branch}` when there is no upstream. | [remote.rs](../../src/git/remote.rs) `push_current_branch_with_progress` |
| Classify | No remote-tracking tip is `NoUpstream`, and that action is confirm-and-push. Behind or diverged pauses for Pull. Classify does not fetch. | `classify_push_readiness`, `push_action` |
| Unrelated tips | `graph_ahead_behind` is the compare. Tips with no merge base make that call fail, so the pause dialog is not reached. | `classify_oids` |
| Pull | Fast-forward, or a merge commit. Overlapping paths are conflicts. Each conflict is content. There is no separate treatment for a GitHub root, a browser edit, or a particular filename. | `merge_upstream` |
| Reported error | The libgit2 string is shown as `Could not push: …`. | Push worker |

Creating the repository on github.com with a README, a license, or a gitignore writes a root commit. The app's create path sets `auto_init` false so that it does not. A later commit made on GitHub, including an edit in the browser, is the same push refusal once that commit is not in the local branch.

## Cases in this class

| Case | Histories | What Push does now | What a join has to resolve |
|------|-----------|--------------------|----------------------------|
| Remote tip is an ancestor of local `HEAD` | Shared | Confirm, then push | Nothing |
| Local `HEAD` is an ancestor of the remote tip | Shared | Pause for Pull | Fast-forward |
| Both sides committed after a shared ancestor | Shared, diverged | Pause for Pull | A merge. Conflicts on paths both sides changed |
| No shared ancestor | Unrelated | Compare fails, or the push returns `NotFastForward` when there is no tracking tip | A merge with two roots. Conflicts on paths both trees contain, including both-added files |
| Remote branch has no commits | Empty | Confirm, then push | Nothing |

The example was the unrelated row. A README edited on github.com while this machine committed is the diverged row. Both need a conflict resolution that names the two sides.

## Open questions

These are the gaps to work out. None of them is a decision yet.

1. **Name the remote commits before the push fails.** Any commit on the remote branch that is missing locally blocks a non-force push. The toast is the raw `NotFastForward` line. The message should name the remote tip and that those commits are absent locally. That covers a one-commit GitHub root and a branch that has moved on since the last fetch.

2. **Tell the four non-empty shapes apart.** `NoUpstream` confirms the push when `refs/remotes/…` is missing, even if the remote already has commits. After a fetch, classify needs four results: ahead, behind, diverged, and unrelated. Unrelated currently fails inside `graph_ahead_behind`, so the user never reaches Pull.

3. **Joining is a merge, and the conflicts are ordinary path conflicts.** Pull will merge a diverged branch and, once unrelated is recognized, an unrelated root. The conflict list must say which parent is the GitHub tip and which is the local branch. A both-added `LICENSE` and a both-modified `README` are the same list. Filename-specific rules are a later hint, not the model.

4. **Finish the join, then push is a separate step.** Resolving every path and committing the merge is what makes the next push a fast-forward. The app does not auto-push after Pull. The open question is how the conflict session states that the merge commit is the join, and that GitHub still has the old tip until the next push.

5. **When the GitHub history should be kept.** A browser edit or any commit after a shared root is history to merge. A single GitHub-generated root (README, license, gitignore, or an empty initial commit) is history that only exists because the repository was created on the website. Push never force-updates, so the only in-app path is the merge, and that merge keeps the extra root forever. The open question is how the app distinguishes those two before it asks for a merge.

6. **Create has to leave an empty branch when this tree will be pushed.** The app sends `auto_init: false`. The website's README, license, and gitignore switches do not. Create & Push onto a repository that already has commits is this same merge problem, whatever files those commits added. A license menu that names one SPDX id while the worktree file stays another is one way the two sides can already disagree before the push.

7. **Notify before create when the destination is a different owner and a different repository name.** Publishing `alice/widget` as `acme/widget-public` changes both the user name and the repository name. Create currently continues once the Name row is free. The Owner row defaults to the signed-in login, orgs load into that row, and the name seed is the suggestion or the folder basename ([publish_dialog.rs](../../src/app/window/publish_dialog.rs) `set_owner_row`, `publish_name_seed`). Nothing stops to say the pair changed. The copyright line written into a new `LICENSE` is the git identity, not the destination owner (`publish_copyright_holder`). An existing `LICENSE` is left unchanged. The notice has to come before the create request and before that file is written, name both pairs, and wait. That pause is when the user prepares the files (copyright line, README, titles) for the destination. One side changing alone is a separate question.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Notice before create when the destination owner and repository name both differ |
| 1.0.1 | The subject is any GitHub-versus-local merge. The license file is the example path |
| 1.0.0 | Incident of 2026-12-25, written too narrowly around `LICENSE` |
