//! One table of previewers and one host for Files, History, and Markdown.
//!
//! Extension selects a heavy decoder. Header bytes confirm it. When they
//! name a different kind, nothing in this table mounts that decoder.
//! Markdown stays read-only: the editor keeps the buffer, undo, and scroll.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::glib;
use gtk::glib::prelude::ObjectExt;

use super::media::PreviewKind;

/// Kind a row in [`REGISTRY`] can mount.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum RegisteredKind {
    Raster,
    Svg,
    Pdf,
    Markdown,
    Text,
    Binary,
}

impl RegisteredKind {
    #[must_use]
    pub const fn as_media(self) -> Option<PreviewKind> {
        match self {
            Self::Raster => Some(PreviewKind::Raster),
            Self::Svg => Some(PreviewKind::Svg),
            Self::Pdf => Some(PreviewKind::Pdf),
            Self::Markdown | Self::Text | Self::Binary => None,
        }
    }
}

/// What one show did. `sides` is true only when the previewer and the caller
/// both asked for a paired surface. No shipped previewer does.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Opened {
    pub shown: bool,
    pub sides: bool,
}

impl Opened {
    const fn hidden() -> Self {
        Self {
            shown: false,
            sides: false,
        }
    }
}

/// Surface the host mounts into. The widget stays with the surface.
pub trait PreviewSlot {
    fn mount_media(&self, kind: PreviewKind, bytes: &[u8]) -> bool;
    fn refresh_media(&self, kind: PreviewKind, bytes: &[u8]) -> bool;
    fn resize_media(&self, kind: PreviewKind);
    fn teardown_media(&self, kind: PreviewKind);
    fn mount_markdown(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn refresh_markdown(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn resize_markdown(&self) {}
    fn teardown_markdown(&self) {}
    fn mount_text(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn refresh_text(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn resize_text(&self) {}
    fn teardown_text(&self) {}
    /// The slot shows its binary page. Callers do not switch to that page themselves.
    fn mount_binary(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn refresh_binary(&self, bytes: &[u8]) -> bool {
        let _ = bytes;
        false
    }
    fn resize_binary(&self) {}
    fn teardown_binary(&self) {}
    fn show_over_limit(&self, kind: RegisteredKind) -> bool {
        let _ = kind;
        false
    }
    fn widget_for(&self, kind: RegisteredKind) -> Option<gtk::Widget> {
        let _ = kind;
        None
    }
}

/// One registered previewer. Limits live on the row, not at the call site.
pub trait Previewer: Sync {
    fn kinds(&self) -> &'static [RegisteredKind];
    fn matches(&self, rel: &Path, sniff: Option<&[u8]>) -> bool;
    fn byte_cap(&self) -> u64;
    fn supports_sides(&self) -> bool {
        false
    }
    fn mount(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool;
    fn resize(&self, slot: &dyn PreviewSlot);
    fn refresh(&self, slot: &dyn PreviewSlot, bytes: &[u8]) -> bool;
    fn teardown(&self, slot: &dyn PreviewSlot);
    fn over_limit(&self, slot: &dyn PreviewSlot) -> bool {
        let _ = slot;
        false
    }
}

static RASTER: super::previewers::RasterPreviewer = super::previewers::RasterPreviewer;
static SVG: crate::host::linux::common::preview::svg::SvgPreviewer =
    crate::host::linux::common::preview::svg::SvgPreviewer;
static PDF: super::previewers::PdfPreviewer = super::previewers::PdfPreviewer;
static MARKDOWN: super::previewers::MarkdownPreviewer = super::previewers::MarkdownPreviewer;
static TEXT: super::previewers::TextPreviewer = super::previewers::TextPreviewer;
static BINARY: super::previewers::BinaryPreviewer = super::previewers::BinaryPreviewer;

/// Raster, SVG, PDF, read-only Markdown, then text. The first match wins.
/// The binary row matches nothing. The host mounts it only as a fallback.
pub static REGISTRY: &[&dyn Previewer] = &[&RASTER, &SVG, &PDF, &MARKDOWN, &TEXT, &BINARY];

/// The first row that matches `rel`, or `None`.
#[must_use]
pub fn find(rel: &Path, sniff: Option<&[u8]>) -> Option<&'static dyn Previewer> {
    REGISTRY
        .iter()
        .copied()
        .find(|item| item.matches(rel, sniff))
}

/// Cap declared by the media row for `kind`.
#[must_use]
pub fn byte_cap_for_media(kind: PreviewKind) -> u64 {
    REGISTRY
        .iter()
        .find_map(|item| {
            let registered = item.kinds().first().copied()?;
            (registered.as_media() == Some(kind)).then(|| item.byte_cap())
        })
        .unwrap_or(0)
}

#[must_use]
pub fn len_allowed(cap: u64, len: usize) -> bool {
    u64::try_from(len).is_ok_and(|n| n <= cap)
}

struct HostInner {
    mounted: Cell<Option<u16>>,
    path: RefCell<Option<PathBuf>>,
    widget: RefCell<Option<glib::WeakRef<gtk::Widget>>>,
    #[cfg(test)]
    mounts: Cell<u32>,
    #[cfg(test)]
    teardowns: Cell<u32>,
}

/// Mounts at most one registry row at a time.
/// The host keeps a weak handle. The slot owns the widget.
#[derive(Clone)]
pub struct PreviewHost {
    inner: Rc<HostInner>,
}

impl PreviewHost {
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Rc::new(HostInner {
                mounted: Cell::new(None),
                path: RefCell::new(None),
                widget: RefCell::new(None),
                #[cfg(test)]
                mounts: Cell::new(0),
                #[cfg(test)]
                teardowns: Cell::new(0),
            }),
        }
    }

    /// Tear down the current row, then mount the match for `rel`.
    pub fn open(
        &self,
        slot: &dyn PreviewSlot,
        rel: &Path,
        sniff: Option<&[u8]>,
        bytes: &[u8],
        prefer_sides: bool,
    ) -> Opened {
        self.present(slot, rel, sniff, bytes, prefer_sides, false)
    }

    /// Refresh when the same row is already mounted for `rel`. Otherwise open.
    pub fn refresh(
        &self,
        slot: &dyn PreviewSlot,
        rel: &Path,
        sniff: Option<&[u8]>,
        bytes: &[u8],
        prefer_sides: bool,
    ) -> Opened {
        self.present(slot, rel, sniff, bytes, prefer_sides, true)
    }

    pub fn close(&self, slot: &dyn PreviewSlot) {
        self.teardown_current(slot);
    }

    /// The file is past the raster byte cap and was not loaded.
    /// The limit page mounts when this row accepts it.
    pub fn open_over_limit(&self, slot: &dyn PreviewSlot, rel: &Path) -> Opened {
        let Some(index) = index_of(RegisteredKind::Raster) else {
            return Opened::hidden();
        };
        let Some(previewer) = REGISTRY.get(usize::from(index)) else {
            return Opened::hidden();
        };
        self.teardown_current(slot);
        if !previewer.over_limit(slot) {
            return Opened::hidden();
        }
        self.remember(slot, index, rel);
        Opened {
            shown: true,
            sides: false,
        }
    }

    /// Mount the binary page. A header that disagrees with the name does not.
    pub fn open_fallback(&self, slot: &dyn PreviewSlot, rel: &Path) -> Opened {
        let Some(index) = index_of(RegisteredKind::Binary) else {
            return Opened::hidden();
        };
        let Some(previewer) = REGISTRY.get(usize::from(index)) else {
            return Opened::hidden();
        };
        self.teardown_current(slot);
        if !previewer.mount(slot, &[]) {
            return Opened::hidden();
        }
        self.remember(slot, index, rel);
        previewer.resize(slot);
        Opened {
            shown: true,
            sides: false,
        }
    }

    pub fn close_if(&self, slot: &dyn PreviewSlot, kind: RegisteredKind) {
        if self.is_mounted(kind) {
            self.teardown_current(slot);
        }
    }

    #[must_use]
    pub fn is_mounted(&self, kind: RegisteredKind) -> bool {
        self.inner.mounted.get().is_some_and(|index| {
            REGISTRY
                .get(usize::from(index))
                .and_then(|item| item.kinds().first().copied())
                == Some(kind)
        })
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn mount_count(&self) -> u32 {
        self.inner.mounts.get()
    }

    #[cfg(test)]
    #[must_use]
    pub(crate) fn teardown_count(&self) -> u32 {
        self.inner.teardowns.get()
    }

    fn present(
        &self,
        slot: &dyn PreviewSlot,
        rel: &Path,
        sniff: Option<&[u8]>,
        bytes: &[u8],
        prefer_sides: bool,
        reuse: bool,
    ) -> Opened {
        let Some(index) = find_index(rel, sniff) else {
            return Opened::hidden();
        };
        let Some(previewer) = REGISTRY.get(usize::from(index)) else {
            return Opened::hidden();
        };
        let cap = previewer.byte_cap();
        if !len_allowed(cap, bytes.len()) {
            let raster = previewer.kinds().first().copied() == Some(RegisteredKind::Raster);
            if !raster {
                return Opened::hidden();
            }
            self.teardown_current(slot);
            if !previewer.over_limit(slot) {
                return Opened::hidden();
            }
            self.remember(slot, index, rel);
            return Opened {
                shown: true,
                sides: false,
            };
        }
        let sides = prefer_sides && previewer.supports_sides();
        let same = {
            let current = self.inner.path.borrow();
            self.inner.mounted.get() == Some(index) && current.as_deref() == Some(rel)
        };
        if reuse && same {
            let shown = previewer.refresh(slot, bytes);
            return Opened { shown, sides };
        }
        self.teardown_current(slot);
        if !previewer.mount(slot, bytes) {
            return Opened {
                shown: false,
                sides,
            };
        }
        self.remember(slot, index, rel);
        previewer.resize(slot);
        Opened { shown: true, sides }
    }

    fn remember(&self, slot: &dyn PreviewSlot, index: u16, rel: &Path) {
        #[cfg(test)]
        self.inner
            .mounts
            .set(self.inner.mounts.get().saturating_add(1));
        let kind = REGISTRY
            .get(usize::from(index))
            .and_then(|item| item.kinds().first().copied());
        if let Some(kind) = kind {
            if let Some(widget) = slot.widget_for(kind) {
                let weak = widget.downgrade();
                drop(widget);
                *self.inner.widget.borrow_mut() = Some(weak);
            }
        }
        self.inner.mounted.set(Some(index));
        *self.inner.path.borrow_mut() = Some(rel.to_path_buf());
    }

    fn teardown_current(&self, slot: &dyn PreviewSlot) {
        let Some(index) = self.inner.mounted.take() else {
            return;
        };
        self.inner.path.borrow_mut().take();
        self.inner.widget.borrow_mut().take();
        #[cfg(test)]
        self.inner
            .teardowns
            .set(self.inner.teardowns.get().saturating_add(1));
        if let Some(previewer) = REGISTRY.get(usize::from(index)) {
            previewer.teardown(slot);
        }
    }
}

impl Default for PreviewHost {
    fn default() -> Self {
        Self::new()
    }
}

fn find_index(rel: &Path, sniff: Option<&[u8]>) -> Option<u16> {
    let kind = find(rel, sniff)?.kinds().first().copied()?;
    index_of(kind)
}

fn index_of(kind: RegisteredKind) -> Option<u16> {
    let index = REGISTRY
        .iter()
        .position(|item| item.kinds().first().copied() == Some(kind))?;
    u16::try_from(index).ok()
}

#[cfg(test)]
#[path = "registry_tests.rs"]
mod registry_tests;
