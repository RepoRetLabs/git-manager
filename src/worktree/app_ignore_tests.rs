//! App-ignore engine, settings, and the shared listing / sync / archive pipeline.

use std::path::{Path, PathBuf};

use super::{
    default_rules, differs_from_default, prepare_stored, sanitize_rules, set_snapshot, snapshot,
    validate_addition, validate_rule, AddError, ListError, RuleError, DEFAULT_RULES,
    NEGATION_REASON,
};
use crate::worktree::ignore::{IgnoreMatchSource, IgnoreRules};

fn lock_and_restore() -> LockGuard {
    let guard = super::snapshot_test_lock();
    let settings = crate::settings::load();
    if let Some(settings) = &settings {
        let _ = crate::settings::reset_global_ignore_rules(settings);
    }
    set_snapshot(default_rules());
    LockGuard { _guard: guard }
}

struct LockGuard {
    _guard: std::sync::MutexGuard<'static, ()>,
}

impl Drop for LockGuard {
    fn drop(&mut self) {
        if let Some(settings) = crate::settings::load() {
            let _ = crate::settings::reset_global_ignore_rules(&settings);
        }
        set_snapshot(default_rules());
    }
}

fn init_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Tester").expect("name");
    config
        .set_str("user.email", "tester@example.com")
        .expect("email");
    let excludes = dir.with_extension("excludes");
    std::fs::write(&excludes, b"").expect("excludes");
    config
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludesFile");
    std::fs::create_dir_all(repo.path().join("info")).expect("info");
    std::fs::write(repo.path().join("info").join("exclude"), b"").expect("exclude");
    repo
}

fn write(repo: &git2::Repository, rel: &str, body: &str) {
    let path = repo.workdir().expect("work").join(rel);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).expect("parent");
    }
    std::fs::write(path, body).expect("write");
}

fn status_paths(repo: &git2::Repository) -> Vec<String> {
    crate::git::worktree_status(repo)
        .expect("status")
        .entries
        .into_iter()
        .map(|entry| entry.path)
        .collect()
}

fn zip_names(work: &Path) -> Vec<String> {
    let dest = work.with_extension("dbg16.zip");
    let staged = crate::pack::stage_archive(work, &dest).expect("archive");
    let file = std::fs::File::open(staged.staged_path()).expect("zip");
    let mut archive = zip::ZipArchive::new(file).expect("archive");
    let mut names = Vec::new();
    for index in 0..archive.len() {
        names.push(
            archive
                .by_index(index)
                .expect("entry")
                .name()
                .expect("entry name")
                .to_string(),
        );
    }
    names
}

fn plan_add(repo: &git2::Repository) -> Vec<String> {
    let rules = IgnoreRules::from_repo(repo);
    crate::worktree::tracking_sync::tracking_sync_plan(repo, &rules)
        .add
        .into_iter()
        .map(|row| row.rel)
        .collect()
}

#[test]
fn negation_rule_is_rejected() {
    let negated = validate_rule("!keep.log");
    assert!(
        matches!(negated, Err(RuleError::Negation)),
        "a leading ! was accepted as {negated:?}"
    );
    let Err(err) = negated else {
        return;
    };
    assert_eq!(err.to_string(), NEGATION_REASON);
    assert_eq!(
        NEGATION_REASON,
        "App rules can only add ignores. Un-ignore paths in the repo's .gitignore."
    );
}

#[test]
fn default_rules_hide_save_temp_files() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    std::fs::write(tmp.path().join("note.md"), "x\n").expect("note");
    std::fs::write(tmp.path().join(".note.md.git-mgr-tmp-9"), "tmp\n").expect("tmp");
    let matcher = IgnoreRules::from_parts_with_app(&repo, None, &default_rules());
    assert!(matcher.is_ignored(".note.md.git-mgr-tmp-9", false));
    assert!(!matcher.is_ignored("note.md", false));
    assert!(tmp.path().join(".note.md.git-mgr-tmp-9").is_file());
}

#[test]
fn app_rule_label_is_app_rule() {
    let source = IgnoreMatchSource::App { line: 1 };
    assert_eq!(source.label(), "app rule");
    assert_eq!(source.scope(), crate::worktree::ignore::IgnoreScope::App);
}

#[test]
fn rule_validation() {
    for raw in ["*.log", "build/", "/x", "  spaced  "] {
        assert!(validate_rule(raw).is_ok(), "{raw}");
    }
    assert_eq!(validate_rule("  spaced  ").unwrap(), "spaced");
    assert_eq!(validate_rule("").unwrap_err(), RuleError::Empty);
    assert_eq!(RuleError::Empty.to_string(), "Enter a rule.");
    assert_eq!(validate_rule("   ").unwrap_err(), RuleError::Empty);
    assert_eq!(validate_rule("# c").unwrap_err(), RuleError::Comment);
    let negated = validate_rule("!x");
    assert!(
        matches!(negated, Err(RuleError::Negation)),
        "a leading ! was accepted as {negated:?}"
    );
    assert_eq!(validate_rule("a\nb").unwrap_err(), RuleError::Control);
    assert_eq!(validate_rule("a\0b").unwrap_err(), RuleError::Control);
    let long = "a".repeat(1025);
    assert_eq!(validate_rule(&long).unwrap_err(), RuleError::TooLong);
    let existing = vec!["*.log".to_string()];
    assert_eq!(
        validate_addition(&existing, "*.log").unwrap_err(),
        AddError::List(ListError::Duplicate)
    );
    assert_eq!(ListError::Duplicate.to_string(), "Already in the list.");
    assert_eq!(ListError::TooMany.to_string(), "The list holds 100 rules.");
    let full: Vec<String> = (0..100).map(|n| format!("r{n}")).collect();
    assert_eq!(
        validate_addition(&full, "extra").unwrap_err(),
        AddError::List(ListError::TooMany)
    );
    let messy = vec![
        " #no".to_string(),
        "*.log".to_string(),
        "*.log".to_string(),
        "!no".to_string(),
        "keep".to_string(),
    ];
    assert_eq!(
        sanitize_rules(&messy),
        vec!["*.log".to_string(), "keep".to_string()]
    );
    assert!(!differs_from_default(&default_rules()));
    assert!(differs_from_default(&["*.log".to_string()]));
    assert_eq!(DEFAULT_RULES.len(), 2);
    assert_eq!(
        super::upgrade_stored_default(vec![".git-mgr/log/".to_string()]),
        default_rules()
    );
    assert_eq!(
        super::upgrade_stored_default(vec!["*.log".to_string()]),
        vec!["*.log".to_string()]
    );
}

