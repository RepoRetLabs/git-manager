//! Link Helper popover. File choice, heading list, and the grab handle.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use gtk::glib::clone;
use gtk::prelude::*;

use crate::markdown::helper::{
    caret_facts, helper_markdown, helper_rel, helper_view, prepare_edit,
};
use crate::worktree::editor::EditorPane;

#[derive(Clone, Copy, PartialEq, Eq)]
enum LinkHold {
    /// Autohide may hide the panel. It stays parented and drops the key grab.
    None,
    /// File dialog is open.
    File,
    /// Heading list is changing size inside the panel.
    List,
    /// The grab handle is moving the caret.
    Drag,
    /// Esc or Insert asked to close.
    Dismiss,
}

fn arm_link_hold(panel: &gtk::Popover, hold: &Rc<Cell<LinkHold>>, why: LinkHold) {
    hold.set(why);
    panel.set_autohide(false);
}

fn open_link_panel(slot: &Rc<RefCell<Option<gtk::Popover>>>) -> Option<gtk::Popover> {
    let held = slot.borrow();
    held.clone()
}

pub(crate) fn present_link_helper(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    let open = pane.md_helper.link_panel.borrow().clone();
    if let Some(open) = open {
        open.unparent();
    }
    let handle = link_handle();
    let display = gtk::Entry::builder()
        .placeholder_text("display text")
        .hexpand(true)
        .build();
    let address = gtk::Entry::builder()
        .placeholder_text("hyperlink address")
        .hexpand(true)
        .build();
    let selected = selection_text(&view).unwrap_or_default();
    display.set_text(&selected);
    address.set_text("");
    let list = gtk::ListBox::new();
    list.set_selection_mode(gtk::SelectionMode::None);
    list.add_css_class("md-link-headings");
    let empty = gtk::Label::builder()
        .label("No headings")
        .css_classes(["dim-label"])
        .xalign(0.0)
        .margin_start(6)
        .margin_top(6)
        .margin_bottom(6)
        .build();
    let scrolled = gtk::ScrolledWindow::builder()
        .child(&list)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .build();
    scrolled.set_min_content_height(120);
    scrolled.set_max_content_height(220);
    scrolled.set_propagate_natural_height(true);
    let list_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list_host.append(&empty);
    list_host.append(&scrolled);
    list_host.set_visible(false);
    let entries = Rc::new(RefCell::new(
        Vec::<crate::markdown::index::IndexEntry>::new(),
    ));
    let slot = pane.md_helper.link_panel.clone();
    let hold = Rc::new(Cell::new(LinkHold::None));
    list.connect_row_activated(clone!(
        #[strong]
        entries,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        list_host,
        #[strong]
        slot,
        #[strong]
        hold,
        move |_, row| {
            let idx = row.index();
            if idx < 0 {
                return;
            }
            let borrowed = entries.borrow();
            let Some(entry) = borrowed.get(idx as usize).cloned() else {
                return;
            };
            let pairs: Vec<(u32, String)> = borrowed
                .iter()
                .map(|item| (item.line, item.text.clone()))
                .collect();
            drop(borrowed);
            let refs: Vec<(u32, &str)> = pairs
                .iter()
                .map(|(line, text)| (*line, text.as_str()))
                .collect();
            choose_link_heading(&display, &address, &entry.text, entry.line, &refs);
            let Some(panel) = open_link_panel(&slot) else {
                return;
            };
            // Hiding the list resizes the popover. Hold it open across that.
            arm_link_hold(&panel, &hold, LinkHold::List);
            list_host.set_visible(false);
            release_link_hold(panel, hold.clone(), LinkHold::List, true);
        }
    ));
    let map = gtk::Button::with_label("Markdown Map");
    map.add_css_class("flat");
    let view_map = view.clone();
    map.connect_clicked(clone!(
        #[strong]
        entries,
        #[strong]
        list_host,
        #[strong]
        list,
        #[strong]
        empty,
        #[strong]
        scrolled,
        #[strong]
        slot,
        #[strong]
        hold,
        move |_| {
            let show = !list_host.is_visible();
            if show {
                let buf = view_map.buffer();
                let full = buf
                    .text(&buf.start_iter(), &buf.end_iter(), true)
                    .to_string();
                let found = crate::markdown::index::entries_from_markdown(&full);
                refill_link_headings(&list, &empty, &scrolled, &found);
                *entries.borrow_mut() = found;
            }
            let Some(panel) = open_link_panel(&slot) else {
                return;
            };
            // The list resizes this popover. Autohide treats that as an outside click.
            arm_link_hold(&panel, &hold, LinkHold::List);
            list_host.set_visible(show);
            release_link_hold(panel, hold.clone(), LinkHold::List, true);
        }
    ));
    let file_icon = gtk::Image::from_icon_name("system-search-symbolic");
    file_icon.set_pixel_size(16);
    let file = gtk::Button::builder()
        .child(&file_icon)
        .has_frame(false)
        .tooltip_text("File")
        .css_classes(["flat"])
        .build();
    file.update_property(&[gtk::accessible::Property::Label("File".into())]);
    let insert = gtk::Button::with_label("Insert");
    insert.add_css_class("suggested-action");
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.append(&map);
    actions.append(&file);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    actions.append(&spacer);
    actions.append(&insert);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.append(&display);
    column.append(&address);
    column.append(&actions);
    column.append(&list_host);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    root.set_margin_top(8);
    root.set_margin_bottom(8);
    root.set_margin_start(8);
    root.set_margin_end(8);
    root.append(&handle);
    root.append(&column);
    let panel = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .position(gtk::PositionType::Top)
        .child(&root)
        .build();
    panel.add_css_class("md-link-panel");
    let hold_closed = hold.clone();
    let slot_closed = slot.clone();
    panel.connect_closed(move |panel| match hold_closed.get() {
        LinkHold::Dismiss => {
            hold_closed.set(LinkHold::None);
            let panel = panel.clone();
            let slot = slot_closed.clone();
            gtk::glib::idle_add_local_once(move || release_link_panel(&panel, &slot));
        }
        LinkHold::File | LinkHold::List | LinkHold::Drag | LinkHold::None => {
            // A hide drops the key grab after this signal returns. Reopening
            // from here runs while GTK still holds the press.
            let panel = panel.clone();
            gtk::glib::idle_add_local_once(move || {
                if panel.is_visible() || panel.parent().is_none() {
                    return;
                }
                panel.set_autohide(false);
            });
        }
    });
    let mock = install_link_mock(&view);
    bind_link_handle(&view, handle.upcast_ref(), &panel, &hold, &mock);
    bind_link_panel_keys(pane, &view, &panel, &display, &address, &hold);
    insert.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        view,
        #[weak]
        panel,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        hold,
        move |_| {
            if commit_link_panel(&pane, &view, &display, &address) {
                dismiss_link_panel(&panel, &hold);
            }
        }
    ));
    file.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        view,
        #[strong]
        address,
        #[weak]
        panel,
        #[strong]
        hold,
        move |_| {
            let root = {
                let held = pane.md_workdir.borrow();
                held.clone()
            };
            let from = helper_rel(&pane);
            let (Some(root), Some(from)) = (root, from) else {
                return;
            };
            present_link_file(&view, &root, &from, &address, &panel, &hold);
        }
    ));
    watch_link_panel(pane, &view);
    panel.set_parent(&view);
    {
        let mut held = pane.md_helper.link_panel.borrow_mut();
        *held = Some(panel.clone());
    }
    place_link_panel(&view, &panel);
    panel.popup();
    display.grab_focus();
}

