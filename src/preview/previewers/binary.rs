//! Fallback page when no previewer matches. The file is not shown as text.

use std::path::Path;

use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};

const KINDS: &[RegisteredKind] = &[RegisteredKind::Binary];

/// Registered fallback. [`matches`](Previewer::matches) stays false so a
/// header that disagrees with the name does not become this page.
/// The host mounts it when the caller asks for the fallback.
pub struct BinaryPreviewer;

/// Binary preview sentence for a display path.
#[must_use]
pub(crate) fn binary_message(display_path: &str) -> String {
    format!("{display_path} is binary and is not shown as text.")
}

impl Previewer for BinaryPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, _rel: &Path, _sniff: Option<&[u8]>) -> bool {
        false
    }

    fn byte_cap(&self) -> u64 {
        0
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_binary(bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_binary();
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_binary(bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_binary();
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::path::Path;

    use super::super::super::registry::{PreviewHost, PreviewSlot, RegisteredKind};
    use crate::preview::media::PreviewKind;

    struct Slot {
        binary: Cell<bool>,
    }

    impl PreviewSlot for Slot {
        fn mount_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
            false
        }

        fn refresh_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
            false
        }

        fn resize_media(&self, _kind: PreviewKind) {}

        fn teardown_media(&self, _kind: PreviewKind) {}

        fn mount_binary(&self, _bytes: &[u8]) -> bool {
            self.binary.set(true);
            true
        }
    }

    #[test]
    fn binary_message_uses_the_display_path() {
        assert_eq!(
            super::binary_message("notes/a.bin"),
            "notes/a.bin is binary and is not shown as text."
        );
    }

    #[test]
    fn binary_message_is_the_only_display_path_sentence() {
        const HERE: &str = include_str!("binary.rs");
        const EDITOR: &str = include_str!("../../host/linux/common/worktree/editor.rs");
        let needle = concat!("} is binary and ", "is not shown as text.");
        assert_eq!(HERE.matches(needle).count(), 1);
        assert_eq!(EDITOR.matches(needle).count(), 0);
        assert_eq!(crate::window::WINDOW_ORACLE.matches(needle).count(), 0);
        assert!(EDITOR.contains("binary_message("));
        assert!(crate::window::WINDOW_ORACLE.contains("binary_message("));
    }

    #[test]
    fn fallback_mounts_when_nothing_else_matched() {
        let host = PreviewHost::new();
        let slot = Slot {
            binary: Cell::new(false),
        };
        let opened = host.open_fallback(&slot, Path::new("blob.bin"));
        assert!(opened.shown);
        assert!(slot.binary.get());
        assert!(host.is_mounted(RegisteredKind::Binary));
    }
}
