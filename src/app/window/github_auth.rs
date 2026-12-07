//! github auth helpers for the window shell.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use super::*;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::settings::{self};
use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;

use super::session::HistoryReload;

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

pub(crate) fn start_github_sign_in(reload: &HistoryReload) {
    if reload.github_sign_in_busy.get() {
        return;
    }
    if !settings::github_account_enabled(reload.settings.as_ref()) {
        reload.post_toast(adw::Toast::new("GitHub Account is off."));
        return;
    }
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    if client_id.is_empty() {
        reload.post_toast(adw::Toast::new("GitHub sign-in is not available."));
        return;
    }
    reload.github_sign_in_busy.set(true);
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id.clone());
    let device = match client.request_device_code(&transport) {
        Ok(device) => device,
        Err(err) => {
            reload.github_sign_in_busy.set(false);
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };

    let code = github_device_code_row(&device.user_code);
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

/// Code block for the device `user_code`. Copy writes that code only.
fn github_device_code_row(user_code: &str) -> gtk::Box {
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    row.add_css_class("github-sign-code");
    row.set_halign(gtk::Align::Center);
    let label = gtk::Label::builder()
        .label(user_code)
        .selectable(true)
        .css_classes(["monospace", "title-1", "github-sign-code-text"])
        .halign(gtk::Align::Start)
        .hexpand(true)
        .build();
    row.append(&label);
    row.append(&github_device_copy_button(user_code));
    row
}

fn github_device_copy_button(user_code: &str) -> gtk::Button {
    let payload = Rc::new(user_code.to_string());
    let icon = gtk::Image::from_icon_name(github::github_device_code_copy_icon());
    icon.set_pixel_size(16);
    let copied = gtk::Label::builder()
        .label("Copied")
        .css_classes(["github-sign-copied"])
        .build();
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(200)
        .build();
    stack.add_named(&icon, Some("copy"));
    stack.add_named(&copied, Some("copied"));
    stack.set_visible_child_name("copy");
    let button = gtk::Button::builder()
        .child(&stack)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .tooltip_text("Copy")
        .css_classes(["flat", "github-sign-copy"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Copy")]);
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    button.connect_clicked(clone!(
        #[strong]
        payload,
        #[strong]
        pending,
        #[weak]
        stack,
        #[weak]
        button,
        move |_| {
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(payload.as_str());
            }
            stack.set_visible_child_name("copied");
            button.add_css_class("copied");
            button.set_tooltip_text(Some("Copied"));
            button.update_property(&[gtk::accessible::Property::Label("Copied")]);
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_clear = pending.clone();
            let id = glib::timeout_add_local_once(
                Duration::from_millis(1600),
                clone!(
                    #[weak]
                    stack,
                    #[weak]
                    button,
                    move || {
                        pending_clear.replace(None);
                        stack.set_visible_child_name("copy");
                        button.remove_css_class("copied");
                        button.set_tooltip_text(Some("Copy"));
                        button.update_property(&[gtk::accessible::Property::Label("Copy")]);
                    }
                ),
            );
            pending.replace(Some(id));
        }
    ));
    button
}

fn start_github_cache_warmup(reload: &HistoryReload, login: &str, access_token: &str) {
    if !github::github_list_repos_is_allowed(github::GithubNetworkReason::SignIn) {
        return;
    }
    let workdir = github_repos_cache_workdirs(reload).into_iter().next();
    let open_repo = reload
        .opened_repo
        .borrow()
        .as_ref()
        .and_then(|path| library_github_ref(path));
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let login = login.to_string();
    let login_done = login.clone();
    let access_token = access_token.to_string();
    let logo = gtk::Image::from_icon_name("github-symbolic");
    logo.set_pixel_size(crate::worktree::data::REPO_ICON_CATALOG_PX as i32);
    logo.add_css_class("change-github-account-logo");
    logo.set_halign(gtk::Align::Center);
    let status = gtk::Label::builder()
        .label(github::github_warmup_label(0, 0, Duration::ZERO))
        .wrap(true)
        .justify(gtk::Justification::Center)
        .halign(gtk::Align::Center)
        .hexpand(true)
        .build();
    let bar = gtk::ProgressBar::builder()
        .fraction(0.0)
        .hexpand(true)
        .build();
    let body = gtk::Box::new(gtk::Orientation::Vertical, 16);
    body.set_margin_top(24);
    body.set_margin_bottom(24);
    body.set_margin_start(24);
    body.set_margin_end(24);
    body.append(&logo);
    body.append(&status);
    body.append(&bar);
    let header = adw::HeaderBar::new();
    header.set_show_end_title_buttons(true);
    header.set_title_widget(Some(&adw::WindowTitle::new("Preparing GitHub", "")));
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&body));
    let pages = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(280)
        .interpolate_size(false)
        .vexpand(true)
        .hexpand(true)
        .build();
    pages.add_named(&view, Some("preparing"));
    pages.set_visible_child_name("preparing");
    let dialog = adw::Dialog::builder()
        .title("Preparing GitHub")
        .content_width(GITHUB_CATALOG_SPLIT_WIDTH)
        .content_height(GITHUB_CATALOG_DIALOG_HEIGHT)
        .follows_content_size(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .child(&pages)
        .build();
    super::library_picker::apply_github_catalog_dialog_size(&dialog);
    dialog.present(Some(&reload.overlay));
    let started = Instant::now();
    let (tx, rx) = std::sync::mpsc::channel::<(usize, usize, bool)>();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let _ = tx.send((0, 1, false));
        let listed = client.list_user_repos(&transport, &access_token);
        let Ok(list) = listed else {
            let _ = tx.send((1, 1, true));
            return;
        };
        if let Some(root) = workdir.as_ref() {
            let _ = github::store_github_repos_cache(root, &login, &list);
        }
        let total = 1 + list.repos.len();
        let _ = tx.send((1, total, false));
        let mut abouts = std::collections::HashMap::new();
        for (index, repo) in list.repos.iter().enumerate() {
            let target = github::GithubRepoRef {
                owner: repo.owner.clone(),
                name: repo.name.clone(),
            };
            if github::github_get_repo_about_is_allowed(github::GithubNetworkReason::SignIn) {
                if let Ok(about) = client.get_repo_about(&transport, &access_token, &target) {
                    if open_repo
                        .as_ref()
                        .is_some_and(|open| open.owner == target.owner && open.name == target.name)
                    {
                        if let Some(root) = workdir.as_ref() {
                            let _ = github::store_repo_about_cache(root, &target, &about);
                        }
                    }
                    abouts.insert(repo.slug().to_ascii_lowercase(), about);
                }
            }
            let _ = tx.send((2 + index, total, false));
        }
        if let Some(root) = workdir.as_ref() {
            let _ = github::store_github_catalog_about_cache(root, &login, &abouts);
        }
        let _ = tx.send((total, total, true));
    });
    let rx = std::cell::RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            #[strong]
            dialog,
            #[strong]
            status,
            #[strong]
            bar,
            move || match rx.borrow_mut().try_recv() {
                Ok((done, total, finished)) => {
                    bar.set_fraction(github::github_warmup_fraction(done, total));
                    status.set_text(&github::github_warmup_label(done, total, started.elapsed()));
                    if finished {
                        *reload.github_repos.borrow_mut() = Vec::new();
                        hydrate_github_repos_from_disk(&reload);
                        let repos = reload.github_repos.borrow().clone();
                        adopt_listed_push_clones(&reload, &repos);
                        fill_library(&reload);
                        let reveal = reload.github_reveal_catalog_after_warmup.get();
                        reload.github_reveal_catalog_after_warmup.set(false);
                        if reveal && dialog.is_visible() {
                            reload.github_repos_network_ok.set(true);
                            present_github_catalog_in(&reload, Some(dialog.clone()));
                        } else {
                            dialog.close();
                        }
                        reload.post_toast(adw::Toast::new(&format!("Signed in as {login_done}.")));
                        glib::ControlFlow::Break
                    } else {
                        glib::ControlFlow::Continue
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    dialog.close();
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

/// Clickable invalid-session notice. Opens Repository Center, which offers the repair.
pub(crate) fn present_github_session_invalid(reload: &HistoryReload, message: &str) {
    reload.github_sign_in_repair.set(true);
    sync_github_fix_sign_in_button(reload);
    let label = gtk::Label::builder()
        .label(message)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .build();
    let open = gtk::Button::builder()
        .child(&label)
        .has_frame(false)
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .css_classes(["flat", "github-session-invalid-toast"])
        .build();
    open.update_property(&[gtk::accessible::Property::Label(message)]);
    let toast = adw::Toast::new(message);
    toast.set_custom_title(Some(&open));
    toast.set_timeout(0);
    let toast_click = toast.clone();
    open.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            toast_click.dismiss();
            present_github_catalog(&reload);
        }
    ));
    reload.post_toast(toast);
}

