---
title: "open-native — order of operations"
description: "Double-click a file, or Open on a binary preview, asks the OS default application only after the open checkpoint."
version: "1.1.1"
status: archived
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./open-guard.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../SECURITY.md
last_updated: "2026-10-28"
---

# open-native — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md). This note is archived.  
**Annex index:** [README.md](./README.md)  
**Starts after:** [open-guard.md](./open-guard.md) — `launch-jail`, `launch-flags`, and `launch-confirm` are done

This phase is the system open. It does not add a second jail or a second classifier.

## 1. Goals and non-goals

### Goals

| ID | Goal |
|----|------|
| G1 | Double-click a file runs the checkpoint, then asks the OS default application only when the class is Open and the user confirms |
| G2 | A binary or unsupported preview shows a themed **Open** button that uses the same path |
| G3 | **Hold** never calls the launcher |

### Non-goals

| Item | Why |
|------|-----|
| The jail, the classifier, and the dialog | Those are the earlier phases |
| Double-click a folder | That gesture already expands and collapses the folder |
| Single click | That gesture still opens the file inside Git Manager |
| Zip inflate | Archive browsing stays explore-only until `preview-gate` has shipped |
| Running the file | The OS default app opens it. Git Manager does not exec it |

### Invariants

```text
Single click still opens the file in Git Manager.
Double-click on a folder still expands or collapses it.
Ctrl+click and Shift+click do not launch an app.
A drag that started on the row does not launch an app.
Hold does not call launch_jailed_file.
Tests record the URI. They do not ask the system to open it.
```

## 2. Constraint map

| Fact | What that means for this phase |
|------|--------------------------------|
| File release with `n_press != 1` returns before `on_tree_row_click` | The second press is where the checkpoint runs |
| The first press of a double-click is still `n_press == 1` | Git Manager still opens the file. Do not swallow that press |
| Folder release with `n_press == 2` calls `toggle_tree_dir` | Leave that branch alone |
| `launch_jailed_file` jails the path, then `gtk::UriLauncher` | Call it only after Open and confirm. Do not add `xdg-open` |
| The binary page is an `adw::StatusPage` named `"binary"` | `set_child` is the **Open** button |

**Surfaces this phase may touch**

| Surface | Path |
|---------|------|
| Files row click | `src/host/linux/common/ui/files_tree.rs` |
| Binary preview page | `src/host/linux/common/worktree/editor.rs` |
| Launcher | `src/host/linux/common/preview/launch.rs` (call the confirm, then the existing launcher) |
| Trust and verbs | `SECURITY.md`, `CLI-GUIDE.md`, `CHANGELOG.md` |

### Allow / deny

| Step | Allow | Deny |
|------|--------|------|
| 1–2 | `files_tree.rs` and its tests | Folder double-click, single-click open, a new classifier |
| 3–4 | `editor.rs` binary page and its tests | A new preview kind, renaming **Open externally** |
| 5 | `SECURITY.md`, `CLI-GUIDE.md`, `CHANGELOG.md`, this note, the board | A package version bump |

## 3. Order of operations

```text
1  Prove a file double-click records a launch only after Open and confirm
        │
        ▼
2  Wire that gesture through the checkpoint
        │
        ▼
3  Prove the binary page Open button uses the same checkpoint
        │
        ▼
4  Put the pill Open button on the binary page
        │
        ▼
5  Ship the trust note and the verbs
```

| Step | Do this | Done when |
|------|---------|-----------|
| 1 | Fail-first. Install `install_launch_sink`. An ordinary file double-click records nothing until the confirm accepts. A **Hold** file records nothing even if a button is activated. A folder double-click records nothing | Both asserts fail on the current tree |
| 2 | On `n_press == 2` for a file, Ctrl and Shift up, and not a drag: run the checkpoint. On confirm of **Open**, call `launch_jailed_file`. On **Hold** or Cancel, return. Do not call `on_tree_row_click` for that press | Step 1 passes |
| 3 | Fail-first on the binary page. A button labeled `Open` runs the same checkpoint. **Hold** does not record a URI | The assert fails because the page has no button |
| 4 | Set the binary page child to a button labeled `Open` with CSS class `pill`. The click reads the current path. The too-large picture label stays **Open externally** | Step 3 passes. A text preview does not show this button |
| 5 | `SECURITY.md` states the jail, the two warnings, and that the app does not exec the file. `CLI-GUIDE.md` states the double-click and the binary **Open**. `CHANGELOG.md` is one bullet of 200 characters or fewer. Board row `done`, commit `—` until a commit exists | The three docs match the gesture |

## 4. Verification

| Check | Command |
|-------|---------|
| File and folder double-click | `cargo test --bin git-mgr -- host::linux::common::ui::files_tree::open_in_files_tests::<new test> --exact -- --test-threads=1` |
| Binary **Open** | `cargo test --bin git-mgr -- host::linux::common::worktree::editor::tests::<new test> --exact -- --test-threads=1` |
| Format and clippy | `cargo fmt --check`; `cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity` |

## 5. Risks

| Risk | Response |
|------|----------|
| The first press of a double-click also opens the editor | Leave it. Cancelling it would drop a normal single click |
| A clean file is still opened by another application | The confirm names the file. The classifier does not mark it safe |
| No default app | `UriLauncher` reports that. This phase does not add a chooser |
