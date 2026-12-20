//! github home helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{ButtonExt, Cast, TextBufferExt, TextViewExt, WidgetExt};

use super::*;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::identity::APP_ICON;
use crate::library;
use crate::recents;
use crate::settings::{self};

use super::session::{GitHubHomePane, HistoryReload};

pub(crate) use crate::github::repo_path::github_repo_for_path;

/// One About-row count. The icon stays dim. The number stays visible at 0.
fn about_count_pair(icon_name: &str, tooltip: &str) -> (gtk::Box, gtk::Label) {
    let icon = gtk::Image::builder()
        .icon_name(icon_name)
        .pixel_size(18)
        .valign(gtk::Align::Center)
        .css_classes(["dim-label", "change-github-about-mark"])
        .tooltip_text(tooltip)
        .build();
    icon.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    let count = gtk::Label::builder()
        .label("0")
        .valign(gtk::Align::Center)
        .xalign(0.0)
        .css_classes(["caption", "change-github-about-count"])
        .tooltip_text(tooltip)
        .build();
    count.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    let pair = gtk::Box::new(gtk::Orientation::Horizontal, 2);
    pair.set_valign(gtk::Align::Center);
    pair.append(&icon);
    pair.append(&count);
    (pair, count)
}

fn about_count_dot() -> gtk::Label {
    gtk::Label::builder()
        .label("·")
        .valign(gtk::Align::Center)
        .css_classes(["dim-label", "caption"])
        .build()
}

pub(crate) fn github_home_action_button(label: &str, action: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .action_name(action)
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build()
}

pub(crate) fn build_github_home_pane() -> GitHubHomePane {
    let sign_in = gtk::Button::builder()
        .label(github::AccountChrome::SIGN_IN_LABEL)
        .action_name("win.github-sign-in")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let open_repo = github_home_action_button("Open on GitHub", "win.github-open-repo");
    let compare = github_home_action_button("Compare", "win.github-compare");
    let new_pr = github_home_action_button("Open pull request", "win.github-new-pr");
    let refresh_repos =
        github_home_action_button("Refresh repositories", "win.github-refresh-repos");
    refresh_repos.set_visible(false);
    let create_repo = github_home_action_button("Create repository", "win.github-create-repo");
    create_repo.set_visible(false);
    let refresh_pulls =
        github_home_action_button("Refresh pull requests", "win.github-refresh-pulls");
    refresh_pulls.set_visible(false);
    let refresh_issues = github_home_action_button("Refresh issues", "win.github-refresh-issues");
    refresh_issues.set_visible(false);
    let open_pull = github_home_action_button("Open in browser", "win.github-open-pull");
    open_pull.set_visible(false);
    let page_actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page_actions.set_halign(gtk::Align::Center);
    page_actions.append(&sign_in);
    page_actions.append(&open_repo);
    page_actions.append(&compare);
    page_actions.append(&new_pr);
    page_actions.append(&refresh_repos);
    page_actions.append(&create_repo);
    page_actions.append(&refresh_pulls);
    page_actions.append(&refresh_issues);
    page_actions.append(&open_pull);
    let content = adw::StatusPage::builder()
        .title(github::AccountChrome::SIGN_IN_LABEL)
        .icon_name("web-browser-symbolic")
        .build();
    content.set_child(Some(&page_actions));
    let panel = super::repo_panel::build_repo_panel_chrome();
    let publish_push = panel.primary.clone();
    let check_spin = panel.check_spin.clone();
    let publish_progress = panel.progress.clone();
    let cover_sign_in = panel.sign_in.clone();
    let about_editor = build_github_about_editor();
    let about_edit = about_editor.button.clone();
    let about_cancel = about_editor.cancel.clone();
    let about_source_info = about_editor.source_info.clone();
    let about_text = about_editor.view.clone();
    let about_stars = about_editor.stars.clone();
    let about_watching = about_editor.watching.clone();
    let about_forks = about_editor.forks.clone();
    let about_box = about_editor.root.clone();
    about_box.set_halign(gtk::Align::Fill);
    about_box.set_hexpand(true);
    about_box.add_css_class("change-github-about-box");
    let card = super::repo_card::build_repo_card(&about_box);
    let repo_kind = card.kind.clone();
    let account_title = card.title.clone();
    account_title.set_text("");
    repo_kind.set_text("");
    let account_actions = card.actions.clone();
    let account_logo = card.logo.clone();
    let account_logo_button = card.logo_button.clone();
    let account_icon_menu = card.icon_menu.clone();
    let account_freshness = card.archive.clone();
    let account_page = card.root.clone();
    account_page.set_valign(gtk::Align::Start);
    account_page.set_halign(gtk::Align::Fill);
    account_page.set_hexpand(true);
    account_page.set_vexpand(true);
    account_page.add_css_class("github-account-page");
    super::repo_card::place_repo_card_page(
        &account_page,
        super::repo_card::RepoCardSlot::Management,
    );
    super::repo_panel::mount_repo_panel(&account_actions, &panel);
    let account_scroll = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .css_classes(["github-account-scroll"])
        .child(&account_page)
        .build();
    super::repo_card::apply_repo_card_scroll(&account_scroll);
    let login_label = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["heading"])
        .visible(false)
        .build();
    let repo_label = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let repos_heading = gtk::Label::builder()
        .label(github::AccountChrome::GITHUB_CENTER)
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .visible(false)
        .build();
    let repos_empty = gtk::Label::builder()
        .label("Refresh to list repositories on GitHub.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let repos_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let repos_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    repos_scroll.set_child(Some(&repos_list));
    let pulls_heading = gtk::Button::builder()
        .label("Pull requests")
        .halign(gtk::Align::Start)
        .has_frame(false)
        .css_classes(["flat", "heading"])
        .visible(false)
        .build();
    let pulls_empty = gtk::Label::builder()
        .label("Refresh to list pull requests for this repository.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let pulls_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let pulls_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    pulls_scroll.set_child(Some(&pulls_list));
    let issues_heading = gtk::Button::builder()
        .label("Issues")
        .halign(gtk::Align::Start)
        .has_frame(false)
        .css_classes(["flat", "heading"])
        .visible(false)
        .build();
    let issues_empty = gtk::Label::builder()
        .label("Refresh to list issues for this repository.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let issues_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let issues_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    issues_scroll.set_child(Some(&issues_list));
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sidebar.set_vexpand(true);
    sidebar.set_margin_start(12);
    sidebar.set_margin_end(12);
    sidebar.set_margin_top(12);
    sidebar.append(&login_label);
    sidebar.append(&repo_label);
    sidebar.append(&repos_heading);
    sidebar.append(&repos_empty);
    sidebar.append(&repos_scroll);
    sidebar.append(&pulls_heading);
    sidebar.append(&pulls_empty);
    sidebar.append(&pulls_scroll);
    sidebar.append(&issues_heading);
    sidebar.append(&issues_empty);
    sidebar.append(&issues_scroll);
    let account_archive_menu = account_freshness.menu.clone();
    GitHubHomePane {
        content,
        sidebar,
        account_page,
        account_scroll,
        account_title,
        account_logo,
        account_logo_button,
        account_icon_menu,
        account_freshness,
        stored_freshness: Rc::new(RefCell::new(None)),
        account_archive_menu,
        panel,
        about_spin: about_editor.spin.clone(),
        publish_push,
        check_spin,
        sync_catalog_need: Rc::new(RefCell::new(None)),
        sync_check_gen: Rc::new(Cell::new(0)),
        sync_check_inflight: Rc::new(Cell::new(false)),
        sync_checked_path: Rc::new(RefCell::new(None)),
        publish_progress,
        about_box,
        repo_kind,
        about_text,
        about_edit,
        about_cancel,
        about_source_info,
        about_stars,
        about_watching,
        about_forks,
        sign_in,
        cover_sign_in,
        login_label,
        repo_label,
        open_repo,
        compare,
        new_pr,
        refresh_repos,
        create_repo,
        repos_heading,
        repos_empty,
        repos_list,
        refresh_pulls,
        open_pull,
        pulls_heading,
        pulls_empty,
        pulls_list,
        refresh_issues,
        issues_heading,
        issues_empty,
        issues_list,
    }
}

pub(crate) fn github_home_repo(reload: &HistoryReload) -> Option<github::GithubRepoRef> {
    let path = reload.opened_repo.borrow();
    github_repo_for_path(path.as_ref()?)
}

pub(crate) fn github_home_base_head(reload: &HistoryReload) -> (Option<String>, Option<String>) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return (None, None);
    };
    let status = git::load_status(&path).ok();
    let head = status.as_ref().and_then(|status| {
        if status.detached || status.unborn {
            None
        } else {
            status.branch.clone()
        }
    });
    let branches = git::load_local_branches(&path).unwrap_or_else(|_| Vec::new());
    let base = git::primary_branch(&branches)
        .or(branches.first())
        .map(|branch| branch.name.clone());
    (base, head)
}

#[derive(Clone, Copy)]
pub(crate) enum GithubBrowserKind {
    Open,
    Compare,
    NewPullRequest,
}

pub(crate) fn sync_github_browser_actions(
    reload: &HistoryReload,
    chrome: github::GithubBrowserChrome,
) {
    reload.github_open_repo.set_enabled(chrome.show_open);
    reload.github_compare.set_enabled(chrome.show_compare);
    reload.github_new_pr.set_enabled(chrome.show_new_pr);
    reload.github_home.open_repo.set_visible(chrome.show_open);
    reload.github_home.compare.set_visible(chrome.show_compare);
    reload.github_home.new_pr.set_visible(chrome.show_new_pr);
}

