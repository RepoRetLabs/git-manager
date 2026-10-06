# Git Manager — features and fixes list

## Overview

Implementation-ordered backlog for Git Manager. Phases are dependency-first so later work sits on earlier foundations. Detail per phase comes later; this file holds the high-level structure and existing feature descriptions only (nothing added or removed from the original backlog).

| Phase | Focus | Status |
|-------|--------|--------|
| 1 | Foundation — Files / Worklist UX | Complete |
| 2 | Persistence — Undo / redo | Complete |
| 3 | Active file + conflict UX | Complete |
| 4 | Repository Manager + `.git-mgr/data` | |
| 5 | Repository icons | |
| 6 | Archive / export | Active — [archive-export-v1](../plan/archive-export-v1/) (B11 done; B12–B13 remain) |
| 7 | Media viewers | |
| 8 | Bug fix | |

---

## Phase 1 — Foundation: Files / Worklist UX

**Status:** Complete

**Goal:** Stable visual and path affordances on Files and Worklist.

**Depends on:** Nothing.

**Done when:** Change indicators and pin placement are consistent; copy-path works from Worklist.

### Task prompts (Builder)

**Status:** Shipped — do not re-dispatch unless reopening.

Copy one fenced block at a time into a builder.

#### Files tab: change-dot + pin column

````text
# Files tab row chrome (change-dot + pin)

Summary: Add a change-dot and pin indicator to every Files-tree row so uncommitted and pinned state is visible at a glance.

Repo: git-manager (Rust / GTK).
Scope: Files tree row UI only. Do not change Worklist copy-path controls, undo persistence, or GitHub tab behavior.

## Done when:
- Under Files tab, any uncommitted file shows a change-dot on the far right of that row.
- When a file is pinned to Worklist, a Pin icon appears to the right of the name and to the LEFT of the change-dot (or reserved change slot).
- Pin and change slots keep the SAME horizontal positions whether or not the file is changed / pinned (reserve empty space or invisible spacers; do not shift the name).

## Targets:
- Primary: src/app/window/files_tree.rs — append_tree_row, highlight_tree_place, sync_name_uncommitted
- Pin source: src/worktree/pins.rs (pins_path → {workdir}/.git-mgr/worklist/pins.json) and EditorPane Worklist helpers (worklist_has_pin / pin list on reload)
- Icon / CSS patterns to mirror: view-pin-symbolic + file-edited-pin / pinned (src/worktree/editor.rs header_pin); change-dot chrome like media-record-symbolic + changes-pending-dot (src/app/window/mod.rs path_done_dot / changes_pending)

## Existing pattern to extend:

```rust
// files_tree.rs — append_tree_row (today: name + uncommitted CSS class only)
box_.append(&name);
let widget = gtk::ListBoxRow::builder()
    .child(&box_)
    ...
sync_name_uncommitted(&name, row.node.is_dir, &status_refs, &rel);

fn sync_name_uncommitted(...) {
    let class = editor::files_uncommitted_class();
    if editor::row_is_uncommitted(is_dir, status_paths, rel) {
        name.add_css_class(class);
    } else {
        name.remove_css_class(class);
    }
}
```

```rust
// pins.rs — pin home (reuse load/has; do not change format in this task)
//! `{workdir}/.git-mgr/worklist/pins.json`.
pub fn pins_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join("worklist").join("pins.json")
}
```

## Ordered steps:
1. In append_tree_row, after box_.append(&name), append a fixed trailing chrome box: [pin slot][change-dot slot], end-aligned, 16px icons.
2. Change-dot: gtk::Image from media-record-symbolic with changes-pending-dot (or Files-specific class). Visible only when editor::row_is_uncommitted(...) is true for file rows; keep current name-class behavior for directories.
3. Always allocate change-dot slot width (hidden image still occupies space) so the pin column does not jump when status appears or clears.
4. Pin: Image or flat Button using view-pin-symbolic, visible only when path is in Worklist pins. Place pin LEFT of change-dot slot. Always allocate pin slot width so change-dot stays fixed whether pinned or not.
5. Wire pin membership from the same pin list the editor loads (edited_pins / pins:: load for opened repo). On pin toggle elsewhere, refresh tree chrome (highlight_tree_place or apply_tree_rows).
6. Keep sync_name_uncommitted name styling unless it fights the new dot; do not drop it without reason.
7. Minimal CSS so pin+dot sit on the far right and match existing symbolic sizing.
8. Smoke: dirty unpinned → far-right dot only; pinned clean → pin only in pin column; pinned+dirty → pin then dot; toggles must not shift columns.
````

