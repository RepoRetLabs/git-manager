//! Review lists for a tracking-sync plan. Nothing here writes the index.
//!
//! Stop tracking starts checked. Start tracking starts unchecked.
//! Select all skips a secret, a key, a certificate, a file over 10 MB,
//! a build path, and an LFS add. A personal ignore rule starts unchecked.
//! Each list keeps at most 500 rows. The rest still follow that section.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use super::ignore::IgnoreScope;
use super::tracking_sync::{Plan, SyncPath};

pub(crate) const ROW_CAP: usize = 500;
pub(crate) const FILTER_AT: usize = 50;
pub(crate) const HUGE_BYTES: u64 = 10 * 1024 * 1024;
pub(crate) const WHOLE_REPO: &str = "These rules cover the whole repository";
pub(crate) const PUSH_BODY: &str = "Files stay on disk. After you commit and push, a file you stopped tracking disappears for everyone else on their next pull.";
pub(crate) const EMPTY_BODY: &str = "Tracking already matches the ignore rules.";
pub(crate) const MACHINE_NOTE: &str = "Only your machine ignores this";
pub(crate) const REPO_NOTE: &str = "Only this repository ignores this";
pub(crate) const APP_NOTE: &str = "Only this app ignores this";
pub(crate) const LFS_NOTE: &str = "LFS file: add with git lfs";
pub(crate) const EMPTY_STOP: &str = "Nothing to stop tracking";
pub(crate) const EMPTY_START: &str = "Nothing to start tracking";
pub(crate) const ROOT_CAPTION: &str = "Repository root";

const BUILD_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    "__pycache__",
    ".next",
    ".nuxt",
    "coverage",
    ".gradle",
];

/// Which list a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Untrack,
    Add,
}

/// How paths past the row cap follow the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    /// The hidden paths stay out.
    None,
    /// Hidden paths use the section's starting checks.
    Default,
    /// Hidden paths use Select all.
    Bulk,
}

/// One path in the review, visible or past the cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewRow {
    pub(crate) rel: String,
    pub(crate) source: String,
    pub(crate) note: String,
    pub(crate) warn: bool,
    pub(crate) lfs: bool,
    /// Set on a Stop row that has a deciding rule. Start rows stay `None`.
    pub(crate) scope: Option<IgnoreScope>,
    pub(crate) checked: bool,
}

/// One side of the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionModel {
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) rows: Vec<ReviewRow>,
    pub(crate) hidden: Vec<ReviewRow>,
    pub(crate) rest: Rest,
}

/// Both sides. Built on the compare worker. The dialog only paints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewModel {
    pub(crate) untrack: SectionModel,
    pub(crate) add: SectionModel,
}

impl ReviewModel {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.untrack.total() == 0 && self.add.total() == 0
    }

    #[must_use]
    pub(crate) fn body(&self) -> &'static str {
        if self.is_empty() {
            EMPTY_BODY
        } else {
            PUSH_BODY
        }
    }
}

impl SectionModel {
    #[must_use]
    pub(crate) fn total(&self) -> usize {
        self.rows.len().saturating_add(self.hidden.len())
    }

    #[must_use]
    pub(crate) fn show_filter(&self) -> bool {
        self.total() > FILTER_AT
    }
}

/// Turn a plan into the two lists. `workdir` is only for file size and kind.
#[must_use]
pub(crate) fn from_plan(plan: &Plan, workdir: &Path) -> ReviewModel {
    ReviewModel {
        untrack: section_from(Kind::Untrack, &plan.untrack, workdir),
        add: section_from(Kind::Add, &plan.add, workdir),
    }
}

/// Paths this section would write, including the hidden rest.
#[must_use]
#[cfg(test)]
pub(crate) fn chosen_rels(section: &SectionModel) -> Vec<String> {
    let mut out = Vec::new();
    for row in &section.rows {
        if row.checked {
            out.push(row.rel.clone());
        }
    }
    for row in &section.hidden {
        if take_hidden(section.kind, section.rest, row) {
            out.push(row.rel.clone());
        }
    }
    out
}

/// Check every row Select all is allowed to check. Warnings and LFS adds stay off.
#[cfg(test)]
pub(crate) fn select_all(section: &mut SectionModel) {
    section.rest = Rest::Bulk;
    for row in &mut section.rows {
        row.checked = bulk_checks(section.kind, row);
    }
}

/// Label under a capped list. `None` when every path is on screen.
#[must_use]
pub(crate) fn more_label(hidden: usize) -> Option<String> {
    if hidden == 0 {
        None
    } else {
        Some(format!("and {hidden} more"))
    }
}

