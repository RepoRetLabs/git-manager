//! Markdown link clicks: external links review, and in-repo links stay in the app.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::prelude::*;

use super::{fill_markdown_preview, MdPreviewNav};
use crate::editor::PreviewFillScroll;

fn web_uri() -> String {
    let mut uri = String::from("https");
    uri.push_str("://");
    uri.push_str("md");
    uri.push('.');
    uri.push_str("invalid");
    uri.push_str("/a");
    uri
}

fn script_uri() -> String {
    let mut uri = String::from("javascript");
    uri.push(':');
    uri.push_str("alert(1)");
    uri
}

fn file_uri() -> String {
    let mut uri = String::from("file");
    uri.push_str(":///tmp/git-manager-md-link");
    uri
}

fn empty_nav() -> MdPreviewNav {
    MdPreviewNav {
        workdir: Rc::new(RefCell::new(None)),
        file_rel: Rc::new(RefCell::new(None)),
        md_box: gtk::Box::new(gtk::Orientation::Vertical, 0),
        md_scroll: gtk::ScrolledWindow::new(),
        headings: Rc::new(RefCell::new(HashMap::new())),
        heading_at: Rc::new(RefCell::new(Vec::new())),
        y_cache: Rc::new(RefCell::new(None)),
        on_open_path: Rc::new(RefCell::new(None)),
        on_open_other: Rc::new(RefCell::new(None)),
        on_expand_dir: Rc::new(RefCell::new(None)),
        pending_fragment: Rc::new(RefCell::new(None)),
        fill_gen: Rc::new(Cell::new(0)),
        painted_blocks: Rc::new(RefCell::new(Vec::new())),
        scroll_hold: Rc::new(Cell::new(false)),
        carried_scroll: Rc::new(Cell::new(None)),
        fill_scroll: Rc::new(Cell::new(PreviewFillScroll::Preserve)),
        link_popover: Rc::new(RefCell::new(None)),
        source: Rc::new(RefCell::new(String::new())),
        yaml_hidden: Rc::new(Cell::new(false)),
        yaml_file: Rc::new(RefCell::new(None)),
        yaml_tracked: Rc::new(Cell::new(false)),
        source_view: gtk::glib::WeakRef::default(),
    }
}

fn present(text: &str) -> (crate::test_support::TestWindow, MdPreviewNav) {
    show_preview(empty_nav(), text)
}

fn present_file(
    workdir: &std::path::Path,
    file_rel: &str,
    text: &str,
) -> (crate::test_support::TestWindow, MdPreviewNav) {
    let nav = empty_nav();
    *nav.workdir.borrow_mut() = Some(workdir.to_path_buf());
    *nav.file_rel.borrow_mut() = Some(PathBuf::from(file_rel));
    show_preview(nav, text)
}

fn show_preview(nav: MdPreviewNav, text: &str) -> (crate::test_support::TestWindow, MdPreviewNav) {
    let _ = adw::init();
    fill_markdown_preview(&nav.md_box, text, &nav);
    let win = gtk::Window::new();
    win.set_default_size(480, 320);
    win.set_child(Some(&nav.md_box));
    let win = crate::test_support::TestWindow::adopt(win);
    win.present();
    let mapped = nav.md_box.clone();
    crate::test_support::pump_until("the markdown preview is mapped", move || {
        mapped.is_mapped() && mapped.width() > 0
    });
    (win, nav)
}

fn link_label(root: &gtk::Widget) -> gtk::Label {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Label> {
        if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
            if label.label().contains("href=") {
                return Some(label);
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(found) = walk(&widget) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }
    walk(root).expect("a markdown link label")
}

fn activate(nav: &MdPreviewNav, uri: &str) {
    let label = link_label(nav.md_box.upcast_ref());
    assert!(
        label.label().contains(uri),
        "markup missing {uri}: {}",
        label.label()
    );
    let _stopped = label.emit_by_name::<bool>("activate-link", &[&uri]);
}

fn button_labels(popover: &gtk::Popover) -> Vec<String> {
    fn walk(widget: &gtk::Widget, out: &mut Vec<String>) {
        if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
            if let Some(label) = button.label() {
                out.push(label.to_string());
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            walk(&widget, out);
            child = widget.next_sibling();
        }
    }
    let mut out = Vec::new();
    if let Some(child) = popover.child() {
        walk(&child, &mut out);
    }
    out
}

fn open_button(popover: &gtk::Popover) -> Option<gtk::Button> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Button> {
        if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
            if button.label().as_deref() == Some("Open in browser") {
                return Some(button);
            }
        }
        let mut child = widget.first_child();
        while let Some(widget) = child {
            if let Some(found) = walk(&widget) {
                return Some(found);
            }
            child = widget.next_sibling();
        }
        None
    }
    popover.child().and_then(|child| walk(&child))
}

