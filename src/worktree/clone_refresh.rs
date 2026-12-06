//! Refresh private linked-clone metadata after an explicit Pull.

use std::path::Path;

use crate::git::{
    fetch_and_continue_pull, fetch_and_pull_upstream, open_repository, pull_with_choices,
    ContinuePull, HttpsPlaintextAuth, PullError, PullResult, StagedChoice,
};
use crate::github::{anonymous_about, AnonymousLookup, GithubRepoRef};

use super::clone_record::CloneRecord;

#[cfg(test)]
thread_local! {
    pub(super) static PULL_SEQUENCE_LOCK_PROBE: std::cell::RefCell<Option<Box<dyn FnMut(&str)>>> =
        std::cell::RefCell::new(None);
}

#[cfg(test)]
fn pull_sequence_lock_probe(stage: &str) {
    PULL_SEQUENCE_LOCK_PROBE.with(|probe| {
        if let Some(probe) = probe.borrow_mut().as_mut() {
            probe(stage);
        }
    });
}

/// What the refresh did after Pull.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum RefreshOutcome {
    /// About and stars match clone.json. No commit; only the Pull ran.
    Unchanged,
    /// Nothing to refresh, the lookup failed, or Pull left conflicts.
    Skipped,
    /// About and stars were updated in local private state.
    Updated,
}

