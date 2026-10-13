---
title: "Git Manager — Active Workboard"
description: Owns the live multi-phase workboard (open it to start or advance a program). Product vision stays in PLAN-CONCEPT; shipped contracts stay on L4 owners.
version: "1.508.0"
status: current
audience:
  - ai-agents
  - developers
doc_type: other
related:
  - ../kit/rules/workboard.md
  - ../kit/rules/files.md
  - ../SECURITY.md
  - ../CHANGELOG.md
  - ../kit/RULES.md
  - ../CLI-GUIDE.md
last_updated: "2026-10-12"
---

# Workboard

**Updated:** 2026-10-12  
**Primary program:** preview-registry  
**Optional annex:** none  
**Rules:** [kit/rules/workboard.md](../kit/rules/workboard.md) · [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) (architecture) · [docs/plan/archive](./plan/archive/) (history)

| Status | Meaning |
|--------|---------|
| `open` | Not started |
| `active` | Current phase (prefer exactly one) |
| `blocked` | Waiting on user / decision |
| `done` | Shipped + verified + L4/CHANGELOG as required |
| `cancelled` | Explicitly dropped |
| `deferred` | Parked |

---

## Active program

**preview-registry.** Steps 1 through 8 are done. Text and Markdown are read-only rows. The editor keeps editing, undo, and scroll. A remote image shows a placeholder and is not loaded. A local image stays inside the repository. A file nothing else matches shows the binary page. Step 9, later preview types, stays parked.

**Next:** BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work. FP-D is done. Step 9 stays parked.

### Phase 8 plan

Shaine approved this order. The living list stays [bugs.md](./research/bugs.md).

| Order | Work |
|-------|------|
| 1 | BUG-8. The two focus-area lists and the two text-field checks fold in (C1, C2) |
| 2 | BUG-6. The menu key handler that steals dialog keys folds in (C3) |
| 3 | BUG-7 |
| 4 | FP-A. Editor empty-state, binary message, and page setting (A2, B1, A5) |
| 5 | FP-B. Files and History empty copy, and tab-switch helpers (A3, A4, D1). Done |
| 6 | FP-C. Dialog starting focus (C4). Optional |
| 7 | FP-D. Markdown images (B2) and direct screen switches (D2, D2b). Done |
| parked | Files choosing media or binary themselves (B3), and the cached-status note (E1). A1 is already covered by B4c |
| after | BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work |

### Phases — preview-registry

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| PR1 | One place that opens URIs and files | `done` | `55ab1142` | Scheme, jail, and SVG checks live in safety.rs and stay available from media.rs. Markdown still opens a link directly. GitHub and Files launchers stay where they are |
| PR1-fix | Drop unused link and path openers | `done` | `df2c4260` | Unused link and path openers are gone. The source scan also flags more system openers. Preview still opens the same way |
| PR2 | Markdown links use the link review | `done` | `b1bbcf39` | A Markdown link outside the repository shows the address and waits for Open. Script and file links can be copied and do not open. A link inside the repository still opens here |
| PR3 | Shared background job for Sync tracking | `done` | `89e95254` | The compare and the quiet check are two keyed jobs. Starting one again cancels the older run of that job, and a late result is ignored |
| PR4 | One host for Files, History, and Markdown | `done` | `304563df` | Raster, SVG, PDF, and read-only Markdown register in one table. A header that names a different kind is not decoded as the extension. The editor still owns editing, undo, and scroll |
| PR5 | Raster images preview off the window | `done` | `3754b0cf` | Pixels decode on a background job. Switching files cancels the older decode. A file past the cap says it is too large and can be opened outside the app |
| PR5-fix | Free a closed raster preview during decode | `done` | `c0271777` | Closing the preview frees it before the decode finishes. A late result paints only for the current file. Switching files cancels the older decode |
| PR6 | SVG pictures preview off the window | `done` | `01d4ce29` | External references are refused before parse and are not fetched. The long edge stays within 4096 pixels. Closing the preview frees it while that raster is still running |
| PR7a | PDF state lives with the PDF previewer | `done` | `80cd1e2e` | The sharp worker, the measure, and link review move with that state. The worker body is unchanged. Fit, Fill, and the zoom chrome stay on the media page. A corrupt PDF still falls back to the binary page. A link still opens only after the review |
| PR7b | PDF draws run on the job runner | `done` | `df16f4f6` | Each draw is a keyed job. The generation is the zoom. A newer zoom drops the older draw, and switching files cancels it. Page size and link reads stay on their own key. Fit, Fill, and the zoom chrome stay on the media page |
| PR8 | Text and Markdown previewers, and a binary fallback | `done` | `3e9f58b7` | Text and Markdown are read-only. The editor keeps editing, undo, and scroll. A remote image shows a placeholder and is not loaded. A local image stays inside the repository. A file nothing else matches shows the binary page |
| PR9 | Later preview types | `deferred` | — | CSV grids, Office, notebooks, zip and 7z, and video stay parked. They register the same way when a program starts them |

### Shipped program — gitignore-sync-v1

