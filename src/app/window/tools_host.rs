//! tools host helpers for the window shell.

use std::path::{Path, PathBuf};
use std::sync::Once;
use std::time::{Duration, Instant};

use adw::prelude::*;
use gtk::gio;
use gtk::gio::prelude::ApplicationExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    ButtonExt, Cast, EventControllerExt, GtkWindowExt, MediaStreamExt, ObjectExt, WidgetExt,
};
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
    if pane::tools_slide_at_rest(reload.preview.slide_progress.get()) {
        sync_tools_wide_room(reload);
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

pub(crate) fn sync_tools_wide_room(reload: &HistoryReload) {
    bind_editor_host_slide(reload);
    let total = reload.tools_split.width();
    if total <= 0 {
        return;
    }
    let clamp_px = reload.tools_clamp_px.get();
    let was_wide = reload.tools_wide_room.get();
    let wide = pane::tools_wide_room(total, clamp_px, was_wide);
    let pair = tools_pair_open(reload);
    let deployed = pane::tools_deployed_width(total, clamp_px, wide, pair);
    reload.preview.set_editor_pair_thirds(pair);
    reload.tools_deployed_width.set(deployed);
    reload.preview.set_wide_column(wide, clamp_px);
    reload.editor.set_tools_wide(wide, clamp_px);
    if wide != was_wide {
        reload.tools_wide_room.set(wide);
    }
    sync_compare_collapse(reload);
}

/// Drop or restore a two-file compare when the file area is under three columns.
/// Cheap and idempotent: the Temporary tick calls this every frame.
/// Off the Files tab the parked pair stays put until Files is showing again.
pub(crate) fn sync_compare_collapse(reload: &HistoryReload) {
    if reload.changes.tab.get() != crate::workdir::RepoTab::Repository {
        return;
    }
    let parked = reload.compare_collapsed.borrow().is_some();
    let tools_open = pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let wide = reload.tools_wide_room.get();
    if tools_open
        && !parked
        && reload.editor.compare_showing()
        && pane::tools_compare_collapses(wide)
    {
        park_open_compare(reload);
        return;
    }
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
    if pane::tools_slide_at_rest(progress) {
        sync_tools_wide_room(reload);
    }
    let deployed = if reload.tools_deployed_width.get() > 0 {
        reload.tools_deployed_width.get()
    } else {
        pane::tools_deployed_width(
            total,
            reload.tools_clamp_px.get(),
            reload.tools_wide_room.get(),
            tools_pair_open(reload),
        )
    };
    let sig = pane::tools_extent_sig(mode, total, deployed, progress);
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
    let expected = pane::tools_tab_count_after_new(reload.tools_tabs.n_pages() as u32);
    let serial = pane::tools_next_tab_serial(reload.tools_tab_serial.get());
    reload.tools_tab_serial.set(serial);
    let title = pane::tools_tab_title(serial);
    let repo = reload.opened_repo.borrow().clone();
    let child = terminal::tools_tab_child(
        repo.as_deref(),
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
    reload.tools_tabs.set_selected_page(&page);
    ensure_tools_busy_poll(reload);
    debug_assert_eq!(reload.tools_tabs.n_pages() as u32, expected);
    sync_close_tools_tab(reload);
    grab_tools_terminal_focus(reload);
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
    reload.tools_busy_since.borrow_mut().clear();
    reload.tools_busy_cmd.borrow_mut().clear();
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
    reload.tools_busy_since.borrow_mut().remove(&serial);
    reload.tools_busy_cmd.borrow_mut().remove(&serial);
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
    let mut since = reload.tools_busy_since.borrow_mut();
    for serial in &next {
        if since.contains_key(serial) {
            continue;
        }
        since.insert(*serial, now);
        let label = pids
            .get(serial)
            .and_then(|pid| process::fg_command_label(*pid));
        if let Some(label) = label {
            reload.tools_busy_cmd.borrow_mut().insert(*serial, label);
        }
    }
    let mut completed = Vec::new();
    for serial in prev_busy.difference(&next) {
        let live = pids.contains_key(serial);
        let busy_ms = since
            .remove(serial)
            .map(|start| now.saturating_duration_since(start).as_millis())
            .unwrap_or(0);
        if process::should_notify_task_complete(true, false, live, busy_ms) {
            completed.push((*serial, busy_ms));
        }
    }
    drop(since);
    let changed = prev_busy != next;
    *reload.tools_busy.borrow_mut() = next;
    if changed {
        sync_library_session_dots(reload);
        sync_tools_session_switcher(reload);
    } else {
        paint_tools_session_busy(reload);
    }
    if !completed.is_empty() {
        notify_tools_tasks_complete(reload, &completed);
    }
}

fn tools_serial_repo(reload: &HistoryReload, serial: u32) -> Option<PathBuf> {
    for view in [&reload.tools_tabs, &reload.tools_park] {
        for i in 0..view.n_pages() {
            let page = view.nth_page(i);
            let Some(id) = page.keyword() else {
                continue;
            };
            if pane::tools_tab_id_serial(&id) != Some(serial) {
                continue;
            }
            return pane::tools_tab_id_repo(&id).map(Path::to_path_buf);
        }
    }
    None
}

fn tools_serial_repo_label(reload: &HistoryReload, serial: u32) -> String {
    tools_serial_repo(reload, serial)
        .as_deref()
        .map(recents::basename_label)
        .unwrap_or_default()
}

pub(crate) fn mark_tools_task_viewed(reload: &HistoryReload, path: &Path) {
    {
        let mut queue = reload.island_queue.borrow_mut();
        queue.retain(|notice| match notice {
            super::session::IslandQueued::Task(task) => !same_repo(task.repo.as_path(), path),
            super::session::IslandQueued::Message(_) => true,
        });
    }
    sync_island_count(reload);
    if reload.tools_unseen_complete.borrow_mut().remove(path) {
        sync_path_done_dot(reload);
        sync_library_session_dots(reload);
        sync_tools_session_switcher(reload);
    }
}

fn same_repo(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (left.canonicalize(), right.canonicalize()) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

/// The badge follows the queue while the notice is up.
fn sync_island_count(reload: &HistoryReload) {
    if !super::picker::island_notice_visible(reload) {
        return;
    }
    let latest = {
        let queue = reload.island_queue.borrow();
        queue.last().cloned()
    };
    let Some(latest) = latest else {
        reload.island_badge.set_visible(false);
        return;
    };
    paint_queued(reload, &latest);
    let width = reload
        .path_button
        .width_request()
        .max(super::picker::PATH_BUTTON_WIDTH_PX);
    fit_island_line(reload, width);
}

pub(crate) fn record_unseen_complete(reload: &HistoryReload, path: &Path) {
    if !process::unseen_complete_should_record(reload.opened_repo.borrow().as_deref(), path) {
        return;
    }
    reload
        .tools_unseen_complete
        .borrow_mut()
        .insert(path.to_path_buf());
    sync_path_done_dot(reload);
    sync_library_session_dots(reload);
}

pub(crate) fn notify_tools_tasks_complete(reload: &HistoryReload, done: &[(u32, u128)]) {
    let mut play_sound = false;
    let send_os = settings::os_notifications(reload.settings.as_ref());
    let notices = island_notices_for(reload, done);
    announce_task_complete(reload, &notices);
    for &(serial, _) in done {
        let (title, body) = process::task_complete_notice(&tools_serial_repo_label(reload, serial));
        if send_os {
            if let Some(app) = reload
                .overlay
                .root()
                .and_then(|root| root.downcast::<gtk::Window>().ok())
                .and_then(|win| win.application())
            {
                let notice = gio::Notification::new(title);
                notice.set_body(Some(&body));
                notice.set_icon(&gio::ThemedIcon::new(APP_ICON_SYMBOLIC));
                app.send_notification(Some(&format!("tools-task-{serial}")), &notice);
            }
        }
        play_sound = true;
    }
    if play_sound {
        play_task_complete_sound(reload);
    }
}

fn island_notices_for(
    reload: &HistoryReload,
    done: &[(u32, u128)],
) -> Vec<super::session::IslandNotice> {
    let mut notices = Vec::new();
    for &(serial, busy_ms) in done {
        let Some(repo) = tools_serial_repo(reload, serial) else {
            continue;
        };
        record_unseen_complete(reload, &repo);
        let command = reload
            .tools_busy_cmd
            .borrow_mut()
            .remove(&serial)
            .unwrap_or_default();
        notices.push(super::session::IslandNotice {
            repo,
            serial,
            command,
            duration_ms: busy_ms,
        });
    }
    notices
}

const ISLAND_MAX_PX: i32 = 480;

/// One notice line. Longer text stays on the tooltip.
pub(crate) const NOTICE_LINE_CHARS: usize = 80;

/// First line, collapsed whitespace, at most [`NOTICE_LINE_CHARS`] characters.
#[must_use]
pub(crate) fn concise_notice(text: &str) -> String {
    let one_line = text.split(['\n', '\r']).next().unwrap_or("");
    let flat = one_line.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut chars = flat.chars();
    let head: String = chars.by_ref().take(NOTICE_LINE_CHARS).collect();
    if chars.next().is_some() {
        format!("{head}…")
    } else {
        head
    }
}

const ISLAND_CARD_DELAY_MS: u64 = 150;
const ISLAND_TASK_SECS: u32 = 4;
const ISLAND_CARD_RECT: &str = "gm-island-card-rect";

impl HistoryReload {
    /// Show a main-window toast on the repository button.
    pub(crate) fn post_toast(&self, toast: adw::Toast) {
        let title = toast.title().unwrap_or_default();
        if title.is_empty() {
            return;
        }
        let queued = self.clone();
        toast.connect_dismissed(move |toast| on_message_dismissed(&queued, toast));
        self.island_toast_sink.add_toast(toast.clone());
        self.island_queue
            .borrow_mut()
            .push(super::session::IslandQueued::Message(
                super::session::MessageNotice { toast },
            ));
        show_island_latest(self);
    }
}

pub(crate) fn announce_task_complete(
    reload: &HistoryReload,
    notices: &[super::session::IslandNotice],
) {
    if notices.is_empty() {
        return;
    }
    {
        let mut queue = reload.island_queue.borrow_mut();
        for notice in notices {
            let seen = queue.iter().any(|queued| match queued {
                super::session::IslandQueued::Task(task) => task.serial == notice.serial,
                super::session::IslandQueued::Message(_) => false,
            });
            if !seen {
                queue.push(super::session::IslandQueued::Task(notice.clone()));
            }
        }
    }
    show_island_latest(reload);
}

pub(crate) fn island_escape(reload: &HistoryReload) {
    if latest_is_message(reload) {
        dismiss_top_message(reload);
        return;
    }
    collapse_island(reload);
}

pub(crate) fn island_take_activate(reload: &HistoryReload, button: &gtk::ToggleButton) -> bool {
    if reload.island_guard.get() {
        return true;
    }
    if !super::picker::island_notice_visible(reload) {
        return false;
    }
    reload.island_guard.set(true);
    button.set_active(false);
    reload.island_guard.set(false);
    if latest_is_message(reload) {
        dismiss_top_message(reload);
        return true;
    }
    let queue = reload.island_queue.borrow().clone();
    let latest = queue.last().and_then(|notice| match notice {
        super::session::IslandQueued::Task(task) => Some(task.repo.clone()),
        super::session::IslandQueued::Message(_) => None,
    });
    let switched = match latest {
        None => true,
        Some(path) => {
            let open = reload.opened_repo.borrow().clone();
            let already = open.as_deref().is_some_and(|have| same_repo(have, &path));
            if !already {
                super::repo_watch::load_history(&path, reload);
            }
            reload
                .opened_repo
                .borrow()
                .as_deref()
                .is_some_and(|have| same_repo(have, &path))
        }
    };
    // A cancelled leave keeps the queue and leaves those tasks unviewed.
    if switched {
        for notice in &queue {
            if let super::session::IslandQueued::Task(task) = notice {
                mark_tools_task_viewed(reload, &task.repo);
            }
        }
        reload.island_queue.borrow_mut().clear();
    }
    collapse_island(reload);
    true
}

/// Collapse at once, with no crossfade, so Ctrl+O can place the list.
pub(crate) fn island_collapse_now(reload: &HistoryReload) {
    close_island_card(reload);
    drop_open_island_notices(reload);
    cancel_island_timer(reload);
    reload
        .island_anim_gen
        .set(reload.island_anim_gen.get().wrapping_add(1));
    if let Some(anim) = reload.island_anim.borrow_mut().take() {
        anim.pause();
    }
    let stack = &reload.island_stack;
    let fade = stack.transition_type();
    stack.set_transition_type(gtk::StackTransitionType::None);
    stack.set_visible_child_name("path");
    super::picker::sync_header_island(reload);
    stack.set_transition_type(fade);
    reload
        .path_button
        .set_width_request(super::picker::PATH_BUTTON_WIDTH_PX);
    restore_repository_label(reload);
    super::picker::update_path_button(reload);
}

fn collapse_island(reload: &HistoryReload) {
    close_island_card(reload);
    drop_open_island_notices(reload);
    cancel_island_timer(reload);
    reload.island_stack.set_visible_child_name("path");
    super::picker::sync_header_island(reload);
    restore_repository_label(reload);
    super::picker::update_path_button(reload);
    play_island_width(reload, super::picker::PATH_BUTTON_WIDTH_PX, false);
}

fn drop_open_island_notices(reload: &HistoryReload) {
    let open = reload.opened_repo.borrow().clone();
    reload
        .island_queue
        .borrow_mut()
        .retain(|notice| match notice {
            super::session::IslandQueued::Task(task) => {
                open.as_deref() != Some(task.repo.as_path())
            }
            super::session::IslandQueued::Message(_) => true,
        });
}

fn cancel_island_timer(reload: &HistoryReload) {
    if let Some(id) = reload.island_collapse.borrow_mut().take() {
        id.remove();
    }
}

fn restore_repository_label(reload: &HistoryReload) {
    reload
        .path_button
        .update_property(&[gtk::accessible::Property::Label("Repository")]);
}

fn paint_island(reload: &HistoryReload, notice: &super::session::IslandNotice) {
    let repo = crate::recents::basename_label(&notice.repo);
    let duration = process::task_duration_label(notice.duration_ms);
    let command = concise_notice(&notice.command);
    reload.island_repo.set_label(&repo);
    reload.island_command.set_label(&command);
    reload.island_duration.set_label(&duration);
    paint_island_badge(reload, true);
    let line = format!("{repo} · {} · {duration}", notice.command);
    let spoken = format!("Task complete: {repo}, {}, {duration}", notice.command);
    reload.path_button.set_tooltip_text(Some(&line));
    reload
        .path_button
        .update_property(&[gtk::accessible::Property::Label(&spoken)]);
    reload
        .path_button
        .announce(&spoken, gtk::AccessibleAnnouncementPriority::Medium);
}

fn paint_island_badge(reload: &HistoryReload, task: bool) {
    let extra = reload.island_queue.borrow().len().saturating_sub(1);
    if extra == 0 {
        reload.island_badge.set_visible(false);
        return;
    }
    let mark = format!("+{extra}");
    let access = if task {
        format!("{extra} more finished tasks")
    } else {
        format!("{extra} more notices")
    };
    reload.island_badge.set_label(&mark);
    reload.island_badge.set_visible(true);
    reload
        .island_badge
        .update_property(&[gtk::accessible::Property::Label(&access)]);
}

fn island_target_width(reload: &HistoryReload) -> i32 {
    reload.island_command.set_max_width_chars(-1);
    let natural = row_natural_width(&reload.island_row);
    natural.clamp(super::picker::PATH_BUTTON_WIDTH_PX, ISLAND_MAX_PX)
}

fn row_natural_width(row: &gtk::Box) -> i32 {
    row.measure(gtk::Orientation::Horizontal, -1).1
}

/// One font-metric estimate. Not a per-character layout search.
fn fit_island_command(command: &gtk::Label, button_px: i32) {
    let chars = super::picker::path_label_max_width_chars(command, button_px.max(1));
    command.set_max_width_chars(chars.max(1));
}

fn play_island_width(reload: &HistoryReload, to: i32, arm_timer: bool) {
    let gen = reload.island_anim_gen.get().wrapping_add(1);
    reload.island_anim_gen.set(gen);
    if let Some(anim) = reload.island_anim.borrow_mut().take() {
        anim.pause();
    }
    cancel_island_timer(reload);
    let width = reload.path_button.width_request();
    let from = if width < super::picker::PATH_BUTTON_WIDTH_PX {
        super::picker::PATH_BUTTON_WIDTH_PX
    } else {
        width
    };
    if from == to {
        reload.path_button.set_width_request(to);
        fit_island_line(reload, to);
        if arm_timer {
            // The frame clock may never tick, so the timer cannot wait for done.
            arm_island_collapse(reload, gen);
        }
        return;
    }
    fit_island_line(reload, to);
    let button = reload.path_button.clone();
    let fitting = reload.clone();
    let target = adw::CallbackAnimationTarget::new(move |value| {
        button.set_width_request(value.round() as i32);
        if fitting.island_card.is_visible() {
            place_island_card(&fitting, fitting.island_card.height().max(1));
        }
    });
    let anim = adw::TimedAnimation::new(
        &reload.path_button,
        f64::from(from),
        f64::from(to),
        super::picker::PICKER_ANIM_MS,
        target,
    );
    anim.set_easing(adw::Easing::EaseOutCubic);
    let queued = reload.clone();
    anim.connect_done(move |_| {
        if queued.island_anim_gen.get() != gen {
            return;
        }
        queued.island_anim.borrow_mut().take();
    });
    *reload.island_anim.borrow_mut() = Some(anim.clone());
    anim.play();
    if arm_timer {
        // Arm at announce. done only clears the animation.
        arm_island_collapse(reload, gen);
    }
}

fn fit_island_line(reload: &HistoryReload, width: i32) {
    if reload.island_message.is_visible() {
        fit_island_command(&reload.island_message, width);
        return;
    }
    fit_island_command(&reload.island_command, width);
}

fn arm_island_collapse(reload: &HistoryReload, gen: u32) {
    cancel_island_timer(reload);
    let secs = reload.island_timeout_secs.get();
    if secs == 0 {
        return;
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(Duration::from_secs(u64::from(secs)), move || {
        let _finished = queued.island_collapse.borrow_mut().take();
        if queued.island_anim_gen.get() != gen {
            return;
        }
        expire_island(&queued);
    });
    *reload.island_collapse.borrow_mut() = Some(id);
}

pub(crate) fn show_queued_island(reload: &HistoryReload) {
    show_island_latest(reload);
}

fn show_island_latest(reload: &HistoryReload) {
    if reload.picker_open.get() {
        close_island_card(reload);
        return;
    }
    let latest = {
        let queue = reload.island_queue.borrow();
        queue.last().cloned()
    };
    let Some(latest) = latest else {
        collapse_island(reload);
        return;
    };
    paint_queued(reload, &latest);
    reload.island_stack.set_visible_child_name("notice");
    super::picker::sync_header_island(reload);
    super::picker::sync_path_button_hint(reload);
    let target = island_target_width(reload);
    reload.island_target_w.set(target);
    play_island_width(reload, target, true);
    if island_card_wanted(reload) {
        pause_island_collapse(reload);
        if reload.island_card.is_visible() {
            open_island_card(reload);
        }
    } else {
        close_island_card(reload);
    }
}

fn paint_queued(reload: &HistoryReload, item: &super::session::IslandQueued) {
    match item {
        super::session::IslandQueued::Task(notice) => {
            set_task_labels_visible(reload, true);
            reload.island_message.set_visible(false);
            paint_island(reload, notice);
            reload.island_timeout_secs.set(ISLAND_TASK_SECS);
        }
        super::session::IslandQueued::Message(message) => {
            set_task_labels_visible(reload, false);
            let title = message.toast.title().unwrap_or_default();
            let shown = concise_notice(&title);
            reload.island_message.set_label(&shown);
            reload.island_message.set_visible(true);
            paint_island_badge(reload, false);
            reload.path_button.set_tooltip_text(Some(title.as_str()));
            reload
                .path_button
                .update_property(&[gtk::accessible::Property::Label(shown.as_str())]);
            reload
                .path_button
                .announce(&shown, gtk::AccessibleAnnouncementPriority::Medium);
            reload.island_timeout_secs.set(message.toast.timeout());
        }
    }
}

fn set_task_labels_visible(reload: &HistoryReload, visible: bool) {
    reload.island_repo.set_visible(visible);
    reload.island_sep_a.set_visible(visible);
    reload.island_command.set_visible(visible);
    reload.island_sep_b.set_visible(visible);
    reload.island_duration.set_visible(visible);
}

fn latest_is_message(reload: &HistoryReload) -> bool {
    let queue = reload.island_queue.borrow();
    matches!(queue.last(), Some(super::session::IslandQueued::Message(_)))
}

fn dismiss_top_message(reload: &HistoryReload) {
    let toast = {
        let mut queue = reload.island_queue.borrow_mut();
        let is_message = matches!(queue.last(), Some(super::session::IslandQueued::Message(_)));
        if !is_message {
            None
        } else {
            match queue.pop() {
                Some(super::session::IslandQueued::Message(message)) => Some(message.toast),
                _ => None,
            }
        }
    };
    if let Some(toast) = toast {
        toast.dismiss();
        show_island_latest(reload);
    }
}

fn on_message_dismissed(reload: &HistoryReload, toast: &adw::Toast) {
    let removed = {
        let mut queue = reload.island_queue.borrow_mut();
        let before = queue.len();
        queue.retain(|item| match item {
            super::session::IslandQueued::Message(message) => &message.toast != toast,
            super::session::IslandQueued::Task(_) => true,
        });
        before != queue.len()
    };
    if removed {
        show_island_latest(reload);
    }
}

fn expire_island(reload: &HistoryReload) {
    let toast = {
        let queue = reload.island_queue.borrow();
        match queue.last() {
            Some(super::session::IslandQueued::Message(message)) => Some(message.toast.clone()),
            _ => None,
        }
    };
    if let Some(toast) = toast {
        toast.dismiss();
        return;
    }
    collapse_island(reload);
}

fn pause_island_collapse(reload: &HistoryReload) {
    cancel_island_timer(reload);
}

fn island_card_wanted(reload: &HistoryReload) -> bool {
    if reload.picker_open.get() || !super::picker::island_notice_visible(reload) {
        return false;
    }
    if !island_line_needs_card(reload) {
        return false;
    }
    reload.island_over_button.get()
        || reload.island_over_card.get()
        || reload.island_focus_button.get()
        || reload.island_focus_card.get()
}

/// The height card is only for an action that is not on the one-line button.
pub(crate) fn island_line_needs_card(reload: &HistoryReload) -> bool {
    let queue = reload.island_queue.borrow();
    match queue.last() {
        Some(super::session::IslandQueued::Message(message)) => {
            message
                .toast
                .button_label()
                .is_some_and(|label| !label.is_empty())
                || message.toast.custom_title().is_some()
        }
        Some(super::session::IslandQueued::Task(_)) | None => false,
    }
}

pub(crate) fn schedule_island_card(reload: &HistoryReload) {
    if reload.island_card_interest.borrow().is_some() {
        return;
    }
    let queued = reload.clone();
    let id = glib::idle_add_local_once(move || {
        let _id = queued.island_card_interest.borrow_mut().take();
        apply_island_card_interest(&queued);
    });
    *reload.island_card_interest.borrow_mut() = Some(id);
}

fn apply_island_card_interest(reload: &HistoryReload) {
    if island_card_wanted(reload) {
        pause_island_collapse(reload);
        if reload.island_card.is_visible() || reload.island_card_delay.borrow().is_some() {
            return;
        }
        let queued = reload.clone();
        let id =
            glib::timeout_add_local_once(Duration::from_millis(ISLAND_CARD_DELAY_MS), move || {
                let _id = queued.island_card_delay.borrow_mut().take();
                if island_card_wanted(&queued) {
                    open_island_card(&queued);
                }
            });
        *reload.island_card_delay.borrow_mut() = Some(id);
        return;
    }
    close_island_card(reload);
    if super::picker::island_notice_visible(reload) && !reload.picker_open.get() {
        let gen = reload.island_anim_gen.get();
        arm_island_collapse(reload, gen);
    }
}

fn open_island_card(reload: &HistoryReload) {
    if !super::picker::island_notice_visible(reload) || reload.picker_open.get() {
        return;
    }
    let cover_button = reload.island_over_button.get();
    fill_island_card(reload);
    let button_h = reload.path_button.height().max(1);
    let target = island_card_target_height(reload).max(button_h);
    reload.island_card.set_visible(true);
    reload.island_card.set_can_target(true);
    if cover_button {
        reload.island_over_card.set(true);
    }
    reload
        .island_card_ring
        .set_opacity(reload.path_hint.opacity());
    play_island_card_height(reload, button_h, target);
}

fn fill_island_card(reload: &HistoryReload) {
    let latest = {
        let queue = reload.island_queue.borrow();
        queue.last().cloned()
    };
    let Some(latest) = latest else {
        return;
    };
    clear_island_card_custom(reload);
    match latest {
        super::session::IslandQueued::Task(notice) => {
            let repo = crate::recents::basename_label(&notice.repo);
            let duration = process::task_duration_label(notice.duration_ms);
            let line = format!("{repo} · {} · {duration}", concise_notice(&notice.command));
            reload.island_card_label.set_label(&line);
            reload.island_card_action.set_visible(false);
        }
        super::session::IslandQueued::Message(message) => {
            let title = concise_notice(&message.toast.title().unwrap_or_default());
            reload.island_card_label.set_label(&title);
            let action = message.toast.button_label().unwrap_or_default();
            if action.is_empty() {
                reload.island_card_action.set_visible(false);
            } else {
                reload.island_card_action.set_label(&action);
                reload.island_card_action.set_visible(true);
            }
            if let Some(custom) = message.toast.custom_title() {
                reload.island_card_custom.append(&custom);
                reload.island_card_custom.set_visible(true);
            }
        }
    }
}

fn clear_island_card_custom(reload: &HistoryReload) {
    while let Some(child) = reload.island_card_custom.first_child() {
        reload.island_card_custom.remove(&child);
    }
    reload.island_card_custom.set_visible(false);
}

fn island_card_target_height(reload: &HistoryReload) -> i32 {
    let width = reload
        .island_target_w
        .get()
        .clamp(super::picker::PATH_BUTTON_WIDTH_PX, ISLAND_MAX_PX);
    let text_w = (width - 24).max(1);
    let label = &reload.island_card_label;
    label.set_width_request(text_w);
    label.set_max_width_chars(-1);
    label.set_wrap(true);
    label.set_lines(1);
    let one = label.measure(gtk::Orientation::Vertical, text_w).1.max(1);
    label.set_lines(-1);
    let full = label.measure(gtk::Orientation::Vertical, text_w).1.max(one);
    let cap = one.saturating_mul(4);
    let shown = full.min(cap);
    reload.island_card_scroll.set_max_content_height(cap);
    reload.island_card_scroll.set_size_request(-1, shown);
    let action_h = if reload.island_card_action.is_visible() {
        reload
            .island_card_action
            .measure(gtk::Orientation::Vertical, text_w)
            .1
            + 8
    } else {
        0
    };
    let custom_h = if reload.island_card_custom.is_visible() {
        reload
            .island_card_custom
            .measure(gtk::Orientation::Vertical, text_w)
            .1
            + 8
    } else {
        0
    };
    shown + action_h + custom_h + 24
}

fn play_island_card_height(reload: &HistoryReload, from: i32, to: i32) {
    let gen = reload.island_card_gen.get().wrapping_add(1);
    reload.island_card_gen.set(gen);
    if let Some(anim) = reload.island_card_anim.borrow_mut().take() {
        anim.pause();
    }
    place_island_card(reload, from);
    if from == to {
        return;
    }
    let queued = reload.clone();
    let target = adw::CallbackAnimationTarget::new(move |value| {
        if queued.island_card_gen.get() != gen {
            return;
        }
        place_island_card(&queued, value.round() as i32);
    });
    let anim = adw::TimedAnimation::new(
        &reload.island_card,
        f64::from(from),
        f64::from(to),
        super::picker::PICKER_ANIM_MS,
        target,
    );
    anim.set_easing(adw::Easing::EaseOutCubic);
    let done = reload.clone();
    anim.connect_done(move |_| {
        if done.island_card_gen.get() != gen {
            return;
        }
        done.island_card_anim.borrow_mut().take();
    });
    *reload.island_card_anim.borrow_mut() = Some(anim.clone());
    anim.play();
}

fn place_island_card(reload: &HistoryReload, height: i32) {
    let width = reload
        .island_target_w
        .get()
        .clamp(super::picker::PATH_BUTTON_WIDTH_PX, ISLAND_MAX_PX);
    let bounds = reload.path_button.compute_bounds(&reload.picker_host);
    let (x, y) = match bounds {
        Some(bounds) => {
            let button_w = bounds.width().round() as i32;
            let x = bounds.x().round() as i32 + (button_w - width) / 2;
            let y = bounds.y().round() as i32;
            (x, y)
        }
        None => (0, 0),
    };
    let height = height.max(1);
    reload.island_card.set_size_request(width, height);
    unsafe {
        reload
            .island_card
            .set_data(ISLAND_CARD_RECT, (x, y, width, height));
    }
    reload.picker_host.queue_allocate();
}

pub(crate) fn wire_island_card(reload: &HistoryReload) {
    let ring = reload.island_card_ring.clone();
    reload
        .path_hint
        .connect_notify_local(Some("opacity"), move |hint, _| {
            ring.set_opacity(hint.opacity());
        });
    let button_motion = gtk::EventControllerMotion::new();
    button_motion.connect_enter(clone!(
        #[strong]
        reload,
        move |_, _, _| {
            reload.island_over_button.set(true);
            schedule_island_card(&reload);
        }
    ));
    button_motion.connect_motion(clone!(
        #[strong]
        reload,
        move |_, _, _| {
            if reload.island_over_button.get() {
                return;
            }
            reload.island_over_button.set(true);
            schedule_island_card(&reload);
        }
    ));
    button_motion.connect_leave(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_over_button.set(false);
            schedule_island_card(&reload);
        }
    ));
    reload.path_button.add_controller(button_motion);
    let button_focus = gtk::EventControllerFocus::new();
    button_focus.connect_enter(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_focus_button.set(true);
            schedule_island_card(&reload);
        }
    ));
    button_focus.connect_leave(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_focus_button.set(false);
            schedule_island_card(&reload);
        }
    ));
    reload.path_button.add_controller(button_focus);
    bind_island_card_pointer(&reload.island_card, reload);
    bind_island_card_focus(&reload.island_card_action, reload);
    reload.island_card_action.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| emit_island_card_action(&reload)
    ));
    reload.picker_host.add_overlay(&reload.island_card);
    reload
        .picker_host
        .set_clip_overlay(&reload.island_card, false);
}