pub(crate) fn sync_github_fix_sign_in_button(reload: &HistoryReload) {
    let show = reload.github_sign_in_repair.get();
    if let Some(pane) = reload.github_catalog_pane.borrow().as_ref() {
        pane.fix_sign_in.set_visible(show);
    }
}

/// Advise sign-out, then open the device-code dialog. Same alert sizing as sign-in.
pub(crate) fn present_github_fix_sign_in(reload: &HistoryReload, parent: &impl IsA<gtk::Widget>) {
    let dialog = adw::AlertDialog::builder()
        .heading(github::AccountChrome::GITHUB_FIX_SIGN_IN_HEADING)
        .body(github::AccountChrome::GITHUB_FIX_SIGN_IN_BODY)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("repair", github::AccountChrome::GITHUB_FIX_SIGN_IN_CONFIRM);
    dialog.set_response_appearance("repair", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("repair"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "repair" {
                    return;
                }
                if apply_github_sign_out(&reload, false) {
                    start_github_sign_in(&reload);
                }
            }
        ),
    );
    dialog.present(Some(parent));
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
                            reload.post_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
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
    reload.github_reveal_catalog_after_warmup.set(false);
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
    let transport = crate::host::linux::common::github::Soup3Transport::new();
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
    reload.github_reveal_catalog_after_warmup.set(false);
    dialog.close();
    reload.post_toast(adw::Toast::new(message));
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

    let mut store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let mut tokens = tokens;
    github::stamp_token_deadlines(&mut tokens, github::unix_now());
    if let Err(err) = store.save(&tokens) {
        reload.post_toast(adw::Toast::new(&err.to_string()));
        return;
    }
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
    );
    match client.get_user(&transport, &tokens.access_token) {
        Ok(user) => match settings::store_github_login(reload.settings.as_ref(), &user.login) {
            Ok(()) => {
                reload.github_token_saved.set(true);
                reload.github_sign_in_repair.set(false);
                sync_github_fix_sign_in_button(reload);
                fill_account_menu(
                    &reload.account_menu,
                    reload.settings.as_ref(),
                    reload.github_token_saved.get(),
                );
                let signed_in = github::github_signed_in(true, &user.login);
                sync_github_catalog_chrome(reload, signed_in);
                if reload.sidebar_mode.get() == git::SidebarMode::GitHub {
                    sync_github_home(reload);
                }
                start_github_cache_warmup(reload, &user.login, &tokens.access_token);
            }
            Err(err) => {
                let _ = store.delete();
                reload.github_token_saved.set(false);
                reload.post_toast(adw::Toast::new(&err.to_string()));
            }
        },
        Err(err) => {
            let _ = store.delete();
            reload.github_token_saved.set(false);
            reload.post_toast(adw::Toast::new(&err.to_string()));
        }
    }
}

