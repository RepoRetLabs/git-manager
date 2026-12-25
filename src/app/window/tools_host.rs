//! tools host helpers for the window shell.

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::Instant;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{Cast, EventControllerExt, WidgetExt};
use vte4::prelude::TerminalExt;

use super::*;
use crate::chrome;
use crate::identity::APP_ICON_SYMBOLIC;
use crate::pane::{self, ToolsPaneMode};
use crate::process;
use crate::recents;
use crate::terminal;

use super::session::HistoryReload;

fn bind_editor_host_slide(reload: &HistoryReload) {
    let slide = reload.preview.editor_slide.borrow().clone();
    if let Some(slide) = slide {
        reload.editor.bind_tools_host_slide(slide);
    }
}

pub(crate) fn apply_tools_pane_mode(reload: &HistoryReload, mode: ToolsPaneMode) {
    bind_editor_host_slide(reload);
    if reload.ignore_tools.get() {
        return;
    }
    reload.ignore_tools.set(true);
    let prev = reload.tools_mode.get();
    reload.tools_mode.set(mode);
    let split = &reload.tools_split;
    let want_show = pane::tools_pane_show_sidebar(mode);
    let want_collapsed = pane::tools_pane_collapsed(mode);
    let animates = pane::tools_preview_slide_animates(prev, mode);
    if !want_show && pane::tools_pane_show_sidebar(prev) {
        reload.tools_wide_closed_latch.set(true);
    }
    if animates && want_show {
        reload.tools_defer_open_rest.set(true);
    }
    if !want_show {
        reload.tools_defer_open_rest.set(false);
    }
    let progress = reload.preview.slide_progress.get();
    let defer_open = reload.tools_defer_open_rest.get();
    if pane::tools_slide_at_rest(progress)
        && !pane::tools_opening_rest_defers_collapse(defer_open, progress)
    {
        sync_tools_wide_room(reload);
    }
    if animates && want_show {
        arm_tools_open_column(reload);
    }
    if want_show {
        ensure_tools_terminal_tab(reload);
        // Pin first: collapsing otherwise hides the sidebar, then
        // set_show_sidebar(true) slides it out again.
        split.set_pin_sidebar(pane::tools_split_pin_sidebar(mode));
        if split.is_collapsed() != want_collapsed {
            split.set_collapsed(want_collapsed);
        }
        sync_tools_pane_width(reload);
        if !split.shows_sidebar() {
            split.set_show_sidebar(true);
        }
    } else {
        // Translate off at rest width. Shrinking max_sidebar_width reflows VTE
        // and stalls on the child min-width about halfway through the spring.
        debug_assert!(pane::tools_overlay_closes_by_translate());
        if split.shows_sidebar() {
            split.set_show_sidebar(false);
        }
        if !split.is_collapsed() {
            split.set_collapsed(true);
        }
        split.set_pin_sidebar(false);
    }
    split.set_enable_hide_gesture(pane::tools_enable_hide_gesture(mode));
    if pane::tools_shifts_layout(mode) {
        split.add_css_class("tools-docked");
    } else {
        split.remove_css_class("tools-docked");
    }
    if reload.tools_toggle.is_active() != want_show {
        reload.tools_toggle.set_active(want_show);
    }
    sync_tools_full_button(reload);
    reload
        .preview
        .set_after_only(pane::tools_preview_after_only(mode));
    reload.editor.on_tools_overlay(want_show);
    if !want_show {
        restore_parked_compare(reload);
    }
    reload.preview.play_preview_slide(
        pane::tools_preview_slide_to(mode, reload.tools_expanded.get()),
        animates,
    );
    if !animates {
        reload.editor.snap_index_tools_collapsed(want_show);
    }
    if want_show {
        start_tools_width_sync(reload);
        sync_tools_pane_width(reload);
        tools_split_enable_content(split, mode);
        let focus = reload.clone();
        glib::idle_add_local_once(move || grab_tools_terminal_focus(&focus));
    } else {
        reload.tools_extent_sig.set(0);
    }
    reload.ignore_tools.set(false);
    sync_close_tools_tab(reload);
    super::files_tree::sync_tucked_file_dim(reload);
}

pub(crate) fn measure_tools_clamp_px(widget: &gtk::Widget) -> i32 {
    let settings = widget.settings();
    adw::LengthUnit::Pt
        .to_px(f64::from(editor::MD_PREVIEW_CLAMP_PT), Some(&settings))
        .round()
        .max(1.0) as i32
}

pub(crate) fn refresh_tools_clamp_px(reload: &HistoryReload) {
    let clamp_px = measure_tools_clamp_px(reload.tools_split.upcast_ref());
    if reload.tools_clamp_px.replace(clamp_px) == clamp_px {
        return;
    }
    if pane::tools_slide_at_rest(reload.preview.slide_progress.get()) {
        sync_tools_wide_room(reload);
        if pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
            sync_tools_pane_width(reload);
        }
    }
}

/// Files is showing a two-file compare, so a wide Tools column is one third.
fn tools_pair_open(reload: &HistoryReload) -> bool {
    reload.content_host.visible_child_name().as_deref() == Some("editor")
        && reload.editor.compare_showing()
}

/// A wide Files document shares the file area in thirds.
/// History and GitHub keep the document-column cap.
fn tools_column_thirds(reload: &HistoryReload) -> bool {
    if reload.content_host.visible_child_name().as_deref() != Some("editor") {
        return false;
    }
    pane::tools_shares_thirds(
        reload.editor.compare_showing(),
        reload.editor.document_column_thirds(),
    )
}

