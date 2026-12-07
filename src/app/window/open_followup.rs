//! Open a repository, then finish the click that asked for it.
//!
//! Resolve, Stage, and Open to Commit on a closed repository open it first.
//! An unsaved-edits prompt keeps the follow-up and runs it only when that
//! open takes. Cancelling the prompt runs nothing.

use std::path::Path;

use super::session::HistoryReload;

/// The click to finish after `path` is the open repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OpenFollowup {
    /// Stage every unstaged path and focus the commit subject.
    StageDirty,
    /// Show the GitHub tab and focus the file list. Stages nothing.
    ShowCommit,
    /// Conflict view for `path`, or a toast when none remain.
    ResolveConflicts,
    /// Files tab, root README, Markdown Preview. The name is read when this runs.
    ShowReadme,
}

/// The parked follow-up runs only when `opened` is `target`.
#[must_use]
pub(crate) fn followup_runs(
    opened: Option<&Path>,
    target: &Path,
    then: Option<&OpenFollowup>,
) -> bool {
    then.is_some() && super::library_picker::open_took(opened, target)
}

/// A cancelled unsaved-edits prompt drops the follow-up before the open.
#[must_use]
pub(crate) fn pending_open_followup(
    cancelled: bool,
    opened: Option<&Path>,
    target: &Path,
    then: Option<OpenFollowup>,
) -> Option<OpenFollowup> {
    if cancelled {
        return None;
    }
    let then = then?;
    followup_runs(opened, target, Some(&then)).then_some(then)
}

/// Toast when Resolve's target no longer has conflicts.
#[must_use]
pub(crate) fn no_conflicts_left(name: &str) -> String {
    format!("{name} has no conflicts left.")
}

/// Conflict paths on `path` itself. Empty means the toast, not another repository.
pub(crate) fn resolve_followup_paths(path: &Path) -> Result<Vec<String>, String> {
    crate::git::load_conflicts(path)
        .map(|files| files.into_iter().map(|file| file.path).collect())
        .map_err(|err| err.to_string())
}

/// Open `path` when it is not already open, then run `followup` if that open took.
pub(crate) fn open_then(reload: &HistoryReload, path: &Path, followup: OpenFollowup) {
    let opened = reload.opened_repo.borrow().clone();
    if followup_runs(opened.as_deref(), path, Some(&followup)) {
        run_open_followup(reload, path, followup);
        return;
    }
    let Some(grant) = crate::settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.post_toast(adw::Toast::new("Choose a projects folder first."));
        return;
    };
    let resolved = match crate::library::open_from_library(&grant, path) {
        Ok(resolved) => resolved,
        Err(err) => {
            reload.post_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
            return;
        }
    };
    super::library_picker::close_github_catalog(reload);
    let pending = super::repo_watch::load_history_then(&resolved, reload, Some(followup));
    let Some(followup) = pending else {
        return;
    };
    let opened = reload.opened_repo.borrow().clone();
    if followup_runs(opened.as_deref(), &resolved, Some(&followup)) {
        run_open_followup(reload, &resolved, followup);
    }
}

/// After a parked open finishes, run `then` only when that open took.
pub(crate) fn after_pending_open(reload: &HistoryReload, path: &Path, then: Option<OpenFollowup>) {
    let opened = reload.opened_repo.borrow().clone();
    if let Some(followup) = pending_open_followup(false, opened.as_deref(), path, then) {
        run_open_followup(reload, path, followup);
    }
}

/// Close Repository Center, leave the account page, and show the GitHub tab.
///
/// `ready` runs after the Center closes. A false result leaves the tab as it is.
pub(crate) fn show_commit_tab(reload: &HistoryReload, ready: impl FnOnce() -> bool) -> bool {
    leave_center_and_account(reload);
    if !ready() {
        return false;
    }
    // The subject field is on the GitHub tab.
    super::files_tree::show_repo_tab(reload, crate::workdir::RepoTab::Commits, true);
    true
}

/// Close Repository Center, then leave the account page.
pub(crate) fn leave_center_and_account(reload: &HistoryReload) {
    super::library_picker::close_github_catalog(reload);
    super::files_changes::set_github_account_open(reload, false);
}

/// Show GitHub, close the account page, then open the conflict view.
///
/// Does not close Repository Center. The caller already did that.
pub(crate) fn show_conflicts_tab(reload: &HistoryReload) {
    super::files_tree::show_repo_tab(reload, crate::workdir::RepoTab::Commits, true);
    super::files_changes::set_github_account_open(reload, false);
    super::files_changes::show_open_conflict(reload);
}