**gitignore-sync-v1.** One check compares the index with ignore rules before anything is written. Shipped.

### Phases — gitignore-sync-v1

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| B1s-a | Compare the index with ignore rules | `done` | `ee38d92` | Lists tracked files a rule covers and untracked files it leaves out. Nothing is written |
| B1s-b | Preview button, worker, and index write | `done` | `6f46c54` | A .gitignore preview compares on a worker. Apply and undo write the index. A lock writes nothing |
| B1s-c | Review dialog, warnings, and Undo | `done` | `aa5e280` | Stop tracking starts checked. Start tracking starts unchecked. Undo puts the index back |
| P42a | Apply refuses the app folder, and Undo checks the index | `done` | `5b6b033` | Apply writes nothing for .git-mgr. Undo writes nothing if the index changed after Apply |
| P42b | Measure PDF page sizes off the window and keep deeper folders open | `done` | `1b953b7` | Opening a PDF measures each page size on the worker. Expand keeps a folder already opened further down. The PDF fit test stays off X11 unless asked |
| P43 | Keep the Changes list live without refocus | `done` | `0fc66d2` | Edits in a closed folder show in Changes within a few seconds, even in the background. The list stays put when nothing changed. A minimised or hidden window pauses that check |
| P42b-fix | Measure every PDF page in one worker job | `done` | `ada3520` | Opening a PDF asks once for the page count and every page size. The window does not parse the file while it opens |
| P42c | Make tracking undo lock-safe | `done` | `636bc1dd` | Undo takes the index lock and writes nothing if that lock is held, the index changed, or the repository is different |
| P9 | Correct stale guides and drop unused branch helpers | `done` | `cefefd6b` | Ctrl+O opens the repository list. PDF pages are drawn one at a time. The idle button reads All commits Pushed. Unused branch helpers are gone in `c88db4af` |
| P44 | Cap PDF fit width at 100% | `done` | `233a78b3` | Fit-to-width now stops at 100% in large windows. A narrow window still fits the page width |
| P45 | Refit PDF pages right after a resize | `done` | `6f26e383` | PDF pages refit right away after leaving fullscreen |
| P43-fix | Steady live refresh and an open diff | `done` | `375ec5c0` | Editing a file that is already modified refreshes the open diff. A status read already running is left to finish, and its result is dropped |
| P42b-fix2 | Show the binary message for a corrupt PDF | `done` | `1f47be19` | A corrupt PDF says the file is binary and is not shown as text |
| P42c-fix | Lock before apply and keep index extensions | `done` | `ad87530c` | Apply takes the index lock first and checks the stamp again while that lock is held. TREE and REUC stay on Apply and Undo |
| P43-fix2 | Skip live refresh without a window manager | `done` | `d77587ff` | The live refresh test skips when X11 has no window manager. Changed, added, and new file times are read off the window |
| P46 | PDF settings gear and default zoom | `done` | `dffa317a` | A header gear sets the automatic size. Versions stays visible and does nothing on a PDF |
| P42c-fix2 | Drop stale untracked and fsmonitor extensions | `done` | `8e247445` | Untracked-cache and fsmonitor extensions are dropped on Apply and Undo. TREE and REUC stay. A stopped file still shows as untracked. A split index is left unchanged |
| P43-fix3 | Gate the X11 window-manager probe | `done` | `06934b41` | The live-refresh probe links libX11 only on Unix other than macOS. Windows and macOS return false |
| P46-tidy | Tidy the PDF settings gear | `done` | `ef6b0b92` | The gear icon ships with the app. Ctrl+Shift+V does nothing while a PDF is open. A file in a subfolder still shows as untracked |
| P47a | Put Sync tracking beside Versions | `done` | `7cd649e7` | Sync tracking sits beside Versions. The header gap follows the theme. Versions stays put |
| P47b | Highlight Sync tracking when tracking is stale | `done` | `99c6d5b2` | Sync tracking uses the accent colour while files would stop or start tracking. The hint says how many. Apply or a matching plan clears it |
| P47c | Review stop and start tracking side by side | `done` | `6b0b1126` | Sync tracking lists files to stop and start side by side. Each row shows the file and its folder. An empty list says there is nothing to change |
| P47b-fix | Cancel a tracking walk on its own | `done` | `03ddaa74` | Stopping Sync tracking and starting it again cancels the compare already running |
| P47c-fix | Fit the Sync tracking review in a narrow window | `done` | `954b73f8` | The review stays on screen in a narrow window. The header and buttons stay visible |
| P48 | Settle the Sync tracking review before layout | `done` | `78829cb4` | Shrinking the window keeps the Sync tracking review inside it. Each list shows whole rows. PDF tests wait for the sharp pass |
| P48-fix | Keep Sync tracking lists at three rows | `done` | `bcbb019b` | Each list stays at least three rows tall in a short window, and the page scrolls. A closed review does not follow a later resize |
| P48-fix2 | Free a closed Sync tracking review | `done` | `ddba1f7e` | Closing the Sync tracking review frees it |
| P48-fix3 | Free a closed Sync tracking review's lists | `done` | `063ed0f2` | Closing the Sync tracking review frees its lists and checks |
| P49 | Keep the Sync tracking review a fixed size | `done` | `a96b41b1` | The Sync tracking review is a fixed size. Stop and start stay side by side, and each list shows whole rows |
| P50 | Clear the Sync tracking description and show the accent | `done` | `59e8fd14` | Opening Sync tracking leaves the description clear, and Enter runs Apply when it can. The header button reads Sync tracking and shows the accent colour when tracking is stale |
| P50-fix | Keep the PDF page count out of release builds | `done` | `26b6561d` | Release builds omit the unused page-count helper. Tests still compare it with the open measure |
| P50b | Prove Sync tracking Enter and the stale accent | `done` | `93f34ef4` | Enter on the review uses the dialog Return path. The stale Sync tracking button matches a suggested button, and a clean one stays clear |

