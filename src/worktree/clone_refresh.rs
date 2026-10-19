//! Clone step 9b: refresh `.git-mgr/data/clone.json` around Pull on a
//! linked clone (clone doc L83/L84/L90, build order R9.3/R9.5-R9.7).
//!
//! The About text and stars are fetched before the merge. A linked clone
//! moves onto the source commits when its own commits are only clone
//! metadata, and replays project commits onto that tip when the replay is
//! clean. A clean merge still takes the refreshed file inside its own merge
//! commit (the fold). A fast-forward, or a Pull that brought nothing new,
//! gets one automatic commit on top when the data changed. When the source
//! tip does not contain the existing record, that record is committed again
//! so the clone stays linked. Stars never appear in a message. A dirty
//! clone.json is the user's, so it is left alone (BUG-20).

use std::path::Path;

use crate::git::{
    commit_mgr_data_paths, continue_pull, fetch_and_continue_pull, fetch_and_pull_upstream,
    fetch_remote, open_repository, pull_upstream, pull_with_choices, ContinuePull,
    HttpsPlaintextAuth, MgrCommitMessage, MgrCommitOutcome, MgrCommitWait, PullError, PullResult,
    StagedChoice, GENERATED_BY_TRAILER,
};
use crate::github::{anonymous_about, AnonymousLookup, GithubRepoRef};

use super::clone_record::{write_clone_json, CloneRecord, CLONE_JSON_REL};

/// What the refresh did after Pull.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RefreshOutcome {
    /// About and stars match clone.json. No commit; only the Pull ran.
    Unchanged,
    /// Nothing to refresh: no linked clone.json, GitHub did not answer,
    /// clone.json has the user's own change, or Pull left conflicts.
    Skipped,
    /// The refreshed clone.json went into the new merge commit.
    Folded(git2::Oid),
    /// One automatic commit on top (fast-forward or nothing pulled).
    Committed(git2::Oid),
    /// The automatic commit waits (identity, lock, ...).
    Wait(MgrCommitWait),
}

