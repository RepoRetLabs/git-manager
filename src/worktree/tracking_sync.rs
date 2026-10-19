//! Which tracked paths an ignore rule now covers, and which untracked
//! paths no rule covers.
//!
//! The plan is a diff only. It does not write the index or edit a
//! `.gitignore`. Matching is [`super::ignore::IgnoreRules`]: the last
//! match wins, a directory-only pattern does not match a file, and an
//! excluded directory stays excluded underneath.
//!
//! `.git-mgr` and gitlinks are never candidates. A symlink is one file
//! and is not followed. When `core.ignorecase` is set, index and worktree
//! paths that differ only by ASCII case are the same path. Each row names
//! the deciding rule. An attributes pattern that sets `filter=lfs` is
//! marked on the row.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use super::ignore::{IgnoreMatch, IgnoreRules};
use super::mgr;

const GITLINK_MODE: u32 = 0o160000;

/// Paths whose tracking would change, plus paths the plan refuses.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Tracked files a rule now ignores. The worktree file would stay.
    pub(crate) untrack: Vec<SyncPath>,
    /// Untracked paths that no rule ignores.
    pub(crate) add: Vec<SyncPath>,
    /// Gitlinks and `.git-mgr` paths. They are not in the other lists.
    pub(crate) skipped: Vec<SkippedPath>,
}

/// One path the plan would untrack or add.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SyncPath {
    /// Worktree-relative path with `/` separators.
    pub(crate) rel: String,
    /// Deciding pattern, if one matched. A negation has `ignored == false`.
    pub(crate) source: Option<IgnoreMatch>,
    /// True when a git attributes rule sets `filter=lfs` for this path.
    pub(crate) lfs: bool,
}

/// A path that is never a tracking candidate.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SkippedPath {
    pub(crate) rel: String,
    pub(crate) reason: SkipReason,
}

/// Why a path was left out of both lists.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SkipReason {
    /// Under `.git-mgr`.
    GitMgr,
    /// Index gitlink (`mode` 160000). Files inside it are not listed.
    Gitlink,
}

struct Seen {
    rel: String,
    is_dir: bool,
}

struct IndexSnap {
    files: Vec<String>,
    gitlinks: HashSet<String>,
}

struct LfsRule {
    base: String,
    pattern: String,
    rank: u32,
    line: u32,
    on: bool,
}

struct LfsSet {
    rules: Vec<LfsRule>,
}

impl LfsSet {
    fn matches(&self, rel: &str) -> bool {
        let mut best: Option<(u32, u32, bool)> = None;
        for rule in &self.rules {
            let Some(from_base) = strip_base(&rule.base, rel) else {
                continue;
            };
            if !attr_matches(&rule.pattern, from_base) {
                continue;
            }
            let replace = best.is_none_or(|(rank, line, _)| (rule.rank, rule.line) >= (rank, line));
            if replace {
                best = Some((rule.rank, rule.line, rule.on));
            }
        }
        best.is_some_and(|(_, _, on)| on)
    }
}

/// Compare the index with `rules`.
///
/// A bare repository yields an empty plan. Untracked files inside an
/// excluded directory are omitted. An untracked nested repository is the
/// directory itself, not the files inside it.
#[must_use]
#[cfg(test)]
pub(crate) fn tracking_sync_plan(repo: &git2::Repository, rules: &IgnoreRules) -> Plan {
    tracking_sync_plan_cancel(repo, rules, &AtomicBool::new(false)).unwrap_or_default()
}

