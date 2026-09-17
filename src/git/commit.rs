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
