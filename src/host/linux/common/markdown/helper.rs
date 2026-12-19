//! Editor-header helper for the markdown source view.
//!
//! One group is centered in the free space after the path and the controls
//! that stay on screen. In Viewer + Editor that space is the Editor column,
//! not the Preview plus Editor width. Compare reparents that same group onto
//! the focused editor. Buttons call the markdown edits. No second mark, list,
//! link, or picture string builder lives here.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use gtk::glib::clone;
use gtk::prelude::*;

use crate::editor::EditorPane;
use crate::host::linux::common::markdown::split::MdViewMode;

/// One header slot. A grayed button still uses a slot.
pub(crate) const HELPER_SLOT_PX: i32 = 34;
/// Matches `FILE_CHROME_END_PAD` and `UNDO_SLOT` on the editor header.
const SPLIT_CHROME_PAD: i32 = 8;
const SPLIT_UNDO_SLOT: i32 = 38;
/// Preview | Split | Editor open width. The compact slot is 54px and grows
/// to this width toward the path. The pill reserves it before the hover.
/// `data/theme-selector.css` (`.md-mode-sizer.md-mode-expanded`).
const MODE_SLOT_OPEN_PX: i32 = 102;
pub(crate) const HELPER_BUTTONS: usize = 5;
const TABLE_GRID: usize = 5;
pub(crate) const CODE_MENU_MAX_HEIGHT: i32 = 200;

const CODE_BLOCK_TEMPLATES: &[(&str, &str)] = &[
    ("Plain", ""),
    ("text", "text"),
    ("markdown", "markdown"),
    ("bash", "bash"),
    ("python", "python"),
    ("rust", "rust"),
    ("json", "json"),
    ("yaml", "yaml"),
    ("toml", "toml"),
    ("html", "html"),
    ("css", "css"),
    ("javascript", "javascript"),
    ("sql", "sql"),
    ("c", "c"),
    ("cpp", "cpp"),
];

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
    font_menu: gtk::Popover,
    font_rows: Vec<gtk::Button>,
    pub(crate) code_menu: gtk::Popover,
    code_rows: Vec<gtk::Button>,
    list_menu: gtk::Popover,
    list_rows: Vec<gtk::Button>,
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
    /// Editor or Split is on screen. The pill stays hidden until the column is real.
    pub(crate) wanted: Rc<Cell<bool>>,
    /// Last ready Editor column, and how many times that same column repeated.
    pub(crate) column_prev: Rc<Cell<Option<(i32, i32)>>>,
    pub(crate) column_hits: Rc<Cell<u8>>,
    /// Editor half after two matching layout samples. `None` keeps Undo and the pill unmapped.
    pub(crate) settled_column: Rc<Cell<Option<(i32, i32)>>>,
    /// Undo and Redo should be on screen once the editor half has settled.
    pub(crate) undo_show: Rc<Cell<bool>>,
    /// Header room tick is running. Cleared when the room repeats or the helper hides.
    room_tick: Rc<Cell<bool>>,
    /// Last room the header tick measured. `i32::MIN` means none yet.
    seen_room: Rc<Cell<i32>>,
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
    // header (or the window) to stay wide enough for every helper button.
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
        .autohide(false)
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
        ("format-text-group-symbolic", "Text"),
        ("view-list-group-symbolic", "List"),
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
    let (font_menu, font_rows, code_menu, code_rows) = build_font_menu(
        &[
            ("format-text-italic-symbolic", "Italic"),
            ("format-text-bold-symbolic", "Bold"),
            ("format-text-strikethrough-symbolic", "Strikethrough"),
            ("format-text-inlinecode-symbolic", "Inline code"),
        ],
        ("format-text-codeblock-symbolic", "Code block"),
    );
    font_menu.set_parent(&buttons[0]);
    let (list_menu, list_rows) = icon_menu(&[
        ("view-list-bullet-round-symbolic", "Bullet list"),
        ("view-list-ordered-symbolic", "Numbered list"),
        ("view-list-checklist-symbolic", "Task list"),
    ]);
    list_menu.set_parent(&buttons[1]);
    let (table_pop, cells) = table_grid();
    table_pop.set_parent(&buttons[2]);
    let (picture_menu, picture_blank, picture_browse) = picture_dropdown();
    picture_menu.set_parent(&buttons[3]);
    let (link_menu, link_blank, link_helper_row) = link_dropdown();
    link_menu.set_parent(&buttons[4]);
    let chrome = Chrome {
        group,
        center,
        inline,
        overflow,
        more,
        buttons,
        cells,
        font_menu,
        font_rows,
        code_menu,
        code_rows,
        list_menu,
        list_rows,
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
        wanted: Rc::new(Cell::new(false)),
        column_prev: Rc::new(Cell::new(None)),
        column_hits: Rc::new(Cell::new(0)),
        settled_column: Rc::new(Cell::new(None)),
        undo_show: Rc::new(Cell::new(false)),
        room_tick: Rc::new(Cell::new(false)),
        seen_room: Rc::new(Cell::new(i32::MIN)),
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

fn build_font_menu(
    rows: &[(&str, &str)],
    submenu: (&str, &str),
) -> (
    gtk::Popover,
    Vec<gtk::Button>,
    gtk::Popover,
    Vec<gtk::Button>,
) {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.add_css_class("md-link-menu");
    let mut buttons = Vec::with_capacity(rows.len() + 1);
    for (icon, label) in rows {
        let button = menu_icon_row(icon, label);
        box_.append(&button);
        buttons.push(button);
    }
    let code_btn = menu_submenu_row(submenu.0, submenu.1);
    box_.append(&code_btn);
    buttons.push(code_btn);

    let code_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    code_box.add_css_class("md-link-menu");
    let mut code_rows = Vec::with_capacity(CODE_BLOCK_TEMPLATES.len());
    for (label, _) in CODE_BLOCK_TEMPLATES {
        let row = menu_row(label);
        row.set_tooltip_text(Some(label));
        row.update_property(&[gtk::accessible::Property::Label((*label).into())]);
        code_box.append(&row);
        code_rows.push(row);
    }
    let code_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .max_content_height(CODE_MENU_MAX_HEIGHT)
        .child(&code_box)
        .build();
    let code_menu = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .position(gtk::PositionType::Right)
        .child(&code_scroll)
        .css_classes(["md-helper-menu"])
        .build();
    code_menu.set_parent(&box_);

    let menu = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .child(&box_)
        .css_classes(["md-helper-menu"])
        .build();
    (menu, buttons, code_menu, code_rows)
}

fn icon_menu(rows: &[(&str, &str)]) -> (gtk::Popover, Vec<gtk::Button>) {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.add_css_class("md-link-menu");
    let mut buttons = Vec::with_capacity(rows.len());
    for (icon, label) in rows {
        let button = menu_icon_row(icon, label);
        box_.append(&button);
        buttons.push(button);
    }
    let menu = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .child(&box_)
        .css_classes(["md-helper-menu"])
        .build();
    (menu, buttons)
}

fn menu_icon_row(icon: &str, label: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    text.set_hexpand(true);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&image);
    row.append(&text);
    let button = gtk::Button::builder()
        .child(&row)
        .has_frame(false)
        .tooltip_text(label)
        .css_classes(["flat"])
        .build();
    button.set_hexpand(true);
    button.set_halign(gtk::Align::Fill);
    button.set_focus_on_click(false);
    button.update_property(&[gtk::accessible::Property::Label(label.into())]);
    button
}

