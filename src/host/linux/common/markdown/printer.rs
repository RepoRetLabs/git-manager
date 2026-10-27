//! In-app Print Preview & Setup dialog for Markdown and viewable text documents,
//! pure-Rust PDF export, and final OS printer handoff.
//!
//! All page layout, typesetting, light-preview styling, and `.pdf` encoding
//! run in pure Rust (`crate::markdown::print`) on a background worker thread
//! with a 1-second debounce on option changes and a loading spinner + progress
//! bar so large documents never block the UI. The OS print dialog
//! (`gtk::PrintOperation`) is only opened if the user clicks **Print…** to send
//! the already-rendered pages to a printer.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

use adw::prelude::*;
use gtk::cairo;
use gtk::gio;
use gtk::glib;

use crate::editor::clear_box;
use crate::host::linux::common::preview::paint;
use crate::markdown::paths::is_markdown_path;
use crate::markdown::print::{
    current_print_date, encode_print_pdf, file_modified_date, pdf_default_filename,
    render_print_document_with_progress, HeaderFooterSettings, MdPrintPage, PrintColorMode,
    PrintMargins, PrintOptions, PrintOrientation, PrintPaper, PrintScale,
};

const DIALOG_W: i32 = 880;
const DIALOG_H: i32 = 620;
const PREVIEW_PAGE_W: i32 = 420;
pub(crate) const PREVIEW_UPDATE_DELAY_MS: u64 = 1000;
const WORKER_POLL_MS: u64 = 20;

thread_local! {
    static SAVED_PRINT_OPTIONS: RefCell<PrintOptions> = RefCell::new(PrintOptions::default());
    static SAVED_HF_DEFAULTS: RefCell<HeaderFooterSettings> =
        RefCell::new(HeaderFooterSettings::default());
}

#[derive(Clone)]
struct PrintJob {
    src: String,
    workdir: Option<PathBuf>,
    file_rel: Option<PathBuf>,
    options: Rc<RefCell<PrintOptions>>,
}

enum WorkerMsg {
    Progress { done: usize, total: usize },
    Done(Vec<MdPrintPage>),
}

struct PreviewRenderState {
    job: PrintJob,
    preview_stack: gtk::Stack,
    spinner: gtk::Spinner,
    progress_bar: gtk::ProgressBar,
    progress_label: gtk::Label,
    pages_box: gtk::Box,
    summary_label: gtk::Label,
    save_pdf_btn: gtk::Button,
    print_btn: gtk::Button,
    rendered_pages: Rc<RefCell<Vec<MdPrintPage>>>,
    render_gen: Cell<u64>,
    active_cancel: RefCell<Option<Arc<AtomicBool>>>,
    debounce_source: RefCell<Option<glib::SourceId>>,
}

pub(crate) struct PrintPreviewDialog {
    pub(crate) dialog: adw::Dialog,
    #[cfg(test)]
    pub(crate) preview_stack: gtk::Stack,
    #[cfg(test)]
    pub(crate) pages_box: gtk::Box,
    #[cfg(test)]
    pub(crate) summary_label: gtk::Label,
    #[cfg(test)]
    pub(crate) progress_bar: gtk::ProgressBar,
    pub(crate) save_pdf_btn: gtk::Button,
    pub(crate) print_btn: gtk::Button,
    pub(crate) cancel_btn: gtk::Button,
    pub(crate) options: Rc<RefCell<PrintOptions>>,
    pub(crate) rendered_pages: Rc<RefCell<Vec<MdPrintPage>>>,
}

fn load_default_header_footer() -> HeaderFooterSettings {
    SAVED_HF_DEFAULTS.with(|slot| *slot.borrow())
}

fn save_default_header_footer(hf: HeaderFooterSettings) {
    SAVED_HF_DEFAULTS.with(|slot| {
        *slot.borrow_mut() = hf;
    });
}

fn default_include_front_matter() -> bool {
    !crate::settings::auto_hide_yaml_front_matter(crate::settings::load().as_ref())
}

fn load_session_options(
    title: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) -> PrintOptions {
    let mut opts = SAVED_PRINT_OPTIONS.with(|slot| {
        let guard = slot.borrow();
        guard.clone()
    });
    let header_title = file_rel
        .and_then(|rel| rel.to_str())
        .filter(|s| !s.is_empty())
        .unwrap_or(title);
    opts.title = header_title.to_string();
    opts.is_markdown = file_rel.is_none_or(is_markdown_path);
    opts.set_header_footer(load_default_header_footer());
    opts.include_front_matter = default_include_front_matter();

    let print_date = current_print_date();
    let file_date = file_modified_date(workdir, file_rel);
    opts.file_date = if file_date.is_empty() {
        print_date.replace("Printed ", "Modified ")
    } else {
        file_date
    };
    opts.print_date = print_date;
    opts
}

fn save_session_options(opts: &PrintOptions) {
    SAVED_PRINT_OPTIONS.with(|slot| {
        let mut guard = slot.borrow_mut();
        *guard = opts.clone();
    });
}

/// Open the in-app Print Preview & Setup dialog for `src` (Markdown or viewable text).
/// Cancel does not write the buffer. **Save as PDF…** writes a pure-Rust PDF
/// directly to disk. **Print…** hands the rendered pages to the OS print dialog.
pub(crate) fn present_markdown_print(
    window: &impl IsA<gtk::Window>,
    title: &str,
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) {
    let built = build_print_preview_dialog(title, src, workdir, file_rel);
    let win: gtk::Window = window.as_ref().clone();
    let dialog = built.dialog.clone();
    let pages_for_save = Rc::clone(&built.rendered_pages);
    let title_owned = title.to_string();
    let workdir_owned = workdir.map(Path::to_path_buf);

    let win_for_save = win.clone();
    let dialog_for_save = dialog.clone();
    built.save_pdf_btn.connect_clicked(move |_| {
        let pages = {
            let guard = pages_for_save.borrow();
            guard.clone()
        };
        if pages.is_empty() {
            return;
        }
        prompt_save_pdf(
            &win_for_save,
            &dialog_for_save,
            &title_owned,
            workdir_owned.as_deref(),
            pages,
        );
    });

    let win_for_print = win.clone();
    let dialog_for_print = dialog.clone();
    let pages_for_print = Rc::clone(&built.rendered_pages);
    let opts_for_print = Rc::clone(&built.options);
    let job_title = title.to_string();
    built.print_btn.connect_clicked(move |_| {
        let pages = {
            let guard = pages_for_print.borrow();
            guard.clone()
        };
        if pages.is_empty() {
            return;
        }
        let opts = {
            let guard = opts_for_print.borrow();
            guard.clone()
        };
        save_session_options(&opts);
        dialog_for_print.close();
        let op = print_operation_for_pages(&job_title, pages, &opts);
        let _ = op.run(gtk::PrintOperationAction::PrintDialog, Some(&win_for_print));
    });

    let dialog_for_cancel = dialog.clone();
    built.cancel_btn.connect_clicked(move |_| {
        dialog_for_cancel.close();
    });

    dialog.present(Some(&win));
}

