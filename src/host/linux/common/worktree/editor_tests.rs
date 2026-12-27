use std::path::{Path, PathBuf};

use gtk::prelude::WidgetExt;

use super::*;
use crate::preview::markdown::MdInline;

#[gtk::test]
fn source_update_closes_saved_buffers_but_keeps_dirty_ones() {
    adw::init().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git2::Repository::init(root).unwrap();
    let rel = Path::new("note.txt");
    std::fs::write(root.join(rel), "original\n").unwrap();
    let pane = EditorPane::new(None);
    pane.show_file(rel, "note.txt", None, "original\n", rel, Some(root));
    pane.set_buffer_text_for_test("unsaved\n");
    assert!(pane.close_saved_buffers_for_source_update().is_err());
    assert_eq!(pane.buffer_text(), "unsaved\n");
    assert!(!crate::git::test_repair_lock_can_be_acquired(root));
    pane.set_buffer_text_for_test("original\n");
    assert!(pane.close_saved_buffers_for_source_update().is_ok());
    assert!(pane.current_rel().is_none());
    assert!(crate::git::test_repair_lock_can_be_acquired(root));
    assert_eq!(std::fs::read(root.join(rel)).unwrap(), b"original\n");
}

#[gtk::test]
fn open_files_drop_older_buffers_while_the_window_stays_focused() {
    adw::init().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git2::Repository::init(root).unwrap();
    let pane = EditorPane::new(None);
    let names = [
        "a.txt", "b.txt", "c.txt", "d.txt", "e.txt", "f.txt", "g.txt", "h.txt", "i.txt",
    ];
    for (index, name) in names.iter().enumerate() {
        let rel = PathBuf::from(name);
        let text = format!("{name}\n");
        std::fs::write(root.join(&rel), &text).unwrap();
        pane.show_file(&rel, name, None, &text, &rel, Some(root));
        if index == 0 {
            pane.set_buffer_text_for_test("edited\n");
        }
    }
    let map = pane.undo_files.borrow();
    assert!(
        !map.contains_key(Path::new("b.txt")),
        "older file buffers must leave memory while the open file stays"
    );
    assert!(
        map.contains_key(Path::new("a.txt")),
        "an edited file stays in memory"
    );
    assert!(
        map.contains_key(Path::new("i.txt")),
        "the open file stays in memory"
    );
    assert!(
        map.len() <= 8,
        "live file buffers stay capped, got {}",
        map.len()
    );
}

#[gtk::test]
fn empty_selection_drops_a_clean_file_and_keeps_an_edit() {
    adw::init().unwrap();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git2::Repository::init(root).unwrap();
    let pane = EditorPane::new(None);
    let dirty = Path::new("dirty.txt");
    let clean = Path::new("clean.txt");
    std::fs::write(root.join(dirty), "saved\n").unwrap();
    std::fs::write(root.join(clean), "clean\n").unwrap();
    pane.show_file(dirty, "dirty.txt", None, "saved\n", dirty, Some(root));
    pane.set_buffer_text_for_test("edited\n");
    pane.show_file(clean, "clean.txt", None, "clean\n", clean, Some(root));
    pane.show_none("Repository data", "");
    assert!(
        !pane.undo_files.borrow().contains_key(clean),
        "an empty Files selection must drop a clean file"
    );
    assert!(
        pane.undo_files.borrow().contains_key(dirty),
        "a file with unsaved edits stays"
    );
}

#[gtk::test]
fn offscreen_markdown_preview_drops_its_widgets() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().unwrap();
    let root = tmp.path();
    git2::Repository::init(root).unwrap();
    std::fs::write(root.join("README.md"), "# Title\n\nA paragraph.\n").unwrap();
    let reload = crate::window::center_open::test_reload();
    *reload.opened_repo.borrow_mut() = Some(root.to_path_buf());
    let rel = Path::new("README.md");
    let text = "# Title\n\nA paragraph.\n";
    reload
        .editor
        .show_file(rel, "README.md", None, text, rel, Some(root));
    reload.changes.tree_current.replace(Some(rel.to_path_buf()));
    reload.changes.tree_picks.replace(vec![rel.to_path_buf()]);
    if let Some(root) = reload.editor.stack.root() {
        root.set_visible(true);
    }
    crate::host::linux::common::markdown::preview::fill_markdown_preview(
        &reload.editor.md_box,
        text,
        &reload.editor.md_nav,
    );
    assert!(
        preview_box_has_body(&reload.editor.md_box),
        "setup: the preview has widgets"
    );
    reload.content_host.set_visible_child_name("preview");
    reload.editor.drop_offscreen_markdown_paint(false);
    assert!(
        !preview_box_has_body(&reload.editor.md_box),
        "a markdown preview that is off screen must drop its widgets"
    );
    assert!(
        reload.editor.md_nav.painted_blocks.borrow().is_empty(),
        "an off-screen preview must drop its parsed blocks"
    );
    crate::host::linux::common::ui::files_tree::show_repository_editor(&reload);
    assert!(
        preview_box_has_body(&reload.editor.md_box),
        "showing the file again must bring the preview back"
    );
}

#[gtk::test]
fn open_worktree_editor_excludes_repair_until_buffers_are_cleared() {
    adw::init().expect("adw");
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    git2::Repository::init(root).expect("repo");
    let rel = Path::new("note.txt");
    std::fs::write(root.join(rel), "original\n").expect("file");
    let pane = EditorPane::new(None);
    pane.show_file(rel, "note.txt", None, "original\n", rel, Some(root));
    pane.set_buffer_text_for_test("unsaved\n");
    assert!(pane.is_dirty());
    assert!(
        !crate::git::test_repair_lock_can_be_acquired(root),
        "repair must not acquire its lock while an editor retains a buffer"
    );
    assert!(
        !std::process::Command::new("flock")
            .args(["-n", "-x"])
            .arg(root)
            .arg("true")
            .status()
            .expect("flock")
            .success(),
        "another process must not acquire the exclusive worktree lease"
    );
    pane.show_none("Closed", "");
    pane.clear_undo_buffers();
    assert!(
        crate::git::test_repair_lock_can_be_acquired(root),
        "repair lock must be available after editor buffers are cleared"
    );
}

#[gtk::test]
fn repair_lease_blocks_editor_open_and_compare_buffers_hold_lease() {
    adw::init().expect("adw");
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    git2::Repository::init(root).expect("repo");
    let pane = EditorPane::new(None);
    let left = Path::new("left.txt");
    let right = Path::new("right.txt");
    crate::git::with_repair_lock_for_test(root, || {
        pane.show_file(left, "left.txt", None, "left", left, Some(root));
        assert!(
            pane.current_rel().is_none(),
            "editor must not open during repair"
        );
        pane.show_compare_files(
            left,
            "left.txt",
            None,
            "left",
            right,
            "right.txt",
            None,
            "right",
            Some(root),
        );
        assert!(
            !pane.compare_showing(),
            "compare must not open during repair"
        );
    });
    pane.show_compare_files(
        left,
        "left.txt",
        None,
        "left",
        right,
        "right.txt",
        None,
        "right",
        Some(root),
    );
    assert!(pane.compare_showing());
    assert!(!crate::git::test_repair_lock_can_be_acquired(root));
    pane.show_none("Closed", "");
    pane.clear_undo_buffers();
    assert!(crate::git::test_repair_lock_can_be_acquired(root));
}

#[gtk::test]
fn different_worktree_replaces_the_editor_lease() {
    adw::init().expect("adw");
    let first = tempfile::tempdir().expect("first");
    let second = tempfile::tempdir().expect("second");
    git2::Repository::init(first.path()).expect("first repo");
    git2::Repository::init(second.path()).expect("second repo");
    let pane = EditorPane::new(None);
    let first_rel = Path::new("first.txt");
    let second_rel = Path::new("second.txt");
    pane.show_file(
        first_rel,
        "first.txt",
        None,
        "first\n",
        first_rel,
        Some(first.path()),
    );
    assert_eq!(pane.buffer_text(), "first\n");
    assert!(!crate::git::test_repair_lock_can_be_acquired(first.path()));
    pane.show_file(
        second_rel,
        "second.txt",
        None,
        "second\n",
        second_rel,
        Some(second.path()),
    );
    assert_eq!(
        pane.buffer_text(),
        "second\n",
        "a different worktree must open on its own lease"
    );
    assert!(
        crate::git::test_repair_lock_can_be_acquired(first.path()),
        "opening another worktree must release the previous lease"
    );
    assert!(
        !crate::git::test_repair_lock_can_be_acquired(second.path()),
        "the editor must lock the worktree it opened"
    );

    let parent = tempfile::tempdir().expect("parent");
    let root = parent.path().join("repo");
    std::fs::create_dir(&root).expect("repo dir");
    git2::Repository::init(&root).expect("repo");
    let kept = Path::new("kept.txt");
    let replaced = EditorPane::new(None);
    replaced.show_file(kept, "kept.txt", None, "original\n", kept, Some(&root));
    assert_eq!(replaced.buffer_text(), "original\n");
    let moved = parent.path().join("moved");
    std::fs::rename(&root, &moved).expect("rename");
    std::fs::create_dir(&root).expect("new dir");
    git2::Repository::init(&root).expect("new repo");
    replaced.show_file(kept, "kept.txt", None, "other\n", kept, Some(&root));
    assert_eq!(
        replaced.buffer_text(),
        "original\n",
        "a replaced directory must not take the open buffer"
    );
    assert!(
        !crate::git::test_repair_lock_can_be_acquired(&moved),
        "the editor must keep the lease on the directory it opened"
    );
    assert!(
        crate::git::test_repair_lock_can_be_acquired(&root),
        "the replacement directory must stay unlocked"
    );
}

#[gtk::test]
fn clear_undo_buffers_drops_the_worktree_lease_while_compare_is_open() {
    adw::init().expect("adw");
    let first = tempfile::tempdir().expect("first");
    let second = tempfile::tempdir().expect("second");
    git2::Repository::init(first.path()).expect("first repo");
    git2::Repository::init(second.path()).expect("second repo");
    let pane = EditorPane::new(None);
    let left = Path::new("left.txt");
    let right = Path::new("right.txt");
    pane.show_compare_files(
        left,
        "left.txt",
        None,
        "left",
        right,
        "right.txt",
        None,
        "right",
        Some(first.path()),
    );
    assert!(pane.compare_showing());
    assert!(!crate::git::test_repair_lock_can_be_acquired(first.path()));
    pane.clear_undo_buffers();
    assert!(
        crate::git::test_repair_lock_can_be_acquired(first.path()),
        "close must drop the worktree lease while compare is open"
    );
    pane.show_file(left, "left.txt", None, "next\n", left, Some(second.path()));
    assert_eq!(pane.buffer_text(), "next\n");
    assert!(crate::git::test_repair_lock_can_be_acquired(first.path()));
    assert!(!crate::git::test_repair_lock_can_be_acquired(second.path()));
}

fn save_failure_logged(root: &Path, state: &Path) -> bool {
    fn dir_has_save_failed(dir: &Path) -> bool {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return false;
        };
        entries.flatten().any(|entry| {
            std::fs::read_to_string(entry.path()).is_ok_and(|text| text.contains("save-failed"))
        })
    }
    dir_has_save_failed(&root.join(".git-mgr").join("log"))
        || dir_has_save_failed(&state.join("git-manager").join("log"))
}

/// Two files side by side, with the main buffer edited away from its saved text.
fn two_file_compare() -> (
    tempfile::TempDir,
    crate::window::session::HistoryReload,
    PathBuf,
) {
    let root = tempfile::tempdir().expect("temp");
    let repo = root.path();
    git2::Repository::init(repo).expect("repo");
    let left = PathBuf::from("left.txt");
    let right = PathBuf::from("right.txt");
    std::fs::write(repo.join(&left), "saved\n").expect("left");
    std::fs::write(repo.join(&right), "other\n").expect("right");
    let reload = crate::window::center_open::test_reload();
    *reload.opened_repo.borrow_mut() = Some(repo.to_path_buf());
    reload
        .editor
        .show_file(&left, "left.txt", None, "saved\n", &left, Some(repo));
    reload.editor.set_buffer_text_for_test("edited\n");
    reload
        .changes
        .tree_picks
        .replace(vec![left.clone(), right.clone()]);
    crate::host::linux::common::ui::files_tree::show_tree_picks_preview(&reload);
    assert!(
        reload.editor.compare_showing(),
        "setup: two files are side by side"
    );
    assert!(
        reload.editor.is_dirty(),
        "setup: the editor has unsaved text"
    );
    assert_eq!(
        reload.editor.current_rel().as_deref(),
        Some(left.as_path()),
        "setup: compare keeps the left file"
    );
    reload.stack.set_visible_child_name("open");
    crate::window::files_changes::show_branch_line_total(&reload, Some((139, 24)));
    assert!(
        reload.branch_diff.get_visible(),
        "setup shows Recent changes"
    );
    (root, reload, left)
}

#[gtk::test]
fn close_repository_releases_markdown_before_next_frame() {
    let _windows = crate::test_support::window_permit();
    let root = tempfile::tempdir().unwrap();
    git2::Repository::init(root.path()).unwrap();
    let reload = crate::window::center_open::test_reload();
    reload.opened_repo.replace(Some(root.path().to_path_buf()));
    let rel = Path::new("README.md");
    reload.editor.show_file(
        rel,
        "README.md",
        None,
        "# Title\n\nSome text.\n",
        rel,
        Some(root.path()),
    );
    let buffer = reload.editor.view.buffer().downgrade();
    crate::host::linux::common::ui::files_tree::unload_repository(&reload);
    assert!(
        buffer.upgrade().is_none(),
        "closed file buffer is still alive"
    );
}

#[gtk::test]
fn removed_worklist_row_releases_copy_button() {
    adw::init().unwrap();
    let pane = EditorPane::new(None);
    pane.fill_edited_rows(&[EditedFileMenuRow {
        rel: "README.md".into(),
        label: "README.md".into(),
        current: false,
        pinned: false,
        highlight: false,
    }]);
    let row = pane.edited_rows.first_child().unwrap();
    let copy = row
        .first_child()
        .unwrap()
        .next_sibling()
        .unwrap()
        .downgrade();
    drop(row);
    pane.fill_edited_rows(&[]);
    assert!(
        copy.upgrade().is_none(),
        "discarded copy button is still alive"
    );
}

#[gtk::test]
fn discarded_markdown_labels_release_preview_state() {
    adw::init().unwrap();
    let pane = EditorPane::new(None);
    let mut nav = pane.md_nav.clone();
    nav.y_cache = Rc::default();
    nav.fill_scroll.set(crate::editor::PreviewFillScroll::Leave);
    let cache = Rc::downgrade(&nav.y_cache);
    crate::host::linux::common::markdown::preview::fill_markdown_preview(
        &nav.md_box,
        "A paragraph.\n",
        &nav,
    );
    assert!(preview_box_has_body(&nav.md_box));
    clear_box(&nav.md_box);
    drop(nav);
    assert!(
        cache.upgrade().is_none(),
        "discarded label retained preview"
    );
}

#[gtk::test]
fn close_repository_releases_markdown_columns() {
    let _windows = crate::test_support::window_permit();
    let root = tempfile::tempdir().unwrap();
    git2::Repository::init(root.path()).unwrap();
    let reload = crate::window::center_open::test_reload();
    reload.opened_repo.replace(Some(root.path().to_path_buf()));
    let pane = &reload.editor;
    pane.show_compare_files(
        Path::new("AGENTS.md"),
        "AGENTS.md",
        None,
        "# Instructions\n\nFirst file\n",
        Path::new("CHANGELOG.md"),
        "CHANGELOG.md",
        None,
        "# Changes\n\nSecond file\n",
        Some(root.path()),
    );
    let columns = [&pane.compare_left_md_nav, &pane.compare_right_md_nav];
    for nav in columns {
        assert!(!nav.source.borrow().is_empty());
        assert!(!nav.painted_blocks.borrow().is_empty());
    }
    crate::host::linux::common::ui::files_tree::unload_repository(&reload);
    for nav in columns {
        assert_eq!(nav.source.borrow().capacity(), 0, "closed Markdown source");
        assert_eq!(nav.painted_blocks.borrow().capacity(), 0, "closed blocks");
        assert!(nav.headings.borrow().is_empty());
        assert!(nav.heading_at.borrow().is_empty());
        assert!(nav.y_cache.borrow().is_none());
    }
}

#[gtk::test]
fn close_repository_with_two_files_leaves_the_empty_page() {
    let _windows = crate::test_support::window_permit();
    let (root, reload, _left) = two_file_compare();
    let state = tempfile::tempdir().expect("state");
    crate::window::close_guard::set_log_dirs_for_test(Some(state.path().as_os_str()), None);
    // The buffer still differs, and no file path is open. Close used to stop here.
    reload.editor.current_rel.borrow_mut().take();
    assert!(
        reload.editor.current_rel().is_none(),
        "setup: no file is open"
    );
    assert!(
        reload.editor.is_dirty(),
        "setup: detached text stays unsaved"
    );
    crate::host::linux::common::ui::files_tree::request_leave_editor(
        &reload,
        crate::host::linux::common::ui::files_tree::PendingLeave::CloseRepo,
    );
    assert_eq!(
        reload.stack.visible_child_name().as_deref(),
        Some("empty"),
        "Close Repository must leave the empty page"
    );
    assert!(
        !reload.branch_diff.get_visible(),
        "Close Repository must hide Recent changes"
    );
    assert!(
        !reload.editor.is_dirty(),
        "Close Repository must leave the editor clean"
    );
    assert!(
        reload.changes.tree_picks.borrow().is_empty(),
        "Close Repository must clear the two-file selection"
    );
    assert!(
        !save_failure_logged(root.path(), state.path()),
        "Close Repository must not write a save-failure log"
    );
    crate::window::close_guard::clear_log_dirs_for_test();
}

#[gtk::test]
fn window_close_after_two_file_close_does_not_report_no_file() {
    let _windows = crate::test_support::window_permit();
    let (root, reload, _left) = two_file_compare();
    let state = tempfile::tempdir().expect("state");
    crate::window::close_guard::set_log_dirs_for_test(Some(state.path().as_os_str()), None);
    reload.editor.current_rel.borrow_mut().take();
    crate::host::linux::common::ui::files_tree::request_leave_editor(
        &reload,
        crate::host::linux::common::ui::files_tree::PendingLeave::CloseRepo,
    );
    let save = crate::host::linux::common::ui::files_tree::try_save_editor_file(&reload);
    assert!(
        matches!(
            save,
            crate::host::linux::common::ui::files_tree::EditorSave::Nothing
        ),
        "closing the window must not report that no file is open"
    );
    assert!(
        reload.opened_repo.borrow().is_none(),
        "Close Repository must finish before the window closes"
    );
    let window = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
        .expect("window");
    let propagation = crate::window::close_guard::on_close_request(&reload, &window);
    assert_eq!(
        propagation,
        gtk::glib::Propagation::Proceed,
        "the window close must proceed"
    );
    assert!(
        !save_failure_logged(root.path(), state.path()),
        "the window close must not write a save-failure log"
    );
    crate::window::close_guard::clear_log_dirs_for_test();
}

#[test]
fn helper_keeps_left_buttons_and_leaves_the_rest_under_the_ellipsis() {
    use super::md_helper::{helper_inline_count, helper_width_px, HELPER_BUTTONS, HELPER_SLOT_PX};
    assert_eq!(helper_inline_count(0), 0);
    assert_eq!(helper_inline_count(HELPER_SLOT_PX), 0);
    assert_eq!(helper_inline_count(HELPER_SLOT_PX * 2), 1);
    let full = HELPER_SLOT_PX * i32::try_from(HELPER_BUTTONS).unwrap_or(0);
    assert_eq!(helper_inline_count(full), HELPER_BUTTONS);
    assert_eq!(helper_inline_count(full - 1), HELPER_BUTTONS - 2);
    assert_eq!(helper_width_px(0), HELPER_SLOT_PX);
    assert_eq!(helper_width_px(1), HELPER_SLOT_PX * 2);
    assert_eq!(helper_width_px(HELPER_BUTTONS), full);
    use super::md_helper::inline_that_fit;
    assert_eq!(inline_that_fit(100, &[30, 30, 30], 20), 3);
    assert_eq!(inline_that_fit(40, &[20, 20, 20], 10), 1);
    assert_eq!(inline_that_fit(34, &[34, 34], 34), 0);
}

#[test]
fn helper_stays_in_the_header_until_the_half_settles() {
    let helper = include_str!("../markdown/helper.rs");
    let sync_at = helper.find("pub(crate) fn sync").expect("sync");
    let sync_end = helper[sync_at..]
        .find("\nfn editor_on_screen")
        .expect("sync ends");
    let sync = &helper[sync_at..sync_at + sync_end];
    assert!(sync.contains("group.set_visible(show)"));
    assert!(
        !sync.contains("settled_column.set(None)"),
        "sync clears the editor half and hides the helper on every open"
    );
    let editor = include_str!("editor.rs");
    let undo = editor.find("fn sync_undo_redo").expect("undo");
    let undo_body = &editor[undo..undo + 1400];
    assert!(undo_body.contains("let mapped = show"));
    assert!(undo_body.contains("half_ready"));
}

#[test]
fn overlay_size_never_asks_gtk_for_zero() {
    use super::md_helper::overlay_size;
    assert_eq!(overlay_size(0, 0), (1, 1));
    assert_eq!(overlay_size(182, 34), (182, 34));
    assert_eq!(overlay_size(-12, 0), (1, 1));
}

#[test]
fn split_chrome_sits_inside_the_editor_half() {
    use super::md_helper::split_chrome_place;
    use super::split_editor_rect;
    let half = split_editor_rect(1000, 0.0, false, 84).expect("editor half");
    assert_eq!(half, (500, 500));
    assert_eq!(split_editor_rect(1000, 0.0, true, 84), None);
    assert_eq!(split_editor_rect(1000, 1.0, false, 84), None);
    let place = split_chrome_place(Some(half), 160, Some(900), 8, 38);
    assert!(!place.hidden);
    assert!(place.pill_ok);
    assert_eq!(place.undo_x, 508);
    assert_eq!(place.redo_x, 546);
    assert!(place.pill_x > 546, "the pill sits on the seam");
    assert!(place.pill_x + 160 <= 900);
    assert!(split_chrome_place(None, 160, None, 8, 38).hidden);
}

#[test]
fn split_pill_waits_for_two_column_samples_and_keeps_buttons() {
    use super::md_helper::{note_column_sample, pill_hides_on_room};
    let (prev, hits, settled) = note_column_sample(None, 0, Some((500, 400)));
    assert!(!settled);
    assert_eq!(hits, 0);
    let (_, hits, settled) = note_column_sample(prev, hits, Some((500, 400)));
    assert!(settled);
    assert_eq!(hits, 1);
    let (_, _, settled) = note_column_sample(Some((500, 400)), 1, Some((0, 1000)));
    assert!(!settled, "a full-header sample must not count as settled");
    assert!(pill_hides_on_room(0));
    assert!(!pill_hides_on_room(200));
}

#[test]
fn split_pill_stays_hidden_until_the_editor_column_exists() {
    use super::md_helper::{centered_pill_x, pill_overlay_place};
    let early = pill_overlay_place(1000, 40, 80, 34, true, Some((0, 1000)), None);
    assert!(early.hidden, "a full-header column centered the pill");
    assert_eq!(early.kept, None);
    assert_eq!((early.x, early.y, early.w, early.h), (0, 0, 0, 0));
    let missing = pill_overlay_place(1000, 40, 80, 34, true, None, None);
    assert!(missing.hidden);
    assert_ne!(missing.x, (1000 - 80) / 2);
    let kept = pill_overlay_place(1000, 40, 80, 34, true, Some((0, 1000)), Some((500, 500)));
    assert!(!kept.hidden);
    assert_eq!(kept.kept, Some((500, 500)));
    assert_eq!(kept.x, centered_pill_x(500, 500, 80));
    let half = pill_overlay_place(1000, 40, 80, 34, true, Some((500, 500)), None);
    assert!(!half.hidden);
    assert_eq!(half.kept, Some((500, 500)));
    assert_eq!(half.x, centered_pill_x(500, 500, 80));
}

#[test]
fn split_pill_skips_a_column_as_wide_as_the_header() {
    use super::md_helper::{centered_pill_x, split_pill_column};
    assert_eq!(
        split_pill_column(1000, 0, 1000),
        None,
        "a full-header column centered the pill on the split"
    );
    let (x, w) = split_pill_column(1000, 500, 500).expect("editor half");
    assert_eq!(centered_pill_x(x, w, 40), 730);
    let helper = include_str!("../markdown/helper.rs");
    let at = helper
        .find("fn show_helper_menu")
        .expect("show_helper_menu");
    let end = helper[at..].find("\nfn ").expect("show_helper_menu ends");
    let body = &helper[at..at + end];
    assert!(
        !body.contains("idle_add_local_once"),
        "show_helper_menu maps a popup on an idle while another grab is up"
    );
    assert!(
        body.contains("helper_popup_ready"),
        "show_helper_menu maps a second menu while one is visible"
    );
    let editor = include_str!("editor.rs");
    assert!(
        editor.contains("pill_overlay_place"),
        "the header still centers a full-width Split column"
    );
    let place = editor
        .find("child.has_css_class(\"md-helper\")")
        .expect("helper place");
    let body = &editor[place..place + 900];
    assert!(
        !body.contains("return None"),
        "a missing column returns None and GTK centers the overlay"
    );
}

#[test]
fn helper_split_center_uses_the_editor_column() {
    use super::md_helper::helper_editor_span;
    // Header 1000. Split's preview column is 500, so the center is the editor half.
    assert_eq!(
        helper_editor_span(1000, 500),
        (500, 500),
        "Split center used the full header width"
    );
    // Editor-only has one column.
    assert_eq!(helper_editor_span(1000, 0), (0, 1000));
    // Markdown Map gutter 192. The editor is the right half of what remains.
    let gutter = 192;
    let doc = 1000 - gutter;
    let preview = gutter + doc / 2;
    assert_eq!(helper_editor_span(1000, preview), (preview, 1000 - preview));
    let helper = include_str!("../markdown/helper.rs");
    let at = helper.find("fn center_in_free(").expect("center_in_free");
    let end = helper[at..].find("\nfn leading_px").expect("leading");
    let body = &helper[at..at + end];
    assert!(
        body.contains("helper_editor_span") && body.contains("preview_column_px"),
        "center_in_free does not subtract the preview width from the header"
    );
    let preview = helper.find("fn preview_column_px").expect("preview column");
    let preview_body = &helper[preview..preview + 700];
    assert!(
        preview_body.contains("view_wrap_host") && !preview_body.contains("md_split_half_width"),
        "preview width must come from the live editor allocation, not half width"
    );
}

#[test]
fn helper_center_uses_the_live_editor_column_not_half_width() {
    fn without_line_comments(source: &str) -> String {
        source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }
    let helper = without_line_comments(include_str!("../markdown/helper.rs"));
    let at = helper.find("fn preview_column_px").expect("preview column");
    let end = helper[at..].find("\nfn ").expect("following fn");
    let body = &helper[at..at + end];
    assert!(
        body.contains("view_wrap_host"),
        "center must read the live Editor column"
    );
    assert!(
        !body.contains("md_split_half_width") && !body.contains("slack"),
        "preview_column_px still falls back to half width when the editor is more than 8 px off the header"
    );
}

#[test]
fn helper_is_centered_and_reserves_undo_before_overflow() {
    let helper = include_str!("../markdown/helper.rs");
    assert!(
        helper.contains("set_halign(gtk::Align::Center)") && helper.contains("set_hexpand(true)"),
        "the helper is centered (halign center) in the free header space"
    );
    let fit_at = helper.find("fn fit(").expect("fit");
    let fit_end = helper[fit_at..]
        .find("\nfn ")
        .expect("fit ends before the next function");
    let fit = &helper[fit_at..fit_at + fit_end];
    let overflow_at = fit.find("helper_inline_count").expect("overflow count");
    let before = &fit[..overflow_at];
    assert!(
        before.contains("undo_px") && before.contains("redo_px"),
        "Undo and Redo widths are reserved before the overflow count"
    );
    assert!(
        fit.contains("map_px"),
        "a Markdown Map toggle must measure again and must not skip on the old overflow count"
    );
}

fn unparent_helper_popovers(widget: &gtk::Widget) {
    use gtk::prelude::*;
    let mut child = widget.first_child();
    while let Some(node) = child {
        let next = node.next_sibling();
        unparent_helper_popovers(&node);
        if node.downcast_ref::<gtk::Popover>().is_some() {
            node.unparent();
        }
        child = next;
    }
}

fn present_helper_bar(bar: &gtk::Box, width: i32) -> crate::test_support::TestWindow {
    let win = gtk::Window::new();
    win.set_default_size(width, 48);
    win.set_child(Some(bar));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    let mapped = bar.clone();
    crate::test_support::pump_until("the helper slot is allocated", move || {
        mapped.is_mapped() && mapped.width() > 1
    });
    crate::test_support::layout_now(&win);
    win
}

/// The pill's midpoint is the slot's midpoint. A pack-start group sits on the left edge.
#[gtk::test]
fn helper_pill_sits_in_the_middle_of_the_editor_slot() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    adw::init().expect("adw");
    let chrome = super::md_helper::build();
    chrome.group.set_visible(true);
    chrome.center.set_visible(true);
    let path = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    path.set_size_request(160, 34);
    let mode = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mode.set_size_request(120, 34);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.append(&path);
    bar.append(&chrome.center);
    bar.append(&mode);
    let _win = present_helper_bar(&bar, 900);
    let center_w = chrome.center.width();
    let group_w = chrome.group.width();
    assert!(
        center_w > group_w + 40,
        "the slot is {center_w}px and the pill is {group_w}px, so there is no room to center"
    );
    let bounds = chrome
        .group
        .compute_bounds(&chrome.center)
        .expect("pill bounds in the slot");
    let mid = bounds.x() + bounds.width() / 2.0;
    let slot_mid = center_w as f32 / 2.0;
    let delta = (mid - slot_mid).abs();
    assert!(
        delta <= 4.0,
        "pill midpoint {mid} is {delta}px from the slot midpoint {slot_mid}"
    );
    unparent_helper_popovers(chrome.group.upcast_ref());
}

/// Viewer + Editor. The pill's midpoint is the Editor column's midpoint, and a
/// wider window moves that column. Margins cached before the split allocates
/// leave the pill on the old center.
#[gtk::test]
fn helper_pill_stays_centered_on_the_editor_column_after_resize() {
    use gtk::prelude::*;

    fn mids(pane: &EditorPane) -> Option<(f32, f32)> {
        let pill = pane.md_helper.group.compute_bounds(&pane.stack)?;
        let column = pane.view_wrap_host.compute_bounds(&pane.stack)?;
        if pill.width() <= 1.0 || column.width() <= 1.0 {
            return None;
        }
        let pill_mid = pill.x() + pill.width() / 2.0;
        let column_mid = column.x() + column.width() / 2.0;
        Some((pill_mid, column_mid))
    }

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(1000, 700);
    win.set_child(Some(&pane.stack));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        None,
    );
    let ready = pane.clone();
    crate::test_support::pump_until("the editor column and helper are allocated", move || {
        ready.view_wrap_host.width() > 100
            && ready.md_helper.group.is_visible()
            && ready.md_helper.group.width() > 1
            && mids(&ready).is_some()
    });
    let frames = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let frames_tick = frames.clone();
    let tick = pane.header_row.add_tick_callback(move |_, _| {
        frames_tick.set(frames_tick.get().saturating_add(1));
        gtk::glib::ControlFlow::Continue
    });
    let frames_ready = frames.clone();
    crate::test_support::pump_until(
        "the header has laid out after the editor column",
        move || frames_ready.get() >= 2,
    );
    tick.remove();
    let (pill_mid, column_mid) = mids(&pane).expect("bounds");
    let delta = (pill_mid - column_mid).abs();
    assert!(
        delta <= 8.0,
        "pill midpoint {pill_mid} is {delta}px from the editor column midpoint {column_mid}"
    );

    // A mapped window does not keep `allocate` on the toplevel. Size the split,
    // then allocate the header the way the frame tick does after the column moves.
    let before = pane.view_wrap_host.width();
    let split_w = pane.md_split.width().max(before.saturating_mul(2));
    let split_h = pane.md_split.height().max(200);
    pane.md_split.allocate(split_w + 480, split_h, -1, None);
    assert!(
        pane.view_wrap_host.width() > before,
        "editor column stayed {before}px wide"
    );
    let header_w = pane.header_row.width().max(split_w + 480);
    let header_h = pane.header_row.height().max(40);
    pane.header_row.allocate(header_w, header_h, -1, None);
    let (pill_mid, column_mid) = mids(&pane).expect("bounds after resize");
    let delta = (pill_mid - column_mid).abs();
    assert!(
        delta <= 8.0,
        "after resize, pill midpoint {pill_mid} is {delta}px from the editor column midpoint {column_mid}"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
}

fn button_with_tooltip(root: &gtk::Widget, text: &str) -> Option<gtk::Button> {
    use gtk::prelude::*;
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        if button.tooltip_text().as_deref() == Some(text) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = button_with_tooltip(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn menu_button_with_tooltip(root: &gtk::Widget, text: &str) -> Option<gtk::MenuButton> {
    use gtk::prelude::*;
    if let Some(button) = root.downcast_ref::<gtk::MenuButton>() {
        if button.tooltip_text().as_deref() == Some(text) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = menu_button_with_tooltip(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn inline_helper_count(group: &gtk::Widget) -> i32 {
    use gtk::prelude::*;
    let mut count = 0;
    let mut child = group.first_child();
    while let Some(node) = child {
        if node.is_visible() {
            if node.downcast_ref::<gtk::Button>().is_some() {
                count += 1;
            } else {
                count += inline_helper_count(&node);
            }
        }
        child = node.next_sibling();
    }
    count
}

fn emit_pointer(button: &gtk::Button, signal: &str) {
    use gtk::prelude::*;
    let model = button.observe_controllers();
    for index in 0..model.n_items() {
        let Some(item) = model.item(index) else {
            continue;
        };
        if item.type_() != gtk::EventControllerMotion::static_type() {
            continue;
        }
        if signal == "enter" {
            item.emit_by_name::<()>("enter", &[&1.0_f64, &1.0_f64]);
        } else {
            item.emit_by_name::<()>("leave", &[]);
        }
        return;
    }
    panic!(
        "{signal} missing on {}",
        button.tooltip_text().as_deref().unwrap_or("button")
    );
}

fn menu_points_at(header: &gtk::Widget, button: &gtk::Button) -> bool {
    use gtk::prelude::*;
    let mut child = header.first_child();
    while let Some(node) = child {
        if let Some(pop) = node.downcast_ref::<gtk::Popover>() {
            if pop.is_visible() && pop.is_mapped() {
                if let Some(bounds) = button.compute_bounds(header) {
                    let (has_rect, rect) = pop.pointing_to();
                    if has_rect {
                        let center = rect.x() + rect.width() / 2;
                        let button_center =
                            bounds.x().round() as i32 + bounds.width().round() as i32 / 2;
                        if (center - button_center).abs() < 48 {
                            return true;
                        }
                    }
                }
            }
        }
        if menu_points_at(&node, button) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn open_split_markdown(width: i32) -> (crate::test_support::TestWindow, EditorPane) {
    use gtk::prelude::*;
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(width, 700);
    win.set_child(Some(&pane.stack));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        None,
    );
    pane.set_md_view(MdViewMode::Split);
    (win, pane)
}

#[derive(Clone, Copy)]
struct FirstSplitFrame {
    header_w: i32,
    undo_x: f32,
    pill_x: f32,
    inline: i32,
    more_visible: bool,
}

fn present_split_markdown(width: i32) -> (crate::test_support::TestWindow, EditorPane) {
    use gtk::prelude::*;
    let (win, pane) = open_split_markdown(width);
    let ready = pane.clone();
    crate::test_support::pump_until("the split header has a width", move || {
        ready.header_row.width() > 200
            && ready.md_helper.group.is_visible()
            && ready.undo.is_visible()
    });
    let frames = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let frames_tick = frames.clone();
    let tick = pane.header_row.add_tick_callback(move |_, _| {
        frames_tick.set(frames_tick.get().saturating_add(1));
        gtk::glib::ControlFlow::Continue
    });
    let frames_ready = frames.clone();
    crate::test_support::pump_until("two header frames", move || frames_ready.get() >= 2);
    tick.remove();
    (win, pane)
}

/// The first time Undo and the helper are visible. No extra header frames:
/// those are the settled-column slide.
fn first_split_frame(pane: &EditorPane) -> FirstSplitFrame {
    use gtk::prelude::*;
    let shot = std::rc::Rc::new(std::cell::Cell::new(None::<FirstSplitFrame>));
    let shot_ready = shot.clone();
    let watch = pane.clone();
    crate::test_support::pump_until("the split header has a width", move || {
        if shot_ready.get().is_some() {
            return true;
        }
        let header = &watch.header_row;
        if header.width() <= 200 || !watch.md_helper.group.is_visible() || !watch.undo.is_visible()
        {
            return false;
        }
        let more_visible = menu_button_with_tooltip(watch.md_helper.group.upcast_ref(), "More")
            .is_some_and(|more| more.is_visible());
        shot_ready.set(Some(FirstSplitFrame {
            header_w: header.width(),
            undo_x: watch
                .undo
                .compute_bounds(header)
                .map(|bounds| bounds.x())
                .unwrap_or(0.0),
            pill_x: watch
                .md_helper
                .group
                .compute_bounds(header)
                .map(|bounds| bounds.x())
                .unwrap_or(0.0),
            inline: inline_helper_count(watch.md_helper.group.upcast_ref()),
            more_visible,
        }));
        true
    });
    shot.get().expect("the first split frame")
}

/// Undo and the helper sit in the editor half, past the header midpoint.
#[gtk::test]
fn split_toolbar_icons_sit_in_the_editor_half() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    let (win, pane) = open_split_markdown(1000);
    let frame = first_split_frame(&pane);
    let header_w = frame.header_w;
    let undo_x = frame.undo_x;
    let pill_x = frame.pill_x;
    let mid = header_w as f32 / 2.0;
    assert!(
        undo_x > mid,
        "Undo x {undo_x} is on the left of a {header_w}px header"
    );
    assert!(
        pill_x > mid,
        "helper x {pill_x} is on the left of a {header_w}px header"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

/// A narrow editor half moves helper buttons under More.
#[gtk::test]
fn split_helper_collapses_when_the_editor_half_is_narrow() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    // Five 34px buttons need 170px. The editor half is half the header.
    // After the 38px Undo slot and the 54px mode cluster that free width is
    // 250 - 38 - 54 = 158. The center slot is the rest of the header, so it
    // still holds every button.
    let width = 500;
    let (win, pane) = open_split_markdown(width);
    let frame = first_split_frame(&pane);
    let header_w = frame.header_w;
    let inline = frame.inline;
    assert!(
        frame.more_visible && inline < 5,
        "helper kept {inline} buttons and More visible={} in a {header_w}px split",
        frame.more_visible
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

/// Crossing the helper closes the menu you left. Leaving the pill closes it.
#[gtk::test]
fn helper_menu_closes_when_the_pointer_crosses_or_leaves() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    let (win, pane) = present_split_markdown(1000);
    let text = button_with_tooltip(pane.md_helper.group.upcast_ref(), "Text").expect("Text");
    let list = button_with_tooltip(pane.md_helper.group.upcast_ref(), "List").expect("List");
    emit_pointer(&text, "enter");
    crate::test_support::pump_until("the Text menu opens", || {
        menu_points_at(pane.header_row.upcast_ref(), &text)
    });
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &text),
        "the Text menu did not open on hover"
    );
    emit_pointer(&list, "enter");
    crate::test_support::pump_until("the List menu replaces Text", || {
        !menu_points_at(pane.header_row.upcast_ref(), &text)
            && menu_points_at(pane.header_row.upcast_ref(), &list)
    });
    assert!(
        !menu_points_at(pane.header_row.upcast_ref(), &text),
        "the Text menu stayed open after the pointer moved to List"
    );
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &list),
        "the List menu did not open when the pointer crossed onto it"
    );
    emit_pointer(&list, "leave");
    crate::test_support::pump_until("the List menu closes", || {
        !menu_points_at(pane.header_row.upcast_ref(), &list)
    });
    assert!(
        !menu_points_at(pane.header_row.upcast_ref(), &list),
        "the List menu stayed open after the pointer left the helper"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

/// Opening More and hovering a collapsed button maps its submenu on More without
/// a grabbing-popup conflict, switches submenus across overflow buttons while
/// keeping More open, and closes More when the pointer moves to an inline button.
#[gtk::test]
fn more_overflow_buttons_open_hover_menus_without_locking_clicks() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    let (win, pane) = present_split_markdown(760);
    let more = menu_button_with_tooltip(pane.md_helper.group.upcast_ref(), "More").expect("More");
    assert!(more.is_visible(), "More is hidden in a 760px split");
    let more_pop = more.popover().expect("More popover");
    let link = button_with_tooltip(pane.md_helper.group.upcast_ref(), "Link").expect("Link");
    let list = button_with_tooltip(pane.md_helper.group.upcast_ref(), "List").expect("List");
    let text = button_with_tooltip(pane.md_helper.group.upcast_ref(), "Text").expect("Text");
    more.popup();
    let wait_pop = more_pop.clone();
    let wait_link = link.clone();
    crate::test_support::pump_until("the More popover maps the Link button", move || {
        wait_pop.is_visible() && wait_link.is_mapped() && wait_link.width() > 1
    });
    emit_pointer(&link, "enter");
    crate::test_support::pump_for(200);
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &link),
        "the Link menu inside More did not map at the Link button"
    );
    emit_pointer(&list, "enter");
    crate::test_support::pump_for(200);
    assert!(
        more_pop.is_visible(),
        "More closed when crossing between two overflow buttons"
    );
    assert!(
        !menu_points_at(pane.header_row.upcast_ref(), &link),
        "the Link menu stayed open after crossing to List inside More"
    );
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &list),
        "the List menu inside More did not map at the List button"
    );
    emit_pointer(&text, "enter");
    crate::test_support::pump_for(200);
    assert!(
        !more_pop.is_visible(),
        "More stayed open after the pointer moved to an inline button"
    );
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &text),
        "the inline Text menu did not open after leaving More"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

fn widget_has_icon_name(root: &gtk::Widget, name: &str) -> bool {
    use gtk::prelude::*;
    if let Some(img) = root.downcast_ref::<gtk::Image>() {
        if img.icon_name().as_deref() == Some(name) {
            return true;
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if widget_has_icon_name(&node, name) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

/// Text menu offers Inline code (`...`) and a Code block slide-out sub-menu with
/// a right arrow and prebuilt language templates.
#[gtk::test]
fn text_menu_offers_inline_code_and_code_block_language_submenu() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    let (win, pane) = present_split_markdown(1000);
    let text_btn = button_with_tooltip(pane.md_helper.group.upcast_ref(), "Text").expect("Text");
    emit_pointer(&text_btn, "enter");
    crate::test_support::pump_for(200);
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &text_btn),
        "the Text menu did not open"
    );
    let inline_code = button_with_tooltip(pane.header_row.upcast_ref(), "Inline code")
        .expect("Inline code row in Text menu");
    assert!(
        widget_has_icon_name(inline_code.upcast_ref(), "format-text-inlinecode-symbolic"),
        "Inline code row does not use format-text-inlinecode-symbolic"
    );
    let code_block = button_with_tooltip(pane.header_row.upcast_ref(), "Code block")
        .expect("Code block row in Text menu");
    assert!(
        widget_has_icon_name(code_block.upcast_ref(), "format-text-codeblock-symbolic"),
        "Code block row does not use format-text-codeblock-symbolic"
    );
    assert!(
        widget_has_icon_name(code_block.upcast_ref(), "pan-end-symbolic"),
        "Code block row is missing the right submenu arrow (pan-end-symbolic)"
    );

    pane.select_range_for_test(10, 14);
    inline_code.emit_clicked();
    assert_eq!(pane.buffer_text(), "# Header\n\n`Body`.\n");
    pane.select_range_for_test(10, 16);
    inline_code.emit_clicked();
    assert_eq!(pane.buffer_text(), "# Header\n\nBody.\n");

    emit_pointer(&text_btn, "enter");
    crate::test_support::pump_for(200);
    emit_pointer(&code_block, "enter");
    crate::test_support::pump_for(200);
    for lang in [
        "Plain",
        "text",
        "markdown",
        "bash",
        "python",
        "rust",
        "json",
        "yaml",
        "toml",
        "html",
        "css",
        "javascript",
        "sql",
        "c",
        "cpp",
    ] {
        let row = button_with_tooltip(pane.header_row.upcast_ref(), lang)
            .unwrap_or_else(|| panic!("missing Code block language template {lang}"));
        assert!(
            row.is_mapped(),
            "Code block template {lang} is not mapped in the slide-out submenu"
        );
    }
    let python =
        button_with_tooltip(pane.header_row.upcast_ref(), "python").expect("python template");
    pane.select_range_for_test(10, 14);
    python.emit_clicked();
    assert_eq!(pane.buffer_text(), "# Header\n\n```python\nBody\n```\n.\n");
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

fn emit_more_mouse_press(pane: &EditorPane, more: &gtk::MenuButton) {
    use gtk::prelude::*;
    let bounds = more.compute_bounds(&pane.stack).expect("more bounds");
    let mx = f64::from(bounds.x() + bounds.width() / 2.0);
    let my = f64::from(bounds.y() + bounds.height() / 2.0);
    // 1. Capture-phase click on `pane.stack` (`wire_outside_dismiss`) runs first.
    let stack_model = pane.stack.observe_controllers();
    for index in 0..stack_model.n_items() {
        let Some(item) = stack_model.item(index) else {
            continue;
        };
        let Ok(ctrl) = item.downcast::<gtk::EventController>() else {
            continue;
        };
        if ctrl.propagation_phase() == gtk::PropagationPhase::Capture
            && ctrl.type_() == gtk::GestureClick::static_type()
            && ctrl
                .downcast_ref::<gtk::GestureSingle>()
                .map(|g| g.button())
                == Some(0)
        {
            ctrl.emit_by_name::<()>("pressed", &[&1_i32, &mx, &my]);
        }
    }
    // 2. Capture press + release on `more`'s internal `ToggleButton`.
    let toggle = more.first_child().expect("toggle");
    let model = toggle.observe_controllers();
    for index in 0..model.n_items() {
        let Some(item) = model.item(index) else {
            continue;
        };
        let Ok(ctrl) = item.downcast::<gtk::EventController>() else {
            continue;
        };
        if ctrl.type_() == gtk::GestureClick::static_type() {
            ctrl.emit_by_name::<()>("pressed", &[&1_i32, &8.0_f64, &8.0_f64]);
            ctrl.emit_by_name::<()>("released", &[&1_i32, &8.0_f64, &8.0_f64]);
        }
    }
}

#[gtk::test]
fn helper_dropdown_leave_delay_code_scroll_and_more_click_toggle() {
    use gtk::prelude::*;
    let _permit = crate::test_support::window_permit();
    let (win, pane) = present_split_markdown(760);
    let text_btn = button_with_tooltip(pane.md_helper.group.upcast_ref(), "Text").expect("Text");
    emit_pointer(&text_btn, "enter");
    crate::test_support::pump_for(120);
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &text_btn),
        "the Text menu did not open on hover"
    );
    emit_pointer(&text_btn, "leave");
    crate::test_support::pump_for(80);
    assert!(
        menu_points_at(pane.header_row.upcast_ref(), &text_btn),
        "the Text menu closed before the 200ms Markdown Map leave delay elapsed"
    );
    crate::test_support::pump_for(180);
    assert!(
        !menu_points_at(pane.header_row.upcast_ref(), &text_btn),
        "the Text menu stayed open after the 200ms leave delay elapsed"
    );

    emit_pointer(&text_btn, "enter");
    crate::test_support::pump_for(120);
    let code_block = button_with_tooltip(pane.header_row.upcast_ref(), "Code block")
        .expect("Code block row in Text menu");
    emit_pointer(&code_block, "enter");
    crate::test_support::pump_for(120);
    let scroll = pane
        .md_helper
        .code_menu
        .child()
        .and_then(|w| w.downcast::<gtk::ScrolledWindow>().ok())
        .expect("code_menu child must be a ScrolledWindow");
    assert!(
        scroll.max_content_height() > 0 && scroll.max_content_height() <= 240,
        "code_menu ScrolledWindow max_content_height is {}",
        scroll.max_content_height()
    );
    emit_pointer(&code_block, "leave");
    emit_pointer(&text_btn, "leave");
    crate::test_support::pump_for(250);

    let more = menu_button_with_tooltip(pane.md_helper.group.upcast_ref(), "More").expect("More");
    let more_pop = more.popover().expect("More popover");
    let toggle = more
        .first_child()
        .and_then(|w| w.downcast::<gtk::ToggleButton>().ok())
        .expect("More internal ToggleButton");
    emit_more_mouse_press(&pane, &more);
    crate::test_support::pump_for(80);
    assert!(
        more_pop.is_visible(),
        "first click on More did not open the overflow popover"
    );
    emit_more_mouse_press(&pane, &more);
    crate::test_support::pump_for(80);
    assert!(
        !more_pop.is_visible(),
        "second click on More did not close the overflow popover"
    );

    // Programmatic popdown (e.g. from outside click or action) must also sync
    // the toggle button so the next click opens More and the second click closes it.
    emit_more_mouse_press(&pane, &more);
    crate::test_support::pump_for(80);
    assert!(more_pop.is_visible(), "More did not reopen");
    more.popdown();
    crate::test_support::pump_for(80);
    assert!(!more_pop.is_visible(), "more.popdown() did not hide More");
    assert!(
        !toggle.is_active(),
        "More toggle button stayed active after popdown, breaking the next click"
    );
    emit_more_mouse_press(&pane, &more);
    crate::test_support::pump_for(80);
    assert!(
        more_pop.is_visible(),
        "click on More after popdown did not open the overflow popover"
    );
    emit_more_mouse_press(&pane, &more);
    crate::test_support::pump_for(80);
    assert!(
        !more_pop.is_visible(),
        "second click on More after popdown did not close the overflow popover"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    drop(win);
}

fn helper_has_tooltip(widget: &gtk::Widget, tip: &str) -> bool {
    use gtk::prelude::*;
    if widget.tooltip_text().as_deref() == Some(tip) {
        return true;
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if helper_has_tooltip(&node, tip) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn helper_link_inline(pane: &EditorPane) -> bool {
    use gtk::prelude::*;
    let Some(inline) = pane.md_helper.group.first_child() else {
        return false;
    };
    helper_has_tooltip(&inline, "Link")
}

fn helper_more_visible(pane: &EditorPane) -> bool {
    use gtk::prelude::*;
    pane.md_helper
        .group
        .last_child()
        .and_then(|node| node.downcast::<gtk::MenuButton>().ok())
        .is_some_and(|more| more.is_visible())
}

/// Pill's right edge, and the left edge of the mode slot's 102px slide-out.
fn helper_mode_clearance(pane: &EditorPane) -> (f32, f32) {
    use gtk::prelude::*;
    let mode = pane
        .md_mode_sizer
        .compute_bounds(&pane.header_row)
        .expect("mode slot");
    let pill = pane
        .md_helper
        .group
        .compute_bounds(&pane.header_row)
        .expect("pill");
    let mode_end = mode.x() + mode.width();
    let reserved = mode_end - 102.0;
    let pill_right = pill.x() + pill.width() + pane.md_helper.group.margin_end() as f32;
    (pill_right, reserved)
}

fn helper_place_split(pane: &EditorPane, width: i32) {
    use gtk::prelude::*;
    let split_h = pane.md_split.height().max(200);
    pane.md_split.allocate(width, split_h, -1, None);
    let header_h = pane.header_row.height().max(40);
    pane.header_row.allocate(width, header_h, -1, None);
}

/// Tools covering Split hides the editor, so the helper leaves with Undo and Redo.
/// Closing Tools brings the split back and the helper with it.
#[gtk::test]
fn helper_hides_when_tools_covers_the_editor() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        None,
    );
    assert!(
        pane.md_helper.group.get_visible() && pane.undo.get_visible(),
        "the helper or Undo starts hidden on a markdown split"
    );
    pane.on_tools_overlay(true);
    assert!(
        !pane.md_helper.group.get_visible() && !pane.undo.get_visible(),
        "the helper stays up while Tools covers the editor"
    );
    pane.on_tools_overlay(false);
    pane.set_tools_progress(0.0);
    assert!(
        pane.md_helper.group.get_visible() && pane.undo.get_visible(),
        "the helper stays hidden after Tools closes"
    );
}

/// A narrow Editor column moves Link under More. Opening Preview | Split | Editor
/// takes more of that column and does it again. Widening, or closing the mode
/// slot, puts Link back. The count follows measured buttons, not a fixed 34 px grid.
#[gtk::test]
#[allow(deprecated)]
fn helper_collapses_from_the_editor_column_and_the_mode_slot() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let css = crate::test_support::ScopedCssProvider::new(&format!(
        "{}\n@define-color gm_test_helper_scope #123456;",
        include_str!("../../../../../data/theme-selector.css")
    ));
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(1100, 700);
    win.set_child(Some(&pane.stack));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        None,
    );
    let ready = pane.clone();
    crate::test_support::pump_until("the helper row is on screen", move || {
        ready.md_helper.group.is_visible()
            && ready.md_helper.group.width() > 1
            && ready.view_wrap_host.width() > 100
            && ready.md_mode_sizer.width() > 1
    });

    helper_place_split(&pane, 420);
    super::md_helper::sync_helper_collapse(&pane);
    let column = pane.view_wrap_host.width();
    assert!(
        helper_more_visible(&pane) && !helper_link_inline(&pane),
        "Link stays in the row and More stays hidden while the editor column is {column}px"
    );

    helper_place_split(&pane, 1400);
    super::md_helper::sync_helper_collapse(&pane);
    assert!(
        !helper_more_visible(&pane) && helper_link_inline(&pane),
        "more {} link {} column {} fitted {}",
        helper_more_visible(&pane),
        helper_link_inline(&pane),
        pane.view_wrap_host.width(),
        pane.md_helper.fitted.get()
    );

    // A column where the compact 54px slot still fits the row, and the 102px
    // slide-out does not. The pill has to sit clear of that slide-out already.
    helper_place_split(&pane, 900);
    super::md_helper::sync_helper_collapse(&pane);
    helper_place_split(&pane, 900);
    let fitted = pane.md_helper.fitted.get();
    let (pill_right, reserved) = helper_mode_clearance(&pane);
    assert!(
        pill_right <= reserved + 2.0,
        "pill right {pill_right} overlaps the mode slide-out at {reserved} (fitted {}, room {:?})",
        pane.md_helper.fitted.get(),
        super::md_helper::helper_room(&pane)
    );

    pane.md_mode.add_css_class("md-mode-expanded");
    pane.md_mode_sizer.add_css_class("md-mode-expanded");
    pane.md_mode_sizer.set_size_request(102, -1);
    helper_place_split(&pane, 900);
    super::md_helper::sync_helper_collapse(&pane);
    helper_place_split(&pane, 900);
    assert_eq!(
        pane.md_helper.fitted.get(),
        fitted,
        "opening Preview | Split | Editor collapsed the helper"
    );
    let (pill_right, reserved) = helper_mode_clearance(&pane);
    assert!(
        pill_right <= reserved + 2.0,
        "open mode slot: pill right {pill_right} overlaps the slide-out at {reserved}"
    );
    unparent_helper_popovers(pane.md_helper.group.upcast_ref());
    let probe = gtk::Button::new();
    assert!(probe
        .style_context()
        .lookup_color("gm_test_helper_scope")
        .is_some());
    drop(win);
    drop(css);
    assert!(
        probe
            .style_context()
            .lookup_color("gm_test_helper_scope")
            .is_none(),
        "helper layout test left its CSS provider on the display"
    );
}

/// A slot narrower than eight buttons keeps the left buttons and shows the ellipsis.
#[gtk::test]
fn helper_narrow_slot_moves_the_right_hand_buttons_under_the_ellipsis() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    adw::init().expect("adw");
    let chrome = super::md_helper::build();
    chrome.group.set_visible(true);
    chrome.center.set_visible(true);
    // Path and mode leave a slot narrower than the helper buttons.
    let path = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    path.set_size_request(100, 34);
    let mode = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    mode.set_size_request(100, 34);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.append(&path);
    bar.append(&chrome.center);
    bar.append(&mode);
    let _win = present_helper_bar(&bar, 340);
    let wait = chrome.clone();
    crate::test_support::pump_until("the helper slot applies its width", move || {
        wait.center.width() > 1 && wait.fitted.get() >= 0
    });
    let content = chrome.center.width();
    assert!(
        content
            < super::md_helper::HELPER_SLOT_PX
                * i32::try_from(super::md_helper::HELPER_BUTTONS).unwrap_or(0),
        "the slot content is {content}px, which still holds every button"
    );
    let more = chrome
        .group
        .last_child()
        .expect("more")
        .downcast::<gtk::MenuButton>()
        .expect("more");
    assert!(
        more.is_visible(),
        "the ellipsis stays hidden while the slot content is {content}px"
    );
    fn direct_buttons(widget: &gtk::Widget) -> usize {
        use gtk::prelude::*;
        let mut count = 0usize;
        let mut child = widget.first_child();
        while let Some(node) = child {
            if node.downcast_ref::<gtk::Button>().is_some() {
                count += 1;
            }
            child = node.next_sibling();
        }
        count
    }
    let inline = chrome
        .group
        .first_child()
        .expect("inline")
        .downcast::<gtk::Box>()
        .expect("inline");
    let shown = direct_buttons(inline.upcast_ref());
    assert!(
        shown < super::md_helper::HELPER_BUTTONS,
        "all {shown} buttons stay in the row"
    );
    let overflow = more.popover().expect("overflow").child().expect("overflow");
    let overflow_box = overflow.downcast_ref::<gtk::Box>().expect("overflow box");
    assert_eq!(
        overflow_box.orientation(),
        gtk::Orientation::Horizontal,
        "More stacks the helper buttons"
    );
    let parked = direct_buttons(&overflow);
    assert!(parked > 0, "no button moved under the ellipsis");
    assert_eq!(
        shown + parked,
        super::md_helper::HELPER_BUTTONS,
        "a button was dropped instead of moving under the ellipsis"
    );
    unparent_helper_popovers(chrome.group.upcast_ref());
    if let Some(popover) = more.popover() {
        popover.unparent();
    }
}

#[gtk::test]
fn helper_collapses_right_hand_buttons_when_the_editor_column_is_under_eight_slots() {
    use gtk::prelude::*;

    use super::md_helper::{
        helper_editor_span, helper_inline_count, refill, HELPER_BUTTONS, HELPER_SLOT_PX,
    };

    fn without_line_comments(source: &str) -> String {
        source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }
    fn unparent_popovers(widget: &gtk::Widget) {
        let mut child = widget.first_child();
        while let Some(node) = child {
            let next = node.next_sibling();
            unparent_popovers(&node);
            if node.downcast_ref::<gtk::Popover>().is_some() {
                node.unparent();
            }
            child = next;
        }
    }
    fn tooltips(widget: &gtk::Widget) -> Vec<String> {
        let mut labels = Vec::new();
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(button) = node.downcast_ref::<gtk::Button>() {
                labels.push(
                    button
                        .tooltip_text()
                        .map(|text| text.to_string())
                        .unwrap_or_default(),
                );
            }
            child = node.next_sibling();
        }
        labels
    }

    let eight = HELPER_SLOT_PX * i32::try_from(HELPER_BUTTONS).unwrap_or(0);
    let header = eight * 4;
    let column = eight - 1;
    let (_origin, editor) = helper_editor_span(header, header - column);
    assert_eq!(
        editor, column,
        "the Editor column is not the live remainder"
    );
    let code = without_line_comments(include_str!("../markdown/helper.rs"));
    let fit_at = code.find("fn fit(").expect("fit");
    let fit_end = code[fit_at..].find("\nfn ").expect("fit ends");
    let fit = &code[fit_at..fit_at + fit_end];
    let count_at = fit.find("helper_inline_count").expect("overflow count");
    assert!(
        !fit[..count_at].contains("budget")
            && fit[count_at..].starts_with("helper_inline_count(editor_free)"),
        "the helper buttons stay inline below a full row of slots"
    );
    let inline = helper_inline_count(editor);
    assert!(
        inline < HELPER_BUTTONS,
        "the helper buttons stay inline below a full row of slots"
    );
    let overflow_at: Vec<usize> = (inline..HELPER_BUTTONS).collect();
    assert_eq!(
        overflow_at.last().copied(),
        Some(HELPER_BUTTONS - 1),
        "the overflow is not the right-hand tail"
    );

    let _ = adw::init();
    let chrome = super::md_helper::build();
    let labels = ["Text", "List", "Table", "Picture", "Link"];
    let mut child = chrome.group.first_child();
    while let Some(node) = child {
        if let Some(button) = node.downcast_ref::<gtk::Button>() {
            if button.tooltip_text().as_deref() == Some("Text") {
                button.set_sensitive(false);
            }
        }
        let mut nested = node.first_child();
        while let Some(inner) = nested {
            if let Some(button) = inner.downcast_ref::<gtk::Button>() {
                if button.tooltip_text().as_deref() == Some("List") {
                    button.set_sensitive(false);
                }
            }
            nested = inner.next_sibling();
        }
        child = node.next_sibling();
    }
    chrome.group.set_visible(true);
    refill(&chrome, inline);
    let inline_box = chrome
        .group
        .first_child()
        .expect("inline box")
        .downcast::<gtk::Box>()
        .expect("inline box");
    assert!(inline_box.has_css_class("md-helper-inline"));
    let inline_labels = tooltips(inline_box.upcast_ref());
    assert_eq!(inline_labels, labels[..inline]);
    assert!(
        inline_labels.iter().any(|label| label == "List"),
        "a gray button was dropped instead of keeping its slot"
    );
    let more = chrome
        .group
        .last_child()
        .expect("more")
        .downcast::<gtk::MenuButton>()
        .expect("more");
    assert!(
        more.property::<bool>("visible"),
        "the ellipsis stays hidden"
    );
    let icon = more
        .child()
        .and_downcast::<gtk::Image>()
        .expect("ellipsis icon");
    assert_eq!(icon.icon_name().as_deref(), Some("view-more-symbolic"));
    let overflow = more.popover().expect("overflow").child().expect("overflow");
    let overflow_labels = tooltips(&overflow);
    assert_eq!(overflow_labels, labels[inline..]);
    assert_eq!(overflow_labels.last().map(String::as_str), Some("Link"));
    refill(&chrome, HELPER_BUTTONS);
    assert_eq!(tooltips(inline_box.upcast_ref()), labels);
    assert!(
        tooltips(&overflow).is_empty(),
        "widening the column left buttons under the ellipsis"
    );
    assert!(!more.property::<bool>("visible"));
    unparent_popovers(chrome.group.upcast_ref());
    if let Some(popover) = more.popover() {
        popover.unparent();
    }
}

#[gtk::test]
fn undo_anchor_uses_the_live_editor_column_not_half_the_overlay() {
    // Both x values are on one ancestor. The editor column starts at 400 in the header.
    let header_x = 120;
    let host_x = header_x + 400;
    let overlay_w = 2000;
    let x = super::md_helper::editor_column_x(host_x, header_x);
    assert_eq!(
        x,
        400,
        "undo x is half the overlay ({}) or 0, not the Editor column at 400",
        super::md_split_editor_x(0.0, overlay_w)
    );

    use gtk::prelude::*;
    let _ = adw::init();
    let chrome = super::md_helper::build();
    super::md_helper::refill(&chrome, super::md_helper::HELPER_BUTTONS);
    let more = chrome
        .group
        .last_child()
        .expect("more")
        .downcast::<gtk::MenuButton>()
        .expect("more");
    assert!(!more.is_visible(), "More stays visible when inline is 8");
    more.set_visible(true);
    super::md_helper::refill(&chrome, super::md_helper::HELPER_BUTTONS);
    assert!(!more.is_visible(), "More stays visible when inline is 8");
    fn unparent_popovers(widget: &gtk::Widget) {
        let mut child = widget.first_child();
        while let Some(node) = child {
            let next = node.next_sibling();
            unparent_popovers(&node);
            if node.downcast_ref::<gtk::Popover>().is_some() {
                node.unparent();
            }
            child = next;
        }
    }
    unparent_popovers(chrome.group.upcast_ref());
    if let Some(popover) = more.popover() {
        popover.unparent();
    }
}

#[test]
fn helper_group_does_not_request_a_button_width() {
    fn without_line_comments(source: &str) -> String {
        source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(line))
            .collect::<Vec<_>>()
            .join("\n")
    }
    let code = without_line_comments(include_str!("../markdown/helper.rs"));
    let mut from = 0;
    let mut width_requests = Vec::new();
    while let Some(at) = code[from..].find("set_size_request") {
        let start = from + at;
        let tail = &code[start..];
        let end = tail.find(';').unwrap_or(tail.len());
        let call = tail[..end].split_whitespace().collect::<Vec<_>>().join(" ");
        if call.contains("helper_width_px") {
            width_requests.push(call);
        }
        from = start + "set_size_request".len();
    }
    assert!(
        width_requests.is_empty(),
        "set_size_request still asks for the helper button width: {width_requests:?}"
    );
}

#[test]
fn t29_fence_lang_key_matches_id_name_and_globs() {
    assert_eq!(md_fence_lang_key(" Rust ").as_deref(), Some("rust"));
    assert_eq!(md_fence_lang_key("JS").as_deref(), Some("js"));
    assert!(md_fence_lang_key("").is_none());
    assert!(md_fence_lang_key("   ").is_none());
    assert!(md_fence_lang_matches("rust", "rust", "Rust", &["*.rs"]));
    assert!(md_fence_lang_matches("rs", "rust", "Rust", &["*.rs"]));
    assert!(md_fence_lang_matches(
        "javascript",
        "js",
        "JavaScript",
        &["*.js;*.mjs"]
    ));
    assert!(md_fence_lang_matches("js", "js", "JavaScript", &["*.js"]));
    assert!(md_fence_lang_matches(
        "py",
        "python3",
        "Python 3",
        &["*.py"]
    ));
    assert!(!md_fence_lang_matches("go", "rust", "Rust", &["*.rs"]));
    assert_eq!(md_fence_lang_alias("bash"), Some("sh"));
    assert_eq!(md_fence_lang_alias("shell"), Some("sh"));
    assert_eq!(md_fence_lang_alias("zsh"), Some("sh"));
    assert!(md_fence_lang_alias("rust").is_none());
}

#[test]
fn t47_adwaita_scheme_fence_tokens() {
    // Viewer md-syn-* classes map to these Editor scheme styles. Fences
    // bind Adwaita / Adwaita-dark; GtkSourceView paints def:* tags.
    const LIGHT: &[(&str, &str)] = &[
        ("def:statement", "#c64600"),
        ("def:preprocessor", "#c64600"),
        ("def:type", "#218787"),
        ("def:string", "#218787"),
        ("def:function", "#1c71d8"),
        ("def:identifier", "#4e9a06"),
        ("def:comment", "#77767b"),
        ("def:special-char", "#ed333b"),
        ("def:constant", "#4e57ba"),
        ("def:boolean", "#4e57ba"),
        ("def:decimal", "#4e57ba"),
    ];
    const DARK: &[(&str, &str)] = &[
        ("def:statement", "#ffa348"),
        ("def:preprocessor", "#e66100"),
        ("def:type", "#5bc8af"),
        ("def:string", "#5bc8af"),
        ("def:function", "#62a0ea"),
        ("def:identifier", "#4e9a06"),
        ("def:comment", "#777777"),
        ("def:special-char", "#f66151"),
        ("def:constant", "#7d8ac7"),
        ("def:boolean", "#7d8ac7"),
        ("def:decimal", "#7d8ac7"),
    ];
    const THEME: &str = include_str!("../../../../app/theme.rs");
    assert!(THEME.contains("sourceview_scheme_id"));
    assert!(THEME.contains("\"Adwaita\""));
    assert!(THEME.contains("\"Adwaita-dark\""));
    assert!(THEME.contains("fn bind_sourceview_scheme"));
    for (id, hex) in LIGHT.iter().chain(DARK) {
        assert!(id.starts_with("def:"), "{id}");
        assert!(hex.starts_with('#') && hex.len() == 7, "{hex}");
    }
    assert_eq!(LIGHT.len(), 11);
    assert_eq!(DARK.len(), 11);
}

#[test]
fn t34_fence_line_count_never_zero() {
    assert_eq!(md_fence_line_count(""), 1);
    assert_eq!(md_fence_line_count("fn x() {}"), 1);
    assert_eq!(md_fence_line_count("a\nb\nc"), 3);
    assert_eq!(md_fence_line_count("a\n"), 1);
}

#[test]
fn t32_inline_code_is_monospace_chip() {
    let plain = inline_markup(&[MdInline::Code(" t ".into())], None, None);
    assert!(
        plain.contains("font_family=\"Monospace\""),
        "inline code must use the Monospace family: {plain}"
    );
    assert!(
        plain.contains("&#160;"),
        "spaces in inline code must be non-breaking: {plain}"
    );
    let colors = MdCodeColors {
        bg: "#ededee".into(),
        fg: "#c64600".into(),
    };
    let chip = inline_markup(&[MdInline::Code("a b".into())], Some(&colors), None);
    assert!(chip.contains("font_family=\"Monospace\""));
    assert!(chip.contains("background=\"#ededee\""));
    assert!(chip.contains("foreground=\"#c64600\""));
    assert!(
        chip.contains("a&#160;b"),
        "internal spaces must stay visible: {chip}"
    );
    let tight = inline_markup(&[MdInline::Code("no-space".into())], None, None);
    assert!(
        !tight.contains("&#160;"),
        "authored `no-space` must not gain chip pads: {tight}"
    );
    let spaced = inline_markup(&[MdInline::Code(" width-spacing ".into())], None, None);
    assert!(
        spaced.contains(">&#160;width-spacing&#160;</span>"),
        "authored edge spaces stay, with no extra chip pad: {spaced}"
    );
    let light = gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0);
    let dark = gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0);
    assert!((md_code_chip_mix(light) - 0.07).abs() < f32::EPSILON);
    assert!((md_code_chip_mix(dark) - 0.07).abs() < f32::EPSILON);
    let light_fg = md_adwaita_code_fg(false);
    let dark_fg = md_adwaita_code_fg(true);
    assert!((light_fg.red() - 0xc6 as f32 / 255.0).abs() < 0.02);
    assert!((light_fg.green() - 0x46 as f32 / 255.0).abs() < 0.02);
    assert!((dark_fg.red() - 1.0).abs() < 0.02);
    assert!((dark_fg.green() - 0xa3 as f32 / 255.0).abs() < 0.02);
    assert!(md_paper_matches_scheme(light, false));
    assert!(md_paper_matches_scheme(dark, true));
    assert!(!md_paper_matches_scheme(light, true));
    let (dark_paper, dark_ink) = md_adwaita_paper_ink(true);
    let (light_paper, _) = md_adwaita_paper_ink(false);
    assert!((dark_paper.red() - 0x1d as f32 / 255.0).abs() < 0.02);
    assert!((light_paper.red() - 1.0).abs() < 0.02);
    assert!(dark_ink.red() > dark_paper.red());
    let link = inline_markup(
        &[MdInline::Link {
            href: "#hello-world".into(),
            children: vec![MdInline::Text("Hello".into())],
        }],
        None,
        None,
    );
    let strike = inline_markup(
        &[MdInline::Strikethrough(vec![MdInline::Text("gone".into())])],
        None,
        Some("#707070"),
    );
    assert!(
        strike.contains("strikethrough=\"true\""),
        "strikethrough must use a Pango strike: {strike}"
    );
    assert!(
        strike.contains("foreground=\"#707070\""),
        "strikethrough uses dim ink: {strike}"
    );
    assert!(
        link.contains("<a href=\"#hello-world\">Hello</a>"),
        "links stay in-flow anchors: {link}"
    );
    assert!(!link.contains("</u> ("));
    assert!(
        !link.contains("background="),
        "the Files markup has no search span: {link}"
    );
    let marked = inline_markup_marked(
        &[MdInline::Link {
            href: "onlysecret".into(),
            children: vec![MdInline::Text("catalog".into())],
        }],
        None,
        None,
        Some(MdSearchMark {
            terms: &["catalog", "onlysecret"],
            background: "#fff3a1",
            foreground: Some("#3d3846"),
        }),
    );
    assert!(
        marked.contains("<span background=\"#fff3a1\" foreground=\"#3d3846\">catalog</span>"),
        "the span sets that background and the search-match foreground: {marked}"
    );
    let paint = gtk::gdk::RGBA::new(246.0 / 255.0, 211.0 / 255.0, 45.0 / 255.0, 0.5);
    let page = gtk::gdk::RGBA::new(
        0x1d as f32 / 255.0,
        0x1d as f32 / 255.0,
        0x20 as f32 / 255.0,
        1.0,
    );
    let mixed = solid_search_rgba(paint, Some(page));
    let mixed_hex = format!(
        "#{:02x}{:02x}{:02x}",
        (mixed.red().clamp(0.0, 1.0) * 255.0).round() as u8,
        (mixed.green().clamp(0.0, 1.0) * 255.0).round() as u8,
        (mixed.blue().clamp(0.0, 1.0) * 255.0).round() as u8
    );
    assert_eq!(
        mixed_hex, "#8a7827",
        "a half-alpha search yellow is mixed over the page color before it is written into the span"
    );
    assert!(
        marked.contains("href=\"onlysecret\"") && !marked.contains(">onlysecret</span>"),
        "a word that exists only in the link address is not wrapped: {marked}"
    );
}

#[test]
fn t26_fence_paper_css_token_is_safe() {
    assert_eq!(md_css_color_token("#1e1e1e").as_deref(), Some("#1e1e1e"));
    assert_eq!(md_css_color_token("  #ABC ").as_deref(), Some("#abc"));
    assert_eq!(
        md_css_color_token("#aabbccdd").as_deref(),
        Some("#aabbccdd")
    );
    assert!(md_css_color_token("red").is_none());
    assert!(md_css_color_token("").is_none());
    assert!(md_css_color_token("#1e1e1e; } * { color: red").is_none());
    assert!(md_css_color_token("#gggggg").is_none());
}

#[test]
fn t13_buffer_dirty_iff_bytes_differ() {
    assert!(!buffer_dirty("", ""));
    assert!(!buffer_dirty("a", "a"));
    assert!(buffer_dirty("", "a"));
    assert!(buffer_dirty("a", ""));
    assert!(buffer_dirty("a", "b"));
    assert!(buffer_dirty("hi\n", "hi"));
}

#[test]
fn t82_header_path_ignores_dirty_so_typing_does_not_mark_save() {
    assert_eq!(header_path_label("./README.md", false), "./README.md");
    assert_eq!(header_path_label("./README.md", true), "./README.md");
    assert_eq!(header_path_label("", true), "");
    assert_eq!(header_path_label("", false), "");
    const EDITOR: &str = include_str!("editor.rs");
    let start = EDITOR
        .find("fn header_path_label")
        .expect("header_path_label");
    let body = &EDITOR[start..EDITOR.find("\nfn paint_header(").expect("paint_header")];
    assert!(body.contains("display_path.to_string()"));
    assert!(!body.contains('•'));
    assert!(!body.contains("format!"));
    let dirty = EDITOR.find("fn sync_dirty").expect("sync_dirty");
    let dirty_body = &EDITOR[dirty..EDITOR.find("fn sync_undo_redo").expect("undo")];
    assert!(
        !dirty_body.contains("paint_header"),
        "typing must not repaint the path: {dirty_body}"
    );
}

#[test]
fn t77_file_actions_css_has_no_invalid_properties() {
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    let start = CSS.find(".md-index-toggle-sizer {").expect("index sizer");
    let end = CSS.find("/* Repository markdown Preview").expect("preview");
    let slice = &CSS[start..end];
    assert!(!slice.contains("max-width"), "{slice}");
    assert!(!slice.contains(":has("), "{slice}");
    assert!(
        !slice.lines().any(|line| line
            .split_once(':')
            .is_some_and(|(property, _)| property.trim() == "overflow")),
        "{slice}"
    );
    assert!(!slice.contains("z-index"), "{slice}");
}

#[test]
fn t14_reload_allowed_false_when_dirty() {
    assert!(reload_allowed(false));
    assert!(!reload_allowed(true));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn show_repository_editor"));
    assert!(WINDOW.contains("reload_allowed") || WINDOW.contains("is_dirty"));
}

#[test]
fn t15_leave_editor_stays_if_dirty_unconfirmed() {
    assert_eq!(leave_editor(true, false), LeaveEditor::Stay);
    assert_eq!(leave_editor(true, true), LeaveEditor::Leave);
    assert_eq!(leave_editor(false, false), LeaveEditor::Leave);
    assert_eq!(leave_editor(false, true), LeaveEditor::Leave);
}

#[test]
fn t83_file_nav_push_skips_same_path_caps_and_pops_in_order() {
    use std::path::PathBuf;
    let entry = |name: &str, editor: u32, viewer: u32| FileNavEntry {
        rel: PathBuf::from(name),
        editor_scroll: editor,
        viewer_scroll: viewer,
    };
    let mut hist = FileNavHistory::default();
    file_nav_note_forward(&mut hist, entry("later.md", 4, 5));
    file_nav_push(
        &mut hist,
        entry("README.md", 10, 20),
        Path::new("README.md"),
    );
    assert!(hist.back.is_empty());
    assert_eq!(hist.forward.len(), 1, "same path does not clear Forward");
    file_nav_push(
        &mut hist,
        entry("README.md", 10, 20),
        Path::new("docs/a.md"),
    );
    assert!(hist.forward.is_empty(), "a new link clears Forward");
    file_nav_note_forward(&mut hist, entry("docs/z.md", 8, 8));
    file_nav_push(&mut hist, entry("docs/a.md", 1, 2), Path::new("docs/b.md"));
    assert!(hist.forward.is_empty());
    assert_eq!(hist.back.len(), 2);
    let back = file_nav_back(&mut hist).expect("a.md");
    assert_eq!(back.rel, PathBuf::from("docs/a.md"));
    assert_eq!(back.editor_scroll, 1);
    assert_eq!(back.viewer_scroll, 2);
    file_nav_note_forward(&mut hist, entry("docs/b.md", 3, 4));
    let again = file_nav_forward(&mut hist).expect("b.md");
    assert_eq!(again.rel, PathBuf::from("docs/b.md"));
    file_nav_note_back(&mut hist, entry("docs/a.md", 1, 2));
    assert_eq!(
        hist.back.last().expect("back").rel,
        PathBuf::from("docs/a.md")
    );
    assert!(hist.forward.is_empty());
    let back = file_nav_back(&mut hist).expect("a.md again");
    assert_eq!(back.rel, PathBuf::from("docs/a.md"));
    let back = file_nav_back(&mut hist).expect("README");
    assert_eq!(back.rel, PathBuf::from("README.md"));
    assert!(file_nav_back(&mut hist).is_none());
    assert!(file_nav_forward(&mut hist).is_none());
    for i in 0..(FILE_NAV_CAP + 4) {
        file_nav_push(
            &mut hist,
            entry(&format!("f{i}.md"), i as u32, 0),
            Path::new("z.md"),
        );
    }
    assert_eq!(hist.back.len(), FILE_NAV_CAP);
    assert_eq!(hist.back[0].rel, PathBuf::from("f4.md"));
    file_nav_clear(&mut hist);
    assert!(hist.back.is_empty());
    assert!(hist.forward.is_empty());
    assert_eq!(md_view_shared(MdViewMode::Split), MdViewMode::Split);
    assert_eq!(md_view_shared(MdViewMode::Preview), MdViewMode::Preview);
    assert_eq!(md_view_shared(MdViewMode::Editor), MdViewMode::Editor);
    assert!(!include_str!("editor.rs").contains("md_view_by_file"));
    assert!(file_nav_chrome_shown(true, true));
    assert!(!file_nav_chrome_shown(true, false));
    assert!(!file_nav_chrome_shown(false, true));
    assert!(file_nav_actions_allowed(true, false));
    assert!(!file_nav_actions_allowed(false, false));
    assert!(!file_nav_actions_allowed(true, true));
    assert!(index_header_shown(true, false));
    assert!(!index_header_shown(true, true));
    assert!(!index_header_shown(false, false));
    assert!(!file_nav_direction_sensitive(true, false));
    assert!(file_nav_direction_sensitive(true, true));
    assert!(!file_nav_direction_sensitive(false, true));
    assert_eq!(FILE_NAV_MOUSE_BACK, 8);
    assert_eq!(FILE_NAV_MOUSE_FORWARD, 9);
}

#[test]
fn t84_markdown_link_back_is_leave_safe_and_not_tree_clicks() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const BIND: &str = include_str!("../../../../app/window/session_bind.rs");
    const MAIN: &str = include_str!("../../../../main.rs");
    const CHROME: &str = include_str!("../../../../app/chrome.rs");
    const EDITOR: &str = include_str!("editor.rs");
    assert!(BIND.contains("open_md_link(&reload, rel, fragment)"));
    assert!(!BIND.contains("select_tree_path(&reload, rel, true)"));
    assert!(BIND.contains("request_file_nav_back"));
    assert!(BIND.contains("request_file_nav_forward"));
    assert!(BIND.contains("md-nav-back"));
    assert!(BIND.contains("md-nav-forward"));
    assert!(MAIN.contains("win.md-nav-back"));
    assert!(MAIN.contains("win.md-nav-forward"));
    assert!(MAIN.contains("<Alt>Left"));
    assert!(MAIN.contains("<Alt>Right"));
    assert!(CHROME.contains("add_shortcut(&tree, \"Back\", \"<Alt>Left\")"));
    assert!(CHROME.contains("add_shortcut(&tree, \"Forward\", \"<Alt>Right\")"));
    assert!(WINDOW.contains("PendingLeave::MdLink"));
    assert!(WINDOW.contains("PendingLeave::FileNavBack"));
    assert!(WINDOW.contains("PendingLeave::FileNavForward"));
    assert!(WINDOW.contains("fn open_md_link"));
    assert!(WINDOW.contains("fn apply_file_nav_back"));
    assert!(WINDOW.contains("fn apply_file_nav_forward"));
    assert!(WINDOW.contains("fn request_file_nav_back"));
    assert!(WINDOW.contains("fn request_file_nav_forward"));
    assert!(WINDOW.contains("clear_file_nav"));
    assert!(WINDOW.contains("drop_forward_on_leave"));
    assert!(WINDOW.contains("hop_compare_side"));
    assert!(WINDOW.contains("compare_focus_is_right"));
    assert!(EDITOR.contains("file_nav_actions_allowed"));
    let open = WINDOW
        .find("pub(crate) fn open_md_link")
        .expect("open_md_link");
    let open_body = &WINDOW[open..WINDOW.find("fn apply_md_link").expect("apply_md_link")];
    assert!(open_body.contains("editor_needs_leave"));
    assert!(open_body.contains("PendingLeave::MdLink"));
    assert!(!open_body.contains("push_file_nav"));
    let apply = WINDOW.find("fn apply_md_link").expect("apply");
    let apply_body = &WINDOW[apply
        ..WINDOW
            .find("pub(crate) fn request_file_nav_back")
            .expect("req")];
    assert!(apply_body.contains("push_file_nav"));
    assert!(apply_body.contains("select_tree_path_apply"));
    let back = WINDOW
        .find("fn apply_file_nav_back")
        .expect("apply_file_nav_back");
    let back_body = &WINDOW[back..WINDOW
        .find("pub(crate) fn select_tree_path")
        .expect("select")];
    assert!(back_body.contains("peek_file_nav"));
    assert!(back_body.contains("queue_scroll_place"));
    assert!(back_body.contains("pop_file_nav"));
    assert!(back_body.contains("shows(&entry.rel)"));
    assert!(back_body.contains("note_file_nav_forward"));
    assert!(back_body.contains("note_file_nav_back"));
    assert!(back_body.contains("set_nav_walk(true)"));
    assert!(back_body.contains("FileNavHop::Back"));
    assert!(back_body.contains("FileNavHop::Forward"));
    assert!(EDITOR.contains("set_button(FILE_NAV_MOUSE_BACK)"));
    assert!(EDITOR.contains("set_button(FILE_NAV_MOUSE_FORWARD)"));
    assert!(EDITOR.contains("go-previous-symbolic"));
    assert!(EDITOR.contains("go-next-symbolic"));
    assert!(EDITOR.contains("file_nav_chrome_shown"));
    let nav = EDITOR
        .find("fn markdown_nav_preview_on_screen")
        .expect("nav preview");
    let nav_body = &EDITOR[nav..EDITOR
        .find("fn markdown_editor_shown")
        .expect("editor shown")];
    assert!(nav_body.contains("!self.markdown_editor_shown()"));
    let shown = EDITOR.find("fn file_nav_shown").expect("shown");
    let shown_body = &EDITOR[shown..EDITOR.find("fn file_nav_actions").expect("actions")];
    assert!(shown_body.contains("markdown_nav_preview_on_screen"));
    assert!(!shown_body.contains("markdown_preview_shown"));
    assert!(EDITOR.contains("file_nav_direction_sensitive"));
    let select = WINDOW
        .find("pub(crate) fn select_tree_path(")
        .expect("select_tree_path");
    let select_body = &WINDOW[select
        ..WINDOW
            .find("pub(crate) fn on_tree_row_click")
            .expect("click")];
    assert!(!select_body.contains("push_file_nav"));
}

#[test]
fn file_actions_shown_stays_hidden_while_typing() {
    assert!(!file_actions_shown(true, true));
    assert!(!file_actions_shown(true, false));
    assert!(!file_actions_shown(false, true));
    assert!(!file_actions_shown(false, false));
}

#[test]
fn autosave_due_only_at_or_after_quiet_period() {
    use std::time::Duration;
    assert_eq!(AUTOSAVE_QUIET, Duration::from_millis(1500));
    assert!(!autosave_due(Duration::from_millis(1499)));
    assert!(!autosave_due(Duration::from_millis(0)));
    let quiet_ms = u64::try_from(AUTOSAVE_QUIET.as_millis()).expect("quiet ms");
    assert!(!autosave_due(
        AUTOSAVE_QUIET.saturating_sub(Duration::from_millis(1))
    ));
    assert!(autosave_due(AUTOSAVE_QUIET));
    assert!(autosave_due(AUTOSAVE_QUIET + Duration::from_millis(1)));
    assert_eq!(quiet_ms, 1500);
}

#[test]
fn autosave_due_postponed_by_newer_edit() {
    use std::time::Duration;
    // An older quiet period would be due; the latest edit is only 100ms ago.
    assert!(!autosave_due(Duration::from_millis(100)));
}

#[test]
fn autosave_skips_identical_bytes_only() {
    assert!(autosave_skips_identical("alpha", "alpha"));
    assert!(!autosave_skips_identical("alpha", "beta"));
}

#[test]
fn autosave_mtime_mismatch_skips_the_write() {
    use std::time::{Duration, SystemTime};
    let stored = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    assert!(autosave_mtime_matches(stored, stored));
    assert!(!autosave_mtime_matches(
        stored,
        stored + Duration::from_secs(1)
    ));
    assert!(!autosave_refuses_stale_disk("alpha\n", "alpha\n"));
    assert!(autosave_refuses_stale_disk("alpha\n", "beta\n"));
    assert!(autosave_echo_keeps_timer("hello", "hello"));
    assert!(!autosave_echo_keeps_timer("hello", "hello!"));
    assert!(!autosave_echo_keeps_timer("hello", "outside"));
    const TREE_ECHO: &str = include_str!("../ui/files_tree.rs");
    let keep = TREE_ECHO
        .find("DiskRefresh::KeepDirty")
        .expect("keep dirty");
    let keep_body = &TREE_ECHO[keep..keep + 900];
    let echo_at = keep_body
        .find("autosave_echo_keeps_timer")
        .expect("own-save echo");
    let cancel_at = keep_body.find("cancel_autosave").expect("outside cancel");
    assert!(
        echo_at < cancel_at,
        "own-save echo must keep the quiet timer: {keep_body}"
    );
    assert_eq!(
        disk_refresh_action(false, "alpha\n", "alpha\n"),
        DiskRefresh::Same
    );
    assert_eq!(
        disk_refresh_action(false, "alpha\n", "beta\n"),
        DiskRefresh::Reload
    );
    assert_eq!(
        disk_refresh_action(true, "alpha\n", "beta\n"),
        DiskRefresh::KeepDirty
    );
    assert!(worktree_watch_skips(".git"));
    assert!(!worktree_watch_skips(".git-mgr"));
    assert!(worktree_watch_skips_rel(Path::new(
        ".git-mgr/github/about.json"
    )));
    assert!(worktree_watch_skips_rel(Path::new(
        ".git-mgr/worklist/pins.json"
    )));
    assert!(worktree_watch_skips_rel(Path::new(".git-mgr/library.json")));
    assert!(!worktree_watch_skips_rel(Path::new(".git-mgr")));
    assert!(!worktree_watch_skips_rel(Path::new(".git-mgr/data")));
    assert!(!worktree_watch_skips_rel(Path::new(
        ".git-mgr/keep/note.txt"
    )));
    assert!(!worktree_watch_skips_rel(Path::new(".git-mgr/resource")));
    assert!(worktree_watch_skips_rel(Path::new(".git-mgr/log/x.log")));
    assert!(worktree_watch_skips_rel(Path::new(".git-mgr/junk")));
    assert!(!worktree_watch_skips_rel(Path::new(
        ".git-mgr/data/icon.svg"
    )));
    assert!(worktree_watch_skips("target"));
    assert!(!worktree_watch_skips("src"));
    const WATCH: &str = include_str!("../../../../app/window/repo_watch.rs");
    assert!(WATCH.contains("fn attach_worktree_watch"));
    assert!(WATCH.contains("schedule_files_disk_refresh"));
    assert!(WATCH.contains("schedule_repo_icon_readme"));
    assert!(WATCH.contains("refresh_cloned_repo_icon"));
    assert!(WATCH.contains(".git-mgr/data/icon.svg"));
    assert!(WATCH.contains("fn worktree_watch_full"));
    const TREE: &str = include_str!("../ui/files_tree.rs");
    assert!(TREE.contains("fn refresh_open_file_from_disk"));
    assert!(TREE.contains("fn refresh_open_media_from_disk"));
    assert!(TREE.contains("adopt_external_text"));
    assert!(TREE.contains("DiskRefresh::KeepDirty"));
    assert!(TREE.contains("cancel_autosave"));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("if self.disk_reload.get()"));
    assert!(EDITOR.contains("fn replace_media_if_changed"));
    let watch = EDITOR.find("fn watch_file_buffer").expect("watch");
    let watch_body = &EDITOR[watch
        ..EDITOR[watch..]
            .find("fn rebuild_search_context")
            .expect("next")
            + watch];
    assert!(watch_body.contains("if pane.disk_reload.get()"));
    assert!(watch_body.contains("note_typing()"));
    assert!(watch_body.contains("arm_autosave"));
    assert!(
        !watch_body.contains("write_file"),
        "changed handler must not write: {watch_body}"
    );
    let arm = EDITOR.find("fn arm_autosave_after").expect("arm");
    let arm_body = &EDITOR[arm..EDITOR[arm..].find("fn fire_autosave").expect("fire") + arm];
    assert!(arm_body.contains("timeout_add_local_once"));
    assert!(arm_body.contains("cancel_autosave"));
    assert!(!arm_body.contains("write_file"));
    let saved = EDITOR.find("fn mark_saved").expect("mark_saved");
    let saved_body = &EDITOR[saved..EDITOR[saved..].find("fn saved_text").expect("saved") + saved];
    assert!(!saved_body.contains("begin_irreversible_action"));
    assert!(!saved_body.contains("set_text"));
    assert!(!EDITOR.contains("fn discard_edits"));
    assert!(!EDITOR.contains("file-action-discard"));
    assert!(!EDITOR.contains("edit-clear-all-symbolic"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(!WINDOW.contains("Save changes?"));
    assert!(!WINDOW.contains("discard_edits"));
    assert!(WINDOW.contains("Discard unstaged changes?"));
    assert!(WINDOW.contains("edit-clear-all-symbolic"));
    assert!(WINDOW.contains("fn confirm_discard_hunk"));
    assert!(WINDOW.contains("Discard all"));
    let save = WINDOW.find("pub(crate) fn save_editor_file").expect("save");
    let save_body = &WINDOW[save..WINDOW[save..]
        .find("pub(crate) fn show_repo_tab")
        .expect("next")
        + save];
    let write_at = save_body.find("write_file").expect("write");
    let mtime_at = save_body.find("autosave_mtime_matches").expect("mtime");
    let skip_at = save_body.find("autosave_skips_identical").expect("skip");
    assert!(skip_at < mtime_at && mtime_at < write_at);
    assert!(save_body.contains("autosave_refuses_stale_disk"));
    assert!(save_body.contains("changed on disk"));
    assert!(save_body.contains("mark_saved"));
    let confirm = WINDOW
        .find("pub(crate) fn confirm_commit")
        .expect("confirm");
    let commit = WINDOW[confirm..].find("git::commit_index").expect("commit") + confirm;
    assert!(
        WINDOW[confirm..commit].contains("save_editor_file"),
        "flush before commit_index"
    );
    let leave = WINDOW
        .find("pub(crate) fn request_leave_editor")
        .expect("leave");
    let leave_body = &WINDOW[leave
        ..WINDOW[leave..]
            .find("pub(crate) fn run_pending_leave")
            .expect("run")
            + leave];
    assert!(leave_body.contains("save_editor_file"));
    assert!(!leave_body.contains("Save changes?"));
}

#[test]
fn show_file_reuse_keeps_the_undo_stack() {
    const EDITOR: &str = include_str!("editor.rs");
    let reuse = EDITOR.find("fn reuse_file_buffer").expect("reuse branch");
    let load = EDITOR.find("fn load_file_buffer").expect("first load");
    assert!(reuse < load);
    let reuse_body = &EDITOR[reuse..load];
    assert!(
        reuse_body.contains("set_buffer"),
        "reuse installs the stored buffer"
    );
    assert!(
        !reuse_body.contains("begin_irreversible_action"),
        "reuse must not clear undo: {reuse_body}"
    );
    assert!(
        !reuse_body.contains("set_text"),
        "reuse must not replace text: {reuse_body}"
    );
    let load_end = EDITOR[load..].find("fn watch_file_buffer").expect("watch");
    let load_body = &EDITOR[load..load + load_end];
    assert!(load_body.contains("begin_irreversible_action"));
    assert!(load_body.contains("set_text"));
    assert!(load_body.contains("enable_undo(true)"));
    assert!(load_body.contains("entry.captured.clone_from(&loaded)"));
    assert!(load_body.contains("plan_undo_restore"));
    assert!(EDITOR.contains("fn note_history"));
    assert!(EDITOR.contains("capture_history"));
    assert!(EDITOR.contains("fn flush_undo_store"));
}

#[test]
fn per_file_undo_map_clears_on_commit_close_and_delete() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("undo_files"));
    assert!(EDITOR.contains("HashMap"));
    assert!(EDITOR.contains("Rc<RefCell"));
    assert!(editor_undo_enabled());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let commit = WINDOW.find("git::commit_index").expect("commit_index");
    let commit_body = &WINDOW[commit..commit + 1600];
    assert!(
        commit_body.contains("load_commit_files"),
        "commit success lists files: {commit_body}"
    );
    assert!(
        commit_body.contains("drop_committed_undo"),
        "commit success drops only those paths: {commit_body}"
    );
    let unload = WINDOW
        .find("pub(crate) fn unload_repository")
        .expect("unload");
    let unload_body = &WINDOW[unload..unload + 2200];
    assert!(
        unload_body.contains("clear_undo_buffers"),
        "close clears the map: {unload_body}"
    );
    let delete = WINDOW
        .find("pub(crate) fn confirm_tree_delete")
        .expect("confirm_tree_delete");
    let delete_end = WINDOW[delete..]
        .find("\npub(crate) fn ")
        .expect("next function");
    let delete_body = &WINDOW[delete..delete + delete_end];
    assert!(delete_body.contains("trash_or_delete(&repo, rel)"));
    assert!(
        delete_body.contains("drop_undo_path"),
        "delete success drops that path: {delete_body}"
    );
    let clear = EDITOR
        .find("pub(crate) fn clear_undo_buffers")
        .expect("clear");
    let clear_body = &EDITOR[clear
        ..EDITOR[clear..]
            .find("pub(crate) fn drop_undo_path")
            .expect("drop")
            + clear];
    assert!(clear_body.contains("store_undo"));
    let drop = EDITOR.find("pub(crate) fn drop_undo_path").expect("drop");
    let drop_body = &EDITOR[drop..EDITOR[drop..]
        .find("pub(crate) fn drop_committed_undo")
        .expect("commit drop")
        + drop];
    assert!(drop_body.contains("flush_undo_store"));
    let committed = EDITOR
        .find("pub(crate) fn drop_committed_undo")
        .expect("committed");
    let committed_body = &EDITOR[committed
        ..EDITOR[committed..]
            .find("pub(crate) fn is_dirty")
            .expect("dirty")
            + committed];
    assert!(committed_body.contains("entry.undo.clear()"));
    assert!(committed_body.contains("flush_undo_store"));
    let retarget = EDITOR
        .find("pub(crate) fn retarget_undo_paths")
        .expect("retarget");
    let retarget_body =
        &EDITOR[retarget..EDITOR[retarget..].find("fn live").expect("live") + retarget];
    assert!(retarget_body.contains("flush_undo_store"));
    let preview = WINDOW
        .find("fn build_preview_pane")
        .expect("build_preview_pane");
    let preview_body =
        &WINDOW[preview..WINDOW[preview..].find("ensure_diff_tags").expect("tags") + preview];
    assert!(preview_body.contains("enable_undo(false)"));
    assert!(!preview_body.contains("enable_undo(true)"));
}

#[test]
fn undo_redo_header_css_is_34px_named_colors() {
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    const EDITOR: &str = include_str!("editor.rs");
    let start = CSS
        .find("button.flat.circular.file-undo,")
        .expect("undo css");
    let rule = &CSS[start..start + 240];
    assert!(rule.contains("button.flat.circular.file-redo"));
    assert!(rule.contains("min-width: 34px"));
    assert!(rule.contains("min-height: 34px"));
    assert!(rule.contains("padding: 0"));
    assert!(rule.contains("background-color: alpha(@theme_fg_color, 0.08)"));
    assert!(!rule.contains('#'));
    assert!(!rule.contains("max-width"));
    assert!(!CSS.contains(":has("));
    assert!(EDITOR.contains("edit-undo-symbolic"));
    assert!(EDITOR.contains("edit-redo-symbolic"));
    assert!(EDITOR.contains("header_bar.prepend(&undo_sizer)"));
    assert!(EDITOR.contains("header_bar.prepend(&redo_sizer)"));
    assert!(EDITOR.contains("fn sync_undo_redo"));
    assert!(EDITOR.contains("can_undo()"));
    assert!(EDITOR.contains("can_redo()"));
    let sync = EDITOR.find("fn sync_undo_redo").expect("sync_undo_redo");
    let sync_body = &EDITOR[sync..EDITOR.find("fn sync_file_actions").expect("actions")];
    assert!(sync_body.contains("undo_redo_header_shown"));
    assert!(sync_body.contains("undo_redo_anchors_editor_half"));
    assert!(sync_body.contains("undo_redo_steps"));
    assert!(sync_body.contains("let mapped = show;"));
    assert!(sync_body.contains("self.undo.set_visible(mapped)"));
    assert!(sync_body.contains("self.redo.set_visible(mapped)"));
    assert!(!sync_body.contains("set_visible(can_undo)"));
    assert!(!sync_body.contains("set_visible(can_redo)"));
    assert!(CSS.contains("button.flat.circular.file-undo:disabled"));
    assert!(CSS.contains("button.flat.circular.file-redo:disabled"));
    assert!(CSS.contains("color: alpha(@theme_fg_color, 0.72)"));
    assert!(EDITOR.contains("nav_back.remove_css_class(\"circular\")"));
    assert!(EDITOR.contains("nav_forward.remove_css_class(\"circular\")"));
    const MAIN: &str = include_str!("../../../../main.rs");
    assert!(MAIN.contains("win.undo"));
    assert!(MAIN.contains("\"<Control>z\""));
    assert!(MAIN.contains("win.redo"));
    assert!(MAIN.contains("\"<Control><Shift>z\""));
    assert!(MAIN.contains("\"<Control>y\""));
    const SIDEBAR: &str = include_str!("../../../../app/window/sidebar.rs");
    assert!(SIDEBAR.contains("app.set_accels_for_action(\"win.undo\", &[])"));
    assert!(SIDEBAR.contains("app.set_accels_for_action(\"win.undo\", &[\"<Control>z\"])"));
    assert!(SIDEBAR.contains("app.set_accels_for_action(\"win.redo\", &[])"));
    assert!(SIDEBAR.contains("\"<Control>y\""));
}

#[test]
fn markdown_preview_clamp_is_46_rem() {
    assert_eq!(MD_PREVIEW_CLAMP_PT, 46 * 11);
    assert_eq!(MD_PREVIEW_CLAMP_PT, 506);
}

#[test]
fn file_source_uses_the_versions_gutter() {
    const EDITOR: &str = include_str!("editor.rs");
    let bind = EDITOR.find("fn bind_display").expect("bind_display");
    let body = &EDITOR[bind..EDITOR.find("const MD_PREVIEW_CLAMP_PT").expect("clamp")];
    assert!(body.contains("line_gutter::install"));
    assert!(body.contains("numbers.set_visible(show_numbers)"));
    assert!(body.contains("set_show_line_numbers(false)"));
    assert!(!body.contains("set_show_line_numbers(show_numbers)"));
    assert!(!body.contains("set_show_line_numbers(true)"));
    const PREVIEW: &str = include_str!("../../../../preview/preview_view.rs");
    assert!(PREVIEW.contains("line_gutter::install"));
    assert!(PREVIEW.contains("\"show-line-numbers\", false"));
    assert!(PREVIEW.contains("\"cursor-visible\", false"));
    assert!(PREVIEW.contains("repo-editor"));
    const GUTTER: &str = include_str!("../../../../preview/line_gutter.rs");
    assert!(GUTTER.contains("\"line-numbers\""));
}

#[test]
fn search_chrome_sync_returns_while_search_is_up() {
    const EDITOR: &str = include_str!("editor.rs");
    fn body<'a>(src: &'a str, start: &str, end: &str) -> &'a str {
        let at = src.find(start).expect(start);
        let rest = &src[at..];
        let stop = rest.find(end).expect(end);
        &rest[..stop]
    }
    fn guard_before(src: &str, start: &str, end: &str, show: &str) {
        let body = body(src, start, end);
        let guard = body.find("if self.repo_search_showing()");
        let shown = body.find(show);
        assert!(
            guard.is_some_and(|guard| shown.is_some_and(|shown| guard < shown)),
            "{start} returns before it shows document controls"
        );
    }
    guard_before(
        EDITOR,
        "fn sync_undo_redo",
        "fn sync_file_actions",
        "self.undo.set_visible",
    );
    guard_before(
        EDITOR,
        "fn sync_file_versions",
        "fn markdown_preview_shown",
        "self.versions.set_visible",
    );
    guard_before(
        EDITOR,
        "fn sync_index_visible",
        "fn set_versions_active",
        "self.index_btn.set_visible",
    );
    let cover = body(
        EDITOR,
        "fn sync_header_for_tools_cover",
        "\n    /// Docked Tools",
    );
    let search = cover
        .find("repo_search_showing()")
        .expect("tools cover sees search");
    let ret = cover[search..].find("return").expect("return");
    let between = &cover[search..search + ret];
    assert!(
        !between.contains("conceal_file_bar_for_search") && !between.contains("set_visible"),
        "the tools cover tick does not rebuild the file bar while search is up"
    );
}

#[test]
fn file_header_stays_up_without_a_file_and_hides_versions() {
    const EDITOR: &str = include_str!("editor.rs");
    let set = EDITOR.find("fn set_path_header").expect("set_path_header");
    let body = &EDITOR[set..EDITOR.find("fn clear_buffer").expect("clear")];
    assert!(body.contains("sync_header_for_tools_cover"));
    assert!(!body.contains("header_row.set_visible(show)"));
    let header = EDITOR
        .find("fn sync_header_for_tools_cover")
        .expect("header visibility");
    let header_end = EDITOR[header..]
        .find("\n    /// Docked Tools")
        .expect("after header visibility");
    let header_body = &EDITOR[header..header + header_end];
    assert!(header_body.contains("header_row.set_visible(true)"));
    assert!(header_body.contains("tools_column_below_header"));
    let sync = EDITOR.find("fn sync_undo_redo").expect("sync_undo_redo");
    let sync_body = &EDITOR[sync..EDITOR.find("fn sync_file_actions").expect("actions")];
    assert!(sync_body.contains("header_row.is_visible()"));
    assert!(sync_body.contains("undo_redo_shown_with_worklist"));
    assert!(sync_body.contains("file-edited-open"));
    let versions = EDITOR
        .find("fn sync_file_versions")
        .expect("sync_file_versions");
    let versions_body =
        &EDITOR[versions..EDITOR.find("fn markdown_preview_shown").expect("preview")];
    assert!(versions_body.contains("!self.header_path.borrow().is_empty()"));
    assert!(!versions_header_shown(false, false, false, false));
    assert!(undo_redo_header_shown(
        true, false, false, false, false, false
    ));
    assert!(undo_redo_shown_with_worklist(true, true));
    assert!(undo_redo_shown_with_worklist(true, false));
    assert!(!undo_redo_shown_with_worklist(false, true));
    assert!(!undo_redo_shown_with_worklist(false, false));
    assert_eq!(files_tree_enter(true), FilesTreeEnter::ToggleDir);
    assert_eq!(files_tree_enter(false), FilesTreeEnter::EditFile);
    assert_eq!(files_tree_escape(true), FilesTreeEscape::ReturnToTree);
    assert_eq!(files_tree_escape(false), FilesTreeEscape::Deselect);
    assert_eq!(undo_chord(false), UndoChord::Document);
    assert_eq!(undo_chord(true), UndoChord::FilesDelete);
    assert!(EDITOR.contains("fn focus_for_edit"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("focus_for_edit()"));
    assert!(WINDOW.contains("fn focus_files_tree"));
    assert!(WINDOW.contains("files_tree_enter"));
    assert!(WINDOW.contains("files_tree_escape(true)"));
    assert!(WINDOW.contains("undo_chord(files_list_focused"));
    assert!(WINDOW.contains("UndoChord::Document"));
    assert!(WINDOW.contains("fn files_list_focused"));
    assert!(WINDOW.contains("FilesTreeEnter::EditFile"));
    assert!(WINDOW.contains("focus_files_tree(reload)"));
    const SIDEBAR_ENTER: &str = include_str!("../../../../app/window/sidebar.rs");
    let tree_key = SIDEBAR_ENTER
        .find("fn handle_tree_sidebar_key")
        .expect("tree keys");
    let activate = SIDEBAR_ENTER[tree_key..]
        .find("SidebarKey::Activate =>")
        .expect("tree activate")
        + tree_key;
    let activate_body = &SIDEBAR_ENTER[activate..activate + 900];
    assert!(activate_body.contains("tree_cursor.borrow().clone()"));
    assert!(
        !activate_body.contains("if let Some(path) = reload.changes.tree_cursor.borrow()"),
        "Enter must drop the cursor borrow before opening the row: {activate_body}"
    );
    assert!(activate_body.contains("FilesTreeEnter::ToggleDir"));
}

#[test]
fn undo_redo_header_stays_visible_and_disables_when_empty() {
    assert!(undo_redo_header_shown(
        true, false, false, false, false, false
    ));
    assert!(!undo_redo_header_shown(
        false, false, false, false, false, false
    ));
    assert!(!undo_redo_header_sensitive(true, false));
    assert!(undo_redo_header_sensitive(true, true));
    assert!(!undo_redo_header_sensitive(false, true));
    assert!(!undo_redo_header_sensitive(false, false));
}

#[test]
fn undo_redo_sits_on_the_editor_half_and_tools_hides_markdown_chrome() {
    assert!(undo_redo_anchors_editor_half(true));
    assert!(!undo_redo_anchors_editor_half(false));
    // Tools on markdown hides Undo/Redo while viewing, and Versions always.
    assert!(!undo_redo_header_shown(
        true, true, true, false, false, false
    ));
    assert!(undo_redo_header_shown(true, true, true, true, false, false));
    assert!(undo_redo_header_shown(
        true, true, false, false, false, false
    ));
    assert!(undo_redo_header_shown(
        true, false, true, false, false, false
    ));
    // Preview hides Undo/Redo and Versions. Split and Editor keep them.
    assert!(!undo_redo_header_shown(
        true, true, false, false, true, false
    ));
    assert!(undo_redo_header_shown(
        true, true, false, true, false, false
    ));
    // Closing Tools must not park Undo beside Index before Split lands.
    assert!(!undo_redo_header_shown(
        true, true, false, false, false, true
    ));
    assert!(!versions_header_shown(true, true, true, false));
    assert!(versions_header_shown(true, true, false, false));
    assert!(!versions_header_shown(true, true, false, true));
    assert!(versions_header_shown(true, false, true, false));
    assert!(!versions_header_shown(false, false, false, false));
    assert!(image_header_measure_shown(true, true));
    assert!(!image_header_measure_shown(true, false));
    assert!(!image_header_measure_shown(false, true));
    assert!(plain_measure_letter(true, false, false, false));
    assert!(!plain_measure_letter(true, true, false, false));
    assert!(!plain_measure_letter(false, false, false, false));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("UNDO_SLOT"));
    assert!(EDITOR.contains("fn sync_tools_header_chrome"));
    assert!(EDITOR.contains("split_closing_under_tools"));
    let pos = EDITOR.find("connect_get_child_position").expect("position");
    let pos_body = &EDITOR[pos..EDITOR.find("md_mode_motion.connect_enter").expect("enter")];
    assert!(pos_body.contains("current_split_half()"));
    assert!(pos_body.contains("split_chrome_place"));
    assert!(!pos_body.contains("md_split_editor_x(0.0, overlay.width())"));
    assert!(pos_body.contains("undo_anchor.get()"));
    assert!(pos_body.contains("file-redo"));
}

#[test]
fn undo_redo_stays_enabled_through_the_keystroke_before_autosave() {
    // Mid-keystroke: GTK clears both flags. Do not apply that reading.
    assert!(!undo_redo_reading_settled(true, false, false));
    // A real step during a change is settled.
    assert!(undo_redo_reading_settled(true, true, false));
    assert!(undo_redo_reading_settled(true, false, true));
    // After undo of the last step, both false is a settled empty stack.
    assert!(undo_redo_reading_settled(false, false, false));
    assert!(undo_redo_reading_settled(false, true, false));
    const EDITOR: &str = include_str!("editor.rs");
    let watch = EDITOR.find("fn watch_file_buffer").expect("watch");
    let watch_body = &EDITOR[watch
        ..EDITOR[watch..]
            .find("fn rebuild_search_context")
            .expect("next")
            + watch];
    assert!(watch_body.contains("sync_dirty_while_typing"));
    assert!(watch_body.contains("connect_can_undo_notify"));
    assert!(watch_body.contains("connect_can_redo_notify"));
    assert!(
        !watch_body.contains("connect_end_user_action"),
        "end-user-action still reports both flags clear: {watch_body}"
    );
    // end-user-action still has both flags clear. Do not disable on it.
    assert_eq!(undo_flag_apply(false, false), UndoFlagApply::ConfirmLater);
    assert_eq!(undo_flag_apply(true, false), UndoFlagApply::Now);
    assert_eq!(undo_flag_apply(false, true), UndoFlagApply::Now);
    let typing = EDITOR.find("fn sync_dirty_while_typing").expect("typing");
    let typing_body = &EDITOR[typing..EDITOR.find("fn apply_dirty").expect("apply")];
    assert!(typing_body.contains("self.apply_dirty(false)"));
    let note = EDITOR.find("fn on_undo_flag_notify").expect("notify");
    let note_body = &EDITOR[note..EDITOR.find("fn arm_undo_settle").expect("arm")];
    assert!(note_body.contains("UndoFlagApply::Now => self.sync_undo_redo()"));
    assert!(note_body.contains("UndoFlagApply::ConfirmLater => self.arm_undo_settle()"));
    let arm = EDITOR.find("fn arm_undo_settle").expect("arm");
    let arm_body = &EDITOR[arm..EDITOR.find("/// Undo and Redo stay").expect("sync")];
    assert!(arm_body.contains("idle_add_local_once"));
    assert!(arm_body.contains("pane.sync_undo_redo()"));
}

#[test]
fn undo_back_to_the_opened_document_offers_redo_not_undo() {
    let back = undo_redo_steps(true, true, false, true);
    assert!(!back.undo);
    assert!(back.redo);
    // GTK may still report an undo step at that text. Redo is the manual return.
    let stale = undo_redo_steps(true, true, true, true);
    assert!(!stale.undo);
    assert!(stale.redo);
    // Retyping the opened text has no redo step, so Undo stays.
    let retyped = undo_redo_steps(true, true, true, false);
    assert!(retyped.undo);
    assert!(!retyped.redo);
    let fresh = undo_redo_steps(true, true, false, false);
    assert!(!fresh.undo);
    assert!(!fresh.redo);
    let mid = undo_redo_steps(true, false, true, true);
    assert!(mid.undo);
    assert!(mid.redo);
    let closed = undo_redo_steps(false, true, true, true);
    assert!(!closed.undo);
    assert!(!closed.redo);
    const EDITOR: &str = include_str!("editor.rs");
    let saved = EDITOR.find("fn mark_saved").expect("mark_saved");
    let saved_body = &EDITOR[saved..EDITOR[saved..].find("fn saved_text").expect("next") + saved];
    assert!(!saved_body.contains("floor"));
    let load = EDITOR.find("fn load_file_buffer").expect("load");
    let load_body =
        &EDITOR[load..EDITOR[load..].find("fn watch_file_buffer").expect("watch") + load];
    assert!(load_body.contains("entry.floor.clone_from(&loaded)"));
    assert!(load_body.contains("begin_irreversible_action"));
    assert!(load_body.contains("editor_highlights"));
    assert!(!load_body.contains("buf.text("));
    let set_at = load_body.find("set_text").expect("set_text");
    let watch_at = load_body
        .find("watch_file_buffer")
        .expect("watch after text");
    assert!(set_at < watch_at);
    let undo = EDITOR.find("pub(crate) fn edit_undo").expect("undo");
    let undo_body = &EDITOR[undo..EDITOR[undo..]
        .find("pub(crate) fn edit_redo")
        .expect("redo")
        + undo];
    assert!(undo_body.contains("history_applying.set(true)"));
    assert!(undo_body.contains("history_applying.set(false)"));
    let from = EDITOR.find("fn sync_undo_from_change").expect("change");
    let from_body = &EDITOR[from..EDITOR.find("fn on_undo_flag_notify").expect("notify")];
    assert!(from_body.contains("if self.history_applying.get()"));
}

#[test]
fn undo_retained_across_save_and_switch_until_commit() {
    // Saved, not in the commit.
    assert!(undo_retained(true, false, false));
    // Switched away, not in the commit.
    assert!(undo_retained(false, true, false));
    assert!(undo_retained(true, true, false));
    assert!(!undo_retained(false, false, true));
    assert!(!undo_retained(true, true, true));
}

#[test]
fn files_uncommitted_class_is_not_success_or_accent() {
    let class = files_uncommitted_class();
    assert_eq!(class, "files-uncommitted");
    assert!(!class.contains("success"));
    assert!(!class.contains("accent"));
}

#[test]
fn row_is_uncommitted_marks_files_and_their_parent_folders() {
    // Unstaged, staged, and untracked (and conflicted) are status paths.
    let paths = [
        "src/unstaged.rs",
        "src/staged.rs",
        "new.txt",
        "src/conflict.rs",
    ];
    assert!(row_is_uncommitted(false, &paths, "src/unstaged.rs"));
    assert!(row_is_uncommitted(false, &paths, "src/staged.rs"));
    assert!(row_is_uncommitted(false, &paths, "new.txt"));
    assert!(row_is_uncommitted(false, &paths, "src/conflict.rs"));
    assert!(!row_is_uncommitted(false, &paths, "src/clean.rs"));
    assert!(!row_is_uncommitted(false, &[], "src/unstaged.rs"));
    assert!(row_is_uncommitted(true, &paths, "src"));
    assert!(!row_is_uncommitted(true, &paths, "src/host"));
    assert!(!row_is_uncommitted(true, &paths, "docs"));
    assert!(!row_is_uncommitted(true, &paths, "src2"));
    assert!(!row_is_uncommitted(
        true,
        &["src/unstaged.rs"],
        "src/unstaged.rs"
    ));
}

#[test]
fn local_only_rows_skip_uncommitted_marks() {
    let status = ["notes/new.txt", "src/edited.rs"];
    let local = ["notes/new.txt"];
    assert!(
        !row_shows_uncommitted_change(false, &status, "notes/new.txt", &local),
        "a local-only file keeps its green name and drops the change dot"
    );
    assert!(
        !row_shows_uncommitted_change(true, &status, "notes", &local),
        "a folder of only local-only files is not an uncommitted change"
    );
    assert!(row_shows_uncommitted_change(
        false,
        &status,
        "src/edited.rs",
        &local
    ));
    assert!(row_shows_uncommitted_change(true, &status, "src", &local));
    assert!(row_shows_uncommitted_change(true, &status, "notes", &[]));
    assert!(
        row_shows_local_guide(false, false, true),
        "the local file keeps its icon"
    );
    assert!(
        row_shows_local_guide(true, false, true),
        "a collapsed folder that hides a local file shows the icon"
    );
    assert!(
        !row_shows_local_guide(true, true, true),
        "opening the folder moves the icon off that row"
    );
    assert!(!row_shows_local_guide(true, false, false));
}

#[test]
fn local_only_mark_is_an_icon() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let append = WINDOW.find("fn append_tree_row").expect("append");
    let append_end = WINDOW[append..]
        .find("fn file_click_repeats")
        .expect("next")
        + append;
    let body = &WINDOW[append..append_end];
    assert!(
        body.contains("files-local-only-icon"),
        "Local only is an icon"
    );
    let chrome_at = body.find("tree_row_chrome").expect("chrome");
    let mark_at = body.find("box_.append(&mark)").expect("local icon");
    assert!(
        chrome_at < mark_at,
        "the local icon sits to the right of the row chrome"
    );
    assert!(
        body.contains("set_tooltip_text(Some(\"Local only\"))"),
        "the icon tooltip says Local only"
    );
    assert!(
        !body.contains(".label(\"Local only\")"),
        "the caption is not a text label"
    );
    assert!(
        WINDOW.contains("row_shows_uncommitted_change"),
        "the file list uses the local-only mark rule"
    );
}

#[test]
fn files_row_chrome_shows_pin_then_dot_without_moving_columns() {
    let dirty = ["src/a.rs"];
    // Dirty and unpinned: change dot only.
    assert!(!files_row_pin_visible(false, false));
    assert!(row_shows_uncommitted_change(false, &dirty, "src/a.rs", &[]));
    // Pinned and clean: pin only.
    assert!(files_row_pin_visible(false, true));
    assert!(!row_shows_uncommitted_change(
        false,
        &dirty,
        "src/clean.rs",
        &[]
    ));
    // Pinned and dirty: pin, then the dot.
    assert!(files_row_pin_visible(false, true));
    assert!(row_shows_uncommitted_change(false, &dirty, "src/a.rs", &[]));
    // Clean and unpinned: neither glyph. Dirty directories show the dot.
    assert!(!files_row_pin_visible(false, false));
    assert!(!row_shows_uncommitted_change(false, &[], "src/a.rs", &[]));
    assert!(!files_row_pin_visible(true, true));
    assert!(row_shows_uncommitted_change(true, &dirty, "src", &[]));
    assert!(!row_shows_uncommitted_change(true, &dirty, "docs", &[]));

    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let slot = WINDOW.find("fn tree_chrome_slot").expect("slot");
    let slot_end = WINDOW[slot..].find("fn show_row_glyph").expect("fade") + slot;
    assert!(WINDOW[slot..slot_end].contains("set_size_request(TREE_ICON_PX, TREE_ICON_PX)"));
    let fade_end = WINDOW[slot_end..]
        .find("fn tree_row_chrome")
        .expect("chrome")
        + slot_end;
    let fade_body = &WINDOW[slot_end..fade_end];
    assert!(fade_body.contains("set_visible(true)"));
    assert!(fade_body.contains("set_opacity"));
    let chrome_end = WINDOW[fade_end..]
        .find("fn append_tree_row")
        .expect("append")
        + fade_end;
    let chrome_body = &WINDOW[fade_end..chrome_end];
    let pin_at = chrome_body.find("view-pin-symbolic").expect("pin icon");
    let dot_at = chrome_body
        .find("media-record-symbolic")
        .expect("change dot");
    assert!(pin_at < dot_at, "pin column stays left of the change dot");
    assert!(chrome_body.contains("changes-pending-dot"));
    assert!(chrome_body.contains("files-row-pin"));
    assert!(chrome_body.contains("files-row-change-dot"));
    assert!(chrome_body.contains("tree_chrome_slot()"));
    assert!(chrome_body.contains("set_pixel_size(TREE_PIN_PX)"));
    assert!(chrome_body.contains("set_pixel_size(TREE_CHANGE_DOT_PX)"));
    assert!(WINDOW.contains("const TREE_PIN_PX: i32 = 12;"));
    assert!(WINDOW.contains("const TREE_CHANGE_DOT_PX: i32 = 8;"));
    assert!(WINDOW.contains("const TREE_CHROME_END_PAD: i32 = 2;"));
    assert!(WINDOW.contains("set_margin_end(TREE_CHROME_END_PAD)"));
    assert!(chrome_body.contains("set_halign(gtk::Align::End)"));
    assert!(chrome_body.contains("TREE_CHROME_GAP"));
    assert!(WINDOW.contains("changes_pending.set_pixel_size(8)"));
    let append = WINDOW.find("fn append_tree_row").expect("append");
    let append_end = WINDOW[append..]
        .find("fn highlight_tree_place")
        .expect("highlight")
        + append;
    let append_body = &WINDOW[append..append_end];
    let name_at = append_body.find("box_.append(&name)").expect("name");
    let chrome_at = append_body.find("tree_row_chrome").expect("chrome call");
    assert!(name_at < chrome_at);
    let highlight = WINDOW.find("fn highlight_tree_place").expect("highlight");
    let highlight_end = WINDOW[highlight..]
        .find("fn reveal_tree_path")
        .expect("reveal")
        + highlight;
    let highlight_body = &WINDOW[highlight..highlight_end];
    assert!(highlight_body.contains("worklist_has_pin"));
    assert!(highlight_body.contains("sync_tree_row_chrome"));
    assert!(highlight_body.contains("sync_name_uncommitted"));
    assert!(WINDOW.contains("connect_pins_changed"));
    assert!(WINDOW.contains("highlight_tree_place(&reload)"));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("fn connect_pins_changed"));
    assert!(EDITOR.contains("on_pins_changed"));
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    for selector in [
        "image.files-row-pin",
        "image.files-row-change-dot",
        "@accent_color",
        "@accent_fg_color",
    ] {
        assert!(CSS.contains(selector), "missing {selector}");
    }
    let rule_at = CSS.find("image.files-row-pin").expect("pin rule");
    let rule = &CSS[rule_at..rule_at + 500];
    assert!(!rule.contains('#'));
}

#[test]
fn edited_file_menu_lists_openable_uncommitted_paths() {
    use EditedFileKind::{Added, Conflicted, Deleted, Modified, Untracked};
    let entries = vec![
        EditedCandidate {
            rel: "README.md".into(),
            staged: None,
            unstaged: Some(Modified),
            modified_ms: 0,
        },
        EditedCandidate {
            rel: "gone.rs".into(),
            staged: None,
            unstaged: Some(Deleted),
            modified_ms: 0,
        },
        EditedCandidate {
            rel: "staged-del.rs".into(),
            staged: Some(Deleted),
            unstaged: None,
            modified_ms: 0,
        },
        EditedCandidate {
            rel: "new.txt".into(),
            staged: None,
            unstaged: Some(Untracked),
            modified_ms: 0,
        },
        EditedCandidate {
            rel: "src/added.rs".into(),
            staged: Some(Added),
            unstaged: None,
            modified_ms: 0,
        },
        EditedCandidate {
            rel: "src/conflict.rs".into(),
            staged: Some(Conflicted),
            unstaged: Some(Conflicted),
            modified_ms: 0,
        },
    ];
    let menu = edited_file_menu(&entries, &[], 0, Some("README.md"));
    assert!(menu.active);
    assert!(edited_file_menu_active(2));
    assert!(!edited_file_menu_active(1));
    assert_eq!(
        menu.rows
            .iter()
            .map(|row| row.rel.as_str())
            .collect::<Vec<_>>(),
        vec!["new.txt", "src/added.rs", "src/conflict.rs"]
    );
    assert!(menu.rows.iter().all(|row| !row.highlight));
    assert!(menu.rows.iter().all(|row| row.rel != "README.md"));
    assert_eq!(menu.rows[0].label, "./new.txt");
    assert_eq!(edited_file_label("src/added.rs"), "./src/added.rs");
    assert_eq!(edited_menu_button_label(""), WORKLIST_LABEL);
    assert_eq!(edited_menu_button_label("./README.md"), "./README.md");
    assert_eq!(WORKLIST_LABEL, "Worklist (Ctrl+E)");
    assert!(worklist_label_idle(true, false));
    assert!(!worklist_label_idle(true, true));
    assert!(!worklist_label_idle(false, false));
    let one = edited_file_menu(&entries[..1], &[], 0, Some("README.md"));
    assert!(!one.active);
    let one_idle = edited_file_menu(&entries[..1], &[], 0, None);
    assert!(one_idle.active);
    assert_eq!(edited_menu_nav_index(3, None, 1), Some(0));
    assert_eq!(edited_menu_nav_index(3, Some(0), 1), Some(1));
    assert_eq!(edited_menu_nav_index(3, Some(2), 1), Some(2));
    assert_eq!(edited_menu_nav_index(3, Some(0), -1), Some(0));
    assert_eq!(edited_menu_nav_index(3, None, -1), Some(2));
    assert_eq!(edited_menu_nav_index(0, None, 1), None);
    assert_eq!(edited_menu_initial_index(4, Some(2)), Some(2));
    assert_eq!(edited_menu_initial_index(4, None), Some(0));
    assert_eq!(edited_menu_initial_index(0, None), None);
    assert!(editor_highlights(1024));
    assert!(!editor_highlights(EDITOR_HIGHLIGHT_MAX + 1));
    assert!(fence_highlights(FENCE_HIGHLIGHT_MAX));
    assert!(!fence_highlights(FENCE_HIGHLIGHT_MAX + 1));
    assert!(!markdown_preview_yields(MD_PREVIEW_SYNC_BLOCKS, 0));
    assert!(markdown_preview_yields(MD_PREVIEW_SYNC_BLOCKS + 1, 0));
    assert!(markdown_preview_yields(1, MD_PREVIEW_SYNC_FENCE_CHARS + 1));
    assert!(edited_path_shows_menu(1, false));
    assert!(!edited_path_shows_menu(0, false));
    assert!(!edited_path_shows_menu(1, true));
    assert!(one.rows.is_empty());
    let from_clean = edited_file_menu(&entries, &[], 0, Some("src/clean.rs"));
    assert!(from_clean.active);
    assert!(from_clean.rows.iter().all(|row| !row.current));
    assert_eq!(file_path_max_px(1000, 80, 120, false, 500, 12), 788);
    assert_eq!(file_path_max_px(1000, 80, 120, true, 500, 12), 408);
    assert_eq!(file_path_max_px(1000, 480, 40, true, 500, 12), 8);
    assert_eq!(file_path_max_px(200, 180, 40, false, 100, 12), 0);
    // A cold measure of one row must still cover every file.
    assert_eq!(edited_menu_heights(5, 32, 320), (160, 160));
    assert_eq!(edited_menu_heights(5, 40, 320), (200, 200));
    assert_eq!(edited_menu_heights(5, 200, 320), (200, 200));
    assert_eq!(edited_menu_heights(20, 800, 320), (800, 320));
    assert_eq!(edited_menu_heights(0, 0, 320), (1, 1));
    assert!(!edited_menu_press_closes(false, false, false));
    assert!(!edited_menu_press_closes(true, true, false));
    assert!(!edited_menu_press_closes(true, false, true));
    assert!(edited_menu_press_closes(true, false, false));
    assert_eq!(
        edited_menu_placement(10.0, 20.0, 80.0, 34.0, 200, 100, 1000, 800, 320, 1),
        Some((10, 53, 200, 100))
    );
    assert_eq!(
        edited_menu_placement(10.0, 20.0, 80.0, 34.0, 40, 900, 1000, 800, 320, 1),
        Some((10, 53, 80, 320))
    );
    assert_eq!(
        edited_menu_placement(900.0, 20.0, 40.0, 34.0, 400, 100, 1000, 800, 320, 1),
        Some((900, 53, 92, 100))
    );
    assert_eq!(
        edited_menu_placement(10.0, 20.0, 80.0, 34.0, 200, 100, 0, 800, 320, 1),
        None
    );
    assert_eq!(
        edited_menu_placement(10.0, 20.0, 80.0, 34.0, 200, 100, 1000, 0, 320, 1),
        None
    );
    assert!(scroll_content_needs_reset(200, 200, 80));
    assert!(scroll_content_needs_reset(80, 80, 200));
    assert!(!scroll_content_needs_reset(200, 200, 200));
    assert!(!scroll_content_needs_reset(-1, -1, 40));
    assert!(scroll_content_needs_reset(200, -1, -1));
    assert!(!scroll_content_needs_reset(-1, -1, -1));
    assert_eq!(edited_overlay_rect(None), (0, 0, 1, 1));
    assert_eq!(edited_overlay_rect(Some((4, 5, 6, 7))), (4, 5, 6, 7));
}

#[test]
fn worklist_orders_newest_modified_first() {
    use EditedFileKind::{Deleted, Modified};
    let row = |rel: &str, kind: EditedFileKind, modified_ms: i64| EditedCandidate {
        rel: rel.into(),
        staged: None,
        unstaged: Some(kind),
        modified_ms,
    };
    let entries = vec![
        row("old.txt", Modified, 10),
        row("mid.txt", Modified, 20),
        row("new-b.txt", Modified, 40),
        row("new-a.txt", Modified, 40),
        row("gone.txt", Deleted, 99),
    ];
    let menu = edited_file_menu(&entries, &[], 0, Some("mid.txt"));
    assert_eq!(
        menu.rows
            .iter()
            .map(|row| row.rel.as_str())
            .collect::<Vec<_>>(),
        vec!["new-a.txt", "new-b.txt", "old.txt"]
    );
    assert!(menu.rows.iter().all(|row| !row.highlight));
    assert!(menu.rows.iter().all(|row| row.rel != "mid.txt"));
    let middle = edited_file_menu(
        &entries,
        &["a.md".into(), "mid.txt".into(), "z.md".into()],
        3,
        Some("mid.txt"),
    );
    assert_eq!(
        middle
            .rows
            .iter()
            .map(|row| row.rel.as_str())
            .collect::<Vec<_>>(),
        vec!["a.md", "z.md", "new-a.txt", "new-b.txt", "old.txt"]
    );
    assert!(middle.rows.iter().all(|row| !row.highlight));
    assert_eq!(middle.rows[0].rel, "a.md");
    assert!(menu.rows.iter().all(|row| row.rel != "gone.txt"));
    assert!(menu.rows.iter().all(|row| !row.pinned));
}

#[test]
fn worklist_pins_stay_first_after_a_commit() {
    use EditedFileKind::Modified;
    let row = |rel: &str, modified_ms: i64| EditedCandidate {
        rel: rel.into(),
        staged: None,
        unstaged: Some(Modified),
        modified_ms,
    };
    let entries = vec![row("dirty-new.rs", 90), row("pinned-dirty.rs", 1)];
    let pins = vec!["clean.md".to_string(), "pinned-dirty.rs".to_string()];
    let menu = edited_file_menu(&entries, &pins, pins.len(), Some("dirty-new.rs"));
    assert!(menu.active);
    assert_eq!(
        menu.rows
            .iter()
            .map(|row| (row.rel.as_str(), row.pinned))
            .collect::<Vec<_>>(),
        vec![("clean.md", true), ("pinned-dirty.rs", true),]
    );
    assert!(menu.rows.iter().all(|row| !row.highlight));
    assert!(menu.rows.iter().all(|row| row.rel != "dirty-new.rs"));
    let one_pin = edited_file_menu(&entries[..1], &["clean.md".into()], 1, Some("dirty-new.rs"));
    assert!(one_pin.active);
    let stored_only = edited_file_menu(&[], &[], 2, Some("dirty-new.rs"));
    assert!(stored_only.active);
    assert!(stored_only.rows.is_empty());
    assert_eq!(worklist_shared_width(80, 200, 40, 300), 200);
    assert_eq!(worklist_shared_width(80, 200, 40, 100), 120);
    assert_eq!(worklist_shared_width(180, 40, 40, 100), 220);
    assert_eq!(worklist_shared_width(400, 80, 40, 200), 440);
    assert_eq!(worklist_shared_width(80, 40, 20, 0), 100);
    assert_eq!(worklist_copy_text("src/a.rs"), "./src/a.rs");
    assert_eq!(worklist_copy_text(""), "./");
    assert_eq!(worklist_copy_accel(true, false), &["<Control>c"]);
    assert!(worklist_copy_accel(false, false).is_empty());
    assert!(worklist_copy_accel(true, true).is_empty());
    assert!(worklist_copy_accel(false, true).is_empty());
    assert!(worklist_header_pin_shown(true, false, true));
    assert!(!worklist_header_pin_shown(true, true, true));
    assert!(!worklist_header_pin_shown(false, false, true));
    assert!(!worklist_header_pin_shown(true, false, false));
    assert!(worklist_closes_on_action("win.show-github-tab"));
    assert!(worklist_closes_on_action("win.push"));
    assert!(worklist_closes_on_action("win.show-history-tab"));
    assert!(worklist_closes_on_action("win.open-repository-list"));
    assert!(worklist_closes_on_action("win.github-catalog"));
    assert!(worklist_closes_on_action("win.show-files-tab"));
    assert!(!worklist_closes_on_action("win.edited-files"));
    assert!(!worklist_closes_on_action("win.worklist-pin"));
    assert!(!worklist_closes_on_action("win.save-file"));
    assert!(worklist_nav_actions().contains(&"win.show-github-tab"));
    assert!(worklist_pin_chord(true, false, true, true, false, false));
    assert!(worklist_pin_chord(false, true, true, true, false, false));
    assert!(!worklist_pin_chord(true, false, true, false, false, false));
    assert!(!worklist_pin_chord(true, false, true, true, true, false));
    assert_eq!(tree_pin_menu_label(false), "Pin to Worklist");
    assert_eq!(tree_pin_menu_label(true), "Unpin from Worklist");
}

#[test]
fn edited_file_menu_comes_from_status_not_keystrokes() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("file-edited-menu"));
    assert!(EDITOR.contains("set_visible_child_name(\"plain\")"));
    assert!(EDITOR.contains("FILE_EDITED_MENU_MS: u32 = 220"));
    assert!(EDITOR.contains("Easing::EaseOutCubic"));
    assert!(!EDITOR.contains("editor_layer.add_overlay(&edited_panel)"));
    assert!(EDITOR.contains("fn bind_menu_host"));
    assert!(EDITOR.contains("host.queue_allocate()"));
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    let drop = CSS.find(".file-edited-dropdown {").expect("dropdown");
    let block = &CSS[drop..drop + CSS[drop..].find('}').expect("end")];
    assert!(block.contains("border-top-left-radius: 0"));
    assert!(EDITOR.contains("fn toggle_edited_menu"));
    assert!(EDITOR.contains("fn sync_path_cap"));
    assert!(EDITOR.contains("propagate_natural_height(false)"));
    assert!(EDITOR.contains("edited_rows_shown"));
    assert!(EDITOR.contains("edited_menu_heights"));
    let open = EDITOR.find("fn open_edited_menu").expect("open");
    let open_body = &EDITOR[open..EDITOR.find("fn sync_path_tooltip").expect("tip")];
    assert!(open_body.contains("show_edited_frame"));
    assert!(open_body.contains("edited_menu_placement"));
    assert!(open_body.contains("host.queue_allocate()"));
    assert!(!open_body.contains("edited_panel.queue_allocate()"));
    assert!(!open_body.contains(".allocate("));
    assert!(!open_body.contains("header_row.queue_allocate"));
    assert!(open_body.contains("&self.edited_panel"));
    const POLICY: &str = include_str!("../../../../worktree/policy.rs");
    assert!(POLICY.contains("fn edited_menu_press_closes"));
    assert!(POLICY.contains("fn edited_menu_placement"));
    assert!(POLICY.contains("fn edited_overlay_rect"));
    assert!(POLICY.contains("fn scroll_content_needs_reset"));
    let assign = EDITOR
        .find("fn assign_edited_scroll_content")
        .expect("scroll assign");
    let assign_body =
        &EDITOR[assign..EDITOR[assign..].find("fn edited_target_w").unwrap_or(400) + assign];
    let clear_min = assign_body
        .find("set_min_content_width(-1)")
        .expect("clear min");
    let set_max = assign_body
        .find("set_max_content_width(width)")
        .expect("set max");
    assert!(clear_min < set_max);
    assert!(include_str!("../../../../main.rs").contains("win.edited-files"));
    assert!(include_str!("../../../../main.rs").contains("win.edited-files\", &[\"<Control>e\"]"));
    assert!(EDITOR.contains("fn apply_source_mark"));
    assert!(EDITOR.contains("begin_user_action"));
    assert!(EDITOR.contains("end_user_action"));
    assert!(EDITOR.contains("crate::markdown::marks::toggle_mark"));
    assert!(include_str!("../../../../app/chrome.rs").contains("Worklist"));
    assert!(include_str!("../../../../app/chrome.rs").contains("Pin file"));
    assert!(!include_str!("../../../../app/chrome.rs").contains("Recent Edits"));
    assert!(include_str!("../../../../main.rs").contains("win.worklist-pin"));
    assert!(include_str!("../../../../main.rs").contains("worklist_pin_accels"));
    assert!(POLICY.contains("<Control><Shift>period"));
    assert!(POLICY.contains("<Control><Shift>greater"));
    assert!(EDITOR.contains("fn edited_menu_move"));
    assert!(EDITOR.contains("fn edited_menu_activate"));
    assert!(EDITOR.contains("edited-nav-current"));
    assert!(EDITOR.contains("Key::Return"));
    assert!(EDITOR.contains("Key::Down"));
    const BIND: &str = include_str!("../../../../app/window/session_bind.rs");
    assert!(BIND.contains("edited_menu_is_open"));
    assert!(BIND.contains("edited_menu_move"));
    assert!(BIND.contains("edited_menu_activate"));
    assert!(BIND.contains("EditedMenuNav::Close"));
    assert!(BIND.contains("EditedMenuNav::Unpin"));
    assert!(BIND.contains("worklist-pin"));
    assert!(EDITOR.contains("Clear all pins"));
    assert!(EDITOR.contains("user-trash-symbolic"));
    let bar = EDITOR.find("edited_bar.append(&path_menu)").expect("bar");
    let pin = EDITOR[bar..]
        .find("edited_bar.append(&header_pin)")
        .expect("pin");
    let copy = EDITOR[bar..]
        .find("edited_bar.append(&copy_path)")
        .expect("copy");
    let clear = EDITOR[bar..]
        .find("edited_bar.append(&clear_pins)")
        .expect("clear");
    assert!(pin < copy && copy < clear);
    assert!(EDITOR.contains("edit-copy-symbolic"));
    assert!(EDITOR.contains("file-edited-copy-path"));
    assert!(EDITOR.contains("fn copy_worklist_path"));
    assert!(EDITOR.contains("fn flash_copy_path"));
    assert!(EDITOR.contains("\"Copied\""));
    assert!(EDITOR.contains("set_visible_child_name(\"copied\")"));
    assert!(EDITOR.contains("StackTransitionType::Crossfade"));
    assert!(CSS.contains("file-edited-copied-label"));
    assert!(CSS.contains("@keyframes file-edited-copied"));
    assert!(EDITOR.contains("worklist_copy_text"));
    assert!(CSS.contains("button.flat.file-edited-copy-path"));
    assert!(BIND.contains("copy-worklist-path"));
    assert!(BIND.contains("connect_worklist_open"));
    assert!(BIND.contains("sync_worklist_copy_accel"));
    assert!(!include_str!("../../../../main.rs").contains("win.copy-worklist-path"));
    assert!(include_str!("../../../../app/chrome.rs").contains("Copy Worklist path"));
    const SIDEBAR_COPY: &str = include_str!("../../../../app/window/sidebar.rs");
    assert!(SIDEBAR_COPY.contains("fn sync_worklist_copy_accel"));
    assert!(SIDEBAR_COPY.contains("win.copy-worklist-path"));
    assert!(SIDEBAR_COPY.contains("worklist_copy_accel"));
    assert!(EDITOR.contains("Go to GitHub to Commit"));
    assert!(EDITOR.contains("fn play_edited_frame"));
    assert!(!EDITOR.contains("WORKLIST_HEADER"));
    let present = EDITOR.find("fn present_worklist_header").expect("header");
    let present_body =
        &EDITOR[present..EDITOR.find("fn restore_worklist_button").expect("restore")];
    assert!(!present_body.contains("set_label"));
    assert!(present_body.contains("sync_undo_redo"));
    let restore = EDITOR.find("fn restore_worklist_button").expect("restore");
    let restore_body = &EDITOR[restore
        ..EDITOR[restore..]
            .find("fn play_edited_frame")
            .expect("play")
            + restore];
    assert!(restore_body.contains("sync_undo_redo"));
    assert!(EDITOR.contains("file-edited-bar"));
    assert!(EDITOR.contains("file-edited-header-pin"));
    assert!(EDITOR.contains("fn sync_header_pin"));
    assert!(EDITOR.contains("worklist_shared_width"));
    assert!(CSS.contains("transition: opacity 160ms ease"));
    assert!(CSS.contains(".file-edited-dropdown.file-edited-joined"));
    assert!(CSS.contains("border-radius: 12px 12px 0 0"));
    assert!(EDITOR.contains("fn shrink_worklist_bar"));
    assert!(BIND.contains("accels_for_action"));
    assert!(BIND.contains("worklist_nav_actions"));
    assert!(BIND.contains("activate_github_tab"));
    assert!(EDITOR.contains("view-pin-symbolic"));
    assert!(EDITOR.contains("fn toggle_worklist_pin"));
    assert!(EDITOR.contains("fn unpin_worklist_target"));
    const SIDEBAR: &str = include_str!("../../../../app/window/sidebar.rs");
    assert!(SIDEBAR.contains("edited_menu_is_open"));
    let sidebar_key = SIDEBAR
        .find("fn handle_sidebar_key")
        .expect("handle_sidebar_key");
    let sidebar_key_end = SIDEBAR[sidebar_key..]
        .find("let enter_field")
        .expect("enter_field")
        + sidebar_key;
    let sidebar_key_body = &SIDEBAR[sidebar_key..sidebar_key_end];
    assert!(
        sidebar_key_body.contains("version_menu.is_open()"),
        "arrow keys must reach the Versions list, not the file tree"
    );
    assert!(
        sidebar_key_body.contains("ToolsTerminalKey::Yield"),
        "a focused Tools terminal yields before the Versions list"
    );
    assert!(CSS.contains("button.flat.file-edited-row.edited-nav-current"));
    assert!(EDITOR.contains("fn edited_row_span"));
    assert!(EDITOR.contains(".vexpand(true)"));
    assert!(EDITOR.contains("RECENT_EDITS_IDLE_CLASS"));
    assert!(CSS.contains("label.heading.recent-edits-idle"));
    assert!(CSS.contains("color: alpha(@theme_fg_color, 0.72)"));
    assert!(!CSS.contains("label.heading.recent-edits-idle {\n  color: #"));
    assert!(BIND.contains("edited-files"));
    assert!(BIND.contains("file-edited-dropdown"));
    assert!(BIND.contains("picker-dropdown"));
    assert!(BIND.contains("bind_menu_host"));
    assert!(BIND.contains("edited_menu_rect"));
    assert!(BIND.contains("click_closes_picker"));
    let cap = EDITOR.find("fn path_limit_px").expect("cap");
    let cap_body = &EDITOR[cap..EDITOR.find("fn clear_pins_width").expect("clear")];
    assert!(cap_body.contains("covering_split"));
    assert!(cap_body.contains("file_path_max_px"));
    assert!(cap_body.contains("header_slot_px"));
    assert!(!cap_body.contains("+ 8"));
    let sync_cap = EDITOR.find("fn sync_path_cap").expect("sync cap");
    let sync_body = &EDITOR[sync_cap
        ..EDITOR
            .find("pub(crate) fn cancel_autosave")
            .expect("autosave")];
    assert!(sync_body.contains("path_limit_px"));
    assert!(EDITOR.contains("fn refresh_edited_menu"));
    assert!(EDITOR.contains("set_edited_candidates"));
    assert!(EDITOR.contains("connect_edited_file"));
    assert!(!EDITOR.contains("load_status"));
    const CHANGES: &str = include_str!("../../../../app/window/files_changes.rs");
    assert!(CHANGES.contains("fn sync_edited_file_menu"));
    assert!(CHANGES.contains("set_edited_candidates"));
    const TREE: &str = include_str!("../ui/files_tree.rs");
    let save = TREE.find("pub(crate) fn save_editor_file").expect("save");
    let save_body = &TREE[save..TREE.find("pub(crate) fn show_repo_tab").expect("next")];
    assert!(save_body.contains("refresh_changes"));
    assert!(!save_body.contains("load_status"));
    assert!(BIND.contains("connect_edited_file"));
    assert!(BIND.contains("reveal_tree_path"));
}

#[test]
fn worklist_open_bar_overlays_tools_and_versions() {
    const EDITOR: &str = include_str!("editor.rs");
    const BIND: &str = include_str!("../../../../app/window/session_bind.rs");
    const POLICY: &str = include_str!("../../../../worktree/policy.rs");
    let bind = EDITOR.find("fn bind_menu_host").expect("bind");
    let bind_body = &EDITOR[bind..EDITOR.find("fn edited_menu_is_open").expect("open flag")];
    assert!(
        bind_body.contains("add_overlay(&self.edited_bar)"),
        "the open bar must be added to the menu host"
    );
    assert!(bind_body.contains("set_clip_overlay(&self.edited_bar, false)"));
    assert!(bind_body.contains("edited_bar_slot"));
    assert!(BIND.contains("file-edited-bar"));
    assert!(BIND.contains("edited_bar_rect"));
    assert!(BIND.contains("fn menu_host_child_position"));
    let position = BIND.find("connect_get_child_position").expect("position");
    let after = &BIND[position..];
    let handler_end = after
        .find("\n    if let Some(settings)")
        .unwrap_or(after.len());
    assert!(
        after[..handler_end].contains("menu_host_child_position"),
        "get_child_position must place the open bar"
    );
    let place = BIND.find("fn menu_host_child_position").expect("place");
    let place_end = BIND[place..]
        .find("\npub(crate) fn wire_reload")
        .expect("wire")
        + place;
    let place_body = &BIND[place..place_end];
    assert!(place_body.contains("file-edited-bar"));
    let present = EDITOR.find("fn present_worklist_header").expect("header");
    let present_body =
        &EDITOR[present..EDITOR.find("fn restore_worklist_button").expect("restore")];
    assert!(
        !present_body.contains("set_hexpand(true)"),
        "the open bar must not expand in the header"
    );
    let target = EDITOR.find("fn edited_target_w").expect("target");
    let target_body = &EDITOR[target..EDITOR[target..].find("\n    fn ").expect("next") + target];
    assert!(
        !target_body.contains("header_row.width()"),
        "bar room must not come from the header row"
    );
    assert!(target_body.contains("worklist_overlay_room"));
    let limit = EDITOR.find("fn path_limit_px").expect("limit");
    let limit_body = &EDITOR[limit..EDITOR.find("fn clear_pins_width").expect("clear")];
    assert!(limit_body.contains("worklist_overlay_room"));
    let frame = EDITOR.find("fn show_edited_frame").expect("frame");
    let frame_body = &EDITOR[frame..EDITOR.find("fn present_worklist_header").expect("present")];
    assert!(frame_body.contains("list_w: width"));
    assert!(frame_body.contains("bar_w: width"));
    assert!(frame_body.contains("edited_open_bar_rect"));
    let dismiss = EDITOR.find("fn edited_dismiss_bounds").expect("dismiss");
    let dismiss_body = &EDITOR[dismiss..EDITOR.find("fn dismiss_edited_menu").expect("close")];
    assert!(dismiss_body.contains("edited_bar"));
    assert!(dismiss_body.contains("compute_bounds"));
    assert!(!dismiss_body.contains("edited_bar_dismiss_rect"));
    assert!(!POLICY.contains("edited_bar_dismiss_rect"));
    assert!(POLICY.contains("fn edited_open_bar_rect"));
    assert!(POLICY.contains("fn edited_overlay_room"));
    let versions_x = 200;
    let (x, y, w, h) = edited_open_bar_rect(40, 6, 34, 480, 900);
    assert_eq!((x, y, w, h), (40, 6, 480, 34));
    assert!(x + w > versions_x, "bar {w} at {x} must pass Versions");
    let capped = edited_open_bar_rect(40, 6, 34, 2000, 900);
    assert_eq!(capped.2, edited_overlay_room(900, 40));
    assert_eq!(capped.2, 852);
    assert!(capped.0 + capped.2 <= 900);
    assert!(capped.0 + capped.2 > versions_x);
    assert_eq!(edited_open_bar_rect(40, 6, 34, capped.2, 900).2, capped.2);
}

#[test]
fn files_uncommitted_name_uses_warning_color_without_hex() {
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    let start = CSS
        .find(".commit-file-name.files-uncommitted")
        .expect("name class");
    let end = CSS[start..].find('}').expect("rule end") + start;
    let rule = &CSS[start..=end];
    assert!(rule.contains("files-uncommitted"));
    assert!(rule.contains("@warning_color"));
    assert!(!rule.contains('#'));
    assert!(!rule.contains("max-width"));
    assert!(!rule.contains(":has("));
    assert!(!rule.contains("background"));
}

#[test]
fn watch_file_buffer_does_not_load_status() {
    const EDITOR: &str = include_str!("editor.rs");
    let watch = EDITOR.find("fn watch_file_buffer").expect("watch");
    let watch_body = &EDITOR[watch
        ..EDITOR[watch..]
            .find("fn rebuild_search_context")
            .expect("next")
            + watch];
    assert!(!watch_body.contains("load_status"));
    assert!(!watch_body.contains("worktree_status"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let append = WINDOW.find("fn append_tree_row").expect("append");
    let highlight = WINDOW[append..]
        .find("fn highlight_tree_place")
        .expect("highlight")
        + append;
    assert!(WINDOW[append..highlight].contains("sync_name_uncommitted"));
    assert!(WINDOW[append..highlight].contains("row.node.is_dir"));
    let reveal = WINDOW[highlight..]
        .find("fn reveal_tree_path")
        .expect("reveal")
        + highlight;
    let highlight_body = &WINDOW[highlight..reveal];
    assert!(highlight_body.contains("row_shows_uncommitted_change"));
    assert!(highlight_body.contains("files_uncommitted_class"));
    assert!(!highlight_body.contains("load_status"));
    assert!(!highlight_body.contains("worktree_status"));
    let save = WINDOW.find("pub(crate) fn save_editor_file").expect("save");
    let save_body = &WINDOW[save..WINDOW[save..]
        .find("pub(crate) fn show_repo_tab")
        .expect("next")
        + save];
    let saved_at = save_body.find("mark_saved").expect("mark_saved");
    let refresh_at = save_body
        .find("refresh_changes")
        .expect("refresh after save");
    assert!(saved_at < refresh_at);
    let commit = WINDOW.find("git::commit_index").expect("commit");
    assert!(WINDOW[commit..commit + 1600].contains("refresh_changes"));
}

#[test]
fn file_versions_sensitive_only_for_real_files() {
    assert!(file_versions_sensitive(true, false));
    assert!(!file_versions_sensitive(false, false));
    assert!(!file_versions_sensitive(true, true));
    assert!(!file_versions_sensitive(false, true));
    assert!(file_versions_offered(true, false, false));
    assert!(!file_versions_offered(true, false, true));
    assert!(!file_versions_offered(false, false, false));
    assert!(!file_versions_offered(true, true, false));
    assert_eq!(versions_pdf_tooltip(), "Versions aren't available for PDFs");
    assert!(versions_actions_enabled(true, false));
    assert!(!versions_actions_enabled(true, true));
    assert!(!versions_actions_enabled(false, false));
    assert!(versions_stays_open(true, true));
    assert!(!versions_stays_open(false, true));
    assert!(!versions_stays_open(true, false));
    assert!(!versions_stays_open(false, false));
    assert_eq!(versions_commit_message_icon(), "help-about-symbolic");
    assert_eq!(versions_copy_icon(), "application-exit-symbolic");
    assert_eq!(versions_close_label(), "Close");
    assert!(version_plain_activate(true, false, false, false, false));
    assert!(!version_plain_activate(false, false, false, false, false));
    assert!(!version_plain_activate(true, true, false, false, false));
    assert!(!version_plain_activate(true, false, true, false, false));
    assert!(!version_plain_activate(true, false, false, true, false));
    assert!(!version_plain_activate(true, false, false, false, true));
    const PREVIEW: &str = include_str!("../../../../app/window/preview_host.rs");
    assert!(PREVIEW.contains("file-versions-step"));
    assert!(PREVIEW.contains("file-edited-menu"));
    assert!(PREVIEW.contains("\"<Alt>Left\""));
    assert!(PREVIEW.contains("\"<Alt>Right\""));
    assert!(PREVIEW.contains("tooltip_with_shortcut(\"Copy into current file\", \"Return\")"));
    assert!(PREVIEW.contains("tooltip_with_shortcut(\"Commit message\", \"<Control>m\")"));
    assert!(PREVIEW.contains("commit-message"));
    assert!(PREVIEW.contains("commit-hash"));
    assert!(PREVIEW.contains("version-commit-subject"));
    assert!(PREVIEW.contains("fn toggle_version_message"));
    assert!(PREVIEW.contains("set_focusable(false)"));
    assert!(PREVIEW.contains("select_region(0, 0)"));
    assert!(PREVIEW.contains("commit-history"));
    assert!(PREVIEW.contains("version-commit-close"));
    assert!(PREVIEW.contains("window-close-symbolic"));
    assert!(PREVIEW.contains("version_commit_close.set_focusable(false)"));
    assert!(PREVIEW.contains("version_commit_history.grab_focus()"));
    assert!(PREVIEW.contains("line_change_only_check_tooltip()"));
    assert!(PREVIEW.contains("\"<Control>l\""));
    assert!(PREVIEW.contains("open_history_commit"));
    assert_eq!(
        version_commit_title("2026-09-13 14:02", "abc1234"),
        "2026-09-13 14:02  abc1234"
    );
    const BIND: &str = include_str!("../../../../app/window/session_bind.rs");
    assert!(BIND.contains("version-older"));
    assert!(BIND.contains("version-newer"));
    assert!(BIND.contains("version-message"));
    assert!(BIND.contains("sync_version_step_accels"));
    const SIDEBAR: &str = include_str!("../../../../app/window/sidebar.rs");
    assert!(SIDEBAR.contains("fn sync_version_step_accels"));
    assert!(SIDEBAR.contains("win.version-older\", &[\"<Alt>Left\"]"));
    assert!(SIDEBAR.contains("win.version-newer\", &[\"<Alt>Right\"]"));
    assert!(SIDEBAR.contains("win.version-message\", &[\"<Control>m\"]"));
    assert!(SIDEBAR.contains("win.toggle-index\", &[\"<Control>m\"]"));
    assert!(SIDEBAR.contains("version_restore.emit_clicked()"));
    assert!(SIDEBAR.contains("focus_is_tools_widget"));
    assert!(SIDEBAR.contains("repo-tree-filter"));
    assert!(include_str!("../../../../main.rs").contains("win.toggle-line-changes"));
    assert!(include_str!("../../../../main.rs").contains("\"<Control>l\""));
    assert!(BIND.contains("toggle-line-changes"));
    assert!(SIDEBAR.contains("win.toggle-line-changes\", &[]"));
    assert!(SIDEBAR.contains("win.toggle-line-changes\", &[\"<Control>l\"]"));
    assert!(include_str!("../../../../app/chrome.rs").contains("\"Line changes\", \"<Ctrl>l\""));
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    assert!(CSS.contains("button.flat.file-edited-menu.file-versions-step"));
    assert!(CSS.contains("popover.version-commit"));
    assert!(CSS.contains("version-commit-message"));
    assert!(CSS.contains("button.commit-history"));
    assert!(CSS.contains("button.version-commit-close"));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("file-versions"));
    assert!(EDITOR.contains("document-open-recent-symbolic"));
    assert!(EDITOR.contains("fn header_versions_button"));
    assert!(EDITOR.contains("fn header_measure_button"));
    assert!(EDITOR.contains("ruler-right-symbolic"));
    assert!(!EDITOR.contains("edit-select-symbolic"));
    let ruler = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/icons/Adwaita/view/ruler-right-symbolic.svg");
    assert!(
        ruler.is_file(),
        "vendored icon missing: {}",
        ruler.display()
    );
    assert!(EDITOR.contains("toggle_image_measure"));
    assert!(SIDEBAR.contains("toggle_image_measure"));
    assert!(SIDEBAR.contains("plain_measure_letter"));
    assert!(CSS.contains("button.flat.circular.file-measure"));
    assert!(EDITOR.contains("tooltip_with_shortcut"));
    assert!(EDITOR.contains("\"<Control><Shift>v\""));
    assert!(include_str!("../../../../main.rs").contains("win.toggle-versions"));
    assert!(include_str!("../../../../main.rs").contains("\"<Control><Shift>v\""));
    assert!(include_str!("../../../../app/window/session_bind.rs").contains("toggle-versions"));
    assert!(include_str!("../../../../app/window/session_bind.rs")
        .contains("versions.set_active(!versions.is_active())"));
    let accels = SIDEBAR
        .find("fn sync_sidebar_accels_for_tools_focus")
        .expect("accels");
    let accels_body = &SIDEBAR[accels
        ..SIDEBAR
            .find("pub(crate) fn clear_sidebar_file_preview")
            .expect("clear")];
    assert!(accels_body.contains("win.toggle-versions\", &[]"));
    assert!(accels_body.contains("win.toggle-versions\", &[\"<Control><Shift>v\"]"));
    assert!(include_str!("../../../../app/chrome.rs").contains("\"Versions\", \"<Ctrl><Shift>v\""));
    assert!(EDITOR.contains("fn sync_file_versions"));
    assert!(EDITOR.contains("ToggleButton"));
    assert!(!EDITOR.contains("file_restore"));
    assert!(!EDITOR.contains("soft_undo"));
    assert!(!time_machine_shows_then_title());
    assert_eq!(time_machine_current_label(), "Current");
    assert_eq!(line_change_only_check_label(), "Changes");
    assert_eq!(line_change_only_check_icon(), "delta-symbolic");
    assert_eq!(line_change_only_check_tooltip(), "Show line changes");
    let delta = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/icons/Adwaita/view/delta-symbolic.svg");
    assert!(
        delta.is_file(),
        "vendored icon missing: {}",
        delta.display()
    );
    assert_eq!(
        version_dropdown_label("2026-09-13 14:02", "abc1234", "add extra"),
        "2026-09-13 14:02  abc1234  add extra",
    );
    assert!(include_str!("../../../../app/chrome.rs").contains("\"Commit message\", \"<Ctrl>m\""));
    assert!(CSS.contains(".file-versions-sizer {"));
    let versions_rule = {
        let start = CSS.find(".file-versions-sizer {").expect("versions sizer");
        let end = CSS[start..].find('}').expect("sizer end") + start;
        &CSS[start..=end]
    };
    assert!(versions_rule.contains("margin-left: 6px"));
    let sync_rule = {
        let start = CSS.find(".gitignore-sync-sizer {").expect("sync sizer");
        let end = CSS[start..].find('}').expect("sizer end") + start;
        &CSS[start..=end]
    };
    assert!(sync_rule.contains("min-width: 168px"));
    assert!(sync_rule.contains("margin-left: 6px"));
    let mode_rule = {
        let start = CSS.find(".md-mode-sizer {").expect("mode sizer");
        let end = CSS[start..].find('}').expect("sizer end") + start;
        &CSS[start..=end]
    };
    assert!(mode_rule.contains("margin-left: 6px"));
    assert!(!EDITOR.contains("versions_sizer.set_margin_start"));
    assert!(!EDITOR.contains("md_mode_sizer.set_margin_start"));
    assert!(!include_str!("gitignore_sync.rs").contains("set_margin_start"));
    let placed = EDITOR.find("connect_get_child_position").expect("position");
    let placed_body = &EDITOR[placed..EDITOR.find("md_mode_motion.connect_enter").expect("enter")];
    assert!(placed_body.contains("(gitignore_sizer.compute_bounds(overlay)?, true)"));
    assert!(placed_body.contains("(versions_sizer.compute_bounds(overlay)?, false)"));
    assert!(placed_body.contains("(pdf_settings_sizer.compute_bounds(overlay)?, false)"));
    let gear = CSS
        .find(".file-pdf-settings-sizer {")
        .expect("pdf settings sizer");
    let gear_end = CSS[gear..].find('}').expect("sizer end") + gear;
    let gear_rule = &CSS[gear..=gear_end];
    assert!(gear_rule.contains("min-width: 38px"));
    assert!(gear_rule.contains("min-height: 38px"));
    assert!(gear_rule.contains("margin-left: 6px"));
    assert!(CSS.contains("popover.file-pdf-settings contents"));
    assert!(CSS.contains("button.flat.file-pdf-settings"));
    assert!(EDITOR.contains("applications-system-symbolic"));
    assert!(EDITOR.contains("\"PDF settings\""));
    assert!(!EDITOR.contains("\"PDF settings\".into()"));
    let gear_icon = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("data/icons/Adwaita/settings/applications-system-symbolic.svg");
    assert!(
        gear_icon.is_file(),
        "vendored icon missing: {}",
        gear_icon.display()
    );
    assert!(!EDITOR.contains("pdf_settings_sizer.set_margin_start"));
    assert!(EDITOR.contains("file_versions_offered"));
    assert!(EDITOR.contains("versions_pdf_tooltip"));
    assert!(CSS.contains("button.flat.circular.file-versions {"));
    assert!(CSS.contains(".file-versions-bar"));
    assert!(CSS.contains("button.file-versions-menu"));
    assert!(CSS.contains("button.file-versions-text"));
    assert!(CSS.contains("button.flat.circular.file-versions-tool"));
    assert!(CSS.contains(".preview-pane-header"));
    let dropdown = {
        let start = CSS
            .find("button.file-versions-menu {")
            .expect("version menu css");
        &CSS[start..start + 120]
    };
    assert!(dropdown.contains("min-width: 0"));
    assert!(dropdown.contains("min-height: 34px"));
    assert!(!dropdown.contains("max-width"));
    let text_btn = {
        let start = CSS
            .find("button.file-versions-text {")
            .expect("text btn css");
        &CSS[start..start + 100]
    };
    assert!(text_btn.contains("min-height: 34px"));
    assert!(text_btn.contains("padding-top: 0"));
    let header = {
        let start = CSS.find(".preview-pane-header {").expect("header css");
        &CSS[start..start + 80]
    };
    assert!(header.contains("min-height: 38px"));
    assert!(header.contains("min-width: 0"));
    let both = {
        let start = CSS
            .find(".preview-before > .preview-pane-header,")
            .expect("both headers");
        &CSS[start..start + 160]
    };
    assert!(both.contains(".preview-after > .preview-pane-header"));
    assert!(both.contains("background-color: @window_bg_color"));
    let column = {
        let start = CSS
            .find(".preview-before.md-split-preview {")
            .expect("before column");
        &CSS[start..start + 80]
    };
    assert!(column.contains("background-color: @window_bg_color"));
}

#[test]
fn t16_editor_undo_enabled_preview_stays_false() {
    assert!(editor_undo_enabled());
    const EDITOR: &str = concat!(
        include_str!("editor.rs"),
        include_str!("../markdown/preview.rs"),
        include_str!("../markdown/split.rs"),
        include_str!("../../../../worktree/policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let rest = &EDITOR[start..];
    let end = rest.find("pub(crate) fn shows").expect("shows");
    let body = &rest[..end];
    assert!(body.contains("enable_undo(true)"));
    assert!(body.contains("editable(true)"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn build_preview_pane")
        .expect("build_preview_pane");
    let rest = &WINDOW[start..];
    let end = rest.find("ensure_diff_tags").expect("ensure_diff_tags");
    let body = &rest[..end];
    assert!(body.contains("enable_undo(false)"));
    assert!(!body.contains("enable_undo(true)"));
}

#[test]
fn t17_find_replace_does_not_call_write_file() {
    const POLICY: &str = include_str!("../../../../worktree/policy.rs");
    assert!(POLICY.contains("pub fn replace_in_str"));
    assert!(!POLICY.contains("write_file"));
    assert!(!POLICY.contains("fs::write"));
    const EDITOR: &str = include_str!("editor.rs");
    let new_at = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let new_rest = &EDITOR[new_at..];
    let new_end = new_rest.find("pub(crate) fn shows").expect("shows");
    let ui = &new_rest[..new_end];
    assert!(ui.contains("repo-find"));
    assert!(ui.contains("SearchContext"));
    assert!(!ui.contains("write_file"));
    assert!(!ui.contains("fs::write"));
}

#[test]
fn t18_search_defaults_wrap_case_insensitive() {
    let defaults = search_defaults();
    assert!(defaults.wrap);
    assert!(!defaults.case_sensitive);
    const EDITOR: &str = concat!(
        include_str!("editor.rs"),
        include_str!("../markdown/preview.rs"),
        include_str!("../markdown/split.rs"),
        include_str!("../../../../worktree/policy.rs"),
    );
    let start = EDITOR.find("pub(crate) fn new").expect("EditorPane::new");
    let rest = &EDITOR[start..];
    let end = rest.find("pub(crate) fn shows").expect("shows");
    let body = &rest[..end];
    assert!(body.contains("search_defaults()"));
    assert!(body.contains("set_wrap_around(true)") || body.contains("wrap_around"));
    assert!(body.contains("set_case_sensitive(false)") || body.contains("case_sensitive"));
}

#[test]
fn t19_replace_in_str_one_and_all() {
    assert_eq!(replace_in_str("abXab", "ab", "Y", false, true), "YXab");
    assert_eq!(replace_in_str("abXab", "ab", "Y", true, true), "YXY");
    assert_eq!(replace_in_str("abX", "AB", "Y", false, false), "YX");
    assert_eq!(replace_in_str("keep", "", "Y", true, true), "keep");
    assert_eq!(replace_in_str("keep", "", "Y", false, false), "keep");
}

#[test]
fn t20_find_replace_is_not_a_write() {
    const POLICY: &str = include_str!("../../../../worktree/policy.rs");
    assert!(POLICY.contains("pub fn replace_in_str"));
    assert!(!POLICY.contains("write_file"));
    assert!(!POLICY.contains("fs::write"));
    assert!(!POLICY.contains("Command"));
}

const SCROLL_ORACLE: &str = concat!(
    include_str!("editor.rs"),
    include_str!("../markdown/preview.rs"),
    include_str!("editor_scroll.rs"),
    include_str!("preview_scroll.rs"),
    include_str!("../../../../app/settings.rs"),
    include_str!("../../../../app/preferences.rs"),
    include_str!("../../../../../data/io.github.gitmanager.GitManager.gschema.xml"),
);

#[test]
fn t28_scroll_sync_schema_default_on() {
    const SCHEMA: &str =
        include_str!("../../../../../data/io.github.gitmanager.GitManager.gschema.xml");
    assert!(SCHEMA.contains("<key name=\"scroll-sync\" type=\"b\">"));
    let key = SCHEMA
        .split("<key name=\"scroll-sync\"")
        .nth(1)
        .expect("key");
    assert!(key.contains("<default>true</default>"));
    assert!(include_str!("../../../../app/settings.rs").contains("KEY_SCROLL_SYNC"));
    assert!(include_str!("../../../../app/settings.rs").contains("\"scroll-sync\""));
}

#[test]
fn t29_preferences_hides_retired_display_switches() {
    const PREFS: &str = include_str!("../../../../app/preferences.rs");
    assert!(!PREFS.contains("Synchronize scrolling"));
    assert!(!PREFS.contains("Line change only"));
    assert!(PREFS.contains("Pin root README.md"));
    assert!(PREFS.contains("KEY_PIN_ROOT_README"));
    assert!(PREFS.contains("title(\"Repository\")"));
    assert!(PREFS.contains("GitHub Account"));
    assert!(PREFS.contains("Projects folder"));
    assert!(!PREFS.contains("title(\"Library\")"));
    assert!(!PREFS.contains("Client ID"));
    assert!(!PREFS.contains("title(\"Line Wrap\")"));
    assert!(include_str!("../../../../app/settings.rs").contains("fn scroll_sync"));
    let sync = include_str!("../../../../app/settings.rs");
    let body = sync.split("fn scroll_sync").nth(1).expect("scroll_sync");
    assert!(body.contains("true"));
}

#[test]
fn t30_sync_only_in_split_without_tools_overlay() {
    const EDITOR: &str = include_str!("editor.rs");
    let live = EDITOR.find("fn scroll_sync_live").expect("live");
    let body = &EDITOR[live..live + 280];
    assert!(body.contains("MdViewMode::Split"));
    assert!(!body.contains("tools_overlay"));
    assert!(body.contains("!self.covering_split.get()"));
    assert!(EDITOR.contains("fn push_scroll_sync"));
    assert!(EDITOR.contains("if !self.scroll_sync_live()"));
}

#[test]
fn t66_covering_and_mode_restore_last_scroll_span() {
    const EDITOR: &str = include_str!("editor.rs");
    const SYNC: &str = include_str!("../../../../markdown/scroll.rs");
    assert!(SYNC.contains("fn restore_peer"));
    assert!(SYNC.contains("fn restore_uncover"));
    assert!(SYNC.contains("fn records_viewer_scroll"));
    assert!(SYNC.contains("fn records_editor_scroll"));
    assert!(EDITOR.contains("fn restore_scroll_sync"));
    assert!(EDITOR.contains("fn restore_scroll_after_uncover"));
    let kind = EDITOR
        .find("fn recompute_index_kind")
        .expect("recompute_index_kind");
    let kind_body = &EDITOR[kind..kind + 400];
    assert!(kind_body.contains("covering_split.get()"));
    assert!(EDITOR.contains("last_driver"));
    assert!(EDITOR.contains("tools_slide_at_rest"));
    let flush_editor = EDITOR.find("fn flush_editor_scroll").expect("editor flush");
    let editor_body = &EDITOR[flush_editor..EDITOR.find("fn prefer_caret").expect("caret")];
    assert!(editor_body.contains("records_editor_scroll"));
    assert!(editor_body.contains("ScrollDriver::Editor"));
    let flush_viewer = EDITOR.find("fn flush_viewer_scroll").expect("viewer flush");
    let viewer_body =
        &EDITOR[flush_viewer..EDITOR.find("fn apply_anchor_to_viewer").expect("apply")];
    assert!(viewer_body.contains("records_viewer_scroll"));
    assert!(viewer_body.contains("ScrollDriver::Viewer"));
    let set_view = EDITOR
        .find("pub(crate) fn set_md_view")
        .expect("set_md_view");
    let set_body = &EDITOR[set_view..EDITOR.find("fn set_covering_split_view").expect("cover fn")];
    assert!(set_body.contains("restore_scroll_sync"));
    assert!(set_body.contains("md_split_stack_full"));
    assert!(set_body.contains("set_stack_full"));
    assert!(!set_body.contains("push_scroll_sync"));
    assert!(EDITOR.contains("follow_stacked_peer"));
    let cover = EDITOR
        .find("fn set_covering_split_view")
        .expect("covering view");
    let cover_body = &EDITOR[cover..EDITOR.find("fn restack_covering_split").expect("restack")];
    assert!(!cover_body.contains("restore_scroll_sync"));
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let progress_body =
        &EDITOR[progress..EDITOR.find("fn snap_index_tools_collapsed").expect("snap")];
    assert!(!progress_body.contains("restore_scroll_after_uncover"));
    assert!(!progress_body.contains("self.restore_scroll_sync()"));
}

#[test]
fn t31_editor_heading_points_use_iter_location() {
    const BODY: &str = include_str!("editor_scroll.rs");
    assert!(BODY.contains("iter_location"));
    assert!(BODY.contains("fn heading_points"));
    assert!(!BODY.contains("compute_bounds"));
}

#[test]
fn t32_viewer_heading_points_use_widget_bounds() {
    const BODY: &str = include_str!("preview_scroll.rs");
    assert!(BODY.contains("compute_bounds"));
    assert!(BODY.contains("md_box"));
    assert!(include_str!("../markdown/preview.rs").contains("heading_at"));
}

#[test]
fn t34_identical_anchor_is_not_applied_twice() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("last_anchor"));
    assert!(EDITOR.contains("if anchor == self.last_anchor.get()"));
}

#[test]
fn t35_viewer_y_cache_invalidates_on_rebuild_theme_resize() {
    const PREVIEW: &str = include_str!("../markdown/preview.rs");
    assert!(PREVIEW.contains("y_cache.replace(None)"));
    assert!(PREVIEW.contains("\"notify::dark\""));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("y_cache.replace(None)"));
    assert!(EDITOR.contains("connect_changed"));
    assert!(include_str!("preview_scroll.rs").contains("cached_heading_points"));
}

#[test]
fn t36_scroll_lock_blocks_echo() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("scroll_lock"));
    assert!(EDITOR.contains("if self.scroll_lock.get()"));
    assert!(EDITOR.contains("self.scroll_lock.set(true)"));
}

#[test]
fn t37_programmatic_viewer_scroll_ignores_next_two_events() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("viewer_ignore.set(2)"));
    assert!(EDITOR.contains("ignore.saturating_sub(1)"));
}

#[test]
fn t38_editor_wheel_uses_scroll_gate_16ms() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("SCROLL_FRAME"));
    assert!(EDITOR.contains("from_millis(16)"));
    assert!(EDITOR.contains("ScrollGate"));
    assert!(EDITOR.contains("on_pulse"));
}

#[test]
fn t39_prod_scroll_path_has_no_webview_scripts() {
    let engine = ["web", "kit"].concat();
    let fence = ["fence", ".js"].concat();
    let js_api = ["setHeading", "Scroll"].concat();
    for body in [
        include_str!("editor.rs"),
        include_str!("../markdown/preview.rs"),
        include_str!("editor_scroll.rs"),
        include_str!("preview_scroll.rs"),
        include_str!("../../../../worktree/scroll_sync.rs"),
        include_str!("../../../../markdown/scroll.rs"),
        include_str!("../../../../worktree/scroll_gate.rs"),
        include_str!("../../../../markdown/syntax.rs"),
    ] {
        let lower = body.to_ascii_lowercase();
        assert!(!lower.contains(&engine), "forbidden engine token");
        assert!(!body.contains(&fence), "forbidden fence script");
        assert!(!body.contains(&js_api), "forbidden heading JS");
    }
}

#[test]
fn open_file_scrolls_preview_to_the_top() {
    assert_eq!(preview_fill_held(PreviewFillScroll::Top, 840.0), Some(0.0));
    assert_eq!(
        preview_fill_held(PreviewFillScroll::Preserve, 840.0),
        Some(840.0)
    );
    assert_eq!(preview_fill_held(PreviewFillScroll::Leave, 840.0), None);
    assert!(!open_top_done(8, 8), "eight frames still loses to a fling");
    assert!(!open_top_done(OPEN_TOP_MIN_FRAMES, 3));
    assert!(open_top_done(OPEN_TOP_MIN_FRAMES, OPEN_TOP_STABLE_FRAMES));
    assert!(open_top_done(OPEN_TOP_MAX_FRAMES, 0));
    assert!(include_str!("editor.rs").contains("fn schedule_open_top"));
    assert!(include_str!("editor.rs").contains("fn cancel_scroll_coast"));
    assert!(include_str!("editor.rs").contains("fn force_editor_top"));
    const EDITOR: &str = include_str!("editor.rs");
    let show = EDITOR.find("pub(crate) fn show_file").expect("show_file");
    let body = &EDITOR[show..EDITOR
        .find("fn schedule_markdown_preview_rebuild")
        .expect("sched")];
    assert!(body.contains("PreviewFillScroll::Top"));
    assert!(body.contains("PreviewFillScroll::Leave"));
    assert!(body.contains("PreviewFillScroll::Preserve"));
    assert!(include_str!("../markdown/preview.rs").contains("preview_fill_held"));
}

#[test]
fn t40_fragment_jump_and_open_file_top_remain() {
    const EDITOR: &str = concat!(
        include_str!("editor.rs"),
        include_str!("../markdown/preview.rs"),
    );
    assert!(EDITOR.contains("fn md_jump_fragment"));
    assert!(EDITOR.contains("editor_scroll_to_top"));
    assert!(EDITOR.contains("editor_place_insert_start"));
    assert!(EDITOR.contains("pending_scroll"));
    assert!(EDITOR.contains("fn schedule_scrolled_place"));
    assert!(EDITOR.contains("fn queue_scroll_place"));
    let _ = SCROLL_ORACLE.len();
}

#[test]
fn t41_apply_scroll_magnet_on_destination() {
    const EDITOR: &str = include_str!("editor_scroll.rs");
    const PREVIEW: &str = include_str!("preview_scroll.rs");
    assert!(EDITOR.contains("fn dest_scroll_value"));
    assert!(EDITOR.contains("apply_scroll"));
    assert!(PREVIEW.contains("dest_scroll_value"));
    assert!(EDITOR.contains("adj.set_value(dest_scroll_value"));
}

#[test]
fn t45_after_caret_window_wheel_uses_align_cue() {
    const EDITOR: &str = include_str!("editor.rs");
    let flush = EDITOR.find("fn flush_editor_scroll").expect("flush");
    let body = &EDITOR[flush..EDITOR.find("fn prefer_caret").expect("caret")];
    assert!(body.contains("prefer_caret"));
    assert!(body.contains("editor_caret_anchor"));
    assert!(body.contains("editor_scroll_anchor"));
    assert!(EDITOR.contains("last_edit.set(Some(Instant::now()))"));
}

#[test]
fn t47_follow_uses_same_flush_sample() {
    const EDITOR: &str = include_str!("editor.rs");
    let flush = EDITOR.find("fn flush_editor_scroll").expect("flush");
    let body = &EDITOR[flush..EDITOR.find("fn prefer_caret").expect("caret")];
    assert!(body.contains("current_heading()"));
    assert!(body.contains("follow_heading"));
    assert!(body.contains("apply_anchor_to_viewer"));
}

#[test]
fn t49_index_list_scroll_does_not_move_document() {
    const INDEX: &str = include_str!("../markdown/index.rs");
    assert!(!INDEX.contains("apply_anchor_to_editor"));
    assert!(!INDEX.contains("apply_anchor_to_preview"));
    assert!(!INDEX.contains("push_scroll_sync"));
    assert!(INDEX.contains("connect_row_activated"));
}

fn pump_ms(ms: u64) {
    crate::test_support::pump_for(ms);
}

fn source_top_line(pane: &EditorPane) -> i32 {
    use gtk::prelude::TextViewExt;
    let rect = pane.view.visible_rect();
    let (iter, _) = pane.view.line_at_y(rect.y());
    iter.line()
}

/// README scrolled to the bottom, then meson_options.txt. A fling keeps writing
/// the old offset for longer than a few frames. The gutter must end on line 1.
/// Ignored in `cargo test`: GTK init is process-wide and the runner uses worker threads.
#[test]
#[ignore = "GTK window; run alone with a display"]
fn scrolled_markdown_then_short_source_opens_at_line_one() {
    use gtk::prelude::{AdjustmentExt, GtkWindowExt};

    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    let _windows = crate::test_support::window_permit();
    adw::init().expect("adw");
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(1100, 760);
    win.set_child(Some(&pane.stack));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    pump_ms(200);

    let long: String = (1..=180)
        .map(|i| format!("## Heading {i}\n\nParagraph {i} of the scrolled readme.\n\n"))
        .collect();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        &long,
        Path::new("README.md"),
        None,
    );
    pump_ms(500);
    let editor = pane.file_scroll.vadjustment();
    editor.set_value((editor.upper() - editor.page_size()).max(0.0));
    pump_ms(100);

    let short = "option(\n  'github-client-id',\n  type: 'string',\n  value: '',\n  description: 'Optional packager default.',\n)\n";
    pane.show_file(
        Path::new("meson_options.txt"),
        "meson_options.txt",
        None,
        short,
        Path::new("meson_options.txt"),
        None,
    );
    crate::test_support::pump_for_each(400, || {
        pane.file_scroll.vadjustment().set_value(5000.0);
    });
    pump_ms(600);
    let line = source_top_line(&pane);
    let value = pane.file_scroll.vadjustment().value();
    win.close();
    assert!(
        value <= 0.5,
        "coasting scroll left the short file at offset {value}"
    );
    assert_eq!(line, 0, "short file opened on line {}", line + 1);
}

#[test]
fn t50_click_lock_places_heading_at_align() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("fn reveal_heading"));
    assert!(EDITOR.contains("md_index::REVEAL_LOCK"));
    assert!(EDITOR.contains("ScrollAnchor::heading(line, line, 0.0)"));
    assert!(include_str!("../markdown/index.rs").contains("from_millis(280)"));
}

#[test]
fn t51_click_flash_is_one_second() {
    const INDEX: &str = include_str!("../markdown/index.rs");
    assert!(INDEX.contains("OUTLINE_FLASH"));
    assert!(INDEX.contains("from_millis(1000)"));
    assert!(INDEX.contains("flash_row"));
    assert!(INDEX.contains("OVERLAY_HIDE"));
    assert!(INDEX.contains("from_millis(200)"));
}

#[test]
fn t52_show_index_schema_and_ctrl_i() {
    const SCHEMA: &str =
        include_str!("../../../../../data/io.github.gitmanager.GitManager.gschema.xml");
    assert!(SCHEMA.contains("<key name=\"show-index\" type=\"b\">"));
    let key = SCHEMA
        .split("<key name=\"show-index\"")
        .nth(1)
        .expect("key");
    assert!(key.contains("<default>false</default>"));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("fn toggle_index"));
    assert!(EDITOR.contains("index_header_shown"));
    assert!(EDITOR.contains("if !self.index_chrome_allowed()"));
    assert!(EDITOR.contains("fn play_index_slide"));
    assert!(EDITOR.contains("overlay_spring"));
    assert!(EDITOR.contains("index_hide_progress"));
    assert!(EDITOR.contains("KEY_SHOW_INDEX"));
    assert!(EDITOR.contains("MdViewMode::Editor"));
    assert!(EDITOR.contains("md-index-toggle"));
    assert!(EDITOR.contains("header_bar.prepend(&file_actions_sizer)"));
    assert!(EDITOR.contains("header_bar.prepend(&index_sizer)"));
    assert!(EDITOR.contains("header_bar.prepend(&nav_back_sizer)"));
    assert!(EDITOR.contains("fn header_index_toggle"));
    assert!(include_str!("../../../../app/window/session_bind.rs").contains("toggle-index"));
    assert!(include_str!("../../../../main.rs").contains("win.toggle-index"));
    assert!(include_str!("../../../../app/settings.rs")
        .contains("read_bool(settings, KEY_SHOW_INDEX, false)"));
}

#[test]
fn t54_index_hides_completely_when_tools_overlay_open() {
    const EDITOR: &str = include_str!("editor.rs");
    let progress = EDITOR
        .find("pub(crate) fn set_tools_progress")
        .expect("progress");
    let body = &EDITOR[progress..EDITOR.find("fn find_bar_revealed").expect("find")];
    assert!(body.contains("index_tools_progress.set(progress)"));
    assert!(body.contains("sync_index_visible()"));
    assert!(body.contains("fn snap_index_tools_collapsed"));
    assert!(body.contains("recompute_index_kind"));
    assert!(EDITOR.contains("fn dismiss_index_overlay"));
    assert!(EDITOR.contains("fn schedule_index_overlay_hide"));
    assert!(EDITOR.contains("OVERLAY_HIDE"));
    assert!(EDITOR.contains("EventControllerMotion"));
    assert!(EDITOR.contains("index_gutter_progress"));
    assert!(EDITOR.contains("index_widget_progress"));
    assert!(EDITOR.contains("index_preview_width"));
    assert!(EDITOR.contains("start_index_width_watch"));
    assert!(EDITOR.contains("add_tick_callback"));
    assert!(!EDITOR.contains("md-index-float"));
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    assert!(CSS.contains(".md-index {"));
    assert!(CSS.contains("background-color: @theme_bg_color"));
    assert!(!CSS.contains("md-index-float"));
    const INDEX: &str = include_str!("../markdown/index.rs");
    assert!(INDEX.contains("index_slide_x"));
    assert!(!INDEX.contains("wrap_preview_idle"));
    let apply = INDEX
        .find("fn apply_tools_progress")
        .expect("apply_tools_progress");
    let apply_body = &INDEX[apply..INDEX.find("fn connect_jump").expect("connect_jump")];
    assert!(apply_body.contains("set_visible(allowed)"));
    assert!(apply_body.contains("self.progress.set"));
    assert!(EDITOR.contains("gtk::Overlay::new()"));
    assert!(EDITOR.contains("add_overlay(md_index.widget())"));
    assert!(EDITOR.contains("PreviewSlideLayout::fill_span"));
    assert!(EDITOR.contains("span_slide_x(md_index.slide_progress()"));
    assert!(!EDITOR.contains("PreviewSlideLayout::row"));
    const SLIDE: &str = include_str!("../tools/slide.rs");
    assert!(SLIDE.contains("fn overlay_spring"));
    assert!(SLIDE.contains("fn fill_span"));
    assert!(SLIDE.contains("span_row_fill_width(width, span, progress)"));
    assert!(!SLIDE.contains("span_row_fill_width(width, span, in_flow)"));
    const HOST: &str = include_str!("../../../../app/window/tools_host.rs");
    assert!(HOST.contains("snap_index_tools_collapsed(want_show)"));
    assert!(HOST.contains("tools_preview_slide_animates"));
}

#[test]
fn t53_index_is_on_markdown_work_page() {
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("work_page.add_overlay(md_index.widget())"));
    assert!(EDITOR.contains("pages.add_named(&work_page, Some(\"work\"))"));
    const TREE: &str = include_str!("../ui/files_tree.rs");
    assert!(!TREE.contains("md_index"));
    assert!(!TREE.contains("MdIndex"));
}

/// Store on disk, new editor, open the file, Ctrl+Z walks the saved steps.
/// Ignored in the suite: GTK init is process-wide.
#[test]
#[ignore = "GTK window; run alone with a display"]
fn restore_undo_history_when_the_file_is_opened_again() {
    use std::collections::BTreeMap;

    if std::env::var_os("DISPLAY").is_none() && std::env::var_os("WAYLAND_DISPLAY").is_none() {
        return;
    }
    adw::init().expect("adw");
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    let rel = Path::new("note.txt");
    std::fs::write(root.join(rel), "hello world").expect("file");
    let mut typed = Vec::new();
    let mut text = String::new();
    for ch in "hello world".chars() {
        typed.push(text.clone());
        text.push(ch);
    }
    let mut files = BTreeMap::new();
    files.insert(
        "note.txt".to_string(),
        crate::worktree::undo::FileUndoRecord {
            floor: String::new(),
            original: "hello world".to_string(),
            undo: typed,
            redo: Vec::new(),
        },
    );
    crate::worktree::undo::store_undo(root, &files).expect("store");
    let pane = EditorPane::new(None);
    pane.show_file(rel, "note.txt", None, "hello world", rel, Some(root));
    assert!(pane.can_undo(), "restored undo depth");
    pane.edit_undo();
    assert_eq!(pane.buffer_text(), "hello");
    assert!(pane.can_undo(), "the first word is still one step");
    pane.edit_undo();
    assert_eq!(pane.buffer_text(), "");
    assert!(!pane.can_undo());
    assert!(pane.can_redo());
    pane.edit_redo();
    assert_eq!(pane.buffer_text(), "hello");
    let outside = crate::worktree::undo::FileUndoRecord {
        floor: String::new(),
        original: "hello world".to_string(),
        undo: vec![String::new()],
        redo: Vec::new(),
    };
    files.insert("note.txt".to_string(), outside);
    files.insert(
        "other.txt".to_string(),
        crate::worktree::undo::FileUndoRecord {
            floor: "keep".to_string(),
            original: "keep".to_string(),
            undo: vec!["keep".to_string()],
            redo: Vec::new(),
        },
    );
    // other.txt has undo == original so plan refuses empty-looking... undo is ["keep"] and original is "keep".
    // disk for other is not opened. note.txt disk will be "zzz" != original.
    crate::worktree::undo::store_undo(root, &files).expect("restamp");
    let pane = EditorPane::new(None);
    pane.show_file(rel, "note.txt", None, "zzz", rel, Some(root));
    assert!(!pane.can_undo());
    assert_eq!(pane.buffer_text(), "zzz");
    let left = crate::worktree::undo::load_undo(root);
    assert!(!left.contains_key("note.txt"));
    assert!(left.contains_key("other.txt"));
}

fn git_cli(dir: &std::path::Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .expect("spawn git");
    assert!(
        output.status.success(),
        "git {args:?} failed\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn gitignore_repo() -> Option<tempfile::TempDir> {
    let probe = std::process::Command::new("git").arg("--version").output();
    if !probe.is_ok_and(|out| out.status.success()) {
        eprintln!("gitignore sync button: git is not on PATH; skipping");
        return None;
    }
    let dir = tempfile::tempdir().expect("repo");
    git_cli(dir.path(), &["init", "-q", "-b", "main"]);
    git_cli(dir.path(), &["config", "user.email", "t@t.local"]);
    git_cli(dir.path(), &["config", "user.name", "t"]);
    let hooks = dir.path().join("no-hooks");
    std::fs::create_dir_all(&hooks).expect("hooks");
    git_cli(
        dir.path(),
        &[
            "config",
            "core.hooksPath",
            hooks.to_str().expect("hooks path"),
        ],
    );
    std::fs::write(dir.path().join("keep.txt"), b"one\n").expect("keep");
    git_cli(dir.path(), &["add", "keep.txt"]);
    git_cli(dir.path(), &["commit", "-q", "-m", "init"]);
    std::fs::write(dir.path().join("keep.txt"), b"changed\n").expect("edit");
    git_cli(dir.path(), &["add", "keep.txt"]);
    std::fs::write(dir.path().join(".gitignore"), b"keep.txt\n").expect("ignore");
    std::fs::write(dir.path().join("new.txt"), b"new\n").expect("new");
    Some(dir)
}

#[gtk::test]
fn gitignore_sync_button_only_for_gitignore_files() {
    use gtk::prelude::WidgetExt;

    let _ = adw::init();
    let pane = EditorPane::new(None);
    let button = || pane.gitignore_sync_button();
    assert!(!button().is_visible());
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# hi\n",
        Path::new("README.md"),
        None,
    );
    assert!(!button().is_visible());
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        None,
    );
    assert!(button().is_visible());
    assert!(button().is_sensitive());
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    assert_eq!(
        button().tooltip_text().as_deref(),
        Some("Compare tracked files with these ignore rules")
    );
    pane.show_file(
        Path::new("nested/.gitignore"),
        "nested/.gitignore",
        None,
        "x\n",
        Path::new("nested/.gitignore"),
        None,
    );
    assert!(button().is_visible());
    pane.show_file(
        Path::new("nested/keep.toml"),
        "nested/keep.toml",
        None,
        "a = 1\n",
        Path::new("nested/keep.toml"),
        None,
    );
    assert!(!button().is_visible());
    pane.show_none("Empty", "none");
    assert!(!button().is_visible());
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        None,
    );
    pane.set_git_job_running(true);
    assert!(button().is_visible());
    assert!(!button().is_sensitive());
    pane.set_git_job_running(false);
    assert!(button().is_sensitive());
}

#[gtk::test]
fn gitignore_sync_cancel_apply_and_undo() {
    use gtk::prelude::{ButtonExt, WidgetExt};
    use std::cell::RefCell;
    use std::path::PathBuf;
    use std::rc::Rc;

    let Some(dir) = gitignore_repo() else {
        return;
    };
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let events = Rc::new(RefCell::new(Vec::new()));
    let record = events.clone();
    pane.connect_tracking_sync(Rc::new(move |event| {
        let name = match event {
            TrackingSyncEvent::Compared => "compared",
            TrackingSyncEvent::Applied(_) => "applied",
            TrackingSyncEvent::Undone => "undone",
            TrackingSyncEvent::Locked => "locked",
            TrackingSyncEvent::Failed(message) => {
                record.borrow_mut().push(format!("failed {message}"));
                return;
            }
        };
        record.borrow_mut().push(name.to_string());
    }));
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    let listed = git_cli(dir.path(), &["ls-files", "-s", "keep.txt"]);
    pane.gitignore_sync_button().emit_clicked();
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    assert!(pane.gitignore_sync_button().is_sensitive());
    pane.gitignore_sync_button().emit_clicked();
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    crate::test_support::pump_for(400);
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    assert!(pane.tracking_sync_counts().is_none());
    pane.gitignore_sync_button().emit_clicked();
    crate::test_support::pump_until_for(
        || format!("compare {:?}", pane.tracking_sync_counts()),
        10_000,
        || pane.tracking_sync_counts().is_some(),
    );
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    let plan = pane.tracking_sync_plan().expect("plan");
    assert!(plan.untrack.iter().any(|row| row.rel == "keep.txt"));
    assert!(plan.add.iter().any(|row| row.rel == "new.txt"));
    pane.apply_tracking_selection(
        vec![PathBuf::from("keep.txt")],
        vec![PathBuf::from("new.txt")],
    );
    crate::test_support::pump_until_for(
        || format!("apply {events:?}"),
        10_000,
        || events.borrow().iter().any(|event| event == "applied"),
    );
    assert_eq!(
        std::fs::read(dir.path().join("keep.txt")).expect("disk"),
        b"changed\n"
    );
    let cached = git_cli(dir.path(), &["diff", "--cached", "--name-status"]);
    assert!(cached.contains("D\tkeep.txt"), "{cached}");
    assert!(cached.contains("A\tnew.txt"), "{cached}");
    pane.undo_tracking_selection();
    crate::test_support::pump_until_for(
        || format!("undo {events:?}"),
        10_000,
        || events.borrow().iter().any(|event| event == "undone"),
    );
    assert_eq!(git_cli(dir.path(), &["ls-files", "-s", "keep.txt"]), listed);
    assert!(git_cli(dir.path(), &["ls-files", "--", "new.txt"]).is_empty());
    assert_eq!(
        std::fs::read(dir.path().join("new.txt")).expect("new"),
        b"new\n"
    );
}

#[gtk::test]
fn corrupt_pdf_shows_the_binary_message() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let rel = Path::new("notes/broken.pdf");
    assert!(pane.show_media(
        rel,
        "notes/broken.pdf",
        None,
        crate::preview::media::PreviewKind::Pdf,
        b"%PDF-1.4\ncorrupt",
    ));
    crate::test_support::pump_until_for(
        || "the corrupt PDF shows the binary message".to_string(),
        10_000,
        || {
            pane.pages.visible_child_name().as_deref() == Some("binary")
                && pane.binary.description().as_deref()
                    == Some("notes/broken.pdf is binary and is not shown as text.")
        },
    );
    assert_eq!(
        pane.binary.description().as_deref(),
        Some("notes/broken.pdf is binary and is not shown as text.")
    );
    assert_eq!(pane.pages.visible_child_name().as_deref(), Some("binary"));
    drop(win);
}

fn present_editor(pane: &EditorPane) -> crate::test_support::TestWindow {
    use gtk::prelude::GtkWindowExt;

    let overlay = adw::ToastOverlay::new();
    overlay.set_child(Some(&pane.stack));
    let win = gtk::Window::new();
    win.set_default_size(900, 700);
    win.set_child(Some(&overlay));
    win.present();
    crate::test_support::TestWindow::adopt(win)
}

#[gtk::test]
fn gitignore_sync_review_cancel_apply_and_toast_undo() {
    use crate::worktree::review_model::{PUSH_BODY, WHOLE_REPO};

    let Some(dir) = gitignore_repo() else {
        return;
    };
    std::fs::write(dir.path().join(".env"), b"SECRET=1\n").expect("env");
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    let listed = git_cli(dir.path(), &["ls-files", "-s", "keep.txt"]);
    let before = git_cli(dir.path(), &["status", "--short"]);
    pane.gitignore_sync_button().emit_clicked();
    crate::test_support::pump_until_for(
        || "review dialog".to_string(),
        10_000,
        || pane.tracking_review_open(),
    );
    assert_eq!(pane.tracking_review_subtitle().as_deref(), Some(WHOLE_REPO));
    assert_eq!(pane.tracking_review_body().as_deref(), Some(PUSH_BODY));
    assert_eq!(pane.tracking_review_checked("keep.txt"), Some(true));
    assert_eq!(pane.tracking_review_checked("new.txt"), Some(false));
    assert_eq!(pane.tracking_review_checked(".env"), Some(false));
    pane.tracking_review_select_all_adds();
    assert_eq!(pane.tracking_review_checked("new.txt"), Some(true));
    assert_eq!(pane.tracking_review_checked(".env"), Some(false));
    assert_eq!(pane.tracking_review_checked("keep.txt"), Some(true));
    pane.tracking_review_cancel();
    assert!(!pane.tracking_review_open());
    assert_eq!(git_cli(dir.path(), &["status", "--short"]), before);
    assert_eq!(git_cli(dir.path(), &["ls-files", "-s", "keep.txt"]), listed);
    pane.gitignore_sync_button().emit_clicked();
    crate::test_support::pump_until_for(
        || "review again".to_string(),
        10_000,
        || pane.tracking_review_open(),
    );
    pane.tracking_review_apply();
    crate::test_support::pump_until_for(
        || format!("toast {:?}", pane.tracking_undo_toast()),
        10_000,
        || pane.tracking_undo_toast().is_some(),
    );
    assert_eq!(
        pane.tracking_undo_toast().as_deref(),
        Some("Stopped tracking 1, started tracking 0")
    );
    assert_eq!(pane.tracking_undo_button().as_deref(), Some("Undo"));
    assert_eq!(
        std::fs::read(dir.path().join("keep.txt")).expect("disk"),
        b"changed\n"
    );
    let cached = git_cli(dir.path(), &["diff", "--cached", "--name-status"]);
    assert!(cached.contains("D\tkeep.txt"), "{cached}");
    assert!(!cached.contains("new.txt"), "{cached}");
    assert!(!cached.contains(".env"), "{cached}");
    pane.tracking_undo_click();
    crate::test_support::pump_until_for(
        || "undo toast".to_string(),
        10_000,
        || git_cli(dir.path(), &["ls-files", "-s", "keep.txt"]) == listed,
    );
    assert!(git_cli(dir.path(), &["ls-files", "--", "new.txt"]).is_empty());
    assert_eq!(
        std::fs::read(dir.path().join(".env")).expect("env"),
        b"SECRET=1\n"
    );
    drop(win);
}

#[gtk::test]
fn gitignore_sync_review_empty_says_already_matches() {
    use crate::worktree::review_model::{EMPTY_BODY, WHOLE_REPO};

    let Some(dir) = gitignore_repo() else {
        return;
    };
    std::fs::write(dir.path().join(".gitignore"), b"# nothing\n").expect("ignore");
    git_cli(dir.path(), &["add", ".gitignore"]);
    git_cli(dir.path(), &["commit", "-q", "-m", "ignore"]);
    std::fs::remove_file(dir.path().join("new.txt")).expect("new");
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(
        Path::new("nested/.gitignore"),
        "nested/.gitignore",
        None,
        "# nothing\n",
        Path::new("nested/.gitignore"),
        Some(dir.path()),
    );
    assert!(pane.gitignore_sync_button().is_visible());
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "# nothing\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    pane.gitignore_sync_button().emit_clicked();
    crate::test_support::pump_until_for(
        || "empty review".to_string(),
        10_000,
        || pane.tracking_review_open(),
    );
    assert_eq!(pane.tracking_review_subtitle().as_deref(), Some(WHOLE_REPO));
    assert_eq!(pane.tracking_review_body().as_deref(), Some(EMPTY_BODY));
    pane.tracking_review_cancel();
    assert!(!pane.tracking_review_open());
    assert!(
        !git_cli(dir.path(), &["diff", "--cached", "--name-status"]).contains('D'),
        "cancel wrote the index"
    );
    drop(win);
}

/// Most common opaque pixel, and whether the drawing is mostly clear.
fn drawn_button(button: &gtk::Button) -> ([u8; 3], bool) {
    use gtk::gdk::prelude::{PaintableExt, TextureExt};

    let widget = button.upcast_ref::<gtk::Widget>();
    let width = widget.width();
    let height = widget.height();
    assert!(width > 8 && height > 8, "button is {width}x{height}");
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node().expect("drawn button");
    let renderer = widget
        .native()
        .and_then(|native| native.renderer())
        .expect("renderer");
    let viewport = gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let texture = renderer.render_texture(&node, Some(&viewport));
    let mut downloader = gtk::gdk::TextureDownloader::new(&texture);
    downloader.set_format(gtk::gdk::MemoryFormat::R8g8b8a8);
    let (bytes, stride) = downloader.download_bytes();
    let data = bytes.as_ref();
    let stride = stride as usize;
    let tex_w = usize::try_from(texture.width()).unwrap_or(0);
    let tex_h = usize::try_from(texture.height()).unwrap_or(0);
    let mut counts = std::collections::BTreeMap::<[u8; 3], u32>::new();
    let mut clear = 0u32;
    let mut total = 0u32;
    for y in 0..tex_h {
        for x in 0..tex_w {
            let i = y * stride + x * 4;
            let Some(alpha) = data.get(i + 3).copied() else {
                continue;
            };
            total = total.saturating_add(1);
            if alpha == 0 {
                clear = clear.saturating_add(1);
                continue;
            }
            if alpha < 250 {
                continue;
            }
            let Some(red) = data.get(i).copied() else {
                continue;
            };
            let Some(green) = data.get(i + 1).copied() else {
                continue;
            };
            let Some(blue) = data.get(i + 2).copied() else {
                continue;
            };
            *counts.entry([red, green, blue]).or_insert(0) += 1;
        }
    }
    let fill = counts
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(color, _)| color)
        .unwrap_or([0, 0, 0]);
    (fill, total > 0 && clear.saturating_mul(2) > total)
}

#[gtk::test]
fn tracking_stale_highlight_is_wired_to_save_and_the_status_tick() {
    use gtk::prelude::{GtkWindowExt, WidgetExt};

    const SYNC: &str = include_str!("gitignore_sync.rs");
    assert!(SYNC.contains("add_css_class(\"suggested-action\")"));
    assert!(SYNC.contains("Sync tracking, changes pending"));
    assert!(SYNC.contains("to stop, "));
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let _css = crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS);
    let stale = gtk::Button::with_label("Sync tracking");
    stale.set_has_frame(false);
    stale.add_css_class("gitignore-sync");
    stale.add_css_class("suggested-action");
    stale.set_focusable(false);
    stale.set_valign(gtk::Align::Center);
    stale.set_halign(gtk::Align::Center);
    let clean = gtk::Button::with_label("Sync tracking");
    clean.set_has_frame(false);
    clean.add_css_class("gitignore-sync");
    clean.set_focusable(false);
    clean.set_valign(gtk::Align::Center);
    clean.set_halign(gtk::Align::Center);
    let reference = gtk::Button::with_label("Apply");
    reference.add_css_class("suggested-action");
    reference.set_focusable(false);
    reference.set_valign(gtk::Align::Center);
    reference.set_halign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 12);
    row.set_margin_top(12);
    row.set_margin_bottom(12);
    row.set_margin_start(12);
    row.set_margin_end(12);
    row.append(&stale);
    row.append(&clean);
    row.append(&reference);
    let win = gtk::Window::new();
    win.set_default_size(640, 160);
    win.set_child(Some(&row));
    win.present();
    let _guard = crate::test_support::TestWindow::adopt(win);
    crate::test_support::pump_until_for(
        || {
            format!(
                "buttons {}x{} {}x{} {}x{}",
                stale.width(),
                stale.height(),
                clean.width(),
                clean.height(),
                reference.width(),
                reference.height()
            )
        },
        10_000,
        || {
            stale.is_mapped()
                && clean.is_mapped()
                && reference.is_mapped()
                && stale.width() > 24
                && clean.width() > 24
                && reference.width() > 24
                && stale.height() > 16
                && reference.height() > 16
        },
    );
    let stale_root = stale.root().expect("stale window");
    let reference_root = reference.root().expect("reference window");
    assert_eq!(
        stale_root.upcast::<gtk::Widget>(),
        reference_root.upcast::<gtk::Widget>()
    );
    let (stale_fill, stale_clear) = drawn_button(&stale);
    let (reference_fill, reference_clear) = drawn_button(&reference);
    let (_, clean_clear) = drawn_button(&clean);
    assert!(!stale_clear, "stale button has no fill {stale_fill:?}");
    assert!(
        !reference_clear,
        "reference button has no fill {reference_fill:?}"
    );
    assert!(clean_clear, "clean Sync tracking button is not transparent");
    assert!(
        stale_fill
            .iter()
            .zip(reference_fill)
            .all(|(left, right)| left.abs_diff(right) <= 2),
        "stale fill {stale_fill:?} suggested fill {reference_fill:?}"
    );
    const EDITOR: &str = include_str!("editor.rs");
    let saved = EDITOR.find("fn mark_saved").expect("mark_saved");
    let saved_body = &EDITOR[saved..EDITOR[saved..].find("fn saved_text").expect("saved") + saved];
    assert!(saved_body.contains("note_tracking_saved"));
    const WATCH: &str = include_str!("../../../../app/window/repo_watch.rs");
    assert!(WATCH.contains("note_tracking_index_changed"));
}

#[gtk::test]
fn gitignore_sync_stale_highlight_clears_on_apply_and_when_empty() {
    use gtk::prelude::WidgetExt;

    let Some(dir) = gitignore_repo() else {
        return;
    };
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    crate::test_support::pump_until_for(
        || format!("stale {:?}", pane.tracking_sync_counts()),
        10_000,
        || pane.tracking_suggested() && pane.tracking_sync_counts().is_some(),
    );
    let plan = pane.tracking_sync_plan().expect("plan");
    assert!(plan.untrack.iter().any(|row| row.rel == "keep.txt"));
    assert!(plan.add.iter().any(|row| row.rel == "new.txt"));
    assert!(!pane.tracking_review_open());
    assert_eq!(pane.gitignore_sync_label(), "Sync tracking");
    assert_eq!(
        pane.tracking_access_label(),
        "Sync tracking, changes pending"
    );
    let tip = format!(
        "{} to stop, {} to start",
        plan.untrack.len(),
        plan.add.len()
    );
    assert_eq!(
        pane.gitignore_sync_button().tooltip_text().as_deref(),
        Some(tip.as_str())
    );
    pane.apply_tracking_selection(vec![std::path::PathBuf::from("keep.txt")], vec![]);
    crate::test_support::pump_until_for(
        || format!("cleared {}", pane.tracking_suggested()),
        10_000,
        || !pane.tracking_suggested(),
    );
    assert!(!pane.tracking_suggested());
    assert_eq!(pane.tracking_access_label(), "Sync tracking");
    assert_eq!(
        pane.gitignore_sync_button().tooltip_text().as_deref(),
        Some("Compare tracked files with these ignore rules")
    );
    let cached = git_cli(dir.path(), &["diff", "--cached", "--name-status"]);
    assert!(cached.contains("D\tkeep.txt"), "{cached}");
    assert!(
        git_cli(dir.path(), &["ls-files", "--", "new.txt"]).is_empty(),
        "apply staged the file that was left unchecked"
    );
    crate::test_support::pump_for(500);
    assert!(!pane.tracking_suggested(), "apply started another compare");

    git_cli(dir.path(), &["reset", "-q", "HEAD"]);
    std::fs::write(dir.path().join(".gitignore"), b"# nothing\n").expect("ignore");
    git_cli(dir.path(), &["add", ".gitignore"]);
    git_cli(dir.path(), &["commit", "-q", "-m", "ignore"]);
    std::fs::remove_file(dir.path().join("new.txt")).expect("new");
    let runs = pane.tracking_probe_runs();
    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        Some(dir.path()),
    );
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "# nothing\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    crate::test_support::pump_until_for(
        || format!("empty runs {}", pane.tracking_probe_runs()),
        10_000,
        || pane.tracking_probe_runs() > runs && !pane.tracking_probe_busy(),
    );
    assert_eq!(pane.tracking_sync_counts(), Some((0, 0)));
    assert!(!pane.tracking_suggested());
    assert!(!pane.tracking_review_open());
    assert_eq!(pane.tracking_access_label(), "Sync tracking");
    assert_eq!(
        pane.gitignore_sync_button().tooltip_text().as_deref(),
        Some("Compare tracked files with these ignore rules")
    );
    assert!(pane.gitignore_sync_button().is_visible());
}

#[gtk::test]
fn gitignore_sync_probe_does_not_storm_and_stops_when_closed() {
    use gtk::prelude::WidgetExt;

    let Some(dir) = gitignore_repo() else {
        return;
    };
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    for _ in 0..40 {
        pane.note_tracking_index_changed();
    }
    crate::test_support::pump_until_for(
        || format!("first {}", pane.tracking_probe_runs()),
        10_000,
        || pane.tracking_probe_runs() == 1 && !pane.tracking_probe_busy(),
    );
    assert_eq!(pane.tracking_probe_runs(), 1);
    for _ in 0..40 {
        pane.note_tracking_index_changed();
    }
    crate::test_support::pump_until_for(
        || format!("second {}", pane.tracking_probe_runs()),
        10_000,
        || pane.tracking_probe_runs() == 2 && !pane.tracking_probe_busy(),
    );
    crate::test_support::pump_for(400);
    assert_eq!(pane.tracking_probe_runs(), 2);
    pane.note_tracking_saved();
    crate::test_support::pump_until_for(
        || format!("save {}", pane.tracking_probe_runs()),
        10_000,
        || pane.tracking_probe_runs() == 3 && !pane.tracking_probe_busy(),
    );
    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        Some(dir.path()),
    );
    assert!(!pane.gitignore_sync_button().is_visible());
    assert!(!pane.tracking_suggested());
    let closed = pane.tracking_probe_runs();
    crate::test_support::pump_for(500);
    for _ in 0..10 {
        pane.note_tracking_index_changed();
        pane.note_tracking_saved();
    }
    crate::test_support::pump_for(500);
    assert_eq!(pane.tracking_probe_runs(), closed);
    assert!(!pane.tracking_suggested());
    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        Some(dir.path()),
    );
    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        Some(dir.path()),
    );
    crate::test_support::pump_for(500);
    assert_eq!(pane.tracking_probe_runs(), closed);
    assert!(!pane.gitignore_sync_button().is_visible());
    assert!(!pane.tracking_suggested());
}

struct ReleaseTrackingWalk<'a>(&'a EditorPane);

impl Drop for ReleaseTrackingWalk<'_> {
    fn drop(&mut self) {
        self.0.hold_tracking_walk_for_test(false);
    }
}

#[gtk::test]
fn gitignore_sync_button_sits_beside_versions() {
    use gtk::prelude::{ButtonExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let _css = crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS);
    let repo = gitignore_repo();
    if let Some(dir) = repo.as_ref() {
        let bulk = dir.path().join("bulk");
        std::fs::create_dir_all(&bulk).expect("bulk");
        for index in 0..2500 {
            std::fs::write(bulk.join(format!("f{index}.txt")), b"x").expect("file");
        }
    }
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        None,
    );
    pump_header(&pane);
    assert!(!pane.gitignore_sync_button().is_visible());
    assert!(!pane.pdf_settings.is_visible());
    let text_x = versions_x(&pane);
    let text_limit = pane.path_limit_px();

    pane.show_file(
        Path::new(".gitignore"),
        ".gitignore",
        None,
        "keep.txt\n",
        Path::new(".gitignore"),
        repo.as_ref().map(|dir| dir.path()),
    );
    crate::test_support::pump_until_for(
        || {
            format!(
                "sync slot {} button {}",
                pane.gitignore.sizer.width(),
                pane.gitignore_sync_button().width()
            )
        },
        10_000,
        || {
            pane.header_row.width() > 200
                && pane.versions.is_visible()
                && pane.gitignore.sizer.is_visible()
                && pane.gitignore.sizer.width() >= 168
                && pane.gitignore_sync_button().is_visible()
                && pane.gitignore_sync_button().width() > 20
        },
    );
    assert!(!pane.pdf_settings.is_visible());
    assert!(!pane.pdf_settings_sizer.is_visible());
    let ignore_x = versions_x(&pane);
    assert!(
        (ignore_x - text_x).abs() <= 1,
        "Versions moved from {text_x} to {ignore_x}"
    );
    let (button_right, slot_right) = sync_edges(&pane);
    assert!(
        (button_right - slot_right).abs() <= 1,
        "button right {button_right} slot right {slot_right}"
    );
    let slot_margin = css_margin_across(&pane.versions_sizer);
    assert!(slot_margin > 0, "Versions slot margin was {slot_margin}");
    assert_eq!(
        ignore_x - button_right,
        slot_margin,
        "gap {} margin {slot_margin}",
        ignore_x - button_right
    );
    let (min_w, nat_w, _, _) = pane
        .gitignore
        .sizer
        .measure(gtk::Orientation::Horizontal, -1);
    let reserve = nat_w.max(min_w).max(pane.gitignore.sizer.width()).max(168);
    assert!(
        reserve > 168,
        "slot reserve {reserve} missed the theme margin (min {min_w} nat {nat_w})"
    );
    let ignore_limit = pane.path_limit_px();
    assert_eq!(
        text_limit - ignore_limit,
        reserve,
        "path budget text {text_limit} gitignore {ignore_limit} reserve {reserve}"
    );

    let slot_width = pane.gitignore.sizer.width();
    if repo.is_none() {
        eprintln!("skipping Comparing… placement: git is not on PATH");
    } else {
        crate::test_support::pump_until_for(
            || format!("probe {}", pane.tracking_probe_runs()),
            20_000,
            || pane.tracking_probe_runs() >= 1 && !pane.tracking_probe_busy(),
        );
        let (button_right, _) = sync_edges(&pane);
        pane.hold_tracking_walk_for_test(true);
        let _release_walk = ReleaseTrackingWalk(&pane);
        pane.gitignore_sync_button().emit_clicked();
        crate::test_support::pump_until_for(
            || format!("busy face {}", pane.gitignore_sync_label()),
            2_000,
            || pane.gitignore_sync_label() == "Comparing…" && sync_spinner_on(&pane),
        );
        let settled = crate::test_support::try_pump_until_for(8_000, || {
            if pane.gitignore_sync_label() != "Comparing…" || !sync_spinner_on(&pane) {
                return false;
            }
            let (right, slot) = sync_edges(&pane);
            sync_spinner_width(&pane) > 0
                && (right - slot).abs() <= 1
                && (right - button_right).abs() <= 1
                && versions_x(&pane) - right == slot_margin
                && pane.gitignore.sizer.width() == slot_width
        });
        assert!(
            settled,
            "Comparing… did not keep the theme gap before the compare finished"
        );
        let (comparing_right, comparing_slot) = sync_edges(&pane);
        assert!(
            (comparing_right - comparing_slot).abs() <= 1,
            "Comparing right {comparing_right} slot {comparing_slot}"
        );
        assert_eq!(
            versions_x(&pane) - comparing_right,
            slot_margin,
            "Comparing gap {} margin {slot_margin}",
            versions_x(&pane) - comparing_right
        );
        assert!(
            (comparing_right - button_right).abs() <= 1,
            "Comparing moved the button from {button_right} to {comparing_right}"
        );
        if pane.gitignore_sync_label() == "Comparing…" {
            pane.gitignore_sync_button().emit_clicked();
        }
    }
    assert!((versions_x(&pane) - text_x).abs() <= 1);
    assert_eq!(pane.gitignore.sizer.width(), slot_width);
    assert!(pane.gitignore_sync_button().width() <= slot_width);
    assert_eq!(pane.path_limit_px(), ignore_limit);
    if pane.tracking_review_open() {
        pane.tracking_review_cancel();
    }
    drop(win);
}

#[gtk::test]
fn pdf_settings_gear_sets_zoom_and_leaves_versions_put() {
    use gtk::prelude::{ButtonExt, CheckButtonExt, PopoverExt, WidgetExt};

    let Some(settings) = crate::settings::load() else {
        eprintln!("skipping pdf settings gear: schema dir unset");
        return;
    };
    let _keep_default = ResetPdfZoom(settings.clone());
    let _ = crate::settings::set_pdf_default_zoom(&settings, "100");
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let _css = crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS);
    let pane = EditorPane::new(Some(&settings));
    let win = present_editor(&pane);
    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        None,
    );
    pump_header(&pane);
    assert!(!pane.pdf_settings.is_visible());
    assert!(!pane.pdf_settings_sizer.is_visible());
    assert!(pane.versions.is_visible());
    assert!(pane.versions.is_sensitive());
    let text_tip = pane.versions.tooltip_text().map(|text| text.to_string());
    assert_ne!(text_tip.as_deref(), Some(versions_pdf_tooltip()));
    let text_x = versions_x(&pane);
    let text_limit = pane.path_limit_px();
    assert!(text_limit > 0, "path budget {text_limit}");

    let pdf_bytes = one_page_pdf(72, 144);
    assert!(pane.show_media(
        Path::new("notes/page.pdf"),
        "notes/page.pdf",
        None,
        crate::preview::media::PreviewKind::Pdf,
        &pdf_bytes,
    ));
    pump_header(&pane);
    crate::test_support::pump_until_for(
        || {
            format!(
                "pdf layout width {} scale {}",
                pane.media.viewport_width_for_test(),
                pane.media.displayed_scale_for_test()
            )
        },
        10_000,
        || {
            pane.media.viewport_width_for_test() > 400
                && (pane.media.displayed_scale_for_test() - 1.0).abs() < 0.08
        },
    );
    assert!(pane.pdf_settings.is_visible());
    assert!(pane.pdf_settings_sizer.is_visible());
    assert!(pane.versions.is_visible());
    assert!(!pane.versions.is_sensitive());
    assert_eq!(
        pane.versions.tooltip_text().as_deref(),
        Some(versions_pdf_tooltip())
    );
    let pdf_x = versions_x(&pane);
    assert!(
        (pdf_x - text_x).abs() <= 1,
        "Versions moved from {text_x} to {pdf_x}"
    );
    let pdf_limit = pane.path_limit_px();
    let (min_w, nat_w, _, _) = pane
        .pdf_settings_sizer
        .measure(gtk::Orientation::Horizontal, -1);
    let reserve = nat_w
        .max(min_w)
        .max(pane.pdf_settings_sizer.width())
        .max(38);
    assert!(
        reserve >= 44,
        "slot reserve {reserve} content {} min {min_w} nat {nat_w}",
        pane.pdf_settings_sizer.width()
    );
    assert_eq!(
        text_limit - pdf_limit,
        reserve,
        "path budget text {text_limit} pdf {pdf_limit} reserve {reserve}"
    );

    let popover = pane.pdf_settings.popover().expect("popover");
    pane.pdf_settings.popup();
    crate::test_support::pump_until_for(
        || format!("popover {}", popover.width()),
        10_000,
        || popover.is_visible() && popover.width() >= 160,
    );
    let column = popover.child().expect("column");
    let bubble = column
        .parent()
        .and_then(|content| content.compute_bounds(&popover))
        .map(|bounds| bounds.width().round() as i32)
        .unwrap_or(0);
    assert_eq!(bubble, 160, "popover bubble {bubble}");
    assert_eq!(column.width_request(), PDF_SETTINGS_POPOVER_PX);
    for (token, label) in [
        ("fit-width", "Fit width"),
        ("fit-page", "Fit page"),
        ("100", "100%"),
        ("125", "125%"),
        ("150", "150%"),
        ("200", "200%"),
    ] {
        let row = find_named(&column, token).expect(token);
        let (min_h, _, _, _) = row.measure(gtk::Orientation::Vertical, -1);
        assert!(min_h >= 34, "{label} row is {min_h}px");
        let text = check_label(&row).unwrap_or_else(|| panic!("{label} text"));
        let (_, nat, _, _) = text.measure(gtk::Orientation::Horizontal, -1);
        assert!(
            text.width() + 1 >= nat,
            "{label} wraps or clips: natural {nat} allocated {}",
            text.width()
        );
        assert_eq!(text.label().as_str(), label);
    }
    let reset = find_named(&column, "pdf-zoom-reset")
        .expect("reset")
        .downcast::<gtk::Button>()
        .expect("reset button");
    assert!(!reset.is_sensitive());
    assert_eq!(
        reset.tooltip_text().as_deref(),
        Some("Already the default (100%)")
    );
    let hundred = find_named(&column, "100")
        .expect("100")
        .downcast::<gtk::CheckButton>()
        .expect("100 row");
    assert!(hundred.is_active());

    let expect = [("125", 1.25), ("150", 1.5), ("200", 2.0)];
    for (token, scale) in expect {
        activate_pdf_zoom(&column, token);
        crate::test_support::pump_until_for(
            || format!("{token} {}", pane.media.displayed_scale_for_test()),
            10_000,
            || (pane.media.displayed_scale_for_test() - scale).abs() < 0.08,
        );
        assert_eq!(crate::settings::pdf_default_zoom(Some(&settings)), token);
        assert!(reset.is_sensitive());
        assert!(reset.tooltip_text().is_none());
    }
    activate_pdf_zoom(&column, "fit-width");
    crate::test_support::pump_until_for(
        || format!("fit-width {}", pane.media.displayed_scale_for_test()),
        10_000,
        || pane.media.displayed_scale_for_test() > 2.5,
    );
    assert_eq!(
        crate::settings::pdf_default_zoom(Some(&settings)),
        "fit-width"
    );
    let wide = pane.media.displayed_scale_for_test();
    activate_pdf_zoom(&column, "fit-page");
    crate::test_support::pump_until_for(
        || format!("fit-page {}", pane.media.displayed_scale_for_test()),
        10_000,
        || {
            let scale = pane.media.displayed_scale_for_test();
            scale > 1.5 && scale + 0.2 < wide
        },
    );
    assert_eq!(
        crate::settings::pdf_default_zoom(Some(&settings)),
        "fit-page"
    );
    reset.emit_clicked();
    crate::test_support::pump_until_for(
        || format!("reset {}", pane.media.displayed_scale_for_test()),
        10_000,
        || {
            crate::settings::pdf_default_zoom(Some(&settings)) == "100"
                && (pane.media.displayed_scale_for_test() - 1.0).abs() < 0.08
                && !reset.is_sensitive()
        },
    );
    assert_eq!(
        reset.tooltip_text().as_deref(),
        Some("Already the default (100%)")
    );
    pane.pdf_settings.popdown();

    let png = png_bytes(1, 1);
    assert!(pane.show_media(
        Path::new("notes/dot.png"),
        "notes/dot.png",
        None,
        crate::preview::media::PreviewKind::Raster,
        &png,
    ));
    pump_header(&pane);
    assert!(!pane.pdf_settings.is_visible());
    assert!(!pane.pdf_settings_sizer.is_visible());
    assert!(pane.image_measure.is_visible());
    assert!(!pane.versions.is_visible());
    assert!(pane.versions.is_sensitive());
    assert_ne!(
        pane.versions.tooltip_text().as_deref(),
        Some(versions_pdf_tooltip())
    );
    let png_limit = pane.path_limit_px();
    assert_eq!(png_limit, text_limit, "png {png_limit} text {text_limit}");
    assert!((versions_x(&pane) - text_x).abs() <= 1);

    assert!(pane.show_media(
        Path::new("notes/broken.pdf"),
        "notes/broken.pdf",
        None,
        crate::preview::media::PreviewKind::Pdf,
        b"%PDF-1.4\ncorrupt",
    ));
    crate::test_support::pump_until_for(
        || "corrupt pdf".to_string(),
        10_000,
        || pane.pages.visible_child_name().as_deref() == Some("binary"),
    );
    pump_header(&pane);
    assert!(!pane.pdf_settings.is_visible());
    assert!(!pane.pdf_open());
    assert!(!pane.versions.is_sensitive());
    assert_ne!(
        pane.versions.tooltip_text().as_deref(),
        Some(versions_pdf_tooltip())
    );

    pane.show_file(
        Path::new("notes/readme.txt"),
        "notes/readme.txt",
        None,
        "hello\n",
        Path::new("notes/readme.txt"),
        None,
    );
    pump_header(&pane);
    assert!(!pane.pdf_settings.is_visible());
    assert!(pane.versions.is_sensitive());
    assert!((versions_x(&pane) - text_x).abs() <= 1);
    assert_eq!(pane.path_limit_px(), text_limit);
    drop(win);
}

#[test]
fn editor_empty_state_uses_set_empty_copy() {
    const EDITOR: &str = include_str!("editor.rs");
    let none = EDITOR.find("pub(crate) fn show_none").expect("none");
    let binary = EDITOR[none..]
        .find("pub(crate) fn show_binary")
        .expect("binary");
    let body = &EDITOR[none..none + binary];
    assert!(body.contains("set_empty_copy("));
    assert!(!body.contains("empty.set_title"));
    assert!(!body.contains("empty.set_description"));
    assert!(!body.contains("set_title"));
    assert!(!body.contains("set_description"));
    assert_eq!(EDITOR.matches("empty.set_title").count(), 0);
    assert_eq!(
        crate::window::WINDOW_ORACLE
            .matches("empty.set_title")
            .count(),
        0
    );
    const HOST: &str = include_str!("../../../../app/window/preview_host.rs");
    let copy = HOST
        .find("pub(crate) fn set_empty_copy(page:")
        .expect("copy");
    let copy_end = HOST[copy..].find("\nimpl ").expect("impl");
    let copy_body = &HOST[copy..copy + copy_end];
    assert!(copy_body.contains("page.set_title(title)"));
    assert!(copy_body.contains("page.set_description(Some(description))"));
    assert_eq!(HOST.matches("page.set_title(title)").count(), 1);
    assert_eq!(
        HOST.matches("page.set_description(Some(description))")
            .count(),
        1
    );
}

#[test]
fn mount_binary_is_the_only_binary_page_switch() {
    const EDITOR: &str = include_str!("editor.rs");
    const HOST: &str = include_str!("../../../../app/window/preview_host.rs");
    let needle = "set_visible_child_name(\"binary\")";
    let editor_needle = "present_preview_page(\"binary\")";
    assert_eq!(EDITOR.matches(editor_needle).count(), 1);
    assert_eq!(HOST.matches(needle).count(), 1);
    assert_eq!(crate::window::WINDOW_ORACLE.matches(needle).count(), 1);
    let show = EDITOR.find("pub(crate) fn show_binary").expect("show");
    let show_end = EDITOR[show..]
        .find("pub(crate) fn show_media")
        .expect("media");
    assert!(!EDITOR[show..show + show_end].contains(editor_needle));
    let mount = EDITOR.find("fn mount_binary").expect("mount");
    assert!(EDITOR[mount..].contains(editor_needle));
    let host_show = HOST.find("pub(crate) fn show_binary").expect("show");
    let host_end = HOST[host_show..]
        .find("pub(crate) fn stage_media_blob")
        .expect("stage");
    assert!(!HOST[host_show..host_show + host_end].contains(needle));
    let host_mount = HOST.find("fn mount_binary").expect("mount");
    assert!(HOST[host_mount..host_mount + 240].contains(needle));
}

#[gtk::test]
fn show_none_writes_the_empty_title_and_body() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_none("Folder", "Expand with Right.");
    assert_eq!(pane.empty.title().as_str(), "Folder");
    assert_eq!(
        pane.empty.description().as_deref(),
        Some("Expand with Right.")
    );
    let (title, body) = crate::window::tree_empty_copy();
    pane.show_none(title, body);
    assert_eq!(pane.empty.title().as_str(), title);
    assert_eq!(pane.empty.description().as_deref(), Some(body));
    assert!(
        pane.document_column_thirds(),
        "no file selected still takes a third of a wide Tools column"
    );
}

#[gtk::test]
fn unknown_file_shows_the_fallback_page() {
    use crate::preview::registry::RegisteredKind;

    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_binary(
        Path::new("blob.bin"),
        "blob.bin",
        None,
        "blob.bin is binary and is not shown as text.",
    );
    assert_eq!(pane.pages.visible_child_name().as_deref(), Some("binary"));
    assert!(pane.preview_host.is_mounted(RegisteredKind::Binary));
    pane.show_file(
        Path::new("notes.txt"),
        "notes.txt",
        None,
        "hello\n",
        Path::new("notes.txt"),
        None,
    );
    assert_eq!(pane.pages.visible_child_name().as_deref(), Some("work"));
    assert!(pane.preview_host.is_mounted(RegisteredKind::Text));
    assert!(!pane.preview_host.is_mounted(RegisteredKind::Binary));
}

#[gtk::test]
fn editing_markdown_still_undoes() {
    use gtk::prelude::TextBufferExt;

    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        "hello\n",
        Path::new("a.md"),
        None,
    );
    assert!(!pane.can_undo());
    let buf = pane.live();
    buf.begin_user_action();
    buf.insert_at_cursor("x");
    buf.end_user_action();
    assert!(pane.can_undo());
    assert_eq!(pane.buffer_text(), "xhello\n");
    pane.edit_undo();
    assert_eq!(pane.buffer_text(), "hello\n");
    assert!(!pane.can_undo());
}

struct ResetPdfZoom(gtk::gio::Settings);

impl Drop for ResetPdfZoom {
    fn drop(&mut self) {
        let _ = crate::settings::set_pdf_default_zoom(&self.0, "100");
    }
}

fn pump_header(pane: &EditorPane) {
    crate::test_support::pump_until_for(
        || {
            format!(
                "header {} versions {} measure {}",
                pane.header_row.width(),
                pane.versions.is_visible(),
                pane.image_measure.is_visible()
            )
        },
        10_000,
        || {
            pane.header_row.width() > 200
                && (pane.versions.is_visible() || pane.image_measure.is_visible())
        },
    );
}

fn versions_x(pane: &EditorPane) -> i32 {
    use gtk::prelude::WidgetExt;
    pane.versions_sizer
        .compute_bounds(&pane.header_row)
        .expect("versions bounds")
        .x()
        .round() as i32
}

fn sync_edges(pane: &EditorPane) -> (i32, i32) {
    use gtk::prelude::WidgetExt;
    let slot = pane
        .gitignore
        .sizer
        .compute_bounds(&pane.header_row)
        .expect("sync slot");
    let button = pane
        .gitignore_sync_button()
        .compute_bounds(&pane.header_row)
        .expect("sync button");
    let slot_right = (slot.x() + slot.width()).round() as i32;
    let button_right = (button.x() + button.width()).round() as i32;
    (button_right, slot_right)
}

/// Horizontal CSS margin: GTK's measure includes it and the allocation does not.
fn css_margin_across(widget: &impl gtk::prelude::WidgetExt) -> i32 {
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    nat_w.max(min_w).saturating_sub(widget.width())
}

fn sync_spinner(pane: &EditorPane) -> Option<gtk::Spinner> {
    use gtk::prelude::WidgetExt;
    let row = pane.gitignore_sync_button().child()?;
    let mut child = row.first_child();
    while let Some(widget) = child {
        if let Ok(spinner) = widget.clone().downcast::<gtk::Spinner>() {
            return Some(spinner);
        }
        child = widget.next_sibling();
    }
    None
}

fn sync_spinner_on(pane: &EditorPane) -> bool {
    use gtk::prelude::WidgetExt;
    sync_spinner(pane).is_some_and(|spinner| spinner.is_visible() && spinner.is_spinning())
}

fn sync_spinner_width(pane: &EditorPane) -> i32 {
    use gtk::prelude::WidgetExt;
    sync_spinner(pane)
        .map(|spinner| spinner.width())
        .unwrap_or(0)
}

fn activate_pdf_zoom(column: &gtk::Widget, token: &str) {
    use gtk::prelude::CheckButtonExt;
    let row = find_named(column, token).unwrap_or_else(|| panic!("{token}"));
    row.downcast::<gtk::CheckButton>()
        .expect("zoom row")
        .set_active(true);
}

fn find_named(root: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
    use gtk::prelude::WidgetExt;
    if root.widget_name().as_str() == name {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_named(&widget, name) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn check_label(root: &gtk::Widget) -> Option<gtk::Label> {
    use gtk::prelude::WidgetExt;
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
            return Some(label);
        }
        if let Some(found) = check_label(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(width, height, image::Rgb([0xE2, 0x1B, 0x24]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png");
    out
}

fn one_page_pdf(width: i32, height: i32) -> Vec<u8> {
    let page = format!(
        "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {width} {height}] /Contents 4 0 R /Resources << >> >>"
    );
    let stream = format!("1 0 0 rg 0 0 {width} {height} re f\n");
    let mut body = Vec::new();
    body.extend_from_slice(b"%PDF-1.4\n");
    let o1 = push_pdf_obj(&mut body, 1, b"<< /Type /Catalog /Pages 2 0 R >>");
    let o2 = push_pdf_obj(&mut body, 2, b"<< /Type /Pages /Kids [3 0 R] /Count 1 >>");
    let o3 = push_pdf_obj(&mut body, 3, page.as_bytes());
    let o4 = u32::try_from(body.len()).expect("stream offset");
    body.extend_from_slice(b"4 0 obj\n");
    body.extend_from_slice(format!("<< /Length {} >>\nstream\n", stream.len()).as_bytes());
    body.extend_from_slice(stream.as_bytes());
    body.extend_from_slice(b"endstream\nendobj\n");
    let xref_start = body.len();
    body.extend_from_slice(b"xref\n0 5\n");
    body.extend_from_slice(b"0000000000 65535 f \n");
    for off in [o1, o2, o3, o4] {
        body.extend_from_slice(format!("{off:010} 00000 n \n").as_bytes());
    }
    body.extend_from_slice(
        format!("trailer\n<< /Size 5 /Root 1 0 R >>\nstartxref\n{xref_start}\n%%EOF\n").as_bytes(),
    );
    body
}

/// Ctrl+B then Enter while the list is still growing. A status refresh during
/// that animation rebuilds the rows, so the highlight index can name another
/// file. Enter must open the file the highlight named when the list opened.
#[gtk::test]
fn enter_during_worklist_open_keeps_the_highlighted_file() {
    use gtk::prelude::WidgetExt;
    use std::cell::RefCell;
    use std::rc::Rc;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let host = gtk::Overlay::new();
    host.set_child(Some(&pane.stack));
    pane.bind_menu_host(&host);
    let win = gtk::Window::new();
    win.set_default_size(1000, 700);
    win.set_child(Some(&host));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    let picked = Rc::new(RefCell::new(Vec::new()));
    let record = picked.clone();
    pane.connect_edited_file(move |rel| {
        record.borrow_mut().push(rel.display().to_string());
    });
    pane.show_file(
        Path::new("a.rs"),
        "a.rs",
        None,
        "a\n",
        Path::new("a.rs"),
        None,
    );
    let row = |rel: &str, modified_ms: i64| EditedCandidate {
        rel: rel.to_string(),
        staged: None,
        unstaged: Some(EditedFileKind::Modified),
        modified_ms,
    };
    pane.set_edited_candidates(None, vec![row("keep.rs", 50), row("other.rs", 10)]);
    crate::test_support::pump_until("header mapped", || {
        pane.header_row.width() > 200 && pane.path_menu.is_mapped()
    });
    host.connect_get_child_position(gtk::glib::clone!(
        #[strong]
        pane,
        move |_, child| {
            crate::window::menu_host_child_position(
                child,
                None,
                (0, 0, 1, 1),
                pane.edited_menu_rect(),
                pane.edited_bar_rect(),
            )
        }
    ));
    pane.toggle_edited_menu();
    let playing = pane
        .edited_anim
        .borrow()
        .as_ref()
        .is_some_and(|anim| anim.state() == adw::AnimationState::Playing);
    assert!(playing, "Enter lands while the open animation is playing");
    assert_eq!(pane.edited_nav.get(), Some(0));
    pane.set_edited_candidates(None, vec![row("keep.rs", 50), row("other.rs", 90)]);
    pane.edited_menu_activate();
    crate::test_support::pump_until("the Worklist pick lands", || !picked.borrow().is_empty());
    crate::test_support::pump_for(80);
    assert_eq!(picked.borrow().as_slice(), ["keep.rs"]);
    drop(win);
}

/// The open bar sits on the menu overlay, Versions stays put, and a click
/// outside that overlay rect dismisses. The header slot keeps the closed width.
#[gtk::test]
fn worklist_open_bar_matches_list_and_follows_dismiss() {
    use gtk::prelude::{Cast, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    // The editor column is narrower than the menu host, as when Tools covers
    // the right side. The open bar may cross that column. Versions may not.
    let column = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    column.set_hexpand(false);
    column.set_halign(gtk::Align::Start);
    column.set_size_request(440, -1);
    column.append(&pane.stack);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row.append(&column);
    row.append(&spacer);
    let host = gtk::Overlay::new();
    host.set_child(Some(&row));
    pane.bind_menu_host(&host);
    let win = gtk::Window::new();
    win.set_default_size(1200, 700);
    win.set_child(Some(&host));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    pane.show_file(
        Path::new("short.rs"),
        "short.rs",
        None,
        "short\n",
        Path::new("short.rs"),
        None,
    );
    let row = |rel: &str, modified_ms: i64| EditedCandidate {
        rel: rel.to_string(),
        staged: None,
        unstaged: Some(EditedFileKind::Modified),
        modified_ms,
    };
    let long = format!("{}name.rs", "worklist-".repeat(14));
    pane.set_edited_candidates(None, vec![row(&long, 50), row("b.rs", 10)]);
    crate::test_support::pump_until("header mapped beside a wider host", || {
        pane.header_row.width() > 200
            && pane.header_row.width() + 80 < host.width()
            && host.height() > 400
            && pane.path_menu.is_mapped()
            && pane.versions.is_visible()
    });
    let slot_w = pane
        .edited_bar_slot
        .width()
        .max(pane.edited_bar_slot.size_request().0);
    let slot_before = widget_bounds(&pane.edited_bar_slot, host.upcast_ref());
    let header_before = widget_bounds(&pane.header_row, host.upcast_ref());
    let versions_sizer_x = versions_x(&pane);
    let versions_button_x = widget_bounds(&pane.versions, pane.header_row.upcast_ref()).0;
    host.connect_get_child_position(gtk::glib::clone!(
        #[strong]
        pane,
        move |_, child| {
            crate::window::menu_host_child_position(
                child,
                None,
                (0, 0, 1, 1),
                pane.edited_menu_rect(),
                pane.edited_bar_rect(),
            )
        }
    ));
    pane.toggle_edited_menu();
    crate::test_support::pump_until("bar widened on the overlay", || {
        let playing = pane
            .edited_anim
            .borrow()
            .as_ref()
            .is_some_and(|anim| anim.state() == adw::AnimationState::Playing);
        pane.edited_open.get() && !playing && pane.edited_w.get() > slot_w + 8
    });
    let host_widget = host.upcast_ref::<gtk::Widget>();
    let placed = widget_bounds(&pane.edited_bar, host_widget);
    let (bar_x, _, bar_w, _) = pane.edited_bar_rect();
    let header_now = widget_bounds(&pane.header_row, host_widget);
    let bar_right = placed.0.saturating_add(placed.2);
    let header_right = header_now.0.saturating_add(header_now.2);
    assert!(
        bar_right > header_right + 8,
        "open bar right {bar_right} stayed inside header right {header_right}"
    );
    assert!(
        (placed.0 - bar_x).abs() <= 2 && (placed.2 - bar_w).abs() <= 2,
        "placed bar {placed:?} left the host rect ({bar_x}, {bar_w})"
    );
    let parent = pane.edited_bar.parent().expect("open bar parent");
    assert_eq!(
        parent,
        host.clone().upcast::<gtk::Widget>(),
        "open bar parent is the menu host overlay"
    );
    assert!(
        !widget_under(&pane.edited_bar, pane.header_row.upcast_ref()),
        "open bar is not in the header row"
    );
    assert_eq!(versions_x(&pane), versions_sizer_x, "Versions sizer moved");
    let versions_button_now = widget_bounds(&pane.versions, pane.header_row.upcast_ref()).0;
    assert_eq!(
        versions_button_now, versions_button_x,
        "Versions button moved"
    );
    assert_eq!(pane.edited_bar_slot.size_request().0, slot_w);
    assert!(
        (pane.edited_bar_slot.width() - slot_w).abs() <= 1,
        "slot width {} left the closed width {slot_w}",
        pane.edited_bar_slot.width()
    );
    let (_, _, list_w, _) = pane.edited_menu_rect();
    assert_eq!(list_w, bar_w, "bar and list share one width");
    assert!(bar_w > slot_w, "open bar {bar_w} passed the slot {slot_w}");
    assert_eq!(header_now.0, header_before.0);
    assert_eq!(header_now.2, header_before.2);
    let stale = (
        slot_before.0 as f32,
        slot_before.1 as f32,
        slot_before.2 as f32,
        slot_before.3 as f32,
    );
    let (live, live_list) = pane.edited_dismiss_bounds(&host);
    let live = live.expect("dismiss button");
    let live_list = live_list.expect("dismiss list");
    assert!(
        (live.2 - placed.2 as f32).abs() < 1.5,
        "edited_dismiss_bounds width {} followed bar {}",
        live.2,
        placed.2
    );
    assert!((live.0 - placed.0 as f32).abs() < 1.5);
    let inside_x = f64::from(slot_before.0 + slot_before.2) + 2.0;
    let inside_y = f64::from(placed.1) + f64::from(placed.3) / 2.0;
    assert!(
        hit_rect(inside_x, inside_y, live),
        "point ({inside_x}, {inside_y}) missed the open bar {live:?}"
    );
    assert!(
        !hit_rect(inside_x, inside_y, stale),
        "point still sat in the old header slot {stale:?}"
    );
    assert!(
        !hit_rect(inside_x, inside_y, live_list),
        "point landed on the list"
    );
    assert!(
        !edited_menu_press_closes(
            pane.edited_menu_is_open(),
            hit_rect(inside_x, inside_y, live),
            hit_rect(inside_x, inside_y, live_list),
        ),
        "a click on the open bar, outside the old header slot, dismissed"
    );
    assert!(pane.edited_menu_is_open());
    let outside_x = f64::from(host.width().saturating_sub(2));
    let outside_y = f64::from(host.height().saturating_sub(2));
    assert!(!hit_rect(outside_x, outside_y, live));
    assert!(!hit_rect(outside_x, outside_y, live_list));
    assert!(
        edited_menu_press_closes(pane.edited_menu_is_open(), false, false),
        "a click outside the bar and the list did not dismiss"
    );
    pane.dismiss_edited_menu();
    crate::test_support::pump_until("bar back in the header slot", || {
        let playing = pane
            .edited_anim
            .borrow()
            .as_ref()
            .is_some_and(|anim| anim.state() == adw::AnimationState::Playing);
        !pane.edited_open.get() && !playing && !pane.edited_bar.has_css_class("file-edited-open")
    });
    let bar_closed = widget_bounds(&pane.edited_bar, host_widget);
    let slot_closed = widget_bounds(&pane.edited_bar_slot, host_widget);
    assert!(
        (bar_closed.0 - slot_closed.0).abs() <= 2 && (bar_closed.2 - slot_closed.2).abs() <= 2,
        "closed bar {bar_closed:?} left the header slot {slot_closed:?}"
    );
    assert!(
        widget_under(&pane.edited_bar_slot, pane.header_row.upcast_ref()),
        "the header slot left the header row"
    );
    assert!(
        !widget_under(&pane.edited_bar, pane.header_row.upcast_ref()),
        "closed bar was reparented into the header"
    );
    drop(win);
}

/// A plain path keeps the overlay bar unmapped and out of the focus chain.
/// Worklist maps it again.
#[gtk::test]
fn plain_path_hides_the_worklist_bar() {
    use gtk::prelude::WidgetExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let host = gtk::Overlay::new();
    host.set_child(Some(&pane.stack));
    pane.bind_menu_host(&host);
    let win = gtk::Window::new();
    win.set_default_size(800, 600);
    win.set_child(Some(&host));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    host.connect_get_child_position(gtk::glib::clone!(
        #[strong]
        pane,
        move |_, child| {
            crate::window::menu_host_child_position(
                child,
                None,
                (0, 0, 1, 1),
                pane.edited_menu_rect(),
                pane.edited_bar_rect(),
            )
        }
    ));
    pane.show_file(
        Path::new("plain.rs"),
        "plain.rs",
        None,
        "plain\n",
        Path::new("plain.rs"),
        None,
    );
    pane.set_edited_candidates(None, Vec::new());
    crate::test_support::pump_until("plain path mapped", || pane.header_row.width() > 200);
    assert_eq!(
        pane.path_stack.visible_child_name().as_deref(),
        Some("plain")
    );
    assert!(
        !pane.edited_bar.is_visible(),
        "plain path left the bar visible"
    );
    assert!(!pane.edited_bar.is_mapped(), "plain path mapped the bar");
    assert!(
        !pane.path_menu.can_focus(),
        "plain path left the bar focusable"
    );
    assert!(!pane.path_menu.grab_focus(), "plain path took focus");
    assert!(
        !pane.edited_bar.child_focus(gtk::DirectionType::TabForward),
        "plain path reached the bar by focus"
    );
    let row = |rel: &str, modified_ms: i64| EditedCandidate {
        rel: rel.to_string(),
        staged: None,
        unstaged: Some(EditedFileKind::Modified),
        modified_ms,
    };
    pane.set_edited_candidates(None, vec![row("plain.rs", 50), row("other.rs", 10)]);
    crate::test_support::pump_until("worklist bar mapped", || {
        pane.edited_bar.is_visible() && pane.edited_bar.is_mapped()
    });
    assert_eq!(
        pane.path_stack.visible_child_name().as_deref(),
        Some("menu")
    );
    assert!(pane.path_menu.can_focus(), "worklist bar is not focusable");
    pane.header_row.set_visible(false);
    crate::test_support::pump_until("unmapping header hides the worklist bar", || {
        !pane.edited_bar.is_visible() && !pane.edited_bar.is_mapped()
    });
    assert!(
        !pane.path_menu.can_focus(),
        "unmapped header left the worklist bar focusable"
    );
    pane.header_row.set_visible(true);
    crate::test_support::pump_until("remapping header restores the worklist bar", || {
        pane.edited_bar.is_visible() && pane.edited_bar.is_mapped()
    });
    drop(win);
}

#[test]
fn picker_dropdown_stacks_above_worklist_overlay() {
    const WINDOW_MOD: &str = include_str!("../../../../app/window/mod.rs");
    const BIND: &str = include_str!("../../../../app/window/session_bind.rs");
    let host = WINDOW_MOD
        .find("let picker_host = gtk::Overlay::new();")
        .expect("picker_host");
    let host_block = &WINDOW_MOD[host..host + 320];
    let bind_worklist = host_block
        .find("editor.bind_menu_host(&picker_host)")
        .expect("worklist bound before picker");
    let bind_versions = host_block
        .find("preview.version_menu.bind_host(&picker_host)")
        .expect("version menu bound before picker");
    let add_picker = host_block
        .find("picker_host.add_overlay(&picker_panel)")
        .expect("picker added last");
    assert!(
        bind_worklist < add_picker && bind_versions < add_picker,
        "picker_panel must be added after Worklist and Versions so Ctrl+O stacks on top: {host_block}"
    );
    let toggled = BIND
        .find("reload.path_button.connect_toggled")
        .expect("path_button toggled");
    let end = BIND[toggled..]
        .find("\n    let dismiss")
        .expect("after picker toggle");
    let toggled_block = &BIND[toggled..toggled + end];
    assert!(
        toggled_block.contains("reload.editor.dismiss_edited_menu()"),
        "opening the repository list must dismiss an open Worklist"
    );
}

#[test]
fn worklist_path_condensation_trims_from_top_level_first() {
    let nested = "./src/app/window/components/worklist_dropdown.rs";
    assert_eq!(
        worklist_path_candidates(nested),
        vec![
            "./src/app/window/components/worklist_dropdown.rs",
            "…/app/window/components/worklist_dropdown.rs",
            "…/window/components/worklist_dropdown.rs",
            "…/components/worklist_dropdown.rs",
            "…/worklist_dropdown.rs",
        ]
    );
    assert_eq!(condense_worklist_path(nested, 60), nested);
    assert_eq!(
        condense_worklist_path(nested, 46),
        "…/app/window/components/worklist_dropdown.rs"
    );
    assert_eq!(
        condense_worklist_path(nested, 42),
        "…/window/components/worklist_dropdown.rs"
    );
    assert_eq!(
        condense_worklist_path(nested, 35),
        "…/components/worklist_dropdown.rs"
    );
    assert_eq!(condense_worklist_path(nested, 25), "…/worklist_dropdown.rs");
    assert_eq!(condense_worklist_path(nested, 8), "…/worklist_dropdown.rs");
    assert_eq!(worklist_path_candidates("./README.md"), vec!["./README.md"]);
    assert_eq!(condense_worklist_path("./README.md", 5), "./README.md");
    assert_eq!(worklist_path_candidates("./"), vec!["./"]);
    assert_eq!(worklist_path_candidates(""), vec![""]);
}

#[gtk::test]
fn worklist_dropdown_condenses_top_dirs_and_keeps_full_path_tooltip() {
    use gtk::prelude::{Cast, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let column = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    column.set_hexpand(false);
    column.set_halign(gtk::Align::Start);
    column.set_size_request(280, -1);
    column.append(&pane.stack);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    let row_box = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    row_box.append(&column);
    row_box.append(&spacer);
    let host = gtk::Overlay::new();
    host.set_child(Some(&row_box));
    pane.bind_menu_host(&host);
    let win = gtk::Window::new();
    win.set_default_size(340, 460);
    win.set_child(Some(&host));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    host.connect_get_child_position(gtk::glib::clone!(
        #[strong]
        pane,
        move |_, child| {
            crate::window::menu_host_child_position(
                child,
                None,
                (0, 0, 1, 1),
                pane.edited_menu_rect(),
                pane.edited_bar_rect(),
            )
        }
    ));
    let open_rel = "packages/workspace/features/settings/deeply/nested/config_panel.rs";
    let open_display = format!("./{open_rel}");
    let open_tip =
        "./code/git-manager/packages/workspace/features/settings/deeply/nested/config_panel.rs";
    pane.show_file(
        Path::new(open_rel),
        &open_display,
        Some(open_tip),
        "fn main() {}\n",
        Path::new(open_rel),
        None,
    );
    let row_rel = "crates/engine/subsystem/controllers/handlers/worklist_item_handler.rs";
    let row_full_label = format!("./{row_rel}");
    let row = |rel: &str, modified_ms: i64| EditedCandidate {
        rel: rel.to_string(),
        staged: None,
        unstaged: Some(EditedFileKind::Modified),
        modified_ms,
    };
    pane.set_edited_candidates(
        None,
        vec![row(open_rel, 20), row(row_rel, 50), row("src/lib.rs", 10)],
    );
    crate::test_support::pump_until("narrow worklist mapped", || {
        pane.header_row.width() > 150 && host.width() > 200 && pane.path_menu.is_mapped()
    });
    pane.sync_path_cap();
    let header_tip = pane
        .path_menu
        .tooltip_text()
        .map(|t| t.to_string())
        .unwrap_or_default();
    assert!(
        header_tip.contains(open_tip),
        "header tooltip must keep the full path, got: {header_tip}"
    );
    let closed_text = pane.menu_label.text().to_string();
    let closed_max_chars = pane.menu_label.max_width_chars();
    assert!(
        closed_text.starts_with("…/") && closed_text.ends_with("config_panel.rs"),
        "closed header should condense from top-level directories first, got: {closed_text}"
    );
    assert!(
        !closed_text.starts_with("./packages/"),
        "top-level directory should be truncated first: {closed_text}"
    );
    pane.toggle_edited_menu();
    crate::test_support::pump_until("worklist opened in narrow host", || {
        let playing = pane
            .edited_anim
            .borrow()
            .as_ref()
            .is_some_and(|anim| anim.state() == adw::AnimationState::Playing);
        pane.edited_open.get() && !playing
    });
    assert_eq!(
        pane.menu_label.text().as_str(),
        closed_text.as_str(),
        "opening Worklist must keep the exact same header display as closed"
    );
    assert_eq!(
        pane.menu_label.max_width_chars(),
        closed_max_chars,
        "opening Worklist must keep the exact same header truncate cap as closed"
    );
    assert_eq!(
        pane.clear_pins.tooltip_text().as_deref(),
        Some("Clear all pins")
    );
    assert!(
        pane.clear_pins
            .child()
            .and_then(|w| w.downcast::<gtk::Image>().ok())
            .and_then(|img| img.icon_name())
            .as_deref()
            == Some("user-trash-symbolic"),
        "Clear all pins must use a symbolic icon button"
    );
    let first_row = pane.edited_rows.first_child().expect("first worklist row");
    let path_btn = first_row
        .first_child()
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("row path button");
    let row_copy_btn = path_btn
        .next_sibling()
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("row copy button left of pin");
    let row_pin_btn = row_copy_btn
        .next_sibling()
        .and_then(|w| w.downcast::<gtk::Button>().ok())
        .expect("row pin button right of copy");
    assert!(row_copy_btn.has_css_class("file-edited-copy-path"));
    assert!(row_copy_btn.has_css_class("file-edited-row-copy"));
    assert!(row_pin_btn.has_css_class("file-edited-pin"));
    let row_label = edited_row_label_widget(&first_row).expect("row label");
    let shown_row_text = row_label.text().to_string();
    assert!(
        shown_row_text.starts_with("…/") && shown_row_text.ends_with("worklist_item_handler.rs"),
        "row label should condense from top-level directory down, got: {shown_row_text}"
    );
    assert!(
        !shown_row_text.starts_with("./crates/"),
        "top-level directory must be trimmed first in row label: {shown_row_text}"
    );
    assert_eq!(
        path_btn.tooltip_text().as_deref(),
        Some(row_full_label.as_str()),
        "row button tooltip must always show the full path"
    );
    assert_eq!(
        row_label.tooltip_text().as_deref(),
        Some(row_full_label.as_str()),
        "row label tooltip must always show the full path"
    );
    let (_, _, bar_w, _) = pane.edited_bar_rect();
    let (_, _, list_w, _) = pane.edited_menu_rect();
    assert_eq!(bar_w, list_w);
    assert!(
        bar_w <= host.width(),
        "open worklist bar {bar_w} must stay within host width {}",
        host.width()
    );
    drop(win);
}

fn widget_under(widget: &impl gtk::prelude::WidgetExt, ancestor: &gtk::Widget) -> bool {
    use gtk::prelude::WidgetExt;
    let want = ancestor.clone();
    let mut current = widget.parent();
    while let Some(node) = current {
        if node == want {
            return true;
        }
        current = node.parent();
    }
    false
}

fn widget_bounds(
    widget: &impl gtk::prelude::WidgetExt,
    host: &gtk::Widget,
) -> (i32, i32, i32, i32) {
    let bounds = widget.compute_bounds(host).expect("widget bounds");
    (
        bounds.x().round() as i32,
        bounds.y().round() as i32,
        bounds.width().round() as i32,
        bounds.height().round() as i32,
    )
}

fn hit_rect(x: f64, y: f64, rect: (f32, f32, f32, f32)) -> bool {
    let (rx, ry, rw, rh) = rect;
    x >= f64::from(rx) && x <= f64::from(rx + rw) && y >= f64::from(ry) && y <= f64::from(ry + rh)
}

fn long_source_text() -> String {
    (1..=400)
        .map(|i| format!("line {i} of a source file that should scroll\n"))
        .collect()
}

/// Open the long source file and scroll it to `offset`, as a user would.
/// A user scroll ends the open-at-top pin (wire_open_top_cancel), so this
/// doesn't wait for the pin's 20+ frame ticks; it waits only for layout.
fn open_long_source_at(pane: &EditorPane, source: String, offset: f64) -> String {
    use gtk::prelude::AdjustmentExt;

    pane.show_file(
        Path::new("main.rs"),
        "main.rs",
        None,
        &source,
        Path::new("main.rs"),
        None,
    );
    let adj = pane.file_scroll.vadjustment();
    crate::test_support::pump_until("the file can scroll", || {
        adj.upper() > adj.page_size() + offset + 50.0
    });
    pane.open_top_gen.set(0);
    adj.set_value(offset);
    crate::test_support::pump_until("the setup scroll sticks", || {
        (adj.value() - offset).abs() < 0.5
    });
    source
}

/// Tools markdown cover turns editor targeting off. A source file must take
/// the wheel again, including after that cover.
#[gtk::test]
fn source_file_scrolls_with_tools_open() {
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    pane.on_tools_overlay(true);
    pane.set_tools_progress(1.0);
    let md: String = (1..=30)
        .map(|i| format!("## Heading {i}\n\nParagraph {i}.\n\n"))
        .collect();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        &md,
        Path::new("README.md"),
        None,
    );
    let _ = open_long_source_at(&pane, long_source_text(), 400.0);
    assert!(
        pane.file_scroll.is_visible() && pane.file_scroll.can_target(),
        "source scroll is not a wheel target with Tools open"
    );
    let adj = pane.file_scroll.vadjustment();
    assert!(
        adj.upper() > adj.page_size() + 50.0,
        "source file has nothing to scroll"
    );
    adj.set_value(400.0);
    crate::test_support::pump_for(150);
    assert!(
        adj.value() > 200.0,
        "source file did not stay scrolled with Tools open ({})",
        adj.value()
    );
}

#[gtk::test]
fn preview_release_ignores_unparked_hidden_children() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.on_tools_overlay(true);
    pane.set_tools_progress(1.0);
    let md: String = (1..=30)
        .map(|i| format!("## Heading {i}\n\nParagraph {i}.\n\n"))
        .collect();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        &md,
        Path::new("README.md"),
        None,
    );
    let _ = open_long_source_at(&pane, long_source_text(), 400.0);
    crate::test_support::pump_until("the preview has an independently hidden child", || {
        let mut child = pane.md_box.first_child();
        while let Some(widget) = child {
            if !widget.is_visible()
                && !widget.has_css_class(PREVIEW_SPACER)
                && unsafe { widget.data::<i32>(PREVIEW_PARK_KEY) }.is_none()
            {
                return true;
            }
            child = widget.next_sibling();
        }
        false
    });
    drop(win);
    for (name, host) in [
        ("main", &pane.md_box),
        ("left", &pane.compare_left_md_box),
        ("right", &pane.compare_right_md_box),
    ] {
        assert!(
            !release_preview_chunk(host),
            "{name} preview release continues for an unparked hidden child"
        );
    }
}

#[gtk::test]
fn preview_release_only_reveals_parked_children() {
    use gtk::prelude::WidgetExt;

    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    let parked = gtk::Label::new(Some("parked"));
    let hidden = gtk::Label::new(Some("independently hidden"));
    host.append(&parked);
    host.append(&hidden);
    parked.set_visible(false);
    hidden.set_visible(false);
    unsafe { parked.set_data(PREVIEW_PARK_KEY, 20_i32) };

    assert!(release_preview_chunk(&host));
    assert!(parked.is_visible(), "parked child was not revealed");
    assert!(!hidden.is_visible(), "unparked child was revealed");
    parked.set_visible(false);
    assert!(
        !release_preview_chunk(&host),
        "a formerly parked child was treated as parked again"
    );
    assert!(!parked.is_visible());
}

/// The reload loop must observe the buffer swap moving the scroll and then
/// restore it, so cancellation cannot pass on the pre-layout value.
/// A loop that never ends fails the `ended` assert, not a pump timeout.
fn assert_reload_restored_after_layout(
    pane: &EditorPane,
    adj: &gtk::Adjustment,
    saved: f64,
    what: &str,
) {
    use gtk::prelude::AdjustmentExt;

    assert!(
        pane.reload_scroll_pending(),
        "reload scroll was not running after the disk change"
    );
    let displaced = Rc::new(Cell::new((adj.value() - saved).abs() > 0.5));
    let seen = displaced.clone();
    let signal = adj.connect_value_changed(move |adjustment| {
        if (adjustment.value() - saved).abs() > 0.5 {
            seen.set(true);
        }
    });
    let ended = crate::test_support::try_pump_until_for(5_000, || !pane.reload_scroll_pending());
    adj.disconnect(signal);
    assert!(
        ended && displaced.get(),
        "reload did not finish after layout moved the scroll (pending {}, value {}, displaced {})",
        pane.reload_scroll_pending(),
        adj.value(),
        displaced.get()
    );
    assert!(
        (adj.value() - saved).abs() < 0.5,
        "{what} left the source scroll at {} instead of {saved}",
        adj.value()
    );
}

/// A reload with the caret below line 1 must put the saved offset back.
/// The buffer swap parks the scroll at the top. That is not a user scroll.
#[gtk::test]
fn reload_scroll_restores_offset_with_caret_below_line_1() {
    use gtk::prelude::{AdjustmentExt, TextBufferExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    let buf = pane.live();
    let line = buf.iter_at_line(299).expect("line 300");
    buf.place_cursor(&line);
    // place_cursor brings line 300 on screen. The saved offset is still 400.
    let adj = pane.file_scroll.vadjustment();
    adj.set_value(400.0);
    crate::test_support::pump_until("the setup scroll sticks", || {
        (adj.value() - 400.0).abs() < 0.5
    });
    assert!(
        buf.iter_at_mark(&buf.get_insert()).line() > 1,
        "the caret is not below line 1"
    );
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert_reload_restored_after_layout(
        &pane,
        &adj,
        400.0,
        "disk reload with the caret on line 300",
    );
}

#[gtk::test]
fn reload_scroll_after_preview_window_closes() {
    use gtk::prelude::{AdjustmentExt, TextBufferExt};

    let _windows = crate::test_support::window_permit();
    {
        let (pane, _win, _tmp, updated, _, _) = pending_carried_preview();
        let blocks = crate::preview::markdown::parse_markdown(&updated).len();
        crate::test_support::pump_until("the carried preview finishes", || {
            pane.md_nav.painted_blocks.borrow().len() == blocks
                && !pane.md_nav.scroll_hold.get()
                && pane.compare_anim.borrow().is_none()
                && !pane.compare_open_pending.get()
        });
    }
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    let buf = pane.live();
    buf.place_cursor(&buf.iter_at_line(299).expect("line 300"));
    let adj = pane.file_scroll.vadjustment();
    adj.set_value(400.0);
    crate::test_support::pump_until("the setup scroll sticks", || {
        (adj.value() - 400.0).abs() < 0.5
    });
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert_reload_restored_after_layout(&pane, &adj, 400.0, "disk reload after preview");
}

/// An outside save must not park a source file at the top.
#[gtk::test]
fn source_file_scrolls_after_disk_change() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    let adj = pane.file_scroll.vadjustment();
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert_reload_restored_after_layout(&pane, &adj, 400.0, "disk reload");
    adj.set_value(520.0);
    crate::test_support::pump_for(150);
    assert!(
        adj.value() > 300.0,
        "source file did not scroll after the disk change ({})",
        adj.value()
    );
}

#[gtk::test]
fn reload_shorter_file_clamps_to_its_end() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let _ = open_long_source_at(&pane, long_source_text(), 400.0);
    let adj = pane.file_scroll.vadjustment();
    pane.adopt_external_text("short file\n");
    crate::test_support::pump_until("the shorter file finishes its reload", || {
        !pane.reload_scroll_pending()
    });
    let max = (adj.upper() - adj.page_size()).max(0.0);
    assert!(
        (adj.value() - max).abs() < 0.5,
        "shorter file scroll {} was not clamped to {max}",
        adj.value()
    );
}

/// A reload scroll must not write the previous file's offset into the next one.
#[gtk::test]
fn reload_scroll_stops_before_a_saved_open() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    let adj = pane.file_scroll.vadjustment();
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(
        pane.reload_scroll_pending(),
        "reload scroll was not running before the next file opened"
    );
    // B's saved offset is the scroll's current value, so opening B does not
    // move it. A later setter's stop then has nothing to see, and only the
    // open itself can end the reload loop.
    let current = adj.value();
    let place = crate::workdir::scroll_place(current, adj.upper(), adj.page_size());
    pane.queue_scroll_place(place, 0);
    let next = long_source_text().replace("source file", "second file");
    pane.show_file(
        Path::new("b.rs"),
        "b.rs",
        None,
        &next,
        Path::new("b.rs"),
        None,
    );
    assert!(
        !pane.reload_scroll_pending(),
        "reload scroll kept running after the next file opened at the same offset"
    );
    let adj = pane.file_scroll.vadjustment();
    crate::test_support::pump_until("file B held its own saved offset", || {
        let upper = adj.upper();
        let page = adj.page_size();
        if upper <= page + 50.0 || pane.reload_scroll_pending() {
            return false;
        }
        let own = crate::workdir::scroll_value(place, upper, page);
        (adj.value() - own).abs() < 40.0
    });
    let own = crate::workdir::scroll_value(place, adj.upper(), adj.page_size());
    assert!(
        (adj.value() - own).abs() < 40.0,
        "opened file landed at {} instead of its own offset {}",
        adj.value(),
        own
    );
}

/// Compare, empty, binary, and media replace the file view through one clear.
#[gtk::test]
fn reload_scroll_stops_when_the_file_view_closes() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(
        pane.reload_scroll_pending(),
        "reload scroll was not running before the file view closed"
    );
    pane.show_none("Empty", "Nothing open");
    assert!(
        !pane.reload_scroll_pending(),
        "reload scroll kept running after the file view closed"
    );
}

fn adopt_scrolled_source(pane: &EditorPane) {
    let source = open_long_source_at(pane, long_source_text(), 400.0);
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(
        pane.reload_scroll_pending(),
        "reload scroll was not running before compare, binary, or media opened"
    );
}

/// Compare replaces the file view and stops a running reload scroll.
#[gtk::test]
fn reload_scroll_stops_when_compare_opens() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    adopt_scrolled_source(&pane);
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "src/left.rs",
        None,
        "fn left() {}\n",
        Path::new("src/right.rs"),
        "src/right.rs",
        None,
        "fn right() {}\n",
        None,
    );
    assert!(
        !pane.reload_scroll_pending(),
        "reload scroll kept running after compare opened"
    );
}

fn button_labeled(root: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    use gtk::prelude::{ButtonExt, WidgetExt};
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(label) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = button_labeled(&node, label) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

#[gtk::test]
fn binary_page_open_asks_before_a_system_launch() {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{ButtonExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    std::fs::write(tmp.path().join("notes.bin"), b"\0bin").expect("bin");
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    pane.set_edited_candidates(Some(tmp.path()), Vec::new());
    pane.show_binary(Path::new("notes.bin"), "notes.bin", None, "binary");
    let button = button_labeled(pane.binary.upcast_ref(), "Open");
    assert!(button.is_some(), "binary preview has no Open button");
    let button = button.expect("Open");
    assert!(
        !button.has_css_class("pill"),
        "Open uses the standard button shape"
    );
    assert_eq!(button.halign(), gtk::Align::Center);
    let sink = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
    button.emit_clicked();
    assert!(sink.borrow().is_empty(), "Open launched before confirm");
    let dialog = binary_alert("Open notes.bin");
    assert!(dialog.is_some(), "Open did not ask before a system launch");
    let dialog = dialog.expect("dialog");
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    binary_click_response(&dialog, "open");
    let recorded = sink.borrow().clone();
    assert_eq!(recorded.len(), 1, "confirm did not ask the OS");
    assert!(recorded[0].contains("notes.bin"), "opened {}", recorded[0]);
    std::fs::write(tmp.path().join("elf.bin"), b"\x7fELF").expect("elf");
    pane.show_binary(Path::new("elf.bin"), "elf.bin", None, "binary");
    button.emit_clicked();
    let held = binary_alert("elf.bin was held").expect("an ELF file did not hold");
    assert!(
        !held.has_response("open"),
        "an ELF file still offered a system open"
    );
    assert_eq!(sink.borrow().len(), 1, "an ELF file launched");
}

fn binary_alert(fragment: &str) -> Option<adw::AlertDialog> {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{Cast, WidgetExt};

    fn walk(widget: &gtk::Widget, fragment: &str) -> Option<adw::AlertDialog> {
        if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
            if dialog
                .heading()
                .is_some_and(|heading| heading.contains(fragment))
            {
                return Some(dialog);
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node, fragment) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    for widget in gtk::Window::list_toplevels() {
        if let Some(found) = walk(widget.upcast_ref(), fragment) {
            return Some(found);
        }
    }
    None
}

fn binary_click_response(dialog: &adw::AlertDialog, id: &str) {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{ButtonExt, WidgetExt};

    assert!(dialog.has_response(id), "missing {id}");
    let text = dialog.response_label(id).to_string();
    fn walk(widget: &gtk::Widget, text: &str) -> bool {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(text) {
                button.emit_clicked();
                return true;
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if walk(&node, text) {
                return true;
            }
            child = node.next_sibling();
        }
        false
    }
    assert!(walk(dialog.upcast_ref(), &text), "clicked {text}");
}

/// The binary page replaces the file view and stops a running reload scroll.
#[gtk::test]
fn reload_scroll_stops_when_binary_opens() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    adopt_scrolled_source(&pane);
    pane.show_binary(Path::new("blob.bin"), "blob.bin", None, "binary");
    assert!(
        !pane.reload_scroll_pending(),
        "reload scroll kept running after the binary page opened"
    );
}

/// Media replaces the file view and stops a running reload scroll.
#[gtk::test]
fn reload_scroll_stops_when_media_opens() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    adopt_scrolled_source(&pane);
    let opened = pane.show_media(
        Path::new("notes/dot.png"),
        "notes/dot.png",
        None,
        crate::preview::media::PreviewKind::Raster,
        &png_bytes(1, 1),
    );
    assert!(opened, "media page did not open");
    assert!(
        !pane.reload_scroll_pending(),
        "reload scroll kept running after media opened"
    );
}

#[test]
fn reload_tick_keeps_a_half_measured_clamp() {
    let step = reload_tick(38.0, 400.0, 38.0, 400.0, false);
    assert_eq!(
        step,
        ReloadStep::Continue { expected: 38.0 },
        "a half-measured clamp must not end the reload scroll"
    );
    let step = reload_tick(100.0, 400.0, 6200.0, 400.0, true);
    assert_eq!(
        step,
        ReloadStep::End,
        "a scroll that matches neither the armed value nor the clamp must end the reload"
    );
}

#[test]
fn reload_tick_keeps_the_top_jump_before_the_first_write() {
    let waiting = reload_tick(1.0, 400.0, 39.0, 400.0, false);
    assert_eq!(
        waiting,
        ReloadStep::Continue { expected: 1.0 },
        "the replacement jump to the top must not end the reload scroll"
    );
    let ready = reload_tick(1.0, 400.0, 6200.0, 400.0, false);
    assert_eq!(
        ready,
        ReloadStep::Write,
        "once the height covers the saved offset the top jump must be replaced"
    );
}

#[gtk::test]
fn reload_scroll_restores_partial_layout_jump() {
    let scroll = gtk::ScrolledWindow::new();
    let adj = scroll.vadjustment();
    adj.configure(400.0, 0.0, 2073.0, 1.0, 100.0, 640.0);
    let reload_gen = Rc::new(Cell::new(1));
    restore_editor_scroll(
        scroll.downgrade(),
        ReloadScroll {
            value: 400.0,
            upper_before: 2073.0,
            gen: 1,
            reload_gen: reload_gen.clone(),
            open_top_gen: Rc::new(Cell::new(0)),
        },
    );
    adj.configure(9.0, 0.0, 679.0, 1.0, 100.0, 640.0);
    glib::timeout_add_local_once(Duration::from_millis(16), {
        let adj = adj.clone();
        move || adj.configure(9.0, 0.0, 6850.0, 1.0, 100.0, 640.0)
    });
    crate::test_support::pump_until("reload resolves partial layout", || {
        reload_gen.get() == 0 || (adj.value() - 400.0).abs() < 0.5
    });
    assert!(
        (adj.value() - 400.0).abs() < 0.5,
        "partial layout cancelled restoration at {} instead of 400",
        adj.value()
    );
}

#[gtk::test]
fn reload_scroll_find_cancels_before_first_tick() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    pane.search_settings.set_search_text(Some("line 60 "));
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(pane.reload_scroll_pending(), "reload was not armed");
    pane.find_next();
    assert!(
        !pane.reload_scroll_pending(),
        "Find did not cancel the pending reload before scrolling"
    );
    let buf = pane.live();
    let selected = buf
        .selection_bounds()
        .map(|(start, end)| buf.text(&start, &end, false).to_string())
        .unwrap_or_default();
    assert_eq!(selected, "line 60 ");
}

#[gtk::test]
fn reload_scroll_cursor_navigation_cancels_before_first_tick() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(pane.reload_scroll_pending(), "reload was not armed");
    pane.view
        .emit_move_cursor(gtk::MovementStep::DisplayLines, 1, false);
    assert!(
        !pane.reload_scroll_pending(),
        "cursor navigation did not cancel the pending reload"
    );
}

#[gtk::test]
fn reload_scroll_cancelled_job_cannot_return_after_new_reload() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(pane.reload_scroll_pending(), "first reload was not armed");
    pane.scroll_editor_to(100.0);
    pane.adopt_external_text(&source.replace("line 11 ", "line 11 changed "));
    assert!(pane.reload_scroll_pending(), "second reload was not armed");
    let adj = pane.file_scroll.vadjustment();
    let old_position = Rc::new(Cell::new(false));
    let observed = old_position.clone();
    let signal = adj.connect_value_changed(move |adjustment| {
        if (adjustment.value() - 400.0).abs() < 0.5 {
            observed.set(true);
        }
    });
    crate::test_support::pump_until("second reload ends", || !pane.reload_scroll_pending());
    adj.disconnect(signal);
    assert!(
        !old_position.get(),
        "cancelled reload restored its old 400px position during the new reload"
    );
    assert!(
        (adj.value() - 100.0).abs() < 0.5,
        "new reload ended at {} instead of 100",
        adj.value()
    );
}

/// A later programmatic scroll wins over a running reload restore.
#[gtk::test]
fn reload_scroll_keeps_a_programmatic_set_value() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let source = open_long_source_at(&pane, long_source_text(), 400.0);
    let adj = pane.file_scroll.vadjustment();
    for target in [100.0, 0.0] {
        pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
        assert!(
            pane.reload_scroll_pending(),
            "reload scroll was not running"
        );
        pane.scroll_editor_to(target);
        assert!(
            !pane.reload_scroll_pending(),
            "programmatic editor navigation did not cancel the pending reload"
        );
        assert!(
            (adj.value() - target).abs() < 0.5,
            "a later scroll landed at {} instead of {target}",
            adj.value()
        );
    }
}

/// Find's match scroll wins over a running reload restore.
#[gtk::test]
fn reload_scroll_keeps_a_find_match() {
    use gtk::prelude::{AdjustmentExt, TextBufferExt, TextViewExt};
    use sourceview5::prelude::SearchSettingsExt;
    use std::{cell::Cell, rc::Rc};

    struct AnimationGuard(gtk::Settings, bool);
    impl Drop for AnimationGuard {
        fn drop(&mut self) {
            self.0.set_gtk_enable_animations(self.1);
        }
    }

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let settings = gtk::Settings::default().expect("GTK settings");
    let _animations = AnimationGuard(settings.clone(), settings.is_gtk_enable_animations());
    settings.set_gtk_enable_animations(false);
    let pane = Rc::new(EditorPane::new(None));
    let _win = present_editor(&pane);
    // The match is far enough from the saved offset to require scrolling.
    let mut source = String::new();
    for i in 1..=400 {
        if i == 60 {
            source.push_str("NEEDLE_LINE for find during reload\n");
        }
        source.push_str(&format!("line {i} of a source file that should scroll\n"));
    }
    let source = open_long_source_at(&pane, source, 400.0);
    let adj = pane.file_scroll.vadjustment();
    let saw_layout = Rc::new(Cell::new(false));
    let restored_while_pending = Rc::new(Cell::new(false));
    let weak_pane = Rc::downgrade(&pane);
    let signal_layout = saw_layout.clone();
    let signal_restored = restored_while_pending.clone();
    let signal = adj.connect_value_changed(move |adjustment| {
        let Some(pane) = weak_pane.upgrade() else {
            return;
        };
        if !pane.reload_scroll_pending() {
            return;
        }
        if (adjustment.value() - 400.0).abs() > 0.5 {
            signal_layout.set(true);
        } else if signal_layout.get()
            && !signal_restored.get()
            && (adjustment.value() - 400.0).abs() < 0.5
        {
            signal_restored.set(true);
        }
    });
    pane.adopt_external_text(&source.replace("line 10 ", "line 10 changed "));
    assert!(
        pane.reload_scroll_pending(),
        "reload scroll was not running"
    );
    let triggered = crate::test_support::try_pump_until_for(5_000, || {
        restored_while_pending.get() || !pane.reload_scroll_pending()
    });
    adj.disconnect(signal);
    assert!(
        saw_layout.get(),
        "reload scroll never moved during layout while it was running (value {})",
        adj.value()
    );
    assert!(
        triggered && restored_while_pending.get(),
        "reload did not restore its saved offset while pending"
    );
    assert!(pane.reload_scroll_pending(), "reload ended before Find");
    pane.search_settings.set_search_text(Some("NEEDLE_LINE"));
    pane.find_next();
    let selected = {
        let buf = pane.live();
        buf.selection_bounds()
            .map(|(start, end)| buf.text(&start, &end, false).to_string())
            .unwrap_or_default()
    };
    assert!(
        selected.contains("NEEDLE_LINE"),
        "find did not select the match ({selected})"
    );
    assert!(
        (adj.value() - 400.0).abs() > 80.0,
        "Find did not move the scroll during reload (value {})",
        adj.value()
    );
    let visible_text = || {
        let rect = pane.view.visible_rect();
        let buf = pane.live();
        let (start, _) = pane.view.line_at_y(rect.y());
        let (end, _) = pane.view.line_at_y(rect.y() + rect.height());
        buf.text(&start, &end, false)
    };
    crate::test_support::pump_until("reload scroll ended", || !pane.reload_scroll_pending());
    let visible = visible_text();
    assert!(
        visible.contains("NEEDLE_LINE") && (adj.value() - 400.0).abs() > 80.0,
        "find landed at {} instead of the match (reload offset 400)",
        adj.value()
    );
}

/// A newly opened source file still starts on line 1 while a coast writes
/// the previous file's offset.
#[gtk::test]
fn open_top_pin_puts_a_new_source_file_at_the_top() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    let first = long_source_text();
    pane.show_file(
        Path::new("a.rs"),
        "a.rs",
        None,
        &first,
        Path::new("a.rs"),
        None,
    );
    crate::test_support::pump_until("the first file can scroll", || {
        let adj = pane.file_scroll.vadjustment();
        pane.open_top_gen.get() == 0 && adj.upper() > adj.page_size() + 50.0
    });
    let adj = pane.file_scroll.vadjustment();
    adj.set_value((adj.upper() - adj.page_size()).max(0.0));
    crate::test_support::pump_for(40);
    assert!(adj.value() > 100.0, "the first file did not leave the top");
    let second = long_source_text().replace("source file", "second file");
    pane.show_file(
        Path::new("b.rs"),
        "b.rs",
        None,
        &second,
        Path::new("b.rs"),
        None,
    );
    let adj = pane.file_scroll.vadjustment();
    adj.set_value(400.0);
    crate::test_support::pump_for(40);
    assert!(
        pane.open_top_gen.get() != 0,
        "the open-top pin ended before it could hold the new file"
    );
    assert!(
        adj.value() <= 0.5,
        "a new source file left the top at offset {}",
        adj.value()
    );
    crate::test_support::pump_until("the open-top pin releases at line 1", || {
        pane.open_top_gen.get() == 0
    });
    assert!(
        adj.value() <= 0.5,
        "the pin released away from the top at {}",
        adj.value()
    );
    assert_eq!(
        source_top_line(&pane),
        0,
        "a new source file opened away from line 1"
    );
}

#[gtk::test]
fn opening_source_does_not_reset_scroll_during_unmap() {
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(
        Path::new("a.rs"),
        "a.rs",
        None,
        &long_source_text(),
        Path::new("a.rs"),
        None,
    );
    let adj = pane.file_scroll.vadjustment();
    crate::test_support::pump_until("source is mapped and scrollable", || {
        pane.file_scroll.is_mapped()
            && pane.open_top_gen.get() == 0
            && adj.upper() > adj.page_size() + 100.0
    });
    pane.open_top_gen.set(1);
    adj.set_value(100.0);
    assert!(adj.value() <= 0.5, "mapped open-top pin did not hold");

    let during_unmap = Rc::new(Cell::new(None));
    pane.file_scroll.connect_unmap({
        let adj = adj.clone();
        let during_unmap = during_unmap.clone();
        move |scroll| {
            adj.set_value(100.0);
            during_unmap.set(Some((scroll.is_mapped(), adj.value())));
        }
    });
    win.set_visible(false);
    let (mapped, value) = during_unmap.get().expect("source did not unmap");
    assert!(!mapped, "source was still mapped during its unmap signal");
    assert!(
        (value - 100.0).abs() < 0.5,
        "open-top pin rewrote the adjustment during unmap to {value}"
    );
}

fn push_pdf_obj(body: &mut Vec<u8>, n: usize, payload: &[u8]) -> u32 {
    let offset = u32::try_from(body.len()).expect("offset");
    body.extend_from_slice(format!("{n} 0 obj\n").as_bytes());
    body.extend_from_slice(payload);
    body.extend_from_slice(b"\nendobj\n");
    offset
}

#[gtk::test]
fn wide_tools_column_keeps_markdown_split_and_editor_controls() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Heading\n\nBody text.\n",
        Path::new("README.md"),
        None,
    );
    pane.set_md_view(MdViewMode::Split);
    pane.set_tools_wide(true, 675);
    pane.on_tools_overlay(true);
    pane.set_tools_progress(1.0);
    assert!(
        !pane.covering_split.get(),
        "wide Tools column must not cover Markdown Split at deployed rest"
    );
    assert!(!pane.holds_preview_static());
    assert!(pane.split_btn.is_sensitive());
    assert!(pane.versions.is_visible());
    assert!(pane.undo.is_visible());
    assert!(pane.redo.is_visible());

    // Narrow layout folds Split into Preview under Tools.
    pane.set_tools_wide(false, 675);
    assert!(
        pane.covering_split.get(),
        "narrow Tools layout must fold Markdown Split into Preview"
    );
    assert!(pane.holds_preview_static());
    assert!(!pane.split_btn.is_sensitive());
    assert!(!pane.versions.is_visible());
    assert!(!pane.undo.is_visible());

    // Returning to wide layout restores Split side by side beside Tools.
    pane.set_tools_wide(true, 675);
    assert!(!pane.covering_split.get());
    assert!(!pane.holds_preview_static());
    assert!(pane.split_btn.is_sensitive());
    assert!(pane.versions.is_visible());
    assert!(pane.undo.is_visible());
}

#[gtk::test]
fn plain_compare_after_narrow_tools_split_clears_covering() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Heading\n\nBody text.\n",
        Path::new("README.md"),
        None,
    );
    pane.set_md_view(MdViewMode::Split);
    pane.set_tools_wide(false, 675);
    pane.on_tools_overlay(true);
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "./src/left.rs",
        None,
        "fn left() {}\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        None,
        "fn right() {}\n",
        None,
    );
    assert!(
        !pane.holds_preview_static(),
        "compare must not keep the narrow Tools Split cover"
    );
    assert!(
        !pane.covering_split.get(),
        "a plain compare must clear covering_split"
    );
}

#[gtk::test]
fn markdown_compare_after_narrow_tools_split_clears_covering() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Heading\n\nBody text.\n",
        Path::new("README.md"),
        None,
    );
    pane.set_md_view(MdViewMode::Split);
    pane.set_tools_wide(false, 675);
    pane.on_tools_overlay(true);
    pane.show_compare_files(
        Path::new("docs/a.md"),
        "./docs/a.md",
        None,
        "# A",
        Path::new("docs/b.md"),
        "./docs/b.md",
        None,
        "# B",
        None,
    );
    assert!(
        !pane.covering_split.get(),
        "a markdown compare must clear covering_split"
    );
    assert!(
        !pane.covering_editor_front.get(),
        "a markdown compare must clear covering_editor_front"
    );
}

#[gtk::test]
fn compare_left_editor_leaves_right_in_preview() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("README.md"),
        "./README.md",
        None,
        "# Left\n",
        Path::new("CHANGELOG.md"),
        "./CHANGELOG.md",
        None,
        "# Right\n",
        None,
    );
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    pane.compare_left_bar.editor.set_active(true);
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor"),
        "the left pane follows its own Editor button"
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview"),
        "the right pane stays in Preview"
    );
}

fn compare_flush_repo(files: &[(&str, &str)]) -> (tempfile::TempDir, PathBuf) {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = git2::Repository::init(tmp.path()).expect("repo");
    let work = repo.workdir().expect("work").to_path_buf();
    drop(repo);
    for (name, body) in files {
        std::fs::write(work.join(name), body).expect("seed");
    }
    (tmp, work)
}

fn open_compare_pair(
    work: &Path,
    left: &str,
    right: &str,
) -> crate::window::session::HistoryReload {
    let reload = crate::window::center_open::test_reload();
    crate::window::repo_watch::load_history(work, &reload);
    crate::window::repo_watch::stop_status_poll(&reload);
    crate::host::linux::common::ui::files_tree::show_repo_tab(
        &reload,
        crate::workdir::RepoTab::Repository,
        false,
    );
    crate::test_support::pump_until("repo opened", || reload.opened_repo.borrow().is_some());
    crate::host::linux::common::ui::files_tree::show_tree_compare_files(
        &reload,
        Path::new(left),
        Path::new(right),
    );
    assert!(reload.editor.compare_showing(), "the pair is open");
    reload
}

fn insert_compare_suffix(buf: &sourceview5::Buffer, suffix: &str) {
    use gtk::prelude::TextBufferExt;
    let mut end = buf.end_iter();
    buf.insert(&mut end, suffix);
}

/// Selection leave is `request_leave_editor`. The bytes are read before any quiet-timer wait.
fn leave_compare_like_selection(reload: &crate::window::session::HistoryReload, next: &str) {
    crate::host::linux::common::ui::files_tree::request_leave_editor(
        reload,
        crate::host::linux::common::ui::files_tree::PendingLeave::SelectTree {
            rel: PathBuf::from(next),
            activate: false,
        },
    );
}

#[gtk::test]
fn compare_editor_pane_flush_writes_right_file() {
    let _windows = crate::test_support::window_permit();
    let left = "left.rs";
    let right = "right.rs";
    let next = "other.rs";
    let original = "fn right() {}\n";
    let typed = "fn right() {}\nTYPED-RIGHT\n";
    let (_tmp, work) = compare_flush_repo(&[
        (left, "fn left() {}\n"),
        (right, original),
        (next, "fn other() {}\n"),
    ]);
    let reload = open_compare_pair(&work, left, right);
    let shown = {
        use gtk::prelude::TextBufferExt;
        let buf = &reload.editor.compare_right_buf;
        buf.text(&buf.start_iter(), &buf.end_iter(), false)
            .to_string()
    };
    assert_eq!(shown, original, "the right Editor pane is showing the file");
    insert_compare_suffix(&reload.editor.compare_right_buf, "TYPED-RIGHT\n");
    leave_compare_like_selection(&reload, next);
    let disk = std::fs::read_to_string(work.join(right)).expect("right file");
    assert_eq!(
        disk, typed,
        "leaving the selection writes the right Editor pane"
    );
}

#[gtk::test]
fn compare_preview_pane_does_not_write() {
    let _windows = crate::test_support::window_permit();
    let left = "left.md";
    let right = "right.md";
    let next = "other.md";
    let original = "Hello\n";
    let (_tmp, work) =
        compare_flush_repo(&[(left, "Left\n"), (right, original), (next, "Other\n")]);
    let reload = open_compare_pair(&work, left, right);
    assert_eq!(
        reload.editor.compare_right_mode.get(),
        MdViewMode::Preview,
        "a new Markdown pair leaves the right pane in Preview"
    );
    insert_compare_suffix(&reload.editor.compare_right_buf, "TYPED-RIGHT\n");
    leave_compare_like_selection(&reload, next);
    let disk = std::fs::read_to_string(work.join(right)).expect("right file");
    assert_eq!(disk, original, "Preview does not write");
}

fn widget_badge(root: &gtk::Widget) -> Option<gtk::Label> {
    if root.has_css_class("compare-pick-badge") {
        return root.clone().downcast().ok();
    }
    let mut child = root.first_child();
    while let Some(next) = child {
        if let Some(found) = widget_badge(&next) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

fn description_matches(widget: &gtk::Widget, expected: &str) -> bool {
    use gtk::glib::translate::ToGlibPtr;
    let expected = std::ffi::CString::new(expected).expect("description");
    let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget);
    unsafe {
        let msg = gtk::ffi::gtk_test_accessible_check_property(
            stash.0.cast(),
            gtk::ffi::GTK_ACCESSIBLE_PROPERTY_DESCRIPTION,
            expected.as_ptr(),
        );
        let matched = msg.is_null();
        if !matched {
            gtk::glib::ffi::g_free(msg.cast());
        }
        matched
    }
}

fn popover_shows_label(popover: &gtk::Popover, label: &str) -> bool {
    fn walk(widget: &gtk::Widget, label: &str) -> bool {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(label) && button.is_visible() {
                return true;
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if walk(&next, label) {
                return true;
            }
            child = next.next_sibling();
        }
        false
    }
    popover
        .child()
        .is_some_and(|child| walk(child.upcast_ref(), label))
}

#[gtk::test]
fn compare_panes_show_numbered_badges() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "./src/left.rs",
        None,
        "fn left() {}\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        None,
        "fn right() {}\n",
        None,
    );
    let left = widget_badge(pane.compare_left_bar.half.upcast_ref())
        .expect("left header half shows compare badge 1");
    let right = widget_badge(pane.compare_right_bar.half.upcast_ref())
        .expect("right header half shows compare badge 2");
    assert_eq!(left.text().as_str(), "1");
    assert_eq!(right.text().as_str(), "2");
    assert_eq!(left.tooltip_text().as_deref(), Some("Left file in compare"));
    assert_eq!(
        right.tooltip_text().as_deref(),
        Some("Right file in compare")
    );
    assert!(description_matches(
        pane.compare_left_bar.title.upcast_ref(),
        "Compare file 1, left"
    ));
    assert!(description_matches(
        pane.compare_right_bar.title.upcast_ref(),
        "Compare file 2, right"
    ));
    let css = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/data/theme-selector.css"
    ))
    .expect("theme css");
    assert!(
        css.contains(".compare-pick-badge {") && css.contains("alpha(currentColor, 0.18)"),
        "the badge is a 16px circle in the current color"
    );
}

fn present_worklist_menu_fixture(pane: &EditorPane) -> crate::test_support::TestWindow {
    let window = gtk::Window::new();
    window.set_child(Some(&pane.stack));
    let window = crate::test_support::TestWindow::adopt(window);
    window.present();
    pane.show_file(
        Path::new("a.txt"),
        "./a.txt",
        None,
        "a\n",
        Path::new("a.txt"),
        None,
    );
    window
}

fn assert_fixture_closes_after_panic(
    open: impl FnOnce() -> crate::test_support::TestWindow,
    name: &str,
) {
    let retained = std::cell::RefCell::new(None);
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let window = open();
        retained.replace(Some(window.clone()));
        panic!("simulate a failing assertion");
    }));
    assert!(result.is_err());
    let window = retained.into_inner().expect("fixture window");
    let visible = window.is_visible();
    if visible {
        window.destroy();
    }
    assert!(!visible, "{name} fixture window survives a panic");
}

#[gtk::test]
fn worklist_menu_window_closes_after_panic() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    assert_fixture_closes_after_panic(
        || {
            let window = present_worklist_menu_fixture(&pane);
            pane.popup_pin_menu("b.txt", pane.stack.upcast_ref());
            window
        },
        "worklist",
    );
}

#[gtk::test]
fn worklist_menu_offers_open_in_split_view() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let window = present_worklist_menu_fixture(&pane);
    pane.popup_pin_menu("b.txt", pane.stack.upcast_ref());
    assert!(
        popover_shows_label(&pane.pin_popover, "Open in split view"),
        "a different file offers Open in split view"
    );
    pane.popup_pin_menu("a.txt", pane.stack.upcast_ref());
    assert!(
        !popover_shows_label(&pane.pin_popover, "Open in split view"),
        "the open file does not offer to split with itself"
    );
    drop(window);
}

fn present_duo_fixture(pane: &EditorPane) -> crate::test_support::TestWindow {
    let window = gtk::Window::new();
    window.set_default_size(800, 600);
    window.set_child(Some(&pane.stack));
    // The compare page is not the stack's visible child until a pair opens.
    // Show it first so compare_split can map and the spring stays pending.
    pane.pages.set_visible_child_name("compare");
    let window = crate::test_support::TestWindow::adopt(window);
    window.present();
    window
}

#[gtk::test]
fn duo_window_closes_after_panic() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    assert_fixture_closes_after_panic(|| present_duo_fixture(&pane), "duo");
}

#[gtk::test]
fn duo_open_holds_highlight_until_the_spring_is_armed() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let window = present_duo_fixture(&pane);
    // Map compare_split. Iterate the context only until mapped, not until the spring ends.
    let ctx = gtk::glib::MainContext::default();
    for _ in 0..20 {
        if pane.compare_split.is_mapped() {
            break;
        }
        let _ = ctx.iteration(true);
    }
    assert!(
        pane.compare_split.is_mapped(),
        "compare_split must be mapped so the spring stays pending"
    );
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "./src/left.rs",
        None,
        "fn left() {}\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        None,
        "fn right() {}\n",
        None,
    );
    assert!(pane.compare_open_pending.get(), "spring is armed");
    assert!(
        pane.compare_left_buf.is_highlight_syntax(),
        "left text is colored before it is inserted"
    );
    assert!(
        pane.compare_right_buf.is_highlight_syntax(),
        "right text is colored before it is inserted"
    );
    drop(window);
}

#[gtk::test]
fn compare_files_opens_two_files_side_by_side_without_scroll_sync() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.set_tools_progress(0.0);
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "./src/left.rs",
        Some("./code/git-manager/src/left.rs"),
        "fn left() {}\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        Some("./code/git-manager/src/right.rs"),
        "fn right() {}\n",
        None,
    );
    assert!(pane.compare_showing());
    assert!(pane.compare_left_bar.col.has_css_class("pane-rule-start"));
    assert!(!pane.compare_right_bar.col.has_css_class("pane-rule-start"));
    assert!(!pane.compare_left_stack.has_css_class("pane-rule-start"));
    assert!(!pane.compare_right_stack.has_css_class("pane-rule-start"));
    assert!(pane.compare_left_bar.col.has_css_class("compare-pane"));
    assert!(pane.compare_right_bar.col.has_css_class("compare-pane"));
    assert_eq!(
        pane.compare_left_bar.title.ellipsize(),
        gtk::pango::EllipsizeMode::Middle
    );
    assert_eq!(pane.compare_left_bar.title.text().as_str(), "./src/left.rs");
    assert_eq!(
        pane.compare_right_bar.title.text().as_str(),
        "./src/right.rs"
    );
    assert_eq!(
        pane.compare_bar_rel(true).as_deref(),
        Some(Path::new("src/right.rs"))
    );
    assert!(pane.shows_compare(Path::new("src/left.rs"), Path::new("src/right.rs")));
    assert!(pane.header_row.is_visible());
    assert_eq!(pane.header_path.borrow().as_str(), "");
    assert!(!pane.md_mode.is_visible());
    assert!(!pane.compare_left_bar.modes.is_visible());
    assert!(!pane.compare_right_bar.modes.is_visible());
    assert_eq!(
        pane.compare_left_buf
            .text(
                &pane.compare_left_buf.start_iter(),
                &pane.compare_left_buf.end_iter(),
                false,
            )
            .as_str(),
        "fn left() {}\n"
    );
    assert_eq!(
        pane.compare_right_buf
            .text(
                &pane.compare_right_buf.start_iter(),
                &pane.compare_right_buf.end_iter(),
                false,
            )
            .as_str(),
        "fn right() {}\n"
    );
    // Scroll adjustments are independent (no scroll sync between the two files).
    assert_ne!(
        pane.compare_left_scroll.vadjustment(),
        pane.compare_right_scroll.vadjustment()
    );

    // Markdown pair: opens in Preview, shows md_mode with Split disabled, and switches modes via choose_md_view.
    pane.show_compare_files(
        Path::new("README.md"),
        "./README.md",
        Some("./code/git-manager/README.md"),
        "# Left\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        Some("./code/git-manager/src/right.rs"),
        "fn right() {}\n",
        None,
    );
    assert!(!pane.md_mode.is_visible());
    assert!(pane.compare_left_bar.modes.is_visible());
    assert!(!pane.compare_right_bar.modes.is_visible());
    assert!(pane.compare_left_bar.viewer.is_active());
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("editor")
    );

    pane.choose_md_view(MdViewMode::Editor);
    assert!(pane.compare_left_bar.editor.is_active());
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("editor")
    );

    // Replacing the right file keeps the left Editor. The new Markdown file opens in Preview.
    pane.show_compare_files(
        Path::new("README.md"),
        "./README.md",
        Some("./code/git-manager/README.md"),
        "# First\n",
        Path::new("CHANGELOG.md"),
        "./CHANGELOG.md",
        Some("./code/git-manager/CHANGELOG.md"),
        "# Second\n",
        None,
    );
    assert!(pane.compare_left_bar.editor.is_active());
    assert!(pane.compare_right_bar.viewer.is_active());
    assert!(pane.compare_left_bar.modes.is_visible());
    assert!(pane.compare_right_bar.modes.is_visible());
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    pane.choose_md_view(MdViewMode::Editor);
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    assert_eq!(pane.md_view_session.get(), MdViewMode::Split);

    // Split is not a pane mode and does not change the window session.
    pane.choose_md_view(MdViewMode::Split);
    assert_eq!(pane.md_view_session.get(), MdViewMode::Split);
    assert!(pane.compare_left_bar.editor.is_active());
    assert!(pane.compare_right_bar.viewer.is_active());

    // Compare previews can open links, but do not show single-file Back/Forward.
    let opened_hop = Rc::new(Cell::new(false));
    let opened_hop_watch = Rc::clone(&opened_hop);
    pane.connect_open_path(move |_, _| {
        opened_hop_watch.set(true);
    });
    assert!(pane.compare_left_md_nav.on_open_path.borrow().is_some());
    assert!(pane.compare_right_md_nav.on_open_path.borrow().is_some());
    pane.push_file_nav(
        FileNavEntry {
            rel: PathBuf::from("README.md"),
            editor_scroll: 0,
            viewer_scroll: 0,
        },
        Path::new("CHANGELOG.md"),
    );
    pane.choose_md_view(MdViewMode::Preview);
    assert!(!pane.file_nav_shown());
    assert!(!pane.file_nav_actions());
    assert!(!pane.nav_back.is_visible());
    assert!(!pane.nav_forward.is_visible());
    assert!(!opened_hop.get());

    const EDITOR: &str = include_str!("editor.rs");
    let play = EDITOR
        .find("fn play_compare_open_slide")
        .expect("play_compare_open_slide");
    let play_end = EDITOR[play..]
        .find("\n    #[cfg(test)]")
        .expect("play_compare_open_slide ends");
    let play_body = &EDITOR[play..play + play_end];
    assert!(play_body.contains("overlay_spring"));
    assert!(play_body.contains("TOOLS_SLIDE_FULL"));
    let build = EDITOR
        .find("fn build_compare_page")
        .expect("build_compare_page");
    let build_end = EDITOR[build..]
        .find("#[cfg(test)]")
        .unwrap_or(EDITOR.len() - build);
    let build_body = &EDITOR[build..build + build_end];
    assert!(!build_body.contains("Separator"));
    assert!(!build_body.contains("bind_preview_scroll"));

    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("show_tree_compare_files"));
    assert!(WINDOW.contains("bind_property(\"sensitive\", &md_view_split, \"enabled\")"));
}

fn compare_widget_text(widget: &gtk::Widget, out: &mut String) {
    use gtk::prelude::{TextBufferExt, TextViewExt, WidgetExt};

    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        out.push_str(label.text().as_str());
        out.push('\n');
    }
    if let Some(view) = widget.downcast_ref::<gtk::TextView>() {
        let buffer = view.buffer();
        out.push_str(
            buffer
                .text(&buffer.start_iter(), &buffer.end_iter(), false)
                .as_str(),
        );
        out.push('\n');
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        compare_widget_text(&next, out);
        child = next.next_sibling();
    }
}

/// Press the compare column that holds this preview. No controller means the
/// press does not retarget, which is the bug the click test locks.
fn press_compare_preview(preview: &gtk::Widget) {
    use gtk::gio::prelude::ListModelExt;
    use gtk::glib::object::ObjectExt;
    use gtk::prelude::WidgetExt;

    let mut current = Some(preview.clone());
    while let Some(node) = current {
        if node.has_css_class("compare-pane") {
            let model = node.observe_controllers();
            for index in 0..model.n_items() {
                let Some(click) = model
                    .item(index)
                    .and_then(|item| item.downcast::<gtk::GestureClick>().ok())
                else {
                    continue;
                };
                let presses = 1_i32;
                let x = 1_f64;
                let y = 1_f64;
                click.emit_by_name::<()>("pressed", &[&presses, &x, &y]);
                return;
            }
            return;
        }
        current = node.parent();
    }
}

fn clipboard_text() -> String {
    use gtk::prelude::DisplayExt;

    let display = gtk::gdk::Display::default().expect("display");
    let content = display
        .clipboard()
        .content()
        .expect("local clipboard content");
    content
        .value(gtk::glib::Type::STRING)
        .expect("string")
        .get()
        .expect("clipboard str")
}

#[gtk::test]
fn compare_bar_pin_and_copy_target_own_file() {
    use gtk::prelude::{ButtonExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("tmp");
    let pane = EditorPane::new(None);
    let _win = present_editor(&pane);
    pane.set_edited_candidates(Some(tmp.path()), vec![]);
    pane.show_compare_files(
        Path::new("a.txt"),
        "./a.txt",
        None,
        "a\n",
        Path::new("b.txt"),
        "./b.txt",
        None,
        "b\n",
        None,
    );
    pane.compare_right_bar.pin.emit_clicked();
    assert!(
        !pane.compare_right_bar.menu.is_visible(),
        "Pin closes the compare bar menu"
    );
    assert_eq!(
        crate::worktree::pins::load_pins(tmp.path()),
        vec!["b.txt".to_string()],
        "right Pin pins the right file"
    );
    pane.compare_right_bar.copy.emit_clicked();
    assert!(
        !pane.compare_right_bar.menu.is_visible(),
        "Copy path closes the compare bar menu"
    );
    assert_eq!(
        clipboard_text(),
        "./b.txt",
        "right Copy path copies the right file"
    );
    pane.compare_left_bar.pin.emit_clicked();
    let mut pins = crate::worktree::pins::load_pins(tmp.path());
    pins.sort();
    assert_eq!(
        pins,
        vec!["a.txt".to_string(), "b.txt".to_string()],
        "left Pin pins the left file"
    );
    assert!(
        !pane.compare_left_bar.menu.is_visible(),
        "Pin closes the compare bar menu"
    );
    pane.compare_left_bar.copy.emit_clicked();
    assert!(
        !pane.compare_left_bar.menu.is_visible(),
        "Copy path closes the compare bar menu"
    );
    assert_eq!(clipboard_text(), "./a.txt");
}

#[gtk::test]
fn compare_ctrl_alt_and_reload_keep_each_pane_mode() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("a.md"),
        "./a.md",
        None,
        "# A\n",
        Path::new("b.md"),
        "./b.md",
        None,
        "# B\n",
        None,
    );
    pane.choose_md_view(MdViewMode::Editor);
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview"),
        "Ctrl+Alt+3 must not change the other pane"
    );
    pane.complete_background_compare_load(Path::new("b.md"), "# Fresh right\n");
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview")
    );
    let mut text = String::new();
    compare_widget_text(pane.compare_right_md_box.upcast_ref(), &mut text);
    assert!(
        text.contains("Fresh right"),
        "right preview repainted: {text:?}"
    );
    pane.complete_background_compare_load(Path::new("a.md"), "# Fresh left\n");
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor")
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview")
    );
}

#[gtk::test]
fn compare_ctrl_alt_routes_to_focused_pane() {
    use gtk::prelude::GtkWindowExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(1100, 760);
    win.set_child(Some(&pane.stack));
    win.present();
    let win = crate::test_support::TestWindow::adopt(win);
    // Map the host before the pair opens so the compare spring can run.
    crate::test_support::activate_test_window(&win);
    pane.show_compare_files(
        Path::new("a.md"),
        "./a.md",
        None,
        "# A\n",
        Path::new("b.md"),
        "./b.md",
        None,
        "# B\n",
        None,
    );
    pane.compare_left_bar.editor.set_active(true);
    pane.compare_right_bar.editor.set_active(true);
    crate::test_support::claim_keyboard_focus(&win, &pane.compare_right_view);
    let focused_right = pane.compare_right_view.has_focus();
    pane.choose_md_view(MdViewMode::Preview);
    assert!(
        focused_right,
        "right source view has keyboard focus (needs an active window)"
    );
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("preview"),
        "Ctrl+Alt+1 changes the focused right pane"
    );
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("editor"),
        "left pane untouched"
    );
    drop(win);
}

#[gtk::test]
fn compare_click_on_right_preview_targets_that_pane() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("a.md"),
        "./a.md",
        None,
        "# A\n",
        Path::new("b.md"),
        "./b.md",
        None,
        "# B\n",
        None,
    );
    let preview = pane
        .compare_right_md_box
        .first_child()
        .expect("right preview");
    press_compare_preview(&preview);
    pane.choose_md_view(MdViewMode::Editor);
    assert_eq!(
        pane.compare_right_stack.visible_child_name().as_deref(),
        Some("editor"),
        "a press on the right preview makes Ctrl+Alt+3 change that pane"
    );
    assert_eq!(
        pane.compare_left_stack.visible_child_name().as_deref(),
        Some("preview"),
        "the left pane stays in Preview"
    );
}

#[gtk::test]
fn compare_cols_share_view_bg() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("README.md"),
        "./README.md",
        None,
        "# L\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        None,
        "fn r() {}\n",
        None,
    );
    let split = pane.pages.child_by_name("compare").expect("compare page");
    let mut cols = Vec::new();
    let mut child = split.first_child();
    while let Some(next) = child {
        child = next.next_sibling();
        cols.push(next);
    }
    assert_eq!(cols.len(), 2, "two compare cols");
    for col in &cols {
        assert!(
            col.has_css_class("compare-pane"),
            "each col has compare-pane: {:?}",
            col.css_classes()
        );
        let child = col.first_child().expect("column child");
        assert!(
            !child.has_css_class("compare-pane-bar"),
            "the column does not keep a per-file bar"
        );
    }
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    let rule = ".compare-pane {\n  background-color: @view_bg_color;\n}";
    assert!(CSS.contains(rule), "compare cols share @view_bg_color");
    assert!(
        !CSS.contains(".compare-pane-bar"),
        "the per-file bar is not a second toolbar"
    );
}

#[gtk::test]
fn files_tab_folder_loading_keeps_folder_icon() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_folder_loading("alpha");
    assert_eq!(
        pane.empty_page_icon_name().as_deref(),
        Some("folder-symbolic"),
        "show_folder_loading leaves the folder icon on the status page"
    );
    assert!(
        pane.empty_page_description().is_empty(),
        "the description stays empty while the two bands hold the figures"
    );
    assert!(
        !pane.empty_page_child_unset(),
        "the two bands are reserved while the count runs"
    );
    let tally = crate::workdir::FolderTally {
        files: 1,
        folders: 0,
        bytes: 5,
        ..crate::workdir::FolderTally::default()
    };
    pane.show_folder_counts("alpha", &tally);
    assert_eq!(
        pane.empty_page_icon_name().as_deref(),
        Some("folder-symbolic"),
        "the folder icon stays when the counts replace the blanks"
    );
    assert!(
        !pane.empty_page_is_spinner(),
        "a count that arrives first never shows the spinner"
    );
    assert_eq!(
        pane.empty_page_figure_labels(),
        vec![
            "Files".to_string(),
            "1".to_string(),
            "Folders".to_string(),
            "0".to_string(),
            "Size".to_string(),
            "5 bytes".to_string(),
            "Lines".to_string(),
            "0".to_string(),
            "Characters".to_string(),
            "0".to_string(),
            "Longest line".to_string(),
            "0".to_string(),
        ]
    );
    assert!(!pane.empty_page_child_unset());
}

fn present_summary_fixture(pane: &EditorPane) -> crate::test_support::TestWindow {
    let window = gtk::Window::new();
    window.set_default_size(900, 700);
    window.set_child(Some(&pane.stack));
    pane.show_folder_loading("alpha");
    let window = crate::test_support::TestWindow::adopt(window);
    window.present();
    crate::test_support::layout_now(&window);
    window
}

#[gtk::test]
fn summary_window_closes_after_panic() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    assert_fixture_closes_after_panic(
        || {
            let window = present_summary_fixture(&pane);
            pane.reveal_tally_line_spinner();
            window
        },
        "summary",
    );
}

#[gtk::test]
fn summary_bands_keep_the_icon_and_title_still() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let window = present_summary_fixture(&pane);
    let tally = crate::workdir::FolderTally {
        files: 2,
        folders: 0,
        bytes: 1500,
        lines: 10,
        characters: 40,
        longest_line: 8,
    };
    assert!(pane.empty_page_description().is_empty());
    assert!(!pane.empty_page_child_unset());
    let reserved = pane
        .empty_page_icon_title_y()
        .expect("icon and title are allocated while the bands are reserved");
    let reserved_height = pane.empty_page_figures_height();
    assert!(reserved_height > 0, "the reserved bands have height");
    pane.reveal_tally_line_spinner();
    assert_eq!(
        pane.empty_page_figures_height(),
        reserved_height,
        "showing the tally spinner does not change the band height"
    );
    assert_eq!(pane.tally_spinner_request(), (16, 16));
    assert!(
        !pane.empty_page_child_unset(),
        "the spinner is not the status-page child"
    );
    pane.show_folder_counts("alpha", &tally);
    crate::test_support::layout_now(&window);
    let finished = pane
        .empty_page_icon_title_y()
        .expect("icon and title are allocated after the counts");
    assert_eq!(
        finished.0, reserved.0,
        "the status icon stays put when the counts replace the blanks"
    );
    assert_eq!(
        finished.1, reserved.1,
        "the title stays put when the counts replace the blanks"
    );
    assert_eq!(
        pane.empty_page_figure_labels(),
        vec![
            "Files".to_string(),
            "2".to_string(),
            "Folders".to_string(),
            "0".to_string(),
            "Size".to_string(),
            "1.5 kB".to_string(),
            "Lines".to_string(),
            "10".to_string(),
            "Characters".to_string(),
            "40".to_string(),
            "Longest line".to_string(),
            "8".to_string(),
        ]
    );
    assert!(
        !pane.empty_page_is_spinner(),
        "the spinner leaves when the counts replace the blanks"
    );
    drop(window);
}

#[test]
fn duo_narrow_tools_tucks_the_right_file_on_the_markdown_split_progress() {
    let width = 1000;
    let wide = duo_tools_motion(true, 1.0);
    assert_eq!(
        wide.compare_progress(),
        0.0,
        "wide Tools leaves both files side by side"
    );
    assert_eq!(
        md_split_editor_x(wide.compare_progress(), width),
        md_split_editor_x(0.0, width),
        "wide compare progress 0 is the side-by-side Markdown Split origin"
    );
    assert!(
        wide.host_follows(),
        "wide Tools stays its own column; the host inset is not a file tuck"
    );

    let open = duo_tools_motion(false, 1.0);
    assert_eq!(
        open.compare_progress(),
        1.0,
        "narrow Tools tucks the right file on the Markdown Split progress"
    );
    assert_eq!(
        md_split_editor_x(open.compare_progress(), width),
        md_split_editor_x(1.0, width),
        "progress 1 is fully under, the same distance as the Markdown Editor"
    );
    assert_eq!(
        md_split_editor_x(1.0, width),
        0,
        "fully under means the right file shares the left file's origin"
    );
    assert!(
        !open.host_follows(),
        "the tuck is the only motion; the host does not also translate the pair"
    );

    let shut = duo_tools_motion(false, 0.0);
    assert_eq!(
        shut.compare_progress(),
        0.0,
        "closing Tools puts the two files side by side again"
    );
    assert_eq!(
        md_split_editor_x(shut.compare_progress(), width),
        md_split_editor_x(0.0, width),
        "progress 0 is side by side, the same distance as Markdown Split"
    );
    assert!(
        !shut.host_follows(),
        "a narrow pair does not keep a second host translate at rest"
    );

    let mid = duo_tools_motion(false, 0.5);
    assert_eq!(
        md_split_editor_x(mid.compare_progress(), width),
        md_split_editor_x(0.5, width),
        "the right file slides the same distance as the Markdown Editor"
    );
    assert!(
        !mid.host_follows(),
        "a partial tuck does not also translate the pair"
    );
}

#[test]
fn duo_narrow_tuck_lays_out_compare_sources_only_at_rest() {
    let frames = [0.0, 0.25, 0.5, 0.75, 1.0];
    let narrow: Vec<bool> = frames
        .iter()
        .map(|progress| compare_sources_lay_out(false, *progress))
        .collect();
    assert_eq!(
        narrow,
        vec![true, false, false, false, true],
        "narrow tuck lays out only at progress 0 and 1, not on the frames between"
    );
    assert!(
        !compare_sources_lay_out(false, 1.5),
        "after the right file is parked, a moving Tools column does not lay out"
    );
    assert!(
        compare_sources_lay_out(false, 2.0),
        "full rest lays out once"
    );

    let wide: Vec<bool> = frames
        .iter()
        .map(|progress| compare_sources_lay_out(true, *progress))
        .collect();
    assert_eq!(
        wide,
        vec![true, false, false, false, true],
        "wide inset frames do not lay out; progress 0 and 1 do"
    );
    let wide_rest = duo_tools_motion(true, 1.0);
    assert_eq!(
        wide_rest.compare_progress(),
        0.0,
        "wide progress 1 stays side by side"
    );
    assert!(
        wide_rest.host_follows(),
        "wide progress 1 is the host inset, not a file tuck"
    );
    assert!(
        compare_sources_lay_out(true, 1.0),
        "wide progress 1 is rest and lays out once"
    );
    assert!(
        !compare_sources_lay_out(true, 1.5),
        "a wide cover frame does not lay out"
    );
    assert!(
        compare_sources_lay_out(true, 2.0),
        "wide full rest lays out once"
    );
}

#[test]
fn duo_enter_parks_file_2_at_the_right_edge() {
    let rest = duo_enter_columns(0.0, 800);
    assert_eq!(rest.left_w, 400, "file 1 starts at half");
    assert_eq!(rest.right_x, 400, "file 2 starts beside file 1");
    assert_eq!(rest.right_w, 400, "file 2 is one half");
    let gone = duo_enter_columns(1.0, 800);
    assert_eq!(
        gone.left_w, 800,
        "file 1 fills the pair when file 2 has left"
    );
    assert_eq!(
        gone.right_x, 800,
        "file 2 sits on the right edge, the same direction as the Tools pane"
    );
    let mid = duo_enter_columns(0.5, 800);
    assert_eq!(mid.right_x, 600, "file 2 is halfway in from the right edge");
    assert_eq!(mid.left_w, 600, "file 1's right edge meets file 2");
    let head = duo_enter_header_slots(1.0, 800, 8);
    assert_eq!(
        head.left_w, 800,
        "file 1's name fills the header as file 2 leaves"
    );
    assert_eq!(head.right_w, 0, "file 2's name is off the right edge");
    let side = duo_enter_header_slots(0.0, 800, 8);
    assert_eq!(side.left_w, 400);
    assert_eq!(side.right_x, 400);
    assert_eq!(side.right_w, 400);
    let handoff = duo_split_handoff_columns(1.0, 800);
    assert_eq!(
        handoff.left_w, 400,
        "Preview | Editor keeps the preview half while file 2 is still off stage"
    );
    assert_eq!(handoff.right_x, 800, "file 2 starts at the right edge");
    let mid = duo_split_handoff_columns(0.5, 800);
    assert_eq!(mid.left_w, 400, "the preview half does not grow");
    assert_eq!(mid.right_x, 600, "file 2 crosses the editor column");
}

fn find_label_text(widget: &impl gtk::prelude::IsA<gtk::Widget>, text: &str) -> Option<gtk::Label> {
    fn walk(widget: &gtk::Widget, text: &str, depth: u32) -> Option<gtk::Label> {
        use gtk::prelude::{Cast, WidgetExt};

        if depth > 32 {
            return None;
        }
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            if label.text().as_str() == text {
                return Some(label.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node, text, depth + 1) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(widget.upcast_ref(), text, 0)
}

fn preview_label_texts(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> String {
    fn walk(widget: &gtk::Widget, out: &mut String, depth: u32) {
        use gtk::prelude::{Cast, WidgetExt};

        if depth > 32 {
            return;
        }
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push_str(label.text().as_str());
            out.push('|');
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            walk(&node, out, depth + 1);
            child = node.next_sibling();
        }
    }
    let mut out = String::new();
    walk(widget.upcast_ref(), &mut out, 0);
    out
}

fn href_label(root: &gtk::Widget, href: &str) -> gtk::Label {
    fn walk(widget: &gtk::Widget, href: &str) -> Option<gtk::Label> {
        use gtk::prelude::{Cast, WidgetExt};

        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            if label.label().contains(href) {
                return Some(label.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node, href) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(root, href).unwrap_or_else(|| panic!("missing link {href}"))
}

fn activate_href(label: &gtk::Label, href: &str) {
    use gtk::glib::prelude::ObjectExt;

    let _stopped: bool = label.emit_by_name("activate-link", &[&href]);
}

#[gtk::test]
fn ctrl_activation_opens_the_other_pane_from_each_preview() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let opened = Rc::new(RefCell::new(Vec::new()));
    let paths = Rc::new(Cell::new(0u32));
    let picks = Rc::new(Cell::new(0u32));
    let record = opened.clone();
    pane.connect_open_other(move |right, rel, _| {
        record.borrow_mut().push((right, rel.to_path_buf()));
    });
    let path_hits = paths.clone();
    pane.connect_open_path(move |_, _| {
        path_hits.set(path_hits.get().saturating_add(1));
    });
    let pick_hits = picks.clone();
    pane.connect_duo_pick(move |_, _| {
        pick_hits.set(pick_hits.get().saturating_add(1));
    });

    let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        "# A\n\n[from-main](main-target.md)\n",
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let main = href_label(pane.md_box.upcast_ref(), "main-target.md");
    crate::host::linux::common::markdown::preview::arm_preview_link_press(&main, 1, ctrl);
    activate_href(&main, "main-target.md");
    let wait = opened.clone();
    assert!(
        crate::test_support::try_pump_until_for(2_000, move || wait.borrow().len() == 1),
        "the main preview Ctrl+Click did not open the other pane: {:?}",
        opened.borrow()
    );
    assert_eq!(
        opened.borrow().as_slice(),
        &[(false, PathBuf::from("main-target.md"))]
    );
    assert_eq!(paths.get(), 0, "Ctrl+Click must not open in this pane");
    assert_eq!(
        picks.get(),
        0,
        "Ctrl+Click must not replace the clicked compare side"
    );

    let main_body = "# A\n\n[from-main](main-target.md)\n";
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        main_body,
        Path::new("docs/b.md"),
        "docs/b.md",
        None,
        "# B\n\n[from-right](right-target.md)\n",
        Some(tmp.path()),
    );
    let left = href_label(pane.md_box.upcast_ref(), "main-target.md");
    crate::host::linux::common::markdown::preview::arm_preview_link_press(&left, 1, ctrl);
    activate_href(&left, "main-target.md");
    let wait = opened.clone();
    assert!(
        crate::test_support::try_pump_until_for(2_000, move || wait.borrow().len() == 2),
        "the left preview Ctrl+Click did not open the other pane: {:?}",
        opened.borrow()
    );
    let right = href_label(pane.compare_right_md_box.upcast_ref(), "right-target.md");
    crate::host::linux::common::markdown::preview::arm_preview_link_press(&right, 1, ctrl);
    activate_href(&right, "right-target.md");
    let wait = opened.clone();
    assert!(
        crate::test_support::try_pump_until_for(2_000, move || wait.borrow().len() == 3),
        "the right preview Ctrl+Click did not open the other pane: {:?}",
        opened.borrow()
    );
    assert_eq!(
        opened.borrow().as_slice(),
        &[
            (false, PathBuf::from("main-target.md")),
            (false, PathBuf::from("main-target.md")),
            (true, PathBuf::from("docs/right-target.md")),
        ]
    );
    assert_eq!(paths.get(), 0, "Ctrl+Click must not open in this pane");
    assert_eq!(
        picks.get(),
        0,
        "Ctrl+Click must not replace the clicked compare side"
    );
}

fn widget_is_in(widget: &gtk::Widget, ancestor: &gtk::Widget) -> bool {
    use gtk::prelude::WidgetExt;

    if widget == ancestor {
        return true;
    }
    let mut parent = widget.parent();
    while let Some(node) = parent {
        if node == *ancestor {
            return true;
        }
        parent = node.parent();
    }
    false
}

#[gtk::test]
fn file1_keeps_its_preview_scroller() {
    use gtk::prelude::AdjustmentExt;

    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let body = "# A\n\n[to-c](c.md)\n";
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let scroll = pane.md_nav.md_scroll.clone();
    let before = scroll.vadjustment().value();
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let same_scroller = widget_is_in(scroll.upcast_ref(), pane.compare_left_stack.upcast_ref());
    let after = pane.md_nav.md_scroll.vadjustment().value();
    assert!(
        same_scroller && (after - before).abs() < 0.5,
        "file 1 changed scrollers"
    );
}

#[gtk::test]
fn second_file_reuses_the_open_preview() {
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let body = "# A\n\n[to-c](c.md)\n";
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let label = find_label_text(&pane.md_box, "to-c").expect("the open preview link");
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    assert!(
        widget_is_in(label.upcast_ref(), pane.md_box.upcast_ref()),
        "file 1 keeps the preview that was already open"
    );
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    assert!(
        widget_is_in(label.upcast_ref(), pane.md_box.upcast_ref()),
        "closing the pair puts that same preview back"
    );
}

fn pending_carried_preview() -> (
    EditorPane,
    crate::test_support::TestWindow,
    tempfile::TempDir,
    String,
    gtk::Adjustment,
    f64,
) {
    use gtk::prelude::{AdjustmentExt, TextBufferExt};

    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let body = long_markdown("first");
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let adj = pane.md_nav.md_scroll.vadjustment();
    crate::test_support::pump_until("the first preview is painted and scrollable", || {
        !pane.md_nav.scroll_hold.get() && adj.upper() > adj.page_size() + 120.0
    });

    let updated = format!("{body}\n## Another heading\n\nMore text.\n");
    pane.live().set_text(&updated);
    pane.md_nav.fill_scroll.set(PreviewFillScroll::Top);
    pane.paint_markdown_preview();
    assert!(pane.md_nav.scroll_hold.get(), "preview fill is not pending");
    adj.set_value(120.0);
    let saved = adj.value();
    assert!(saved > 40.0, "preview was not scrolled");
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &updated,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    (pane, win, tmp, updated, adj, saved)
}

#[gtk::test]
fn pending_preview_fill_does_not_reset_carried_scroll() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let (pane, _win, _tmp, updated, adj, saved) = pending_carried_preview();
    let updated_blocks = crate::preview::markdown::parse_markdown(&updated).len();
    crate::test_support::pump_until("the preview fill and compare slide finish", || {
        pane.md_nav.painted_blocks.borrow().len() == updated_blocks
            && !pane.md_nav.scroll_hold.get()
            && pane.compare_anim.borrow().is_none()
            && !pane.compare_open_pending.get()
    });
    assert!(
        (adj.value() - saved).abs() < 0.5,
        "pending preview fill reset the carried scroll to {} instead of {saved}",
        adj.value()
    );
}

#[gtk::test]
fn pending_carried_preview_restores_after_window_remaps() {
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let (pane, win, _tmp, updated, adj, saved) = pending_carried_preview();
    win.set_visible(false);
    assert!(!pane.md_nav.md_scroll.is_mapped());
    let updated_blocks = crate::preview::markdown::parse_markdown(&updated).len();
    crate::test_support::pump_until("the hidden preview fill finishes", || {
        pane.md_nav.painted_blocks.borrow().len() == updated_blocks
    });
    win.present();
    crate::test_support::pump_until("the preview remaps and finishes layout", || {
        pane.md_nav.md_scroll.is_mapped()
            && !pane.md_nav.scroll_hold.get()
            && pane.compare_anim.borrow().is_none()
            && !pane.compare_open_pending.get()
            && adj.upper() - adj.page_size() >= saved
    });
    assert!(
        (adj.value() - saved).abs() < 0.5,
        "remapping reset the carried scroll to {} instead of {saved}",
        adj.value()
    );
}

#[gtk::test]
fn user_scroll_cancels_pending_carried_preview_scroll() {
    use gtk::prelude::{AdjustmentExt, Cast, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let (pane, _win, _tmp, updated, adj, _) = pending_carried_preview();
    assert!(pane.md_nav.carried_scroll.get().is_some());
    let controllers = pane.md_nav.md_scroll.vscrollbar().observe_controllers();
    let mut emitted = false;
    for index in 0..controllers.n_items() {
        let Some(controller) = controllers.item(index) else {
            continue;
        };
        if let Ok(click) = controller.downcast::<gtk::GestureClick>() {
            if click.button() == 1 {
                click.emit_by_name::<()>("pressed", &[&1_i32, &0.0_f64, &0.0_f64]);
                emitted = true;
            }
        }
    }
    assert!(emitted, "preview scrollbar has no click controller");
    assert!(pane.md_nav.carried_scroll.get().is_none());
    let updated_blocks = crate::preview::markdown::parse_markdown(&updated).len();
    crate::test_support::pump_until("the preview can be scrolled after the fill", || {
        pane.md_nav.painted_blocks.borrow().len() == updated_blocks
            && adj.upper() > adj.page_size() + 100.0
    });
    adj.set_value(75.0);
    crate::test_support::pump_until("the compare slide finishes", || {
        pane.compare_anim.borrow().is_none() && !pane.compare_open_pending.get()
    });
    assert!(
        (adj.value() - 75.0).abs() < 0.5,
        "the old preview offset overrode user scrolling"
    );
}

#[gtk::test]
fn switching_files_cancels_pending_carried_preview_scroll() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let (pane, _win, tmp, _, adj, _) = pending_carried_preview();
    assert!(pane.md_nav.carried_scroll.get().is_some());
    pane.show_file(
        Path::new("c.md"),
        "c.md",
        None,
        "# Another file\n",
        Path::new("c.md"),
        Some(tmp.path()),
    );
    assert!(pane.md_nav.carried_scroll.get().is_none());
    crate::test_support::pump_until("the replacement preview is painted", || {
        pane.md_nav.source.borrow().as_str() == "# Another file\n" && !pane.md_nav.scroll_hold.get()
    });
    assert!(
        adj.value().abs() < 0.5,
        "the old preview offset moved the replacement file"
    );
}

#[gtk::test]
fn second_file_keeps_the_preview_scroll() {
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let mut body = String::from("# Top\n\n");
    for n in 0..60 {
        body.push_str(&format!(
            "Paragraph {n} is long enough to fill the preview column.\n\n"
        ));
    }
    body.push_str("[to-c](c.md)\n");
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let preview = pane.md_nav.md_scroll.clone();
    crate::test_support::pump_until("the open preview can scroll", {
        let preview = preview.clone();
        move || {
            let adj = preview.vadjustment();
            preview.width() > 1 && adj.upper() > adj.page_size() + 120.0
        }
    });
    let adj = pane.md_nav.md_scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value((max * 0.55).clamp(80.0, max));
    let saved = adj.value();
    assert!(
        saved > 40.0,
        "the preview did not leave the top before the second file opened"
    );
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the second file finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    let value = pane.md_nav.md_scroll.vadjustment().value();
    assert!(
        widget_is_in(
            pane.md_nav.md_scroll.upcast_ref(),
            pane.compare_left_stack.upcast_ref()
        ) && (value - saved).abs() < 0.5,
        "the open preview returned to the top at {value} instead of {saved}"
    );
    drop(win);
}

fn long_markdown(mark: &str) -> String {
    let mut body = format!("# Top\n\n[{mark}](c.md)\n\n");
    for n in 0..60 {
        body.push_str(&format!(
            "Paragraph {n} is long enough to fill the preview column.\n\n"
        ));
    }
    body
}

#[gtk::test]
fn reopen_pair_uses_the_scroll_from_the_single_file() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let body = long_markdown("kept-mark");
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let preview = pane.md_nav.md_scroll.clone();
    crate::test_support::pump_until("the open preview can scroll", {
        let preview = preview.clone();
        move || {
            let adj = preview.vadjustment();
            preview.width() > 1 && adj.upper() > adj.page_size() + 120.0
        }
    });
    let adj = pane.md_nav.md_scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value((max * 0.55).clamp(80.0, max));
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the first pair finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("file 1 is alone again", move || {
        pane_wait.pages.visible_child_name().as_deref() == Some("work")
            && pane_wait.current_rel.borrow().as_deref() == Some(Path::new("a.md"))
            && pane_wait.compare_anim.borrow().is_none()
    });
    let adj = pane.md_nav.md_scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    let fresh = (max * 0.2).clamp(0.0, max);
    adj.set_value(fresh);
    let saved = adj.value();
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the same pair opens again", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    let value = pane.md_nav.md_scroll.vadjustment().value();
    assert!(
        widget_is_in(
            pane.md_nav.md_scroll.upcast_ref(),
            pane.compare_left_stack.upcast_ref()
        ) && (value - saved).abs() < 0.5,
        "the second open restored an older pair offset at {value} instead of {saved}"
    );
    drop(win);
}

#[gtk::test]
fn replacing_one_side_scrolls_only_that_side() {
    use gtk::prelude::AdjustmentExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let body = long_markdown("kept-mark");
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let preview = pane.md_nav.md_scroll.clone();
    crate::test_support::pump_until("file 1 can scroll", {
        let preview = preview.clone();
        move || {
            let adj = preview.vadjustment();
            preview.width() > 1 && adj.upper() > adj.page_size() + 120.0
        }
    });
    let adj = pane.md_nav.md_scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value((max * 0.55).clamp(80.0, max));
    let saved = adj.value();
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the pair finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    let held = pane.md_nav.md_scroll.vadjustment().value();
    assert!(
        (held - saved).abs() < 0.5,
        "the first pair left file 1 at {held} instead of {saved}"
    );
    assert!(
        pane.compare_right_md_scroll.vadjustment().value() < 0.5,
        "file 2 did not start at the top"
    );
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("c.md"),
        "c.md",
        None,
        "# C\n",
        Some(tmp.path()),
    );
    let value = pane.md_nav.md_scroll.vadjustment().value();
    let home = widget_is_in(
        pane.md_nav.md_scroll.upcast_ref(),
        pane.compare_left_stack.upcast_ref(),
    );
    assert!(
        pane.file1_preview_scroller_in_pair.get() && home && (value - saved).abs() < 0.5,
        "replacing file 2 moved file 1 to {value} instead of {saved} home={home} flag={}",
        pane.file1_preview_scroller_in_pair.get()
    );
    pane.show_compare_files(
        Path::new("d.md"),
        "d.md",
        None,
        &body,
        Path::new("c.md"),
        "c.md",
        None,
        "# C\n",
        Some(tmp.path()),
    );
    assert!(
        !pane.file1_preview_scroller_in_pair.get()
            && !widget_is_in(
                pane.md_nav.md_scroll.upcast_ref(),
                pane.compare_left_stack.upcast_ref()
            )
            && widget_is_in(
                pane.compare_left_md_scroll.upcast_ref(),
                pane.compare_left_stack.upcast_ref()
            )
            && pane.compare_left_md_scroll.vadjustment().value() < 0.5,
        "replacing file 1 kept the previous file's scroller"
    );
    drop(win);
}

#[gtk::test]
fn split_editor_scroll_stays_on_its_scroller() {
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let body = long_markdown("kept-mark");
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.set_md_view(MdViewMode::Split);
    let editor = pane.file_scroll.clone();
    crate::test_support::pump_until("the editor can scroll", {
        let editor = editor.clone();
        move || {
            let adj = editor.vadjustment();
            editor.width() > 1 && adj.upper() > adj.page_size() + 80.0
        }
    });
    pane.open_top_gen.set(0);
    let adj = pane.file_scroll.vadjustment();
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value((max * 0.45).clamp(40.0, max));
    let saved = adj.value();
    assert!(
        saved > 40.0,
        "the editor did not leave the top before the second file opened, max {max}"
    );
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("split opens the second file", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    let during_adj = pane.file_scroll.vadjustment();
    let during = during_adj.value();
    assert!(
        !widget_is_in(
            pane.file_scroll.upcast_ref(),
            pane.compare_left_stack.upcast_ref()
        ) && (during - saved).abs() < 0.5,
        "opening file 2 moved the editor scroll to {during} instead of {saved} upper={} page={} width={}",
        during_adj.upper(),
        during_adj.page_size(),
        pane.file_scroll.width()
    );
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("split file 1 is alone again", move || {
        pane_wait.pages.visible_child_name().as_deref() == Some("work")
            && pane_wait.compare_anim.borrow().is_none()
    });
    let value = pane.file_scroll.vadjustment().value();
    assert!(
        (value - saved).abs() < 0.5,
        "leaving the pair moved the editor scroll to {value} instead of {saved}"
    );
    drop(win);
}

#[gtk::test]
fn empty_preview_box_paints_again() {
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let body = "# Top\n\n[kept-mark](c.md)\n";
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    assert!(
        find_label_text(&pane.md_box, "kept-mark").is_some(),
        "the open preview painted"
    );
    reparent_children(&pane.md_box, &pane.compare_left_md_box);
    pane.paint_markdown_preview();
    assert!(
        find_label_text(&pane.md_box, "kept-mark").is_some(),
        "the first return to the open file paints its preview"
    );
}

#[gtk::test]
fn kept_side_keeps_its_loaded_text() {
    use gtk::prelude::TextBufferExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let body = "# Top\n\n[kept-mark](c.md)\n\nParagraph fills the preview.\n";
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the second file finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    let text = pane
        .compare_left_buf
        .text(
            &pane.compare_left_buf.start_iter(),
            &pane.compare_left_buf.end_iter(),
            false,
        )
        .to_string();
    assert!(
        text.contains("kept-mark"),
        "the kept file's text stays loaded, buffer is {text:?}"
    );
    drop(win);
}

#[gtk::test]
fn return_to_kept_file_paints_the_preview() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    let mut body = String::from("# Top\n\n[kept-mark](c.md)\n\n");
    for n in 0..40 {
        body.push_str(&format!("Paragraph {n} fills the preview.\n\n"));
    }
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    pane.paint_markdown_preview();
    let kept = find_label_text(&pane.md_box, "kept-mark").expect("the open preview link");
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the second file finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    assert!(
        widget_is_in(kept.upcast_ref(), pane.md_box.upcast_ref())
            && widget_is_in(
                pane.md_nav.md_scroll.upcast_ref(),
                pane.compare_left_stack.upcast_ref()
            ),
        "the open spring rebuilt the kept preview"
    );
    pane.show_file(
        Path::new("c.md"),
        "c.md",
        None,
        "# C\n\n[other](d.md)\n",
        Path::new("c.md"),
        Some(tmp.path()),
    );
    pane.show_file(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("a.md"),
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the original file is the only file", move || {
        pane_wait.pages.visible_child_name().as_deref() == Some("work")
            && pane_wait.current_rel.borrow().as_deref() == Some(Path::new("a.md"))
            && pane_wait.compare_anim.borrow().is_none()
    });
    let painted = find_label_text(&pane.md_box, "kept-mark")
        .expect("the first return to the open file paints its preview");
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        &body,
        Path::new("b.md"),
        "b.md",
        None,
        "# B\n",
        Some(tmp.path()),
    );
    let pane_wait = pane.clone();
    crate::test_support::pump_until("the second open finishes sliding in", move || {
        pane_wait.compare_anim.borrow().is_none() && !pane_wait.compare_open_pending.get()
    });
    assert!(
        widget_is_in(painted.upcast_ref(), pane.md_box.upcast_ref())
            && widget_is_in(
                pane.md_nav.md_scroll.upcast_ref(),
                pane.compare_left_stack.upcast_ref()
            ),
        "the second open rebuilt the kept preview"
    );
    drop(win);
}

#[gtk::test]
fn swapped_preview_link_stays_with_its_column() {
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("a.md"),
        "a.md",
        None,
        "# A\n\n[to-c](c.md)\n",
        Path::new("docs/b.md"),
        "docs/b.md",
        None,
        "# B\n\n[to-d](d.md)\n",
        Some(tmp.path()),
    );
    let original = find_label_text(&pane.compare_left_md_box, "to-c").expect("file 1 link");
    pane.commit_compare_swap();
    let shown = find_label_text(&pane.compare_right_md_box, "to-c").unwrap_or_else(|| {
        panic!(
            "file 2 shows the link that crossed with A. right [{}] left [{}] pending {} modes {:?} {:?}",
            preview_label_texts(&pane.compare_right_md_box),
            preview_label_texts(&pane.compare_left_md_box),
            pane.compare_open_pending.get(),
            pane.compare_side_mode(false),
            pane.compare_side_mode(true),
        )
    });
    assert_ne!(
        original, shown,
        "crossing the documents must not move file 1's link onto file 2"
    );
    assert_eq!(
        pane.compare_right_md_nav.file_rel.borrow().as_deref(),
        Some(Path::new("a.md"))
    );
}

#[gtk::test]
fn duo_plain_text_types_and_markdown_editor_types() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("src/main.rs"),
        "src/main.rs",
        None,
        "fn main() {}\n",
        Path::new("docs/note.md"),
        "docs/note.md",
        None,
        "# Note\n",
        None,
    );
    assert!(
        pane.compare_left_view.is_editable(),
        "a non-Markdown side accepts typing"
    );
    assert!(
        !pane.compare_right_view.is_editable(),
        "Markdown Preview stays read-only"
    );
    pane.set_compare_focus(true);
    pane.choose_md_view(MdViewMode::Editor);
    assert!(
        pane.compare_right_view.is_editable() && pane.compare_right_view.is_cursor_visible(),
        "Markdown Editor on a side accepts typing"
    );
    assert!(
        !pane.compare_left_buf.can_undo(),
        "loading the plain-text file is not an undo step"
    );
    pane.compare_left_view.buffer().insert_at_cursor("x");
    assert!(
        pane.compare_left_buf.can_undo(),
        "a typed character on the plain-text side can be undone"
    );
}

#[test]
fn duo_header_keeps_file_1_while_file_2_tucks() {
    let rest = duo_header_slots(0.0, 800, 800, 8);
    assert_eq!(rest.left_w, 400, "file 1 starts at half");
    assert_eq!(rest.right_x, 400, "file 2 starts at the split");
    assert_eq!(rest.right_w, 400, "file 2 fills the right column");
    let mid = duo_header_slots(0.5, 800, 800, 8);
    assert_eq!(mid.left_w, rest.left_w, "file 1 holds its width");
    assert_eq!(mid.right_x, rest.right_x, "file 2 does not cross the split");
    assert!(mid.right_w < rest.right_w, "file 2 shrinks in its column");
    assert!(
        mid.right_w >= 8,
        "a shown half stays at least the split pad"
    );
    let late = duo_header_slots(0.7, 800, 800, 157);
    assert_eq!(late.left_w, 400);
    assert_eq!(late.right_x, 400);
    assert_eq!(late.right_w, 0, "a half narrower than its children fades");
    assert_eq!(
        late.alloc_w, 400,
        "the faded half still occupies the right column"
    );
    let tucked = duo_header_slots(1.0, 800, 800, 8);
    assert_eq!(tucked.left_w, 400);
    assert_eq!(
        tucked.right_w, 0,
        "file 2's header leaves when the tuck finishes"
    );
    assert_eq!(tucked.alloc_w, 400, "a finished tuck is not a 0×0 box");
}

#[test]
fn compare_markdown_link_uses_the_half_that_was_clicked() {
    const EDITOR: &str = include_str!("editor.rs");
    let connect = EDITOR
        .find("fn connect_open_path")
        .expect("connect_open_path");
    let body = &EDITOR[connect..connect + 900];
    assert!(
        body.contains("bind_compare_link(false") && body.contains("bind_compare_link(true"),
        "each compare half follows its own Markdown link"
    );
}

#[test]
fn duo_right_half_hides_before_the_header_allocates() {
    const EDITOR: &str = include_str!("editor.rs");
    let note = EDITOR.find("fn note_compare_slide_progress").expect("note");
    let end = EDITOR[note..].find("fn clear_compare_page").expect("clear");
    let body = &EDITOR[note..note + end];
    let sync = body.find("sync_duo_right_half").expect("sync");
    let alloc = body.find("queue_allocate").expect("allocate");
    assert!(
        sync < alloc,
        "file 2's half fades before the header allocates"
    );
    let apply = EDITOR.find("fn apply_duo_right_half").expect("apply");
    let apply_body = &EDITOR[apply..apply + 700];
    assert!(
        apply_body.contains("set_opacity"),
        "a closed right half fades instead of being hidden"
    );
}

#[test]
fn duo_toolbar_rule_sits_on_the_pane_split() {
    const EDITOR: &str = include_str!("editor.rs");
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    assert!(
        EDITOR.contains("compare-duo-rule"),
        "the duo header draws the pane split"
    );
    assert!(
        CSS.contains(".compare-duo-rule"),
        "the toolbar rule uses the pane-rule color"
    );
    assert_eq!(
        duo_toolbar_rule_x(400),
        399,
        "the line is the right edge of the left half, same as pane-rule-start"
    );
}

#[test]
fn duo_header_follows_a_split_resize() {
    assert!(
        duo_header_follows_split(true, true),
        "a duo header places again after the file split changes width"
    );
    assert!(
        !duo_header_follows_split(false, true),
        "a single file does not place the duo halves"
    );
    assert!(
        !duo_header_follows_split(true, false),
        "an unchanged split does not place the header again"
    );
}

#[test]
fn duo_outer_edge_uses_the_header_pad_only() {
    assert_eq!(
        duo_half_pads(false, DUO_EDGE_PAD_PX),
        (0, DUO_EDGE_PAD_PX),
        "file 1 pads the split, not the left edge"
    );
    assert_eq!(
        duo_half_pads(true, DUO_EDGE_PAD_PX),
        (DUO_EDGE_PAD_PX, 0),
        "file 2 pads the split, not the right edge"
    );
    assert_eq!(
        duo_half_pads_for_travel(false, DUO_EDGE_PAD_PX, 0.0),
        (0, DUO_EDGE_PAD_PX)
    );
    assert_eq!(
        duo_half_pads_for_travel(true, DUO_EDGE_PAD_PX, 0.0),
        (DUO_EDGE_PAD_PX, 0)
    );
    assert_eq!(
        duo_half_pads_for_travel(false, DUO_EDGE_PAD_PX, 1.0),
        (DUO_EDGE_PAD_PX, 0),
        "file 1's pad follows it onto the center when it sits on the right"
    );
    assert_eq!(
        duo_half_pads_for_travel(true, DUO_EDGE_PAD_PX, 1.0),
        (0, DUO_EDGE_PAD_PX),
        "file 2's pad follows it onto the center when it sits on the left"
    );
}

#[test]
fn duo_edge_pad_is_the_same_on_the_split_and_the_outer_edges() {
    let mark = DuoMark::current();
    let half = 280;
    let preview = mark.layout(half, true);
    let editor = mark.layout(half, false);
    assert_eq!(mark.edge_pad, 8, "each half edge uses the column-bar pad");
    assert!(
        mark.peek_toward_name,
        "the rest peek sits toward the name, not in the gutter"
    );
    assert_eq!(
        preview.rest_end,
        half - mark.edge_pad,
        "file 1's visible circle stops one pad short of the split"
    );
    assert_eq!(
        editor.rest_end,
        half - mark.edge_pad,
        "Editor uses that same outer edge"
    );
    assert_eq!(
        preview.rest_x,
        preview.rest_end - MODE_BUTTON_PX - MODE_PEEK_PX,
        "the peek is on the name side of the visible circle"
    );
}

#[test]
fn duo_name_stays_compact_and_list_starts_at_that_name() {
    let mark = DuoMark::current();
    let half = 280;
    let preview = mark.layout(half, true);
    let editor = mark.layout(half, false);
    assert_eq!(
        preview.rest_end,
        half - mark.edge_pad,
        "Preview stops one pad short of the split"
    );
    assert_eq!(
        editor.rest_end,
        half - mark.edge_pad,
        "Editor stops on that same edge"
    );
    assert!(
        mark.name_compact,
        "the name and chevron stay one compact control"
    );
    assert_eq!(
        duo_list_from_width(120, 40, true),
        120,
        "the duo Worklist starts at the name width, not the hidden single-file slot"
    );
}

#[test]
fn duo_mark_number_matches_versions_and_cluster_grows_toward_the_name() {
    let mark = DuoMark::current();
    let half = 280;
    let lay = mark.layout(half, true);
    assert_eq!(
        lay.number_px, VERSIONS_CIRCLE_PX,
        "the duo number matches the Versions circle"
    );
    assert!(
        lay.number_is_label && mark.number_matches_versions_circle(),
        "the number stays a label, matches Versions, and is centered on the heading"
    );
    assert_eq!(
        mark.preview_rest_inset(true),
        0,
        "Preview uses the same right edge as Editor"
    );
    assert_eq!(
        lay.rest_end,
        half - mark.edge_pad,
        "the visible circle stops one pad short of the half edge in Preview"
    );
    assert_eq!(
        mark.layout(half, false).rest_end,
        half - mark.edge_pad,
        "the visible circle stops one pad short of the half edge in Editor"
    );
    assert!(
        lay.grown_x < lay.rest_x && lay.grown_end == lay.rest_end,
        "growth moves toward the name and the Editor end stays put, grown_x={} rest_x={} grown_end={} rest_end={}",
        lay.grown_x,
        lay.rest_x,
        lay.grown_end,
        lay.rest_end
    );
    assert!(
        lay.rest_x >= 0
            && lay.grown_x >= 0
            && lay.rest_end == half - mark.edge_pad
            && lay.grown_end <= half,
        "Preview-selected rest position stays inside the half, rest=({},{}) grown=({},{}) half={}",
        lay.rest_x,
        lay.rest_end,
        lay.grown_x,
        lay.grown_end,
        half
    );
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    let list = css_block(CSS, "\n.compare-pick-badge {");
    assert!(
        list.contains(&format!("min-width: {FILE_LIST_BADGE_PX}px"))
            && list.contains("font-size: 11px"),
        "the Files-list badge stays 16px, got {list}"
    );
    assert!(
        !list.contains("min-width: 34px"),
        "the list badge must not take the Versions diameter"
    );
    let duo = css_block(CSS, ".compare-duo-half .compare-pick-badge {");
    assert!(
        duo.contains("min-width: 34px")
            && duo.contains("min-height: 34px")
            && duo.contains("padding: 0")
            && duo.contains("border-radius: 999px"),
        "the duo number copies the Versions circle, got {duo}"
    );
    let sizer = css_block(CSS, ".compare-duo-mode-sizer {");
    assert!(
        sizer.contains(&format!("min-width: {}px", MODE_BUTTON_PX + MODE_PEEK_PX)),
        "the duo cluster rests at one checked button plus one peek, got {sizer}"
    );
    let grown = css_block(CSS, ".compare-duo-mode-sizer:hover,");
    assert!(
        grown.contains(&format!("min-width: {}px", MODE_BUTTON_PX + MODE_BUTTON_PX)),
        "hover reserves both buttons so growth stays inside the half, got {grown}"
    );
    const EDITOR: &str = include_str!("editor.rs");
    assert!(
        EDITOR.contains("DuoMark::current()"),
        "the half reads the duo mark"
    );
    assert!(
        EDITOR.contains("compare-duo-mode-sizer"),
        "the mode cluster has an end-anchored sizer"
    );
    assert!(
        EDITOR.contains("set_margin_end(DuoMark::current().preview_rest_inset("),
        "the cluster end margin is the shared rest inset"
    );
    assert!(
        EDITOR.contains("compare-duo-gap"),
        "spare width sits between the name and the mode cluster"
    );
    assert!(
        EDITOR.contains("duo_list_from_width"),
        "the duo Worklist starts at the name width"
    );
    assert!(
        EDITOR.contains("half.set_halign(gtk::Align::Fill)"),
        "the half fills its column"
    );
    assert!(
        EDITOR.contains("mode_sizer.set_halign(gtk::Align::End)"),
        "the cluster packs at the end of the half"
    );
}

fn css_block<'a>(css: &'a str, opener: &str) -> &'a str {
    let start = css.find(opener).expect(opener);
    let rest = &css[start..];
    let end = rest.find('}').expect("rule end");
    &rest[..=end]
}

#[test]
fn duo_side_replace_skips_the_open_spring_and_tools_keeps_editor() {
    let plan = DuoKeep::after_side_replace(MdViewMode::Editor, true, true);
    assert!(
        !plan.play_open_spring,
        "a one-side replace does not play the open spring"
    );
    assert_eq!(
        plan.kept,
        MdViewMode::Editor,
        "the untouched pane keeps Editor"
    );
    assert_eq!(
        plan.opened,
        MdViewMode::Preview,
        "the new Markdown file starts in Preview"
    );
    assert_eq!(
        plan.tools_page,
        MdViewMode::Editor,
        "Tools open leaves Editor"
    );
    let plain = DuoKeep::after_side_replace(MdViewMode::Editor, false, true);
    assert_eq!(
        plain.opened,
        MdViewMode::Editor,
        "a plain text file stays an editor"
    );
    assert_eq!(
        plain.kept,
        MdViewMode::Editor,
        "the untouched pane keeps Editor when the new file is plain text"
    );
}

#[test]
fn duo_half_name_is_the_worklist_without_a_hamburger() {
    let chrome = DuoHalfChrome::current();
    assert!(
        chrome.name_opens_worklist && !chrome.separate_worklist_button,
        "the file name is the Worklist, got separate={}",
        chrome.separate_worklist_button
    );
    assert!(!chrome.hamburger, "the hamburger is gone");
    assert!(
        chrome.modes_one_cluster,
        "Viewer and Editor are one cluster"
    );
    let next = duo_pick_paths(
        Path::new("a.txt"),
        Path::new("b.txt"),
        true,
        Path::new("c.txt"),
    );
    assert_eq!(
        next,
        Some((PathBuf::from("a.txt"), PathBuf::from("c.txt"))),
        "file 2's pick replaces only file 2"
    );
    assert!(
        duo_pick_paths(
            Path::new("a.txt"),
            Path::new("b.txt"),
            true,
            Path::new("a.txt"),
        )
        .is_none(),
        "picking the other open file does nothing"
    );
    assert!(
        compare_open_resets_side(false, None, false, false)
            && compare_open_resets_side(false, None, true, false),
        "a new pair resets both sides"
    );
    assert!(
        !compare_open_resets_side(true, None, false, false),
        "the same pair keeps its scroll"
    );
    assert!(
        compare_open_resets_side(false, Some(true), true, false)
            && !compare_open_resets_side(false, Some(true), false, false),
        "replacing file 2 leaves file 1's scroll"
    );
    assert!(
        !compare_open_resets_side(false, None, false, true)
            && compare_open_resets_side(false, None, true, true),
        "opening a second file resets only the new side"
    );
    assert!(
        !compare_kept_side_streams(true, true),
        "a kept side does not start another stream"
    );
}

#[test]
fn duo_header_compare_uses_shared_header_without_per_file_bar() {
    let plan = CompareHeaderPlan::current();
    assert!(
        plan.uses_shared_header(),
        "compare open uses the shared file header, got shared={} per_file_bar={}",
        plan.uses_shared_header(),
        plan.uses_per_file_bar()
    );
    assert!(
        !plan.uses_per_file_bar(),
        "compare open does not use a per-file bar"
    );
}

#[test]
fn duo_load_spring_starts_before_full_buffer_and_markdown() {
    let plan = CompareOpenPlan::current();
    assert!(
        plan.defers_remainder_and_markdown(),
        "spring starts before the full buffer and before either Markdown tree, got {:?}",
        plan.steps()
    );
    assert!(
        !spring_starts_after_full_text(),
        "spring starts before the full buffer and before either Markdown tree"
    );
}

#[test]
fn maximize_hides_the_file_header_before_the_margin_floor() {
    const SLIDE: &str = include_str!("../tools/slide.rs");
    assert!(SLIDE.contains("tools_column_below_header"));
    assert!(!SLIDE.contains("(width - inset).max(1)"));
    const EDITOR: &str = include_str!("editor.rs");
    assert!(EDITOR.contains("fn sync_header_for_tools_cover"));
    assert!(EDITOR.contains("tools_column_below_header(remain)"));
}

#[test]
fn resize_drag_holds_both_documents_until_it_settles() {
    const EDITOR: &str = include_str!("editor.rs");
    let note = EDITOR.find("fn note_window_resize").expect("resize");
    let note_body = &EDITOR[note..];
    let note_body = &note_body[..note_body.find("pub(crate) fn shows").expect("shows")];
    assert!(
        note_body.contains("timeout_add_local"),
        "a drag waits until the size stays still"
    );
    let timeout_at = note_body.find("timeout_add_local").expect("timeout");
    let idle_at = note_body.find("idle_add_local_once").expect("idle reflow");
    assert!(
        timeout_at < idle_at,
        "the heavy reflow runs after the new size can paint"
    );
    assert!(EDITOR.contains("park_preview_window"));
    assert!(
        EDITOR.contains("if !drag.get()"),
        "Tools cover must not park preview blocks"
    );
    assert!(EDITOR.contains("tools_slide_at_rest(progress)"));
    assert!(EDITOR.contains("reveal_parked_previews"));
    assert!(!EDITOR.contains("compare_left_preview_hold.pin()"));
    assert!(EDITOR.contains("set_hhomogeneous(false)"));
    assert!(EDITOR.contains("set_vhomogeneous(false)"));
    const HOST: &str = include_str!("../../../../app/window/tools_host.rs");
    let width = HOST.find("fn sync_tools_pane_width").expect("width");
    let width_body = &HOST[width..];
    let width_body = &width_body[..width_body.find("fn start_tools_width_sync").expect("tick")];
    assert!(
        !width_body.contains("window_resize_in_progress"),
        "Tools keeps its share of the width while the window moves"
    );
    assert!(width_body.contains("set_max_sidebar_width"));
}

#[test]
fn preview_pages_measure_only_the_visible_child() {
    const EDITOR: &str = include_str!("editor.rs");
    let pages = EDITOR
        .find("let pages = gtk::Stack::new();")
        .expect("pages");
    let body = &EDITOR[pages..];
    let body = &body[..body.find("pages.add_named").expect("first page")];
    assert!(
        body.contains("pages.set_hhomogeneous(false);"),
        "the preview stack still sizes its width from the visible page"
    );
    assert!(
        body.contains("pages.set_vhomogeneous(false);"),
        "a hidden preview page must not set the window height"
    );
}

#[test]
fn preview_live_window_is_two_screens() {
    assert!(preview_block_in_live_window(0.0, 10.0, 0.0, 100.0));
    assert!(preview_block_in_live_window(140.0, 10.0, 0.0, 100.0));
    assert!(
        !preview_block_in_live_window(200.0, 10.0, 0.0, 100.0),
        "a block past the extra half screen waits until the size settles"
    );
    assert!(
        preview_block_in_live_window(40.0, 20.0, 100.0, 100.0),
        "half a screen above the scroll position stays live"
    );
}

#[test]
fn duo_swap_exchanges_the_columns() {
    let (left_x, right_x) = md_split::duo_swap_origins(0.0, 1000);
    assert_eq!((left_x, right_x), (0, 500));
    let (left_x, right_x) = md_split::duo_swap_origins(1.0, 1000);
    assert_eq!((left_x, right_x), (500, 0));
    assert_eq!(duo_swap_travel(1.0, 500), 500);
    assert_eq!(duo_swap_travel(0.0, 500), 0);
    let (left, right) = md_split::duo_swap_paths(Path::new("a.rs"), Path::new("b.rs"));
    assert_eq!(left, Path::new("b.rs"));
    assert_eq!(right, Path::new("a.rs"));
    const EDITOR: &str = include_str!("editor.rs");
    let paint_at = EDITOR.find("fn paint_compare_swap").expect("paint");
    let paint_body = &EDITOR[paint_at..];
    let paint_body = &paint_body[..paint_body.find("fn commit_compare_swap").expect("commit")];
    assert!(
        !paint_body.contains("badge.set_margin_start(-"),
        "a negative margin stretches the number circle"
    );
    assert!(EDITOR.contains("fn swap_compare_sides"));
    assert!(EDITOR.contains("compare_swap_tuck"));
    let allowed = EDITOR.find("fn compare_swap_allowed").expect("allowed");
    let allowed_body = &EDITOR[allowed..];
    let allowed_body = &allowed_body[..allowed_body.find("fn restore_swap_tuck").expect("tuck")];
    assert!(
        !allowed_body.contains("compare_layout.progress()"),
        "Tools open must not refuse the swap"
    );
    const TREE: &str = include_str!("../ui/files_tree.rs");
    assert!(TREE.contains("fn tucked_compare_right"));
    assert!(TREE.contains("tucked_file_row_dims"));
    assert!(TREE.contains("fn sync_tucked_file_dim"));
    const HOST: &str = include_str!("../../../../app/window/tools_host.rs");
    assert!(
        HOST.contains("sync_tucked_file_dim"),
        "opening or closing Tools repaints the tucked file dim"
    );
    assert!(EDITOR.contains("bar.badge.add_controller"));
    assert!(EDITOR.contains("commit_compare_swap"));
    let commit_at = EDITOR.find("fn commit_compare_swap").expect("commit");
    let commit_body = &EDITOR[commit_at..];
    let commit_body = &commit_body[..commit_body.find("fn clear_compare_page").expect("clear")];
    assert!(
        !commit_body.contains("load_file("),
        "a swap keeps the text already on screen"
    );
    const WINDOW: &str = include_str!("../ui/files_tree.rs");
    assert!(WINDOW.contains("fn note_duo_swap"));
    let note_at = WINDOW.find("fn note_duo_swap").expect("note");
    let note_body = &WINDOW[note_at..];
    let note_body = &note_body[..note_body
        .find("pub(crate) fn show_tree_compare_files")
        .expect("show")];
    assert!(
        !note_body.contains("load_file_head"),
        "the list marks change without reading the files"
    );
}

#[gtk::test]
fn compare_swap_keeps_each_documents_text() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("src/left.rs"),
        "./src/left.rs",
        None,
        "left-body\n",
        Path::new("src/right.rs"),
        "./src/right.rs",
        None,
        "right-body\n",
        None,
    );
    pane.commit_compare_swap();
    let left = pane
        .compare_left_buf
        .text(
            &pane.compare_left_buf.start_iter(),
            &pane.compare_left_buf.end_iter(),
            false,
        )
        .to_string();
    let right = pane
        .compare_right_buf
        .text(
            &pane.compare_right_buf.start_iter(),
            &pane.compare_right_buf.end_iter(),
            false,
        )
        .to_string();
    assert_eq!(left, "right-body\n");
    assert_eq!(right, "left-body\n");
    assert_eq!(
        pane.compare_paths(),
        Some((PathBuf::from("src/right.rs"), PathBuf::from("src/left.rs")))
    );
    assert_eq!(
        pane.compare_left_bar.title.text().as_str(),
        "./src/right.rs"
    );
    assert_eq!(
        pane.compare_right_bar.title.text().as_str(),
        "./src/left.rs"
    );
    assert_eq!(pane.compare_left_bar.badge.text().as_str(), "1");
    assert_eq!(pane.compare_right_bar.badge.text().as_str(), "2");
}

#[test]
fn worklist_pick_keeps_the_open_file_name() {
    const EDITOR: &str = include_str!("editor.rs");
    let compare = EDITOR
        .find("pub(crate) fn show_compare_files")
        .expect("show_compare_files");
    let compare_body = &EDITOR[compare..];
    let compare_body = &compare_body[..compare_body
        .find("fn paint_compare_open_text")
        .expect("paint")];
    assert!(
        !compare_body.contains("set_path_header(\"\", None)"),
        "opening a pair must not paint the idle Worklist label"
    );
    let show = EDITOR.find("pub(crate) fn show_file(").expect("show_file");
    let show_body = &EDITOR[show..];
    let show_body = &show_body[1..];
    let show_body = &show_body[..show_body.find("pub(crate) fn ").expect("next fn")];
    let path_at = show_body.find("set_path_header").expect("path");
    let clear_at = show_body.find("clear_compare_page").expect("clear");
    assert!(
        path_at < clear_at,
        "the new path is painted before the shared header is revealed"
    );
    let restore = EDITOR.find("fn restore_worklist_button").expect("restore");
    let restore_body = &EDITOR[restore..];
    let restore_body = &restore_body[..restore_body.find("fn play_edited_frame").expect("play")];
    assert!(
        restore_body.contains("duo_open_label"),
        "closing Worklist on two files keeps that half's name"
    );
    assert!(restore_body.contains("header_path"));
}

#[test]
fn duo_open_settles_compare_motion_before_paint_compare_open_text() {
    const EDITOR: &str = include_str!("editor.rs");
    let start = EDITOR
        .find("fn show_compare_files")
        .expect("show_compare_files");
    let end = EDITOR[start..]
        .find("fn paint_compare_open_text")
        .expect("paint_compare_open_text");
    let body = &EDITOR[start..start + end];
    let paint = body.find("paint_compare_open_text").expect("paint call");
    let settle = body.find("settle_width_motion(WidthMotion::Compare, true)");
    assert!(
        settle.is_some_and(|at| at < paint),
        "settle_width_motion(WidthMotion::Compare, true) must occur before paint_compare_open_text"
    );
}

#[test]
fn duo_reflow_wrap_holds_while_motion_runs_once_at_settle() {
    let mut motion = WidthMotionSet::default();
    assert!(
        !motion.note(WidthMotion::Tools, true),
        "wrap must not run while motion is in progress"
    );
    assert!(
        !motion.note(WidthMotion::Compare, true),
        "a second motion keeps wrap held"
    );
    assert!(
        !motion.note(WidthMotion::Tools, false),
        "wrap waits until the last motion stops"
    );
    assert!(
        motion.note(WidthMotion::Compare, false),
        "the last motion to stop wraps once"
    );
    assert!(
        !motion.note(WidthMotion::Resize, true),
        "window resize is its own motion"
    );
    assert!(
        !motion.note(WidthMotion::Compare, true),
        "resize and compare overlap"
    );
    assert!(
        !motion.note(WidthMotion::Resize, false),
        "compare is still moving after resize settles"
    );
    assert!(
        motion.note(WidthMotion::Compare, false),
        "wrap runs once when the last motion settles"
    );
    assert!(
        !motion.note(WidthMotion::Tools, false),
        "a settle with nothing moving does not wrap again"
    );
}

/// Which part of a compare-parked Files row is dimmed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ParkedRowDim {
    /// Name and number badge fade.
    Text,
    /// Selected accent background fades. Name and badge stay full.
    Selection,
}

/// Text dim when the name or badge fades. Selection dim when only the selected accent fades.
fn parked_row_dim(css: &str) -> ParkedRowDim {
    let mut text_dim = false;
    let mut selection_dim = false;
    let mut unselected_dim = false;
    for block in css.split('}') {
        let Some((selector, body)) = block.rsplit_once('{') else {
            continue;
        };
        if !selector.contains("compare-parked") {
            continue;
        }
        let names =
            selector.contains(".commit-file-name") || selector.contains(".compare-pick-badge");
        let selected = selector.contains(".selected");
        if names && body.contains("opacity:") {
            text_dim = true;
        }
        if !names && !selected && (body.contains("opacity:") || body.contains("background-color:"))
        {
            unselected_dim = true;
        }
        if selected
            && !names
            && body.contains("background-color: alpha(@accent_bg_color,")
            && !body.contains("opacity:")
        {
            selection_dim = true;
        }
    }
    if selection_dim && !text_dim && !unselected_dim {
        ParkedRowDim::Selection
    } else {
        ParkedRowDim::Text
    }
}

#[test]
fn compare_parked_selected_row_dims_selection_background_not_name() {
    const CSS: &str = include_str!("../../../../../data/theme-selector.css");
    assert_eq!(
        parked_row_dim(CSS),
        ParkedRowDim::Selection,
        "a parked selected Files row dims the selection background and keeps the name and badge full color"
    );
    let parked = css_block(
        CSS,
        "list.repo-tree > row.commit-file.selected.compare-parked {",
    );
    assert!(
        parked.contains("background-color: alpha(@accent_bg_color, 0.45)")
            && !parked.contains("opacity:"),
        "the selected parked row fades the accent background, got {parked}"
    );
    assert!(
        !CSS.contains("row.commit-file.compare-parked .commit-file-name")
            && !CSS.contains("row.commit-file.compare-parked .compare-pick-badge"),
        "the parked name and badge are not faded"
    );
    assert!(
        !CSS.contains("list.repo-tree > row.commit-file.compare-parked {"),
        "an unselected parked row is not dimmed"
    );
    let ignored = css_block(CSS, "list.repo-tree .commit-file-name.files-ignored {");
    assert!(
        ignored.contains("opacity: 0.55"),
        "ignored names stay dimmed, got {ignored}"
    );
    let warning = css_block(CSS, "list.repo-tree .commit-file-name.files-uncommitted {");
    assert!(
        warning.contains("color: @warning_color") && !warning.contains("opacity:"),
        "an uncommitted name keeps its warning color at full strength, got {warning}"
    );
}

/// The drop signal's first argument is a `GValue`, so the URI is boxed.
fn emit_markdown_drop(target: &gtk::DropTarget, uri: &str, x: f64, y: f64) -> bool {
    use gtk::glib::object::ObjectExt;
    use gtk::glib::value::ToValue;
    let boxed = gtk::glib::BoxedValue(uri.to_value());
    target.emit_by_name("drop", &[&boxed, &x, &y])
}

fn markdown_drop_target(view: &sourceview5::View) -> gtk::DropTarget {
    use gtk::gio::prelude::ListModelExt;
    use gtk::prelude::WidgetExt;
    let model = view.observe_controllers();
    for index in 0..model.n_items() {
        if let Some(target) = model
            .item(index)
            .and_then(|item| item.downcast::<gtk::DropTarget>().ok())
        {
            return target;
        }
    }
    panic!("markdown editor drop target");
}

/// Widget coordinates of the character at `offset`.
fn window_of_offset(view: &sourceview5::View, offset: i32) -> (f64, f64) {
    use gtk::prelude::{TextBufferExt, TextViewExt};
    let iter = view.buffer().iter_at_offset(offset);
    let rect = view.iter_location(&iter);
    let y = rect.y() + rect.height().max(1) / 2;
    let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, rect.x() + 1, y);
    (f64::from(x), f64::from(y))
}

#[gtk::test]
fn markdown_file_drop_lands_at_the_pointer_not_the_old_caret() {
    use gtk::prelude::{TextBufferExt, TextViewExt};

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    let dropped = root.join("other.md");
    std::fs::write(&dropped, "other\n").expect("other");
    let body = "alpha line at the top\n\nomega line at the bottom\n";
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(
        Path::new("note.md"),
        "note.md",
        None,
        body,
        Path::new("note.md"),
        Some(root),
    );
    pane.choose_md_view(MdViewMode::Editor);
    let view = pane.view.clone();
    crate::test_support::pump_until(
        "the markdown editor lays out more than one line",
        move || {
            use gtk::prelude::{TextBufferExt, TextViewExt, WidgetExt};
            if !view.is_mapped() || view.height() < 100 {
                return false;
            }
            let buf = view.buffer();
            let start_y = view.iter_location(&buf.start_iter()).y();
            let end_y = view.iter_location(&buf.end_iter()).y();
            end_y > start_y
        },
    );
    let view = pane.view.clone();
    let scroll = pane.file_scroll.clone();
    let open_top = pane.open_top_gen.clone();
    crate::test_support::pump_until("the new file stops pinning the scroll", move || {
        use gtk::prelude::AdjustmentExt;
        if open_top.get() != 0 || scroll.vadjustment().value() > 0.5 {
            return false;
        }
        let (_, y) = window_of_offset(&view, 0);
        y >= 0.0
    });
    let buf = pane.view.buffer();
    let end_at = buf.end_iter().offset();
    let end = buf.end_iter();
    buf.place_cursor(&end);
    let view = pane.view.clone();
    let scroll = pane.file_scroll.clone();
    let drop_at = std::rc::Rc::new(std::cell::Cell::new((0.0_f64, 0.0_f64)));
    let drop_slot = std::rc::Rc::clone(&drop_at);
    let mut scroll_stuck = false;
    crate::test_support::pump_until(
        "the caret stays at the bottom while the top line stays on screen",
        move || {
            use gtk::prelude::{AdjustmentExt, TextBufferExt};
            let adj = scroll.vadjustment();
            if adj.value() > 0.5 {
                adj.set_value(0.0);
                scroll_stuck = false;
                return false;
            }
            // The adjustment change is visible only on a later call.
            if !scroll_stuck {
                scroll_stuck = true;
                return false;
            }
            if view.buffer().cursor_position() != end_at {
                return false;
            }
            let (x, y) = window_of_offset(&view, 0);
            if y < 0.0 {
                return false;
            }
            drop_slot.set((x, y));
            true
        },
    );
    let (x, y) = drop_at.get();
    assert_eq!(
        pane.view.buffer().cursor_position(),
        end_at,
        "the caret starts at the bottom of the buffer"
    );
    assert!(y >= 0.0, "the top line is on screen at {x},{y}");
    let (bottom_x, bottom_y) = window_of_offset(&pane.view, 23);
    assert!(
        bottom_y > y,
        "the bottom line window y {bottom_y} is not below the top {y}"
    );
    let (bx, by) = pane.view.window_to_buffer_coords(
        gtk::TextWindowType::Widget,
        bottom_x as i32,
        bottom_y as i32,
    );
    let bottom_at = drop_caret_iter(&pane.view, bx, by).offset();
    assert!(
        bottom_at >= 23,
        "bottom coordinates {bottom_x},{bottom_y} mapped to offset {bottom_at}"
    );
    let target = markdown_drop_target(&pane.view);
    let uri = gtk::gio::File::for_path(&dropped).uri();
    let accepted = emit_markdown_drop(&target, uri.as_str(), x, y);
    assert!(accepted, "a markdown editor accepts the file drop");
    let link = "[other.md](other.md)";
    let text = pane.buffer_text();
    let at = text.find(link).map(|offset| offset as i32).unwrap_or(-1);
    assert_eq!(
        at, 0,
        "drop at {x},{y} with the caret at {end_at} landed at offset {at}: {text:?}"
    );
    assert!(pane.can_undo(), "the drop is one undo step");
    pane.edit_undo();
    assert_eq!(pane.buffer_text(), body);
    assert!(!pane.can_undo(), "undo removes only the dropped link");
    drop(win);
}

#[gtk::test]
fn picture_blank_drop_and_nested_target_open_in_the_preview() {
    let helper = include_str!("../markdown/helper.rs");
    let blank = helper.contains("markdown_image(\"image\", \"path\")");
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    std::fs::create_dir_all(root.join("src/ui")).expect("nest");
    std::fs::create_dir_all(root.join("docs")).expect("docs");
    let png = root.join("docs/Screenshot.png");
    std::fs::write(&png, tiny_png()).expect("png");
    let from = Path::new("src/ui/note.md");
    let body = "note\n";
    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(from, "src/ui/note.md", None, body, from, Some(root));
    pane.choose_md_view(MdViewMode::Editor);
    let view = pane.view.clone();
    crate::test_support::pump_until("the markdown editor can take a picture drop", move || {
        view.is_editable()
    });
    let target = markdown_drop_target(&pane.view);
    let uri = gtk::gio::File::for_path(&png).uri();
    let accepted = emit_markdown_drop(&target, uri.as_str(), 4.0, 4.0);
    let text = pane.buffer_text();
    let image = text.contains("![Screenshot](");
    let link = text.contains("[Screenshot.png](");
    let dest = text
        .split_once("](")
        .and_then(|(_, rest)| rest.split_once(')').map(|(dest, _)| dest.to_string()));
    let opens = dest.as_deref().is_some_and(|dest| {
        crate::markdown::paths::resolve_md_image(root, from, dest).is_some()
            && dest == "../../docs/Screenshot.png"
    });
    pane.choose_md_view(MdViewMode::Preview);
    let md_box = pane.md_box.clone();
    crate::test_support::pump_until("dropped nested picture paints in the preview", move || {
        preview_picture_count(&md_box) == 1
    });
    let machine = root
        .to_str()
        .is_some_and(|abs| text.contains(abs) || text.contains("/home"));
    assert!(
        blank && accepted && image && !link && opens && !machine,
        "blank {blank} accepted {accepted} image {image} link {link} opens {opens} machine {machine} text {text:?}"
    );
    drop(win);
}

#[gtk::test]
fn preview_paints_a_picture_written_as_dotdot_climb_to_screenshot() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = tmp.path().join("repo");
    std::fs::create_dir_all(repo.join("docs")).expect("docs");
    std::fs::write(repo.join("Screenshot.png"), sample_png(120, 80)).expect("in-repo png");
    std::fs::write(repo.join("docs/Screenshot.png"), sample_png(120, 80)).expect("docs png");
    std::fs::write(tmp.path().join("outside.png"), sample_png(120, 80)).expect("outside png");
    let prose = (0..60)
        .map(|i| format!("Paragraph {i} with enough prose lines to scroll past the viewport.\n"))
        .collect::<Vec<_>>()
        .join("\n");
    let from = Path::new("docs/note.md");
    let body = format!(
        "# Note\n\n![Screenshot](../../Screenshot.png)\n\n![Outside](../../outside.png)\n\n{prose}"
    );
    std::fs::write(repo.join(from), &body).expect("note");

    let pane = EditorPane::new(None);
    let win = present_editor(&pane);
    pane.show_file(from, "docs/note.md", None, &body, from, Some(&repo));
    let md_box = pane.md_box.clone();
    crate::test_support::pump_until(
        "the preview paints and allocates the in-repository ../../Screenshot.png picture",
        move || {
            preview_picture_count(&md_box) == 1
                && first_picture_size(&md_box).is_some_and(|(w, h)| w >= 80 && h >= 50)
        },
    );
    assert_eq!(
        preview_picture_count(&pane.md_box),
        1,
        "in-repository ../../Screenshot.png paints a gtk::Picture while ../../outside.png stays refused"
    );

    let readme_rel = Path::new("README.md");
    let readme_body = format!("# Git Manager\n\n![Screenshot](docs/Screenshot.png)\n\n{prose}");
    std::fs::write(repo.join(readme_rel), &readme_body).expect("readme");
    pane.show_file(
        readme_rel,
        "README.md",
        None,
        &readme_body,
        readme_rel,
        Some(&repo),
    );
    let md_box = pane.md_box.clone();
    crate::test_support::pump_until(
        "root README.md paints and allocates docs/Screenshot.png in a scrollable document",
        move || {
            preview_picture_count(&md_box) == 1
                && first_picture_size(&md_box).is_some_and(|(w, h)| w >= 80 && h >= 50)
        },
    );
    let (pic_w, pic_h) = first_picture_size(&pane.md_box).expect("picture in README.md");
    assert!(
        pic_w >= 80 && pic_h >= 50,
        "README.md picture has non-zero allocated size, got {pic_w}x{pic_h}"
    );
    drop(win);
}

fn first_picture_size(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> Option<(i32, i32)> {
    use gtk::prelude::{Cast, WidgetExt};
    let widget = widget.upcast_ref::<gtk::Widget>();
    if let Some(picture) = widget.downcast_ref::<gtk::Picture>() {
        return Some((picture.width(), picture.height()));
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = first_picture_size(&next) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

fn preview_picture_count(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> usize {
    use gtk::prelude::{Cast, WidgetExt};
    let widget = widget.upcast_ref::<gtk::Widget>();
    if let Some(picture) = widget.downcast_ref::<gtk::Picture>() {
        return usize::from(
            picture.has_css_class("repo-md-img")
                && picture.paintable().is_some()
                && picture.width() > 0
                && picture.height() > 0,
        );
    }
    let mut total = 0;
    let mut child = widget.first_child();
    while let Some(next) = child {
        total += preview_picture_count(&next);
        child = next.next_sibling();
    }
    total
}

fn sample_png(width: u32, height: u32) -> Vec<u8> {
    use image::ImageEncoder;
    let mut bytes = Vec::new();
    let rgba = vec![255u8; (width as usize) * (height as usize) * 4];
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("png");
    bytes
}

fn tiny_png() -> Vec<u8> {
    sample_png(1, 1)
}

fn open_single_file(work: &Path, name: &str) -> crate::window::session::HistoryReload {
    let reload = crate::window::center_open::test_reload();
    crate::window::repo_watch::load_history(work, &reload);
    crate::window::repo_watch::stop_status_poll(&reload);
    crate::host::linux::common::ui::files_tree::show_repo_tab(
        &reload,
        crate::workdir::RepoTab::Repository,
        false,
    );
    crate::test_support::pump_until("repo opened", || reload.opened_repo.borrow().is_some());
    crate::host::linux::common::ui::files_tree::select_tree_path(&reload, Path::new(name), false);
    crate::test_support::pump_until("file open", || {
        reload.editor.current_rel().as_deref() == Some(Path::new(name))
    });
    reload
}

fn disk_choice_alert() -> Option<adw::AlertDialog> {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{Cast, WidgetExt};

    fn walk(widget: &gtk::Widget) -> Option<adw::AlertDialog> {
        if let Ok(dialog) = widget.clone().downcast::<adw::AlertDialog>() {
            if dialog.is_visible()
                && dialog
                    .heading()
                    .is_some_and(|heading| heading.contains("This file changed on disk"))
            {
                return Some(dialog);
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if let Some(found) = walk(&next) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    let mut found = None;
    for widget in gtk::Window::list_toplevels() {
        if let Some(dialog) = walk(widget.upcast_ref()) {
            found = Some(dialog);
        }
    }
    found
}

fn click_disk_choice(dialog: &adw::AlertDialog, id: &str) {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::{ButtonExt, Cast, WidgetExt};

    assert!(
        dialog.has_response(id),
        "missing {id} heading {:?} body {:?}",
        dialog.heading(),
        dialog.body()
    );
    let text = dialog.response_label(id).to_string();
    assert!(!text.is_empty(), "missing {id}");
    fn walk(widget: &gtk::Widget, text: &str) -> bool {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            if button.label().as_deref() == Some(text) {
                button.emit_clicked();
                return true;
            }
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            if walk(&next, text) {
                return true;
            }
            child = next.next_sibling();
        }
        false
    }
    assert!(walk(dialog.upcast_ref(), &text), "clicked {text}");
}

#[gtk::test]
fn thaw_rearms_autosave_when_dirty() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[("keep.txt", "keep\n")]);
    let reload = open_single_file(&work, "keep.txt");
    reload.editor.set_buffer_text_for_test("keep\nTYPED\n");
    assert!(
        reload.editor.is_dirty(),
        "the buffer is dirty before freeze"
    );
    reload.editor.set_editing_frozen(true);
    assert!(
        !reload.editor.autosave_pending_for_test(),
        "freeze cancels the quiet timer"
    );
    reload.editor.set_editing_frozen(false);
    assert!(
        reload.editor.autosave_pending_for_test(),
        "thaw arms autosave without another edit"
    );
    assert_eq!(reload.editor.buffer_text(), "keep\nTYPED\n");
    assert_eq!(
        std::fs::read_to_string(work.join("keep.txt")).expect("disk"),
        "keep\n"
    );
}

#[gtk::test]
fn still_loading_autosave_rearms_when_ready() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[("keep.txt", "keep\n")]);
    let reload = open_single_file(&work, "keep.txt");
    {
        let rel = reload.editor.current_rel().expect("open file");
        let mut map = reload.editor.undo_files.borrow_mut();
        let entry = map.get_mut(&rel).expect("undo entry");
        entry.load = super::stream_load::LoadPhase::Loading { gen: 1 };
    }
    reload.editor.set_buffer_text_for_test("keep\nTYPED\n");
    assert!(reload.editor.is_dirty(), "an edit during load stays dirty");
    assert!(
        !crate::host::linux::common::ui::files_tree::save_editor_file_auto(&reload),
        "an automatic save while loading must not write"
    );
    assert!(
        !reload.editor.autosave_pending_for_test(),
        "still loading does not arm yet"
    );
    {
        let rel = reload.editor.current_rel().expect("open file");
        let mut map = reload.editor.undo_files.borrow_mut();
        let entry = map.get_mut(&rel).expect("undo entry");
        entry.load = super::stream_load::LoadPhase::Complete;
    }
    reload.editor.sync_dirty();
    assert!(
        reload.editor.autosave_pending_for_test(),
        "a ready dirty buffer arms autosave after StillLoading"
    );
    assert!(
        reload.editor.buffer_text().contains("TYPED"),
        "the typed text stays in the buffer"
    );
    assert_eq!(
        std::fs::read_to_string(work.join("keep.txt")).expect("disk"),
        "keep\n"
    );
}

#[gtk::test]
fn changed_on_disk_keeps_buffer_until_choice() {
    use std::time::{Duration, SystemTime};

    use adw::prelude::AlertDialogExt;
    use gtk::prelude::WidgetExt;

    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[("keep.txt", "keep\n")]);
    let reload = open_single_file(&work, "keep.txt");
    let file = work.join("keep.txt");
    let older = SystemTime::UNIX_EPOCH + Duration::from_secs(10);
    std::fs::write(&file, "other\n").expect("outside");
    std::fs::File::options()
        .write(true)
        .open(&file)
        .expect("open")
        .set_modified(older)
        .expect("mtime");
    reload.editor.set_buffer_text_for_test("edited\n");
    if let Some(root) = reload.overlay.root() {
        root.set_visible(true);
    }
    crate::test_support::drain_pending();
    assert!(
        !crate::host::linux::common::ui::files_tree::save_editor_file_auto(&reload),
        "autosave wrote over an outside edit"
    );
    crate::test_support::drain_pending();
    assert_eq!(reload.editor.buffer_text(), "edited\n");
    assert_eq!(std::fs::read_to_string(&file).expect("disk"), "other\n");
    let dialog = disk_choice_alert().expect("a changed-on-disk save offers write and reload");
    assert!(dialog.has_response("write"), "missing write");
    assert!(dialog.has_response("reload"), "missing reload");
    click_disk_choice(&dialog, "cancel");
    crate::test_support::drain_pending();
    assert_eq!(
        reload.editor.buffer_text(),
        "edited\n",
        "cancel keeps the typed text"
    );
    assert_eq!(std::fs::read_to_string(&file).expect("disk"), "other\n");
    assert!(
        !crate::host::linux::common::ui::files_tree::save_editor_file_auto(&reload),
        "the file is still changed on disk"
    );
    crate::test_support::drain_pending();
    let dialog = disk_choice_alert().expect("write is still offered");
    click_disk_choice(&dialog, "write");
    crate::test_support::drain_pending();
    assert_eq!(std::fs::read_to_string(&file).expect("disk"), "edited\n");
    assert_eq!(reload.editor.buffer_text(), "edited\n");
    let again = SystemTime::UNIX_EPOCH + Duration::from_secs(20);
    std::fs::write(&file, "from-disk\n").expect("outside again");
    std::fs::File::options()
        .write(true)
        .open(&file)
        .expect("open")
        .set_modified(again)
        .expect("mtime");
    reload.editor.set_buffer_text_for_test("typed-again\n");
    assert!(
        !crate::host::linux::common::ui::files_tree::save_editor_file_auto(&reload),
        "a second outside edit still asks"
    );
    crate::test_support::drain_pending();
    assert_eq!(reload.editor.buffer_text(), "typed-again\n");
    let dialog = disk_choice_alert().expect("reload is still offered");
    click_disk_choice(&dialog, "reload");
    crate::test_support::drain_pending();
    assert_eq!(reload.editor.buffer_text(), "from-disk\n");
    assert_eq!(std::fs::read_to_string(&file).expect("disk"), "from-disk\n");
    assert!(!reload.editor.is_dirty(), "reload clears the dirty buffer");
}

fn undo_entry_text_mtime(
    editor: &EditorPane,
    rel: &Path,
) -> Option<(String, Option<std::time::SystemTime>)> {
    use gtk::prelude::TextBufferExt;

    let map = editor.undo_files.borrow();
    let entry = map.get(rel)?;
    let text = entry
        .buf
        .text(&entry.buf.start_iter(), &entry.buf.end_iter(), true)
        .to_string();
    Some((text, entry.mtime))
}

fn bump_mtime(path: &Path) {
    use std::time::{Duration, SystemTime};

    let newer = SystemTime::now() + Duration::from_secs(30);
    std::fs::File::options()
        .write(true)
        .open(path)
        .expect("open")
        .set_modified(newer)
        .expect("mtime");
}

fn preview_label_text(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> String {
    use gtk::prelude::{Cast, WidgetExt};

    fn walk(widget: &gtk::Widget, out: &mut String) {
        if let Some(label) = widget.downcast_ref::<gtk::Label>() {
            out.push_str(label.text().as_str());
            out.push('\n');
        }
        let mut child = widget.first_child();
        while let Some(next) = child {
            walk(&next, out);
            child = next.next_sibling();
        }
    }
    let mut out = String::new();
    walk(widget.upcast_ref(), &mut out);
    out
}

#[gtk::test]
fn compare_write_stamps_undo_file() {
    let _windows = crate::test_support::window_permit();
    let left = "left.rs";
    let right = "right.rs";
    let next = "other.rs";
    let typed = "fn right() {}\nTYPED-RIGHT\n";
    let (_tmp, work) = compare_flush_repo(&[
        (left, "fn left() {}\n"),
        (right, "fn right() {}\n"),
        (next, "fn other() {}\n"),
    ]);
    let reload = open_compare_pair(&work, left, right);
    insert_compare_suffix(&reload.editor.compare_right_buf, "TYPED-RIGHT\n");
    leave_compare_like_selection(&reload, next);
    let disk_path = work.join(right);
    let disk = std::fs::read_to_string(&disk_path).expect("right file");
    assert_eq!(disk, typed, "the compare pane did not write");
    let disk_mtime = std::fs::metadata(&disk_path)
        .expect("meta")
        .modified()
        .expect("mtime");
    let (text, mtime) = undo_entry_text_mtime(&reload.editor, Path::new(right))
        .expect("the written path has an undo entry");
    assert_eq!(text, disk, "undo text is not the bytes on disk");
    assert_eq!(
        mtime,
        Some(disk_mtime),
        "undo mtime is not the mtime on disk"
    );
}

#[gtk::test]
fn clean_compare_side_reloads_from_disk() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[("left.rs", "left\n"), ("right.rs", "right\n")]);
    let reload = open_compare_pair(&work, "left.rs", "right.rs");
    std::fs::write(work.join("left.rs"), "left-disk\n").expect("left");
    std::fs::write(work.join("right.rs"), "right-disk\n").expect("right");
    bump_mtime(&work.join("left.rs"));
    bump_mtime(&work.join("right.rs"));
    crate::host::linux::common::ui::files_tree::refresh_open_file_from_disk(&reload);
    assert_eq!(
        reload.editor.compare_side_text_for_test(false),
        "left-disk\n",
        "the clean left pane kept the old bytes"
    );
    assert_eq!(
        reload.editor.compare_side_text_for_test(true),
        "right-disk\n",
        "the clean right pane kept the old bytes"
    );
}

#[gtk::test]
fn clean_reopen_uses_disk_when_mtime_moved() {
    let _windows = crate::test_support::window_permit();
    let left = "left.rs";
    let right = "right.rs";
    let next = "other.rs";
    let (_tmp, work) =
        compare_flush_repo(&[(left, "left\n"), (right, "right\n"), (next, "other\n")]);
    let reload = open_single_file(&work, left);
    crate::host::linux::common::ui::files_tree::show_tree_compare_files(
        &reload,
        Path::new(left),
        Path::new(right),
    );
    assert!(reload.editor.compare_showing(), "the pair did not open");
    let disk_text = "left-from-disk\n";
    let left_path = work.join(left);
    std::fs::write(&left_path, disk_text).expect("outside");
    bump_mtime(&left_path);
    crate::host::linux::common::ui::files_tree::select_tree_path(&reload, Path::new(next), false);
    crate::host::linux::common::ui::files_tree::select_tree_path(&reload, Path::new(left), false);
    assert_eq!(
        reload.editor.buffer_text(),
        disk_text,
        "leaving the pair and opening the file again showed the old buffer"
    );
    let again = "left-from-disk\nagain\n";
    std::fs::write(&left_path, again).expect("outside again");
    bump_mtime(&left_path);
    crate::host::linux::common::ui::files_tree::show_repository_editor(&reload);
    assert_eq!(
        reload.editor.buffer_text(),
        again,
        "showing Files again left the old buffer on screen"
    );
    reload
        .editor
        .set_buffer_text_for_test("left-from-disk\nagain\nx\n");
    assert!(
        crate::host::linux::common::ui::files_tree::save_editor_file(&reload),
        "the next save was ChangedOnDisk"
    );
}

#[gtk::test]
fn dirty_compare_side_keeps_text_and_offers_choice() {
    use adw::prelude::AlertDialogExt;
    use gtk::prelude::WidgetExt;

    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[("left.rs", "left\n"), ("right.rs", "right\n")]);
    let reload = open_compare_pair(&work, "left.rs", "right.rs");
    insert_compare_suffix(&reload.editor.compare_right_buf, "TYPED\n");
    let typed = reload.editor.compare_side_text_for_test(true);
    assert!(
        typed.contains("TYPED"),
        "the right pane did not take the typed text"
    );
    let right_path = work.join("right.rs");
    std::fs::write(&right_path, "outside\n").expect("outside");
    bump_mtime(&right_path);
    if let Some(root) = reload.overlay.root() {
        root.set_visible(true);
    }
    crate::test_support::drain_pending();
    crate::host::linux::common::ui::files_tree::refresh_open_file_from_disk(&reload);
    assert_eq!(
        reload.editor.compare_side_text_for_test(true),
        typed,
        "a dirty compare pane was replaced from disk"
    );
    let dialog = disk_choice_alert().expect("Reload, Write, and Cancel were not offered");
    assert!(dialog.has_response("reload"), "missing reload");
    assert!(dialog.has_response("write"), "missing write");
    assert!(dialog.has_response("cancel"), "missing cancel");
    click_disk_choice(&dialog, "reload");
    crate::test_support::drain_pending();
    assert_eq!(
        reload.editor.compare_side_text_for_test(true),
        "outside\n",
        "Reload did not show the bytes on disk"
    );
}

#[gtk::test]
fn open_file_parent_stays_watched_when_collapsed() {
    let _windows = crate::test_support::window_permit();
    let (_tmp, work) = compare_flush_repo(&[]);
    std::fs::create_dir(work.join("nested")).expect("nested");
    std::fs::write(work.join("nested/a.txt"), "a\n").expect("a");
    std::fs::create_dir(work.join("other")).expect("other");
    std::fs::write(work.join("other/b.txt"), "b\n").expect("b");
    let reload = crate::window::center_open::test_reload();
    crate::window::repo_watch::load_history(&work, &reload);
    crate::window::repo_watch::stop_status_poll(&reload);
    crate::host::linux::common::ui::files_tree::show_repo_tab(
        &reload,
        crate::workdir::RepoTab::Repository,
        false,
    );
    crate::test_support::pump_until("repo opened", || reload.opened_repo.borrow().is_some());
    let nested = Path::new("nested");
    let other = Path::new("other");
    crate::host::linux::common::ui::files_tree::toggle_tree_dir(&reload, nested);
    crate::host::linux::common::ui::files_tree::toggle_tree_dir(&reload, other);
    assert!(
        crate::window::repo_watch::worktree_dir_watched(&reload, nested),
        "setup: an expanded folder was not watched"
    );
    assert!(
        crate::window::repo_watch::worktree_dir_watched(&reload, other),
        "setup: an expanded folder was not watched"
    );
    crate::host::linux::common::ui::files_tree::show_tree_compare_files(
        &reload,
        Path::new("nested/a.txt"),
        Path::new("other/b.txt"),
    );
    assert!(reload.editor.compare_showing(), "the pair did not open");
    crate::host::linux::common::ui::files_tree::toggle_tree_dir(&reload, nested);
    crate::host::linux::common::ui::files_tree::toggle_tree_dir(&reload, other);
    assert!(
        !reload.changes.expanded.borrow().contains(other),
        "the compare parent did not collapse"
    );
    assert!(
        crate::window::repo_watch::worktree_dir_watched(&reload, other),
        "collapsing the parent of a compare side dropped that watch"
    );
    assert!(
        crate::window::repo_watch::worktree_dir_watched(&reload, nested),
        "collapsing the parent of the other compare side dropped that watch"
    );
}

#[gtk::test]
fn compare_markdown_preview_follows_buffer() {
    let _ = adw::init();
    let pane = EditorPane::new(None);
    pane.show_compare_files(
        Path::new("docs/a.md"),
        "./docs/a.md",
        None,
        "Hello\n",
        Path::new("docs/b.md"),
        "./docs/b.md",
        None,
        "Other\n",
        None,
    );
    insert_compare_suffix(&pane.compare_left_buf, "FRESH-LINE\n");
    let body = preview_label_text(&pane.compare_left_md_box);
    assert!(
        body.contains("FRESH-LINE"),
        "the preview stayed on the old text: {body}"
    );
}