#[cfg(test)]
mod github_sign_in_session {
    use super::{github_sign_in_mark_done, github_sign_in_should_treat_close_as_cancel};

    #[test]
    fn session_invalid_repair_uses_one_dialog_size() {
        const AUTH: &str = include_str!("github_auth.rs");
        const HOME: &str = include_str!("github_home.rs");
        const PICKER: &str = include_str!("library_picker.rs");
        let sign_in = AUTH
            .find("heading(\"Sign in with GitHub\")")
            .expect("sign-in heading");
        let sign_in_end = AUTH[sign_in..]
            .find("dialog.add_response(\"cancel\", \"Cancel\")")
            .expect("sign-in responses");
        let sign_in_body = &AUTH[sign_in..sign_in + sign_in_end];
        assert!(!sign_in_body.contains("content_width"));
        assert!(!sign_in_body.contains("content_height"));
        assert!(!sign_in_body.contains("follows_content_size"));
        let fix = AUTH
            .find("fn present_github_fix_sign_in")
            .expect("fix dialog");
        let fix_end = AUTH[fix..]
            .find("fn open_github_verification")
            .expect("after fix dialog");
        let fix_body = &AUTH[fix..fix + fix_end];
        assert!(!fix_body.contains("content_width"));
        assert!(!fix_body.contains("content_height"));
        assert!(!fix_body.contains("follows_content_size"));
        assert!(AUTH.contains("set_custom_title"));
        assert!(AUTH.contains("present_github_catalog"));
        assert!(HOME.contains("present_github_session_invalid"));
        assert!(PICKER.contains("header.pack_start(&fix_sign_in)"));
        assert!(PICKER.contains("header.pack_start(&refresh)"));
        assert!(PICKER.contains("header.pack_start(&clone_header)"));
        let refresh_at = PICKER
            .find("header.pack_start(&refresh)")
            .expect("refresh packed");
        let clone_at = PICKER
            .find("header.pack_start(&clone_header)")
            .expect("clone packed");
        let fix_at = PICKER
            .find("header.pack_start(&fix_sign_in)")
            .expect("fix packed");
        assert!(
            refresh_at < clone_at && clone_at < fix_at,
            "Clone sits between Refresh and Fix sign-in"
        );
        assert!(PICKER.contains("present_github_fix_sign_in"));
    }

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