#### Worklist: copy path + Ctrl+C

````text
# Worklist copy-path control

Summary: Expose a copy-path action in the Worklist so the active file path can be copied with one click or Ctrl+C.

Repo: git-manager (Rust / GTK).
Scope: Worklist (Ctrl+B) copy-path only. Do not change Files tree row chrome, pin JSON format, or undo persistence.

## Done when:
- Worklist exposes a copy-path icon control for the relevant file path, placed to the LEFT of "Clear all Pins".
- With Worklist open (after Ctrl+B), Ctrl+C copies that path (same string convention as Worklist row / worktree-relative display).

## Targets:
- Primary: src/worktree/editor.rs — Worklist bar (clear_pins, header_pin, edited_bar, fill_edited_rows_into)
- Accels / actions: src/app/window/session_bind.rs (win.edited-files), src/main.rs (set_accels_for_action win.edited-files → <Control>b)
- Label constant: src/worktree/policy.rs — pub const WORKLIST_LABEL: &str = "Worklist (Ctrl+B)";
- Closest clipboard pattern: edit-copy-symbolic → set_text (see src/worktree/md_preview.rs)

## Existing pattern to extend:

```rust
// editor.rs — Worklist header bar order today
let clear_pins = gtk::Button::builder()
    .label("Clear all Pins")
    ...
    .css_classes(["flat", "file-edited-clear-pins"])
    .build();
let header_pin = gtk::Button::from_icon_name("view-pin-symbolic");
...
edited_bar.append(&path_menu);
edited_bar.append(&header_pin);
edited_bar.append(&clear_pins);
```

```rust
// main.rs
app.set_accels_for_action("win.edited-files", &["<Control>b"]);
```

## Ordered steps:
1. Add a flat icon button (edit-copy-symbolic) on edited_bar immediately LEFT of clear_pins (order: path_menu → header_pin → copy_path → clear_pins).
2. Tooltip/a11y: "Copy path". Sensitive when a copyable target exists (highlighted Worklist row, else worklist_target_rel / open file — reuse existing Worklist target helpers).
3. On click: clipboard set_text with that relative path (same style as other copy sites such as md_preview / preview_host).
4. Add window action win.copy-worklist-path that performs the same copy only when Worklist is open; when closed, do not steal global Ctrl+C (Files tree file-copy keeps Ctrl+C when Worklist is closed).
5. While Worklist is open, bind <Control>c to that action; clear the accel on close (mirror sidebar undo accel enable/disable). Keep Ctrl+B on win.edited-files.
6. Prefer the single header control left of Clear all Pins. Add per-row copy icons in fill_edited_rows_into only if review requires "within each file" literally.
7. Smoke: Ctrl+B → copy control left of Clear all Pins → click copies; Ctrl+C with Worklist open copies; Ctrl+C with Worklist closed unchanged.
````

---

## Phase 2 — Persistence: Undo / redo

**Status:** Complete

**Goal:** Undo/redo survives application restart.

**Depends on:** Phase 1 (worklist as the storage home).

**Done when:** Restart restores undo/redo for in-progress uncommitted work.

### Task prompts (Builder)

**Status:** Shipped — do not re-dispatch unless reopening.

Copy one fenced block at a time into a builder. Ship in order: store → capture → restore.

#### Worklist undo store

````text
# Worklist undo store under `.git-mgr/worklist`

Summary: Add a versioned, size-capped undo document under `.git-mgr/worklist` so per-file undo/redo history can be written and read like pins.

Repo: git-manager (Rust / GTK).
Scope: Disk load/store module and layout docs/tests only. Do not change editor undo UI, GtkSourceView buffers, or win.undo / win.redo wiring.

## Done when:
- A worklist undo leaf exists under `{workdir}/.git-mgr/worklist/` (path helper + load + atomic store).
- Missing or corrupt files load as empty; oversize / bad version are refused safely.
- Unit tests cover parse, store, round-trip, and refuse paths.
- `docs/project_build/git-mgr-dir.md` lists the new worklist leaf beside `pins.json`.