### Shipped phases — repository-panel-unify-v1

| ID | Work | Status | Commit | Notes |
|----|------|--------|--------|-------|
| P0a | Archive-icon crash fix | `done` | `c33e10d` | Click copies the action and path before the handler runs |
| P0b | Wrong-repo action fixes | `done` | `4ad54cb` | Actions follow the repository on screen |
| P1a | Shared repo panel, RM adopts | `done` | `03f270c` | Repository Management uses the shared panel |
| P1b | Center adopts shared panel | `done` | `75fa78d` | Repository Center uses that same panel |
| P1c | Shared panel sizes | `done` | `6356992` | One size for both panels |
| P2 | Create & Push opens the publish dialog in both panels, with open-then-continue | `done` | `5960d32` | Open the dialog, then continue |
| P3 | Publish-dialog name check mark | `done` | `2102d5d` | Name check mark; Enter follows the suggested button |
| P4 | Test-only publish name helpers | `done` | `4b1b7ae` | Release builds omit those helpers |
| P11 | Create & Push stays off a repository that already has a remote | `done` | `e2b8d67` | Closed rows read local remotes; the create path refuses one |
| P12 | Pull and Push on a closed repository use that repository | `done` | `e8ce432` | The card refreshes from that repository's own status |
| P13 | Resolve, Stage, and Create & Push open a closed repository first | `done` | `cfc55ac` | The click finishes after an unsaved-edits prompt |
| P14 | Busy state is tracked per repository | `done` | `3e16486` | One repository's pull, push, create, or archive no longer marks or blocks the others |
| P15a | Repository card has one fixed action slot | `done` | `ed42fa4` | One place for the button or the progress bar |
| P15b | Center rows open from the row, a double-click, or Ctrl+O | `done` | `496cbaf` | Named open button, double-click, and Ctrl+O from the list |
| P16 | A closed repository's card shows and runs its real action | `done` | `e2af7b9` | Same button as when that repository is open |
| P17a | Archive icon opens the card menu's archive section | `done` | `34f9bd5` | Status, Archive or Update Archive, Archive & Close, and Open Archive |
| P17b | Per-repository automatic archive updates after commit and push | `done` | `363f4fc` | Each repository follows Preferences until its menu overrides that |
| P18 | Pull & Push in one step, named progress steps, Ctrl+O overlay | `done` | `ea5040a` | One click pulls, then pushes. The button names each step. Ctrl+O names both uses |
| P19a | Push on one click, no Confirm Push | `done` | `49fb92c` | One click pushes. A repository that needs a pull first still pulls first |
| P19b | Commit status on Repository Center rows | `done` | `cbcaa43` | Work state beside the open button. Uncloned rows keep the space |
| P19c | Open Link: GitHub and Local Folder line on the shared card | `done` | `0ad6a9a` | Both links stay in the footer slot. A missing link is dimmed |
| P20a | First archive reads Archive locally | `done` | `6b21d18` | Card and menu. Update Archive stays. The action follows archive state |
| P20b | Open to Commit for a dirty, idle repository | `done` | `dc8ee15` | Opens the GitHub tab and focuses the subject. Nothing is staged |
| P20c | Delete Repository… in the card menu, to the trash | `done` | `55fae83` | Moves the folder to the trash. Never changes GitHub |
| P21a | Delete wording names the reason; Files dims ignored paths | `done` | `648bc44` | The dialog names the reason. Ignored files are dimmed |
| P21b | Archive icon owns archive options; auto-update off by default | `done` | `e3f747c` | The icon opens its own menu. Automatic updates stay off until turned on |
| P21c | Center keys: Enter opens, Ctrl+Enter runs the button, footer fixed | `done` | `bb33ab2` | Enter opens or clones the highlighted row. The footer opens Archived Repositories |
| P21d | Clone and Open from Repository Center | `done` | `a0b9d83` | The card button clones, then opens that row. The row icon only clones |
| P22 | Center focus, Enter, Open to Commit, Create & Push, centred kind | `done` | `2807909` | First open keeps list focus. Create & Push stays in Repository Center |
| P22b | Wait for the narrow panel width before measuring | `done` | `32bd349` | Close cancels a pending Center focus. The width test waits for allocation |
| P23 | Archive popover rows and Archived page keys | `done` | `5fc00c1` | Auto-update on its own row, arrows and Enter on Archived Repositories, back stays visible |
| P24 | Archive identity in lists | `done` | `5b2ee7a` | Each archive row shows that repository's icon. A check marks a current archive. An archive with no folder on this computer has Restore |
| P25a | Tighter header gap and a fixed About box | `done` | `8a607ba` | Less space under the header. About is a fixed size and long text no longer scrolls |
| PT | Open GTK test windows one at a time | `done` | `2cab4cc` | Window tests share one permit and close their windows. A plain test reads data/ for GSettings |
| PTb | Cross-platform settings schema for tests | `done` | `25190b2` | Tests compile the schema in the build and do not write dconf. A schema missing a key is ignored |
| PTc | Build works without glib-compile-schemas | `done` | `8e6c222` | A missing or failed schema tool warns and the build still finishes |
| P25b | Card Open, View README, Archive & Close, and Show in Files | `done` | `dba4ccb` | A repository on this computer that is not already open has Open and a menu. The repository menu adds Show in Files |
| P25c | Enter on a focused card menu opens it | `done` | `dbbbea4` | Enter or Space on a focused menu or Open activates that control. Ctrl+Enter still runs the card button |
| P26 | Type to search in Repository Center | `done` | `6b8d9fe` | Type to search repositories, including archived ones. Esc clears the search first |
| P26b | Accented search typing and stable card layout tests | `done` | `5e44a0a` | Accented letters can be typed in Repository Center search |
| P27 | Faster ignore dimming and a zoom percentage | `done` | `fd339e9` | Ignored files dim sooner. The image and PDF viewer shows the zoom percent |
| P26c | Shared test waits and the first search key | `done` | `d18ee74` | Test waits share one deadline. The first search key goes to the inner text widget |
| P26d | Enter opens even when the card button is focused | `done` | `92cb572` | Plain Enter opens the selected repository. Ctrl+Enter runs the button. Space still activates it |
| P28 | Card text rows stay at their slot height | `done` | `b3b9f67` | Labels in a card slot use an 18px line height. Linux fontconfig files pin Noto Sans Mono and DejaVu Sans for the height checks |
| P29 | Keep test tools out of the release binary | `done` | `a0f7290` | Post certify reads the release binary and fails on a test-only name |
| P30 | Card screenshots for review | `done` | `c775599` | Ignored shots write PNGs and a manifest under `target/visual/`. Numbers compare within 2px. The Center key test clears notices before the key. The line-height rule stays inside the card |
| P29b | Picker debug trace stays out of release | `done` | `634818f` | `GIT_MGR_PICKER_DEBUG` is debug builds only. On Windows, post certify looks at `build/git-mgr.exe` |
| P29c | Card shots pin DejaVu Sans; changelog drops the picker debug line | `done` | `e16cb0e` | Screenshot command is Linux-only. Changelog fix at `17bbb82` |
| P31 | Older settings keep GitHub sign-in and the projects folder | `done` | `ec9a3c4` | A missing setting uses its built-in default. A failed save shows an error. Preferences hides only that row |
| P32 | Remove the archive check from Center rows | `done` | `07258fd` | Center rows show work state only. The card archive icon still shows whether the archive is current |
| P31b | Quiet open when settings are missing | `done` | `12c1728` | A bad schema folder no longer stops the search. Opening a repository stays quiet when settings are missing |
| P33 | Fix sign-in beside Refresh; matching Open buttons; visible viewer buttons | `done` | `2ec50e8` | Repository Center shows Fix sign-in beside Refresh. The card's Open buttons match the main button. Viewer buttons are easier to see |
| P33b | Viewer button border on GTK 4.18; skip shots from another display | `done` | `e0190fd` | One inset at 0.50. Card shots record the display and skip the number compare when it differs |
| P34a | Shared card on Archived Repositories | `done` | `ac1cb46` | Colour app logo. Export and Delete sit under the more menu |
| P34b | Restore shows progress, then Open | `done` | `20e4980` | Restoring does not open the repository on its own |
| P33c | Card shots compare across display numbers | `done` | `de5e8cd` | Xvfb is yes or no. The font path is relative to this checkout |
| P34c | Archive card shots wait for layout; Escape closes the menu first | `done` | `9589f7c` | Restoring shots wait until the card is laid out. Esc closes the more menu, then returns to Repository Center |
| P34c2 | Archive shots wait after the logo and each action | `done` | `f68f92b` | The Restore shot stays filled. An unused About height is gone |
| P34d | Repository logos stay full colour | `done` | `b9f5524` | Archived Repositories and the Repository Center preview no longer dim the logo |
| P36a | Double-click an image between 100% and Fit | `done` | `eebfded` | Ctrl+0 shows actual size and Ctrl+9 fits. A PDF double-click fits the page width |
| P36b | Zoom percent opens a preset menu | `done` | `ad4ef19` | Fit Width, Fit Page, and preset sizes. A free zoom shows its percent |
| P36a2 | Double-click a multi-page PDF to fit its width | `done` | `491ff34` | The stacked pages take the same double-click as a single page |
| P37a | PDFs open in Automatic; 100% is actual size | `done` | `9a58c25` | Page width up to 125%, or the whole page when the page is wide |
| P37a2 | Double-click a PDF to Fit Width | `done` | `79c2fad` | Same size as the Fit Width menu item, which stays checked |
| P37b | PDF text turns sharp after zoom settles | `done` | `7f2e585` | After you stop zooming or pinching, text redraws sharp and the page stays put |
| P37b-fix | PDF pages you scroll to after zooming sharpen too | `done` | `557dec8` | A page scrolled into view after a zoom turns sharp |
| P37b-fix2 | Scroll test waits out the zoom's sharp pass | `done` | `85c32bd` | Page 4 stays coarse until the scroll sharpens it |
| P37c | Zoom steps and a touch double-tap | `done` | `2e3e3d7` | Zoom in and out use fixed steps from 25% to 800%. Double-tap zooms in a step and returns to fit at 800% |
| P37b2a | Vendored hayro can render a page region | `done` | `85d02fc` | hayro 0.7.1 with render_region. Pages still paint through render |
| P37b2a-fix | Hayro re-vendor checks and a git-less patch test | `done` | `eee06ff` | The patch test skips when git is missing. The 0.1.489 history row stays as first written |
| P37b2b | Sharp PDF tiles past the size cap | `done` | `2d382a5` | At a very high zoom, the part on screen stays sharp over the low-resolution page |
| P35a | Git-exact gitignore matcher | `done` | `a656bcd` | Nested `.gitignore` files, parent exclusion, and `git check-ignore` |
| P35b | Files dimming uses the ignore snapshot | `done` | `2ca0174` | The Files tab dims exactly what git ignores, including the global ignore file. Folders with tracked files stay normal |
| P35a-fix | Gitignore space class and Windows home | `done` | `fa7d611` | The space class matches git. USERPROFILE is the home fallback. A missing git prints a skip line |
| P35c | Ignore watches and the .git-mgr lock | `done` | `65c4f32` | The global ignore folder, git config, and the index refresh dimming. Staging undims a folder. .git-mgr and data stay locked |
| P35b-fix | Drop the unused ignore prefix check | `done` | `0368525` | The git-less check sets PATH to an empty temp directory on the Command. There is no set_var |
| P35d | Optional git excludes lookup | `done` | `87b5b4d` | When git is on PATH, a two second config read adds a different excludes file. Failure is ignored. Tests run with and without git |
| P35c-fix | Ignore paths in one refresh | `done` | `d653c01` | Several paths in one moment all apply. Moving the global ignore file moves that watch. Config and the index match the repository's own git directory |
| P35cd-fix | Linked worktree config and a non-blocking excludes lookup | `done` | `21ea9ba` | A linked worktree follows the shared config. The excludes lookup stays off the main thread |
| P40 | PDF link review before open | `done` | `5ba6305` | PDF links open a review pop-up showing the full address; nothing opens until you choose Open |
| P37b2c | PDF page size off the main thread | `done` | `ffb3798` | A sharp tile keeps the scroll position and a known page size. Page sizes come from the worker |
| P37b2d | Retry a failed PDF page-size read | `done` | `a410f51` | A page whose size could not be read is measured again. Viewer tests wait for layout. Fake git tests have a Windows script |
| P40-fix | PDF link review off the main thread | `done` | `a3b9dac` | Links parse on the worker. Open is a full web address or a plain mail link. Tab leaves the cycle, Copy is the default, and Escape returns to the link |
| P40-fix2 | PDF link regression tests | `done` | `da94ae4` | Copy-only samples, fixed link boxes at rotation and crop, Tab mark, Enter review, and a double-tap zoom |
| P37b2e | PDF place after zoom, and a size-read cap | `done` | `374393d` | Scrolling right after a zoom keeps the place. A missing page size stops after three tries. GTK 4.18 card waits use a stable border box |
| P40-fix3 | PDF link review layout and copy-only checks | `done` | `8b8841b` | The review uses the popover background. Gaps stay at the box spacing. A long address scrolls in whole lines. Hidden characters in the address that would open, including those from the PDF base, stay copy-only. A failed link parse stops after three tries |
| P37b2f | Longer waits for ignore merge, menu tips, and archive-first slots | `done` | `78dd157` | Twenty ignore writes may refresh one to four times. Menu tips wait for the idle. Archive-first slot positions match across two ticks |
| P40-fix4 | Visible PDF address scrollbar and a longer zoom-ladder wait | `done` | `283df9f` | A long address keeps its scrollbar visible. The zoom ladder test waits on the real condition |
| P40-fix5 | PDF links with text before @ stay copy-only | `done` | `f8f3c92` | Any userinfo stays copy-only, including a name that looks like a host. The warning still names the real host |
| P37b2g | Zoom label waits in the automatic size test | `done` | `95813ce` | The open portrait waits for 125%. Half size waits for 50%. Actual size and Ctrl+0 each wait for 100% |
| P37b2h | Uncloned row waits for the Open button | `done` | `fa7c7b3` | The Open button has a width and keeps its x with the slot across two ticks. Open is as wide as Clone |
| P41a | PDF link review opens with no grey address selection | `done` | `2a52353` | Opening a link review no longer leaves the address grey-selected. Copy has focus and the address selection is empty |
| P41b | Click-drag panning works on images again | `done` | `d5907da` | Click-drag panning works on images again |
| P41c | PDFs stay fitted and centered as pages sharpen | `done` | `278aeb8` | PDFs open fitted and centered and no longer jump as sharp pages load |
| P41e | Files watches the folders you have open | `done` | `7c6de12` | Files watches the folders you have open, so large repositories stay fast and open folders update right away |
| P41b-fix | Image drag test focuses without panicking and skips the X11 re-run | `done` | `8d07afb` | windowfocus and windowraise replace windowactivate. The X11 re-run stays off unless GIT_MGR_X11_DRAG_TEST=1. The touchscreen note is back on the touch check |
| P41f | Files Expand and Collapse replace Expand All | `done` | `22f7813` | Expand opens that folder and the folders directly inside it. Collapse closes that folder and everything under it, and those watches stop |