pub(crate) fn launch_github_browser_action(reload: &HistoryReload, kind: GithubBrowserKind) {
    let Some(repo) = github_home_repo(reload) else {
        reload.post_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let (base, head) = github_home_base_head(reload);
    let built = match kind {
        GithubBrowserKind::Open => github::github_repo_page_url(&repo),
        GithubBrowserKind::Compare => match (base.as_deref(), head.as_deref()) {
            (Some(base), Some(head)) => github::github_compare_url(&repo, base, head),
            _ => Err(github::GitHubError::InvalidBrowserUri(String::new())),
        },
        GithubBrowserKind::NewPullRequest => match (base.as_deref(), head.as_deref()) {
            (Some(base), Some(head)) => github::github_new_pull_request_url(&repo, base, head),
            _ => Err(github::GitHubError::InvalidBrowserUri(String::new())),
        },
    };
    match built {
        Ok(uri) => match github::github_browser_uri_to_open(&uri, &repo) {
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
        },
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
    }
}

pub(crate) fn sync_github_home(reload: &HistoryReload) {
    let stored_login = settings::load_github_login(reload.settings.as_ref());
    let login = if super::library_picker::catalog_signed_in(reload) {
        stored_login
    } else {
        String::new()
    };
    let repo = github_home_repo(reload);
    let (base, head) = github_home_base_head(reload);
    let chrome = github::github_browser_chrome(repo.as_ref(), base.as_deref(), head.as_deref());
    if github::github_mode_enter_uses_transport() {
        return;
    }
    sync_github_browser_actions(reload, chrome);
    if let (Some(base), Some(head)) = (base.as_deref(), head.as_deref()) {
        if chrome.show_compare {
            reload
                .github_home
                .compare
                .set_label(&format!("Compare {head} with {base}"));
        }
    }
    let repo_line = repo
        .as_ref()
        .map(|repo| format!("This repository is {} on github.com.", repo.slug()));
    match github::github_home_copy(&login, repo.as_ref()) {
        github::GitHubHomeCopy::SignedOut {
            title,
            description,
            action,
        } => {
            reload.github_home.content.set_title(&title);
            reload
                .github_home
                .content
                .set_description(Some(&description));
            reload.github_home.sign_in.set_label(&action);
            reload.github_home.sign_in.set_visible(true);
            clear_github_about(reload);
            sync_github_about_chrome(reload, false);
            reload.github_home.login_label.set_visible(false);
            if let Some(line) = repo_line {
                reload.github_home.repo_label.set_text(&line);
                reload.github_home.repo_label.set_visible(true);
            } else {
                reload.github_home.repo_label.set_visible(false);
            }
            sync_github_clone_chrome(reload, false);
            sync_github_pulls_chrome(reload, false);
            sync_github_issues_chrome(reload, false);
        }
        github::GitHubHomeCopy::SignedIn { title, description } => {
            reload.github_home.content.set_title(&title);
            reload
                .github_home
                .content
                .set_description(Some(&description));
            reload.github_home.sign_in.set_visible(false);
            reload.github_home.login_label.set_text(&title);
            reload.github_home.login_label.set_visible(true);
            reload.github_home.repo_label.set_text(&description);
            reload.github_home.repo_label.set_visible(true);
            sync_github_clone_chrome(reload, true);
            sync_github_pulls_chrome(reload, true);
            sync_github_issues_chrome(reload, true);
            sync_github_about_chrome(reload, true);
        }
    }
    paint_github_pull_detail(reload);
    sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
}

/// Cover open / Ctrl+Shift+G. Not GitHub tab enter (ModeEnter).
pub(crate) fn refresh_github_sync_check(reload: &HistoryReload) {
    refresh_github_sync_check_now(reload, false);
}

/// `force` is Repository Center Refresh: run again even if this worktree was already checked.
pub(crate) fn refresh_github_sync_check_now(reload: &HistoryReload, force: bool) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_sync_check_is_allowed(github::GithubNetworkReason::FirstEnter) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    if crate::worktree::clone_record::read_clone_state(&path).is_some_and(|s| !s.linked) {
        return;
    }
    let is_linked_clone =
        crate::worktree::clone_record::read_clone_state(&path).is_some_and(|state| state.linked);
    let login = settings::load_github_login(reload.settings.as_ref());
    if login.trim().is_empty() && !is_linked_clone {
        return;
    }
    let (_publish, need, _ahead, _behind) =
        github_account_sync_facts(reload, reload.changes.last.borrow().as_ref());
    if need == github::GithubSyncNeed::CreateAndPush {
        return;
    }
    if !force
        && reload
            .github_home
            .sync_checked_path
            .borrow()
            .as_ref()
            .is_some_and(|checked| checked == &path)
    {
        return;
    }
    if !force && reload.github_home.sync_check_inflight.get() {
        return;
    }
    let remotes = git::list_remotes(&path).unwrap_or_default();
    let url = git::default_remote_name(&remotes)
        .and_then(|name| {
            remotes
                .iter()
                .find(|remote| remote.name == name)
                .map(|remote| remote.url.clone())
        })
        .unwrap_or_default();
    let gen = reload.github_home.sync_check_gen.get().saturating_add(1);
    reload.github_home.sync_check_gen.set(gen);
    reload.github_home.sync_check_inflight.set(true);
    sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
    let (tx, rx) = mpsc::channel();
    let failed_path = path.clone();
    std::thread::spawn(move || {
        let result = if is_linked_clone {
            git::catalog_sync_facts_counted(&path, None).map_err(|err| err.to_string())
        } else {
            run_with_github_https_auth(&url, github::GithubNetworkReason::UserAction, |auth| {
                git::catalog_sync_facts_counted(&path, auth).map_err(|err| err.to_string())
            })
            .map_err(|err| github_https_failure_text(&err))
        };
        let _ = tx.send((path, result));
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((path, result)) => {
                    apply_github_sync_check(&reload, gen, path, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    apply_github_sync_check(
                        &reload,
                        gen,
                        failed_path.clone(),
                        Err("Could not check for commits to pull.".to_string()),
                    );
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn apply_github_sync_check(
    reload: &HistoryReload,
    gen: u64,
    path: PathBuf,
    result: Result<git::CatalogSyncFacts, String>,
) {
    if gen != reload.github_home.sync_check_gen.get() {
        return;
    }
    reload.github_home.sync_check_inflight.set(false);
    match result {
        Ok(facts) if reload.opened_repo.borrow().as_deref() == Some(path.as_path()) => {
            reload.github_unreachable_clones.borrow_mut().remove(&path);
            reload
                .github_catalog_sync_facts
                .borrow_mut()
                .insert(path.clone(), facts);
            reload
                .github_catalog_sync_checked
                .borrow_mut()
                .insert(path.clone());
            *reload.github_home.sync_catalog_need.borrow_mut() = Some((path.clone(), facts.need));
            *reload.github_home.sync_checked_path.borrow_mut() = Some(path.clone());
            paint_catalog_pull_push_if_open(reload, &path);
        }
        Err(err) => {
            if crate::worktree::clone_record::read_clone_state(&path)
                .is_some_and(|state| state.linked)
            {
                reload
                    .github_unreachable_clones
                    .borrow_mut()
                    .insert(path.clone());
            }
            if reload.github_home.sync_checked_path.borrow().as_deref() == Some(path.as_path()) {
                reload.github_home.sync_checked_path.borrow_mut().take();
            }
            reload
                .github_catalog_sync_checked
                .borrow_mut()
                .remove(&path);
            let _ = present_if_github_session_error(reload, &err);
        }
        _ => {}
    }
    sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
}

pub(crate) fn clear_github_about(reload: &HistoryReload) {
    reload.github_about.borrow_mut().take();
    reload.github_about_loaded.set(false);
    reload.github_about_fetched.set(false);
    reload.github_about_inflight.set(false);
    reload
        .github_about_fetch_gen
        .set(reload.github_about_fetch_gen.get().wrapping_add(1));
    *reload.github_about_repo.borrow_mut() = None;
    paint_github_about(reload, false);
}

fn hydrate_github_about(reload: &HistoryReload, repo: &github::GithubRepoRef) {
    if reload.github_about_loaded.get() {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(about) = github::load_repo_about_cache(&path, repo) else {
        return;
    };
    *reload.github_about.borrow_mut() = Some(about);
    reload.github_about_loaded.set(true);
    *reload.github_about_repo.borrow_mut() = Some(repo.slug());
}

fn overlay_pending_open_about(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(text) = crate::worktree::data::pending_local_description(&path) else {
        return;
    };
    let mut slot = reload.github_about.borrow_mut();
    if let Some(about) = slot.as_mut() {
        about.description = text;
    } else {
        *slot = Some(github::GithubRepoAbout {
            description: text,
            stars: 0,
            watching: 0,
            forks: 0,
            can_push: false,
        });
        reload.github_about_loaded.set(true);
    }
}

fn persist_github_about(
    reload: &HistoryReload,
    repo: &github::GithubRepoRef,
    about: &github::GithubRepoAbout,
) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let _ = github::store_repo_about_cache(&path, repo, about);
}

pub(crate) fn sync_github_about_chrome(reload: &HistoryReload, signed_in: bool) {
    bind_github_about(reload);
    let opened_path = reload.opened_repo.borrow().clone();
    super::library_picker::sync_clone_link_menu(
        &reload.github_home.account_icon_menu,
        opened_path.as_deref(),
    );
    let clone_state = opened_path
        .as_deref()
        .and_then(crate::worktree::clone_record::read_clone_state);
    sync_clone_source_info(&reload.github_home.about_source_info, clone_state.as_ref());
    let repo = github_home_repo(reload);
    let repo_open = opened_path.is_some();
    let local = repo.is_none() && repo_open;
    let show = repo_open;
    let slug = repo.as_ref().map(github::GithubRepoRef::slug);
    let stale = slug.as_deref() != reload.github_about_repo.borrow().as_deref();
    if !show || stale {
        if github_about_is_editing(&reload.github_home.about_text) {
            github_about_show_read(
                &reload.github_home.about_text,
                &reload.github_home.about_edit,
                &reload.github_home.about_cancel,
            );
        }
        reload.github_about.borrow_mut().take();
        reload.github_about_loaded.set(false);
        reload.github_about_fetched.set(false);
        reload.github_about_inflight.set(false);
        reload
            .github_about_fetch_gen
            .set(reload.github_about_fetch_gen.get().wrapping_add(1));
        *reload.github_about_repo.borrow_mut() = slug.clone();
    }
    if let Some(repo) = repo.as_ref() {
        if show {
            hydrate_github_about(reload, repo);
            overlay_pending_open_about(reload);
            if !reload.github_about_loaded.get() {
                let description = opened_path
                    .as_deref()
                    .and_then(crate::worktree::data::load_local_about)
                    .unwrap_or_default();
                *reload.github_about.borrow_mut() = Some(github::GithubRepoAbout {
                    description,
                    stars: 0,
                    watching: 0,
                    forks: 0,
                    can_push: false,
                });
                reload.github_about_loaded.set(true);
            }
        }
    } else if local {
        if let Some(state) = clone_state.as_ref() {
            hydrate_github_about(reload, &state.record.source);
        }
        if !reload.github_about_loaded.get() {
            let description = opened_path
                .as_deref()
                .and_then(crate::worktree::data::load_local_about)
                .unwrap_or_default();
            *reload.github_about.borrow_mut() = Some(github::GithubRepoAbout {
                description,
                stars: 0,
                watching: 0,
                forks: 0,
                can_push: false,
            });
            reload.github_about_loaded.set(true);
        }
    }
    if let (Some(path), Some(state)) = (opened_path.as_deref(), clone_state.as_ref()) {
        if show {
            let cached = reload.github_about.borrow().clone();
            let about = super::library_picker::clone_record_about(path, state, cached);
            *reload.github_about.borrow_mut() = Some(about);
            reload.github_about_loaded.set(true);
        }
    }
    paint_github_repo_kind(reload, show);
    paint_account_title(reload);
    paint_github_about(reload, show);
    if show && signed_in && repo.is_some() && github_account_view_open(reload) {
        refresh_github_about(reload, github::GithubNetworkReason::FirstEnter);
    }
}

fn paint_github_account_logo(reload: &HistoryReload, linked: bool) {
    let painted = reload.opened_repo.borrow().as_ref().is_some_and(|workdir| {
        paint_repo_icon(
            &reload.github_home.account_logo,
            workdir,
            super::repo_card::REPO_CARD_LOGO_PX as u32,
        )
    });
    if !painted {
        let icon = if linked { "github-symbolic" } else { APP_ICON };
        reload.github_home.account_logo.set_icon_name(Some(icon));
    }
    let label = if linked { "GitHub" } else { "Git Manager" };
    reload
        .github_home
        .account_logo
        .update_property(&[gtk::accessible::Property::Label(label)]);
}

pub(crate) fn repaint_account_logo(reload: &HistoryReload) {
    let linked = github_home_repo(reload).is_some();
    paint_github_account_logo(reload, linked);
}

fn paint_account_title(reload: &HistoryReload) {
    let title = if let Some(repo) = github_home_repo(reload) {
        repo.slug()
    } else if let Some(path) = reload.opened_repo.borrow().as_ref() {
        recents::basename_label(path)
    } else {
        String::new()
    };
    reload.github_home.account_title.set_text(&title);
    if !title.is_empty() {
        super::files_reveal::name_show_in_files(&reload.github_home.account_icon_menu, &title);
    }
}

fn paint_github_repo_kind(reload: &HistoryReload, show: bool) {
    let linked = show && github_home_repo(reload).is_some();
    paint_github_account_logo(reload, linked);
    if !show {
        reload.github_home.repo_kind.set_text("");
        return;
    }
    let private = linked && open_repo_is_private(reload);
    reload
        .github_home
        .repo_kind
        .set_text(&github::github_open_repo_designation(linked, private));
}

fn open_repo_is_private(reload: &HistoryReload) -> bool {
    let Some(repo) = github_home_repo(reload) else {
        return false;
    };
    reload.github_repos.borrow().iter().any(|row| {
        row.owner.eq_ignore_ascii_case(&repo.owner)
            && row.name.eq_ignore_ascii_case(&repo.name)
            && row.private
    })
}

fn paint_github_about_text(reload: &HistoryReload, description: &str) {
    if github_about_is_editing(&reload.github_home.about_text) {
        return;
    }
    paint_about_readout(&reload.github_home.about_text, description);
}

pub(crate) fn paint_github_about(reload: &HistoryReload, show: bool) {
    let is_clone = reload
        .opened_repo
        .borrow()
        .as_deref()
        .and_then(crate::worktree::clone_record::read_clone_state)
        .is_some();
    reload
        .github_home
        .about_edit
        .set_sensitive(show && !is_clone);
    reload.github_home.about_edit.set_visible(show && !is_clone);
    if !show {
        paint_github_about_text(reload, "");
        reload.github_home.about_stars.set_text("0");
        reload.github_home.about_watching.set_text("0");
        reload.github_home.about_forks.set_text("0");
        return;
    }
    let about = reload.github_about.borrow().clone();
    let Some(about) = about else {
        paint_github_about_text(reload, "");
        reload.github_home.about_stars.set_text("0");
        reload.github_home.about_watching.set_text("0");
        reload.github_home.about_forks.set_text("0");
        return;
    };
    paint_github_about_text(reload, &about.description);
    reload
        .github_home
        .about_stars
        .set_text(&about.stars.to_string());
    reload
        .github_home
        .about_watching
        .set_text(&about.watching.to_string());
    reload
        .github_home
        .about_forks
        .set_text(&about.forks.to_string());
}

pub(crate) fn refresh_github_about(reload: &HistoryReload, reason: github::GithubNetworkReason) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_get_repo_about_is_allowed(reason) {
        return;
    }
    let Some(repo) = github_home_repo(reload) else {
        paint_github_about(reload, false);
        return;
    };
    hydrate_github_about(reload, &repo);
    paint_github_about(reload, true);
    if reason == github::GithubNetworkReason::FirstEnter && reload.github_about_fetched.get() {
        return;
    }
    if reload.github_about_inflight.get() {
        return;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.post_toast(adw::Toast::new("Sign in with GitHub to load About."));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let access_token = tokens.access_token;
    let slug = repo.slug();
    let gen = reload.github_about_fetch_gen.get();
    reload.github_about_inflight.set(true);
    sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let result = client.get_repo_about(&transport, &access_token, &repo);
        let _ = tx.send(result);
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok(result) => {
                    apply_github_about_fetch(&reload, gen, &slug, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if gen == reload.github_about_fetch_gen.get() {
                        reload.github_about_inflight.set(false);
                        sync_github_publish_bar(&reload, reload.changes.last.borrow().as_ref());
                    }
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn apply_github_about_fetch(
    reload: &HistoryReload,
    gen: u64,
    slug: &str,
    result: Result<github::GithubRepoAbout, github::GitHubError>,
) {
    if gen != reload.github_about_fetch_gen.get() {
        return;
    }
    reload.github_about_inflight.set(false);
    reload.github_about_fetched.set(true);
    sync_github_publish_bar(reload, reload.changes.last.borrow().as_ref());
    let Some(repo) = github_home_repo(reload) else {
        return;
    };
    if repo.slug() != slug {
        return;
    }
    match result {
        Ok(mut about) => {
            persist_github_about(reload, &repo, &about);
            if let Some(path) = reload.opened_repo.borrow().clone() {
                if let Some(text) = crate::worktree::data::pending_local_description(&path) {
                    about.description = text;
                }
            }
            let can_push = about.can_push;
            *reload.github_about.borrow_mut() = Some(about);
            reload.github_about_loaded.set(true);
            *reload.github_about_repo.borrow_mut() = Some(slug.to_string());
            paint_github_about(reload, true);
            if can_push {
                release_open_clone_for_push(reload, &repo);
            }
        }
        Err(github::GitHubError::SessionInvalid) => present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        ),
        Err(github::GitHubError::HttpStatus(403)) => reload.post_toast(adw::Toast::new(
            "GitHub needs Repository Metadata (read). Update the App, then Sign out and Sign in.",
        )),
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
    }
}

/// The live About body said this account can push. Drop the private clone
/// record and keep the remote. The About cache does not carry that permission.
fn release_open_clone_for_push(reload: &HistoryReload, repo: &github::GithubRepoRef) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let mut row = github::GithubRemoteRepo::new(
        repo.owner.clone(),
        repo.name.clone(),
        format!("https://github.com/{}.git", repo.slug()),
        false,
    );
    row.can_push = true;
    match crate::worktree::clone_record::adopt_pushable_clone(&path, std::slice::from_ref(&row)) {
        Ok(true) => {
            reload.github_catalog_panel_cache.borrow_mut().remove(&path);
            reload
                .github_catalog_sync_checked
                .borrow_mut()
                .remove(&path);
            super::repo_watch::reload_history_scope(&path, reload);
            sync_github_home(reload);
            super::files_changes::refresh_changes(reload);
            reload.post_toast(adw::Toast::new(
                "You can commit and push to this repository.",
            ));
        }
        Ok(false) => {}
        Err(err) => reload.post_toast(adw::Toast::new(&format!(
            "Could not open this repository for commits: {err}"
        ))),
    }
}

#[allow(dead_code)]
const ABOUT_EDIT_MARGIN: i32 = 48;
#[allow(dead_code)]
const CREATE_DIALOG_PREF_WIDTH: i32 = 400;

/// Width cap formerly used by the create dialog. Tests still pin the formula.
#[must_use]
#[allow(dead_code)]
pub(crate) fn github_create_dialog_width(window_width: i32) -> i32 {
    CREATE_DIALOG_PREF_WIDTH.min(window_width.saturating_sub(ABOUT_EDIT_MARGIN).max(1))
}

#[derive(Clone)]
pub(crate) struct GithubAboutEditor {
    /// Heading, edit/save button, and the framed text box.
    pub root: gtk::Box,
    /// Edit icon until the box is open, then the save icon.
    pub button: gtk::Button,
    /// Shown beside Save. Drops the unsaved text.
    pub cancel: gtk::Button,
    /// Shown on detached clones to display the original GitHub source and link.
    pub source_info: gtk::MenuButton,
    /// The framed description. Read-only until Edit, then the same view.
    pub view: gtk::TextView,
    /// Scrolled frame around [`Self::view`].
    /// Layout tests measure this frame. The About box keeps it as a child.
    #[allow(dead_code)]
    pub frame: gtk::ScrolledWindow,
    /// Catalog list spinner. Hidden on the GitHub tab.
    pub spin: gtk::Spinner,
    /// Star count on the About row. `0` when unknown.
    pub stars: gtk::Label,
    /// Watching count on the About row. `0` when unknown.
    pub watching: gtk::Label,
    /// Fork count on the About row. `0` when unknown.
    pub forks: gtk::Label,
}

/// About block shared by the GitHub tab and GitHub repositories.
///
/// The text view is the frame's only child so it wraps inside a fixed box
/// and takes keystrokes. Long text is clipped. The frame does not scroll.
/// The frame starts non-focusable so it does not take the catalog list's
/// keys. A non-focusable scrolled window also refuses focus for its child,
/// so Edit marks the frame focusable before the text view grabs focus.
/// Save clears both.
pub(crate) fn build_github_about_editor() -> GithubAboutEditor {
    let heading = gtk::Label::builder()
        .label("About")
        .halign(gtk::Align::Start)
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let button = gtk::Button::builder()
        .icon_name("document-edit-symbolic")
        .has_frame(false)
        .receives_default(false)
        .tooltip_text("Edit About")
        .width_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .height_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .css_classes(["flat", "circular", "change-github-about-edit"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label("Edit About")]);
    let cancel = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .has_frame(false)
        .tooltip_text("Cancel")
        .visible(false)
        .width_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .height_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .css_classes(["flat", "circular", "change-github-about-edit"])
        .build();
    cancel.update_property(&[gtk::accessible::Property::Label("Cancel About")]);
    let source_info = gtk::MenuButton::builder()
        .icon_name("help-about-symbolic")
        .has_frame(false)
        .valign(gtk::Align::Center)
        .visible(false)
        .width_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .height_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX)
        .css_classes(["flat", "circular", "clone-source-info"])
        .build();
    source_info.set_widget_name("clone-source-info");
    source_info.update_property(&[gtk::accessible::Property::Label("Original GitHub source")]);
    let spin = gtk::Spinner::builder()
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .width_request(16)
        .height_request(16)
        .opacity(0.0)
        .visible(false)
        .build();
    spin.update_property(&[gtk::accessible::Property::Label("Loading About")]);
    let (stars_pair, stars) = about_count_pair("starred-symbolic", "Stars");
    let (watching_pair, watching) = about_count_pair("view-reveal-symbolic", "Watching");
    let (forks_pair, forks) = about_count_pair("view-dual-symbolic", "Forks");
    let counts = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    counts.set_valign(gtk::Align::Center);
    counts.set_halign(gtk::Align::End);
    counts.set_hexpand(true);
    counts.add_css_class("change-github-about-counts");
    counts.append(&stars_pair);
    counts.append(&about_count_dot());
    counts.append(&watching_pair);
    counts.append(&about_count_dot());
    counts.append(&forks_pair);
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    header.set_hexpand(true);
    header.set_height_request(super::repo_card::REPO_CARD_ABOUT_HEADER_PX);
    header.set_vexpand(false);
    header.add_css_class("repo-card-slot");
    header.append(&heading);
    header.append(&source_info);
    header.append(&counts);
    header.append(&spin);
    header.append(&cancel);
    header.append(&button);
    let view = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .editable(false)
        .cursor_visible(false)
        .hexpand(true)
        .vexpand(false)
        .overflow(gtk::Overflow::Hidden)
        .height_request(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .top_margin(6)
        .bottom_margin(6)
        .left_margin(6)
        .right_margin(6)
        .css_classes([
            "change-github-about",
            "change-github-about-edit-view",
            "dim-label",
        ])
        .build();
    view.buffer().set_text("No description");
    view.update_property(&[gtk::accessible::Property::Label("About")]);
    crate::spell::attach(&view);
    let frame = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(false)
        .overflow(gtk::Overflow::Hidden)
        .min_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .max_content_height(super::repo_card::REPO_CARD_ABOUT_HEIGHT)
        .propagate_natural_width(false)
        .propagate_natural_height(false)
        .can_focus(false)
        .css_classes([
            "card",
            "change-github-about-frame",
            "change-github-about-box",
        ])
        .child(&view)
        .build();
    super::repo_card::lock_about_frame(&frame);
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.set_halign(gtk::Align::Fill);
    root.set_hexpand(true);
    root.set_vexpand(false);
    root.set_valign(gtk::Align::Start);
    root.append(&header);
    root.append(&frame);
    GithubAboutEditor {
        root,
        button,
        cancel,
        source_info,
        view,
        frame,
        spin,
        stars,
        watching,
        forks,
    }
}

pub(crate) fn sync_clone_source_info(
    info: &gtk::MenuButton,
    state: Option<&crate::worktree::clone_record::CloneState>,
) {
    let Some(state) = state else {
        info.set_visible(false);
        return;
    };
    let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    col.set_margin_top(6);
    col.set_margin_bottom(6);
    col.set_margin_start(8);
    col.set_margin_end(8);
    if state.linked {
        let status = crate::worktree::push_guard::linked_push_status(&state.record.source);
        info.set_tooltip_text(Some(&status));
        info.update_property(&[gtk::accessible::Property::Label(&status)]);
        let status_label = gtk::Label::builder()
            .label(&status)
            .wrap(true)
            .max_width_chars(36)
            .xalign(0.0)
            .build();
        status_label.set_widget_name("linked-push-status");
        col.append(&status_label);
    } else {
        let slug = state.record.source.slug();
        let url = format!("https://github.com/{slug}");
        let tip = format!("Originally cloned from {slug} ({url})");
        info.set_tooltip_text(Some(&tip));
        info.update_property(&[gtk::accessible::Property::Label(&tip)]);
        let source_label = gtk::Label::builder()
            .label(format!("Cloned from {slug}"))
            .xalign(0.0)
            .build();
        let link_label = gtk::LinkButton::builder().uri(&url).label(&url).build();
        col.append(&source_label);
        col.append(&link_label);
    }
    let pop = gtk::Popover::builder().has_arrow(true).child(&col).build();
    info.set_popover(Some(&pop));
    info.set_visible(true);
}

pub(crate) fn paint_about_readout(view: &gtk::TextView, description: &str) {
    if view.is_editable() {
        return;
    }
    if description.is_empty() {
        view.buffer().set_text("No description");
        view.add_css_class("dim-label");
    } else {
        view.buffer().set_text(description);
        view.remove_css_class("dim-label");
    }
}

pub(crate) fn github_about_is_editing(view: &gtk::TextView) -> bool {
    view.is_editable()
}

pub(crate) fn about_readout_draft(view: &gtk::TextView) -> String {
    if view.has_css_class("dim-label") {
        String::new()
    } else {
        composer_buffer_text(view)
    }
}

fn about_edit_frame(view: &gtk::TextView) -> Option<gtk::ScrolledWindow> {
    view.parent()
        .and_then(|widget| widget.downcast::<gtk::ScrolledWindow>().ok())
}

pub(crate) fn github_about_show_read(
    view: &gtk::TextView,
    button: &gtk::Button,
    cancel: &gtk::Button,
) {
    view.set_editable(false);
    view.set_cursor_visible(false);
    if let Some(frame) = about_edit_frame(view) {
        frame.set_can_focus(false);
    }
    cancel.set_visible(false);
    button.set_icon_name("document-edit-symbolic");
    button.set_tooltip_text(Some("Edit About"));
    button.update_property(&[gtk::accessible::Property::Label("Edit About")]);
}

pub(crate) fn github_about_show_edit(
    view: &gtk::TextView,
    button: &gtk::Button,
    cancel: &gtk::Button,
    text: &str,
) {
    view.remove_css_class("dim-label");
    view.buffer().set_text(text);
    let buffer = view.buffer();
    let end = buffer.end_iter();
    buffer.place_cursor(&end);
    view.set_editable(true);
    view.set_cursor_visible(true);
    if let Some(frame) = about_edit_frame(view) {
        frame.set_can_focus(true);
    }
    cancel.set_visible(true);
    button.set_icon_name("document-save-symbolic");
    button.set_tooltip_text(Some("Save About"));
    button.update_property(&[gtk::accessible::Property::Label("Save About")]);
    view.grab_focus();
    let view = view.clone();
    glib::idle_add_local_once(move || {
        if view.is_editable() {
            if let Some(frame) = about_edit_frame(&view) {
                frame.set_can_focus(true);
            }
            view.grab_focus();
        }
    });
}

pub(crate) fn toggle_github_about_edit(reload: &HistoryReload) {
    if github_about_is_editing(&reload.github_home.about_text) {
        let description = composer_buffer_text(&reload.github_home.about_text);
        if !commit_github_about(reload, &description) {
            return;
        }
        github_about_show_read(
            &reload.github_home.about_text,
            &reload.github_home.about_edit,
            &reload.github_home.about_cancel,
        );
        paint_github_about(reload, true);
        return;
    }
    github_about_show_edit(
        &reload.github_home.about_text,
        &reload.github_home.about_edit,
        &reload.github_home.about_cancel,
        &about_readout_draft(&reload.github_home.about_text),
    );
}

fn cancel_open_about_edit(reload: &HistoryReload) {
    if !github_about_is_editing(&reload.github_home.about_text) {
        return;
    }
    github_about_show_read(
        &reload.github_home.about_text,
        &reload.github_home.about_edit,
        &reload.github_home.about_cancel,
    );
    paint_github_about(reload, true);
}

fn toast_github_about_send_error(reload: &HistoryReload, err: &str) {
    if err.contains(github::AccountChrome::GITHUB_SESSION_INVALID_TOAST) {
        present_github_session_invalid(reload, err);
    } else {
        reload.post_toast(adw::Toast::new(err));
    }
}

/// Write About on a worktree. Linked repositories also `PATCH`.
///
/// `false` only when the `.git-mgr` file could not be written. A failed send
/// still returns `true`: the text is already on disk with `pending`.
pub(crate) fn save_worktree_about(
    reload: &HistoryReload,
    path: &Path,
    repo: Option<&github::GithubRepoRef>,
    description: &str,
) -> bool {
    let description = github::github_clamp_repo_description(description);
    if let Err(err) = crate::worktree::data::store_local_about(path, &description, repo.is_some()) {
        reload.post_toast(adw::Toast::new(&format!("Could not save About: {err}")));
        return false;
    }
    let Some(repo) = repo else {
        note_open_about_description(reload, path, &description);
        repaint_open_catalog_about(reload);
        return true;
    };
    match upload_repo_about(reload, repo, &description) {
        Ok(about) => {
            let _ = crate::worktree::data::store_local_about(path, &description, false);
            clear_pending_about_caches(reload, &repo.slug());
            let _ = github::store_repo_about_cache(path, repo, &about);
            publish_uploaded_about(reload, repo, &about);
            true
        }
        Err(err) => {
            note_open_about_description(reload, path, &description);
            toast_github_about_send_error(reload, &err);
            repaint_open_catalog_about(reload);
            true
        }
    }
}

/// Cloud-only catalog row. The waiting text lives in `about-pending.json`.
pub(crate) fn save_cloud_about(
    reload: &HistoryReload,
    repo: &github::GithubRepoRef,
    description: &str,
) -> bool {
    let description = github::github_clamp_repo_description(description);
    let caches = github_repos_cache_workdirs(reload);
    let stored = caches.first().is_some_and(|workdir| {
        crate::worktree::data::store_pending_about(workdir, &repo.slug(), &description).is_ok()
    });
    match upload_repo_about(reload, repo, &description) {
        Ok(about) => {
            clear_pending_about_caches(reload, &repo.slug());
            publish_uploaded_about(reload, repo, &about);
            true
        }
        Err(err) => {
            if stored {
                toast_github_about_send_error(reload, &err);
                true
            } else {
                reload.post_toast(adw::Toast::new(
                    "Could not save About. GitHub could not be reached.",
                ));
                false
            }
        }
    }
}

fn note_open_about_description(reload: &HistoryReload, path: &Path, description: &str) {
    if reload.opened_repo.borrow().as_deref() != Some(path) {
        return;
    }
    if github_about_is_editing(&reload.github_home.about_text) {
        github_about_show_read(
            &reload.github_home.about_text,
            &reload.github_home.about_edit,
            &reload.github_home.about_cancel,
        );
    }
    {
        let mut slot = reload.github_about.borrow_mut();
        if let Some(about) = slot.as_mut() {
            about.description = description.to_string();
        } else {
            *slot = Some(github::GithubRepoAbout {
                description: description.to_string(),
                stars: 0,
                watching: 0,
                forks: 0,
                can_push: false,
            });
        }
    }
    reload.github_about_loaded.set(true);
    paint_about_readout(&reload.github_home.about_text, description);
}

fn publish_uploaded_about(
    reload: &HistoryReload,
    repo: &github::GithubRepoRef,
    about: &github::GithubRepoAbout,
) {
    let open_matches =
        github_home_repo(reload).is_some_and(|open| open.slug().eq_ignore_ascii_case(&repo.slug()));
    if open_matches {
        if github_about_is_editing(&reload.github_home.about_text) {
            github_about_show_read(
                &reload.github_home.about_text,
                &reload.github_home.about_edit,
                &reload.github_home.about_cancel,
            );
        }
        if let Some(path) = reload.opened_repo.borrow().clone() {
            let _ = github::store_repo_about_cache(&path, repo, about);
            let _ = crate::worktree::data::store_local_about(&path, &about.description, false);
        }
        *reload.github_about.borrow_mut() = Some(about.clone());
        reload.github_about_loaded.set(true);
        reload.github_about_fetched.set(true);
        *reload.github_about_repo.borrow_mut() = Some(repo.slug());
        paint_about_readout(&reload.github_home.about_text, &about.description);
        reload
            .github_home
            .about_stars
            .set_text(&about.stars.to_string());
        reload
            .github_home
            .about_watching
            .set_text(&about.watching.to_string());
        reload
            .github_home
            .about_forks
            .set_text(&about.forks.to_string());
    }
    let key = repo.slug().to_ascii_lowercase();
    reload
        .github_catalog_about
        .borrow_mut()
        .insert(key.clone(), about.clone());
    reload
        .github_catalog_about_fetched
        .borrow_mut()
        .insert(key.clone());
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim();
    if !login.is_empty() {
        if let Some(workdir) = github_repos_cache_workdirs(reload).into_iter().next() {
            let _ = github::upsert_github_catalog_about_cache(&workdir, login, &key, about);
        }
    }
    repaint_open_catalog_about(reload);
}

fn clear_pending_about_caches(reload: &HistoryReload, slug: &str) {
    for workdir in github_repos_cache_workdirs(reload) {
        let _ = crate::worktree::data::clear_pending_about(&workdir, slug);
    }
}

fn upload_repo_about(
    reload: &HistoryReload,
    repo: &github::GithubRepoRef,
    description: &str,
) -> Result<github::GithubRepoAbout, String> {
    if !github::github_update_repo_about_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return Err(
            "Saved on this computer. GitHub will be updated when a connection works.".into(),
        );
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            return Err(
                "Saved on this computer. Sign in with GitHub to send the description.".into(),
            );
        }
        Err(err) => return Err(format!("Saved on this computer. {err}")),
    };
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
    );
    match client.update_repo_about(&transport, &tokens.access_token, repo, description) {
        Ok(about) => Ok(about),
        Err(github::GitHubError::SessionInvalid) => Err(
            "Saved on this computer. GitHub session is invalid. Sign out and Sign in again.".into(),
        ),
        Err(github::GitHubError::HttpStatus(403)) => {
            Err("Saved on this computer. GitHub needs Administration (write) to edit About.".into())
        }
        Err(_) => {
            Err("Saved on this computer. GitHub will be updated when a connection works.".into())
        }
    }
}

pub(crate) fn present_github_about_edit(reload: &HistoryReload) {
    toggle_github_about_edit(reload);
}

pub(crate) fn commit_github_about(reload: &HistoryReload, description: &str) -> bool {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let repo = github_home_repo(reload);
    save_worktree_about(reload, &path, repo.as_ref(), description)
}

fn bind_github_about(reload: &HistoryReload) {
    if reload.github_about_bound.get() {
        return;
    }
    reload.github_about_bound.set(true);
    reload.github_home.about_edit.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            present_github_about_edit(&reload);
        }
    ));
    reload.github_home.about_cancel.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            cancel_open_about_edit(&reload);
        }
    ));
}

