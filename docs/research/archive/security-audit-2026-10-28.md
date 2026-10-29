---
title: "Security audit — 2026-10-28"
description: "Findings from a read of the jail, the OS open path, archive restore, and preview. Not a penetration test. Promote a fix to SECURITY.md when it ships."
version: "1.0.0"
status: current
audience:
  - developers
  - ai-agents
doc_type: other
related:
  - ./README.md
  - ../../SECURITY.md
  - ../WORKBOARD.md
last_updated: "2026-10-28"
---

# Security audit — 2026-10-28

Status: S1–S3 ship in 0.6.0. This note is not a product contract. Shipped trust stays in [SECURITY.md](../../SECURITY.md).

The pass read the worktree jail, the system-open path, preview loads, archive restore, clone URL checks, and the Tools shell. It did not attack a running app and it did not send traffic.

## Fix

| ID | Where | What is wrong | What to change |
|----|--------|----------------|----------------|
| S1 | `src/preview/previewers/raster.rs` | **Open externally** on a too-large picture calls the launcher with no window and no confirm. A held file fails with no toast. A clean picture opens in another application on one click. | Use the same confirm as a binary **Open**, and pass the window so a refusal can be shown. |
| S2 | `src/worktree/workdir.rs` `jail_abs`, used by `jail_preview_src` | A system open refuses a dangling symlink. A preview load does not. The older jail returns the link path when the target is missing, so a later read can follow whatever that link names. | Refuse a dangling symlink on every preview load, the same way the open path does. |
| S3 | `src/preview/safety.rs` `classify_open_bytes` | **Hold** looks at the executable bit, a name ending in `.desktop`, a leading shebang, a leading ELF marker, and an `Exec` line in the first 4 KiB of a desktop file. A desktop entry stored under another name, with no executable bit and no leading shebang or ELF marker, is classified **Open**. | Also hold a file whose first lines are a desktop entry, even when the name does not end in `.desktop`. |

## Also fixed

While the Tools terminal has the keyboard, Ctrl+] already closed the pane. Ctrl+Shift+] (and Ctrl+Shift+}) and Ctrl+= were given to the shell. Those two stay as application shortcuts: one resizes the pane, and the other switches the session.

## Leave as they are

| Area | Why it is not a finding |
|------|-------------------------|
| Confirm before a system open | A clean file still asks. Cancel is the default. The app does not run the file. |
| Another application after confirm | That application is a larger parser than the in-app preview. The confirm is the checkpoint. A clean classification is not approval. |
| Archive restore | Entry names are jailed. `..`, absolute names, and a symlink entry that would leave the restore folder are refused. The restore writes real files, not live links. |
| Clone URL | A GitHub clone URL with userinfo is refused. The cache rejects a token-shaped clone URL. |
| Preview engines | Text and markdown stay on GTK. PDF pages use hayro and do not run page script. An ELF or shebang prefix is not parsed as a PDF. There is no WebKit. |
| Tools | The pane is the user's shell, started only when Tools is opened. The app does not run repository hooks to start it. |

## Not in this pass

Zip and 7z browsing is still explore-only. When that inflater is built, it has to call the same jail and the same **Hold** check before it inflates an entry.
