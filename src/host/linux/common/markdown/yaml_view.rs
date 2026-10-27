//! Collapsible YAML front matter in the Markdown preview.

use gtk::glib;
use gtk::prelude::*;
use sourceview5::prelude::*;

use crate::editor::editor_place_insert_start;
use crate::host::linux::common::markdown::preview::{self, MdPreviewNav};
use crate::theme;

pub(crate) fn patch_yaml_widget(widget: &gtk::Widget, body: &str, hidden: bool) -> bool {
    let Some(view) = preview::find_source_view(widget) else {
        return false;
    };
    let buffer = view.buffer();
    let current = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    if current.as_str() != body {
        buffer.set_text(body);
        md_yaml_sync_height(&view, view.width());
    }
    if let (Some(revealer), Some(body_box), Some(button)) = (
        find_yaml_revealer(widget),
        find_css_box(widget, "repo-md-fm-body"),
        find_yaml_toggle(widget),
    ) {
        apply_yaml_fold(&revealer, &body_box, &button, hidden);
    }
    true
}

fn md_front_matter_hr() -> gtk::Separator {
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("repo-md-fm-hr");
    sep
}

pub(crate) fn front_matter_view(body: &str, nav: &MdPreviewNav) -> gtk::Widget {
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.add_css_class("repo-md-front-matter");
    host.set_hexpand(true);
    host.set_vexpand(false);
    let body_box = gtk::Box::new(gtk::Orientation::Vertical, 0);
    body_box.add_css_class("repo-md-fm-body");
    body_box.set_hexpand(true);
    body_box.append(&md_front_matter_hr());
    body_box.append(&md_yaml_view(body));
    body_box.append(&md_front_matter_hr());
    let hidden = nav.yaml_hidden.get();
    let revealer = gtk::Revealer::builder()
        .transition_type(gtk::RevealerTransitionType::None)
        .transition_duration(YAML_SLIDE_MS)
        .reveal_child(!hidden)
        .hexpand(true)
        .vexpand(false)
        .child(&body_box)
        .build();
    revealer.set_transition_type(gtk::RevealerTransitionType::SlideDown);
    let rev_body = body_box.clone();
    revealer.connect_child_revealed_notify(move |rev| {
        if !rev.reveals_child() && !rev.is_child_revealed() {
            rev_body.set_visible(false);
            return;
        }
        if rev.reveals_child() && rev.is_child_revealed() {
            if let Some(view) = preview::find_source_view(rev_body.upcast_ref()) {
                let width = rev
                    .parent()
                    .map(|host| host.width())
                    .unwrap_or(0)
                    .max(rev.width())
                    .max(rev_body.width())
                    .max(view.width());
                md_yaml_sync_height(&view, width);
            }
        }
    });
    let toggle = gtk::Button::builder()
        .has_frame(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "caption", "dim-label", "repo-md-fm-toggle"])
        .build();
    toggle.set_widget_name(YAML_TOGGLE_NAME);
    let folded = body_box.clone();
    let rev = revealer.clone();
    let flag = nav.yaml_hidden.clone();
    toggle.connect_clicked(move |button| {
        let hide = rev.reveals_child();
        flag.set(hide);
        apply_yaml_fold(&rev, &folded, button, hide);
    });
    host.append(&toggle);
    host.append(&revealer);
    apply_yaml_fold(&revealer, &body_box, &toggle, hidden);
    host.upcast()
}