pub(crate) fn sync_github_clone_chrome(reload: &HistoryReload, signed_in: bool) {
    reload
        .github_catalog
        .set_enabled(github::github_catalog_shortcut_enabled(true));
    reload.github_refresh_repos.set_enabled(signed_in);
    reload.github_create_repo.set_enabled(signed_in);
    reload.github_home.refresh_repos.set_visible(signed_in);
    reload.github_home.create_repo.set_visible(signed_in);
    reload.github_home.repos_heading.set_visible(signed_in);
    if !signed_in {
        reload.github_repos.borrow_mut().clear();
        reload.github_installation_count.set(0);
        reload.github_repos_network_ok.set(false);
        fill_library(reload);
    }
    paint_github_repo_list(reload, signed_in);
}

pub(crate) fn sync_github_pulls_chrome(reload: &HistoryReload, signed_in: bool) {
    let repo = github_home_repo(reload);
    let show = signed_in && repo.is_some();
    let slug = repo.as_ref().map(github::GithubRepoRef::slug);
    let stale = slug.as_deref() != reload.github_pulls_repo.borrow().as_deref();
    if !show || stale {
        reload.github_pulls.borrow_mut().clear();
        reload.github_pulls_loaded.set(false);
        *reload.github_pulls_repo.borrow_mut() = None;
        reload.github_selected_pull.borrow_mut().take();
    }
    reload.github_refresh_pulls.set_enabled(show);
    reload.github_home.refresh_pulls.set_visible(show);
    reload.github_home.pulls_heading.set_visible(show);
    paint_github_pull_list(reload, show);
}