### Progress log (newest first, max ~15 lines)

- 2026-10-12 **bug-fix.** BUG-22 is the caret refocus flake (1.508.0). Failed 1 of 3 full runs, passed 5/5 alone. Queue ends with the PV flakes, BUG-18, BUG-22, then clone work.
- 2026-10-12 **bug-fix.** BUG-20 is the stuck merge (1.507.0). The SVG security scan is BUG-21. The queue is FP-C, BUG-20, BUG-19, BUG-21, then clone work.
- 2026-10-12 **bug-fix.** BUG-20 is open (1.506.0). An SVG security scan flags scripts, event handlers, and external hrefs. Logged after BUG-19, ahead of clone work. Not built.
- 2026-10-12 **bug-fix.** FP-D is done (1.505.0). Markdown images share the byte cap and the raster header check. Direct page switches share one helper each.
- 2026-10-12 **bug-fix.** FP-B is done (1.504.0). Files and History empty copy each have one owner. Tab switches share one helper each.
- 2026-10-12 **bug-fix.** P-SYNC is done (1.503.0). A short Sync tracking compare stays on Sync tracking. The review keeps Cancel and Apply at the bottom, with the file lists just above them.
- 2026-10-12 **bug-fix.** BUG-19 is open (1.502.0). The GitHub clone confirm dialog defaults to Cancel. Log only, not scheduled.
- 2026-10-12 **github-clone.** Exploration row (1.501.0). Clone from GitHub sits beside Refresh and follows sign-in. Coding Bot evaluates it before any build.
- 2026-10-12 **bug-fix.** FP-A is done (1.500.0). The editor empty state, the binary sentence, and the binary page each use one shared path.
- 2026-10-12 **bug-fix.** BUG-18 is open (1.499.0). The Worklist dropdown pushes Versions out of view. Future fix, not urgent.
- 2026-10-12 **bug-fix.** BUG-7 is done (1.498.0). A source file scrolls with Tools open, and an outside save keeps that scroll. Commit `58b21980`.
- 2026-10-12 **bug-fix.** BUG-6 is done (1.497.0). Enter during the Worklist open opens the highlighted file. A dialog or a text field keeps Enter. Commit `b5201524`.
- 2026-10-12 **bug-fix.** BUG-8 is done (1.496.0). A click on the preview, left pane, or toolbar leaves the terminal. One focus list and one text check. Commit `19b4704d`.
- 2026-10-12 **bug-fix.** Phase 8 order is on the board (1.495.0): BUG-8, BUG-6, BUG-7, then FP-A, FP-B, optional FP-C, parked FP-D. Then BUG-3, BUG-11, and the PV flaky-test batch.
- 2026-10-12 **bug-fix.** BUG-4 is done. Repository Management names the local changes (`a00606ad`, `08272d10`). A matching title still replaces a stale description (`237df710`). Rename leaves the caret (`fc524d52`).
- 2026-10-12 **bug-fix.** BUG-1 is done. F2 rename selects the file name, and letters, Delete, and Enter reach that field. Commit `2e34e21d`.
- 2026-10-12 **bug-fix.** BUG-10, BUG-2, and BUG-5 are done. BUG-9 is closed and will not be fixed. The list is [bugs.md](./research/bugs.md). BUG-10 is `057a7441`. BUG-2 is `c0595f3f`, refined by `6b8d9fe3`. BUG-5 is `22f78131`.
- 2026-10-12 **PR8.** Text and Markdown are read-only preview rows. A remote image shows a placeholder and is not loaded. A file nothing else matches shows the binary page. Status `done`. Commit `3e9f58b7`.
- 2026-10-12 **PR7b.** PDF draws run on a keyed job. A newer zoom drops the older draw, and switching files cancels the draw still running. Status `done`. Commit `df16f4f6`.