fn run_open_followup(reload: &HistoryReload, path: &Path, followup: OpenFollowup) {
    match followup {
        OpenFollowup::StageDirty => {
            show_commit_tab(reload, || true);
            super::files_changes::stage_all_unstaged(reload);
            super::library_picker::focus_commit_subject(reload);
        }
        OpenFollowup::ShowCommit => {
            show_commit_tab(reload, || true);
            let selected = reload.changes.current.borrow().clone();
            let reload = reload.clone();
            gtk::glib::idle_add_local_once(move || {
                if let Some((path, side)) = selected {
                    super::sidebar::activate_changes_file(&reload, &path, side);
                    return;
                }
                super::sidebar::navigate_changes_edge(&reload, true);
            });
        }
        OpenFollowup::ResolveConflicts => match resolve_followup_paths(path) {
            Ok(paths) if !paths.is_empty() => {
                show_conflicts_tab(reload);
            }
            Ok(_) => {
                let name = crate::recents::basename_label(path);
                reload.post_toast(adw::Toast::new(&no_conflicts_left(&name)));
            }
            Err(err) => {
                reload.post_toast(adw::Toast::new(&format!("Could not list conflicts: {err}")));
            }
        },
        OpenFollowup::ShowReadme => show_root_readme(reload, path),
    }
}