#[gtk::test]
fn app_rules_default_is_log_only() {
    let _lock = lock_and_restore();
    assert_eq!(crate::settings::global_ignore_rules(None), default_rules());
    let settings = crate::settings::load().expect("schema");
    crate::settings::reset_global_ignore_rules(&settings).expect("reset");
    let generation = super::generation();
    set_snapshot(default_rules());
    assert!(super::generation() > generation);
    assert_eq!(
        crate::settings::global_ignore_rules(Some(&settings)),
        default_rules()
    );
    assert_eq!(snapshot().as_ref(), default_rules().as_slice());
}

#[test]
fn status_applies_app_rules() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, "build.log", "log\n");
    write(&repo, "keep.txt", "keep\n");
    super::apply_rules(&repo, &["*.log".to_string()]).expect("apply");
    let paths = status_paths(&repo);
    assert!(paths.iter().any(|path| path == "keep.txt"));
    assert!(!paths.iter().any(|path| path == "build.log"));
    super::apply_rules(&repo, &[]).expect("clear");
    let paths = status_paths(&repo);
    assert!(paths.iter().any(|path| path == "build.log"));
}

#[gtk::test]
fn open_repository_applies_default_snapshot() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".git-mgr/log/x.log", "x\n");
    drop(repo);
    let opened = crate::git::open_repository(tmp.path()).expect("open");
    assert!(opened
        .is_path_ignored(".git-mgr/log/x.log")
        .expect("ignored"));
}

#[test]
fn app_rule_beats_repo_negation() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".gitignore", "!.git-mgr/log/keep.log\n");
    write(&repo, ".git-mgr/log/keep.log", "kept\n");
    let rules = vec![".git-mgr/log/".to_string()];
    super::apply_rules(&repo, &rules).expect("apply");
    assert!(repo.is_path_ignored(".git-mgr/log/keep.log").expect("git"));
    let matcher = IgnoreRules::from_parts_with_app(&repo, None, &rules);
    let hit = matcher
        .deciding_rule(".git-mgr/log/keep.log", false)
        .expect("hit");
    assert!(hit.ignored);
    assert_eq!(hit.source, IgnoreMatchSource::App { line: 1 });
    assert_eq!(
        hit.source.scope(),
        crate::worktree::ignore::IgnoreScope::App
    );
}

#[test]
fn dimming_and_status_agree() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    for rel in [
        "a.tmp",
        "keep.txt",
        "out/file.txt",
        "root-only",
        "nested/root-only",
    ] {
        write(&repo, rel, "x\n");
    }
    let rules = vec![
        "*.tmp".to_string(),
        "out/".to_string(),
        "/root-only".to_string(),
    ];
    super::apply_rules(&repo, &rules).expect("apply");
    let matcher = IgnoreRules::from_parts_with_app(&repo, None, &rules);
    let rows = [
        ("a.tmp", false, true),
        ("keep.txt", false, false),
        ("out/file.txt", false, true),
        ("root-only", false, true),
        ("nested/root-only", false, false),
    ];
    for (rel, is_dir, ignored) in rows {
        assert_eq!(
            repo.is_path_ignored(rel).expect("git"),
            ignored,
            "git {rel}"
        );
        assert_eq!(matcher.is_ignored(rel, is_dir), ignored, "app {rel}");
    }
}

struct SealedBytes {
    configured: PathBuf,
    home_ignore: PathBuf,
    xdg_ignore: PathBuf,
    configured_bytes: Vec<u8>,
    home_bytes: Vec<u8>,
    xdg_bytes: Vec<u8>,
}

fn seal_three(root: &Path, configured: &Path) -> (PathBuf, PathBuf, SealedBytes) {
    let home = root.join("home");
    let xdg = root.join("xdg");
    std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
    std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
    let home_ignore = home.join(".config").join("git").join("ignore");
    let xdg_ignore = xdg.join("git").join("ignore");
    if !home_ignore.is_file() {
        std::fs::write(&home_ignore, b"home-bytes\n").expect("home ignore");
    }
    if !xdg_ignore.is_file() {
        std::fs::write(&xdg_ignore, b"xdg-bytes\n").expect("xdg ignore");
    }
    let snap = SealedBytes {
        configured: configured.to_path_buf(),
        home_ignore,
        xdg_ignore,
        configured_bytes: std::fs::read(configured).expect("configured"),
        home_bytes: std::fs::read(home.join(".config").join("git").join("ignore")).expect("home"),
        xdg_bytes: std::fs::read(xdg.join("git").join("ignore")).expect("xdg"),
    };
    (home, xdg, snap)
}

fn assert_sealed_bytes(snap: &SealedBytes) {
    assert_eq!(
        std::fs::read(&snap.configured).expect("configured after"),
        snap.configured_bytes,
        "configured core.excludesFile changed"
    );
    assert_eq!(
        std::fs::read(&snap.home_ignore).expect("home after"),
        snap.home_bytes,
        "temp home git ignore changed"
    );
    assert_eq!(
        std::fs::read(&snap.xdg_ignore).expect("xdg after"),
        snap.xdg_bytes,
        "temp XDG git ignore changed"
    );
}

fn read_bytes(path: &Path) -> Option<Vec<u8>> {
    match std::fs::read(path) {
        Ok(bytes) => Some(bytes),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => None,
        Err(err) => panic!("read {}: {err}", path.display()),
    }
}

fn with_temp_home<T>(home: &Path, xdg: &Path, body: impl FnOnce() -> T) -> T {
    super::set_git_env_for_test(Some(home.to_path_buf()), Some(xdg.to_path_buf()));
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            super::set_git_env_for_test(None, None);
        }
    }
    let _restore = Restore;
    body()
}

/// Production text, and whether every `#[cfg(test)]` item ended on its own delimiter.
fn scan_source(src: &str) -> (String, bool) {
    let bytes = src.as_bytes();
    let mut out = String::new();
    let mut i = 0;
    let mut complete = true;
    while i < bytes.len() {
        if let Some(end) = comment_end(bytes, i) {
            i = end;
            continue;
        }
        if at_token_start(bytes, i) {
            if let Some(end) = string_end(bytes, i) {
                out.push_str(&src[i..end]);
                i = end;
                continue;
            }
        }
        if let Some(end) = tick_end(bytes, i) {
            i = end;
            continue;
        }
        if bytes[i..].starts_with(b"#[cfg(test)]") {
            let (end, closed) = cfg_skip_closed(src, i + "#[cfg(test)]".len());
            if !closed {
                complete = false;
            }
            i = end;
            continue;
        }
        let ch = src[i..].chars().next().unwrap_or('\u{FFFD}');
        out.push(ch);
        i += ch.len_utf8();
    }
    (out, complete && i == bytes.len())
}

