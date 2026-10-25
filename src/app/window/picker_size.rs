//! Picker geometry tests.
//!
//! On Linux the card-height checks can be repeated under another family.
//! Point `FONTCONFIG_FILE` at `tests/fonts/noto.conf` or `tests/fonts/dejavu.conf`.
//! Do not set that variable from Rust.
//!
//! ```text
//! FONTCONFIG_FILE=$PWD/tests/fonts/noto.conf xvfb-run -a cargo test picker_size
//! FONTCONFIG_FILE=$PWD/tests/fonts/dejavu.conf xvfb-run -a cargo test picker_size
//! FONTCONFIG_FILE=$PWD/tests/fonts/noto.conf xvfb-run -a cargo test clone_and_open
//! FONTCONFIG_FILE=$PWD/tests/fonts/dejavu.conf xvfb-run -a cargo test clone_and_open
//! ```
#![cfg(test)]
use std::cell::Cell;
use std::rc::Rc;

use super::repo_card::{REPO_CARD_CONTENT_WIDTH, REPO_CARD_PADDING, REPO_CARD_PANEL_WIDTH};
use super::*;
use crate::git::{ConflictFile, SidebarMode, StatusEntry, StatusKind, StatusSide};

fn source_has_ident(src: &str, name: &str) -> bool {
    src.match_indices(name).any(|(at, _)| {
        let bytes = src.as_bytes();
        let before_ok = at == 0 || {
            let byte = bytes[at - 1];
            !byte.is_ascii_alphanumeric() && byte != b'_'
        };
        let end = at + name.len();
        let after_ok = end >= bytes.len() || {
            let byte = bytes[end];
            !byte.is_ascii_alphanumeric() && byte != b'_'
        };
        before_ok && after_ok
    })
}

#[test]
fn open_repository_button_label_is_name_or_prompt() {
    assert_eq!(open_repository_button_label(None), "Open Repository");
    assert_eq!(
        open_repository_button_label(Some(std::path::Path::new("/home/stubb/code/git-manager"))),
        "git-manager"
    );
    assert_eq!(
        open_repository_button_label(Some(std::path::Path::new("git-manager"))),
        "git-manager"
    );
}

#[test]
fn picker_height_cap_prefers_room_when_tighter_than_90() {
    assert_eq!(picker_height_cap(640, 50), 574);
}

#[test]
fn picker_height_cap_small_window_room_wins() {
    assert_eq!(picker_height_cap(400, 50), 334);
}

#[test]
fn picker_height_cap_prefers_90_when_room_is_larger() {
    assert_eq!(picker_height_cap(1000, 50), 900);
}

#[test]
fn picker_height_cap_zero_or_negative_window_is_one() {
    assert_eq!(picker_height_cap(0, 50), 1);
    assert_eq!(picker_height_cap(-10, 50), 1);
}

#[test]
fn picker_alloc_height_hugs_short_content() {
    assert_eq!(picker_alloc_height(100, 500), 100);
}

#[test]
fn picker_alloc_height_caps_tall_content() {
    assert_eq!(picker_alloc_height(800, 500), 500);
}

#[test]
fn archive_center_keeps_the_896_by_512_catalog_budget() {
    assert_eq!(super::archive_center::archive_dialog_size(), (896, 512));
    assert_eq!(GITHUB_CATALOG_SPLIT_WIDTH, 896);
    assert_eq!(GITHUB_CATALOG_DIALOG_HEIGHT, 512);
    assert_eq!(
        GITHUB_CATALOG_DIALOG_HEIGHT - GITHUB_CATALOG_HEADER_PX - GITHUB_CATALOG_BODY_MARGIN_Y,
        GITHUB_CATALOG_SHELL_HEIGHT
    );
    assert_eq!(GITHUB_CATALOG_BODY_MARGIN_TOP, 4);
    assert_eq!(GITHUB_CATALOG_BODY_MARGIN_BOTTOM, 12);
    assert_eq!(
        GITHUB_CATALOG_BODY_MARGIN_TOP + GITHUB_CATALOG_BODY_MARGIN_BOTTOM,
        GITHUB_CATALOG_BODY_MARGIN_Y
    );
    assert_eq!(GITHUB_CATALOG_BODY_MARGIN_Y, 16);
    assert_eq!(GITHUB_CATALOG_SHELL_HEIGHT, 450);
    assert_eq!(REPO_CARD_PANEL_WIDTH, 300);
    assert_eq!(REPO_CARD_PADDING, 12);
    assert_eq!(CATALOG_GUTTER, 12);
    assert_eq!(REPO_CARD_CONTENT_WIDTH, 275);
    assert_eq!(super::repo_card::REPO_CARD_BORDER_PX, 1);
    assert_eq!(super::repo_card::repo_management_content_width(1120), 275);
    assert!(super::repo_card::repo_management_content_width(1111) < REPO_CARD_CONTENT_WIDTH);
    assert!(super::repo_card::repo_management_content_width(1000) <= REPO_CARD_CONTENT_WIDTH);
    assert_eq!(GITHUB_CATALOG_DIALOG_WIDTH, 560);
    assert_eq!(GITHUB_CATALOG_PREVIEW_WIDTH, REPO_CARD_PANEL_WIDTH);
    assert_eq!(GITHUB_CATALOG_SHELL_WIDTH, 872);
    assert_eq!(
        GITHUB_CATALOG_SHELL_WIDTH - CATALOG_GUTTER - REPO_CARD_PANEL_WIDTH,
        GITHUB_CATALOG_DIALOG_WIDTH
    );
    assert_eq!(SIDEBAR_MAX, f64::from(REPO_CARD_PANEL_WIDTH));
    assert_eq!(SIDEBAR_MIN as i32 - REPO_CARD_PADDING * 2, 216);
    let picker = include_str!("library_picker.rs");
    let archives_src = include_str!("archive_center.rs");
    let archives = &archives_src[..archives_src.find("mod tests").expect("archive tests")];
    let auth = include_str!("github_auth.rs");
    let present = picker
        .find("pub(crate) fn present_github_catalog_in")
        .expect("catalog present");
    let present_end = picker[present..]
        .find("pub(crate) fn begin_github_catalog_refresh_progress")
        .expect("after present");
    let present_body = &picker[present..present + present_end];
    assert!(
        present_body.contains("shell.set_width_request(GITHUB_CATALOG_SHELL_WIDTH)"),
        "catalog content sits in an 872px shell"
    );
    assert!(present_body.contains("shell.set_hexpand(false)"));
    assert!(present_body.contains("shell.set_halign(gtk::Align::Center)"));
    assert!(present_body.contains("body.set_margin_start(12)"));
    assert!(present_body.contains("body.set_margin_end(12)"));
    assert!(present_body.contains("body.set_margin_top(GITHUB_CATALOG_BODY_MARGIN_TOP)"));
    assert!(present_body.contains("body.set_margin_bottom(GITHUB_CATALOG_BODY_MARGIN_BOTTOM)"));
    assert!(present_body.contains("GITHUB_CATALOG_REMOTE_HEADING"));
    assert!(present_body.contains("github_split.set_hexpand(false)"));
    assert!(present_body.contains("catalog_split_row"));
    assert!(
        present_body.contains(".presentation_mode(adw::DialogPresentationMode::Floating)"),
        "a new Repository Center dialog stays floating"
    );
    assert!(
        present_body.contains("apply_github_catalog_dialog_size(&dialog)"),
        "fresh and reused dialogs re-apply the locked 896×512 size"
    );
    assert!(present_body.contains("catalog_preview_port"));
    assert!(present_body.contains("catalog_shell_port"));
    assert!(present_body
        .contains("set_size_request(GITHUB_CATALOG_SPLIT_WIDTH, GITHUB_CATALOG_DIALOG_HEIGHT)"));
    let sizing = picker
        .find("pub(crate) fn apply_github_catalog_dialog_size")
        .expect("size helper");
    let sizing_end = picker[sizing..]
        .find("\npub(crate) fn present_github_catalog_in")
        .expect("present after helper");
    let sizing_body = &picker[sizing..sizing + sizing_end];
    assert!(sizing_body.contains("set_content_width(GITHUB_CATALOG_SPLIT_WIDTH)"));
    assert!(sizing_body.contains("set_content_height(GITHUB_CATALOG_DIALOG_HEIGHT)"));
    assert!(sizing_body.contains("set_follows_content_size(false)"));
    assert!(sizing_body.contains("set_presentation_mode(adw::DialogPresentationMode::Floating)"));
    let port = picker
        .find("pub(crate) fn catalog_preview_port")
        .expect("preview port");
    let port_end = picker[port..]
        .find("\nfn catalog_shell_port")
        .expect("shell port after preview");
    let port_body = &picker[port..port + port_end];
    assert!(port_body.contains("propagate_natural_height(false)"));
    assert!(port_body.contains("apply_repo_card_scroll"));
    assert!(port_body.contains("max_content_width(GITHUB_CATALOG_PREVIEW_WIDTH)"));
    assert!(
        port_body.contains("add_css_class(\"repo-card-panel\")"),
        "the details column paints the sidebar panel"
    );
    let scroll_policy = include_str!("repo_card.rs");
    let scroll_fn = scroll_policy
        .find("fn apply_repo_card_scroll")
        .expect("card scroll policy");
    let scroll_body = &scroll_policy[scroll_fn..scroll_fn + 280];
    assert!(scroll_body.contains("PolicyType::Never"));
    assert!(scroll_body.contains("PolicyType::Automatic"));
    assert!(scroll_body.contains("set_overlay_scrolling(true)"));
    assert!(
        present_body.contains("leave_archived_repositories"),
        "Back to Repository Center re-applies 896×512"
    );
    let leave = picker
        .find("fn leave_archived_repositories")
        .expect("leave archives");
    let leave_body = &picker[leave..leave + 900];
    assert!(
        leave_body.contains("apply_github_catalog_dialog_size"),
        "leaving Archived Repositories re-applies 896×512"
    );
    assert!(present_body.contains("reapply_open_catalog_size"));
    assert!(
        include_str!("session_bind.rs").contains("reapply_open_catalog_size"),
        "fullscreen of the main window re-applies 896×512"
    );
    assert!(present_body.contains("catalog_list_port"));
    assert_eq!(
        present_body.matches("catalog_list_port(&").count(),
        1,
        "the catalog column has one scroll"
    );
    let open_at = present_body
        .find("GITHUB_CATALOG_OPEN_HEADING")
        .expect("Open now");
    let remote_at = present_body
        .find("GITHUB_CATALOG_REMOTE_HEADING")
        .expect("On GitHub");
    let local_at = present_body
        .find("GITHUB_CATALOG_LOCAL_HEADING")
        .expect("Local Repositories");
    let footer_at = present_body.find("footer_list").expect("archives footer");
    let port_at = present_body
        .find("catalog_list_port(&")
        .expect("left scroll");
    assert!(
        open_at < remote_at && remote_at < local_at && local_at < footer_at && footer_at < port_at,
        "Open now, On GitHub, Local, then the archives footer share one left scroll"
    );
    let list_port = picker
        .find("pub(crate) fn catalog_list_port")
        .expect("list port");
    let list_port_end = picker[list_port..]
        .find("pub(crate) fn catalog_preview_port")
        .expect("preview after list port");
    let list_port_body = &picker[list_port..list_port + list_port_end];
    assert!(list_port_body.contains("propagate_natural_height(false)"));
    assert!(list_port_body.contains("overlay_scrolling(false)"));
    assert!(list_port_body.contains("max_content_width(GITHUB_CATALOG_DIALOG_WIDTH)"));
    assert!(list_port_body.contains("hscrollbar_policy(gtk::PolicyType::Never)"));
    assert!(picker.contains("let _size = CatalogSizeHold(reload);"));
    assert!(picker.contains("fn lock_preview_row"));
    assert!(picker.contains("preview_button_may_ellipsize"));
    assert!(archives.contains("catalog_list_port"));
    assert!(archives.contains("list_col.set_width_request(GITHUB_CATALOG_DIALOG_WIDTH)"));
    let split = picker
        .find("pub(crate) fn catalog_split_row")
        .expect("split row");
    let split_end = picker[split..]
        .find("pub(crate) fn present_github_catalog_in")
        .expect("present after split");
    let split_body = &picker[split..split + split_end];
    assert!(
        split_body.contains("gutter.set_width_request(CATALOG_GUTTER)"),
        "the mid gutter is 12px"
    );
    assert!(split_body.contains("gtk::Orientation::Horizontal, 0"));
    assert!(split_body.contains("gutter.set_hexpand(false)"));
    let split_fn_end = picker[split..]
        .find("pub(crate) fn catalog_list_port")
        .expect("list port after split");
    let split_fn = &picker[split..split + split_fn_end];
    assert!(
        !split_fn.contains("Separator::new"),
        "the gutter keeps its width without a vertical rule"
    );
    let built = picker
        .find("fn build_github_catalog_preview")
        .expect("preview fn");
    let built_end = picker[built..]
        .find("\npub(crate) fn repaint_github_catalog_if_open")
        .expect("after preview");
    let built_body = &picker[built..built + built_end];
    assert!(
        built_body.contains("build_center_preview_page"),
        "Repository Center details use the shared card page"
    );
    assert!(picker.contains("RepoCardSlot::Center"));
    assert!(!built_body.contains("set_width_request(REPO_CARD_CONTENT_WIDTH)"));
    assert!(!built_body.contains("FRESHNESS_HEIGHT"));
    assert!(!built_body.contains("freshness.set_height_request"));
    assert!(built_body.contains("connect_archive_state_button"));
    assert!(
        !picker.contains("GITHUB_CATALOG_FRESHNESS_HEIGHT"),
        "the separate 18px freshness line is gone"
    );
    let shell = picker
        .find("fn build_center_preview_page")
        .expect("center page");
    let shell_body = &picker[shell..shell + 900];
    assert!(
        shell_body.contains("build_repo_card"),
        "Repository Center preview uses the shared card"
    );
    assert!(
        !built_body.contains("EntryRow") && !shell_body.contains("EntryRow"),
        "Name, Owner, and Private stay off the preview card"
    );
    assert!(!built_body.contains("page.append(&create_fields)"));
    assert!(
        shell_body.contains("mount_repo_panel"),
        "Repository Center mounts the shared panel"
    );
    assert!(shell_body.contains("build_repo_panel_chrome"));
    assert!(shell_body.contains("lock_preview_row"));
    let panel_src = include_str!("../../github/panel.rs");
    assert!(panel_src.contains("\"Local Folder\""));
    assert!(panel_src.contains("\"GitHub\""));
    assert!(!picker.contains("paint_catalog_open_footer"));
    assert!(!picker.contains("catalog_stat_column"));
    assert!(!picker.contains("change-github-about-stats"));
    assert!(archives.contains("build_repo_card"));
    assert!(archives.contains("RepoCardSlot::Center"));
    assert!(archives.contains("page.set_hexpand(false)"));
    assert!(!archives.contains("page.set_hexpand(true)"));
    assert!(!archives.contains("preview.set_width_request"));
    let preparing = auth
        .find(".title(\"Preparing GitHub\")")
        .expect("preparing dialog");
    let preparing_body = &auth[preparing..preparing + 420];
    assert!(
        preparing_body.contains(".presentation_mode(adw::DialogPresentationMode::Floating)"),
        "Preparing GitHub stays floating: {preparing_body}"
    );
    assert!(
        auth.contains("apply_github_catalog_dialog_size"),
        "Preparing GitHub re-applies the locked catalog size"
    );
    let local = picker
        .find("pub(crate) fn paint_github_catalog_local")
        .expect("local card");
    let local_end = picker[local..]
        .find("\npub(crate) fn paint_github_catalog_preview")
        .expect("after local card");
    let local_body = &picker[local..local + local_end];
    assert!(
        local_body.contains("paint_center_selection"),
        "the local card paints through the shared panel: {local_body}"
    );
    assert!(!local_body.contains("pull_push.set_visible"));
    assert!(!local_body.contains("create_push.set_visible"));
}

#[test]
fn catalog_preview_port_uses_the_sidebar_panel() {
    const PICKER: &str = include_str!("library_picker.rs");
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    let port = PICKER
        .find("pub(crate) fn catalog_preview_port")
        .expect("preview port");
    let port_end = PICKER[port..]
        .find("\nfn catalog_shell_port")
        .expect("shell port");
    let port_body = &PICKER[port..port + port_end];
    assert!(port_body.contains("add_css_class(\"repo-card-panel\")"));
    assert!(CSS.contains(
        "scrolledwindow.repo-card-panel { background-color: @sidebar_bg_color; border-radius: 12px; }"
    ));
    let account = CSS
        .find("box.github-account-page {")
        .expect("account page background");
    let panel = CSS
        .find("scrolledwindow.repo-card-panel {")
        .expect("card panel");
    assert!(account < panel, "the panel rule sits with the sidebar fill");
}

#[test]
fn open_took_requires_the_target_repository() {
    let target = std::path::Path::new("/projects/notes");
    let other = std::path::Path::new("/projects/git-manager");
    assert!(open_took(Some(target), target));
    assert!(!open_took(Some(other), target));
    assert!(!open_took(None, target));
    assert!(missing_repo_publish_for_open(Some(target), target));
    assert!(!missing_repo_publish_for_open(Some(other), target));
    assert!(!missing_repo_publish_for_open(None, target));
}

#[test]
fn repo_action_target_prefers_center_selection() {
    let center = std::path::PathBuf::from("/projects/center");
    let opened = std::path::PathBuf::from("/projects/opened");
    assert_eq!(
        repo_action_target_path(Some(center.clone()), Some(opened.clone())),
        Some(center)
    );
    assert_eq!(
        repo_action_target_path(None, Some(opened.clone())),
        Some(opened)
    );
    assert_eq!(repo_action_target_path(None, None), None);
    assert_eq!(
        archive_close_icon_name(true),
        "io.github.gitmanager.archive-close-symbolic"
    );
    assert_eq!(archive_close_icon_name(false), "package-x-generic-symbolic");
}

#[test]
fn archive_close_saves_then_unloads_before_trash() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn spawn_archive").expect("spawn");
    let end = WINDOW
        .find("pub(crate) fn present_archived_repositories")
        .expect("after spawn");
    let body = &WINDOW[start..end];
    let save = body.find("save_editor_file").expect("save");
    let thread = body.find("std::thread::spawn").expect("pack thread");
    let unload = body.find("unload_repository").expect("unload");
    let trash = body.find("trash_path").expect("trash");
    let fill = body.find("fill_library").expect("library");
    let refresh = body.find("refresh_catalog_after_archive").expect("catalog");
    assert!(save < thread && unload < trash && trash < fill && fill < refresh);
}

#[test]
fn picker_alloc_width_is_dropdown_not_button() {
    assert_eq!(picker_alloc_width(), PICKER_DROPDOWN_WIDTH_PX);
    assert_ne!(picker_alloc_width(), PATH_BUTTON_WIDTH_PX);
}

#[test]
fn overlay_margin_top_is_button_bottom_not_content_origin() {
    assert_eq!(overlay_margin_top(48.0, 0.0), 48 - PICKER_JOIN_OVERLAP_PX);
    assert_ne!(overlay_margin_top(48.0, 0.0), 0);
}

#[test]
fn overlay_margin_top_tucks_under_the_button() {
    assert_eq!(overlay_margin_top(48.0, 0.0), 47);
}

#[test]
fn picker_placement_sits_under_the_button_not_at_origin() {
    let (x, y, width, height) =
        picker_placement(640, 400.0, 8.0, PATH_BUTTON_WIDTH_PX as f32, 36.0, 100)
            .expect("sized window");
    assert_eq!(
        x,
        picker_align_x(400.0, PATH_BUTTON_WIDTH_PX as f32, PICKER_DROPDOWN_WIDTH_PX)
    );
    assert_eq!(y, 8 + 36 - PICKER_JOIN_OVERLAP_PX);
    assert_ne!(y, 0);
    assert_eq!(width, PICKER_DROPDOWN_WIDTH_PX);
    assert_eq!(height, 100);
}

#[test]
fn picker_placement_rejects_zero_window() {
    assert!(picker_placement(0, 400.0, 8.0, 200.0, 36.0, 100).is_none());
}

#[test]
fn picker_placement_keeps_dropdown_width_when_button_is_narrow() {
    let (x, _, width, _) = picker_placement(640, 200.0, 8.0, PATH_BUTTON_WIDTH_PX as f32, 36.0, 50)
        .expect("sized window");
    assert_eq!(width, PICKER_DROPDOWN_WIDTH_PX);
    assert_eq!(
        x,
        picker_align_x(200.0, PATH_BUTTON_WIDTH_PX as f32, PICKER_DROPDOWN_WIDTH_PX)
    );
}

