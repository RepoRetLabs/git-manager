---
title: "Still-image size and created time"
description: "Working text for width, height, and created time on the Files Properties sheet."
version: "1.5.0"
status: draft
doc_type: other
related:
  - path: ../../../../WORKBOARD.md
  - path: ./README.md
  - path: ../../../../ARCHITECTURE.md
  - path: ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-12-25"
---

# Still-image size and created time

Working text for width, height, created time, text counts, a GNOME comment, and image measure.

## Do

Keep the fields the sheet already shows. Add width and height for a still image the linked `image` crate can read (jpeg, png, bmp) and for an SVG `resvg` can read. Add created time when the filesystem reports a birth time. When birth time is absent, omit that row.

Lines, Characters, and Longest line stay on a text file and on a folder. Omit those three rows for a non-text file: a still image, a PDF, audio, video, an archive, or any other file whose bytes are not text. A selection shows them when any selected path still wants them.

A single jpeg, png, bmp, or svg gains a Comment row. The text is the GNOME Files comment, stored as `metadata::comment` on that jailed file. It is per-user metadata, not a worktree write. An empty comment clears it. The rest of the sheet stays read-only.

Right-clicking the open image (not a PDF) offers Fit and Actual size, then Measure, then Open, then Properties. Each of those is its own section, with the same section breaks the Files menu uses. Versions is not on this menu. Photos, PDF, video, and other non-text files do not get a Versions item here. Fit and Actual size use the controls already on the image chrome. Measure is a plain item, not a check, so the menu does not reserve a check column on the left.

Measure is a drag on that image. It is not a crop and it does not write the file. The drag replaces panning until Measure is turned off. The rectangle stays on the image pixels when the view zooms. Eight handles resize it: the corners and the middle of each edge. A drag inside the rectangle moves it, and the rectangle stays inside the image. A drag outside starts a new rectangle. A click outside, with no drag, clears it. The rectangle snaps to whole image pixels. The interior stays clear, so the pixels inside the border are the counted pixels. The blue tint covers only the image outside that rectangle. The preview around the image stays clear. The border and the handles stay on the image, and the border is drawn just outside the counted pixels. The width number stays inside, centered under the top edge. The height number stays inside, centered beside the left edge. They do not switch sides while the rectangle moves. When the box is smaller than the text, the text is clipped to the selection. Each side that does not touch the image shows that gap in image pixels. The number sits in that gap, centered on that side of the rectangle, and it stays on the image. A side with no gap shows nothing. Escape clears the rectangle. The next Escape deselects the open image. Zoom, Fit, and Actual size stay available.

While a still image is open, the path-bar Versions button is a Measure button with the ruler icon `ruler-right-symbolic`. The letter M toggles Measure. Text, PDF, and other files keep the Versions button. Versions stays on the Files menu for a file.

Do not add a decoder crate. Audio and video keep the current type, size, and timestamps, and they do not gain a comment or Measure. The metadata read stays in `src/worktree/workdir.rs`. The sheet in `src/host/linux/common/ui/files_tree.rs` shows the rows. The image menu and the measure drag stay in `src/preview/media_view.rs`.

## Done when

- A jpeg, png, bmp, or svg Properties sheet shows pixel width and height.
- A file with a birth time shows created time.
- A file without a birth time omits that row.
- A folder and a text file keep Lines, Characters, and Longest line, plus created time when birth time exists.
- A non-text file omits Lines, Characters, and Longest line.
- A still image shows a Comment row backed by `metadata::comment`.
- Right-clicking an image offers Fit, Actual size, Measure, Open, and Properties, in separate sections, with no Versions item and no check column.
- A measure drag reports the pixel width and height of that span on the image.
- A gap on the top, right, bottom, or left shows that side's pixel count in the gap. A side that touches the image shows none.
- Handles resize the span. A drag inside moves it. Width and height stay inside the rectangle, and text that does not fit is clipped to it.
- The tint, the border, and the handles stay on the image. The preview around the image stays clear. The border does not cover the counted pixels.
- While a still image is open, the path-bar Versions button is a Measure button with an icon, and M toggles Measure. Other files keep Versions.
- Escape clears the rectangle, and the next Escape deselects the open image.
- The checks named on the workboard pass for this edit.
