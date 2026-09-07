---
title: "md-v1 — order of operations"
description: Owns evaluation, QA contracts, and the order of operations for a native GTK markdown viewer on the Repository file pane (pulldown-cmark events to widgets, Preview/Source toggle, no WebKit).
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

# md-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — file text is untrusted data; WebKit is forbidden.  
**Predecessor:** [repo-v6](../repo-v6/OOO.md) (tree filter).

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
| G1 | Parse CommonMark in Rust (`pulldown-cmark` 0.10.x, Debian 13) into a GTK-free IR. Raw HTML is dropped. |
| G2 | Opening a markdown worktree file on the Repository tab defaults to a **Preview** page. **Source** is the existing GtkSourceView editor (Save, Find/Replace, dirty leave). |
| G3 | Preview rebuilds from the **buffer**, not a second disk read. Preview never writes. |
| G4 | Fenced code uses GtkSourceView language guess. Images are jailed local files only. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| WebKit / HTML webview / mermaid / KaTeX | [SECURITY.md](../../../../SECURITY.md) forbids WebKit; wrapper left those in markdown-editor |
| Commits / History Before\|After as markdown | Those panes are diffs of untrusted blobs |
| Preview Find, GFM tables, task lists, footnotes, math | Defer |
| Desktop handler as the viewer | After-bar **Open** already launches the default app |
| `MimeType=inode/directory` | Denied |
| Ctrl+F rebind | Editor Find |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
No WebKit, Electron, Tauri, or HTML webview.
Preview never writes disk (no write_file, no Save).
`.git` stays jailed; markdown under `.git` is never loaded.
Ctrl+F stays editor Find (Source buffer).
```

---

## 2. Current state evaluation

Live GTK after repo-v6. Repository tab opens a jailed `WorktreeFile` in `EditorPane` (`none` / `file` / `binary`). `.md` is editable source with GtkSourceView language guess. There is no rendered document.

This app was extracted from a markdown editor. `docs/gnome-app-wrapper/` kept `md-core`, WebKit preview, mermaid, and KaTeX **out**. Workspace `Cargo.toml` says do not add WebKit. `SECURITY.md` **Untrusted content** and **Unacceptable patterns** require GtkSourceView (or labels) and forbid WebKit for file text.

### Issue map

| User issue | As-built | Root cause | Phase |
|------------|----------|------------|-------|
| README is source, not a document | `show_file` always SourceView | No parser, no preview page | **S1** then **S2** |
| No Preview / Source switch | Header is path + Save | No toggle | **S2** |
| Code fences / images not rendered | N/A | Preview is source-only | **S3** |
| HTML/JS preview risk | Not present | Must not import the old WebKit path | **S1–S3** |

### Architecture facts

| Fact | Detail |
|------|--------|
| Load | `workdir::load_file` → `present_worktree_file` → `EditorPane::show_file` |
| Cap | `EDITOR_TEXT_MAX` 2 MiB; NUL → binary; invalid UTF-8 → not editable |
| Editor stack | `none` / `file` / `binary` inside `editor.stack`; Tools overlay already insets that box |
| Find | `sourceview5::SearchContext` on the file buffer; chrome `<Ctrl>f` |
| Save | Explicit jailed overwrite; Find/Replace stays in the buffer |
| CSS | `data/theme-selector.css` (`repo-editor`, `repo-find`, `repo-tree`) |

### Packaging facts

| Fact | Implication |
|------|-------------|
| Debian 13 `librust-pulldown-cmark-dev` is **0.10.3** | Pin `pulldown-cmark` **0.10** (not 0.13 from sid) |
| No WebKit crate | Do not add `webkit6` / `soup` for preview |
| New crate is still Rust surface | `cargo audit` on S1; no new Domain B language |

---

## 3. QA contracts

Each ID is a named test in the same phase change set. No coverage percent is declared in inventory; do not invent one. Fixtures are in-test strings (no extra fixture tree).

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `is_markdown_path`: `.md` / `.markdown` / `.mdown` true; `.rs` / `.txt` / `.mdx` false | S1 | unit |
| T2 | Parse ATX heading (levels 1–6) plus a paragraph of text | S1 | unit |
| T3 | Emphasis, strong, and inline code survive in the IR | S1 | unit |
| T4 | Fenced code keeps info-string language and body | S1 | unit |
| T5 | Unordered list items and block quotes are blocks | S1 | unit |
| T6 | HTML blocks and inline HTML do **not** appear in the IR | S1 | unit |
| T7 | `javascript:`, `data:`, and empty href/src are rejected; relative `./a.png` is kept | S1 | unit |
| T8 | `markdown.rs` + `Cargo.toml` name `pulldown-cmark`; neither names `webkit` | S1 | unit (`include_str`) |
| T9 | `EditorPane` stack has a named child `markdown` | S2 | unit (`include_str`) |
| T10 | Markdown path defaults to the `markdown` page; `.rs` stays `file` | S2 | unit (`include_str`) |
| T11 | Header offers Preview and Source; hidden when the path is not markdown | S2 | unit (`include_str`) |
| T12 | Source page keeps editable SourceView + Save | S2 | unit (`include_str`) |
| T13 | Preview rebuilds from the editor buffer (not a second `load_file`) | S2 | unit (`include_str`) |
| T14 | Preview / toggle path does not call `write_file` | S2 | unit (`include_str`) |
| T15 | Chrome still binds Find to `<Ctrl>f`; preview does not add a Find accel | S2 | unit (`include_str`) |
| T16 | `SECURITY.md` Untrusted content: markdown preview is GTK widgets, not WebKit | S2 | unit (`include_str`) |
| T17 | Fenced preview code uses `LanguageManager::guess_language` from the info string | S3 | unit (`include_str`) |
| T18 | Relative image resolves with `jail_abs` from the open file’s directory | S3 | unit |
| T19 | Image src `..`, absolute, `.git`, `http://`, `https://` is omitted (no `Picture`) | S3 | unit |
| T20 | `.repo-md` rules exist in `theme-selector.css` and do not hardcode RGB | S3 | unit (`include_str`) |