#[test]
fn picker_align_x_centers_dropdown_on_narrower_button() {
    assert_eq!(picker_align_x(100.0, 400.0, 400), 100);
    assert_eq!(picker_align_x(100.0, 240.0, 400), 20);
    assert_eq!(picker_align_x(100.0, 500.0, 400), 150);
    assert_eq!(picker_align_x(10.0, 800.0, 400), 210);
}

#[test]
fn picker_align_x_same_width_keeps_button_origin() {
    assert_eq!(picker_align_x(400.0, 200.0, 200), 400);
    assert_eq!(picker_align_x(0.0, 400.0, 400), 0);
}

#[test]
fn picker_overlay_rect_empty_cache_is_one_pixel_not_full_window() {
    assert_eq!(picker_overlay_rect(None), (0, 0, 1, 1));
}

#[test]
fn picker_overlay_rect_uses_cache() {
    assert_eq!(
        picker_overlay_rect(Some((400, 43, 200, 120))),
        (400, 43, 200, 120)
    );
}

#[test]
fn picker_cache_put_skips_relayout_when_unchanged() {
    let cache = Cell::new(None);
    assert!(picker_cache_put(&cache, (10, 20, 200, 100)));
    assert!(!picker_cache_put(&cache, (10, 20, 200, 100)));
    assert!(picker_cache_put(&cache, (10, 21, 200, 100)));
    assert_eq!(cache.get(), Some((10, 21, 200, 100)));
}

#[test]
fn picker_height_frame_never_zero() {
    assert_eq!(picker_height_frame(0.0), 1);
    assert_eq!(picker_height_frame(0.4), 1);
    assert_eq!(picker_height_frame(1.0), 1);
    assert_eq!(picker_height_frame(220.6), 221);
}

#[test]
fn path_button_hint_only_when_no_repository() {
    assert!(path_button_shows_empty_hint(false, false, true));
    assert!(!path_button_shows_empty_hint(true, false, true));
    assert!(!path_button_shows_empty_hint(false, true, true));
    assert!(!path_button_shows_empty_hint(true, true, true));
    assert!(!path_button_shows_empty_hint(false, false, false));
}

#[test]
fn path_hint_pulse_waits_until_mapped() {
    assert!(!path_hint_plays_when(false, true));
    assert!(!path_hint_plays_when(true, false));
    assert!(path_hint_plays_when(true, true));
    assert!(!path_hint_plays_when(false, false));
}

#[test]
fn picker_escape_closes_only_when_open() {
    assert!(picker_escape_should_close(true, true));
    assert!(!picker_escape_should_close(false, true));
    assert!(!picker_escape_should_close(true, false));
    assert!(!picker_escape_should_close(false, false));
}

#[test]
fn repo_chrome_hidden_until_a_repository_is_open() {
    assert!(!repo_chrome_visible(false));
    assert!(repo_chrome_visible(true));
}

#[test]
fn sidebar_width_preset_is_unified() {
    assert_eq!(
        sidebar_width_preset(SidebarMode::History),
        sidebar_width_preset(SidebarMode::Changes)
    );
    assert_eq!(
        sidebar_width_preset(SidebarMode::GitHub),
        sidebar_width_preset(SidebarMode::Changes)
    );
    assert_eq!(
        sidebar_width_preset(SidebarMode::GitHub),
        (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
    );
    assert_eq!(
        sidebar_width_preset(SidebarMode::History),
        (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
    );
    assert_eq!(SIDEBAR_MIN, 240.0);
    assert_eq!(SIDEBAR_MAX, 300.0);
    assert_eq!(SIDEBAR_FRACTION, 0.27);
}

#[test]
fn sidebar_slide_changes_to_history_is_up() {
    assert_eq!(
        sidebar_slide(SidebarMode::Changes, SidebarMode::History),
        SidebarSlide::Up
    );
}

#[test]
fn sidebar_slide_history_to_changes_is_down() {
    assert_eq!(
        sidebar_slide(SidebarMode::History, SidebarMode::Changes),
        SidebarSlide::Down
    );
}

#[test]
fn sidebar_slide_same_mode_is_none() {
    assert_eq!(
        sidebar_slide(SidebarMode::Changes, SidebarMode::Changes),
        SidebarSlide::None
    );
    assert_eq!(
        sidebar_slide(SidebarMode::History, SidebarMode::History),
        SidebarSlide::None
    );
    assert_eq!(
        sidebar_slide(SidebarMode::GitHub, SidebarMode::GitHub),
        SidebarSlide::None
    );
}

#[test]
fn sidebar_slide_github_to_changes_is_up() {
    assert_eq!(
        sidebar_slide(SidebarMode::GitHub, SidebarMode::Changes),
        SidebarSlide::Up
    );
}

#[test]
fn sidebar_slide_changes_to_github_is_down() {
    assert_eq!(
        sidebar_slide(SidebarMode::Changes, SidebarMode::GitHub),
        SidebarSlide::Down
    );
}

#[test]
fn sidebar_slide_github_history_skip_is_none() {
    assert_eq!(
        sidebar_slide(SidebarMode::GitHub, SidebarMode::History),
        SidebarSlide::None
    );
    assert_eq!(
        sidebar_slide(SidebarMode::History, SidebarMode::GitHub),
        SidebarSlide::None
    );
}

#[test]
fn sidebar_neighbor_steps_one_mode() {
    assert_eq!(
        sidebar_neighbor(SidebarMode::GitHub, SidebarDir::Down),
        Some(SidebarMode::Changes)
    );
    assert_eq!(
        sidebar_neighbor(SidebarMode::Changes, SidebarDir::Up),
        Some(SidebarMode::GitHub)
    );
    assert_eq!(
        sidebar_neighbor(SidebarMode::Changes, SidebarDir::Down),
        Some(SidebarMode::History)
    );
    assert_eq!(
        sidebar_neighbor(SidebarMode::History, SidebarDir::Up),
        Some(SidebarMode::Changes)
    );
    assert_eq!(sidebar_neighbor(SidebarMode::GitHub, SidebarDir::Up), None);
    assert_eq!(
        sidebar_neighbor(SidebarMode::History, SidebarDir::Down),
        None
    );
}

#[test]
fn sidebar_content_child_github_is_github() {
    assert_eq!(sidebar_content_child(SidebarMode::GitHub), "github");
    assert_eq!(sidebar_content_child(SidebarMode::Changes), "preview");
    assert_eq!(sidebar_content_child(SidebarMode::History), "preview");
    assert_eq!(sidebar_stack_child(SidebarMode::GitHub), "changes");
    assert_eq!(sidebar_stack_child(SidebarMode::Changes), "changes");
    assert_eq!(sidebar_stack_child(SidebarMode::History), "changes");
}

#[test]
fn sidebar_step_keeps_mode_when_neighbor_none() {
    assert_eq!(
        sidebar_step(SidebarMode::GitHub, SidebarDir::Up),
        SidebarMode::GitHub
    );
    assert_eq!(
        sidebar_step(SidebarMode::History, SidebarDir::Down),
        SidebarMode::History
    );
    assert_eq!(
        sidebar_step(SidebarMode::Changes, SidebarDir::Up),
        SidebarMode::GitHub
    );
    assert_eq!(
        sidebar_step(SidebarMode::Changes, SidebarDir::Down),
        SidebarMode::History
    );
}

#[test]
fn list_nav_index_steps_and_clamps() {
    assert_eq!(list_nav_index(0, None, None, 1), None);
    assert_eq!(list_nav_index(3, None, None, 1), Some(0));
    assert_eq!(list_nav_index(3, None, None, -1), Some(2));
    assert_eq!(list_nav_index(10, None, None, 4), Some(3));
    assert_eq!(list_nav_index(10, None, None, -4), Some(6));
    assert_eq!(list_nav_index(3, Some(0), Some(0), 1), Some(1));
    assert_eq!(list_nav_index(3, Some(0), Some(0), -1), Some(0));
    assert_eq!(list_nav_index(3, Some(2), Some(2), 1), Some(2));
    assert_eq!(list_nav_index(3, Some(1), Some(1), -1), Some(0));
}

#[test]
fn list_nav_index_continues_from_cursor_after_deselect() {
    assert_eq!(list_nav_index(4, None, Some(2), 1), Some(3));
    assert_eq!(list_nav_index(4, None, Some(2), -1), Some(1));
    assert_eq!(list_nav_index(4, None, Some(0), -1), Some(0));
    assert_eq!(list_nav_index(4, None, Some(3), 1), Some(3));
    assert_eq!(list_nav_index(4, Some(2), Some(2), 1), Some(3));
    assert_eq!(list_nav_index(4, None, None, 1), Some(0));
    assert_eq!(list_nav_index(4, None, None, -1), Some(3));
}

#[test]
fn sidebar_nav_len_is_row_count() {
    assert_eq!(changes_nav_len(0), 0);
    assert_eq!(changes_nav_len(3), 3);
    assert_eq!(history_nav_len(0), 0);
    assert_eq!(history_nav_len(5), 5);
    assert_eq!(list_nav_index(4, Some(2), Some(2), 1), Some(3));
    assert_eq!(list_nav_index(4, Some(3), Some(3), 1), Some(3));
    assert_eq!(list_nav_index(4, Some(3), Some(3), -1), Some(2));
    assert_eq!(list_nav_index(6, Some(0), Some(0), 1), Some(1));
    assert_eq!(list_nav_index(6, Some(1), Some(1), -1), Some(0));
}

#[test]
fn changes_nav_stays_in_files() {
    let n = 3;
    let len = changes_nav_len(n);
    assert_eq!(len, n);
    assert_eq!(list_nav_home(len, false), Some(0));
    assert_eq!(list_nav_end(len, false), Some(n - 1));
    assert_eq!(changes_step(len, None, None, 1), Some(0));
    assert_eq!(changes_step(len, Some(0), Some(0), 1), Some(1));
    assert_eq!(changes_step(len, Some(n - 1), Some(n - 1), 1), Some(n - 1));
}

#[test]
fn history_step_from_none_down_selects_first_commit() {
    assert_eq!(history_step(5, None, None, 1), Some(0));
    assert_eq!(history_step(5, None, None, 3), Some(2));
    assert_eq!(history_step(5, Some(1), Some(1), 1), Some(2));
    assert_eq!(history_step(5, None, None, -1), Some(4));
    assert_eq!(history_step(5, Some(0), Some(0), 1), Some(1));
    assert_eq!(history_step(1, None, None, 1), Some(0));
}

#[test]
fn list_nav_home_and_end_skip_switcher() {
    assert_eq!(list_nav_home(6, true), Some(1));
    assert_eq!(list_nav_home(1, true), Some(0));
    assert_eq!(list_nav_home(4, false), Some(0));
    assert_eq!(list_nav_end(6, false), Some(5));
    assert_eq!(list_nav_end(4, true), Some(2));
    assert_eq!(list_nav_end(1, true), Some(0));
    assert_eq!(list_nav_home(0, true), None);
    assert_eq!(list_nav_end(0, false), None);
}

#[test]
fn sidebar_page_step_uses_viewport_or_fallback() {
    assert_eq!(sidebar_page_step(360, 36), 10);
    assert_eq!(sidebar_page_step(36, 36), 1);
    assert_eq!(sidebar_page_step(0, 36), SIDEBAR_PAGE_FALLBACK);
    assert_eq!(sidebar_page_step(20, 36), SIDEBAR_PAGE_FALLBACK);
    assert_eq!(sidebar_row_height(40), 40);
    assert_eq!(sidebar_row_height(200), SIDEBAR_ROW_PX);
    assert_eq!(sidebar_row_height(0), SIDEBAR_ROW_PX);
}

#[test]
fn t10_history_flat_len_is_stored_not_widget_count() {
    assert_eq!(history_flat_len(5, None, 0), 5);
    assert_eq!(history_flat_len(5, Some(1), 3), 8);
    let cursor = HistoryCursor {
        commit: 4,
        file: None,
    };
    assert_eq!(history_flat_index(5, None, 0, cursor), Some(4));
    let widget_count = 2_usize;
    assert!(
        cursor.commit >= widget_count,
        "stored cursor may exceed live expander count"
    );
}

#[test]
fn t11_history_cursor_step_does_not_need_item_vec() {
    let first = HistoryCursor {
        commit: 0,
        file: None,
    };
    let second = HistoryCursor {
        commit: 1,
        file: None,
    };
    assert_eq!(history_cursor_step(5, None, 0, None, None, 1), Some(first));
    assert_eq!(
        history_cursor_step(5, None, 0, Some(first), Some(first), 1),
        Some(second)
    );
    let open_file = HistoryCursor {
        commit: 1,
        file: Some(0),
    };
    assert_eq!(
        history_cursor_step(3, Some(1), 2, Some(second), Some(second), 1),
        Some(open_file)
    );
}

#[test]
fn t12_replace_rows_windows_instead_of_appending_all() {
    const HIST: &str = include_str!("history_list.rs");
    const SIDE: &str = include_str!("sidebar.rs");
    assert!(HIST.contains("fn apply_history_window"));
    assert!(HIST.contains("history_window_range"));
    assert!(HIST.contains("fn history_first_visible"));
    assert!(HIST.contains("history_viewport_covers"));
    let page_event = HIST
        .find("pub(crate) fn apply_history_page_event")
        .expect("apply_history_page_event");
    let page_fn = &HIST[page_event..page_event + 2400];
    assert!(
        page_fn.contains("history_first_visible(reload)"),
        "next page must keep the scroll first index, not window.start: {page_fn}"
    );
    assert!(
        !page_fn.contains("history_window.get().0"),
        "next page must not pass window.start as first_visible: {page_fn}"
    );
    assert!(
        !HIST.contains("for commit in commits {\n        let row = commit_expander"),
        "replace_rows must not append an expander for every stored commit"
    );
    let start = SIDE.find("pub(crate) fn navigate_history").expect("nav");
    let body = &SIDE[start..];
    let end = body[1..]
        .find("\npub(crate) fn ")
        .map(|i| i + 1)
        .unwrap_or(body.len());
    let nav = &body[..end];
    assert!(
        !nav.contains("history_nav_items("),
        "arrow keys must not rebuild a full cursor vec: {nav}"
    );
}

#[test]
fn t14_history_worker_is_std_thread() {
    const HIST: &str = include_str!("history_list.rs");
    assert!(HIST.contains("std::thread::spawn"));
    let start = HIST.find("std::thread::spawn").expect("spawn");
    let spawn = &HIST[start..start + 280];
    assert!(
        !spawn.contains("gtk::") && !spawn.contains("glib::"),
        "worker closure must not touch GTK: {spawn}"
    );
    assert!(include_str!("mod.rs").contains("try_recv"));
    assert!(HIST.contains("fn fetch_commit_page"));
    let fetch = HIST.find("fn fetch_commit_page").expect("fetch");
    let fetch_fn = &HIST[fetch..fetch + 520];
    assert!(!fetch_fn.contains("gtk::"));
    assert!(fetch_fn.contains("load_commits_page"));
}

#[test]
fn t18_refresh_does_not_clear_rows_first() {
    const WATCH: &str = include_str!("repo_watch.rs");
    let start = WATCH
        .find("pub(crate) fn reload_history_scope")
        .expect("reload_history_scope");
    let body = &WATCH[start..];
    let end = body[1..]
        .find("\npub(crate) fn ")
        .map(|i| i + 1)
        .unwrap_or(body.len());
    let fn_body = &body[..end];
    assert!(fn_body.contains("request_history_refresh"));
    assert!(
        !fn_body.contains("replace_rows"),
        "live refresh must not clear History rows before the new page: {fn_body}"
    );
}

#[test]
fn t15_fetch_commit_page_opens_path() {
    const WALK: &str = include_str!("../../git/walk.rs");
    assert!(WALK.contains("pub fn load_commits_page"));
    assert!(WALK.contains("open_repository(path)"));
}

#[test]
fn t13_fill_expander_stays_lazy() {
    const HIST: &str = include_str!("history_list.rs");
    assert!(HIST.contains("fn fill_expander"));
    assert!(HIST.contains("if filled.borrow().contains(commit_id)"));
    assert!(HIST.contains("history_filled"));
}

#[test]
fn history_nav_items_include_files_only_when_expanded() {
    let items = history_nav_items_from(&[false, true, false], &[2, 3, 1]);
    assert_eq!(
        items,
        vec![
            HistoryCursor {
                commit: 0,
                file: None
            },
            HistoryCursor {
                commit: 1,
                file: None
            },
            HistoryCursor {
                commit: 1,
                file: Some(0)
            },
            HistoryCursor {
                commit: 1,
                file: Some(1)
            },
            HistoryCursor {
                commit: 1,
                file: Some(2)
            },
            HistoryCursor {
                commit: 2,
                file: None
            },
        ]
    );
}

#[test]
fn history_escape_steps_out_one_level() {
    assert_eq!(
        history_escape_kind(true, true),
        Some(HistoryEscape::DeselectFile)
    );
    assert_eq!(
        history_escape_kind(false, true),
        Some(HistoryEscape::Collapse)
    );
    assert_eq!(history_escape_kind(false, false), None);
    assert_eq!(
        history_escape_kind(true, false),
        Some(HistoryEscape::DeselectFile)
    );
}

#[test]
fn history_right_expands_then_enters_first_file() {
    assert_eq!(
        history_right_kind(false, false, 2),
        Some(HistoryDrill::Expand)
    );
    assert_eq!(
        history_right_kind(false, true, 2),
        Some(HistoryDrill::FirstFile)
    );
    assert_eq!(history_right_kind(false, true, 0), None);
    assert_eq!(history_right_kind(true, true, 2), None);
}

#[test]
fn history_enter_reselects_file_or_expands() {
    assert_eq!(
        history_activate_kind(true, true, 2),
        Some(HistoryDrill::SelectFile)
    );
    assert_eq!(
        history_activate_kind(false, false, 2),
        Some(HistoryDrill::Expand)
    );
    assert_eq!(
        history_activate_kind(false, true, 2),
        Some(HistoryDrill::FirstFile)
    );
}

#[test]
fn conflict_keys_assign_in_order_and_arrows_move_files() {
    let none = gtk::gdk::ModifierType::empty();
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::_1, none),
        Some(ConflictAssign::Local)
    );
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::KP_2, none),
        Some(ConflictAssign::Newest)
    );
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::_3, none),
        Some(ConflictAssign::Oldest)
    );
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::_4, none),
        Some(ConflictAssign::Pull)
    );
    assert_eq!(conflict_assign_from_key(gtk::gdk::Key::_5, none), None);
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::h, gtk::gdk::ModifierType::CONTROL_MASK),
        Some(ConflictAssign::Hunk)
    );
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::H, gtk::gdk::ModifierType::CONTROL_MASK),
        Some(ConflictAssign::Hunk)
    );
    assert_eq!(
        conflict_assign_from_key(gtk::gdk::Key::_1, gtk::gdk::ModifierType::CONTROL_MASK),
        None
    );
    assert_eq!(conflict_hunk_arrow(gtk::gdk::Key::Right, none), Some(1));
    assert_eq!(conflict_hunk_arrow(gtk::gdk::Key::Left, none), Some(-1));
    assert_eq!(
        conflict_hunk_arrow(gtk::gdk::Key::Right, gtk::gdk::ModifierType::CONTROL_MASK),
        None
    );
    assert_eq!(conflict_file_arrow(gtk::gdk::Key::Down, none), Some(1));
    assert_eq!(conflict_file_arrow(gtk::gdk::Key::Up, none), Some(-1));
    assert_eq!(
        conflict_file_arrow(gtk::gdk::Key::Down, gtk::gdk::ModifierType::SHIFT_MASK),
        None
    );
}

