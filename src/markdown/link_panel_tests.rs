use std::path::Path;

use crate::worktree::editor::EditorPane;

fn click_button_named(root: &gtk::Widget, name: &str) -> bool {
    use gtk::prelude::*;
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        let label = button
            .label()
            .map(|text| text.to_string())
            .unwrap_or_default();
        let tip = button
            .tooltip_text()
            .map(|text| text.to_string())
            .unwrap_or_default();
        if label == name || tip == name {
            button.emit_clicked();
            return true;
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if click_button_named(&node, name) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn link_helper_shows_text(root: &gtk::Widget, text: &str) -> bool {
    use gtk::prelude::*;
    if let Some(label) = root.downcast_ref::<gtk::Label>() {
        if label.text().as_str() == text {
            return label.is_visible();
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if link_helper_shows_text(&node, text) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn link_helper_panel(root: &gtk::Widget) -> Option<gtk::Popover> {
    use gtk::prelude::*;
    if let Some(pop) = root.downcast_ref::<gtk::Popover>() {
        if pop.has_css_class("md-link-panel") {
            return Some(pop.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = link_helper_panel(&node) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

/// The heading list stays inside the Link Helper. A later hide, including the
/// header Markdown Map path, does not destroy the panel or leave it grabbing keys.
#[gtk::test]
fn link_helper_keeps_the_heading_list_and_releases_on_hide() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(900, 600);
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
        Some(Path::new(".")),
    );
    assert!(
        click_button_named(pane.md_helper.group.upcast_ref(), "Link"),
        "Link button missing"
    );
    assert!(
        click_button_named(pane.stack.upcast_ref(), "Link Helper"),
        "Link Helper row missing"
    );
    let ready = pane.clone();
    crate::test_support::pump_until("the link helper is open", move || {
        link_helper_panel(ready.stack.upcast_ref())
            .is_some_and(|panel| panel.is_visible() && panel.parent().is_some())
    });
    let panel = link_helper_panel(pane.stack.upcast_ref()).expect("panel");
    assert!(
        click_button_named(panel.upcast_ref(), "Markdown Map"),
        "Markdown Map missing"
    );
    let listed = panel.clone();
    crate::test_support::pump_until("the heading list settles", move || {
        listed.is_visible()
            && listed.parent().is_some()
            && link_helper_shows_text(listed.upcast_ref(), "Header")
    });
    assert!(
        panel.is_visible() && panel.parent().is_some(),
        "the heading list closed the Link Helper"
    );
    assert!(
        link_helper_shows_text(panel.upcast_ref(), "Header"),
        "the heading list did not show a header to pick"
    );
    panel.popdown();
    let hidden = panel.clone();
    crate::test_support::pump_until("the helper releases the keyboard", move || {
        !hidden.is_visible() && hidden.parent().is_some() && !hidden.is_autohide()
    });
    assert!(
        !panel.is_visible() && panel.parent().is_some() && !panel.is_autohide(),
        "hiding the helper destroyed it or left autohide holding keys"
    );
    assert!(
        pane.view.grab_focus(),
        "the editor did not take the keyboard back"
    );
    drop(win);
}

/// Dragging the grab handle paints a mock insert mark. The real caret stays
/// until the button is released, so the helper is not pulled along with it.
#[gtk::test]
fn link_handle_drag_shows_a_mock_and_keeps_the_insert_mark() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let view = sourceview5::View::new();
    let buffer = view.buffer();
    buffer.set_text("alpha\nbeta\ngamma\n");
    let win = gtk::Window::new();
    win.set_default_size(480, 320);
    win.set_child(Some(&view));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    let probe = view.clone();
    crate::test_support::pump_until("the editor lines have height", move || {
        let Some(line) = probe.buffer().iter_at_line(2) else {
            return false;
        };
        let loc = probe.iter_location(&line);
        loc.height() > 0 && loc.y() > loc.height()
    });
    let start = buffer.iter_at_offset(0);
    buffer.place_cursor(&start);
    let origin = buffer.cursor_position();
    let line = buffer.iter_at_line(2).expect("line");
    let loc = view.iter_location(&line);
    let (x, y) = view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        loc.x(),
        loc.y() + loc.height() / 2,
    );
    let mock = crate::markdown::link_panel::install_link_mock(&view);
    let target = crate::markdown::link_panel::apply_link_handle_motion(
        &view,
        &mock,
        (f64::from(x), 4.0),
        (0.0, 0.0),
        (f64::from(x), f64::from(y)),
    );
    assert_eq!(
        buffer.cursor_position(),
        origin,
        "the grab moved the real caret"
    );
    assert!(mock.shown(), "the mock caret is hidden");
    crate::markdown::link_panel::finish_link_handle_drag(&view, &mock, target);
    assert_ne!(
        buffer.cursor_position(),
        origin,
        "release left the real caret where the drag started"
    );
    drop(win);
}

fn count_css_class(root: &gtk::Widget, class: &str) -> usize {
    use gtk::prelude::*;
    let mut count = usize::from(root.has_css_class(class));
    let mut child = root.first_child();
    while let Some(node) = child {
        count += count_css_class(&node, class);
        child = node.next_sibling();
    }
    count
}

fn link_handle_gesture(root: &gtk::Widget) -> Option<gtk::GestureDrag> {
    use gtk::prelude::*;
    if root.has_css_class("md-link-handle") {
        let controllers = root.observe_controllers();
        for index in 0..controllers.n_items() {
            let Some(item) = controllers.item(index) else {
                continue;
            };
            if let Ok(drag) = item.downcast::<gtk::GestureDrag>() {
                return Some(drag);
            }
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = link_handle_gesture(&node) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

/// The mock is already on the editor before the grab. Starting the drag does
/// not add another child, and the helper stays open.
#[gtk::test]
fn link_handle_press_keeps_the_helper_open() {
    use gtk::glib::prelude::ObjectExt;
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(900, 600);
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
        Some(Path::new(".")),
    );
    assert!(
        click_button_named(pane.md_helper.group.upcast_ref(), "Link"),
        "Link button missing"
    );
    assert!(
        click_button_named(pane.stack.upcast_ref(), "Link Helper"),
        "Link Helper row missing"
    );
    let ready = pane.clone();
    crate::test_support::pump_until("the link helper is open", move || {
        link_helper_panel(ready.stack.upcast_ref())
            .is_some_and(|panel| panel.is_visible() && panel.parent().is_some())
    });
    let panel = link_helper_panel(pane.stack.upcast_ref()).expect("panel");
    let before = count_css_class(pane.view.upcast_ref(), "md-link-mock");
    assert_eq!(
        before, 1,
        "the mock is created during the grab instead of before it"
    );
    let origin = pane.view.buffer().cursor_position();
    let drag = link_handle_gesture(panel.upcast_ref()).expect("grab handle");
    drag.emit_by_name::<()>("drag-begin", &[&0.0_f64, &0.0_f64]);
    assert_eq!(
        count_css_class(panel.upcast_ref(), "md-link-grabbed"),
        1,
        "the grab did not start"
    );
    assert_eq!(
        count_css_class(pane.view.upcast_ref(), "md-link-mock"),
        before,
        "the grab added a child to the editor"
    );
    assert!(
        panel.is_visible() && panel.parent().is_some(),
        "the grab closed the Link Helper"
    );
    assert_eq!(
        pane.view.buffer().cursor_position(),
        origin,
        "the grab moved the real caret"
    );
    drag.emit_by_name::<()>("drag-end", &[&0.0_f64, &0.0_f64]);
    let settled = panel.clone();
    crate::test_support::pump_until("the helper settles after the grab", move || {
        settled.is_visible() && settled.parent().is_some()
    });
    assert!(
        panel.is_visible() && panel.parent().is_some(),
        "releasing the grab closed the Link Helper"
    );
    drop(win);
}
