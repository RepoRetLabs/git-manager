# Changelog

All notable changes to Git Manager are recorded here.

Kit release history is **not** copied here. The adopted kit version lives in [kit/RULES.md](kit/RULES.md) (Kit baseline).

## Git Manager

### [Unreleased]

#### Fixed

- Clone progress keeps moving while the repository is resolved and checked out, and Cancel stops that checkout.
- **Sign in with GitHub** uses only the built-in OAuth App. A saved client ID cannot select the GitHub App, and an App token is not kept. Listing no longer asks you to install that App.

#### Changed

- The GSettings `github-client-id` key is gone. An older settings file's saved client ID is ignored. Sign out and sign in to get an OAuth App token.

### [0.7.5] - 2026-12-19

#### Fixed

- Close Repository releases Markdown from both sides of a comparison and returns unused memory to the system.
- Repeated repository opens no longer keep discarded Changes rows, stash rows, or Worklist copy buttons. Closing clears the hidden Changes lists.
- Closing a document releases its text. The zoom menu stays in place instead of being rebuilt on each close.
- Close Repository finishes when the editor has changes but no open file. The file selection is cleared, and closing the window no longer reports that no file is open.
- Opening several repositories keeps Git pack data within a fixed limit. Closing or switching drops that repository's search, and older untouched files leave memory while the open file stays.
- Leaving a file with no unsaved edits releases that file. A Markdown preview that is not on screen releases its preview, and the preview returns when that file is shown again.

#### Changed

- The package version is 0.7.5.

### [0.7.4] - 2026-12-19

#### Fixed

- Opening a file in another repository drops the previous worktree lock. Closing the editor drops that lock while a file or compare is still open. A replaced worktree directory still refuses the open.
- Close Repository drops that saved place and hides Recent changes. The list marks open sessions and can close one without closing the others.
- Switching to another repository still keeps the previous place. The repository stays in the list.

#### Changed

- The package version is 0.7.4.

### [0.7.3] - 2026-12-19

#### Added

- Clean… on the card menu deletes ignored files an archive would leave out. .git and .git-mgr stay.

#### Changed

- The title bar keeps Clean beside Local branches when the worktree matches the last commit. Copy summary places the path, branch, and that commit on the clipboard.
- The package version is 0.7.3.

### [0.7.2] - 2026-12-19

#### Changed

- The package version is 0.7.2.

#### Fixed

- A file the system cannot open reports that failure on the window toast.
- The header no longer has a Repository data button beside Tools.
- A notice is a toast on the window. The repository button no longer shows a notice queue.
- Leaving the window keeps the open file's undo, writes other undo first, and drops it only after the write. Off-screen preview text is dropped. An unfocused automatic archive waits another 2 minutes.
- An unfocused window stops reading repository status and stops polling a Tools shell. History keeps draining only while a page is loading.
- Returning to a repository shows the folders that were open, and those folders are read with the rest of the open, off the UI thread.
- Opening a repository paints the load bar before ignore rules, the stash list, and the file list are read, and that read finishes off the UI thread.
- Choosing another repository drops the previous repository's in-flight history page and waiting file refresh before the new open finishes.
- A clean file shows the bytes on disk while the window stays open, including each pane when two files are open. Unsaved typing stays. Collapsing a folder still watches an open file.
- Two open Editor panes save before the selection, the repository, or the window changes. A Preview pane does not write. A refused save stays on that pair and names the file.
- A dirty file keeps auto-save after an archive hold and after loading finishes. If the file changed on disk, Write or Reload; Cancel keeps your text.
- Opening a repository shows its name and the load bar at once. Branch listing and status finish in the background, and an older open does not replace the view or the file watches.
- The next panic writes its message and location to a local log and to the error stream. The log replaces the previous file and does not include file contents or credentials.

### [0.7.1] - 2026-12-13

#### Changed

- The package version is 0.7.1.

### [0.7.0] - 2026-12-13

#### Changed

