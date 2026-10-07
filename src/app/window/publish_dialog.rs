//! One publish dialog for Create & Push and the Push Commit morph.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;
use std::sync::mpsc;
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

fn publish_ready(name: &str, owner: &str, cache: &[github::GithubRemoteRepo]) -> bool {
    !owner.trim().is_empty()
        && github::github_publish_name_status(name, owner, cache)
            == github::GithubPublishNameStatus::Available
}

/// Shared Create & Push dialog. `keep_origin` is the missing-repository push path.
pub(crate) fn present_publish_dialog(
    reload: &HistoryReload,
    suggested_name: &str,
    keep_origin: bool,
) {
    if reload.publish_dialog_open.get() {
        return;
    }
    if !github::github_create_and_push_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        reload
            .overlay
            .add_toast(adw::Toast::new("Open a repository first."));
        return;
    };
    let login = settings::load_github_login(reload.settings.as_ref());
    let login = login.trim().to_string();
    if login.is_empty() {
        reload.overlay.add_toast(adw::Toast::new(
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
    set_owner_row(&owner_row, &owners.borrow(), &login);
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
    let sync = {
        let dialog = dialog.clone();
        let name_row = name_row.clone();
        let owner_row = owner_row.clone();
        let owners = Rc::clone(&owners);
        let reload = reload.clone();
        move || {
            let owner = selected_owner(&owner_row, &owners.borrow());
            let ready = publish_ready(&name_row.text(), &owner, &reload.github_repos.borrow());
            dialog.set_response_enabled("publish", ready);
        }
    };
    sync();
    let sync_name = sync.clone();
    name_row.connect_changed(move |_| sync_name());
    let sync_owner = sync.clone();
    owner_row.connect_selected_notify(move |_| sync_owner());
    let alive = Rc::new(Cell::new(true));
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
    load_publish_orgs(reload, &owner_row, &owners, &alive, &login, sync);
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
            move |_, response| {
                if response != "publish" {
                    return;
                }
                let name = name_row.text().trim().to_string();
                let owner = selected_owner(&owner_row, &owners.borrow());
                let cache = reload.github_repos.borrow().clone();
                if !publish_ready(&name, &owner, &cache) {
                    reload
                        .overlay
                        .add_toast(adw::Toast::new("Enter a repository name that is free."));
                    return;
                }
                let description = github::github_clamp_repo_description(about_row.text().as_str());
                if let Some(path) = reload.opened_repo.borrow().clone() {
                    let _ = crate::worktree::data::store_local_about(&path, &description, false);
                }
                let description = if description.is_empty() {
                    None
                } else {
                    Some(description)
                };
                let license = github::github_license_template_at(license_row.selected() as usize);
                do_github_create(
                    &reload,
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
    sync: impl Fn() + Clone + 'static,
) {
    if !github::github_list_orgs_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let store = github::LibsecretTokenStore::new();
    let Ok(Some(tokens)) = store.load() else {
        return;
    };
    let client_id = github::effective_client_id(reload.settings.as_ref());
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let transport = github::Soup3Transport::new();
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
                    let prefer = {
                        let current = owners.borrow();
                        let selected = selected_owner(&owner_row, &current);
                        if selected.is_empty() {
                            login.clone()
                        } else {
                            selected
                        }
                    };
                    let merged = github::github_publish_owners(&login, &orgs);
                    *owners.borrow_mut() = merged;
                    set_owner_row(&owner_row, &owners.borrow(), &prefer);
                    sync();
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
