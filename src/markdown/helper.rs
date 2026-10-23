//! Editor-header helper for the markdown source view.
//!
//! One group is centered in the free space after the path and the controls
//! that stay on screen. In Viewer + Editor that space is the Editor column,
//! not the Preview plus Editor width. Compare reparents that same group onto
//! the focused editor. Buttons call the markdown edits. No second mark, list,
//! link, or picture string builder lives here.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use gtk::glib::clone;
use gtk::prelude::*;

use crate::markdown::split::MdViewMode;
use crate::worktree::editor::EditorPane;

/// One header slot. A grayed button still uses a slot.
pub(crate) const HELPER_SLOT_PX: i32 = 34;
/// Preview | Split | Editor open width. The compact slot is 54px and grows
/// to this width toward the path. The pill reserves it before the hover.
/// `data/theme-selector.css` (`.md-mode-sizer.md-mode-expanded`).
const MODE_SLOT_OPEN_PX: i32 = 102;
pub(crate) const HELPER_BUTTONS: usize = 8;
const TABLE_GRID: usize = 5;

/// How many leading buttons stay in the header. The rest go under the ellipsis.
/// `available_px` is the width left after the group's own margins.
/// Each slot is [`HELPER_SLOT_PX`]. The header pill uses [`inline_that_fit`]
/// with the buttons' measured widths instead.
#[must_use]
pub(crate) fn helper_inline_count(available_px: i32) -> usize {
    if available_px <= 0 {
        return 0;
    }
    let all = HELPER_SLOT_PX * i32::try_from(HELPER_BUTTONS).unwrap_or(0);
    if available_px >= all {
        return HELPER_BUTTONS;
    }
    let room = available_px.saturating_sub(HELPER_SLOT_PX);
    let count = room / HELPER_SLOT_PX;
    usize::try_from(count.max(0))
        .unwrap_or(0)
        .min(HELPER_BUTTONS.saturating_sub(1))
}

/// Slot width of `inline` buttons, plus the ellipsis when some do not fit.
#[cfg_attr(not(test), allow(dead_code))] // tests lock the slot math; the bar does not request it
#[must_use]
pub(crate) fn helper_width_px(inline: usize) -> i32 {
    let inline = inline.min(HELPER_BUTTONS);
    let mut width = HELPER_SLOT_PX * i32::try_from(inline).unwrap_or(0);
    if inline < HELPER_BUTTONS {
        width += HELPER_SLOT_PX;
    }
    width.max(HELPER_SLOT_PX)
}

/// How many leading buttons fit in `room`.
///
/// Widths are the measured buttons, left to right. A gray button keeps its width.
/// When the sum does not fit, `more_w` is reserved and the rest go under More.
#[must_use]
pub(crate) fn inline_that_fit(room: i32, widths: &[i32], more_w: i32) -> usize {
    if room <= 0 || widths.is_empty() {
        return 0;
    }
    let all = widths
        .iter()
        .fold(0i32, |sum, width| sum.saturating_add(*width));
    if all <= room {
        return widths.len();
    }
    let mut used = more_w.max(0);
    let mut count = 0usize;
    for width in widths {
        let next = used.saturating_add(*width);
        if next > room {
            break;
        }
        used = next;
        count += 1;
    }
    count
}

/// `(x, width)` of the column the helper centers in, in header coordinates.
///
/// `preview_width` is the Preview column. The Editor column is the header
/// minus that width. Zero is Editor-only: the one column is the header.
#[must_use]
pub(crate) fn helper_editor_span(header_width: i32, preview_width: i32) -> (i32, i32) {
    let header_width = header_width.max(0);
    let preview = preview_width.clamp(0, header_width);
    let editor_w = header_width.saturating_sub(preview);
    (preview, editor_w)
}

#[derive(Clone)]
pub(crate) struct Chrome {
    pub(crate) group: gtk::Box,
    /// Expanding slot. The group is centered in this overlay, and its buttons
    /// are not part of the slot's minimum width.
    pub(crate) center: gtk::Overlay,
    inline: gtk::Box,
    overflow: gtk::Box,
    more: gtk::MenuButton,
    buttons: Vec<gtk::Button>,
    cells: Vec<gtk::Button>,
    table_pop: gtk::Popover,
    link_menu: gtk::Popover,
    link_blank: gtk::Button,
    link_helper_row: gtk::Button,
    picture_menu: gtk::Popover,
    picture_blank: gtk::Button,
    picture_browse: gtk::Button,
    pub(crate) link_panel: Rc<RefCell<Option<gtk::Popover>>>,
    /// Last inline count. A matching count still refits when the center or map changes.
    pub(crate) fitted: Rc<Cell<i32>>,
    centered: Rc<Cell<i32>>,
    map_px: Rc<Cell<i32>>,
    pub(crate) ready: Rc<Cell<bool>>,
}