- Repository search sits before New file and New folder on the Files row.
- Each file in the title-bar panel shows its icon. Choosing a path opens that file on GitHub with Show line changes on. A file that is also staged opens on Unstaged.
- The GitHub Before bar and Versions show removed lines in red. Added lines sit on After in green, just left of Edit or Close. A binary file shows no number.
- Show line changes keeps the two unchanged lines above and below each change. Other unchanged lines stay hidden.
- A folder, a mixed selection, and three or more files show size and text as two groups under the title. Properties shows lines, characters, and the longest line. Two files stay side by side.
- Nothing selected shows Repository data: size with .git, tracked size, and total size, then lines, characters, and the longest line. The header no longer opens that report over an open file.
- Repository search takes the current preview. A fresh search lists every file the census contains. Copy pastes that list as Markdown. Choosing a row previews that file. Open, double-click, and Enter leave the search and reveal the file in Files after the save succeeds. A refused save stays on the search.
- Repository data shows a load dialog after one second. From, To, and Deep search wait 750 ms after a key. Modified, a date range, and deep search narrow the list. From and To take a year, a month, or a day. An unfinished value adds no bound. A value that cannot be a date is marked and adds no bound.
- Repository search is a table. The header stays put while the rows scroll. Columns are Filename, one line figure, one size figure, and Modified. The line header reads Line length or Lines, and the size header reads Size or Characters. While Deep search has words, the line header reads Matches. Figures keep their full width. A narrow table scrolls sideways, and the filename takes the spare room. Copy keeps the full numbers. The path sits under the file name.
- Sort sits under the name and starts on Modified Date, newest first. Deep search sits under Sort, and From and To share the next row. The line row is Line length or Lines, and the size row is File size or Characters. Each number starts at 0, and zero adds no bound. Sort automatically is on. Choosing a kind sets Sort to that kind. A year, a month, or a day sets Sort to Modified Date. Clearing the last complete value restores the earlier sort. Deep search with words sets Sort to Matches. The switch sits beside Sort and on the General page under Repository search. Turning it off leaves the order where it is. A column title sets that order and turns the switch off. Reset returns Modified Date and leaves the switch. The four titles match the row text, sit on the left, and the sorted title shows an arrow. The search bar centers its contents and uses the file header's top and bottom padding.
- While Deep search has words, the stored line number stays and does not limit the list. The line header shows each file's match count, and files with none stay out. A File size or Characters minimum still applies. Clearing the field restores the line header. When the order is still Matches, it restores the earlier sort.
- Repository search copy names the repository path once. Each file name links from that root. The table matches the four visible columns. Limits lists each bound that is on, joined with and: line length > N, lines > N, file size ≥ N, and characters ≥ N. While Deep search is set, the limits line names Deep search and the typed words, then an active size or character minimum.
- Opening Repository search covers the file tree with the parameters. Filter files is the name, and that key updates the table at once. The tree stays whole underneath. The file bar fills the toolbar. The results half holds the title, the count, Copy as Markdown, and Close. The preview half holds Open. Closing restores the preview and filters the tree with that text.
- The table and the preview share the search column, with a divider between them. Under 78rem the active side takes two thirds, and the default window does this. At 78rem and above the split stays even. Copy and Close sit on that divider, and Open sits on the right edge of the preview side. The buttons slide with the divider. Switching sides slides the two halves, and the list and the preview lay out once when the slide ends. An even half leaves the bar where it is. Choosing a row widens the preview at once. Scrolling a side widens that side at once. The pointer resting on a side widens it after 100 ms, and leaving the side cancels the wait. A selection keeps its side for 2 seconds. A pointer that has not moved does not change the side. Rest and scroll stay still while Select to preview is showing. The keyboard or a selection change widens the list. When the list is the narrow side, the file and the path take the whole row. The other columns return when the list is wide or the split is even. Source text is inset like Files, and a markdown file sits in the same 46rem column. A markdown file renders as the application preview. Any other text file is syntax-colored up to the same character limit as the editor. Deep search marks its words in the source preview and the rendered markdown page. The markdown mark uses the same search yellow as the source preview. Deep search shows Clear while it has text. Quotes keep a phrase together. Images and PDFs stay in the media view. A binary file reads that it is not shown as text. Repository data stays centered while Repository search sits at the bottom. A non-markdown preview shows line numbers, and Open continues at the same file line after the editor wraps. Each result row shows the Files file-type icon.
- While the count is empty, the table waits. The count fills the rows when it arrives. The parameter cover is opaque.
- Repository search closes Tools, gives the document the full width, and restores the mode, the slide, and the wide-room close when it leaves. A wide room leaves Tools up. Shrinking out of that room closes Tools and keeps the saved state. F4 and Ctrl+] do nothing unless the room is wide.
- Alt+Left closes Repository search. Escape on Filter files clears the text, and closes the search when the text is already empty. Escape returns focus to the results list and makes that list wide in the compact split. A second Escape closes Repository search. A second click returns to the list and leaves the search open.
- Repository search stays out of the preview until it opens. The table fills after the preview switches, and the Files list returns after search leaves. Opening it keeps the Files rows already on screen, and scrolling the list keeps those rows too.

#### Fixed

