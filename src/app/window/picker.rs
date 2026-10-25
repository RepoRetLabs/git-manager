//! picker helpers for the window shell.

use std::cell::Cell;
use std::path::PathBuf;
use std::sync::{Once, OnceLock};
use std::time::{Instant, SystemTime};

use adw::prelude::*;
use gtk::glib::clone;
use gtk::glib::prelude::IsA;
use gtk::prelude::{AdjustmentExt, ButtonExt, Cast, WidgetExt};

use super::*;
use crate::library;
use crate::recents;
use crate::settings::{self};
use crate::task_notice;

use super::session::HistoryReload;

pub(crate) const PATH_BUTTON_WIDTH_PX: i32 = 240;
pub(crate) const PATH_BUTTON_HINT_CLASS: &str = "header-repo-path-hint-ring";
pub(crate) const PATH_HINT_OPACITY_DIM: f64 = 0.32;
pub(crate) const PATH_HINT_OPACITY_BRIGHT: f64 = 1.0;
pub(crate) const PATH_HINT_PULSE_MS: u32 = 1800;
pub(crate) const PICKER_DROPDOWN_WIDTH_PX: i32 = 400;
pub(crate) const PICKER_EDGE_MARGIN_PX: i32 = 16;
pub(crate) const PICKER_JOIN_OVERLAP_PX: i32 = 1;
pub(crate) const PICKER_ANIM_MS: u32 = 220;
pub(crate) const PICKER_TYPEAHEAD_MS: u128 = 1000;

pub(crate) fn install_picker_css() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(
            "button.header-repo-path {
               min-width: 240px;
               outline: none;
             }
             button.header-island {
               border-radius: 999px;
             }
             button.header-repo-path:focus,
             button.header-repo-path:focus-visible,
             button.header-repo-path:checked:focus,
             button.header-repo-path:checked:focus-visible {
               outline: none;
               box-shadow: none;
             }
             .header-repo-path-hint-ring {
               border-radius: 6px;
               box-shadow: inset 0 0 0 2px @accent_color;
               background-color: transparent;
             }
             .header-repo-path-hint-ring.header-island {
               border-radius: 999px;
             }
             .header-island-card {
               border-radius: 999px;
               background-color: @headerbar_bg_color;
             }
             .header-island-card .header-repo-path-hint-ring {
               border-radius: 999px;
             }
             button.header-repo-path:checked,
             button.header-repo-path:checked:hover,
             button.header-repo-path:checked:active {
               background-color: @headerbar_bg_color;
               border-bottom-left-radius: 0;
               border-bottom-right-radius: 0;
               box-shadow: none;
               animation: none;
             }
             .picker-dropdown {
               min-width: 400px;
               background-color: @headerbar_bg_color;
               border-top-left-radius: 12px;
               border-top-right-radius: 12px;
               border-bottom-left-radius: 12px;
               border-bottom-right-radius: 12px;
               box-shadow: 0 8px 16px -6px alpha(black, 0.35);
             }
             .picker-dropdown *:focus,
             .picker-dropdown *:focus-visible {
               outline: none;
               box-shadow: none;
             }
             .picker-dropdown .picker-nav-current {
               background-color: alpha(@accent_bg_color, 0.28);
             }
             button.sidebar-switcher.nav-cursor {
               background-color: alpha(@accent_bg_color, 0.18);
             }
             .changes-pending-dot {
               color: @accent_color;
             }
             .repo-tab-bar {
               padding: 2px 8px 4px 8px;
             }
             .repo-tree-actions {
               padding: 0 8px 4px 8px;
             }
             entry.repo-tree-filter {
               min-height: 28px;
             }
             .repo-tabs button {
               font-weight: 600;
               min-width: 0;
             }
             .changes-composer-card {
               background-color: @card_bg_color;
               border-radius: 8px;
               border: 1px solid alpha(@borders, 0.7);
               padding: 2px 4px;
             }
             .changes-composer-sep {
               min-height: 1px;
               background-color: @borders;
               margin: 2px 4px;
             }
             textview.changes-composer-field,
             textview.changes-composer-field text {
               background-color: transparent;
               padding: 0;
             }
             button.changes-composer-commit {
               min-height: 22px;
               padding-top: 0;
               padding-bottom: 0;
               padding-left: 8px;
               padding-right: 8px;
               border-radius: 6px;
               margin: 0 2px 2px 0;
             }
             button.changes-composer-suggest {
               min-height: 16px;
               min-width: 16px;
               padding: 0;
               margin-top: 2px;
               margin-right: 2px;
               color: alpha(@window_fg_color, 0.55);
             }
             overlay-split-view.tools-split > dimming {
               background-color: transparent;
             }
             overlay-split-view.tools-split > shadow,
             overlay-split-view.tools-split > border,
             overlay-split-view.tools-split > outline {
               min-width: 0;
               min-height: 0;
               opacity: 0;
               background: none;
               background-image: none;
               box-shadow: none;
             }
             overlay-split-view.tools-split > widget.background {
               box-shadow: none;
             }",
        );
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

