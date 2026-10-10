//! Review shots of the repository card.
//!
//! Ignored unless `GM_VISUAL` is `1`. This module only reads that variable.
//! Point `FONTCONFIG_FILE` at `tests/fonts/card.conf` on the command line.
//! Do not set either variable from Rust.
//!
//! ```text
//! FONTCONFIG_FILE=$PWD/tests/fonts/card.conf GM_VISUAL=1 xvfb-run -a cargo test -- --ignored card_shots
//! ```
//!
//! The Linux baseline is xvfb plus `tests/fonts/card.conf` only. The manifest
//! records whether the display looks like Xvfb, and the fontconfig path
//! relative to this checkout. A different backend, scale, GTK version, or
//! font file skips the number compare. A different display number or checkout
//! path still compares. [`compare_manifests`] allows a 2px shift. Images are
//! for review. They are not exact goldens.
#![cfg(test)]

use std::cell::Cell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use gtk::gdk::prelude::{PaintableExt, TextureExt};
use gtk::prelude::*;

use super::repo_card::RepoCardSlot;

const TOLERANCE_PX: i64 = 2;

const CARD_KINDS: &[&str] = &[
    "remote-open",
    "cloud",
    "remote-unopened",
    "create-unopened",
    "create-open",
    "signed-out",
    "busy",
    "checking",
    "pulling",
    "pull-push",
    "refuse-unborn",
    "idle-unopened",
    "archive-first",
    "dirty",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Bounds {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct CardBounds {
    logo: Bounds,
    title: Bounds,
    kind: Bounds,
    about: Bounds,
    action: Bounds,
    footer: Bounds,
}

struct Shot {
    state: String,
    group: Option<String>,
    image_width: i32,
    image_height: i32,
    card: Option<CardBounds>,
}

fn visual_requested() -> bool {
    std::env::var("GM_VISUAL").ok().as_deref() == Some("1")
}

fn visual_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("target")
        .join("visual")
}

fn pump_until(why: &str, ready: impl FnMut() -> bool) {
    crate::test_support::pump_until(why, ready);
}

/// One frame after a paint, so the snapshot is not taken mid-layout.
///
/// `should_layout` stays true while the card is visible. A frame-clock tick
/// is what lets the restoring spinner allocate before the capture.
fn wait_laid_out(root: &gtk::Widget, state: &str) {
    let Some(clock) = root.frame_clock() else {
        pump_until(&format!("{state} laid out"), || !root.should_layout());
        return;
    };
    let painted = Rc::new(Cell::new(false));
    let flag = Rc::clone(&painted);
    let handler = clock.connect_after_paint(move |_| {
        flag.set(true);
    });
    let tick = clock.clone();
    pump_until(&format!("{state} laid out"), || {
        tick.request_phase(gtk::gdk::FrameClockPhase::AFTER_PAINT);
        painted.get()
    });
    clock.disconnect(handler);
}

fn load_app_css() {
    let provider = gtk::CssProvider::new();
    provider.load_from_string(include_str!("../../../data/theme-selector.css"));
    if let Some(display) = gtk::gdk::Display::default() {
        gtk::style_context_add_provider_for_display(
            &display,
            &provider,
            gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
        );
    }
}

fn set_scheme(dark: bool) {
    let scheme = if dark {
        adw::ColorScheme::ForceDark
    } else {
        adw::ColorScheme::ForceLight
    };
    adw::StyleManager::default().set_color_scheme(scheme);
    crate::test_support::pump_for(40);
}

/// A filled square built in memory so the logo is not a missing-icon mark.
fn sample_logo() -> gtk::gdk::Texture {
    let mut pixels = vec![0u8; 96 * 96 * 4];
    for y in 0..96 {
        for x in 0..96 {
            let index = (y * 96 + x) * 4;
            let edge = x < 8 || y < 8 || x >= 88 || y >= 88;
            let (red, green, blue) = if edge {
                (255, 255, 255)
            } else {
                (53, 132, 228)
            };
            pixels[index] = red;
            pixels[index + 1] = green;
            pixels[index + 2] = blue;
            pixels[index + 3] = 255;
        }
    }
    let image = image::RgbaImage::from_raw(96, 96, pixels).expect("logo pixels");
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(image)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .expect("logo png");
    gtk::gdk::Texture::from_bytes(&gtk::glib::Bytes::from_owned(png)).expect("logo texture")
}

fn write_real_file(path: &Path, bytes: &[u8]) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        if meta.file_type().is_symlink() {
            std::fs::remove_file(path).expect("remove symlink");
        }
    }
    std::fs::write(path, bytes).unwrap_or_else(|err| panic!("write {}: {err}", path.display()));
}

