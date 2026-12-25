---
title: "src/preview/"
description: Catalog of Before/After GtkSourceView, preview jail and SVG checks, the preview registry, raster and SVG pixels drawn off the window, read-only Markdown and text, a binary fallback, GTK-free media kind and caps, raster decode, Fit/Fill/zoom-menu layout, markdown IR, and collapsed-row gutters. Raster uses the image crate; SVG uses resvg; PDF uses hayro. Texture upload and the URI opener are the Linux host. Not WebKit.
version: "1.0.60"
status: current
audience:
  - developers
  - maintainers
doc_type: other
related:
  - ../../kit/rules/files.md
  - ../../docs/project_build/continuity.md
  - ../../SECURITY.md
last_updated: "2026-12-25"
---

# src/preview/

History Before/After, markdown IR, and jailed image/PDF paint. GtkSourceView / GTK widgets / crate
rasters — **not WebKit**. Continuity: [continuity.md](../../docs/project_build/continuity.md).
Raster jpg/jpeg/png/bmp reads pixels off the window with `image` 0.25, then the window builds a
`gdk::MemoryTexture` (`R8g8b8a8`). A file past the byte or pixel cap shows a too-large page and
opens outside the app through the Linux host launcher. SVG pictures rasterize off the window with `resvg` /
`usvg` / `tiny-skia` into the same `R8g8b8a8` texture (`svg_external_denied` first, plus scripts and
event handlers; no `resources_dir`; external references are not fetched). The long edge stays within
4096 pixels. PDF pages rasterize one at a time with `hayro` 0.7 into the same `R8g8b8a8` texture
(`rust-version` 1.92). The media page Fit/Fill/Zoom, zoom menu (Automatic on a PDF, Fit Width, Fit
Page, and preset sizes), fixed zoom steps, pinch-zoom, and stacked PDF scroll live in
`media_view.rs` (layout math in `view.rs`). A PDF opens in Automatic. A header gear sets that size:
fit the width, fit the page, or a cap at 100%, 125%, 150%, or 200%. The default is 100%. 100% is
actual size. Single images paint on `canvas.rs` from the live allocation (contain is centered; pinch
zooms that dest). Zoomed images click-drag pan and kinetic-coast (`kinetic_step`). Touchpad
two-finger pan samples pan velocity (GTK `::decelerate` is px/s). Multi-page PDFs stay a stacked
ScrolledWindow. A PDF link is parsed on the pdf-sharp job and opens a review of the full address.
Nothing happens until you choose Open. A web link needs a host, no text before @, and no hidden or
control characters in the address that would open. The warning still names the real host. A mail
link opens only for to, cc, bcc, subject, and body. An internal page link jumps. A link with no page
is copy-only, as are file, script, and unknown links. A link parse that returns nothing can be tried
a few more times, then it is left alone. A Markdown link outside the repository uses that same
review and does not open until Open. A script or file link is copy-only. A link to another file in
the repository still opens in the app. Annotations stay drawn.

**Related:** [files.md](../../kit/rules/files.md) · [SECURITY.md](../../SECURITY.md)

## Files