fn menu_submenu_row(icon: &str, label: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let text = gtk::Label::new(Some(label));
    text.set_halign(gtk::Align::Start);
    text.set_hexpand(true);
    let arrow = gtk::Image::from_icon_name("pan-end-symbolic");
    arrow.set_pixel_size(16);
    arrow.set_halign(gtk::Align::End);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.append(&image);
    row.append(&text);
    row.append(&arrow);
    let button = gtk::Button::builder()
        .child(&row)
        .has_frame(false)
        .tooltip_text(label)
        .css_classes(["flat"])
        .build();
    button.set_hexpand(true);
    button.set_halign(gtk::Align::Fill);
    button.set_focus_on_click(false);
    button.update_property(&[gtk::accessible::Property::Label(label.into())]);
    button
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
                .has_frame(false)
                .focus_on_click(false)
                .build();
            cell.set_size_request(18, 18);
            grid.attach(&cell, column as i32, row as i32, 1, 1);
            cells.push(cell);
        }
    }
    let pop = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .child(&grid)
        .css_classes(["md-helper-menu"])
        .build();
    (pop, cells)
}

pub(crate) fn bind(pane: &EditorPane) {
    let chrome = &pane.md_helper;
    let text = chrome.buttons[0].clone();
    let list = chrome.buttons[1].clone();
    let table = chrome.buttons[2].clone();
    let picture = chrome.buttons[3].clone();
    let link = chrome.buttons[4].clone();
    let font_menu = chrome.font_menu.clone();
    let list_menu = chrome.list_menu.clone();
    let link_menu = chrome.link_menu.clone();
    let picture_menu = chrome.picture_menu.clone();
    let table_pop = chrome.table_pop.clone();
    let header = &pane.header_row;
    parent_menu_on_header(&font_menu, header);
    parent_menu_on_header(&list_menu, header);
    parent_menu_on_header(&table_pop, header);
    parent_menu_on_header(&picture_menu, header);
    parent_menu_on_header(&link_menu, header);
    wire_hover_menu(pane, &text, &font_menu);
    wire_hover_menu(pane, &list, &list_menu);
    wire_hover_menu(pane, &table, &table_pop);
    wire_hover_menu(pane, &picture, &picture_menu);
    wire_hover_menu(pane, &link, &link_menu);
    wire_more_popover(pane);
    wire_outside_dismiss(pane);
    wire_code_submenu(pane);
    let more = chrome.more.clone();
    let code_menu = chrome.code_menu.clone();
    let italic = chrome.font_rows[0].clone();
    let bold = chrome.font_rows[1].clone();
    let strike = chrome.font_rows[2].clone();
    let inline_code = chrome.font_rows[3].clone();
    let bullet = chrome.list_rows[0].clone();
    let numbered = chrome.list_rows[1].clone();
    let task = chrome.list_rows[2].clone();
    italic.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        font_menu,
        #[strong]
        code_menu,
        #[strong]
        more,
        move |_| {
            code_menu.popdown();
            font_menu.popdown();
            more.popdown();
            apply_mark(&pane, crate::markdown::marks::MarkKind::Italic);
        }
    ));
    bold.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        font_menu,
        #[strong]
        code_menu,
        #[strong]
        more,
        move |_| {
            code_menu.popdown();
            font_menu.popdown();
            more.popdown();
            apply_mark(&pane, crate::markdown::marks::MarkKind::Bold);
        }
    ));
    strike.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        font_menu,
        #[strong]
        code_menu,
        #[strong]
        more,
        move |_| {
            code_menu.popdown();
            font_menu.popdown();
            more.popdown();
            apply_wrap(&pane, "~~", "~~");
        }
    ));
    inline_code.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        font_menu,
        #[strong]
        code_menu,
        #[strong]
        more,
        move |_| {
            code_menu.popdown();
            font_menu.popdown();
            more.popdown();
            apply_wrap(&pane, "`", "`");
        }
    ));
    bullet.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        list_menu,
        #[strong]
        more,
        move |_| {
            list_menu.popdown();
            more.popdown();
            apply_list(&pane, crate::markdown::lists::PrefixKind::Bullet);
        }
    ));
    numbered.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        list_menu,
        #[strong]
        more,
        move |_| {
            list_menu.popdown();
            more.popdown();
            apply_list(&pane, crate::markdown::lists::PrefixKind::Numbered);
        }
    ));
    task.connect_clicked(clone!(
        #[strong]
        pane,
        #[strong]
        list_menu,
        #[strong]
        more,
        move |_| {
            list_menu.popdown();
            more.popdown();
            apply_list(&pane, crate::markdown::lists::PrefixKind::Task);
        }
    ));
    wire_table_cells(pane);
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
    sync(pane);
}

