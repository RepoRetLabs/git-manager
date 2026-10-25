//! One publish dialog for Create & Push and the Push Commit morph.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
#[cfg(test)]
use std::sync::Arc;
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{EditableExt, WidgetExt};

use super::*;
use crate::git::{self};
use crate::github::{self, TokenStore};
use crate::settings::{self};
use crate::workdir;

/// Write `LICENSE` (when it is not already there) and commit that file.
///
/// Runs before the GitHub create request and before the first push.
pub(crate) fn prepare_publish_license(
    reload: &HistoryReload,
    path: &Path,
    template: &str,
) -> Result<(), String> {
    let text = github::github_license_text(
        template,
        publish_year(),
        &publish_copyright_holder(reload, path),
    )
    .ok_or_else(|| "Choose a license from the list.".to_string())?;
    match workdir::create_file(path, Path::new(""), "LICENSE") {
        Ok(_) => {
            if let Err(err) = workdir::write_file(path, Path::new("LICENSE"), &text) {
                let _ = workdir::delete_path(path, Path::new("LICENSE"));
                return Err(err.to_string());
            }
        }
        Err(workdir::WorkdirError::Exists) => {}
        Err(err) => return Err(err.to_string()),
    }
    git::commit_workdir_file(path, Path::new("LICENSE"), "Add LICENSE")
        .map(|_| ())
        .map_err(|err| format!("Could not commit LICENSE: {err}"))
}

fn publish_year() -> i32 {
    glib::DateTime::now_local()
        .map(|now| now.year())
        .unwrap_or(2026)
}

fn publish_copyright_holder(reload: &HistoryReload, path: &Path) -> String {
    let (stored, _) = settings::load_git_identity(reload.settings.as_ref());
    if !stored.trim().is_empty() {
        return stored.trim().to_string();
    }
    if let Ok(repo) = git::open_repository(path) {
        if let Ok(sig) = repo.signature() {
            let name = sig.name().unwrap_or("").trim().to_string();
            if !name.is_empty() {
                return name;
            }
        }
    }
    let (name, _) = git::default_git_identity();
    if !name.trim().is_empty() {
        return name.trim().to_string();
    }
    let login = settings::load_github_login(reload.settings.as_ref());
    login.trim().to_string()
}

fn publish_about_seed(reload: &HistoryReload, path: &Path) -> String {
    if super::library_picker::catalog_unlinked_preview_is_opened(reload)
        .is_some_and(|preview| preview == path)
    {
        if let Some(pane) = reload.github_catalog_pane.borrow().clone() {
            return composer_buffer_text(&pane.about);
        }
    }
    if reload.opened_repo.borrow().as_deref() == Some(path)
        && reload.github_home.about_box.is_visible()
    {
        let text = composer_buffer_text(&reload.github_home.about_text);
        if !text.trim().is_empty() {
            return text;
        }
    }
    crate::worktree::data::load_local_about(path).unwrap_or_default()
}

fn publish_name_seed(path: &Path, suggested: &str) -> String {
    let suggested = suggested.trim();
    if github::github_path_segment(suggested) {
        return suggested.to_string();
    }
    let base = crate::recents::basename_label(path);
    if github::github_path_segment(&base) {
        base
    } else {
        String::new()
    }
}

fn selected_owner(row: &adw::ComboRow, owners: &[String]) -> String {
    owners
        .get(row.selected() as usize)
        .cloned()
        .unwrap_or_default()
}

fn set_owner_row(row: &adw::ComboRow, owners: &[String], prefer: &str) {
    let labels: Vec<&str> = owners.iter().map(String::as_str).collect();
    let model = gtk::StringList::new(&labels);
    let index = owners
        .iter()
        .position(|item| item.eq_ignore_ascii_case(prefer))
        .unwrap_or(0);
    row.set_model(Some(&model));
    if !owners.is_empty() {
        row.set_selected(u32::try_from(index).unwrap_or(0));
    }
}

/// Cached-list result of one Name lookup. `unreachable` is a failed GET.
#[derive(Clone, Copy)]
struct NameRemote {
    taken: Option<bool>,
    unreachable: bool,
}

