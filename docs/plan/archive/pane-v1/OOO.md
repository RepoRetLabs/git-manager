---
title: "pane-v1 — order of operations"
description: Right tools pane: temporary overlay vs persistent dock, tabs, and a VTE terminal matching GNOME/Debian. Open while pane-v1 is active on the workboard.
version: "1.0.4"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-05"
---

# pane-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — S1–S2 add no PTY and no Git writes. S3 is an explicit user-initiated shell, not hook execution.

Predecessor chrome: one left `AdwOverlaySplitView` (Changes/History) and a center Before/After preview ([work-v2](../work-v2/OOO.md)). This program adds a **right** tools pane. It does not replace the left sidebar or the preview.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current analysis](#2-current-analysis)
3. [Locked shell](#3-locked-shell)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [Verification](#7-verification)
8. [Docs and CHANGELOG on ship](#8-docs-and-changelog-on-ship)
9. [Risks and rollback](#9-risks-and-rollback)
10. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | A **right tools pane** on the open-repository canvas. Temporary (overlay) disappears on click-away. Persistent (docked) stays and **shifts** the preview. |
| G2 | The pane hosts **multiple tabs** (`AdwTabView`). Closing the last tab hides the pane; it does not leave a blank dock. |
| G3 | One tab type in this program is an embedded **VTE** terminal: the same widget GNOME Console, Ptyxis, and GNOME Terminal use on Debian. `$SHELL` in the open worktree. System monospace font. |
| G4 | F9 still shows or hides the **left** Changes/History sidebar. The right pane has its own toggle (HeaderBar + F4). Hidden until a repository is open. Close Repository destroys PTYs and hides the pane. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Spawn `gnome-terminal` / Ptyxis as an external process | Embed VTE; do not fork the desktop terminal app |
| Ptyxis profiles, distrobox, or SSH hosts | GNOME Console-class embed only |
| Auto-open the pane on repository open | User toggle; session pin does not restore across launches in this program |
| AI / agent inside the terminal | Out of scope |
| Execute repo hooks, smudge/clean, or `.git` scripts to start the shell | Trust: the PTY is the user’s login shell, not Git |
| WebKit / xterm.js | Forbidden in SECURITY |
| `MimeType=inode/directory` | Denied |
| Replacing Before/After with the tools pane | Preview stays the center content |
| Hunk stage, amend, pull | Other programs |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Left OverlaySplitView (Changes/History, F9) stays the left sidebar.
Right pane is a nested OverlaySplitView with sidebar_position End.
Temporary = collapsed overlay (click-away hides). Persistent = uncollapsed dock (preview shrinks).
No PTY until S3. No Git writes in this program.
Close Repository unloads PTYs; empty canvas has no tools pane.
Do not auto-open the last repository.
Tests for mode/cwd/shell helpers ship in the same change set as those helpers.
```

---

## 2. Current analysis

Shipped open canvas is **one** `AdwOverlaySplitView` (`split`):

| Layer | Widget | Role |
|-------|--------|------|
| Sidebar | Changes / History / wizard lists | F9; 240–300px |
| Content | `content_host` `gtk::Stack` | `preview` (Before/After) or `wizard` editor |

There is no trailing pane. Overlay vs dock is already how the **left** split works (`collapsed` + `show_sidebar`). Reuse that Adwaita pattern on the right instead of a custom `GtkRevealer`.

Debian 13 GNOME terminal stack is **VTE** (`libvte-2.91-gtk4`). Ptyxis / Console / GNOME Terminal all embed it. Rust bindings: `vte4` matching gtk4 0.11. Meson already probes gtk4, libadwaita, libgit2, gtksourceview-5; S3 adds `vte-2.91-gtk4`.

Click-away for the path-button picker is a Capture `GestureClick` on the window overlay. The tools pane should use OverlaySplitView’s **hide gesture** when collapsed (Temporary), not a second window-wide click controller that would fight the picker.

---

## 3. Locked shell

```text
┌─ left 240–300 ─┬─ preview / wizard ──────────────┬─ tools (End) ─┐
│ Changes/History│ Before / After                  │ pin tabs coll.│
│ F9             │ (shrinks only when Persistent)  │ tab pages     │
│                │                                 │  Terminal…    │
└────────────────┴─────────────────────────────────┴───────────────┘

Hidden:      show_sidebar = false
Temporary:   collapsed = true,  show_sidebar = true   → overlay; click-away hides
Persistent:  collapsed = false, show_sidebar = true   → dock; preview width shrinks
```

While the pane is visible, OverlaySplitView `pin-sidebar` is **true** so toggling `collapsed` does not hide and re-show (no second slide).

**Open from Hidden** lands in **Temporary** (overlay). **Pin** promotes to Persistent. **Unpin** returns to Temporary without hiding. **Hide** / click-away (Temporary only) / Escape (when the pane has focus and is Temporary) → Hidden. Pin state is **session-only** (no GSettings in this program).

**Width:** 360px overlay and dock (`min` = `max`; Adwaita overlay ignores fraction and uses max).

**Tabs (S2):** One chrome bar — pin (start), `AdwTabBar` (middle), New tab + collapse (end). No “Tools” title. Last tab close hides the pane (mode Hidden).

**Terminal (S3):** `vte4::Terminal` in a tab. Spawn only when a worktree is open. Cwd = that worktree. Shell = `$SHELL` if non-empty, else `/bin/bash`. Font = `org.gnome.desktop.interface` `monospace-font-name` when readable, else VTE default. Distro `libvte-2.91-gtk4`. Destroy on Close Repository.

**Chrome:** HeaderBar trailing toggle (repo-chrome, same visibility as F9). Tooltip “Tools pane (F4)”. `chrome.rs` shortcuts group **Tools**. Do not steal composer Home/End or Ctrl+O.

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| One left OverlaySplitView already owns F9 | Nest a second split as **content** of the left split; do not reuse F9 |
| Preview is `content_host` | Tools sidebar is **End**; content remains `content_host` |
| Path picker uses window Capture clicks | Tools click-away = split hide-gesture while Temporary only |
| SECURITY: no hook execution; browse is data | S3 PTY is user-initiated `$SHELL`; not `git` and not `.git/hooks` |
| Inventory: Rust Domain B/A only | New `vte4` crate is still Rust; no Python; `cargo test` is not Domain A/B |
| Debian Depends follow shipped ELF | S3 adds `libvte-2.91-gtk4-0`; meson probes `vte-2.91-gtk4` |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Window / pane | `crates/app/src/window.rs`; new `crates/app/src/pane.rs` (S1) |
| Terminal | `crates/app/src/terminal.rs` (S3) |
| Shortcuts | `crates/app/src/chrome.rs` |
| Build | `meson.build` · `crates/app/Cargo.toml` · workspace `Cargo.toml` (S3) |
| Packaging | `packaging/debian/` Depends (S3) |
| L4 | `CHANGELOG.md` · `README.md` · `PLAN-CONCEPT.md` · `data/git-mgr.1` · `SECURITY.md` (S3) |
| Execution | `docs/WORKBOARD.md` · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map row; PLAN-CONCEPT §8 pointer; README Operator prompts | Product Rust; CHANGELOG user-facing pane claim; VTE |
| **S1** | `pane.rs` + window nest split + pin/hide + F4/`chrome.rs`; unit tests T1–T8 | TabView pages; VTE; SECURITY terminal sentences; Debian Depends |
| **S2** | `AdwTabView` in the pane; new/close tab; last-close → Hidden; tests T9–T12; L4 chrome copy for tabs | VTE spawn; meson vte probe; SECURITY PTY |
| **S3** | `vte4` + meson probe + Debian Depends; spawn/destroy; SECURITY; L4 terminal copy; tests T13–T16 | External gnome-terminal; auto-open on repo open; hooks |

---

## 5. QA contracts

`cargo test` is **not** Domain A/B ([kit/RULES.md](../../../kit/RULES.md) inventory). It **is** a product fixture check for this program. Helpers and their tests **ship in the same change set**. Do not spawn a PTY in unit tests. Do not invent `meson test`. Python gates: **skip** (Nautilus denied).

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `tools_pane_show_sidebar(Hidden)` is false; Temporary and Persistent are true | S1 | unit |
| T2 | `tools_pane_collapsed` is true for Hidden and Temporary, false for Persistent | S1 | unit |
| T3 | `tools_click_away_closes` is true only for Temporary | S1 | unit |
| T4 | `tools_shifts_layout` is true only for Persistent | S1 | unit |
| T5 | Hide → Temporary (open); Temporary + pin → Persistent; Persistent + unpin → Temporary | S1 | unit |
| T6 | Hide from Temporary or Persistent → Hidden; pin state ignored while Hidden | S1 | unit |
| T7 | Width preset min equals max (360) so overlay (max) matches dock | S1 | unit |
| T8 | `sidebar_key` / composer / picker still ignore F4 (F4 is an action accel, not a sidebar list key) | S1 | unit or chrome |
| T9 | New tab increases count by 1 | S2 | unit |
| T10 | Close last tab → count 0 and mode Hidden | S2 | unit |
| T11 | Close non-last tab decrements count and does not force Hidden | S2 | unit |
| T12 | Tab titles are unique enough for a11y (non-empty) | S2 | unit |
| T13 | `terminal_cwd(None)` is None; `terminal_cwd(Some(worktree))` is that path | S3 | unit |
| T14 | `terminal_shell` uses `$SHELL` when non-empty, else `/bin/bash` | S3 | unit |
| T15 | Do not spawn when cwd is None | S3 | unit |
| T16 | Unload repository implies no live PTY (state flag / count 0) | S3 | unit |

Manual (not Domain A/B), after S1: open a repo, F4 overlay, click preview → pane hides; Pin → preview shrinks; Unpin → overlay again. After S3: shell prompt in the worktree; Close Repository kills the shell.

---

## 6. Master order of operations

```text
S0 Register annex + QA contracts      [this change set]
   → board Optional annex points here
        │
        ▼
S1 Right split + Temporary / Persistent
   → T1–T7 green; F4 toggles overlay; pin docks; no VTE
        │
        ▼
S2 Tabs
   → AdwTabView; T9–T12; last close hides pane
        │
        ▼
S3 VTE terminal + trust + packaging
   → G3; T13–T16; SECURITY; meson probe; Debian Depends
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Board + OOO + QA names before chrome | Annex linked; S1 brief filled |
| **S1** | Shell | Overlay vs dock is testable without VTE | T1–T7; F4; pin; Domain B/A + `cargo test --all-targets` |
| **S2** | Tabs | TabView needs the pane host | T9–T12; L4 tab sentences; gates |
| **S3** | Terminal | PTY + trust last, on a tab host | G3; T13–T16; SECURITY; meson/Debian; gates |

Defer S2 widget lists until S2 is `active`. S1 tracker: create `s1.md` when S1 work starts.

### Active phase brief

S0 is **`done`** (`3832083`). S1 is **`done`** (`1c1ebb3`). S2 is **`done`** (`c3c672e`). S3 is **`done`**.

### S1

| Field | Value |
|-------|--------|
| **Current state** | Left OverlaySplitView content is `content_host`. No right pane. |
| **Issue** | G1 requires Temporary overlay vs Persistent dock on the right. |
| **Fix** | `ToolsPaneMode` + helpers in `pane.rs`; nest OverlaySplitView End; pin/hide; F4; tests T1–T7. Empty tools page (no TabView, no VTE). |
| **Allow** | `crates/app/src/pane.rs` (new); `window.rs` nest; `main.rs` module; `chrome.rs` F4; this annex; workboard |
| **Deny** | `AdwTabView`; `vte4`; SECURITY terminal copy; Debian Depends; `git.rs` writes |
| **Exit** | T1–T7 pass; fmt + kit clippy; `cargo test --all-targets`; `cargo audit`; F4 overlay; pin docks |

### S2

| Field | Value |
|-------|--------|
| **Current state** | Right OverlaySplitView End with Temporary/Persistent and F4. Content is a StatusPage. No TabView. |
| **Issue** | G2 requires multiple tabs; last close hides the pane. |
| **Fix** | `AdwTabView` + `AdwTabBar` in the tools pane; new/close tab helpers T9–T12; last-close → Hidden. Placeholder pages (no VTE). |
| **Allow** | `pane.rs` / `window.rs` tab host; L4 tab sentences; this annex; workboard |
| **Deny** | `vte4`; meson vte probe; SECURITY PTY; Debian Depends |
| **Exit** | T9–T12; L4 tabs; fmt + kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3

| Field | Value |
|-------|--------|
| **Current state** | Tools pane has TabView placeholders. No PTY. |
| **Issue** | G3 requires an embedded VTE tab matching GNOME/Debian. |
| **Fix** | `vte4` terminal tab; `$SHELL` in the open worktree; system monospace font; destroy on Close Repository; meson `vte-2.91-gtk4` probe; Debian Depends; SECURITY PTY row; tests T13–T16. |
| **Allow** | `crates/app/src/terminal.rs` (new); tab page in `window.rs`/`pane.rs`; `Cargo.toml` / meson; `packaging/debian/`; `SECURITY.md`; L4 terminal copy; this annex; workboard |
| **Deny** | External `gnome-terminal`/Ptyxis process; auto-open pane on repo open; hook execution; WebKit |
| **Exit** | G3; T13–T16; SECURITY; meson/Debian; fmt + kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 7. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (T1–T7) |
| **S2** | Same Domain B/A + tests T9–T12; L4 tab copy + CHANGELOG |
| **S3** | Same Domain B/A + tests T13–T16; meson `vte-2.91-gtk4` probe; SECURITY; Debian Depends; L4 + CHANGELOG |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 8. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG pane claim |
| S1 | CHANGELOG + README + PLAN-CONCEPT chrome + `git-mgr(1)`: F4, overlay vs pin |
| S2 | Tabs sentences on those owners |
| S3 | Terminal + SECURITY PTY row + meson/Debian |

---

## 9. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Nested OverlaySplitView fights F9 / width | S1 only nests; F9 still the left split |
| Click-away closes the path picker or composer | Hide-gesture only while Temporary; picker Capture unchanged |
| VTE version skew vs gtk 0.11 | Pin `vte4` 0.10 line in S3; meson probe fails the build if `.pc` missing |
| User types `git` hooks in the shell | Document: the app does not invoke hooks; the user’s shell is theirs |
| Last-tab close vs empty dock | S2: close last → Hidden |

Rollback: revert the phase commit; left sidebar and preview stay as work-v2.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | S3 VTE shipped |
| 1.0.3 | Tools chrome: pin, tabs, collapse on one bar; no title |
| 1.0.2 | S2 tabs shipped; S3 VTE brief active |
| 1.0.1 | Pin uses OverlaySplitView pin-sidebar; overlay/dock width 360px |
| 1.0.0 | S0: register pane-v1; lock overlay/dock, tabs, VTE, QA T1–T16 |
