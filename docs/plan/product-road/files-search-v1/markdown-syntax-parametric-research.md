---
title: "Markdown syntax parametric research"
description: "Light-theme size, weight, and color for each construct in GitHub's Writing on GitHub catalog, measured from the published markdown-body stylesheet."
version: "1.0.0"
status: current
audience:
  - developers
  - technical-writers
  - ai-agents
doc_type: other
related:
  - ../../../research/README.md
  - ../../README.md
  - ../../../../kit/MARKDOWN-STANDARD.md
  - ../../../../kit/rules/ai-docs-workspace.md
last_updated: "2026-10-20"
---

# Markdown syntax parametric research

Light-theme size, weight, and color for each construct in GitHub's Writing on GitHub catalog, measured from the published markdown-body stylesheet.

**Version:** 1.0.0  
**Location:** `docs/plan/product-road/files-search-v1/markdown-syntax-parametric-research.md`  
**Related:** [docs/research/](../../../research/README.md) · [docs/](../../README.md) · [MARKDOWN-STANDARD](../../../../kit/MARKDOWN-STANDARD.md) · [ai-docs-workspace](../../../../kit/rules/ai-docs-workspace.md)

---

## Summary

Working memory for a GitHub render pass. Rows freeze light-theme `.markdown-body` values measured on 2026-10-20. Dark mode keeps the sizes and swaps the colors. A product promise belongs on the L4 owner named in [ai-docs-workspace](../../../../kit/rules/ai-docs-workspace.md).

---

## Contents