pub(crate) fn build() -> Chrome {
    let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    group.add_css_class("md-helper");
    group.set_halign(gtk::Align::Center);
    group.set_valign(gtk::Align::Center);
    group.set_hexpand(false);
    group.set_visible(false);
    group.set_margin_start(6);
    group.set_margin_end(6);
    // The main child gives the bar a button-height slot and no minimum width.
    // The pill is an overlay, so halign centers it, and it does not force the
    // header (or the window) to stay wide enough for all eight buttons.
    let slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    slot.set_size_request(0, HELPER_SLOT_PX);
    slot.set_hexpand(true);
    let center = gtk::Overlay::new();
    center.add_css_class("md-helper-center");
    center.set_hexpand(true);
    center.set_halign(gtk::Align::Fill);
    center.set_valign(gtk::Align::Center);
    center.set_visible(false);
    center.set_overflow(gtk::Overflow::Hidden);
    center.set_child(Some(&slot));
    center.add_overlay(&group);
    center.set_measure_overlay(&group, false);
    let inline = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inline.add_css_class("md-helper-inline");
    let overflow = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    overflow.add_css_class("md-helper-overflow");
    let more_icon = gtk::Image::from_icon_name("view-more-symbolic");
    more_icon.set_pixel_size(16);
    let more_pop = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .child(&overflow)
        .build();
    let more = gtk::MenuButton::builder()
        .child(&more_icon)
        .popover(&more_pop)
        .has_frame(false)
        .always_show_arrow(false)
        .tooltip_text("More")
        .css_classes(["flat", "md-helper-btn"])
        .valign(gtk::Align::Center)
        .build();
    more.set_size_request(HELPER_SLOT_PX, HELPER_SLOT_PX);
    more.set_focus_on_click(false);
    more.update_property(&[gtk::accessible::Property::Label("More".into())]);
    let specs = [
        ("format-text-italic-symbolic", "Italic"),
        ("format-text-bold-symbolic", "Bold"),
        ("view-list-bullet-symbolic", "Bullet list"),
        ("view-list-ordered-symbolic", "Numbered list"),
        ("view-list-symbolic", "Task list"),
        ("view-grid-symbolic", "Table"),
        ("insert-image-symbolic", "Picture"),
        ("insert-link-symbolic", "Link"),
    ];
    let mut buttons = Vec::with_capacity(HELPER_BUTTONS);
    for (icon, label) in specs {
        let button = helper_button(icon, label);
        inline.append(&button);
        buttons.push(button);
    }
    group.append(&inline);
    group.append(&more);
    more.set_visible(false);
    let (table_pop, cells) = table_grid();
    table_pop.set_parent(&buttons[5]);
    let (link_menu, link_blank, link_helper_row) = link_dropdown();
    link_menu.set_parent(&buttons[7]);
    let (picture_menu, picture_blank, picture_browse) = picture_dropdown();
    picture_menu.set_parent(&buttons[6]);
    let chrome = Chrome {
        group,
        center,
        inline,
        overflow,
        more,
        buttons,
        cells,
        table_pop,
        link_menu,
        link_blank,
        link_helper_row,
        picture_menu,
        picture_blank,
        picture_browse,
        link_panel: Rc::new(RefCell::new(None)),
        fitted: Rc::new(Cell::new(-1)),
        centered: Rc::new(Cell::new(-1)),
        map_px: Rc::new(Cell::new(-1)),
        ready: Rc::new(Cell::new(false)),
    };
    // GtkWidget has no width notification. Follow the allocation until it
    // repeats, then stop. Window resizes call fit(), which can show buttons
    // again. This tick only drops buttons that do not fit.
    let wired = chrome.clone();
    let seen = Rc::new(Cell::new(-1));
    chrome.center.add_tick_callback(move |center, _| {
        let width = center.width();
        if width <= 1 || seen.replace(width) != width {
            return gtk::glib::ControlFlow::Continue;
        }
        collapse_to_slot(&wired);
        gtk::glib::ControlFlow::Break
    });
    chrome
}

fn helper_button(icon: &str, label: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let button = gtk::Button::builder()
        .child(&image)
        .has_frame(false)
        .tooltip_text(label)
        .css_classes(["flat", "md-helper-btn"])
        .valign(gtk::Align::Center)
        .build();
    button.set_size_request(HELPER_SLOT_PX, HELPER_SLOT_PX);
    button.set_focus_on_click(false);
    button.set_focusable(false);
    button.update_property(&[gtk::accessible::Property::Label(label.into())]);
    button
}

fn table_grid() -> (gtk::Popover, Vec<gtk::Button>) {
    let grid = gtk::Grid::new();
    grid.add_css_class("md-table-grid");
    grid.set_row_spacing(4);
    grid.set_column_spacing(4);
    let mut cells = Vec::with_capacity(TABLE_GRID * TABLE_GRID);
    for row in 0..TABLE_GRID {
        for column in 0..TABLE_GRID {
            let cell = gtk::Button::builder()
                .css_classes(["md-table-cell"])
                .has_frame(true)
                .focus_on_click(false)
                .build();
            cell.set_size_request(18, 18);
            grid.attach(&cell, column as i32, row as i32, 1, 1);
            cells.push(cell);
        }
    }
    let pop = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .child(&grid)
        .build();
    (pop, cells)
}

