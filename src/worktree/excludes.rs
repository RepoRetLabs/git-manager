//! Read-only handle for the user's Git excludes file.
//!
//! The path stays in this module. Callers read bytes with
//! [`GlobalIgnoreFile::read_rules`]. The folder watch and the `git config`
//! lookup live here so they can see that path. They do not return it.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gio;
use gtk::gio::prelude::FileMonitorExt;
use gtk::prelude::FileExt;

/// True when `path` is one of the sealed excludes files.
#[must_use]
fn is_global_excludes_file(
    repo: &git2::Repository,
    path: &Path,
    git_excludes: Option<&GlobalIgnoreFile>,
) -> bool {
    global_excludes_files(repo, git_excludes)
        .iter()
        .any(|excludes| excludes.matches_path(path))
}

/// Parent of each global excludes file. Missing folders are left out.
///
/// `git_excludes` is the cached file. This does not spawn git.
/// Callers outside this module never see the folder.
fn global_excludes_dirs(
    repo: &git2::Repository,
    git_excludes: Option<&GlobalIgnoreFile>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for path in global_excludes_files(repo, git_excludes) {
        let Some(parent) = path.parent_dir() else {
            continue;
        };
        if !parent.is_dir() {
            continue;
        }
        if dirs.iter().any(|have| same_path(have, &parent)) {
            continue;
        }
        dirs.push(parent);
    }
    dirs.sort();
    dirs
}

/// libgit2's excludes file, plus the cached git path when that path differs.
///
/// This does not spawn git.
pub(crate) fn global_excludes_files(
    repo: &git2::Repository,
    git_excludes: Option<&GlobalIgnoreFile>,
) -> Vec<GlobalIgnoreFile> {
    let mut paths = Vec::new();
    if let Some(path) = global_excludes_path(repo) {
        paths.push(path);
    }
    let Some(git_file) = git_excludes else {
        return paths;
    };
    if paths.iter().any(|path| path.same_file(git_file)) {
        return paths;
    }
    paths.push(git_file.duplicate());
    paths
}

/// Read-only global excludes file.
///
/// The path stays private to [`global_ignore_file`]. Callers read rules.
/// There is no `PathBuf`, `AsRef`, `Deref`, `Clone`, `Debug`, `Display`,
/// `From`, `Into`, or serde.
pub(crate) mod global_ignore_file {
    use std::path::{Path, PathBuf};

    pub(crate) struct GlobalIgnoreFile {
        path: PathBuf,
    }

    impl GlobalIgnoreFile {
        pub(super) fn new(path: PathBuf) -> Self {
            Self { path }
        }

        /// Bytes of the excludes file. A missing file is empty.
        pub(crate) fn read_rules(&self) -> Vec<u8> {
            std::fs::read(&self.path).unwrap_or_default()
        }

        pub(super) fn matches_path(&self, other: &Path) -> bool {
            super::same_path(&self.path, other)
        }

        pub(super) fn parent_dir(&self) -> Option<PathBuf> {
            self.path.parent().map(Path::to_path_buf)
        }

        pub(super) fn duplicate(&self) -> Self {
            Self {
                path: self.path.clone(),
            }
        }

        pub(super) fn path(&self) -> &Path {
            &self.path
        }

        pub(crate) fn same_file(&self, other: &Self) -> bool {
            super::same_path(&self.path, &other.path)
        }

        #[cfg(test)]
        pub(crate) fn names_same_file(&self, other: &Path) -> bool {
            super::same_path(&self.path, other)
        }
    }
}

pub(crate) use global_ignore_file::GlobalIgnoreFile;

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
        let dirs = global_excludes_dirs(repo, cached);
        let names = excludes_watch_names(repo, cached);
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
    let dirs = global_excludes_dirs(repo, cached);
    let names = Rc::new(RefCell::new(excludes_watch_names(repo, cached)));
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