/// Same as [`tracking_sync_plan`], or `None` when `cancel` is set.
///
/// The flag is read between paths. A set flag drops the partial plan.
#[must_use]
pub(crate) fn tracking_sync_plan_cancel(
    repo: &git2::Repository,
    rules: &IgnoreRules,
    cancel: &AtomicBool,
) -> Option<Plan> {
    if cancel.load(Ordering::Relaxed) {
        return None;
    }
    let Some(workdir) = repo.workdir().map(Path::to_path_buf) else {
        return Some(Plan::default());
    };
    let index = read_index(repo);
    let lfs = collect_lfs(repo, &workdir, rules, &index.gitlinks, cancel)?;
    let ignore_case = rules.ignores_case();
    let mut tracked_keys = HashSet::new();
    let mut untrack = Vec::new();
    let mut skipped: HashMap<String, SkipReason> = HashMap::new();
    for link in &index.gitlinks {
        skipped.insert(link.clone(), SkipReason::Gitlink);
    }
    for path in &index.files {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if mgr::is_mgr_rel(Path::new(path)) {
            skipped.insert(path.clone(), SkipReason::GitMgr);
            continue;
        }
        tracked_keys.insert(fold_key(path, ignore_case));
        if let Some(hit) = rules.deciding_rule(path, false) {
            if hit.ignored {
                untrack.push(SyncPath {
                    lfs: lfs.matches(path),
                    rel: path.clone(),
                    source: Some(hit),
                });
            }
        }
    }
    let mut seen = Vec::new();
    if !walk_files(
        &workdir,
        "",
        &index.gitlinks,
        rules,
        cancel,
        &mut seen,
        &mut skipped,
    ) {
        return None;
    }
    let mut add = Vec::new();
    for item in seen {
        if cancel.load(Ordering::Relaxed) {
            return None;
        }
        if mgr::is_mgr_rel(Path::new(&item.rel)) {
            continue;
        }
        if index.gitlinks.contains(&item.rel) {
            continue;
        }
        if tracked_keys.contains(&fold_key(&item.rel, ignore_case)) {
            continue;
        }
        let hit = rules.deciding_rule(&item.rel, item.is_dir);
        if hit.as_ref().is_some_and(|row| row.ignored) {
            continue;
        }
        add.push(SyncPath {
            lfs: lfs.matches(&item.rel),
            rel: item.rel,
            source: hit,
        });
    }
    untrack.sort_by(|left, right| left.rel.cmp(&right.rel));
    add.sort_by(|left, right| left.rel.cmp(&right.rel));
    let mut skipped: Vec<SkippedPath> = skipped
        .into_iter()
        .map(|(rel, reason)| SkippedPath { rel, reason })
        .collect();
    skipped.sort_by(|left, right| left.rel.cmp(&right.rel));
    Some(Plan {
        untrack,
        add,
        skipped,
    })
}

fn read_index(repo: &git2::Repository) -> IndexSnap {
    let mut files = Vec::new();
    let mut gitlinks = HashSet::new();
    let mut seen = HashSet::new();
    let Ok(index) = repo.index() else {
        return IndexSnap { files, gitlinks };
    };
    for entry in index.iter() {
        let Ok(path) = std::str::from_utf8(&entry.path) else {
            continue;
        };
        if path.is_empty() || !seen.insert(path.to_string()) {
            continue;
        }
        if entry.mode & 0o170000 == GITLINK_MODE {
            gitlinks.insert(path.to_string());
        } else {
            files.push(path.to_string());
        }
    }
    IndexSnap { files, gitlinks }
}

fn walk_files(
    workdir: &Path,
    rel: &str,
    gitlinks: &HashSet<String>,
    rules: &IgnoreRules,
    cancel: &AtomicBool,
    out: &mut Vec<Seen>,
    skipped: &mut HashMap<String, SkipReason>,
) -> bool {
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    let abs = abs_rel(workdir, rel);
    let Ok(entries) = std::fs::read_dir(&abs) else {
        return true;
    };
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name == ".git" {
            continue;
        }
        let child = join_rel(rel, name);
        if mgr::is_mgr_rel(Path::new(&child)) {
            record_mgr(&entry.path(), &child, skipped);
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        let kind = meta.file_type();
        if kind.is_symlink() {
            out.push(Seen {
                rel: child,
                is_dir: false,
            });
            continue;
        }
        if kind.is_dir() {
            if gitlinks.contains(&child) || nested_git(&entry.path()) {
                if nested_git(&entry.path()) && !gitlinks.contains(&child) {
                    out.push(Seen {
                        rel: child,
                        is_dir: true,
                    });
                }
                continue;
            }
            // An ignored directory is not listed. That includes `target`
            // and `node_modules` when a rule already covers them.
            if rules.is_ignored(&child, true) {
                continue;
            }
            if !walk_files(workdir, &child, gitlinks, rules, cancel, out, skipped) {
                return false;
            }
            continue;
        }
        if kind.is_file() {
            out.push(Seen {
                rel: child,
                is_dir: false,
            });
        }
    }
    true
}

fn record_mgr(abs: &Path, rel: &str, skipped: &mut HashMap<String, SkipReason>) {
    let Ok(meta) = std::fs::symlink_metadata(abs) else {
        return;
    };
    let kind = meta.file_type();
    if kind.is_symlink() || !kind.is_dir() {
        skipped.insert(rel.to_string(), SkipReason::GitMgr);
        return;
    }
    let Ok(entries) = std::fs::read_dir(abs) else {
        return;
    };
    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name == ".git" {
            continue;
        }
        record_mgr(&entry.path(), &join_rel(rel, name), skipped);
    }
}

fn nested_git(dir: &Path) -> bool {
    std::fs::symlink_metadata(dir.join(".git")).is_ok()
}

