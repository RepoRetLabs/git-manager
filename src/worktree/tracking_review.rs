//! Review of a tracking-sync plan. Nothing here writes the index.
//!
//! Stop tracking starts checked. Start tracking starts unchecked.
//! Select all skips a secret, a key, a certificate, a file over 10 MB,
//! a build path, and an LFS add. A personal ignore rule starts unchecked.
//! Each list shows at most 500 rows. The rest still follow that section.

use std::cell::Cell;
use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;

use super::tracking_sync::{Plan, SyncPath};

pub(crate) const ROW_CAP: usize = 500;
pub(crate) const FILTER_AT: usize = 50;
pub(crate) const HUGE_BYTES: u64 = 10 * 1024 * 1024;
pub(crate) const WHOLE_REPO: &str = "These rules cover the whole repository";
pub(crate) const PUSH_BODY: &str = "Untracked files stay on disk. After you commit and push, they disappear for everyone else on their next pull.";
pub(crate) const EMPTY_BODY: &str = "Tracking already matches the ignore rules.";
pub(crate) const MACHINE_NOTE: &str = "Only your machine ignores this";
pub(crate) const LFS_NOTE: &str = "LFS file: add with git lfs";

const BUILD_DIRS: &[&str] = &[
    "target",
    "node_modules",
    "dist",
    "build",
    "out",
    "__pycache__",
    ".next",
    ".nuxt",
    "coverage",
    ".gradle",
];

/// Which list a row belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    Untrack,
    Add,
}

/// How paths past the row cap follow the section.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Rest {
    /// The hidden paths stay out.
    None,
    /// Hidden paths use the section's starting checks.
    Default,
    /// Hidden paths use Select all.
    Bulk,
}

/// One path in the review, visible or past the cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewRow {
    pub(crate) rel: String,
    pub(crate) source: String,
    pub(crate) note: String,
    pub(crate) warn: bool,
    pub(crate) lfs: bool,
    pub(crate) machine: bool,
    pub(crate) checked: bool,
}

/// One side of the review.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct SectionModel {
    pub(crate) kind: Kind,
    pub(crate) title: String,
    pub(crate) rows: Vec<ReviewRow>,
    pub(crate) hidden: Vec<ReviewRow>,
    pub(crate) rest: Rest,
}

/// Both sides. Built on the compare worker. The dialog only paints it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ReviewModel {
    pub(crate) untrack: SectionModel,
    pub(crate) add: SectionModel,
}

impl ReviewModel {
    #[must_use]
    pub(crate) fn is_empty(&self) -> bool {
        self.untrack.total() == 0 && self.add.total() == 0
    }

    #[must_use]
    pub(crate) fn body(&self) -> &'static str {
        if self.is_empty() {
            EMPTY_BODY
        } else {
            PUSH_BODY
        }
    }
}

impl SectionModel {
    #[must_use]
    pub(crate) fn total(&self) -> usize {
        self.rows.len().saturating_add(self.hidden.len())
    }

    #[must_use]
    pub(crate) fn show_filter(&self) -> bool {
        self.total() > FILTER_AT
    }
}

/// Turn a plan into the two lists. `workdir` is only for file size and kind.
#[must_use]
pub(crate) fn from_plan(plan: &Plan, workdir: &Path) -> ReviewModel {
    ReviewModel {
        untrack: section_from(Kind::Untrack, &plan.untrack, workdir),
        add: section_from(Kind::Add, &plan.add, workdir),
    }
}

/// Paths this section would write, including the hidden rest.
#[must_use]
#[cfg(test)]
pub(crate) fn chosen_rels(section: &SectionModel) -> Vec<String> {
    let mut out = Vec::new();
    for row in &section.rows {
        if row.checked {
            out.push(row.rel.clone());
        }
    }
    for row in &section.hidden {
        if take_hidden(section.kind, section.rest, row) {
            out.push(row.rel.clone());
        }
    }
    out
}

/// Check every row Select all is allowed to check. Warnings and LFS adds stay off.
#[cfg(test)]
pub(crate) fn select_all(section: &mut SectionModel) {
    section.rest = Rest::Bulk;
    for row in &mut section.rows {
        row.checked = bulk_checks(section.kind, row);
    }
}