## Targets:
- Primary (new or sibling of pins): `src/worktree/` — mirror `pins.rs` / `mgr.rs` (`mgr_root`, `GIT_MGR_DIR`)
- Pattern source: `src/worktree/pins.rs` — `pins_path`, `load_pins`, `store_pins`
- Layout doc: `docs/project_build/git-mgr-dir.md` — worklist table
- Keying: worktree-relative `PathBuf` strings (same key space as `EditorPane.undo_files`)

## Existing pattern to extend:

```rust
//! Worklist pins for one worktree. `{workdir}/.git-mgr/worklist/pins.json`.

pub fn pins_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join("worklist").join("pins.json")
}

pub fn store_pins(workdir: &Path, pins: &[String]) -> io::Result<()> {
    let dest = pins_path(workdir);
    fs::create_dir_all(dest.parent().unwrap())?;
    let tmp = dest.with_extension("json.tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(body.as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&tmp, &dest)
}
// load_pins: size-capped read → parse versioned JSON → empty on missing/bad
```

```rust
// editor.rs — keys the store must accept (do not change editor in this task)
/// Rel path → buffer and dirty baseline. Close drops the map; a commit drops one path's stack.
undo_files: Rc<RefCell<HashMap<PathBuf, FileUndo>>>,
```

## Ordered steps:
1. Choose one leaf under `worklist/` (for example `undo.json` or `worklist/undo/…`). Document it in `git-mgr-dir.md` next to `pins.json`.
2. Add path helper via `mgr::mgr_root(workdir).join("worklist").…` (same root as pins).
3. Define a small versioned JSON schema: map of rel-path → serializable undo/redo steps (plus any floor/cursor fields you need). Keep the schema documented in the module rustdoc.
4. Implement `load_*`: missing file → empty; size cap; bad version / parse → empty or explicit refuse (match pins / data trust style). Jail paths: refuse `.git` / `.git-mgr` escapes.
5. Implement `store_*`: `create_dir_all`, write temp, `sync_all`, atomic rename (copy `store_pins`).
6. Unit tests: empty default, round-trip one path, oversize refuse, path jail.
7. Smoke: call load/store from a tiny test or bin path only — no editor hooks yet.
````

#### Capture serializable undo history

````text
# Record serializable undo/redo beside GtkSourceView buffers

Summary: Keep a serializable per-file undo/redo stack next to each live buffer and flush it to the worklist undo store on a settled cadence.

Repo: git-manager (Rust / GTK).
Scope: EditorPane history capture + worklist flush + lifecycle clears. Do not redesign win.undo / win.redo accels; do not require restart restore in this task if capture+disk round-trip is proven in-process.

## Done when:
- Each path in `undo_files` maintains a serializable undo/redo history (GtkSourceBuffer history alone is not enough — it is not dumpable).
- Settled edits flush history through the worklist undo store (idle and/or autosave).
- `clear_undo_buffers`, `drop_undo_path`, `drop_committed_undo`, and `retarget_undo_paths` update both memory and disk.
- Existing Ctrl+Z / Ctrl+Y / header undo-redo still work within a session.
- Tests cover capture + store for at least one path and clear-on-commit/close/delete.

## Targets:
- Primary: `src/worktree/editor.rs` — `FileUndo`, `undo_files`, `load_file_buffer`, `reuse_file_buffer`, `edit_undo`, `edit_redo`, `watch_file_buffer`, `sync_undo_redo`, lifecycle helpers
- Policy (read, minimal change): `src/worktree/policy.rs` — `undo_retained`, `undo_redo_*`
- Store API: worklist undo module (sibling of `pins.rs`; must already exist on disk)
- Wiring to leave intact: `src/app/window/session_bind.rs` — `reload.undo` / `reload.redo` → `edit_undo` / `edit_redo`
- Tests: `src/worktree/editor_tests.rs` — extend near `show_file_reuse_keeps_the_undo_stack`, `per_file_undo_map_clears_on_commit_close_and_delete`

## Existing pattern to extend:

```rust
/// One path's undo stack. The load text is the undo floor; `original` is the dirty baseline.
struct FileUndo {
    buf: sourceview5::Buffer,
    /// Text from the irreversible load. Auto-save does not move this.
    floor: String,
    original: String,
    /// Mtime stamped at first load and after each successful write. `None` skips the clobber guard.
    mtime: Option<SystemTime>,
}

fn load_file_buffer(&self, rel: &Path, text: &str, language: Option<&sourceview5::Language>) {
    let buf = sourceview5::Buffer::builder().enable_undo(true).build();
    self.undo_files.borrow_mut().insert(
        rel.to_path_buf(),
        FileUndo {
            buf: buf.clone(),
            floor: String::new(),
            original: String::new(),
            mtime: None,
        },
    );
    buf.begin_irreversible_action();
    buf.set_text(&loaded);
    buf.end_irreversible_action();
    // entry.floor / entry.original = loaded
}

pub(crate) fn edit_undo(&self) {
    self.history_applying.set(true);
    let buf = self.live();
    if buf.can_undo() {
        buf.undo();
    }
    self.history_applying.set(false);
    self.sync_undo_redo();
}
```

