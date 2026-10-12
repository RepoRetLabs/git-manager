//! Fallback page when no previewer matches. The file is not shown as text.

use std::path::Path;

use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};

const KINDS: &[RegisteredKind] = &[RegisteredKind::Binary];

/// Registered fallback. [`matches`](Previewer::matches) stays false so a
/// header that disagrees with the name does not become this page.
/// The host mounts it when the caller asks for the fallback.
pub struct BinaryPreviewer;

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