/// Label under a capped list. `None` when every path is on screen.
#[must_use]
pub(crate) fn more_label(hidden: usize) -> Option<String> {
    if hidden == 0 {
        None
    } else {
        Some(format!("and {hidden} more"))
    }
}

/// Worktree path from a `/`-separated relative path. A symlink is not opened.
#[must_use]
pub(crate) fn rel_path(rel: &str) -> PathBuf {
    let mut path = PathBuf::new();
    for part in rel.split('/') {
        if !part.is_empty() && part != "." {
            path.push(part);
        }
    }
    path
}

fn section_from(kind: Kind, paths: &[SyncPath], workdir: &Path) -> SectionModel {
    let mut rows = Vec::new();
    let mut hidden = Vec::new();
    for (index, path) in paths.iter().enumerate() {
        let row = review_row(kind, path, workdir);
        if index < ROW_CAP {
            rows.push(row);
        } else {
            hidden.push(row);
        }
    }
    let rest = if kind == Kind::Untrack && !paths.is_empty() {
        Rest::Default
    } else {
        Rest::None
    };
    SectionModel {
        kind,
        title: section_title(kind, paths.len()),
        rows,
        hidden,
        rest,
    }
}

fn section_title(kind: Kind, total: usize) -> String {
    match kind {
        Kind::Untrack => format!("Stop tracking ({total}) — files stay on disk"),
        Kind::Add => format!("Start tracking ({total})"),
    }
}

fn review_row(kind: Kind, path: &SyncPath, workdir: &Path) -> ReviewRow {
    let source = path
        .source
        .as_ref()
        .map(|hit| hit.source.label())
        .unwrap_or_default();
    let machine = kind == Kind::Untrack
        && path
            .source
            .as_ref()
            .is_some_and(|hit| hit.source.this_machine_only());
    let (warn, warn_note) = if kind == Kind::Add {
        add_warning(&path.rel, workdir)
    } else {
        (false, String::new())
    };
    let note = join_notes(warn_note, kind == Kind::Add && path.lfs, machine);
    let mut row = ReviewRow {
        rel: path.rel.clone(),
        source,
        note,
        warn,
        lfs: path.lfs,
        machine,
        checked: false,
    };
    row.checked = default_checks(kind, &row);
    row
}

fn join_notes(warn_note: String, lfs: bool, machine: bool) -> String {
    let mut note = warn_note;
    if lfs {
        push_note(&mut note, LFS_NOTE);
    }
    if machine {
        push_note(&mut note, MACHINE_NOTE);
    }
    note
}

fn push_note(note: &mut String, extra: &str) {
    if !note.is_empty() {
        note.push('\n');
    }
    note.push_str(extra);
}

fn default_checks(kind: Kind, row: &ReviewRow) -> bool {
    kind == Kind::Untrack && !row.machine
}

fn bulk_checks(kind: Kind, row: &ReviewRow) -> bool {
    if row.warn {
        return false;
    }
    !(kind == Kind::Add && row.lfs)
}

fn take_hidden(kind: Kind, rest: Rest, row: &ReviewRow) -> bool {
    match rest {
        Rest::None => false,
        Rest::Default => default_checks(kind, row),
        Rest::Bulk => bulk_checks(kind, row),
    }
}

fn add_warning(rel: &str, workdir: &Path) -> (bool, String) {
    let name = rel.rsplit('/').next().unwrap_or(rel);
    if let Some(note) = secret_note(name) {
        return (true, note.to_string());
    }
    let abs = workdir.join(rel_path(rel));
    let meta = std::fs::symlink_metadata(&abs).ok();
    if meta
        .as_ref()
        .is_some_and(|info| info.file_type().is_file() && info.len() > HUGE_BYTES)
    {
        return (true, "Larger than 10 MB".to_string());
    }
    let is_dir = meta.as_ref().is_some_and(|info| info.file_type().is_dir());
    if build_dir(rel, is_dir) {
        return (true, "Build output".to_string());
    }
    (false, String::new())
}

fn secret_note(name: &str) -> Option<&'static str> {
    let lower = name.to_ascii_lowercase();
    if lower.starts_with(".env") {
        return Some(".env file");
    }
    if lower.starts_with("id_rsa") || lower.ends_with(".pem") || lower.ends_with(".key") {
        return Some("Private key");
    }
    if lower.ends_with(".p12") {
        return Some("Certificate");
    }
    None
}

