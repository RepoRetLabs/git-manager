# Changelog

All notable changes to Git Manager are recorded here.

Kit release history is **not** copied here. The adopted kit version lives in [kit/RULES.md](kit/RULES.md) (Kit baseline).

## Git Manager

### [Unreleased]

#### Added

- Selecting two files on the Files tab opens them side by side with independent scrolling and the Tools spring motion; three or more selections show **N files selected**.
- On a wide window that fits three document columns, the Tools pane opens as a third column beside Markdown Split and Before/After views, and Preferences → Display adds **Open Tools on a wide window**.
- Repositories cloned by URL appear under **Clone from GitHub** in Repository Center, show their read-only About text, stars, and GitHub source link from `clone.json`, and default to **Pull** even when signed out.
- **Detach from GitHub Source** on a cloned repository's **⋯** menu converts it into a local repository, unlocks pushing to your own remote (while still blocking pushes to the original GitHub source), and shows an **Original source** info popover; **Restore Link** relinks it back under **Clone from GitHub**.
- Choosing **Open in editor** when a pull overlaps staged `.git-mgr/data` files opens those files in the full conflict resolver with **Local**, **Pull**, **Use Both**, and hunk selection.
- The Repository Center header shows an icon-only **Refresh** button, a **Clone** button (`Ctrl+D`) that displays `Clone (current/total)` while a batch runs, and **Fix sign-in** when the GitHub session needs renewal.
- Catalog clone and Clone & Archive wait in one queue and run one at a time. A second clone no longer stops with "already in progress".
- The Clone panel opens from Repository Center, the sidebar, and Ctrl+D, and clones public GitHub repositories into the projects folder.
- Pull asks whether to keep your staged app data, take GitHub's, or open it in the editor when both changed.
- A remote image in Markdown shows a placeholder and is not loaded.
- A file that is not text or a known preview shows a short page.
- Sync tracking uses the accent colour while files would stop or start tracking. The hint says how many. Apply or a matching plan clears it.
- A PDF header gear sets the automatic size: fit the width, fit the page, or cap at 100%, 125%, 150%, or 200%. Reset returns to 100%. Versions stays visible but does nothing on a PDF.
- Previewing a .gitignore offers Sync tracking: review which files to stop or start tracking. Apply skips the app folder. Undo does nothing if the index changed after that.
- Opening a .gitignore shows Sync tracking. It compares tracked files with the ignore rules, and a second click stops it. The file is not edited.
- A repository can list tracked files an ignore rule covers and untracked files it leaves out, before the index changes.
- PDF links show the full address and a scrollbar when it overflows, and stay closed until Open. Text before @ and hidden characters stay copy-only, and Tab leaves after the last link.
- In the image and PDF viewer, the zoom percent is now a menu with Fit Width, Fit Page and preset sizes.
- The image and PDF viewer shows the zoom level as a percent. Double-click an image to switch between 100% and Fit, or a PDF to Fit Width; Ctrl+0 shows actual size and Ctrl+9 fits.
- Type to search repositories in Repository Center, including archived ones.
- A repository on this computer that is not already open has an Open button and a menu with View README and Archive & Close. The repository menu adds Show in Files.
- Archived rows show each repository's icon.
- An archived repository with no folder on this computer has a Restore button.
- The Files tab dims exactly what git ignores, including your global ignore file and one from another git config. Folders with tracked files stay normal.
- Each repository's menu now ends with **Delete Repository…**. It moves the folder to the trash and never changes GitHub. You can archive and close it first.
- **Repository Center** rows show each repository's status, such as uncommitted changes or conflicts, and commits waiting to pull or push, as the repository list does.
- When a repository needs both a pull and a push, its button reads **Pull & Push**. One click pulls, then pushes. The tooltip says how many commits go each way.
- Each repository's archive icon has **auto-update**. It follows **Preferences** until you change it for that repository.
- Each repository on this computer has an open button on its **Repository Center** row that names it. Double-click a row, or press **Ctrl+O** while the list has focus, to open it.

#### Changed

- A behaviour fix needs a test that fails without the fix and passes with it. The adopted kit baseline is 2.15.0.
- Six tests that failed only in full test runs now wait for what they check.
- Pull from the Push pause runs in the background like the Pull button.
- Pull on a cloned repository refreshes its About text and stars from GitHub. If GitHub does not answer within 5 seconds, Pull goes ahead without it.
- A linked clone cannot push to any remote until it is detached.
- Switching PDFs while one is still drawing cancels that draw. Only the latest zoom is shown.

#### Fixed

