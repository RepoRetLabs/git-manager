# Changelog

All notable changes to Git Manager are recorded here.

Kit release history is **not** copied here. The adopted kit version lives in [kit/RULES.md](kit/RULES.md) (Kit baseline).

## Git Manager

### [Unreleased]

#### Fixed

- The publish dialog's Name shows a check or stop mark again.
- Enter runs the highlighted button in both repository panels.

#### Changed

- **Repository Management** About box and actions now match the Repository Center size.
- **Repository Center** uses the same panel as **Repository Management**. The selected row sets the same labels, tooltips, **Sign in with GitHub**, **Confirm Push**, and footer.
- **Repository Management** uses the shared repository panel. Idle reads disabled **All commits Pushed**. Signed out, **Sign in with GitHub** replaces that button. The footer is **Open on GitHub** or **Open Folder**. A repository with no remote reads **Create & Push** and opens the publish dialog for that repository. **Confirm Push** stays on the page.
- The repository card keeps archive state on the kind row: a 16px icon in a 24px flat button, with the kind label centered. **Not archived** and **Archive outdated** run Archive or Update Archive directly. **Archive current** opens Archived Repositories with that zip selected. The icon follows the selected repository, including a Local Repositories row that is not open. The first check shows **Checking…**. A later check keeps the icon and tooltip until the result changes. **Archiving…** stays up for the whole write. The icon hides when the repository is only on GitHub. The Archive and Update Archive primary button is unchanged. **Archive & Close** stays in the **⋯** menu. The menu badges stay text. This replaces the separate dim freshness line. On **Archived Repositories**, the state mark shows its tooltip on hover and names that state. It is not a button.
- Repository Center preview is 300px, the same outer width as the Repository Management sidebar maximum. The list is 548px (`872 − 24 − 300`). The preview page keeps 12px of horizontal padding. The window stays a floating 896×512. Archived Repositories uses that same split.
- Repository Center list marks are 32px inside the existing 50px row, so the gap around each mark grows and the row stays the same height. Archived Repositories uses that same list size. The shared card emblem, on Repository Center and Repository Management, is 128px. It stays centered and does not span the 300px preview. Ctrl+O repository rows stay 16px.
- A **Local Repositories** click selects the row and shows the shared card. The repository opens from that card, from the row open button, or with Enter.

#### Added

- **Repository Center** offers **Create & Push** for an unopened local repository that has a commit. The button opens that repository, then the shared publish dialog.
- **Create & Push** on the repository card, and **Push** when that button will create the GitHub repository, open one dialog. The fields are **Name**, **Owner** (the signed-in account or an organization that account belongs to), **About**, **Private**, and **License** (**None**, or a GitHub license with its SPDX id). The name starts as the folder name. **Private** starts on. A chosen license is sent as GitHub's license template, and `LICENSE` is written in the worktree before the upload. Name, Owner, and Private stay off the card.
- **Repository Center** is the catalog window. The menu item is **Repository Center…**. The repository list shows **Center**, with the GitHub mark only while you are signed in. **Ctrl+O** and **Ctrl+Shift+O** open it, including when you are signed out and when GitHub Account is off. The window stays a floating 896×512. Margins are 12px. The list is 548px, the gap is 24px, and the preview is 300px. The preview has no horizontal scrollbar. Choosing a row, opening **Archived Repositories**, or fullscreen on the main window does not resize it. **Open Repository** stays on the HeaderBar path button and the primary menu.
- GitHub Center **About** counts use themed star, eye, and fork icons and stay visible at 0. List and details scrollbars take their own space inside the 500px and 252px columns. On a repository that is only on this computer, **Name** and **Owner** sit under **About**. **Archived Repositories** uses that same list and preview scroll. The window stays a floating 800×520.
- Choosing a GitHub Center row, including one only on this computer, or opening **Archived Repositories** and coming back, keeps the floating window at 800×520. Name and Owner stay inside the 252px details column.
- GitHub Center margins are 12px on every side. The list is 500px, the gap is 24px, and the preview is 252px, so the shell is 776px inside the same floating 800×520 window. **On GitHub** labels that list. Star, eye, and fork counts sit on the About row and read 0 when they are unknown. The footer is **Open on GitHub** for a linked repository and **Open Folder** for one that is only on this computer, and it hides when nothing is selected. The freshness line under the subtitle stays put (**Not archived**, **Current**, or **Out of date**). The main-menu archive badge updates in place.
- GitHub Center stays a floating 800×520 window. Choosing another repository, or opening **Archived Repositories**, does not resize it. Extra preview rows scroll inside the details column.
- GitHub Center keeps a 512px list and a 252px preview. The gap between them is 24px, and the dialog’s side margins are 6px, so the floating 800×480 window still adds up. **Archived Repositories** uses that same split. Extra width stays empty.
- GitHub Center keeps a 512px list and a 252px preview. Extra width stays empty, and the dialog floats so a fullscreen main window does not stretch those columns. **Archived Repositories** uses that same width. Its rows match the GitHub list, About is a read-only snapshot, **Restore** is the primary action, and **Delete Archive…** is in the **⋯** menu.
- GitHub Center uses a 512px list. The details column fills the rest. A local **Update Archive** stays on a visible row.
- GitHub Center details fill the dialog width. A local repository that is out of date shows **Update Archive** on that primary, and Repository Management uses the same choice. **Create & Push** stays until the first archive. **Push** still wins while commits are unpublished.
- GitHub Center details sit against the dialog edge. The preview column is 348px, and the archives preview has no extra right margin.
- Phase 6 Archive / Export is complete. The plan annex is archaeology at `docs/plan/archive/archive-export-v1/`.
- **Clone & Archive**, beside **Clone** on an uncloned GitHub catalog row, clones into a hidden temporary folder, writes `{projects}/archives/{name}.zip`, verifies it, and removes the temporary folder. It is hidden when a local worktree matches that row by slug or remote. The repository is not opened. Cancel removes the temporary folder. A pack, restore, or clone already running refuses another one.
- **Restore** is shown when no worktree under the projects folder, and no open repository, matches the archive by folder name, slug, or remote. It unpacks off the UI thread into a temporary folder, then renames that folder into place. A name that already exists asks for another name and does not overwrite. A symlink in the zip is written as the target's bytes. When the recorded remote is missing or does not match, **Relink** sets the local origin and the current branch upstream. GitHub is not changed. Delete also counts a renamed worktree when its slug or remote matches the archive.
- **Delete Archive…** checks for another copy before it moves the zip to the trash. A copy can be a local worktree, the archive itself is not counted twice, or a recorded remote or a signed-in GitHub catalog row. That check does not change GitHub. If another copy remains, confirm and the zip goes to the trash. If it is the last copy, type the repository name. A mistype leaves the zip in place. Delete waits while an archive is being written. A background archive update that comes due during that write stays queued and runs when the write finishes. Turning on **Stop automatic archive updates** clears those queued timers.
- Preferences **Repository** has **Stop automatic archive updates**, off by default. While it is off, a repository that already has an archive is rewritten 10 seconds after a successful push, and again after two minutes with no edits, saves, commits, or pushes when that archive is out of date. The repository stays open. The badge refreshes. Quitting does not write an archive. A commit by itself does not. Closing a stale repository still updates the zip. If **Archive & Close** leaves the repository open because of unsaved edits, the badge refreshes.
- **Close Repository** and **Archive & Close** save the open file, then stop when the tree still has uncommitted changes. The dialog is **Commit your changes first**, with **Cancel** and **Commit** (opens the commit composer). There is no way to close while those changes are uncommitted. Commits that are not on GitHub yet do not stop the close. The toast says they are saved in the archive. **Out of date** shows **Update Archive** and **Close Repository**. **Update Archive** rewrites the zip, verifies it, and leaves the repository open. A **Current** close verifies the existing zip and skips the rewrite unless that check fails. The editor freeze still lifts on error, cancel, and when unsaved edits appear after the pack.
- Every archive zip stores `.git-mgr/archive.json` (HEAD, worktree fingerprint, slug, remote URL, date, and app version). The fingerprint is a content hash of the archived files, so a touch does not mark the archive stale and one changed byte does. **Not archived**, **Current**, and **Out of date** show on the repository **⋯** menus (GitHub Center and Repository Management), the main-menu Archive section, and the Center preview. **Not archived** keeps **Archive** and **Archive & Close**. **Current** shows **Close Repository**. **Out of date** shows **Update Archive** and **Close Repository**. A missing or unreadable manifest counts as out of date.
- **Archived Repositories** is its own GitHub Center page: a 400px list beside a 360px preview, titled **Archived Repositories**. A valid archive icon paints there; otherwise the Git Manager mark. The size reads as a file size, such as “1.2 MB”. The main menu **Archive** section sits under GitHub: **Archived Repositories…**, **Archive**, **Archive & Close**, and **Export Repository…**. The repository **⋯** menu adds **Archive**, **Archive & Close**, and **Export…** for the selected clone. **Archive & Close** saves the open file, packs, and verifies. It unloads the open worktree before moving that folder to the trash.
- **Archive** writes `{projects}/archives/{name}.zip` and replaces that file on the next archive. **Archive and Close** asks when there are uncommitted changes, does not commit them, and moves the worktree to the trash only after the zip verifies.
- **Archived Repositories** can **Restore** a zip into the projects folder, **Export…** it, **Show in Files**, or **Delete Archive…** (confirm, then trash). Restore refuses unsafe paths and does not create symlinks. A name that already exists asks for another folder name.
- **Export Repository…** does not follow a symlink into `.git/`, into `.git-mgr/` (including `data/`), or into a file Git would ignore. Those links are counted in the toast with the other skipped links. A folder link skips ignored files inside it the same way.
- **Export Repository…** follows a symlink inside the worktree and stores that file's bytes under the link's path. A link to a folder copies the folder. A link outside the worktree, a broken link, or a link cycle is left out. The toast says how many links were skipped. The zip does not contain symlink entries.
- **Export Repository…** in the main menu (`win.export-repository`) saves the open repository as `{name}.zip`. The pack runs off the UI thread. The zip stores `.git-mgr/data/**` first (the icon, About, and README), then the worktree files Git would not ignore, then a sanitized `.git/` (objects, refs, HEAD, packed-refs, index, and a minimal config). Hooks, reflogs, credential helpers, `github/`, `library.json`, `worklist/undo.json`, and tokens stay out. A zip larger than 24.9 MB asks you to cancel, save it anyway, or export without Git history. Cancel and a failed pack do not leave a partial zip.
- Opening a repository, and **Change icon**, write `{workdir}/.git-mgr/data/README.md` in the background when that file is missing or starts with the Git Manager banner. A README without that banner is left alone. The banner says the app may refresh the file.
- **Icon AI Prompt**, in the **⋯** menu between **Change icon** and **Icon Info**, copies the prompt text from `{workdir}/.git-mgr/data/README.md` without the fence marks. Each menu row shows an icon beside its name.
- Deleting `{workdir}/.git-mgr/data/icon.svg`, from Files or from disk, clears the custom icon immediately. The Open Repository row, the GitHub Center list and logo, the Repository Management logo, and the **On this computer** row return to their themed marks. A missing file does not keep the previous picture.
- The Files `.git-mgr` folder uses the Git Manager icon. Rename and Delete are hidden for that folder and for `data/`. Files inside `data/`, including `icon.svg`, can still be renamed or deleted.
- GitHub Center list rows for a cloned repository, and the **On this computer** row, show `{workdir}/.git-mgr/data/icon.svg` at 16px when that file is valid. A row that is not cloned keeps the GitHub mark. After **Change icon**, those list marks update with the detail logo. The push highlight stays on the row. Conflict Local and Pull marks stay the themed icons.
- **Change icon** (the repository logo, and the same item in the **⋯** menu) copies a file you pick only to `{workdir}/.git-mgr/data/icon.svg`. A non-SVG, an oversize file, or an SVG that links outside itself is refused and nothing else is written. The Open Repository row, the GitHub Center logo, and the Repository Management logo then show that icon. A spacer the same width as **⋯** keeps the logo centered. An uncloned GitHub row has no icon menu.
- **Icon info**, in that **⋯** menu, writes `{workdir}/.git-mgr/data/README.md` from the built-in how-to. The page names the repository, its folder, the icon file, and the GitHub `owner/name` when this worktree has one. It does not store tokens or cache paths. Git Manager closes GitHub Center and Repository Management, switches to Files, and opens that README in Markdown Preview. With no cloned repository it asks you to open one.
- The Files list shows `.git-mgr` and, inside it, only `data`. Files under `data/` can be opened and saved. `.git-mgr` and `data` cannot be created, renamed, or deleted from Files. `github`, `worklist`, and `library.json` stay hidden. Git status still omits every `.git-mgr` path.
- A cloned repository shows `{workdir}/.git-mgr/data/icon.svg` on the Open Repository row, the GitHub Center logo, and the Repository Management logo when that file is a valid SVG at most 64 KiB with no external reference. A missing, invalid, oversize, or external-reference file keeps the themed icon. Conflict Local and Pull marks stay the Git Manager and GitHub marks.
- On the Files list, type the start of a visible file or folder name to jump to it. The same letter again moves to the next match. After one second the next letter starts a new name. The editor, Find, and Filter files keep what you type.
- **Create New** on the Open Repository list (right of **Repositories**, left of **GitHub** when that button is shown). Same framed 34px style as **GitHub**. It asks for a folder name, creates that folder in the projects folder, then opens **Initiate Git**. **Ctrl+Shift+N** does this while the list is open. On the Files tab, with the list closed, **Ctrl+Shift+N** still creates a folder.
- Files watches the worktree. A save from another program reloads the open file when the editor has no unsaved typing, reloads an open image or PDF, and refreshes the Files list. Unsaved typing stays, with the existing disk-change notice. `.git`, `target`, and `node_modules` are not watched. Under `.git-mgr`, only `data/` is watched.
- After-bar **Edit** opens that file on the Files tab, the same way as **Edit in Files**. Show line changes and hunk staging stay on After. Versions Older and Newer use After’s linked circular style on Before.
- Reopening a file restores Undo in the same groups as the open editor. Typing `hello world` is two steps after a restart, not one step per letter.
- Opening a file restores Undo and Redo from `{workdir}/.git-mgr/worklist/undo.json` when the file still matches the saved baseline. A different baseline keeps the file text and drops that path's history. Close, delete, and a successful commit still clear those paths. Ctrl+Z and Ctrl+Y stay on the live buffer.
- Worklist shows **Copy path** to the left of **Clear all Pins**. Click it, or press **Ctrl+C** while the list is open, to copy that row's path (`./<rel>`), or the open file when no row is highlighted. Closing the list leaves **Ctrl+C** with the Files tree and the editor. The Tools terminal keeps **Ctrl+C**.
- Files tree rows keep a pin column and a change-dot column on the right. A Worklist pin shows in the pin column. A file that is not in HEAD shows a dot in the change-dot column. Those columns stay put when the pin or the dot appears or clears, so the name does not move. Folder names stay untinted.
- **Ctrl+L** toggles **Show line changes** on GitHub, History, and Versions previews. While the Tools terminal is focused, the terminal keeps that chord.
- Image and PDF previews (Files, GitHub, History) have **Fit** (default contain on the limiting side), **Fill**, zoom in/out (Ctrl+scroll or pinch at the pointer), and PDF **Previous** / **Next**. Multi-page PDFs stack back-to-back so the scroll wheel moves through pages. Pinch/Ctrl+scroll zoom is a uniform scale about the pointer (no idle layout hop).
- Zoomed image preview: **click-hold and drag** pans the picture; a flick coasts (kinetic, iOS-style friction). Touchpad two-finger pan coasts from the same sampled pan velocity (GTK decelerate is px/s and was slamming to the edge). The pointer is grab / grabbing when the image can pan.
- Files tab OS copy/paste and drop accept documents **and folders** from `FileList` and `text/uri-list` (Nautilus). Destinations stay inside the worktree (never `.git` or `.git-mgr`; dest symlink escape is refused). Clicking empty space in the Files list deselects. Drop highlight wraps the full list allocation.
- Files, GitHub, and History file preview show jailed **jpg / jpeg / png / bmp / svg** as images and **pdf** as the first page (capped bytes; hayro) instead of “binary and is not shown as text.” SVG with an external href is omitted. Not WebKit.
- **Ctrl+Shift+G** (signed-in GitHub account slide-down) uses one combined Pull/Push primary: **Checking for updates** on first cover open, then **Pull**, **Push N Commits**, **Resolve conflicts**, or disabled **All commits are Pushed**. **Cannot pull** continues with **Review changes** (closes the cover). Confirmed **Pull** toasts **Pull complete.** and does not auto-push. The Ctrl+O / Ctrl+Shift+O catalog is unchanged (still **Open repository** on Cannot pull). GitHub tab enter / Ctrl+2 still does not `ls-remote`.
- Opening **Ctrl+O** still does not contact GitHub. After the overlay paints, a background snapshot of each visible worktree (local git only) turns that row’s GitHub mark the system accent color and pulses it only when there are unpublished commits to **Push** or tracking commits to **Pull**. The heading **GitHub** button pulses the same way if any row needs it. The pulse is a 3s glow (half the Tools done-glow speed).
- **Ctrl+Shift+}** opens the Tools pane maximized (or restores half width if it is already covering). Selecting a file that paints Files, GitHub, History, or Stashed preview restores half width so the file is visible; it does not hide the pane. Markdown files keep the last Viewer / Split / Editor choice. A stored Split displays as half-width Viewer while Tools is open.
- **Ctrl+1** / **Ctrl+2** / **Ctrl+3** switch **Files** / **GitHub** / **History**. **Ctrl+Shift+G** switches to GitHub and opens the signed-in account slide-down (no-op for the cover when signed out). Conflict merge helper ignores these keys. Ctrl+2 lands on Unstaged/Staged (closes the account cover if it was open).
- GitHub tab, when you are signed in, always shows the official GitHub Mark and owner/name (or login) as a button at the top. The mark is a symbolic that follows heading text color; with unpublished commits it turns system accent blue. Click it to slide down GitHub account contents (no Signed in as / repository line). Contents start at the top and stay inside the left pane width. The 64px mark stays heading/text color. With no github.com remote (signed in, a local commit) a line under that mark says no GitHub repository has been created and that **Push** creates one and uploads these commits. **About** under the mark is the GitHub repository description as plain text. **Edit** opens a wrapping text field that grows with the description (and with the window); **Save** updates that description on GitHub. **Stars**, **Watching**, and **Forks** sit under About (shown from `{workdir}/.git-mgr/github/about.json` when present, then refreshed on first open of this view without blocking the UI). **Open from GitHub** (under those counts, above the combined primary) opens this repository in the browser when there is a github.com remote. One Pull/Push pill in that view (see Added). The slide-down overlays **Undo last commit** and **Stashed** (those controls stay laid out; the account page uses the sidebar background so the animation is opaque). Sign out is not on that page. Live refresh no longer flashes **No local changes** / **Select a file** over an open file preview. The Files tree and GitHub status omit `.git-mgr`.
- **Push** with no remotes (signed in, a local commit) confirms **Create and push**: empty github.com repository (Private default, optional About, no README), sets origin if missing, and pushes in that dialog. A github.com origin that 404s under your login uses the same dialog and keeps origin. Not a force push. Standalone **Create repository** still does not push; it now defaults Private and accepts an optional About. **Name** must be a path segment and must not already exist on the signed-in account. Typing shows Adwaita `selection-mode-symbolic` (free) or `action-unavailable-symbolic` (taken) after a debounced background GET (the UI does not wait on GitHub). A taken name puts **A repository named … already exists** on that icon’s tooltip, not under the field. Create stays off until the name is confirmed free. The dialog prefers 400px, capped to the window. Name is looked up on a worker as soon as the dialog opens (the suggested name is set after the changed handler is connected). Status icons stay in reserved slots so typing does not resize the layout. The Name row does not show Adwaita’s `document-edit-symbolic` pencil (the widget is hidden, not only faded). Empty/invalid/taken copy is the icon tooltip, not a caption above Cancel. While a push runs, the GitHub account page shows a **Pushing…** progress bar (pack/transfer counts when libgit2 reports them) and the Push control stays disabled.
- GitHub **Stashed files** slides up over Unstaged/Staged from the Stashed control. **Undo last commit** is hidden while that view is open; click Stashed again to return.
- GitHub tab confirmed **Discard all** under Unstaged (right-aligned; every unstaged path; staged files stay). Same as row Discard: worktree ← index, or delete untracked. The index is not changed.
- Files markdown Preview worktree links keep a **Back** control (left of Index; Alt+Left; mouse Back). It returns to the previous file and its scroll place. Heading `#fragment` clicks still scroll this Preview. Tree clicks are not recorded. Dirty leave still asks Save / Discard / Cancel.
- Files-tab **drag-and-drop**: dragging over a folder uses the selected row style; holding **1 second** expands that folder. A **2px** insertion line shows where a copy would land (that file’s parent, or the list end for the worktree root). Drop is still copy into the jailed dest (not move; files are not auto-opened).

