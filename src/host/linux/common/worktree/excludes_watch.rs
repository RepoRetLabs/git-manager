//! Directory monitors for the user's Git excludes files.
//!
//! The callback is only "changed". Folders stay in this handle. `Eq` is the
//! folder list, which is how a retarget keeps the same monitors. The path
//! stays in [`crate::worktree::excludes`].

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gio;
use gtk::gio::prelude::FileMonitorExt;
use gtk::prelude::FileExt;

use crate::worktree::excludes::GlobalIgnoreFile;

/// Directory monitors for the global excludes files.
///
/// The callback is only "changed". Folders stay in this handle. `Eq` is the
/// folder list, which is how a retarget keeps the same monitors.
pub(crate) struct ExcludesWatch {
    dirs: Vec<PathBuf>,
    /// Basenames of the excludes files in `dirs`. The callback compares
    /// these and does not open the repository or the excludes file.
    names: Rc<RefCell<Vec<std::ffi::OsString>>>,
    repo: PathBuf,
    cached: Rc<RefCell<Option<GlobalIgnoreFile>>>,
    monitors: Vec<gio::FileMonitor>,
    on_change: Rc<dyn Fn()>,
    /// One scheduled refresh. Further matching events wait for it.
    #[cfg(test)]
    refresh_pending: Rc<Cell<bool>>,
    #[cfg(test)]
    refresh_count: Rc<Cell<u32>>,
    #[cfg(test)]
    events_seen: Rc<Cell<u32>>,
}

impl PartialEq for ExcludesWatch {
    fn eq(&self, other: &Self) -> bool {
        self.dirs == other.dirs
    }
}

impl Eq for ExcludesWatch {}

impl std::fmt::Debug for ExcludesWatch {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("ExcludesWatch")
            .field("folders", &self.dirs.len())
            .field("monitors", &self.monitors.len())
            .finish()
    }
}

impl ExcludesWatch {
    /// Point this watch at `cached`. The same folders keep their monitors.
    pub(crate) fn retarget(
        &mut self,
        repo: &git2::Repository,
        cached: Option<&GlobalIgnoreFile>,
        slots: usize,
    ) {
        let dirs = crate::worktree::excludes::global_excludes_dirs(repo, cached);
        let names = crate::worktree::excludes::excludes_watch_names(repo, cached);
        *self.names.borrow_mut() = names;
        *self.cached.borrow_mut() = cached.map(GlobalIgnoreFile::duplicate);
        let probe = Self {
            dirs: dirs.clone(),
            names: Rc::new(RefCell::new(Vec::new())),
            repo: self.repo.clone(),
            cached: Rc::new(RefCell::new(None)),
            monitors: Vec::new(),
            on_change: Rc::clone(&self.on_change),
            #[cfg(test)]
            refresh_pending: Rc::new(Cell::new(false)),
            #[cfg(test)]
            refresh_count: Rc::new(Cell::new(0)),
            #[cfg(test)]
            events_seen: Rc::new(Cell::new(0)),
        };
        if *self == probe {
            return;
        }
        *self = watch_global_excludes(repo, cached, slots, {
            let on_change = Rc::clone(&self.on_change);
            move || on_change()
        });
    }
}

/// Watch the parent of each global excludes file.
///
/// `slots` is how many new directory monitors still fit. `on_change` runs
/// when one of those files changes. It does not receive the path.
pub(crate) fn watch_global_excludes(
    repo: &git2::Repository,
    cached: Option<&GlobalIgnoreFile>,
    slots: usize,
    on_change: impl Fn() + 'static,
) -> ExcludesWatch {
    let on_change: Rc<dyn Fn()> = Rc::new(on_change);
    let dirs = crate::worktree::excludes::global_excludes_dirs(repo, cached);
    let names = Rc::new(RefCell::new(
        crate::worktree::excludes::excludes_watch_names(repo, cached),
    ));
    let repo_path = repo.workdir().unwrap_or_else(|| repo.path()).to_path_buf();
    let cached = Rc::new(RefCell::new(cached.map(GlobalIgnoreFile::duplicate)));
    let refresh_pending = Rc::new(Cell::new(false));
    let refresh_count = Rc::new(Cell::new(0));
    let events_seen = Rc::new(Cell::new(0));
    let monitors = attach_excludes_monitors(
        &dirs,
        slots,
        &names,
        &cached,
        &on_change,
        &refresh_pending,
        &refresh_count,
        &events_seen,
    );
    ExcludesWatch {
        dirs,
        names,
        repo: repo_path,
        cached,
        monitors,
        on_change,
        #[cfg(test)]
        refresh_pending,
        #[cfg(test)]
        refresh_count,
        #[cfg(test)]
        events_seen,
    }
}