- Dragging a file or folder in the Files tree moves it by default, copies while Control is held, and cancels on Escape or when hovering back over the source row.
- Large files paint their first slice immediately and load the rest in the background, and the Files filter searches in the background so typing stays responsive.
- New tab in the Tools pane selects and focuses the new terminal tab right away.
- Deleting a selected file stops its preview and clears the selection so it does not keep trying to load.
- Worklist shows a trash icon for clearing all pins, a copy-path icon on each hovered or highlighted row, condensed long paths with full-path tooltips, and stays below the Open Repository list.
- Clone from GitHub aligns URL text with its placeholder, closes the dialog when starting a clone, and places linked and detached source info on an icon beside About.
- Enter confirms Save anyway, Push, Pull, Restore, and Commit. Other confirm dialogs stay on Cancel, and Tab or the arrow keys can reach the other button. Dialog text is not selected when it opens.
- During an open merge, Pull keeps that merge when the app folder still has uncommitted changes, including a resolved file that is not committed yet.
- An SVG with a script or an event handler such as onload opens as a binary file instead of a picture.
- Enter in the GitHub clone confirm and the Clone & Archive confirm starts the clone.
- A merge conflict in .git-mgr/data shows in the resolver, and Pull keeps the merge open.
- The PDF link dialog opens with Copy focused.
- The open Worklist bar floats over the Tools pane and over Versions. It stays out of the way until Worklist is showing. Those header buttons come back when the list closes.
- A Markdown picture whose header is over the pixel limit is left out before it is decoded.
- A short Sync tracking compare stays on Sync tracking. Comparing shows only when that compare takes longer. Cancel and Apply stay at the bottom of the review, with the file lists just above them.
- A source file still scrolls while Tools is open. An outside save keeps that scroll when it still fits.
- Enter during the Worklist open animation opens the highlighted file. A dialog or a text field keeps Enter.
- Switching to Changes replaces a History empty-page description that still says to expand a commit, even when the title already says Select a file.
- F2 on the Files tab focuses the name and leaves a file's extension unselected. Letters, Delete, and Enter reach that field, and coming back leaves the caret where you put it.
- Clicking empty space on **Repository Management** names the local changes. A clean tree stays on no local changes.
- Release builds read installed settings, including a macOS app bundle, and leave schema compilation to the package.
- Sync tracking leaves Comparing when a compare stops before it finishes, and shows Sync tracking again.
- Closing a page while a PDF link review is open frees that page.
- Opening Sync tracking leaves the description clear, and Enter runs Apply when it can. The header button reads Sync tracking and shows the accent colour when tracking is stale.
- Closing Sync tracking frees the page and both file lists, including their checkboxes.
- Closing Sync tracking frees the review, so it does not stay in memory.
- Stopping Sync tracking and starting it again cancels the compare already running, so only one walk runs at a time.
- Sync tracking sits beside Versions on a .gitignore preview. The gap matches the other header buttons, and Versions stays put.
- The PDF settings gear icon ships with the app, so it still shows when the desktop icon theme does not provide it.
- The live-refresh window-manager check links libX11 only on Unix other than macOS. Windows and macOS tests return false and do not need that library.
- Sync tracking takes the index lock before Apply and checks the index again while that lock is held. Cache-tree and resolve-undo stay on Apply and Undo.
- Sync tracking drops stale untracked-cache and file-monitor index data, so a file you stop tracking still shows as untracked.
- A PDF that cannot be read says the file is binary and is not shown as text.
- PDF pages refit right away after leaving fullscreen.
- Sync tracking Undo does nothing when the index is locked, the index changed, or the undo is for a different repository.
- Closed-folder edits show in Changes within seconds in the background. The list stays put when unchanged, editing a changed, added, or new file refreshes the open diff, and a hidden window pauses it.
- PDFs open fitted and centered and no longer jump as sharp pages load. Opening a PDF no longer parses it on the window.
- Click-drag panning works on images again.
- Opening a link review no longer leaves the address grey-selected.
- Scrolling right after a PDF zoom no longer jumps back.
- A linked worktree follows ignore-case rules from the shared git config, so matching files dim with the main repository.
- Looking up an extra ignore file no longer pauses the window.
- Repository logos on Archived Repositories and the Repository Center preview are no longer dimmed.
- Repository Center shows Fix sign-in beside Refresh, and the card's Open buttons match the main button. Viewer buttons are easier to see.
- GitHub sign-in and the projects folder are kept when an older settings file is installed.
- Repository Center search accepts accented letters from the keyboard, such as é.
- Arrows move the list on **Archived Repositories**. Enter restores the selected archive, or opens it when the button says Open. The back button stays visible on both pages.
- Opening **Repository Center** keeps the highlighted row focused, so the arrow keys work and Enter opens that row instead of a button behind it. Closing it cancels a pending row focus.
- **Open to Commit** opens the repository on the **GitHub** tab with a file focused. Nothing is staged.
- **Create & Push** in **Repository Center** stays there and opens the publish dialog. It does not open the repository first.
- The repository kind is centered on the card, with the archive icon right after it.
- Enter on **Archived Repositories** in **Repository Center** opens that page instead of running the previous repository's button.
- **Delete Repository…** now says why it asks for the name. For a repository on GitHub, it says you can clone it again from **Repository Center**.
- **Create & Push** is no longer refused while another repository pulls, pushes, or is archived. It is refused only while that repository is busy, and the message names it.
- While one repository pulls, pushes, is created on GitHub, or is archived, other repositories stay usable and no longer show as busy. A second action on that same repository is refused by name.
- **Resolve** and **Stage** on a repository that isn't open now open it first and finish, even after you're asked about unsaved edits.
- **Pull** and **Push** on a repository that isn't open now use that repository's own status, and its card updates as soon as they finish.
- **Create & Push** no longer appears for a repository that already has a remote, so code is never pushed somewhere other than the new GitHub repository.
- **Ctrl+O** opens the repository list again, and **Ctrl+Shift+O** opens **Repository Center**. The menu, tooltip, and shortcuts window show those keys.

#### Changed

