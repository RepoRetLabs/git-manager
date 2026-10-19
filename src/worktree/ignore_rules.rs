//! Gitignore matching for one worktree.
//!
//! Patterns follow Git. A `#` line is a comment. Trailing spaces are
//! stripped unless written as `\ `. A leading `\#` or `\!` is literal.
//! `!` negates. A trailing `/` matches directories only. A `/` at the
//! start or in the middle anchors the pattern. `*` and `?` do not cross
//! `/`. `**` follows Git's forms. Bracket expressions match one byte.
//!
//! App rules are checked first and stop on a match, the same order as
//! libgit2's internal rules. After that, the last match wins. Sources, from
//! lowest precedence to highest, are `core.excludesFile` (or the XDG
//! `git/ignore` file), then a different excludes file already cached from
//! `git config`, then `info/exclude`, then `.gitignore` from the worktree
//! root down to the deepest directory.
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

use super::excludes::GlobalIgnoreFile;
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
    /// A rule from Preferences. `line` is 1-based in that list.
    App { line: u32 },
}

impl IgnoreMatchSource {
    /// Short label for a row. Global rules stay the word `global`.
    #[must_use]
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
            Self::App { .. } => "app rule".to_string(),
        }
    }

    /// Where this rule applies. A committed `.gitignore` is shared.
    #[must_use]
    pub(crate) fn scope(&self) -> IgnoreScope {
        match self {
            Self::Gitignore { .. } => IgnoreScope::Shared,
            Self::InfoExclude { .. } => IgnoreScope::Repo,
            Self::Global => IgnoreScope::Machine,
            Self::App { .. } => IgnoreScope::App,
        }
    }
}

/// Who a deciding rule covers. Matching does not use this.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IgnoreScope {
    /// A committed `.gitignore`.
    Shared,
    /// This repository's `info/exclude`.
    Repo,
    /// The global excludes file, for every repository on this machine.
    Machine,
    /// A Preferences rule, for every repository in this app.
    App,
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
    /// Preferences rules. Checked before every gitignore source.
    app: RefCell<Vec<Pat>>,
    cache: RefCell<HashMap<String, Vec<Pat>>>,
}

impl IgnoreRules {
    /// Load global and `info/exclude` rules. `.gitignore` files load on use.
    /// A bare repository ignores nothing.
    #[must_use]
    pub(crate) fn from_repo(repo: &git2::Repository) -> Self {
        Self::from_parts(repo, None)
    }

    /// Same as [`Self::from_repo`], plus a cached `git config` excludes file.
    ///
    /// `git_excludes` is the sealed file a worker already stored. This does not
    /// spawn git. There is no `set_var`.
    #[must_use]
    pub(crate) fn from_parts(
        repo: &git2::Repository,
        git_excludes: Option<&GlobalIgnoreFile>,
    ) -> Self {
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
            app: RefCell::new(app_patterns(&super::app_ignore::snapshot())),
            cache: RefCell::new(HashMap::new()),
        }
    }

    /// [`Self::from_parts`] with an explicit app list instead of the snapshot.
    #[cfg(test)]
    #[must_use]
    pub(crate) fn from_parts_with_app(
        repo: &git2::Repository,
        git_excludes: Option<&GlobalIgnoreFile>,
        app_rules: &[String],
    ) -> Self {
        let rules = Self::from_parts(repo, git_excludes);
        *rules.app.borrow_mut() = app_patterns(app_rules);
        rules
    }

    fn empty() -> Self {
        Self {
            usable: false,
            workdir: PathBuf::new(),
            ignore_case: Cell::new(false),
            global: RefCell::new(Vec::new()),
            info: RefCell::new(Vec::new()),
            app: RefCell::new(Vec::new()),
            cache: RefCell::new(HashMap::new()),
        }
    }

    /// Whether `core.ignorecase` is set. ASCII letters only, same as matching.
    #[must_use]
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
        let ignore_case = self.ignore_case.get();
        let app = self.app.borrow();
        if let Some(hit) = first_hit(&app, path, is_dir, ignore_case) {
            return Some(IgnoreMatch {
                ignored: hit.ignored,
                source: IgnoreMatchSource::App { line: hit.line },
            });
        }
        drop(app);
        let dirs = chain(deepest);
        for dir in &dirs {
            self.ensure(dir);
        }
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
        self.app.borrow_mut().clear();
        self.cache.borrow_mut().clear();
    }

    /// Read `core.ignorecase`, the global excludes file, and `info/exclude` again.
    ///
    /// `git_excludes` is the cached file. This does not spawn git.
    fn reload_shared(&self, repo: &git2::Repository, git_excludes: Option<&GlobalIgnoreFile>) {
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
        *self.app.borrow_mut() = app_patterns(&super::app_ignore::snapshot());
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

    /// Index plus config, with a cached git excludes file. This does not spawn git.
    #[must_use]
    pub(crate) fn from_repo_with(
        repo: &git2::Repository,
        git_excludes: Option<&GlobalIgnoreFile>,
    ) -> Self {
        let (tracked, tracked_dirs) = index_paths(repo);
        Self {
            #[cfg(test)]
            gen: next_gen(),
            tracked: RefCell::new(tracked),
            tracked_dirs: RefCell::new(tracked_dirs),
            rules: match git_excludes {
                Some(file) => IgnoreRules::from_parts(repo, Some(file)),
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
        git_excludes: Option<&GlobalIgnoreFile>,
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

fn first_hit(pats: &[Pat], path: &str, is_dir: bool, ignore_case: bool) -> Option<PatHit> {
    let bytes = path.as_bytes();
    for pat in pats {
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

fn app_patterns(rules: &[String]) -> Vec<Pat> {
    if rules.is_empty() {
        return Vec::new();
    }
    parse_patterns(rules.join("\n").as_bytes(), "")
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
///
/// Global excludes files are not classified here. [`ExcludesWatch`] owns that check.
#[must_use]
pub(crate) fn classify_ignore_source(
    workdir: &Path,
    git_dir: &Path,
    common_dir: &Path,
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
    None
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

/// libgit2's excludes patterns, then the cached git file when that path differs.
///
/// This does not spawn git.
fn global_patterns(repo: &git2::Repository, git_excludes: Option<&GlobalIgnoreFile>) -> Vec<Pat> {
    let configured = super::excludes::global_excludes_path(repo);
    let mut patterns = configured
        .as_ref()
        .map(|file| parse_patterns(&file.read_rules(), ""))
        .unwrap_or_default();
    let Some(git_file) = git_excludes else {
        return patterns;
    };
    let same = configured
        .as_ref()
        .is_some_and(|file| file.same_file(git_file));
    if !same {
        patterns.extend(parse_patterns(&git_file.read_rules(), ""));
    }
    patterns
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
#[path = "ignore_rules_tests.rs"]
mod tests;
