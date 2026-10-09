//! Pull, then push the same repository on one click.
//!
//! A plain Pull never sets the flag. After a pull that lands, the next plan
//! is read once. Only a push-only plan continues, and it pushes once.

use std::path::Path;

use super::session::HistoryReload;
use crate::git::{self};
use crate::github::{self, GithubSyncNeed};
use crate::recents;
use crate::settings;

/// What a landed pull does next. Anything other than a push stops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum AfterPull {
    Push,
    Stop,
}

/// Push only when the fresh plan is ahead and nothing is left to pull.
#[must_use]
pub(crate) fn after_pull(need: GithubSyncNeed) -> AfterPull {
    match need {
        GithubSyncNeed::Push { .. } => AfterPull::Push,
        GithubSyncNeed::Pull
        | GithubSyncNeed::PullDirty
        | GithubSyncNeed::Conflicts
        | GithubSyncNeed::CreateAndPush
        | GithubSyncNeed::Idle => AfterPull::Stop,
    }
}

/// Success copy that names the repository. Failures stay on their own text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SyncToast<'a> {
    Pulled,
    Pushed { remote: &'a str, dst: &'a str },
}

#[must_use]
pub(crate) fn sync_toast(name: &str, outcome: SyncToast<'_>) -> String {
    match outcome {
        SyncToast::Pulled => format!("Pulled {name} from GitHub."),
        SyncToast::Pushed { remote, dst } => format!("Pushed {name} to {remote} ({dst})."),
    }
}

struct FreshPlan {
    publish: github::PublishNeed,
    need: GithubSyncNeed,
    ahead: usize,
    remotes: Vec<git::RemoteInfo>,
    login: String,
    head_born: bool,
    suggested_name: String,
}

fn fresh_plan(reload: &HistoryReload, path: &Path) -> Option<FreshPlan> {
    let remotes = match git::list_remotes(path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return None;
        }
    };
    let login = settings::load_github_login(reload.settings.as_ref());
    let cache = reload.github_repos.borrow().clone();
    let status = git::load_status(path).ok();
    let head_born = status
        .as_ref()
        .is_some_and(|status| !status.unborn && !status.detached);
    let basename = recents::basename_label(path);
    let pairs: Vec<(&str, &str)> = remotes
        .iter()
        .map(|remote| (remote.name.as_str(), remote.url.as_str()))
        .collect();
    let plan = github::github_publish_plan(
        pairs.iter().copied(),
        &login,
        &cache,
        Some(basename.as_str()),
        head_born,
    );
    let (ahead, behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
    let has_conflicts = status
        .as_ref()
        .is_some_and(git::WorktreeStatus::has_conflicts);
    let dirty = status.as_ref().is_some_and(|status| !status.is_clean());
    let catalog_need = super::files_changes::github_sync_catalog_need_for(reload, path);
    let need =
        github::github_sync_plan(plan.need, has_conflicts, dirty, ahead, behind, catalog_need);
    Some(FreshPlan {
        publish: plan.need,
        need,
        ahead,
        remotes,
        login,
        head_born,
        suggested_name: plan.suggested_name,
    })
}

fn present_create(reload: &HistoryReload, path: &Path, name: &str) {
    if let Some(text) = super::repo_panel::create_and_push_stop(path) {
        reload.overlay.add_toast(adw::Toast::new(&text));
        return;
    }
    super::publish_dialog::present_publish_dialog(reload, path, name, false);
}

