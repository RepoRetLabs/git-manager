---
title: "Clone from GitHub — feature concept"
description: Research note capturing Shaine's Clone from GitHub concept for Repository Center (button, sidebar entry, multi-URL dialog, detach and restore). Exploration only; not approved for build and not a kit Must.
version: "1.33.0"
status: done
audience:
  - ai-agents
  - developers
doc_type: plan
related:
  - ../../../WORKBOARD.md
  - ../../../../SECURITY.md
  - ../../../../kit/RULES.md
  - ../../../../kit/rules/files.md
last_updated: "2026-10-14"
---

# Clone from GitHub — feature concept

Archived `clone-v1` plan annex (`1`–`14` complete). Shipped behavior lives in `CLI-GUIDE.md`, `SECURITY.md`, `docs/project_build/git-mgr-dir.md`, and `docs/project_build/src-map.md`.

**Related:** [WORKBOARD](../../../WORKBOARD.md) · [SECURITY](../../../../SECURITY.md) · [RULES](../../../../kit/RULES.md) · [files.md](../../../../kit/rules/files.md)

## History

| Version | Change |
|---|---|
| 1.32.0 | 2026-10-12, UI/UX Bot: section 4 Fix sign-in label decided; Size and form reworded for icon-only Refresh (Decided, Shaine) |
| 1.31.0 | 2026-10-12, UI/UX Bot: section 4 two fixed header slots: Refresh icon-only, Clone, Fix sign-in (Decided, Shaine); shared-slot lines marked superseded |
| 1.30.0 | 2026-10-12, UI/UX Bot: section 4 Clone during Fix sign-in also reachable by Ctrl+D (Decided, Shaine) |
| 1.29.0 | 2026-10-12, UI/UX Bot: section 4 decided Clone reachability during Fix sign-in and Ctrl+D shortcut (Decided, Shaine) |
| 1.28.0 | 2026-10-12, UI/UX Bot: section 4 shared Clone/Fix sign-in header slot (Decided, Shaine) |
| 1.27.0 | 2026-10-12, UI/UX Bot: section 4 UI/UX spec proposed |
| 1.26.0 | Scoped to clone work only; removed content outside that scope |
| 1.25.0 | Reordered into build-phase order; no policy changes |

## 1. Setup

### .git-mgr data staging

- **.git-mgr is universal:** for every repository, local or cloned, the `.git-mgr/` directory and its `data/` subdirectory are always created, populated with the same data, always synced, and never gitignored. This is universal behaviour, not clone-specific.
- **.git-mgr contents, current and intended:** today nothing under `.git-mgr/` is tracked in git. The `data/` subfolder (icon, About, README) is meant to travel with the repo but is not in git yet; step 9 (decided in 1.14) enables that by making `.git-mgr/data` stageable. `github/`, `worklist/` and `library.json` stay hidden and local. `library.json` is local metadata only: a snapshot cache for the Ctrl+O repository list (repo status, GitHub name, latest commit time, ahead/behind counts), never synced. The rules keep these out of Files, GitHub status, Export and archives.
- **One rule for .git-mgr data:** all tracked `.git-mgr` data, the icon included, follows the same rule: auto-committed once at `.git-mgr/` creation, then committed manually by the user. No item has special handling.
- **Decided (step 9):** `.git-mgr` is handled exactly like every other path in the repository, cloned or not. `.git-mgr/data` is stageable globally for every repository, and Pull, the conflict list and Commit all see `.git-mgr` files. Ideally image files, including SVG, are treated as binary so the user gets a simple keep-mine or take-theirs choice. `.git-mgr/data` always syncs with Git and GitHub: whenever the repo is pushed, the data folder travels with it.
- **Decided (staging for every repo):** no standing warning and no push-time flag. A user who adds and stages their own non-generated file (such as a token) in `.git-mgr/data` has shown intent to commit. SVG security: Git Manager scans SVG files for known-risk patterns (script tags, event-handler attributes such as `onload`, external hrefs). A risky SVG is first presented as binary; if the user approves, it displays as normal and the logged data is accepted into a temporary file so it opens as a viewable file. This goes beyond the clone project but is a relevant security fix. `README.md` is treated like any README: plain text, no binary rule and no special viewing step, extension stays `.md`. As part of the `.git-mgr` data package, any change to it is named in the auto-commit message (file changed and why), like other `.git-mgr` files.
- **Decided (internal .git-mgr files):** `github/`, `worklist/` and `library.json` stay hidden and local, never synced to the repository.

### Creation-commit rules

