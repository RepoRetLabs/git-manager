//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

pub fn subject_overflow_offset(text: &str) -> Option<usize> {
    (text.chars().count() > COMMIT_SUBJECT_LIMIT).then_some(COMMIT_SUBJECT_LIMIT)
}

/// Wrap each line of a commit comment to [`COMMIT_BODY_WIDTH`].
/// Breaks on spaces when possible; over-long words are hard-split.
#[must_use]
pub fn wrap_commit_comment(text: &str) -> String {
    wrap_commit_comment_width(text, COMMIT_BODY_WIDTH)
}

fn wrap_commit_comment_width(text: &str, width: usize) -> String {
    if width == 0 {
        return text.to_string();
    }
    let trailing_nl = text.ends_with('\n');
    let mut lines = Vec::new();
    for line in text.split('\n') {
        lines.extend(wrap_comment_line(line, width));
    }
    let mut out = lines.join("\n");
    if trailing_nl {
        out.push('\n');
    }
    out
}

fn wrap_comment_line(line: &str, width: usize) -> Vec<String> {
    let chars: Vec<char> = line.chars().collect();
    if chars.len() <= width {
        return vec![line.to_string()];
    }
    let mut rows = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let remain = chars.len() - start;
        if remain <= width {
            rows.push(chars[start..].iter().collect());
            break;
        }
        let window = &chars[start..start + width];
        let split = window
            .iter()
            .rposition(|c| *c == ' ')
            .filter(|rel| *rel > 0)
            .map_or(start + width, |rel| start + rel);
        rows.push(chars[start..split].iter().collect());
        start = split;
        if start < chars.len() && chars[start] == ' ' {
            start += 1;
        }
    }
    rows
}

/// Trim subject and comment, wrap the comment, join with a blank line.
#[must_use]
pub fn format_commit_message(subject: &str, body: &str) -> String {
    let subject = subject.trim();
    let body = wrap_commit_comment(body.trim());
    if body.is_empty() {
        subject.to_string()
    } else {
        format!("{subject}\n\n{body}")
    }
}

/// Split a stored commit message into subject (first line) and comment.
/// Inverse of [`format_commit_message`] for the conventional `subject\n\nbody`
/// shape. A missing blank line still puts remaining lines in the comment.
#[must_use]
pub fn split_commit_message(message: &str) -> (String, String) {
    let mut lines = message.lines();
    let subject = lines.next().unwrap_or("").trim().to_string();
    let rest = lines.collect::<Vec<_>>().join("\n");
    (subject, rest.trim().to_string())
}

/// Comment-hint lines that fit the composer box, including `and N more`.
/// The comment area tops out at 132px; a caption line is about 20px.
///
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
pub const COMMIT_DRAFT_COMMENT_LINES: usize = 6;

/// How a staged path counts toward a commit subject type.
///
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitPathClass {
    /// Markdown, `docs/`, `kit/`, or a root guide.
    Docs,
    /// Test modules and `tests/` trees.
    Test,
    /// Packaging, lockfiles, and ignore hygiene.
    Chore,
    /// Product source under `src/` that is not a test module.
    Source,
    /// Any other staged path.
    Other,
}

/// Subject and comment suggested from staged paths. Empty when there is no draft.
///
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitDraft {
    /// One line, at most [`COMMIT_SUBJECT_LIMIT`] characters. Never empty when
    /// [`Self::is_empty`] is false.
    pub subject: String,
    /// Zero or more short lines. Empty when the subject already names the action.
    pub comment: String,
}

impl CommitDraft {
    /// No staged files, or the index has a conflict.
    ///
    /// Not called until the composer shows the draft.
    #[cfg_attr(not(test), allow(dead_code))]
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.subject.is_empty()
    }
}

/// Classify one repo-relative path. Test names win over `src/`. `CHANGELOG.md` is docs.
///
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn commit_path_class(path: &str) -> CommitPathClass {
    let path = normalize_rel(path);
    let name = file_name(&path);
    if is_test_path(&path, name) {
        return CommitPathClass::Test;
    }
    if is_chore_path(&path, name) {
        return CommitPathClass::Chore;
    }
    if is_doc_path(&path, name) {
        return CommitPathClass::Docs;
    }
    if path == "src" || path.starts_with("src/") {
        return CommitPathClass::Source;
    }
    CommitPathClass::Other
}