pub(crate) fn paint_github_pull_list(reload: &HistoryReload, show: bool) {
    clear_listbox(&reload.github_home.pulls_list);
    if !show {
        reload.github_home.pulls_empty.set_visible(false);
        reload.github_home.pulls_list.set_visible(false);
        reload.github_open_pull.set_enabled(false);
        reload.github_home.open_pull.set_visible(false);
        return;
    }
    let pulls = reload.github_pulls.borrow();
    if pulls.is_empty() {
        reload
            .github_home
            .pulls_empty
            .set_text(if reload.github_pulls_loaded.get() {
                "No open pull requests."
            } else {
                "Refresh to list pull requests for this repository."
            });
        reload.github_home.pulls_empty.set_visible(true);
        reload.github_home.pulls_list.set_visible(false);
        return;
    }
    reload
        .github_home
        .pulls_empty
        .set_visible(pulls.len() >= 100);
    if pulls.len() >= 100 {
        reload
            .github_home
            .pulls_empty
            .set_text("Showing the first 100 pull requests.");
    }
    reload.github_home.pulls_list.set_visible(true);
    for pull in pulls.iter() {
        let subtitle = if pull.draft {
            format!("{} · Draft", pull.title)
        } else {
            pull.title.clone()
        };
        let row = adw::ActionRow::builder()
            .title(format!("#{}", pull.number))
            .subtitle(&subtitle)
            .activatable(true)
            .build();
        reload.github_home.pulls_list.append(&row);
    }
}

pub(crate) fn paint_github_pull_detail(reload: &HistoryReload) {
    if let Some(pull) = reload.github_selected_pull.borrow().clone() {
        reload.github_home.content.set_title(&pull.heading());
        let body = if pull.body.is_empty() {
            "No description."
        } else {
            pull.body.as_str()
        };
        reload.github_home.content.set_description(Some(body));
        reload.github_open_pull.set_enabled(true);
        reload.github_home.open_pull.set_visible(true);
        return;
    }
    if let Some(issue) = reload.github_selected_issue.borrow().clone() {
        reload.github_home.content.set_title(&issue.heading());
        let body = if issue.body.is_empty() {
            "No description."
        } else {
            issue.body.as_str()
        };
        reload.github_home.content.set_description(Some(body));
        reload.github_open_pull.set_enabled(true);
        reload.github_home.open_pull.set_visible(true);
        return;
    }
    reload.github_open_pull.set_enabled(false);
    reload.github_home.open_pull.set_visible(false);
}

pub(crate) fn refresh_github_pulls(reload: &HistoryReload, reason: github::GithubNetworkReason) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_pulls_is_allowed(reason) {
        return;
    }
    let Some(repo) = github_home_repo(reload) else {
        reload.post_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.post_toast(adw::Toast::new(
                "Sign in with GitHub to list pull requests.",
            ));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
    );
    match client.list_repo_pulls(&transport, &tokens.access_token, &repo) {
        Ok(pulls) => {
            let n = pulls.len();
            let selected_num = reload
                .github_selected_pull
                .borrow()
                .as_ref()
                .map(|pull| pull.number);
            *reload.github_pulls.borrow_mut() = pulls;
            reload.github_pulls_loaded.set(true);
            *reload.github_pulls_repo.borrow_mut() = Some(repo.slug());
            if let Some(num) = selected_num {
                let next = reload
                    .github_pulls
                    .borrow()
                    .iter()
                    .find(|pull| pull.number == num)
                    .cloned();
                *reload.github_selected_pull.borrow_mut() = next;
            }
            paint_github_pull_list(reload, true);
            paint_github_pull_detail(reload);
            reload.post_toast(adw::Toast::new(&format!(
                "Listed {n} pull request{}",
                if n == 1 { "" } else { "s" }
            )));
        }
        Err(github::GitHubError::SessionInvalid) => present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        ),
        Err(github::GitHubError::HttpStatus(403)) => reload.post_toast(adw::Toast::new(
            "GitHub needs Pull requests (read). Update the App, then Sign out and Sign in.",
        )),
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
    }
}

pub(crate) fn select_github_pull(reload: &HistoryReload, title: &str) {
    let number = title.trim().trim_start_matches('#').parse::<u64>().ok();
    let Some(number) = number else {
        return;
    };
    if !reload.github_pulls_loaded.get() {
        refresh_github_pulls(reload, github::GithubNetworkReason::FirstEnter);
    }
    let pull = reload
        .github_pulls
        .borrow()
        .iter()
        .find(|pull| pull.number == number)
        .cloned();
    *reload.github_selected_pull.borrow_mut() = pull;
    reload.github_selected_issue.borrow_mut().take();
    paint_github_pull_detail(reload);
}

pub(crate) fn launch_github_pull(reload: &HistoryReload) {
    let html_url = reload
        .github_selected_pull
        .borrow()
        .as_ref()
        .map(|pull| pull.html_url.clone())
        .or_else(|| {
            reload
                .github_selected_issue
                .borrow()
                .as_ref()
                .map(|issue| issue.html_url.clone())
        });
    let Some(html_url) = html_url else {
        return;
    };
    let Some(repo) = github_home_repo(reload) else {
        reload.post_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    match github::github_browser_uri_to_open(&html_url, &repo) {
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

pub(crate) fn sync_github_issues_chrome(reload: &HistoryReload, signed_in: bool) {
    let repo = github_home_repo(reload);
    let show = signed_in && repo.is_some();
    let slug = repo.as_ref().map(github::GithubRepoRef::slug);
    let stale = slug.as_deref() != reload.github_issues_repo.borrow().as_deref();
    if !show || stale {
        reload.github_issues.borrow_mut().clear();
        reload.github_issues_loaded.set(false);
        *reload.github_issues_repo.borrow_mut() = None;
        reload.github_selected_issue.borrow_mut().take();
    }
    reload.github_refresh_issues.set_enabled(show);
    reload.github_home.refresh_issues.set_visible(show);
    reload.github_home.issues_heading.set_visible(show);
    paint_github_issue_list(reload, show);
}

pub(crate) fn paint_github_issue_list(reload: &HistoryReload, show: bool) {
    clear_listbox(&reload.github_home.issues_list);
    if !show {
        reload.github_home.issues_empty.set_visible(false);
        reload.github_home.issues_list.set_visible(false);
        return;
    }
    let issues = reload.github_issues.borrow();
    if issues.is_empty() {
        reload
            .github_home
            .issues_empty
            .set_text(if reload.github_issues_loaded.get() {
                "No open issues."
            } else {
                "Refresh to list issues for this repository."
            });
        reload.github_home.issues_empty.set_visible(true);
        reload.github_home.issues_list.set_visible(false);
        return;
    }
    reload
        .github_home
        .issues_empty
        .set_visible(issues.len() >= 100);
    if issues.len() >= 100 {
        reload
            .github_home
            .issues_empty
            .set_text("Showing the first 100 issues.");
    }
    reload.github_home.issues_list.set_visible(true);
    for issue in issues.iter() {
        let row = adw::ActionRow::builder()
            .title(format!("#{}", issue.number))
            .subtitle(&issue.title)
            .activatable(true)
            .build();
        reload.github_home.issues_list.append(&row);
    }
}

pub(crate) fn refresh_github_issues(reload: &HistoryReload, reason: github::GithubNetworkReason) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_issues_is_allowed(reason) {
        return;
    }
    let Some(repo) = github_home_repo(reload) else {
        reload.post_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.post_toast(adw::Toast::new("Sign in with GitHub to list issues."));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
    );
    match client.list_repo_issues(&transport, &tokens.access_token, &repo) {
        Ok(issues) => {
            let n = issues.len();
            let selected_num = reload
                .github_selected_issue
                .borrow()
                .as_ref()
                .map(|issue| issue.number);
            *reload.github_issues.borrow_mut() = issues;
            reload.github_issues_loaded.set(true);
            *reload.github_issues_repo.borrow_mut() = Some(repo.slug());
            if let Some(num) = selected_num {
                let next = reload
                    .github_issues
                    .borrow()
                    .iter()
                    .find(|issue| issue.number == num)
                    .cloned();
                *reload.github_selected_issue.borrow_mut() = next;
            }
            paint_github_issue_list(reload, true);
            paint_github_pull_detail(reload);
            reload.post_toast(adw::Toast::new(&format!(
                "Listed {n} issue{}",
                if n == 1 { "" } else { "s" }
            )));
        }
        Err(github::GitHubError::SessionInvalid) => present_github_session_invalid(
            reload,
            github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
        ),
        Err(github::GitHubError::HttpStatus(403)) => reload.post_toast(adw::Toast::new(
            "GitHub needs Issues (read). Update the App, then Sign out and Sign in.",
        )),
        Err(err) => reload.post_toast(adw::Toast::new(&err.to_string())),
    }
}

pub(crate) fn select_github_issue(reload: &HistoryReload, title: &str) {
    let number = title.trim().trim_start_matches('#').parse::<u64>().ok();
    let Some(number) = number else {
        return;
    };
    if !reload.github_issues_loaded.get() {
        refresh_github_issues(reload, github::GithubNetworkReason::FirstEnter);
    }
    let issue = reload
        .github_issues
        .borrow()
        .iter()
        .find(|issue| issue.number == number)
        .cloned();
    *reload.github_selected_issue.borrow_mut() = issue;
    reload.github_selected_pull.borrow_mut().take();
    paint_github_pull_detail(reload);
}

pub(crate) fn paint_github_repo_list(reload: &HistoryReload, signed_in: bool) {
    clear_listbox(&reload.github_home.repos_list);
    if !signed_in {
        reload.github_home.repos_empty.set_visible(false);
        reload.github_home.repos_list.set_visible(false);
        return;
    }
    let repos = reload.github_repos.borrow();
    if repos.is_empty() {
        reload
            .github_home
            .repos_empty
            .set_text("Refresh to list repositories on GitHub.");
        reload.github_home.repos_empty.set_visible(true);
        reload.github_home.repos_list.set_visible(false);
        return;
    }
    let capped = repos.len() >= github::USER_REPOS_PER_PAGE * github::USER_REPOS_MAX_PAGES as usize;
    reload.github_home.repos_list.set_visible(true);
    for repo in repos.iter() {
        let subtitle = if repo.private {
            "Private · Clone"
        } else {
            "Public · Clone"
        };
        let row = adw::ActionRow::builder()
            .title(repo.slug())
            .subtitle(subtitle)
            .activatable(true)
            .build();
        reload.github_home.repos_list.append(&row);
    }
    let hint = github::github_private_list_hint(&github::GithubRepoList {
        repos: repos.clone(),
        installation_count: reload.github_installation_count.get(),
    });
    if capped {
        reload
            .github_home
            .repos_empty
            .set_text("Showing the first 500 repositories.");
        reload.github_home.repos_empty.set_visible(true);
    } else if let Some(hint) = hint {
        reload
            .github_home
            .repos_empty
            .set_text(github::github_private_list_hint_text(hint));
        reload.github_home.repos_empty.set_visible(true);
    } else {
        reload.github_home.repos_empty.set_visible(false);
    }
}

fn library_worktree_paths(reload: &HistoryReload) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    let mut push = |path: std::path::PathBuf| {
        if !out.iter().any(|have| have == &path) {
            out.push(path);
        }
    };
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        let opened = crate::host::linux::common::library::load(reload.settings.as_ref());
        for path in library::list_worktrees_ordered(&grant, 1, &opened).paths {
            push(path);
        }
        for dir in library::list_plain_dirs_under(&grant).paths {
            for path in library::list_worktrees_ordered(&dir, 1, &opened).paths {
                push(path);
            }
        }
    }
    if let Some(open) = reload.opened_repo.borrow().clone() {
        push(open);
    }
    out
}