fn build_dir(rel: &str, is_dir: bool) -> bool {
    let parts: Vec<&str> = rel.split('/').filter(|part| !part.is_empty()).collect();
    let Some(last) = parts.len().checked_sub(1) else {
        return false;
    };
    parts.iter().enumerate().any(|(index, part)| {
        if !is_build_name(part) {
            return false;
        }
        index < last || is_dir
    })
}

fn is_build_name(part: &str) -> bool {
    let lower = part.to_ascii_lowercase();
    BUILD_DIRS.iter().any(|name| *name == lower)
}

/// Widgets for one open review. Apply reads the checks. It does not edit a file.
pub(crate) struct ReviewDialog {
    pub(crate) dialog: adw::Dialog,
    #[cfg_attr(not(test), allow(dead_code))] // tests read the subtitle
    pub(crate) titles: adw::WindowTitle,
    #[cfg_attr(not(test), allow(dead_code))] // tests read the body
    pub(crate) body: gtk::Label,
    #[cfg_attr(not(test), allow(dead_code))] // tests read each row
    pub(crate) rows: Vec<(String, gtk::CheckButton)>,
    #[cfg_attr(not(test), allow(dead_code))] // tests press Select all
    pub(crate) add_select_all: gtk::Button,
    pub(crate) cancel: gtk::Button,
    pub(crate) apply_btn: gtk::Button,
    collect: Rc<dyn Fn() -> (Vec<PathBuf>, Vec<PathBuf>)>,
}

impl ReviewDialog {
    #[must_use]
    pub(crate) fn collect(&self) -> (Vec<PathBuf>, Vec<PathBuf>) {
        (self.collect)()
    }
}

#[must_use]
pub(crate) fn build_dialog(model: &ReviewModel) -> ReviewDialog {
    let titles = adw::WindowTitle::new("Sync tracking", WHOLE_REPO);
    let header = adw::HeaderBar::new();
    header.set_title_widget(Some(&titles));
    header.set_show_start_title_buttons(false);
    header.set_show_end_title_buttons(true);
    let body = gtk::Label::builder()
        .label(model.body())
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .build();
    let untrack = build_section(&model.untrack);
    let add = build_section(&model.add);
    let empty = model.is_empty();
    untrack.widget.set_visible(!empty);
    add.widget.set_visible(!empty);
    let sections = gtk::Box::new(gtk::Orientation::Vertical, 12);
    sections.append(&untrack.widget);
    sections.append(&add.widget);
    let scroll = gtk::ScrolledWindow::builder()
        .child(&sections)
        .propagate_natural_height(true)
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    scroll.set_min_content_height(80);
    scroll.set_max_content_height(360);
    scroll.set_visible(!empty);
    let cancel = gtk::Button::with_label("Cancel");
    let apply_btn = gtk::Button::with_label("Apply");
    apply_btn.add_css_class("suggested-action");
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.set_halign(gtk::Align::End);
    buttons.append(&cancel);
    buttons.append(&apply_btn);
    let content = gtk::Box::new(gtk::Orientation::Vertical, 12);
    content.set_margin_start(16);
    content.set_margin_end(16);
    content.set_margin_top(12);
    content.set_margin_bottom(16);
    content.append(&body);
    content.append(&scroll);
    content.append(&buttons);
    let view = adw::ToolbarView::new();
    view.add_top_bar(&header);
    view.set_content(Some(&content));
    let dialog = adw::Dialog::builder()
        .title("Sync tracking")
        .content_width(520)
        .follows_content_size(true)
        .child(&view)
        .build();
    dialog.set_default_widget(Some(&cancel));
    let untrack_live = untrack.live;
    let add_live = add.live;
    refresh_apply(&apply_btn, &untrack_live, &add_live);
    wire_apply_refresh(&apply_btn, &untrack_live, &add_live);
    let collect = Rc::new(move || (collect_live(&untrack_live), collect_live(&add_live)));
    let mut rows = untrack.rows;
    rows.extend(add.rows);
    ReviewDialog {
        dialog,
        titles,
        body,
        rows,
        add_select_all: add.select_all,
        cancel,
        apply_btn,
        collect,
    }
}