pub(crate) fn build_print_preview_dialog(
    title: &str,
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) -> PrintPreviewDialog {
    let options = Rc::new(RefCell::new(load_session_options(title, workdir, file_rel)));
    let rendered_pages = Rc::new(RefCell::new(Vec::<MdPrintPage>::new()));

    let win_title = adw::WindowTitle::new("Print Preview", title);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&win_title));
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(true);

    let summary_label = gtk::Label::builder()
        .label("Preparing print preview…")
        .xalign(0.0)
        .margin_top(10)
        .margin_bottom(6)
        .margin_start(16)
        .margin_end(16)
        .css_classes(["dim-label", "caption"])
        .build();
    summary_label.set_widget_name("md-print-summary");

    let pages_box = gtk::Box::new(gtk::Orientation::Vertical, 16);
    pages_box.set_halign(gtk::Align::Center);
    pages_box.set_valign(gtk::Align::Start);
    pages_box.set_margin_top(8);
    pages_box.set_margin_bottom(20);
    pages_box.set_margin_start(20);
    pages_box.set_margin_end(20);
    pages_box.set_widget_name("md-print-pages-box");

    let preview_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .hexpand(true)
        .vexpand(true)
        .child(&pages_box)
        .build();

    let spinner = gtk::Spinner::builder()
        .spinning(true)
        .width_request(32)
        .height_request(32)
        .halign(gtk::Align::Center)
        .build();
    spinner.set_widget_name("md-print-spinner");

    let progress_label = gtk::Label::builder()
        .label("Rendering print preview…")
        .halign(gtk::Align::Center)
        .css_classes(["dim-label"])
        .build();
    progress_label.set_widget_name("md-print-progress-label");

    let progress_bar = gtk::ProgressBar::builder()
        .fraction(0.0)
        .width_request(240)
        .halign(gtk::Align::Center)
        .hexpand(false)
        .build();
    progress_bar.set_widget_name("md-print-progress-bar");

    let loading_box = gtk::Box::new(gtk::Orientation::Vertical, 12);
    loading_box.set_halign(gtk::Align::Center);
    loading_box.set_valign(gtk::Align::Center);
    loading_box.set_hexpand(true);
    loading_box.set_vexpand(true);
    loading_box.append(&spinner);
    loading_box.append(&progress_label);
    loading_box.append(&progress_bar);

    let preview_stack = gtk::Stack::builder()
        .transition_type(gtk::StackTransitionType::Crossfade)
        .transition_duration(150)
        .hexpand(true)
        .vexpand(true)
        .build();
    preview_stack.set_widget_name("md-print-preview-stack");
    preview_stack.add_named(&loading_box, Some("loading"));
    preview_stack.add_named(&preview_scroll, Some("pages"));
    preview_stack.set_visible_child_name("loading");

    let left_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    left_col.set_hexpand(true);
    left_col.set_vexpand(true);
    left_col.add_css_class("md-print-preview-well");
    left_col.append(&summary_label);
    left_col.append(&preview_stack);

    let cancel_btn = gtk::Button::with_label("Cancel");
    cancel_btn.set_widget_name("md-print-cancel");
    let save_pdf_btn = gtk::Button::with_label("Save as PDF…");
    save_pdf_btn.set_sensitive(false);
    save_pdf_btn.set_widget_name("md-print-save-pdf");
    let print_btn = gtk::Button::with_label("Print…");
    print_btn.add_css_class("suggested-action");
    print_btn.set_sensitive(false);
    print_btn.set_widget_name("md-print-system");

    let job = PrintJob {
        src: src.to_string(),
        workdir: workdir.map(Path::to_path_buf),
        file_rel: file_rel.map(Path::to_path_buf),
        options: Rc::clone(&options),
    };

    let render_state = Rc::new(PreviewRenderState {
        job,
        preview_stack: preview_stack.clone(),
        spinner,
        progress_bar: progress_bar.clone(),
        progress_label,
        pages_box: pages_box.clone(),
        summary_label: summary_label.clone(),
        save_pdf_btn: save_pdf_btn.clone(),
        print_btn: print_btn.clone(),
        rendered_pages: Rc::clone(&rendered_pages),
        render_gen: Cell::new(0),
        active_cancel: RefCell::new(None),
        debounce_source: RefCell::new(None),
    });

    let controls = build_setup_controls(&render_state);
    let controls_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .hexpand(false)
        .vexpand(true)
        .width_request(330)
        .child(&controls)
        .build();

    let action_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    action_row.set_halign(gtk::Align::End);
    action_row.set_margin_top(10);
    action_row.set_margin_bottom(14);
    action_row.set_margin_start(16);
    action_row.set_margin_end(16);
    action_row.append(&cancel_btn);
    action_row.append(&save_pdf_btn);
    action_row.append(&print_btn);

    let right_col = gtk::Box::new(gtk::Orientation::Vertical, 0);
    right_col.set_vexpand(true);
    right_col.append(&controls_scroll);
    right_col.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    right_col.append(&action_row);

    let body_split = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    body_split.set_hexpand(true);
    body_split.set_vexpand(true);
    body_split.append(&left_col);
    body_split.append(&right_col);

    let toolbar_view = adw::ToolbarView::new();
    toolbar_view.add_top_bar(&header);
    toolbar_view.set_content(Some(&body_split));

    let dialog = adw::Dialog::builder()
        .title("Print Preview")
        .content_width(DIALOG_W)
        .content_height(DIALOG_H)
        .follows_content_size(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .child(&toolbar_view)
        .build();

    let state_for_close = Rc::clone(&render_state);
    dialog.connect_closed(move |_| {
        cancel_pending_render(&state_for_close);
    });

    start_preview_worker(&render_state);

    PrintPreviewDialog {
        dialog,
        #[cfg(test)]
        preview_stack,
        #[cfg(test)]
        pages_box,
        #[cfg(test)]
        summary_label,
        #[cfg(test)]
        progress_bar,
        save_pdf_btn,
        print_btn,
        cancel_btn,
        options,
        rendered_pages,
    }
}

fn cancel_pending_render(state: &PreviewRenderState) {
    let prev_timer = {
        let mut slot = state.debounce_source.borrow_mut();
        slot.take()
    };
    if let Some(id) = prev_timer {
        id.remove();
    }
    let prev_cancel = {
        let mut slot = state.active_cancel.borrow_mut();
        slot.take()
    };
    if let Some(flag) = prev_cancel {
        flag.store(true, Ordering::SeqCst);
    }
}

