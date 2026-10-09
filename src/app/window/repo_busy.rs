//! Which repositories are busy, keyed by their real path.
//!
//! Pull, Push, Create & Push, and Archive each hold one repository. A second
//! action on that same path is refused. Dropping the guard clears the hold,
//! including after the folder is gone. The guard does not paint or toast.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::glib;

use super::session::HistoryReload;
use crate::github::RepoInflight;

/// Work that holds one repository.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BusyKind {
    Pulling,
    Pushing,
    Creating,
    Archiving,
}

impl BusyKind {
    /// Panel face for this hold.
    #[must_use]
    pub(crate) fn inflight(self) -> RepoInflight {
        match self {
            Self::Pulling => RepoInflight::Pulling,
            Self::Pushing => RepoInflight::Pushing,
            Self::Creating => RepoInflight::Creating,
            Self::Archiving => RepoInflight::Archiving,
        }
    }
}

struct BusyEntry {
    kind: BusyKind,
    determinate: bool,
}

/// Path to kind. No widgets.
#[derive(Default)]
pub(crate) struct BusyMap {
    rows: HashMap<PathBuf, BusyEntry>,
}

impl BusyMap {
    /// Start `kind` on `key`. The error is the kind already running there.
    pub(crate) fn try_begin(&mut self, key: PathBuf, kind: BusyKind) -> Result<(), BusyKind> {
        if let Some(existing) = self.rows.get(&key) {
            return Err(existing.kind);
        }
        self.rows.insert(
            key,
            BusyEntry {
                kind,
                determinate: false,
            },
        );
        Ok(())
    }

    pub(crate) fn end(&mut self, key: &Path) {
        self.rows.remove(key);
    }

    #[must_use]
    pub(crate) fn kind(&self, key: &Path) -> Option<BusyKind> {
        self.rows.get(key).map(|entry| entry.kind)
    }

    #[must_use]
    pub(crate) fn any(&self, kinds: &[BusyKind]) -> bool {
        self.rows.values().any(|entry| kinds.contains(&entry.kind))
    }

    pub(crate) fn mark_determinate(&mut self, key: &Path) {
        if let Some(entry) = self.rows.get_mut(key) {
            entry.determinate = true;
        }
    }

    #[must_use]
    pub(crate) fn is_determinate(&self, key: &Path) -> bool {
        self.rows.get(key).is_some_and(|entry| entry.determinate)
    }

    #[must_use]
    fn has_indeterminate(&self, kinds: &[BusyKind]) -> bool {
        self.rows
            .values()
            .any(|entry| kinds.contains(&entry.kind) && !entry.determinate)
    }
}

