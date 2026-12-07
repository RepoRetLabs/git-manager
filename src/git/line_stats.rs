//! Added and removed lines for Unstaged and Staged files, and one worktree total.
//!
//! Unstaged counts compare the worktree with the index. Staged counts compare
//! the index with the last commit. The worktree total compares the worktree
//! with the last commit, so a line staged and then edited again is counted once.
//! A conflicted path is omitted. A binary file is reported with
//! [`ChangeLineStat::binary`] and zero lines.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use super::{is_unborn_or_missing_head, open_repository, StatusEntry, StatusKind, StatusSide};

/// One path's added and removed lines on one Changes side.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChangeLineStat {
    pub path: String,
    pub side: StatusSide,
    pub added: u32,
    pub deleted: u32,
    /// No line count. Callers hide the numbers.
    pub binary: bool,
}

#[derive(Default)]
struct LineAcc {
    added: u32,
    deleted: u32,
    binary: bool,
}

/// One path in the worktree total, newest edit first when collected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeFileDiff {
    pub path: String,
    pub added: u32,
    pub deleted: u32,
    pub binary: bool,
    /// Worktree mtime, unix seconds. A missing file is `0` and sorts last.
    pub edited: i64,
    /// Unified patch for this path. The panel hides this when [`Self::binary`] is set.
    pub patch: String,
}

/// The title-bar total, the last commit, and each path against that commit.
/// Does not fetch or write the index.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorktreeReview {
    pub added: u32,
    pub deleted: u32,
    pub conflicts: usize,
    pub time_seconds: Option<i64>,
    /// Full commit id. Empty when HEAD is unborn.
    pub commit_id: String,
    pub short_id: String,
    pub subject: String,
    pub files: Vec<WorktreeFileDiff>,
    /// Full patch in the same order as [`Self::files`].
    pub diff_text: String,
}

/// How long ago a worktree edit was, for the title-bar panel.
#[must_use]
pub fn edit_age(now: i64, edited: i64) -> String {
    if edited <= 0 || now < edited {
        return String::new();
    }
    let secs = now - edited;
    if secs < 60 {
        return "Just now".to_string();
    }
    let mins = secs / 60;
    if mins < 60 {
        return if mins == 1 {
            "1 min ago".to_string()
        } else {
            format!("{mins} min ago")
        };
    }
    let hours = secs / 3600;
    if hours < 24 {
        return if hours == 1 {
            "1 hr ago".to_string()
        } else {
            format!("{hours} hr ago")
        };
    }
    if hours < 48 {
        return "Yesterday".to_string();
    }
    let days = secs / 86_400;
    format!("{days} days ago")
}

/// Worktree against the last commit: one row per path, plus the clipboard patch.
/// Conflicted paths are counted and omitted from the rows.
pub fn worktree_review(
    root: &Path,
    entries: &[StatusEntry],
) -> Result<WorktreeReview, git2::Error> {
    let repo = open_repository(root)?;
    let diff = diff_worktree(&repo)?;
    let map = tally(&diff)?;
    let patches = collect_patches(&diff)?;
    let conflicts = conflict_paths(entries);
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut added = 0u32;
    let mut deleted = 0u32;
    for delta in diff.deltas() {
        if delta.status() == git2::Delta::Conflicted {
            continue;
        }
        let Some(path) = delta_key(&delta) else {
            continue;
        };
        if conflicts.contains(&path) || !seen.insert(path.clone()) {
            continue;
        }
        let acc = map.get(&path);
        let binary = acc.is_some_and(|acc| acc.binary);
        let file_added = acc
            .map(|acc| if binary { 0 } else { acc.added })
            .unwrap_or(0);
        let file_deleted = acc
            .map(|acc| if binary { 0 } else { acc.deleted })
            .unwrap_or(0);
        added = added.saturating_add(file_added);
        deleted = deleted.saturating_add(file_deleted);
        let patch = patches.get(&path).cloned().unwrap_or_default();
        files.push(WorktreeFileDiff {
            path: path.clone(),
            added: file_added,
            deleted: file_deleted,
            binary,
            edited: edited_seconds(root, &path),
            patch,
        });
    }
    files.sort_by(|left, right| {
        right
            .edited
            .cmp(&left.edited)
            .then_with(|| left.path.cmp(&right.path))
    });
    let diff_text = files
        .iter()
        .filter(|file| !file.patch.is_empty())
        .map(|file| file.patch.as_str())
        .collect::<Vec<_>>()
        .join("");
    let (time_seconds, commit_id, short_id, subject) = head_label(&repo)?;
    Ok(WorktreeReview {
        added,
        deleted,
        conflicts: conflicts.len(),
        time_seconds,
        commit_id,
        short_id,
        subject,
        files,
        diff_text,
    })
}