/// Sample the helper room until it repeats, then stop. Width and map handlers
/// call [`fit`], which arms this again.
fn arm_header_room_watch(pane: &EditorPane) {
    if pane.md_helper.room_tick.get() {
        return;
    }
    pane.md_helper.room_tick.set(true);
    let pane_room = pane.clone();
    pane.header_row.add_tick_callback(move |header, _| {
        if !pane_room.md_helper.group.is_visible() {
            pane_room.md_helper.room_tick.set(false);
            pane_room.md_helper.seen_room.set(i32::MIN);
            return gtk::glib::ControlFlow::Break;
        }
        if !pill_on_header(&pane_room) {
            let width = pane_room.md_helper.center.width();
            if width <= 1 {
                return gtk::glib::ControlFlow::Continue;
            }
            let room = width
                .saturating_sub(pane_room.md_helper.group.margin_start())
                .saturating_sub(pane_room.md_helper.group.margin_end());
            if pane_room.md_helper.seen_room.replace(room) == room {
                pane_room.md_helper.room_tick.set(false);
                return gtk::glib::ControlFlow::Break;
            }
            apply_helper_room(&pane_room, room);
            header.queue_allocate();
            return gtk::glib::ControlFlow::Continue;
        }
        let Some(room) = helper_room(&pane_room) else {
            return gtk::glib::ControlFlow::Continue;
        };
        if pane_room.md_helper.seen_room.replace(room) == room {
            pane_room.md_helper.room_tick.set(false);
            return gtk::glib::ControlFlow::Break;
        }
        if sync_helper_collapse(&pane_room) {
            header.queue_allocate();
        }
        gtk::glib::ControlFlow::Continue
    });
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
    pane.md_helper.wanted.set(show);
    pane.md_helper.group.set_visible(show);
    pane.md_helper.center.set_visible(show);
    pane.md_helper.center.set_hexpand(show);
    if show {
        place(pane);
        pane.sync_path_cap();
        pane.md_helper.fitted.set(-1);
        pane.md_helper.centered.set(-1);
        pane.md_helper.map_px.set(-1);
        let _ = sync_helper_collapse(pane);
        fit(pane);
        pane.sync_path_cap();
        let _ = sync_helper_collapse(pane);
        fit(pane);
    } else {
        close_all_helper_popovers(&pane.md_helper);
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
    unsafe {
        pane.header_row
            .set_data("gm-md-split-half", pane.split_half_visible());
    }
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
    arm_header_room_watch(pane);
    // Split places the pill from the Editor column during header allocate.
    // Margins on the spacer would slide the mode buttons and are not the center.
    if pill_on_header(pane) {
        if pane.md_helper.center.margin_start() != 0 {
            pane.md_helper.center.set_margin_start(0);
        }
        if pane.md_helper.center.margin_end() != 0 {
            pane.md_helper.center.set_margin_end(0);
        }
        let _ = sync_helper_collapse(pane);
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
        shown_px(&pane.undo, crate::editor::UNDO_SLOT)
    } else {
        0
    };
    let redo_px = if on_header {
        shown_px(&pane.redo, crate::editor::UNDO_SLOT)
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
    let allowed =
        crate::editor::index_header_shown(pane.md_mode.is_visible(), pane.markdown_editor_shown());
    if !allowed {
        return 0;
    }
    let gutter = crate::host::linux::common::markdown::index::index_gutter_progress(
        pane.index_kind.get(),
        pane.index_tools_progress.get(),
        pane.index_hide_progress.get(),
    );
    if !crate::host::linux::common::markdown::index::index_column_visible(gutter) {
        return 0;
    }
    let raw = crate::slide::span_row_fill_x(
        gutter,
        crate::host::linux::common::markdown::index::INDEX_WIDTH,
    )
    .round() as i32;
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

/// Split column for the pill. A column as wide as the header is the pre-split
/// allocation, not the editor half.
#[must_use]
pub(crate) fn split_pill_column(header_w: i32, column_x: i32, column_w: i32) -> Option<(i32, i32)> {
    if column_w <= 1 || header_w <= 1 {
        return None;
    }
    if column_w >= header_w.saturating_sub(1) {
        return None;
    }
    Some((column_x, column_w))
}

/// Two equal ready samples settle the column. A new sample clears the count.
/// `settled` is true on the second match, so the first width never places the pill.
#[must_use]
pub(crate) fn note_column_sample(
    prev: Option<(i32, i32)>,
    hits: u8,
    sample: Option<(i32, i32)>,
) -> (Option<(i32, i32)>, u8, bool) {
    let Some(next) = sample else {
        return (None, 0, false);
    };
    if Some(next) == prev {
        let hits = hits.saturating_add(1);
        (Some(next), hits, hits >= 1)
    } else {
        (Some(next), 0, false)
    }
}

/// No free width hides the pill. It does not move buttons into More.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub(crate) fn pill_hides_on_room(room: i32) -> bool {
    room <= 0
}

/// Overlay children must not be given a 0 side. A 0-wide box minus its
/// margins is the negative allocation GTK warns about.
#[must_use]
pub(crate) fn overlay_size(width: i32, height: i32) -> (i32, i32) {
    (width.max(1), height.max(1))
}

/// Undo, Redo, and the helper inside one settled editor half.
/// `hidden` leaves all three unmapped. The pill is centered in the span
/// after Redo and before the mode cluster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SplitChrome {
    pub undo_x: i32,
    pub redo_x: i32,
    pub pill_x: i32,
    /// The editor half is missing. Undo, Redo, and the pill stay unmapped.
    pub hidden: bool,
    /// The span after Redo holds the pill. Buttons stay in the row either way.
    pub pill_ok: bool,
}

#[must_use]
pub(crate) fn split_chrome_place(
    column: Option<(i32, i32)>,
    pill_w: i32,
    mode_left: Option<i32>,
    pad: i32,
    undo_slot: i32,
) -> SplitChrome {
    let Some((left, width)) = column else {
        return SplitChrome {
            undo_x: 0,
            redo_x: 0,
            pill_x: 0,
            hidden: true,
            pill_ok: false,
        };
    };
    let undo_x = left.saturating_add(pad.max(0));
    let redo_x = undo_x.saturating_add(undo_slot.max(0));
    let span_left = redo_x.saturating_add(undo_slot.max(0));
    let mut span_right = left.saturating_add(width);
    if let Some(mode) = mode_left {
        if mode > span_left {
            span_right = span_right.min(mode);
        }
    }
    let room = span_right.saturating_sub(span_left);
    let pill_w = pill_w.max(1);
    if room < 1 {
        return SplitChrome {
            undo_x,
            redo_x,
            pill_x: span_left,
            hidden: false,
            pill_ok: false,
        };
    }
    let pill_x = if room >= pill_w {
        span_left + (room - pill_w) / 2
    } else {
        span_left
    };
    SplitChrome {
        undo_x,
        redo_x,
        pill_x,
        hidden: false,
        pill_ok: true,
    }
}

/// The Editor column is wide enough to place the pill. Split rejects a wrap
/// that still fills the header.
#[must_use]
pub(crate) fn helper_column_ready(
    split: bool,
    header_w: i32,
    measured: Option<(i32, i32)>,
) -> bool {
    match measured {
        Some((x, w)) if w > 1 => {
            if split {
                split_pill_column(header_w, x, w).is_some()
            } else {
                true
            }
        }
        _ => false,
    }
}

/// Rectangle for the helper overlay. `hidden` is a zero box: the header center
/// is not a placement. `kept` is unchanged when this frame has no new column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct PillPlace {
    pub kept: Option<(i32, i32)>,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub hidden: bool,
}

