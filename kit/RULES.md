---
title: Repository Maintenance Rules
description: "Filled git-manager hub: product authority map, Rust and Python inventory, tracked last_certification overlay (portable security.md gitignores the pair), fail-first testing cite, and kit baseline 2.15.0 vs published GitHub main 2.13.0. Domain modules stay under kit/rules/."
version: "2.7.232"
status: current
audience:
  - developers
  - analysts
  - security
doc_type: other
related:
  - ../README.md
  - ../CLI-GUIDE.md
  - ../docs/concept/PLAN-CONCEPT.md
  - UPGRADE.md
  - MARKDOWN-STANDARD.md
  - ../CHANGELOG.md
  - ../SECURITY.md
  - agents/HABITAT.md
  - rules/hygiene.md
  - rules/files.md
  - rules/code-density.md
  - rules/authoring-and-style.md
  - rules/architecture.md
  - rules/contracts.md
  - rules/security.md
  - rules/versioning-and-git.md
  - rules/verification-and-ops.md
  - rules/testing.md
  - rules/ai-docs-workspace.md
  - rules/workboard.md
  - rules/continuity.md
last_updated: "2026-12-19"
---

# Repository Maintenance Rules

Fundamental rules for maintaining a professional, auditable repository. This file is the **hub**: authority map, kit baseline, and Must / Must not. Domain detail lives in [rules/](./rules/). In this product repo the hub lives at **`kit/RULES.md`**.

