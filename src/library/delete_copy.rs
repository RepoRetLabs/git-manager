//! Other copies of a repository before a local delete.
//!
//! GitHub is a configured remote or a signed-in catalog match. Nothing here
//! calls GitHub. The only removal is the system trash.

use std::path::Path;

use crate::git;
use crate::pack::manifest;

/// Where a copy can still exist.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RepoCopies {
    pub github: bool,
    pub worktree: bool,
    pub archive: bool,
}

/// Which local copy the user asked to remove.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteSubject {
    Worktree,
    Archive,
}

/// Confirm, or require the repository name when nothing else remains.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeleteStep {
    ConfirmTrash,
    TypeName,
}

/// Copies that remain after `subject` is removed.
#[must_use]
pub fn other_copy_count(copies: RepoCopies, subject: DeleteSubject) -> usize {
    let mut count = 0;
    if copies.github {
        count += 1;
    }
    if copies.worktree && subject != DeleteSubject::Worktree {
        count += 1;
    }
    if copies.archive && subject != DeleteSubject::Archive {
        count += 1;
    }
    count
}

/// Last copy asks for the name. Any other copy is a normal confirm.
#[must_use]
pub fn delete_step(others: usize) -> DeleteStep {
    if others == 0 {
        DeleteStep::TypeName
    } else {
        DeleteStep::ConfirmTrash
    }
}

/// The typed name must match the repository name. A mistype does not trash.
#[must_use]
pub fn typed_name_allows_trash(typed: &str, repo_name: &str) -> bool {
    !repo_name.is_empty() && typed == repo_name
}

/// Deletes move the file to the system trash.
#[must_use]
pub fn deletion_trashes() -> bool {
    true
}

/// Deletes never call GitHub.
#[must_use]
pub fn deletion_calls_github() -> bool {
    false
}

/// Refuse Delete while an archive pack is running.
#[must_use]
pub fn delete_blocked_while_archiving(busy: bool) -> bool {
    busy
}

/// Whether the repository is on GitHub, and whether commits are still local.
///
/// `on_github` is a remote or a catalog match. It does not require the
/// commits to be pushed. Nothing here calls GitHub.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GithubFacts {
    pub on_github: bool,
    pub unpushed: bool,
}

/// Why Delete asks for the repository name.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TypeNameReason {
    OnlyCopy,
    Uncommitted,
    Unpushed,
}

/// A remote URL or a catalog row counts as a GitHub copy. No network.
#[must_use]
pub fn github_copy_present(remote_url: &str, slug: &str, catalog: &[String]) -> bool {
    if !remote_url.trim().is_empty() {
        return true;
    }
    let slug = slug.trim();
    let name = slug.rsplit('/').next().unwrap_or("").trim();
    catalog.iter().any(|item| {
        let item = item.trim();
        !item.is_empty()
            && ((!slug.is_empty() && item.eq_ignore_ascii_case(slug))
                || (!name.is_empty() && item.eq_ignore_ascii_case(name))
                || item
                    .rsplit('/')
                    .next()
                    .is_some_and(|tail| !name.is_empty() && tail.eq_ignore_ascii_case(name)))
    })
}

/// Facts for deleting one archive zip. The zip itself is not another copy.
#[must_use]
pub fn archive_delete_facts(
    projects: &Path,
    zip: &Path,
    catalog: &[String],
    opened: Option<&Path>,
) -> (RepoCopies, String) {
    let name = zip
        .file_stem()
        .and_then(|stem| stem.to_str())
        .filter(|stem| !stem.is_empty())
        .unwrap_or("archive")
        .to_string();
    let manifest = manifest::read_manifest(zip).ok();
    let mut remote = manifest
        .as_ref()
        .map(|item| item.remote_url.clone())
        .unwrap_or_default();
    let slug = manifest
        .as_ref()
        .map(|item| item.slug.clone())
        .unwrap_or_default();
    let identity = crate::library::restore::ArchiveIdentity {
        folder_name: name.clone(),
        slug: slug.clone(),
        remote_url: remote.clone(),
    };
    let matched = crate::library::restore::matching_worktree(projects, &identity, opened);
    if remote.trim().is_empty() {
        if let Some(path) = &matched {
            if let Ok(remotes) = git::list_remotes(path) {
                if let Some(url) = remotes.iter().find_map(|remote| {
                    let url = remote.url.trim();
                    (!url.is_empty()).then(|| url.to_string())
                }) {
                    remote = url;
                }
            }
        }
    }
    let copies = RepoCopies {
        github: github_copy_present(&remote, &slug, catalog),
        worktree: matched.is_some(),
        archive: zip.is_file(),
    };
    (copies, name)
}