fn bind_island_card_pointer(widget: &impl gtk::prelude::IsA<gtk::Widget>, reload: &HistoryReload) {
    let motion = gtk::EventControllerMotion::new();
    motion.set_propagation_phase(gtk::PropagationPhase::Capture);
    motion.connect_enter(clone!(
        #[strong]
        reload,
        move |_, _, _| {
            reload.island_over_card.set(true);
            schedule_island_card(&reload);
        }
    ));
    motion.connect_motion(clone!(
        #[strong]
        reload,
        move |_, _, _| {
            if reload.island_over_card.get() {
                return;
            }
            reload.island_over_card.set(true);
            schedule_island_card(&reload);
        }
    ));
    motion.connect_leave(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_over_card.set(false);
            schedule_island_card(&reload);
        }
    ));
    widget.as_ref().add_controller(motion);
}

fn bind_island_card_focus(widget: &impl gtk::prelude::IsA<gtk::Widget>, reload: &HistoryReload) {
    let focus = gtk::EventControllerFocus::new();
    focus.connect_enter(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_focus_card.set(true);
            schedule_island_card(&reload);
        }
    ));
    focus.connect_leave(clone!(
        #[strong]
        reload,
        move |_| {
            reload.island_focus_card.set(false);
            schedule_island_card(&reload);
        }
    ));
    widget.as_ref().add_controller(focus);
}

