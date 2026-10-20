//! Path-button notice and the body toast overlay.

use std::path::{Path, PathBuf};

use adw::prelude::*;
use gtk::prelude::WidgetExt;

use super::session::IslandNotice;
use super::*;

fn present(reload: &HistoryReload) -> Shown {
    let window = reload
        .overlay
        .root()
        .expect("root")
        .downcast::<gtk::Window>()
        .expect("window");
    window.set_default_size(1120, 720);
    window.present();
    crate::test_support::pump_until("path button height", || reload.path_button.height() > 0);
    Shown {
        reload: reload.clone(),
        window: crate::test_support::TestWindow::adopt(window),
    }
}

struct Shown {
    reload: HistoryReload,
    window: crate::test_support::TestWindow,
}

impl Drop for Shown {
    fn drop(&mut self) {
        let _window = &self.window;
        super::island::island_collapse_now(&self.reload);
    }
}

fn header_of(reload: &HistoryReload) -> gtk::Widget {
    reload
        .path_button
        .ancestor(adw::HeaderBar::static_type())
        .expect("header")
}

fn toolbar_of(reload: &HistoryReload) -> adw::ToolbarView {
    let mut current = Some(reload.overlay.clone().upcast::<gtk::Widget>());
    while let Some(widget) = current {
        if let Ok(view) = widget.clone().downcast::<adw::ToolbarView>() {
            return view;
        }
        current = widget.parent();
    }
    panic!("toolbar");
}

