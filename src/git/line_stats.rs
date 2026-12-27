//! Added and removed lines for Unstaged and Staged files, and one worktree total.
//!
//! Unstaged counts compare the worktree with the index. Staged counts compare
//! the index with the last commit. The worktree total compares the worktree
//! with the last commit, so a line staged and then edited again is counted once.
//! That review leaves out `.git-mgr`. Unstaged and Staged still count
//! `.git-mgr/data`. A conflicted path is omitted. A binary file is reported
//! with [`ChangeLineStat::binary`] and zero lines.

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

/// Last commit label with an empty patch. Does not diff the worktree.
///
/// Used when no path counts as a commit, including a linked clone whose only
/// extra file is local. An empty [`worktree_review`] path list diffs every file.
pub fn worktree_head_review(root: &Path) -> Result<WorktreeReview, git2::Error> {
    let repo = open_repository(root)?;
    let (time_seconds, commit_id, short_id, subject) = head_label(&repo)?;
    Ok(WorktreeReview {
        added: 0,
        deleted: 0,
        conflicts: 0,
        time_seconds,
        commit_id,
        short_id,
        subject,
        files: Vec::new(),
        diff_text: String::new(),
    })
}

/// Worktree against the last commit: one row per path, plus the clipboard patch.
/// Conflicted paths are counted and omitted from the rows.
pub fn worktree_review(
    root: &Path,
    entries: &[StatusEntry],
) -> Result<WorktreeReview, git2::Error> {
    let repo = open_repository(root)?;
    let diff = diff_worktree(&repo, entries)?;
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
    let diff = diff_worktree(&repo, &[])?;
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

/// Added and removed lines between two file texts.
///
/// Uses the same zero-context hunk totals as the Unstaged, Staged, and title-bar
/// summary. One replaced line is +1 and −1. A long file still counts only the
/// lines Git marks changed.
#[must_use]
pub fn text_line_changes(old: Option<&str>, new: Option<&str>) -> (u32, u32) {
    let old_text = old.unwrap_or("");
    let new_text = new.unwrap_or("");
    let mut opts = diff_options();
    let Ok(patch) = git2::Patch::from_buffers(
        old_text.as_bytes(),
        None,
        new_text.as_bytes(),
        None,
        Some(&mut opts),
    ) else {
        return (0, 0);
    };
    let delta = patch.delta();
    if delta.old_file().is_binary() || delta.new_file().is_binary() {
        return (0, 0);
    }
    let mut added = 0u32;
    let mut deleted = 0u32;
    for index in 0..patch.num_hunks() {
        let Ok((hunk, _)) = patch.hunk(index) else {
            return (0, 0);
        };
        added = added.saturating_add(hunk.new_lines());
        deleted = deleted.saturating_add(hunk.old_lines());
    }
    (added, deleted)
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

fn diff_worktree<'repo>(
    repo: &'repo git2::Repository,
    entries: &[StatusEntry],
) -> Result<git2::Diff<'repo>, git2::Error> {
    let mut opts = diff_options();
    let tree = head_tree(repo)?;
    // An empty list has not collected status, so the diff stays whole-tree.
    // The window always passes the status it already read. Those paths are
    // the diff's path list, and `.git-mgr` is left off it, so libgit2 does
    // not walk or read that tree. No second pass drops deltas afterwards.
    let mut diff = if entries.is_empty() {
        repo.diff_tree_to_workdir(tree.as_ref(), Some(&mut opts))?
    } else {
        let paths = review_paths(entries);
        if paths.is_empty() {
            return repo.diff_tree_to_tree(tree.as_ref(), tree.as_ref(), None);
        }
        opts.disable_pathspec_match(true);
        for path in &paths {
            opts.pathspec(path.as_str());
        }
        repo.diff_tree_to_workdir(tree.as_ref(), Some(&mut opts))?
    };
    let mut find = git2::DiffFindOptions::new();
    find.renames(true);
    diff.find_similar(Some(&mut find))?;
    Ok(diff)
}

