//! Path-button notice and the body toast overlay.

use std::path::Path;

use adw::prelude::*;
use gtk::prelude::WidgetExt;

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

#[gtk::test]
fn terminal_busy_idle_does_not_emit_completion() {
    let _permit = crate::test_support::window_permit();
    let reload = crate::app::window::center_open::test_reload();
    let repo = Path::new("/tmp/git-manager-probe");
    let page = reload
        .tools_tabs
        .append(&gtk::Box::new(gtk::Orientation::Vertical, 0));
    page.set_keyword(&crate::pane::tools_tab_id(9, repo));
    reload.tools_shell_pid.borrow_mut().insert(9, 0);
    reload.tools_busy.borrow_mut().insert(9);
    super::tools_host::probe_tools_busy(&reload);
    assert!(
        reload.island_queue.borrow().is_empty(),
        "terminal transition emitted a task notice"
    );
    assert!(
        reload.tools_busy.borrow().is_empty(),
        "terminal busy indication did not clear"
    );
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
    reload.post_toast(adw::Toast::new("Task finished"));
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
    reload.post_toast(adw::Toast::new("Notice"));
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

#[test]
fn island_notice_is_its_own_module() {
    let host = include_str!("tools_host.rs");
    let island = include_str!("island.rs");
    assert!(
        host.contains("fn ensure_tools_busy_poll"),
        "tools_host lost fn ensure_tools_busy_poll"
    );
    assert!(
        host.contains("fn apply_tools_pane_mode"),
        "tools_host lost fn apply_tools_pane_mode"
    );
    assert!(
        island.starts_with("//! Main-window toast island notice and card."),
        "island module doc"
    );
    assert!(
        island.contains("fn play_app_success"),
        "fn play_app_success missing from island.rs"
    );
}

fn find_css(root: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if root.has_css_class(class) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_css(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn queued_titles(reload: &HistoryReload) -> Vec<String> {
    reload
        .island_queue
        .borrow()
        .iter()
        .map(|item| match item {
            super::session::IslandQueued::Message(message) => {
                message.toast.title().unwrap_or_default().to_string()
            }
        })
        .collect()
}

/// Small cap recorded next to the queue. The test names 8 before the constant exists.
const NOTICE_QUEUE_CAP: usize = 8;

#[gtk::test]
fn island_queue_stops_at_cap() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    for index in 0..=NOTICE_QUEUE_CAP {
        reload.post_toast(adw::Toast::new(&format!("queued-{index}")));
    }
    let titles = queued_titles(&reload);
    assert_eq!(
        super::island::ISLAND_QUEUE_CAP,
        NOTICE_QUEUE_CAP,
        "the cap recorded next to the queue"
    );
    assert!(
        titles.len() <= NOTICE_QUEUE_CAP,
        "island queue grew to {}, past the cap of {NOTICE_QUEUE_CAP}",
        titles.len()
    );
    assert_eq!(
        titles.last().map(String::as_str),
        Some("queued-8"),
        "the newest notice stays at the end of the queue"
    );
}

#[gtk::test]
fn identical_title_does_not_add_a_second_row() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    reload.post_toast(adw::Toast::new("Same notice"));
    reload.post_toast(adw::Toast::new("Same notice"));
    let titles = queued_titles(&reload);
    assert_eq!(
        titles.len(),
        1,
        "identical title added a second row: {titles:?}"
    );
}

#[gtk::test]
fn session_invalid_custom_title_has_one_parent() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    reload.island_over_button.set(true);
    reload.island_card.set_visible(true);
    let message = "GitHub session needs repair";
    super::github_auth::present_github_session_invalid(&reload, message);
    let card = reload.island_card_custom.upcast_ref::<gtk::Widget>();
    let sink = reload.island_toast_sink.upcast_ref::<gtk::Widget>();
    let on_card = find_css(card, "github-session-invalid-toast");
    let on_sink = find_css(sink, "github-session-invalid-toast");
    assert!(
        on_card.is_some() && on_sink.is_none(),
        "custom title card={} sink={}",
        on_card.is_some(),
        on_sink.is_some()
    );
}

#[gtk::test]
fn notice_still_lets_the_button_toggle() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    reload.post_toast(adw::Toast::new("Still listed"));
    assert!(super::picker::island_notice_visible(&reload));
    let took = super::island::island_take_activate(&reload, &reload.path_button);
    assert!(
        !took,
        "a notice still lets the repository button toggle the list"
    );
    assert!(
        super::picker::island_notice_visible(&reload),
        "the notice stays while the button toggles"
    );
    assert_eq!(reload.island_queue.borrow().len(), 1);
}
