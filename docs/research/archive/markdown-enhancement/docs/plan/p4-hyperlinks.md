---
title: "p4 — Hyperlinks"
description: "Insert in-file, repository-relative, and web Markdown links, with a caution hover and a click dialog that shows the full target."
version: "0.1.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../../PLAN.md
  - ../../WORKBOARD.md
  - ./README.md
  - ../../../../../SECURITY.md
last_updated: "2026-10-20"
---

# p4 — Hyperlinks

Insert in-file, repository-relative, and web Markdown links, with a caution hover and a click dialog that shows the full target.

**Goal.** A person can paste a complete Markdown link from the heading map, the Files tab, or an address, and a later click cannot leave the file or run a program without an explicit choice.

## Scope

- In-file: Markdown Map (**Ctrl+M**) lists headings. Choosing one inserts `[label](#slug)`. A selection is the label. With no selection the heading text is the label. Slugs stay on `heading_slug` / `unique_heading_slug`.
- Repository file: the root is the open repository. The stored path is relative to the file being edited (`../../README.md`). A drop from the Files tab fills the file name and that relative path.
- A folder target inserts a link that opens the Files tab and expands that folder.
- A drop from outside the repository tells the user the link may break if the repository is moved or shared. The choices are a full filesystem path, or a copy into `docs/import/` at the repository root and a relative link to the copy. The folder is created on the first copy. An existing name gains `-2`, then `-3`.
- A website insert is `[label](https://…)`. The insert does not fetch.
- Until hover, every link uses the normal link look. On hover, `http://`, `https://`, and an executable take the caution color and a tooltip.
- A click opens a dialog with the full target. Copy is always available. Open for `http://` and `https://` is explicit. An executable can be copied or opened in the editor. The dialog does not run it.
- `mailto:` uses the same dialog and may Open after confirm. `javascript:`, `data:`, `file:`, and a network share offer Copy and do not offer Open.
- A path that climbs out of the repository through `../` is refused at insert time. The outside-drop dialog is the only way to store a path that is not in the repository.
- Update the `SECURITY.md` link row in the same change set as the click dialog. The 0.1.149 rule is the base: in-repository files open in the app, and the new dialog covers the web and executable cases.

## Out of scope

- `[label](../Guide.md#install)`. Deferred on the workboard as `cross-file-anchor`.
- Rewriting absolute links that are already in the file.
- Allowing Open for `javascript:`, `data:`, `file:`, or a network share. That is `scheme-review`.
- A Run button.

## Acceptance

- From `docs/research/note.md`, a Files drop of the repository `README.md` inserts a relative link whose target resolves to that file, with no `C:\`, `~/`, or `/home/...` in the Markdown.
- The same drop of a folder expands it in the Files tab when the link is activated.
- An outside file copied into `docs/import/` is linked relatively. Choosing "link anyway" stores the full filesystem path and the warning was shown first.
- Hover on an `https://` link changes color and shows a tooltip. The click shows the full URL. Nothing is fetched before Open.
- A click on a mode `+x` file, or on `javascript:`, does not execute it.
- Insert uses one undo step and does not reparse on the keystroke.

## Notes

Preview activation and editor activation share one dialog helper so the two surfaces cannot drift. The helper reads the target string. It does not render HTML.