/// Lock the open column before the spring so both files and Tools ease to one target.
fn arm_tools_open_column(reload: &HistoryReload) {
    let width = reload.tools_split.width();
    let clamp = reload.tools_clamp_px.get();
    if width <= 0 {
        return;
    }
    let currently_wide = reload.tools_wide_room.get();
    let wide = pane::tools_wide_room(width, clamp, currently_wide);
    let thirds = tools_column_thirds(reload);
    let deployed = pane::tools_deployed_width(width, clamp, wide, thirds);
    reload.tools_deployed_width.set(deployed);
    reload.preview.set_wide_column(wide, clamp);
    reload.preview.set_editor_pair_thirds(wide && thirds);
    reload.editor.set_tools_wide(wide, clamp);
    let mode = reload.tools_mode.get();
    let rest = pane::TOOLS_SLIDE_HALF;
    let (min, max, frac) = pane::tools_sidebar_extent(mode, width, deployed, rest);
    reload.tools_split.set_min_sidebar_width(min);
    reload.tools_split.set_max_sidebar_width(max);
    reload.tools_split.set_sidebar_width_fraction(frac);
    reload
        .tools_extent_sig
        .set(pane::tools_extent_sig(mode, width, deployed, rest));
    // A compare pops the sidebar in. Adwaita's reveal was a second motion on
    // top of the file inset. A markdown page keeps that reveal: it is the slide.
    if wide && tools_pair_open(reload) {
        let settings = reload.tools_split.settings();
        let animations = settings.is_gtk_enable_animations();
        settings.set_gtk_enable_animations(false);
        if !reload.tools_split.shows_sidebar() {
            reload.tools_split.set_show_sidebar(true);
        }
        settings.set_gtk_enable_animations(animations);
    }
}

pub(crate) fn sync_tools_wide_room(reload: &HistoryReload) {
    bind_editor_host_slide(reload);
    let total = reload.tools_split.width();
    if total <= 0 {
        return;
    }
    let clamp_px = reload.tools_clamp_px.get();
    let was_wide = reload.tools_wide_room.get();
    let wide = pane::tools_wide_room(total, clamp_px, was_wide);
    let thirds = tools_column_thirds(reload);
    let deployed = pane::tools_deployed_width(total, clamp_px, wide, thirds);
    reload.preview.set_editor_pair_thirds(thirds);
    reload.tools_deployed_width.set(deployed);
    reload.preview.set_wide_column(wide, clamp_px);
    reload.editor.set_tools_wide(wide, clamp_px);
    if wide != was_wide {
        reload.tools_wide_room.set(wide);
    }
    if was_wide && !wide && reload.editor.repo_search_showing() {
        super::files_tree::conceal_tools_for_repo_search(reload);
    }
    sync_compare_collapse(reload);
    super::files_tree::sync_tucked_file_dim(reload);
}

/// Restore a pair that an older narrow Tools open parked.
/// Cheap and idempotent: the Temporary tick calls this every frame.
/// Off the Files tab the parked pair stays put until Files is showing again.
/// A narrow Tools open leaves the duo showing. It does not park.
pub(crate) fn sync_compare_collapse(reload: &HistoryReload) {
    if reload.changes.tab.get() != crate::workdir::RepoTab::Repository {
        return;
    }
    let parked = reload.compare_collapsed.borrow().is_some();
    let wide = reload.tools_wide_room.get();
    if parked && !pane::tools_compare_collapses(wide) {
        // Leave the pair parked while the left edit is unsaved. Autosave clears
        // the dirty flag, and the next tick restores. Closing Tools saves first.
        if reload.editor.is_dirty() {
            return;
        }
        restore_parked_compare(reload);
    }
}

pub(crate) fn maybe_auto_open_tools_when_wide(reload: &HistoryReload) {
    if reload.editor.repo_search_showing() {
        return;
    }
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let progress = reload.preview.slide_progress.get();
    if !pane::tools_slide_at_rest(progress) {
        return;
    }
    sync_tools_wide_room(reload);
    if pane::tools_should_auto_open(
        reload.open_tools_when_wide.get(),
        reload.tools_wide_closed_latch.get(),
        reload.tools_mode.get(),
        reload.tools_wide_room.get(),
        progress,
    ) {
        apply_tools_pane_mode(reload, ToolsPaneMode::Temporary);
    }
}

pub(crate) fn sync_tools_pane_width(reload: &HistoryReload) {
    let mode = reload.tools_mode.get();
    if !pane::tools_overlay_width_follows_progress(mode) {
        return;
    }
    let total = reload.tools_split.width();
    if total <= 0 {
        return;
    }
    let progress = reload.preview.slide_progress.get();
    let defer_open = reload.tools_defer_open_rest.get();
    let opening_rest = pane::tools_opening_rest_defers_collapse(defer_open, progress);
    if !opening_rest && pane::tools_slide_at_rest(progress) {
        if defer_open {
            reload.tools_defer_open_rest.set(false);
        }
        sync_tools_wide_room(reload);
    }
    let deployed = if reload.tools_deployed_width.get() > 0 {
        reload.tools_deployed_width.get()
    } else {
        pane::tools_deployed_width(
            total,
            reload.tools_clamp_px.get(),
            reload.tools_wide_room.get(),
            tools_column_thirds(reload),
        )
    };
    let sig = pane::tools_extent_sig(mode, total, deployed, progress);
    if pane::tools_spring_skips_sidebar_resize(progress) {
        return;
    }
    if sig == reload.tools_extent_sig.get() {
        return;
    }
    reload.tools_extent_sig.set(sig);
    let (min, max, frac) = pane::tools_sidebar_extent(mode, total, deployed, progress);
    reload.tools_split.set_min_sidebar_width(min);
    reload.tools_split.set_max_sidebar_width(max);
    reload.tools_split.set_sidebar_width_fraction(frac);
}

pub(crate) fn start_tools_width_sync(reload: &HistoryReload) {
    if reload.tools_width_tick.get() {
        return;
    }
    reload.tools_width_tick.set(true);
    reload.tools_split.add_tick_callback(clone!(
        #[strong]
        reload,
        move |_, _| {
            if !pane::tools_overlay_width_follows_progress(reload.tools_mode.get()) {
                reload.tools_width_tick.set(false);
                reload.tools_extent_sig.set(0);
                return glib::ControlFlow::Break;
            }
            sync_tools_pane_width(&reload);
            glib::ControlFlow::Continue
        }
    ));
}