#### Changed

- Repository Center uses one left-column scroll. The sections are **Open now** (the open repository only), **On GitHub** (only while signed in; GitHub-linked repositories, not the open one), **Local Repositories** (unlinked repositories in the projects folder, not the open one), then **Archived Repositories**, which opens that page. A repository is listed once. Signed out, **On GitHub** is hidden and the catalog stays up. The window stays 896×512. The preview card is unchanged.
- Repository Center and Repository Management use one card. The order is the title, the kind or status, the archive line, About, then the actions. Name, Owner, and Private are not on that card. **Create & Push** stays a button and uses the folder name (or the name already chosen for that repository) and the private default. The preview still has no horizontal scrollbar.
- The commit confirm asks **Commit to {branch}?** (or **Create the first commit?**). It does not repeat the staged-file count, whether a merge has files staged, or the subject and comment.
- **Use Both** leaves out a line one side removed when the other side did not change that line. The other side's edit of that line is kept. This applies with **Hunk selection** off or on.
- **Use Both** on a conflict writes both sides of every change, rebuilt from the merge base, even when **Hunk selection** is off. **Local** and **Pull** still replace one conflict block.
- After a pull's conflicts are resolved and committed, Pull runs again without another click. Files that merge cleanly are not opened as conflicts. When nothing more is upstream, the button leaves Pull.
- **Pull** on **Repository Management** and **GitHub Center**, after the merged file is discarded, clears that open merge and pulls. It does not show **Merge in progress**. Conflicted files still use **Resolve conflicts**. Uncommitted files still use **Cannot pull**.
- The commit comment lists the staged files and appends `merge commit <local> & <pull>` while a **Use both** file is still staged. A remaining conflict no longer clears that note.
- Stashing a **Use both** file drops only `merge commit <local> & <pull>`. The commit suggestion for the files that are still staged stays. The merge line remains when that file is staged with other files.
- **Stage resolution** stages the Result without a dialog. When **Use both** was used, the commit comment suggestion adds `merge commit <local> & <pull>`.
- Local Commit Data and Pull Commit Data each highlight what that commit added in green and removed in red against the merge base. The panes are not a diff of each other. Result still paints the text a choice added in green.
- **Hunk selection** on a conflict is optional. **Use Local**, **Use Pull**, or **Use Both** keeps that section and moves to the next hunk. Kept lines show **+** and excluded lines show **-** beside the line. A **-** line is gray and italic. Removed fields stay red in the commit that removed them.
- **Local Commit Data** shows the Git Manager mark. **Pull Commit Data** shows the GitHub mark. **Use Local**, **Use Both**, and **Use Pull** are one group on the **Result** line. The group is centered so **Use Both** sits on the compare split.
- On **GitHub**, selecting an unstaged or staged file leaves the conflict preview and shows that file. Deselecting leaves the preview empty. The conflict row stays highlighted while that resolution is open, and a refresh does not reload it.
- **Conflicts** shows a yellow caution icon. The commit box stays visible and disabled, and says **Resolve conflicts to commit.**
- While conflicts are open, Unstaged and Staged collapse to **Files Pending Commit (N)**. N is the number of files that still have changes.
- **Conflicts**, **Files Pending Commit**, **Unstaged**, and **Staged** leave a 12px gap between each header.
- **Use Both** asks **Merge Order**: **Newest** or **Oldest**. **Newest** writes the later commit first. **Oldest** writes the earlier commit first.
- **Local Commit Data** and **Pull Commit Data** show that commit's date at the top right. **Edit** is not on those headers. **Line change** and **Hunk selection** sit to the right of **Result**.
- **Merge Order** is centered. Choosing **Newest** or **Oldest** highlights the date of the commit written first.
- In **Hunk selection**, that same color fills the line numbers of the commit written first. The commit text is unchanged. The fill sits on that line, not at the top of the gutter.
- **Local** and **Pull** show their marks. The choice group is vertically centered on **Result**. **1** keeps Local, **2** writes Newest, **3** writes Oldest, and **4** keeps Pull. Up and Down move between conflict files.
- **5** turns **Hunk selection** on or off. **Use Both** shows a date-order arrow for **Newest** or **Oldest**. Those buttons use the same arrows. **Result** is 45% of the preview height and follows the window size.
- Choosing **Local**, **Use Both**, or **Pull**, or moving between hunks, does not scroll a line that is already on screen.
- **Ctrl+H** turns **Hunk selection** on or off. Left and Right move between hunks. **1** through **4** put the first line of the field just chosen at the top of **Result**. Left and Right do the same for the hunk they select. The scroll waits until that text is laid out.
- Opening a conflict no longer logs a GTK critical about the Result choice overlay. The group is parented before its size is measured.
- **Use local**, **Use pull**, and **Use both** show which one is selected for the current conflict. **Stage resolution** uses the same button shape and keeps the theme color.
- A merge conflict shows **Result** under Local Commit Data and Pull Commit Data. **Use local**, **Use pull**, and **Use both** fill the current conflict in that pane. **Stage resolution** writes it once every conflict marker is gone.
- Merge conflicts stay on the GitHub tab. The file preview compares **Local Commit Data** and **Pull Commit Data**. **Use local**, **Use pull**, or **Stage resolution** writes that copy and stages it. Files and History stay available.
- **Cannot pull** is one third narrower. **Stage for commit** stages the uncommitted files and places the cursor in the commit subject. **GitHub Center** does not open for that case.
- The gray commit suggestion lines up with typed text. The comment box keeps its height while you edit. Reset uses the same gray as the edit icon.
- The gray commit suggestion uses the same size as typed text. **Commit** stays at the bottom right while that suggestion is showing. The edit icon is the same gray. After the field has text, that icon becomes reset and clears the field back to the suggestion.
- **Commit subject** and **Commit comment** each have a small icon. Edit copies the gray suggestion into that field so it can be changed. Add places the cursor when that field has no suggestion.
- A staged rename is one **Renamed** row on the GitHub tab. The commit suggestion uses **rename**. An add and a delete of two different files stay add and remove.
- An empty **Commit subject** or **Commit comment** shows a gray suggestion from the staged files. Leaving a field empty commits that suggestion. Typing replaces only that field. The confirm dialog asks to commit to the branch. A conflict, a merge, or nothing staged keeps the field names.
- **Ctrl+R** and **F5** refresh **Repository Management** and **GitHub Center**. **Pull** from **Repository Management** fetches and merges without opening **GitHub Center**.
- **Repository Management** Pull / Push stays in step with **GitHub Center**. **Pull** shows **Pull N Commits** when commits are waiting. A refresh icon sits at the far right of that header while the page is open.
- **Repository Management** Pull / Push keeps the width of that column for every label, including **Pull**, **Push N Commits**, **Checking for updates**, and **All commits Pushed**.
- **Refresh** in **GitHub Center** checks again for commits to pull, for the open repository and for the clone you are viewing. It does not check every row. A fast-forward writes those files into the worktree before the branch moves, so they show on **Files**. The GitHub tab stays empty.
- **Ctrl+Shift+N** creates a folder only on the Files tab. While Open Repository is open, including on the Files tab, that key runs **Create New**.
- **Undo** and **Redo** hide while **Worklist** is open, so they do not sit on that bar beside **Copy path** and **Clear all Pins**. They return when the list closes.
- The Files pin and change-dot sit together at the right edge of the row.
- Worklist **Copy path** shows **Copied** after a click or **Ctrl+C**, then returns to the copy icon.
- Files tree pins are a little smaller. The change-dot matches the GitHub tab dot. The two columns stay in the same place.
- The top of the GitHub tab reads **Repository Management** and opens the account page (**Ctrl+Shift+G**), signed in or not.
- **Repository Management** shows a dropdown arrow. When the account page is open and there are files to commit, that control closes the page. With nothing to commit, the page stays open.
- A toast that says the GitHub session is invalid can be clicked. That opens **GitHub Center** with **Fix sign-in error** at the top right. That button asks you to sign out and sign in again, then opens the sign-in dialog at the same size.
- **Sign in with GitHub** is the normal alert size again. **Fix sign-in error** uses that same alert size.
- Signed out, **Repository Management** still shows the store location and **About** with **Edit**. A repository on GitHub keeps **Sign in with GitHub** in the accent color, on the same 34px button as **GitHub Center**. A repository only on this computer shows **Sign in with GitHub (optional)** with no accent.
- Signed out, **Sign in with GitHub** sits below **About**.
- With **GitHub Account** off, **Repository Management** stays available, including the store location and **About**. **Sign in with GitHub** and **Open from GitHub** stay in place and do not respond.
- With **GitHub Account** off, **Sign in with GitHub** and **Open from GitHub** are hidden. On the GitHub tab, **Repository Management** stays open when every change is committed or stashed.
- **Create & Push** for a local repository uses **Name**, **Owner**, **About**, and **Private** in the **GitHub Center** details pane. **Create & Push** creates the repository and pushes in that same step. The separate **Create GitHub repository** window is no longer used.
- **Create & Push** opens a small progress window for the upload, with an estimate of the time left.
- **Refresh** in **GitHub Center**, and the list loaded the first time that window opens, removes a github.com remote when that repository is no longer on the account and GitHub says it is missing. The commits stay on this computer. The copy is then a local repository. A remote for someone else's repository that was never on this account stays. Opening the GitHub tab does not remove remotes.
- A repository only on this computer uses the Git Manager icon on **Repository Management** and in **GitHub Center**. A repository on GitHub keeps the GitHub mark.
- The **Create & Push** progress window is shorter, and the status, bar, and time estimate sit in the middle of it.
- The **Create & Push** progress window is a fixed size, half again as wide and a quarter taller than the content-sized window. The status stays centered. It closes when the push finishes, including when the count has already reached the total.
- **Create & Push** opens the progress window immediately and shows **Checking repository name**, **Creating repository**, then **Pushing** with the count. **Cancel** or closing the window stops the upload. If the connection drops, the window closes and reports that the connection was lost.
- **Pull / Push** with nothing to resolve runs without a confirm dialog. **Push** from **Repository Management** turns the **Pull / Push** button into highlighted **Confirm Push**. **Open** is not colored while that confirm is waiting. Conflicts still ask in a dialog.
- **Open** and **Pull / Push** are the same width. The idle label is **All commits Pushed**. **Ctrl+Shift+P** does the same as **Push** on **Repository Management**. **Enter** runs **Confirm Push**.
- **Enter** on **Confirm Push** confirms the push. A refresh while **GitHub Center** is open updates the list in the background and leaves the scroll position and the selected row where they are.
- While a push runs, the **Push** button stays inactive and its label is the count, such as **1 / 10**. The separate transfer bar is not shown for that push.
- **Escape** and **Ctrl+Shift+O** close **GitHub Center** after **Push** from **Repository Management** or **Ctrl+Shift+P**.
- After a commit, the selected file preview clears. Opening **Repository Management** (**Ctrl+Shift+G**) clears it too.
- Opening **Repository Management** makes **Push** the button **Enter** runs. **Enter** runs it from **Ctrl+Shift+G**, the button, and **Ctrl+2** when that page opens on a clear worktree. The focus ring stays on **Push**, including after a commit opens that page.
- A rejected GitHub refresh, or a saved token that cannot be renewed, shows **GitHub session is invalid. Sign out and Sign in again.** Clicking that notice opens **GitHub Center** with **Fix sign-in error**.
- Signed in, the GitHub tab button (GitHub mark and owner/name) opens **GitHub repositories** (**Ctrl+Shift+O**). **Ctrl+Shift+G** still opens the account slide-down.
- **GitHub repositories** puts the open repository in its own row above the GitHub list when that repository is not on GitHub (**On this computer**, **Not on GitHub**). **Create & Push** opens the existing create-and-push dialog. A repository that is already in the list stays a normal row.
- Signed in, the GitHub tab keeps the account page open once pending changes are committed or cleared. **Undo last commit** and **Stashed** stay visible under that page. Pending files close the page and return to Unstaged / Staged.
- A repository that is not on GitHub yet keeps the GitHub logo and uses the same framed **About** box as **GitHub repositories**. **Edit** stores the description in `.git-mgr/data/about.json`. Creating the GitHub repository uploads that description. The line that said no GitHub repository has been created is no longer shown.
- **About** on the GitHub tab and in **GitHub repositories** stays fixed until **Edit**. The same box becomes a field and the button becomes **Save**. **Save** writes `.git-mgr` and, when the repository is already on GitHub, sends the description. If that send fails, the text stays in `.git-mgr/data/about.json` (`pending`) or, for a repository that is not cloned, `.git-mgr/data/about-pending.json`. A later **Save** sends it. Changing the selected repository leaves the editor without writing the draft onto another repository.
- **GitHub repositories** **Pull / Push** shows the same counts as the account primary: **Push N Commits**, **Pull N Commits** (**Pull** when that count is not known), **Resolve conflicts**, or disabled **All commits are Pushed**. Viewing one cloned repository runs one `ls-remote` for that worktree. **Open** stays **Open**. Listing the catalog does not fetch those rows. Pull does not auto-push.

