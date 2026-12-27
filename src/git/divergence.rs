//! Read-only inspection of local commits when a linked Pull diverges.

use git2::{DiffFormat, DiffOptions, Oid, Repository, Sort};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

const MAX_COMMITS: usize = 64;
const MAX_PATCH_BYTES: usize = 64 * 1024;
const MAX_TOTAL_PATCH_BYTES: usize = 256 * 1024;
const MAX_PARENTS: usize = 8;
const MAX_PATHS: usize = 128;
const MAX_PATH_BYTES: usize = 512;
const MAX_BACKUP_OBJECTS: usize = 1_000_000;
const MAX_REPAIR_FILE_BYTES: u64 = 64 * 1024 * 1024;
const MAX_REPAIR_TOTAL_BYTES: u64 = 512 * 1024 * 1024;
const MAX_REPAIR_ENTRIES: usize = 16_384;
const REPAIR_JOURNAL: &str = "git-manager/repair-journal.json";

pub(crate) fn repair_pending_message(repo: &Repository) -> Result<Option<String>, git2::Error> {
    crate::worktree::clone_record::validate_private_dir(repo.path())
        .map_err(|err| git2::Error::from_str(&format!("cannot inspect repair state: {err}")))?;
    let source_marker = repo
        .path()
        .join("git-manager")
        .join(super::source_update::PENDING);
    match std::fs::symlink_metadata(&source_marker) {
        Ok(_) => return Ok(Some(format!(
            "Unfinished source update at {}. Preserve the repository, this marker and source-backup-* directories. Inspect manifest.json, original-index, original-clone.json, disk/ and staged/ in the matching backup. Do not retry, reset or delete Git locks without independent inspection.",
            source_marker.display()
        ))),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {},
        Err(err) => return Err(git2::Error::from_str(&format!("cannot inspect source update: {err}"))),
    }
    let marker = repo
        .path()
        .join("git-manager")
        .join(super::repair_journal::V2_DIR);
    match std::fs::symlink_metadata(&marker) {
        Ok(_) => {
            let detail =
                super::repair_journal::inspect_repair_v2_state(repo).unwrap_or_else(|error| error);
            return Ok(Some(format!(
                "unfinished guided repair at {}; preserve all recovery artifacts and repository. {detail}",
                marker.display(),
            )));
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => {
            return Err(git2::Error::from_str(&format!(
                "cannot inspect repair state: {err}"
            )));
        }
    }
    let path = repo.path().join(REPAIR_JOURNAL);
    match std::fs::symlink_metadata(&path) {
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(git2::Error::from_str(&format!(
            "cannot inspect repair state: {err}"
        ))),
        Ok(_) => {
            let detail = match super::repair_journal::inspect_repair_state(repo) {
                Ok(inspection) => inspection.guidance(),
                Err(_) => "cannot safely inspect repair journal; retain all data".to_string(),
            };
            Ok(Some(format!(
                "unfinished guided repair at {}; preserve the journal and repository. {detail}",
                path.display()
            )))
        }
    }
}

pub(crate) fn require_no_repair_journal(repo: &Repository) -> Result<(), git2::Error> {
    match repair_pending_message(repo)? {
        Some(message) => Err(git2::Error::from_str(&message)),
        None => Ok(()),
    }
}

/// A bounded review of the history that Pull refused to change.
#[derive(Clone, Debug)]
pub struct DivergenceReview {
    pub branch: String,
    pub head: Oid,
    pub upstream: Oid,
    pub source: Option<String>,
    pub upstream_ref: Option<String>,
    pub upstream_matches_source: Option<bool>,
    pub fetch_advertisement_matches_tracking: Option<bool>,
    pub commit_trees_match: bool,
    clone_state: Option<crate::worktree::clone_record::CloneState>,
    fetch_observation: Option<Box<super::remote::FetchObservation>>,
    pub preflight_issues: Vec<String>,
    pub commits: Vec<DivergenceCommit>,
    pub incomplete: bool,
    pub legacy_metadata_candidate: bool,
}

impl DivergenceReview {
    /// Recheck preview inputs only; this does not authorize checkout or repair.
    #[allow(dead_code)]
    pub(crate) fn revalidate_preview_inputs(
        &self,
        repo: &Repository,
        lookup: &(impl crate::github::AnonymousLookup + ?Sized),
    ) -> Result<(), git2::Error> {
        let check_local = || -> Result<(), git2::Error> {
            if self.incomplete
                || !self.legacy_metadata_candidate
                || self.upstream_matches_source != Some(true)
                || !legacy_metadata_only(repo, self.head, self.upstream, &self.commits)?
                || !legacy_messages_match(repo, &self.commits, self.clone_state.as_ref())?
            {
                return Err(git2::Error::from_str(
                    "history or clone source is not eligible; review again",
                ));
            }
            require_no_repair_journal(repo)?;
            validate_backup_objects(repo)?;
            let issues = preflight_issues(repo, self.head, self.upstream)?;
            if !issues.is_empty() {
                return Err(git2::Error::from_str(&format!(
                    "repair preview is no longer clear: {}",
                    issues.join("; ")
                )));
            }
            Ok(())
        };
        check_local()?;
        if !self.revalidate_fetch_source_tip(repo, lookup) {
            return Err(git2::Error::from_str(
                "source tip or fetch context changed; review again",
            ));
        }
        check_local()
    }

    /// Recheck fetched-tip evidence only; this does not authorize a repair.
    #[allow(dead_code)]
    pub(crate) fn revalidate_fetch_source_tip(
        &self,
        repo: &Repository,
        lookup: &(impl crate::github::AnonymousLookup + ?Sized),
    ) -> bool {
        let Some(observation) = &self.fetch_observation else {
            return false;
        };
        let Some(state) = &self.clone_state else {
            return false;
        };
        let matches_local = || {
            observation.matches_tracking(repo, &self.branch, self.upstream) == Some(true)
                && super::remote::upstream_tracking_oid(repo, &self.branch).ok()
                    == Some(Some(self.upstream))
                && repo.workdir().is_some_and(|workdir| {
                    crate::worktree::clone_record::read_clone_state_checked(workdir)
                        .is_ok_and(|current| current.as_ref() == Some(state))
                })
        };
        if !state.linked || !matches_local() {
            return false;
        }
        crate::github::github_branch_ref_tip(lookup, &state.record.source, observation.source_ref())
            == Some(self.upstream)
            && matches_local()
    }
}

/// One local-only commit and its actual diff against each parent.
#[derive(Clone, Debug)]
pub struct DivergenceCommit {
    pub oid: Oid,
    pub subject: String,
    pub legacy_signature: bool,
    pub patch: String,
    pub incomplete: bool,
    pub paths: Vec<String>,
}

pub fn create_divergence_backup(
    workdir: &Path,
    review: &DivergenceReview,
) -> Result<String, git2::Error> {
    super::with_worktree_operation(workdir, "save divergence backup", || {
        create_divergence_backup_locked(workdir, review)
    })
}

fn create_divergence_backup_locked(
    workdir: &Path,
    review: &DivergenceReview,
) -> Result<String, git2::Error> {
    let repo = super::open_repository(workdir)?;
    require_no_repair_journal(&repo)?;
    validate_backup_objects(&repo)?;
    let state = crate::worktree::clone_record::read_clone_state_checked(workdir)?;
    if state != review.clone_state || !state.as_ref().is_some_and(|state| state.linked) {
        return Err(git2::Error::from_str("clone state changed; review again"));
    }
    let head = repo.head()?;
    if repo.head_detached()?
        || head.shorthand() != Some(review.branch.as_str())
        || head.target() != Some(review.head)
        || configured_upstream_ref(&repo, &review.branch)? != review.upstream_ref
        || super::remote::upstream_tracking_oid(&repo, &review.branch)? != Some(review.upstream)
    {
        return Err(git2::Error::from_str(
            "branch or upstream changed; review again",
        ));
    }
    verify_backup_history(&repo, review.head)?;
    let refs = repo.path().join("refs");
    let manager = refs.join("git-manager");
    let backups = manager.join("repair-backups");
    for path in [&refs, &manager, &backups] {
        create_safe_dir(path)?;
    }
    for sequence in 1..=1000 {
        let name = format!("refs/git-manager/repair-backups/{}-{sequence}", review.head);
        match repo.reference(
            &name,
            review.head,
            false,
            "git-manager: preserve before repair",
        ) {
            Ok(reference) => {
                drop(reference);
                let result = (|| {
                    let path = repo.path().join(&name);
                    let meta = std::fs::symlink_metadata(&path)?;
                    if !meta.file_type().is_file() {
                        return Err(std::io::Error::other("backup ref is not a regular file"));
                    }
                    std::fs::File::open(&path)?.sync_all()?;
                    for dir in [&backups, &manager, &refs, repo.path()] {
                        std::fs::File::open(dir)?.sync_all()?;
                    }
                    Ok(())
                })();
                if let Err(err) = result {
                    return Err(git2::Error::from_str(&format!(
                        "backup ref {name} may exist but could not be made durable: {err}"
                    )));
                }
                if repo.refname_to_id(&name)? != review.head {
                    return Err(git2::Error::from_str(&format!(
                        "backup ref {name} changed during verification"
                    )));
                }
                return Ok(name);
            }
            Err(err) if err.code() == git2::ErrorCode::Exists => continue,
            Err(err) => return Err(err),
        }
    }
    Err(git2::Error::from_str(
        "could not find an unused repair backup ref",
    ))
}

pub(crate) fn verify_backup_history(repo: &Repository, head: Oid) -> Result<(), git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.push(head)?;
    let mut seen = HashSet::new();
    for next in walk {
        let oid = next?;
        if seen.len() >= MAX_BACKUP_OBJECTS {
            return Err(git2::Error::from_str("backup history exceeds object limit"));
        }
        seen.insert(oid);
        let commit = repo.find_commit(oid)?;
        let mut trees = vec![commit.tree_id()];
        while let Some(oid) = trees.pop() {
            if seen.contains(&oid) {
                continue;
            }
            if seen.len() >= MAX_BACKUP_OBJECTS {
                return Err(git2::Error::from_str("backup history exceeds object limit"));
            }
            seen.insert(oid);
            let tree = repo.find_tree(oid)?;
            for entry in &tree {
                let oid = entry.id();
                match entry.kind() {
                    Some(git2::ObjectType::Tree) => trees.push(oid),
                    Some(git2::ObjectType::Blob) if !seen.contains(&oid) => {
                        if seen.len() >= MAX_BACKUP_OBJECTS {
                            return Err(git2::Error::from_str(
                                "backup history exceeds object limit",
                            ));
                        }
                        repo.find_blob(oid)?;
                        seen.insert(oid);
                    }
                    Some(git2::ObjectType::Blob) => {}
                    Some(git2::ObjectType::Commit) if entry.filemode() == 0o160000 => {}
                    _ => return Err(git2::Error::from_str("unsupported backup tree entry")),
                }
            }
        }
    }
    Ok(())
}