fn show_loading_state(state: &PreviewRenderState, label_text: &str) {
    state.save_pdf_btn.set_sensitive(false);
    state.print_btn.set_sensitive(false);
    state.summary_label.set_label("Updating preview…");
    state.progress_label.set_label(label_text);
    state.progress_bar.set_fraction(0.0);
    state.spinner.set_spinning(true);
    state.preview_stack.set_visible_child_name("loading");
}

/// Coalesce option changes with a 1-second debounce (`PREVIEW_UPDATE_DELAY_MS`)
/// before spawning the background render worker.
fn schedule_preview_rebuild(state: &Rc<PreviewRenderState>) {
    let opts = {
        let guard = state.job.options.borrow();
        guard.clone()
    };
    save_session_options(&opts);
    cancel_pending_render(state);
    let gen = state.render_gen.get().wrapping_add(1);
    state.render_gen.set(gen);
    show_loading_state(state, "Updating preview…");

    let state_weak = Rc::downgrade(state);
    let source_id =
        glib::timeout_add_local_once(Duration::from_millis(PREVIEW_UPDATE_DELAY_MS), move || {
            let Some(state) = state_weak.upgrade() else {
                return;
            };
            {
                let mut slot = state.debounce_source.borrow_mut();
                *slot = None;
            }
            if state.render_gen.get() != gen {
                return;
            }
            start_preview_worker(&state);
        });
    let mut slot = state.debounce_source.borrow_mut();
    *slot = Some(source_id);
}

fn start_preview_worker(state: &Rc<PreviewRenderState>) {
    cancel_pending_render(state);
    let gen = state.render_gen.get().wrapping_add(1);
    state.render_gen.set(gen);
    show_loading_state(state, "Rendering print preview…");

    let cancel = Arc::new(AtomicBool::new(false));
    {
        let mut slot = state.active_cancel.borrow_mut();
        *slot = Some(Arc::clone(&cancel));
    }

    let src = state.job.src.clone();
    let workdir = state.job.workdir.clone();
    let file_rel = state.job.file_rel.clone();
    let opts = {
        let guard = state.job.options.borrow();
        guard.clone()
    };

    let (tx, rx) = mpsc::channel::<WorkerMsg>();
    let worker_cancel = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let built = render_print_document_with_progress(
            &src,
            workdir.as_deref(),
            file_rel.as_deref(),
            &opts,
            &worker_cancel,
            |done, total| {
                let _ = tx.send(WorkerMsg::Progress { done, total });
            },
        );
        if let Some(pages) = built {
            let _ = tx.send(WorkerMsg::Done(pages));
        }
    });

    let state_weak = Rc::downgrade(state);
    glib::timeout_add_local(Duration::from_millis(WORKER_POLL_MS), move || {
        let Some(state) = state_weak.upgrade() else {
            return glib::ControlFlow::Break;
        };
        if state.render_gen.get() != gen {
            return glib::ControlFlow::Break;
        }
        loop {
            match rx.try_recv() {
                Ok(WorkerMsg::Progress { done, total }) => {
                    let total_f = (total.max(1)) as f64;
                    let frac = (done as f64 / total_f).clamp(0.0, 1.0);
                    state.progress_bar.set_fraction(frac);
                    let current = (done + 1).min(total.max(1));
                    state
                        .progress_label
                        .set_label(&format!("Rendering page {current} of {}…", total.max(1)));
                }
                Ok(WorkerMsg::Done(pages)) => {
                    {
                        let mut slot = state.rendered_pages.borrow_mut();
                        *slot = pages;
                    }
                    state.progress_bar.set_fraction(1.0);
                    populate_preview_pages(
                        &state.pages_box,
                        &state.summary_label,
                        &state.rendered_pages,
                        &state.job.options,
                    );
                    state.spinner.set_spinning(false);
                    state.preview_stack.set_visible_child_name("pages");
                    state.save_pdf_btn.set_sensitive(true);
                    state.print_btn.set_sensitive(true);
                    return glib::ControlFlow::Break;
                }
                Err(mpsc::TryRecvError::Empty) => return glib::ControlFlow::Continue,
                Err(mpsc::TryRecvError::Disconnected) => return glib::ControlFlow::Break,
            }
        }
    });
}

fn populate_preview_pages(
    pages_box: &gtk::Box,
    summary_label: &gtk::Label,
    rendered_pages: &Rc<RefCell<Vec<MdPrintPage>>>,
    options: &Rc<RefCell<PrintOptions>>,
) {
    clear_box(pages_box);
    let pages = {
        let guard = rendered_pages.borrow();
        guard.clone()
    };
    let opts = {
        let guard = options.borrow();
        guard.clone()
    };
    let count = pages.len();
    let noun = if count == 1 { "page" } else { "pages" };
    summary_label.set_label(&format!(
        "{count} {noun} · {} · {} · {} · {}",
        opts.paper.short_label(),
        opts.orientation.label(),
        opts.scale.label(),
        opts.color_mode.short_label()
    ));

    for page in &pages {
        let Some(texture) = paint::texture_from_rgba(page.width_px, page.height_px, &page.rgba)
        else {
            continue;
        };
        let aspect = (page.height_pt / page.width_pt.max(1.0)).clamp(0.4, 2.5);
        let disp_w = PREVIEW_PAGE_W;
        let disp_h = ((disp_w as f64) * aspect).round() as i32;
        let picture = gtk::Picture::for_paintable(&texture);
        picture.set_can_shrink(true);
        picture.set_content_fit(gtk::ContentFit::Contain);
        picture.set_size_request(disp_w, disp_h);

        let frame = gtk::Box::new(gtk::Orientation::Vertical, 0);
        frame.add_css_class("md-print-page-frame");
        frame.set_halign(gtk::Align::Center);
        frame.append(&picture);
        pages_box.append(&frame);
    }
}