fn prepare_visual_dir(dir: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(dir) {
        assert!(
            !meta.file_type().is_symlink(),
            "target/visual must be a directory"
        );
    }
    std::fs::create_dir_all(dir).expect("visual dir");
    let manifest = dir.join("manifest.json");
    if manifest.is_file() {
        let previous = dir.join("previous.json");
        if let Ok(meta) = std::fs::symlink_metadata(&previous) {
            if meta.file_type().is_symlink() {
                std::fs::remove_file(&previous).expect("remove previous symlink");
            }
        }
        assert!(
            !std::fs::symlink_metadata(&manifest)
                .map(|meta| meta.file_type().is_symlink())
                .unwrap_or(false),
            "manifest.json must be a file"
        );
        std::fs::copy(&manifest, &previous).expect("copy manifest to previous.json");
    }
    let entries = std::fs::read_dir(dir).expect("read visual dir");
    for entry in entries.flatten() {
        let path = entry.path();
        let is_png = path.extension().and_then(|ext| ext.to_str()) == Some("png");
        if is_png {
            std::fs::remove_file(&path).expect("remove old png");
        }
    }
}

fn bounds_of(widget: &impl IsA<gtk::Widget>, root: &impl IsA<gtk::Widget>) -> Bounds {
    let rect = widget
        .compute_bounds(root.upcast_ref())
        .expect("widget bounds");
    Bounds {
        x: rect.x().round() as i32,
        y: rect.y().round() as i32,
        width: rect.width().round() as i32,
        height: rect.height().round() as i32,
    }
}

#[allow(deprecated)]
fn backdrop_color(widget: &gtk::Widget) -> Option<gtk::gdk::RGBA> {
    let context = widget.style_context();
    context
        .lookup_color("window_bg_color")
        .or_else(|| context.lookup_color("view_bg_color"))
}

fn render_node(widget: &gtk::Widget, content: &gtk::gsk::RenderNode) -> Option<gtk::gdk::Texture> {
    let renderer = widget.native().and_then(|native| native.renderer())?;
    let width = widget.width();
    let height = widget.height();
    if width <= 0 || height <= 0 {
        return None;
    }
    let viewport = gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
    let snapshot = gtk::Snapshot::new();
    if let Some(color) = backdrop_color(widget) {
        snapshot.append_color(&color, &viewport);
    }
    snapshot.append_node(content);
    let node = snapshot.to_node()?;
    Some(renderer.render_texture(&node, Some(&viewport)))
}

fn try_capture(widget: &gtk::Widget, name: &str, dir: &Path) -> Option<(i32, i32)> {
    if !widget.is_mapped() || widget.width() <= 0 || widget.height() <= 0 {
        return None;
    }
    let width = widget.width();
    let height = widget.height();
    let paintable = gtk::WidgetPaintable::new(Some(widget));
    let snapshot = gtk::Snapshot::new();
    paintable.snapshot(&snapshot, f64::from(width), f64::from(height));
    let node = snapshot.to_node()?;
    let texture = render_node(widget, &node)?;
    let bytes = texture.save_to_png_bytes();
    write_real_file(&dir.join(format!("{name}.png")), bytes.as_ref());
    Some((texture.width(), texture.height()))
}

fn capture_widget(widget: &impl IsA<gtk::Widget>, name: &str, dir: &Path) -> (i32, i32) {
    let widget = widget.clone().upcast::<gtk::Widget>();
    pump_until(&format!("{name} is mapped"), || {
        widget.is_mapped() && widget.width() > 0 && widget.height() > 0
    });
    try_capture(&widget, name, dir).unwrap_or_else(|| panic!("{name} snapshot is empty"))
}

const LOGO_BLUE: [u8; 3] = [0x35, 0x84, 0xe4];

fn near_logo_blue(pixel: image::Rgba<u8>) -> bool {
    pixel.0[0].abs_diff(LOGO_BLUE[0]) <= 3
        && pixel.0[1].abs_diff(LOGO_BLUE[1]) <= 3
        && pixel.0[2].abs_diff(LOGO_BLUE[2]) <= 3
}

/// Sample the emblem's blue. A solid logo uses its centre. The app icon is a
/// ring, so its centre is the hole; the middle of the top band is the blue.
fn assert_saved_logo_blue(
    dir: &Path,
    state: &str,
    root: &impl IsA<gtk::Widget>,
    logo: &impl IsA<gtk::Widget>,
) {
    let bounds = bounds_of(logo, root);
    let path = dir.join(format!("{state}.png"));
    let image = image::open(&path)
        .unwrap_or_else(|err| panic!("read {}: {err}", path.display()))
        .into_rgba8();
    let logical_w = root.upcast_ref::<gtk::Widget>().width().max(1);
    let scale = (i32::try_from(image.width()).unwrap_or(1) / logical_w).max(1);
    let x = bounds.x + bounds.width / 2;
    let y = if state.starts_with("archive-app-logo") {
        bounds.y + (bounds.height * 24) / 128
    } else {
        bounds.y + bounds.height / 2
    };
    let px = u32::try_from(x * scale).unwrap_or(0).min(image.width() - 1);
    let py = u32::try_from(y * scale)
        .unwrap_or(0)
        .min(image.height() - 1);
    let pixel = *image.get_pixel(px, py);
    assert!(
        near_logo_blue(pixel),
        "{state} logo pixel at {px},{py} is #{:02x}{:02x}{:02x}, want #3584e4 ±3",
        pixel[0],
        pixel[1],
        pixel[2]
    );
}