/// Worktree path from a `/`-separated relative path. A symlink is not opened.
#[must_use]
pub(crate) fn rel_path(rel: &str) -> PathBuf {
    let mut path = PathBuf::new();
    for part in rel.split('/') {
        if !part.is_empty() && part != "." {
            path.push(part);
        }
    }
    path
}

fn section_from(kind: Kind, paths: &[SyncPath], workdir: &Path) -> SectionModel {
    let mut rows = Vec::new();
    let mut hidden = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let row = review_row(kind, path, workdir);
        if index < ROW_CAP {
            rows.push(row);
        } else {
            hidden.push(row);
        }
    }
    let rest = if kind == Kind::Untrack && !paths.is_empty() {
        Rest::Default
    } else {
        Rest::None
    };
    SectionModel {
        kind,
        title: section_title(kind, paths.len()),
        rows,
        hidden,
        rest,
    }
}

fn section_title(kind: Kind, total: usize) -> String {
    match kind {
        Kind::Untrack => format!("Stop tracking · {total}"),
        Kind::Add => format!("Start tracking · {total}"),
    }
}

struct PathParts {
    name: String,
    parent: Option<String>,
    grand: Option<String>,
}

fn path_parts(rel: &str) -> PathParts {
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    let name = parts.last().copied().unwrap_or(rel).to_string();
    let parent = parts
        .len()
        .checked_sub(2)
        .map(|index| parts[index].to_string());
    let grand = parts
        .len()
        .checked_sub(3)
        .map(|index| parts[index].to_string());
    PathParts {
        name,
        parent,
        grand,
    }
}

pub(crate) fn file_name(rel: &str) -> &str {
    rel.rsplit('/').find(|part| !part.is_empty()).unwrap_or(rel)
}

pub(crate) fn collision_counts(peers: &[String]) -> HashMap<(String, String), usize> {
    let mut counts = HashMap::new();
    for rel in peers {
        let part = path_parts(rel);
        let Some(parent) = part.parent else {
            continue;
        };
        *counts.entry((part.name, parent)).or_insert(0) += 1;
    }
    counts
}

/// Parent folder under the file name. Root files say [`ROOT_CAPTION`].
///
/// When another listed path has the same file name and the same parent
/// folder name, the caption is `grandparent/parent` for a row that has a
/// grandparent. Case-only names stay on the parent caption. The tooltip
/// carries the full path.
fn folder_caption(rel: &str, counts: &HashMap<(String, String), usize>) -> String {
    let part = path_parts(rel);
    let Some(parent) = part.parent else {
        return ROOT_CAPTION.to_string();
    };
    let collide = counts
        .get(&(part.name, parent.clone()))
        .is_some_and(|count| *count > 1);
    if collide {
        match part.grand {
            Some(grand) => format!("{grand}/{parent}"),
            None => parent,
        }
    } else {
        parent
    }
}

pub(crate) fn row_caption(
    rel: &str,
    counts: &HashMap<(String, String), usize>,
    scope: Option<IgnoreScope>,
) -> String {
    let mut text = folder_caption(rel, counts);
    if let Some(note) = scope.and_then(scope_note) {
        text.push_str(" · ");
        text.push_str(note);
    }
    text
}

fn scope_note(scope: IgnoreScope) -> Option<&'static str> {
    match scope {
        IgnoreScope::Shared => None,
        IgnoreScope::Repo => Some(REPO_NOTE),
        IgnoreScope::Machine => Some(MACHINE_NOTE),
        IgnoreScope::App => Some(APP_NOTE),
    }
}

pub(crate) fn peer_rels(model: &ReviewModel) -> Vec<String> {
    let mut rels = Vec::new();
    for section in [&model.untrack, &model.add] {
        rels.extend(section.rows.iter().map(|row| row.rel.clone()));
        rels.extend(section.hidden.iter().map(|row| row.rel.clone()));
    }
    rels
}

fn review_row(kind: Kind, path: &SyncPath, workdir: &Path) -> ReviewRow {
    let source = path
        .source
        .as_ref()
        .map(|hit| hit.source.label())
        .unwrap_or_default();
    let scope = (kind == Kind::Untrack)
        .then(|| path.source.as_ref().map(|hit| hit.source.scope()))
        .flatten();
    let (warn, warn_note) = if kind == Kind::Add {
        add_warning(&path.rel, workdir)
    } else {
        (false, String::new())
    };
    let note = join_notes(warn_note, kind == Kind::Add && path.lfs, scope);
    let mut row = ReviewRow {
        rel: path.rel.clone(),
        source,
        note,
        warn,
        lfs: path.lfs,
        scope,
        checked: false,
    };
    row.checked = default_checks(kind, &row);
    row
}

