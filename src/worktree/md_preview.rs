//! Markdown Preview widgets for the Files editor (GTK labels and SourceView).

use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use gtk::gdk::prelude::{DeviceExt, DisplayExt, PaintableExt, SeatExt};
use gtk::glib;
use gtk::glib::prelude::ObjectExt;
use gtk::prelude::{
    ButtonExt, Cast, CheckButtonExt, EventControllerExt, GestureSingleExt, GridExt, RootExt,
    TextViewExt, WidgetExt,
};

#[path = "md_link_review.rs"]
mod md_link_review;
pub(crate) use md_link_review::present_md_link_review_for as present_shared_link_review;
use md_link_review::{close_md_link_review, present_md_link_review, present_md_link_review_for};
use sourceview5::prelude::*;

use crate::markdown::paths::{self, MdLinkTarget};
use crate::preview::markdown::{self, MdAlign, MdBlock, MdInline};
use crate::preview::media;
use crate::preview::paint;
use crate::theme;

use super::{clear_box, editor_place_insert_start};

#[derive(Clone)]
pub(crate) struct MdPreviewNav {
    pub(crate) workdir: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) file_rel: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) md_box: gtk::Box,
    pub(crate) md_scroll: gtk::ScrolledWindow,
    pub(crate) headings: Rc<RefCell<HashMap<String, gtk::Widget>>>,
    pub(crate) heading_at: Rc<RefCell<Vec<(u32, gtk::Widget)>>>,
    pub(crate) y_cache: Rc<RefCell<Option<Vec<(u32, f64)>>>>,
    pub(crate) on_open_path: Rc<RefCell<Option<Rc<dyn Fn(&Path, Option<&str>)>>>>,
    /// Ctrl+click opens this target in the other half. Absent keeps this half.
    pub(crate) on_open_other: Rc<RefCell<Option<Rc<dyn Fn(&Path, Option<&str>)>>>>,
    /// A folder link expands that folder in Files. It does not open a buffer.
    pub(crate) on_expand_dir: Rc<RefCell<Option<Rc<dyn Fn(&Path)>>>>,
    pub(crate) pending_fragment: Rc<RefCell<Option<String>>>,
    /// Bumped when a new fill starts so an in-flight slice does not append.
    pub(crate) fill_gen: Rc<Cell<u64>>,
    /// Last painted blocks. A matching shape updates widgets in place.
    pub(crate) painted_blocks: Rc<RefCell<Vec<markdown::MdBlock>>>,
    /// Ignore preview scroll events while a full rebuild collapses the adjustment.
    pub(crate) scroll_hold: Rc<Cell<bool>>,
    /// Set by the file open before the fill. Live edits stay on Preserve.
    pub(crate) fill_scroll: Rc<Cell<super::PreviewFillScroll>>,
    /// The open link review, if a Markdown link is waiting for Copy or Open.
    /// The popover's closed handler holds only a weak pointer to this slot.
    pub(crate) link_popover: Rc<RefCell<Option<gtk::Popover>>>,
    /// Full source for this preview. Copy uses it with each label's span.
    pub(crate) source: Rc<RefCell<String>>,
    /// Files editor. A task click writes this buffer. Empty for compare and tests.
    pub(crate) source_view: gtk::glib::WeakRef<sourceview5::View>,
    /// This preview hides YAML front matter. A new file follows Preferences.
    pub(crate) yaml_hidden: Rc<Cell<bool>>,
    /// Path the fold belongs to. A different file takes the preference again.
    pub(crate) yaml_file: Rc<RefCell<Option<PathBuf>>>,
    /// False until the first fill, so an empty path still reads Preferences.
    pub(crate) yaml_tracked: Rc<Cell<bool>>,
}

pub(crate) const PREVIEW_SPACER: &str = "md-resize-spacer";

/// Drop resize spacers before a rebuild. A parked sibling is not in the box
/// the next block expects.
pub(crate) fn drop_resize_spacers(host: &gtk::Box) {
    let mut child = host.first_child();
    let mut drop_widgets = Vec::new();
    while let Some(widget) = child {
        child = widget.next_sibling();
        if widget.has_css_class(PREVIEW_SPACER) {
            drop_widgets.push(widget);
        }
    }
    for widget in drop_widgets {
        widget.unparent();
    }
}