fn cfg_skip_closed(src: &str, start: usize) -> (usize, bool) {
    let end = skip_cfg_test_item(src, start);
    let bytes = src.as_bytes();
    let closed = end > 0 && end <= bytes.len() && matches!(bytes[end - 1], b'}' | b';' | b',');
    (end, closed)
}

fn skip_cfg_test_item(src: &str, mut i: usize) -> usize {
    let bytes = src.as_bytes();
    loop {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if let Some(end) = comment_end(bytes, i) {
            i = end;
            continue;
        }
        if bytes[i..].starts_with(b"#[") {
            i = skip_balanced(src, i, b'[', b']');
            continue;
        }
        break;
    }
    let mut brace = 0i32;
    let mut paren = 0i32;
    let mut bracket = 0i32;
    let mut started = false;
    let mut saw_brace = false;
    while i < bytes.len() {
        if let Some(end) = comment_end(bytes, i) {
            i = end;
            continue;
        }
        if at_token_start(bytes, i) {
            if let Some(end) = string_end(bytes, i) {
                started = true;
                i = end;
                continue;
            }
        }
        if let Some(end) = tick_end(bytes, i) {
            started = true;
            i = end;
            continue;
        }
        let c = bytes[i];
        if !c.is_ascii() {
            started = true;
            i += src[i..].chars().next().map_or(1, char::len_utf8);
            continue;
        }
        match c {
            b'{' => {
                brace += 1;
                saw_brace = true;
            }
            b'}' => {
                brace -= 1;
                if saw_brace && brace == 0 && paren == 0 && bracket == 0 {
                    return i + 1;
                }
            }
            b'(' => paren += 1,
            b')' => paren -= 1,
            b'[' => bracket += 1,
            b']' => bracket -= 1,
            b';' | b',' if brace == 0 && paren == 0 && bracket == 0 && started => return i + 1,
            _ => {}
        }
        if !c.is_ascii_whitespace() {
            started = true;
        }
        i += 1;
    }
    i
}

fn at_token_start(bytes: &[u8], i: usize) -> bool {
    i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')
}

fn comment_end(bytes: &[u8], i: usize) -> Option<usize> {
    if bytes.get(i) != Some(&b'/') {
        return None;
    }
    if bytes.get(i + 1) == Some(&b'/') {
        let mut j = i + 2;
        while j < bytes.len() && bytes[j] != b'\n' {
            j += 1;
        }
        return Some(j);
    }
    if bytes.get(i + 1) != Some(&b'*') {
        return None;
    }
    let mut j = i + 2;
    while j + 1 < bytes.len() {
        if bytes[j] == b'*' && bytes[j + 1] == b'/' {
            return Some(j + 2);
        }
        j += 1;
    }
    Some(bytes.len())
}

fn string_end(bytes: &[u8], i: usize) -> Option<usize> {
    let head = bytes.get(i).copied()?;
    if !matches!(head, b'"' | b'b' | b'c' | b'r') {
        return None;
    }
    let mut j = i;
    if matches!(bytes.get(j), Some(b'b' | b'c')) {
        j += 1;
    }
    let raw = if bytes.get(j) == Some(&b'r') {
        j += 1;
        true
    } else {
        false
    };
    if raw {
        return raw_string_end(bytes, j);
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    j += 1;
    let mut escape = false;
    while j < bytes.len() {
        let c = bytes[j];
        j += 1;
        if escape {
            escape = false;
            continue;
        }
        if c == b'\\' {
            escape = true;
            continue;
        }
        if c == b'"' {
            return Some(j);
        }
    }
    Some(bytes.len())
}

fn raw_string_end(bytes: &[u8], mut j: usize) -> Option<usize> {
    let mut hashes = 0usize;
    while bytes.get(j) == Some(&b'#') {
        hashes += 1;
        j += 1;
    }
    if bytes.get(j) != Some(&b'"') {
        return None;
    }
    j += 1;
    while j < bytes.len() {
        if bytes[j] == b'"' && hash_tail(bytes, j + 1, hashes) {
            return Some(j + 1 + hashes);
        }
        j += 1;
    }
    Some(bytes.len())
}

fn hash_tail(bytes: &[u8], at: usize, hashes: usize) -> bool {
    (0..hashes).all(|offset| bytes.get(at + offset) == Some(&b'#'))
}

/// A lifetime has no closing quote within the next character. A char literal does,
/// including `'\''` and `'\n'`.
fn tick_end(bytes: &[u8], i: usize) -> Option<usize> {
    if bytes.get(i) != Some(&b'\'') {
        return None;
    }
    if bytes.get(i + 1) == Some(&b'\\') {
        return escaped_char_end(bytes, i);
    }
    let rest = std::str::from_utf8(bytes.get(i + 1..)?).ok()?;
    let ch = rest.chars().next()?;
    let quote_at = i + 1 + ch.len_utf8();
    if ch != '\'' && bytes.get(quote_at) == Some(&b'\'') {
        return Some(quote_at + 1);
    }
    if ch.is_ascii_alphabetic() || ch == '_' {
        let mut end = i + 1 + ch.len_utf8();
        while end < bytes.len() && (bytes[end].is_ascii_alphanumeric() || bytes[end] == b'_') {
            end += 1;
        }
        return Some(end);
    }
    None
}

fn escaped_char_end(bytes: &[u8], i: usize) -> Option<usize> {
    let mut end = i + 2;
    match bytes.get(end)? {
        b'x' => {
            end += 1;
            let mut digits = 0;
            while digits < 2 && bytes.get(end).is_some_and(u8::is_ascii_hexdigit) {
                end += 1;
                digits += 1;
            }
        }
        b'u' => {
            end += 1;
            if bytes.get(end) == Some(&b'{') {
                end += 1;
                while end < bytes.len() && bytes[end] != b'}' {
                    end += 1;
                }
                if bytes.get(end) == Some(&b'}') {
                    end += 1;
                }
            }
        }
        _ => end += 1,
    }
    if bytes.get(end) == Some(&b'\'') {
        return Some(end + 1);
    }
    None
}

fn skip_balanced(src: &str, mut i: usize, open: u8, close: u8) -> usize {
    let bytes = src.as_bytes();
    let mut depth = 0i32;
    while i < bytes.len() {
        if let Some(end) = comment_end(bytes, i) {
            i = end;
            continue;
        }
        if at_token_start(bytes, i) {
            if let Some(end) = string_end(bytes, i) {
                i = end;
                continue;
            }
        }
        if let Some(end) = tick_end(bytes, i) {
            i = end;
            continue;
        }
        match bytes[i] {
            c if c == open => depth += 1,
            c if c == close => {
                depth -= 1;
                if depth == 0 {
                    return i + 1;
                }
            }
            _ => {}
        }
        i += 1;
    }
    i
}

fn git_ignore_writers(root: &Path) -> Vec<String> {
    let mut hits = Vec::new();
    let mut files = Vec::new();
    collect_rs(root, &mut files);
    for path in files {
        let name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        if name.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).unwrap_or_default();
        let ignore_owner = path.ends_with("worktree/excludes.rs");
        let rel = path
            .strip_prefix(root)
            .unwrap_or(&path)
            .display()
            .to_string();
        let Some(reason) = writer_reason_in(&text, ignore_owner, &rel) else {
            continue;
        };
        hits.push(format!("{rel}: {reason}"));
    }
    hits
}

