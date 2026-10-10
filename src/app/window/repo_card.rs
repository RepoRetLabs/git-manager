//! Shared repository card for Repository Center and Repository Management.
//!
//! Field order is the logo, the title, the kind row, About, then the actions.
//! The kind row is one centred group: a matching spacer, the kind text, then the archive-icon slot.
//! Name, Owner, and Private are not on this card.
//!
//! Layout numbers live here. At the default 1120px window both panels show the
//! same content width. Repository Management still narrows when the window is
//! under 1112px (`floor(width × 0.27)` drops below the 300px sidebar maximum).

use adw::prelude::*;
use gtk::glib::prelude::ObjectExt;
use gtk::prelude::{AdjustmentExt, IsA, WidgetExt};

/// Outer width of the Center preview and of Repository Management at the default window.
pub(crate) const REPO_CARD_PANEL_WIDTH: i32 = 300;
/// Padding around the card content. Both panels use this, on every side.
pub(crate) const REPO_CARD_PADDING: i32 = 12;
/// Pane-rule border on the Repository Management sidebar. The Center column leaves the same pixel.
pub(crate) const REPO_CARD_BORDER_PX: i32 = 1;
/// Card content at the default size. `300 − 12 − 12 − 1`.
pub(crate) const REPO_CARD_CONTENT_WIDTH: i32 =
    REPO_CARD_PANEL_WIDTH - REPO_CARD_PADDING * 2 - REPO_CARD_BORDER_PX;
/// Card emblem. Smaller than the 128px account mark so the card fits the column.
pub(crate) const REPO_CARD_LOGO_PX: i32 = 96;
/// Fixed row heights. The same slots stay in every state.
pub(crate) const REPO_CARD_TITLE_PX: i32 = 18;
pub(crate) const REPO_CARD_KIND_PX: i32 = 24;
pub(crate) const REPO_CARD_ABOUT_HEADER_PX: i32 = 24;
pub(crate) const REPO_CARD_ACTION_PX: i32 = 34;
pub(crate) const REPO_CARD_FOOTER_PX: i32 = 34;
/// Gap between the card rows, inside About, and between the action and the footer.
pub(crate) const REPO_CARD_ROW_GAP_PX: i32 = 8;
/// Left inset on the main button so the checking spinner stays clear of the text.
pub(crate) const REPO_CARD_PRIMARY_PAD_START_PX: i32 = 28;
/// Right inset when Open and ▾ sit beside the main button.
pub(crate) const REPO_CARD_PRIMARY_PAD_SPLIT_END_PX: i32 = 8;
/// ▾ width. It matches the action row so the icon stays square.
pub(crate) const REPO_CARD_MORE_PX: i32 = REPO_CARD_ACTION_PX;
/// Open width. With the ▾ it leaves the main button at least 120px on the narrowest card.
pub(crate) const REPO_CARD_OPEN_PX: i32 = 61;
/// Main-button width when Open and ▾ sit beside it.
pub(crate) const REPO_CARD_PRIMARY_SPLIT_PX: i32 =
    REPO_CARD_CONTENT_WIDTH - REPO_CARD_OPEN_PX - REPO_CARD_MORE_PX;
/// Narrowest main button. The sidebar minimum, minus the border, padding, Open, and ▾.
pub(crate) const REPO_CARD_PRIMARY_NARROW_MIN_PX: i32 = 120;
/// Card content when the sidebar is at its minimum (`240 − 1 − 12 − 12`).
pub(crate) const REPO_CARD_NARROW_CONTENT_PX: i32 =
    240 - REPO_CARD_BORDER_PX - REPO_CARD_PADDING * 2;

/// Card height apart from the About frame: the other slots, six gaps, and the padding.
const REPO_CARD_NON_ABOUT_PX: i32 = REPO_CARD_LOGO_PX
    + REPO_CARD_TITLE_PX
    + REPO_CARD_KIND_PX
    + REPO_CARD_ABOUT_HEADER_PX
    + REPO_CARD_ACTION_PX
    + REPO_CARD_FOOTER_PX
    + REPO_CARD_ROW_GAP_PX * 6
    + REPO_CARD_PADDING * 2;
