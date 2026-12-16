//! Main-window toast island notice and card.

#[cfg(not(test))]
use std::path::Path;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{ButtonExt, EventControllerExt, ObjectExt, WidgetExt};

use super::*;

use super::session::HistoryReload;

#[cfg(test)]
thread_local! {
    pub(super) static TEST_SUCCESS_SOUND: std::cell::RefCell<Option<std::rc::Rc<dyn Fn()>>> =
        std::cell::RefCell::new(None);
}

fn play_success_if_enabled(enabled: bool, play: impl FnOnce()) {
    if enabled {
        play();
    }
}

pub(crate) fn play_app_success(reload: &HistoryReload) {
    play_success_if_enabled(
        settings::app_success_sound(reload.settings.as_ref()),
        || {
            #[cfg(test)]
            TEST_SUCCESS_SOUND.with(|callback| {
                let callback = callback.borrow().clone();
                if let Some(callback) = callback {
                    callback();
                }
            });
            #[cfg(not(test))]
            {
                use gtk::prelude::MediaStreamExt;
                let path = Path::new("/usr/share/sounds/freedesktop/stereo/complete.oga");
                if !path.is_file() {
                    eprintln!(
                        "git-mgr: completion sound is unavailable: {}",
                        path.display()
                    );
                    return;
                }
                let media = gtk::MediaFile::for_filename(path);
                media.play();
                *reload.app_success_media.borrow_mut() = Some(media);
            }
        },
    );
}