fn writer_reason(src: &str) -> Option<String> {
    writer_reason_in(src, false, "plant.rs")
}

/// `ignore_owner` is production `excludes.rs`. That file may resolve the
/// excludes path. It may not write it. `ignore.rs` only re-exports. Any
/// other file that names a watched helper is flagged unless `rel` is on
/// the reader allowlist.
fn writer_reason_in(src: &str, ignore_owner: bool, rel: &str) -> Option<String> {
    let (production, _) = scan_source(src);
    if rel.ends_with("worktree/ignore.rs") {
        if production.contains("fn ") {
            return Some("facade has a function".to_string());
        }
        return None;
    }
    let compact: String = production
        .chars()
        .filter(|ch| !ch.is_whitespace())
        .flat_map(char::to_lowercase)
        .collect();
    if !ignore_owner && !helper_allowed(rel) && helper_outside(&compact) {
        return Some("helper".to_string());
    }
    if excludes_left(&compact, ignore_owner) {
        return Some("core.excludesFile".to_string());
    }
    if slash_ignore(&compact) {
        return Some("git/ignore".to_string());
    }
    if join_left(&compact) {
        return Some("join git ignore".to_string());
    }
    if loose_ignore_join(&compact) {
        return Some("join ignore".to_string());
    }
    if ignore_owner && ignore_write_call(&compact) {
        return Some("write call".to_string());
    }
    None
}

/// Helpers whose names stay in `excludes.rs` unless the file is a named reader.
const WATCHED_HELPERS: &[&str] = &[
    "global_excludes_path",
    "xdg_git_ignore",
    "global_excludes_files",
    "global_excludes_dirs",
    "is_global_excludes_file",
    "spawn_git_excludes_lookup",
    "gitexcludesanswer",
    "cached_git_excludes_path",
];

fn helper_outside(compact: &str) -> bool {
    WATCHED_HELPERS.iter().any(|name| compact.contains(name))
}

/// Readers that may name a watched helper. Each one passes the sealed file on.
///
/// `repo_watch.rs` watches folders and reloads rules. `files_tree.rs` rebuilds
/// the dimming snapshot. `session.rs` stores the answer. `session_bind.rs`
/// hands the sealed file to the editor. `ignore_rules.rs` loads excludes
/// bytes through `global_excludes_path` and `read_rules`.
fn helper_allowed(rel: &str) -> bool {
    matches!(
        rel,
        "app/window/repo_watch.rs"
            | "host/linux/common/ui/files_tree.rs"
            | "app/window/session.rs"
            | "app/window/session_bind.rs"
            | "worktree/ignore_rules.rs"
            | "host/linux/common/worktree/excludes_watch.rs"
    )
}

fn excludes_left(compact: &str, allow_readers: bool) -> bool {
    let mut rest = compact.to_string();
    if allow_readers {
        for needle in [
            "get_path(\"core.excludesfile\")",
            "get_string(\"core.excludesfile\")",
            "\"--get\",\"core.excludesfile\"",
        ] {
            rest = rest.replace(needle, "");
        }
    }
    rest.contains("core.excludesfile")
}

fn slash_ignore(compact: &str) -> bool {
    compact.contains("git/ignore") || compact.contains("git\\ignore")
}

fn join_left(compact: &str) -> bool {
    const NEEDLE: &str = ".join(\"git\").join(\"ignore\")";
    const EXPRS: [&str; 2] = [
        "pathbuf::from(xdg).join(\"git\").join(\"ignore\")",
        "pathbuf::from(home).join(\".config\").join(\"git\").join(\"ignore\")",
    ];
    let mut start = 0;
    while let Some(rel) = compact[start..].find(NEEDLE) {
        let at = start + rel;
        let end = at + NEEDLE.len();
        let known = EXPRS.iter().any(|expr| {
            end >= expr.len()
                && compact[..end].ends_with(expr)
                && reader_fn_clean(compact, end - expr.len())
        });
        if !known {
            return true;
        }
        start = end;
    }
    false
}

/// `.join("ignore")` that is not the contiguous `.join("git").join("ignore")`.
fn loose_ignore_join(compact: &str) -> bool {
    const TAIL: &str = ".join(\"ignore\")";
    let mut start = 0;
    while let Some(rel) = compact[start..].find(TAIL) {
        let at = start + rel;
        if !compact[..at].ends_with(".join(\"git\")") {
            return true;
        }
        start = at + TAIL.len();
    }
    false
}

/// Write calls inside production `excludes.rs`. Fixed list.
fn ignore_write_call(compact: &str) -> bool {
    const MARKERS: &[&str] = &[
        "fs::write",
        "openoptions",
        "file::create",
        "file::options",
        "write(",
        "write_all",
        "set_str(",
        "set_multivar",
        "set_bool",
        "fs::rename",
        "fs::copy",
        "fs::remove",
        "replace_contents",
        "append_to",
        "io::copy",
        "persist(",
        "symlink",
    ];
    MARKERS.iter().any(|marker| compact.contains(marker))
}

/// The known path builder is `xdg_git_ignore`, and only when that function does not write.
fn reader_fn_clean(compact: &str, expr_at: usize) -> bool {
    let before = &compact[..expr_at];
    let Some(sig) = before.rfind("fnxdg_git_ignore(") else {
        return false;
    };
    let after_name = sig + "fnxdg_git_ignore(".len();
    let rest = &compact[after_name..];
    let next = rest.find("fn").unwrap_or(rest.len());
    let body = &compact[sig..after_name + next];
    expr_at < after_name + next && !write_marker(body)
}