/// Folder name, remote URL, and slug. No network.
fn worktree_remote_identity(workdir: &Path) -> (String, String, String) {
    let name = workdir
        .file_name()
        .and_then(|name| name.to_str())
        .filter(|name| !name.is_empty())
        .unwrap_or("repository")
        .to_string();
    let remotes = git::list_remotes(workdir).unwrap_or_default();
    let remote_url = remotes
        .iter()
        .find_map(|remote| {
            let url = remote.url.trim();
            (!url.is_empty()).then(|| url.to_string())
        })
        .unwrap_or_default();
    let slug = remotes
        .iter()
        .find_map(|remote| {
            crate::github::parse_github_repo_url(remote.url.trim()).map(|repo| repo.slug())
        })
        .filter(|slug| !slug.is_empty())
        .unwrap_or_else(|| name.clone());
    (name, remote_url, slug)
}

/// Facts for deleting the worktree itself. That folder is not another copy.
///
/// A current archive counts. An out-of-date or missing zip does not.
/// Commits that are not on the remote yet do not count as a GitHub copy.
#[must_use]
pub fn worktree_delete_facts(
    workdir: &Path,
    catalog: &[String],
    archive: Option<manifest::ArchiveFreshness>,
) -> (RepoCopies, String) {
    let (name, remote_url, slug) = worktree_remote_identity(workdir);
    let ahead = git::unpublished_ahead_count(workdir).unwrap_or(0);
    let copies = RepoCopies {
        github: ahead == 0 && github_copy_present(&remote_url, &slug, catalog),
        worktree: true,
        archive: archive == Some(manifest::ArchiveFreshness::Current),
    };
    (copies, name)
}

/// On GitHub at all, and whether commits are still only local. No network.
#[must_use]
pub fn worktree_github_facts(workdir: &Path, catalog: &[String]) -> GithubFacts {
    let (_name, remote_url, slug) = worktree_remote_identity(workdir);
    GithubFacts {
        on_github: github_copy_present(&remote_url, &slug, catalog),
        unpushed: git::unpublished_ahead_count(workdir).unwrap_or(0) > 0,
    }
}

/// `OnlyCopy` only when nothing else remains. Otherwise the name is for
/// uncommitted changes, or for commits that are not on GitHub yet.
#[must_use]
pub fn type_name_reason(copies: RepoCopies, on_github: bool, uncommitted: bool) -> TypeNameReason {
    if !on_github && !copies.archive {
        TypeNameReason::OnlyCopy
    } else if uncommitted {
        TypeNameReason::Uncommitted
    } else {
        TypeNameReason::Unpushed
    }
}