/// When the explicit repository list says this account can push, drop the
/// private clone record and keep the remote. Read-only rows stay linked.
pub(crate) fn adopt_listed_push_clones(reload: &HistoryReload, repos: &[github::GithubRemoteRepo]) {
    if !repos.iter().any(|repo| repo.can_push) {
        return;
    }
    let mut adopted = Vec::new();
    for path in library_worktree_paths(reload) {
        match crate::worktree::clone_record::adopt_pushable_clone(&path, repos) {
            Ok(true) => adopted.push(path),
            Ok(false) => {}
            Err(err) => reload.post_toast(adw::Toast::new(&format!(
                "Could not open {} for commits: {err}",
                recents::basename_label(&path)
            ))),
        }
    }
    if adopted.is_empty() {
        return;
    }
    let open = reload.opened_repo.borrow().clone();
    for path in &adopted {
        reload.github_catalog_panel_cache.borrow_mut().remove(path);
        reload.github_catalog_sync_checked.borrow_mut().remove(path);
        if open
            .as_ref()
            .is_some_and(|opened| super::library_picker::catalog_same_path(opened, path))
        {
            super::repo_watch::reload_history_scope(path, reload);
            sync_github_home(reload);
        }
    }
    let notice = if adopted.len() == 1 {
        "You can commit and push to this repository.".to_string()
    } else {
        format!("You can commit and push to {} repositories.", adopted.len())
    };
    reload.post_toast(adw::Toast::new(&notice));
}

pub(crate) fn hydrate_github_repos_from_disk(reload: &HistoryReload) {
    if !reload.github_repos.borrow().is_empty() {
        return;
    }
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim();
    if login.is_empty() {
        return;
    }
    for workdir in github_repos_cache_workdirs(reload) {
        if let Some(listed) = github::load_github_repos_cache(&workdir, login) {
            reload
                .github_installation_count
                .set(listed.installation_count);
            *reload.github_repos.borrow_mut() = listed.repos;
            return;
        }
    }
}

pub(crate) fn github_repos_cache_workdirs(reload: &HistoryReload) -> Vec<std::path::PathBuf> {
    let mut out = Vec::new();
    if let Some(open) = reload.opened_repo.borrow().clone() {
        out.push(open);
    }
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        let opened = crate::host::linux::common::library::load(reload.settings.as_ref());
        for path in library::list_worktrees_ordered(&grant, 1, &opened).paths {
            if !out.iter().any(|have| have == &path) {
                out.push(path);
            }
        }
    }
    out
}

fn store_github_repos_list_cache(reload: &HistoryReload, list: &github::GithubRepoList) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim();
    if login.is_empty() {
        return;
    }
    let Some(workdir) = github_repos_cache_workdirs(reload).into_iter().next() else {
        return;
    };
    let _ = github::store_github_repos_cache(&workdir, login, list);
}

pub(crate) fn refresh_github_repos(
    reload: &HistoryReload,
    reason: github::GithubNetworkReason,
    rebuild_picker: bool,
) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_repos_is_allowed(reason) {
        return;
    }
    if reload.github_repos_inflight.get() {
        return;
    }
    if reason == github::GithubNetworkReason::FirstEnter && reload.github_repos_network_ok.get() {
        return;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.post_toast(adw::Toast::new("Sign in with GitHub to list repositories."));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let access_token = tokens.access_token;
    let gen = reload.github_repos_fetch_gen.get().saturating_add(1);
    reload.github_repos_fetch_gen.set(gen);
    reload.github_repos_inflight.set(true);
    begin_github_catalog_refresh_progress(reload);
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let result = client.list_user_repos(&transport, &access_token);
        let _ = tx.send(result);
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok(result) => {
                    apply_github_repos_fetch(&reload, gen, reason, rebuild_picker, result);
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => {
                    if gen == reload.github_repos_fetch_gen.get() {
                        reload.github_repos_inflight.set(false);
                        finish_github_catalog_refresh_progress(&reload);
                    }
                    glib::ControlFlow::Break
                }
            }
        ),
    );
}

fn apply_github_repos_fetch(
    reload: &HistoryReload,
    gen: u64,
    reason: github::GithubNetworkReason,
    rebuild_picker: bool,
    result: Result<github::GithubRepoList, github::GitHubError>,
) {
    if gen != reload.github_repos_fetch_gen.get() {
        return;
    }
    reload.github_repos_inflight.set(false);
    finish_github_catalog_refresh_progress(reload);
    match result {
        Ok(listed) => {
            let previous = reload.github_repos.borrow().clone();
            let n = listed.repos.len();
            let hint = github::github_private_list_hint(&listed);
            let unchanged = github::github_repo_lists_match(&previous, &listed.repos);
            let same_rows =
                unchanged || github::github_catalog_rows_same(&previous, &listed.repos);
            reload
                .github_installation_count
                .set(listed.installation_count);
            if !unchanged {
                *reload.github_repos.borrow_mut() = listed.repos.clone();
            }
            if !same_rows {
                paint_github_repo_list(reload, true);
                if let (Some(list), Some(empty)) = (
                    reload.github_catalog_list.borrow().clone(),
                    reload.github_catalog_empty.borrow().clone(),
                ) {
                    fill_github_catalog_rows(reload, &list, &empty, false);
                }
                if rebuild_picker {
                    fill_library(reload);
                } else {
                    paint_library_from_cache(reload);
                    schedule_library_hints(reload);
                }
            }
            store_github_repos_list_cache(reload, &listed);
            adopt_listed_push_clones(reload, &listed.repos);
            reload.github_repos_network_ok.set(true);
            let had_cache = same_rows && reason == github::GithubNetworkReason::FirstEnter;
            if let Some(hint) = hint {
                if reason == github::GithubNetworkReason::UserRefresh || !had_cache {
                    reload.post_toast(adw::Toast::new(
                        github::github_private_list_hint_text(hint),
                    ));
                }
                if reason == github::GithubNetworkReason::UserRefresh {
                    prompt_github_private_install(reload, hint);
                }
            } else if reason == github::GithubNetworkReason::UserRefresh || !had_cache {
                reload.post_toast(adw::Toast::new(&format!(
                    "Listed {n} GitHub repositor{}",
                    if n == 1 { "y" } else { "ies" }
                )));
            }
            if github::github_refresh_missing_repo_is_allowed(reason) {
                note_github_deleted_remotes(reload, gen, &previous, &listed);
            }
        }
        Err(github::GitHubError::SessionInvalid) => present_github_session_invalid(reload, github::AccountChrome::GITHUB_SESSION_INVALID_TOAST),
        Err(github::GitHubError::HttpStatus(403)) => reload.post_toast(adw::Toast::new(
            "GitHub needs Repository Metadata (read). Install the App on the account, then Sign out and Sign in.",
        )),
        Err(err) => {
            if reload.github_repos.borrow().is_empty() {
                reload.post_toast(adw::Toast::new(&err.to_string()));
            }
        }
    }
}

fn note_github_deleted_remotes(
    reload: &HistoryReload,
    gen: u64,
    previous: &[github::GithubRemoteRepo],
    listed: &github::GithubRepoList,
) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let mut local = Vec::new();
    for path in github_repos_cache_workdirs(reload) {
        let Ok(remotes) = git::list_remotes(&path) else {
            continue;
        };
        for remote in remotes {
            if let Some(repo) = github::parse_github_repo_url(&remote.url) {
                local.push(repo);
            }
        }
    }
    let candidates =
        github::github_refresh_deleted_candidates(&login, &listed.repos, previous, &local);
    if candidates.is_empty() {
        return;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let Ok(Some(tokens)) = store.load() else {
        return;
    };
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let access_token = tokens.access_token;
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let mut gone = Vec::new();
        let mut session_invalid = false;
        for repo in candidates {
            match client.repo_name_exists(&transport, &access_token, &repo) {
                Ok(false) => gone.push(repo),
                Ok(true) => {}
                Err(github::GitHubError::SessionInvalid) => {
                    session_invalid = true;
                    break;
                }
                Err(_) => {}
            }
        }
        let _ = tx.send((gone, session_invalid));
    });
    let rx = RefCell::new(rx);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            move || match rx.borrow_mut().try_recv() {
                Ok((gone, session_invalid)) => {
                    if gen == reload.github_repos_fetch_gen.get() {
                        apply_github_deleted_remotes(&reload, &gone, session_invalid);
                    }
                    glib::ControlFlow::Break
                }
                Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
            }
        ),
    );
}

fn apply_github_deleted_remotes(
    reload: &HistoryReload,
    gone: &[github::GithubRepoRef],
    session_invalid: bool,
) {
    if session_invalid {
        present_github_session_invalid(reload, github::AccountChrome::GITHUB_SESSION_INVALID_TOAST);
    }
    if gone.is_empty() {
        return;
    }
    let fresh = reload.github_repos.borrow().clone();
    let mut detached = Vec::new();
    for path in github_repos_cache_workdirs(reload) {
        let Ok(remotes) = git::list_remotes(&path) else {
            continue;
        };
        let names: Vec<String> = remotes
            .iter()
            .filter(|remote| {
                github::parse_github_repo_url(&remote.url).is_some_and(|repo| {
                    gone.iter().any(|dead| {
                        dead.owner.eq_ignore_ascii_case(&repo.owner)
                            && dead.name.eq_ignore_ascii_case(&repo.name)
                    })
                })
            })
            .map(|remote| remote.name.clone())
            .collect();
        if names.is_empty() {
            continue;
        }
        let name_refs: Vec<&str> = names.iter().map(String::as_str).collect();
        match git::remove_named_remotes(&path, &name_refs) {
            Ok(removed) if !removed.is_empty() => {
                if let Some(snap) = library::cache::snapshot_library_row(&path, &fresh) {
                    let _ = library::cache::store_library_row_cache(&path, &snap);
                }
                for remote in &remotes {
                    if !removed.iter().any(|name| name == &remote.name) {
                        continue;
                    }
                    let Some(repo) = github::parse_github_repo_url(&remote.url) else {
                        continue;
                    };
                    let slug = repo.slug();
                    if !detached.iter().any(|have| have == &slug) {
                        detached.push(slug);
                    }
                }
            }
            Ok(_) => {}
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!(
                    "Could not detach GitHub remote: {err}"
                )));
            }
        }
    }
    if detached.is_empty() {
        return;
    }
    sync_github_home(reload);
    repaint_github_catalog_if_open(reload);
    schedule_library_hints(reload);
    for slug in detached {
        reload.post_toast(adw::Toast::new(&format!(
            "{slug} is no longer on this GitHub account. This copy is only on this computer now."
        )));
    }
}