fn same_or_under(root: &gtk::Widget, needle: &gtk::Widget) -> bool {
    if root == needle {
        return true;
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if same_or_under(&node, needle) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn toast_ancestor(start: &gtk::Widget) -> Option<adw::ToastOverlay> {
    let mut current = Some(start.clone());
    while let Some(widget) = current {
        if let Ok(overlay) = widget.clone().downcast::<adw::ToastOverlay>() {
            return Some(overlay);
        }
        current = widget.parent();
    }
    None
}

fn find_text(root: &gtk::Widget, text: &str) -> Option<gtk::Widget> {
    if let Some(label) = root.downcast_ref::<gtk::Label>() {
        if label.text().as_str() == text || label.text().contains(text) {
            return Some(root.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_text(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn find_button(root: &gtk::Widget, text: &str) -> Option<gtk::Button> {
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(text) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_button(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn notice_card(reload: &HistoryReload) -> Option<gtk::Widget> {
    fn walk(node: &gtk::Widget) -> Option<gtk::Widget> {
        if node.has_css_class("header-island-card") {
            return Some(node.clone());
        }
        let mut child = node.first_child();
        while let Some(next) = child {
            if let Some(found) = walk(&next) {
                return Some(found);
            }
            child = next.next_sibling();
        }
        None
    }
    walk(reload.picker_host.upcast_ref())
}

fn label_matches(widget: &gtk::Widget, expected: &str) -> bool {
    use gtk::glib::translate::ToGlibPtr;
    let expected = std::ffi::CString::new(expected).expect("label");
    let stash = ToGlibPtr::<*mut gtk::ffi::GtkWidget>::to_glib_none(widget);
    unsafe {
        let msg = gtk::ffi::gtk_test_accessible_check_property(
            stash.0.cast(),
            gtk::ffi::GTK_ACCESSIBLE_PROPERTY_LABEL,
            expected.as_ptr(),
        );
        let matched = msg.is_null();
        if !matched {
            gtk::glib::ffi::g_free(msg.cast());
        }
        matched
    }
}

fn notice(repo: &str, serial: u32, command: &str, duration_ms: u128) -> IslandNotice {
    IslandNotice {
        repo: PathBuf::from(repo),
        serial,
        command: command.to_string(),
        duration_ms,
    }
}

fn git_repo(path: &Path) {
    std::fs::create_dir_all(path).expect("dir");
    let status = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(path)
        .status()
        .expect("git init");
    assert!(status.success());
}

fn press_escape(button: &gtk::ToggleButton) {
    use gtk::glib::translate::IntoGlib;
    let model = button.observe_controllers();
    let keyval = gtk::gdk::Key::Escape.into_glib();
    let state = gtk::gdk::ModifierType::empty();
    for index in 0..model.n_items() {
        let Some(item) = model.item(index) else {
            continue;
        };
        let Ok(controller) = item.downcast::<gtk::EventControllerKey>() else {
            continue;
        };
        let _stopped = controller.emit_by_name::<bool>("key-pressed", &[&keyval, &0u32, &state]);
        return;
    }
    panic!("island key controller");
}

#[gtk::test]
fn body_toast_keeps_the_header_height() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let header = header_of(&reload);
    let h0 = header.height();
    assert!(h0 > 0);
    let text = "Committed on main";
    let toast = adw::Toast::new(text);
    reload.post_toast(toast);
    assert!(
        find_text(reload.path_button.upcast_ref(), text).is_some()
            && reload.path_button.has_css_class("header-island")
            && super::picker::island_notice_visible(&reload)
            && reload.path_hint_anim.state() == adw::AnimationState::Playing
            && find_text(reload.overlay.upcast_ref(), text).is_none(),
        "Committed on main shows on the path button, not the body overlay"
    );
    assert_eq!(header.height(), h0, "header height unchanged");
    let content = toolbar_of(&reload).content().expect("toolbar content");
    assert!(
        same_or_under(&content, reload.overlay.upcast_ref()),
        "toast host belongs to the toolbar content"
    );
    assert!(reload
        .overlay
        .ancestor(adw::HeaderBar::static_type())
        .is_none());
    let host = toast_ancestor(reload.editor.gitignore_sync_button().upcast_ref());
    assert_eq!(host, Some(reload.overlay.clone()));
    let h1 = header.height();
    reload.editor.show_undo_toast_for_test(1, 2);
    let undo = "Stopped tracking 1, started tracking 2";
    assert!(
        find_text(reload.path_button.upcast_ref(), undo).is_some(),
        "undo sentence shows on the path button"
    );
    assert!(
        find_text(reload.overlay.upcast_ref(), undo).is_none(),
        "undo sentence is not a body toast"
    );
    assert_eq!(header.height(), h1);
    assert!(reload.path_button.grab_focus());
    let opened = crate::test_support::try_pump_until_for(1_000, || {
        find_button(reload.picker_host.upcast_ref(), "Undo")
            .is_some_and(|button| button.is_visible())
    });
    assert!(opened, "Undo sits on the hover card");
    let undo_button = find_button(reload.picker_host.upcast_ref(), "Undo").expect("Undo");
    assert!(
        undo_button
            .ancestor(adw::HeaderBar::static_type())
            .is_none(),
        "Undo is not in the header bar"
    );
    let ran = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = std::rc::Rc::clone(&ran);
    let queued = reload.island_queue.borrow().last().cloned();
    let Some(super::session::IslandQueued::Message(message)) = queued else {
        panic!("undo toast is queued");
    };
    message
        .toast
        .connect_button_clicked(move |_| flag.set(true));
    undo_button.emit_clicked();
    assert!(ran.get(), "Undo runs the toast callback");
    assert_eq!(header.height(), h1, "header height stays equal");
    reload.editor.dismiss_undo_toast_for_test();
    crate::test_support::pump_until("undo toast dismissed", || {
        find_text(reload.path_button.upcast_ref(), undo).is_none()
    });
}

#[gtk::test]
fn short_notice_stays_one_line_without_the_height_card() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    super::island::announce_task_complete(&reload, &[notice("/tmp/git-manager", 1, "bash", 5_000)]);
    assert!(super::picker::island_notice_visible(&reload));
    assert!(
        !super::island::island_line_needs_card(&reload),
        "a line that fits does not open the height card"
    );
    assert!(
        !notice_card(&reload).is_some_and(|card| card.is_visible()),
        "a line that fits leaves the height card closed"
    );
    let wide = "Committed on a long branch with a very wide subject. ".repeat(8);
    reload.post_toast(adw::Toast::new(&wide));
    let shown = super::island::concise_notice(&wide);
    assert!(shown.ends_with('…'));
    assert!(shown.chars().count() <= super::island::NOTICE_LINE_CHARS + 1);
    assert_eq!(reload.island_message.label().as_str(), shown);
    assert!(
        !super::island::island_line_needs_card(&reload),
        "a long notice stays one concise line"
    );
}

#[test]
fn concise_notice_keeps_one_short_line() {
    use super::island::{concise_notice, NOTICE_LINE_CHARS};
    assert_eq!(concise_notice("  Pulled 2 commits  "), "Pulled 2 commits");
    assert_eq!(concise_notice("first line\nsecond line"), "first line");
    let long = "a".repeat(NOTICE_LINE_CHARS + 10);
    let shown = concise_notice(&long);
    assert!(shown.ends_with('…'));
    assert_eq!(shown.chars().count(), NOTICE_LINE_CHARS + 1);
}

#[gtk::test]
fn long_notice_stays_concise_and_keeps_the_header_height() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let header = header_of(&reload);
    let h0 = header.height();
    assert!(h0 > 0);
    let sentence = "Committed on a long branch with a very wide subject. ";
    let text = sentence.repeat(8);
    reload.post_toast(adw::Toast::new(&text));
    assert_eq!(header.height(), h0);
    let shown = super::island::concise_notice(&text);
    assert_eq!(reload.island_message.label().as_str(), shown);
    assert!(reload.path_button.grab_focus());
    crate::test_support::drain_pending();
    assert!(
        !notice_card(&reload).is_some_and(|card| card.is_visible()),
        "a concise notice does not open the height card"
    );
    assert_eq!(
        reload.path_button.tooltip_text().as_deref(),
        Some(text.as_str()),
        "the full notice stays on the tooltip"
    );
    assert_eq!(header.height(), h0, "header height is unchanged");
}

fn picker_css() -> &'static str {
    const PICKER: &str = include_str!("picker.rs");
    let start = PICKER
        .find("button.header-repo-path {")
        .expect("path-button CSS");
    let end = PICKER
        .find("overlay-split-view.tools-split > widget.background")
        .expect("picker CSS end");
    &PICKER[start..end]
}

fn css_block<'a>(css: &'a str, selector: &str) -> &'a str {
    let at = css
        .find(selector)
        .unwrap_or_else(|| panic!("missing {selector}"));
    let rest = &css[at..];
    let end = rest
        .find('}')
        .unwrap_or_else(|| panic!("unclosed {selector}"));
    &rest[..=end]
}

#[gtk::test]
fn resting_path_button_stays_header_shaped() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    assert!(
        !reload.path_button.has_css_class("header-island"),
        "resting path button must not be header-island"
    );
    assert!(!reload.path_hint.has_css_class("header-island"));
    super::island::announce_task_complete(&reload, &[notice("/tmp/git-manager", 1, "true", 1_000)]);
    assert!(reload.path_button.has_css_class("header-island"));
    assert!(reload.path_hint.has_css_class("header-island"));
    super::island::island_collapse_now(&reload);
    assert!(
        !reload.path_button.has_css_class("header-island"),
        "collapsed path button must not stay header-island"
    );
    assert!(!reload.path_hint.has_css_class("header-island"));
    let css = picker_css();
    assert!(css.contains("min-width: 240px"));
    let island = css_block(css, "button.header-island {");
    assert!(island.contains("border-radius: 999px"), "{island}");
    assert!(
        !island.contains("padding: 0"),
        "header-island must not zero the padding: {island}"
    );
    let ring = css_block(css, ".header-repo-path-hint-ring {");
    assert!(
        ring.contains("border-radius: 6px"),
        "resting hint ring: {ring}"
    );
}

#[gtk::test]
fn task_notice_shows_count_and_only_the_width_grows() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let header = header_of(&reload);
    let h0 = header.height();
    let button_h = reload.path_button.height();
    let command = "m".repeat(200);
    let notices = vec![
        notice("/tmp/one", 1, "git", 1_000),
        notice("/tmp/two", 2, "true", 2_000),
        notice("/tmp/git-manager", 3, &command, 65_000),
    ];
    super::island::announce_task_complete(&reload, &notices);
    assert_eq!(reload.island_repo.label().as_str(), "git-manager");
    assert_eq!(
        reload.island_command.label().as_str(),
        super::island::concise_notice(&command)
    );
    assert_eq!(reload.island_duration.label().as_str(), "1m 05s");
    assert_eq!(reload.island_badge.label().as_str(), "+2");
    assert!(label_matches(
        reload.island_badge.upcast_ref(),
        "2 more finished tasks"
    ));
    let line = format!("git-manager · {command} · 1m 05s");
    assert_eq!(
        reload.path_button.tooltip_text().as_deref(),
        Some(line.as_str())
    );
    let spoken = format!("Task complete: git-manager, {command}, 1m 05s");
    assert!(label_matches(reload.path_button.upcast_ref(), &spoken));
    assert!(
        !reload.island_command.hexpands(),
        "island command must not hexpand"
    );
    assert!(reload.island_collapse.borrow().is_some());
    let anim = reload
        .island_anim
        .borrow()
        .clone()
        .expect("width animation");
    assert_eq!(anim.duration(), super::picker::PICKER_ANIM_MS);
    assert_eq!(anim.easing(), adw::Easing::EaseOutCubic);
    let from = anim.value_from();
    let to = anim.value_to();
    assert!((240.0..=480.0).contains(&from), "{from}");
    assert!((240.0..=480.0).contains(&to), "{to}");
    assert!(to > from, "from {from} to {to}");
    let mut widths = vec![reload.path_button.width_request()];
    let mut heights = vec![reload.path_button.height()];
    let finished = crate::test_support::try_pump_until_for(1_000, || {
        let width = reload.path_button.width_request();
        if widths.last().copied() != Some(width) {
            widths.push(width);
        }
        heights.push(reload.path_button.height());
        anim.state() == adw::AnimationState::Finished
    });
    if !finished {
        anim.skip();
    }
    crate::test_support::pump_until("island width finished", || {
        anim.state() == adw::AnimationState::Finished
    });
    let end = reload.path_button.width_request();
    if widths.last().copied() != Some(end) {
        widths.push(end);
    }
    heights.push(reload.path_button.height());
    assert!(
        heights.iter().all(|height| *height == button_h),
        "{heights:?}"
    );
    assert_eq!(header.height(), h0);
    assert!(
        widths.windows(2).all(|pair| pair[1] >= pair[0]),
        "width jumped {widths:?}"
    );
    assert!((240..=480).contains(&end), "{widths:?}");
    if widths.len() > 2 {
        assert!(
            widths
                .iter()
                .any(|width| *width > widths[0] && *width < end),
            "width jumped {widths:?}"
        );
    }
}

#[gtk::test]
fn task_notice_tightens_the_line_and_pulses_the_launch_border() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let dir = tempfile::tempdir().expect("temp");
    let repo = dir.path().join("open-repo");
    git_repo(&repo);
    super::repo_watch::load_history(&repo, &reload);
    assert!(
        reload.opened_repo.borrow().is_some(),
        "repository stays open"
    );
    super::island::announce_task_complete(&reload, &[notice("/tmp/git-manager", 1, "bash", 5_000)]);
    assert_eq!(reload.island_repo.label().as_str(), "git-manager");
    assert_eq!(reload.island_command.label().as_str(), "bash");
    assert_eq!(reload.island_duration.label().as_str(), "5s");
    assert!(
        !reload.island_command.hexpands(),
        "island command must not hexpand"
    );
    assert_eq!(reload.island_row.halign(), gtk::Align::Center);
    assert!(
        reload.path_hint.is_visible(),
        "launch border stays visible during the notice"
    );
    assert!(
        reload.path_hint.has_css_class("header-island"),
        "launch border is round with the notice"
    );
    assert_eq!(
        reload.path_hint_anim.state(),
        adw::AnimationState::Playing,
        "launch border pulses during the notice"
    );
    assert!(
        reload.path_button.has_css_class("header-island"),
        "notice button is header-island"
    );
    super::island::island_collapse_now(&reload);
    assert!(
        !reload.path_button.has_css_class("header-island"),
        "collapsed path button must not stay header-island"
    );
    assert!(!reload.path_hint.has_css_class("header-island"));
    assert!(
        !reload.path_hint.is_visible(),
        "launch border hides again while a repository is open"
    );
    assert_ne!(
        reload.path_hint_anim.state(),
        adw::AnimationState::Playing,
        "notice pulse stops when the notice closes"
    );
}

