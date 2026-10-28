use std::path::PathBuf;

use super::*;

#[test]
fn tools_pane_show_sidebar_hidden_is_false() {
    assert!(!tools_pane_show_sidebar(ToolsPaneMode::Hidden));
    assert!(tools_pane_show_sidebar(ToolsPaneMode::Temporary));
    assert!(tools_pane_show_sidebar(ToolsPaneMode::Persistent));
}

#[test]
fn tools_pane_collapsed_except_persistent() {
    assert!(tools_pane_collapsed(ToolsPaneMode::Hidden));
    assert!(tools_pane_collapsed(ToolsPaneMode::Temporary));
    assert!(!tools_pane_collapsed(ToolsPaneMode::Persistent));
}

#[test]
fn tools_click_away_closes_only_temporary() {
    assert!(!tools_click_away_closes(ToolsPaneMode::Hidden));
    assert!(tools_click_away_closes(ToolsPaneMode::Temporary));
    assert!(!tools_click_away_closes(ToolsPaneMode::Persistent));
    assert!(!tools_enable_hide_gesture(ToolsPaneMode::Temporary));
    assert!(!tools_enable_hide_gesture(ToolsPaneMode::Persistent));
    assert!(!tools_enable_hide_gesture(ToolsPaneMode::Hidden));
}

#[test]
fn tools_shifts_layout_only_persistent() {
    assert!(!tools_shifts_layout(ToolsPaneMode::Hidden));
    assert!(!tools_shifts_layout(ToolsPaneMode::Temporary));
    assert!(tools_shifts_layout(ToolsPaneMode::Persistent));
}

#[test]
fn tools_open_pin_unpin_cycle() {
    assert_eq!(tools_open(ToolsPaneMode::Hidden), ToolsPaneMode::Temporary);
    assert_eq!(
        tools_pin(ToolsPaneMode::Temporary),
        ToolsPaneMode::Persistent
    );
    assert_eq!(
        tools_unpin(ToolsPaneMode::Persistent),
        ToolsPaneMode::Temporary
    );
    assert_eq!(
        tools_open(ToolsPaneMode::Persistent),
        ToolsPaneMode::Persistent
    );
    assert_eq!(tools_pin(ToolsPaneMode::Hidden), ToolsPaneMode::Hidden);
}

#[test]
fn tools_hide_clears_visible_modes() {
    assert_eq!(tools_hide(ToolsPaneMode::Temporary), ToolsPaneMode::Hidden);
    assert_eq!(tools_hide(ToolsPaneMode::Persistent), ToolsPaneMode::Hidden);
    assert_eq!(tools_hide(ToolsPaneMode::Hidden), ToolsPaneMode::Hidden);
    assert_eq!(
        tools_toggle(ToolsPaneMode::Hidden),
        ToolsPaneMode::Temporary
    );
    assert_eq!(
        tools_toggle(ToolsPaneMode::Temporary),
        ToolsPaneMode::Hidden
    );
    assert_eq!(
        tools_toggle(ToolsPaneMode::Persistent),
        ToolsPaneMode::Hidden
    );
}

#[test]
fn tools_reset_expanded_only_on_unload() {
    assert!(!tools_reset_expanded_on_hide(false));
    assert!(tools_reset_expanded_on_hide(true));
}

#[test]
fn tools_slide_at_rest_only_at_stops() {
    assert!(tools_slide_at_rest(0.0));
    assert!(tools_slide_at_rest(TOOLS_SLIDE_HALF));
    assert!(tools_slide_at_rest(TOOLS_SLIDE_FULL));
    assert!(tools_slide_at_rest(0.0005));
    assert!(!tools_slide_at_rest(0.5));
    assert!(!tools_slide_at_rest(1.5));
    assert!(tools_slide_at_rest(f64::NAN));
}

#[test]
fn tools_opening_rest_defers_collapse() {
    assert!(super::tools_opening_rest_defers_collapse(true, 0.0));
    assert!(!super::tools_opening_rest_defers_collapse(true, 1.0));
    assert!(!super::tools_opening_rest_defers_collapse(false, 0.0));
}

#[test]
fn tools_spring_skips_sidebar_resize() {
    assert!(
        !super::tools_spring_skips_sidebar_resize(0.0),
        "progress 0 may set the sidebar width"
    );
    assert!(
        !super::tools_spring_skips_sidebar_resize(1.0),
        "progress 1 may set the sidebar width"
    );
    assert!(
        super::tools_spring_skips_sidebar_resize(0.4),
        "a mid-spring frame must not resize the sidebar"
    );
    assert!(
        !super::tools_spring_skips_sidebar_resize(1.5),
        "cover past half may resize the sidebar"
    );
}

#[test]
fn tools_spring_skips_sidebar_resize_gates_the_width_write() {
    const HOST: &str = include_str!("../app/window/tools_host.rs");
    let width_at = HOST
        .find("fn sync_tools_pane_width")
        .expect("fn sync_tools_pane_width");
    let width_end = HOST[width_at..]
        .find("fn start_tools_width_sync")
        .expect("fn start_tools_width_sync");
    let width_body = &HOST[width_at..width_at + width_end];
    let skip_at = width_body.find("tools_spring_skips_sidebar_resize");
    let max_at = width_body.find("set_max_sidebar_width");
    assert!(
        skip_at.is_some() && max_at.is_some() && skip_at < max_at,
        "inside fn sync_tools_pane_width, tools_spring_skips_sidebar_resize must appear before set_max_sidebar_width (skip={skip_at:?} max={max_at:?})"
    );
}

#[test]
fn arm_tools_open_column_before_play_preview_slide() {
    const HOST: &str = include_str!("../app/window/tools_host.rs");
    let apply_at = HOST
        .find("fn apply_tools_pane_mode")
        .expect("fn apply_tools_pane_mode");
    let apply_end = HOST[apply_at..]
        .find("fn sync_tools_pane_width")
        .expect("fn sync_tools_pane_width");
    let apply_body = &HOST[apply_at..apply_at + apply_end];
    let arm_at = apply_body.find("arm_tools_open_column");
    let play_at = apply_body.find("play_preview_slide");
    assert!(
        arm_at.is_some() && play_at.is_some() && arm_at < play_at,
        "inside fn apply_tools_pane_mode, arm_tools_open_column must appear before play_preview_slide (arm={arm_at:?} play={play_at:?})"
    );
}

#[test]
fn tools_wide_pair_overlay_lock_stays_flat_through_the_open() {
    let content = 2400;
    let clamp = 675;
    assert!(tools_wide_room(content, clamp, false));
    assert_eq!(tools_deployed_width(content, clamp, true, true), 800);
    let lock = tools_overlay_lock_width(0.0, content, 800);
    assert_eq!(lock, tools_overlay_lock_width(0.5, content, 800));
    assert_eq!(lock, tools_overlay_lock_width(1.0, content, 800));
}

#[test]
fn repo_switch_leaves_the_keyboard_unless_tools_already_had_it() {
    const HOST: &str = include_str!("../app/window/tools_host.rs");
    let at = HOST
        .find("fn sync_tools_tabs_on_repo_change")
        .expect("fn sync_tools_tabs_on_repo_change");
    let end = HOST[at..].find("\nfn ").unwrap_or(HOST.len() - at);
    let body = &HOST[at..at + end];
    let checked = body.find("focus_is_tools_widget");
    let grabs: Vec<usize> = body
        .match_indices("grab_tools_terminal_focus")
        .map(|(index, _)| index)
        .collect();
    assert!(
        checked.is_some() && grabs.iter().all(|grab| checked.unwrap() < *grab),
        "switching repositories grabs Tools before it checks whether the keyboard was already there (check={checked:?} grabs={grabs:?})"
    );
    assert!(
        body.contains("add_tools_terminal_tab_in"),
        "a new Tools tab on repository switch still takes the keyboard"
    );
}

#[test]
fn tools_opening_rest_defers() {
    const HOST: &str = include_str!("../app/window/tools_host.rs");
    let apply_at = HOST
        .find("fn apply_tools_pane_mode")
        .expect("fn apply_tools_pane_mode");
    let apply_end = HOST[apply_at..]
        .find("fn sync_tools_pane_width")
        .expect("fn sync_tools_pane_width");
    let apply_body = &HOST[apply_at..apply_at + apply_end];
    let defer_at = apply_body.find("tools_opening_rest_defers_collapse");
    let wide_at = apply_body.find("sync_tools_wide_room");
    assert!(
        defer_at.is_some() && wide_at.is_some() && defer_at < wide_at,
        "inside fn apply_tools_pane_mode, tools_opening_rest_defers_collapse must appear before the first sync_tools_wide_room (defer={defer_at:?} wide={wide_at:?})"
    );
    let width_at = HOST
        .find("fn sync_tools_pane_width")
        .expect("fn sync_tools_pane_width");
    let width_end = HOST[width_at..]
        .find("fn start_tools_width_sync")
        .expect("fn start_tools_width_sync");
    let width_body = &HOST[width_at..width_at + width_end];
    let defer_w = width_body.find("tools_opening_rest_defers_collapse");
    let wide_w = width_body.find("sync_tools_wide_room");
    assert!(
        defer_w.is_some() && wide_w.is_some() && defer_w < wide_w,
        "inside fn sync_tools_pane_width, tools_opening_rest_defers_collapse must appear before sync_tools_wide_room (defer={defer_w:?} wide={wide_w:?})"
    );
}

#[test]
fn tools_column_below_header_matches_the_margin_floor() {
    assert!(tools_column_below_header(0));
    assert!(tools_column_below_header(15));
    assert!(!tools_column_below_header(FILE_HEADER_MARGIN_X));
    assert!(!tools_column_below_header(400));
}

#[test]
fn tools_half_width_is_half_content() {
    assert_eq!(TOOLS_FRACTION, 0.5);
    assert_eq!(tools_half_width(1000), 500);
    assert_eq!(tools_half_width(999), 500);
    assert_eq!(tools_half_width(1), 1);
    assert_eq!(tools_half_width(0), 1);
    assert_eq!(tools_width_preset().2, 0.5);
}

#[test]
fn tools_sidebar_extent_overlay_locks_half_dock_uses_fraction() {
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Temporary, 1000, 500, 1.0),
        (TOOLS_MIN, 500.0, 0.5)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Temporary, 800, 400, 1.0),
        (TOOLS_MIN, 400.0, 0.5)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Temporary, 1000, 500, 2.0),
        (TOOLS_MIN, TOOLS_MAX, 0.5)
    );
    assert!(tools_cover_is_full(2.0));
    assert!(!tools_cover_is_full(1.0));
    assert_eq!(
        tools_extent_sig(ToolsPaneMode::Temporary, 800, 400, 2.0),
        tools_extent_sig(ToolsPaneMode::Temporary, 1000, 500, 2.0)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Persistent, 1000, 500, 1.0),
        (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Persistent, 800, 400, 1.0),
        (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
    );
    assert_eq!(
        tools_extent_sig(ToolsPaneMode::Persistent, 800, 400, 1.0),
        tools_extent_sig(ToolsPaneMode::Persistent, 1000, 500, 1.0)
    );
    assert_ne!(
        tools_extent_sig(ToolsPaneMode::Temporary, 800, 400, 1.0),
        tools_extent_sig(ToolsPaneMode::Temporary, 1000, 500, 1.0)
    );
    assert!(tools_overlay_closes_by_translate());
    assert!(tools_overlay_width_follows_progress(
        ToolsPaneMode::Temporary
    ));
    assert!(!tools_overlay_width_follows_progress(ToolsPaneMode::Hidden));
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Hidden, 1000, 500, 0.5),
        tools_width_preset()
    );
    assert_ne!(
        tools_extent_sig(ToolsPaneMode::Temporary, 1000, 500, 1.0),
        tools_extent_sig(ToolsPaneMode::Temporary, 1000, 500, 2.0)
    );
}

#[test]
fn tools_overlay_lock_width_grows_from_half_to_full() {
    assert_eq!(tools_overlay_lock_width(0.0, 1000, 500), 500);
    assert_eq!(tools_overlay_lock_width(1.0, 1000, 500), 500);
    assert_eq!(tools_overlay_lock_width(1.5, 1000, 500), 750);
    assert_eq!(tools_overlay_lock_width(2.0, 1000, 500), 1000);
    assert_eq!(tools_overlay_lock_width(2.0, 0, 1), 1);
}

#[test]
fn tools_wide_room_budget_and_leave_hysteresis() {
    assert_eq!(TOOLS_WIDE_COLUMNS, 3);
    assert_eq!(TOOLS_WIDE_LEAVE_PX, 48);
    let clamp = 675;
    let enter = clamp * TOOLS_WIDE_COLUMNS;
    assert_eq!(enter, 2025);
    // Under the line: does not enter.
    assert!(!tools_wide_room(enter - 1, clamp, false));
    // Exactly 3 * clamp: enters and stays.
    assert!(tools_wide_room(enter, clamp, false));
    assert!(tools_wide_room(enter, clamp, true));
    // Above the line: enters and stays.
    assert!(tools_wide_room(enter + 200, clamp, false));
    assert!(tools_wide_room(enter + 200, clamp, true));
    // Inside the 48px leave band: stays wide once entered, does not enter from narrow.
    assert!(tools_wide_room(enter - 1, clamp, true));
    assert!(tools_wide_room(enter - TOOLS_WIDE_LEAVE_PX, clamp, true));
    assert!(!tools_wide_room(enter - TOOLS_WIDE_LEAVE_PX, clamp, false));
    // More than 48px below the line: leaves wide.
    assert!(!tools_wide_room(
        enter - TOOLS_WIDE_LEAVE_PX - 1,
        clamp,
        true
    ));
    // Non-positive inputs never report wide.
    assert!(!tools_wide_room(0, clamp, true));
    assert!(!tools_wide_room(enter, 0, true));
}

#[test]
fn tools_compare_collapses_unless_the_room_is_wide() {
    let clamp = 675;
    let enter = clamp * TOOLS_WIDE_COLUMNS;
    assert_eq!(enter, 2025);
    // 1400px used to keep both files, each at about a quarter of the file area.
    assert!(!tools_wide_room(1400, clamp, false));
    assert!(
        tools_compare_collapses(false),
        "under three columns the room is not wide"
    );
    assert!(
        !tools_compare_collapses(true),
        "a wide room keeps both files"
    );
    assert!(
        tucked_file_row_dims(true, false),
        "a narrow Tools open dims the tucked file's selection"
    );
    assert!(
        !tucked_file_row_dims(true, true),
        "a wide Tools open keeps both selections full"
    );
    assert!(!tucked_file_row_dims(false, false));
    assert!(tools_wide_room(enter, clamp, false));
    assert!(tools_wide_room(enter - TOOLS_WIDE_LEAVE_PX, clamp, true));
    assert!(!tools_wide_room(
        enter - TOOLS_WIDE_LEAVE_PX - 1,
        clamp,
        true
    ));
}