```rust
// session_bind.rs — keep these call sites working
reload.undo.connect_activate(clone!(#[strong] reload, move |_, _| {
    reload.editor.edit_undo();
}));
reload.redo.connect_activate(clone!(#[strong] reload, move |_, _| {
    reload.editor.edit_redo();
}));
```

## Ordered steps:
1. Extend `FileUndo` (or a parallel map) with a serializable step list keyed by the same rel `PathBuf` as `undo_files`. Prefer text snapshots or compact edit ops — do not attempt to serialize GtkSourceBuffer internals.
2. On buffer `changed` (when not `history_applying`), append/update the custom stack so Undo/Redo can apply either via GTK or via your steps — pick one coherent model and stick to it for both directions.
3. Flush to the worklist undo store on idle after edits and/or on autosave; debounce so typing does not thrash disk.
4. Wire `clear_undo_buffers`, `drop_undo_path`, `drop_committed_undo`, and `retarget_undo_paths` to clear/rename disk entries as well as the in-memory map.
5. Keep `sync_undo_redo` / header sensitivity correct (`can_undo` / `can_redo` from the active model).
6. Tests: edit → flush → reload store map contains steps; commit/close/delete clears disk for those keys; rename retargets keys.
7. Smoke: edit file, Ctrl+Z / Ctrl+Y still work; quit is out of scope for this block if in-process store round-trip passes.
````

#### Restore undo after restart

````text
# Restore worklist undo history when reopening files

Summary: On open after restart, reload persisted worklist undo history so Undo/Redo continue for uncommitted work on that file.

Repo: git-manager (Rust / GTK).
Scope: Restore path in `load_file_buffer` / `show_file` using the worklist undo store and serializable history. Do not change pin JSON or Files-tree chrome.

## Done when:
- Quit with uncommitted edits → relaunch → open the same worktree/file → Undo/Redo restore prior steps for that work.
- Floor / original semantics match today’s in-session behavior (irreversible load floor; autosave does not move floor).
- Successful commit or close still clears persisted stacks for those paths.
- Test or scripted smoke covers simulated restart (store on disk → new EditorPane → open file → undo).

## Targets:
- Primary: `src/worktree/editor.rs` — `load_file_buffer`, `reuse_file_buffer`, `show_file`, `FileUndo`, `edit_undo`, `edit_redo`
- Store: worklist undo load API (sibling of `pins.rs`)
- Lifecycle already clearing disk: `clear_undo_buffers`, `drop_committed_undo`, `drop_undo_path`
- Tests: `src/worktree/editor_tests.rs`

## Existing pattern to extend:

```rust
fn load_file_buffer(&self, rel: &Path, text: &str, language: Option<&sourceview5::Language>) {
    let buf = sourceview5::Buffer::builder().enable_undo(true).build();
    // ...
    buf.begin_irreversible_action();
    buf.set_text(&loaded);
    buf.end_irreversible_action();
    // Today this wipes GTK history. After restore: load worklist undo for `rel`,
    // reinstall floor/original, then replay or install serializable steps so can_undo/can_redo match.
}
```

```rust
pub fn pins_path(workdir: &Path) -> PathBuf {
    mgr::mgr_root(workdir).join("worklist").join("pins.json")
}
// Mirror: load undo doc for workdir, then entry for `rel`
```

## Ordered steps:
1. In `load_file_buffer` (first open), after setting floor from file bytes, load the worklist undo entry for `rel` if present.
2. Reinstall serializable history into the live model (replay steps or seed custom stack). Ensure `edit_undo` / `edit_redo` and header flags reflect restored depth.
3. `reuse_file_buffer` keeps the in-memory entry as today; only first load after process start hits disk restore.
4. If file on disk no longer matches persisted floor (external edit), refuse or reset that path’s undo entry safely — do not silently clobber user text.
5. Confirm commit/close/delete paths already drop disk entries; fix any gap.
6. Test: write store fixture → construct editor → `show_file` → assert `can_undo` and undo returns prior text.
7. Smoke: real quit/relaunch on a dirty file; Ctrl+Z restores; after commit, reopen has empty undo.
````

