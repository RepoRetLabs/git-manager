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

/// Typed text wins. An empty or all-space field uses the suggestion.
#[must_use]
pub fn commit_field_text(typed: &str, suggestion: &str) -> String {
    let typed = typed.trim();
    if typed.is_empty() {
        suggestion.trim().to_string()
    } else {
        typed.to_string()
    }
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
pub const COMMIT_DRAFT_COMMENT_LINES: usize = 6;

/// How a staged path counts toward a commit subject type.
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
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.subject.is_empty()
    }
}

/// Classify one repo-relative path. Test names win over `src/`. `CHANGELOG.md` is docs.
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

/// True when a staged row is one of the paths resolved with **Use both**.
/// A stashed or unstaged path does not count. A conflicted row does not count.
#[must_use]
pub fn staged_includes_merge_path(entries: &[StatusEntry], paths: &[&str]) -> bool {
    entries.iter().any(|entry| {
        matches!(entry.staged, Some(kind) if kind != StatusKind::Conflicted)
            && paths.iter().any(|path| same_repo_path(path, &entry.path))
    })
}

fn same_repo_path(left: &str, right: &str) -> bool {
    fn norm(path: &str) -> String {
        path.trim().trim_start_matches("./").replace('\\', "/")
    }
    norm(left) == norm(right)
}

/// Comment line that names the two commits combined with **Use both**.
#[must_use]
pub fn merge_commit_detail(local_id: &str, pull_id: &str) -> String {
    format!("merge commit {local_id} & {pull_id}")
}

/// Append [`merge_commit_detail`] to the comment. The subject is unchanged
/// unless it was empty, in which case it becomes `merge` so the comment can show.
#[must_use]
pub fn append_merge_commit_detail(
    draft: CommitDraft,
    local_id: &str,
    pull_id: &str,
) -> CommitDraft {
    let line = merge_commit_detail(local_id, pull_id);
    let comment = if draft.comment.trim().is_empty() {
        line
    } else if draft.comment.lines().any(|row| row.trim() == line) {
        draft.comment
    } else {
        format!("{}\n{line}", draft.comment.trim_end())
    };
    let subject = if draft.subject.trim().is_empty() {
        "merge".to_string()
    } else {
        draft.subject
    };
    CommitDraft { subject, comment }
}

/// Draft a subject and comment from staged rows. Unstaged-only rows are ignored.
///
/// Does not read file bytes, pair an add with a delete, or choose `feat`, `fix`, or `refactor`.
/// A [`StatusKind::Renamed`] row uses the verb `rename`.
#[must_use]
pub fn commit_draft(entries: &[StatusEntry]) -> CommitDraft {
    let mut staged: Vec<DraftPath<'_>> = entries
        .iter()
        .filter_map(|entry| {
            entry
                .staged
                .filter(|kind| *kind != StatusKind::Conflicted)
                .map(|kind| DraftPath {
                    path: entry.path.as_str(),
                    kind,
                    renamed_from: entry.renamed_from.as_deref(),
                })
        })
        .collect();
    staged.sort_by(|a, b| a.path.cmp(b.path));
    staged.retain(|row| !row.path.is_empty());
    if staged.is_empty() {
        return CommitDraft::none();
    }
    let classes: Vec<CommitPathClass> = staged
        .iter()
        .map(|row| commit_path_class(row.path))
        .collect();
    let typed = shared_type(&classes);
    let scope = commit_scope(staged.iter().map(|row| row.path));
    let subject = if staged.len() == 1 {
        let row = staged[0];
        fit_subject(typed, scope.as_deref(), &subject_rest(row))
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

#[derive(Clone, Copy)]
struct DraftPath<'a> {
    path: &'a str,
    kind: StatusKind,
    renamed_from: Option<&'a str>,
}

fn verb_word(kind: StatusKind) -> &'static str {
    match kind {
        StatusKind::Added => "add",
        StatusKind::Renamed => "rename",
        StatusKind::Deleted => "remove",
        StatusKind::Modified | StatusKind::Untracked | StatusKind::Conflicted => "update",
    }
}

fn subject_rest(row: DraftPath<'_>) -> String {
    match (row.kind, row.renamed_from.filter(|old| !old.is_empty())) {
        (StatusKind::Renamed, Some(old)) => {
            let from_name = file_name(old);
            let to_name = file_name(row.path);
            if from_name == to_name {
                format!("rename {old} to {}", row.path)
            } else {
                format!("rename {from_name} to {to_name}")
            }
        }
        _ => format!("{} {}", verb_word(row.kind), file_name(row.path)),
    }
}