#[test]
fn tools_wide_pair_shares_the_file_area_in_thirds() {
    let clamp = 675;
    // Wider than three document columns. The fixed column is not a third.
    let content = 2400;
    assert!(tools_wide_room(content, clamp, false));
    assert_ne!(clamp, content / 3);
    let deployed = tools_deployed_width(content, clamp, true, true);
    assert_eq!(
        deployed,
        content / 3,
        "wide two-file Tools column is one third of {content}"
    );
    let host = content - deployed;
    let file = host / 2;
    assert!(
        (file - deployed).abs() <= 1,
        "each file {file}px stays within one pixel of Tools {deployed}px"
    );
    // 2026 is the first pixel past three columns (2025). Thirds are 675, plus one spare pixel.
    let edge = 2026;
    let edge_tools = tools_deployed_width(edge, clamp, true, true);
    assert_eq!(edge_tools, edge / 3);
    let edge_file = (edge - edge_tools) / 2;
    assert!(
        (edge_file - edge_tools).abs() <= 1,
        "2026 splits as thirds with at most one pixel left over"
    );
    assert_eq!(
        edge_file + edge_file + edge_tools + ((edge - edge_tools) % 2),
        edge
    );
    // One document keeps the fixed column. A narrow pair stays half the host.
    assert_eq!(tools_deployed_width(content, clamp, true, false), clamp);
    assert_eq!(
        tools_deployed_width(1100, clamp, false, true),
        tools_half_width(1100)
    );
    let host = include_str!("../app/window/tools_host.rs");
    assert!(host.contains("fn tools_pair_open"));
    assert!(host.contains("reload.editor.compare_showing()"));
    assert!(host.contains("set_editor_pair_thirds(thirds)"));
    let slide = include_str!("../host/linux/common/tools/slide.rs");
    assert!(slide.contains("self.pair.get()"));
}

#[test]
fn tools_wide_markdown_split_shares_the_file_area_in_thirds() {
    let clamp = 675;
    let content = 2400;
    assert!(tools_wide_room(content, clamp, false));
    assert_ne!(clamp, content / 3);
    assert!(
        tools_shares_thirds(false, true),
        "a markdown Split takes a third"
    );
    assert!(tools_shares_thirds(true, false), "a compare takes a third");
    assert!(
        !tools_shares_thirds(false, false),
        "one pane stays on the column cap"
    );
    let deployed = tools_deployed_width(content, clamp, true, tools_shares_thirds(false, true));
    assert_eq!(
        deployed,
        content / 3,
        "wide markdown Split Tools column is one third of {content}"
    );
    let host = content - deployed;
    let half = host / 2;
    assert!(
        (half - deployed).abs() <= 1,
        "Preview and Editor {half}px stay within one pixel of Tools {deployed}px"
    );
    assert_eq!(
        tools_deployed_width(content, clamp, true, tools_shares_thirds(false, false)),
        clamp,
        "a page outside this flag keeps the fixed column"
    );
    assert_eq!(
        tools_deployed_width(1100, clamp, false, tools_shares_thirds(false, true)),
        tools_half_width(1100),
        "a narrow Split stays half the file area"
    );
    let host = include_str!("../app/window/tools_host.rs");
    assert!(host.contains("tools_shares_thirds"));
    assert!(host.contains("document_column_thirds"));
    assert!(host.contains("set_editor_pair_thirds(wide && thirds)"));
    let column = host
        .find("fn tools_column_thirds")
        .expect("tools_column_thirds");
    let column_body = &host[column..host.find("fn arm_tools_open_column").expect("arm")];
    assert!(
        column_body.contains("\"editor\""),
        "History and GitHub stay on the document column"
    );
    assert!(
        !column_body.contains("markdown_column_thirds"),
        "a source file on Files takes the same third"
    );
    let arm = host
        .find("fn arm_tools_open_column")
        .expect("arm_tools_open_column");
    let arm_body = &host[arm..host.find("fn sync_tools_wide_room").expect("sync")];
    let anim_off = arm_body
        .find("set_gtk_enable_animations(false)")
        .expect("animation off");
    assert!(
        arm_body[..anim_off].contains("tools_pair_open"),
        "only a wide compare pops the sidebar in before the spring"
    );
    assert!(
        !arm_body.contains("if wide && thirds"),
        "a markdown page must keep the Tools slide"
    );
    let editor = include_str!("../host/linux/common/worktree/editor.rs");
    let thirds_fn = editor
        .find("fn markdown_column_thirds")
        .expect("markdown_column_thirds");
    let thirds_body = &editor[thirds_fn..];
    let thirds_body = &thirds_body[..thirds_body
        .find("fn compare_slide_progress")
        .expect("next fn")];
    assert!(thirds_body.contains("md_mode.is_visible()"));
    assert!(thirds_body.contains("!self.compare_showing()"));
    assert!(
        !thirds_body.contains("MdViewMode::Split"),
        "Preview and Editor keep the same third"
    );
    let pin = editor.find("fn pin_wrap_holds").expect("pin_wrap_holds");
    let pin_body = &editor[pin..];
    let pin_body = &pin_body[..pin_body.find("fn unpin_wrap_holds").expect("unpin")];
    assert!(
        pin_body.contains("markdown_column_thirds"),
        "a wide markdown editor wraps with the live column"
    );
    assert!(pin_body.contains("view_wrap_hold.unpin()"));
    assert!(pin_body.contains("compare_left_wrap_hold.pin()"));
    assert!(pin_body.contains("compare_right_wrap_hold.pin()"));
}

#[test]
fn tools_wide_deployed_column_leaves_two_pane_host() {
    let clamp = 675;
    let content = 2200;
    let wide = tools_wide_room(content, clamp, false);
    assert!(wide);
    let deployed = tools_deployed_width(content, clamp, wide, false);
    assert_eq!(deployed, clamp);
    let inset = tools_empty_inset(1.0, content, deployed);
    assert_eq!(inset, clamp);
    let leftover = content - inset;
    assert_eq!(leftover, content - clamp);
    assert!(leftover >= 2 * clamp);
    // Lock width stays at clamp_px across 0..=1, grows to full content at 2.0.
    assert_eq!(tools_overlay_lock_width(0.0, content, deployed), clamp);
    assert_eq!(tools_overlay_lock_width(0.5, content, deployed), clamp);
    assert_eq!(tools_overlay_lock_width(1.0, content, deployed), clamp);
    assert_eq!(tools_overlay_lock_width(2.0, content, deployed), content);
    assert_eq!(tools_empty_inset(2.0, content, deployed), content);
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Temporary, content, deployed, 1.0),
        (TOOLS_MIN, f64::from(clamp), TOOLS_FRACTION)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Temporary, content, deployed, 2.0),
        (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
    );
    assert_eq!(
        tools_sidebar_extent(ToolsPaneMode::Persistent, content, deployed, 1.0),
        (TOOLS_MIN, TOOLS_MAX, TOOLS_FRACTION)
    );
    assert!(tools_preview_after_only(ToolsPaneMode::Persistent));
    // DPI change changes deployed width and therefore tools_extent_sig.
    let hi_dpi_deployed = tools_deployed_width(content, 775, true, false);
    assert_ne!(
        tools_extent_sig(ToolsPaneMode::Temporary, content, deployed, 1.0),
        tools_extent_sig(ToolsPaneMode::Temporary, content, hi_dpi_deployed, 1.0)
    );
}

#[test]
fn tools_should_auto_open_checks_pref_latch_mode_width_and_rest() {
    let clamp = 675;
    let under = tools_wide_room(2024, clamp, false);
    let on_line = tools_wide_room(2025, clamp, false);
    assert!(!under);
    assert!(on_line);
    // Preference off.
    assert!(!tools_should_auto_open(
        false,
        false,
        ToolsPaneMode::Hidden,
        on_line,
        0.0
    ));
    // Session latch set.
    assert!(!tools_should_auto_open(
        true,
        true,
        ToolsPaneMode::Hidden,
        on_line,
        0.0
    ));
    // Tools already visible.
    assert!(!tools_should_auto_open(
        true,
        false,
        ToolsPaneMode::Temporary,
        on_line,
        1.0
    ));
    assert!(!tools_should_auto_open(
        true,
        false,
        ToolsPaneMode::Persistent,
        on_line,
        0.0
    ));
    // Width under the line.
    assert!(!tools_should_auto_open(
        true,
        false,
        ToolsPaneMode::Hidden,
        under,
        0.0
    ));
    // Width on the line at rest.
    assert!(tools_should_auto_open(
        true,
        false,
        ToolsPaneMode::Hidden,
        on_line,
        0.0
    ));
    // Not at rest (mid-spring).
    assert!(!tools_should_auto_open(
        true,
        false,
        ToolsPaneMode::Hidden,
        on_line,
        0.4
    ));
    // Off-to-on preference edge clears the latch.
    assert!(tools_wide_pref_clears_latch(false, true));
    assert!(!tools_wide_pref_clears_latch(true, true));
    assert!(!tools_wide_pref_clears_latch(true, false));
    assert!(!tools_wide_pref_clears_latch(false, false));
}

#[test]
fn tools_preview_after_only_while_docked() {
    assert!(!tools_preview_after_only(ToolsPaneMode::Hidden));
    assert!(!tools_preview_after_only(ToolsPaneMode::Temporary));
    assert!(tools_preview_after_only(ToolsPaneMode::Persistent));
}

#[test]
fn tools_preview_slide_overlay_not_dock() {
    assert_eq!(tools_preview_slide_to(ToolsPaneMode::Hidden, false), 0.0);
    assert_eq!(tools_preview_slide_to(ToolsPaneMode::Temporary, false), 1.0);
    assert_eq!(tools_preview_slide_to(ToolsPaneMode::Temporary, true), 2.0);
    assert_eq!(tools_preview_slide_to(ToolsPaneMode::Persistent, true), 0.0);
    assert!(tools_preview_slide_animates(
        ToolsPaneMode::Hidden,
        ToolsPaneMode::Temporary
    ));
    assert!(tools_preview_slide_animates(
        ToolsPaneMode::Temporary,
        ToolsPaneMode::Hidden
    ));
    assert!(!tools_preview_slide_animates(
        ToolsPaneMode::Temporary,
        ToolsPaneMode::Persistent
    ));
    assert!(!tools_preview_slide_animates(
        ToolsPaneMode::Persistent,
        ToolsPaneMode::Temporary
    ));
    assert!(!tools_preview_slide_animates(
        ToolsPaneMode::Persistent,
        ToolsPaneMode::Hidden
    ));
    assert_eq!(TOOLS_SLIDE_DAMPING_RATIO, 1.0);
    assert_eq!(TOOLS_SLIDE_MASS, 0.5);
    assert_eq!(TOOLS_SLIDE_STIFFNESS, 500.0);
}

#[test]
fn tools_preview_slide_x_pushes_after_left() {
    assert_eq!(tools_preview_slide_x(0.0, 1000, 500), 0.0);
    assert_eq!(tools_preview_slide_x(1.0, 1000, 500), -500.0);
    assert_eq!(tools_preview_slide_x(0.5, 1000, 500), -250.0);
    assert_eq!(tools_preview_slide_x(2.0, 1000, 500), -1000.0);
    assert_eq!(tools_preview_slide_x(1.0, 2100, 675), -675.0);
    assert_eq!(tools_preview_slide_x(2.0, 2100, 675), -2100.0);
    assert!(tools_preview_slide_settled(1.0, 1.0));
    assert!(!tools_preview_slide_settled(0.0, 1.0));
}

#[test]
fn t14_tools_content_slide_editor_github_wizard_inset() {
    assert_eq!(
        tools_content_slide(ToolsContentKind::Editor),
        ToolsContentSlide::Inset
    );
    assert_eq!(
        tools_content_slide(ToolsContentKind::GitHub),
        ToolsContentSlide::Inset
    );
    assert_eq!(
        tools_content_slide(ToolsContentKind::Wizard),
        ToolsContentSlide::Inset
    );
}

#[test]
fn t15_tools_content_slide_preview_diff_translate() {
    assert_eq!(
        tools_content_slide(ToolsContentKind::PreviewDiff),
        ToolsContentSlide::Translate
    );
}

#[test]
fn t16_apply_tools_pane_mode_slides_extra_content() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("add_content_slide"));
    assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
    assert!(WINDOW.contains("fn set_conflict_compare_chrome"));
    assert!(WINDOW.contains("Local Commit Data") || WINDOW.contains("CONFLICT_LOCAL_TITLE"));
    assert!(!WINDOW.contains("wrap_preview_idle(&conflicts.editor_stack"));
    assert!(WINDOW.contains("wrap_preview_idle(&github_home.content"));
    let start = WINDOW
        .find("fn apply_preview_slide")
        .expect("apply_preview_slide");
    let rest = &WINDOW[start..];
    let end = rest
        .find("fn add_content_slide")
        .unwrap_or(rest.len().min(800));
    let body = &rest[..end];
    assert!(body.contains("extra_slides"));
}

#[test]
fn t1_play_preview_slide_uses_tools_split_clock() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("set_slide_clock(tools_split.clone().upcast())"));
    let start = WINDOW
        .find("fn play_preview_slide")
        .expect("play_preview_slide");
    let rest = &WINDOW[start..];
    let end = rest.find("fn refresh_open_button").unwrap_or(900);
    let body = &rest[..end];
    assert!(body.contains("slide_clock_widget"));
    assert!(!body.contains("self.stack.is_mapped()"));
    assert!(body.contains("overlay_spring"));
    const SLIDE: &str = include_str!("../host/linux/common/tools/slide.rs");
    assert!(SLIDE.contains("anim.set_clamp(true)"));
    assert!(!SLIDE.contains("set_clamp(to < 0.5)"));
}

#[test]
fn t2_tools_content_slide_live_all_pages() {
    assert!(tools_content_slide_live(ToolsContentKind::Editor));
    assert!(tools_content_slide_live(ToolsContentKind::GitHub));
    assert!(tools_content_slide_live(ToolsContentKind::Wizard));
    assert!(tools_content_slide_live(ToolsContentKind::PreviewDiff));
    assert!(!tools_slide_holds_editor_wrap());
    assert!(tools_slide_progress_is_rest(0.0));
    assert!(tools_slide_progress_is_rest(1.0));
    assert!(tools_slide_progress_is_rest(2.0));
    assert!(!tools_slide_progress_is_rest(0.5));
    assert!(!tools_slide_progress_is_rest(1.5));
}

#[test]
fn t3_editor_github_wizard_clips_live_inset() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(!WINDOW.contains("inset_at_rest"));
    assert!(WINDOW.contains("wrap_preview_idle(&editor.stack"));
    let editor = WINDOW.find("let editor_slide").expect("editor_slide");
    let chunk = &WINDOW[editor..editor + 120];
    assert!(chunk.contains("PreviewSlideLayout::inset()"));
    assert!(WINDOW.contains("fn set_conflict_compare_chrome"));
    assert!(!WINDOW.contains("let wizard_slide"));
    let github = WINDOW.find("let github_slide").expect("github_slide");
    assert!(WINDOW[github..github + 80].contains("PreviewSlideLayout::inset()"));
    assert!(WINDOW.contains("freeze_wrap_for_slide"));
    assert!(WINDOW.contains("hold_slide_wrap(true)"));
    assert!(WINDOW.contains("let empty_slide = PreviewSlideLayout::inset();"));
    assert!(WINDOW.contains("let binary_slide = PreviewSlideLayout::inset();"));
}

#[test]
fn tools_maximize_uses_focus_legacy_systray() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn sync_tools_full_button")
        .expect("sync_tools_full_button");
    let rest = &WINDOW[start..];
    let end = rest.find("const TOOLS_PANE_CSS").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("\"focus-legacy-systray-symbolic\""));
    assert!(
        !body.contains("\"window-restore-symbolic\""),
        "maximize and restore share the stacked-panel glyph"
    );
    assert!(
        !body.contains("\"window-maximize-symbolic\""),
        "maximize must use the stacked-panel glyph, not the window chrome"
    );
    assert!(WINDOW.contains(".icon_name(\"focus-legacy-systray-symbolic\")"));
    let css_start = WINDOW.find("const TOOLS_PANE_CSS").expect("TOOLS_PANE_CSS");
    let css = &WINDOW[css_start
        ..WINDOW
            .find("pub(crate) fn install_tools_pane_css")
            .expect("install")];
    assert!(css.contains("button.tools-maximize:not(:checked) image"));
    assert!(css.contains("-gtk-icon-transform: scaleX(-1)"));
    assert!(
        css.contains("tabbox.single-tab tab"),
        "Adwaita drops the tab pill for one page; Tools must paint it"
    );
    assert!(
        !css.contains("background: none"),
        "single-tab override must restore the selected-tab fill"
    );
    let actions = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/icons/Adwaita/chrome");
    let path = actions.join("focus-legacy-systray-symbolic.svg");
    assert!(path.is_file(), "vendored icon missing: {}", path.display());
}