/// About frame. It fills the shell that remains after the rest of the card.
pub(crate) const REPO_CARD_ABOUT_HEIGHT: i32 =
    super::library_picker::GITHUB_CATALOG_SHELL_HEIGHT - REPO_CARD_NON_ABOUT_PX;

/// Logo, title, kind, About header, About frame, one action, footer.
pub(crate) const REPO_CARD_SLOT_HEIGHTS: [i32; 7] = [
    REPO_CARD_LOGO_PX,
    REPO_CARD_TITLE_PX,
    REPO_CARD_KIND_PX,
    REPO_CARD_ABOUT_HEADER_PX,
    REPO_CARD_ABOUT_HEIGHT,
    REPO_CARD_ACTION_PX,
    REPO_CARD_FOOTER_PX,
];

const fn sum_i32(values: &[i32]) -> i32 {
    let mut sum = 0;
    let mut index = 0;
    while index < values.len() {
        sum += values[index];
        index += 1;
    }
    sum
}

/// Slots, four root gaps, the About header-to-frame gap, the action-to-footer gap, and padding.
pub(crate) const REPO_CARD_HEIGHT_PX: i32 = sum_i32(&REPO_CARD_SLOT_HEIGHTS)
    + REPO_CARD_ROW_GAP_PX * 4
    + REPO_CARD_ROW_GAP_PX
    + REPO_CARD_ROW_GAP_PX
    + REPO_CARD_PADDING * 2;

const _: () = assert!(
    REPO_CARD_PRIMARY_SPLIT_PX + REPO_CARD_OPEN_PX + REPO_CARD_MORE_PX == REPO_CARD_CONTENT_WIDTH
);
/// The checking spinner needs more room on the left than the split row keeps on the right.
const _: () = assert!(REPO_CARD_PRIMARY_PAD_START_PX > REPO_CARD_PRIMARY_PAD_SPLIT_END_PX);
const _: () = assert!(REPO_CARD_PRIMARY_SPLIT_PX == 180);
const _: () = assert!(
    REPO_CARD_PRIMARY_NARROW_MIN_PX + REPO_CARD_OPEN_PX + REPO_CARD_MORE_PX
        == REPO_CARD_NARROW_CONTENT_PX
);
const _: () = assert!(REPO_CARD_CONTENT_WIDTH == 275);
const _: () = assert!(REPO_CARD_NON_ABOUT_PX == 302);
const _: () = assert!(REPO_CARD_ABOUT_HEIGHT == 148);
const _: () = assert!(REPO_CARD_PANEL_WIDTH - REPO_CARD_BORDER_PX - REPO_CARD_PADDING * 2 == 275);
const _: () = assert!(REPO_CARD_ACTION_PX == 34);
const _: () = assert!(REPO_CARD_LOGO_PX == 96);
const _: () = assert!(REPO_CARD_HEIGHT_PX == super::library_picker::GITHUB_CATALOG_SHELL_HEIGHT);

/// Which panel is placing the page. The padding is the same. Only the Center
/// leaves the pane-rule pixel, because that border is already inside the sidebar.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) enum RepoCardSlot {
    Management,
    Center,
}

/// Sidebar width `AdwOverlaySplitView` uses for this window, in px.
///
/// The split truncates `width × 0.27` toward zero, then clamps to 240..=300.
/// The sidebar reaches 300px at a 1112px window. Narrower windows shrink it.
#[cfg(test)]
#[must_use]
pub(crate) fn repo_sidebar_px(window_width: i32) -> i32 {
    let raw = f64::from(window_width) * super::sidebar::SIDEBAR_FRACTION;
    let px = raw.clamp(super::sidebar::SIDEBAR_MIN, super::sidebar::SIDEBAR_MAX);
    px as i32
}