struct SectionWidgets {
    widget: gtk::Box,
    rows: Vec<(String, gtk::CheckButton)>,
    select_all: gtk::Button,
    live: Rc<LiveSection>,
}

struct LiveSection {
    kind: Kind,
    rows: Vec<LiveRow>,
    hidden: Vec<ReviewRow>,
    rest: Cell<Rest>,
}

struct LiveRow {
    rel: String,
    check: gtk::CheckButton,
    warn: bool,
    lfs: bool,
    machine: bool,
}

fn build_section(model: &SectionModel) -> SectionWidgets {
    let header = gtk::CheckButton::with_label(&model.title);
    header.set_active(model.rest != Rest::None);
    header.set_hexpand(true);
    let select_all = gtk::Button::with_label("Select all");
    select_all.set_sensitive(model.total() > 0);
    let head = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    head.append(&header);
    head.append(&select_all);
    let list = gtk::Box::new(gtk::Orientation::Vertical, 4);
    list.set_margin_start(8);
    let mut row_widgets = Vec::new();
    let mut live_rows = Vec::new();
    for row in &model.rows {
        let check = row_check(row);
        list.append(&check);
        row_widgets.push((row.rel.clone(), check.clone()));
        live_rows.push(LiveRow {
            rel: row.rel.clone(),
            check,
            warn: row.warn,
            lfs: row.lfs,
            machine: row.machine,
        });
    }
    if let Some(text) = more_label(model.hidden.len()) {
        let more = gtk::Label::builder()
            .label(&text)
            .xalign(0.0)
            .css_classes(["dim-label"])
            .build();
        list.append(&more);
    }
    let filter = gtk::SearchEntry::builder()
        .placeholder_text("Filter")
        .visible(model.show_filter())
        .build();
    let filter_rows = row_widgets.clone();
    filter.connect_search_changed(move |entry| {
        let query = entry.text().to_lowercase();
        for (rel, check) in &filter_rows {
            let show = query.is_empty() || rel.to_lowercase().contains(&query);
            check.set_visible(show);
        }
    });
    let widget = gtk::Box::new(gtk::Orientation::Vertical, 6);
    widget.append(&head);
    widget.append(&filter);
    widget.append(&list);
    let live = Rc::new(LiveSection {
        kind: model.kind,
        rows: live_rows,
        hidden: model.hidden.clone(),
        rest: Cell::new(model.rest),
    });
    wire_section(&header, &select_all, &live);
    SectionWidgets {
        widget,
        rows: row_widgets,
        select_all,
        live,
    }
}

fn row_check(row: &ReviewRow) -> gtk::CheckButton {
    let path = gtk::Label::builder()
        .label(&row.rel)
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .hexpand(true)
        .xalign(0.0)
        .tooltip_text(&row.rel)
        .build();
    let line = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    line.append(&path);
    if row.warn {
        let icon = gtk::Image::from_icon_name("dialog-warning-symbolic");
        icon.set_tooltip_text(Some(&row.note));
        line.append(&icon);
    }
    if !row.source.is_empty() {
        let source = gtk::Label::builder()
            .label(&row.source)
            .css_classes(["caption", "dim-label"])
            .halign(gtk::Align::End)
            .build();
        line.append(&source);
    }
    let text = gtk::Box::new(gtk::Orientation::Vertical, 2);
    text.set_hexpand(true);
    text.append(&line);
    if !row.note.is_empty() {
        let note = gtk::Label::builder()
            .label(&row.note)
            .wrap(true)
            .wrap_mode(gtk::pango::WrapMode::WordChar)
            .xalign(0.0)
            .css_classes(["caption", "dim-label"])
            .build();
        text.append(&note);
    }
    let check = gtk::CheckButton::new();
    check.set_active(row.checked);
    check.set_child(Some(&text));
    check
}

fn wire_section(header: &gtk::CheckButton, select_all: &gtk::Button, live: &Rc<LiveSection>) {
    let guard = Rc::new(Cell::new(false));
    let header_live = Rc::clone(live);
    let header_guard = Rc::clone(&guard);
    let header_btn = header.clone();
    header.connect_toggled(move |check| {
        if header_guard.get() {
            return;
        }
        let rest = if check.is_active() {
            match header_live.kind {
                Kind::Untrack => Rest::Default,
                Kind::Add => Rest::Bulk,
            }
        } else {
            Rest::None
        };
        paint_checks(&header_guard, &header_btn, &header_live, rest);
    });
    let select_live = Rc::clone(live);
    let select_guard = guard;
    let select_header = header.clone();
    select_all.connect_clicked(move |_| {
        paint_checks(&select_guard, &select_header, &select_live, Rest::Bulk);
    });
}