#[gtk::test]
fn task_notice_collapses_and_keeps_the_dot() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let repo = PathBuf::from("/tmp/island-kept");
    reload
        .tools_unseen_complete
        .borrow_mut()
        .insert(repo.clone());
    super::picker::sync_path_done_dot(&reload);
    super::island::announce_task_complete(
        &reload,
        &[notice("/tmp/island-kept", 4, "cargo", 12_000)],
    );
    assert_eq!(
        reload.island_stack.visible_child_name().as_deref(),
        Some("notice")
    );
    assert!(reload.island_collapse.borrow().is_some());
    crate::test_support::pump_until_for(
        || "notice did not collapse".to_string(),
        6_000,
        || {
            reload.island_stack.visible_child_name().as_deref() == Some("path")
                && reload.path_button.width_request() == 240
        },
    );
    assert!(reload.path_done_dot.is_visible());
    assert!(label_matches(reload.path_button.upcast_ref(), "Repository"));
    assert_eq!(reload.island_queue.borrow().len(), 1);
}

#[gtk::test]
fn task_notice_click_switches_repository_and_clears_the_dot() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let dir = tempfile::tempdir().expect("temp");
    let repo = dir.path().join("other");
    git_repo(&repo);
    let repo = repo.canonicalize().expect("canon");
    reload
        .tools_unseen_complete
        .borrow_mut()
        .insert(repo.clone());
    super::picker::sync_path_done_dot(&reload);
    let item = IslandNotice {
        repo: repo.clone(),
        serial: 8,
        command: "make".into(),
        duration_ms: 1_500,
    };
    super::island::announce_task_complete(&reload, &[item]);
    reload.path_button.set_active(true);
    crate::test_support::drain_pending();
    let opened = reload.opened_repo.borrow().clone();
    assert_eq!(opened.as_deref(), Some(repo.as_path()));
    assert!(!reload.path_done_dot.is_visible());
    assert!(!reload.picker_open.get());
    assert!(!reload.path_button.is_active());
    assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Hidden);
    assert!(reload.island_queue.borrow().is_empty());
}

