//! Link Helper popover. File choice, heading list, and the grab handle.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use adw::prelude::AnimationExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::translate::ToGlibPtr;
use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;

use crate::editor::EditorPane;
use crate::host::linux::common::markdown::helper::{
    caret_facts, helper_markdown, helper_rel, helper_view, prepare_edit,
};

pub(crate) fn present_link_helper(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    let open = pane.md_helper.link_panel.borrow().clone();
    if let Some(open) = open {
        if open.parent().is_some() {
            open.unparent();
        }
    }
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
    scrolled.set_min_content_height(0);
    scrolled.set_max_content_height(0);
    scrolled.set_propagate_natural_height(false);
    let list_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    list_host.append(&empty);
    list_host.append(&scrolled);
    list_host.add_css_class("md-link-map-card");
    list_host.set_overflow(gtk::Overflow::Hidden);
    list_host.set_valign(gtk::Align::Start);
    scrolled.set_valign(gtk::Align::Start);
    let map_gap = gtk::Box::new(gtk::Orientation::Vertical, 0);
    map_gap.set_size_request(-1, map_clip::GAP);
    let map_inner = gtk::Box::new(gtk::Orientation::Vertical, 0);
    map_inner.append(&map_gap);
    map_inner.append(&list_host);
    let map_frame = LinkMapFrame::new();
    map_frame.set_child(&map_inner);
    let map_open = Rc::new(Cell::new(false));
    let entries = Rc::new(RefCell::new(Vec::<
        crate::host::linux::common::markdown::index::IndexEntry,
    >::new()));
    let panel_slot: Rc<RefCell<Option<gtk::Popover>>> = Rc::new(RefCell::new(None));
    list.connect_row_activated(clone!(
        #[strong]
        entries,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        map_frame,
        #[strong]
        map_open,
        #[strong]
        panel_slot,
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
            let panel = {
                let held = panel_slot.borrow();
                held.clone()
            };
            if let Some(panel) = panel {
                map_open.set(false);
                play_link_map(&map_frame, &panel, 0);
            }
        }
    ));
    let map = gtk::Button::with_label("Markdown Map");
    map.add_css_class("md-link-action");
    let view_map = view.clone();
    map.connect_clicked(clone!(
        #[strong]
        entries,
        #[strong]
        map_frame,
        #[strong]
        map_inner,
        #[strong]
        map_open,
        #[strong]
        list,
        #[strong]
        empty,
        #[strong]
        scrolled,
        #[strong]
        panel_slot,
        #[strong]
        view_map,
        move |_| {
            let panel = {
                let held = panel_slot.borrow();
                held.clone()
            };
            let Some(panel) = panel else {
                return;
            };
            let show = !map_open.get();
            map_open.set(show);
            if show {
                let buf = view_map.buffer();
                let full = buf
                    .text(&buf.start_iter(), &buf.end_iter(), true)
                    .to_string();
                let found =
                    crate::host::linux::common::markdown::index::entries_from_markdown(&full);
                refill_link_headings(&list, &empty, &scrolled, &found);
                *entries.borrow_mut() = found;
            }
            let target = if show {
                map_open_span(&list, &map_inner, &scrolled, panel.width().max(320))
            } else {
                0
            };
            play_link_map(&map_frame, &panel, target);
        }
    ));
    let file_icon = gtk::Image::from_icon_name("system-search-symbolic");
    file_icon.set_pixel_size(16);
    let file = gtk::Button::builder()
        .child(&file_icon)
        .has_frame(false)
        .tooltip_text("File")
        .css_classes(["md-link-action"])
        .build();
    file.update_property(&[gtk::accessible::Property::Label("File".into())]);
    let insert = gtk::Button::with_label("Insert");
    insert.add_css_class("suggested-action");
    insert.set_sensitive(false);
    let close = gtk::Button::from_icon_name("window-close-symbolic");
    close.add_css_class("flat");
    close.set_tooltip_text(Some("Close"));
    close.update_property(&[gtk::accessible::Property::Label("Close".into())]);
    let close_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    close_row.append(&display);
    close_row.append(&close);
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    actions.append(&map);
    actions.append(&file);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    actions.append(&spacer);
    actions.append(&insert);
    let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
    column.append(&close_row);
    column.append(&address);
    column.append(&actions);
    let stack = gtk::Box::new(gtk::Orientation::Vertical, 0);
    stack.append(&column);
    stack.append(&map_frame);
    let root = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    root.append(&stack);
    let panel = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .position(gtk::PositionType::Top)
        .child(&root)
        .build();
    panel.add_css_class("md-link-panel");
    *panel_slot.borrow_mut() = Some(panel.clone());
    let handle = link_handle_widget(&view);
    bind_link_handle(&view, handle.upcast_ref(), &panel);
    bind_editor_place(pane, &view, &display);
    bind_link_panel_keys(pane, &view, &panel, &display, &address);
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
        move |_| {
            commit_link_panel(&pane, &view, &panel, &display, &address);
        }
    ));
    close.connect_clicked(clone!(
        #[strong]
        view,
        #[weak]
        panel,
        move |_| {
            dismiss_link_panel(&view, &panel);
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
        move |_| {
            let root = {
                let held = pane.md_workdir.borrow();
                held.clone()
            };
            let from = helper_rel(&pane);
            let (Some(root), Some(from)) = (root, from) else {
                return;
            };
            present_link_file(&view, &root, &from, &address, &panel);
        }
    ));
    display.connect_changed(clone!(
        #[strong]
        pane,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        insert,
        move |_| refresh_insert(&pane, &display, &address, &insert)
    ));
    address.connect_changed(clone!(
        #[strong]
        pane,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        insert,
        move |_| refresh_insert(&pane, &display, &address, &insert)
    ));
    remember_link_fields(&view, &display, &address);
    refresh_insert(pane, &display, &address, &insert);
    watch_link_panel(pane, &view);
    set_link_at(&view, view.buffer().cursor_position().max(0));
    set_link_helper_live(&view, true);
    panel.set_parent(&view);
    {
        let mut held = pane.md_helper.link_panel.borrow_mut();
        *held = Some(panel.clone());
    }
    place_link_panel(&view, &panel);
    panel.popup();
    view.set_cursor_visible(false);
    display.grab_focus();
    hold_link_panel(&view, &panel);
    place_link_panel_when_sized(&view, &panel);
    let view_fix = view.clone();
    let panel_fix = panel.clone();
    gtk::glib::idle_add_local_once(move || {
        if !link_helper_live(&view_fix) || !view_fix.is_mapped() || panel_fix.parent().is_none() {
            return;
        }
        place_link_panel(&view_fix, &panel_fix);
        if !panel_fix.is_visible() {
            panel_fix.popup();
        }
    });
}

fn link_handle() -> gtk::Box {
    let handle = gtk::Box::new(gtk::Orientation::Vertical, 0);
    handle.add_css_class("md-link-handle");
    handle.set_cursor_from_name(Some("grab"));
    handle.set_size_request(LINK_HANDLE_WIDTH, -1);
    handle.set_tooltip_text(Some("Drag to place the link"));
    let grip = gtk::Image::from_icon_name("list-drag-handle-symbolic");
    grip.set_pixel_size(16);
    grip.set_hexpand(true);
    grip.set_vexpand(true);
    grip.set_halign(gtk::Align::Center);
    grip.set_valign(gtk::Align::Center);
    handle.append(&grip);
    handle
}