pub(crate) fn validate_backup_objects(repo: &Repository) -> Result<(), git2::Error> {
    validate_backup_objects_inner(repo, false)
}

/// Same object-store checks as [`validate_backup_objects`], except a recorded
/// history depth may keep the shallow boundary that fetch wrote.
pub(crate) fn validate_backup_objects_allowing_recorded_depth(
    repo: &Repository,
) -> Result<(), git2::Error> {
    validate_backup_objects_inner(repo, true)
}

fn validate_backup_objects_inner(
    repo: &Repository,
    allow_recorded_depth: bool,
) -> Result<(), git2::Error> {
    let unsupported = |name: &str| {
        git2::Error::from_str(&format!(
            "repair backups cannot be archived safely with {name}"
        ))
    };
    if std::env::var_os("GIT_OBJECT_DIRECTORY").is_some()
        || std::env::var_os("GIT_ALTERNATE_OBJECT_DIRECTORIES").is_some()
    {
        return Err(unsupported("external object directories"));
    }
    if repo.is_shallow() && !allow_recorded_depth {
        return Err(unsupported("shallow history"));
    }
    for (path, reason) in [
        ("commondir", "linked worktrees"),
        ("shallow", "shallow history"),
        ("objects/info/alternates", "object alternates"),
        ("objects/info/http-alternates", "object alternates"),
    ] {
        if allow_recorded_depth && path == "shallow" {
            continue;
        }
        match std::fs::symlink_metadata(repo.path().join(path)) {
            Ok(_) => return Err(unsupported(reason)),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
            Err(err) => return Err(git2::Error::from_str(&err.to_string())),
        }
    }
    for path in ["objects", "objects/pack", "objects/info"] {
        match std::fs::symlink_metadata(repo.path().join(path)) {
            Ok(metadata) if metadata.file_type().is_dir() => {}
            Ok(_) => return Err(unsupported("a non-directory object store")),
            Err(err) if err.kind() == std::io::ErrorKind::NotFound && path != "objects" => {}
            Err(err) => return Err(git2::Error::from_str(&err.to_string())),
        }
    }
    let mut directories = vec![repo.path().join("objects")];
    while let Some(dir) = directories.pop() {
        for entry in
            std::fs::read_dir(dir).map_err(|err| git2::Error::from_str(&err.to_string()))?
        {
            let entry = entry.map_err(|err| git2::Error::from_str(&err.to_string()))?;
            let kind = entry
                .file_type()
                .map_err(|err| git2::Error::from_str(&err.to_string()))?;
            if kind.is_dir() {
                directories.push(entry.path());
            } else if !kind.is_file() {
                return Err(unsupported("non-regular object-store entries"));
            }
        }
    }
    match std::fs::read_dir(repo.path().join("objects/pack")) {
        Ok(entries) => {
            for entry in entries {
                let entry = entry.map_err(|err| git2::Error::from_str(&err.to_string()))?;
                if entry.file_name().to_string_lossy().ends_with(".promisor") {
                    return Err(unsupported("promisor objects"));
                }
            }
        }
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
        Err(err) => return Err(git2::Error::from_str(&err.to_string())),
    }
    Ok(())
}