#[test]
fn t4_apply_tools_expanded_plays_cover_spring() {
    assert!(tools_cover_animates());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn apply_tools_expanded")
        .expect("apply_tools_expanded");
    let rest = &WINDOW[start..];
    let end = rest.find("fn sync_tools_full_button").unwrap_or(700);
    let body = &rest[..end];
    assert!(body.contains("tools_cover_animates"));
    assert!(body.contains("play_preview_slide"));
}

#[test]
fn t5_tools_overlay_keeps_content_input_while_shown() {
    assert!(!tools_overlay_keeps_content_input(ToolsPaneMode::Hidden));
    assert!(tools_overlay_keeps_content_input(ToolsPaneMode::Temporary));
    assert!(tools_overlay_keeps_content_input(ToolsPaneMode::Persistent));
}

#[test]
fn t6_tools_overlay_is_content_bin() {
    assert!(tools_overlay_is_content_bin("widget", true, &[]));
    assert!(!tools_overlay_is_content_bin("widget", false, &[]));
    assert!(!tools_overlay_is_content_bin(
        "widget",
        true,
        &["background"]
    ));
    assert!(!tools_overlay_is_content_bin(
        "widget",
        true,
        &["sidebar-pane"]
    ));
    assert!(!tools_overlay_is_content_bin("dimming", true, &[]));
}

#[test]
fn t7_apply_tools_pane_mode_restores_content_input() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn apply_tools_pane_mode")
        .expect("apply_tools_pane_mode");
    let rest = &WINDOW[start..];
    let end = rest.find("fn sync_tools_pane_width").unwrap_or(1200);
    let body = &rest[..end];
    assert!(body.contains("tools_split_enable_content"));
    assert!(body.contains("tools_overlay_closes_by_translate"));
    assert!(body.contains("set_show_sidebar(false)"));
    assert!(!body.contains("Keep the overlay mapped and shrink"));
    assert!(WINDOW.contains("widget.set_can_focus(true)"));
}

#[test]
fn t8_click_shield_still_untargetable() {
    assert!(tools_overlay_is_click_shield("widget", false));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn tools_split_passthrough_preview"));
    let start = WINDOW
        .find("fn tools_split_enable_content")
        .expect("tools_split_enable_content");
    let rest = &WINDOW[start..];
    let end = rest.find("fn apply_tools_expanded").unwrap_or(600);
    let body = &rest[..end];
    assert!(body.contains("tools_split_passthrough_preview"));
    assert!(body.contains("set_can_focus(true)"));
}

#[test]
fn t9_tools_split_css_hides_overlay_shadow() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("overlay-split-view.tools-split > shadow"));
    assert!(WINDOW.contains("overlay-split-view.tools-split > border"));
    assert!(WINDOW.contains("overlay-split-view.tools-split > outline"));
    assert!(WINDOW.contains("overlay-split-view.tools-split > widget.background"));
}

#[test]
fn t11_pane_rules_are_shared_start_and_end() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let start = CSS.find(".pane-rule-start {").expect("pane-rule-start");
    let end = CSS.find(".pane-rule-end {").expect("pane-rule-end");
    let start_block = &CSS[start..start + 80];
    let end_block = &CSS[end..end + 80];
    assert!(start_block.contains("border-right: 1px solid @borders"));
    assert!(end_block.contains("border-left: 1px solid @borders"));
    assert!(CSS.contains("overlay-split-view.pane-split > border"));
    assert!(!start_block.contains('#'));
    assert!(!end_block.contains('#'));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("add_css_class(\"pane-rule-start\")"));
    assert!(WINDOW.contains("add_css_class(\"pane-rule-end\")"));
    assert!(WINDOW.contains("before_col.add_css_class(\"pane-rule-start\")"));
    assert!(WINDOW.contains("MdSplitLayout::new()"));
    assert!(
        !CSS.contains(".preview-after {\n  border-left:"),
        "After must not inset Current; the divider stays on Before"
    );
    assert!(WINDOW.contains("add_css_class(\"pane-split\")"));
}

#[test]
fn t10_tools_split_dimming_stays_transparent() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("overlay-split-view.tools-split > dimming"));
    assert!(WINDOW.contains("background-color: transparent"));
}

#[test]
fn tools_empty_inset_recenters_in_remaining_half() {
    assert_eq!(tools_empty_inset(0.0, 1000, 500), 0);
    assert_eq!(tools_empty_inset(1.0, 1000, 500), 500);
    assert_eq!(tools_empty_inset(0.5, 1000, 500), 250);
    assert_eq!(tools_empty_inset(2.0, 1000, 500), 1000);
    assert_eq!(tools_empty_inset(1.0, 0, 1), 0);
    assert_eq!(tools_empty_inset(0.5, 2100, 675), 338);
    assert_eq!(tools_empty_inset(1.0, 2100, 675), 675);
    assert_eq!(tools_empty_inset(1.5, 2100, 675), 1388);
    assert_eq!(tools_empty_inset(2.0, 2100, 675), 2100);
}

#[test]
fn tools_overlay_click_shield_is_empty_widget_node() {
    assert!(tools_overlay_is_click_shield("widget", false));
    assert!(!tools_overlay_is_click_shield("widget", true));
    assert!(!tools_overlay_is_click_shield("dimming", false));
    assert!(!tools_overlay_is_click_shield("shadow", false));
}

#[test]
fn tools_split_pin_sidebar_while_visible() {
    assert!(!tools_split_pin_sidebar(ToolsPaneMode::Hidden));
    assert!(tools_split_pin_sidebar(ToolsPaneMode::Temporary));
    assert!(tools_split_pin_sidebar(ToolsPaneMode::Persistent));
}

#[test]
fn tools_escape_hides_only_temporary_when_focused() {
    assert!(tools_escape_hides(ToolsPaneMode::Temporary, true));
    assert!(!tools_escape_hides(ToolsPaneMode::Temporary, false));
    assert!(!tools_escape_hides(ToolsPaneMode::Persistent, true));
    assert!(!tools_escape_hides(ToolsPaneMode::Hidden, true));
}

#[test]
fn tools_tab_bar_keeps_a_pill_for_one_tab() {
    assert!(!tools_tab_bar_expand_tabs());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("set_expand_tabs(pane::tools_tab_bar_expand_tabs())"));
    assert!(WINDOW.contains("tabbox.single-tab tab"));
}

#[test]
fn tools_toggle_expanded_enabled_when_repo_open() {
    assert!(tools_toggle_expanded_enabled(true));
    assert!(!tools_toggle_expanded_enabled(false));
}

#[test]
fn tools_maximize_shortcut_opens_when_hidden() {
    assert_eq!(
        tools_maximize_shortcut(false, false),
        ToolsMaximizeNext::OpenMaximized
    );
    assert_eq!(
        tools_maximize_shortcut(false, true),
        ToolsMaximizeNext::OpenMaximized
    );
    assert_eq!(
        tools_maximize_shortcut(true, false),
        ToolsMaximizeNext::SetExpanded(true)
    );
    assert_eq!(
        tools_maximize_shortcut(true, true),
        ToolsMaximizeNext::SetExpanded(false)
    );
}

#[test]
fn tools_file_preview_restores_half_only_when_maximized() {
    assert!(tools_file_preview_restores_half(true, true));
    assert!(!tools_file_preview_restores_half(true, false));
    assert!(!tools_file_preview_restores_half(false, true));
    assert!(!tools_file_preview_restores_half(false, false));
}

#[test]
fn tools_maximize_wires_ctrl_shift_brace() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("toggle-tools-expanded"));
    assert!(WINDOW.contains("fn activate_toggle_tools_expanded"));
    assert!(WINDOW.contains("ToolsMaximizeNext::OpenMaximized"));
    assert!(WINDOW.contains("fn restore_tools_half_for_file_preview"));
    assert!(WINDOW.contains("apply_markdown_tools_preview"));
    assert!(WINDOW.contains("TOOLS_MAXIMIZE_ACCEL"));
    let present = WINDOW
        .find("pub(crate) fn present_worktree_file")
        .expect("present_worktree_file");
    let present_body = &WINDOW[present..present + 420];
    assert!(present_body.contains("restore_tools_half_for_file_preview"));
    let change = WINDOW
        .find("pub(crate) fn show_change_sides")
        .expect("show_change_sides");
    let change_body = &WINDOW[change..change + 520];
    assert!(change_body.contains("restore_tools_half_for_file_preview"));
    let stash = WINDOW
        .find("pub(crate) fn show_stash_file_sides")
        .expect("show_stash_file_sides");
    let stash_body = &WINDOW[stash..stash + 520];
    assert!(stash_body.contains("restore_tools_half_for_file_preview"));
    let history = WINDOW
        .find("reload.preview.present_hunk_toggle(false, sides.binary)")
        .expect("history show_sides");
    let around = &WINDOW[history.saturating_sub(220)..history + 80];
    assert!(around.contains("restore_tools_half_for_file_preview"));
    const MAIN: &str = include_str!("../../src/main.rs");
    assert!(MAIN.contains("win.toggle-tools-expanded"));
    assert!(MAIN.contains("TOOLS_MAXIMIZE_ACCEL"));
    assert!(MAIN.contains("TOOLS_MAXIMIZE_ACCEL_US"));
    const CHROME: &str = include_str!("../../src/app/chrome.rs");
    assert!(CHROME.contains("Maximize Tools pane"));
    assert!(CHROME.contains("<Ctrl><Shift>braceright"));
}

#[test]
fn tools_close_tab_wires_ctrl_shift_w_and_busy_confirm() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("close-tools-tab"));
    assert!(WINDOW.contains("fn activate_close_tools_tab"));
    assert!(WINDOW.contains("fn confirm_close_busy_tools_tab"));
    assert!(WINDOW.contains("tools_close_tab_needs_confirm"));
    assert!(
        WINDOW.contains("tools_ignore_tabs.get()"),
        "Close Repository must not confirm each busy tab"
    );
    assert!(WINDOW.contains("AlertDialog"));
    assert!(WINDOW.contains("Close tab"));
    const MAIN: &str = include_str!("../../src/main.rs");
    assert!(MAIN.contains("win.close-tools-tab"));
    assert!(MAIN.contains("<Control><Shift>w"));
    const CHROME: &str = include_str!("../../src/app/chrome.rs");
    assert!(CHROME.contains("Close Tools tab"));
    assert!(CHROME.contains("<Ctrl><Shift>w"));
}

#[test]
fn tools_input_owns_keys_terminal_and_pane() {
    assert!(tools_input_owns_keys("vte-terminal", &[]));
    assert!(tools_input_owns_keys("widget", &["tools-pane"]));
    assert!(tools_input_owns_keys("centerbox", &["tools-pane-tabs"]));
    assert!(!tools_input_owns_keys("listbox", &["history-list"]));
    assert!(!tools_input_owns_keys("textview", &["changes-composer"]));
}

#[test]
fn tools_sidebar_keys_yield_to_terminal_except_escape_hide() {
    assert!(tools_sidebar_keys_proceed(
        true,
        false,
        ToolsPaneMode::Temporary
    ));
    assert!(!tools_sidebar_keys_proceed(
        true,
        true,
        ToolsPaneMode::Temporary
    ));
    assert!(tools_sidebar_keys_proceed(
        true,
        true,
        ToolsPaneMode::Persistent
    ));
    assert!(!tools_sidebar_keys_proceed(
        false,
        false,
        ToolsPaneMode::Temporary
    ));
}

#[test]
fn tools_terminal_owns_only_the_vte() {
    assert!(tools_terminal_owns_keys("vte-terminal", &[]));
    assert!(tools_terminal_owns_keys("widget", &["tools-terminal"]));
    assert!(!tools_terminal_owns_keys("widget", &["tools-pane"]));
    assert!(!tools_terminal_owns_keys("centerbox", &["tools-pane-tabs"]));
}

#[test]
fn tools_terminal_key_yields_while_focused() {
    assert_eq!(tools_terminal_key(false), ToolsTerminalKey::Pass);
    assert_eq!(
        tools_terminal_key(true),
        ToolsTerminalKey::Yield,
        "Esc and every other key stay in the terminal"
    );
}

fn accel_actions(source: &str) -> Vec<&str> {
    let marker = "set_accels_for_action(\"";
    let mut rest = source;
    let mut out = Vec::new();
    while let Some(index) = rest.find(marker) {
        rest = &rest[index + marker.len()..];
        let Some(end) = rest.find('"') else {
            break;
        };
        out.push(&rest[..end]);
        rest = &rest[end..];
    }
    out
}

/// Startup chord list for one `set_accels_for_action` call.
/// `TOOLS_MAXIMIZE_ACCEL` names are resolved to the same strings `pane.rs` stores.
fn startup_accel_keys(source: &str) -> Vec<(String, Vec<String>)> {
    let marker = "set_accels_for_action(";
    let mut rest = source;
    let mut out = Vec::new();
    while let Some(index) = rest.find(marker) {
        rest = &rest[index + marker.len()..];
        let Some(end) = rest.find(';') else {
            break;
        };
        let call = rest[..end]
            .replace(
                "TOOLS_MAXIMIZE_ACCEL_US",
                "\"<Control><Shift>bracketright\"",
            )
            .replace("TOOLS_MAXIMIZE_ACCEL", "\"<Control><Shift>braceright\"");
        rest = &rest[end..];
        let Some(quote) = call.find('"') else {
            continue;
        };
        let action_at = quote + 1;
        let Some(action_end) = call[action_at..].find('"') else {
            continue;
        };
        let action = call[action_at..action_at + action_end].to_string();
        let mut keys = Vec::new();
        let mut tail = &call[action_at + action_end + 1..];
        while let Some(start) = tail.find('"') {
            tail = &tail[start + 1..];
            let Some(stop) = tail.find('"') else {
                break;
            };
            keys.push(tail[..stop].to_string());
            tail = &tail[stop + 1..];
        }
        out.push((action, keys));
    }
    out
}

