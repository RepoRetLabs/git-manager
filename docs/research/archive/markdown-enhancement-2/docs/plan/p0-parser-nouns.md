---
title: "p0 — Parser nouns"
description: "Move path resolution and YAML frontmatter out of syntax.rs into their own noun files."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ../../../markdown-enhancement/LOG.md
last_updated: "2026-10-21"
---

# p0 — Parser nouns

`src/markdown/syntax.rs` is 1,364 lines and holds more than the intermediate form. This phase adds two noun files. It does not add a file per function.

## From the log

| Job | Examples in `syntax.rs` | Sibling that already exists |
|-----|-------------------------|-----------------------------|
| Intermediate form | `MdBlock`, `parse_markdown`, tables, lists, inlines, alerts, footnotes, two-space nest | This file. It stays |
| Link and image targets | `classify_md_link`, `resolve_md_file`, `resolve_md_image`, `sanitize_md_ref` | `links.rs` writes the text and does not resolve a path |
| Heading names | `heading_slug`, `unique_heading_slug`, `outline_heading_lines` | Stay with the form |
| YAML frontmatter | `split_yaml_front_matter` | Called from `tasks.rs`. The preview only hides the block |
| Same-shape compare | `md_blocks_same_shape` | Stays. It walks `MdBlock` |
| Copy span | `take_markdown_copy_span` | Stays. It is written while the form is built |

| New file | Owns |
|----------|------|
| `src/markdown/paths.rs` | `is_markdown_path`, `sanitize_md_ref`, `classify_md_link`, `resolve_md_file`, `resolve_md_image`, `remote_md_image`, and the private helpers only they use |
| `src/markdown/front_matter.rs` | `split_yaml_front_matter` and its three private helpers |

`parse_markdown` calls `front_matter::split_yaml_front_matter` and then parses the rest. `links.rs` calls `paths` for a class. Callers change in this change. `syntax.rs` does not keep a second copy. Tests move to `paths_tests.rs` and `front_matter_tests.rs`.

`src/markdown/mod.rs` and `src/markdown/README.md` gain the two rows in the same change. The path stays `src/markdown/<noun>.rs`. No directory under `paths` or `front_matter`.

## Waits on

Nothing. Later picture and YAML phases edit these nouns instead of growing `syntax.rs`.

## Do not

- Split because the file is over 800 lines alone. It is under the 1,500 hard budget.
- Move heading slugs. The preview and `links.rs` share them with the outline.
