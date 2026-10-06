//! Atomic zip write: temp file beside the destination, then the caller renames.

use std::collections::BTreeMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use super::{Body, PackError, Planned, StagePlan, StagedPack};

pub(crate) fn stage_planned(
    planned: &BTreeMap<String, Planned>,
    dest: &Path,
    plan: StagePlan,
) -> Result<StagedPack, PackError> {
    stage_file(dest, plan, |file| {
        let mut writer = ZipWriter::new(file);
        for entry in ordered(planned) {
            write_entry(&mut writer, entry)?;
        }
        Ok(writer.finish()?)
    })
}

/// Write `dest`'s temp file. The closure owns the file and returns it closed
/// enough to sync. Dropping the temp on error leaves `dest` untouched.
pub(crate) fn stage_file(
    dest: &Path,
    plan: StagePlan,
    write_body: impl FnOnce(File) -> Result<File, PackError>,
) -> Result<StagedPack, PackError> {
    let parent = dest
        .parent()
        .filter(|path| path.is_dir())
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "export folder is missing"))?;
    let Some(name) = dest.file_name().and_then(|name| name.to_str()) else {
        return Err(PackError::UnsafePath);
    };
    if name.is_empty() || name.contains('/') || name.contains('\\') {
        return Err(PackError::UnsafePath);
    }
    let temp = temp_path(parent, name);
    let mut guard = TempFile(temp.clone());
    {
        let file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp)?;
        let file = write_body(file)?;
        file.sync_all()?;
    }
    if plan.fail_before_publish {
        return Err(PackError::FailedBeforePublish);
    }
    let bytes = fs::metadata(&temp)?.len();
    let staged_temp = std::mem::take(&mut guard.0);
    drop(guard);
    Ok(StagedPack::from_temp(
        staged_temp,
        dest.to_path_buf(),
        bytes,
    ))
}

fn ordered(planned: &BTreeMap<String, Planned>) -> Vec<&Planned> {
    let mut entries: Vec<&Planned> = planned.values().collect();
    entries.sort_by(|left, right| match (left.store, right.store) {
        (true, false) => std::cmp::Ordering::Less,
        (false, true) => std::cmp::Ordering::Greater,
        _ => left.zip_path.cmp(&right.zip_path),
    });
    entries
}

fn write_entry<W: Write + io::Seek>(
    writer: &mut ZipWriter<W>,
    entry: &Planned,
) -> Result<(), PackError> {
    let method = if entry.store {
        CompressionMethod::Stored
    } else {
        CompressionMethod::Deflated
    };
    let options = SimpleFileOptions::default().compression_method(method);
    match &entry.body {
        Body::File(path) => {
            let meta = fs::symlink_metadata(path)?;
            let options = if meta.len() > u64::from(u32::MAX) {
                options.large_file(true)
            } else {
                options
            };
            writer.start_file(&entry.zip_path, options)?;
            let mut input = File::open(path)?;
            io::copy(&mut input, writer)?;
        }
        Body::Link(target) => {
            writer.add_symlink(&entry.zip_path, target, options)?;
        }
        Body::Text(text) => {
            writer.start_file(&entry.zip_path, options)?;
            writer.write_all(text.as_bytes())?;
        }
    }
    Ok(())
}

fn temp_path(parent: &Path, name: &str) -> PathBuf {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let pid = std::process::id();
    parent.join(format!(".{name}.{pid}.{nanos}.partial"))
}

struct TempFile(PathBuf);

impl Drop for TempFile {
    fn drop(&mut self) {
        if self.0.as_os_str().is_empty() {
            return;
        }
        let _ = fs::remove_file(&self.0);
    }
}
