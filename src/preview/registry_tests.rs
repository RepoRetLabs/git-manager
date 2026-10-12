use std::cell::{Cell, RefCell};
use std::path::Path;

use gtk::glib::prelude::ObjectExt;
use gtk::prelude::Cast;

use super::{
    byte_cap_for_media, find, len_allowed, Opened, PreviewHost, PreviewSlot, RegisteredKind,
    REGISTRY,
};
use crate::workdir::EDITOR_TEXT_MAX;
use crate::preview::media::{self, PreviewKind, IMAGE_BYTES_MAX, PDF_BYTES_MAX};

struct Row<'a> {
    path: &'a str,
    sniff: Option<&'a [u8]>,
    kind: Option<PreviewKind>,
}

#[test]
fn registry_matches_preview_kind_and_refuses_a_disagreement() {
    let jpeg = [0xFF, 0xD8, 0xFF, 0xE0];
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let bmp = *b"BM";
    let pdf = *b"%PDF-1.7";
    let svg = *b"<svg></svg>";
    let xml_svg = *b"<?xml version=\"1.0\"?><svg></svg>";
    let rows = [
        Row {
            path: "a.jpg",
            sniff: None,
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.JPEG",
            sniff: None,
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.Png",
            sniff: None,
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.bmp",
            sniff: None,
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.svg",
            sniff: None,
            kind: Some(PreviewKind::Svg),
        },
        Row {
            path: "A.PDF",
            sniff: None,
            kind: Some(PreviewKind::Pdf),
        },
        Row {
            path: "a.jpg",
            sniff: Some(&jpeg),
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.png",
            sniff: Some(&png),
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.bmp",
            sniff: Some(&bmp),
            kind: Some(PreviewKind::Raster),
        },
        Row {
            path: "a.pdf",
            sniff: Some(&pdf),
            kind: Some(PreviewKind::Pdf),
        },
        Row {
            path: "a.svg",
            sniff: Some(&svg),
            kind: Some(PreviewKind::Svg),
        },
        Row {
            path: "a.svg",
            sniff: Some(&xml_svg),
            kind: Some(PreviewKind::Svg),
        },
        Row {
            path: "README.md",
            sniff: None,
            kind: None,
        },
        Row {
            path: "src/main.rs",
            sniff: Some(&jpeg),
            kind: None,
        },
        Row {
            path: "LICENSE",
            sniff: None,
            kind: None,
        },
        Row {
            path: "noext",
            sniff: Some(&jpeg),
            kind: None,
        },
        Row {
            path: "notes.txt",
            sniff: None,
            kind: None,
        },
        Row {
            path: "notes.txt",
            sniff: Some(&png),
            kind: None,
        },
    ];
    for row in rows {
        let rel = Path::new(row.path);
        let kind = media::preview_kind(rel, row.sniff);
        assert_eq!(kind, row.kind, "{}", row.path);
        let found = find(rel, row.sniff).and_then(|item| {
            item.kinds()
                .first()
                .copied()
                .and_then(RegisteredKind::as_media)
        });
        assert_eq!(found, kind, "{}", row.path);
    }

    assert_eq!(media::preview_kind(Path::new("a.pdf"), Some(&png)), None);
    assert!(find(Path::new("a.pdf"), Some(&png)).is_none());
    let sniffed = png.to_vec();
    assert!(std::str::from_utf8(&sniffed).is_err());

    let svg_named_pdf = *b"<svg></svg>";
    assert_eq!(
        media::preview_kind(Path::new("notes.pdf"), Some(&svg_named_pdf)),
        None
    );
    assert!(find(Path::new("notes.pdf"), Some(&svg_named_pdf)).is_none());
    assert!(std::str::from_utf8(&svg_named_pdf).is_ok());

    assert_eq!(byte_cap_for_media(PreviewKind::Raster), IMAGE_BYTES_MAX);
    assert_eq!(byte_cap_for_media(PreviewKind::Svg), IMAGE_BYTES_MAX);
    assert_eq!(byte_cap_for_media(PreviewKind::Pdf), PDF_BYTES_MAX);
    assert_eq!(media::media_byte_cap(PreviewKind::Raster), IMAGE_BYTES_MAX);
    assert_eq!(media::media_byte_cap(PreviewKind::Pdf), PDF_BYTES_MAX);
    let markdown = find(Path::new("README.md"), Some(b"# title\n")).expect("markdown");
    assert_eq!(markdown.byte_cap(), EDITOR_TEXT_MAX);
    assert!(REGISTRY.iter().all(|item| !item.supports_sides()));
    assert!(!len_allowed(
        IMAGE_BYTES_MAX,
        (IMAGE_BYTES_MAX as usize).saturating_add(1)
    ));
    assert!(len_allowed(PDF_BYTES_MAX, PDF_BYTES_MAX as usize));
}

