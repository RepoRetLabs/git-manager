//! Read-only Markdown preview. The editor keeps the buffer, undo, and scroll.

use std::path::Path;

use super::super::markdown;
use super::super::registry::{PreviewSlot, Previewer, RegisteredKind};
use crate::workdir::EDITOR_TEXT_MAX;

const KINDS: &[RegisteredKind] = &[RegisteredKind::Markdown];

/// Registered Markdown row. Mounting paints the preview. It does not edit.
pub struct MarkdownPreviewer;

impl Previewer for MarkdownPreviewer {
    fn kinds(&self) -> &'static [RegisteredKind] {
        KINDS
    }

    fn matches(&self, rel: &Path, sniff: Option<&[u8]>) -> bool {
        if !markdown::is_markdown_path(rel) {
            return false;
        }
        match sniff {
            None => true,
            Some(bytes) => super::text::is_text_bytes(bytes),
        }
    }

    fn byte_cap(&self) -> u64 {
        EDITOR_TEXT_MAX
    }

    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.mount_markdown(bytes)
    }

    fn resize(&self, slot: &dyn PreviewSlot) {
        slot.resize_markdown();
    }

    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool {
        slot.refresh_markdown(bytes)
    }

    fn teardown(&self, slot: &dyn PreviewSlot) {
        slot.teardown_markdown();
    }
}
