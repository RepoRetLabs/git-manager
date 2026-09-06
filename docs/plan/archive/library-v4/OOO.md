---
title: "library-v4 — order of operations"
description: Owns QA contracts and the order of operations for a collapsed Ctrl+O GitHub group, deferred remotes, and listing private GitHub repos.
version: "1.0.1"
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
last_updated: "2026-09-06"
---

# library-v4 — order of operations

**Board:** [docs/WORKBOARD.md](../../../WORKBOARD.md)  
**Trust:** [SECURITY.md](../../../../SECURITY.md) — opening Ctrl+O still does not `GET /user/repos`; expanding the GitHub group is explicit.

library-v3 painted every uncloned GitHub row and opened every local worktree (`list_remotes`) when Ctrl+O opened. That lags keyboard movement. `GET /user/repos` omitted `visibility=all`, so GitHub App user tokens often returned only public repos.

## Contents

1. [Goals and non-goals](#1-goals-and-non-goals)
2. [QA contracts](#2-qa-contracts)
3. [Master order of operations](#3-master-order-of-operations)
4. [Verification](#4-verification)
5. [Document history](#document-history)

---

## 1. Goals and non-goals

| ID | Goal |
|----|------|
| G1 | Ctrl+O does not open git2 remotes until the GitHub group is expanded. |
| G2 | The GitHub group is one **collapsed** expander. Expanding it loads uncloned rows (and badges). If the cache is empty, that expand may `GET /user/repos` (`FirstEnter`). Opening the picker does not. |
| G3 | `GET /user/repos` asks for **all visibilities** (`visibility=all` + `affiliation=owner,collaborator,organization_member`). Private repos the token can see are listed. Do not send `type=` (422 with visibility). |

### Non-goals

| Item | Why |
|------|-----|
| Silent list on picker open | SECURITY |
| OAuth as clone creds | library-v3 |
| Removing the GitHub-pane list | Keep Refresh there |
| Unbounded pagination | Cap at 5 pages (500) |

### Invariants

```text
github_picker_open_uses_transport() == false.
github_list_repos_is_allowed(PickerOpen) == false.
github_list_repos_is_allowed(FirstEnter | UserRefresh) == true.
github_picker_group_starts_collapsed() == true.
github_picker_should_read_remotes(&[]) == false.
```

---

## 2. QA contracts

| ID | Contract | Phase | Kind |
|----|----------|-------|------|
| T1 | List URL includes `visibility=all` and `affiliation=owner`; does not include `type=` | S1 | unit |
| T2 | `github_picker_should_read_remotes` is false on an empty cache | S1 | unit |
| T3 | `github_list_repos_is_allowed(FirstEnter)` is true; `PickerOpen` is false; picker open uses no transport | S1 | unit |
| T4 | `github_picker_group_starts_collapsed()` is true | S1 | unit |
| T5 | Parse still accepts `private: true` rows | S1 | unit |
| T6 | SECURITY: expand may list; Ctrl+O open still does not | S1 | unit |

---

## 3. Master order of operations

```text
library-v3  GitHub in Ctrl+O (eager rows + remotes)   [archived]
        │
        ▼
S0 Register annex + QA T1–T6
        │
        ▼
S1 Expander + skip remotes + visibility=all
   → T1–T6; SECURITY; L4
```

### S1 brief

S1 is **`done`** this change set. Tracker: **[s1.md](./s1.md)**.

| Field | Value |
|-------|--------|
| **Current state** | Collapsed expander; remotes on expand; `visibility=all`. |
| **Issue** | Lag on open/move; private repos missing; 100 rows in the nav walk. |
| **Fix** | Collapsed expander; remotes and children on expand; `visibility=all` + affiliation; paginate up to 5×100. |
| **Allow** | `github.rs` URL/list allow; `window.rs` expander; tests T1–T6; CHANGELOG · README · PLAN-CONCEPT · `git-mgr(1)` · SECURITY; annex; workboard |
| **Deny** | Silent list on picker open; `type=` with visibility; live github.com in tests |
| **Exit** | T1–T6; fmt; kit clippy; `cargo test --all-targets`; `cargo audit` |

---

## 4. Verification

| Phase | Gates |
|-------|--------|
| **S0** | Author checklist; board Optional annex; no product Rust |
| **S1** | `cargo fmt --check`; kit clippy; `cargo audit`; `cargo test --all-targets` |

---

## Document history

| Version | Notes |
|---------|--------|
| 1.0.1 | S1: expander + skip remotes + visibility=all + T1–T6 (2026-09-06) |
| 1.0.0 | S0: expander / private-repos map + QA T1–T6 (2026-09-06) |