/// Status paths the worktree review may open. `.git-mgr` is omitted.
/// A rename keeps its old path so the diff can still pair the two sides.
fn review_paths(entries: &[StatusEntry]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for entry in entries {
        push_review_path(&mut out, &mut seen, &entry.path);
        if let Some(from) = entry.renamed_from.as_deref() {
            push_review_path(&mut out, &mut seen, from);
        }
    }
    out
}

fn push_review_path(
    out: &mut Vec<String>,
    seen: &mut std::collections::HashSet<String>,
    path: &str,
) {
    if path.is_empty() || crate::worktree::mgr::is_mgr_rel(Path::new(path)) {
        return;
    }
    if seen.insert(path.to_string()) {
        out.push(path.to_string());
    }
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
    use std::os::unix::fs::PermissionsExt;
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

    #[test]
    fn preview_line_counts_match_the_summary_on_a_long_file() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        let mut body = String::new();
        for i in 0..800 {
            body.push_str(&format!("line {i}\n"));
        }
        commit_file(&repo, "long.txt", &body);
        let mut edited = String::new();
        for i in 0..800 {
            if i == 10 {
                edited.push_str("changed\n");
            } else {
                edited.push_str(&format!("line {i}\n"));
            }
        }
        edited.push_str("extra\n");
        std::fs::write(repo.workdir().expect("workdir").join("long.txt"), &edited).expect("edit");
        let status = crate::git::load_status(tmp.path()).expect("status");
        let stats = change_line_stats(tmp.path(), &status.entries).expect("stats");
        let stat = stats
            .iter()
            .find(|stat| stat.path == "long.txt" && stat.side == StatusSide::Unstaged)
            .expect("long file");
        assert_eq!((stat.added, stat.deleted), (2, 1));
        let sides = crate::git::load_worktree_sides(
            tmp.path(),
            Path::new("long.txt"),
            StatusSide::Unstaged,
        )
        .expect("sides");
        assert_eq!(
            crate::git::text_line_changes(sides.old_text.as_deref(), sides.new_text.as_deref()),
            (stat.added, stat.deleted),
            "the open file must use the summary's added and removed lines"
        );
    }

    #[test]
    fn open_worktree_preview_counts_match_the_summary() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let status = crate::git::load_status(root).expect("status");
        let stats = change_line_stats(root, &status.entries).expect("stats");
        for stat in &stats {
            if stat.binary {
                continue;
            }
            let sides = crate::git::load_worktree_sides(root, Path::new(&stat.path), stat.side)
                .unwrap_or_else(|err| panic!("{}: {err}", stat.path));
            if sides.binary {
                continue;
            }
            assert_eq!(
                super::text_line_changes(sides.old_text.as_deref(), sides.new_text.as_deref()),
                (stat.added, stat.deleted),
                "{} {:?}",
                stat.path,
                stat.side
            );
        }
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

    /// The title-bar review never opens `.git-mgr`. Status still lists `data/`.
    #[test]
    fn worktree_review_leaves_out_git_mgr() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        commit_file(&repo, "note.txt", "a\nb\n");
        commit_file(&repo, "gone.txt", "z\n");
        commit_file(&repo, "old-name.txt", "same\n");
        let workdir = repo.workdir().expect("workdir");
        std::fs::create_dir_all(workdir.join(".git-mgr/data")).expect("data dir");
        std::fs::create_dir_all(workdir.join(".git-mgr/github")).expect("cache dir");
        commit_file(&repo, ".git-mgr/data/keep.txt", "old\n");
        std::fs::write(workdir.join("note.txt"), "a\nC\n").expect("edit");
        std::fs::write(workdir.join(".git-mgr/data/keep.txt"), "old\nnew\n").expect("data");
        std::fs::write(workdir.join(".git-mgr/github/cache.json"), "GITHUBCACHE\n").expect("cache");
        std::fs::write(workdir.join(".git-mgr/library.json"), "LIBRARY\n").expect("library");
        std::fs::remove_file(workdir.join("gone.txt")).expect("delete");
        std::fs::rename(workdir.join("old-name.txt"), workdir.join("new-name.txt"))
            .expect("rename");
        let mut index = repo.index().expect("index");
        index
            .remove_path(Path::new("old-name.txt"))
            .expect("unstage old");
        index
            .add_path(Path::new("new-name.txt"))
            .expect("stage new");
        index.write().expect("index write");
        crate::worktree::mgr_track::flip(tmp.path()).expect("tracking");

        let status = crate::git::load_status(tmp.path()).expect("status");
        assert!(
            status
                .entries
                .iter()
                .any(|entry| entry.path == ".git-mgr/data/keep.txt"),
            "status still lists .git-mgr/data"
        );
        assert!(
            status
                .entries
                .iter()
                .all(|entry| !entry.path.starts_with(".git-mgr/github")),
            "status already hides the app cache"
        );
        let stats = change_line_stats(tmp.path(), &status.entries).expect("stats");
        let data = stats
            .iter()
            .find(|stat| stat.path == ".git-mgr/data/keep.txt" && stat.side == StatusSide::Unstaged)
            .expect("unstaged data line count");
        assert_eq!((data.added, data.deleted), (1, 0));

        // The cache is unreadable. The review must not open it.
        let cache = workdir.join(".git-mgr/github/cache.json");
        let mut perms = std::fs::metadata(&cache).expect("cache meta").permissions();
        perms.set_mode(0o000);
        std::fs::set_permissions(&cache, perms).expect("hide cache");

        let review = worktree_review(tmp.path(), &status.entries).expect("review");
        let paths = review
            .files
            .iter()
            .map(|file| file.path.as_str())
            .collect::<Vec<_>>();
        assert!(
            paths.iter().all(|path| !path.starts_with(".git-mgr")),
            "review paths {paths:?}"
        );
        assert!(!review.diff_text.contains(".git-mgr"));
        assert!(!review.diff_text.contains("GITHUBCACHE"));
        assert!(!review.diff_text.contains("LIBRARY"));
        let note = review
            .files
            .iter()
            .find(|file| file.path == "note.txt")
            .expect("source file");
        assert_eq!((note.added, note.deleted), (1, 1));
        assert!(
            paths.contains(&"gone.txt"),
            "a deleted source file stays in the review"
        );
        assert!(
            paths.contains(&"new-name.txt") || paths.contains(&"old-name.txt"),
            "a renamed source file stays in the review: {paths:?}"
        );
    }

    #[test]
    fn worktree_review_is_empty_when_only_git_mgr_changed() {
        let tmp = tempfile::tempdir().expect("temp");
        let repo = init_repo(tmp.path());
        commit_file(&repo, "note.txt", "a\n");
        let workdir = repo.workdir().expect("workdir");
        std::fs::create_dir_all(workdir.join(".git-mgr/data")).expect("data dir");
        std::fs::create_dir_all(workdir.join(".git-mgr/github")).expect("cache dir");
        commit_file(&repo, ".git-mgr/data/keep.txt", "old\n");
        std::fs::write(workdir.join(".git-mgr/data/keep.txt"), "old\nnew\n").expect("data");
        std::fs::write(workdir.join(".git-mgr/github/cache.json"), "GITHUBCACHE\n").expect("cache");
        crate::worktree::mgr_track::flip(tmp.path()).expect("tracking");
        let status = crate::git::load_status(tmp.path()).expect("status");
        assert!(status
            .entries
            .iter()
            .any(|entry| entry.path.starts_with(".git-mgr/data/")));
        let review = worktree_review(tmp.path(), &status.entries).expect("review");
        assert_eq!((review.added, review.deleted), (0, 0));
        assert!(review.files.is_empty());
        assert!(review.diff_text.is_empty());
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