/// OverlaySplitView puts a click-away shield over the content. That blocked
/// scrolling the file preview while Tools was open. Showing the overlay also
/// clears `can_focus` on the content bin, which blocked the Repository editor.
pub(crate) fn tools_split_passthrough_preview(split: &adw::OverlaySplitView) {
    let mut child = split.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if pane::tools_overlay_is_click_shield(
            widget.css_name().as_str(),
            widget.first_child().is_some(),
        ) {
            widget.set_can_target(false);
        }
        child = next;
    }
}

pub(crate) fn tools_split_enable_content(split: &adw::OverlaySplitView, mode: ToolsPaneMode) {
    tools_split_passthrough_preview(split);
    if !pane::tools_overlay_keeps_content_input(mode) {
        return;
    }
    let mut child = split.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        let classes = widget.css_classes();
        let class_refs: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
        if pane::tools_overlay_is_content_bin(
            widget.css_name().as_str(),
            widget.first_child().is_some(),
            &class_refs,
        ) {
            widget.set_can_focus(true);
        }
        child = next;
    }
}

pub(crate) fn apply_tools_expanded(reload: &HistoryReload, expanded: bool) {
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        return;
    }
    if reload.tools_expanded.get() == expanded {
        sync_tools_full_button(reload);
        return;
    }
    reload.tools_expanded.set(expanded);
    sync_tools_full_button(reload);
    reload.preview.play_preview_slide(
        pane::tools_preview_slide_to(reload.tools_mode.get(), expanded),
        pane::tools_cover_animates(),
    );
}

pub(crate) fn activate_toggle_tools_expanded(reload: &HistoryReload) {
    if reload.editor.repo_search_showing() && !reload.tools_wide_room.get() {
        return;
    }
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let shown = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    match pane::tools_maximize_shortcut(shown, reload.tools_expanded.get()) {
        pane::ToolsMaximizeNext::OpenMaximized => {
            reload.tools_expanded.set(true);
            apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
        }
        pane::ToolsMaximizeNext::SetExpanded(expanded) => {
            apply_tools_expanded(reload, expanded);
        }
    }
}

pub(crate) fn restore_tools_half_for_file_preview(reload: &HistoryReload) {
    if pane::tools_file_preview_restores_half(
        pane::tools_pane_show_sidebar(reload.tools_mode.get()),
        reload.tools_expanded.get(),
    ) {
        apply_tools_expanded(reload, false);
    }
}

pub(crate) fn sync_tools_full_button(reload: &HistoryReload) {
    let expanded = reload.tools_expanded.get();
    if reload.tools_full.is_active() != expanded {
        let held = reload.ignore_tools.replace(true);
        reload.tools_full.set_active(expanded);
        reload.ignore_tools.set(held);
    }
    reload
        .tools_full
        .set_icon_name("focus-legacy-systray-symbolic");
    let (label, accel) = if expanded {
        ("Restore pane width", pane::TOOLS_MAXIMIZE_ACCEL)
    } else {
        ("Maximize pane", pane::TOOLS_MAXIMIZE_ACCEL)
    };
    let tip = chrome::tooltip_with_shortcut(label, accel);
    reload.tools_full.set_tooltip_text(Some(&tip));
    reload
        .tools_full
        .update_property(&[gtk::accessible::Property::Label(label)]);
}

const TOOLS_PANE_CSS: &str = "
.tools-pane-tabs button.tools-maximize,
.tools-pane-tabs button.tools-new-tab,
.tools-pane-tabs button.tools-sessions {
  min-width: 34px;
  min-height: 34px;
  padding: 0;
}
.tools-pane-tabs button.tools-sessions-menu {
  min-height: 34px;
  padding: 0 2px;
}
.tools-pane-tabs button.tools-maximize image {
  -gtk-icon-size: 20px;
}
.tools-pane-tabs button.tools-maximize:not(:checked) image {
  -gtk-icon-transform: scaleX(-1);
}
button.tools-sessions.tools-session-busy image,
button.tools-sessions-menu.tools-session-busy image {
  color: @accent_color;
  animation: tools-busy-pulse 1.2s ease-in-out infinite;
}
.tools-pane-tabs tabbox.single-tab tab {
  background-color: color-mix(in srgb, currentColor 10%, transparent);
}
.tools-pane-tabs tabbox.single-tab tab:hover {
  background-color: color-mix(in srgb, currentColor 13%, transparent);
}
.tools-pane-tabs tabbox.single-tab tab:active {
  background-color: color-mix(in srgb, currentColor 19%, transparent);
}
";

pub(crate) fn install_tools_pane_css() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(TOOLS_PANE_CSS);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

