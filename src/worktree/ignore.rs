//! Gitignore matching for one worktree.
//!
//! Patterns follow Git. A `#` line is a comment. Trailing spaces are
//! stripped unless written as `\ `. A leading `\#` or `\!` is literal.
//! `!` negates. A trailing `/` matches directories only. A `/` at the
//! start or in the middle anchors the pattern. `*` and `?` do not cross
//! `/`. `**` follows Git's forms. Bracket expressions match one byte.
//!
//! The last match wins. Sources, from lowest precedence to highest, are
//! `core.excludesFile` (or the XDG `git/ignore` file), then a different
//! excludes file already cached from `git config`, then `info/exclude`,
//! then `.gitignore` from the worktree root down to the deepest directory.
//! An excluded directory excludes everything under it. That check walks
//! from the top down, and it does not read a `.gitignore` inside an
//! excluded directory.
//!
//! `core.ignorecase` folds ASCII letters only. Ignore files are bytes,
//! and a leading UTF-8 BOM is skipped.
//!
//! [`IgnoreSet`] is the Files dimming snapshot. It reads the index for
//! tracked paths and this matcher for rules. libgit2 is not asked which
//! paths are ignored.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
#[cfg(test)]
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use super::mgr;

const NEGATIVE: u8 = 1;
const MUST_DIR: u8 = 2;
const NO_DIR: u8 = 4;
const ENDSWITH: u8 = 8;

const WM_CASEFOLD: u32 = 1;
const WM_PATHNAME: u32 = 2;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Wm {
    Match,
    NoMatch,
    AbortAll,
    AbortToStarStar,
}

struct Pat {
    text: Vec<u8>,
    flags: u8,
    /// Bytes of `text` before the first glob character, clamped to `text`.
    literal_len: usize,
    /// Directory that owns this pattern, without a trailing slash.
    /// Empty for the worktree root, `info/exclude`, and the global file.
    base: Vec<u8>,
    /// 1-based line in the source file. Comments and blank lines count.
    line: u32,
}

impl Pat {
    fn negative(&self) -> bool {
        self.flags & NEGATIVE != 0
    }

    fn must_dir(&self) -> bool {
        self.flags & MUST_DIR != 0
    }

    fn no_dir(&self) -> bool {
        self.flags & NO_DIR != 0
    }

    fn endswith(&self) -> bool {
        self.flags & ENDSWITH != 0
    }

    fn hit(&self, path: &[u8], is_dir: bool, ignore_case: bool) -> bool {
        if self.must_dir() && !is_dir {
            return false;
        }
        if self.no_dir() {
            return match_basename(base_name(path), self, ignore_case);
        }
        match_pathname(path, &self.base, self, ignore_case)
    }
}

/// The pattern that decided a path, including a negation.
///
/// `None` from [`IgnoreRules::deciding_rule`] means no pattern matched.
/// A parent directory that is already excluded wins, and a later negation
/// under that directory is not the decider.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct IgnoreMatch {
    pub(crate) ignored: bool,
    pub(crate) source: IgnoreMatchSource,
}

/// Where the deciding pattern was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IgnoreMatchSource {
    /// `.gitignore` in `dir`. Empty `dir` is the worktree root.
    Gitignore { dir: String, line: u32 },
    /// `core.excludesFile`, or the XDG global ignore file.
    Global,
    /// `info/exclude` in the common git directory.
    InfoExclude { line: u32 },
}

impl IgnoreMatchSource {
    /// Short label for a row. Global rules stay the word `global`.
    ///
    /// The tracking-sync plan is the caller. The window does not call it yet.
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn label(&self) -> String {
        match self {
            Self::Gitignore { dir, line } => {
                if dir.is_empty() {
                    format!(".gitignore:{line}")
                } else {
                    format!("{dir}/.gitignore:{line}")
                }
            }
            Self::Global => "global".to_string(),
            Self::InfoExclude { line } => format!("info/exclude:{line}"),
        }
    }

    /// True for the global ignore file and for `info/exclude`.
    ///
    /// Those rules are this machine's. A repository `.gitignore` is shared.
    /// The tracking-sync plan is the caller. The window does not call it yet.
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn this_machine_only(&self) -> bool {
        !matches!(self, Self::Gitignore { .. })
    }
}

/// Ignore rules for one repository.
///
/// [`IgnoreRules::is_ignored`] takes a worktree-relative path with `/`
/// separators and no leading slash. `is_dir` is whether that path is a
/// directory. The path is not normalized.
pub(crate) struct IgnoreRules {
    usable: bool,
    workdir: PathBuf,
    ignore_case: Cell<bool>,
    global: RefCell<Vec<Pat>>,
    info: RefCell<Vec<Pat>>,
    cache: RefCell<HashMap<String, Vec<Pat>>>,
}

impl IgnoreRules {
    /// Load global and `info/exclude` rules. `.gitignore` files load on use.
    /// A bare repository ignores nothing.
    #[must_use]
    pub(crate) fn from_repo(repo: &git2::Repository) -> Self {
        Self::from_parts(repo, None)
    }

    /// Same as [`Self::from_repo`], plus a cached `git config` excludes path.
    ///
    /// `git_excludes` is the path a worker already stored. This does not
    /// spawn git. There is no `set_var`.
    #[must_use]
    pub(crate) fn from_parts(repo: &git2::Repository, git_excludes: Option<&Path>) -> Self {
        let Some(workdir) = repo.workdir().map(Path::to_path_buf) else {
            return Self::empty();
        };
        let ignore_case = repo
            .config()
            .and_then(|config| config.get_bool("core.ignorecase"))
            .unwrap_or(false);
        let global = global_patterns(repo, git_excludes);
        // Linked worktrees keep this file in the common git directory.
        let info = read_patterns(&repo.commondir().join("info").join("exclude"), "");
        Self {
            usable: true,
            workdir,
            ignore_case: Cell::new(ignore_case),
            global: RefCell::new(global),
            info: RefCell::new(info),
            cache: RefCell::new(HashMap::new()),
        }
    }

    fn empty() -> Self {
        Self {
            usable: false,
            workdir: PathBuf::new(),
            ignore_case: Cell::new(false),
            global: RefCell::new(Vec::new()),
            info: RefCell::new(Vec::new()),
            cache: RefCell::new(HashMap::new()),
        }
    }

    /// Whether `core.ignorecase` is set. ASCII letters only, same as matching.
    ///
    /// The tracking-sync plan is the caller. The window does not call it yet.
    #[must_use]
    #[allow(dead_code)]
    pub(crate) fn ignores_case(&self) -> bool {
        self.ignore_case.get()
    }

    /// Whether Git would ignore `rel`.
    #[must_use]
    pub(crate) fn is_ignored(&self, rel: &str, is_dir: bool) -> bool {
        self.deciding_rule(rel, is_dir)
            .is_some_and(|hit| hit.ignored)
    }

    /// The pattern Git would use for `rel`, if any pattern matches.
    ///
    /// The last match in the highest source wins. An excluded parent
    /// directory is that match for everything underneath it.
    #[must_use]
    pub(crate) fn deciding_rule(&self, rel: &str, is_dir: bool) -> Option<IgnoreMatch> {
        if !self.usable {
            return None;
        }
        let path = rel.trim_end_matches('/');
        if path.is_empty() {
            return None;
        }
        let mut acc = String::new();
        let parts: Vec<&str> = path.split('/').collect();
        for (index, part) in parts.iter().enumerate() {
            if index + 1 == parts.len() {
                break;
            }
            if !acc.is_empty() {
                acc.push('/');
            }
            acc.push_str(part);
            let parent = parent_of(&acc).unwrap_or_default();
            if let Some(hit) = self.decision(&acc, true, &parent) {
                if hit.ignored {
                    return Some(hit);
                }
            }
        }
        let parent = parent_of(path).unwrap_or_default();
        self.decision(path, is_dir, &parent)
    }

    fn decision(&self, path: &str, is_dir: bool, deepest: &str) -> Option<IgnoreMatch> {
        let dirs = chain(deepest);
        for dir in &dirs {
            self.ensure(dir);
        }
        let ignore_case = self.ignore_case.get();
        let cache = self.cache.borrow();
        for dir in &dirs {
            if let Some(pats) = cache.get(dir) {
                if let Some(hit) = last_hit(pats, path, is_dir, ignore_case) {
                    return Some(IgnoreMatch {
                        ignored: hit.ignored,
                        source: IgnoreMatchSource::Gitignore {
                            dir: hit.base,
                            line: hit.line,
                        },
                    });
                }
            }
        }
        drop(cache);
        let info = self.info.borrow();
        if let Some(hit) = last_hit(&info, path, is_dir, ignore_case) {
            return Some(IgnoreMatch {
                ignored: hit.ignored,
                source: IgnoreMatchSource::InfoExclude { line: hit.line },
            });
        }
        drop(info);
        let global = self.global.borrow();
        last_hit(&global, path, is_dir, ignore_case).map(|hit| IgnoreMatch {
            ignored: hit.ignored,
            source: IgnoreMatchSource::Global,
        })
    }

    /// Drop every shared rule and every directory cache.
    fn drop_all_rules(&self) {
        self.global.borrow_mut().clear();
        self.info.borrow_mut().clear();
        self.cache.borrow_mut().clear();
    }