#[must_use]
pub(crate) fn pill_overlay_place(
    header_w: i32,
    header_h: i32,
    pill_w: i32,
    pill_h: i32,
    split: bool,
    measured: Option<(i32, i32)>,
    kept: Option<(i32, i32)>,
) -> PillPlace {
    let accepted = measured.filter(|(x, w)| helper_column_ready(split, header_w, Some((*x, *w))));
    let column = accepted.or(if split { kept } else { None });
    let Some((column_x, column_w)) = column else {
        return PillPlace {
            kept,
            x: 0,
            y: 0,
            w: 0,
            h: 0,
            hidden: true,
        };
    };
    let w = pill_w.max(1);
    let h = pill_h.max(1);
    let x = centered_pill_x(column_x, column_w, w);
    let y = ((header_h - h) / 2).max(0);
    PillPlace {
        kept: if split {
            Some((column_x, column_w))
        } else {
            kept
        },
        x,
        y,
        w,
        h,
        hidden: false,
    }
}

/// A helper menu may map only after every other helper menu has unmapped.
#[must_use]
pub(crate) fn helper_popup_ready(other_visible: bool) -> bool {
    !other_visible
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
    let origin = column_x + crate::editor::FILE_CHROME_END_PAD;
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
    let (column_x, column_w) = if pane.split_half_visible() {
        pane.md_helper
            .settled_column
            .get()
            .or_else(|| editor_column_against(&pane.view_wrap_host, &pane.header_row, &pane.stack))
            .or_else(|| {
                let head_w = pane.header_row.width();
                let root_w = pane.stack.width();
                let host_w = if root_w > 1 {
                    root_w
                } else if head_w > 1 {
                    head_w
                        .saturating_add(pane.header_row.margin_start())
                        .saturating_add(pane.header_row.margin_end())
                } else {
                    return None;
                };
                let (local_x, width) = crate::editor::split_editor_rect(
                    host_w,
                    0.0,
                    false,
                    SPLIT_CHROME_PAD + SPLIT_UNDO_SLOT * 2,
                )?;
                Some((
                    local_x.saturating_sub(pane.header_row.margin_start()),
                    width,
                ))
            })?
    } else {
        editor_column_against(&pane.view_wrap_host, &pane.header_row, &pane.stack).or_else(
            || {
                let w = pane.header_row.width();
                if w > 1 {
                    Some((0, w))
                } else {
                    let root_w = pane.stack.width();
                    if root_w > 1 {
                        Some((
                            0,
                            root_w
                                .saturating_sub(pane.header_row.margin_start())
                                .saturating_sub(pane.header_row.margin_end())
                                .max(0),
                        ))
                    } else {
                        None
                    }
                }
            },
        )?
    };
    if column_w <= 1 {
        return None;
    }
    let center = column_x + column_w / 2;
    let mut left_limit = column_x;
    if pane.split_half_visible() {
        left_limit = left_limit.max(
            column_x
                .saturating_add(SPLIT_CHROME_PAD)
                .saturating_add(SPLIT_UNDO_SLOT * 2),
        );
    }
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
    if !pane.split_half_visible() {
        for widget in [
            pane.nav_back.upcast_ref::<gtk::Widget>(),
            pane.nav_forward.upcast_ref::<gtk::Widget>(),
            pane.index_btn.upcast_ref::<gtk::Widget>(),
            pane.save.upcast_ref::<gtk::Widget>(),
            pane.path_slot.upcast_ref::<gtk::Widget>(),
        ] {
            if let Some(end) = edge_end(widget, &pane.header_row) {
                left_limit = left_limit.max(end);
            }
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
        } else {
            let versions_w = if pane.versions_sizer.is_visible() {
                slot_px(&pane.versions_sizer, 38)
            } else {
                0
            };
            let reserved = column_x
                .saturating_add(column_w)
                .saturating_sub(versions_w)
                .saturating_sub(MODE_SLOT_OPEN_PX);
            if reserved < right_limit {
                right_limit = reserved;
            }
        }
    }
    for widget in [
        pane.gitignore.sizer.upcast_ref::<gtk::Widget>(),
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
    close_helper_menus(chrome);
    for (index, button) in chrome.buttons.iter().enumerate() {
        button.unparent();
        if index < inline {
            chrome.inline.append(button);
        } else {
            chrome.overflow.append(button);
        }
        button.set_visible(true);
    }
    let more_on = inline < chrome.buttons.len();
    if !more_on {
        chrome.more.popdown();
        sync_more_toggle(&chrome.more, false);
    }
    chrome.more.set_visible(more_on);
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
    let byte = crate::editor::bytes_for_chars(&full, buf.cursor_position().max(0));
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
        let on = if index == 2 {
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
    crate::editor::apply_source_mark(&view, kind);
}

fn apply_wrap(pane: &EditorPane, open: &str, close: &str) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    let buf = view.buffer();
    let (mut start, mut end) = buf.selection_bounds().unwrap_or_else(|| {
        let caret = buf.iter_at_offset(buf.cursor_position().max(0));
        (caret.clone(), caret)
    });
    let selected = buf.text(&start, &end, true).to_string();
    let wrapped = selected.starts_with(open)
        && selected.ends_with(close)
        && selected.len() >= open.len() + close.len();
    let insert = if wrapped {
        selected[open.len()..selected.len() - close.len()].to_string()
    } else {
        format!("{open}{selected}{close}")
    };
    buf.begin_user_action();
    if start.offset() != end.offset() {
        buf.delete(&mut start, &mut end);
    }
    buf.insert(&mut start, &insert);
    buf.end_user_action();
}

fn apply_code_block(pane: &EditorPane, lang: &str) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    let buf = view.buffer();
    let (mut start, mut end) = buf.selection_bounds().unwrap_or_else(|| {
        let caret = buf.iter_at_offset(buf.cursor_position().max(0));
        (caret.clone(), caret)
    });
    let selected = buf.text(&start, &end, true).to_string();
    let body = selected.trim_matches('\n');
    let tag = lang.trim();
    let insert = format!("```{tag}\n{body}\n```\n");
    buf.begin_user_action();
    if start.offset() != end.offset() {
        buf.delete(&mut start, &mut end);
    }
    let open_chars = 3 + tag.chars().count() + 1;
    let ins_char = start.offset();
    buf.insert(&mut start, &insert);
    let caret_at = ins_char + i32::try_from(open_chars + body.chars().count()).unwrap_or(0);
    let caret_iter = buf.iter_at_offset(caret_at);
    buf.place_cursor(&caret_iter);
    buf.end_user_action();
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
    let start = crate::editor::bytes_for_chars(&full, char_start);
    let end = crate::editor::bytes_for_chars(&full, char_end);
    if start == end {
        let text = match kind {
            crate::markdown::lists::PrefixKind::Bullet => crate::markdown::insert::bullet(),
            crate::markdown::lists::PrefixKind::Numbered => crate::markdown::insert::numbered(),
            crate::markdown::lists::PrefixKind::Task => crate::markdown::insert::task(),
        };
        crate::editor::apply_source_insert(&view, text);
        return;
    }
    let edit = crate::markdown::lists::prefix_lines(&full, start, end, kind);
    if !edit.changed {
        return;
    }
    crate::editor::edit_source_span(&view, &full, edit.start, edit.end, &edit.insert, edit.caret);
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
    crate::editor::apply_source_insert(&view, &text);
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
    let alt = crate::host::linux::common::markdown::link_panel::selection_text(&view);
    crate::editor::present_picture_dialog(&view, &root, &from, alt);
}