fn refill_link_headings(
    list: &gtk::ListBox,
    empty: &gtk::Label,
    scrolled: &gtk::ScrolledWindow,
    entries: &[crate::host::linux::common::markdown::index::IndexEntry],
) {
    while let Some(child) = list.first_child() {
        list.remove(&child);
    }
    let none = entries.is_empty();
    empty.set_visible(none);
    scrolled.set_visible(!none);
    for entry in entries {
        let indent = i32::from(entry.level.saturating_sub(1)) * 12;
        let label = gtk::Label::builder()
            .label(&entry.text)
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .margin_start(8 + indent)
            .css_classes([link_heading_class(entry.level)])
            .build();
        let row = gtk::ListBoxRow::new();
        row.set_child(Some(&label));
        let click = gtk::GestureClick::new();
        let row_click = row.clone();
        click.connect_released(move |gesture, _, _, _| {
            row_click.emit_activate();
            gesture.set_state(gtk::EventSequenceState::Claimed);
        });
        row.add_controller(click);
        list.append(&row);
    }
}

mod map_clip {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    pub const GAP: i32 = 6;

    #[derive(Default)]
    pub struct LinkMapFrame {
        pub height: Cell<i32>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for LinkMapFrame {
        const NAME: &'static str = "GitManagerLinkMapFrame";
        type Type = super::LinkMapFrame;
        type ParentType = gtk::Widget;
    }

    impl ObjectImpl for LinkMapFrame {
        fn constructed(&self) {
            self.parent_constructed();
            let obj = self.obj();
            obj.set_overflow(gtk::Overflow::Hidden);
            obj.add_css_class("md-link-map");
            obj.set_valign(gtk::Align::Start);
            obj.set_can_focus(false);
            obj.set_focusable(false);
            obj.set_visible(false);
        }

        fn dispose(&self) {
            while let Some(child) = self.obj().first_child() {
                child.unparent();
            }
        }
    }

    impl WidgetImpl for LinkMapFrame {
        fn measure(&self, orientation: gtk::Orientation, for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                return self
                    .obj()
                    .first_child()
                    .map(|child| child.measure(orientation, for_size))
                    .unwrap_or((0, 0, -1, -1));
            }
            let height = self.height.get().max(0);
            (height, height, -1, -1)
        }

        fn size_allocate(&self, width: i32, height: i32, baseline: i32) {
            let Some(child) = self.obj().first_child() else {
                return;
            };
            if !child.should_layout() || width <= 0 {
                return;
            }
            child.allocate(width, height.max(0), baseline, None);
        }
    }
}