/// Cap for the dropdown body: 90% of the window, and never past the
/// bottom edge under the path button.
pub(crate) fn picker_height_cap(window_h: i32, button_bottom: i32) -> i32 {
    if window_h <= 0 {
        return 1;
    }
    let cap_90 = ((f64::from(window_h) * 0.9).round() as i32).max(1);
    let room = (window_h - button_bottom - PICKER_EDGE_MARGIN_PX).max(1);
    room.min(cap_90)
}

pub(crate) fn picker_alloc_height(content_h: i32, cap: i32) -> i32 {
    content_h.max(1).min(cap.max(1))
}

pub(crate) fn picker_alloc_width() -> i32 {
    PICKER_DROPDOWN_WIDTH_PX
}

/// Horizontal origin so a dropdown of `dropdown_w` is centered on the
/// path button. Same width → same x as the button.
pub(crate) fn picker_align_x(button_x: f32, button_w: f32, dropdown_w: i32) -> i32 {
    overlay_margin_start(button_x + (button_w - dropdown_w as f32) * 0.5, 0.0)
}

/// Overlay child allocation: dropdown width, centered on the path button,
/// top edge at the button's bottom (minus join overlap). `None` if the
/// window is not sized.
pub(crate) fn picker_placement(
    window_h: i32,
    button_x: f32,
    button_y: f32,
    button_w: f32,
    button_h: f32,
    content_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    if window_h <= 0 {
        return None;
    }
    let button_bottom = (button_y + button_h).ceil() as i32;
    let width = picker_alloc_width();
    let height = picker_alloc_height(content_h, picker_height_cap(window_h, button_bottom));
    Some((
        picker_align_x(button_x, button_w, width),
        overlay_margin_top(button_y + button_h, 0.0),
        width,
        height,
    ))
}

pub(crate) fn picker_debug_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    // `cfg!` keeps a release build from reading the variable. The name is
    // compiled only into debug builds so the release binary does not carry it.
    cfg!(debug_assertions) && *ENABLED.get_or_init(picker_debug_from_env)
}

#[cfg(debug_assertions)]
fn picker_debug_from_env() -> bool {
    std::env::var_os("GIT_MGR_PICKER_DEBUG").is_some()
}

#[cfg(not(debug_assertions))]
fn picker_debug_from_env() -> bool {
    false
}

/// Stderr trace when `GIT_MGR_PICKER_DEBUG` is set. Debug builds only.
/// Closed over by layout code; keep the message lazy so the release path
/// allocates nothing.
pub(crate) fn picker_debug(message: impl FnOnce() -> String) {
    if picker_debug_enabled() {
        eprintln!("git-mgr picker: {}", message());
    }
}