---

## 4. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `EditorPane` pages are a `gtk::Stack` | S2: add `markdown`; do not add a `content_host` sibling |
| Header is path + Save | S2: Preview / Source before Save; hide for non-markdown |
| Tools overlay insets `editor.stack` | Preview lives inside that box so the spring still applies |
| File text is untrusted | S1: drop HTML events; S3: no remote `Picture` |
| `load_file` already jails `.git` | Preview does not grow a second reader |
| Find is a SearchContext on `buf` | S2: Ctrl+F stays on Source; opening Find may switch to Source |
| Debian pulldown-cmark 0.10 | S1: `pulldown-cmark = "0.10"` |

**Surfaces this program may touch**

| Surface | Paths |
|---------|-------|
| Parser IR | `crates/app/src/markdown.rs` (new); `crates/app/Cargo.toml`; workspace `Cargo.toml` / `Cargo.lock` |
| Editor chrome | `crates/app/src/editor.rs` |
| Open path | `crates/app/src/window.rs` (`present_worktree_file` only as needed) |
| Theme | `data/theme-selector.css` |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `data/git-mgr.1` · SECURITY.md |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | `docs/plan/md-v1/`; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map | Product Rust; SECURITY/CHANGELOG behavior |
| **S1** | `markdown.rs` IR; `pulldown-cmark` 0.10; T1–T8 | GTK widgets; `editor.rs` pages; WebKit; CHANGELOG user copy |
| **S2** | Editor `markdown` page; Preview/Source; T9–T16; S2 L4 | Fenced SourceView children; images; Commits/History paint |
| **S3** | Fenced SourceView; jailed images; `.repo-md` CSS; T17–T20; S3 L4 | Remote images; GFM tables; preview Find |

---

## 5. Master order of operations

```text
repo-v6  tree filter polish   [archived]
        │
        ▼
S0 Register annex + evaluation + QA T1–T20
   → board Optional annex; no product Rust
        │
        ▼
S1 Parser IR (pulldown-cmark 0.10, drop HTML)
   → T1–T8; G1
        │
        ▼
S2 Preview page + Preview/Source toggle
   → T9–T16; G2–G3
        │
        ▼
S3 Fenced code + jailed local images
   → T17–T20; G4
```