fn conflict_paths(entries: &[StatusEntry]) -> std::collections::HashSet<String> {
    entries
        .iter()
        .filter(|entry| {
            entry.unstaged == Some(StatusKind::Conflicted)
                || entry.staged == Some(StatusKind::Conflicted)
        })
        .map(|entry| entry.path.clone())
        .collect()
}

fn edited_seconds(root: &Path, path: &str) -> i64 {
    let modified = std::fs::metadata(root.join(path)).and_then(|meta| meta.modified());
    let Ok(modified) = modified else {
        return 0;
    };
    let Ok(since) = modified.duration_since(std::time::UNIX_EPOCH) else {
        return 0;
    };
    i64::try_from(since.as_secs()).unwrap_or(i64::MAX)
}

fn head_label(
    repo: &git2::Repository,
) -> Result<(Option<i64>, String, String, String), git2::Error> {
    let head = match repo.head() {
        Ok(head) => head,
        Err(err) if is_unborn_or_missing_head(&err) => {
            return Ok((None, String::new(), String::new(), String::new()))
        }
        Err(err) => return Err(err),
    };
    let commit = head.peel_to_commit()?;
    let id = commit.id().to_string();
    let short_id = id.chars().take(7).collect();
    let subject = commit.summary().unwrap_or("").to_string();
    Ok((Some(commit.time().seconds()), id, short_id, subject))
}

fn collect_patches(diff: &git2::Diff<'_>) -> Result<HashMap<String, String>, git2::Error> {
    let map = RefCell::new(HashMap::<String, Vec<u8>>::new());
    diff.print(git2::DiffFormat::Patch, |delta, _hunk, line| {
        if delta.status() == git2::Delta::Conflicted {
            return true;
        }
        let Some(path) = delta_key(&delta) else {
            return true;
        };
        let mut map = map.borrow_mut();
        let buf = map.entry(path).or_default();
        if matches!(line.origin(), '+' | '-' | ' ') {
            buf.push(line.origin() as u8);
        }
        buf.extend_from_slice(line.content());
        true
    })?;
    Ok(map
        .into_inner()
        .into_iter()
        .map(|(path, bytes)| (path, String::from_utf8_lossy(&bytes).into_owned()))
        .collect())
}

/// Added and removed lines of the worktree against the last commit.
/// Each path is counted once. A conflicted path and a binary file add nothing.
/// Does not fetch or write the index.
/// The window reports this through [`worktree_review`]. This function stays for the restage test.
#[cfg(test)]
pub fn worktree_line_total(root: &Path) -> Result<(u32, u32), git2::Error> {
    let repo = open_repository(root)?;
    let diff = diff_worktree(&repo)?;
    let map = tally(&diff)?;
    let mut seen = std::collections::HashSet::new();
    let mut added = 0u32;
    let mut deleted = 0u32;
    for delta in diff.deltas() {
        if delta.status() == git2::Delta::Conflicted {
            continue;
        }
        let Some(path) = delta_key(&delta) else {
            continue;
        };
        if !seen.insert(path.clone()) {
            continue;
        }
        let Some(acc) = map.get(&path) else {
            continue;
        };
        if acc.binary {
            continue;
        }
        added = added.saturating_add(acc.added);
        deleted = deleted.saturating_add(acc.deleted);
    }
    Ok((added, deleted))
}

/// Line counts for the unstaged and staged sides of `entries`.
/// Does not fetch or write the index.
pub fn change_line_stats(
    root: &Path,
    entries: &[StatusEntry],
) -> Result<Vec<ChangeLineStat>, git2::Error> {
    let repo = open_repository(root)?;
    let unstaged = tally(&diff_unstaged(&repo)?)?;
    let staged = tally(&diff_staged(&repo)?)?;
    let mut out = Vec::new();
    for entry in entries {
        if let Some(kind) = entry.unstaged {
            push_side(&mut out, &entry.path, StatusSide::Unstaged, kind, &unstaged);
        }
        if let Some(kind) = entry.staged {
            push_side(&mut out, &entry.path, StatusSide::Staged, kind, &staged);
        }
    }
    Ok(out)
}

fn push_side(
    out: &mut Vec<ChangeLineStat>,
    path: &str,
    side: StatusSide,
    kind: StatusKind,
    map: &HashMap<String, LineAcc>,
) {
    if kind == StatusKind::Conflicted {
        return;
    }
    let Some(acc) = map.get(path) else {
        return;
    };
    out.push(ChangeLineStat {
        path: path.to_string(),
        side,
        added: if acc.binary { 0 } else { acc.added },
        deleted: if acc.binary { 0 } else { acc.deleted },
        binary: acc.binary,
    });
}

fn diff_options() -> git2::DiffOptions {
    let mut opts = git2::DiffOptions::new();
    opts.context_lines(0)
        .interhunk_lines(0)
        .include_untracked(true)
        .recurse_untracked_dirs(true)
        .show_untracked_content(true)
        .ignore_submodules(true)
        .show_binary(false);
    opts
}

