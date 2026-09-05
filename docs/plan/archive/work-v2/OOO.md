---
title: "work-v2 — order of operations"
description: Unified Changes/History sidebar: one width, DropDown removed, History/Changes switcher buttons with GtkStack slide-up/slide-down. Archaeology after work-v2 shipped.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../kit/rules/workboard.md
  - ../../../../SECURITY.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-04"
---

# work-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — no new writes, network, or hooks.

Predecessor: [work-v1](../work-v1/OOO.md) (dropdown + per-mode width; shipped). This program replaces that switcher, not the Changes/History/wizard data.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current analysis](#2-current-analysis)
3. [Locked shell](#3-locked-shell)
4. [Constraint map](#4-constraint-map)
5. [Master order of operations](#5-master-order-of-operations)
6. [Verification](#6-verification)
7. [Docs and CHANGELOG on ship](#7-docs-and-changelog-on-ship)
8. [Risks and rollback](#8-risks-and-rollback)
9. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | One sidebar **panel** for Changes and History. They share one width preset. The title `DropDown` (“Changes” / “History”) is **removed**. |
| G2 | Spatial order is **Changes above History**. A **History** control at the **bottom of Changes**, **above the commit composer** (subject / comment / Commit…), switches to History with a **slide-up** animation (content moves up; History enters from below — “scroll down”). |
| G3 | A **Changes** control at the **top of History** switches to Changes with a **slide-down** animation (content moves down; Changes enters from above — “scroll up”). |
| G4 | `SidebarMode`, auto-mode on open, F9, branch dropdown on both views, Conflicts wizard under Changes, idle-refresh must-not-switch, and composer rules stay as shipped. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| One `ScrolledWindow` that freely scrolls Changes into History | Composer must stay pinned; lists are independently long; idle Changes refresh must not jump History |
| Hunk / partial stage | Still later (work-v1 / M1) |
| Pull, abort merge, rebase, cherry-pick, amend, hooks | Trust / prior non-goals |
| Auto-open last repository | Denied |
| Auto-switch mode on live refresh | work-v1 invariant |
| Third dropdown/mode “Conflicts” | Wizard under Changes |
| New keyboard shortcut for the switcher | Buttons are focusable; F9 stays sidebar show/hide |
| `MimeType=inode/directory` | Denied |
| Cleaning unused `ChangesPane.stack` (none/clean/work) | Dead widget; only touch if S2 must reparent |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Dropdown is gone after S2; mode is still SidebarMode (Changes | History).
Conflicts is a Changes state, not a third slide target of its own.
F9 still shows/hides the one OverlaySplitView; it is not a mode switch.
Close repository still returns the empty canvas; it does not quit.
Do not auto-open the last repository.
Do not animate auto-mode on open, unload, or wizard↔idle inside Changes.
Do not execute repo hooks or a mergetool.
History accordion, A/B preview, and composer behavior stay; only the switcher and width change.
```

---

## 2. Current analysis

Shipped chrome (work-v1 W1–W3) is **one** `AdwOverlaySplitView`. The sidebar is an `AdwToolbarView` (`history-panel`):

| Layer | Widget today | Role |
|-------|----------------|------|
| Top bar | `AdwHeaderBar` | `gtk::DropDown` **Changes / History** (start) + local-branch `DropDown` (end) |
| Content | `gtk::Stack` `sidebar_stack` | Named children: `history` (commit `ScrolledWindow`), `changes` (`ChangesPane.lists` `ToolbarView`), `wizard` (conflict list) |
| Width | `sidebar_width_preset(mode)` | History **228–289px / 0.272**; Changes **240–300px / 0.27**; snap + `queue_allocate` on switch |
| Mode state | `mode_dropdown.selected()` + `sidebar_index` / `sidebar_mode_from_index` | `0` Changes, `1` History; `ignore_mode` avoids re-entry |
| Content host | `gtk::Stack` | `preview` vs `wizard` editor (unchanged) |

**Changes composer** is a **bottom bar** on `ChangesPane.lists` (`add_bottom_bar`), CSS `changes-composer`: Commit subject, Commit comment (`TextView`), Commit…. That is the “text blocks.” work-v1 W2 text said “composer on the content bar”; **shipped code and L4** put it in the sidebar. This program follows shipped code.

**Clean / empty Changes:** `fill_changes` also toggles `changes.stack` (`none` / `clean` / `work`), but that stack is **not** a `sidebar_stack` child. Visible Changes chrome is always `changes.lists`. Clean hides the composer and empties section wraps; the lists pane remains. The History switcher must still be reachable.

**Wizard:** `sync_changes_layout` sets `sidebar_stack` to `wizard` while `SidebarMode::Changes`. Composer hidden. A second History switcher lives on the wizard page (widgets have one parent).

**Switch path today:** `mode_dropdown.connect_selected_notify` → `apply_sidebar_mode`. History child: hide composer, empty preview copy. Changes child: `refresh_changes` + `maybe_select_changes_branch`. **No** `StackTransitionType` (instant). Idle 1s timer refreshes Changes **only** while the dropdown says Changes — must keep that using a `Cell<SidebarMode>` after the dropdown dies.

**Auto-mode:** `default_sidebar_mode` in `git.rs` (conflicted or dirty → Changes; else History) on successful open only. Tests already pin this. Do not animate that landing.

**Tests already in `window.rs` `picker_size`:** `sidebar_width_preset_history_is_shipped`, `sidebar_width_preset_changes_is_wider` (**will invert** when widths unify), `sidebar_mode_index_roundtrip`. Git: `default_sidebar_mode_*`. QA: those width tests are contracts to rewrite in S1, not leave green-and-wrong.

**Why not a shared vertical `ScrolledWindow`:** (1) composer is a pinned bottom bar, not a row between the two lists; (2) History accordion and Changes lists each already scroll; (3) Changes idle refresh would fight a shared adjustment; (4) wizard is a third named child. **Locked implementation:** keep `gtk::Stack`; set `SlideUp` / `SlideDown` for user-initiated Changes↔History only. That is the “as if scrolling” animation.

**Header after DropDown removal:** branch dropdown stays on the inner HeaderBar for **both** modes (shipped; ignore stale work-v1 “History-only” goal).

---

## 3. Locked shell

```text
┌─ unified sidebar 240–300px / 0.27 ───┬─ content ─────────────┐
│ [branch dropdown]                    │                       │
│                                      │  History  → A/B       │
│ History page                         │  Changes  → A/B       │
│   [Changes ▲]   pinned top           │  wizard   → 3-way     │
│   commit accordion (own scroll)      │                       │
│                                      │                       │
│ Changes page                         │                       │
│   Unstaged / Staged (own scroll)     │                       │
│   [History ▼]   pinned above composer│                       │
│   subject / comment / Commit…        │                       │
│                                      │                       │
│ Wizard (still Changes mode)          │                       │
│   remaining conflicts                │                       │
│   [History ▼]   pinned bottom        │                       │
│   composer hidden                    │                       │
└──────────────────────────────────────┴───────────────────────┘
```

### Width

| | min | max | fraction |
|--|-----|-----|----------|
| **Both modes** | **240** | **300** | **0.27** |

Retire History 228 / 289 / 0.272. History accordion gets ~12px; Changes headings keep the room they already use. `apply_sidebar_mode` still snaps min/max/fraction (same numbers both ways) so a drag does not stick.

### Animation

User-initiated mode change only:

| From | To | Motion | GTK |
|------|----|--------|-----|
| Changes (idle or wizard) | History | Scroll down | `StackTransitionType::SlideUp` |
| History | Changes (idle or wizard) | Scroll up | `StackTransitionType::SlideDown` |
| Same mode | Same | None | `None` |
| Open / unload / programmatic | Either | None | `None` (set type None, then child) |
| Wizard ↔ idle Changes | (same mode) | None | Instant (existing `sync_changes_layout`) |

Testable helper (no GTK init in the assertion):

```text
enum SidebarSlide { Up, Down, None }

sidebar_slide(from, to) -> SidebarSlide
  Changes → History = Up
  History → Changes = Down
  else None

sidebar_mode_animates(reason) -> bool
  UserClick = true
  OpenRepo | Unload | Programmatic = false
```

Map `SidebarSlide` to `gtk::StackTransitionType` only in `apply_sidebar_mode`. Duration: GTK default (~200ms). Respect `gtk-enable-animations` (GtkStack already does). Do not add a second `TimedAnimation` path.

### Switcher widgets

| Where | Label | Icon | Position |
|-------|-------|------|----------|
| Changes `ToolbarView` | **History** | `pan-down-symbolic` | `add_bottom_bar` **before** composer (stacked above it) |
| Wizard lists | **History** | `pan-down-symbolic` | Bottom of that page |
| History page | **Changes** | `pan-up-symbolic` | Pinned top of the history stack child (wrap today’s scroll in `ToolbarView` or `Box`) |

Accessible names match labels. Tooltip: “Show History” / “Show Changes”. Full width, `flat`. Not a `DropDown`. Two History buttons are required (one parent each).

Visible whenever a repository is open and that stack page is showing — including **clean** Changes (composer hidden) and **wizard**. Hidden with the rest of repo chrome when the canvas is empty.

### Mode state after S2

Replace `mode_dropdown` + `ignore_mode` with `Rc<Cell<git::SidebarMode>>` (name e.g. `sidebar_mode`). `apply_sidebar_mode(reload, mode, reason)` updates the cell, width snap, stack transition, visible child, composer, preview empty copy. Idle timer and `clear_sidebar_file_preview` read the cell.

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `sidebar_stack` already has `history` / `changes` / `wizard` | Reuse; add transitions; do not add a fourth named child |
| Composer is a Changes `ToolbarView` bottom bar | History button is another bottom bar **above** it; do not move composer to content |
| `changes.stack` (none/clean/work) is unused in the tree | Do not treat it as the switcher host |
| Branch dropdown is packed on the inner HeaderBar and stays visible in Changes | Keep it; removing the mode `DropDown` leaves branch as the only title-bar control |
| `default_sidebar_mode` + tests live in `git.rs` | S1/S2 do not change the open-repo rule |
| Width tests assert Changes **wider** than History | S1 rewrites those tests in the same change set |
| F9 / `chrome.rs` “Sidebar” | Unchanged unless copy names the dropdown |
| L4 still says “sidebar title switches Changes and History” | S2 updates README, PLAN-CONCEPT §5, `git-mgr(1)`, CHANGELOG |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Window chrome | `crates/app/src/window.rs` |
| Shortcuts | `crates/app/src/chrome.rs` (deny unless F9 string names the dropdown) |
| L4 | `CHANGELOG.md` · `README.md` · `PLAN-CONCEPT.md` · `data/git-mgr.1` |
| Execution | `docs/WORKBOARD.md` · this annex |

`git.rs` loaders, SECURITY writes, Nautilus, packaging: deny.

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map row; PLAN-CONCEPT §8 pointer; README Operator prompts | Product Rust; CHANGELOG user-facing switcher claim |
| **S1** | `window.rs` width + `SidebarSlide` / animate-reason helpers and their unit tests | DropDown removal; new buttons; L4 chrome copy; `git.rs`; Nautilus |
| **S2** | `window.rs` switcher widgets + stack transitions + mode cell; L4 + CHANGELOG; `chrome.rs` only if F9 copy | Shared ScrolledWindow; new Git writes; auto-switch on refresh; Python |

---

## 5. Master order of operations

```text
S0 Register annex + QA contracts      [this change set]
   → board Optional annex points here
        │
        ▼
S1 Unified width + slide helpers
   → both modes 240–300 / 0.27; T-width and T-slide green; DropDown still present
        │
        ▼
S2 Switcher buttons + stack animation + L4
   → DropDown gone; buttons + slides; docs match
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Board + OOO before chrome | Annex linked; S1 brief filled |
| **S1** | Helpers | Width/slide are testable without ripping the DropDown | T1–T6 green; dropdown still switches; both presets equal |
| **S2** | Shell | Buttons + animation need the helpers | No DropDown; G2–G3; L4 + CHANGELOG; Domain B/A + `cargo test --all-targets` |

Defer S2 widget lists until S2 is `active`. S1 tracker: create `s1.md` when S1 is marked `active`.

### Active phase brief

S1 is **`done`** (`9536e91`). S2 is **`active`**.

### S1

| Field | Value |
|-------|--------|
| **Current state** | `sidebar_width_preset` returns History 228–289 / 0.272 vs Changes 240–300 / 0.27. No slide helper. Tests assert Changes is wider. |
| **Issue** | G1 requires one width; S2 needs a testable slide direction without GTK widget tests. |
| **Fix** | Both modes return `(240.0, 300.0, 0.27)`. Add `SidebarSlide` + `sidebar_slide` + `sidebar_mode_animates`. Rewrite width tests; add T3–T6. Keep `sidebar_index` / DropDown. |
| **Allow** | `crates/app/src/window.rs` (helpers + `picker_size` tests) |
| **Deny** | DropDown / HeaderBar widgets; L4 product sentences; `git.rs`; `chrome.rs`; Nautilus |
| **Exit** | T1–T6 pass; `cargo fmt --check` + kit clippy; `cargo test --all-targets`; DropDown still the switcher |

### S2

| Field | Value |
|-------|--------|
| **Current state** | Unified width and slide helpers exist. Title DropDown still switches. Composer is a Changes bottom bar. |
| **Issue** | G1–G3 require buttons + slide; DropDown must go. |
| **Fix** | `sidebar_mode` cell; History/Changes switcher buttons; `apply_sidebar_mode(..., reason)` sets GtkStack transition; wizard has its own History button; L4 + CHANGELOG. |
| **Allow** | `crates/app/src/window.rs`; L4 listed in §7; this annex; workboard |
| **Deny** | Shared ScrolledWindow; `git.rs`; Nautilus; new shortcuts; auto-switch on refresh |
| **Exit** | No DropDown; G2–G3; L4 + CHANGELOG; Domain B/A + `cargo test --all-targets` |

---

## 6. Verification

Declared Domain B/A only from inventory. **`cargo test` is not Domain A/B**; it is a product fixture check for this program (same as work-v1). Do not invent `meson test`. Python gates: **skip** (Nautilus denied).

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | [Author checklist](../../../../kit/MARKDOWN-STANDARD.md#author-checklist); relative links; workboard same change set |
| S1 | `cargo fmt --check`; kit clippy; `cargo test --all-targets` (T1–T6 + existing `default_sidebar_mode` / preview-side tests). `cargo audit` if Rust helpers ship |
| S2 | Domain B fmt + kit clippy; Domain A `cargo audit`; `cargo test --all-targets`; visual: one width, no DropDown, slides on button, no slide on open |

| ID | Contract | Phase |
|----|----------|-------|
| T1 | `sidebar_width_preset(History) == sidebar_width_preset(Changes)` | S1 |
| T2 | That tuple is `(240.0, 300.0, 0.27)` | S1 |
| T3 | `sidebar_slide(Changes, History) == SidebarSlide::Up` | S1 |
| T4 | `sidebar_slide(History, Changes) == SidebarSlide::Down` | S1 |
| T5 | `sidebar_slide(mode, mode) == SidebarSlide::None` | S1 |
| T6 | `sidebar_mode_animates(UserClick)`; not for `OpenRepo` / `Unload` / `Programmatic` | S1 |
| T7 | `default_sidebar_mode` still dirty/conflict → Changes, clean → History | S1/S2 (existing `git.rs` tests) |
| T8 | `sidebar_mode_from_index` round-trip **until S2 removes the DropDown**; then delete or replace with cell tests | S1 keep / S2 update |
| T9 | Idle refresh does not change `SidebarMode` | S2 (behavior; timer still Changes-only) |
| T10 | Existing `change_preview_side_*` still pass | S1/S2 |

S2 manual (not Domain A/B): open dirty repo lands on Changes **without** a slide; History button above composer; History page Changes button at top; F9 still toggles the split; wizard still has a History button; reduced-motion / `gtk-enable-animations=false` is instant.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S0 | Workboard + annex indexes + RULES map + PLAN-CONCEPT §8 pointer + README Operator prompts. **No** CHANGELOG product row |
| S1 | — (helpers only; no user-facing copy) |
| S2 | `CHANGELOG.md` (Changed: unified width; Removed: sidebar title DropDown; Added: switcher buttons + slide). `README.md` Overview. PLAN-CONCEPT §5 chrome. `data/git-mgr.1` “sidebar title switches”. `chrome.rs` only if needed |

Promote G1–G3 to those L4 owners in the **same change set** as S2 code ([contracts](../../../../kit/rules/contracts.md)).

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| SlideUp/SlideDown feel inverted vs “scroll down” | T3/T4 lock the enum; S2 maps Up→`SlideUp`, Down→`SlideDown`. If a build feels wrong, swap the map only — do not reverse G2/G3 labels |
| Open-repo auto-mode flashes History→Changes | `sidebar_mode_animates(OpenRepo) == false`; set transition `None` before `set_visible_child_name` |
| Wizard has no path to History after DropDown removal | Second History button on the wizard page (G2) |
| History 228px accordion regresses at 240 | Width is +12px; if rows wrap, S2 may set expander CSS, not split the preset again |
| Composer covered or moved | History bar is a **separate** bottom bar above composer; do not put the button inside the composer box |
| Reduced motion | GtkStack + `gtk-enable-animations`; no custom ticker |

Rollback: revert the phase commit; work-v1 dropdown + two widths remain in `docs/plan/archive/work-v1/`.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | S2 brief filled; S1 shipped `9536e91`; S2 shipped `d8ad02f`; annex archived (2026-09-04) |
| 1.0.0 | S0: analysis + locked shell + QA contracts (2026-09-04) |