/// Repository Management content width for a window of `window_width` pixels.
///
/// Subtracts the pane-rule border and the shared padding. This is 275 at the
/// default 1120px window and smaller below 1112px. It never exceeds
/// [`REPO_CARD_CONTENT_WIDTH`].
#[cfg(test)]
#[must_use]
pub(crate) fn repo_management_content_width(window_width: i32) -> i32 {
    repo_sidebar_px(window_width)
        .saturating_sub(REPO_CARD_BORDER_PX)
        .saturating_sub(REPO_CARD_PADDING.saturating_mul(2))
}

/// Inset the card page by [`REPO_CARD_PADDING`]. The Center also leaves the border pixel.
pub(crate) fn place_repo_card_page(page: &impl IsA<gtk::Widget>, slot: RepoCardSlot) {
    let page = page.upcast_ref::<gtk::Widget>();
    let end = match slot {
        RepoCardSlot::Management => REPO_CARD_PADDING,
        RepoCardSlot::Center => REPO_CARD_PADDING + REPO_CARD_BORDER_PX,
    };
    page.set_margin_top(REPO_CARD_PADDING);
    page.set_margin_bottom(REPO_CARD_PADDING);
    page.set_margin_start(REPO_CARD_PADDING);
    page.set_margin_end(end);
    page.set_hexpand(true);
    page.set_halign(gtk::Align::Fill);
}

/// About stays at its content height. Long text is clipped. The bar stays hidden.
pub(crate) fn lock_about_frame(frame: &gtk::ScrolledWindow) {
    // `Never` makes the frame grow to the text. `Automatic` keeps the max height.
    frame.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    frame.set_overlay_scrolling(true);
    frame.set_propagate_natural_height(false);
    frame.set_vexpand(false);
    let vbar = frame.vscrollbar();
    let hbar = frame.hscrollbar();
    vbar.set_visible(false);
    hbar.set_visible(false);
    let vbar_value = vbar.clone();
    frame.vadjustment().connect_value_changed(move |adj| {
        vbar_value.set_visible(false);
        let value = adj.value();
        if value != 0.0 {
            adj.set_value(0.0);
        }
    });
    let hbar_value = hbar.clone();
    frame.hadjustment().connect_value_changed(move |adj| {
        hbar_value.set_visible(false);
        let value = adj.value();
        if value != 0.0 {
            adj.set_value(0.0);
        }
    });
    let vbar_range = vbar.clone();
    frame.vadjustment().connect_changed(move |_adj| {
        vbar_range.set_visible(false);
    });
}

/// Card scroll: no horizontal bar, a vertical bar when needed, and that bar takes layout space.
pub(crate) fn apply_repo_card_scroll(scroll: &gtk::ScrolledWindow) {
    scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
    // Overlay only. At the default font the card fits, so the bar stays hidden.
    scroll.set_overlay_scrolling(true);
    scroll.set_propagate_natural_width(false);
}

use super::archive_freshness;
use super::library_picker::{repo_icon_logo_button, repo_icon_logo_row, repo_icon_overflow};
use crate::identity::APP_ICON_SYMBOLIC;

/// Widgets both doors share. Each door fills [`Self::actions`].
#[derive(Clone)]
pub(crate) struct RepoCard {
    pub root: gtk::Box,
    pub title: gtk::Label,
    pub kind: gtk::Label,
    pub archive: archive_freshness::ArchiveStateButton,
    pub actions: gtk::Box,
    pub logo: gtk::Image,
    pub logo_button: gtk::Button,
    pub icon_menu: gtk::MenuButton,
}

/// A row that keeps its height when its child is hidden.
fn fixed_slot(height: i32) -> gtk::Box {
    let slot = gtk::Box::new(gtk::Orientation::Vertical, 0);
    slot.set_height_request(height);
    slot.set_vexpand(false);
    slot.set_hexpand(true);
    slot.set_valign(gtk::Align::Start);
    // `height_request` is a minimum. Clip a label that still paints past the row.
    slot.set_overflow(gtk::Overflow::Hidden);
    slot.add_css_class("repo-card-slot");
    slot
}