glib::wrapper! {
    pub struct LinkMapFrame(ObjectSubclass<map_clip::LinkMapFrame>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl LinkMapFrame {
    fn new() -> Self {
        glib::Object::new()
    }

    fn height(&self) -> i32 {
        self.imp().height.get()
    }

    fn set_height(&self, height: i32) {
        self.imp().height.set(height.max(0));
    }

    fn set_child(&self, child: &impl IsA<gtk::Widget>) {
        let child = child.upcast_ref::<gtk::Widget>();
        while let Some(old) = self.first_child() {
            old.unparent();
        }
        child.set_parent(self);
    }
}

const LINK_MAP_CAP: i32 = 220;

/// Height of the heading rows, capped. Not the scrolled window's max slot.
pub(crate) fn map_list_height(rows: &[i32], cap: i32) -> i32 {
    let sum = rows.iter().copied().fold(0, i32::saturating_add);
    if sum <= 0 {
        0
    } else {
        sum.min(cap.max(1))
    }
}

fn measure_map_list(list: &gtk::ListBox, width: i32) -> i32 {
    let width = width.max(1);
    let mut rows = Vec::new();
    let mut child = list.first_child();
    while let Some(row) = child {
        let (_, natural, _, _) = row.measure(gtk::Orientation::Vertical, width);
        rows.push(natural);
        child = row.next_sibling();
    }
    map_list_height(&rows, LINK_MAP_CAP)
}

/// The heading list stays at its final height. This frame reports the spring
/// height as both its minimum and its natural size, so the popup can follow
/// it down to zero. The scrolled window is not the thing that changes height.
fn play_link_map(frame: &LinkMapFrame, panel: &gtk::Popover, target: i32) {
    if let Some(anim) = take_map_anim(frame.upcast_ref()) {
        anim.pause();
    }
    if panel_dismissing(panel) {
        return;
    }
    set_map_moving(panel, true);
    let target = target.max(0);
    let current = if frame.is_visible() {
        frame.height().max(0)
    } else {
        0
    };
    if current == target {
        frame.set_height(target);
        frame.set_visible(target > 0);
        frame.queue_resize();
        if target > 0 {
            follow_link_popover(panel);
        }
        set_map_moving(panel, false);
        return;
    }
    frame.set_visible(true);
    let frame_tick = frame.clone();
    let panel_tick = panel.clone();
    let callback = adw::CallbackAnimationTarget::new(move |value| {
        if panel_dismissing(&panel_tick) || !panel_tick.is_visible() {
            return;
        }
        let height = current + ((target - current) as f64 * value.clamp(0.0, 1.0)).round() as i32;
        frame_tick.set_height(height.max(0));
        frame_tick.queue_resize();
        follow_link_popover(&panel_tick);
    });
    let clock = panel
        .ancestor(gtk::Window::static_type())
        .unwrap_or_else(|| panel.clone().upcast());
    let anim = crate::slide::overlay_spring(&clock, 0.0, 1.0, callback);
    let frame_done = frame.clone();
    let panel_done = panel.clone();
    anim.connect_done(move |_| {
        set_map_moving(&panel_done, false);
        clear_map_anim(frame_done.upcast_ref());
        if panel_dismissing(&panel_done) || !panel_done.is_visible() {
            return;
        }
        frame_done.set_height(target);
        frame_done.set_visible(target > 0);
        frame_done.queue_resize();
        follow_link_popover(&panel_done);
    });
    store_map_anim(frame.upcast_ref(), &anim);
    anim.play();
}

fn map_open_span(
    list: &gtk::ListBox,
    inner: &impl IsA<gtk::Widget>,
    scrolled: &gtk::ScrolledWindow,
    width: i32,
) -> i32 {
    let width = width.max(1);
    pin_map_viewport(scrolled, measure_map_list(list, width));
    let (_, natural, _, _) = inner
        .upcast_ref::<gtk::Widget>()
        .measure(gtk::Orientation::Vertical, width);
    natural.max(0)
}

fn pin_map_viewport(scrolled: &gtk::ScrolledWindow, height: i32) {
    let height = height.max(0);
    scrolled.set_min_content_height(0);
    scrolled.set_max_content_height(height);
    scrolled.set_min_content_height(height);
}

fn set_map_moving(panel: &gtk::Popover, moving: bool) {
    unsafe {
        panel.set_data("gm-link-map-moving", moving);
    }
}

fn map_is_moving(panel: &gtk::Popover) -> bool {
    unsafe {
        panel
            .data::<bool>("gm-link-map-moving")
            .is_some_and(|flag| *flag.as_ref())
    }
}

/// The popup surface keeps its old height unless it is presented again.
/// The clip is already set, and natural row height is off, so this adopts
/// that clip instead of measuring every heading again.
fn follow_link_popover(panel: &gtk::Popover) {
    if panel_dismissing(panel) || !panel.is_visible() || !panel.is_mapped() {
        return;
    }
    unsafe {
        gtk::ffi::gtk_popover_present(panel.to_glib_none().0);
    }
}

fn stop_map_motion(panel: &gtk::Popover) {
    unsafe {
        panel.set_data("gm-link-dismissing", true);
    }
    set_map_moving(panel, false);
    let Some(frame) = find_map_frame(panel) else {
        return;
    };
    if let Some(anim) = take_map_anim(&frame) {
        anim.pause();
    }
}

fn panel_dismissing(panel: &gtk::Popover) -> bool {
    unsafe {
        panel
            .data::<bool>("gm-link-dismissing")
            .is_some_and(|flag| *flag.as_ref())
    }
}

fn find_map_frame(panel: &gtk::Popover) -> Option<gtk::Widget> {
    panel
        .child()
        .and_then(|child| find_css_child(&child, "md-link-map"))
}

fn find_css_child(root: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if root.has_css_class(class) {
        return Some(root.clone());
    }
    let mut child = root.first_child();
    while let Some(node) = child {
        if let Some(found) = find_css_child(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn store_map_anim(host: &gtk::Widget, anim: &adw::SpringAnimation) {
    unsafe {
        host.set_data("gm-link-map-anim", Some(anim.clone()));
    }
}

fn take_map_anim(host: &gtk::Widget) -> Option<adw::SpringAnimation> {
    let anim = unsafe { host.data::<Option<adw::SpringAnimation>>("gm-link-map-anim") }
        .and_then(|anim| unsafe { anim.as_ref().clone() });
    clear_map_anim(host);
    anim
}

fn clear_map_anim(host: &gtk::Widget) {
    unsafe {
        host.set_data("gm-link-map-anim", None::<adw::SpringAnimation>);
    }
}

fn link_heading_class(level: u8) -> &'static str {
    match level {
        1 => "md-link-h1",
        2 => "md-link-h2",
        _ => "md-link-h3",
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

fn dismiss_link_panel(view: &sourceview5::View, panel: &gtk::Popover) {
    set_link_helper_live(view, false);
    stop_map_motion(panel);
    if view.buffer().tag_table().lookup(LINK_WASH).is_some() {
        paint_link_wash(view, None);
    }
    store_link_span(view, None);
    hide_link_marker(view);
    panel.popdown();
    restore_editor_caret(view, panel);
}

/// The popover's hide moves focus after `popdown` returns. Wait until it is
/// actually down, then start the editor caret again.
fn restore_editor_caret(view: &sourceview5::View, panel: &gtk::Popover) {
    let view = view.clone();
    let panel = panel.clone();
    gtk::glib::idle_add_local(move || {
        if panel.parent().is_some() && panel.is_visible() {
            return gtk::glib::ControlFlow::Continue;
        }
        revive_editor_caret(&view);
        let again = view.clone();
        gtk::glib::idle_add_local_once(move || revive_editor_caret(&again));
        gtk::glib::ControlFlow::Break
    });
}

fn revive_editor_caret(view: &sourceview5::View) {
    if view.root().is_none() || !view.is_realized() {
        return;
    }
    if !view.is_editable() {
        view.set_cursor_visible(false);
        return;
    }
    let buf = view.buffer();
    let mark = buf.iter_at_mark(&buf.get_insert());
    buf.place_cursor(&mark);
    view.set_cursor_visible(false);
    view.set_cursor_visible(true);
    view.grab_focus();
}

fn set_link_helper_live(view: &sourceview5::View, live: bool) {
    unsafe {
        view.set_data("gm-link-live", live);
    }
}

fn link_helper_live(view: &sourceview5::View) -> bool {
    unsafe {
        view.data::<bool>("gm-link-live")
            .is_some_and(|flag| *flag.as_ref())
    }
}

fn present_link_file(
    view: &sourceview5::View,
    root: &Path,
    from: &Path,
    address: &gtk::Entry,
    panel: &gtk::Popover,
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
    let root = root.to_path_buf();
    let from = from.to_path_buf();
    dialog.open(Some(&window), gtk::gio::Cancellable::NONE, move |result| {
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                fill_link_file(&address, &root, &from, &path);
            }
        }
        if panel.is_visible() {
            address.grab_focus();
        }
    });
}

fn bind_link_panel_keys(
    pane: &EditorPane,
    view: &sourceview5::View,
    panel: &gtk::Popover,
    display: &gtk::Entry,
    address: &gtk::Entry,
) {
    let keys = gtk::EventControllerKey::new();
    keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pane = pane.clone();
    let view = view.clone();
    let panel_keys = panel.clone();
    let display = display.clone();
    let address = address.clone();
    keys.connect_key_pressed(clone!(
        #[weak]
        panel_keys,
        #[upgrade_or]
        gtk::glib::Propagation::Proceed,
        move |_, key, _, mods| {
            if key == gtk::gdk::Key::Escape {
                dismiss_link_panel(&view, &panel_keys);
                return gtk::glib::Propagation::Stop;
            }
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let enter = key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter;
            if ctrl && enter {
                commit_link_panel(&pane, &view, &panel_keys, &display, &address);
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
    panel: &gtk::Popover,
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
    if !link_fields_ready(
        label.as_str(),
        href.as_str(),
        root.as_deref(),
        from.as_deref(),
    ) {
        return false;
    }
    let Some(text) = crate::markdown::links::link_write(
        label.as_str(),
        href.as_str(),
        root.as_deref(),
        from.as_deref(),
    ) else {
        return false;
    };
    let held = stored_link_span(view);
    let full = buffer_text(view);
    let byte = crate::editor::bytes_for_chars(&full, link_at(view).max(0));
    let at = link_at(view).max(0);
    dismiss_link_panel(view, panel);
    if panel.parent().is_some() {
        panel.unparent();
    }
    if let Some((start, end)) = held {
        if byte >= start && byte < end {
            replace_link_span(view, start, end, &text);
            restore_editor_caret(view, panel);
            return true;
        }
    }
    let buf = view.buffer();
    let iter = buf.iter_at_offset(at);
    buf.place_cursor(&iter);
    crate::editor::insert_user_text(view, &text);
    restore_editor_caret(view, panel);
    true
}

/// Both fields are required, and the address must be one `link_write` would keep.
pub(crate) fn link_fields_ready(
    label: &str,
    address: &str,
    root: Option<&Path>,
    from: Option<&Path>,
) -> bool {
    !label.trim().is_empty()
        && crate::markdown::links::link_write(label, address, root, from).is_some()
}

fn refresh_insert(
    pane: &EditorPane,
    display: &gtk::Entry,
    address: &gtk::Entry,
    insert: &gtk::Button,
) {
    let root = {
        let held = pane.md_workdir.borrow();
        held.clone()
    };
    let from = helper_rel(pane);
    insert.set_sensitive(link_fields_ready(
        display.text().as_str(),
        address.text().as_str(),
        root.as_deref(),
        from.as_deref(),
    ));
}

const LINK_WASH: &str = "gm-link-wash";

fn remember_link_fields(view: &sourceview5::View, display: &gtk::Entry, address: &gtk::Entry) {
    unsafe {
        view.set_data("gm-link-display", display.clone());
        view.set_data("gm-link-address", address.clone());
    }
    store_link_span(view, None);
}

fn link_field(view: &sourceview5::View, key: &str) -> Option<gtk::Entry> {
    let ptr = unsafe { view.data::<gtk::Entry>(key) }?;
    Some(unsafe { ptr.as_ref().clone() })
}

fn store_link_span(view: &sourceview5::View, span: Option<(usize, usize)>) {
    unsafe {
        view.set_data("gm-link-span", span);
    }
}

fn stored_link_span(view: &sourceview5::View) -> Option<(usize, usize)> {
    let ptr = unsafe { view.data::<Option<(usize, usize)>>("gm-link-span") }?;
    unsafe { *ptr.as_ref() }
}

fn buffer_text(view: &sourceview5::View) -> String {
    let buf = view.buffer();
    buf.text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string()
}

fn chars_at(text: &str, byte: usize) -> i32 {
    let byte = byte.min(text.len());
    let byte = if text.is_char_boundary(byte) { byte } else { 0 };
    i32::try_from(text[..byte].chars().count()).unwrap_or(0)
}

fn wash_tag(buf: &gtk::TextBuffer) -> gtk::TextTag {
    if let Some(tag) = buf.tag_table().lookup(LINK_WASH) {
        return tag;
    }
    let tag = gtk::TextTag::builder()
        .name(LINK_WASH)
        .background_rgba(&gtk::gdk::RGBA::new(0.21, 0.52, 0.89, 0.22))
        .build();
    buf.tag_table().add(&tag);
    tag
}

fn paint_link_wash(view: &sourceview5::View, span: Option<&crate::markdown::links::LinkSpan>) {
    let buf = view.buffer();
    let tag = wash_tag(&buf);
    let from = buf.start_iter();
    let to = buf.end_iter();
    buf.remove_tag(&tag, &from, &to);
    let Some(span) = span else {
        return;
    };
    let full = buffer_text(view);
    let start = buf.iter_at_offset(chars_at(&full, span.start));
    let end = buf.iter_at_offset(chars_at(&full, span.end));
    buf.apply_tag(&tag, &start, &end);
}

fn sync_link_under_bar(view: &sourceview5::View) {
    let Some(display) = link_field(view, "gm-link-display") else {
        return;
    };
    let Some(address) = link_field(view, "gm-link-address") else {
        return;
    };
    let full = buffer_text(view);
    let byte = crate::editor::bytes_for_chars(&full, link_at(view).max(0));
    let span = crate::markdown::links::link_at(&full, byte);
    let key = span.as_ref().map(|item| (item.start, item.end));
    if key == stored_link_span(view) {
        return;
    }
    paint_link_wash(view, span.as_ref());
    store_link_span(view, key);
    if let Some(span) = span {
        display.set_text(&span.label);
        address.set_text(&span.target);
    } else {
        display.set_text(&selection_text(view).unwrap_or_default());
        address.set_text("");
    }
}

fn replace_link_span(view: &sourceview5::View, start: usize, end: usize, text: &str) {
    let buf = view.buffer();
    let full = buffer_text(view);
    let mut from = buf.iter_at_offset(chars_at(&full, start));
    let mut to = buf.iter_at_offset(chars_at(&full, end));
    buf.begin_user_action();
    buf.delete(&mut from, &mut to);
    buf.insert(&mut from, text);
    buf.end_user_action();
}

const LINK_PANEL_CLEARANCE: i32 = 120;
const LINK_BAR_GAP: i32 = 5;
const LINK_BAR_THICK: i32 = 3;
const LINK_HANDLE_WIDTH: i32 = 36;
const LINK_HANDLE_GAP: i32 = 4;
const LINK_HANDLE_SCALE: f64 = 1.75;
const LINK_SNAP_TAU: f64 = 0.045;
const LINK_FOLLOW_TAU: f64 = 0.16;

struct LinkGeom {
    buf_x: i32,
    buf_y: i32,
    widget_x: i32,
    widget_y: i32,
    height: i32,
    above: bool,
}

fn handle_height(line_h: i32) -> i32 {
    let line_h = line_h.max(1);
    let grown = (f64::from(line_h) * LINK_HANDLE_SCALE).round() as i32;
    grown.max(line_h)
}

/// Allocated size once the popover has one. The child's natural size until then,
/// so the first open does not treat the box as 1 px tall and cover the bar.
fn popover_span(panel: &gtk::Popover) -> (i32, i32) {
    let natural = panel.child().map(|child| {
        let (_, width, _, _) = child.measure(gtk::Orientation::Horizontal, -1);
        let (_, height, _, _) = child.measure(gtk::Orientation::Vertical, width.max(1));
        (width, height)
    });
    let width = settled_span(panel.width(), natural.map(|pair| pair.0).unwrap_or(1));
    let height = settled_span(panel.height(), natural.map(|pair| pair.1).unwrap_or(1));
    (width, height)
}

fn settled_span(allocated: i32, natural: i32) -> i32 {
    if allocated > 1 {
        allocated
    } else {
        natural.max(1)
    }
}

fn box_clearance(line_h: i32) -> i32 {
    let line_h = line_h.max(1);
    let extra = (handle_height(line_h) - line_h).max(0) / 2;
    extra + LINK_BAR_GAP
}

struct BoxAnchor {
    x: i32,
    y: i32,
    height: i32,
    above: bool,
    gap: i32,
}

/// Keep the Link Helper on screen. It follows the bar until an editor edge,
/// then stays on that edge until the bar comes back.
fn box_anchor(
    bar_x: i32,
    bar_y: i32,
    bar_h: i32,
    view_w: i32,
    view_h: i32,
    pop_w: i32,
    pop_h: i32,
    prefer_above: bool,
    gap: i32,
) -> BoxAnchor {
    let bar_h = bar_h.max(1);
    if view_w <= 1 || view_h <= 1 {
        return BoxAnchor {
            x: bar_x,
            y: bar_y,
            height: bar_h,
            above: prefer_above,
            gap,
        };
    }
    let pop_w = pop_w.max(1);
    let half = pop_w / 2;
    let x_hi = (view_w - half).max(half);
    let x = bar_x.clamp(half, x_hi);
    let bar_bottom = bar_y + bar_h;
    if bar_bottom < 0 {
        return BoxAnchor {
            x,
            y: 0,
            height: 1,
            above: false,
            gap: 0,
        };
    }
    if bar_y > view_h {
        return BoxAnchor {
            x,
            y: view_h - 1,
            height: 1,
            above: true,
            gap: 0,
        };
    }
    let need = pop_h.max(1) + gap;
    let space_above = bar_y.max(0);
    let space_below = (view_h - bar_bottom).max(0);
    let above = if prefer_above && space_above >= need {
        true
    } else if !prefer_above && space_below >= need {
        false
    } else if space_above >= need && space_above >= space_below {
        true
    } else if space_below >= need {
        false
    } else {
        space_above >= space_below
    };
    if above && space_above < need {
        return BoxAnchor {
            x,
            y: 0,
            height: 1,
            above: false,
            gap: 0,
        };
    }
    if !above && space_below < need {
        return BoxAnchor {
            x,
            y: view_h - 1,
            height: 1,
            above: true,
            gap: 0,
        };
    }
    BoxAnchor {
        x,
        y: bar_y,
        height: bar_h,
        above,
        gap,
    }
}

fn link_geom(view: &sourceview5::View) -> LinkGeom {
    let buf = view.buffer();
    let iter = buf.iter_at_offset(link_at(view).max(0));
    let loc = view.iter_location(&iter);
    let (widget_x, widget_y) =
        view.buffer_to_window_coords(gtk::TextWindowType::Widget, loc.x(), loc.y());
    let height = loc.height().max(1);
    LinkGeom {
        buf_x: loc.x(),
        buf_y: loc.y(),
        widget_x,
        widget_y,
        height,
        above: widget_root_y(view, widget_y) >= LINK_PANEL_CLEARANCE,
    }
}

fn point_link_panel(
    view: &sourceview5::View,
    panel: &gtk::Popover,
    x: f64,
    y: f64,
    height: i32,
    above: bool,
) {
    let gap = box_clearance(height);
    let (pop_w, pop_h) = popover_span(panel);
    let anchor = box_anchor(
        x.round() as i32,
        y.round() as i32,
        height,
        view.width(),
        view.height(),
        pop_w,
        pop_h,
        above,
        gap,
    );
    let position = if anchor.above {
        gtk::PositionType::Top
    } else {
        gtk::PositionType::Bottom
    };
    if panel.position() != position {
        panel.set_position(position);
    }
    let rect = gtk::gdk::Rectangle::new(anchor.x, anchor.y, 1, anchor.height.max(1));
    let (has_rect, current) = panel.pointing_to();
    if !has_rect
        || current.x() != rect.x()
        || current.y() != rect.y()
        || current.height() != rect.height()
    {
        panel.set_pointing_to(Some(&rect));
    }
    let rest_y = if anchor.above {
        -anchor.gap
    } else {
        anchor.gap
    };
    let (offset_x, offset_y) = panel.offset();
    if offset_x != 0 || offset_y != rest_y {
        panel.set_offset(0, rest_y);
    }
}

/// Place again once GTK has given the popover a real height.
fn place_link_panel_when_sized(view: &sourceview5::View, panel: &gtk::Popover) {
    let watched = view.clone();
    let view = view.clone();
    let panel = panel.clone();
    let placed = Rc::new(Cell::new(false));
    watched.add_tick_callback(move |_, _| {
        if panel.parent().is_none() || !panel.is_visible() {
            return gtk::glib::ControlFlow::Break;
        }
        if panel.height() <= 1 {
            return gtk::glib::ControlFlow::Continue;
        }
        if placed.replace(true) {
            return gtk::glib::ControlFlow::Break;
        }
        place_link_panel(&view, &panel);
        gtk::glib::ControlFlow::Break
    });
}

/// Place the box on the bar immediately. Used when the helper opens or the editor scrolls.
fn place_link_panel(view: &sourceview5::View, panel: &gtk::Popover) {
    let geom = link_geom(view);
    paint_link_marker(
        view,
        f64::from(geom.buf_x),
        f64::from(geom.buf_y),
        geom.height,
    );
    point_link_panel(
        view,
        panel,
        f64::from(geom.widget_x),
        f64::from(geom.widget_y),
        geom.height,
        geom.above,
    );
    let motion = link_motion(view);
    let mut state = motion.borrow_mut();
    state.marker_x = f64::from(geom.buf_x);
    state.marker_y = f64::from(geom.buf_y);
    state.marker_tx = state.marker_x;
    state.marker_ty = state.marker_y;
    state.pop_x = f64::from(geom.widget_x);
    state.pop_y = f64::from(geom.widget_y);
    state.pop_tx = state.pop_x;
    state.pop_ty = state.pop_y;
    state.height = geom.height;
    state.above = geom.above;
    drop(state);
    sync_link_under_bar(view);
}

/// Move the placement to the character under `x`, `y`. The bar snaps, then the box eases.
pub(crate) fn place_link_panel_at(view: &sourceview5::View, panel: &gtk::Popover, x: f64, y: f64) {
    let (bx, by) = view.window_to_buffer_coords(
        gtk::TextWindowType::Widget,
        x.round() as i32,
        y.round() as i32,
    );
    let iter = link_place_iter(view, bx, by);
    set_link_at(view, iter.offset());
    seek_link_panel(view, panel);
}

fn hold_link_panel(view: &sourceview5::View, panel: &gtk::Popover) {
    let view = view.clone();
    let panel = panel.clone();
    let watched = view.clone();
    watched.add_tick_callback(move |_, _| {
        if view.root().is_none()
            || !view.is_realized()
            || !link_helper_live(&view)
            || !link_bar(&view).is_visible()
        {
            return gtk::glib::ControlFlow::Break;
        }
        if panel.parent().is_some() && !panel.is_visible() && !map_is_moving(&panel) {
            panel.popup();
        }
        gtk::glib::ControlFlow::Continue
    });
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

fn bind_editor_place(pane: &EditorPane, view: &sourceview5::View, display: &gtk::Entry) {
    unsafe {
        if view.data::<bool>("gm-link-dismiss").is_some() {
            return;
        }
        view.set_data("gm-link-dismiss", true);
    }
    let click = gtk::GestureClick::new();
    click.set_button(gtk::gdk::BUTTON_PRIMARY);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let slot = pane.md_helper.link_panel.clone();
    let view_click = view.clone();
    let display_click = display.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        if link_dragging(&view_click) {
            return;
        }
        let panel = slot.borrow().clone();
        let Some(panel) = panel else {
            return;
        };
        if !link_helper_live(&view_click) || !panel.is_visible() {
            return;
        }
        if over_link_handle(&view_click, x, y) {
            return;
        }
        place_link_panel_at(&view_click, &panel, x, y);
        view_click.set_cursor_visible(false);
        display_click.grab_focus();
        let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
    });
    view.add_controller(click);
}

fn bind_link_handle(view: &sourceview5::View, handle: &gtk::Widget, panel: &gtk::Popover) {
    unsafe {
        if handle.data::<bool>("gm-link-drag").is_some() {
            return;
        }
        handle.set_data("gm-link-drag", true);
    }
    let drag = gtk::GestureDrag::new();
    drag.set_button(gtk::gdk::BUTTON_PRIMARY);
    drag.set_exclusive(true);
    let state: Rc<RefCell<Option<LinkDrag>>> = Rc::new(RefCell::new(None));
    let view_begin = view.clone();
    let handle_begin = handle.clone();
    let panel_begin = panel.clone();
    let state_begin = state.clone();
    drag.connect_drag_begin(clone!(
        #[strong]
        state_begin,
        #[weak]
        view_begin,
        #[weak]
        handle_begin,
        #[weak]
        panel_begin,
        move |gesture, _, _| {
            set_link_dragging(&view_begin, true);
            let (origin_x, origin_y, height) = bar_anchor(&view_begin);
            let shift = pointer_in_view(&view_begin)
                .map(|(px, py)| {
                    let (bx, by) = buffer_from_view(&view_begin, px, py);
                    (origin_x - bx, origin_y + height / 2 - by)
                })
                .unwrap_or((0, 0));
            set_link_shift(&view_begin, shift);
            *state_begin.borrow_mut() = Some(LinkDrag {
                origin: (origin_x, origin_y),
                height,
                origin_pointer: pointer_in_view(&view_begin),
                shift,
            });
            handle_begin.add_css_class("md-link-grabbed");
            handle_begin.set_cursor_from_name(Some("grabbing"));
            let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
            ensure_edge_scroll(&view_begin, &panel_begin);
        }
    ));
    let view_drag = view.clone();
    let panel_drag = panel.clone();
    let state_drag = state.clone();
    drag.connect_drag_update(clone!(
        #[strong]
        state_drag,
        #[weak]
        view_drag,
        #[weak]
        panel_drag,
        move |gesture, _, _| {
            let Some(drag) = state_drag.borrow().as_ref().copied() else {
                return;
            };
            let (bx, by) = if let Some((px, py)) = pointer_in_view(&view_drag) {
                let (bx, by) = buffer_from_view(&view_drag, px, py);
                (bx + drag.shift.0, by + drag.shift.1)
            } else {
                let (dx, dy) = drag_delta(&view_drag, gesture, drag.origin_pointer);
                (
                    drag.origin.0 + dx.round() as i32,
                    drag.origin.1 + dy.round() as i32 + drag.height / 2,
                )
            };
            let iter = link_place_iter(&view_drag, bx, by);
            if iter.offset() == link_at(&view_drag) {
                return;
            }
            set_link_at(&view_drag, iter.offset());
            seek_link_panel(&view_drag, &panel_drag);
        }
    ));
    let view_end = view.clone();
    let handle_end = handle.clone();
    let state_end = state.clone();
    drag.connect_drag_end(clone!(
        #[strong]
        state_end,
        #[weak]
        view_end,
        #[weak]
        handle_end,
        move |_, _, _| {
            handle_end.remove_css_class("md-link-grabbed");
            handle_end.set_cursor_from_name(Some("grab"));
            state_end.borrow_mut().take();
            set_link_dragging(&view_end, false);
        }
    ));
    handle.add_controller(drag);
}

#[derive(Clone, Copy)]
struct LinkDrag {
    origin: (i32, i32),
    height: i32,
    origin_pointer: Option<(f64, f64)>,
    shift: (i32, i32),
}

fn drag_delta(
    view: &sourceview5::View,
    gesture: &gtk::GestureDrag,
    origin_pointer: Option<(f64, f64)>,
) -> (f64, f64) {
    if let (Some(start), Some(now)) = (origin_pointer, pointer_in_view(view)) {
        return (now.0 - start.0, now.1 - start.1);
    }
    gesture.offset().unwrap_or((0.0, 0.0))
}

/// Caret on the wrapped row under `by`. A point past that row's last glyph
/// sits after that glyph. Any other point sits in the gap between glyphs.
fn link_place_iter(view: &sourceview5::View, bx: i32, by: i32) -> gtk::TextIter {
    let (row, end) = display_row_at(view, by);
    if bx >= display_line_right(view, &row, &end) {
        return end;
    }
    let Some((mut iter, trailing)) = view.iter_at_position(bx, by) else {
        return row;
    };
    if trailing > 0 {
        iter.forward_chars(trailing);
    }
    if iter.offset() < row.offset() {
        return row;
    }
    if iter.offset() > end.offset() {
        return end;
    }
    iter
}

/// `line_at_y` returns the start of the paragraph. Wrapped rows are separate
/// display lines, so walk those until `by` falls in one.
fn display_row_at(view: &sourceview5::View, by: i32) -> (gtk::TextIter, gtk::TextIter) {
    let (mut start, _) = view.line_at_y(by.max(0));
    loop {
        let mut end = start.clone();
        let _ = view.forward_display_line_end(&mut end);
        let mut next = start.clone();
        let has_next = view.forward_display_line(&mut next);
        if !has_next || next.offset() <= start.offset() {
            return (start, end);
        }
        let next_y = view.iter_location(&next).y();
        let start_y = view.iter_location(&start).y();
        if by < next_y || next_y <= start_y {
            return (start, end);
        }
        start = next;
    }
}

fn display_line_right(view: &sourceview5::View, line: &gtk::TextIter, end: &gtk::TextIter) -> i32 {
    if end.offset() <= line.offset() {
        let loc = view.iter_location(line);
        return loc.x().saturating_add(loc.width().max(1));
    }
    let mut last = end.clone();
    if !last.backward_char() {
        let loc = view.iter_location(end);
        return loc.x().saturating_add(loc.width().max(1));
    }
    let loc = view.iter_location(&last);
    loc.x().saturating_add(loc.width().max(1))
}

/// Buffer point of the bar for a pointer in the view. `shift` is the bar's
/// offset from the pointer at the moment of the grab, so the bar stays on the
/// character beside the handle.
fn buffer_from_view(view: &sourceview5::View, px: f64, py: f64) -> (i32, i32) {
    view.window_to_buffer_coords(
        gtk::TextWindowType::Widget,
        px.round() as i32,
        py.round() as i32,
    )
}

const EDGE_BAND: f64 = 72.0;

/// Scroll step for one frame. Negative moves up. Zero stays put.
/// The step grows with how far the pointer is into the top or bottom band.
pub(crate) fn edge_scroll_step(pointer_y: f64, view_height: f64) -> f64 {
    if view_height <= 1.0 {
        return 0.0;
    }
    if pointer_y < EDGE_BAND {
        let depth = if pointer_y < 0.0 {
            EDGE_BAND
        } else {
            EDGE_BAND - pointer_y
        };
        return -edge_momentum(depth);
    }
    if pointer_y > view_height - EDGE_BAND {
        let depth = if pointer_y > view_height {
            EDGE_BAND
        } else {
            pointer_y - (view_height - EDGE_BAND)
        };
        return edge_momentum(depth);
    }
    0.0
}

fn edge_momentum(depth: f64) -> f64 {
    let t = (depth / EDGE_BAND).clamp(0.0, 1.0);
    4.0 + 64.0 * t * t
}

fn view_vadjustment(view: &sourceview5::View) -> Option<gtk::Adjustment> {
    let mut widget = view.parent();
    while let Some(current) = widget {
        if let Some(scroll) = current.downcast_ref::<gtk::ScrolledWindow>() {
            return Some(scroll.vadjustment());
        }
        widget = current.parent();
    }
    None
}

fn apply_edge_scroll(view: &sourceview5::View, pointer_y: f64) -> bool {
    let step = edge_scroll_step(pointer_y, f64::from(view.height()));
    if step == 0.0 {
        return false;
    }
    let Some(adj) = view_vadjustment(view) else {
        return false;
    };
    let floor = adj.lower();
    let ceil = (adj.upper() - adj.page_size()).max(floor);
    let next = (adj.value() + step).clamp(floor, ceil);
    if (next - adj.value()).abs() < 0.5 {
        return false;
    }
    adj.set_value(next);
    true
}

fn ensure_edge_scroll(view: &sourceview5::View, panel: &gtk::Popover) {
    unsafe {
        if view
            .data::<bool>("gm-link-edge-scroll")
            .is_some_and(|flag| *flag.as_ref())
        {
            return;
        }
        view.set_data("gm-link-edge-scroll", true);
    }
    let panel = panel.clone();
    view.add_tick_callback(move |view, _| {
        if !link_dragging(view) {
            unsafe {
                view.set_data("gm-link-edge-scroll", false);
            }
            return gtk::glib::ControlFlow::Break;
        }
        let Some((px, py)) = pointer_in_view(view) else {
            return gtk::glib::ControlFlow::Continue;
        };
        if !apply_edge_scroll(view, py) {
            return gtk::glib::ControlFlow::Continue;
        }
        let (sx, sy) = link_shift(view);
        let (bx, by) = buffer_from_view(view, px, py);
        let iter = link_place_iter(view, bx + sx, by + sy);
        if iter.offset() != link_at(view) {
            set_link_at(view, iter.offset());
            seek_link_panel(view, &panel);
        }
        gtk::glib::ControlFlow::Continue
    });
}

fn pointer_in_view(view: &sourceview5::View) -> Option<(f64, f64)> {
    let display = gtk::gdk::Display::default()?;
    let seat = display.default_seat()?;
    let device = seat.pointer()?;
    let native = view.native()?;
    let surface = native.surface()?;
    let (sx, sy, _) = surface.device_position(&device)?;
    let root = view.root()?;
    let point = gtk::graphene::Point::new(sx as f32, sy as f32);
    let local = root.compute_point(view, &point)?;
    Some((f64::from(local.x()), f64::from(local.y())))
}

fn set_link_dragging(view: &sourceview5::View, active: bool) {
    unsafe {
        view.set_data("gm-link-drag", active);
    }
}

fn set_link_shift(view: &sourceview5::View, shift: (i32, i32)) {
    unsafe {
        view.set_data("gm-link-shift", shift);
    }
}

fn link_shift(view: &sourceview5::View) -> (i32, i32) {
    unsafe {
        view.data::<(i32, i32)>("gm-link-shift")
            .map(|shift| *shift.as_ref())
            .unwrap_or((0, 0))
    }
}

fn link_dragging(view: &sourceview5::View) -> bool {
    unsafe {
        view.data::<bool>("gm-link-drag")
            .is_some_and(|flag| *flag.as_ref())
    }
}

fn set_link_at(view: &sourceview5::View, offset: i32) {
    unsafe {
        view.set_data("gm-link-at", offset);
    }
}

fn link_at(view: &sourceview5::View) -> i32 {
    unsafe {
        view.data::<i32>("gm-link-at")
            .map(|offset| *offset.as_ref())
            .unwrap_or(0)
    }
}

fn marker_layer(view: &sourceview5::View) -> Option<gtk::Overlay> {
    let mut widget = view.parent();
    while let Some(current) = widget {
        if current.has_css_class("md-link-marker-layer") {
            return current.downcast::<gtk::Overlay>().ok();
        }
        widget = current.parent();
    }
    None
}

fn bind_marker_layer(layer: &gtk::Overlay) {
    unsafe {
        if layer.data::<bool>("gm-link-layer-bound").is_some() {
            return;
        }
        layer.set_data("gm-link-layer-bound", true);
    }
    layer.connect_get_child_position(|_, child| {
        if !child.has_css_class("md-link-handle") && !child.has_css_class("md-link-bar") {
            return None;
        }
        unsafe {
            let rect = child.data::<(i32, i32, i32, i32)>("gm-link-layer-rect")?;
            let (x, y, width, height) = *rect.as_ref();
            Some(gtk::gdk::Rectangle::new(x, y, width.max(1), height.max(1)))
        }
    });
}

fn attach_marker(view: &sourceview5::View, widget: &gtk::Widget) {
    if let Some(layer) = marker_layer(view) {
        bind_marker_layer(&layer);
        let parent_is_layer = widget
            .parent()
            .is_some_and(|parent| parent == layer.clone().upcast::<gtk::Widget>());
        if !parent_is_layer {
            if widget.parent().is_some() {
                widget.unparent();
            }
            layer.add_overlay(widget);
        }
        widget.set_hexpand(false);
        widget.set_vexpand(false);
        widget.set_halign(gtk::Align::Start);
        widget.set_valign(gtk::Align::Start);
        return;
    }
    if widget.parent().is_none() {
        view.add_overlay(widget, 0, 0);
    }
}

fn place_marker_widget(
    view: &sourceview5::View,
    widget: &gtk::Widget,
    buf_x: f64,
    buf_y: f64,
    width: i32,
    height: i32,
) {
    let width = width.max(1);
    let height = height.max(1);
    widget.set_size_request(width, height);
    widget.set_visible(true);
    attach_marker(view, widget);
    let Some(layer) = marker_layer(view) else {
        view.move_overlay(widget, buf_x.round() as i32, buf_y.round() as i32);
        return;
    };
    let (wx, wy) = view.buffer_to_window_coords(
        gtk::TextWindowType::Widget,
        buf_x.round() as i32,
        buf_y.round() as i32,
    );
    let (x, y) = view
        .compute_point(&layer, &gtk::graphene::Point::new(wx as f32, wy as f32))
        .map(|point| (point.x().round() as i32, point.y().round() as i32))
        .unwrap_or((wx, wy));
    unsafe {
        widget.set_data("gm-link-layer-rect", (x, y, width, height));
    }
    layer.queue_allocate();
}

fn link_bar(view: &sourceview5::View) -> gtk::Widget {
    unsafe {
        if let Some(bar) = view.data::<gtk::Widget>("gm-link-bar") {
            return bar.as_ref().clone();
        }
    }
    let bar = gtk::Box::new(gtk::Orientation::Vertical, 0);
    bar.add_css_class("md-link-bar");
    bar.set_can_target(false);
    bar.set_can_focus(false);
    attach_marker(view, bar.upcast_ref());
    let widget: gtk::Widget = bar.upcast();
    unsafe {
        view.set_data("gm-link-bar", widget.clone());
    }
    widget
}

fn link_handle_widget(view: &sourceview5::View) -> gtk::Widget {
    unsafe {
        if let Some(handle) = view.data::<gtk::Widget>("gm-link-handle") {
            return handle.as_ref().clone();
        }
    }
    let handle = link_handle();
    attach_marker(view, handle.upcast_ref());
    let widget: gtk::Widget = handle.upcast();
    unsafe {
        view.set_data("gm-link-handle", widget.clone());
    }
    widget
}

fn paint_link_marker(view: &sourceview5::View, center_x: f64, top_y: f64, height: i32) {
    let height = height.max(1);
    let bar_x = center_x - f64::from(LINK_BAR_THICK) / 2.0;
    let bar = link_bar(view);
    place_marker_widget(view, &bar, bar_x, top_y, LINK_BAR_THICK, height);
    let handle_h = handle_height(height);
    let handle_y = top_y - f64::from(handle_h - height) / 2.0;
    let handle_x = bar_x - f64::from(LINK_HANDLE_GAP + LINK_HANDLE_WIDTH);
    let handle = link_handle_widget(view);
    place_marker_widget(
        view,
        &handle,
        handle_x,
        handle_y,
        LINK_HANDLE_WIDTH,
        handle_h,
    );
    unsafe {
        view.set_data(
            "gm-link-bar-at",
            (center_x.round() as i32, top_y.round() as i32, height),
        );
    }
}

fn hide_link_marker(view: &sourceview5::View) {
    unsafe {
        if let Some(bar) = view.data::<gtk::Widget>("gm-link-bar") {
            bar.as_ref().set_visible(false);
        }
        if let Some(handle) = view.data::<gtk::Widget>("gm-link-handle") {
            handle.as_ref().set_visible(false);
        }
    }
}

fn bar_anchor(view: &sourceview5::View) -> (i32, i32, i32) {
    unsafe {
        view.data::<(i32, i32, i32)>("gm-link-bar-at")
            .map(|anchor| *anchor.as_ref())
            .unwrap_or((0, 0, 1))
    }
}

fn over_link_handle(view: &sourceview5::View, x: f64, y: f64) -> bool {
    let handle = link_handle_widget(view);
    if !handle.is_visible() {
        return false;
    }
    let Some(layer) = marker_layer(view) else {
        return false;
    };
    let Some(local) = view.compute_point(&layer, &gtk::graphene::Point::new(x as f32, y as f32))
    else {
        return false;
    };
    let Some(rect) = (unsafe { handle.data::<(i32, i32, i32, i32)>("gm-link-layer-rect") }) else {
        return false;
    };
    let (rect_x, rect_y, rect_w, rect_h) = unsafe { *rect.as_ref() };
    let rect_w = rect_w.max(LINK_HANDLE_WIDTH);
    let rect_h = rect_h.max(1);
    local.x() >= rect_x as f32
        && local.y() >= rect_y as f32
        && local.x() < (rect_x + rect_w) as f32
        && local.y() < (rect_y + rect_h) as f32
}

struct LinkMotion {
    marker_x: f64,
    marker_y: f64,
    marker_tx: f64,
    marker_ty: f64,
    pop_x: f64,
    pop_y: f64,
    pop_tx: f64,
    pop_ty: f64,
    height: i32,
    above: bool,
    last_us: i64,
    ticking: bool,
}

impl Default for LinkMotion {
    fn default() -> Self {
        Self {
            marker_x: 0.0,
            marker_y: 0.0,
            marker_tx: 0.0,
            marker_ty: 0.0,
            pop_x: 0.0,
            pop_y: 0.0,
            pop_tx: 0.0,
            pop_ty: 0.0,
            height: 1,
            above: true,
            last_us: 0,
            ticking: false,
        }
    }
}

fn link_motion(view: &sourceview5::View) -> Rc<RefCell<LinkMotion>> {
    unsafe {
        if let Some(slot) = view.data::<Rc<RefCell<LinkMotion>>>("gm-link-motion") {
            return slot.as_ref().clone();
        }
    }
    let slot = Rc::new(RefCell::new(LinkMotion::default()));
    unsafe {
        view.set_data("gm-link-motion", slot.clone());
    }
    slot
}

fn ease_step(current: f64, target: f64, dt: f64, tau: f64) -> f64 {
    if dt <= 0.0 || tau <= 0.0 {
        return current;
    }
    let step = 1.0 - (-dt / tau).exp();
    current + (target - current) * step
}

/// Move `current` toward `target`. A large gap closes quickly, then the step shrinks.
#[cfg(test)]
pub(crate) fn ease_toward(current: f64, target: f64, dt: f64) -> f64 {
    ease_step(current, target, dt, LINK_FOLLOW_TAU)
}

fn seek_link_panel(view: &sourceview5::View, panel: &gtk::Popover) {
    let geom = link_geom(view);
    let motion = link_motion(view);
    {
        let mut state = motion.borrow_mut();
        state.marker_tx = f64::from(geom.buf_x);
        state.marker_ty = f64::from(geom.buf_y);
        state.pop_tx = f64::from(geom.widget_x);
        state.pop_ty = f64::from(geom.widget_y);
        state.height = geom.height;
        state.above = geom.above;
    }
    ensure_link_motion(view, panel);
    sync_link_under_bar(view);
}

fn ensure_link_motion(view: &sourceview5::View, panel: &gtk::Popover) {
    let motion = link_motion(view);
    {
        let state = motion.borrow();
        if state.ticking {
            return;
        }
        let marker_done = (state.marker_tx - state.marker_x).abs() < 0.4
            && (state.marker_ty - state.marker_y).abs() < 0.4;
        let pop_done =
            (state.pop_tx - state.pop_x).abs() < 0.4 && (state.pop_ty - state.pop_y).abs() < 0.4;
        if marker_done && pop_done {
            return;
        }
    }
    {
        let mut state = motion.borrow_mut();
        state.ticking = true;
        state.last_us = 0;
    }
    let motion = motion.clone();
    let view_tick = view.clone();
    let panel_tick = panel.clone();
    view.add_tick_callback(move |_, clock| {
        step_link_motion(&view_tick, &panel_tick, &motion, clock.frame_time())
    });
}

fn step_link_motion(
    view: &sourceview5::View,
    panel: &gtk::Popover,
    motion: &Rc<RefCell<LinkMotion>>,
    now_us: i64,
) -> gtk::glib::ControlFlow {
    if view.root().is_none() || !view.is_realized() {
        motion.borrow_mut().ticking = false;
        return gtk::glib::ControlFlow::Break;
    }
    if !panel.is_visible() {
        let marker_open = link_bar(view).is_visible() && panel.parent().is_some();
        if !marker_open {
            motion.borrow_mut().ticking = false;
            return gtk::glib::ControlFlow::Break;
        }
        panel.popup();
    }
    let frame = {
        let mut state = motion.borrow_mut();
        let dt = if state.last_us == 0 {
            1.0 / 60.0
        } else {
            f64::from((now_us - state.last_us).max(0) as u32) / 1_000_000.0
        };
        state.last_us = now_us;
        state.marker_x = ease_step(state.marker_x, state.marker_tx, dt, LINK_SNAP_TAU);
        state.marker_y = ease_step(state.marker_y, state.marker_ty, dt, LINK_SNAP_TAU);
        state.pop_x = ease_step(state.pop_x, state.pop_tx, dt, LINK_FOLLOW_TAU);
        state.pop_y = ease_step(state.pop_y, state.pop_ty, dt, LINK_FOLLOW_TAU);
        let done = (state.marker_tx - state.marker_x).abs() < 0.4
            && (state.marker_ty - state.marker_y).abs() < 0.4
            && (state.pop_tx - state.pop_x).abs() < 0.4
            && (state.pop_ty - state.pop_y).abs() < 0.4;
        if done {
            state.marker_x = state.marker_tx;
            state.marker_y = state.marker_ty;
            state.pop_x = state.pop_tx;
            state.pop_y = state.pop_ty;
            state.ticking = false;
        }
        (
            state.marker_x,
            state.marker_y,
            state.pop_x,
            state.pop_y,
            state.height,
            state.above,
            done,
        )
    };
    paint_link_marker(view, frame.0, frame.1, frame.4);
    if panel.is_visible() {
        point_link_panel(view, panel, frame.2, frame.3, frame.4, frame.5);
    }
    if frame.6 {
        gtk::glib::ControlFlow::Break
    } else {
        gtk::glib::ControlFlow::Continue
    }
}

/// Widget point of the handle edge. The real caret stays where it was.
#[cfg(test)]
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
                        if view.is_mapped() && pop.is_mapped() {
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