pub(crate) fn build_tools_pane() -> (
    adw::ToolbarView,
    adw::TabView,
    gtk::Button,
    gtk::ToggleButton,
    gtk::Button,
    gtk::MenuButton,
    gtk::Stack,
    gtk::ListBox,
) {
    install_tools_pane_css();
    let full = gtk::ToggleButton::builder()
        .icon_name("focus-legacy-systray-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Maximize pane",
            pane::TOOLS_MAXIMIZE_ACCEL,
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "tools-maximize"])
        .build();
    full.update_property(&[gtk::accessible::Property::Label("Maximize pane")]);
    let new_tab = gtk::Button::builder()
        .icon_name("tab-new-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "New tab",
            "<Control><Shift>t",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "tools-new-tab"])
        .build();
    new_tab.update_property(&[gtk::accessible::Property::Label("New tab")]);
    let sessions = gtk::Button::builder()
        .icon_name("view-paged-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Switch session",
            "<Control>equal",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .sensitive(false)
        .css_classes(["flat", "tools-sessions"])
        .build();
    sessions.update_property(&[gtk::accessible::Property::Label("Switch session")]);
    let sessions_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["tools-session-list"])
        .build();
    sessions_list.set_can_focus(true);
    let sessions_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .max_content_height(280)
        .child(&sessions_list)
        .build();
    let sessions_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .child(&sessions_scroll)
        .build();
    let sessions_menu = gtk::MenuButton::builder()
        .icon_name("view-paged-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Switch session",
            "<Control>equal",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .always_show_arrow(true)
        .sensitive(false)
        .css_classes(["flat", "tools-sessions-menu"])
        .popover(&sessions_popover)
        .build();
    sessions_menu.update_property(&[gtk::accessible::Property::Label("Switch session")]);
    let sessions_list_focus = sessions_list.clone();
    sessions_popover.connect_show(move |_| {
        glib::idle_add_local_once(clone!(
            #[strong]
            sessions_list_focus,
            move || {
                if let Some(row) = sessions_list_focus.selected_row() {
                    let _ = row.grab_focus();
                } else {
                    let _ = sessions_list_focus.grab_focus();
                }
            }
        ));
    });
    let sessions_stack = gtk::Stack::new();
    sessions_stack.add_named(&sessions, Some("cycle"));
    sessions_stack.add_named(&sessions_menu, Some("menu"));
    sessions_stack.set_visible_child_name("cycle");
    let start = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    start.append(&full);
    start.append(&new_tab);
    let tabs = adw::TabView::new();
    tabs.set_vexpand(true);
    let bar = adw::TabBar::new();
    bar.add_css_class("tools-pane-tabs");
    bar.set_view(Some(&tabs));
    bar.set_autohide(false);
    bar.set_expand_tabs(pane::tools_tab_bar_expand_tabs());
    bar.set_hexpand(true);
    bar.set_start_action_widget(Some(&start));
    bar.set_end_action_widget(Some(&sessions_stack));
    let pane = adw::ToolbarView::new();
    pane.add_css_class("tools-pane");
    pane.add_css_class("pane-rule-end");
    pane.upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::Label("Tools")]);
    pane.add_top_bar(&bar);
    pane.set_content(Some(&tabs));
    (
        pane,
        tabs,
        new_tab,
        full,
        sessions,
        sessions_menu,
        sessions_stack,
        sessions_list,
    )
}

pub(crate) fn add_tools_terminal_tab(reload: &HistoryReload) {
    add_tools_terminal_tab_in(reload, true, None);
}

fn add_tools_terminal_tab_in(reload: &HistoryReload, take_keys: bool, cwd: Option<&Path>) {
    add_tools_terminal_tab_spawn(reload, take_keys, cwd, None);
}

fn add_tools_terminal_tab_spawn(
    reload: &HistoryReload,
    take_keys: bool,
    cwd: Option<&Path>,
    startup: Option<&str>,
) {
    let expected = pane::tools_tab_count_after_new(reload.tools_tabs.n_pages() as u32);
    let serial = pane::tools_next_tab_serial(reload.tools_tab_serial.get());
    reload.tools_tab_serial.set(serial);
    let title = pane::tools_tab_title(serial);
    let repo = reload.opened_repo.borrow().clone();
    let spawn = cwd.map(Path::to_path_buf).or_else(|| repo.clone());
    let child = terminal::tools_tab_child(
        spawn.as_deref(),
        startup,
        &reload.tools_live_pty,
        serial,
        &reload.tools_shell_pid,
    );
    let page = reload.tools_tabs.append(&child);
    page.set_title(&title);
    if let Some(repo) = repo.as_ref() {
        page.set_keyword(&pane::tools_tab_id(serial, repo));
        reload
            .tools_repo_last
            .borrow_mut()
            .insert(repo.clone(), serial);
    }
    bind_tools_tab_title(&page, &title);
    bind_tools_tab_exit(reload, &page);
    bind_tools_tab_session(reload, &page, serial);
    bind_tools_tab_busy(reload, &page);
    let ignored = reload.tools_ignore_tabs.get();
    if !take_keys {
        reload.tools_ignore_tabs.set(true);
    }
    reload.tools_tabs.set_selected_page(&page);
    if !take_keys {
        reload.tools_ignore_tabs.set(ignored);
    }
    ensure_tools_busy_poll(reload);
    debug_assert_eq!(reload.tools_tabs.n_pages() as u32, expected);
    sync_close_tools_tab(reload);
    if take_keys {
        grab_tools_terminal_focus(reload);
    }
}

pub(crate) fn activate_new_tools_tab(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let hidden = !pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let was_empty = pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32);
    if hidden {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    if !(hidden && was_empty) {
        add_tools_terminal_tab(reload);
    }
}

/// Show the Tools pane and append one terminal whose directory is `cwd`.
///
/// A pane that is still hidden and has no tabs gets this directory as its
/// first tab. Tabs that are already open keep the directory they were
/// spawned with.
pub(crate) fn open_tools_terminal_at(reload: &HistoryReload, cwd: &Path) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let shown = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let first = pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32);
    if !shown && first {
        add_tools_terminal_tab_in(reload, true, Some(cwd));
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
        return;
    }
    if !shown {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    add_tools_terminal_tab_in(reload, true, Some(cwd));
}

/// New Tools tab in `cwd` that sources one environment and stays open.
pub(crate) fn open_tools_terminal_running(reload: &HistoryReload, cwd: &Path, startup: &str) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let shown = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let first = pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32);
    if !shown && first {
        add_tools_terminal_tab_spawn(reload, true, Some(cwd), Some(startup));
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
        return;
    }
    if !shown {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    add_tools_terminal_tab_spawn(reload, true, Some(cwd), Some(startup));
}

pub(crate) fn sync_close_tools_tab(reload: &HistoryReload) {
    let shown = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let on = pane::tools_close_tab_enabled(shown, reload.tools_tabs.n_pages() as u32);
    reload.close_tools_tab.set_enabled(on);
}

pub(crate) fn activate_close_tools_tab(reload: &HistoryReload) {
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        return;
    }
    let Some(page) = reload.tools_tabs.selected_page() else {
        return;
    };
    reload.tools_tabs.close_page(&page);
}

