---
title: "github-v2 — order of operations"
description: Owns the GitHub feature map, locked GitHub-above-Changes workspace shell, QA contracts, and phased order of operations.
version: "1.0.2"
status: active
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../WORKBOARD.md
  - ../../../SECURITY.md
  - ../../../kit/rules/workboard.md
  - ../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-05"
---

# github-v2 — order of operations

**Board:** [docs/WORKBOARD.md](../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../SECURITY.md) — Sign in stays explicit; tokens in libsecret; Fetch/Push unchanged (`auth-git2`).  
**Predecessor:** [github-v1](../archive/github-v1/OOO.md) (device-flow identity; archived).

This program is the **GitHub workspace**: a third sidebar mode **above Changes** that also owns the right content area (the space History/Changes use for Before/After). Later GitHub product features land in that workspace; they are named here and are **not** this program’s code.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Feature build-out](#2-feature-build-out)
3. [Current analysis](#3-current-analysis)
4. [Locked shell](#4-locked-shell)
5. [Constraint map](#5-constraint-map)
6. [QA contracts](#6-qa-contracts)
7. [Master order of operations](#7-master-order-of-operations)
8. [Verification](#8-verification)
9. [Docs and CHANGELOG on ship](#9-docs-and-changelog-on-ship)
10. [Risks and rollback](#10-risks-and-rollback)
11. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | Spatial order is **GitHub above Changes above History**. GitHub is a third `SidebarMode`, not a dialog and not a HeaderBar cluster. |
| G2 | From **Changes**, **Up** on the GitHub switcher (top of the Changes page, including the Conflicts wizard) moves to GitHub with the same slide language as History/Changes. From **GitHub**, **Down** on the Changes switcher returns to Changes. History still steps only to Changes (no skip). |
| G3 | **Ctrl+Up** / **Ctrl+Down** are one spatial step (History → Changes → GitHub and back), not an absolute jump to Changes. Disabled until a repository is open. |
| G4 | While GitHub is showing, the **right content host** is a GitHub page (not Before/After). The Tools overlay still covers that right half the same way it covers the file preview. |
| G5 | Fixtures a phase ships are **contracts** (qa-rules): same change set. Helpers are unit-tested without GTK init where possible. Live github.com is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| Clone from GitHub, create GitHub repo, in-app PRs/issues | Later programs in [§2](#2-feature-build-out); this OOO only names them |
| Open compare/PR in the browser | Later; UriLauncher, no extra App permission |
| Feed the OAuth token to git HTTPS / `auth-git2` | github-v1 invariant; needs a SECURITY rewrite |
| Git **Pull** (fetch+merge), ahead-behind badges | **Git**, not GitHub API. Stay on Fetch/Push / a later Git program — not this pane |
| New GitHub App permissions or a second device-flow | Account Metadata / `GET /user` is enough for the home. Later features bump permissions and the user re-authorizes |
| Silent GitHub HTTP on repo open, live refresh, Ctrl+O, or **entering GitHub mode** | Same as Fetch/Push: explicit Sign in (or a later explicit GitHub action) |
| Auto-land on GitHub on open; live refresh to/from GitHub | `default_sidebar_mode` and `sidebar_live_target` stay Changes/History |
| GitHub mode on the empty canvas (no repository) | Repo chrome still hides the sidebar; clone-without-a-repo is a later program |
| Dead sidebar rows for unshipped features | Do not paint “Pull requests” until that program ships |
| `gh`, `client_secret`, WebKit, PKCE/loopback, Tokio/reqwest/octocrab | github-v1 |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
GitHub sits above Changes. History never skips to GitHub in one step.
GitHub owns sidebar_stack child "github" and content_host child "github".
Entering GitHub mode does not open a socket. Paint GSettings github-login + local remotes.
default_sidebar_mode never returns GitHub.
sidebar_live_target never returns GitHub; if current is GitHub, live switch is None.
Tokens stay in libsecret. Fetch/Push stay auth-git2.
Tests never open github.com. Tests never write the developer keyring unless skipped.
```

---

## 2. Feature build-out

How the remaining GitHub surface is **ordered**. Only **github-v2** is on the workboard.

```text
github-v1  Sign in (device flow, libsecret, GET /user)     [archived]
        │
        ▼
github-v2  Workspace: mode above Changes + right pane      [this program]
        │
        ├─► github-compare   Browser compare / open PR     [later]
        ├─► github-clone     List GitHub repos + clone     [later]
        ├─► github-create    Create GitHub repository      [later]
        ├─► github-prs       In-app pull requests          [later]
        ├─► github-issues    In-app issues                 [later]
        └─► github-https     OAuth token as git HTTPS      [later]
```

| Later program | Lands in the GitHub workspace | Needs | Not |
|---------------|-------------------------------|-------|-----|
| **github-compare** | Right pane / row action: `UriLauncher` to `github.com/owner/repo/compare/…` | Local `github.com` remotes (S3 parse); no extra App permission | In-app review |
| **github-clone** | Sidebar list of the user’s GitHub repos; clone into the projects folder | GitHub App permission bump + re-authorize; `git2` clone; projects grant | Silent fetch |
| **github-create** | Create a github.com repo, optional local `origin` | Permission bump + re-authorize; confirmed write | Force-push |
| **github-prs** | Sidebar PR list; right pane conversation/files | Pull requests permission; API list/detail | Merging via git HTTPS unless github-https also ships |
| **github-issues** | Same shell as PRs | Issues permission | Replacing GitHub’s issue tracker in v1 |
| **github-https** | Fetch/Push may use the OAuth token for HTTPS remotes | SECURITY rewrite in the same change set as first use | Replacing SSH agent; silent network |

**Git (not GitHub mode):** Pull, ahead-behind, abort merge, rebase. Those stay a Git program (primary menu / Changes). Do not park them on the GitHub page because the host is github.com.

**Permission rule:** the App is Account Metadata read-only today. Each later API program names the extra permission and an explicit re-authorize. This program does not change the App.

---

## 3. Current analysis

Shipped chrome (work-v2 + github-v1):

| Surface | Today |
|---------|--------|
| Sidebar modes | `SidebarMode::{Changes, History}`. Stack children `history` / `changes` / `wizard`. Wizard is still Changes. |
| Spatial | Changes above History. History button at the **bottom** of Changes (and wizard); Changes button at the **top** of History. |
| Slide | User click only. Changes → History = `SlideUp`; History → Changes = `SlideDown`. Open / unload / live / wizard↔idle: none. |
| Keys | Up/Down walk the list then the switcher; Enter activates. **Ctrl+Up** = `win.show-changes` (absolute). **Ctrl+Down** = `win.show-history`. |
| Width | All modes 240–300px / 0.27. |
| Right host | `content_host`: `preview` (Before/After) or `wizard` (3-way). Tools overlay covers that host. |
| Open landing | Dirty or conflicted → Changes; clean → History. Live refresh may switch History ↔ Changes when History is idle; never a third mode. |
| GitHub | Primary-menu Sign in / Sign out. No GitHub stack child. `GET /user` only after Sign in (and refresh when a later GitHub action needs it). |
| Remotes | Fetch/Push via `auth-git2`. No parse of `github.com` owner/repo for chrome. |

There is no third slide target and no path that gives GitHub the file-preview column.

---

## 4. Locked shell

```text
┌─ sidebar 240–300 / 0.27 ──┬─ content host ─────────────────┐
│ GitHub page               │  child "github"                │
│   home list (S3)          │  signed-out StatusPage or      │
│   [Changes ▼]  bottom     │  signed-in workspace           │
│                           │  Tools overlay still covers    │
│ Changes page              │                                │
│   [GitHub ▲]   top        │  History/Changes → preview     │
│   Unstaged / Staged       │  wizard → 3-way                │
│   [History ▼]  above      │                                │
│   composer                │                                │
│                           │                                │
│ Wizard (still Changes)    │                                │
│   [GitHub ▲]   top        │                                │
│   remaining conflicts     │                                │
│   [History ▼]  bottom     │                                │
│                           │                                │
│ History page              │                                │
│   [Changes ▲]  top        │                                │
│   commit accordion        │                                │
└───────────────────────────┴────────────────────────────────┘
```

Stack order (top → bottom): **GitHub · Changes · History**. Wizard is a Changes state, not a fourth slide target.

### Switchers

| Page | Control | Icon | Position |
|------|---------|------|----------|
| GitHub | **Changes** | `pan-down-symbolic` | Bottom of the GitHub page |
| Changes (idle) | **GitHub** | `pan-up-symbolic` | Top of the Changes lists |
| Changes (idle) | **History** | `pan-down-symbolic` | Above the composer (shipped) |
| Wizard | **GitHub** | `pan-up-symbolic` | Top of the wizard lists |
| Wizard | **History** | `pan-down-symbolic` | Bottom (shipped) |
| History | **Changes** | `pan-up-symbolic` | Top (shipped) |

No GitHub button on History. No History button on GitHub. Accessible names match labels. Tooltips: “Show GitHub” / “Show Changes” / “Show History”. Full width, `flat`. Visible whenever a repository is open and that stack page is showing (including clean Changes and wizard). Hidden with repo chrome on the empty canvas.

### Slide

User-initiated mode change only. Moving **down** the stack (toward History) is `SlideUp`. Moving **up** the stack (toward GitHub) is `SlideDown`.

| From | To | Motion | GTK |
|------|----|--------|-----|
| GitHub | Changes | Scroll down | `SlideUp` |
| Changes | GitHub | Scroll up | `SlideDown` |
| Changes (idle or wizard) | History | Scroll down | `SlideUp` (shipped) |
| History | Changes | Scroll up | `SlideDown` (shipped) |
| GitHub | History | Forbidden as one step | `None` |
| History | GitHub | Forbidden as one step | `None` |
| Same mode | Same | None | `None` |
| Open / unload / programmatic / live | Any | None | `None` |

### Neighbor helper (S1; no GTK)

```text
enum SidebarDir { Up, Down }

sidebar_neighbor(mode, dir) -> Option<SidebarMode>
  GitHub  + Down = Changes
  Changes + Up   = GitHub
  Changes + Down = History
  History + Up   = Changes
  else None

sidebar_slide(from, to) extends shipped pairs:
  GitHub  → Changes = Up
  Changes → GitHub  = Down
  GitHub  → History = None
  History → GitHub  = None

sidebar_content_child(mode) -> "github" | "preview"
  GitHub                    = "github"
  Changes | History         = "preview"
  (wizard editor stays a Changes-only overlay on content_host)
```

`Ctrl+Up` activates `sidebar_neighbor(current, Up)` when `Some`. `Ctrl+Down` uses `Down`. Arrow **Up** from the first Changes file (or wizard row) focuses the GitHub switcher; **Enter** or another **Up** on that switcher opens GitHub. Arrow **Down** from GitHub’s Changes switcher opens Changes; the next Down selects the first Changes file (same “fresh” rule as History → Changes today).

### Content host

| Mode | `sidebar_stack` | `content_host` |
|------|-----------------|----------------|
| GitHub | `github` | `github` |
| Changes idle | `changes` | `preview` |
| Changes wizard | `wizard` | `wizard` (unchanged) |
| History | `history` | `preview` |

Leaving GitHub restores Changes or History through the neighbor, then the existing preview/wizard path. Do not keep a file selection painted under the GitHub page.

### Open / live / F9

- `default_sidebar_mode`: still dirty/conflict → Changes, clean → History. **Never GitHub.**
- Live refresh: if current is GitHub, **stay**. Do not auto-enter GitHub.
- F9 still shows/hides the one left OverlaySplitView.
- Branch dropdown stays HeaderBar, hidden in GitHub mode if it only walks local refs for History/Changes (S2: hide while GitHub is showing; do not checkout).
- Close repository still empties the canvas; GitHub mode does not survive unload.

### S3 home (fill when S3 is `active`; locked product)

| Signed out | Signed in |
|------------|-----------|
| Right: StatusPage “Sign in with GitHub” + button → existing `win.github-sign-in`. Sidebar: Changes switcher only. | Right: workspace (login, this-repo if a local `github.com` remote parses). Sidebar: identity row; optional this-repo row; Changes switcher. |
| Primary-menu Sign in remains. | Primary-menu Sign out remains. |

Parse remotes with **local** git config (no HTTP). Not a github.com origin: say so; do not invent a remote. Do **not** `GET /user` or refresh a token when the mode opens.

---

## 5. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| `SidebarMode` is Changes \| History in `git.rs` | S1 adds `GitHub`; rewrite `sidebar_slide` / live-target / width tests in the same set |
| `content_host` has `preview` and `wizard` only | S2 adds named child `github` |
| Ctrl+Up is absolute `show-changes` | S2 rebinds to one-step neighbor (G3) |
| Live refresh History ↔ Changes | S1: GitHub is sticky; never a live target |
| GitHub App is Metadata-only | S3 paints login + local remotes; no new API |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures (qa-rules) |
| Python is Nautilus-only | Skip pylint/bandit |
| Fetch/Push are `auth-git2` | Do not route remotes through the OAuth token |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Mode enum | `crates/app/src/git.rs` (`SidebarMode`, `default_sidebar_mode` tests) |
| Chrome / nav | `crates/app/src/window.rs` (stack, switchers, accels, content host) |
| Shortcuts overlay | `crates/app/src/chrome.rs` / help overlay if Ctrl+Up copy names Changes only |
| Sign-in reuse | existing `win.github-sign-in` (S3 StatusPage); do not fork the dialog |
| L4 | CHANGELOG · README · PLAN-CONCEPT §5 · `git-mgr(1)` (S2); SECURITY one sentence (S3) |
| Execution | `docs/WORKBOARD.md` · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map row; PLAN-CONCEPT §8 pointer; README Operator prompts | Product Rust; gschema; CHANGELOG user-facing GitHub mode; SECURITY rewrite; new GitHub HTTP |
| **S1** | `SidebarMode::GitHub`; `sidebar_neighbor` / extended `sidebar_slide` / live-target / content-child / width helpers; tests T1–T9 | GTK GitHub page; new buttons; accel rebind; L4 chrome copy; soup/libsecret; live github.com |
| **S2** | GitHub stack + content child; switcher buttons (Changes top, GitHub page, wizard top); Ctrl+Up/Down neighbor; hide branch dropdown in GitHub; L4 chrome; tests T10–T12 | S3 home copy as product; GitHub HTTP; dead PR/clone rows; Pull; feeding token to git; auto-land GitHub |
| **S3** | Signed-out StatusPage + Sign in CTA; signed-in login + local github.com remote parse; SECURITY “mode is not a socket”; tests T13–T15 | New App permissions; `GET /repos`; clone/create/PR widgets; `gh`; silent refresh on mode enter |

---

## 6. QA contracts

`cargo test` is **not** Domain A/B ([kit/RULES.md](../../../kit/RULES.md) inventory). It **is** a product fixture check for this program. Helpers and their tests **ship in the same change set**. Do not invent `meson test`. Python gates: **skip**. Do not open `github.com` in tests.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | `SidebarMode` includes `GitHub`. `default_sidebar_mode` never returns `GitHub` (clean → History; dirty/conflict → Changes) | S1 | unit |
| T2 | `sidebar_width_preset(GitHub) == sidebar_width_preset(Changes) == (240.0, 300.0, 0.27)` | S1 | unit |
| T3 | `sidebar_slide(GitHub, Changes) == Up`; `sidebar_slide(Changes, GitHub) == Down` | S1 | unit |
| T4 | Shipped pairs unchanged: Changes → History Up; History → Changes Down; same mode None | S1 | unit |
| T5 | `sidebar_slide(GitHub, History)` and `History → GitHub` are `None` | S1 | unit |
| T6 | `sidebar_mode_animates(UserClick)` only; not OpenRepo / Unload / Programmatic | S1 | unit |
| T7 | `sidebar_neighbor`: GitHub+Down=Changes; Changes+Up=GitHub; Changes+Down=History; History+Up=Changes; GitHub+Up and History+Down are `None` | S1 | unit |
| T8 | `sidebar_live_target`: current GitHub → `None` (clean or dirty). Never returns `GitHub` | S1 | unit |
| T9 | `sidebar_content_child(GitHub) == "github"`; Changes and History == `"preview"` | S1 | unit |
| T10 | Existing History/Changes list-nav tests still green (History index 0 is still the Changes button; Changes still has History at end) | S2 | unit |
| T11 | GitHub mode apply helper sets stack child `github` and content child `github` | S2 | unit |
| T12 | Neighbor `None` does not change mode (Ctrl+Up on GitHub, Ctrl+Down on History) | S2 | unit |
| T13 | Signed-out GitHub home helper: empty login → Sign in CTA copy; does not include a token-shaped string | S3 | unit |
| T14 | Signed-in home helper: non-empty login paints “Signed in as {login}”; local `github.com` remote parse yields owner/repo or none (no HTTP) | S3 | unit |
| T15 | Mode-enter helper does not call `GitHubTransport` (no device/poll/`GET /user`/refresh) | S3 | unit |

Manual (not Domain A/B), after S2/S3 with a repo open:

1. From Changes, Up to the GitHub button then Enter (or Ctrl+Up) shows GitHub; the right pane is not Before/After.  
2. From GitHub, Changes button or Ctrl+Down returns to Changes; next Down selects the first file.  
3. From History, Ctrl+Up lands on Changes, not GitHub.  
4. Dirty open still lands on Changes with no slide; GitHub is not the landing.  
5. Live refresh while on GitHub does not switch away.  
6. Signed out: GitHub page offers Sign in; completing it uses the shipped dialog; still no HTTP until that button.  
7. F9, Tools overlay, Fetch/Push, and Sign out still work.

---

## 7. Master order of operations

```text
github-v1 complete        [archive `8a46389`]
        │
        ▼
S0 Register annex + feature map + QA contracts
   → board Optional annex points here; T1–T15 named
        │
        ▼
S1 Mode + neighbor + slide + live-target helpers
   → T1–T9; no GitHub widgets
        │
        ▼
S2 GTK GitHub page + content host + switchers + Ctrl step
   → T10–T12; L4 chrome
        │
        ▼
S3 GitHub home (signed-out CTA, signed-in identity, local remotes)
   → T13–T15; SECURITY one sentence
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA + locked shell + later-program map before widgets | Annex linked; S1 brief filled |
| **S1** | Helpers | Enum/slide/neighbor/live-target are testable without a third stack child | T1–T9; Domain B + `cargo test --all-targets` |
| **S2** | Shell | Buttons and the right pane need the helpers | T10–T12; G1–G4 chrome; L4; gates |
| **S3** | Home | Identity chrome needs the empty workspace | T13–T15; no HTTP on enter; L4; gates |

Defer S2 widget lists and S3 copy until that phase is `active`. Create `s1.md` when S1 work starts.

### Active phase brief

S0 is **`done`** (`1a0a055`). S1 is **`done`** (`3e025c9`). S2 is **`done`** this change set. S3 is **`open`** (next). Do not start S3 code until the board row is `active`. Tracker: **[s2.md](./s2.md)**.

### S1

| Field | Value |
|-------|--------|
| **Current state** | Shipped this change set. `SidebarMode::GitHub`; neighbor/slide/live-target/content-child helpers; T1–T9. No GitHub stack child. |
| **Issue** | — |
| **Fix** | Enum + helpers + exhaustiveness stubs. |
| **Allow** | `git.rs`; `window.rs` helpers |
| **Deny** | GitHub GTK page |
| **Exit** | T1–T9 (done) |

### S2

| Field | Value |
|-------|--------|
| **Current state** | Shipped this change set. GitHub stack + content children; switchers; Ctrl+Up/Down one step; T10–T12. |
| **Issue** | — |
| **Fix** | GTK page + L4 chrome. |
| **Allow** | `window.rs`; `chrome.rs`; L4 |
| **Deny** | S3 home copy |
| **Exit** | T10–T12 (done) |

### S3

| Field | Value |
|-------|--------|
| **Current state** | Empty GitHub StatusPage titled “GitHub”. Sign in is still primary-menu only. No remote parse in the pane. |
| **Issue** | Signed-out users need a Sign in CTA in the workspace; signed-in users need login + local github.com remotes without a socket on enter. |
| **Fix** | Signed-out home: StatusPage Sign in CTA → existing `win.github-sign-in`. Signed-in: “Signed in as {login}” plus local `github.com` owner/repo if a remote parses. No `GET /user` or refresh on mode enter. T13–T15. SECURITY: entering GitHub mode does not open a socket. |
| **Allow** | `window.rs` GitHub home chrome; `github.rs` copy helpers if needed; local remote parse (`git.rs` remotes already exist); SECURITY.md one sentence; CHANGELOG; README / PLAN-CONCEPT / `git-mgr(1)` home copy; this annex; workboard |
| **Deny** | `GET /repos`; clone/create/PR widgets; new App permissions; dead feature rows; feeding token to git; live github.com in tests; writing the developer keyring in tests |
| **Exit** | T13–T15; no HTTP on enter; SECURITY sentence; L4; `cargo fmt --check`; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 8. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (T1–T9) |
| **S2** | Same Domain B/A + T10–T12; L4 author checklist |
| **S3** | Same Domain B/A + T13–T15; SECURITY author checklist |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 9. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | No user-facing CHANGELOG (helpers) |
| S2 | CHANGELOG + README Overview + PLAN-CONCEPT §5 + `git-mgr(1)`: GitHub above Changes; Ctrl+Up/Down one step; right pane is GitHub content |
| S3 | CHANGELOG home copy; SECURITY: entering GitHub mode does not open a socket |

---

## 10. Risks and rollback

| Risk | Mitigation |
|------|------------|
| Scope creep into PRs/clone/Pull | Non-goals; §2 later programs; S3 forbids dead rows |
| Ctrl+Up users expect absolute Changes | G3 is intentional; `git-mgr(1)` + shortcuts overlay in S2; neighbor `None` on GitHub does not jump to History |
| Live refresh yanks the user out of GitHub | T8; current GitHub → `None` |
| Open-repo lands on GitHub | T1; `default_sidebar_mode` unchanged |
| GitHub HTTP on mode enter | T15; paint login string only |
| Skip History → GitHub in one Ctrl+Up | T5/T7; History+Up = Changes only |
| Tools overlay vs GitHub content | Same OverlaySplitView as preview; no second split |
| SECURITY drift (token as git HTTPS) | Non-goal; github-https later |

Rollback: S1 unused if S2 never ships. S2 empty GitHub page is hideable by not adding the switcher (revert S2). S3 Sign in CTA is the shipped dialog.

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | S2: GitHub GTK page + switchers + Ctrl step + T10–T12 (2026-09-05) |
| 1.0.1 | S1: `SidebarMode::GitHub` + neighbor/slide/live-target helpers + T1–T9 (2026-09-05) |
| 1.0.0 | S0: GitHub-above-Changes workspace + feature map + QA T1–T15 (2026-09-05) |