## Decisions 2026-10-10

- `.git-mgr/data` stays locked. Files inside it stay deletable.
- The PDF link pop-up defaults to Copy link.
- File, script, and unknown links are copy-only.
- PDF annotations stay drawn, display only.

## Deferred

| ID | Note |
|----|------|
| history-listview | `GtkListView` History host — only if history-list-v1 G2+G5 still fail after P3. Do not start in this program |
| branch-sessions | Parked 2026-09-13. Worktree-as-branch-session + Grok continuity. Concept [branch-sessions.md](./concept/branch-sessions.md). Do not start code until a program is registered |
| fetch-push | Absorbed by modes-v2 **M3** (`3741190`) |
| files-git-open | Absorbed by modes-v2 **F1** (`166751b`). Do not default-handle `inode/directory` |
| official-NEW | Debian NEW / mentors — after a honest `.deb` |
| publish-kit-2.14.0 | In-tree kit payload is 2.14.0 (`files.md` 1.1.0); GitHub `shainemeister/repo-kit` main is 2.13.0. Publish 2.14.0 there as a **kit** release, not in this program |

---

## Future / planned

| ID | Note |
|----|------|
| preview-registry | Steps 1 through 8 are done. Step 9 stays parked. Text and read-only Markdown are registered, and a file nothing else matches shows the binary page. The editor keeps editing, undo, and scroll. A remote image shows a placeholder and is not loaded. A local image stays inside the repository. PDF draws run on a keyed job. A newer zoom drops the older draw, and switching files cancels it. Fit, Fill, and the zoom chrome stay on the media page. A corrupt PDF still falls back to the binary page. A link still opens only after the review. SVG pictures rasterize off the window. An external reference is refused before the picture is read and is not fetched. The long edge stays within 4096 pixels. Raster images decode off the window, and switching files cancels the older decode. Closing the preview frees it while that decode is still running. A file past the cap says it is too large and can be opened outside the app. Files, History, and Markdown mount through one host. A header that names a different kind is not decoded as the extension. Later types (CSV grids, Office, notebooks, zip and 7z, and video) stay parked as step 9. Open, close, resize, and refresh stay on that host. Preview never executes embedded content. A Markdown link outside the repository waits for Open. |
| bug-fix | FP-D is done (B2, D2, D2b). Next is BUG-3, BUG-11, FP-C, BUG-20 (stuck merge), BUG-19, BUG-21 (SVG security scan), the PV flakes, BUG-18, and BUG-22, then clone work. |
| github-clone | Exploration, not yet scoped. Coding Bot evaluates it before any build. A Clone from GitHub button next to Refresh in Repository Center changes with sign-in state (Clone / Sign in / Fix Sign In) and reuses the shared clone and sign-in paths. A detach/reattach header. A provenance file is committed on clone. A .git-manager directory holds restore info, synced through the data directory. |
| image-video-security | After the bug-fix phase, github-clone, and video support. Memory-safe decoders with fuzzing. Reject files that do not cleanly parse as their claimed format. Cap resolution and memory before decoding. Sandbox the decoder. Watch for polyglot files. Limit video stream size. Use the OS media framework, not a bundled codec stack. The viewer parses and displays, and never executes. |
| branch-management | Phase, after the bug-fix phase, github-clone, video support, and the security hardening. Branches show in history but cannot be created, deleted, or merged. Add create and delete, simple git plumbing, with the UI mostly confirmation dialogs, and a built-in merge, not an external tool. Merge reuses the conflict resolver from pull, push, and pull-request conflicts: hunk-by-hunk A/B comparison, choose or combine hunks, and conflict-to-conflict navigation, fed a different pair of commits. Watch for merge-commit metadata the conflict UI may not show today, such as the branch names being joined. Not yet scoped. Coding Bot evaluates it before any build. |
| B3 | PDF text selection and search (on hayro). PARKED / EXPLORING, NOT APPROVED FOR BUILD. Six steps, 9-13 days: worker text, cache, size caps (2-3d); I-beam, cross-page highlights (2-3d); copy, Select All, clicks and keys (1-2d); right-click links via safety pop-up (0.5d); find outward (~2d); screen reader (~1d). Nothing is queued until Shaine approves.<br>- unicode-bidi: a possible small add for right-to-left text (Arabic, Hebrew) so the stored character order matches the visual order for selection and highlighting. Shaine decides yes or no later; it is not required for the base build.<br>- UI/UX Bot's selection-box questions: (1) Is it okay for outlines on tightly spaced lines to touch? (2) Is a 1px outline okay at 150% display scale? Both use UI/UX Bot's defaults unless Shaine says otherwise. |
| IMG | Image versioning and comparison. PARKED / EXPLORING, NOT APPROVED FOR BUILD. Git already stores every image blob, so the history exists. The work is rendering comparisons of past versions, side-by-side or an overlay toggle. Versions is not built to compare images or show past image versions today. Nothing is queued until Shaine approves. |
| sql-syntax | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. SQL syntax highlighting and formatting only, on the same simple baseline as the existing text and code editing. SQL code blocks inside Markdown get the same highlighting. Running queries is NOT included; that's a separate, explicitly gated decision later (injection, credential handling, malicious files triggering actions). |
| data-utility | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. A data utility tool for CSV, TSV, TXT and other delimited files. * marks conditional exploration: an open-ended starting point that needs future exploration.<br>- Grid*: editable cells, added data, resizable columns, sorting and filtering; no Excel-style formulas.<br>- Markdown preview: a csv code block renders as the same grid, with fence-line or nearby parameters limiting the columns, rows or row ranges shown.*<br>- Script-driven aggregation*: run a script against selected rows or columns (e.g. add A by B) and write the output to a new row. Needs its own security review before it's built, like SQL queries.*<br>- Declared-intent scripting*: users state what they want without typing scripts. Open item: the syntax and execution model are deferred for later exploration and not yet specified.<br>- Clean-data batch operations*: concatenate, remove characters (e.g. letters), reformat.<br>- Compressed data*: open compressed CSV and data files (e.g. .csv.gz, .csv.zst, zipped CSV) and decompress on view, so large files take less disk space; may need defining as a Git Manager feature. Candidates: flate2 (gzip, pure-Rust backend), ruzstd (pure-Rust zstd decoder); Parquet is a later, heavier option.<br>- Large-row optimizations*: past a device-impact threshold (open parameter, undecided; 1,000 and 100,000 rows were floated), the grid navigates 60-100 million rows without major slowdown: a virtual list model that builds only the visible rows on demand, a sparse byte-offset row index over a memory-mapped file, and background sorting and filtering. Compressed files need a seek index or a temporary decompressed copy.<br>- Approach: pure Rust, no other runtimes; the csv crate (RFC 4180, tabs, custom delimiters) for parsing and GTK 4 ColumnView for the grid; no new grid library. Prior art: Obsidian's CSV Table and CSV Modern Codeblock plugins. |
| archive-browsing | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. Browse zip and 7z, not RAR. Selecting a zip or 7z shows its contents in the preview pane, not a separate directory view. Still to work out: drag and drop, copy and paste into folders in the Files list, whether contents are read-only or editable in place, and whether 7z needs a pure-Rust crate. |
| office-preview | Explore only, low priority, may be dropped. After the bug-fix phase, video support, and the security hardening. Read-only Office previews. Excel and Word are lower priority or possibly dropped. RTF is plausible but conditional. Excel (.xlsx, .xls) via calamine into the GTK ColumnView grid, small to medium, shares the grid with data-utility. Word .docx via a pure-Rust reader such as docx-rs, as a flowing reader view in a GTK text view: medium for basic fidelity, very large for Word-exact layout. RTF via a small parser such as rtf-parser, small to medium. Embedded images and complex tables are harder. Full-fidelity rendering through LibreOffice is ruled out. No outside runtimes. |
| jupyter-notebooks | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. The Rust UI renders .ipynb. The execution engine is an external Jupyter server. No Python is bundled. Nothing starts unless an .ipynb is opened and the user opts in to run it. Probe for an already-running server before showing a read-only, cross-platform helper README for installing Python, the Jupyter server, and dependencies. Treat kernel responses as untrusted. Bound message sizes. Use timeouts. Never shell out with unsanitized paths. Localhost-only binding. Pin the connection. Reject unexpected message types. The server keeps running across repository switches, like the terminal and notifications. Switching repos and coming back does not interrupt the notebook. |
| multi-user | Explore only, not a phase. After the bug-fix phase, video support, and the security hardening. Git Manager assumes a single user at one keyboard. Explore shared workspaces, or at least not locking the UI while someone is mid-edit in another repository. |