struct Rec {
    mounts: Cell<u32>,
    refreshes: Cell<u32>,
    teardowns: Cell<u32>,
    resizes: Cell<u32>,
    held: RefCell<Option<gtk::Box>>,
}

impl Rec {
    fn new() -> Self {
        Self {
            mounts: Cell::new(0),
            refreshes: Cell::new(0),
            teardowns: Cell::new(0),
            resizes: Cell::new(0),
            held: RefCell::new(None),
        }
    }

    fn weak(&self) -> gtk::glib::WeakRef<gtk::Box> {
        self.held
            .borrow()
            .as_ref()
            .expect("mounted widget")
            .downgrade()
    }
}

impl PreviewSlot for Rec {
    fn mount_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
        self.mounts.set(self.mounts.get().saturating_add(1));
        let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
        self.held.replace(Some(box_));
        true
    }

    fn refresh_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
        self.refreshes.set(self.refreshes.get().saturating_add(1));
        true
    }

    fn resize_media(&self, _kind: PreviewKind) {
        self.resizes.set(self.resizes.get().saturating_add(1));
    }

    fn teardown_media(&self, _kind: PreviewKind) {
        self.teardowns.set(self.teardowns.get().saturating_add(1));
        self.held.borrow_mut().take();
    }

    fn mount_markdown(&self, bytes: &[u8]) -> bool {
        self.mount_media(PreviewKind::Raster, bytes)
    }

    fn refresh_markdown(&self, bytes: &[u8]) -> bool {
        self.refresh_media(PreviewKind::Raster, bytes)
    }

    fn resize_markdown(&self) {
        self.resize_media(PreviewKind::Raster);
    }

    fn teardown_markdown(&self) {
        self.teardown_media(PreviewKind::Raster);
    }

    fn widget_for(&self, _kind: RegisteredKind) -> Option<gtk::Widget> {
        self.held.borrow().clone().map(|widget| widget.upcast())
    }
}

fn init_gtk() {
    let _ = adw::init();
}

#[test]
fn over_cap_markdown_does_not_mount() {
    let host = PreviewHost::new();
    let slot = Rec::new();
    let big = vec![b'a'; (EDITOR_TEXT_MAX as usize).saturating_add(1)];
    let opened = host.open(&slot, Path::new("README.md"), Some(&big), &big, false);
    assert_eq!(
        opened,
        Opened {
            shown: false,
            sides: false
        }
    );
    assert_eq!(host.mount_count(), 0);
    assert_eq!(slot.mounts.get(), 0);
}

#[gtk::test]
fn show_mounts_once_and_a_closed_preview_is_freed() {
    let _windows = crate::test_support::window_permit();
    init_gtk();
    let host = PreviewHost::new();
    let slot = Rec::new();
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let opened = host.open(&slot, Path::new("shot.png"), Some(&png), &png, true);
    assert!(opened.shown);
    assert!(!opened.sides);
    assert_eq!(host.mount_count(), 1);
    assert_eq!(slot.mounts.get(), 1);
    assert_eq!(slot.teardowns.get(), 0);
    assert_eq!(slot.resizes.get(), 1);
    let weak = slot.weak();
    assert!(weak.upgrade().is_some());

    let refreshed = host.refresh(&slot, Path::new("shot.png"), Some(&png), &png, false);
    assert!(refreshed.shown);
    assert!(!refreshed.sides);
    assert_eq!(host.mount_count(), 1);
    assert_eq!(slot.refreshes.get(), 1);

    host.close(&slot);
    assert_eq!(host.teardown_count(), 1);
    assert_eq!(slot.teardowns.get(), 1);
    crate::test_support::drain_pending();
    assert!(weak.upgrade().is_none(), "a closed preview was not freed");

    let again = host.open(&slot, Path::new("shot.png"), Some(&png), &png, false);
    assert!(again.shown);
    assert_eq!(host.mount_count(), 2);
    assert_eq!(slot.mounts.get(), 2);
    host.close(&slot);
    assert_eq!(host.teardown_count(), 2);
    assert_eq!(slot.teardowns.get(), 2);

    let pdf_png = host.open(&slot, Path::new("a.pdf"), Some(&png), &png, false);
    assert!(!pdf_png.shown);
    assert_eq!(host.mount_count(), 2);
}