/// Real path when the folder exists. Otherwise the path as given.
#[must_use]
pub(crate) fn busy_key(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// Shared map for one window. Verbs borrow it for one statement.
#[derive(Clone, Default)]
pub(crate) struct RepoBusy(Rc<RefCell<BusyMap>>);

impl RepoBusy {
    /// Hold `path`. The guard stores the key from this call.
    pub(crate) fn begin(&self, path: &Path, kind: BusyKind) -> Result<BusyGuard, BusyKind> {
        let key = busy_key(path);
        self.0.borrow_mut().try_begin(key.clone(), kind)?;
        Ok(BusyGuard {
            map: Rc::clone(&self.0),
            key: Some(key),
        })
    }

    #[must_use]
    pub(crate) fn kind(&self, path: &Path) -> Option<BusyKind> {
        let key = busy_key(path);
        self.0.borrow().kind(&key)
    }

    #[must_use]
    pub(crate) fn is_busy(&self, path: &Path) -> bool {
        self.kind(path).is_some()
    }

    #[must_use]
    pub(crate) fn any(&self, kinds: &[BusyKind]) -> bool {
        self.0.borrow().any(kinds)
    }

    pub(crate) fn mark_determinate(&self, path: &Path) {
        let key = busy_key(path);
        self.0.borrow_mut().mark_determinate(&key);
    }

    #[must_use]
    pub(crate) fn is_determinate(&self, path: &Path) -> bool {
        let key = busy_key(path);
        self.0.borrow().is_determinate(&key)
    }

    /// A transfer bar still needs a pulse.
    #[must_use]
    pub(crate) fn has_indeterminate(&self, kinds: &[BusyKind]) -> bool {
        self.0.borrow().has_indeterminate(kinds)
    }
}

/// Clears one key on [`BusyGuard::end`] or drop. Drop only touches the map.
pub(crate) struct BusyGuard {
    map: Rc<RefCell<BusyMap>>,
    key: Option<PathBuf>,
}

impl BusyGuard {
    pub(crate) fn end(mut self) {
        self.clear();
    }

    fn clear(&mut self) {
        let Some(key) = self.key.take() else {
            return;
        };
        clear_busy_key(&self.map, key);
    }
}

impl Drop for BusyGuard {
    fn drop(&mut self) {
        self.clear();
    }
}

fn clear_busy_key(map: &Rc<RefCell<BusyMap>>, key: PathBuf) {
    if map.try_borrow_mut().map(|mut rows| rows.end(&key)).is_ok() {
        return;
    }
    let map = Rc::clone(map);
    glib::idle_add_local_once(move || {
        if let Ok(mut rows) = map.try_borrow_mut() {
            rows.end(&key);
        }
    });
}

/// Short phrase for a refusal sentence.
#[must_use]
pub(crate) fn busy_label(kind: BusyKind) -> &'static str {
    match kind {
        BusyKind::Pulling => "pulling",
        BusyKind::Pushing => "pushing",
        BusyKind::Creating => "being created on GitHub",
        BusyKind::Archiving => "being archived",
    }
}

/// Refusal that names the repository.
#[must_use]
pub(crate) fn busy_refusal(name: &str, kind: BusyKind) -> String {
    let label = busy_label(kind);
    match kind {
        BusyKind::Pulling | BusyKind::Pushing => format!("{name} is already {label}."),
        BusyKind::Creating => format!("{name} is still {label}."),
        BusyKind::Archiving => {
            format!("{name} is still {label}. Try again when it finishes.")
        }
    }
}

/// `None` when `path` is free.
#[must_use]
pub(crate) fn refusal_for(busy: &RepoBusy, path: &Path) -> Option<String> {
    let kind = busy.kind(path)?;
    Some(busy_refusal(&crate::recents::basename_label(path), kind))
}

/// Push and Create keep the button label. Pull keeps the bar.
#[must_use]
pub(crate) fn holds_button_label(kind: Option<BusyKind>) -> bool {
    matches!(kind, Some(BusyKind::Pushing | BusyKind::Creating))
}

/// Creating, Pulling, and Pushing win, then Checking, then Archiving.
#[must_use]
pub(crate) fn panel_inflight(kind: Option<BusyKind>, checking: bool) -> RepoInflight {
    if let Some(kind) = kind {
        match kind {
            BusyKind::Creating | BusyKind::Pulling | BusyKind::Pushing => {
                return kind.inflight();
            }
            BusyKind::Archiving => {}
        }
    }
    if checking {
        return RepoInflight::Checking;
    }
    if matches!(kind, Some(BusyKind::Archiving)) {
        return RepoInflight::Archiving;
    }
    RepoInflight::Idle
}