pub(crate) fn bind(pane: &EditorPane) {
    let chrome = &pane.md_helper;
    let italic = chrome.buttons[0].clone();
    let bold = chrome.buttons[1].clone();
    let bullet = chrome.buttons[2].clone();
    let numbered = chrome.buttons[3].clone();
    let task = chrome.buttons[4].clone();
    let table = chrome.buttons[5].clone();
    let picture = chrome.buttons[6].clone();
    let link = chrome.buttons[7].clone();
    let link_menu = chrome.link_menu.clone();
    let picture_menu = chrome.picture_menu.clone();
    italic.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_mark(&pane, crate::markdown::marks::MarkKind::Italic)
    ));
    bold.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_mark(&pane, crate::markdown::marks::MarkKind::Bold)
    ));
    bullet.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_list(&pane, crate::markdown::lists::PrefixKind::Bullet)
    ));
    numbered.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_list(&pane, crate::markdown::lists::PrefixKind::Numbered)
    ));
    task.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_list(&pane, crate::markdown::lists::PrefixKind::Task)
    ));
    let table_pop = chrome.table_pop.clone();
    let table_cells = chrome.cells.clone();
    table.connect_clicked(clone!(
        #[strong]
        table_pop,
        #[strong]
        table_cells,
        move |button| {
            if !button.is_sensitive() {
                return;
            }
            clear_table_hot(&table_cells);
            table_pop.popup();
        }
    ));
    wire_table_cells(pane);
    picture.connect_clicked(clone!(
        #[strong]
        picture_menu,
        move |button| open_link_dropdown(button, &picture_menu)
    ));
    link.connect_clicked(clone!(
        #[strong]
        link_menu,
        move |button| open_link_dropdown(button, &link_menu)
    ));
    wire_link_rows(pane);
    wire_picture_rows(pane);
    watch_view(pane, &pane.view);
    watch_view(pane, &pane.compare_left_view);
    watch_view(pane, &pane.compare_right_view);
    let pane_width = pane.clone();
    pane.file_header
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_width));
    let pane_left = pane.clone();
    pane.compare_left_bar
        .half
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_left));
    let pane_right = pane.clone();
    pane.compare_right_bar
        .half
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_right));
    let pane_mode = pane.clone();
    pane.md_mode_sizer
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_mode));
    let pane_left_mode = pane.clone();
    pane.compare_left_bar
        .mode_sizer
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_left_mode));
    let pane_right_mode = pane.clone();
    pane.compare_right_bar
        .mode_sizer
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_right_mode));
    let pane_host = pane.clone();
    pane.view_wrap_host
        .connect_notify_local(Some("width"), move |_, _| fit(&pane_host));
    let pane_host_map = pane.clone();
    pane.view_wrap_host
        .connect_map(move |_| fit(&pane_host_map));
    chrome.ready.set(true);
    refill(chrome, HELPER_BUTTONS);
    chrome
        .fitted
        .set(i32::try_from(HELPER_BUTTONS).unwrap_or(0));
    let pane_room = pane.clone();
    let seen_room = Rc::new(Cell::new(i32::MIN));
    pane.header_row.add_tick_callback(move |header, _| {
        if !pill_on_header(&pane_room) || !pane_room.md_helper.group.is_visible() {
            return gtk::glib::ControlFlow::Continue;
        }
        let Some(room) = helper_room(&pane_room) else {
            return gtk::glib::ControlFlow::Continue;
        };
        if seen_room.replace(room) == room {
            return gtk::glib::ControlFlow::Continue;
        }
        if sync_helper_collapse(&pane_room) {
            header.queue_allocate();
        }
        gtk::glib::ControlFlow::Continue
    });
    sync(pane);
}

fn wire_table_cells(pane: &EditorPane) {
    let cells = pane.md_helper.cells.clone();
    for row in 0..TABLE_GRID {
        for column in 0..TABLE_GRID {
            let index = row * TABLE_GRID + column;
            let cell = cells[index].clone();
            let hot = cells.clone();
            let motion = gtk::EventControllerMotion::new();
            motion.connect_enter(move |_, _, _| paint_table_hot(&hot, column + 1, row + 1));
            cell.add_controller(motion);
            let pop = pane.md_helper.table_pop.clone();
            let more = pane.md_helper.more.clone();
            cell.connect_clicked(clone!(
                #[strong]
                pane,
                move |_| {
                    insert_table(&pane, column + 1, row + 1);
                    pop.popdown();
                    more.popdown();
                }
            ));
        }
    }
    let leave = gtk::EventControllerMotion::new();
    let hot = pane.md_helper.cells.clone();
    leave.connect_leave(move |_| clear_table_hot(&hot));
    if let Some(child) = pane.md_helper.table_pop.child() {
        child.add_controller(leave);
    }
}

fn paint_table_hot(cells: &[gtk::Button], columns: usize, rows: usize) {
    for (index, cell) in cells.iter().enumerate() {
        let column = index % TABLE_GRID;
        let row = index / TABLE_GRID;
        if column < columns && row < rows {
            cell.add_css_class("md-table-hot");
        } else {
            cell.remove_css_class("md-table-hot");
        }
    }
}

fn clear_table_hot(cells: &[gtk::Button]) {
    for cell in cells {
        cell.remove_css_class("md-table-hot");
    }
}

fn watch_view(pane: &EditorPane, view: &sourceview5::View) {
    let pane_buf = pane.clone();
    let view_buf = view.clone();
    view.connect_notify_local(Some("buffer"), move |_, _| {
        watch_buffer(&pane_buf, &view_buf);
        sync_buttons(&pane_buf);
    });
    watch_buffer(pane, view);
}

fn watch_buffer(pane: &EditorPane, view: &sourceview5::View) {
    let buf = view.buffer();
    unsafe {
        if buf.data::<bool>("gm-md-helper-watch").is_some() {
            return;
        }
        buf.set_data("gm-md-helper-watch", true);
    }
    let pane_mark = pane.clone();
    buf.connect_mark_set(move |_, _, _| sync_buttons(&pane_mark));
    let pane_edit = pane.clone();
    buf.connect_changed(move |_| sync_buttons(&pane_edit));
}

pub(crate) fn sync(pane: &EditorPane) {
    if !pane.md_helper.ready.get() {
        return;
    }
    let show = editor_on_screen(pane);
    pane.md_helper.group.set_visible(show);
    pane.md_helper.center.set_visible(show);
    pane.md_helper.center.set_hexpand(show);
    if show {
        place(pane);
        pane.sync_path_cap();
        pane.md_helper.fitted.set(-1);
        pane.md_helper.centered.set(-1);
        pane.md_helper.map_px.set(-1);
        fit(pane);
        pane.sync_path_cap();
        fit(pane);
    } else {
        pane.path_slot.set_hexpand(true);
        pane.md_helper.center.set_margin_start(0);
        pane.md_helper.center.set_margin_end(0);
        set_duo_gap_expand(&pane.compare_left_bar.half, true);
        set_duo_gap_expand(&pane.compare_right_bar.half, true);
    }
    sync_buttons(pane);
}