- **Auto-commit of .git-mgr data (global):** when the `.git-mgr/` directory is created for any repository (cloned, local, or pulled from the user's GitHub account), any tracked data in it is committed automatically at that creation moment only. After creation, the user commits any later changes to `.git-mgr` data manually; there is no ongoing auto-commit. The commit message follows Git conventions and explains the commit's purpose. It is made by Git Manager under Git Manager's rules, not by an AI, and it states that it is automated without disclosing the user. This applies to all repositories, not just clones.
- **Auto-commit rationale (by design):** every repo gets one commit, at `.git-mgr/` creation, that the user didn't make themselves, and it goes out on the user's next push. This is an expected part of using Git Manager, a deliberate feature rather than a side effect. Creating the `.git-mgr/` directory triggers the auto-commit, and the commit's presence in history is the visible evidence of Git Manager's work.
- **Decided (existing repos):** only newly created `.git-mgr/` directories get the auto-commit; existing repos never do. Existing icon, About and README files in those folders stay as they are.
- **Decided (auto-commit identity and message):** auto-commits, creation and pull alike, use the user's git name and email, the same as the git-init prompt. If either is unset, the user is prompted before committing, with no fallback identity. Each carries a `Generated-by: Git Manager` trailer and a Conventional Commits type (typically `chore`). Messages are reasonably detailed with clear automated disclosure. Creation commits name the files added, the Git Manager version and the initial-setup purpose. Pull commits name the file touched and why, and say they are a pull byproduct, with no source details or stars dump. No RULES.md section; the kit stays agnostic.
- **Decided (creation-commit edge cases):** the default is to wait, not retry immediately and not skip. Retry on the next touch of the repo, and log after a few blocked tries. Staged changes: read `git diff --cached`, unstage, make the auto-commit, then re-stage exactly that set. Empty repo, detached HEAD, merge or rebase in progress: wait and log. An empty repo with identity set commits as the inaugural commit.

## 2. Clone execution

### Creation commit and clone.json

- **Decided (clone creation commit):** on a clone, the creation commit and `clone.json` are one commit. `clone.json` is written first, then the normal creation commit picks it up and lists it with the other `.git-mgr` files. Reasons: one code path, no half-set-up clone, it fits the wait rule, and less automated noise in history.
- **Decided (clone.json):** `.git-mgr/data/clone.json` is created on the spot at clone time, so it doesn't have to be managed. It always has the same name and placement under `data/`, which never changes, and it is never gitignored. As part of the data folder it syncs on push. Git Manager always identifies the repo as historically a clone of another repository, even after the user detaches it and uploads it to their own repository. The user can always reattach it, and the existing conflict resolution flow resolves conflicts on future pulls. This is a dynamic capability. (Moved from the repo root in 1.17.)

### Anonymous access and URL parser

- **Public only, no sign-in:** the URL parser works only with public GitHub repositories and doesn't require a sign-in.
- **No account routing:** Clone from GitHub never goes through the user's GitHub account, whether or not they're signed in. It runs separately, like `git clone` applied directly to the URL.

### Dialog

- Clone opens a dialog with a large text box.
- Lines number themselves in order (1, 2, 3…) as GitHub repo URLs are entered. Several URLs are allowed.
- Buttons are Cancel and **Clone**. Clone is the default, so Enter runs it.
- **Dialog default:** the existing clone confirm defaults to Cancel; the new dialog must default to Clone.

### Queue

- Git Manager downloads each repo, reusing the existing progress bar with ETA. It shows two lines: the current clone, and the queue progress with the pending-clone count.

## 3. Pull path

### Refresh, merge and conflicts

- **Decided (About and stars):** they come from GitHub's rate-limited public API and update only on pull. On clone they are fetched and stored in `.git-mgr/data/clone.json`. On each later pull from the source, the refresh into `clone.json` is part of that pull and is folded into the merge commit, not a separate auto-commit, and never left as a dirty manual change. The message is based on the pull that ran and the updated data, and includes any updated About text. The creation-time auto-commit and manual commits of user-made data changes stay distinct from it.
- **Decided (pull refresh and conflicts):** during a pull, the About and stars refresh happens before the merge. The refreshed metadata is folded into the merge commit itself: one merge commit carries both the source changes and the refreshed About and stars, with no separate second commit. If the source repo edits `clone.json` and it conflicts, conflict resolution happens first through the existing conflict resolution flow so the user decides; only after resolution does the background auto-commit run. The auto-commit is silent, with no notice to the user, and follows the decided conventions (user identity, `Generated-by` trailer, Conventional Commits type, detailed message).
- **Merge conflicts (rule):** any conflict between pulled source updates and the user's own commits is handled by the existing conflict resolution flow. No separate resolver.
- **Develop and pull while linked:** a linked cloned repo lets the user both pull updates from its source and commit their own changes at the same time.

### Pull messages and skip logic

- **Decided (pull commit message):** the pull commit message follows the conventions decided for auto-commits: a Conventional Commits type, the `Generated-by` trailer, the user's identity, and a message naming the file that changed and why it updated. Stars are left out of the message entirely. Skip logic is per file: if About, stars, `clone.json` and all other clone data are unchanged, no clone-data commit is made; Git Manager only records that a pull update ran.

### Refresh and Pull

- **Refresh** (existing) checks for updates and offers Pull, or says "up to date" when there are none. Pull is the default.

## 4. UI

### Placement

- A **Clone** button sits next to Refresh in the Repository Center header.
- The sidebar gains a **Clone from GitHub** entry after **On GitHub** and before **Local Repositories**, in the same row format.
- The right panel shows the about text, stars, source and repo name.
- The header always offers Pull.

### Repo actions and Detach

- **Archive** works the same for local and GitHub repos.
- **About** is read-only and comes from GitHub.
- **Detach from header:** an ellipsis menu beside the repo icon offers this. It breaks the GitHub link and moves the repo to Local Repositories. Clone history is kept. Local features unlock: change icon, export, show files and delete.
- **Detach caveat:** when the header is removed, the repo moves out of the Clone from GitHub group in Repository Center and into Local Repositories. That is what lets the user push to their own GitHub. On a push to their own repo, the `.git-mgr` data, including the original header in `clone.json`, are pushed too.
- **Delete** is always available, linked or not.
- **Restore:** on clone, the original header is recorded in `.git-mgr/data/clone.json`. It is never gitignored and syncs with the rest of the data folder on push. Restore is manual, from the ellipsis menu.
- **Detached repos** freeze the about text and stars. An info icon beside the about text shows the original source and link.

### Invalid URL

- **Invalid URL:** the user is notified, and the dynamic button flips from up to date or Pull to **Detach**, so they can detach.

### UI/UX spec (proposed)

Proposed by UI/UX Bot for review. It adds visual and interaction detail only and changes no decided policy above.

#### Placement and button

- **Decided (Shaine) — shared header slot:** Clone and Fix sign-in share one dynamic header slot directly after Refresh, one header gap away, at Refresh's size. With no sign-in issue the slot shows Clone (flat, icon, no ellipsis). With a sign-in issue Fix sign-in takes the same slot so the user can act right away. Once that is resolved, the slot goes back to Clone. *(Superseded by 1.31.0 (two fixed slots))*
- **Slot swap:** the slot keeps a fixed width, sized to the wider of the two labels, so the header never shifts. The swap has no animation. The tooltip and accessible label follow the state shown. *(Superseded by 1.31.0 (two fixed slots))*
- **Decided (Shaine) — Clone during Fix sign-in:** while Fix sign-in holds the shared slot, Clone stays reachable only through the empty-group Clone button and Ctrl+D. No new UI is added. Cloning is public-only and needs no sign-in. *(Superseded by 1.31.0 (two fixed slots))*
- **Decided (Shaine) — two fixed slots (1.31.0):** the header's left side is Refresh, Clone, Fix sign-in. Refresh becomes icon-only (16px icon, flat) with the tooltip 'Refresh', freeing horizontal space. Clone is always shown, right after Refresh. Fix sign-in appears accent-styled, only when there is a sign-in problem, right after Clone. This replaces the shared-slot rule.
- **Decided (Shaine) — Fix sign-in label:** the label is Fix sign-in (not Fix sign-in error).
- **Notes (1.31.0):** the test center_header_puts_fix_sign_in_beside_refresh (library_picker.rs:6745) needs updating for the new order. Dark theme and 1.5x/2x scaling are not checked yet.
- **Size and form:** same height and flat style as Refresh, with a 16px symbolic icon plus label, 6px between them. Icon `list-add-symbolic`, label **Clone**. No trailing ellipsis even though it opens a dialog.
- **Tooltip:** "Clone public GitHub repositories by URL". Accessible label "Clone from GitHub".
- **Scope unchanged:** the repo picker stays out, and section 2's public-only, no-account clone is unchanged. The slot shows Fix sign-in only so the user can fix the session, not because cloning needs it.
- **Busy:** while clones are queued the button stays enabled; new URLs join the queue.

#### Clone dialog

- **Container:** `adw::Dialog` with an `adw::HeaderBar` titled "Clone from GitHub", a fixed 594x428 content size like the other review dialogs, 16px side and bottom margins, 12px top margin, 12px vertical spacing.
- **Contents, top to bottom:**
  1. One line of help: "Paste public GitHub repository URLs, one per line." Not selectable, not focusable.
  2. The decided large text box: a monospace `gtk::TextView` in a framed scrolled window that fills the spare height (`vexpand`), with a line-number gutter (1, 2, 3...) that numbers non-empty lines in order. Placeholder "https://github.com/owner/repo".
  3. An inline error line under the box, hidden until needed (see Invalid URL).
  4. Buttons at the bottom right, pinned to the bottom margin: Cancel, then **Clone** with `suggested-action`.
- **No repo list:** the dialog does not list the user's GitHub repos, since clone never goes through the account.
- **Focus on open:** the text box has focus with an empty buffer and nothing selected. No body text is selected.
- **Default and keys:** Clone is the default widget. Ctrl+Enter runs Clone from anywhere in the dialog. Plain Enter inside the text box adds a new line, because the box takes several URLs. Outside the box, Enter runs Clone. Escape closes the dialog without cloning. Tab order: text box, Cancel, Clone.
- **Clone sensitivity:** Clone is insensitive while the box has no non-empty line, and sensitive otherwise.
- **After Clone:** the dialog closes and the existing two-line progress bar takes over (section 2, Queue).

#### Empty, loading and error states

- **Empty:** the placeholder shows and Clone is insensitive. No separate empty view.
- **Loading:** there is no loading state in the dialog. Checks run when Clone is pressed; the button shows a 16px spinner in place of its label width, so its size doesn't change, and the dialog stays open until every line passes.
- **Sidebar group empty:** the Clone from GitHub sidebar entry shows the usual empty page: "No cloned repositories" with a Clone button that opens the same dialog.

#### Repository Center keyboard

- Plain Enter opens the selected repo, cloning it first if needed. Ctrl+Enter runs the card's main button. Clone from GitHub cards follow the same rule, with no exceptions.
- **Decided (Shaine) — Ctrl+D:** Ctrl+D opens the Clone dialog from Repository Center. It works in either slot state.
- The card's 34px action row and 275px content width are unchanged. Detach and Restore live only in the ellipsis menu, never in the action row.

#### Detach and Restore confirmations

- **Menu:** the ellipsis menu beside the repo icon lists **Restore Link** for detached repos or **Detach from GitHub Source** for linked ones (only one shows), then the existing items. Labels have no trailing ellipsis.
- **Detach confirm:** `adw::AlertDialog`, heading "Detach from GitHub source?", body "This repo moves to Local Repositories and stops pulling from its source. Its clone history is kept, and you can restore the link later." Responses Cancel and **Detach**, with Detach as `destructive` appearance. Detach is the default for Enter, and Escape cancels. Body text is not selected on open.
- **Restore confirm:** `adw::AlertDialog`, heading "Restore link to source?", body naming the source as owner/repo: "This repo moves back to Clone from GitHub and pulls updates from owner/repo." Responses Cancel and **Restore**, with Restore as `suggested` appearance and the default. Not destructive, because it is reversible.
- **Result:** after either action a toast confirms it ("Detached from owner/repo" or "Link restored"), and the card moves to its new sidebar group with the selection kept on it.

#### Invalid URL

- **In the dialog:** when Clone is pressed, each line is checked. Bad lines get the `error` style class on their gutter number, the dialog stays open, and the error line reads "Line 2 is not a GitHub repository URL." For more than one: "Lines 2 and 4 are not GitHub repository URLs." Private or missing repos read "Line 3 can't be found or isn't public." Focus moves to the start of the first bad line. The error clears as soon as the text changes.
- **On a cloned repo whose source becomes invalid:** a non-modal banner (`adw::Banner`) in the right panel reads "The source repository can't be reached." The dynamic button changes to **Detach**, as decided, in normal style. It opens the same Detach confirmation.

## Open points (for review)

- **URLs:** arbitrary URLs vs today's rule that clones must be in the downloaded list and pass the allow-list, and the SECURITY network rules.
- **Public-only check:** how the parser confirms a pasted repo is public without signing in, and what the user sees for a private or missing repo.
- **Queue:** a multi-URL queue vs today's one-clone-at-a-time rule.
- **Placement:** whether `.git-mgr/data/clone.json` fits the placement and naming rules in [files.md](../../../../kit/rules/files.md).
- **Detach and restore:** exact semantics.