- Repository search keeps the rows already on screen while the list scrolls, and rewrites only a row that enters the window. Each source line that is still inside the current window stays, and one preview is prepared at a time. A source file past the editor character limit stays plain.
- Opening a repository leaves the window at its opening height.
- Opening a changed file counts the same added and removed lines as its summary. A long file no longer counts every line.
- The title-bar total, All changes, the preview, and Copy leave out `.git-mgr`. Unstaged and Staged still count `.git-mgr/data`.
- The toolbar total updates after the review panel is filled.

### [0.6.6] - 2026-12-07

#### Changed

- Beside **Local branches**, one monospace total counts the worktree against the last commit. It matches that button's height, stays unfilled until hover, and hides when nothing changed.
- Choosing the total opens one panel. **Last commit:** and the date open **History** on that commit. The short id copies the full commit id. **All changes** lists each file once, newest first.
- Choosing a path opens that file on **Files**. **All changes** fills the preview, one file after another. A heading can hide that file's lines. **Copy** pastes the same full diff. Conflicts stay out.
- Each **Unstaged** or **Staged** file shows added and removed lines, green **+** and red **−**, lined up on the right. Unstaged is against the staged copy. Staged is against the last commit.
- A long **Unstaged**, **Staged**, or **Conflicts** list keeps every file and draws only the rows on screen. Stage all, commit, the counts, and keyboard movement still include every file.
- **Sign in with GitHub** requests repository access. After Sign out and Sign in, Push can use that account on repositories it can write, including one owned by someone else.
- **Repository Center** groups signed-in GitHub repositories by owner. The signed-in account is first. Other owners follow by name. A linked clone stays under **Clone from GitHub**.

#### Fixed

- Switching to **GitHub** leaves the changes list where it was. A row does not jump up under **Repository Management**.
- The developer launch keeps the shipped OAuth App client ID. **Sign in with GitHub** from that launch uses the OAuth App.
- A repository the signed-in account can push is no longer kept as a linked clone. Refresh, Sign in, or opening Repository Management drops that private record and allows commits and Push.

### [0.6.5] - 2026-12-06

#### Changed

- A linked clone's **Archive & Close** packs the same non-ignored files as **Archive locally**, then closes. An ordinary repository still asks for a commit first.
- Registered clone source updates run on one click. Known-current clones show disabled **Up to date**. An already-current fetch leaves local edits untouched.
- Linked clones are editable source-managed copies: commits and Push refuse until Detach; detached clones stop source updates. Restore Link confirms and refuses independent history or tracked edits.
- **Update from source** restores source-owned paths without merging, committing, or pushing. Files absent from the source stay Local only, including after an upstream deletion.
- Source replacement keeps old history and recovery data before it changes files. An incomplete update blocks conflicting operations.
- Files marks absent-source files green with a Local only icon and no change dot. A folder stays unmarked when its only changes are local-only.
- Same-fetch and anonymous GitHub branch OIDs must agree and revalidate before replacement. Missing/mismatched evidence refuses linked updates; ordinary Pull is unchanged.
- The Git fetch adapter rejects off-site redirects but permits same-host redirects; TLS stays Git-configured. The separate API OID check verifies the target commit, not the endpoint.
- A nonblocking app lock guards sync and worktree writes. Automatic repair remains unavailable.
- Files editor buffers hold a cooperative worktree lock. Source replacement closes saved buffers and refuses unsaved buffers; arbitrary automatic repair remains unavailable.
- Conflict Result previews also hold that lock even when hidden, preserving the possibility of unsaved text; source replacement refuses until retained comparisons are closed.
- Files edits, trash, restore, and repository app-data writes share one operation lock. Refused undo keeps its batch. Repair stays unavailable.
- Terminal activity no longer triggers completion alerts or sounds. An opt-in sound is available for successful app-initiated clones and archives.

#### Fixed