/// One card. `about` is the About block (`build_github_about_editor` root).
pub(crate) fn build_repo_card(about: &impl IsA<gtk::Widget>) -> RepoCard {
    let logo = gtk::Image::from_icon_name(APP_ICON_SYMBOLIC);
    logo.set_pixel_size(REPO_CARD_LOGO_PX);
    logo.add_css_class("change-github-account-logo");
    logo.set_halign(gtk::Align::Center);
    logo.update_property(&[gtk::accessible::Property::Label("Git Manager")]);
    let logo_button = repo_icon_logo_button(&logo);
    let icon_menu = repo_icon_overflow();
    let title = gtk::Label::builder()
        .halign(gtk::Align::Center)
        .hexpand(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    title.update_property(&[gtk::accessible::Property::Label("Repository")]);
    let kind = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .hexpand(false)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["dim-label"])
        .build();
    kind.update_property(&[gtk::accessible::Property::Label("Repository kind")]);
    let archive = archive_freshness::archive_state_button();
    let kind_balance = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    kind_balance.set_size_request(
        archive_freshness::ARCHIVE_ICON_SLOT_PX,
        archive_freshness::ARCHIVE_ICON_SLOT_PX,
    );
    kind_balance.set_can_target(false);
    let kind_group = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    kind_group.set_halign(gtk::Align::Center);
    kind_group.set_hexpand(true);
    kind_group.append(&kind_balance);
    kind_group.append(&kind);
    kind_group.append(&archive.slot);
    let kind_row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    kind_row.set_hexpand(true);
    kind_row.append(&kind_group);
    bind_archive_slot(&kind, &archive.slot, &kind_balance);
    let actions = gtk::Box::new(gtk::Orientation::Vertical, REPO_CARD_ROW_GAP_PX);
    actions.add_css_class("repo-card-actions");
    actions.set_halign(gtk::Align::Fill);
    actions.set_hexpand(true);
    actions.set_valign(gtk::Align::Start);
    actions.set_vexpand(false);
    let logo_slot = fixed_slot(REPO_CARD_LOGO_PX);
    logo_slot.append(&repo_icon_logo_row(&logo_button, &icon_menu));
    let title_slot = fixed_slot(REPO_CARD_TITLE_PX);
    title_slot.append(&title);
    let kind_slot = fixed_slot(REPO_CARD_KIND_PX);
    kind_slot.append(&kind_row);
    let root = gtk::Box::new(gtk::Orientation::Vertical, REPO_CARD_ROW_GAP_PX);
    root.set_halign(gtk::Align::Fill);
    root.set_hexpand(true);
    root.set_vexpand(false);
    root.add_css_class("repo-card");
    root.append(&logo_slot);
    root.append(&title_slot);
    root.append(&kind_slot);
    root.append(about);
    root.append(&actions);
    RepoCard {
        root,
        title,
        kind,
        archive,
        actions,
        logo,
        logo_button,
        icon_menu,
    }
}

/// The icon slot and its matching spacer hide only when the kind text is empty.
fn bind_archive_slot(kind: &gtk::Label, slot: &gtk::Overlay, balance: &gtk::Box) {
    let slot_label = slot.clone();
    let balance_label = balance.clone();
    kind.connect_notify_local(Some("label"), move |kind, _| {
        sync_archive_slot(kind, &slot_label, &balance_label);
    });
    let slot_visible = slot.clone();
    let balance_visible = balance.clone();
    kind.connect_notify_local(Some("visible"), move |kind, _| {
        sync_archive_slot(kind, &slot_visible, &balance_visible);
    });
    sync_archive_slot(kind, slot, balance);
}

fn sync_archive_slot(kind: &gtk::Label, slot: &gtk::Overlay, balance: &gtk::Box) {
    let show = kind.is_visible() && !kind.text().is_empty();
    slot.set_visible(show);
    balance.set_visible(show);
}
