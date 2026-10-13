//! Review pop-up for one PDF or Markdown link. Copy stays in the app. Open is a separate button.

use adw::prelude::AdwDialogExt;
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
    root.set_width_request(360);
    root.set_halign(gtk::Align::Start);
    root.set_valign(gtk::Align::Start);
    root.set_vexpand(false);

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
        url.set_yalign(0.0);
        url.set_valign(gtk::Align::Start);
        url.set_vexpand(false);
        url.add_css_class("monospace");
        url.add_css_class("pdf-link-url");
        url.set_markup(&pdf_links::url_markup(
            &review.url_display,
            &review.registrable,
        ));
        // A selectable label selects all of its text when it is shown. Clear
        // that before the popover opens, or GTK paints a grey unfocused selection.
        url.select_region(0, 0);
        let scroll = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .vscrollbar_policy(gtk::PolicyType::Automatic)
            .propagate_natural_height(true)
            .propagate_natural_width(false)
            .vexpand(false)
            .valign(gtk::Align::Start)
            .css_classes(["pdf-link-url-scroll"])
            .child(&url)
            .build();
        // Overlay scrolling fades the bar until the pointer is over it, so a
        // long address looks like it does not scroll.
        scroll.set_overlay_scrolling(false);
        scroll.set_margin_top(0);
        scroll.set_margin_bottom(0);
        bind_url_scroll(&url, &scroll);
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

/// Lines of the address kept in view. The cap is this many real line heights.
const URL_VISIBLE_LINES: i32 = 6;

/// Pixel height of `URL_VISIBLE_LINES` in the label's current font.
///
/// Pango line spacing is `metrics.height()` in Pango units. Rounding once
/// at the end keeps the last visible line whole. A fixed `6 * 22` is taller
/// than that spacing and cuts the next line in half.
fn url_line_cap(url: &gtk::Label) -> i32 {
    let unit = url.pango_context().metrics(None, None).height().max(1);
    let bottom = unit.saturating_mul(URL_VISIBLE_LINES);
    ((bottom + gtk::pango::SCALE - 1) / gtk::pango::SCALE).max(1)
}

fn apply_url_scroll(url: &gtk::Label, scroll: &gtk::ScrolledWindow) {
    let cap = url_line_cap(url);
    scroll.set_max_content_height(cap);
    let (min_w, _, _, _) = url.measure(gtk::Orientation::Horizontal, -1);
    let allocated = url.width();
    let width = if allocated > 1 {
        allocated
    } else {
        min_w.max(1)
    };
    let (_, natural, _, _) = url.measure(gtk::Orientation::Vertical, width);
    let policy = if natural > cap {
        gtk::PolicyType::Always
    } else {
        gtk::PolicyType::Automatic
    };
    scroll.set_vscrollbar_policy(policy);
}

fn bind_url_scroll(url: &gtk::Label, scroll: &gtk::ScrolledWindow) {
    apply_url_scroll(url, scroll);
    let realized = scroll.clone();
    url.connect_realize(move |url| apply_url_scroll(url, &realized));
    let mapped = scroll.clone();
    url.connect_map(move |url| apply_url_scroll(url, &mapped));
}