pub(crate) fn tools_page_close_busy(reload: &HistoryReload, page: &adw::TabPage) -> (bool, bool) {
    let Some(serial) = page
        .keyword()
        .as_deref()
        .and_then(pane::tools_tab_id_serial)
    else {
        return (false, false);
    };
    let busy = reload.tools_busy.borrow().contains(&serial);
    let live = reload.tools_shell_pid.borrow().contains_key(&serial);
    (busy, live)
}

pub(crate) fn finish_tools_page_close(reload: &HistoryReload, page: &adw::TabPage, closing: bool) {
    let view = &reload.tools_tabs;
    if view.page_position(page) < 0 {
        return;
    }
    if !closing {
        view.close_page_finish(page, false);
        return;
    }
    let remaining = pane::tools_tab_count_after_close(view.n_pages() as u32);
    let serial = page
        .keyword()
        .as_deref()
        .and_then(pane::tools_tab_id_serial);
    view.close_page_finish(page, true);
    if let Some(serial) = serial {
        forget_tools_tab_serial(reload, serial);
        sync_tools_session_switcher(reload);
        sync_library_session_dots(reload);
    }
    if pane::tools_close_last_hides(remaining) {
        if pane::tools_reset_serial_on_last_close(remaining, reload.tools_park.n_pages() as u32) {
            reload.tools_tab_serial.set(0);
            reload.tools_repo_last.borrow_mut().clear();
        }
        reload.tools_wide_closed_latch.set(true);
        apply_tools_pane_mode(reload, pane::tools_hide(reload.tools_mode.get()));
    }
    sync_close_tools_tab(reload);
}

pub(crate) fn build_close_busy_tools_dialog() -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(pane::tools_close_busy_tab_heading())
        .body(pane::tools_close_busy_tab_body())
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("close", "Close tab");
    dialog.set_response_appearance("close", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn confirm_close_busy_tools_tab(reload: &HistoryReload, page: adw::TabPage) {
    let dialog = build_close_busy_tools_dialog();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                finish_tools_page_close(&reload, &page, response == "close");
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn bind_tools_tab_title(page: &adw::TabPage, fallback: &str) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    page.set_title(&pane::tools_tab_label(
        terminal::xterm_title(&term).as_deref(),
        fallback,
    ));
    let fallback = fallback.to_string();
    term.connect_termprop_changed(
        None,
        clone!(
            #[weak]
            page,
            move |term, prop| {
                if prop != terminal::XTERM_TITLE_TERMPROP {
                    return;
                }
                page.set_title(&pane::tools_tab_label(
                    terminal::xterm_title(term).as_deref(),
                    &fallback,
                ));
            }
        ),
    );
}

pub(crate) fn bind_tools_tab_exit(reload: &HistoryReload, page: &adw::TabPage) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    term.connect_child_exited(clone!(
        #[strong]
        reload,
        #[weak]
        page,
        move |_, _| {
            glib::idle_add_local_once(clone!(
                #[strong]
                reload,
                #[weak]
                page,
                move || {
                    if reload.tools_tabs.page_position(&page) < 0 {
                        return;
                    }
                    reload.tools_tabs.close_page(&page);
                }
            ));
        }
    ));
}

pub(crate) fn bind_tools_tab_session(reload: &HistoryReload, page: &adw::TabPage, serial: u32) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    term.connect_commit(clone!(
        #[strong]
        reload,
        move |_, text, _| {
            if !pane::tools_tab_is_session(!text.is_empty()) {
                return;
            }
            if !reload.tools_active.borrow_mut().insert(serial) {
                return;
            }
            sync_tools_session_switcher(&reload);
            sync_library_session_dots(&reload);
        }
    ));
}

pub(crate) fn bind_tools_tab_busy(reload: &HistoryReload, page: &adw::TabPage) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    term.connect_contents_changed(clone!(
        #[strong]
        reload,
        #[weak]
        page,
        move |_| {
            if let Some(id) = page.keyword() {
                if let Some(serial) = pane::tools_tab_id_serial(&id) {
                    reload
                        .tools_output_at
                        .borrow_mut()
                        .insert(serial, Instant::now());
                }
            }
            schedule_tools_busy_content(&reload);
        }
    ));
}

pub(crate) fn ensure_tools_terminal_tab(reload: &HistoryReload) {
    if pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32) {
        add_tools_terminal_tab(reload);
    }
}

pub(crate) fn close_all_tools_tabs(reload: &HistoryReload) {
    reload.tools_ignore_tabs.set(true);
    let view = &reload.tools_tabs;
    while view.n_pages() > 0 {
        view.close_page(&view.nth_page(0));
    }
    let park = &reload.tools_park;
    while park.n_pages() > 0 {
        park.close_page(&park.nth_page(0));
    }
    reload.tools_ignore_tabs.set(false);
    reload.tools_tab_serial.set(0);
    reload.tools_repo_last.borrow_mut().clear();
    reload.tools_active.borrow_mut().clear();
    reload.tools_shell_pid.borrow_mut().clear();
    reload.tools_busy.borrow_mut().clear();
    reload.tools_output_at.borrow_mut().clear();
    reload.tools_fg_sample.borrow_mut().clear();
    if let Some(id) = reload.tools_busy_tick.borrow_mut().take() {
        id.remove();
    }
    if let Some(id) = reload.tools_busy_content.borrow_mut().take() {
        id.remove();
    }
    sync_tools_session_switcher(reload);
    sync_close_tools_tab(reload);
    reload.tools_live_pty.set(pane::tools_live_pty_after_unload(
        reload.tools_live_pty.get(),
    ));
}

pub(crate) fn focus_is_tools_terminal(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        let classes = node.css_classes();
        let class_refs: Vec<&str> = classes.iter().map(|class| class.as_str()).collect();
        if pane::tools_terminal_owns_keys(node.css_name().as_str(), &class_refs) {
            return true;
        }
        current = node.parent();
    }
    false
}

pub(crate) fn focus_is_tools_widget(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        let classes = node.css_classes();
        let class_refs: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
        if pane::tools_input_owns_keys(node.css_name().as_str(), &class_refs) {
            return true;
        }
        current = node.parent();
    }
    false
}