#[gtk::test]
fn task_notice_click_on_the_open_repository_only_collapses() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let dir = tempfile::tempdir().expect("temp");
    let repo = dir.path().join("here");
    git_repo(&repo);
    super::repo_watch::load_history(&repo, &reload);
    let open = reload.opened_repo.borrow().clone().expect("open");
    let item = IslandNotice {
        repo: open.clone(),
        serial: 9,
        command: "test".into(),
        duration_ms: 900,
    };
    super::island::announce_task_complete(&reload, &[item]);
    reload.path_button.set_active(true);
    crate::test_support::drain_pending();
    assert_eq!(reload.opened_repo.borrow().as_deref(), Some(open.as_path()));
    assert!(!reload.picker_open.get());
    assert!(!reload.path_button.is_active());
    assert_eq!(
        reload.island_stack.visible_child_name().as_deref(),
        Some("path")
    );
    assert_eq!(reload.tools_mode.get(), ToolsPaneMode::Hidden);
}

#[gtk::test]
fn task_notice_escape_collapses_without_marking_viewed() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let repo = PathBuf::from("/tmp/island-escape");
    reload.tools_unseen_complete.borrow_mut().insert(repo);
    super::picker::sync_path_done_dot(&reload);
    super::island::announce_task_complete(
        &reload,
        &[notice("/tmp/island-escape", 5, "lint", 3_000)],
    );
    assert!(reload.path_button.grab_focus());
    crate::test_support::pump_until("path button focus", || reload.path_button.is_focus());
    press_escape(&reload.path_button);
    assert_eq!(
        reload.island_stack.visible_child_name().as_deref(),
        Some("path")
    );
    assert!(reload.path_done_dot.is_visible());
    assert!(reload.opened_repo.borrow().is_none());
    assert_eq!(reload.island_queue.borrow().len(), 1);
    assert!(!reload.picker_open.get());
}