fn join_notes(warn_note: String, lfs: bool, scope: Option<IgnoreScope>) -> String {
    let mut note = warn_note;
    if lfs {
        push_note(&mut note, LFS_NOTE);
    }
    if let Some(extra) = scope.and_then(scope_note) {
        push_note(&mut note, extra);
    }
    note
}

fn push_note(note: &mut String, extra: &str) {
    if !note.is_empty() {
        note.push('\n');
    }
    note.push_str(extra);
}

pub(crate) fn default_checks(kind: Kind, row: &ReviewRow) -> bool {
    kind == Kind::Untrack && row.scope.unwrap_or(IgnoreScope::Shared) == IgnoreScope::Shared
}

pub(crate) fn bulk_checks(kind: Kind, row: &ReviewRow) -> bool {
    if row.warn {
        return false;
    }
    !(kind == Kind::Add && row.lfs)
}

pub(crate) fn take_hidden(kind: Kind, rest: Rest, row: &ReviewRow) -> bool {
    match rest {
        Rest::None => false,
        Rest::Default => default_checks(kind, row),
        Rest::Bulk => bulk_checks(kind, row),
    }
}

fn add_warning(rel: &str, workdir: &Path) -> (bool, String) {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if let Some(note) = secret_note(name) {
        return (true, note.to_string());
    }
    let abs = workdir.join(rel_path(rel));
    let meta = std::fs::symlink_metadata(&abs).ok();
    if meta
        .as_ref()
        .is_some_and(|info| info.file_type().is_file() && info.len() > HUGE_BYTES)
    {
        return (true, "Larger than 10 MB".to_string());
    }
    let is_dir = meta.as_ref().is_some_and(|info| info.file_type().is_dir());
    if build_dir(rel, is_dir) {
        return (true, "Build output".to_string());
    }
    (false, String::new())
}

fn secret_note(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".env") {
        return Some(".env file");
    }
    if lower.starts_with("id_rsa") || lower.ends_with(".pem") || lower.ends_with(".key") {
        return Some("Private key");
    }
    if lower.ends_with(".p12") {
        return Some("Certificate");
    }
    None
}

fn build_dir(rel: &str, is_dir: bool) -> bool {
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    let Some(last) = parts.len().checked_sub(1) else {
        return false;
    };
    parts.iter().enumerate().any(|(index, part)| {
        if !is_build_name(part) {
            return false;
        }
        index < last || is_dir
    })
}

