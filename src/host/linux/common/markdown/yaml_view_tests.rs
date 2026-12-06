//! Hiding YAML front matter is a preview view. The source block stays.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::{PreferencesDialogExt, PreferencesGroupExt, PreferencesRowExt};
use gtk::gio::prelude::SettingsExt;
use gtk::prelude::{ButtonExt, Cast, GtkWindowExt, TextBufferExt, TextViewExt, WidgetExt};

use super::{fill_markdown_preview, MdPreviewNav};
use crate::editor::PreviewFillScroll;

const SOURCE: &str = "---\ntitle: Keep\n---\n\n# After\n";
const OTHER: &str = "---\nname: Other\n---\n\n# Next\n";

fn empty_nav() -> MdPreviewNav {
    let md_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    md_box.add_css_class("repo-md");
    MdPreviewNav {
        workdir: Rc::new(RefCell::new(None)),
        file_rel: Rc::new(RefCell::new(None)),
        md_box,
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

fn show(text: &str, file: &str) -> MdPreviewNav {
    let nav = empty_nav();
    *nav.file_rel.borrow_mut() = Some(PathBuf::from(file));
    fill_markdown_preview(&nav.md_box, text, &nav);
    nav
}

fn chain_visible(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if !node.is_visible() {
            return false;
        }
        current = node.parent();
    }
    true
}

fn yaml_shown(root: &gtk::Widget) -> bool {
    fn walk(widget: &gtk::Widget) -> bool {
        if widget.has_css_class("repo-md-yaml") && chain_visible(widget) {
            return true;
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if walk(&node) {
                return true;
            }
            child = node.next_sibling();
        }
        false
    }
    walk(root)
}

fn find_toggle(root: &gtk::Widget) -> Option<gtk::Button> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Button> {
        if widget.widget_name() == "md-yaml-toggle" {
            if let Some(button) = widget.downcast_ref::<gtk::Button>() {
                return Some(button.clone());
            }
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(root)
}

fn click_yaml_toggle(root: &gtk::Widget) -> bool {
    let Some(button) = find_toggle(root) else {
        return false;
    };
    button.emit_clicked();
    true
}

fn yaml_toggle_visible(root: &gtk::Widget) -> bool {
    find_toggle(root).is_some_and(|button| chain_visible(button.upcast_ref()))
}

fn source_kept(nav: &MdPreviewNav, source: &str) -> bool {
    nav.source.borrow().as_str() == source
        && source.contains("\n---\n")
        && source.starts_with("---\n")
}

fn switch_titles(dialog: &adw::PreferencesDialog) -> Vec<(String, String, bool)> {
    let mut found = Vec::new();
    fn walk(widget: &gtk::Widget, group: &str, found: &mut Vec<(String, String, bool)>) {
        let mut group = group.to_string();
        if let Some(prefs) = widget.downcast_ref::<adw::PreferencesGroup>() {
            group = prefs.title().to_string();
        }
        if let Some(row) = widget.downcast_ref::<adw::SwitchRow>() {
            found.push((group.clone(), row.title().to_string(), row.is_active()));
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            walk(&node, &group, found);
            child = node.next_sibling();
        }
    }
    let page = dialog
        .visible_page()
        .map(|page| page.upcast::<gtk::Widget>())
        .unwrap_or_else(|| dialog.clone().upcast());
    walk(&page, "", &mut found);
    found
}

#[gtk::test]
fn hide_yaml_front_matter_keeps_the_source() {
    adw::init().expect("adw");
    let nav = show(SOURCE, "note.md");
    let initial_toggle = find_toggle(nav.md_box.upcast_ref()).expect("toggle");
    assert_eq!(
        initial_toggle.label().as_deref(),
        Some("Hide - Frontmatter")
    );
    assert_eq!(
        initial_toggle.tooltip_text().as_deref(),
        Some("Hide YAML frontmatter")
    );
    let _clicked = click_yaml_toggle(nav.md_box.upcast_ref());
    assert_eq!(
        initial_toggle.label().as_deref(),
        Some("YAML - Frontmatter")
    );
    assert_eq!(
        initial_toggle.tooltip_text().as_deref(),
        Some("Show YAML frontmatter")
    );
    let shown = yaml_shown(nav.md_box.upcast_ref());
    let kept = source_kept(&nav, SOURCE);
    let toggle_up = yaml_toggle_visible(nav.md_box.upcast_ref());
    assert!(
        !shown && kept && toggle_up,
        "hiding frontmatter must keep the source block and leave a control; shown={shown} kept={kept} toggle={toggle_up} source={}",
        nav.source.borrow()
    );

    assert!(click_yaml_toggle(nav.md_box.upcast_ref()));
    assert_eq!(
        initial_toggle.label().as_deref(),
        Some("Hide - Frontmatter")
    );
    assert!(
        yaml_shown(nav.md_box.upcast_ref()) && source_kept(&nav, SOURCE),
        "showing frontmatter again must keep the source; source={}",
        nav.source.borrow()
    );

    let settings = crate::settings::load().expect("settings");
    let key = crate::settings::KEY_AUTO_HIDE_YAML_FRONT_MATTER;
    settings.reset(key);
    assert!(
        !crate::settings::auto_hide_yaml_front_matter(Some(&settings)),
        "the preview control must not turn on auto-hide"
    );

    crate::settings::set_auto_hide_yaml_front_matter(&settings, true).expect("store auto-hide");
    let other = show(OTHER, "other.md");
    assert!(
        !yaml_shown(other.md_box.upcast_ref())
            && yaml_toggle_visible(other.md_box.upcast_ref())
            && source_kept(&other, OTHER),
        "auto-hide opens the preview hidden without removing the source; source={}",
        other.source.borrow()
    );
    assert!(click_yaml_toggle(other.md_box.upcast_ref()));
    assert!(
        yaml_shown(other.md_box.upcast_ref()) && source_kept(&other, OTHER),
        "showing one file must keep its source"
    );
    assert!(
        crate::settings::auto_hide_yaml_front_matter(Some(&settings)),
        "showing frontmatter must not turn the preference off"
    );

    let parent = gtk::Window::new();
    let dialog = crate::preferences::assemble(&parent, Some(&settings), Rc::new(|| {}));
    let rows = switch_titles(&dialog);
    assert!(
        rows.iter().any(|(group, title, active)| {
            group == "Display" && title == "Auto-hide YAML frontmatter" && *active
        }),
        "Display switch missing or off: {rows:?}"
    );
    settings.reset(key);
    let schema = include_str!("../../../../../data/io.github.gitmanager.GitManager.gschema.xml");
    let body = schema
        .split("name=\"auto-hide-yaml-front-matter\"")
        .nth(1)
        .expect("schema key");
    assert!(body.contains("<default>false</default>"));
    assert!(!crate::settings::auto_hide_yaml_front_matter(Some(
        &settings
    )));
}

struct YamlPrefReset {
    settings: gtk::gio::Settings,
    key: &'static str,
}

impl YamlPrefReset {
    fn arm() -> Self {
        let settings = crate::settings::load().expect("settings");
        let key = crate::settings::KEY_AUTO_HIDE_YAML_FRONT_MATTER;
        settings.reset(key);
        Self { settings, key }
    }
}

impl Drop for YamlPrefReset {
    fn drop(&mut self) {
        self.settings.reset(self.key);
    }
}

fn widgets_with_class(root: &gtk::Widget, class: &str) -> Vec<gtk::Widget> {
    fn walk(widget: &gtk::Widget, class: &str, found: &mut Vec<gtk::Widget>) {
        if widget.has_css_class(class) {
            found.push(widget.clone());
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            walk(&node, class, found);
            child = node.next_sibling();
        }
    }
    let mut found = Vec::new();
    walk(root, class, &mut found);
    found
}

fn yaml_view(root: &gtk::Widget) -> sourceview5::View {
    widgets_with_class(root, "repo-md-yaml")
        .into_iter()
        .find_map(|widget| widget.downcast::<sourceview5::View>().ok())
        .expect("yaml view")
}

fn fm_body(root: &gtk::Widget) -> gtk::Widget {
    widgets_with_class(root, "repo-md-fm-body")
        .into_iter()
        .next()
        .expect("front matter body")
}

fn fm_revealer(root: &gtk::Widget) -> Option<gtk::Revealer> {
    fn walk(widget: &gtk::Widget) -> Option<gtk::Revealer> {
        if let Some(revealer) = widget.downcast_ref::<gtk::Revealer>() {
            return Some(revealer.clone());
        }
        let mut child = widget.first_child();
        while let Some(node) = child {
            if let Some(found) = walk(&node) {
                return Some(found);
            }
            child = node.next_sibling();
        }
        None
    }
    walk(root)
}

/// Space between the two rules, and the text view's request.
fn yaml_pack(root: &gtk::Widget) -> (i32, i32, i32, i32) {
    let host = root.clone();
    let rules = widgets_with_class(root, "repo-md-fm-hr");
    let between = if rules.len() >= 2 {
        let top = rules[0].compute_bounds(&host);
        let bottom = rules[1].compute_bounds(&host);
        match (top, bottom) {
            (Some(top), Some(bottom)) => (bottom.y() - (top.y() + top.height())).round() as i32,
            _ => -1,
        }
    } else {
        -1
    };
    let view = yaml_view(root);
    let probe_h = widgets_with_class(root, "repo-md-yaml-probe")
        .first()
        .map(|probe| probe.height())
        .unwrap_or(-1);
    (between, view.height(), view.height_request(), probe_h)
}

fn present_preview(nav: &MdPreviewNav) -> crate::test_support::TestWindow {
    let win = gtk::Window::new();
    win.set_default_size(200, 480);
    win.set_child(Some(&nav.md_box));
    let win = crate::test_support::TestWindow::adopt(win);
    win.present();
    let mapped = nav.md_box.clone();
    crate::test_support::pump_until("the markdown preview is mapped", move || {
        mapped.is_mapped() && mapped.width() > 0
    });
    crate::test_support::layout_now(&win);
    win
}

fn install_theme() -> crate::test_support::ScopedCssProvider {
    crate::test_support::ScopedCssProvider::new(crate::theme::THEME_CSS)
}

struct YamlAnimations {
    settings: gtk::Settings,
    previous: bool,
}

impl Drop for YamlAnimations {
    fn drop(&mut self) {
        self.settings.set_gtk_enable_animations(self.previous);
    }
}

fn enable_yaml_animations() -> YamlAnimations {
    let settings = gtk::Settings::default().expect("GTK settings");
    let previous = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(true);
    YamlAnimations { settings, previous }
}

#[gtk::test]
fn yaml_animation_setting_is_restored_after_panic() {
    let _permit = crate::test_support::window_permit();
    let _ = adw::init();
    let settings = gtk::Settings::default().expect("GTK settings");
    let original = settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(false);
    let result = std::panic::catch_unwind(|| {
        let _animations = enable_yaml_animations();
        panic!("simulate a failing assertion");
    });
    let restored = !settings.is_gtk_enable_animations();
    settings.set_gtk_enable_animations(original);
    assert!(result.is_err());
    assert!(restored, "YAML fixture leaves GTK animations enabled");
}

/// Pixel height of the YAML source at `width`, without the view's size request.
fn yaml_text_px(view: &sourceview5::View, width: i32) -> i32 {
    let buffer = view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let layout = view.create_pango_layout(Some(text.as_str()));
    layout.set_width(width.max(1) * gtk::pango::SCALE);
    layout.set_wrap(gtk::pango::WrapMode::Char);
    layout.pixel_size().1.max(1)
}

/// Shown YAML sits between the rules. Hidden YAML adds no height.
#[gtk::test]
fn show_yaml_again_packs_the_text_between_the_rules() {
    let _permit = crate::test_support::window_permit();
    let _pref = YamlPrefReset::arm();
    adw::init().expect("adw");
    let _css = install_theme();
    let _animations = enable_yaml_animations();
    let doc = "---\ntitle: Keep\nsummary: Short line that wraps in a narrow pane\n---\n\n# After\n";
    let nav = show(doc, "note.md");
    let win = present_preview(&nav);
    assert_eq!(win.default_size().0, 200, "YAML fixture must start narrow");
    let root = nav.md_box.upcast_ref::<gtk::Widget>();
    let revealer = fm_revealer(root).expect("YAML body must sit in a gtk::Revealer");
    assert_eq!(
        revealer.transition_type(),
        gtk::RevealerTransitionType::SlideDown
    );
    // A narrow pass wraps the second line (3 visual lines vs 2 at 640px, which sits
    // under 1.5x text height + 16px). Hiding at that width and showing at 640px
    // must not keep the narrower pass's wrapped height.
    crate::test_support::pump_until_for(
        || {
            let view = yaml_view(root);
            format!(
                "narrow YAML view is allocated: window={} view={} requested={} mapped={}",
                win.width(),
                view.height(),
                view.height_request(),
                view.is_mapped()
            )
        },
        5_000,
        || {
            let view = yaml_view(root);
            win.width() <= 200
                && view.height_request() > 0
                && view.height() >= view.height_request()
        },
    );
    let (narrow_between, narrow_view_h, narrow_req, _) = yaml_pack(root);
    assert!(click_yaml_toggle(root), "hide control missing");
    assert!(
        !revealer.reveals_child(),
        "hide starts closing the revealer"
    );
    let rev_close = revealer.clone();
    crate::test_support::pump_until("YAML revealer finishes sliding closed", move || {
        !rev_close.is_child_revealed()
    });
    win.set_default_size(640, 480);
    crate::test_support::pump_until("wide YAML view is allocated", || win.width() >= 640);
    let hidden = fm_body(root);
    let hidden_h = revealer.height();
    assert!(
        !hidden.is_visible() && hidden_h == 0,
        "hidden frontmatter still takes height; visible={} height={hidden_h}",
        hidden.is_visible()
    );
    let toggle = find_toggle(root).expect("toggle button");
    let h1 = widgets_with_class(root, "repo-md-h1")
        .into_iter()
        .next()
        .expect("h1");
    let toggle_b = toggle.compute_bounds(root).expect("toggle bounds");
    let h1_b = h1.compute_bounds(root).expect("h1 bounds");
    let hidden_gap = (h1_b.y() - (toggle_b.y() + toggle_b.height())).round() as i32;
    assert!(
        hidden_gap <= 4,
        "hidden YAML button leaves a large gap before # After: gap={hidden_gap}px"
    );

    assert!(click_yaml_toggle(root), "show control missing");
    assert!(revealer.reveals_child(), "show starts opening the revealer");
    if !revealer.is_child_revealed() {
        win.measure(gtk::Orientation::Horizontal, -1);
        win.measure(gtk::Orientation::Vertical, 640);
        win.allocate(640, 480, -1, None);
        assert_eq!(
            yaml_view(root).height_request(),
            -1,
            "height lock must not run while the YAML slide is in progress"
        );
    }
    let rev_open = revealer.clone();
    crate::test_support::pump_until("YAML revealer finishes sliding open", move || {
        rev_open.is_child_revealed()
    });
    win.measure(gtk::Orientation::Horizontal, -1);
    win.measure(gtk::Orientation::Vertical, 640);
    win.allocate(640, 480, -1, None);
    while gtk::glib::MainContext::default().iteration(false) {}
    win.measure(gtk::Orientation::Horizontal, -1);
    win.measure(gtk::Orientation::Vertical, 640);
    win.allocate(640, 480, -1, None);
    let (between, view_h, request, probe_h) = yaml_pack(root);
    let text_h = yaml_text_px(&yaml_view(root), 616);
    assert!(
        between > 0
            && request == text_h
            && view_h <= text_h + 12
            && view_h < narrow_view_h
            && between < narrow_between,
        "showing YAML again leaves a gap before the closing rule; between={between} (narrow={narrow_between}) view={view_h} (narrow={narrow_view_h}) request={request} (narrow={narrow_req}) probe={probe_h} text={text_h}"
    );
}