- SVG pictures preview without drawing on the window. A picture that points at another file or address is left out.
- Images preview without decoding on the window. An image that is too large says so and can be opened outside the app.
- Files whose header names a different type no longer open in the wrong viewer.
- A Markdown link outside this repository shows the address and waits for Open. Script and file links can be copied and do not open.
- Sync tracking lists stop and start side by side in a fixed-size review. Each list shows whole rows. Each row names the file and folder. An empty list says there is nothing to change.
- Right-click a non-empty folder for Expand and Collapse. Expand opens it and the folders inside it. Other open folders stay open, further down too. Collapse closes that folder and everything under it.
- Files watches the folders you have open, so large repositories stay fast and open folders update right away.
- PDFs stay sharp at very high zoom. A sharp tile leaves the scroll position and a known page size unchanged. A page whose size could not be read is measured a few more times, then left alone.
- Zoom in and out move through fixed steps from 25% to 800%, and on a touchscreen double-tap zooms in a step, returning to fit at 800%.
- PDFs open at a readable automatic size. Automatic zoom now stops at 100% in large windows; a wide page shows the whole page, and 100% means actual size.
- PDF text turns sharp a moment after you stop zooming, and pages you scroll to sharpen too.
- In Archived Repositories, Restore shows progress and then becomes Open; restoring no longer opens the repository on its own.
- Escape on Archived Repositories returns to Repository Center.
- Archived Repositories uses the same card as Repository Center, with the app logo in colour and Export and Delete under the ⋯ menu.
- In Repository Center, Enter opens the selected repository even when the card's button has focus. Ctrl+Enter runs the button.
- Ignored files dim soon after a gitignore, the global ignore file, exclude, or git config changes. A stage in that same moment undims the folder, and moving the global ignore file keeps the watch.
- A Preferences row stays hidden when that setting is missing from an older settings file, and the app keeps its built-in defaults.
- Less space under the header. The About box is a fixed size, and long text no longer scrolls.
- **Auto-update** sits on its own row and uses the standard checkbox.
- In **Repository Center**, a repository that is only on GitHub shows **Clone and Open**, which opens it when the clone finishes. The row's download icon still only clones.
- In **Repository Center**, Enter opens the highlighted repository, or clones one that is only on GitHub. **Ctrl+Enter** runs the card's button. Down stops at the bottom of the list.
- Every archive option now opens from the archive icon beside each repository's kind, with **Auto-update** on its own row. The **⋯** menu keeps icon, export, and delete.
- Archives no longer update automatically unless you turn it on in **Preferences** or for one repository. A choice you already saved is kept.
- A repository with uncommitted changes and nothing to pull or push now shows **Open to Commit**. It opens the repository on the **GitHub** tab, ready for a commit message.
- A repository's first archive now reads **Archive locally**, on its card and in its menu. Once an archive exists, it reads **Update Archive**.
- The bottom of the repository card reads **Open Link: GitHub  Local Folder** in both **Repository Center** and **Repository Management**. A link that doesn't apply is dimmed.
- **Local Folder** opens the repository's folder in your file manager.
- **Push** on a repository card, **Enter**, and **Ctrl+Shift+P** now push right away. There is no **Confirm Push** step. A repository that needs a pull first still pulls first.
- While a sync runs, the button names the step: **Pulling…**, then **Pushing…** with its count, such as **Pushing 3 / 10**.
- The keyboard shortcuts window says that **Ctrl+O** also opens the selected repository in **Repository Center**.
- Pull and push messages name the repository.
- An existing archive now also updates shortly after a commit, not only after a push. A message names the repository when the update finishes or fails.
- **Preferences** now reads **Update archives automatically**, the default for every repository. Your earlier choice is kept.
- The archive icon on a repository card now opens the card's menu at its archive options: the archive status, **Archive** or **Update Archive**, **Archive & Close**, and **Open Archive**.
- The main menu keeps only **Archived Repositories** and **Export Repository** for archives. Archive status and the other archive actions are in each repository's menu.
- Archive icons and buttons now say what a click does, for example "Archive status: outdated. Click for archive options".
- The repository card has one action button that always sits in the same place. While a pull or push runs, its progress shows in that place, so nothing on the card moves.
- **Repository Center** has a wider list, and the card's **About** box is taller. The card still fits without scrolling.
- **Clone & Archive** now sits in the menu next to **Clone**. A finished clone stays in **Repository Center** and shows as on this device instead of opening.
- A repository in **Repository Center** that isn't open shows the same button it would show when open, such as **Pull**, **Push**, **Resolve conflicts**, or **Archive**.
- **Pull**, **Push**, and **Archive** run without opening the repository. **Resolve conflicts**, **Stage**, and **Create & Push** open it first. Open it from its row, a double-click, or **Ctrl+O**.
- The **Repository Center** and **Repository Management** card fits without scrolling, and its rows keep their place in every state. The logo is smaller, and a scrollbar floats over the card.
- **Repository Center** shows the card on a sidebar-tone panel, like **Repository Management**, with even margins.
- A single action button sits right above the footer link, so the gap stays the same and buttons keep their place.

### [0.4.0] - 2026-10-08

#### Added