#[test]
fn tools_capture_suspends_startup_accels_except_ctrl_bracketright() {
    let table = tools_capture_accel_table();
    let close = table
        .iter()
        .find(|row| row.action == "win.toggle-tools")
        .expect("toggle-tools");
    assert_eq!(close.normally, &["F4", "<Control>bracketright"]);
    assert_eq!(close.while_terminal, &["<Control>bracketright"]);
    let maximize = table
        .iter()
        .find(|row| row.action == "win.toggle-tools-expanded")
        .expect("toggle-tools-expanded");
    assert_eq!(
        maximize.while_terminal, maximize.normally,
        "Ctrl+Shift+] did not stay bound while the terminal is focused"
    );
    let session = table
        .iter()
        .find(|row| row.action == "win.cycle-tools-session")
        .expect("cycle-tools-session");
    assert_eq!(
        session.while_terminal,
        &["<Control>equal"],
        "Ctrl+= did not stay bound while the terminal is focused"
    );
    for row in table {
        if row.action == "win.toggle-tools"
            || row.action == "win.toggle-tools-expanded"
            || row.action == "win.cycle-tools-session"
        {
            continue;
        }
        assert!(
            row.while_terminal.is_empty(),
            "{} still bound while the terminal is focused",
            row.action
        );
    }
    const MAIN: &str = include_str!("../../src/main.rs");
    const SIDEBAR: &str = include_str!("../../src/app/window/sidebar.rs");
    let startup = startup_accel_keys(MAIN);
    for action in accel_actions(MAIN) {
        let in_table = table.iter().any(|row| row.action == action);
        let cleared = SIDEBAR.contains(&format!("\"{action}\", &[]"));
        assert!(
            in_table || cleared,
            "{action} is not suspended while the terminal is focused"
        );
    }
    for row in table {
        let keys = startup
            .iter()
            .find(|(action, _)| action == row.action)
            .unwrap_or_else(|| panic!("{} missing from main.rs", row.action));
        let listed: Vec<&str> = keys.1.iter().map(String::as_str).collect();
        assert_eq!(
            row.normally,
            listed.as_slice(),
            "{} keys in pane.rs must match main.rs",
            row.action
        );
    }
    let catalog = table
        .iter()
        .find(|row| row.action == "win.github-catalog")
        .expect("github-catalog");
    assert_eq!(catalog.normally, &["<Control><Shift>o"]);
    let list = table
        .iter()
        .find(|row| row.action == "win.open-repository-list")
        .expect("open-repository-list");
    assert_eq!(list.normally, &["<Control>o"]);
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn focus_is_tools_terminal"));
    assert!(!WINDOW.contains("fn release_tools_terminal_space"));
    assert!(!WINDOW.contains("ToolsTerminalKey::Release"));
    assert!(WINDOW.contains("fn sync_terminal_capture_accels"));
    assert!(WINDOW.contains("ToolsTerminalKey::Yield"));
    assert!(WINDOW.contains("focus_is_tools_terminal"));
    assert!(WINDOW.contains("sync_version_step_accels"));
    const CHROME: &str = include_str!("../../src/app/chrome.rs");
    assert!(!CHROME.contains("Leave Tools terminal"));
    assert!(!CHROME.contains("<Alt>Escape"));
}

/// T9: New tab increases count by 1.
#[test]
fn t9_tools_tab_count_after_new_increments() {
    assert!(tools_open_creates_first_tab(0));
    assert!(!tools_open_creates_first_tab(1));
    assert_eq!(tools_tab_count_after_new(0), 1);
    assert_eq!(tools_tab_count_after_new(3), 4);
}

#[test]
fn tools_close_tab_enabled_when_pane_has_pages() {
    assert!(!tools_close_tab_enabled(false, 1));
    assert!(!tools_close_tab_enabled(true, 0));
    assert!(tools_close_tab_enabled(true, 1));
}

#[test]
fn tools_close_tab_confirms_only_busy_live_pty() {
    assert!(tools_close_tab_needs_confirm(true, true));
    assert!(
        !tools_close_tab_needs_confirm(true, false),
        "shell exit drops the pid before close_page"
    );
    assert!(!tools_close_tab_needs_confirm(false, true));
    assert!(!tools_close_tab_needs_confirm(false, false));
    assert_eq!(tools_close_busy_tab_heading(), "Close tab?");
    let body = tools_close_busy_tab_body();
    assert!(body.contains("command is still running"));
    assert!(
        !body.contains('/'),
        "no cmdline or path in the confirm body"
    );
}

/// T10: Close last tab → count 0 and mode Hidden.
#[test]
fn t10_tools_close_last_hides() {
    let remaining = tools_tab_count_after_close(1);
    assert_eq!(remaining, 0);
    assert!(tools_close_last_hides(remaining));
    assert_eq!(tools_hide(ToolsPaneMode::Temporary), ToolsPaneMode::Hidden);
    assert_eq!(tools_hide(ToolsPaneMode::Persistent), ToolsPaneMode::Hidden);
}

/// Shell `exit` (VTE child-exited) uses the same close-tab rules as the tab X.
#[test]
fn tools_shell_exit_closes_tab_last_hides_pane() {
    assert!(tools_close_last_hides(tools_tab_count_after_close(1)));
    assert!(!tools_close_last_hides(tools_tab_count_after_close(2)));
}

/// T11: Close non-last tab decrements and does not force Hidden.
#[test]
fn t11_tools_close_non_last_does_not_hide() {
    let remaining = tools_tab_count_after_close(2);
    assert_eq!(remaining, 1);
    assert!(!tools_close_last_hides(remaining));
    assert!(!tools_close_last_hides(2));
}

/// T12: Titles are non-empty and unique; next serial after a close does not collide.
#[test]
fn t12_tools_tab_titles_nonempty_and_unique() {
    let first = tools_tab_title(1);
    let second = tools_tab_title(2);
    assert!(!first.is_empty());
    assert!(!second.is_empty());
    assert_ne!(first, second);
    let after_close = tools_tab_title(tools_next_tab_serial(2));
    assert_ne!(first, after_close);
    assert_ne!(second, after_close);
    assert_eq!(tools_next_tab_serial(0), 1);
}

#[test]
fn tools_tab_label_prefers_terminal_window_title() {
    assert_eq!(tools_tab_label(Some("vim"), "Tab 1"), "vim");
    assert_eq!(tools_tab_label(Some("  htop  "), "Tab 1"), "htop");
    assert_eq!(tools_tab_label(Some(""), "Tab 1"), "Tab 1");
    assert_eq!(tools_tab_label(Some("   "), "Tab 2"), "Tab 2");
    assert_eq!(tools_tab_label(None, "Tab 3"), "Tab 3");
}

#[test]
fn tools_tab_id_round_trips_serial_and_repo() {
    let id = tools_tab_id(3, Path::new("/home/me/repo"));
    assert_eq!(id, "3:/home/me/repo");
    assert_eq!(tools_tab_id_serial(&id), Some(3));
    assert_eq!(tools_tab_id_repo(&id), Some(Path::new("/home/me/repo")));
    assert_eq!(tools_tab_id_serial("x:/tmp"), None);
    assert_eq!(tools_tab_id_repo("4:"), None);
}

#[test]
fn tools_tab_to_restore_prefers_last_then_newest() {
    assert_eq!(tools_tab_to_restore(Some(2), &[1, 2, 3]), Some(2));
    assert_eq!(tools_tab_to_restore(Some(9), &[1, 2, 3]), Some(3));
    assert_eq!(tools_tab_to_restore(None, &[1, 2]), Some(2));
    assert_eq!(tools_tab_to_restore(Some(1), &[]), None);
}

#[test]
fn tools_should_create_tab_when_leaving_a_repo_that_had_sessions() {
    let a = Path::new("/a");
    let b = Path::new("/b");
    assert!(tools_should_create_tab_on_repo_switch(
        Some(a),
        b,
        true,
        false
    ));
    assert!(!tools_should_create_tab_on_repo_switch(
        Some(a),
        b,
        false,
        false
    ));
    assert!(!tools_should_create_tab_on_repo_switch(
        Some(a),
        b,
        true,
        true
    ));
    assert!(!tools_should_create_tab_on_repo_switch(
        Some(a),
        a,
        true,
        false
    ));
    assert!(!tools_should_create_tab_on_repo_switch(
        None, b, false, false
    ));
}

#[test]
fn tools_reset_serial_only_when_nothing_is_parked() {
    assert!(tools_reset_serial_on_last_close(0, 0));
    assert!(!tools_reset_serial_on_last_close(0, 2));
    assert!(!tools_reset_serial_on_last_close(1, 0));
}

#[test]
fn tools_tab_transfer_append_is_never_negative() {
    assert_eq!(tools_tab_transfer_append_at(0), 0);
    assert_eq!(tools_tab_transfer_append_at(1), 1);
    assert_eq!(tools_tab_transfer_append_at(4), 4);
    assert!(tools_tab_transfer_append_at(0) >= 0);
}

#[test]
fn tools_tab_is_session_only_after_user_input() {
    assert!(!tools_tab_is_session(false));
    assert!(tools_tab_is_session(true));
}

#[test]
fn tools_next_session_repo_cycles_and_skips_when_alone() {
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    let c = PathBuf::from("/c");
    let none: [PathBuf; 0] = [];
    assert_eq!(tools_next_session_repo(Some(&a), &[], &none), None);
    let only_a = [a.clone()];
    assert_eq!(tools_next_session_repo(Some(&a), &only_a, &none), None);
    let only_b = [b.clone()];
    assert_eq!(
        tools_next_session_repo(Some(&a), &only_b, &none),
        Some(b.as_path())
    );
    assert_eq!(
        tools_next_session_repo(None, &only_a, &none),
        Some(a.as_path())
    );
    let two = [a.clone(), b.clone()];
    assert_eq!(
        tools_next_session_repo(Some(&a), &two, &none),
        Some(b.as_path())
    );
    assert_eq!(
        tools_next_session_repo(Some(&b), &two, &none),
        Some(a.as_path())
    );
    let three = [a.clone(), b.clone(), c.clone()];
    assert_eq!(
        tools_next_session_repo(Some(&b), &three, &none),
        Some(c.as_path())
    );
    assert_eq!(
        tools_next_session_repo(Some(&c), &three, &none),
        Some(a.as_path())
    );
}

#[test]
fn tools_session_touch_is_mru_front() {
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    let c = PathBuf::from("/c");
    let mut mru = Vec::new();
    tools_session_touch(&mut mru, &a);
    tools_session_touch(&mut mru, &b);
    tools_session_touch(&mut mru, &c);
    assert_eq!(mru, vec![c.clone(), b.clone(), a.clone()]);
    tools_session_touch(&mut mru, &a);
    assert_eq!(mru, vec![a.clone(), c.clone(), b.clone()]);
    assert_eq!(
        tools_session_mru_cmp(&c, &b, &mru),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        tools_session_mru_cmp(&b, &a, &mru),
        std::cmp::Ordering::Greater
    );
    let unknown = PathBuf::from("/z");
    assert_eq!(
        tools_session_mru_cmp(&a, &unknown, &mru),
        std::cmp::Ordering::Less
    );
}

#[test]
fn tools_session_repo_cmp_puts_complete_first() {
    let a = PathBuf::from("/a");
    let z = PathBuf::from("/z");
    assert_eq!(
        tools_session_repo_cmp(&z, true, &a, false),
        std::cmp::Ordering::Less
    );
    assert_eq!(
        tools_session_repo_cmp(&a, false, &z, true),
        std::cmp::Ordering::Greater
    );
    assert_eq!(
        tools_session_repo_cmp(&a, true, &z, true),
        std::cmp::Ordering::Less
    );
}

#[test]
fn tools_next_session_repo_prefers_unviewed_complete() {
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    let c = PathBuf::from("/c");
    let three = [a.clone(), b.clone(), c.clone()];
    let complete = [c.clone()];
    assert_eq!(
        tools_next_session_repo(Some(&a), &three, &complete),
        Some(c.as_path()),
        "complete outranks wrap-to-next"
    );
    assert_eq!(
        tools_preferred_complete_session(Some(&c), &three, &complete),
        None
    );
    assert_eq!(
        tools_next_session_repo(Some(&c), &three, &complete),
        Some(a.as_path()),
        "already on the only complete: wrap"
    );
    let two_done = [c.clone(), a.clone()];
    assert_eq!(
        tools_next_session_repo(Some(&c), &three, &two_done),
        Some(a.as_path())
    );
}

#[test]
fn tools_session_activate_jumps_complete_instead_of_dropdown() {
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    let c = PathBuf::from("/c");
    let three = [a.clone(), b.clone(), c.clone()];
    let none: [PathBuf; 0] = [];
    assert_eq!(
        tools_session_activate(Some(&a), &three, &none),
        ToolsSessionActivate::Dropdown
    );
    assert_eq!(
        tools_session_activate(Some(&a), &three, std::slice::from_ref(&c)),
        ToolsSessionActivate::Switch
    );
    let two = [a.clone(), b.clone()];
    assert_eq!(
        tools_session_activate(Some(&a), &two, &none),
        ToolsSessionActivate::Cycle
    );
    assert_eq!(
        tools_session_activate(Some(&a), &two, std::slice::from_ref(&b)),
        ToolsSessionActivate::Switch
    );
    assert_eq!(
        tools_session_activate(Some(&a), std::slice::from_ref(&a), &none),
        ToolsSessionActivate::None
    );
}

#[test]
fn tools_session_hold_start_and_advance_wrap() {
    assert_eq!(tools_session_hold_start(Some(0), 3), 1);
    assert_eq!(tools_session_hold_start(Some(2), 3), 0);
    assert_eq!(tools_session_hold_start(None, 3), 0);
    assert_eq!(tools_session_hold_start(Some(0), 0), 0);
    assert_eq!(tools_session_hold_advance(1, 3), 2);
    assert_eq!(tools_session_hold_advance(2, 3), 0);
    assert_eq!(tools_session_hold_advance(0, 0), 0);
    assert!(tools_session_hold_is_ctrl("Control_L"));
    assert!(tools_session_hold_is_ctrl("Control_R"));
    assert!(!tools_session_hold_is_ctrl("equal"));
    assert!(!tools_session_hold_is_ctrl("Escape"));
    assert!(tools_session_hold_is_equal("equal"));
    assert!(tools_session_hold_is_equal("KP_Equal"));
    assert!(!tools_session_hold_is_equal("plus"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn start_tools_session_hold"));
    assert!(WINDOW.contains("fn advance_tools_session_hold"));
    assert!(WINDOW.contains("fn commit_tools_session_hold"));
    assert!(WINDOW.contains("fn wire_tools_session_hold"));
    assert!(WINDOW.contains("tools_session_hold_is_ctrl"));
    assert!(WINDOW.contains("tools_session_hold_is_equal"));
    assert!(WINDOW.contains("cycle_tools_session.set_enabled(false)"));
    assert!(WINDOW.contains("tools_session_hold_equal_pressed"));
    assert!(WINDOW.contains("tools_session_mru_cmp"));
    assert!(WINDOW.contains("tools_session_touch"));
}

#[test]
fn github_tab_discard_unstaged_is_confirmed() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn confirm_discard_unstaged"));
    assert!(WINDOW.contains("git::discard_unstaged"));
    assert!(WINDOW.contains("Discard unstaged changes?"));
    assert!(WINDOW.contains("Delete untracked file?"));
    assert!(WINDOW.contains("change-discard"));
    assert!(WINDOW.contains("edit-clear-all-symbolic"));
    assert!(WINDOW.contains("add_response(\"discard\", \"Discard\")"));
    assert!(WINDOW.contains("set_default_response(Some(\"cancel\"))"));
    assert!(WINDOW.contains("ResponseAppearance::Destructive"));
    assert!(WINDOW.contains("if response != \"discard\""));
    assert!(WINDOW.contains("Discard all"));
    assert!(WINDOW.contains("fn confirm_discard_all"));
    assert!(WINDOW.contains("git::discard_unstaged_all"));
    assert!(WINDOW.contains("change-discard-all"));
    assert!(WINDOW.contains("unstaged_wrap.append(&discard_bar)"));
    assert!(WINDOW.contains("Discard all unstaged changes?"));
    assert!(WINDOW.contains("Staged files stay"));
    let discard_all = WINDOW
        .find("fn confirm_discard_all")
        .expect("confirm_discard_all");
    let discard_all_body = &WINDOW[discard_all..discard_all + 1200];
    assert!(discard_all_body.contains("if response != \"discard\""));
    assert!(discard_all_body.contains("git::discard_unstaged_all"));
}

/// T8: GitHub-tab Edit in Files jumps via the named helper.
#[test]
fn github_tab_edit_in_files_jumps_via_helper() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn open_change_path_in_files"));
    assert!(WINDOW.contains("PendingLeave::OpenInFiles"));
    assert!(WINDOW.contains("Edit in Files"));
    assert!(WINDOW.contains("change-edit-files"));
    let jump = WINDOW
        .find("PendingLeave::OpenInFiles { rel } =>")
        .expect("OpenInFiles leave arm");
    let arm = &WINDOW[jump..jump + 280];
    assert!(arm.contains("show_repo_tab_apply"));
    assert!(arm.contains("reveal_tree_path"));
    assert!(WINDOW.contains("fn reveal_tree_path"));
    assert!(WINDOW.contains("tree_ancestor_dirs"));
    assert!(WINDOW.contains("scroll_tree_path_into_view"));
}