fn collect_lfs(
    repo: &git2::Repository,
    workdir: &Path,
    rules: &IgnoreRules,
    gitlinks: &HashSet<String>,
    cancel: &AtomicBool,
) -> Option<LfsSet> {
    let mut found = Vec::new();
    read_attr_file(
        &repo.commondir().join("info").join("attributes"),
        "",
        u32::MAX,
        &mut found,
    );
    if !walk_attrs(workdir, "", rules, gitlinks, cancel, &mut found) {
        return None;
    }
    Some(LfsSet { rules: found })
}

fn walk_attrs(
    dir: &Path,
    rel: &str,
    rules: &IgnoreRules,
    gitlinks: &HashSet<String>,
    cancel: &AtomicBool,
    found: &mut Vec<LfsRule>,
) -> bool {
    if cancel.load(Ordering::Relaxed) {
        return false;
    }
    read_attr_file(&dir.join(".gitattributes"), rel, dir_rank(rel), found);
    if !rel.is_empty() && rules.is_ignored(rel, true) {
        return true;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return true;
    };
    for entry in entries.flatten() {
        if cancel.load(Ordering::Relaxed) {
            return false;
        }
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if name == ".git" || name == ".gitattributes" {
            continue;
        }
        let child = join_rel(rel, name);
        if mgr::is_mgr_rel(Path::new(&child)) || gitlinks.contains(&child) {
            continue;
        }
        let Ok(meta) = std::fs::symlink_metadata(entry.path()) else {
            continue;
        };
        if !meta.file_type().is_dir() || nested_git(&entry.path()) {
            continue;
        }
        if !walk_attrs(&entry.path(), &child, rules, gitlinks, cancel, found) {
            return false;
        }
    }
    true
}

fn dir_rank(rel: &str) -> u32 {
    if rel.is_empty() {
        1
    } else {
        u32::try_from(rel.bytes().filter(|byte| *byte == b'/').count())
            .unwrap_or(u32::MAX - 1)
            .saturating_add(2)
    }
}

fn read_attr_file(path: &Path, base: &str, rank: u32, found: &mut Vec<LfsRule>) {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return;
    };
    if !meta.file_type().is_file() {
        return;
    }
    let Ok(bytes) = std::fs::read(path) else {
        return;
    };
    let text = String::from_utf8_lossy(&bytes);
    let mut line_no = 0u32;
    for line in text.split('\n') {
        line_no = line_no.saturating_add(1);
        let Some((pattern, on)) = parse_attr_line(line) else {
            continue;
        };
        found.push(LfsRule {
            base: base.to_string(),
            pattern,
            rank,
            line: line_no,
            on,
        });
    }
}

fn parse_attr_line(line: &str) -> Option<(String, bool)> {
    let line = line.trim().trim_end_matches('\r');
    if line.is_empty() || line.starts_with('#') {
        return None;
    }
    let mut parts = line.split_whitespace();
    let pattern = parts.next()?.to_string();
    if pattern.starts_with('[') {
        return None;
    }
    let mut filter: Option<bool> = None;
    for token in parts {
        if let Some(value) = token.strip_prefix("filter=") {
            filter = Some(value == "lfs");
        } else if token == "-filter" || token == "!filter" {
            filter = Some(false);
        }
    }
    filter.map(|on| (pattern, on))
}

fn strip_base<'a>(base: &str, rel: &'a str) -> Option<&'a str> {
    if base.is_empty() {
        return Some(rel);
    }
    let rest = rel.strip_prefix(base)?;
    rest.strip_prefix('/').filter(|tail| !tail.is_empty())
}

fn attr_matches(pattern: &str, rel_from_base: &str) -> bool {
    let (anchored, pattern) = match pattern.strip_prefix('/') {
        Some(rest) => (true, rest),
        None => (false, pattern),
    };
    if pattern.contains('/') || anchored {
        let pats: Vec<&str> = pattern.split('/').filter(|part| !part.is_empty()).collect();
        let text: Vec<&str> = rel_from_base.split('/').collect();
        if pats.len() != text.len() {
            return false;
        }
        return pats
            .iter()
            .zip(text)
            .all(|(pat, part)| glob_match(pat, part));
    }
    let base = rel_from_base.rsplit('/').next().unwrap_or(rel_from_base);
    glob_match(pattern, base)
}

fn glob_match(pattern: &str, text: &str) -> bool {
    glob_rec(pattern.as_bytes(), text.as_bytes())
}

