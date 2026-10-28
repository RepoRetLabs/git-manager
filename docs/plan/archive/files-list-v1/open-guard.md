---
title: "Open checkpoint — order of operations"
description: "Jail, execution-flag check, two-warning confirm, and the hayro gate. The system open comes after this, in open-native.md."
version: "1.0.1"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./open-native.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../SECURITY.md
last_updated: "2026-10-28"
---

# Open checkpoint — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Next phase on the board:** `launch-jail`  
**After this note:** [open-native.md](./open-native.md)

Do these phases in order. One phase is done before the next starts. A behavior change names its failing assertion before the production edit.

## Order

```text
launch-jail
   symlink target must stay inside the worktree
        │
        ▼
launch-flags
   pure Rust Open or Hold
        │
        ▼
launch-confirm
   two warnings, no launcher
        │
        ▼
preview-gate
   hayro calls the classifier
        │
        ▼
open-native
   system open, in open-native.md
```

`preview-gate` needs the classifier and does not need the dialog. It still sits before `open-native`, so the in-app renderer is gated before a new exit exists.

## Shared rules

```text
The check reads metadata and a short prefix. It does not run the file.
A clean result is Open. Open still requires the confirm.
Hold is one of: executable bit, name ending in .desktop, a shebang,
ELF bytes, or a .desktop file with an application entry and an Exec line.
Hold has no system Open.
A repository is not stored as trusted.
Zip inflate is not built here. A later inflater calls the same classifier.
```

## launch-jail

| | |
|--|--|
| **Current state** | `jail_abs` canonicalizes a path that exists and refuses a target outside the worktree. A dangling symlink does not exist, so the link path is returned and the system can follow it later |
| **Issue** | The open checkpoint would hand that link path to the OS |
| **Fix** | If the path is a symlink, launch only after the canonical target stays inside the worktree. A dangling link or an outside target returns an error |
| **Allow** | `src/worktree/workdir.rs` and its tests |
| **Deny** | A new launcher, the confirm dialog, hayro |
| **Exit** | A test symlink to a file outside the worktree is refused. A dangling symlink is refused. A symlink to a file inside the worktree still resolves |

## launch-flags

| | |
|--|--|
| **Current state** | Markdown links treat the executable bit as caution and do not run the file. Nothing classifies a file for a system open |
| **Issue** | The confirm needs one answer, Open or Hold, before any dialog |
| **Fix** | In `src/preview/safety.rs`, a pure Rust function reads `symlink_metadata` and at most a few kilobytes. It reports Open or Hold using the shared rules above. It does not fetch, spawn, or call `UriLauncher` |
| **Allow** | `src/preview/safety.rs` and its tests |
| **Deny** | A signature scan of the whole file, PDF JavaScript detection, zip inflate, a dialog |
| **Exit** | Tests cover each Hold flag and one ordinary file. The ordinary file is Open. No test starts a process |

## launch-confirm

| | |
|--|--|
| **Current state** | Other confirms use `adw::AlertDialog` and can default to Cancel. A system open has no dialog |
| **Issue** | A double-click would launch as soon as the launcher is wired |
| **Fix** | One dialog. **Open** names the file and says another application will open it. Default is Cancel. **Hold** names the flag and offers no system Open. A text **Hold** file can still open in the editor. The dialog does not call the launcher |
| **Allow** | `src/host/linux/common/preview/launch.rs` and the confirm helper it needs |
| **Deny** | Remembering the answer for the repository, wiring the Files double-click, changing folder expand |
| **Exit** | A test presents both copies. **Hold** has no response that would launch. Cancel is the default on **Open** |

## preview-gate

| | |
|--|--|
| **Current state** | `measure_pages` in `src/preview/pdf.rs` parses bytes with hayro. Hayro does not run PDF JavaScript. A file can reach that parse from the preview |
| **Issue** | A **Hold** file, including one named like a document, can be handed to the renderer |
| **Fix** | Call the classifier before `Pdf::new`. **Hold** returns no pages and the editor keeps the binary page. A clean PDF still rasterizes. Do not add a second PDF parser |
| **Allow** | `src/preview/pdf.rs` and the call into `safety.rs` |
| **Deny** | Zip inflate, scanning PDF objects for active content, the system launcher |
| **Exit** | An ELF or shebang prefix does not call hayro. A small real PDF still returns a page count |