- A linked clone's repository list and **Repository Center** stay on the clean status icon when the only changes are Local only files. A source-file edit still shows uncommitted changes.
- Restoring an archived linked clone keeps **Update from source** available. The private clone directory is sealed so the source check is not refused.
- A linked clone keeps **Repository Management** open on the GitHub tab, including when local-only files are present. Conflicts still show the conflict list.
- A finished **Update from source** shows disabled **Up to date** immediately, including when the file list was already clean.
- A linked clone's GitHub tab no longer lists added or edited files as commit items. The composer, Commit, and the uncommitted mark stay off.
- The repository list no longer spins a repository icon because a terminal session is open or a command is running in it.
- Linked source updates report GitHub rate limits and connection failures in a readable dialog. An unverified replacement stays refused.
- Development builds no longer compile obsolete clone-divergence/Push-tooltip and single-item trash wrappers; already-fetched Pull regression helpers are test-only.
- Linked source updates no longer require or write Git author Name/Email; ordinary Pull retains its identity check.
- Linked clones can check for source commits while signed out from Repository Management or Repository Center.
- Divergence review no longer treats a legacy icon README with added content as generated based on its banner alone.
- Divergence review warns when index flags can hide tracked edits.
- Divergence review warns about line-ending conversion, changed filters and attributes, symlinks, submodules, and unsupported indexes. Repair stays unavailable.
- Divergence review refuses an index whose SHA-1 checksum is invalid or absent.
- Divergence review checks tracked file bytes against the index even when Git's cached status misses an edit.
- Divergence review rejects missing or corrupt target file objects within its bounded checkout preview.
- Unfinished-journal guidance can compare tracked files to the index without authorizing recovery or deletion.
- A safely inspectable v2 recovery marker also reports its saved original state and backup ref without authorizing recovery.
- Opening a repository or changing its icon no longer overwrites an existing icon README or recreates a tracked deletion.
- The documented Debian package build script is executable again.
- Opening or starting a public clone no longer deletes an existing clone-staging folder.
- A failed clone no longer deletes a destination created by another process during startup.
- Linked-divergence review no longer identifies legacy clone metadata with duplicate JSON fields as app-generated.
- Linked-divergence review now identifies Git linked worktrees where its backup ref is unavailable.
- Pull reports late checkout and clone-state failures and retains a private copy of the original staged index if restoration or the Pull operation fails.
- An untracked, app-generated icon README no longer appears in Git Manager's staging list.
- Opening a second file preserves the first Markdown preview's scroll while the preview is still being built.
- Reloading a source file no longer mistakes a partially measured document for a shorter file and loses its scroll position.
- Source reloads preserve scroll through intermediate GTK layout changes without overriding subsequent editor navigation.
- Closing an editor while a newly opened source file is settling no longer re-enters GTK's scroll cleanup.
- Preview layout cleanup no longer repeatedly tries to reveal independently hidden widgets.
- Closing an editor no longer lets its Link Helper scroll callback reposition a detached popup.
- Closing Repository Center cancels its pending keyboard action instead of running it afterward.
- The Debian package installs when GtkSourceView already ships the same icon.
- Icons in the app come from the set shipped with Git Manager. Names that set omits still use the system theme.

### [0.6.0] - 2026-10-28

#### Added

- Double-clicking a file asks, then opens it in the OS default application. A binary preview has Open in the same button shape. An executable, desktop entry, shebang, or ELF program stays in the app.

#### Changed

- Architecture law: native UI per OS. GTK 4 is the shipped Linux host. Core, host, and payload are named in `kit/rules/architecture.md`. The live board uses the repo-kit column shape and stays at `docs/WORKBOARD.md`.
- packaging for Debian 13 now lives at packaging/linux/debian/deb13/.
- A developer launch uses its own window title, so an installed copy can stay open. Settings stay on the installed schema.
- The Link Helper uses the same padding as the other menus. Markdown Map and file search show a button face.
- The Text helper menu includes Inline code and a scrollable Code block submenu with language templates.
- Insert stays quiet until both Link Helper fields are filled.
- A bar on an existing text link fills both fields and replaces that link. Picture links stay unchanged.
- The Link Helper opens above or below the caret. Markdown Map grows and shrinks with the Tool pane spring.
- Markdown text and the Markdown GTK views share `src/markdown/<noun>.rs`.

#### Fixed