#[test]
fn sidebar_key_maps_arrows_plus_minus_and_tree_keys() {
    let none = gtk::gdk::ModifierType::empty();
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Down, none, false),
        Some(SidebarKey::Next)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Up, none, false),
        Some(SidebarKey::Prev)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::plus, none, false),
        Some(SidebarKey::Stage)
    );
    assert_eq!(
        sidebar_key(
            gtk::gdk::Key::equal,
            gtk::gdk::ModifierType::SHIFT_MASK,
            false
        ),
        Some(SidebarKey::Stage)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::minus, none, false),
        Some(SidebarKey::Unstage)
    );
    assert_eq!(sidebar_key(gtk::gdk::Key::Down, none, true), None);
    assert_eq!(
        sidebar_key(
            gtk::gdk::Key::plus,
            gtk::gdk::ModifierType::CONTROL_MASK,
            false
        ),
        None
    );
    assert_eq!(
        sidebar_key(
            gtk::gdk::Key::bracketleft,
            gtk::gdk::ModifierType::CONTROL_MASK,
            false
        ),
        None
    );
    assert_eq!(
        sidebar_key(
            gtk::gdk::Key::bracketright,
            gtk::gdk::ModifierType::CONTROL_MASK,
            false
        ),
        None
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Escape, none, false),
        Some(SidebarKey::Escape)
    );
    assert_eq!(sidebar_key(gtk::gdk::Key::Escape, none, true), None);
    assert_eq!(
        sidebar_key(
            gtk::gdk::Key::Escape,
            gtk::gdk::ModifierType::CONTROL_MASK,
            false
        ),
        None
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Right, none, false),
        Some(SidebarKey::Expand)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Left, none, false),
        Some(SidebarKey::Collapse)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Return, none, false),
        Some(SidebarKey::Activate)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::KP_Down, none, false),
        Some(SidebarKey::Next)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Page_Down, none, false),
        Some(SidebarKey::PageNext)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Page_Up, none, false),
        Some(SidebarKey::PagePrev)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::Home, none, false),
        Some(SidebarKey::First)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::End, none, false),
        Some(SidebarKey::Last)
    );
    assert_eq!(
        sidebar_key(gtk::gdk::Key::KP_Home, none, false),
        Some(SidebarKey::First)
    );
    assert_eq!(sidebar_key(gtk::gdk::Key::Home, none, true), None);
    assert_eq!(sidebar_key(gtk::gdk::Key::F4, none, false), None);
}

#[test]
fn sidebar_file_is_selected_follows_mode() {
    assert!(sidebar_file_is_selected(SidebarMode::Changes, true, false));
    assert!(!sidebar_file_is_selected(SidebarMode::Changes, false, true));
    assert!(sidebar_file_is_selected(SidebarMode::History, false, true));
    assert!(!sidebar_file_is_selected(SidebarMode::History, true, false));
    assert!(!sidebar_file_is_selected(SidebarMode::GitHub, true, true));
}

#[test]
fn composer_ctrl_enter_is_control_return() {
    assert!(composer_ctrl_enter(
        gtk::gdk::Key::Return,
        gtk::gdk::ModifierType::CONTROL_MASK
    ));
    assert!(composer_ctrl_enter(
        gtk::gdk::Key::KP_Enter,
        gtk::gdk::ModifierType::CONTROL_MASK
    ));
    assert!(!composer_ctrl_enter(
        gtk::gdk::Key::Return,
        gtk::gdk::ModifierType::empty()
    ));
    assert!(!composer_ctrl_enter(
        gtk::gdk::Key::Return,
        gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK
    ));
}

#[test]
fn comment_backspace_deletes_selection_instead_of_leaving() {
    assert!(comment_backspace_moves_to_subject(0, false));
    assert!(!comment_backspace_moves_to_subject(0, true));
    assert!(!comment_backspace_moves_to_subject(4, false));
    assert!(!comment_backspace_moves_to_subject(4, true));
}

#[test]
fn sidebar_mode_animates_only_user_click() {
    assert!(sidebar_mode_animates(SidebarModeReason::UserClick));
    assert!(!sidebar_mode_animates(SidebarModeReason::OpenRepo));
    assert!(!sidebar_mode_animates(SidebarModeReason::Unload));
    assert!(!sidebar_mode_animates(SidebarModeReason::Programmatic));
}

#[test]
fn sidebar_live_target_never_auto_switches() {
    assert_eq!(
        sidebar_live_target(SidebarMode::History, false, false),
        None
    );
    assert_eq!(sidebar_live_target(SidebarMode::History, false, true), None);
    assert_eq!(
        sidebar_live_target(SidebarMode::Changes, false, false),
        None
    );
    assert_eq!(sidebar_live_target(SidebarMode::Changes, false, true), None);
}

#[test]
fn sidebar_live_target_work_does_not_leave_history() {
    assert_eq!(sidebar_live_target(SidebarMode::Changes, true, false), None);
    assert_eq!(sidebar_live_target(SidebarMode::Changes, true, true), None);
    assert_eq!(sidebar_live_target(SidebarMode::History, true, false), None);
    assert_eq!(sidebar_live_target(SidebarMode::History, true, true), None);
}

#[test]
fn sidebar_live_target_github_stays() {
    assert_eq!(sidebar_live_target(SidebarMode::GitHub, false, false), None);
    assert_eq!(sidebar_live_target(SidebarMode::GitHub, false, true), None);
    assert_eq!(sidebar_live_target(SidebarMode::GitHub, true, false), None);
    assert_eq!(sidebar_live_target(SidebarMode::GitHub, true, true), None);
    assert_ne!(
        sidebar_live_target(SidebarMode::History, true, false),
        Some(SidebarMode::GitHub)
    );
    assert_ne!(
        sidebar_live_target(SidebarMode::Changes, false, false),
        Some(SidebarMode::History)
    );
}

#[test]
fn sidebar_inspecting_includes_history_cursor() {
    assert!(!sidebar_is_inspecting_state(false, false, false, false));
    assert!(sidebar_is_inspecting_state(true, false, false, false));
    assert!(sidebar_is_inspecting_state(false, true, false, false));
    assert!(sidebar_is_inspecting_state(false, false, true, false));
    assert!(sidebar_is_inspecting_state(false, false, false, true));
}

#[test]
fn sidebar_stack_transition_maps_slide() {
    assert_eq!(
        sidebar_stack_transition(SidebarSlide::Up),
        gtk::StackTransitionType::SlideUp
    );
    assert_eq!(
        sidebar_stack_transition(SidebarSlide::Down),
        gtk::StackTransitionType::SlideDown
    );
    assert_eq!(
        sidebar_stack_transition(SidebarSlide::None),
        gtk::StackTransitionType::None
    );
}

fn status_entry(
    path: &str,
    staged: Option<StatusKind>,
    unstaged: Option<StatusKind>,
) -> StatusEntry {
    StatusEntry {
        path: path.to_string(),
        staged,
        unstaged,
        renamed_from: None,
    }
}

#[test]
fn change_preview_side_keeps_last_when_still_present() {
    let entry = status_entry(
        "a.txt",
        Some(StatusKind::Modified),
        Some(StatusKind::Modified),
    );
    assert_eq!(
        change_preview_side(&entry, StatusSide::Staged),
        Some(StatusSide::Staged)
    );
    assert_eq!(
        change_preview_side(&entry, StatusSide::Unstaged),
        Some(StatusSide::Unstaged)
    );
}

#[test]
fn change_preview_side_follows_path_after_stage() {
    let entry = status_entry("a.txt", Some(StatusKind::Modified), None);
    assert_eq!(
        change_preview_side(&entry, StatusSide::Unstaged),
        Some(StatusSide::Staged)
    );
}

#[test]
fn change_preview_side_skips_conflicted() {
    let entry = status_entry(
        "a.txt",
        Some(StatusKind::Conflicted),
        Some(StatusKind::Conflicted),
    );
    assert_eq!(change_preview_side(&entry, StatusSide::Unstaged), None);
}

fn conflict_file(path: &str) -> ConflictFile {
    ConflictFile {
        path: path.to_string(),
        binary: false,
    }
}

#[test]
fn next_conflict_path_keeps_current_if_listed() {
    let files = [conflict_file("a.txt"), conflict_file("b.txt")];
    assert_eq!(next_conflict_path(&files, Some("b.txt")), Some("b.txt"));
}

#[test]
fn next_conflict_path_falls_back_to_first() {
    let files = [conflict_file("a.txt"), conflict_file("b.txt")];
    assert_eq!(next_conflict_path(&files, Some("gone.txt")), Some("a.txt"));
    assert_eq!(next_conflict_path(&files, None), Some("a.txt"));
    assert_eq!(next_conflict_path(&[], Some("a.txt")), None);
}

#[test]
fn overlay_margin_top_subtracts_host() {
    assert_eq!(overlay_margin_top(80.0, 10.0), 70 - PICKER_JOIN_OVERLAP_PX);
}

#[test]
fn overlay_margin_top_clamps_negative() {
    assert_eq!(overlay_margin_top(5.0, 10.0), 0);
}

#[test]
fn overlay_margin_start_button_right_of_host() {
    assert_eq!(overlay_margin_start(400.0, 0.0), 400);
}

#[test]
fn overlay_margin_start_aligned_is_zero() {
    assert_eq!(overlay_margin_start(10.0, 10.0), 0);
}

#[test]
fn overlay_margin_start_clamps_negative() {
    assert_eq!(overlay_margin_start(5.0, 10.0), 0);
}

#[test]
fn point_in_rect_inside() {
    assert!(point_in_rect(10.0, 15.0, 0.0, 0.0, 20.0, 30.0));
}

#[test]
fn point_in_rect_on_edge() {
    assert!(point_in_rect(0.0, 0.0, 0.0, 0.0, 20.0, 30.0));
    assert!(point_in_rect(20.0, 30.0, 0.0, 0.0, 20.0, 30.0));
    assert!(point_in_rect(0.0, 15.0, 0.0, 0.0, 20.0, 30.0));
    assert!(point_in_rect(20.0, 0.0, 0.0, 0.0, 20.0, 30.0));
}

#[test]
fn point_in_rect_outside() {
    assert!(!point_in_rect(-0.1, 15.0, 0.0, 0.0, 20.0, 30.0));
    assert!(!point_in_rect(20.1, 15.0, 0.0, 0.0, 20.0, 30.0));
    assert!(!point_in_rect(10.0, -0.1, 0.0, 0.0, 20.0, 30.0));
    assert!(!point_in_rect(10.0, 30.1, 0.0, 0.0, 20.0, 30.0));
}

#[test]
fn click_on_button_does_not_close() {
    let button = Some((200.0, 8.0, 200.0, 36.0));
    let list = Some((200.0, 44.0, 200.0, 120.0));
    assert!(!click_closes_picker(250.0, 20.0, button, list));
}

#[test]
fn click_on_list_does_not_close() {
    let button = Some((200.0, 8.0, 200.0, 36.0));
    let list = Some((200.0, 44.0, 200.0, 120.0));
    assert!(!click_closes_picker(250.0, 80.0, button, list));
}

#[test]
fn click_outside_button_and_list_closes() {
    let button = Some((200.0, 8.0, 200.0, 36.0));
    let list = Some((200.0, 44.0, 200.0, 120.0));
    assert!(click_closes_picker(10.0, 80.0, button, list));
}

#[test]
fn click_does_not_close_when_button_bounds_missing() {
    let list = Some((200.0, 44.0, 200.0, 120.0));
    assert!(!click_closes_picker(10.0, 80.0, None, list));
}

#[test]
fn click_does_not_close_when_list_bounds_missing() {
    let button = Some((200.0, 8.0, 200.0, 36.0));
    assert!(!click_closes_picker(10.0, 80.0, button, None));
}

#[test]
fn picker_nav_index_empty_is_none() {
    assert_eq!(picker_nav_index(0, None, PickerNav::Next), None);
    assert_eq!(picker_nav_index(0, Some(0), PickerNav::Prev), None);
}

#[test]
fn picker_nav_index_moves_and_stops_at_ends() {
    assert_eq!(picker_nav_index(4, None, PickerNav::Next), Some(0));
    assert_eq!(picker_nav_index(4, None, PickerNav::Prev), Some(0));
    assert_eq!(picker_nav_index(4, Some(0), PickerNav::Next), Some(1));
    assert_eq!(picker_nav_index(4, Some(0), PickerNav::Prev), Some(0));
    assert_eq!(picker_nav_index(4, Some(3), PickerNav::Next), Some(3));
    assert_eq!(picker_nav_index(4, Some(3), PickerNav::Prev), Some(2));
    assert_eq!(picker_nav_index(4, Some(2), PickerNav::First), Some(0));
    assert_eq!(picker_nav_index(4, Some(0), PickerNav::Last), Some(3));
}

#[test]
fn picker_key_action_maps_arrows_home_end_and_activate() {
    assert_eq!(
        picker_key_action(gtk::gdk::Key::Down, false),
        Some(PickerKeyAction::Nav(PickerNav::Next))
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::downarrow, false),
        Some(PickerKeyAction::Nav(PickerNav::Next))
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::KP_Up, false),
        Some(PickerKeyAction::Nav(PickerNav::Prev))
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::Home, false),
        Some(PickerKeyAction::Nav(PickerNav::First))
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::KP_End, false),
        Some(PickerKeyAction::Nav(PickerNav::Last))
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::Return, false),
        Some(PickerKeyAction::Activate)
    );
    assert_eq!(
        picker_key_action(gtk::gdk::Key::space, false),
        Some(PickerKeyAction::Activate)
    );
    assert_eq!(picker_key_action(gtk::gdk::Key::Escape, false), None);
    assert_eq!(picker_key_action(gtk::gdk::Key::Down, true), None);
}

#[test]
fn ctrl_o_inside_the_list_is_not_a_picker_key() {
    let ctrl = gtk::gdk::ModifierType::CONTROL_MASK;
    let ctrl_shift = ctrl | gtk::gdk::ModifierType::SHIFT_MASK;
    assert!(picker_nav_restricting_mod(ctrl));
    assert_eq!(picker_key_action(gtk::gdk::Key::o, true), None);
    assert_eq!(picker_key_action(gtk::gdk::Key::O, true), None);
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::o, true), None);
    assert!(catalog_dismiss_key(gtk::gdk::Key::o, ctrl_shift));
    assert!(catalog_dismiss_key(gtk::gdk::Key::O, ctrl_shift));
    assert!(!catalog_dismiss_key(gtk::gdk::Key::o, ctrl));
    assert!(catalog_dismiss_key(
        gtk::gdk::Key::Escape,
        gtk::gdk::ModifierType::empty()
    ));
    assert!(!catalog_dismiss_key(
        gtk::gdk::Key::Escape,
        gtk::gdk::ModifierType::SHIFT_MASK
    ));
}

#[test]
fn opening_repository_center_closes_the_repository_list_first() {
    const PICKER: &str = include_str!("library_picker.rs");
    let start = PICKER
        .find("pub(crate) fn present_github_catalog(")
        .expect("present_github_catalog");
    let body = &PICKER[start..];
    let end = body[1..]
        .find("\npub(crate) fn ")
        .map(|index| index + 1)
        .unwrap_or(body.len());
    let body = &body[..end];
    let close = body
        .find("path_button.set_active(false)")
        .expect("list closes");
    let already = body
        .find("github_catalog_dialog")
        .expect("already-open guard");
    let open = body
        .find("present_github_catalog_in")
        .expect("center opens");
    assert!(
        close < already && already < open,
        "close the repository list before opening Repository Center: {body}"
    );
}

#[test]
fn picker_nav_restricting_mod_ignores_ctrl_alt_super() {
    assert!(!picker_nav_restricting_mod(gtk::gdk::ModifierType::empty()));
    assert!(!picker_nav_restricting_mod(
        gtk::gdk::ModifierType::SHIFT_MASK
    ));
    assert!(picker_nav_restricting_mod(
        gtk::gdk::ModifierType::CONTROL_MASK
    ));
    assert!(picker_nav_restricting_mod(gtk::gdk::ModifierType::ALT_MASK));
    assert!(picker_nav_restricting_mod(
        gtk::gdk::ModifierType::SUPER_MASK
    ));
}

#[test]
fn picker_typeahead_char_skips_control_and_modifiers() {
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::g, false), Some('g'));
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::G, false), Some('G'));
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::space, false), None);
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::Escape, false), None);
    assert_eq!(picker_typeahead_char(gtk::gdk::Key::g, true), None);
}

#[test]
fn picker_typeahead_should_restart_after_timeout() {
    assert!(!picker_typeahead_should_restart(999, PICKER_TYPEAHEAD_MS));
    assert!(picker_typeahead_should_restart(1001, PICKER_TYPEAHEAD_MS));
}

#[test]
fn picker_prefix_index_matches_from_start() {
    let labels = ["alpha", "beta", "gamma"];
    assert_eq!(picker_prefix_index(&labels, 0, "b", false), Some(1));
    assert_eq!(picker_prefix_index(&labels, 0, "ga", false), Some(2));
    assert_eq!(picker_prefix_index(&labels, 0, "z", false), None);
}

#[test]
fn picker_typeahead_step_prefix_and_same_letter_cycle() {
    let labels = ["apple", "apricot", "banana"];
    let mut buffer = String::new();
    assert_eq!(
        picker_typeahead_step(&labels, None, &mut buffer, 'a', true),
        Some(0)
    );
    assert_eq!(buffer, "a");
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'a', false),
        Some(1)
    );
    assert_eq!(buffer, "a");
    buffer.clear();
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'a', true),
        Some(0)
    );
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'p', false),
        Some(0)
    );
    assert_eq!(buffer, "ap");
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'r', false),
        Some(1)
    );
    assert_eq!(buffer, "apr");
}

#[test]
fn files_list_typeahead_uses_visible_names() {
    assert_eq!(files_typeahead_char(gtk::gdk::Key::r, false), Some('r'));
    assert_eq!(files_typeahead_char(gtk::gdk::Key::space, false), Some(' '));
    assert_eq!(files_typeahead_char(gtk::gdk::Key::Escape, false), None);
    assert_eq!(files_typeahead_char(gtk::gdk::Key::r, true), None);
    let labels = ["My Notes.txt", "readme.md", "src"];
    let mut buffer = String::new();
    assert_eq!(
        picker_typeahead_step(&labels, None, &mut buffer, 'm', true),
        Some(0)
    );
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'y', false),
        Some(0)
    );
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, ' ', false),
        Some(0)
    );
    assert_eq!(buffer, "my ");
    assert_eq!(
        picker_typeahead_step(&labels, Some(0), &mut buffer, 'r', true),
        Some(1)
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn files_tree_typeahead"));
    assert!(WINDOW.contains("fn files_typeahead_char"));
    assert!(WINDOW.contains("row.node.name.clone()"));
    assert!(WINDOW.contains("PICKER_TYPEAHEAD_MS"));
    assert!(WINDOW.contains("files_tree_typeahead(reload, ch)"));
    assert!(WINDOW.contains("focus_is_text_input"));
    assert!(WINDOW.contains("clear_files_typeahead(reload)"));
}

#[test]
fn library_status_paints_colored_icons_not_captions() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("library_hints: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>"));
    let start = WINDOW
        .find("fn paint_library_status")
        .expect("paint_library_status");
    let rest = &WINDOW[start..];
    let end = rest
        .find("pub(crate) fn start_library_watches")
        .unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("hint.icon_name()"));
    assert!(body.contains("hint.color_class()"));
    assert!(body.contains("hint.caption()"));
    assert!(
        !body.contains("set_label"),
        "library status must not paint caption text"
    );
    let apply = WINDOW
        .find("fn apply_library_hints")
        .expect("apply_library_hints");
    let apply_body = &WINDOW[apply..start];
    assert!(
        apply_body.contains("library_hint_row_is_mapped(icon)"),
        "status must gate on the list row, not the hidden suffix"
    );
    assert!(
        !apply_body.contains("if !icon.is_mapped()"),
        "hidden status icons are never mapped; that skip blanks every row"
    );
    let watch = WINDOW
        .find("pub(crate) fn start_library_watches")
        .expect("start_library_watches");
    let watch_rest = &WINDOW[watch..];
    let watch_end = watch_rest
        .find("pub(crate) fn attach_library_repo_watch")
        .unwrap_or(watch_rest.len());
    let watch_body = &watch_rest[..watch_end];
    assert!(watch_body.contains("library_hint_row_is_mapped(icon)"));
    assert!(!watch_body.contains("icon.is_mapped()"));
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    assert!(CSS.contains("image.library-status.success"));
    assert!(CSS.contains("@success_color"));
    assert!(CSS.contains("image.library-status.warning"));
    assert!(CSS.contains("@warning_color"));
    assert!(CSS.contains("image.library-status.error"));
    assert!(CSS.contains("@error_color"));
}