- **Repository Center** is the catalog (**Repository Center…**, **Ctrl+Shift+O**), including when you are signed out. **Open Repository** stays on the header and the primary menu.
- The list is **Open now**, **On GitHub** while signed in, **Local Repositories**, then **Archived Repositories**. Each repository is listed once.
- **Repository Center** and **Repository Management** share one card: title, kind, archive state, About, and actions. The selected row is the repository those actions use.
- Archive state sits on the kind row. **Not archived** and **Archive outdated** archive or update. **Archive current** opens that zip. A GitHub-only row hides the icon.
- **Archive** and **Archive & Close** stay available. Clicking the archive icon archives, updates, or opens that zip, and does not quit the app.
- **Create & Push** is for a local repository that has a commit and no remote, including one that is not open yet. It opens that repository, then one dialog.
- The dialog fields are **Name**, **Owner**, **About**, **Private**, and **License**. **Private** starts on. A license is saved in the worktree and sent to GitHub.
- The name shows a check or a stop. Enter runs the highlighted button. A progress window can be cancelled. **Push** uses this dialog when it will create the GitHub repository.
- **Clone & Archive**, beside **Clone**, copies an uncloned GitHub repository into the archives folder and does not open it. Cancel removes the temporary copy.
- **Clone & Archive** is hidden when a local copy already exists. A pack, restore, or clone already running refuses another one.
- **Archived Repositories** can **Restore**, **Export…**, **Show in Files**, or **Delete Archive…**. Restore asks before using a name that already exists.
- **Relink** sets the local origin only. GitHub is not changed. **Delete Archive…** checks for another copy. The last copy asks you to type the repository name.
- **Archive** and **Archive & Close** write a zip in the projects archives folder and replace it next time. The zip records the branch tip, a content fingerprint, and the remote, with no tokens.
- **Close Repository** and **Archive & Close** save the open file, then stop when changes are still uncommitted. You can commit from that dialog. There is no close while those changes remain.
- A **Current** close verifies the zip. **Out of date** can **Update Archive** and stay open. Unpushed commits do not block the close. The toast says they are saved in the archive.
- Preferences **Repository** has **Stop automatic archive updates**, off by default. An existing archive rewrites after a push and after a quiet period. Quitting does not write one.
- **Export Repository…** saves a zip of the repository icon and About, files Git would not ignore, and a cleaned Git history. A large zip can leave the history out. Cancel leaves no partial file.
- Export stores the bytes of a link inside the worktree. It skips links into Git data, app data, ignored files, outside the tree, and broken or looping links, and says how many it skipped.
- **Change icon** sets the repository icon on **Open Repository**, **Repository Center**, and **Repository Management**. An unsafe file is refused. Deleting the icon restores the themed marks.
- **Icon info** opens a short how-to in Files. **Icon AI Prompt** copies that prompt. Files shows the app-data folder, which cannot be renamed or deleted. Files inside it can.
- **Create New** on the Open Repository list makes a folder in the projects folder and opens **Initiate Git**. **Ctrl+Shift+N** does that while the list is open.
- On Files, with that list closed, **Ctrl+Shift+N** still creates a folder. Files watches the worktree and reloads a save from another program when you have no unsaved typing.
- Files restores Undo after a restart when the file still matches the saved baseline. A different baseline keeps the text and drops that path's history.
- **Worklist** can **Copy path**. A pin and a change dot stay in their own columns so the name does not jump. On the Files list, typing the start of a name jumps to it.
- Image and PDF previews have **Fit**, **Fill**, zoom at the pointer, and page controls. A zoomed picture pans by dragging, and a flick keeps moving. Multi-page PDFs scroll from page to page.
- Files accepts copy, paste, and drop of files and folders from the file manager. The destination stays inside the worktree. Clicking empty space clears the selection.
- Dragging over a folder highlights it, expands it if you wait, and shows where the copy would land. Drop still copies. It does not move the original or open it.
- Markdown Preview keeps a **Back** control. It returns to the previous file and its scroll place. Heading links in the same file still scroll this preview.
- **Ctrl+Shift+G** opens **Repository Management** with one primary: **Pull**, **Push N Commits**, **Resolve conflicts**, or **All commits Pushed**. A confirmed **Pull** does not push.
- **Push** with no GitHub repository yet confirms **Create and push**. **Stashed files** covers Unstaged and Staged until you click it again. **Undo last commit** hides while that list is open.
- **Discard all** under Unstaged asks first, then clears every unstaged path. Staged files stay. The index is not changed.

#### Changed

- **Repository Management** is the GitHub-tab account page, signed in or not. Its primary matches **Repository Center**: **Confirm Push**, the upload count, and **All commits Pushed**.
- Signed out, that page still shows the location and **About**. Sign-in is optional for a local-only repository. With **GitHub Account** off, sign-in and **Open from GitHub** do nothing.
- **About** stays fixed until **Edit**. **Save** keeps the text on this computer and, when the repository is on GitHub, sends the description. A failed send is retried on the next **Save**.
- Switching repositories does not copy an **About** draft. **Cancel** drops unsaved text. The GitHub-tab field takes the arrow keys. **Open from GitHub** sits under **Push**.
- **Refresh** checks the open repository and the one you are viewing. A missing GitHub repository under your account becomes local. The commits stay. Opening the GitHub tab does not remove remotes.
- A local-only repository uses the Git Manager icon and reads **Local Repository**. One on GitHub keeps the GitHub mark and shows **Public** or **Private**.
- **Open Folder** opens the folder of the repository on screen. A GitHub repository with no local copy does not open another folder.
- The commit confirm asks **Commit to {branch}?** or **Create the first commit?**. An empty subject or comment uses the gray suggestion. **Edit** copies it in. Reset clears back to that suggestion.
- A staged rename is one **Renamed** row. The suggestion says rename. An add and a delete of two different files stay add and remove.
- **Use Both** writes both sides from the merge base, in **Newest** or **Oldest** order. It keeps the other side's edit of a line one side removed. **Local** and **Pull** still replace one conflict.
- **Hunk selection** is optional. **Use Local**, **Use Both**, and **Use Pull** show the current choice. Keys **1** through **5** and the arrows move it. **Stage resolution** needs no dialog.
- **Local** and **Pull** each highlight what that commit added and removed. They are not a diff of each other. Choosing a side does not scroll a line that is already on screen.
- While a **Use both** file is staged, the comment suggestion adds a merge note. Stashing that file drops only the note. After the merge commit, **Pull** runs again.
- **Pull** after a discarded merge file clears the open merge. It does not say **Merge in progress**. Conflicted files still use **Resolve conflicts**. Uncommitted files still use **Cannot pull**.
- **Conflicts** shows a caution icon and disables commit until they are resolved. Unstaged and Staged collapse to **Files Pending Commit**. Another file leaves that preview.
- **Cannot pull** can **Stage for commit** and place the cursor in the subject. **Repository Center** does not open for that case.
- **Ctrl+R** and **F5** refresh **Repository Management** and **Repository Center**. **Pull** there does not open **Repository Center**. **Enter** confirms **Push**. **Ctrl+Shift+P** does too.
- While a push runs, the button shows the count and stays inactive. **Escape** and **Ctrl+Shift+O** still close **Repository Center**. After a commit, or when that page opens, the file preview clears.
- A rejected GitHub session asks you to sign out and sign in, and opens **Fix sign-in error**. Sign-in uses the built-in client id. Preferences hides that field.
- **Preferences** is one page. Turning **GitHub Account** off warns you when you are signed in. **Pin root README.md** pins it in **Worklist**. Wrap lines sits under **Display**.
- Markdown Split stays synchronized. **Show line changes** is **Ctrl+L** or the preview button, including on GitHub, History, and Versions. The Tools terminal keeps **Ctrl+L**.
- **Worklist** (**Ctrl+B**) lists pins first, then edited files. **Ctrl+Shift+.** pins the open file. **Clear all Pins** and **Delete** unpin. **Undo** and **Redo** hide while that list is open.
- **Copy path** briefly reads **Copied**. With a file open, the header shows that path. Hovering the path shows it under the open repository. The header button shows the repository name.
- Files saves after a quiet moment and on leave, **Ctrl+S**, commit, and close. There is no Discard button and no dirty dot. Undo still works after the save, one stack per file.
- Keystrokes that arrive during a save are still written. Close, delete, and a successful commit clear Undo for those paths. A commit clears only the paths in that commit.
- Opening a repository lands on **Files** until you switch. Each worktree keeps its tab, file, and scroll. App data stays out of Git status. The ignore file is not edited.
- **Undo last commit** stays only for an unpublished tip. It hides while **Stashed files** is open or the tree is conflicted. It does not rewrite published history.
- The primary menu keeps **Open Repository** under the theme items and drops Fetch, New Window, and Close Repository. **Push** stays on **Repository Management**. Recents still order **Ctrl+O**.
- **Versions** stays up only for the selected file. **Close** sits where **Open** was. **Commit message** can open **History** at that commit. **Copy** asks **Copy to current file?**.
- **Ctrl+Shift+V** toggles **Versions**. The terminal keeps paste. **Alt+Left** and **Alt+Right** step Older and Newer. **Enter** copies when the list is closed. **Ctrl+B** opens that list.
- **Ctrl+1**, **Ctrl+2**, and **Ctrl+3** switch **Files**, **GitHub**, and **History**. **Ctrl+Shift+}** maximizes Tools or restores half width. Choosing a file brings that file back beside the pane.
- Viewer, Split, and Editor stay on the last choice, including for the next file and a Preview link. The first file still starts in Split. With Tools open, the file uses the space beside the pane.
- Split Preview updates in place while you type. Closing Tools on Split keeps Preview still and brings the editor back. Opening a file starts at the top.
- Markdown Preview shows **Back** and **Forward** on screen, and hides them in Editor, along with **Index**. Prose stays centered and uses the full width of a narrow pane.
- **Enter** opens the selected file in the editor or toggles a folder. **Esc** returns to the list. **Ctrl+Shift+F** focuses **Filter files**. **Ctrl+F** stays Find.
- New file and New folder open with the name ready. They no longer warn about paths outside the worktree. The list scrolls only enough to show the highlight. A folder you select stays put.
- **Repository Center** stays floating when the row changes or **Archived Repositories** opens. Counts stay visible. A local row shows **Name** and **Owner** under **About**.
- The footer is **Open on GitHub** or **Open Folder**, and it hides when nothing is selected. List and details scroll inside their own columns. Archives uses that same list and preview.
- **Ctrl+O** rows show a path under the name. The GitHub mark pulses only for commits to push or pull. The complete dot sits on the path. A Tools session still shows its dot.
- Header buttons share one hover. Index, Versions, and the active view mode stay filled while on. A disabled button does not brighten. Recent Edits is dimmed when there is nothing to open.
- **Properties** is a fixed-width dialog. Values shorten instead of wrapping. The path tooltip and the Open Repository tooltip write the home folder as a dot.