- Switching repositories leaves the keyboard in the preview or the file list when Tools did not have it.
- Switching to another repository and coming back keeps each file's scroll in a side-by-side view.
- Switching to another repository and coming back keeps a two-file selection and the side-by-side view.
- While the Tools terminal has the keyboard, Ctrl+Shift+] still resizes the pane and Ctrl+= still switches the session.
- A too-large picture asks before it opens in another application. A preview does not follow a dangling link. A desktop entry is held even under another name.
- On a wide window, Tools stays one third of the file area when no file is selected.
- Files rows have a 2px gap above the selection, and one empty row under the last file.
- Dragging a file near the top or bottom of the Files list keeps scrolling, and moves faster at the edge.
- Copy and Ctrl+C copy every selected file. A right-click on a file that is not selected copies that file.
- Paste accepts a copy from GNOME Files, including several files and folders. A later outside copy replaces an earlier copy made in the app. A cut from outside stays put.
- Delete moves Files to the trash when that works. Ctrl+Z puts that delete back even while a document is open. The next Ctrl+Z undoes the document.
- Hovering a Files row shows a light gray background.
- A folder shows the change color and dot when a file inside it has uncommitted changes, including a collapsed folder.
- Two files: the second file slides in from the right and leaves through that edge. Changing one slot stays in place. Non-Markdown and Markdown Editor sides can be typed in.
- Ctrl+click on a preview link is read on press. One open file opens the second pane. A left-pane link opens on the right, and a right-pane link opens on the left.
- Opening a second file keeps that file's scroller, preview, and caret, and does not read it again. The first return paints the preview. Closing the pair puts it back.
- From Markdown Split, the preview half stays put while the second file slides into the editor column. Replacing the other file leaves the first scroll. Replacing the first file starts at the top.
- After 1 and 2 exchange, a Markdown link stays on the column that shows that file. The address comes from the file on screen.
- The Markdown preview shows an in-repository picture even when its relative target climbs, and scrolls the natural picture height. A path that leaves the repository stays refused.
- Undo, Redo, and the markdown helper sit in the editor half from the first frame, and narrow columns collapse into More. Helper menus open on hover, including inside More.
- While the editor scrolls, the Link Helper stays inside the editor and rides the edge it meets, then returns beside the caret.
- Choosing a heading closes Markdown Map with the same ease as the other menus.
- Markdown Map closes without a jump at the end. The frame around the heading list shrinks away.
- The grab handle moves the placement bar. The heading list stays inside the map frame.
- Print uses the print icon. Bullet and task list use the round-bullet and checklist icons. The grab handle uses the six-dot grip. Icon files live only under `data/icons/Adwaita/`.
- Closing the Link Helper, or Insert, returns the blinking caret to the editor.
- A link in the editor source stays text. Link clicks stay in the preview.
- The markdown helper hides with Undo and Redo when Tools covers the editor, and comes back when that view returns.
- A narrow Editor column moves the right-hand markdown helper buttons under More. The count uses each button's measured width and reserves the open width of Preview | Split | Editor, so hovering that control has room to slide out and does not collapse the helper. More lays those buttons in a row.
- Viewer + Editor keeps the markdown helper centered on the Editor column. Resizing the window moves that center with the column.
- A picture dropped on the markdown editor inserts an image at the pointer. The path is one the preview opens, and a machine path is not written.
- Showing YAML frontmatter again slides the block open and packs the text between the two rules. A hidden block leaves no gap above the first heading, and the source `---` block stays.
- Dropping a file on the markdown editor inserts the link at the pointer, not at the last caret.
- A Files row is selected on button release, and only when that gesture was not a drag. A drag keeps the rows already selected.
- Typing in Markdown Split keeps the editor and the preview on the line being typed. Heading sync returns after typing stops, or when you scroll.
- History keeps an open commit on screen while you scroll its file list. A long list no longer jumps past that commit, and the open row is not measured before it has a real width.

#### Added

- Version-control, AI, computer-diagnostics, and public-share marks join the installed icon set.
- A test-only import fence checks `src/git/`, `src/pack/`, and the markdown IR leaves for GTK, Adwaita, SourceView, VTE, libsecret, and gio settings or trash.
- A right-click on a misspelled word lists dictionary suggestions and can ignore that word in the buffer. The Tools terminal stays unchecked.
- Ctrl+click opens a Markdown link in the other file. One open file opens the second half. A plain click stays here. A heading scrolls that half. A website still asks first, and a folder expands.
- Editable text underlines misspellings from the operating-system dictionary. The file editor, commit fields, About, clone URLs, and the conflict result use it. No dictionary leaves editing plain.
- Preferences can auto-hide YAML frontmatter when a markdown preview opens. The preview control (`YAML - Frontmatter` and `Hide - Frontmatter`) slides that block open or closed.
- A click on a Markdown preview task checkbox writes the source. An open box becomes checked, and a checked box becomes open, as one undo step.
- The Markdown header helper Picture button inserts a relative image in one undo step. A selection is the alt text. An SVG is inserted only when the preview jail accepts it.
- The Editor header centers Italic, Bold, lists, a table grid, Picture, and Link in the free space. A narrow header puts the rest under a vertical ellipsis.
- Ctrl+P opens Print Preview for the on-screen text or Markdown file. Save as PDF uses one visible Helvetica and Courier layer, vector boxes, and compressed pages. The preview keeps its theme.
- A Markdown heading or a Files drop can insert a link, and a click shows the full target before anything opens.
- A Markdown right-click does not offer italic or bold. Those stay on the Editor header and on Ctrl+I and Ctrl+B. Lists and the table stay on that header.
- Enter continues a Markdown list or drops an empty item one level. Tab nests a bullet, task, or number by two spaces, and otherwise inserts two spaces. The Tools terminal still receives Tab.
- Markdown preview shows task checkboxes, footnotes, and the five alert titles, and nests a two-space list under a wide number.
- Image and PDF preview adds Actual size beside Fit and Fill.

