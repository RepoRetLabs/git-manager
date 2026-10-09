//! Status on Repository Center rows.
//!
//! One work-state icon sits to the left of the open or Clone button. A check
//! beside it marks a repository whose archive matches HEAD and is clean. Pull
//! and push counts are in the work-state tooltip. The box keeps a fixed width,
//! including on an uncloned row, so a clone or a check does not move the
//! button. Saved row facts are read on a background thread. A missing cache
//! falls back to a local git status read on that same thread. The worker does
//! not contact the network. The check is not stored in the on-disk snapshot.

use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;

use super::library_picker::LIBRARY_PREFIX_ICON_PX;
use super::session::HistoryReload;
use crate::git::{self};
use crate::library::{self, cache::LibraryRowSnapshot};

/// Width of the one status icon. Same 16px symbolic size as the repository list.
pub(crate) const CENTER_ROW_STATUS_PX: i32 = LIBRARY_PREFIX_ICON_PX;

/// Width of the work-state icon plus the archive check. Both stay allocated.
pub(crate) const CENTER_ROW_STATUS_SLOT_PX: i32 = CENTER_ROW_STATUS_PX * 2;

/// The fixed slot, its work-state icon, and the archive check.
#[derive(Clone)]
pub(crate) struct CenterRowStatus {
    pub(crate) root: gtk::Box,
    pub(crate) hint: gtk::Image,
    pub(crate) current: gtk::Image,
}

/// One Center row registered for the background pass, plus the last snapshot.
#[derive(Clone)]
pub(crate) struct CenterRowRecord {
    pub(crate) path: PathBuf,
    pub(crate) status: CenterRowStatus,
    pub(crate) snap: Option<LibraryRowSnapshot>,
    /// Fast archive check for this row. Not written into the on-disk snapshot.
    pub(crate) archive_current: bool,
}

/// Horizontal slot. The icons start hidden. The box keeps both widths.
#[must_use]
pub(crate) fn build() -> CenterRowStatus {
    let current_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    current_slot.set_width_request(CENTER_ROW_STATUS_PX);
    current_slot.set_halign(gtk::Align::Center);
    current_slot.set_valign(gtk::Align::Center);
    let current = gtk::Image::from_icon_name("emblem-ok-symbolic");
    current.add_css_class("archive-current");
    current.add_css_class("success");
    current.set_valign(gtk::Align::Center);
    current.set_pixel_size(CENTER_ROW_STATUS_PX);
    current.set_visible(false);
    current_slot.append(&current);
    let hint = gtk::Image::from_icon_name("selection-mode-symbolic");
    hint.add_css_class("library-status");
    hint.set_valign(gtk::Align::Center);
    hint.set_pixel_size(CENTER_ROW_STATUS_PX);
    hint.set_visible(false);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    root.add_css_class("center-row-status");
    root.set_valign(gtk::Align::Center);
    root.set_halign(gtk::Align::End);
    root.set_hexpand(false);
    root.set_width_request(CENTER_ROW_STATUS_SLOT_PX);
    root.append(&current_slot);
    root.append(&hint);
    CenterRowStatus {
        root,
        hint,
        current,
    }
}

/// Hide the icons and keep the slot width.
pub(crate) fn clear(status: &CenterRowStatus) {
    super::library_picker::paint_library_status(&status.hint, None);
    status.current.set_visible(false);
    status.current.set_tooltip_text(None);
}

/// Center sync counts replace the snapshot's ahead/behind when they are known.
#[must_use]
pub(crate) fn merge_counts(
    snap: &LibraryRowSnapshot,
    facts: Option<git::CatalogSyncFacts>,
) -> LibraryRowSnapshot {
    let mut merged = snap.clone();
    if let Some(facts) = facts.filter(|facts| facts.counts_known) {
        merged.unpublished_ahead = Some(facts.ahead);
        merged.upstream_behind = Some(facts.behind);
    }
    merged
}