pub(crate) fn grab_tools_terminal_focus(reload: &HistoryReload) {
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        return;
    }
    let Some(page) = reload.tools_tabs.selected_page() else {
        return;
    };
    let _ = page.child().grab_focus();
}

pub(crate) fn remember_tools_selected_tab(reload: &HistoryReload) {
    let Some(page) = reload.tools_tabs.selected_page() else {
        return;
    };
    let Some(id) = page.keyword() else {
        return;
    };
    let Some(serial) = pane::tools_tab_id_serial(&id) else {
        return;
    };
    let Some(repo) = pane::tools_tab_id_repo(&id) else {
        return;
    };
    reload
        .tools_repo_last
        .borrow_mut()
        .insert(repo.to_path_buf(), serial);
}

pub(crate) fn forget_tools_tab_serial(reload: &HistoryReload, serial: u32) {
    reload
        .tools_repo_last
        .borrow_mut()
        .retain(|_, v| *v != serial);
    reload.tools_active.borrow_mut().remove(&serial);
    reload.tools_shell_pid.borrow_mut().remove(&serial);
    reload.tools_busy.borrow_mut().remove(&serial);
    reload.tools_output_at.borrow_mut().remove(&serial);
    reload.tools_fg_sample.borrow_mut().remove(&serial);
}

pub(crate) fn collect_tools_session_repos(reload: &HistoryReload) -> Vec<PathBuf> {
    let active = reload.tools_active.borrow();
    let mut repos: Vec<PathBuf> = Vec::new();
    for view in [&reload.tools_tabs, &reload.tools_park] {
        for i in 0..view.n_pages() {
            let page = view.nth_page(i);
            let Some(id) = page.keyword() else {
                continue;
            };
            let Some(serial) = pane::tools_tab_id_serial(&id) else {
                continue;
            };
            if !active.contains(&serial) {
                continue;
            }
            let Some(repo) = pane::tools_tab_id_repo(&id) else {
                continue;
            };
            if !repos.iter().any(|path| path.as_path() == repo) {
                repos.push(repo.to_path_buf());
            }
        }
    }
    let mru = reload.tools_session_mru.borrow();
    repos.sort_by(|left, right| pane::tools_session_mru_cmp(left, right, &mru));
    repos
}

pub(crate) fn collect_tools_busy_repos(reload: &HistoryReload) -> Vec<PathBuf> {
    let busy = reload.tools_busy.borrow();
    let mut repos: Vec<PathBuf> = Vec::new();
    for view in [&reload.tools_tabs, &reload.tools_park] {
        for i in 0..view.n_pages() {
            let page = view.nth_page(i);
            let Some(id) = page.keyword() else {
                continue;
            };
            let Some(serial) = pane::tools_tab_id_serial(&id) else {
                continue;
            };
            if !busy.contains(&serial) {
                continue;
            }
            let Some(repo) = pane::tools_tab_id_repo(&id) else {
                continue;
            };
            if !repos.iter().any(|path| path.as_path() == repo) {
                repos.push(repo.to_path_buf());
            }
        }
    }
    repos.sort();
    repos
}

pub(crate) fn probe_tools_busy(reload: &HistoryReload) {
    let pids = reload.tools_shell_pid.borrow().clone();
    let output_at = reload.tools_output_at.borrow().clone();
    let now = Instant::now();
    let mut next = std::collections::HashSet::new();
    let mut samples = reload.tools_fg_sample.borrow_mut();
    for view in [&reload.tools_tabs, &reload.tools_park] {
        for i in 0..view.n_pages() {
            let page = view.nth_page(i);
            let Some(id) = page.keyword() else {
                continue;
            };
            let Some(serial) = pane::tools_tab_id_serial(&id) else {
                continue;
            };
            let Some(&pid) = pids.get(&serial) else {
                continue;
            };
            let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
                continue;
            };
            let Some(pty) = term.pty() else {
                continue;
            };
            let prev = samples.get(&serial).copied();
            let (busy, sample) = process::tab_command_is_busy(
                pid,
                pty.fd(),
                output_at.get(&serial).copied(),
                now,
                prev,
            );
            if let Some(sample) = sample {
                samples.insert(serial, sample);
            }
            if busy {
                next.insert(serial);
            }
        }
    }
    drop(samples);
    let prev_busy = reload.tools_busy.borrow().clone();
    let changed = prev_busy != next;
    *reload.tools_busy.borrow_mut() = next;
    if changed {
        sync_library_session_dots(reload);
        sync_tools_session_switcher(reload);
    } else {
        paint_tools_session_busy(reload);
    }
}