#### Fixed

- **Open Folder** in Repository Center opens the folder of the repository on screen. A GitHub repository with no local copy does not open another folder.
- A push that finds your GitHub repository missing asks to create it only for the repository that is already open. Any other repository says to open it, then use **Create & Push**.
- A repository that already has a remote, including one that is not on GitHub, is not offered **Create & Push**. **Pull / Push** uses that remote.
- Staging for a commit runs only after the chosen repository actually opens. A refused open leaves the previous repository's files unstaged.
- **Create & Push** keeps the repository that was open when the dialog opened. About, origin, and the upload stay on that repository if another one is opened while the dialog is up.
- Clicking the archive icon on the repository card (Repository Center or Repository Management) no longer aborts with `RefCell already borrowed`. **Not archived** and **Archive outdated** still archive without closing. **Archive current** still opens that zip.
- Release builds do not embed the source-tree icon path. Debug builds still search `data/icons`. An installed macOS bundle is searched at `Contents/Resources/share/icons`. A save or commit during **Archive & Close** says **Archiving — save will be available when it finishes**.
- **Archive & Close** saves the open file before the uncommitted-changes warning. While the zip is packed, the editor does not accept typing, file switches, or saves into the worktree. If the editor is dirty again when the zip verifies, the repository stays open and is not trashed. The Archive & Close icon is registered from the app's icon directory, and falls back to the package icon when that name is missing.
- **Commit subject** and **Commit comment** accept typing and delete again. The add or edit icon sits beside each field. Edit still copies that field's suggestion in.
- Signed-in GitHub actions renew an expired user access token with the saved refresh token and retry once. A rejected refresh token still asks to sign out and sign in. Open, timers, tab enter, and file watch do not refresh. A git failure that never sent the saved token is not treated as a dead session.
- While the Tools terminal has the keyboard, Git Manager shortcuts wait, including Esc. **Ctrl+]** closes the pane. Clicking outside the terminal gives the keyboard back and leaves the pane open. Esc on the pane chrome still hides the pane.
- Markdown Preview prose stops at 46rem (506pt at the document 11pt size, about 675px at the usual text scale) and stays centered in a wider pane. A narrower pane, including Split, still uses the full width.
- **Enter** on a folder in the Files list opens or closes that folder. It no longer closes the application.
- Files auto-save still writes keystrokes that arrive while the previous save shows up on disk. That echo is this editor's own write. It no longer cancels the quiet timer. A different program changing the file still leaves those keystrokes unsaved.
- Opening **Worklist** in the editor keeps **Undo** and **Redo** where they are. The path button no longer jumps to the left.
- On the Files tab, **Enter** on the selected file moves the keyboard into the editor. **Esc** returns to the file list so the arrow keys move between files again. The file stays open.
- Opening an empty repository updates the Files list. The previous repository's files no longer stay on screen. The list shows **Empty Repository** and **Create a File (Ctrl+N) or a Folder (Ctrl+Shift+N).** A filter that matches nothing does not show that text.
- Vendor `.deb` lintian accepts `git-mgr`. The `embedded-library freetype` match is skrifa's tricky-font name list (`HuaTianSongTi?`). The 0.3.0 Debian changelog trailer is Friday 18 Sep 2026.
- The Before preview header uses the same window background as After. The text paper stays on the diff and no longer fills the header band.
- **About** on the GitHub tab and in **GitHub repositories** is one text view inside the framed box. **Edit** makes that same text editable. **Save** returns it to fixed text. The two places use the same frame.
- **About** accepts typing after **Edit**. The framed scroller stays non-focusable while the text is fixed, and **Edit** makes that scroller focusable before the text view takes the keyboard. A non-focusable scroller was blocking the text view.
- **About** has **Cancel** beside **Save**. It drops the unsaved text. Arrow keys move the cursor in the GitHub tab field instead of the sidebar list.
- The GitHub tab **About** box is 50% taller than the one in **GitHub repositories**. **Push** on that tab uses the same 34px button as **Pull / Push** there.
- Raising that About frame no longer logs a GTK critical. The maximum height is cleared before the taller minimum is set.
- GitHub tab **Push** opens **GitHub repositories**. When that repository is already on the GitHub account, **Pull / Push** runs there and the progress bar shows the transfer. A repository that is not on GitHub only opens the window.
- **GitHub repositories** is renamed **GitHub Center**. On a synced repository that is already current, the tab button reads **GitHub Center** and opens that window. **Open from GitHub** sits under Push.
- **GitHub Center** shows **Local Repository** for a repository that is only on this computer. The GitHub tab shows that same designation above **About**, or **Public** / **Private** with **On device** when the repository is on GitHub.
- The GitHub mark and name at the top of the GitHub tab opens the account page (**Ctrl+Shift+G**) whether or not you are signed in. Signed out, that page offers **Sign in with GitHub**. **Ctrl+Shift+O** still opens **GitHub Center**.
- **Open** in **GitHub repositories** opens the local repository again. The click no longer aborts with `RefCell already borrowed` while the catalog dialog closes.
- The public GitHub client ID is compiled into the app again. An empty packager option does not strip it. Preferences still does not show the field.
- Turning **GitHub Account** back on and choosing **Sign in** no longer stops with “GitHub sign-in is not available” when this build has no client ID but one is already saved on the machine. The Preferences field stays hidden.
- Versions **Copy** asks **Copy to current file?** The note names the commit and points to the GitHub tab. Enter confirms **Copy**. Escape cancels.
- Versions **Commit message** gives Enter to **History**. Opening that commit places its top on the bottom edge of the tabs.
- Versions **Commit message** has a close button at the top right. **History** on that card opens the commit and keeps the list scrolled there.
- Versions **Commit message** opens without selecting the message text. **History** on the right of the short id and author switches to the History tab and opens that commit.
- Versions **Commit message** uses the History layout: date and short id, subject, the message, then the short id and author. Clicking the short id copies the full id. **Ctrl+I** opens it while Versions is open. Otherwise Ctrl+I still toggles the markdown Index.
- Older and Newer use the same flat button as the version list. **Alt+Left** and **Alt+Right** step them while Versions is open. **Enter** copies that version into the current file when the list is closed. The Tools terminal, the commit composer, Find, and Filter files keep Enter.
- Up and Down move the Versions commit list after Ctrl+B. The file tree no longer takes those keys while the list is open.
- The Versions commit list uses the Recent Edits overlay. **Ctrl+B** opens it while Versions is open. Up, Down, Enter, and Escape behave the same way.
- **Ctrl+Shift+V** toggles Files **Versions**. While the Tools terminal is focused, that chord still pastes.
- Opening Versions from markdown Split no longer shifts Current 1px to the right. The divider stays on Before, and the pair uses the same half as Split.
- The Files editor, Versions, and other source views use one line-number gutter. Opening Versions no longer reflows the source into a different column.
- Files **Versions** puts framed **Close** on the right of After, where **Open** sits. **Open** stays hidden while Versions is open. Commit message and Copy stay on the right of Before.
- Files preview and editor toolbar buttons share one hover. The fill eases lighter, a press goes further, and Index, Versions, and the active view mode stay filled while on. A disabled button does not brighten.
- Markdown Split Preview fills its half of the file view. The measure no longer tightens that pane into a narrow centered column.
- Opening or closing Tools reflows wrapped lines with the column. Preview and the editor keep wrap while the pane moves, instead of holding the old line breaks until it stops.
- Opening a markdown file while Tools is already open shows Preview, Editor, or held Split beside the pane. Held Split no longer leaves a blank column between Preview and Tools.
- With Tools open, switching repositories no longer centers **Select a file** under the pane. That empty page sits in the column beside Tools.
- Opening a different file starts at line 1. A short source file opened after a long one no longer stays on its last line when the previous scroll is still coasting.
- Closing Tools on a markdown Split holds Preview in place and slides the Editor out from behind it. Preview no longer grows with the pane.
- Opening Tools shrinks the file column to the space beside the pane. Markdown no longer pins that column at full width, so the file is not stuck under the overlay. The open pane fills the remaining column. A source file does not keep a markdown cover that froze the old width.
- Split Preview no longer clears and repaints the whole page on each key. A change that keeps the same blocks updates those blocks in place, so code formatting stays and the page does not jump. A real structure change keeps the scroll place.
- Viewer, Split, and Editor follow the last choice from the header or Ctrl+Alt+1 / 2 / 3. Opening another markdown file, or switching Tools sessions with Ctrl+=, keeps that choice. It does not snap back to Viewer or to a side-by-side Split.
- Choosing Viewer or Editor while Tools is open keeps that pane at half width. Viewer does not grow under the Tools pane. Closing Tools restores the choice you made, and Ctrl+= does too.
- Up and Down in the Files list scroll only far enough to keep the highlighted row in view. Recent Edits does the same: its list fills the menu and scrolls with the highlight.
- Recent Edits is dimmed when there are no uncommitted files to open, the same weight as a disabled header button.
- New file and New folder button tooltips include Ctrl+N and Ctrl+Shift+N.
- The New file and New folder dialogs no longer say that paths outside the worktree and `.git` are refused.
- New file and New folder open with the name field focused, so you can type a name and press Enter to create.
- **Ctrl+Shift+F** switches to the Files tab from any tab and focuses Filter files. Ctrl+F stays Find in the open file.
- Opening a file no longer reads the whole buffer back out of the editor or builds a markdown preview twice. Files over 256KB and code blocks over 24KB skip syntax coloring. A heavier preview fills in slices so the window can keep drawing. Choosing a Recent Edits row opens the file on the next frame, after that list lays out.
- Selecting or opening a folder in the Files list keeps that list where you scrolled it.
- Choosing a row in the edited-files list no longer asks that list for a maximum width below the minimum left by the previous file. GTK was logging a critical warning for that, and a snapshot warning for an indicator that had no allocation.

#### Changed

