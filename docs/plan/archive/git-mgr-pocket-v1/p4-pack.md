---
title: "Pack the pocket"
description: "Working text for archive membership of data, keep, resource, and the .git-mgr README."
version: "1.0.1"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../project_build/git-mgr-dir.md
  - path: ../../../../src/pack/membership.rs
last_updated: "2026-12-25"
---

# Pack the pocket

Working text for archive membership of `data/`, `keep/`, `resource/`, and the `.git-mgr` README.

## Do

Pack `data/**`, `keep/**`, `resource/**`, and `.git-mgr/README.md` for every repository, cloned or not, whether or not tracking is on. A change in any of those four marks the archive stale and offers an update. A change of the tracking switch does the same, because the fingerprint includes that switch.

Leave `github/`, `worklist/`, `log/`, `library.json`, `archive-auto.json`, `track.json`, and junk top-level names out of the zip. Record the tracking switch in `.git-mgr/archive.json`, not as a committed worktree file. An older manifest with no switch reads as off.

Restore keeps the current unpack. Entries that were packed come back as stored. Paths that were never packed do not come back. When the zip has a manifest, restore sets the switch to the recorded value. A zip with no manifest does not write a switch.

## Done when

- An archive of a clone and of an owned repository contains the four paths and omits the private folders and junk names.
- Editing a file under `keep/` or `resource/`, or changing the README, marks that archive stale.
- Restoring that zip writes the four paths back and sets the tracking switch to the recorded value.
- The checks named on the workboard pass for this edit.