fn editor_on_screen(pane: &EditorPane) -> bool {
    if pane.compare_showing() {
        let right = pane.compare_focus_right.get();
        if pane.compare_side_mode(right) != MdViewMode::Editor {
            return false;
        }
        let rel = pane.compare_bar_rel(right);
        return rel
            .as_deref()
            .is_some_and(crate::markdown::paths::is_markdown_path);
    }
    if !pane.md_mode.is_visible() {
        return false;
    }
    if pane.covering_split.get() {
        return pane.tools_overlay.get() && pane.covering_editor_front.get();
    }
    matches!(pane.md_view.get(), MdViewMode::Split | MdViewMode::Editor)
}

fn place(pane: &EditorPane) {
    let center = pane.md_helper.center.clone();
    if pane.compare_showing() {
        seat_group(pane);
        let right = pane.compare_focus_right.get();
        let bar = if right {
            &pane.compare_right_bar
        } else {
            &pane.compare_left_bar
        };
        insert_before(&center, &bar.half, &bar.mode_sizer);
        set_duo_gap_expand(&pane.compare_left_bar.half, right);
        set_duo_gap_expand(&pane.compare_right_bar.half, !right);
        pane.path_slot.set_hexpand(true);
    } else {
        insert_before(&center, &pane.file_header, &pane.md_mode_sizer);
        seat_pill_on_header(pane);
        set_duo_gap_expand(&pane.compare_left_bar.half, true);
        set_duo_gap_expand(&pane.compare_right_bar.half, true);
        pane.path_slot.set_hexpand(false);
    }
}

fn pill_on_header(pane: &EditorPane) -> bool {
    pane.md_helper.group.parent().as_ref() == Some(pane.header_row.upcast_ref())
}

/// The pill is an overlay on the header, like Undo. The slot stays in the bar
/// so the path and the mode buttons keep their ends. `get_child_position`
/// centers the pill on the Editor column.
fn seat_pill_on_header(pane: &EditorPane) {
    let group = &pane.md_helper.group;
    let header = &pane.header_row;
    if !pill_on_header(pane) {
        group.unparent();
        header.add_overlay(group);
        header.set_measure_overlay(group, false);
        header.set_clip_overlay(group, false);
    }
    pane.md_helper.center.set_margin_start(0);
    pane.md_helper.center.set_margin_end(0);
}

fn seat_group(pane: &EditorPane) {
    let group = &pane.md_helper.group;
    let center = &pane.md_helper.center;
    if group.parent().as_ref() == Some(center.upcast_ref::<gtk::Widget>()) {
        return;
    }
    group.unparent();
    center.add_overlay(group);
    center.set_measure_overlay(group, false);
    group.set_halign(gtk::Align::Center);
    group.set_hexpand(false);
}

fn set_duo_gap_expand(half: &gtk::Box, expand: bool) {
    let mut child = half.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.has_css_class("compare-duo-gap") && widget.hexpands() != expand {
            widget.set_hexpand(expand);
        }
    }
}

fn insert_before(child: &impl IsA<gtk::Widget>, parent: &gtk::Box, before: &impl IsA<gtk::Widget>) {
    let child = child.upcast_ref::<gtk::Widget>();
    let before = before.upcast_ref::<gtk::Widget>();
    let same = child.parent().as_ref() == Some(parent.upcast_ref());
    if same && child.next_sibling().as_ref() == Some(before) {
        return;
    }
    child.unparent();
    let prev = before.prev_sibling();
    parent.insert_child_after(child, prev.as_ref());
}

pub(crate) fn fit(pane: &EditorPane) {
    if !pane.md_helper.ready.get() || !pane.md_helper.group.is_visible() {
        return;
    }
    // Split places the pill from the Editor column during header allocate.
    // Margins on the spacer would slide the mode buttons and are not the center.
    if pill_on_header(pane) {
        if pane.md_helper.center.margin_start() != 0 {
            pane.md_helper.center.set_margin_start(0);
        }
        if pane.md_helper.center.margin_end() != 0 {
            pane.md_helper.center.set_margin_end(0);
        }
        return;
    }
    let center = pane.md_helper.center.clone();
    let Some(parent) = center.parent().and_downcast::<gtk::Box>() else {
        return;
    };
    let width = parent.width();
    if width <= 1 {
        return;
    }
    let on_header = parent == pane.file_header;
    // Undo and Redo stay reserved even when Split hides their sizers and
    // paints the buttons over the editor half.
    let undo_px = if on_header {
        shown_px(&pane.undo, crate::worktree::editor::UNDO_SLOT)
    } else {
        0
    };
    let redo_px = if on_header {
        shown_px(&pane.redo, crate::worktree::editor::UNDO_SLOT)
    } else {
        0
    };
    let mode = mode_slot(pane, on_header);
    let mode_px = slot_px(&mode, if on_header { 54 } else { 44 });
    let versions_px = if on_header {
        slot_px(&pane.versions_sizer, 38)
    } else {
        0
    };
    let map_px = if on_header { map_gutter_px(pane) } else { 0 };
    let path_px = if on_header { path_reserve_px(pane) } else { 0 };
    let margins = pane.md_helper.group.margin_start() + pane.md_helper.group.margin_end();
    let Some((push, end_pad, gap)) = center_in_free(
        pane,
        &parent,
        &center,
        width,
        on_header,
        path_px,
        undo_px,
        redo_px,
        map_px,
        mode_px,
        versions_px,
    ) else {
        // No common bounds yet. Keep the margins already on screen.
        return;
    };
    // Column free width. The full-header remainder still fits all eight.
    let editor_free = gap.saturating_sub(margins);
    let inline = helper_inline_count(editor_free);
    let inline_px = i32::try_from(inline).unwrap_or(0);
    let more_on = inline < pane.md_helper.buttons.len();
    if pane.md_helper.fitted.get() == inline_px
        && pane.md_helper.centered.get() == push
        && pane.md_helper.map_px.get() == map_px
        && center.margin_end() == end_pad
        && pane.md_helper.more.is_visible() == more_on
    {
        return;
    }
    pane.md_helper.fitted.set(inline_px);
    pane.md_helper.centered.set(push);
    pane.md_helper.map_px.set(map_px);
    if center.margin_start() != push {
        center.set_margin_start(push);
    }
    if center.margin_end() != end_pad {
        center.set_margin_end(end_pad);
    }
    refill(&pane.md_helper, inline);
    let group = pane.md_helper.group.clone();
    group.set_halign(gtk::Align::Center);
}