fn ancestor_named(widget: &gtk::Widget, name: &str) -> gtk::Widget {
    let mut node = Some(widget.clone());
    while let Some(current) = node {
        if current.type_().name() == name {
            return current;
        }
        node = current.parent();
    }
    panic!("{name} is not in the widget tree");
}

/// The dialog host keeps a painted frame. A toolbar snapshot misses the search box.
///
/// One snapshot consumes that frame. Two draws leave a frame that still has
/// the Center, including the header search, and not a stale sheet composite.
fn capture_native(widget: &gtk::Widget, name: &str, dir: &Path) -> (i32, i32) {
    let native = widget
        .native()
        .unwrap_or_else(|| panic!("{name} has no native"))
        .upcast::<gtk::Widget>();
    native.queue_draw();
    crate::test_support::pump_for(80);
    native.queue_draw();
    crate::test_support::pump_for(80);
    capture_widget(&native, name, dir)
}

fn host_card(card: &gtk::Widget, content_width: i32) -> crate::test_support::TestWindow {
    let (min_width, _, _, _) = card.measure(gtk::Orientation::Horizontal, -1);
    let for_width = content_width.max(min_width);
    card.set_width_request(content_width);
    card.set_halign(gtk::Align::Start);
    card.set_valign(gtk::Align::Start);
    card.set_hexpand(false);
    card.set_vexpand(false);
    let (_, natural, _, _) = card.measure(gtk::Orientation::Vertical, for_width);
    assert!(natural > 0, "card did not measure");
    // The request is the measured border box. The window adds the card margins.
    card.set_height_request(natural);
    let width = for_width + card.margin_start() + card.margin_end();
    let height = natural + card.margin_top() + card.margin_bottom();
    let window = gtk::Window::new();
    let actions = gtk::gio::SimpleActionGroup::new();
    actions.add_action(&gtk::gio::SimpleAction::new("choose-repo-icon", None));
    window.insert_action_group("win", Some(&actions));
    window.set_decorated(false);
    window.set_resizable(false);
    window.set_child(Some(card));
    window.set_default_size(width, height);
    window.present();
    let window = crate::test_support::TestWindow::adopt(window);
    pump_until("card is mapped at its measured height", || {
        card.is_mapped() && card.width() > 0 && card.height() > 0
    });
    let allocated = card.height();
    assert!(
        (i64::from(allocated) - i64::from(natural)).abs() <= TOLERANCE_PX,
        "host gave the card {allocated}px; measure() is {natural}px (min width {min_width}, content {content_width})"
    );
    window
}

fn paint_card(
    kind: &str,
    slot: RepoCardSlot,
    content_width: i32,
    logo: &gtk::gdk::Texture,
) -> (
    crate::test_support::TestWindow,
    gtk::Box,
    super::repo_card::RepoCard,
    super::repo_panel::RepoPanelChrome,
    super::github_home::GithubAboutEditor,
) {
    let about = super::github_home::build_github_about_editor();
    about.view.buffer().set_text("Notes for this repository.");
    let card = super::repo_card::build_repo_card(&about.root);
    card.logo.set_paintable(Some(logo));
    card.title.set_text("notes");
    card.kind.set_text("On this computer");
    let panel = super::repo_panel::build_repo_panel_chrome();
    super::repo_panel::mount_repo_panel(&card.actions, &panel);
    let facts = super::picker_size::card_state_facts(kind);
    let view = crate::github::repo_panel_view(&facts);
    super::repo_panel::paint_repo_panel(&panel, &view, None, &about.button, &about.spin, false);
    super::repo_card::place_repo_card_page(&card.root, slot);
    let window = host_card(card.root.upcast_ref(), content_width);
    (window, card.root.clone(), card, panel, about)
}

fn shot_from_card(
    state: &str,
    group: &str,
    root: &gtk::Box,
    card: &super::repo_card::RepoCard,
    panel: &super::repo_panel::RepoPanelChrome,
    about: &super::github_home::GithubAboutEditor,
    dir: &Path,
) -> Shot {
    let (image_width, image_height) = capture_widget(root, state, dir);
    if state.starts_with("center-") {
        assert_saved_logo_blue(dir, state, root, &card.logo);
    }
    Shot {
        state: state.to_string(),
        group: Some(group.to_string()),
        image_width,
        image_height,
        card: Some(CardBounds {
            logo: bounds_of(&card.logo, root),
            title: bounds_of(&card.title, root),
            kind: bounds_of(&card.kind, root),
            about: bounds_of(&about.frame, root),
            action: bounds_of(&panel.slot, root),
            footer: bounds_of(&panel.footer_slot, root),
        }),
    }
}