fn link_handle() -> gtk::Box {
    let handle = gtk::Box::new(gtk::Orientation::Vertical, 0);
    handle.add_css_class("md-link-handle");
    handle.set_cursor_from_name(Some("grab"));
    handle.set_size_request(18, -1);
    handle.set_tooltip_text(Some("Move the caret"));
    handle.set_valign(gtk::Align::Fill);
    let grip = gtk::Label::new(Some("⋮"));
    grip.set_halign(gtk::Align::Center);
    grip.set_valign(gtk::Align::Center);
    grip.set_hexpand(true);
    grip.set_vexpand(true);
    handle.append(&grip);
    handle
}

fn refill_link_headings(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    scrolled: &gtk::ScrolledWindow,
    entries: &[crate::markdown::index::IndexEntry],
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let none = entries.is_empty();
    empty.set_visible(none);
    scrolled.set_visible(!none);
    for entry in entries {
        let label = gtk::Label::builder()
            .label(&entry.text)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .build();
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&label));
        list.append(&row);
    }
}

fn choose_link_heading(
    display: &gtk::Entry,
    address: &gtk::Entry,
    heading: &str,
    line: u32,
    pairs: &[(u32, &str)],
) {
    let Some(slug) = crate::markdown::links::slug_for_heading(pairs, line) else {
        return;
    };
    fill_link_heading(display, address, heading, &slug);
}