pub(crate) fn fill_markdown_preview(host: &gtk::Box, text: &str, nav: &MdPreviewNav) {
    drop_resize_spacers(host);
    remember_yaml_fold(host, nav);
    note_yaml_file(nav);
    nav.source.replace(text.to_string());
    close_md_link_review(nav);
    let blocks = markdown::parse_markdown(text);
    let held = super::preview_fill_held(nav.fill_scroll.get(), nav.md_scroll.vadjustment().value());
    if patch_markdown_preview(host, &blocks, nav) {
        nav.scroll_hold.set(false);
        if let Some(held) = held {
            let gen = nav.fill_gen.get().wrapping_add(1);
            nav.fill_gen.set(gen);
            nav.scroll_hold.set(true);
            finish_preview_scroll(nav, held, super::SCROLL_PLACE_TRIES, gen);
        }
        return;
    }
    nav.scroll_hold.set(true);
    let gen = nav.fill_gen.get().wrapping_add(1);
    nav.fill_gen.set(gen);
    release_preview_focus(nav);
    clear_box(host);
    nav.headings.borrow_mut().clear();
    nav.heading_at.borrow_mut().clear();
    nav.y_cache.replace(None);
    let heavy = super::markdown_preview_yields(blocks.len(), md_fence_chars(&blocks));
    let seen = Rc::new(RefCell::new(HashMap::new()));
    if !heavy {
        append_md_blocks(host, nav, &blocks, &mut seen.borrow_mut());
        nav.painted_blocks.replace(blocks);
        finish_md_fragment(nav);
        restore_preview_fill_scroll(nav, held, gen);
        return;
    }
    let take = super::MD_PREVIEW_CHUNK.min(blocks.len());
    append_md_blocks(host, nav, &blocks[..take], &mut seen.borrow_mut());
    let rest = Rc::new(RefCell::new(blocks[take..].to_vec()));
    if rest.borrow().is_empty() {
        nav.painted_blocks.replace(blocks);
        finish_md_fragment(nav);
        restore_preview_fill_scroll(nav, held, gen);
        return;
    }
    let painted = blocks;
    let host = host.clone();
    let nav = nav.clone();
    glib::idle_add_local(move || {
        if nav.fill_gen.get() != gen {
            return glib::ControlFlow::Break;
        }
        let batch = {
            let mut queue = rest.borrow_mut();
            let n = super::MD_PREVIEW_CHUNK.min(queue.len());
            queue.drain(..n).collect::<Vec<_>>()
        };
        let done = rest.borrow().is_empty();
        append_md_blocks(&host, &nav, &batch, &mut seen.borrow_mut());
        if done {
            nav.painted_blocks.replace(painted.clone());
            finish_md_fragment(&nav);
            restore_preview_fill_scroll(&nav, held, gen);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
}

/// Typing that keeps the block tree updates the changed widgets only.
/// A full clear drops the scroll adjustment and flashes every code fence.
fn patch_markdown_preview(
    host: &gtk::Box,
    blocks: &[markdown::MdBlock],
    nav: &MdPreviewNav,
) -> bool {
    let prev = nav.painted_blocks.borrow().clone();
    if prev.is_empty()
        || box_child_count(host) != blocks.len()
        || !markdown::md_blocks_same_shape(&prev, blocks)
    {
        return false;
    }
    for (index, (old, new)) in prev.iter().zip(blocks).enumerate() {
        if old == new {
            continue;
        }
        let Some(child) = box_child_at(host, index) else {
            return false;
        };
        if !patch_block_widget(host, index, &child, new, nav) {
            return false;
        }
    }
    rebind_top_headings(host, blocks, nav);
    nav.painted_blocks.replace(blocks.to_vec());
    true
}

fn patch_block_widget(
    host: &gtk::Box,
    index: usize,
    child: &gtk::Widget,
    block: &markdown::MdBlock,
    nav: &MdPreviewNav,
) -> bool {
    match block {
        markdown::MdBlock::Heading { children, .. } | markdown::MdBlock::Paragraph(children)
            if !children
                .iter()
                .any(|node| matches!(node, markdown::MdInline::Image { .. })) =>
        {
            if let Some(label) = child.downcast_ref::<gtk::Label>() {
                md_set_flow_nodes(label, children);
                return true;
            }
        }
        markdown::MdBlock::Code { body, .. } => {
            if patch_code_widget(child, body) {
                return true;
            }
        }
        markdown::MdBlock::FrontMatter { body } => {
            if patch_yaml_widget(child, body, nav.yaml_hidden.get()) {
                return true;
            }
        }
        markdown::MdBlock::Rule => return true,
        _ => {}
    }
    let widget = md_block_widget(block, nav);
    replace_box_child(host, index, &widget);
    true
}

fn patch_code_widget(widget: &gtk::Widget, body: &str) -> bool {
    let body = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    let Some(view) = find_source_view(widget) else {
        return false;
    };
    let Some(scroll) = view
        .parent()
        .and_then(|parent| parent.downcast::<gtk::ScrolledWindow>().ok())
    else {
        return false;
    };
    let buffer = view.buffer();
    let current = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    if current.as_str() != body {
        buffer.set_text(body);
        md_fence_sync_height(&scroll, &view, body);
    }
    true
}

fn patch_yaml_widget(widget: &gtk::Widget, body: &str, hidden: bool) -> bool {
    let Some(view) = find_source_view(widget) else {
        return false;
    };
    let buffer = view.buffer();
    let current = buffer.text(&buffer.start_iter(), &buffer.end_iter(), false);
    if current.as_str() != body {
        buffer.set_text(body);
        md_yaml_sync_height(&view, view.width());
    }
    if let (Some(body_box), Some(button)) = (
        find_css_box(widget, "repo-md-fm-body"),
        find_yaml_toggle(widget),
    ) {
        apply_yaml_fold(&body_box, &button, hidden);
    }
    true
}

fn find_source_view(widget: &gtk::Widget) -> Option<sourceview5::View> {
    if let Some(view) = widget.downcast_ref::<sourceview5::View>() {
        return Some(view.clone());
    }
    let mut child = widget.first_child();
    while let Some(widget) = child {
        if let Some(found) = find_source_view(&widget) {
            return Some(found);
        }
        child = widget.next_sibling();
    }
    None
}

fn rebind_top_headings(host: &gtk::Box, blocks: &[markdown::MdBlock], nav: &MdPreviewNav) {
    nav.headings.borrow_mut().clear();
    nav.heading_at.borrow_mut().clear();
    nav.y_cache.replace(None);
    let mut seen = HashMap::new();
    for (index, block) in blocks.iter().enumerate() {
        let markdown::MdBlock::Heading { children, line, .. } = block else {
            continue;
        };
        let Some(widget) = box_child_at(host, index) else {
            continue;
        };
        let base = markdown::heading_slug(&markdown::inlines_plain(children));
        let slug = markdown::unique_heading_slug(&base, &mut seen);
        nav.headings.borrow_mut().insert(slug, widget.clone());
        if *line > 0 {
            nav.heading_at.borrow_mut().push((*line, widget));
        }
    }
}

fn restore_preview_fill_scroll(nav: &MdPreviewNav, held: Option<f64>, gen: u64) {
    let Some(held) = held else {
        nav.scroll_hold.set(false);
        return;
    };
    finish_preview_scroll(nav, held, super::SCROLL_PLACE_TRIES, gen);
}

fn finish_preview_scroll(nav: &MdPreviewNav, held: f64, tries: u8, gen: u64) {
    let nav = nav.clone();
    glib::idle_add_local_once(move || finish_preview_scroll_now(&nav, held, tries, gen));
}

fn finish_preview_scroll_now(nav: &MdPreviewNav, held: f64, tries: u8, gen: u64) {
    if nav.fill_gen.get() != gen || !nav.scroll_hold.get() {
        return;
    }
    let adj = nav.md_scroll.vadjustment();
    let laid_out = adj.upper() > adj.page_size() + 1.0;
    if !laid_out && tries > 0 {
        finish_preview_scroll(nav, held, tries - 1, gen);
        return;
    }
    let max = (adj.upper() - adj.page_size()).max(0.0);
    adj.set_value(held.min(max));
    nav.scroll_hold.set(false);
}

fn box_child_count(host: &gtk::Box) -> usize {
    let mut count = 0;
    let mut child = host.first_child();
    while let Some(widget) = child {
        count += 1;
        child = widget.next_sibling();
    }
    count
}

fn box_child_at(host: &gtk::Box, index: usize) -> Option<gtk::Widget> {
    let mut child = host.first_child();
    let mut at = 0;
    while let Some(widget) = child {
        if at == index {
            return Some(widget);
        }
        at += 1;
        child = widget.next_sibling();
    }
    None
}

fn release_preview_focus(nav: &MdPreviewNav) {
    release_focus_inside(nav.md_scroll.upcast_ref(), &nav.md_scroll);
}

fn release_focus_inside(container: &gtk::Widget, next: &impl gtk::prelude::WidgetExt) {
    let Some(root) = container.root() else {
        return;
    };
    let Some(focus) = root.focus() else {
        return;
    };
    if focus != *container && !container.is_ancestor(&focus) {
        return;
    }
    next.set_focusable(true);
    if next.grab_focus() {
        return;
    }
    focus.set_focusable(false);
}

fn replace_box_child(host: &gtk::Box, index: usize, widget: &gtk::Widget) {
    let Some(old) = box_child_at(host, index) else {
        host.append(widget);
        return;
    };
    release_focus_inside(&old, host);
    let prev = old.prev_sibling();
    host.remove(&old);
    if let Some(prev) = prev.filter(|prev| prev.parent().as_ref() == Some(host.upcast_ref())) {
        widget.insert_after(host, Some(&prev));
    } else if let Some(first) = host.first_child() {
        widget.insert_before(host, Some(&first));
    } else {
        host.append(widget);
    }
}

fn append_md_blocks(
    host: &gtk::Box,
    nav: &MdPreviewNav,
    blocks: &[MdBlock],
    seen: &mut HashMap<String, u32>,
) {
    for block in blocks {
        let widget = md_block_widget(block, nav);
        if let MdBlock::Heading { children, line, .. } = block {
            let base = markdown::heading_slug(&markdown::inlines_plain(children));
            let slug = markdown::unique_heading_slug(&base, seen);
            nav.headings.borrow_mut().insert(slug, widget.clone());
            if *line > 0 {
                nav.heading_at.borrow_mut().push((*line, widget.clone()));
            }
        }
        host.append(&widget);
    }
}

fn md_fence_chars(blocks: &[MdBlock]) -> usize {
    fn walk(blocks: &[MdBlock], total: &mut usize) {
        for block in blocks {
            match block {
                MdBlock::Code { body, .. } | MdBlock::FrontMatter { body } => {
                    *total = total.saturating_add(body.len());
                }
                MdBlock::Quote(inner) | MdBlock::Alert { body: inner, .. } => walk(inner, total),
                MdBlock::List { items, .. } => {
                    for item in items {
                        walk(&item.blocks, total);
                    }
                }
                MdBlock::FootnoteDef { children, .. } => walk(children, total),
                MdBlock::Heading { .. }
                | MdBlock::Paragraph(_)
                | MdBlock::Table { .. }
                | MdBlock::Rule => {}
            }
        }
    }
    let mut total = 0;
    walk(blocks, &mut total);
    total
}

/// Raw Markdown for the label that has a selection, using that block's source span.
#[must_use]
pub(crate) fn preview_selected_source(nav: &MdPreviewNav) -> Option<String> {
    let source = nav.source.borrow().clone();
    let label = find_selected_label(nav.md_box.upcast_ref())?;
    let (start, end) = label_source_span(&label)?;
    source.get(start..end).map(str::to_string)
}

fn find_selected_label(widget: &gtk::Widget) -> Option<gtk::Label> {
    if let Ok(label) = widget.clone().downcast::<gtk::Label>() {
        if let Some((start, end)) = label.selection_bounds() {
            if start != end {
                return Some(label);
            }
        }
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        if let Some(found) = find_selected_label(&next) {
            return Some(found);
        }
        child = next.next_sibling();
    }
    None
}

fn label_source_span(label: &gtk::Label) -> Option<(usize, usize)> {
    let ptr = unsafe { label.data::<(usize, usize)>("gm-md-src") }?;
    Some(*unsafe { ptr.as_ref() })
}

fn finish_md_fragment(nav: &MdPreviewNav) {
    let pending = nav.pending_fragment.borrow().clone();
    if let Some(slug) = pending {
        if md_jump_fragment(nav, &slug) {
            nav.pending_fragment.replace(None);
        } else {
            let nav = nav.clone();
            glib::idle_add_local_once(move || {
                let slug = nav.pending_fragment.borrow_mut().take();
                if let Some(slug) = slug {
                    let _ = md_jump_fragment(&nav, &slug);
                }
            });
        }
    }
}

fn md_block_widget(block: &MdBlock, nav: &MdPreviewNav) -> gtk::Widget {
    match block {
        MdBlock::Heading {
            level, children, ..
        } => {
            let widget = md_inlines_widget(children, nav, markdown::take_markdown_copy_span());
            widget.add_css_class(md_heading_class(*level));
            widget
        }
        MdBlock::Paragraph(children) => {
            let widget = md_inlines_widget(children, nav, markdown::take_markdown_copy_span());
            widget.add_css_class("repo-md-p");
            widget
        }
        MdBlock::Quote(inner) => {
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
            box_.add_css_class("repo-md-quote");
            for child in inner {
                box_.append(&md_block_widget(child, nav));
            }
            box_.upcast()
        }
        MdBlock::Alert { kind, body } => md_alert_widget(*kind, body, nav),
        MdBlock::List { ordered, items } => {
            let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
            box_.add_css_class("repo-md-list");
            for (i, item) in items.iter().enumerate() {
                let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
                row.add_css_class("repo-md-li");
                let mark = md_list_mark(*ordered, i, item, nav);
                let col = gtk::Box::new(gtk::Orientation::Vertical, 0);
                col.set_hexpand(true);
                for child in &item.blocks {
                    col.append(&md_block_widget(child, nav));
                }
                row.append(&mark);
                row.append(&col);
                box_.append(&row);
            }
            box_.upcast()
        }
        MdBlock::Code { language, body } => md_fence_view(language.as_deref(), body),
        MdBlock::Table {
            alignments,
            header,
            rows,
        } => md_table_widget(alignments, header, rows, nav),
        MdBlock::Rule => {
            let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
            sep.add_css_class("repo-md-hr");
            sep.upcast()
        }
        MdBlock::FrontMatter { body } => md_front_matter_view(body, nav),
        MdBlock::FootnoteDef { label, children } => md_footnote_widget(label, children, nav),
    }
}

fn md_list_mark(
    ordered: bool,
    index: usize,
    item: &markdown::MdListItem,
    nav: &MdPreviewNav,
) -> gtk::Widget {
    if item.checked.is_some() {
        return md_task_mark(item.checked == Some(true), item.marker_at, nav);
    }
    let mark = if ordered {
        format!("{}.", index + 1)
    } else {
        "•".to_string()
    };
    gtk::Label::builder()
        .label(&mark)
        .xalign(0.0)
        .valign(gtk::Align::Start)
        .css_classes(["repo-md-list-mark"])
        .build()
        .upcast()
}

/// `- [ ]` or `- [x]`. A click flips that marker in the source buffer.
fn md_task_mark(checked: bool, at: Option<usize>, nav: &MdPreviewNav) -> gtk::Widget {
    let check = gtk::CheckButton::new();
    check.set_active(checked);
    let source = nav.source_view.clone();
    let can_edit = at.is_some() && source.upgrade().is_some_and(|view| view.is_editable());
    check.set_can_target(can_edit);
    check.set_can_focus(false);
    check.set_focus_on_click(false);
    check.set_halign(gtk::Align::Start);
    check.set_valign(gtk::Align::Start);
    check.add_css_class("repo-md-task");
    if let Some(at) = at.filter(|_| can_edit) {
        let guard = Rc::new(Cell::new(false));
        check.connect_toggled(move |check| {
            if guard.get() {
                return;
            }
            let applied = source
                .upgrade()
                .is_some_and(|view| apply_task_toggle(&view, at));
            if !applied {
                guard.set(true);
                check.set_active(!check.is_active());
                guard.set(false);
            }
        });
    }
    check.upcast()
}

/// One undo step. The buffer change does not run a Git hook.
fn apply_task_toggle(view: &sourceview5::View, at: usize) -> bool {
    if !view.is_editable() {
        return false;
    }
    let buf = view.buffer();
    let full = buf
        .text(&buf.start_iter(), &buf.end_iter(), true)
        .to_string();
    let edit = crate::markdown::tasks::toggle_task(&full, at);
    if !edit.changed {
        return false;
    }
    super::edit_source_span(view, &full, edit.start, edit.end, &edit.insert, edit.caret);
    true
}

fn md_alert_widget(kind: markdown::MdAlert, body: &[MdBlock], nav: &MdPreviewNav) -> gtk::Widget {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.add_css_class("repo-md-alert");
    box_.add_css_class(md_alert_class(kind));
    let title = gtk::Label::builder()
        .label(kind.title())
        .xalign(0.0)
        .css_classes(["repo-md-alert-title"])
        .build();
    box_.append(&title);
    for child in body {
        box_.append(&md_block_widget(child, nav));
    }
    box_.upcast()
}

fn md_alert_class(kind: markdown::MdAlert) -> &'static str {
    match kind {
        markdown::MdAlert::Note => "repo-md-alert-note",
        markdown::MdAlert::Tip => "repo-md-alert-tip",
        markdown::MdAlert::Important => "repo-md-alert-important",
        markdown::MdAlert::Warning => "repo-md-alert-warning",
        markdown::MdAlert::Caution => "repo-md-alert-caution",
    }
}

fn md_footnote_widget(label: &str, children: &[MdBlock], nav: &MdPreviewNav) -> gtk::Widget {
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.add_css_class("repo-md-footnote");
    let title = gtk::Label::builder()
        .label(label)
        .xalign(0.0)
        .css_classes(["repo-md-footnote-label"])
        .build();
    box_.append(&title);
    for child in children {
        box_.append(&md_block_widget(child, nav));
    }
    box_.upcast()
}

fn md_front_matter_hr() -> gtk::Separator {
    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("repo-md-fm-hr");
    sep
}

fn md_front_matter_view(body: &str, nav: &MdPreviewNav) -> gtk::Widget {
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
    let toggle = gtk::Button::builder()
        .has_frame(false)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "caption", "dim-label", "repo-md-fm-toggle"])
        .build();
    toggle.set_widget_name(YAML_TOGGLE_NAME);
    let folded = body_box.clone();
    let flag = nav.yaml_hidden.clone();
    toggle.connect_clicked(move |button| {
        let hide = folded.is_visible();
        flag.set(hide);
        apply_yaml_fold(&folded, button, hide);
    });
    apply_yaml_fold(&body_box, &toggle, nav.yaml_hidden.get());
    host.append(&toggle);
    host.append(&body_box);
    host.upcast()
}