/// Store a new overlay allocation. Returns true when the cache changed
/// (caller may `queue_allocate`). Same numbers must not retrigger layout.
pub(crate) fn picker_cache_put(
    cache: &Cell<Option<(i32, i32, i32, i32)>>,
    next: (i32, i32, i32, i32),
) -> bool {
    if cache.get() == Some(next) {
        false
    } else {
        cache.set(Some(next));
        true
    }
}

/// Concrete overlay rect for `get-child-position`. `None` must not fall
/// through to GTK's default placer (origin + natural size covers the window).
pub(crate) fn picker_overlay_rect(cached: Option<(i32, i32, i32, i32)>) -> (i32, i32, i32, i32) {
    cached.unwrap_or((0, 0, 1, 1))
}

pub(crate) fn picker_height_frame(value: f64) -> i32 {
    value.round().max(1.0) as i32
}

/// Escape collapses the open repository list. Other keys are left to GTK.
pub(crate) fn picker_escape_should_close(open: bool, is_escape: bool) -> bool {
    open && is_escape
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickerNav {
    Prev,
    Next,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PickerKeyAction {
    Nav(PickerNav),
    Activate,
}

pub(crate) fn picker_nav_restricting_mod(mods: gtk::gdk::ModifierType) -> bool {
    mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::META_MASK,
    )
}

/// Ctrl+Shift+N while Open Repositories is open, or New folder on the Files tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CtrlShiftN {
    CreateRepository,
    NewFolder,
}

/// The open repository list wins, including on the Files tab.
/// New folder runs only when that list is closed, the Files tab is showing,
/// and a worktree is open.
#[must_use]
pub(crate) fn ctrl_shift_n_target(
    picker_open: bool,
    files_tab: bool,
    repo_open: bool,
) -> Option<CtrlShiftN> {
    if picker_open {
        Some(CtrlShiftN::CreateRepository)
    } else if files_tab && repo_open {
        Some(CtrlShiftN::NewFolder)
    } else {
        None
    }
}

pub(crate) fn picker_key_action(
    key: gtk::gdk::Key,
    restricting_mod: bool,
) -> Option<PickerKeyAction> {
    if restricting_mod {
        return None;
    }
    match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => {
            Some(PickerKeyAction::Nav(PickerNav::Prev))
        }
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => {
            Some(PickerKeyAction::Nav(PickerNav::Next))
        }
        gtk::gdk::Key::Home | gtk::gdk::Key::KP_Home => {
            Some(PickerKeyAction::Nav(PickerNav::First))
        }
        gtk::gdk::Key::End | gtk::gdk::Key::KP_End => Some(PickerKeyAction::Nav(PickerNav::Last)),
        gtk::gdk::Key::Return
        | gtk::gdk::Key::KP_Enter
        | gtk::gdk::Key::space
        | gtk::gdk::Key::KP_Space => Some(PickerKeyAction::Activate),
        _ => None,
    }
}

pub(crate) fn picker_typeahead_char(key: gtk::gdk::Key, restricting_mod: bool) -> Option<char> {
    if restricting_mod {
        return None;
    }
    let ch = key.to_unicode()?;
    if ch.is_control() || ch.is_whitespace() {
        return None;
    }
    Some(ch)
}

pub(crate) fn picker_typeahead_should_restart(elapsed_ms: u128, timeout_ms: u128) -> bool {
    elapsed_ms > timeout_ms
}

pub(crate) fn picker_prefix_index(
    labels: &[&str],
    start: usize,
    needle: &str,
    wrap: bool,
) -> Option<usize> {
    if labels.is_empty() || needle.is_empty() {
        return None;
    }
    let needle = needle.to_lowercase();
    let len = labels.len();
    let end = if wrap { len } else { len.saturating_sub(start) };
    for offset in 0..end {
        let index = if wrap {
            (start + offset) % len
        } else {
            start + offset
        };
        if labels[index].to_lowercase().starts_with(&needle) {
            return Some(index);
        }
    }
    None
}