fn create_safe_dir(path: &Path) -> Result<(), git2::Error> {
    match std::fs::create_dir(path) {
        Ok(()) => {}
        Err(err) if err.kind() == std::io::ErrorKind::AlreadyExists => {}
        Err(err) => return Err(git2::Error::from_str(&err.to_string())),
    }
    let metadata =
        std::fs::symlink_metadata(path).map_err(|err| git2::Error::from_str(&err.to_string()))?;
    if !metadata.file_type().is_dir() {
        return Err(git2::Error::from_str("unsafe repair backup directory"));
    }
    Ok(())
}

pub(super) fn inspect(
    repo: &Repository,
    branch: &str,
    head: Oid,
    upstream: Oid,
    observation: Option<&super::remote::FetchObservation>,
) -> Result<DivergenceReview, git2::Error> {
    let mut walk = repo.revwalk()?;
    walk.set_sorting(Sort::TOPOLOGICAL | Sort::TIME)?;
    walk.push(head)?;
    walk.hide(upstream)?;
    let mut commits = Vec::new();
    let mut incomplete = repo.is_shallow();
    let mut total_patch_bytes: usize = 0;
    for next in walk {
        let oid = next?;
        if commits.len() == MAX_COMMITS {
            incomplete = true;
            break;
        }
        let commit = repo.find_commit(oid)?;
        let tree = commit.tree()?;
        let mut patch = String::new();
        let mut paths = BTreeSet::new();
        let mut truncated = commit.parent_count() > MAX_PARENTS;
        let patch_limit =
            MAX_PATCH_BYTES.min(MAX_TOTAL_PATCH_BYTES.saturating_sub(total_patch_bytes));
        for parent_index in 0..commit.parent_count().min(MAX_PARENTS) {
            let parent = commit.parent(parent_index)?;
            if commit.parent_count() > 1 {
                let heading = format!("\nAgainst parent {}:\n", parent.id());
                if patch.len().saturating_add(heading.len()) <= patch_limit {
                    patch.push_str(&heading);
                } else {
                    truncated = true;
                }
            }
            let parent_tree = parent.tree()?;
            let mut options = DiffOptions::new();
            options.max_size(MAX_PATCH_BYTES as i64);
            let diff =
                repo.diff_tree_to_tree(Some(&parent_tree), Some(&tree), Some(&mut options))?;
            for delta in diff.deltas() {
                for path in [delta.old_file().path(), delta.new_file().path()]
                    .into_iter()
                    .flatten()
                {
                    let Some(path) = path.to_str() else {
                        truncated = true;
                        continue;
                    };
                    if path.len() > MAX_PATH_BYTES {
                        truncated = true;
                    } else if !paths.contains(path) {
                        if paths.len() == MAX_PATHS {
                            truncated = true;
                        } else {
                            paths.insert(path.to_string());
                        }
                    }
                }
            }
            diff.print(DiffFormat::Patch, |_delta, _hunk, line| {
                let bytes = line.content();
                if bytes.starts_with(b"Binary files ") || std::str::from_utf8(bytes).is_err() {
                    truncated = true;
                }
                let content = String::from_utf8_lossy(bytes);
                if patch.len().saturating_add(content.len()).saturating_add(1) > patch_limit {
                    truncated = true;
                    return true;
                }
                if matches!(line.origin(), ' ' | '+' | '-') {
                    patch.push(line.origin());
                }
                patch.push_str(&content);
                true
            })?;
        }
        if commit.parent_count() == 0 {
            truncated = true;
        }
        total_patch_bytes += patch.len();
        incomplete |= truncated;
        let subject = commit.summary().unwrap_or("(unreadable subject)");
        let legacy_signature = matches!(
            subject,
            "chore(git-mgr): add Git Manager repository data"
                | "chore(git-mgr): record the clone source"
                | "chore(git-mgr): refresh the clone data after pull"
        ) && commit.message().is_some_and(|message| {
            message
                .lines()
                .any(|line| line == "Generated-by: Git Manager")
        });
        if commit.summary().is_none() {
            truncated = true;
            incomplete = true;
        }
        if subject.chars().count() > 512 {
            truncated = true;
            incomplete = true;
        }
        commits.push(DivergenceCommit {
            oid,
            subject: subject.chars().take(512).collect(),
            legacy_signature,
            patch,
            incomplete: truncated,
            paths: paths.into_iter().collect(),
        });
    }
    let legacy_metadata_candidate =
        !incomplete && legacy_metadata_only(repo, head, upstream, &commits)?;
    let clone_state = repo
        .workdir()
        .map(crate::worktree::clone_record::read_clone_state_checked)
        .transpose()?
        .flatten();
    let source = clone_state
        .as_ref()
        .map(|state| format!("github.com/{}", state.record.source.slug()));
    let upstream_ref = configured_upstream_ref(repo, branch)?;
    let remote_name = match repo.branch_upstream_remote(&format!("refs/heads/{branch}")) {
        Ok(name) => name.as_str().map(str::to_string),
        Err(err) if err.code() == git2::ErrorCode::NotFound => None,
        Err(err) => return Err(err),
    };
    let upstream_matches_source =
        if let (Some(state), Some(remote_name)) = (&clone_state, remote_name) {
            match repo.find_remote(&remote_name) {
                Ok(remote) => remote
                    .url()
                    .map(|url| configured_fetch_url_matches_source(url, &state.record.source)),
                Err(err) if err.code() == git2::ErrorCode::NotFound => None,
                Err(err) => return Err(err),
            }
        } else {
            None
        };
    let preflight_issues = preflight_issues(repo, head, upstream)?;
    let commit_trees_match =
        repo.find_commit(head)?.tree_id() == repo.find_commit(upstream)?.tree_id();
    Ok(DivergenceReview {
        branch: branch.to_string(),
        head,
        upstream,
        source,
        upstream_ref,
        upstream_matches_source,
        fetch_advertisement_matches_tracking: observation
            .and_then(|observation| observation.matches_tracking(repo, branch, upstream)),
        commit_trees_match,
        clone_state,
        fetch_observation: observation.cloned().map(Box::new),
        preflight_issues,
        commits,
        incomplete,
        legacy_metadata_candidate,
    })
}