#[test]
fn library_worktree_row_uses_application_icon() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn library_worktree_row")
        .expect("library_worktree_row");
    let rest = &WINDOW[start..];
    let end = rest
        .find("pub(crate) fn schedule_library_hints")
        .unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(
        body.contains("from_icon_name(APP_ICON_SYMBOLIC)"),
        "repository rows must use the recolorable application symbolic"
    );
    assert!(WINDOW.contains("const LIBRARY_PREFIX_ICON_PX: i32 = 16"));
    assert!(
        body.contains("library_prefix_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC))"),
        "worktree app icon must use the same prefix size as folder-symbolic"
    );
    assert!(
        body.contains("paint_library_session(&repo_icon, has_session, busy, done)"),
        "Tools session tints the ring; a running command spins the notched dial"
    );
    assert!(
        body.contains("library_session_halo(&repo_icon)"),
        "done-glow needs a CSS box; GtkImage does not paint box-shadow"
    );
    assert!(WINDOW.contains("fn library_session_halo"));
    assert!(WINDOW.contains("Overflow::Visible"));
    assert!(WINDOW.contains("paint_session_halo"));
    assert!(WINDOW.contains("APP_ICON_BUSY_SYMBOLIC"));
    assert!(WINDOW.contains("library-session-busy"));
    assert!(!WINDOW.contains("const LIBRARY_SESSION_DOT_PX"));
    assert!(WINDOW.contains("const SESSION_COMPLETE_DOT_PX"));
    assert!(
        !body.contains("add_overlay"),
        "session state must not overlay a dot in the ring hole"
    );
    assert!(
        !body.contains("session_complete_dot()"),
        "Ctrl+O rows keep icon glow only (no prefix complete-dot)"
    );
    assert!(
        !body.contains("prefixes.append(&complete_dot)"),
        "Ctrl+O rows must not prefix a complete-dot left of the ring"
    );
    assert!(
        !body.contains("library_complete_dots"),
        "Ctrl+O complete-dot bookkeeping is unused"
    );
    assert!(
        !WINDOW.contains("library_complete_dots"),
        "library_complete_dots field and sync are gone"
    );
    assert!(
        body.contains("row.add_prefix(&halo)"),
        "worktree prefix is the glowing icon, not a complete-dot + icon box"
    );
    assert!(
        body.contains("bind_library_repo_icon(&repo_icon, path)"),
        "library rows remember the worktree so a later session paint can reload icon.svg"
    );
    assert!(WINDOW.contains("fn paint_repo_icon"));
    assert!(WINDOW.contains("set_paintable(Option::<&gtk::gdk::Paintable>::None)"));
    assert!(WINDOW.contains("load_repo_icon_pixels"));
    assert!(WINDOW.contains("pane.logo.set_icon_name(Some(APP_ICON))"));
    assert!(!WINDOW.contains("pane.logo.set_icon_name(Some(APP_ICON_SYMBOLIC))"));
    assert!(WINDOW.contains("pane.logo.set_icon_name(Some(\"github-symbolic\"))"));
    assert_eq!(
        LIBRARY_PREFIX_ICON_PX,
        crate::worktree::data::REPO_ICON_LIBRARY_PX as i32
    );
    assert!(WINDOW.contains("\"Change icon\""));
    assert!(WINDOW.contains("tooltip_text(\"Change icon\")"));
    assert!(WINDOW.contains("win.choose-repo-icon"));
    assert!(WINDOW.contains("\"Icon Info\""));
    assert!(WINDOW.contains("\"Icon AI Prompt\""));
    assert!(WINDOW.contains("help-about-symbolic"));
    assert!(!WINDOW.contains("info-symbolic"));
    assert!(WINDOW.contains("edit-copy-symbolic"));
    assert!(WINDOW.contains("document-open-symbolic"));
    assert!(WINDOW.contains("fn repo_icon_menu_row"));
    assert!(WINDOW.contains(".popover(&popover)"));
    assert!(WINDOW.contains("win.repo-icon-prompt"));
    let menu = WINDOW
        .find("pub(crate) fn repo_icon_overflow")
        .expect("overflow");
    let menu_end = WINDOW[menu..]
        .find("pub(crate) const ARCHIVE_CLOSE_ICON")
        .expect("overflow end");
    let menu_body = &WINDOW[menu..menu + menu_end];
    let change = menu_body.find("\"Change icon\"").expect("change");
    let prompt = menu_body.find("\"Icon AI Prompt\"").expect("prompt");
    let info = menu_body.find("\"Icon Info\"").expect("info");
    let separator = menu_body.find("Separator::new").expect("separator");
    let export = menu_body.find("\"Export…\"").expect("export");
    let show_files = menu_body.find("\"Show in Files\"").expect("show");
    let delete = menu_body.find("\"Delete Repository…\"").expect("delete");
    assert!(
        !menu_body.contains("build_card_archive_section"),
        "archive rows live on the archive icon, not the ⋯ menu"
    );
    assert!(
        change < prompt
            && prompt < info
            && info < separator
            && separator < export
            && export < show_files
            && show_files < delete
    );
    assert!(menu_body.contains("win.show-repo-in-files"));
    assert!(menu_body.contains("folder-symbolic"));
    assert!(menu_body.contains("document-send-symbolic"));
    assert!(menu_body.contains("Separator::new"));
    let trash = menu_body.find("user-trash-symbolic").expect("trash");
    assert!(export < trash);
    assert!(!menu_body[..export].contains("user-trash"));
    let section_src = include_str!("card_archive_menu.rs");
    let build = section_src
        .find("fn build_card_archive_section")
        .expect("build");
    let build_body = &section_src[build..];
    let status = build_body
        .find("\"Archive status: not archived\"")
        .expect("status");
    let auto = build_body.find("\"Auto-update:\"").expect("Auto-update");
    assert!(status < auto, "status comes before Auto-update");
    let archive = build_body.find("ARCHIVE_FIRST_LABEL").expect("archive");
    let archive_close = build_body
        .find("\"Archive & Close\"")
        .expect("archive close");
    let open = build_body.find("\"Open Archive\"").expect("open");
    assert!(status < archive && archive < archive_close && archive_close < open);
    assert!(build_body.contains("package-x-generic-symbolic"));
    assert!(build_body.contains("archive_close_icon_name"));
    assert!(build_body.contains("folder-open-symbolic"));
    assert!(WINDOW.contains("io.github.gitmanager.archive-close-symbolic"));
    assert!(WINDOW.contains("fn present_repo_icon_prompt"));
    assert!(WINDOW.contains("clipboard().set_text"));
    assert!(WINDOW.contains("fn schedule_repo_icon_readme"));
    assert!(WINDOW.contains("std::thread::spawn"));
    assert!(WINDOW.contains("idle_add_local_once"));
    assert!(WINDOW.contains("win.repo-icon-info"));
    assert!(WINDOW.contains("fn present_repo_icon_info"));
    assert!(WINDOW.contains("ensure_repo_icon_readme"));
    assert!(WINDOW.contains("set_md_view(crate::editor::MdViewMode::Preview)"));
    assert!(!WINDOW.contains("show_repository_icon_help"));
    assert!(WINDOW.contains("set_github_account_open(reload, false)"));
    assert!(WINDOW.contains("show_repo_tab_apply_at"));
    assert!(WINDOW.contains("Open a cloned repository first."));
    assert!(WINDOW.contains("fn sync_repo_icon_spacer"));
    assert!(WINDOW.contains("repo-icon-spacer"));
    assert!(WINDOW.contains("paint_repo_icon_actions(&pane, local.is_some())"));
    assert!(WINDOW.contains("paint_repo_icon_actions(&pane, false)"));
    assert!(!WINDOW.contains("win.reveal-repo-icon"));
    assert!(WINDOW.contains("fn present_choose_repo_icon"));
    assert!(WINDOW.contains("install_repo_icon_from"));
    assert!(WINDOW.contains("fn refresh_cloned_repo_icon"));
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    assert!(CSS.contains("image.library-session-active"));
    assert!(CSS.contains("image.library-session-busy"));
    assert!(CSS.contains("image.library-session-done"));
    assert!(CSS.contains("@keyframes tools-done-glow"));
    assert!(CSS.contains("@keyframes tools-done-halo"));
    assert!(CSS.contains(".library-session-halo.library-session-done"));
    assert!(CSS.contains("-gtk-icon-shadow"));
    let done_at = CSS
        .find("image.library-session-done {")
        .expect("library-session-done rule");
    let done_block = &CSS[done_at..done_at + 160];
    assert!(
        done_block.contains("tools-done-glow"),
        "unviewed ring must pulse icon-shadow, not GtkImage box-shadow"
    );
    assert!(
        !done_block.contains("box-shadow"),
        "GtkImage box-shadow does not paint: {done_block}"
    );
    assert!(CSS.contains("image.path-done-dot"));
    assert!(CSS.contains("image.session-complete-dot"));
    assert!(CSS.contains("@keyframes tools-busy-dial"));
    assert!(CSS.contains("-gtk-icon-transform"));
    let busy_at = CSS
        .find("image.library-session-busy {")
        .expect("library-session-busy rule");
    let busy_block = &CSS[busy_at..busy_at + 160];
    assert!(
        busy_block.contains("tools-busy-dial"),
        "Ctrl+O busy icon must spin like a dial"
    );
    assert!(
        busy_block.contains("1.7s"),
        "busy dial is half the original 0.85s speed"
    );
    assert!(
        !busy_block.contains("opacity"),
        "Ctrl+O busy dial must not pulse opacity"
    );
    assert!(CSS.contains("@accent_color"));
    let folder_row = WINDOW
        .find("fn library_folder_row")
        .expect("library_folder_row");
    let folder_rest = &WINDOW[folder_row..];
    let folder_end = folder_rest
        .find("pub(crate) fn init_git_button")
        .unwrap_or(folder_rest.len());
    let folder_body = &folder_rest[..folder_end];
    assert!(
        folder_body
            .contains("library_prefix_icon(gtk::Image::from_icon_name(\"folder-symbolic\"))"),
        "folder rows must share LIBRARY_PREFIX_ICON_PX with worktree rows"
    );
    assert!(
        !body.contains("folder-git-symbolic"),
        "folder-git-symbolic is not in Adwaita and fell back to a paper glyph"
    );
    assert!(
        !body.contains("set_width_request(8)"),
        "a reserved session-dot slot leaves a gap when the dot is hidden"
    );
    assert!(!body.contains("dot_slot"));
    let icons = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/icons/hicolor");
    let color = icons.join("scalable/apps/io.github.gitmanager.GitManager.svg");
    let symbolic = icons.join("symbolic/apps/io.github.gitmanager.GitManager-symbolic.svg");
    let busy_icon = icons.join("symbolic/apps/io.github.gitmanager.GitManager-busy-symbolic.svg");
    assert!(
        color.is_file(),
        "application icon missing: {}",
        color.display()
    );
    assert!(
        symbolic.is_file(),
        "application symbolic missing: {}",
        symbolic.display()
    );
    assert!(
        busy_icon.is_file(),
        "busy dial symbolic missing: {}",
        busy_icon.display()
    );
    const COLOR: &str = include_str!(
        "../../../data/icons/hicolor/scalable/apps/io.github.gitmanager.GitManager.svg"
    );
    const SYMBOLIC: &str = include_str!(
        "../../../data/icons/hicolor/symbolic/apps/io.github.gitmanager.GitManager-symbolic.svg"
    );
    const BUSY: &str = include_str!(
        "../../../data/icons/hicolor/symbolic/apps/io.github.gitmanager.GitManager-busy-symbolic.svg"
    );
    assert!(
        COLOR.contains("fill-rule=\"evenodd\""),
        "full-color icon must be a ring (evenodd hole)"
    );
    assert!(
        !COLOR.contains("clipPath"),
        "full-color icon must not keep the window plate"
    );
    assert!(
        SYMBOLIC.contains("currentColor"),
        "symbolic icon must recolor with theme and CSS"
    );
    assert!(
        SYMBOLIC.contains("fill-rule=\"evenodd\""),
        "symbolic icon must be a ring (evenodd hole)"
    );
    assert!(BUSY.contains("currentColor"));
    assert!(
        !BUSY.contains("fill-rule=\"evenodd\""),
        "busy dial is an open ring (notch), not a closed evenodd hole"
    );
}

#[test]
fn path_done_dot_hugs_path_text() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const PROCESS: &str = include_str!("../../tools/task_notice.rs");
    assert!(
        WINDOW.contains("let path_cluster = gtk::Box::new(\n        gtk::Orientation::Horizontal,\n        task_notice::PATH_DONE_DOT_GAP_PX,"),
        "path button child must be a hugging cluster"
    );
    assert!(
        WINDOW.contains("path_done_dot_hugs_path_text()"),
        "spawn must use the hug helper so the cluster does not hexpand"
    );
    assert!(
        WINDOW.contains("path_cluster.append(&path_label)"),
        "path glyphs come first in the cluster"
    );
    assert!(
        WINDOW.contains("path_cluster.append(&path_done_dot)"),
        "done-dot sits after the path glyphs"
    );
    assert!(
        WINDOW.contains(".child(&island_stack)"),
        "path_button child is the path and notice stack"
    );
    assert!(
        !WINDOW.contains("path_host.add_overlay(&path_done_dot)"),
        "done-dot must not overlay path_host"
    );
    assert!(
        WINDOW.contains("path_host.add_overlay(&path_hint)"),
        "path hint overlay stays on path_host"
    );
    let start = WINDOW.find("let path_done_dot =").expect("path_done_dot");
    let rest = &WINDOW[start..];
    let end = rest.find("let path_cluster =").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(
        body.contains("path_done_dot_align_end()"),
        "path-done-dot halign must use the End helper: {body}"
    );
    assert!(
        body.contains("gtk::Align::End"),
        "path-done-dot sits after the path text: {body}"
    );
    assert!(
        !body.contains("set_halign(gtk::Align::Center)"),
        "path-done-dot must not stay centered on the path: {body}"
    );
    assert!(
        body.contains("path_done_dot_valign_center()"),
        "path-done-dot valign must use the Center helper: {body}"
    );
    assert!(
        body.contains("set_valign") && body.contains("gtk::Align::Center"),
        "path-done-dot sits on the same line as the path text: {body}"
    );
    assert!(
        !body.contains("gtk::Align::Start"),
        "path-done-dot must not park on the header cap: {body}"
    );
    assert!(
        !body.contains("set_margin_top(2)"),
        "path-done-dot must not use a top margin to fake the baseline: {body}"
    );
    assert!(PROCESS.contains("pub const fn path_done_dot_align_end"));
    assert!(PROCESS.contains("pub const fn path_done_dot_valign_center"));
    assert!(PROCESS.contains("pub const fn path_done_dot_hugs_path_text"));
    assert!(PROCESS.contains("fn path_label_max_width_px"));
    assert!(crate::task_notice::path_done_dot_align_end());
    assert!(crate::task_notice::path_done_dot_valign_center());
    assert!(crate::task_notice::path_done_dot_hugs_path_text());
    assert_eq!(crate::task_notice::path_label_max_width_px(240, 0), 240);
    assert_eq!(crate::task_notice::path_label_max_width_px(240, 1), 226);
    assert!(WINDOW.contains("path_label_max_width_px(PATH_BUTTON_WIDTH_PX, unseen)"));
    assert!(WINDOW.contains("set_width_request(-1)"));
    assert!(WINDOW.contains("set_max_width_chars"));
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    assert!(CSS.contains("image.path-done-dot"));
}

#[test]
fn theme_css_is_gtk_legal() {
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    for token in [
        "margin-end",
        "padding-end",
        "overflow:",
        "max-width",
        "border-inline-",
        "padding-inline-",
        "0%,",
    ] {
        assert!(!CSS.contains(token), "GTK 4.18 CssProvider rejects {token}");
    }
    let pulse = CSS
        .find("@keyframes tools-busy-pulse")
        .expect("tools-busy-pulse");
    let dial = CSS
        .find("@keyframes tools-busy-dial")
        .expect("tools-busy-dial");
    let glow = CSS
        .find("@keyframes tools-done-glow")
        .expect("tools-done-glow");
    assert!(pulse < dial && dial < glow);
    let pulse_block = &CSS[pulse..dial];
    assert!(pulse_block.contains("0% {"));
    assert!(pulse_block.contains("50% {"));
    assert!(pulse_block.contains("100% {"));
    let glow_block = &CSS[glow..];
    let glow_end = glow_block
        .find("@keyframes tools-done-halo")
        .or_else(|| glow_block.find("image.library-session-done"))
        .unwrap_or(280);
    let glow_block = &glow_block[..glow_end];
    assert!(glow_block.contains("0% {"));
    assert!(glow_block.contains("50% {"));
    assert!(glow_block.contains("100% {"));
    assert!(glow_block.contains("-gtk-icon-shadow"));
    assert!(!glow_block.contains("box-shadow"));
    let dial_block = &CSS[dial..glow];
    assert!(dial_block.contains("from {"));
    assert!(dial_block.contains("to {"));
    assert!(dial_block.contains("-gtk-icon-transform"));
}