pub(crate) fn prompt_github_private_install(
    reload: &HistoryReload,
    hint: github::GithubPrivateListHint,
) {
    let dialog = adw::AlertDialog::builder()
        .heading("Private GitHub repositories")
        .body(github::github_private_list_hint_text(hint))
        .build();
    dialog.add_response("close", "Close");
    dialog.add_response("apps", "Open GitHub Apps");
    dialog.set_response_appearance("apps", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("apps"));
    dialog.set_close_response("close");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "apps" {
                    return;
                }
                open_github_account_setup(&reload, github::GITHUB_SETTINGS_APPS_URL);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn open_github_account_setup(reload: &HistoryReload, uri: &str) {
    match github::github_account_setup_uri_to_open(uri) {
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

fn github_clone_confirm_dialog(heading: &str, body: &str, confirm_label: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clone", confirm_label);
    dialog.set_response_appearance("clone", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("clone"));
    dialog.set_close_response("cancel");
    dialog
}

fn github_clone_archive_confirm_dialog(heading: &str, body: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("archive", "Clone & Archive");
    dialog.set_response_appearance("archive", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("archive"));
    dialog.set_close_response("cancel");
    dialog
}

pub(crate) fn confirm_github_clone(
    reload: &HistoryReload,
    slug: &str,
    then: super::clone_open::CloneThen,
) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let repo = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug() == slug)
        .cloned();
    let Some(repo) = repo else {
        reload.post_toast(adw::Toast::new("Refresh the GitHub repository list first."));
        return;
    };
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new(
            "Set a projects folder in Preferences to clone.",
        ));
        return;
    };
    let dest = match library::resolve_clone_destination(&grant, &repo.name) {
        Ok(dest) => dest,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let url = match github::github_clone_url_to_fetch(&repo) {
        Ok(url) => url.to_string(),
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let confirm_label = match then {
        super::clone_open::CloneThen::Open => github::GITHUB_CATALOG_CLONE_OPEN,
        super::clone_open::CloneThen::Stay => "Clone",
    };
    let heading = format!("Clone {}?", repo.slug());
    let body = github::github_clone_confirm_body(&recents::display_path(&dest));
    let dialog = github_clone_confirm_dialog(&heading, &body, confirm_label);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "clone" {
                    return;
                }
                do_github_clone(&reload, &repo.slug(), &url, &dest, then);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn do_github_clone(
    reload: &HistoryReload,
    slug: &str,
    url: &str,
    dest: &Path,
    then: super::clone_open::CloneThen,
) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let owner = ensure_clone_owner(reload);
    let progress_slot = owner.progress_slot();
    let slug_owned = slug.to_string();
    let url_owned = url.to_string();
    let dest_owned = dest.to_path_buf();
    let busy = Arc::clone(&reload.clone_record_busy);
    let slug_for_run = slug_owned.clone();
    let run = Arc::new(move |cancel: &Arc<AtomicBool>| {
        let url = url_owned.clone();
        let dest = dest_owned.clone();
        let progress_slot = Arc::clone(&progress_slot);
        let cloned =
            run_with_github_https_auth(&url, github::GithubNetworkReason::UserConfirm, |auth| {
                git::clone_repository_with_progress(
                    &url,
                    &dest,
                    auth,
                    Some(progress_slot.as_ref()),
                    Some(cancel),
                )
                .map_err(|err| err.to_string())
            })
            .map(|_| dest.clone())
            .map_err(|err| github_https_failure_text(&err));
        match cloned {
            Ok(path) => record_finished_clone(&busy, &slug_for_run, &path).map(|()| path),
            Err(err) => Err(err),
        }
    });
    let reload_ok = reload.clone();
    let on_ok = Rc::new(move |landed_slug: &str, path: &Path| {
        finish_github_clone_ok(&reload_ok, landed_slug, path, then);
    });
    if owner.enqueue_with(
        &slug_owned,
        Some(super::clone_panel::CloneJob {
            run,
            on_ok,
            on_end: None,
        }),
    ) {
        present_queue_progress(reload);
    }
}

pub(crate) fn confirm_clone_archive(reload: &HistoryReload, slug: &str) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let repo = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug() == slug)
        .cloned();
    let Some(repo) = repo else {
        reload.post_toast(adw::Toast::new("Refresh the GitHub repository list first."));
        return;
    };
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new(
            "Set a projects folder in Preferences to clone.",
        ));
        return;
    };
    if !clone_archive_row_shown(reload, &repo.slug()) {
        return;
    }
    let url = match github::github_clone_url_to_fetch(&repo) {
        Ok(url) => url.to_string(),
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let repo_name = repo.name.clone();
    let heading = format!("Clone & Archive {}?", repo.slug());
    let body = "This clones into a temporary folder, writes the archive, and removes that folder.";
    let dialog = github_clone_archive_confirm_dialog(&heading, body);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "archive" {
                    return;
                }
                do_clone_archive(&reload, &repo.slug(), &repo_name, &url, &projects);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn do_clone_archive(
    reload: &HistoryReload,
    slug: &str,
    repo_name: &str,
    url: &str,
    projects: &Path,
) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let source = match github::parse_clone_url(url) {
        Ok(source) => source,
        Err(_) => {
            reload.post_toast(adw::Toast::new(
                "The clone source is not a public GitHub URL.",
            ));
            return;
        }
    };
    let Some(zip_name) = library::clone_archive::clone_archive_zip_name(repo_name) else {
        reload.post_toast(adw::Toast::new(
            "That repository name cannot be an archive.",
        ));
        return;
    };
    let temp = projects.join(library::clone_archive::clone_archive_temp_name(
        slug,
        library::clone_archive::clone_archive_nanos(),
    ));
    if temp.exists() {
        reload.post_toast(adw::Toast::new("A clone archive folder is already there."));
        return;
    }
    let owner = ensure_clone_owner(reload);
    let progress_slot = owner.progress_slot();
    let slug_owned = slug.to_string();
    let url_owned = url.to_string();
    let projects_owned = projects.to_path_buf();
    let repo_owned = repo_name.to_string();
    let zip_label = zip_name;
    let run = Arc::new(move |cancel: &Arc<AtomicBool>| {
        let url = url_owned.clone();
        let temp = temp.clone();
        let projects = projects_owned.clone();
        let repo_name = repo_owned.clone();
        let progress_slot = Arc::clone(&progress_slot);
        let cloned =
            run_with_github_https_auth(&url, github::GithubNetworkReason::UserConfirm, |auth| {
                git::clone_repository_with_progress(
                    &url,
                    &temp,
                    auth,
                    Some(progress_slot.as_ref()),
                    Some(cancel),
                )
                .map_err(|err| err.to_string())
            })
            .map_err(|err| github_https_failure_text(&err));
        match cloned {
            Err(err) => {
                library::clone_archive::wipe_clone_temp(&temp);
                Err(err)
            }
            Ok(_) => library::clone_archive::finish_linked_clone_archive(
                &temp,
                &projects,
                &repo_name,
                &source,
                &|| cancel.load(Ordering::SeqCst),
            )
            .map_err(|err| err.to_string()),
        }
    });
    let reload_ok = reload.clone();
    let on_ok = Rc::new(move |_slug: &str, path: &Path| {
        refresh_archives_after_clone(&reload_ok);
        reload_ok.post_toast(adw::Toast::new(&format!(
            "Archived {}",
            path.file_name()
                .and_then(|name| name.to_str())
                .unwrap_or(zip_label.as_str())
        )));
    });
    let reload_end = reload.clone();
    let on_end = Rc::new(move || end_clone_archive(&reload_end));
    reload.export_busy.set(true);
    super::sidebar::sync_repo_chrome(reload);
    if owner.enqueue_with(
        &slug_owned,
        Some(super::clone_panel::CloneJob {
            run,
            on_ok,
            on_end: Some(on_end),
        }),
    ) {
        present_queue_progress(reload);
    } else {
        end_clone_archive(reload);
    }
}