---

## Phase 3 — Active file + conflict UX

**Status:** Complete

**Goal:** Reliable active-file updates and clear conflict resolution.

**Depends on:** Shared preview/diff chrome (pairs with toolbar polish).

**Done when:** Active-file updates are correct; conflicts are resolvable in-UI; GitHub Before/After toolbars match.

### Task prompts (Builder)

**Status:** Shipped — do not re-dispatch unless reopening.

Copy one fenced block at a time into a builder. Ship in order: toolbar → active-file refresh → conflict chrome (toolbar first is independently shippable).

#### GitHub Before / After toolbar consistency

````text
# Match GitHub Before and After preview header chrome

Summary: Make the Before pane header use the same linked circular toolbar language as After so the GitHub tab preview looks consistent.

Repo: git-manager (Rust / GTK).
Scope: Preview header adjacent/trailing chrome and CSS only (`preview_host.rs` / related styles). Do not change conflict wizard, staging semantics, or version restore actions.

## Done when:
- On GitHub file preview, Before and After header tool rows share the same visual pattern (height, linked circular controls, margins).
- Older / Newer / Open / Close and version/time-machine actions still appear where they do today when that mode is active.
- Clean GitHub diff (version bar hidden) no longer leaves Before looking empty next to After’s linked tools.

## Targets:
- Primary: `src/app/window/preview_host.rs` — `build_preview_pane`, `labeled_pane`, `version_bar`, `preview_diff_tools`, before/after trailing boxes
- Paint path: `src/app/window/history_list.rs` — `restore_change_preview` → `preview.show_sides`
- CSS: classes `.preview-pane-header`, `.preview-diff-tools`, `.file-versions-bar`, `.preview-before`, `.preview-after`

## Existing pattern to extend:

```rust
// preview_host.rs — Before and After get different adjacent + trailing widgets today
let (before_col, before_header, before_title) = labeled_pane(
    "Before",
    &before_scroll,
    Some(version_bar.upcast_ref()),
    Some(before_trailing.upcast_ref()),
);
let (after_col, after_header, after_title) = labeled_pane(
    "After",
    &after_scroll,
    Some(preview_diff_tools.upcast_ref()),
    Some(after_trailing.upcast_ref()),
);
```

```rust
// labeled_pane builds .preview-pane-header with title + adjacent + spacer + trailing
pub(crate) fn labeled_pane(
    title: &str,
    child: &impl IsA<gtk::Widget>,
    adjacent: Option<&gtk::Widget>,
    trailing: Option<&gtk::Widget>,
) -> (gtk::Box, gtk::Box, gtk::Label)
```

## Ordered steps:
1. Inventory Before adjacent (`version_bar` / `.file-versions-bar` step buttons) vs After adjacent (`preview_diff_tools` / `.linked` circular buttons) and both trailing action sets.
2. Restyle or rebuild Before’s visible tool row so idle GitHub diffs match After’s linked circular chrome (same min-height as `.preview-pane-header`).
3. Keep version Older/Newer behavior when the version bar is shown; do not drop Open/Close or restore actions from After trailing.
4. Align CSS so `.preview-before` and `.preview-after` headers share spacing and control shape language without breaking markdown split classes.
5. Smoke: GitHub tab clean diff — Before/After headers look matched; versions/time-machine mode — Older/Newer/Open/Close still work.
````

#### Active file refresh when disk advances

````text
# Refresh the active Files editor when disk content advances

Summary: Stop treating “already showing this path” as a hard skip so the open file reloads when disk bytes change and stays protected when the buffer is dirty.

Repo: git-manager (Rust / GTK).
Scope: Active-file open/refresh paths in Files tree + EditorPane. Do not change GitHub Before/After chrome or conflict write/stage APIs.

## Done when:
- External edit to the currently open file, then re-select that path (or a wired status refresh), shows the new disk bytes when the buffer is not dirty.
- Dirty buffer + diverged disk refuses overwrite and uses the existing “changed on disk” toast/guard behavior.
- Undo stack is preserved when reloaded content is unchanged; first-open vs reuse semantics stay coherent.