#### Fixed

- Enter in the file editor no longer copies the open version.
- **Enter** on a folder in the Files list no longer closes the application.
- Opening an empty repository shows **Empty Repository** on Files. The previous repository's files do not stay on screen.
- The **Before** header in **Versions** uses the window background. The diff paper stays on the text.
- **Versions** and the editor share one line-number gutter, so opening Versions does not reflow the text. A short file opened after a long one starts at the top.
- Shortcuts wait in the Tools terminal. **Ctrl+]** closes it. Clicking the preview, left pane, or toolbar gives the keyboard back. Clicking the terminal returns it. **Esc** on chrome hides the pane.
- Files does not report "changed on disk" when the time changed but the bytes are still the last write. A different byte string is still kept.
- Undoing back to the opened text turns Undo off and leaves Redo. Typing does not flash a Save icon, or turn Undo off, before the save finishes.
- **Paste** is enabled when the file manager copied files, not only after an in-app copy. With nothing selected, paste lands in the worktree root.
- Markdown pictures use the same spacing as the surrounding text. A picture with a title still shows. Pinch-zoom keeps the point under the pointer.
- History no longer shows empty rows while you scroll. Older commits keep their place, and rows already on screen stay.
- **Ctrl+O** GitHub marks turn accent only when the local branch is ahead or behind. A later GitHub time alone does not pulse them.
- Stash, commit, and pull ask for **Name** and **Email** when Git has none, then save them for that repository only. They do not write the global Git config.
- **Commit subject** and **Commit comment** accept typing and delete. The add or edit icon sits beside each field. Edit still copies that field's suggestion in.
- A repository that already has a remote, including one that is not on GitHub, is not offered **Create & Push**. **Pull** and **Push** use that remote.
- A push that finds your GitHub repository missing asks to create it only for the repository that is already open. Any other repository asks you to open it first.
- **Create & Push** keeps the repository that was open when the dialog opened. Opening another repository while the dialog is up does not move the upload.
- Staging for a commit runs only after the chosen repository actually opens. A refused open leaves the previous repository's files unstaged.
- The Debian package lint check accepts the `git-mgr` binary.
- **About** accepts typing after **Edit**. **Push** on the GitHub tab matches **Repository Center**.

#### Security

- GitHub sign-in keeps access and refresh tokens in the desktop keyring. The app does not refresh them itself. An expired session needs **Sign in** again, not on open, a timer, or file watch.

### [0.3.0] - 2026-09-18

#### Added