fn configured_fetch_url_matches_source(url: &str, source: &crate::github::GithubRepoRef) -> bool {
    if !url.to_ascii_lowercase().starts_with("https://github.com/") {
        return false;
    }
    crate::github::parse_clone_url(url).is_ok_and(|remote_source| {
        remote_source.owner.eq_ignore_ascii_case(&source.owner)
            && remote_source.name.eq_ignore_ascii_case(&source.name)
    })
}

fn preflight_issues(
    repo: &Repository,
    head: Oid,
    upstream: Oid,
) -> Result<Vec<String>, git2::Error> {
    let mut issues = Vec::new();
    if repo.is_worktree() {
        issues.push("Git linked worktrees cannot use the repair backup.".to_string());
    }
    if repo.state() != git2::RepositoryState::Clean {
        issues.push("A Git operation is in progress.".to_string());
    }
    let config = repo.config()?;
    match config.get_string("core.autocrlf") {
        Ok(value)
            if !matches!(
                value.to_ascii_lowercase().as_str(),
                "false" | "no" | "off" | "0"
            ) =>
        {
            issues.push("Automatic line-ending conversion is unsupported.".to_string());
        }
        Ok(_) => {}
        Err(err) if err.code() == git2::ErrorCode::NotFound => {}
        Err(err) => return Err(err),
    }
    let index = repo.index()?;
    if !supported_repair_index(repo)? {
        issues.push("The index format or extensions are unsupported.".to_string());
    }
    if index.iter().any(|entry| {
        entry.flags & libgit2_sys::GIT_INDEX_ENTRY_VALID as u16 != 0 || entry.flags_extended != 0
    }) {
        issues.push("The index has unsupported entry flags.".to_string());
    }
    let mut options = git2::StatusOptions::new();
    options
        .include_untracked(false)
        .include_ignored(false)
        .exclude_submodules(false);
    let statuses = repo.statuses(Some(&mut options))?;
    let dirty = git2::Status::INDEX_NEW
        | git2::Status::INDEX_MODIFIED
        | git2::Status::INDEX_DELETED
        | git2::Status::INDEX_RENAMED
        | git2::Status::INDEX_TYPECHANGE
        | git2::Status::WT_MODIFIED
        | git2::Status::WT_DELETED
        | git2::Status::WT_RENAMED
        | git2::Status::WT_TYPECHANGE
        | git2::Status::CONFLICTED;
    if statuses
        .iter()
        .any(|entry| entry.status().intersects(dirty))
    {
        issues.push("There are staged or tracked worktree changes.".to_string());
    } else if !tracked_worktree_matches(repo, &index)? {
        issues.push("Tracked worktree bytes or modes could not be verified.".to_string());
    }
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let old = repo.find_commit(head)?.tree()?;
    let new = repo.find_commit(upstream)?.tree()?;
    if !target_tree_is_readable(repo, &new)? {
        issues.push("The target tree contains unsupported or oversized entries.".to_string());
    }
    let diff = repo.diff_tree_to_tree(Some(&old), Some(&new), None)?;
    let attributes_repo = Repository::open(repo.path())?;
    for (count, delta) in diff.deltas().enumerate() {
        if count >= 4096 {
            issues.push("Checkout path inspection exceeded its limit.".to_string());
            break;
        }
        if [delta.old_file().mode(), delta.new_file().mode()]
            .iter()
            .any(|mode| matches!(mode, git2::FileMode::Link | git2::FileMode::Commit))
        {
            issues.push("Checkout changes a symlink or submodule.".to_string());
        }
        for path in [delta.old_file().path(), delta.new_file().path()]
            .into_iter()
            .flatten()
        {
            if path.file_name() == Some(std::ffi::OsStr::new(".gitattributes")) {
                issues.push("Checkout changes an attributes file.".to_string());
                break;
            }
            let value = attributes_repo.get_attr_bytes(path, "filter", Default::default())?;
            if !matches!(
                git2::AttrValue::from_bytes(value),
                git2::AttrValue::Unspecified | git2::AttrValue::False
            ) {
                issues.push("A checkout path uses a filter attribute.".to_string());
                break;
            }
            for name in ["text", "eol", "crlf", "ident", "working-tree-encoding"] {
                let value = attributes_repo.get_attr_bytes(path, name, Default::default())?;
                if !matches!(
                    git2::AttrValue::from_bytes(value),
                    git2::AttrValue::Unspecified
                ) {
                    issues.push("A checkout path has conversion attributes.".to_string());
                    break;
                }
            }
        }
        if delta.status() != git2::Delta::Added {
            continue;
        }
        let Some(path) = delta.new_file().path() else {
            issues.push("A checkout path could not be inspected.".to_string());
            continue;
        };
        if checkout_collision(workdir, path)? {
            let display = path.to_string_lossy();
            let display = if display.len() <= MAX_PATH_BYTES {
                display.as_ref()
            } else {
                "(path omitted: too long)"
            };
            issues.push(format!(
                "An existing file or unsafe parent causes a checkout collision: {display}"
            ));
            break;
        }
    }
    Ok(issues)
}