#[cfg(test)]
#[test]
fn success_sound_fires_once_only_when_enabled() {
    let calls = std::cell::Cell::new(0);
    play_success_if_enabled(false, || calls.set(calls.get() + 1));
    assert_eq!(calls.get(), 0, "disabled sound played");
    play_success_if_enabled(true, || calls.set(calls.get() + 1));
    assert_eq!(calls.get(), 1, "enabled success did not play exactly once");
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
const ISLAND_CARD_RECT: &str = "gm-island-card-rect";
const ISLAND_TIMEOUT: &str = "gm-island-timeout";
const ISLAND_CUSTOM: &str = "gm-island-custom";
const ISLAND_TEXT: &str = "gm-island-text";

/// Waiting notices on the repository button. Not read from GSettings.
pub(crate) const ISLAND_QUEUE_CAP: usize = 8;

fn notice_seconds(toast: &adw::Toast) -> u32 {
    unsafe { toast.data::<u32>(ISLAND_TIMEOUT) }
        .map(|ptr| unsafe { *ptr.as_ref() })
        .unwrap_or_else(|| toast.timeout())
}

fn notice_custom(toast: &adw::Toast) -> Option<gtk::Widget> {
    if let Some(custom) = toast.custom_title() {
        return Some(custom);
    }
    unsafe { toast.data::<gtk::Widget>(ISLAND_CUSTOM) }.map(|ptr| unsafe { ptr.as_ref().clone() })
}

/// Adwaita clears `title` when a custom title is set, so the words live on the widget.
fn widget_notice_text(widget: &gtk::Widget) -> Option<String> {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        let text = label.text();
        if !text.is_empty() {
            return Some(text.to_string());
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(text) = widget_notice_text(&node) {
            return Some(text);
        }
        child = node.next_sibling();
    }
    None
}

fn live_notice_text(toast: &adw::Toast) -> String {
    let title = toast.title().unwrap_or_default();
    if !title.is_empty() {
        return title.to_string();
    }
    toast
        .custom_title()
        .as_ref()
        .and_then(widget_notice_text)
        .unwrap_or_default()
}

fn shown_title(toast: &adw::Toast) -> String {
    unsafe { toast.data::<String>(ISLAND_TEXT) }
        .map(|ptr| unsafe { ptr.as_ref().clone() })
        .filter(|text| !text.is_empty())
        .unwrap_or_else(|| toast.title().unwrap_or_default().to_string())
}

/// Remember the island timeout and custom title, then stop the overlay timer.
fn park_notice(toast: &adw::Toast) {
    let text = live_notice_text(toast);
    let seconds = toast.timeout();
    let custom = toast.custom_title();
    unsafe {
        toast.set_data(ISLAND_TEXT, text);
        toast.set_data(ISLAND_TIMEOUT, seconds);
        if let Some(custom) = &custom {
            toast.set_data(ISLAND_CUSTOM, custom.clone());
        }
    }
    toast.set_timeout(0);
    if custom.is_some() {
        toast.set_custom_title(None::<&gtk::Widget>);
    }
}

impl HistoryReload {
    /// Show a main-window toast on the repository button.
    pub(crate) fn post_toast(&self, toast: adw::Toast) {
        let title = live_notice_text(&toast);
        if title.is_empty() {
            return;
        }
        let duplicate = self.island_queue.borrow().iter().any(|item| {
            matches!(
                item,
                super::session::IslandQueued::Message(message) if shown_title(&message.toast) == title
            )
        });
        if duplicate {
            return;
        }
        park_notice(&toast);
        let queued = self.clone();
        toast.connect_dismissed(move |toast| on_message_dismissed(&queued, toast));
        self.island_toast_sink.add_toast(toast.clone());
        // The overlay read timeout 0 and did not start its timer. Callers still see the island seconds.
        toast.set_timeout(notice_seconds(&toast));
        let overflow = {
            let mut queue = self.island_queue.borrow_mut();
            let mut dropped = Vec::new();
            while queue.len() >= ISLAND_QUEUE_CAP {
                let super::session::IslandQueued::Message(message) = queue.remove(0);
                dropped.push(message.toast);
            }
            dropped
        };
        for old in overflow {
            old.dismiss();
        }
        self.island_queue
            .borrow_mut()
            .push(super::session::IslandQueued::Message(
                super::session::MessageNotice { toast },
            ));
        show_island_latest(self);
    }
}

pub(crate) fn island_escape(reload: &HistoryReload) {
    if latest_is_message(reload) {
        dismiss_top_message(reload);
        return;
    }
    collapse_island(reload);
}

pub(crate) fn island_take_activate(reload: &HistoryReload, _button: &gtk::ToggleButton) -> bool {
    // A visible notice does not consume the click. The toggle handler opens the list.
    reload.island_guard.get()
}

/// Collapse at once, with no crossfade, so Ctrl+O can place the list.
pub(crate) fn island_collapse_now(reload: &HistoryReload) {
    close_island_card(reload);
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
    cancel_island_timer(reload);
    reload.island_stack.set_visible_child_name("path");
    super::picker::sync_header_island(reload);
    restore_repository_label(reload);
    super::picker::update_path_button(reload);
    play_island_width(reload, super::picker::PATH_BUTTON_WIDTH_PX, false);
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

fn paint_island_badge(reload: &HistoryReload) {
    let extra = reload.island_queue.borrow().len().saturating_sub(1);
    if extra == 0 {
        reload.island_badge.set_visible(false);
        return;
    }
    let mark = format!("+{extra}");
    let access = format!("{extra} more notices");
    reload.island_badge.set_label(&mark);
    reload.island_badge.set_visible(true);
    reload
        .island_badge
        .update_property(&[gtk::accessible::Property::Label(&access)]);
}

fn island_target_width(reload: &HistoryReload) -> i32 {
    reload.island_message.set_max_width_chars(-1);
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
    fit_island_command(&reload.island_message, width);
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
        super::session::IslandQueued::Message(message) => {
            let title = shown_title(&message.toast);
            let shown = concise_notice(&title);
            reload.island_message.set_label(&shown);
            reload.island_message.set_visible(true);
            paint_island_badge(reload);
            reload.path_button.set_tooltip_text(Some(title.as_str()));
            reload
                .path_button
                .update_property(&[gtk::accessible::Property::Label(shown.as_str())]);
            reload
                .path_button
                .announce(&shown, gtk::AccessibleAnnouncementPriority::Medium);
            reload
                .island_timeout_secs
                .set(notice_seconds(&message.toast));
        }
    }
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
                || notice_custom(&message.toast).is_some()
        }
        None => false,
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
        super::session::IslandQueued::Message(message) => {
            let title = concise_notice(&shown_title(&message.toast));
            reload.island_card_label.set_label(&title);
            let action = message.toast.button_label().unwrap_or_default();
            if action.is_empty() {
                reload.island_card_action.set_visible(false);
            } else {
                reload.island_card_action.set_label(&action);
                reload.island_card_action.set_visible(true);
            }
            if let Some(custom) = notice_custom(&message.toast) {
                if custom.parent().is_none() {
                    reload.island_card_custom.append(&custom);
                }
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