**Related:** [README.md](../README.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · [PLAN-CONCEPT.md](../docs/concept/PLAN-CONCEPT.md) · [UPGRADE.md](./UPGRADE.md) · [MARKDOWN-STANDARD.md](./MARKDOWN-STANDARD.md) · [CHANGELOG.md](../CHANGELOG.md) · [HABITAT](./agents/HABITAT.md) · [rules/](./rules/) · file placement [files.md](./rules/files.md)

---

## Summary

**RULES.md** is the maintenance policy hub. Detailed contracts live in product guides (outside `kit/`) and in domain modules under [rules/](./rules/). When contracts change, update the **canonical** file in the same change set—see [rules/contracts.md](./rules/contracts.md).

Standards stay under **`kit/`**. Product code and project history stay **outside** `kit/` ([hygiene](./rules/hygiene.md)). Authoring shape: [MARKDOWN-STANDARD.md](./MARKDOWN-STANDARD.md). Filled-map pattern: [examples/rust-library.md](./examples/rust-library.md) (Rust declared at P0).

| Field | Value |
|-------|--------|
| Interest | Native GNOME Git history viewer (commit list + syntax-highlighted preview) on Debian. |
| Primary OS | Linux (Debian 13) |
| Current surface | Rust declared (GTK 4 Git viewer). Python declared for the optional Nautilus extension only. |

**UI.** The interface is native per OS. GTK 4 + libadwaita is the Linux host on the shipped Debian binary, not the chrome for a later Windows or macOS build of these crates. Do not add a second Linux UI stack beside that host, and do not scaffold an empty foreign host before its payload is in progress. Boundaries: [architecture](./rules/architecture.md). Working map (not a second law): [core-host-architecture](../docs/research/core-host-architecture/README.md). Until a host move is itself a program, shipped Markdown text and Markdown GTK views stay in `src/markdown/<noun>.rs`.

| Must | Must not |
|------|----------|
| Update canonical docs with behavior changes ([contracts](./rules/contracts.md)) | Commit secrets, regenerable outputs, or real sensitive data |
| Maintain **project root** `CHANGELOG.md` (Keep a Changelog) | Ship version bumps or release-worthy changes without CHANGELOG |
| Keep standards under **`kit/`**; product outside | Flatten RULES/standards onto product root as default |
| Keep [Kit baseline](#kit-baseline) current after adopt/upgrade | Lose track of kit version after deleting SETUP |
| Use conventional commit messages that match staged files and name the staged change (not the completed objective); when AI assisted include `Assisted-by` / `Compliance` / `Instructed-by` ([versioning-and-git](./rules/versioning-and-git.md#commit-note-identity)) | Mix unrelated packages, omit AI disclosure when assisted, or invent a `Directed-by` trailer |
| Keep packages composable at the workflow layer ([architecture](./rules/architecture.md)) | Silently rename public APIs, CLI fields, or schema columns |
| Run **declared** Domain B style gates after product edits ([authoring-and-style](./rules/authoring-and-style.md): pylint / rustfmt+clippy / clang-format+clang-tidy **as inventory requires**) | Treat pylint, rustfmt, clippy, clang-format, or clang-tidy as a product runtime install for end users |
| When a coding agent is used: establish thin L0 habitat (`AGENTS.md`) and map it ([HABITAT](./agents/HABITAT.md)) | Invent host folder trees; paste `kit/rules/*` into `AGENTS.md` / `CLAUDE.md` |
| Fill [language surface inventory](#language-surface-inventory); run declared style + SAST before complete | Paste the full multi-language SAST table without inventory evidence |
| Verify before sharing contract or behavior changes ([verification-and-ops](./rules/verification-and-ops.md)) | Claim complete when a **declared** style or SAST gate was skipped or failed |
| A behaviour fix ships with a fail-first proof ([testing](./rules/testing.md)): the test failed without the fix and passed with it, and the failure is that assertion | Raise a timeout, sleep, retry, or mark a test flaky; ship an assert that still passes with the fix reverted |
| When `certification/` is maintained: regenerate the pair **before and after** compile from the build recipes; **track** `last_certification.json` / `.txt` (and `.pre.*`); gitignore only `certification/logs/`. Portable [security.md](./rules/security.md) gitignores the pair; this adopter tracks it ([certification/README.md](../certification/README.md)). | Gitignore the certificate pair; treat certification as a product launcher / install gate |
| Keep the root `README.md` on the [landing](./MARKDOWN-STANDARD.md#landing--root-readme-no-frontmatter) shape: **Overview** then **Operator prompts** (no frontmatter) | Put Overview/Operator prompts on package READMEs; paste `kit/rules/*` or upstream kit adopt fences into a product landing |
| Unique rules only; cite, don’t reprint; last citation remains; `doc_type` set stays ([density](./MARKDOWN-STANDARD.md#density-force-and-incorporation) · [contracts](./rules/contracts.md#incorporation)) | Delete the last citation of an owner; fork a second full statement of an owned rule |
| Fill authority map + verification from project interest at start | Leave contracts empty until “docs later” after behavior ships |
| Treat Agent Instruct packs as **views** over this hub + domain modules ([agents](./agents/README.md)) | Embed full persona bodies in this hub; invent a second RULES tree in packs |
| **When Agent Instruct is in use:** match the user task to **one primary** expert pack; follow [OPS](./agents/OPS.md) O3 before substantive work | Ignore active packs and improvise durable policy only in chat |
| **When Instruct is in use:** open pack expertise (`authority_paths` + references); co-update **canonical L4** docs/rules in the same change set ([contracts](./rules/contracts.md)) | Load all generated packs, or use remote URLs as overlays/law |
| **When Instruct is in use:** evolve agents (PLAN + [BUILD](./agents/BUILD.md)) when features, packages, surfaces, languages, or durable task classes appear | Leave packs stale after authority map / inventory / enablement change |
| Follow [Operator enforcement](#operator-enforcement) on every maintenance turn | Skip request verify, procedure check, or Progress Tracker when advancing repo work |
| Dynamically build and maintain root **`docs/`** AI workspace when research/plan/build context is needed ([ai-docs-workspace](./rules/ai-docs-workspace.md)) | Put project research under `kit/`; use `docs/` as dual home for public contracts; abandon stale critical plans without status |
| Track **multi-phase** work on `docs/WORKBOARD.md` ([workboard](./rules/workboard.md)) | Start multi-phase work only in chat or unlinked folders; paste live phase tables into PLAN.md |
| Prefer surgical edits when a [continuity](./rules/continuity.md) overlay is in use | Full-file rewrite of a named protected surface without an explicit restore ask |
| Keep product trust in [SECURITY.md](../SECURITY.md) (privacy, credentials, v1 local-only; Restore is confirmed) | Store credentials in the app; silent Git network; execute repo hooks to render history |
| A sensitive external file is a sealed module: one narrow read interface, and every other access denied at compile time ([testing](./rules/testing.md#sealed-module)) | Leave a second route to that file that still compiles |
| Each route to a protected file has its own named write test and a genuine fail-first ([testing](./rules/testing.md#per-route-write-tests)) | Bundle those routes into one assertion, so one bypass hides behind the others |

**First adopt complete** (SETUP deleted). **Later kit upgrades:** [UPGRADE.md](./UPGRADE.md) (durable). **Agent Instruct:** dormant files under [agents/](./agents/) — **not enabled** (no root `PLAN.md` Agent models; no generated packs). **Operator checklist:** [Operator enforcement](#operator-enforcement). **AI workspace / workboard:** scaffold when needed ([ai-docs-workspace](./rules/ai-docs-workspace.md) · [workboard](./rules/workboard.md)).

---

## Operator enforcement

Standing checklist for AI and humans **maintaining this repository**. Domain detail stays in linked modules—do **not** treat this list as a second RULES tree or paste full persona bodies here.

| # | Must | Detail / owner |
|---|------|----------------|
| 1 | **Verify the user request** and comply with this hub + domain modules | Open the [authority map](#authority-map); do not invent policy outside L4 |
| 2 | **Validate the procedure** before execution | When Instruct: [OPS O3](./agents/OPS.md). Always: declared gates and completion ([verification-and-ops](./rules/verification-and-ops.md)) |
| 3 | **Apply the appropriate Agent / Persona** for the task | When Instruct is in use: one primary expert pack ([OPS](./agents/OPS.md), [When Instruct is in use](#when-agent-instruct-is-in-use)). Bare adopt: this hub + domain modules only |
| 4 | **Plan + AI `docs/` workspace** when work is multi-step, research, or durable | Root `PLAN.md` for mission/Agent models (not a todo list) — **not present**. **Multi-phase:** register and update **[docs/WORKBOARD.md](../docs/WORKBOARD.md)** ([workboard](./rules/workboard.md)) before phase code. Concept: [PLAN-CONCEPT.md](../docs/concept/PLAN-CONCEPT.md). Skip for trivial single-step replies |
| 5 | **Git format + confirm complete** | Conventional commits match staged files and name the staged change ([commit-note identity](./rules/versioning-and-git.md#commit-note-identity)); when AI assisted, end the message with `Assisted-by` / `Compliance` / `Instructed-by` (dynamic `Instructed-by`: git `user.name` → ask+record → `User` — [AI disclosure](./rules/versioning-and-git.md#ai-assisted-commits-required-disclosure)); confirm L4 co-updates and declared gates before “done” ([completion rule](./rules/verification-and-ops.md#completion-rule)); promote durable findings from `docs/` to L4 when they become promises |
| 6 | **Progress Tracker** at the end of each reply that advances work | Ordered tasks with status; **commit SHA** for each completed task that was committed; `—` if not committed. Durable notes belong in `docs/`, not only the tracker |

### Progress Tracker (minimum shape)

End every reply that advances repository work with:

```markdown
### Progress Tracker
| # | Task | Status | Commit |
|---|------|--------|--------|
| 1 | … | done | `abc1234` |
| 2 | … | in progress | — |
```

| Field | Values / rule |
|-------|----------------|
| **Status** | `done` · `in progress` · `blocked` · `skipped` |
| **Commit** | Short or full SHA when that ordered task produced a git commit; otherwise `—` |
| Pure Q&A (no repo work) | One line is enough: `Progress: no repo changes` |

Do not invent commit SHAs. Do not require a commit for every tracker row.

---

## Contents

1. [Operator enforcement](#operator-enforcement)
2. [Authority map](#authority-map)
3. [Language surface inventory](#language-surface-inventory)
4. [Verification before ship](#verification-before-ship)
5. [Git recording (this repository)](#git-recording-this-repository)
6. [Domain modules](#domain-modules)
7. [When Agent Instruct is in use](#when-agent-instruct-is-in-use)
8. [Kit baseline](#kit-baseline)
9. [Upgrading the kit](#upgrading-the-kit)
10. [Document history](#document-history)

---

## Authority map

Update the **owner** document for a change. Cross-link; do not duplicate full contracts ([contracts.md](./rules/contracts.md)).

| Concern | Canonical source |
|---------|------------------|
| Repo purpose and quick start | Project root [README.md](../README.md) — **shape:** [landing](./MARKDOWN-STANDARD.md#landing--root-readme-no-frontmatter) (`Overview` + `Operator prompts`) |
| GUI / CLI verbs | Project root [CLI-GUIDE.md](../CLI-GUIDE.md) — invocation, tabs, keys; not the trust boundary |
| Man page | `data/git-mgr.1` — launch; GUI verbs in CLI-GUIDE |
| Kit upgrade / migration (durable) | [UPGRADE.md](./UPGRADE.md) — under `kit/` |
| Markdown structure, frontmatter / description identity (current-content summary), author checklist | [MARKDOWN-STANDARD.md](./MARKDOWN-STANDARD.md) · [templates/](./templates/) |
| Maintenance policy hub (this file) | **`kit/RULES.md`** ([RULES.md](./RULES.md)) |
| Contract policy (breaking changes, co-updates, cross-links) | [rules/contracts.md](./rules/contracts.md) |
| Root hygiene / packaging (`kit/` vs product) | [rules/hygiene.md](./rules/hygiene.md) |
| File placement / creation / naming | [rules/files.md](./rules/files.md) — create, category, path shape, directory index (forward-only; not Domain A/B) |
| Code density (diagnostic report) | [rules/code-density.md](./rules/code-density.md) — line budgets listed in a report; not a gate and not Domain A/B |
| Authoring + style gates | [rules/authoring-and-style.md](./rules/authoring-and-style.md) |
| Architecture boundaries | [rules/architecture.md](./rules/architecture.md) |
| Architecture concept | [docs/concept/PLAN-CONCEPT.md](../docs/concept/PLAN-CONCEPT.md) — shipped stack/layout; not CLI-GUIDE or SECURITY |
| Deferred branch sessions | [docs/concept/branch-sessions.md](../docs/concept/branch-sessions.md) — parked worktree-as-session design; not shipped |
| github-publish-v1 annex | [docs/plan/archive/github-publish-v1/](../docs/plan/archive/github-publish-v1/) — done; dynamic Push create-if-missing; express GitHub create |
| history-list-v1 annex | [docs/plan/archive/history-list-v1/](../docs/plan/archive/history-list-v1/) — done; windowed History rows, paged walk, View-all oid membership |
| stash-ui-v1 annex | [docs/plan/archive/stash-ui-v1/](../docs/plan/archive/stash-ui-v1/) — done; Stashed files list identity, one-file Unstash dialog, one-path apply |
| local-v1 annex | [docs/plan/archive/local-v1/](../docs/plan/archive/local-v1/) — done; discard, hunks, stash, soft undo, Files Versions |
| Security / trust boundary | Project root [SECURITY.md](../SECURITY.md) — privacy-first; no app credential store; v1 local-only; Restore is confirmed |
| GNOME application wrapper (retired) | [docs/gnome-app-wrapper/README.md](../docs/gnome-app-wrapper/README.md) — pointer; `tree/` removed; **not** live product code |
| Product binary crate | `src/` — crate `git-manager`; CLI binary `git-mgr` |
| Background jobs | `src/host/linux/common/jobs/mod.rs` — keyed jobs. One job per key cancels the older one and bumps its generation. Several jobs may share one generation; a newer generation cancels that key. Dropping the handle cancels that job. A stale result is not delivered. The result arrives on the GTK main thread, on the same 16 ms poll as before. Sync tracking's compare and its quiet probe use one job per key. PDF draws and PDF reads use a generation they choose. Apply and undo stay on their own worker |
| Repository panel view | `src/github/panel.rs` — GTK-free facts to the shared button, Open Link line, and progress |
| Repository sync facts | `src/app/window/repo_facts.rs` — one classify and one archive offer |
| Repository panel chrome | `src/app/window/repo_panel.rs` — builder, painter, and click dispatcher. The target is a path or a slug |
| Card open links | `src/app/window/card_open_links.rs` — Open Link line: GitHub and Local Folder. A missing link stays dimmed. Local Folder opens the folder |
| Card menu gate | `src/app/window/card_menu_gate.rs` — when Open and the menu show, and when Archive & Close may run |
| Show in Files | `src/app/window/files_reveal.rs` — reveal a repository or an archive in its parent folder |
| Pull then push | `src/app/window/sync_chain.rs` — one click pulls, then pushes that repository, and stops on conflicts or changes. A plain Pull never pushes |
| Repository Center row status | `src/app/window/center_row_status.rs` — work state on each Center row, from saved facts or a local read, off the UI thread |
| Repository delete | `src/app/window/repo_delete.rs` — Delete Repository… from the card ⋯ menu: copies check, typed name, system trash. Never GitHub |
| Repository archive popover | `src/app/window/archive_popover.rs` — the card archive icon's own popover: status line, then Auto-update on its own row, archive, close, open. Not in the ⋯ menu |
| Repository name search | `src/library/name_search.rs` — case-insensitive ranking. Every word must match. Contiguous matches rank first |
| Repository Center search | `src/app/window/center_search.rs` — header search, row scores, and Archived matches while a query is typed. The search stays inactive on Archived Repositories |
| Repository Center keys | `src/app/window/center_keys.rs` — Enter opens or clones the highlighted row, footer opens Archived Repositories, Ctrl+Enter runs the card button, list ends stop. On Archived Repositories, arrows move that list and Enter follows Restore or Open |
| Clone and Open | `src/app/window/clone_open.rs` — open-after flag from the Center clone entry to the finish; opens only when that row is still selected |
| Clone from GitHub panel, URL parser, queue, and batch runner | `src/app/window/clone_panel.rs`, `src/library/clone_url.rs`, `src/library/clone_queue.rs`, `src/library/clone_batch.rs`, `src/git/resolve.rs` — `Ctrl+D` and the Repository Center header/sidebar **Clone** button; public `https://github.com/owner/repo` validation, collision `-2`/`-3` suffixing, serial FIFO queue shared with catalog and archive clones, **Detach from GitHub Source** confirm, and **Restore Link**. The clone bar covers the download, then resolving, then checkout. Cancel stops checkout |
| Clone identity, source-managed updates, commit/push guards, and ordinary staged-overlap chooser | `src/worktree/clone_record.rs`, `src/worktree/clone_refresh.rs`, `src/worktree/push_guard.rs`, `src/git/source_update.rs`, `src/git/staged_set.rs`, `src/git/staged_choice.rs`, `src/app/window/staged_chooser.rs` — private `.git/git-manager/clone.json`, no automatic metadata commits, legacy-record fallback, linked commit/Push refusal, detached source-update refusal, confirmed source replacement with recovery preservation and retained Local only files; staged chooser remains for ordinary repositories. Behavior: [CLI-GUIDE](../CLI-GUIDE.md#source-managed-clones); trust: [SECURITY](../SECURITY.md#source-managed-replacement) |
| clone-v1 annex | [docs/plan/archive/clone-v1/](../docs/plan/archive/clone-v1/) — done; public URL clone dialog & FIFO queue, `.git-mgr/data/clone.json`, linked-clone push guard, Detach/Restore Link, Pull refresh & staged-overlap chooser, and `Clone from GitHub` sidebar group |
| Repository Center panel | `src/app/window/center_panel.rs` — Center facts from the catalog-check cache, then the shared painter |
| Worktree file tree | `src/worktree/workdir.rs` — jailed list/create/delete/copy for the Files tab (omits `.git` and `.git-mgr`). Right-click Expand and Collapse show only on a folder that has children. Expand opens that folder and the folders directly inside it, and each of those is watched. A folder already opened further down stays open, including when a folder in between was closed with the arrow. Collapse closes that folder and everything under it, and those watches stop. A file, an empty folder, and empty space do not show those items |
| Changes list | `src/app/window/files_changes.rs` — Git status for the open repository is read off the main thread. While the window is focused that read is about every 2 seconds, and about every 5 seconds when it is not. A minimised or hidden window pauses it. A file watch uses that same read, one at a time, and a read waits while that repository is busy with a git operation. The list is redrawn only when the status fingerprint changes, so the selection and the scroll stay. A long Unstaged, Staged, or Conflicts list keeps every path and draws only the rows on screen, plus a short margin. Switching to GitHub leaves that scroll where it was, so a row does not slide under Repository Management. Each Unstaged or Staged row shows added and removed lines from a background diff, in a monospace face, with a / between them, lined up on the right. Unstaged is measured against the staged copy, and Staged against the last commit. The title bar, to the right of Local branches, shows one total of the worktree against the last commit in that same face. A line staged and then edited again is counted once. A binary file adds nothing. When there is nothing to count, that control stays and reads Clean. The total, All changes, the preview, and Copy leave out `.git-mgr`. Unstaged and Staged still count `.git-mgr/data`. `src/app/window/branch_review.rs` opens on hover wash and click as one fixed-width panel. The total matches the Local branches button height and stays unfilled until hover. The first line reads Last commit:, then the date. The short id copies the full commit id, the same way History does. Choosing that date or subject opens History on that commit and shows its message. All changes is the only list, newest edit first, and the added and removed figures share one right edge. A long path is cut off, and hovering it shows the full name. Each file shows its icon. Choosing a path opens it on GitHub with Show line changes on. A file that is also staged opens on Unstaged. Choosing All changes fills the preview in one scroll. A heading collapses that file's changed lines, and choosing the path opens the file on GitHub with Show line changes on. The rows use the standard button height. Copy places that full diff on the clipboard. Conflicts left out of the total stay out of the list, the preview, and the paste. Opening it does not open a socket. The GitHub Before bar and Versions show that file's removed lines in red. Added lines sit on After in green, just left of Edit or Close. Those figures match that file's summary, including a long file. A binary file shows no number. Edit, stage, unstage, discard, and stash show while the pointer is on that row. That fingerprint includes each modified, added, or untracked file's time and size, read on the status worker, so editing that file again refreshes the open diff. Focusing the window reads again immediately |
| Gitignore rules | `src/worktree/ignore.rs` — Git's ignore rules for a worktree path. Global excludes, then a different excludes file from `git config` when git is on PATH, then `info/exclude` in the common git directory, then nested `.gitignore` files. The last match wins. An excluded directory stays excluded underneath. Files dimming uses `IgnoreSet`: tracked files and folders stay normal, and `.git-mgr` stays undimmed. A gitignore, the global ignore file's folder, exclude, git config, or the index drops the affected rules, clears the cache, rebuilds, and refreshes the file list. Paths that change in one moment all apply. A config change that points the global ignore file at another folder moves that watch. The index matches that repository's git directory. Config matches that directory or the common git directory, so a linked worktree follows the shared config. The extra excludes path is read on a worker when the repository opens and when git config changes, then cached. The file list does not wait on that command. Files watches each open folder, and always watches the repository root, the git directory (including the common git directory), and the global excludes file. Inside `.git-mgr`, the watch follows `data/` and skips the rest. Collapsing a folder stops its watch until that folder is opened again. [`IgnoreRules::deciding_rule`](../src/worktree/ignore.rs) names the pattern that decided a path, including a negation |
| Tracking sync plan | `src/worktree/tracking_sync.rs` — Compares the index with those ignore rules and lists tracked files a rule covers and untracked files no rule covers. The compare itself writes nothing. `.git-mgr` and gitlinks are never candidates, and files inside a gitlink are not listed. A symlink is one file and is not followed. When `core.ignorecase` is set, paths that differ only by ASCII case are one path. Each row names the deciding rule: a `.gitignore` line, `info/exclude`, or `global`. A git attributes `filter=lfs` pattern is marked on the row. `src/host/linux/common/worktree/gitignore_sync.rs` shows **Sync tracking** while the open file is named `.gitignore`, runs that compare on a worker, and a second click stops it. Comparing and its spinner wait until that compare is still going, so a fast one stays on Sync tracking. That compare and the quiet probe share `src/host/linux/common/jobs/mod.rs`: a new run cancels the older one, and a late result is ignored. The button is off while that repository is busy. Opening that file, saving it, or an index change reported by the live status tick starts one background compare. Pending stop or start rows add the suggested action and a count tooltip. Apply or an empty plan removes it. Closing the file stops the compare. `src/git/status.rs` `apply_tracking_sync_checked` removes the chosen paths from the index and stages the others in one write. It refuses `.git-mgr` and anything inside it, and that request writes nothing. A lock writes nothing. Apply takes the index lock before it writes and checks the saved stamp again while that lock is held. Cache-tree and resolve-undo stay on Apply and Undo. The untracked cache and the fsmonitor extension are dropped, and a split index is left unchanged. `undo_tracking_sync` locks the index, checks the saved stamp again, and puts those rows back only when the stamp still matches. The stamp is the index checksum, or a hash of the whole file when that checksum is empty. Apply saves the stamp from the bytes it wrote. Undo writes nothing if the lock is held, the index changed, or the undo is for a different repository. If the index changed since the compare, Apply is skipped and the compare runs again. `src/worktree/review_model.rs` builds both sets and `src/host/linux/common/worktree/tracking_review.rs` lists them before that write, side by side, in a fixed-size review. Cancel and Apply sit on the bottom padding. The file lists keep their height and sit just above those buttons. Each list shows whole rows inside its own scroller. Stop tracking starts checked. Start tracking starts unchecked. Select all skips secrets, keys, certificates, files over 10 MB, build paths, and LFS adds. A personal rule starts unchecked and says only this machine ignores it. A row shows the file name and its parent folder, or the repository root. Lists show 500 rows and count the rest. The description is not selected. Apply is focused when it can run, and Enter runs it then. Apply toasts the counts with Undo. Nothing is committed. An empty compare says tracking already matches, and an empty list says there is nothing to change |
| Worktree `.git-mgr` directory | `src/worktree/mgr.rs` (reserved name); GitHub About cache `src/github/cache.rs`; continuity [git-mgr-dir.md](../docs/project_build/git-mgr-dir.md) |
| Files single-pane file | `src/host/linux/common/worktree/editor.rs` — Files tab file surface. `show_work_page` shows the work page. GTK-free dirty, leave, and pin rules stay in `src/worktree/policy.rs` and `src/worktree/pins.rs` |
| Preview safety | `src/preview/safety.rs` — scheme checks, the repo jail, and SVG external-ref checks live here and stay re-exported from `media.rs`. Opening a URI or a jailed file is `src/host/linux/common/preview/launch.rs` after those checks. A Markdown link outside the repository opens only after the review, and that Open call comes through the launcher. A raster file past its cap opens from the launcher after the jail check. GitHub sign-in, GitHub home, Repository Center, Local Folder, and Show in Files still open on their own |
| Preview registry | `src/preview/registry.rs` — one table for raster, SVG, PDF, read-only Markdown, text, and a binary fallback. Extension picks the decoder. Header bytes that name a different kind refuse it, and magic alone never selects one. Files, History, and the Markdown preview mount, resize, refresh, and close through one host. The editor keeps editing, undo, and scroll. Each row names its byte cap. A raster past that cap mounts the too-large page. The binary row matches nothing and mounts only as the fallback. A row can say it draws both sides; none do yet |
| Text preview | `src/preview/previewers/text.rs` — read-only text. The source view, editing, undo, and scroll stay in the editor. A media file name is not treated as text, including when the header disagrees. A zero byte is not text |
| Markdown preview row | `src/preview/previewers/markdown.rs` is the row. `src/worktree/md_preview.rs` paints it with the shared byte cap. A raster paints only when its header fits |
| Binary fallback | `src/preview/previewers/binary.rs` — the page when nothing else matches. It matches nothing, so a header that disagrees with the name does not become this page |
| Empty status copy | `src/app/window/preview_host.rs` — `set_empty_copy` writes an empty page's title and body. `show_media_page` shows the media page |
| Files empty copy | `src/host/linux/common/ui/files_tree.rs` — `tree_empty_copy` is the Files empty title and body. Callers and the editor's first page use it |
| History empty copy | `src/app/window/sidebar.rs` — `history_empty_copy` is the History empty title and body. The preview's first page uses it |
| Commit tab entry | `src/app/window/open_followup.rs` — `show_commit_tab`, `leave_center_and_account`, and `show_conflicts_tab` |
| Files tab hold | `src/host/linux/common/ui/files_tree.rs` — `hold_dirty_files_tab` keeps Files selected while an unsaved edit asks to leave |
| Version chrome clear | `src/host/linux/common/ui/files_tree.rs` — `clear_version_chrome` leaves Versions when GitHub or History is shown |
| Binary preview message | `src/preview/previewers/binary.rs` — `binary_message` builds the binary sentence from the display path. Every caller uses it |
| Binary page | `mount_binary` on the editor and the preview host. That call shows the binary page. Callers do not switch to it themselves |
| Markdown link review | `src/worktree/md_link_review.rs` — Copy stays in the app. Open goes through preview safety. A script or file link is copy-only. A link inside the repository still opens here |
| Raster preview | `src/preview/previewers/raster.rs` — jpg, png, and bmp pixels decode on the shared job runner, one job per preview slot. Switching files cancels the older decode. A file past the byte or pixel cap shows the too-large page, and Open externally goes through the preview launcher after the jail check |
| SVG preview | `src/preview/svg_raster.rs` rasterizes with resvg. `src/host/linux/common/preview/svg.rs` is the `SvgPreviewer` mount, one job per preview slot. External references are refused before parse and are not fetched. The long edge stays within 4096 pixels. Switching files cancels the older raster. Closing the preview frees it while that raster is still running |
| PDF preview | `src/preview/previewers/pdf.rs` — PDF state for one open file. The sharp draw, the open measure, and link review live here. Each draw is a keyed job. The generation is the zoom. A newer zoom drops the older draw, and switching files cancels it. Page size and link reads use another key, so a zoom does not cancel them. A corrupt file still falls back to the binary page. A link still opens only through the preview launcher. Fit, Fill, and the zoom chrome stay on the media page |
| Link review | `src/preview/link_review.rs`. Theme monospace font. Whole-line scroll. Visible scrollbar. No own background. Theme colours. `focus_dialog_start` is the one starting-focus helper |
| Link review | Host, address, warnings. Copy stays in the app. Open is separate. Script/file links have Copy only |
| Media page | `src/preview/media_view.rs` — image and PDF Fit, Fill, and a zoom menu (Automatic on a PDF, Fit Width, Fit Page, and preset sizes). Zoom in and out use fixed steps from 25% to 800%. A PDF opens in Automatic. 100% is actual size. Leaving fullscreen or resizing the window refits Automatic, Fit Width, and Fit Page right away. A mouse double-click chooses Fit Width on a PDF and toggles 100% and Fit on an image. A touchscreen double-tap zooms in one step and returns to fit at 800%. Pinch and stacked PDF scroll stay here. After zoom or scroll settles, a keyed pdf-sharp job redraws the visible pages into a sharp-texture cache. A newer zoom drops the older draw, and switching files cancels it. When a full redraw would pass the pixel cap, the visible part is a sharp tile over the low-resolution page. Opening a PDF asks that worker once for the page count and every page size, and does not parse the file on the window. When that measure fails, the file is shown as binary and is not shown as text. Page sizes for that tile come from the worker, or from sizes it already stored. A size read that returns nothing can be tried a few more times, then it is left alone. Scrolling right after a zoom keeps the place you moved to. A sharp tile does not move the scroll position or change a known page size. The open file keeps one `Arc` of its PDF bytes. PDF link rectangles are parsed on that worker and are not clickable until the parse arrives. The review shows the full address, and a long one keeps its scrollbar visible. Nothing opens until you choose Open. A web link opens only with a host, no text before @, and no hidden or control characters in the address that would open. The warning still names the real host. A mail link opens only for to, cc, bcc, subject, and body. Tab leaves after the last link, and Shift+Tab leaves before the first. Escape returns to that link. An internal page link jumps. A link with no page is copy-only, as are file, script, and unknown links. A link parse that returns nothing can be tried a few more times, then it is left alone. Annotations stay drawn. A header gear sets the automatic size: fit the width, fit the page, or a cap at 100%, 125%, 150%, or 200%. The default is 100%. Versions stays visible and does nothing while a PDF is open |
| Split scroll formula | `src/markdown/scroll.rs` — GTK-free heading-span map, re-exported from `src/worktree/scroll_sync.rs`. `src/worktree/scroll_gate.rs` is the Editor coalesce |
| Split scroll apply | `src/host/linux/common/worktree/editor_scroll.rs` · `preview_scroll.rs` — SourceView / Preview ALIGN apply |
| Markdown Index | `src/worktree/md_index.rs` — heading list on the Files work page (not the tree) |
| Tools terminal | `src/host/linux/common/tools/terminal.rs` — user-initiated VTE PTY (`vte4` 0.10) |
| Keyboard focus | `src/app/window/sidebar.rs` — one focus-area list and one text-field check |
| Overlay slide | `src/host/linux/common/tools/slide.rs` — shared clip/translate layout, span-row remainder, clamped spring |
| Commit-walk fixture | `src/git/mod.rs` (`#[cfg(test)]`) — temp git2 repo; phase smoke, not Domain A/B |
| Worktree discard leaf | `src/git/discard.rs` — unstaged worktree restore from the index (no index write) |
| File restore leaf | `src/git/file_restore.rs` — copy blob at commit onto jailed worktree (unstaged) |
| Hunk leaf | `src/git/hunk.rs` — git2 hunk list; stage, unstage, and discard one hunk |
| Stash leaf | `src/git/stash.rs` — git2 stash save (staged paths only), list, pop, drop, one-path unstash, and many-path save as one stash |
| Reset leaf | `src/git/reset.rs` — soft undo last unpublished commit (preview includes subject and comment; overlapping uncommitted paths are stashed) |
| Meson / data / build helpers | `meson.build` · `data/` · `src/build/` |
| Vendored hayro | `src/build/vendor/` — hayro 0.7.1 plus `render_region` (`hayro.patch`). Registry `hayro-interpret` and `hayro-syntax` stay. `cargo audit` does not cover this copy ([vendor README](../src/build/vendor/README.md)) |
| Cargo libgit2 policy | `.cargo/config.toml` — `LIBGIT2_NO_VENDOR=1` (distro libgit2; no vendored TLS) |
| Desktop / GSettings / metainfo / icons | `data/io.github.gitmanager.GitManager.*` (desktop, gschema, metainfo); icon files under `data/icons/Adwaita/` (Meson installs them into hicolor) |
| Debian packaging skeleton | [packaging/linux/debian/deb13/](../packaging/linux/debian/deb13/) — thin vendor `.deb` files; P5 polish; optional `git-manager-nautilus` |
| Nautilus Files extension | `src/nautilus/` — optional package `git-manager-nautilus`; core `.deb` Suggests only (no Depends `nautilus`) |
| Debian application packaging map (resource, not L4) | [docs/resources/debian-application-policy.md](../docs/resources/debian-application-policy.md) |
| Debian OS / FHS / archive map (resource, not L4) | [docs/resources/debian-os-policy.md](../docs/resources/debian-os-policy.md) |
| Security, inventory, SAST, certification | [rules/security.md](./rules/security.md) |
| Versioning, CHANGELOG rules, git | [rules/versioning-and-git.md](./rules/versioning-and-git.md) |
| Git recording (this repo) | [Git recording](#git-recording-this-repository) — default branch, identity, remotes; commit law stays in [versioning-and-git](./rules/versioning-and-git.md) |
| Verification, completion, checklist | [rules/verification-and-ops.md](./rules/verification-and-ops.md) |
| Testing gates | [rules/testing.md](./rules/testing.md) — fail-first proof, sealed module, and per-route write tests; policy, not Domain A/B |
| Test practice (as-built) | [docs/project_build/testing.md](../docs/project_build/testing.md) — settle helpers and isolated runs; not L4 law |
| Project history (**required**) | Project root [CHANGELOG.md](../CHANGELOG.md) |
| Kit version history (upstream) | [CHANGELOG.md](./CHANGELOG.md) under `## repo-kit` |
| Standards kit baseline | [Kit baseline](#kit-baseline) in this file (version + source) |
| Filled authority-map examples (kit reference) | [examples/](./examples/) |
| License | Root [LICENSE](../LICENSE) (GPL-3.0-or-later) |
| Language surface inventory | [Language surface inventory](#language-surface-inventory) (policy: [security.md](./rules/security.md#language-surface-inventory)) |
| Language style configs | Repo-root [rustfmt.toml](../rustfmt.toml) + [clippy.toml](../clippy.toml) (copied from [kit/configs](./configs/); edition 2021). Python: [`.pylintrc`](../.pylintrc) (Debian 13 / 3.13) |
| Host always-on / L0 | Project root [AGENTS.md](../AGENTS.md) (thin pointer) — [agents/HABITAT.md](./agents/HABITAT.md). No extra host trees |
| Agent Instruct (framework, catalog, BUILD, runtime, OPS) | [agents/README.md](./agents/README.md) — files present; **Instruct not enabled** |
| Agent utilization (order of operations) | [agents/OPS.md](./agents/OPS.md) — required O3 only when Instruct is in use |
| Project agent control surface | Root `PLAN.md` (**Agent models**) — **omit** until Instruct is enabled ([PLAN-HOOK](./agents/PLAN-HOOK.md)) |
| Generated agent packs | [agents/generated/](./agents/generated/) — empty (`.gitkeep` only) |
| AI docs workspace policy | [rules/ai-docs-workspace.md](./rules/ai-docs-workspace.md) |
| AI docs workspace (index) | Project root [docs/README.md](../docs/README.md) |
| Curated AI resources | [docs/resources/README.md](../docs/resources/README.md) |
| Workboard / annex / archive policy | [rules/workboard.md](./rules/workboard.md) |
| Active multi-phase work / next phase | Project root [docs/WORKBOARD.md](../docs/WORKBOARD.md) — [workboard](./rules/workboard.md) |
| Plan archaeology | [docs/plan/archive/](../docs/plan/archive/) — shipped annexes; not L4 |
| Code continuity overlay | Portable policy [rules/continuity.md](./rules/continuity.md); filled overlay [docs/project_build/continuity.md](../docs/project_build/continuity.md) |
| Project build context (AI) | [docs/project_build/](../docs/project_build/) — as-built src map + continuity |
| Security / code-validation certificates | [certification/README.md](../certification/README.md) — pre/post compile pair **tracked** when recipes exist; fail logs under `certification/logs/` (gitignored) |

**Omitted until the surface exists:** `FILE-CATALOG.md`, GNOME application/OS policy packs, root `PLAN.md`. Do not compile anything under `docs/` as this product. Compile recipes that write the certificate pair exist (`src/build/certify.py`).

**Rule:** Adding, removing, or renaming intentional source files should update this map (or a catalog if the project maintains one) in the same change set.

---

## Language surface inventory

Policy owner: [security.md — Language surface inventory](./rules/security.md#language-surface-inventory). This table is the **on/off switch** for Domain B (style) and Domain A (SAST). Copy **only** rows for languages this repo ships.

| Surface | Domain B (validation) | Domain A (security) | Notes |
|---------|----------------------|---------------------|--------|
| **Rust** | `cargo fmt --check` + kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`) | `cargo audit` | GTK 4 + libadwaita + GtkSourceView 5 (`sourceview5` 0.11 `v5_16`) + VTE GTK4 (`vte4` 0.10 `v0_80`); crate `git-manager`, CLI `git-mgr`. Wrapper under `docs/` is **not** a declared surface. `certify.py` runs `cargo audit --no-fetch` (local `~/.cargo/advisory-db`; no RustSec git fetch). Exit 0; git2 unsound **warnings** still pass. |
| **Python** | `python3 -m pylint --rcfile=.pylintrc src/nautilus/git_manager_nautilus.py` (exit 0, score **10.00/10**) | `python3 -m bandit -r src/nautilus` | Optional Nautilus extension only. Runtime GI is Debian `python3-nautilus` (no pip deps row). `src/build/certify.py` is a helper, not this surface. |

Unused files under [configs/](./configs/) remain a dormant catalog. Do **not** declare `meson test` or `cargo test` as Domain A/B. No pip-audit row: the extension has no PyPI dependencies.

**Secrets:** not declared. `.gitignore` ignores `.env` and `certification/logs/`. Certificate files are tracked when recipes write them.

**Certification:** operator guide [certification/README.md](../certification/README.md). `src/build/certify.py` + `run-dev.sh` write the tracked pre/post pair.

---

## Verification before ship

Policy owner: [verification-and-ops.md](./rules/verification-and-ops.md#verification-before-ship). Project overlay — **declared** rows only. Primary OS for examples: **Linux (Debian 13)**.

| Change type | Minimum verification |
|-------------|----------------------|
| Docs only | [Author checklist](./MARKDOWN-STANDARD.md#author-checklist) (including [density](./MARKDOWN-STANDARD.md#density-force-and-incorporation)); relative links resolve; last citations of used owners remain |
| New navigable directory (intentional files) | Directory-index `README.md` (file → function) in the same change set ([files.md](./rules/files.md)); **forward-only** — missing historical indexes are not a failed gate; **not** Domain A/B |
| Kit adopt / baseline | [Kit baseline](#kit-baseline) filled; SETUP deleted; [UPGRADE.md](./UPGRADE.md) retained; root CHANGELOG notes kit 2.15.0 — **do not** paste kit release history |
| Multi-phase / workboard | Update [docs/WORKBOARD.md](../docs/WORKBOARD.md) in the **same change set**; do not paste live phase tables into PLAN-CONCEPT |
| New/removed source files | Authority map if listed paths change; this inventory if languages added/removed |
| Finding becomes public product promise | Promote to the L4 owner in this map ([contracts](./rules/contracts.md)); same change set |
| Git commit | Subject type matches staged files and names the staged change (not the completed objective); one logical surface; AI-assisted commits include `Assisted-by` / `Compliance` / `Instructed-by` with `Instructed-by` from `git config user.name` ([commit-note identity](./rules/versioning-and-git.md#commit-note-identity)) |
| Rust product code style | `cargo fmt --check` + kit clippy (`cargo clippy --all-targets -- -D clippy::correctness -D clippy::suspicious -D clippy::style -A clippy::complexity`) — [Rust style gate](./rules/authoring-and-style.md#rust-style-gate-rustfmt--clippy) |
| Python product code style | `python3 -m pylint --rcfile=.pylintrc src/nautilus/git_manager_nautilus.py` — [Python style gate](./rules/authoring-and-style.md#python-style-gate-pylint) |
| Security / SAST (Rust) | `cargo audit --no-fetch` (local advisory database; certify does not fetch RustSec) |
| Security / SAST (Python) | `python3 -m bandit -r src/nautilus` |
| Trust / privacy / Git credentials | [SECURITY.md](../SECURITY.md) still matches behavior; no app-side secret store; v1 remains local-only; Restore is confirmed |
| Formal certification | [certification/README.md](../certification/README.md): `src/build/certify.py` writes tracked `last_certification.pre.*` then `last_certification.*`; `OverallPass`; do not stage `certification/logs/`. |
| Behaviour fix | Fail-first proof ([testing](./rules/testing.md)): the test failed without the fix and passed with it; the failure is the assertion. Policy, not Domain A/B. Historical tests are not a failed complete |
| Public behavior (Rust) | `cargo test --all-targets` — **not** Domain A/B. A behaviour fix still needs the fail-first proof above |

Do **not** declare `meson test` or `cargo test` as Domain A/B. Do **not** add C/C++ style or SAST rows while that surface is absent. Wrapper under `docs/` is not a declared surface. `certify.py` remains a helper (not the Python product row).

---

## Git recording (this repository)

Policy owner: [versioning-and-git](./rules/versioning-and-git.md). This table is **this repo’s** recording. Do not reprint commit-message or trailer law here.

| Field | Value |
|-------|--------|
| Default branch | `main` |
| Author identity | Local `git config user.name` (`shainemeister`). Resolve `Instructed-by` from that value on every AI-assisted commit. |
| Remote | None. Optional when added ([remotes](./rules/versioning-and-git.md#remotes)). |
| Commit messages | Conventional Commits; subject names the staged change ([commit-note identity](./rules/versioning-and-git.md#commit-note-identity)); AI-assisted commits require `Assisted-by` / `Compliance` / `Instructed-by` ([disclosure](./rules/versioning-and-git.md#ai-assisted-commits-required-disclosure)). No `Directed-by`. New commits only; do not rewrite published history. |
| History | Root [CHANGELOG.md](../CHANGELOG.md). Do not rewrite published shared history. |

---

## Domain modules

| Module | Topic |
|--------|--------|
| [rules/hygiene.md](./rules/hygiene.md) | Packaging: standards under `kit/`; product outside; SETUP/UPGRADE lifecycle |
| [rules/files.md](./rules/files.md) | File creation, placement, naming; directory index; adopt-mode matrix |
| [rules/code-density.md](./rules/code-density.md) | Diagnostic line-count report; not a gate |
| [rules/authoring-and-style.md](./rules/authoring-and-style.md) | Docs rules; formatting; pylint; non-Python style |
| [rules/architecture.md](./rules/architecture.md) | Entry points, composition, runtime separation, dependencies |
| [rules/contracts.md](./rules/contracts.md) | What is a contract; co-updates; cross-reference policy |
| [rules/security.md](./rules/security.md) | Trust baseline; inventory; SAST; certification |
| [rules/versioning-and-git.md](./rules/versioning-and-git.md) | Version surfaces; CHANGELOG; commits; AI disclosure |
| [rules/verification-and-ops.md](./rules/verification-and-ops.md) | Verify table; completion; cadence; anti-patterns; checklist |
| [rules/testing.md](./rules/testing.md) | Fail-first proof, sealed module, and per-route write tests; policy, not Domain A/B |
| [rules/ai-docs-workspace.md](./rules/ai-docs-workspace.md) | Root `docs/` AI resource workspace (research, workboard, plan, project_build, resources) |
| [rules/workboard.md](./rules/workboard.md) | Multi-phase execution: single board, phase ship, annex archive, agent resume |
| [rules/continuity.md](./rules/continuity.md) | Optional surgical-edit overlay policy (no product paths in kit defaults) |

Adopters keep domain modules under **`kit/rules/`**. This repo does **not** fold modules into the hub.

### Optional habitat (not foldable)

| Path | Topic |
|------|--------|
| [agents/HABITAT.md](./agents/HABITAT.md) | L0 host discovery (`AGENTS.md` / aliases) — when a **coding agent** is used; not Instruct; not foldable into the hub |

### Optional Instruct (not foldable)

| Path | Topic |
|------|--------|
| [agents/](./agents/) | Agent Instruct — L3 **views** over this hub + `rules/*`; **not** a replacement for domain modules. Present, **not enabled** |
| [agents/OPS.md](./agents/OPS.md) | Utilization O3 when Instruct is in use |

**Do not fold** full Agent Instruct personas, templates, or generated packs into this hub. Keep **description + link only** in the [authority map](#authority-map). See [agents/README.md](./agents/README.md) · [When Agent Instruct is in use](#when-agent-instruct-is-in-use).

---

## When Agent Instruct is in use

**Bare adopt** (no PLAN Agent models, no Instruct packs) skips this section—use this hub and domain modules only.

This repository is a **bare adopt**. Enable Instruct later with root `PLAN.md` Agent models + [BUILD](./agents/BUILD.md) without re-running SETUP.

When Agent Instruct **is** adopted (PLAN **Agent models** present and/or tracked packs under `kit/agents/generated/`):

1. Follow **[agents/OPS.md](./agents/OPS.md)** order of operations (O3): detect → PLAN → L4 map → **match one primary expert pack** → expertise → act → **co-maintain** docs/rules → lifecycle BUILD if needed → verify.
2. Packs are **views** over this hub + `rules/*` + product contracts. On conflict, **L4 (this hub and domain modules) wins**.
3. Open pack `authority_paths` and curated **expertise** (in-repo + trusted external **citations** only). Remote URLs are never overlays or substitute law.
4. Co-update the **canonical** owner document for any behavior/contract change in the **same change set** ([contracts](./rules/contracts.md)).
5. When features, packages, public surfaces, languages, or durable task classes appear: update PLAN Agent models and re-run [BUILD](./agents/BUILD.md).
6. Do **not** claim complete if a **declared** Domain A/B gate or required pack verify item failed or was skipped ([verification-and-ops](./rules/verification-and-ops.md#completion-rule)).

Index: [agents/README.md](./agents/README.md). Matching detail: [agents/RUNTIME.md](./agents/RUNTIME.md).

---

## Kit baseline

After initiation, `SETUP.md` is gone. Projects still need a durable record of **which kit version** they adopted and **where upgrades come from**.

| Field | Value |
|-------|--------|
| Adopted kit version | `2.15.0` |
| Adopted on | `2026-10-16` |
| Kit source | https://github.com/shainemeister/repo-kit |

Published GitHub `main` as of 2026-09-18 is **2.13.0**. This tree keeps the in-tree **2.15.0** payload (`rules/testing.md` fail-first policy; `files.md` `src/` home). Unreleased on top of that baseline: `rules/testing.md` 1.1.0 (sealed module and per-route write tests), `rules/files.md` 1.1.1 (density is a report), and `rules/code-density.md` 1.0.0. Do not invent a second Kit source URL. Publishing this baseline is deferred (workboard `publish-kit-2.14.0`).

**Kit source** is always **https://github.com/shainemeister/repo-kit** for this standards kit (not a free-form alternate). Forks that deliberately diverge document their own source.

---

## Upgrading the kit

**Do not use SETUP after initiation.** Follow the durable guide:

→ **[UPGRADE.md](./UPGRADE.md)** — routine upgrade procedure, **1.x / root-layout → 2.x** migration (standards into `kit/`), merge options, and copy-paste AI prompts.

Short reminder: read Kit baseline in `kit/RULES.md` → open Kit source `kit/CHANGELOG.md` under `## repo-kit` → merge deltas into project `kit/` → preserve product paths and verification → update baseline + project root CHANGELOG note.

---

## Document history

| Version | Notes |
|---------|--------|
| 2.7.232 | The clone bar covers the download, then resolving, then checkout. Cancel stops checkout (2026-12-19) |
| 2.7.231 | A clean worktree keeps Clean beside Local branches (2026-12-19) |
| 2.7.230 | An open file uses the same added and removed counts as its summary (2026-12-08) |
| 2.7.229 | Removed lines sit on Before in red. Added lines sit on After in green, just left of Edit or Close (2026-12-08) |
| 2.7.228 | The GitHub Before/After bar and Versions show added and removed lines just left of Edit or Close (2026-12-08) |
| 2.7.227 | Each file in the title-bar panel shows its icon. Choosing a path opens that file on GitHub with Show line changes on (2026-12-08) |
| 2.7.226 | The title-bar review leaves out `.git-mgr`. Unstaged and Staged still count `.git-mgr/data` (2026-12-07) |
| 2.7.225 | The title-bar total matches the Local branches button height. The short id copies the full commit id. The date opens History (2026-12-07) |
| 2.7.224 | The title-bar panel is one fixed-width All changes list. Counts share one edge. A cut-off path shows its full name (2026-12-07) |
| 2.7.223 | The title-bar total opens the last commit, Copy, Recent changes, and All changes. A path opens on Files. All changes fills the preview (2026-12-07) |
| 2.7.222 | The title bar, to the right of Local branches, shows one worktree total against the last commit (2026-12-07) |
| 2.7.221 | Switching to GitHub leaves the changes list where it was (2026-12-07) |
| 2.7.220 | Line counts use a monospace face, a slash, and a shared right edge (2026-12-07) |
| 2.7.219 | Unstaged and Staged rows show added and removed lines from a background diff (2026-12-07) |
| 2.7.218 | A long Unstaged, Staged, or Conflicts list keeps every path and draws only the rows on screen, plus a short margin (2026-12-07) |
| 2.7.217 | Map source-managed replacement, preservation and linked/detached guards (2026-12-03) |
| 2.7.216 | Map private clone state and the linked Pull safeguards without automatic metadata commits (2026-11-22) |
| 2.7.215 | Debian 13 packaging is `packaging/linux/debian/deb13/` (2026-10-24) |
| 2.7.214 | Tools terminal and overlay slide live under `src/host/linux/common/tools/` (2026-10-24) |
| 2.7.213 | Files empty copy, tab hold, and version chrome clear live in `src/host/linux/common/ui/files_tree.rs` (2026-10-24) |
| 2.7.212 | The keyed job runner is `src/host/linux/common/jobs/mod.rs`. GSettings recents, desktop trash, and the identity cache directory are Linux host leaves (2026-10-24) |
| 2.7.211 | Files editor, scroll apply, excludes watch, and the tracking review dialog are Linux host leaves. Review lists and excludes rules stay in `src/worktree/` (2026-10-24) |
| 2.7.210 | Preview safety keeps the jail and SVG checks. The opener, the texture upload, and the SVG widget mount are Linux host leaves (2026-10-24) |
| 2.7.206 | Map the split scroll formula to `src/markdown/scroll.rs`; worktree `scroll_sync.rs` re-exports it (2026-10-20) |
| 2.7.205 | Baseline note names unreleased testing 1.1.0 and code-density 1.0.0 on top of adopted 2.15.0 (2026-10-19) |
| 2.7.204 | Map `rules/code-density.md` as a diagnostic report, not a gate (2026-10-18) |
| 2.7.203 | Cite fail-first testing gates (`rules/testing.md`); baseline 2.15.0. Policy, not Domain A/B (2026-10-16) |
| 2.7.202 | Map Clone from GitHub (`clone_panel.rs`, `clone_url.rs`, `clone_queue.rs`, `clone_batch.rs`), `.git-mgr/data/clone.json` (`clone_record.rs`, `clone_refresh.rs`, `push_guard.rs`), staged-overlap chooser (`staged_set.rs`, `staged_choice.rs`, `staged_chooser.rs`), and archived `clone-v1` annex (2026-10-14) |
| 2.7.201 | Link review again names the host, the address, and the warnings. Copy stays in the app. Open is separate. A script or file link has Copy only (2026-10-13) |
| 2.7.200 | The link review names the theme monospace font, whole-line scroll, visible scrollbar, no own background, and theme colours (2026-10-13) |
| 2.7.199 | Name `focus_dialog_start` as the one dialog starting-focus helper (2026-10-13) |
| 2.7.198 | Name the Markdown image cap, the media and work page switches, and the conflict-tab helpers (2026-10-12) |
| 2.7.197 | Name `tree_empty_copy`, `history_empty_copy`, and the tab-switch helpers (2026-10-12) |
| 2.7.196 | Sync tracking waits before Comparing, and the review keeps Cancel and Apply on the bottom padding with the lists just above them (2026-10-12) |
| 2.7.195 | Name the empty-page copy, the binary sentence, and the binary page switch (2026-10-12) |
| 2.7.194 | Name sidebar.rs as the one owner of the focus-area list and the text-field check (2026-10-12) |
| 2.7.193 | Map the text row, the read-only Markdown row, the binary fallback, and the Markdown link review (2026-10-12) |
| 2.7.192 | Map PDF draws on the keyed job runner. A newer zoom drops the older draw, and switching files cancels it (2026-10-12) |
| 2.7.191 | Map the PDF previewer. PDF state, the sharp worker, the measure, and link review live there. The worker body is unchanged (2026-10-12) |
| 2.7.190 | Map the SVG previewer. External references are refused before parse, and the long edge stays within 4096 pixels (2026-10-12) |
| 2.7.189 | Map the raster previewer. Pixels decode off the window, and a file past the cap opens through preview safety (2026-10-12) |
| 2.7.188 | Map the preview registry. One host mounts raster, SVG, PDF, and read-only Markdown (2026-10-12) |
| 2.7.187 | Map the shared background job. Sync tracking's compare and its quiet probe cancel and replace on one key (2026-10-12) |
| 2.7.186 | Map the shared link review. A Markdown link outside the repository opens only after that review, through preview safety (2026-10-12) |
| 2.7.185 | Map preview safety (`safety.rs`): scheme checks, the repo jail, SVG external-ref checks, and the preview opener (2026-10-12) |
| 2.7.184 | Sync tracking reads Sync tracking, Enter runs Apply when it can, and the accent stays visible when tracking is stale (2026-10-11) |
| 2.7.183 | The Sync tracking review is a fixed size and stays side by side, and each list shows whole rows (2026-10-11) |
| 2.7.182 | Sync tracking lists stay at least three rows tall in a short window, and the page scrolls. Closing the review stops it following a later resize (2026-10-11) |
| 2.7.181 | The Sync tracking review stays on screen when the window shrinks, and each list shows whole rows (2026-10-11) |
| 2.7.180 | The Sync tracking review stays on screen in a narrow window, with the header and buttons visible (2026-10-11) |
| 2.7.179 | Map the side-by-side Sync tracking review: parent folder, repository root, and an empty list (2026-10-11) |
| 2.7.178 | Map the Sync tracking accent when a background compare finds files to stop or start tracking (2026-10-11) |
| 2.7.177 | Map Sync tracking dropping the untracked cache and fsmonitor extension, and leaving a split index unchanged (2026-10-11) |
| 2.7.176 | Map the PDF header gear, its automatic size, and Versions staying inactive on a PDF (2026-10-11) |
| 2.7.175 | Map modified, added, and untracked file times on the status worker so a further edit refreshes the open diff (2026-10-11) |
| 2.7.174 | Map Apply taking the index lock first and keeping cache-tree and resolve-undo (2026-10-11) |
| 2.7.173 | Map a failed PDF open measure as the binary file message (2026-10-11) |
| 2.7.172 | Map a further edit of a modified file refreshing the open diff (2026-10-11) |
| 2.7.171 | Map a PDF in Automatic, Fit Width, or Fit Page refitting right away after leaving fullscreen or resizing the window (2026-10-11) |
| 2.7.170 | Map Sync tracking Undo under the index lock: the checksum stamp, an empty checksum, and a different repository (2026-10-11) |
| 2.7.169 | Map one open PDF measure for the page count and every page size, off the window (2026-10-11) |
| 2.7.168 | Map a background Changes status read: about 2 seconds while focused, about 5 seconds when not, paused while minimised or hidden, and a redraw only when the status fingerprint changes (2026-10-11) |
| 2.7.167 | Map PDF page sizes on the worker at open, and Expand keeping a folder already opened further down (2026-10-11) |
| 2.7.166 | Map Apply refusing `.git-mgr`, and Undo writing nothing when the index changed after Apply (2026-10-11) |
| 2.7.165 | Map the Sync tracking review: checked lists, warnings, the source of each rule, and toast Undo (2026-10-11) |
| 2.7.164 | Map Sync tracking on a `.gitignore` preview: the worker compare, the index write, and undo (2026-10-11) |
| 2.7.163 | Map the tracking sync plan (`tracking_sync.rs`): index versus ignore rules, with no index write (2026-10-11) |
| 2.7.162 | Map Files Expand and Collapse: one level of child folders, and Collapse drops that subtree's watches (2026-10-11) |
| 2.7.161 | Map Files watches to open folders, plus the repository root, the git directory, the global excludes file, and `.git-mgr/data` (2026-10-11) |
| 2.7.160 | Map a PDF web link with text before @ as copy-only. The warning still names the real host (2026-10-10) |
| 2.7.159 | Map a visible scrollbar on a long PDF link address (2026-10-10) |
| 2.7.158 | Map PDF link Open on the launched address, a capped link-parse retry, and a review that uses the popover background (2026-10-10) |
| 2.7.157 | Map a capped PDF page-size retry, and a scroll right after zoom that keeps its place (2026-10-10) |
| 2.7.156 | Map PDF link parsing on the sharp worker, and Open limited to a full web address or a plain mail link (2026-10-10) |
| 2.7.155 | Map a failed PDF page-size read as retryable, while a known page size stays unchanged (2026-10-10) |
| 2.7.154 | Map PDF link review on the media page: the full address is shown and nothing opens until Open (2026-10-10) |
| 2.7.153 | Map linked-worktree config matching and a cached excludes path read off the main thread (2026-10-10) |
| 2.7.152 | Map PDF page sizes from the sharp worker, and a tile that keeps the scroll position and a known page size (2026-10-10) |
| 2.7.151 | Map ignore watches that keep every path in one moment, follow a moved global ignore file, and match the repository's own git directory (2026-10-10) |
| 2.7.150 | Map an extra global excludes file when git's `core.excludesFile` differs (2026-10-10) |
| 2.7.149 | Map ignore watches: a gitignore, the global ignore folder, exclude, git config, or the index refreshes the Files snapshot (2026-10-10) |
| 2.7.148 | Map Files dimming on `IgnoreSet`: tracked folders stay normal and `.git-mgr` stays undimmed (2026-10-10) |
| 2.7.147 | Map the gitignore matcher (`ignore.rs`) (2026-10-10) |
| 2.7.146 | Map sharp PDF tiles on the media page when a full redraw would pass the pixel cap (2026-10-10) |
| 2.7.145 | Map the vendored hayro 0.7.1 copy and its `render_region` patch (2026-10-10) |
| 2.7.144 | Map fixed zoom steps and a touchscreen double-tap on the media page (2026-10-10) |
| 2.7.143 | Map the pdf-sharp worker and sharp-texture cache on the media page (2026-10-10) |
| 2.7.142 | Map a PDF double-click to Fit Width on the media page (2026-10-10) |
| 2.7.141 | Map PDF Automatic zoom and actual-size 100% on the media page (2026-10-10) |
| 2.7.140 | Map the media page zoom menu (`media_view.rs`) (2026-10-10) |
| 2.7.139 | Archived Repositories Enter follows Restore or Open (2026-10-10) |
| 2.7.138 | Map Center row status as work state on each Center row (2026-10-10) |
| 2.7.137 | Map repository name search (`name_search.rs`) and Repository Center search (`center_search.rs`) (2026-10-09) |
| 2.7.136 | Map the card menu gate (`card_menu_gate.rs`) and Show in Files (`files_reveal.rs`) (2026-10-09) |
| 2.7.135 | Center rows record a current-archive check beside the work state (2026-10-09) |
| 2.7.134 | Archive menu Auto-update row; Archived page arrows, Enter, and Back (2026-10-09) |
| 2.7.133 | Map Clone and Open (`clone_open.rs`) (2026-10-09) |
| 2.7.132 | Map Repository Center keys (`center_keys.rs`) (2026-10-09) |
| 2.7.131 | Map the archive popover (`archive_popover.rs`) (2026-10-09) |
| 2.7.130 | Map Delete Repository (`repo_delete.rs`) (2026-10-09) |
| 2.7.129 | Map the card Open Link line (`card_open_links.rs`) (2026-10-08) |
| 2.7.128 | Map Repository Center row status (`center_row_status.rs`) (2026-10-08) |
| 2.7.127 | Map the pull-then-push chain (`sync_chain.rs`) (2026-10-08) |
| 2.7.126 | Map the Repository Center panel glue (`center_panel.rs`) (2026-10-07) |
| 2.7.125 | Map the shared repository panel (`panel.rs`, `repo_facts.rs`, `repo_panel.rs`) (2026-10-07) |
| 2.7.124 | Domain A certify uses `cargo audit --no-fetch` (2026-09-21) |
| 2.7.123 | Map worktree `.git-mgr` + GitHub About cache (2026-09-19) |
| 2.7.122 | Archive github-publish-v1 annex (2026-09-19) |
| 2.7.121 | Map open github-publish-v1 annex (2026-09-19) |
| 2.7.120 | Cert overlay stays in this hub; portable security.md gitignores last_certification.*; baseline 2.14.0 vs published GitHub main 2.13.0 (2026-09-18) |
| 2.7.119 | Archive history-list-v1 annex (2026-09-18) |
| 2.7.118 | Map open history-list-v1 annex (2026-09-18) |
| 2.7.117 | Reset leaf stashes overlapping uncommitted paths on soft undo (2026-09-17) |
| 2.7.116 | Reset leaf preview includes undone subject and comment (2026-09-17) |
| 2.7.115 | Files-tab map rows; stash save staged-only (2026-09-16) |
| 2.7.114 | Stash leaf one-path unstash (2026-09-16) |
| 2.7.113 | Map open stash-ui-v1 annex (2026-09-16) |
| 2.7.112 | Archive local-v1 annex (program complete) (2026-09-13) |
| 2.7.111 | Map file restore leaf (`src/git/file_restore.rs`) (2026-09-13) |
| 2.7.110 | Map reset leaf (`src/git/reset.rs`) (2026-09-13) |
| 2.7.109 | Map stash leaf (`src/git/stash.rs`) (2026-09-13) |
| 2.7.108 | Map hunk leaf (`src/git/hunk.rs`) (2026-09-13) |
| 2.7.107 | Map worktree discard leaf (`src/git/discard.rs`) (2026-09-13) |
| 2.7.106 | Map open local-v1 annex (2026-09-13) |
| 2.7.105 | Map deferred branch-sessions concept (parked; not shipped) (2026-09-13) |
| 2.7.104 | Map vendored Adwaita symbolics under `data/icons/` (2026-09-12) |
| 2.7.103 | Overlay slide span-row remainder (Index + Preview) (2026-09-11) |
| 2.7.102 | Map overlay slide leaf as shared layout (`src/tools/slide.rs`) (2026-09-11) |
| 2.7.101 | Map markdown Index leaf (`md_index`) (2026-09-11) |
| 2.7.100 | Map Split scroll apply leaves (`editor_scroll`, `preview_scroll`) (2026-09-11) |
| 2.7.99 | Map Split scroll formula leaves (`scroll_sync`, `scroll_gate`) (2026-09-11) |
| 2.7.98 | Project-build map row is as-built src (quality-v1 P1) (2026-09-11) |
| 2.7.97 | Wrapper map row is a pointer; `tree/` removed (2026-09-11) |
| 2.7.96 | CLI-GUIDE map row; annex catalog dropped; cargo test verify row (not Domain A/B) (2026-09-11) |
| 2.7.95 | Authority map product paths under `src/` (org-v1 P3) (2026-09-10) |
| 2.7.94 | Continuity overlay + project_build src-map on the authority map (2026-09-10) |
| 2.7.93 | Kit baseline 2.14.0 (2026-09-10) |
| 2.7.92 | Operator step 4 points at WORKBOARD (not a frozen annex). nav-v1 and foundations-v1 map rows retarget `docs/plan/archive/` (2026-09-10) |
| 2.7.91 | nav-v1 S1 shipped (Files \| GitHub \| History tabs); archive next (2026-09-08) |
| 2.7.90 | Map nav-v1 Optional annex; archive md-v2 (2026-09-08) |
| 2.7.89 | md-v2 S3 shipped (fence chrome, table Grid); archive next (2026-09-07) |
| 2.7.88 | md-v2 S2 shipped (heading underlines, inline code chips); S3 next (2026-09-07) |
| 2.7.87 | md-v2 S1 shipped (GFM table IR); S2 next (2026-09-07) |
| 2.7.86 | Map md-v2 Optional annex (Preview typography, GFM tables) (2026-09-07) |
| 2.7.85 | Archive md-v1 annex (S0–S3 shipped) (2026-09-07) |
| 2.7.84 | md-v1 S3 shipped (fences + jailed images); archive next (2026-09-07) |
| 2.7.83 | md-v1 S2 shipped (Preview/Source); S3 next (2026-09-07) |
| 2.7.82 | md-v1 S1 shipped (parser IR); S2 next (2026-09-07) |
| 2.7.81 | Map md-v1 Optional annex (native markdown viewer) (2026-09-07) |
| 2.7.80 | Archive repo-v6 annex (S0–S2 shipped) (2026-09-07) |
| 2.7.79 | repo-v6 S2 shipped (Expand All / Collapse All; no auto-expand); archive next (2026-09-07) |
| 2.7.78 | repo-v6 S1 shipped (prefix glob); S2 next (2026-09-07) |
| 2.7.77 | Map repo-v6 Optional annex (prefix glob, Expand All) (2026-09-07) |
| 2.7.76 | Archive repo-v5 annex (S0–S2 shipped) (2026-09-07) |
| 2.7.75 | repo-v5 S2 shipped (SearchEntry); archive next (2026-09-07) |
| 2.7.74 | repo-v5 S1 shipped (filter helpers); S2 next (2026-09-07) |
| 2.7.73 | Map repo-v5 Optional annex (Repository tree file filter) (2026-09-07) |
| 2.7.72 | Archive pane-v2 annex (S0–S3 shipped) (2026-09-07) |
| 2.7.71 | pane-v2 S3 shipped (no overlay shadow); archive next (2026-09-07) |
| 2.7.70 | pane-v2 S2 shipped (editor input); S3 next (2026-09-07) |
| 2.7.69 | pane-v2 S1 shipped (file-view spring); S2 next (2026-09-07) |
| 2.7.68 | Map pane-v2 Optional annex (Tools overlay spring, editor input, no shadow) (2026-09-07) |
| 2.7.67 | Archive repo-v4 annex (S0–S4 shipped) (2026-09-07) |
| 2.7.66 | repo-v4 S4 shipped (Tools content slide); archive next (2026-09-07) |
| 2.7.65 | repo-v4 S3 shipped (New file/folder accels); S4 next (2026-09-07) |
| 2.7.64 | repo-v4 S2 shipped (Rename + F2); S3 next (2026-09-07) |
| 2.7.63 | repo-v4 S1 shipped (menu host); S2 next (2026-09-07) |
| 2.7.62 | Map repo-v4 Optional annex (menu host, Rename, accels, Tools slide) (2026-09-07) |
| 2.7.61 | Archive repo-v3 annex (S0–S2 shipped) (2026-09-06) |
| 2.7.60 | repo-v3 S2 shipped (tree context menu); archive next (2026-09-06) |
| 2.7.59 | repo-v3 S1 shipped (History last + tree-action row); S2 next (2026-09-06) |
| 2.7.58 | Map repo-v3 Optional annex (Repository chrome) (2026-09-06) |
| 2.7.57 | Archive repo-v2 annex (S0–S4 shipped) (2026-09-06) |
| 2.7.56 | repo-v2 S3 shipped (edit + jailed Save); S4 next (2026-09-06) |
| 2.7.55 | repo-v2 S2 shipped (single-pane file); S3 next (2026-09-06) |
| 2.7.54 | Map `editor.rs` (Repository single-pane file); repo-v2 S2 shipped (2026-09-06) |
| 2.7.53 | repo-v2 S1 shipped (tree accent + click); S2 next (2026-09-06) |
| 2.7.52 | Map repo-v2 Optional annex (Repository file editor) (2026-09-06) |
| 2.7.51 | Archive library-v4 annex (S0–S1 shipped) (2026-09-06) |
| 2.7.50 | library-v4 S1 shipped (GitHub expander + private list); archive next (2026-09-06) |
| 2.7.49 | Map library-v4 Optional annex (Ctrl+O GitHub expander) (2026-09-06) |
| 2.7.48 | Archive library-v3 annex (S0–S2 shipped) (2026-09-06) |
| 2.7.47 | library-v3 S2 shipped (Ctrl+O GitHub group + clone); archive next (2026-09-06) |
| 2.7.46 | library-v3 S1 shipped (match cloned remotes); S2 next (2026-09-06) |
| 2.7.45 | Map library-v3 Optional annex (Ctrl+O GitHub match) (2026-09-06) |
| 2.7.44 | Archive push-v1 annex (S0–S2 shipped) (2026-09-06) |
| 2.7.43 | push-v1 S2 shipped (Push diagnostic + Pull); archive next (2026-09-06) |
| 2.7.42 | push-v1 S1 shipped (classify HEAD vs upstream); S2 next (2026-09-06) |
| 2.7.41 | push-v1 S3 absorbed into S2 (2026-09-06) |
| 2.7.40 | Map push-v1 Optional annex (safe Push) (2026-09-06) |
| 2.7.39 | Archive github-v3 annex (S0–S6 shipped) (2026-09-05) |
| 2.7.38 | github-v3 S6 shipped (OAuth as git HTTPS); archive next (2026-09-05) |
| 2.7.37 | github-v3 S5 shipped (in-app issues); S6 next (2026-09-05) |
| 2.7.36 | github-v3 S4 shipped (in-app PRs); S5 next (2026-09-05) |
| 2.7.35 | github-v3 S3 shipped (create repo); S4 next (2026-09-05) |
| 2.7.34 | github-v3 S2 shipped (list + clone); S3 next (2026-09-05) |
| 2.7.33 | github-v3 S1 shipped (browser Open/Compare/PR); S2 next (2026-09-05) |
| 2.7.32 | Map github-v3 Optional annex (GitHub workspace features) (2026-09-05) |
| 2.7.31 | Archive github-v2 annex (S0–S3 shipped) (2026-09-05) |
| 2.7.30 | github-v2 S3 shipped (GitHub home); archive next (2026-09-05) |
| 2.7.29 | github-v2 S2 shipped (GitHub GTK page); S3 next (2026-09-05) |
| 2.7.28 | github-v2 S1 shipped (GitHub mode helpers); S2 next (2026-09-05) |
| 2.7.27 | Map github-v2 Optional annex (GitHub mode above Changes) (2026-09-05) |
| 2.7.26 | Archive github-v1 annex (S0–S3 shipped) (2026-09-05) |
| 2.7.25 | github-v1 S3 shipped (Sign in / Sign out chrome) (2026-09-05) |
| 2.7.24 | github-v1 S2 shipped (libsecret + soup3 + SECURITY); S3 next (2026-09-05) |
| 2.7.23 | github-v1 S1 shipped (device-flow protocol); S2 next (2026-09-05) |
| 2.7.22 | Map github-v1 Optional annex (GitHub App device-flow sign-in) (2026-09-05) |
| 2.7.21 | Archive library-v2 annex (S0–S2 shipped) (2026-09-05) |
| 2.7.20 | Map library-v2 Optional annex (Ctrl+O folders + Initiate Git) (2026-09-05) |
| 2.7.19 | Archive pane-v1 annex (S0–S3 shipped) (2026-09-05) |
| 2.7.18 | Map tools terminal (`terminal.rs` / vte4 0.10) (2026-09-05) |
| 2.7.17 | pane-v1 S3 next (VTE) after S2 tabs (2026-09-05) |
| 2.7.16 | Map pane-v1 Optional annex (right tools pane) (2026-09-05) |
| 2.7.15 | Archive work-v2 annex (S0–S2 shipped) (2026-09-04) |
| 2.7.14 | Map work-v2 Optional annex (unified Changes/History sidebar) (2026-09-04) |
| 2.7.13 | Quote YAML `description` (unquoted colon broke strict parsers) (2026-09-04) |
| 2.7.12 | Archive kit-upgrade-2.13 annex path (2026-09-04) |
| 2.7.11 | Overlay kit 2.9.0–2.13.0: files.md map row, description identity, commit-note Must; baseline 2.13.0 (2026-09-04) |
| 2.7.10 | Archive work-v1 annex (W0–W3 shipped) (2026-09-02) |
| 2.7.9 | Map work-v1 Optional annex (2026-09-02) |
| 2.7.8 | home-v1 H1c overlay dropdown (2026-09-02) |
| 2.7.7 | home-v1 H1b panel list order (2026-09-02) |
| 2.7.6 | home-v1 H1 done; H2 remains open (2026-09-02) |
| 2.7.5 | Map home-v1 Optional annex (path button + repository panel) (2026-09-02) |
| 2.7.4 | Archive library-v1 annex (P0–P3 shipped) (2026-08-27) |
| 2.7.3 | Map library-v1 Optional annex (projects-folder library) (2026-08-27) |
| 2.7.2 | Map optional `git-manager-nautilus`; declare Python inventory (pylint + bandit); modes-v2 annex archived (2026-08-26) |
| 2.7.1 | Map modes-v2 as Optional annex (M0 shipped) (2026-08-26) |
| 2.7.1 | foundations-v1 complete (P5 vendor `.deb` recipe); annex is archaeology (2026-08-26) |
| 2.7.1 | Certification recipes exist (`build-aux/certify.py` + `run-dev.sh`) (2026-08-26) |
| 2.7.1 | Map deferred modes-v2 annex (not Optional annex) (2026-08-26) |
| 2.7.1 | P2: inventory Notes mention GtkSourceView 5 (same Rust surface) (2026-08-26) |
| 2.7.1 | P1: map commit-walk fixture `crates/app/tests/` (not Domain A/B) (2026-08-26) |
| 2.7.1 | P0 overlay: Rust inventory + Domain B/A; lockstep identity `io.github.gitmanager.GitManager`; product crates/data/meson mapped (2026-08-25) |
| 2.7.209 | UI is native per OS; GTK 4 is the shipped Linux host. Cite architecture and the core-host research map. Markdown GTK views stay in `src/markdown/` until a host-move program (2026-10-24) |
| 2.7.208 | `src/markdown/<noun>.rs` owns Markdown text and the Markdown GTK views (2026-10-22) |
| 2.7.207 | UI stays on the declared GTK 4 crates. No OS-specific UI module beside the view files (2026-10-22) |
| 2.7.1 | Workboard + foundations-v1 annex mapped (2026-08-25) |
| 2.7.1 | Certification: track pre/post pair; gitignore logs only; operator guide under `certification/` (2026-08-25) |
| 2.7.1 | Map [SECURITY.md](../SECURITY.md); Must + verify row for privacy/credentials (2026-08-25) |
| 2.7.1 | Docs workspace: concept, Debian maps, GNOME wrapper mapped under `docs/` (2026-08-25) |
| 2.7.1 | Git recording overlay: `main`, local identity, no remote, commit verify row (2026-08-25) |
| 2.7.1 | First adopt fill for git-manager: authority map, empty inventory, kit baseline 2.8.2, SETUP deleted (2026-08-25) |
| 2.7.1 | Hub chrome (identity echo, Contents); Must index unchanged so the map stays complete (kit 2.8.0) |
| 2.7.0 | Density + incorporation: unique rules only; cite don’t reprint; last citation remains (kit 2.7.0) |
| 2.6.2 | Root README landing shape is required (Overview + Operator prompts) |
| 2.6.0 | Host L0 habitat (`AGENTS.md`); HABITAT + parent/child protocol; map row |
| 2.5.1 | One authority-map row for language style configs (inventory-gated copy) |
| 2.5.0 | Inventory-gated Rust and C/C++ style gates (rustfmt+clippy, clang-format+clang-tidy) + starter configs; Must names declared Domain B only |
| 2.4.0 | Plan control: workboard + optional continuity; Operator step 4 names the board; authority-map rows (kit 2.4.0) |
| 2.3.1 | Operator step 5 + Must: name AI disclosure trailers; dynamic Instructed-by (link to versioning-and-git cascade) |
| 2.3.0 | AI docs workspace: authority map rows; Must; operator step 4 plan+docs; domain module ai-docs-workspace |
| 2.2.1 | Operator enforcement checklist + Progress Tracker (request verify, procedure, persona, plan, git/complete, tracker) |
| 2.2.0 | Instruct utilization: O3 Musts when Instruct in use; OPS authority-map row; When Agent Instruct is in use subsection (kit 2.2.0) |
| 2.1.1 | Agent Instruct: optional Instruct subsection; agents **not foldable** into the hub (description + link only) |
| 2.1.0 | Agent Instruct: authority map rows (agents README, PLAN control surface, generated/); packs are views; domain index line for `kit/agents/` |
| 2.0.1 | Adopter packaging: standards under `kit/`; project CHANGELOG and product paths outside; hygiene-aligned authority map |
| 2.0.0 | Kit 2.0 hub: authority map + kit baseline + domain module index; body content moved to `rules/*`; upgrade deferred to UPGRADE.md |
| 1.4.1 | (pre-split) Upgrade procedure from Kit baseline; README AI prompt deep link |
| 1.4.0 | Language inventory; SAST required when declared; certification schema; completion rule |
| 1.3.1–1.0.0 | See kit CHANGELOG history under `## repo-kit` for full lineage before modular split |