#[test]
fn picker_and_tools_css_is_gtk_legal() {
    const PICKER: &str = include_str!("picker.rs");
    let start = PICKER
        .find("button.header-repo-path {")
        .expect("path-button CSS");
    let end = PICKER
        .find("overlay-split-view.tools-split > widget.background")
        .expect("picker CSS end");
    let css = &PICKER[start..end];
    assert!(
        !css.contains("max-width"),
        "GTK 4.18 CssProvider rejects max-width: {css}"
    );
    assert!(
        !css.lines().any(|line| line.trim().starts_with("width:")),
        "GTK 4.18 CssProvider rejects width: {css}"
    );
    assert!(css.contains("min-width: 240px"));
    assert!(css.contains("min-width: 400px"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("width_request(PATH_BUTTON_WIDTH_PX)"));
    const HOST: &str = include_str!("tools_host.rs");
    let pane = HOST.find("const TOOLS_PANE_CSS").expect("TOOLS_PANE_CSS");
    let pane_css = &HOST[pane..HOST
        .find("pub(crate) fn install_tools_pane_css")
        .expect("install")];
    assert!(
        !pane_css.contains("max-width"),
        "GTK 4.18 CssProvider rejects max-width: {pane_css}"
    );
    assert!(
        !pane_css.contains("max-height"),
        "GTK 4.18 CssProvider rejects max-height: {pane_css}"
    );
    assert!(pane_css.contains("min-width: 34px"));
    assert!(pane_css.contains("min-height: 34px"));
    assert!(
        pane_css.contains("tabbox.single-tab tab"),
        "one Tools tab must keep the selected-tab fill"
    );
    assert!(!pane_css.contains("background: none"));
}

#[test]
fn t7_ctrl_o_github_catalog_is_heading_button_not_expander() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const PICKER: &str = include_str!("library_picker.rs");
    assert!(WINDOW.contains("icon_name(\"github-symbolic\")"));
    assert!(WINDOW.contains("AccountChrome::CENTER_LABEL"));
    assert!(WINDOW.contains("\"file-versions-text\", \"library-github-catalog\""));
    assert!(WINDOW.contains("action_name(\"win.github-catalog\")"));
    assert!(WINDOW.contains("Repository Center (Ctrl+Shift+O)"));
    assert!(!WINDOW.contains("Shift+Ctrl+O"));
    assert!(PICKER.contains("fn sync_github_catalog_chrome"));
    let fill = PICKER
        .find("pub(crate) fn fill_library_github")
        .expect("fill_library_github");
    let fill_body = &PICKER[fill..fill + 280];
    assert!(
        fill_body.contains("sync_github_catalog_chrome(reload, signed_in)"),
        "catalog action must enable with the heading button: {fill_body}"
    );
    assert!(!WINDOW.contains("\"pill\", \"library-github-catalog\""));
    assert!(WINDOW.contains("fn present_github_catalog"));
    let reuse = PICKER
        .find("let reuse_host = host.is_some()")
        .expect("catalog host reuse");
    let reuse_body = &PICKER[reuse..reuse + 520];
    assert!(
        reuse_body.contains("host.set_title(github::AccountChrome::GITHUB_CENTER)"),
        "reused Preparing GitHub dialog must retitle in place: {reuse_body}"
    );
    assert!(
        reuse_body.contains("set_visible_child_name(\"catalog\")"),
        "reused dialog must crossfade to the catalog page: {reuse_body}"
    );
    assert!(WINDOW.contains("github_clone_confirm_body"));
    assert!(WINDOW.contains("clone_repository_with_progress"));
    assert!(WINDOW.contains("add_response(\"cancel\", \"Cancel\")"));
    assert!(WINDOW.contains("github_https_auth_for_fetch_push"));
    assert!(WINDOW.contains("clone_eta_copy"));
    assert!(WINDOW.contains("fn finish_github_clone_ok"));
    let finish = WINDOW
        .find("fn finish_github_clone_ok")
        .expect("finish clone");
    let finish_rest = &WINDOW[finish..];
    let finish_end = finish_rest
        .find("\npub(crate) fn ")
        .or_else(|| finish_rest.find("\nfn "))
        .expect("function after finish clone");
    let finish_body = &finish_rest[..finish_end];
    assert!(
        !finish_body.contains("load_history"),
        "finish itself does not open history: {finish_body}"
    );
    assert!(
        !finish_body.contains("github_catalog_selected"),
        "clone refresh follows the cloned slug: {finish_body}"
    );
    assert!(
        finish_body.contains("github_catalog_locals"),
        "the cloned slug is recorded locally: {finish_body}"
    );
    assert!(
        finish_body.contains("paint_github_catalog_row_cloned"),
        "successful clone must keep the selected row: {finish_body}"
    );
    let toast = finish_body.find("post_toast").expect("clone toast");
    let follow = finish_body
        .find("clone_open::finish")
        .expect("open-after hook");
    assert!(toast < follow, "open-after follows the toast");
    assert!(
        !finish_body.contains("fill_github_catalog_rows"),
        "successful clone must not rebuild the catalog list: {finish_body}"
    );
    assert!(WINDOW.contains("gtk::gdk::Key::Return"));
    assert!(WINDOW.contains("fn catalog_list_nudge"));
    let keys = PICKER
        .find("keys.connect_key_pressed")
        .expect("center keys");
    let keys_end = PICKER[keys..]
        .find("dialog.add_controller(keys)")
        .expect("controller attached");
    let keys_body = &PICKER[keys..keys + keys_end];
    assert!(
        keys_body.contains("center_keys::run_enter"),
        "Return goes through center_keys::run_enter"
    );
    assert!(keys_body.contains("glib::Propagation::Stop"));
    assert!(
        !keys_body.contains("activate_github_catalog_primary"),
        "Enter does not fall through to the row action"
    );
    assert!(WINDOW.contains("fn catalog_ensure_row_visible"));
    assert!(WINDOW.contains("gtk::gdk::Key::Up"));
    assert!(WINDOW.contains("PropagationPhase::Capture"));
    assert!(!WINDOW.contains("This uses Git credentials"));
    assert!(WINDOW.contains("hydrate_github_repos_from_disk"));
    assert!(WINDOW.contains("fn apply_github_repos_fetch"));
    assert!(WINDOW.contains("!widget.has_css_class(\"library-github-catalog\")"));
    let nav = WINDOW
        .find("library::PickerNavSection::Repositories =>")
        .expect("Repositories nav");
    let nav_body = &WINDOW[nav..nav + 720];
    let repos = nav_body
        .find("append_picker_list_nav_targets(&reload.library_list")
        .expect("repos first");
    let create = nav_body
        .find("library_create_button")
        .expect("create after repos");
    let github = nav_body
        .find("library_github_button")
        .expect("github after create");
    assert!(
        repos < create && create < github,
        "Ctrl+O keyboard cursor must start on the first repository, then Create New, then GitHub: {nav_body}"
    );
    assert!(WINDOW.contains("GITHUB_CATALOG_DIALOG_WIDTH"));
    assert!(WINDOW.contains("GITHUB_CATALOG_PREVIEW_WIDTH"));
    assert!(WINDOW.contains("GITHUB_CATALOG_SPLIT_WIDTH"));
    assert!(WINDOW.contains("GITHUB_CATALOG_ABOUT_MIN_HEIGHT"));
    assert!(WINDOW.contains("hydrate_github_catalog_about_from_disk"));
    assert!(WINDOW.contains("upsert_github_catalog_about_cache"));
    assert!(WINDOW.contains("Loading About"));
    assert!(WINDOW.contains("EllipsizeMode::End"));
    assert!(WINDOW.contains("repo_panel_view"));
    assert!(PICKER.contains("build_github_about_editor()"));
    assert!(PICKER.contains("fn toggle_catalog_about_edit"));
    assert!(PICKER.contains("fn save_catalog_about"));
    assert!(PICKER.contains("save_worktree_about"));
    assert!(PICKER.contains("save_cloud_about"));
    assert!(!PICKER.contains("present_github_about_edit"));
    assert!(WINDOW.contains("\"change-github-about-frame\""));
    assert!(WINDOW.contains("\"change-github-about-box\""));
    assert!(WINDOW.contains("SelectionMode::Single"));
    assert!(WINDOW.contains("Select a repository"));
    assert!(WINDOW.contains("fn paint_github_catalog_preview"));
    assert!(WINDOW.contains("fn refresh_github_catalog_about"));
    assert!(!WINDOW.contains("fn refresh_github_catalog_update"));
    assert!(WINDOW.contains("fn mount_repo_panel"));
    assert!(!WINDOW.contains("open_row.append(&pull_push)"));
    assert!(WINDOW.contains("library-github-push"));
    assert!(!source_has_ident(WINDOW, "GITHUB_CATALOG_OPEN"));
    assert!(WINDOW.contains("GITHUB_CATALOG_CLONE"));
    assert!(WINDOW.contains("GITHUB_CATALOG_CHECKING"));
    assert!(WINDOW.contains("GITHUB_CATALOG_REFRESHING"));
    assert!(WINDOW.contains("fn begin_github_catalog_refresh_progress"));
    assert!(WINDOW.contains("refresh_spin.start()"));
    assert!(WINDOW.contains("GITHUB_CATALOG_REFRESH_ICON"));
    assert!(PICKER.contains("GITHUB_CATALOG_REFRESH_ICON"));
    assert!(WINDOW.contains(".editable(false)"));
    assert!(WINDOW.contains(".cursor_visible(false)"));
    assert!(WINDOW.contains(".child(&view)"));
    assert!(!PICKER.contains("host.add_overlay(&refresh_bar)"));
    assert!(WINDOW.contains("gtk::Spinner"));
    assert!(PICKER.contains("github_catalog_row_subtitle"));
    assert!(PICKER.contains("github_catalog_row_suffix_icon"));
    assert!(PICKER.contains("row_open_button"));
    assert!(WINDOW.contains("GITHUB_CATALOG_OPEN_ICON"));
    assert!(PICKER.contains("css_classes([\"flat\", \"circular\", \"repo-row-clone\"])"));
    assert!(WINDOW.contains("library-github-pull-push"));
    assert!(PICKER.contains("center_keys::run_enter"));
    assert!(PICKER.contains("Key::Return"));
    assert!(PICKER.contains("fn toggle_github_catalog"));
    assert!(PICKER.contains("fn catalog_dismiss_key"));
    assert!(PICKER.contains("Key::Escape"));
    assert!(WINDOW.contains("toggle_github_catalog(&reload)"));
    assert!(PICKER.contains("center_keys::run_enter"));
    assert!(!PICKER.contains("github_catalog_confirm_slug"));
    assert!(PICKER.contains("fn restore_catalog_scroll"));
    assert!(PICKER.contains("github_catalog_row_quiet"));
    assert!(WINDOW.contains("github_catalog_rows_same"));
    assert!(WINDOW.contains("fill_github_catalog_rows(reload, &list, &empty, false)"));
    assert!(WINDOW.contains("fill_github_catalog_rows(reload, &list, &empty, true)"));
    let catalog_row = PICKER
        .find("pub(crate) fn library_github_repo_row")
        .expect("catalog row");
    let catalog_row_end = PICKER[catalog_row..]
        .find("\npub(crate) fn paint_github_catalog_row_cloned")
        .expect("cloned paint after row");
    let catalog_row_body = &PICKER[catalog_row..catalog_row + catalog_row_end];
    assert!(
        catalog_row_body.contains("set_catalog_row_push_highlight"),
        "rows with commits to push must light up: {catalog_row_body}"
    );
    assert!(
        catalog_row_body.contains("paint_bound_list_icon"),
        "a cloned catalog row paints icon.svg on the prefix"
    );
    assert!(
        catalog_row_body.contains("catalog_list_icon"),
        "catalog rows use the larger list mark, not the 16px Ctrl+O prefix"
    );
    assert!(
        !catalog_row_body.contains("library_prefix_icon"),
        "catalog rows must not use the Ctrl+O prefix size"
    );
    let local_row = PICKER
        .find("fn catalog_unlinked_row")
        .expect("unlinked row");
    let local_body = &PICKER[local_row..local_row + 700];
    assert!(
        local_body.contains("catalog_list_icon"),
        "Open now and Local rows use the larger list mark"
    );
    assert!(
        local_body.contains(".activatable(false)"),
        "Open now and Local rows select without opening"
    );
    assert!(
        !PICKER.contains("local_list.connect_row_activated"),
        "a Local row click must not open the repository"
    );
    assert!(catalog_row_body.contains("local_path.as_ref()"));
    assert!(PICKER.contains("fn refresh_catalog_list_icons"));
    assert!(PICKER.contains("catalog_local_mark"));
    assert!(PICKER.contains("paint_bound_list_icon(&mark, workdir, fallback)"));
    assert!(
        PICKER.contains("action.has_css_class(\"library-github-local\")"),
        "an unlinked Open now or Local row falls back to the app icon"
    );
    assert!(
        !catalog_row_body.contains("GITHUB_CATALOG_PULL_PUSH"),
        "Pull / Push stays on the details pane: {catalog_row_body}"
    );
    let dispatch = WINDOW
        .find("pub(crate) fn dispatch_repo_panel")
        .expect("shared dispatcher");
    let dispatch_end = WINDOW[dispatch..]
        .find("\n#[cfg(test)]")
        .expect("tests after dispatcher");
    let dispatch_body = &WINDOW[dispatch..dispatch + dispatch_end];
    assert!(
        dispatch_body.contains("confirm_push_path"),
        "Push uses the panel path: {dispatch_body}"
    );
    assert!(dispatch_body.contains("confirm_github_clone"));
    assert!(dispatch_body.contains("confirm_clone_archive"));
    assert!(dispatch_body.contains("open_panel_on_github"));
    assert!(
        !dispatch_body.contains("open_catalog_worktree"),
        "opening a repository is not a card action"
    );
    assert!(dispatch_body.contains("run_github_sync_pull"));
    assert!(dispatch_body.contains("present_archive_for_path"));
    assert!(
        !PICKER.contains("fn classify_catalog_pull_push"),
        "Center paint does not classify with git"
    );
    assert!(!PICKER.contains("fn paint_catalog_pull_push_label"));
    assert!(!PICKER.contains("arm_catalog_push_confirm"));
    assert!(!include_str!("../../github/panel.rs").contains("CONFIRM_PUSH"));
    assert!(!PICKER.contains("pane.open.remove_css_class(\"suggested-action\")"));
    const FACTS: &str = include_str!("center_panel.rs");
    let facts = FACTS
        .find("pub(crate) fn center_repo_facts")
        .expect("center facts");
    let facts_end = FACTS[facts..]
        .find("\npub(crate) fn ")
        .expect("after facts");
    let facts_body = &FACTS[facts..facts + facts_end];
    assert!(
        !facts_body.contains("git::"),
        "center facts do not call git: {facts_body}"
    );
    assert!(facts_body.contains("github_sync_plan"));
    assert!(PICKER.contains("fn close_github_catalog"));
    assert!(PICKER.contains("github_catalog_initial_slug"));
    assert!(PICKER.contains("github_catalog_show_local_row"));
    assert!(PICKER.contains("fn paint_github_catalog_local"));
    assert!(PICKER.contains("build_repo_card"));
    assert!(!PICKER.contains("create_fields.set_visible"));
    assert!(!PICKER.contains("page.append(&create_fields)"));
    assert!(WINDOW.contains("present_publish_dialog"));
    const PUBLISH: &str = include_str!("publish_dialog.rs");
    assert!(PUBLISH.contains("fn present_publish_dialog"));
    assert!(PUBLISH.contains(".title(\"Name\")"));
    assert!(PUBLISH.contains(".title(\"Owner\")"));
    assert!(PUBLISH.contains(".title(\"About\")"));
    assert!(PUBLISH.contains(".title(\"Private\")"));
    assert!(PUBLISH.contains(".title(\"License\")"));
    assert!(PUBLISH.contains("prepare_publish_license"));
    const WATCH: &str = include_str!("repo_watch.rs");
    assert!(WATCH.contains("present_publish_dialog"));
    assert!(
        !WATCH.contains("present_github_create"),
        "Push Commit morph uses the shared publish dialog"
    );
    const CREATE_HOME: &str = include_str!("github_home.rs");
    let create_body = CREATE_HOME
        .find("pub(crate) fn do_github_create")
        .expect("create");
    let create_slice = &CREATE_HOME[create_body..];
    let prepare_at = create_slice
        .find("prepare_publish_license")
        .expect("license file before push");
    let launch_at = create_slice
        .find("launch_github_create_and_push")
        .expect("launch after license");
    assert!(
        prepare_at < launch_at,
        "LICENSE is written before the create request and the push"
    );
    assert!(CREATE_HOME.contains("fn present_github_create"));
    assert!(CREATE_HOME.contains("present_github_catalog(reload)"));
    assert!(!CREATE_HOME.contains("heading(\"Create GitHub repository\")"));
    assert!(
        WINDOW.contains("GITHUB_CATALOG_CREATE_PUSH"),
        "Create & Push stays on the card slot"
    );
    assert!(
        !PICKER.contains("GITHUB_CATALOG_CREATE_PUSH"),
        "a Center row does not carry Create & Push"
    );
    assert!(PICKER.contains("library-github-local"));
    assert!(PICKER.contains("fn catalog_local_key"));
    assert!(PICKER.contains("github_catalog_opened_slug"));
    assert!(PICKER.contains("github_catalog_dialog.borrow_mut().take()"));
    assert!(PICKER.contains("fn catalog_selected_slug"));
    assert!(
        !PICKER.contains("if let Some(slug) = reload.github_catalog_selected.borrow().clone()"),
        "Open must drop the selection Ref before close"
    );
    const CHROME: &str = include_str!("../../github/chrome.rs");
    assert!(CHROME.contains("fn github_catalog_initial_slug"));
    assert!(CHROME.contains("object-select-symbolic"));
    assert!(CHROME.contains("folder-download-symbolic"));
    assert!(CHROME.contains("github_catalog_update_check_is_allowed"));
    assert!(CHROME.contains("Checking for updates"));
    assert!(CHROME.contains("Pull complete."));
    assert!(!CHROME.contains("GithubCatalogPrimary::Fetch"));
    assert!(PICKER.contains("suffixes.append(&mark)"));
    assert!(PICKER.contains("suffixes.append(&hint)"));
    assert!(PICKER.contains("snapshot_library_row"));
    assert!(!PICKER.contains("prefixes.append(&mark)"));
    assert!(!PICKER.contains(".title(\"GitHub\")"));
    let present = PICKER
        .find("pub(crate) fn present_github_catalog")
        .expect("present catalog");
    let present_end = PICKER[present..]
        .find("fn catalog_list_nudge")
        .expect("nudge after present");
    let present_body = &PICKER[present..present + present_end];
    assert!(
        !present_body.contains("pull_upstream"),
        "opening the catalog must not pull: {present_body}"
    );
    assert!(
        !present_body.contains("present_github_create"),
        "opening the catalog must not create a repository: {present_body}"
    );
    assert!(PICKER.contains("clone_refresh::fetch_and_pull_and_refresh"));
    assert!(!PICKER.contains("fn run_github_catalog_fetch"));
    let request_check = PICKER
        .find("fn request_github_catalog_sync_check")
        .expect("catalog view check gate");
    let request_end = PICKER[request_check..]
        .find("\nfn start_github_catalog_sync_check")
        .expect("start after request");
    let request_body = &PICKER[request_check..request_check + request_end];
    assert!(request_body.contains("GithubNetworkReason::FirstEnter"));
    assert!(!request_body.contains("GithubNetworkReason::PickerOpen"));
    assert!(!request_body.contains("GithubNetworkReason::Timer"));
    let sync_check = PICKER
        .find("fn start_github_catalog_sync_check")
        .expect("one catalog view check");
    let sync_check_end = PICKER[sync_check..]
        .find("\nfn apply_github_catalog_sync_check")
        .expect("apply after catalog view check");
    let sync_check_body = &PICKER[sync_check..sync_check + sync_check_end];
    assert!(
        sync_check_body.contains("git::catalog_sync_facts_counted"),
        "viewing one repository checks that tip: {sync_check_body}"
    );
    assert!(
        PICKER.contains("fn refresh_github_remote_status"),
        "Refresh must re-check the open worktree and the viewed clone"
    );
    assert!(PICKER.contains("refresh_github_sync_check_now(reload, true)"));
    assert!(
        WINDOW.matches("refresh_github_remote_status").count() >= 3,
        "the catalog button and the refresh action both re-check"
    );
    assert!(sync_check_body.contains("std::thread::spawn"));
    assert!(
        !present_body.contains("catalog_sync_facts_counted"),
        "opening the catalog must not ls-remote every row: {present_body}"
    );
    assert!(
        !present_body.contains("start_github_catalog_sync_check"),
        "opening the catalog must not start the view check: {present_body}"
    );
    assert!(!PICKER.contains("catalog_details_primary"));
    assert!(include_str!("../../github/panel.rs").contains("fn repo_panel_view"));
    assert!(
        !PICKER.contains("git::catalog_update_need_for_path"),
        "the view check uses catalog_sync_facts_for_path"
    );
    assert!(PICKER.contains("sync_toast"));
    assert!(PICKER.contains("fn present_github_catalog_pull_conflicts"));
    assert!(PICKER.contains("fn present_github_catalog_pull_dirty"));
    assert!(PICKER.contains("GITHUB_CATALOG_PULL_RESOLVE"));
    assert!(PICKER.contains("GITHUB_CATALOG_PULL_DIRTY_HEADING"));
    assert!(PICKER.contains("GITHUB_CATALOG_PULL_DIRTY_WIDTH"));
    let dirty = PICKER
        .find("fn present_github_catalog_pull_dirty")
        .expect("dirty dialog");
    let dirty_end = PICKER[dirty..]
        .find("fn present_github_catalog_pull_assist")
        .expect("assist after dirty");
    let dirty_body = &PICKER[dirty..dirty + dirty_end];
    assert!(
        dirty_body.contains("adw::Dialog::builder()"),
        "Cannot pull must not use AlertDialog (it caps width at ~300sp): {dirty_body}"
    );
    assert!(dirty_body.contains("follows_content_size(false)"));
    assert!(dirty_body.contains("GITHUB_CATALOG_PULL_DIRTY_WIDTH"));
    assert!(dirty_body.contains("undo_path_list"));
    assert!(dirty_body.contains("title-2"));
    assert!(dirty_body.contains("set_default_widget"));
    assert!(dirty_body.contains("open.grab_focus()"));
    assert!(
        !dirty_body.contains("github_catalog_pull_conflicts_paths"),
        "Cannot pull files must be a list like Undo last commit: {dirty_body}"
    );
    assert!(dirty_body.contains("continue_label"));
    assert!(dirty_body.contains("on_continue"));
    assert!(
        !dirty_body.contains("GITHUB_CATALOG_PULL_OPEN"),
        "Cannot pull continue label is a parameter: {dirty_body}"
    );
    assert!(
        !dirty_body.contains("open_github_catalog_local"),
        "Cannot pull continue is a callback: {dirty_body}"
    );
    let apply = PICKER
        .find("fn apply_github_catalog_pull")
        .expect("apply catalog pull");
    let apply_end = PICKER[apply..]
        .find("fn present_github_catalog_pull_conflicts")
        .expect("conflicts after apply");
    let apply_body = &PICKER[apply..apply + apply_end];
    assert!(
        apply_body.contains("GITHUB_CATALOG_PULL_STAGE"),
        "catalog Cannot pull continue is Stage for commit: {apply_body}"
    );
    assert!(
        apply_body.contains("stage_dirty_worktree_for_commit"),
        "catalog Cannot pull stages and does not open Repository Center: {apply_body}"
    );
    assert!(
        apply_body.contains("present_github_catalog_merge_followup"),
        "an open merge must not always open Resolve conflicts: {apply_body}"
    );
    assert!(
        !apply_body.contains("open_github_catalog_local"),
        "dirty pull must not open the catalog worktree: {apply_body}"
    );
    let conflicts = PICKER
        .find("fn present_github_catalog_pull_conflicts")
        .expect("conflicts presenter");
    let conflicts_end = PICKER[conflicts..]
        .find("fn present_github_catalog_pull_dirty")
        .expect("dirty after conflicts");
    let conflicts_body = &PICKER[conflicts..conflicts + conflicts_end];
    assert!(conflicts_body.contains("open_github_catalog_local"));
    let assist = PICKER
        .find("fn present_github_catalog_pull_assist")
        .expect("assist dialog");
    let assist_end = PICKER[assist..]
        .find("fn open_github_catalog_local")
        .expect("open local after assist");
    let assist_body = &PICKER[assist..assist + assist_end];
    assert!(assist_body.contains("on_continue"));
    assert!(
        !assist_body.contains("open_github_catalog_local"),
        "conflict assist continue is a callback: {assist_body}"
    );
    assert!(!PICKER.contains("GITHUB_SYNC_REVIEW_CHANGES"));
    assert_eq!(crate::github::GITHUB_CATALOG_PULL_STAGE, "Stage for commit");
    assert!(CHROME.contains("GITHUB_CATALOG_PULL_STAGE"));
    assert!(CHROME.contains("\"Stage for commit\""));
    assert!(CHROME.contains("Pull left conflicts"));
    assert!(CHROME.contains("fn merge_open_followup"));
    assert!(
        !CHROME.contains("Merge in progress"),
        "a discarded merge must not ask the user to commit it"
    );
    assert!(CHROME.contains("dirty worktree"));
    assert!(!PICKER.contains("github_picker_group_starts_collapsed"));
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    assert!(!CSS.contains("row.library-github-cloned"));
    assert!(CSS.contains(".boxed-list > row.library-github-push"));
    assert!(CSS.contains("row.library-github-push image.library-github-catalog-mark"));
    assert!(CSS.contains("button.library-github-catalog {"));
    assert!(CSS.contains("min-height: 34px"));
    assert!(CSS.contains("button.library-github-catalog image"));
    assert!(CSS.contains("image.library-github-mark"));
    let list_mark = CSS
        .find("image.library-github-catalog-mark,")
        .expect("catalog list mark");
    let list_mark_block = &CSS[list_mark..];
    let list_mark_end = list_mark_block.find('}').expect("list mark close");
    let list_mark_body = &list_mark_block[..list_mark_end];
    assert!(list_mark_body.contains("library-github-local-mark"));
    assert!(list_mark_body.contains("library-archive-mark"));
    assert!(list_mark_body.contains("-gtk-icon-size: 32px"));
    assert!(!list_mark_body.contains("40px"));
    assert!(CSS.contains("color: @theme_fg_color"));
    assert!(WINDOW.contains("library::cache::library_github_needs_sync"));
    assert!(WINDOW.contains("fn sync_library_github_heading_pulse"));
    assert!(WINDOW.contains("add_css_class(\"library-github-sync\")"));
    assert!(CSS.contains("image.library-github-mark.library-github-sync"));
    assert!(CSS.contains("button.library-github-catalog.library-github-sync image"));
    let mark_sync = CSS
        .find("image.library-github-mark.library-github-sync {")
        .expect("library-github-sync mark rule");
    let mark_sync_block = &CSS[mark_sync..];
    let mark_sync_end = mark_sync_block
        .find('}')
        .expect("library-github-sync mark close");
    let mark_sync_body = &mark_sync_block[..mark_sync_end];
    assert!(mark_sync_body.contains("@accent_color"));
    assert!(mark_sync_body.contains("tools-done-glow"));
    assert!(mark_sync_body.contains("3s"));
    assert!(!mark_sync_body.contains("1.5s"));
}