fn picture_dropdown() -> (gtk::Popover, gtk::Button, gtk::Button) {
    let blank = menu_row("Insert Blank");
    let browse = menu_row("Browse");
    let rows = gtk::Box::new(gtk::Orientation::Vertical, 0);
    rows.add_css_class("md-link-menu");
    rows.append(&blank);
    rows.append(&browse);
    let menu = gtk::Popover::builder()
        .autohide(false)
        .has_arrow(false)
        .child(&rows)
        .css_classes(["md-helper-menu"])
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
    crate::editor::insert_user_text(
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
        .autohide(false)
        .has_arrow(false)
        .child(&rows)
        .css_classes(["md-helper-menu"])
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
            crate::host::linux::common::markdown::link_panel::present_link_helper(&pane);
        }
    ));
}

/// Popup attempts while a previous Wayland grab is still current.
const HELPER_POPUP_FRAMES: u8 = 5;

fn helper_menus(chrome: &Chrome) -> [&gtk::Popover; HELPER_BUTTONS] {
    [
        &chrome.font_menu,
        &chrome.list_menu,
        &chrome.table_pop,
        &chrome.picture_menu,
        &chrome.link_menu,
    ]
}

fn sync_more_toggle(more: &gtk::MenuButton, active: bool) {
    if let Some(toggle) = more.first_child().and_downcast::<gtk::ToggleButton>() {
        if toggle.is_active() != active {
            toggle.set_active(active);
        }
    }
}

