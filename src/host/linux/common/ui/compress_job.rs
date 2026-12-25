//! Background zip for one Files row. The GTK thread only paints and prompts.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, TryRecvError};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{ButtonExt, EditableExt, EntryExt, WidgetExt};

use crate::window::session::HistoryReload;
use crate::worktree::compress::{self, NameFault, Progress, Reserved, Stop};

#[derive(Clone)]
struct Card {
    status: gtk::Label,
    remaining: gtk::Label,
    read: gtk::Label,
    written: gtk::Label,
    ratio: gtk::Label,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum JobKind {
    Compress,
    Extract,
}

pub(crate) struct Live {
    kind: JobKind,
    repo: PathBuf,
    source: PathBuf,
    dest: PathBuf,
    source_name: String,
    cancel: Arc<AtomicBool>,
    quiet: Arc<AtomicBool>,
    progress: Arc<Mutex<Progress>>,
    bar: Rc<RefCell<Option<gtk::ProgressBar>>>,
    card: Rc<RefCell<Option<Card>>>,
}

#[must_use]
pub(crate) fn is_dest(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .compress
        .borrow()
        .as_ref()
        .is_some_and(|live| live.kind == JobKind::Compress && live.dest == rel)
}

pub(crate) fn stop_quiet(reload: &HistoryReload) {
    let slot = reload.changes.compress.borrow();
    let Some(live) = slot.as_ref() else {
        return;
    };
    live.quiet.store(true, Ordering::SeqCst);
    live.cancel.store(true, Ordering::SeqCst);
}

pub(crate) fn attach_bar(reload: &HistoryReload, bar: &gtk::ProgressBar) {
    let slot = reload.changes.compress.borrow();
    let Some(live) = slot.as_ref() else {
        return;
    };
    live.bar.replace(Some(bar.clone()));
}

pub(crate) fn show_card(reload: &HistoryReload) {
    let already = {
        let slot = reload.changes.compress.borrow();
        let Some(live) = slot.as_ref() else {
            return;
        };
        if live.kind != JobKind::Compress {
            return;
        }
        live.card.borrow().is_some() && reload.editor.status_is_compress_card()
    };
    if already {
        paint(reload);
        return;
    }
    let (title, source_name, cancel, card_slot) = {
        let slot = reload.changes.compress.borrow();
        let Some(live) = slot.as_ref() else {
            return;
        };
        (
            live.dest
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("zip")
                .to_string(),
            live.source_name.clone(),
            Arc::clone(&live.cancel),
            Rc::clone(&live.card),
        )
    };
    let (status, status_value) = tally_metric("Status", "Scanning…");
    let (remaining, remaining_value) = tally_metric("Remaining", "Estimating…");
    let (source, _) = tally_metric("Source", &source_name);
    let (read, read_value) = tally_metric("Read", "Scanning…");
    let (written, written_value) = tally_metric("Written", "—");
    let (ratio, ratio_value) = tally_metric("Ratio", "—");
    let figures = gtk::Box::new(gtk::Orientation::Vertical, 18);
    figures.set_halign(gtk::Align::Center);
    figures.set_hexpand(true);
    figures.set_can_focus(false);
    figures.add_css_class("tally-figures");
    figures.add_css_class("compress-card");
    figures.append(&tally_band(&[status, remaining, source]));
    figures.append(&tally_band(&[read, written, ratio]));
    let button = gtk::Button::with_label("Cancel");
    button.set_halign(gtk::Align::Center);
    button.set_can_focus(false);
    let reload_cancel = reload.clone();
    button.connect_clicked(move |_| {
        let _ = &reload_cancel;
        cancel.store(true, Ordering::SeqCst);
    });
    card_slot.replace(Some(Card {
        status: status_value,
        remaining: remaining_value,
        read: read_value,
        written: written_value,
        ratio: ratio_value,
    }));
    paint(reload);
    reload
        .editor
        .show_status_child(&title, "package-x-generic-symbolic", figures.upcast_ref());
    reload.editor.note_compress_card();
    reload.editor.place_zip_action(&button);
}

/// Caption above the value. Same classes as the repository report.
fn tally_metric(caption: &str, value: &str) -> (gtk::Box, gtk::Label) {
    let metric = gtk::Box::new(gtk::Orientation::Vertical, 2);
    metric.set_halign(gtk::Align::Center);
    metric.set_can_focus(false);
    metric.add_css_class("tally-metric");
    let caption_label = gtk::Label::new(Some(caption));
    caption_label.add_css_class("dim-label");
    caption_label.add_css_class("caption");
    caption_label.set_halign(gtk::Align::Center);
    let value_label = gtk::Label::new(Some(value));
    value_label.add_css_class("tally-value");
    value_label.set_halign(gtk::Align::Center);
    metric.append(&caption_label);
    metric.append(&value_label);
    (metric, value_label)
}

fn tally_band(metrics: &[gtk::Box]) -> adw::WrapBox {
    let band = adw::WrapBox::new();
    band.set_halign(gtk::Align::Center);
    band.set_hexpand(true);
    band.set_align(0.5);
    band.set_justify(adw::JustifyMode::None);
    band.set_child_spacing(24);
    band.set_line_spacing(8);
    band.set_wrap_policy(adw::WrapPolicy::Natural);
    band.set_can_focus(false);
    band.add_css_class("tally-band");
    for metric in metrics {
        band.append(metric);
    }
    band
}

pub(crate) fn prompt(reload: &HistoryReload) {
    if reload.changes.compress.borrow().is_some() {
        reload.post_toast(adw::Toast::new("A zip is already being written."));
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.changes.tree_menu_rel.borrow().clone() else {
        return;
    };
    if let Some(block) = compress::source_block(&repo, &rel) {
        reload.post_toast(adw::Toast::new(compress::source_block_toast(block)));
        return;
    }
    let prefill = compress::default_zip_name(&rel);
    let body = gtk::Label::new(Some(compress::prompt_intro()));
    body.set_wrap(true);
    body.set_xalign(0.0);
    let entry = gtk::Entry::new();
    entry.set_text(&prefill);
    entry.connect_changed(clone!(
        #[weak]
        body,
        move |_| {
            body.set_label(compress::prompt_intro());
        }
    ));
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.set_margin_top(12);
    let cancel = gtk::Button::with_label("Cancel");
    let accept = gtk::Button::with_label("Compress");
    accept.add_css_class("suggested-action");
    buttons.append(&cancel);
    buttons.append(&accept);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_top(18);
    content.set_margin_bottom(18);
    content.set_margin_start(18);
    content.set_margin_end(18);
    let heading = gtk::Label::new(Some("Compress"));
    heading.add_css_class("title-2");
    heading.set_xalign(0.0);
    content.append(&heading);
    content.append(&body);
    content.append(&entry);
    content.append(&buttons);
    let dialog = adw::Dialog::builder()
        .title("Compress")
        .content_width(380)
        .child(&content)
        .build();
    let reload_cancel = reload.clone();
    cancel.connect_clicked(clone!(
        #[weak]
        dialog,
        move |_| {
            let _ = &reload_cancel;
            dialog.close();
        }
    ));
    let submit = Rc::new(Cell::new(false));
    let reload_ok = reload.clone();
    let entry_ok = entry.clone();
    let body_ok = body.clone();
    let dialog_ok = dialog.clone();
    let source = rel.clone();
    let run = Rc::new(move || {
        if submit.get() {
            return;
        }
        if reload_ok.changes.compress.borrow().is_some() {
            reload_ok.post_toast(adw::Toast::new("A zip is already being written."));
            dialog_ok.close();
            return;
        }
        let Some(repo) = reload_ok.opened_repo.borrow().clone() else {
            dialog_ok.close();
            return;
        };
        match compress::accept_name(&repo, &source, entry_ok.text().as_str()) {
            Err(fault) => body_ok.set_label(&compress::name_fault_body(&fault)),
            Ok(reserved) => match compress::reserve_dest(&repo, &reserved.dest_rel) {
                Err(crate::workdir::WorkdirError::Exists) => {
                    let name = reserved
                        .dest_rel
                        .file_name()
                        .and_then(|name| name.to_str())
                        .unwrap_or("zip");
                    body_ok.set_label(&compress::name_fault_body(&NameFault::Exists {
                        name: name.to_string(),
                    }));
                }
                Err(err) => {
                    dialog_ok.close();
                    reload_ok.post_toast(adw::Toast::new(&format!("Could not compress: {err}")));
                }
                Ok(()) => {
                    submit.set(true);
                    dialog_ok.close();
                    start(&reload_ok, &repo, &source, reserved);
                }
            },
        }
    });
    let run_click = Rc::clone(&run);
    accept.connect_clicked(move |_| run_click());
    let run_enter = Rc::clone(&run);
    entry.connect_activate(move |_| run_enter());
    dialog.present(Some(&reload.overlay));
    let entry_focus = entry.clone();
    let select_to = prefill.len().saturating_sub(4);
    glib::idle_add_local_once(move || {
        entry_focus.grab_focus();
        entry_focus.select_region(0, select_to as i32);
    });
}

fn start(reload: &HistoryReload, repo: &Path, source: &Path, reserved: Reserved) {
    let source_name = compress::preview_source_name(repo, source);
    let progress = Arc::new(Mutex::new(Progress::default()));
    let cancel = Arc::new(AtomicBool::new(false));
    let quiet = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let root = repo.to_path_buf();
    let source_rel = source.to_path_buf();
    let reserved_work = reserved.clone();
    let cancel_work = Arc::clone(&cancel);
    let progress_work = Arc::clone(&progress);
    std::thread::spawn(move || {
        let result = compress::run_compress(
            &root,
            &source_rel,
            &reserved_work,
            &cancel_work,
            &progress_work,
        );
        let _ = tx.send(result);
    });
    let live = Live {
        kind: JobKind::Compress,
        repo: repo.to_path_buf(),
        source: source.to_path_buf(),
        dest: reserved.dest_rel.clone(),
        source_name,
        cancel,
        quiet,
        progress,
        bar: Rc::new(RefCell::new(None)),
        card: Rc::new(RefCell::new(None)),
    };
    reload.changes.compress.replace(Some(live));
    super::files_tree::refresh_tree(reload);
    super::files_tree::select_tree_path(reload, &reserved.dest_rel, false);
    let reload_tick = reload.clone();
    let incoming = Rc::new(RefCell::new(Some(rx)));
    glib::timeout_add_local(Duration::from_millis(100), move || {
        paint(&reload_tick);
        let ready = {
            let mut slot = incoming.borrow_mut();
            match slot.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(result)) => {
                    slot.take();
                    Some(result)
                }
                Some(Err(TryRecvError::Disconnected)) => {
                    slot.take();
                    Some(Err(Stop::Failed {
                        message: "the compression stopped".to_string(),
                        partial_left: true,
                    }))
                }
                _ => None,
            }
        };
        if let Some(result) = ready {
            finish(&reload_tick, result);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}

fn finish(reload: &HistoryReload, result: Result<(), Stop>) {
    let Some(live) = reload.changes.compress.borrow_mut().take() else {
        return;
    };
    let quiet = live.quiet.load(Ordering::SeqCst);
    let kind = live.kind;
    let source = live.source.clone();
    let dest = live.dest.clone();
    let repo = live.repo.clone();
    let same_repo = reload.opened_repo.borrow().as_deref() == Some(repo.as_path());
    if same_repo {
        if kind == JobKind::Compress {
            super::files_tree::clear_compress_row_chrome(reload);
        }
        super::files_tree::refresh_tree(reload);
    }
    if quiet {
        return;
    }
    match result {
        Ok(()) => {
            let picks = reload.changes.tree_picks.borrow().clone();
            let stay = match kind {
                JobKind::Compress => picks.as_slice() == [dest.as_path()],
                JobKind::Extract => {
                    picks.as_slice() == [source.as_path()] || picks.as_slice() == [dest.as_path()]
                }
            };
            if same_repo && stay {
                super::files_tree::select_tree_path(reload, &dest, false);
            }
        }
        Err(Stop::Canceled { partial_left }) => {
            let message = match (kind, partial_left) {
                (JobKind::Compress, true) => {
                    "Compression canceled. The partial file is still there."
                }
                (JobKind::Compress, false) => "Compression canceled.",
                (JobKind::Extract, true) => {
                    "Extraction canceled. The partial folder is still there."
                }
                (JobKind::Extract, false) => "Extraction canceled.",
            };
            reload.post_toast(adw::Toast::new(message));
        }
        Err(Stop::Failed {
            message,
            partial_left,
        }) => {
            let verb = match kind {
                JobKind::Compress => "compress",
                JobKind::Extract => "extract",
            };
            let toast = if partial_left {
                let noun = match kind {
                    JobKind::Compress => "file",
                    JobKind::Extract => "folder",
                };
                format!("Could not {verb}: {message}. The partial {noun} is still there.")
            } else {
                format!("Could not {verb}: {message}.")
            };
            reload.post_toast(adw::Toast::new(&toast));
        }
    }
}

fn paint(reload: &HistoryReload) {
    let (bar, card, progress) = {
        let slot = reload.changes.compress.borrow();
        let Some(live) = slot.as_ref() else {
            return;
        };
        let copied = (
            live.bar.borrow().clone(),
            live.card.borrow().clone(),
            Arc::clone(&live.progress),
        );
        copied
    };
    let snap = progress.lock().map(|snap| *snap).unwrap_or_default();
    if let Some(bar) = bar {
        match compress::bar_fraction(&snap) {
            Some(fraction) => bar.set_fraction(fraction),
            None => bar.pulse(),
        }
    }
    if let Some(card) = card {
        card.status.set_label(compress::status_label(&snap));
        card.remaining
            .set_label(&compress::eta_label(&snap, std::time::Instant::now()));
        card.read.set_label(&compress::read_label(&snap));
        card.written.set_label(&compress::written_label(&snap));
        card.ratio.set_label(&compress::ratio_share_label(&snap));
    }
}

pub(crate) fn extract(reload: &HistoryReload) {
    let Some(rel) = reload.changes.tree_menu_rel.borrow().clone() else {
        return;
    };
    extract_path(reload, &rel);
}

pub(crate) fn extract_path(reload: &HistoryReload, rel: &Path) {
    if reload.changes.compress.borrow().is_some() {
        reload.post_toast(adw::Toast::new("A zip is already being written."));
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    if let Some(block) = compress::source_block(&repo, rel) {
        let message = match block {
            compress::SourceBlock::Missing => "Could not extract: not found.",
            other => compress::source_block_toast(other),
        };
        reload.post_toast(adw::Toast::new(message));
        return;
    }
    if !compress::is_zip_name(rel) {
        reload.post_toast(adw::Toast::new("Could not extract: not a zip."));
        return;
    }
    let dest = match compress::extract_dest(&repo, rel) {
        Ok(dest) => dest,
        Err(message) => {
            reload.post_toast(adw::Toast::new(&format!("Could not extract: {message}.")));
            return;
        }
    };
    if let Err(message) = compress::prepare_extract_dir(&repo, &dest) {
        reload.post_toast(adw::Toast::new(&format!("Could not extract: {message}.")));
        return;
    }
    let source_name = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("zip")
        .to_string();
    let cancel = Arc::new(AtomicBool::new(false));
    let quiet = Arc::new(AtomicBool::new(false));
    let (tx, rx) = mpsc::channel();
    let root = repo.clone();
    let source_rel = rel.to_path_buf();
    let dest_work = dest.clone();
    let cancel_work = Arc::clone(&cancel);
    std::thread::spawn(move || {
        let result = compress::run_extract(&root, &source_rel, &dest_work, &cancel_work);
        let _ = tx.send(result);
    });
    reload.changes.compress.replace(Some(Live {
        kind: JobKind::Extract,
        repo,
        source: rel.to_path_buf(),
        dest: dest.clone(),
        source_name,
        cancel,
        quiet,
        progress: Arc::new(Mutex::new(Progress::default())),
        bar: Rc::new(RefCell::new(None)),
        card: Rc::new(RefCell::new(None)),
    }));
    super::files_tree::refresh_tree(reload);
    let reload_tick = reload.clone();
    let incoming = Rc::new(RefCell::new(Some(rx)));
    glib::timeout_add_local(Duration::from_millis(100), move || {
        let ready = {
            let mut slot = incoming.borrow_mut();
            match slot.as_ref().map(|rx| rx.try_recv()) {
                Some(Ok(result)) => {
                    slot.take();
                    Some(result)
                }
                Some(Err(TryRecvError::Disconnected)) => {
                    slot.take();
                    Some(Err(Stop::Failed {
                        message: "the extraction stopped".to_string(),
                        partial_left: true,
                    }))
                }
                _ => None,
            }
        };
        if let Some(result) = ready {
            finish(&reload_tick, result);
            return glib::ControlFlow::Break;
        }
        glib::ControlFlow::Continue
    });
}