fn build_setup_controls(state: &Rc<PreviewRenderState>) -> gtk::Box {
    let initial = {
        let guard = state.job.options.borrow();
        guard.clone()
    };
    let root = gtk::Box::new(gtk::Orientation::Vertical, 14);
    root.set_margin_top(14);
    root.set_margin_bottom(14);
    root.set_margin_start(16);
    root.set_margin_end(16);

    root.append(&section_heading("Page Setup"));

    let grid = gtk::Grid::builder()
        .column_spacing(12)
        .row_spacing(10)
        .build();

    let paper_label = gtk::Label::builder().label("Paper").xalign(0.0).build();
    let paper_items: Vec<&str> = PrintPaper::ALL.iter().map(|p| p.label()).collect();
    let paper_drop = gtk::DropDown::from_strings(&paper_items);
    paper_drop.set_selected(initial.paper.index());
    paper_drop.set_hexpand(true);
    paper_drop.set_widget_name("md-print-paper");
    grid.attach(&paper_label, 0, 0, 1, 1);
    grid.attach(&paper_drop, 1, 0, 1, 1);

    let orient_label = gtk::Label::builder()
        .label("Orientation")
        .xalign(0.0)
        .build();
    let orient_items: Vec<&str> = PrintOrientation::ALL.iter().map(|o| o.label()).collect();
    let orient_drop = gtk::DropDown::from_strings(&orient_items);
    orient_drop.set_selected(initial.orientation.index());
    orient_drop.set_hexpand(true);
    orient_drop.set_widget_name("md-print-orientation");
    grid.attach(&orient_label, 0, 1, 1, 1);
    grid.attach(&orient_drop, 1, 1, 1, 1);

    let margins_label = gtk::Label::builder().label("Margins").xalign(0.0).build();
    let margin_labels: Vec<&str> = PrintMargins::ALL.iter().map(|m| m.label()).collect();
    let margins_drop = gtk::DropDown::from_strings(&margin_labels);
    margins_drop.set_selected(initial.margins.index());
    margins_drop.set_hexpand(true);
    margins_drop.set_widget_name("md-print-margins");
    grid.attach(&margins_label, 0, 2, 1, 1);
    grid.attach(&margins_drop, 1, 2, 1, 1);

    let scale_label = gtk::Label::builder()
        .label("Text scale")
        .xalign(0.0)
        .build();
    let scale_labels: Vec<&str> = PrintScale::ALL.iter().map(|s| s.label()).collect();
    let scale_drop = gtk::DropDown::from_strings(&scale_labels);
    scale_drop.set_selected(initial.scale.index());
    scale_drop.set_hexpand(true);
    scale_drop.set_widget_name("md-print-scale");
    grid.attach(&scale_label, 0, 3, 1, 1);
    grid.attach(&scale_drop, 1, 3, 1, 1);

    let color_label = gtk::Label::builder()
        .label("Color mode")
        .xalign(0.0)
        .build();
    let color_labels: Vec<&str> = PrintColorMode::ALL.iter().map(|c| c.label()).collect();
    let color_drop = gtk::DropDown::from_strings(&color_labels);
    color_drop.set_selected(initial.color_mode.index());
    color_drop.set_hexpand(true);
    color_drop.set_widget_name("md-print-color-mode");
    grid.attach(&color_label, 0, 4, 1, 1);
    grid.attach(&color_drop, 1, 4, 1, 1);

    root.append(&grid);

    let hf_row = build_header_footer_section(&initial, state);
    root.append(&hf_row);

    let content_heading = if initial.is_markdown {
        "Markdown Content"
    } else {
        "Document Content"
    };
    root.append(&section_heading(content_heading));

    let fm_check = gtk::CheckButton::with_label("Include YAML frontmatter");
    fm_check.set_active(initial.include_front_matter);
    fm_check.set_visible(initial.is_markdown);
    fm_check.set_widget_name("md-print-frontmatter");
    root.append(&fm_check);

    let bg_check = gtk::CheckButton::with_label("Background shading (tables & code)");
    bg_check.set_active(initial.print_backgrounds);
    bg_check.set_visible(initial.is_markdown);
    bg_check.set_widget_name("md-print-backgrounds");
    root.append(&bg_check);

    let ln_label = if initial.is_markdown {
        "Line numbers in code blocks"
    } else {
        "Show line numbers"
    };
    let ln_check = gtk::CheckButton::with_label(ln_label);
    ln_check.set_active(initial.code_line_numbers);
    ln_check.set_widget_name("md-print-code-lines");
    root.append(&ln_check);

    {
        let st = Rc::clone(state);
        paper_drop.connect_selected_notify(move |drop| {
            let next = PrintPaper::from_index(drop.selected());
            {
                let mut guard = st.job.options.borrow_mut();
                guard.paper = next;
            }
            schedule_preview_rebuild(&st);
        });
    }
    {
        let st = Rc::clone(state);
        orient_drop.connect_selected_notify(move |drop| {
            let next = PrintOrientation::from_index(drop.selected());
            {
                let mut guard = st.job.options.borrow_mut();
                guard.orientation = next;
            }
            schedule_preview_rebuild(&st);
        });
    }
    {
        let st = Rc::clone(state);
        margins_drop.connect_selected_notify(move |drop| {
            let next = PrintMargins::from_index(drop.selected());
            {
                let mut guard = st.job.options.borrow_mut();
                guard.margins = next;
            }
            schedule_preview_rebuild(&st);
        });
    }
    {
        let st = Rc::clone(state);
        scale_drop.connect_selected_notify(move |drop| {
            let next = PrintScale::from_index(drop.selected());
            {
                let mut guard = st.job.options.borrow_mut();
                guard.scale = next;
            }
            schedule_preview_rebuild(&st);
        });
    }
    {
        let st = Rc::clone(state);
        color_drop.connect_selected_notify(move |drop| {
            let next = PrintColorMode::from_index(drop.selected());
            {
                let mut guard = st.job.options.borrow_mut();
                guard.color_mode = next;
            }
            schedule_preview_rebuild(&st);
        });
    }
    wire_preview_toggle(&fm_check, state, |opts, val| {
        opts.include_front_matter = val;
    });
    wire_preview_toggle(&bg_check, state, |opts, val| {
        opts.print_backgrounds = val;
    });
    wire_preview_toggle(&ln_check, state, |opts, val| {
        opts.code_line_numbers = val;
    });

    root
}