pub(crate) fn picker_typeahead_step(
    labels: &[&str],
    current: Option<usize>,
    buffer: &mut String,
    ch: char,
    restart: bool,
) -> Option<usize> {
    if restart {
        buffer.clear();
    }
    let cycle = buffer.len() == 1 && buffer.eq_ignore_ascii_case(&ch.to_string());
    if cycle {
        let start = current.map(|i| i.saturating_add(1)).unwrap_or(0);
        return picker_prefix_index(labels, start, buffer, true);
    }
    buffer.push(ch);
    picker_prefix_index(labels, 0, buffer, false)
}

pub(crate) fn picker_nav_label(widget: &gtk::Widget) -> String {
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        return row.title().to_string();
    }
    widget
        .downcast_ref::<gtk::Button>()
        .and_then(gtk::Button::label)
        .unwrap_or_default()
        .to_string()
}

pub(crate) fn picker_run_typeahead(reload: &HistoryReload, ch: char) {
    let now = Instant::now();
    let restart = reload.picker_typeahead_at.get().is_none_or(|at| {
        picker_typeahead_should_restart(now.duration_since(at).as_millis(), PICKER_TYPEAHEAD_MS)
    });
    reload.picker_typeahead_at.set(Some(now));
    let targets = collect_picker_nav_targets(reload);
    let labels: Vec<String> = targets.iter().map(picker_nav_label).collect();
    let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let index = {
        let mut buffer = reload.picker_typeahead.borrow_mut();
        picker_typeahead_step(
            &label_refs,
            reload.picker_nav_cursor.get(),
            &mut buffer,
            ch,
            restart,
        )
    };
    if let Some(index) = index {
        picker_debug(|| format!("typeahead → {index}"));
        picker_apply_cursor(reload, index);
    }
}

pub(crate) fn picker_nav_index(
    len: usize,
    current: Option<usize>,
    step: PickerNav,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    Some(match step {
        PickerNav::First => 0,
        PickerNav::Last => last,
        PickerNav::Next => current.map(|i| i.saturating_add(1).min(last)).unwrap_or(0),
        PickerNav::Prev => current.map(|i| i.saturating_sub(1)).unwrap_or(0),
    })
}

pub(crate) fn toggle_repository_list(reload: &HistoryReload) {
    reload
        .path_button
        .set_active(!reload.path_button.is_active());
}

pub(crate) fn picker_reset_scroll(reload: &HistoryReload) {
    reload.picker_scroll.vadjustment().set_value(0.0);
}

pub(crate) fn picker_clear_cursor(reload: &HistoryReload) {
    for widget in collect_picker_nav_targets(reload) {
        widget.remove_css_class("picker-nav-current");
    }
    reload.library_list.unselect_all();
    reload.library_folders.unselect_all();
    reload.picker_nav_cursor.set(None);
    reload.picker_typeahead.borrow_mut().clear();
    reload.picker_typeahead_at.set(None);
}

pub(crate) fn picker_apply_cursor(reload: &HistoryReload, index: usize) {
    let targets = collect_picker_nav_targets(reload);
    if targets.is_empty() {
        picker_clear_cursor(reload);
        return;
    }
    let index = index.min(targets.len() - 1);
    reload.picker_nav_cursor.set(Some(index));
    reload.library_list.unselect_all();
    reload.library_folders.unselect_all();
    for (i, widget) in targets.iter().enumerate() {
        if i == index && !widget.has_css_class("library-github-catalog") {
            widget.add_css_class("picker-nav-current");
        } else {
            widget.remove_css_class("picker-nav-current");
        }
    }
    let target = &targets[index];
    if picker_anim_playing(reload) {
        return;
    }
    let _ = target.grab_focus();
    ensure_picker_nav_visible(reload, target);
}