#[gtk::test]
fn task_notice_ctrl_o_collapses_before_the_list() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    super::island::announce_task_complete(
        &reload,
        &[notice("/tmp/island-list", 6, "build", 4_000)],
    );
    let window = reload
        .overlay
        .root()
        .expect("root")
        .downcast::<adw::ApplicationWindow>()
        .expect("app window");
    <adw::ApplicationWindow as gtk::gio::prelude::ActionGroupExt>::activate_action(
        &window,
        "open-repository-list",
        None,
    );
    assert!(reload.island_anim.borrow().is_none());
    assert!(reload.picker_open.get());
    assert!(reload.path_button.is_active());
    assert_eq!(
        reload.island_stack.visible_child_name().as_deref(),
        Some("path")
    );
    assert_eq!(reload.path_button.width_request(), 240);
}

#[gtk::test]
fn task_notice_does_not_expand_while_the_picker_is_open() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    reload.picker_open.set(true);
    super::island::announce_task_complete(
        &reload,
        &[notice("/tmp/island-parked", 7, "run", 5_000)],
    );
    assert_eq!(
        reload.island_stack.visible_child_name().as_deref(),
        Some("path")
    );
    assert_eq!(reload.path_button.width_request(), 240);
    assert_eq!(reload.island_queue.borrow().len(), 1);
    assert!(
        !reload.path_button.has_css_class("header-island"),
        "a parked notice does not round the resting button"
    );
}

