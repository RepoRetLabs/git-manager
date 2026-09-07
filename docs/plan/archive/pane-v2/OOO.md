---
title: "pane-v2 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for Tools overlay file-view spring (including maximize), editor input while the overlay is open, and removing the overlay drop shadow.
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
last_updated: "2026-09-07"
---

# pane-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — no Git network; editor Save stays jailed.  
**Predecessor:** [pane-v1](../pane-v1/OOO.md) (right Tools pane) and [repo-v4](../repo-v4/OOO.md) (content slide).

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current state evaluation](#2-current-state-evaluation)
3. [QA contracts](#3-qa-contracts)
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
| G1 | Opening, closing, and **maximizing** the Tools overlay use the same spring for the pane **and** the file view. Editor/GitHub/wizard do not reflow every frame (inset applies at rest). |
| G2 | With the overlay open, the Repository file stays **editable and focusable** (click and type in the remaining space). |
| G3 | The open Tools overlay has **no drop shadow** (and still no dimming). |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Changing Before\|After translate math | repo-v4 G4; After stays readable |
| Click-away hide / unpin | pane-v1: overlay stays until F4, Ctrl+], last-tab, Esc |
| Dock After-only | Persistent mode unchanged |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
OverlaySplitView spring stays (1, 0.5, 500).
PreviewDiff remains Translate; empty/binary remain live inset.
Editor Save stays jailed; no Git network.
```

---

## 2. Current state evaluation

Live GTK after repo-v4 S4 (`610ffbb`).

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| File view is choppy / does not follow the pane spring | `play_preview_slide` targets `preview.stack`; skips animation when that stack is unmapped (Repository editor is a sibling). Editor inset reallocates GtkSourceView every frame (`wrap_mode` WordChar). | Animation widget is the preview stack, not the mapped tools split. Inset is live for editor. | **S1** |
| Maximize has no animation | `apply_tools_expanded` requests a spring, but the same unmapped skip snaps progress to 2. Overlay `max_sidebar_width` then jumps to `TOOLS_MAX`. | Snap → width tick sees full cover immediately. | **S1** |
| Editing is impossible while the overlay is open | libadwaita `set_show_sidebar` sets `content_bin` `can_focus=false` when collapsed+shown. Shield is a full-size `widget` gizmo. | Overlay is a modal utility pane; we already disable the shield at build, not `can_focus` after show. | **S2** |
| Drop shadow on the right panel | `AdwShadowHelper` children `shadow` / `border` / `outline` / `dimming`. CSS only clears dimming background. | Shadow gizmos stay visible at overlay rest (`shadow_progress` 0). | **S3** |

### Code anchors (do not “fix” here)

| Surface | Path |
|---------|------|
| Slide play | `window.rs` `PreviewPane::play_preview_slide` |
| Inset allocate | `window.rs` `PreviewSlideLayout` |
| Overlay apply | `window.rs` `apply_tools_pane_mode` / `apply_tools_expanded` |
| Shield | `window.rs` `tools_split_passthrough_preview`; `pane.rs` `tools_overlay_is_click_shield` |
| Dimming CSS | `window.rs` `install_picker_css` `overlay-split-view.tools-split > dimming` |

---

## 3. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `play_preview_slide` uses the Tools split as the spring widget, not only `preview.stack.is_mapped()` | S1 | unit (`include_str`) |
| T2 | `tools_content_slide_live` is false for Editor, GitHub, Wizard | S1 | unit |
| T3 | Editor/GitHub/wizard clips are `inset_at_rest`; empty/binary stay live `inset` | S1 | unit (`include_str`) |
| T4 | `apply_tools_expanded` plays the cover spring (`tools_cover_animates`) | S1 | unit (`include_str`) |
| T5 | `tools_overlay_keeps_content_input` is true while the pane is shown | S2 | unit |
| T6 | `tools_overlay_is_content_bin` matches a `widget` with a child and without `background` / `sidebar-pane` | S2 | unit |
| T7 | `apply_tools_pane_mode` restores content input after show | S2 | unit (`include_str`) |
| T8 | Click shield (`widget`, no child) still `can_target=false` | S2 | unit |
| T9 | Tools-split CSS zeros `shadow` (and border/outline) | S3 | unit (`include_str`) |
| T10 | Dimming stays transparent | S3 | unit (`include_str`) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `content_host` Stack unmaps hidden children | S1 clock must be `tools_split` (mapped while a repo is open) |
| GtkSourceView wrap reflows on every allocate width | S1 editor inset only at rest (0 / 1 / 2) |
| Overlay width follows `slide_progress` via a tick | S1 spring must actually run for maximize |
| libadwaita sets `content_bin` `can_focus` on show | S2 restore after `set_show_sidebar` |
| Shadow helper re-shows gizmos on allocate | S3 CSS opacity/min-size, not a one-shot `set_visible` |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Overlay helpers | `crates/app/src/pane.rs` |
| Slide + overlay apply + CSS | `crates/app/src/window.rs` |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/pane-v2/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | Slide clock; rest-only inset; cover spring; T1–T4; S1 L4 | Content `can_focus`; shadow CSS; preview translate math |
| **S2** | Content input restore; shield passthrough after show; T5–T8; S2 L4 | Shadow CSS; changing slide kinds |
| **S3** | Tools-split shadow/border/outline CSS; T9–T10; S3 L4 | Click-away hide; dock After-only |

---

## 5. Master order of operations

```text
pane-v1 / repo-v4  overlay + content slide   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T10
   → board Optional annex; no product Rust
        │
        ▼
S1 File-view spring matches overlay (including maximize)
   → T1–T4; G1
        │
        ▼
S2 Editor stays editable under the overlay
   → T5–T8; G2
        │
        ▼
S3 No overlay drop shadow
   → T9–T10; G3
```

S1 first: motion is the reported visual bug and unblocks maximize.  
S2 next: input is independent of rest-only inset.  
S3 last: chrome only.

Defer per-phase implementation notes until that phase is `active`.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | Overlay spring on the pane; editor inset live; content_bin not focusable; shadow gizmos drawn |
| **Issue** | Three overlay polish items |
| **Fix** | Register evaluation + T1–T10. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T10 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | `play_preview_slide` gated on `preview.stack.is_mapped()`; editor inset live |
| **Issue** | G1 |
| **Fix** | Spring widget is `tools_split`; editor/GitHub/wizard `inset_at_rest`; expand plays cover spring |
| **Allow** | `pane.rs` live/rest helpers; `window.rs` slide clock + clips; T1–T4; S1 L4 |
| **Deny** | Content `can_focus`; shadow CSS; preview translate math |
| **Exit** | T1–T4; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S1) spring clock mapped; overlay still sets `content_bin` `can_focus=false` |
| **Issue** | G2 |
| **Fix** | Restore content input after show; keep the click shield untargetable |
| **Allow** | Content input restore; shield passthrough after show; T5–T8; S2 L4 |
| **Deny** | Shadow CSS; changing slide kinds |
| **Exit** | T5–T8; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S3

S3 is **`done`**. Tracker: [s3.md](./s3.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S2) editor can focus; shadow gizmos still drawn |
| **Issue** | G3 |
| **Fix** | Tools-split CSS zeros shadow/border/outline; dimming stays transparent |
| **Allow** | Tools-split shadow CSS; T9–T10; S3 L4 |
| **Deny** | Click-away hide; dock After-only |
| **Exit** | T9–T10; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; no product Rust |
| S1–S3 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post on S3 |

Do not invent gates that are not in the project inventory / verification table.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S1 | CHANGELOG · `git-mgr(1)` (maximize / file-view spring) · PLAN-CONCEPT live |
| S2 | CHANGELOG · README / `git-mgr(1)` (overlay does not block edit) |
| S3 | CHANGELOG · `git-mgr(1)` (no drop shadow) · PLAN-CONCEPT if needed |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Rest-only inset snaps wrap once at settle | One reflow; cheaper than per-frame wrap |
| `can_focus` restore races libadwaita | Call after `set_show_sidebar`; again on notify |
| CSS misses a shadow node | Name `shadow`, `border`, `outline`, keep dimming transparent |

Rollback: revert the phase commit; overlay behavior returns to repo-v4 S4.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | Archived under docs/plan/archive/pane-v2/ (2026-09-07) |
| 1.0.3 | S3 shipped (no overlay shadow); archive next (2026-09-07) |
| 1.0.2 | S2 shipped (editor input); S3 next (2026-09-07) |
| 1.0.1 | S1 shipped (file-view spring); S2 next (2026-09-07) |
| 1.0.0 | S0: evaluation + T1–T10 (2026-09-07) |
