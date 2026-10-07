---
title: "repository-center-unify-v1 — order of operations"
description: Locked Repository Center + RM unify contract (U1–U5). Archaeology. The live board no longer points here.
version: "1.0.2"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../concept/PLAN-CONCEPT.md
  - ../../../../kit/rules/workboard.md
  - ../../../../CHANGELOG.md
  - ../../../../CLI-GUIDE.md
  - ../../../../SECURITY.md
last_updated: "2026-10-07"
---

# repository-center-unify-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md) — archaeology. The live board no longer points here.  
**Annex index:** [README.md](./README.md)  
**Policy:** [kit/rules/workboard.md](../../../../kit/rules/workboard.md)  
**Mission:** [PLAN-CONCEPT.md](../../../concept/PLAN-CONCEPT.md)

Locked product contract (2026-10-06). Base: git-manager HEAD ~231527d. Main window default 1120×640. Current catalog 800×520.

## Contents

1. [Goal](#1-goal)
2. [Locked product rules](#2-locked-product-rules)
3. [Slices U1–U5](#3-slices-u1u5)
4. [Explicitly out of program](#4-explicitly-out-of-program)
5. [Review gate](#5-review-gate)
6. [Docs and CHANGELOG on ship](#6-docs-and-changelog-on-ship)
7. [Document history](#document-history)

---

## 1. Goal

One product, two doors: Repository Center (catalog) + Repository Management (current-repo card). Continuity with Git Manager chrome. Done = polished through U5.

## 2. Locked product rules

- Always Repository Center (menu); toolbar “Center”; GitHub logo when signed in; Ctrl+O; never disappears if GitHub off
- Shared repo card Center+RM; order title → kind/status → archive → About → actions; no Name/Owner/Private on card
- Create & Push on card + Push Commit morph → same publish dialog: Name, Owner (user|orgs), About, Private, License (None+SPDX); GitHub `license_template` AND write LICENSE before first push
- One left scroll: Open now (active only) → On GitHub (if signed in) → Local Repositories (all unlinked in projects folder) → Archives folder footer (opens Archives page)
- No duplicates: linked → On GitHub only (not Local); active only under Open now, omitted from sections below
- Fixed Center size 896×512 (80% of 1120×640); no content/fullscreen grow; re-apply on present/select
- Shell sketch: margins 12, usable 872, list 588, gutter 24, preview 260
- List icons larger fill row height small buffer, row height/padding unchanged; preview icon larger showcase not full width
- Card density matches main app; clamp create chrome out of card; preview H Never

## 3. Slices U1–U5

### U1 — Shell + rename + size

- **Goal:** Rename/rebrand the catalog door as Repository Center; lock fixed window size and shell chrome continuity with Git Manager.
- **In-scope:** Menu/toolbar/Ctrl+O naming (“Repository Center” / “Center”); GitHub logo when signed in; Center always available even if GitHub off; fixed 896×512; re-apply size on present/select; no content- or fullscreen-driven grow; shell margins/layout skeleton (12 / usable 872 / list 588 / gutter 24 / preview 260).
- **Out-of-scope:** Shared card content, catalog section rebuild, publish dialog, icon density polish.
- **Success checks (user-visible):**
  - Menu, toolbar “Center”, and Ctrl+O all open Repository Center.
  - Center remains reachable with GitHub signed out (no GitHub logo required then).
  - Window stays 896×512; does not grow with content or fullscreen.
  - Size re-applies on present/select.
  - Shell layout matches the locked sketch proportions.

### U2 — Shared card

- **Goal:** One shared repo card used by Center preview and Repository Management; field order and density match the main app.
- **In-scope:** Shared card component/order: title → kind/status → archive → About → actions; strip Name/Owner/Private from card; card density matches main app; clamp create chrome out of the card; preview H Never.
- **Out-of-scope:** Catalog list sections, publish dialog fields, icon sizing, Center window chrome/size.
- **Success checks (user-visible):**
  - Center preview and RM show the same card layout and field order.
  - Name, Owner, and Private do not appear on the card.
  - Create chrome is not inside the card.
  - Card density reads like the main app; preview has no horizontal scrollbar (H Never).

### U3 — Catalog rebuild

- **Goal:** Single left scroll with correct sections, membership rules, and no duplicates.
- **In-scope:** One left scroll: Open now (active only) → On GitHub (if signed in) → Local Repositories (all unlinked in projects folder) → Archives folder footer (opens Archives page); linked repos only under On GitHub (not Local); active only under Open now and omitted from sections below.
- **Out-of-scope:** Shared card internals, publish dialog, icon density, Center size/chrome.
- **Success checks (user-visible):**
  - Sections appear in the locked order; On GitHub hidden when signed out.
  - Active repo appears only under Open now.
  - Linked repos appear only under On GitHub, never under Local.
  - Local lists unlinked repos from the projects folder.
  - Archives footer opens the Archives page.

### U4 — Publish dialog

- **Goal:** One publish dialog shared by Create & Push (card) and Push Commit morph.
- **In-scope:** Shared dialog fields: Name, Owner (user|orgs), About, Private, License (None+SPDX); GitHub `license_template` on create; write LICENSE file before first push; wire both entry points to the same dialog.
- **Out-of-scope:** Catalog sections, card field order, icon density, Center size.
- **Success checks (user-visible):**
  - Create & Push and Push Commit morph open the same publish dialog.
  - Owner lists user and orgs; License offers None plus SPDX options.
  - Creating with a license sets GitHub `license_template` and writes LICENSE before the first push.

### U5 — Icon density

- **Goal:** Larger list and preview icons without changing row metrics or overflowing the preview.
- **In-scope:** List icons larger to fill row height with a small buffer; row height/padding unchanged; preview icon larger showcase, not full width.
- **Out-of-scope:** Catalog membership rules, card fields, publish dialog, Center size/chrome.
- **Success checks (user-visible):**
  - List icons fill row height with a small buffer; rows do not grow.
  - Preview icon is a larger showcase and does not span full preview width.

## 4. Explicitly out of program

- Phase 7 media
- BUG backlog items not named in this contract
- Symlink rules reminder: cross-platform only; no URL embeds

## 5. Review gate

Shaine reviews this doc before any coder prompt. Tarz writes one slice prompt at a time after sign-off.

**Status:** signed off 2026-10-06. Program shipped U1–U5 (`8c1a48c`, `ca9168c`, `610a8d1`, `a08ccba`, `ceb6aed`). Archaeology; the live board no longer points here.

## 6. Docs and CHANGELOG on ship

On each phase ship (same change set as board SHA): update L4 owners as needed — [CLI-GUIDE.md](../../../../CLI-GUIDE.md), [CHANGELOG.md](../../../../CHANGELOG.md), [SECURITY.md](../../../../SECURITY.md) when contracts/behavior change. Promote durable UI promises out of this annex.

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | Program shipped U1–U5; annex archived (2026-10-07) |
| 1.0.1 | Shaine signed off; U1 active (2026-10-06) |
| 1.0.0 | Registered from locked unify contract; U1 blocked on sign-off (2026-10-06) |