/// Files tab, the root README, Markdown Preview. No git command.
fn show_root_readme(reload: &HistoryReload, path: &Path) {
    leave_center_and_account(reload);
    super::files_tree::close_file_versions(reload);
    let Some(name) = super::card_menu_gate::root_readme_name(path) else {
        reload.post_toast(adw::Toast::new("No README.md in this repository"));
        return;
    };
    super::files_tree::show_repo_tab_apply_at(
        reload,
        crate::workdir::RepoTab::Repository,
        false,
        false,
    );
    super::files_tree::reveal_tree_path(reload, Path::new(&name));
    reload
        .editor
        .set_md_view(crate::editor::MdViewMode::Preview);
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::files_tree::PendingLeave;
    use super::{
        followup_runs, no_conflicts_left, pending_open_followup, resolve_followup_paths,
        OpenFollowup,
    };

    #[test]
    fn pending_open_carries_the_followup_and_runs_it_only_when_the_open_took() {
        let root = tempfile::tempdir().expect("temp");
        let target = root.path().join("notes");
        let other = root.path().join("other");
        std::fs::create_dir(&target).expect("target");
        std::fs::create_dir(&other).expect("other");
        let pending = PendingLeave::OpenRepo {
            path: target.clone(),
            then: Some(OpenFollowup::ResolveConflicts),
        };
        let carried = match pending {
            PendingLeave::OpenRepo { then, .. } => then,
            _ => panic!("open follow-up"),
        };
        assert_eq!(carried, Some(OpenFollowup::ResolveConflicts));
        assert!(!followup_runs(None, &target, carried.as_ref()));
        assert!(!followup_runs(
            Some(&other),
            &target,
            Some(&OpenFollowup::StageDirty)
        ));
        assert!(!followup_runs(Some(&target), &target, None));
        assert!(followup_runs(
            Some(&target),
            &target,
            Some(&OpenFollowup::ShowCommit)
        ));
        assert_eq!(
            pending_open_followup(false, Some(&target), &target, carried),
            Some(OpenFollowup::ResolveConflicts)
        );
        assert_eq!(
            pending_open_followup(false, Some(&other), &target, Some(OpenFollowup::StageDirty)),
            None
        );
    }

    #[test]
    fn show_commit_does_not_stage() {
        let src = include_str!("open_followup.rs");
        let run = src.find("fn run_open_followup").expect("run");
        let run_end = src[run..].find("\n#[cfg(test)]").expect("tests");
        let body = &src[run..run + run_end];
        let show_at = body.find("OpenFollowup::ShowCommit =>").expect("show");
        let show_end = body[show_at..]
            .find("\n        OpenFollowup::")
            .unwrap_or(body[show_at..].len());
        let show = &body[show_at..show_at + show_end];
        let helper_at = src.find("fn show_commit_tab").expect("helper");
        let helper_end = src[helper_at..].find("\nfn ").expect("next");
        let helper = &src[helper_at..helper_at + helper_end];
        let combined = format!("{show}{helper}");
        assert!(combined.contains("show_repo_tab"), "{combined}");
        assert!(combined.contains("RepoTab::Commits"), "{combined}");
        assert!(combined.contains("navigate_changes_edge"), "{combined}");
        assert!(!combined.contains("focus_commit_subject"), "{combined}");
        assert!(!show.contains("stage_all_unstaged"), "{show}");
        assert!(!helper.contains("stage_all_unstaged"), "{helper}");
        let stage_at = body.find("OpenFollowup::StageDirty =>").expect("stage");
        let stage_end = body[stage_at..]
            .find("\n        OpenFollowup::")
            .expect("next arm");
        let stage = &body[stage_at..stage_at + stage_end];
        assert!(stage.contains("stage_all_unstaged"), "{stage}");
    }

    #[gtk::test]
    fn show_commit_focuses_file_list() {
        let _windows = crate::test_support::window_permit();
        use gtk::prelude::*;

        let src = include_str!("open_followup.rs");
        let run = src.find("fn run_open_followup").expect("run");
        let run_end = src[run..].find("\n#[cfg(test)]").expect("tests");
        let body = &src[run..run + run_end];
        let show_at = body.find("OpenFollowup::ShowCommit =>").expect("show");
        let show_end = body[show_at..]
            .find("\n        OpenFollowup::")
            .unwrap_or(body[show_at..].len());
        let show = &body[show_at..show_at + show_end];
        assert!(show.contains("navigate_changes_edge"), "{show}");
        assert!(!show.contains("focus_commit_subject"), "{show}");
        assert!(!show.contains("stage_all_unstaged"), "{show}");

        let reload = super::super::center_open::test_reload();
        let window = reload
            .overlay
            .root()
            .and_then(|root| root.downcast::<gtk::Window>().ok())
            .expect("window");
        window.present();
        reload.changes.inner.set_visible_child_name("commits");
        {
            let mut models = reload.changes.change_rows.borrow_mut();
            models.unstaged.push(super::super::session::ChangeFileRow {
                path: "note.txt".to_string(),
                kind: crate::git::StatusKind::Modified,
            });
            models.unstaged_range = (usize::MAX, 0);
        }
        reload.changes.unstaged_wrap.set_visible(true);
        reload.changes.unstaged.set_visible(true);
        let mut parent = Some(reload.changes.unstaged.clone().upcast::<gtk::Widget>());
        while let Some(node) = parent {
            node.set_visible(true);
            parent = node.parent();
        }
        super::super::sidebar::navigate_changes_edge(&reload, true);
        crate::test_support::pump_until("the file row takes focus", || {
            reload.changes.unstaged.row_at_index(0).is_some_and(|row| {
                row.has_focus()
                    || gtk::prelude::GtkWindowExt::focus(&window)
                        .is_some_and(|widget| widget == row.clone().upcast::<gtk::Widget>())
            })
        });
        window.set_visible(false);
    }

    #[test]
    fn show_commit_survives_leave_and_cancel_drops_it() {
        let root = tempfile::tempdir().expect("temp");
        let target = root.path().join("notes");
        let other = root.path().join("other");
        std::fs::create_dir(&target).expect("target");
        std::fs::create_dir(&other).expect("other");
        assert_eq!(
            pending_open_followup(
                false,
                Some(&target),
                &target,
                Some(OpenFollowup::ShowCommit)
            ),
            Some(OpenFollowup::ShowCommit)
        );
        assert_eq!(
            pending_open_followup(true, Some(&target), &target, Some(OpenFollowup::ShowCommit)),
            None
        );
        assert!(!followup_runs(
            Some(&other),
            &target,
            Some(&OpenFollowup::ShowCommit)
        ));
    }

    #[test]
    fn cancelled_leave_runs_no_followup() {
        let target = Path::new("/projects/notes");
        assert_eq!(
            pending_open_followup(true, Some(target), target, Some(OpenFollowup::StageDirty)),
            None
        );
        assert_eq!(
            pending_open_followup(
                true,
                Some(target),
                target,
                Some(OpenFollowup::ResolveConflicts)
            ),
            None
        );
    }

    #[test]
    fn resolve_followup_reads_the_closed_repository() {
        let root = tempfile::tempdir().expect("temp");
        let bare = root.path().join("origin.git");
        let seed = root.path().join("seed");
        let open_repo = root.path().join("open");
        let closed = root.path().join("closed");
        let plain = root.path().join("plain");
        std::fs::create_dir(&seed).expect("seed");
        let seed_repo = init_repo(&seed);
        write_and_commit(
            &seed_repo,
            &[("note.txt", "base\n"), ("open.txt", "base\n")],
            "base",
        );
        init_bare(&bare);
        let url = file_remote(&bare);
        {
            seed_repo.remote("origin", &url).expect("remote");
            let mut remote = seed_repo.find_remote("origin").expect("origin");
            remote
                .push(&["refs/heads/main:refs/heads/main"], None)
                .expect("push");
        }
        drop(seed_repo);
        let open_git = git2::Repository::clone(&url, &open_repo).expect("clone open");
        let closed_git = git2::Repository::clone(&url, &closed).expect("clone closed");
        git2::Repository::clone(&url, &plain).expect("clone plain");
        write_and_commit(&closed_git, &[("note.txt", "closed\n")], "closed edit");
        write_and_commit(&open_git, &[("open.txt", "open\n")], "open edit");
        drop(open_git);
        drop(closed_git);
        let seed_repo = git2::Repository::open(&seed).expect("seed again");
        write_and_commit(
            &seed_repo,
            &[("note.txt", "origin\n"), ("open.txt", "origin\n")],
            "origin edit",
        );
        {
            let mut remote = seed_repo.find_remote("origin").expect("origin");
            remote
                .push(&["refs/heads/main:refs/heads/main"], None)
                .expect("push diverge");
        }
        merge_origin(&closed);
        merge_origin(&open_repo);

        let closed_paths = resolve_followup_paths(&closed).expect("closed conflicts");
        let open_paths = resolve_followup_paths(&open_repo).expect("open conflicts");
        assert_eq!(closed_paths, vec!["note.txt".to_string()]);
        assert_eq!(open_paths, vec!["open.txt".to_string()]);
        assert!(resolve_followup_paths(&plain).expect("plain").is_empty());
        assert_eq!(
            no_conflicts_left(&crate::recents::basename_label(&plain)),
            "plain has no conflicts left."
        );
    }

    #[test]
    fn create_followup_refuses_a_target_that_has_a_remote() {
        let root = tempfile::tempdir().expect("temp");
        let work = root.path().join("notes");
        let bare = root.path().join("notes.git");
        let clean = root.path().join("clean");
        std::fs::create_dir(&work).expect("work");
        std::fs::create_dir(&clean).expect("clean");
        let work_repo = init_repo(&work);
        write_and_commit(&work_repo, &[("note.txt", "hi\n")], "init");
        init_repo(&clean);
        init_bare(&bare);
        let url = file_remote(&bare);
        work_repo.remote("origin", &url).expect("origin");
        let stop = super::super::repo_panel::create_and_push_stop(&work);
        assert_eq!(
            stop.as_deref(),
            Some("notes already has a remote. Create & Push is only for repositories without one.")
        );
        assert!(super::super::repo_panel::create_and_push_stop(&clean).is_none());
    }

    fn file_remote(path: &Path) -> String {
        let abs = path.canonicalize().unwrap_or_else(|_| path.to_path_buf());
        abs.to_string_lossy().replace('\\', "/")
    }

    fn init_repo(path: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("init")
    }

    fn init_bare(path: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true);
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("bare")
    }

    fn write_and_commit(repo: &git2::Repository, files: &[(&str, &str)], message: &str) {
        let workdir = repo.workdir().expect("workdir");
        for (name, body) in files {
            std::fs::write(workdir.join(name), body).expect("write");
        }
        let mut index = repo.index().expect("index");
        for (name, _) in files {
            index.add_path(Path::new(name)).expect("stage");
        }
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Test", "test@example.com").expect("sig");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .expect("commit");
    }

    fn merge_origin(path: &Path) {
        let repo = git2::Repository::open(path).expect("open");
        let mut remote = repo.find_remote("origin").expect("origin");
        remote
            .fetch(&["refs/heads/main:refs/remotes/origin/main"], None, None)
            .expect("fetch");
        let reference = repo
            .find_reference("refs/remotes/origin/main")
            .expect("origin main");
        let annotated = repo
            .reference_to_annotated_commit(&reference)
            .expect("annotated");
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.allow_conflicts(true);
        repo.merge(&[&annotated], None, Some(&mut checkout))
            .expect("merge");
        assert!(
            repo.index().expect("index").has_conflicts(),
            "merge should conflict in {}",
            path.display()
        );
    }

    #[test]
    fn center_account_close_and_conflicts_tab_have_one_helper() {
        let src = crate::window::WINDOW_ORACLE;
        let catalog = ["close_github_", "catalog"].concat();
        let account = ["set_github_account_", "open"].concat();
        let leave = ["leave_center_", "and_account"].concat();
        let hits = calls_followed_by(src, &catalog, &account);
        assert_eq!(hits.len(), 1, "catalog then account should be one helper");
        assert_eq!(fn_before(src, hits[0]), leave);

        let tab = ["show_repo_", "tab"].concat();
        let conflict = ["show_open_", "conflict"].concat();
        let helper = ["show_conflicts_", "tab"].concat();
        let triples = conflict_triples(src, &tab, &account, &conflict);
        assert_eq!(
            triples.len(),
            1,
            "the conflict sequence should be one helper"
        );
        assert_eq!(fn_before(src, triples[0]), helper);

        let leave_call = ["leave_center_", "and_account("].concat();
        assert_eq!(src.matches(leave_call.as_str()).count(), 4);
        let conflict_call = ["show_conflicts_", "tab("].concat();
        assert_eq!(src.matches(conflict_call.as_str()).count(), 3);
    }

    fn skip_path(src: &str) -> &str {
        let mut rest = src;
        loop {
            let Some(end) = rest.find("::") else {
                return rest;
            };
            let ident = &rest[..end];
            if ident.is_empty()
                || !ident
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_')
            {
                return rest;
            }
            rest = &rest[end + 2..];
        }
    }

    fn calls_followed_by(src: &str, first: &str, second: &str) -> Vec<usize> {
        let mut hits = Vec::new();
        let mut from = 0;
        while let Some(rel) = src[from..].find(first) {
            let at = from + rel;
            from = at + first.len();
            let rest = &src[at + first.len()..];
            if !rest.starts_with('(') {
                continue;
            }
            let Some(semi) = rest.find(';') else {
                continue;
            };
            let after = skip_path(rest[semi + 1..].trim_start());
            if !(after.starts_with(second) && after[second.len()..].starts_with('(')) {
                continue;
            }
            let stmt_end = after.find(';').unwrap_or(after.len());
            if after[..stmt_end].contains("false") {
                hits.push(at);
            }
        }
        hits
    }

    fn stmt_is_call(stmt: &str, name: &str) -> bool {
        let body = skip_path(stmt.trim());
        body.starts_with(name) && body[name.len()..].starts_with('(')
    }

    fn prev_code_line(src: &str, at: usize) -> Option<(usize, &str)> {
        let mut end = src[..at].rfind('\n')?;
        loop {
            let start = src[..end].rfind('\n').map(|index| index + 1).unwrap_or(0);
            let line = src[start..end].trim();
            let skip = line.is_empty()
                || line.starts_with("//")
                || line.starts_with('#')
                || line == "{"
                || line == "}"
                || line.starts_with("pub(")
                || line.starts_with("pub ")
                || line.starts_with("fn ");
            if !skip {
                return Some((start, line));
            }
            if start == 0 {
                return None;
            }
            end = start - 1;
        }
    }

    fn conflict_triples(src: &str, tab: &str, account: &str, conflict: &str) -> Vec<usize> {
        let mut hits = Vec::new();
        let mut from = 0;
        while let Some(rel) = src[from..].find(conflict) {
            let at = from + rel;
            from = at + conflict.len();
            if !src[at + conflict.len()..].starts_with('(') {
                continue;
            }
            let Some((account_at, account_line)) = prev_code_line(src, at) else {
                continue;
            };
            let Some((_, tab_line)) = prev_code_line(src, account_at) else {
                continue;
            };
            if !stmt_is_call(account_line, account) || !account_line.contains("false") {
                continue;
            }
            let tab_ok = stmt_is_call(tab_line, tab)
                && tab_line.contains("Commits")
                && tab_line.contains("true");
            if tab_ok {
                hits.push(at);
            }
        }
        hits
    }

    fn fn_before<'a>(src: &'a str, at: usize) -> &'a str {
        let head = &src[..at];
        let mut best: Option<usize> = None;
        for marker in ["\nfn ", "\npub(crate) fn ", "\npub fn "] {
            if let Some(rel) = head.rfind(marker) {
                let start = rel + marker.len();
                if best.is_none_or(|prev| start > prev) {
                    best = Some(start);
                }
            }
        }
        let start = best.expect("fn");
        let rest = &src[start..];
        let end = rest.find('(').expect("sig");
        rest[..end].trim()
    }
}