/// T9: Dirty other-path leave prompt; same-path dirty skips it.
#[test]
fn github_tab_edit_in_files_reuses_leave_prompt() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("request_leave_editor"));
    assert!(WINDOW.contains("OpenInFiles"));
    assert!(WINDOW.contains("fn open_in_files_needs_leave"));
    let open = WINDOW
        .find("pub(crate) fn open_change_path_in_files")
        .expect("open_change_path_in_files");
    let body = &WINDOW[open..open + 520];
    assert!(body.contains("request_leave_editor"));
    assert!(body.contains("PendingLeave::OpenInFiles"));
}

#[test]
fn github_tab_preview_hunk_actions_from_after_header() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("git::stage_hunk"));
    assert!(WINDOW.contains("git::unstage_hunk"));
    assert!(WINDOW.contains("git::discard_hunk"));
    assert!(WINDOW.contains("preview-hunk-nav"));
    assert!(WINDOW.contains("preview-hunk-toggle"));
    assert!(WINDOW.contains("preview-diff-tools"));
    assert!(WINDOW.contains("preview_diff_tools.add_css_class(\"linked\")"));
    assert!(WINDOW.contains("version_bar.add_css_class(\"linked\")"));
    assert!(!WINDOW.contains("fn bind_linked_tool_mirror"));
    assert!(!WINDOW.contains("before_tools"));
    assert!(WINDOW.contains(".label(\"Edit\")"));
    assert!(WINDOW.contains("fn bind_edit_in_files"));
    assert!(WINDOW.contains("has_frame(false)"));
    assert!(WINDOW.contains("hunk_toggle_icon"));
    assert!(WINDOW.contains("hunk_toggle_tooltip"));
    assert!(!WINDOW.contains("Label::new(Some(\"Hunks\"))"));
    assert!(WINDOW.contains("fn build_hunk_nav"));
    assert!(WINDOW.contains("fn enter_hunk_mode"));
    assert!(WINDOW.contains("fn present_hunk_toggle"));
    assert!(WINDOW.contains("fn restore_hunk_header_after_repaint"));
    assert!(!WINDOW.contains("preview-hunk-bar"));
    assert!(WINDOW.contains("fn confirm_discard_hunk"));
    assert!(WINDOW.contains("fn clear_hunk_chrome"));
    assert!(WINDOW.contains("fn focus_current_hunk"));
    assert!(WINDOW.contains("scroll_preview_to_line"));
    assert!(WINDOW.contains("hunk-current"));
    assert!(WINDOW.contains("hunk-current-inline"));
    assert!(WINDOW.contains("hunk_current_paint_lines"));
    let chrome = WINDOW
        .find("pub(crate) fn show_change_sides")
        .expect("show_change_sides");
    let github = &WINDOW[chrome..chrome + 1200];
    assert!(github.contains("present_hunk_toggle"));
    assert!(github.contains("bind_hunk_actions"));
    assert!(github.contains("enter_hunk_mode"));
    assert!(!github.contains("list_hunks"));
    let history = WINDOW
        .find("reload.preview.present_hunk_toggle(false, sides.binary)")
        .expect("history show_sides");
    let around = &WINDOW[history.saturating_sub(160)..history + 80];
    assert!(around.contains("reload.preview.show_sides(&sides)"));
    assert!(!around.contains("set_hunk_chrome"));
    let discard = WINDOW
        .find("fn confirm_discard_hunk")
        .expect("confirm_discard_hunk");
    let dialog = &WINDOW[discard..discard + 900];
    assert!(dialog.contains("if response != \"discard\""));
    assert!(dialog.contains("build_discard_hunk_dialog(&path)"));
    assert!(WINDOW.contains("Discard this hunk?"));
    assert!(WINDOW.contains("change-stage"));
    assert!(WINDOW.contains("fn confirm_discard_unstaged"));
}

/// T10: Change-row primary click still loads Before/After; Edit is a separate button.
#[test]
fn github_tab_row_click_still_shows_change_sides() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("on_change_file_click"));
    assert!(WINDOW.contains("fn change_picks_empty_title"));
    assert!(WINDOW.contains("files selected"));
    assert!(WINDOW.contains("Select one file to compare before and after."));
    assert!(WINDOW.contains("fn show_multi_pick_empty"));
    let sides = WINDOW
        .find("pub(crate) fn on_change_file_click")
        .expect("on_change_file_click");
    assert!(WINDOW[sides..sides + 800].contains("show_picks_preview"));
    assert!(WINDOW.contains("gesture.current_event_state()"));
    assert!(WINDOW.contains("click.connect_released"));
}

#[test]
fn files_tab_tree_multi_select_shows_n_files_empty() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn on_tree_row_click"));
    assert!(WINDOW.contains("tree_picks"));
    assert!(WINDOW.contains("tree_click_exclusive"));
    assert!(WINDOW.contains("show_tree_picks_preview"));
    assert!(WINDOW.contains("Select one file to open."));
    let click = WINDOW
        .find("pub(crate) fn on_tree_row_click")
        .expect("on_tree_row_click");
    assert!(WINDOW[click..click + 1600].contains("tree_toggle_picks"));
    assert!(WINDOW[click..click + 1600].contains("tree_range_picks"));
    let del = WINDOW
        .find("pub(crate) fn confirm_tree_delete")
        .expect("confirm_tree_delete");
    let del_body = &WINDOW[del..del + 1600];
    assert!(del_body.contains("set_default_response(Some(\"delete\"))"));
    assert!(del_body.contains("tree_delete_targets"));
    assert!(!del_body.contains("set_default_response(Some(\"cancel\"))"));
    let edit = WINDOW.find("change-edit-files").expect("edit css");
    let button = &WINDOW[edit..edit + 420];
    assert!(button.contains("edit.connect_clicked"));
    assert!(button.contains("open_change_path_in_files"));
    assert!(!button.contains("show_change_sides"));
}

