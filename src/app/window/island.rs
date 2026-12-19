//! Main-window toast island notice and card.

#[cfg(not(test))]
use std::path::Path;

use gtk::prelude::{Cast, WidgetExt};

use super::session::HistoryReload;
use crate::settings;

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

impl HistoryReload {
    /// Show a main-window toast on the window overlay.
    pub(crate) fn post_toast(&self, toast: adw::Toast) {
        let title = live_notice_text(&toast);
        if title.is_empty() {
            return;
        }
        self.overlay.add_toast(toast);
    }
}