fn shown_px(widget: &impl WidgetExt, floor: i32) -> i32 {
    if !widget.is_visible() {
        return 0;
    }
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    nat_w.max(min_w).max(floor)
}

fn slot_px(widget: &impl WidgetExt, floor: i32) -> i32 {
    if !widget.is_visible() {
        return 0;
    }
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    nat_w
        .max(min_w)
        .max(widget.width())
        .max(floor)
        .saturating_add(widget.margin_start())
        .saturating_add(widget.margin_end())
}

fn mode_slot(pane: &EditorPane, on_header: bool) -> gtk::Box {
    if on_header {
        pane.md_mode_sizer.clone()
    } else if pane.compare_focus_right.get() {
        pane.compare_right_bar.mode_sizer.clone()
    } else {
        pane.compare_left_bar.mode_sizer.clone()
    }
}

fn path_reserve_px(pane: &EditorPane) -> i32 {
    if !pane.path_slot.is_visible() {
        return 0;
    }
    let label = if pane.path_stack.visible_child_name().as_deref() == Some("menu") {
        &pane.menu_label
    } else {
        &pane.header
    };
    let (min_w, nat_w, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
    nat_w
        .max(min_w)
        .saturating_add(pane.path_slot.margin_start())
        .saturating_add(pane.path_slot.margin_end())
}

/// Index column still in the document row, in header-bar coordinates.
fn map_gutter_px(pane: &EditorPane) -> i32 {
    if pane.compare_showing() || !pane.show_index.get() {
        return 0;
    }
    let allowed = crate::worktree::editor::index_header_shown(
        pane.md_mode.is_visible(),
        pane.markdown_editor_shown(),
    );
    if !allowed {
        return 0;
    }
    let gutter = crate::markdown::index::index_gutter_progress(
        pane.index_kind.get(),
        pane.index_tools_progress.get(),
        pane.index_hide_progress.get(),
    );
    if !crate::markdown::index::index_column_visible(gutter) {
        return 0;
    }
    let raw =
        crate::slide::span_row_fill_x(gutter, crate::markdown::index::INDEX_WIDTH).round() as i32;
    raw.saturating_sub(pane.header_row.margin_start())
}

/// `(push, end pad, gap)` — margins of the free region, and the width inside it.
/// In Split the region is the Editor column, not the full header.
fn center_in_free(
    pane: &EditorPane,
    parent: &gtk::Box,
    center: &impl IsA<gtk::Widget>,
    width: i32,
    on_header: bool,
    path_px: i32,
    undo_px: i32,
    redo_px: i32,
    map_px: i32,
    mode_px: i32,
    versions_px: i32,
) -> Option<(i32, i32, i32)> {
    let (col_x, col_w) = editor_column_span(pane, width, on_header)?;
    let col_right = col_x.saturating_add(col_w);
    let leading = leading_px(parent, center, &pane.path_slot, path_px);
    let mut left = leading.max(col_x);
    if on_header {
        left = left.max(map_px);
        if let Some(end) = edge_end(&pane.undo, parent) {
            left = left.max(end);
        } else if pane.undo_anchor_half.get() && undo_px > 0 {
            if let Some(end) = anchored_undo_end(pane, undo_px, redo_px) {
                left = left.max(end);
            }
        }
        if let Some(end) = edge_end(&pane.redo, parent) {
            left = left.max(end);
        }
        if let Some(end) = edge_end(&pane.save, parent) {
            left = left.max(end);
        }
        if let Some(end) = edge_end(&pane.index_btn, parent) {
            left = left.max(end);
        }
    }
    let mut right = width.saturating_sub(mode_px.saturating_add(versions_px));
    if on_header {
        right = right.saturating_sub(slot_px(&pane.pdf_settings_sizer, 38));
        right = right.saturating_sub(slot_px(&pane.gitignore.sizer, 0));
    }
    let mode = mode_slot(pane, on_header);
    if let Some(start) = edge_start(&mode, parent) {
        if start > leading {
            right = right.min(start);
        }
    }
    let natural_right = right;
    right = right.min(col_right);
    left = left.min(right);
    let push = (left - leading).max(0);
    let end_pad = natural_right.saturating_sub(right);
    let gap = right.saturating_sub(left);
    Some((push, end_pad, gap))
}

/// Editor column in header coordinates. Not Split: the header is that one column.
/// `None` when Split has no common bounds yet. Callers keep the previous place.
fn editor_column_span(pane: &EditorPane, header_width: i32, on_header: bool) -> Option<(i32, i32)> {
    if !on_header || !pane.split_half_visible() {
        return Some((0, header_width.max(0)));
    }
    let header_width = header_width.max(0);
    let preview = preview_column_px(pane, header_width, on_header)?;
    let (x, w) = helper_editor_span(header_width, preview);
    let (_, alloc_w) = editor_column_against(&pane.view_wrap_host, &pane.file_header, &pane.stack)?;
    let w = if alloc_w > 1 { w.min(alloc_w) } else { w };
    Some((x, w))
}

/// Editor-column x in the header's coordinates.
/// `host_x` and `header_x` are both measured on one common ancestor.
#[must_use]
pub(crate) fn editor_column_x(host_x: i32, header_x: i32) -> i32 {
    host_x - header_x
}

/// Left edge of a pill whose midpoint is the Editor column's midpoint.
#[must_use]
pub(crate) fn centered_pill_x(column_x: i32, column_w: i32, pill_w: i32) -> i32 {
    column_x + (column_w - pill_w) / 2
}

/// `(x, width)` of the editor wrap in `header` coordinates.
/// `common` must be an ancestor of both. A missing allocation is `None`.
pub(crate) fn editor_column_against(
    host: &impl IsA<gtk::Widget>,
    header: &impl IsA<gtk::Widget>,
    common: &impl IsA<gtk::Widget>,
) -> Option<(i32, i32)> {
    let common = common.upcast_ref::<gtk::Widget>();
    let host_b = host.upcast_ref::<gtk::Widget>().compute_bounds(common)?;
    let header_b = header.upcast_ref::<gtk::Widget>().compute_bounds(common)?;
    if host_b.width() <= 1.0 || header_b.width() <= 1.0 {
        return None;
    }
    let x = editor_column_x(host_b.x().round() as i32, header_b.x().round() as i32);
    Some((x, host_b.width().round() as i32))
}

/// Preview column width. Split uses the editor wrap's x minus the header's x,
/// both on the pane stack. A missing allocation is `None`, not zero and not
/// half the header. Editor-only is zero: that one column is the header.
fn preview_column_px(pane: &EditorPane, header_width: i32, on_header: bool) -> Option<i32> {
    if !on_header || !pane.split_half_visible() {
        return Some(0);
    }
    let header_width = header_width.max(0);
    let (x, _) = editor_column_against(&pane.view_wrap_host, &pane.file_header, &pane.stack)?;
    Some(x.clamp(0, header_width))
}

fn leading_px(
    parent: &gtk::Box,
    center: &impl IsA<gtk::Widget>,
    path_slot: &gtk::Box,
    path_px: i32,
) -> i32 {
    let center = center.upcast_ref::<gtk::Widget>();
    let path_slot = path_slot.upcast_ref::<gtk::Widget>();
    let mut total = 0;
    let mut child = parent.first_child();
    while let Some(widget) = child {
        if widget == *center {
            break;
        }
        child = widget.next_sibling();
        if !widget.is_visible() {
            continue;
        }
        if widget == *path_slot {
            total += path_px + widget.margin_start() + widget.margin_end();
            continue;
        }
        let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
        total += nat_w.max(min_w) + widget.margin_start() + widget.margin_end();
    }
    total
}

fn anchored_undo_end(pane: &EditorPane, undo_px: i32, redo_px: i32) -> Option<i32> {
    let (column_x, _) =
        editor_column_against(&pane.view_wrap_host, &pane.file_header, &pane.stack)?;
    let origin = column_x + crate::worktree::editor::FILE_CHROME_END_PAD;
    Some(origin.saturating_add(undo_px).saturating_add(redo_px))
}

/// Width left for a pill that stays centered on the Editor column.
/// Undo and Redo take the left. The mode slot reserves its open width, so
/// hovering Preview | Split | Editor slides into that gap and does not
/// collapse the pill. Versions and the PDF gear take their live left edge.
pub(crate) fn sync_helper_collapse(pane: &EditorPane) -> bool {
    if !pill_on_header(pane) || !pane.md_helper.group.is_visible() {
        return false;
    }
    let Some(room) = helper_room(pane) else {
        return false;
    };
    let before = pane.md_helper.fitted.get();
    apply_helper_room(pane, room);
    pane.md_helper.fitted.get() != before
}

pub(crate) fn helper_room(pane: &EditorPane) -> Option<i32> {
    let (column_x, column_w) =
        editor_column_against(&pane.view_wrap_host, &pane.header_row, &pane.stack)?;
    if column_w <= 1 {
        return None;
    }
    let center = column_x + column_w / 2;
    let mut left_limit = column_x;
    if pane.undo.is_visible() {
        if let Some(end) = edge_end(&pane.undo, &pane.header_row) {
            left_limit = left_limit.max(end);
        }
    }
    if pane.redo.is_visible() {
        if let Some(end) = edge_end(&pane.redo, &pane.header_row) {
            left_limit = left_limit.max(end);
        }
    }
    let mut right_limit = column_x.saturating_add(column_w);
    if pane.md_mode_sizer.is_visible() {
        if let Some((start, end)) = edge_span(&pane.md_mode_sizer, &pane.header_row) {
            let open = MODE_SLOT_OPEN_PX.max(end.saturating_sub(start));
            let reserved = end.saturating_sub(open);
            if reserved < right_limit {
                right_limit = reserved;
            }
        }
    }
    for widget in [
        pane.versions_sizer.upcast_ref::<gtk::Widget>(),
        pane.pdf_settings_sizer.upcast_ref::<gtk::Widget>(),
    ] {
        if !widget.is_visible() {
            continue;
        }
        let Some(start) = edge_start(widget, &pane.header_row) else {
            continue;
        };
        if start < right_limit {
            right_limit = start;
        }
    }
    // The pill stays on the column midpoint, so each side gets the same room.
    // The tighter side is the mode slide-out.
    let left_room = center.saturating_sub(left_limit);
    let right_room = right_limit.saturating_sub(center);
    if left_room <= 0 || right_room <= 0 {
        return Some(0);
    }
    let margins = pane.md_helper.group.margin_start() + pane.md_helper.group.margin_end();
    Some(
        left_room
            .min(right_room)
            .saturating_mul(2)
            .saturating_sub(margins),
    )
}

fn edge_span(widget: &impl IsA<gtk::Widget>, origin: &impl IsA<gtk::Widget>) -> Option<(i32, i32)> {
    let bounds = widget
        .upcast_ref::<gtk::Widget>()
        .compute_bounds(origin.upcast_ref())?;
    if bounds.width() <= 1.0 {
        return None;
    }
    let start = bounds.x().round() as i32;
    let end = (bounds.x() + bounds.width()).round() as i32;
    Some((start, end))
}

fn measured_px(widget: &impl WidgetExt) -> i32 {
    let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
    let (request, _) = widget.size_request();
    // A button parked in the hidden More popover measures as 0. Its size
    // request is the slot it takes when it comes back to the row.
    nat_w.max(min_w).max(request).max(0)
}

fn apply_helper_room(pane: &EditorPane, room: i32) {
    let widths: Vec<i32> = pane
        .md_helper
        .buttons
        .iter()
        .filter(|button| button.get_visible())
        .map(measured_px)
        .collect();
    let more_w = measured_px(&pane.md_helper.more);
    let inline = inline_that_fit(room, &widths, more_w);
    let inline_px = i32::try_from(inline).unwrap_or(0);
    let more_on = inline < widths.len();
    if pane.md_helper.fitted.get() == inline_px && pane.md_helper.more.get_visible() == more_on {
        return;
    }
    pane.md_helper.fitted.set(inline_px);
    refill(&pane.md_helper, inline);
}

fn edge_end(widget: &impl IsA<gtk::Widget>, origin: &impl IsA<gtk::Widget>) -> Option<i32> {
    let widget = widget.upcast_ref::<gtk::Widget>();
    if !widget.is_visible() {
        return None;
    }
    let bounds = widget.compute_bounds(origin.upcast_ref())?;
    if bounds.width() <= 1.0 {
        return None;
    }
    Some((bounds.x() + bounds.width()).round() as i32)
}

fn edge_start(widget: &impl IsA<gtk::Widget>, origin: &impl IsA<gtk::Widget>) -> Option<i32> {
    let widget = widget.upcast_ref::<gtk::Widget>();
    if !widget.is_visible() {
        return None;
    }
    let bounds = widget.compute_bounds(origin.upcast_ref())?;
    if bounds.width() <= 1.0 {
        return None;
    }
    Some(bounds.x().round() as i32)
}

/// Hide the right-hand buttons once the slot's content is under eight buttons.
/// `width()` is the content width, so the slot's margins are already out.
/// The header pill is positioned from the Editor column. This tick is the bare
/// slot only; the column tick owns that pill and can put buttons back.
fn collapse_to_slot(chrome: &Chrome) {
    if chrome.group.parent().as_ref() != Some(chrome.center.upcast_ref::<gtk::Widget>()) {
        return;
    }
    let width = chrome.center.width();
    if width <= 1 {
        return;
    }
    let room = width
        .saturating_sub(chrome.group.margin_start())
        .saturating_sub(chrome.group.margin_end());
    let inline = helper_inline_count(room);
    let inline_px = i32::try_from(inline).unwrap_or(0);
    // fit() owns putting buttons back when the column grows. A late tick
    // must not undo that and show all eight again.
    if chrome.fitted.get() >= 0 && inline_px > chrome.fitted.get() {
        return;
    }
    let more_on = inline < chrome.buttons.len();
    if chrome.fitted.get() == inline_px && chrome.more.is_visible() == more_on {
        return;
    }
    chrome.fitted.set(inline_px);
    refill(chrome, inline);
}

pub(crate) fn refill(chrome: &Chrome, inline: usize) {
    for (index, button) in chrome.buttons.iter().enumerate() {
        button.unparent();
        if index < inline {
            chrome.inline.append(button);
        } else {
            chrome.overflow.append(button);
        }
        button.set_visible(true);
    }
    chrome.more.set_visible(inline < chrome.buttons.len());
}

pub(crate) struct CaretFacts {
    pub(crate) selected: bool,
    pub(crate) fenced: bool,
    pub(crate) on_row: bool,
}

pub(crate) fn caret_facts(view: &sourceview5::View) -> CaretFacts {
    let buf = view.buffer();
    let selected = buf
        .selection_bounds()
        .is_some_and(|(start, end)| start.offset() != end.offset());
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let byte = crate::worktree::editor::bytes_for_chars(&full, buf.cursor_position().max(0));
    CaretFacts {
        selected,
        fenced: crate::markdown::insert::in_fence(&full, byte),
        on_row: crate::markdown::insert::on_table_row(&full, byte),
    }
}

fn sync_buttons(pane: &EditorPane) {
    if !pane.md_helper.ready.get() {
        return;
    }
    let view = helper_view(pane);
    let markdown = helper_markdown(pane);
    let editable = view.is_editable();
    let facts = caret_facts(&view);
    let group_on = markdown && editable && !facts.fenced;
    for (index, button) in pane.md_helper.buttons.iter().enumerate() {
        let on = if index == 5 {
            group_on && !facts.selected && !facts.on_row
        } else {
            group_on
        };
        button.set_sensitive(on);
    }
}

pub(crate) fn helper_view(pane: &EditorPane) -> sourceview5::View {
    if pane.compare_showing() {
        let right = pane.compare_focus_right.get();
        if right {
            pane.compare_right_view.clone()
        } else {
            pane.compare_left_view.clone()
        }
    } else {
        pane.view.clone()
    }
}

pub(crate) fn helper_markdown(pane: &EditorPane) -> bool {
    let rel = helper_rel(pane);
    rel.as_deref()
        .is_some_and(crate::markdown::paths::is_markdown_path)
}

pub(crate) fn helper_rel(pane: &EditorPane) -> Option<std::path::PathBuf> {
    if pane.compare_showing() {
        let right = pane.compare_focus_right.get();
        pane.compare_bar_rel(right)
    } else {
        let held = pane.current_rel.borrow();
        held.clone()
    }
}

pub(crate) fn prepare_edit(view: &sourceview5::View) -> bool {
    if !view.is_editable() {
        return false;
    }
    view.buffer().set_enable_undo(true);
    true
}

fn apply_mark(pane: &EditorPane, kind: crate::markdown::marks::MarkKind) {
    let view = helper_view(pane);
    if !prepare_edit(&view) {
        return;
    }
    crate::worktree::editor::apply_source_mark(&view, kind);
}

fn apply_list(pane: &EditorPane, kind: crate::markdown::lists::PrefixKind) {
    let view = helper_view(pane);
    if !prepare_edit(&view) {
        return;
    }
    let buf = view.buffer();
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let (char_start, char_end) = match buf.selection_bounds() {
        Some((start, end)) => (start.offset(), end.offset()),
        None => {
            let caret = buf.cursor_position().max(0);
            (caret, caret)
        }
    };
    let start = crate::worktree::editor::bytes_for_chars(&full, char_start);
    let end = crate::worktree::editor::bytes_for_chars(&full, char_end);
    if start == end {
        let text = match kind {
            crate::markdown::lists::PrefixKind::Bullet => crate::markdown::insert::bullet(),
            crate::markdown::lists::PrefixKind::Numbered => crate::markdown::insert::numbered(),
            crate::markdown::lists::PrefixKind::Task => crate::markdown::insert::task(),
        };
        crate::worktree::editor::apply_source_insert(&view, text);
        return;
    }
    let edit = crate::markdown::lists::prefix_lines(&full, start, end, kind);
    if !edit.changed {
        return;
    }
    crate::worktree::editor::edit_source_span(
        &view,
        &full,
        edit.start,
        edit.end,
        &edit.insert,
        edit.caret,
    );
}

fn insert_table(pane: &EditorPane, columns: usize, rows: usize) {
    let view = helper_view(pane);
    if !prepare_edit(&view) {
        return;
    }
    let facts = caret_facts(&view);
    if facts.selected || facts.fenced || facts.on_row {
        return;
    }
    let text = crate::markdown::insert::table_sized(columns, rows);
    crate::worktree::editor::apply_source_insert(&view, &text);
}

fn apply_picture(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) {
        return;
    }
    if !helper_markdown(pane) {
        return;
    }
    let from = helper_rel(pane);
    let root = {
        let held = pane.md_workdir.borrow();
        held.clone()
    };
    let (Some(root), Some(from)) = (root, from) else {
        return;
    };
    let alt = crate::markdown::link_panel::selection_text(&view);
    crate::worktree::editor::present_picture_dialog(&view, &root, &from, alt);
}

