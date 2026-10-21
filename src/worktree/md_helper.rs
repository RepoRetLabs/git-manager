//! Editor-header helper for the markdown source view.
//!
//! One group is centered in the free space after the path and the controls
//! that stay on screen. Compare reparents that same group onto the focused
//! editor. Buttons call the markdown edits. No second mark, list, link, or
//! picture string builder lives here.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use gtk::glib::clone;
use gtk::prelude::*;

use super::EditorPane;
use super::MdViewMode;

/// One header slot. A grayed button still uses a slot.
pub(super) const HELPER_SLOT_PX: i32 = 34;
pub(super) const HELPER_BUTTONS: usize = 8;
const TABLE_GRID: usize = 5;

/// How many leading buttons stay in the header. The rest go under the ellipsis.
/// `available_px` is the width left after the group's own margins.
#[must_use]
pub(super) fn helper_inline_count(available_px: i32) -> usize {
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

/// Width request for `inline` buttons plus the ellipsis when some do not fit.
#[must_use]
pub(super) fn helper_width_px(inline: usize) -> i32 {
    let inline = inline.min(HELPER_BUTTONS);
    let mut width = HELPER_SLOT_PX * i32::try_from(inline).unwrap_or(0);
    if inline < HELPER_BUTTONS {
        width += HELPER_SLOT_PX;
    }
    width.max(HELPER_SLOT_PX)
}

#[derive(Clone)]
pub(super) struct Chrome {
    pub(super) group: gtk::Box,
    /// Expanding slot. The group is centered in whatever width this slot keeps.
    center: gtk::Box,
    inline: gtk::Box,
    overflow: gtk::Box,
    more: gtk::MenuButton,
    buttons: Vec<gtk::Button>,
    cells: Vec<gtk::Button>,
    table_pop: gtk::Popover,
    /// Last inline count. A matching count still refits when the center or map changes.
    fitted: Rc<Cell<i32>>,
    centered: Rc<Cell<i32>>,
    map_px: Rc<Cell<i32>>,
    pub(super) ready: Rc<Cell<bool>>,
}

pub(super) fn build() -> Chrome {
    let group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    group.add_css_class("md-helper");
    group.set_halign(gtk::Align::Center);
    group.set_valign(gtk::Align::Center);
    group.set_hexpand(false);
    group.set_visible(false);
    group.set_margin_start(6);
    group.set_margin_end(6);
    let center = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    center.add_css_class("md-helper-center");
    center.set_hexpand(true);
    center.set_halign(gtk::Align::Fill);
    center.set_valign(gtk::Align::Center);
    center.set_visible(false);
    center.append(&group);
    let inline = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    inline.add_css_class("md-helper-inline");
    let overflow = gtk::Box::new(gtk::Orientation::Vertical, 0);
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
    Chrome {
        group,
        center,
        inline,
        overflow,
        more,
        buttons,
        cells,
        table_pop,
        fitted: Rc::new(Cell::new(-1)),
        centered: Rc::new(Cell::new(-1)),
        map_px: Rc::new(Cell::new(-1)),
        ready: Rc::new(Cell::new(false)),
    }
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

pub(super) fn bind(pane: &EditorPane) {
    let chrome = &pane.md_helper;
    let italic = chrome.buttons[0].clone();
    let bold = chrome.buttons[1].clone();
    let bullet = chrome.buttons[2].clone();
    let numbered = chrome.buttons[3].clone();
    let task = chrome.buttons[4].clone();
    let table = chrome.buttons[5].clone();
    let picture = chrome.buttons[6].clone();
    let link = chrome.buttons[7].clone();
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
        pane,
        move |_| apply_picture(&pane)
    ));
    link.connect_clicked(clone!(
        #[strong]
        pane,
        move |_| apply_link(&pane)
    ));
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
    chrome.ready.set(true);
    refill(chrome, HELPER_BUTTONS);
    chrome
        .group
        .set_size_request(helper_width_px(HELPER_BUTTONS), -1);
    chrome
        .fitted
        .set(i32::try_from(HELPER_BUTTONS).unwrap_or(0));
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

pub(super) fn sync(pane: &EditorPane) {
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
            .is_some_and(crate::markdown::syntax::is_markdown_path);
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
    seat_group(pane);
    let center = pane.md_helper.center.clone();
    if pane.compare_showing() {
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
        set_duo_gap_expand(&pane.compare_left_bar.half, true);
        set_duo_gap_expand(&pane.compare_right_bar.half, true);
        pane.path_slot.set_hexpand(false);
    }
}

fn seat_group(pane: &EditorPane) {
    let group = &pane.md_helper.group;
    let center = &pane.md_helper.center;
    if group.parent().as_ref() == Some(center.upcast_ref()) {
        return;
    }
    group.unparent();
    center.append(group);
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

pub(super) fn fit(pane: &EditorPane) {
    if !pane.md_helper.ready.get() || !pane.md_helper.group.is_visible() {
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
        shown_px(&pane.undo, super::UNDO_SLOT)
    } else {
        0
    };
    let redo_px = if on_header {
        shown_px(&pane.redo, super::UNDO_SLOT)
    } else {
        0
    };
    let mode = mode_slot(pane, on_header);
    let mode_px = slot_px(&mode, if on_header { 54 } else { 44 });
    let save_px = if on_header {
        slot_px(&pane.file_actions_sizer, 38)
    } else {
        0
    };
    let versions_px = if on_header {
        slot_px(&pane.versions_sizer, 38)
    } else {
        0
    };
    let index_px = if on_header {
        slot_px(&pane.index_sizer, 38)
    } else {
        0
    };
    let map_px = if on_header { map_gutter_px(pane) } else { 0 };
    let path_px = if on_header { path_reserve_px(pane) } else { 0 };
    let nav_px = other_chrome_px(&parent, &center, &pane.path_slot, &mode);
    let margins = pane.md_helper.group.margin_start() + pane.md_helper.group.margin_end();
    let budget = width
        .saturating_sub(path_px)
        .saturating_sub(undo_px)
        .saturating_sub(redo_px)
        .saturating_sub(mode_px)
        .saturating_sub(save_px)
        .saturating_sub(versions_px)
        .saturating_sub(index_px)
        .saturating_sub(map_px)
        .saturating_sub(nav_px)
        .saturating_sub(margins);
    let (push, gap) = center_in_free(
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
    );
    let available = budget.min(gap.saturating_sub(margins));
    let inline = helper_inline_count(available);
    let inline_px = i32::try_from(inline).unwrap_or(0);
    if pane.md_helper.fitted.get() == inline_px
        && pane.md_helper.centered.get() == push
        && pane.md_helper.map_px.get() == map_px
    {
        return;
    }
    pane.md_helper.fitted.set(inline_px);
    pane.md_helper.centered.set(push);
    pane.md_helper.map_px.set(map_px);
    if center.margin_start() != push {
        center.set_margin_start(push);
    }
    refill(&pane.md_helper, inline);
    let group = pane.md_helper.group.clone();
    group.set_halign(gtk::Align::Center);
    group.set_size_request(helper_width_px(inline), -1);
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
    let allowed =
        super::policy::index_header_shown(pane.md_mode.is_visible(), pane.markdown_editor_shown());
    if !allowed {
        return 0;
    }
    let gutter = super::md_index::index_gutter_progress(
        pane.index_kind.get(),
        pane.index_tools_progress.get(),
        pane.index_hide_progress.get(),
    );
    if !super::md_index::index_column_visible(gutter) {
        return 0;
    }
    let raw = crate::slide::span_row_fill_x(gutter, super::INDEX_WIDTH).round() as i32;
    raw.saturating_sub(pane.header_row.margin_start())
}

fn other_chrome_px(
    parent: &gtk::Box,
    center: &gtk::Box,
    path_slot: &gtk::Box,
    mode: &gtk::Box,
) -> i32 {
    let center = center.upcast_ref::<gtk::Widget>();
    let path_slot = path_slot.upcast_ref::<gtk::Widget>();
    let mode = mode.upcast_ref::<gtk::Widget>();
    let mut total = 0;
    let mut child = parent.first_child();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget == *center || widget == *path_slot || widget == *mode {
            continue;
        }
        if widget.has_css_class("file-undo-sizer")
            || widget.has_css_class("file-redo-sizer")
            || widget.has_css_class("file-actions-sizer")
            || widget.has_css_class("file-versions-sizer")
            || widget.has_css_class("md-index-toggle-sizer")
            || widget.has_css_class("file-pdf-settings-sizer")
            || widget.has_css_class("compare-duo-gap")
        {
            continue;
        }
        if !widget.is_visible() {
            continue;
        }
        let (min_w, nat_w, _, _) = widget.measure(gtk::Orientation::Horizontal, -1);
        total += nat_w.max(min_w) + widget.margin_start() + widget.margin_end();
    }
    total
}

/// `(push, gap)` — margin that starts the free region, and the width inside it.
fn center_in_free(
    pane: &EditorPane,
    parent: &gtk::Box,
    center: &gtk::Box,
    width: i32,
    on_header: bool,
    path_px: i32,
    undo_px: i32,
    redo_px: i32,
    map_px: i32,
    mode_px: i32,
    versions_px: i32,
) -> (i32, i32) {
    let leading = leading_px(parent, center, &pane.path_slot, path_px);
    let mut left = leading;
    if on_header {
        left = left.max(map_px);
        if let Some(end) = edge_end(&pane.undo, parent) {
            left = left.max(end);
        } else if pane.undo_anchor_half.get() && undo_px > 0 {
            left = left.max(anchored_undo_end(pane, undo_px, redo_px));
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
    let push = (left - leading).max(0);
    let gap = right.saturating_sub(left);
    (push, gap)
}

fn leading_px(parent: &gtk::Box, center: &gtk::Box, path_slot: &gtk::Box, path_px: i32) -> i32 {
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

fn anchored_undo_end(pane: &EditorPane, undo_px: i32, redo_px: i32) -> i32 {
    let host = pane.header_row.width();
    if host <= 1 {
        return undo_px.saturating_add(redo_px);
    }
    let origin = super::md_split::md_split_editor_x(0.0, host) + super::FILE_CHROME_END_PAD;
    let x = origin.saturating_sub(pane.header_row.margin_start());
    x.saturating_add(undo_px).saturating_add(redo_px)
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

fn refill(chrome: &Chrome, inline: usize) {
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

struct CaretFacts {
    selected: bool,
    fenced: bool,
    on_row: bool,
}

fn caret_facts(view: &sourceview5::View) -> CaretFacts {
    let buf = view.buffer();
    let selected = buf
        .selection_bounds()
        .is_some_and(|(start, end)| start.offset() != end.offset());
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let byte = super::bytes_for_chars(&full, buf.cursor_position().max(0));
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

fn helper_view(pane: &EditorPane) -> sourceview5::View {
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

fn helper_markdown(pane: &EditorPane) -> bool {
    let rel = helper_rel(pane);
    rel.as_deref()
        .is_some_and(crate::markdown::syntax::is_markdown_path)
}

fn helper_rel(pane: &EditorPane) -> Option<std::path::PathBuf> {
    if pane.compare_showing() {
        let right = pane.compare_focus_right.get();
        pane.compare_bar_rel(right)
    } else {
        let held = pane.current_rel.borrow();
        held.clone()
    }
}

fn prepare_edit(view: &sourceview5::View) -> bool {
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
    super::apply_source_mark(&view, kind);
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
    let start = super::bytes_for_chars(&full, char_start);
    let end = super::bytes_for_chars(&full, char_end);
    if start == end {
        let text = match kind {
            crate::markdown::lists::PrefixKind::Bullet => crate::markdown::insert::bullet(),
            crate::markdown::lists::PrefixKind::Numbered => crate::markdown::insert::numbered(),
            crate::markdown::lists::PrefixKind::Task => crate::markdown::insert::task(),
        };
        super::apply_source_insert(&view, text);
        return;
    }
    let edit = crate::markdown::lists::prefix_lines(&full, start, end, kind);
    if !edit.changed {
        return;
    }
    super::edit_source_span(&view, &full, edit.start, edit.end, &edit.insert, edit.caret);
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
    super::apply_source_insert(&view, &text);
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
    let alt = selection_text(&view);
    super::present_picture_dialog(&view, &root, &from, alt);
}

fn apply_link(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) {
        return;
    }
    if !helper_markdown(pane) {
        return;
    }
    let from = helper_rel(pane);
    let buf = view.buffer();
    let selected = selection_text(&view);
    if let Some(selected) = selected {
        let trimmed = selected.trim();
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("http://") || lower.starts_with("https://") {
            super::insert_user_text(&view, &crate::markdown::links::web_link(trimmed, trimmed));
            return;
        }
        let root = {
            let held = pane.md_workdir.borrow();
            held.clone()
        };
        if let (Some(root), Some(from_path)) = (root.as_deref(), from.as_deref()) {
            let target = Path::new(trimmed);
            if let Some(rel) = crate::markdown::links::repo_link(root, from_path, target) {
                if !crate::markdown::links::leaves_repository(root, from_path, &rel) {
                    let name = target
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("link");
                    super::insert_user_text(
                        &view,
                        &crate::markdown::links::markdown_link(name, &rel),
                    );
                    return;
                }
            }
        }
    }
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let entries = super::md_index::entries_from_markdown(&full);
    let offset = buf.cursor_position().max(0);
    let iter = buf.iter_at_offset(offset);
    let line = u32::try_from(iter.line().saturating_add(1)).unwrap_or(1);
    let chosen = entries
        .iter()
        .rev()
        .find(|entry| entry.line <= line)
        .cloned();
    let Some(entry) = chosen else {
        return;
    };
    let pairs: Vec<(u32, &str)> = entries
        .iter()
        .map(|item| (item.line, item.text.as_str()))
        .collect();
    let Some(slug) = crate::markdown::links::slug_for_heading(&pairs, entry.line) else {
        return;
    };
    let label = super::selection_label(&buf).unwrap_or(entry.text);
    super::insert_user_text(&view, &crate::markdown::links::in_file_link(&label, &slug));
}

fn selection_text(view: &sourceview5::View) -> Option<String> {
    let buf = view.buffer();
    let (start, end) = buf.selection_bounds()?;
    if start.offset() == end.offset() {
        return None;
    }
    Some(buf.text(&start, &end, true).to_string())
}