fn build_header_footer_section(initial: &PrintOptions, state: &Rc<PreviewRenderState>) -> gtk::Box {
    let section = gtk::Box::new(gtk::Orientation::Vertical, 8);

    let header_row = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    let title = section_heading("Headers & Footers");
    title.set_hexpand(true);
    header_row.append(&title);

    let hf_summary = gtk::Label::builder()
        .label(initial.header_footer_summary())
        .xalign(1.0)
        .css_classes(["dim-label", "caption"])
        .build();
    hf_summary.set_widget_name("md-print-hf-summary");
    header_row.append(&hf_summary);

    let pop_box = gtk::Box::new(gtk::Orientation::Vertical, 8);
    pop_box.set_margin_top(10);
    pop_box.set_margin_bottom(10);
    pop_box.set_margin_start(12);
    pop_box.set_margin_end(12);

    let header_check = gtk::CheckButton::with_label("Document header (file path, top-left)");
    header_check.set_active(initial.show_header);
    header_check.set_widget_name("md-print-header");
    pop_box.append(&header_check);

    let file_date_check = gtk::CheckButton::with_label("File modified date (top-right)");
    file_date_check.set_active(initial.show_file_date);
    file_date_check.set_widget_name("md-print-file-date");
    pop_box.append(&file_date_check);

    let print_date_check = gtk::CheckButton::with_label("Print date (bottom-left)");
    print_date_check.set_active(initial.show_print_date);
    print_date_check.set_widget_name("md-print-date");
    pop_box.append(&print_date_check);

    let footer_check = gtk::CheckButton::with_label("Page numbers (Page X of Y)");
    footer_check.set_active(initial.show_page_numbers);
    footer_check.set_widget_name("md-print-page-numbers");
    pop_box.append(&footer_check);

    pop_box.append(&gtk::Separator::new(gtk::Orientation::Horizontal));

    let set_default_btn = gtk::Button::with_label("Set as default");
    set_default_btn.set_halign(gtk::Align::End);
    set_default_btn.set_sensitive(initial.header_footer() != load_default_header_footer());
    set_default_btn.set_widget_name("md-print-hf-set-default");
    pop_box.append(&set_default_btn);

    let popover = gtk::Popover::builder()
        .child(&pop_box)
        .has_arrow(true)
        .css_classes(["file-pdf-settings"])
        .build();
    popover.set_widget_name("md-print-hf-popover");

    let gear_btn = gtk::MenuButton::builder()
        .icon_name("emblem-system-symbolic")
        .tooltip_text("Header & Footer Settings")
        .popover(&popover)
        .css_classes(["flat", "circular"])
        .build();
    gear_btn.set_widget_name("md-print-hf-button");
    header_row.append(&gear_btn);

    section.append(&header_row);

    {
        let opts = Rc::clone(&state.job.options);
        set_default_btn.connect_clicked(move |btn| {
            let current = {
                let guard = opts.borrow();
                guard.header_footer()
            };
            save_default_header_footer(current);
            btn.set_sensitive(false);
        });
    }

    wire_hf_toggle(
        &header_check,
        state,
        &hf_summary,
        &set_default_btn,
        |opts, val| {
            opts.show_header = val;
        },
    );
    wire_hf_toggle(
        &file_date_check,
        state,
        &hf_summary,
        &set_default_btn,
        |opts, val| {
            opts.show_file_date = val;
        },
    );
    wire_hf_toggle(
        &print_date_check,
        state,
        &hf_summary,
        &set_default_btn,
        |opts, val| {
            opts.show_print_date = val;
        },
    );
    wire_hf_toggle(
        &footer_check,
        state,
        &hf_summary,
        &set_default_btn,
        |opts, val| {
            opts.show_page_numbers = val;
        },
    );

    section
}

fn wire_hf_toggle(
    check: &gtk::CheckButton,
    state: &Rc<PreviewRenderState>,
    hf_summary: &gtk::Label,
    set_default_btn: &gtk::Button,
    update: fn(&mut PrintOptions, bool),
) {
    let st = Rc::clone(state);
    let hf_sum = hf_summary.clone();
    let def_btn = set_default_btn.clone();
    check.connect_toggled(move |btn| {
        let active = btn.is_active();
        let (summary_text, differs) = {
            let mut guard = st.job.options.borrow_mut();
            update(&mut guard, active);
            (
                guard.header_footer_summary(),
                guard.header_footer() != load_default_header_footer(),
            )
        };
        hf_sum.set_label(summary_text);
        def_btn.set_sensitive(differs);
        schedule_preview_rebuild(&st);
    });
}

fn section_heading(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .xalign(0.0)
        .css_classes(["heading"])
        .build()
}

fn wire_preview_toggle(
    check: &gtk::CheckButton,
    state: &Rc<PreviewRenderState>,
    update: fn(&mut PrintOptions, bool),
) {
    let st = Rc::clone(state);
    check.connect_toggled(move |btn| {
        let active = btn.is_active();
        {
            let mut guard = st.job.options.borrow_mut();
            update(&mut guard, active);
        }
        schedule_preview_rebuild(&st);
    });
}

fn prompt_save_pdf(
    window: &gtk::Window,
    preview_dialog: &adw::Dialog,
    title: &str,
    workdir: Option<&Path>,
    pages: Vec<MdPrintPage>,
) {
    let default_name = pdf_default_filename(title);
    let filter = gtk::FileFilter::new();
    filter.set_name(Some("PDF Documents"));
    filter.add_mime_type("application/pdf");
    filter.add_suffix("pdf");
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    filters.append(&filter);

    let chooser = gtk::FileDialog::builder()
        .title("Save as PDF")
        .modal(true)
        .accept_label("Save")
        .initial_name(&default_name)
        .default_filter(&filter)
        .filters(&filters)
        .build();
    if let Some(dir) = workdir.filter(|d| d.is_dir()) {
        chooser.set_initial_folder(Some(&gio::File::for_path(dir)));
    }
    let preview_dialog = preview_dialog.clone();
    chooser.save(Some(window), gio::Cancellable::NONE, move |result| {
        if let Ok(file) = result {
            if let Some(dest) = file.path() {
                let pdf_bytes = encode_print_pdf(&pages);
                if std::fs::write(&dest, pdf_bytes).is_ok() {
                    preview_dialog.close();
                }
            }
        }
    });
}

fn print_operation_for_pages(
    title: &str,
    pages: Vec<MdPrintPage>,
    options: &PrintOptions,
) -> gtk::PrintOperation {
    let op = gtk::PrintOperation::new();
    op.set_job_name(title);
    op.set_unit(gtk::Unit::Points);
    op.set_embed_page_setup(true);
    let setup = gtk::PageSetup::new();
    setup.set_orientation(match options.orientation {
        PrintOrientation::Portrait => gtk::PageOrientation::Portrait,
        PrintOrientation::Landscape => gtk::PageOrientation::Landscape,
    });
    op.set_default_page_setup(Some(&setup));
    let count = i32::try_from(pages.len().max(1)).unwrap_or(i32::MAX);
    op.set_n_pages(count);
    let pages = Rc::new(pages);
    let pages_for_begin = Rc::clone(&pages);
    op.connect_begin_print(move |op, _ctx| {
        let n = i32::try_from(pages_for_begin.len().max(1)).unwrap_or(i32::MAX);
        op.set_n_pages(n);
    });
    op.connect_draw_page(move |_op, ctx, page_nr| {
        let index = usize::try_from(page_nr).unwrap_or(usize::MAX);
        if let Some(page) = pages.get(index) {
            draw_page(ctx, page);
        }
    });
    op
}