/// Re-plan once. Pull with local commits still waiting pulls, then pushes.
/// Any other plan runs that plan's own action. `then_push` comes from the
/// Pull & Push click. A plain Pull never reaches here.
pub(crate) fn start_pull_push(reload: &HistoryReload, path: &Path, then_push: bool) {
    if super::repo_busy::refuse_if_busy(reload, path) {
        return;
    }
    if github::github_mode_enter_uses_transport() {
        return;
    }
    let Some(plan) = fresh_plan(reload, path) else {
        return;
    };
    match plan.publish {
        github::PublishNeed::SignInFirst => {
            reload.overlay.add_toast(adw::Toast::new(
                "Sign in with GitHub to create a repository and push.",
            ));
            return;
        }
        github::PublishNeed::RefuseUnborn => {
            reload.overlay.add_toast(adw::Toast::new(
                "Commit locally before creating a GitHub repository and pushing.",
            ));
            return;
        }
        github::PublishNeed::CreateAndPush => {
            present_create(reload, path, &plan.suggested_name);
            return;
        }
        github::PublishNeed::RefuseOtherOwner => {
            reload.overlay.add_toast(adw::Toast::new(
                "This github.com remote belongs to another account. Push still uses that remote.",
            ));
        }
        github::PublishNeed::PushExisting => {}
    }
    match plan.need {
        GithubSyncNeed::CreateAndPush => present_create(reload, path, &plan.suggested_name),
        GithubSyncNeed::Conflicts => super::repo_watch::present_github_sync_conflicts(reload, path),
        GithubSyncNeed::PullDirty => {
            super::repo_watch::present_github_sync_pull_dirty(reload, path);
        }
        GithubSyncNeed::Pull if then_push && plan.ahead > 0 => {
            super::repo_watch::run_github_sync_pull_chained(reload, path, &plan.remotes, then_push);
        }
        GithubSyncNeed::Pull => {
            super::repo_watch::run_github_sync_pull(reload, path, &plan.remotes);
        }
        GithubSyncNeed::Idle => {}
        GithubSyncNeed::Push { .. } => super::repo_watch::confirm_push_existing(
            reload,
            path,
            &plan.remotes,
            &plan.login,
            plan.head_born,
            &plan.suggested_name,
            None,
        ),
    }
}