/// Paint the work-state icon and the archive check. A missing snapshot hides
/// both and keeps the width.
pub(crate) fn paint(
    status: &CenterRowStatus,
    snap: Option<&LibraryRowSnapshot>,
    facts: Option<git::CatalogSyncFacts>,
    archive_current: bool,
) {
    let Some(snap) = snap else {
        clear(status);
        return;
    };
    let merged = merge_counts(snap, facts);
    super::library_picker::paint_library_status(&status.hint, merged.status);
    if let Some(hint) = merged.status {
        let copy = work_tooltip(hint, &merged);
        status.hint.set_tooltip_text(Some(&copy));
        status
            .hint
            .update_property(&[gtk::accessible::Property::Label(&copy)]);
    }
    status.current.set_visible(archive_current);
    if archive_current {
        status.current.set_tooltip_text(Some("Archive is current"));
        status
            .current
            .update_property(&[gtk::accessible::Property::Label("Archive is current")]);
    } else {
        status.current.set_tooltip_text(None);
        status
            .current
            .update_property(&[gtk::accessible::Property::Label("")]);
    }
}

/// Append the slot to the left of the open or Clone button the caller adds next.
///
/// `path` is `None` for an uncloned row: the slot stays empty and is not read.
pub(crate) fn attach(reload: &HistoryReload, row: &adw::ActionRow, path: Option<&Path>) {
    let status = build();
    clear(&status);
    row.add_suffix(&status.root);
    let Some(path) = path else {
        return;
    };
    reload.center_row_status.borrow_mut().push(CenterRowRecord {
        path: path.to_path_buf(),
        status,
        snap: None,
        archive_current: false,
    });
}

/// Keep the existing slot after a clone and queue a pass for `path`.
pub(crate) fn note_cloned(reload: &HistoryReload, row: &adw::ActionRow, path: &Path) {
    let Some(status) = row_status(row) else {
        return;
    };
    {
        let mut records = reload.center_row_status.borrow_mut();
        if let Some(record) = records.iter_mut().find(|record| record.path == path) {
            record.status = status;
        } else {
            records.push(CenterRowRecord {
                path: path.to_path_buf(),
                status,
                snap: None,
                archive_current: false,
            });
        }
    }
    request_pass(reload);
}

/// Repaint one row from the last snapshot. Does no I/O.
pub(crate) fn paint_facts_for(reload: &HistoryReload, path: &Path) {
    let facts = reload.github_catalog_sync_facts.borrow().get(path).copied();
    let records = reload.center_row_status.borrow().clone();
    for record in records.iter().filter(|record| record.path == path) {
        paint(
            &record.status,
            record.snap.as_ref(),
            facts,
            record.archive_current,
        );
    }
}

/// Read saved row facts, then local status, on a worker. Drop a stale result.
pub(crate) fn request_pass(reload: &HistoryReload) {
    let pending = reload.center_row_status_poll.borrow_mut().take();
    if let Some(id) = pending {
        id.remove();
    }
    let paths: Vec<PathBuf> = reload
        .center_row_status
        .borrow()
        .iter()
        .map(|record| record.path.clone())
        .collect();
    if paths.is_empty() {
        return;
    }
    let gen = reload.center_row_status_gen.get().saturating_add(1);
    reload.center_row_status_gen.set(gen);
    let remotes = reload.github_repos.borrow().clone();
    let projects = crate::settings::load_projects_folder(reload.settings.as_ref());
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        for path in paths {
            let snap = library::cache::load_library_row_cache(&path)
                .or_else(|| library::cache::snapshot_library_row(&path, &remotes));
            let work = snap.as_ref().and_then(|row| row.status);
            let current = match (projects.as_ref(), work) {
                (Some(root), Some(work)) => crate::pack::manifest::fast_current(&path, root, work),
                _ => false,
            };
            out.push((path, snap, current));
        }
        let _ = tx.send(out);
    });
    let queued = reload.clone();
    let id = glib::timeout_add_local(Duration::from_millis(50), move || match rx.try_recv() {
        Ok(snaps) => {
            if gen == queued.center_row_status_gen.get() {
                apply_snapshots(&queued, snaps);
            }
            let _ = queued.center_row_status_poll.borrow_mut().take();
            glib::ControlFlow::Break
        }
        Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
        Err(std::sync::mpsc::TryRecvError::Disconnected) => {
            let _ = queued.center_row_status_poll.borrow_mut().take();
            glib::ControlFlow::Break
        }
    });
    *reload.center_row_status_poll.borrow_mut() = Some(id);
}

