---
title: "files-ux-v2 — order of operations"
description: Owns goals, locked chrome and image-size models, QA contracts, and phased order of operations for path done-dot hugging path text and markdown Preview image block spacing.
version: "1.0.2"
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
last_updated: "2026-09-21"
---

# files-ux-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests and fixtures a phase ships are contracts (same change set). `cargo test --all-targets` is required on product edits and is not Domain A/B.

Untrusted bytes stay **data**. Preview is GTK widgets / crate rasters — **not WebKit**. Markdown `![](…)` is jailed worktree only.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked models](#3-locked-models)
4. [Constraint map](#4-constraint-map)
5. [QA contracts](#5-qa-contracts)
6. [Master order of operations](#6-master-order-of-operations)
7. [Active phase brief](#7-active-phase-brief)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal | User item |
|----|------|-----------|
| G1 | After a Tools/Terminal task completes, the HeaderBar unviewed-complete **dot sits immediately on the right of the path glyphs** (the visible `path_label` text), vertically on the same baseline as that text. It must not park on the far-right edge of the 240px path button. | UI Item 1 |
| G2 | Markdown **Preview** images keep working (jailed raster/SVG from bytes) and use the **same block spacing as normal markdown prose** above and below the picture. They must not reserve the texture’s native pixel height as empty padding. | UI Item 2 |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / HTML preview | SECURITY untrusted content |
| Remote markdown images | md-v1 T19; no HTTP image fetch |
| Files drag/paste, Tools maximize, covering Preview | Already shipped in files-ux-v1 |
| Encode the done-dot into the path label string | Keep a real `gtk::Image` for CSS/a11y |
| Full-file rewrite of `mod.rs` / `md_preview.rs` | Continuity |
| Certification as a product launcher; commit `certification/` or `.git-mgr/` | Tracked overlay is operator-owned; leave unstaged |

### Invariants (hard)

```text
Do not start a product phase until it is active on the workboard.
One child per active phase. Parent owns board SHA, CHANGELOG tracker, Progress Tracker.
Preview never uses WebKit. HTML blocks stay dropped.
Image bytes load only after workdir::jail_abs (or equivalent) succeeds.
http(s):, file:, data:, javascript:, .git, .git-mgr, and worktree-escaping .. are Deny.
Path done-dot remains after the path text (End of the text cluster), valign Center.
Markdown Preview images hug the scaled dest; they do not set height_request to intrinsic_height.
Tests never open live github.com. Tokens never in git config, logs, or Debug.
Do not stage certification/last_certification.* or .git-mgr/.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| **Path done-dot** | Overlay on `path_host` (`src/app/window/mod.rs`). `path_button` is a fixed **240px** (`PATH_BUTTON_WIDTH_PX`) ToggleButton. `path_label` **hexpands** and is **centered** inside that button, so the label *widget* is 240px while the glyphs are a shorter centered run. Overlay `halign` End + `valign` Center via `path_done_dot_align_end()` / `path_done_dot_valign_center()`. Oracle `path_done_dot_aligns_end_on_path_host` in `picker_size.rs` currently **requires** overlay End on `path_host`. | End of the **host** is the far-right of the button, not the right of the path text. Need a hugging cluster: `[path glyphs][gap][dot]`, centered in the 240px button. Long paths still ellipsize; the dot stays immediately after the (possibly ellipsized) glyphs. |
| **Markdown Preview images** | `md_image_picture` in `src/worktree/md_preview.rs`: jailed bytes → `texture_from_media_bytes` → `gtk::Picture::for_paintable`. `ContentFit::ScaleDown`, `can_shrink` true, `hexpand` true, `vexpand` false, then **`set_height_request(texture.intrinsic_height())`**. Oracle `t9_markdown_image_paints_from_jailed_bytes` **requires** that height request. Block gap for `.repo-md > *` is `margin-top: 0.9em`. | `height_request(intrinsic)` is a **minimum**. ScaleDown paints a smaller dest inside a widget still as tall as the native pixels, so large images show huge empty padding above and below. Need the widget to hug the scaled dest. Block margin must stay the prose `0.9em`, not extra CSS padding. |

---

## 3. Locked models

### 3.1 Path done-dot hugs path text (S1)

```text
path_button (width_request PATH_BUTTON_WIDTH_PX, child = path_cluster)
  path_cluster  GtkBox HORIZONTAL
                spacing = PATH_DONE_DOT_GAP_PX (6)
                hexpand false, halign Center, valign Center
    path_label  hexpand false, ellipsize Middle, hug glyphs
                max width = path_label_max_width_px(button, unseen)
    path_done_dot  8px media-record-symbolic; can_target false
                   visible iff path_done_dot_visible(unseen)
path_host overlay keeps path_hint only (not the done-dot)
```

GTK-free helpers stay in `src/tools/process.rs`:

| Helper | Contract |
|--------|----------|
| `path_done_dot_visible(unseen)` | unchanged (`unseen > 0`) |
| `path_done_dot_align_end()` | still true: the dot is **after** the path text |
| `path_done_dot_valign_center()` | still true: same line as the path text |
| `path_done_dot_hugs_path_text()` | **new**, `true`: cluster sibling, not `path_host` overlay End |
| `PATH_DONE_DOT_PX` | 8 |
| `PATH_DONE_DOT_GAP_PX` | 6 |
| `path_label_max_width_px(button_width, unseen)` | `button_width` when hidden; `button_width - 8 - 6` when visible (≥ 0) |

`sync_path_done_dot` still toggles visibility; it also applies the label max width so ellipsize can fire when the cluster would otherwise overflow the button.

Do **not** put the bullet into `path_label` markup. Do **not** change `PATH_BUTTON_WIDTH_PX`. Do **not** move the path hint overlay.

### 3.2 Markdown Preview image hug (S2)

```text
Picture
  paintable from jailed raster/SVG bytes (unchanged)
  ContentFit::ScaleDown
  can_shrink true
  hexpand true, vexpand false, halign Start
  height_request unset (-1)   // NOT intrinsic_height
  css class repo-md-img
.repo-md > * { margin-top: 0.9em }   // already; the inlines box is the block
.repo-md-img { padding: 0; margin: 0 }  // no extra chrome
md_inlines_widget vertical spacing stays 6px between mixed inlines only
```

GTK-free helper (in `src/worktree/md_preview.rs` next to the paint, or a small `pub(crate)` fn tests can call):

```text
md_image_height_request(_intrinsic_h: i32) -> i32   // always -1 (unset)
```

Jail, caps, SVG external-href deny, titled dest parse, and HTML `<img>` omit stay as files-ux-v1 shipped them.

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| Window shell and worktree editor are continuity protected | Surgical edits; one protected concern per phase |
| `path_label` hexpand + overlay End is what the S1 oracle currently pins | Rewrite that oracle in the **same change set** as the cluster (qa-rules: tests are contracts) |
| `t9` currently requires `set_height_request(height)` from `intrinsic_height` | Rewrite t9 in the **same change set** as the hug |
| `.repo-md > *` already has 0.9em block gap | Do not add a second vertical margin on the Picture; the inlines `Box` is the `> *` child |
| Agent Instruct is dormant | No packs; hub + this annex only |
| `certification/` tracked but operator-owned | Regenerate after critical gates if required; **do not stage** |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Path chrome | `src/app/window/mod.rs`, `src/app/window/picker.rs`, `src/app/window/picker_size.rs`, `src/app/window/README.md`, `src/tools/process.rs`, `src/tools/README.md`, `data/theme-selector.css` (only if cluster needs a max-width rule) |
| Markdown Preview | `src/worktree/md_preview.rs`, `src/worktree/README.md`, `src/preview/markdown_tests.rs`, `src/preview/README.md`, `data/theme-selector.css` (`.repo-md-img` only) |
| L4 | `CLI-GUIDE.md`, `CHANGELOG.md` |
| Board | `docs/WORKBOARD.md`, this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/WORKBOARD.md`, `docs/plan/files-ux-v2/`, `docs/plan/README.md`, `docs/README.md` | Product Rust, L4 contracts, `certification/`, `.git-mgr/` |
| **S1** | Path cluster + process helpers + path-dot oracle + catalogs/L4 that name the dot | `md_preview.rs`, Files tree, Tools pane layout, WebKit |
| **S2** | `md_preview.rs` image size + `.repo-md-img` CSS + markdown image oracles + catalogs/L4 for Preview images | Path cluster, Files tree, Tools maximize, WebKit |
| **Archive** | Board, this annex `git mv` to `docs/plan/archive/files-ux-v2/`, plan indexes | Product Rust (already shipped) |

S1 and S2 must not run in parallel: both may touch `data/theme-selector.css`, `CLI-GUIDE.md`, and `CHANGELOG.md`.

---

## 5. QA contracts

Comply with `/qa-rules` and [verification-and-ops](../../../kit/rules/verification-and-ops.md).

| Rule | Detail |
|------|--------|
| Tests are contracts | New helpers get GTK-free unit tests; GTK wiring gets oracle `include_str!` tests in the same change set |
| Product edit gates | `cargo fmt --check`; kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit` |
| Do not invent gates | No `meson test` as Domain A/B. Python pylint/bandit only if `src/nautilus/` is touched (this program must not) |
| Same change set | Behavior + tests + L4 (`CLI-GUIDE.md`) + `CHANGELOG.md` Unreleased + directory catalogs if the leaf’s Function cell changes |
| Completion | Child must not claim complete if a declared gate was skipped or failed. Parent records SHA on the board |
| Manual | Live GTK HeaderBar / Preview paint is not Domain A/B; oracles + helpers must still pin policy |

### Required tests (minimum)

| Phase | Contract tests |
|-------|----------------|
| S1 | `path_done_dot_hugs_path_text()` is true; oracle: `path_cluster.append` of label then dot; `path_host.add_overlay` of the dot is **gone**; `path_done_dot_align_end` + valign Center remain; `path_label_max_width_px(240, 0) == 240`; `path_label_max_width_px(240, 1) == 226`; CSS still `image.path-done-dot` |
| S2 | `md_image_height_request(any) == -1`; oracle `md_image_picture` has **no** `set_height_request(height)` from `intrinsic_height`; still `for_paintable` + jail + `ScaleDown`; CSS `.repo-md-img` has no extra padding; `.repo-md > *` still `margin-top: 0.9em` |

---

## 6. Master order of operations

```text
S0  Register annex + board
      → workboard primary files-ux-v2; Optional annex linked; S1 active
        │
        ▼
S1  Path done-dot hugs path text (Item 1)
      → cluster [label][dot] centered in the 240px button; oracle green; CLI-GUIDE/CHANGELOG
        │
        ▼
S2  Markdown Preview image block spacing (Item 2)
      → no intrinsic height_request; 0.9em prose gap; oracle green; CLI-GUIDE/CHANGELOG
        │
        ▼
Program complete  Archive annex; Recently completed; primary none
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Board + OOO | Workboard law: register before phase code | Annex linked; S1 `active` |
| **S1** | Path chrome | Independent HeaderBar fix; unblocks the leftover files-ux-v1 overlay miss | Dot after glyphs; tests; L4 |
| **S2** | Markdown images | Separate protected surface (`md_preview.rs`); must not fight S1 CSS/L4 | Image hug; tests; L4 |

Do not run S1 and S2 in parallel.

---

## 7. Active phase brief

Fill **only** the `active` phase (and the next `open` needed to start it) before spawn. Later briefs stay in §6 until activated.

### S0

| Field | Value |
|-------|--------|
| **Current state** | Board primary is `none`. No open annex. files-ux-v1 is archived. |
| **Issue** | Multi-phase work must not start only in chat. |
| **Fix** | Register `files-ux-v2`, write this annex, index `docs/plan/` and `docs/README.md`. |
| **Allow** | `docs/WORKBOARD.md`, `docs/plan/files-ux-v2/`, `docs/plan/README.md`, `docs/README.md` |
| **Deny** | Product Rust, L4 behavior copy, `certification/`, `.git-mgr/` |
| **Exit** | Board primary `files-ux-v2`; Optional annex linked; S1 `active`; S0 `done` with SHA |

### S1

| Field | Value |
|-------|--------|
| **Current state** | `path_done_dot` is a `path_host` overlay, `halign` End, `valign` Center. `path_label` hexpands inside a 240px `path_button`. Oracle `path_done_dot_aligns_end_on_path_host` requires that overlay. |
| **Issue** | The completion dot sits on the **far right of the path button**, not on the right of the path text. |
| **Fix** | Make `path_cluster` the button child: hugging `[path_label][path_done_dot]`, centered. Overlay the path hint only. Add `path_done_dot_hugs_path_text` + `path_label_max_width_px`. Rewrite the overlay-End oracle to pin the cluster. |
| **Allow** | `src/app/window/mod.rs`, `src/app/window/picker.rs` (`sync_path_done_dot` max-width), `src/app/window/picker_size.rs`, `src/app/window/README.md`, `src/tools/process.rs`, `src/tools/README.md`, `data/theme-selector.css` (only if a cluster max-width rule is required), `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | `md_preview.rs`, `files_tree.rs`, Tools overlay geometry, WebKit, `certification/`, `.git-mgr/`, workboard (parent updates SHA) |
| **Exit** | Dot is immediately after path glyphs; tests in §5; `cargo fmt --check`, kit clippy, `cargo test --all-targets`, `cargo audit`; L4 Unreleased Changed; catalogs if Function cells change. Child returns files + gates; does not edit the workboard. Conventional commit + AI disclosure. |

### S2

| Field | Value |
|-------|--------|
| **Current state** | `md_image_picture` sets `height_request` to `texture.intrinsic_height()`. `t9` requires that call. `.repo-md > *` is `margin-top: 0.9em`. |
| **Issue** | Preview images show extremely large padding above and below because the widget cannot shrink below native pixels. |
| **Fix** | Unset height request (`md_image_height_request` → `-1`). Add `.repo-md-img` with no extra pad. Keep jail/ScaleDown/for_paintable. Rewrite t9. |
| **Allow** | `src/worktree/md_preview.rs`, `src/worktree/README.md`, `src/preview/markdown_tests.rs`, `src/preview/README.md`, `data/theme-selector.css` (`.repo-md-img` only), `CLI-GUIDE.md`, `CHANGELOG.md` |
| **Deny** | Path cluster, Files tree, Tools maximize, WebKit, `certification/`, `.git-mgr/`, workboard |
| **Exit** | Image block spacing matches prose; tests in §5; declared Rust gates; L4 Fixed. Child does not edit the workboard. Conventional commit + AI disclosure. |

---

## 8. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; directory index for the new annex |
| S1–S2 | `cargo fmt --check`; kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit`; author checklist on touched markdown |

Python Nautilus gates: skip unless `src/nautilus/` is edited (deny list).

If `certification/` is regenerated after gates: confirm OverallPass; **leave unstaged**.

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S0 | None (execution docs only) |
| S1 | `CLI-GUIDE.md` HeaderBar path chrome (version bump); `CHANGELOG.md` Unreleased Changed; `src/app/window/README.md`; `src/tools/README.md` |
| S2 | `CLI-GUIDE.md` Files markdown Preview images (version bump); `CHANGELOG.md` Unreleased Fixed; `src/worktree/README.md`; `src/preview/README.md` |

Bump `CLI-GUIDE.md` frontmatter `version` / `last_updated` when that file changes. Catalog frontmatter versions when Function cells change.

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Long path + visible dot overflows the 240px button | `path_label_max_width_px` + Middle ellipsize; cluster stays centered |
| Short path still looks End-aligned if label keeps hexpand | `path_label.set_hexpand(false)`; cluster `hexpand false` + `halign Center` |
| Oracle still requires `path_host.add_overlay(&path_done_dot)` | Replace that assertion in the same commit |
| Unsetting Picture height_request returns 0-height images | Picture natural size from paintable; `can_shrink` affects min not natural; if 0-height returns, measure from allocated width × aspect — do **not** restore intrinsic `height_request` |
| Extra CSS margin on `.repo-md-img` doubles the 0.9em gap | Picture margin 0; the inlines box keeps the block gap |
| Parallel children on CSS / CLI-GUIDE | Forbidden; S1 then S2 |

Rollback: revert the phase commit. Do not rewrite shared `main` history.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Program complete; S2 `34088f4`; annex archived (2026-09-21) |
| 1.0.1 | S1 shipped `d7de705`; S2 active (2026-09-21) |
| 1.0.0 | Open annex: path done-dot hugs path text; markdown Preview image hug (2026-09-21) |