/// Hide or show the rules and YAML. The source block is not edited.
fn apply_yaml_fold(body: &gtk::Box, button: &gtk::Button, hidden: bool) {
    body.set_visible(!hidden);
    if !hidden {
        // A probe resize can lock the wrapped height. Opening the fold drops
        // that request so the text is measured at the width it is shown at.
        release_yaml_height(body);
    }
    if hidden {
        button.set_label("YAML");
        button.set_tooltip_text(Some("Show YAML front matter"));
        button.update_property(&[gtk::accessible::Property::Label("Show YAML front matter")]);
    } else {
        button.set_label("Hide");
        button.set_tooltip_text(Some("Hide YAML front matter"));
        button.update_property(&[gtk::accessible::Property::Label("Hide YAML front matter")]);
    }
}

const YAML_TOGGLE_NAME: &str = "md-yaml-toggle";

/// Drop a height recorded while the block was hidden or the column was narrow.
fn release_yaml_height(body: &gtk::Box) {
    let Some(view) = find_source_view(body.upcast_ref()) else {
        return;
    };
    view.set_height_request(-1);
    unsafe { view.set_data(YAML_WIDTH_KEY, 0i32) };
}

fn remember_yaml_fold(host: &gtk::Box, nav: &MdPreviewNav) {
    let file = nav.file_rel.borrow().clone();
    let same = {
        let tracked = nav.yaml_file.borrow();
        nav.yaml_tracked.get() && tracked.as_ref() == file.as_ref()
    };
    if !same {
        return;
    }
    let Some(body) = find_css_box(host.upcast_ref(), "repo-md-fm-body") else {
        return;
    };
    nav.yaml_hidden.set(!body.is_visible());
}