- **GitHub repositories** puts **Pull / Push** on the details side, to the right of **Open**. **Open** stays **Open** for every repository already on this device, and **Pull / Push** shows for each of those. A list row lights up when that clone has commits to push. The click still resolves conflicts, or shows **Cannot pull**, or **Pull**s, before a confirmed **Push**. Pull does not auto-push. Selecting a row does not `ls-remote`.
- Signing in from **Ctrl+Shift+O** crossfades **Preparing GitHub** into **GitHub repositories** in that same window when the cache write finishes.
- **Preparing GitHub** uses the same width and height as **GitHub repositories**, with the GitHub mark at the top of the content.
- **Ctrl+Shift+O** still opens when **GitHub Account** is on and you are signed out. The catalog has no repositories and says to sign in. **Sign in** opens the normal sign-in dialog. After sign-in, **Preparing GitHub** lists repositories and stores About in `.git-mgr` with a progress bar and a time estimate.
- **Sign in with GitHub** shows the one-time code in a monospace block. A copy icon beside it copies that code and briefly shows Copied.
- **Preferences** is one page. **Projects folder** sits under **Repository**. **GitHub Account** can be turned off; if you are signed in, a dialog warns that you will be signed out, then sign-in stays blocked. The client ID field is gone. Sign-in uses the built-in public client ID only.
- **Preferences** lists **Pin root README.md** under **Repository**. **Wrap Lines Automatically** sits under **Display**.
- **Preferences** can turn on **Pin root README.md**. Opening a repository then pins `README.md` at the worktree root in Worklist when that file exists. Turning the switch off leaves a pin that is already stored. **Synchronize scrolling** is no longer a switch; markdown Split stays synchronized. **Line change only** is no longer a switch and stays off until **Ctrl+L** or the preview delta button.
- With a file selected, a path longer than the ellipsized label width no longer leaves the Worklist header wider than the list. Both use the full path, including **Clear all Pins**, and the name is not cut off.
- Worklist leaves out the file already shown in the header when that file is pinned or edited. The first remaining row is highlighted. With a file selected, the list height matches those remaining rows.
- Worklist rows are wide enough for the file name again. The list height follows the single-line rows, so there is no empty band under the last file.
- **Ctrl+Shift+.** pins or unpins the file open on the **Files** tab. Shift makes that key `greater`, so both names are bound. The Tools terminal keeps the chord. Right-click a file in the worktree for **Pin to Worklist** (or **Unpin from Worklist** when it is already pinned).
- The open **Worklist** header uses the same 12px corners on top as the list uses on the bottom. Closing drops the list first, then eases the button back, so the header does not leave a gap. Navigation chords close the list. Those chords are the live shortcuts for switching tabs, Open Repository, the GitHub catalog, and the other navigation actions.
- The open **Worklist** header and the list under it use one width, the room the path has before the other header controls. With a file open and the list closed, a pin to the right of that button pins the open file.
- An open **Worklist** keeps **Worklist (Ctrl+B)** on the button when no file is selected. When a file is selected, that button keeps the file path.
- Opening **Worklist** widens the same button into the header over 220ms. **Clear all Pins** sits on the right of that bar, and the file rows grow down from it. The pin on a row fades in on hover and turns accent when pinned. Right-click is **Pin** or **Unpin**, and **Go to GitHub to Commit**.
- **Worklist** pins stay at the top in the order they were pinned, including after a commit. Hover a row for **Pin**, or right-click, or press **Ctrl+Shift+.** (that chord pins the open file when the list is closed). **Delete** unpins the hovered or highlighted row. **Clear all Pins** sits on the right of the **Worklist** heading. Pins are `{workdir}/.git-mgr/worklist/pins.json` (relative paths only).
- **Worklist** (Ctrl+B) is the Files edited-files list. With no file selected the control reads **Worklist (Ctrl+B)**. Rows are the worktree modification time, newest at the top. The same time keeps path order. The shortcut help names **Worklist**.
- The Files header stays up when no file is selected. Undo and Redo stay in that bar and are disabled. Versions is hidden until a file is open.
- With no file selected, the edited-files control reads **Recent Edits (Ctrl+B)**. One or more uncommitted files open that list. A selected file still shows its path, and the menu still waits for two or more.
- Recent Edits (Ctrl+B) takes Up and Down to move the highlight and Enter to open that file. Escape closes the list.
- The Files header path stays plain `./<rel>` text until two or more uncommitted files can be opened. Then it is a 34px control, kept in the viewer half in Split and clear of Viewer/Split/Editor. While Tools is open the path uses that already-narrow header and is not halved again. The menu lays its rows out before it opens, then grows down from the path over the preview in one motion, sharing that control’s fill the way **Open Repository** does. The list is an overlay of the window, above the preview, and grows like **Open Repository**. A second click on the path closes it. The path’s bottom-left corner and the list’s top-left corner are square where they meet. **Ctrl+B** opens or closes it. The tooltip names that shortcut. Choosing a row opens that file. A deletion that removed the file is omitted. A commit removes those paths on the next status refresh.
- Open Repository rows show the path under each repository name from home as `.` (`./code/git-manager`). A repository outside home keeps its full path.
- The Files header path label stays `./<rel>`. Hovering it shows that file under the repository opened with Ctrl+O / Open Repository, with `$HOME` written as `.` (`./code/git-manager/README.md`). The HeaderBar Open Repository button reads **Open Repository** until a repository is open, then that repository's name (`git-manager`). Its tooltip uses the same `.` form for the open repository, or for the projects folder when none is open (`./code/git-manager`).
- Files tree names that are not in HEAD use the warning color (edited, staged, or new). Folders are not tinted. That color does not mean unpublished to GitHub.
- Files editor auto-saves the open worktree file after a quiet moment, and flushes on leave, Ctrl+S, commit confirm, and Close Repository. The header Save icon stays hidden while you type. The header Discard button and the Save / Discard / Cancel leave dialog are gone. The file is saved locally and still needs Stage and Commit. Undo still works after the write.
- Files **Undo** and **Redo** (header buttons, Ctrl+Z, Ctrl+Shift+Z, and Ctrl+Y) keep a separate undo stack per open path. Switching files does not clear it. A successful commit clears the stack only for paths in that commit. Close Repository clears every retained stack.
- The Files header Save icon (`document-save-symbolic`) stays hidden while you type, and the path does not show a dirty dot. Auto-save writes the file; **Ctrl+S** still flushes immediately. There is no Discard button. **Undo** and **Redo** stay in the header while a file is open and are disabled when that stack is empty. **Versions** sits at the far right of the file header, after Viewer / Split / Editor. Hovering that cluster widens it toward the path. Versions stays at the far right. It is not part of that cluster or the Tools pane.
- Opening a repository in Git Manager writes `{workdir}/.git-mgr/` (library and GitHub catalog cache, never tokens). Those writes append `.git-mgr/` to the local git exclude so `git add` does not stage that cache. The app does not edit the repository `.gitignore`.
- Files raster preview (jpg / jpeg / png / bmp) decodes with the `image` crate into `gdk::MemoryTexture` (`R8g8b8a8`). SVG rasterizes with `resvg` (usvg parse, no `resources_dir`; external href omitted) into the same `R8g8b8a8` texture. PDF first page rasterizes with `hayro` into the same `R8g8b8a8` texture (fail closed on encrypt/parse/empty). Markdown `![](src)` raster and SVG use `paint::texture_from_media_bytes`. Byte and pixel caps are unchanged. Decode is `image` / `resvg` / `hayro`. Not WebKit.
- Workspace `rust-version` is **1.92** (edition still 2021). Cargo declares `image` 0.25 (jpeg/png/bmp only), `resvg` 0.48, and `hayro` 0.7. Debian rustc (~1.85) cannot build hayro 0.7; this `.deb` already vendors a prebuilt binary. Not WebKit.
- GitHub tab **Undo last commit** stays for unpublished tips (Ahead or no upstream). It is hidden (not a dead click) when the tip is published (Even / Behind / Diverged) or classify fails. Hidden while Stashed files is open or conflicted. Does not rewrite published github.com history.
- The HeaderBar unviewed-complete dot sits immediately on the **right of the path text** (not the far-right of the 240px path button). Ctrl+O worktree rows keep the Git Manager icon done-glow and no longer prefix a complete-dot to the left of that icon. Switch session still shows the left complete-dot.
- The signed-in GitHub account slide-down no longer paints Push from unpublished ahead only. The same pill follows the next legal Pull or Push step (no second Pull button). Catalog Open / Pull / Clone is unchanged.
- Ctrl+O no longer uses a collapsed **GitHub** expander between Repositories and Folders. When you are signed in, a **GitHub** button sits on the right of the Repositories heading and opens a catalog of GitHub repositories. Already-cloned matches are highlighted and open locally; others confirm clone into the projects folder. Opening the overlay still does not contact GitHub. The first repository is highlighted so Enter opens it. That heading button uses the same framed Adwaita style as Files Versions **Close** / **Open** (34px, heading text color), not a pill and not a flat control with the list accent wash. **Ctrl+Shift+O** and the primary-menu **GitHub** item (signed in; replaces Signed in as …) open the same catalog. The heading button stays enabled when you are signed in (it does not wait for the GitHub tab to paint). On each worktree row the GitHub mark sits on the right, immediately left of the local status icon. Row status and GitHub slug paint from `{workdir}/.git-mgr/library.json` and refresh off the UI thread (local git only). GitHub `pushed_at` is remembered from the catalog list (date compare, not a silent fetch). The GitHub mark pulses only from local ahead/behind. The catalog dialog paints `{workdir}/.git-mgr/github/repos.json` immediately and lists GitHub in the background. **Refresh** shows `view-refresh-symbolic` left of the label and spins in that slot while the list loads. **Ctrl+Shift+O** selects the currently open GitHub worktree when it is in that list; rows rebuild only when owner/name/visibility/`pushed_at` changed. Selecting a row opens a right-hand **About** preview (Stars / Watching / Forks) with **Open** or **Clone**. About paints from `{workdir}/.git-mgr/github/catalog-about.json` when present; a missing slug GETs off the UI thread with a spinner on About. The preview column stays 360px; About wraps to that width and scrolls so the dialog does not grow. Selecting a cloned row checks for updates off the UI thread (`ls-remote`, no ref update) so the list still scrolls; **Open** is disabled as **Checking for updates** with a spinner in front of it, then **Open** or **Pull**. **Pull** fetches and merges in one click and toasts **Pull complete.** Conflicts open a **Resolve conflicts** dialog (file list) then the merge helper (Ours / Theirs / Result). Uncommitted changes open **Cannot pull** (dialog title; 75% wider; Files list like **Undo last commit**; Enter opens the repository) then **Open repository** so you can commit, stash, or discard before Pull again. List status under each name is **On device** or **Cloud stored**, not Open/Clone. Local rows show `object-select-symbolic` on the right instead of a color wash; cloud rows show `folder-download-symbolic` to clone. Both suffix icons use the same circular slot so they line up. **Open** closes the catalog. Clone confirm is “This will clone a copy into {path}.” then a progress bar with remaining time and **Cancel**. A finished clone toasts **Cloned** (not cancelled) and updates that row in place (selection stays). Arrow keys move the catalog list even when the header has focus and keep the selected row in view; Enter Opens, Pulls, or starts Clone. Signed-in HTTPS github.com clones use the GitHub session (not a second Git credential prompt). The heading-button tooltip is **Ctrl+Shift+O**.
- Files **Versions** keeps the Files tree width and the Before/After header height. **Close** and **Open** are 34px tall like the other header buttons. The version dropdown shrinks instead of widening the panes.
- The primary menu (F10 / hamburger) lists **Open Repository** (Ctrl+O) below Light / Dark / Follow System. It opens the HeaderBar repository list. It no longer includes **Recent**, **New Window**, **Fetch**, **Push**, **Close Repository**, or the folder-chooser **Open Repository…**. **Push** stays on the signed-in GitHub account page. Recents still order the Ctrl+O list. Empty GitHub **Open Repository…** still opens a folder chooser.
- Workboard **warn-hygiene-v1** complete: annex archived at [`docs/plan/archive/warn-hygiene-v1/`](docs/plan/archive/warn-hygiene-v1/). Release `git-mgr` unused warnings 0. GUI does not silently refresh GitHub tokens. History stays paged. No GUI/CLI change.
- Files **Versions** stays on only while that file is selected. Clicking another file or clearing the tree selection closes it. Older/Newer and the date-sorted dropdown sit on the left of Before. **Commit message**, **Copy into current file**, and framed **Close** (same control as After **Open**) sit on the right of Before. Copy uses Adwaita `application-exit-symbolic`; Commit message uses `help-about-symbolic`.
- Files tab **Properties** is a fixed 400px-wide dialog (one-third narrower than 600px). Values still use the remaining row width and ellipsize; they do not wrap into a second column.
- GitHub account slide-down overlays **Undo last commit** and **Stashed** instead of clipping those controls away. The sliding page is filled with the sidebar background so the animation is not transparent.
- Switching repository (Ctrl+O) closes the GitHub account slide-down (and Stashed files) so the GitHub tab shows Unstaged/Staged for the new worktree.
- Files-tab drop still outlines the full list; folder hover is the primary drop affordance, with an insertion marker on file rows and at the list end.

#### Security

- GitHub OAuth still keeps access and refresh tokens in libsecret. The GUI does not POST `grant_type=refresh_token`; expired access tokens need **Sign in** again (never on open, timer, tab enter, or FileMonitor).

#### Fixed