#[gtk::test]
fn task_notice_click_keeps_the_queue_when_leave_stops() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let dir = tempfile::tempdir().expect("temp");
    let here = dir.path().join("here");
    let other = dir.path().join("other");
    git_repo(&here);
    git_repo(&other);
    let here = here.canonicalize().expect("here");
    let other = other.canonicalize().expect("other");
    super::repo_watch::load_history(&here, &reload);
    let rel = PathBuf::from("note.txt");
    reload
        .editor
        .show_file(&rel, "note.txt", None, "hello", &rel, Some(here.as_path()));
    reload.editor.set_buffer_text_for_test("hello there");
    assert!(reload.editor.is_dirty());
    reload.editor.set_editing_frozen(true);
    reload
        .tools_unseen_complete
        .borrow_mut()
        .insert(other.clone());
    super::picker::sync_path_done_dot(&reload);
    super::island::announce_task_complete(
        &reload,
        &[notice(other.to_str().expect("utf8"), 11, "make", 1_500)],
    );
    assert_eq!(reload.island_queue.borrow().len(), 1);
    reload.path_button.set_active(true);
    crate::test_support::drain_pending();
    assert_eq!(reload.opened_repo.borrow().as_deref(), Some(here.as_path()));
    let kept = {
        let queue = reload.island_queue.borrow();
        queue.iter().any(|item| match item {
            super::session::IslandQueued::Task(task) => task.serial == 11,
            super::session::IslandQueued::Message(_) => false,
        })
    };
    assert!(kept, "cancelled leave keeps the finished task");
    assert!(reload.tools_unseen_complete.borrow().contains(&other));
    assert!(reload.path_done_dot.is_visible());
    assert!(!reload.picker_open.get());
}

#[gtk::test]
fn task_notice_mark_viewed_drops_that_repository_from_the_count() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let alpha = PathBuf::from("/tmp/island-alpha");
    let beta = PathBuf::from("/tmp/island-beta");
    let gamma = PathBuf::from("/tmp/island-gamma");
    super::island::announce_task_complete(
        &reload,
        &[
            notice("/tmp/island-alpha", 21, "one", 1_000),
            notice("/tmp/island-beta", 22, "two", 2_000),
            notice("/tmp/island-gamma", 23, "three", 3_000),
        ],
    );
    assert_eq!(reload.island_badge.label().as_str(), "+2");
    super::island::mark_tools_task_viewed(&reload, &alpha);
    assert_eq!(reload.island_badge.label().as_str(), "+1");
    assert!(reload.island_badge.is_visible());
    let left: Vec<PathBuf> = reload
        .island_queue
        .borrow()
        .iter()
        .filter_map(|item| match item {
            super::session::IslandQueued::Task(task) => Some(task.repo.clone()),
            super::session::IslandQueued::Message(_) => None,
        })
        .collect();
    assert_eq!(left, vec![beta, gamma]);
}

#[test]
fn island_notice_is_its_own_module() {
    let host = include_str!("tools_host.rs");
    let island = include_str!("island.rs");
    assert!(
        island.contains("fn sync_island_count") && !host.contains("fn sync_island_count"),
        "fn sync_island_count missing from island.rs, or still present in tools_host"
    );
    assert!(
        host.contains("fn ensure_tools_busy_poll"),
        "tools_host lost fn ensure_tools_busy_poll"
    );
    assert!(
        host.contains("fn apply_tools_pane_mode"),
        "tools_host lost fn apply_tools_pane_mode"
    );
    assert!(
        island.starts_with("//! Task-complete island notice and card."),
        "island module doc"
    );
    assert!(
        island.contains("fn play_task_complete_sound"),
        "fn play_task_complete_sound missing from island.rs"
    );
}