#[test]
fn ctrl_shift_n_create_new_only_while_repository_list_is_open() {
    assert_eq!(
        ctrl_shift_n_target(true, true, true),
        Some(CtrlShiftN::CreateRepository)
    );
    assert_eq!(
        ctrl_shift_n_target(true, false, false),
        Some(CtrlShiftN::CreateRepository)
    );
    assert_eq!(
        ctrl_shift_n_target(false, true, true),
        Some(CtrlShiftN::NewFolder)
    );
    assert_eq!(ctrl_shift_n_target(false, false, true), None);
    assert_eq!(ctrl_shift_n_target(false, true, false), None);
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("label(\"Create New\")"));
    assert!(WINDOW.contains("icon_name(\"folder-new-symbolic\")"));
    assert!(WINDOW.contains("\"library-create-repository\""));
    assert!(WINDOW.contains("Create New (Ctrl+Shift+N)"));
    assert!(WINDOW.contains("library_heading_row.append(&library_create_button)"));
    assert!(WINDOW.contains("library_heading_row.append(&library_github_button)"));
    let heading = WINDOW
        .find("library_heading_row.append(&library_heading)")
        .expect("heading");
    let create = WINDOW
        .find("library_heading_row.append(&library_create_button)")
        .expect("create button");
    let github = WINDOW
        .find("library_heading_row.append(&library_github_button)")
        .expect("github button");
    assert!(
        heading < create && create < github,
        "Create New sits to the left of GitHub"
    );
    assert!(WINDOW.contains("fn prompt_library_create_repository"));
    assert!(WINDOW.contains("CREATE_REPOSITORY_BODY"));
    assert!(WINDOW.contains("The folder is created in the repository folder."));
    assert!(WINDOW.contains("Choose a repository folder first."));
    let prompt = WINDOW
        .find("pub(crate) fn prompt_library_create_repository")
        .expect("prompt");
    let prompt_end = WINDOW[prompt..]
        .find("pub(crate) const GIT_IDENTITY_INIT_BODY")
        .expect("identity const after prompt");
    let prompt_body = &WINDOW[prompt..prompt + prompt_end];
    assert!(prompt_body.contains("library::create_repository_folder"));
    assert!(prompt_body.contains("confirm_init_git"));
    assert!(prompt_body.contains("grab_focus"));
    let chord = WINDOW.find("fn ctrl_shift_n_target").expect("chord");
    let activate = WINDOW[chord..]
        .find("tree_new_folder.connect_activate")
        .expect("new folder action");
    let action = &WINDOW[chord + activate..chord + activate + 900];
    assert!(action.contains("tree_files_active"));
    assert!(action.contains("ctrl_shift_n_target"));
    assert!(action.contains("CtrlShiftN::CreateRepository"));
    assert!(action.contains("prompt_library_create_repository"));
    assert!(action.contains("CtrlShiftN::NewFolder"));
    assert!(action.contains("prompt_tree_create"));
    const CHROME: &str = include_str!("../chrome.rs");
    let general_start = CHROME.find("title(\"General\")").expect("general");
    let general = &CHROME[general_start..CHROME.find("title(\"GitHub\")").unwrap_or(CHROME.len())];
    assert!(general.contains("Create New"));
    assert!(general.contains("<Ctrl><Shift>n"));
    let files = CHROME.find("title(\"Files\")").expect("files");
    assert!(CHROME[files..].contains("New folder"));
}

#[test]
fn tools_busy_uses_tiocgpgrp_like_gnome_terminal() {
    const PROCESS: &str = include_str!("../../host/linux/common/tools/process.rs");
    const NOTICE: &str = include_str!("../../tools/task_notice.rs");
    assert!(PROCESS.contains("TIOCGPGRP"));
    assert!(PROCESS.contains("parse_proc_stat"));
    assert!(PROCESS.contains("tpgid"));
    assert!(PROCESS.contains("fg_program_is_busy"));
    assert!(PROCESS.contains("argv_is_grok_turn_inhibit"));
    assert!(PROCESS.contains("agent turn in progress"));
    assert!(PROCESS.contains("TOOLS_OUTPUT_BUSY_MS"));
    assert!(PROCESS.contains("pty_foreground_is_busy"));
    const HOST: &str = crate::window::WINDOW_ORACLE;
    assert!(HOST.contains("fn probe_tools_busy"));
    assert!(HOST.contains("tab_command_is_busy"));
    assert!(HOST.contains("tools-session-busy"));
    assert!(HOST.contains("fn collect_tools_busy_repos"));
    assert!(HOST.contains("fn notify_tools_tasks_complete"));
    assert!(HOST.contains("fn mark_tools_task_viewed"));
    assert!(HOST.contains("path-done-dot"));
    assert!(HOST.contains("library_session_halo(&icon)"));
    assert!(HOST.contains("session_complete_dot()"));
    assert!(HOST.contains("tools_session_activate"));
    assert!(HOST.contains("TASK_COMPLETE_SOUND"));
    assert!(NOTICE.contains("should_notify_task_complete"));
    assert!(NOTICE.contains("session_complete_dot_visible"));
}

#[test]
fn finished_clone_opens_only_when_asked() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let finish = WINDOW
        .find("fn finish_github_clone_ok")
        .expect("finish clone");
    let finish_rest = &WINDOW[finish..];
    let finish_end = finish_rest
        .find("\npub(crate) fn ")
        .or_else(|| finish_rest.find("\nfn "))
        .expect("function after finish clone");
    let body = &finish_rest[..finish_end];
    assert!(!body.contains("load_history"));
    assert!(!body.contains("github_catalog_selected"));
    assert!(body.contains("paint_github_catalog_row_cloned"));
    assert!(body.contains("github_catalog_locals"));
    let toast = body.find("post_toast").expect("clone toast");
    let follow = body.find("clone_open::finish").expect("open-after hook");
    assert!(toast < follow, "open-after follows the toast");
    let open = include_str!("clone_open.rs");
    let tests_at = open.find("\n#[cfg(test)]").expect("tests");
    let prod = &open[..tests_at];
    let when = prod
        .find("fn open_when_selected")
        .expect("open when selected");
    let when_end = prod[when..]
        .find("\nfn ")
        .expect("after open when selected");
    let when_body = &prod[when..when + when_end];
    let gate = when_body.find("open_after_clone(").expect("gate");
    let go = when_body.find("open_row_path").expect("open");
    assert!(gate < go);
    assert_eq!(prod.matches("open_row_path").count(), 1);
}

#[test]
fn center_enter_has_one_path() {
    const PICKER: &str = include_str!("library_picker.rs");
    let keys = PICKER
        .find("keys.connect_key_pressed")
        .expect("center keys");
    let keys_end = PICKER[keys..]
        .find("dialog.add_controller(keys)")
        .expect("controller attached");
    let body = &PICKER[keys..keys + keys_end];
    let ret = body.find("gtk::gdk::Key::Return").expect("Return");
    let run = body.find("center_keys::run_enter").expect("run_enter");
    let stop = body[run..].find("Propagation::Stop").expect("Stop");
    assert!(ret < run && run < run + stop);
    assert!(!body.contains("activate_github_catalog_primary"));
    assert!(!body.contains("dispatch_center_enter"));
    let keys_mod = include_str!("center_keys.rs");
    let run_at = keys_mod.find("fn run_enter").expect("run_enter");
    let run_end = keys_mod[run_at..]
        .find("\npub(crate) fn footer_key")
        .expect("after run_enter");
    let run_body = &keys_mod[run_at..run_at + run_end];
    let card = run_body.find("CenterEnter::CardButton").expect("card");
    let dispatch = run_body.find("dispatch_center_enter").expect("dispatch");
    assert_eq!(run_body.matches("dispatch_center_enter").count(), 1);
    assert!(card < dispatch);
    let center = include_str!("center_panel.rs");
    let enter = center
        .find("fn dispatch_center_enter")
        .expect("center enter");
    let enter_body = &center[enter..enter + 700];
    assert!(
        enter_body.contains("idle_add_local_once"),
        "Enter defers the card action: {enter_body}"
    );
}

#[test]
fn history_expander_disables_markup_before_subtitle() {
    const SRC: &str = include_str!("history_list.rs");
    let start = SRC.find("fn commit_expander").expect("commit_expander");
    let rest = &SRC[start..];
    let end = rest.find("\n    let commit_id").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains(".use_markup(false)"));
    assert!(
        !body.contains(".subtitle("),
        "gtk-rs builder applies subtitle at construct while use-markup is still true: {body}"
    );
    assert!(body.contains("set_subtitle(history_expander_subtitle"));
    assert!(
        !body.contains("markup_escape_text"),
        "escape + use-markup false shows &amp;: {body}"
    );
}

#[test]
fn github_sync_account_primary_t11_t14() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    const FILES: &str = include_str!("files_changes.rs");
    const HOME: &str = include_str!("github_home.rs");
    const WATCH: &str = include_str!("repo_watch.rs");
    const TREE: &str = include_str!("../../host/linux/common/ui/files_tree.rs");
    const CHROME: &str = include_str!("../../github/chrome.rs");
    assert!(include_str!("repo_facts.rs").contains("github_sync_plan"));
    assert!(FILES.contains("github_clean_account_visible"));
    assert!(FILES.contains("commits_page.append(&undo_bar)"));
    assert!(!FILES.contains("github_body.append(&undo_bar)"));
    assert!(FILES.contains("github_account_auto"));
    assert!(CHROME.contains("fn github_clean_account_visible"));
    assert!(FILES.contains("repo_panel_view"));
    assert!(FILES.contains("classify_repo_sync"));
    assert!(FILES.contains("action_name(\"win.show-github-account\")"));
    assert!(FILES.contains("AccountChrome::REPOSITORY_MANAGEMENT"));
    assert!(FILES.contains("Repository Management (Ctrl+Shift+G)"));
    assert!(FILES.contains("pan-down-symbolic"));
    assert!(FILES.contains("pan-up-symbolic"));
    assert!(FILES.contains("fn github_account_retracts"));
    assert!(TREE.contains("github_account_retracts"));
    assert!(FILES.contains("github_account_bar_visible(repo_open)"));
    assert!(WINDOW.contains("fn mount_repo_panel"));
    assert!(!FILES.contains("action_name(\"win.github-catalog\")"));
    assert!(HOME.contains("mount_repo_panel"));
    assert!(!HOME.contains("account_page.append(&cover_sign_in)"));
    assert!(HOME.contains("build_repo_card"));
    let panel = include_str!("repo_panel.rs");
    let sign_at = panel.find("slot.append(&sign_in)").expect("sign-in");
    let push_at = panel.find("slot.append(&row)").expect("primary");
    assert!(sign_at < push_at, "sign-in is built before the primary");
    assert!(panel.contains("file-versions-text"));
    assert!(panel.contains("library-github-pull-push"));
    assert!(!panel.contains("\"pill\""));
    assert!(include_str!("../../github/panel.rs").contains("Local Folder"));
    assert!(panel.contains("Open Link:"));
    assert!(HOME.contains("let show = repo_open"));
    assert!(HOME.contains("show && signed_in && repo.is_some()"));
    assert!(!FILES.contains("github_account.set_active"));
    assert!(panel.contains("GITHUB_CATALOG_CHECKING"));
    assert!(CHROME.contains("Checking for updates"));
    assert!(CHROME.contains("\"Pull\""));
    assert!(include_str!("../../github/panel.rs").contains("All commits Pushed"));
    assert!(FILES.contains("All commits Pushed"));
    assert!(!CHROME.contains("All commits are Pushed"));
    assert!(!FILES.contains("All commits are Pushed"));
    assert!(panel.contains("face.set_child(Some(&primary))"));
    assert!(panel.contains("row.append(&face)"));
    assert!(panel.contains(".hexpand(true)"));
    assert!(HOME.contains("mount_repo_panel"));
    assert!(!HOME.contains("account_actions.append(&publish_pull)"));
    assert!(!HOME.contains("github_home_action_button(\"Pull\""));
    let open = FILES
        .find("pub(crate) fn set_github_account_open")
        .expect("set_github_account_open");
    let open_end = FILES[open..]
        .find("\nfn bind_github_account")
        .expect("bind after open");
    let open_body = &FILES[open..open + open_end];
    assert!(
        open_body.contains("refresh_github_sync_check"),
        "cover open starts the account check: {open_body}"
    );
    assert!(
        open_body.contains("deselect_change_file_preview"),
        "Repository Management clears the file preview"
    );
    assert!(open_body.contains("clear_account_push_default"));
    assert!(open_body.contains("arm_account_push_default(reload, true)"));
    assert!(FILES.contains("window.set_default_widget(Some(&button))"));
    assert!(FILES.contains("Priority::LOW"));
    assert!(FILES.contains("button.grab_focus()"));
    assert!(panel.contains(".receives_default(true)"));
    assert!(HOME.contains(".receives_default(false)"));
    let account = TREE
        .find("fn apply_github_account")
        .expect("apply_github_account");
    let account_body = &TREE[account..account + 900];
    assert!(
        account_body.contains("arm_account_push_default(reload, true)"),
        "Ctrl+Shift+G makes Push the Enter button"
    );
    let account_keys = WINDOW
        .find("pub(crate) fn handle_changes_sidebar_key")
        .expect("changes keys");
    let account_keys_body = &WINDOW[account_keys..account_keys + 2200];
    assert!(
        account_keys_body.contains("SidebarKey::Activate"),
        "Enter while Repository Management is open"
    );
    assert!(
        account_keys_body.contains("button.emit_clicked()"),
        "Enter runs Push: {account_keys_body}"
    );
    let commit = WATCH.find("Created a local commit.").expect("commit toast");
    let commit_body = &WATCH[commit..commit + 400];
    assert!(
        commit_body.contains("deselect_change_file_preview"),
        "a commit clears the file preview"
    );
    let check = HOME
        .find("pub(crate) fn refresh_github_sync_check")
        .expect("refresh_github_sync_check");
    let check_end = HOME[check..]
        .find("\nfn apply_github_sync_check")
        .expect("apply after refresh");
    let check_body = &HOME[check..check + check_end];
    assert!(check_body.contains("git::catalog_sync_facts_counted"));
    assert!(check_body.contains("std::thread::spawn"));
    assert!(check_body.contains("GithubNetworkReason::FirstEnter"));
    assert!(!check_body.contains("GithubNetworkReason::ModeEnter"));
    let login_gate = check_body
        .find("login.trim().is_empty()")
        .expect("signed-out account check returns before ls-remote");
    let spawn_at = check_body
        .find("std::thread::spawn")
        .expect("account check spawn");
    assert!(
        login_gate < spawn_at,
        "signed-out cover open must return before ls-remote"
    );
    let signed_out = HOME
        .find("GitHubHomeCopy::SignedOut")
        .expect("signed-out home");
    let signed_in = HOME[signed_out..]
        .find("GitHubHomeCopy::SignedIn")
        .expect("signed-in home");
    let signed_out_body = &HOME[signed_out..signed_out + signed_in];
    assert!(signed_out_body.contains("sync_github_about_chrome(reload, false)"));
    let tab = TREE.find("fn apply_github_tab").expect("apply_github_tab");
    let tab_end = TREE[tab..]
        .find("\nfn apply_github_account")
        .expect("account after tab");
    let tab_body = &TREE[tab..tab + tab_end];
    assert!(tab_body.contains("set_github_account_open(reload, false)"));
    assert!(
        tab_body.contains("arm_account_push_default(reload, true)"),
        "Ctrl+2 on a clear page focuses Push for Enter"
    );
    assert!(
        !tab_body.contains("catalog_update_need_for_path"),
        "Ctrl+2 must not ls-remote: {tab_body}"
    );
    assert!(
        !tab_body.contains("refresh_github_sync_check"),
        "Ctrl+2 must not start the account check: {tab_body}"
    );
    assert!(
        !WINDOW.contains("activate_github_tab(&reload);\n            refresh_github_sync_check")
    );
    let apply = WATCH
        .find("fn apply_github_sync_continue")
        .expect("apply_github_sync_continue");
    let apply_end = WATCH[apply..]
        .find("\npub(crate) fn present_push_confirm")
        .unwrap_or(WATCH.len() - apply);
    let apply_body = &WATCH[apply..apply + apply_end];
    assert!(
        apply_body.contains("sync_toast"),
        "Pull success names the repository: {apply_body}"
    );
    assert!(
        apply_body.contains("present_github_sync_merge_followup"),
        "an open merge must not always open Resolve conflicts: {apply_body}"
    );
    assert!(
        WATCH.contains("resume_pull_after_merge_commit"),
        "committing a resolved merge must pull again"
    );
    assert!(
        !apply_body.contains("push_current_branch"),
        "Pull success must not auto-push: {apply_body}"
    );
    let push = WATCH
        .find("fn confirm_push_existing")
        .expect("confirm_push_existing");
    let push_end = WATCH[push..]
        .find("fn present_github_sync_conflicts")
        .expect("conflicts after push existing");
    let push_body = &WATCH[push..push + push_end];
    assert!(
        push_body.contains("execute_push"),
        "a push with no conflict runs without a confirm dialog: {push_body}"
    );
    assert!(
        !push_body.contains("present_push_confirm"),
        "a push with no conflict must not open the confirm dialog: {push_body}"
    );
    assert!(
        push_body.contains("present_github_catalog_pull_conflicts"),
        "a catalog push that is behind must use the conflict dialog: {push_body}"
    );
    assert!(push_body.contains("run_github_catalog_pull"));
    assert!(!push_body.contains("force"));
    assert!(WATCH.contains("git::push_action(&readiness)"));
    assert!(!WATCH.contains("PushAction::Force"));
}

#[test]
fn git_identity_dialog_is_shared_name_email_form() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn present_git_identity_dialog"));
    assert!(WINDOW.contains("GIT_IDENTITY_INIT_BODY"));
    assert!(WINDOW.contains("GIT_IDENTITY_REPO_BODY"));
    let init = WINDOW
        .find("pub(crate) fn confirm_init_git")
        .expect("confirm_init_git");
    let init_end = WINDOW[init..]
        .find("pub(crate) fn present_git_identity_dialog")
        .expect("dialog after init");
    let init_body = &WINDOW[init..init + init_end];
    assert!(init_body.contains("present_git_identity_dialog"));
    assert!(init_body.contains("Initiate Git"));
    assert!(WINDOW.contains("with_worktree_git_identity"));
    let with = WINDOW
        .find("pub(crate) fn with_worktree_git_identity")
        .expect("with_worktree_git_identity");
    let with_body = &WINDOW[with..with + 900];
    assert!(with_body.contains("present_git_identity_dialog"));
    assert!(with_body.contains("Name and Email"));
    assert!(with_body.contains("GIT_IDENTITY_REPO_BODY"));
}