/// File names in the excludes files' own parents. No ancestor is added.
fn excludes_watch_names(
    repo: &git2::Repository,
    git_excludes: Option<&GlobalIgnoreFile>,
) -> Vec<std::ffi::OsString> {
    let mut names = Vec::new();
    for file in global_excludes_files(repo, git_excludes) {
        if !is_global_excludes_file(repo, file.path(), git_excludes) {
            continue;
        }
        let Some(name) = file.path().file_name() else {
            continue;
        };
        let name = name.to_os_string();
        if names.iter().any(|have| have == &name) {
            continue;
        }
        names.push(name);
    }
    names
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
                    .and_then(|file| file.path().file_name().map(|name| name.to_os_string()))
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

fn same_path(left: &Path, right: &Path) -> bool {
    if left == right {
        return true;
    }
    match (std::fs::canonicalize(left), std::fs::canonicalize(right)) {
        (Ok(left), Ok(right)) => left == right,
        _ => false,
    }
}

pub(crate) fn global_excludes_path(repo: &git2::Repository) -> Option<GlobalIgnoreFile> {
    let configured = match repo.config() {
        Ok(config) => match config.get_path("core.excludesFile") {
            Ok(path) => Some(path),
            Err(err) if err.code() == git2::ErrorCode::NotFound => None,
            Err(_) => None,
        },
        Err(_) => None,
    };
    if let Some(path) = configured {
        return Some(GlobalIgnoreFile::new(path));
    }
    xdg_git_ignore(
        ignore_env("XDG_CONFIG_HOME").as_deref(),
        ignore_env("HOME").as_deref(),
        ignore_env("USERPROFILE").as_deref(),
    )
}

/// Process environment, unless a test pointed this key at a temp directory.
fn ignore_env(key: &str) -> Option<std::ffi::OsString> {
    #[cfg(test)]
    {
        let over = match key {
            "HOME" => crate::worktree::app_ignore::git_env_home_for_test(),
            "XDG_CONFIG_HOME" => crate::worktree::app_ignore::git_env_xdg_for_test(),
            _ => None,
        };
        if let Some(path) = over {
            return Some(path.into_os_string());
        }
    }
    std::env::var_os(key)
}

#[cfg(test)]
pub(crate) fn resolved_xdg_git_ignore() -> Option<GlobalIgnoreFile> {
    xdg_git_ignore(
        ignore_env("XDG_CONFIG_HOME").as_deref(),
        ignore_env("HOME").as_deref(),
        ignore_env("USERPROFILE").as_deref(),
    )
}

const GIT_CONFIG_TIMEOUT: Duration = Duration::from_secs(2);

/// One worker answer for `git config --get core.excludesFile`.
///
/// The excludes file stays in this struct. `path` is absent when git is
/// missing, exits non-zero, or is stopped. Debug names that fact and does
/// not print the file.
pub(crate) struct GitExcludesAnswer {
    pub(crate) repo: PathBuf,
    pub(crate) gen: u64,
    path: Option<GlobalIgnoreFile>,
}

impl Clone for GitExcludesAnswer {
    fn clone(&self) -> Self {
        Self {
            repo: self.repo.clone(),
            gen: self.gen,
            path: self.path.as_ref().map(GlobalIgnoreFile::duplicate),
        }
    }
}

impl PartialEq for GitExcludesAnswer {
    fn eq(&self, other: &Self) -> bool {
        self.repo == other.repo
            && self.gen == other.gen
            && match (&self.path, &other.path) {
                (None, None) => true,
                (Some(left), Some(right)) => left.path() == right.path(),
                _ => false,
            }
    }
}

impl Eq for GitExcludesAnswer {}

impl std::fmt::Debug for GitExcludesAnswer {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("GitExcludesAnswer")
            .field("repo", &self.repo)
            .field("gen", &self.gen)
            .field("has_file", &self.path.is_some())
            .finish()
    }
}

impl GitExcludesAnswer {
    /// The sealed excludes file, when git returned one.
    #[must_use]
    pub(crate) fn excludes_file(&self) -> Option<GlobalIgnoreFile> {
        self.path.as_ref().map(GlobalIgnoreFile::duplicate)
    }

    /// Build an answer in tests. The path goes in and does not come back out.
    #[cfg(test)]
    pub(crate) fn for_test(repo: PathBuf, gen: u64, path: Option<PathBuf>) -> Self {
        Self {
            repo,
            gen,
            path: path.map(GlobalIgnoreFile::new),
        }
    }
}