S1 is GTK-free so S2 can paint the same IR. S3 adds widgets that need a worktree jail.

### S0

S0 is **`done`** this change set. Tracker: this OOO.

| Field | Value |
|-------|--------|
| **Current state** | `.md` opens as editable SourceView; WebKit forbidden |
| **Issue** | No native rendered preview |
| **Fix** | Register evaluation + T1–T20. No product Rust |
| **Allow** | Annex; workboard; indexes; PLAN-CONCEPT live-execution; `kit/RULES.md` map |
| **Deny** | Product Rust; SECURITY/CHANGELOG behavior |
| **Exit** | Optional annex points here; T1–T20 listed; author checklist |

### S1

S1 is **`done`**. Tracker: [s1.md](./s1.md).

| Field | Value |
|-------|--------|
| **Current state** | No markdown module; no `pulldown-cmark` |
| **Issue** | G1 |
| **Fix** | GTK-free IR: path detect, parse events, drop HTML, sanitize href/src |
| **Allow** | `crates/app/src/markdown.rs`; Cargo.toml / lock 0.10; T1–T8 |
| **Deny** | `editor.rs` / `window.rs` widgets; WebKit; user-facing CHANGELOG |
| **Exit** | T1–T8; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

S2 is **`done`**. Tracker: [s2.md](./s2.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S1) IR exists; `.md` still opens as SourceView only |
| **Issue** | G2–G3 |
| **Fix** | `markdown` stack page; Preview/Source; preview from the buffer |
| **Allow** | `editor.rs` pages; `present_worktree_file` as needed; T9–T16; S2 L4 |
| **Deny** | Fenced SourceView children; images; Commits/History paint |
| **Exit** | T9–T16; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

### S3

S3 is **`done`**. Tracker: [s3.md](./s3.md).

| Field | Value |
|-------|--------|
| **Current state** | (after S2) Preview is labels; fences are monospace; images are alt text |
| **Issue** | G4 |
| **Fix** | Fenced SourceView language guess; jailed local images; `.repo-md` CSS |
| **Allow** | Fenced SourceView; `jail_abs` images; CSS; T17–T20; S3 L4 |
| **Deny** | Remote images; GFM tables; preview Find |
| **Exit** | T17–T20; fmt; kit clippy; `cargo test --all-targets`; `cargo audit`; certification pre/post |

---

## 6. Verification

| Phase | Declared gates / checks |
|-------|-------------------------|
| S0 | Author checklist; relative links; no product Rust |
| S1 | `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |
| S2–S3 | Same as S1 plus certification pre/post |

Do not declare `meson test` as Domain A/B. Do not add a coverage-percent gate.

---

## 7. Docs and CHANGELOG on ship

| Phase | L4 owners to update |
|-------|---------------------|
| S1 | — (crate pin only; no user-facing copy) |
| S2 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY.md (GTK preview, not WebKit) |
| S3 | CHANGELOG · `git-mgr(1)` (fences + local images) |

---

## 8. Risks and rollback

| Risk | Mitigation |
|------|------------|
| pulldown-cmark 0.13 API on sid | Pin **0.10** to Debian 13; do not float to 0.13 |
| HTML in README (`<script>`, raw tags) | T6: drop Html events; never feed a webview |
| Remote `![](https://…)` tracking | T19: omit; no `gdk_pixbuf` from HTTP |
| Preview of unsaved buffer surprises | Intended (G3); Save still the write |
| Large README widget cost | Same 2 MiB cap as `load_file`; no extra walk |
| Ctrl+F on Preview does nothing | T15: Find stays Source; opening Find may switch to Source |

Rollback: revert the phase commit.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.4 | Archived after S0–S3 (2026-09-07) |
| 1.0.3 | S3 shipped (fences + jailed images); archive next (2026-09-07) |
| 1.0.2 | S2 shipped (Preview/Source); S3 next (2026-09-07) |
| 1.0.1 | S1 shipped (parser IR); S2 next (2026-09-07) |
| 1.0.0 | S0: evaluation + T1–T20 (2026-09-07) |