use gtk::glib::prelude::ObjectExt;
use gtk::prelude::{Cast, GtkWindowExt, IsA, WidgetExt};

fn pump_layout(ms: u64) {
    crate::test_support::pump_for(ms);
}

/// Block until `ready`, or until about two seconds pass.
fn pump_until(why: &str, ready: impl FnMut() -> bool) {
    crate::test_support::pump_until(why, ready);
}

/// Deadline for a window to show and settle. Each wait ends on a condition.
/// Paint ticks can come about once a second when the display is slow to
/// confirm a frame, so a loaded run needs more than ten seconds.
const SETTLE_MS: u64 = 30_000;

/// Two after-paint ticks with the same non-zero size.
fn wait_until_size_is_stable(widget: &impl IsA<gtk::Widget>) {
    let watched: gtk::Widget = widget.clone().upcast();
    let clock = watched
        .frame_clock()
        .expect("presented child has no frame clock");
    let ticks = Rc::new(Cell::new(0u8));
    let last = Rc::new(Cell::new((watched.width(), watched.height())));
    let ticks_tick = Rc::clone(&ticks);
    let last_tick = Rc::clone(&last);
    let painted = watched.clone();
    let handler = clock.connect_after_paint(move |_| {
        let next = (painted.width(), painted.height());
        if next.0 > 0 && next.1 > 0 && next == last_tick.get() {
            ticks_tick.set(ticks_tick.get().saturating_add(1));
        } else {
            last_tick.set(next);
            ticks_tick.set(0);
        }
    });
    let watched_wait = watched.clone();
    // GTK 4.18 `should_layout` stays true for a visible child, so a settled
    // size is the signal that layout finished.
    crate::test_support::pump_until_for(
        move || {
            format!(
                "presented child keeps the same size across two after-paint ticks ({}x{})",
                watched_wait.width(),
                watched_wait.height()
            )
        },
        SETTLE_MS,
        || {
            clock.request_phase(gtk::gdk::FrameClockPhase::AFTER_PAINT);
            ticks.get() >= 2
        },
    );
    clock.disconnect(handler);
}

fn find_css(widget: &gtk::Widget, class: &str) -> Option<gtk::Widget> {
    if widget.has_css_class(class) {
        return Some(widget.clone());
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_css(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn load_app_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../../../data/theme-selector.css"));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn present_child(
    child: &impl IsA<gtk::Widget>,
    width: i32,
    height: i32,
) -> crate::test_support::TestWindow {
    let window = gtk::Window::new();
    window.set_decorated(false);
    window.set_default_size(width, height);
    window.set_child(Some(child));
    window.present();
    let window = crate::test_support::TestWindow::adopt(window);
    wait_child_shown(child);
    window
}

/// Put `child` in a window that is already shown, then wait as
/// [`present_child`] does. Mapping a new window goes through the window
/// manager each time, which is the slow step on a loaded display.
fn show_in(window: &gtk::Window, child: &impl IsA<gtk::Widget>) {
    window.set_child(Some(child));
    wait_child_shown(child);
}

fn wait_child_shown(child: &impl IsA<gtk::Widget>) {
    crate::test_support::pump_until_for(
        || {
            format!(
                "presented child is mapped with a size (mapped {} {}x{})",
                child.is_mapped(),
                child.width(),
                child.height()
            )
        },
        SETTLE_MS,
        || child.is_mapped() && child.width() > 0 && child.height() > 0,
    );
    wait_until_size_is_stable(child);
}

/// A busy main loop must not report a mapped child that still has no size.
#[gtk::test]
fn present_child_allocates_while_the_main_loop_is_busy() {
    struct Busy(Option<gtk::glib::SourceId>);
    impl Drop for Busy {
        fn drop(&mut self) {
            if let Some(id) = self.0.take() {
                id.remove();
            }
        }
    }

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    // A 1ms timeout keeps firing so the main loop is busy during present.
    let busy = Busy(Some(gtk::glib::timeout_add_local(
        std::time::Duration::from_millis(1),
        || gtk::glib::ControlFlow::Continue,
    )));
    let child = gtk::Box::new(gtk::Orientation::Vertical, 0);
    child.set_size_request(120, 80);
    let window = present_child(&child, 200, 160);
    assert!(child.is_mapped(), "child is mapped");
    assert!(child.width() > 0, "width {}", child.width());
    assert!(child.height() > 0, "height {}", child.height());
    drop(window);
    drop(busy);
}

/// Repository Management column at `window_width`, with the header, tabs, title, and undo bar.
fn present_management(
    scroll: &gtk::ScrolledWindow,
    window_width: i32,
) -> crate::test_support::TestWindow {
    let tab = gtk::ToggleButton::with_label("GitHub");
    let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tab_bar.add_css_class("repo-tab-bar");
    tab_bar.append(&tab);
    let publish = gtk::Label::new(Some("Repository Management"));
    let undo = gtk::Button::with_label("Undo last commit");
    let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    col.set_vexpand(true);
    scroll.set_vexpand(true);
    scroll.set_hexpand(true);
    col.append(&publish);
    col.append(scroll);
    col.append(&undo);
    let inner = adw::ToolbarView::new();
    inner.add_top_bar(&tab_bar);
    inner.set_content(Some(&col));
    let side = gtk::Box::new(gtk::Orientation::Vertical, 0);
    side.add_css_class("pane-rule-start");
    side.set_hexpand(true);
    side.set_vexpand(true);
    side.append(&inner);
    let split = adw::OverlaySplitView::builder()
        .sidebar(&side)
        .content(&gtk::Label::new(Some("content")))
        .min_sidebar_width(SIDEBAR_MIN)
        .max_sidebar_width(SIDEBAR_MAX)
        .sidebar_width_fraction(SIDEBAR_FRACTION)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .show_sidebar(true)
        .hexpand(true)
        .vexpand(true)
        .build();
    split.add_css_class("pane-split");
    let header = adw::HeaderBar::new();
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&split));
    present_child(&view, window_width, 640)
}

fn show_idle_actions(primary: &gtk::Button, links: &gtk::Box) {
    primary.set_visible(true);
    links.set_visible(true);
}

fn assert_no_horizontal_bar(scroll: &gtk::ScrolledWindow) {
    use gtk::prelude::{AdjustmentExt, WidgetExt};
    assert_eq!(scroll.hscrollbar_policy(), gtk::PolicyType::Never);
    assert_eq!(scroll.vscrollbar_policy(), gtk::PolicyType::Automatic);
    assert!(scroll.is_overlay_scrolling());
    let horizontal = scroll.hadjustment();
    let vertical = scroll.vadjustment();
    assert!(
        vertical.upper() > vertical.page_size() + 1.0,
        "the vertical bar should be showing: upper {} page {}",
        vertical.upper(),
        vertical.page_size()
    );
    assert!(
        horizontal.upper() <= horizontal.page_size() + 1.0,
        "vertical bar opened a horizontal scroll: upper {} page {}",
        horizontal.upper(),
        horizontal.page_size()
    );
    assert_eq!(
        scroll.hscrollbar().height(),
        0,
        "horizontal scrollbar takes layout space"
    );
}

#[test]
fn repo_card_slot_heights_stay_under_the_center_column() {
    let slots = super::repo_card::REPO_CARD_SLOT_HEIGHTS;
    let sum: i32 = slots.iter().sum();
    assert_eq!(
        sum,
        super::repo_card::REPO_CARD_LOGO_PX
            + super::repo_card::REPO_CARD_TITLE_PX
            + super::repo_card::REPO_CARD_KIND_PX
            + super::repo_card::REPO_CARD_ABOUT_HEADER_PX
            + super::repo_card::REPO_CARD_ABOUT_HEIGHT
            + super::repo_card::REPO_CARD_ACTION_PX
            + super::repo_card::REPO_CARD_FOOTER_PX
    );
    assert_eq!(
        super::repo_card::REPO_CARD_HEIGHT_PX,
        GITHUB_CATALOG_SHELL_HEIGHT
    );
    assert_eq!(super::repo_card::REPO_CARD_ABOUT_HEIGHT, 148);
    const _: () = assert!(super::repo_card::REPO_CARD_HEIGHT_PX == GITHUB_CATALOG_SHELL_HEIGHT);
    const CARD: &str = include_str!("repo_card.rs");
    const PANEL: &str = include_str!("repo_panel.rs");
    assert!(!CARD.contains("REPO_CARD_ACTIONS_PAIR"));
    assert!(!PANEL.contains("action_pair"));
    for name in [
        "logo_slot",
        "title_slot",
        "kind_slot",
        "slot",
        "footer_slot",
    ] {
        let hidden = format!("{name}.set_visible(false)");
        assert!(!CARD.contains(&hidden), "{name} slot is hidden");
        assert!(!PANEL.contains(&hidden), "{name} slot is hidden");
    }
    assert!(!CARD.contains("set_child_visible"));
    assert!(!PANEL.contains("set_child_visible"));
    assert!(!CARD.contains("set_opacity(0"));
    assert!(!PANEL.contains("set_opacity(0"));
}

pub(super) fn card_state_facts(kind: &str) -> crate::github::RepoPanelFacts {
    use crate::github::{GithubSyncNeed, RepoInflight, RepoPanelFacts, RepositoryRemoteOffer};
    use crate::pack::manifest::ArchiveFreshness;
    let mut facts = RepoPanelFacts {
        has_worktree: true,
        is_open: true,
        offer: RepositoryRemoteOffer::PullPush,
        linked: true,
        cloud_only: false,
        head_born: true,
        sync: Some(GithubSyncNeed::Pull),
        ahead: 0,
        behind: 1,
        signed_in: true,
        inflight: RepoInflight::Idle,
        archive: Some(ArchiveFreshness::Current),
        archive_offer: None,
        about_fetching: false,
        work: None,
    };
    match kind {
        "cloud" => {
            facts.has_worktree = false;
            facts.is_open = false;
            facts.cloud_only = true;
            facts.sync = None;
        }
        "remote-unopened" => {
            facts.is_open = false;
        }
        "create-unopened" => {
            facts.is_open = false;
            facts.linked = false;
            facts.offer = RepositoryRemoteOffer::CreateAndPush;
            facts.sync = None;
        }
        "create-open" => {
            facts.linked = false;
            facts.offer = RepositoryRemoteOffer::CreateAndPush;
            facts.sync = Some(GithubSyncNeed::CreateAndPush);
        }
        "signed-out" => {
            facts.signed_in = false;
        }
        "busy" => {
            facts.inflight = RepoInflight::Pushing;
            facts.sync = Some(GithubSyncNeed::Push { ahead: 2 });
            facts.ahead = 2;
        }
        "pulling" => {
            facts.inflight = RepoInflight::Pulling;
            facts.sync = Some(GithubSyncNeed::Pull);
            facts.behind = 2;
        }
        "pull-push" => {
            facts.sync = Some(GithubSyncNeed::Pull);
            facts.behind = 3;
            facts.ahead = 2;
        }
        "creating" => {
            facts.inflight = RepoInflight::Creating;
            facts.sync = Some(GithubSyncNeed::CreateAndPush);
            facts.linked = false;
            facts.offer = RepositoryRemoteOffer::CreateAndPush;
        }
        "refuse-unborn" => {
            facts.is_open = false;
            facts.linked = false;
            facts.offer = RepositoryRemoteOffer::RefuseUnborn;
            facts.head_born = false;
            facts.sync = None;
        }
        "idle-unopened" => {
            facts.is_open = false;
            facts.sync = Some(GithubSyncNeed::Idle);
            facts.behind = 0;
        }
        "checking" => {
            facts.sync = None;
            facts.inflight = RepoInflight::Checking;
        }
        "archive-first" => {
            facts.sync = Some(GithubSyncNeed::Idle);
            facts.behind = 0;
            facts.archive = Some(ArchiveFreshness::NotArchived);
            facts.archive_offer = Some(crate::pack::manifest::ARCHIVE_FIRST_LABEL);
        }
        "dirty" => {
            facts.sync = Some(GithubSyncNeed::Idle);
            facts.behind = 0;
            facts.work = Some(crate::library::NeedsWorkHint::Dirty);
        }
        _ => {}
    }
    facts
}

/// Border box. [`WidgetExt::width`] omits CSS padding, so a 120px button can report 84.
fn border_box_width(widget: &impl IsA<gtk::Widget>) -> i32 {
    widget
        .compute_bounds(widget)
        .expect("widget bounds")
        .width()
        .round() as i32
}

/// Border box in `root`. [`WidgetExt::height`] omits the CSS min-height box.
fn border_box(
    widget: &impl IsA<gtk::Widget>,
    root: &impl IsA<gtk::Widget>,
) -> (i32, i32, i32, i32) {
    let bounds = widget.compute_bounds(root).expect("bounds");
    (
        bounds.x().round() as i32,
        bounds.y().round() as i32,
        bounds.width().round() as i32,
        bounds.height().round() as i32,
    )
}

fn widget_y(widget: &impl IsA<gtk::Widget>, root: &impl IsA<gtk::Widget>) -> f32 {
    widget
        .compute_point(root, &gtk::graphene::Point::new(0.0, 0.0))
        .expect("point in the card")
        .y()
}

fn point_y(widget: &impl IsA<gtk::Widget>, root: &impl IsA<gtk::Widget>) -> Option<f32> {
    widget
        .compute_point(root, &gtk::graphene::Point::new(0.0, 0.0))
        .map(|point| point.y())
}

fn slot_places(
    slot: &gtk::Widget,
    footer: &gtk::Widget,
    about: &gtk::Widget,
    root: &gtk::Widget,
) -> Option<(f32, f32, f32)> {
    Some((
        point_y(slot, root)?,
        point_y(footer, root)?,
        point_y(about, root)?,
    ))
}

/// Action slot, footer, and About y once each point is present and unchanged
/// across two after-paint ticks.
fn wait_until_archive_slot_ys_match(
    slot: &impl IsA<gtk::Widget>,
    footer: &impl IsA<gtk::Widget>,
    about: &impl IsA<gtk::Widget>,
    root: &impl IsA<gtk::Widget>,
) -> (f32, f32, f32) {
    let slot: gtk::Widget = slot.clone().upcast();
    let footer: gtk::Widget = footer.clone().upcast();
    let about: gtk::Widget = about.clone().upcast();
    let root: gtk::Widget = root.clone().upcast();
    let clock = root
        .frame_clock()
        .expect("presented card has no frame clock");
    let ticks = Rc::new(Cell::new(0u8));
    let last = Rc::new(Cell::new(slot_places(&slot, &footer, &about, &root)));
    let ticks_tick = Rc::clone(&ticks);
    let last_tick = Rc::clone(&last);
    let slot_tick = slot.clone();
    let footer_tick = footer.clone();
    let about_tick = about.clone();
    let root_tick = root.clone();
    let handler = clock.connect_after_paint(move |_| {
        let next = slot_places(&slot_tick, &footer_tick, &about_tick, &root_tick);
        if next.is_some() && next == last_tick.get() {
            ticks_tick.set(ticks_tick.get().saturating_add(1));
        } else {
            last_tick.set(next);
            ticks_tick.set(0);
        }
    });
    let slot_wait = slot.clone();
    let footer_wait = footer.clone();
    let about_wait = about.clone();
    let root_wait = root.clone();
    crate::test_support::pump_until_for(
        move || {
            format!(
                "archive-first slot y values stay the same across two ticks ({:?})",
                slot_places(&slot_wait, &footer_wait, &about_wait, &root_wait)
            )
        },
        SETTLE_MS,
        || {
            clock.request_phase(gtk::gdk::FrameClockPhase::AFTER_PAINT);
            ticks.get() >= 2
        },
    );
    clock.disconnect(handler);
    last.get().expect("stable archive-first slot y")
}

/// Open and ▾ keep their width, and the main button still fits at the narrowest card.
#[gtk::test]
fn split_primary_fits_and_keeps_open_width() {
    use gtk::prelude::WidgetExt;

    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();
    assert_eq!(
        super::repo_card::repo_management_content_width(800),
        super::repo_card::REPO_CARD_NARROW_CONTENT_PX
    );
    let narrow = super::repo_card::repo_management_content_width(800);
    let primary_floor =
        narrow - super::repo_card::REPO_CARD_OPEN_PX - super::repo_card::REPO_CARD_MORE_PX;
    assert!(primary_floor >= super::repo_card::REPO_CARD_PRIMARY_NARROW_MIN_PX);

    let mut ellipsized = Vec::new();
    for kind in [
        "remote-open",
        "cloud",
        "remote-unopened",
        "create-unopened",
        "create-open",
        "signed-out",
        "busy",
        "checking",
        "pulling",
        "pull-push",
        "refuse-unborn",
        "idle-unopened",
        "archive-first",
        "dirty",
    ] {
        let mut facts = card_state_facts(kind);
        facts.is_open = false;
        if kind != "cloud" {
            facts.has_worktree = true;
            facts.cloud_only = false;
        }
        let about = build_github_about_editor();
        let card = super::repo_card::build_repo_card(&about.root);
        let panel = super::repo_panel::build_repo_panel_chrome();
        super::repo_panel::mount_repo_panel(&card.actions, &panel);
        let view = crate::github::repo_panel_view(&facts);
        super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
        if !panel.primary.is_visible() {
            continue;
        }
        let label = panel
            .primary
            .child()
            .and_then(|child| child.downcast::<gtk::Label>().ok())
            .expect("label");
        assert_eq!(label.ellipsize(), gtk::pango::EllipsizeMode::End, "{kind}");
        label.set_width_chars(0);
        let (_min, natural, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
        let text_room = super::repo_card::REPO_CARD_PRIMARY_SPLIT_PX
            - super::repo_card::REPO_CARD_PRIMARY_PAD_START_PX
            - super::repo_card::REPO_CARD_PRIMARY_PAD_SPLIT_END_PX;
        if natural > text_room {
            ellipsized.push((kind, label.text().to_string()));
        }
        if label.text() == "Archive locally" {
            assert!(
                natural <= text_room,
                "Archive locally is {natural}px and must fit the split primary"
            );
        }
    }
    // Count labels such as "Checking for updates" are longer than the split
    // primary. They ellipsize at the end. "Archive locally" must fit.
    assert!(
        ellipsized
            .iter()
            .all(|(_, label)| label != "Archive locally"),
        "{ellipsized:?}"
    );

    let mut idle = card_state_facts("idle-unopened");
    idle.is_open = false;
    let about = build_github_about_editor();
    let card = super::repo_card::build_repo_card(&about.root);
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    let view = crate::github::repo_panel_view(&idle);
    super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
    super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Management);
    // The pane border sits outside the card. The page margins sit inside the sidebar.
    let host = narrow + super::repo_card::REPO_CARD_PADDING * 2;
    card.root.set_width_request(narrow);
    let window = present_child(&card.root, host, super::repo_card::REPO_CARD_HEIGHT_PX);
    pump_until("split primary reaches the narrow minimum", || {
        border_box_width(&panel.primary) >= super::repo_card::REPO_CARD_PRIMARY_NARROW_MIN_PX
    });
    let primary_px = border_box_width(&panel.primary);
    assert!(
        primary_px >= super::repo_card::REPO_CARD_PRIMARY_NARROW_MIN_PX,
        "primary {primary_px}px"
    );
    // The linked row overlaps a 1px border, so the border box can be the request plus that pixel.
    assert_eq!(
        panel.card_open.width_request(),
        super::repo_card::REPO_CARD_OPEN_PX
    );
    assert_eq!(
        panel.card_more.width_request(),
        super::repo_card::REPO_CARD_MORE_PX
    );
    assert!(border_box_width(&panel.card_open) >= super::repo_card::REPO_CARD_OPEN_PX);
    assert!(border_box_width(&panel.card_more) >= super::repo_card::REPO_CARD_MORE_PX);
    assert_split_row_is_one_height(&panel);
    // Nothing to sync leaves the main button off. Open and ▾ stay on while idle.
    assert!(!panel.primary.is_sensitive());
    assert!(panel.card_open.is_sensitive());
    assert!(panel.card_more.is_sensitive());
    let mut waiting = card_state_facts("remote-unopened");
    waiting.is_open = false;
    waiting.has_worktree = true;
    waiting.cloud_only = false;
    let view = crate::github::repo_panel_view(&waiting);
    super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
    assert!(panel.primary.is_sensitive());
    assert!(panel.card_open.is_sensitive());
    assert!(panel.card_more.is_sensitive());
    for kind in ["pulling", "busy", "creating"] {
        let mut facts = card_state_facts(kind);
        facts.is_open = false;
        facts.has_worktree = true;
        facts.cloud_only = false;
        let view = crate::github::repo_panel_view(&facts);
        super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
        assert!(
            !panel.primary.is_sensitive()
                && !panel.card_open.is_sensitive()
                && !panel.card_more.is_sensitive(),
            "{kind}"
        );
    }
    // A cloud clone uses the same idle-only gate once that row is busy.
    let mut cloning = card_state_facts("cloud");
    cloning.inflight = crate::github::RepoInflight::Creating;
    let view = crate::github::repo_panel_view(&cloning);
    super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
    assert!(!panel.card_open.is_sensitive(), "clone");
    assert!(!panel.card_more.is_sensitive(), "clone");
    drop(window);

    let mut checking = card_state_facts("checking");
    checking.is_open = false;
    let about = build_github_about_editor();
    let card = super::repo_card::build_repo_card(&about.root);
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    let view = crate::github::repo_panel_view(&checking);
    super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
    super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Management);
    card.root.set_width_request(narrow);
    let window = present_child(&card.root, host, super::repo_card::REPO_CARD_HEIGHT_PX);
    pump_until("open button has a width", || {
        border_box_width(&panel.card_open) > 0
    });
    assert!(panel.card_open.is_visible() && !panel.card_open.is_sensitive());
    assert!(panel.card_more.is_visible() && !panel.card_more.is_sensitive());
    assert_eq!(
        panel.card_open.width_request(),
        super::repo_card::REPO_CARD_OPEN_PX
    );
    assert_eq!(
        panel.card_more.width_request(),
        super::repo_card::REPO_CARD_MORE_PX
    );
    assert!(border_box_width(&panel.card_open) >= super::repo_card::REPO_CARD_OPEN_PX);
    assert!(border_box_width(&panel.card_more) >= super::repo_card::REPO_CARD_MORE_PX);
    drop(window);
}