fn diff_unstaged<'repo>(repo: &'repo git2::Repository) -> Result<git2::Diff<'repo>, git2::Error> {
    let mut opts = diff_options();
    repo.diff_index_to_workdir(None, Some(&mut opts))
}

fn diff_worktree<'repo>(repo: &'repo git2::Repository) -> Result<git2::Diff<'repo>, git2::Error> {
    let mut opts = diff_options();
    let tree = head_tree(repo)?;
    let mut diff = repo.diff_tree_to_workdir(tree.as_ref(), Some(&mut opts))?;
    let mut find = git2::DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

fn head_tree(repo: &git2::Repository) -> Result<Option<git2::Tree<'_>>, git2::Error> {
    match repo.head() {
        Ok(head) => Ok(Some(head.peel_to_tree()?)),
        Err(err) if is_unborn_or_missing_head(&err) => Ok(None),
        Err(err) => Err(err),
    }
}

fn diff_staged<'repo>(repo: &'repo git2::Repository) -> Result<git2::Diff<'repo>, git2::Error> {
    let mut opts = diff_options();
    let tree = head_tree(repo)?;
    let mut diff = repo.diff_tree_to_index(tree.as_ref(), None, Some(&mut opts))?;
    let mut find = git2::DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

fn delta_key(delta: &git2::DiffDelta<'_>) -> Option<String> {
    let file = match delta.status() {
        git2::Delta::Deleted => delta.old_file(),
        _ => delta.new_file(),
    };
    let path = file
        .path()
        .or_else(|| delta.new_file().path())
        .or_else(|| delta.old_file().path())?;
    Some(path.to_string_lossy().replace('\\', "/"))
}