pub(super) fn target_tree_is_readable(
    repo: &Repository,
    tree: &git2::Tree<'_>,
) -> Result<bool, git2::Error> {
    let odb = repo.odb()?;
    let mut trees = vec![tree.id()];
    let mut count = 0usize;
    let mut total = 0u64;
    while let Some(oid) = trees.pop() {
        let current = repo.find_tree(oid)?;
        for entry in &current {
            count += 1;
            if count > MAX_REPAIR_ENTRIES {
                return Ok(false);
            }
            match (entry.kind(), entry.filemode()) {
                (Some(git2::ObjectType::Tree), 0o040000) => trees.push(entry.id()),
                (Some(git2::ObjectType::Blob), 0o100644 | 0o100755) => {
                    let (size, kind) = odb.read_header(entry.id())?;
                    if kind != git2::ObjectType::Blob || size as u64 > MAX_REPAIR_FILE_BYTES {
                        return Ok(false);
                    }
                    total = match total.checked_add(size as u64) {
                        Some(total) if total <= MAX_REPAIR_TOTAL_BYTES => total,
                        _ => return Ok(false),
                    };
                    let blob = repo.find_blob(entry.id())?;
                    if Oid::hash_object(git2::ObjectType::Blob, blob.content())? != entry.id() {
                        return Err(git2::Error::from_str("target blob checksum mismatch"));
                    }
                }
                _ => return Ok(false),
            }
        }
    }
    Ok(true)
}