    /// Read `core.ignorecase`, the global excludes file, and `info/exclude` again.
    ///
    /// `git_excludes` is the cached path. This does not spawn git.
    fn reload_shared(&self, repo: &git2::Repository, git_excludes: Option<&Path>) {
        let ignore_case = repo
            .config()
            .and_then(|config| config.get_bool("core.ignorecase"))
            .unwrap_or(false);
        self.ignore_case.set(ignore_case);
        let global = if repo.workdir().is_some() {
            global_patterns(repo, git_excludes)
        } else {
            Vec::new()
        };
        let info = read_patterns(&repo.commondir().join("info").join("exclude"), "");
        *self.global.borrow_mut() = global;
        *self.info.borrow_mut() = info;
    }

    fn ensure(&self, dir: &str) {
        if self.cache.borrow().contains_key(dir) {
            return;
        }
        let file = if dir.is_empty() {
            self.workdir.join(".gitignore")
        } else {
            self.workdir.join(dir).join(".gitignore")
        };
        let pats = read_patterns(&file, dir);
        self.cache.borrow_mut().insert(dir.to_string(), pats);
    }
}

#[cfg(test)]
fn next_gen() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// One Files-tab dimming snapshot.
///
/// `tracked` is every index path. `tracked_dirs` is each parent folder of
/// those paths, plus a gitlink. Rules for each directory load on use.
/// Globals are `core.excludesFile` (or the XDG file), a different file from
/// the cached `git config` path, and `info/exclude`.
/// `memo` stores dimming decisions for this snapshot only.
/// What a watch saw. Global excludes, `info/exclude`, and git config drop every rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum IgnoreSource {
    /// One directory's `.gitignore`. Empty is the worktree root.
    Gitignore(String),
    /// Global excludes, `info/exclude`, or git config.
    AllRules,
    /// The index. Tracked paths change. Loaded rules stay.
    Index,
}

pub(crate) struct IgnoreSet {
    /// Bumps on every build. A paint does not read it.
    #[cfg(test)]
    pub(crate) gen: u64,
    tracked: RefCell<HashSet<String>>,
    tracked_dirs: RefCell<HashSet<String>>,
    rules: IgnoreRules,
    memo: RefCell<HashMap<(String, bool), bool>>,
}

impl IgnoreSet {
    /// Index plus config. `.gitignore` files load on the first question.
    #[must_use]
    pub(crate) fn from_repo(repo: &git2::Repository) -> Self {
        Self::from_repo_with(repo, None)
    }

    /// Index plus config, with a cached git excludes path. This does not spawn git.
    #[must_use]
    pub(crate) fn from_repo_with(repo: &git2::Repository, git_excludes: Option<&Path>) -> Self {
        let (tracked, tracked_dirs) = index_paths(repo);
        Self {
            #[cfg(test)]
            gen: next_gen(),
            tracked: RefCell::new(tracked),
            tracked_dirs: RefCell::new(tracked_dirs),
            rules: match git_excludes {
                Some(path) => IgnoreRules::from_parts(repo, Some(path)),
                None => IgnoreRules::from_repo(repo),
            },
            memo: RefCell::new(HashMap::new()),
        }
    }

    /// Drop the rules `source` can change, clear dimming decisions, and read those rules again.
    ///
    /// A `.gitignore` drops that directory only. Global excludes, `info/exclude`, and git
    /// config drop every loaded rule. The index reloads tracked paths and leaves rules in place.
    pub(crate) fn note_source(
        &self,
        repo: &git2::Repository,
        source: IgnoreSource,
        git_excludes: Option<&Path>,
    ) {
        match &source {
            IgnoreSource::Gitignore(dir) => {
                self.rules.cache.borrow_mut().remove(dir);
            }
            IgnoreSource::AllRules => self.rules.drop_all_rules(),
            IgnoreSource::Index => {}
        }
        self.memo.borrow_mut().clear();
        match source {
            IgnoreSource::Gitignore(dir) => self.rules.ensure(&dir),
            IgnoreSource::AllRules => self.rules.reload_shared(repo, git_excludes),
            IgnoreSource::Index => {
                let (tracked, tracked_dirs) = index_paths(repo);
                *self.tracked.borrow_mut() = tracked;
                *self.tracked_dirs.borrow_mut() = tracked_dirs;
            }
        }
    }

    /// Whether the Files row for `rel` should dim.
    ///
    /// `.git-mgr` never dims. A tracked file never dims. A folder that
    /// contains a tracked file never dims. Anything else uses the cached
    /// decision, and an already-dimmed parent folder dims its children.
    #[must_use]
    pub(crate) fn is_dimmed(&self, rel: &str, is_dir: bool) -> bool {
        let path = rel.trim_matches('/');
        if path.is_empty() || mgr::is_mgr_rel(Path::new(path)) {
            return false;
        }
        self.dimmed_cleaned(path, is_dir)
    }

    fn dimmed_cleaned(&self, path: &str, is_dir: bool) -> bool {
        let key = (path.to_string(), is_dir);
        if let Some(hit) = self.memo.borrow().get(&key).copied() {
            return hit;
        }
        let tracked = self.tracked.borrow().contains(path);
        let tracked_dir = is_dir && self.tracked_dirs.borrow().contains(path);
        let decision = if tracked || tracked_dir {
            false
        } else if let Some(parent) = path.rfind('/').map(|at| &path[..at]) {
            if self.dimmed_cleaned(parent, true) {
                true
            } else {
                self.rules.is_ignored(path, is_dir)
            }
        } else {
            self.rules.is_ignored(path, is_dir)
        };
        self.memo.borrow_mut().insert(key, decision);
        decision
    }
}

const GITLINK_MODE: u32 = 0o160000;

fn index_paths(repo: &git2::Repository) -> (HashSet<String>, HashSet<String>) {
    let mut tracked = HashSet::new();
    let mut tracked_dirs = HashSet::new();
    let Ok(index) = repo.index() else {
        return (tracked, tracked_dirs);
    };
    for entry in index.iter() {
        let Ok(path) = std::str::from_utf8(&entry.path) else {
            continue;
        };
        if path.is_empty() {
            continue;
        }
        if entry.mode == GITLINK_MODE {
            tracked_dirs.insert(path.to_string());
        }
        let mut end = path.len();
        while let Some(at) = path[..end].rfind('/') {
            tracked_dirs.insert(path[..at].to_string());
            end = at;
        }
        tracked.insert(path.to_string());
    }
    (tracked, tracked_dirs)
}

struct PatHit {
    ignored: bool,
    base: String,
    line: u32,
}

fn last_hit(pats: &[Pat], path: &str, is_dir: bool, ignore_case: bool) -> Option<PatHit> {
    let bytes = path.as_bytes();
    for pat in pats.iter().rev() {
        if pat.hit(bytes, is_dir, ignore_case) {
            let base = String::from_utf8(pat.base.clone()).unwrap_or_default();
            return Some(PatHit {
                ignored: !pat.negative(),
                base,
                line: pat.line,
            });
        }
    }
    None
}

fn chain(deepest: &str) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut cur = deepest.to_string();
    loop {
        let parent = parent_of(&cur);
        dirs.push(cur);
        match parent {
            Some(next) => cur = next,
            None => break,
        }
    }
    dirs
}

fn parent_of(path: &str) -> Option<String> {
    if path.is_empty() {
        return None;
    }
    match path.rfind('/') {
        Some(index) => Some(path[..index].to_string()),
        None => Some(String::new()),
    }
}

/// Which ignore source `changed` belongs to, if it is one this snapshot watches.
#[must_use]
pub(crate) fn classify_ignore_source(
    workdir: &Path,
    git_dir: &Path,
    common_dir: &Path,
    excludes: Option<&Path>,
    changed: &Path,
) -> Option<IgnoreSource> {
    if changed.file_name().and_then(|name| name.to_str()) == Some(".gitignore") {
        if let Ok(rel) = changed.strip_prefix(workdir) {
            let parent = rel.parent().unwrap_or(Path::new(""));
            let key = parent.to_string_lossy().replace('\\', "/");
            return Some(IgnoreSource::Gitignore(key));
        }
    }
    if meta_file(changed, git_dir, "index") {
        return Some(IgnoreSource::Index);
    }
    if meta_file(changed, git_dir, "config") || meta_file(changed, common_dir, "config") {
        return Some(IgnoreSource::AllRules);
    }
    if info_exclude(changed, common_dir) || info_exclude(changed, git_dir) {
        return Some(IgnoreSource::AllRules);
    }
    if let Some(excludes) = excludes {
        if same_path(changed, excludes) {
            return Some(IgnoreSource::AllRules);
        }
    }
    None
}

/// True when `path` is this repository's global excludes file.
#[must_use]
pub(crate) fn is_global_excludes_file(
    repo: &git2::Repository,
    path: &Path,
    git_excludes: Option<&Path>,
) -> bool {
    global_excludes_files(repo, git_excludes)
        .iter()
        .any(|excludes| same_path(path, excludes))
}

/// Parent of each global excludes file. Missing folders are left out.
///
/// `git_excludes` is the cached path. This does not spawn git.
pub(crate) fn global_excludes_dirs(
    repo: &git2::Repository,
    git_excludes: Option<&Path>,
) -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> = Vec::new();
    for path in global_excludes_files(repo, git_excludes) {
        let Some(parent) = path.parent() else {
            continue;
        };
        if !parent.is_dir() {
            continue;
        }
        let parent = parent.to_path_buf();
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
    git_excludes: Option<&Path>,
) -> Vec<PathBuf> {
    let mut paths = Vec::new();
    if let Some(path) = global_excludes_path(repo) {
        paths.push(path);
    }
    let Some(git_path) = git_excludes else {
        return paths;
    };
    if paths.iter().any(|path| same_path(path, git_path)) {
        return paths;
    }
    paths.push(git_path.to_path_buf());
    paths
}