fn close_helper_menus(chrome: &Chrome) {
    if chrome.code_menu.is_visible() {
        chrome.code_menu.popdown();
    }
    for menu in helper_menus(chrome) {
        if menu.is_visible() {
            menu.popdown();
        }
    }
}

fn close_all_helper_popovers(chrome: &Chrome) {
    close_helper_menus(chrome);
    if chrome.more.popover().is_some_and(|pop| pop.is_visible()) {
        chrome.more.popdown();
    }
    sync_more_toggle(&chrome.more, false);
}

fn any_helper_popover_visible(chrome: &Chrome) -> bool {
    chrome.code_menu.is_visible()
        || helper_menus(chrome).iter().any(|menu| menu.is_visible())
        || chrome.more.popover().is_some_and(|pop| pop.is_visible())
}

/// Apply the Markdown Map (`Ctrl+M`) leave delay (`OVERLAY_HIDE`) before
/// hiding a helper dropdown after the cursor leaves it.
fn schedule_helper_leave(pane: &EditorPane, menu: &gtk::Popover) {
    let generation = bump_hover_generation(pane);
    let menu = menu.clone();
    let code_menu = pane.md_helper.code_menu.clone();
    let is_font = menu == pane.md_helper.font_menu;
    let tick_pane = pane.clone();
    let delay = crate::host::linux::common::markdown::index::OVERLAY_HIDE;
    gtk::glib::timeout_add_local_once(delay, move || {
        if hover_generation(&tick_pane) != generation {
            return;
        }
        if is_font && code_menu.is_visible() {
            code_menu.popdown();
        }
        menu.popdown();
    });
}

fn show_code_submenu(pane: &EditorPane) {
    let chrome = &pane.md_helper;
    if !chrome.font_menu.is_visible() {
        return;
    }
    let Some(code_btn) = chrome.font_rows.get(4) else {
        return;
    };
    if !code_btn.is_sensitive() || !code_btn.is_mapped() {
        return;
    }
    let Some(parent) = chrome.code_menu.parent() else {
        return;
    };
    let Some(bounds) = code_btn.compute_bounds(&parent) else {
        return;
    };
    let rect = gtk::gdk::Rectangle::new(
        bounds.x().round() as i32,
        bounds.y().round() as i32,
        bounds.width().round().max(1.0) as i32,
        bounds.height().round().max(1.0) as i32,
    );
    chrome.code_menu.set_pointing_to(Some(&rect));
    chrome.code_menu.set_offset(2, 0);
    if !chrome.code_menu.is_visible() {
        chrome.code_menu.popup();
    }
}

fn wire_code_submenu(pane: &EditorPane) {
    let chrome = &pane.md_helper;
    let code_menu = chrome.code_menu.clone();
    let font_menu = chrome.font_menu.clone();
    let more = chrome.more.clone();

    for row in chrome.font_rows.iter().take(4) {
        let motion = gtk::EventControllerMotion::new();
        let pane_enter = pane.clone();
        let sub = code_menu.clone();
        motion.connect_enter(move |_, _, _| {
            let generation = bump_hover_generation(&pane_enter);
            if !sub.is_visible() {
                return;
            }
            let tick_pane = pane_enter.clone();
            let sub_hide = sub.clone();
            let delay = crate::host::linux::common::markdown::index::OVERLAY_HIDE;
            gtk::glib::timeout_add_local_once(delay, move || {
                if hover_generation(&tick_pane) == generation && sub_hide.is_visible() {
                    sub_hide.popdown();
                }
            });
        });
        row.add_controller(motion);
    }

    if let Some(code_btn) = chrome.font_rows.get(4) {
        let motion = gtk::EventControllerMotion::new();
        let pane_enter = pane.clone();
        motion.connect_enter(move |_, _, _| {
            let _ = bump_hover_generation(&pane_enter);
            show_code_submenu(&pane_enter);
        });
        let pane_leave = pane.clone();
        let font_leave = font_menu.clone();
        motion.connect_leave(move |_| {
            schedule_helper_leave(&pane_leave, &font_leave);
        });
        code_btn.add_controller(motion);

        let pane_click = pane.clone();
        code_btn.connect_clicked(move |_| {
            let _ = bump_hover_generation(&pane_click);
            show_code_submenu(&pane_click);
        });
    }

    let sub_motion = gtk::EventControllerMotion::new();
    let pane_sub_enter = pane.clone();
    sub_motion.connect_enter(move |_, _, _| {
        let _ = bump_hover_generation(&pane_sub_enter);
    });
    let pane_sub_leave = pane.clone();
    let font_sub_leave = font_menu.clone();
    sub_motion.connect_leave(move |_| {
        schedule_helper_leave(&pane_sub_leave, &font_sub_leave);
    });
    code_menu.add_controller(sub_motion);

    let sub_close = code_menu.clone();
    font_menu.connect_closed(move |_| {
        if sub_close.is_visible() {
            sub_close.popdown();
        }
    });
    let sub_unmap = code_menu.clone();
    font_menu.connect_unmap(move |_| {
        if sub_unmap.is_visible() {
            sub_unmap.popdown();
        }
    });

    for (row, &(_, lang)) in chrome.code_rows.iter().zip(CODE_BLOCK_TEMPLATES.iter()) {
        row.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            code_menu,
            #[strong]
            font_menu,
            #[strong]
            more,
            move |_| {
                code_menu.popdown();
                font_menu.popdown();
                more.popdown();
                sync_more_toggle(&more, false);
                apply_code_block(&pane, lang);
            }
        ));
    }
}