pub(crate) fn picker_sync_cursor(reload: &HistoryReload) {
    let len = collect_picker_nav_targets(reload).len();
    if len == 0 {
        picker_clear_cursor(reload);
        return;
    }
    let index = reload.picker_nav_cursor.get().unwrap_or(0).min(len - 1);
    picker_apply_cursor(reload, index);
}

pub(crate) fn picker_move_focus(reload: &HistoryReload, step: PickerNav) {
    let len = collect_picker_nav_targets(reload).len();
    let Some(index) = picker_nav_index(len, reload.picker_nav_cursor.get(), step) else {
        return;
    };
    picker_apply_cursor(reload, index);
}

pub(crate) fn picker_activate_cursor(reload: &HistoryReload) {
    if reload.picker_nav_cursor.get().is_none() {
        picker_sync_cursor(reload);
    }
    let targets = collect_picker_nav_targets(reload);
    let Some(index) = reload.picker_nav_cursor.get() else {
        return;
    };
    let Some(target) = targets.get(index) else {
        return;
    };
    if let Some(button) = target.downcast_ref::<gtk::Button>() {
        button.emit_clicked();
        return;
    }
    if let Some(expander) = target.downcast_ref::<adw::ExpanderRow>() {
        expander.set_expanded(!expander.is_expanded());
        picker_apply_cursor(reload, index);
        return;
    }
    let _ = target.activate();
}

pub(crate) fn picker_anim_playing(reload: &HistoryReload) -> bool {
    reload
        .picker_anim
        .borrow()
        .as_ref()
        .is_some_and(|anim| anim.state() == adw::AnimationState::Playing)
}

pub(crate) fn path_label_max_width_chars(label: &gtk::Label, max_px: i32) -> i32 {
    if max_px <= 0 {
        return 0;
    }
    let ctx = label.pango_context();
    let metrics = ctx.metrics(ctx.font_description().as_ref(), None);
    let char_pango = metrics
        .approximate_char_width()
        .max(metrics.approximate_digit_width())
        .max(1);
    let char_px = ((char_pango + gtk::pango::SCALE - 1) / gtk::pango::SCALE).max(1);
    (max_px / char_px).max(0)
}

/// Header path button: open worktree, else grant, else a prompt.
pub(crate) fn sync_path_done_dot(reload: &HistoryReload) {
    let unseen = reload.tools_unseen_complete.borrow().len();
    reload
        .path_done_dot
        .set_visible(task_notice::path_done_dot_visible(unseen));
    let max_px = task_notice::path_label_max_width_px(PATH_BUTTON_WIDTH_PX, unseen);
    reload.path_label.set_width_request(-1);
    reload
        .path_label
        .set_max_width_chars(path_label_max_width_chars(&reload.path_label, max_px));
}

/// Header label when no repository is open.
pub(crate) const OPEN_REPOSITORY_LABEL: &str = "Open Repository";

/// Header button text. The open repository's name, or [`OPEN_REPOSITORY_LABEL`].
#[must_use]
pub(crate) fn open_repository_button_label(worktree: Option<&std::path::Path>) -> String {
    match worktree {
        Some(path) => recents::basename_label(path),
        None => OPEN_REPOSITORY_LABEL.to_string(),
    }
}

pub(crate) fn update_path_button(reload: &HistoryReload) {
    sync_path_button_hint(reload);
    sync_path_done_dot(reload);
    if island_notice_visible(reload) {
        return;
    }
    if let Some(worktree) = reload.opened_repo.borrow().as_ref() {
        reload
            .path_label
            .set_label(&open_repository_button_label(Some(worktree)));
        reload.path_label.remove_css_class("dim-label");
        let tip = open_repository_tooltip(worktree);
        reload.path_label.set_tooltip_text(Some(&tip));
        reload.path_button.set_tooltip_text(Some(&tip));
        return;
    }
    reload
        .path_label
        .set_label(&open_repository_button_label(None));
    reload.path_label.remove_css_class("dim-label");
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        let tip = open_repository_tooltip(&grant);
        reload.path_label.set_tooltip_text(Some(&tip));
        reload.path_button.set_tooltip_text(Some(&tip));
        return;
    }
    reload
        .path_label
        .set_tooltip_text(Some(OPEN_REPOSITORY_LABEL));
    reload
        .path_button
        .set_tooltip_text(Some(OPEN_REPOSITORY_LABEL));
}

