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
}