fn wire_hover_menu(pane: &EditorPane, button: &gtk::Button, menu: &gtk::Popover) {
    let motion = gtk::EventControllerMotion::new();
    let button_enter = button.clone();
    let menu_enter = menu.clone();
    let pane_enter = pane.clone();
    motion.connect_enter(move |_, _, _| {
        show_helper_menu(&pane_enter, &button_enter, &menu_enter);
    });
    let menu_leave = menu.clone();
    let pane_leave = pane.clone();
    motion.connect_leave(move |_| {
        schedule_helper_leave(&pane_leave, &menu_leave);
    });
    button.add_controller(motion);

    let pop_motion = gtk::EventControllerMotion::new();
    let pane_pop_enter = pane.clone();
    pop_motion.connect_enter(move |_, _, _| {
        let _ = bump_hover_generation(&pane_pop_enter);
    });
    let pane_pop_leave = pane.clone();
    let menu_pop_leave = menu.clone();
    pop_motion.connect_leave(move |_| {
        schedule_helper_leave(&pane_pop_leave, &menu_pop_leave);
    });
    menu.add_controller(pop_motion);

    let menu_click = menu.clone();
    let pane_click = pane.clone();
    button.connect_clicked(move |button| {
        show_helper_menu(&pane_click, button, &menu_click);
    });
}

fn close_overflow_menus(pane: &EditorPane) {
    let overflow = pane.md_helper.overflow.upcast_ref::<gtk::Widget>();
    for menu in helper_menus(&pane.md_helper) {
        if menu.parent().as_ref() == Some(overflow) {
            if menu.is_visible() {
                let _ = bump_hover_generation(pane);
                menu.popdown();
            }
            parent_menu_on_header(menu, &pane.header_row);
        }
    }
}

fn wire_more_popover(pane: &EditorPane) {
    let Some(more_pop) = pane.md_helper.more.popover() else {
        return;
    };
    let pane_map = pane.clone();
    more_pop.connect_map(move |_| {
        let _ = bump_hover_generation(&pane_map);
        close_helper_menus(&pane_map.md_helper);
        sync_more_toggle(&pane_map.md_helper.more, true);
    });
    let pane_closed = pane.clone();
    more_pop.connect_closed(move |_| {
        close_overflow_menus(&pane_closed);
        sync_more_toggle(&pane_closed.md_helper.more, false);
    });
    let pane_unmap = pane.clone();
    more_pop.connect_unmap(move |_| {
        close_overflow_menus(&pane_unmap);
        sync_more_toggle(&pane_unmap.md_helper.more, false);
    });
}

fn wire_outside_dismiss(pane: &EditorPane) {
    let click = gtk::GestureClick::new();
    click.set_button(0);
    click.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pane_click = pane.clone();
    click.connect_pressed(move |gesture, _, x, y| {
        let chrome = &pane_click.md_helper;
        if !any_helper_popover_visible(chrome) {
            return;
        }
        let Some(origin) = gesture.widget() else {
            return;
        };
        if let Some(ev_surface) = gesture.current_event().and_then(|ev| ev.surface()) {
            let win_surface = origin.native().and_then(|native| native.surface());
            if win_surface.as_ref() != Some(&ev_surface) {
                return;
            }
        }
        if let Some(picked) = origin.pick(x, y, gtk::PickFlags::DEFAULT) {
            let group = chrome.group.upcast_ref::<gtk::Widget>();
            if &picked == group || picked.is_ancestor(group) {
                return;
            }
            for pop in helper_menus(chrome) {
                let w = pop.upcast_ref::<gtk::Widget>();
                if &picked == w || picked.is_ancestor(w) {
                    return;
                }
            }
            let code_w = chrome.code_menu.upcast_ref::<gtk::Widget>();
            if &picked == code_w || picked.is_ancestor(code_w) {
                return;
            }
            if let Some(more_pop) = chrome.more.popover() {
                let w = more_pop.upcast_ref::<gtk::Widget>();
                if &picked == w || picked.is_ancestor(w) {
                    return;
                }
            }
        }
        let _ = bump_hover_generation(&pane_click);
        close_all_helper_popovers(chrome);
    });
    pane.stack.add_controller(click);

    let key = gtk::EventControllerKey::new();
    key.set_propagation_phase(gtk::PropagationPhase::Capture);
    let pane_key = pane.clone();
    key.connect_key_pressed(move |_, keyval, _, _| {
        if keyval == gtk::gdk::Key::Escape && any_helper_popover_visible(&pane_key.md_helper) {
            let _ = bump_hover_generation(&pane_key);
            close_all_helper_popovers(&pane_key.md_helper);
        }
        gtk::glib::Propagation::Proceed
    });
    pane.stack.add_controller(key);
}

fn parent_menu_on_host(menu: &gtk::Popover, host: &gtk::Widget) {
    if menu.parent().as_ref() == Some(host) {
        return;
    }
    if menu.is_visible() {
        menu.popdown();
    }
    menu.unparent();
    menu.set_parent(host);
}

fn parent_menu_on_header(menu: &gtk::Popover, header: &gtk::Overlay) {
    parent_menu_on_host(menu, header.upcast_ref());
}

fn point_menu_at(pane: &EditorPane, button: &gtk::Button, menu: &gtk::Popover) -> bool {
    let in_overflow =
        button.parent().as_ref() == Some(pane.md_helper.overflow.upcast_ref::<gtk::Widget>());
    let host: &gtk::Widget = if in_overflow {
        pane.md_helper.overflow.upcast_ref()
    } else {
        pane.header_row.upcast_ref()
    };
    parent_menu_on_host(menu, host);
    let Some(bounds) = button.compute_bounds(host) else {
        return false;
    };
    let width = bounds.width().round().max(1.0) as i32;
    let x = bounds.x().round() as i32;
    let nudge = anchor_nudge(button, host, x, width);
    let rect = gtk::gdk::Rectangle::new(
        x + nudge,
        bounds.y().round() as i32,
        width,
        bounds.height().round().max(1.0) as i32,
    );
    menu.set_pointing_to(Some(&rect));
    // The rect steps off the neighbor slot. Offset keeps the menu on this button.
    menu.set_offset(-nudge, 0);
    true
}