/// Header path tooltip: `$HOME` written as `.` (`./code/git-manager`).
fn open_repository_tooltip(path: &std::path::Path) -> String {
    let home = std::env::var_os("HOME");
    crate::workdir::home_dot_path(path, home.as_deref().map(std::path::Path::new))
}

/// Pulse only on the empty canvas of an active window, with the list closed.
#[must_use]
pub(crate) fn path_button_shows_empty_hint(
    repo_open: bool,
    picker_open: bool,
    window_active: bool,
) -> bool {
    !repo_open && !picker_open && window_active
}

pub(crate) fn path_button_window_is_active(widget: &impl IsA<gtk::Widget>) -> bool {
    widget
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .is_some_and(|window| window.is_active())
}

/// TimedAnimation.play() before map is a no-op that still reports Playing.
#[must_use]
pub(crate) fn path_hint_plays_when(mapped: bool, show: bool) -> bool {
    mapped && show
}

pub(crate) fn play_path_hint_pulse(reload: &HistoryReload) {
    reload.path_hint.set_opacity(PATH_HINT_OPACITY_DIM);
    reload.path_hint_anim.pause();
    reload.path_hint_anim.play();
}

pub(crate) fn island_notice_visible(reload: &HistoryReload) -> bool {
    reload.island_stack.visible_child_name().as_deref() == Some("notice")
}

/// Round ends only while the finished-task notice is the visible page.
pub(crate) fn sync_header_island(reload: &HistoryReload) {
    if island_notice_visible(reload) {
        reload.path_button.add_css_class("header-island");
        reload.path_hint.add_css_class("header-island");
    } else {
        reload.path_button.remove_css_class("header-island");
        reload.path_hint.remove_css_class("header-island");
    }
}

pub(crate) fn sync_path_button_hint(reload: &HistoryReload) {
    sync_header_island(reload);
    if island_notice_visible(reload) {
        reload.path_hint.set_visible(true);
        if reload.path_hint_anim.state() != adw::AnimationState::Playing {
            play_path_hint_pulse(reload);
        }
        return;
    }
    let show = path_button_shows_empty_hint(
        reload.opened_repo.borrow().is_some(),
        reload.picker_open.get(),
        path_button_window_is_active(&reload.path_button),
    );
    reload.path_hint.set_visible(show);
    if path_hint_plays_when(reload.path_hint.is_mapped(), show) {
        play_path_hint_pulse(reload);
    } else if !show {
        reload.path_hint_anim.pause();
        reload.path_hint.set_opacity(0.0);
    }
}

pub(crate) struct PickerSort {
    pub(crate) rank: Option<usize>,
    pub(crate) mtime: SystemTime,
    pub(crate) path: PathBuf,
    pub(crate) row: gtk::ListBoxRow,
}

/// Dismiss only for clicks outside both the path button and the list.
/// Missing bounds do not close (allocation race / HeaderBar handle).
pub(crate) fn click_closes_picker(
    x: f64,
    y: f64,
    button: Option<(f32, f32, f32, f32)>,
    list: Option<(f32, f32, f32, f32)>,
) -> bool {
    match button {
        Some((rx, ry, rw, rh)) if point_in_rect(x, y, rx, ry, rw, rh) => return false,
        None => return false,
        Some(_) => {}
    }
    match list {
        Some((rx, ry, rw, rh)) if point_in_rect(x, y, rx, ry, rw, rh) => false,
        Some(_) => true,
        None => false,
    }
}