fn capture_card_states(dir: &Path, logo: &gtk::gdk::Texture) -> Vec<Shot> {
    let surfaces = [
        (
            "center",
            RepoCardSlot::Center,
            super::repo_card::REPO_CARD_CONTENT_WIDTH,
        ),
        (
            "management",
            RepoCardSlot::Management,
            super::repo_card::REPO_CARD_CONTENT_WIDTH,
        ),
        (
            "management-narrow",
            RepoCardSlot::Management,
            super::repo_card::REPO_CARD_NARROW_CONTENT_PX,
        ),
    ];
    let mut shots = Vec::new();
    for dark in [false, true] {
        set_scheme(dark);
        let theme = if dark { "dark" } else { "light" };
        for (surface, slot, width) in surfaces {
            for kind in CARD_KINDS {
                let state = format!("{surface}-{kind}-{theme}");
                let group = format!("{surface}-{theme}");
                let (window, root, card, panel, about) = paint_card(kind, slot, width, logo);
                shots.push(shot_from_card(
                    &state, &group, &root, &card, &panel, &about, dir,
                ));
                drop(window);
            }
        }
        shots.push(capture_menu(dir, logo, theme));
        shots.push(capture_archive_popover(dir, theme));
        shots.extend(capture_archive_card(dir, logo, theme));
        shots.extend(capture_center_lists(dir, theme));
    }
    shots
}

fn capture_menu(dir: &Path, logo: &gtk::gdk::Texture, theme: &str) -> Shot {
    let (window, _root, _card, panel, _about) = paint_card(
        "remote-unopened",
        RepoCardSlot::Center,
        super::repo_card::REPO_CARD_CONTENT_WIDTH,
        logo,
    );
    assert!(
        panel.card_more.is_visible(),
        "the menu shot needs the ▾ button"
    );
    panel.card_more.popup();
    let popover = panel.card_more.popover().expect("card menu popover");
    let state = format!("menu-{theme}");
    let (image_width, image_height) = capture_widget(&popover, &state, dir);
    drop(window);
    Shot {
        state,
        group: None,
        image_width,
        image_height,
        card: None,
    }
}

fn capture_archive_popover(dir: &Path, theme: &str) -> Shot {
    use super::archive_freshness::{
        connect_archive_state_button, paint_archive_state_button, ArchiveIconAction,
    };
    use crate::pack::manifest::ArchiveFreshness;

    let about = super::github_home::build_github_about_editor();
    let card = super::repo_card::build_repo_card(&about.root);
    card.kind.set_text("On this computer");
    let mark = card.archive.clone();
    connect_archive_state_button(&card.archive, move |action, _path| {
        if action != ArchiveIconAction::Options {
            return;
        }
        let mark = mark.clone();
        gtk::glib::idle_add_local_once(move || super::archive_popover::popup(&mark));
    });
    let path = PathBuf::from("/projects/notes");
    paint_archive_state_button(
        &card.archive,
        ArchiveFreshness::Current,
        None,
        Some(path.as_path()),
        true,
    );
    super::card_archive_menu::paint_card_archive_menu(
        &card.archive.menu,
        ArchiveFreshness::Current,
        None,
    );
    super::repo_card::place_repo_card_page(&card.root, RepoCardSlot::Center);
    let window = host_card(
        card.root.upcast_ref(),
        super::repo_card::REPO_CARD_CONTENT_WIDTH,
    );
    card.archive.button.emit_clicked();
    let popover = card.archive.popover.clone();
    let state = format!("archive-popover-{theme}");
    let (image_width, image_height) = capture_widget(&popover, &state, dir);
    drop(window);
    Shot {
        state,
        group: None,
        image_width,
        image_height,
        card: None,
    }
}