#[test]
fn github_tab_stash_is_confirmed() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("git::stash_save"));
    assert!(WINDOW.contains("git::inspect_stash_pop"));
    assert!(WINDOW.contains("git::stash_pop_resolved"));
    assert!(WINDOW.contains("fn present_stash_file_conflict_dialog"));
    assert!(WINDOW.contains("fn present_stash_batch_conflict_dialog"));
    assert!(WINDOW.contains("fn start_stash_ab_review"));
    assert!(WINDOW.contains("set_stash_compare_chrome"));
    assert!(WINDOW.contains("stash-keep-suggested"));
    let chrome = WINDOW
        .find("pub(crate) fn set_stash_compare_chrome")
        .expect("set_stash_compare_chrome");
    let chrome_body = &WINDOW[chrome..chrome + 1100];
    assert!(chrome_body.contains("open_button.set_visible(false)"));
    let clear = WINDOW
        .find("pub(crate) fn clear_stash_compare_chrome")
        .expect("clear_stash_compare_chrome");
    let clear_body = &WINDOW[clear..clear + 420];
    assert!(clear_body.contains("open_button.set_visible(true)"));
    assert!(!clear_body.contains("set_stash_cancel_visible"));
    assert!(!WINDOW.contains("keep_latest.add_css_class(\"suggested-action\")"));
    let start_ab = WINDOW
        .find("fn start_stash_ab_review")
        .expect("start_stash_ab_review");
    let start_body = &WINDOW[start_ab..start_ab + 1600];
    assert!(start_body.contains("timeout_add_local_once"));
    assert!(start_body.contains("stash_compare.set(true)"));
    assert!(WINDOW.contains(".label(\"Unstash\")"));
    assert!(WINDOW.contains(".label(\"Keep\")"));
    assert!(WINDOW.contains("Keep the stashed copy"));
    assert!(WINDOW.contains("Keep the latest copy"));
    assert!(WINDOW.contains("fn cancel_stash_review"));
    assert!(WINDOW.contains("fn decide_stash_compare"));
    let esc = WINDOW
        .find("pub(crate) fn handle_changes_sidebar_key")
        .expect("handle_changes_sidebar_key");
    let esc_body = &WINDOW[esc..esc + 2800];
    assert!(esc_body.contains("cancel_stash_review"));
    assert!(!WINDOW.contains("set_stash_cancel_visible"));
    assert!(!WINDOW.contains("after_trailing.append(&keep_cancel)"));
    assert!(!WINDOW.contains("Cancel unstash review"));
    assert!(!WINDOW.contains("keep_cancel"));
    let keep_host = WINDOW
        .find("before_trailing.append(&keep_stashed)")
        .expect("Keep stashed on Stashed header");
    let keep_around = &WINDOW[keep_host.saturating_sub(80)..keep_host + 520];
    assert!(keep_around.contains("after_trailing.append(&unstash_only)"));
    assert!(keep_around.contains("after_trailing.append(&keep_latest)"));
    assert!(!keep_around.contains("after_trailing.append(&keep_stashed)"));
    assert!(WINDOW.contains("Unstash this file"));
    assert!(WINDOW.contains("load_stash_vs_worktree_sides"));
    assert!(WINDOW.contains("git::stash_drop"));
    assert!(WINDOW.contains("git::list_stashes"));
    assert!(WINDOW.contains("fn stash_save_staged"));
    assert!(WINDOW.contains("fn confirm_stash_pop"));
    assert!(WINDOW.contains("fn confirm_stash_drop"));
    assert!(WINDOW.contains("fn fill_stashes"));
    assert!(WINDOW.contains("if response != \"drop\""));
    assert!(WINDOW.contains("change-stash"));
    assert!(WINDOW.contains("change-stash-bar"));
    assert!(WINDOW.contains("document-revert-rtl-symbolic"));
    assert!(WINDOW.contains("Stash all"));
    assert!(WINDOW.contains("Unstash all"));
    assert!(WINDOW.contains("fn confirm_unstash_all"));
    assert!(WINDOW.contains("git::unstash_all"));
    assert!(WINDOW.contains("fn continue_unstash_all_review"));
    let unstash_all = WINDOW
        .find("fn confirm_unstash_all")
        .expect("confirm_unstash_all");
    let unstash_all_body = &WINDOW[unstash_all..unstash_all + 1800];
    assert!(unstash_all_body.contains("stash_review.replace(None)"));
    assert!(unstash_all_body.contains("diverges().is_empty()"));
    assert!(unstash_all_body.contains("present_stash_batch_conflict_dialog"));
    assert!(WINDOW.contains("set_hhomogeneous(false)"));
    assert!(WINDOW.contains("set_vhomogeneous(true)"));
    assert!(WINDOW.contains("StackTransitionType::OverUpDown"));
    assert!(WINDOW.contains("stash_files_stack_transition"));
    assert!(WINDOW.contains("sync_undo_commit_visible"));
    assert!(WINDOW.contains("stash_wrap.append(&unstash_bar)"));
    assert!(WINDOW.contains("fn select_stash_review_file"));
    let deselect = WINDOW
        .find("pub(crate) fn clear_sidebar_file_preview")
        .expect("clear_sidebar_file_preview");
    let deselect_body = &WINDOW[deselect..deselect + 700];
    assert!(deselect_body.contains("stash_current.replace(None)"));
    assert!(deselect_body.contains("clear_stash_compare_chrome"));
    assert!(WINDOW.contains("fn remove_stash_file_row"));
    assert!(WINDOW.contains("fn stash_save_one_path"));
    assert!(WINDOW.contains("change-stash-path"));
    let stash_btn = WINDOW
        .find("css_classes([\"flat\", \"change-stash-path\"])")
        .expect("per-file stash");
    let around = &WINDOW[stash_btn.saturating_sub(400)..stash_btn];
    assert!(around.contains("} else {"));
    assert!(WINDOW.contains("stash_save_one_path"));
    assert!(WINDOW.contains("git::stash_save_path"));
    assert!(WINDOW.contains("staged_wrap.append(&stash_bar)"));
    assert!(WINDOW.contains("change-stash-file"));
    assert!(WINDOW.contains("change-stash-unstash"));
    assert!(WINDOW.contains("document-revert-symbolic"));
    assert!(WINDOW.contains("change-stash-drop"));
    assert!(WINDOW.contains("stash_current"));
    assert!(WINDOW.contains("git::load_stash_vs_worktree_sides"));
    assert!(WINDOW.contains("Unstash"));
    let stash_row = WINDOW.find("fn stash_file_row").expect("stash_file_row");
    let stash_body = &WINDOW[stash_row..stash_row + 6200];
    assert!(stash_body.contains("change_file_icon"));
    assert!(stash_body.contains("change_row_box"));
    assert!(stash_body.contains("selectable(true)"));
    assert!(stash_body.contains("on_stash_file_click"));
    assert!(stash_body.contains("on_stash_file_right_click"));
    assert!(WINDOW.contains("fn changes_menu_blocked"));
    assert!(WINDOW.contains("popup_changes_menu"));
    assert!(WINDOW.contains("fn unstash_selected_files"));
    assert!(WINDOW.contains("apply_unstash_previews"));
    assert!(WINDOW.contains("unstash_selected_files(reload, &stash_picks"));
    assert!(stash_body.contains("EventSequenceState::Claimed"));
    assert!(stash_body.contains("click.connect_released"));
    assert!(stash_body.contains("remaining.is_empty()"));
    assert!(WINDOW.contains("inspect_stash_path"));
    assert!(WINDOW.contains("load_stash_vs_worktree_sides"));
    let sides = WINDOW
        .find("fn show_stash_file_sides")
        .expect("show_stash_file_sides");
    let sides_body = &WINDOW[sides..sides + 3200];
    let live_at = sides_body
        .find("if !stash_row_is_live")
        .expect("live row check");
    let same_at = sides_body
        .find("stash_current.borrow().as_ref() == Some(&key)")
        .expect("same-path early return");
    let inspect_at = sides_body
        .find("git::inspect_stash_path")
        .expect("inspect after live and same-path");
    assert!(live_at < same_at);
    assert!(same_at < inspect_at);
    assert!(sides_body.contains("visible_child_name().as_deref() != Some(\"none\")"));
    assert!(sides_body.contains("stash_preview_apply_allowed"));
    let apply_at = sides_body
        .find("stash_preview_apply_allowed")
        .expect("token before paint");
    let paint_at = sides_body.find("show_sides").expect("paint sides");
    assert!(
        apply_at < paint_at,
        "stale in-flight load must not show_sides"
    );
    assert!(WINDOW.contains("fn stash_row_is_live"));
    assert!(WINDOW.contains("fn stash_preview_apply_allowed"));
    let save = WINDOW
        .find("fn stash_save_staged")
        .expect("stash_save_staged");
    let save_body = &WINDOW[save..save + 1200];
    assert!(save_body.contains("with_worktree_git_identity"));
    assert!(save_body.contains("git::stash_save"));
    assert!(!save_body.contains("AlertDialog"));
    assert!(!save_body.contains("add_response"));
    let save_path = WINDOW
        .find("fn stash_save_one_path")
        .expect("stash_save_one_path");
    let save_path_body = &WINDOW[save_path..save_path + 1200];
    assert!(save_path_body.contains("with_worktree_git_identity"));
    assert!(save_path_body.contains("git::stash_save_path"));
    assert!(!save_path_body.contains("AlertDialog"));
    assert!(!save_path_body.contains("add_response"));
    let pop = WINDOW
        .find("pub(crate) fn confirm_stash_pop")
        .expect("confirm_stash_pop");
    let pop_end = WINDOW[pop..]
        .find("fn stash_conflict_side_column")
        .expect("confirm_stash_pop ends before side column");
    let pop_body = &WINDOW[pop..pop + pop_end];
    assert!(pop_body.contains("git::inspect_stash_path"));
    assert!(pop_body.contains("present_stash_file_conflict_dialog"));
    assert!(pop_body.contains("path: path.to_string()"));
    assert!(pop_body.contains("StashPathKind::Diverge"));
    assert!(pop_body.contains("apply_unstash_path"));
    assert!(pop_body.contains("git::KeepSide::Stashed"));
    assert!(!pop_body.contains("inspect_stash_pop"));
    assert!(!pop_body.contains("apply_stash_pop_resolved"));
    assert!(!pop_body.contains("present_stash_batch_conflict_dialog"));
    assert!(!pop_body.contains("present_stash_conflict_dialog"));
    let decide = WINDOW
        .find("fn decide_stash_compare")
        .expect("decide_stash_compare");
    let decide_end = WINDOW[decide..]
        .find("fn finish_stash_compare")
        .expect("decide_stash_compare ends before finish");
    let decide_body = &WINDOW[decide..decide + decide_end];
    assert!(!decide_body.contains("confirm_stash_pop"));
    assert!(decide_body.contains("apply_unstash_path"));
    assert!(!decide_body.contains("if keep == git::KeepSide::Current"));
    assert!(!decide_body.contains("clear_stash_compare_chrome"));
    assert!(!decide_body.contains("apply_stash_pop_resolved"));
    assert!(WINDOW.contains("git::unstash_path"));
    let keep_one = WINDOW
        .find("fn present_stash_keep_responses")
        .expect("present_stash_keep_responses");
    let keep_one_body = &WINDOW[keep_one..keep_one + 1600];
    assert!(keep_one_body.contains("apply_unstash_previews"));
    assert!(keep_one_body.contains("apply_unstash_all"));
    assert!(!keep_one_body.contains("apply_unstash_path"));
    let file_conflict = WINDOW
        .find("fn present_stash_file_conflict_dialog")
        .expect("present_stash_file_conflict_dialog");
    let file_conflict_body = &WINDOW[file_conflict..file_conflict + 1800];
    assert!(file_conflict_body.contains("set_extra_child"));
    assert!(file_conflict_body.contains("stash_conflict_side_column"));
    assert!(file_conflict_body.contains("prefer_wide_layout(false)"));
    assert!(file_conflict_body.contains("DialogPresentationMode::Floating"));
    assert!(file_conflict_body.contains("stash_file_conflict_dialog_width"));
    assert!(!file_conflict_body.contains("content_width(360)"));
    assert!(file_conflict_body.contains("format_stash_file_size"));
    assert!(file_conflict_body.contains("heading(stash_file_conflict_question())"));
    assert!(!file_conflict_body.contains("heading(&entry.path)"));
    assert!(file_conflict_body.contains("wrap(true)"));
    assert!(file_conflict_body.contains("WrapMode::WordChar"));
    assert!(file_conflict_body.contains("stash_file_conflict_path_max_chars"));
    let unstash = WINDOW
        .find("pub(crate) fn confirm_unstash_all")
        .expect("confirm_unstash_all");
    let unstash_clean = &WINDOW[unstash..unstash + 1600];
    assert!(unstash_clean.contains("diverges().is_empty()"));
    assert!(unstash_clean.contains("present_stash_batch_conflict_dialog"));
    assert!(WINDOW.contains("Which file to keep?"));
    assert!(WINDOW.contains("Which files to keep?"));
    assert!(WINDOW.contains("add_response(\"stashed\", \"Stashed\")"));
    assert!(WINDOW.contains("add_response(\"latest\", \"Latest\")"));
    assert!(WINDOW.contains("set_default_response(Some(\"latest\"))"));
    let keep = WINDOW
        .find("fn present_stash_keep_responses")
        .expect("present_stash_keep_responses");
    let keep_body = &WINDOW[keep..keep + 500];
    let cancel_at = keep_body
        .find("add_response(\"cancel\", \"Cancel\")")
        .expect("cancel response");
    let stashed_at = keep_body
        .find("add_response(\"stashed\", \"Stashed\")")
        .expect("stashed response");
    assert!(
        cancel_at < stashed_at,
        "Cancel must be added first so it sits at the bottom when buttons stack"
    );
    assert!(WINDOW.contains("stash_review_should_apply"));
    assert!(WINDOW.contains("stash_review_keep_allowed"));
    assert!(WINDOW.contains("stash_review_holds_preview"));
    assert!(WINDOW.contains("stash_review_holds_from_flags"));
    assert!(WINDOW.contains("timeout_add_local_once"));
    assert!(WINDOW.contains("set_can_target(on)"));
    let restore = WINDOW
        .find("pub(crate) fn restore_change_preview")
        .expect("restore_change_preview");
    let restore_body = &WINDOW[restore..restore + 420];
    assert!(restore_body.contains("stash_review_holds_preview"));
    let hist_reload = WINDOW
        .find("pub(crate) fn reload_history_scope")
        .expect("reload_history_scope");
    let hist_body = &WINDOW[hist_reload..hist_reload + 900];
    assert!(hist_body.contains("stash_review_holds_preview"));
    let drop = WINDOW
        .find("fn confirm_stash_drop")
        .expect("confirm_stash_drop");
    let drop_dialog = &WINDOW[drop..drop + 1400];
    assert!(drop_dialog.contains("if response != \"drop\""));
    assert!(drop_dialog.contains("build_stash_drop_dialog(&file)"));
    assert!(drop_dialog.contains("apply_stash_drop_path"));
    assert!(drop_dialog.contains("git::stash_drop_path"));
    assert!(!drop_dialog.contains("git::stash_drop("));
    assert!(WINDOW.contains("Delete this file"));
    assert!(WINDOW.contains("fn apply_stash_drop_path"));
    let fill = WINDOW
        .find("pub(crate) fn fill_changes")
        .expect("fill_changes");
    let body = &WINDOW[fill..fill + 1600];
    let fill_stashes_at = body.find("fill_stashes").expect("fill_stashes first");
    let status_same_at = body
        .find("last.borrow().as_ref() == Some(status)")
        .expect("status identity after fill_stashes");
    assert!(
        fill_stashes_at < status_same_at,
        "fill_stashes must run before the unchanged-status return"
    );
    let stack = WINDOW
        .find("fn show_changes_stack")
        .expect("show_changes_stack");
    let stack_body = &WINDOW[stack..stack + 420];
    assert!(stack_body.contains("status.is_clean() && stash_n == 0"));
    assert!(stack_body.contains("\"clean\""));
    assert!(stack_body.contains("\"work\""));
    let wrap = WINDOW.find("fn fill_stashes").expect("fill_stashes");
    let wrap_body = &WINDOW[wrap..wrap + 2800];
    assert!(wrap_body.contains("update_stash_files_count"));
    assert!(wrap_body.contains("stash_review.borrow().is_some()"));
    assert!(wrap_body.contains("leave_stash_files_view"));
    assert!(wrap_body.contains("stash_current"));
    assert!(wrap_body.contains("staged_count() > 0"));
    assert!(wrap_body.contains("stash_list_rebuild_needed"));
    let skip_at = wrap_body
        .find("if !stash_list_rebuild_needed")
        .expect("identity skip before rebuild");
    let clear_at = wrap_body
        .find("clear_listbox(&reload.changes.stashes)")
        .expect("stash clear_listbox");
    assert!(
        skip_at < clear_at,
        "identical listing must skip before clear_listbox"
    );
    let skip_body = &wrap_body[skip_at..clear_at];
    assert!(!skip_body.contains("stash_current.replace(None)"));
    assert!(!wrap_body.contains("stash_files_open.get()"));
    assert!(WINDOW.contains("fn stash_list_rebuild_needed"));
    assert!(WINDOW.contains("fn stash_listing_from_entries"));
    assert!(WINDOW.contains("fn stash_listing_focus_after_remove"));
    assert!(WINDOW.contains("fn focus_next_stash_after_apply"));
    let apply_one = WINDOW
        .find("fn apply_unstash_path")
        .expect("apply_unstash_path");
    let apply_one_body = &WINDOW[apply_one..apply_one + 900];
    assert!(apply_one_body.contains("stash_listing_focus_after_remove"));
    assert!(apply_one_body.contains("focus_next_stash_after_apply"));
    assert!(apply_one_body.contains("continue_unstash_all_review"));
    let poll = WINDOW
        .find("fn arm_status_poll")
        .expect("background status poll");
    let poll_body = &WINDOW[poll..poll + 1400];
    assert!(poll_body.contains("request_live_status"));
    assert!(WINDOW.contains("STATUS_POLL_FOCUSED"));
    assert!(WINDOW.contains("STATUS_POLL_BLURRED"));
    assert!(WINDOW.contains("Stashed files"));
    assert!(WINDOW.contains(".label(\"Stashed\")"));
    assert!(WINDOW.contains("inner.append(&count)"));
    assert!(WINDOW.contains("load_stash_only_sides"));
    assert!(WINDOW.contains("set_stash_only_chrome"));
    let only = WINDOW
        .find("pub(crate) fn set_stash_only_chrome")
        .expect("set_stash_only_chrome");
    let only_body = &WINDOW[only..only + 800];
    assert!(only_body.contains("set_stash_only_unstash_visible(true)"));
    assert!(only_body.contains("after_title.set_label(\"Stashed\")"));
    assert!(only_body.contains("change_only.set_visible(false)"));
    assert!(WINDOW.contains("fn set_stash_only_unstash_visible"));
    assert!(WINDOW.contains("unstash_only.connect_clicked"));
    assert!(WINDOW.contains("fn set_stash_files_open"));
    assert!(WINDOW.contains("fn leave_stash_files_view"));
    assert!(WINDOW.contains("fn sync_composer_visible"));
    assert!(WINDOW.contains("stash_files_stack"));
    assert!(WINDOW.contains("changes_page.append(&composer)"));
    assert!(!WINDOW.contains("commits_page.append(&composer)"));
    let composer_sync = WINDOW
        .find("pub(crate) fn sync_composer_visible")
        .expect("sync_composer_visible");
    let composer_body = &WINDOW[composer_sync..composer_sync + 700];
    assert!(composer_body.contains("stash_files_view_open"));
    assert!(composer_body.contains("RepoTab::Commits"));
    assert!(!composer_body.contains("set_visible(true)"));
    let open = WINDOW
        .find("fn set_stash_files_open")
        .expect("set_stash_files_open");
    let open_body = &WINDOW[open..open + 2200];
    assert!(open_body.contains("sync_composer_visible"));
    assert!(open_body.contains("sync_undo_commit_visible"));
    assert!(open_body.contains("paint_stash_files_cover"));
    assert!(open_body.contains("paint_github_account_cover"));
    let undo_sync = WINDOW
        .find("pub(crate) fn sync_undo_commit_visible")
        .expect("sync_undo_commit_visible");
    let undo_body = &WINDOW[undo_sync..undo_sync + 1200];
    assert!(undo_body.contains("undo_commit_visible"));
    assert!(undo_body.contains("stash_files_view_open"));
    assert!(undo_body.contains("classify_push_readiness"));
    assert!(undo_body.contains("tip_unpublished_from_readiness"));
    assert!(undo_body.contains("opened_repo"));
    assert!(!undo_body.contains("has_status, true)"));
    assert!(!undo_body.contains("github_account_view_open"));
    assert!(!undo_body.contains("stash_files.set_visible"));
    assert!(undo_body.contains("undo_bar.set_visible"));
    let layout = WINDOW
        .find("pub(crate) fn sync_changes_layout")
        .expect("sync_changes_layout");
    let layout_body = &WINDOW[layout..layout + 2200];
    assert!(layout_body.contains("stash_files_view_open"));
    assert!(layout_body.contains("sync_composer_visible"));
    assert!(layout_body.contains("paint_github_tab_preview"));
    assert!(!layout_body.contains("composer.set_visible(true)"));
    assert!(WINDOW.contains("staying_on_commits"));
    assert!(WINDOW.contains("github_publish_bar_visible"));
    assert!(WINDOW.contains("from_icon_name(\"github-symbolic\")"));
    assert!(WINDOW.contains("from_icon_name(APP_ICON_SYMBOLIC)"));
    assert!(WINDOW.contains("fn paint_github_account_logo"));
    assert!(WINDOW.contains(".set_icon_name(Some(icon))"));
    assert!(WINDOW.contains("pane.logo.set_icon_name(Some(APP_ICON))"));
    assert!(!WINDOW.contains("pane.logo.set_icon_name(Some(APP_ICON_SYMBOLIC))"));
    assert!(WINDOW.contains("pane.logo.set_icon_name(Some(\"github-symbolic\"))"));
    assert!(WINDOW.contains("set_pixel_size(crate::worktree::data::REPO_ICON_CATALOG_PX as i32)"));
    assert!(WINDOW.contains("AccountChrome::REPOSITORY_MANAGEMENT"));
    assert!(!WINDOW.contains("github_account_mark"));
    assert!(!WINDOW.contains("fn paint_github_mark_unpublished"));
    assert!(!WINDOW.contains("account_logo.add_css_class(\"unpublished\")"));
    assert!(WINDOW.contains("fn build_repo_panel_chrome"));
    assert!(!WINDOW.contains("account_actions.append(&missing_repo)"));
    assert!(WINDOW.contains("fn build_repo_card"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    assert!(!CSS.contains("image.change-github-mark"));
    assert!(CSS.contains("image.change-github-account-logo"));
    assert!(!CSS.contains("image.change-github-account-logo.unpublished"));
    assert!(!CSS.contains("label.change-github-missing-repo"));
    assert!(WINDOW.contains("set_valign(gtk::Align::Start)"));
    assert!(WINDOW.contains("Local Folder"));
    assert!(WINDOW.contains("Open Link:"));
    let card_src = include_str!("../app/window/repo_card.rs");
    let title_at = card_src.find("root.append(&title_slot)").expect("title");
    let kind_at = card_src.find("root.append(&kind_slot)").expect("kind row");
    let about_at = card_src.find("root.append(about)").expect("about");
    let actions_at = card_src.find("root.append(&actions)").expect("actions");
    assert!(
        title_at < kind_at && kind_at < about_at && about_at < actions_at,
        "shared card order is title, kind row, About, actions"
    );
    let between = &card_src[kind_at..about_at];
    assert!(
        !between.contains("set_visible"),
        "nothing between the kind row and About shows or hides"
    );
    let balance_in = card_src
        .find("kind_group.append(&kind_balance)")
        .expect("spacer before the kind text");
    let kind_in = card_src
        .find("kind_group.append(&kind)")
        .expect("kind in the centred group");
    let slot_in = card_src
        .find("kind_group.append(&archive.slot)")
        .expect("archive slot after the kind text");
    assert!(balance_in < kind_in && kind_in < slot_in);
    assert!(card_src.contains("kind_group.set_hexpand(true)"));
    assert!(!card_src.contains("root.append(&archive)"));
    assert!(!card_src.contains("root.append(&kind)"));
    assert!(!card_src.contains("EntryRow"));
    assert!(!card_src.contains("title(\"Name\")"));
    assert!(!card_src.contains("title(\"Owner\")"));
    assert!(!card_src.contains("title(\"Private\")"));
    assert!(WINDOW.contains("fn mount_repo_panel"));
    let mount = WINDOW.find("fn mount_repo_panel").expect("mount");
    let mount_body = &WINDOW[mount..mount + 500];
    let row_at = mount_body
        .find("actions.append(&panel.slot)")
        .expect("primary row");
    let footer_at = mount_body
        .find("actions.append(&panel.footer_slot)")
        .expect("footer");
    assert!(
        row_at < footer_at,
        "the footer sits under the primary button"
    );
    assert!(WINDOW.contains("label(\"About\")"));
    assert!(WINDOW.contains("document-edit-symbolic"));
    assert!(WINDOW.contains("document-save-symbolic"));
    assert!(WINDOW.contains("window-close-symbolic"));
    assert!(WINDOW.contains("\"change-github-about\""));
    assert!(WINDOW.contains("widget_has_css_ancestor(widget, class)"));
    assert!(WINDOW.contains("fn build_github_about_editor"));
    assert!(WINDOW.contains("fn save_worktree_about"));
    assert!(WINDOW.contains("fn save_cloud_about"));
    assert!(WINDOW.contains(".editable(false)"));
    assert!(WINDOW.contains(".cursor_visible(false)"));
    assert!(WINDOW.contains("set_editable(true)"));
    assert!(WINDOW.contains("set_editable(false)"));
    assert!(WINDOW.contains(".child(&view)"));
    let show_edit = WINDOW.find("fn github_about_show_edit").expect("show edit");
    let show_edit_body = &WINDOW[show_edit..show_edit + 900];
    let frame_focus = show_edit_body
        .find("frame.set_can_focus(true)")
        .expect("frame must focus before the text view");
    let grab = show_edit_body
        .find("view.grab_focus()")
        .expect("grab focus");
    assert!(
        frame_focus < grab,
        "a non-focusable scrolled window blocks the About text view"
    );
    assert!(WINDOW.contains("frame.set_can_focus(false)"));
    assert!(WINDOW.contains("fn present_github_about_edit"));
    assert!(WINDOW.contains("github_tab_push(&reload)"));
    let tab_push = WINDOW.find("fn github_tab_push").expect("tab push");
    let tab_push_end = WINDOW[tab_push..]
        .find("\n/// Ctrl+Shift+O")
        .expect("catalog toggle follows tab push");
    let tab_push_body = &WINDOW[tab_push..tab_push + tab_push_end];
    assert!(
        tab_push_body.contains("dispatch_repo_panel"),
        "Repository Management Push runs on the shared panel"
    );
    assert!(
        !tab_push_body.contains("present_github_catalog"),
        "a push runs in place and does not open Repository Center"
    );
    assert!(tab_push_body.contains("repo_panel_view"));
    assert!(WINDOW.contains("min_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)"));
    assert!(!WINDOW.contains("fn github_about_tab_frame_px"));
    assert!(!WINDOW.contains("saturating_mul(3) / 2"));
    assert!(WINDOW.contains("fn place_repo_card_page"));
    assert!(WINDOW.contains("fn github_create_dialog_width"));
    assert!(WINDOW.contains("CREATE_DIALOG_PREF_WIDTH: i32 = 400"));
    assert!(WINDOW.contains("follows_content_size(false)"));
    assert!(WINDOW.contains(".label(\"About\")"));
    assert!(!WINDOW.contains("title(\"Description\")"));
    assert!(WINDOW.contains("repo_name_exists"));
    assert!(WINDOW.contains("fn build_repo_card"));
    assert!(!WINDOW.contains("page.append(&create_fields)"));
    assert!(!WINDOW.contains("fn bind_catalog_create_name"));
    assert!(WINDOW.contains("github_publish_private_default"));
    assert!(WINDOW.contains("GITHUB_CATALOG_CREATE_PUSH"));
    assert!(WINDOW.contains("Overflow::Hidden"));
    assert!(WINDOW.contains("max_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)"));
    assert!(WINDOW.contains("propagate_natural_height(true)"));
    assert!(WINDOW.contains("change-github-about-edit-view"));
    assert!(WINDOW.contains("repo_panel_view"));
    assert!(WINDOW.contains("account_scroll"));
    assert!(!WINDOW.contains("about_box.set_width_request(280)"));
    assert!(WINDOW.contains("github_cover_stack"));
    assert!(WINDOW.contains("commits_page.append(&undo_bar)"));
    assert!(!WINDOW.contains("github_body.append(&undo_bar)"));
    assert!(WINDOW.contains(".add_named(&github_home.account_scroll"));
    assert!(WINDOW.contains("about_count_pair(\"starred-symbolic\", \"Stars\")"));
    assert!(WINDOW.contains("about_count_pair(\"view-reveal-symbolic\", \"Watching\")"));
    assert!(WINDOW.contains("about_count_pair(\"view-dual-symbolic\", \"Forks\")"));
    assert!(WINDOW.contains("pixel_size(18)"));
    assert!(!WINDOW.contains("about_count_pair(\"★\""));
    assert!(!WINDOW.contains("github_stat_column"));
    assert!(!WINDOW.contains("change-github-about-stats"));
    assert!(WINDOW.contains("fn refresh_github_about"));
    assert!(WINDOW.contains("fn commit_github_about"));
    assert!(WINDOW.contains("load_repo_about_cache"));
    assert!(WINDOW.contains("store_repo_about_cache"));
    assert!(WINDOW.contains("github_about_fetched"));
    assert!(WINDOW.contains("std::thread::spawn"));
    assert!(WINDOW.contains("github_get_repo_about_is_allowed"));
    assert!(WINDOW.contains("GithubNetworkReason::UserConfirm"));
    assert!(!WINDOW.contains("css_classes([\"change-github-about-view\"])"));
    assert!(CSS.contains(&format!(
        "-gtk-icon-size: {}px",
        crate::worktree::data::REPO_ICON_CATALOG_PX
    )));
    assert!(CSS.contains("box.github-account-page"));
    assert!(CSS.contains("scrolledwindow.github-account-scroll"));
    assert!(CSS.contains("stack.github-account-cover"));
    let github_scroll_css = CSS
        .find("scrolledwindow.github-account-scroll,")
        .expect("github-account-scroll fill rule");
    let github_fill = &CSS[github_scroll_css..github_scroll_css + 400];
    assert!(github_fill.contains("background-color: @sidebar_bg_color"));
    assert!(CSS.contains("label.change-github-about"));
    assert!(CSS.contains("row.entry.change-github-create-field"));
    assert!(CSS.contains(".edit-icon"));
    assert!(CSS.contains("spinner.change-github-create-name-spin"));
    assert!(CSS.contains("list.change-github-create-fields"));
    assert!(CSS.contains("image.change-github-create-name-ok"));
    assert!(CSS.contains("image.change-github-create-name-bad"));
    assert!(CSS.contains("@success_color"));
    assert!(CSS.contains("@error_color"));
    assert!(CSS.contains("min-width: 0"));
    assert!(CSS.contains("scrolledwindow.change-github-about-edit-scroll"));
    assert!(!CSS.contains("scrolledwindow.change-github-about {"));
    assert!(CSS.contains("image.change-github-account-logo"));
    assert!(CSS.contains("color: @accent_color"));
    assert!(WINDOW.contains("change-github-push"));
    let push_btn = WINDOW
        .find("fn action_button")
        .expect("shared panel button");
    let push_body = &WINDOW[push_btn..push_btn + 500];
    assert!(
        push_body.contains("library-github-pull-push"),
        "the shared primary uses the catalog button style"
    );
    assert!(!push_body.contains("\"pill\""));
    assert!(WINDOW.contains("add_css_class(\"suggested-action\")"));
    assert!(WINDOW.contains("change-github-account"));
    assert!(WINDOW.contains("github_account_view_open"));
    assert!(WINDOW.contains("github_account_cover_child"));
    assert!(WINDOW.contains("stash_files_cover_child"));
    assert!(WINDOW.contains("OverDownUp"));
    assert!(WINDOW.contains("publish_bar.append(&github_account)"));
    assert!(WINDOW.contains("publish_bar.append(&github_account_refresh)"));
    let refresh = WINDOW
        .find("let github_account_refresh")
        .expect("account refresh");
    let refresh_body = &WINDOW[refresh..refresh + 1200];
    assert!(
        refresh_body.contains("gtk::Align::End"),
        "refresh icon stays at the far right: {refresh_body}"
    );
    assert!(
        refresh_body.contains("github_account_gap.set_hexpand(true)"),
        "the gap pushes the refresh icon to the far right: {refresh_body}"
    );
    assert!(WINDOW.contains("github_account_refresh_visible"));
    assert!(WINDOW.contains("GITHUB_CATALOG_REFRESH_ICON"));
    assert!(!WINDOW.contains("publish_bar.append(&publish_push)"));
    assert!(WINDOW.contains("face.set_child(Some(&primary))"));
    assert!(WINDOW.contains("face.add_overlay(&check_spin)"));
    assert!(WINDOW.contains("row.append(&face)"));
    assert!(WINDOW.contains(".hexpand(true)"));
    assert!(CSS.contains("button.change-github-push"));
    assert!(WINDOW.contains("actions.append(&panel.slot)"));
    assert!(!WINDOW.contains("account_actions.append(&publish_pull)"));
    assert!(!WINDOW.contains("account_actions.append(&sign_out)"));
    assert!(WINDOW.contains("github_publish_push_visible"));
    assert!(WINDOW.contains("github_sync_plan"));
    assert!(WINDOW.contains("repo_panel_view"));
    assert!(WINDOW.contains("GITHUB_CATALOG_CHECKING"));
    assert!(include_str!("../github/panel.rs").contains("fn pull_label"));
    assert!(WINDOW.contains("All commits Pushed"));
    assert!(!WINDOW.contains("All commits are Pushed"));
    assert!(WINDOW.contains("set_sensitive(face.sensitive)"));
    assert!(WINDOW.contains("Repository Management"));
    assert!(WINDOW.contains("change-github-push-progress"));
    assert!(WINDOW.contains("fn begin_push_progress"));
    assert!(WINDOW.contains("fn paint_push_button_copy"));
    assert!(WINDOW.contains("begin_push_progress(reload, &path, \"Pushing…\", true)"));
    assert!(WINDOW.contains("push_progress_button_copy"));
    assert!(WINDOW.contains("github_refresh_missing_repo_is_allowed(reason)"));
    assert!(WINDOW.contains("fn note_github_deleted_remotes"));
    assert!(WINDOW.contains("fn apply_github_deleted_remotes"));
    assert!(WINDOW.contains("remove_named_remotes"));
    assert!(WINDOW.contains("fn present_create_push_popup"));
    assert!(WINDOW.contains("set_valign(gtk::Align::Center)"));
    assert!(WINDOW.contains("content_width(540)"));
    assert!(WINDOW.contains("content_height(160)"));
    assert!(WINDOW.contains("follows_content_size(false)"));
    assert!(WINDOW.contains("popup.dialog.force_close()"));
    assert!(WINDOW.contains("Checking repository name…"));
    assert!(WINDOW.contains("Creating repository…"));
    assert!(WINDOW.contains(".label(\"Cancel\")"));
    assert!(WINDOW.contains("github_git_error_is_connection_lost"));
    assert!(WINDOW.contains("can_close(true)"));
    assert!(WINDOW.contains("github_git_error_is_bad_credentials"));
    assert!(WINDOW.contains("github_https_session_is_corrupt"));
    assert!(!WINDOW.contains("can_close(false)"));
    assert!(WINDOW.contains("clone_eta_copy(popup.started.elapsed(), fraction)"));
    assert!(WINDOW.contains("execute_push(reload, &path, &remotes, &remote_name, true)"));
    assert!(WINDOW.contains("push_current_branch_guarded"));
    assert!(WINDOW.contains("std::thread::spawn"));
    let restore = WINDOW
        .find("pub(crate) fn restore_change_preview")
        .expect("restore_change_preview");
    let restore_open = &WINDOW[restore..restore + 520];
    assert!(restore_open.contains("stash_files_view_open"));
}

#[test]
fn files_tab_versions_lists_path_commits() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("git::list_commits_touching_path"));
    assert!(WINDOW.contains("git::load_path_version_sides"));
    assert!(WINDOW.contains("file-versions"));
    assert!(WINDOW.contains("fn open_file_versions"));
    assert!(WINDOW.contains("fn enter_file_versions"));
    assert!(WINDOW.contains("fn show_file_version_at"));
    assert!(WINDOW.contains("fn step_file_version"));
    assert!(WINDOW.contains("set_time_machine_chrome"));
    assert!(WINDOW.contains("time_machine_current_label"));
    assert!(WINDOW.contains("time_machine_shows_then_title"));
    assert!(WINDOW.contains("line_change_only_check_tooltip"));
    assert!(WINDOW.contains("line_change_only_check_icon"));
    assert!(WINDOW.contains("file-versions-changes"));
    assert!(WINDOW.contains("from_icon_name(editor::line_change_only_check_icon())"));
    assert!(WINDOW.contains("fn sync_change_only_check"));
    assert!(WINDOW.contains("preview-diff-tools"));
    assert!(WINDOW.contains("Some(preview_diff_tools.upcast_ref())"));
    let reset = WINDOW
        .find("pub(crate) fn reset_diff_titles")
        .expect("reset_diff_titles");
    let reset_body = &WINDOW[reset..reset + 500];
    assert!(reset_body.contains("change_only.set_visible(true)"));
    assert!(!reset_body.contains("change_only.set_visible(false)"));
    let labeled = WINDOW
        .find("pub(crate) fn labeled_pane")
        .expect("labeled_pane");
    let labeled_body = &WINDOW[labeled..labeled + 900];
    assert!(labeled_body.contains("adjacent"));
    assert!(labeled_body.contains("header.append(adjacent)"));
    assert!(!WINDOW.contains("\"Now\""));
    assert!(WINDOW.contains("file-versions-list"));
    assert!(WINDOW.contains("file-versions-menu"));
    assert!(!WINDOW.contains("VERSION_DROPDOWN_WIDTH"));
    assert!(!WINDOW.contains("VERSION_DROPDOWN_POPUP_WIDTH"));
    assert!(!WINDOW.contains("width_request(VERSION_DROPDOWN_WIDTH)"));
    assert!(WINDOW.contains("file-versions-text"));
    assert!(WINDOW.contains("file-versions-tool"));
    assert!(WINDOW.contains("preview-pane-header"));
    assert!(WINDOW.contains("preview-before"));
    assert!(WINDOW.contains("preview-split"));
    assert!(WINDOW.contains("header.set_margin_top(2)"));
    assert!(WINDOW.contains("VersionMenu::new"));
    assert!(WINDOW.contains("edited_menu_placement"));
    assert!(WINDOW.contains("version_menu.toggle()"));
    assert!(WINDOW.contains("version_bar.set_overflow(gtk::Overflow::Hidden)"));
    assert!(WINDOW.contains("fn fill_version_dropdown"));
    assert!(WINDOW.contains("sort_path_commits_by_date"));
    assert!(WINDOW.contains("first_changed_file_version"));
    assert!(WINDOW.contains("EllipsizeMode::Middle"));
    assert!(WINDOW.contains("editor::versions_commit_message_icon()"));
    assert!(WINDOW.contains("editor::versions_copy_icon()"));
    assert!(WINDOW.contains("editor::versions_close_label()"));
    let versions = WINDOW
        .find("fn fill_version_dropdown")
        .expect("fill_version_dropdown");
    let versions_end = WINDOW[versions..]
        .find("fn sync_change_only_check")
        .map(|at| versions + at)
        .unwrap_or(versions + 4000);
    let versions_body = &WINDOW[versions..versions_end];
    assert!(!versions_body.contains("dialog-information-symbolic"));
    assert!(!versions_body.contains("edit-copy-symbolic"));
    assert!(!WINDOW.contains("dialog-information-symbolic"));
    assert!(WINDOW.contains("version_bar.set_hexpand(false)"));
    assert!(WINDOW.contains("version_bar.set_halign(gtk::Align::Start)"));
    assert!(WINDOW.contains("Some(version_bar.upcast_ref())"));
    assert!(!WINDOW.contains("before_trailing.append(&version_bar)"));
    assert!(WINDOW.contains("file-versions-actions"));
    assert!(WINDOW.contains("before_trailing.append(&version_actions)"));
    assert!(!WINDOW.contains("version_bar.append(&version_message)"));
    assert!(!WINDOW.contains("version_bar.append(&version_restore)"));
    assert!(!WINDOW.contains("version_bar.append(&version_close)"));
    assert!(!WINDOW.contains("version_actions.append(&version_close)"));
    assert!(WINDOW.contains("after_trailing.append(&version_close)"));
    assert!(WINDOW.contains("bind_property(\"visible\", &version_close, \"visible\")"));
    assert!(WINDOW.contains("header_text_buttons.add_widget(&open_button)"));
    assert!(WINDOW.contains("header_text_buttons.add_widget(&version_close)"));
    let machine = WINDOW
        .find("pub(crate) fn set_time_machine_chrome")
        .expect("set_time_machine_chrome");
    let machine_body = &WINDOW[machine..machine + 1400];
    assert!(machine_body.contains("open_button.set_visible(false)"));
    assert!(WINDOW.contains("fn close_file_versions"));
    assert!(WINDOW.contains("versions_stays_open"));
    assert!(WINDOW.contains("load_commit_preview"));
    assert!(WINDOW.contains("if reload.editor.versions.is_active()"));
    let open = WINDOW
        .find("pub(crate) fn open_file_versions")
        .expect("open_file_versions");
    let open_body = &WINDOW[open..open + 900];
    assert!(open_body.contains("enter_file_versions"));
    assert!(!open_body.contains("file_restore"));
    assert!(!open_body.contains("soft_undo"));
    assert!(!open_body.contains("request_leave_editor"));
    let show = WINDOW
        .find("fn show_file_version_at")
        .expect("show_file_version_at");
    let show_body = &WINDOW[show..show + 1800];
    assert!(show_body.contains("git::load_path_version_sides"));
    assert!(show_body.contains("set_time_machine_chrome"));
    assert!(show_body.contains("show_sides"));
    assert!(show_body.contains("content_host.set_visible_child_name(\"preview\")"));
    assert!(!show_body.contains("file_restore"));
    assert!(!show_body.contains("soft_undo"));
    assert!(!show_body.contains("request_leave_editor"));
    assert!(WINDOW.contains("open_file_versions(&reload)"));
    assert!(WINDOW.contains("fn open_tree_file_versions"));
    assert!(WINDOW.contains("fn apply_tree_file_versions"));
    assert!(WINDOW.contains("PendingLeave::FileVersions"));
    assert!(WINDOW.contains("set_versions_active(true)"));
    assert!(WINDOW.contains("\"Versions\""));
    assert!(WINDOW.contains("add(\"versions\""));
    let select = WINDOW
        .find("pub(crate) fn select_tree_path_apply")
        .expect("select_tree_path_apply");
    let select_end = WINDOW[select..]
        .find("pub(crate) fn toggle_tree_dir")
        .expect("toggle_tree_dir");
    let select_body = &WINDOW[select..select + select_end];
    assert!(select_body.contains("versions_stays_open"));
    assert!(select_body.contains("close_file_versions"));
    assert!(!select_body.contains("enter_file_versions"));
    let deselect = WINDOW
        .find("pub(crate) fn deselect_tree_editor")
        .expect("deselect_tree_editor");
    let deselect_body = &WINDOW[deselect..deselect + 500];
    assert!(deselect_body.contains("close_file_versions"));
}