impl NameRemote {
    fn pending() -> Self {
        Self {
            taken: None,
            unreachable: false,
        }
    }
}

/// How the Name row asks whether `{owner}/{name}` already exists.
#[derive(Clone)]
enum NameProbe {
    /// `GET` on a worker.
    Live,
    /// Test double for the name lookup.
    #[cfg(test)]
    Injected(Arc<dyn Fn(&str, &str) -> Result<bool, github::GitHubError> + Send + Sync>),
}

struct PublishNameSuffix {
    stack: gtk::Stack,
    spin: gtk::Spinner,
    mark: gtk::Image,
}

fn publish_ready(
    name: &str,
    owner: &str,
    cache: &[github::GithubRemoteRepo],
    remote: NameRemote,
) -> bool {
    let status = github::github_publish_name_status(name, owner, cache);
    let cache_free =
        !owner.trim().is_empty() && status == github::GithubPublishNameStatus::Available;
    if !cache_free {
        return false;
    }
    // A failed lookup is unconfirmed. The cached list still allows Publish.
    // The create request checks the name again.
    if remote.unreachable {
        return true;
    }
    github::github_publish_name_confirmed(status, remote.taken)
}

fn paint_name_mark(
    name_row: &adw::EntryRow,
    suffix: &PublishNameSuffix,
    status: github::GithubPublishNameStatus,
    remote_taken: Option<bool>,
) {
    let kind = github::github_publish_name_mark(status, remote_taken);
    let tip =
        github::github_publish_name_mark_tooltip(status, remote_taken, name_row.text().trim());
    name_row.remove_css_class("error");
    suffix.spin.stop();
    suffix.mark.remove_css_class("change-github-create-name-ok");
    suffix
        .mark
        .remove_css_class("change-github-create-name-bad");
    match kind {
        github::GithubPublishNameMark::None => {
            suffix.stack.set_visible(false);
            suffix.mark.set_tooltip_text(None);
        }
        github::GithubPublishNameMark::Ok => {
            suffix
                .mark
                .set_icon_name(Some(github::github_publish_name_ok_icon()));
            suffix.mark.add_css_class("change-github-create-name-ok");
            suffix.mark.set_tooltip_text(tip.as_deref());
            suffix.stack.set_visible_child(&suffix.mark);
            suffix.stack.set_visible(true);
        }
        github::GithubPublishNameMark::Bad => {
            suffix
                .mark
                .set_icon_name(Some(github::github_publish_name_bad_icon()));
            suffix.mark.add_css_class("change-github-create-name-bad");
            suffix.mark.set_tooltip_text(tip.as_deref());
            suffix.stack.set_visible_child(&suffix.mark);
            suffix.stack.set_visible(true);
            name_row.add_css_class("error");
        }
    }
}

fn show_name_spin(name_row: &adw::EntryRow, suffix: &PublishNameSuffix) {
    name_row.remove_css_class("error");
    suffix.stack.set_visible_child(&suffix.spin);
    suffix.stack.set_visible(true);
    suffix.spin.start();
}

/// `GET /repos/{owner}/{name}` for the Name row.
///
/// Typing in the open publish dialog is the confirm for this lookup.
fn publish_name_exists(
    client_id: &str,
    access_token: &str,
    owner: &str,
    name: &str,
) -> Result<bool, github::GitHubError> {
    // Typing a name in the open publish dialog is the confirm for this GET.
    if !github::github_check_repo_name_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return Err(github::GitHubError::Transport(
            "repository name check is not allowed".into(),
        ));
    }
    let transport = crate::host::linux::common::github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id);
    let repo = github::GithubRepoRef {
        owner: owner.to_string(),
        name: name.to_string(),
    };
    client.repo_name_exists(&transport, access_token, &repo)
}

fn name_suffix() -> PublishNameSuffix {
    let spin = gtk::Spinner::builder()
        .width_request(16)
        .height_request(16)
        .css_classes(["change-github-create-name-spin"])
        .build();
    let mark = gtk::Image::builder()
        .pixel_size(16)
        .css_classes(["change-github-create-name-mark"])
        .build();
    let stack = gtk::Stack::new();
    stack.add_named(&spin, Some("spin"));
    stack.add_named(&mark, Some("mark"));
    stack.set_visible(false);
    PublishNameSuffix { stack, spin, mark }
}