/// One progress dialog for the window queue. Cancel all stops every queued clone.
fn present_queue_progress(reload: &HistoryReload) {
    if reload.clone_progress_open.get() {
        return;
    }
    reload.clone_progress_open.set(true);
    let area = CloneProgressArea::new(Rc::clone(&reload.clone_queue));
    let (tick, elapsed) = {
        let owner = reload.clone_owner.borrow().clone();
        owner
            .map(|owner| owner.current_progress())
            .unwrap_or((git::CloneProgress::default(), None))
    };
    area.bar
        .set_text(Some(&library::clone_queue::progress_line(tick, elapsed)));
    let progress = adw::AlertDialog::builder()
        .heading("Cloning")
        .body("Clones run one at a time.")
        .build();
    progress.set_extra_child(Some(&area.root));
    progress.add_response("cancel", "Cancel");
    progress.set_close_response("cancel");
    progress.set_default_response(Some("cancel"));
    let queue = Rc::clone(&reload.clone_queue);
    progress.connect_response(
        Some("cancel"),
        clone!(
            #[strong]
            queue,
            #[strong]
            reload,
            move |_, _| {
                queue.borrow_mut().cancel_all();
                let owner = reload.clone_owner.borrow().clone();
                if let Some(owner) = owner {
                    owner.batch.borrow_mut().sweep();
                    owner.changed();
                } else {
                    super::library_picker::sync_catalog_clone_header(&reload);
                }
            }
        ),
    );
    progress.present(Some(&reload.overlay));
    let area_watch = area.clone();
    let reload_flag = reload.clone();
    let queue_watch = Rc::clone(&reload.clone_queue);
    glib::timeout_add_local(Duration::from_millis(100), move || {
        area_watch.sync();
        let (tick, elapsed) = {
            let owner = reload_flag.clone_owner.borrow().clone();
            owner
                .map(|owner| owner.current_progress())
                .unwrap_or((git::CloneProgress::default(), None))
        };
        let fraction = git::clone_progress_fraction(tick);
        if fraction > 0.0 {
            area_watch.bar.set_fraction(fraction);
        } else {
            area_watch.bar.pulse();
        }
        area_watch
            .bar
            .set_text(Some(&library::clone_queue::progress_line(tick, elapsed)));
        let busy = queue_watch.borrow().busy();
        if !busy {
            reload_flag.clone_progress_open.set(false);
            progress.close();
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

pub(crate) fn clone_archive_row_shown(reload: &HistoryReload, slug: &str) -> bool {
    let key = slug.to_ascii_lowercase();
    if reload.github_catalog_locals.borrow().contains_key(&key) {
        return false;
    }
    let Some(projects) = settings::load_projects_folder(reload.settings.as_ref()) else {
        return false;
    };
    let repo = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug().eq_ignore_ascii_case(slug))
        .cloned();
    let Some(repo) = repo else {
        return false;
    };
    let remote = github::github_clone_url_to_fetch(&repo).unwrap_or("");
    let identity = library::restore::ArchiveIdentity {
        folder_name: String::new(),
        slug: repo.slug(),
        remote_url: remote.to_string(),
    };
    let opened = reload.opened_repo.borrow().clone();
    let matched =
        library::restore::active_worktree_matches(&projects, &identity, opened.as_deref());
    library::clone_archive::clone_archive_shown(true, matched)
}
fn end_clone_archive(reload: &HistoryReload) {
    reload.export_busy.set(false);
    super::sidebar::sync_repo_chrome(reload);
    super::archive_auto::note_archive_hold_cleared(reload);
}

fn refresh_archives_after_clone(reload: &HistoryReload) {
    let projects = settings::load_projects_folder(reload.settings.as_ref());
    if let Some(center) = reload.github_archive_center.borrow().clone() {
        super::archive_center::fill_archive_list(&center, projects.as_deref());
        let count = projects
            .as_ref()
            .map(|path| library::archives::list_archive_zips(path).len())
            .unwrap_or(0);
        if let Some(row) = reload.github_catalog_footer.borrow().clone() {
            row.set_subtitle(&super::archive_center::archive_count_subtitle(count));
        }
    }
    super::archive_freshness::request_archive_freshness(reload);
}

fn center_preview_is_slug(reload: &HistoryReload, slug: &str) -> bool {
    let selected = reload.github_catalog_selected.borrow().clone();
    selected.is_some_and(|current| current.eq_ignore_ascii_case(slug))
}

fn finish_github_clone_ok(
    reload: &HistoryReload,
    slug: &str,
    path: &Path,
    then: super::clone_open::CloneThen,
) {
    with_worktree_git_identity(reload, path, "Could not set Git identity", || {});
    let repos = reload.github_repos.borrow().clone();
    adopt_listed_push_clones(reload, &repos);
    fill_library(reload);
    reload
        .github_catalog_locals
        .borrow_mut()
        .insert(slug.to_ascii_lowercase(), path.to_path_buf());
    let list = reload.github_catalog_list.borrow().clone();
    if let Some(list) = list {
        paint_github_catalog_row_cloned(reload, &list, slug);
    }
    let showing = center_preview_is_slug(reload, slug);
    if showing {
        paint_github_catalog_preview(reload, Some(slug));
    }
    reload.post_toast(adw::Toast::new(&format!(
        "Cloned {}",
        recents::basename_label(path)
    )));
    super::clone_open::finish(reload, slug, path, then);
}

/// The window's one queue owner. Catalog clone, Clone & Archive, and the panel share it.
pub(crate) fn ensure_clone_owner(reload: &HistoryReload) -> Rc<super::clone_panel::PanelQueue> {
    let existing = reload.clone_owner.borrow().clone();
    if let Some(owner) = existing {
        return owner;
    }
    let projects = crate::settings::load_projects_folder(reload.settings.as_ref())
        .unwrap_or_else(|| std::path::PathBuf::from("."));
    let parent = app_window_parent(reload);
    let known = {
        let locals = Rc::clone(&reload.github_catalog_locals);
        let dest_projects = projects.clone();
        move |repo: &crate::github::GithubRepoRef| {
            let key = repo.slug().to_ascii_lowercase();
            let in_catalog = locals.borrow().contains_key(&key);
            in_catalog || dest_projects.join(&repo.name).exists()
        }
    };
    let bound = super::clone_panel::present_queue_panel(
        &parent,
        Rc::clone(&reload.clone_queue),
        super::clone_panel::production_clone_source(&projects),
        Arc::new(crate::host::linux::common::github::AnonymousSoup3Lookup),
        known,
        false,
    );
    let busy = Arc::clone(&reload.clone_record_busy);
    bound.set_record(Arc::new(move |slug, dest| {
        record_finished_clone(&busy, slug, dest)
    }));
    let landed = reload.clone();
    bound.set_on_landed(Rc::new(move |slug, dest| {
        {
            let mut locals = landed.github_catalog_locals.borrow_mut();
            locals.insert(slug.to_ascii_lowercase(), dest.clone());
        }
        super::library_picker::fill_library(&landed);
        let list = landed.github_catalog_list.borrow().clone();
        let empty = landed.github_catalog_empty.borrow().clone();
        if let (Some(list), Some(empty)) = (list, empty) {
            super::library_picker::fill_github_catalog_rows(&landed, &list, &empty, false);
        }
        landed.post_toast(adw::Toast::new(&format!(
            "Cloned {}",
            recents::basename_label(dest)
        )));
    }));
    let success_reload = reload.clone();
    bound.set_on_success(Rc::new(move || {
        super::island::play_app_success(&success_reload)
    }));
    let state_reload = reload.clone();
    bound.set_on_state_change(Rc::new(move || {
        super::library_picker::sync_catalog_clone_header(&state_reload);
    }));
    *reload.clone_owner.borrow_mut() = Some(Rc::clone(&bound));
    bound
}

/// Open the Clone panel on this window's queue. A second open reuses that queue.
pub(crate) fn open_clone_panel(reload: &HistoryReload) -> Rc<super::clone_panel::PanelQueue> {
    let bound = ensure_clone_owner(reload);
    bound.panel.window.present();
    bound.panel.view.grab_focus();
    bound
}

fn app_window_parent(reload: &HistoryReload) -> gtk::Window {
    if let Some(window) = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
    {
        return window;
    }
    for widget in gtk::Window::list_toplevels() {
        if let Ok(window) = widget.downcast::<adw::ApplicationWindow>() {
            return window.upcast();
        }
    }
    let window = gtk::Window::new();
    #[cfg(test)]
    crate::test_support::track_window(&window);
    window
}

fn record_finished_clone(
    busy: &Arc<std::sync::Mutex<std::collections::HashSet<std::path::PathBuf>>>,
    slug: &str,
    dest: &std::path::Path,
) -> Result<(), String> {
    let Some((owner, name)) = slug.split_once('/') else {
        return Err("The clone source is not owner/name.".into());
    };
    let repo = crate::github::GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    };
    {
        let mut set = busy
            .lock()
            .map_err(|_| "Pull could not wait for the clone record.".to_string())?;
        set.insert(dest.to_path_buf());
    }
    let (about, stars) = crate::github::anonymous_about(
        &crate::host::linux::common::github::AnonymousSoup3Lookup,
        &repo,
    );
    let record = crate::worktree::clone_record::CloneRecord {
        source: repo,
        about,
        stars,
    };
    let recorded = crate::worktree::clone_record::record_clone(dest, &record)
        .map(|_| ())
        .map_err(|err| err.message().to_string());
    if let Ok(mut set) = busy.lock() {
        set.remove(dest);
    }
    recorded
}

/// Shared clone progress area (step 5): **Cancel all** top-right, the bar
/// with line 1, and line 2 (queue progress) under it.
#[derive(Clone)]
pub(crate) struct CloneProgressArea {
    pub(crate) root: gtk::Box,
    pub(crate) bar: gtk::ProgressBar,
    pub(crate) queue_label: gtk::Label,
    pub(crate) cancel_all: gtk::Button,
    queue: Rc<RefCell<library::clone_queue::CloneQueue>>,
}

impl CloneProgressArea {
    pub(crate) fn new(queue: Rc<RefCell<library::clone_queue::CloneQueue>>) -> Self {
        let cancel_all = gtk::Button::builder()
            .label("Cancel all")
            .tooltip_text("Stop the running clone and clear the queue")
            .halign(gtk::Align::End)
            .hexpand(true)
            .visible(false)
            .build();
        let top = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        top.append(&cancel_all);
        let bar = gtk::ProgressBar::builder()
            .show_text(true)
            .text("Cloning…")
            .hexpand(true)
            .build();
        bar.update_property(&[gtk::accessible::Property::Label("Clone progress")]);
        let queue_label = gtk::Label::builder()
            .xalign(0.0)
            .css_classes(["dim-label", "caption"])
            .visible(false)
            .build();
        let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
        root.append(&top);
        root.append(&bar);
        root.append(&queue_label);
        let area = Self {
            root,
            bar,
            queue_label,
            cancel_all,
            queue,
        };
        area.cancel_all.connect_clicked(clone!(
            #[strong(rename_to = queue)]
            area.queue,
            #[weak(rename_to = label)]
            area.queue_label,
            move |button| {
                queue.borrow_mut().cancel_all();
                let busy = queue.borrow().busy();
                let line = queue.borrow().queue_line();
                paint_clone_area(busy, line.as_deref(), button, &label);
            }
        ));
        area.sync();
        area
    }

    #[cfg(test)]
    fn start(&self, cancel: &Arc<AtomicBool>) {
        // Tests paint a busy queue. Catalog clones enqueue instead of starting here.
        let _ = self
            .queue
            .borrow_mut()
            .start(library::clone_queue::CloneItem {
                cancel: cancel.clone(),
            });
        self.sync();
    }

    #[cfg(test)]
    fn finish(&self) {
        self.queue.borrow_mut().finish();
        self.sync();
    }

    pub(crate) fn sync(&self) {
        let busy = self.queue.borrow().busy();
        let line = self.queue.borrow().queue_line();
        paint_clone_area(busy, line.as_deref(), &self.cancel_all, &self.queue_label);
    }
}

fn paint_clone_area(
    busy: bool,
    line: Option<&str>,
    cancel_all: &gtk::Button,
    queue_label: &gtk::Label,
) {
    cancel_all.set_visible(busy);
    queue_label.set_visible(line.is_some());
    queue_label.set_label(line.unwrap_or(""));
}

fn path_has_origin(path: &std::path::Path) -> bool {
    git::list_remotes(path)
        .ok()
        .is_some_and(|remotes| remotes.iter().any(|remote| remote.name == "origin"))
}

pub(crate) fn confirm_github_create(reload: &HistoryReload) {
    present_github_create(reload);
}

fn remember_taken_github_name(reload: &HistoryReload, login: &str, name: &str) {
    let login = login.trim();
    if login.is_empty() || name.trim().is_empty() {
        return;
    }
    if github::github_publish_name_taken(login, name, &reload.github_repos.borrow()) {
        return;
    }
    reload.github_repos.borrow_mut().insert(
        0,
        github::GithubRemoteRepo::new(
            login,
            name.trim(),
            format!("https://github.com/{login}/{}.git", name.trim()),
            true,
        ),
    );
}

/// Open Repository Center. Standalone create does not push.
pub(crate) fn present_github_create(reload: &HistoryReload) {
    if !github::github_create_repo_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    reload.github_catalog_create_keep_origin.set(false);
    *reload.github_catalog_create_name.borrow_mut() = Some(String::new());
    present_github_catalog(reload);
    if reload.github_catalog_pane.borrow().is_none() {
        return;
    }
    if !catalog_has_unlinked_open(reload) {
        reload.github_catalog_create_name.borrow_mut().take();
        reload.post_toast(adw::Toast::new(
            "Open a local repository that is not on GitHub.",
        ));
    }
}

enum GithubCreateJob {
    Created(github::GithubRemoteRepo),
    NameTaken,
    SessionInvalid,
    Forbidden,
    Cancelled,
    ConnectionLost,
    Failed(String),
}

fn create_job_from_error(err: github::GitHubError) -> GithubCreateJob {
    match err {
        github::GitHubError::SessionInvalid => GithubCreateJob::SessionInvalid,
        github::GitHubError::HttpStatus(403) => GithubCreateJob::Forbidden,
        other => {
            let text = other.to_string();
            if github::github_git_error_is_connection_lost(&text) {
                GithubCreateJob::ConnectionLost
            } else {
                GithubCreateJob::Failed(text)
            }
        }
    }
}

fn reenable_catalog_create_push(reload: &HistoryReload) {
    super::center_panel::paint_center_selection(reload);
}

/// Network create for Create & Push. The progress window opens before any request.
fn launch_github_create_and_push(
    reload: &HistoryReload,
    path: std::path::PathBuf,
    name: String,
    owner: String,
    private: bool,
    description: Option<String>,
    license_template: Option<String>,
    keep_origin: bool,
    add_origin: bool,
    make_folder: bool,
    login: String,
    access_token: String,
    client_id: String,
) {
    let guard = match reload
        .repo_busy
        .begin(&path, super::repo_busy::BusyKind::Creating)
    {
        Ok(guard) => guard,
        Err(kind) => {
            let name = crate::recents::basename_label(&path);
            reload.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &name, kind,
            )));
            return;
        }
    };
    present_create_push_popup(reload);
    set_create_push_step(reload, "Checking repository name…");
    super::repo_watch::ensure_push_pulse(reload);
    super::center_panel::paint_center_selection(reload);
    let cancel = reload
        .create_push_popup
        .borrow()
        .as_ref()
        .map(|popup| std::sync::Arc::clone(&popup.cancel))
        .unwrap_or_else(|| std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false)));
    let (step_tx, step_rx) = mpsc::channel::<&'static str>();
    let (done_tx, done_rx) = mpsc::channel();
    let worker_name = name.clone();
    let worker_owner = owner.clone();
    let worker_license = license_template.clone();
    std::thread::spawn(move || {
        let cancelled = || cancel.load(std::sync::atomic::Ordering::SeqCst);
        if cancelled() {
            let _ = done_tx.send(GithubCreateJob::Cancelled);
            return;
        }
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let login = login.trim();
        let owner = if worker_owner.trim().is_empty() {
            login.to_string()
        } else {
            worker_owner.trim().to_string()
        };
        if !owner.is_empty()
            && github::github_check_repo_name_is_allowed(github::GithubNetworkReason::UserConfirm)
        {
            let repo = github::GithubRepoRef {
                owner: owner.clone(),
                name: worker_name.clone(),
            };
            match client.repo_name_exists(&transport, &access_token, &repo) {
                Ok(true) => {
                    let _ = done_tx.send(GithubCreateJob::NameTaken);
                    return;
                }
                Ok(false) => {}
                Err(err) => {
                    let _ = done_tx.send(create_job_from_error(err));
                    return;
                }
            }
        }
        if cancelled() {
            let _ = done_tx.send(GithubCreateJob::Cancelled);
            return;
        }
        let _ = step_tx.send("Creating repository…");
        let created = match client.create_github_repo(
            &transport,
            &access_token,
            &owner,
            login,
            &worker_name,
            private,
            description.as_deref(),
            worker_license.as_deref(),
        ) {
            Ok(repo) => repo,
            Err(err) => {
                let _ = done_tx.send(create_job_from_error(err));
                return;
            }
        };
        if cancelled() {
            let _ = done_tx.send(GithubCreateJob::Created(created));
            return;
        }
        let _ = done_tx.send(GithubCreateJob::Created(created));
    });
    let step_rx = RefCell::new(step_rx);
    let done_rx = RefCell::new(done_rx);
    let mut guard = Some(guard);
    glib::timeout_add_local(
        Duration::from_millis(50),
        clone!(
            #[strong]
            reload,
            #[strong]
            path,
            #[strong]
            name,
            #[strong]
            owner,
            move || {
                while let Ok(step) = step_rx.borrow_mut().try_recv() {
                    set_create_push_step(&reload, step);
                }
                if !reload.repo_busy.is_determinate(&path) {
                    if let Some(popup) = reload.create_push_popup.borrow().as_ref() {
                        popup.bar.pulse();
                    }
                    if super::library_picker::center_shows_path(&reload, &path) {
                        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
                            if pane.panel.progress.is_visible() {
                                pane.panel.progress.pulse();
                            }
                        }
                    }
                }
                match done_rx.borrow_mut().try_recv() {
                    Ok(job) => {
                        let cancelled =
                            reload
                                .create_push_popup
                                .borrow()
                                .as_ref()
                                .is_some_and(|popup| {
                                    popup.cancel.load(std::sync::atomic::Ordering::SeqCst)
                                });
                        guard.take();
                        apply_github_create_job(
                            &reload,
                            &path,
                            job,
                            &name,
                            &owner,
                            keep_origin,
                            add_origin,
                            make_folder,
                            cancelled,
                        );
                        glib::ControlFlow::Break
                    }
                    Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
                    Err(mpsc::TryRecvError::Disconnected) => {
                        guard.take();
                        close_create_push_popup(&reload);
                        reenable_catalog_create_push(&reload);
                        reload.post_toast(adw::Toast::new(
                            "The connection was lost. The repository was not created.",
                        ));
                        super::archive_auto::note_archive_hold_cleared(&reload);
                        glib::ControlFlow::Break
                    }
                }
            }
        ),
    );
}