#[cfg(test)]
impl ExcludesWatch {
    pub(crate) fn refresh_count(&self) -> u32 {
        self.refresh_count.get()
    }

    pub(crate) fn refresh_pending(&self) -> bool {
        self.refresh_pending.get()
    }

    pub(crate) fn events_seen(&self) -> u32 {
        self.events_seen.get()
    }
}

/// True when `path`'s final component is one of the watched excludes names.
fn event_is_excludes_name(path: Option<&Path>, names: &[std::ffi::OsString]) -> bool {
    let Some(path) = path else {
        return false;
    };
    let Some(name) = path.file_name() else {
        return false;
    };
    names.iter().any(|want| want == name)
}

fn attach_excludes_monitors(
    dirs: &[PathBuf],
    slots: usize,
    names: &Rc<RefCell<Vec<std::ffi::OsString>>>,
    cached: &Rc<RefCell<Option<GlobalIgnoreFile>>>,
    on_change: &Rc<dyn Fn()>,
    refresh_pending: &Rc<Cell<bool>>,
    refresh_count: &Rc<Cell<u32>>,
    events_seen: &Rc<Cell<u32>>,
) -> Vec<gio::FileMonitor> {
    let mut holders = Vec::new();
    for dir in dirs {
        if holders.len() >= slots {
            break;
        }
        let file = gio::File::for_path(dir);
        let Ok(monitor) =
            file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
        else {
            continue;
        };
        let names = Rc::clone(names);
        let cached = Rc::clone(cached);
        let on_change = Rc::clone(on_change);
        let refresh_pending = Rc::clone(refresh_pending);
        let refresh_count = Rc::clone(refresh_count);
        let events_seen = Rc::clone(events_seen);
        monitor.connect_changed(move |_, changed, other, _| {
            let seen = events_seen.get();
            events_seen.set(seen.saturating_add(1));
            let changed_path = changed.path();
            let other_path = other.and_then(FileExt::path);
            let mut watched = names.borrow().clone();
            let cached_name = {
                let known = cached.borrow();
                known
                    .as_ref()
                    .and_then(crate::worktree::excludes::GlobalIgnoreFile::file_name)
            };
            if let Some(name) = cached_name {
                if !watched.iter().any(|have| have == &name) {
                    watched.push(name);
                }
            }
            let hit = event_is_excludes_name(changed_path.as_deref(), &watched)
                || event_is_excludes_name(other_path.as_deref(), &watched);
            if !hit || refresh_pending.get() {
                return;
            }
            refresh_pending.set(true);
            let count = refresh_count.get();
            refresh_count.set(count.saturating_add(1));
            let refresh_pending = Rc::clone(&refresh_pending);
            let on_change = Rc::clone(&on_change);
            gtk::glib::idle_add_local_once(move || {
                on_change();
                refresh_pending.set(false);
            });
        });
        holders.push(monitor);
    }
    holders
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    use crate::worktree::excludes::{spawn_git_excludes_lookup, GitExcludesAnswer};
    use crate::worktree::ignore_rules::IgnoreRules;

    fn open_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "Tester").expect("name");
        config
            .set_str("user.email", "tester@example.com")
            .expect("email");
        let _ = config.set_bool("core.autocrlf", false);
        drop(config);
        repo
    }

    fn owned_env(pairs: &[(&str, &std::ffi::OsStr)]) -> Vec<(String, std::ffi::OsString)> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_os_string()))
            .collect()
    }

    fn write_fake_git(dir: &Path, name: &str, script: &str) {
        let git_bin = dir.join(name);
        std::fs::write(&git_bin, script).expect("fake git");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mut perms = std::fs::metadata(&git_bin).expect("meta").permissions();
            perms.set_mode(0o755);
            std::fs::set_permissions(&git_bin, perms).expect("chmod");
        }
    }

    /// Unrelated names in an excludes directory must not schedule a refresh.
    ///
    /// HOME and XDG point at dedicated subdirectories through
    /// [`crate::worktree::app_ignore::set_git_env_for_test`], so neither parent
    /// is the shared temp root. The assert is the watch's own refresh count.
    #[gtk::test]
    fn unrelated_folder_churn_does_not_refresh_excludes_watch() {
        let tmp = tempfile::tempdir().expect("temp");
        let home = tmp.path().join("home");
        let xdg = tmp.path().join("xdg");
        std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
        std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
        crate::worktree::app_ignore::set_git_env_for_test(Some(home), Some(xdg));
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                crate::worktree::app_ignore::set_git_env_for_test(None, None);
            }
        }
        let _restore = Restore;
        let folder = tmp.path().join("excludes-dir");
        std::fs::create_dir(&folder).expect("excludes dir");
        let excludes = folder.join("keep-excludes");
        std::fs::write(&excludes, b"").expect("excludes");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", excludes.to_str().expect("path"))
            .expect("excludes");
        let watch = watch_global_excludes(&repo, None, 4, || {});
        let seen = watch.events_seen();
        std::fs::write(folder.join("unrelated-churn"), b"noise").expect("churn");
        crate::test_support::pump_until("excludes watch saw unrelated churn", || {
            watch.events_seen() > seen
        });
        assert_eq!(
            watch.refresh_count(),
            0,
            "unrelated folder churn refreshed the excludes watch"
        );
        assert!(
            !watch.refresh_pending(),
            "excludes refresh still pending after unrelated churn"
        );
        crate::test_support::drain_pending();
        assert_eq!(
            watch.refresh_count(),
            0,
            "drain_pending refreshed the excludes watch"
        );
    }

    /// Two excludes writes that land before the idle must schedule one refresh.
    ///
    /// The count is taken while that idle is still pending. `drain_pending` is
    /// the run that clears it.
    #[gtk::test]
    fn repeat_excludes_writes_refresh_once() {
        let tmp = tempfile::tempdir().expect("temp");
        let home = tmp.path().join("home");
        let xdg = tmp.path().join("xdg");
        std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
        std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
        crate::worktree::app_ignore::set_git_env_for_test(Some(home), Some(xdg));
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                crate::worktree::app_ignore::set_git_env_for_test(None, None);
            }
        }
        let _restore = Restore;
        let folder = tmp.path().join("excludes-dir");
        std::fs::create_dir(&folder).expect("excludes dir");
        let excludes = folder.join("keep-excludes");
        std::fs::write(&excludes, b"").expect("excludes");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", excludes.to_str().expect("path"))
            .expect("excludes");
        let refreshed = std::rc::Rc::new(std::cell::Cell::new(0u32));
        let on_refresh = std::rc::Rc::clone(&refreshed);
        let watch = watch_global_excludes(&repo, None, 4, move || {
            on_refresh.set(on_refresh.get().saturating_add(1));
        });
        let seen = watch.events_seen();
        std::fs::write(&excludes, b"one\n").expect("first excludes write");
        std::fs::write(&excludes, b"two\n").expect("second excludes write");
        crate::test_support::pump_until("excludes watch saw both writes before the idle", || {
            watch.events_seen() >= seen.saturating_add(2) && refreshed.get() == 0
        });
        assert_eq!(
            watch.refresh_count(),
            1,
            "two excludes writes scheduled more than one refresh"
        );
        assert!(
            watch.refresh_pending(),
            "excludes refresh idle ran before both writes were seen"
        );
        crate::test_support::drain_pending();
        assert_eq!(
            watch.refresh_count(),
            1,
            "excludes refresh ran more than once"
        );
        assert!(
            !watch.refresh_pending(),
            "excludes refresh still pending after the idle"
        );
        assert_eq!(refreshed.get(), 1, "excludes refresh idle did not run once");
    }

    /// Git-answer route: spawn the lookup, take the channel, apply it, then read
    /// the cached sealed file.
    ///
    /// A fake git prints a file that is not libgit2's excludes file.
    #[gtk::test]
    fn route_write_git_answer() {
        use crate::window::git_excludes_route::{
            apply_git_excludes_answer, cached_git_excludes_path, load_history, stop_status_poll,
            test_reload,
        };

        let _windows = crate::test_support::window_permit();
        let tmp = tempfile::tempdir().expect("temp");
        let home = tmp.path().join("home");
        let xdg = tmp.path().join("xdg");
        std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
        std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
        let home_ignore = home.join(".config").join("git").join("ignore");
        let xdg_ignore = xdg.join("git").join("ignore");
        std::fs::write(&home_ignore, b"home-bytes\n").expect("home ignore");
        std::fs::write(&xdg_ignore, b"xdg-bytes\n").expect("xdg ignore");
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).expect("bin");
        let extra = tmp.path().join("git-answer-excludes");
        std::fs::write(&extra, b"from-git-only\n").expect("seed");
        let before = std::fs::read(&extra).expect("before");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let local = tmp.path().join("libgit2-excludes");
        std::fs::write(&local, b"from-lib\n").expect("local");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", local.to_str().expect("path"))
            .expect("excludes");
        let before_configured = std::fs::read(&local).expect("configured");
        let before_home = std::fs::read(&home_ignore).expect("home");
        let before_xdg = std::fs::read(&xdg_ignore).expect("xdg");
        let (name, script) = route_write_git_answer_program(&extra);
        write_fake_git(&bin, name, &script);
        let program = bin.join(name);
        crate::worktree::app_ignore::set_git_env_for_test(Some(home), Some(xdg.clone()));
        struct Restore;
        impl Drop for Restore {
            fn drop(&mut self) {
                crate::worktree::app_ignore::set_git_env_for_test(None, None);
            }
        }
        let _restore = Restore;
        let reload = test_reload();
        load_history(&work, &reload);
        stop_status_poll(&reload);
        if let Some(id) = reload.git_excludes_poll.borrow_mut().take() {
            id.remove();
        }
        let gen = reload.git_excludes_gen.get().saturating_add(1);
        reload.git_excludes_gen.set(gen);
        reload.git_excludes.borrow_mut().take();
        let (tx, rx) = std::sync::mpsc::channel();
        spawn_git_excludes_lookup(
            work.clone(),
            gen,
            owned_env(&[("PATH", bin.as_os_str())]),
            program.as_os_str().to_os_string(),
            tx,
        );
        let answer = wait_for_excludes_answer(&rx);
        apply_git_excludes_answer(&reload, answer);
        let file = cached_git_excludes_path(&reload).expect("cached excludes file");
        assert!(
            file.names_same_file(&extra),
            "git answer route missed the configured excludes path"
        );
        let rules = IgnoreRules::from_parts(&repo, Some(&file));
        assert!(
            rules.is_ignored("from-git-only", false),
            "git answer route did not load the excludes file"
        );
        assert_eq!(
            std::fs::read(&extra).expect("after"),
            before,
            "git answer route wrote the excludes file"
        );
        assert_eq!(
            std::fs::read(&local).expect("configured after"),
            before_configured,
            "configured core.excludesFile changed"
        );
        assert_eq!(
            std::fs::read(&home_ignore).expect("home after"),
            before_home,
            "temp home git ignore changed"
        );
        assert_eq!(
            std::fs::read(&xdg_ignore).expect("xdg after"),
            before_xdg,
            "temp XDG git ignore changed"
        );
    }

    fn wait_for_excludes_answer(
        rx: &std::sync::mpsc::Receiver<GitExcludesAnswer>,
    ) -> GitExcludesAnswer {
        let started = std::time::Instant::now();
        loop {
            match rx.try_recv() {
                Ok(answer) => return answer,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    panic!("git excludes lookup dropped the answer");
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {
                    if started.elapsed() > std::time::Duration::from_secs(5) {
                        panic!("git excludes answer did not arrive");
                    }
                    std::thread::yield_now();
                }
            }
        }
    }

    #[cfg(unix)]
    fn route_write_git_answer_program(extra: &Path) -> (&'static str, String) {
        (
            "git",
            format!("#!/bin/sh\nprintf '%s\\n' {}\n", extra.display()),
        )
    }

    #[cfg(windows)]
    fn route_write_git_answer_program(extra: &Path) -> (&'static str, String) {
        (
            "git.cmd",
            format!("@echo off\r\necho {}\r\n", extra.display()),
        )
    }
}