fn note_yaml_file(nav: &MdPreviewNav) {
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
    buf.set_language(md_source_language("yaml").as_ref());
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
    view.set_height_request(md_fence_min_content_height(&view, body));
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

fn md_yaml_sync_height(view: &sourceview5::View, width: i32) {
    // A Maximize frame is only a few pixels wide. Recording that height
    // makes the closing rule sit far below the YAML after Tools returns.
    if width < crate::pane::FILE_HEADER_MARGIN_X {
        return;
    }
    let seen = unsafe { view.data::<i32>(YAML_WIDTH_KEY) }.map(|ptr| unsafe { *ptr.as_ref() });
    if seen == Some(width) {
        return;
    }
    // Remember this width before clearing the request, so the resize that
    // clear queues does not measure again.
    unsafe { view.set_data(YAML_WIDTH_KEY, width) };
    let previous = view.height_request();
    view.set_height_request(-1);
    let measured = view.measure(gtk::Orientation::Vertical, width).1;
    let text_h = md_yaml_text_height(view, width);
    // `measure` reports the current wrap, not `width`. A just-shown view
    // can still be wrapped at a few pixels. Locking that leaves a gap
    // above the closing rule.
    let room = text_h.saturating_add(text_h / 2).saturating_add(16);
    if text_h > 0 && measured > room {
        return;
    }
    let next = if measured > 0 { measured } else { previous };
    if next > 0 {
        view.set_height_request(next);
    }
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

fn md_fence_view(language: Option<&str>, body: &str) -> gtk::Widget {
    let body = body
        .strip_suffix("\r\n")
        .or_else(|| body.strip_suffix('\n'))
        .unwrap_or(body);
    let buf = sourceview5::Buffer::builder()
        .enable_undo(false)
        .highlight_syntax(true)
        .build();
    if !super::fence_highlights(body.len()) {
        buf.set_highlight_syntax(false);
    }
    let view = sourceview5::View::builder()
        .buffer(&buf)
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .show_line_numbers(false)
        .wrap_mode(gtk::WrapMode::None)
        .focusable(false)
        .hexpand(true)
        .vexpand(true)
        .css_classes(["repo-md-code", "repo-md-code-view"])
        .build();
    view.set_pixels_above_lines(0);
    view.set_pixels_below_lines(0);
    view.set_pixels_inside_wrap(0);
    theme::bind_sourceview_scheme(&buf);
    if let Some(info) = language {
        buf.set_language(md_source_language(info).as_ref());
    }
    let host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    host.add_css_class("repo-md-fence");
    host.set_hexpand(true);
    host.set_vexpand(false);
    host.set_valign(gtk::Align::Start);
    host.append(&md_fence_header(language, body));
    let min_h = md_fence_min_content_height(&view, body);
    view.set_height_request(min_h);
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_height(true)
        .min_content_height(min_h)
        .overlay_scrolling(true)
        .hexpand(true)
        .vexpand(false)
        .child(&view)
        .build();
    scroll.set_overflow(gtk::Overflow::Hidden);
    md_bind_fence_group_paper(&buf, &view);
    host.append(&scroll);
    buf.set_text(body);
    editor_place_insert_start(&buf);
    let body_owned = body.to_string();
    view.connect_map(glib::clone!(
        #[weak]
        scroll,
        #[weak]
        view,
        #[strong]
        body_owned,
        move |_| {
            md_fence_sync_height(&scroll, &view, &body_owned);
            view.queue_draw();
        }
    ));
    host.upcast()
}

pub(crate) fn md_fence_line_count(body: &str) -> i32 {
    if body.is_empty() {
        1
    } else {
        i32::try_from(body.lines().count().max(1)).unwrap_or(1)
    }
}

fn md_fence_min_content_height(view: &sourceview5::View, body: &str) -> i32 {
    let lines = md_fence_line_count(body);
    let ctx = view.pango_context();
    let metrics = ctx.metrics(ctx.font_description().as_ref(), None);
    let px = f64::from(metrics.ascent() + metrics.descent()) / f64::from(gtk::pango::SCALE);
    let line = px.ceil() as i32;
    let line = if line < 1 { 18 } else { line };
    lines.saturating_mul(line)
}

fn md_fence_sync_height(scroll: &gtk::ScrolledWindow, view: &sourceview5::View, body: &str) {
    let measured = view.measure(gtk::Orientation::Vertical, -1).1;
    let min = md_fence_min_content_height(view, body);
    let height = measured.max(min);
    view.set_height_request(height);
    scroll.set_min_content_height(height);
    scroll.queue_resize();
}

fn md_fence_header(language: Option<&str>, body: &str) -> gtk::Widget {
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    bar.add_css_class("repo-md-code-bar");
    bar.set_hexpand(true);
    if let Some(info) = language {
        if !info.is_empty() {
            let lang = gtk::Label::builder()
                .label(info)
                .xalign(0.0)
                .hexpand(true)
                .ellipsize(gtk::pango::EllipsizeMode::End)
                .css_classes(["repo-md-code-lang"])
                .build();
            bar.append(&lang);
        }
    }
    if bar.first_child().is_none() {
        let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        spacer.set_hexpand(true);
        bar.append(&spacer);
    }
    bar.append(&md_fence_copy_button(body));
    bar.upcast()
}

fn md_fence_copy_button(body: &str) -> gtk::Button {
    let payload = Rc::new(body.to_string());
    let icon = gtk::Image::from_icon_name("edit-copy-symbolic");
    icon.set_pixel_size(14);
    let copied = gtk::Label::builder()
        .label("Copied")
        .css_classes(["repo-md-copied-label"])
        .build();
    let stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(200)
        .build();
    stack.add_named(&icon, Some("copy"));
    stack.add_named(&copied, Some("copied"));
    stack.set_visible_child_name("copy");
    let btn = gtk::Button::builder()
        .child(&stack)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .halign(gtk::Align::End)
        .tooltip_text("Copy")
        .css_classes(["flat", "repo-md-copy"])
        .build();
    btn.update_property(&[gtk::accessible::Property::Label("Copy")]);
    let pending = Rc::new(RefCell::new(None::<glib::SourceId>));
    btn.connect_clicked(glib::clone!(
        #[strong]
        payload,
        #[strong]
        pending,
        #[weak]
        stack,
        #[weak]
        btn,
        move |_| {
            md_copy_fence_text(&payload);
            stack.set_visible_child_name("copied");
            btn.add_css_class("copied");
            btn.set_tooltip_text(Some("Copied"));
            btn.update_property(&[gtk::accessible::Property::Label("Copied")]);
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
            let pending_clear = pending.clone();
            let id = glib::timeout_add_local_once(
                Duration::from_millis(1600),
                glib::clone!(
                    #[weak]
                    stack,
                    #[weak]
                    btn,
                    move || {
                        pending_clear.replace(None);
                        stack.set_visible_child_name("copy");
                        btn.remove_css_class("copied");
                        btn.set_tooltip_text(Some("Copy"));
                        btn.update_property(&[gtk::accessible::Property::Label("Copy")]);
                    }
                ),
            );
            pending.replace(Some(id));
        }
    ));
    btn.connect_destroy(glib::clone!(
        #[strong]
        pending,
        move |_| {
            if let Some(id) = pending.borrow_mut().take() {
                id.remove();
            }
        }
    ));
    btn
}

fn md_copy_fence_text(text: &str) {
    if let Some(display) = gtk::gdk::Display::default() {
        display.clipboard().set_text(text);
    }
}

pub(crate) fn md_fence_lang_key(info: &str) -> Option<String> {
    let key = info.trim();
    if key.is_empty() {
        None
    } else {
        Some(key.to_ascii_lowercase())
    }
}

pub(crate) fn md_fence_lang_alias(key: &str) -> Option<&'static str> {
    match key {
        "bash" | "shell" | "zsh" | "ksh" => Some("sh"),
        _ => None,
    }
}

pub(crate) fn md_fence_lang_matches(key: &str, id: &str, name: &str, globs: &[&str]) -> bool {
    if id.eq_ignore_ascii_case(key) || name.eq_ignore_ascii_case(key) {
        return true;
    }
    let star = format!("*.{key}");
    globs.iter().any(|glob| {
        glob.split(';')
            .any(|part| part.trim().eq_ignore_ascii_case(&star))
    })
}

fn md_source_language(info: &str) -> Option<sourceview5::Language> {
    let key = md_fence_lang_key(info)?;
    let mgr = sourceview5::LanguageManager::default();
    let alias = md_fence_lang_alias(&key);
    for candidate in std::iter::once(key.as_str()).chain(alias) {
        if let Some(lang) = mgr.language(candidate) {
            return Some(lang);
        }
        if let Some(lang) = mgr.guess_language(Some(Path::new(&format!("file.{candidate}"))), None)
        {
            return Some(lang);
        }
    }
    for id in mgr.language_ids() {
        let Some(lang) = mgr.language(&id) else {
            continue;
        };
        let globs: Vec<String> = lang.globs().iter().map(ToString::to_string).collect();
        let glob_refs: Vec<&str> = globs.iter().map(String::as_str).collect();
        if md_fence_lang_matches(&key, id.as_str(), lang.name().as_str(), &glob_refs) {
            return Some(lang);
        }
        if let Some(alias) = alias {
            if md_fence_lang_matches(alias, id.as_str(), lang.name().as_str(), &glob_refs) {
                return Some(lang);
            }
        }
    }
    None
}

fn md_bind_fence_group_paper(buffer: &sourceview5::Buffer, view: &sourceview5::View) {
    let provider = gtk::CssProvider::new();
    md_load_fence_group_paper(&provider, buffer);
    #[allow(deprecated)]
    {
        use gtk::prelude::StyleContextExt;
        view.style_context()
            .add_provider(&provider, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
    }
    buffer.connect_style_scheme_notify(glib::clone!(
        #[weak]
        provider,
        move |buffer| md_load_fence_group_paper(&provider, buffer)
    ));
}

fn md_load_fence_group_paper(provider: &gtk::CssProvider, buffer: &sourceview5::Buffer) {
    let css = match md_fence_scheme_paper(buffer) {
        Some(color) => format!("textview.repo-md-code {{ background-color: {color}; }}"),
        None => String::new(),
    };
    provider.load_from_string(&css);
}

fn md_fence_scheme_paper(buffer: &sourceview5::Buffer) -> Option<String> {
    let scheme = buffer.style_scheme()?;
    let style = scheme.style("text")?;
    if !style.is_background_set() {
        return None;
    }
    md_css_color_token(style.background()?.as_str())
}

pub(crate) fn md_css_color_token(raw: &str) -> Option<String> {
    let token = raw.trim();
    let digits = token.strip_prefix('#')?;
    if matches!(digits.len(), 3 | 4 | 6 | 8) && digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        Some(token.to_ascii_lowercase())
    } else {
        None
    }
}

fn md_table_column_count(
    alignments: &[MdAlign],
    header: &[Vec<MdInline>],
    rows: &[Vec<Vec<MdInline>>],
) -> usize {
    alignments
        .len()
        .max(header.len())
        .max(rows.iter().map(Vec::len).max().unwrap_or(0))
}

fn md_table_widget(
    alignments: &[MdAlign],
    header: &[Vec<MdInline>],
    rows: &[Vec<Vec<MdInline>>],
    nav: &MdPreviewNav,
) -> gtk::Widget {
    let n_cols = md_table_column_count(alignments, header, rows);
    let last_row_is_header = rows.is_empty();
    let grid = gtk::Grid::builder()
        .column_spacing(0)
        .row_spacing(0)
        .column_homogeneous(false)
        .row_homogeneous(false)
        .hexpand(true)
        .vexpand(false)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Start)
        .css_classes(["repo-md-table"])
        .build();
    for col in 0..n_cols {
        let align = alignments.get(col).copied().unwrap_or(MdAlign::None);
        let children = header.get(col).map(Vec::as_slice).unwrap_or(&[]);
        grid.attach(
            &md_table_cell(
                children,
                align,
                true,
                col + 1 == n_cols,
                last_row_is_header,
                nav,
            ),
            col as i32,
            0,
            1,
            1,
        );
    }
    for (row_i, row) in rows.iter().enumerate() {
        let last_row = row_i + 1 == rows.len();
        for col in 0..n_cols {
            let align = alignments.get(col).copied().unwrap_or(MdAlign::None);
            let children = row.get(col).map(Vec::as_slice).unwrap_or(&[]);
            grid.attach(
                &md_table_cell(children, align, false, col + 1 == n_cols, last_row, nav),
                col as i32,
                (row_i + 1) as i32,
                1,
                1,
            );
        }
    }
    grid.upcast()
}

