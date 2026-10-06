//! Final-zip size gate. 24.9 MB is decimal bytes, not mebibytes.

#[cfg(test)]
use super::PackError;

/// Decimal 24.9 MB. A final zip larger than this asks the user.
pub const ZIP_SIZE_GATE_BYTES: u64 = 24_900_000;

/// Response ids for Cancel, Save anyway, and Export without Git history.
#[cfg(test)]
pub const SIZE_GATE_RESPONSES: [&str; 3] = ["cancel", "save", "without-git"];

/// What the user picked after the zip exceeded [`ZIP_SIZE_GATE_BYTES`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SizeGateChoice {
    Cancel,
    SaveAnyway,
    WithoutGit,
}

/// `true` when `bytes` is strictly greater than [`ZIP_SIZE_GATE_BYTES`].
#[must_use]
pub fn zip_exceeds_size_gate(bytes: u64) -> bool {
    bytes > ZIP_SIZE_GATE_BYTES
}

/// Map a dialog response id to a choice. Unknown ids are not a choice.
#[must_use]
pub fn size_gate_choice(response: &str) -> Option<SizeGateChoice> {
    match response {
        "cancel" => Some(SizeGateChoice::Cancel),
        "save" => Some(SizeGateChoice::SaveAnyway),
        "without-git" => Some(SizeGateChoice::WithoutGit),
        _ => None,
    }
}

/// What to do with a staged zip after the gate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OversizeFinish {
    Publish,
    Discard,
    RepackWithoutGit,
}

/// Under the gate, publish. Over the gate, follow the user's choice.
/// A missing choice discards the temp zip.
#[must_use]
pub fn finish_for_gate(bytes: u64, choice: Option<SizeGateChoice>) -> OversizeFinish {
    if !zip_exceeds_size_gate(bytes) {
        return OversizeFinish::Publish;
    }
    match choice {
        Some(SizeGateChoice::SaveAnyway) => OversizeFinish::Publish,
        Some(SizeGateChoice::WithoutGit) => OversizeFinish::RepackWithoutGit,
        Some(SizeGateChoice::Cancel) | None => OversizeFinish::Discard,
    }
}

/// Apply [`finish_for_gate`] to a staged zip.
///
/// `repack` runs only for Export without Git history. It must write a new
/// staged zip. This function publishes or discards; it does not leave a
/// partial final path.
#[cfg(test)]
pub fn apply_gate<F>(
    staged: super::StagedPack,
    choice: Option<SizeGateChoice>,
    repack: F,
) -> Result<Option<super::StagedPack>, PackError>
where
    F: FnOnce() -> Result<super::StagedPack, PackError>,
{
    match finish_for_gate(staged.bytes(), choice) {
        OversizeFinish::Publish => {
            staged.publish()?;
            Ok(None)
        }
        OversizeFinish::Discard => {
            staged.discard();
            Ok(None)
        }
        OversizeFinish::RepackWithoutGit => {
            staged.discard();
            Ok(Some(repack()?))
        }
    }
}
