//! Review pop-up for one PDF link. Copy stays in the app. Open is a separate button.

use gtk::gdk;
use gtk::glib;
use gtk::prelude::*;

use super::pdf_links::{self, LinkReview, OpenChoice, REVIEW_BG, REVIEW_DIM, REVIEW_FG};

pub struct ReviewWidgets {
    pub root: gtk::Box,
    pub copy: Option<gtk::Button>,
    pub open: Option<gtk::Button>,
}

/// The heading, the host, the full address, the warnings, and the buttons.
pub fn review_widgets(review: &LinkReview) -> ReviewWidgets {
    ensure_link_css();
    let root = gtk::Box::new(gtk::Orientation::Vertical, 8);
    root.add_css_class("pdf-link-review");
    root.set_margin_top(12);
    root.set_margin_bottom(12);
    root.set_margin_start(12);
    root.set_margin_end(12);
    root.set_width_request(360);

    let title = gtk::Label::new(Some(review.title));
    title.add_css_class("title-4");
    title.set_xalign(0.0);
    root.append(&title);

    if !review.host.is_empty() {
        let host = gtk::Label::new(None);
        host.set_use_markup(true);
        host.set_xalign(0.0);
        host.set_wrap(true);
        host.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        let fg = rgb(REVIEW_FG);
        host.set_markup(&format!(
            "<span weight=\"bold\" color=\"{fg}\">{}</span>",
            pango_escape(&review.host)
        ));
        root.append(&host);
    }
    if let Some(unicode) = review.unicode_host.as_ref() {
        if Some(unicode.as_str()) != Some(review.host.as_str()) {
            let line = gtk::Label::new(Some(unicode));
            line.set_xalign(0.0);
            line.set_wrap(true);
            line.set_wrap_mode(gtk::pango::WrapMode::WordChar);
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
        url.set_markup(&pdf_links::url_markup(
            &review.url_display,
            &review.registrable,
        ));
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .propagate_natural_width(true)
            .max_content_height(6 * 22)
            .child(&url)
            .build();
        root.append(&scroll);
    }
    for warning in &review.warnings {
        let line = gtk::Label::new(Some(warning));
        line.set_xalign(0.0);
        line.set_wrap(true);
        line.set_wrap_mode(gtk::pango::WrapMode::WordChar);
        line.add_css_class("pdf-link-dim");
        root.append(&line);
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
        row.set_margin_top(4);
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

fn rgb(color: (u8, u8, u8)) -> String {
    format!("#{:02x}{:02x}{:02x}", color.0, color.1, color.2)
}

fn pango_escape(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn ensure_link_css() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        debug_assert!(pdf_links::contrast_ratio(REVIEW_FG, REVIEW_BG) >= 4.5);
        debug_assert!(pdf_links::contrast_ratio(REVIEW_DIM, REVIEW_BG) >= 4.5);
        let css = gtk::CssProvider::new();
        let fg = rgb(REVIEW_FG);
        let dim = rgb(REVIEW_DIM);
        let bg = rgb(REVIEW_BG);
        css.load_from_string(&format!(
            ".pdf-link-review {{ background-color: {bg}; color: {fg}; }}
.pdf-link-dim {{ color: {dim}; }}
.pdf-link-focus {{ border: 2px solid #1a5fb4; background-color: transparent; }}"
        ));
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
