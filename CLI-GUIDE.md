---
title: Git Manager CLI and in-app verbs
description: git-mgr invocation, PATH args, GTK/GIO flags, exits, and in-app verbs for Files | GitHub | History (including tab keys, Unstash / Review each and Discard all). Open when changing launch or shipped UI verbs; not the trust boundary.
version: "0.1.418"
status: current
audience:
  - developers
  - automation
doc_type: cli
related:
  - README.md
  - SECURITY.md
  - data/git-mgr.1
  - kit/RULES.md
last_updated: "2026-10-05"
---

# Git Manager — CLI and in-app verbs

`git-mgr` starts the GTK 4 Git Manager window. There are no Git subcommands on the command line. Shipped in-app verbs live **here**. Trust (privilege, network, secrets, writes): [SECURITY.md](./SECURITY.md). Landing: [README.md](./README.md). Man page: `git-mgr(1)`.

**Package version:** 0.3.0

| Item | Value |
|------|--------|
| **Binary** | `git-mgr` (`src/main.rs`) |
| **Application ID** | `io.github.gitmanager.GitManager` |
| **GSettings** | `/io/github/gitmanager/GitManager/` |

## Contents

1. [Invocation](#invocation)
2. [Exit codes](#exit-codes)
3. [Open a repository](#open-a-repository)
4. [Sidebar tabs](#sidebar-tabs)
5. [Tools pane](#tools-pane)
6. [Primary menu](#primary-menu)
7. [Shortcuts](#shortcuts)
8. [Document history](#document-history)

---

## Invocation

Debian 13 (GTK 4). Developer run: `./src/build/run-dev.sh`. Installed: `git-mgr`.

```bash
git-mgr [OPTION...] [PATH...]
```

| Argument | Meaning |
|----------|---------|
| *(none)* | Empty window; pick a repository from the path button |
| `PATH` | Local worktree, `.git` directory, or gitdir file (the `gitdir:` pointer). The app resolves the worktree and does **not** execute gitdir contents |

Standard GTK / GIO flags (`--help`, `--help-all`, `--help-gtk`, `--help-gapplication`). No Git Manager-specific flags.

## Exit codes

| Code | Meaning |
|------|---------|
| **0** | Process started (GTK main loop). In-app errors use dialogs/toasts, not this exit |
| **nonzero** | Failed to start, or GTK/GIO reported an error |

## Open a repository

Opening, walking history, and live UI refresh do **not** use the network ([SECURITY.md](./SECURITY.md)).

| Verb | Behavior |
|------|----------|
| Path button / **Ctrl+O** / primary menu **Open Repository** | With no repository open the button reads **Open Repository**. With one open it reads that repository's name (`git-manager`). Each repository row lists that name with the path under it from home written as `.` (`./code/git-manager`). Hovering it shows the open repository, or the projects folder when none is open, with `$HOME` written as `.` (`./code/git-manager`). Overlay: **Repositories** (first-level worktrees under the projects folder, last-opened then mtime) then **Folders** then **Change Repo Folder**. Opening the list highlights the first repository so Enter opens it. **Create New** (folder icon plus those words) sits on the right of the Repositories heading, in the same framed 34px style as **GitHub**. When **GitHub** is shown, **Create New** is to its left. It asks for a folder name, creates that folder in the projects folder (the repository folder chosen with **Change Repo Folder**), then opens **Initiate Git**. **Ctrl+Shift+N** runs **Create New** while this list is open. With the list closed, that key still creates a folder on the Files tab. When you are signed in, a **GitHub** button (GitHub mark plus the word GitHub) sits on the right of the Repositories heading and opens **GitHub Center**. Rows already cloned under the projects folder are highlighted. Opening the list does not contact GitHub. Opening the catalog paints the last list from `{workdir}/.git-mgr/github/repos.json` immediately, then lists in the background (including private); **Refresh** lists again and spins in that header button while it runs. When that list, or the list loaded the first time **GitHub Center** opens, no longer includes a repository this account had listed or that you own, and GitHub says that repository is missing, its github.com remote is removed. The commits stay on this computer, and the copy is no longer treated as a GitHub repository. A repository someone else owns that was never on this account keeps its remote. Opening the GitHub tab does not do this. If the current worktree is a listed GitHub repository, that row is selected and scrolled into view. When the open repository is not on that list, one row sits above it, separated in its own list (**On this computer**, subtitle **Local Repository**), with **Create & Push**. That row uses `{workdir}/.git-mgr/data/icon.svg` at 16px when the file is valid, and the Git Manager icon otherwise. Its details use the same file at 64px, or the Git Manager icon. A listed cloned repository uses that file on the list mark at 16px and on the details logo. A repository that is not cloned keeps the GitHub mark. The list highlight for commits to push stays on the row. Conflict marks stay themed. Clicking that logo runs **Change icon**, which copies a file you pick into `.git-mgr/data/icon.svg` only. A **⋯** menu beside the logo holds **Change icon**, **Icon AI Prompt**, and **Icon Info**. **Icon AI Prompt** copies the prompt text from `.git-mgr/data/README.md`, without the fence marks. Each **⋯** row shows an icon beside its name. A spacer the same width as **⋯** sits on the other side so the logo stays centered. Those controls show for a cloned repository only. **Icon info** writes `.git-mgr/data/README.md` (repository name, folder, icon path, and GitHub name when there is one) and opens that file on the Files tab in Markdown Preview. With no cloned repository it says to open one. A file that is not an SVG, is larger than 64 KiB, or links outside itself is refused. The Open Repository row and this logo then show that icon. An uncloned row keeps the GitHub mark and hides the icon menu. Rows only rebuild when the list changed. List rows show **Public**/**Private** and **On device** (local) or **Cloud stored** (not cloned). Local rows use `object-select-symbolic` on the right; cloud rows use `folder-download-symbolic` (quick Clone). A right-hand preview shows the same **About** box as the GitHub tab (fixed text until **Edit**, then that box is a field and the button is **Save**), Stars / Watching / Forks, and **Open** (local; closes the catalog) or **Clone** (confirm “This will clone a copy into {path}.”, then a progress bar with remaining time and **Cancel**), plus **Open on GitHub**. Signed-in HTTPS github.com clones use the GitHub session. Selecting a row paints About from `{workdir}/.git-mgr/github/catalog-about.json` when present; a missing slug may `GET /repos/…` off the UI thread (spinner on About). **Save** on a cloned repository writes that worktree's `.git-mgr/data/about.json` and sends the description when it is on GitHub. A repository that is not cloned stores a failed send in `.git-mgr/data/about-pending.json` (owner/name) on a worktree already on this computer. Changing rows leaves the editor without writing that draft onto another repository. About wraps to the preview column width and scrolls if it is long; the dialog size stays put. A cloned repository keeps **Open** on the details side. **Pull / Push** sits to the right of **Open** for every repository that is already on this device. **Pull / Push** uses the same counts as that account primary: **Push N Commits**, **Pull N Commits** (**Pull** when the count is not known), **Resolve conflicts**, or disabled **All commits are Pushed**. Viewing that cloned repository runs one `ls-remote` for it (not the whole list). **Refresh** runs that check again for the clone you are viewing and for the open repository. **Open** stays **Open** while that check runs. The click still follows **Resolve conflicts**, or **Cannot pull**, or **Pull**, and only then a confirmed **Push** (not a force push; Pull does not auto-push). Conflicts open a **Resolve conflicts** dialog (file list) then the GitHub tab, where that file's preview compares **Local Commit Data** and **Pull Commit Data**. An open merge with no conflicted files and no uncommitted changes is cleared, then **Pull** runs. It does not ask you to commit that merge. Uncommitted changes open **Cannot pull** (one third narrower than before; Files list like **Undo last commit**) then **Stage for commit**, which stages those files and places the cursor in the commit subject. **GitHub Center** does not open. A list row lights up when that clone has commits to push. Listing the catalog does not fetch those rows. That check is one `ls-remote` for the repository you are viewing, not a fetch of every row. **Refresh** runs it again for that clone and for the open repository. Arrow keys move the list and keep the selected row in view (including while that check runs). Enter Opens, Pulls, or starts Clone. A finished clone updates that row in place and does not jump to the first item. The heading-button tooltip is **Ctrl+Shift+O**. **Create repository** (Private default, optional About; Name shows `selection-mode-symbolic` when free or `action-unavailable-symbolic` when taken — taken copy is the icon tooltip; does not push) and PR / issue lists stay on the GitHub tab. Worktree rows use the application symbolic (a recolorable ring) on the left, unless `{workdir}/.git-mgr/data/icon.svg` is a valid SVG at most 64 KiB with no external reference (then that icon replaces the ring). A missing, invalid, oversize, or external-reference file keeps the ring. An active Tools terminal turns the ring accent blue. A command running in that PTY (GNOME Terminal `TIOCGPGRP` check) spins a notched ring like a dial, including when a custom icon is installed. An unviewed completed Tools task pulses that ring glow (no extra complete-dot to the left of the icon). A GitHub mark (when the row matches the signed-in list) sits on the right of the row, immediately left of the local status icon: green `selection-mode-symbolic` (clean), yellow `help-about-symbolic` (uncommitted or conflicts), red `mail-mark-junk-symbolic` (no commits). Status and the GitHub mark paint from `{workdir}/.git-mgr/library.json` then refresh off the UI thread (local git only). When that snapshot shows unpublished commits to Push or tracking commits to Pull, the mark (and the heading GitHub button if any row needs it) turns the system accent color and pulses (3s). Even GitHub timestamps do not pulse. Tooltips keep the caption |
| **Create New** | On the Open Repository list: folder name in the projects folder, then **Initiate Git** |
| **Initiate Git** | On a Folder, or after **Create New**: Name and Email → local `user.name` / `user.email` in that repo only |
| Empty GitHub **Open Repository…** | Folder chooser (any local path; not limited to the projects folder) |
| GNOME Files | Optional `git-manager-nautilus` package: right-click a worktree → Open in Git Manager |

The projects folder is a user grant (path only), not a sandbox.

## Sidebar tabs

After a repository is open: **Files \| GitHub \| History** (Ctrl+1 / Ctrl+2 / Ctrl+3; F9 / Ctrl+[ shows or hides the sidebar). Switching tabs does not open a socket. **Ctrl+Shift+G** (**Repository Management**) switches to GitHub and opens the account page, signed in or not. The control shows a dropdown arrow. When that page is open and there are files to commit, the same control closes it.

| Tab | Role |
|-----|------|
| **Files** | Worktree tree (not `.git`). The list shows `.git-mgr` with the Git Manager icon, and inside it only `data`. Rename and Delete are not offered for those two folders. Files under `data/` can still be renamed or deleted. Deleting `icon.svg` restores the themed repository marks at once. Files under `data/` can be opened and saved. `.git-mgr` and `data` cannot be created, renamed, or deleted from Files. `github`, `worklist`, and `library.json` stay hidden. Git status still omits every `.git-mgr` path. The file watch follows `data/` and skips the rest of `.git-mgr`. An empty repository shows **Empty Repository** in that list: **Create a File (Ctrl+N) or a Folder (Ctrl+Shift+N).** Opening it replaces the previous file rows. A filter that matches nothing does not show that text. **Enter** on the selected file moves the keyboard into the editor. **Enter** on a folder opens or closes that folder. **Esc** returns to the file list, and the arrow keys move between files again. On that list, type the start of a visible file or folder name to jump to it. The same letter again moves to the next match. After one second the next letter starts a new name. The editor, Find, and Filter files keep what you type. Selecting or opening a folder keeps that list where you scrolled it. Up and Down scroll it only far enough to keep the highlighted row in view. Names not in HEAD use the warning color. That means edited, staged, or new. It does not mean unpublished to GitHub. Each row keeps a pin column and a change-dot column on the right. A file pinned to Worklist shows a smaller pin in the pin column. A file that is not in HEAD shows a dot in the change-dot column, the same size as the GitHub tab dot. Empty columns stay the same width, so the name does not move. The pin and the dot sit together at the right edge of the row. Click a file for the single-pane editor (`./<rel>`). A file over 256KB opens without syntax coloring so the window stays responsive. A heavy markdown preview fills in slices instead of one frozen frame. Typing in Split updates Preview in place when the blocks stay the same shape, so the page does not jump or drop its formatting on each key. Opening a different file, including a short source file after a long one, starts at line 1. A scroll that is still coasting does not leave that file on its last line. Opening a file from **Worklist** waits one frame so that list can finish laying out. The path label stays `./<rel>`. Hovering it shows that file under the repository opened with **Open Repository** (Ctrl+O), with `$HOME` written as `.` (`./code/git-manager/README.md`). When Worklist can open, that path is a 34px control. Rows are pinned files first, in the order they were pinned, then other openable uncommitted files, newest worktree modification first (path order when the time matches). A pinned file stays after it is committed. The file already shown in the header is left out of the list when it is pinned or edited, and the first remaining row is highlighted. Choosing a row opens that file. Hovering a row fades in a round **Pin** (accent when pinned). Right-click is **Pin** or **Unpin**, and **Go to GitHub to Commit** (opens the GitHub tab). **Ctrl+Shift+.** pins the file open on the Files tab (or the hovered or highlighted row while Worklist is open). Right-click a worktree file for **Pin to Worklist**. **Delete** unpins the hovered or highlighted row. Opening the list widens that same button into the header over 220ms. The header's top corners match the list's bottom corners (12px). Closing drops the list first, then eases the button back, so a gap does not open under the header. The header and the list use one width. A path longer than the ellipsized label width widens both together, and the name is not cut off. A navigation chord closes the list. That set is the live accelerators for switching Files, GitHub, or History, opening a repository or the GitHub catalog, the account page, filter, the history or tools pane, and the primary menu, help, preferences, fullscreen, About, and Quit. With no file selected it keeps **Worklist (Ctrl+B)**. With a file selected it keeps that path. **Clear all Pins** sits on the right, and the rows grow down from it as one control. While that button is closed and a file is open, a pin to its right pins that file. Pins are stored in `{workdir}/.git-mgr/worklist/pins.json`. With a file open, one uncommitted file and no pins stays the plain path text. With no file selected, that spot reads **Worklist (Ctrl+B)**. With no uncommitted files and no pins, that text is dimmed like a disabled header button. One or more uncommitted files, or any stored pin, make it the menu. In Split the path stays in the viewer half, clear of Viewer/Split/Editor. While Tools is open the header is already the visible column, so the path is not halved again. The menu lays its rows out before it opens, then grows down from that control over 220ms in one motion, over the preview, and shares its fill. The list is an overlay of the window, above the preview, and grows like **Open Repository**. A second click on the path closes it. The path’s bottom-left corner and the list’s top-left corner meet square. **Ctrl+B** opens or closes it. The tooltip names that shortcut. A commit removes those paths from the menu. jpg, jpeg, png, bmp, and svg open as images (`image` / `resvg`) and pdf via hayro (jailed capped bytes; not “binary and is not shown as text”). Image and PDF previews default to **Fit** (contain, no upscale, centered in the pane). **Fill** covers the pane. **Zoom in** / **Zoom out** (Ctrl+scroll or pinch at the pointer, or `+` / `-` when the preview is focused; `0` returns to Fit). Image pinch zooms the painted dest about the fingers (no Fit widget hop). When zoomed, click-hold drag pans the image; a flick coasts. Touchpad two-finger pan coasts the same way. Multi-page PDFs pan in a scroll view. Multi-page PDFs stack back-to-back; the scroll wheel moves through pages. **Previous** / **Next** (PageUp / PageDown) jump to a page. Ctrl+click toggles, Shift+click ranges. Two or more selected files replace the editor with **N files selected** / Select one file to open. Confirmed **Delete** of many selected paths asks **Delete from worktree?** (Enter deletes; Escape cancels). The multi-select menu is Copy, Paste, Delete, and Properties; Properties combines the selected items. The Properties dialog follows GNOME Files (icon and name, then groups with values on the right), is a fixed 400px wide, and shows Parent Folder as a home-relative path. Markdown defaults to Split (Viewer + Editor). Preview, Split, and Editor are one choice for every markdown file. The header buttons and Ctrl+Alt+1 / 2 / 3 write that same choice. A tree open, a Preview link, and a Tools session switch (Ctrl+=) keep it. Opening Tools on Split holds Preview and tucks the Editor behind it. Closing Tools holds Preview and slides the Editor out. Viewer-only, Editor-only, and other files still shrink the file column to the space beside the pane, and that pane fills the column. Switching repositories with Ctrl+O while Tools stays open keeps the empty **Select a file** page in that column. Opening a markdown file while Tools is already open uses that same choice. Preview and Editor fill the column beside the pane. Split holds Preview against the pane, instead of a blank second column. Opening or closing Tools reflows wrapped lines with that column, in Preview and in the editor. The editor, Versions, and other source views use one line-number gutter, so that source keeps its shape when Versions opens. Split Preview fills its half of the file view until that half reaches 46rem. Markdown Preview prose stops at 46rem (506pt at the document 11pt size, about 675px at the usual text scale, wider when text is scaled up) and stays centered in a wider pane. A narrower pane still uses the full pane width. Closing Tools restores that choice (the header switches as close starts; the overlay translates off at rest width so the terminal does not reflow mid-slide). **Preferences → Synchronize scrolling** (GSettings `scroll-sync`, default on) keeps both panes on the same heading span. Viewer-only and Editor-only keep the other pane mapped at full width underneath and follow that span while you scroll, so switching Viewer / Editor is already on the heading (no snap). Split live-pairs only with Tools closed. The Tools overlay does not live-pair; the visible pane still records that span at rest. Closing Tools reapplies the stored span to both Split panes (Viewer wrap width changes). **Index** (header button right of Back, Ctrl+I, GSettings `show-index`, default off) lists headings beside Viewer/Split and slides with the same overlay spring as Tools; clicking a row places it at 20% in both visible panes. Preview `[text](./file.md)` links open that jailed worktree path; `[text](#heading)` scrolls this Preview; `http(s)` / `mailto:` use the desktop launcher. Preview `![alt](src)` (optional CommonMark title) paints jailed worktree images (jpg, jpeg, png, bmp, svg) from capped bytes; `http(s)`, `file:`, `data:`, and HTML `<img>` are omitted. Images keep the prose block gap (0.9em); they do not pad to texture pixel height. Split Preview rebuilds as you type. Fenced code uses line-height 1. **Back** and **Forward** sit on the header while the markdown Preview pane is on screen, including the Preview half of Split (one joined pair, left of Index; inactive when that direction has no file). They stay hidden for other files and for Editor. Alt+Left / Alt+Right and mouse Back / Forward still walk those hops outside Editor (Index is hidden in Editor too). Back returns to the previous linked file and its scroll place. Forward returns along those hops. A new link, or opening a different file, clears Forward. Tree clicks are not recorded as hops. The open file auto-saves to the worktree after a quiet moment, and again on leave, on **Ctrl+S**, before a confirmed commit, and on Close Repository. A save from another program reloads that file when this editor has no unsaved typing, reloads an open image or PDF, and refreshes the Files list. Unsaved typing stays, and Git Manager reports that the file changed on disk. There is no header **Discard** and no Save / Discard / Cancel dialog when leaving. **Ctrl+S** still flushes immediately. The header Save icon stays hidden while you type, and the path does not gain a dirty dot; auto-save writes the file with no header change. A new modification time is ignored when the bytes on disk are still that last write. Different bytes are not saved, and a toast says the file changed on disk. The file is saved locally and still needs Stage and Commit. **Undo** (`edit-undo-symbolic`, Ctrl+Z) and **Redo** (`edit-redo-symbolic`, Ctrl+Shift+Z and Ctrl+Y) are standard header buttons on the left of the path. They stay visible in the file header, including when no file is selected, and are disabled when there is nothing to undo or redo. Undo, Redo, Back, Forward, Index, Versions, and Viewer / Split / Editor share one hover: the fill eases lighter over 160ms, a press goes further, and Index, Versions, and the active view mode stay filled while on. A disabled button keeps that resting fill. Image and PDF Fit, Fill, zoom, and page buttons use the same hover. Versions Older, Newer, Commit message, and Copy do too. The path control eases its own fill when it can open Worklist. The file header stays up in that empty selection. **Versions** is hidden until a file is open. Typing the next character leaves them enabled while auto-save is still waiting. The undo stack is what enables them, including after the write. Undoing back to the opened document turns Undo off and leaves Redo available. In Split, Undo and Redo sit at the left of the editor half. Markdown Preview hides Undo, Redo, and Versions. Opening Tools on a markdown file hides Versions, and hides Undo and Redo unless Editor is showing. Closing Tools keeps Undo and Redo hidden until they sit on the editor half, so they do not appear beside Index. Undo still survives the write and switching files until that path is in a successful commit. Quitting and opening that file again restores Undo and Redo in those same groups when the file still matches the saved baseline. A file changed outside this editor keeps its text and drops that history. When the markdown Preview is at least 640px wide and Tools is closed, Index is a panel (Preview shrinks). Split uses the Viewer half of the work page. When Tools is open or Preview is narrower, Index is a temporary overlay over Preview and hides 200ms after the pointer enters Preview/Editor or leaves Index. **Versions** (header toggle at the far right of the file header, after Viewer / Split / Editor when that cluster is shown, or right-click a file) opens a Before/After view of this path versus **Current** (the worktree). Hovering Viewer / Split / Editor widens that cluster toward the path; Versions stays at the far right and is not part of that cluster. While Tools is open, Versions stays at the far right of the file header. It is not a Tools control. It stays on only while that file is selected; clicking another file or clearing the tree selection closes it. The left pane has no Then heading; Older/Newer and the date-sorted dropdown sit on the left of Before and jump commits. Commit message and Copy sit on the right of Before. Framed **Close** sits on the right of After, in the slot **Edit** uses, and **Edit** stays hidden while Versions is open. Before/After uses the same half as markdown Split, and the divider is Before’s inner edge, so Current does not jump a pixel. If the selected commit matches Current, it opens the prior commit. **Commit message** (Ctrl+I while Versions is open) uses the History layout: date and short id, the subject, the message in that same type, then the short id (click copies the full id), the author, and **History** on the right. A close button sits at the top right of that card. Opening the card does not select the message, and Enter activates **History**. **History** switches to the History tab and opens that commit with its top against the bottom of the tabs. A **delta** icon immediately right of **Current** shows only changed lines (same GSettings `line-change-only` as Preferences; tooltip “Show line changes”). The same control sits immediately right of **After** on GitHub and History Before/After. Confirmed **Copy to current file?** names the commit and says to open the GitHub tab to commit. Enter confirms **Copy**. Escape cancels. Then the Files editor shows that content. Close or Escape or toggle off returns to the editor. Right-click **Properties** shows name, type, size, location, modified/accessed, permissions, owner, and group (read-only). Folders have Properties, not Versions. History stays the whole-repo log. Create/delete/copy/paste/rename/drop are jailed off `.git`. OS copy/paste and drop accept files **and folders** (`FileList` and `text/uri-list`, including Nautilus); the dest stays inside the worktree (never `.git`; never `.git-mgr` except files saved under `.git-mgr/data/`; dest symlink escape is refused; copy, not move). Right-click **Paste** is enabled when that OS clipboard or in-app Copy has files (the row stays listed). After deselect (empty list), Paste lands in the worktree root, not the last folder. Clicking empty space **inside the Files list** (not a row, not outside the list) deselects; Escape still deselects. While dragging, a folder under the pointer uses the selected row style and expands after 1 second; a 2px insertion line shows where a copy would land (that file’s parent, or the list end / worktree root). The list outline remains. Ctrl+V is the tree Paste action only while the Files tree is focused (it does not steal editor or Tools paste). |
| **GitHub** | Unstaged / staged / conflicts, composer, confirmed commit. Confirmed **Undo last commit** (unpublished tip only — Ahead or no upstream; hidden when published Even/Behind/Diverged or classify fails; files stay staged; overlapping uncommitted edits are stashed; subject and comment return to the composer) on the clean page and above the composer. An empty **Commit subject** or **Commit comment** shows a gray suggestion from the staged files, in that same dim color. Leaving a field empty commits that suggestion. Typing replaces only that field. The gray suggestion uses the same size and the same insets as typed text. A gray edit icon at the top right copies that suggestion in. After the field has text, that icon becomes reset, in the same gray, and clears the field back to the gray suggestion. The comment box keeps that height while you edit. **Commit** stays at the bottom right. **Ctrl+Enter** asks **Commit to {branch}?** (or **Create the first commit?**). That dialog does not repeat the staged files, the merge, or the subject and comment. A conflict, a merge, or nothing staged keeps the field names. While conflicts remain, the commit box stays visible and disabled, and says **Resolve conflicts to commit.** **Conflicts** shows a yellow caution icon. Unstaged and Staged collapse to **Files Pending Commit (N)**. **Conflicts**, **Files Pending Commit**, **Unstaged**, and **Staged** leave a 12px gap above each header after the first one showing. An open merge with no staged files still commits after you enter a subject. A staged rename is one **Renamed** row, and the suggestion uses **rename**. An add and a delete of two different files stay add and remove. The top of this tab shows **Repository Management** with a dropdown arrow. Click it, or press **Ctrl+Shift+G**, to open the account page, signed in or not. When that page is open and there are files to commit, the arrow points up and the same control closes the page. With nothing to commit, the page stays open. Signed out, that page still shows the store location and **About** (with **Edit**). **Sign in with GitHub** sits below **About**. A repository on GitHub keeps that button in the accent color, using the same 34px button as **GitHub Center**. A repository only on this computer shows **Sign in with GitHub (optional)** with no accent. With **GitHub Account** off, **Sign in with GitHub** and **Open from GitHub** are hidden. When nothing is left to commit, including after a stash, **Repository Management** stays open on the GitHub tab. **Create & Push** for a repository that is not on GitHub uses **Name**, **Owner**, **About**, and **Private** in **GitHub Center**. **Create & Push** opens the progress window immediately. It shows **Checking repository name**, then **Creating repository**, then **Pushing** with the count and the time left. **Cancel** or closing the window stops the upload. If the connection drops, the window closes and says the connection was lost. **Ctrl+Shift+O** still opens **GitHub Center**. When you are signed in and there are no pending file changes, the GitHub account page stays open. **Undo last commit** and **Stashed** stay visible under that page. Pending files close it and return to Unstaged / Staged. A repository on GitHub keeps the GitHub logo unless `{workdir}/.git-mgr/data/icon.svg` is a valid SVG, in which case that file is the logo. A repository only on this computer uses the Git Manager icon the same way. Clicking the logo runs **Change icon** and copies a picked SVG only to `.git-mgr/data/icon.svg`. A spacer matching **⋯** keeps that logo centered. The **⋯** menu holds **Change icon**, **Icon AI Prompt**, and **Icon Info**. **Icon AI Prompt** copies the prompt text from `.git-mgr/data/README.md`, without the fence marks. Each **⋯** row shows an icon beside its name. Opening the repository writes `.git-mgr/data/README.md` in the background when that file is missing or already carries the Git Manager banner. A README you wrote yourself is left alone. **Icon info** closes this page and GitHub Center, writes `.git-mgr/data/README.md`, switches to Files, and opens that file in Markdown Preview. With no cloned repository it says to open one. Under it, the same designation as **GitHub Center** sits above **About**: **Local Repository**, or **Public** / **Private** with **On device** (a listed GitHub repository that is not cloned is **Cloud stored** in **GitHub Center**). **About** uses the same framed box as **GitHub Center**. The text stays fixed until **Edit**. That click turns the same box into a field and the button into **Save**, with **Cancel** beside it. **Cancel** drops the unsaved text. Arrow keys move the cursor in that field. On the GitHub tab the box is 50% taller than in **GitHub Center**. **Push** on that tab uses the same button as **Pull / Push** there. That **Push** opens **GitHub Center**. **Open** and **Pull / Push** are the same width. When every commit is already on GitHub the button reads **All commits Pushed**. **Ctrl+Shift+P** does the same as **Push** on **Repository Management**: it opens **GitHub Center** and turns **Pull / Push** into highlighted **Confirm Push**. **Open** is not colored while that confirm is waiting. **Enter** runs that confirm. Clicking **Pull / Push** itself runs immediately when there is no conflict. Conflicts still ask in a dialog. While that push runs, the button stays inactive and its label is the count, such as **1 / 10**. A repository that is not on GitHub only opens the window. **Save** writes `.git-mgr/data/about.json`. When the repository is already on GitHub, **Save** also sends the description. If that send fails, the file stays (`pending`) and the box keeps that text until a later **Save** reaches GitHub. A repository that is not on GitHub yet sends the stored description when it is created. **Stars**, **Watching**, and **Forks** stay hidden until the repository exists on GitHub. **Ctrl+Shift+G** from any tab still opens the account slide-down (no Signed in as / This repository is…). The page contents start at the top and stay inside the left pane width (they do not widen the sidebar). The 64px mark stays heading/text color (it does not turn blue). When this view has a github.com remote, **Stars**, **Watching**, and **Forks** sit under About. The last values from `{workdir}/.git-mgr/github/about.json` show immediately, unless `.git-mgr/data/about.json` is still `pending` (that text stays). A `GET` still runs on first open (and Refresh) off the UI thread and updates that file. The description is not sent until **Save**. Not on tab enter. **Open from GitHub** sits under the Push button and opens this repository in the browser when there is a github.com remote (same allowlist as **Open on GitHub**; no API). One primary in that view (no second Pull button). First open of the signed-in slide-down may `ls-remote` off the UI thread (not GitHub tab enter / Ctrl+2); the control is disabled **Checking for updates** with a spinner while that runs. **Refresh** in **GitHub Center** runs that check again. The next legal step is **Pull N Commits** (**Pull** when that count is not known yet), **Push N Commits**, **Resolve conflicts**, or **GitHub Center** when that synced repository is already current (that button opens **GitHub Center**). That button keeps the width of the account column for every label. It shows **Pull N Commits** with the same count as **GitHub Center**. A refresh icon sits at the far right of that header while the page is open. **Ctrl+R** and **F5** run that refresh, and the same keys refresh **GitHub Center** while that window is open. **Pull** from this page fetches and merges without opening **GitHub Center**. **Push** still opens **GitHub Center**. **Cannot pull** (uncommitted files) continues with **Stage for commit** (stages the files, focuses the commit subject, and does not open **GitHub Center**). **Pull** while a merge is still open, and no file is conflicted, does not open an empty **Resolve conflicts**. Uncommitted files still use **Cannot pull**. A clean worktree, such as after that merged file is discarded, clears the merge and pulls. It does not show **Merge in progress**. After the conflicts from a pull are resolved and committed, Pull runs once more on its own. A file that merges cleanly is not opened as a conflict. When that upstream tip is already in the commit, the button leaves Pull. Confirmed **Pull** fetches then merges and toasts **Pull complete.** It does not auto-push. A fast-forward writes the upstream files into the worktree before the branch moves, so they show on **Files**. The GitHub tab stays empty. **Push** still confirms and is not a force. Create-and-push is unchanged. Suggested-action blue when the next step is Create-and-push, Pull, Push, or Resolve conflicts. The slide-down overlays **Undo last commit** and **Stashed** (those controls stay laid out; the account page uses the sidebar background so the animation is opaque). Switching repository (Ctrl+O) closes that view and shows Unstaged/Staged again. Sign out stays on the primary menu. **Undo last commit** and **Stashed** stay at the bottom of Unstaged/Staged. Hidden while Stashed files is open. The dialog shows a short summary, a snapshot of the commit message, and Files | Stash lists to the right of that snapshot (side by side when overlapping edits will be stashed). File rows match GitHub (basename, mime icon). The dialog is sized to its content and stays smaller than the window. Hidden while conflicted. Distinct from History **Restore**. After files are **staged**, two paths: **Commit** (composer) or **Stash all** under the Staged list (right-aligned; only those staged files; unstaged files stay; runs on the button, no dialog). A GitHub clone with no `user.name` uses remembered Name/Email if on file; otherwise the same Name and Email form as **Initiate Git** is shown. Each staged row has **Stash this file** (runs on the button; no dialog). Unstaged, Staged, and Stashed lists: Ctrl+click toggles, Shift+click ranges, right-click opens Stage / Unstage / Discard / Stash / Unstash / Delete / Edit in Files (Edit on one file). Two or more selected files replace Before/After with **N files selected** / Select one file to compare before and after. Right-click **Unstash** on two or more Stashed files uses **Which files to keep?** (Stashed / Latest) on those files only (same as **Unstash all**, not every stash). **Stashed** (right of Undo last commit, with a count) slides a file listing of every stashed path up over Unstaged/Staged; click again to return. **Undo last commit** is hidden while that view is open. When the last stash is applied, the view returns to Unstaged/Staged. **Unstash**, **Review each**, and composer-off-stash-page: [Unstash / Review each](#unstash--review-each). Row **Delete** removes that listed file only (confirmed; other files in the same stash stay). The last remaining file drops that stash. After-bar **Edit** is hidden on Latest. Stash save is hidden until something is staged, and while conflicted. A clean tree with saved stashes still shows that list. Unstaged rows: confirmed **Discard unstaged** (worktree ← index; untracked file is deleted). Confirmed **Discard all** under the Unstaged list (right-aligned; every unstaged path; staged files stay). Click a path for Before/After (jpg/png/bmp/svg/pdf show as an image or PDF page via hayro instead of the binary StatusPage, with Fit/Fill/Zoom and PDF page controls). After header: a **delta** icon (tooltip “Show line changes”) then, not History, Hunk staging is opt-in: After-header icon (tooltip **Manual hunk stage selection**) parses hunks and shows a floating nav at the bottom of the preview (**Stage hunk** / **Unstage hunk** / confirmed **Discard hunk**, Prev/Next). Clicking a file does not enter hunk mode. Whole-file + / − / Discard unstaged stay on the row. **Edit in Files** on unstaged and staged rows, and After-bar **Edit**, switch to Files, expand folders to that path, select the file, and open it. Merge conflicts stay on this tab. The Conflicts list selects a file. The preview shows **Local Commit Data** and **Pull Commit Data**. Each pane highlights what that commit added in green and removed in red against the merge base. The panes are not a diff of each other. **Local Commit Data** has the Git Manager mark. **Pull Commit Data** has the GitHub mark. **Use Local**, **Use Both**, and **Use Pull** are one group on the **Result** line, and **Use Both** sits on the compare split. **Use Both** then offers **Merge Order**: **Newest** or **Oldest**. **Merge Order** is centered. **Newest** writes the later commit first. **Oldest** writes the earlier commit first. The date of the commit written first is highlighted. In **Hunk selection**, that same color fills the line numbers of that commit only. **Hunk selection** on the Pull header is optional. **Use Local**, **Use Pull**, or **Use Both** keeps that section and moves to the next hunk. Kept lines show **+** and excluded lines show **-** beside the line. A **-** line is gray and italic. Removed fields stay red in the commit that removed them. **Result** underneath paints added text green. **Local** and **Pull** replace the current conflict block in Result. **Use Both** rebuilds that file from the merge base and keeps both edits, even when **Hunk selection** is off. A line one side removed stays out of Result when the other side did not change that line. The one you picked stays marked. **Stage resolution** matches those buttons, keeps the theme color, and stages Result with no dialog once every conflict marker is gone. When **Use both** was used and that file is still staged, the commit comment adds `merge commit <local> & <pull>` after the notes for the staged files. Other staged files keep those notes even if another path is still conflicted. Stashing the **Use both** file drops only the merge line. Files and History stay available. |
| **History** | Commit expander list, Before/After (delta icon right of After; jpg/png/bmp/svg/pdf show as an image or PDF via hayro, with Fit/Fill/Zoom, pinch, and stacked PDF scroll), Restore (confirmed, one local branch) |

A repository opens on **Files**. Live refresh does not change the tab. Switching repository or Tools session restores that worktree's last tab, file, and that file's vertical scroll; they do not carry over from the previous repo. History commits load when that tab is shown (not on every session switch). The list shows a window of newest commits and loads older pages as you scroll. A pending dot on the GitHub tab means uncommitted work while another tab is showing. A new merge conflict opens GitHub and shows **Local Commit Data** and **Pull Commit Data**. Each pane highlights what that commit added in green and removed in red against the merge base. The panes are not a diff of each other. **Local Commit Data** has the Git Manager mark and **Pull Commit Data** has the GitHub mark. Each shows that commit's date at the top right. **Edit** is not on those headers. **Line change** and **Hunk selection** sit to the right of **Result**. **Local**, **Use Both**, and **Pull** are grouped and vertically centered on the **Result** line, with **Use Both** on the compare split. **Local** shows the Git Manager mark and **Pull** shows the GitHub mark. **1** keeps Local, **2** writes Newest, **3** writes Oldest, and **4** keeps Pull. **Ctrl+H** turns **Hunk selection** on or off. Left and Right move between hunks. **1** through **4** place the first line of the field just chosen at the top of **Result**. Left and Right do the same for the hunk they select. The move waits until that text is laid out, so it does not stop short or run past the field. **Use Both** keeps its title and shows the date-order arrow of **Newest** or **Oldest** after that order is chosen. Those buttons use the same arrows. Up and Down move between conflict files. **Result** is 45% of the preview height and follows the window size. Choosing **Local**, **Use Both**, or **Pull**, or moving between hunks, leaves a line that is already on screen where it is. Selecting an unstaged or staged file leaves the conflict preview and shows that file. Deselecting leaves the preview empty and does not open the conflict. The conflict row stays highlighted while that resolution is open. A refresh does not reload it. **Hunk selection** is optional. A choice moves to the next hunk. Kept lines show **+** and excluded lines show **-**. A **-** line is gray and italic. Removed fields stay red. **Result** under that compare paints added text green. **Use Both** rebuilds that Result from the merge base and keeps both edits, with **Hunk selection** off or on. A line one side removed stays out when the other side did not change that line. **Local** and **Pull** still replace one conflict block. Files and History stay available.

### Unstash / Review each

GitHub **Stashed files** (writes: [SECURITY.md](./SECURITY.md)):

| Verb | Rule |
|------|------|
| **Unstash** | Prompts only when that worktree path was edited after the stash. A matching path applies without a dialog |
| Row **Unstash** (diverging path) | Always one-file Stashed vs Latest (date and size) for that path; not the batch **Which files to keep?** dialog |
| **Review each** | **Unstash all** with several diverging files stays open until Keep or Unstash on each path. Escape leaves the stash in place. Live Git refresh does not dismiss the view |
| Stashed files page | The commit composer is not on this page |

The local-branch dropdown is on the HeaderBar (walks a ref; does not checkout or fetch).

## Tools pane

F4 / Ctrl+] (or the HeaderBar tools button) opens a right overlay of VTE tabs (`$SHELL` in the worktree). Hide with F4, Ctrl+], or last-tab close. Esc on the pane chrome still hides it. While the terminal has the keyboard, Git Manager shortcuts wait and keys, including Esc, go to the program running there. **Ctrl+]** closes the pane. Clicking outside the terminal gives the keyboard back and leaves the pane open. New tab, Close tab, Switch session, and Maximize wait until the keyboard leaves the terminal. Terminal Copy, Paste, and Select All stay on the terminal. The pane chrome starts with a maximize control (`focus-legacy-systray-symbolic`, mirrored at rest and original when maximized) then New tab, then tabs. A single open tab still paints as a tab (title-sized pill, not a full-width title). **Ctrl+Shift+}** opens the pane maximized (or restores half width if it is already covering). Selecting a file that paints Files, GitHub, History, or Stashed preview restores half width (it does not hide the pane). Markdown files keep the last Viewer / Split / Editor choice. On Split, Preview holds its place while Tools opens or closes and the Editor slides with the pane. Viewer-only and Editor-only fill the space beside Tools. While Tools is open, the markdown **Index** is a temporary overlay (open it from the header button or Ctrl+I; it hides when the pointer leaves). **Ctrl+Shift+T** new tab. **Ctrl+Shift+W** closes the selected Tools tab (confirmed if a command is still running). Right-click a tab (Shift+right-click when a TUI captures the mouse) for the GNOME Terminal menu: **Copy**, **Copy as HTML**, **Paste**, **Select All**. **Ctrl+Shift+C** / **Ctrl+Shift+A** (and **Shift+Insert** paste) match that app. **Ctrl+Shift+V** pastes only while the terminal is focused; otherwise it toggles Versions. **Ctrl+=** cycles worktrees that have an active session (**Switch session**). With three or more, the list is last-access order (current session first, like Alt+Tab). Keep Ctrl held and press **=** to move the highlight; release Ctrl to switch (Enter or a click still work). Unviewed completed tasks jump first (even when the session list would otherwise open). A foreground command (not the idle `$SHELL`) pulses **Switch session** and spins the Ctrl+O ring like a dial. When that task finishes (PTY still open), a desktop notification, in-app toast, and the system `complete` sound fire so you can switch session. An accent dot on the **right of the path text** in the HeaderBar path button (Ctrl+O), a matching dot to the left of that repo's icon in the Switch session list, and a pulsing accent glow on that repo's ring (Ctrl+O and Switch session) stay until you open it. Ctrl+O worktree rows keep the icon glow only (no extra left complete-dot). Trust for the PTY: [SECURITY.md](./SECURITY.md).

## Primary menu

| Verb | Network? | Notes |
|------|----------|--------|
| **Open Repository** | No | Below Light / Dark / Follow System. Same as **Ctrl+O**: toggle the HeaderBar repository list |
| **Archived Repositories…** | No | Opens the archives page. Signed out, **Ctrl+Shift+O** opens that page with **Sign in**. The footer row **Archived Repositories** (`N archives`) is not part of the GitHub list |
| **Archive** | No | With a repository open. Writes `{projects}/archives/{name}.zip` |
| **Archive and Close** | No | Same zip, then trash the worktree only after the zip verifies. Uncommitted changes are kept out of a commit; the dialog warns |
| **Export Repository…** | No | With a repository open. Save dialog proposes `{name}.zip`. Packs off the UI thread: sanitized `.git/` (no hooks, reflogs, or credential helpers), worktree files that are not ignored, and `.git-mgr/data/**` stored first (icon, About, README), even when that folder is untracked or excluded. Does not pack `github/`, `library.json`, `worklist/undo.json`, or tokens. A zip larger than 24.9 MB asks you to cancel, save anyway, or export without Git history. Cancel and a failed pack leave no partial zip. A closed archive can be copied as-is, or streamed without `.git/**` and without recompressing. A symlink inside the worktree is stored as the target's bytes under the link path. A directory link copies that tree. A link is skipped when its target is outside the worktree, under `.git/`, under `.git-mgr/` (including `data/`), ignored or excluded, broken, or part of a cycle. The toast says how many. The zip has no symlink entries |
| **Sign in with GitHub** / **Sign out** | Explicit only | Device flow; tokens in libsecret. Not on startup. The one-time code is a monospace block with a copy icon; the icon shows Copied, then returns. An explicit GitHub action renews an expired user access token with the saved refresh token and retries that action once. Open, timers, tab enter, and file watch do not. A rejected refresh token, or a saved token that cannot be renewed, shows a toast that the GitHub session is invalid. A git failure that never sent the saved token does not. That toast can be clicked. That opens **GitHub Center** with **Fix sign-in error** at the top right. That button asks you to sign out and sign in again. That confirm dialog uses the same alert size as **Sign in with GitHub** |
| **GitHub** | Explicit list | Signed in only (replaces Signed in as …). Same as the Ctrl+O GitHub button: catalog dialog. **Ctrl+Shift+O** |
| **Preferences** | No | One page: Display (line numbers, **Show Index**, wrap), Repository (projects folder, **Pin root README.md**), **GitHub Account** (off signs out and blocks sign-in). No client ID field. Sign-in uses the public client ID shipped in the app. An empty packager option does not remove it. A different non-empty packager ID replaces it. Markdown Split scrolling stays synchronized. **Show line changes** stays off until Ctrl+L or the preview delta button |

## Shortcuts

| Key | Action |
|-----|--------|
| Ctrl+1 / Ctrl+2 / Ctrl+3 | Files / GitHub / History tab |
| Ctrl+Shift+G | **Repository Management** (account page), signed in or not. Closes that page when it is open and there are files to commit |
| Ctrl+R / F5 | Refresh. While **Repository Management** is open, re-check Pull / Push. While **GitHub Center** is open, refresh that list and the same check. The Tools terminal keeps both keys |
| Ctrl+O | Toggle repository list |
| Ctrl+Shift+O | GitHub catalog when signed in. With **GitHub Account** on and signed out, the chord opens with no repositories and **Sign in** starts the normal sign-in dialog. After sign-in from that chord, **Preparing GitHub** crossfades into **GitHub Center** in the same window. Other sign-ins still close **Preparing GitHub** when the cache write finishes. The window matches **GitHub Center**, with the GitHub mark at the top, a progress bar, and a time estimate while it writes the `.git-mgr` GitHub cache. Opening **GitHub Center** refreshes the list in the background and leaves the scroll position and the selected row where they are. **Enter** confirms **Confirm Push**. **Escape** and a second **Ctrl+Shift+O** close **GitHub Center**, including after **Push** from **Repository Management** |
| F9 / Ctrl+[ | Toggle left sidebar |
| F4 / Ctrl+] | Toggle Tools pane. While the terminal has the keyboard, F4 goes to the terminal and Ctrl+] still closes the pane. Clicking outside the terminal gives the keyboard back |
| Ctrl+Shift+} | Open Tools maximized / restore half width |
| Ctrl+Shift+T | New Tools tab |
| Ctrl+Shift+W | Close selected Tools tab |
| Ctrl+Shift+C / Ctrl+Shift+A | Tools Copy / Select All |
| Ctrl+Shift+V | Toggle **Versions** for the open file. While the Tools terminal is focused, this pastes |
| Shift+Insert | Tools Paste |
| Ctrl+= | Cycle Tools sessions (completed tasks first). With three or more, keep Ctrl held and press = to move in the list; release Ctrl to switch |
| Ctrl+Alt+1 / Ctrl+Alt+2 / Ctrl+Alt+3 | Markdown Viewer / Split / Editor. The choice stays for every markdown file, including after Ctrl+= |
| Ctrl+I | Toggle markdown heading Index (header button). Hidden in Editor. While **Versions** is open, the same chord opens or closes **Commit message** |
| Ctrl+L | Toggle **Show line changes** on GitHub, History, and Versions previews. While the Tools terminal is focused, the terminal keeps Ctrl+L |
| Ctrl+B | Open or close **Worklist** (no file selected and at least one uncommitted file, or two or more while a file is open, or any stored pin). Pinned files stay at the top in pin order, including after a commit. Other rows are newest worktree modification first; the same time keeps path order. While **Versions** is open, the same chord opens or closes the commit list instead. Up and Down move the highlight and scroll the list with it. Enter opens that row. Escape closes the list. **Delete** unpins the hovered or highlighted row. While the list is open, **Copy path** sits to the left of **Clear all Pins**. Click it, or press **Ctrl+C**, to copy that row (`./<rel>`), or the open file when no row is highlighted. The icon then shows **Copied**. **Undo** and **Redo** stay in the header while the list is open, so the path button does not jump. Closing the list gives **Ctrl+C** back to the Files tree and the editor. The Tools terminal keeps **Ctrl+C** |
| Ctrl+Shift+. | On the **Files** tab, pin or unpin the open file. While **Worklist** is open, pin or unpin the hovered or highlighted row. The Tools terminal keeps the chord |
| Alt+Left | Older version while **Versions** is open. Otherwise, markdown Preview Back (header Back, or mouse Back). The Back button shows in Preview and in Split, and does nothing in Editor |
| Alt+Right | Newer version while **Versions** is open. Otherwise, markdown Preview Forward (header Forward, or mouse Forward). The Forward button shows in Preview and in Split, and does nothing in Editor. Opening a different file clears Forward |
| Enter | While **Versions** is open and the commit list is closed, copy that version into the current file. While the list is open, Enter jumps to the highlighted commit. The Tools terminal, the commit composer, Find, and Filter files keep Enter |
| Ctrl+S | Flush the open Files-tab buffer now (auto-save also runs after a quiet moment and on leave) |
| Ctrl+Z | Undo the open Files-tab buffer (one step per group, such as a typed word). Kept when switching files, and after quit in those same groups when the file still matches the saved baseline, until that path is in a successful commit |
| Ctrl+Shift+Z / Ctrl+Y | Redo the open Files-tab buffer |
| Ctrl+F / Ctrl+H | Find / Replace (the buffer auto-saves; this does not stage) |
| Ctrl+Shift+F | Filter files. Switches to the Files tab and focuses that field from any tab |
| Letters | On the Files list, type the start of a visible file or folder name. The same letter again moves to the next match. After one second the next letter starts a new name. The editor, Find, and Filter files keep what you type |
| Ctrl+Enter | Confirm commit (GitHub tab composer) |
| Ctrl+N / Ctrl+Shift+N | New file / New folder on the Files tab. The button tooltips include those shortcuts. The name field is focused, so you can type and press Enter to create. While **Open Repository** is open, **Ctrl+Shift+N** runs **Create New** instead of New folder |
| F2 | Rename (Files) |
| Ctrl+scroll / pinch | Zoom image or PDF preview |
| PageUp / PageDown | PDF previous / next page |
| + / − / 0 | Zoom in / out / Fit (image or PDF preview focused) |
| F11 | Fullscreen |
| Esc | Close picker, hide Tools, or deselect in the active tab |

Help overlay: Ctrl+? / F10 menu. Trust and writes: [SECURITY.md](./SECURITY.md).

## Document history

| Version | Notes |
|---------|--------|
| 0.1.418 | **Archive**, **Archive and Close**, and archive row actions Restore, Export, Show in Files, and Delete Archive (2026-10-05) |
| 0.1.417 | **Export Repository…** skips a symlink into `.git/`, `.git-mgr/`, or an ignored path (2026-10-05) |
| 0.1.416 | **Export Repository…** stores an in-worktree symlink as the target's bytes. Outside, broken, and looping links are skipped and counted on the toast (2026-10-05) |
| 0.1.415 | **Export Repository…** saves `{name}.zip` off the UI thread. Over 24.9 MB asks to cancel, save anyway, or export without Git history (2026-10-05) |
| 0.1.414 | **Icon AI Prompt** copies the prompt text, not the fence. The **⋯** rows show an icon beside each name (2026-10-05) |
| 0.1.413 | **Icon AI Prompt** copies the AI prompt fence from `.git-mgr/data/README.md` (2026-10-05) |
| 0.1.412 | Opening a repository writes `.git-mgr/data/README.md` in the background unless that file is yours. **Icon AI Prompt** copies the filled prompt (2026-10-05) |
| 0.1.411 | Deleting `icon.svg` restores the themed repository marks. The Files `.git-mgr` row uses the Git Manager icon (2026-10-05) |
| 0.1.410 | A cloned GitHub Center list row and the **On this computer** row show `icon.svg` at 16px. A cloud row keeps the GitHub mark (2026-10-05) |
| 0.1.409 | The logo is **Change icon** and stays centered beside **⋯**. **Icon info** writes `.git-mgr/data/README.md` and opens it in Markdown Preview (2026-10-05) |
| 0.1.408 | The repository logo runs **Choose SVG…**. **⋯** holds **Change icon**, **Choose SVG…**, and **Reveal in Files**. Repository Management paints `icon.svg`. Files lists `.git-mgr/data/**` only (2026-10-05) |
| 0.1.407 | **Choose SVG…** copies a picked SVG only to `{workdir}/.git-mgr/data/icon.svg`. Other files and non-SVG picks are refused (2026-10-04) |
| 0.1.406 | **Change icon** opens the embedded how-to in the Files preview. It does not edit or write a file (2026-10-04) |
| 0.1.405 | A cloned repository shows `{workdir}/.git-mgr/data/icon.svg` on the Open Repository row and the GitHub Center logo when that file is valid. Missing, invalid, oversize, and external-reference files keep the themed icon. Conflict marks stay the Git Manager and GitHub marks (2026-10-04) |
| 0.1.404 | The commit confirm asks **Commit to {branch}?** It does not repeat the staged files, the merge, or the message (2026-10-04) |
| 0.1.403 | **Use Both** leaves out a line one side removed when the other side did not change that line (2026-10-04) |
| 0.1.402 | **Use Both** rebuilds Result from the merge base and keeps both sides of every change, even when **Hunk selection** is off. **Local** and **Pull** still replace one conflict block (2026-10-04) |
| 0.1.401 | **Result** puts the chosen field's first line at the top after the text is laid out (2026-10-04) |
| 0.1.400 | **Result** scrolls to the chosen or selected field and does not jump to the top first (2026-10-04) |
| 0.1.399 | **1**–**4** rewrite **Result** without a scroll to the top and back (2026-10-04) |
| 0.1.398 | **Ctrl+H** toggles **Hunk selection**. Left and Right move hunks. **1**–**4** keep the **Result** scroll (2026-10-04) |
| 0.1.397 | **Result** is 45% of the preview. A hunk choice does not move a line that is already on screen (2026-10-04) |
| 0.1.396 | **Result** stays one third of the preview and follows the window size (2026-10-04) |
| 0.1.395 | **Use Both** shows a date-order arrow. **Result** is one third of the preview height (2026-10-04) |
| 0.1.394 | **5** toggles **Hunk selection**. **Use Both** shows **Newest** or **Oldest**. **Result** grows with the window (2026-10-04) |
| 0.1.393 | **Local** and **Pull** show their marks and sit centered. **1**–**4** assign Local, Newest, Oldest, and Pull. Up and Down move between conflict files (2026-10-04) |
| 0.1.392 | The **Merge Order** line-number color sits on that line (2026-10-04) |
| 0.1.391 | In **Hunk selection**, **Merge Order** colors the line numbers of the commit written first (2026-10-04) |
| 0.1.390 | **Merge Order** is centered. The date of the commit written first is highlighted (2026-10-04) |
| 0.1.389 | Conflict headers show the commit date instead of **Edit**. **Line change** and **Hunk selection** sit beside **Result** (2026-10-04) |
| 0.1.388 | **Use Both** offers **Merge Order**: **Newest** or **Oldest**, by commit date (2026-10-04) |
| 0.1.387 | **Use Both** offers **Local commit** or **Pull commit** for which side is written first (2026-10-04) |
| 0.1.386 | The gap between **Conflicts**, **Files Pending Commit**, **Unstaged**, and **Staged** is 12px (2026-10-04) |
| 0.1.385 | **Conflicts**, **Files Pending Commit**, **Unstaged**, and **Staged** leave a gap between headers (2026-10-04) |
| 0.1.384 | While conflicts are open, Unstaged and Staged collapse to **Files Pending Commit (N)**. The commit box says **Resolve conflicts to commit.** (2026-10-04) |
| 0.1.383 | **Conflicts** shows a yellow caution icon. The commit box stays visible and disabled until conflicts are resolved (2026-10-04) |
| 0.1.382 | Deselecting a file on **GitHub** leaves the preview empty. The conflict row stays highlighted, and a refresh does not reload that resolution (2026-10-04) |
| 0.1.381 | Selecting an unstaged or staged file on **GitHub** leaves the conflict preview (2026-10-04) |
| 0.1.380 | **Use Both** is centered on the compare split from the **Result** line (2026-10-04) |
| 0.1.379 | **Use Local**, **Use Both**, and **Use Pull** stay on the **Result** line, with **Use Both** on the compare split (2026-10-04) |
| 0.1.378 | **Use Local**, **Use Both**, and **Use Pull** are grouped, with **Use Both** on the compare split. Local shows the Git Manager mark and Pull shows the GitHub mark (2026-10-04) |
| 0.1.377 | A line marked **-** is gray and italic (2026-10-04) |
| 0.1.376 | A hunk choice moves to the next hunk. Kept lines show **+** and excluded lines show **-** (2026-10-04) |
| 0.1.375 | Italic marks only the added text excluded by **Hunk selection**. Removed fields stay red (2026-10-04) |
| 0.1.374 | Optional **Hunk selection** keeps one section from Local or Pull. The side you do not keep is italic (2026-10-04) |
| 0.1.373 | Local and Pull each highlight adds and deletes against the merge base. The panes are not a diff of each other (2026-10-04) |
| 0.1.372 | Local and Pull each show added text in green and the other side's removed text in red (2026-10-04) |
| 0.1.371 | Local Commit Data and Pull Commit Data paint added text green and deleted text red (2026-10-04) |
| 0.1.370 | After conflicts are resolved and committed, Pull runs again. Clean files stay out of the conflict list (2026-10-03) |
| 0.1.369 | **Pull** after a discarded merge file clears that open merge and pulls. It does not show **Merge in progress** (2026-10-03) |
| 0.1.368 | **Pull** during an open merge with no conflicted files shows **Merge in progress** or **Cannot pull**, not an empty **Resolve conflicts**. A clean merge commits after a subject is entered (2026-10-03) |
| 0.1.367 | The commit comment lists staged files and, while a **Use both** file is staged, adds `merge commit <local> & <pull>`. A leftover conflict does not clear those notes (2026-10-03) |
| 0.1.366 | Stashing the **Use both** file drops only the `merge commit` line. The note for the files still staged stays (2026-10-03) |
| 0.1.365 | The `merge commit` comment line stays only while a **Use both** file is still staged (2026-10-03) |
| 0.1.364 | **Stage resolution** stages without a dialog. **Use both** adds `merge commit <local> & <pull>` to the commit comment (2026-10-03) |
| 0.1.363 | Local and Pull use the system highlight. Result paints added text green (2026-10-03) |
| 0.1.362 | The picked **Use local**, **Use pull**, or **Use both** stays marked. **Stage resolution** keeps the theme color (2026-10-03) |
| 0.1.361 | Merge conflict **Result** sits under the compare. **Use local**, **Use pull**, and **Use both** fill one conflict at a time (2026-10-03) |
| 0.1.360 | Merge conflicts stay on the GitHub tab. The preview compares **Local Commit Data** and **Pull Commit Data** (2026-10-03) |
| 0.1.359 | **Cannot pull** is narrower. **Stage for commit** stages the files and focuses the commit subject. **GitHub Center** stays closed (2026-10-03) |
| 0.1.358 | The gray suggestion lines up with typed text. The comment box keeps its height while editing. Reset is the same gray as edit (2026-10-03) |
| 0.1.357 | The commit suggestion matches the typed size. **Commit** stays at the bottom right. Reset clears an edited field (2026-10-03) |
| 0.1.356 | The commit suggestion icon sits beside the field. Typing and delete work in **Commit subject** and **Commit comment** (2026-10-03) |
| 0.1.355 | An edit icon copies a commit suggestion into that field. An add icon places the cursor when nothing was generated (2026-10-03) |
| 0.1.354 | A staged rename is **Renamed**, and the commit suggestion uses **rename**. An add and a delete of two different files stay add and remove (2026-10-03) |
| 0.1.353 | An empty **Commit subject** or **Commit comment** shows a gray suggestion from the staged files and commits that text. Typing replaces only that field (2026-10-03) |
| 0.1.352 | **Ctrl+R** and **F5** refresh **Repository Management** and **GitHub Center**. **Pull** from **Repository Management** does not open **GitHub Center** (2026-10-03) |
| 0.1.351 | The **Repository Management** refresh icon sits at the far right of that header (2026-10-03) |
| 0.1.350 | **Repository Management** Pull / Push matches **GitHub Center**, including **Pull N Commits**. A refresh icon shows while that page is open (2026-10-03) |
| 0.1.349 | **Repository Management** Pull / Push keeps one width for every label (2026-10-03) |
| 0.1.348 | **Refresh** re-checks Pull for the open repository and the clone you are viewing. A fast-forward writes those files into **Files** and leaves the GitHub tab empty (2026-10-03) |
| 0.1.347 | An explicit GitHub action renews an expired user access token once and retries. A rejected refresh token still asks to sign out and sign in (2026-10-03) |
| 0.1.346 | The keyboard leaves the Tools terminal when you click outside it. Ctrl+] closes the pane (2026-10-03) |
| 0.1.345 | While the Tools terminal has the keyboard, Git Manager shortcuts wait, including Esc. Alt+Esc leaves the terminal and keeps the pane. Ctrl+] closes it (2026-10-03) |
| 0.1.344 | Markdown Preview prose stops at 46rem (506pt, about 675px at the usual text scale) and stays centered in a wider pane (2026-10-03) |
| 0.1.343 | **Enter** on a Files folder opens or closes it (2026-09-27) |
| 0.1.342 | Files auto-save still writes keystrokes typed while the previous save is noticed on disk (2026-09-27) |
| 0.1.341 | The Files list jumps to a visible name as you type it. The same letter moves to the next match. A one-second pause starts a new name (2026-09-27) |
| 0.1.340 | Worklist keeps **Undo** and **Redo** in place. **Enter** on a Files row edits that file. **Esc** returns to the file list (2026-09-27) |
| 0.1.339 | An empty repository shows **Empty Repository** in the Files list, with File (Ctrl+N) and Folder (Ctrl+Shift+N). Opening it replaces the previous file rows (2026-09-27) |
| 0.1.338 | **Create New** on Open Repository makes a folder in the projects folder, then **Initiate Git**. **Ctrl+Shift+N** does that while the list is open, and New folder on the Files tab when it is closed (2026-09-27) |
| 0.1.337 | A save from another program reloads a clean Files editor, an open image or PDF, and the Files list. Unsaved typing stays (2026-09-27) |
| 0.1.336 | After-bar **Edit** opens the file on the Files tab. Before does not repeat Show line changes or hunk staging. Versions Older and Newer use After’s linked circular style (2026-09-27) |
| 0.1.335 | GitHub Before and After headers use the same linked circular tools (2026-09-27) |
| 0.1.334 | Reopening a file restores **Undo** in the same groups as the open editor, not one step per letter (2026-09-27) |
| 0.1.333 | Opening a file restores **Undo** and **Redo** when the file still matches the saved baseline (2026-09-27) |
| 0.1.332 | **Undo** and **Redo** hide while **Worklist** is open. The Files pin and change-dot sit at the right edge of the row (2026-09-27) |
| 0.1.331 | Worklist **Copy path** shows **Copied** after **Ctrl+C**. The Files pin is smaller. The change-dot matches the GitHub tab dot (2026-09-26) |
| 0.1.330 | Worklist **Copy path** sits left of **Clear all Pins**. **Ctrl+C** copies that path while the list is open (2026-09-26) |
| 0.1.329 | Files rows keep a pin column and a change-dot column on the right. Empty columns stay the same width (2026-09-26) |
| 0.1.328 | The focus ring stays on **Push** when **Repository Management** opens, including after a commit (2026-09-26) |
| 0.1.327 | **Enter** runs **Push** after **Ctrl+Shift+G**, the **Repository Management** button, and **Ctrl+2** when that page opens on a clear worktree (2026-09-26) |
| 0.1.326 | Opening **Repository Management** makes **Push** the button **Enter** runs (2026-09-26) |
| 0.1.325 | A commit, and opening **Repository Management**, clears the selected file preview (2026-09-26) |
| 0.1.324 | **Escape** and **Ctrl+Shift+O** close **GitHub Center** after **Repository Management** Push (2026-09-26) |
| 0.1.323 | A push leaves the **Push** button inactive and shows the count on it, such as **1 / 10** (2026-09-26) |
| 0.1.322 | **Enter** confirms **Confirm Push**. A **GitHub Center** refresh keeps the list where it is (2026-09-26) |
| 0.1.321 | **Open** and **Pull / Push** share the row equally. Idle copy is **All commits Pushed**. **Ctrl+Shift+P** matches **Repository Management** Push. **Enter** confirms that push (2026-09-26) |
| 0.1.320 | **Pull / Push** with no conflict runs without a confirm dialog. **Push** from **Repository Management** turns that button into highlighted **Confirm Push**. **Open** is not colored then (2026-09-26) |
| 0.1.319 | **Create & Push** opens the progress window immediately and shows each step. **Cancel** or closing the window stops it. A lost connection is reported (2026-09-26) |
| 0.1.318 | The **Create & Push** progress window is a fixed larger size, the status stays centered, and it closes when the push finishes (2026-09-26) |
| 0.1.317 | The **Create & Push** progress window is shorter, with the status centered. A push or fetch that GitHub rejects for credentials, or a saved token that is not a GitHub token, opens the invalid-session notice (2026-09-26) |
| 0.1.316 | A repository only on this computer uses the Git Manager icon. A repository on GitHub keeps the GitHub mark (2026-09-26) |
| 0.1.315 | **Refresh** removes a github.com remote when that repository is gone from the account (2026-09-26) |
| 0.1.314 | **Create & Push** shows a progress window with an estimate of the time left (2026-09-26) |
| 0.1.313 | **Create & Push** in **GitHub Center** asks for **Name**, **Owner**, **About**, and **Private**. The separate create window is gone (2026-09-26) |
| 0.1.312 | With **GitHub Account** off, **Sign in with GitHub** and **Open from GitHub** are hidden. A GitHub tab with nothing left to commit keeps **Repository Management** open (2026-09-26) |
| 0.1.311 | With **GitHub Account** off, **Repository Management** stays available. **Sign in with GitHub** and **Open from GitHub** do not respond (2026-09-26) |
| 0.1.310 | Signed out, **Sign in with GitHub** sits below **About** (2026-09-26) |
| 0.1.309 | Signed out, **Repository Management** still shows the store location and **About**. A local repository’s sign-in button reads **Sign in with GitHub (optional)** with no accent (2026-09-26) |
| 0.1.308 | **Sign in with GitHub** is the normal alert size again. **Fix sign-in error** uses that same alert size (2026-09-26) |
| 0.1.307 | An invalid GitHub session toast opens **GitHub Center**. **Fix sign-in error** confirms sign-out, then opens the sign-in dialog at the same size (2026-09-26) |
| 0.1.306 | **Repository Management** shows a dropdown arrow. With files to commit, that control closes the account page (2026-09-26) |
| 0.1.305 | The GitHub tab header reads **Repository Management** and opens the account page (**Ctrl+Shift+G**), signed in or not (2026-09-26) |
| 0.1.304 | The GitHub tab mark and name opens the account page (**Ctrl+Shift+G**), signed in or not. **Ctrl+Shift+O** still opens **GitHub Center** (2026-09-26) |
| 0.1.303 | **GitHub Center** calls a repository that is only on this computer **Local Repository**. The GitHub tab shows that same designation above **About** (2026-09-26) |
| 0.1.302 | **GitHub repositories** is **GitHub Center**. A synced repository that is already current shows **GitHub Center** instead of a disabled **All commits are Pushed**. **Open from GitHub** sits under Push (2026-09-26) |
| 0.1.301 | GitHub tab **Push** opens **GitHub repositories** and runs **Pull / Push** there when the repository is already on GitHub. A local repository only opens the window (2026-09-26) |
| 0.1.300 | GitHub tab **About** is 50% taller. **Push** there uses the same button as **GitHub repositories** **Pull / Push** (2026-09-26) |
| 0.1.299 | **About** **Cancel** sits beside **Save**. Arrow keys move the cursor in the GitHub tab field (2026-09-26) |
| 0.1.298 | **About** stays fixed until **Edit**. The same box becomes a field and the button becomes **Save**. **Save** writes `.git-mgr` and sends the description when the repository is on GitHub (2026-09-25) |
| 0.1.297 | Local repositories use the same framed **About** box. The description is stored in `.git-mgr/data/about.json` and sent when the GitHub repository is created (2026-09-25) |
| 0.1.296 | Signed in, a GitHub tab with no pending changes keeps the account page open. **Undo last commit** and **Stashed** stay visible under it (2026-09-25) |
| 0.1.295 | Signed in, a clean local repository shows **GitHub** and **Create & Push**. A clean linked repository keeps the account page open (2026-09-25) |
| 0.1.294 | **GitHub repositories** shows the open repository above the GitHub list when it is not on GitHub, with **Create & Push** (2026-09-25) |
| 0.1.293 | Signed-in GitHub tab button opens **GitHub repositories**. **Pull / Push** shows **Push N Commits** or **Pull N Commits** after one `ls-remote` for the repository you are viewing (2026-09-25) |
| 0.1.292 | **Pull / Push** sits to the right of **Open** for every cloned GitHub repository. List rows light up when that clone has commits to push (2026-09-25) |
| 0.1.291 | GitHub repositories rows with unpublished commits show **Pull / Push**, using the existing conflict and pull order before a confirmed push (2026-09-25) |
| 0.1.290 | Sign-in from Ctrl+Shift+O crossfades **Preparing GitHub** into **GitHub repositories** in the same window (2026-09-25) |
| 0.1.289 | **Preparing GitHub** matches the **GitHub repositories** window and shows the GitHub mark (2026-09-25) |
| 0.1.288 | Ctrl+Shift+O opens while signed out and asks you to sign in. Sign-in then fills `.git-mgr` GitHub cache with progress and a time estimate (2026-09-25) |
| 0.1.287 | Sign in with GitHub shows the device code in a monospace block with a copy icon (2026-09-25) |
| 0.1.286 | The public GitHub client ID is baked into the app. An empty build option does not remove it (2026-09-25) |
| 0.1.285 | GitHub sign-in uses a saved public client ID when the build has none (2026-09-25) |
| 0.1.284 | Preferences is one page. Projects folder is under Repository. **GitHub Account** off signs out and blocks sign-in. No client ID field (2026-09-25) |
| 0.1.283 | Preferences puts **Pin root README.md** under Repository (2026-09-25) |
| 0.1.282 | Preferences puts **Pin root README.md** under Worklist and line wrap under Display (2026-09-25) |
| 0.1.281 | Preferences can pin root **README.md** in Worklist. Synchronize scrolling stays on. Line changes only stays off until toggled in a preview (2026-09-25) |
| 0.1.280 | A long selected path keeps the Worklist header and list the same width, without cutting the name (2026-09-25) |
| 0.1.279 | Worklist highlights the first row. With a file selected, the list is only as tall as the rows that remain (2026-09-25) |
| 0.1.278 | Worklist leaves out the header file when it is pinned or edited, and highlights the next row (2026-09-25) |
| 0.1.277 | Worklist rows keep their full names. The list height is the single-line rows, with no empty band underneath (2026-09-25) |
| 0.1.276 | **Ctrl+Shift+.** pins the open Files file. A file's right-click includes **Pin to Worklist** (2026-09-25) |
| 0.1.275 | Worklist header top corners match the list. Close drops the list before the button eases back. Navigation chords close the list (2026-09-25) |
| 0.1.274 | The open Worklist header and list share one width. A pin beside the closed button pins the open file (2026-09-25) |
| 0.1.273 | An open Worklist keeps **Worklist (Ctrl+B)** when no file is selected, and keeps the file path when one is (2026-09-25) |
| 0.1.272 | Worklist opens as one button: the label becomes the header, **Clear all Pins** sits on that bar, and a row’s right-click includes **Go to GitHub to Commit** (2026-09-25) |
| 0.1.271 | Worklist pins stay at the top in pin order, including after a commit. **Ctrl+Shift+.**, hover **Pin**, right-click, **Delete**, and **Clear all Pins** (2026-09-25) |
| 0.1.270 | **Worklist** (Ctrl+B) is the edited-files list. Rows are newest worktree modification first (2026-09-25) |
| 0.1.269 | Versions copy asks **Copy to current file?** Enter confirms **Copy** (2026-09-25) |
| 0.1.268 | **Ctrl+L** toggles **Show line changes** on GitHub, History, and Versions previews (2026-09-25) |
| 0.1.267 | Versions **Commit message** gives Enter to **History**. That commit’s top meets the bottom of the tabs (2026-09-25) |
| 0.1.266 | Versions **Commit message** has a close button. **History** keeps that commit in view (2026-09-25) |
| 0.1.265 | Versions **Commit message** opens without selecting the text. **History** on that card opens the commit on the History tab (2026-09-25) |
| 0.1.264 | Versions **Commit message** uses the History layout. Ctrl+I opens it while Versions is open (2026-09-25) |
| 0.1.263 | Older and Newer match the version list button. Alt+Left / Alt+Right step them while Versions is open. Enter copies into the current file (2026-09-24) |
| 0.1.262 | Up and Down move the Versions commit list after Ctrl+B. The file tree does not take those keys (2026-09-24) |
| 0.1.261 | The Versions commit list opens like Recent Edits. Ctrl+B opens that list while Versions is open (2026-09-24) |
| 0.1.260 | Ctrl+Shift+V toggles Versions. While the Tools terminal is focused, that chord still pastes (2026-09-24) |
| 0.1.259 | Versions uses the markdown Split half. The divider stays on Before, so Current does not jump 1px (2026-09-24) |
| 0.1.258 | The Files editor, Versions, and other source views use one line-number gutter, so the source keeps its shape (2026-09-24) |
| 0.1.257 | Files Versions Close sits on the right of After, where Open sits. Open stays hidden while Versions is open (2026-09-24) |
| 0.1.256 | Files preview and editor toolbar buttons share one hover. Disabled buttons stay at the resting fill (2026-09-24) |
| 0.1.255 | Split Preview fills its half. It is no longer tightened into a narrow column (2026-09-24) |
| 0.1.254 | Opening or closing Tools reflows wrapped text with the column, in Preview and in the editor (2026-09-24) |
| 0.1.253 | Opening a markdown file while Tools is open shows Preview, Editor, or held Split beside the pane, not a blank split (2026-09-24) |
| 0.1.252 | With Tools open, switching repositories keeps Select a file in the column beside Tools (2026-09-24) |
| 0.1.251 | A short source file opened after a long one stays on line 1. A coasting scroll no longer drops it on the last line (2026-09-24) |
| 0.1.250 | A short source file opened after a long one starts at line 1. The editor waits until the new height is measured before it lets go of the top (2026-09-24) |
| 0.1.249 | Opening a different file starts at the top. A short file no longer keeps the previous file’s scroll (2026-09-24) |
| 0.1.248 | Closing Tools on markdown Split holds Preview and slides the Editor out (2026-09-24) |
| 0.1.247 | Opening Tools shrinks the file column to the space beside the pane. The open file fills that column (2026-09-24) |
| 0.1.246 | Markdown Viewer / Split / Editor stays the last choice from the header or Ctrl+Alt+1/2/3, including the next file and Ctrl+=. Tools keeps that pane at half width. Split Preview updates in place while typing (2026-09-23) |
| 0.1.245 | Ctrl+Shift+F opens the Files tab and focuses Filter files (2026-09-23) |
| 0.1.244 | New file and New folder open with the name field focused; Enter creates (2026-09-23) |
| 0.1.243 | New file and New folder tooltips include Ctrl+N and Ctrl+Shift+N (2026-09-23) |
| 0.1.242 | Recent Edits is dimmed when there are no uncommitted files to open (2026-09-23) |
| 0.1.241 | Files and Recent Edits arrow keys scroll the list so the highlighted row stays in view (2026-09-23) |
| 0.1.240 | Opening a large file or a heavy markdown preview no longer freezes the window on that click (2026-09-23) |
| 0.1.239 | Recent Edits (Ctrl+B) takes Up, Down, and Enter. Escape closes the list (2026-09-23) |
| 0.1.238 | With no file selected, the edited-files control reads **Recent Edits (Ctrl+B)** (2026-09-23) |
| 0.1.237 | The Files header stays up when no file is selected. Versions hides until a file is open (2026-09-23) |
| 0.1.236 | Selecting or opening a folder keeps the Files list where you scrolled it (2026-09-23) |
| 0.1.235 | Choosing an edited file no longer logs a GTK scrolled-window size warning (2026-09-23) |
| 0.1.234 | Edited-files list is a window overlay above the preview, same grow as Open Repository (2026-09-23) |
| 0.1.233 | Edited-files menu toggles closed on a second click and lays out only itself (2026-09-23) |
| 0.1.232 | Edited-files menu lays out before it opens and grows in one motion (2026-09-23) |
| 0.1.231 | Edited-files menu paints over the preview; the path and list meet square on the left (2026-09-23) |
| 0.1.230 | Files edited-files menu grows from the path like Open Repository; Ctrl+B toggles it (2026-09-23) |
| 0.1.229 | Files path menu draws above the Tools clip and is not halved again while Tools is open (2026-09-23) |
| 0.1.228 | Files path stays plain text until the uncommitted menu is available, and stays in the viewer half in Split (2026-09-23) |
| 0.1.227 | Files path opens a menu of uncommitted files when two or more can be opened (2026-09-23) |
| 0.1.226 | Open Repository rows show `./` from home (`./code/git-manager`) (2026-09-23) |
| 0.1.225 | Open Repository rows show the path from home with no `~` or `.` (`code/git-manager`) (2026-09-23) |
| 0.1.224 | Open Repository button reads **Open Repository** until a repository is open, then that repository's name (2026-09-23) |
| 0.1.223 | Files and Open Repository path tooltips write `$HOME` as `.` (`./code/git-manager/README.md`) (2026-09-23) |
| 0.1.222 | Files path tooltip is the Ctrl+O repository with `$HOME` as `~` (`~/code/git-manager/README.md`). The label stays `./<rel>` (2026-09-23) |
| 0.1.221 | Preview, Split, and Editor are one mode for every markdown file, not a separate mode per path (2026-09-23) |
| 0.1.220 | The markdown view mode stays with each file. A new file, including a Preview link, uses the mode last picked (2026-09-23) |
| 0.1.219 | Split shows Back and Forward with the Preview pane. Editor and other files keep those buttons hidden (2026-09-23) |
| 0.1.218 | Markdown Preview shows Back and Forward again. Other files, Split, and Editor keep those buttons hidden (2026-09-23) |
| 0.1.217 | Files header hides Back and Forward on every file. Alt+Left, Alt+Right, and the mouse buttons still walk markdown links outside Editor (2026-09-23) |
| 0.1.216 | Markdown Editor hides Index, Back, and Forward. Ctrl+I does not open Index there (2026-09-23) |
| 0.1.215 | Files Back and Forward are one joined pair. Inactive header buttons keep a readable icon (2026-09-23) |
| 0.1.214 | Files Back and Forward stay visible while a file is open. Forward walks link hops after Back and clears when another file opens (2026-09-23) |
| 0.1.213 | A Preview link that opens another markdown file keeps Preview in place under Tools. The Editor stays tucked behind it (2026-09-23) |
| 0.1.212 | Opening Tools on markdown Split keeps Preview in place and tucks the Editor behind it. Preview does not grow under the Tools overlay (2026-09-23) |
| 0.1.211 | Opening Tools on markdown shows Preview, not the editor under a Preview button. Closing Tools does not flash Undo beside Index (2026-09-23) |
| 0.1.210 | Markdown Preview hides Files Undo, Redo, and Versions (2026-09-23) |
| 0.1.209 | Files auto-save still writes when only the file timestamp changed and the bytes match the last write (2026-09-23) |
| 0.1.208 | Files Undo and Redo sit at the left of the Split editor half. Tools on markdown hides Versions, and hides Undo and Redo unless Editor is showing (2026-09-23) |
| 0.1.207 | Undoing Files back to the opened document turns Undo off and leaves Redo available (2026-09-22) |
| 0.1.206 | Files Undo and Redo stay enabled for the whole keystroke. The clear reading at the start of the key does not turn them off (2026-09-22) |
| 0.1.205 | Files Undo and Redo stay enabled through the next keystroke while auto-save is still waiting (2026-09-22) |
| 0.1.204 | Files Undo and Redo stay visible and disable when empty; the path has no dirty dot; Versions sits at the far right, outside Viewer/Split/Editor and the Tools pane (2026-09-22) |
| 0.1.203 | Files header Save stays hidden while typing; auto-save writes the file; Ctrl+S still flushes (2026-09-22) |
| 0.1.202 | Files tree names not in HEAD use the warning color (edited, staged, or new; not unpublished to GitHub) (2026-09-22) |
| 0.1.201 | Files auto-save after a quiet moment and on leave / Ctrl+S; no header Discard; no Save/Discard/Cancel when leaving (2026-09-22) |
| 0.1.200 | Files Undo (Ctrl+Z) and Redo (Ctrl+Shift+Z, Ctrl+Y) keep a per-file stack until that path is in a successful commit (2026-09-22) |
| 0.1.199 | Files Save and Discard are standard buttons shown only while the buffer is dirty; Versions sits left of Viewer/Split/Editor (2026-09-22) |
| 0.1.198 | Files markdown Preview images keep the 0.9em prose gap (2026-09-21) |
| 0.1.197 | HeaderBar done-dot sits on the right of the path text (2026-09-21) |
| 0.1.196 | Files drag highlights folders, expands after 1s, and shows a copy insertion line (2026-09-21) |
| 0.1.195 | Files Paste follows OS FileList/uri-list; empty-selection paste is worktree root (2026-09-21) |
| 0.1.194 | Markdown with Tools open shows full Viewer, not a visible Split (2026-09-21) |
| 0.1.193 | Markdown Preview paints `![alt](src "title")` from the dest path at texture height (2026-09-21) |
| 0.1.192 | Path done-dot sits on the right of the path control on the path-text line (2026-09-21) |
| 0.1.191 | Touchpad two-finger image pan coasts from sampled velocity (2026-09-20) |
| 0.1.190 | Zoomed images: click-drag pan and kinetic coast (2026-09-20) |
| 0.1.189 | Image Fit is a centered canvas dest; pinch zooms that dest (2026-09-20) |
| 0.1.188 | Image pinch from Fit stays under the fingers (no letterbox hop) (2026-09-20) |
| 0.1.187 | Media zoom is a uniform scale about the pointer (pinch/Ctrl+scroll) (2026-09-20) |
| 0.1.186 | Pinch and Ctrl+scroll zoom stay under the pointer (2026-09-20) |
| 0.1.185 | Image/PDF pinch-zoom; PDF pages stack for continuous scroll (2026-09-20) |
| 0.1.184 | Image/PDF preview Fit, Fill, Zoom, and PDF page Previous/Next (2026-09-20) |
| 0.1.183 | Files/GitHub/History PDF first page is hayro (Rust crate rasterizer) (2026-09-20) |
| 0.1.182 | GitHub Undo last commit is unpublished only and hidden when published (2026-09-20) |
| 0.1.181 | Path done-dot sits on the right of the path control; Ctrl+O keeps icon glow only (2026-09-20) |
| 0.1.180 | Files OS paste/drop accepts FileList and text/uri-list folders; empty-list click deselects; drop outline wraps the list (2026-09-20) |
| 0.1.179 | Files/GitHub/History jpg/png/bmp/svg/pdf open as jailed images or a first PDF page (2026-09-20) |
| 0.1.178 | Files markdown Preview paints jailed images from bytes; Split rebuilds while typing; fence line-height 1 (2026-09-20) |
| 0.1.177 | Missing Git identity on a clone shows the Initiate Git Name and Email form (2026-09-20) |
| 0.1.176 | Stash/commit/Pull on a GitHub clone writes local user.name from remembered identity or signed-in login (2026-09-20) |
| 0.1.175 | GitHub account slide-down combines Pull/Push; check on first cover open, not tab enter; Cannot pull is Review changes; Pull does not auto-push (2026-09-20) |
| 0.1.174 | Ctrl+O GitHub marks pulse 3s only when ahead or behind tracking (2026-09-20) |
| 0.1.173 | Ctrl+O GitHub marks pulse accent when unpublished or GitHub is newer (2026-09-20) |
| 0.1.172 | Catalog Cannot pull uses a dialog title; Enter opens the repository (2026-09-20) |
| 0.1.171 | Catalog Refresh has view-refresh-symbolic left of the label (2026-09-20) |
| 0.1.170 | Catalog About is not the initial focus; Refresh animates in the header button (2026-09-20) |
| 0.1.169 | Catalog Cannot pull lists files like Undo last commit (2026-09-20) |
| 0.1.168 | Catalog Cannot pull dialog is 75% wider (2026-09-20) |
| 0.1.167 | Catalog Pull dirty worktree opens Cannot pull (commit/stash/discard) instead of a toast (2026-09-20) |
| 0.1.166 | Catalog Pull conflicts open a Resolve conflicts dialog, then the merge helper (2026-09-20) |
| 0.1.165 | Catalog Refresh shows a pulsing progress bar while the list loads (2026-09-20) |
| 0.1.164 | Ctrl+Shift+O selects the opened GitHub worktree when it is in the catalog (2026-09-20) |
| 0.1.163 | Catalog About wraps to the preview column width (2026-09-20) |
| 0.1.162 | Catalog About paints from catalog-about.json; spinner while loading; preview does not grow the dialog (2026-09-20) |
| 0.1.161 | Catalog arrow keys keep the selected row in view (2026-09-20) |
| 0.1.160 | Catalog Pull fetches then merges in one click; toast is Pull complete. (2026-09-20) |
| 0.1.159 | Catalog cloned rows check for updates off the UI thread; Open becomes Checking for updates, then Open / Fetch / Pull (2026-09-20) |
| 0.1.158 | Catalog Enter Opens or Clones; clone keeps the selected row (2026-09-20) |
| 0.1.157 | Clone progress has Cancel; signed-in HTTPS clone uses the GitHub session (2026-09-20) |
| 0.1.156 | Clone confirm names the destination only; progress bar with remaining time (2026-09-20) |
| 0.1.155 | Catalog local/cloud suffix icons; Open closes the dialog (2026-09-20) |
| 0.1.154 | Catalog row status is On device / Cloud stored; tooltip is Ctrl+Shift+O (2026-09-20) |
| 0.1.153 | Ctrl+Shift+O catalog has an About preview with Open / Clone (2026-09-20) |
| 0.1.152 | Primary menu Open Repository sits below Light / Dark / Follow System (2026-09-20) |
| 0.1.151 | Primary menu Open Repository is the first item (2026-09-20) |
| 0.1.150 | Ctrl+Shift+O / primary menu GitHub opens the catalog; replaces Signed in as (2026-09-20) |
| 0.1.149 | Ctrl+O highlights the first repository so Enter opens it (2026-09-20) |
| 0.1.148 | Ctrl+O GitHub catalog paints `.git-mgr/github/repos.json` then lists off the UI thread (2026-09-20) |
| 0.1.147 | Ctrl+O GitHub mark sits left of status; row cache is `.git-mgr/library.json` (2026-09-20) |
| 0.1.146 | Ctrl+O GitHub is a heading button and catalog dialog, not an expander (2026-09-20) |
| 0.1.145 | Primary menu Open Repository is Ctrl+O list; drop Recent, New Window, Fetch, Push, Close (2026-09-20) |
| 0.1.144 | Files Versions Commit message, Copy, and framed Close sit on the right of Before (2026-09-20) |
| 0.1.143 | Files Versions closes when the tree selection leaves that file; Older/Newer/dropdown sit on the left of Before; Copy uses application-exit, Commit message uses help-about (2026-09-20) |
| 0.1.142 | Tools close translates at rest width; no mid-slide VTE stall (2026-09-20) |
| 0.1.141 | Tools close springs markdown Split instead of snapping (2026-09-19) |
| 0.1.140 | Viewer scroll keeps Editor on the same heading before mode switch (2026-09-19) |
| 0.1.139 | Tools close restores markdown scroll span on both Split panes (2026-09-19) |
| 0.1.138 | Ctrl+Shift+} opens Tools maximized; markdown+Tools shows Viewer (2026-09-19) |
| 0.1.137 | Ctrl+Shift+} maximizes Tools; file preview restores half width (2026-09-19) |
| 0.1.136 | Files Properties dialog is 400px wide (2026-09-19) |
| 0.1.135 | Ctrl+1/2/3 Files/GitHub/History; Ctrl+Shift+G GitHub account (2026-09-19) |
| 0.1.134 | Switching repository closes the GitHub slide-down (2026-09-19) |
| 0.1.133 | GitHub slide-down overlays Undo last commit / Stashed; opaque sidebar fill (2026-09-19) |
| 0.1.132 | Create Name lookup starts as soon as the dialog fills the suggested name (2026-09-19) |
| 0.1.131 | Create Name hides Adwaita document-edit pencil (2026-09-19) |
| 0.1.130 | Create dialog: no Name edit icon; Name lookup on open; tighter actions (2026-09-19) |
| 0.1.129 | Create dialog layout stays put while typing (2026-09-19) |
| 0.1.128 | Create Name taken copy is the icon tooltip (2026-09-19) |
| 0.1.127 | Create Name uses selection-mode / action-unavailable symbolics; dialog 400px (2026-09-19) |
| 0.1.126 | Create Name live check/X icons on a worker; dialog 800px (2026-09-19) |
| 0.1.125 | Create GitHub repository dialog: About (not Description), wider, Name duplicate check (2026-09-19) |
| 0.1.124 | GitHub slide-down 64px mark stays text color; Create-and-push hint under the logo (2026-09-19) |
| 0.1.123 | GitHub slide-down About paints from `.git-mgr` then refreshes off the UI thread (2026-09-19) |
| 0.1.122 | GitHub slide-down stays inside the left pane width; About Edit text grows with the dialog (2026-09-19) |
| 0.1.121 | GitHub slide-down About is plain text plus Edit; Save PATCHes GitHub; content top-aligned (2026-09-19) |
| 0.1.120 | GitHub slide-down About (editable description) plus Stars / Watching / Forks; half-size mark (2026-09-19) |
| 0.1.119 | Push idle copy All commits are Pushed; hide Undo/Stashed on GitHub view (2026-09-19) |
| 0.1.118 | GitHub slide-down Open from GitHub link above Push (2026-09-19) |
| 0.1.117 | GitHub slide-down drops Signed in as / repository line (2026-09-19) |
| 0.1.116 | Push shows a progress bar while content uploads (2026-09-19) |
| 0.1.115 | GitHub mark symbolic recolors to text / accent blue (2026-09-19) |
| 0.1.114 | GitHub mark matches heading text; accent blue when unpublished (2026-09-19) |
| 0.1.113 | GitHub Push always in slide-down; suggested-action blue when unpublished (2026-09-19) |
| 0.1.112 | GitHub username always visible; Push in slide-down; no Sign out there (2026-09-19) |
| 0.1.111 | GitHub username button slides down sign-in; Push stays on the right (2026-09-19) |
| 0.1.110 | GitHub Push N Commits (flat, GitHub mark + owner/name) (2026-09-19) |
| 0.1.109 | GitHub clean page unpublished count + Push; preview empty-copy no longer flashes (2026-09-19) |
| 0.1.108 | Push Create-and-push when no matching GitHub remote; Create Private default (2026-09-19) |
| 0.1.107 | GitHub Stashed files slides up; Undo last commit hidden while open (2026-09-18) |
| 0.1.106 | GitHub Unstaged confirmed Discard all (2026-09-18) |
| 0.1.105 | Files markdown scroll-sync persists across Tools cover and Viewer/Editor (2026-09-18) |
| 0.1.104 | Files markdown Preview Back (header / Alt+Left / mouse Back) (2026-09-18) |
| 0.1.103 | Package version 0.3.0; YAML description current-content; Unstash / Review each table (2026-09-18) |