- GitHub **Unstaged**, **Staged**, and **Stashed files** support multi-select and a right-click menu: Stage, Unstage, Discard, Stash, Unstash, Delete, and **Edit in Files** on one file.
- Two or more selected files show “N files selected” instead of Before and After. **Edit in Files** opens that file. Clicking a row still shows Before and After.
- **Stash** saves staged files only. **Unstash** and **Delete** ask first. **Stash this file** and **Stash all** do not. The list sits beside **Undo last commit** and shows a count.
- **Unstash** on one diverging file asks **Which file to keep?** (**Stashed** or **Latest**) for that path only. Other files in the stash stay. A path that still matches does not ask twice.
- Several files ask **Which files to keep?**. **Review each** applies only after every path is decided, and Escape leaves the stash. **Delete** on one listed file leaves the others.
- **Unstash all** checks every stash the same way. When there is no Latest side, **Unstash** is on the visible Stashed header. **Keep** removes that path from the list. The dialog stays stacked.
- Files **Versions** compares an older commit with **Current**. Older, Newer, and a date list jump commits. **Show line changes** hides unchanged lines. The setting name is line-change-only.
- **Copy into the current file** replaces the file and leaves it unstaged. The file menu has **Versions**, then **Properties**: name, type, size, place, dates, permissions, and owner.
- **Undo last commit** names the id, subject, and files, removes an unpublished tip, and leaves those files staged. Overlapping edits are stashed. The message returns to the composer.
- It is shown on the clean page and above the composer, and hidden while conflicted. It is not History **Restore**.
- **Hunks** on the After header is optional. **Stage hunk**, **Unstage hunk**, and confirmed **Discard hunk** apply one hunk. Opening a file does not enter that mode. History has no hunk actions.
- **Discard unstaged** asks first, then restores the file from the index or deletes an untracked file. The index is not changed. This is not the Files editor Discard.
- The Tools terminal uses the GNOME Terminal right-click menu, with copy, paste, and select-all shortcuts. **Ctrl+Shift+W** closes the selected tab and asks first when a command is still running.
- **Switch session** (**Ctrl+=**) opens a worktree with a finished Tools task you have not viewed before it cycles. That row shows a dot. The path button shows a dot until you open it.
- When that task finishes elsewhere, a notification, a toast, and the completion sound still fire.

#### Changed

- History loads the newest commits first and fetches older ones as you scroll. The expanding rows, **Restore**, and Before/After stay.
- Files **Properties** is a fixed dialog with the icon, the name, and the details. It does not select the name on open. The parent folder is shown from home. Permissions are omitted.
- Values use the remaining width. Several selected files use a wider dialog and one combined page. The file menu for several items is Copy, Paste, Delete, and Properties.
- Files multi-select uses click, Ctrl+click, and Shift+click. Two or more files replace the editor with “N files selected” until you choose one.
- **Delete** of several paths asks **Delete from worktree?**. One file names it. Enter confirms. Escape cancels. The confirm does not say the delete cannot be undone.
- The **Undo last commit** dialog puts the message beside Files and Stash, without an extra indent, and stays inside the window.
- Stashed versus Latest has no **Cancel** beside **Keep**. Leave with Unstash, Keep, another file, **Stashed files**, or Escape. An empty list returns to Unstaged and Staged.
- A listed file previews immediately. **Unstash all** always uses the batch dialog. During **Review each**, choosing another remaining file shows that file.
- Opening a repository lands on **Files**. Refresh no longer jumps to History when the tree is clean, or to GitHub when it is dirty. Each worktree keeps its own tab, file, and scroll.
- **Ctrl+=** with three or more sessions stays open while Ctrl is held. Each press moves the highlight. Releasing Ctrl switches. The previous session is highlighted first.
- Switching session does not walk history before the new worktree is shown. Tools maximize covers the content. A busy check looks only at this app's terminal and does not kill processes.
- The application icon is a ring. **Ctrl+O** repository rows use it, plus a colored status icon, and a blue ring while a Tools terminal is active. The session dot does not leave an empty gap.
- The Files menu closes when you click outside it, including on Preview, and when the window loses focus. A right-click on another row moves the menu.
- Files rows match the small file-manager list. Folders show an open or closed folder icon. GitHub and History rows stay compact. Pane edges use one border line.
- Markdown Split keeps the editor and the preview on the same heading while **Synchronize scrolling** is on. That setting is scroll-sync, and it defaults on. **Index** (**Ctrl+I**) lists headings.
- A wide preview docks **Index**. Tools, or a narrow preview, shows it as an overlay that hides when you move into the document. Viewer-only, Editor-only, and the Tools cover do not pair the panes.
- GitHub file rows use the sidebar background, with the same side inset as Files. A rule separates Unstaged and Staged.
- Package version is **0.3.0** (Cargo, Meson, Debian changelog and control, and AppStream). The in-tree kit notes **2.14.0** against the published baseline **2.13.0**.
- **Unstash / Review each** is documented in the CLI guide.

#### Fixed

- The Files dirty mark sits after the path, not before it. Header Save, Discard, and view controls match the Index control's size.
- History does not rebuild the commit list when the newest page of ids is unchanged. Stashed files does not rebuild while the listing is unchanged, so a click is not interrupted.
- A click on a Stashed row that has gone does nothing, and no preview is drawn for a file you already left. Right-click **Unstash** and **Delete** still work while the preview is showing.
- **Show line changes** no longer hides **Hunks**. Versions opens the previous commit when that copy would match Current. The closed version list does not widen the window.
- One Tools tab still looks like a tab. History subjects that contain & or < still show. **Ctrl+O** status icons show again.
- After **Unstash** or **Keep** on one file, the next remaining stashed file is selected. The last one returns to Unstaged and Staged. **Keep** drops that path from the list.
- Row **Unstash** on a tracked file does not leave that path listed beside the restored copy.

#### Security

- GitHub sign-in keeps access and refresh tokens in the desktop keyring. The app does not refresh an expired token by itself. It needs **Sign in** again, never on open, a timer, or file watch.

### [0.2.0] - 2026-09-11

#### Changed

- Package version is **0.2.0** (Cargo, Meson, Debian changelog and control, and AppStream). The published **0.1.0** heading and its date stay as they were.
- Catch-up for work shipped while 0.1.0 stayed frozen: the **Files**, **GitHub**, and **History** tabs, the CLI guide, and programming source in the source tree. Kit baseline **2.14.0**.
- The extra application tree under the docs is retired. Leftover scratch icons are not shipped.

### [0.1.0] - 2026-08-25

#### Added