/// True when `answer` is for this repository and this lookup generation.
#[must_use]
pub(crate) fn excludes_answer_current(repo: &Path, gen: u64, answer: &GitExcludesAnswer) -> bool {
    answer.gen == gen && answer.repo == repo
}

/// Run `git config --get core.excludesFile` on a worker and send the answer.
///
/// The main thread must not call [`read_git_excludes`]. It only reads a
/// cached [`GitExcludesAnswer`]. A missing git, a bad exit, or a timeout
/// sends an answer with no file. There is no `set_var`.
pub(crate) fn spawn_git_excludes_lookup(
    repo_dir: PathBuf,
    gen: u64,
    env: Vec<(String, std::ffi::OsString)>,
    program: std::ffi::OsString,
    tx: std::sync::mpsc::Sender<GitExcludesAnswer>,
) {
    std::thread::spawn(move || {
        let path = read_git_excludes(&repo_dir, &env, program.as_os_str());
        let _ = tx.send(GitExcludesAnswer {
            repo: repo_dir,
            gen,
            path: path.map(GlobalIgnoreFile::new),
        });
    });
}

/// `program` is `git` on PATH. Tests pass a full path so a Windows `git.cmd`
/// is the program that actually runs.
fn read_git_excludes(
    repo_dir: &Path,
    env: &[(String, std::ffi::OsString)],
    program: &std::ffi::OsStr,
) -> Option<PathBuf> {
    let mut cmd = std::process::Command::new(program);
    cmd.arg("-C")
        .arg(repo_dir)
        .args(["config", "--path", "--get", "core.excludesFile"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000);
    }
    for (key, value) in env {
        cmd.env(key, value);
    }
    let mut child = cmd.spawn().ok()?;
    let mut stdout = child.stdout.take()?;
    let reader = std::thread::spawn(move || {
        let mut buf = Vec::new();
        let _ = std::io::Read::read_to_end(&mut stdout, &mut buf);
        buf
    });
    let started = std::time::Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if started.elapsed() >= GIT_CONFIG_TIMEOUT => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = reader.join();
                return None;
            }
        }
    };
    let buf = reader.join().ok()?;
    if status.success() {
        path_from_git_stdout(&buf)
    } else {
        None
    }
}

fn path_from_git_stdout(buf: &[u8]) -> Option<PathBuf> {
    let mut bytes = buf;
    if let Some(stripped) = bytes.strip_suffix(b"\n") {
        bytes = stripped;
    }
    if let Some(stripped) = bytes.strip_suffix(b"\r") {
        bytes = stripped;
    }
    if bytes.is_empty() || bytes.contains(&b'\n') || bytes.contains(&0) {
        return None;
    }
    Some(os_path(bytes))
}

#[cfg(unix)]
fn os_path(bytes: &[u8]) -> PathBuf {
    use std::os::unix::ffi::OsStringExt;
    PathBuf::from(std::ffi::OsString::from_vec(bytes.to_vec()))
}

#[cfg(not(unix))]
fn os_path(bytes: &[u8]) -> PathBuf {
    PathBuf::from(String::from_utf8_lossy(bytes).as_ref())
}

fn xdg_git_ignore(
    xdg: Option<&std::ffi::OsStr>,
    home: Option<&std::ffi::OsStr>,
    userprofile: Option<&std::ffi::OsStr>,
) -> Option<GlobalIgnoreFile> {
    if let Some(xdg) = xdg.filter(|value| !value.is_empty()) {
        return Some(GlobalIgnoreFile::new(
            PathBuf::from(xdg).join("git").join("ignore"),
        ));
    }
    let home = home
        .filter(|value| !value.is_empty())
        .or_else(|| userprofile.filter(|value| !value.is_empty()));
    home.map(|home| {
        GlobalIgnoreFile::new(
            PathBuf::from(home)
                .join(".config")
                .join("git")
                .join("ignore"),
        )
    })
}

#[cfg(test)]
#[path = "excludes_tests.rs"]
mod tests;