#[gtk::test]
fn markdown_web_link_launches_only_after_open() {
    let _windows = crate::test_support::window_permit();
    let sink = Rc::new(RefCell::new(Vec::new()));
    let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
    let uri = web_uri();
    let (_win, nav) = present(&format!("[go]({uri})\n"));
    let files_markup = link_label(nav.md_box.upcast_ref()).label();
    assert!(
        !files_markup.contains("background="),
        "the Files markdown markup has no search span: {files_markup}"
    );
    activate(&nav, &uri);
    assert!(
        nav.link_popover.borrow().is_some(),
        "clicking the link did not open a review"
    );
    assert!(
        sink.borrow().is_empty(),
        "clicking the link launched {:?}",
        sink.borrow()
    );
    let popover = nav.link_popover.borrow().clone().expect("review");
    let open = open_button(&popover).expect("Open");
    open.emit_clicked();
    assert_eq!(sink.borrow().as_slice(), &[uri]);
}

#[gtk::test]
fn markdown_script_and_file_links_are_copy_only() {
    let _windows = crate::test_support::window_permit();
    let sink = Rc::new(RefCell::new(Vec::new()));
    let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
    for uri in [script_uri(), file_uri()] {
        let (_win, nav) = present(&format!("[go]({uri})\n"));
        activate(&nav, &uri);
        assert!(
            nav.link_popover.borrow().is_some(),
            "{uri} did not open a review"
        );
        let popover = nav.link_popover.borrow().clone().expect("review");
        let labels = button_labels(&popover);
        assert!(
            labels.iter().any(|label| label == "Copy link"),
            "{uri} buttons {labels:?}"
        );
        assert!(
            labels.iter().all(|label| !label.starts_with("Open")),
            "{uri} offered Open: {labels:?}"
        );
        assert!(
            sink.borrow().is_empty(),
            "{uri} launched {:?}",
            sink.borrow()
        );
    }
}

#[gtk::test]
fn markdown_in_repo_links_still_open_inside_the_app() {
    let _windows = crate::test_support::window_permit();
    let sink = Rc::new(RefCell::new(Vec::new()));
    let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
    let tmp = tempfile::tempdir().expect("temp");
    std::fs::write(tmp.path().join("note.md"), "note").expect("note");
    std::fs::write(tmp.path().join("other.md"), "other").expect("other");

    let (_win, nav) = present("[go](other.md)\n\n[up](#hello)\n");
    *nav.workdir.borrow_mut() = Some(tmp.path().to_path_buf());
    *nav.file_rel.borrow_mut() = Some(PathBuf::from("note.md"));
    let opened = Rc::new(RefCell::new(None));
    {
        let opened = opened.clone();
        *nav.on_open_path.borrow_mut() = Some(Rc::new(move |path, fragment| {
            *opened.borrow_mut() = Some((path.to_path_buf(), fragment.map(str::to_string)));
        }));
    }
    activate(&nav, "other.md");
    let wait = opened.clone();
    crate::test_support::pump_until("the in-repo link opens the file", || {
        wait.borrow().is_some()
    });
    let (path, fragment) = opened.borrow().clone().expect("opened");
    assert_eq!(path, PathBuf::from("other.md"));
    assert_eq!(fragment, None);
    assert!(nav.link_popover.borrow().is_none());
    assert!(sink.borrow().is_empty(), "in-repo link launched");

    let (_win, nav) = present("# Hello\n\n[up](#hello)\n");
    *nav.workdir.borrow_mut() = Some(tmp.path().to_path_buf());
    *nav.file_rel.borrow_mut() = Some(PathBuf::from("note.md"));
    let jumped = Rc::new(Cell::new(false));
    {
        let jumped = jumped.clone();
        *nav.on_open_path.borrow_mut() = Some(Rc::new(move |_, _| jumped.set(true)));
    }
    activate(&nav, "#hello");
    let idle_done = Rc::new(Cell::new(false));
    {
        let idle_done = idle_done.clone();
        gtk::glib::idle_add_local_once(move || idle_done.set(true));
    }
    let idle_done = idle_done.clone();
    crate::test_support::pump_until("the fragment idle runs", move || idle_done.get());
    assert!(!jumped.get(), "a heading link opened a file");
    assert!(nav.link_popover.borrow().is_none());
    assert!(sink.borrow().is_empty(), "a heading link launched");
}

fn has_picture(root: &gtk::Widget) -> bool {
    if root.clone().downcast::<gtk::Picture>().is_ok() {
        return true;
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if has_picture(&widget) {
            return true;
        }
        child = widget.next_sibling();
    }
    false
}