#[cfg(test)]
pub(crate) fn markdown_print_operation(
    title: &str,
    src: &str,
    workdir: Option<&Path>,
    file_rel: Option<&Path>,
) -> gtk::PrintOperation {
    let mut opts = PrintOptions {
        title: title.to_string(),
        is_markdown: file_rel.is_none_or(is_markdown_path),
        ..PrintOptions::default()
    };
    opts.set_header_footer(HeaderFooterSettings {
        show_header: false,
        show_file_date: false,
        show_print_date: false,
        show_page_numbers: true,
    });
    let options = Rc::new(RefCell::new(opts));
    let job = PrintJob {
        src: src.to_string(),
        workdir: workdir.map(Path::to_path_buf),
        file_rel: file_rel.map(Path::to_path_buf),
        options,
    };
    let pages = Rc::new(RefCell::new(Vec::<MdPrintPage>::new()));
    let op = gtk::PrintOperation::new();
    op.set_job_name(title);
    op.set_unit(gtk::Unit::Points);
    op.set_embed_page_setup(true);
    op.set_n_pages(1);

    let job_for_begin = job.clone();
    let pages_for_begin = Rc::clone(&pages);
    op.connect_begin_print(move |op, ctx| {
        let built = paginate(ctx, &job_for_begin);
        let count = i32::try_from(built.len().max(1)).unwrap_or(i32::MAX);
        op.set_n_pages(count);
        let mut slot = pages_for_begin.borrow_mut();
        *slot = built;
    });

    let job_for_draw = job;
    let pages_for_draw = Rc::clone(&pages);
    op.connect_draw_page(move |_op, ctx, page_nr| {
        draw_dialog_page(ctx, &pages_for_draw, &job_for_draw, page_nr);
    });

    op
}

/// Paint one dialog page. The preview can emit `draw-page` while `pages` is
/// still empty, and that call is the only paint the dialog shows.
#[cfg(test)]
fn draw_dialog_page(
    ctx: &gtk::PrintContext,
    pages: &RefCell<Vec<MdPrintPage>>,
    job: &PrintJob,
    page_nr: i32,
) {
    let index = usize::try_from(page_nr).unwrap_or(usize::MAX);
    let mut page = {
        let pages = pages.borrow();
        pages.get(index).cloned()
    };
    if page.is_none() {
        let built = paginate(ctx, job);
        let mut slot = pages.borrow_mut();
        if slot.get(index).is_none() {
            *slot = built;
        }
        page = slot.get(index).cloned();
    }
    if let Some(page) = page {
        draw_page(ctx, &page);
    }
}

#[cfg(test)]
fn paginate(ctx: &gtk::PrintContext, job: &PrintJob) -> Vec<MdPrintPage> {
    let page_w = ctx.width().max(144.0);
    let page_h = ctx.height().max(144.0);
    let opts = {
        let guard = job.options.borrow();
        guard.clone()
    };
    crate::markdown::print::render_print_pages_with_options(
        &job.src,
        job.workdir.as_deref(),
        job.file_rel.as_deref(),
        page_w,
        page_h,
        &opts,
    )
}

fn page_surface(page: &MdPrintPage) -> Option<cairo::ImageSurface> {
    let width = i32::try_from(page.width_px).ok()?;
    let height = i32::try_from(page.height_px).ok()?;
    if width <= 0 || height <= 0 {
        return None;
    }
    let stride = cairo::Format::ARgb32.stride_for_width(page.width_px).ok()?;
    let rows = usize::try_from(page.height_px).ok()?;
    let cols = usize::try_from(page.width_px).ok()?;
    let stride_usize = usize::try_from(stride).ok()?;
    let mut data = vec![0u8; stride_usize.checked_mul(rows)?];
    for y in 0..rows {
        let src_row = y * cols * 4;
        let dst_row = y * stride_usize;
        for x in 0..cols {
            let si = src_row + x * 4;
            let di = dst_row + x * 4;
            let r = page.rgba[si];
            let g = page.rgba[si + 1];
            let b = page.rgba[si + 2];
            let a = page.rgba[si + 3];
            data[di] = b;
            data[di + 1] = g;
            data[di + 2] = r;
            data[di + 3] = a;
        }
    }
    cairo::ImageSurface::create_for_data(data, cairo::Format::ARgb32, width, height, stride).ok()
}