fn bmp_file_header(size: u32, offset: u32) -> [u8; 14] {
    let mut bytes = [0u8; 14];
    bytes[0] = b'B';
    bytes[1] = b'M';
    bytes[2..6].copy_from_slice(&size.to_le_bytes());
    bytes[10..14].copy_from_slice(&offset.to_le_bytes());
    bytes
}

#[test]
fn a_pdf_whose_junk_starts_with_bm_stays_a_pdf() {
    let short = *b"BM";
    assert_eq!(
        media::preview_kind(Path::new("notes.pdf"), Some(&short)),
        Some(PreviewKind::Pdf)
    );
    assert!(find(Path::new("notes.pdf"), Some(&short)).is_some());
    assert_eq!(
        media::magic_kind(&short),
        None,
        "two bytes are not a BMP header"
    );

    let mut junk = b"BMjunk".to_vec();
    junk.extend_from_slice(b"%PDF-1.7\n");
    assert_eq!(
        media::preview_kind(Path::new("notes.pdf"), Some(&junk)),
        Some(PreviewKind::Pdf)
    );
    assert_eq!(media::magic_kind(&junk), Some(PreviewKind::Pdf));

    let header = bmp_file_header(64, 14);
    assert_eq!(
        media::preview_kind(Path::new("a.bmp"), Some(&header)),
        Some(PreviewKind::Raster)
    );
    assert_eq!(
        media::preview_kind(Path::new("notes.pdf"), Some(&header)),
        None,
        "a real BMP header still disagrees with a PDF name"
    );
    let mut both = header.to_vec();
    both.extend_from_slice(b"%PDF-1.7\n");
    assert_eq!(
        media::preview_kind(Path::new("notes.pdf"), Some(&both)),
        Some(PreviewKind::Pdf),
        "%PDF inside 1024 bytes wins over a BMP header"
    );
    assert_eq!(
        media::preview_kind(Path::new("shot.bmp"), Some(&both)),
        None
    );
}

struct Kept {
    mounts: Cell<u32>,
    teardowns: Cell<u32>,
    current: RefCell<Option<gtk::Box>>,
    kept: RefCell<Vec<gtk::Box>>,
}

impl Kept {
    fn new() -> Self {
        Self {
            mounts: Cell::new(0),
            teardowns: Cell::new(0),
            current: RefCell::new(None),
            kept: RefCell::new(Vec::new()),
        }
    }

    fn weak_current(&self) -> gtk::glib::WeakRef<gtk::Box> {
        self.current
            .borrow()
            .as_ref()
            .expect("mounted widget")
            .downgrade()
    }
}

impl PreviewSlot for Kept {
    fn mount_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
        let previous = self.current.borrow().clone();
        if let Some(old) = previous {
            self.kept.borrow_mut().push(old);
        }
        self.mounts.set(self.mounts.get().saturating_add(1));
        let widget = gtk::Box::new(gtk::Orientation::Vertical, 0);
        *self.current.borrow_mut() = Some(widget);
        true
    }

    fn refresh_media(&self, _kind: PreviewKind, _bytes: &[u8]) -> bool {
        true
    }

    fn resize_media(&self, _kind: PreviewKind) {}

    fn teardown_media(&self, _kind: PreviewKind) {
        self.teardowns.set(self.teardowns.get().saturating_add(1));
        self.current.borrow_mut().take();
        self.kept.borrow_mut().clear();
    }

    fn widget_for(&self, _kind: RegisteredKind) -> Option<gtk::Widget> {
        self.current.borrow().clone().map(|widget| widget.upcast())
    }
}

#[gtk::test]
fn opening_another_preview_tears_the_old_one_down_once() {
    let _windows = crate::test_support::window_permit();
    init_gtk();
    let host = PreviewHost::new();
    let slot = Kept::new();
    let png = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
    let first = host.open(&slot, Path::new("shot.png"), Some(&png), &png, false);
    assert!(first.shown);
    assert_eq!(slot.teardowns.get(), 0);
    let weak = slot.weak_current();
    assert!(weak.upgrade().is_some());

    let pdf = *b"%PDF-1.7";
    let second = host.open(&slot, Path::new("notes.pdf"), Some(&pdf), &pdf, false);
    assert!(second.shown);
    assert_eq!(slot.mounts.get(), 2);
    assert_eq!(
        slot.teardowns.get(),
        1,
        "the old previewer tears down once"
    );
    assert_eq!(host.teardown_count(), 1);
    crate::test_support::drain_pending();
    assert!(
        weak.upgrade().is_none(),
        "the old slot stays until that teardown"
    );
}