fn paint_checks(guard: &Cell<bool>, header: &gtk::CheckButton, live: &LiveSection, rest: Rest) {
    guard.set(true);
    live.rest.set(rest);
    header.set_active(rest != Rest::None);
    for row in &live.rows {
        let flags = ReviewRow {
            rel: row.rel.clone(),
            source: String::new(),
            note: String::new(),
            warn: row.warn,
            lfs: row.lfs,
            machine: row.machine,
            checked: false,
        };
        let on = match rest {
            Rest::None => false,
            Rest::Default => default_checks(live.kind, &flags),
            Rest::Bulk => bulk_checks(live.kind, &flags),
        };
        row.check.set_active(on);
    }
    guard.set(false);
}

fn collect_live(live: &LiveSection) -> Vec<PathBuf> {
    let mut out = Vec::new();
    for row in &live.rows {
        if row.check.is_active() {
            out.push(rel_path(&row.rel));
        }
    }
    let rest = live.rest.get();
    for row in &live.hidden {
        if take_hidden(live.kind, rest, row) {
            out.push(rel_path(&row.rel));
        }
    }
    out
}

fn refresh_apply(apply_btn: &gtk::Button, untrack: &LiveSection, add: &LiveSection) {
    let any = !collect_live(untrack).is_empty() || !collect_live(add).is_empty();
    apply_btn.set_sensitive(any);
}