pub(crate) fn ensure_tools_busy_poll(reload: &HistoryReload) {
    if reload.tools_busy_tick.borrow().is_some() {
        return;
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local(
        std::time::Duration::from_millis(u64::from(process::TOOLS_BUSY_POLL_MS)),
        move || {
            if queued.tools_shell_pid.borrow().is_empty() {
                queued.tools_busy_tick.borrow_mut().take();
                return glib::ControlFlow::Break;
            }
            probe_tools_busy(&queued);
            glib::ControlFlow::Continue
        },
    );
    *reload.tools_busy_tick.borrow_mut() = Some(id);
}

pub(crate) fn schedule_tools_busy_content(reload: &HistoryReload) {
    if reload.tools_busy_content.borrow().is_some() {
        return;
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local(
        std::time::Duration::from_millis(u64::from(process::TOOLS_BUSY_CONTENT_MS)),
        move || {
            queued.tools_busy_content.borrow_mut().take();
            probe_tools_busy(&queued);
            glib::ControlFlow::Break
        },
    );
    *reload.tools_busy_content.borrow_mut() = Some(id);
}

pub(crate) fn paint_tools_session_busy(reload: &HistoryReload) {
    let on = !reload.tools_busy.borrow().is_empty();
    if on {
        reload.tools_sessions.add_css_class("tools-session-busy");
        reload
            .tools_sessions_menu
            .add_css_class("tools-session-busy");
    } else {
        reload.tools_sessions.remove_css_class("tools-session-busy");
        reload
            .tools_sessions_menu
            .remove_css_class("tools-session-busy");
    }
}

pub(crate) fn sync_tools_session_switcher(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    fill_tools_session_list(reload, &repos);
    let dropdown = pane::tools_session_shows_dropdown(repos.len() as u32);
    if dropdown {
        reload.tools_sessions_stack.set_visible_child_name("menu");
    } else {
        reload.tools_sessions_stack.set_visible_child_name("cycle");
    }
    let next = pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos);
    let on = dropdown || next.is_some();
    reload.cycle_tools_session.set_enabled(on);
    reload.tools_sessions.set_sensitive(next.is_some());
    reload.tools_sessions_menu.set_sensitive(on);
    paint_tools_session_busy(reload);
}

pub(crate) fn fill_tools_session_list(reload: &HistoryReload, repos: &[PathBuf]) {
    let list = &reload.tools_sessions_list;
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    let current = reload.opened_repo.borrow();
    let busy = collect_tools_busy_repos(reload);
    for repo in repos {
        let row = gtk::ListBoxRow::new();
        let icon = library_prefix_icon(gtk::Image::from_icon_name(APP_ICON_SYMBOLIC));
        let halo = library_session_halo(&icon);
        let running = busy.iter().any(|path| path == repo);
        paint_library_session(&icon, true, running);
        let label = gtk::Label::builder()
            .label(recents::basename_label(repo))
            .xalign(0.0)
            .hexpand(true)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .build();
        let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        box_.set_margin_start(10);
        box_.set_margin_end(10);
        box_.set_margin_top(6);
        box_.set_margin_bottom(6);
        box_.set_overflow(gtk::Overflow::Visible);
        box_.append(&halo);
        box_.append(&label);
        row.set_child(Some(&box_));
        list.append(&row);
        if current.as_deref() == Some(repo.as_path()) {
            list.select_row(Some(&row));
        }
    }
}

pub(crate) fn switch_tools_session(reload: &HistoryReload, path: &Path) {
    load_history(path, reload);
    if reload.opened_repo.borrow().as_deref() != Some(path) {
        return;
    }
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    reload.editor.reapply_markdown_view();
}

fn tools_session_list_len(list: &gtk::ListBox) -> usize {
    let mut n = 0;
    while list.row_at_index(n as i32).is_some() {
        n += 1;
    }
    n
}

fn select_tools_session_row(list: &gtk::ListBox, index: usize) {
    let Some(row) = list.row_at_index(index as i32) else {
        return;
    };
    list.select_row(Some(&row));
    let _ = row.grab_focus();
}

pub(crate) fn start_tools_session_hold(reload: &HistoryReload) {
    sync_tools_session_switcher(reload);
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    let list = &reload.tools_sessions_list;
    let n = tools_session_list_len(list);
    if n == 0 {
        return;
    }
    let current = list.selected_row().map(|row| row.index() as usize);
    let index = pane::tools_session_hold_start(current, n);
    reload.tools_session_hold.set(true);
    reload.cycle_tools_session.set_enabled(false);
    reload.tools_sessions_menu.popup();
    select_tools_session_row(list, index);
}

pub(crate) fn advance_tools_session_hold(reload: &HistoryReload) {
    let list = &reload.tools_sessions_list;
    let n = tools_session_list_len(list);
    if n == 0 {
        return;
    }
    let selected = list
        .selected_row()
        .map(|row| row.index() as usize)
        .unwrap_or(0);
    select_tools_session_row(list, pane::tools_session_hold_advance(selected, n));
}

fn finish_tools_session_hold(reload: &HistoryReload) {
    reload.tools_session_hold.set(false);
    let repos = collect_tools_session_repos(reload);
    let next = pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos);
    let dropdown = pane::tools_session_shows_dropdown(repos.len() as u32);
    reload
        .cycle_tools_session
        .set_enabled(dropdown || next.is_some());
}

pub(crate) fn commit_tools_session_hold(reload: &HistoryReload) {
    if !reload.tools_session_hold.get() {
        return;
    }
    let list = &reload.tools_sessions_list;
    let Some(row) = list.selected_row() else {
        finish_tools_session_hold(reload);
        reload.tools_sessions_menu.popdown();
        return;
    };
    let index = row.index();
    if index < 0 {
        finish_tools_session_hold(reload);
        reload.tools_sessions_menu.popdown();
        return;
    }
    let repos = collect_tools_session_repos(reload);
    let Some(path) = repos.get(index as usize).cloned() else {
        finish_tools_session_hold(reload);
        reload.tools_sessions_menu.popdown();
        return;
    };
    finish_tools_session_hold(reload);
    reload.tools_sessions_menu.popdown();
    switch_tools_session(reload, &path);
}

pub(crate) fn cancel_tools_session_hold(reload: &HistoryReload) {
    if !reload.tools_session_hold.get() {
        return;
    }
    finish_tools_session_hold(reload);
}

fn tools_session_hold_ctrl_released(key: gtk::gdk::Key) -> bool {
    key.name()
        .is_some_and(|name| pane::tools_session_hold_is_ctrl(name.as_str()))
}

fn tools_session_hold_equal_pressed(key: gtk::gdk::Key) -> bool {
    key.name()
        .is_some_and(|name| pane::tools_session_hold_is_equal(name.as_str()))
}