fn capture_archive_card(dir: &Path, logo: &gtk::gdk::Texture, theme: &str) -> Vec<Shot> {
    let center = super::archive_center::build_archive_center();
    super::archive_center::paint_archive_card(
        &center,
        &super::archive_center::ArchiveCardState::Selected {
            title: "notes".to_string(),
            about: "Notes for this repository.".to_string(),
            archived: "2 days ago".to_string(),
            footer: "12.4 MB · zip".to_string(),
            icon_svg: None,
            unreadable: false,
        },
    );
    center.restore.set_visible(true);
    let page = super::archive_center::archive_card_page(&center);
    page.unparent();
    let window = host_card(page.upcast_ref(), super::repo_card::REPO_CARD_CONTENT_WIDTH);
    let root = page;
    let about = super::archive_center::archive_about_frame(&center);
    let action = super::archive_center::archive_action_slot(&center);
    let footer = super::archive_center::archive_footer_slot(&center);
    assert_eq!(
        center.logo.icon_name().as_deref(),
        Some(crate::identity::APP_ICON),
        "a missing archive icon uses the colour app logo"
    );
    let mut shots = Vec::new();
    let logo_state = format!("archive-app-logo-{theme}");
    let (logo_width, logo_height) = capture_widget(&root, &logo_state, dir);
    assert_saved_logo_blue(dir, &logo_state, &root, &center.logo);
    shots.push(Shot {
        state: logo_state,
        group: Some(format!("archive-{theme}")),
        image_width: logo_width,
        image_height: logo_height,
        card: Some(CardBounds {
            logo: bounds_of(&center.logo, &root),
            title: bounds_of(&center.title, &root),
            kind: bounds_of(&center.kind, &root),
            about: bounds_of(&about, &root),
            action: bounds_of(&action, &root),
            footer: bounds_of(&footer, &root),
        }),
    });
    center.logo.set_paintable(Some(logo));
    wait_laid_out(root.upcast_ref(), &format!("archive-sample-logo-{theme}"));
    let faces = [
        (
            "archive-restore",
            super::archive_center::ARCHIVE_ACTION_RESTORE,
            false,
        ),
        (
            "archive-restoring",
            super::archive_center::ARCHIVE_ACTION_RESTORING,
            true,
        ),
        (
            "archive-open",
            super::archive_center::ARCHIVE_ACTION_OPEN,
            false,
        ),
    ];
    for (name, label, spinning) in faces {
        super::archive_center::paint_archive_action(&center, label, !spinning, spinning);
        let state = format!("{name}-{theme}");
        wait_laid_out(root.upcast_ref(), &state);
        let (image_width, image_height) = capture_widget(&root, &state, dir);
        shots.push(Shot {
            state,
            group: Some(format!("archive-{theme}")),
            image_width,
            image_height,
            card: Some(CardBounds {
                logo: bounds_of(&center.logo, &root),
                title: bounds_of(&center.title, &root),
                kind: bounds_of(&center.kind, &root),
                about: bounds_of(&about, &root),
                action: bounds_of(&action, &root),
                footer: bounds_of(&footer, &root),
            }),
        });
    }
    let menu = super::archive_center::archive_overflow(&center);
    menu.popup();
    let popover = menu.popover().expect("archive menu");
    let menu_state = format!("archive-menu-{theme}");
    let (menu_width, menu_height) = capture_widget(&popover, &menu_state, dir);
    drop(window);
    shots.push(Shot {
        state: menu_state,
        group: None,
        image_width: menu_width,
        image_height: menu_height,
        card: None,
    });
    shots
}

fn capture_center_lists(dir: &Path, theme: &str) -> Vec<Shot> {
    let reload = super::center_open::test_reload();
    let temp = tempfile::tempdir().expect("temp");
    let repo = temp.path().join("notes");
    std::fs::create_dir(&repo).expect("repo");
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    git2::Repository::init_opts(&repo, &opts).expect("init");
    *reload.opened_repo.borrow_mut() = Some(repo);
    let window = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .expect("window");
    window.present();
    super::library_picker::present_github_catalog(&reload);
    let pane = reload
        .github_catalog_pane
        .borrow()
        .clone()
        .expect("center pane");
    let open_list = pane.open_list.clone();
    pump_until("the Center lists the open repository", || {
        open_list.is_mapped() && open_list.row_at_index(0).is_some()
    });
    let row = open_list.row_at_index(0).expect("open row");
    let name = super::center_search::row_name(&row);
    assert!(!name.is_empty(), "open row has a search name");
    pane.search.set_text(&name);
    let listed = open_list.clone();
    let empty = pane.search_empty.clone();
    pump_until("search keeps the matching row", || {
        super::center_search::shown_count(&listed) > 0 && !empty.is_visible()
    });
    let surface = ancestor_named(open_list.upcast_ref(), "AdwDialogHost");
    let search_state = format!("center-list-search-{theme}");
    let search_shot = capture_native(&surface, &search_state, dir);
    pane.search.set_text("zzzz-no-match");
    let empty = pane.search_empty.clone();
    pump_until("search shows the empty line", || {
        empty.is_visible() && empty.height() > 0 && empty.is_mapped()
    });
    let empty_state = format!("center-list-empty-{theme}");
    let empty_shot = capture_native(&surface, &empty_state, dir);
    super::library_picker::close_github_catalog(&reload);
    window.set_visible(false);
    vec![
        Shot {
            state: search_state,
            group: None,
            image_width: search_shot.0,
            image_height: search_shot.1,
            card: None,
        },
        Shot {
            state: empty_state,
            group: None,
            image_width: empty_shot.0,
            image_height: empty_shot.1,
            card: None,
        },
    ]
}