fn glob_rec(pattern: &[u8], text: &[u8]) -> bool {
    let mut pi = 0;
    let mut ti = 0;
    while pi < pattern.len() {
        if pattern[pi] == b'*' {
            pi += 1;
            if pi == pattern.len() {
                return true;
            }
            while ti <= text.len() {
                if glob_rec(&pattern[pi..], &text[ti..]) {
                    return true;
                }
                if ti == text.len() {
                    return false;
                }
                ti += 1;
            }
            return false;
        }
        if ti >= text.len() {
            return false;
        }
        if pattern[pi] != b'?' && pattern[pi] != text[ti] {
            return false;
        }
        pi += 1;
        ti += 1;
    }
    ti == text.len()
}

fn fold_key(path: &str, ignore_case: bool) -> String {
    if !ignore_case {
        return path.to_string();
    }
    path.chars()
        .map(|ch| {
            if ch.is_ascii_uppercase() {
                ch.to_ascii_lowercase()
            } else {
                ch
            }
        })
        .collect()
}

fn join_rel(parent: &str, name: &str) -> String {
    if parent.is_empty() {
        name.to_string()
    } else {
        format!("{parent}/{name}")
    }
}

fn abs_rel(workdir: &Path, rel: &str) -> PathBuf {
    if rel.is_empty() {
        workdir.to_path_buf()
    } else {
        workdir.join(rel)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn git_on_path() -> bool {
        std::process::Command::new("git")
            .arg("--version")
            .output()
            .is_ok_and(|out| out.status.success())
    }

    fn need_git(test: &str) -> bool {
        if git_on_path() {
            return true;
        }
        eprintln!("{test}: git is not on PATH; skipping");
        false
    }

    struct Fixture {
        dir: tempfile::TempDir,
        _excludes_dir: tempfile::TempDir,
        excludes: PathBuf,
    }

    impl Fixture {
        fn new() -> Self {
            let dir = tempfile::TempDir::new().expect("repo dir");
            let excludes_dir = tempfile::TempDir::new().expect("excludes dir");
            let excludes = excludes_dir.path().join("excludes");
            std::fs::write(&excludes, b"").expect("excludes");
            git(dir.path(), &["init", "-q", "-b", "main"]);
            git(dir.path(), &["config", "user.email", "t@t.local"]);
            git(dir.path(), &["config", "user.name", "t"]);
            git(dir.path(), &["config", "advice.addIgnoredFile", "false"]);
            git(dir.path(), &["config", "core.ignorecase", "false"]);
            git(dir.path(), &["config", "core.quotePath", "false"]);
            git(
                dir.path(),
                &["config", "core.excludesFile", &excl_arg(&excludes)],
            );
            let info = dir.path().join(".git").join("info");
            std::fs::create_dir_all(&info).expect("info");
            std::fs::write(info.join("exclude"), b"").expect("info exclude");
            Self {
                dir,
                _excludes_dir: excludes_dir,
                excludes,
            }
        }

        fn path(&self) -> &Path {
            self.dir.path()
        }

        fn write(&self, rel: &str, bytes: &[u8]) {
            let path = self.path().join(rel);
            if let Some(parent) = path.parent() {
                std::fs::create_dir_all(parent).expect("parent");
            }
            std::fs::write(path, bytes).expect(rel);
        }

        fn commit_all(&self) {
            git(self.path(), &["add", "-A"]);
            git(self.path(), &["commit", "-q", "-m", "init"]);
        }

        fn plan(&self) -> Plan {
            let repo = git2::Repository::open(self.path()).expect("open");
            let rules = IgnoreRules::from_repo(&repo);
            tracking_sync_plan(&repo, &rules)
        }
    }

    fn excl_arg(path: &Path) -> String {
        path.to_str().expect("excludes path").to_string()
    }

    fn git(dir: &Path, args: &[&str]) -> std::process::Output {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("spawn git");
        assert!(
            output.status.success(),
            "git {args:?} failed\n{}",
            String::from_utf8_lossy(&output.stderr)
        );
        output
    }

    fn git_stdout(dir: &Path, args: &[&str]) -> String {
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(args)
            .output()
            .expect("spawn git");
        String::from_utf8_lossy(&output.stdout).into_owned()
    }

    fn ls(dir: &Path, ignored_cached: bool) -> Vec<String> {
        let args: &[&str] = if ignored_cached {
            &["ls-files", "-c", "-i", "--exclude-standard"]
        } else {
            &["ls-files", "-o", "--exclude-standard"]
        };
        let mut paths: Vec<String> = git_stdout(dir, args)
            .lines()
            .map(|line| line.trim_end_matches('/').to_string())
            .filter(|line| !line.is_empty())
            .collect();
        paths.sort();
        paths
    }

    fn names(rows: &[SyncPath]) -> Vec<String> {
        rows.iter().map(|row| row.rel.clone()).collect()
    }

    fn label_of(row: &SyncPath) -> Option<String> {
        row.source.as_ref().map(|hit| hit.source.label())
    }

    fn rel_of_source(workdir: &Path, source: &str) -> String {
        let source = Path::new(source);
        let source = if source.is_absolute() {
            source.to_path_buf()
        } else {
            workdir.join(source)
        };
        let parent = source.parent().unwrap_or(&source);
        if let Ok(rel) = parent.strip_prefix(workdir) {
            return rel.to_string_lossy().replace('\\', "/");
        }
        let Ok(parent) = std::fs::canonicalize(parent) else {
            return String::new();
        };
        let Ok(root) = std::fs::canonicalize(workdir) else {
            return String::new();
        };
        parent
            .strip_prefix(root)
            .map(|rel| rel.to_string_lossy().replace('\\', "/"))
            .unwrap_or_default()
    }

    fn label_from_git(workdir: &Path, source: &str, line: &str) -> String {
        let slash = source.replace('\\', "/");
        if slash.contains("info/exclude") {
            return format!("info/exclude:{line}");
        }
        if Path::new(source).file_name().and_then(|name| name.to_str()) == Some(".gitignore") {
            let dir = rel_of_source(workdir, source);
            return if dir.is_empty() {
                format!(".gitignore:{line}")
            } else {
                format!("{dir}/.gitignore:{line}")
            };
        }
        "global".to_string()
    }

    /// `source:line:pattern` then a tab and the path. `::` is no match.
    fn check_ignore(dir: &Path, paths: &[&str]) -> HashMap<String, Option<String>> {
        let mut stdin = String::new();
        for path in paths {
            stdin.push_str(path);
            stdin.push('\n');
        }
        let output = std::process::Command::new("git")
            .arg("-C")
            .arg(dir)
            .args(["check-ignore", "-v", "-n", "--no-index", "--stdin"])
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
        let mut map = HashMap::new();
        for line in text.lines() {
            let Some((meta, path)) = line.split_once('\t') else {
                continue;
            };
            if meta == "::" {
                map.insert(path.to_string(), None);
                continue;
            }
            let Some((source, line_no)) = split_source_line(meta) else {
                panic!("bad check-ignore line {line}");
            };
            map.insert(path.to_string(), Some(label_from_git(dir, source, line_no)));
        }
        map
    }

    fn split_source_line(meta: &str) -> Option<(&str, &str)> {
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
                    return Some((&meta[..index], &meta[start..cursor]));
                }
            }
            index += 1;
        }
        None
    }

    fn assert_same_lists(plan: &Plan, dir: &Path) {
        assert_eq!(names(&plan.untrack), ls(dir, true), "untrack");
        assert_eq!(names(&plan.add), ls(dir, false), "add");
    }

    fn row<'a>(rows: &'a [SyncPath], rel: &str) -> &'a SyncPath {
        rows.iter().find(|row| row.rel == rel).unwrap_or_else(|| {
            panic!("missing {rel}");
        })
    }

    #[test]
    fn cancel_drops_the_plan() {
        if !need_git("cancel_drops_the_plan") {
            return;
        }
        let fix = Fixture::new();
        fix.write("a.txt", b"a\n");
        fix.commit_all();
        let repo = git2::Repository::open(fix.path()).expect("open");
        let rules = IgnoreRules::from_repo(&repo);
        let cancel = AtomicBool::new(true);
        assert!(tracking_sync_plan_cancel(&repo, &rules, &cancel).is_none());
        cancel.store(false, Ordering::Relaxed);
        let planned = tracking_sync_plan_cancel(&repo, &rules, &cancel).expect("plan");
        assert_eq!(planned, tracking_sync_plan(&repo, &rules));
    }

    #[test]
    fn info_exclude_beats_global_and_a_gitignore_negation_wins() {
        if !need_git("info_exclude_beats_global_and_a_gitignore_negation_wins") {
            return;
        }
        let repo = Fixture::new();
        repo.write("both.log", b"both\n");
        repo.write("kept.log", b"kept\n");
        repo.write("only-global.log", b"g\n");
        repo.commit_all();
        repo.write(".gitignore", b"!kept.log\n");
        std::fs::write(&repo.excludes, b"*.log\n").expect("global");
        std::fs::write(
            repo.path().join(".git").join("info").join("exclude"),
            b"both.log\n",
        )
        .expect("info");
        let plan = repo.plan();
        let both = row(&plan.untrack, "both.log");
        assert_eq!(label_of(both).as_deref(), Some("info/exclude:1"));
        assert!(both.source.as_ref().is_some_and(|hit| {
            hit.source.scope() == crate::worktree::ignore::IgnoreScope::Repo
        }));
        assert!(!names(&plan.untrack).contains(&"kept.log".to_string()));
        assert!(!names(&plan.add).contains(&"kept.log".to_string()));
        let global = row(&plan.untrack, "only-global.log");
        assert_eq!(label_of(global).as_deref(), Some("global"));
        assert!(!names(&plan.add).contains(&"only-global.log".to_string()));
    }

    #[test]
    fn negation_directory_parent_and_sources_match_git() {
        if !need_git("negation_directory_parent_and_sources_match_git") {
            return;
        }
        let repo = Fixture::new();
        repo.write("keep.toml", b"keep\n");
        repo.write("drop.toml", b"drop\n");
        repo.write("build/nested/a.txt", b"a\n");
        repo.write("sub/build", b"file-not-dir\n");
        repo.write("src/note.rs", b"note\n");
        repo.write(".env", b"SECRET\n");
        repo.write("tracked.bin", b"bin\n");
        repo.write("plain.txt", b"plain\n");
        repo.commit_all();
        repo.write(
            ".gitignore",
            b"*.toml\n!keep.toml\nbuild/\n!build/nested/a.txt\n",
        );
        repo.write("src/.gitignore", b"*\n!keep.rs\n");
        repo.write("src/keep.rs", b"keep\n");
        repo.write("src/other.txt", b"other\n");
        repo.write("sub/keep.toml", b"again\n");
        repo.write("loose.txt", b"loose\n");
        std::fs::write(&repo.excludes, b"*.bin\n").expect("global");
        std::fs::write(
            repo.path().join(".git").join("info").join("exclude"),
            b"*.env\n",
        )
        .expect("info");

        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        let want = [
            "drop.toml",
            "keep.toml",
            "sub/keep.toml",
            "build/nested/a.txt",
            "sub/build",
            "src/note.rs",
            "src/keep.rs",
            "src/other.txt",
            ".env",
            "tracked.bin",
            "loose.txt",
            "plain.txt",
        ];
        let git_src = check_ignore(repo.path(), &want);
        let rules = {
            let opened = git2::Repository::open(repo.path()).expect("open");
            IgnoreRules::from_repo(&opened)
        };

        assert!(names(&plan.untrack).contains(&"drop.toml".to_string()));
        assert_eq!(
            label_of(row(&plan.untrack, "drop.toml")).as_deref(),
            Some(".gitignore:1")
        );
        assert!(!names(&plan.untrack).contains(&"keep.toml".to_string()));
        assert!(!names(&plan.add).contains(&"keep.toml".to_string()));
        let keep = rules.deciding_rule("keep.toml", false).expect("keep rule");
        assert!(!keep.ignored);
        assert_eq!(keep.source.label(), ".gitignore:2");
        assert_eq!(
            git_src.get("keep.toml").and_then(Option::as_deref),
            Some(".gitignore:2")
        );

        let again = row(&plan.add, "sub/keep.toml");
        assert_eq!(label_of(again).as_deref(), Some(".gitignore:2"));
        assert!(!again.lfs);

        assert!(names(&plan.untrack).contains(&"build/nested/a.txt".to_string()));
        assert_eq!(
            label_of(row(&plan.untrack, "build/nested/a.txt")).as_deref(),
            Some(".gitignore:3")
        );
        assert!(!names(&plan.untrack).contains(&"sub/build".to_string()));
        assert!(!names(&plan.add).contains(&"sub/build".to_string()));
        assert!(!rules.is_ignored("sub/build", false));

        assert_eq!(
            label_of(row(&plan.untrack, "src/note.rs")).as_deref(),
            Some("src/.gitignore:1")
        );
        assert_eq!(
            label_of(row(&plan.add, "src/keep.rs")).as_deref(),
            Some("src/.gitignore:2")
        );
        assert!(!names(&plan.untrack).contains(&"src/other.txt".to_string()));
        assert!(!names(&plan.add).contains(&"src/other.txt".to_string()));

        let env = row(&plan.untrack, ".env");
        assert_eq!(label_of(env).as_deref(), Some("info/exclude:1"));
        assert!(env
            .source
            .as_ref()
            .is_some_and(|hit| hit.source.scope() == crate::worktree::ignore::IgnoreScope::Repo));
        let bin = row(&plan.untrack, "tracked.bin");
        assert_eq!(label_of(bin).as_deref(), Some("global"));
        assert!(bin.source.as_ref().is_some_and(|hit| {
            hit.source.scope() == crate::worktree::ignore::IgnoreScope::Machine
        }));
        assert!(row(&plan.add, "loose.txt").source.is_none());

        for path in &want {
            let ours = rules
                .deciding_rule(path, false)
                .map(|hit| hit.source.label());
            let git_label = git_src.get(*path).and_then(Option::as_ref).cloned();
            assert_eq!(ours, git_label, "{path}");
        }
    }

    #[test]
    fn symlink_is_a_file_and_is_not_followed() {
        if !need_git("symlink_is_a_file_and_is_not_followed") {
            return;
        }
        let repo = Fixture::new();
        repo.write("realdir/zz.txt", b"z\n");
        repo.write("plain.txt", b"p\n");
        repo.commit_all();
        let outside = tempfile::TempDir::new().expect("outside");
        std::fs::write(outside.path().join("secret.txt"), b"nope\n").expect("secret");
        if !make_link(outside.path(), &repo.path().join("outlink"))
            || !make_link(&repo.path().join("realdir"), &repo.path().join("linkdir"))
        {
            eprintln!(
                "symlink_is_a_file_and_is_not_followed: symlinks are not available; skipping"
            );
            return;
        }
        repo.write(".gitignore", b"linkdir/\n");
        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        assert!(names(&plan.add).contains(&"outlink".to_string()));
        assert!(names(&plan.add).contains(&"linkdir".to_string()));
        assert!(!names(&plan.add).contains(&"realdir/zz.txt".to_string()));
        assert!(!names(&plan.untrack).contains(&"realdir/zz.txt".to_string()));
        assert!(!names(&plan.add)
            .iter()
            .any(|rel| rel.starts_with("linkdir/")));
        assert!(!names(&plan.add)
            .iter()
            .any(|rel| rel.contains("secret.txt")));
        drop(outside);
    }

    #[test]
    fn ignorecase_does_not_list_a_case_only_rename_twice() {
        if !need_git("ignorecase_does_not_list_a_case_only_rename_twice") {
            return;
        }
        let repo = Fixture::new();
        repo.write("Readme.md", b"readme\n");
        repo.write("plain.txt", b"p\n");
        repo.commit_all();
        git(repo.path(), &["config", "core.ignorecase", "true"]);
        std::fs::rename(repo.path().join("Readme.md"), repo.path().join("README.md"))
            .expect("rename");
        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        assert!(!names(&plan.untrack)
            .iter()
            .any(|rel| rel.eq_ignore_ascii_case("Readme.md")));
        assert!(!names(&plan.add)
            .iter()
            .any(|rel| rel.eq_ignore_ascii_case("Readme.md")));
        repo.write("Readme.md", b"both\n");
        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        let folded: Vec<String> = names(&plan.untrack)
            .into_iter()
            .chain(names(&plan.add))
            .filter(|rel| rel.eq_ignore_ascii_case("Readme.md"))
            .collect();
        assert!(folded.is_empty(), "{folded:?}");
    }

    #[test]
    fn git_mgr_is_never_a_candidate() {
        if !need_git("git_mgr_is_never_a_candidate") {
            return;
        }
        let repo = Fixture::new();
        repo.write(".git-mgr/data/tracked.txt", b"t\n");
        repo.write("plain.txt", b"p\n");
        git(repo.path(), &["add", "-A", "-f"]);
        git(repo.path(), &["commit", "-q", "-m", "init"]);
        repo.write(".git-mgr/data/fresh.txt", b"f\n");
        repo.write(".gitignore", b".git-mgr/\n");
        let plan = repo.plan();
        assert!(
            !names(&plan.untrack)
                .iter()
                .any(|rel| rel.starts_with(".git-mgr")),
            "{:?}",
            names(&plan.untrack)
        );
        assert!(
            !names(&plan.add)
                .iter()
                .any(|rel| rel.starts_with(".git-mgr")),
            "{:?}",
            names(&plan.add)
        );
        assert!(plan.skipped.iter().any(|row| {
            row.rel == ".git-mgr/data/tracked.txt" && row.reason == SkipReason::GitMgr
        }));
        assert!(plan.skipped.iter().any(|row| {
            row.rel == ".git-mgr/data/fresh.txt" && row.reason == SkipReason::GitMgr
        }));
        let git_untrack: Vec<String> = ls(repo.path(), true)
            .into_iter()
            .filter(|rel| !rel.starts_with(".git-mgr"))
            .collect();
        let git_add: Vec<String> = ls(repo.path(), false)
            .into_iter()
            .filter(|rel| !rel.starts_with(".git-mgr"))
            .collect();
        assert_eq!(names(&plan.untrack), git_untrack);
        assert_eq!(names(&plan.add), git_add);
    }

    #[test]
    fn gitlink_is_skipped_and_its_files_stay_unlisted() {
        if !need_git("gitlink_is_skipped_and_its_files_stay_unlisted") {
            return;
        }
        let repo = Fixture::new();
        repo.write("plain.txt", b"p\n");
        repo.commit_all();
        let sub = tempfile::TempDir::new().expect("sub");
        git(sub.path(), &["init", "-q", "-b", "main"]);
        git(sub.path(), &["config", "user.email", "t@t.local"]);
        git(sub.path(), &["config", "user.name", "t"]);
        std::fs::write(sub.path().join("inside.txt"), b"s\n").expect("inside");
        git(sub.path(), &["add", "inside.txt"]);
        git(sub.path(), &["commit", "-q", "-m", "sub"]);
        let sha = git_stdout(sub.path(), &["rev-parse", "HEAD"]);
        let sha = sha.trim();
        std::fs::create_dir_all(repo.path().join("mods")).expect("mods");
        std::fs::write(repo.path().join("mods").join("extra.txt"), b"e\n").expect("extra");
        git(
            repo.path(),
            &[
                "update-index",
                "--add",
                "--cacheinfo",
                &format!("160000,{sha},mods"),
            ],
        );
        std::fs::create_dir_all(repo.path().join("nestedrepo")).expect("nested");
        git(
            &repo.path().join("nestedrepo"),
            &["init", "-q", "-b", "main"],
        );
        std::fs::write(repo.path().join("nestedrepo").join("q.txt"), b"q\n").expect("q");
        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        assert!(names(&plan.add).contains(&"nestedrepo".to_string()));
        assert!(!names(&plan.add)
            .iter()
            .any(|rel| rel.starts_with("nestedrepo/")));
        assert!(!names(&plan.add).iter().any(|rel| rel.starts_with("mods")));
        assert!(!names(&plan.untrack)
            .iter()
            .any(|rel| rel == "mods" || rel.starts_with("mods/")));
        assert!(plan
            .skipped
            .iter()
            .any(|row| row.rel == "mods" && row.reason == SkipReason::Gitlink));

        repo.write(".gitignore", b"mods\n");
        let plan = repo.plan();
        assert!(!names(&plan.untrack).iter().any(|rel| rel == "mods"));
        assert!(!names(&plan.add).iter().any(|rel| rel.starts_with("mods")));
        assert!(plan
            .skipped
            .iter()
            .any(|row| row.rel == "mods" && row.reason == SkipReason::Gitlink));
        let rest: Vec<String> = ls(repo.path(), true)
            .into_iter()
            .filter(|rel| rel != "mods")
            .collect();
        assert_eq!(names(&plan.untrack), rest);
    }

    #[test]
    fn lfs_attribute_marks_the_add_row() {
        if !need_git("lfs_attribute_marks_the_add_row") {
            return;
        }
        let repo = Fixture::new();
        repo.write("plain.txt", b"p\n");
        repo.commit_all();
        repo.write(
            ".gitattributes",
            b"*.bin filter=lfs diff=lfs merge=lfs -text\nkeep.bin -filter\n",
        );
        repo.write("big.bin", b"data\n");
        repo.write("dir/a.bin", b"data\n");
        repo.write("keep.bin", b"data\n");
        repo.write("note.txt", b"n\n");
        let plan = repo.plan();
        assert_same_lists(&plan, repo.path());
        let attr = git_stdout(
            repo.path(),
            &[
                "check-attr",
                "filter",
                "--",
                "big.bin",
                "dir/a.bin",
                "keep.bin",
                "note.txt",
            ],
        );
        for row in &plan.add {
            let marked = attr.lines().any(|line| {
                let mut parts = line.split(':');
                let path = parts.next().unwrap_or("").trim();
                let key = parts.next().unwrap_or("").trim();
                let value = parts.next().unwrap_or("").trim();
                path == row.rel && key == "filter" && value == "lfs"
            });
            assert_eq!(row.lfs, marked, "{}", row.rel);
        }
        assert!(row(&plan.add, "big.bin").lfs);
        assert!(row(&plan.add, "dir/a.bin").lfs);
        assert!(!row(&plan.add, "keep.bin").lfs);
        assert!(!row(&plan.add, "note.txt").lfs);
    }

    fn make_link(target: &Path, link: &Path) -> bool {
        #[cfg(unix)]
        {
            std::os::unix::fs::symlink(target, link).is_ok()
        }
        #[cfg(windows)]
        {
            std::os::windows::fs::symlink_dir(target, link).is_ok()
        }
        #[cfg(not(any(unix, windows)))]
        {
            let _ = (target, link);
            false
        }
    }
}