fn apply_snapshots(
    reload: &HistoryReload,
    snaps: Vec<(PathBuf, Option<LibraryRowSnapshot>, bool)>,
) {
    let facts = reload.github_catalog_sync_facts.borrow().clone();
    let mut records = reload.center_row_status.borrow().clone();
    for (path, snap, current) in snaps {
        for record in records.iter_mut().filter(|record| record.path == path) {
            let known = facts.get(&path).copied();
            record.snap.clone_from(&snap);
            record.archive_current = current;
            paint(&record.status, snap.as_ref(), known, current);
        }
    }
    *reload.center_row_status.borrow_mut() = records;
}

fn row_status(row: &adw::ActionRow) -> Option<CenterRowStatus> {
    let root = find_class(row.upcast_ref(), "center-row-status")?;
    let root = root.downcast::<gtk::Box>().ok()?;
    let hint = find_class(root.upcast_ref(), "library-status")?;
    let hint = hint.downcast::<gtk::Image>().ok()?;
    let current = find_class(root.upcast_ref(), "archive-current")?;
    let current = current.downcast::<gtk::Image>().ok()?;
    Some(CenterRowStatus {
        root,
        hint,
        current,
    })
}

fn find_class(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_class(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn work_tooltip(hint: library::NeedsWorkHint, snap: &LibraryRowSnapshot) -> String {
    let mut text = hint.caption().to_string();
    if let Some(behind) = snap.upstream_behind.filter(|n| *n > 0) {
        text.push_str(" · ");
        text.push_str(&count_phrase(behind, "commit to pull", "commits to pull"));
    }
    if let Some(ahead) = snap.unpublished_ahead.filter(|n| *n > 0) {
        text.push_str(" · ");
        text.push_str(&count_phrase(
            ahead,
            "unpublished commit",
            "unpublished commits",
        ));
    }
    text
}

fn count_phrase(n: usize, one: &str, many: &str) -> String {
    if n == 1 {
        format!("1 {one}")
    } else {
        format!("{n} {many}")
    }
}

#[cfg(test)]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::github;
    use crate::library::NeedsWorkHint;

    fn linked_snap(
        status: NeedsWorkHint,
        ahead: Option<usize>,
        behind: Option<usize>,
    ) -> LibraryRowSnapshot {
        LibraryRowSnapshot {
            status: Some(status),
            github_owner: Some("acme".to_string()),
            github_name: Some("notes".to_string()),
            head_unix: None,
            unpublished_ahead: ahead,
            upstream_behind: behind,
            github_pushed_unix: None,
        }
    }

    #[test]
    fn merge_counts_prefers_known_center_facts() {
        let snap = linked_snap(NeedsWorkHint::Dirty, Some(1), Some(2));
        assert_eq!(merge_counts(&snap, None), snap);
        let unknown = git::CatalogSyncFacts {
            need: git::CatalogUpdateNeed::Fetch,
            ahead: 9,
            behind: 9,
            counts_known: false,
        };
        assert_eq!(merge_counts(&snap, Some(unknown)), snap);
        let known = git::CatalogSyncFacts {
            need: git::CatalogUpdateNeed::Pull,
            ahead: 3,
            behind: 0,
            counts_known: true,
        };
        let merged = merge_counts(&snap, Some(known));
        assert_eq!(merged.unpublished_ahead, Some(3));
        assert_eq!(merged.upstream_behind, Some(0));
        assert_eq!(merged.status, snap.status);
        assert_eq!(merged.github_owner, snap.github_owner);
    }

    #[gtk::test]
    fn center_row_status_paints_work_state() {
        let status = build();
        let dirty = linked_snap(NeedsWorkHint::Dirty, None, None);
        paint(&status, Some(&dirty), None, false);
        assert_eq!(
            status.hint.icon_name().as_deref(),
            Some("help-about-symbolic")
        );
        assert!(status.hint.has_css_class("library-status"));
        assert!(status.hint.has_css_class("warning"));
        assert!(status.hint.is_visible());
        assert_eq!(
            status.hint.tooltip_text().as_deref(),
            Some("Uncommitted changes")
        );
        let clean = linked_snap(NeedsWorkHint::Clean, None, None);
        paint(&status, Some(&clean), None, false);
        assert!(status.hint.has_css_class("success"));
        assert!(!status.hint.has_css_class("warning"));
        let behind = linked_snap(NeedsWorkHint::Dirty, None, Some(2));
        paint(&status, Some(&behind), None, false);
        assert_eq!(
            status.hint.tooltip_text().as_deref(),
            Some("Uncommitted changes · 2 commits to pull")
        );
        let facts = git::CatalogSyncFacts {
            need: git::CatalogUpdateNeed::Current,
            ahead: 3,
            behind: 0,
            counts_known: true,
        };
        paint(&status, Some(&behind), Some(facts), false);
        assert_eq!(
            status.hint.tooltip_text().as_deref(),
            Some("Uncommitted changes · 3 unpublished commits")
        );
        assert!(!status
            .hint
            .tooltip_text()
            .is_some_and(|text| text.contains("to pull")));
        paint(&status, None, Some(facts), true);
        assert!(!status.hint.is_visible());
        assert!(!status.current.is_visible());
        assert_eq!(status.root.width_request(), CENTER_ROW_STATUS_SLOT_PX);
    }

    fn remote_for(path: &Path) -> github::GithubRemoteRepo {
        github::GithubRemoteRepo::new("acme", "notes", path.to_string_lossy().into_owned(), false)
    }

    fn pump(ms: u64) {
        let ctx = gtk::glib::MainContext::default();
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let _ = ctx.iteration(false);
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn present_list(list: &gtk::ListBox) -> crate::test_support::TestWindow {
        list.set_width_request(super::super::library_picker::GITHUB_CATALOG_DIALOG_WIDTH);
        let window = gtk::Window::new();
        window.set_decorated(false);
        window.set_default_size(
            super::super::library_picker::GITHUB_CATALOG_DIALOG_WIDTH,
            220,
        );
        window.set_child(Some(list));
        window.present();
        let window = crate::test_support::TestWindow::adopt(window);
        pump(280);
        window
    }

    fn button_with<'a>(row: &'a adw::ActionRow, class: &str) -> gtk::Button {
        fn walk(widget: &gtk::Widget, class: &str) -> Option<gtk::Button> {
            if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
                if button.has_css_class(class) {
                    return Some(button);
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(found) = walk(&node, class) {
                    return Some(found);
                }
                child = node.next_sibling();
            }
            None
        }
        walk(row.upcast_ref(), class).expect(class)
    }

    #[gtk::test]
    fn uncloned_row_reserves_status_width() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("notes");
        let remote = remote_for(&repo);
        let cloud = super::super::library_picker::library_github_repo_row(&reload, &remote, None);
        let cloned = super::super::library_picker::library_github_repo_row(
            &reload,
            &remote,
            Some(repo.clone()),
        );
        let list = gtk::ListBox::new();
        list.append(&cloud);
        list.append(&cloned);
        let window = present_list(&list);
        let cloud_status = row_status(&cloud).expect("cloud slot");
        let cloned_status = row_status(&cloned).expect("cloned slot");
        assert_eq!(cloud_status.root.width(), CENTER_ROW_STATUS_SLOT_PX);
        assert_eq!(cloned_status.root.width(), CENTER_ROW_STATUS_SLOT_PX);
        let before = cloud_status.root.clone();
        let x = before.compute_bounds(&cloud).expect("x").x();
        reload
            .github_catalog_locals
            .borrow_mut()
            .insert("acme/notes".to_string(), repo);
        super::super::library_picker::paint_github_catalog_row_cloned(&reload, &list, "acme/notes");
        pump(50);
        let after = row_status(&cloud).expect("slot kept");
        assert_eq!(before, after.root);
        assert_eq!(after.root.compute_bounds(&cloud).expect("x").x(), x);
        window.close();
    }

    #[gtk::test]
    fn status_sits_left_of_open_button() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("notes");
        let remote = remote_for(&repo);
        let local = super::super::library_picker::catalog_unlinked_row(&reload, &repo);
        let cloned =
            super::super::library_picker::library_github_repo_row(&reload, &remote, Some(repo));
        let cloud = super::super::library_picker::library_github_repo_row(&reload, &remote, None);
        let list = gtk::ListBox::new();
        list.append(&local);
        list.append(&cloned);
        list.append(&cloud);
        let window = present_list(&list);
        assert_left_of(&local, "repo-row-open");
        assert_left_of(&cloned, "repo-row-open");
        assert_left_of(&cloud, "repo-row-clone");
        window.close();
    }

    fn assert_left_of(row: &adw::ActionRow, class: &str) {
        let status = row_status(row).expect("slot");
        let button = button_with(row, class);
        let slot = status.root.compute_bounds(row).expect("slot bounds");
        let mark = button.compute_bounds(row).expect("button bounds");
        assert!(
            slot.x() + slot.width() <= mark.x() + 0.5,
            "status sits left of {class}"
        );
        assert_eq!(
            status.root.next_sibling().as_ref(),
            Some(button.upcast_ref::<gtk::Widget>()),
            "{class} is the next suffix"
        );
    }

    #[gtk::test]
    fn center_row_height_unchanged() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = dir.path().join("notes");
        std::fs::create_dir(&repo).expect("notes");
        let remote = remote_for(&repo);
        let painted = vec![
            super::super::library_picker::catalog_unlinked_row(&reload, &repo),
            super::super::library_picker::library_github_repo_row(
                &reload,
                &remote,
                Some(repo.clone()),
            ),
            super::super::library_picker::library_github_repo_row(&reload, &remote, None),
        ];
        let snap = linked_snap(NeedsWorkHint::Dirty, None, Some(2));
        for row in &painted {
            let status = row_status(row).expect("slot");
            paint(&status, Some(&snap), None, false);
        }
        let bare = vec![
            super::super::library_picker::catalog_unlinked_row(&reload, &repo),
            super::super::library_picker::library_github_repo_row(&reload, &remote, Some(repo)),
            super::super::library_picker::library_github_repo_row(&reload, &remote, None),
        ];
        for row in &bare {
            let status = row_status(row).expect("slot");
            row.remove(&status.root);
        }
        let mut heights = Vec::new();
        for row in painted.iter().chain(bare.iter()) {
            let list = gtk::ListBox::new();
            list.append(row);
            let window = present_list(&list);
            let height = row.height();
            assert!(height > 0, "row allocated");
            heights.push(height);
            window.close();
        }
        assert!(
            heights.iter().all(|height| *height == heights[0]),
            "heights {heights:?}"
        );
    }

    fn quiet_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let hooks = dir.join(".git").join("hooks-disabled");
        std::fs::create_dir_all(&hooks).expect("hooks");
        let mut config = repo.config().expect("config");
        if let Some(path) = hooks.to_str() {
            let _ = config.set_str("core.hooksPath", path);
        }
        let _ = config.set_str("user.name", "Tester");
        let _ = config.set_str("user.email", "tester@invalid");
        repo
    }

    fn commit_note(repo: &git2::Repository) -> String {
        let work = repo.workdir().expect("work");
        std::fs::write(work.join("note.txt"), b"one\n").expect("note");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("note.txt")).expect("stage");
        index.write().expect("index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find");
        let sig = git2::Signature::now("Tester", "tester@invalid").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "note", &tree, &[])
            .expect("commit")
            .to_string()
    }

    fn write_head_zip(path: &Path, head: &str) {
        let json = serde_json::json!({
            "head": head,
            "fingerprint": "not-used",
            "slug": "acme/app",
            "remote_url": "",
            "date": "2026-10-09T00:00:00Z",
            "app_version": "0.4.0",
        });
        let mut writer = zip::ZipWriter::new(std::fs::File::create(path).expect("create"));
        let opts = zip::write::SimpleFileOptions::default();
        writer
            .start_file(crate::pack::manifest::MANIFEST_ZIP_PATH, opts)
            .expect("start");
        use std::io::Write;
        writer
            .write_all(json.to_string().as_bytes())
            .expect("write");
        writer.finish().expect("finish");
    }

    #[gtk::test]
    fn center_row_check_matches_fast_freshness() {
        let _windows = crate::test_support::window_permit();
        let reload = super::super::center_open::test_reload();
        let dir = tempfile::tempdir().expect("temp");
        let projects = dir.path().join("projects");
        std::fs::create_dir(&projects).expect("projects");
        let repo_path = projects.join("notes");
        std::fs::create_dir(&repo_path).expect("notes");
        let repo = quiet_repo(&repo_path);
        let head = commit_note(&repo);
        drop(repo);
        let zip_dir = crate::library::archives::ensure_archives_dir(&projects).expect("archives");
        let zip = zip_dir.join(crate::pack::export_archive_name(&repo_path));
        write_head_zip(&zip, &head);
        crate::settings::store_projects_folder(reload.settings.as_ref(), Some(&projects));
        let local = super::super::library_picker::catalog_unlinked_row(&reload, &repo_path);
        let remote = remote_for(&repo_path);
        let linked = super::super::library_picker::library_github_repo_row(
            &reload,
            &remote,
            Some(repo_path.clone()),
        );
        let list = gtk::ListBox::new();
        list.append(&local);
        list.append(&linked);
        let window = present_list(&list);
        let before = row_status(&local).expect("slot").root.width();
        assert_eq!(before, CENTER_ROW_STATUS_SLOT_PX);
        request_pass(&reload);
        let ready = pump_until(2_000, || {
            reload
                .center_row_status
                .borrow()
                .iter()
                .any(|record| record.path == repo_path && record.archive_current)
        });
        assert!(ready, "worker marks the clean archive current");
        let expected =
            crate::pack::manifest::fast_current(&repo_path, &projects, NeedsWorkHint::Clean);
        for row in [&local, &linked] {
            let status = row_status(row).expect("slot");
            let shown = status.current.is_visible();
            let stored = reload
                .center_row_status
                .borrow()
                .iter()
                .find(|record| record.path == repo_path)
                .expect("record")
                .archive_current;
            assert_eq!(shown, stored);
            assert_eq!(shown, expected);
            assert!(shown);
            assert_eq!(status.root.width(), before);
        }
        std::fs::write(repo_path.join("dirty.txt"), b"x").expect("dirty");
        request_pass(&reload);
        let cleared = pump_until(2_000, || {
            reload
                .center_row_status
                .borrow()
                .iter()
                .filter(|record| record.path == repo_path)
                .all(|record| !record.archive_current)
        });
        assert!(cleared, "a dirty tree clears the check");
        let dirty =
            crate::pack::manifest::fast_current(&repo_path, &projects, NeedsWorkHint::Dirty);
        assert!(!dirty);
        for row in [&local, &linked] {
            let status = row_status(row).expect("slot");
            assert!(!status.current.is_visible());
            assert_eq!(status.root.width(), before);
        }
        window.close();
    }

    fn pump_until(ms: u64, mut ready: impl FnMut() -> bool) -> bool {
        let ctx = gtk::glib::MainContext::default();
        let end = Instant::now() + Duration::from_millis(ms);
        while Instant::now() < end {
            let _ = ctx.iteration(false);
            if ready() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        ready()
    }

    #[test]
    fn status_loads_off_the_ui_thread() {
        let src = include_str!("center_row_status.rs");
        let prod = src.split("\n#[cfg(test)]").next().expect("tests");
        let spawn = prod.find("std::thread::spawn").expect("worker");
        let end = prod[spawn..].find("});").expect("worker end");
        let worker = &prod[spawn..spawn + end];
        assert!(worker.contains("load_library_row_cache"));
        assert!(worker.contains("snapshot_library_row"));
        assert!(worker.find("load_library_row_cache") < worker.find("snapshot_library_row"));
        assert!(worker.contains(".or_else("));
        let rest = format!("{}{}", &prod[..spawn], &prod[spawn + end..]);
        assert!(!rest.contains("load_library_row_cache"));
        assert!(!rest.contains("snapshot_library_row"));
        assert!(!prod.contains("git::load_status"));
        assert!(!prod.contains("git::unpublished"));
        assert!(!prod.contains("needs_work_hint("));
        assert!(!prod.contains("store_library_row_cache"));
        assert!(!prod.contains("git::fetch"));
        assert!(worker.contains("fast_current"));
        assert!(!rest.contains("fast_current"));
        let picker = include_str!("library_picker.rs");
        for name in ["fn library_github_repo_row", "fn catalog_unlinked_row"] {
            let body = fn_body(picker, name);
            assert!(!body.contains("load_library_row_cache"), "{name}");
            assert!(!body.contains("snapshot_library_row"), "{name}");
        }
        let fill = fn_body(picker, "fn fill_github_catalog_rows");
        assert_eq!(fill.matches("request_pass").count(), 1);
        let call = fill.find("request_pass").expect("call");
        let last_append = fill.rfind(".append(").expect("rows");
        assert!(call > last_append, "request_pass after the row loop");
    }

    fn fn_body<'a>(src: &'a str, name: &str) -> &'a str {
        let start = src.find(name).unwrap_or_else(|| panic!("missing {name}"));
        let rest = &src[start + name.len()..];
        let end = rest
            .find("\nfn ")
            .or_else(|| rest.find("\npub(crate) fn "))
            .unwrap_or_else(|| panic!("end {name}"));
        &src[start..start + name.len() + end]
    }
}
