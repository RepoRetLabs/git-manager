---
title: "home-v1 — order of operations"
description: Path button and header-attached repository panel after library-v1.
version: "1.0.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ./h1b.md
  - ./h1c.md
  - ../../WORKBOARD.md
  - ../../concept/PLAN-CONCEPT.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
last_updated: "2026-09-02"
---

# home-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | HeaderBar title is a **path button**, always visible. H1c: click opens an overlay dropdown (popover) over the canvas — it must not push window content. |
| G2 | The panel lists recents then the projects library. Activating a row opens that worktree through existing resolve / `open_from_library` and **collapses** the panel. |
| G3 | History/Changes/Conflicts canvas stays put while the panel is open. The empty History page is a simple StatusPage (no nested lists). |
| G4 | Path label: open worktree → grant `display_path` → **Select a repository**. Tooltip is the full path when one is shown. |
| G5 | Library FileMonitors run only while the panel is revealed. No fetch. No Restore Session. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Restore Session / auto-open last repo | Denied in library-v1 |
| “Sandbox” in the panel | Preferences + SECURITY keep that sentence |
| Search, merged recents+library, multiple grants, popover rewrite | Later |
| `MimeType=inode/directory` | Denied |
| official-NEW | Deferred |
| Nautilus / library jail / recents store shape | Unchanged |
| H2/H3 code before those rows are `active` | Workboard |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Path button is always present; it is never a fake sandbox.
Do not auto-open the last repository.
Library listing: stat .git only; open-from-library jail unchanged.
Network: no sockets from panel, library walk, or FileMonitor.
Recents remain paths only.
Open / CLI / Files remain extra grants.
```

---

## 2. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Empty History is an `AdwStatusPage` with lists in the child slot | H1 moved lists into a header panel; H1c overlays them as a popover |
| `path_label` is hidden until `load_history` | Replace with an always-on toggle |
| `start_library_watches` gates on stack `"empty"` | Gate on panel revealed instead |
| `LIBRARY_ROW_CAP` is 200 | Panel must scroll |
| Fetch/Push/modes stay packed in H1 | H2 hides them; do not hide in H1 |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Window chrome | `crates/app/src/window.rs` |
| Recents / library APIs | `recents.rs` store unchanged; `library.rs` may order by opened + mtime |
| L4 | `CHANGELOG.md`, `README.md`, `PLAN-CONCEPT.md`, `data/git-mgr.1`, gschema description |
| Execution | `docs/WORKBOARD.md`, this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **H1** | Path button, revealer panel, empty StatusPage stripped, watch gate, L4 copy for home access | Hide Fetch/Push/modes/F9; Close repository; nautilus; SECURITY rewrite; official-NEW |
| **H1b** | Drop panel recents section; last-opened then mtime; Choose Folder at bottom | H2 chrome; Restore Session; change recents **store** shape |
| **H1c** | Overlay popover; 90% window height; width = path button; no canvas shift | H2 chrome; Restore Session |
| **H2** | Hide repo-only chrome until a repo is open | Close repository; Restore Session |
| **H3** | Close repository returns canvas to empty; path button stays | Quit on close; auto-open last |

---

## 3. Master order of operations

```text
H1 Path button + repository panel
   → Button always visible; panel lists recents then library; open collapses panel
        │
        ▼
H1b Panel list
   → One projects list; last-opened then mtime; Choose Folder at bottom
        │
        ▼
H1c Overlay dropdown
   → Popover over canvas; 90% window height; width = path button
        │
        ▼
H2 Home chrome
   → Fetch, Push, F9, mode cluster hidden until a repo is open
        │
        ▼
H3 Close repository
   → Canvas empty; button shows grant / Select a repository; panel remains
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **H1** | Access method | Picker must exist before chrome/close | UI contracts in [h1.md](./h1.md) |
| **H1b** | List order | Panel exists; sort/copy before chrome | UI contracts in [h1b.md](./h1b.md) |
| **H1c** | Overlay | Revealer pushed the canvas | UI contracts in [h1c.md](./h1c.md) |
| **H2** | Chrome | Modes on an empty canvas are noise | Repo-only actions hidden until open |
| **H3** | Return | Needs H1 button + H2 visibility | Close does not quit; panel stays |

### Active phase brief

### H1c

`GtkPopover` on the path `MenuButton`. Does not add a second toolbar. Height 90% of the window; width of the path button. Resize with the Gdk surface layout. Tracker: [h1c.md](./h1c.md).

---

## 4. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| H1 | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets`; author checklist; last “not a sandbox” citations remain (Preferences + SECURITY) |
| H1b | Same Rust gates; sort fixtures; panel has no Recents heading |
| H1c | Same Rust gates; visual: opening the list must not shift History |
| H2 | Same Rust gates; visual: repo chrome hidden on launch |
| H3 | Same Rust gates; Close does not quit |

Do not invent `meson test` / `cargo test` as Domain A/B.

---

## 5. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| H1 | `CHANGELOG.md` · `README.md` · `PLAN-CONCEPT.md` §5 · `git-mgr(1)` · gschema recents description if it still says “empty home lists” |
| H1b | `CHANGELOG.md` · `README.md` · PLAN-CONCEPT · `git-mgr(1)` · gschema recents description |
| H1c | `CHANGELOG.md` · PLAN-CONCEPT · `git-mgr(1)` |
| H2 | `CHANGELOG.md` · PLAN-CONCEPT chrome sentence |
| H3 | `CHANGELOG.md` · README / man if Close is user-visible |

---

## 6. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Revealer eats the canvas | `max_content_height` on the panel scroller |
| Watches leak after collapse | Clear `library_monitors` when the toggle deactivates |
| Dual Open pills | Splash Open pill removed; HeaderBar Open stays |
| Accidental Restore Session | Do not open a repo on launch |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | H1c overlay dropdown (2026-09-02) |
| 1.0.1 | H1b panel list order (2026-09-02) |
| 1.0.0 | Program open; H1 path button + panel (2026-09-02) |
