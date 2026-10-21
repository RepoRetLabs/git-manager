//! Hiding YAML front matter is a preview view. The source block stays.

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::PathBuf;
use std::rc::Rc;

use adw::prelude::{PreferencesDialogExt, PreferencesGroupExt, PreferencesRowExt};
use gtk::gio::prelude::SettingsExt;
use gtk::prelude::{ButtonExt, Cast, WidgetExt};

use super::super::PreviewFillScroll;
use super::{fill_markdown_preview, MdPreviewNav};

const SOURCE: &str = "---\ntitle: Keep\n---\n\n# After\n";
const OTHER: &str = "---\nname: Other\n---\n\n# Next\n";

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
    let _clicked = click_yaml_toggle(nav.md_box.upcast_ref());
    let shown = yaml_shown(nav.md_box.upcast_ref());
    let kept = source_kept(&nav, SOURCE);
    let toggle_up = yaml_toggle_visible(nav.md_box.upcast_ref());
    assert!(
        !shown && kept && toggle_up,
        "hiding front matter must keep the source block and leave a control; shown={shown} kept={kept} toggle={toggle_up} source={}",
        nav.source.borrow()
    );

    assert!(click_yaml_toggle(nav.md_box.upcast_ref()));
    assert!(
        yaml_shown(nav.md_box.upcast_ref()) && source_kept(&nav, SOURCE),
        "showing front matter again must keep the source; source={}",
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
        "showing front matter must not turn the preference off"
    );

    let parent = gtk::Window::new();
    let dialog = crate::preferences::assemble(&parent, Some(&settings), Rc::new(|| {}));
    let rows = switch_titles(&dialog);
    assert!(
        rows.iter().any(|(group, title, active)| {
            group == "Display" && title == "Auto-hide YAML front matter" && *active
        }),
        "Display switch missing or off: {rows:?}"
    );
    settings.reset(key);
    let schema = include_str!("../../data/io.github.gitmanager.GitManager.gschema.xml");
    let body = schema
        .split("name=\"auto-hide-yaml-front-matter\"")
        .nth(1)
        .expect("schema key");
    assert!(body.contains("<default>false</default>"));
    assert!(!crate::settings::auto_hide_yaml_front_matter(Some(
        &settings
    )));
}
