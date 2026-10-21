---
title: "markdown-enhancement/assets"
description: "Assigns every symbolic SVG in this folder to a markdown command, a preview label, a spare, a follow-on, or no role."
version: "1.0.3"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../PLAN.md
  - ../README.md
  - ../docs/plan/README.md
  - ../../README.md
last_updated: "2026-10-20"
---

# markdown-enhancement/assets

Every symbolic icon in this folder has one row below. The mission is [PLAN.md](../PLAN.md). The phase briefs are [docs/plan/](../docs/plan/README.md).

**Related:** [PLAN.md](../PLAN.md) · [folder index](../README.md) · [phase briefs](../docs/plan/README.md) · [docs/research/](../../README.md)

Nothing in the app loads this folder. The GTK name `insert-link-symbolic` is already the Restore Link row in the repository library. That row is not the markdown link command.

## Files

| | File | Role | Function |
|---|------|------|----------|
| ![](format-text-italic-symbolic.svg) | [format-text-italic-symbolic.svg](format-text-italic-symbolic.svg) | Command | **Ctrl+I** toggles `*text*` and peels italic off `***text***` |
| ![](format-text-bold-symbolic.svg) | [format-text-bold-symbolic.svg](format-text-bold-symbolic.svg) | Command | **Ctrl+B** toggles `**text**` and peels bold off `***text***` |
| ![](view-list-bullet-symbolic.svg) | [view-list-bullet-symbolic.svg](view-list-bullet-symbolic.svg) | Command | Insert one `- ` item. Enter continues it |
| ![](view-list-ordered-symbolic.svg) | [view-list-ordered-symbolic.svg](view-list-ordered-symbolic.svg) | Command | Insert one `1. ` item. Enter continues it |
| ![](view-list-symbolic.svg) | [view-list-symbolic.svg](view-list-symbolic.svg) | Command | Insert one `- [ ]` item. Three empty squares |
| ![](view-grid-symbolic.svg) | [view-grid-symbolic.svg](view-grid-symbolic.svg) | Command | Insert a two-column table: header, separator, one body row |
| ![](insert-link-symbolic.svg) | [insert-link-symbolic.svg](insert-link-symbolic.svg) | Command | Insert an in-file, repository-relative, or web link. A click still asks first |
| ![](document-print-symbolic.svg) | [document-print-symbolic.svg](document-print-symbolic.svg) | Command | **Ctrl+P** prints the intermediate form through the operating-system dialog |
| ![](sidebar-show-symbolic.svg) | [sidebar-show-symbolic.svg](sidebar-show-symbolic.svg) | Command | Open the Markdown Map. **Ctrl+M** |
| ![](format-indent-more-symbolic.svg) | [format-indent-more-symbolic.svg](format-indent-more-symbolic.svg) | Command | Two-space nest. Tab inserts those spaces in app-owned text |
| ![](format-indent-less-symbolic.svg) | [format-indent-less-symbolic.svg](format-indent-less-symbolic.svg) | Command | Drop one list level when Enter hits an empty marker |
| ![](format-text-strikethrough-symbolic.svg) | [format-text-strikethrough-symbolic.svg](format-text-strikethrough-symbolic.svg) | Preview | `~~text~~` already paints. There is no strikethrough command |
| ![](info-outline-symbolic.svg) | [info-outline-symbolic.svg](info-outline-symbolic.svg) | Preview | Circle with i for a `[!NOTE]` block |
| ![](dialog-information-symbolic.svg) | [dialog-information-symbolic.svg](dialog-information-symbolic.svg) | Preview | Lightbulb for a `[!TIP]` block. The filename says information |
| ![](dialog-warning-symbolic.svg) | [dialog-warning-symbolic.svg](dialog-warning-symbolic.svg) | Preview | Triangle for a `[!WARNING]` block |
| ![](lang-function-symbolic.svg) | [lang-function-symbolic.svg](lang-function-symbolic.svg) | Preview | Braces for inline code or a fence |
| ![](checkbox-symbolic.svg) | [checkbox-symbolic.svg](checkbox-symbolic.svg) | Spare | One empty box behind the task button `view-list-symbolic.svg` |
| ![](utilities-terminal-symbolic.svg) | [utilities-terminal-symbolic.svg](utilities-terminal-symbolic.svg) | Spare | Prompt behind the code picture `lang-function-symbolic.svg` |
| ![](emoji-people-symbolic.svg) | [emoji-people-symbolic.svg](emoji-people-symbolic.svg) | None | Smiling face, with no emoji command |
| ![](format-text-underline-symbolic.svg) | [format-text-underline-symbolic.svg](format-text-underline-symbolic.svg) | None | Underline mark. This program writes asterisks |
| ![](insert-image-symbolic.svg) | [insert-image-symbolic.svg](insert-image-symbolic.svg) | Follow-on | Picture frame for a photo insert on the format bar. SVG only when the preview jail accepts it |
| ![](insert-object-symbolic.svg) | [insert-object-symbolic.svg](insert-object-symbolic.svg) | None | Cube and arrow, with no object command |
| ![](insert-text-symbolic.svg) | [insert-text-symbolic.svg](insert-text-symbolic.svg) | None | Letter and arrow. An empty caret already inserts `*italic*` or `**bold**` |
| ![](tools-check-spelling-symbolic.svg) | [tools-check-spelling-symbolic.svg](tools-check-spelling-symbolic.svg) | None | Spelling marks, with no spell-check command |

## Reading the role column

| Role | Meaning |
|------|---------|
| Command | Labels a behavior the program already has |
| Preview | Labels syntax the preview paints, with no editor command for it |
| Spare | Second picture for a row that already has a command or a preview |
| Follow-on | Named on the open follow-on list. Not in the app yet |
| None | No use in this program |

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../../../kit/rules/files.md).