/// After a landed pull, push once when the fresh plan is push-only.
/// Conflicts, a dirty tree, commits still to pull, and an even branch stop.
pub(crate) fn push_after_pull(reload: &HistoryReload, path: &Path) {
    let Some(plan) = fresh_plan(reload, path) else {
        return;
    };
    if after_pull(plan.need) != AfterPull::Push {
        return;
    }
    super::repo_watch::confirm_push_existing(
        reload,
        path,
        &plan.remotes,
        &plan.login,
        plan.head_born,
        &plan.suggested_name,
        None,
    );
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use super::*;

    #[test]
    fn sync_toasts_name_the_repo() {
        assert_eq!(
            sync_toast("notes", SyncToast::Pulled),
            "Pulled notes from GitHub."
        );
        assert_eq!(
            sync_toast(
                "notes",
                SyncToast::Pushed {
                    remote: "origin",
                    dst: "main",
                }
            ),
            "Pushed notes to origin (main)."
        );
        let watch = include_str!("repo_watch.rs");
        let picker = include_str!("library_picker.rs");
        for (src, name) in [
            (watch, "fn run_github_sync_pull_ready"),
            (watch, "fn execute_push"),
            (picker, "fn run_github_catalog_pull_ready"),
        ] {
            let start = src.find(name).unwrap_or_else(|| panic!("missing {name}"));
            let body = &src[start..start + 6000];
            let named = body
                .find("basename_label")
                .unwrap_or_else(|| panic!("{name} names the repository"));
            let spawn = body
                .find("std::thread::spawn")
                .unwrap_or_else(|| panic!("{name} spawns"));
            assert!(named < spawn, "{name} captures the name before the worker");
        }
    }

    #[test]
    fn plain_pull_still_never_pushes() {
        let watch = include_str!("repo_watch.rs");
        let panel = include_str!("repo_panel.rs");
        let chain = include_str!("sync_chain.rs");
        let run = watch
            .find("pub(crate) fn run_github_sync_pull(")
            .expect("plain pull");
        let run_body = &watch[run..run + 500];
        assert!(
            run_body.contains("then_push: false"),
            "plain pull passes then_push false: {run_body}"
        );
        let confirm = watch
            .find("pub(crate) fn confirm_push_path(")
            .expect("confirm");
        let confirm_end = watch[confirm..]
            .find("pub(crate) fn confirm_push_existing(")
            .expect("existing after confirm");
        let confirm_body = &watch[confirm..confirm + confirm_end];
        assert!(
            !confirm_body.contains("then_push: true"),
            "confirm push does not chain: {confirm_body}"
        );
        assert!(confirm_body.contains("run_github_sync_pull("));
        let dispatch = panel
            .find("pub(crate) fn dispatch_repo_panel")
            .expect("dispatch");
        let dispatch_end = panel[dispatch..].find("\n#[cfg(test)]").expect("tests");
        let dispatch_body = &panel[dispatch..dispatch + dispatch_end];
        let pull_arm = dispatch_body
            .find("RepoPanelAction::Pull =>")
            .expect("pull arm");
        let both_arm = dispatch_body
            .find("RepoPanelAction::PullPush =>")
            .expect("pull and push arm");
        assert!(pull_arm < both_arm);
        let pull_only = &dispatch_body[pull_arm..both_arm];
        assert!(!pull_only.contains("true"));
        assert!(dispatch_body.contains("start_pull_push(reload, &path, true)"));
        assert_eq!(
            dispatch_body
                .matches("start_pull_push(reload, &path, true)")
                .count(),
            1
        );
        let apply = watch.find("fn apply_github_sync_continue").expect("apply");
        let apply_end = watch[apply..]
            .find("\npub(crate) fn present_push_confirm")
            .expect("confirm after apply");
        let apply_body = &watch[apply..apply + apply_end];
        assert!(
            apply_body.contains("if then_push"),
            "the follow-up push is gated: {apply_body}"
        );
        assert!(
            !apply_body.contains("push_current_branch"),
            "pull success must not auto-push: {apply_body}"
        );
        assert!(chain.contains("if after_pull(plan.need) != AfterPull::Push"));
        assert!(chain.contains("fn after_pull"));
    }

    fn file_remote(dir: &Path) -> String {
        let abs = dir.canonicalize().expect("absolute");
        format!("file://{}", abs.display())
    }

    fn set_identity(path: &Path) {
        let repo = git2::Repository::open(path).expect("open");
        let mut cfg = repo.config().expect("config");
        cfg.set_str("user.name", "M1 Tester").expect("name");
        cfg.set_str("user.email", "m1@example.test").expect("email");
    }

    fn commit_file(path: &Path, file: &str, body: &str, message: &str) {
        let repo = git2::Repository::open(path).expect("open");
        std::fs::write(path.join(file), body).expect("write");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new(file)).expect("stage");
        let tree_id = index.write_tree().expect("tree id");
        index.write().expect("index write");
        let tree = repo.find_tree(tree_id).expect("tree");
        let sig = repo.signature().expect("sig");
        let parent = repo.head().expect("head").peel_to_commit().expect("parent");
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])
            .expect("commit");
    }

    fn seed_pair() -> (tempfile::TempDir, tempfile::TempDir, PathBuf, PathBuf) {
        let bare_dir = tempfile::tempdir().expect("bare");
        let mut bare_opts = git2::RepositoryInitOptions::new();
        bare_opts
            .bare(true)
            .initial_head("main")
            .external_template(false);
        drop(git2::Repository::init_opts(bare_dir.path(), &bare_opts).expect("bare"));

        let seed_dir = tempfile::tempdir().expect("seed");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.initial_head("main").external_template(false);
        let repo = git2::Repository::init_opts(seed_dir.path(), &opts).expect("seed");
        drop(repo);
        set_identity(seed_dir.path());
        {
            let repo = git2::Repository::open(seed_dir.path()).expect("reopen");
            std::fs::write(seed_dir.path().join("note.txt"), "base\n").expect("note");
            let mut index = repo.index().expect("index");
            index.add_path(Path::new("note.txt")).expect("stage");
            let tree_id = index.write_tree().expect("tree");
            index.write().expect("write");
            let tree = repo.find_tree(tree_id).expect("tree");
            let sig = repo.signature().expect("sig");
            repo.commit(Some("HEAD"), &sig, &sig, "base", &tree, &[])
                .expect("base commit");
            drop(
                repo.remote("origin", &file_remote(bare_dir.path()))
                    .expect("remote"),
            );
        }
        git::push_current_branch(seed_dir.path(), None).expect("seed push");

        let parent = tempfile::tempdir().expect("clones");
        let local = parent.path().join("local");
        let other = parent.path().join("other");
        git::clone_repository(&file_remote(bare_dir.path()), &local).expect("local");
        git::clone_repository(&file_remote(bare_dir.path()), &other).expect("other");
        set_identity(&local);
        set_identity(&other);
        (bare_dir, parent, local, other)
    }

    fn plan_now(path: &Path) -> GithubSyncNeed {
        let (ahead, behind) = git::unpublished_ahead_behind(path).unwrap_or((0, 0));
        let status = git::load_status(path).expect("status");
        github::github_sync_plan(
            github::PublishNeed::PushExisting,
            status.has_conflicts(),
            !status.is_clean(),
            ahead,
            behind,
            None,
        )
    }

    fn head_oid(path: &Path) -> git2::Oid {
        git2::Repository::open(path)
            .expect("open")
            .refname_to_id("refs/heads/main")
            .expect("main")
    }

    #[test]
    fn pull_then_push_lands_both_ways() {
        assert_eq!(
            after_pull(GithubSyncNeed::Push { ahead: 1 }),
            AfterPull::Push
        );
        for need in [
            GithubSyncNeed::Pull,
            GithubSyncNeed::PullDirty,
            GithubSyncNeed::Conflicts,
            GithubSyncNeed::Idle,
            GithubSyncNeed::CreateAndPush,
        ] {
            assert_eq!(after_pull(need), AfterPull::Stop, "{need:?}");
        }

        let (bare, _parent, local, other) = seed_pair();
        commit_file(&other, "remote.txt", "from remote\n", "remote commit");
        git::push_current_branch(&other, None).expect("push other");
        commit_file(&local, "local.txt", "from local\n", "local commit");
        let pulled = git::fetch_and_pull_upstream(&local, "origin", None).expect("pull");
        assert!(
            matches!(
                pulled,
                git::PullResult::FastForward | git::PullResult::Merged
            ),
            "{pulled:?}"
        );
        let need = plan_now(&local);
        assert_eq!(after_pull(need), AfterPull::Push, "{need:?}");
        git::push_current_branch(&local, None).expect("push local");
        assert_eq!(git::unpublished_ahead_behind(&local), Some((0, 0)));
        assert!(local.join("remote.txt").is_file());
        let origin = git2::Repository::open(bare.path()).expect("origin");
        let tree = origin.head().expect("head").peel_to_tree().expect("tree");
        assert!(tree.get_name("local.txt").is_some());
        assert!(tree.get_name("remote.txt").is_some());
        assert_eq!(head_oid(&local), head_oid(bare.path()));

        let (bare, _parent, local, other) = seed_pair();
        commit_file(&other, "note.txt", "remote edit\n", "remote edit");
        git::push_current_branch(&other, None).expect("push conflict");
        let origin_before = head_oid(bare.path());
        commit_file(&local, "note.txt", "local edit\n", "local edit");
        let pulled = git::fetch_and_pull_upstream(&local, "origin", None).expect("conflict pull");
        assert_eq!(pulled, git::PullResult::Conflicts);
        let need = plan_now(&local);
        assert_eq!(after_pull(need), AfterPull::Stop, "{need:?}");
        assert_eq!(head_oid(bare.path()), origin_before);
    }
}