fn emit_island_card_action(reload: &HistoryReload) {
    let toast = {
        let queue = reload.island_queue.borrow();
        queue.last().cloned()
    };
    let Some(super::session::IslandQueued::Message(message)) = toast else {
        return;
    };
    message.toast.emit_by_name::<()>("button-clicked", &[]);
}

pub(crate) fn close_island_card_for_picker(reload: &HistoryReload) {
    close_island_card(reload);
}

fn close_island_card(reload: &HistoryReload) {
    if let Some(id) = reload.island_card_delay.borrow_mut().take() {
        id.remove();
    }
    if let Some(anim) = reload.island_card_anim.borrow_mut().take() {
        anim.pause();
    }
    reload
        .island_card_gen
        .set(reload.island_card_gen.get().wrapping_add(1));
    reload.island_card.set_visible(false);
    reload.island_card.set_can_target(false);
    reload.island_over_card.set(false);
}

fn play_task_complete_sound(reload: &HistoryReload) {
    let path = std::path::Path::new(process::TASK_COMPLETE_SOUND);
    if !path.is_file() {
        return;
    }
    let media = gtk::MediaFile::for_filename(path);
    media.play();
    *reload.tools_complete_media.borrow_mut() = Some(media);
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

fn tools_unseen_complete_paths(reload: &HistoryReload) -> Vec<PathBuf> {
    reload
        .tools_unseen_complete
        .borrow()
        .iter()
        .cloned()
        .collect()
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
    let complete = tools_unseen_complete_paths(reload);
    let next =
        pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos, &complete);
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
        let complete_dot = session_complete_dot();
        let running = busy.iter().any(|path| path == repo);
        let done = reload.tools_unseen_complete.borrow().contains(repo);
        paint_library_session(&icon, true, running, done);
        paint_session_complete_dot(&complete_dot, done, running);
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
        box_.append(&complete_dot);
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
    let complete = tools_unseen_complete_paths(reload);
    let next =
        pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos, &complete);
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
    let complete = tools_unseen_complete_paths(reload);
    if reload.tools_session_hold.get() {
        advance_tools_session_hold(reload);
        return;
    }
    let kind =
        pane::tools_session_activate(reload.opened_repo.borrow().as_deref(), &repos, &complete);
    match kind {
        pane::ToolsSessionActivate::None => {}
        pane::ToolsSessionActivate::Dropdown => start_tools_session_hold(reload),
        pane::ToolsSessionActivate::Switch | pane::ToolsSessionActivate::Cycle => {
            let next = {
                let current = reload.opened_repo.borrow();
                pane::tools_next_session_repo(current.as_deref(), &repos, &complete)
                    .map(Path::to_path_buf)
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

pub(crate) fn sync_tools_tabs_on_repo_change(
    reload: &HistoryReload,
    previous: Option<&Path>,
    next: &Path,
) {
    if previous == Some(next) {
        return;
    }
    reload.tools_ignore_tabs.set(true);
    remember_tools_selected_tab(reload);
    park_visible_tools_tabs(reload);
    restore_parked_tools_tabs(reload, next);
    let live = tools_tab_serials(&reload.tools_tabs);
    let last = reload.tools_repo_last.borrow().get(next).copied();
    if let Some(id) = pane::tools_tab_to_restore(last, &live) {
        select_tools_tab_serial(reload, id);
        reload.tools_ignore_tabs.set(false);
        grab_tools_terminal_focus(reload);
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
        add_tools_terminal_tab(reload);
    }
    sync_tools_session_switcher(reload);
}