/// Slide the rules and YAML open or closed. The source block is not edited.
fn apply_yaml_fold(revealer: &gtk::Revealer, body: &gtk::Box, button: &gtk::Button, hidden: bool) {
    if let Some(host) = revealer.parent() {
        if hidden {
            host.add_css_class("repo-md-fm-collapsed");
        } else {
            host.remove_css_class("repo-md-fm-collapsed");
        }
    }
    if !hidden {
        // A probe resize can lock the wrapped height. Opening the fold drops
        // that request so the text is measured at the width it is shown at.
        release_yaml_height(body);
        body.set_visible(true);
        if let Some(view) = preview::find_source_view(body.upcast_ref()) {
            let width = revealer
                .parent()
                .map(|host| host.width())
                .unwrap_or(0)
                .max(revealer.width())
                .max(body.width())
                .max(view.width());
            if width >= crate::pane::FILE_HEADER_MARGIN_X && view.width() != width {
                let text_h = md_yaml_text_height(&view, width);
                if text_h > 0 {
                    view.allocate(width, text_h, -1, None);
                }
            }
        }
        revealer.set_reveal_child(true);
        if revealer.is_child_revealed() {
            if let Some(view) = preview::find_source_view(body.upcast_ref()) {
                let width = revealer
                    .parent()
                    .map(|host| host.width())
                    .unwrap_or(0)
                    .max(revealer.width())
                    .max(body.width())
                    .max(view.width());
                if width >= crate::pane::FILE_HEADER_MARGIN_X {
                    md_yaml_sync_height(&view, width);
                } else {
                    let buf = view.buffer();
                    let text = buf.text(&buf.start_iter(), &buf.end_iter(), false);
                    view.set_height_request(preview::md_fence_min_content_height(&view, &text));
                }
            }
        }
    } else {
        revealer.set_reveal_child(false);
        if !revealer.is_child_revealed() {
            body.set_visible(false);
        }
    }
    if hidden {
        button.set_label("YAML - Frontmatter");
        button.set_tooltip_text(Some("Show YAML frontmatter"));
        button.update_property(&[gtk::accessible::Property::Label("Show YAML frontmatter")]);
    } else {
        button.set_label("Hide - Frontmatter");
        button.set_tooltip_text(Some("Hide YAML frontmatter"));
        button.update_property(&[gtk::accessible::Property::Label("Hide YAML frontmatter")]);
    }
}

const YAML_TOGGLE_NAME: &str = "md-yaml-toggle";
const YAML_SLIDE_MS: u32 = 180;

/// Drop a height recorded while the block was hidden or the column was narrow.
fn release_yaml_height(body: &gtk::Box) {
    let Some(view) = preview::find_source_view(body.upcast_ref()) else {
        return;
    };
    view.set_height_request(-1);
    unsafe { view.set_data(YAML_WIDTH_KEY, 0i32) };
}

pub(crate) fn remember_yaml_fold(host: &gtk::Box, nav: &MdPreviewNav) {
    let file = nav.file_rel.borrow().clone();
    let same = {
        let tracked = nav.yaml_file.borrow();
        nav.yaml_tracked.get() && tracked.as_ref() == file.as_ref()
    };
    if !same {
        return;
    }
    if let Some(revealer) = find_yaml_revealer(host.upcast_ref()) {
        nav.yaml_hidden.set(!revealer.reveals_child());
        return;
    }
    let Some(body) = find_css_box(host.upcast_ref(), "repo-md-fm-body") else {
        return;
    };
    nav.yaml_hidden.set(!body.is_visible());
}

pub(crate) fn note_yaml_file(nav: &MdPreviewNav) {
    let file = nav.file_rel.borrow().clone();
    let same = {
        let tracked = nav.yaml_file.borrow();
        nav.yaml_tracked.get() && tracked.as_ref() == file.as_ref()
    };
    if same {
        return;
    }
    nav.yaml_tracked.set(true);
    nav.yaml_file.replace(file);
    let hidden = crate::settings::auto_hide_yaml_front_matter(crate::settings::load().as_ref());
    nav.yaml_hidden.set(hidden);
}