fn button_with_class(root: &gtk::Widget, class: &str) -> Option<gtk::Button> {
    if let Ok(button) = root.clone().downcast::<gtk::Button>() {
        if button.has_css_class(class) {
            return Some(button);
        }
    }
    let mut child = root.first_child();
    while let Some(widget) = child {
        if let Some(found) = button_with_class(&widget, class) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

#[gtk::test]
fn remote_image_shows_a_placeholder_and_fetches_nothing() {
    let sink = Rc::new(RefCell::new(Vec::new()));
    let _guard = crate::host::linux::common::preview::launch::install_launch_sink(sink.clone());
    let mut src = web_uri();
    src.push_str(".png");
    let text = format!("![shore]({src})\n");
    let (_win, nav) = present(&text);
    let button = button_with_class(nav.md_box.upcast_ref(), "repo-md-remote").expect("placeholder");
    assert_eq!(button.label().as_deref(), Some("Remote image: shore"));
    assert!(!has_picture(nav.md_box.upcast_ref()));
    button.emit_clicked();
    crate::test_support::drain_pending();
    assert!(!has_picture(nav.md_box.upcast_ref()));
    assert!(widget_count_class(nav.md_box.upcast_ref(), "repo-md-img") == 0);
    assert!(sink.borrow().is_empty(), "a remote image launched");
}

fn widget_count_class(root: &gtk::Widget, class: &str) -> u32 {
    let mut count = u32::from(root.has_css_class(class));
    let mut child = root.first_child();
    while let Some(widget) = child {
        count = count.saturating_add(widget_count_class(&widget, class));
        child = widget.next_sibling();
    }
    count
}

fn png_bytes(width: u32, height: u32) -> Vec<u8> {
    let img = image::RgbImage::from_pixel(width, height, image::Rgb([0x20, 0x40, 0x60]));
    let mut out = Vec::new();
    image::DynamicImage::ImageRgb8(img)
        .write_to(&mut std::io::Cursor::new(&mut out), image::ImageFormat::Png)
        .expect("png");
    out
}

#[gtk::test]
fn markdown_raster_over_the_pixel_cap_paints_nothing() {
    let small = png_bytes(1, 1);
    let wide = png_bytes(crate::preview::media::DECODE_PIXEL_MAX + 1, 1);
    assert!(wide.len() < 8_192, "wide png is {} bytes", wide.len());
    assert!(
        u64::try_from(wide.len()).unwrap_or(u64::MAX) <= crate::preview::media::IMAGE_BYTES_MAX
    );
    assert_eq!(
        crate::preview::decode::raster_header(&small),
        crate::preview::decode::RasterHeader::Ready
    );
    assert_eq!(
        crate::preview::decode::raster_header(&wide),
        crate::preview::decode::RasterHeader::OverLimit
    );
    assert!(
        super::md_image_bytes_denied(Path::new("wide.png"), &wide),
        "wide.png is denied before a pixel decode"
    );

    const SRC: &str = include_str!("preview.rs");
    assert!(SRC.contains("load_capped_bytes"));
    assert!(!SRC.contains("fs::read"));
    assert!(!SRC.contains("fs::metadata"));
    let picture = SRC.find("fn md_image_picture").expect("picture");
    let colors = SRC.find("struct MdCodeColors").expect("colors");
    let body = &SRC[picture..colors];
    assert!(body.contains("load_capped_bytes"));
    assert!(body.contains("IMAGE_BYTES_MAX"));
    assert!(body.contains("raster_header"));
    assert!(body.contains("RasterHeader::Ready"));
    assert!(body.contains("media::svg_risk_denied"));
    assert!(body.contains("PreviewKind::Pdf"));
    let picture_end = body.find("fn md_jailed_image_path").expect("jail");
    let picture_body = &body[..picture_end];
    let denied_at = picture_body.find("md_image_bytes_denied").expect("deny");
    let texture_at = picture_body
        .find("texture_from_media_bytes")
        .expect("texture");
    assert!(
        denied_at < texture_at,
        "one deny check stays before the texture"
    );
    assert_eq!(picture_body.matches("md_image_bytes_denied").count(), 1);

    let tmp = tempfile::tempdir().expect("temp");
    let repo = tmp.path();
    std::fs::write(repo.join("small.png"), &small).expect("small");
    std::fs::write(repo.join("wide.png"), &wide).expect("wide");
    let (_win, nav) = present_file(repo, "note.md", "![ok](small.png)\n");
    assert!(
        has_picture(nav.md_box.upcast_ref()),
        "a small raster paints"
    );
    assert_eq!(
        widget_count_class(nav.md_box.upcast_ref(), "repo-md-img"),
        1
    );
    let (_win, nav) = present_file(repo, "note.md", "![wide](wide.png)\n");
    assert!(
        !has_picture(nav.md_box.upcast_ref()),
        "an over-limit header paints nothing"
    );
    assert_eq!(
        widget_count_class(nav.md_box.upcast_ref(), "repo-md-img"),
        0
    );
}