/// Name suffix: spinner while a lookup runs, then the free or taken mark.
fn bind_publish_name_mark(
    dialog: &adw::AlertDialog,
    name_row: &adw::EntryRow,
    owner_row: &adw::ComboRow,
    owners: &Rc<RefCell<Vec<String>>>,
    repos: &Rc<RefCell<Vec<github::GithubRemoteRepo>>>,
    alive: &Rc<Cell<bool>>,
    remote: &Rc<Cell<NameRemote>>,
    probe: NameProbe,
    client_id: String,
    on_session_invalid: Rc<dyn Fn()>,
) -> PublishNameSuffix {
    let suffix = name_suffix();
    name_row.add_suffix(&suffix.stack);
    let generation = Rc::new(Cell::new(0u64));
    let debounce: Rc<RefCell<Option<glib::SourceId>>> = Rc::new(RefCell::new(None));
    let schedule = {
        let dialog = dialog.clone();
        let name_row = name_row.clone();
        let owner_row = owner_row.clone();
        let owners = Rc::clone(owners);
        let repos = Rc::clone(repos);
        let alive = Rc::clone(alive);
        let remote = Rc::clone(remote);
        let generation = Rc::clone(&generation);
        let debounce = Rc::clone(&debounce);
        let suffix_stack = suffix.stack.clone();
        let suffix_spin = suffix.spin.clone();
        let suffix_mark = suffix.mark.clone();
        let probe = probe.clone();
        let client_id = client_id.clone();
        let on_session_invalid = Rc::clone(&on_session_invalid);
        Rc::new(move || {
            let name = name_row.text().to_string();
            let owners_now = owners.borrow().clone();
            let owner = selected_owner(&owner_row, &owners_now);
            let cache = repos.borrow().clone();
            let status = github::github_publish_name_status(&name, &owner, &cache);
            let ticket = generation.get().saturating_add(1);
            generation.set(ticket);
            if let Some(id) = debounce.borrow_mut().take() {
                id.remove();
            }
            remote.set(NameRemote::pending());
            let painted = PublishNameSuffix {
                stack: suffix_stack.clone(),
                spin: suffix_spin.clone(),
                mark: suffix_mark.clone(),
            };
            paint_name_mark(&name_row, &painted, status, None);
            dialog.set_response_enabled(
                "publish",
                publish_ready(&name, &owner, &cache, remote.get()),
            );
            if owner.trim().is_empty() || !github::github_publish_name_needs_lookup(status) {
                return;
            }
            let delay = Duration::from_millis(github::GITHUB_CREATE_NAME_LOOKUP_MS);
            let dialog = dialog.clone();
            let name_row = name_row.clone();
            let owner_row = owner_row.clone();
            let owners = Rc::clone(&owners);
            let repos = Rc::clone(&repos);
            let alive = Rc::clone(&alive);
            let remote = Rc::clone(&remote);
            let generation = Rc::clone(&generation);
            let debounce_slot = Rc::clone(&debounce);
            let painted = PublishNameSuffix {
                stack: suffix_stack.clone(),
                spin: suffix_spin.clone(),
                mark: suffix_mark.clone(),
            };
            let probe = probe.clone();
            let client_id = client_id.clone();
            let on_session_invalid = Rc::clone(&on_session_invalid);
            let id = glib::timeout_add_local_once(delay, move || {
                debounce_slot.borrow_mut().take();
                if !alive.get() || generation.get() != ticket {
                    return;
                }
                let name = name_row.text().trim().to_string();
                let owners_now = owners.borrow().clone();
                let owner = selected_owner(&owner_row, &owners_now);
                let cache = repos.borrow().clone();
                let status = github::github_publish_name_status(&name, &owner, &cache);
                if owner.is_empty() || !github::github_publish_name_needs_lookup(status) {
                    paint_name_mark(&name_row, &painted, status, None);
                    dialog.set_response_enabled(
                        "publish",
                        publish_ready(&name, &owner, &cache, remote.get()),
                    );
                    return;
                }
                show_name_spin(&name_row, &painted);
                let (tx, rx) = mpsc::channel();
                let looked_name = name.clone();
                let looked_owner = owner.clone();
                match &probe {
                    #[cfg(test)]
                    NameProbe::Injected(check) => {
                        let check = Arc::clone(check);
                        let looked_name = looked_name.clone();
                        let looked_owner = looked_owner.clone();
                        std::thread::spawn(move || {
                            let result = check(&looked_owner, &looked_name);
                            let _ = tx.send(result);
                        });
                    }
                    NameProbe::Live => {
                        let store = crate::host::linux::common::github::LibsecretTokenStore::new();
                        let access = match store.load() {
                            Ok(Some(tokens)) => tokens.access_token,
                            _ => {
                                remote.set(NameRemote {
                                    taken: None,
                                    unreachable: true,
                                });
                                paint_name_mark(&name_row, &painted, status, None);
                                dialog.set_response_enabled(
                                    "publish",
                                    publish_ready(&name, &owner, &cache, remote.get()),
                                );
                                return;
                            }
                        };
                        let client_id = client_id.clone();
                        let worker_owner = looked_owner.clone();
                        let worker_name = looked_name.clone();
                        std::thread::spawn(move || {
                            let result = publish_name_exists(
                                &client_id,
                                &access,
                                &worker_owner,
                                &worker_name,
                            );
                            let _ = tx.send(result);
                        });
                    }
                }
                let rx = RefCell::new(rx);
                let dialog = dialog.clone();
                let name_row = name_row.clone();
                let owner_row = owner_row.clone();
                let owners = Rc::clone(&owners);
                let repos = Rc::clone(&repos);
                let alive = Rc::clone(&alive);
                let remote = Rc::clone(&remote);
                let generation = Rc::clone(&generation);
                let painted = PublishNameSuffix {
                    stack: painted.stack.clone(),
                    spin: painted.spin.clone(),
                    mark: painted.mark.clone(),
                };
                let on_session_invalid = Rc::clone(&on_session_invalid);
                glib::timeout_add_local(Duration::from_millis(50), move || {
                    if !alive.get() || generation.get() != ticket {
                        return glib::ControlFlow::Break;
                    }
                    let message = rx.borrow_mut().try_recv();
                    let result = match message {
                        Ok(result) => result,
                        Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                        Err(mpsc::TryRecvError::Disconnected) => {
                            Err(github::GitHubError::Transport("name check stopped".into()))
                        }
                    };
                    if !alive.get() || generation.get() != ticket {
                        return glib::ControlFlow::Break;
                    }
                    let name_now = name_row.text().trim().to_string();
                    let owners_now = owners.borrow().clone();
                    let owner_now = selected_owner(&owner_row, &owners_now);
                    let cache_now = repos.borrow().clone();
                    if name_now != looked_name || owner_now != looked_owner {
                        return glib::ControlFlow::Break;
                    }
                    let status_now =
                        github::github_publish_name_status(&name_now, &owner_now, &cache_now);
                    match result {
                        Ok(true) => {
                            remote.set(NameRemote {
                                taken: Some(true),
                                unreachable: false,
                            });
                            paint_name_mark(&name_row, &painted, status_now, Some(true));
                        }
                        Ok(false) => {
                            remote.set(NameRemote {
                                taken: Some(false),
                                unreachable: false,
                            });
                            paint_name_mark(&name_row, &painted, status_now, Some(false));
                        }
                        Err(github::GitHubError::SessionInvalid) => {
                            remote.set(NameRemote::pending());
                            paint_name_mark(&name_row, &painted, status_now, None);
                            on_session_invalid();
                        }
                        Err(_) => {
                            remote.set(NameRemote {
                                taken: None,
                                unreachable: true,
                            });
                            paint_name_mark(&name_row, &painted, status_now, None);
                        }
                    }
                    dialog.set_response_enabled(
                        "publish",
                        publish_ready(&name_now, &owner_now, &cache_now, remote.get()),
                    );
                    glib::ControlFlow::Break
                });
            });
            *debounce.borrow_mut() = Some(id);
        }) as Rc<dyn Fn()>
    };
    let on_name = Rc::clone(&schedule);
    name_row.connect_changed(move |_| on_name());
    let on_owner = Rc::clone(&schedule);
    owner_row.connect_selected_notify(move |_| on_owner());
    let alive_stop = Rc::clone(alive);
    let debounce_stop = Rc::clone(&debounce);
    dialog.connect_closed(move |_| {
        alive_stop.set(false);
        if let Some(id) = debounce_stop.borrow_mut().take() {
            id.remove();
        }
    });
    schedule();
    suffix
}