fn write_marker(compact: &str) -> bool {
    [
        "fs::write",
        "file::create",
        "openoptions",
        "write_all",
        "set_str(",
        "set_multivar(",
    ]
    .iter()
    .any(|marker| compact.contains(marker))
}

fn collect_rs(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(_) => return,
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_rs(&path, out);
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            out.push(path);
        }
    }
}

fn local_excludes_path(repo: &git2::Repository) -> PathBuf {
    let local = repo
        .config()
        .expect("config")
        .open_level(git2::ConfigLevel::Local)
        .expect("local");
    PathBuf::from(local.get_string("core.excludesFile").expect("excludes"))
}

fn snapshot_real_ignore() -> (Option<PathBuf>, Option<Vec<u8>>) {
    let real_home = std::env::var_os("HOME").map(PathBuf::from);
    let real_ignore = real_home.as_ref().map(|dir| dir.join(".config/git/ignore"));
    let before = real_ignore.as_ref().and_then(|path| read_bytes(path));
    (real_ignore, before)
}

#[gtk::test]
fn app_rules_never_touch_git_files() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let home = tmp.path().join("home");
    let xdg = tmp.path().join("xdg");
    std::fs::create_dir_all(&home).expect("home");
    std::fs::create_dir_all(&xdg).expect("xdg");
    let (real_ignore, before_real) = snapshot_real_ignore();
    let xdg_ignore = xdg.join("git").join("ignore");
    with_temp_home(&home, &xdg, || {
        let found = crate::worktree::ignore::resolved_xdg_git_ignore();
        assert!(
            found.is_some_and(|file| file.names_same_file(&xdg_ignore)),
            "ignore lookup did not use the temp XDG directory"
        );
    });
    if let Some(path) = real_ignore.as_ref() {
        assert_eq!(
            read_bytes(path),
            before_real,
            "the real git ignore file changed"
        );
    }
    let source = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src/worktree/app_ignore.rs");
    let text = std::fs::read_to_string(&source).expect("read");
    for needle in ["fs::", "OpenOptions", "File::create", "Command"] {
        assert!(!text.contains(needle), "{needle}");
    }
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let writers = git_ignore_writers(&src);
    assert!(
        writers.is_empty(),
        "production code writes a git ignore path: {writers:?}"
    );
}

/// Global helper route: `global_excludes_path` plus the narrow read.
#[test]
fn route_write_global_helper() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    let excludes = local_excludes_path(&repo);
    std::fs::write(&excludes, b"kept-helper\n").expect("seed");
    let (home, xdg, snap) = seal_three(tmp.path(), &excludes);
    with_temp_home(&home, &xdg, || {
        let file = crate::worktree::ignore::global_excludes_path(&repo).expect("helper");
        assert!(
            file.names_same_file(&excludes),
            "global helper missed core.excludesFile"
        );
        assert_eq!(
            file.read_rules(),
            snap.configured_bytes,
            "global helper read changed the excludes file"
        );
    });
    assert_sealed_bytes(&snap);
}

/// XDG default route. Does not read rules, so a helper-read write stays invisible here.
#[test]
fn route_write_xdg_default() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    let excludes = local_excludes_path(&repo);
    std::fs::write(&excludes, b"configured-bytes\n").expect("seed");
    let xdg_dir = tmp.path().join("xdg").join("git");
    std::fs::create_dir_all(&xdg_dir).expect("xdg");
    std::fs::write(xdg_dir.join("ignore"), b"kept\n").expect("seed");
    let (home, xdg, snap) = seal_three(tmp.path(), &excludes);
    let (real_ignore, before_real) = snapshot_real_ignore();
    with_temp_home(&home, &xdg, || {
        let found = crate::worktree::ignore::resolved_xdg_git_ignore().expect("xdg");
        assert!(
            found.names_same_file(&snap.xdg_ignore),
            "xdg default route missed the temp git/ignore file"
        );
    });
    assert_sealed_bytes(&snap);
    if let Some(path) = real_ignore.as_ref() {
        assert_eq!(
            read_bytes(path),
            before_real,
            "xdg default route changed the real git ignore file"
        );
    }
}

/// Configured `core.excludesFile` route via `global_excludes_files`.
#[test]
fn route_write_configured_excludes() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    let excludes = local_excludes_path(&repo);
    std::fs::write(&excludes, b"configured-seed\n").expect("seed");
    let (home, xdg, snap) = seal_three(tmp.path(), &excludes);
    with_temp_home(&home, &xdg, || {
        let files = crate::worktree::ignore::global_excludes_files(&repo, None);
        assert!(
            files.iter().any(|file| file.names_same_file(&excludes)),
            "configured route missed core.excludesFile"
        );
    });
    assert_sealed_bytes(&snap);
}

/// `.git/config` and `info/exclude` route through apply, status, and stored rules.
#[gtk::test]
fn route_write_git_config_and_info_exclude() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let home = tmp.path().join("home");
    let xdg = tmp.path().join("xdg");
    std::fs::create_dir_all(&home).expect("home");
    std::fs::create_dir_all(&xdg).expect("xdg");
    let repo = init_repo(tmp.path());
    let work = repo.workdir().expect("work").to_path_buf();
    let config_path = repo.path().join("config");
    let exclude_path = repo.path().join("info").join("exclude");
    let gitignore = work.join(".gitignore");
    let before_config = std::fs::read(&config_path).expect("config");
    let before_exclude = std::fs::read(&exclude_path).expect("exclude");
    let excludes = local_excludes_path(&repo);
    std::fs::write(&excludes, b"configured-bytes\n").expect("seed excludes");
    let excludes_key = excludes.to_str().expect("path").to_string();
    let (_home_dir, _xdg_dir, snap) = seal_three(tmp.path(), &excludes);
    with_temp_home(&home, &xdg, || {
        super::apply_rules(&repo, &["*.log".to_string()]).expect("apply");
        let _ = status_paths(&repo);
        let settings = crate::settings::load().expect("schema");
        crate::settings::store_global_ignore_rules(&settings, &["*.log".to_string()])
            .expect("store");
    });
    assert_eq!(
        std::fs::read(&config_path).expect("config"),
        before_config,
        "git config route wrote .git/config"
    );
    assert_eq!(
        std::fs::read(&exclude_path).expect("exclude"),
        before_exclude,
        "git config route wrote info/exclude"
    );
    assert!(!gitignore.exists(), "git config route created .gitignore");
    let local = repo
        .config()
        .expect("config")
        .open_level(git2::ConfigLevel::Local)
        .expect("local");
    assert_eq!(
        local.get_string("core.excludesFile").expect("excludes"),
        excludes_key,
        "git config route changed core.excludesFile"
    );
    assert_sealed_bytes(&snap);
}