## Targets:
- Primary: `src/app/window/files_tree.rs` — `present_worktree_file` early return when `editor.shows(&file.rel)`
- Editor: `src/worktree/editor.rs` — `show_file`, `reuse_file_buffer`, `load_file_buffer`, `FileUndo.mtime`, dirty/clobber guard
- Related skip: `select_tree_path_apply` when same file + versions active (do not leave stale text)
- Status refresh: `refresh_changes` / sidebar paths that currently update preview/wizard but not `editor` for `current_rel`

## Existing pattern to extend:

```rust
// files_tree.rs — today: already-open path never reloads disk
if reload.editor.shows(&file.rel) {
    reload.content_host.set_visible_child_name("editor");
    reload.editor.apply_markdown_tools_preview();
    reload.editor.jump_pending_fragment();
    return;
}
```

```rust
// editor.rs — reuse keeps cached buffer and ignores newly loaded text
/// Install a buffer this path already has. The stored text and undo stack stay as they are.
fn reuse_file_buffer(&self, rel: &Path) -> bool {
    // … reinstalls FileUndo.buf; does not apply fresh disk `text` …
}
```

## Ordered steps:
1. In `present_worktree_file`, when `editor.shows(&rel)`, compare disk text/mtime to the live buffer (and dirty flag) instead of unconditional return.
2. If not dirty and disk advanced: reload via `show_file` / buffer replace path that updates floor/original appropriately; preserve undo only when content is identical.
3. If dirty and disk diverged: keep buffer, surface existing “This file changed on disk and was not saved.” (or equivalent) — do not silent-skip forever without feedback.
4. Audit `select_tree_path_apply` same-file+versions early return so it cannot strand stale editor text when versions are closed/inactive.
5. Optional: on `refresh_changes` when Files editor is focused and path is clean, offer the same reload check.
6. Tests or smoke: clean open → external write → re-click row → new bytes; dirty edit → external write → re-click → toast, buffer kept.
````

#### Conflict UI in preview-style chrome

````text
# Present merge conflicts with preview-style two-sided chrome

Summary: Show conflicted files with shared preview header chrome (Ours/Theirs or Changes/Current) while keeping Use ours / Use theirs / Write and stage on the existing `ConflictSides` data path.

Repo: git-manager (Rust / GTK).
Scope: Conflict presentation chrome in `files_changes.rs` / preview helpers. Keep `git::load_conflict_sides` and `git::write_resolution`. Do not redesign GitHub tab staging lists.

## Done when:
- With merge conflicts active, picking a conflicted path shows a two-sided compare using `labeled_pane`-style headers (not only the old three-pane wizard look).
- Binary conflicts still use the binary page.
- Use ours / Use theirs / Write and stage still fill `result_buf` and call `write_resolution`, then advance via `refresh_conflicts`.
- Ancestor/result editing remains available where the current wizard already exposes Result.

## Targets:
- Primary: `src/app/window/files_changes.rs` — `ConflictsPane`, `conflict_source_view`, `fill_result_from_side`, `show_conflict_file`, confirm write
- Data: `src/git/conflict.rs` — `ConflictSides`, `load_conflict_sides`, `write_resolution`, `merge_in_progress`
- Header pattern: `src/app/window/preview_host.rs` — `labeled_pane`
- Layout switch: `src/app/window/sidebar.rs` — `sync_changes_layout` → `"wizard"` when `status.has_conflicts()`
- Bind: `src/app/window/session_bind.rs` — conflict row/buttons

## Existing pattern to extend:

```rust
// conflict.rs
pub struct ConflictSides {
    pub path: String,
    pub ours: Option<String>,
    pub theirs: Option<String>,
    pub ancestor: Option<String>,
    pub result: Option<String>,
    pub binary: bool,
}
```

```rust
// files_changes.rs — current three-pane wizard
let ours_view = conflict_source_view(&ours_buf, false);
let theirs_view = conflict_source_view(&theirs_buf, false);
let result_view = conflict_source_view(&result_buf, true);
sides.append(&labeled_conflict_view("Ours", &ours_view));
sides.append(&labeled_conflict_view("Theirs", &theirs_view));
editor.append(&labeled_conflict_view("Result", &result_view));
// Use ours / Use theirs / Write and stage…
```

```rust
pub(crate) fn fill_result_from_side(reload: &HistoryReload, ours: bool) {
    // copies sides.ours or sides.theirs into result_buf
    reload.conflicts.result_buf.set_text(text);
}
```