pub(super) fn tracked_worktree_matches(
    repo: &Repository,
    index: &git2::Index,
) -> Result<bool, git2::Error> {
    use std::ffi::{CString, OsStr};
    use std::io::Read;
    use std::os::fd::{AsRawFd, FromRawFd};
    use std::os::unix::ffi::OsStrExt;
    use std::os::unix::fs::{MetadataExt, OpenOptionsExt};

    if index.has_conflicts() {
        return Ok(false);
    }
    let workdir = repo
        .workdir()
        .ok_or_else(|| git2::Error::from_str("bare repository"))?;
    let root = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(workdir)
        .map_err(|err| git2::Error::from_str(&format!("cannot open worktree: {err}")))?;
    let root_metadata = root
        .metadata()
        .map_err(|err| git2::Error::from_str(&format!("cannot inspect worktree: {err}")))?;
    let open_component = |dir: &std::fs::File, name: &OsStr, directory: bool| {
        let name = CString::new(name.as_bytes())
            .map_err(|_| git2::Error::from_str("invalid worktree path"))?;
        let flags = libc::O_RDONLY
            | libc::O_CLOEXEC
            | libc::O_NOFOLLOW
            | libc::O_NONBLOCK
            | if directory { libc::O_DIRECTORY } else { 0 };
        // SAFETY: dir and the NUL-terminated name remain valid for openat.
        let fd = unsafe { libc::openat(dir.as_raw_fd(), name.as_ptr(), flags) };
        if fd < 0 {
            return Err(git2::Error::from_str(&format!(
                "cannot inspect tracked worktree path: {}",
                std::io::Error::last_os_error()
            )));
        }
        // SAFETY: openat returned a new descriptor owned by this File.
        Ok(unsafe { std::fs::File::from_raw_fd(fd) })
    };
    let open_path = |path: &Path| -> Result<std::fs::File, git2::Error> {
        let components: Vec<_> = path.components().collect();
        if components.is_empty()
            || components
                .iter()
                .any(|part| !matches!(part, std::path::Component::Normal(_)))
        {
            return Err(git2::Error::from_str("unsafe tracked worktree path"));
        }
        let mut dir = root
            .try_clone()
            .map_err(|err| git2::Error::from_str(&format!("cannot inspect worktree: {err}")))?;
        for (i, component) in components.iter().enumerate() {
            dir = open_component(&dir, component.as_os_str(), i + 1 != components.len())?;
        }
        Ok(dir)
    };
    let mut total = 0u64;
    for (count, entry) in index.iter().enumerate() {
        if count >= MAX_REPAIR_ENTRIES
            || !matches!(entry.mode, 0o100644 | 0o100755)
            || entry.flags & libgit2_sys::GIT_INDEX_ENTRY_VALID as u16 != 0
            || entry.flags_extended != 0
        {
            return Ok(false);
        }
        let path = Path::new(OsStr::from_bytes(&entry.path));
        let file = open_path(path)?;
        let before = file
            .metadata()
            .map_err(|err| git2::Error::from_str(&format!("cannot inspect tracked file: {err}")))?;
        if !before.is_file()
            || before.nlink() != 1
            || before.len() > MAX_REPAIR_FILE_BYTES
            || (before.mode() & 0o100 != 0) != (entry.mode == 0o100755)
        {
            return Ok(false);
        }
        total = match total.checked_add(before.len()) {
            Some(total) if total <= MAX_REPAIR_TOTAL_BYTES => total,
            _ => return Ok(false),
        };
        let mut bytes = Vec::new();
        (&file)
            .take(MAX_REPAIR_FILE_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|err| git2::Error::from_str(&format!("cannot read tracked file: {err}")))?;
        let after = file
            .metadata()
            .map_err(|err| git2::Error::from_str(&format!("cannot inspect tracked file: {err}")))?;
        let current = open_path(path)?
            .metadata()
            .map_err(|err| git2::Error::from_str(&format!("cannot recheck tracked file: {err}")))?;
        if bytes.len() as u64 != before.len()
            || !super::repair_journal::same_file(&before, &after)
            || !super::repair_journal::same_file(&before, &current)
            || Oid::hash_object(git2::ObjectType::Blob, &bytes)? != entry.id
        {
            return Ok(false);
        }
    }
    let current_root = std::fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_NONBLOCK)
        .open(workdir)
        .and_then(|root| root.metadata())
        .map_err(|err| git2::Error::from_str(&format!("cannot recheck worktree: {err}")))?;
    if root_metadata.dev() != current_root.dev() || root_metadata.ino() != current_root.ino() {
        return Ok(false);
    }
    Ok(true)
}

pub(super) fn supported_repair_index(repo: &Repository) -> Result<bool, git2::Error> {
    if repo.is_worktree() || repo.is_bare() {
        return Ok(false);
    }
    let bytes = super::repair_journal::read_index_for_preview(repo)
        .map_err(|err| git2::Error::from_str(&format!("cannot read index: {err}")))?;
    Ok(supported_repair_index_bytes(&bytes))
}

