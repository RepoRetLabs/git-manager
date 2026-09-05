---
title: "H1c — Overlay dropdown Progress Tracker"
description: Path-button list overlays the canvas; 90% window height; width matches the path button.
version: "1.0.1"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ./OOO.md
  - ./README.md
  - ./h1.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
last_updated: "2026-09-04"
---

# H1c — Overlay dropdown Progress Tracker

Executable contract for **H1c**. Live status is [docs/WORKBOARD.md](../../../WORKBOARD.md).

**Board row:** H1c · `done` · `cddf97e`  
**Program OOO:** [OOO.md](./OOO.md)  
**Depends on:** H1 / H1b path button + projects list

## 1. Goal

Opening the repository list must **not** move History/Changes/Conflicts. It is a dropdown over the canvas, height **90% of the window**, width **the path button**.

## 2. Progress Tracker

| # | ID | Task | Status | Commit |
|---|----|------|--------|--------|
| 1 | H1c-0 | Mark H1c `active`. | done | `cddf97e` |
| 2 | H1c-1 | Replace header `GtkRevealer` with `GtkPopover` on the path `MenuButton`. | done | `cddf97e` |
| 3 | H1c-2 | Width = path button; height = 90% of the window; update on surface layout. | done | `cddf97e` |
| 4 | H1c-3 | Canvas layout unchanged while the dropdown is open. | done | `cddf97e` |
| 5 | H1c-4 | Library watches while the popover is visible; drop on close. | done | `cddf97e` |
| 6 | H1c-5 | L4; Domain B/A; `cargo test --all-targets`. Do not start H2. | done | `cddf97e` |

### Do not

H2 chrome. Restore Session. Fetch. “Sandbox.”

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | H1c shipped `cddf97e` (2026-09-02) |
| 1.0.0 | H1c opened (2026-09-02) |