fn tally(diff: &git2::Diff<'_>) -> Result<HashMap<String, LineAcc>, git2::Error> {
    let map = RefCell::new(HashMap::<String, LineAcc>::new());
    diff.foreach(
        &mut |_delta, _progress| true,
        None,
        Some(&mut |delta, hunk| {
            let Some(path) = delta_key(&delta) else {
                return true;
            };
            let mut map = map.borrow_mut();
            let acc = map.entry(path).or_default();
            acc.added = acc.added.saturating_add(hunk.new_lines());
            acc.deleted = acc.deleted.saturating_add(hunk.old_lines());
            true
        }),
        None,
    )?;
    let mut map = map.into_inner();
    for delta in diff.deltas() {
        let Some(path) = delta_key(&delta) else {
            continue;
        };
        if delta.old_file().is_binary() || delta.new_file().is_binary() {
            let acc = map.entry(path).or_default();
            acc.binary = true;
            acc.added = 0;
            acc.deleted = 0;
        }
    }
    Ok(map)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{change_line_stats, edit_age, worktree_line_total, worktree_review};
    use crate::git::StatusSide;

    fn init_repo(dir: &Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        let repo = git2::Repository::init_opts(dir, &opts).expect("init");
        let mut config = repo.config().expect("config");
        config.set_bool("core.autocrlf", false).expect("autocrlf");
        repo
    }

    fn commit_file(repo: &git2::Repository, rel: &str, body: &str) {
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join(rel), body).expect("write");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new(rel)).expect("stage");
        index.write().expect("index write");
        let tree = repo
            .find_tree(index.write_tree().expect("tree"))
            .expect("tree");
        let sig = git2::Signature::now("Test", "test@example.com").expect("sig");
        let parent = repo.head().ok().and_then(|head| head.peel_to_commit().ok());
        let parents: Vec<&git2::Commit<'_>> = parent.iter().collect();
        repo.commit(Some("HEAD"), &sig, &sig, "fixture", &tree, &parents)
            .expect("commit");
    }

    #[test]
    fn line_stats_count_each_side_against_its_baseline() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        commit_file(&repo, "note.txt", "a\nb\nc\n");
        std::fs::write(
            repo.workdir().expect("workdir").join("note.txt"),
            "a\nB\nc\nD\n",
        )
        .expect("edit");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("note.txt")).expect("stage edit");
        index.write().expect("index write");
        std::fs::write(
            repo.workdir().expect("workdir").join("note.txt"),
            "a\nB\nc\nD\nE\n",
        )
        .expect("second edit");
        std::fs::write(repo.workdir().expect("workdir").join("other.txt"), "x\ny\n")
            .expect("untracked");
        std::fs::write(
            repo.workdir().expect("workdir").join("blob.bin"),
            [0, 1, 2, 0],
        )
        .expect("binary");

        let status = crate::git::load_status(tmp.path()).expect("status");
        let stats = change_line_stats(tmp.path(), &status.entries).expect("stats");
        let staged = stats
            .iter()
            .find(|stat| stat.path == "note.txt" && stat.side == StatusSide::Staged)
            .expect("staged note");
        assert!(!staged.binary);
        assert_eq!((staged.added, staged.deleted), (2, 1));
        let unstaged = stats
            .iter()
            .find(|stat| stat.path == "note.txt" && stat.side == StatusSide::Unstaged)
            .expect("unstaged note");
        assert_eq!((unstaged.added, unstaged.deleted), (1, 0));
        let other = stats
            .iter()
            .find(|stat| stat.path == "other.txt" && stat.side == StatusSide::Unstaged)
            .expect("untracked");
        assert_eq!((other.added, other.deleted), (2, 0));
        let binary = stats.iter().find(|stat| stat.path == "blob.bin");
        assert!(
            binary.map(|stat| stat.binary).unwrap_or(true),
            "a binary file has no line count"
        );
    }

    /// A line staged and then edited again is one change against the last commit.
    #[test]
    fn worktree_total_counts_a_restaged_line_once() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        commit_file(&repo, "note.txt", "a\nb\nc\n");
        assert_eq!(worktree_line_total(tmp.path()).expect("clean"), (0, 0));
        std::fs::write(
            repo.workdir().expect("workdir").join("note.txt"),
            "a\nB\nc\nD\n",
        )
        .expect("edit");
        let mut index = repo.index().expect("index");
        index.add_path(Path::new("note.txt")).expect("stage edit");
        index.write().expect("index write");
        std::fs::write(
            repo.workdir().expect("workdir").join("note.txt"),
            "a\nC\nc\nD\n",
        )
        .expect("edit staged line");
        std::fs::write(repo.workdir().expect("workdir").join("other.txt"), "x\ny\n")
            .expect("untracked");
        std::fs::write(
            repo.workdir().expect("workdir").join("blob.bin"),
            [0, 1, 2, 0],
        )
        .expect("binary");

        let status = crate::git::load_status(tmp.path()).expect("status");
        let stats = change_line_stats(tmp.path(), &status.entries).expect("stats");
        let staged = stats
            .iter()
            .find(|stat| stat.path == "note.txt" && stat.side == StatusSide::Staged)
            .expect("staged note");
        let unstaged = stats
            .iter()
            .find(|stat| stat.path == "note.txt" && stat.side == StatusSide::Unstaged)
            .expect("unstaged note");
        let other = stats
            .iter()
            .find(|stat| stat.path == "other.txt" && stat.side == StatusSide::Unstaged)
            .expect("untracked");
        assert_eq!(
            (
                staged.added + unstaged.added + other.added,
                staged.deleted + unstaged.deleted + other.deleted
            ),
            (5, 2),
            "the two row baselines add the edited line twice"
        );
        assert_eq!(
            worktree_line_total(tmp.path()).expect("total"),
            (4, 1),
            "the worktree total counts that line once, plus the new file"
        );
    }

    #[test]
    fn edit_age_reads_minutes_hours_and_yesterday() {
        let now = 1_700_100_000;
        assert_eq!(edit_age(now, now - 30), "Just now");
        assert_eq!(edit_age(now, now - 60), "1 min ago");
        assert_eq!(edit_age(now, now - 18 * 60), "18 min ago");
        assert_eq!(edit_age(now, now - 3600), "1 hr ago");
        assert_eq!(edit_age(now, now - 26 * 3600), "Yesterday");
        assert_eq!(edit_age(now, 0), "");
    }

    #[test]
    fn worktree_review_lists_the_newest_edit_first() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        commit_file(&repo, "note.txt", "a\nb\nc\n");
        let workdir = repo.workdir().expect("workdir");
        std::fs::write(workdir.join("note.txt"), "a\nC\nc\n").expect("edit");
        std::fs::write(workdir.join("other.txt"), "x\ny\n").expect("untracked");
        set_mtime(&workdir.join("note.txt"), 1_700_000_000);
        set_mtime(&workdir.join("other.txt"), 1_700_003_600);
        let review = worktree_review(tmp.path(), &[]).expect("review");
        assert_eq!(
            review
                .files
                .iter()
                .map(|file| file.path.as_str())
                .collect::<Vec<_>>(),
            vec!["other.txt", "note.txt"]
        );
        assert_eq!((review.added, review.deleted), (3, 1));
        assert!(review.diff_text.contains("other.txt"));
        assert!(review.diff_text.contains("+C"));
        assert!(review.commit_id.starts_with(review.short_id.as_str()));
        assert!(review.commit_id.len() > review.short_id.len());
        assert_eq!(review.subject, "fixture");
    }

    fn set_mtime(path: &Path, seconds: u64) {
        let file = std::fs::OpenOptions::new()
            .write(true)
            .open(path)
            .expect("open");
        file.set_modified(
            std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(seconds),
        )
        .expect("mtime");
    }
}