pub(crate) fn collect_picker_nav_targets(reload: &HistoryReload) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for section in library::picker_nav_sections(
        reload.library_list.is_visible()
            || reload.library_create_button.is_visible()
            || reload.library_github_button.is_visible(),
        reload.library_folders.is_visible(),
        reload.library_choose.is_visible(),
    ) {
        match section {
            library::PickerNavSection::Repositories => {
                append_picker_list_nav_targets(&reload.library_list, &mut out);
                if reload.library_create_button.is_visible() {
                    out.push(reload.library_create_button.clone().upcast());
                }
                if reload.library_github_button.is_visible() {
                    out.push(reload.library_github_button.clone().upcast());
                }
            }
            library::PickerNavSection::Folders => {
                append_picker_list_nav_targets(&reload.library_folders, &mut out);
            }
            library::PickerNavSection::ChangeFolder => {
                out.push(reload.library_choose.clone().upcast());
            }
        }
    }
    out
}

pub(crate) fn ensure_picker_nav_visible(reload: &HistoryReload, widget: &gtk::Widget) {
    if picker_anim_playing(reload) {
        return;
    }
    let Some(bounds) = widget.compute_bounds(&reload.picker_scroll) else {
        return;
    };
    let adj = reload.picker_scroll.vadjustment();
    let y = f64::from(bounds.y());
    let height = f64::from(bounds.height());
    let value = adj.value();
    let page = adj.page_size();
    if page < 32.0 {
        return;
    }
    if y < 0.0 {
        adj.set_value(value + y);
    } else if y + height > page {
        adj.set_value(value + (y + height - page));
    }
}

pub(crate) fn sync_picker_a11y(reload: &HistoryReload, open: bool) {
    reload
        .path_button
        .update_state(&[gtk::accessible::State::Expanded(Some(open))]);
}

pub(crate) fn focus_picker_contents(reload: &HistoryReload) {
    picker_debug(|| "focus: sync keyboard cursor".to_string());
    picker_sync_cursor(reload);
}

pub(crate) fn stop_picker_animation(reload: &HistoryReload) {
    if let Some(anim) = reload.picker_anim.borrow_mut().take() {
        anim.pause();
    }
    reload
        .picker_anim_gen
        .set(reload.picker_anim_gen.get().saturating_add(1));
}

pub(crate) fn compute_picker_placement(reload: &HistoryReload) -> Option<(i32, i32, i32, i32)> {
    let window = reload
        .path_button
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())?;
    let window_h = window.height();
    let button_bounds = reload.path_button.compute_bounds(&reload.picker_host)?;
    let content_h = reload
        .picker_scroll
        .child()
        .map(|child| {
            child
                .measure(gtk::Orientation::Vertical, picker_alloc_width())
                .1
        })
        .unwrap_or(1);
    picker_placement(
        window_h,
        button_bounds.x(),
        button_bounds.y(),
        button_bounds.width(),
        button_bounds.height(),
        content_h,
    )
}

pub(crate) fn apply_picker_scroll(reload: &HistoryReload, width: i32, target_h: i32) {
    reload.picker_scroll.set_min_content_width(width);
    reload.picker_scroll.set_max_content_width(width);
    reload.picker_scroll.set_min_content_height(-1);
    reload.picker_scroll.set_max_content_height(target_h);
    reload.picker_scroll.set_size_request(width, target_h);
}

pub(crate) fn apply_picker_frame(reload: &HistoryReload, x: i32, y: i32, width: i32, height: i32) {
    let height = height.max(1);
    let target_h = reload.picker_target_h.get().max(1);
    reload.picker_panel.set_size_request(width, height);
    if height < target_h {
        reload
            .picker_scroll
            .set_vscrollbar_policy(gtk::PolicyType::Never);
    } else {
        reload
            .picker_scroll
            .set_vscrollbar_policy(gtk::PolicyType::Automatic);
    }
    if picker_cache_put(&reload.picker_alloc, (x, y, width, height)) {
        reload.picker_host.queue_allocate();
    }
}