fn find_css_box(widget: &gtk::Widget, class: &str) -> Option<gtk::Box> {
    if widget.has_css_class(class) {
        if let Some(box_) = widget.downcast_ref::<gtk::Box>() {
            return Some(box_.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_css_box(&node, class) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn find_yaml_revealer(widget: &gtk::Widget) -> Option<gtk::Revealer> {
    if let Some(revealer) = widget.downcast_ref::<gtk::Revealer>() {
        return Some(revealer.clone());
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_yaml_revealer(&node) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn find_yaml_toggle(widget: &gtk::Widget) -> Option<gtk::Button> {
    if widget.widget_name() == YAML_TOGGLE_NAME {
        if let Some(button) = widget.downcast_ref::<gtk::Button>() {
            return Some(button.clone());
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        if let Some(found) = find_yaml_toggle(&node) {
            return Some(found);
        }
        child = node.next_sibling();
    }
    None
}

fn md_yaml_view(body: &str) -> gtk::Widget {
    let buf = sourceview5::Buffer::builder()
        .enable_undo(false)
        .highlight_syntax(true)
        .build();
    buf.set_highlight_matching_brackets(false);
    let view = sourceview5::View::builder()
        .buffer(&buf)
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .show_line_numbers(false)
        .highlight_current_line(false)
        .wrap_mode(gtk::WrapMode::Char)
        .left_margin(0)
        .right_margin(0)
        .top_margin(0)
        .bottom_margin(0)
        .focusable(false)
        .hexpand(true)
        .vexpand(false)
        .css_classes(["repo-md-yaml"])
        .build();
    theme::bind_sourceview_scheme(&buf);
    buf.set_language(preview::md_source_language("yaml").as_ref());
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.set_hexpand(true);
    host.set_vexpand(false);
    let probe = gtk::DrawingArea::builder()
        .hexpand(true)
        .vexpand(false)
        .can_target(false)
        .content_height(0)
        .css_classes(["repo-md-yaml-probe"])
        .build();
    host.append(&probe);
    host.append(&view);
    view.set_height_request(preview::md_fence_min_content_height(&view, body));
    buf.set_text(body);
    editor_place_insert_start(&buf);
    probe.connect_resize(glib::clone!(
        #[weak]
        view,
        move |_, width, _| {
            md_yaml_sync_height(&view, width);
        }
    ));
    view.connect_map(glib::clone!(
        #[weak]
        view,
        move |_| {
            md_yaml_sync_height(&view, view.width());
            view.queue_draw();
        }
    ));
    host.upcast()
}

fn yaml_slide_blocks_lock(view: &sourceview5::View) -> bool {
    if !view.is_visible() {
        return true;
    }
    let mut current = view.parent();
    while let Some(node) = current {
        if let Some(revealer) = node.downcast_ref::<gtk::Revealer>() {
            return !revealer.reveals_child() || !revealer.is_child_revealed();
        }
        current = node.parent();
    }
    false
}

fn md_yaml_sync_height(view: &sourceview5::View, width: i32) {
    // A Maximize frame is only a few pixels wide. Recording that height
    // makes the closing rule sit far below the YAML after Tools returns.
    if yaml_slide_blocks_lock(view) || width < crate::pane::FILE_HEADER_MARGIN_X {
        return;
    }
    let seen = unsafe { view.data::<i32>(YAML_WIDTH_KEY) }.map(|ptr| unsafe { *ptr.as_ref() });
    if seen == Some(width) {
        return;
    }
    let text_h = md_yaml_text_height(view, width);
    if text_h <= 0 {
        return;
    }
    unsafe { view.set_data(YAML_WIDTH_KEY, width) };
    view.set_height_request(-1);
    view.set_height_request(text_h);
    if view.width() != width {
        view.allocate(width, text_h, -1, None);
    }
    let view = view.clone();
    glib::idle_add_local_once(move || {
        view.queue_resize();
    });
}

/// Text height at `width`, ignoring a size request left over from another wrap.
fn md_yaml_text_height(view: &sourceview5::View, width: i32) -> i32 {
    let buffer = view.buffer();
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    let layout = view.create_pango_layout(Some(text.as_str()));
    layout.set_width(width.max(1) * gtk::pango::SCALE);
    layout.set_wrap(gtk::pango::WrapMode::Char);
    layout.pixel_size().1
}

const YAML_WIDTH_KEY: &str = "gm-yaml-w";