#[test]
fn files_tree_properties_is_read_only_dialog() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn show_tree_properties"));
    assert!(WINDOW.contains("fn present_path_properties"));
    assert!(WINDOW.contains("workdir::load_path_properties"));
    assert!(WINDOW.contains("\"Properties\""));
    assert!(WINDOW.contains("add(\"properties\""));
    assert!(WINDOW.contains("\"Type\""));
    assert!(WINDOW.contains("\"Size\""));
    assert!(WINDOW.contains("\"Parent Folder\""));
    assert!(WINDOW.contains("\"Modified\""));
    assert!(WINDOW.contains("\"Accessed\""));
    assert!(WINDOW.contains("selectable(false)"));
    assert!(WINDOW.contains("PreferencesPage"));
    assert!(WINDOW.contains("add_suffix"));
    assert!(WINDOW.contains("PROPERTIES_ICON_PX"));
    let show = WINDOW
        .find("pub(crate) fn show_tree_properties")
        .expect("show_tree_properties");
    let body = &WINDOW[show..show + 6500];
    assert!(body.contains("load_path_properties"));
    assert!(body.contains("combine_path_properties"));
    assert!(body.contains("PROPERTIES_DIALOG_WIDTH"));
    assert!(body.contains("set_size_request(PROPERTIES_DIALOG_WIDTH, -1)"));
    assert!(WINDOW.contains("PROPERTIES_DIALOG_WIDTH: i32 = 400"));
    assert!(!WINDOW.contains("PROPERTIES_DIALOG_WIDTH: i32 = 600"));
    assert!(body.contains("adw::Dialog"));
    assert!(body.contains("title-2"));
    assert!(body.contains("selectable(false)"));
    assert!(!body.contains("page.add(&perms)"));
    let value = WINDOW
        .find("fn properties_value_label")
        .expect("properties_value_label");
    let value_fn = &WINDOW[value..value + 500];
    assert!(value_fn.contains("hexpand(true)"));
    assert!(value_fn.contains("wrap(false)"));
    assert!(!value_fn.contains("WrapMode::WordChar"));
    assert!(!body.contains("boxed-list"));
    assert!(!body.contains("content_width(420)"));
    assert!(!body.contains("write_file"));
    assert!(!body.contains("fs::write"));
    assert!(!body.contains("git2"));
    assert!(WINDOW.contains("tree_menu_target(rel.is_some(), is_dir, selected)"));
}

