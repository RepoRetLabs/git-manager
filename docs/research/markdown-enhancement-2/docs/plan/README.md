# Phase briefs

Each brief repeats the log rows it owns. Do not start a phase before the one it waits on in [PLAN.md](../../PLAN.md).

| File | Phase | Waits on |
|------|-------|----------|
| [p0-parser-nouns.md](p0-parser-nouns.md) | p0 | Nothing. First |
| [p1-helper-width.md](p1-helper-width.md) | p1 | Nothing besides p0 being safe to skip only if syntax.rs is not touched. Prefer after p0 |
| [p2-helper-center.md](p2-helper-center.md) | p2 | p1 |
| [p3-helper-collapse.md](p3-helper-collapse.md) | p3 | p1 and p2 |
| [p4-link-helper-open.md](p4-link-helper-open.md) | p4 | p3, so the bar that hosts the button has its width |
| [p5-popover-chrome.md](p5-popover-chrome.md) | p5 | p4 |
| [p6-picture-climb.md](p6-picture-climb.md) | p6 | p0 |
| [p7-yaml-gaps.md](p7-yaml-gaps.md) | p7 | p0 |
| [p8-yaml-words.md](p8-yaml-words.md) | p8 | p7 |
| [p9-yaml-slide.md](p9-yaml-slide.md) | p9 | p7 |
| [p10-print-preview.md](p10-print-preview.md) | p10 | p6 and p7 |
| [p11-duo-slide.md](p11-duo-slide.md) | p11 | Nothing in the helper chain |
| [p12-duo-editor.md](p12-duo-editor.md) | p12 | p3, p4, and p5 |
| [p13-duo-link-ctrl.md](p13-duo-link-ctrl.md) | p13 | Nothing in the helper chain. Pair with p14 |
| [p14-duo-pane-reuse.md](p14-duo-pane-reuse.md) | p14 | Nothing in the helper chain. Pair with p13 |
| [p15-preview-owner.md](p15-preview-owner.md) | p15 | p14 |
| [p16-one-scroller.md](p16-one-scroller.md) | p16 | p15 |