fn picture_dropdown() -> (gtk::Popover, gtk::Button, gtk::Button) {
    let blank = menu_row("Insert Blank");
    let browse = menu_row("Browse");
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.add_css_class("md-link-menu");
    rows.append(&blank);
    rows.append(&browse);
    let menu = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .child(&rows)
        .build();
    (menu, blank, browse)
}

fn wire_picture_rows(pane: &EditorPane) {
    let blank = pane.md_helper.picture_blank.clone();
    let browse = pane.md_helper.picture_browse.clone();
    let menu = pane.md_helper.picture_menu.clone();
    let more = pane.md_helper.more.clone();
    blank.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        menu,
        #[strong]
        more,
        move |_| {
            insert_blank_picture(&pane);
            menu.popdown();
            more.popdown();
        }
    ));
    browse.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        menu,
        #[strong]
        more,
        move |_| {
            menu.popdown();
            more.popdown();
            apply_picture(&pane);
        }
    ));
}

fn insert_blank_picture(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    crate::worktree::editor::insert_user_text(
        &view,
        &crate::markdown::links::markdown_image("image", "path"),
    );
}

fn link_dropdown() -> (gtk::Popover, gtk::Button, gtk::Button) {
    let blank = menu_row("Insert Blank");
    let helper = menu_row("Link Helper");
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.add_css_class("md-link-menu");
    rows.append(&blank);
    rows.append(&helper);
    let menu = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(false)
        .child(&rows)
        .build();
    (menu, blank, helper)
}