- History lists commits as expanding rows: date, short id, and subject. Expanding a row lists its files, then the message. A file shows Before and After. Nothing selected asks you to select a commit.
- The open commit is outlined. File rows use a file-type icon and are not indented. The accent outline does not shift the row when it opens. Clicking away clears the file highlight.
- **Restore** confirms a hard reset to that commit. It moves only the selected local branch, and resets the worktree only when that branch is current. It is disabled on the current commit.
- The History header lists the local branch. Main or master is first, then other branches, then **View all**, which marks commits off the trunk. Choosing one does not check it out.
- **View all** puts the lane mark on the card and a branch chip on the subject line. Trunk commits do not keep an empty lane gap. Copying the short id flashes **Copied**.
- Before and After share the width, stay in sync when lines wrap, and highlight only the changed text. **Open** launches that file in the default application.
- **Line change only** hides unchanged rows, keeps the original line numbers, and separates hunks with a gap and a rule. Those rules scroll with the file. The setting defaults off.
- Preferences **Display** has line numbers (on by default), line wrap, and **Line change only**. The preview follows light, dark, or the system theme.
- The window shows the open repository path. The content header stays untitled until then. The window title stays Git Manager. Recents store up to ten paths and nothing inside them.
- The empty start page lists up to five recents. Opening the app does not restore the last session. With no repository, and the window active, the path button's border pulses in the accent color.
- The path button opens the repository list under itself, without pushing the page. Up, Down, Home, and End move. Enter opens. Letters jump to a name. Escape closes it.
- **Ctrl+O** toggles that list. The primary-menu **Open Repository…** remains the folder chooser and is not bound to **Ctrl+O**.
- The list splits **Repositories** and **Folders**, then **Change Repo Folder**. The heading is **Repository List**. Visible rows show a needs-work hint. There is no fetch.
- **Open**, a file-manager open, and command-line arguments accept a worktree, a `.git` directory, or a gitdir file. That gitdir file is data and is never run.
- The command is `git-mgr`. The project name stays `git-manager`. The application id is `io.github.gitmanager.GitManager`. Settings live at `/io/github/gitmanager/GitManager/`.
- Optional `git-manager-nautilus` adds a Files action on a worktree. The core package suggests it and does not depend on Nautilus. It does not claim the directory type.
- Preferences stores one projects folder. Empty means unset. This is not a sandbox. Open and Files can still open another path.
- **Fetch** and **Push** are explicit primary-menu actions after a repository is open. They do not run on open, and there is no force push. History and Changes refresh from the local repository.
- **Sign in with GitHub** uses a device code from the primary menu. **Sign out** clears the keyring item and the saved login. The public client id is set in the app or in Preferences.
- Signed-in **Fetch** and **Push** may use that sign-in for HTTPS GitHub remotes. The token is not written into Git config. SSH still uses the SSH agent. Clone still uses Git credentials.
- The GitHub pane sits above Changes. Signed out, it offers **Sign in**. Signed in, it shows the login and the GitHub remote, or says there is none. Opening it does not contact GitHub.
- **Refresh repositories** lists repositories you can see, including private ones when the GitHub App is installed on the account. **Clone** asks first and uses Git credentials, not the sign-in token.
- **Create repository** confirms an empty GitHub repository with no README. It can set origin when one is missing, or init a folder under the projects folder. The remote URL has no token.
- **Refresh issues** and **Refresh pull requests** list open items. A row shows the title and body. **Open in browser** opens that page. Opening the pane does not run them.
- **Open on GitHub**, **Compare**, and **Open pull request** open this repository in the browser. Compare and the pull-request action hide with no branch or no GitHub remote.
- On **Ctrl+O**, a signed-in GitHub group lists those same repositories, collapsed until you open it. Opening the list does not contact GitHub. An uncloned row asks before clone.
- **Push** fetches first. If the remote has commits you lack, it pauses for **Pull** or Cancel. Pull merges into the current branch and does not push afterward. Conflicts stay in Changes.
- **Initiate Git** on a Folder row asks for Name and Email, creates a repository there with no hooks and no first commit, remembers the identity, and opens it.
- The file tree can create, rename (**F2**), delete, copy, paste, and drag. **Ctrl+N** makes a file. **Ctrl+Shift+N** makes a folder. Arrow keys expand and collapse.
- Destinations stay inside the worktree. `.git` and an existing name are refused. The filter takes path words and wildcards. **Ctrl+F** finds. **Ctrl+H** replaces after Save.
- The right-click menu is New file, New folder, Copy, Paste, Delete, Expand All, and Collapse All. Paste is on only when something was copied. An empty-area click does not copy or delete.
- Files are editable. **Ctrl+S** writes that worktree file and never `.git`. Undo and redo work. Leaving unsaved edits asks you to discard or save. The file opens in one pane, at the top.
- Changes lists unstaged and staged files, with stage, unstage, **Stage all**, and **Unstage all**. **Commit** records them on the current branch. It does not run hooks, amend, fetch, or push.
- Clicking a changed file shows Before and After, worktree against the index or the last commit against the index. The composer sits in that sidebar. Clicking empty space clears the selection.
- Unstaged and staged headings are tinted, and stage and unstage use those colors. Before and After keep their scroll unless that file's sides changed.
- The composer is one card. Past 50 characters the subject turns red. The comment wraps at 72 columns. **Commit** sits in the corner. **Ctrl+Enter**, then Enter, confirms.
- Merge conflicts stay under Changes: remaining files, Ours, Theirs, and an editable Result, then a confirmed write and stage. The commit records both parents. Nothing commits itself.
- Local changes or conflicts open on Changes. A clean tree opens on History. With nothing left to commit, and History idle, refresh can switch to History.
- When new uncommitted files appear and History is idle, refresh can switch to Changes. It does not switch while a commit is expanded, a History cursor is set, or a commit row was clicked.
- **F9** shows or hides the Changes / History sidebar. A dot on Changes means uncommitted work. **Ctrl+Up** and **Ctrl+Down** step through GitHub, Repository, and History.
- The separate GitHub sidebar section is gone. Clone and the repository list stay on the **Ctrl+O** GitHub group. The header cluster of Changes, History, and Conflicts is gone.
- In Changes, Up and Down select files. Plus and minus stage or unstage the selection. **Ctrl++** stages all, and the keypad plus does too. Down past the last file reaches History.
- In History, Up and Down move between commits and their files. Right or Enter expands. Left or Escape steps back. Page Up, Page Down, Home, and End move by a view or to the ends, except while typing.
- **Ctrl+=** switches Tools sessions. Escape clears the selected file in Changes and History, not in the composer or the repository list. After Escape, Up and Down continue from that row.
- A Tools pane (**F4** or **Ctrl+]**) covers half the preview without dimming it or blocking scroll. It hides until a repository is open. The last tab hides the pane.
- **Ctrl+Shift+T** opens a tab that stays with its worktree. **Ctrl+=** cycles sessions and lists them past two. **Ctrl+[** toggles the sidebar. **F9** does too.
- Leaving the shell closes that tab. A command can set the tab title. Colors follow the terminal palettes and the accent. Close Repository ends the terminals.
- Maximize and New tab sit on the left. Maximize lasts until Close Repository. Hide the pane with **F4**, **Ctrl+]**, the last tab, Escape, or exit in the last tab.
- The pane slides Before and After with it. With no file selected, the empty preview recenters. A full-width pane does not stop the window from shrinking. The split stays even when you resize.
- Markdown defaults to Split (**Ctrl+Alt+1**, **2**, **3** for Viewer, Split, and Editor). Preview comes from the buffer, not a browser. Fenced code matches the editor and has **Copy**.
- Preview paints headings, lists, quotes, tables, strikethrough, and inline code. A leading `---` block is front matter. File links stay in the app. Web and mail links use the desktop.
- Pictures stay inside the worktree. Fenced code keeps its colors when you switch Preview and Source or light and dark. Opening Tools from Split keeps the preview still and tucks the editor behind it.
- The sidebar tabs become **Files**, **GitHub**, and **History**, sharing the row equally. Files is the worktree tree. GitHub is status, stage, and commit. History is the commit list as a tab.
- The middle switcher is **Repository**. **Commits** there is the old Changes list. A dirty tree opens there. A clean tree opens on History. History's switcher sits at the bottom.
- Save sits left of the path. Hover reveals Discard, which restores unsaved buffer edits and does not write the file. The view control is a compact slider and fans out over the header on hover.
- The file header uses the same vertical padding as the tab row. The path reads `./` plus the path from the worktree root.
- The package recipe and the `git-mgr` manual page do not claim the directory type. `run-dev.sh --no-build` skips certification and names a missing package.
- Certification records a before-and-after compile pair and is kept in the tree. Logs are the ignored part. Rebuilding does not fail while the app is still running.
- Repo-kit **2.8.2** is adopted, and the baseline later in this version is **2.14.0**. The landing README and the GPL-3.0-or-later license ship with the project. The default branch is `main`.
- A short agent guide points at the kit rules. Rust checks are rustfmt, clippy, and cargo audit, with this repo's settings. The workboard records the first program as shipped.
- The trust note is privacy-first: no credential store in the app, and this version stays local except the confirmed network actions named there.

