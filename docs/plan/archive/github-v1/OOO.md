---
title: "github-v1 — order of operations"
description: Owns OAuth analysis, locked GitHub App device-flow design, QA contracts, and the phased order of operations for sign-in.
version: "1.0.2"
status: current
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ./README.md
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/rules/workboard.md
  - ../../../concept/PLAN-CONCEPT.md
last_updated: "2026-09-05"
---

# github-v1 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Annex index:** [README.md](./README.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — optional GitHub account; tokens in libsecret; GSettings login string; Fetch/Push unchanged.

This program is the **sign-in foundation** only. GitHub product features (pull requests, create-remote, clone-from-GitHub, git HTTPS with the OAuth token) wait for a later OOO.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [Current analysis](#2-current-analysis)
3. [OAuth decision analysis](#3-oauth-decision-analysis)
4. [Locked design](#4-locked-design)
5. [GitHub App registration](#5-github-app-registration)
6. [Constraint map](#6-constraint-map)
7. [QA contracts](#7-qa-contracts)
8. [Master order of operations](#8-master-order-of-operations)
9. [Verification](#9-verification)
10. [Docs and CHANGELOG on ship](#10-docs-and-changelog-on-ship)
11. [Risks and rollback](#11-risks-and-rollback)
12. [References](#12-references)
13. [Document history](#document-history)

---

## 1. Goals and non-goals

### Goals (must)

| ID | Goal |
|----|------|
| G1 | The user can **Sign in with GitHub** from the app (explicit action). The flow is OAuth 2.0 **device authorization** against a **GitHub App** (no `gh`, no client secret in the tree). |
| G2 | After a successful sign-in the app **verifies** the session with `GET https://api.github.com/user` and shows the GitHub **login** (public identity). |
| G3 | Access and refresh tokens are stored in **libsecret** only. GSettings may hold the login **string**. Sign out wipes both. Restart still shows signed-in without opening a socket until a GitHub action needs the token. |
| G4 | Fixtures and tests a phase ships are **contracts** (qa-rules): same change set as the API/UI. Device-flow and `GET /user` are tested against an **injectable** HTTP double; live GitHub is manual, not Domain A/B. |

### Non-goals (must not in this program)

| Item | Why |
|------|-----|
| `gh` CLI, spawn, or parse `~/.config/gh/` | Public client; GitHub App device flow is enough |
| Embed or commit a GitHub **client secret** | Desktop app is a public client; secret is extractable |
| Authorization-code + PKCE / loopback HTTP server | GitHub still **requires** `client_secret` on the web-flow token exchange even with PKCE |
| OAuth App (classic scopes `repo` / `user`) | Coarse “all repos”; GitHub Apps are fine-grained |
| Pull, clone-from-GitHub, create remote, PRs, issues | Later program; this one only proves identity |
| Feed the OAuth token to git HTTPS / `auth-git2` | Fetch/Push stay SSH agent + Git credential helper |
| App-side password/PAT dialog as the primary login | Forbidden; OAuth only. A PAT paste box is not this program |
| Silent GitHub network on open, timer, FileMonitor, or Ctrl+O | Same as Fetch/Push: explicit only |
| WebKit / embedded browser | GtkSourceView / `UriLauncher` only |
| Tokio, reqwest, octocrab, vendored TLS, vendored libgit2 | Distro libsoup + glib-networking |
| GitHub Enterprise / gitlab.com | `github.com` only |
| Server-side revoke that needs `client_secret` | Sign out is local wipe; user revokes at GitHub Settings |
| `MimeType=inode/directory` | Denied |

### Invariants (hard)

```text
Do not start a phase until it is `active` on the workboard.
Public client: client_id may ship in the binary; client_secret never.
Device flow only. Refuse a verification_uri that is not https://github.com/login/device.
Tokens (ghu_ / ghr_) only in libsecret. Never GSettings, XDG files, logs, or Debug/Display.
GSettings github-login is a public login string, or empty.
Network: Sign in, token refresh when a GitHub action needs it, GET /user after sign-in. Never on repo open.
Fetch/Push remain auth-git2. This session is API identity, not git transport.
Empty compile-time client_id: hide Sign in (honest; packagers may omit the id).
Tests never open github.com. Tests never write the developer keyring unless skipped.
```

---

## 2. Current analysis

| Surface | Today |
|---------|--------|
| Accounts | Optional GitHub login string in GSettings (`github-login`). Sign in chrome is S3. Initiate Git Name/Email are Git identity strings. |
| GitHub OAuth | `Soup3Transport` + `LibsecretTokenStore` + device-flow protocol in `github.rs`. No `client_secret`. |
| Fetch / Push | Explicit menu; `auth-git2` (SSH agent / Git credential helper). Pull is not shipped. |
| libsecret | App may write GitHub OAuth items under schema `io.github.gitmanager.GitManager` (`service=github`, `host=github.com`, `kind=oauth`). Also Git’s helper backend. |
| Network | Open, history, Changes, library listing, FileMonitor: **no sockets**. GitHub OAuth is explicit only (S3 chrome). |
| HTTP / TLS | Distro libsoup 3 + glib-networking for GitHub. libgit2 + libssl3 / libssh2 for git remotes. |
| Primary menu | Open / Close / Fetch / Push / Recent / Preferences. No Sign in (S3). |
| `gh` | Unused. Device flow is in-app. |

Sign-in is a **trust-boundary change**. S2 rewrote SECURITY **Accounts**, **Secrets**, and **Network** in the same change set as the first `libsecret` write.

---

## 3. OAuth decision analysis

### 3.1 GitHub App vs OAuth App

| | **GitHub App (locked)** | OAuth App |
|--|-------------------------|-----------|
| Access | Fine-grained permissions; intersection of app + user | Classic scopes (`repo` = every private repo) |
| Tokens | `ghu_` user-to-server; optional expiry 8h + `ghr_` refresh 6 months | Often non-expiring `gho_` |
| Device flow | Supported if enabled in app settings; **no client secret** | Supported; no client secret |
| Scopes | None (permissions on the app) | Requested at authorize time |
| Later PRs / repos | Add permissions; user re-authorizes | Jump to `repo` for everything |

GitHub documents GitHub Apps as the current integration. This program asks for **identity only** (Metadata / `GET /user`). Later features add Contents / Pull requests on the same app.

### 3.2 Device flow vs authorization code + PKCE

RFC 8252 and current CLI guidance prefer **PKCE** when the user has a local browser (phishing-resistant; no user-typed device code). GitHub added PKCE (S256) for GitHub Apps in July 2025.

**GitHub’s web-flow token exchange still lists `client_secret` as required**, including when `code_verifier` is sent. A GTK binary cannot keep that secret. GitHub staff have said public-client token exchange without a secret is on the roadmap (SPA first, native later). It is **not** available now.

Device flow (RFC 8628):

1. `POST https://github.com/login/device/code` with `client_id` only.  
2. Show `user_code` (form `WDJB-MJHT`); open `https://github.com/login/device`.  
3. Poll `POST https://github.com/login/oauth/access_token` with `grant_type=urn:ietf:params:oauth:grant-type:device_code`.  
4. Refresh: `grant_type=refresh_token`. GitHub documents **`client_secret` required unless the user access token was generated using the device flow.**

GitHub’s own CLI/desktop guidance still names device flow for headless **and** desktop apps that cannot hold a secret.

**Locked:** device flow. PKCE/loopback is a follow-up **only if** GitHub drops the client-secret requirement. Do not bind a local TCP port in this program.

Device-flow phishing control (T2): **do not** open or display a `verification_uri` other than `https://github.com/login/device`. Treat a different URI as a protocol error (do not launch it).

### 3.3 HTTP stack

| Option | Verdict |
|--------|---------|
| **libsoup 3 + glib-networking (locked, S2)** | Distro TLS; GLib main loop; Debian `libsoup-3.0-0`. `soup3` crate aligned with gtk-rs 0.11 / glib 0.22. |
| reqwest + tokio | Extra runtime; easy to pull rustls (vendor TLS). |
| ureq + rustls | Vendor TLS. native-tls/OpenSSL is acceptable but not GNOME-native. |
| octocrab | Tokio + reqwest; far more API than sign-in. |

S1 talks to GitHub through a **`GitHubTransport` trait** (injectable). S2 implements it with soup3. Tests never need soup or a session bus.

### 3.4 Token store

| Option | Verdict |
|--------|---------|
| **libsecret (locked, S2)** | GNOME Secret Service / gnome-keyring. Matches the desktop. SECURITY rewrite: the app **may** write GitHub OAuth items under schema `io.github.gitmanager.GitManager`. |
| Git credential helper | Right for git HTTPS later; wrong as the only session store for `GET /user`. |
| GSettings / XDG file | Forbidden for tokens. |
| `gh` hosts.yml | Forbidden. |

One secret item, rotated as a whole:

| Field | Value |
|-------|--------|
| Schema | `io.github.gitmanager.GitManager` |
| Attributes | `service=github` · `host=github.com` · `kind=oauth` |
| Secret payload | JSON: `access_token`, `refresh_token` (optional), `access_expires_at`, `refresh_expires_at`, `login`, `token_type` |

GSettings `github-login`: public login or empty. Used to paint “Signed in as …” without unlocking the keyring and without a socket.

### 3.5 When network is allowed

| Event | Socket? |
|-------|---------|
| App start / open repo / Ctrl+O / FileMonitor | **No** |
| Sign in (device code + poll + `GET /user`) | **Yes**, explicit |
| GitHub action later (PR, etc.) finds expired access token | **Yes**, refresh then; if refresh fails, prompt Sign in |
| Sign out | **No** (local wipe) |
| Fetch / Push | Unchanged (`auth-git2`) |

---

## 4. Locked design

```text
Sign in
  → POST /login/device/code { client_id }
  → dialog: user_code + “Open GitHub” (UriLauncher, allowlisted URI only)
  → poll /login/oauth/access_token at `interval` (honor slow_down)
  → libsecret write + GSettings github-login
  → GET /user  (verify; toast login)
  → chrome: “Signed in as {login}” / Sign out

Sign out
  → delete libsecret item + clear github-login
  → chrome: Sign in with GitHub
```

**Chrome (S3):** primary-menu account section **above** Open Repository (visible with no repo open). Empty `client_id` hides the section. No HeaderBar avatar in this program.

**Dialog:** `AdwAlertDialog` (or `AdwDialog`): heading “Sign in with GitHub”; monospace `user_code`; buttons Open GitHub / Cancel. Polling starts after the device-code response. Cancel stops the poll (no token). Copy of the code is allowed (clipboard is the user_code, never the device_code or token).

**Client ID:** compile-time public string (meson option later). Tests use `Iv1.test`. Missing ID: no Sign in row.

**Permissions this program:** GitHub App **Repository** permissions all No. **Account:** Metadata (read) is mandatory on GitHub Apps. No email/contents/PRs yet.

**User-Agent:** `git-mgr/{version} (+io.github.gitmanager.GitManager)`. GitHub rejects empty UA.

**API:** `Accept: application/json` on OAuth endpoints; `Accept: application/vnd.github+json` and `X-GitHub-Api-Version` on `GET /user`.

**Module sketch (S1, names may shift):** `crates/app/src/github.rs` (or `github/`): transport trait, device-flow state machine, `GET /user` parse, memory `TokenStore`. Window wiring in S3 only.

---

## 5. GitHub App registration

Live sign-in (S3 manual) needs a registered GitHub App. **Not** a Domain A/B gate. S1–S2 use `Iv1.test` and mock HTTP.

Create at [github.com/settings/apps/new](https://github.com/settings/apps/new):

| Setting | Value |
|---------|--------|
| Name | Git Manager (must be unique on GitHub) |
| Homepage | Project URL or a placeholder the maintainer owns |
| Callback URL | `http://127.0.0.1/` (GitHub requires a URL; unused in device flow) |
| Expire user authorization tokens | **On** |
| Request user authorization during installation | Off |
| Enable Device Flow | **On** |
| Webhook | Inactive |
| Repository permissions | All No |
| Account permissions | Metadata: Read-only |
| Install | This account (dev) or Any account (later) |

Copy the **Client ID** (`Iv1.…`). Generate a client secret if the UI forces it — **do not** put it in git, meson, GSettings, or logs. Device flow does not send it.

S3 meson (when that phase is active): option `github-client-id`, empty default. Pass into the crate as `GIT_MANAGER_GITHUB_CLIENT_ID`. Packagers who omit it ship a build without Sign in.

---

## 6. Constraint map

| Fact | Implication for the OOO |
|------|-------------------------|
| SECURITY forbids app secret items **until rewritten** | No libsecret write before S2; S1 is memory store + protocol |
| No HTTP crate today | S1 injectable transport; S2 soup3 + meson `libsoup-3.0` + Depends |
| No serde today | S1 may add `serde` / `serde_json` for the few GitHub JSON objects |
| gtk 0.11 / glib 0.22 | soup3 / libsecret crates must match that glib |
| Vendor TLS forbidden | soup3 + glib-networking; not rustls |
| `cargo test` is not Domain A/B | Still required when a phase ships fixtures (qa-rules) |
| Python is Nautilus-only | Skip pylint/bandit for this program |
| Fetch/Push already use `auth-git2` | Do not route git remotes through this token |
| Empty client_id is valid | Hide Sign in; tests still run |

**Surfaces this program may touch**

| Surface | Paths |
|---------|--------|
| Protocol | `crates/app/src/github.rs` (S1; split dir only if needed) |
| HTTP | soup3 impl (S2); meson `dependency('libsoup-3.0')` |
| Secrets | libsecret crate (S2); meson `dependency('libsecret-1')` |
| Identity string | `settings.rs` + gschema `github-login` (S2) |
| UI | `window.rs` primary menu + dialog (S3) |
| Trust | `SECURITY.md` (S2) |
| Packaging | `packaging/debian/control` Depends `libsecret-1-0`, `libsoup-3.0-0` (S2) |
| L4 | CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` (S3) |
| Execution | `docs/WORKBOARD.md` · this annex |

### Allow / deny

| Phase | Allow | Deny |
|-------|--------|------|
| **S0** | This annex; workboard; plan/docs indexes; RULES map row; PLAN-CONCEPT §8 pointer; README Operator prompts | Product Rust; gschema; soup3/libsecret crates; CHANGELOG user-facing Sign in; SECURITY token sentences |
| **S1** | `github.rs` protocol + transport trait + memory store; `serde_json` if needed; tests T1–T8 | soup3; libsecret; window.rs Sign in; gschema; SECURITY rewrite; live github.com |
| **S2** | soup3 transport; libsecret store; gschema `github-login`; SECURITY; Debian/meson Depends; tests T9–T11 | Sign in dialog; primary-menu chrome; git remote auth; client_secret; `gh` |
| **S3** | Primary-menu Sign in / Sign out; device-flow dialog; `UriLauncher`; `GET /user` after success; L4 copy; tests T12–T14 | PKCE/loopback server; WebKit; PRs/clone; feeding token to `auth-git2`; silent refresh on open |

---

## 7. QA contracts

`cargo test` is **not** Domain A/B ([kit/RULES.md](../../../../kit/RULES.md) inventory). It **is** a product fixture check for this program. Helpers and their tests **ship in the same change set**. Do not invent `meson test`. Python gates: **skip**. Do not open `github.com` in tests. Do not write the developer’s default keyring in tests (memory store, or skip libsecret if no session bus). Do not assert live OAuth as Domain A/B.

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | Device-code JSON parse: `user_code`, `device_code`, `interval`, `expires_in`; missing field is error | S1 | unit |
| T2 | `verification_uri` allowed only as `https://github.com/login/device` (exact, no extra path/query). Any other URI is error and must not be opened | S1 | unit |
| T3 | Poll errors: `authorization_pending` continues; `slow_down` increases wait; `access_denied`, `expired_token`, `device_flow_disabled`, `incorrect_device_code` stop | S1 | unit |
| T4 | Poll success stores `access_token` and optional `refresh_token` / `expires_in`; fixture tokens are not logged | S1 | unit |
| T5 | `GET /user` 200 → `login`; 401 → session invalid | S1 | unit |
| T6 | Refresh grant returns a new access token; `bad_refresh_token` is error | S1 | unit |
| T7 | Memory `TokenStore`: save, load, delete | S1 | unit |
| T8 | Session/token types redact token bytes in `Debug` (no `ghu_` / `ghr_` in the format string) | S1 | unit |
| T9 | Libsecret attribute map is `service=github`, `host=github.com`, `kind=oauth` under schema `io.github.gitmanager.GitManager` | S2 | unit |
| T10 | `github-login` GSettings helper persists trimmed login and treats empty as signed out; never writes a token-shaped value (`ghu_`/`ghr_` refused) | S2 | unit |
| T11 | Soup3 transport is **not** used in T1–T8 (trait double only). Construction with empty client_id is allowed for compile tests | S2 | unit |
| T12 | Signed-out vs signed-in chrome helper: empty login → Sign in; non-empty → Sign out + “Signed in as {login}” | S3 | unit |
| T13 | Sign-out helper clears token store **and** `github-login` | S3 | unit |
| T14 | Dialog/open helper refuses a URI that fails T2 (no `UriLauncher` call) | S3 | unit |

Manual (not Domain A/B), after S3 with a real Client ID:

1. Sign in shows a `XXXX-XXXX` code; Open GitHub loads `https://github.com/login/device`.  
2. Completing the flow shows “Signed in as {login}”; `GET /user` matches.  
3. Restart the app: still signed in **without** a GitHub round-trip until a GitHub action.  
4. Sign out: menu returns to Sign in; keyring item gone.  
5. Fetch/Push still use `auth-git2` (unrelated to this session).  
6. Build with empty client_id: no Sign in row.

---

## 8. Master order of operations

```text
library-v2 complete        [archive `49ce8c8`]
        │
        ▼
S0 Register annex + analysis + QA contracts
   → board Optional annex points here; T1–T14 named
        │
        ▼
S1 Device-flow protocol (no GTK, no keyring, no soup)
   → T1–T8; injectable HTTP; memory store
        │
        ▼
S2 Persistence + distro HTTP + trust rewrite
   → T9–T11; libsecret; soup3; SECURITY; Debian Depends
        │
        ▼
S3 Sign in / Sign out chrome + live verify
   → T12–T14; dialog; GET /user once after token; L4
```

| Phase | Theme | Why this order | Exit criterion |
|-------|--------|----------------|----------------|
| **S0** | Plan | Named QA + locked OAuth choice before crates or SECURITY | Annex linked; S1 brief filled |
| **S1** | Protocol | State machine is testable without keyring, soup, or a Client ID | T1–T8; Domain B/A + `cargo test --all-targets` |
| **S2** | Trust | Must rewrite SECURITY before the first real secret write; HTTP/TLS must be distro | T9–T11; SECURITY matches; meson/Depends; gates |
| **S3** | UI | Dialog needs protocol + store; live GitHub is manual | T12–T14; menu; L4; gates |

Defer S2/S3 widget lists until that phase is `active`. S1 tracker: create `s1.md` when S1 work starts.

### Active phase brief

S0 is **`done`** (`82b050d`). S1 is **`done`** (`a7906bc`). S2 is **`done`** (`1c1559d`). S3 is **`done`** (`3f55aab`). Tracker: **[s3.md](./s3.md)**.

### S3

| Field | Value |
|-------|--------|
| **Current state** | Protocol, soup3, libsecret, `github-login` shipped. No Sign in menu. Empty compile-time client id. |
| **Issue** | G1–G3 need primary-menu Sign in / Sign out, a device-flow dialog, and one `GET /user` after the token. |
| **Fix** | Account section above Open Repository; `AdwAlertDialog` user_code + Open GitHub (`UriLauncher`, T2 allowlist); poll with GLib timeout; libsecret + `github-login` on success; meson `github-client-id` → `GIT_MANAGER_GITHUB_CLIENT_ID`; helpers T12–T14; L4 Sign in copy. |
| **Allow** | `window.rs` menu + dialog; `github.rs` chrome helpers; meson_options + `cargo.sh` env; CHANGELOG · README · PLAN-CONCEPT chrome · `git-mgr(1)`; SECURITY “later phase” → shipped Sign in; this annex |
| **Deny** | PKCE/loopback HTTP server; WebKit; PRs/clone; feeding token to `auth-git2`; silent refresh/`GET /user` on open; `client_secret`; `gh`; live github.com in unit tests; writing the developer keyring in tests |
| **Exit** | T12–T14; T1–T11 still green; empty client_id hides Sign in; L4; fmt + kit clippy; `cargo test --all-targets`; `cargo audit` |

### S2

| Field | Value |
|-------|--------|
| **Current state** | S1 protocol + memory store. SECURITY still forbids app secret items. No soup3. No `github-login` key. |
| **Issue** | G3 needs libsecret for tokens, distro HTTP/TLS, and a SECURITY rewrite in the same change set as the first secret write. |
| **Fix** | `Soup3Transport` (`GitHubTransport`); `LibsecretTokenStore` (`TokenStore`); gschema `github-login` + helpers that refuse `ghu_`/`ghr_`; meson/Debian Depends; SECURITY Accounts/Secrets/Network; tests T9–T11. |
| **Allow** | `github.rs` soup3/libsecret impls; `settings.rs` + gschema; meson; `packaging/debian/control`; SECURITY.md; PLAN-CONCEPT credential paragraph; CHANGELOG Security; this annex; workboard |
| **Deny** | `window.rs` Sign in dialog/menu; `client_secret`; `gh`; tokio/reqwest/octocrab/rustls; feeding token to `auth-git2`; live github.com in tests; writing the developer keyring in tests |
| **Exit** | T9–T11; T1–T8 still green; SECURITY matches; meson probes; Debian Depends; fmt + kit clippy; `cargo test --all-targets`; `cargo audit` |

### S1

| Field | Value |
|-------|--------|
| **Current state** | Shipped `a7906bc`. |
| **Issue** | — |
| **Fix** | Transport trait; parsers; memory store; T1–T8. |
| **Allow** | `github.rs`; serde_json |
| **Deny** | soup3; libsecret; window.rs; SECURITY |
| **Exit** | T1–T8 (done) |

---

## 9. Verification

Declared Domain B/A from inventory. Python: skip.

| Phase | Declared gates / checks |
|-------|-------------------------|
| **S0** | Author checklist; relative links; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` (T1–T8) |
| **S2** | Same Domain B/A + T9–T11; SECURITY author checklist; meson probes; Debian Depends |
| **S3** | Same Domain B/A + T12–T14; L4 author checklist |

Do not claim complete if a **declared** gate was skipped or failed.

---

## 10. Docs and CHANGELOG on ship

| Phase | L4 / CHANGELOG |
|-------|----------------|
| S0 | PLAN-CONCEPT §8 pointer only; no user-facing CHANGELOG list claim |
| S1 | No user-facing CHANGELOG (internal protocol) |
| S2 | SECURITY Accounts / Secrets / Network / Unacceptable patterns; PLAN-CONCEPT credential paragraph; packaging Depends |
| S3 | CHANGELOG + README + PLAN-CONCEPT chrome + `git-mgr(1)`: Sign in with GitHub |

---

## 11. Risks and rollback

| Risk | Mitigation |
|------|------------|
| GitHub still requires client_secret for PKCE | Device flow; revisit PKCE only after GitHub documents public-client token exchange |
| Device-flow phishing (fake verification URL) | T2 allowlist; never open a URI GitHub did not set to the official page |
| No Client ID from the maintainer | Empty id hides Sign in; S1–S2 still ship |
| Keyring missing / locked | Sign in fails with a toast; do not store the token in GSettings as fallback |
| Token in logs / toasts | T8; toast login only; never `device_code` |
| soup3 / libsecret glib mismatch | Pin crate versions to glib 0.22 in S2; Domain B on that commit |
| Scope creep into PRs/clone | Non-goals; later program |
| SECURITY drift | S2 same change set as first libsecret write |

Rollback: S1 is unused if S2/S3 never ship. S2 without S3 stores nothing the UI can create. S3 Sign in hide = empty client_id.

---

## 12. References

- [Generating a user access token for a GitHub App](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/generating-a-user-access-token-for-a-github-app) — web flow still requires `client_secret`; device flow does not.  
- [Refreshing user access tokens](https://docs.github.com/en/apps/creating-github-apps/authenticating-with-a-github-app/refreshing-user-access-tokens) — `client_secret` required **unless** the token came from device flow.  
- [PKCE support (GitHub Changelog, 2025-07-14)](https://github.blog/changelog/2025-07-14-pkce-support-for-oauth-and-github-app-authentication/) — PKCE exists; it does not remove the secret on exchange.  
- RFC 8628 Device Authorization Grant; RFC 8252 OAuth for Native Apps; RFC 7636 PKCE.  
- Product trust: [SECURITY.md](../../../../SECURITY.md). Fetch/Push: [modes-v2 M3](../modes-v2/m3.md).

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.2 | S2: soup3 + libsecret + github-login + SECURITY rewrite + T9–T11 (2026-09-05) |
| 1.0.1 | S1: device-flow protocol + T1–T8 (2026-09-05) |
| 1.0.0 | S0: analysis + locked GitHub App device flow + QA T1–T14 (2026-09-05) |