fn md_table_cell(
    children: &[MdInline],
    align: MdAlign,
    header: bool,
    last_col: bool,
    last_row: bool,
    nav: &MdPreviewNav,
) -> gtk::Widget {
    let cell = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    cell.add_css_class(if header { "repo-md-th" } else { "repo-md-td" });
    if last_col {
        cell.add_css_class("repo-md-cell-end");
    }
    if last_row {
        cell.add_css_class("repo-md-row-end");
    }
    cell.set_hexpand(true);
    cell.set_vexpand(false);
    cell.set_halign(gtk::Align::Fill);
    let inner = md_inlines_widget(children, nav, None);
    inner.set_hexpand(true);
    if let Some(label) = inner.downcast_ref::<gtk::Label>() {
        label.set_halign(gtk::Align::Fill);
        label.set_natural_wrap_mode(gtk::NaturalWrapMode::None);
        label.set_xalign(md_align_xalign(align));
    } else {
        md_table_apply_align(&inner, align);
    }
    cell.append(&inner);
    cell.upcast()
}

fn md_align_xalign(align: MdAlign) -> f32 {
    match align {
        MdAlign::None | MdAlign::Left => 0.0,
        MdAlign::Center => 0.5,
        MdAlign::Right => 1.0,
    }
}

fn md_table_apply_align(widget: &gtk::Widget, align: MdAlign) {
    let xalign = md_align_xalign(align);
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        label.set_xalign(xalign);
        return;
    }
    let halign = match align {
        MdAlign::None | MdAlign::Left => gtk::Align::Start,
        MdAlign::Center => gtk::Align::Center,
        MdAlign::Right => gtk::Align::End,
    };
    widget.set_halign(halign);
}