#### Changed

- Markdown path checks and the YAML front-matter split now sit beside the parser.
- The Editor header Picture button opens Insert Blank or Browse. Blank writes ![image](path). Browse is the existing picture chooser.
- The Editor header Link button opens Insert Blank or a helper at the caret. Blank writes [link](path). A heading fills both fields, and a file fills only the address.
- Markdown preview headings use the catalog sizes in light and dark mode.
- Print is in the main menu. It is not on the Editor header helper.
- The Markdown editor header centers its helper in the free space. The caret bar is gone. A button that cannot run stays visible and gray.
- Ctrl+I sets italic and Ctrl+B sets bold with asterisks, as one undo step.
- Ctrl+M opens the Markdown Map and Ctrl+E opens the Edited-files List. Versions uses those chords for the commit message and the commit list.
- Restoring Tools after Maximize shows the whole markdown preview again, including the part below the screen and its syntax.
- Restoring Tools after Maximize keeps the frontmatter rule directly under its text.
- Maximize hides the file header, including Worklist and the pin, once the document column is thinner than the header margins.
- Switching a file to or from markdown keeps Preview and Split available.
- While the window is resizing, Tools keeps its share of the width and the visible preview follows. The rest of a large document fills in after the size stops.
- With two files side by side, double-click 1 or 2 to exchange the documents. The numbers stay put, and each file keeps its scroll and edits.
- Double-click 1 or 2 also exchanges those files while Tools is open. On a narrower window the tucked file keeps a dimmer selection color.
- On a wide window, every open file keeps Tools at one third. A Worklist pick keeps that file's name on the dropdown. Before/After keeps Tools at one 46rem column.
- At 100%, and at any other size where each image pixel lands on whole screen pixels, the picture stays sharp.

- Files Paste saves a PNG or JPEG screenshot from the clipboard as `Screenshot.png` or `Screenshot.jpg` in the paste folder.
- Ctrl+C in a Markdown preview copies the selected source, including its markers.
- Back and Forward stay inactive until that document has somewhere to go. Selecting text in a Markdown preview copies the original source, including its markers.
- The document right-click menu stays the usual text menu, with Back and Forward added. Markdown preview shows that same menu, with Paste and the other edit commands inactive.
- Back and Forward are added to the document's existing right-click menu. Cut, copy, paste, and the other original items stay.
- Back and Forward are on the document right-click menu and on Alt+Left / Alt+Right, for one file or either of two files, including the editor. Rust keywords and the other missing base styles are colored.
- With two files open, both files are syntax colored, including the right-hand file. Changing one file does not read the other again. Mouse Back and Forward work on either document, including the editor.
- With two files open, a Markdown link opens in the half that was clicked. Replacing one file from its Worklist leaves the other file's place and syntax coloring.
- On a narrower window, file 2's number and name stay in the right half while that file tucks. They do not cross onto file 1's toolbar.
- On a wide window, opening Tools with two files eases both files and Tools to equal thirds in one motion. The sidebar width does not change during that ease.
- On a narrower window, opening Tools with two files slides the right file under the left. The left file keeps its width and the shared header stays. Closing Tools brings the right file back.
- A two-file open arms the spring before syntax highlighting and before either Markdown preview is built.
- An animated Tools open does not drop the two-file view on the starting frame.

### [0.5.0] - 2026-10-19

#### Added