fn apply_github_create_job(
    reload: &HistoryReload,
    path: &std::path::Path,
    job: GithubCreateJob,
    name: &str,
    owner: &str,
    keep_origin: bool,
    add_origin: bool,
    make_folder: bool,
    cancelled: bool,
) {
    if cancelled {
        close_create_push_popup(reload);
        reenable_catalog_create_push(reload);
        if let GithubCreateJob::Created(created) = job {
            reload.post_toast(adw::Toast::new(&format!(
                "Cancelled. {} was created on GitHub. The upload did not start.",
                created.slug()
            )));
        } else {
            reload.post_toast(adw::Toast::new("Cancelled."));
        }
        if !reload.repo_busy.is_busy(path) {
            super::archive_auto::note_archive_hold_cleared(reload);
        }
        return;
    }
    match job {
        GithubCreateJob::Created(created) => {
            set_create_push_step(reload, "Preparing upload…");
            finish_created_github_repo(
                reload,
                path,
                created,
                true,
                keep_origin,
                add_origin,
                make_folder,
            );
        }
        GithubCreateJob::Cancelled => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            reload.post_toast(adw::Toast::new("Cancelled."));
        }
        GithubCreateJob::NameTaken => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            remember_taken_github_name(reload, owner, name);
            reload.post_toast(adw::Toast::new(&github::github_publish_name_taken_copy(
                name,
            )));
        }
        GithubCreateJob::SessionInvalid => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            present_github_session_invalid(
                reload,
                github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
            );
        }
        GithubCreateJob::Forbidden => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            reload.post_toast(adw::Toast::new(
                "GitHub needs Repository Administration (write). Update the App, then Sign out and Sign in.",
            ));
        }
        GithubCreateJob::ConnectionLost => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            reload.post_toast(adw::Toast::new(
                "The connection was lost. The repository was not created.",
            ));
        }
        GithubCreateJob::Failed(text) => {
            close_create_push_popup(reload);
            reenable_catalog_create_push(reload);
            reload.post_toast(adw::Toast::new(&text));
        }
    }
    if !reload.repo_busy.is_busy(path) {
        super::archive_auto::note_archive_hold_cleared(reload);
    }
}

pub(crate) fn do_github_create(
    reload: &HistoryReload,
    path: &std::path::Path,
    name: &str,
    owner: &str,
    private: bool,
    description: Option<&str>,
    license_template: Option<&str>,
    add_origin: bool,
    make_folder: bool,
    push: bool,
    keep_origin: bool,
) {
    if push {
        if !github::github_create_and_push_is_allowed(github::GithubNetworkReason::UserConfirm) {
            return;
        }
    } else if !github::github_create_repo_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.post_toast(adw::Toast::new(
                "Sign in with GitHub to create a repository.",
            ));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
    );
    let login = settings::load_github_login(reload.settings.as_ref());
    let owner = if owner.trim().is_empty() {
        login.trim().to_string()
    } else {
        owner.trim().to_string()
    };
    if github::github_publish_name_taken(&owner, name, &reload.github_repos.borrow()) {
        reload.post_toast(adw::Toast::new(&github::github_publish_name_taken_copy(
            name,
        )));
        return;
    }
    if push {
        if let Some(template) = license_template
            .map(str::trim)
            .filter(|text| !text.is_empty())
        {
            if let Err(err) = prepare_publish_license(reload, path, template) {
                reload.post_toast(adw::Toast::new(&err));
                return;
            }
        }
        launch_github_create_and_push(
            reload,
            path.to_path_buf(),
            name.to_string(),
            owner.clone(),
            private,
            description.map(str::to_string),
            license_template.map(str::to_string),
            keep_origin,
            add_origin,
            make_folder,
            login,
            tokens.access_token,
            crate::host::linux::common::github::effective_client_id(reload.settings.as_ref()),
        );
        return;
    }
    if !owner.is_empty()
        && github::github_check_repo_name_is_allowed(github::GithubNetworkReason::UserConfirm)
    {
        let repo = github::GithubRepoRef {
            owner: owner.clone(),
            name: name.to_string(),
        };
        match client.repo_name_exists(&transport, &tokens.access_token, &repo) {
            Ok(true) => {
                remember_taken_github_name(reload, &owner, name);
                reload.post_toast(adw::Toast::new(&github::github_publish_name_taken_copy(
                    name,
                )));
                return;
            }
            Ok(false) => {}
            Err(github::GitHubError::SessionInvalid) => {
                present_github_session_invalid(
                    reload,
                    github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
                );
                return;
            }
            Err(_) => {}
        }
    }
    let created = match client.create_github_repo(
        &transport,
        &tokens.access_token,
        &owner,
        login.trim(),
        name,
        private,
        description,
        license_template,
    ) {
        Ok(repo) => repo,
        Err(github::GitHubError::SessionInvalid) => {
            present_github_session_invalid(
                reload,
                github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
            );
            return;
        }
        Err(github::GitHubError::HttpStatus(403)) => {
            reload.post_toast(adw::Toast::new(
                "GitHub needs Repository Administration (write). Update the App, then Sign out and Sign in.",
            ));
            return;
        }
        Err(err) => {
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    finish_created_github_repo(
        reload,
        path,
        created,
        push,
        keep_origin,
        add_origin,
        make_folder,
    );
}

fn finish_created_github_repo(
    reload: &HistoryReload,
    path: &std::path::Path,
    created: github::GithubRemoteRepo,
    push: bool,
    keep_origin: bool,
    add_origin: bool,
    make_folder: bool,
) {
    let url = match github::github_origin_url(&created) {
        Ok(url) => url,
        Err(err) => {
            if push {
                close_create_push_popup(reload);
            }
            reload.post_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    reload.github_repos.borrow_mut().insert(0, created.clone());
    paint_github_repo_list(reload, true);
    fill_library(reload);
    let opened_now = reload.opened_repo.borrow().clone();
    let step = github::publish_continuation(
        path,
        opened_now.as_deref(),
        keep_origin,
        path_has_origin(path),
        push,
        add_origin,
    );
    if step.add_origin {
        match git::add_origin(&step.path, &url) {
            Ok(()) => {
                sync_github_home(reload);
                repaint_github_catalog_if_open(reload);
                if !step.push {
                    reload.post_toast(adw::Toast::new(&format!(
                        "Created {} and set origin.",
                        created.slug()
                    )));
                    return;
                }
            }
            Err(err) => {
                if step.push {
                    close_create_push_popup(reload);
                }
                reload.post_toast(adw::Toast::new(&format!(
                    "Created {} on GitHub, but origin was not set: {err}",
                    created.slug()
                )));
                return;
            }
        }
    }
    if step.push {
        let path = step.path;
        match git::list_remotes(&path) {
            Ok(remotes) => {
                let remote_name = git::default_remote_name(&remotes)
                    .unwrap_or("origin")
                    .to_string();
                execute_push(reload, &path, &remotes, &remote_name, true);
            }
            Err(err) => {
                close_create_push_popup(reload);
                reload.post_toast(adw::Toast::new(&format!(
                    "Created {} on GitHub, but remotes could not be listed: {err}",
                    created.slug()
                )));
            }
        }
        return;
    }
    if make_folder {
        let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
            reload.post_toast(adw::Toast::new(&format!(
                "Created {} on GitHub. Set a projects folder to create a local copy.",
                created.slug()
            )));
            return;
        };
        let (id_name, id_email) = settings::load_git_identity(reload.settings.as_ref());
        match library::resolve_clone_destination(&grant, &created.name) {
            Ok(dest) => match std::fs::create_dir_all(&dest) {
                Ok(()) => match library::init_from_library(&grant, &dest, &id_name, &id_email) {
                    Ok(opened) => match git::add_origin(&opened, &url) {
                        Ok(()) => {
                            fill_library(reload);
                            load_history(&opened, reload);
                            reload.post_toast(adw::Toast::new(&format!(
                                "Created {} locally.",
                                created.slug()
                            )));
                            return;
                        }
                        Err(err) => reload.post_toast(adw::Toast::new(&format!(
                            "Created {} on GitHub; local origin failed: {err}",
                            created.slug()
                        ))),
                    },
                    Err(err) => reload.post_toast(adw::Toast::new(&format!(
                        "Created {} on GitHub; local init failed: {err}",
                        created.slug()
                    ))),
                },
                Err(err) => reload.post_toast(adw::Toast::new(&format!(
                    "Created {} on GitHub; could not create folder: {err}",
                    created.slug()
                ))),
            },
            Err(err) => reload.post_toast(adw::Toast::new(&format!(
                "Created {} on GitHub; local folder refused: {err}",
                created.slug()
            ))),
        }
        return;
    }
    reload.post_toast(adw::Toast::new(&format!(
        "Created {} on GitHub.",
        created.slug()
    )));
}

pub(crate) fn github_poll_delay(seconds: u64) -> Duration {
    Duration::from_secs(seconds.max(1))
}

pub(crate) fn do_github_sign_out(reload: &HistoryReload) {
    let _ = apply_github_sign_out(reload, true);
}

/// Clear the saved GitHub session. `announce` shows **Signed out** on success.
/// Returns whether the token and login were cleared.
pub(crate) fn apply_github_sign_out(reload: &HistoryReload, announce: bool) -> bool {
    let login = settings::load_github_login(reload.settings.as_ref());
    let mut store = crate::host::linux::common::github::LibsecretTokenStore::new();
    match crate::host::linux::common::github::sign_out_session(&mut store, reload.settings.as_ref())
    {
        Ok(()) => {
            reload.github_sign_in_repair.set(false);
            sync_github_fix_sign_in_button(reload);
            reload
                .github_token_saved
                .set(matches!(store.load(), Ok(Some(_))));
            fill_account_menu(
                &reload.account_menu,
                reload.settings.as_ref(),
                reload.github_token_saved.get(),
            );
            set_github_account_open(reload, false);
            sync_github_home(reload);
            if reload.github_catalog_dialog.borrow().is_some() {
                if let Some(center) = reload.github_archive_center.borrow().clone() {
                    let on_archives =
                        reload
                            .github_catalog_stack
                            .borrow()
                            .as_ref()
                            .is_some_and(|stack| {
                                stack.visible_child_name().as_deref()
                                    == Some(super::archive_center::ARCHIVE_PAGE)
                            });
                    center.back.set_sensitive(on_archives);
                    center.sign_in.set_visible(on_archives);
                }
                repaint_github_catalog_if_open(reload);
            }
            if announce && !login.is_empty() {
                reload.post_toast(adw::Toast::new("Signed out"));
            }
            true
        }
        Err(err) => {
            reload
                .github_token_saved
                .set(matches!(store.load(), Ok(Some(_))));
            fill_account_menu(
                &reload.account_menu,
                reload.settings.as_ref(),
                reload.github_token_saved.get(),
            );
            set_github_account_open(reload, false);
            sync_github_home(reload);
            if !login.is_empty() {
                reload.post_toast(adw::Toast::new(&err.to_string()));
            }
            false
        }
    }
}

#[cfg(test)]
mod about_edit_size_tests {
    use super::{github_create_dialog_width, ABOUT_EDIT_MARGIN, CREATE_DIALOG_PREF_WIDTH};

    #[test]
    fn create_dialog_width_follows_window_and_caps() {
        assert_eq!(github_create_dialog_width(2000), CREATE_DIALOG_PREF_WIDTH);
        assert_eq!(github_create_dialog_width(400), 400 - ABOUT_EDIT_MARGIN);
        assert_eq!(github_create_dialog_width(10), 1);
    }
}

#[cfg(test)]
mod bug19_clone_confirm_tests {
    use adw::prelude::AlertDialogExt;

    use super::{github_clone_archive_confirm_dialog, github_clone_confirm_dialog};

    #[gtk::test]
    fn bug19_clone_confirm_defaults_to_clone() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let dialog = github_clone_confirm_dialog("Clone o/r?", "body", "Clone");
        assert_eq!(dialog.default_response().as_deref(), Some("clone"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
        assert_eq!(
            dialog.response_appearance("clone"),
            adw::ResponseAppearance::Suggested
        );
    }

    #[gtk::test]
    fn bug19_clone_archive_confirm_defaults_to_archive() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let dialog = github_clone_archive_confirm_dialog("Clone & Archive o/r?", "body");
        assert_eq!(dialog.default_response().as_deref(), Some("archive"));
        assert_eq!(dialog.close_response().as_str(), "cancel");
        assert_eq!(
            dialog.response_appearance("archive"),
            adw::ResponseAppearance::Suggested
        );
    }
}

#[cfg(test)]
mod clone_progress_area_tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::Arc;

    use gtk::prelude::*;

    use super::CloneProgressArea;
    use crate::library::clone_queue::CloneQueue;

    #[gtk::test]
    fn clone_area_paints_queue_state_on_new() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let idle = CloneProgressArea::new(Rc::new(RefCell::new(CloneQueue::default())));
        assert!(!idle.cancel_all.is_visible(), "idle: hidden from the start");
        assert!(!idle.queue_label.is_visible());
        let busy = Rc::new(RefCell::new(CloneQueue::default()));
        assert!(busy
            .borrow_mut()
            .start(crate::library::clone_queue::CloneItem {
                cancel: Arc::new(AtomicBool::new(false)),
            }));
        let area = CloneProgressArea::new(busy);
        assert!(
            area.cancel_all.is_visible(),
            "busy queue: shown from the start"
        );
        assert_eq!(area.queue_label.label(), "1 of 1 · 0 pending");
    }

    #[gtk::test]
    fn cancel_all_sits_top_right_only_while_busy() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let queue = Rc::new(RefCell::new(CloneQueue::default()));
        let area = CloneProgressArea::new(queue.clone());
        let top = area.root.first_child().expect("top row");
        assert_eq!(
            top.last_child().as_ref(),
            Some(area.cancel_all.upcast_ref::<gtk::Widget>()),
            "Cancel all is the last widget of the top row"
        );
        assert_eq!(area.cancel_all.halign(), gtk::Align::End, "right");
        assert!(area.cancel_all.hexpands(), "pushed to the right edge");
        assert_eq!(
            top.next_sibling().as_ref(),
            Some(area.bar.upcast_ref::<gtk::Widget>()),
            "the row sits above the bar"
        );
        assert_eq!(area.cancel_all.label().as_deref(), Some("Cancel all"));
        assert!(!area.cancel_all.is_visible(), "hidden at idle");
        assert!(!area.queue_label.is_visible());

        let cancel = Arc::new(AtomicBool::new(false));
        area.start(&cancel);
        assert!(area.cancel_all.is_visible(), "shown while running");
        assert_eq!(area.queue_label.label(), "1 of 1 · 0 pending");
        area.cancel_all.emit_clicked();
        assert!(
            cancel.load(Ordering::SeqCst),
            "Cancel all sets the clone's flag"
        );
        area.finish();
        assert!(!area.cancel_all.is_visible(), "hidden again at idle");
        assert!(!area.queue_label.is_visible());
    }
}