1. [Sources](#sources)
2. [Baseline](#baseline)
3. [Prose and emphasis](#prose-and-emphasis)
4. [Blocks](#blocks)
5. [Lists and tables](#lists-and-tables)
6. [References and media](#references-and-media)
7. [Alerts](#alerts)
8. [Code, math, and diagrams](#code-math-and-diagrams)
9. [Out of scope](#out-of-scope)

---

## Sources

| Source | Role |
|--------|------|
| [Basic writing and formatting syntax](https://docs.github.com/en/get-started/writing-on-github/getting-started-with-writing-and-formatting-on-github/basic-writing-and-formatting-syntax) | User catalog of prose, lists, links, alerts, footnotes, emoji, and mentions |
| [Working with advanced formatting](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting) | Tables, fenced code, diagrams, math, autolinks, and collapsed sections |
| [About writing and formatting on GitHub](https://docs.github.com/en/get-started/writing-on-github/getting-started-with-writing-and-formatting-on-github/about-writing-and-formatting-on-github) | States the stack: GitHub Flavored Markdown plus site features |
| [GitHub Flavored Markdown Spec](https://github.github.com/gfm/) | Parser law: CommonMark plus tables, task lists, strikethrough, and autolinks |
| [github-markdown-light.css](https://github.com/sindresorhus/github-markdown-css/blob/main/github-markdown-light.css) | Dated snapshot of the light `.markdown-body` rules used for the numbers below |

The spec leaves alerts, footnotes, emoji, mentions, math, and diagrams to GitHub post-processing. Those rows come from the Writing on GitHub pages. Pixel, weight, and color values come from the stylesheet.

---

## Baseline

| Property | Parameter |
|----------|-----------|
| Font | -apple-system, BlinkMacSystemFont, "Segoe UI", "Noto Sans", Helvetica, Arial, sans-serif, "Apple Color Emoji", "Segoe UI Emoji" |
| Size | 16px |
| Weight | 400 |
| Line height | 1.5 |
| Color | #1f2328 |
| Background | #ffffff |
| Wrap | `word-wrap: break-word` |

---

## Prose and emphasis

| Construct | Syntax | Parameter |
|-----------|--------|-----------|
| Paragraph | Blank line | 16px, weight 400, line-height 1.5, color #1f2328, margin-bottom 10px |
| Bold | `**text**` or `__text__` | Weight 600 |
| Italic | `*text*` or `_text_` | `font-style: italic` from the user-agent rule for `em` |
| Bold and italic | `***text***` | Weight 600 and italic |
| Strikethrough | `~~text~~` or `~text~` | `text-decoration: line-through` from the user-agent rule for `del` |
| Underline | `<ins>` | Underline from the user-agent rule for `ins` |
| Subscript | `<sub>` | 75% size, shifted down 0.25em |
| Superscript | `<sup>` | 75% size, shifted up 0.5em |
| Line break in a comment | A newline | One visual line |
| Line break in a `.md` file | Two trailing spaces, a trailing `\`, or `<br>` | One visual line |
| Keyboard | `<kbd>` | 11px monospace, padding 0.25rem, background #f6f8fa, radius 6px |

---

## Blocks

| Construct | Syntax | Parameter |
|-----------|--------|-----------|
| Heading 1 | `#` | 2em (32px), weight 600, line-height 1.25, margin 1.5rem 0 1rem, padding-bottom 0.3em, bottom border 1px #d1d9e0b3 |
| Heading 2 | `##` | 1.5em (24px), weight 600, line-height 1.25, same margin and bottom border |
| Heading 3 | `###` | 1.25em (20px), weight 600, line-height 1.25 |
| Heading 4 | `####` | 1em (16px), weight 600, line-height 1.25 |
| Heading 5 | `#####` | 0.875em (14px), weight 600, line-height 1.25 |
| Heading 6 | `######` | 0.85em (13.6px), weight 600, line-height 1.25, color #59636e |
| Heading anchor | Hover the heading | 16px link icon, hidden until hover |
| Quote | `>` | Color #59636e, padding 0 1em, left border 0.25em solid #d1d9e0 |
| Thematic break | `---`, `***`, or `___` | Height 0.25em, color #d1d9e0, margin 1.5rem 0 |
| Collapsed section | `<details>` and `<summary>` | Summary is a pointer. The body stays closed until opened |
| Comment | `<!-- text -->` | Omitted from the render |
| Custom anchor | `<a name="id"></a>` | In-page target. Omitted from the generated outline |

Two or more headings produce an Outline menu. A heading slug is lowercase, spaces become `-`, and other punctuation is dropped. A repeated slug gains `-1`, then `-2`.

---

## Lists and tables

| Construct | Syntax | Parameter |
|-----------|--------|-----------|
| Bullet list | `-`, `*`, or `+` | Padding-left 2em, disc marker, 0.25em between items |
| Numbered list | `1.` | Decimal marker |
| Nested numbered list | Indent under the parent text | Second level lower-roman, third level lower-alpha |
| Task list | `- [ ]` and `- [x]` | Marker removed, checkbox, label weight 400 |
| Table | Pipe rows and a `---` separator | Cells padded 6px 13px, border 1px solid #d1d9e0, header weight 600 |
| Table stripe | Even data rows | Background #f6f8fa |
| Table figures | Numeric cells | `font-variant: tabular-nums` |
| Align left | `:---` | `text-align: left` |
| Align center | `:---:` | `text-align: center` |
| Align right | `---:` | `text-align: right` |

A task item whose text starts with `(` escapes that character as `\(` so the marker stays a checkbox.

```markdown
| Left | Center | Right |
|:-----|:------:|------:|
| a | b | c |
```

---

## References and media

| Construct | Syntax | Parameter |
|-----------|--------|-----------|
| Link | `[text](url)` | Color #0969da. Underline appears on hover |
| Bare URL | `https://…` | Same link color. Shortened when the target is an issue, pull request, or commit |
| Issue or pull request | `#26`, `GH-26`, or `owner/repo#26` | Short link. A list item that is only that reference unfurls title and state |
| Commit | Full or 7+ character SHA, `user@sha`, `owner/repo@sha` | Short link to the commit |
| Same-repo label URL | Label page URL | Rendered label. A `.` in the name skips that render |
| Relative link | `./`, `../`, or `/` from the repo root | Rewritten to the current branch. Link text stays on one line |
| Image | `![alt](url)` | Max-width 100%, no border. `<picture>` is allowed |
| Footnote marker | `[^1]` | Superscript, with `[` before and `]` after |
| Footnote list | `[^1]: note` | 12px, color #59636e, top border 1px solid #d1d9e0. Drawn at the bottom. Wikis skip footnotes |
| Emoji | `:name:` | 1em, weight 400, emoji font, normal style |
| Mention | `@user` or `@org/team` | Bold clickable text. Link color in this stylesheet is #0969da. Bold is weight 600 |
| Color chip | `` `#RRGGBB` ``, `` `rgb(R,G,B)` ``, or `` `hsl(H,S,L)` `` | Swatch beside the code. Issues, pull requests, and discussions only. No spaces inside the backticks |

```markdown
Here is a note[^1].

[^1]: The note renders at the bottom.
```

---

## Alerts

An alert is a blockquote whose first line is `> [!TYPE]`. The box uses padding 0.5rem 1rem, a title at weight 500, and a left border of 0.25em. Body text keeps the inherited color.

| Type | Syntax | Title color | Left border |
|------|--------|-------------|-------------|
| NOTE | `> [!NOTE]` | #0969da | #0969da |
| Tip | `> [!TIP]` | #1a7f37 | #1a7f37 |
| Important | `> [!IMPORTANT]` | #8250df | #8250df |
| Warning | `> [!WARNING]` | #9a6700 | #9a6700 |
| Caution | `> [!CAUTION]` | #d1242f | #cf222e |

```markdown
> [!NOTE]
> Useful information that users should know, even when skimming content.
```

Alerts stay unnested. GitHub's writing guide asks authors to keep them rare.

---

## Code, math, and diagrams

| Construct | Syntax | Parameter |
|-----------|--------|-----------|
| Inline code | Single backticks | Monospace, 85% size, padding 0.2em 0.4em, background #818b981f, radius 6px |
| Code block | Triple backticks | Monospace, 85% size, line-height 1.45, padding 1rem, background #f6f8fa, radius 6px, horizontal scroll |
| Language tag | ` ```lang ` | Same block, plus token colors. Keywords #cf222e, strings #0a3069, comments #59636e |
| Nested fence | Four backticks around a three-backtick sample | The inner fence stays visible |
| Inline math | `$...$` or `` $`...`$ `` | MathJax on the same line |
| Block math | `$$...$$` or a `math` fence | MathJax as its own block |
| Mermaid | Fence tagged `mermaid` | Diagram in place of the fence |
| GeoJSON | Fence tagged `geojson` | Interactive map |
| TopoJSON | Fence tagged `topojson` | Interactive map |
| STL | Fence tagged `stl` | Interactive 3D model |

Language names come from [Linguist](https://github.com/github-linguist/linguist/blob/main/lib/linguist/languages.yml). A `mermaid` fence can report the running Mermaid version with an `info` diagram. Math uses MathJax and LaTeX. A literal `$` inside math is escaped as `\$`. A literal `$` on the same line outside math is wrapped in `<span>`.

---

## Out of scope

| Topic | Where it lives |
|-------|----------------|
| Dark-theme color swap | Same stylesheet family, dark file. Sizes in this note stay |
| Tracked issue tasklists, file attachments, line permalinks, and closing keywords such as `Fixes #1` | [Working with advanced formatting](https://docs.github.com/en/get-started/writing-on-github/working-with-advanced-formatting). Those pages are product behavior around Markdown |
| Git Manager editor rendering | Product code under `src/`. This note does not claim the app matches these parameters |
| Writing form for this repository | [MARKDOWN-STANDARD](../../../../kit/MARKDOWN-STANDARD.md) |
