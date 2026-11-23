use std::path::Path;

use crate::editor::EditorPane;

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

fn entry_with_placeholder(root: &gtk::Widget, text: &str) -> Option<gtk::Entry> {
    use gtk::prelude::*;
    if let Some(entry) = root.downcast_ref::<gtk::Entry>() {
        if entry.placeholder_text().as_deref() == Some(text) {
            return Some(entry.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = entry_with_placeholder(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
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
    assert!(!panel.is_autohide(), "the Link Helper is an autohide menu");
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
    assert!(
        click_button_named(panel.upcast_ref(), "Close"),
        "Close button missing"
    );
    let hidden = panel.clone();
    crate::test_support::pump_until("the helper releases the keyboard", move || {
        !hidden.is_visible() && hidden.parent().is_some() && !hidden.is_autohide()
    });
    assert!(
        !panel.is_visible() && panel.parent().is_some() && !panel.is_autohide(),
        "hiding the helper destroyed it or left autohide holding keys"
    );
    let caret = pane.clone();
    crate::test_support::pump_until("the editor caret blinks", move || {
        caret.view.has_focus() && caret.view.is_cursor_visible()
    });
    drop(win);
}

#[gtk::test]
fn link_place_on_the_far_right_uses_the_line_end() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let view = sourceview5::View::new();
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    let buffer = view.buffer();
    buffer.set_text("one two three four five six seven eight nine ten eleven twelve\n");
    let win = gtk::Window::new();
    win.set_default_size(80, 240);
    win.set_child(Some(&view));
    let win = crate::test_support::TestWindow::adopt(win);
    crate::test_support::layout_now(&win);
    win.present();
    let probe = view.clone();
    crate::test_support::pump_until("the first line has height", move || {
        let Some(line) = probe.buffer().iter_at_line(0) else {
            return false;
        };
        probe.iter_location(&line).height() > 0
    });
    let line = buffer.iter_at_line(0).expect("line");
    let loc = view.iter_location(&line);
    let (_, y) = view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        loc.x(),
        loc.y() + loc.height() / 2,
    );
    let (bx, by) = view.window_to_buffer_coords(gtk::TextWindowType::Widget, 4_000, y);
    let mut display_end = buffer.iter_at_line(0).expect("line");
    view.forward_display_line_end(&mut display_end);
    let iter = super::link_place_iter(&view, bx, by);
    assert!(display_end.offset() < 40, "the first line did not wrap");
    assert_eq!(
        iter.offset(),
        display_end.offset(),
        "the far right did not sit at the end of the line"
    );
    let mid = buffer.iter_at_offset(display_end.offset() / 2);
    let mid_loc = view.iter_location(&mid);
    let placed = super::link_place_iter(
        &view,
        mid_loc.x() + mid_loc.width() / 2,
        mid_loc.y() + mid_loc.height() / 2,
    );
    assert_ne!(
        placed.offset(),
        display_end.offset(),
        "a character in the line snapped to the line end"
    );
    assert!(
        placed.offset() <= display_end.offset(),
        "a character in the line jumped past the line end"
    );
    let mut row2 = buffer.iter_at_line(0).expect("line");
    assert!(
        view.forward_display_line(&mut row2),
        "the sentence did not wrap onto a second row"
    );
    let mut row2_end = row2.clone();
    let _ = view.forward_display_line_end(&mut row2_end);
    assert!(
        row2_end.offset() > display_end.offset(),
        "the second wrapped row is not past the first"
    );
    let sample = buffer.iter_at_offset(row2.offset().saturating_add(1));
    let sample_loc = view.iter_location(&sample);
    let row2_hit = super::link_place_iter(&view, 4_000, sample_loc.y() + sample_loc.height() / 2);
    assert_eq!(
        row2_hit.offset(),
        row2_end.offset(),
        "the far right of a wrapped row used the first row of the sentence"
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
    let target = crate::host::linux::common::markdown::link_panel::link_drag_target(
        (f64::from(x), 4.0),
        (0.0, 0.0),
        (f64::from(x), f64::from(y)),
    );
    assert_eq!(
        buffer.cursor_position(),
        origin,
        "the grab moved the real caret"
    );
    assert!(
        buffer.tag_table().lookup("gm-link-place").is_none(),
        "the placement mark is a second highlight in the buffer"
    );
    assert!(target.1 > 4.0, "the drag did not move the handle edge");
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

fn label_margin_start(root: &gtk::Widget, text: &str) -> Option<i32> {
    use gtk::prelude::*;
    if let Some(label) = root.downcast_ref::<gtk::Label>() {
        if label.text().as_str() == text {
            return Some(label.margin_start());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = label_margin_start(&node, text) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn widget_with_class(root: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    use gtk::prelude::*;
    if root.has_css_class(class) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = widget_with_class(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn handle_drag_gesture(handle: &gtk::Widget) -> Option<gtk::GestureDrag> {
    use gtk::prelude::*;
    let controllers = handle.observe_controllers();
    for index in 0..controllers.n_items() {
        let Some(item) = controllers.item(index) else {
            continue;
        };
        if let Ok(drag) = item.downcast::<gtk::GestureDrag>() {
            return Some(drag);
        }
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
    assert!(!panel.is_autohide(), "the Link Helper is an autohide menu");
    assert_eq!(pane.view.left_margin(), 8, "the handle indented the editor");
    assert_eq!(
        count_css_class(panel.upcast_ref(), "md-link-handle"),
        0,
        "the grab handle is still inside the Link Helper"
    );
    assert_eq!(
        count_css_class(pane.stack.upcast_ref(), "md-link-handle"),
        1,
        "the grab handle is not beside the bar"
    );
    assert_eq!(
        count_css_class(pane.view.upcast_ref(), "md-link-mock"),
        0,
        "the grab added an overlay to the editor"
    );
    let laid = pane.clone();
    let laid_panel = panel.clone();
    crate::test_support::pump_until("the grab handle is laid out", move || {
        laid_panel.is_visible()
            && widget_with_class(laid.stack.upcast_ref(), "md-link-handle")
                .is_some_and(|handle| handle.width() > 0)
            && widget_with_class(laid.stack.upcast_ref(), "md-link-bar")
                .is_some_and(|bar| bar.height() > 0)
    });
    let handle = widget_with_class(pane.stack.upcast_ref(), "md-link-handle").expect("grab handle");
    let bar = widget_with_class(pane.stack.upcast_ref(), "md-link-bar").expect("placement bar");
    let grip = handle
        .first_child()
        .and_then(|child| child.downcast::<gtk::Image>().ok())
        .expect("grab grip");
    assert_eq!(
        grip.icon_name().as_deref(),
        Some("list-drag-handle-symbolic"),
        "the grab handle does not use the six-dot grip"
    );
    assert!(
        handle.width() >= 36,
        "the grab handle is still the small strip"
    );
    assert!(
        handle.height() > bar.height(),
        "the grab handle is no taller than the text line"
    );
    assert!(
        handle
            .parent()
            .is_some_and(|parent| parent.has_css_class("md-link-marker-layer")),
        "the grab handle is still under the text"
    );
    assert!(
        panel.is_visible() && panel.parent().is_some(),
        "helper closed before the grab"
    );
    let origin = pane.view.buffer().cursor_position();
    let drag = handle_drag_gesture(&handle).expect("grab handle");
    drag.emit_by_name::<()>("drag-begin", &[&0.0_f64, &0.0_f64]);
    assert_eq!(
        count_css_class(pane.stack.upcast_ref(), "md-link-grabbed"),
        1,
        "the grab did not start"
    );
    assert_eq!(
        count_css_class(pane.view.upcast_ref(), "md-link-mock"),
        0,
        "the grab added an overlay to the editor"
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
    assert!(
        !pane.view.is_cursor_visible(),
        "the editor caret stays visible beside the placement bar"
    );
    let line_h = bar.height().max(1);
    let extra = ((f64::from(line_h) * 1.75).round() as i32 - line_h).max(0) / 2;
    let gap = panel.offset().1.unsigned_abs() as i32;
    let (_, pointing) = panel.pointing_to();
    let parked = pointing.y() == 0 || pointing.y() == pane.view.height().saturating_sub(1);
    if parked {
        assert_eq!(gap, 0, "a box on the editor edge kept a gap");
    } else {
        assert_eq!(gap, extra + 5, "the box is not 5 px beyond the grab handle");
    }
    assert_eq!(
        count_css_class(pane.stack.upcast_ref(), "md-link-bar"),
        1,
        "the placement bar is missing from the editor"
    );
    assert_eq!(
        count_css_class(panel.upcast_ref(), "md-link-place-above")
            + count_css_class(panel.upcast_ref(), "md-link-place-below"),
        0,
        "the handle still paints the placement mark"
    );
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let close = button_with_tooltip(panel.upcast_ref(), "Close").expect("close");
    assert_eq!(
        display.parent(),
        close.parent(),
        "display text is not on the close button row"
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

#[test]
fn link_edge_scroll_speeds_up_toward_the_rim() {
    let inner = super::edge_scroll_step(64.0, 400.0).abs();
    let rim = super::edge_scroll_step(4.0, 400.0).abs();
    assert_eq!(super::edge_scroll_step(200.0, 400.0), 0.0);
    assert!(rim > inner, "scroll stays slow at the edge");
    assert!(super::edge_scroll_step(4.0, 400.0) < 0.0);
    assert!(super::edge_scroll_step(396.0, 400.0) > 0.0);
}

#[test]
fn link_box_stops_at_the_editor_edge() {
    let top = super::box_anchor(-20, -40, 18, 400, 300, 200, 80, true, 5);
    assert_eq!(top.y, 0, "the box left the top edge");
    assert!(!top.above, "the box did not stay inside the editor");
    assert_eq!(top.x, 100, "the box did not slide along the top edge");
    let bottom = super::box_anchor(100, 420, 18, 400, 300, 200, 80, true, 5);
    assert_eq!(bottom.y, 299, "the box left the bottom edge");
    assert!(bottom.above, "the box did not stay inside the editor");
    let with_bar = super::box_anchor(120, 160, 18, 400, 300, 200, 80, true, 5);
    assert_eq!(with_bar.y, 160, "the box left the bar");
    assert!(with_bar.above, "the box did not sit above the bar");
}

#[test]
fn link_panel_follow_slows_as_it_arrives() {
    let first = super::ease_toward(0.0, 100.0, 1.0 / 60.0);
    let second = super::ease_toward(first, 100.0, 1.0 / 60.0);
    assert!(
        (8.0..40.0).contains(&first),
        "the box should start quickly, not jump or crawl"
    );
    assert!(
        second - first < first,
        "the box should slow as it reaches the bar"
    );
}

/// Moving the placement must leave the box short of the character until later frames.
#[gtk::test]
fn link_box_eases_toward_the_character() {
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
        "# Header\n\nBody line for the bar.\n",
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let start = pane.view.buffer().start_iter();
    pane.view.buffer().place_cursor(&start);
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
            .is_some_and(|panel| panel.is_visible() && panel.pointing_to().0)
    });
    let panel = link_helper_panel(pane.stack.upcast_ref()).expect("panel");
    pane.view
        .vadjustment()
        .expect("editor adjustment")
        .set_value(0.0);
    let sized = pane.clone();
    crate::test_support::pump_until("the body line has height", move || {
        let buffer = sized.view.buffer();
        let Some(line) = buffer.iter_at_line(2) else {
            return false;
        };
        let loc = sized.view.iter_location(&line);
        let (_, y) =
            sized
                .view
                .buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
        loc.height() >= 8
            && loc.y() >= loc.height() * 2
            && y >= 0
            && y + loc.height() < sized.view.height()
    });
    let line = pane.view.buffer().iter_at_line(2).expect("the body line");
    let loc = pane.view.iter_location(&line);
    let (wx, wy) = pane.view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        loc.x(),
        loc.y() + loc.height() / 2,
    );
    super::place_link_panel_at(&pane.view, &panel, f64::from(wx), f64::from(wy));
    let (_, goal_y) =
        pane.view
            .buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
    let now_y = panel.pointing_to().1.y();
    assert!(
        (now_y - goal_y).abs() > 4,
        "the box jumped onto the character instead of easing toward it"
    );
    let arriving = panel.clone();
    crate::test_support::pump_until("the box arrives on the character", move || {
        (arriving.pointing_to().1.y() - goal_y).abs() <= 2
    });
    drop(win);
}

fn button_labeled(root: &gtk::Widget, name: &str) -> Option<gtk::Button> {
    use gtk::prelude::*;
    if let Some(button) = root.downcast_ref::<gtk::Button>() {
        if button.label().as_deref() == Some(name) {
            return Some(button.clone());
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = button_labeled(&node, name) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn activate_row_labeled(root: &gtk::Widget, text: &str) -> bool {
    use gtk::prelude::*;
    if let Some(row) = root.downcast_ref::<gtk::ListBoxRow>() {
        if link_helper_shows_text(row.upcast_ref(), text) {
            row.emit_activate();
            return true;
        }
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if activate_row_labeled(&node, text) {
            return true;
        }
        child = node.next_sibling();
    }
    false
}

fn open_link_helper(pane: &EditorPane) -> gtk::Popover {
    use gtk::prelude::*;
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
    link_helper_panel(pane.stack.upcast_ref()).expect("panel")
}

#[gtk::test]
fn link_panel_scroll_does_not_reposition_after_window_unmaps() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(900, 600);
    win.set_child(Some(&pane.stack));
    let win = crate::test_support::TestWindow::adopt(win);
    win.present();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let panel = open_link_helper(&pane);
    panel.set_pointing_to(None);
    win.set_child(None::<&gtk::Widget>);
    assert!(!pane.view.is_mapped());
    assert!(pane.view.root().is_none());
    assert!(panel.is_visible());
    let mut parent = pane.view.parent();
    let scroll = loop {
        let widget = parent.expect("editor scroller");
        parent = widget.parent();
        if let Ok(scroll) = widget.downcast::<gtk::ScrolledWindow>() {
            break scroll;
        }
    };
    scroll
        .vadjustment()
        .emit_by_name::<()>("value-changed", &[]);
    assert!(
        !panel.pointing_to().0,
        "an unmapped editor repositioned the Link Helper"
    );
}

#[gtk::test]
fn link_panel_idle_does_not_reposition_after_detach() {
    use gtk::prelude::*;

    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let pane = EditorPane::new(None);
    let win = gtk::Window::new();
    win.set_default_size(900, 600);
    win.set_child(Some(&pane.stack));
    let win = crate::test_support::TestWindow::adopt(win);
    win.present();
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        "# Header\n\nBody.\n",
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    crate::test_support::pump_until("the editor is mapped", || pane.view.is_mapped());
    super::present_link_helper(&pane);
    let panel = link_helper_panel(pane.stack.upcast_ref()).expect("panel");
    panel.set_pointing_to(None);
    win.set_child(None::<&gtk::Widget>);
    assert!(pane.view.root().is_none());
    let idle_finished = std::rc::Rc::new(std::cell::Cell::new(false));
    let completed = idle_finished.clone();
    gtk::glib::idle_add_local_once(move || completed.set(true));
    crate::test_support::pump_until("the queued placement turn ran", || idle_finished.get());
    assert!(
        !panel.pointing_to().0,
        "an idle callback repositioned the detached Link Helper"
    );
}

#[test]
fn link_map_height_is_the_rows_not_a_tall_slot() {
    assert_eq!(super::map_list_height(&[32, 32], 220), 64);
    assert_eq!(super::map_list_height(&[32, 32, 32], 220), 96);
    assert_eq!(super::map_list_height(&[100, 100, 100], 220), 220);
    assert_eq!(super::map_list_height(&[], 220), 0);
}

#[test]
fn link_box_uses_the_natural_size_before_the_popover_is_allocated() {
    assert_eq!(super::settled_span(0, 180), 180);
    assert_eq!(super::settled_span(1, 180), 180);
    assert_eq!(super::settled_span(220, 180), 220);
}

#[test]
fn the_source_editor_does_not_follow_markdown_links() {
    let editor = include_str!("../worktree/editor.rs");
    assert!(
        !editor.contains("fn activate_markdown_link")
            && !editor.contains("fn bind_markdown_link_click"),
        "the source view still follows markdown links"
    );
    let preview = include_str!("preview.rs");
    assert!(
        preview.contains("fn md_handle_link"),
        "the preview lost link clicks"
    );
}

#[test]
fn link_insert_needs_display_and_a_real_address() {
    assert!(!super::link_fields_ready("", "./a.md", None, None));
    assert!(!super::link_fields_ready("   ", "./a.md", None, None));
    assert!(!super::link_fields_ready("Docs", "", None, None));
    assert!(!super::link_fields_ready("Docs", "#", None, None));
    assert!(super::link_fields_ready("Docs", "./a.md", None, None));
    assert!(super::link_fields_ready("Docs", "#header", None, None));
}

#[gtk::test]
fn link_insert_stays_off_until_both_fields_are_filled() {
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
        "Body.\n",
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let panel = open_link_helper(&pane);
    let insert = button_labeled(panel.upcast_ref(), "Insert").expect("Insert");
    assert!(!insert.is_sensitive(), "Insert is active with empty fields");
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let address = entry_with_placeholder(panel.upcast_ref(), "hyperlink address").expect("address");
    display.set_text("Docs");
    assert!(!insert.is_sensitive(), "Insert is active with no address");
    address.set_text("./a.md");
    assert!(
        insert.is_sensitive(),
        "Insert stayed off with both fields filled"
    );
    drop(win);
}

#[gtk::test]
fn link_map_closes_after_a_heading_choice() {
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
        "# Header\n\n## Nested\n\nBody.\n",
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let panel = open_link_helper(&pane);
    assert!(
        click_button_named(panel.upcast_ref(), "Markdown Map"),
        "Markdown Map missing"
    );
    let growing = panel.clone();
    let list_past_frame = std::rc::Rc::new(std::cell::Cell::new(false));
    let watch_list = list_past_frame.clone();
    crate::test_support::pump_until("the map eases open", move || {
        if let Some(host) = widget_with_class(growing.upcast_ref(), "md-link-map") {
            if host.is_visible()
                && host.height() > 0
                && host
                    .first_child()
                    .is_some_and(|child| child.height() > host.height())
            {
                watch_list.set(true);
            }
        }
        widget_with_class(growing.upcast_ref(), "md-link-map")
            .is_some_and(|host| host.is_visible() && host.height() > 40 && host.height() < 200)
    });
    assert!(
        !list_past_frame.get(),
        "the heading list is taller than the map frame"
    );
    let listed = panel.clone();
    crate::test_support::pump_until("the heading list settles", move || {
        link_helper_shows_text(listed.upcast_ref(), "Header")
            && link_helper_shows_text(listed.upcast_ref(), "Nested")
    });
    assert_eq!(
        label_margin_start(panel.upcast_ref(), "Header"),
        Some(8),
        "a top heading is not flush with the map"
    );
    assert_eq!(
        label_margin_start(panel.upcast_ref(), "Nested"),
        Some(20),
        "a nested heading does not indent like the Markdown Map"
    );
    let open_height = panel.height();
    assert!(
        activate_row_labeled(panel.upcast_ref(), "Header"),
        "the heading row was not selectable"
    );
    let closing = panel.clone();
    let saw_short = std::rc::Rc::new(std::cell::Cell::new(false));
    let watch = saw_short.clone();
    crate::test_support::pump_until("the map leaves the box", move || {
        if let Some(host) = widget_with_class(closing.upcast_ref(), "md-link-map") {
            let height = host.height();
            if host.is_visible() && (1..24).contains(&height) {
                watch.set(true);
            }
        }
        let map_gone = widget_with_class(closing.upcast_ref(), "md-link-map")
            .is_none_or(|host| !host.is_visible() || host.height() == 0);
        map_gone && closing.height() + 24 < open_height
    });
    assert!(saw_short.get(), "the map jumped the last part of the close");
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let address = entry_with_placeholder(panel.upcast_ref(), "hyperlink address").expect("address");
    assert_eq!(display.text().as_str(), "Header");
    assert_eq!(address.text().as_str(), "#header");
    assert!(
        panel.is_visible(),
        "choosing a heading closed the Link Helper"
    );
    drop(win);
}

#[gtk::test]
fn link_bar_on_a_text_link_fills_the_fields_and_insert_replaces_it() {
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
    let body = "See [Docs](./a.md) and ![Pic](./a.png).\n";
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        body,
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let docs = i32::try_from(body.find("Docs").expect("docs")).expect("offset");
    pane.view
        .buffer()
        .place_cursor(&pane.view.buffer().iter_at_offset(docs));
    let panel = open_link_helper(&pane);
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let address = entry_with_placeholder(panel.upcast_ref(), "hyperlink address").expect("address");
    assert_eq!(display.text().as_str(), "Docs");
    assert_eq!(address.text().as_str(), "./a.md");
    let tag = pane
        .view
        .buffer()
        .tag_table()
        .lookup("gm-link-wash")
        .expect("wash");
    assert!(
        pane.view.buffer().iter_at_offset(docs).has_tag(&tag),
        "the text link has no wash"
    );
    display.set_text("New");
    address.set_text("./b.md");
    assert!(
        click_button_named(panel.upcast_ref(), "Insert"),
        "Insert missing"
    );
    let written = pane.view.buffer();
    let text = written.text(&written.start_iter(), &written.end_iter(), true);
    assert_eq!(text.as_str(), "See [New](./b.md) and ![Pic](./a.png).\n");
    drop(win);
}

#[gtk::test]
fn link_bar_clears_the_fields_after_leaving_the_link() {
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
    let body = "See [Docs](./a.md) and more.\n";
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        body,
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let docs = i32::try_from(body.find("Docs").expect("docs")).expect("offset");
    pane.view
        .buffer()
        .place_cursor(&pane.view.buffer().iter_at_offset(docs));
    let panel = open_link_helper(&pane);
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let address = entry_with_placeholder(panel.upcast_ref(), "hyperlink address").expect("address");
    assert_eq!(display.text().as_str(), "Docs");
    assert_eq!(address.text().as_str(), "./a.md");
    let away = i32::try_from(body.find(" and").expect("away")).expect("offset");
    super::set_link_at(&pane.view, away);
    super::sync_link_under_bar(&pane.view);
    assert_eq!(display.text().as_str(), "", "display kept the old link");
    assert_eq!(address.text().as_str(), "", "address kept the old link");
    drop(win);
}

#[gtk::test]
fn link_bar_on_a_picture_does_not_fill_the_fields() {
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
    let body = "See ![Pic](./a.png) now.\n";
    pane.show_file(
        Path::new("README.md"),
        "README.md",
        None,
        body,
        Path::new("README.md"),
        Some(Path::new(".")),
    );
    let pic = i32::try_from(body.find("Pic").expect("pic")).expect("offset");
    pane.view
        .buffer()
        .place_cursor(&pane.view.buffer().iter_at_offset(pic));
    let panel = open_link_helper(&pane);
    let display = entry_with_placeholder(panel.upcast_ref(), "display text").expect("display");
    let address = entry_with_placeholder(panel.upcast_ref(), "hyperlink address").expect("address");
    assert_eq!(display.text().as_str(), "");
    assert_eq!(address.text().as_str(), "");
    let tagged = pane
        .view
        .buffer()
        .tag_table()
        .lookup("gm-link-wash")
        .is_some_and(|tag| pane.view.buffer().iter_at_offset(pic).has_tag(&tag));
    assert!(!tagged, "a picture link took the text-link wash");
    drop(win);
}