| File | Function |
|------|----------|
| `mod.rs` | Segment mods |
| `preview_view.rs` | Before/After view with hunk-separator paint and the hunk **+** / **-** column |
| `line_gutter.rs` | Line numbers for source views, plus conflict hunk and merge-order marks. |
| `markdown.rs` | Re-export of the GTK-free intermediate form in `src/markdown/syntax.rs`. |
| `markdown_tests.rs` | Markdown parse/oracle tests (`#[cfg(test)]`); t9 jailed image paint hugs dest (`md_image_height_request` -1) |
| `media.rs` | GTK-free `preview_kind`, caps, SVG/PDF size helpers, and the repository-icon square fit (`svg_icon_fit`, 64 KiB, edge at most 64). Jail and SVG external-href checks are re-exported from `safety.rs`. Extension picks the kind. Header bytes that name a different kind refuse it |
| `registry.rs` | One table for raster, SVG, PDF, read-only Markdown, text, and a binary fallback. The host mounts Files, History, and Markdown. Each row names its byte cap. A row can say it draws both sides; none do yet. The editor keeps editing, undo, and scroll. The binary row matches nothing and mounts only as the fallback |
| `registry_tests.rs` | Kind agreement with `preview_kind`, a header that disagrees, one mount and one teardown per show, and a closed preview freed (`#[cfg(test)]`) |
| [previewers/](./previewers/README.md) | Registered previewers. Raster and PDF draw off the window. The SVG widget is the Linux host. Markdown and text are read-only. The binary row is the fallback when nothing else matches |
| `safety.rs` | Scheme checks, the repo jail, and SVG checks (external hrefs, scripts, event handlers). The URI and file opener is the Linux host launcher |
| `media_tests.rs` | Media kind/jail/caps/SVG policy and T8–T10 / T13–T15 oracles (`#[cfg(test)]`) |
| `view.rs` | GTK-free Fit/Fill/Zoom scales, the zoom step ladder, pinch, zoom percent, image dest/pan, and stacked PDF page offsets. A displayed scale is on the pixel grid when each image pixel lands on a whole number of device pixels. Automatic follows the saved PDF default: a percent of actual size, fit width, or fit page. PDF Fit Width may exceed actual size. Image Fit does not upscale |
| `view_tests.rs` | Layout/page unit tests (`#[cfg(test)]`) |
| `canvas.rs` | Single-image snapshot from the live allocation. On the pixel grid the paint uses nearest-neighbor and the origin sits on a device pixel. A resize refreshes Fit. Contain stays centered and does not upscale |
| `media_view.rs` | GTK media page: Fit, Fill, Actual size, Zoom, fixed steps from 25% to 800%, and a zoom menu (Automatic on a PDF, Fit Width, Fit Page, and preset sizes). A PDF opens in Automatic. A header gear sets that size: fit the width, fit the page, or a cap at 100%, 125%, 150%, or 200%. The default is 100%. 100% is actual size. Double-click an image to switch between 100% and Fit. Ctrl+0 is actual size and Ctrl+9 fits. A PDF double-click chooses Fit Width. A touchscreen double-tap zooms in one step and returns to fit at 800%. After zoom or scroll settles, a keyed pdf-sharp job redraws visible pages into a sharp-texture cache. A newer zoom drops the older draw, and switching files cancels it. Opening a PDF asks that job once for the page count and every page size, and does not parse the file on the window. When that open measure fails, the editor shows the file as binary and is not shown as text. Page sizes for a tile come from that worker. A size read that returns nothing can be tried a few more times, then it is left alone. Scrolling right after a zoom keeps the place you moved to. A sharp tile keeps the scroll position and a known page size. PDF link rectangles come from that worker and are not clickable until the parse arrives. A link parse that returns nothing can be tried a few more times, then it is left alone. A PDF link shows a hand cursor and a review pop-up. Tab and Shift+Tab move between visible links and leave after the last or before the first. Enter or Space opens the review. Escape returns to that link. Copy is the default |
| `decode.rs` | Raster header and RGBA decode, and the square SVG icon decode. No texture upload |
| `decode_tests.rs` | Decode oracles and source scans for the raster, SVG, and PDF split (`#[cfg(test)]`) |
| `svg_raster.rs` | resvg raster. External references are refused before parse and are not fetched |
| `pdf.rs` | Hayro page count, open measure, and one-page raster (no JS; fail closed). Annotations stay drawn. Link actions are not run from the raster. The texture upload is the Linux host |
| `pdf_links.rs` | PDF link parse and review text. Hidden links are skipped. A page destination jumps. Web Open needs a host, no text before @, and no hidden or control characters in the address that would open. The warning still names the real host. Mail Open allows only to, cc, bcc, subject, and body. A link with no page is copy-only. Other actions stay in the review and do not run |
| `link_review.rs` | The address uses the theme monospace font and whole-line scroll. The scrollbar stays visible. No own background. Theme colours. `focus_dialog_start` owns dialog starting focus |

`safety.rs` jails files with `allow_files_rel` (`.git-mgr/README.md` and the `data/`, `keep/`, and `resource/` trees). A Markdown link outside the repository opens only after the review, and that Open call comes through the Linux host launcher.
A raster file past its cap opens from the Linux host launcher after the jail check. `safety_tests.rs` classifies schemes and refuses `..` and absolute paths.
Tests can record a launch instead of asking the system to open it.

`link_review.rs` covers PDF and Markdown. It shows the host, the full address, the warnings, Copy, and Open. A script, file, or network link has Copy only. An executable offers Open in editor and is not run. Hover on a web link or an executable uses the warning color.

## When to add a sibling

When adding, moving, or splitting a path here, follow [files.md](../../kit/rules/files.md).