/// Shared area token, such as `git` or `window`. `None` when the paths do not share one.
///
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn commit_scope<'a>(paths: impl IntoIterator<Item = &'a str>) -> Option<String> {
    let mut shared: Option<String> = None;
    let mut saw = false;
    for path in paths {
        saw = true;
        let token = area_token(&normalize_rel(path))?;
        if let Some(prev) = &shared {
            if prev != &token {
                return None;
            }
        } else {
            shared = Some(token);
        }
    }
    if saw {
        shared
    } else {
        None
    }
}

/// Draft a subject and comment from staged rows. Unstaged-only rows are ignored.
///
/// Does not read file bytes, detect renames, or choose `feat`, `fix`, or `refactor`.
/// Not called until the composer shows the draft.
#[cfg_attr(not(test), allow(dead_code))]
#[must_use]
pub fn commit_draft(entries: &[StatusEntry]) -> CommitDraft {
    if entries
        .iter()
        .any(|entry| entry.staged == Some(StatusKind::Conflicted))
    {
        return CommitDraft::none();
    }
    let mut staged: Vec<(&str, StatusKind)> = entries
        .iter()
        .filter_map(|entry| {
            entry
                .staged
                .filter(|kind| *kind != StatusKind::Conflicted)
                .map(|kind| (entry.path.as_str(), kind))
        })
        .collect();
    staged.sort_by(|a, b| a.0.cmp(b.0));
    staged.retain(|(path, _)| !path.is_empty());
    if staged.is_empty() {
        return CommitDraft::none();
    }
    let classes: Vec<CommitPathClass> = staged
        .iter()
        .map(|(path, _)| commit_path_class(path))
        .collect();
    let typed = shared_type(&classes);
    let scope = commit_scope(staged.iter().map(|(path, _)| *path));
    let subject = if staged.len() == 1 {
        let (path, kind) = staged[0];
        fit_subject(
            typed,
            scope.as_deref(),
            &format!("{} {}", verb_word(kind), file_name(path)),
        )
    } else {
        fit_subject(typed, scope.as_deref(), &multi_rest(&staged))
    };
    let comment = if staged.len() == 1 {
        String::new()
    } else {
        draft_comment(&staged)
    };
    CommitDraft { subject, comment }
}

impl CommitDraft {
    fn none() -> Self {
        Self {
            subject: String::new(),
            comment: String::new(),
        }
    }
}

fn normalize_rel(path: &str) -> String {
    path.trim().trim_start_matches("./").replace('\\', "/")
}

fn file_name(path: &str) -> &str {
    path.rsplit('/')
        .next()
        .filter(|name| !name.is_empty())
        .unwrap_or(path)
}

fn is_test_path(path: &str, name: &str) -> bool {
    name == "tests.rs" || name.ends_with("_tests.rs") || path.split('/').any(|part| part == "tests")
}

fn is_chore_path(path: &str, name: &str) -> bool {
    matches!(
        name,
        "Cargo.toml" | "Cargo.lock" | "meson.build" | ".gitignore" | "clippy.toml" | "rustfmt.toml"
    ) || path == "debian"
        || path.starts_with("debian/")
}

fn is_doc_path(path: &str, name: &str) -> bool {
    name.ends_with(".md")
        || path == "docs"
        || path.starts_with("docs/")
        || path == "kit"
        || path.starts_with("kit/")
}

fn area_token(path: &str) -> Option<String> {
    let parts: Vec<&str> = path
        .split('/')
        .filter(|part| !part.is_empty() && *part != ".")
        .collect();
    if parts.len() < 2 {
        return None;
    }
    match parts[0] {
        "src" if parts[1] == "app" => {
            if parts.len() >= 4 && !parts[2].contains('.') {
                Some(parts[2].to_string())
            } else {
                Some("app".to_string())
            }
        }
        "src" => Some(parts[1].to_string()),
        "kit" | "docs" => {
            if parts.len() >= 3 && !parts[1].contains('.') {
                Some(parts[1].to_string())
            } else {
                Some(parts[0].to_string())
            }
        }
        "debian" => Some("debian".to_string()),
        other => Some(other.to_string()),
    }
}

fn shared_type(classes: &[CommitPathClass]) -> Option<&'static str> {
    let first = *classes.first()?;
    if !classes.iter().all(|class| *class == first) {
        return None;
    }
    match first {
        CommitPathClass::Docs => Some("docs"),
        CommitPathClass::Test => Some("test"),
        CommitPathClass::Chore => Some("chore"),
        CommitPathClass::Source | CommitPathClass::Other => None,
    }
}

fn verb_word(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Added => "add",
        StatusKind::Deleted => "remove",
        StatusKind::Modified | StatusKind::Untracked | StatusKind::Conflicted => "update",
    }
}

