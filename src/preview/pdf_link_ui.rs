//! Review pop-up for one PDF link. Copy stays in the app. Open is a separate button.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use super::pdf_links::{self, LinkReview, OpenChoice};

pub struct ReviewWidgets {
    pub root: gtk::Box,
    pub copy: Option<gtk::Button>,
    pub open: Option<gtk::Button>,
}

/// The heading, the host, the full address, the warnings, and the buttons.
pub fn review_widgets(review: &LinkReview) -> ReviewWidgets {
    ensure_link_css();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 6);
    root.add_css_class("pdf-link-review");
    root.set_width_request(420);

    let title = gtk::Label::new(Some(review.title));
    title.add_css_class("title-4");
    title.set_xalign(0.0);
    title.set_margin_top(0);
    title.set_margin_bottom(0);
    root.append(&title);

    if !review.host.is_empty() {
        let host = gtk::Label::new(Some(&review.host));
        host.add_css_class("title-2");
        host.set_xalign(0.0);
        host.set_wrap(true);
        host.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        host.set_margin_top(0);
        host.set_margin_bottom(0);
        root.append(&host);
    }
    if let Some(unicode) = review.unicode_host.as_ref() {
        if Some(unicode.as_str()) != Some(review.host.as_str()) {
            let line = gtk::Label::new(Some(unicode));
            line.set_xalign(0.0);
            line.set_wrap(true);
            line.set_wrap_mode(gtk::pango::WrapMode::WordChar);
            line.set_margin_top(0);
            line.set_margin_bottom(0);
            line.add_css_class("pdf-link-dim");
            root.append(&line);
        }
    }
    if !review.url_display.is_empty() {
        let url = gtk::Label::new(None);
        url.set_use_markup(true);
        url.set_selectable(true);
        url.set_wrap(true);
        url.set_wrap_mode(gtk::pango::WrapMode::Char);
        url.set_ellipsize(gtk::pango::EllipsizeMode::None);
        url.set_xalign(0.0);
        url.set_width_chars(42);
        url.set_max_width_chars(42);
        url.set_margin_top(0);
        url.set_margin_bottom(0);
        url.add_css_class("monospace");
        url.add_css_class("pdf-link-url");
        url.set_markup(&pdf_links::url_markup(
            &review.url_display,
            &review.registrable,
        ));
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .propagate_natural_width(false)
            .max_content_height(6 * 22)
            .css_classes(["pdf-link-url-scroll"])
            .child(&url)
            .build();
        scroll.set_margin_top(0);
        scroll.set_margin_bottom(0);
        root.append(&scroll);
    }
    for warning in &review.warnings {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
        row.set_margin_top(0);
        row.set_margin_bottom(0);
        let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
        icon.set_valign(gtk::Align::Start);
        icon.add_css_class("pdf-link-warning");
        let line = gtk::Label::new(Some(warning));
        line.set_xalign(0.0);
        line.set_hexpand(true);
        line.set_wrap(true);
        line.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        line.set_max_width_chars(42);
        line.set_margin_top(0);
        line.set_margin_bottom(0);
        line.add_css_class("pdf-link-warning");
        row.append(&icon);
        row.append(&line);
        root.append(&row);
    }

    let copy = if review.url_original.is_empty() {
        None
    } else {
        let button = gtk::Button::with_label(review.copy_label);
        button.set_receives_default(true);
        Some(button)
    };
    let open = review.open.map(|choice| {
        let label = match choice {
            OpenChoice::Browser => "Open in browser",
            OpenChoice::Mail => "Open in mail app",
        };
        gtk::Button::with_label(label)
    });
    if copy.is_some() || open.is_some() {
        let row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        row.set_halign(gtk::Align::End);
        row.set_margin_top(0);
        if let Some(button) = copy.as_ref() {
            row.append(button);
        }
        if let Some(button) = open.as_ref() {
            row.append(button);
        }
        root.append(&row);
    }
    describe(root.upcast_ref(), review);
    ReviewWidgets { root, copy, open }
}

pub fn describe(widget: &gtk::Widget, review: &LinkReview) {
    widget.update_property(&[
        gtk::accessible::Property::Label(review.title),
        gtk::accessible::Property::Description(&review.description),
    ]);
}

/// Focus ring placed over one link. The caller sets the size.
#[must_use]
pub fn focus_mark() -> gtk::Box {
    ensure_link_css();
    let mark = gtk::Box::new(gtk::Orientation::Vertical, 0);
    mark.add_css_class("pdf-link-focus");
    mark.set_can_target(false);
    mark.set_focusable(false);
    mark
}

pub fn hand_cursor() -> Option<gdk::Cursor> {
    gdk::Cursor::from_name("pointer", None)
}

fn ensure_link_css() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        debug_assert!(pdf_links::contrast_ratio((0, 0, 0), (255, 255, 255)) >= 3.0);
        debug_assert!(pdf_links::contrast_ratio((255, 255, 255), (0, 0, 0)) >= 3.0);
        let css = gtk::CssProvider::new();
        css.load_from_string(
            ".pdf-link-review { padding: 12px; background-color: @window_bg_color; color: @window_fg_color; }
.pdf-link-popover contents { padding: 0; }
.pdf-link-url-scroll { min-height: 0; padding: 0; margin: 0; }
.pdf-link-dim { color: alpha(@window_fg_color, 0.7); }
.pdf-link-url { color: @window_fg_color; }
.pdf-link-warning { color: @warning_color; }
.pdf-link-focus { background-color: transparent; box-shadow: inset 0 0 0 2px #000000, inset 0 0 0 4px #ffffff; }",
        );
        if let Some(display) = gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &css,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

/// Keys while the review is open. Escape closes. Ctrl+C copies the real address.
pub fn bind_review_keys<F, G>(root: &gtk::Widget, on_escape: F, on_copy: G)
where
    F: Fn() + 'static,
    G: Fn() + 'static,
{
    let keys = gtk::EventControllerKey::new();
    keys.connect_key_pressed(move |_, key, _, mods| {
        let mods = mods
            & (gdk::ModifierType::CONTROL_MASK
                | gdk::ModifierType::SHIFT_MASK
                | gdk::ModifierType::ALT_MASK
                | gdk::ModifierType::SUPER_MASK);
        if key == gdk::Key::Escape {
            on_escape();
            return glib::Propagation::Stop;
        }
        if (key == gdk::Key::c || key == gdk::Key::C) && mods == gdk::ModifierType::CONTROL_MASK {
            on_copy();
            return glib::Propagation::Stop;
        }
        glib::Propagation::Proceed
    });
    root.add_controller(keys);
}