fn draw_page(ctx: &gtk::PrintContext, page: &MdPrintPage) {
    let cr = ctx.cairo_context();
    cr.set_source_rgb(1.0, 1.0, 1.0);
    cr.rectangle(0.0, 0.0, ctx.width().max(1.0), ctx.height().max(1.0));
    let _ = cr.fill();
    let Some(surface) = page_surface(page) else {
        return;
    };
    let surf_w = f64::from(page.width_px.max(1));
    let surf_h = f64::from(page.height_px.max(1));
    let _ = cr.save();
    cr.scale(page.width_pt / surf_w, page.height_pt / surf_h);
    let _ = cr.set_source_surface(&surface, 0.0, 0.0);
    let _ = cr.paint();
    let _ = cr.restore();
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};
    use std::path::Path;
    use std::rc::Rc;

    use adw::prelude::AdwDialogExt;
    use gtk::gio::prelude::SettingsExt;
    use gtk::prelude::{ButtonExt, Cast, CheckButtonExt, PrintOperationExt, WidgetExt};

    use super::{
        build_print_preview_dialog, load_default_header_footer, markdown_print_operation,
        save_default_header_footer, PrintJob, PREVIEW_UPDATE_DELAY_MS,
    };
    use crate::markdown::print::{
        encode_print_pdf, HeaderFooterSettings, MdPrintPage, PrintColorMode, PrintMargins,
        PrintOptions, PrintOrientation, PrintPaper, PRINT_MARGIN_PT,
    };

    /// Dark pixels on page 1. A blank print has none.
    fn page_ink(bytes: &[u8]) -> usize {
        page_pixels(bytes)
            .into_iter()
            .filter(|&(r, g, b)| r < 250 || g < 250 || b < 250)
            .count()
    }

    #[gtk::test]
    fn printed_page_draws_a_heading() {
        let _ = adw::init();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = markdown_print_operation(
            "note",
            "# Visible heading\n\nA paragraph of words.\n",
            None,
            None,
        );
        op.set_export_filename(&path);
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let ink = page_ink(&bytes);
        assert!(
            ink > 40,
            "a heading and a paragraph draw no visible ink on the printed page (ink={ink})"
        );
    }

    #[gtk::test]
    fn in_app_print_preview_dialog_updates_live_pages_and_exports_pure_rust_pdf() {
        let _ = adw::init();
        assert_eq!(PREVIEW_UPDATE_DELAY_MS, 1000);
        save_default_header_footer(HeaderFooterSettings::default());
        let settings = crate::settings::load().expect("settings");
        settings.reset(crate::settings::KEY_AUTO_HIDE_YAML_FRONT_MATTER);

        let built = build_print_preview_dialog(
            "README.md",
            "---\ntitle: Test\n---\n\n# Heading\n\nParagraph with `code`.\n\n```rust\nfn main() {}\n```\n",
            None,
            Some(Path::new("README.md")),
        );

        fn find_by_name(widget: &gtk::Widget, name: &str) -> Option<gtk::Widget> {
            if widget.widget_name() == name {
                return Some(widget.clone());
            }
            if let Some(mb) = widget.downcast_ref::<gtk::MenuButton>() {
                if let Some(pop) = mb.popover() {
                    if let Some(found) = find_by_name(pop.upcast_ref(), name) {
                        return Some(found);
                    }
                }
            }
            let mut child = widget.first_child();
            while let Some(next) = child {
                if let Some(found) = find_by_name(&next, name) {
                    return Some(found);
                }
                child = next.next_sibling();
            }
            None
        }

        let root: gtk::Widget = built.dialog.child().expect("dialog child");
        let stack = built.preview_stack.clone();
        let pbox = built.pages_box.clone();
        crate::test_support::pump_until("initial background print preview finishes", move || {
            stack.visible_child_name().as_deref() == Some("pages") && pbox.first_child().is_some()
        });
        assert!(
            built.summary_label.text().contains("US Letter"),
            "summary label shows current paper and orientation"
        );
        assert!((built.progress_bar.fraction() - 1.0).abs() < f64::EPSILON);

        let initial_opts = built.options.borrow().clone();
        assert!(
            initial_opts.show_header
                && initial_opts.show_file_date
                && initial_opts.show_print_date
                && initial_opts.show_page_numbers,
            "all four header and footer options are enabled by default"
        );
        assert!(
            initial_opts.include_front_matter,
            "YAML frontmatter is included when auto-hide YAML frontmatter is off"
        );

        let paper: gtk::DropDown = find_by_name(&root, "md-print-paper")
            .expect("paper dropdown")
            .downcast()
            .expect("dropdown");
        let orient: gtk::DropDown = find_by_name(&root, "md-print-orientation")
            .expect("orientation dropdown")
            .downcast()
            .expect("dropdown");
        let margins: gtk::DropDown = find_by_name(&root, "md-print-margins")
            .expect("margins dropdown")
            .downcast()
            .expect("dropdown");
        let color_mode: gtk::DropDown = find_by_name(&root, "md-print-color-mode")
            .expect("color mode dropdown")
            .downcast()
            .expect("dropdown");
        let header: gtk::CheckButton = find_by_name(&root, "md-print-header")
            .expect("header check")
            .downcast()
            .expect("check");
        let set_default: gtk::Button = find_by_name(&root, "md-print-hf-set-default")
            .expect("set default button")
            .downcast()
            .expect("button");
        let code_lines: gtk::CheckButton = find_by_name(&root, "md-print-code-lines")
            .expect("code lines check")
            .downcast()
            .expect("check");

        assert!(
            !set_default.is_sensitive(),
            "Set as default starts disabled when matching saved defaults"
        );
        header.set_active(false);
        assert!(
            set_default.is_sensitive(),
            "Set as default enables when header/footer checkboxes change"
        );
        set_default.emit_clicked();
        assert!(
            !set_default.is_sensitive() && !load_default_header_footer().show_header,
            "Set as default saves the updated header/footer configuration"
        );
        save_default_header_footer(HeaderFooterSettings::default());

        paper.set_selected(1); // A4
        orient.set_selected(1); // Landscape
        margins.set_selected(0); // Narrow
        color_mode.set_selected(2); // Black & White (Archival)
        code_lines.set_active(true);

        assert_eq!(
            built.preview_stack.visible_child_name().as_deref(),
            Some("loading"),
            "changing options enters the loading state for the 1-second debounce"
        );
        let stack = built.preview_stack.clone();
        crate::test_support::pump_until(
            "debounced background print preview finishes after 1s",
            move || stack.visible_child_name().as_deref() == Some("pages"),
        );

        let updated = built.options.borrow().clone();
        assert_eq!(updated.paper, PrintPaper::A4);
        assert_eq!(updated.orientation, PrintOrientation::Landscape);
        assert_eq!(updated.margins, PrintMargins::Narrow);
        assert_eq!(updated.color_mode, PrintColorMode::BlackAndWhite);
        assert!(updated.code_line_numbers);
        assert!(
            built.summary_label.text().contains("A4")
                && built.summary_label.text().contains("Landscape")
                && built.summary_label.text().contains("B&W"),
            "summary label updates when debounced background render completes"
        );

        let pages = built.rendered_pages.borrow().clone();
        assert!(!pages.is_empty());
        assert!(
            pages[0].width_pt > pages[0].height_pt,
            "landscape orientation swaps page width and height"
        );

        let pdf_bytes = encode_print_pdf(&pages);
        assert!(
            pdf_bytes.starts_with(b"%PDF-1.4") && page_ink(&pdf_bytes) > 100,
            "pure-Rust encode_print_pdf produces a valid, renderable PDF without OS print dependencies"
        );

        // Verify YAML frontmatter default mirrors auto-hide preference, and plain text files print.
        crate::settings::set_auto_hide_yaml_front_matter(&settings, true).expect("set auto-hide");
        let hidden_yaml_dialog = build_print_preview_dialog(
            "README.md",
            "---\ntitle: Test\n---\n\n# Heading\n",
            None,
            Some(Path::new("README.md")),
        );
        assert!(
            !hidden_yaml_dialog.options.borrow().include_front_matter,
            "Include YAML frontmatter defaults to false when auto-hide YAML frontmatter is on"
        );
        settings.reset(crate::settings::KEY_AUTO_HIDE_YAML_FRONT_MATTER);

        let rust_dialog = build_print_preview_dialog(
            "src/main.rs",
            "fn main() {\n    println!(\"hello\");\n}\n",
            None,
            Some(Path::new("src/main.rs")),
        );
        let rust_stack = rust_dialog.preview_stack.clone();
        crate::test_support::pump_until("plain text print preview finishes", move || {
            rust_stack.visible_child_name().as_deref() == Some("pages")
        });
        assert!(
            !rust_dialog.options.borrow().is_markdown
                && !rust_dialog.rendered_pages.borrow().is_empty(),
            "non-Markdown text files render in the print preview dialog"
        );
    }

    #[gtk::test]
    fn print_uses_pure_rust_renderer_not_cairo_show_text() {
        use image::ImageEncoder;

        let prod = include_str!("printer.rs")
            .split("\nmod tests {")
            .next()
            .expect("prod printer.rs");
        assert!(
            prod.contains("render_print_document_with_progress")
                && prod.contains("encode_print_pdf")
                && prod.contains("std::thread::spawn"),
            "printer.rs must use pure-Rust render_print_document_with_progress on a background worker and encode_print_pdf"
        );
        assert!(
            !prod.contains("show_text"),
            "printer.rs must not place glyphs with Cairo show_text"
        );
        assert!(
            !prod.contains("span_tokens") && !prod.contains("coalesce_line"),
            "printer.rs must not keep the hand-rolled Cairo token wrapper"
        );

        let _ = adw::init();
        let dir = tempfile::tempdir().expect("tmp");
        let repo = dir.path().join("repo");
        std::fs::create_dir_all(repo.join("docs")).expect("docs");
        let mut png_bytes = Vec::new();
        let rgba = [220u8, 20, 20, 255].repeat(40 * 24);
        image::codecs::png::PngEncoder::new(&mut png_bytes)
            .write_image(&rgba, 40, 24, image::ExtendedColorType::Rgba8)
            .expect("png");
        std::fs::write(repo.join("Screenshot.png"), &png_bytes).expect("write png");

        let long_word = "W".repeat(180);
        let long_fence = "let very_long_code_line = ".to_string() + &"x".repeat(160) + ";";
        let md = format!(
            "# Heading\n\n{long_word}\n\n```rust\n{long_fence}\n```\n\n![Screenshot](../../Screenshot.png)\n"
        );
        let pdf_path = dir.path().join("wrapped.pdf");
        let op =
            markdown_print_operation("note", &md, Some(&repo), Some(Path::new("docs/note.md")));
        op.set_export_filename(&pdf_path);
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        let bytes = std::fs::read(&pdf_path).expect("pdf bytes");
        let (w, h, pixels) = page_grid(&bytes);
        let right_margin_x = (w as f64 - PRINT_MARGIN_PT + 4.0).round() as usize;
        let mut margin_ink = 0usize;
        for y in 0..h {
            for x in right_margin_x..w {
                let (r, g, b) = pixels[y * w + x];
                if r < 250 || g < 250 || b < 250 {
                    margin_ink += 1;
                }
            }
        }
        assert_eq!(
            margin_ink, 0,
            "long tokens and code fences must wrap inside the page width instead of bleeding into the right margin"
        );
        let red_picture_pixels = pixels
            .iter()
            .filter(|&&(r, g, b)| r > 180 && g < 60 && b < 60)
            .count();
        assert!(
            red_picture_pixels > 50,
            "the pure-Rust print page must include the climbed in-repository picture (red_picture_pixels={red_picture_pixels})"
        );
    }

    #[gtk::test]
    fn dialog_draw_page_paints_a_heading_when_the_page_list_starts_empty() {
        let _ = adw::init();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = gtk::PrintOperation::new();
        op.set_unit(gtk::Unit::Points);
        op.set_n_pages(1);
        op.set_export_filename(&path);
        let job = PrintJob {
            src: "# Visible heading\n\nA paragraph of words.\n".to_string(),
            workdir: None,
            file_rel: None,
            options: Rc::new(RefCell::new(PrintOptions::default())),
        };
        let pages = Rc::new(RefCell::new(Vec::<MdPrintPage>::new()));
        let pages_for_draw = Rc::clone(&pages);
        let first_draw = Rc::new(Cell::new(true));
        op.connect_draw_page(move |_op, ctx, page_nr| {
            if first_draw.get() {
                assert!(
                    pages_for_draw.borrow().is_empty(),
                    "this draw-page must run before the page list is filled"
                );
                first_draw.set(false);
            }
            super::draw_dialog_page(ctx, &pages_for_draw, &job, page_nr);
            assert!(
                !pages_for_draw.borrow().is_empty(),
                "draw_dialog_page must populate the cached page list on demand"
            );
            super::draw_dialog_page(ctx, &pages_for_draw, &job, page_nr);
        });
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let ink = page_ink(&bytes);
        assert!(
            !pages.borrow().is_empty() && ink > 40,
            "dialog draw-page left an empty page for a heading (ink={ink})"
        );
    }

    /// Light `.repo-md label link` is `@accent_color`. On the light stylesheet
    /// that color is `#0461be` (oklab from `--accent-blue: #3584e4`).
    const LIGHT_LINK: [u8; 3] = [0x04, 0x61, 0xbe];

    fn page_grid(bytes: &[u8]) -> (usize, usize, Vec<(u8, u8, u8)>) {
        use hayro::hayro_interpret::InterpreterSettings;
        use hayro::hayro_syntax::Pdf;
        use hayro::vello_cpu::color::palette::css::WHITE;
        use hayro::{render, RenderCache, RenderSettings};

        let pdf = Pdf::new(bytes.to_vec()).expect("pdf");
        let page = pdf.pages().first().expect("page");
        let (width_pt, height_pt) = page.render_dimensions();
        let pix_w = u16::try_from(width_pt.round() as u32).unwrap_or(1).max(1);
        let pix_h = u16::try_from(height_pt.round() as u32).unwrap_or(1).max(1);
        let settings = RenderSettings {
            x_scale: f32::from(pix_w) / width_pt,
            y_scale: f32::from(pix_h) / height_pt,
            width: Some(pix_w),
            height: Some(pix_h),
            bg_color: WHITE,
            ..Default::default()
        };
        let pixmap = render(
            page,
            &RenderCache::new(),
            &InterpreterSettings::default(),
            &settings,
        );
        let pixels = pixmap
            .take_unpremultiplied()
            .into_iter()
            .map(|px| (px.r, px.g, px.b))
            .collect();
        (usize::from(pix_w), usize::from(pix_h), pixels)
    }

    fn page_pixels(bytes: &[u8]) -> Vec<(u8, u8, u8)> {
        page_grid(bytes).2
    }

    /// Ink along the segment from white paper to `#0461be`, not black body text.
    fn light_link_pixel(pixels: &[(u8, u8, u8)]) -> Option<(u8, u8, u8)> {
        let er = f64::from(255 - LIGHT_LINK[0]);
        let eg = f64::from(255 - LIGHT_LINK[1]);
        let eb = f64::from(255 - LIGHT_LINK[2]);
        pixels.iter().copied().find(|(r, g, b)| {
            let dr = f64::from(255 - r);
            let dg = f64::from(255 - g);
            let db = f64::from(255 - b);
            if dr < 40.0 {
                return false;
            }
            let t = dr / er;
            (dg - t * eg).abs() < 28.0 && (db - t * eb).abs() < 28.0 && dr > dg + 15.0
        })
    }

    #[gtk::test]
    fn printed_link_uses_the_light_preview_color_and_keeps_the_color_scheme() {
        let _ = adw::init();
        let scheme = adw::StyleManager::default().color_scheme();
        let dark = adw::StyleManager::default().is_dark();
        let dir = tempfile::tempdir().expect("tmp");
        let path = dir.path().join("note.pdf");
        let op = markdown_print_operation(
            "note",
            "# Heading\n\n[Preview link](https://example.com)\n",
            None,
            None,
        );
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            scheme,
            "building the print job changed the live color scheme"
        );
        assert_eq!(adw::StyleManager::default().is_dark(), dark);
        op.set_export_filename(&path);
        let parent: Option<&gtk::Window> = None;
        op.run(gtk::PrintOperationAction::Export, parent)
            .expect("export");
        assert_eq!(
            adw::StyleManager::default().color_scheme(),
            scheme,
            "printing changed the live color scheme"
        );
        assert_eq!(adw::StyleManager::default().is_dark(), dark);
        let bytes = std::fs::read(&path).expect("pdf bytes");
        let pixels = page_pixels(&bytes);
        let hit = light_link_pixel(&pixels);
        assert!(
            hit.is_some(),
            "a link is not painted with the light preview color #0461be (sample={hit:?})"
        );
    }
}