- Preview, Split, and Editor are one mode for every markdown file. Choosing one keeps it for the next file and for a Preview link. It does not stick to a single path. The first file still starts in Split. Tools still covers Split as Viewer.
- Markdown Preview and Split show the joined Back and Forward pair while the Preview pane is on screen. Editor and other files keep those buttons hidden. Alt+Left, Alt+Right, and the mouse buttons still walk markdown links outside Editor. Index stays hidden in Editor.
- Files Back and Forward stay in the header while a file is open and sit as one joined pair, rounded on the outer ends. Each is inactive when that direction has no file. Inactive Back, Forward, Undo, and Redo keep a readable icon. Forward returns along markdown-link hops after Back. Opening a different file clears Forward.
- Opening Tools on markdown Split keeps Preview in place and tucks the Editor behind it. Preview does not grow to full width under the Tools overlay. A prior Editor visit no longer leaves the editor painted on top. Closing Tools keeps Undo and Redo off the Index slot until they sit on the editor half.
- Markdown Preview hides Undo, Redo, and Versions. Split and Editor show them again. Shortcuts follow the buttons.
- Files auto-save no longer refuses with “changed on disk” when the timestamp moved but the bytes are still the last write. A different byte string is still not overwritten.
- Files Undo and Redo sit at the left of the editor half in Split. Opening Tools on a markdown file hides Versions, and hides Undo and Redo unless Editor is showing.
- Undoing a Files edit back to the opened document turns Undo off and leaves Redo available. Auto-save does not move that original text.
- Typing in Files keeps Undo and Redo enabled for the whole keystroke. The clear undo reading at the start of the key is confirmed only after that key finishes, so the buttons no longer turn off before auto-save.
- Typing the next character in Files no longer disables Undo or Redo before auto-save. The buttons follow the undo stack, which stays available for that keystroke. They disable only when that direction has no step.
- Typing in Files no longer flashes a Save icon or a dot after the path. Undo and Redo stay visible and are disabled when there is nothing to undo or redo. Versions sits at the far right of the file header, outside the Viewer / Split / Editor cluster and outside the Tools pane.
- `./src/build/run-dev.sh` no longer fails offline while `cargo audit` fetches the RustSec advisory database. Certify runs `cargo audit --no-fetch` against the local `~/.cargo/advisory-db`. Launch and compile default `CARGO_NET_OFFLINE=true`. In-app network stays on explicit GitHub actions.
- Markdown Preview images use the same block spacing as prose (they no longer reserve native pixel height).
- Files right-click **Paste** is enabled when the OS clipboard has a FileList or `text/uri-list` (Nautilus copy), not only after in-app Copy. After deselecting the tree (empty list), Paste lands in the worktree root.
- Opening a markdown file while Tools is open, including a Preview link, still stores Split and keeps Preview in place with the Editor tucked behind it. Preview does not grow to full width under the Tools overlay. Closing Tools still restores Split.
- Files markdown Preview paints `![alt](./file.jpg "title")` from the dest path (the title is not the file) and gives the jailed texture a visible height. `http(s)` / `file:` / `data:` / HTML `<img>` stay omitted.
- Image preview paints a canvas dest from the **live allocation** (contain Fit is centered; pinch zooms that dest). It does not size_request a Picture from the top-left. Multi-page PDF Fit is still width-fit for stacked scroll.
- Pinch-zoom no longer logs `Gdk-CRITICAL gdk_event_get_event_type` (GTK 4.18 `bounding_box_center` on a null last-event). Focus uses the gesture’s last sequence point.
- Files markdown Split Preview fills when a new `.md` is opened and rebuilds while you type (16ms debounce). `![](src)` paints jailed worktree images from capped bytes (jpg, jpeg, png, bmp, svg) instead of a filename load; `http(s)` and HTML `<img>` stay omitted, and SVG with an external href is omitted. Fenced code uses line-height 1 with no extra SourceView line padding.
- Stash (and commit / Pull merge) on a GitHub clone no longer fails with `config value 'user.name' was not found`. If Name and Email are already remembered (Initiate Git) or in Git’s default config, they are written locally. If they are not on file, the same Name / Email form as **Initiate Git** is shown; Save writes local identity and continues. It does not write global Git config.
- Ctrl+O GitHub marks no longer turn accent and pulse just because GitHub `pushed_at` is later than HEAD (that is true after a normal push). Color and animation run only when the local tracking graph is ahead (Push) or behind (Pull).
- History no longer paints empty rows while scrolling. Older pages keep the viewport first index (they do not shift the window by overscan again), instantiate the next slice without rebuilding the rows already shown, and spacer rows keep their height without looking like blank commits.
- Files markdown Split still does not live-pair while Tools is covering or while Viewer-only / Editor-only. Closing Tools no longer live-pairs or records heading spans mid-spring; it reapplies the stored span to both Split panes after rest so wrap-width change does not desync Viewer and Editor. Switching Viewer / Editor / Split still restores the other visible pane.
- Files markdown Viewer keeps the Editor pane at the same heading while you scroll Preview (full-width stack under Viewer). Switching to Editor no longer waits on an idle restore, so the caret place does not skip or snap.
- Closing Tools on a markdown file selects Split in the header when close starts and untucks Editor on the overlay spring, without a last-frame restack. The overlay translates off at rest width (same Adwaita spring as open). Shrinking `max_sidebar_width` every frame reflowed VTE and stalled on the pane min-width, which paused the slide around halfway.

### [0.3.0] - 2026-09-18

#### Added

- GitHub Unstaged, Staged, and Stashed files support multi-select (plain click, Ctrl+click, Shift+click) and a right-click menu: Stage, Unstage, Discard, Stash, Unstash, Delete, and Edit in Files (Edit on one file). Right-click **Unstash** on two or more Stashed files uses **Which files to keep?** (Stashed / Latest) on those files only. Two or more selected files show “N files selected” in the preview instead of Before/After.
- Files editor header **Versions** toggles a Before/After view versus **Current** (no Then heading). Older/Newer plus a date-sorted dropdown jump commits. The info button shows date, copyable commit id, and the message. A **delta** icon immediately right of **Current** (and of **After** on GitHub and History) hides unchanged lines (GSettings `line-change-only`; tooltip “Show line changes”). Confirmed **Copy into the current file** pastes the selected version over the current file (unstaged). GitHub lists it as a change to commit. Close or Escape exits. Right-click a file in the Files tree for the same **Versions** view, or **Properties** (name, type, size, location, dates, permissions, owner, group). Versions sits above Properties at the bottom of the menu. Folders have Properties last.
- GitHub tab confirmed **Undo last commit** names the short id, subject, and files, then removes the unpublished tip; files stay staged. Shown on the clean page and above the composer (hidden while conflicted). Distinct from History Restore.
- GitHub tab **Stash** sits under the Staged list (reversed-return icon) and stashes **only staged files**. Each stash expands to the files inside (Before/After). Confirmed **Unstash** (pop) and **Delete** (drop).
- GitHub tab hunk staging is opt-in: After-header **Hunks** parses hunks and shows a floating nav at the bottom of Before/After. **Stage hunk** / **Unstage hunk** / confirmed **Discard hunk** apply one zero-context git hunk. Clicking a file is a review, not hunk mode. History preview does not show hunk verbs. Whole-file + / − / Discard unstaged stay on the change row.
- GitHub tab **Edit in Files** on unstaged and staged change rows switches to Files, expands folders to that path, selects the file, and opens it. Click still shows Before/After. After-bar Open still uses the desktop handler.
- GitHub tab **Discard unstaged** (confirmed): restores a file from the index, or deletes an untracked file. The index is not changed. This is not the Files editor buffer Discard.
- Tools VTE tabs use the GNOME Terminal right-click menu (Copy, Copy as HTML, Paste, Select All) with **Ctrl+Shift+C** / **V** / **A** and **Shift+Insert** paste. VTE owns the popover (Shift+right-click when a TUI captures the mouse).
- **Switch session** (Ctrl+=) jumps to a worktree with an unviewed completed Tools task before cycling or opening the session list. Completed sessions sort to the top of the list.
- An accent record-dot sits to the left of the session icon on Ctrl+O worktree rows and Switch session rows when that tree has an unviewed completed task (hidden while a command is running).
- When a Tools task finishes on a worktree you are not viewing, the Ctrl+O path button shows an accent dot, and that repo's ring pulses a glow until you open it. A desktop notification, toast, and the freedesktop `complete` sound still fire.
- **Ctrl+Shift+W** closes the selected Tools tab. If a foreground command is still running, a **Close tab?** alert asks first (Cancel by default). Shell `exit` and Close Repository do not confirm.

#### Fixed