- Two files open side by side, marked 1 and 2 in the pane and in Files. They share one header split into the two names. Each name opens that file's Worklist. Viewer and Editor are one control.
- Pin and Copy path stay on the Worklist for each of the two open files.
- A Worklist row can open beside the file you already have open. Files shows both and clears a filter that was hiding them.
- On a wide window, Tools can open as its own column beside Markdown Split and Before and After. Preferences adds a switch to open Tools when the window is wide enough.
- Closing or quitting saves unsaved edits first, with no extra prompt. One dialog lists a failed save or a running Tools task before the window closes.
- A failed save is logged with the path and the error, never the file contents. If the repository log cannot be written, the same note goes to the user state folder.
- Preferences has a list of paths ignored in every repository. It applies to file lists, Sync tracking, and archives, and it is not written into Git.
- Close Repository sits under Open Repository. A finished task widens the path button with the repository, command, and duration, then collapses. Preferences can turn system notifications off.
- Clone from GitHub opens from Repository Center, the sidebar, and Ctrl+D, and clones a public repository into the projects folder. Clones wait in one queue.
- A cloned repository shows its About text, stars, and source link, and offers Pull while signed out. Detach makes it local and still blocks a push to the original source. Restore Link puts it back.
- When a pull overlaps staged app data, you can keep yours, take GitHub's, or open the overlap in the editor.
- Repository Center adds Refresh, a Clone button that shows batch progress, and Fix sign-in when the GitHub session needs renewal.
- A remote image in Markdown shows a placeholder and is not loaded. A file that is not text or a known preview shows a short page.
- The image and PDF viewer shows zoom as a percent menu, including fit width, fit page, and preset sizes. Double-click toggles fit, and the usual zoom keys still work.
- A PDF header control sets the automatic size, from fit width or fit page down to a cap you choose. Reset returns to actual size. Versions stays visible and does nothing on a PDF.
- Opening an ignore file shows Sync tracking. It lists files that would stop or start being tracked, and a second click stops the compare. Apply skips the app folder.
- Type to search Repository Center, including archived repositories. A repository already on this computer has Open, View README, Archive and Close, and Show in Files.
- An archived repository with no folder here has Restore. Archived rows show each repository's icon.
- Delete Repository moves the folder to the trash and does not change GitHub. You can archive and close it first. The confirm says why it asks for the name.
- When a repository needs both a pull and a push, its button reads Pull & Push. One click pulls, then pushes, and the tooltip says how many commits go each way.
- Each repository's archive icon has its own auto-update choice. It follows Preferences until you change it for that repository.

#### Changed

- On a wide window, two open files stay beside Tools in three equal columns. On a narrower window the right file slides under the left, as Markdown Split slides the Editor under the Preview.
- While Tools hides the right file, that Files row stays selected and its background fades. The name and number stay full color. Closing Tools brings the file back once the left edit is saved.
- Open files keep their current line wrap while Tools, the compare motion, or a resize is moving, and reflow once when that motion stops.
- Opening a large file shows the first slice immediately. The rest, and a Markdown preview, arrive when the open motion finishes.
- Each duo half's number matches the Versions circle. The name stays with its menu mark, and Viewer and Editor sit on the right of that half. Maximizing places that bar again after the split resizes.
- The two-file bar uses the same split line as the two panes. Each half is inset only at that split, so the number and the far mode control are not inset twice.
- A folder, a mixed selection, and three or more files share one summary of file count, folder count, and size. The icon stays while that count loads. Two files still open side by side.
- The folder arrow only expands or collapses. One click selects the folder. A double-click expands it. Right on a folder expands it only when it is collapsed, and the selection does not change.
- The summary counts are one line under the title, and that line keeps its place while the count loads.
- A repository notice is one line. The rest stays on the tooltip, and a taller card opens only for an action such as Undo. Main-window notices sit on the repository button.
- Preferences notices stay on the Preferences dialog.
- If GitHub does not answer within a few seconds, Pull on a cloned repository still goes ahead.
- A second action on a busy repository is refused by name.
- The repository button keeps its usual shape. Fully round ends appear only while a finished task widens it, and the launch border pulses until that notice closes.
- Files auto-save waits a second and a half after the last edit.
- A behaviour fix needs a test that fails without the fix and passes with it. The adopted kit baseline is 2.15.0.
- Pull on a cloned repository refreshes About text and stars, then brings source commits onto the branch. The app record stays its own commit, and a local project commit is replayed on top.
- A linked clone cannot push to any remote until it is detached. Pull from the push pause runs in the background, like the Pull button.
- Reading and writing an archive is updated so three published archive advisories no longer apply.
- Ctrl+O opens the repository list. Ctrl+Shift+O opens Repository Center. The menu, tooltip, and shortcuts window show those keys.
- Push on a repository card, Enter, and Ctrl+Shift+P push right away. There is no second confirm. A repository that needs a pull first still pulls first, and the button names the step.
- Archives no longer update on their own unless you turn that on in Preferences or for one repository. A choice you already saved is kept. The first archive reads Archive locally, then Update Archive.
- Pull, Push, and Archive can run without opening the repository. Resolve conflicts, Stage, and Create & Push open it first. Another repository stays usable while one is busy.
- Create & Push stays in Repository Center and does not appear for a repository that already has a remote. Open to Commit opens the GitHub tab with nothing staged.
- In Repository Center, Enter opens the highlighted repository, or clones one that is only on GitHub. Ctrl+Enter runs the card's button.
- The card's archive actions live on the archive icon. The main menu keeps Archived Repositories and Export Repository. Auto-update is its own checkbox.
- Ignored files dim from the repository ignore rules, the global ignore file, and exclude. Folders that still contain tracked files stay normal. Moving the global ignore file keeps that watch.
- Sync tracking uses the accent colour while files would stop or start tracking, and the hint says how many. Apply or a matching plan clears it.
- Image and PDF preview stay in the app. An SVG with a script, or a picture that points at another file, is left out.
- A Markdown link outside this repository shows the address and waits for Open. Script and file links can be copied and do not open.
- PDFs open fitted and centered, stay sharp after you stop zooming, and refit after leaving fullscreen. Switching PDFs cancels a draw that is still in progress.
- Zoom steps run from the smallest preset to the largest. On a touchscreen, double-tap steps in and returns to fit at the top of that range.
- Right-click a non-empty folder for Expand and Collapse. Expand opens that folder and the folders inside it. Collapse closes that folder and everything under it.
- Files watches the folders you have open, so a large repository stays responsive and an open folder updates right away.
- In Archived Repositories, Restore shows progress and then becomes Open. Escape returns to Repository Center. Arrows move the list, and Enter restores or opens the selected archive.