pub(super) fn supported_repair_index_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 32 || &bytes[..4] != b"DIRC" || bytes[4..8] != 2u32.to_be_bytes() {
        return false;
    }
    let end = bytes.len() - 20;
    if super::status::sha1(&bytes[..end]) != bytes[end..] {
        return false;
    }
    let Some(mut pos) = super::status::entry_section_end(bytes, 20) else {
        return false;
    };
    while pos < end {
        let Some(header) = bytes.get(pos..pos.saturating_add(8)) else {
            return false;
        };
        if &header[..4] != b"TREE" {
            return false;
        }
        let size = u32::from_be_bytes([header[4], header[5], header[6], header[7]]) as usize;
        let Some(next) = pos.checked_add(8).and_then(|n| n.checked_add(size)) else {
            return false;
        };
        if next > end {
            return false;
        }
        pos = next;
    }
    pos == end
}

fn checkout_collision(workdir: &Path, path: &Path) -> Result<bool, git2::Error> {
    let components: Vec<_> = path.components().collect();
    if components.is_empty()
        || components
            .iter()
            .any(|part| !matches!(part, std::path::Component::Normal(_)))
    {
        return Ok(true);
    }
    let mut current = workdir.to_path_buf();
    for (index, component) in components.iter().enumerate() {
        current.push(component.as_os_str());
        match std::fs::symlink_metadata(&current) {
            Ok(_) if index + 1 == components.len() => return Ok(true),
            Ok(meta) if !meta.file_type().is_dir() => return Ok(true),
            Ok(_) => {}
            Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(false),
            Err(err) => {
                return Err(git2::Error::from_str(&format!(
                    "cannot inspect checkout path: {err}"
                )))
            }
        }
    }
    Ok(false)
}

fn configured_upstream_ref(repo: &Repository, branch: &str) -> Result<Option<String>, git2::Error> {
    match repo.branch_upstream_name(&format!("refs/heads/{branch}")) {
        Ok(name) => Ok(name.as_str().map(str::to_string)),
        Err(err) if err.code() == git2::ErrorCode::NotFound => Ok(None),
        Err(err) => Err(err),
    }
}

fn recognized_legacy_readme(body: &str, source: &crate::github::GithubRepoRef) -> bool {
    let Some(name) = body
        .strip_prefix(concat!(
            "> This file is written by Git Manager. The app may refresh it. It stores no tokens and no GitHub cache.\n\n",
            "# Repository icon\n\n**Repository:** "
        ))
        .and_then(|rest| rest.split_once('\n'))
        .map(|(name, _)| name)
        .filter(|name| !name.is_empty() && name.len() <= 512)
    else {
        return false;
    };
    let Some(slug) = body
        .split_once("\n**GitHub:** ")
        .and_then(|(_, rest)| rest.split_once('\n'))
        .map(|(slug, _)| slug)
        .filter(|slug| *slug == "Not on GitHub" || slug.eq_ignore_ascii_case(&source.slug()))
    else {
        return false;
    };
    let Some(purpose) = body
        .split_once("Before drawing, answer in one short line: what single silhouette means ")
        .and_then(|(_, rest)| rest.split_once(" at 16px"))
        .map(|(purpose, _)| purpose)
        .filter(|purpose| !purpose.contains(['\n', '\r']) && purpose.len() <= 4096)
    else {
        return false;
    };
    let template = include_str!("../app/help/repository_icon.md");
    let Some(template) = template
        .strip_prefix("---\n")
        .and_then(|rest| rest.split_once("\n---\n"))
        .map(|(_, body)| body.trim_start_matches(['\n', '\r']))
    else {
        return false;
    };
    let historical = template.replace(
        "Opening the repository or changing the icon creates this file only when it is missing and not tracked or staged; existing files are left alone.",
        "Opening the repository may refresh this file when it carries the Git Manager banner.",
    );
    // Future template edits must not silently broaden the recognized historical format.
    if !Oid::hash_object(git2::ObjectType::Blob, historical.as_bytes())
        .is_ok_and(|oid| oid.to_string() == "76102b83d3edbcc9e858ac4d598a32149156cdeb")
    {
        return false;
    }
    let fields = crate::worktree::data::RepoIconReadmeFields {
        name,
        workdir: "",
        icon_path: ".git-mgr/data/icon.svg",
        slug: Some(slug),
        purpose,
    };
    crate::worktree::data::render_repo_icon_readme(&historical, &fields) == body
}