pub(crate) fn wire_tools_session_hold(reload: &HistoryReload, window: &adw::ApplicationWindow) {
    let attach = |widget: &gtk::Widget| {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        keys.connect_key_pressed(clone!(
            #[strong]
            reload,
            move |_, key, _, _| {
                if reload.tools_session_hold.get() && tools_session_hold_equal_pressed(key) {
                    advance_tools_session_hold(&reload);
                    glib::Propagation::Stop
                } else {
                    glib::Propagation::Proceed
                }
            }
        ));
        keys.connect_key_released(clone!(
            #[strong]
            reload,
            move |_, key, _, _| {
                if tools_session_hold_ctrl_released(key) {
                    commit_tools_session_hold(&reload);
                }
            }
        ));
        widget.add_controller(keys);
    };
    attach(window.upcast_ref());
    attach(reload.tools_sessions_list.upcast_ref());
    if let Some(pop) = reload.tools_sessions_menu.popover() {
        pop.connect_closed(clone!(
            #[strong]
            reload,
            move |_| cancel_tools_session_hold(&reload)
        ));
        attach(pop.upcast_ref());
    }
}

pub(crate) fn activate_cycle_tools_session(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    if reload.tools_session_hold.get() {
        advance_tools_session_hold(reload);
        return;
    }
    let kind = pane::tools_session_activate(reload.opened_repo.borrow().as_deref(), &repos);
    match kind {
        pane::ToolsSessionActivate::None => {}
        pane::ToolsSessionActivate::Dropdown => start_tools_session_hold(reload),
        pane::ToolsSessionActivate::Cycle => {
            let next = {
                let current = reload.opened_repo.borrow();
                pane::tools_next_session_repo(current.as_deref(), &repos).map(Path::to_path_buf)
            };
            let Some(next) = next else {
                return;
            };
            switch_tools_session(reload, &next);
        }
    }
}

pub(crate) fn tools_tab_serials(view: &adw::TabView) -> Vec<u32> {
    (0..view.n_pages())
        .filter_map(|i| {
            pane::tools_tab_id_serial(view.nth_page(i).keyword().as_deref().unwrap_or(""))
        })
        .collect()
}

pub(crate) fn tools_tab_count_for_repo(view: &adw::TabView, repo: &Path) -> u32 {
    (0..view.n_pages())
        .filter(|&i| {
            pane::tools_tab_id_repo(view.nth_page(i).keyword().as_deref().unwrap_or(""))
                == Some(repo)
        })
        .count() as u32
}

pub(crate) fn park_visible_tools_tabs(reload: &HistoryReload) {
    let from = &reload.tools_tabs;
    let to = &reload.tools_park;
    while from.n_pages() > 0 {
        let page = from.nth_page(0);
        from.transfer_page(
            &page,
            to,
            pane::tools_tab_transfer_append_at(to.n_pages() as u32),
        );
    }
}

pub(crate) fn restore_parked_tools_tabs(reload: &HistoryReload, repo: &Path) {
    let from = &reload.tools_park;
    let to = &reload.tools_tabs;
    let mut i = 0;
    while i < from.n_pages() {
        let page = from.nth_page(i);
        if pane::tools_tab_id_repo(page.keyword().as_deref().unwrap_or("")) == Some(repo) {
            from.transfer_page(
                &page,
                to,
                pane::tools_tab_transfer_append_at(to.n_pages() as u32),
            );
        } else {
            i += 1;
        }
    }
}

pub(crate) fn select_tools_tab_serial(reload: &HistoryReload, serial: u32) {
    for i in 0..reload.tools_tabs.n_pages() {
        let page = reload.tools_tabs.nth_page(i);
        if pane::tools_tab_id_serial(page.keyword().as_deref().unwrap_or("")) == Some(serial) {
            reload.tools_tabs.set_selected_page(&page);
            return;
        }
    }
}

fn widget_is_in(widget: &gtk::Widget, root: &impl gtk::glib::object::IsA<gtk::Widget>) -> bool {
    let root = root.as_ref();
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if node == *root {
            return true;
        }
        current = node.parent();
    }
    false
}

/// Tools took the keyboard during the repository change. Put it back on the open file.
fn restore_keyboard_outside_tools(reload: &HistoryReload) {
    let Some(window) = overlay_window(&reload.overlay) else {
        return;
    };
    let focused = gtk::prelude::RootExt::focus(&window);
    if focused
        .as_ref()
        .is_some_and(|widget| !focus_is_tools_widget(widget))
    {
        return;
    }
    if !reload.editor.focus_open_document() {
        focus_files_tree(reload);
    }
}

pub(crate) fn sync_tools_tabs_on_repo_change(
    reload: &HistoryReload,
    previous: Option<&Path>,
    next: &Path,
) {
    if previous == Some(next) {
        return;
    }
    let focused =
        overlay_window(&reload.overlay).and_then(|window| gtk::prelude::RootExt::focus(&window));
    let tools_had_keys = focused.as_ref().is_some_and(focus_is_tools_widget);
    let files_had_keys = focused
        .as_ref()
        .is_some_and(|widget| widget_is_in(widget, &reload.changes.files));
    reload.tools_ignore_tabs.set(true);
    remember_tools_selected_tab(reload);
    park_visible_tools_tabs(reload);
    restore_parked_tools_tabs(reload, next);
    let live = tools_tab_serials(&reload.tools_tabs);
    let last = reload.tools_repo_last.borrow().get(next).copied();
    if let Some(id) = pane::tools_tab_to_restore(last, &live) {
        select_tools_tab_serial(reload, id);
        reload.tools_ignore_tabs.set(false);
        if tools_had_keys {
            grab_tools_terminal_focus(reload);
        } else if files_had_keys {
            focus_files_tree(reload);
        } else {
            restore_keyboard_outside_tools(reload);
        }
        return;
    }
    let previous_has_tabs =
        previous.is_some_and(|repo| tools_tab_count_for_repo(&reload.tools_park, repo) > 0);
    let create = pane::tools_should_create_tab_on_repo_switch(
        previous,
        next,
        previous_has_tabs,
        !live.is_empty(),
    );
    reload.tools_ignore_tabs.set(false);
    if create {
        add_tools_terminal_tab_in(reload, tools_had_keys, None);
    }
    if tools_had_keys {
        grab_tools_terminal_focus(reload);
    } else if files_had_keys {
        focus_files_tree(reload);
    } else {
        restore_keyboard_outside_tools(reload);
    }
    sync_tools_session_switcher(reload);
}