#### Fixed

- An early keystroke or save no longer writes only the first slice of a large file. The file stays read-only until it has fully loaded, and its undo history is kept.
- Right-clicking a file or folder opens its menu without changing the selection or the open page. The clicked row is marked while the menu is open, and that mark clears when the menu closes.
- Dragging a file or folder moves it. Holding Control copies it. Escape is the only way to cancel mid-drag. A drop on the item's parent, itself, or a path inside it is refused.
- Dragging a folder does not expand it on press. A click that never becomes a drag still expands on release.
- The Files filter searches in the background, so typing stays responsive. Deleting a selected file stops its preview and clears the selection.
- A new Tools tab is selected and focused right away. A source file still scrolls while Tools is open, and an outside save keeps that scroll when it still fits.
- Enter confirms Save anyway, Push, Pull, Restore, and Commit. Other confirm dialogs stay on Cancel. Tab or the arrow keys can reach the other button, and dialog text is not selected when it opens.
- During an open merge, Pull keeps that merge when the app folder still has uncommitted changes, including a resolved file that is not committed yet. A conflict in that folder shows in the resolver.
- Enter in the clone confirm and the Clone & Archive confirm starts the clone. The clone field lines up with its placeholder and closes when the clone starts.
- The open Worklist floats over Tools and over Versions, and those header buttons return when the list closes. Enter during the open animation opens the highlighted file.
- Worklist shows a clear-all control, a copy-path control on the row under the pointer, and shortened long paths with the full path on the tooltip. It stays below the Open Repository list.
- F2 on Files focuses the name and leaves a file's extension unselected. Coming back leaves the caret where you put it.
- Clicking empty space on Repository Management names the local changes. A clean tree stays on no local changes. Switching to Changes no longer keeps a History empty-page hint.
- Release builds read installed settings, including a macOS app bundle, and leave schema compilation to the package.
- A short Sync tracking compare stays on Sync tracking. Comparing shows only when the compare takes longer. Stopping it and starting again cancels the walk already running.
- Sync tracking takes the index lock before Apply and does nothing on Undo when the index is locked, changed, or belongs to another repository. A file you stop tracking still shows as untracked.
- Closing Sync tracking frees the review and both file lists. The PDF link dialog opens with Copy focused, and closing the page frees that review.
- A Markdown picture whose header is over the size limit is left out before it is decoded. Opening a link review no longer leaves the address selected.
- Click-drag panning works on images again. Scrolling right after a PDF zoom no longer jumps back. A PDF that cannot be read says the file is binary.
- Looking up an extra ignore file no longer pauses the window. A linked worktree follows the ignore-case rules of the shared Git config.
- Repository logos on archived rows and the Repository Center preview are no longer dimmed. Search accepts accented letters. An older settings file keeps sign-in and the projects folder.
- Open to Commit, Pull, and Push on a repository that is not open use that repository. The card updates when they finish.
- Create & Push, Resolve, and Stage finish after you answer an unsaved-edit prompt.
- While one repository is syncing, being created, or being archived, the others no longer show as busy.
- The repository kind is centered on the card, with the archive icon beside it. The bottom of the card reads Open Link for GitHub and the local folder, and a link that does not apply is dimmed.
- Local Folder opens the repository folder in your file manager. An existing archive also updates shortly after a commit, and a message names the repository when that update finishes or fails.
- Less space under the header. The About box is a fixed size. The shortcuts window notes that Ctrl+O also opens the selected repository in Repository Center.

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
- When that task finishes elsewhere, a notification, a path-button notice, and the completion sound still fire.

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
