//! Export an already closed archive zip without opening its worktree.
//!
//! A full export copies the zip bytes. Export without Git history streams
//! every entry except `.git/**` and does not recompress those entries.

use std::fs::File;
use std::io;
use std::path::Path;

use zip::{ZipArchive, ZipWriter};

use super::write::stage_file;
use super::{PackError, PackScope, StagePlan, StagedPack};

/// Copy `src` to a temp file beside `dest`.
pub fn stage_closed_archive(
    src: &Path,
    dest: &Path,
    scope: PackScope,
) -> Result<StagedPack, PackError> {
    stage_closed_plan(src, dest, scope, StagePlan::publish())
}

pub(crate) fn stage_closed_plan(
    src: &Path,
    dest: &Path,
    scope: PackScope,
    plan: StagePlan,
) -> Result<StagedPack, PackError> {
    match scope {
        PackScope::Full => stage_file(dest, plan, |mut out| {
            let mut input = File::open(src)?;
            io::copy(&mut input, &mut out)?;
            Ok(out)
        }),
        PackScope::WithoutGit => stage_file(dest, plan, |out| {
            let input = File::open(src)?;
            let mut archive = ZipArchive::new(input)?;
            let mut writer = ZipWriter::new(out);
            for index in 0..archive.len() {
                let entry = archive.by_index_raw(index)?;
                let name = entry.name()?;
                if closed_entry_is_git(&name) {
                    continue;
                }
                writer.raw_copy_file(entry)?;
            }
            Ok(writer.finish()?)
        }),
    }
}

/// `.git` at the archive root. `.git-mgr` stays.
#[must_use]
pub fn closed_entry_is_git(name: &str) -> bool {
    let name = name.trim_start_matches("./");
    let name = name.replace('\\', "/");
    name == ".git" || name.starts_with(".git/")
}