fn fill_link_heading(display: &gtk::Entry, address: &gtk::Entry, heading: &str, slug: &str) {
    let fields = crate::markdown::links::heading_fields(heading, slug);
    display.set_text(&fields.display);
    address.set_text(&fields.address);
}

fn fill_link_file(address: &gtk::Entry, root: &Path, from: &Path, target: &Path) {
    let Some(rel) = crate::markdown::links::file_address(root, from, target) else {
        return;
    };
    address.set_text(&rel);
}

fn dismiss_link_panel(panel: &gtk::Popover, hold: &Rc<Cell<LinkHold>>) {
    hold.set(LinkHold::Dismiss);
    panel.set_autohide(true);
    panel.popdown();
}

/// Clear a file or list hold after the popover has finished resizing.
/// Does not call `popup`. A hidden panel stays hidden.
fn release_link_hold(
    panel: gtk::Popover,
    hold: Rc<Cell<LinkHold>>,
    why: LinkHold,
    restore_autohide: bool,
) {
    gtk::glib::idle_add_local_once(move || {
        if hold.get() != why {
            return;
        }
        hold.set(LinkHold::None);
        if restore_autohide && panel.parent().is_some() && panel.is_visible() {
            panel.set_autohide(true);
        }
    });
}

fn release_link_panel(panel: &gtk::Popover, slot: &Rc<RefCell<Option<gtk::Popover>>>) {
    if panel.is_visible() {
        return;
    }
    let current = slot.borrow_mut().take();
    let same = current.as_ref().is_some_and(|open| open == panel);
    if !same {
        *slot.borrow_mut() = current;
    }
    if panel.parent().is_some() {
        panel.unparent();
    }
}

fn present_link_file(
    view: &sourceview5::View,
    root: &Path,
    from: &Path,
    address: &gtk::Entry,
    panel: &gtk::Popover,
    hold: &Rc<Cell<LinkHold>>,
) {
    use gtk::gio::prelude::FileExt;
    let Some(window) = view
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
    else {
        return;
    };
    let dialog = gtk::FileDialog::builder()
        .title("File")
        .modal(true)
        .accept_label("Choose")
        .build();
    let parent = from.parent().filter(|dir| !dir.as_os_str().is_empty());
    let start = match parent {
        Some(dir) => root.join(dir),
        None => root.to_path_buf(),
    };
    if start.is_dir() {
        dialog.set_initial_folder(Some(&gtk::gio::File::for_path(&start)));
    }
    let address = address.clone();
    let panel = panel.clone();
    let view = view.clone();
    let root = root.to_path_buf();
    let from = from.to_path_buf();
    let hold = hold.clone();
    // The dialog takes focus. Autohide would hide this panel and leave it
    // holding the keyboard until Esc.
    arm_link_hold(&panel, &hold, LinkHold::File);
    dialog.open(Some(&window), gtk::gio::Cancellable::NONE, move |result| {
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                fill_link_file(&address, &root, &from, &path);
            }
        }
        if panel.parent().is_some() {
            if !panel.is_visible() {
                place_link_panel(&view, &panel);
                panel.popup();
            }
            address.grab_focus();
        }
        release_link_hold(panel, hold, LinkHold::File, true);
    });
}

fn bind_link_panel_keys(
    pane: &EditorPane,
    view: &sourceview5::View,
    panel: &gtk::Popover,
    display: &gtk::Entry,
    address: &gtk::Entry,
    hold: &Rc<Cell<LinkHold>>,
) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pane = pane.clone();
    let view = view.clone();
    let panel_keys = panel.clone();
    let display = display.clone();
    let address = address.clone();
    let hold = hold.clone();
    keys.connect_key_pressed(clone!(
        #[weak]
        panel_keys,
        #[upgrade_or]
        gtk::glib::Propagation::Proceed,
        move |_, key, _, mods| {
            if key == gtk::gdk::Key::Escape {
                dismiss_link_panel(&panel_keys, &hold);
                return gtk::glib::Propagation::Stop;
            }
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let enter = key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter;
            if ctrl && enter {
                if commit_link_panel(&pane, &view, &display, &address) {
                    dismiss_link_panel(&panel_keys, &hold);
                }
                return gtk::glib::Propagation::Stop;
            }
            gtk::glib::Propagation::Proceed
        }
    ));
    panel.add_controller(keys);
}

