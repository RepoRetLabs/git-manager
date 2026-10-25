//! Markdown link review. Copy stays in the app. Open goes through preview safety.
//! Preview and the editor share this popover. An executable is not run.

use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

use gtk::glib;
use gtk::prelude::{ButtonExt, Cast, PopoverExt, WidgetExt};

use crate::host::linux::common::markdown::preview::MdPreviewNav;

pub(crate) fn present_md_link_review(anchor: &gtk::Widget, nav: &MdPreviewNav, uri: &str) {
    present_md_link_review_for(anchor, nav, uri, false, None);
}

pub(crate) fn present_md_link_review_for(
    anchor: &gtk::Widget,
    nav: &MdPreviewNav,
    uri: &str,
    executable: bool,
    editor_rel: Option<PathBuf>,
) {
    close_md_link_review(nav);
    let mut review = crate::preview::pdf_links::external_link_review(uri);
    let class = crate::markdown::links::classify_target(uri, executable);
    if class.copy_only {
        review.open = None;
    } else if class.open_in_editor {
        review.open = Some(crate::preview::pdf_links::OpenChoice::Editor);
        review.title = "Open link?";
        review.url_display = uri.to_string();
        review.url_original = uri.to_string();
        review.warnings.push("This file is not run.".to_string());
    }
    let widgets = crate::preview::link_review::review_widgets(&review);
    let copy = widgets.copy.clone();
    let open = widgets.open.clone();
    let popover = gtk::Popover::new();
    popover.add_css_class("pdf-link-popover");
    popover.set_autohide(true);
    popover.set_has_arrow(true);
    popover.set_child(Some(&widgets.root));
    if let Some(button) = copy.as_ref() {
        popover.set_default_widget(Some(button));
    }
    let width = anchor.width().max(1);
    let height = anchor.height().max(1);
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(0, 0, width, height)));
    popover.set_parent(anchor);
    let original = review.url_original.clone();
    let copy_label = review.copy_label;
    crate::preview::link_review::bind_review_keys(
        widgets.root.upcast_ref(),
        glib::clone!(
            #[weak]
            popover,
            move || popover.popdown()
        ),
        glib::clone!(
            #[weak]
            popover,
            move || copy_md_review(&popover, &original, copy_label)
        ),
    );
    if let Some(button) = copy.clone() {
        let original = review.url_original.clone();
        button.connect_clicked(glib::clone!(
            #[weak]
            popover,
            move |_| copy_md_review(&popover, &original, copy_label)
        ));
    }
    if let Some(button) = open {
        let review = review.clone();
        let editor_rel = editor_rel.clone();
        let open_nav = nav.clone();
        button.connect_clicked(glib::clone!(
            #[weak]
            popover,
            #[weak]
            anchor,
            move |_| {
                if review.open == Some(crate::preview::pdf_links::OpenChoice::Editor) {
                    if let Some(rel) = editor_rel.clone() {
                        let hook = open_nav.on_open_path.borrow().clone();
                        if let Some(hook) = hook {
                            hook(&rel, None);
                        }
                    }
                } else {
                    launch_md_review(&anchor, &review);
                }
                popover.popdown();
            }
        ));
    }
    let slot = Rc::downgrade(&nav.link_popover);
    popover.connect_closed(move |popover| {
        let Some(slot) = slot.upgrade() else {
            popover.unparent();
            return;
        };
        let current = slot.borrow_mut().take();
        let same = current.as_ref().is_some_and(|open| open == popover);
        if !same {
            *slot.borrow_mut() = current;
            return;
        }
        popover.unparent();
    });
    crate::preview::link_review::describe(popover.upcast_ref(), &review);
    crate::preview::link_review::popup_review(&popover, copy.as_ref());
    *nav.link_popover.borrow_mut() = Some(popover);
}

pub(crate) fn close_md_link_review(nav: &MdPreviewNav) {
    let popover = nav.link_popover.borrow_mut().take();
    if let Some(popover) = popover {
        popover.popdown();
        popover.unparent();
    }
}

fn copy_md_review(popover: &gtk::Popover, original: &str, copy_label: &'static str) {
    let Some(root) = popover.root() else {
        return;
    };
    root.clipboard().set_text(original);
    let Some(button) =
        review_button(popover, copy_label).or_else(|| review_button(popover, "Copied"))
    else {
        return;
    };
    button.set_label("Copied");
    let label = copy_label.to_string();
    glib::timeout_add_local_once(
        Duration::from_millis(1500),
        glib::clone!(
            #[weak]
            button,
            move || button.set_label(&label)
        ),
    );
}

fn review_button(popover: &gtk::Popover, label: &str) -> Option<gtk::Button> {
    let child = popover.child()?;
    find_button(&child, label)
}

fn find_button(widget: &gtk::Widget, label: &str) -> Option<gtk::Button> {
    if let Ok(button) = widget.clone().downcast::<gtk::Button>() {
        if button.label().as_deref() == Some(label) {
            return Some(button);
        }
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_button(&widget, label) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn launch_md_review(anchor: &gtk::Widget, review: &crate::preview::pdf_links::LinkReview) {
    let window = anchor
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    struct Launcher<'a> {
        parent: Option<&'a gtk::Window>,
    }
    impl crate::preview::pdf_links::LinkLauncher for Launcher<'_> {
        fn open_browser(&mut self, uri: &str) {
            crate::host::linux::common::preview::launch::launch_allowed_uri(self.parent, uri);
        }
        fn open_mail(&mut self, uri: &str) {
            crate::host::linux::common::preview::launch::launch_allowed_uri(self.parent, uri);
        }
    }
    let mut launcher = Launcher {
        parent: window.as_ref(),
    };
    let _opened = crate::preview::pdf_links::perform_open(&mut launcher, review);
}