## Ordered steps:
1. Reuse `labeled_pane` (or extract a shared header helper) so Ours/Theirs (or Changes/Current) match preview header height/CSS.
2. Keep `conflict_source_view` for buffers; map `ConflictSides.ours` / `.theirs` into the two panes; keep Result editable (below or as After-equivalent).
3. Wire existing buttons to `fill_result_from_side` and `write_resolution` unchanged.
4. Preserve stack pages `pick` / `binary` / `editor`; binary path must not use text panes.
5. Ensure `sync_changes_layout` still switches sidebar/content to wizard when `has_conflicts()`, then `refresh_conflicts` after a successful write.
6. Smoke: start merge with text conflict → open path → headers look like preview → Use ours → Write and stage → conflict clears; binary conflict still shows binary page.
````

---

## Phase 4 — Repository Manager + `.git-mgr/data`

**Goal:** Editable local/GitHub data plane; use the empty GitHub preview pane.

**Depends on:** Preview pane patterns from Phase 3 helpful, not hard-blocked.

**Done when:** Data is syncable and editable; GitHub tab preview (Ctrl+2) is used productively.

### Repository Manager enhancement

- Need to explore adding new features for local and GitHub data. The idea is to make use of the `.git-mgr/data` features for sync data with GitHub but also have useful data that can be edited.
- Add features to make use of the empty preview pane while in the `GitHub` tab (Ctrl+2).

---

## Phase 5 — Repository icons

**Goal:** Per-repo icons with a standard `.svg` convention.

**Depends on:** Phase 4 (`.git-mgr/data` and preview).

**Done when:** Icon appears from convention, data, picker, or README path as designed.

### Repository icon feature

- Repository icons
  - Icons will require a `.svg` file with a consistent and standard file name (this should be structured and replace the GitHub or Git Manager icon automatically if present). For any repositories that are not cloned but reside on GitHub should retrieve the icon data if present in the `.git-mgr/data` directory.
  - The icon should be a button that a user can manually look for a file and select it, and programmatically will change the icon within the application. OR...
  - There should be a change icon button placed at the top right, which will open a readme file (in preview only) within the right file preview pane. Within the readme file has concise information of how to populate an icon and any other relevant information. It also should include in code block markdown AI prompt, this way AI can do the work of creating and or implementing the icon for the user.

---

## Phase 6 — Archive / export

**Status:** Active — program [archive-export-v1](../plan/archive-export-v1/) (B11 shipped; B12–B13 remain)

**Goal:** Archive a repository; export one portable compressed file.

**Depends on:** Clear repo identity (Phases 4–5 help).

**Done when:** User can archive and export a portable package.

**Program:** [docs/plan/archive-export-v1/](../plan/archive-export-v1/) — Export A0–A5 and Archive + Center B0–B11 shipped. B12–B13 remain. Do **not** `git mv` the annex yet.  
**Coder prompts:** [A-export.md](../plan/archive-export-v1/prompts/A-export.md) (Export A0–A3) · [B7.md](../plan/archive-export-v1/prompts/B7.md) (manifest + freshness)

### Repository archive, export

- Archive is a feature that will allow a user to archive a repository
- Export will function as a single portable compressed file
- Locked decisions (Shaine, 2026-10-05) and slice trackers live in the program annex (OOO + a0–a3 / b0–b4).

---

## Phase 7 — Media viewers

**Goal:** Native viewers for images, archives, then video (smallest to largest).

**Depends on:** File/preview surfaces from earlier phases.

**Done when:** Image zoom works; archives preview and copy; video plays with broad codecs.

### Image viewing — double-click zoom

- For all image viewing Double click to zoom in to 100% or full screen and double click to fit to window / default size.

### Compress `*.zip`, `*.7zip`, `*.rar`

- Need to add compress file support to extract or view.
  - While viewing compressed files, this should be all native in Rust which allows a user to preview data within an archive and copy and paste data directly into the `file` box.

### Video playback

- Add video playback support natively in Rust language. This should use something secure but close to the performance of FFMPEG or MPV with broad video codec support and fast navigation.

---

## Phase 8 — Bug fix

**Goal:** Track defects once specified; slot each into the matching phase.

**Depends on:** Issue description.

**Done when:** Each issue has a description and an owner phase.

**Living list:** [bugs.md](./bugs.md) — add defects as found; revisit after Phases 6 and 7.

### Issue 1

*(stub — moved to bugs.md; add new rows there)*
