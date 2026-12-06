//! Local git2 leaf. Shared types live in `mod.rs` unless noted.

use super::*;
use std::path::Path;

pub fn restore_branch_to_commit(path: &Path, branch: &str, id: &str) -> Result<(), git2::Error> {
    super::with_worktree_operation(path, "restore branch", || {
        restore_branch_to_commit_locked(path, branch, id)
    })
}

fn restore_branch_to_commit_locked(path: &Path, branch: &str, id: &str) -> Result<(), git2::Error> {
    let repo = open_repository(path)?;
    let oid = parse_object_id(id)?;
    let git_branch = repo.find_branch(branch, git2::BranchType::Local)?;
    if git_branch.is_head() {
        let object = repo.find_object(oid, Some(git2::ObjectType::Commit))?;
        let mut checkout = git2::build::CheckoutBuilder::new();
        checkout.force().disable_filters(true);
        repo.reset(&object, git2::ResetType::Hard, Some(&mut checkout))?;
    } else {
        let refname = format!("refs/heads/{branch}");
        let mut reference = repo.find_reference(&refname)?;
        reference.set_target(oid, "git-manager restore")?;
    }
    Ok(())
}