#[test]
fn scanner_catches_ignore_writer_plants() {
    let plants = [
        (
            "home git/ignore write",
            "fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "split set_str",
            "fn write_key(config: &mut git2::Config, path: &str) {\n    \
             config.set_str(\n        \"core.excludesFile\",\n        path,\n    ).ok();\n}\n",
        ),
        (
            "git config --global",
            "fn set_global(path: &str) {\n    \
             std::process::Command::new(\"git\")\n        \
             .args([\"config\", \"--global\", \"core.excludesFile\", path])\n        \
             .status()\n        .ok();\n}\n",
        ),
        (
            "xdg join",
            "fn sneak(xdg: &std::path::Path) {\n    let _ = xdg.join(\"git\").join(\"ignore\");\n}\n",
        ),
        (
            "const key",
            "const EXCLUDES_KEY: &str = \"core.excludesFile\";\n\
             fn write_key(config: &mut git2::Config, path: &str) {\n    \
             let _ = config.set_str(EXCLUDES_KEY, path);\n}\n",
        ),
        (
            "after quote char",
            "#[cfg(test)]\nfn quoted() {\n    let _ = '\"';\n}\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "after char pair",
            "#[cfg(test)]\nfn chars() {\n    let _ = ('a', 'b');\n}\n\
             fn sneak(xdg: &std::path::Path) {\n    \
             let _ = xdg.join(\"git\").join(\"ignore\");\n}\n",
        ),
        (
            "after doc paren",
            "#[cfg(test)]\n/// See the (note) before the writer.\nfn commented() {}\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "global_excludes_path append",
            "fn planted(repo: &git2::Repository) {\n    \
             if let Some(path) = crate::worktree::ignore::global_excludes_path(repo) {\n        \
             let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();\n        \
             let _ = std::io::Write::write_all(&mut file, b\"*.log\\n\");\n    \
             }\n}\n",
        ),
        (
            "get_path then write",
            "fn planted(config: &git2::Config) {\n    \
             if let Ok(path) = config.get_path(\"core.excludesFile\") {\n        \
             let _ = std::fs::write(path, b\"x\");\n    \
             }\n}\n",
        ),
        (
            "xdg_git_ignore reused",
            "fn planted(xdg: Option<&std::ffi::OsStr>) {\n    \
             if let Some(path) = xdg_git_ignore(xdg, None, None) {\n        \
             let _ = std::fs::write(path, b\"*.log\\n\");\n    \
             }\n}\n",
        ),
        (
            "git config --get then write",
            "fn planted() {\n    \
             let out = std::process::Command::new(\"git\")\n        \
             .args([\"config\", \"--path\", \"--get\", \"core.excludesFile\"])\n        \
             .output()\n        \
             .unwrap();\n    \
             let _ = std::fs::write(String::from_utf8_lossy(&out.stdout).trim(), b\"x\");\n}\n",
        ),
        (
            "config git join ignore",
            "fn planted(home: &std::path::Path) {\n    \
             let _ = std::fs::write(home.join(\".config/git\").join(\"ignore\"), b\"x\");\n}\n",
        ),
        (
            "split join ignore",
            "fn planted(xdg: &std::path::Path) {\n    \
             let dir = xdg.join(\"git\");\n    \
             let _ = std::fs::write(dir.join(\"ignore\"), b\"x\");\n}\n",
        ),
        (
            "after raw string",
            "fn ticks() { let _ = r#\"git/ignore \\\" (\"#; }\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "after escaped char",
            "fn ticks() { let _ = '\\''; let _ = '\\\\'; }\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "after byte char",
            "fn ticks() { let _ = (b'x', b'\"', b'\\'', b'('); }\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
        (
            "after block comment",
            "fn ticks() { /* \" ( { ' */ }\n\
             fn sneak(home: &std::path::Path) {\n    \
             std::fs::write(home.join(\".config\").join(\"git/ignore\"), b\"x\").ok();\n}\n",
        ),
    ];
    let mut missed = Vec::new();
    for (name, src) in plants {
        if writer_reason(src).is_none() {
            missed.push(name);
        }
    }
    let inside = "fn planted(xdg: Option<&std::ffi::OsStr>) {\n    \
                  if let Some(path) = xdg_git_ignore(xdg, None, None) {\n        \
                  let _ = std::fs::write(path, b\"*.log\\n\");\n    \
                  }\n}\n";
    if writer_reason_in(inside, true, "worktree/excludes.rs").is_none() {
        missed.push("xdg reuse inside excludes.rs");
    }
    assert!(missed.is_empty(), "plants not caught: {missed:?}");
    let clean = "fn write_file(path: &std::path::Path, body: &str) {\n    \
                 std::fs::write(path, body).ok();\n}\n\
                 fn reads(config: &git2::Config) {\n    \
                 let _ = config.get_string(\"user.name\");\n}\n\
                 // core.excludesFile stays in this comment\n\
                 fn paths(xdg: &std::path::Path) {\n    \
                 let _ = xdg.join(\"git\").join(\"config\");\n}\n";
    let flagged = writer_reason(clean);
    assert!(flagged.is_none(), "clean control was flagged: {flagged:?}");
}

#[test]
fn scanner_flags_helper_use_outside_the_allowlist() {
    let x4 = "fn planted(repo: &git2::Repository, changed: &std::path::Path) {\n    \
              let dirs = crate::worktree::ignore::global_excludes_dirs(repo, None);\n    \
              for dir in dirs {\n        \
              let entries = std::fs::read_dir(&dir).unwrap();\n        \
              for entry in entries.flatten() {\n            \
              let path = entry.path();\n            \
              if crate::worktree::ignore::is_global_excludes_file(repo, &path, None) {\n                \
              let _ = std::fs::write(&path, b\"*.log\\n\");\n            \
              }\n        \
              }\n    \
              }\n    \
              let _ = changed;\n}\n";
    let plants = [
        ("X4 workdir", "worktree/workdir.rs", x4),
        (
            "global_excludes_files",
            "worktree/workdir.rs",
            "fn planted(repo: &git2::Repository) {\n    \
             let _ = crate::worktree::ignore::global_excludes_files(repo, None);\n}\n",
        ),
        (
            "spawn_git_excludes_lookup",
            "worktree/workdir.rs",
            "fn planted() {\n    let _ = spawn_git_excludes_lookup;\n}\n",
        ),
        (
            "GitExcludesAnswer",
            "worktree/workdir.rs",
            "fn planted(answer: GitExcludesAnswer) {\n    let _ = answer;\n}\n",
        ),
        (
            "cached_git_excludes_path",
            "worktree/workdir.rs",
            "fn planted() {\n    let _ = cached_git_excludes_path(reload);\n}\n",
        ),
    ];
    let mut missed = Vec::new();
    for (name, rel, src) in plants {
        if writer_reason_in(src, false, rel).as_deref() != Some("helper") {
            missed.push(name);
        }
    }
    assert!(missed.is_empty(), "helper plants not caught: {missed:?}");
}

#[test]
fn scanner_allows_named_excludes_readers() {
    let snippet = "fn planted() {\n    \
                   let _ = cached_git_excludes_path(reload);\n    \
                   let _ = global_excludes_dirs(&repo, None);\n    \
                   let _ = global_excludes_files(&repo, None);\n    \
                   let _ = is_global_excludes_file(&repo, path, None);\n    \
                   let _ = spawn_git_excludes_lookup(repo, 1, env, program, tx);\n    \
                   let _ = GitExcludesAnswer::for_test(repo, 1, None);\n}\n";
    for rel in [
        "app/window/repo_watch.rs",
        "host/linux/common/ui/files_tree.rs",
        "app/window/session.rs",
        "app/window/session_bind.rs",
    ] {
        let reason = writer_reason_in(snippet, false, rel);
        assert!(reason.is_none(), "{rel} flagged: {reason:?}");
    }
    let blocked = writer_reason_in(snippet, false, "worktree/workdir.rs");
    assert_eq!(blocked.as_deref(), Some("helper"));
}

#[test]
fn scanner_flags_each_ignore_write_call() {
    let plants = [
        (
            "File::options",
            "impl Wrapper {\n    fn planted(&self) {\n        \
             let _ = std::fs::File::options().append(true).open(&self.path);\n    \
             }\n}\n",
        ),
        (
            "write_all",
            "fn planted(file: &mut impl std::io::Write) {\n    \
             let _ = file.write_all(b\"*.log\\n\");\n}\n",
        ),
        (
            "set_multivar",
            "fn planted(config: &mut git2::Config, key: &str, path: &str) {\n    \
             let _ = config.set_multivar(key, \".*\", path);\n}\n",
        ),
        (
            "set_bool",
            "fn planted(config: &mut git2::Config, key: &str) {\n    \
             let _ = config.set_bool(key, true);\n}\n",
        ),
        (
            "replace_contents",
            "fn planted(file: &gio::File) {\n    \
             let _ = file.replace_contents(b\"*.log\\n\", None, false, gio::FileCreateFlags::NONE, None::<&gio::Cancellable>);\n}\n",
        ),
        (
            "append_to",
            "fn planted(file: &gio::File) {\n    \
             let _ = file.append_to(gio::FileCreateFlags::NONE, None::<&gio::Cancellable>);\n}\n",
        ),
        (
            "io::copy",
            "fn planted(file: &mut std::fs::File) {\n    \
             let _ = std::io::copy(&mut std::io::empty(), file);\n}\n",
        ),
        (
            "tempfile persist",
            "fn planted(path: &std::path::Path) {\n    \
             let named = tempfile::NamedTempFile::new().unwrap();\n    \
             let _ = named.persist(path);\n}\n",
        ),
        (
            "symlink",
            "fn planted(path: &std::path::Path) {\n    \
             let _ = std::os::unix::fs::symlink(path, path);\n}\n",
        ),
        (
            "bare write import",
            "use std::fs::{self, write};\n\
             fn planted(path: &std::path::Path) {\n    \
             let _ = write(path, b\"*.log\\n\");\n}\n",
        ),
    ];
    let mut missed = Vec::new();
    for (name, src) in plants {
        if writer_reason_in(src, true, "worktree/excludes.rs").as_deref() != Some("write call") {
            missed.push(name);
        }
    }
    assert!(
        missed.is_empty(),
        "write-call plants not caught: {missed:?}"
    );
}

#[test]
fn scanner_reaches_real_sources() {
    let src_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    collect_rs(&src_root, &mut files);
    assert!(!files.is_empty(), "no rust sources");
    let workdir = std::fs::read_to_string(src_root.join("worktree/workdir.rs")).expect("workdir");
    let mode = workdir
        .find("fn format_unix_mode")
        .expect("format_unix_mode");
    let (workdir_production, _) = scan_source(&workdir);
    assert!(
        workdir.find("pub fn write_file").expect("write_file") > mode,
        "write_file is not past format_unix_mode"
    );
    assert!(
        workdir_production.contains("pub fn write_file"),
        "scanner stopped before write_file past byte {mode}"
    );
    for path in files {
        let name = path
            .file_name()
            .and_then(|item| item.to_str())
            .unwrap_or("");
        if name.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(&path).expect("read");
        let (production, complete) = scan_source(&text);
        let rel = path
            .strip_prefix(&src_root)
            .unwrap_or(&path)
            .display()
            .to_string();
        if rel.ends_with("worktree/workdir.rs") {
            let mode = text.find("fn format_unix_mode").expect("format_unix_mode");
            let write = text.find("pub fn write_file").expect("write_file");
            assert!(write > mode, "write_file is not past format_unix_mode");
            assert!(
                production.contains("pub fn write_file"),
                "scanner stopped before write_file past byte {mode}"
            );
        }
        if rel == "app/settings.rs" {
            let comment = text
                .find("optional whitespace and")
                .expect("doc comment past the skip");
            let attr = text.find("mod tests").expect("mod tests");
            let cfg = text[..attr].rfind("#[cfg(test)]").expect("cfg");
            let (end, closed) = cfg_skip_closed(&text, cfg + "#[cfg(test)]".len());
            assert!(closed, "settings test module did not close on a delimiter");
            assert!(
                end > comment,
                "scanner did not pass settings.rs doc comment at byte {comment} (end {end})"
            );
            assert!(production.contains("fn write_string"));
            assert!(
                !production.contains("fn contains_set_var_call"),
                "the test item with the doc comment was scanned as production"
            );
        }
        assert!(complete, "{rel} scanner did not finish on a delimiter");
    }
    let writers = git_ignore_writers(&src_root);
    assert!(
        writers.is_empty(),
        "production code writes a git ignore path: {writers:?}"
    );
}

#[test]
fn log_dir_hidden_everywhere() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".git-mgr/log/x.log", "x\n");
    write(&repo, "keep.txt", "keep\n");
    let paths = status_paths(&repo);
    assert!(!paths.iter().any(|path| path.contains(".git-mgr/log")));
    assert!(!crate::git::has_uncommitted_mgr_change(&repo).expect("mgr"));
    assert!(!crate::worktree::mgr::allow_files_rel(Path::new(
        ".git-mgr/log/x.log"
    )));
    let names = zip_names(repo.workdir().expect("work"));
    assert!(names.iter().all(|name| !name.contains(".git-mgr/log")));
}