#### Changed

- The header has no Open, Fetch, or Push buttons. Those stay in the primary menu, and they stay hidden until a repository is open. The path button remains.
- **Close Repository** returns to the empty History page. The window stays. The path button shows the projects folder or **Select a repository**. Recents are unchanged.
- Fetch and Push refresh nothing by themselves. History, Changes, and Conflicts refresh from the local repository and the worktree, without opening a connection.
- **CLI-GUIDE** owns the GUI and CLI verbs. The landing README, the trust note, the manual page, and the concept note cite it instead of repeating it.
- The window shell and the programming source live in the source tree. The developer launch script is `run-dev.sh`.
- History rows use a quiet sidebar mix so they do not look selected. Architecture notes and Debian maps live under docs. The GNOME starter there is a copy-out, not the product.
- Commit rows use the view surface on the sidebar color, with a small gap and no boxed rules. The history title is start-aligned. Hide and show do not clear the selection.

#### Fixed

- The repository list sits under the path button and does not blank the window. Long rows shorten instead of wrapping one character per line.
- The preview no longer jumps when wrapped lines or the scrollbar change width. Replacement hunks share a row. Line numbers stay top-aligned, and the gutter has a real width.
- Before and After stay an even split, not a draggable bar. Turning **Line change only** on does not fail while a file is open. The headings match when **Open** is present.
- A file stays selected until you click inside History, not on the preview or the header. After Enter on a switcher, Down selects the first row. Refresh does not leave History while you are using it.
- The path-button pulse follows the button frame. **Ctrl+O** does not draw an accent ring on that button or its rows. Backspace in the comment deletes a selection instead of jumping to the subject.
- **Sign in** no longer quits when its dialog closes. Markdown Preview fills the pane, opens at the top, skips the first heading, and does not quit on a heading or file link.
- Inline code, fenced code, and tables keep their spacing and colors across theme and Preview/Source changes. Shell fences use the shell highlighter. A page color no longer covers those token colors.
- The Tools overlay does not dim the preview, take typing away, or add a shadow. Closing it after Split restores Split. Choosing Editor while it is open keeps Editor. Wrap stays on during the motion.
- While the terminal is focused, typing goes there and other shortcuts wait. Escape still hides the pane. Switching repositories restores the tabs. Closing the pane fills the preview.
- A tree click selects that row. A folder click expands or collapses it. The menu stays enabled, moves when you right-click another file, and opens outside the scroll so the list does not jump.
- **Refresh repositories** keeps private rows, including when a row has no clone address, and says when the GitHub App must be installed. One bad row does not drop the rest of the page.

#### Security

- After **Sign in with GitHub**, access and refresh tokens live in the desktop keyring for this app. **Fetch** and **Push** still use Git credentials and do not read that token.