fn commit_link_panel(
    pane: &EditorPane,
    view: &sourceview5::View,
    display: &gtk::Entry,
    address: &gtk::Entry,
) -> bool {
    if !view.is_editable() || caret_facts(view).fenced {
        return false;
    }
    let label = display.text();
    let href = address.text();
    let root = {
        let held = pane.md_workdir.borrow();
        held.clone()
    };
    let from = helper_rel(pane);
    let Some(text) = crate::markdown::links::link_write(
        label.as_str(),
        href.as_str(),
        root.as_deref(),
        from.as_deref(),
    ) else {
        return false;
    };
    crate::worktree::editor::insert_user_text(view, &text);
    true
}

const LINK_PANEL_CLEARANCE: i32 = 120;

fn place_link_panel(view: &sourceview5::View, panel: &gtk::Popover) {
    let buf = view.buffer();
    let iter = buf.iter_at_offset(buf.cursor_position().max(0));
    let loc = view.iter_location(&iter);
    let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
    let height = loc.height().max(1);
    if widget_root_y(view, y) < LINK_PANEL_CLEARANCE {
        panel.set_position(gtk::PositionType::Bottom);
    } else {
        panel.set_position(gtk::PositionType::Top);
    }
    panel.set_pointing_to(Some(&gtk::gdk::Rectangle::new(x, y, 1, height)));
}

fn widget_root_y(view: &sourceview5::View, widget_y: i32) -> i32 {
    let Some(root) = view
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
    else {
        return widget_y;
    };
    let Some(point) = view.compute_point(&root, &gtk::graphene::Point::new(0.0, widget_y as f32))
    else {
        return widget_y;
    };
    point.y().round() as i32
}