/// Uncommitted work always asks for the name. Otherwise the other copies decide.
#[must_use]
pub fn worktree_delete_step(copies: RepoCopies, uncommitted: bool) -> DeleteStep {
    if uncommitted {
        DeleteStep::TypeName
    } else {
        delete_step(other_copy_count(copies, DeleteSubject::Worktree))
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::io::Write;

    use super::*;

    fn copies(github: bool, worktree: bool, archive: bool) -> RepoCopies {
        RepoCopies {
            github,
            worktree,
            archive,
        }
    }

    #[test]
    fn other_copy_matrix() {
        let archive = DeleteSubject::Archive;
        let worktree = DeleteSubject::Worktree;
        assert_eq!(other_copy_count(copies(true, false, false), archive), 1);
        assert_eq!(other_copy_count(copies(false, true, false), archive), 1);
        assert_eq!(other_copy_count(copies(false, false, true), archive), 0);
        assert_eq!(other_copy_count(copies(true, true, true), archive), 2);
        assert_eq!(other_copy_count(copies(false, false, false), archive), 0);
        assert_eq!(other_copy_count(copies(true, false, true), worktree), 2);
        assert_eq!(other_copy_count(copies(false, true, true), worktree), 1);
        assert_eq!(other_copy_count(copies(false, true, false), worktree), 0);
        assert_eq!(
            delete_step(0),
            DeleteStep::TypeName,
            "no other copy is the last copy"
        );
        assert_eq!(delete_step(1), DeleteStep::ConfirmTrash);
        assert_eq!(delete_step(3), DeleteStep::ConfirmTrash);
    }

    #[test]
    fn last_copy_requires_the_exact_name() {
        assert!(typed_name_allows_trash("demo", "demo"));
        assert!(!typed_name_allows_trash("Demo", "demo"));
        assert!(!typed_name_allows_trash("demo ", "demo"));
        assert!(!typed_name_allows_trash("", "demo"));
        assert!(!typed_name_allows_trash("demo", ""));
    }

    #[test]
    fn delete_trashes_and_does_not_call_github() {
        assert!(deletion_trashes());
        assert!(!deletion_calls_github());
        assert!(delete_blocked_while_archiving(true));
        assert!(!delete_blocked_while_archiving(false));
        let src = include_str!("../app/window/library_picker.rs");
        let start = src.find("fn delete_selected_archive").expect("delete");
        let end = src[start..]
            .find("pub(crate) fn present_archive_repository")
            .expect("after delete")
            + start;
        let body = &src[start..end];
        assert!(body.contains("trash_path"));
        assert!(body.contains("typed_name_allows_trash"));
        assert!(!body.contains("remove_dir"));
        assert!(!body.contains("remote_delete"));
        assert!(body.contains("deletion_calls_github()"));
    }

    #[test]
    fn github_copy_is_a_remote_or_a_catalog_row() {
        assert!(github_copy_present("configured-remote", "", &[]));
        assert!(!github_copy_present("", "", &[]));
        let catalog = vec!["acme/app".to_string()];
        assert!(github_copy_present("", "acme/app", &catalog));
        assert!(github_copy_present("", "app", &catalog));
        assert!(!github_copy_present("", "", &catalog));
        assert!(!github_copy_present("", "demo", &["other/lib".to_string()]));
    }

    #[test]
    fn renamed_worktree_counts_as_another_copy() {
        let tmp = tempfile::tempdir().expect("temp");
        let projects = tmp.path();
        let renamed = projects.join("renamed");
        fs::create_dir(&renamed).expect("dir");
        let repo = git2::Repository::init(&renamed).expect("init");
        repo.remote("origin", "configured-remote").expect("remote");
        drop(repo);
        let zip = projects.join("demo.zip");
        {
            let file = fs::File::create(&zip).expect("zip");
            let mut writer = zip::ZipWriter::new(file);
            writer
                .start_file(
                    ".git-mgr/archive.json",
                    zip::write::SimpleFileOptions::default(),
                )
                .expect("start");
            writer
                .write_all(
                    br#"{"head":"","fingerprint":"","slug":"acme/app","remote_url":"configured-remote","date":"","app_version":"0"}"#,
                )
                .expect("json");
            writer.finish().expect("finish");
        }
        assert!(!projects.join("demo").exists());
        let (copies, name) = archive_delete_facts(projects, &zip, &[], None);
        assert_eq!(name, "demo");
        assert!(copies.worktree);
        assert!(copies.github);
        assert_eq!(other_copy_count(copies, DeleteSubject::Archive), 2);

        let outside = tempfile::tempdir().expect("outside");
        let elsewhere = outside.path().join("elsewhere");
        fs::create_dir(&elsewhere).expect("dir");
        let repo = git2::Repository::init(&elsewhere).expect("init");
        repo.remote("origin", "configured-remote").expect("remote");
        drop(repo);
        let bare = tempfile::tempdir().expect("bare");
        let zip_only = bare.path().join("demo.zip");
        fs::copy(&zip, &zip_only).expect("copy");
        let (copies, _) = archive_delete_facts(bare.path(), &zip_only, &[], Some(&elsewhere));
        assert!(copies.worktree);
    }

    #[test]
    fn worktree_copy_counts() {
        let tmp = tempfile::tempdir().expect("temp");
        let alone = tmp.path().join("alone");
        fs::create_dir(&alone).expect("dir");
        let _repo = init_repo(&alone);
        let (copies, name) = worktree_delete_facts(&alone, &[], None);
        assert_eq!(name, "alone");
        assert!(!copies.github);
        assert!(copies.worktree);
        assert!(!copies.archive);
        assert_eq!(
            worktree_delete_step(copies, false),
            DeleteStep::TypeName,
            "no remote, no catalog, no current archive"
        );

        let remote = tmp.path().join("with-remote");
        fs::create_dir(&remote).expect("dir");
        let repo = init_repo(&remote);
        let bare = tmp.path().join("origin.git");
        git2::Repository::init_bare(&bare).expect("bare");
        repo.remote("origin", &file_url(&bare)).expect("remote");
        drop(repo);
        assert_eq!(
            step_of(&remote, &[], None),
            DeleteStep::ConfirmTrash,
            "a file-path remote is a GitHub copy"
        );

        let listed = tmp.path().join("demo");
        fs::create_dir(&listed).expect("dir");
        let _listed_repo = init_repo(&listed);
        let catalog = vec!["acme/demo".to_string()];
        assert_eq!(
            step_of(&listed, &catalog, None),
            DeleteStep::ConfirmTrash,
            "a catalog name match is a GitHub copy"
        );

        assert_eq!(
            step_of(&alone, &[], Some(manifest::ArchiveFreshness::Current)),
            DeleteStep::ConfirmTrash,
            "a current archive is a copy"
        );
        assert_eq!(
            step_of(&alone, &[], Some(manifest::ArchiveFreshness::OutOfDate)),
            DeleteStep::TypeName,
            "an out-of-date zip is not a copy"
        );
        assert_eq!(
            step_of(&alone, &[], Some(manifest::ArchiveFreshness::NotArchived)),
            DeleteStep::TypeName,
            "a missing archive is not a copy"
        );
        assert_eq!(
            step_of(&remote, &[], Some(manifest::ArchiveFreshness::Current)),
            DeleteStep::ConfirmTrash,
            "GitHub and a current archive"
        );
    }

    #[test]
    fn uncommitted_forces_typed_name() {
        let copies = copies(true, true, true);
        assert_eq!(worktree_delete_step(copies, true), DeleteStep::TypeName);
        assert_eq!(
            worktree_delete_step(copies, false),
            DeleteStep::ConfirmTrash
        );
    }

    #[test]
    fn type_name_reason_matrix() {
        assert_eq!(
            type_name_reason(copies(false, true, false), false, false),
            TypeNameReason::OnlyCopy,
            "no GitHub and no archive"
        );
        assert_eq!(
            type_name_reason(copies(false, true, false), false, true),
            TypeNameReason::OnlyCopy,
            "uncommitted work is still the only copy when nothing else exists"
        );
        assert_eq!(
            type_name_reason(copies(true, true, false), true, true),
            TypeNameReason::Uncommitted
        );
        assert_eq!(
            type_name_reason(copies(false, true, true), false, true),
            TypeNameReason::Uncommitted,
            "a current archive plus uncommitted changes"
        );
        assert_eq!(
            type_name_reason(copies(false, true, false), true, false),
            TypeNameReason::Unpushed,
            "GitHub plus clean plus unpushed, while copies.github stays false"
        );
    }

    #[test]
    fn github_facts_ignore_ahead() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("ahead");
        fs::create_dir(&work).expect("dir");
        let repo = init_repo(&work);
        write_commit(&repo);
        let bare = tmp.path().join("origin.git");
        git2::Repository::init_bare(&bare).expect("bare");
        repo.remote("origin", &file_url(&bare)).expect("remote");
        drop(repo);
        let catalog = vec!["ahead".to_string()];
        let facts = worktree_github_facts(&work, &catalog);
        assert!(facts.on_github, "a catalog name match");
        assert!(facts.unpushed);
        let (copies, _) = worktree_delete_facts(&work, &catalog, None);
        assert!(
            !copies.github,
            "unpushed commits do not count as a full GitHub copy"
        );
    }

    #[test]
    fn unpushed_commits_force_typed_name() {
        let tmp = tempfile::tempdir().expect("temp");
        let work = tmp.path().join("ahead");
        fs::create_dir(&work).expect("dir");
        let repo = init_repo(&work);
        write_commit(&repo);
        let bare = tmp.path().join("origin.git");
        git2::Repository::init_bare(&bare).expect("bare");
        repo.remote("origin", &file_url(&bare)).expect("remote");
        drop(repo);
        assert!(
            crate::git::unpublished_ahead_count(&work).unwrap_or(0) > 0,
            "the local commit is not on the remote"
        );
        let (copies, _) = worktree_delete_facts(&work, &["ahead".to_string()], None);
        assert!(!copies.github, "unpushed commits do not count as GitHub");
        assert_eq!(worktree_delete_step(copies, false), DeleteStep::TypeName);
        assert_eq!(
            step_of(&work, &[], Some(manifest::ArchiveFreshness::OutOfDate)),
            DeleteStep::TypeName,
            "an out-of-date zip still does not skip the name"
        );

        let repo = git2::Repository::open(&work).expect("reopen");
        let oid = repo.head().expect("head").target().expect("oid");
        repo.reference("refs/remotes/origin/main", oid, true, "upstream")
            .expect("ref");
        {
            let mut branch = repo
                .find_branch("main", git2::BranchType::Local)
                .expect("main");
            branch.set_upstream(Some("origin/main")).expect("upstream");
        }
        assert_eq!(crate::git::unpublished_ahead_count(&work), Some(0));
        assert_eq!(
            step_of(&work, &[], None),
            DeleteStep::ConfirmTrash,
            "a pushed remote counts again"
        );
    }

    fn step_of(
        path: &std::path::Path,
        catalog: &[String],
        archive: Option<manifest::ArchiveFreshness>,
    ) -> DeleteStep {
        let (copies, _) = worktree_delete_facts(path, catalog, archive);
        worktree_delete_step(copies, false)
    }

    fn file_url(path: &std::path::Path) -> String {
        path.to_string_lossy().replace('\\', "/")
    }

    fn init_repo(path: &std::path::Path) -> git2::Repository {
        let mut opts = git2::RepositoryInitOptions::new();
        opts.external_template(false);
        opts.initial_head("main");
        git2::Repository::init_opts(path, &opts).expect("init")
    }

    fn write_commit(repo: &git2::Repository) {
        let workdir = repo.workdir().expect("workdir");
        fs::write(workdir.join("note.txt"), "hi\n").expect("note");
        let mut index = repo.index().expect("index");
        index
            .add_path(std::path::Path::new("note.txt"))
            .expect("add");
        index.write().expect("index");
        let tree_id = index.write_tree().expect("tree");
        let tree = repo.find_tree(tree_id).expect("find tree");
        let signature = git2::Signature::now("Test", "test@local").expect("sig");
        repo.commit(Some("HEAD"), &signature, &signature, "note", &tree, &[])
            .expect("commit");
    }
}