/// Neighbor slots sit closer than 48px, which is the hover test's center slop.
/// Move the anchor just clear of the nearer neighbor. Equal gaps prefer the
/// right, away from the button the pointer just left.
fn anchor_nudge(button: &gtk::Button, parent: &gtk::Widget, x: i32, width: i32) -> i32 {
    const SLOP: i32 = 48;
    let center = x + width / 2;
    let Some(row) = button.parent() else {
        return 0;
    };
    let mut nudge = 0i32;
    let mut child = row.first_child();
    while let Some(node) = child {
        if let Some(other) = node.downcast_ref::<gtk::Button>() {
            if other != button {
                if let Some(bounds) = other.compute_bounds(parent) {
                    let other_center =
                        bounds.x().round() as i32 + bounds.width().round() as i32 / 2;
                    let gap = center - other_center;
                    let distance = gap.abs();
                    if distance > 0 && distance < SLOP {
                        let need = SLOP - distance;
                        let dir = if gap > 0 { 1 } else { -1 };
                        if need > nudge.abs() || (need == nudge.abs() && dir > 0) {
                            nudge = dir * need;
                        }
                    }
                }
            }
        }
        child = node.next_sibling();
    }
    nudge
}

fn popup_helper_menu(pane: &EditorPane, button: &gtk::Button, menu: &gtk::Popover) {
    if !button.is_sensitive()
        || !button.is_mapped()
        || !button.is_drawable()
        || button.width() < 1
        || button.height() < 1
        || menu.is_visible()
    {
        return;
    }
    let in_overflow =
        button.parent().as_ref() == Some(pane.md_helper.overflow.upcast_ref::<gtk::Widget>());
    if !in_overflow
        && pane
            .md_helper
            .more
            .popover()
            .is_some_and(|pop| pop.is_visible())
    {
        pane.md_helper.more.popdown();
        sync_more_toggle(&pane.md_helper.more, false);
    }
    if !point_menu_at(pane, button, menu) {
        return;
    }
    menu.popup();
}

fn hover_generation(pane: &EditorPane) -> u32 {
    unsafe {
        pane.header_row
            .data::<Cell<u32>>("gm-md-hover-gen")
            .map(|cell| cell.as_ref().get())
            .unwrap_or(0)
    }
}

fn bump_hover_generation(pane: &EditorPane) -> u32 {
    unsafe {
        if pane
            .header_row
            .data::<Cell<u32>>("gm-md-hover-gen")
            .is_none()
        {
            pane.header_row.set_data("gm-md-hover-gen", Cell::new(0u32));
        }
        let cell = pane
            .header_row
            .data::<Cell<u32>>("gm-md-hover-gen")
            .expect("hover generation");
        let next = cell.as_ref().get().wrapping_add(1);
        cell.as_ref().set(next);
        next
    }
}

/// Map this menu on the following frames. A newer hover bumps the generation
/// and the old retry stops. One frame is not enough while the previous grab
/// is still current.
fn defer_helper_popup(
    pane: &EditorPane,
    button: &gtk::Button,
    menu: &gtk::Popover,
    generation: u32,
    frames: u8,
) {
    let pane = pane.clone();
    let button = button.clone();
    let menu = menu.clone();
    let tries = Rc::new(Cell::new(0u8));
    let tick_host = pane.header_row.clone();
    tick_host.add_tick_callback(move |_, _| {
        if hover_generation(&pane) != generation {
            return gtk::glib::ControlFlow::Break;
        }
        if menu.is_visible() {
            return gtk::glib::ControlFlow::Break;
        }
        let attempt = tries.get().saturating_add(1);
        tries.set(attempt);
        popup_helper_menu(&pane, &button, &menu);
        if menu.is_visible() || attempt >= frames {
            gtk::glib::ControlFlow::Break
        } else {
            gtk::glib::ControlFlow::Continue
        }
    });
}

fn show_helper_menu(pane: &EditorPane, button: &gtk::Button, menu: &gtk::Popover) {
    if !button.is_sensitive() || !button.is_mapped() {
        return;
    }
    let chrome = &pane.md_helper;
    let in_overflow = button.parent().as_ref() == Some(chrome.overflow.upcast_ref::<gtk::Widget>());
    let mut blocker = false;
    if menu != &chrome.font_menu && chrome.code_menu.is_visible() {
        chrome.code_menu.popdown();
        blocker = true;
    }
    for other in helper_menus(chrome) {
        if other != menu && other.is_visible() {
            other.popdown();
            blocker = true;
        }
    }
    if !in_overflow && chrome.more.popover().is_some_and(|pop| pop.is_visible()) {
        blocker = true;
    }
    if menu == &chrome.table_pop {
        clear_table_hot(&chrome.cells);
    }
    let host: &gtk::Widget = if in_overflow {
        chrome.overflow.upcast_ref()
    } else {
        pane.header_row.upcast_ref()
    };
    parent_menu_on_host(menu, host);
    let generation = bump_hover_generation(pane);
    if menu.is_visible() {
        return;
    }
    let frames = HELPER_POPUP_FRAMES.saturating_add(u8::from(!helper_popup_ready(blocker)));
    defer_helper_popup(pane, button, menu, generation, frames);
}

fn insert_blank_link(pane: &EditorPane) {
    let view = helper_view(pane);
    if !prepare_edit(&view) || !helper_markdown(pane) || caret_facts(&view).fenced {
        return;
    }
    crate::editor::insert_user_text(
        &view,
        &crate::markdown::links::markdown_link("link", "path"),
    );
}