fn ensure_link_css() {
    use std::sync::Once;
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        debug_assert!(pdf_links::contrast_ratio((0, 0, 0), (255, 255, 255)) >= 3.0);
        debug_assert!(pdf_links::contrast_ratio((255, 255, 255), (0, 0, 0)) >= 3.0);
        let css = gtk::CssProvider::new();
        // The review leaves the popover background alone so the arrow matches.
        // `min-height: 0` on the scrolled window does not shrink it: the
        // vertical scrollbar slider's minimum length becomes the window's
        // minimum height, which opens a gap around a one-line address.
        css.load_from_string(
            ".pdf-link-review { padding: 12px; color: @window_fg_color; }
.pdf-link-review label > selection { background-color: alpha(@accent_bg_color, 0.35); color: inherit; }
.pdf-link-popover contents { padding: 0; }
.pdf-link-url-scroll { min-height: 0; padding: 0; margin: 0; }
.pdf-link-url-scroll scrollbar slider { min-height: 0; min-width: 0; }
.pdf-link-url-scroll.undershoot-bottom > undershoot.bottom {
  background: linear-gradient(to top, alpha(@window_fg_color, 0.45), transparent);
}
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

/// Focus `button` when `dialog` opens, if it can run, and again when the dialog maps.
pub(crate) fn focus_dialog_start(dialog: &adw::Dialog, button: &gtk::Button) {
    if button.is_sensitive() {
        dialog.set_focus(Some(button));
    }
    dialog.connect_map(glib::clone!(
        #[weak]
        button,
        move |dialog| {
            if button.is_sensitive() {
                dialog.set_focus(Some(&button));
                let _ = button.grab_focus();
            }
        }
    ));
}

#[cfg(test)]
#[test]
fn fpc_dialog_start_focus_has_one_owner() {
    fn non_test(src: &str) -> &str {
        src.split("#[cfg(test)]\nmod tests").next().unwrap_or(src)
    }
    let tracking = non_test(include_str!("../worktree/tracking_review.rs"));
    let links = non_test(include_str!("previewers/pdf/links.rs"));
    assert!(
        tracking.contains("focus_dialog_start("),
        "tracking review must call focus_dialog_start"
    );
    assert!(
        !tracking.contains("connect_map"),
        "tracking review must not own a map handler"
    );
    assert!(
        links.contains("focus_dialog_start("),
        "pdf link dialog must call focus_dialog_start"
    );
    assert!(
        !links.contains("button.grab_focus()"),
        "pdf link dialog must not grab before present"
    );
    let files = include_str!("../app/window/files_changes.rs");
    let marker = "fn adopt_composer_field";
    let start = files.find(marker).expect("adopt_composer_field");
    let rest = &files[start..];
    let end = rest[marker.len()..]
        .find("\nfn ")
        .map(|at| at + marker.len())
        .unwrap_or(rest.len());
    let adopt = &rest[..end];
    assert!(
        adopt.contains("#[weak]"),
        "composer focus must capture weakly"
    );
    assert!(
        !adopt.contains("let view = view.clone();"),
        "composer focus must not clone the text view"
    );
}

/// Focus Copy, then open the popover. The address never takes focus on open,
/// so it does not select itself while a button has focus.
pub fn popup_review(popover: &gtk::Popover, copy: Option<&gtk::Button>) {
    if let Some(button) = copy {
        let _ = button.grab_focus();
    }
    popover.popup();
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

#[cfg(test)]
mod tests {
    use super::*;

    fn review_for(uri: &str) -> pdf_links::LinkReview {
        match pdf_links::link_outcome(&pdf_links::PdfAction::Uri(uri.to_string()), None, None) {
            pdf_links::LinkOutcome::Review(review) => review,
            pdf_links::LinkOutcome::Jump(_) => panic!("expected a review"),
        }
    }

    fn present(root: &gtk::Widget) -> crate::test_support::TestWindow {
        let _ = adw::init();
        let win = gtk::Window::new();
        win.set_default_size(520, 420);
        win.set_child(Some(root));
        let win = crate::test_support::TestWindow::adopt(win);
        win.present();
        win
    }

    fn sibling_with_class(root: &gtk::Widget, class: &str) -> gtk::Widget {
        let mut child = root.first_child();
        while let Some(widget) = child {
            if widget.has_css_class(class) {
                return widget;
            }
            child = widget.next_sibling();
        }
        panic!("missing {class}");
    }

    fn scrolled_url(scroll: &gtk::Widget) -> (gtk::ScrolledWindow, gtk::Label) {
        let scroll = scroll
            .clone()
            .downcast::<gtk::ScrolledWindow>()
            .expect("scroll");
        let child = scroll.child().expect("child");
        let label = if let Ok(label) = child.clone().downcast::<gtk::Label>() {
            label
        } else {
            child
                .first_child()
                .expect("url")
                .downcast::<gtk::Label>()
                .expect("label")
        };
        (scroll, label)
    }

    fn vertical_scrollbar(scroll: &gtk::Widget) -> gtk::Widget {
        let mut child = scroll.first_child();
        while let Some(widget) = child {
            if widget.has_css_class("vertical") {
                return widget;
            }
            child = widget.next_sibling();
        }
        panic!("missing vertical scrollbar");
    }

    fn gap(top: &gtk::Widget, bottom: &gtk::Widget, origin: &gtk::Widget) -> i32 {
        let above = top.compute_bounds(origin).expect("top bounds");
        let below = bottom.compute_bounds(origin).expect("bottom bounds");
        (below.y() - (above.y() + above.height())).round() as i32
    }

    #[gtk::test]
    fn review_gaps_stay_at_the_box_spacing() {
        let _windows = crate::test_support::window_permit();
        let review = review_for("https://user:secret@example.com/a");
        let widgets = review_widgets(&review);
        let root = widgets.root.clone();
        assert_eq!(root.width_request(), 360);
        let _win = present(root.upcast_ref());
        let host = sibling_with_class(root.upcast_ref(), "title-2");
        let scroll_widget = sibling_with_class(root.upcast_ref(), "pdf-link-url-scroll");
        let (_scroll, url) = scrolled_url(&scroll_widget);
        let warning = scroll_widget.next_sibling().expect("warning");
        crate::test_support::pump_until("the review is laid out", || {
            root.width() > 0 && url.height() > 0 && warning.height() > 0
        });
        let origin = root.upcast_ref();
        let host_url = gap(&host, url.upcast_ref(), origin);
        let url_warn = gap(url.upcast_ref(), &warning, origin);
        assert!(
            host_url <= 6 && url_warn <= 6,
            "host to address {host_url}px, address to warning {url_warn}px"
        );
        assert!(
            host_url >= 0 && url_warn >= 0,
            "negative gaps host {host_url} warning {url_warn}"
        );
        let desc = url.pango_context().font_description().expect("font");
        let family = desc
            .family()
            .map(|name| name.to_string())
            .unwrap_or_default();
        assert!(
            family.to_ascii_lowercase().contains("mono"),
            "address font is {family}"
        );
    }

    #[gtk::test]
    fn long_address_scrolls_in_whole_lines() {
        let _windows = crate::test_support::window_permit();
        let uri = format!("https://example.com/{}", "abcdefghij/".repeat(40));
        let review = review_for(&uri);
        let widgets = review_widgets(&review);
        let root = widgets.root.clone();
        let _win = present(root.upcast_ref());
        let scroll_widget = sibling_with_class(root.upcast_ref(), "pdf-link-url-scroll");
        let (scroll, url) = scrolled_url(&scroll_widget);
        crate::test_support::pump_until("the long address is laid out", || {
            url.height() > 0 && scroll.max_content_height() > 1
        });
        let unit = url.pango_context().metrics(None, None).height().max(1);
        let cap = ((unit.saturating_mul(URL_VISIBLE_LINES) + gtk::pango::SCALE - 1)
            / gtk::pango::SCALE)
            .max(1);
        assert_eq!(scroll.max_content_height(), cap);
        let stride = (unit / gtk::pango::SCALE).max(1);
        assert!(
            (cap - stride * URL_VISIBLE_LINES).unsigned_abs() <= 1,
            "cap {cap} is not {URL_VISIBLE_LINES} lines of {stride}px"
        );
        assert!(
            scroll.height() <= cap,
            "scrolled height {} exceeds the {cap}px line cap",
            scroll.height()
        );
        let bar = vertical_scrollbar(scroll.upcast_ref());
        assert!(
            bar.width() > 0 && bar.height() > 0,
            "a long address shows a scrollbar, {}x{}",
            bar.width(),
            bar.height()
        );
    }

    #[gtk::test]
    fn long_address_keeps_the_scrollbar_visible() {
        let _windows = crate::test_support::window_permit();
        let uri = format!("https://example.com/{}", "abcdefghij/".repeat(40));
        let review = review_for(&uri);
        let widgets = review_widgets(&review);
        let root = widgets.root.clone();
        let _win = present(root.upcast_ref());
        let scroll_widget = sibling_with_class(root.upcast_ref(), "pdf-link-url-scroll");
        let (scroll, url) = scrolled_url(&scroll_widget);
        assert!(!scroll.is_overlay_scrolling());
        crate::test_support::pump_until("the long address shows its scrollbar", || {
            url.height() > 0 && scrollbar_is_visible(&scroll)
        });
        assert!(!scroll.is_overlay_scrolling());
        let bar = vertical_scrollbar(scroll.upcast_ref());
        assert!(bar.is_visible());
        assert!(bar.opacity() > 0.9, "scrollbar opacity {}", bar.opacity());
        assert!(
            bar.width() > 0 && bar.height() > 0,
            "scrollbar {}x{}",
            bar.width(),
            bar.height()
        );
        let vadj = scroll.vadjustment();
        assert!(
            vadj.upper() > vadj.page_size() + 1.0,
            "address overflows: upper {} page {}",
            vadj.upper(),
            vadj.page_size()
        );
        assert!(
            url.width() + bar.width() <= scroll.width() + 1,
            "address {} plus bar {} overlaps the {}px scroller",
            url.width(),
            bar.width(),
            scroll.width()
        );
    }

    #[gtk::test]
    fn opening_the_review_leaves_the_address_unselected() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let review = review_for("https://example.com/a");
        let widgets = review_widgets(&review);
        let copy = widgets.copy.expect("copy");
        let root = widgets.root;
        let anchor = gtk::Label::new(Some("page"));
        let win = gtk::Window::new();
        win.set_default_size(520, 420);
        win.set_child(Some(&anchor));
        let win = crate::test_support::TestWindow::adopt(win);
        win.present();
        let popover = gtk::Popover::new();
        popover.add_css_class("pdf-link-popover");
        popover.set_child(Some(&root));
        popover.set_default_widget(Some(&copy));
        popover.set_parent(&anchor);
        popup_review(&popover, Some(&copy));
        assert!(copy.is_focus(), "Copy has focus");
        let scroll_widget = sibling_with_class(root.upcast_ref(), "pdf-link-url-scroll");
        let (_scroll, url) = scrolled_url(&scroll_widget);
        assert!(url.selection_bounds().is_none());
        popover.popdown();
        popover.unparent();
    }

    fn scrollbar_is_visible(scroll: &gtk::ScrolledWindow) -> bool {
        let mut child = scroll.first_child();
        while let Some(widget) = child {
            if widget.has_css_class("vertical") {
                return widget.is_visible()
                    && widget.opacity() > 0.9
                    && widget.width() > 0
                    && widget.height() > 0;
            }
            child = widget.next_sibling();
        }
        false
    }

    #[gtk::test]
    fn fpc_dialog_start_focus_lands_on_button() {
        let _windows = crate::test_support::window_permit();
        let _ = adw::init();
        let win = gtk::Window::new();
        win.set_default_size(480, 320);
        let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
        win.set_child(Some(&host));
        let win = crate::test_support::TestWindow::adopt(win);
        win.present();

        let dialog = adw::Dialog::new();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let entry = gtk::Entry::new();
        let button = gtk::Button::with_label("Copy");
        column.append(&entry);
        column.append(&button);
        dialog.set_child(Some(&column));
        focus_dialog_start(&dialog, &button);
        dialog.present(Some(&*win));
        crate::test_support::pump_until("the button is focused", || button.is_focus());
        assert!(button.is_focus(), "starting focus lands on the button");
        dialog.close();

        let dialog = adw::Dialog::new();
        let column = gtk::Box::new(gtk::Orientation::Vertical, 6);
        let entry = gtk::Entry::new();
        let button = gtk::Button::with_label("Copy");
        button.set_sensitive(false);
        column.append(&entry);
        column.append(&button);
        dialog.set_child(Some(&column));
        focus_dialog_start(&dialog, &button);
        dialog.present(Some(&*win));
        crate::test_support::pump_until("the insensitive dialog is mapped", || dialog.is_mapped());
        assert!(
            !button.is_focus(),
            "an insensitive button does not take focus"
        );
        dialog.close();
    }
}