/// Pull, then refresh clone.json (L83/L84).
pub fn pull_and_refresh(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(PullResult, RefreshOutcome), PullError> {
    refresh_around(workdir, lookup, pull_upstream)
}

/// The R9.4 Pull with one answer per overlapping path (staged choice),
/// already fetched. A linked clone refreshes and records it, as Pull does.
pub fn pull_with_choices_and_refresh(
    workdir: &Path,
    choices: &[(String, StagedChoice)],
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<PullResult, PullError> {
    let pull = |path: &Path| pull_with_choices(path, choices);
    let Some(record) = committed_record(workdir) else {
        return pull(workdir);
    };
    let (pulled, outcome) = refresh_around(workdir, lookup, pull)?;
    record_pull_update(workdir, &record.source, &outcome);
    Ok(pulled)
}

/// Fetch About first, run `pull`, then fold or commit the refresh (L84).
fn refresh_around(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
    pull: impl FnOnce(&Path) -> Result<PullResult, PullError>,
) -> Result<(PullResult, RefreshOutcome), PullError> {
    let (before, fresh) = pre_pull_state(workdir, lookup)?;
    let pulled = pull(workdir)?;
    if pulled == PullResult::Conflicts {
        return Ok((pulled, RefreshOutcome::Skipped));
    }
    let merged = pulled == PullResult::Merged;
    Ok((pulled, finish(workdir, fresh, before, merged)?))
}

/// [`continue_pull`] after the user committed a resolution, then the
/// refresh as a silent automatic commit (L84).
pub fn continue_pull_and_refresh(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(ContinuePull, RefreshOutcome), PullError> {
    let (before, fresh) = pre_pull_state(workdir, lookup)?;
    let pulled = continue_pull(workdir)?;
    let merged = match pulled {
        ContinuePull::Conflicts => return Ok((pulled, RefreshOutcome::Skipped)),
        ContinuePull::Pulled(result) => result == PullResult::Merged,
        ContinuePull::Current => false,
    };
    Ok((pulled, finish(workdir, fresh, before, merged)?))
}

/// The L90 pull commit: names the file and why, says it is a pull
/// byproduct, and leaves stars out.
#[must_use]
pub fn pull_refresh_message(source: &GithubRepoRef) -> MgrCommitMessage {
    MgrCommitMessage {
        subject: "chore(git-mgr): refresh the clone data after pull".to_string(),
        purpose: format!(
            "Automated commit made by Git Manager as a byproduct of pulling from \
             github.com/{}. It refreshes the About text and other clone data in \
             .git-mgr/data/clone.json.",
            source.slug()
        ),
    }
}

/// The paragraph a folded merge commit gains. No stars.
#[must_use]
pub fn fold_note(source: &GithubRepoRef) -> String {
    format!(
        "Git Manager refreshed {CLONE_JSON_REL} from github.com/{} as a pull\nbyproduct.\n\n{GENERATED_BY_TRAILER}\n",
        source.slug()
    )
}

/// Open the repository once before `pull` to read `HEAD`, the committed
/// `clone.json` record, and whether `clone.json` is clean, then fetch About
/// and stars from GitHub when eligible.
fn pre_pull_state(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(git2::Oid, Option<CloneRecord>), PullError> {
    let repo = open_repository(workdir)?;
    let before = head_oid_in(&repo)?;
    let clean_record = committed_record_in(&repo).filter(|_| !clone_json_dirty_in(&repo));
    drop(repo);
    let fresh = clean_record.and_then(|old| {
        let (Some(about), Some(stars)) = anonymous_about(lookup, &old.source) else {
            return None;
        };
        Some(CloneRecord {
            about: Some(about),
            stars: Some(stars),
            ..old
        })
    });
    Ok((before, fresh))
}

/// Refresh/Pull with a fetch. A linked clone fetches
/// first, then runs [`pull_and_refresh`] and records that a pull update
/// ran (L90). Any other repository takes the plain fetch and Pull.
pub fn fetch_and_pull_and_refresh(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<PullResult, PullError> {
    let Some(record) = committed_record(workdir) else {
        return fetch_and_pull_upstream(workdir, remote, https_auth);
    };
    fetch_remote(workdir, remote, None)?;
    let (pulled, outcome) = pull_and_refresh(workdir, lookup)?;
    record_pull_update(workdir, &record.source, &outcome);
    Ok(pulled)
}

/// [`fetch_and_pull_and_refresh`] after a committed resolution: fetch,
/// then [`continue_pull_and_refresh`] on a linked clone.
pub fn fetch_and_continue_pull_and_refresh(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<ContinuePull, PullError> {
    let Some(record) = committed_record(workdir) else {
        return fetch_and_continue_pull(workdir, remote, https_auth);
    };
    fetch_remote(workdir, remote, None)?;
    let (pulled, outcome) = continue_pull_and_refresh(workdir, lookup)?;
    record_pull_update(workdir, &record.source, &outcome);
    Ok(pulled)
}

/// Repository-private log of pull updates on a linked clone (L90). It
/// lives under `.git/`, so it is never committed or pushed.
pub const PULL_UPDATE_LOG_REL: &str = "git-manager/pull-updates.log";
/// Lines kept in the pull-update log; older lines are dropped.
const PULL_UPDATE_LOG_KEEP: usize = 200;

/// One log line: when, from where, and what the refresh did. No stars.
#[must_use]
pub fn pull_update_line(when: &str, source: &GithubRepoRef, outcome: &RefreshOutcome) -> String {
    let what = match outcome {
        RefreshOutcome::Unchanged => "clone data unchanged, no commit".to_string(),
        RefreshOutcome::Skipped => "clone data not refreshed".to_string(),
        RefreshOutcome::Folded(oid) => format!("clone data folded into merge {oid:.7}"),
        RefreshOutcome::Committed(oid) => format!("clone data committed as {oid:.7}"),
        RefreshOutcome::Wait(_) => "clone data commit waiting".to_string(),
    };
    format!(
        "{when} pull update ran from github.com/{}: {what}",
        source.slug()
    )
}

/// Append one line to the pull-update log. A write failure is ignored:
/// the record never blocks or fails a Pull.
fn record_pull_update(workdir: &Path, source: &GithubRepoRef, outcome: &RefreshOutcome) {
    let Ok(repo) = open_repository(workdir) else {
        return;
    };
    let when = glib::DateTime::now_local()
        .ok()
        .and_then(|now| now.format_iso8601().ok())
        .map(|text| text.to_string())
        .unwrap_or_default();
    let path = repo.path().join(PULL_UPDATE_LOG_REL);
    let old = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> = old.lines().collect();
    let line = pull_update_line(&when, source, outcome);
    lines.push(&line);
    let start = lines.len().saturating_sub(PULL_UPDATE_LOG_KEEP);
    let mut body = lines[start..].join("\n");
    body.push('\n');
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    let _ = std::fs::write(&path, body);
}

fn finish(
    workdir: &Path,
    fresh: Option<CloneRecord>,
    before: git2::Oid,
    merged: bool,
) -> Result<RefreshOutcome, PullError> {
    let Some(fresh) = fresh else {
        return preserve_linked_record(workdir, before);
    };
    let io = |err: std::io::Error| git2::Error::from_str(&err.to_string());
    let repo = open_repository(workdir)?;
    // R9.6: compare records, not bytes, so key order or spacing is no change.
    if committed_record_in(&repo).is_some_and(|now| now == fresh) {
        return Ok(RefreshOutcome::Unchanged);
    }
    if merged && head_oid_in(&repo)? != before {
        write_clone_json(workdir, &fresh).map_err(io)?;
        return Ok(RefreshOutcome::Folded(fold_in(&repo, &fresh)?));
    }
    if repo.index()?.has_conflicts() {
        return Ok(RefreshOutcome::Wait(crate::git::MgrCommitWait::Conflicts));
    }
    drop(repo);
    write_clone_json(workdir, &fresh).map_err(io)?;
    let message = pull_refresh_message(&fresh.source);
    Ok(
        match commit_mgr_data_paths(workdir, &[CLONE_JSON_REL], &message)? {
            MgrCommitOutcome::Committed(oid) => RefreshOutcome::Committed(oid),
            MgrCommitOutcome::Nothing => RefreshOutcome::Unchanged,
            MgrCommitOutcome::Wait(wait) => RefreshOutcome::Wait(wait),
        },
    )
}

/// Put the pre-pull clone record back on HEAD when the branch moved onto a
/// source tip that does not contain it. GitHub supplied no new About text,
/// so the outcome stays [`RefreshOutcome::Skipped`].
fn preserve_linked_record(workdir: &Path, before: git2::Oid) -> Result<RefreshOutcome, PullError> {
    let io = |err: std::io::Error| git2::Error::from_str(&err.to_string());
    let repo = open_repository(workdir)?;
    // A missing file is the source tip, which does not carry the record.
    // A status entry means the user edited it, so leave that edit alone.
    if repo
        .status_file(Path::new(CLONE_JSON_REL))
        .is_ok_and(|status| !status.is_empty())
    {
        return Ok(RefreshOutcome::Skipped);
    }
    let Some(old) = record_at(&repo, before) else {
        return Ok(RefreshOutcome::Skipped);
    };
    if committed_record_in(&repo).as_ref() == Some(&old) {
        return Ok(RefreshOutcome::Skipped);
    }
    drop(repo);
    write_clone_json(workdir, &old).map_err(io)?;
    let message = crate::worktree::clone_record::clone_record_message(&old.source);
    match commit_mgr_data_paths(workdir, &[CLONE_JSON_REL], &message)? {
        MgrCommitOutcome::Wait(wait) => Ok(RefreshOutcome::Wait(wait)),
        MgrCommitOutcome::Committed(_) | MgrCommitOutcome::Nothing => Ok(RefreshOutcome::Skipped),
    }
}

fn record_at(repo: &git2::Repository, oid: git2::Oid) -> Option<CloneRecord> {
    let commit = repo.find_commit(oid).ok()?;
    let entry = commit
        .tree()
        .ok()?
        .get_path(Path::new(CLONE_JSON_REL))
        .ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    CloneRecord::parse_linked(std::str::from_utf8(blob.content()).ok()?)
}

/// Rewrite the new merge commit with the refreshed clone.json: HEAD's tree
/// plus that one blob (R9.3), the same parents, and the fold note. The
/// user's staged set is not read, so it stays staged and out of the merge.
fn fold_in(repo: &git2::Repository, fresh: &CloneRecord) -> Result<git2::Oid, git2::Error> {
    let head = repo.head()?.peel_to_commit()?;
    let blob = repo.blob(fresh.body().as_bytes())?;
    let mut update = git2::build::TreeUpdateBuilder::new();
    update.upsert(CLONE_JSON_REL, blob, git2::FileMode::Blob);
    let base = head.tree()?;
    let tree = repo.find_tree(update.create_updated(repo, &base)?)?;
    let message = format!(
        "{}\n\n{}",
        head.message().unwrap_or_default().trim_end(),
        fold_note(&fresh.source)
    );
    let oid = head.amend(Some("HEAD"), None, None, None, Some(&message), Some(&tree))?;
    let mut index = repo.index()?;
    index.add_path(Path::new(CLONE_JSON_REL))?;
    index.write()?;
    Ok(oid)
}

#[cfg(test)]
fn head_oid(workdir: &Path) -> Result<git2::Oid, git2::Error> {
    let repo = open_repository(workdir)?;
    head_oid_in(&repo)
}

fn head_oid_in(repo: &git2::Repository) -> Result<git2::Oid, git2::Error> {
    let oid = repo.head()?.peel_to_commit()?.id();
    Ok(oid)
}

fn committed_record(workdir: &Path) -> Option<CloneRecord> {
    let repo = open_repository(workdir).ok()?;
    committed_record_in(&repo)
}

fn committed_record_in(repo: &git2::Repository) -> Option<CloneRecord> {
    let tree = repo.head().ok()?.peel_to_tree().ok()?;
    let entry = tree.get_path(Path::new(CLONE_JSON_REL)).ok()?;
    let blob = repo.find_blob(entry.id()).ok()?;
    CloneRecord::parse_linked(std::str::from_utf8(blob.content()).ok()?)
}

/// clone.json differs from HEAD in the index or the worktree.
fn clone_json_dirty_in(repo: &git2::Repository) -> bool {
    repo.status_file(Path::new(CLONE_JSON_REL))
        .map_or(true, |status| !status.is_empty())
}

#[cfg(test)]
#[path = "clone_refresh_pull_route_tests.rs"]
mod pull_route_tests;
#[cfg(test)]
#[path = "clone_refresh_tests.rs"]
mod tests;