fn meta_file(path: &Path, git_dir: &Path, name: &str) -> bool {
    if path.file_name().and_then(|file| file.to_str()) != Some(name) {
        return false;
    }
    path.parent()
        .is_some_and(|parent| same_path(parent, git_dir))
}

fn info_exclude(path: &Path, git_dir: &Path) -> bool {
    if path.file_name().and_then(|name| name.to_str()) != Some("exclude") {
        return false;
    }
    let Some(info) = path.parent() else {
        return false;
    };
    if info.file_name().and_then(|name| name.to_str()) != Some("info") {
        return false;
    }
    info.parent()
        .is_some_and(|parent| same_path(parent, git_dir))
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

pub(crate) fn global_excludes_path(repo: &git2::Repository) -> Option<PathBuf> {
    let configured = match repo.config() {
        Ok(config) => match config.get_path("core.excludesFile") {
            Ok(path) => Some(path),
            Err(err) if err.code() == git2::ErrorCode::NotFound => None,
            Err(_) => None,
        },
        Err(_) => None,
    };
    if configured.is_some() {
        return configured;
    }
    xdg_git_ignore(
        std::env::var_os("XDG_CONFIG_HOME").as_deref(),
        std::env::var_os("HOME").as_deref(),
        std::env::var_os("USERPROFILE").as_deref(),
    )
}

/// libgit2's excludes patterns, then the cached git file when that path differs.
///
/// This does not spawn git.
fn global_patterns(repo: &git2::Repository, git_excludes: Option<&Path>) -> Vec<Pat> {
    let configured = global_excludes_path(repo);
    let mut patterns = configured
        .as_ref()
        .map(|path| read_patterns(path, ""))
        .unwrap_or_default();
    let Some(git_path) = git_excludes else {
        return patterns;
    };
    let same = configured
        .as_ref()
        .is_some_and(|path| same_path(path, git_path));
    if !same {
        patterns.extend(read_patterns(git_path, ""));
    }
    patterns
}

const GIT_CONFIG_TIMEOUT: Duration = Duration::from_secs(2);

/// One worker answer for `git config --get core.excludesFile`.
///
/// `path` is `None` when git is missing, exits non-zero, or is stopped.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GitExcludesAnswer {
    pub(crate) repo: PathBuf,
    pub(crate) gen: u64,
    pub(crate) path: Option<PathBuf>,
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
/// sends `path: None`. There is no `set_var`.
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
            path,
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
) -> Option<PathBuf> {
    if let Some(xdg) = xdg.filter(|value| !value.is_empty()) {
        return Some(PathBuf::from(xdg).join("git").join("ignore"));
    }
    let home = home
        .filter(|value| !value.is_empty())
        .or_else(|| userprofile.filter(|value| !value.is_empty()));
    home.map(|home| {
        PathBuf::from(home)
            .join(".config")
            .join("git")
            .join("ignore")
    })
}

fn read_patterns(path: &Path, base: &str) -> Vec<Pat> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    parse_patterns(&bytes, base)
}

fn parse_patterns(bytes: &[u8], base: &str) -> Vec<Pat> {
    let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let base_bytes = base.as_bytes();
    let mut out = Vec::new();
    let mut index = 0;
    let mut line_no = 0u32;
    while index < bytes.len() {
        line_no = line_no.saturating_add(1);
        let start = index;
        while index < bytes.len() && bytes[index] != b'\n' {
            index += 1;
        }
        let mut end = index;
        if index < bytes.len() {
            index += 1;
        }
        if end > start && bytes[end - 1] == b'\r' {
            end -= 1;
        }
        if start == end || bytes[start] == b'#' {
            continue;
        }
        let mut line = bytes[start..end].to_vec();
        if !trim_trailing_spaces(&mut line) {
            continue;
        }
        if let Some(pat) = compile_pattern(&line, base_bytes, line_no) {
            out.push(pat);
        }
    }
    out
}

/// Git's trailing-space trim. A lone trailing backslash stops the trim.
/// Returns false when the line is empty afterwards.
fn trim_trailing_spaces(buf: &mut Vec<u8>) -> bool {
    let mut last_space: Option<usize> = None;
    let mut index = 0;
    while index < buf.len() {
        match buf[index] {
            b' ' => {
                if last_space.is_none() {
                    last_space = Some(index);
                }
                index += 1;
            }
            b'\\' => {
                index += 1;
                if index >= buf.len() {
                    return !buf.is_empty();
                }
                last_space = None;
                index += 1;
            }
            _ => {
                last_space = None;
                index += 1;
            }
        }
    }
    if let Some(at) = last_space {
        buf.truncate(at);
    }
    !buf.is_empty()
}

fn compile_pattern(line: &[u8], base: &[u8], line_no: u32) -> Option<Pat> {
    let mut flags = 0;
    let mut text = line;
    if text.first() == Some(&b'!') {
        flags |= NEGATIVE;
        text = &text[1..];
    }
    if text.last() == Some(&b'/') {
        flags |= MUST_DIR;
        text = &text[..text.len() - 1];
    }
    if text.is_empty() {
        return None;
    }
    if !text.contains(&b'/') {
        flags |= NO_DIR;
    }
    let literal_len = simple_length(text).min(text.len());
    if text.first() == Some(&b'*') && no_wildcard(&text[1..]) {
        flags |= ENDSWITH;
    }
    Some(Pat {
        text: text.to_vec(),
        flags,
        literal_len,
        base: base.to_vec(),
        line: line_no,
    })
}

fn simple_length(text: &[u8]) -> usize {
    text.iter()
        .position(|byte| is_glob(*byte))
        .unwrap_or(text.len())
}

fn no_wildcard(text: &[u8]) -> bool {
    simple_length(text) == text.len()
}

fn is_glob(byte: u8) -> bool {
    matches!(byte, b'*' | b'?' | b'[' | b'\\')
}

fn match_basename(name: &[u8], pat: &Pat, ignore_case: bool) -> bool {
    if pat.literal_len == pat.text.len() {
        return eq_bytes(&pat.text, name, ignore_case);
    }
    if pat.endswith() {
        let suffix = &pat.text[1..];
        return suffix.len() <= name.len()
            && eq_bytes(suffix, &name[name.len() - suffix.len()..], ignore_case);
    }
    wildmatch(&pat.text, name, case_flag(ignore_case))
}

fn match_pathname(path: &[u8], base: &[u8], pat: &Pat, ignore_case: bool) -> bool {
    let mut pattern = pat.text.as_slice();
    let mut prefix = pat.literal_len;
    if pattern.first() == Some(&b'/') {
        pattern = &pattern[1..];
        prefix = prefix.saturating_sub(1);
    }
    if !base.is_empty() {
        if path.len() < base.len() + 1 || path.get(base.len()) != Some(&b'/') {
            return false;
        }
        if !eq_bytes(&path[..base.len()], base, ignore_case) {
            return false;
        }
    }
    let name = if base.is_empty() {
        path
    } else {
        &path[base.len() + 1..]
    };
    let flags = WM_PATHNAME | case_flag(ignore_case);
    if prefix > 0 {
        if prefix > name.len() || prefix > pattern.len() {
            return false;
        }
        if !eq_bytes(&pattern[..prefix], &name[..prefix], ignore_case) {
            return false;
        }
        let pattern = &pattern[prefix..];
        let name = &name[prefix..];
        if pattern.is_empty() && name.is_empty() {
            return true;
        }
        return wildmatch(pattern, name, flags);
    }
    wildmatch(pattern, name, flags)
}

fn case_flag(ignore_case: bool) -> u32 {
    if ignore_case {
        WM_CASEFOLD
    } else {
        0
    }
}

fn eq_bytes(left: &[u8], right: &[u8], ignore_case: bool) -> bool {
    if left.len() != right.len() {
        return false;
    }
    if !ignore_case {
        return left == right;
    }
    left.iter().zip(right).all(|(a, b)| fold(*a) == fold(*b))
}

fn base_name(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|byte| *byte == b'/') {
        Some(index) => &path[index + 1..],
        None => path,
    }
}

fn fold(byte: u8) -> u8 {
    byte.to_ascii_lowercase()
}

fn at(bytes: &[u8], index: usize) -> u8 {
    bytes.get(index).copied().unwrap_or(0)
}

fn wildmatch(pattern: &[u8], text: &[u8], flags: u32) -> bool {
    dowild(pattern, 0, text, 0, flags) == Wm::Match
}

fn dowild(pat: &[u8], mut pi: usize, text: &[u8], mut ti: usize, flags: u32) -> Wm {
    let origin = pi;
    let pathname = flags & WM_PATHNAME != 0;
    let casefold = flags & WM_CASEFOLD != 0;
    loop {
        let mut p_ch = at(pat, pi);
        if p_ch == 0 {
            return if at(text, ti) == 0 {
                Wm::Match
            } else {
                Wm::NoMatch
            };
        }
        let mut t_ch = at(text, ti);
        if t_ch == 0 && p_ch != b'*' {
            return Wm::AbortAll;
        }
        if casefold {
            t_ch = fold(t_ch);
            p_ch = fold(p_ch);
        }
        match p_ch {
            b'\\' => {
                pi += 1;
                if t_ch != at(pat, pi) {
                    return Wm::NoMatch;
                }
                ti += 1;
                pi += 1;
            }
            b'?' => {
                if pathname && t_ch == b'/' {
                    return Wm::NoMatch;
                }
                ti += 1;
                pi += 1;
            }
            b'*' => match star(pat, pi, origin, text, ti, t_ch, flags, pathname, casefold) {
                Star::Done(result) => return result,
                Star::Next {
                    pi: next_pi,
                    ti: next_ti,
                } => {
                    pi = next_pi;
                    ti = next_ti;
                }
            },
            b'[' => match character_class(pat, pi, t_ch, pathname, casefold) {
                Class::NoMatch => return Wm::NoMatch,
                Class::Abort => return Wm::AbortAll,
                Class::Matched { pi: next_pi } => {
                    pi = next_pi;
                    ti += 1;
                }
            },
            _ => {
                if t_ch != p_ch {
                    return Wm::NoMatch;
                }
                ti += 1;
                pi += 1;
            }
        }
    }
}