/// Shared Create & Push dialog. `keep_origin` is the missing-repository push path.
pub(crate) fn present_publish_dialog(
    reload: &HistoryReload,
    path: &std::path::Path,
    suggested_name: &str,
    keep_origin: bool,
) {
    if reload.publish_dialog_open.get() {
        return;
    }
    if !github::github_create_and_push_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let path = path.to_path_buf();
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim().to_string();
    if login.is_empty() {
        reload.post_toast(adw::Toast::new(
            "Sign in with GitHub to create a repository and push.",
        ));
        return;
    }
    reload.github_catalog_create_keep_origin.set(keep_origin);
    reload.publish_dialog_open.set(true);
    let owners = Rc::new(RefCell::new(github::github_publish_owners(&login, &[])));
    let name_row = adw::EntryRow::builder()
        .title("Name")
        .text(publish_name_seed(&path, suggested_name))
        .build();
    let owner_row = adw::ComboRow::builder().title("Owner").build();
    let owners_now = owners.borrow().clone();
    set_owner_row(&owner_row, &owners_now, &login);
    let about_row = adw::EntryRow::builder()
        .title("About")
        .text(publish_about_seed(reload, &path))
        .build();
    let private_row = adw::SwitchRow::builder()
        .title("Private")
        .active(github::github_publish_private_default())
        .build();
    let license_labels = github::github_license_menu_labels();
    let license_refs: Vec<&str> = license_labels.iter().map(String::as_str).collect();
    let license_row = adw::ComboRow::builder()
        .title("License")
        .model(&gtk::StringList::new(&license_refs))
        .selected(0)
        .build();
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&name_row);
    fields.append(&owner_row);
    fields.append(&about_row);
    fields.append(&private_row);
    fields.append(&license_row);
    let dialog = adw::AlertDialog::builder()
        .heading(github::GITHUB_CATALOG_CREATE_PUSH)
        .body("This creates the GitHub repository, then uploads these commits.")
        .build();
    dialog.set_extra_child(Some(&fields));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("publish", github::GITHUB_CATALOG_CREATE_PUSH);
    dialog.set_response_appearance("publish", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("publish"));
    dialog.set_close_response("cancel");
    let alive = Rc::new(Cell::new(true));
    let remote = Rc::new(Cell::new(NameRemote::pending()));
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let on_session_invalid = {
        let reload = reload.clone();
        Rc::new(move || {
            present_github_session_invalid(
                &reload,
                github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
            );
        }) as Rc<dyn Fn()>
    };
    bind_publish_name_mark(
        &dialog,
        &name_row,
        &owner_row,
        &owners,
        &reload.github_repos,
        &alive,
        &remote,
        NameProbe::Live,
        client_id,
        on_session_invalid,
    );
    dialog.connect_closed(clone!(
        #[strong]
        reload,
        #[strong]
        alive,
        move |_| {
            alive.set(false);
            reload.publish_dialog_open.set(false);
        }
    ));
    load_publish_orgs(reload, &owner_row, &owners, &alive, &login);
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            name_row,
            #[strong]
            owner_row,
            #[strong]
            owners,
            #[strong]
            about_row,
            #[strong]
            private_row,
            #[strong]
            license_row,
            #[strong]
            path,
            #[strong]
            remote,
            move |_, response| {
                if response != "publish" {
                    return;
                }
                let name = name_row.text().trim().to_string();
                let owners_now = owners.borrow().clone();
                let owner = selected_owner(&owner_row, &owners_now);
                let cache = reload.github_repos.borrow().clone();
                let remote_now = remote.get();
                if !publish_ready(&name, &owner, &cache, remote_now) {
                    reload.post_toast(adw::Toast::new("Enter a repository name that is free."));
                    return;
                }
                let description = github::github_clamp_repo_description(about_row.text().as_str());
                let _ = crate::worktree::data::store_local_about(&path, &description, false);
                let description = if description.is_empty() {
                    None
                } else {
                    Some(description)
                };
                let license = github::github_license_template_at(license_row.selected() as usize);
                do_github_create(
                    &reload,
                    &path,
                    &name,
                    &owner,
                    private_row.is_active(),
                    description.as_deref(),
                    license,
                    false,
                    false,
                    true,
                    keep_origin,
                );
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn load_publish_orgs(
    reload: &HistoryReload,
    owner_row: &adw::ComboRow,
    owners: &Rc<RefCell<Vec<String>>>,
    alive: &Rc<Cell<bool>>,
    login: &str,
) {
    if !github::github_list_orgs_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let store = crate::host::linux::common::github::LibsecretTokenStore::new();
    let Ok(Some(tokens)) = store.load() else {
        return;
    };
    let client_id =
        crate::host::linux::common::github::effective_client_id(reload.settings.as_ref());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = crate::host::linux::common::github::Soup3Transport::new();
        let client = github::GitHubClient::new(client_id);
        let result = client.list_user_orgs(&transport, &tokens.access_token);
        let _ = tx.send(result);
    });
    let rx = RefCell::new(rx);
    let owner_row = owner_row.clone();
    let owners = Rc::clone(owners);
    let alive = Rc::clone(alive);
    let login = login.to_string();
    let reload = reload.clone();
    glib::timeout_add_local(Duration::from_millis(50), move || {
        match rx.borrow_mut().try_recv() {
            Ok(Ok(orgs)) => {
                if alive.get() {
                    let current = owners.borrow().clone();
                    let selected = selected_owner(&owner_row, &current);
                    let prefer = if selected.is_empty() {
                        login.clone()
                    } else {
                        selected
                    };
                    let merged = github::github_publish_owners(&login, &orgs);
                    *owners.borrow_mut() = merged;
                    let snapshot = owners.borrow().clone();
                    set_owner_row(&owner_row, &snapshot, &prefer);
                }
                glib::ControlFlow::Break
            }
            Ok(Err(github::GitHubError::SessionInvalid)) => {
                if alive.get() {
                    present_github_session_invalid(
                        &reload,
                        github::AccountChrome::GITHUB_SESSION_INVALID_TOAST,
                    );
                }
                glib::ControlFlow::Break
            }
            Ok(Err(_)) => glib::ControlFlow::Break,
            Err(mpsc::TryRecvError::Empty) => glib::ControlFlow::Continue,
            Err(mpsc::TryRecvError::Disconnected) => glib::ControlFlow::Break,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{mpsc, Arc, Mutex};

    struct Gate {
        calls: Mutex<Vec<(String, String)>>,
        waiters: Mutex<Vec<mpsc::Sender<Result<bool, github::GitHubError>>>>,
    }

    impl Gate {
        fn new() -> Arc<Self> {
            Arc::new(Self {
                calls: Mutex::new(Vec::new()),
                waiters: Mutex::new(Vec::new()),
            })
        }

        fn probe(self: &Arc<Self>) -> NameProbe {
            let gate = Arc::clone(self);
            NameProbe::Injected(Arc::new(move |owner, name| gate.call(owner, name)))
        }

        fn call(&self, owner: &str, name: &str) -> Result<bool, github::GitHubError> {
            let (tx, rx) = mpsc::channel();
            self.calls
                .lock()
                .expect("calls")
                .push((owner.to_string(), name.to_string()));
            self.waiters.lock().expect("waiters").push(tx);
            rx.recv()
                .unwrap_or(Err(github::GitHubError::Transport("lookup dropped".into())))
        }

        fn release_next(&self, result: Result<bool, github::GitHubError>) {
            let tx = self.waiters.lock().expect("waiters").remove(0);
            let _ = tx.send(result);
        }

        fn release_all(&self) {
            let waiters = std::mem::take(&mut *self.waiters.lock().expect("waiters"));
            for tx in waiters {
                let _ = tx.send(Err(github::GitHubError::Transport("test end".into())));
            }
        }

        fn calls(&self) -> Vec<(String, String)> {
            self.calls.lock().expect("calls").clone()
        }
    }

    struct Release<'a>(&'a Gate);

    impl Drop for Release<'_> {
        fn drop(&mut self) {
            self.0.release_all();
        }
    }

    struct Harness {
        dialog: adw::AlertDialog,
        name_row: adw::EntryRow,
        owner_row: adw::ComboRow,
        suffix: PublishNameSuffix,
        gate: Arc<Gate>,
    }

    fn harness(cache: Vec<github::GithubRemoteRepo>) -> Harness {
        let _ = adw::init();
        let dialog = adw::AlertDialog::builder()
            .heading("Create & Push")
            .body("Upload")
            .build();
        dialog.add_response("publish", "Create & Push");
        dialog.set_response_enabled("publish", false);
        let name_row = adw::EntryRow::builder().title("Name").build();
        let owner_row = adw::ComboRow::builder().title("Owner").build();
        let owners = Rc::new(RefCell::new(vec![
            "octocat".to_string(),
            "acme".to_string(),
        ]));
        let owners_now = owners.borrow().clone();
        set_owner_row(&owner_row, &owners_now, "octocat");
        let repos = Rc::new(RefCell::new(cache));
        let alive = Rc::new(Cell::new(true));
        let remote = Rc::new(Cell::new(NameRemote::pending()));
        let gate = Gate::new();
        let suffix = bind_publish_name_mark(
            &dialog,
            &name_row,
            &owner_row,
            &owners,
            &repos,
            &alive,
            &remote,
            gate.probe(),
            String::new(),
            Rc::new(|| {}),
        );
        Harness {
            dialog,
            name_row,
            owner_row,
            suffix,
            gate,
        }
    }

    fn pump_for(ms: u64) {
        crate::test_support::pump_for(ms);
    }

    #[test]
    fn network_error_allows_publish_when_the_cache_says_free() {
        let cache = [];
        assert!(!publish_ready(
            "app",
            "octocat",
            &cache,
            NameRemote::pending()
        ));
        assert!(publish_ready(
            "app",
            "octocat",
            &cache,
            NameRemote {
                taken: None,
                unreachable: true,
            },
        ));
        assert!(!publish_ready(
            "app",
            "octocat",
            &cache,
            NameRemote {
                taken: Some(true),
                unreachable: false,
            },
        ));
        assert!(publish_ready(
            "app",
            "octocat",
            &cache,
            NameRemote {
                taken: Some(false),
                unreachable: false,
            },
        ));
        assert!(!publish_ready(
            "a/b",
            "octocat",
            &cache,
            NameRemote {
                taken: None,
                unreachable: true,
            },
        ));
    }

    #[gtk::test]
    fn typing_a_free_name_shows_the_ok_mark_and_enables_publish() {
        let ui = harness(Vec::new());
        let _release = Release(&ui.gate);
        ui.name_row.set_text("notes");
        crate::test_support::pump_until("the name lookup starts", || ui.gate.calls().len() == 1);
        assert!(ui.suffix.spin.is_spinning());
        assert!(ui
            .suffix
            .spin
            .has_css_class("change-github-create-name-spin"));
        ui.gate.release_next(Ok(false));
        crate::test_support::pump_until("a free name shows the ok mark", || {
            ui.suffix.mark.icon_name().as_deref() == Some(github::github_publish_name_ok_icon())
        });
        assert!(ui.suffix.mark.has_css_class("change-github-create-name-ok"));
        assert!(ui
            .suffix
            .mark
            .has_css_class("change-github-create-name-mark"));
        assert!(ui.dialog.is_response_enabled("publish"));
        assert!(!ui.name_row.has_css_class("error"));
    }

    #[gtk::test]
    fn a_remotely_taken_name_shows_the_bad_mark_and_disables_publish() {
        let ui = harness(Vec::new());
        let _release = Release(&ui.gate);
        ui.name_row.set_text("notes");
        crate::test_support::pump_until("the taken-name lookup starts", || {
            ui.gate.calls().len() == 1
        });
        ui.gate.release_next(Ok(true));
        crate::test_support::pump_until("a taken name shows the bad mark", || {
            ui.suffix.mark.icon_name().as_deref() == Some(github::github_publish_name_bad_icon())
        });
        assert!(ui
            .suffix
            .mark
            .has_css_class("change-github-create-name-bad"));
        assert!(ui.name_row.has_css_class("error"));
        assert!(!ui.dialog.is_response_enabled("publish"));
    }

    #[gtk::test]
    fn an_invalid_name_marks_bad_without_a_lookup() {
        let ui = harness(Vec::new());
        let _release = Release(&ui.gate);
        ui.name_row.set_text("a/b");
        assert_eq!(
            ui.suffix.mark.icon_name().as_deref(),
            Some(github::github_publish_name_bad_icon())
        );
        assert!(ui.name_row.has_css_class("error"));
        assert!(!ui.dialog.is_response_enabled("publish"));
        pump_for(450);
        assert!(ui.gate.calls().is_empty());
        assert!(!ui.suffix.spin.is_spinning());
    }

    #[gtk::test]
    fn a_cached_taken_name_marks_bad_without_a_lookup() {
        let cache = vec![github::GithubRemoteRepo::new(
            "octocat", "app", "origin", true,
        )];
        let ui = harness(cache);
        let _release = Release(&ui.gate);
        ui.name_row.set_text("app");
        assert_eq!(
            ui.suffix.mark.icon_name().as_deref(),
            Some(github::github_publish_name_bad_icon())
        );
        pump_for(450);
        assert!(ui.gate.calls().is_empty());
        assert!(!ui.dialog.is_response_enabled("publish"));
    }

    #[gtk::test]
    fn a_stale_lookup_for_an_earlier_name_is_ignored() {
        let ui = harness(Vec::new());
        let _release = Release(&ui.gate);
        ui.name_row.set_text("alpha");
        crate::test_support::pump_until("the first name lookup starts", || {
            ui.gate.calls().len() == 1
        });
        ui.name_row.set_text("beta");
        ui.gate.release_next(Ok(false));
        pump_for(200);
        assert_ne!(
            ui.suffix.mark.icon_name().as_deref(),
            Some(github::github_publish_name_ok_icon())
        );
        assert!(!ui.dialog.is_response_enabled("publish"));
        crate::test_support::pump_until("the renamed lookup starts", || ui.gate.calls().len() == 2);
        assert!(!ui.dialog.is_response_enabled("publish"));
        assert_eq!(ui.gate.calls()[1].1, "beta");
        ui.gate.release_next(Ok(true));
        crate::test_support::pump_until("the later name shows the bad mark", || {
            ui.suffix.mark.icon_name().as_deref() == Some(github::github_publish_name_bad_icon())
        });
        assert!(ui.name_row.has_css_class("error"));
        assert!(!ui.dialog.is_response_enabled("publish"));
    }

    #[gtk::test]
    fn changing_owner_runs_the_lookup_again() {
        let ui = harness(Vec::new());
        let _release = Release(&ui.gate);
        ui.name_row.set_text("app");
        crate::test_support::pump_until("the lookup for the first owner starts", || {
            ui.gate.calls().len() == 1
        });
        assert_eq!(
            ui.gate.calls()[0],
            ("octocat".to_string(), "app".to_string())
        );
        ui.owner_row.set_selected(1);
        crate::test_support::pump_until("changing owner runs the lookup again", || {
            ui.gate.calls().len() == 2
        });
        assert_eq!(ui.gate.calls()[1], ("acme".to_string(), "app".to_string()));
        ui.gate.release_next(Ok(false));
        ui.gate.release_next(Ok(false));
        crate::test_support::pump_until("the name is free for the new owner", || {
            ui.suffix.mark.icon_name().as_deref() == Some(github::github_publish_name_ok_icon())
        });
        assert!(ui.dialog.is_response_enabled("publish"));
    }
}