fn bind_link_handle(
    view: &sourceview5::View,
    handle: &gtk::Widget,
    panel: &gtk::Popover,
    hold: &Rc<Cell<LinkHold>>,
    mock: &LinkMock,
) {
    let drag = gtk::GestureDrag::new();
    drag.set_button(gtk::gdk::BUTTON_PRIMARY);
    drag.set_exclusive(true);
    let state: Rc<RefCell<Option<LinkDrag>>> = Rc::new(RefCell::new(None));
    let mock_begin = mock.clone();
    let view_begin = view.clone();
    let handle_begin = handle.clone();
    let panel_begin = panel.clone();
    let hold_begin = hold.clone();
    let state_begin = state.clone();
    drag.connect_drag_begin(clone!(
        #[strong]
        mock_begin,
        #[strong]
        state_begin,
        #[strong]
        hold_begin,
        #[weak]
        view_begin,
        #[weak]
        handle_begin,
        #[weak]
        panel_begin,
        move |gesture, _, _| {
            // Record the drag before any redraw. The mock widget is already
            // parented, so this press does not add a child.
            set_link_dragging(&view_begin, true);
            arm_link_hold(&panel_begin, &hold_begin, LinkHold::Drag);
            let origin_pointer = pointer_in_view(&view_begin, &handle_begin, gesture)
                .unwrap_or_else(|| caret_widget_point(&view_begin));
            let origin_caret = caret_widget_point(&view_begin);
            let target = apply_link_handle_motion(
                &view_begin,
                &mock_begin,
                origin_caret,
                origin_pointer,
                origin_pointer,
            );
            *state_begin.borrow_mut() = Some(LinkDrag {
                origin_caret,
                origin_pointer,
                target,
            });
            handle_begin.add_css_class("md-link-grabbed");
            handle_begin.set_cursor_from_name(Some("grabbing"));
            let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    ));
    let mock_drag = mock.clone();
    let view_drag = view.clone();
    let handle_drag = handle.clone();
    let state_drag = state.clone();
    drag.connect_drag_update(clone!(
        #[strong]
        mock_drag,
        #[strong]
        state_drag,
        #[weak]
        view_drag,
        #[weak]
        handle_drag,
        move |gesture, _, _| {
            let Some((px, py)) = pointer_in_view(&view_drag, &handle_drag, gesture) else {
                return;
            };
            let Some((origin_caret, origin_pointer)) = state_drag
                .borrow()
                .as_ref()
                .map(|drag| (drag.origin_caret, drag.origin_pointer))
            else {
                return;
            };
            let target = apply_link_handle_motion(
                &view_drag,
                &mock_drag,
                origin_caret,
                origin_pointer,
                (px, py),
            );
            if let Some(drag) = state_drag.borrow_mut().as_mut() {
                drag.target = target;
            }
        }
    ));
    let mock_end = mock.clone();
    let view_end = view.clone();
    let handle_end = handle.clone();
    let panel_end = panel.clone();
    let hold_end = hold.clone();
    let state_end = state.clone();
    drag.connect_drag_end(clone!(
        #[strong]
        mock_end,
        #[strong]
        state_end,
        #[strong]
        hold_end,
        #[weak]
        view_end,
        #[weak]
        handle_end,
        #[weak]
        panel_end,
        move |_, _, _| {
            handle_end.remove_css_class("md-link-grabbed");
            handle_end.set_cursor_from_name(Some("grab"));
            let Some(drag) = state_end.borrow_mut().take() else {
                set_link_dragging(&view_end, false);
                return;
            };
            let target = drag.target;
            let view_idle = view_end.clone();
            let panel_idle = panel_end.clone();
            let mock_idle = mock_end.clone();
            let hold_idle = hold_end.clone();
            // The press grab has ended. Move the caret once, then the helper once.
            gtk::glib::idle_add_local_once(move || {
                finish_link_handle_drag(&view_idle, &mock_idle, target);
                if panel_idle.parent().is_some() {
                    if !panel_idle.is_visible() {
                        panel_idle.popup();
                    }
                    place_link_panel(&view_idle, &panel_idle);
                }
                set_link_dragging(&view_idle, false);
                if hold_idle.get() == LinkHold::Drag {
                    hold_idle.set(LinkHold::None);
                    if panel_idle.is_visible() {
                        panel_idle.set_autohide(true);
                    }
                }
            });
        }
    ));
    handle.add_controller(drag);
}

fn pointer_in_view(
    view: &sourceview5::View,
    handle: &gtk::Widget,
    gesture: &gtk::GestureDrag,
) -> Option<(f64, f64)> {
    let (sx, sy) = gesture.start_point()?;
    let (ox, oy) = gesture.offset()?;
    let local = gtk::graphene::Point::new((sx + ox) as f32, (sy + oy) as f32);
    let point = handle.compute_point(view, &local)?;
    Some((f64::from(point.x()), f64::from(point.y())))
}

fn caret_widget_point(view: &sourceview5::View) -> (f64, f64) {
    let buf = view.buffer();
    let iter = buf.iter_at_offset(buf.cursor_position().max(0));
    let loc = view.iter_location(&iter);
    let (x, y) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
    let mid = f64::from(y) + f64::from(loc.height().max(1)) / 2.0;
    (f64::from(x), mid)
}

struct LinkDrag {
    origin_caret: (f64, f64),
    origin_pointer: (f64, f64),
    target: (f64, f64),
}

fn set_link_dragging(view: &sourceview5::View, active: bool) {
    unsafe {
        view.set_data("gm-link-drag", active);
    }
}

fn link_dragging(view: &sourceview5::View) -> bool {
    unsafe {
        view.data::<bool>("gm-link-drag")
            .is_some_and(|flag| *flag.as_ref())
    }
}

/// Paint surface for the mock insert mark. It is parented before the popover
/// is shown and is not added or moved during the grab.
#[derive(Clone)]
pub(crate) struct LinkMock {
    area: gtk::DrawingArea,
    mark: Rc<Cell<Option<(i32, i32, i32, i32)>>>,
}

impl LinkMock {
    #[cfg(test)]
    pub(crate) fn shown(&self) -> bool {
        self.mark.get().is_some()
    }
}

/// A non-blinking block drawn on a surface that is already on the editor.
pub(crate) fn install_link_mock(view: &sourceview5::View) -> LinkMock {
    let mut child = view.first_child();
    while let Some(node) = child {
        let next = node.next_sibling();
        if node.has_css_class("md-link-mock") {
            node.unparent();
        }
        child = next;
    }
    let area = gtk::DrawingArea::new();
    area.add_css_class("md-link-mock");
    area.set_can_target(false);
    area.set_focusable(false);
    area.set_size_request(view.width().max(1), view.height().max(1));
    let mark = Rc::new(Cell::new(None));
    let drawn = mark.clone();
    area.set_draw_func(move |area, context, _width, _height| {
        let Some((x, y, block_width, block_height)) = drawn.get() else {
            return;
        };
        let color = area.color();
        context.set_source_rgba(
            f64::from(color.red()),
            f64::from(color.green()),
            f64::from(color.blue()),
            f64::from(color.alpha()),
        );
        context.rectangle(
            f64::from(x),
            f64::from(y),
            f64::from(block_width),
            f64::from(block_height),
        );
        let _ = context.fill();
    });
    view.add_overlay(&area, 0, 0);
    LinkMock { area, mark }
}

/// Widget point of the mock. `origin_caret` is the insert mark at the press.
/// Later motion adds the pointer delta to that point, not to the live caret.
pub(crate) fn link_drag_target(
    origin_caret: (f64, f64),
    origin_pointer: (f64, f64),
    pointer: (f64, f64),
) -> (f64, f64) {
    (
        origin_caret.0 + (pointer.0 - origin_pointer.0),
        origin_caret.1 + (pointer.1 - origin_pointer.1),
    )
}

fn place_link_mock(view: &sourceview5::View, mock: &LinkMock, target: (f64, f64)) {
    let (bx, by) = view.window_to_buffer_coords(
        gtk::TextWindowType::Widget,
        target.0.round() as i32,
        target.1.round() as i32,
    );
    let iter = crate::worktree::editor::drop_caret_iter(view, bx, by);
    let loc = view.iter_location(&iter);
    let (wx, wy) = view.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
    mock.mark.set(Some((wx, wy, 8, loc.height().max(16))));
    mock.area.queue_draw();
}

/// Show the mock at the drag point. The real insert mark is unchanged.
pub(crate) fn apply_link_handle_motion(
    view: &sourceview5::View,
    mock: &LinkMock,
    origin_caret: (f64, f64),
    origin_pointer: (f64, f64),
    pointer: (f64, f64),
) -> (f64, f64) {
    let target = link_drag_target(origin_caret, origin_pointer, pointer);
    place_link_mock(view, mock, target);
    target
}

/// Move the real insert mark to where the mock was. The paint surface stays.
pub(crate) fn finish_link_handle_drag(
    view: &sourceview5::View,
    mock: &LinkMock,
    target: (f64, f64),
) {
    mock.mark.set(None);
    mock.area.queue_draw();
    crate::worktree::editor::place_drop_caret(view, target.0, target.1);
}

fn watch_link_panel(pane: &EditorPane, view: &sourceview5::View) {
    unsafe {
        if view.data::<bool>("gm-link-panel-watch").is_some() {
            return;
        }
        view.set_data("gm-link-panel-watch", true);
    }
    let slot = pane.md_helper.link_panel.clone();
    let mut widget = view.parent();
    while let Some(current) = widget {
        widget = current.parent();
        let Some(scroll) = current.downcast_ref::<gtk::ScrolledWindow>() else {
            continue;
        };
        for adj in [scroll.vadjustment(), scroll.hadjustment()] {
            let slot = slot.clone();
            let view = view.clone();
            adj.connect_value_changed(clone!(
                #[strong]
                slot,
                #[weak]
                view,
                move |_| {
                    if link_dragging(&view) {
                        return;
                    }
                    let pop = slot.borrow().clone();
                    if let Some(pop) = pop {
                        if pop.is_visible() {
                            place_link_panel(&view, &pop);
                        }
                    }
                }
            ));
        }
        break;
    }
}

#[cfg(test)]
#[path = "link_panel_tests.rs"]
mod link_panel_tests;

pub(crate) fn selection_text(view: &sourceview5::View) -> Option<String> {
    let buf = view.buffer();
    let (start, end) = buf.selection_bounds()?;
    if start.offset() == end.offset() {
        return None;
    }
    Some(buf.text(&start, &end, true).to_string())
}
