//! Status on Repository Center rows.
//!
//! One work-state icon sits to the left of the open or Clone button. Pull and
//! push counts are in the work-state tooltip. The box keeps a fixed width,
//! including on an uncloned row, so a clone does not move the button. Saved
//! row facts are read on a background thread. A missing cache falls back to a
//! local git status read on that same thread. The worker does not contact the
//! network.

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

/// The fixed slot and its work-state icon.
#[derive(Clone)]
pub(crate) struct CenterRowStatus {
    pub(crate) root: gtk::Box,
    pub(crate) hint: gtk::Image,
}

/// One Center row registered for the background pass, plus the last snapshot.
#[derive(Clone)]
pub(crate) struct CenterRowRecord {
    pub(crate) path: PathBuf,
    pub(crate) status: CenterRowStatus,
    pub(crate) snap: Option<LibraryRowSnapshot>,
}

/// Horizontal slot. The icon starts hidden. The box keeps its width.
#[must_use]
pub(crate) fn build() -> CenterRowStatus {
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
    root.set_width_request(CENTER_ROW_STATUS_PX);
    root.append(&hint);
    CenterRowStatus { root, hint }
}

/// Hide the icon and keep the slot width.
pub(crate) fn clear(status: &CenterRowStatus) {
    super::library_picker::paint_library_status(&status.hint, None);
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

/// Paint the work-state icon. A missing snapshot hides it and keeps the width.
pub(crate) fn paint(
    status: &CenterRowStatus,
    snap: Option<&LibraryRowSnapshot>,
    facts: Option<git::CatalogSyncFacts>,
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
        paint(&record.status, record.snap.as_ref(), facts);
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
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut out = Vec::new();
        for path in paths {
            let cached = library::cache::load_library_row_cache(&path);
            let snap = if cached
                .as_ref()
                .is_some_and(|snap| snap.status == Some(library::NeedsWorkHint::Dirty))
            {
                library::cache::snapshot_library_row(&path, &remotes).or(cached)
            } else {
                cached.or_else(|| library::cache::snapshot_library_row(&path, &remotes))
            };
            out.push((path, snap));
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

fn apply_snapshots(reload: &HistoryReload, snaps: Vec<(PathBuf, Option<LibraryRowSnapshot>)>) {
    let facts = reload.github_catalog_sync_facts.borrow().clone();
    let mut records = reload.center_row_status.borrow().clone();
    for (path, snap) in snaps {
        for record in records.iter_mut().filter(|record| record.path == path) {
            let known = facts.get(&path).copied();
            record.snap.clone_from(&snap);
            paint(&record.status, snap.as_ref(), known);
        }
    }
    *reload.center_row_status.borrow_mut() = records;
}

fn row_status(row: &adw::ActionRow) -> Option<CenterRowStatus> {
    let root = find_class(row.upcast_ref(), "center-row-status")?;
    let root = root.downcast::<gtk::Box>().ok()?;
    let hint = find_class(root.upcast_ref(), "library-status")?;
    let hint = hint.downcast::<gtk::Image>().ok()?;
    Some(CenterRowStatus { root, hint })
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
    use std::cell::Cell;
    use std::rc::Rc;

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
        paint(&status, Some(&dirty), None);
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
        paint(&status, Some(&clean), None);
        assert!(status.hint.has_css_class("success"));
        assert!(!status.hint.has_css_class("warning"));
        let behind = linked_snap(NeedsWorkHint::Dirty, None, Some(2));
        paint(&status, Some(&behind), None);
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
        paint(&status, Some(&behind), Some(facts));
        assert_eq!(
            status.hint.tooltip_text().as_deref(),
            Some("Uncommitted changes · 3 unpublished commits")
        );
        assert!(!status
            .hint
            .tooltip_text()
            .is_some_and(|text| text.contains("to pull")));
        paint(&status, None, Some(facts));
        assert!(!status.hint.is_visible());
        assert_status_box(&status);
    }

    fn remote_for(path: &Path) -> github::GithubRemoteRepo {
        github::GithubRemoteRepo::new("acme", "notes", path.to_string_lossy().into_owned(), false)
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
        crate::test_support::pump_until("the row list is mapped", || {
            list.is_mapped() && list.width() > 0
        });
        window
    }

    fn find_button(row: &adw::ActionRow, class: &str) -> Option<gtk::Button> {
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
        walk(row.upcast_ref(), class)
    }

    fn button_with(row: &adw::ActionRow, class: &str) -> gtk::Button {
        find_button(row, class).expect(class)
    }

    /// Open x and the status slot x. Open x is absent until that button has a width.
    fn open_and_slot_x(row: &adw::ActionRow) -> (Option<f32>, Option<f32>) {
        let open_x = find_button(row, "repo-row-open").and_then(|open| {
            if open.width() <= 0 {
                None
            } else {
                open.compute_bounds(row).map(|bounds| bounds.x())
            }
        });
        let slot_x =
            row_status(row).and_then(|slot| slot.root.compute_bounds(row).map(|bounds| bounds.x()));
        (open_x, slot_x)
    }

    /// Open width above zero, then the same Open x and slot x on two after-paint ticks.
    fn wait_until_open_and_slot_x_match(row: &adw::ActionRow) {
        let row = row.clone();
        let clock = row.frame_clock().expect("presented row has no frame clock");
        let ticks = Rc::new(Cell::new(0u8));
        let last = Rc::new(Cell::new(open_and_slot_x(&row)));
        let ticks_tick = Rc::clone(&ticks);
        let last_tick = Rc::clone(&last);
        let row_tick = row.clone();
        let handler = clock.connect_after_paint(move |_| {
            let next = open_and_slot_x(&row_tick);
            if matches!(next, (Some(_), Some(_))) && next == last_tick.get() {
                ticks_tick.set(ticks_tick.get().saturating_add(1));
            } else {
                last_tick.set(next);
                ticks_tick.set(0);
            }
        });
        let row_wait = row.clone();
        crate::test_support::pump_until_for(
            move || {
                let (open_x, slot_x) = open_and_slot_x(&row_wait);
                format!("Open x {open_x:?} and slot x {slot_x:?} stay the same across two ticks")
            },
            10_000,
            || {
                clock.request_phase(gtk::gdk::FrameClockPhase::AFTER_PAINT);
                ticks.get() >= 2
            },
        );
        clock.disconnect(handler);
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
        assert_status_box(&cloud_status);
        assert_status_box(&cloned_status);
        assert_eq!(cloud_status.root.width(), CENTER_ROW_STATUS_PX);
        assert_eq!(cloned_status.root.width(), CENTER_ROW_STATUS_PX);
        let before = cloud_status.root.clone();
        let x = before.compute_bounds(&cloud).expect("x").x();
        let clone = button_with(&cloud, "repo-row-clone");
        let clone_x = clone.compute_bounds(&cloud).expect("clone").x();
        let clone_width = clone.width();
        reload
            .github_catalog_locals
            .borrow_mut()
            .insert("acme/notes".to_string(), repo);
        super::super::library_picker::paint_github_catalog_row_cloned(&reload, &list, "acme/notes");
        wait_until_open_and_slot_x_match(&cloud);
        let after = row_status(&cloud).expect("slot kept");
        assert_eq!(before, after.root);
        assert_eq!(after.root.compute_bounds(&cloud).expect("x").x(), x);
        let open = button_with(&cloud, "repo-row-open");
        assert_eq!(
            open.compute_bounds(&cloud).expect("open").x(),
            clone_x,
            "open button stays where Clone was"
        );
        assert_eq!(open.width(), clone_width);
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
        assert_status_box(&status);
        assert_eq!(status.root.width(), CENTER_ROW_STATUS_PX);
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
            paint(&status, Some(&snap), None);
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

    fn assert_status_box(status: &CenterRowStatus) {
        assert!(
            find_class(status.root.upcast_ref(), "archive-current").is_none(),
            "row status has no archive-current child"
        );
        assert_eq!(status.root.width_request(), CENTER_ROW_STATUS_PX);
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
        assert!(!prod.contains("fast_current"));
        assert!(!prod.contains("archive-current"));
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