fn is_build_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    BUILD_DIRS.iter().any(|name| *name == lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::ignore::{IgnoreMatch, IgnoreMatchSource};
    use crate::worktree::tracking_sync::{Plan, SyncPath};

    fn path_row(rel: &str, source: Option<IgnoreMatch>, lfs: bool) -> SyncPath {
        SyncPath {
            rel: rel.to_string(),
            source,
            lfs,
        }
    }

    fn gitignore(line: u32) -> IgnoreMatch {
        IgnoreMatch {
            ignored: true,
            source: IgnoreMatchSource::Gitignore {
                dir: String::new(),
                line,
            },
        }
    }

    #[test]
    fn defaults_warnings_and_personal_rules() {
        let mut plan = Plan::default();
        plan.untrack
            .push(path_row("keep.txt", Some(gitignore(12)), false));
        plan.untrack.push(path_row(
            "notes.log",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::Global,
            }),
            false,
        ));
        plan.untrack.push(path_row(
            "local.tmp",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::InfoExclude { line: 3 },
            }),
            false,
        ));
        plan.add.push(path_row("new.txt", None, false));
        plan.add.push(path_row(".env", None, false));
        plan.add.push(path_row(".env.local", None, false));
        plan.add.push(path_row("id_rsa", None, false));
        plan.add.push(path_row("server.pem", None, false));
        plan.add.push(path_row("token.key", None, false));
        plan.add.push(path_row("store.p12", None, false));
        plan.add.push(path_row("target/app.o", None, false));
        plan.add.push(path_row("build", None, false));
        plan.add.push(path_row("pic.bin", None, true));
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(model.untrack.title, "Stop tracking · 3");
        assert_eq!(model.add.title, "Start tracking · 10");
        assert!(PUSH_BODY.contains("Files stay on disk"));
        assert_eq!(model.body(), PUSH_BODY);
        let keep = &model.untrack.rows[0];
        assert!(keep.checked);
        assert_eq!(keep.source, ".gitignore:12");
        assert!(!keep.note.contains(REPO_NOTE));
        assert!(!keep.note.contains(MACHINE_NOTE));
        assert!(!keep.note.contains(APP_NOTE));
        assert!(!model.untrack.rows[1].checked);
        assert_eq!(model.untrack.rows[1].source, "global");
        assert!(model.untrack.rows[1].note.contains(MACHINE_NOTE));
        assert!(!model.untrack.rows[2].checked);
        assert_eq!(model.untrack.rows[2].source, "info/exclude:3");
        assert_eq!(
            model.untrack.rows[2].note,
            "Only this repository ignores this"
        );
        assert!(
            !model.untrack.rows[2].note.contains(MACHINE_NOTE),
            "a repository exclude is not the machine rule"
        );
        assert!(model.add.rows.iter().all(|row| !row.checked));
        let mut adds = model.add.clone();
        select_all(&mut adds);
        let chosen = chosen_rels(&adds);
        assert!(chosen.contains(&"new.txt".to_string()));
        assert!(!chosen.iter().any(|rel| rel == ".env"));
        assert!(!chosen.iter().any(|rel| rel == ".env.local"));
        assert!(!chosen.iter().any(|rel| rel == "id_rsa"));
        assert!(!chosen.iter().any(|rel| rel == "server.pem"));
        assert!(!chosen.iter().any(|rel| rel == "token.key"));
        assert!(!chosen.iter().any(|rel| rel == "store.p12"));
        assert!(!chosen.iter().any(|rel| rel == "target/app.o"));
        assert!(chosen.contains(&"build".to_string()), "{chosen:?}");
        assert!(!chosen.iter().any(|rel| rel == "pic.bin"));
        assert!(adds
            .rows
            .iter()
            .any(|row| row.rel == "pic.bin" && row.note.contains(LFS_NOTE)));
        let mut tracked = model.untrack.clone();
        select_all(&mut tracked);
        let tracked_rels = chosen_rels(&tracked);
        assert!(tracked_rels.contains(&"notes.log".to_string()));
    }

    #[test]
    fn cap_keeps_the_hidden_rest_and_shows_a_filter() {
        let mut plan = Plan::default();
        for index in 0..501 {
            plan.untrack.push(path_row(
                &format!("f{index:04}.txt"),
                Some(gitignore(1)),
                false,
            ));
        }
        for index in 0..51 {
            plan.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(model.untrack.rows.len(), 500);
        assert_eq!(model.untrack.hidden.len(), 1);
        assert_eq!(more_label(1).as_deref(), Some("and 1 more"));
        assert!(model.untrack.show_filter());
        assert!(model.add.show_filter());
        assert_eq!(chosen_rels(&model.untrack).len(), 501);
        let mut few = Plan::default();
        for index in 0..50 {
            few.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let few = from_plan(&few, Path::new("/no/such/worktree"));
        assert!(!few.add.show_filter());
        assert!(!few.is_empty());
        assert_eq!(
            ReviewModel {
                untrack: section_from(Kind::Untrack, &[], Path::new("/no")),
                add: section_from(Kind::Add, &[], Path::new("/no")),
            }
            .body(),
            EMPTY_BODY
        );
    }

    #[test]
    fn huge_file_warns_and_a_symlink_does_not_follow() {
        let dir = tempfile::tempdir().expect("dir");
        let huge = dir.path().join("blob.bin");
        let file = std::fs::File::create(&huge).expect("blob");
        file.set_len(HUGE_BYTES + 1).expect("len");
        drop(file);
        let mut plan = Plan::default();
        plan.add.push(path_row("blob.bin", None, false));
        let model = from_plan(&plan, dir.path());
        assert!(model.add.rows[0].warn);
        assert!(model.add.rows[0].note.contains("Larger than 10 MB"));
        assert!(!bulk_checks(Kind::Add, &model.add.rows[0]));

        #[cfg(unix)]
        {
            let link = dir.path().join("link.bin");
            std::os::unix::fs::symlink(&huge, &link).expect("link");
            let mut linked = Plan::default();
            linked.add.push(path_row("link.bin", None, false));
            let linked = from_plan(&linked, dir.path());
            assert!(
                !linked.add.rows[0].warn,
                "a symlink is the link, not the file it names"
            );
        }
    }

    #[test]
    fn nested_gitignore_source_uses_its_directory() {
        let source = IgnoreMatchSource::Gitignore {
            dir: "nested".to_string(),
            line: 4,
        };
        assert_eq!(source.label(), "nested/.gitignore:4");
    }

    #[test]
    fn captions_name_the_parent_root_and_collisions() {
        let peers = vec![
            "keep.txt".to_string(),
            "File.txt".to_string(),
            "file.txt".to_string(),
            "docs/readme.txt".to_string(),
            "docs/plan/a.txt".to_string(),
            "notes/plan/a.txt".to_string(),
            "plan/a.txt".to_string(),
            "src/only.rs".to_string(),
        ];
        let counts = collision_counts(&peers);
        assert_eq!(folder_caption("keep.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("File.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("file.txt", &counts), ROOT_CAPTION);
        assert_eq!(folder_caption("docs/readme.txt", &counts), "docs");
        assert_eq!(folder_caption("docs/plan/a.txt", &counts), "docs/plan");
        assert_eq!(folder_caption("notes/plan/a.txt", &counts), "notes/plan");
        assert_eq!(folder_caption("plan/a.txt", &counts), "plan");
        assert_eq!(folder_caption("src/only.rs", &counts), "src");
        assert_eq!(
            row_caption(
                "notes.log",
                &collision_counts(&["notes.log".into()]),
                Some(IgnoreScope::Machine),
            ),
            format!("{ROOT_CAPTION} · {MACHINE_NOTE}")
        );
    }

    fn stopped(rel: &str, source: IgnoreMatchSource) -> SyncPath {
        path_row(
            rel,
            Some(IgnoreMatch {
                ignored: true,
                source,
            }),
            false,
        )
    }

    #[test]
    fn hidden_repo_rows_stay_unchecked() {
        let mut plan = Plan::default();
        for index in 0..=ROW_CAP {
            plan.untrack.push(stopped(
                &format!("local-{index}.tmp"),
                IgnoreMatchSource::InfoExclude { line: 1 },
            ));
        }
        let model = from_plan(&plan, Path::new("/no"));
        assert!(chosen_rels(&model.untrack).is_empty());
        let mut section = model.untrack.clone();
        select_all(&mut section);
        assert_eq!(chosen_rels(&section).len(), ROW_CAP + 1);
    }

    #[test]
    fn select_all_checks_every_stop_scope() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "local.tmp",
            IgnoreMatchSource::InfoExclude { line: 1 },
        ));
        plan.untrack
            .push(stopped("notes.log", IgnoreMatchSource::Global));
        plan.untrack
            .push(stopped("scratch.log", IgnoreMatchSource::App { line: 1 }));
        plan.add.push(path_row(".env", None, false));
        let model = from_plan(&plan, Path::new("/no"));
        assert_eq!(model.untrack.rows[0].note, REPO_NOTE);
        assert_eq!(model.untrack.rows[1].note, MACHINE_NOTE);
        assert_eq!(model.untrack.rows[2].note, APP_NOTE);
        assert!(model.untrack.rows.iter().all(|row| !row.checked));
        assert!(chosen_rels(&model.untrack).is_empty());
        let mut stop = model.untrack.clone();
        select_all(&mut stop);
        let chosen = chosen_rels(&stop);
        assert!(chosen.contains(&"local.tmp".to_string()));
        assert!(chosen.contains(&"notes.log".to_string()));
        assert!(chosen.contains(&"scratch.log".to_string()));
        let mut adds = model.add.clone();
        select_all(&mut adds);
        assert!(!chosen_rels(&adds).iter().any(|rel| rel == ".env"));
    }

    #[test]
    fn same_basename_captions_stay_distinct() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "File.txt",
            IgnoreMatchSource::Gitignore {
                dir: String::new(),
                line: 1,
            },
        ));
        plan.untrack
            .push(stopped("file.txt", IgnoreMatchSource::Global));
        let model = from_plan(&plan, Path::new("/no"));
        let counts = collision_counts(&peer_rels(&model));
        let shared = row_caption("File.txt", &counts, model.untrack.rows[0].scope);
        let machine = row_caption("file.txt", &counts, model.untrack.rows[1].scope);
        assert_ne!(shared, machine);
        assert!(machine.contains(MACHINE_NOTE));
        assert!(!shared.contains(MACHINE_NOTE));
        assert!(!shared.contains("excludes"));
        assert!(!machine.contains("excludes"));
    }

    #[test]
    fn checking_a_local_row_keeps_push_body() {
        let mut plan = Plan::default();
        plan.untrack.push(stopped(
            "local.tmp",
            IgnoreMatchSource::InfoExclude { line: 2 },
        ));
        let model = from_plan(&plan, Path::new("/no"));
        assert_eq!(model.body(), PUSH_BODY);
        assert_eq!(model.untrack.rows[0].note, REPO_NOTE);
        let mut row = model.untrack.rows[0].clone();
        row.checked = true;
        assert_eq!(row.note, REPO_NOTE);
        assert_eq!(model.body(), PUSH_BODY);
    }
}
