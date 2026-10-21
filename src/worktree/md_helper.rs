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

/// `(x, width)` of the column the helper centers in, in header coordinates.
///
/// `preview_width` is the Preview column. The Editor column is the header
/// minus that width. Zero is Editor-only: the one column is the header.
#[must_use]
pub(super) fn helper_editor_span(header_width: i32, preview_width: i32) -> (i32, i32) {
    let header_width = header_width.max(0);
    let preview = preview_width.clamp(0, header_width);
    let editor_w = header_width.saturating_sub(preview);
    (preview, editor_w)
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
    link_menu: gtk::Popover,
    link_blank: gtk::Button,
    link_helper_row: gtk::Button,
    picture_menu: gtk::Popover,
    picture_blank: gtk::Button,
    picture_browse: gtk::Button,
    link_panel: Rc<RefCell<Option<gtk::Popover>>>,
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
    let (link_menu, link_blank, link_helper_row) = link_dropdown();
    link_menu.set_parent(&buttons[7]);
    let (picture_menu, picture_blank, picture_browse) = picture_dropdown();
    picture_menu.set_parent(&buttons[6]);
    Chrome {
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
    let (push, end_pad, gap) = center_in_free(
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
        && center.margin_end() == end_pad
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

/// `(push, end pad, gap)` — margins of the free region, and the width inside it.
/// In Split the region is the Editor column, not the full header.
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
) -> (i32, i32, i32) {
    let (col_x, col_w) = editor_column_span(pane, width, on_header);
    let col_right = col_x.saturating_add(col_w);
    let leading = leading_px(parent, center, &pane.path_slot, path_px);
    let mut left = leading.max(col_x);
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
    let natural_right = right;
    right = right.min(col_right);
    left = left.min(right);
    let push = (left - leading).max(0);
    let end_pad = natural_right.saturating_sub(right);
    let gap = right.saturating_sub(left);
    (push, end_pad, gap)
}

/// Editor column in header coordinates. Not Split: the header is that one column.
fn editor_column_span(pane: &EditorPane, header_width: i32, on_header: bool) -> (i32, i32) {
    let (x, w) = helper_editor_span(
        header_width,
        preview_column_px(pane, header_width, on_header),
    );
    if !on_header || !pane.split_half_visible() {
        return (x, w);
    }
    let Some(bounds) = pane.view_wrap_host.compute_bounds(&pane.file_header) else {
        return (x, w);
    };
    let alloc_w = bounds.width().round() as i32;
    if alloc_w > 1 {
        (x, w.min(alloc_w))
    } else {
        (x, w)
    }
}

/// Preview column width. Split uses the editor widget's x, or the map gutter
/// plus one half of the document that remains. Editor-only is zero.
fn preview_column_px(pane: &EditorPane, header_width: i32, on_header: bool) -> i32 {
    if !on_header || !pane.split_half_visible() {
        return 0;
    }
    let header_width = header_width.max(0);
    let gutter = map_gutter_px(pane).clamp(0, header_width);
    let doc = header_width.saturating_sub(gutter);
    let fallback = gutter
        .saturating_add(super::md_split::md_split_half_width(doc))
        .min(header_width);
    let Some(bounds) = pane.view_wrap_host.compute_bounds(&pane.file_header) else {
        return fallback;
    };
    let x = bounds.x().round() as i32;
    let w = bounds.width().round() as i32;
    let right = x.saturating_add(w);
    let slack = header_width
        .saturating_sub(right)
        .max(right.saturating_sub(header_width));
    // Bounds count only when they are the editor half in header coordinates.
    if w > 1 && x > gutter && slack <= 8 {
        return x.clamp(gutter, header_width);
    }
    fallback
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
    super::insert_user_text(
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
            present_link_helper(&pane);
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
    super::insert_user_text(
        &view,
        &crate::markdown::links::markdown_link("link", "path"),
    );
}

fn present_link_helper(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    let open = pane.md_helper.link_panel.borrow().clone();
    if let Some(open) = open {
        open.popdown();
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
    let entries = Rc::new(RefCell::new(Vec::<super::md_index::IndexEntry>::new()));
    list.connect_row_activated(clone!(
        #[strong]
        entries,
        #[strong]
        display,
        #[strong]
        address,
        #[strong]
        list_host,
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
            list_host.set_visible(false);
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
        move |_| {
            let show = !list_host.is_visible();
            if show {
                let buf = view_map.buffer();
                let full = buf
                    .text(&buf.start_iter(), &buf.end_iter(), true)
                    .to_string();
                let found = super::md_index::entries_from_markdown(&full);
                refill_link_headings(&list, &empty, &scrolled, &found);
                *entries.borrow_mut() = found;
            }
            list_host.set_visible(show);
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
    let choosing = Rc::new(Cell::new(false));
    let slot = pane.md_helper.link_panel.clone();
    let choosing_closed = choosing.clone();
    panel.connect_closed(move |panel| {
        if choosing_closed.get() {
            return;
        }
        let current = slot.borrow_mut().take();
        let same = current.as_ref().is_some_and(|open| open == panel);
        if !same {
            *slot.borrow_mut() = current;
        }
        panel.unparent();
    });
    bind_link_handle(&view, handle.upcast_ref(), &panel);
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
            if commit_link_panel(&pane, &view, &display, &address) {
                panel.popdown();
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
        choosing,
        move |_| {
            let root = {
                let held = pane.md_workdir.borrow();
                held.clone()
            };
            let from = helper_rel(&pane);
            let (Some(root), Some(from)) = (root, from) else {
                return;
            };
            present_link_file(&view, &root, &from, &address, &panel, &choosing);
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
    entries: &[super::md_index::IndexEntry],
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

fn present_link_file(
    view: &sourceview5::View,
    root: &Path,
    from: &Path,
    address: &gtk::Entry,
    panel: &gtk::Popover,
    choosing: &Rc<Cell<bool>>,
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
    let choosing = choosing.clone();
    choosing.set(true);
    dialog.open(Some(&window), gtk::gio::Cancellable::NONE, move |result| {
        choosing.set(false);
        if let Ok(file) = result {
            if let Some(path) = file.path() {
                fill_link_file(&address, &root, &from, &path);
            }
        }
        if panel.parent().is_some() && !panel.is_visible() {
            place_link_panel(&view, &panel);
            panel.popup();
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
                panel_keys.popdown();
                return gtk::glib::Propagation::Stop;
            }
            let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
            let enter = key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter;
            if ctrl && enter {
                if commit_link_panel(&pane, &view, &display, &address) {
                    panel_keys.popdown();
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
    super::insert_user_text(view, &text);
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

fn bind_link_handle(view: &sourceview5::View, handle: &gtk::Widget, panel: &gtk::Popover) {
    let drag = gtk::GestureDrag::new();
    drag.set_button(gtk::gdk::BUTTON_PRIMARY);
    let last = Rc::new(Cell::new((0.0_f64, 0.0_f64)));
    let view_begin = view.clone();
    let handle_begin = handle.clone();
    drag.connect_drag_begin(clone!(
        #[strong]
        last,
        #[weak]
        view_begin,
        #[weak]
        handle_begin,
        move |gesture, _, _| {
            if let Some(point) = pointer_in_view(&view_begin, &handle_begin, gesture) {
                last.set(point);
            }
            let _ = gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    ));
    let view_drag = view.clone();
    let handle_drag = handle.clone();
    let panel_drag = panel.clone();
    drag.connect_drag_update(clone!(
        #[strong]
        last,
        #[weak]
        panel_drag,
        #[weak]
        view_drag,
        #[weak]
        handle_drag,
        move |gesture, _, _| {
            let Some((px, py)) = pointer_in_view(&view_drag, &handle_drag, gesture) else {
                return;
            };
            let (lx, ly) = last.get();
            let (cx, cy) = caret_widget_point(&view_drag);
            super::place_drop_caret(&view_drag, cx + (px - lx), cy + (py - ly));
            last.set((px, py));
            place_link_panel(&view_drag, &panel_drag);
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

fn selection_text(view: &sourceview5::View) -> Option<String> {
    let buf = view.buffer();
    let (start, end) = buf.selection_bounds()?;
    if start.offset() == end.offset() {
        return None;
    }
    Some(buf.text(&start, &end, true).to_string())
}