/// One verb when every path shares it. Mixed verbs stay named so the subject
/// does not call an add an update.
fn multi_rest(staged: &[(&str, StatusKind)]) -> String {
    let mut add = false;
    let mut update = false;
    let mut remove = false;
    for (_, kind) in staged {
        match kind {
            StatusKind::Added => add = true,
            StatusKind::Deleted => remove = true,
            StatusKind::Modified | StatusKind::Untracked | StatusKind::Conflicted => update = true,
        }
    }
    let count = staged.len();
    let verbs = [
        add.then_some("add"),
        update.then_some("update"),
        remove.then_some("remove"),
    ];
    let verbs: Vec<&str> = verbs.into_iter().flatten().collect();
    match verbs.as_slice() {
        [one] => format!("{one} {count} files"),
        [first, second] => format!("{first} and {second} {count} files"),
        [first, second, third] => format!("{first}, {second}, and {third} {count} files"),
        _ => format!("update {count} files"),
    }
}

fn fit_subject(typed: Option<&str>, scope: Option<&str>, rest: &str) -> String {
    let mut candidates = Vec::new();
    if let Some(typed) = typed {
        if let Some(scope) = scope.filter(|scope| !scope.is_empty()) {
            candidates.push(format!("{typed}({scope}): {rest}"));
        }
        candidates.push(format!("{typed}: {rest}"));
    }
    candidates.push(rest.to_string());
    for candidate in candidates {
        if candidate.chars().count() <= COMMIT_SUBJECT_LIMIT {
            return candidate;
        }
    }
    rest.chars()
        .take(COMMIT_SUBJECT_LIMIT)
        .collect::<String>()
        .trim()
        .to_string()
}

fn draft_comment(staged: &[(&str, StatusKind)]) -> String {
    let lines: Vec<String> = staged
        .iter()
        .map(|(path, kind)| comment_line(*kind, path))
        .collect();
    let cap = COMMIT_DRAFT_COMMENT_LINES.max(1);
    if lines.len() <= cap {
        return lines.join("\n");
    }
    let shown = cap - 1;
    let mut out = lines[..shown].to_vec();
    out.push(format!("and {} more", lines.len() - shown));
    out.join("\n")
}

fn comment_line(kind: StatusKind, path: &str) -> String {
    let verb = verb_word(kind);
    let prefix = format!("{verb} ");
    let budget = COMMIT_BODY_WIDTH
        .saturating_sub(prefix.chars().count())
        .max(1);
    format!("{prefix}{}", ellipsize(path, budget))
}

fn ellipsize(text: &str, budget: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() <= budget {
        return text.to_string();
    }
    if budget <= 3 {
        return chars.into_iter().take(budget).collect();
    }
    let mut out: String = chars.into_iter().take(budget - 3).collect();
    out.push_str("...");
    out
}

/// Commit the current index on the current local branch. No hooks.
///
/// Refuses an empty message, nothing staged, detached HEAD, a conflicted
/// index, and a missing Git identity (`repo.signature()`).
///
/// When `MERGE_HEAD` exists, this is a merge commit (HEAD + merge head) and
/// merge state is cleared afterward.
pub fn commit_index(path: &Path, message: &str) -> Result<String, git2::Error> {
    let message = message.trim();
    if message.is_empty() {
        return Err(git2::Error::from_str("commit message is empty"));
    }
    let repo = open_repository(path)?;
    let unborn = match repo.head() {
        Ok(_) => false,
        Err(err) if is_unborn_or_missing_head(&err) => true,
        Err(err) => return Err(err),
    };
    if !unborn && repo.head_detached()? {
        return Err(git2::Error::from_str("detached HEAD"));
    }
    let mut index = repo.index()?;
    if index.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let tree_id = index.write_tree()?;
    let tree = repo.find_tree(tree_id)?;
    let sig = repo.signature()?;
    if unborn {
        if tree.is_empty() {
            return Err(git2::Error::from_str("nothing to commit"));
        }
        let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[])?;
        return Ok(oid.to_string());
    }
    let parent = repo.head()?.peel_to_commit()?;
    if let Some(merge_oid) = merge_head_oid(&repo)? {
        let merge_parent = repo.find_commit(merge_oid)?;
        let oid = repo.commit(
            Some("HEAD"),
            &sig,
            &sig,
            message,
            &tree,
            &[&parent, &merge_parent],
        )?;
        repo.cleanup_state()?;
        return Ok(oid.to_string());
    }
    if parent.tree_id() == tree_id {
        return Err(git2::Error::from_str("nothing to commit"));
    }
    let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])?;
    Ok(oid.to_string())
}