fn md_heading_class(level: u8) -> &'static str {
    match level {
        1 => "repo-md-h1",
        2 => "repo-md-h2",
        3 => "repo-md-h3",
        4 => "repo-md-h4",
        5 => "repo-md-h5",
        _ => "repo-md-h6",
    }
}

fn md_inlines_widget(
    nodes: &[MdInline],
    nav: &MdPreviewNav,
    span: Option<(usize, usize)>,
) -> gtk::Widget {
    if !nodes.iter().any(|n| matches!(n, MdInline::Image { .. })) {
        return md_flow_label(nodes, nav, span).upcast();
    }
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 6);
    let mut run: Vec<MdInline> = Vec::new();
    for node in nodes {
        match node {
            MdInline::Image { src, alt } => {
                if !run.is_empty() {
                    box_.append(&md_flow_label(&run, nav, span));
                    run.clear();
                }
                if paths::remote_md_image(src) {
                    box_.append(&md_remote_image_placeholder(alt));
                    continue;
                }
                let workdir = nav.workdir.borrow().clone();
                let file_rel = nav.file_rel.borrow().clone();
                if let (Some(workdir), Some(file_rel)) = (workdir, file_rel) {
                    if let Some(picture) = md_image_picture(&workdir, &file_rel, src) {
                        box_.append(&picture);
                        continue;
                    }
                }
                if !alt.is_empty() {
                    box_.append(&md_text_label(&glib::markup_escape_text(alt)));
                }
            }
            other => run.push(other.clone()),
        }
    }
    if !run.is_empty() {
        box_.append(&md_flow_label(&run, nav, span));
    }
    box_.upcast()
}

/// `-1` leaves GTK height_request unset (not native texture pixels).
pub(crate) fn md_image_height_request(_intrinsic_h: i32) -> i32 {
    -1
}

fn md_image_picture(workdir: &Path, file_rel: &Path, src: &str) -> Option<gtk::Picture> {
    let rel = md_jailed_image_path(workdir, file_rel, src)?;
    let loaded = crate::workdir::load_capped_bytes(workdir, &rel, media::IMAGE_BYTES_MAX);
    let bytes = match loaded {
        Ok(Some(bytes)) => bytes,
        Ok(None) | Err(_) => return None,
    };
    if md_image_bytes_denied(&rel, &bytes) {
        return None;
    }
    let kind = media::preview_kind(&rel, Some(&bytes))?;
    let texture = match kind {
        media::PreviewKind::Raster | media::PreviewKind::Svg => {
            paint::texture_from_media_bytes(kind, &bytes)?
        }
        media::PreviewKind::Pdf => return None,
    };
    let picture = gtk::Picture::for_paintable(&texture);
    picture.set_can_shrink(true);
    picture.set_content_fit(gtk::ContentFit::ScaleDown);
    picture.set_halign(gtk::Align::Start);
    picture.set_hexpand(true);
    picture.set_vexpand(false);
    picture.add_css_class("repo-md-img");
    let height = md_image_height_request(texture.intrinsic_height());
    if height >= 0 {
        picture.set_height_request(height);
    }
    Some(picture)
}

fn md_jailed_image_path(workdir: &Path, file_rel: &Path, src: &str) -> Option<PathBuf> {
    let abs = paths::resolve_md_image(workdir, file_rel, src)?;
    let root = crate::workdir::jail_abs(workdir, Path::new("")).ok()?;
    let rel = abs.strip_prefix(&root).ok()?;
    // The jail is safety::jail_preview_src, re-exported here.
    media::jail_preview_src(workdir, rel.to_str()?).ok()?;
    Some(rel.to_path_buf())
}

/// Remote images stay unloaded. The button is only a placeholder.
fn md_remote_image_placeholder(alt: &str) -> gtk::Button {
    let label = if alt.is_empty() {
        String::from("Remote image")
    } else {
        format!("Remote image: {alt}")
    };
    let button = gtk::Button::with_label(&label);
    button.add_css_class("repo-md-remote");
    button.set_halign(gtk::Align::Start);
    button.connect_clicked(|_| md_remote_image_stays_unloaded());
    button
}

fn md_remote_image_stays_unloaded() {}

fn md_image_bytes_denied(path: &Path, bytes: &[u8]) -> bool {
    let Some(kind) = media::preview_kind(path, Some(bytes)) else {
        return true;
    };
    let byte_len = u64::try_from(bytes.len()).unwrap_or(u64::MAX);
    if media::media_load_kind(kind, byte_len).is_err() {
        return true;
    }
    match kind {
        media::PreviewKind::Pdf => true,
        media::PreviewKind::Svg => std::str::from_utf8(bytes)
            .map(media::svg_risk_denied)
            .unwrap_or(true),
        media::PreviewKind::Raster => paint::raster_header(bytes) != paint::RasterHeader::Ready,
    }
}

pub(crate) struct MdCodeColors {
    pub(crate) bg: String,
    pub(crate) fg: String,
}

pub(crate) fn md_code_chip_mix(_paper: gtk::gdk::RGBA) -> f32 {
    0.07
}

pub(crate) fn md_adwaita_code_fg(dark: bool) -> gtk::gdk::RGBA {
    // Adwaita orange_5 / Adwaita-dark orange_2 (def:statement).
    let hex = if dark { "#ffa348" } else { "#c64600" };
    gtk::gdk::RGBA::parse(hex).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.78, 0.27, 0.0, 1.0))
}

pub(crate) fn md_paper_matches_scheme(paper: gtk::gdk::RGBA, dark: bool) -> bool {
    let luma = 0.2126 * paper.red() + 0.7152 * paper.green() + 0.0722 * paper.blue();
    (luma < 0.5) == dark
}

pub(crate) fn md_adwaita_paper_ink(dark: bool) -> (gtk::gdk::RGBA, gtk::gdk::RGBA) {
    if dark {
        (
            gtk::gdk::RGBA::parse("#1d1d20")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0)),
            gtk::gdk::RGBA::parse("#ffffff")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)),
        )
    } else {
        (
            gtk::gdk::RGBA::parse("#ffffff")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(1.0, 1.0, 1.0, 1.0)),
            gtk::gdk::RGBA::parse("#1d1d20")
                .unwrap_or_else(|_| gtk::gdk::RGBA::new(0.114, 0.114, 0.125, 1.0)),
        )
    }
}

fn md_rel_luma(c: gtk::gdk::RGBA) -> f32 {
    fn lin(channel: f32) -> f32 {
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    }
    0.2126 * lin(c.red()) + 0.7152 * lin(c.green()) + 0.0722 * lin(c.blue())
}

fn md_contrast_ratio(a: gtk::gdk::RGBA, b: gtk::gdk::RGBA) -> f32 {
    let l1 = md_rel_luma(a);
    let l2 = md_rel_luma(b);
    let (hi, lo) = if l1 > l2 { (l1, l2) } else { (l2, l1) };
    (hi + 0.05) / (lo + 0.05)
}

fn md_scheme_style_fg(scheme: &sourceview5::StyleScheme, style_id: &str) -> Option<gtk::gdk::RGBA> {
    let style = scheme.style(style_id)?;
    if !style.is_foreground_set() {
        return None;
    }
    gtk::gdk::RGBA::parse(style.foreground()?.as_str()).ok()
}