enum Star {
    Done(Wm),
    Next { pi: usize, ti: usize },
}

#[allow(clippy::too_many_arguments)]
fn star(
    pat: &[u8],
    mut pi: usize,
    origin: usize,
    text: &[u8],
    mut ti: usize,
    mut t_ch: u8,
    flags: u32,
    pathname: bool,
    casefold: bool,
) -> Star {
    pi += 1;
    let mut match_slash = !pathname;
    if at(pat, pi) == b'*' {
        let prev_p = pi;
        pi += 1;
        while at(pat, pi) == b'*' {
            pi += 1;
        }
        let bounded = prev_p - origin < 2 || (prev_p >= 2 && at(pat, prev_p - 2) == b'/');
        let tail_ok = at(pat, pi) == 0
            || at(pat, pi) == b'/'
            || (at(pat, pi) == b'\\' && at(pat, pi + 1) == b'/');
        if !pathname {
            match_slash = true;
        } else if bounded && tail_ok {
            if at(pat, pi) == b'/' && dowild(pat, pi + 1, text, ti, flags) == Wm::Match {
                return Star::Done(Wm::Match);
            }
            match_slash = true;
        } else {
            match_slash = false;
        }
    } else if pathname {
        match_slash = false;
    }
    if at(pat, pi) == 0 {
        if !match_slash && text.get(ti..).unwrap_or(&[]).contains(&b'/') {
            return Star::Done(Wm::AbortToStarStar);
        }
        return Star::Done(Wm::Match);
    }
    if !match_slash && at(pat, pi) == b'/' {
        let rest = text.get(ti..).unwrap_or(&[]);
        let Some(offset) = rest.iter().position(|byte| *byte == b'/') else {
            return Star::Done(Wm::AbortAll);
        };
        return Star::Next {
            pi: pi + 1,
            ti: ti + offset + 1,
        };
    }
    loop {
        if t_ch == 0 {
            break;
        }
        if !is_glob(at(pat, pi)) {
            let want = fold_if(at(pat, pi), casefold);
            loop {
                let raw = at(text, ti);
                if raw == 0 || (!match_slash && raw == b'/') {
                    t_ch = raw;
                    break;
                }
                t_ch = fold_if(raw, casefold);
                if t_ch == want {
                    break;
                }
                ti += 1;
            }
            if t_ch != want {
                return Star::Done(if match_slash {
                    Wm::AbortAll
                } else {
                    Wm::AbortToStarStar
                });
            }
        }
        let matched = dowild(pat, pi, text, ti, flags);
        if matched != Wm::NoMatch {
            if !match_slash || matched != Wm::AbortToStarStar {
                return Star::Done(matched);
            }
        } else if !match_slash && t_ch == b'/' {
            return Star::Done(Wm::AbortToStarStar);
        }
        ti += 1;
        t_ch = at(text, ti);
    }
    Star::Done(Wm::AbortAll)
}

fn fold_if(byte: u8, casefold: bool) -> u8 {
    if casefold {
        fold(byte)
    } else {
        byte
    }
}

enum Class {
    Matched { pi: usize },
    NoMatch,
    Abort,
}

fn character_class(pat: &[u8], mut pi: usize, t_ch: u8, pathname: bool, casefold: bool) -> Class {
    pi += 1;
    let mut p_ch = at(pat, pi);
    if p_ch == b'^' {
        p_ch = b'!';
    }
    let negated = p_ch == b'!';
    if negated {
        pi += 1;
        p_ch = at(pat, pi);
    }
    let mut prev_ch: u8 = 0;
    let mut matched = false;
    loop {
        if p_ch == 0 {
            return Class::Abort;
        }
        if p_ch == b'\\' {
            pi += 1;
            p_ch = at(pat, pi);
            if p_ch == 0 {
                return Class::Abort;
            }
            if t_ch == p_ch {
                matched = true;
            }
        } else if p_ch == b'-' && prev_ch != 0 && at(pat, pi + 1) != 0 && at(pat, pi + 1) != b']' {
            pi += 1;
            p_ch = at(pat, pi);
            if p_ch == b'\\' {
                pi += 1;
                p_ch = at(pat, pi);
                if p_ch == 0 {
                    return Class::Abort;
                }
            }
            if t_ch <= p_ch && t_ch >= prev_ch {
                matched = true;
            } else if casefold && t_ch.is_ascii_lowercase() {
                let upper = t_ch.to_ascii_uppercase();
                if upper <= p_ch && upper >= prev_ch {
                    matched = true;
                }
            }
            p_ch = 0;
        } else if p_ch == b'[' && at(pat, pi + 1) == b':' {
            match posix_class(pat, pi, t_ch, casefold) {
                Posix::Abort => return Class::Abort,
                Posix::Literal { next_pi, next_ch } => {
                    if t_ch == b'[' {
                        matched = true;
                    }
                    prev_ch = b'[';
                    pi = next_pi;
                    p_ch = next_ch;
                    if p_ch == b']' {
                        break;
                    }
                    continue;
                }
                Posix::Checked {
                    matched: class_hit,
                    bracket_at,
                } => {
                    if class_hit {
                        matched = true;
                    }
                    prev_ch = 0;
                    pi = bracket_at + 1;
                    p_ch = at(pat, pi);
                    if p_ch == b']' {
                        break;
                    }
                    continue;
                }
            }
        } else if t_ch == p_ch {
            matched = true;
        }
        prev_ch = p_ch;
        pi += 1;
        p_ch = at(pat, pi);
        if p_ch == b']' {
            break;
        }
    }
    if matched == negated || (pathname && t_ch == b'/') {
        Class::NoMatch
    } else {
        Class::Matched { pi: pi + 1 }
    }
}

enum Posix {
    Abort,
    Literal { next_pi: usize, next_ch: u8 },
    Checked { matched: bool, bracket_at: usize },
}

fn posix_class(pat: &[u8], pi: usize, t_ch: u8, casefold: bool) -> Posix {
    let class_start = pi + 2;
    let mut cursor = class_start;
    while at(pat, cursor) != 0 && at(pat, cursor) != b']' {
        cursor += 1;
    }
    if at(pat, cursor) == 0 {
        return Posix::Abort;
    }
    let name_len = cursor as isize - class_start as isize - 1;
    if name_len < 0 || at(pat, cursor - 1) != b':' {
        let next_pi = pi + 1;
        return Posix::Literal {
            next_pi,
            next_ch: at(pat, next_pi),
        };
    }
    let name = &pat[class_start..class_start + name_len as usize];
    let Some(class_hit) = posix_hit(name, t_ch, casefold) else {
        return Posix::Abort;
    };
    Posix::Checked {
        matched: class_hit,
        bracket_at: cursor,
    }
}