pub(crate) fn play_picker_height(reload: &HistoryReload, from: i32, to: i32) {
    stop_picker_animation(reload);
    let from = picker_height_frame(f64::from(from));
    let to = picker_height_frame(f64::from(to));
    if from == to {
        if let Some((x, y, w, _)) = reload.picker_alloc.get() {
            apply_picker_frame(reload, x, y, w, to);
        }
        if !reload.picker_open.get() {
            reload.picker_panel.set_visible(false);
            reload.picker_alloc.set(None);
        } else {
            picker_reset_scroll(reload);
            picker_sync_cursor(reload);
        }
        return;
    }
    let gen = reload.picker_anim_gen.get();
    let target = adw::CallbackAnimationTarget::new(clone!(
        #[strong]
        reload,
        move |value| {
            let Some((x, y, w, _)) = reload.picker_alloc.get() else {
                return;
            };
            apply_picker_frame(&reload, x, y, w, picker_height_frame(value));
        }
    ));
    let anim = adw::TimedAnimation::new(
        &reload.picker_panel,
        f64::from(from),
        f64::from(to),
        PICKER_ANIM_MS,
        target,
    );
    anim.set_easing(adw::Easing::EaseOutCubic);
    anim.connect_done(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.picker_anim_gen.get() != gen {
                return;
            }
            reload.picker_anim.borrow_mut().take();
            if !reload.picker_open.get() {
                reload.picker_panel.set_visible(false);
                reload.picker_alloc.set(None);
                return;
            }
            if reload.picker_nav_cursor.get().unwrap_or(0) == 0 {
                picker_reset_scroll(&reload);
            }
            picker_sync_cursor(&reload);
        }
    ));
    *reload.picker_anim.borrow_mut() = Some(anim.clone());
    anim.play();
}

pub(crate) fn open_picker_dropdown(reload: &HistoryReload) -> bool {
    stop_picker_animation(reload);
    let Some((x, y, width, target_h)) = compute_picker_placement(reload) else {
        picker_debug(|| "open: placement None".to_string());
        return false;
    };
    reload.picker_target_h.set(target_h);
    apply_picker_scroll(reload, width, target_h);
    let from = if reload.picker_panel.is_visible() {
        reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1)
    } else {
        1
    };
    apply_picker_frame(reload, x, y, width, from);
    reload.picker_panel.set_visible(true);
    picker_reset_scroll(reload);
    picker_debug(|| format!("open: animate {from} → {target_h} width={width}"));
    play_picker_height(reload, from, target_h);
    true
}

pub(crate) fn close_picker_dropdown(reload: &HistoryReload) {
    let from = reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1);
    if !reload.picker_panel.is_visible() {
        reload.picker_alloc.set(None);
        return;
    }
    picker_debug(|| format!("close: animate {from} → 1"));
    play_picker_height(reload, from, 1);
}

/// Overlay dropdown: width matches the path button; height hugs the list
/// up to 90% of the window and the remaining space under the path button.
/// Uses `gtk::Window::height()` only (not Gdk surface height / CSD shadows).
/// Writes the allocation cache; `get-child-position` only reads it.
pub(crate) fn size_picker_dropdown(reload: &HistoryReload) -> bool {
    let Some((x, y, width, target_h)) = compute_picker_placement(reload) else {
        picker_debug(|| "size: placement None".to_string());
        return false;
    };
    reload.picker_target_h.set(target_h);
    apply_picker_scroll(reload, width, target_h);
    let height = if picker_anim_playing(reload) {
        reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1)
    } else {
        target_h
    };
    apply_picker_frame(reload, x, y, width, height);
    picker_debug(|| format!("size: x={x} y={y} {width}x{height} target={target_h}"));
    true
}