fn assert_card_bounds_match(shots: &[Shot]) {
    let mut first: BTreeMap<String, CardBounds> = BTreeMap::new();
    for shot in shots {
        let Some(bounds) = shot.card.clone() else {
            continue;
        };
        let Some(group) = shot.group.clone() else {
            continue;
        };
        if let Some(baseline) = first.get(&group) {
            assert_eq!(bounds.logo, baseline.logo, "{} logo", shot.state);
            assert_eq!(bounds.title, baseline.title, "{} title", shot.state);
            assert_eq!(bounds.about, baseline.about, "{} About", shot.state);
            assert_eq!(bounds.action, baseline.action, "{} action slot", shot.state);
            assert_eq!(bounds.footer, baseline.footer, "{} footer", shot.state);
        } else {
            first.insert(group, bounds);
        }
    }
    assert!(
        first.len() >= 6,
        "expected light and dark for three card surfaces"
    );
}

fn bounds_json(bounds: &Bounds) -> serde_json::Value {
    serde_json::json!({
        "x": bounds.x,
        "y": bounds.y,
        "width": bounds.width,
        "height": bounds.height,
    })
}

/// `:99` and `:99.0` are the Xvfb shape. `wayland-0` is not.
fn looks_like_xvfb(name: &str) -> bool {
    let Some(rest) = name.strip_prefix(':') else {
        return false;
    };
    let (number, screen) = match rest.split_once('.') {
        Some((number, screen)) => (number, Some(screen)),
        None => (rest, None),
    };
    let digits = |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit());
    digits(number) && screen.is_none_or(digits)
}

/// Font identity, without this checkout's prefix or another checkout's prefix.
fn fontconfig_key(path: &str) -> String {
    let normalized = path.replace('\\', "/");
    if normalized.is_empty() {
        return String::new();
    }
    let root = env!("CARGO_MANIFEST_DIR").replace('\\', "/");
    let root = root.trim_end_matches('/');
    if let Some(rest) = normalized.strip_prefix(root) {
        return rest.trim_start_matches('/').to_string();
    }
    const TAIL: &str = "/tests/fonts/";
    if let Some(index) = normalized.rfind(TAIL) {
        return normalized[index + 1..].to_string();
    }
    normalized
}

fn xvfb_flag(env: &serde_json::Value) -> bool {
    if let Some(flag) = env.get("xvfb").and_then(serde_json::Value::as_bool) {
        return flag;
    }
    env.get("display_name")
        .and_then(serde_json::Value::as_str)
        .is_some_and(looks_like_xvfb)
}

/// Backend, scale, GTK, Xvfb, and the font file. Display number and checkout path are gone.
fn comparable_env(env: &serde_json::Value) -> serde_json::Value {
    let font = env
        .get("fontconfig_file")
        .and_then(serde_json::Value::as_str)
        .map(fontconfig_key)
        .unwrap_or_default();
    serde_json::json!({
        "display_backend": env.get("display_backend").cloned().unwrap_or(serde_json::Value::Null),
        "xvfb": xvfb_flag(env),
        "scale_factor": env.get("scale_factor").cloned().unwrap_or(serde_json::Value::Null),
        "gtk_version": env.get("gtk_version").cloned().unwrap_or(serde_json::Value::Null),
        "fontconfig_file": font,
    })
}

fn shot_env() -> serde_json::Value {
    let display = gtk::gdk::Display::default();
    let backend = display.as_ref().map(|display| match display.backend() {
        gtk::gdk::Backend::Wayland => "wayland",
        gtk::gdk::Backend::X11 => "x11",
        gtk::gdk::Backend::Win32 => "win32",
        gtk::gdk::Backend::MacOS => "macos",
        gtk::gdk::Backend::Broadway => "broadway",
    });
    let name = display
        .as_ref()
        .map(|display| display.name().to_string())
        .unwrap_or_default();
    let scale = display.as_ref().and_then(|display| {
        let monitors = display.monitors();
        let first = monitors.item(0)?;
        let monitor = first.downcast::<gtk::gdk::Monitor>().ok()?;
        Some(monitor.scale_factor())
    });
    let font = std::env::var("FONTCONFIG_FILE").unwrap_or_default();
    serde_json::json!({
        "display_backend": backend,
        "xvfb": looks_like_xvfb(&name),
        "scale_factor": scale,
        "gtk_version": format!(
            "{}.{}.{}",
            gtk::major_version(),
            gtk::minor_version(),
            gtk::micro_version()
        ),
        "fontconfig_file": fontconfig_key(&font),
    })
}

fn write_manifest(dir: &Path, shots: &[Shot]) {
    let mut rows = Vec::new();
    for shot in shots {
        let bounds = shot.card.as_ref().map(|card| {
            serde_json::json!({
                "logo": bounds_json(&card.logo),
                "title": bounds_json(&card.title),
                "kind": bounds_json(&card.kind),
                "about": bounds_json(&card.about),
                "action": bounds_json(&card.action),
                "footer": bounds_json(&card.footer),
            })
        });
        rows.push(serde_json::json!({
            "state": shot.state,
            "file": format!("{}.png", shot.state),
            "image": {"width": shot.image_width, "height": shot.image_height},
            "bounds": bounds,
        }));
    }
    let body = serde_json::to_vec_pretty(&serde_json::json!({
        "tolerance_px": TOLERANCE_PX,
        "env": shot_env(),
        "shots": rows,
    }))
    .expect("manifest json");
    write_real_file(&dir.join("manifest.json"), &body);
}

