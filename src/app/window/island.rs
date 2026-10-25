//! Task-complete island notice and card.

use std::path::{Path, PathBuf};
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::gio::prelude::ApplicationExt;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    ButtonExt, Cast, EventControllerExt, GtkWindowExt, MediaStreamExt, ObjectExt, WidgetExt,
};

use super::*;
use crate::identity::APP_ICON_SYMBOLIC;
use crate::pane;
use crate::recents;
use crate::task_notice;

use super::session::HistoryReload;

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
    if !task_notice::unseen_complete_should_record(reload.opened_repo.borrow().as_deref(), path) {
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
        let (title, body) =
            task_notice::task_complete_notice(&tools_serial_repo_label(reload, serial));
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
    let duration = task_notice::task_duration_label(notice.duration_ms);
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
            let duration = task_notice::task_duration_label(notice.duration_ms);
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
    let path = std::path::Path::new(task_notice::TASK_COMPLETE_SOUND);
    if !path.is_file() {
        return;
    }
    let media = gtk::MediaFile::for_filename(path);
    media.play();
    *reload.tools_complete_media.borrow_mut() = Some(media);
}