/// Toast and return true when `path` is already held.
pub(crate) fn refuse_if_busy(reload: &HistoryReload, path: &Path) -> bool {
    let Some(text) = refusal_for(&reload.repo_busy, path) else {
        return false;
    };
    reload.overlay.add_toast(adw::Toast::new(&text));
    true
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::github::{GithubSyncNeed, RepoPanelFacts, RepositoryRemoteOffer};
    use crate::pack::manifest::ArchiveFreshness;

    #[test]
    fn busy_map_refuses_the_same_repo_and_frees_others() {
        let mut map = BusyMap::default();
        let a = PathBuf::from("/repos/alpha");
        let b = PathBuf::from("/repos/beta");
        assert!(map.try_begin(a.clone(), BusyKind::Pushing).is_ok());
        assert_eq!(
            map.try_begin(a.clone(), BusyKind::Pulling),
            Err(BusyKind::Pushing)
        );
        assert!(map.try_begin(b.clone(), BusyKind::Pulling).is_ok());
        map.end(&a);
        assert!(map.kind(&a).is_none());
        assert_eq!(map.kind(&b), Some(BusyKind::Pulling));
    }

    fn begin_then_err(busy: &RepoBusy, path: &std::path::Path) -> Result<(), &'static str> {
        let _guard = busy.begin(path, BusyKind::Pushing).map_err(|_| "busy")?;
        Err("stopped")
    }

    #[test]
    fn busy_guard_clears_on_drop_and_on_error() {
        let root = tempfile::tempdir().expect("temp");
        let path = root.path().join("notes");
        std::fs::create_dir(&path).expect("dir");
        let busy = RepoBusy::default();
        let err = begin_then_err(&busy, &path);
        assert_eq!(err, Err("stopped"));
        assert!(!busy.is_busy(&path));

        let guard = busy.begin(&path, BusyKind::Pulling).expect("begin");
        let work = move || {
            let _guard = guard;
        };
        assert!(busy.is_busy(&path));
        drop(work);
        assert!(!busy.is_busy(&path));
        let guard = busy.begin(&path, BusyKind::Archiving).expect("again");
        guard.end();
        assert!(!busy.is_busy(&path));
    }

    #[test]
    fn busy_key_matches_the_same_folder_and_survives_removal() {
        let root = tempfile::tempdir().expect("temp");
        let repo = root.path().join("repo");
        let sub = root.path().join("sub");
        std::fs::create_dir(&repo).expect("repo");
        std::fs::create_dir(&sub).expect("sub");
        let via = sub.join("..").join("repo");
        let busy = RepoBusy::default();
        let guard = busy.begin(&via, BusyKind::Pushing).expect("begin");
        assert!(busy.is_busy(&repo));
        std::fs::remove_dir_all(&repo).expect("remove");
        drop(guard);
        assert!(!busy.is_busy(&repo));
    }

    #[test]
    fn busy_refusal_names_the_repo() {
        let root = tempfile::tempdir().expect("temp");
        let repo = root.path().join("notes");
        std::fs::create_dir(&repo).expect("dir");
        let name = crate::recents::basename_label(&repo);
        assert_eq!(
            busy_refusal(&name, BusyKind::Pulling),
            format!("{name} is already pulling.")
        );
        assert_eq!(
            busy_refusal(&name, BusyKind::Pushing),
            format!("{name} is already pushing.")
        );
        assert_eq!(
            busy_refusal(&name, BusyKind::Creating),
            format!("{name} is still being created on GitHub.")
        );
        assert_eq!(
            busy_refusal(&name, BusyKind::Archiving),
            format!("{name} is still being archived. Try again when it finishes.")
        );
    }

    fn push_facts(inflight: RepoInflight) -> RepoPanelFacts {
        RepoPanelFacts {
            has_worktree: true,
            is_open: true,
            offer: RepositoryRemoteOffer::PullPush,
            linked: true,
            cloud_only: false,
            head_born: true,
            sync: Some(GithubSyncNeed::Push { ahead: 1 }),
            ahead: 1,
            behind: 0,
            signed_in: true,
            inflight,
            archive: Some(ArchiveFreshness::Current),
            archive_offer: None,
            confirm_armed: false,
            about_fetching: false,
        }
    }

    #[test]
    fn card_shows_busy_only_for_its_own_path() {
        let root = tempfile::tempdir().expect("temp");
        let alpha = root.path().join("alpha");
        let beta = root.path().join("beta");
        std::fs::create_dir(&alpha).expect("alpha");
        std::fs::create_dir(&beta).expect("beta");
        let busy = RepoBusy::default();
        let guard = busy.begin(&alpha, BusyKind::Pushing).expect("push");
        let view_a =
            crate::github::repo_panel_view(&push_facts(panel_inflight(busy.kind(&alpha), false)));
        let view_b =
            crate::github::repo_panel_view(&push_facts(panel_inflight(busy.kind(&beta), false)));
        assert_eq!(view_a.progress, Some("Pushing…"));
        assert!(!view_a.primary.sensitive);
        assert!(view_b.progress.is_none());
        assert!(view_b.primary.sensitive);
        drop(guard);

        let _archive = busy.begin(&alpha, BusyKind::Archiving).expect("archive");
        let view_a =
            crate::github::repo_panel_view(&push_facts(panel_inflight(busy.kind(&alpha), false)));
        let view_b =
            crate::github::repo_panel_view(&push_facts(panel_inflight(busy.kind(&beta), false)));
        assert_eq!(
            panel_inflight(busy.kind(&alpha), false),
            RepoInflight::Archiving
        );
        assert!(!view_a.primary.sensitive);
        assert_ne!(
            panel_inflight(busy.kind(&beta), false),
            RepoInflight::Archiving
        );
        assert!(view_b.progress.is_none());
        assert!(view_b.primary.sensitive);
    }

    fn disable_hooks(repo: &git2::Repository, hooks: &std::path::Path) {
        std::fs::create_dir_all(hooks).expect("hooks");
        let mut config = repo.config().expect("config");
        config
            .set_str("core.hooksPath", hooks.to_str().expect("hooks path"))
            .expect("hooks");
    }

    fn write_note(repo: &git2::Repository, body: &str, message: &str) {
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join("note.txt"), body).expect("note");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("note.txt"))
            .expect("stage");
        index.write().expect("index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find");
        let sig = repo.signature().expect("sig");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &parents)
            .expect("commit");
    }

    #[test]
    fn pull_runs_on_another_repo_while_one_is_busy() {
        let root = tempfile::tempdir().expect("temp");
        let bare = root.path().join("remote.git");
        let alpha = root.path().join("alpha");
        let beta = root.path().join("beta");
        let mut opts = git2::RepositoryInitOptions::new();
        opts.bare(true)
            .external_template(false)
            .initial_head("main");
        let bare_repo = git2::Repository::init_opts(&bare, &opts).expect("bare");
        disable_hooks(&bare_repo, &bare.join("hooks-disabled"));
        drop(bare_repo);
        std::fs::create_dir(&alpha).expect("alpha");
        crate::git::init_repository(&alpha, "P14 Tester", "p14@example.test").expect("init");
        let repo = crate::git::open_repository(&alpha).expect("open");
        disable_hooks(&repo, &alpha.join(".git").join("hooks-disabled"));
        write_note(&repo, "one\n", "first");
        drop(repo);
        let remote = bare.canonicalize().expect("bare path");
        let url = remote.display().to_string();
        crate::git::set_origin_and_upstream(&alpha, &url).expect("origin");
        crate::git::push_current_branch(&alpha, None).expect("push base");
        git2::Repository::clone(&url, &beta).expect("clone beta");
        let cloned = crate::git::open_repository(&beta).expect("open beta");
        disable_hooks(&cloned, &beta.join(".git").join("hooks-disabled"));
        drop(cloned);
        let repo = crate::git::open_repository(&alpha).expect("reopen");
        write_note(&repo, "two\n", "second");
        drop(repo);
        crate::git::push_current_branch(&alpha, None).expect("push second");

        let busy = RepoBusy::default();
        let _hold = busy.begin(&alpha, BusyKind::Pushing).expect("hold");
        assert!(refusal_for(&busy, &beta).is_none());
        let pulled = crate::git::fetch_and_pull_upstream(&beta, "origin", None).expect("pull");
        assert_eq!(pulled, crate::git::PullResult::FastForward);
        let refusal = refusal_for(&busy, &alpha).expect("alpha refusal");
        assert_eq!(
            refusal,
            format!(
                "{} is already pushing.",
                crate::recents::basename_label(&alpha)
            )
        );
    }
}