fn posix_hit(name: &[u8], byte: u8, casefold: bool) -> Option<bool> {
    Some(match name {
        b"alnum" => byte.is_ascii_alphanumeric(),
        b"alpha" => byte.is_ascii_alphabetic(),
        b"blank" => byte == b' ' || byte == b'\t',
        b"cntrl" => byte < 0x20 || byte == 0x7F,
        b"digit" => byte.is_ascii_digit(),
        b"graph" => (0x21..=0x7E).contains(&byte),
        b"lower" => byte.is_ascii_lowercase(),
        b"print" => (0x20..=0x7E).contains(&byte),
        b"punct" => (0x21..=0x7E).contains(&byte) && !byte.is_ascii_alphanumeric(),
        // ctype.c marks GIT_SPACE on tab, LF, CR, and space. VT and FF are control only.
        b"space" => matches!(byte, b' ' | b'\t' | b'\n' | b'\r'),
        b"upper" => byte.is_ascii_uppercase() || (casefold && byte.is_ascii_lowercase()),
        b"xdigit" => byte.is_ascii_hexdigit(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Row<'a> {
        ignored: bool,
        is_dir: bool,
        path: &'a str,
    }

    struct Case {
        name: &'static str,
        files: &'static [(&'static str, &'static [u8])],
        info: Option<&'static [u8]>,
        excludes: Option<&'static [u8]>,
        ignore_case: bool,
        rows: Vec<Row<'static>>,
    }

    fn row(ignored: bool, is_dir: bool, path: &'static str) -> Row<'static> {
        Row {
            ignored,
            is_dir,
            path,
        }
    }

    fn cases() -> Vec<Case> {
        vec![
            Case {
                name: "basic",
                files: &[(
                    ".gitignore",
                    b"*.log\nbuild/\n!keep.log\n/root.o\nsub/only.txt\n\\#hash.txt\n\\!bang.txt\n",
                )],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "a.log"),
                    row(true, false, "dir/a.log"),
                    row(false, false, "keep.log"),
                    row(true, true, "build"),
                    row(true, false, "build/a"),
                    row(true, false, "root.o"),
                    row(false, false, "nested/root.o"),
                    row(true, false, "sub/only.txt"),
                    row(false, false, "sub/other.txt"),
                    row(true, false, "#hash.txt"),
                    row(true, false, "!bang.txt"),
                    row(true, false, "note.log"),
                    row(false, false, "keep.log.bak"),
                ],
            },
            Case {
                name: "logs-file",
                files: &[(".gitignore", b"logs/\nbuild\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, false, "logs"),
                    row(false, false, "blog"),
                    row(true, false, "build"),
                ],
            },
            Case {
                name: "spaces",
                files: &[(
                    ".gitignore",
                    b"trim   \nkeep\\ \n# comment\n\\#not-comment\n  lead\n",
                )],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "trim"),
                    row(false, false, "trim "),
                    row(true, false, "keep "),
                    row(false, false, "keep"),
                    row(true, false, "#not-comment"),
                    row(false, false, "comment"),
                    row(true, false, "  lead"),
                    row(false, false, "lead"),
                ],
            },
            Case {
                name: "globs",
                files: &[(
                    ".gitignore",
                    b"foo*\nba?\nqu[a-c]x\nfile.[ch]\n[[:digit:]]num\nstar/a*b\ndir/*.c\n",
                )],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "foo"),
                    row(true, false, "foo2"),
                    row(false, false, "fo"),
                    row(true, false, "bar"),
                    row(false, false, "ba"),
                    row(false, false, "barr"),
                    row(true, false, "quax"),
                    row(true, false, "qubx"),
                    row(true, false, "qucx"),
                    row(false, false, "qudx"),
                    row(false, false, "qux"),
                    row(true, false, "file.c"),
                    row(true, false, "file.h"),
                    row(false, false, "file.ch"),
                    row(false, false, "file.d"),
                    row(true, false, "5num"),
                    row(false, false, "anum"),
                    row(true, false, "star/axb"),
                    row(true, false, "star/ab"),
                    row(false, false, "star/a/b"),
                    row(true, false, "dir/a.c"),
                    row(false, false, "dir/sub/a.c"),
                    row(false, false, "other/a.c"),
                ],
            },
            Case {
                name: "dirslash",
                files: &[(".gitignore", b"logs/\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, true, "logs"),
                    row(true, false, "logs/a"),
                    row(true, false, "logs/b/c"),
                ],
            },
            Case {
                name: "dstar",
                files: &[(".gitignore", b"**/secret\ndocs/**\na/**/b\nc/**/**\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "secret"),
                    row(true, false, "x/secret"),
                    row(true, false, "x/y/secret"),
                    row(false, true, "docs"),
                    row(true, false, "docs/a/b"),
                    row(true, true, "a/b"),
                    row(true, false, "a/b/c"),
                    row(true, false, "a/x/b"),
                    row(true, false, "a/x/y/b"),
                    row(false, false, "a/z/c"),
                    row(false, false, "ab"),
                    row(false, true, "c"),
                    row(true, false, "c/d/e"),
                ],
            },
            Case {
                name: "nested-bang",
                files: &[
                    (".gitignore", b"*\n!/keep\n!/re\n"),
                    ("keep/.gitignore", b"!wanted.txt\n"),
                    ("re/.gitignore", b"*\n!*.keep\n"),
                ],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, true, "keep"),
                    row(false, false, "keep/wanted.txt"),
                    row(true, false, "keep/other.txt"),
                    row(false, true, "re"),
                    row(false, false, "re/a.keep"),
                    row(true, false, "re/a.txt"),
                    row(true, true, "re/sub"),
                    row(true, false, "re/sub/x.keep"),
                    row(true, false, "re/sub/x.txt"),
                    row(true, false, "plain.txt"),
                ],
            },
            Case {
                name: "parent",
                files: &[(
                    ".gitignore",
                    b"secret/\n!secret/visible\npub/*\n!pub/visible\n",
                )],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, true, "secret"),
                    row(true, false, "secret/visible"),
                    row(true, false, "secret/other"),
                    row(false, true, "pub"),
                    row(false, false, "pub/visible"),
                    row(true, false, "pub/hidden"),
                ],
            },
            Case {
                name: "precedence",
                files: &[(".gitignore", b"!from-info\nfrom-root\n")],
                info: Some(b"from-info\n!shared\n"),
                excludes: Some(b"from-global\nshared\n"),
                ignore_case: false,
                rows: vec![
                    row(true, false, "from-global"),
                    row(false, false, "shared"),
                    row(false, false, "from-info"),
                    row(true, false, "from-root"),
                    row(false, false, "other"),
                ],
            },
            Case {
                name: "nested-override",
                files: &[
                    (".gitignore", b"*.secret\n"),
                    ("nested/.gitignore", b"!ok.secret\n"),
                ],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, false, "nested/ok.secret"),
                    row(true, false, "nested/no.secret"),
                    row(true, false, "ok.secret"),
                    row(false, true, "nested/deep"),
                    row(false, false, "nested/deep/ok.secret"),
                ],
            },
            Case {
                name: "anchor",
                files: &[(".gitignore", b"/top\nmid/file\n*/star\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "top"),
                    row(false, false, "a/top"),
                    row(true, false, "mid/file"),
                    row(false, false, "a/mid/file"),
                    row(true, false, "x/star"),
                    row(false, false, "star"),
                    row(false, false, "a/b/star"),
                ],
            },
            Case {
                name: "bom",
                files: &[(".gitignore", b"\xef\xbb\xbfbom.txt\ncrlf.txt\r\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "bom.txt"),
                    row(true, false, "crlf.txt"),
                    row(false, false, "bom"),
                ],
            },
            Case {
                name: "icase",
                files: &[(".gitignore", b"Foo\n[A]bar\n")],
                info: None,
                excludes: None,
                ignore_case: true,
                rows: vec![
                    row(true, false, "foo"),
                    row(true, false, "Foo"),
                    row(true, false, "FOO"),
                    row(false, false, "abar"),
                    row(false, false, "Abar"),
                    row(false, false, "bbar"),
                ],
            },
            Case {
                name: "csense",
                files: &[(".gitignore", b"Foo\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![row(false, false, "foo"), row(true, false, "Foo")],
            },
            Case {
                name: "nocross",
                files: &[(".gitignore", b"a*b\na?b\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "axb"),
                    row(true, false, "ab"),
                    row(false, false, "a/b"),
                    row(false, false, "a/xb"),
                    row(true, false, "axxb"),
                ],
            },
            Case {
                name: "classic",
                files: &[(".gitignore", b"*\n!*/\n!*.wanted\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, true, "foo"),
                    row(false, true, "foo/bar"),
                    row(false, false, "foo/a.wanted"),
                    row(true, false, "foo/a.txt"),
                    row(false, false, "foo/bar/a.wanted"),
                    row(false, false, "a.wanted"),
                    row(true, false, "a.txt"),
                ],
            },
            Case {
                name: "morestar",
                files: &[(".gitignore", b"/**/foo\nbar/**\nxyz/**/end\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "foo"),
                    row(true, false, "a/foo"),
                    row(true, false, "a/b/foo"),
                    row(false, false, "notfoo"),
                    row(false, true, "bar"),
                    row(true, false, "bar/x"),
                    row(true, false, "bar/y/z"),
                    row(false, true, "xyz"),
                    row(true, false, "xyz/end"),
                    row(true, false, "xyz/a/end"),
                ],
            },
            Case {
                name: "classneg",
                files: &[(".gitignore", b"file[!ab].txt\npre\\*.txt\nq[\\]a].txt\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "filec.txt"),
                    row(false, false, "filea.txt"),
                    row(false, false, "fileb.txt"),
                    row(true, false, "pre*.txt"),
                    row(false, false, "preX.txt"),
                    row(true, false, "q].txt"),
                    row(true, false, "qa.txt"),
                    row(false, false, "qb.txt"),
                ],
            },
            Case {
                name: "nested-deeper",
                files: &[
                    (".gitignore", b"vendor/*\n!vendor/keep/\n"),
                    ("vendor/keep/.gitignore", b"*\n!*.rs\n"),
                ],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, true, "vendor"),
                    row(true, false, "vendor/drop"),
                    row(false, true, "vendor/keep"),
                    row(false, false, "vendor/keep/a.rs"),
                    row(true, false, "vendor/keep/a.txt"),
                ],
            },
            Case {
                name: "info-only",
                files: &[],
                info: Some(b"*.tmp\n"),
                excludes: None,
                ignore_case: false,
                rows: vec![row(true, false, "a.tmp"), row(false, false, "a.txt")],
            },
            Case {
                name: "global-only",
                files: &[],
                info: None,
                excludes: Some(b"*.tmp\n!keep.tmp\n"),
                ignore_case: false,
                rows: vec![
                    row(true, false, "a.tmp"),
                    row(false, false, "keep.tmp"),
                    row(false, false, "a.txt"),
                ],
            },
            Case {
                name: "escaped-mid",
                files: &[(".gitignore", b"a\\!b\n\\#c\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "a!b"),
                    row(false, false, "ab"),
                    row(true, false, "#c"),
                ],
            },
            Case {
                name: "negated-class",
                files: &[(".gitignore", b"![[:digit:]]x\n[:digit:]\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(false, false, "5x"),
                    row(false, false, "ax"),
                    row(false, false, "55x"),
                    row(true, false, "d"),
                    row(false, false, "5"),
                ],
            },
            Case {
                name: "nested-anchor",
                files: &[("sub/.gitignore", b"inner/x\n")],
                info: None,
                excludes: None,
                ignore_case: false,
                rows: vec![
                    row(true, false, "sub/inner/x"),
                    row(false, false, "inner/x"),
                    row(false, false, "sub/inner/y"),
                    row(false, false, "sub/z/inner/x"),
                ],
            },
        ]
    }

    fn write_repo(dir: &Path, case: &Case) -> PathBuf {
        let repo = {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            git2::Repository::init_opts(dir, &opts).expect("init")
        };
        let excludes = dir.join("excludes-file");
        std::fs::write(&excludes, case.excludes.unwrap_or(b"")).expect("excludes");
        let mut config = repo.config().expect("config");
        config
            .set_str(
                "core.excludesFile",
                excludes.to_str().expect("excludes path"),
            )
            .expect("set excludes");
        config
            .set_bool("core.ignorecase", case.ignore_case)
            .expect("set ignorecase");
        drop(config);
        drop(repo);
        if let Some(info) = case.info {
            let info_dir = dir.join(".git").join("info");
            std::fs::create_dir_all(&info_dir).expect("info dir");
            std::fs::write(info_dir.join("exclude"), info).expect("info exclude");
        }
        for (rel, bytes) in case.files {
            let path = dir.join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("parent");
            }
            std::fs::write(path, bytes).expect("write rules");
        }
        excludes
    }

    fn rules_for(dir: &Path) -> IgnoreRules {
        let repo = git2::Repository::open(dir).expect("reopen");
        IgnoreRules::from_repo(&repo)
    }

    #[test]
    fn expected_table_matches_gitignore_rules() {
        let cases = cases();
        let total: usize = cases.iter().map(|case| case.rows.len()).sum();
        assert!(
            total >= 90,
            "the expected table has {total} paths, want at least 90"
        );
        for case in &cases {
            let tmp = tempfile::TempDir::new().expect("tmp");
            write_repo(tmp.path(), case);
            let rules = rules_for(tmp.path());
            for row in &case.rows {
                let got = rules.is_ignored(row.path, row.is_dir);
                assert_eq!(
                    got, row.ignored,
                    "{} path {} dir {} expected ignored {}",
                    case.name, row.path, row.is_dir, row.ignored
                );
            }
        }
    }

    #[test]
    fn colon_inside_a_class_is_literal() {
        assert!(wildmatch(b"[:]", b":", 0));
        assert!(wildmatch(b"[:digit:]", b":", 0));
        assert!(wildmatch(b"[:digit:]", b"d", 0));
        assert!(!wildmatch(b"[:digit:]", b"5", 0));
        assert!(wildmatch(b"[[:digit:]]", b"5", 0));
        assert!(!wildmatch(b"[[:digit:]]", b"d", 0));
    }

    #[test]
    fn xdg_ignore_uses_config_home_then_home() {
        let xdg = xdg_git_ignore(Some(std::ffi::OsStr::new("/tmp/xdg")), None, None);
        assert_eq!(xdg, Some(PathBuf::from("/tmp/xdg/git/ignore")));
        let home = xdg_git_ignore(
            Some(std::ffi::OsStr::new("")),
            Some(std::ffi::OsStr::new("/home/me")),
            Some(std::ffi::OsStr::new("/Users/other")),
        );
        assert_eq!(home, Some(PathBuf::from("/home/me/.config/git/ignore")));
        let profile = xdg_git_ignore(
            None,
            Some(std::ffi::OsStr::new("")),
            Some(std::ffi::OsStr::new("/Users/me")),
        );
        assert_eq!(profile, Some(PathBuf::from("/Users/me/.config/git/ignore")));
        assert_eq!(xdg_git_ignore(None, None, None), None);
    }

    #[test]
    fn space_class_matches_git_ctype() {
        let samples: &[(u8, bool)] = &[
            (b' ', true),
            (b'\t', true),
            (b'\n', true),
            (b'\r', true),
            (0x0B, false),
            (0x0C, false),
            (b'a', false),
        ];
        for (byte, hit) in samples {
            assert_eq!(wildmatch(b"[[:space:]]", &[*byte], 0), *hit, "byte {byte}");
        }
        if !git_on_path() {
            eprintln!(
                "space_class_matches_git_ctype: git is not on PATH; skipping the git compare"
            );
            return;
        }
        let tmp = tempfile::tempdir().expect("tmp");
        let repo = {
            let mut opts = git2::RepositoryInitOptions::new();
            opts.external_template(false);
            opts.initial_head("main");
            git2::Repository::init_opts(tmp.path(), &opts).expect("init")
        };
        let excludes = tmp.path().join("excludes-file");
        std::fs::write(&excludes, b"").expect("excludes");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", excludes.to_str().expect("path"))
            .expect("set excludes");
        drop(repo);
        std::fs::write(tmp.path().join(".gitignore"), b"[[:space:]]\n").expect("rules");
        for (byte, hit) in samples {
            if matches!(*byte, b'\n' | b'\r') {
                continue;
            }
            let path = String::from_utf8(vec![*byte]).expect("ascii");
            let status = std::process::Command::new("git")
                .arg("-C")
                .arg(tmp.path())
                .args(["check-ignore", "--no-index", "-q", "--"])
                .arg(&path)
                .status()
                .expect("git check-ignore");
            assert_eq!(status.success(), *hit, "git byte {byte}");
        }
    }

    fn git_on_path() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
    }

    fn materialize(dir: &Path, rows: &[Row<'_>]) {
        let dirs: Vec<&str> = rows
            .iter()
            .filter(|row| row.is_dir)
            .map(|row| row.path)
            .collect();
        for rel in dirs {
            let path = dir.join(rel);
            if path.is_file() {
                panic!("file blocks dir {rel}");
            }
            std::fs::create_dir_all(path).expect("mkdir");
        }
        for row in rows {
            if row.is_dir {
                continue;
            }
            let path = dir.join(row.path);
            if let Some(parent) = path.parent() {
                if parent.is_file() {
                    panic!("file blocks parent of {}", row.path);
                }
                std::fs::create_dir_all(parent).expect("parent");
            }
            if path.is_dir() {
                panic!("dir blocks file {}", row.path);
            }
            if !path.exists() {
                std::fs::write(&path, b"x\n").expect("file");
            }
        }
    }

    fn git_ignored(dir: &Path, rows: &[Row<'_>]) -> Vec<bool> {
        let mut stdin = String::new();
        for row in rows {
            stdin.push_str(row.path);
            stdin.push('\n');
        }
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["check-ignore", "--no-index", "-v", "-n", "--stdin"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .stderr(std::process::Stdio::piped())
            .spawn()
            .and_then(|mut child| {
                use std::io::Write;
                if let Some(mut pipe) = child.stdin.take() {
                    pipe.write_all(stdin.as_bytes())?;
                }
                child.wait_with_output()
            })
            .expect("git check-ignore");
        let text = String::from_utf8_lossy(&output.stdout);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(
            lines.len(),
            rows.len(),
            "git check-ignore lines {}\nstderr {}",
            text,
            String::from_utf8_lossy(&output.stderr)
        );
        lines
            .into_iter()
            .map(|line| match pattern_after_lineno(line) {
                None => false,
                Some(pattern) => !pattern.starts_with('!'),
            })
            .collect()
    }

    /// `source:lineno:pattern`, then a tab. The pattern may contain colons.
    fn pattern_after_lineno(line: &str) -> Option<&str> {
        if line.starts_with("::") {
            return None;
        }
        let meta = line.split('\t').next().unwrap_or(line);
        let bytes = meta.as_bytes();
        let mut index = 0;
        while index < bytes.len() {
            if bytes[index] == b':' {
                let start = index + 1;
                let mut cursor = start;
                while cursor < bytes.len() && bytes[cursor].is_ascii_digit() {
                    cursor += 1;
                }
                if cursor > start && cursor < bytes.len() && bytes[cursor] == b':' {
                    return Some(&meta[cursor + 1..]);
                }
            }
            index += 1;
        }
        None
    }

    #[test]
    fn git_check_ignore_agrees_when_git_is_present() {
        if !git_on_path() {
            eprintln!("git_check_ignore_agrees_when_git_is_present: git is not on PATH; skipping");
            return;
        }
        for case in &cases() {
            let tmp = tempfile::TempDir::new().expect("tmp");
            write_repo(tmp.path(), case);
            materialize(tmp.path(), &case.rows);
            let rules = rules_for(tmp.path());
            let git = git_ignored(tmp.path(), &case.rows);
            for (row, git_ignored) in case.rows.iter().zip(git) {
                let ours = rules.is_ignored(row.path, row.is_dir);
                assert_eq!(
                    ours, git_ignored,
                    "git mismatch {} {} dir {}",
                    case.name, row.path, row.is_dir
                );
                assert_eq!(ours, row.ignored, "table drift {}", case.name);
            }
        }
    }

    struct Rng(u64);

    impl Rng {
        fn next(&mut self) -> u64 {
            self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1);
            self.0
        }

        fn below(&mut self, count: usize) -> usize {
            (self.next() >> 33) as usize % count
        }
    }

    #[test]
    fn fixed_seed_fuzz_matches_git_check_ignore() {
        if !git_on_path() {
            eprintln!("fixed_seed_fuzz_matches_git_check_ignore: git is not on PATH; skipping");
            return;
        }
        let mut rng = Rng(0x5035_0A10_2026);
        let words = ["a", "b", "c", "d", "file", "x", "secret", "keep"];
        let pieces = [
            "*.log",
            "foo",
            "*",
            "a*",
            "a?",
            "[abc]",
            "**/secret",
            "docs/**",
            "a/**/b",
            "/root",
            "mid/file",
            "dir/",
            "!keep",
            "!*/",
            "\\#hash",
            "name\\ ",
            "foo*",
            "bar/**",
            "[:digit:]",
        ];
        for index in 0..50 {
            let tmp = tempfile::TempDir::new().expect("tmp");
            let mut lines = String::new();
            let line_count = 1 + rng.below(5);
            for _ in 0..line_count {
                if rng.below(7) == 0 {
                    lines.push_str("# comment\n");
                    continue;
                }
                if rng.below(5) == 0 {
                    lines.push('!');
                }
                lines.push_str(pieces[rng.below(pieces.len())]);
                if rng.below(6) == 0 {
                    lines.push_str("   ");
                }
                lines.push('\n');
            }
            let nested = rng.below(2) == 0;
            let mut files: Vec<(String, Vec<u8>)> =
                vec![(".gitignore".to_string(), lines.into_bytes())];
            if nested {
                let mut nested_rules = String::new();
                nested_rules.push_str(pieces[rng.below(pieces.len())]);
                nested_rules.push('\n');
                if rng.below(2) == 0 {
                    nested_rules.push('!');
                    nested_rules.push_str(pieces[rng.below(pieces.len())]);
                    nested_rules.push('\n');
                }
                files.push(("nest/.gitignore".to_string(), nested_rules.into_bytes()));
            }
            let mut leaves = Vec::new();
            let leaf_count = 4 + rng.below(5);
            for _ in 0..leaf_count {
                let depth = 1 + rng.below(3);
                let mut parts = Vec::new();
                for _ in 0..depth {
                    parts.push(words[rng.below(words.len())]);
                }
                if nested && rng.below(2) == 0 {
                    parts.insert(0, "nest");
                }
                leaves.push(parts.join("/"));
            }
            leaves.sort();
            leaves.dedup();
            let snapshot = leaves.clone();
            leaves.retain(|leaf| {
                !snapshot.iter().any(|other| {
                    other.len() > leaf.len()
                        && other.starts_with(leaf.as_str())
                        && other.as_bytes().get(leaf.len()) == Some(&b'/')
                })
            });
            let mut rows = Vec::new();
            for leaf in &leaves {
                let mut acc = String::new();
                let parts: Vec<&str> = leaf.split('/').collect();
                for (part_index, part) in parts.iter().enumerate() {
                    if !acc.is_empty() {
                        acc.push('/');
                    }
                    acc.push_str(part);
                    let is_dir = part_index + 1 != parts.len();
                    if rows.iter().any(|(path, _)| path == &acc) {
                        continue;
                    }
                    rows.push((acc.clone(), is_dir));
                }
            }
            let case_files: Vec<(&str, &[u8])> = files
                .iter()
                .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
                .collect();
            let owned_rows: Vec<Row> = rows
                .iter()
                .map(|(path, is_dir)| Row {
                    ignored: false,
                    is_dir: *is_dir,
                    path: path.as_str(),
                })
                .collect();
            // write_repo wants 'static. Write this fuzz repo directly.
            {
                let mut opts = git2::RepositoryInitOptions::new();
                opts.external_template(false);
                opts.initial_head("main");
                let repo = git2::Repository::init_opts(tmp.path(), &opts).expect("init");
                let excludes = tmp.path().join("excludes-file");
                std::fs::write(&excludes, b"").expect("excludes");
                let mut config = repo.config().expect("config");
                config
                    .set_str("core.excludesFile", excludes.to_str().expect("path"))
                    .expect("excludes");
                config.set_bool("core.ignorecase", false).expect("case");
                drop(config);
                drop(repo);
                for (name, bytes) in &case_files {
                    let path = tmp.path().join(name);
                    if let Some(parent) = path.parent() {
                        std::fs::create_dir_all(parent).expect("parent");
                    }
                    std::fs::write(path, bytes).expect("rules");
                }
            }
            materialize(tmp.path(), &owned_rows);
            let rules = rules_for(tmp.path());
            let git = git_ignored(tmp.path(), &owned_rows);
            for (row, git_ignored) in owned_rows.iter().zip(git) {
                let ours = rules.is_ignored(row.path, row.is_dir);
                assert_eq!(
                    ours,
                    git_ignored,
                    "fuzz {index} path {} dir {} rules {:?}",
                    row.path,
                    row.is_dir,
                    files
                        .iter()
                        .map(|(name, bytes)| {
                            (name.clone(), String::from_utf8_lossy(bytes).into_owned())
                        })
                        .collect::<Vec<_>>()
                );
            }
        }
    }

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

    fn commit_all(repo: &git2::Repository, rels: &[&str]) {
        let mut index = repo.index().expect("index");
        for rel in rels {
            index.add_path(Path::new(rel)).expect(rel);
        }
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Tester", "tester@example.com").expect("sig");
        repo.commit(Some("HEAD"), &sig, &sig, "track", &tree, &[])
            .expect("commit");
    }

    /// Runs git-less. PATH is an empty temp directory on the Command.
    /// The process environment is left alone: there is no set_var.
    #[test]
    fn runs_gitless_with_empty_path_on_the_command() {
        let empty = tempfile::tempdir().expect("empty PATH");
        let probed = std::process::Command::new("git")
            .env("PATH", empty.path())
            .arg("--version")
            .output();
        assert!(
            probed.is_err(),
            "git stays off when PATH is an empty temp directory on the Command"
        );
    }

    #[test]
    fn ignore_set_keeps_tracked_folders_and_git_mgr() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let excludes = tmp.path().join("global-ignore");
        std::fs::write(&excludes, "*.log\n").expect("global");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", excludes.to_str().expect("path"))
            .expect("excludes");
        std::fs::write(
            work.join(".gitignore"),
            "build/\n.hidden/\n.git-mgr/\n*.svg\n",
        )
        .expect("gitignore");
        std::fs::create_dir_all(work.join("build")).expect("build");
        std::fs::write(work.join("build").join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join("build").join("out"), "out\n").expect("out");
        std::fs::create_dir_all(work.join(".hidden")).expect("hidden");
        std::fs::write(work.join(".hidden").join("keep.txt"), "keep\n").expect("dot keep");
        std::fs::write(work.join(".hidden").join("out"), "out\n").expect("dot out");
        std::fs::write(work.join("notes.log"), "notes\n").expect("notes");
        std::fs::write(work.join("other.log"), "other\n").expect("other");
        std::fs::write(work.join("pic.svg"), "<svg/>\n").expect("svg");
        std::fs::create_dir_all(work.join(".git-mgr").join("data")).expect("mgr");
        std::fs::write(
            work.join(".git-mgr").join("data").join("icon.svg"),
            "<svg/>\n",
        )
        .expect("icon");
        commit_all(&repo, &["build/keep.txt", ".hidden/keep.txt", "notes.log"]);
        let first = IgnoreSet::from_repo(&repo);
        assert!(!first.is_dimmed("build", true));
        assert!(!first.is_dimmed("build/keep.txt", false));
        assert!(first.is_dimmed("build/out", false));
        assert!(!first.is_dimmed(".hidden", true));
        assert!(!first.is_dimmed(".hidden/keep.txt", false));
        assert!(first.is_dimmed(".hidden/out", false));
        assert!(!first.is_dimmed(".git-mgr", true));
        assert!(!first.is_dimmed(".git-mgr/data", true));
        assert!(!first.is_dimmed(".git-mgr/data/icon.svg", false));
        assert!(first.is_dimmed("pic.svg", false));
        assert!(!first.is_dimmed("notes.log", false));
        assert!(first.is_dimmed("other.log", false));
        assert!(first.is_dimmed("build/out", false), "memo keeps the dim");

        std::fs::write(work.join(".gitignore"), "# none\n").expect("clear rules");
        std::fs::write(&excludes, "# none\n").expect("clear global");
        let second = IgnoreSet::from_repo(&repo);
        assert!(second.gen > first.gen);
        assert!(!second.is_dimmed("build/out", false));
        assert!(!second.is_dimmed("other.log", false));
        assert!(!second.is_dimmed("pic.svg", false));
        assert!(!second.is_dimmed(".git-mgr/data/icon.svg", false));
    }

    #[test]
    fn note_source_drops_one_gitignore_or_every_shared_rule() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let excludes = tmp.path().join("global-ignore");
        std::fs::write(&excludes, "from-global\n").expect("global");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", excludes.to_str().expect("path"))
            .expect("excludes");
        std::fs::create_dir_all(repo.path().join("info")).expect("info");
        std::fs::write(repo.path().join("info").join("exclude"), "from-info\n").expect("info");
        std::fs::write(work.join(".gitignore"), "from-root\n").expect("root");
        std::fs::create_dir(work.join("nested")).expect("nested");
        std::fs::write(work.join("nested").join(".gitignore"), "from-nest\n").expect("nest");
        let set = IgnoreSet::from_repo(&repo);
        assert!(set.is_dimmed("from-global", false));
        assert!(set.is_dimmed("from-info", false));
        assert!(set.is_dimmed("from-root", false));
        assert!(set.is_dimmed("nested/from-nest", false));

        std::fs::write(work.join("nested").join(".gitignore"), "# none\n").expect("clear nest");
        set.note_source(&repo, IgnoreSource::Gitignore("nested".to_string()), None);
        assert!(!set.is_dimmed("nested/from-nest", false));
        assert!(set.is_dimmed("from-root", false));
        assert!(set.is_dimmed("from-global", false));

        std::fs::write(&excludes, "# none\n").expect("clear global");
        std::fs::write(repo.path().join("info").join("exclude"), "# none\n").expect("clear info");
        repo.config()
            .expect("config")
            .set_bool("core.ignorecase", true)
            .expect("case");
        set.note_source(&repo, IgnoreSource::AllRules, None);
        assert!(!set.is_dimmed("from-global", false));
        assert!(!set.is_dimmed("from-info", false));
        assert!(set.is_dimmed("from-root", false));
        std::fs::write(work.join(".gitignore"), "From-Root\n").expect("case pattern");
        set.note_source(&repo, IgnoreSource::Gitignore(String::new()), None);
        assert!(set.is_dimmed("from-root", false));

        std::fs::create_dir(work.join("logs")).expect("logs");
        std::fs::write(work.join("logs").join("keep.txt"), "keep\n").expect("keep");
        std::fs::write(work.join(".gitignore"), "logs/\n").expect("logs rule");
        set.note_source(&repo, IgnoreSource::Gitignore(String::new()), None);
        assert!(set.is_dimmed("logs", true));
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("logs/keep.txt")).expect("stage");
        index.write().expect("index");
        set.note_source(&repo, IgnoreSource::Index, None);
        assert!(!set.is_dimmed("logs", true));
        assert!(!set.is_dimmed("logs/keep.txt", false));
    }

    fn write_excludes_config(path: &Path, excludes: &Path) {
        let text = format!("[core]\n\texcludesFile = {}\n", excludes.display());
        std::fs::write(path, text).expect("gitconfig");
    }

    fn owned_env(pairs: &[(&str, &std::ffi::OsStr)]) -> Vec<(String, std::ffi::OsString)> {
        pairs
            .iter()
            .map(|(key, value)| ((*key).to_string(), (*value).to_os_string()))
            .collect()
    }

    /// Runs git-less. PATH is an empty temp directory on the Command.
    /// The process environment is left alone: there is no set_var.
    #[test]
    fn missing_git_keeps_only_the_libgit2_excludes_file() {
        let tmp = tempfile::tempdir().expect("temp");
        let empty = tempfile::tempdir().expect("empty PATH");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let local = tmp.path().join("local-excludes");
        std::fs::write(&local, "from-libgit2\n").expect("local");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", local.to_str().expect("path"))
            .expect("excludes");
        let found = read_git_excludes(
            &work,
            &owned_env(&[("PATH", empty.path().as_os_str())]),
            std::ffi::OsStr::new("git"),
        );
        assert!(found.is_none());
        let rules = IgnoreRules::from_parts(&repo, found.as_deref());
        assert!(rules.is_ignored("from-libgit2", false));
        assert!(!rules.is_ignored("from-git-only", false));
    }

    #[test]
    fn git_global_config_adds_a_different_excludes_file() {
        if !git_on_path() {
            eprintln!(
                "git_global_config_adds_a_different_excludes_file: git is not on PATH; skipping"
            );
            return;
        }
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let extra = tmp.path().join("git-excludes");
        std::fs::write(&extra, "from-git-global\n").expect("extra");
        let cfg = tmp.path().join("global.gitconfig");
        write_excludes_config(&cfg, &extra);
        let devnull = std::ffi::OsStr::new("/dev/null");
        let found = read_git_excludes(
            &work,
            &owned_env(&[
                ("GIT_CONFIG_GLOBAL", cfg.as_os_str()),
                ("GIT_CONFIG_SYSTEM", devnull),
            ]),
            std::ffi::OsStr::new("git"),
        );
        let rules = IgnoreRules::from_parts(&repo, found.as_deref());
        assert!(rules.is_ignored("from-git-global", false));
        assert!(!rules.is_ignored("not-listed", false));
    }

    #[test]
    fn git_system_config_adds_a_different_excludes_file() {
        if !git_on_path() {
            eprintln!(
                "git_system_config_adds_a_different_excludes_file: git is not on PATH; skipping"
            );
            return;
        }
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let extra = tmp.path().join("system-excludes");
        std::fs::write(&extra, "from-git-system\n").expect("extra");
        let cfg = tmp.path().join("system.gitconfig");
        write_excludes_config(&cfg, &extra);
        let devnull = std::ffi::OsStr::new("/dev/null");
        let found = read_git_excludes(
            &work,
            &owned_env(&[
                ("GIT_CONFIG_SYSTEM", cfg.as_os_str()),
                ("GIT_CONFIG_GLOBAL", devnull),
            ]),
            std::ffi::OsStr::new("git"),
        );
        let rules = IgnoreRules::from_parts(&repo, found.as_deref());
        assert!(rules.is_ignored("from-git-system", false));
        assert!(!rules.is_ignored("not-listed", false));
    }

    #[test]
    fn git_excludes_file_stays_extra_when_it_differs() {
        if !git_on_path() {
            eprintln!(
                "git_excludes_file_stays_extra_when_it_differs: git is not on PATH; skipping"
            );
            return;
        }
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let local = tmp.path().join("local-excludes");
        std::fs::write(&local, "only-lib\nshared\n").expect("local");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", local.to_str().expect("path"))
            .expect("excludes");
        let extra = tmp.path().join("git-excludes");
        std::fs::write(&extra, "!shared\nonly-git\n").expect("extra");
        let found = read_git_excludes(
            &work,
            &owned_env(&[
                ("GIT_CONFIG_COUNT", std::ffi::OsStr::new("1")),
                (
                    "GIT_CONFIG_KEY_0",
                    std::ffi::OsStr::new("core.excludesFile"),
                ),
                ("GIT_CONFIG_VALUE_0", extra.as_os_str()),
            ]),
            std::ffi::OsStr::new("git"),
        );
        let rules = IgnoreRules::from_parts(&repo, found.as_deref());
        assert!(rules.is_ignored("only-lib", false));
        assert!(rules.is_ignored("only-git", false));
        assert!(!rules.is_ignored("shared", false));
    }

    #[test]
    fn same_excludes_path_is_deduped() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let repo = open_repo(&work);
        let local = tmp.path().join("local-excludes");
        std::fs::write(&local, "once\n").expect("local");
        repo.config()
            .expect("config")
            .set_str("core.excludesFile", local.to_str().expect("path"))
            .expect("excludes");
        let same = global_excludes_files(&repo, Some(local.as_path()));
        assert_eq!(same.len(), 1);
        let rules = IgnoreRules::from_parts(&repo, Some(local.as_path()));
        assert!(rules.is_ignored("once", false));
        let other = tmp.path().join("other-excludes");
        std::fs::write(&other, "other\n").expect("other");
        let both = global_excludes_files(&repo, Some(other.as_path()));
        assert_eq!(both.len(), 2);
        let rules = IgnoreRules::from_parts(&repo, Some(other.as_path()));
        assert!(rules.is_ignored("once", false));
        assert!(rules.is_ignored("other", false));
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

    fn fake_git_nonzero_adds_no_excludes_file_with(name: &str, script: &str) {
        let tmp = tempfile::tempdir().expect("temp");
        let bin = tmp.path().join("bin");
        std::fs::create_dir(&bin).expect("bin");
        write_fake_git(&bin, name, script);
        let work = tmp.path().join("repo");
        std::fs::create_dir(&work).expect("repo");
        let program = bin.join(name);
        let found = read_git_excludes(
            &work,
            &owned_env(&[("PATH", bin.as_os_str())]),
            program.as_os_str(),
        );
        assert!(found.is_none());
    }

    #[test]
    #[cfg(unix)]
    fn fake_git_nonzero_adds_no_excludes_file() {
        fake_git_nonzero_adds_no_excludes_file_with("git", "#!/bin/sh\nexit 1\n");
    }

    #[test]
    #[cfg(windows)]
    fn fake_git_nonzero_adds_no_excludes_file() {
        fake_git_nonzero_adds_no_excludes_file_with("git.cmd", "@echo off\r\nexit /b 1\r\n");
    }

    #[test]
    fn stale_excludes_answer_is_dropped() {
        let answer = GitExcludesAnswer {
            repo: PathBuf::from("/repo-a"),
            gen: 1,
            path: Some(PathBuf::from("/extra")),
        };
        assert!(excludes_answer_current(Path::new("/repo-a"), 1, &answer));
        assert!(!excludes_answer_current(Path::new("/repo-b"), 1, &answer));
        assert!(!excludes_answer_current(Path::new("/repo-a"), 2, &answer));
    }

    #[test]
    fn main_thread_paths_do_not_call_git_config_excludes_file() {
        let ignore = include_str!("ignore.rs");
        let prod = ignore.split("mod tests").next().unwrap_or(ignore);
        assert!(
            !prod.contains("git_config_excludes_file"),
            "the blocking lookup must stay gone"
        );
        assert!(!prod.contains("recv_timeout"));
        let env_call = concat!("set_", "var(");
        assert!(!prod.contains(env_call));
        let def = prod.find("fn read_git_excludes").expect("worker helper");
        let before = &prod[..def];
        assert_eq!(
            before.matches("read_git_excludes(").count(),
            1,
            "only the worker calls read_git_excludes"
        );
        assert!(
            !prod[def + "fn read_git_excludes".len()..].contains("read_git_excludes("),
            "read_git_excludes must not call itself"
        );
        assert!(prod.contains("creation_flags(0x0800_0000)"));
        let watch = include_str!("../app/window/repo_watch.rs");
        assert!(!watch.contains("read_git_excludes"));
        assert!(!watch.contains("git_config_excludes_file"));
        assert!(!watch.contains("recv_timeout"));
        let files = include_str!("../app/window/files_tree.rs");
        assert!(!files.contains("read_git_excludes"));
        assert!(!files.contains("git_config_excludes_file"));
        let start = watch.find("fn opened_git_dir").expect("opened_git_dir");
        let rest = &watch[start..];
        let end = rest.find("\nfn ").expect("next fn");
        let body = &rest[..end];
        assert!(!body.contains("open_repository"));
        assert!(body.contains("git_dirs"));
    }
}