- Files editor dirty mark sits after the path (`./README.md •`), not before it.
- Files markdown header Save / Discard and Viewer / Split / Editor controls use the same 34px circular size as Index (16px symbolics; no extra track padding).
- History live refresh no longer rebuilds the commit list when the newest page of commit ids is unchanged.
- Per-file Unstash **Which file to keep?** stays stacked (Latest on top). The path wraps in the extra child (32-character cap) so a long name cannot widen the dialog into a Cancel / Stashed / Latest row.
- Right-click on a Stashed files row opens Unstash / Delete even after the Stashed preview is showing. Unstash/Delete icons no longer swallow that click.
- Stashed files row **Delete** removes that listed file only. Other files in the same stash stay. The last remaining file drops that stash.
- A Stashed files preview with no Latest side (no post-stash edit) shows **Unstash** on the visible Stashed preview header (not the hidden Before pane).
- Stashed vs Latest **Unstash** / **Keep** on one file now selects the next remaining Stashed files row and updates the preview. The last remaining file still returns to Unstaged/Staged.
- Stashed vs Latest **Keep** (and **Unstash**) on one diverging file now drops that path from **Stashed files**. Keep was only closing the compare, so the file stayed listed next to the worktree copy.
- Row **Unstash** on a tracked file no longer leaves that path in **Stashed files** (a first-parent deletion next to the restored worktree copy). The stash tree restores the first-parent blob, or drops a path that was new in the stash.
- Stashed files live refresh no longer rebuilds the file list when the stash listing is unchanged, so clicking a listed file is not interrupted about once a second.
- Stashed files ignores a click whose row was removed, and does not paint a preview for a file the user already left.
- Row **Unstash** on a diverging file always opens Stashed vs Latest (date and size) for **that path**, not the batch keep dialog. Preview **Unstash** / **Keep** applies that side without a second dialog.
- Row **Unstash** (and preview Keep) writes only that stashed path. Other files in the same stash stay until Unstash all or Delete.
- Stashed vs Latest **Review each** stays open until Keep. Apply only after every path is decided; Keep is armed after 200ms. Live Git refresh (`restore_change_preview` / History reload) does not replace or empty that view. See [CLI-GUIDE.md](CLI-GUIDE.md) ([Unstash / Review each](CLI-GUIDE.md#unstash--review-each)).
- Unstash prompts only when a worktree file was edited after the stash. A path that still matches HEAD at stash time applies without a duplicate dialog. **Review each** leaves the stash in place on Escape.
- GitHub **Stashed files** sits to the right of **Undo last commit**, with a count of stashed paths. Clicking it swaps the GitHub pane to a file listing (click again to return). Each **staged** row has **Stash this file**; **Stash all** stays under Staged.
- GitHub Discard unstaged uses `edit-clear-all-symbolic` in theme destructive red. Each **staged** row has a **Stash this file** control. **Stash all** stays under Staged, right-aligned.
- GitHub Discard unstaged uses `edit-clear-all-symbolic`; Stash uses `document-revert-rtl-symbolic`.
- Stash and Unstash icons use theme warning yellow (`@warning_color`). Stashed files **Unstash** uses `document-revert-symbolic`; the trash control uses theme destructive red.
- Stashed files list matches GitHub/Files row icon and text size. Preview uses one activate (no second click gesture), so the row stays selected.
- Toggling GitHub **Show line changes** no longer hides **Manual hunk stage selection**.
- GitHub After header **Show line changes** and **Manual hunk stage selection** are a linked pair of circular header toggles (same chrome as Versions / Index).
- Files Versions opens the prior commit when the selected blob would match Current.
- Files Versions dropdown no longer grows the window to the longest commit label. The closed control is 220px with ellipsized text; the popup is 480px so date, id, and subject fit.
- Tools tab bar keeps a title-sized tab pill when only one tab is open. Adwaita `.single-tab` had dropped the fill, so one tab looked like a bare title.
- History commit subjects with `&` (and `<`) no longer fail Pango markup. `use-markup` is off on the expander, and the subtitle is set **after** `build()` (gtk-rs construct properties still parse markup). The warning no longer clears the caption.
- GTK 4.18 now parses Tools pulse and done-glow `@keyframes` (separate `0%` / `50%` / `100%` blocks). Theme CSS uses physical margin/padding/border; ignored `max-width` and `overflow` declarations are gone. Preview measure stays on `AdwClamp`.
- Unviewed-complete Ctrl+O rings pulse an accent glow: `-gtk-icon-shadow` on the symbolic plus `box-shadow` on a 16px halo box. `GtkImage` does not paint `box-shadow`.
- Path-button and Tools tab CSS no longer set GTK-unknown `max-width` / `width` / `max-height`. Size stays on `min-width` / `min-height` and the path button `width_request`.
- Ctrl+O repository rows no longer reserve an 8px session-dot slot on the left. The dot still appears when a Tools session is active.
- Ctrl+O status icons paint again. The suffix starts hidden (so GTK does not map it); refresh now follows the list row instead of `icon.is_mapped()`, which skipped every repository.

#### Changed

- History lists a window of newest commits (paged git walk on a worker thread). Older commits load as you scroll. Accordion, Restore, and Before/After are unchanged.
- Files tab **Properties** does not highlight the name on open, omits Permissions, and shows Parent Folder as a home-relative path (`~/code/git-manager`).
- Files tab **Properties** values use the remaining row width (no character wrap into a narrow right column).
- Files tab **Properties** is a fixed 600px-wide dialog (GNOME Files-style icon, name, and preference groups).
- Files tab **Properties** uses a GNOME Files-style layout: large mime icon and name, then preference groups with values on the right (Type, Size/Contents, Parent Folder, times, Permissions).
- Files tab multi-select context menu is Copy, Paste, Delete, and Properties (no New file/folder, Rename, Expand all, Collapse all, or Versions). Properties combines the selected items and uses a wider dialog.
- Files tab **Delete** on two or more selected paths asks **Delete from worktree?** and removes those paths. One file still names it. Enter confirms Delete; Escape cancels.
- Files tab **Delete** confirm copy is “Delete {name} from the worktree?” (no “This cannot be undone.”).
- Files tab tree supports multi-select (plain click, Ctrl+click, Shift+click). Two or more selected files replace the editor with **N files selected** / Select one file to open (same empty-preview idea as GitHub).
- GitHub tab **Undo last commit** confirm dialog file rows have no expander-column left indent; icons line up with the Files / Stash headings.
- GitHub tab **Undo last commit** confirm dialog puts Files and Stash to the right of the commit-message snapshot (side by side when both apply). Dialog width is 590 / 700 (about two-thirds of the prior 880 / 1040); the cut is in the file lists (200px min), not the message snapshot. Still inside the window.
- GitHub tab **Undo last commit** stashes uncommitted edits that overlap the undone commit’s files, then puts that commit’s subject and comment back in the composer. Files from the undone commit stay staged. Other dirty files stay. Merge conflicts still block undo.
- Stashed vs Latest no longer shows **Cancel** next to **Keep**. Leave the compare with Unstash, Keep, another listed file, toggling Stashed files, or Escape.
- GitHub **Stash all** and row **Stash this file** stash on the button. There is no confirmation dialog. Unstash and Delete stay confirmed.
- Stashed files is a stack page that does not include the commit composer. After the last Keep or Unstash all, an empty stash list returns to GitHub Unstaged/Staged. Browse refresh re-highlights the selected stash file instead of skipping the whole list.
- Stashed files lists confirmed **Unstash all** under the file list (same placement as **Stash all**). **Unstash all** inspects every stash the same way as one-file Unstash (duplicate dialog, Review each, or keep newest/current/stashed). Click a listed file to preview it (same row click as GitHub). During **Review each**, click a remaining file to view it; Keep removes that row.
- Stashed file clicks preview immediately (A/B with Keep when that path diverged) and no longer start a sticky review session. **Unstash all** always uses the batch keep dialog. Row **Unstash** on a diverging file always shows Stashed vs Latest date and size.
- GitHub tab Unstaged / Staged file rows use Adwaita `@sidebar_bg_color` (GTK `list` otherwise paints `@view_bg_color`) and the same left/right inset as Files (4px + expander column, 8px end). Section titles are headers with a rule between Unstaged and Staged. History file rows stay compact.
- Opening a repository lands on **Files**. Live refresh no longer jumps to History when the tree is clean, or to GitHub when it becomes dirty. The last tab (and last Files selection) stay until you change them.
- Switching repository or Tools session isolates Files | GitHub | History place per worktree. The previous repo's file and tab are restored when you return; they no longer appear in the newly opened repo.
- Returning to a worktree restores the Files editor (and markdown Viewer) vertical scroll for the last file, instead of jumping to the top.
- **Ctrl+=** with three or more Tools sessions keeps the list open while Ctrl is held. Each **=** moves the highlight; releasing Ctrl switches to that session. Extra `=` taps are read on the list so GTK does not swallow them.
- The Switch session list is last-access order (current session first), like Alt+Tab. The first `=` highlights the previous session.
- Switching session no longer walks Git history or rebuilds the Ctrl+O library before the new worktree is shown. History expanders load when the History tab is opened.
- Tools pane maximize uses Adwaita `focus-legacy-systray-symbolic` (vendored under `data/icons/hicolor/scalable/actions/`) instead of window-chrome glyphs. At rest the glyph is mirrored (`-gtk-icon-transform: scaleX(-1)`); maximized keeps the original orientation. The control still covers the content region.
- Tools busy probe is UI-only and scoped: descendant pids of the app PTY shell, size-capped `/proc` reads, argv-exact Grok inhibit match (`systemd-inhibit` + `--who=grok` + `--why=agent turn in progress`). No `kill`, no `/proc` execution.
- Ctrl+O worktree rings turn accent blue when a Tools terminal is active. The hole stays empty (no center dot).
- The application icon is a single ring (circle with a hole). The symbolic uses `currentColor` so in-app surfaces can recolor it; Ctrl+O worktree rows use that symbolic. About and the desktop still use the full-color Adwaita-blue ring.
- Ctrl+O worktree app icons use the same 16px ActionRow prefix size as `folder-symbolic` (the color icon sits in a box and did not inherit the row size).
- Ctrl+O repository rows use the Git Manager application icon on the left (not `folder-git-symbolic`, which is missing from Adwaita and showed as a landscape paper glyph). Folder and GitHub rows are unchanged.
- Ctrl+O repository rows show a colored Adwaita status icon instead of a caption: `selection-mode-symbolic` (green) when clean or a clean detached HEAD, `help-about-symbolic` (yellow) when uncommitted or conflicted, `mail-mark-junk-symbolic` (red) when there are no commits. Tooltips keep the previous captions. Visible rows only; no fetch.
- Files tree context menu closes on a left-click outside the popover, including markdown Preview (capture, so Preview's click gesture cannot swallow dismiss). It also closes when the window is deactivated (click outside the app). Right-click another row still moves the menu.
- Markdown Split puts `pane-rule-start` on Viewer while Editor is beside it (same 1px `@borders` rule as the Files sidebar). Viewer-only and Editor-only drop the class so a full-width pane has no edge line.
- Left Files sidebar and right Tools pane share reusable 1px `@borders` separators (`pane-rule-start` / `pane-rule-end` in `data/theme-selector.css`). OverlaySplitView's built-in separator is suppressed (`pane-split`) so the pane-rule is the only line.
- Files tree rows use 3px top/bottom pad (Adwaita list min-height cleared). GitHub and History file rows stay at 6px.
- Files tree icon and name size match GNOME Files list-view small (16px icons, default body text). GitHub and History file rows stay at 14px / `smaller`.
- Files tree directories use Adwaita `folder-visiting-symbolic` when collapsed and `folder-open-symbolic` when expanded (copies under `data/icons/hicolor/scalable/`). Other in-app symbolics used from Adwaita are vendored there as hicolor fallbacks.
- Repository markdown Split keeps Editor and Viewer on the same heading span (20% viewport y) when **Preferences → Synchronize scrolling** is on (GSettings `scroll-sync`, default on). Viewer-only, Editor-only, and the Tools overlay do not pair the panes. Near the top or bottom, the other pane eases magnetically to 0 / max. For 200ms after a keystroke, Viewer follows the caret; typing on the last line snaps Viewer to the end. A heading **Index** (header button left of Save, Ctrl+I, default off) sits on the markdown work page and uses the same overlay spring to show or hide. It is a layout panel when the markdown Preview is at least 640px wide (Split: Viewer half); when Tools is open or Preview is narrower, it is a temporary overlay (Preview keeps its width; 200ms after the pointer enters Preview/Editor or leaves Index, or a click on the document, it hides). Overlay chrome is opaque and has no drop shadow. Index kind follows Preview width on a tick (same pattern as Tools width), with a sharp 640px cutoff. document scroll selects the current heading, and a click places that heading at 20% in both visible panes. Opening the Tools pane slides Index as one sidebar widget (background and text share the overlay allocation) while Preview’s origin and width track the Index gutter on the same spring (document wrap and Clamp side padding interpolate; they do not snap at rest). Split Editor still tucks under Viewer on the Tools spring. Docked Tools snaps Index closed.

- Package version is **0.3.0** (Cargo workspace, meson, Debian changelog/control, AppStream).
- Kit hub overlay records in-tree **2.14.0** vs published GitHub **2.13.0**. P1 `e5ac981` tracks the last_certification pair (portable `security.md` gitignores it).
- Directory index [data/README.md](data/README.md) (file → function). GitHub **Unstash / Review each** is in [CLI-GUIDE.md](CLI-GUIDE.md#unstash--review-each).

### [0.2.0] - 2026-09-11

#### Changed

- Package version is **0.2.0** (Cargo workspace, meson, Debian changelog/control, AppStream). The published `### [0.1.0] - 2026-08-25` heading is unchanged.
- Catch-up for work shipped while 0.1.0 stayed frozen: **Files \| GitHub \| History**, [CLI-GUIDE.md](CLI-GUIDE.md), programming source under `src/`, window shell `src/app/window/`, kit baseline 2.14.0.
- Retired `docs/gnome-app-wrapper/tree/` (no second Cargo/meson app under `docs/`). Leftover `.bak` / `.round` icons are not shipped.

### [0.1.0] - 2026-08-25

#### Changed

- [CLI-GUIDE.md](CLI-GUIDE.md) owns GUI/CLI verbs. Landing README, SECURITY, `git-mgr(1)`, and PLAN-CONCEPT cite it instead of reprinting.
- Window shell is `src/app/window/` (picker, sidebar, composer, files, GitHub chrome, tools wiring). `window/mod.rs` is spawn/present only.
- Programming source lives under `src/` (segments `app`, `git`, `github`, `worktree`, `preview`, `tools`, `library`, `build`, `nautilus`). Developer run is `./src/build/run-dev.sh`.
- Upgraded repo-kit baseline to **2.14.0** (programming source home is `src/`; historical `crates/` is not a complete-fail).
- Left sidebar tabs are **Files \| GitHub \| History**. Files is the worktree tree. GitHub is status, stage, and commit (the former Commits tab). History is the commit list as a tab, not a stacked section.
- Files, GitHub, and History tabs share the tab row equally (same width).
- The GitHub sidebar section (home pane, switcher buttons, Ctrl+Up/Down) is removed. Clone and repository list stay on the Ctrl+O GitHub expander.
- Markdown Viewer / Split / Editor hover chip right-aligns to its slot so Editor stays on-screen (it expands left over the path).
- File pane header chrome uses the same 2px/4px vertical pad as the Files | GitHub | History tab bar.
- Repository file header path is `./<rel>` (`./README.md`, `./crates/app/src/window.rs`). `./` is the open worktree root, not the folder name.

#### Fixed

- File pane dirty Save hover reveals Discard over the path (chip PRELIGHT). The path slot does not grow. Hovering the chip track (not only the icons) shows Discard.
- File pane typing now calls `sync_dirty`, so `file-actions-dirty` is set when Save becomes live. Hover uses Save/Discard `PRELIGHT` to fan Discard; compact CSS can no longer stay on after an edit.
- File pane Discard fan-out no longer uses GTK-invalid CSS (`max-width`, `overflow`, `:has()`). Compact/expand use `min-width` and `opacity`; the chip clips with `set_overflow(Hidden)` and Discard width is `set_width_request`.
- File pane dirty Save hover fans Discard by listening on the Save and Discard **buttons** (the pick targets once Save is sensitive). A chip-only motion controller never saw the pointer after `set_sensitive(true)`.
- File pane dirty Save **button** hover opens Discard (`:hover +` sibling). GTK puts `:hover` on the Save icon, not the chip box, so a box-only hover rule never fanned out once Save was sensitive.
- File pane dirty Save hover slides Discard out again (`contains-pointer` plus `file-actions-expanded`). Compact CSS no longer uses `:not(:hover)`, which blocked the fan-out. Inactive Save hover stays compact.
- File pane Save/Discard hover (Discard slide-out, chip mix, button fill) runs only when Save is enabled (`file-actions-dirty`). Inactive Save hover stays compact.
- File pane Save/Discard hover chip is an opaque track mix (`color-mix` of 8% ink on `@theme_bg_color`) with `z-index: 1`, so the group paints above the path instead of through it.
- File pane Save slot keeps 24px after the icon via the spacer widget margin (`set_margin_end`) so the path does not sit against the button.
- File pane Discard hover grows the Save/Discard slot so the path shifts right instead of sitting under the buttons. Button hover fills are opaque (`@theme_bg_color`).
- File pane Save/Discard sit on the same track as Viewer/Split/Editor (`alpha(@theme_fg_color, 0.08)`). Dirty Save uses accent ink; Discard uses GNOME destructive red and `edit-clear-all-symbolic`.
- File pane Save compact chrome matches the icon (even pad, no extra gap to the path). Discard fans out on hover only when the buffer is dirty.
- Repository markdown Preview fills the Viewer pane with document paper (`@view_bg_color`) so the scroller is not transparent.
- Closing Tools after covering markdown Split restores Split. Viewer/Editor chosen while the pane is open is only covering chrome: Editor slides out with the overlay and reveals Preview at 50/50.
- Opening Tools from markdown Split insets the file header (Viewer / Split / Editor) with the same PreviewSlideLayout spring as Editor-only and Viewer-only. The Split panes stay full-width.
- Switching to Editor while Tools covers markdown Split keeps the tuck and paints Editor in front of Viewer (it no longer collapses to Editor-only until Tools closes).
- Opening the Tools pane from markdown Split selects Viewer in the header without changing the layout (Editor still tucks; Split stays the stored mode). Split is disabled after Viewer is checked so the radio group can move.
- Opening the Tools pane from markdown Split no longer covers the Viewer / Split / Editor header buttons (the file header insets with the overlay; Viewer stays full-width).
- Opening or closing the Tools pane while a markdown file is in Editor no longer turns word wrap off for the inset animation.
- Opening the Tools pane while a markdown file is in Editor (not Split) no longer switches to Viewer.
- Markdown Split keeps word wrap on for the whole Tools tuck (hide, while hidden, and slide-back). Wrap is not frozen after the Editor is behind Viewer.
- Repository markdown Preview no longer auto-selects the first heading when a markdown file is opened (labels stay copyable, but are not focused).
- Repository files and markdown Preview open at the top of the document (insert cursor and scroll were left at the previous position or the end of the buffer).
- Repository markdown Preview no longer panics on a heading or `file.md#section` click (`RefCell already borrowed` while rebuilding Preview from the GTK link handler).
- Repository markdown Preview turns `[text](#heading)` and `[text](./file.md)` into in-flow links: heading clicks scroll the Preview, worktree files open in the Repository pane (jailed off `.git`), and `http(s)` / `mailto:` use the desktop launcher on click.
- Repository markdown Preview fenced code stays painted when switching Preview/Source or light/dark (existing GtkSourceView fences are kept; chips refresh in place).
- Repository markdown Preview fenced code stays visible when switching Preview/Source or light/dark (the fence body no longer collapses to zero height).
- Repository markdown Preview inline code follows light/dark theme switches (chips were stuck on the colors from first paint).
- Repository markdown Preview inline code uses Adwaita orange (`#c64600` light / `#ffa348` dark) on a 7% ink chip (`#ededee` / `#2d2d30`).
- Repository markdown Preview inline code does not add spaces around `no-space`; only spaces written between the backticks are kept (` width-spacing `).
- Repository markdown Preview inline code does not stack chip padding on a leading or trailing space (`added ` stays one gap, not two).
- Reversed the inline-code pad-skip / forced-dark-amber follow-up; spacing and dark ink are back to the Monospace Adwaita amber chip.
- Repository markdown Preview inline code is Monospace with Markdown Editor amber (`#cd9309` light / `#f8e45c` dark, or Adwaita preprocessor when it contrasts), a luma-aware chip, and kept spaces.
- Repository markdown Preview table cells fill their columns so text wraps at the column edge, not in a narrow inner label that left empty space beside the text.
- Repository markdown Preview colors `bash` / `shell` / `zsh` fences with GtkSourceView `sh` (the flag is not a GtkSourceView language id).
- Repository markdown Preview no longer sets a page `color` on the markdown box, so GtkSourceView token colors in fenced code can paint (they were flattened to theme ink).
- Repository markdown Preview colors fenced code with the same GtkSourceView language as Source, using the fence info-string (`rust`, `js`, `py`, …) instead of a dummy filename extension.
- Repository markdown Preview paints the rounded fenced-code group with the same background as the highlighted text so the panel is one surface. The language label is unchanged.
- Repository markdown Preview tables no longer leave a large gap under the last row (the grid is not wrapped in a ScrolledWindow).
- Repository markdown Preview keeps inline backtick code in the same wrapping paragraph (it no longer lays out as extra columns). Tables span the preview and fill each column; fenced code still scrolls horizontally.
- The Tools overlay has no drop shadow when it is open (dimming stays off).
- The Tools overlay no longer steals focus from the Repository file. Click the remaining editor space to type while the pane is open.
- Opening, closing, or maximizing the Tools overlay insets the Repository editor (and GitHub / conflict wizard) on the same spring as the pane. Wrap is frozen during the motion so the file view slides instead of reflowing every frame.
- Repository tree context menu items are enabled (actions live on the files page that owns the popover). A right-click on another file moves the menu instead of requiring a dismiss first.
- Repository tab opens a file in a single pane (no Before/After, no line-change paint); header is `<repo>/<rel>`.
- Repository tree now shows Adwaita accent on the current row; click selects (folder click expands/collapses); drag-copy still after the GTK threshold.
- GitHub **Refresh repositories** no longer looks finished when only public rows appear. If the list has no private repos, it says the GitHub App must be **installed** on the account with **All repositories** and Metadata (read), and offers **Open GitHub Apps**. Sign in alone cannot list private repos on a GitHub App user token.
- GitHub **Repositories** list no longer drops private rows when `GET /user/repos` omits `clone_url`, returns SSH git URLs, or (for GitHub App user tokens) still returns only public repos. Refresh merges GraphQL `viewer.repositories(privacy:PRIVATE)`, synthesizes HTTPS clone URLs from owner/name, and skips one bad REST row instead of discarding the page. Installation list and `visibility=private` stay; extra calls still fail open; no JWT.
- GitHub pane **Refresh repositories** no longer stops at public rows from `GET /user/repos`. It also asks `visibility=private` and merges `GET /user/installations/{id}/repositories` (GitHub App user tokens often omit private repos from `visibility=all`). The App must be **installed** on the account (not only Sign in), with Metadata (read), then Sign out and Sign in. Extra list calls fail open; the app does not mint installation tokens.
- Switching repositories parks and restores Tools tabs at a valid TabView index (append is the current page count, not `-1`).
- Arrow keys, Enter, Page/Home/End, and +/- go to the Tools terminal while it has focus. Esc still hides the overlay. Ctrl+Up/Down, Ctrl+Enter, and stage-all shortcuts pause until focus leaves the terminal.
- `exit` (and other shell exits) close the Tools tab; the last tab hides the pane.
- A full-width Tools overlay no longer blocks shrinking a maximized window; min width stays small and max tracks the split.
- Tools pane tabs use the VTE window title (OSC 0/2) when a command sets one; otherwise Tab N.
- The Tools pane and preview stay an even split when the window is resized.
- Before/After fills the preview when the Tools pane is closed (it no longer sits in tiny frames until the pane opens).
- The Tools overlay does not dim the file preview or block scrolling. Hide the pane with F4, Ctrl+], last-tab close, or Esc in the pane.
- After Enter on a History or Changes switcher, Down selects the first commit or file instead of skipping it.
- Live refresh does not leave History for Changes when a commit is expanded, a History cursor is set, or a commit row is clicked.
- The path button accent pulse starts on first map and traces the button chrome, not the inner label.
- Ctrl+O no longer shows an accent focus ring on the path button or repository list rows.
- Backspace in the commit comment deletes a Select All selection instead of moving to the subject.

#### Added

- Repository markdown Preview paints `~~strikethrough~~` in dim ink (0.44 light / 0.55 dark).
- Repository markdown Preview treats a closed document-start `---` … `---` as YAML front matter (not headings or lists). Delimiters paint as rules; the YAML wraps in Editor scheme colors on document paper (no fence chrome).

#### Changed

- File pane Save sits left of the path. Hover fans out Discard over the header; Save stays the compact icon.
- Markdown Viewer / Split / Editor header is a compact slider (active icon plus peeks). Hover fans out from the center over the header (it does not grow left into the path). Shortcuts stay Ctrl+Alt+1/2/3.
- Opening the Tools pane from markdown Split keeps Viewer still and tucks the Editor behind it (the preview no longer expands then clips).
- Repository markdown files default to Split (Viewer left, Editor right, 50/50). Header mode is a compact Viewer / Split / Editor slider (Ctrl+Alt+1/2/3). Opening the Tools pane from Split tucks Editor under Viewer and disables Split; Editor-only stays in Editor.
- Repository file pane Save is a save icon left of the path; hover reveals Discard, which restores unsaved buffer edits (no disk write).
- Repository markdown Preview fenced-code paper, 10px radius, and 8px pad sit on the SourceView. The horizontal scroller is no longer a second rounded group.
- Repository markdown Preview fenced-code text is 0.9em ui-monospace at 1.25 leading. Token colors stay the Editor GtkSourceView scheme (Adwaita `def:*`); the rounded fence chrome is unchanged.
- Repository markdown Preview prose uses document type (1.6 leading, 0.9em block gaps, a 46rem centered column with 12px pad). Links are accent ink with underline on hover. Lists indent 1.4em with 0.2em between items. Quotes use dim ink and an 18% start bar. Thematic breaks are 1px rules with 1.6em gaps.
- Repository markdown Preview headings use document type sizes (H1 1.6em … H6 0.67em), weight 600, line-height 1.3, 1.35em/0.45em gaps, and H1–H3 underlines (H3 quieter). A heading that is the first Preview block has no top margin.
- Repository markdown Preview headings sit closer to their underlines (H1/H2 `0.131em`, H3 `0.105em`) with 4px extra above all headings and 4px extra below the H1–H3 rule.
- Repository markdown Preview dims the fenced-code Copy icon to the language-label ink; hover still uses the brighter ink and the same background flash.
- Repository markdown Preview draws a 1px border around the fenced-code header group in the same color as that group’s background.
- Repository markdown Preview uses 1.5 line-height on prose (not fenced code).
- Repository markdown Preview paints GFM pipe tables as a rounded grid (header shade, column alignment) and shows fenced code as an unwrapped rounded panel with a language label. Long fence lines scroll horizontally.
- Repository markdown Preview uses document heading sizes with underlines on `#`, `##`, and `###`, and paints inline backtick code as a padded monospace chip (not bare teletype).
- Opening the Tools overlay slides the editor, GitHub pane, and conflict wizard (inset) with the same spring as the empty preview. Before|After still translates so After stays readable.
- **Ctrl+N** creates a new file in the Repository tree and **Ctrl+Shift+N** a new folder. New Window stays in the primary menu without an accelerator. **Delete** still deletes a selected tree path (not while typing in the editor or composer).
- Repository tree context menu opens to the right of the row and is parented outside the files scroll, so moving toward a menu that would leave the window does not scroll the list.
- On **Commits**, the History switcher sits at the bottom of the pane (same slot as **Repository**). The commit composer sits above History. **New file**, **New folder**, and **Delete** sit on their own row under the Repository \| Commits tabs.
- The middle sidebar switcher is labeled **Repository** (not Changes). Dirty trees still open on that mode; a clean tree still opens on History. Inside it, **Commits** is the previous Changes lists.
- Sidebar order is GitHub above Repository above History. Ctrl+Up / Ctrl+Down move one step along that stack (not an absolute jump to Repository). While GitHub is showing, the right pane is GitHub content, not Before/After.
- **Stage all** is Ctrl++ (and the keypad plus). Ctrl+= switches Tools sessions.
- Tools terminal colors follow the GNOME (Ptyxis) light and dark palettes, `COLORFGBG`, and the system accent for selection. They update when the app style or accent changes.
- The Tools pane chrome is a maximize control and New tab on the left, then tabs. Maximize and restore use the window-maximize and window-restore icons; the maximize glyph is larger inside the same 34px control. New tab uses the GNOME Terminal `tab-new` icon. Maximize width is kept when hiding and showing the pane (Close Repository forgets it). There is no pin or collapse; the overlay stays until F4, Ctrl+], last-tab close, Esc in the pane, or `exit` in the last tab.
- The Tools pane covers half the file preview. Opening or closing the overlay slides Before and After together so After moves left with the pane. With no file selected, the empty preview recenters in the remaining space with the same motion.
- The HeaderBar path button is 240px, centered in the header. The Ctrl+O list stays 400px and is centered under the button. The path title has no disclosure arrow.
- The Commit button sits in the comment corner of the composer card.
- The commit composer is one card: subject on the first line (characters past 50 turn red), a thin separator, a growing comment (wrapped to 72 columns when committing), and a smaller Commit button.
- Live refresh switches to History when there is nothing to commit, and to Changes when new uncommitted files appear if History is idle (no file, no expanded commit, no History cursor).
- The local-branch dropdown sits on the window HeaderBar to the right of the sidebar (F9) button. It is hidden until a repository is open.
- History and Changes share one sidebar width (240–300px). Switcher buttons replace the title DropDown: History at the bottom of Changes (above the commit composer) slides down to History; Changes at the top of History slides up. Open-repo auto-mode and the Conflicts wizard do not animate.
- Upgraded repo-kit baseline to 2.13.0
- Changes shows the same local-branch dropdown as History. Uncommitted work selects the current checkout (walks that ref; does not checkout).
- Changes Unstaged | Stage all and Staged | Unstage all heading rows use a tinted error-red / success-green background. Unstaged heading is error red; Staged heading is success green. Stage all and + are success green; Unstage all and − are error red.
- Changes Before/After keeps its scroll on idle refresh unless the selected file’s sides changed (History only paints on file click).
- Changes sidebar width is 240–300px (25% narrower than the first Changes preset).
- Changes file rows use the same compact height as History; + adds to stage and − removes from stage. **Stage all** / **Unstage all** sit on the Unstaged / Staged heading lines at the same size as those headings.

#### Added

- Repository markdown Preview fenced-code headers have a Copy icon at the top right. Clicking it copies the fence text and flashes **Copied**.
- Repository **markdown Preview** for `.md` files (Preview / Source in the file header). Preview is GTK widgets rebuilt from the editor buffer, not WebKit. Fenced code uses the same GtkSourceView languages as Source; local images stay inside the worktree (no `http(s)`, `..`, or `.git`). Source is the existing editor (Save, Find/Replace). Ctrl+F is still Find.
- Repository tree **file filter** (left of New file / New folder / Delete). Ordered path words and `*` / `?` globs (`*.md`); matching files keep their folders; empty folders drop. Folders stay collapsed unless already expanded or the user chooses **Expand All**. Typing in the field does not delete files. Ctrl+F is still Find in the editor. Incomplete globs are prefix-friendly (`*.m` still lists `.md` files).
- Repository tree **Rename** (F2 and the context menu). Same-folder basename; dest stays inside the worktree; `.git` and existing names are refused.
- Repository tree **right-click** menu (New file, New folder, Copy, Paste, Delete, Expand All, Collapse All) using the same jailed helpers as the toolbar and keys. Paste is enabled when the tree clipboard is set. Empty-area click does not Copy or Delete.
- Repository editor Find/Replace (Ctrl+F / Ctrl+H); replace stays in the buffer until Save.
- Repository files are editable; Ctrl+S / Save writes jailed worktree bytes (never `.git`); undo/redo; discard or save when leaving a dirty buffer.
- Repository pane tabs **Repository \| Commits**. The Repository tab is a worktree file tree (create/delete, copy/paste, drag-drop, arrow-key expand/collapse). A clean tree selects that tab instead of leaving empty commit lists. Dest paths stay inside the worktree; `.git` is refused.
- Ctrl+O GitHub group is a **collapsed expander**. Expanding it lists the same GitHub repositories as the GitHub pane (including private and already cloned). Opening Ctrl+O no longer reads every local remote, so the picker stays responsive.
- `GET /user/repos` uses `visibility=all` (and owner/collaborator/org affiliation). Refresh also asks `visibility=private`, merges installation repositories, and GraphQL private viewer repositories so GitHub App user tokens still list private repos.
- Ctrl+O: signed-in GitHub repos that are already cloned show a GitHub indicator; uncloned repos sit in a **GitHub** group below Repositories and above Folders. Select an uncloned row to confirm clone into the projects folder (same `auth-git2` grant jail as the GitHub pane). Opening Ctrl+O does not contact GitHub; Refresh in the GitHub pane (or expanding the GitHub group when the list is empty) fills the cache.
- **Push** fetches the default remote first, then compares HEAD to origin. If origin has commits you lack, it pauses with **Pull** or Cancel (not a force push). Pull merges upstream into HEAD; conflicts stay in Changes. Pull does not auto-push.
- Explicit Fetch/Push may use the signed-in GitHub OAuth token for **HTTPS** github.com remotes (`x-access-token`, not written to git config). SSH remotes still use the SSH agent. Clone still uses Git credentials, not this token. Needs Contents (read/write), then Sign out and Sign in.
- Signed-in GitHub pane: **Refresh issues** lists open issues for this github.com repository (pull requests are omitted). Select a row to read title and body; **Open in browser** loads the allowlisted `/issues/{n}` page. Not on entering the mode. Needs Issues (read), then Sign out and Sign in.
- Signed-in GitHub pane: **Refresh pull requests** lists open PRs for this github.com repository. Select a row to read title and body; **Open in browser** loads the allowlisted `/pull/{n}` page. Not on entering the mode. Needs Pull requests (read), then Sign out and Sign in.
- Signed-in GitHub pane: **Create repository** confirms `POST /user/repos` (empty repo, no README). Optionally sets `origin` on the open tree (never overwrites) or inits an empty folder under the projects grant. Origin is github.com HTTPS with no token. Needs Repository Administration (write), then Sign out and Sign in.
- Signed-in GitHub pane: **Refresh repositories** lists GitHub repos (`GET /user/repos` plus installation repositories); **Clone** confirms into the projects folder (`{folder}/{name}`). Clone uses Git credentials (`auth-git2`), not the GitHub sign-in token. Entering GitHub mode still does not contact GitHub. Needs the App installed on the account and Repository Metadata (read), then Sign out and Sign in.
- On the GitHub pane, **Open on GitHub**, **Compare**, and **Open pull request** open the current repository in the browser (local remotes and the current branch; no GitHub API). Compare and Open pull request hide on a detached or unborn HEAD, or when there is no github.com remote.
- GitHub sidebar mode sits above Changes. Signed out: Sign in CTA in the pane (same device flow as the primary menu). Signed in: public login plus a locally parsed github.com remote, or an honest “no github.com remote”. Entering the mode does not contact GitHub.
- **Sign in with GitHub** (device flow) in the primary menu, above Open Repository; **Sign out** wipes the desktop keyring item and the public login string. The public GitHub App client ID is set in the app (first Sign in, or Preferences → Library). Fetch and Push are unchanged (`auth-git2`).
- **Initiate Git** on a Ctrl+O Folder row opens a dialog for Name and Email (Git `user.name` / `user.email`). Completing it inits that folder locally (no hooks, no initial commit), remembers the identity for next time, and opens the new repository.
- Ctrl+O lists **Repositories** (first-level worktrees) separately from **Folders** (first-level directories without `.git`) below the repository list and above **Change Repo Folder**. Nested git stays under the parent folder.
- A Tools tab-bar session switcher (Ctrl+=) cycles worktrees that have an active terminal session. With more than two sessions it opens a dropdown that Up/Down and Enter can pick from. Idle unused shells do not count. Ctrl+O repository rows show a dot to the left of the folder icon when that tree has an active session.
- Ctrl+Shift+T opens a new Tools tab for the current repository (opens the pane if it is hidden).
- Tools tabs keep a hidden id tied to the worktree. Switching repositories parks the previous tabs and restores the last tab for the new tree, or creates one if that tree has none and the previous tree had a terminal session.
- Ctrl+[ shows or hides the left sidebar; Ctrl+] shows or hides the Tools pane (F9 and F4 still work).
- Tools pane tabs run a VTE terminal (`$SHELL` in the open worktree). Distro `libvte-2.91-gtk4`; Close Repository ends remaining PTYs.
- The Tools pane hosts multiple tabs. New tab is on the tab bar; closing the last tab hides the pane.
- A right Tools pane (F4 or Ctrl+]) overlays the preview without dimming or blocking it. Hidden until a repository is open.
- Page Up/Down move the Changes or History selection by one view. Home and End jump to the first and last list row (not while typing in the composer).
- In Changes, Down past the last file focuses the History button; Enter opens History. In History, Up past the first commit focuses the Changes button; Enter opens Changes.
- When no repository is open and the window is active, the path button border pulses in the system accent color (1.8s half-cycle). The ring is hidden while the window is inactive.
- History Up/Down move between commits and, when a commit is expanded, its files. Right or Enter expands (Enter on an expanded commit opens the first file; Enter on a file re-selects it). Left or Escape deselects a file, then collapses the commit.
- After Escape, Up/Down continue from the last file or commit instead of jumping to the ends of the list.
- Escape deselects the selected file in Changes and History (not in the composer or repository list).
- In Changes, Up/Down select files, + / − stage or unstage the selection, and Ctrl++ / Ctrl+− stage or unstage all.
- Ctrl+Enter opens the commit confirm dialog; Enter on that dialog confirms. The button is labeled Commit.
- While History is showing, a dot to the left of the Changes button means there is uncommitted work.
- Ctrl+Up shows Changes; Ctrl+Down shows History (same slide as the switcher buttons). Disabled until a repository is open.
- Opening a repository with local changes or merge conflicts lands on Changes; a clean tree lands on History. Refresh does not switch the sidebar.
- Merge conflicts are a helper under Changes: remaining files plus Ours / Theirs / Result, then commit in the same view. Not a third mode.
- Clicking an unstaged or staged path in Changes shows the same Before / After preview as History (worktree vs index, or HEAD vs index). File rows use the History icon and basename. The commit composer (subject, comment, Commit…) sits in the Changes sidebar. Selection persists across refresh and clears when clicking empty sidebar space.
- Sidebar title is a Changes / History dropdown on one split. The HeaderBar three-icon cluster is removed. History width stays 228–289px; Changes is 240–300px. F9 shows or hides that sidebar. Conflicts stay a later wizard under Changes.
- HeaderBar path button (`~/…`) opens a panel under the header with worktrees under the projects folder, last-opened first then last modified. The empty History page is no longer the picker. Launch does not restore the last session.
- Home library rows show a local needs-work hint (clean, uncommitted, conflicts, detached, unborn). Visible rows only; no fetch.
- Home lists Git worktrees under the chosen projects folder (basename + path). Click opens History through the path jail. Recents and Open stay. This is not a sandbox.
- Preferences Library: one **projects folder** grant (GSettings path only). Empty means unset. This is not a sandbox; Open and Files can still open another path.
- Open, HANDLES_OPEN, and CLI arguments resolve a worktree, a `.git` directory, or a `gitdir:` file to the worktree (gitdir is data; never executed).
- Optional `git-manager-nautilus` GNOME Files action on a worktree; the core `.deb` Suggests it and does not Depends `nautilus`. No `MimeType=inode/directory`.
- HeaderBar Fetch and Push (explicit; `auth-git2`; no force push; no fetch on open). Live local refresh watches `.git` metadata and refreshes Changes while that mode is visible. No silent network.
- Conflicts mode: list merge-conflicted paths; Ours / Theirs (read-only) and Result (editable) in GtkSourceView; confirmed write and stage. When `MERGE_HEAD` is set, Changes Commit is a two-parent merge commit. No mergetool, silent checkout, or auto-commit.
- Changes mode: unstaged and staged file lists, whole-file stage/unstage, and a confirmed commit on the current local branch (Git `user.name` / `user.email`). Worktree bytes are data; no hooks, amend, or fetch/push. Conflicts mode stays empty.
- Empty home StatusPage lists up to five recent repository paths (basename + `~/…` path). Same GSettings store as the primary menu (cap 10). Opening the app does not restore the last session; the user picks Open or a recent row.
- Window HeaderBar linked icon cluster: Changes · History · Conflicts. History is the default and still shows the OverlaySplitView (accordion + before/after). Changes and Conflicts are StatusPage empty states (“not in this version”). Open, repo path, recents, and the F9 sidebar toggle stay.
- Adopted repo-kit 2.8.2 from https://github.com/shainemeister/repo-kit (standards under `kit/`)
- Thin L0 habitat (`AGENTS.md`) for coding-agent discovery
- Root landing README and GPL-3.0-or-later LICENSE
- Git recording: default branch `main`, local author identity, kit commit trailers; no remote yet
- [SECURITY.md](SECURITY.md): privacy-first trust boundary (no app credential store; v1 local-only and read-only)
- Certification: pre/post compile pair is **tracked**; gitignore only `certification/logs/` ([certification/README.md](certification/README.md))
- [docs/WORKBOARD.md](docs/WORKBOARD.md) + [foundations-v1 OOO](docs/plan/archive/foundations-v1/OOO.md) (P0–P5 shipped; archaeology)
- Vendor `.deb` recipe `packaging/debian/build-deb.sh`; man page `git-mgr(1)`; honest desktop/AppStream copy (no `inode/directory`).
- `build-aux/certify.py` + `run-dev.sh` write tracked pre/post certification pairs (Domain B/A then ELF RELRO/BIND_NOW/PIE). `--no-build` skips certify.
- Window HeaderBar shows the open repository path (ellipsized; window title stays Git Manager).
- Recents in GSettings are repository **paths** only (cap 10); the primary menu replays Open. No contents, diffs, or credentials.
- P0 empty Adw shell at repo root (copy-out of `docs/gnome-app-wrapper/tree/`); identity `io.github.gitmanager.GitManager` / CLI `git-mgr` / GSettings `/io/github/gitmanager/GitManager/`
- P1 local read-only commit list; `git2` without `https`/`ssh`; walk fixture in `crates/app/src/git.rs` tests
- Read-only commit full message and first-parent unified diff via git2 (`CommitPreview`); root commits diff against the empty tree; in-tree fixture pins the `note.txt` two→three patch. No checkout, hooks, or network. Not a UI claim.
- P2 starts wiring GtkSourceView 5 (`sourceview5` 0.11 `v5_16`; Meson/`run-dev.sh` probe `gtksourceview-5`)
- After a repository is open, the window splits: commit list sidebar and a preview pane. With no selection, the pane is “Select a commit”. Selecting a commit shows the full message and unified diff in GtkSourceView (untrusted data; no WebKit).
- Commit list uses one-line `AdwExpanderRow`s (system expand animation). Expanding a commit lists changed files, then the message in monospace on an isolated background. Selecting a file shows before/after GtkSourceViews (not a whole-commit unified split).
- Expander title is date/time then short id; subtitle is the commit subject. Username and short id sit under the message with copy-on-click (Copied flash) and a Restore action (confirmed destructive hard reset).
- Expanded commit is outlined; file rows have no extra indent, click-to-select with accent hold; Restore is destructive, caption-sized, and disabled on HEAD.
- Expanded-commit border uses accent and wraps header through Restore; file accent clears on click-away; hash/Restore match username size.
- Expanded-commit border rounds under Restore; file list shows basename; meta order is short id, username, Restore.
- Expander accent border is reserved when collapsed so opening does not shift layout; file rows have more padding; username is centered between hash and Restore.
- Git History sidebar title and header toggle (F9); tighter same-width commit rows; hide/show does not clear selection.
- Git History title is start-aligned; sidebar toggle follows Open; panel is 15% narrower; commit rows fill the sidebar.
- Content HeaderBar is untitled until a repository is open (window title stays Git Manager); history list is square except the open commit; overlay scrollbar does not cover the accent stroke.
- History canvas uses the sidebar panel color; commit rows keep the view surface; lists pad at the end for the overlay scrollbar.
- Commit rows use the lifted card surface; open-commit radius is inset so the accent corners are not clipped.
- History commit rows have a 1px gap and no boxed-list separator rules.
- Git History header has a local-branch dropdown (walks that ref; does not checkout).
- Branch dropdown defaults to `main`/`master` (listed first); other branches follow creation then name; View all is last. View all indents and color-bars commits not on the trunk.
- View-all lane bar is flush with the commit card; a subtitle-sized rounded branch chip sits on the subject line.
- Branch chip sits on the subject line so date and short id are not clipped.
- View all does not leave a lane-width gap on main/master commits.
- Open-commit accent border is square.
- Restore moves only the selected local branch; hard reset of the worktree happens only when that branch is HEAD.
- Preferences Display / Line Wrap (GNOME Text Editor keys): line numbers on by default, wrap with gutter spacing, aligned before/after with red/green change rows.
- Diff colors apply only to added/removed text; inline edits highlight changed tokens, not whole unchanged lines.
- Before/after line heights stay in sync, including wrapped lines and one-sided inserts.
- File selection is not cleared by clicks on the window HeaderBar.
- After-bar **Open** launches the selected path in the default application (worktree file).
- Preferences Display **Line change only** hides unchanged before/after rows (default off).
- Rust language surface inventory: Domain B `cargo fmt --check` + kit clippy; Domain A `cargo audit`
- Repo-root `rustfmt.toml` and `clippy.toml` copied from `kit/configs/` (edition 2021)

#### Changed

- Ctrl+O toggles the HeaderBar repository list; Escape also closes it. Up/Down/Home/End move a visible highlight; Enter opens the highlighted repository. Letter keys jump to matching names (prefix, 1s timeout). Opening no longer scrolls the list away from the first rows. Primary-menu **Open Repository…** remains the folder chooser (no Ctrl+O).
- HeaderBar no longer has Open, Fetch, or Push buttons. Open stays in the primary menu. Fetch and Push are primary-menu actions, enabled after a repository is open.
- The path-button repository list is a window-level overlay flush under the path button: the button stays visible and the list does not push window content. The open button and list share a fill and meet at the button’s bottom edge. The list height animates from the button (clip, not a revealer that pushes the canvas). Height hugs a short list; a long list is min(90% of the window, space under the path button) and follows window resize. The path button and dropdown are 400px wide. Ctrl+O toggles the list. Escape closes it and returns focus to the path button; opening highlights the first repository row.
- Fetch, Push, the F9 Git History toggle, and the Changes · History · Conflicts cluster stay hidden until a repository is open. The path button remains.
- **Close Repository** in the primary menu returns to the empty History page. The window stays; the path button shows the projects folder or **Select a repository**. Recents are unchanged.
- The header path panel heading is **Repository List**. The grant path caption is gone. The folder button is **Change Repo Folder**. GSettings recents still rank last-opened and fill the primary-menu Recent section.
- Fetch and Push are explicit primary-menu actions. History, Changes, and Conflicts refresh from local `.git` and the worktree without opening sockets.
- Planning docs: **modes-v2** is the live program (M0–M3 and F1). F1 is worktree discovery (Nautilus action, gitdir→worktree, in-app picker), not Restore Session and not `inode/directory`.
- Planning docs record remaining P3 as HeaderBar path + XDG recents; branch/View all and the line-change-only hunk OOO are shipped, not open work.
- Git History commit rows use a quiet sidebar mix instead of the lifted card surface so they no longer look selected.
- CLI binary is `git-mgr`; project/full name remains `git-manager`
- Moved architecture concept to `docs/concept/` and Debian policy maps to `docs/resources/`
- Recorded `docs/gnome-app-wrapper/` as the GNOME application starter (copy-out, not live product)

#### Fixed

- The path-button repository list is positioned with `GtkOverlay::get-child-position` from a cached rectangle. Measuring or `compute_bounds` inside that signal blanked the window; the default overlay placer at `(0, 0)` also covered the chrome. Set `GIT_MGR_PICKER_DEBUG=1` for stderr placement traces.
- Repository list rows ellipsize title, path, and the needs-work hint instead of wrapping to one character per line at the 200px width cap.
- Dropped unknown `too-many-statements-threshold` from repo-root and `kit/configs/clippy.toml` so Domain B clippy can run
- Clippy `needless_borrows_for_generic_args` on the P0 StatusPage icon name
- `run-dev.sh` reports which pkg-config module is missing (`libgit2.pc` vs GTK) and skips the `-dev` probe on `--no-build`
- `build-aux/cargo.sh` installs `git-mgr` via temp+`mv` so a rebuild does not fail with ETXTBSY while the app is running
- GtkSourceView commit preview uses Adwaita / Adwaita-dark to match follow / light / dark (not a fixed light scheme)
- Expander file rows use MIME icons, one-line names, and a continuous indented list; commit message uses caption/dim-label on `@view_bg_color`
- Restored nested expander list background; file icon/text match the commit title line; message uses caption-size dim text like the expander subtitle
- Preview height sync no longer oscillates with wrap or scrollbar width.
- Before/after replacement hunks sit on the same rows instead of stacking deletes then adds.
- Preview line numbers stay top-aligned when wrap or height-sync pads a row.
- File selection stays until a click inside Git History (not the preview or other chrome).
- Before/after split is a fixed 50/50 layout, not a draggable paned.
- Toggling Line change only no longer panics while a file is open.
- Before/after columns share the width equally (true 50/50).
- Line change only keeps original line numbers by hiding context instead of dropping rows.
- Before and After heading rows share the same height when Open is present.
- Line change only separates non-adjacent hunks with a blank line, a double rule, and a blank line on both panes.
- Change-only hunk rules paint in the text vspace (they scroll with the file; no leftover overlay copies).
- Preview Display Line Numbers drives one custom gutter; off hides digits; visible rows keep original aligned numbers.
- Preview line numbers show again: the custom gutter now measures digit width instead of allocating a zero-width column.
- Meson / `run-dev.sh` look for pkg-config `libsoup-3.0` (from `libsoup-3.0-dev`). The runtime apt package is `libsoup-3.0-0` and does not ship `libsoup-3.0.pc`. Same split for `libsecret-1` vs `libsecret-1-0`.
- GitHub Sign in no longer panics (`RefCell already borrowed`) when the device-flow dialog closes after a successful or failed poll.

#### Security

- GitHub OAuth access and refresh tokens live in libsecret after an explicit **Sign in with GitHub** (schema `io.github.gitmanager.GitManager`, attributes `service=github`, `host=github.com`, `kind=oauth`). Fetch and Push still use `auth-git2` and do not use this token.