/// Open, ▾, and the main button share the 34px row, including the menu's inner button.
fn assert_split_row_is_one_height(panel: &super::repo_panel::RepoPanelChrome) {
    let primary = border_box(&panel.primary, &panel.row);
    let open = border_box(&panel.card_open, &panel.row);
    let more = border_box(&panel.card_more, &panel.row);
    let inner = panel.card_more.first_child().expect("menu button");
    let inner_box = border_box(&inner, &panel.row);
    for (name, (_, y, _, height)) in [
        ("primary", primary),
        ("open", open),
        ("more", more),
        ("more-inner", inner_box),
    ] {
        assert_eq!(height, super::repo_card::REPO_CARD_ACTION_PX, "{name}");
        assert_eq!(y, primary.1, "{name}");
    }
    // Linked buttons overlap one pixel so the shared border is a single edge.
    assert_eq!(
        open.0,
        primary.0 + primary.2 - 1,
        "open joins the main button"
    );
    assert_eq!(more.0, open.0 + open.2 - 1, "the menu joins Open");
}

#[test]
fn idle_primary_keeps_more_contrast() {
    const CSS: &str = include_str!("../../../data/theme-selector.css");
    let start = CSS
        .find("button.card-primary:disabled {")
        .expect("idle primary");
    let rule = &CSS[start..start + CSS[start..].find('}').expect("rule close") + 1];
    assert!(rule.contains("filter: opacity(0.8);"));
    assert!(
        CSS.find("button.card-primary-split {").expect("split")
            < CSS.find("button.card-primary:disabled {").expect("idle")
    );
}

/// The one slot, the footer, and About stay put, and the card does not scroll.
/// Every action state keeps that same card height.
#[gtk::test]
fn repo_card_slots_keep_their_place() {
    let _windows = crate::test_support::window_permit();
    assert_repo_card_slots_keep_their_place();
}

fn assert_repo_card_slots_keep_their_place() {
    use gtk::prelude::AdjustmentExt;

    let _ = adw::init();
    load_app_css();
    let kinds = [
        "remote-open",
        "cloud",
        "remote-unopened",
        "create-unopened",
        "create-open",
        "signed-out",
        "busy",
        "checking",
        "pulling",
        "pull-push",
        "refuse-unborn",
        "idle-unopened",
        "archive-first",
        "dirty",
    ];
    let mut heights = Vec::new();
    let mut places: Option<(f32, f32, f32)> = None;
    // One card window and one catalog window for all fourteen states.
    let card_window = present_child(&gtk::Box::new(gtk::Orientation::Vertical, 0), 299, 700);
    let port_window = present_child(
        &gtk::Box::new(gtk::Orientation::Vertical, 0),
        300,
        GITHUB_CATALOG_SHELL_HEIGHT,
    );
    for kind in kinds {
        let about = build_github_about_editor();
        let card = super::repo_card::build_repo_card(&about.root);
        let panel = super::repo_panel::build_repo_panel_chrome();
        super::repo_panel::mount_repo_panel(&card.actions, &panel);
        let view = crate::github::repo_panel_view(&card_state_facts(kind));
        super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
        super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Center);
        show_in(&card_window, &card.root);
        let (_, height, _, _) = card.root.measure(gtk::Orientation::Vertical, 275);
        assert!(height > 0, "{kind} did not measure");
        assert_eq!(
            height,
            super::repo_card::REPO_CARD_HEIGHT_PX,
            "{kind} height"
        );
        let (_, slot_height, _, _) = panel.slot.measure(
            gtk::Orientation::Vertical,
            super::repo_card::REPO_CARD_CONTENT_WIDTH,
        );
        assert_eq!(
            slot_height,
            super::repo_card::REPO_CARD_ACTION_PX,
            "{kind} action slot"
        );
        assert!(slot_height <= super::repo_card::REPO_CARD_HEIGHT_PX);
        let (slot_y, footer_y, about_y) = if kind == "archive-first" {
            wait_until_archive_slot_ys_match(
                &panel.slot,
                &panel.footer_slot,
                &about.frame,
                &card.root,
            )
        } else {
            (
                widget_y(&panel.slot, &card.root),
                widget_y(&panel.footer_slot, &card.root),
                widget_y(&about.frame, &card.root),
            )
        };
        match places {
            None => places = Some((slot_y, footer_y, about_y)),
            Some((slot_0, footer_0, about_0)) => {
                assert_eq!(slot_y, slot_0, "{kind} moved the action slot");
                assert_eq!(footer_y, footer_0, "{kind} moved the footer");
                assert_eq!(about_y, about_0, "{kind} moved About");
            }
        }
        heights.push((kind, height));
        if kind == "archive-first" {
            panel.primary.set_width_request(REPO_CARD_CONTENT_WIDTH);
            let primary = panel.primary.clone();
            // GTK 4 `width()` is the content box. This button's 28px side
            // padding makes that 219 while the border box is the 275px slot.
            // `should_layout` stays true for a visible child, so it cannot
            // be the signal that layout finished.
            crate::test_support::pump_until_for(
                || "Archive locally has its width".to_string(),
                SETTLE_MS,
                move || {
                    primary
                        .compute_bounds(&primary)
                        .is_some_and(|rect| rect.width() >= REPO_CARD_CONTENT_WIDTH as f32)
                },
            );
            let label = panel
                .primary
                .child()
                .and_then(|child| child.downcast::<gtk::Label>().ok())
                .expect("primary label");
            assert_eq!(label.text().as_str(), "Archive locally");
            let (_min, natural, _, _) = label.measure(gtk::Orientation::Horizontal, -1);
            assert!(
                natural <= REPO_CARD_CONTENT_WIDTH,
                "Archive locally is {natural}px wide"
            );
            assert!(
                !label.layout().is_ellipsized(),
                "Archive locally ellipsized at {REPO_CARD_CONTENT_WIDTH}"
            );
        }

        let about = build_github_about_editor();
        let card = super::repo_card::build_repo_card(&about.root);
        let panel = super::repo_panel::build_repo_panel_chrome();
        super::repo_panel::mount_repo_panel(&card.actions, &panel);
        let view = crate::github::repo_panel_view(&card_state_facts(kind));
        super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
        super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Center);
        let scroll = catalog_preview_port(&card.root);
        show_in(&port_window, &scroll);
        let vertical = scroll.vadjustment();
        assert!(
            vertical.upper() <= vertical.page_size(),
            "{kind} scrolls: upper {} page {}",
            vertical.upper(),
            vertical.page_size()
        );
    }
    let first = heights[0].1;
    assert!(
        heights.iter().all(|(_, height)| *height == first),
        "card height changed between states: {heights:?}"
    );
    assert_eq!(
        first,
        super::repo_card::REPO_CARD_HEIGHT_PX,
        "measured card height {heights:?}"
    );
}

#[test]
fn card_height_is_shell_height() {
    assert_eq!(super::repo_card::REPO_CARD_ABOUT_HEIGHT, 148);
    assert_eq!(
        super::repo_card::REPO_CARD_HEIGHT_PX,
        GITHUB_CATALOG_SHELL_HEIGHT
    );
    assert_eq!(GITHUB_CATALOG_SHELL_HEIGHT, 450);
}

/// Archived Repositories uses the Center card's slots, height, and insets.
#[gtk::test]
fn archive_card_slots_match_the_center_card() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();
    let about = build_github_about_editor();
    let card = super::repo_card::build_repo_card(&about.root);
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    card.title.set_text("notes");
    card.kind.set_text("On this computer");
    super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Center);
    let center_window = present_child(&card.root, 299, 700);
    let archive = super::archive_center::build_archive_center();
    super::archive_center::paint_archive_card(
        &archive,
        &super::archive_center::ArchiveCardState::Selected {
            title: "notes".to_string(),
            about: "Notes for this repository.".to_string(),
            archived: "2 days ago".to_string(),
            footer: "12.4 MB · zip".to_string(),
            icon_svg: None,
            unreadable: false,
        },
    );
    let archive_page = super::archive_center::archive_card_page(&archive);
    archive_page.unparent();
    let archive_window = present_child(&archive_page, 299, 700);
    pump_until("both cards have a height", || {
        card.root.height() > 0 && archive_page.height() > 0
    });
    let (_, center_height, _, _) = card.root.measure(gtk::Orientation::Vertical, 275);
    let (_, archive_height, _, _) = archive_page.measure(gtk::Orientation::Vertical, 275);
    assert_eq!(center_height, super::repo_card::REPO_CARD_HEIGHT_PX);
    assert_eq!(archive_height, 450);
    assert_eq!(archive_height, center_height);
    assert_eq!(archive_page.margin_top(), card.root.margin_top());
    assert_eq!(archive_page.margin_bottom(), card.root.margin_bottom());
    assert_eq!(archive_page.margin_start(), card.root.margin_start());
    assert_eq!(archive_page.margin_end(), card.root.margin_end());
    assert_eq!(
        archive_page.margin_top(),
        super::repo_card::REPO_CARD_PADDING
    );
    assert_eq!(
        archive_page.margin_end(),
        super::repo_card::REPO_CARD_PADDING + super::repo_card::REPO_CARD_BORDER_PX
    );
    let archive_about = super::archive_center::archive_about_frame(&archive);
    let archive_action = super::archive_center::archive_action_slot(&archive);
    let archive_footer = super::archive_center::archive_footer_slot(&archive);
    assert_eq!(
        widget_y(&archive.logo, &archive_page),
        widget_y(&card.logo, &card.root)
    );
    assert_eq!(
        widget_y(&archive.title, &archive_page),
        widget_y(&card.title, &card.root)
    );
    assert_eq!(
        widget_y(&archive.kind, &archive_page),
        widget_y(&card.kind, &card.root)
    );
    assert_eq!(
        widget_y(&archive_about, &archive_page),
        widget_y(&about.frame, &card.root)
    );
    assert_eq!(
        widget_y(&archive_action, &archive_page),
        widget_y(&panel.slot, &card.root)
    );
    assert_eq!(
        widget_y(&archive_footer, &archive_page),
        widget_y(&panel.footer_slot, &card.root)
    );
    assert_eq!(
        archive_action.height(),
        super::repo_card::REPO_CARD_ACTION_PX
    );
    assert_eq!(
        archive_footer.height(),
        super::repo_card::REPO_CARD_FOOTER_PX
    );
    drop(center_window);
    drop(archive_window);
}

/// Repository Management at the default window shows the whole card.
#[gtk::test]
fn card_fits_rm_at_1120x640() {
    let _windows = crate::test_support::window_permit();
    use gtk::prelude::AdjustmentExt;

    let _ = adw::init();
    load_app_css();
    let rm = build_github_home_pane();
    show_idle_actions(&rm.publish_push, &rm.panel.links.root);
    if let Some(about_root) = find_css(rm.account_page.upcast_ref(), "change-github-about-box") {
        about_root.set_visible(true);
    }
    let window = present_management(&rm.account_scroll, 1120);
    pump_until("repository management card has a height", || {
        rm.account_scroll.height() > 0 && rm.account_page.height() > 0
    });
    let page = rm.account_scroll.vadjustment();
    assert!(
        page.upper() <= page.page_size() + 1.0,
        "the card scrolls in Repository Management at 1120×640: content {} viewport {}",
        page.upper(),
        page.page_size()
    );
    assert!(
        rm.account_page.height() <= rm.account_scroll.height(),
        "card {} is taller than the panel {}",
        rm.account_page.height(),
        rm.account_scroll.height()
    );
    drop(window);
}

/// About has no scrollbar, in Repository Management or the Center.
#[gtk::test]
fn about_has_no_visible_scrollbar() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();
    let about = build_github_about_editor();
    assert_eq!(about.frame.hscrollbar_policy(), gtk::PolicyType::Never);
    about
        .view
        .buffer()
        .set_text(&"A long repository description. ".repeat(80));
    let card = super::repo_card::build_repo_card(&about.root);
    super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Center);
    let window = present_child(&card.root, 299, 700);
    pump_until("about frame has a height", || about.frame.height() > 0);
    assert!(
        !about.frame.vscrollbar().is_visible(),
        "About shows a vertical scrollbar"
    );
    assert!(!about.frame.hscrollbar().is_visible());
    assert!(!about.root.vexpands());
    assert!(!about.frame.vexpands());
    drop(window);
}

/// A very long description stays inside the fixed About box.
#[gtk::test]
fn long_about_stays_in_bounds() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();
    let about = build_github_about_editor();
    about.view.buffer().set_text(&"word ".repeat(2000));
    let card = super::repo_card::build_repo_card(&about.root);
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Management);
    let window = present_child(&card.root, 299, 700);
    pump_until("about frame has a height", || about.frame.height() > 0);
    assert_eq!(about.frame.height(), 148);
    assert_eq!(
        about.frame.height(),
        super::repo_card::REPO_CARD_ABOUT_HEIGHT
    );
    let (_, height, _, _) = card.root.measure(gtk::Orientation::Vertical, 275);
    assert_eq!(height, super::repo_card::REPO_CARD_HEIGHT_PX);
    drop(window);
}

/// Open to Commit uses the same slot and is not ellipsized.
#[gtk::test]
fn open_to_commit_fits_the_slot() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();

    let place = |kind: &str| {
        let about = build_github_about_editor();
        let card = super::repo_card::build_repo_card(&about.root);
        let panel = super::repo_panel::build_repo_panel_chrome();
        super::repo_panel::mount_repo_panel(&card.actions, &panel);
        let view = crate::github::repo_panel_view(&card_state_facts(kind));
        super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
        super::repo_card::place_repo_card_page(&card.root, super::repo_card::RepoCardSlot::Center);
        let window = present_child(&card.root, 299, 700);
        panel.primary.set_width_request(REPO_CARD_CONTENT_WIDTH);
        pump_layout(40);
        let slot_y = widget_y(&panel.slot, &card.root);
        let slot_h = panel.slot.height();
        if kind == "dirty" {
            let label = panel
                .primary
                .child()
                .and_then(|child| child.downcast::<gtk::Label>().ok())
                .expect("primary label");
            assert_eq!(label.text().as_str(), "Open to Commit");
            assert!(
                !label.layout().is_ellipsized(),
                "Open to Commit ellipsized at {REPO_CARD_CONTENT_WIDTH}"
            );
        }
        drop(window);
        (slot_y, slot_h)
    };

    let remote = place("remote-open");
    let dirty = place("dirty");
    assert_eq!(dirty.0, remote.0, "Open to Commit moved the slot");
    assert_eq!(dirty.1, remote.1, "Open to Commit resized the slot");
}

/// About and the action area match at 1120×640. A narrower window shrinks Management only.
#[gtk::test]
fn repo_panels_share_content_size_at_the_default_window() {
    let _windows = crate::test_support::window_permit();
    use gtk::prelude::{AdjustmentExt, WidgetExt};

    let _ = adw::init();
    load_app_css();

    let rm = build_github_home_pane();
    show_idle_actions(&rm.publish_push, &rm.panel.links.root);
    if let Some(about_root) = find_css(rm.account_page.upcast_ref(), "change-github-about-box") {
        about_root.set_visible(true);
    }
    let rm_about = find_css(rm.account_page.upcast_ref(), "change-github-about-frame")
        .expect("management about frame");
    let rm_actions =
        find_css(rm.account_page.upcast_ref(), "repo-card-actions").expect("management actions");
    let rm_window = present_management(&rm.account_scroll, 1120);

    let center = build_center_preview_page();
    show_idle_actions(&center.panel.primary, &center.panel.links.root);
    let center_about = center.about.frame.clone();
    let center_actions = center.card.actions.clone();
    let center_scroll = catalog_preview_port(&center.page);
    let center_window = present_child(
        &center_scroll,
        GITHUB_CATALOG_PREVIEW_WIDTH,
        GITHUB_CATALOG_SHELL_HEIGHT,
    );

    assert_eq!(
        (center_window.width(), center_window.height()),
        (GITHUB_CATALOG_PREVIEW_WIDTH, GITHUB_CATALOG_SHELL_HEIGHT),
        "Center preview column stays inside the 896×512 dialog"
    );
    assert_eq!(GITHUB_CATALOG_SPLIT_WIDTH, 896);
    assert_eq!(GITHUB_CATALOG_DIALOG_HEIGHT, 512);
    assert_eq!(rm_about.width(), center_about.width(), "about width");
    assert_eq!(rm_about.height(), center_about.height(), "about height");
    assert_eq!(rm_actions.width(), center_actions.width(), "action width");
    assert_eq!(
        rm_actions.height(),
        center_actions.height(),
        "action height"
    );
    assert_eq!(rm_about.width(), REPO_CARD_CONTENT_WIDTH);
    assert_eq!(rm_about.height(), super::repo_card::REPO_CARD_ABOUT_HEIGHT);
    assert_eq!(rm_actions.width(), REPO_CARD_CONTENT_WIDTH);
    let page = rm.account_scroll.vadjustment();
    assert!(
        page.upper() <= page.page_size() + 1.0,
        "Repository Management clips its footer at 640px: content {} viewport {}",
        page.upper(),
        page.page_size()
    );

    let narrow = build_github_home_pane();
    show_idle_actions(&narrow.publish_push, &narrow.panel.links.root);
    if let Some(about_root) = find_css(narrow.account_page.upcast_ref(), "change-github-about-box")
    {
        about_root.set_visible(true);
    }
    let narrow_about = find_css(
        narrow.account_page.upcast_ref(),
        "change-github-about-frame",
    )
    .expect("narrow about");
    let narrow_window = present_management(&narrow.account_scroll, 1000);
    pump_until("narrow about has a width", || narrow_about.width() > 0);
    let narrow_width = narrow_about.width();
    assert_eq!(
        narrow_width,
        super::repo_card::repo_management_content_width(1000)
    );
    assert!(narrow_width < REPO_CARD_CONTENT_WIDTH);
    assert!(narrow_width <= center_about.width());

    let short_rm = build_github_home_pane();
    show_idle_actions(&short_rm.publish_push, &short_rm.panel.links.root);
    let short_rm_window = present_child(&short_rm.account_scroll, 299, 160);
    assert_no_horizontal_bar(&short_rm.account_scroll);

    let short_center = build_center_preview_page();
    show_idle_actions(&short_center.panel.primary, &short_center.panel.links.root);
    let short_center_scroll = catalog_preview_port(&short_center.page);
    let short_center_window =
        present_child(&short_center_scroll, GITHUB_CATALOG_PREVIEW_WIDTH, 160);
    assert_no_horizontal_bar(&short_center_scroll);

    drop(rm_window);
    drop(center_window);
    drop(narrow_window);
    drop(short_rm_window);
    drop(short_center_window);
}