---

## Recently completed (max 5 programs)

| Program | Ended | L4 pointer |
|---------|-------|------------|
| repository-panel-unify-v1 | 2026-10-08 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [src/app/window/README.md](../src/app/window/README.md) |
| repository-center-unify-v1 | 2026-10-07 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repository-center-unify-v1](./plan/archive/repository-center-unify-v1/) |
| archive-export-v1 | 2026-10-06 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/archive-export-v1](./plan/archive/archive-export-v1/) |
| repo-icons-ux-v1 | 2026-10-05 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-ux-v1](./plan/archive/repo-icons-ux-v1/) |
| repo-icons-v1 | 2026-10-04 | [CHANGELOG.md](../CHANGELOG.md) · [CLI-GUIDE.md](../CLI-GUIDE.md) · [SECURITY.md](../SECURITY.md) · annex [archive/repo-icons-v1](./plan/archive/repo-icons-v1/) |


---

## Not on this board

| Concern | Where |
|---------|--------|
| Architecture / stack | [PLAN-CONCEPT.md](./concept/PLAN-CONCEPT.md) |
| Shipped contracts | Authority-map L4 (`SECURITY.md`, `kit/RULES.md`, …) |
| Deep phase history | [docs/plan/archive/](./plan/archive/) |
| Placement / `src/` law | [files.md](../kit/rules/files.md) |
| Release notes | [CHANGELOG.md](../CHANGELOG.md) |
| Multi-phase policy | [kit/rules/workboard.md](../kit/rules/workboard.md) |