fn wire_apply_refresh(apply_btn: &gtk::Button, untrack: &Rc<LiveSection>, add: &Rc<LiveSection>) {
    for live in [Rc::clone(untrack), Rc::clone(add)] {
        for row in &live.rows {
            let apply = apply_btn.clone();
            let untrack = Rc::clone(untrack);
            let add = Rc::clone(add);
            row.check
                .connect_toggled(move |_| refresh_apply(&apply, &untrack, &add));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worktree::ignore::{IgnoreMatch, IgnoreMatchSource};
    use crate::worktree::tracking_sync::SyncPath;

    fn path_row(rel: &str, source: Option<IgnoreMatch>, lfs: bool) -> SyncPath {
        SyncPath {
            rel: rel.to_string(),
            source,
            lfs,
        }
    }

    fn gitignore(line: u32) -> IgnoreMatch {
        IgnoreMatch {
            ignored: true,
            source: IgnoreMatchSource::Gitignore {
                dir: String::new(),
                line,
            },
        }
    }

    #[test]
    fn defaults_warnings_and_personal_rules() {
        let mut plan = Plan::default();
        plan.untrack
            .push(path_row("keep.txt", Some(gitignore(12)), false));
        plan.untrack.push(path_row(
            "notes.log",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::Global,
            }),
            false,
        ));
        plan.untrack.push(path_row(
            "local.tmp",
            Some(IgnoreMatch {
                ignored: true,
                source: IgnoreMatchSource::InfoExclude { line: 3 },
            }),
            false,
        ));
        plan.add.push(path_row("new.txt", None, false));
        plan.add.push(path_row(".env", None, false));
        plan.add.push(path_row(".env.local", None, false));
        plan.add.push(path_row("id_rsa", None, false));
        plan.add.push(path_row("server.pem", None, false));
        plan.add.push(path_row("token.key", None, false));
        plan.add.push(path_row("store.p12", None, false));
        plan.add.push(path_row("target/app.o", None, false));
        plan.add.push(path_row("build", None, false));
        plan.add.push(path_row("pic.bin", None, true));
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(
            model.untrack.title,
            "Stop tracking (3) — files stay on disk"
        );
        assert_eq!(model.add.title, "Start tracking (10)");
        assert_eq!(model.body(), PUSH_BODY);
        let keep = &model.untrack.rows[0];
        assert!(keep.checked);
        assert_eq!(keep.source, ".gitignore:12");
        assert!(!model.untrack.rows[1].checked);
        assert_eq!(model.untrack.rows[1].source, "global");
        assert!(model.untrack.rows[1].note.contains(MACHINE_NOTE));
        assert!(!model.untrack.rows[2].checked);
        assert_eq!(model.untrack.rows[2].source, "info/exclude:3");
        assert!(model.add.rows.iter().all(|row| !row.checked));
        let mut adds = model.add.clone();
        select_all(&mut adds);
        let chosen = chosen_rels(&adds);
        assert!(chosen.contains(&"new.txt".to_string()));
        assert!(!chosen.iter().any(|rel| rel == ".env"));
        assert!(!chosen.iter().any(|rel| rel == ".env.local"));
        assert!(!chosen.iter().any(|rel| rel == "id_rsa"));
        assert!(!chosen.iter().any(|rel| rel == "server.pem"));
        assert!(!chosen.iter().any(|rel| rel == "token.key"));
        assert!(!chosen.iter().any(|rel| rel == "store.p12"));
        assert!(!chosen.iter().any(|rel| rel == "target/app.o"));
        assert!(chosen.contains(&"build".to_string()), "{chosen:?}");
        assert!(!chosen.iter().any(|rel| rel == "pic.bin"));
        assert!(adds
            .rows
            .iter()
            .any(|row| row.rel == "pic.bin" && row.note.contains(LFS_NOTE)));
        let mut tracked = model.untrack.clone();
        select_all(&mut tracked);
        let tracked_rels = chosen_rels(&tracked);
        assert!(tracked_rels.contains(&"notes.log".to_string()));
    }

    #[test]
    fn cap_keeps_the_hidden_rest_and_shows_a_filter() {
        let mut plan = Plan::default();
        for index in 0..501 {
            plan.untrack.push(path_row(
                &format!("f{index:04}.txt"),
                Some(gitignore(1)),
                false,
            ));
        }
        for index in 0..51 {
            plan.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let model = from_plan(&plan, Path::new("/no/such/worktree"));
        assert_eq!(model.untrack.rows.len(), 500);
        assert_eq!(model.untrack.hidden.len(), 1);
        assert_eq!(more_label(1).as_deref(), Some("and 1 more"));
        assert!(model.untrack.show_filter());
        assert!(model.add.show_filter());
        assert_eq!(chosen_rels(&model.untrack).len(), 501);
        let mut few = Plan::default();
        for index in 0..50 {
            few.add
                .push(path_row(&format!("n{index:02}.txt"), None, false));
        }
        let few = from_plan(&few, Path::new("/no/such/worktree"));
        assert!(!few.add.show_filter());
        assert!(!few.is_empty());
        assert_eq!(
            ReviewModel {
                untrack: section_from(Kind::Untrack, &[], Path::new("/no")),
                add: section_from(Kind::Add, &[], Path::new("/no")),
            }
            .body(),
            EMPTY_BODY
        );
    }

    #[test]
    fn huge_file_warns_and_a_symlink_does_not_follow() {
        let dir = tempfile::tempdir().expect("dir");
        let huge = dir.path().join("blob.bin");
        let file = std::fs::File::create(&huge).expect("blob");
        file.set_len(HUGE_BYTES + 1).expect("len");
        drop(file);
        let mut plan = Plan::default();
        plan.add.push(path_row("blob.bin", None, false));
        let model = from_plan(&plan, dir.path());
        assert!(model.add.rows[0].warn);
        assert!(model.add.rows[0].note.contains("Larger than 10 MB"));
        assert!(!bulk_checks(Kind::Add, &model.add.rows[0]));

        #[cfg(unix)]
        {
            let link = dir.path().join("link.bin");
            std::os::unix::fs::symlink(&huge, &link).expect("link");
            let mut linked = Plan::default();
            linked.add.push(path_row("link.bin", None, false));
            let linked = from_plan(&linked, dir.path());
            assert!(
                !linked.add.rows[0].warn,
                "a symlink is the link, not the file it names"
            );
        }
    }

    #[test]
    fn nested_gitignore_source_uses_its_directory() {
        let source = IgnoreMatchSource::Gitignore {
            dir: "nested".to_string(),
            line: 4,
        };
        assert_eq!(source.label(), "nested/.gitignore:4");
    }
}
