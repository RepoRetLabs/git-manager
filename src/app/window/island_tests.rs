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
        !overlay_has_toast(reload.overlay.upcast_ref()),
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
        let _reload = &self.reload;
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

#[gtk::test]
fn open_repo_toast_uses_the_window_overlay() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let tmp = tempfile::tempdir().expect("temp");
    *reload.opened_repo.borrow_mut() = Some(tmp.path().to_path_buf());
    let text = "Committed on main";
    reload.post_toast(adw::Toast::new(text));
    assert!(
        find_text(reload.overlay.upcast_ref(), text).is_some(),
        "open repository toast is not on the window overlay"
    );
    assert!(
        !super::picker::island_notice_visible(&reload),
        "open repository toast still shows the repository-button notice"
    );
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

fn overlay_has_toast(root: &gtk::Widget) -> bool {
    let name = root.type_().name();
    if name.contains("Toast") && !name.contains("Overlay") {
        return true;
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if overlay_has_toast(&node) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn count_css(root: &gtk::Widget, class: &str) -> usize {
    let mut count = usize::from(root.has_css_class(class));
    let mut child = root.first_child();
    while let Some(node) = child {
        count += count_css(&node, class);
        child = node.next_sibling();
    }
    count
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
    let first = toast.clone();
    reload.post_toast(toast);
    assert!(
        find_text(reload.overlay.upcast_ref(), text).is_some()
            && !super::picker::island_notice_visible(&reload)
            && find_text(reload.path_button.upcast_ref(), text).is_none(),
        "Committed on main shows on the window overlay"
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
    first.dismiss();
    crate::test_support::pump_until("first toast dismissed", || {
        find_text(reload.overlay.upcast_ref(), text).is_none()
    });
    reload.editor.show_undo_toast_for_test(1, 2);
    let undo = "Stopped tracking 1, started tracking 2";
    assert!(
        find_text(reload.overlay.upcast_ref(), undo).is_some(),
        "undo sentence shows on the window overlay"
    );
    assert!(
        find_text(reload.path_button.upcast_ref(), undo).is_none(),
        "undo sentence is not on the path button"
    );
    assert_eq!(header.height(), h1);
    let opened = crate::test_support::try_pump_until_for(1_000, || {
        find_button(reload.overlay.upcast_ref(), "Undo").is_some_and(|button| button.is_visible())
    });
    assert!(opened, "Undo sits on the window toast");
    let undo_button = find_button(reload.overlay.upcast_ref(), "Undo").expect("Undo");
    assert!(
        undo_button
            .ancestor(adw::HeaderBar::static_type())
            .is_none(),
        "Undo is not in the header bar"
    );
    assert_eq!(header.height(), h1, "header height stays equal");
    reload.editor.dismiss_undo_toast_for_test();
    crate::test_support::pump_until("undo toast dismissed", || {
        find_text(reload.overlay.upcast_ref(), undo).is_none()
    });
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
    assert!(
        !reload.path_button.has_css_class("header-island"),
        "a window toast must not restyle the path button"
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

#[gtk::test]
fn session_invalid_custom_title_has_one_parent() {
    let _windows = crate::test_support::window_permit();
    let reload = super::center_open::test_reload();
    let _shown = present(&reload);
    let message = "GitHub session needs repair";
    super::github_auth::present_github_session_invalid(&reload, message);
    let on_overlay = find_css(reload.overlay.upcast_ref(), "github-session-invalid-toast");
    let Some(widget) = on_overlay else {
        panic!("custom title is not under the window overlay");
    };
    assert!(widget.parent().is_some(), "custom title has no parent");
    let root = reload.overlay.root().expect("root").upcast::<gtk::Widget>();
    assert_eq!(
        count_css(&root, "github-session-invalid-toast"),
        1,
        "custom title has more than one parent"
    );
}