fn number_at(value: &serde_json::Value, key: &str) -> i64 {
    value
        .get(key)
        .and_then(serde_json::Value::as_i64)
        .unwrap_or_else(|| panic!("{key} is not a number"))
}

fn near(left: i64, right: i64) -> bool {
    (left - right).abs() <= TOLERANCE_PX
}

fn compare_box(
    state: &str,
    label: &str,
    keys: &[&str],
    left: &serde_json::Value,
    right: &serde_json::Value,
) {
    for key in keys {
        let before = number_at(left, key);
        let after = number_at(right, key);
        assert!(
            near(before, after),
            "{state} {label}.{key} moved from {before} to {after}"
        );
    }
}

/// Compare manifest numbers to the previous run. Images are not compared.
///
/// A different backend, scale, GTK version, Xvfb flag, or font file skips the
/// compare. A different display number or checkout path still compares.
fn compare_manifests(previous: &serde_json::Value, current: &serde_json::Value) {
    let skip = match (previous.get("env"), current.get("env")) {
        (None, None) => false,
        (Some(before), Some(after)) => comparable_env(before) != comparable_env(after),
        _ => true,
    };
    if skip {
        eprintln!("card_shots: env differs from previous.json; skipping the number compare");
        return;
    }
    let before = previous
        .get("shots")
        .and_then(serde_json::Value::as_array)
        .expect("previous shots");
    let after = current
        .get("shots")
        .and_then(serde_json::Value::as_array)
        .expect("current shots");
    let mut prior = BTreeMap::new();
    for shot in before {
        let state = shot
            .get("state")
            .and_then(serde_json::Value::as_str)
            .expect("state")
            .to_string();
        prior.insert(state, shot);
    }
    assert_eq!(prior.len(), after.len(), "shot count changed");
    for shot in after {
        let state = shot
            .get("state")
            .and_then(serde_json::Value::as_str)
            .expect("state");
        let old = prior
            .get(state)
            .unwrap_or_else(|| panic!("missing {state}"));
        compare_box(
            state,
            "image",
            &["width", "height"],
            old.get("image").expect("image"),
            shot.get("image").expect("image"),
        );
        match (old.get("bounds"), shot.get("bounds")) {
            (Some(serde_json::Value::Null), Some(serde_json::Value::Null)) => {}
            (Some(left), Some(right)) if !left.is_null() && !right.is_null() => {
                for key in ["logo", "title", "kind", "about", "action", "footer"] {
                    compare_box(
                        state,
                        key,
                        &["x", "y", "width", "height"],
                        left.get(key).unwrap_or_else(|| panic!("{state} {key}")),
                        right.get(key).unwrap_or_else(|| panic!("{state} {key}")),
                    );
                }
            }
            _ => panic!("{state} bounds appeared or disappeared"),
        }
    }
}

#[test]
fn manifest_numbers_allow_two_pixels() {
    let previous = serde_json::json!({
        "shots": [{
            "state": "center-remote-open-light",
            "image": {"width": 300, "height": 460},
            "bounds": {
                "logo": {"x": 1, "y": 2, "width": 96, "height": 96},
                "title": {"x": 0, "y": 100, "width": 275, "height": 18},
                "kind": {"x": 0, "y": 120, "width": 80, "height": 18},
                "about": {"x": 0, "y": 160, "width": 275, "height": 148},
                "action": {"x": 0, "y": 320, "width": 275, "height": 34},
                "footer": {"x": 0, "y": 360, "width": 275, "height": 34}
            }
        }]
    });
    let mut current = previous.clone();
    current["shots"][0]["image"]["height"] = serde_json::json!(462);
    current["shots"][0]["bounds"]["title"]["y"] = serde_json::json!(102);
    compare_manifests(&previous, &current);
    current["shots"][0]["image"]["height"] = serde_json::json!(463);
    let failed = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compare_manifests(&previous, &current);
    }));
    assert!(failed.is_err(), "3px is outside the tolerance");
}

fn shot_manifest(env: serde_json::Value, height: i64) -> serde_json::Value {
    serde_json::json!({
        "env": env,
        "shots": [{
            "state": "center-remote-open-light",
            "image": {"width": 300, "height": height},
            "bounds": null
        }]
    })
}

fn x11_env(display_name: &str, font: &str) -> serde_json::Value {
    serde_json::json!({
        "display_backend": "x11",
        "display_name": display_name,
        "scale_factor": 1,
        "gtk_version": "4.18.6",
        "fontconfig_file": font
    })
}