#[test]
fn files_tab_restore_version_is_confirmed() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("git::restore_path_from_commit"));
    assert!(WINDOW.contains("fn confirm_restore_file_version"));
    assert!(WINDOW.contains("file-versions-restore"));
    assert!(WINDOW.contains("editor::versions_copy_icon()"));
    assert!(WINDOW.contains("Copy into current file"));
    assert!(WINDOW.contains("set_default_response(Some(\"cancel\"))"));
    assert!(WINDOW.contains("if response != \"copy\""));
    assert!(!WINDOW.contains("PendingLeave::RestoreVersion"));
    let confirm = WINDOW
        .find("fn confirm_restore_file_version")
        .expect("confirm_restore_file_version");
    let dialog = &WINDOW[confirm..confirm + 1800];
    assert!(dialog.contains("if response != \"copy\""));
    assert!(dialog.contains("set_default_response(Some(\"copy\"))"));
    assert!(dialog.contains("set_close_response(\"cancel\")"));
    assert!(dialog.contains("apply_restore_file_version"));
    assert!(!dialog.contains("request_leave_editor"));
    assert!(!dialog.contains("commit_index"));
    assert!(!dialog.contains("restore_branch_to_commit"));
    let apply = WINDOW
        .find("fn apply_restore_file_version")
        .expect("apply_restore_file_version");
    let helper = &WINDOW[apply..apply + 1100];
    assert!(helper.contains("git::restore_path_from_commit"));
    assert!(helper.contains("set_versions_active(false)"));
    assert!(helper.contains("paint_worktree_file"));
    assert!(helper.contains("refresh_changes"));
    assert!(helper.contains("Copied into the current file."));
    assert!(!helper.contains("commit_index"));
    assert!(!helper.contains("restore_branch_to_commit"));
}

#[test]
fn github_tab_undo_last_commit_hides_when_published() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let undo_sync = WINDOW
        .find("pub(crate) fn sync_undo_commit_visible")
        .expect("sync_undo_commit_visible");
    let undo_body = &WINDOW[undo_sync..undo_sync + 1200];
    assert!(undo_body.contains("git::classify_push_readiness"));
    assert!(undo_body.contains("git::tip_unpublished_from_readiness"));
    assert!(!undo_body.contains("has_status, true)"));
}

#[test]
fn github_tab_undo_last_commit_is_confirmed() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("git::soft_undo_last_commit"));
    assert!(WINDOW.contains("fn confirm_undo_last_commit"));
    assert!(WINDOW.contains("load_soft_undo_preview"));
    assert!(WINDOW.contains("if response != \"undo\""));
    assert!(WINDOW.contains("set_default_response(Some(\"cancel\"))"));
    assert!(WINDOW.contains("change-undo-commit"));
    assert!(WINDOW.contains("Restore this commit?"));
    let undo = WINDOW
        .find("fn confirm_undo_last_commit")
        .expect("confirm_undo_last_commit");
    let dialog = &WINDOW[undo..undo + 2800];
    assert!(dialog.contains("if response != \"undo\""));
    assert!(dialog.contains("build_undo_last_commit_dialog("));
    assert!(dialog.contains("git::soft_undo_last_commit"));
    assert!(dialog.contains("set_composer_message"));
    assert!(dialog.contains("preview.subject"));
    assert!(dialog.contains("preview.body"));
    assert!(dialog.contains("preview.conflicting_paths"));
    assert!(dialog.contains("set_extra_child"));
    assert!(dialog.contains("undo_last_commit_extra"));
    assert!(dialog.contains("Stashed"));
    assert!(dialog.contains("reload_history_scope"));
    assert!(WINDOW.contains("fn undo_message_snapshot"));
    assert!(WINDOW.contains("changes-composer-card"));
    assert!(WINDOW.contains("changes-files"));
    let extra = WINDOW
        .find("fn undo_last_commit_extra")
        .expect("undo_last_commit_extra");
    let extra_body = &WINDOW[extra..extra + 1100];
    assert!(extra_body.contains("Orientation::Horizontal"));
    assert!(extra_body.contains("undo_message_snapshot"));
    assert!(extra_body.contains("\"Stash\""));
    assert!(WINDOW.contains("UNDO_LIST_MIN_WIDTH"));
    assert!(WINDOW.contains("min_content_width(UNDO_LIST_MIN_WIDTH)"));
    assert!(WINDOW.contains("set_size_request(dialog_width, -1)"));
    let row = WINDOW.find("fn undo_path_row").expect("undo_path_row");
    let row_body = &WINDOW[row..row + 700];
    assert!(row_body.contains("undo_row_box"));
    assert!(!row_body.contains("change_row_box"));
    assert!(!row_body.contains("pan-end-symbolic"));
    assert!(!extra_body.contains("ActionRow"));
    assert!(!extra_body.contains("undo_path_subtitle"));
    assert!(!dialog.contains("Restore this commit?"));
    assert!(!dialog.contains("git::restore_branch_to_commit"));
    let history = WINDOW
        .find("pub(crate) fn confirm_restore(")
        .expect("confirm_restore");
    let restore = &WINDOW[history..history + 1800];
    assert!(restore.contains("Restore this commit?"));
}

#[test]
fn tools_session_shows_dropdown_after_two_sessions() {
    assert!(!tools_session_shows_dropdown(0));
    assert!(!tools_session_shows_dropdown(1));
    assert!(!tools_session_shows_dropdown(2));
    assert!(tools_session_shows_dropdown(3));
    assert!(tools_session_shows_dropdown(8));
}

/// T13: cwd None → None; Some(p) → Some(p).
#[test]
fn t13_terminal_cwd_tracks_worktree() {
    assert_eq!(terminal_cwd(None), None);
    let worktree = PathBuf::from("/tmp/worktree");
    assert_eq!(terminal_cwd(Some(&worktree)), Some(worktree));
}

/// T14: Some("/bin/zsh") → zsh; None or "" → /bin/bash.
#[test]
fn t14_terminal_shell_uses_env_or_bash() {
    assert_eq!(terminal_shell(Some("/bin/zsh")), PathBuf::from("/bin/zsh"));
    assert_eq!(terminal_shell(None), PathBuf::from("/bin/bash"));
    assert_eq!(terminal_shell(Some("")), PathBuf::from("/bin/bash"));
}

/// T15: spawn only when cwd is Some.
#[test]
fn t15_terminal_should_spawn_only_with_cwd() {
    assert!(!terminal_should_spawn(None));
    assert!(terminal_should_spawn(Some(Path::new("/tmp/worktree"))));
}

/// T16: unload repository implies no live PTY.
#[test]
fn t16_tools_live_pty_after_unload_is_zero() {
    assert_eq!(tools_live_pty_after_unload(0), 0);
    assert_eq!(tools_live_pty_after_unload(4), 0);
}

#[test]
fn add_tools_terminal_tab_selects_new_page_before_focus() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("pub(crate) fn add_tools_terminal_tab")
        .expect("add_tools_terminal_tab");
    let end = WINDOW[start..]
        .find("pub(crate) fn activate_new_tools_tab")
        .expect("activate_new_tools_tab");
    let body = &WINDOW[start..start + end];
    let append_at = body
        .find("reload.tools_tabs.append(&child)")
        .expect("append");
    let select_at = body
        .find("reload.tools_tabs.set_selected_page(&page)")
        .expect("select new page");
    let focus_at = body
        .find("grab_tools_terminal_focus(reload)")
        .expect("focus");
    assert!(append_at < select_at);
    assert!(select_at < focus_at);
}

#[test]
fn menu_notify_v1_close_repo_toast_island_and_os_notifications() {
    assert!(crate::settings::os_notifications(None));
    const SCHEMA: &str = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
    assert!(SCHEMA.contains("<key name=\"os-notifications\" type=\"b\">"));
    const PREFS: &str = include_str!("../app/preferences.rs");
    assert!(PREFS.contains("Operating-system notifications"));
    assert!(PREFS.contains("KEY_OS_NOTIFICATIONS"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("\"_Close Repository\""));
    assert!(WINDOW.contains("\"win.close-repository\""));
    assert!(WINDOW.contains("toast_overlay.set_child(Some(&stack))"));
    assert!(WINDOW.contains("toolbar.set_content(Some(&toast_overlay))"));
    assert!(WINDOW.contains("path_host.set_child(Some(&path_button))"));
    let notify = WINDOW
        .find("pub(crate) fn notify_tools_tasks_complete")
        .expect("notify_tools_tasks_complete");
    let notify_body = &WINDOW[notify..notify + 1200];
    assert!(notify_body.contains("let send_os = settings::os_notifications"));
    let island_at = notify_body.find("announce_task_complete").expect("island");
    let if_send_os = notify_body.find("if send_os {").expect("if send_os");
    let send_at = notify_body
        .find("app.send_notification")
        .expect("send_notification");
    assert!(island_at < if_send_os && if_send_os < send_at);
}
