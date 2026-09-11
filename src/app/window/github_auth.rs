//! github auth helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::gdk::prelude::SurfaceExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue};
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, GestureExt, ObjectExt,
    SettingsExt, TextBufferExt, TextTagExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::BufferExt;
use vte4::prelude::TerminalExt;

use super::*;
use crate::chrome;
use crate::editor;
use crate::git::{self, AlignKind, BranchInfo, CommitFile, CommitInfo, FileSides};
use crate::github::{self, TokenStore};
use crate::identity::{APP_ID, APP_NAME};
use crate::library;
use crate::pane::{self, ToolsPaneMode};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::recents;
use crate::settings::{
    self, KEY_LINE_CHANGE_ONLY, KEY_PROJECTS_FOLDER, KEY_SHOW_LINE_NUMBERS, KEY_STYLE_VARIANT,
    KEY_WRAP_TEXT,
};
use crate::slide::{wrap_preview_idle, PreviewSlideLayout};
use crate::terminal;
use crate::theme;
use crate::workdir;

use super::session::{
    ChangesPane, ConflictsPane, GitHubHomePane, HistoryCursor, HistoryReload, PreviewAlign,
    PreviewPane,
};
pub(crate) struct GithubSignInSession {
    cancelled: bool,
    finished: bool,
    poll_id: Option<glib::SourceId>,
    interval: u64,
    device_code: String,
    client_id: String,
    deadline: Instant,
    dialog: adw::AlertDialog,
}

