---
title: "files-preview-v1 — order of operations"
description: Owns goals, locked media and undo models, QA contracts, and phased order of operations for jailed image/PDF preview, Files paste/deselect, task-complete chrome, and published Undo hide.
version: "1.0.6"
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
last_updated: "2026-09-20"
---

# files-preview-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md)  
**QA:** tests and fixtures a phase ships are contracts (same change set). Live github.com is manual, not Domain A/B.

Untrusted bytes stay **data**. Preview is GTK widgets / cairo rasters — **not WebKit**. Markdown `![](…)` is jailed worktree only. **Undo last commit** stays a confirmed unpublished-tip verb; this program **hides** it when the tip is already on upstream so a GitHub-hosted clone cannot be clicked into a failing dialog.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Evaluation (current vs gap)](#2-evaluation-current-vs-gap)
3. [Locked models](#3-locked-models)
4. [Runtime order of operations](#4-runtime-order-of-operations)
5. [Constraint map](#5-constraint-map)
6. [QA contracts](#6-qa-contracts)
7. [Master order of operations](#7-master-order-of-operations)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Markdown **Preview** paints CommonMark `![](src)` images that resolve inside the open worktree (jpg, jpeg, png, bmp, svg). Remote / `file:` / `data:` / HTML `<img>` stay omitted. |
| G2 | Files, GitHub, and History file preview show jpg / png / bmp / svg as images and pdf as a raster page — same jail and caps — instead of “binary and is not shown as text.” |
| G3 | Files tab accepts OS copy/paste of documents **and folders** into the jailed tree (clipboard `FileList` and `text/uri-list`). Destinations never land under `.git` or `.git-mgr`. |
| G4 | Clicking empty space **inside the Files list** (not a row) deselects. Row clicks and Ctrl/Shift multi-select stay. |
| G5 | After a Tools task completes, the HeaderBar unseen-complete **dot sits on the right** of the path control (above the repository path). |
| G6 | Ctrl+O worktree rows keep the icon **done-glow** and drop the extra **prefix complete-dot** to the left of the Git Manager icon. |
| G7 | Files drag-and-drop highlight wraps the **full** Files list parameter (not a half-height system outline). |
| G8 | Markdown fenced code (including ANSI-looking fences) has **no extra line gap** beyond the font’s own metrics. |
| G9 | Creating a markdown file opens Split with a live Preview without close/reopen. |
| G10 | **Undo last commit** remains for unpublished tips (`Ahead` / `NoUpstream`). It is **hidden** (not a dead click) when the tip is published (`Even` / `Behind` / `Diverged`) or otherwise illegal. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / Electron / HTML preview | SECURITY untrusted content |
| Remote markdown images or tracking pixels | md-v1 T19; no `gdk_pixbuf` from HTTP |
| Execute repo files, PDF JS, or SVG script/network | Untrusted content is data |
| Force-reset / rewrite of published GitHub history | SECURITY; push-v1 never force |
| Tools ConPTY / Windows preview | Research only (`docs/research/archive/windows-port.md`) |
| Nautilus extension paste | Optional package; Files tab is in-app |
| Full-file rewrite of `editor.rs` / `files_tree.rs` / `preview_host.rs` | Continuity |

### Invariants (hard)

```text
Do not start a product phase until it is active on the workboard.
Preview never uses WebKit. HTML blocks stay dropped.
Image/PDF bytes load only after workdir::jail_abs (or equivalent) succeeds.
http(s):, file:, data:, javascript:, .git, .git-mgr, and worktree-escaping .. are Deny.
GtkPicture::for_filename is not the security boundary; load capped jailed bytes.
SVG must not open sockets or follow external hrefs.
PDF is a cairo raster of local pages (distro poppler-glib); no JS, no print-to-ps shell.
OS paste copies into the jail; it does not move the source; it does not follow dest symlinks out.
Undo last commit never runs when classify_push_readiness is Even/Behind/Diverged.
Tests never open live github.com. Tokens never in git config, logs, or Debug.
```

---

## 2. Evaluation (current vs gap)

| Surface | Today | Gap |
|---------|--------|-----|
| **Markdown `![](src)`** | `resolve_md_image` + `gtk::Picture::for_filename`; HTTP/`..`/`/` denied; `is_file()` required | Filename load is TOCTOU; Picture may collapse (no min size); SVG/network; root-relative `/img` unlike `resolve_md_file`; HTML `<img>` omitted (keep omitted) |
| **New `.md` Split Preview** | `show_file` → `set_md_view(Split)` fills when `md_painted` differs | User: Preview empty until close/reopen. Treat as a fill/layout skip after `create_file` |
| **Files / GitHub / History preview** | NUL or non-UTF-8 → binary StatusPage | jpg/png/bmp/svg/pdf look “binary”; no shared `PreviewKind` |
| **Files paste** | In-app copy + `clipboard.read_value_async(FileList)`; `paste_external` copies dirs | OS Nautilus often offers `text/uri-list`; Ctrl+V may miss; folders from OS may no-op |
| **Files deselect** | Escape → `deselect_tree_editor`; no empty-list click | Click empty Files list should deselect only |
| **Drop highlight** | `DropTarget` COPY on `files`; no enter/leave CSS | System outline stops halfway |
| **Path done-dot** | Overlay on `path_host`, `halign Center`, `valign Start` | Move to the **right** of the path control |
| **Ctrl+O complete-dot** | Prefix `complete_dot` **and** `library-session-done` glow | Remove prefix dot; keep icon animation |
| **Fence spacing** | SourceView `line-height: 1.25` + padding; height from measure | Extra gap, worse on ANSI-looking fences |
| **Undo last commit** | Shown whenever status exists, not stash, not conflicted. Leaf **refuses** published | GitHub-hosted even clones still show the button; confirm then error. **Hide** when published |

**Issue 2 locked choice:** keep the verb for unpublished tips; **hide** it when the tip is published or illegal. Do not add rewrite of github.com history.

---

## 3. Locked models

### 3.1 Preview kind (socket-free)

Classifier `preview_kind(rel, sniff)` in `src/preview/` (GTK-free). Extension first; optional magic-byte sniff must not execute. First match wins.

| `PreviewKind` | When | Paint |
|---------------|------|-------|
| `Raster` | `.jpg` `.jpeg` `.png` `.bmp` (case-insensitive) | GTK image from capped jailed bytes |
| `Svg` | `.svg` | Rasterize locally with size cap; **no** external href / network |
| `Pdf` | `.pdf` | First page (or a small page cap) via distro **poppler-glib** cairo; no JS |
| `Markdown` | existing `is_markdown_path` | Unchanged editor Split (S2 images inside) |
| `Text` | UTF-8 under `EDITOR_TEXT_MAX`, not the kinds above | Existing SourceView |
| `Binary` | else (NUL, oversize, unknown) | Existing StatusPage |

**Caps (S1 constants, tests pin the numbers):**

| Cap | Value |
|-----|-------|
| Image file bytes | 20 MiB |
| PDF file bytes | 30 MiB |
| Decode pixels (width or height) | 8192 |
| SVG raster output | ≤ 4096 on the long edge |
| PDF pages decoded for preview | 1 (first page) |

**Deny (always):** scheme `http` `https` `file` `data` `javascript`; absolute host paths; `.git` / `.git-mgr`; `..` that leaves the jail; dest symlink escape.

### 3.2 Markdown images

Reuse `resolve_md_image` but align with `resolve_md_file` for in-tree `..` and worktree-root `/` **after** jail. Load **bytes** through the media helper (not `Picture::for_filename`). Alt text if resolve fails. Remote and HTML `<img>` stay omitted.

### 3.3 Undo visibility

```text
undo_commit_visible(stash_open, conflicted, has_status, tip_unpublished)
  = has_status && !stash_open && !conflicted && tip_unpublished
```

`tip_unpublished` is `PushReadiness::Ahead | NoUpstream` only. Even / Behind / Diverged / errors → hidden. Leaf `soft_undo_last_commit` still refuses published (defense in depth).

### 3.4 Task-complete chrome

| Control | After this program |
|---------|--------------------|
| HeaderBar `path_done_dot` | Visible when unseen complete > 0; **right** of the path button (`Align::End`) |
| Ctrl+O row prefix `complete_dot` | **Removed** |
| Ctrl+O icon `library-session-done` glow | **Unchanged** |

---

## 4. Runtime order of operations

Markdown Preview image:

```text
parse CommonMark Image { src, alt }
  → sanitize + resolve_md_image (jail)
  → preview_kind / load_preview_bytes (caps)
  → Raster/Svg widget
  → else alt (or omit)
```

File open (Files / GitHub / History):

```text
jail_abs(rel)
  → preview_kind
  → Raster/Svg/Pdf → media page (not binary StatusPage)
  → Markdown → existing show_file Split
  → Text → existing show_file
  → Binary → existing StatusPage
```

OS paste into Files:

```text
Ctrl+V / menu Paste / drop FileList
  → dest = paste_dest(selection)
  → FileList or text/uri-list → gio::File paths
  → paste_external per path (file or recursive dir)
  → refuse .git / .git-mgr / symlink dest escape
```

Empty-space deselect:

```text
Primary click on Files list
  → hit a row → existing select / toggle / range
  → hit empty space in the list only → deselect_tree_editor
  → click outside the list → no deselect (this program)
```

---

## 5. Constraint map

| Fact | Implication |
|------|-------------|
| Continuity: window, editor, markdown, git reset | Surgical edits; no full-file rewrites |
| `load_file` treats NUL as binary | S3 must classify by kind **before** the binary StatusPage |
| `Picture::for_filename` | S2/S3 must not treat it as the jail |
| Debian 13 | Raster via GTK pixbuf; PDF via **poppler-glib** (new meson + `.deb` Depends in S3). Do not vendor TLS |
| `undo_commit_visible` ignores push readiness | S1 changes the pure fn; S6 wires `classify_push_readiness` |
| `path_done_dot` is an overlay on `path_host` | S5 sets `halign End` (and a start margin if needed so it sits on the right edge) |
| `library_complete_dots` prefix | S5 stop creating/syncing that widget |
| Fence height uses `measure` + CSS `line-height: 1.25` | S2 set line-height 1 and pixels-inside so ANSI lines pack |
| No WebKit in Cargo.toml | Keep; PDF is poppler, not a browser |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Docs / board | `docs/WORKBOARD.md`, `docs/plan/files-preview-v1/` |
| Media protocol | `src/preview/` (new GTK-free leaf + tests + README) |
| Markdown IR | `src/preview/markdown.rs` (resolve only) |
| Markdown widgets | `src/worktree/md_preview.rs`, `editor.rs` (surgical), `editor_tests.rs`, `markdown_tests.rs` |
| File preview host | `src/app/window/preview_host.rs`, `files_tree.rs` (`present_worktree_file`), GitHub/History show paths |
| Worktree jail | `src/worktree/workdir.rs` paste/load only as needed |
| Undo leaf | `src/git/reset.rs` only if a pure helper is missing (prefer chrome) |
| Undo chrome | `src/app/window/files_changes.rs` |
| Task-complete | `src/tools/process.rs`, `src/app/window/{mod.rs,picker.rs,library_picker.rs}` |
| CSS | `data/theme-selector.css` |
| Packaging | `meson.build`, `packaging/debian/control` (poppler in **S3** only) |
| L4 | CLI-GUIDE, SECURITY, CHANGELOG, catalogs |

### Allow / deny (by phase)

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/WORKBOARD.md`, `docs/plan/files-preview-v1/`, `docs/plan/README.md`, `docs/README.md` | Product Rust; L4 behavior claims |
| **S1** | `src/preview/` (new protocol leaf + tests + README), `src/preview/mod.rs`, `src/app/window/files_changes.rs` (`undo_commit_visible` signature + unit tests only), `src/tools/process.rs` (dot-side helper + tests), matching `src/*/README.md` | GTK widgets; poppler crate; CSS; workboard; L4 |
| **S2** | `src/preview/markdown.rs`, `src/worktree/{md_preview.rs,editor.rs,editor_tests.rs}`, `src/preview/markdown_tests.rs`, `data/theme-selector.css` (fence rules only), worktree/preview READMEs | PDF crate; Files tree paste; workboard |
| **S3** | `src/preview/` paint helpers if still GTK-free-adjacent, `src/worktree/{editor.rs,workdir.rs}` load path, `src/app/window/{preview_host.rs,files_tree.rs}` and GitHub/History file-show call sites, `meson.build`, `packaging/debian/control`, catalogs, SECURITY/CHANGELOG/CLI-GUIDE **media** rows | Undo chrome; picker dots; workboard; WebKit |
| **S4** | `src/app/window/files_tree.rs`, `src/worktree/workdir.rs` paste helpers, `src/worktree/workdir_tests.rs`, `data/theme-selector.css` (drop outline only), window/worktree READMEs, CLI-GUIDE Files paste/deselect | Media decode; undo; picker; workboard |
| **S5** | `src/app/window/{mod.rs,picker.rs,library_picker.rs,picker_size.rs}`, `src/tools/process.rs` if tests live there, `data/theme-selector.css` (path-done-dot / library prefix), CLI-GUIDE Tools/Ctrl+O badge copy | Undo; preview decode; workboard |
| **S6** | `src/app/window/files_changes.rs` (wire unpublished), git tests if oracle, CLI-GUIDE GitHub undo, SECURITY writes row, CHANGELOG, window README | Force reset; workboard; media |

---

## 6. QA contracts

Fixtures a phase ships are contracts. Prefer GTK-free unit tests in S1. WINDOW oracles stay string/source probes where the project already does that.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `preview_kind` maps jpg/jpeg/png/bmp → Raster, svg → Svg, pdf → Pdf (case-insensitive) | S1 | unit |
| T2 | `preview_kind` does not claim Raster for `.md` / `.rs` / no extension | S1 | unit |
| T3 | Jail helper denies `http(s):`, `file:`, `data:`, `javascript:`, `.git`, `.git-mgr`, host-absolute, and `..` that leaves the worktree | S1 | unit |
| T4 | Oversize image (>20 MiB) or PDF (>30 MiB) → not a successful media load (Binary / error) | S1 | unit |
| T5 | SVG policy: local jailed bytes only; external href / network classified deny | S1 | unit |
| T6 | `undo_commit_visible` true only when `has_status && !stash && !conflict && tip_unpublished` | S1 | unit |
| T7 | `undo_commit_visible` false for published (Even/Behind/Diverged analogue: `tip_unpublished == false`) | S1 | unit |
| T8 | Path-done-dot side helper is End (right), not Center | S1 | unit |
| T9 | Markdown `![](jailed.png)` builds a Picture/image widget from jailed bytes; `![](https://…)` omits | S2 | unit + oracle |
| T10 | New `.md` via create then open fills Preview in Split without a second open (`md_painted` / fill path) | S2 | oracle |
| T11 | Fence CSS `line-height` is `1` (not `1.25`); SourceView pixels-inside-wrap / pixels-above/below do not add a blank line | S2 | CSS + oracle |
| T12 | Markdown preview still has no WebKit; HTML `<img>` still omitted | S2 | keep |
| T13 | Files `present_worktree_file` / GitHub / History file show use `preview_kind` (not NUL-only binary) | S3 | oracle |
| T14 | jpg/png/bmp in the worktree open the media page, not “is binary and is not shown as text” | S3 | unit + oracle |
| T15 | svg and pdf follow caps; traversal paths stay Binary/Deny | S3 | unit |
| T16 | meson/debian record poppler-glib; no WebKit crate | S3 | packaging + oracle |
| T17 | OS paste accepts `FileList` **and** `text/uri-list`; folders copy recursively through `paste_external` | S4 | unit + oracle |
| T18 | `paste_external` still refuses symlink dest escape and `.git` | S4 | unit (keep) |
| T19 | Primary click on empty Files list (not a row) calls `deselect_tree_editor`; row click does not | S4 | oracle |
| T20 | Drop highlight CSS class wraps the Files list host (full allocation, not half) | S4 | CSS + oracle |
| T21 | `path_done_dot` `halign` End; CSS/oracle | S5 | oracle |
| T22 | `library_worktree_row` does not prefix `session_complete_dot`; `library-session-done` glow remains | S5 | oracle |
| T23 | GitHub-tab Undo buttons hidden when tip is published; shown when Ahead/NoUpstream | S6 | oracle |
| T24 | `soft_undo_last_commit` still errors on Even/Behind/Diverged | S6 | unit (keep) |
| T25 | CLI-GUIDE / SECURITY / CHANGELOG describe jailed media, paste, badges, and hidden published Undo | S6 | L4 |

---

## 7. Master order of operations

```text
S0  Register annex + board. No product Rust.
        │
        ▼
S1  GTK-free preview_kind / jail / caps + undo_commit_visible(unpublished) + dot-side helper
        │
        ▼
S2  Markdown images from jailed bytes; new-file Split fill; fence line-height
        │
        ▼
S3  Files / GitHub / History image + PDF pages (poppler-glib)
        │
        ▼
S4  OS paste (uri-list + folders) + empty-list deselect + drop outline wrap
        │
        ▼
S5  Path done-dot on the right; remove Ctrl+O prefix complete-dot (keep icon glow)
        │
        ▼
S6  Hide published Undo last commit; remaining L4
        │
        ▼
Done  Archive annex
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Annex | Execution contract before code | Board Optional annex links here |
| **S1** | Protocol | QA-first; chrome must call helpers, not invent kinds | T1–T8; fmt; clippy; `cargo test --all-targets`; `cargo audit` |
| **S2** | Markdown Preview | Images + Split bug + fence share `md_preview` / CSS | T9–T12 + S1 gates |
| **S3** | File media | Needs S1 kinds; packaging dep | T13–T16 + S1 gates |
| **S4** | Files input | Independent of decode; after preview so drop CSS does not fight media | T17–T20 + S1 gates |
| **S5** | Badges | Independent chrome; after protocol T8 | T21–T22 + S1 gates |
| **S6** | Undo hide + L4 | Needs T6/T7; last so CLI-GUIDE/SECURITY cover the whole ship | T23–T25 + S1 gates |

Defer per-phase implementation detail until that phase is `active`. Parent fills the brief below before spawn.

### S1 *(done `44698da`)*

Protocol shipped: `src/preview/media.rs` (`preview_kind`, `jail_preview_src`, caps, `svg_external_denied`). `undo_commit_visible(..., tip_unpublished)` with production still passing `true`. `path_done_dot_align_end()`.

### S2 *(done `7f04306`)*

Jailed-byte markdown images (`Texture::from_bytes`); 16ms Preview rebuild on edit; fence `line-height: 1`.

### S3 *(done `ad5ef6d`)*

Shared `paint.rs` media page; PDF first-page FFI (`pdf.rs`); meson `poppler-glib`; debian `libpoppler-glib8t64`.

### S4 *(done `418d270`)*

uri-list paste/drop; empty-list deselect; `files-drop-target` full-allocation outline.

### S5 *(done `7084d55`)*

Path-done-dot `Align::End`; Ctrl+O prefix complete-dot removed; icon glow kept.

### S6 *(done `6855bac`)*

| Field | Value |
|-------|--------|
| **Current state** | `sync_undo_commit_visible` still passes `true` for `tip_unpublished`. Leaf `soft_undo_last_commit` already refuses Even/Behind/Diverged. GitHub-hosted even clones still show **Undo last commit**. |
| **Issue** | Accidental click on a published GitHub-managed tip opens a confirm then fails. |
| **Fix** | Wire `tip_unpublished` from local `classify_push_readiness`: `Ahead` / `NoUpstream` only. Hide when Even/Behind/Diverged, missing repo, or classify error. No sockets. No force-reset. T23–T25. |
| **Allow** | `src/app/window/files_changes.rs` (wire unpublished), git tests if oracle, `src/tools/pane_tests.rs` if WINDOW oracles, CLI-GUIDE GitHub Undo, SECURITY writes, CHANGELOG, window README |
| **Deny** | Force reset; rewrite published history; media; paste; picker; workboard; full-file rewrites |
| **Exit** | T23–T25; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`. Do not edit `docs/WORKBOARD.md`. |



---

## 8. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; relative links; annex directory index |
| **S1–S6** | `cargo fmt --check`; kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`); `cargo test --all-targets`; `cargo audit` |
| **S3** | meson `dependency('poppler-glib')` (or documented equivalent); debian Depends; SECURITY untrusted-content row |
| **S6** | L4 co-update; T24 keep |

Python Nautilus gates only if that surface is touched (it is not). Do not invent `meson test` as Domain A/B.

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 owners |
|-------|-----------|
| **S0** | — (board/annex only) |
| **S1** | `src/preview/README.md` (and other catalogs if a new leaf is public there) |
| **S2** | worktree README; CHANGELOG/CLI-GUIDE markdown image + fence if behavior is user-visible in this commit |
| **S3** | CLI-GUIDE Files/GitHub/History preview; SECURITY untrusted content + writes if paste not yet; CHANGELOG; debian control note; catalogs |
| **S4** | CLI-GUIDE Files paste/deselect/drop; SECURITY writes (external paste jail); CHANGELOG |
| **S5** | CLI-GUIDE Tools/Ctrl+O badge; CHANGELOG |
| **S6** | CLI-GUIDE GitHub Undo visibility; SECURITY writes; CHANGELOG; window README |

Release-worthy behavior and its L4/CHANGELOG belong in the **same change set** as that phase’s code ([contracts](../../../../kit/rules/contracts.md)).

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| SVG/librsvg network or script | T5/T15: bytes + no external href; never `Picture::for_filename` as the jail |
| PDF JS / huge documents | First page only; 30 MiB cap; poppler, not a browser |
| Decompression bomb | Pixel cap 8192; fail closed to Binary |
| OS paste of `/etc/passwd` into `.git` | `paste_external` jail (T18); unique_name inside dest folder only |
| Empty-click steals row selection | Hit-test: deselect only when the click is **not** on a row |
| Drop CSS fights Adwaita | Class on the Files list host; full allocation |
| Undo hide on Ahead clones | T23: Ahead/NoUpstream still show; T24 leaf refuse published |
| Continuity blast | Surgical edits; one allow list per phase |
| poppler crate vs gtk 0.11 | Prefer distro poppler-glib via meson; pin compatible bindings in S3 or a tiny cairo leaf |

Rollback: revert the phase commit. Protocol S1 can stay if later UI reverts.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.6 | Archive: S6 done `6855bac`; program complete (2026-09-20) |
| 1.0.5 | S5 done; S6 brief filled (hide published Undo) (2026-09-20) |
| 1.0.4 | S4 done; S5 brief filled (path-done-dot End; drop Ctrl+O prefix dot) (2026-09-20) |
| 1.0.3 | S3 done; S4 brief filled (paste/uri-list, deselect, drop wrap) (2026-09-20) |
| 1.0.2 | S2 done; S3 brief filled (Files/GitHub/History media + poppler) (2026-09-20) |
| 1.0.1 | S1 done; S2 brief filled (live Preview rebuild, jailed-byte images) (2026-09-20) |
| 1.0.0 | Register S0: media preview, Files paste/deselect, badge chrome, published Undo hide (2026-09-20) |