fn md_scheme_code_span_fg(
    paper: gtk::gdk::RGBA,
    body: gtk::gdk::RGBA,
    dark: bool,
) -> Option<gtk::gdk::RGBA> {
    let scheme =
        sourceview5::StyleSchemeManager::default().scheme(theme::sourceview_scheme_id(dark))?;
    // Light: preprocessor/statement/list-marker are orange_5. Dark: statement is orange_2.
    let styles: &[&str] = if dark {
        &["def:statement", "def:preprocessor", "def:list-marker"]
    } else {
        &["def:preprocessor", "def:statement", "def:list-marker"]
    };
    for style_id in styles {
        let Some(color) = md_scheme_style_fg(&scheme, style_id) else {
            continue;
        };
        if md_contrast_ratio(color, paper) < 3.0 {
            continue;
        }
        if md_contrast_ratio(color, body) < 1.35 {
            continue;
        }
        return Some(color);
    }
    None
}

fn md_code_span_fg(paper: gtk::gdk::RGBA, body: gtk::gdk::RGBA) -> gtk::gdk::RGBA {
    let dark = adw::StyleManager::default().is_dark();
    md_scheme_code_span_fg(paper, body, dark).unwrap_or_else(|| md_adwaita_code_fg(dark))
}

#[allow(deprecated)]
fn md_code_colors(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> Option<MdCodeColors> {
    let dark = adw::StyleManager::default().is_dark();
    let ctx = widget.style_context();
    let paper = ctx
        .lookup_color("view_bg_color")
        .or_else(|| ctx.lookup_color("theme_bg_color"));
    let ink = ctx.lookup_color("theme_fg_color");
    let (paper, ink) = match (paper, ink) {
        (Some(paper), Some(ink)) if md_paper_matches_scheme(paper, dark) => (paper, ink),
        _ => md_adwaita_paper_ink(dark),
    };
    Some(MdCodeColors {
        bg: rgba_to_pango(mix_rgba(paper, ink, md_code_chip_mix(paper))),
        fg: rgba_to_pango(md_code_span_fg(paper, ink)),
    })
}

fn md_dim_mix(dark: bool) -> f32 {
    if dark {
        0.55
    } else {
        0.44
    }
}

#[allow(deprecated)]
fn md_dim_pango(widget: &impl gtk::prelude::IsA<gtk::Widget>) -> Option<String> {
    let dark = adw::StyleManager::default().is_dark();
    let ctx = widget.style_context();
    let paper = ctx
        .lookup_color("view_bg_color")
        .or_else(|| ctx.lookup_color("theme_bg_color"));
    let ink = ctx.lookup_color("theme_fg_color");
    let (paper, ink) = match (paper, ink) {
        (Some(paper), Some(ink)) if md_paper_matches_scheme(paper, dark) => (paper, ink),
        _ => md_adwaita_paper_ink(dark),
    };
    let solid = gtk::gdk::RGBA::new(ink.red(), ink.green(), ink.blue(), 1.0);
    Some(rgba_to_pango(mix_rgba(paper, solid, md_dim_mix(dark))))
}

fn mix_rgba(a: gtk::gdk::RGBA, b: gtk::gdk::RGBA, t: f32) -> gtk::gdk::RGBA {
    gtk::gdk::RGBA::new(
        a.red() + (b.red() - a.red()) * t,
        a.green() + (b.green() - a.green()) * t,
        a.blue() + (b.blue() - a.blue()) * t,
        1.0,
    )
}

fn rgba_to_pango(color: gtk::gdk::RGBA) -> String {
    format!(
        "#{r:02x}{g:02x}{b:02x}",
        r = (color.red().clamp(0.0, 1.0) * 255.0).round() as u8,
        g = (color.green().clamp(0.0, 1.0) * 255.0).round() as u8,
        b = (color.blue().clamp(0.0, 1.0) * 255.0).round() as u8
    )
}

fn md_flow_label(
    nodes: &[MdInline],
    nav: &MdPreviewNav,
    span: Option<(usize, usize)>,
) -> gtk::Label {
    let label = md_label_shell();
    label.set_focusable(true);
    if let Some((start, end)) = span {
        unsafe {
            label.set_data("gm-md-src", (start, end));
        }
    }
    label.select_region(0, 0);
    md_set_flow_nodes(&label, nodes);
    adw::StyleManager::default().connect_dark_notify(glib::clone!(
        #[weak]
        label,
        #[strong]
        nav,
        move |_| {
            nav.y_cache.replace(None);
            md_refresh_flow_nodes(&label);
        }
    ));
    let ctrl_at_click = Rc::new(Cell::new(false));
    let ctrl_gesture = gtk::GestureClick::new();
    ctrl_gesture.set_button(gtk::gdk::BUTTON_PRIMARY);
    ctrl_gesture.set_propagation_phase(gtk::PropagationPhase::Capture);
    let ctrl_clear = ctrl_at_click.clone();
    ctrl_gesture.connect_pressed(move |_, _, _, _| ctrl_clear.set(false));
    let ctrl_set = ctrl_at_click.clone();
    ctrl_gesture.connect_released(move |gesture, n_press, _, _| {
        if n_press != 1 {
            return;
        }
        ctrl_set.set(
            gesture
                .current_event_state()
                .contains(gtk::gdk::ModifierType::CONTROL_MASK),
        );
    });
    label.add_controller(ctrl_gesture);
    label.connect_activate_link(glib::clone!(
        #[strong]
        nav,
        move |label, uri| {
            let ctrl = ctrl_at_click.get() || control_held(label.upcast_ref());
            md_handle_link(label.upcast_ref(), &nav, uri, ctrl);
            glib::Propagation::Stop
        }
    ));
    label.connect_notify_local(
        Some("current-uri"),
        glib::clone!(
            #[strong]
            nav,
            move |label, _| apply_link_hover(label, &nav)
        ),
    );
    label
}

fn apply_link_hover(label: &gtk::Label, nav: &MdPreviewNav) {
    crate::preview::link_review::ensure_link_css();
    let uri = label.current_uri().unwrap_or_default();
    let uri = uri.to_string();
    if uri.is_empty() {
        label.remove_css_class("md-link-caution");
        label.set_tooltip_text(None);
        return;
    }
    let workdir = nav.workdir.borrow().clone();
    let file_rel = nav.file_rel.borrow().clone();
    let executable = match (workdir.as_deref(), file_rel.as_deref()) {
        (Some(root), Some(from)) => crate::markdown::links::inside_rel(root, from, &uri)
            .is_some_and(|rel| path_is_executable(&root.join(rel))),
        _ => false,
    };
    let class = crate::markdown::links::classify_target(&uri, executable);
    if let Some(tip) = crate::markdown::links::caution_tooltip(class) {
        label.add_css_class("md-link-caution");
        label.set_tooltip_text(Some(tip));
    } else {
        label.remove_css_class("md-link-caution");
        label.set_tooltip_text(None);
    }
}

fn path_is_executable(path: &Path) -> bool {
    let Ok(meta) = std::fs::symlink_metadata(path) else {
        return false;
    };
    if !meta.file_type().is_file() {
        return false;
    }
    use std::os::unix::fs::PermissionsExt;
    meta.permissions().mode() & 0o111 != 0
}

fn md_set_flow_nodes(label: &gtk::Label, nodes: &[MdInline]) {
    // The theme notify reads this quark. The type matches `md_load_flow_nodes`.
    unsafe {
        label.set_data("gm-md-inlines", nodes.to_vec());
    }
    md_apply_flow_markup(label, nodes);
}

fn md_refresh_flow_nodes(label: &gtk::Label) {
    let Some(nodes) = md_load_flow_nodes(label) else {
        return;
    };
    md_apply_flow_markup(label, &nodes);
}

fn md_load_flow_nodes(label: &gtk::Label) -> Option<Vec<MdInline>> {
    unsafe { label.data::<Vec<MdInline>>("gm-md-inlines") }
        .map(|ptr| unsafe { ptr.as_ref().clone() })
}

fn md_apply_flow_markup(label: &gtk::Label, nodes: &[MdInline]) {
    let colors = md_code_colors(label);
    let dim = md_dim_pango(label);
    apply_markup(
        label,
        &inline_markup(nodes, colors.as_ref(), dim.as_deref()),
    );
}

fn pango_href_attr(href: &str) -> String {
    glib::markup_escape_text(href)
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

fn control_held(widget: &gtk::Widget) -> bool {
    widget
        .display()
        .default_seat()
        .and_then(|seat| seat.pointer())
        .is_some_and(|pointer| {
            pointer
                .modifier_state()
                .contains(gtk::gdk::ModifierType::CONTROL_MASK)
        })
}

/// Ctrl+click of an in-repository file. A website and a folder return false
/// so the existing review or Files expand still runs.
fn open_other_half(nav: &MdPreviewNav, uri: &str, ctrl: bool) -> bool {
    if !ctrl {
        return false;
    }
    let workdir = nav.workdir.borrow().clone();
    let file_rel = nav.file_rel.borrow().clone();
    let decision = crate::markdown::links::duo_click(
        true,
        uri,
        workdir.as_deref(),
        file_rel.as_deref(),
        |path| path.is_dir(),
        path_is_executable,
    );
    let crate::markdown::links::DuoClick::Other { rel, slug } = decision else {
        return false;
    };
    let hook = nav.on_open_other.borrow().clone();
    let Some(hook) = hook else {
        return false;
    };
    glib::idle_add_local_once(move || {
        hook(&rel, slug.as_deref());
    });
    true
}

fn md_handle_link(widget: &gtk::Widget, nav: &MdPreviewNav, uri: &str, ctrl: bool) {
    if open_other_half(nav, uri, ctrl) {
        return;
    }
    let workdir = nav.workdir.borrow().clone();
    let file_rel = nav.file_rel.borrow().clone();
    let plan = crate::markdown::links::plan_click(
        uri,
        workdir.as_deref(),
        file_rel.as_deref(),
        |path| path.is_dir(),
        path_is_executable,
    );
    match plan {
        crate::markdown::links::ClickPlan::ExpandDir(rel) => {
            let hook = nav.on_expand_dir.borrow().clone();
            glib::idle_add_local_once(move || {
                if let Some(hook) = hook {
                    hook(&rel);
                }
            });
            return;
        }
        crate::markdown::links::ClickPlan::Review {
            target,
            executable,
            editor_rel,
        } => {
            present_md_link_review_for(widget, nav, &target, executable, editor_rel);
            return;
        }
        crate::markdown::links::ClickPlan::Pass => {}
    }
    let target = paths::classify_md_link(uri, workdir.as_deref(), file_rel.as_deref());
    match target {
        MdLinkTarget::Fragment(slug) => {
            let nav = nav.clone();
            glib::idle_add_local_once(move || {
                let _ = md_jump_fragment(&nav, &slug);
            });
        }
        MdLinkTarget::Worktree { rel, fragment } => {
            let hook = nav.on_open_path.borrow().clone();
            glib::idle_add_local_once(move || {
                if let Some(hook) = hook {
                    hook(&rel, fragment.as_deref());
                }
            });
        }
        MdLinkTarget::External(uri) => present_md_link_review(widget, nav, &uri),
        MdLinkTarget::Deny => {
            if denied_scheme_is_reviewable(uri) {
                present_md_link_review(widget, nav, uri);
            }
        }
    }
}

/// A denied href with a real scheme is still a link. The review decides Copy
/// and Open. A one-letter scheme is a Windows drive path and stays denied.
fn denied_scheme_is_reviewable(uri: &str) -> bool {
    let Some((scheme, _)) = uri.split_once(':') else {
        return false;
    };
    if scheme.len() < 2 {
        return false;
    }
    let mut bytes = scheme.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    first.is_ascii_alphabetic()
        && bytes.all(|b| b.is_ascii_alphanumeric() || b == b'+' || b == b'-' || b == b'.')
}

pub(crate) fn md_jump_fragment(nav: &MdPreviewNav, slug: &str) -> bool {
    let widget = {
        let headings = nav.headings.borrow();
        headings
            .iter()
            .find(|(key, _)| key.eq_ignore_ascii_case(slug))
            .map(|(_, widget)| widget.clone())
    };
    let Some(widget) = widget else {
        return false;
    };
    md_scroll_to_widget(&nav.md_scroll, &nav.md_box, &widget)
}

fn md_scroll_to_widget(
    scroll: &gtk::ScrolledWindow,
    host: &gtk::Box,
    target: &gtk::Widget,
) -> bool {
    let Some(bounds) = target.compute_bounds(host) else {
        return false;
    };
    let vadj = scroll.vadjustment();
    let max = (vadj.upper() - vadj.page_size()).max(0.0);
    vadj.set_value(f64::from(bounds.y()).clamp(0.0, max));
    true
}

fn md_label_shell() -> gtk::Label {
    let label = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .hexpand(true)
        .build();
    // selectable(true) makes the label focusable; the page would then
    // focus the first heading and show it as selected.
    label.set_focusable(false);
    label
}

fn apply_markup(label: &gtk::Label, markup: &str) {
    if markup.is_empty() {
        label.set_label("");
    } else {
        label.set_markup(markup);
    }
}

fn md_text_label(markup: &str) -> gtk::Label {
    let label = md_label_shell();
    apply_markup(&label, markup);
    label
}

fn pango_keep_spaces(escaped: &str) -> String {
    escaped.replace(' ', "&#160;")
}

fn pango_inline_code(code: &str, colors: Option<&MdCodeColors>) -> String {
    let body = pango_keep_spaces(&glib::markup_escape_text(code));
    match colors {
        Some(colors) => format!(
            "<span font_family=\"Monospace\" background=\"{bg}\" foreground=\"{fg}\">{body}</span>",
            bg = colors.bg,
            fg = colors.fg
        ),
        None => format!("<span font_family=\"Monospace\">{body}</span>"),
    }
}

pub(crate) fn inline_markup(
    nodes: &[MdInline],
    colors: Option<&MdCodeColors>,
    dim: Option<&str>,
) -> String {
    let mut out = String::new();
    for node in nodes {
        match node {
            MdInline::Text(text) => out.push_str(&glib::markup_escape_text(text)),
            MdInline::Code(code) => {
                out.push_str(&pango_inline_code(code, colors));
            }
            MdInline::SoftBreak => out.push(' '),
            MdInline::HardBreak => out.push('\n'),
            MdInline::Emphasis(children) => {
                out.push_str("<i>");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</i>");
            }
            MdInline::Strong(children) => {
                out.push_str("<b>");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</b>");
            }
            MdInline::Strikethrough(children) => {
                let inner = inline_markup(children, colors, dim);
                match dim {
                    Some(fg) => {
                        out.push_str("<span strikethrough=\"true\" foreground=\"");
                        out.push_str(fg);
                        out.push_str("\">");
                        out.push_str(&inner);
                        out.push_str("</span>");
                    }
                    None => {
                        out.push_str("<span strikethrough=\"true\">");
                        out.push_str(&inner);
                        out.push_str("</span>");
                    }
                }
            }
            MdInline::Link { href, children } => {
                out.push_str("<a href=\"");
                out.push_str(&pango_href_attr(href));
                out.push_str("\">");
                out.push_str(&inline_markup(children, colors, dim));
                out.push_str("</a>");
            }
            MdInline::Image { alt, .. } => out.push_str(&glib::markup_escape_text(alt)),
            MdInline::FootnoteRef(label) => {
                out.push_str("<sup>");
                out.push_str(&glib::markup_escape_text(label));
                out.push_str("</sup>");
            }
        }
    }
    out
}

#[cfg(test)]
#[path = "md_link_tests.rs"]
mod md_link_tests;

#[cfg(test)]
#[path = "md_yaml_tests.rs"]
mod md_yaml_tests;