pub(crate) fn prompt_github_client_id(reload: &HistoryReload) {
    let row = adw::EntryRow::builder()
        .title("Client ID")
        .text(github::compile_time_client_id())
        .build();
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&row);
    let dialog = adw::AlertDialog::builder()
        .heading("GitHub App client ID")
        .body("This is the public Client ID from a GitHub App with Device Flow enabled (Iv1.…). It is not a secret. You can also set it in Preferences.")
        .extra_child(&fields)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Continue");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("save", !row.text().trim().is_empty());
    row.connect_changed(clone!(
        #[strong]
        dialog,
        move |row| {
            dialog.set_response_enabled("save", !row.text().trim().is_empty());
        }
    ));
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            row,
            move |_, response| {
                if response != "save" {
                    return;
                }
                match settings::store_github_client_id(
                    reload.settings.as_ref(),
                    row.text().as_str(),
                ) {
                    Ok(()) => start_github_sign_in(&reload),
                    Err(err) => {
                        reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn start_github_sign_in(reload: &HistoryReload) {
    if reload.github_sign_in_busy.get() {
        return;
    }
    let client_id = github::effective_client_id(reload.settings.as_ref());
    if client_id.is_empty() {
        prompt_github_client_id(reload);
        return;
    }
    reload.github_sign_in_busy.set(true);
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id.clone());
    let device = match client.request_device_code(&transport) {
        Ok(device) => device,
        Err(err) => {
            reload.github_sign_in_busy.set(false);
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };

    let code = gtk::Label::builder()
        .label(&device.user_code)
        .selectable(true)
        .css_classes(["monospace", "title-1"])
        .halign(gtk::Align::Center)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Sign in with GitHub")
        .body("Enter this code on GitHub.")
        .extra_child(&code)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("open", "Open GitHub");
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");

    let session = Rc::new(RefCell::new(GithubSignInSession {
        cancelled: false,
        finished: false,
        poll_id: None,
        interval: device.interval.max(1),
        device_code: device.device_code.clone(),
        client_id,
        deadline: Instant::now() + github_poll_delay(device.expires_in),
        dialog: dialog.clone(),
    }));
    let verification_uri = device.verification_uri.clone();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            session,
            move |dialog, response| {
                if response == "open" {
                    open_github_verification(&reload, &verification_uri);
                    let dialog = dialog.clone();
                    let overlay = reload.overlay.clone();
                    glib::idle_add_local_once(move || {
                        dialog.present(Some(&overlay));
                    });
                    return;
                }
                // Poll success/error calls dialog.close(), which emits this
                // cancel response. Do not borrow the session if finish() still
                // holds it, and do not treat that close as a user cancel.
                if !github_sign_in_should_treat_close_as_cancel(
                    session.try_borrow().map(|s| s.finished).unwrap_or(true),
                ) {
                    return;
                }
                cancel_github_sign_in(&session, &reload);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
    schedule_github_poll(session, reload.clone(), github_poll_delay(device.interval));
}

pub(crate) fn open_github_verification(reload: &HistoryReload, uri: &str) {
    match github::verification_uri_to_open(uri) {
        Ok(ok_uri) => {
            let parent = overlay_window(&reload.overlay);
            gtk::UriLauncher::new(ok_uri).launch(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[strong]
                    reload,
                    move |result| {
                        if let Err(err) = result {
                            reload.overlay.add_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

/// `dialog.close()` from a poll finish emits the cancel response while the
/// finish function may still be on the stack. Nested `borrow_mut` panics.
pub(crate) fn github_sign_in_should_treat_close_as_cancel(finished: bool) -> bool {
    !finished
}

pub(crate) fn cancel_github_sign_in(
    session: &Rc<RefCell<GithubSignInSession>>,
    reload: &HistoryReload,
) {
    let Ok(mut state) = session.try_borrow_mut() else {
        return;
    };
    if state.finished {
        return;
    }
    state.cancelled = true;
    if let Some(id) = state.poll_id.take() {
        id.remove();
    }
    reload.github_sign_in_busy.set(false);
}

pub(crate) fn schedule_github_poll(
    session: Rc<RefCell<GithubSignInSession>>,
    reload: HistoryReload,
    wait: Duration,
) {
    {
        let state = session.borrow();
        if state.cancelled || state.finished {
            return;
        }
    }
    let session_tick = Rc::clone(&session);
    let reload_tick = reload.clone();
    let id = glib::timeout_add_local_once(wait, move || {
        github_poll_tick(&session_tick, &reload_tick);
    });
    let mut state = session.borrow_mut();
    if state.cancelled || state.finished {
        id.remove();
        return;
    }
    state.poll_id = Some(id);
}

pub(crate) fn github_poll_tick(session: &Rc<RefCell<GithubSignInSession>>, reload: &HistoryReload) {
    let (cancelled, finished, interval, device_code, client_id, deadline) = {
        let mut state = session.borrow_mut();
        state.poll_id = None;
        (
            state.cancelled,
            state.finished,
            state.interval,
            state.device_code.clone(),
            state.client_id.clone(),
            state.deadline,
        )
    };
    if cancelled || finished {
        return;
    }
    if Instant::now() >= deadline {
        finish_github_sign_in_error(session, reload, "GitHub sign-in expired");
        return;
    }
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id);
    match client.exchange_device_code(&transport, &device_code) {
        Ok(github::PollStatus::Pending) => {
            schedule_github_poll(
                Rc::clone(session),
                reload.clone(),
                github_poll_delay(interval),
            );
        }
        Ok(github::PollStatus::SlowDown { extra_seconds }) => {
            let next = interval.saturating_add(extra_seconds).max(1);
            session.borrow_mut().interval = next;
            schedule_github_poll(Rc::clone(session), reload.clone(), github_poll_delay(next));
        }
        Ok(github::PollStatus::Success(tokens)) => {
            if session.borrow().cancelled || session.borrow().finished {
                return;
            }
            finish_github_sign_in_success(session, reload, tokens);
        }
        Ok(github::PollStatus::Denied) => {
            finish_github_sign_in_error(session, reload, "GitHub sign-in was denied");
        }
        Ok(github::PollStatus::Expired) => {
            finish_github_sign_in_error(session, reload, "GitHub sign-in expired");
        }
        Ok(github::PollStatus::DeviceFlowDisabled) => {
            finish_github_sign_in_error(session, reload, "GitHub device flow is disabled");
        }
        Ok(github::PollStatus::IncorrectDeviceCode) => {
            finish_github_sign_in_error(session, reload, "GitHub device code is incorrect");
        }
        Err(err) => finish_github_sign_in_error(session, reload, &err.to_string()),
    }
}

pub(crate) fn finish_github_sign_in_error(
    session: &Rc<RefCell<GithubSignInSession>>,
    reload: &HistoryReload,
    message: &str,
) {
    let Some(dialog) = take_github_sign_in_dialog(session) else {
        return;
    };
    reload.github_sign_in_busy.set(false);
    dialog.close();
    reload.overlay.add_toast(adw::Toast::new(message));
}

pub(crate) fn take_github_sign_in_dialog(
    session: &Rc<RefCell<GithubSignInSession>>,
) -> Option<adw::AlertDialog> {
    let mut state = session.borrow_mut();
    let mut finished = state.finished;
    let mut cancelled = state.cancelled;
    if !github_sign_in_mark_done(&mut finished, &mut cancelled) {
        return None;
    }
    state.finished = finished;
    state.cancelled = cancelled;
    if let Some(id) = state.poll_id.take() {
        id.remove();
    }
    Some(state.dialog.clone())
}

/// Mark the session finished. Caller must drop the RefCell borrow before
/// `dialog.close()` (Adw emits `response` on close).
pub(crate) fn github_sign_in_mark_done(finished: &mut bool, cancelled: &mut bool) -> bool {
    if *finished {
        return false;
    }
    *finished = true;
    *cancelled = true;
    true
}

pub(crate) fn finish_github_sign_in_success(
    session: &Rc<RefCell<GithubSignInSession>>,
    reload: &HistoryReload,
    tokens: github::TokenSet,
) {
    let Some(dialog) = take_github_sign_in_dialog(session) else {
        return;
    };
    reload.github_sign_in_busy.set(false);
    dialog.close();

    let mut store = github::LibsecretTokenStore::new();
    if let Err(err) = store.save(&tokens) {
        reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
        return;
    }
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    match client.get_user(&transport, &tokens.access_token) {
        Ok(user) => match settings::store_github_login(reload.settings.as_ref(), &user.login) {
            Ok(()) => {
                fill_account_menu(&reload.account_menu, reload.settings.as_ref());
                if reload.sidebar_mode.get() == git::SidebarMode::GitHub {
                    sync_github_home(reload);
                }
                reload.overlay.add_toast(adw::Toast::new(&format!(
                    "Signed in as {}. Refresh repositories to list them. Private repos need the App installed with All repositories.",
                    user.login
                )));
            }
            Err(err) => {
                let _ = store.delete();
                reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            }
        },
        Err(err) => {
            let _ = store.delete();
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
        }
    }
}

#[cfg(test)]
mod github_sign_in_session {
    use super::{github_sign_in_mark_done, github_sign_in_should_treat_close_as_cancel};

    #[test]
    fn t15_close_after_finish_is_not_user_cancel() {
        assert!(github_sign_in_should_treat_close_as_cancel(false));
        assert!(!github_sign_in_should_treat_close_as_cancel(true));
    }

    #[test]
    fn t15_mark_done_is_idempotent() {
        let mut finished = false;
        let mut cancelled = false;
        assert!(github_sign_in_mark_done(&mut finished, &mut cancelled));
        assert!(finished && cancelled);
        assert!(!github_sign_in_mark_done(&mut finished, &mut cancelled));
    }

    #[test]
    fn t15_nested_borrow_after_mark_does_not_panic() {
        use std::cell::RefCell;
        let session = RefCell::new((false, false));
        let should_close = {
            let mut state = session.borrow_mut();
            let mut finished = state.0;
            let mut cancelled = state.1;
            let ok = github_sign_in_mark_done(&mut finished, &mut cancelled);
            state.0 = finished;
            state.1 = cancelled;
            ok
        };
        assert!(should_close);
        let nested = session.try_borrow_mut().expect("borrow after mark");
        assert!(!github_sign_in_should_treat_close_as_cancel(nested.0));
    }
}