/// One verb when every path shares it. Mixed verbs stay named so the subject
/// does not call an add an update. An add plus a delete is not a rename.
fn multi_rest(staged: &[DraftPath<'_>]) -> String {
    let mut add = false;
    let mut rename = false;
    let mut update = false;
    let mut remove = false;
    for row in staged {
        match row.kind {
            StatusKind::Added => add = true,
            StatusKind::Renamed => rename = true,
            StatusKind::Deleted => remove = true,
            StatusKind::Modified | StatusKind::Untracked | StatusKind::Conflicted => update = true,
        }
    }
    let count = staged.len();
    let verbs = [
        add.then_some("add"),
        rename.then_some("rename"),
        update.then_some("update"),
        remove.then_some("remove"),
    ];
    let verbs: Vec<&str> = verbs.into_iter().flatten().collect();
    match verbs.as_slice() {
        [one] => format!("{one} {count} files"),
        [first, second] => format!("{first} and {second} {count} files"),
        [first, second, third] => format!("{first}, {second}, and {third} {count} files"),
        [first, second, third, fourth] => {
            format!("{first}, {second}, {third}, and {fourth} {count} files")
        }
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

fn draft_comment(staged: &[DraftPath<'_>]) -> String {
    let lines: Vec<String> = staged.iter().copied().map(comment_line).collect();
    let cap = COMMIT_DRAFT_COMMENT_LINES.max(1);
    if lines.len() <= cap {
        return lines.join("\n");
    }
    let shown = cap - 1;
    let mut out = lines[..shown].to_vec();
    out.push(format!("and {} more", lines.len() - shown));
    out.join("\n")
}

fn comment_line(row: DraftPath<'_>) -> String {
    if row.kind == StatusKind::Renamed {
        if let Some(old) = row.renamed_from.filter(|old| !old.is_empty()) {
            return ellipsize(&format!("rename {old} to {}", row.path), COMMIT_BODY_WIDTH);
        }
    }
    let verb = verb_word(row.kind);
    let prefix = format!("{verb} ");
    let budget = COMMIT_BODY_WIDTH
        .saturating_sub(prefix.chars().count())
        .max(1);
    format!("{prefix}{}", ellipsize(row.path, budget))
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

/// Commit one worktree file on top of HEAD. Other staged paths stay staged.
///
/// Returns the new commit id, or `Ok(None)` when the file already matches HEAD.
/// No hooks. Refuses a detached HEAD, a conflicted index, a missing identity,
/// and a path that is not a single file name.
pub fn commit_workdir_file(
    repo_path: &Path,
    rel: &Path,
    message: &str,
) -> Result<Option<String>, git2::Error> {
    super::with_worktree_operation(repo_path, "commit", || {
        commit_workdir_file_locked(repo_path, rel, message)
    })
}

fn commit_workdir_file_locked(
    repo_path: &Path,
    rel: &Path,
    message: &str,
) -> Result<Option<String>, git2::Error> {
    let message = message.trim();
    if message.is_empty() {
        return Err(git2::Error::from_str("commit message is empty"));
    }
    let name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty() && *name != "." && *name != "..")
        .ok_or_else(|| git2::Error::from_str("path is not a single file"))?;
    if rel.components().count() != 1 {
        return Err(git2::Error::from_str("path is not a single file"));
    }
    let repo = open_repository(repo_path)?;
    crate::worktree::clone_record::require_independent_commits(repo_path)?;
    match repo.head() {
        Ok(head) if head.is_branch() => {}
        Ok(_) => return Err(git2::Error::from_str("detached HEAD")),
        Err(err) => return Err(err),
    }
    let mut live = repo.index()?;
    if live.has_conflicts() {
        return Err(git2::Error::from_str("index has conflicts"));
    }
    let parent = repo.head()?.peel_to_commit()?;
    let head_tree = parent.tree()?;
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let abs = workdir.join(rel);
    if !abs.is_file() {
        return Err(git2::Error::from_str("file is missing"));
    }
    let bytes = std::fs::read(&abs).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    let blob = repo.blob(&bytes)?;
    let mut builder = repo.treebuilder(Some(&head_tree))?;
    builder.insert(name, blob, 0o100644)?;
    let tree_id = builder.write()?;
    if tree_id == parent.tree_id() {
        return Ok(None);
    }
    let tree = repo.find_tree(tree_id)?;
    let sig = repo.signature()?;
    let oid = repo.commit(Some("HEAD"), &sig, &sig, message, &tree, &[&parent])?;
    let entry = buffer_index_entry(rel, 0o100644)?;
    live.add_frombuffer(&entry, &bytes)?;
    live.write()?;
    Ok(Some(oid.to_string()))
}

/// Commit the current index on the current local branch. No hooks.
///
/// Refuses an empty message, nothing staged, detached HEAD, a conflicted
/// index, and a missing Git identity (`repo.signature()`).
///
/// When `MERGE_HEAD` exists, this is a merge commit (HEAD + merge head) and
/// merge state is cleared afterward.
pub fn commit_index(path: &Path, message: &str) -> Result<String, git2::Error> {
    super::with_worktree_operation(path, "commit", || commit_index_locked(path, message))
}

fn commit_index_locked(path: &Path, message: &str) -> Result<String, git2::Error> {
    let message = message.trim();
    if message.is_empty() {
        return Err(git2::Error::from_str("commit message is empty"));
    }
    let repo = open_repository(path)?;
    crate::worktree::clone_record::require_independent_commits(path)?;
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
    omit_mgr_paths(&repo, &mut index)?;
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

/// Staged `.git-mgr` paths the tracking switch does not admit leave this commit.
fn omit_mgr_paths(repo: &git2::Repository, index: &mut git2::Index) -> Result<(), git2::Error> {
    let workdir = repo.workdir();
    let omitted: Vec<String> = index
        .iter()
        .filter_map(|entry| {
            let path = std::str::from_utf8(&entry.path).ok()?;
            if crate::worktree::mgr_track::admits(workdir, path) {
                None
            } else {
                Some(path.to_string())
            }
        })
        .collect();
    if omitted.is_empty() {
        return Ok(());
    }
    let head = repo.head().ok().and_then(|head| head.peel_to_tree().ok());
    for rel in omitted {
        let path = Path::new(&rel);
        if let Some(tree) = &head {
            if let Ok(entry) = tree.get_path(path) {
                let blob = repo.find_blob(entry.id())?;
                let mode = u32::try_from(entry.filemode()).unwrap_or(0o100644);
                let index_entry = super::conflict::buffer_index_entry(path, mode)?;
                index.add_frombuffer(&index_entry, blob.content())?;
                continue;
            }
        }
        index.remove_path(path)?;
    }
    index.write()?;
    Ok(())
}