/// Already-fetched Pull entry for regression tests; production fetches first.
#[cfg(test)]
pub fn pull_and_refresh(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(PullResult, RefreshOutcome), PullError> {
    crate::git::with_pull_lock(workdir, || {
        refresh_around(workdir, lookup, crate::git::pull_upstream)
    })
}

/// The R9.4 Pull with one answer per overlapping path (staged choice),
/// already fetched. A linked clone refreshes and records it, as Pull does.
pub fn pull_with_choices_and_refresh(
    workdir: &Path,
    choices: &[(String, StagedChoice)],
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<PullResult, PullError> {
    crate::git::with_pull_lock(workdir, || {
        let pull = |path: &Path| pull_with_choices(path, choices);
        let Some(record) = committed_record(workdir) else {
            return pull(workdir);
        };
        let (pulled, outcome) = refresh_around(workdir, lookup, pull)?;
        record_pull_update(workdir, &record.source, &outcome);
        Ok(pulled)
    })
}

/// Fetch About first, run Pull, then refresh local metadata.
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

/// Already-fetched continuation for regression tests.
#[cfg(test)]
pub fn continue_pull_and_refresh(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(ContinuePull, RefreshOutcome), PullError> {
    continue_pull_and_refresh_with_fetch(workdir, lookup, None)
}

fn continue_pull_and_refresh_with_fetch(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
    observation: Option<&crate::git::FetchObservation>,
) -> Result<(ContinuePull, RefreshOutcome), PullError> {
    crate::git::with_pull_lock(workdir, || {
        let (before, fresh) = pre_pull_state(workdir, lookup)?;
        let pulled = crate::git::continue_pull_with_fetch(workdir, observation)?;
        let merged = match pulled {
            ContinuePull::Conflicts => return Ok((pulled, RefreshOutcome::Skipped)),
            ContinuePull::Pulled(result) => result == PullResult::Merged,
            ContinuePull::Current => false,
        };
        Ok((pulled, finish(workdir, fresh, before, merged)?))
    })
}

/// Preserve legacy state and fetch About and stars when eligible.
fn pre_pull_state(
    workdir: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(git2::Oid, Option<CloneRecord>), PullError> {
    super::clone_record::require_source_updates_allowed(workdir)?;
    crate::git::check_repair_for_pull(workdir)?;
    let repo = open_repository(workdir)?;
    crate::git::require_no_repair_journal(&repo)?;
    let before = head_oid_in(&repo)?;
    let clean_record = super::clone_record::ensure_local_clone_state(workdir)?
        .and_then(|state| state.linked.then_some(state.record));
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

/// Fetch and return a verified source-update preview for a linked clone.
/// Other repositories take the ordinary fetch and Pull route.
pub fn fetch_and_pull_and_refresh(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<PullResult, PullError> {
    crate::git::with_pull_lock(workdir, || {
        fetch_and_pull_and_refresh_locked(workdir, remote, https_auth, lookup)
    })
}

fn fetch_and_pull_and_refresh_locked(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<PullResult, PullError> {
    crate::git::check_repair_for_pull(workdir)?;
    let Some(record) = committed_record(workdir) else {
        return fetch_and_pull_upstream(workdir, remote, https_auth);
    };
    let mut observation = crate::git::fetch_for_pull(workdir, remote, https_auth)?;
    #[cfg(test)]
    pull_sequence_lock_probe("after-fetch");
    if let Some(observation) = observation.as_ref() {
        if crate::git::source_update_is_current(workdir, observation)? {
            return Ok(PullResult::FastForward);
        }
    }
    corroborate_fetch_source_tip(&mut observation, &record.source, lookup)?;
    if let Some(state) = super::clone_record::read_clone_state_checked(workdir)? {
        if state.linked {
            let observation = observation.as_ref().ok_or_else(|| {
                git2::Error::from_str(
                    "source-tip evidence is unavailable; no clone files were replaced",
                )
            })?;
            return match crate::git::preview_source_update(workdir, observation)? {
                Some(plan) => Err(PullError::SourceUpdate(Box::new(plan))),
                None => Ok(PullResult::FastForward),
            };
        }
    }
    let (pulled, outcome) = refresh_around(workdir, lookup, |path| {
        crate::git::pull_upstream_with_fetch(path, observation.as_ref())
    })?;
    #[cfg(test)]
    pull_sequence_lock_probe("after-refresh");
    record_pull_update(workdir, &record.source, &outcome);
    Ok(pulled)
}

/// Fetch after a committed resolution, or preview a linked source update.
pub fn fetch_and_continue_pull_and_refresh(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<ContinuePull, PullError> {
    crate::git::with_pull_lock(workdir, || {
        fetch_and_continue_pull_and_refresh_locked(workdir, remote, https_auth, lookup)
    })
}

fn fetch_and_continue_pull_and_refresh_locked(
    workdir: &Path,
    remote: &str,
    https_auth: Option<&HttpsPlaintextAuth>,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<ContinuePull, PullError> {
    crate::git::check_repair_for_pull(workdir)?;
    let Some(record) = committed_record(workdir) else {
        return fetch_and_continue_pull(workdir, remote, https_auth);
    };
    let mut observation = crate::git::fetch_for_pull(workdir, remote, https_auth)?;
    #[cfg(test)]
    pull_sequence_lock_probe("after-fetch");
    if let Some(observation) = observation.as_ref() {
        if crate::git::source_update_is_current(workdir, observation)? {
            return Ok(ContinuePull::Current);
        }
    }
    corroborate_fetch_source_tip(&mut observation, &record.source, lookup)?;
    if super::clone_record::read_clone_state_checked(workdir)?.is_some_and(|s| s.linked) {
        let observation = observation.as_ref().ok_or_else(|| {
            git2::Error::from_str(
                "source-tip evidence is unavailable; no clone files were replaced",
            )
        })?;
        return match crate::git::preview_source_update(workdir, observation)? {
            Some(plan) => Err(PullError::SourceUpdate(Box::new(plan))),
            None => Ok(ContinuePull::Current),
        };
    }
    let (pulled, outcome) =
        continue_pull_and_refresh_with_fetch(workdir, lookup, observation.as_ref())?;
    #[cfg(test)]
    pull_sequence_lock_probe("after-refresh");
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
        RefreshOutcome::Updated => "local clone data refreshed".to_string(),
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
    _before: git2::Oid,
    _merged: bool,
) -> Result<RefreshOutcome, PullError> {
    let Some(fresh) = fresh else {
        return Ok(RefreshOutcome::Skipped);
    };
    let current = super::clone_record::read_clone_state_checked(workdir)?;
    if current.as_ref().is_some_and(|state| state.record == fresh) {
        return Ok(RefreshOutcome::Unchanged);
    }
    let Some(mut current) =
        current.filter(|state| state.linked && state.record.source == fresh.source)
    else {
        return Ok(RefreshOutcome::Skipped);
    };
    current.record = fresh;
    super::clone_record::write_private_state(workdir, &current)
        .map_err(|err| git2::Error::from_str(&err.to_string()))?;
    Ok(RefreshOutcome::Updated)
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
    super::clone_record::read_clone_state(workdir)
        .and_then(|state| state.linked.then_some(state.record))
}

fn corroborate_fetch_source_tip(
    observation: &mut Option<crate::git::FetchObservation>,
    source: &GithubRepoRef,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> Result<(), PullError> {
    let Some(observation) = observation.as_mut() else {
        return Err(PullError::SourceVerification(
            "The fetch did not provide source-tip evidence. Check the source branch and fetch configuration, then try again.".into(),
        ));
    };
    let source_tip =
        crate::github::github_branch_ref_tip_checked(lookup, source, observation.source_ref())
            .map_err(|err| PullError::SourceVerification(err.to_string()))?;
    if !observation.confirm_github_source_tip(source_tip) {
        return Err(PullError::SourceVerification(
            "The source branch tip differs between the fetch and GitHub verification. \
             It may have changed during the request. Refresh and review again."
                .into(),
        ));
    }
    Ok(())
}

#[cfg(test)]
#[path = "clone_refresh_pull_route_tests.rs"]
mod pull_route_tests;
#[cfg(test)]
#[path = "clone_refresh_tests.rs"]
mod tests;