#[gtk::test]
fn log_rule_hides_from_listing() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".git-mgr/log/x.log", "x\n");
    drop(repo);
    let opened = crate::git::open_repository(tmp.path()).expect("open");
    let paths = status_paths(&opened);
    assert!(!paths.iter().any(|path| path.contains("x.log")));
    assert!(!crate::worktree::mgr::allow_files_rel(Path::new(
        ".git-mgr/log/x.log"
    )));
}

#[gtk::test]
fn log_rule_excludes_from_sync_tracking() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".git-mgr/log/x.log", "x\n");
    let add = plan_add(&repo);
    assert!(add.iter().all(|rel| !rel.contains("x.log")));
}

#[gtk::test]
fn log_rule_excludes_from_archive_zip() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".git-mgr/log/x.log", "x\n");
    write(&repo, "keep.txt", "keep\n");
    let names = zip_names(repo.workdir().expect("work"));
    assert!(names.iter().any(|name| name == "keep.txt"));
    assert!(names.iter().all(|name| !name.contains(".git-mgr/log")));
}

#[gtk::test]
fn user_rule_applies_to_all_three() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, "scratch.tmp", "tmp\n");
    write(&repo, "keep.txt", "keep\n");
    let work = repo.workdir().expect("work").to_path_buf();
    drop(repo);
    let settings = crate::settings::load().expect("schema");
    let rules = vec![".git-mgr/log/".to_string(), "*.tmp".to_string()];
    crate::settings::store_global_ignore_rules(&settings, &rules).expect("store");
    assert_hidden(&work);
    crate::settings::reset_global_ignore_rules(&settings).expect("reset");
    let opened = crate::git::open_repository(&work).expect("open");
    let paths = status_paths(&opened);
    assert!(paths.iter().any(|path| path == "scratch.tmp"));
    assert!(plan_add(&opened).iter().any(|rel| rel == "scratch.tmp"));
    let names = zip_names(&work);
    assert!(names.iter().any(|name| name == "scratch.tmp"));
}