fn legacy_messages_match(
    repo: &Repository,
    commits: &[DivergenceCommit],
    state: Option<&crate::worktree::clone_record::CloneState>,
) -> Result<bool, git2::Error> {
    let Some(state) = state else {
        return Ok(false);
    };
    for reviewed in commits {
        let purpose = match reviewed.subject.as_str() {
            "chore(git-mgr): add Git Manager repository data" => {
                "Automated commit made by Git Manager when it created .git-mgr/data \
                 for this repository. It records the initial setup files. Later \
                 changes to these files are committed by hand."
                    .to_string()
            }
            "chore(git-mgr): record the clone source"
                if reviewed.paths == [".git-mgr/data/clone.json"] =>
            {
                format!(
                    "Automated commit made by Git Manager when it cloned this repository \
                     from github.com/{}. It records the clone source, About text and \
                     stars in .git-mgr/data/clone.json.",
                    state.record.source.slug()
                )
            }
            "chore(git-mgr): refresh the clone data after pull"
                if reviewed.paths == [".git-mgr/data/clone.json"] =>
            {
                format!(
                    "Automated commit made by Git Manager as a byproduct of pulling from \
                     github.com/{}. It refreshes the About text and other clone data in \
                     .git-mgr/data/clone.json.",
                    state.record.source.slug()
                )
            }
            _ => return Ok(false),
        };
        let commit = repo.find_commit(reviewed.oid)?;
        let Some(message) = commit.message() else {
            return Ok(false);
        };
        let Some(version) = message
            .rsplit_once("\n\nGit Manager ")
            .and_then(|(_, rest)| rest.strip_suffix("\n\nGenerated-by: Git Manager\n"))
            .filter(|version| {
                !version.is_empty()
                    && version.len() <= 64
                    && version
                        .bytes()
                        .all(|byte| byte.is_ascii_alphanumeric() || b".-+".contains(&byte))
            })
        else {
            return Ok(false);
        };
        let mut wrapped = String::new();
        let mut line_length = 0;
        for word in purpose.split_whitespace() {
            if line_length > 0 && line_length + 1 + word.len() > 72 {
                wrapped.push('\n');
                line_length = 0;
            }
            if line_length > 0 {
                wrapped.push(' ');
                line_length += 1;
            }
            wrapped.push_str(word);
            line_length += word.len();
        }
        let files = reviewed
            .paths
            .iter()
            .map(|path| format!("- {path}\n"))
            .collect::<String>();
        let expected = format!(
            "{}\n\n{wrapped}\n\nFiles:\n{files}\nGit Manager {version}\n\nGenerated-by: Git Manager\n",
            reviewed.subject
        );
        if message != expected {
            return Ok(false);
        }
    }
    Ok(true)
}

fn legacy_metadata_only(
    repo: &Repository,
    head: Oid,
    upstream: Oid,
    commits: &[DivergenceCommit],
) -> Result<bool, git2::Error> {
    use crate::worktree::clone_record::{read_clone_state_checked, CloneRecord};

    if commits.is_empty() || commits.iter().any(|commit| !commit.legacy_signature) {
        return Ok(false);
    }
    let Some(workdir) = repo.workdir() else {
        return Ok(false);
    };
    let Some(state) = read_clone_state_checked(workdir)? else {
        return Ok(false);
    };
    if !state.linked {
        return Ok(false);
    }
    let bases = match repo.merge_bases(head, upstream) {
        Ok(bases) => bases,
        Err(err) if err.code() == git2::ErrorCode::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    if bases.len() != 1 {
        return Ok(false);
    }
    let base = *bases.first().expect("one merge base");
    let base_tree = repo.find_commit(base)?.tree()?;
    let upstream_tree = repo.find_commit(upstream)?.tree()?;
    let paths = [".git-mgr/data/README.md", ".git-mgr/data/clone.json"];
    for path in paths {
        for tree in [&base_tree, &upstream_tree] {
            match tree.get_path(Path::new(path)) {
                Ok(_) => return Ok(false),
                Err(err) if err.code() == git2::ErrorCode::NotFound => {}
                Err(err) => return Err(err),
            }
        }
    }
    let valid_blob = |oid: Oid, path: &str| -> Result<bool, git2::Error> {
        let blob = repo.find_blob(oid)?;
        if blob.size() > MAX_PATCH_BYTES {
            return Ok(false);
        }
        let Ok(body) = std::str::from_utf8(blob.content()) else {
            return Ok(false);
        };
        if path == paths[0] {
            return Ok(recognized_legacy_readme(body, &state.record.source));
        }
        let Some(parsed) = CloneRecord::parse_state(body) else {
            return Ok(false);
        };
        if !parsed.linked
            || parsed.record.source != state.record.source
            || super::repair_journal::validate_distinct_keys(body.as_bytes()).is_err()
        {
            return Ok(false);
        }
        let actual: Result<serde_json::Value, _> = serde_json::from_str(body);
        let expected: Result<serde_json::Value, _> = serde_json::from_str(&parsed.record.body());
        Ok(matches!((actual, expected), (Ok(actual), Ok(expected)) if actual == expected))
    };
    let mut expected = head;
    for reviewed in commits {
        if reviewed.oid != expected {
            return Ok(false);
        }
        let commit = repo.find_commit(expected)?;
        if commit.parent_count() != 1 {
            return Ok(false);
        }
        let parent = commit.parent(0)?;
        let old = parent.tree()?;
        let new = commit.tree()?;
        let diff = repo.diff_tree_to_tree(Some(&old), Some(&new), None)?;
        if diff.deltas().len() == 0 {
            return Ok(false);
        }
        for delta in diff.deltas() {
            if !matches!(delta.status(), git2::Delta::Added | git2::Delta::Modified) {
                return Ok(false);
            }
            let Some(path) = delta.new_file().path().and_then(Path::to_str) else {
                return Ok(false);
            };
            if !paths.contains(&path)
                || delta.new_file().mode() != git2::FileMode::Blob
                || !valid_blob(delta.new_file().id(), path)?
            {
                return Ok(false);
            }
            if delta.status() == git2::Delta::Modified
                && (delta.old_file().path() != Some(Path::new(path))
                    || delta.old_file().mode() != git2::FileMode::Blob
                    || !valid_blob(delta.old_file().id(), path)?)
            {
                return Ok(false);
            }
        }
        expected = parent.id();
    }
    Ok(expected == base)
}