fn menu_row(label: &str) -> gtk::Button {
    let button = gtk::Button::with_label(label);
    button.add_css_class("flat");
    button.set_hexpand(true);
    button.set_halign(gtk::Align::Fill);
    button.set_focus_on_click(false);
    button
}

fn wire_link_rows(pane: &EditorPane) {
    let blank = pane.md_helper.link_blank.clone();
    let helper = pane.md_helper.link_helper_row.clone();
    let menu = pane.md_helper.link_menu.clone();
    let more = pane.md_helper.more.clone();
    blank.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        menu,
        #[strong]
        more,
        move |_| {
            insert_blank_link(&pane);
            menu.popdown();
            more.popdown();
        }
    ));
    helper.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        menu,
        #[strong]
        more,
        move |_| {
            menu.popdown();
            more.popdown();
            crate::markdown::link_panel::present_link_helper(&pane);
        }
    ));
}

fn open_link_dropdown(button: &gtk::Button, menu: &gtk::Popover) {
    if !button.is_sensitive() {
        return;
    }
    menu.popup();
}

fn insert_blank_link(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    crate::worktree::editor::insert_user_text(
        &view,
        &crate::markdown::links::markdown_link("link", "path"),
    );
}

pub(crate) use crate::markdown::link_panel::{
    apply_link_handle_motion, finish_link_handle_drag, install_link_mock, link_drag_target,
    LinkMock,
};
