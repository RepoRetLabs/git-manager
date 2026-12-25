---
title: "Toggle .git-mgr tracking"
description: "Working text for the .git-mgr tracking row and for which paths Git may commit."
version: "1.0.1"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../project_build/git-mgr-dir.md
  - path: ../../../../src/worktree/app_ignore.rs
last_updated: "2026-12-25"
---

# Toggle .git-mgr tracking

Working text for the `.git-mgr` tracking row and for which paths Git may commit.

## Do

Right-clicking the `.git-mgr` folder adds one row, `Tracking: on | off`. The word that is not the current state is gray, and the bar is gray. The row has no check. The row stays clickable. Clicking it flips the switch. No other row gains this item.

The switch is per repository and defaults to off, including a source-linked clone. Store it with the other local app prefs. Leave the GSettings ignore list unchanged. Do not write a `.gitignore` rule.

While the switch is off, stage, commit, and push omit every path under `.git-mgr/`. While it is on, they admit only `data/**`, `keep/**`, `resource/**`, and `.git-mgr/README.md`. A custom README is admitted on the same terms as the generated one. `github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`, and junk top-level names stay omitted in both positions.

Write that same split into `.git/info/exclude` so a terminal `git add` follows it. Turning the switch on does not create a commit and does not push.

## Done when

- The `.git-mgr` menu shows `Tracking: on | off`, the inactive word and the bar are gray, the row has no check, and a click flips the stored switch.
- Off hides `data/`, `keep/`, `resource/`, and the README from status. On shows those paths and still hides the private folders.
- `.git/info/exclude` matches the switch. The repository `.gitignore` is untouched.
- The checks named on the workboard pass for this edit.
