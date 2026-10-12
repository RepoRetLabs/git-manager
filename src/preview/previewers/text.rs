//! Read-only text preview. The source view stays in the editor.
//! Editing, undo, and scroll are not moved here.

use std::path::Path;

use super::super::markdown;
use super::super::media;
use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};
use crate::workdir::EDITOR_TEXT_MAX;

const KINDS: &[RegisteredKind] = &[RegisteredKind::Text];

/// Bytes the source view can show. A zero byte is binary.
#[must_use]
pub(crate) fn is_text_bytes(bytes: &[u8]) -> bool {
    !bytes.contains(&0) && std::str::from_utf8(bytes).is_ok()
}

/// Registered text row. The slot already owns the source view.
pub struct TextPreviewer;

impl Previewer for TextPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, rel: &Path, sniff: Option<&[u8]>) -> bool {
        // A media name stays with that row, including when the header disagrees.
        if markdown::is_markdown_path(rel) || media::preview_kind(rel, None).is_some() {
            return false;
        }
        match sniff {
            Some(bytes) => is_text_bytes(bytes),
            None => false,
        }
    }

    fn byte_cap(&self) -> u64 {
        EDITOR_TEXT_MAX
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_text(bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_text();
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_text(bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_text();
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::super::super::registry::{find, RegisteredKind};

    #[test]
    fn utf8_text_matches_and_a_disagreement_does_not() {
        let text = find(Path::new("notes.txt"), Some(b"hello")).expect("text");
        assert_eq!(text.kinds().first().copied(), Some(RegisteredKind::Text));
        assert!(find(Path::new("notes.txt"), None).is_none());
        assert!(find(Path::new("blob.bin"), Some(&[0, 1, 2])).is_none());
        let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        assert!(find(Path::new("a.pdf"), Some(&png)).is_none());
        let svg = *b"<svg></svg>";
        assert!(find(Path::new("notes.pdf"), Some(&svg)).is_none());
        let markdown = find(Path::new("README.md"), Some(b"# title\n")).expect("markdown");
        assert_eq!(
            markdown.kinds().first().copied(),
            Some(RegisteredKind::Markdown)
        );
    }
}