/// A 3px move panics when the compare runs, and returns when the compare skips.
fn compare_ran(previous: &serde_json::Value, current: &serde_json::Value) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        compare_manifests(previous, current);
    }))
    .is_err()
}

#[test]
fn mismatched_env_skips_compare() {
    let previous = serde_json::json!({
        "env": {
            "display_backend": "x11",
            "display_name": ":99",
            "scale_factor": 1,
            "gtk_version": "4.18.6",
            "fontconfig_file": "tests/fonts/card.conf"
        },
        "shots": [{
            "state": "center-remote-open-light",
            "image": {"width": 300, "height": 460},
            "bounds": null
        }]
    });
    let current = serde_json::json!({
        "env": {
            "display_backend": "wayland",
            "display_name": "wayland-0",
            "scale_factor": 2,
            "gtk_version": "4.20.0",
            "fontconfig_file": ""
        },
        "shots": [{
            "state": "other",
            "image": {"width": 9, "height": 9},
            "bounds": {
                "logo": {"x": 40, "y": 40, "width": 10, "height": 10}
            }
        }]
    });
    compare_manifests(&previous, &current);

    let card = "tests/fonts/card.conf";
    let moved = 463;
    let display_number = shot_manifest(x11_env(":99", card), 460);
    let other_number = shot_manifest(x11_env(":147", card), moved);
    assert!(
        compare_ran(&display_number, &other_number),
        "a different Xvfb display number still compares"
    );
    let wayland_number = shot_manifest(
        serde_json::json!({
            "display_backend": "wayland",
            "display_name": "wayland-0",
            "scale_factor": 1,
            "gtk_version": "4.18.6",
            "fontconfig_file": card
        }),
        460,
    );
    let other_wayland = shot_manifest(
        serde_json::json!({
            "display_backend": "wayland",
            "display_name": "wayland-1",
            "scale_factor": 1,
            "gtk_version": "4.18.6",
            "fontconfig_file": card
        }),
        moved,
    );
    assert!(
        compare_ran(&wayland_number, &other_wayland),
        "a different Wayland display number still compares"
    );

    let other_checkout = shot_manifest(
        x11_env(":99", "/work/checkout-b/tests/fonts/card.conf"),
        moved,
    );
    assert!(
        compare_ran(
            &shot_manifest(
                x11_env(":99", "/work/checkout-a/tests/fonts/card.conf"),
                460
            ),
            &other_checkout
        ),
        "a different checkout path still compares"
    );
    let stored = shot_manifest(
        serde_json::json!({
            "display_backend": "x11",
            "xvfb": true,
            "scale_factor": 1,
            "gtk_version": "4.18.6",
            "fontconfig_file": card
        }),
        moved,
    );
    assert!(
        compare_ran(
            &shot_manifest(
                x11_env(":99", "/work/checkout-a/tests/fonts/card.conf"),
                460
            ),
            &stored
        ),
        "an older display name and absolute font path still compare"
    );
    compare_manifests(
        &shot_manifest(x11_env(":99", card), 460),
        &shot_manifest(x11_env(":147", card), 462),
    );

    assert!(
        !compare_ran(
            &shot_manifest(x11_env(":99", card), 460),
            &shot_manifest(x11_env("wayland-0", card), moved)
        ),
        "Xvfb and another display still skip"
    );
    assert!(
        !compare_ran(
            &shot_manifest(x11_env(":99", card), 460),
            &shot_manifest(x11_env(":99", "tests/fonts/dejavu.conf"), moved)
        ),
        "a different font file still skips"
    );
    assert!(
        !compare_ran(
            &display_number,
            &shot_manifest(
                serde_json::json!({
                    "display_backend": "x11",
                    "display_name": ":99",
                    "scale_factor": 2,
                    "gtk_version": "4.20.0",
                    "fontconfig_file": card
                }),
                moved,
            )
        ),
        "a different scale or GTK version still skips"
    );
}

#[gtk::test]
#[ignore = "review PNGs; set GM_VISUAL=1 and use a display"]
fn card_shots() {
    if !visual_requested() {
        eprintln!("card_shots skipped: GM_VISUAL is not 1");
        return;
    }
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    load_app_css();
    crate::theme::install_icons();
    let dir = visual_dir();
    prepare_visual_dir(&dir);
    let logo = sample_logo();
    let shots = capture_card_states(&dir, &logo);
    assert_card_bounds_match(&shots);
    write_manifest(&dir, &shots);
    let previous = dir.join("previous.json");
    if previous.is_file() {
        let old: serde_json::Value =
            serde_json::from_slice(&std::fs::read(&previous).expect("read previous"))
                .expect("previous json");
        let new: serde_json::Value = serde_json::from_slice(
            &std::fs::read(dir.join("manifest.json")).expect("read manifest"),
        )
        .expect("manifest json");
        compare_manifests(&old, &new);
    }
}