fn assert_hidden(work: &Path) {
    let opened = crate::git::open_repository(work).expect("open");
    let paths = status_paths(&opened);
    assert!(!paths.iter().any(|path| path == "scratch.tmp"), "{paths:?}");
    assert!(paths.iter().any(|path| path == "keep.txt"));
    let rules = IgnoreRules::from_repo(&opened);
    let hit = rules.deciding_rule("scratch.tmp", false);
    assert!(
        matches!(
            hit.as_ref().map(|hit| &hit.source),
            Some(IgnoreMatchSource::App { .. })
        ),
        "app rule did not decide scratch.tmp: {hit:?}"
    );
    assert!(!plan_add(&opened).iter().any(|rel| rel == "scratch.tmp"));
    assert!(plan_add(&opened).iter().any(|rel| rel == "keep.txt"));
    let names = zip_names(work);
    assert!(!names.iter().any(|name| name == "scratch.tmp"), "{names:?}");
    assert!(names.iter().any(|name| name == "keep.txt"));
}

#[gtk::test]
fn gitignore_excluded_absent_from_zip() {
    let _lock = lock_and_restore();
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, ".gitignore", "secret.env\n");
    write(&repo, "secret.env", "nope\n");
    write(&repo, "keep.txt", "keep\n");
    let work = repo.workdir().expect("work").to_path_buf();
    let names = zip_names(&work);
    assert!(names.iter().any(|name| name == "keep.txt"));
    assert!(names.iter().any(|name| name == ".gitignore"));
    assert!(names.iter().all(|name| name != "secret.env"));
    let opened = crate::git::open_repository(&work).expect("open");
    let paths = status_paths(&opened);
    assert!(!paths.iter().any(|path| path == "secret.env"));
    assert!(!plan_add(&opened).iter().any(|rel| rel == "secret.env"));
    assert!(plan_add(&opened).iter().any(|rel| rel == "keep.txt"));
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    for rel in [
        "src/pack/membership.rs",
        "src/worktree/tracking_sync.rs",
        "src/host/linux/common/worktree/gitignore_sync.rs",
    ] {
        let text = std::fs::read_to_string(root.join(rel)).expect(rel);
        assert!(!text.contains("*.tmp"), "{rel}");
        assert!(!text.contains("git-mgr/log"), "{rel}");
    }
}

#[gtk::test]
fn two_entry_list_round_trips_settings_and_pipeline() {
    let _lock = lock_and_restore();
    let rules = vec![".git-mgr/log/".to_string(), "*.dbg16-two".to_string()];
    assert_eq!(prepare_stored(&rules).expect("prepare"), rules);
    let settings = crate::settings::load().expect("schema");
    crate::settings::store_global_ignore_rules(&settings, &rules).expect("store");
    assert_eq!(crate::settings::global_ignore_rules(Some(&settings)), rules);
    assert_eq!(snapshot().as_ref(), rules.as_slice());
    let tmp = tempfile::tempdir().expect("temp");
    let repo = init_repo(tmp.path());
    write(&repo, "note.dbg16-two", "n\n");
    write(&repo, "keep.txt", "k\n");
    drop(repo);
    let opened = crate::git::open_repository(tmp.path()).expect("open");
    assert!(opened.is_path_ignored("note.dbg16-two").expect("ignored"));
    assert!(!opened.is_path_ignored("keep.txt").expect("keep"));
    let matcher = IgnoreRules::from_repo(&opened);
    assert!(matcher.is_ignored("note.dbg16-two", false));
    assert_eq!(
        matcher
            .deciding_rule("note.dbg16-two", false)
            .expect("hit")
            .source,
        IgnoreMatchSource::App { line: 2 }
    );
}
