//! Editor window shell: raised toolbar, primary menu, toasts, fullscreen.
//!
//! Local repository open (folder picker / HANDLES_OPEN, including gitdir).
//! Expanding a commit
//! lists changed files, the message, and Restore. Selecting a History or
//! Commits file shows before/after SourceViews. The Repository tab opens an
//! editable single-pane worktree file (Find/Replace, Save and Discard icons).

use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant, SystemTime};

use adw::prelude::*;
use gtk::gdk::prelude::SurfaceExt;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::glib::prelude::{IsA, StaticType, ToValue};
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, EditableExt, EventControllerExt, GestureExt, LayoutManagerExt,
    ObjectExt, SettingsExt, TextBufferExt, TextTagExt, TextViewExt, WidgetExt,
};
use gtk::subclass::prelude::ObjectSubclassIsExt;
use sourceview5::prelude::BufferExt;
use vte4::prelude::TerminalExt;

use crate::chrome;
use crate::editor;
use crate::git::{self, AlignKind, BranchInfo, CommitFile, CommitInfo, FileSides};
use crate::github::{self, TokenStore};
use crate::library;
use crate::pane::{self, ToolsPaneMode};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::recents;
use crate::terminal;
use crate::workdir;

/// Last item in the Git History branch dropdown. Not a git ref.
const VIEW_ALL_LABEL: &str = "View all";
/// Path button width. Fits “Select a repository” with ellipsis.
const PATH_BUTTON_WIDTH_PX: i32 = 240;
/// Overlay ring on the path button while no repository is open.
const PATH_BUTTON_HINT_CLASS: &str = "header-repo-path-hint-ring";
const PATH_HINT_OPACITY_DIM: f64 = 0.32;
const PATH_HINT_OPACITY_BRIGHT: f64 = 1.0;
/// Half-cycle duration. 1800ms is 50% slower than the first 900ms pulse.
const PATH_HINT_PULSE_MS: u32 = 1800;
/// Ctrl+O overlay list. Wider than the title; centered under it.
const PICKER_DROPDOWN_WIDTH_PX: i32 = 400;
/// OverlaySplitView sidebar — History and Changes share this (work-v2).
const SIDEBAR_MIN: f64 = 240.0;
const SIDEBAR_MAX: f64 = 300.0;
const SIDEBAR_FRACTION: f64 = 0.27;
/// Compact file / collapsed-commit row. Used when the allocated height is
/// an expanded expander (too tall) or not mapped yet.
const SIDEBAR_ROW_PX: i32 = 36;
/// Page Up/Down step when the viewport height is not usable.
const SIDEBAR_PAGE_FALLBACK: i32 = 8;
/// Commit comment starts at one line and grows until this cap.
const COMPOSER_BODY_MIN_PX: i32 = 28;
const COMPOSER_BODY_MAX_PX: i32 = 132;
const PICKER_EDGE_MARGIN_PX: i32 = 16;
/// List tucks this many pixels under the path button so the join has no seam.
const PICKER_JOIN_OVERLAP_PX: i32 = 1;
/// Clip-height open/close. Not a GtkRevealer (that fought overlay sizing).
const PICKER_ANIM_MS: u32 = 220;
/// Windows-style prefix jump in the repository list.
const PICKER_TYPEAHEAD_MS: u128 = 1000;
use crate::identity::{APP_ID, APP_NAME};
use crate::settings::{
    self, KEY_LINE_CHANGE_ONLY, KEY_PROJECTS_FOLDER, KEY_SHOW_LINE_NUMBERS, KEY_STYLE_VARIANT,
    KEY_WRAP_TEXT,
};
use crate::theme;

/// Allocates the Before|After grid to the clip size and translates it for the
/// Tools overlay slide. GtkFixed + size-request left the grid at natural size
/// (tiny frames) until the pane opened.
mod preview_slide_layout {
    use std::cell::Cell;

    use gtk::glib;
    use gtk::graphene;
    use gtk::gsk;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use crate::pane;

    #[derive(Default)]
    pub struct PreviewSlideLayout {
        pub progress: Cell<f64>,
        /// Empty StatusPage: shrink the child into the remaining overlay space
        /// so its contents recenter. Before|After uses a full-width translate.
        pub inset: Cell<bool>,
        /// When false, allocate only at rest (0 / 1 / 2) so SourceView wrap
        /// does not reflow every spring frame.
        pub live: Cell<bool>,
        pub layout_progress: Cell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for PreviewSlideLayout {
        const NAME: &'static str = "GitManagerPreviewSlideLayout";
        type Type = super::PreviewSlideLayout;
        type ParentType = gtk::LayoutManager;
    }

    impl ObjectImpl for PreviewSlideLayout {}

    impl LayoutManagerImpl for PreviewSlideLayout {
        fn measure(
            &self,
            widget: &gtk::Widget,
            orientation: gtk::Orientation,
            for_size: i32,
        ) -> (i32, i32, i32, i32) {
            widget
                .first_child()
                .map(|child| child.measure(orientation, for_size))
                .unwrap_or((0, 0, -1, -1))
        }

        fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
            let Some(child) = widget.first_child() else {
                return;
            };
            if !child.should_layout() {
                return;
            }
            if self.inset.get() {
                let inset = pane::tools_empty_inset(self.layout_progress.get(), width);
                let child_w = (width - inset).max(1);
                let x = if widget.direction() == gtk::TextDirection::Rtl {
                    inset as f32
                } else {
                    0.0
                };
                let transform = if x.abs() < 0.5 {
                    None
                } else {
                    Some(gsk::Transform::new().translate(&graphene::Point::new(x, 0.0)))
                };
                child.allocate(child_w, height, baseline, transform);
                return;
            }
            let mut x = pane::tools_preview_slide_x(self.layout_progress.get(), width);
            if widget.direction() == gtk::TextDirection::Rtl {
                x = -x;
            }
            let transform = if x.abs() < 0.5 {
                None
            } else {
                Some(gsk::Transform::new().translate(&graphene::Point::new(x as f32, 0.0)))
            };
            child.allocate(width, height, baseline, transform);
        }
    }
}

glib::wrapper! {
    pub struct PreviewSlideLayout(ObjectSubclass<preview_slide_layout::PreviewSlideLayout>)
        @extends gtk::LayoutManager;
}

impl PreviewSlideLayout {
    fn new() -> Self {
        let layout: Self = glib::Object::new();
        layout.imp().live.set(true);
        layout
    }

    fn inset() -> Self {
        let layout = Self::new();
        layout.imp().inset.set(true);
        layout
    }

    fn set_progress(&self, progress: f64) {
        let progress = progress.clamp(0.0, pane::TOOLS_SLIDE_FULL);
        let imp = self.imp();
        if pane::tools_preview_slide_settled(imp.progress.get(), progress) {
            return;
        }
        imp.progress.set(progress);
        if imp.live.get() || pane::tools_slide_progress_is_rest(progress) {
            imp.layout_progress.set(progress);
            self.layout_changed();
        }
    }
}

/// Read-only before/after SourceView pane. Buffers hold untrusted repo data.
#[derive(Clone)]
struct PreviewPane {
    stack: gtk::Stack,
    empty: adw::StatusPage,
    before_buf: sourceview5::Buffer,
    after_buf: sourceview5::Buffer,
    before_view: PreviewDiffView,
    after_view: PreviewDiffView,
    binary: adw::StatusPage,
    align: Rc<PreviewAlign>,
    opened_repo: Rc<RefCell<Option<PathBuf>>>,
    open_button: gtk::Button,
    current_path: Rc<RefCell<Option<String>>>,
    last_sides: Rc<RefCell<Option<FileSides>>>,
    line_change_only: Rc<Cell<bool>>,
    before_col: gtk::Box,
    after_col: gtk::Box,
    preview_slide: PreviewSlideLayout,
    empty_slide: PreviewSlideLayout,
    binary_slide: PreviewSlideLayout,
    preview_grid: gtk::Grid,
    after_only: Rc<Cell<bool>>,
    slide_progress: Rc<Cell<f64>>,
    slide_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    slide_gen: Rc<Cell<u32>>,
    extra_slides: Rc<RefCell<Vec<PreviewSlideLayout>>>,
    slide_clock: Rc<RefCell<Option<gtk::Widget>>>,
    slide_wrap_hold: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    slide_progress_hook: Rc<RefCell<Option<Rc<dyn Fn(f64)>>>>,
    _header_heights: gtk::SizeGroup,
}

struct PreviewAlign {
    busy: Cell<bool>,
    pending: Cell<bool>,
    /// Ignore wrap-width notifies while just-applied padding is laying out.
    settling: Cell<bool>,
    extras: RefCell<Vec<(i32, i32)>>,
    last_before_w: Cell<i32>,
    last_after_w: Cell<i32>,
    change_only: Cell<bool>,
    hunk_ends: RefCell<Vec<usize>>,
    gap_px: Cell<i32>,
    after_only: Cell<bool>,
}

impl PreviewPane {
    fn show_none(&self) {
        if self.last_sides.borrow().is_none()
            && self.current_path.borrow().is_none()
            && self.stack.visible_child_name().as_deref() == Some("none")
        {
            return;
        }
        self.before_buf.set_text("");
        self.after_buf.set_text("");
        self.current_path.borrow_mut().take();
        self.last_sides.borrow_mut().take();
        self.open_button.set_sensitive(false);
        self.align.change_only.set(false);
        self.align.hunk_ends.borrow_mut().clear();
        self.align.gap_px.set(0);
        apply_hunk_separators(&self.before_view, &self.after_view, &self.align);
        self.stack.set_visible_child_name("none");
    }

    fn show_binary(&self, path: &str) {
        self.before_buf.set_text("");
        self.after_buf.set_text("");
        self.binary
            .set_description(Some(&format!("{path} is binary and is not shown as text.")));
        self.stack.set_visible_child_name("binary");
    }

    fn show_sides(&self, sides: &FileSides) {
        *self.last_sides.borrow_mut() = Some(sides.clone());
        *self.current_path.borrow_mut() = Some(sides.path.clone());
        self.refresh_open_button();
        if sides.binary {
            self.show_binary(&sides.path);
            return;
        }
        apply_guessed_language(&self.before_buf, &self.after_buf, &sides.path);
        let aligned = git::align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
        self.before_buf.set_text(&aligned.left);
        self.after_buf.set_text(&aligned.right);
        apply_diff_tags(&self.before_buf, &aligned.left_marks);
        apply_diff_tags(&self.after_buf, &aligned.right_marks);
        let flags = git::changed_line_flags(&aligned);
        let change_only = self.line_change_only.get();
        apply_change_only_visibility(&self.before_buf, &self.after_buf, &flags, change_only);
        self.align.change_only.set(change_only);
        self.align.hunk_ends.replace(if change_only {
            git::hunk_separator_lines(&flags)
        } else {
            Vec::new()
        });
        self.align.gap_px.set(0);
        apply_hunk_separators(&self.before_view, &self.after_view, &self.align);
        self.stack.set_visible_child_name("preview");
        self.align.extras.borrow_mut().clear();
        self.align.settling.set(false);
        if !self.after_only.get() {
            schedule_preview_height_align(&self.before_view, &self.after_view, &self.align);
        }
    }

    /// History paints A/B on file click. Changes idle refresh must not
    /// `set_text` when sides are unchanged — that resets GtkTextView scroll.
    fn show_sides_if_changed(&self, sides: &FileSides) {
        if self.last_sides.borrow().as_ref() == Some(sides) {
            return;
        }
        self.show_sides(sides);
    }

    fn set_empty_copy(&self, title: &str, description: &str) {
        self.empty.set_title(title);
        self.empty.set_description(Some(description));
    }

    fn set_after_only(&self, after_only: bool) {
        if self.after_only.get() == after_only {
            return;
        }
        self.stop_preview_slide();
        self.after_only.set(after_only);
        self.align.after_only.set(after_only);
        self.preview_grid.remove(&self.after_col);
        if after_only {
            self.preview_grid.remove(&self.before_col);
            self.preview_grid.attach(&self.after_col, 0, 0, 1, 1);
            self.preview_grid.set_column_homogeneous(false);
            self.apply_preview_slide(0.0);
        } else {
            self.preview_grid.attach(&self.before_col, 0, 0, 1, 1);
            self.preview_grid.attach(&self.after_col, 1, 0, 1, 1);
            self.preview_grid.set_column_homogeneous(true);
            schedule_preview_height_align(&self.before_view, &self.after_view, &self.align);
        }
    }

    fn stop_preview_slide(&self) {
        self.slide_gen.set(self.slide_gen.get().wrapping_add(1));
        if let Some(anim) = self.slide_anim.borrow_mut().take() {
            anim.pause();
        }
        self.hold_slide_wrap(false);
    }

    fn apply_preview_slide(&self, progress: f64) {
        let progress = progress.clamp(0.0, pane::TOOLS_SLIDE_FULL);
        self.slide_progress.set(progress);
        self.preview_slide.set_progress(progress);
        self.empty_slide.set_progress(progress);
        self.binary_slide.set_progress(progress);
        for slide in self.extra_slides.borrow().iter() {
            slide.set_progress(progress);
        }
        if let Some(hook) = self.slide_progress_hook.borrow().clone() {
            hook(progress);
        }
    }

    fn add_content_slide(&self, layout: PreviewSlideLayout) {
        debug_assert_eq!(
            pane::tools_content_slide(pane::ToolsContentKind::Editor),
            pane::ToolsContentSlide::Inset
        );
        debug_assert_eq!(
            pane::tools_content_slide(pane::ToolsContentKind::GitHub),
            pane::ToolsContentSlide::Inset
        );
        debug_assert_eq!(
            pane::tools_content_slide(pane::ToolsContentKind::Wizard),
            pane::ToolsContentSlide::Inset
        );
        debug_assert_eq!(
            pane::tools_content_slide(pane::ToolsContentKind::PreviewDiff),
            pane::ToolsContentSlide::Translate
        );
        debug_assert!(pane::tools_content_slide_live(
            pane::ToolsContentKind::Editor
        ));
        debug_assert!(pane::tools_content_slide_live(
            pane::ToolsContentKind::GitHub
        ));
        debug_assert!(pane::tools_content_slide_live(
            pane::ToolsContentKind::Wizard
        ));
        debug_assert!(pane::tools_content_slide_live(
            pane::ToolsContentKind::PreviewDiff
        ));
        self.extra_slides.borrow_mut().push(layout);
    }

    fn set_slide_clock(&self, widget: gtk::Widget) {
        *self.slide_clock.borrow_mut() = Some(widget);
    }

    fn set_slide_wrap_hold(&self, hold: Rc<dyn Fn(bool)>) {
        *self.slide_wrap_hold.borrow_mut() = Some(hold);
    }

    fn set_slide_progress_hook(&self, hook: Rc<dyn Fn(f64)>) {
        *self.slide_progress_hook.borrow_mut() = Some(hook);
    }

    fn hold_slide_wrap(&self, hold: bool) {
        if let Some(cb) = self.slide_wrap_hold.borrow().clone() {
            cb(hold);
        }
    }

    fn slide_clock_widget(&self) -> gtk::Widget {
        self.slide_clock
            .borrow()
            .clone()
            .unwrap_or_else(|| self.stack.clone().upcast())
    }

    fn play_preview_slide(&self, to: f64, animate: bool) {
        let from = self.slide_progress.get();
        if pane::tools_preview_slide_settled(from, to) {
            self.apply_preview_slide(to);
            return;
        }
        self.stop_preview_slide();
        let clock = self.slide_clock_widget();
        if !animate || !clock.is_mapped() {
            self.apply_preview_slide(to);
            return;
        }
        debug_assert!(pane::tools_slide_holds_editor_wrap());
        self.hold_slide_wrap(true);
        let preview = self.clone();
        let target = adw::CallbackAnimationTarget::new(clone!(
            #[strong]
            preview,
            move |value| preview.apply_preview_slide(value)
        ));
        let anim = adw::SpringAnimation::new(
            &clock,
            from,
            to,
            adw::SpringParams::new(
                pane::TOOLS_SLIDE_DAMPING_RATIO,
                pane::TOOLS_SLIDE_MASS,
                pane::TOOLS_SLIDE_STIFFNESS,
            ),
            target,
        );
        anim.set_clamp(to < 0.5);
        let gen = self.slide_gen.get();
        anim.connect_done(clone!(
            #[strong]
            preview,
            move |_| {
                if preview.slide_gen.get() != gen {
                    return;
                }
                preview.slide_anim.borrow_mut().take();
                preview.apply_preview_slide(to);
                preview.hold_slide_wrap(false);
            }
        ));
        *self.slide_anim.borrow_mut() = Some(anim.clone());
        anim.play();
    }

    fn refresh_open_button(&self) {
        let ok = match (
            self.opened_repo.borrow().as_ref(),
            self.current_path.borrow().as_deref(),
        ) {
            (Some(repo), Some(rel)) => worktree_file_to_open(repo, rel).is_some(),
            _ => false,
        };
        self.open_button.set_sensitive(ok);
    }
}

fn apply_guessed_language(before: &sourceview5::Buffer, after: &sourceview5::Buffer, path: &str) {
    let language =
        sourceview5::LanguageManager::default().guess_language(Some(Path::new(path)), None);
    before.set_language(language.as_ref());
    after.set_language(language.as_ref());
}

/// Keyboard place in the History accordion: a commit, or a file under it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
struct HistoryCursor {
    commit: usize,
    file: Option<usize>,
}

/// Widgets needed to reload history after Restore or a branch change.
#[derive(Clone)]
struct HistoryReload {
    list: gtk::ListBox,
    stack: gtk::Stack,
    overlay: adw::ToastOverlay,
    path_label: gtk::Label,
    path_button: gtk::ToggleButton,
    path_hint: gtk::Box,
    path_hint_anim: adw::TimedAnimation,
    picker_host: gtk::Overlay,
    picker_panel: gtk::Box,
    picker_scroll: gtk::ScrolledWindow,
    picker_open: Rc<Cell<bool>>,
    /// Keyboard cursor in the overlay list. Overlay `grab_focus` is not
    /// reliable, so arrows must not depend on GTK focus.
    picker_nav_cursor: Rc<Cell<Option<usize>>>,
    picker_typeahead: Rc<RefCell<String>>,
    picker_typeahead_at: Rc<Cell<Option<Instant>>>,
    /// Cached overlay allocation `(x, y, width, height)` in host space.
    /// `get-child-position` must only read this — never `compute_bounds`.
    picker_alloc: Rc<Cell<Option<(i32, i32, i32, i32)>>>,
    picker_target_h: Rc<Cell<i32>>,
    picker_anim: Rc<RefCell<Option<adw::TimedAnimation>>>,
    picker_anim_gen: Rc<Cell<u32>>,
    recent_menu: gio::Menu,
    account_menu: gio::Menu,
    github_sign_in_busy: Rc<Cell<bool>>,
    library_list: gtk::ListBox,
    library_github: gtk::ListBox,
    library_github_items: gtk::ListBox,
    library_github_heading: gtk::Label,
    library_folders: gtk::ListBox,
    library_folders_heading: gtk::Label,
    library_choose: gtk::Button,
    library_empty: gtk::Label,
    library_monitors: Rc<RefCell<Vec<gio::FileMonitor>>>,
    library_hint_debounce: Rc<RefCell<Option<glib::SourceId>>>,
    library_hints: Rc<RefCell<Vec<(PathBuf, gtk::Label)>>>,
    library_session_dots: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>,
    library_github_marks: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>,
    github_picker_loaded: Rc<Cell<bool>>,
    settings: Option<gio::Settings>,
    opened_repo: Rc<RefCell<Option<PathBuf>>>,
    stored: Rc<RefCell<Vec<CommitInfo>>>,
    expanders: Rc<RefCell<Vec<adw::ExpanderRow>>>,
    preview: PreviewPane,
    editor: editor::EditorPane,
    selected_file: Rc<RefCell<Option<gtk::ListBoxRow>>>,
    /// Last History keyboard place. Kept after Escape so arrows continue
    /// from here instead of jumping to the first or last commit.
    history_cursor: Rc<Cell<Option<HistoryCursor>>>,
    branches: gtk::DropDown,
    selected_branch: Rc<RefCell<Option<String>>>,
    ignore_branch: Rc<Cell<bool>>,
    changes: ChangesPane,
    conflicts: ConflictsPane,
    split: adw::OverlaySplitView,
    tools_split: adw::OverlaySplitView,
    tools_mode: Rc<Cell<ToolsPaneMode>>,
    tools_tabs: adw::TabView,
    tools_park: adw::TabView,
    tools_tab_serial: Rc<Cell<u32>>,
    tools_repo_last: Rc<RefCell<HashMap<PathBuf, u32>>>,
    tools_ignore_tabs: Rc<Cell<bool>>,
    tools_live_pty: Rc<Cell<u32>>,
    new_tools_tab: gio::SimpleAction,
    tools_sessions: gtk::Button,
    tools_sessions_menu: gtk::MenuButton,
    tools_sessions_stack: gtk::Stack,
    tools_sessions_list: gtk::ListBox,
    cycle_tools_session: gio::SimpleAction,
    tools_active: Rc<RefCell<HashSet<u32>>>,
    tools_toggle: gtk::ToggleButton,
    tools_full: gtk::ToggleButton,
    tools_expanded: Rc<Cell<bool>>,
    toggle_tools: gio::SimpleAction,
    ignore_tools: Rc<Cell<bool>>,
    tools_extent_sig: Rc<Cell<u64>>,
    tools_width_tick: Rc<Cell<bool>>,
    sidebar_stack: gtk::Stack,
    content_host: gtk::Stack,
    sidebar_mode: Rc<Cell<git::SidebarMode>>,
    changes_pending: gtk::Image,
    history_toggle: gtk::ToggleButton,
    toggle_history: gio::SimpleAction,
    show_changes: gio::SimpleAction,
    show_history: gio::SimpleAction,
    show_github: gio::SimpleAction,
    github_open_repo: gio::SimpleAction,
    github_compare: gio::SimpleAction,
    github_new_pr: gio::SimpleAction,
    github_refresh_repos: gio::SimpleAction,
    github_create_repo: gio::SimpleAction,
    github_refresh_pulls: gio::SimpleAction,
    github_refresh_issues: gio::SimpleAction,
    github_open_pull: gio::SimpleAction,
    github_repos: Rc<RefCell<Vec<github::GithubRemoteRepo>>>,
    github_installation_count: Rc<Cell<usize>>,
    github_pulls: Rc<RefCell<Vec<github::GithubPull>>>,
    github_pulls_loaded: Rc<Cell<bool>>,
    github_pulls_repo: Rc<RefCell<Option<String>>>,
    github_selected_pull: Rc<RefCell<Option<github::GithubPull>>>,
    github_issues: Rc<RefCell<Vec<github::GithubIssue>>>,
    github_issues_loaded: Rc<Cell<bool>>,
    github_issues_repo: Rc<RefCell<Option<String>>>,
    github_selected_issue: Rc<RefCell<Option<github::GithubIssue>>>,
    sidebar_up: gio::SimpleAction,
    sidebar_down: gio::SimpleAction,
    to_changes: gtk::Button,
    github_to_changes: gtk::Button,
    github_home: GitHubHomePane,
    history_on_switcher: Rc<Cell<bool>>,
    /// Set when Enter on the History switcher opens History so the next
    /// Down selects the first commit instead of continuing a leftover cursor.
    history_nav_fresh: Rc<Cell<bool>>,
    commit_action: gio::SimpleAction,
    stage_all_action: gio::SimpleAction,
    unstage_all_action: gio::SimpleAction,
    fetch: gio::SimpleAction,
    push: gio::SimpleAction,
    close_repository: gio::SimpleAction,
    save_file: gio::SimpleAction,
    leave_prompt: Rc<Cell<bool>>,
    monitors: Rc<RefCell<Vec<gio::FileMonitor>>>,
    debounce: Rc<RefCell<Option<glib::SourceId>>>,
    refreshing: Rc<Cell<bool>>,
    refresh_pending: Rc<Cell<bool>>,
}

/// GitHub workspace home: local login + remotes + browser Open/Compare/PR + clone list.
#[derive(Clone)]
struct GitHubHomePane {
    content: adw::StatusPage,
    sidebar: gtk::Box,
    sign_in: gtk::Button,
    login_label: gtk::Label,
    repo_label: gtk::Label,
    open_repo: gtk::Button,
    compare: gtk::Button,
    new_pr: gtk::Button,
    refresh_repos: gtk::Button,
    create_repo: gtk::Button,
    repos_heading: gtk::Label,
    repos_empty: gtk::Label,
    repos_list: gtk::ListBox,
    refresh_pulls: gtk::Button,
    open_pull: gtk::Button,
    pulls_heading: gtk::Button,
    pulls_empty: gtk::Label,
    pulls_list: gtk::ListBox,
    refresh_issues: gtk::Button,
    issues_heading: gtk::Button,
    issues_empty: gtk::Label,
    issues_list: gtk::ListBox,
}

/// Conflicts helper under Changes: remaining paths + ours/theirs/result.
#[derive(Clone)]
struct ConflictsPane {
    lists: adw::ToolbarView,
    heading: gtk::Label,
    list: gtk::ListBox,
    editor_stack: gtk::Stack,
    ours_buf: sourceview5::Buffer,
    theirs_buf: sourceview5::Buffer,
    result_buf: sourceview5::Buffer,
    use_ours: gtk::Button,
    use_theirs: gtk::Button,
    write: gtk::Button,
    current: Rc<RefCell<Option<String>>>,
    last_sides: Rc<RefCell<Option<git::ConflictSides>>>,
    to_github: gtk::Button,
}

/// Changes mode: status lists + commit composer.
#[derive(Clone)]
struct ChangesPane {
    stack: gtk::Stack,
    lists: adw::ToolbarView,
    unstaged: gtk::ListBox,
    staged: gtk::ListBox,
    conflicts: gtk::ListBox,
    unstaged_wrap: gtk::Box,
    staged_wrap: gtk::Box,
    conflicts_wrap: gtk::Box,
    composer: gtk::Box,
    subject: gtk::TextView,
    body: gtk::TextView,
    commit: gtk::Button,
    last: Rc<RefCell<Option<git::WorktreeStatus>>>,
    current: Rc<RefCell<Option<(String, git::StatusSide)>>>,
    /// Last Changes keyboard place. Kept after Escape so arrows continue
    /// from here instead of jumping to the first or last file.
    cursor: Rc<RefCell<Option<(String, git::StatusSide)>>>,
    to_history: gtk::Button,
    to_github: gtk::Button,
    on_switcher: Rc<Cell<bool>>,
    on_github_switcher: Rc<Cell<bool>>,
    tab: Rc<Cell<workdir::RepoTab>>,
    tab_user: Rc<Cell<bool>>,
    ignore_tab: Rc<Cell<bool>>,
    inner: gtk::Stack,
    files: gtk::ListBox,
    tab_files: gtk::ToggleButton,
    tab_commits: gtk::ToggleButton,
    tab_bar: gtk::Box,
    files_page: gtk::Box,
    new_file: gtk::Button,
    new_folder: gtk::Button,
    delete_file: gtk::Button,
    tree_paste: gio::SimpleAction,
    tree_menu: gtk::PopoverMenu,
    expanded: Rc<RefCell<HashSet<PathBuf>>>,
    tree_cursor: Rc<RefCell<Option<PathBuf>>>,
    tree_current: Rc<RefCell<Option<PathBuf>>>,
    tree_rows: Rc<RefCell<Vec<workdir::VisibleRow>>>,
    tree_filter: gtk::SearchEntry,
    tree_index: Rc<RefCell<Vec<PathBuf>>>,
    clipboard: Rc<RefCell<Vec<PathBuf>>>,
}

/// Show the application window (reuse the active window when one exists).
pub fn present(app: &adw::Application, files: &[gio::File]) {
    if let Some(existing) = app.active_window() {
        if let Ok(window) = existing.downcast::<adw::ApplicationWindow>() {
            if !files.is_empty() {
                open_files(&window, files);
            }
            window.present();
            return;
        }
    }
    spawn_window(app, files);
}

/// Primary-menu New Window (no Ctrl+N; that creates a Repository file).
pub fn open_new_window(app: &adw::Application) {
    spawn_window(app, &[]);
}

fn spawn_window(app: &adw::Application, files: &[gio::File]) {
    install_picker_css();
    let settings = settings::load();

    let library_heading = gtk::Label::builder()
        .label("Repositories")
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    let library_choose = gtk::Button::builder()
        .label("Change Repo Folder")
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build();
    let library_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_list.set_can_focus(true);
    let library_empty = gtk::Label::builder()
        .label("No Git repositories under this folder.")
        .wrap(true)
        .css_classes(["dim-label"])
        .build();
    let library_github_heading = gtk::Label::builder()
        .label("GitHub")
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    library_github_heading.set_visible(false);
    let library_github = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_github.set_can_focus(true);
    library_github.set_visible(false);
    let library_github_items = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_github_items.set_can_focus(true);
    library_github_items.set_visible(false);
    let library_folders_heading = gtk::Label::builder()
        .label("Folders")
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    library_folders_heading.set_visible(false);
    let library_folders = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    library_folders.set_can_focus(true);
    library_folders.set_visible(false);
    let library_section = gtk::Box::new(gtk::Orientation::Vertical, 6);
    library_section.set_hexpand(true);
    library_section.append(&library_heading);
    library_section.append(&library_list);
    library_section.append(&library_empty);
    library_section.append(&library_github_heading);
    library_section.append(&library_github);
    library_section.append(&library_github_items);
    library_section.append(&library_folders_heading);
    library_section.append(&library_folders);
    library_section.append(&library_choose);

    let picker_col = gtk::Box::new(gtk::Orientation::Vertical, 18);
    picker_col.set_margin_start(12);
    picker_col.set_margin_end(12);
    picker_col.set_margin_top(12);
    picker_col.set_margin_bottom(12);
    picker_col.append(&library_section);
    let picker_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .hexpand(true)
        .vexpand(true)
        .propagate_natural_width(false)
        .propagate_natural_height(true)
        .child(&picker_col)
        .build();
    let picker_panel = gtk::Box::new(gtk::Orientation::Vertical, 0);
    picker_panel.add_css_class("picker-dropdown");
    picker_panel.set_halign(gtk::Align::Start);
    picker_panel.set_valign(gtk::Align::Start);
    picker_panel.set_hexpand(false);
    picker_panel.set_vexpand(false);
    picker_panel.set_overflow(gtk::Overflow::Hidden);
    picker_panel.set_can_target(false);
    picker_panel.set_visible(false);
    picker_panel.set_can_focus(false);
    picker_panel.set_accessible_role(gtk::AccessibleRole::Group);
    picker_panel.update_relation(&[gtk::accessible::Relation::LabelledBy(&[
        library_heading.upcast_ref(),
        library_github_heading.upcast_ref(),
        library_folders_heading.upcast_ref(),
    ])]);
    picker_panel.append(&picker_scroll);
    library_heading.set_accessible_role(gtk::AccessibleRole::Heading);
    library_heading.update_property(&[gtk::accessible::Property::Level(2)]);
    library_github_heading.set_accessible_role(gtk::AccessibleRole::Heading);
    library_github_heading.update_property(&[gtk::accessible::Property::Level(2)]);
    library_folders_heading.set_accessible_role(gtk::AccessibleRole::Heading);
    library_folders_heading.update_property(&[gtk::accessible::Property::Level(2)]);
    let empty = adw::StatusPage::builder()
        .title(APP_NAME)
        .description("Use the path button or Ctrl+O to choose a repository.")
        .icon_name(format!("{APP_ID}-symbolic"))
        .build();

    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["boxed-list", "history-list"])
        .build();
    list.set_hexpand(true);
    let scrolled = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&list)
        .build();
    let changes_pending = gtk::Image::from_icon_name("media-record-symbolic");
    changes_pending.add_css_class("changes-pending-dot");
    changes_pending.set_pixel_size(8);
    changes_pending.set_visible(false);
    changes_pending.set_tooltip_text(Some("Uncommitted changes"));
    changes_pending.update_property(&[gtk::accessible::Property::Label("Uncommitted changes")]);
    let to_changes = sidebar_switcher_button(
        workdir::SWITCHER_LABEL,
        "pan-up-symbolic",
        "Show Repository",
        "<Control>Up",
        "win.show-changes",
        Some(changes_pending.upcast_ref()),
    );
    let history_page = adw::ToolbarView::new();
    history_page.add_top_bar(&to_changes);
    history_page.set_content(Some(&scrolled));
    let branch_dropdown = gtk::DropDown::builder()
        .model(&gtk::StringList::new(&[]))
        .enable_search(true)
        .valign(gtk::Align::Center)
        .hexpand(false)
        .visible(false)
        .tooltip_text("Local branches")
        .css_classes(["history-branch"])
        .build();
    branch_dropdown.update_property(&[gtk::accessible::Property::Label("Local branches")]);

    let github_to_changes = sidebar_switcher_button(
        workdir::SWITCHER_LABEL,
        "pan-down-symbolic",
        "Show Repository",
        "<Control>Down",
        "win.show-changes",
        None,
    );
    let github_home = build_github_home_pane();
    let github_page = adw::ToolbarView::new();
    github_page.set_content(Some(&github_home.sidebar));
    github_page.add_bottom_bar(&github_to_changes);
    let changes = build_changes_pane();
    let conflicts = build_conflicts_pane();
    let sidebar_stack = gtk::Stack::new();
    sidebar_stack.add_named(&github_page, Some("github"));
    sidebar_stack.add_named(&history_page, Some("history"));
    sidebar_stack.add_named(&changes.lists, Some("changes"));
    sidebar_stack.add_named(&conflicts.lists, Some("wizard"));
    sidebar_stack.set_visible_child_name("history");
    let history_pane = adw::ToolbarView::new();
    history_pane.add_css_class("history-panel");
    history_pane.set_content(Some(&sidebar_stack));

    let preview_empty = adw::StatusPage::builder()
        .title("Select a file")
        .description("Expand a commit and choose a file to compare before and after.")
        .icon_name("view-paged-symbolic")
        .build();
    let opened_repo = Rc::new(RefCell::new(None::<PathBuf>));
    let preview = build_preview_pane(preview_empty, settings.as_ref(), opened_repo.clone());
    let editor = editor::EditorPane::new(settings.as_ref());
    changes.composer.set_visible(false);
    let content_host = gtk::Stack::new();
    content_host.add_named(&preview.stack, Some("preview"));
    let editor_slide = PreviewSlideLayout::inset();
    let editor_clip = wrap_preview_idle(&editor.stack, &editor_slide);
    content_host.add_named(&editor_clip, Some("editor"));
    let wizard_slide = PreviewSlideLayout::inset();
    let wizard_clip = wrap_preview_idle(&conflicts.editor_stack, &wizard_slide);
    preview.add_content_slide(wizard_slide);
    content_host.add_named(&wizard_clip, Some("wizard"));
    let github_slide = PreviewSlideLayout::inset();
    let github_clip = wrap_preview_idle(&github_home.content, &github_slide);
    preview.add_content_slide(github_slide);
    content_host.add_named(&github_clip, Some("github"));
    content_host.set_visible_child_name("preview");
    let (
        tools_page,
        tools_tabs,
        tools_new_tab,
        tools_full,
        tools_sessions,
        tools_sessions_menu,
        tools_sessions_stack,
        tools_sessions_list,
    ) = build_tools_pane();
    let (tools_min, tools_max, tools_frac) = pane::tools_width_preset();
    let tools_split = adw::OverlaySplitView::builder()
        .sidebar(&tools_page)
        .content(&content_host)
        .sidebar_position(gtk::PackType::End)
        .collapsed(true)
        .show_sidebar(false)
        .enable_hide_gesture(false)
        .min_sidebar_width(tools_min)
        .max_sidebar_width(tools_max)
        .sidebar_width_fraction(tools_frac)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .vexpand(true)
        .hexpand(true)
        .build();
    tools_split.add_css_class("tools-split");
    preview.set_slide_clock(tools_split.clone().upcast());
    preview.set_slide_wrap_hold(Rc::new({
        let editor = editor.clone();
        move |hold| editor.freeze_wrap_for_slide(hold)
    }));
    preview.set_slide_progress_hook(Rc::new({
        let editor = editor.clone();
        let editor_slide = editor_slide;
        move |progress| {
            if editor.holds_preview_static() {
                editor_slide.set_progress(0.0);
            } else {
                editor_slide.set_progress(progress);
            }
            editor.set_tools_progress(progress);
        }
    }));
    tools_split_passthrough_preview(&tools_split);
    let (hist_min, hist_max, hist_frac) = sidebar_width_preset(git::SidebarMode::History);
    let split = adw::OverlaySplitView::builder()
        .sidebar(&history_pane)
        .content(&tools_split)
        .min_sidebar_width(hist_min)
        .max_sidebar_width(hist_max)
        .sidebar_width_fraction(hist_frac)
        .sidebar_width_unit(adw::LengthUnit::Px)
        .show_sidebar(true)
        .vexpand(true)
        .hexpand(true)
        .build();

    let stack = gtk::Stack::new();
    stack.add_named(&empty, Some("empty"));
    stack.add_named(&split, Some("open"));
    stack.set_visible_child_name("empty");

    let commits = Rc::new(RefCell::new(Vec::<CommitInfo>::new()));
    let expanders = Rc::new(RefCell::new(Vec::<adw::ExpanderRow>::new()));
    let selected_file = Rc::new(RefCell::new(None::<gtk::ListBoxRow>));

    let path_label = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::Middle)
        .single_line_mode(true)
        .hexpand(true)
        .halign(gtk::Align::Center)
        .xalign(0.5)
        .justify(gtk::Justification::Center)
        .css_classes(["heading", "header-repo-path"])
        .build();
    let path_button = gtk::ToggleButton::builder()
        .has_frame(false)
        .hexpand(false)
        .halign(gtk::Align::Center)
        .can_shrink(false)
        .width_request(PATH_BUTTON_WIDTH_PX)
        .css_classes(["flat", "header-repo-path"])
        .focus_on_click(false)
        .child(&path_label)
        .build();
    let path_hint = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    path_hint.add_css_class(PATH_BUTTON_HINT_CLASS);
    path_hint.set_can_target(false);
    path_hint.set_hexpand(true);
    path_hint.set_vexpand(true);
    path_hint.set_halign(gtk::Align::Fill);
    path_hint.set_valign(gtk::Align::Fill);
    path_hint.set_opacity(0.0);
    path_hint.set_visible(false);
    let path_host = gtk::Overlay::new();
    path_host.set_overflow(gtk::Overflow::Visible);
    path_host.set_hexpand(false);
    path_host.set_halign(gtk::Align::Center);
    path_host.set_child(Some(&path_button));
    path_host.add_overlay(&path_hint);
    let path_hint_anim = {
        let ring = path_hint.clone();
        let target = adw::CallbackAnimationTarget::new(move |value| {
            ring.set_opacity(value);
        });
        let anim = adw::TimedAnimation::new(
            &path_hint,
            PATH_HINT_OPACITY_DIM,
            PATH_HINT_OPACITY_BRIGHT,
            PATH_HINT_PULSE_MS,
            target,
        );
        anim.set_repeat_count(0);
        anim.set_alternate(true);
        anim.set_easing(adw::Easing::EaseInOutCubic);
        anim
    };
    path_button.update_property(&[
        gtk::accessible::Property::Label("Repository"),
        gtk::accessible::Property::HasPopup(true),
    ]);
    path_button.update_state(&[gtk::accessible::State::Expanded(Some(false))]);
    path_button.update_relation(&[gtk::accessible::Relation::Controls(&[
        picker_panel.upcast_ref()
    ])]);
    // CenterBox keeps the path button in the title slot without
    // stretching it (a GtkBox packed the button to the start).
    let title_wrap = gtk::CenterBox::new();
    title_wrap.set_hexpand(true);
    title_wrap.set_center_widget(Some(&path_host));
    let header = adw::HeaderBar::builder().title_widget(&title_wrap).build();

    let menu = gio::Menu::new();
    let theme_section = gio::Menu::new();
    let theme_item = gio::MenuItem::new(None, None);
    theme_item.set_attribute_value("custom", Some(&"theme".to_variant()));
    theme_section.append_item(&theme_item);
    menu.append_section(None, &theme_section);

    let account_menu = gio::Menu::new();
    fill_account_menu(&account_menu, settings.as_ref());
    menu.append_section(None, &account_menu);

    let file_section = gio::Menu::new();
    file_section.append(Some("_Open Repository…"), Some("win.open-repository"));
    let close_item = gio::MenuItem::new(Some("_Close Repository"), Some("win.close-repository"));
    close_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    file_section.append_item(&close_item);
    let fetch_item = gio::MenuItem::new(Some("_Fetch"), Some("win.fetch"));
    fetch_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    file_section.append_item(&fetch_item);
    let push_item = gio::MenuItem::new(Some("_Push"), Some("win.push"));
    push_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    file_section.append_item(&push_item);
    menu.append_section(None, &file_section);
    let recent_menu = gio::Menu::new();
    fill_recent_menu(&recent_menu, settings.as_ref());
    menu.append_section(Some("Recent"), &recent_menu);

    let window_section = gio::Menu::new();
    window_section.append(Some("_New Window"), Some("app.new-window"));
    let fullscreen_item = chrome::accel_item("_Fullscreen", "win.fullscreen", "F11");
    fullscreen_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&fullscreen_item);
    let leave_fs_item = chrome::accel_item("_Leave Fullscreen", "win.unfullscreen", "F11");
    leave_fs_item.set_attribute_value("hidden-when", Some(&"action-disabled".to_variant()));
    window_section.append_item(&leave_fs_item);
    menu.append_section(None, &window_section);

    let prefs_section = gio::Menu::new();
    prefs_section.append_item(&chrome::accel_item(
        "_Preferences",
        "win.preferences",
        "<Control>comma",
    ));
    prefs_section.append(Some("_Keyboard Shortcuts"), Some("win.show-help-overlay"));
    prefs_section.append(Some(&format!("_About {APP_NAME}")), Some("app.about"));
    menu.append_section(None, &prefs_section);

    let menu_button = gtk::MenuButton::builder()
        .icon_name("open-menu-symbolic")
        .menu_model(&menu)
        .primary(true)
        .tooltip_text(chrome::tooltip_with_shortcut("Main Menu", "F10"))
        .build();
    if let Some(popover) = menu_button.popover() {
        if let Ok(popover) = popover.downcast::<gtk::PopoverMenu>() {
            popover.add_child(&theme::selector(), "theme");
        }
    }
    let restore = gtk::Button::builder()
        .icon_name("view-restore-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut("Leave Fullscreen", "F11"))
        .action_name("win.unfullscreen")
        .has_frame(false)
        .visible(false)
        .build();
    let history_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcuts(
            "Sidebar",
            &["<Control>bracketleft", "F9"],
        ))
        .active(true)
        .visible(false)
        .build();
    history_toggle.connect_toggled(clone!(
        #[strong]
        split,
        move |button| {
            if split.shows_sidebar() != button.is_active() {
                split.set_show_sidebar(button.is_active());
            }
        }
    ));
    split.connect_show_sidebar_notify(clone!(
        #[weak]
        history_toggle,
        move |split| {
            if history_toggle.is_active() != split.shows_sidebar() {
                history_toggle.set_active(split.shows_sidebar());
            }
        }
    ));
    let fetch = gio::SimpleAction::new("fetch", None);
    fetch.set_enabled(false);
    let push = gio::SimpleAction::new("push", None);
    push.set_enabled(false);
    let close_repository = gio::SimpleAction::new("close-repository", None);
    close_repository.set_enabled(false);
    let save_file = gio::SimpleAction::new("save-file", None);
    save_file.set_enabled(false);
    let toggle_history = gio::SimpleAction::new("toggle-history", None);
    toggle_history.set_enabled(false);
    toggle_history.connect_activate(clone!(
        #[strong]
        split,
        move |_, _| split.set_show_sidebar(!split.shows_sidebar())
    ));
    let show_changes = gio::SimpleAction::new("show-changes", None);
    show_changes.set_enabled(false);
    let show_history = gio::SimpleAction::new("show-history", None);
    show_history.set_enabled(false);
    let show_github = gio::SimpleAction::new("show-github", None);
    show_github.set_enabled(false);
    let github_open_repo = gio::SimpleAction::new("github-open-repo", None);
    github_open_repo.set_enabled(false);
    let github_compare = gio::SimpleAction::new("github-compare", None);
    github_compare.set_enabled(false);
    let github_new_pr = gio::SimpleAction::new("github-new-pr", None);
    github_new_pr.set_enabled(false);
    let github_refresh_repos = gio::SimpleAction::new("github-refresh-repos", None);
    github_refresh_repos.set_enabled(false);
    let github_create_repo = gio::SimpleAction::new("github-create-repo", None);
    github_create_repo.set_enabled(false);
    let github_refresh_pulls = gio::SimpleAction::new("github-refresh-pulls", None);
    github_refresh_pulls.set_enabled(false);
    let github_refresh_issues = gio::SimpleAction::new("github-refresh-issues", None);
    github_refresh_issues.set_enabled(false);
    let github_open_pull = gio::SimpleAction::new("github-open-pull", None);
    github_open_pull.set_enabled(false);
    let sidebar_up = gio::SimpleAction::new("sidebar-up", None);
    sidebar_up.set_enabled(false);
    let sidebar_down = gio::SimpleAction::new("sidebar-down", None);
    sidebar_down.set_enabled(false);
    let commit_action = gio::SimpleAction::new("commit", None);
    commit_action.set_enabled(false);
    let stage_all_action = gio::SimpleAction::new("stage-all", None);
    stage_all_action.set_enabled(false);
    let unstage_all_action = gio::SimpleAction::new("unstage-all", None);
    unstage_all_action.set_enabled(false);
    header.pack_start(&history_toggle);
    header.pack_start(&branch_dropdown);
    header.pack_end(&restore);
    header.pack_end(&menu_button);
    let tools_toggle = gtk::ToggleButton::builder()
        .icon_name("sidebar-show-right-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcuts(
            "Tools pane",
            &["<Control>bracketright", "F4"],
        ))
        .active(false)
        .visible(false)
        .build();
    let toggle_tools = gio::SimpleAction::new("toggle-tools", None);
    toggle_tools.set_enabled(false);
    let new_tools_tab = gio::SimpleAction::new("new-tools-tab", None);
    new_tools_tab.set_enabled(false);
    let cycle_tools_session = gio::SimpleAction::new("cycle-tools-session", None);
    cycle_tools_session.set_enabled(false);
    header.pack_end(&tools_toggle);

    let toolbar = adw::ToolbarView::new();
    toolbar.set_top_bar_style(adw::ToolbarStyle::Raised);
    toolbar.add_top_bar(&header);
    toolbar.set_content(Some(&stack));

    let picker_host = gtk::Overlay::new();
    picker_host.set_child(Some(&toolbar));
    picker_host.add_overlay(&picker_panel);

    let toast_overlay = adw::ToastOverlay::new();
    toast_overlay.set_child(Some(&picker_host));

    let selected_branch = Rc::new(RefCell::new(None::<String>));
    let ignore_branch = Rc::new(Cell::new(false));
    let reload = HistoryReload {
        list: list.clone(),
        stack: stack.clone(),
        overlay: toast_overlay.clone(),
        path_label: path_label.clone(),
        path_button: path_button.clone(),
        path_hint: path_hint.clone(),
        path_hint_anim: path_hint_anim.clone(),
        picker_host: picker_host.clone(),
        picker_panel: picker_panel.clone(),
        picker_scroll: picker_scroll.clone(),
        picker_open: Rc::new(Cell::new(false)),
        picker_nav_cursor: Rc::new(Cell::new(None)),
        picker_typeahead: Rc::new(RefCell::new(String::new())),
        picker_typeahead_at: Rc::new(Cell::new(None)),
        picker_alloc: Rc::new(Cell::new(None)),
        picker_target_h: Rc::new(Cell::new(1)),
        picker_anim: Rc::new(RefCell::new(None)),
        picker_anim_gen: Rc::new(Cell::new(0)),
        recent_menu: recent_menu.clone(),
        account_menu: account_menu.clone(),
        github_sign_in_busy: Rc::new(Cell::new(false)),
        library_list: library_list.clone(),
        library_github: library_github.clone(),
        library_github_items: library_github_items.clone(),
        library_github_heading: library_github_heading.clone(),
        library_folders: library_folders.clone(),
        library_folders_heading: library_folders_heading.clone(),
        library_choose: library_choose.clone(),
        library_empty: library_empty.clone(),
        library_monitors: Rc::new(RefCell::new(Vec::new())),
        library_hint_debounce: Rc::new(RefCell::new(None)),
        library_hints: Rc::new(RefCell::new(Vec::new())),
        library_session_dots: Rc::new(RefCell::new(Vec::new())),
        library_github_marks: Rc::new(RefCell::new(Vec::new())),
        github_picker_loaded: Rc::new(Cell::new(false)),
        settings: settings.clone(),
        opened_repo: opened_repo.clone(),
        stored: commits.clone(),
        expanders: expanders.clone(),
        preview: preview.clone(),
        editor: editor.clone(),
        selected_file: selected_file.clone(),
        history_cursor: Rc::new(Cell::new(None)),
        branches: branch_dropdown.clone(),
        selected_branch: selected_branch.clone(),
        ignore_branch: ignore_branch.clone(),
        changes: changes.clone(),
        conflicts: conflicts.clone(),
        split: split.clone(),
        tools_split: tools_split.clone(),
        tools_mode: Rc::new(Cell::new(ToolsPaneMode::Hidden)),
        tools_tabs: tools_tabs.clone(),
        tools_park: adw::TabView::new(),
        tools_tab_serial: Rc::new(Cell::new(0)),
        tools_repo_last: Rc::new(RefCell::new(HashMap::new())),
        tools_ignore_tabs: Rc::new(Cell::new(false)),
        tools_live_pty: Rc::new(Cell::new(0)),
        new_tools_tab: new_tools_tab.clone(),
        tools_sessions: tools_sessions.clone(),
        tools_sessions_menu: tools_sessions_menu.clone(),
        tools_sessions_stack: tools_sessions_stack.clone(),
        tools_sessions_list: tools_sessions_list.clone(),
        cycle_tools_session: cycle_tools_session.clone(),
        tools_active: Rc::new(RefCell::new(HashSet::new())),
        tools_toggle: tools_toggle.clone(),
        tools_full: tools_full.clone(),
        tools_expanded: Rc::new(Cell::new(false)),
        toggle_tools: toggle_tools.clone(),
        ignore_tools: Rc::new(Cell::new(false)),
        tools_extent_sig: Rc::new(Cell::new(0)),
        tools_width_tick: Rc::new(Cell::new(false)),
        sidebar_stack: sidebar_stack.clone(),
        content_host: content_host.clone(),
        sidebar_mode: Rc::new(Cell::new(git::SidebarMode::History)),
        changes_pending: changes_pending.clone(),
        history_toggle: history_toggle.clone(),
        toggle_history: toggle_history.clone(),
        show_changes: show_changes.clone(),
        show_history: show_history.clone(),
        show_github: show_github.clone(),
        github_open_repo: github_open_repo.clone(),
        github_compare: github_compare.clone(),
        github_new_pr: github_new_pr.clone(),
        github_refresh_repos: github_refresh_repos.clone(),
        github_create_repo: github_create_repo.clone(),
        github_refresh_pulls: github_refresh_pulls.clone(),
        github_refresh_issues: github_refresh_issues.clone(),
        github_open_pull: github_open_pull.clone(),
        github_repos: Rc::new(RefCell::new(Vec::new())),
        github_installation_count: Rc::new(Cell::new(0)),
        github_pulls: Rc::new(RefCell::new(Vec::new())),
        github_pulls_loaded: Rc::new(Cell::new(false)),
        github_pulls_repo: Rc::new(RefCell::new(None)),
        github_selected_pull: Rc::new(RefCell::new(None)),
        github_issues: Rc::new(RefCell::new(Vec::new())),
        github_issues_loaded: Rc::new(Cell::new(false)),
        github_issues_repo: Rc::new(RefCell::new(None)),
        github_selected_issue: Rc::new(RefCell::new(None)),
        sidebar_up: sidebar_up.clone(),
        sidebar_down: sidebar_down.clone(),
        to_changes: to_changes.clone(),
        github_to_changes: github_to_changes.clone(),
        github_home: github_home.clone(),
        history_on_switcher: Rc::new(Cell::new(false)),
        history_nav_fresh: Rc::new(Cell::new(false)),
        commit_action: commit_action.clone(),
        stage_all_action: stage_all_action.clone(),
        unstage_all_action: unstage_all_action.clone(),
        fetch: fetch.clone(),
        push: push.clone(),
        close_repository: close_repository.clone(),
        save_file: save_file.clone(),
        leave_prompt: Rc::new(Cell::new(false)),
        monitors: Rc::new(RefCell::new(Vec::new())),
        debounce: Rc::new(RefCell::new(None)),
        refreshing: Rc::new(Cell::new(false)),
        refresh_pending: Rc::new(Cell::new(false)),
    };
    reload.toggle_tools.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            let next = pane::tools_toggle(reload.tools_mode.get());
            apply_tools_pane_mode(&reload, next);
        }
    ));
    reload.tools_toggle.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.ignore_tools.get() {
                return;
            }
            let next = if button.is_active() {
                pane::tools_open(reload.tools_mode.get())
            } else {
                pane::tools_hide(reload.tools_mode.get())
            };
            apply_tools_pane_mode(&reload, next);
        }
    ));
    reload.tools_full.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.ignore_tools.get() {
                return;
            }
            apply_tools_expanded(&reload, button.is_active());
        }
    ));
    reload.tools_split.connect_show_sidebar_notify(clone!(
        #[strong]
        reload,
        move |split| {
            if split.shows_sidebar() {
                tools_split_enable_content(split, reload.tools_mode.get());
            }
            if reload.ignore_tools.get() {
                return;
            }
            if !split.shows_sidebar() && reload.tools_mode.get() != ToolsPaneMode::Hidden {
                apply_tools_pane_mode(&reload, ToolsPaneMode::Hidden);
            }
        }
    ));
    reload.tools_split.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            reload,
            move |_, _| {
                if pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
                    sync_tools_pane_width(&reload);
                }
            }
        ),
    );
    reload.split.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            reload,
            move |_, _| {
                if pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
                    sync_tools_pane_width(&reload);
                }
            }
        ),
    );
    tools_new_tab.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| activate_new_tools_tab(&reload)
    ));
    reload.new_tools_tab.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_new_tools_tab(&reload)
    ));
    reload.cycle_tools_session.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| activate_cycle_tools_session(&reload)
    ));
    reload.tools_sessions.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| activate_cycle_tools_session(&reload)
    ));
    reload.tools_sessions_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let index = row.index();
            if index < 0 {
                return;
            }
            let repos = collect_tools_session_repos(&reload);
            let Some(path) = repos.get(index as usize) else {
                return;
            };
            let path = path.clone();
            reload.tools_sessions_menu.popdown();
            switch_tools_session(&reload, &path);
        }
    ));
    reload.tools_tabs.connect_selected_page_notify(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.tools_ignore_tabs.get() {
                return;
            }
            remember_tools_selected_tab(&reload);
            grab_tools_terminal_focus(&reload);
        }
    ));
    reload.tools_tabs.connect_close_page(clone!(
        #[strong]
        reload,
        move |view, page| {
            let remaining = pane::tools_tab_count_after_close(view.n_pages() as u32);
            let serial = page
                .keyword()
                .as_deref()
                .and_then(pane::tools_tab_id_serial);
            view.close_page_finish(page, true);
            if let Some(serial) = serial {
                forget_tools_tab_serial(&reload, serial);
                sync_tools_session_switcher(&reload);
                sync_library_session_dots(&reload);
            }
            if pane::tools_close_last_hides(remaining) {
                if pane::tools_reset_serial_on_last_close(
                    remaining,
                    reload.tools_park.n_pages() as u32,
                ) {
                    reload.tools_tab_serial.set(0);
                    reload.tools_repo_last.borrow_mut().clear();
                }
                apply_tools_pane_mode(&reload, pane::tools_hide(reload.tools_mode.get()));
            }
            glib::Propagation::Stop
        }
    ));
    reload.tools_park.connect_close_page(|view, page| {
        view.close_page_finish(page, true);
        glib::Propagation::Stop
    });
    reload.library_choose.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| pick_projects_folder_home(&reload)
    ));
    update_path_button(&reload);
    reload.path_hint.connect_map(clone!(
        #[strong]
        reload,
        move |_| sync_path_button_hint(&reload)
    ));
    reload.path_button.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            let open = button.is_active();
            reload.picker_open.set(open);
            reload.picker_panel.set_can_target(open);
            sync_picker_a11y(&reload, open);
            sync_path_button_hint(&reload);
            if open {
                picker_debug(|| "toggle open".to_string());
                fill_library(&reload);
                if !open_picker_dropdown(&reload) {
                    picker_debug(|| "toggle open: placement failed, revert".to_string());
                    button.set_active(false);
                    return;
                }
                start_library_watches(&reload);
                glib::idle_add_local_once(clone!(
                    #[strong]
                    reload,
                    move || {
                        if reload.picker_open.get() {
                            size_picker_dropdown(&reload);
                            start_library_watches(&reload);
                            focus_picker_contents(&reload);
                        }
                    }
                ));
            } else {
                picker_debug(|| "toggle close".to_string());
                picker_clear_cursor(&reload);
                close_picker_dropdown(&reload);
                reload.path_button.grab_focus();
                reload.library_monitors.borrow_mut().clear();
                if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
                    id.remove();
                }
            }
        }
    ));
    let dismiss = gtk::GestureClick::new();
    dismiss.set_propagation_phase(gtk::PropagationPhase::Capture);
    dismiss.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, _, x, y| {
            if !reload.picker_open.get() {
                return;
            }
            let button = reload
                .path_button
                .compute_bounds(&reload.picker_host)
                .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
            let list = reload
                .picker_panel
                .compute_bounds(&reload.picker_host)
                .map(|bounds| (bounds.x(), bounds.y(), bounds.width(), bounds.height()));
            if !click_closes_picker(x, y, button, list) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
            reload.path_button.set_active(false);
        }
    ));
    picker_host.add_controller(dismiss);
    reload.picker_host.connect_get_child_position(clone!(
        #[strong]
        reload,
        move |_, child| {
            if !child.has_css_class("picker-dropdown") {
                return None;
            }
            let cached = reload.picker_alloc.get();
            if cached.is_none() {
                picker_debug(|| {
                    "get-child-position: empty cache, 1x1 fallback (do not use default placer)"
                        .to_string()
                });
            }
            let (x, y, w, h) = picker_overlay_rect(cached);
            Some(gtk::gdk::Rectangle::new(x, y, w, h))
        }
    ));
    if let Some(settings) = reload.settings.as_ref() {
        settings.connect_changed(
            Some(KEY_PROJECTS_FOLDER),
            clone!(
                #[strong]
                reload,
                move |_, _| {
                    fill_library(&reload);
                    update_path_button(&reload);
                }
            ),
        );
    }
    wire_repo_tree(&reload);
    reload.show_changes.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            apply_sidebar_mode(
                &reload,
                git::SidebarMode::Changes,
                SidebarModeReason::UserClick,
            );
        }
    ));
    reload.show_history.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            apply_sidebar_mode(
                &reload,
                git::SidebarMode::History,
                SidebarModeReason::UserClick,
            );
        }
    ));
    reload.show_github.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            apply_sidebar_mode(
                &reload,
                git::SidebarMode::GitHub,
                SidebarModeReason::UserClick,
            );
        }
    ));
    reload.sidebar_up.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            let next = sidebar_step(reload.sidebar_mode.get(), SidebarDir::Up);
            if next != reload.sidebar_mode.get() {
                apply_sidebar_mode(&reload, next, SidebarModeReason::UserClick);
            }
        }
    ));
    reload.sidebar_down.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            let next = sidebar_step(reload.sidebar_mode.get(), SidebarDir::Down);
            if next != reload.sidebar_mode.get() {
                apply_sidebar_mode(&reload, next, SidebarModeReason::UserClick);
            }
        }
    ));
    reload.github_open_repo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::Open)
    ));
    reload.github_compare.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::Compare)
    ));
    reload.github_new_pr.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_browser_action(&reload, GithubBrowserKind::NewPullRequest)
    ));
    reload.github_refresh_repos.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| refresh_github_repos(&reload, github::GithubNetworkReason::UserRefresh, true)
    ));
    reload.github_create_repo.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| confirm_github_create(&reload)
    ));
    reload.github_refresh_pulls.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| refresh_github_pulls(&reload, github::GithubNetworkReason::UserRefresh)
    ));
    reload.github_refresh_issues.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| refresh_github_issues(&reload, github::GithubNetworkReason::UserRefresh)
    ));
    reload.github_open_pull.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| launch_github_pull(&reload)
    ));
    reload.github_home.pulls_heading.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            if !reload.github_pulls_loaded.get() {
                refresh_github_pulls(&reload, github::GithubNetworkReason::FirstEnter);
            }
        }
    ));
    reload.github_home.pulls_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            select_github_pull(&reload, action.title().as_str());
        }
    ));
    reload.github_home.issues_heading.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            if !reload.github_issues_loaded.get() {
                refresh_github_issues(&reload, github::GithubNetworkReason::FirstEnter);
            }
        }
    ));
    reload.github_home.issues_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            select_github_issue(&reload, action.title().as_str());
        }
    ));
    reload.github_home.repos_list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            confirm_github_clone(&reload, action.title().as_str());
        }
    ));
    reload.library_github.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(action) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            confirm_github_clone(&reload, action.title().as_str());
        }
    ));
    reload.changes.subject.buffer().connect_changed(clone!(
        #[strong]
        reload,
        move |_| {
            if let Some(status) = reload.changes.last.borrow().as_ref() {
                update_commit_sensitive(&reload, status);
            }
        }
    ));
    reload.commit_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| confirm_commit(&reload)
    ));
    reload.stage_all_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| stage_all_unstaged(&reload)
    ));
    reload.unstage_all_action.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| unstage_all_staged(&reload)
    ));
    let commit_keys = gtk::EventControllerKey::new();
    commit_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    commit_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, mods| {
            if composer_ctrl_enter(key, mods) {
                reload.commit_action.activate(None);
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    reload.changes.composer.add_controller(commit_keys);
    reload.conflicts.list.connect_row_activated(clone!(
        #[strong]
        reload,
        move |_, row| {
            let Some(row) = row.downcast_ref::<adw::ActionRow>() else {
                return;
            };
            let Some(path) = row.subtitle() else {
                return;
            };
            show_conflict_file(&reload, path.as_str());
        }
    ));
    reload.conflicts.use_ours.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| fill_result_from_side(&reload, true)
    ));
    reload.conflicts.use_theirs.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| fill_result_from_side(&reload, false)
    ));
    reload.conflicts.write.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| confirm_write_resolution(&reload)
    ));
    reload.fetch.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| do_fetch(&reload)
    ));
    reload.push.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| confirm_push(&reload)
    ));
    reload.close_repository.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| request_leave_editor(&reload, PendingLeave::CloseRepo)
    ));
    reload.save_file.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| {
            save_editor_file(&reload);
        }
    ));
    reload.editor.save.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            save_editor_file(&reload);
        }
    ));
    reload.editor.discard.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| {
            reload.editor.discard_edits();
        }
    ));
    {
        let save_file = reload.save_file.clone();
        reload.editor.connect_dirty_changed(move |dirty| {
            save_file.set_enabled(dirty);
        });
    }
    reload.editor.connect_open_path(clone!(
        #[strong]
        reload,
        move |rel, fragment| {
            reload.editor.set_pending_fragment(fragment);
            select_tree_path(&reload, rel, true);
        }
    ));
    glib::timeout_add_local(
        Duration::from_secs(1),
        clone!(
            #[strong]
            reload,
            move || {
                if reload.opened_repo.borrow().is_some() {
                    refresh_changes(&reload);
                }
                glib::ControlFlow::Continue
            }
        ),
    );
    branch_dropdown.connect_selected_notify(clone!(
        #[strong]
        reload,
        move |dropdown| {
            if reload.ignore_branch.get() {
                return;
            }
            let Some(name) = dropdown_branch_name(dropdown) else {
                return;
            };
            apply_branch_filter(&reload, &name);
        }
    ));

    let window = adw::ApplicationWindow::builder()
        .application(app)
        .title(APP_NAME)
        .content(&toast_overlay)
        .default_width(1120)
        .default_height(640)
        .build();
    let picker_keys = gtk::EventControllerKey::new();
    picker_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    picker_keys.connect_key_pressed(clone!(
        #[strong]
        reload,
        move |_, key, _, mods| {
            if picker_escape_should_close(reload.picker_open.get(), key == gtk::gdk::Key::Escape) {
                picker_debug(|| "escape closes picker".to_string());
                reload.path_button.set_active(false);
                return glib::Propagation::Stop;
            }
            if !reload.picker_open.get() {
                return glib::Propagation::Proceed;
            }
            let restricting = picker_nav_restricting_mod(mods);
            match picker_key_action(key, restricting) {
                Some(PickerKeyAction::Nav(step)) => {
                    picker_debug(|| format!("picker nav {step:?}"));
                    picker_move_focus(&reload, step);
                    glib::Propagation::Stop
                }
                Some(PickerKeyAction::Activate) => {
                    picker_debug(|| "picker activate".to_string());
                    picker_activate_cursor(&reload);
                    glib::Propagation::Stop
                }
                None => {
                    if let Some(ch) = picker_typeahead_char(key, restricting) {
                        picker_run_typeahead(&reload, ch);
                        glib::Propagation::Stop
                    } else {
                        glib::Propagation::Proceed
                    }
                }
            }
        }
    ));
    window.add_controller(picker_keys);
    #[allow(deprecated)]
    window.set_help_overlay(Some(&chrome::shortcuts_window()));
    if let Some(settings) = settings.as_ref() {
        let group = gio::SimpleActionGroup::new();
        group.add_action(&settings.create_action(KEY_STYLE_VARIANT));
        window.insert_action_group("settings", Some(&group));
    }

    {
        let show_menu = gio::SimpleAction::new("show-primary-menu", None);
        show_menu.connect_activate(clone!(
            #[strong]
            menu_button,
            move |_, _| menu_button.popup()
        ));
        window.add_action(&show_menu);
    }
    {
        let preferences = gio::SimpleAction::new("preferences", None);
        preferences.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            settings,
            move |_, _| {
                if let Some(settings) = settings.as_ref() {
                    crate::preferences::present(&window, settings);
                }
            }
        ));
        window.add_action(&preferences);
    }
    {
        let open_repository = gio::SimpleAction::new("open-repository", None);
        open_repository.connect_activate(clone!(
            #[strong]
            window,
            #[strong]
            reload,
            move |_, _| pick_repository(&window, &reload)
        ));
        window.add_action(&open_repository);
    }
    {
        let open_list = gio::SimpleAction::new("open-repository-list", None);
        open_list.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| toggle_repository_list(&reload)
        ));
        window.add_action(&open_list);
    }
    {
        let open_path =
            gio::SimpleAction::new("open-repository-path", Some(&String::static_variant_type()));
        open_path.connect_activate(clone!(
            #[strong]
            reload,
            move |_, param| {
                let Some(path) = param.and_then(|value| value.str().map(str::to_string)) else {
                    return;
                };
                load_history(Path::new(&path), &reload);
            }
        ));
        window.add_action(&open_path);
    }
    {
        let github_sign_in = gio::SimpleAction::new("github-sign-in", None);
        github_sign_in.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| start_github_sign_in(&reload)
        ));
        window.add_action(&github_sign_in);
    }
    {
        let github_sign_out = gio::SimpleAction::new("github-sign-out", None);
        github_sign_out.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| do_github_sign_out(&reload)
        ));
        window.add_action(&github_sign_out);
    }
    window.add_action(&reload.fetch);
    window.add_action(&reload.push);
    window.add_action(&reload.close_repository);
    window.add_action(&reload.save_file);
    {
        let md_view_preview = gio::SimpleAction::new("md-view-preview", None);
        md_view_preview.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.set_md_view(editor::MdViewMode::Preview)
        ));
        window.add_action(&md_view_preview);
        let md_view_split = gio::SimpleAction::new("md-view-split", None);
        md_view_split.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.set_md_view(editor::MdViewMode::Split)
        ));
        window.add_action(&md_view_split);
        let md_view_editor = gio::SimpleAction::new("md-view-editor", None);
        md_view_editor.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| reload.editor.set_md_view(editor::MdViewMode::Editor)
        ));
        window.add_action(&md_view_editor);
    }
    {
        debug_assert_eq!(
            workdir::tree_create_key(true, false, false, false, true),
            Some(workdir::TreeCreate::File)
        );
        debug_assert_eq!(
            workdir::tree_create_key(true, true, false, false, true),
            Some(workdir::TreeCreate::Folder)
        );
        let tree_new_file = gio::SimpleAction::new("tree-new-file", None);
        tree_new_file.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if reload.opened_repo.borrow().is_none() {
                    return;
                }
                prompt_tree_create(&reload, false);
            }
        ));
        window.add_action(&tree_new_file);
        let tree_new_folder = gio::SimpleAction::new("tree-new-folder", None);
        tree_new_folder.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if reload.opened_repo.borrow().is_none() {
                    return;
                }
                prompt_tree_create(&reload, true);
            }
        ));
        window.add_action(&tree_new_folder);
    }
    {
        let find = gio::SimpleAction::new("find", None);
        find.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.open_find();
                }
            }
        ));
        window.add_action(&find);
    }
    {
        let replace = gio::SimpleAction::new("replace", None);
        replace.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.open_replace();
                }
            }
        ));
        window.add_action(&replace);
    }
    {
        let find_next = gio::SimpleAction::new("find-next", None);
        find_next.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.find_next();
                }
            }
        ));
        window.add_action(&find_next);
    }
    {
        let find_prev = gio::SimpleAction::new("find-prev", None);
        find_prev.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| {
                if editor_search_available(&reload) {
                    reload.editor.find_prev();
                }
            }
        ));
        window.add_action(&find_prev);
    }
    window.add_action(&reload.toggle_history);
    window.add_action(&reload.toggle_tools);
    window.add_action(&reload.new_tools_tab);
    window.add_action(&reload.cycle_tools_session);
    window.add_action(&reload.show_changes);
    window.add_action(&reload.show_history);
    window.add_action(&reload.show_github);
    window.add_action(&reload.github_open_repo);
    window.add_action(&reload.github_compare);
    window.add_action(&reload.github_new_pr);
    window.add_action(&reload.github_refresh_repos);
    window.add_action(&reload.github_create_repo);
    window.add_action(&reload.github_refresh_pulls);
    window.add_action(&reload.github_refresh_issues);
    window.add_action(&reload.github_open_pull);
    window.add_action(&reload.sidebar_up);
    window.add_action(&reload.sidebar_down);
    window.add_action(&reload.commit_action);
    window.add_action(&reload.stage_all_action);
    window.add_action(&reload.unstage_all_action);
    let changes_keys = gtk::EventControllerKey::new();
    changes_keys.set_propagation_phase(gtk::PropagationPhase::Capture);
    changes_keys.connect_key_pressed(clone!(
        #[strong]
        window,
        #[strong]
        reload,
        move |_, key, _, mods| handle_sidebar_key(&window, &reload, key, mods)
    ));
    window.add_controller(changes_keys);
    window.connect_notify_local(Some("focus-widget"), move |window, _| {
        let in_tools = gtk::prelude::RootExt::focus(window)
            .is_some_and(|widget| focus_is_tools_widget(&widget));
        sync_sidebar_accels_for_tools_focus(window, in_tools);
    });
    install_fullscreen_actions(&window);
    wire_fullscreen_chrome(&window, &header, &restore);

    let deselect = gtk::GestureClick::new();
    deselect.set_propagation_phase(gtk::PropagationPhase::Capture);
    deselect.connect_pressed(clone!(
        #[strong]
        stack,
        #[strong]
        reload,
        move |_, _, x, y| {
            let Some(picked) = stack.pick(x, y, gtk::PickFlags::DEFAULT) else {
                return;
            };
            if widget_has_css_ancestor(&picked, "commit-file") {
                return;
            }
            if widget_has_css_ancestor(&picked, "expander") {
                return;
            }
            if widget_has_css_ancestor(&picked, "history-list") {
                return;
            }
            if widget_has_css_ancestor(&picked, "changes-composer") {
                return;
            }
            if widget_has_css_ancestor(&picked, "change-stage-all") {
                return;
            }
            if !widget_has_css_ancestor(&picked, "history-panel") {
                return;
            }
            clear_sidebar_file_preview(&reload);
        }
    ));
    stack.add_controller(deselect);

    if !files.is_empty() {
        open_files(&window, files);
    }

    window.connect_map(clone!(
        #[strong]
        reload,
        move |_| {
            fill_library(&reload);
            sync_path_button_hint(&reload);
        }
    ));

    window.connect_is_active_notify(clone!(
        #[strong]
        reload,
        move |window| {
            sync_path_button_hint(&reload);
            if window.is_active() && reload.opened_repo.borrow().is_some() {
                refresh_changes(&reload);
            }
        }
    ));
    window.connect_fullscreened_notify(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.picker_open.get() {
                size_picker_dropdown(&reload);
            }
        }
    ));
    window.connect_realize(clone!(
        #[strong]
        reload,
        move |window| {
            let Some(surface) = window.surface() else {
                return;
            };
            surface.connect_layout(clone!(
                #[strong]
                reload,
                move |_, _, _| {
                    if reload.picker_open.get() {
                        size_picker_dropdown(&reload);
                    }
                }
            ));
        }
    ));

    window.present();
}

fn install_picker_css() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(
            "button.header-repo-path {
               min-width: 240px;
               max-width: 240px;
               width: 240px;
               outline: none;
             }
             button.header-repo-path:focus,
             button.header-repo-path:focus-visible,
             button.header-repo-path:checked:focus,
             button.header-repo-path:checked:focus-visible {
               outline: none;
               box-shadow: none;
             }
             .header-repo-path-hint-ring {
               border-radius: 6px;
               box-shadow: inset 0 0 0 2px @accent_color;
               background-color: transparent;
             }
             button.header-repo-path:checked,
             button.header-repo-path:checked:hover,
             button.header-repo-path:checked:active {
               background-color: @headerbar_bg_color;
               border-bottom-left-radius: 0;
               border-bottom-right-radius: 0;
               box-shadow: none;
               animation: none;
             }
             .picker-dropdown {
               min-width: 400px;
               max-width: 400px;
               background-color: @headerbar_bg_color;
               border-top-left-radius: 12px;
               border-top-right-radius: 12px;
               border-bottom-left-radius: 12px;
               border-bottom-right-radius: 12px;
               box-shadow: 0 8px 16px -6px alpha(black, 0.35);
             }
             .picker-dropdown *:focus,
             .picker-dropdown *:focus-visible {
               outline: none;
               box-shadow: none;
             }
             .picker-dropdown .picker-nav-current {
               background-color: alpha(@accent_bg_color, 0.28);
             }
             button.sidebar-switcher.nav-cursor {
               background-color: alpha(@accent_bg_color, 0.18);
             }
             .changes-pending-dot {
               color: @accent_color;
             }
             .repo-tab-bar {
               padding: 2px 8px 4px 8px;
             }
             .repo-tree-actions {
               padding: 0 8px 4px 8px;
             }
             entry.repo-tree-filter {
               min-height: 28px;
             }
             .repo-tabs button {
               font-weight: 600;
             }
             .changes-composer-card {
               background-color: @card_bg_color;
               border-radius: 8px;
               border: 1px solid alpha(@borders, 0.7);
               padding: 2px 4px;
             }
             .changes-composer-sep {
               min-height: 1px;
               background-color: @borders;
               margin: 2px 4px;
             }
             textview.changes-composer-field,
             textview.changes-composer-field text {
               background-color: transparent;
               padding: 0;
             }
             button.changes-composer-commit {
               min-height: 22px;
               padding-top: 0;
               padding-bottom: 0;
               padding-left: 8px;
               padding-right: 8px;
               border-radius: 6px;
               margin: 0 2px 2px 0;
             }
             overlay-split-view.tools-split > dimming {
               background-color: transparent;
             }
             overlay-split-view.tools-split > shadow,
             overlay-split-view.tools-split > border,
             overlay-split-view.tools-split > outline {
               min-width: 0;
               min-height: 0;
               opacity: 0;
               background: none;
               background-image: none;
               box-shadow: none;
             }
             overlay-split-view.tools-split > widget.background {
               box-shadow: none;
             }",
        );
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

/// History and Changes share one width.
#[must_use]
fn sidebar_width_preset(_mode: git::SidebarMode) -> (f64, f64, f64) {
    (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
}

/// Stack slide for a user-initiated sidebar switch.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SidebarSlide {
    Up,
    Down,
    None,
}

/// One step toward GitHub (Up) or History (Down).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SidebarDir {
    Up,
    Down,
}

/// Why `apply_sidebar_mode` ran. Only a click animates.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SidebarModeReason {
    UserClick,
    OpenRepo,
    Unload,
    Programmatic,
}

#[must_use]
fn sidebar_slide(from: git::SidebarMode, to: git::SidebarMode) -> SidebarSlide {
    match (from, to) {
        (git::SidebarMode::GitHub, git::SidebarMode::Changes)
        | (git::SidebarMode::Changes, git::SidebarMode::History) => SidebarSlide::Up,
        (git::SidebarMode::Changes, git::SidebarMode::GitHub)
        | (git::SidebarMode::History, git::SidebarMode::Changes) => SidebarSlide::Down,
        _ => SidebarSlide::None,
    }
}

#[must_use]
fn sidebar_neighbor(mode: git::SidebarMode, dir: SidebarDir) -> Option<git::SidebarMode> {
    match (mode, dir) {
        (git::SidebarMode::GitHub, SidebarDir::Down) => Some(git::SidebarMode::Changes),
        (git::SidebarMode::Changes, SidebarDir::Up) => Some(git::SidebarMode::GitHub),
        (git::SidebarMode::Changes, SidebarDir::Down) => Some(git::SidebarMode::History),
        (git::SidebarMode::History, SidebarDir::Up) => Some(git::SidebarMode::Changes),
        _ => None,
    }
}

#[must_use]
fn sidebar_step(mode: git::SidebarMode, dir: SidebarDir) -> git::SidebarMode {
    sidebar_neighbor(mode, dir).unwrap_or(mode)
}

#[must_use]
fn sidebar_content_child(mode: git::SidebarMode) -> &'static str {
    match mode {
        git::SidebarMode::GitHub => "github",
        git::SidebarMode::Changes | git::SidebarMode::History => "preview",
    }
}

#[must_use]
fn sidebar_stack_child(mode: git::SidebarMode) -> &'static str {
    match mode {
        git::SidebarMode::GitHub => "github",
        git::SidebarMode::Changes => "changes",
        git::SidebarMode::History => "history",
    }
}

#[must_use]
fn sidebar_mode_animates(reason: SidebarModeReason) -> bool {
    matches!(reason, SidebarModeReason::UserClick)
}

/// Live refresh may switch History ↔ Changes only when the tree is idle.
/// Clean trees go to History. New work goes to Changes unless History has
/// activity (a file, an expanded commit, or a History cursor).
#[must_use]
fn sidebar_live_target(
    current: git::SidebarMode,
    has_work: bool,
    inspecting: bool,
) -> Option<git::SidebarMode> {
    if current == git::SidebarMode::GitHub {
        return None;
    }
    if !has_work {
        return (current != git::SidebarMode::History).then_some(git::SidebarMode::History);
    }
    if current == git::SidebarMode::Changes || inspecting {
        None
    } else {
        Some(git::SidebarMode::Changes)
    }
}

#[must_use]
fn sidebar_is_inspecting_state(
    history_file: bool,
    changes_file: bool,
    commit_expanded: bool,
    history_cursor: bool,
) -> bool {
    history_file || changes_file || commit_expanded || history_cursor
}

fn sidebar_is_inspecting(reload: &HistoryReload) -> bool {
    sidebar_is_inspecting_state(
        reload.selected_file.borrow().is_some(),
        reload.changes.current.borrow().is_some(),
        reload
            .expanders
            .borrow()
            .iter()
            .any(|row| row.is_expanded()),
        reload.history_cursor.get().is_some()
            || reload.history_on_switcher.get()
            || reload.history_nav_fresh.get()
            || reload.changes.on_switcher.get()
            || reload.changes.on_github_switcher.get(),
    )
}

fn sync_changes_pending_dot(reload: &HistoryReload, has_work: bool) {
    reload.changes_pending.set_visible(has_work);
}

fn maybe_live_sidebar_switch(reload: &HistoryReload) {
    let has_work = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_some_and(|status| !status.is_clean());
    let Some(target) = sidebar_live_target(
        reload.sidebar_mode.get(),
        has_work,
        sidebar_is_inspecting(reload),
    ) else {
        return;
    };
    apply_sidebar_mode(reload, target, SidebarModeReason::Programmatic);
}

#[must_use]
fn sidebar_stack_transition(slide: SidebarSlide) -> gtk::StackTransitionType {
    match slide {
        SidebarSlide::Up => gtk::StackTransitionType::SlideUp,
        SidebarSlide::Down => gtk::StackTransitionType::SlideDown,
        SidebarSlide::None => gtk::StackTransitionType::None,
    }
}

fn sidebar_switcher_button(
    label: &str,
    icon: &str,
    tooltip: &str,
    accel: &str,
    action: &str,
    leading: Option<&gtk::Widget>,
) -> gtk::Button {
    let icon = gtk::Image::from_icon_name(icon);
    let text = gtk::Label::new(Some(label));
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.set_halign(gtk::Align::Center);
    if let Some(leading) = leading {
        row.append(leading);
    }
    row.append(&icon);
    row.append(&text);
    let button = gtk::Button::builder()
        .child(&row)
        .has_frame(false)
        .hexpand(true)
        .tooltip_text(chrome::tooltip_with_shortcut(tooltip, accel))
        .action_name(action)
        .css_classes(["flat", "sidebar-switcher"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label)]);
    button
}

fn composer_placeholder(text: &str) -> gtk::Label {
    gtk::Label::builder()
        .label(text)
        .halign(gtk::Align::Start)
        .valign(gtk::Align::Start)
        .margin_start(8)
        .margin_top(4)
        .can_target(false)
        .css_classes(["dim-label", "caption"])
        .build()
}

fn composer_field_overlay(view: &gtk::TextView, placeholder: &gtk::Label) -> gtk::Overlay {
    let overlay = gtk::Overlay::new();
    overlay.set_child(Some(view));
    overlay.add_overlay(placeholder);
    overlay
}

fn bind_composer_placeholder(view: &gtk::TextView, placeholder: &gtk::Label) {
    placeholder.set_visible(view.buffer().char_count() == 0);
    view.buffer().connect_changed(clone!(
        #[strong]
        view,
        #[strong]
        placeholder,
        move |_| placeholder.set_visible(view.buffer().char_count() == 0)
    ));
}

fn composer_buffer_text(view: &gtk::TextView) -> String {
    let buf = view.buffer();
    buf.text(&buf.start_iter(), &buf.end_iter(), false)
        .to_string()
}

fn subject_overflow_rgba(dark: bool) -> gtk::gdk::RGBA {
    let spec = if dark { "#ff7b63" } else { "#c01c28" };
    gtk::gdk::RGBA::parse(spec).unwrap_or_else(|_| gtk::gdk::RGBA::new(0.75, 0.11, 0.16, 1.0))
}

fn apply_subject_overflow(buf: &gtk::TextBuffer) {
    let start = buf.start_iter();
    let end = buf.end_iter();
    buf.remove_tag_by_name("subject-overflow", &start, &end);
    let text = buf.text(&start, &end, false);
    let Some(offset) = git::subject_overflow_offset(&text) else {
        return;
    };
    let overflow = buf.iter_at_offset(offset as i32);
    buf.apply_tag_by_name("subject-overflow", &overflow, &end);
}

fn install_subject_overflow_tag(buf: &gtk::TextBuffer) {
    let tag = gtk::TextTag::builder().name("subject-overflow").build();
    let manager = adw::StyleManager::default();
    tag.set_foreground_rgba(Some(&subject_overflow_rgba(manager.is_dark())));
    buf.tag_table().add(&tag);
    manager.connect_dark_notify(clone!(
        #[strong]
        tag,
        move |manager| {
            tag.set_foreground_rgba(Some(&subject_overflow_rgba(manager.is_dark())));
        }
    ));
    buf.connect_changed(apply_subject_overflow);
}

fn wire_composer_focus(subject: &gtk::TextView, body: &gtk::TextView) {
    let subject_keys = gtk::EventControllerKey::new();
    subject_keys.connect_key_pressed(clone!(
        #[strong]
        body,
        move |_, key, _, mods| {
            if composer_ctrl_enter(key, mods) {
                glib::Propagation::Proceed
            } else if key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter {
                body.grab_focus();
                glib::Propagation::Stop
            } else {
                glib::Propagation::Proceed
            }
        }
    ));
    subject.add_controller(subject_keys);
    let body_keys = gtk::EventControllerKey::new();
    body_keys.connect_key_pressed(clone!(
        #[strong]
        subject,
        #[strong]
        body,
        move |_, key, _, _| {
            if key == gtk::gdk::Key::BackSpace {
                let buf = body.buffer();
                let insert = buf.iter_at_mark(&buf.get_insert());
                let has_selection = buf.selection_bounds().is_some();
                if comment_backspace_moves_to_subject(insert.offset(), has_selection) {
                    subject.grab_focus();
                    return glib::Propagation::Stop;
                }
            }
            glib::Propagation::Proceed
        }
    ));
    body.add_controller(body_keys);
}

/// Jump to the subject only at an empty caret on the first comment
/// character. A selection (including Select All) must stay in the comment
/// so Backspace can delete it.
#[must_use]
fn comment_backspace_moves_to_subject(insert_offset: i32, has_selection: bool) -> bool {
    insert_offset == 0 && !has_selection
}

#[must_use]
fn composer_ctrl_enter(key: gtk::gdk::Key, mods: gtk::gdk::ModifierType) -> bool {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let extra = mods.intersects(
        gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SHIFT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK,
    );
    ctrl && !extra && (key == gtk::gdk::Key::Return || key == gtk::gdk::Key::KP_Enter)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum SidebarKey {
    Prev,
    Next,
    PagePrev,
    PageNext,
    First,
    Last,
    Expand,
    Collapse,
    Activate,
    Escape,
    Stage,
    Unstage,
}

#[must_use]
fn sidebar_key(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
    in_composer: bool,
) -> Option<SidebarKey> {
    if in_composer {
        return None;
    }
    if mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK,
    ) {
        return None;
    }
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => Some(SidebarKey::Prev),
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => {
            Some(SidebarKey::Next)
        }
        gtk::gdk::Key::Page_Up | gtk::gdk::Key::KP_Page_Up => Some(SidebarKey::PagePrev),
        gtk::gdk::Key::Page_Down | gtk::gdk::Key::KP_Page_Down => Some(SidebarKey::PageNext),
        gtk::gdk::Key::Home | gtk::gdk::Key::KP_Home => Some(SidebarKey::First),
        gtk::gdk::Key::End | gtk::gdk::Key::KP_End => Some(SidebarKey::Last),
        gtk::gdk::Key::Right | gtk::gdk::Key::KP_Right | gtk::gdk::Key::rightarrow => {
            Some(SidebarKey::Expand)
        }
        gtk::gdk::Key::Left | gtk::gdk::Key::KP_Left | gtk::gdk::Key::leftarrow => {
            Some(SidebarKey::Collapse)
        }
        gtk::gdk::Key::Return | gtk::gdk::Key::KP_Enter => Some(SidebarKey::Activate),
        gtk::gdk::Key::plus | gtk::gdk::Key::KP_Add => Some(SidebarKey::Stage),
        gtk::gdk::Key::equal if shift => Some(SidebarKey::Stage),
        gtk::gdk::Key::minus | gtk::gdk::Key::KP_Subtract => Some(SidebarKey::Unstage),
        gtk::gdk::Key::Escape => Some(SidebarKey::Escape),
        _ => None,
    }
}

/// Step through a list. After Escape, `selected` is None and `cursor` is the
/// last place — arrows continue from there instead of jumping to the ends.
#[must_use]
fn list_nav_index(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = (len - 1) as i32;
    let from = match selected.or(cursor) {
        Some(i) => i as i32,
        None if delta > 0 => -1,
        None => last + 1,
    };
    Some((from + delta).clamp(0, last) as usize)
}

/// History nav: index 0 is the Changes button. With nothing selected, Down
/// starts at the first commit instead of landing on that button.
#[must_use]
fn history_step(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    if selected.is_none() && cursor.is_none() && delta > 0 {
        list_nav_index(len, Some(0), None, delta)
    } else {
        list_nav_index(len, selected, cursor, delta)
    }
}

/// First list row. `switcher_at_start` is History (Changes button is index 0).
#[must_use]
fn list_nav_home(len: usize, switcher_at_start: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    if switcher_at_start && len > 1 {
        Some(1)
    } else {
        Some(0)
    }
}

/// Last list row. `switcher_at_end` is Changes (History button is last).
#[must_use]
fn list_nav_end(len: usize, switcher_at_end: bool) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    if switcher_at_end && last > 0 {
        Some(last - 1)
    } else {
        Some(last)
    }
}

#[must_use]
fn sidebar_page_step(view_height: i32, row_height: i32) -> i32 {
    let row = row_height.max(1);
    if view_height < row {
        SIDEBAR_PAGE_FALLBACK
    } else {
        (view_height / row).max(1)
    }
}

#[must_use]
fn sidebar_row_height(allocated: i32) -> i32 {
    if (24..=56).contains(&allocated) {
        allocated
    } else {
        SIDEBAR_ROW_PX
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HistoryEscape {
    DeselectFile,
    Collapse,
}

/// Escape and Left step out one level: file, then expanded commit.
#[must_use]
fn history_escape_kind(file_selected: bool, expanded: bool) -> Option<HistoryEscape> {
    if file_selected {
        Some(HistoryEscape::DeselectFile)
    } else if expanded {
        Some(HistoryEscape::Collapse)
    } else {
        None
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum HistoryDrill {
    Expand,
    FirstFile,
    SelectFile,
}

/// Right and Enter step in: expand, then first file; Enter also re-selects.
#[must_use]
fn history_right_kind(on_file: bool, expanded: bool, file_count: usize) -> Option<HistoryDrill> {
    if on_file {
        None
    } else if !expanded {
        Some(HistoryDrill::Expand)
    } else if file_count > 0 {
        Some(HistoryDrill::FirstFile)
    } else {
        None
    }
}

#[must_use]
fn history_activate_kind(on_file: bool, expanded: bool, file_count: usize) -> Option<HistoryDrill> {
    if on_file {
        Some(HistoryDrill::SelectFile)
    } else {
        history_right_kind(false, expanded, file_count)
    }
}

#[must_use]
fn changes_nav_len(file_count: usize) -> usize {
    file_count.saturating_add(2)
}

/// Changes nav: index 0 is GitHub, last is History. From nothing, Down
/// starts at the first file instead of landing on GitHub.
#[must_use]
fn changes_step(
    len: usize,
    selected: Option<usize>,
    cursor: Option<usize>,
    delta: i32,
) -> Option<usize> {
    if selected.is_none() && cursor.is_none() && delta > 0 {
        list_nav_index(len, Some(0), None, delta)
    } else {
        list_nav_index(len, selected, cursor, delta)
    }
}

#[must_use]
fn history_nav_len(row_count: usize) -> usize {
    row_count.saturating_add(1)
}

#[must_use]
fn history_nav_items_from(expanded: &[bool], files: &[usize]) -> Vec<HistoryCursor> {
    let mut out = Vec::new();
    for (i, (is_open, n)) in expanded.iter().zip(files.iter()).enumerate() {
        out.push(HistoryCursor {
            commit: i,
            file: None,
        });
        if *is_open {
            for f in 0..*n {
                out.push(HistoryCursor {
                    commit: i,
                    file: Some(f),
                });
            }
        }
    }
    out
}

fn changes_files_active(reload: &HistoryReload) -> bool {
    reload.opened_repo.borrow().is_some()
        && reload.sidebar_mode.get() == git::SidebarMode::Changes
        && reload.sidebar_stack.visible_child_name().as_deref() != Some("wizard")
}

fn history_nav_active(reload: &HistoryReload) -> bool {
    reload.opened_repo.borrow().is_some()
        && reload.sidebar_mode.get() == git::SidebarMode::History
        && reload.sidebar_stack.visible_child_name().as_deref() != Some("wizard")
}

fn sync_changes_file_actions(reload: &HistoryReload) {
    let on = commits_files_active(reload);
    reload.stage_all_action.set_enabled(on);
    reload.unstage_all_action.set_enabled(on);
}

fn commits_files_active(reload: &HistoryReload) -> bool {
    changes_files_active(reload) && reload.changes.tab.get() == workdir::RepoTab::Commits
}

fn tree_files_active(reload: &HistoryReload) -> bool {
    changes_files_active(reload) && reload.changes.tab.get() == workdir::RepoTab::Repository
}

fn changes_nav_items(reload: &HistoryReload) -> Vec<(String, git::StatusSide)> {
    let mut items = Vec::new();
    collect_change_rows(
        &reload.changes.unstaged,
        git::StatusSide::Unstaged,
        &mut items,
    );
    collect_change_rows(&reload.changes.staged, git::StatusSide::Staged, &mut items);
    items
}

fn collect_change_rows(
    list: &gtk::ListBox,
    side: git::StatusSide,
    out: &mut Vec<(String, git::StatusSide)>,
) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if let Some(path) = change_row_path(&row) {
            out.push((path, side));
        }
        i += 1;
    }
}

fn handle_sidebar_key(
    window: &adw::ApplicationWindow,
    reload: &HistoryReload,
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> glib::Propagation {
    if reload.picker_open.get() {
        return glib::Propagation::Proceed;
    }
    let focus = gtk::prelude::RootExt::focus(window);
    if key == gtk::gdk::Key::Escape && reload.editor.find_bar_revealed() {
        reload.editor.hide_find();
        return glib::Propagation::Stop;
    }
    if focus.as_ref().is_some_and(|widget| {
        widget_has_css_ancestor(widget, "changes-composer")
            || widget_has_css_ancestor(widget, "history-branch")
            || widget_has_css_ancestor(widget, "picker-dropdown")
            || widget_has_css_ancestor(widget, "tools-session-list")
            // Proceed so tree copy/nav does not steal Ctrl+C/V/Z or arrows.
            || widget_has_css_ancestor(widget, "repo-editor")
            || widget_has_css_ancestor(widget, "repo-find")
            || widget_has_css_ancestor(widget, "repo-tree-filter")
    }) {
        return glib::Propagation::Proceed;
    }
    let in_tools = focus.as_ref().is_some_and(focus_is_tools_widget);
    if pane::tools_sidebar_keys_proceed(
        in_tools,
        key == gtk::gdk::Key::Escape,
        reload.tools_mode.get(),
    ) {
        return glib::Propagation::Proceed;
    }
    if key == gtk::gdk::Key::Escape && pane::tools_escape_hides(reload.tools_mode.get(), in_tools) {
        apply_tools_pane_mode(reload, pane::tools_hide(reload.tools_mode.get()));
        return glib::Propagation::Stop;
    }
    if tree_files_active(reload) {
        if let Some(edit) = tree_edit_from_gdk(key, mods) {
            handle_tree_edit(reload, edit);
            return glib::Propagation::Stop;
        }
    }
    let Some(action) = sidebar_key(key, mods, false) else {
        return glib::Propagation::Proceed;
    };
    match reload.sidebar_mode.get() {
        git::SidebarMode::Changes => handle_changes_sidebar_key(reload, action),
        git::SidebarMode::History => handle_history_sidebar_key(reload, action),
        git::SidebarMode::GitHub => handle_github_sidebar_key(reload, action),
    }
}

fn handle_changes_sidebar_key(reload: &HistoryReload, action: SidebarKey) -> glib::Propagation {
    if !changes_files_active(reload) {
        return glib::Propagation::Proceed;
    }
    if reload.changes.tab.get() == workdir::RepoTab::Repository {
        return handle_tree_sidebar_key(reload, action);
    }
    match action {
        SidebarKey::Prev => {
            if reload.changes.on_github_switcher.get() {
                reload.changes.to_github.emit_clicked();
                return glib::Propagation::Stop;
            }
            navigate_changes_file(reload, -1);
        }
        SidebarKey::Next => navigate_changes_file(reload, 1),
        SidebarKey::PagePrev => navigate_changes_file(reload, -changes_page_delta(reload)),
        SidebarKey::PageNext => navigate_changes_file(reload, changes_page_delta(reload)),
        SidebarKey::First => navigate_changes_edge(reload, true),
        SidebarKey::Last => navigate_changes_edge(reload, false),
        SidebarKey::Stage => {
            if reload.changes.on_switcher.get() || reload.changes.on_github_switcher.get() {
                return glib::Propagation::Stop;
            }
            stage_or_unstage_current(reload, true);
        }
        SidebarKey::Unstage => {
            if reload.changes.on_switcher.get() || reload.changes.on_github_switcher.get() {
                return glib::Propagation::Stop;
            }
            stage_or_unstage_current(reload, false);
        }
        SidebarKey::Escape => {
            if reload.changes.on_switcher.get() || reload.changes.on_github_switcher.get() {
                leave_changes_switcher(reload);
                return glib::Propagation::Stop;
            }
            if !sidebar_file_is_selected(
                git::SidebarMode::Changes,
                reload.changes.current.borrow().is_some(),
                false,
            ) {
                return glib::Propagation::Proceed;
            }
            clear_sidebar_file_preview(reload);
        }
        SidebarKey::Activate => {
            if reload.changes.on_github_switcher.get() {
                reload.changes.to_github.emit_clicked();
                return glib::Propagation::Stop;
            }
            if reload.changes.on_switcher.get() {
                clear_history_nav_highlights(reload);
                reload.history_nav_fresh.set(true);
                reload.changes.to_history.emit_clicked();
                return glib::Propagation::Stop;
            }
            if reload.changes.current.borrow().is_some() {
                return glib::Propagation::Stop;
            }
            let Some((path, side)) = reload.changes.cursor.borrow().clone() else {
                return glib::Propagation::Proceed;
            };
            activate_changes_file(reload, &path, side);
        }
        SidebarKey::Expand | SidebarKey::Collapse => return glib::Propagation::Proceed,
    }
    glib::Propagation::Stop
}

fn handle_history_sidebar_key(reload: &HistoryReload, action: SidebarKey) -> glib::Propagation {
    if !history_nav_active(reload) {
        return glib::Propagation::Proceed;
    }
    match action {
        SidebarKey::Prev => navigate_history(reload, -1),
        SidebarKey::Next => navigate_history(reload, 1),
        SidebarKey::PagePrev => navigate_history(reload, -history_page_delta(reload)),
        SidebarKey::PageNext => navigate_history(reload, history_page_delta(reload)),
        SidebarKey::First => navigate_history_edge(reload, true),
        SidebarKey::Last => navigate_history_edge(reload, false),
        SidebarKey::Expand => {
            if reload.history_on_switcher.get() {
                clear_changes_nav_place(reload);
                reload.to_changes.emit_clicked();
                return glib::Propagation::Stop;
            }
            if !history_drill(reload, false) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Activate => {
            if reload.history_on_switcher.get() {
                clear_changes_nav_place(reload);
                reload.to_changes.emit_clicked();
                return glib::Propagation::Stop;
            }
            if !history_drill(reload, true) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Collapse | SidebarKey::Escape => {
            if reload.history_on_switcher.get() {
                leave_history_switcher(reload);
                return glib::Propagation::Stop;
            }
            if !history_step_out(reload) {
                return glib::Propagation::Proceed;
            }
        }
        SidebarKey::Stage | SidebarKey::Unstage => return glib::Propagation::Proceed,
    }
    glib::Propagation::Stop
}

fn handle_github_sidebar_key(reload: &HistoryReload, action: SidebarKey) -> glib::Propagation {
    if reload.opened_repo.borrow().is_none() {
        return glib::Propagation::Proceed;
    }
    match action {
        SidebarKey::Next | SidebarKey::Activate | SidebarKey::Expand => {
            clear_changes_nav_place(reload);
            apply_sidebar_mode(
                reload,
                git::SidebarMode::Changes,
                SidebarModeReason::UserClick,
            );
            glib::Propagation::Stop
        }
        _ => glib::Propagation::Stop,
    }
}

#[must_use]
fn sidebar_file_is_selected(
    mode: git::SidebarMode,
    changes_file: bool,
    history_file: bool,
) -> bool {
    match mode {
        git::SidebarMode::Changes => changes_file,
        git::SidebarMode::History => history_file,
        git::SidebarMode::GitHub => false,
    }
}

fn changes_nav_place(
    reload: &HistoryReload,
    items: &[(String, git::StatusSide)],
) -> (Option<usize>, Option<usize>) {
    if reload.changes.on_github_switcher.get() {
        return (Some(0), Some(0));
    }
    let history = items.len().saturating_add(1);
    if reload.changes.on_switcher.get() {
        return (Some(history), Some(history));
    }
    let selected = reload
        .changes
        .current
        .borrow()
        .as_ref()
        .and_then(|(path, side)| items.iter().position(|(p, s)| p == path && s == side))
        .map(|i| i + 1);
    let cursor = reload
        .changes
        .cursor
        .borrow()
        .as_ref()
        .and_then(|(path, side)| items.iter().position(|(p, s)| p == path && s == side))
        .map(|i| i + 1);
    (selected, cursor)
}

fn apply_changes_nav(reload: &HistoryReload, next: usize, items: &[(String, git::StatusSide)]) {
    if next == 0 {
        focus_github_switcher(reload);
        return;
    }
    if next == items.len().saturating_add(1) {
        focus_changes_switcher(reload);
        return;
    }
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    let (path, side) = &items[next - 1];
    activate_changes_file(reload, path, *side);
}

fn navigate_changes_file(reload: &HistoryReload, delta: i32) {
    let items = changes_nav_items(reload);
    let len = changes_nav_len(items.len());
    let (selected, cursor) = changes_nav_place(reload, &items);
    let Some(next) = changes_step(len, selected, cursor, delta) else {
        return;
    };
    apply_changes_nav(reload, next, &items);
}

fn navigate_changes_edge(reload: &HistoryReload, home: bool) {
    let items = changes_nav_items(reload);
    let len = changes_nav_len(items.len());
    let next = if home {
        list_nav_home(len, true)
    } else {
        list_nav_end(len, true)
    };
    let Some(next) = next else {
        return;
    };
    apply_changes_nav(reload, next, &items);
}

fn clear_changes_nav_place(reload: &HistoryReload) {
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.current.replace(None);
    reload.changes.cursor.replace(None);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    clear_change_row_highlights(reload);
}

fn changes_page_delta(reload: &HistoryReload) -> i32 {
    let row = reload
        .changes
        .unstaged
        .row_at_index(0)
        .or_else(|| reload.changes.staged.row_at_index(0));
    let row_h = sidebar_row_height(row.map(|r| r.height()).unwrap_or(0));
    sidebar_page_step(
        widget_viewport_height(reload.changes.unstaged.upcast_ref()),
        row_h,
    )
}

fn focus_changes_switcher(reload: &HistoryReload) {
    reload.changes.on_switcher.set(true);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_github.remove_css_class("nav-cursor");
    clear_change_row_highlights(reload);
    if reload.changes.current.borrow().is_some() {
        reload.changes.current.replace(None);
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        reload.preview.show_none();
    }
    reload.changes.to_history.add_css_class("nav-cursor");
    let _ = reload.changes.to_history.grab_focus();
}

fn focus_github_switcher(reload: &HistoryReload) {
    reload.changes.on_github_switcher.set(true);
    reload.changes.on_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    clear_change_row_highlights(reload);
    if reload.changes.current.borrow().is_some() {
        reload.changes.current.replace(None);
        reload.preview.set_empty_copy(
            "Select a file",
            "Choose a path in the sidebar to compare before and after.",
        );
        reload.preview.show_none();
    }
    reload.changes.to_github.add_css_class("nav-cursor");
    let _ = reload.changes.to_github.grab_focus();
}

fn leave_changes_switcher(reload: &HistoryReload) {
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    park_changes_cursor(reload);
}

fn activate_changes_file(reload: &HistoryReload, path: &str, side: git::StatusSide) {
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if change_row_path(&row).as_deref() == Some(path) {
            show_change_sides(reload, path, side, &row);
            row.grab_focus();
            return;
        }
        i += 1;
    }
}

fn park_changes_cursor(reload: &HistoryReload) {
    clear_change_row_highlights(reload);
    let Some((path, side)) = reload.changes.cursor.borrow().clone() else {
        return;
    };
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    highlight_change_row_class(list, &path, "nav-cursor");
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if change_row_path(&row).as_deref() == Some(path.as_str()) {
            row.grab_focus();
            return;
        }
        i += 1;
    }
}

fn history_nav_items(reload: &HistoryReload) -> Vec<HistoryCursor> {
    let expanders = reload.expanders.borrow();
    let expanded: Vec<bool> = expanders
        .iter()
        .map(adw::ExpanderRow::is_expanded)
        .collect();
    let files: Vec<usize> = expanders
        .iter()
        .map(|row| expander_file_rows(row).len())
        .collect();
    history_nav_items_from(&expanded, &files)
}

fn expander_file_rows(expander: &adw::ExpanderRow) -> Vec<gtk::ListBoxRow> {
    let mut out = Vec::new();
    collect_css_list_rows(expander.upcast_ref(), "commit-file", &mut out);
    out
}

fn collect_css_list_rows(widget: &gtk::Widget, class: &str, out: &mut Vec<gtk::ListBoxRow>) {
    if let Ok(row) = widget.clone().downcast::<gtk::ListBoxRow>() {
        if row.has_css_class(class) {
            out.push(row);
            return;
        }
    }
    let mut child = widget.first_child();
    while let Some(node) = child {
        collect_css_list_rows(&node, class, out);
        child = node.next_sibling();
    }
}

fn history_cursor_index(items: &[HistoryCursor], cursor: Option<HistoryCursor>) -> Option<usize> {
    cursor.and_then(|cur| items.iter().position(|item| *item == cur))
}

fn history_selected_index(reload: &HistoryReload, items: &[HistoryCursor]) -> Option<usize> {
    if reload.selected_file.borrow().is_some() {
        return history_cursor_index(items, reload.history_cursor.get());
    }
    let cursor = reload.history_cursor.get()?;
    if cursor.file.is_some() {
        return None;
    }
    history_cursor_index(items, Some(cursor))
}

fn history_nav_place(
    reload: &HistoryReload,
    rows: &[HistoryCursor],
) -> (Option<usize>, Option<usize>) {
    if reload.history_nav_fresh.get() {
        reload.history_nav_fresh.set(false);
        return (None, None);
    }
    if reload.history_on_switcher.get() {
        return (Some(0), Some(0));
    }
    (
        history_selected_index(reload, rows).map(|i| i + 1),
        history_cursor_index(rows, reload.history_cursor.get()).map(|i| i + 1),
    )
}

fn apply_history_nav(reload: &HistoryReload, next: usize, rows: &[HistoryCursor]) {
    if next == 0 {
        focus_history_switcher(reload);
        return;
    }
    apply_history_cursor(reload, rows[next - 1], true);
}

fn navigate_history(reload: &HistoryReload, delta: i32) {
    let rows = history_nav_items(reload);
    let len = history_nav_len(rows.len());
    let (selected, cursor) = history_nav_place(reload, &rows);
    let Some(next) = history_step(len, selected, cursor, delta) else {
        return;
    };
    apply_history_nav(reload, next, &rows);
}

fn navigate_history_edge(reload: &HistoryReload, home: bool) {
    let rows = history_nav_items(reload);
    let len = history_nav_len(rows.len());
    let next = if home {
        list_nav_home(len, true)
    } else {
        list_nav_end(len, false)
    };
    let Some(next) = next else {
        return;
    };
    apply_history_nav(reload, next, &rows);
}

fn history_page_delta(reload: &HistoryReload) -> i32 {
    let row_h = sidebar_row_height(
        reload
            .expanders
            .borrow()
            .first()
            .map(|row| row.height())
            .unwrap_or(0),
    );
    sidebar_page_step(widget_viewport_height(reload.list.upcast_ref()), row_h)
}

fn widget_viewport_height(widget: &gtk::Widget) -> i32 {
    let mut node = Some(widget.clone());
    while let Some(current) = node {
        if let Ok(scroll) = current.clone().downcast::<gtk::ScrolledWindow>() {
            let page = scroll.vadjustment().page_size() as i32;
            if page > 0 {
                return page;
            }
            return scroll.height();
        }
        node = current.parent();
    }
    widget.height()
}

fn focus_history_switcher(reload: &HistoryReload) {
    reload.history_nav_fresh.set(false);
    reload.history_on_switcher.set(true);
    clear_history_nav_highlights(reload);
    if reload.selected_file.borrow().is_some() {
        clear_file_selection(&reload.selected_file, &reload.preview);
    }
    reload.preview.set_empty_copy(
        "Select a file",
        "Expand a commit and choose a file to compare before and after.",
    );
    reload.preview.show_none();
    reload.to_changes.add_css_class("nav-cursor");
    let _ = reload.to_changes.grab_focus();
}

fn leave_history_switcher(reload: &HistoryReload) {
    reload.history_on_switcher.set(false);
    reload.to_changes.remove_css_class("nav-cursor");
    if let Some(cursor) = reload.history_cursor.get() {
        apply_history_cursor(reload, cursor, false);
    } else {
        let _ = reload.to_changes.grab_focus();
    }
}

fn history_drill(reload: &HistoryReload, activate: bool) -> bool {
    let items = history_nav_items(reload);
    if items.is_empty() {
        return false;
    }
    let cursor = match reload.history_cursor.get() {
        Some(cursor) => cursor,
        None => {
            apply_history_cursor(reload, items[0], false);
            items[0]
        }
    };
    let expanders = reload.expanders.borrow();
    let Some(expander) = expanders.get(cursor.commit) else {
        return false;
    };
    let file_count = expander_file_rows(expander).len();
    let kind = if activate {
        history_activate_kind(cursor.file.is_some(), expander.is_expanded(), file_count)
    } else {
        history_right_kind(cursor.file.is_some(), expander.is_expanded(), file_count)
    };
    let Some(kind) = kind else {
        return false;
    };
    match kind {
        HistoryDrill::Expand => {
            expander.set_expanded(true);
            apply_history_cursor(
                reload,
                HistoryCursor {
                    commit: cursor.commit,
                    file: None,
                },
                false,
            );
        }
        HistoryDrill::FirstFile => {
            if !expander.is_expanded() {
                expander.set_expanded(true);
            }
            apply_history_cursor(
                reload,
                HistoryCursor {
                    commit: cursor.commit,
                    file: Some(0),
                },
                true,
            );
        }
        HistoryDrill::SelectFile => apply_history_cursor(reload, cursor, true),
    }
    true
}

fn history_step_out(reload: &HistoryReload) -> bool {
    let cursor = reload.history_cursor.get();
    let expanded = cursor.and_then(|cur| {
        reload
            .expanders
            .borrow()
            .get(cur.commit)
            .map(adw::ExpanderRow::is_expanded)
    });
    let Some(kind) = history_escape_kind(
        reload.selected_file.borrow().is_some(),
        expanded.unwrap_or(false),
    ) else {
        return false;
    };
    match kind {
        HistoryEscape::DeselectFile => {
            clear_file_selection(&reload.selected_file, &reload.preview);
            if let Some(cursor) = cursor {
                apply_history_cursor(reload, cursor, false);
            }
        }
        HistoryEscape::Collapse => {
            if let Some(cursor) = cursor {
                if let Some(expander) = reload.expanders.borrow().get(cursor.commit) {
                    expander.set_expanded(false);
                }
                apply_history_cursor(
                    reload,
                    HistoryCursor {
                        commit: cursor.commit,
                        file: None,
                    },
                    false,
                );
            }
        }
    }
    true
}

fn apply_history_cursor(reload: &HistoryReload, cursor: HistoryCursor, select_file: bool) {
    reload.history_nav_fresh.set(false);
    reload.history_on_switcher.set(false);
    reload.to_changes.remove_css_class("nav-cursor");
    reload.history_cursor.set(Some(cursor));
    clear_history_nav_highlights(reload);
    let expanders = reload.expanders.borrow();
    let Some(expander) = expanders.get(cursor.commit) else {
        return;
    };
    match cursor.file {
        None => {
            expander.add_css_class("nav-cursor");
            let _ = expander.grab_focus();
            if reload.selected_file.borrow().is_some() {
                clear_file_selection(&reload.selected_file, &reload.preview);
            }
            reload.preview.set_empty_copy(
                "Select a file",
                "Expand a commit and choose a file to compare before and after.",
            );
            reload.preview.show_none();
        }
        Some(index) => {
            let files = expander_file_rows(expander);
            let Some(row) = files.get(index) else {
                expander.add_css_class("nav-cursor");
                let _ = expander.grab_focus();
                return;
            };
            row.add_css_class("nav-cursor");
            if select_file {
                row.activate();
            }
            let _ = row.grab_focus();
        }
    }
}

fn clear_history_nav_highlights(reload: &HistoryReload) {
    reload.to_changes.remove_css_class("nav-cursor");
    for expander in reload.expanders.borrow().iter() {
        expander.remove_css_class("nav-cursor");
        for row in expander_file_rows(expander) {
            row.remove_css_class("nav-cursor");
        }
    }
}

fn history_locate_file(reload: &HistoryReload, row: &gtk::ListBoxRow) -> Option<HistoryCursor> {
    for (commit, expander) in reload.expanders.borrow().iter().enumerate() {
        for (file, candidate) in expander_file_rows(expander).iter().enumerate() {
            if candidate == row {
                return Some(HistoryCursor {
                    commit,
                    file: Some(file),
                });
            }
        }
    }
    None
}

fn forget_selected_file_under(reload: &HistoryReload, ancestor: &gtk::Widget) {
    let Some(row) = reload.selected_file.borrow().clone() else {
        return;
    };
    if row.upcast_ref::<gtk::Widget>() == ancestor || row.is_ancestor(ancestor) {
        clear_file_selection(&reload.selected_file, &reload.preview);
    }
}

fn stage_or_unstage_current(reload: &HistoryReload, stage: bool) {
    let Some((path, side)) = reload.changes.current.borrow().clone() else {
        return;
    };
    if stage && side != git::StatusSide::Unstaged {
        return;
    }
    if !stage && side != git::StatusSide::Staged {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let result = if stage {
        git::stage_path(&repo, Path::new(&path))
    } else {
        git::unstage_path(&repo, Path::new(&path))
    };
    match result {
        Ok(()) => refresh_changes(reload),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

fn apply_tools_pane_mode(reload: &HistoryReload, mode: ToolsPaneMode) {
    if reload.ignore_tools.get() {
        return;
    }
    reload.ignore_tools.set(true);
    let prev = reload.tools_mode.get();
    reload.tools_mode.set(mode);
    let split = &reload.tools_split;
    let want_show = pane::tools_pane_show_sidebar(mode);
    let want_collapsed = pane::tools_pane_collapsed(mode);
    if want_show {
        ensure_tools_terminal_tab(reload);
        // Pin first: collapsing otherwise hides the sidebar, then
        // set_show_sidebar(true) slides it out again.
        split.set_pin_sidebar(pane::tools_split_pin_sidebar(mode));
        if split.is_collapsed() != want_collapsed {
            split.set_collapsed(want_collapsed);
        }
        if !split.shows_sidebar() {
            split.set_show_sidebar(true);
        }
    } else {
        if split.shows_sidebar() {
            split.set_show_sidebar(false);
        }
        if !split.is_collapsed() {
            split.set_collapsed(true);
        }
        split.set_pin_sidebar(false);
    }
    split.set_enable_hide_gesture(pane::tools_enable_hide_gesture(mode));
    if pane::tools_shifts_layout(mode) {
        split.add_css_class("tools-docked");
    } else {
        split.remove_css_class("tools-docked");
    }
    if reload.tools_toggle.is_active() != want_show {
        reload.tools_toggle.set_active(want_show);
    }
    sync_tools_full_button(reload);
    reload
        .preview
        .set_after_only(pane::tools_preview_after_only(mode));
    reload.editor.on_tools_overlay(want_show);
    reload.preview.play_preview_slide(
        pane::tools_preview_slide_to(mode, reload.tools_expanded.get()),
        pane::tools_preview_slide_animates(prev, mode),
    );
    if want_show {
        start_tools_width_sync(reload);
        sync_tools_pane_width(reload);
        grab_tools_terminal_focus(reload);
        tools_split_enable_content(split, mode);
    } else {
        reload.tools_extent_sig.set(0);
    }
    reload.ignore_tools.set(false);
}

fn sync_tools_pane_width(reload: &HistoryReload) {
    let mode = reload.tools_mode.get();
    if !pane::tools_pane_show_sidebar(mode) {
        return;
    }
    let total = reload.tools_split.width();
    if total <= 0 {
        return;
    }
    let progress = reload.preview.slide_progress.get();
    let sig = pane::tools_extent_sig(mode, total, progress);
    if sig == reload.tools_extent_sig.get() {
        return;
    }
    reload.tools_extent_sig.set(sig);
    let (min, max, frac) = pane::tools_sidebar_extent(mode, total, progress);
    reload.tools_split.set_min_sidebar_width(min);
    reload.tools_split.set_max_sidebar_width(max);
    reload.tools_split.set_sidebar_width_fraction(frac);
}

fn start_tools_width_sync(reload: &HistoryReload) {
    if reload.tools_width_tick.get() {
        return;
    }
    reload.tools_width_tick.set(true);
    reload.tools_split.add_tick_callback(clone!(
        #[strong]
        reload,
        move |_, _| {
            if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
                reload.tools_width_tick.set(false);
                reload.tools_extent_sig.set(0);
                return glib::ControlFlow::Break;
            }
            sync_tools_pane_width(&reload);
            glib::ControlFlow::Continue
        }
    ));
}

/// OverlaySplitView puts a click-away shield over the content. That blocked
/// scrolling the file preview while Tools was open. Showing the overlay also
/// clears `can_focus` on the content bin, which blocked the Repository editor.
fn tools_split_passthrough_preview(split: &adw::OverlaySplitView) {
    let mut child = split.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        if pane::tools_overlay_is_click_shield(
            widget.css_name().as_str(),
            widget.first_child().is_some(),
        ) {
            widget.set_can_target(false);
        }
        child = next;
    }
}

fn tools_split_enable_content(split: &adw::OverlaySplitView, mode: ToolsPaneMode) {
    tools_split_passthrough_preview(split);
    if !pane::tools_overlay_keeps_content_input(mode) {
        return;
    }
    let mut child = split.first_child();
    while let Some(widget) = child {
        let next = widget.next_sibling();
        let classes = widget.css_classes();
        let class_refs: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
        if pane::tools_overlay_is_content_bin(
            widget.css_name().as_str(),
            widget.first_child().is_some(),
            &class_refs,
        ) {
            widget.set_can_focus(true);
        }
        child = next;
    }
}

fn apply_tools_expanded(reload: &HistoryReload, expanded: bool) {
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        return;
    }
    if reload.tools_expanded.get() == expanded {
        sync_tools_full_button(reload);
        return;
    }
    reload.tools_expanded.set(expanded);
    sync_tools_full_button(reload);
    reload.preview.play_preview_slide(
        pane::tools_preview_slide_to(reload.tools_mode.get(), expanded),
        pane::tools_cover_animates(),
    );
}

fn sync_tools_full_button(reload: &HistoryReload) {
    let expanded = reload.tools_expanded.get();
    if reload.tools_full.is_active() != expanded {
        let held = reload.ignore_tools.replace(true);
        reload.tools_full.set_active(expanded);
        reload.ignore_tools.set(held);
    }
    if expanded {
        reload.tools_full.set_icon_name("window-restore-symbolic");
        reload
            .tools_full
            .set_tooltip_text(Some("Restore pane width"));
        reload
            .tools_full
            .update_property(&[gtk::accessible::Property::Label("Restore pane width")]);
    } else {
        reload.tools_full.set_icon_name("window-maximize-symbolic");
        reload.tools_full.set_tooltip_text(Some("Maximize pane"));
        reload
            .tools_full
            .update_property(&[gtk::accessible::Property::Label("Maximize pane")]);
    }
}

const TOOLS_PANE_CSS: &str = "
.tools-pane-tabs button.tools-maximize,
.tools-pane-tabs button.tools-new-tab,
.tools-pane-tabs button.tools-sessions {
  min-width: 34px;
  min-height: 34px;
  max-width: 34px;
  max-height: 34px;
  padding: 0;
}
.tools-pane-tabs button.tools-sessions-menu {
  min-height: 34px;
  padding: 0 2px;
}
.tools-pane-tabs button.tools-maximize image {
  -gtk-icon-size: 20px;
}
";

fn install_tools_pane_css() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let provider = gtk::CssProvider::new();
        provider.load_from_string(TOOLS_PANE_CSS);
        if let Some(display) = gtk::gdk::Display::default() {
            gtk::style_context_add_provider_for_display(
                &display,
                &provider,
                gtk::STYLE_PROVIDER_PRIORITY_APPLICATION,
            );
        }
    });
}

fn build_tools_pane() -> (
    adw::ToolbarView,
    adw::TabView,
    gtk::Button,
    gtk::ToggleButton,
    gtk::Button,
    gtk::MenuButton,
    gtk::Stack,
    gtk::ListBox,
) {
    install_tools_pane_css();
    let full = gtk::ToggleButton::builder()
        .icon_name("window-maximize-symbolic")
        .tooltip_text("Maximize pane")
        .has_frame(false)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "tools-maximize"])
        .build();
    full.update_property(&[gtk::accessible::Property::Label("Maximize pane")]);
    let new_tab = gtk::Button::builder()
        .icon_name("tab-new-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "New tab",
            "<Control><Shift>t",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "tools-new-tab"])
        .build();
    new_tab.update_property(&[gtk::accessible::Property::Label("New tab")]);
    let sessions = gtk::Button::builder()
        .icon_name("view-paged-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Switch session",
            "<Control>equal",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .sensitive(false)
        .css_classes(["flat", "tools-sessions"])
        .build();
    sessions.update_property(&[gtk::accessible::Property::Label("Switch session")]);
    let sessions_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["tools-session-list"])
        .build();
    sessions_list.set_can_focus(true);
    let sessions_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .propagate_natural_width(true)
        .propagate_natural_height(true)
        .max_content_height(280)
        .child(&sessions_list)
        .build();
    let sessions_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .child(&sessions_scroll)
        .build();
    let sessions_menu = gtk::MenuButton::builder()
        .icon_name("view-paged-symbolic")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Switch session",
            "<Control>equal",
        ))
        .has_frame(false)
        .valign(gtk::Align::Center)
        .always_show_arrow(true)
        .sensitive(false)
        .css_classes(["flat", "tools-sessions-menu"])
        .popover(&sessions_popover)
        .build();
    sessions_menu.update_property(&[gtk::accessible::Property::Label("Switch session")]);
    let sessions_list_focus = sessions_list.clone();
    sessions_popover.connect_show(move |_| {
        glib::idle_add_local_once(clone!(
            #[strong]
            sessions_list_focus,
            move || {
                if let Some(row) = sessions_list_focus.selected_row() {
                    let _ = row.grab_focus();
                } else {
                    let _ = sessions_list_focus.grab_focus();
                }
            }
        ));
    });
    let sessions_stack = gtk::Stack::new();
    sessions_stack.add_named(&sessions, Some("cycle"));
    sessions_stack.add_named(&sessions_menu, Some("menu"));
    sessions_stack.set_visible_child_name("cycle");
    let start = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    start.append(&full);
    start.append(&new_tab);
    let tabs = adw::TabView::new();
    tabs.set_vexpand(true);
    let bar = adw::TabBar::new();
    bar.add_css_class("tools-pane-tabs");
    bar.set_view(Some(&tabs));
    bar.set_autohide(false);
    bar.set_hexpand(true);
    bar.set_start_action_widget(Some(&start));
    bar.set_end_action_widget(Some(&sessions_stack));
    let pane = adw::ToolbarView::new();
    pane.add_css_class("tools-pane");
    pane.upcast_ref::<gtk::Widget>()
        .update_property(&[gtk::accessible::Property::Label("Tools")]);
    pane.add_top_bar(&bar);
    pane.set_content(Some(&tabs));
    (
        pane,
        tabs,
        new_tab,
        full,
        sessions,
        sessions_menu,
        sessions_stack,
        sessions_list,
    )
}

fn add_tools_terminal_tab(reload: &HistoryReload) {
    let expected = pane::tools_tab_count_after_new(reload.tools_tabs.n_pages() as u32);
    let serial = pane::tools_next_tab_serial(reload.tools_tab_serial.get());
    reload.tools_tab_serial.set(serial);
    let title = pane::tools_tab_title(serial);
    let repo = reload.opened_repo.borrow().clone();
    let child = terminal::tools_tab_child(repo.as_deref(), &reload.tools_live_pty);
    let page = reload.tools_tabs.append(&child);
    page.set_title(&title);
    if let Some(repo) = repo.as_ref() {
        page.set_keyword(&pane::tools_tab_id(serial, repo));
        reload
            .tools_repo_last
            .borrow_mut()
            .insert(repo.clone(), serial);
    }
    bind_tools_tab_title(&page, &title);
    bind_tools_tab_exit(reload, &page);
    bind_tools_tab_session(reload, &page, serial);
    debug_assert_eq!(reload.tools_tabs.n_pages() as u32, expected);
    grab_tools_terminal_focus(reload);
}

fn activate_new_tools_tab(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    let hidden = !pane::tools_pane_show_sidebar(reload.tools_mode.get());
    let was_empty = pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32);
    if hidden {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
    if !(hidden && was_empty) {
        add_tools_terminal_tab(reload);
    }
}

fn bind_tools_tab_title(page: &adw::TabPage, fallback: &str) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    page.set_title(&pane::tools_tab_label(
        terminal::xterm_title(&term).as_deref(),
        fallback,
    ));
    let fallback = fallback.to_string();
    term.connect_termprop_changed(
        None,
        clone!(
            #[weak]
            page,
            move |term, prop| {
                if prop != terminal::XTERM_TITLE_TERMPROP {
                    return;
                }
                page.set_title(&pane::tools_tab_label(
                    terminal::xterm_title(term).as_deref(),
                    &fallback,
                ));
            }
        ),
    );
}

fn bind_tools_tab_exit(reload: &HistoryReload, page: &adw::TabPage) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    term.connect_child_exited(clone!(
        #[strong]
        reload,
        #[weak]
        page,
        move |_, _| {
            glib::idle_add_local_once(clone!(
                #[strong]
                reload,
                #[weak]
                page,
                move || {
                    if reload.tools_tabs.page_position(&page) < 0 {
                        return;
                    }
                    reload.tools_tabs.close_page(&page);
                }
            ));
        }
    ));
}

fn bind_tools_tab_session(reload: &HistoryReload, page: &adw::TabPage, serial: u32) {
    let Ok(term) = page.child().downcast::<vte4::Terminal>() else {
        return;
    };
    term.connect_commit(clone!(
        #[strong]
        reload,
        move |_, text, _| {
            if !pane::tools_tab_is_session(!text.is_empty()) {
                return;
            }
            if !reload.tools_active.borrow_mut().insert(serial) {
                return;
            }
            sync_tools_session_switcher(&reload);
            sync_library_session_dots(&reload);
        }
    ));
}

fn ensure_tools_terminal_tab(reload: &HistoryReload) {
    if pane::tools_open_creates_first_tab(reload.tools_tabs.n_pages() as u32) {
        add_tools_terminal_tab(reload);
    }
}

fn close_all_tools_tabs(reload: &HistoryReload) {
    reload.tools_ignore_tabs.set(true);
    let view = &reload.tools_tabs;
    while view.n_pages() > 0 {
        view.close_page(&view.nth_page(0));
    }
    let park = &reload.tools_park;
    while park.n_pages() > 0 {
        park.close_page(&park.nth_page(0));
    }
    reload.tools_ignore_tabs.set(false);
    reload.tools_tab_serial.set(0);
    reload.tools_repo_last.borrow_mut().clear();
    reload.tools_active.borrow_mut().clear();
    sync_tools_session_switcher(reload);
    reload.tools_live_pty.set(pane::tools_live_pty_after_unload(
        reload.tools_live_pty.get(),
    ));
}

fn apply_sidebar_mode(reload: &HistoryReload, mode: git::SidebarMode, reason: SidebarModeReason) {
    if matches!(mode, git::SidebarMode::History | git::SidebarMode::GitHub)
        && editor_needs_leave(reload)
    {
        match reason {
            SidebarModeReason::UserClick => {
                prompt_save_editor(reload, PendingLeave::Sidebar { mode, reason });
                return;
            }
            SidebarModeReason::Programmatic => return,
            SidebarModeReason::OpenRepo | SidebarModeReason::Unload => {}
        }
    }
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    reload.history_on_switcher.set(false);
    reload.to_changes.remove_css_class("nav-cursor");
    reload.github_to_changes.remove_css_class("nav-cursor");
    reload.conflicts.to_github.remove_css_class("nav-cursor");
    if mode != git::SidebarMode::History {
        reload.history_nav_fresh.set(false);
    }
    let from = reload.sidebar_mode.get();
    let (min, max, fraction) = sidebar_width_preset(mode);
    reload.split.set_min_sidebar_width(min);
    reload.split.set_max_sidebar_width(max);
    reload.split.set_sidebar_width_fraction(fraction);
    let slide = if sidebar_mode_animates(reason) {
        sidebar_slide(from, mode)
    } else {
        SidebarSlide::None
    };
    reload
        .sidebar_stack
        .set_transition_type(sidebar_stack_transition(slide));
    reload.sidebar_mode.set(mode);
    reload.split.queue_allocate();
    let repo_open = reload.opened_repo.borrow().is_some();
    reload
        .branches
        .set_visible(repo_open && mode != git::SidebarMode::GitHub);
    match mode {
        git::SidebarMode::History => {
            reload
                .sidebar_stack
                .set_visible_child_name(sidebar_stack_child(mode));
            reload
                .content_host
                .set_visible_child_name(sidebar_content_child(mode));
            reload.changes.composer.set_visible(false);
            reload.preview.set_empty_copy(
                "Select a file",
                "Expand a commit and choose a file to compare before and after.",
            );
            reload.preview.show_none();
        }
        git::SidebarMode::Changes => {
            if let Some(row) = reload.selected_file.borrow_mut().take() {
                row.remove_css_class("selected");
            }
            refresh_changes(reload);
            maybe_select_changes_branch(reload);
        }
        git::SidebarMode::GitHub => {
            if let Some(row) = reload.selected_file.borrow_mut().take() {
                row.remove_css_class("selected");
            }
            reload.changes.current.replace(None);
            reload.changes.composer.set_visible(false);
            reload
                .sidebar_stack
                .set_visible_child_name(sidebar_stack_child(mode));
            reload
                .content_host
                .set_visible_child_name(sidebar_content_child(mode));
            reload.preview.show_none();
            sync_github_home(reload);
        }
    }
    if mode != git::SidebarMode::GitHub {
        sync_github_browser_actions(
            reload,
            github::GithubBrowserChrome {
                show_open: false,
                show_compare: false,
                show_new_pr: false,
            },
        );
    }
    sync_changes_file_actions(reload);
}

/// Repo-only HeaderBar chrome and Fetch/Push. Hidden until a worktree is open.
fn repo_chrome_visible(repo_open: bool) -> bool {
    repo_open
}

fn sync_repo_chrome(reload: &HistoryReload) {
    let visible = repo_chrome_visible(reload.opened_repo.borrow().is_some());
    reload.history_toggle.set_visible(visible);
    reload.tools_toggle.set_visible(visible);
    reload
        .branches
        .set_visible(visible && reload.sidebar_mode.get() != git::SidebarMode::GitHub);
    reload.toggle_history.set_enabled(visible);
    reload.toggle_tools.set_enabled(visible);
    reload.new_tools_tab.set_enabled(visible);
    reload.show_changes.set_enabled(visible);
    reload.show_history.set_enabled(visible);
    reload.show_github.set_enabled(visible);
    reload.sidebar_up.set_enabled(visible);
    reload.sidebar_down.set_enabled(visible);
    reload.fetch.set_enabled(visible);
    reload.push.set_enabled(visible);
    reload.close_repository.set_enabled(visible);
    reload
        .save_file
        .set_enabled(visible && reload.editor.is_dirty());
    sync_changes_file_actions(reload);
}

fn activate_history_mode(reload: &HistoryReload) {
    apply_sidebar_mode(reload, git::SidebarMode::History, SidebarModeReason::Unload);
}

fn github_home_action_button(label: &str, action: &str) -> gtk::Button {
    gtk::Button::builder()
        .label(label)
        .action_name(action)
        .halign(gtk::Align::Center)
        .css_classes(["pill"])
        .build()
}

fn build_github_home_pane() -> GitHubHomePane {
    let sign_in = gtk::Button::builder()
        .label(github::AccountChrome::SIGN_IN_LABEL)
        .action_name("win.github-sign-in")
        .halign(gtk::Align::Center)
        .css_classes(["pill", "suggested-action"])
        .build();
    let open_repo = github_home_action_button("Open on GitHub", "win.github-open-repo");
    let compare = github_home_action_button("Compare", "win.github-compare");
    let new_pr = github_home_action_button("Open pull request", "win.github-new-pr");
    let refresh_repos =
        github_home_action_button("Refresh repositories", "win.github-refresh-repos");
    refresh_repos.set_visible(false);
    let create_repo = github_home_action_button("Create repository", "win.github-create-repo");
    create_repo.set_visible(false);
    let refresh_pulls =
        github_home_action_button("Refresh pull requests", "win.github-refresh-pulls");
    refresh_pulls.set_visible(false);
    let refresh_issues = github_home_action_button("Refresh issues", "win.github-refresh-issues");
    refresh_issues.set_visible(false);
    let open_pull = github_home_action_button("Open in browser", "win.github-open-pull");
    open_pull.set_visible(false);
    let page_actions = gtk::Box::new(gtk::Orientation::Vertical, 8);
    page_actions.set_halign(gtk::Align::Center);
    page_actions.append(&sign_in);
    page_actions.append(&open_repo);
    page_actions.append(&compare);
    page_actions.append(&new_pr);
    page_actions.append(&refresh_repos);
    page_actions.append(&create_repo);
    page_actions.append(&refresh_pulls);
    page_actions.append(&refresh_issues);
    page_actions.append(&open_pull);
    let content = adw::StatusPage::builder()
        .title(github::AccountChrome::SIGN_IN_LABEL)
        .icon_name("web-browser-symbolic")
        .build();
    content.set_child(Some(&page_actions));
    let login_label = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["heading"])
        .visible(false)
        .build();
    let repo_label = gtk::Label::builder()
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let repos_heading = gtk::Label::builder()
        .label("GitHub repositories")
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .visible(false)
        .build();
    let repos_empty = gtk::Label::builder()
        .label("Refresh to list repositories on GitHub.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let repos_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let repos_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    repos_scroll.set_child(Some(&repos_list));
    let pulls_heading = gtk::Button::builder()
        .label("Pull requests")
        .halign(gtk::Align::Start)
        .has_frame(false)
        .css_classes(["flat", "heading"])
        .visible(false)
        .build();
    let pulls_empty = gtk::Label::builder()
        .label("Refresh to list pull requests for this repository.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let pulls_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let pulls_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    pulls_scroll.set_child(Some(&pulls_list));
    let issues_heading = gtk::Button::builder()
        .label("Issues")
        .halign(gtk::Align::Start)
        .has_frame(false)
        .css_classes(["flat", "heading"])
        .visible(false)
        .build();
    let issues_empty = gtk::Label::builder()
        .label("Refresh to list issues for this repository.")
        .halign(gtk::Align::Start)
        .wrap(true)
        .xalign(0.0)
        .css_classes(["dim-label"])
        .visible(false)
        .build();
    let issues_list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .visible(false)
        .build();
    let issues_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .build();
    issues_scroll.set_child(Some(&issues_list));
    let sidebar = gtk::Box::new(gtk::Orientation::Vertical, 8);
    sidebar.set_vexpand(true);
    sidebar.set_margin_start(12);
    sidebar.set_margin_end(12);
    sidebar.set_margin_top(12);
    sidebar.append(&login_label);
    sidebar.append(&repo_label);
    sidebar.append(&repos_heading);
    sidebar.append(&repos_empty);
    sidebar.append(&repos_scroll);
    sidebar.append(&pulls_heading);
    sidebar.append(&pulls_empty);
    sidebar.append(&pulls_scroll);
    sidebar.append(&issues_heading);
    sidebar.append(&issues_empty);
    sidebar.append(&issues_scroll);
    GitHubHomePane {
        content,
        sidebar,
        sign_in,
        login_label,
        repo_label,
        open_repo,
        compare,
        new_pr,
        refresh_repos,
        create_repo,
        repos_heading,
        repos_empty,
        repos_list,
        refresh_pulls,
        open_pull,
        pulls_heading,
        pulls_empty,
        pulls_list,
        refresh_issues,
        issues_heading,
        issues_empty,
        issues_list,
    }
}

fn github_home_repo(reload: &HistoryReload) -> Option<github::GithubRepoRef> {
    let path = reload.opened_repo.borrow();
    let path = path.as_ref()?;
    let remotes = git::list_remotes(path).ok()?;
    let prefer = git::default_remote_name(&remotes).map(str::to_string);
    github::github_repo_from_remotes(
        remotes.iter().map(|r| (r.name.as_str(), r.url.as_str())),
        prefer.as_deref(),
    )
}

fn github_home_base_head(reload: &HistoryReload) -> (Option<String>, Option<String>) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return (None, None);
    };
    let status = git::load_status(&path).ok();
    let head = status.as_ref().and_then(|status| {
        if status.detached || status.unborn {
            None
        } else {
            status.branch.clone()
        }
    });
    let branches = git::load_local_branches(&path).unwrap_or_else(|_| Vec::new());
    let base = git::primary_branch(&branches)
        .or(branches.first())
        .map(|branch| branch.name.clone());
    (base, head)
}

#[derive(Clone, Copy)]
enum GithubBrowserKind {
    Open,
    Compare,
    NewPullRequest,
}

fn sync_github_browser_actions(reload: &HistoryReload, chrome: github::GithubBrowserChrome) {
    reload.github_open_repo.set_enabled(chrome.show_open);
    reload.github_compare.set_enabled(chrome.show_compare);
    reload.github_new_pr.set_enabled(chrome.show_new_pr);
    reload.github_home.open_repo.set_visible(chrome.show_open);
    reload.github_home.compare.set_visible(chrome.show_compare);
    reload.github_home.new_pr.set_visible(chrome.show_new_pr);
}

fn launch_github_browser_action(reload: &HistoryReload, kind: GithubBrowserKind) {
    let Some(repo) = github_home_repo(reload) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let (base, head) = github_home_base_head(reload);
    let built = match kind {
        GithubBrowserKind::Open => github::github_repo_page_url(&repo),
        GithubBrowserKind::Compare => match (base.as_deref(), head.as_deref()) {
            (Some(base), Some(head)) => github::github_compare_url(&repo, base, head),
            _ => Err(github::GitHubError::InvalidBrowserUri(String::new())),
        },
        GithubBrowserKind::NewPullRequest => match (base.as_deref(), head.as_deref()) {
            (Some(base), Some(head)) => github::github_new_pull_request_url(&repo, base, head),
            _ => Err(github::GitHubError::InvalidBrowserUri(String::new())),
        },
    };
    match built {
        Ok(uri) => match github::github_browser_uri_to_open(&uri, &repo) {
            Ok(ok_uri) => {
                let parent = overlay_window(&reload.overlay);
                gtk::UriLauncher::new(ok_uri).launch(
                    parent.as_ref(),
                    gio::Cancellable::NONE,
                    clone!(
                        #[strong]
                        reload,
                        move |result| {
                            if let Err(err) = result {
                                reload.overlay.add_toast(adw::Toast::new(&format!(
                                    "Could not open GitHub: {err}"
                                )));
                            }
                        }
                    ),
                );
            }
            Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
        },
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn sync_github_home(reload: &HistoryReload) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let repo = github_home_repo(reload);
    let (base, head) = github_home_base_head(reload);
    let chrome = github::github_browser_chrome(repo.as_ref(), base.as_deref(), head.as_deref());
    if github::github_mode_enter_uses_transport() {
        return;
    }
    sync_github_browser_actions(reload, chrome);
    if let (Some(base), Some(head)) = (base.as_deref(), head.as_deref()) {
        if chrome.show_compare {
            reload
                .github_home
                .compare
                .set_label(&format!("Compare {head} with {base}"));
        }
    }
    let repo_line = repo
        .as_ref()
        .map(|repo| format!("This repository is {} on github.com.", repo.slug()));
    match github::github_home_copy(&login, repo.as_ref()) {
        github::GitHubHomeCopy::SignedOut {
            title,
            description,
            action,
        } => {
            reload.github_home.content.set_title(&title);
            reload
                .github_home
                .content
                .set_description(Some(&description));
            reload.github_home.sign_in.set_label(&action);
            reload.github_home.sign_in.set_visible(true);
            reload.github_home.login_label.set_visible(false);
            if let Some(line) = repo_line {
                reload.github_home.repo_label.set_text(&line);
                reload.github_home.repo_label.set_visible(true);
            } else {
                reload.github_home.repo_label.set_visible(false);
            }
            sync_github_clone_chrome(reload, false);
            sync_github_pulls_chrome(reload, false);
            sync_github_issues_chrome(reload, false);
        }
        github::GitHubHomeCopy::SignedIn { title, description } => {
            reload.github_home.content.set_title(&title);
            reload
                .github_home
                .content
                .set_description(Some(&description));
            reload.github_home.sign_in.set_visible(false);
            reload.github_home.login_label.set_text(&title);
            reload.github_home.login_label.set_visible(true);
            reload.github_home.repo_label.set_text(&description);
            reload.github_home.repo_label.set_visible(true);
            sync_github_clone_chrome(reload, true);
            sync_github_pulls_chrome(reload, true);
            sync_github_issues_chrome(reload, true);
        }
    }
    paint_github_pull_detail(reload);
}

fn sync_github_clone_chrome(reload: &HistoryReload, signed_in: bool) {
    reload.github_refresh_repos.set_enabled(signed_in);
    reload.github_create_repo.set_enabled(signed_in);
    reload.github_home.refresh_repos.set_visible(signed_in);
    reload.github_home.create_repo.set_visible(signed_in);
    reload.github_home.repos_heading.set_visible(signed_in);
    if !signed_in {
        reload.github_repos.borrow_mut().clear();
        reload.github_installation_count.set(0);
        fill_library(reload);
    }
    paint_github_repo_list(reload, signed_in);
}

fn sync_github_pulls_chrome(reload: &HistoryReload, signed_in: bool) {
    let repo = github_home_repo(reload);
    let show = signed_in && repo.is_some();
    let slug = repo.as_ref().map(github::GithubRepoRef::slug);
    let stale = slug.as_deref() != reload.github_pulls_repo.borrow().as_deref();
    if !show || stale {
        reload.github_pulls.borrow_mut().clear();
        reload.github_pulls_loaded.set(false);
        *reload.github_pulls_repo.borrow_mut() = None;
        reload.github_selected_pull.borrow_mut().take();
    }
    reload.github_refresh_pulls.set_enabled(show);
    reload.github_home.refresh_pulls.set_visible(show);
    reload.github_home.pulls_heading.set_visible(show);
    paint_github_pull_list(reload, show);
}

fn paint_github_pull_list(reload: &HistoryReload, show: bool) {
    clear_listbox(&reload.github_home.pulls_list);
    if !show {
        reload.github_home.pulls_empty.set_visible(false);
        reload.github_home.pulls_list.set_visible(false);
        reload.github_open_pull.set_enabled(false);
        reload.github_home.open_pull.set_visible(false);
        return;
    }
    let pulls = reload.github_pulls.borrow();
    if pulls.is_empty() {
        reload
            .github_home
            .pulls_empty
            .set_text(if reload.github_pulls_loaded.get() {
                "No open pull requests."
            } else {
                "Refresh to list pull requests for this repository."
            });
        reload.github_home.pulls_empty.set_visible(true);
        reload.github_home.pulls_list.set_visible(false);
        return;
    }
    reload
        .github_home
        .pulls_empty
        .set_visible(pulls.len() >= 100);
    if pulls.len() >= 100 {
        reload
            .github_home
            .pulls_empty
            .set_text("Showing the first 100 pull requests.");
    }
    reload.github_home.pulls_list.set_visible(true);
    for pull in pulls.iter() {
        let subtitle = if pull.draft {
            format!("{} · Draft", pull.title)
        } else {
            pull.title.clone()
        };
        let row = adw::ActionRow::builder()
            .title(format!("#{}", pull.number))
            .subtitle(&subtitle)
            .activatable(true)
            .build();
        reload.github_home.pulls_list.append(&row);
    }
}

fn paint_github_pull_detail(reload: &HistoryReload) {
    if let Some(pull) = reload.github_selected_pull.borrow().clone() {
        reload.github_home.content.set_title(&pull.heading());
        let body = if pull.body.is_empty() {
            "No description."
        } else {
            pull.body.as_str()
        };
        reload.github_home.content.set_description(Some(body));
        reload.github_open_pull.set_enabled(true);
        reload.github_home.open_pull.set_visible(true);
        return;
    }
    if let Some(issue) = reload.github_selected_issue.borrow().clone() {
        reload.github_home.content.set_title(&issue.heading());
        let body = if issue.body.is_empty() {
            "No description."
        } else {
            issue.body.as_str()
        };
        reload.github_home.content.set_description(Some(body));
        reload.github_open_pull.set_enabled(true);
        reload.github_home.open_pull.set_visible(true);
        return;
    }
    reload.github_open_pull.set_enabled(false);
    reload.github_home.open_pull.set_visible(false);
}

fn refresh_github_pulls(reload: &HistoryReload, reason: github::GithubNetworkReason) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_pulls_is_allowed(reason) {
        return;
    }
    let Some(repo) = github_home_repo(reload) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let store = github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.overlay.add_toast(adw::Toast::new(
                "Sign in with GitHub to list pull requests.",
            ));
            return;
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    match client.list_repo_pulls(&transport, &tokens.access_token, &repo) {
        Ok(pulls) => {
            let n = pulls.len();
            let selected_num = reload
                .github_selected_pull
                .borrow()
                .as_ref()
                .map(|pull| pull.number);
            *reload.github_pulls.borrow_mut() = pulls;
            reload.github_pulls_loaded.set(true);
            *reload.github_pulls_repo.borrow_mut() = Some(repo.slug());
            if let Some(num) = selected_num {
                let next = reload
                    .github_pulls
                    .borrow()
                    .iter()
                    .find(|pull| pull.number == num)
                    .cloned();
                *reload.github_selected_pull.borrow_mut() = next;
            }
            paint_github_pull_list(reload, true);
            paint_github_pull_detail(reload);
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Listed {n} pull request{}",
                if n == 1 { "" } else { "s" }
            )));
        }
        Err(github::GitHubError::SessionInvalid) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub session is invalid. Sign out and Sign in again.",
        )),
        Err(github::GitHubError::HttpStatus(403)) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub needs Pull requests (read). Update the App, then Sign out and Sign in.",
        )),
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn select_github_pull(reload: &HistoryReload, title: &str) {
    let number = title.trim().trim_start_matches('#').parse::<u64>().ok();
    let Some(number) = number else {
        return;
    };
    if !reload.github_pulls_loaded.get() {
        refresh_github_pulls(reload, github::GithubNetworkReason::FirstEnter);
    }
    let pull = reload
        .github_pulls
        .borrow()
        .iter()
        .find(|pull| pull.number == number)
        .cloned();
    *reload.github_selected_pull.borrow_mut() = pull;
    reload.github_selected_issue.borrow_mut().take();
    paint_github_pull_detail(reload);
}

fn launch_github_pull(reload: &HistoryReload) {
    let html_url = reload
        .github_selected_pull
        .borrow()
        .as_ref()
        .map(|pull| pull.html_url.clone())
        .or_else(|| {
            reload
                .github_selected_issue
                .borrow()
                .as_ref()
                .map(|issue| issue.html_url.clone())
        });
    let Some(html_url) = html_url else {
        return;
    };
    let Some(repo) = github_home_repo(reload) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    match github::github_browser_uri_to_open(&html_url, &repo) {
        Ok(ok_uri) => {
            let parent = overlay_window(&reload.overlay);
            gtk::UriLauncher::new(ok_uri).launch(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[strong]
                    reload,
                    move |result| {
                        if let Err(err) = result {
                            reload.overlay.add_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn sync_github_issues_chrome(reload: &HistoryReload, signed_in: bool) {
    let repo = github_home_repo(reload);
    let show = signed_in && repo.is_some();
    let slug = repo.as_ref().map(github::GithubRepoRef::slug);
    let stale = slug.as_deref() != reload.github_issues_repo.borrow().as_deref();
    if !show || stale {
        reload.github_issues.borrow_mut().clear();
        reload.github_issues_loaded.set(false);
        *reload.github_issues_repo.borrow_mut() = None;
        reload.github_selected_issue.borrow_mut().take();
    }
    reload.github_refresh_issues.set_enabled(show);
    reload.github_home.refresh_issues.set_visible(show);
    reload.github_home.issues_heading.set_visible(show);
    paint_github_issue_list(reload, show);
}

fn paint_github_issue_list(reload: &HistoryReload, show: bool) {
    clear_listbox(&reload.github_home.issues_list);
    if !show {
        reload.github_home.issues_empty.set_visible(false);
        reload.github_home.issues_list.set_visible(false);
        return;
    }
    let issues = reload.github_issues.borrow();
    if issues.is_empty() {
        reload
            .github_home
            .issues_empty
            .set_text(if reload.github_issues_loaded.get() {
                "No open issues."
            } else {
                "Refresh to list issues for this repository."
            });
        reload.github_home.issues_empty.set_visible(true);
        reload.github_home.issues_list.set_visible(false);
        return;
    }
    reload
        .github_home
        .issues_empty
        .set_visible(issues.len() >= 100);
    if issues.len() >= 100 {
        reload
            .github_home
            .issues_empty
            .set_text("Showing the first 100 issues.");
    }
    reload.github_home.issues_list.set_visible(true);
    for issue in issues.iter() {
        let row = adw::ActionRow::builder()
            .title(format!("#{}", issue.number))
            .subtitle(&issue.title)
            .activatable(true)
            .build();
        reload.github_home.issues_list.append(&row);
    }
}

fn refresh_github_issues(reload: &HistoryReload, reason: github::GithubNetworkReason) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_issues_is_allowed(reason) {
        return;
    }
    let Some(repo) = github_home_repo(reload) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("This repository has no github.com remote."));
        return;
    };
    let store = github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload
                .overlay
                .add_toast(adw::Toast::new("Sign in with GitHub to list issues."));
            return;
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    match client.list_repo_issues(&transport, &tokens.access_token, &repo) {
        Ok(issues) => {
            let n = issues.len();
            let selected_num = reload
                .github_selected_issue
                .borrow()
                .as_ref()
                .map(|issue| issue.number);
            *reload.github_issues.borrow_mut() = issues;
            reload.github_issues_loaded.set(true);
            *reload.github_issues_repo.borrow_mut() = Some(repo.slug());
            if let Some(num) = selected_num {
                let next = reload
                    .github_issues
                    .borrow()
                    .iter()
                    .find(|issue| issue.number == num)
                    .cloned();
                *reload.github_selected_issue.borrow_mut() = next;
            }
            paint_github_issue_list(reload, true);
            paint_github_pull_detail(reload);
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Listed {n} issue{}",
                if n == 1 { "" } else { "s" }
            )));
        }
        Err(github::GitHubError::SessionInvalid) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub session is invalid. Sign out and Sign in again.",
        )),
        Err(github::GitHubError::HttpStatus(403)) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub needs Issues (read). Update the App, then Sign out and Sign in.",
        )),
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn select_github_issue(reload: &HistoryReload, title: &str) {
    let number = title.trim().trim_start_matches('#').parse::<u64>().ok();
    let Some(number) = number else {
        return;
    };
    if !reload.github_issues_loaded.get() {
        refresh_github_issues(reload, github::GithubNetworkReason::FirstEnter);
    }
    let issue = reload
        .github_issues
        .borrow()
        .iter()
        .find(|issue| issue.number == number)
        .cloned();
    *reload.github_selected_issue.borrow_mut() = issue;
    reload.github_selected_pull.borrow_mut().take();
    paint_github_pull_detail(reload);
}

fn paint_github_repo_list(reload: &HistoryReload, signed_in: bool) {
    clear_listbox(&reload.github_home.repos_list);
    if !signed_in {
        reload.github_home.repos_empty.set_visible(false);
        reload.github_home.repos_list.set_visible(false);
        return;
    }
    let repos = reload.github_repos.borrow();
    if repos.is_empty() {
        reload
            .github_home
            .repos_empty
            .set_text("Refresh to list repositories on GitHub.");
        reload.github_home.repos_empty.set_visible(true);
        reload.github_home.repos_list.set_visible(false);
        return;
    }
    let capped = repos.len() >= github::USER_REPOS_PER_PAGE * github::USER_REPOS_MAX_PAGES as usize;
    reload.github_home.repos_list.set_visible(true);
    for repo in repos.iter() {
        let subtitle = if repo.private {
            "Private · Clone"
        } else {
            "Public · Clone"
        };
        let row = adw::ActionRow::builder()
            .title(repo.slug())
            .subtitle(subtitle)
            .activatable(true)
            .build();
        reload.github_home.repos_list.append(&row);
    }
    let hint = github::github_private_list_hint(&github::GithubRepoList {
        repos: repos.clone(),
        installation_count: reload.github_installation_count.get(),
    });
    if capped {
        reload
            .github_home
            .repos_empty
            .set_text("Showing the first 500 repositories.");
        reload.github_home.repos_empty.set_visible(true);
    } else if let Some(hint) = hint {
        reload
            .github_home
            .repos_empty
            .set_text(github::github_private_list_hint_text(hint));
        reload.github_home.repos_empty.set_visible(true);
    } else {
        reload.github_home.repos_empty.set_visible(false);
    }
}

fn refresh_github_repos(
    reload: &HistoryReload,
    reason: github::GithubNetworkReason,
    rebuild_picker: bool,
) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_list_repos_is_allowed(reason) {
        return;
    }
    if reason == github::GithubNetworkReason::FirstEnter && !reload.github_repos.borrow().is_empty()
    {
        return;
    }
    let store = github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload
                .overlay
                .add_toast(adw::Toast::new("Sign in with GitHub to list repositories."));
            return;
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    match client.list_user_repos(&transport, &tokens.access_token) {
        Ok(listed) => {
            let n = listed.repos.len();
            let hint = github::github_private_list_hint(&listed);
            reload
                .github_installation_count
                .set(listed.installation_count);
            *reload.github_repos.borrow_mut() = listed.repos;
            paint_github_repo_list(reload, true);
            if rebuild_picker {
                fill_library(reload);
            }
            if let Some(hint) = hint {
                reload.overlay.add_toast(adw::Toast::new(
                    github::github_private_list_hint_text(hint),
                ));
                if reason == github::GithubNetworkReason::UserRefresh {
                    prompt_github_private_install(reload, hint);
                }
            } else {
                reload.overlay.add_toast(adw::Toast::new(&format!(
                    "Listed {n} GitHub repositor{}",
                    if n == 1 { "y" } else { "ies" }
                )));
            }
        }
        Err(github::GitHubError::SessionInvalid) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub session is invalid. Sign out and Sign in again.",
        )),
        Err(github::GitHubError::HttpStatus(403)) => reload.overlay.add_toast(adw::Toast::new(
            "GitHub needs Repository Metadata (read). Install the App on the account, then Sign out and Sign in.",
        )),
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn prompt_github_private_install(reload: &HistoryReload, hint: github::GithubPrivateListHint) {
    let dialog = adw::AlertDialog::builder()
        .heading("Private GitHub repositories")
        .body(github::github_private_list_hint_text(hint))
        .build();
    dialog.add_response("close", "Close");
    dialog.add_response("apps", "Open GitHub Apps");
    dialog.set_response_appearance("apps", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("apps"));
    dialog.set_close_response("close");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "apps" {
                    return;
                }
                open_github_account_setup(&reload, github::GITHUB_SETTINGS_APPS_URL);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn open_github_account_setup(reload: &HistoryReload, uri: &str) {
    match github::github_account_setup_uri_to_open(uri) {
        Ok(ok_uri) => {
            let parent = overlay_window(&reload.overlay);
            gtk::UriLauncher::new(ok_uri).launch(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[strong]
                    reload,
                    move |result| {
                        if let Err(err) = result {
                            reload.overlay.add_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

fn confirm_github_clone(reload: &HistoryReload, slug: &str) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let repo = reload
        .github_repos
        .borrow()
        .iter()
        .find(|repo| repo.slug() == slug)
        .cloned();
    let Some(repo) = repo else {
        reload
            .overlay
            .add_toast(adw::Toast::new("Refresh the GitHub repository list first."));
        return;
    };
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.overlay.add_toast(adw::Toast::new(
            "Set a projects folder in Preferences to clone.",
        ));
        return;
    };
    let dest = match library::resolve_clone_destination(&grant, &repo.name) {
        Ok(dest) => dest,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let url = match github::github_clone_url_to_fetch(&repo) {
        Ok(url) => url.to_string(),
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Clone {}?", repo.slug()))
        .body(format!(
            "Clone into {}. This uses Git credentials, not the GitHub sign-in token.",
            recents::display_path(&dest)
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("clone", "Clone");
    dialog.set_response_appearance("clone", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "clone" {
                    return;
                }
                do_github_clone(&reload, &url, &dest);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn do_github_clone(reload: &HistoryReload, url: &str, dest: &Path) {
    if !github::github_clone_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    match git::clone_repository(url, dest) {
        Ok(path) => {
            fill_library(reload);
            load_history(&path, reload);
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Cloned {}",
                recents::basename_label(&path)
            )));
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not clone: {err}"))),
    }
}

fn github_open_has_origin(reload: &HistoryReload) -> bool {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    git::list_remotes(&path)
        .ok()
        .is_some_and(|remotes| remotes.iter().any(|remote| remote.name == "origin"))
}

fn confirm_github_create(reload: &HistoryReload) {
    if !github::github_create_repo_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let can_origin = reload.opened_repo.borrow().is_some() && !github_open_has_origin(reload);
    let grant = settings::load_projects_folder(reload.settings.as_ref());
    let (id_name, id_email) = settings::load_git_identity(reload.settings.as_ref());
    let can_folder = grant.is_some() && git::git_identity_ready(&id_name, &id_email);
    let name_row = adw::EntryRow::builder().title("Name").build();
    let private_row = adw::SwitchRow::builder()
        .title("Private")
        .active(false)
        .build();
    let origin_row = adw::SwitchRow::builder()
        .title("Set origin on this repository")
        .subtitle("Refused if origin already exists.")
        .active(can_origin)
        .visible(can_origin)
        .build();
    let folder_row = adw::SwitchRow::builder()
        .title("Create empty folder in projects")
        .subtitle("Init locally and set origin. No README on GitHub.")
        .active(can_folder && !can_origin)
        .visible(can_folder)
        .build();
    if can_origin && can_folder {
        origin_row.connect_active_notify(clone!(
            #[strong]
            folder_row,
            move |row| {
                if row.is_active() {
                    folder_row.set_active(false);
                }
            }
        ));
        folder_row.connect_active_notify(clone!(
            #[strong]
            origin_row,
            move |row| {
                if row.is_active() {
                    origin_row.set_active(false);
                }
            }
        ));
    }
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&name_row);
    fields.append(&private_row);
    fields.append(&origin_row);
    fields.append(&folder_row);
    let dialog = adw::AlertDialog::builder()
        .heading("Create GitHub repository")
        .body("Creates an empty repository on github.com (no README, no force).")
        .build();
    dialog.set_extra_child(Some(&fields));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("create", false);
    name_row.connect_changed(clone!(
        #[strong]
        dialog,
        move |name_row| {
            dialog.set_response_enabled(
                "create",
                library::is_clone_folder_name(name_row.text().trim()),
            );
        }
    ));
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            name_row,
            #[strong]
            private_row,
            #[strong]
            origin_row,
            #[strong]
            folder_row,
            move |_, response| {
                if response != "create" {
                    return;
                }
                let name = name_row.text().as_str().trim().to_string();
                do_github_create(
                    &reload,
                    &name,
                    private_row.is_active(),
                    origin_row.is_visible() && origin_row.is_active(),
                    folder_row.is_visible() && folder_row.is_active(),
                );
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn do_github_create(
    reload: &HistoryReload,
    name: &str,
    private: bool,
    add_origin: bool,
    make_folder: bool,
) {
    if !github::github_create_repo_is_allowed(github::GithubNetworkReason::UserConfirm) {
        return;
    }
    let store = github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) => {
            reload.overlay.add_toast(adw::Toast::new(
                "Sign in with GitHub to create a repository.",
            ));
            return;
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    let created = match client.create_user_repo(&transport, &tokens.access_token, name, private) {
        Ok(repo) => repo,
        Err(github::GitHubError::SessionInvalid) => {
            reload.overlay.add_toast(adw::Toast::new(
                "GitHub session is invalid. Sign out and Sign in again.",
            ));
            return;
        }
        Err(github::GitHubError::HttpStatus(403)) => {
            reload.overlay.add_toast(adw::Toast::new(
                "GitHub needs Repository Administration (write). Update the App, then Sign out and Sign in.",
            ));
            return;
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    let url = match github::github_origin_url(&created) {
        Ok(url) => url,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };
    reload.github_repos.borrow_mut().insert(0, created.clone());
    paint_github_repo_list(reload, true);
    fill_library(reload);
    if add_origin {
        if let Some(path) = reload.opened_repo.borrow().clone() {
            match git::add_origin(&path, &url) {
                Ok(()) => {
                    sync_github_home(reload);
                    reload.overlay.add_toast(adw::Toast::new(&format!(
                        "Created {} and set origin.",
                        created.slug()
                    )));
                    return;
                }
                Err(err) => {
                    reload.overlay.add_toast(adw::Toast::new(&format!(
                        "Created {} on GitHub, but origin was not set: {err}",
                        created.slug()
                    )));
                    return;
                }
            }
        }
    }
    if make_folder {
        let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Created {} on GitHub. Set a projects folder to create a local copy.",
                created.slug()
            )));
            return;
        };
        let (id_name, id_email) = settings::load_git_identity(reload.settings.as_ref());
        match library::resolve_clone_destination(&grant, &created.name) {
            Ok(dest) => match std::fs::create_dir_all(&dest) {
                Ok(()) => match library::init_from_library(&grant, &dest, &id_name, &id_email) {
                    Ok(opened) => match git::add_origin(&opened, &url) {
                        Ok(()) => {
                            fill_library(reload);
                            load_history(&opened, reload);
                            reload.overlay.add_toast(adw::Toast::new(&format!(
                                "Created {} locally.",
                                created.slug()
                            )));
                            return;
                        }
                        Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                            "Created {} on GitHub; local origin failed: {err}",
                            created.slug()
                        ))),
                    },
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                        "Created {} on GitHub; local init failed: {err}",
                        created.slug()
                    ))),
                },
                Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                    "Created {} on GitHub; could not create folder: {err}",
                    created.slug()
                ))),
            },
            Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                "Created {} on GitHub; local folder refused: {err}",
                created.slug()
            ))),
        }
        return;
    }
    reload.overlay.add_toast(adw::Toast::new(&format!(
        "Created {} on GitHub.",
        created.slug()
    )));
}

/// Return to the empty canvas. The window and path button stay.
fn unload_repository(reload: &HistoryReload) {
    if reload.opened_repo.borrow().is_none() {
        return;
    }
    reload.monitors.borrow_mut().clear();
    if let Some(id) = reload.debounce.borrow_mut().take() {
        id.remove();
    }
    reload.refreshing.set(false);
    reload.refresh_pending.set(false);
    *reload.opened_repo.borrow_mut() = None;
    *reload.selected_branch.borrow_mut() = None;
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    reload.preview.show_none();
    reload
        .editor
        .show_none("Select a file", "Choose a path in the repository tree.");
    reload.changes.current.replace(None);
    reload.changes.cursor.replace(None);
    reload.history_cursor.set(None);
    replace_rows(&[], reload);
    reload.ignore_branch.set(true);
    reload.branches.set_model(Some(&gtk::StringList::new(&[])));
    reload.branches.set_sensitive(false);
    reload.ignore_branch.set(false);
    reload.stack.set_visible_child_name("empty");
    apply_tools_pane_mode(reload, ToolsPaneMode::Hidden);
    if pane::tools_reset_expanded_on_hide(true) {
        reload.tools_expanded.set(false);
        sync_tools_full_button(reload);
    }
    close_all_tools_tabs(reload);
    activate_history_mode(reload);
    refresh_changes(reload);
    refresh_conflicts(reload);
    update_path_button(reload);
    sync_repo_chrome(reload);
}

fn build_changes_pane() -> ChangesPane {
    let none_open = gtk::Button::builder()
        .label("Open Repository…")
        .halign(gtk::Align::Center)
        .action_name("win.open-repository")
        .css_classes(["pill", "suggested-action"])
        .build();
    let none = adw::StatusPage::builder()
        .title("Changes")
        .description("Open a local Git repository to stage files and commit.")
        .icon_name("document-edit-symbolic")
        .child(&none_open)
        .build();
    let clean = adw::StatusPage::builder()
        .title("No local changes")
        .description("The working tree matches the current commit.")
        .icon_name("emblem-ok-symbolic")
        .build();

    let unstaged = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let staged = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let conflicts = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    let stage_all = gtk::Button::builder()
        .label("Stage all")
        .valign(gtk::Align::Center)
        .has_frame(false)
        .action_name("win.stage-all")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Stage all unstaged files",
            "<Control>plus",
        ))
        .css_classes(["flat", "heading", "change-stage-all"])
        .build();
    stage_all.update_property(&[gtk::accessible::Property::Label("Stage all")]);
    let unstage_all = gtk::Button::builder()
        .label("Unstage all")
        .valign(gtk::Align::Center)
        .has_frame(false)
        .action_name("win.unstage-all")
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Unstage all staged files",
            "<Control>minus",
        ))
        .css_classes(["flat", "heading", "change-stage-all"])
        .build();
    unstage_all.update_property(&[gtk::accessible::Property::Label("Unstage all")]);
    let unstaged_wrap = changes_section(
        "Unstaged",
        &unstaged,
        Some(stage_all.upcast_ref()),
        Some("changes-unstaged"),
    );
    let staged_wrap = changes_section(
        "Staged",
        &staged,
        Some(unstage_all.upcast_ref()),
        Some("changes-staged"),
    );
    let conflicts_wrap = changes_section("Conflicts", &conflicts, None, None);

    let lists = gtk::Box::new(gtk::Orientation::Vertical, 12);
    lists.set_margin_start(12);
    lists.set_margin_end(12);
    lists.set_margin_top(12);
    lists.set_margin_bottom(12);
    lists.append(&conflicts_wrap);
    lists.append(&unstaged_wrap);
    lists.append(&staged_wrap);
    let lists_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&lists)
        .build();
    let files = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .show_separators(false)
        .css_classes(["history-list", "repo-tree"])
        .build();
    files.set_hexpand(true);
    let files_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&files)
        .build();
    let tab_files = gtk::ToggleButton::builder()
        .label("Repository")
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    tab_files.set_active(true);
    tab_files.update_property(&[gtk::accessible::Property::Label("Repository")]);
    let tab_commits = gtk::ToggleButton::builder()
        .label("Commits")
        .hexpand(true)
        .css_classes(["flat"])
        .build();
    tab_commits.set_group(Some(&tab_files));
    tab_commits.update_property(&[gtk::accessible::Property::Label("Commits")]);
    let tabs = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tabs.add_css_class("linked");
    tabs.add_css_class("repo-tabs");
    tabs.set_hexpand(true);
    tabs.append(&tab_files);
    tabs.append(&tab_commits);
    let new_file = gtk::Button::builder()
        .icon_name("document-new-symbolic")
        .has_frame(false)
        .tooltip_text("New file")
        .css_classes(["flat", "circular"])
        .build();
    new_file.update_property(&[gtk::accessible::Property::Label("New file")]);
    let new_folder = gtk::Button::builder()
        .icon_name("folder-new-symbolic")
        .has_frame(false)
        .tooltip_text("New folder")
        .css_classes(["flat", "circular"])
        .build();
    new_folder.update_property(&[gtk::accessible::Property::Label("New folder")]);
    let delete_file = gtk::Button::builder()
        .icon_name("user-trash-symbolic")
        .has_frame(false)
        .tooltip_text(chrome::tooltip_with_shortcut("Delete", "Delete"))
        .css_classes(["flat", "circular"])
        .build();
    delete_file.update_property(&[gtk::accessible::Property::Label("Delete")]);
    let tree_paste = gio::SimpleAction::new("paste", None);
    let tree_filter = gtk::SearchEntry::builder()
        .placeholder_text("Filter files")
        .hexpand(true)
        .css_classes(["repo-tree-filter"])
        .build();
    tree_filter.update_property(&[gtk::accessible::Property::Label("Filter files")]);
    tree_filter.set_tooltip_text(Some("Filter by path words or globs such as *.md"));
    let tree_icons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    tree_icons.set_halign(gtk::Align::End);
    tree_icons.append(&new_file);
    tree_icons.append(&new_folder);
    tree_icons.append(&delete_file);
    let tree_actions = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tree_actions.add_css_class("repo-tree-actions");
    tree_actions.set_hexpand(true);
    tree_actions.append(&tree_filter);
    tree_actions.append(&tree_icons);
    let tab_bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    tab_bar.add_css_class("repo-tab-bar");
    tab_bar.set_hexpand(true);
    tab_bar.append(&tabs);

    let subject = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .hexpand(true)
        .top_margin(4)
        .bottom_margin(2)
        .left_margin(4)
        .right_margin(4)
        .css_classes(["changes-composer-field"])
        .build();
    subject.update_property(&[gtk::accessible::Property::Label("Commit subject")]);
    install_subject_overflow_tag(&subject.buffer());
    let subject_ph = composer_placeholder("Commit subject");
    let subject_host = composer_field_overlay(&subject, &subject_ph);
    bind_composer_placeholder(&subject, &subject_ph);

    let sep = gtk::Separator::new(gtk::Orientation::Horizontal);
    sep.add_css_class("changes-composer-sep");

    let body = gtk::TextView::builder()
        .wrap_mode(gtk::WrapMode::WordChar)
        .accepts_tab(false)
        .hexpand(true)
        .top_margin(2)
        .bottom_margin(26)
        .left_margin(4)
        .right_margin(4)
        .css_classes(["changes-composer-field", "changes-commit-body"])
        .build();
    body.update_property(&[gtk::accessible::Property::Label("Commit comment")]);
    let body_ph = composer_placeholder("Commit comment");
    let body_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .min_content_height(COMPOSER_BODY_MIN_PX)
        .max_content_height(COMPOSER_BODY_MAX_PX)
        .hexpand(true)
        .child(&body)
        .build();
    let commit = gtk::Button::builder()
        .label("Commit")
        .action_name("win.commit")
        .css_classes(["suggested-action", "changes-composer-commit"])
        .halign(gtk::Align::End)
        .valign(gtk::Align::End)
        .sensitive(false)
        .tooltip_text(chrome::tooltip_with_shortcut(
            "Commit staged files",
            "<Control>Return",
        ))
        .build();
    let body_host = gtk::Overlay::new();
    body_host.set_child(Some(&body_scroll));
    body_host.add_overlay(&body_ph);
    body_host.add_overlay(&commit);
    bind_composer_placeholder(&body, &body_ph);
    body.buffer().connect_changed(clone!(
        #[strong]
        body_scroll,
        move |_| body_scroll.queue_resize()
    ));

    wire_composer_focus(&subject, &body);

    let card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    card.add_css_class("changes-composer-card");
    card.append(&subject_host);
    card.append(&sep);
    card.append(&body_host);

    let composer = gtk::Box::new(gtk::Orientation::Vertical, 0);
    composer.add_css_class("changes-composer");
    composer.set_margin_start(12);
    composer.set_margin_end(12);
    composer.set_margin_top(4);
    composer.set_margin_bottom(8);
    composer.append(&card);

    let files_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    files_page.set_vexpand(true);
    files_page.set_hexpand(true);
    files_page.append(&tree_actions);
    files_page.append(&files_scroll);
    let tree_menu = gtk::PopoverMenu::from_model(Some(&gio::Menu::new()));
    tree_menu.set_autohide(workdir::tree_menu_autohide());
    tree_menu.set_has_arrow(true);
    match workdir::tree_menu_position() {
        workdir::TreeMenuSide::Right => tree_menu.set_position(gtk::PositionType::Right),
    }
    tree_menu.set_parent(&files_page);

    let commits_page = gtk::Box::new(gtk::Orientation::Vertical, 0);
    commits_page.set_vexpand(true);
    commits_page.set_hexpand(true);
    commits_page.append(&lists_scroll);
    commits_page.append(&composer);

    let inner = gtk::Stack::new();
    inner.add_named(&files_page, Some("files"));
    inner.add_named(&commits_page, Some("commits"));
    inner.set_visible_child_name("files");

    let to_github = sidebar_switcher_button(
        "GitHub",
        "pan-up-symbolic",
        "Show GitHub",
        "<Control>Up",
        "win.show-github",
        None,
    );
    let to_history = sidebar_switcher_button(
        "History",
        "pan-down-symbolic",
        "Show History",
        "<Control>Down",
        "win.show-history",
        None,
    );
    let pane = adw::ToolbarView::new();
    pane.set_content(Some(&inner));
    debug_assert!(workdir::tabs_row_is_switcher_only());
    debug_assert_eq!(
        workdir::repo_pane_slots(workdir::RepoTab::Commits).last(),
        Some(&workdir::RepoSlot::History)
    );
    pane.add_top_bar(&to_github);
    pane.add_top_bar(&tab_bar);
    pane.add_bottom_bar(&to_history);

    let pick = adw::StatusPage::builder()
        .title("Stage files")
        .description("Stage or unstage paths in the sidebar, then commit.")
        .icon_name("document-edit-symbolic")
        .build();
    let work = adw::ToolbarView::new();
    work.add_css_class("changes-panel");
    work.set_content(Some(&pick));

    let stack = gtk::Stack::new();
    stack.add_named(&none, Some("none"));
    stack.add_named(&clean, Some("clean"));
    stack.add_named(&work, Some("work"));
    stack.set_visible_child_name("none");

    ChangesPane {
        stack,
        lists: pane,
        unstaged,
        staged,
        conflicts,
        unstaged_wrap,
        staged_wrap,
        conflicts_wrap,
        composer,
        subject,
        body,
        commit,
        last: Rc::new(RefCell::new(None)),
        current: Rc::new(RefCell::new(None)),
        cursor: Rc::new(RefCell::new(None)),
        to_history,
        to_github,
        on_switcher: Rc::new(Cell::new(false)),
        on_github_switcher: Rc::new(Cell::new(false)),
        tab: Rc::new(Cell::new(workdir::RepoTab::Repository)),
        tab_user: Rc::new(Cell::new(false)),
        ignore_tab: Rc::new(Cell::new(false)),
        inner,
        files,
        tab_files,
        tab_commits,
        tab_bar,
        files_page,
        new_file,
        new_folder,
        delete_file,
        tree_paste,
        tree_menu,
        expanded: Rc::new(RefCell::new(HashSet::new())),
        tree_cursor: Rc::new(RefCell::new(None)),
        tree_current: Rc::new(RefCell::new(None)),
        tree_rows: Rc::new(RefCell::new(Vec::new())),
        tree_filter,
        tree_index: Rc::new(RefCell::new(Vec::new())),
        clipboard: Rc::new(RefCell::new(Vec::new())),
    }
}

fn changes_section(
    title: &str,
    list: &gtk::ListBox,
    trailing: Option<&gtk::Widget>,
    css_class: Option<&str>,
) -> gtk::Box {
    let heading = gtk::Label::builder()
        .label(title)
        .halign(gtk::Align::Start)
        .hexpand(true)
        .xalign(0.0)
        .css_classes(["heading"])
        .build();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    header.add_css_class("changes-section-header");
    header.set_valign(gtk::Align::Center);
    header.set_hexpand(true);
    header.append(&heading);
    if let Some(trailing) = trailing {
        header.append(trailing);
    }
    let wrap = gtk::Box::new(gtk::Orientation::Vertical, 6);
    if let Some(class) = css_class {
        wrap.add_css_class(class);
    }
    wrap.append(&header);
    wrap.append(list);
    wrap
}

fn wire_repo_tree(reload: &HistoryReload) {
    reload.changes.tab_files.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.ignore_tab.get() || !button.is_active() {
                return;
            }
            show_repo_tab(&reload, workdir::RepoTab::Repository, true);
        }
    ));
    reload.changes.tab_commits.connect_toggled(clone!(
        #[strong]
        reload,
        move |button| {
            if reload.changes.ignore_tab.get() || !button.is_active() {
                return;
            }
            show_repo_tab(&reload, workdir::RepoTab::Commits, true);
        }
    ));
    reload.changes.new_file.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| prompt_tree_create(&reload, false)
    ));
    reload.changes.new_folder.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| prompt_tree_create(&reload, true)
    ));
    reload.changes.delete_file.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| confirm_tree_delete(&reload)
    ));
    reload.changes.tree_filter.connect_changed(clone!(
        #[strong]
        reload,
        move |_| apply_tree_rows(&reload)
    ));
    let drop = gtk::DropTarget::new(
        gtk::gdk::FileList::static_type(),
        gtk::gdk::DragAction::COPY,
    );
    drop.connect_drop(clone!(
        #[strong]
        reload,
        move |_, value, _x, y| {
            let Ok(list) = value.get::<gtk::gdk::FileList>() else {
                return false;
            };
            let dest = tree_drop_dest(&reload, y);
            paste_gio_files(&reload, &list.files(), &dest);
            true
        }
    ));
    reload.changes.files.add_controller(drop);
    wire_tree_context_menu(reload);
}

fn wire_tree_context_menu(reload: &HistoryReload) {
    let group = gio::SimpleActionGroup::new();
    let add = |name: &str, item: workdir::TreeMenuItem| {
        let action = gio::SimpleAction::new(name, None);
        action.connect_activate(clone!(
            #[strong]
            reload,
            move |_, _| handle_tree_menu(&reload, item)
        ));
        group.add_action(&action);
    };
    add("new-file", workdir::TreeMenuItem::NewFile);
    add("new-folder", workdir::TreeMenuItem::NewFolder);
    add("copy", workdir::TreeMenuItem::Copy);
    add("rename", workdir::TreeMenuItem::Rename);
    reload.changes.tree_paste.connect_activate(clone!(
        #[strong]
        reload,
        move |_, _| handle_tree_menu(&reload, workdir::TreeMenuItem::Paste)
    ));
    group.add_action(&reload.changes.tree_paste);
    add("delete", workdir::TreeMenuItem::Delete);
    add("expand-all", workdir::TreeMenuItem::ExpandAll);
    add("collapse-all", workdir::TreeMenuItem::CollapseAll);
    reload
        .changes
        .files_page
        .insert_action_group("tree", Some(&group));
    let right = gtk::GestureClick::new();
    right.set_button(workdir::tree_context_button());
    right.set_propagation_phase(gtk::PropagationPhase::Capture);
    right.connect_pressed(clone!(
        #[strong]
        reload,
        move |gesture, n_press, x, y| {
            if n_press != 1 {
                return;
            }
            let Some(origin) = gesture.widget() else {
                return;
            };
            if !open_tree_context_at(&reload, &origin, x, y) {
                return;
            }
            gesture.set_state(gtk::EventSequenceState::Claimed);
        }
    ));
    reload.changes.files_page.add_controller(right);
    let left = gtk::GestureClick::new();
    left.set_button(1);
    left.connect_pressed(clone!(
        #[strong]
        reload,
        move |_, n_press, _, _| {
            if n_press == 1 {
                hide_tree_menu(&reload);
            }
        }
    ));
    reload.changes.files.add_controller(left);
}

fn handle_tree_menu(reload: &HistoryReload, item: workdir::TreeMenuItem) {
    hide_tree_menu(reload);
    match workdir::tree_menu_action(item) {
        workdir::TreeMenuAction::CreateFile => prompt_tree_create(reload, false),
        workdir::TreeMenuAction::CreateDir => prompt_tree_create(reload, true),
        workdir::TreeMenuAction::Copy => tree_copy(reload),
        workdir::TreeMenuAction::Paste => tree_paste(reload),
        workdir::TreeMenuAction::Rename => prompt_tree_rename(reload),
        workdir::TreeMenuAction::Delete => confirm_tree_delete(reload),
        workdir::TreeMenuAction::ExpandAll => tree_expand_all(reload),
        workdir::TreeMenuAction::CollapseAll => tree_collapse_all(reload),
    }
}

fn tree_expand_all(reload: &HistoryReload) {
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_filter_active(&query) {
        if reload.changes.tree_index.borrow().is_empty() {
            let Some(repo) = reload.opened_repo.borrow().clone() else {
                return;
            };
            match workdir::list_all_files(&repo) {
                Ok(files) => {
                    reload.changes.tree_index.replace(files);
                }
                Err(err) => {
                    reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not list files: {err}")));
                    return;
                }
            }
        }
        let dirs = workdir::filter_match_dirs(&reload.changes.tree_index.borrow(), &query);
        *reload.changes.expanded.borrow_mut() = dirs;
    } else {
        let Some(repo) = reload.opened_repo.borrow().clone() else {
            return;
        };
        match workdir::list_all_dirs(&repo) {
            Ok(dirs) => {
                *reload.changes.expanded.borrow_mut() = dirs;
            }
            Err(err) => {
                reload
                    .overlay
                    .add_toast(adw::Toast::new(&format!("Could not list files: {err}")));
                return;
            }
        }
    }
    apply_tree_rows(reload);
}

fn tree_collapse_all(reload: &HistoryReload) {
    reload.changes.expanded.borrow_mut().clear();
    apply_tree_rows(reload);
}

fn hide_tree_menu(reload: &HistoryReload) {
    reload.changes.tree_menu.popdown();
}

fn open_tree_context_at(reload: &HistoryReload, origin: &gtk::Widget, x: f64, y: f64) -> bool {
    let list = reload.changes.files.clone();
    let Some(pt) = origin.compute_point(&list, &gtk::graphene::Point::new(x as f32, y as f32))
    else {
        return false;
    };
    if pt.y() < 0.0 {
        return false;
    }
    if let Some(row) = list.row_at_y(pt.y() as i32) {
        let Some(path) = change_row_path(&row) else {
            return false;
        };
        let is_dir = current_tree_is_dir(reload, Path::new(&path));
        show_tree_context(
            reload,
            Some(Path::new(&path)),
            is_dir,
            &list,
            f64::from(pt.x()),
            f64::from(pt.y()),
        );
        true
    } else {
        show_tree_context(
            reload,
            None,
            false,
            &list,
            f64::from(pt.x()),
            f64::from(pt.y()),
        );
        true
    }
}

fn show_tree_context(
    reload: &HistoryReload,
    rel: Option<&Path>,
    is_dir: bool,
    parent: &impl IsA<gtk::Widget>,
    x: f64,
    y: f64,
) {
    let target = workdir::tree_menu_target(rel.is_some(), is_dir);
    if let Some(rel) = rel {
        match workdir::tree_secondary_click() {
            workdir::TreeSecondary::SelectOnly => select_tree_path(reload, rel, false),
        }
    }
    let has_clipboard = !reload.changes.clipboard.borrow().is_empty();
    reload
        .changes
        .tree_paste
        .set_enabled(workdir::tree_menu_paste_sensitive(has_clipboard));
    let model = tree_menu_model(target);
    let popover = &reload.changes.tree_menu;
    let click = parent.upcast_ref::<gtk::Widget>();
    let host = tree_menu_host_widget(click);
    let pt = click
        .compute_point(&host, &gtk::graphene::Point::new(x as f32, y as f32))
        .unwrap_or_else(|| gtk::graphene::Point::new(x as f32, y as f32));
    debug_assert!(!workdir::tree_menu_autohide());
    popover.set_menu_model(Some(&model));
    popover.set_pointing_to(Some(&gtk::gdk::Rectangle::new(
        pt.x().round() as i32,
        pt.y().round() as i32,
        1,
        1,
    )));
    popover.popup();
}

fn tree_menu_host_widget(click: &gtk::Widget) -> gtk::Widget {
    debug_assert_eq!(
        workdir::tree_menu_host_kind(),
        workdir::TreeMenuHost::OutsideScroll
    );
    click
        .ancestor(gtk::ScrolledWindow::static_type())
        .and_then(|scroll| scroll.parent())
        .unwrap_or_else(|| click.clone())
}

fn tree_menu_model(target: workdir::TreeMenuTarget) -> gio::Menu {
    let menu = gio::Menu::new();
    let mut section = gio::Menu::new();
    let mut last_kind = None;
    for item in workdir::tree_menu_items(target) {
        let kind = match item {
            workdir::TreeMenuItem::NewFile | workdir::TreeMenuItem::NewFolder => 0u8,
            workdir::TreeMenuItem::Copy
            | workdir::TreeMenuItem::Paste
            | workdir::TreeMenuItem::Rename => 1,
            workdir::TreeMenuItem::Delete => 2,
            workdir::TreeMenuItem::ExpandAll | workdir::TreeMenuItem::CollapseAll => 3,
        };
        if last_kind.is_some_and(|k| k != kind) {
            menu.append_section(None, &section);
            section = gio::Menu::new();
        }
        last_kind = Some(kind);
        let label = match item {
            workdir::TreeMenuItem::NewFile => "New file",
            workdir::TreeMenuItem::NewFolder => "New folder",
            workdir::TreeMenuItem::Copy => "Copy",
            workdir::TreeMenuItem::Paste => "Paste",
            workdir::TreeMenuItem::Rename => "Rename",
            workdir::TreeMenuItem::Delete => "Delete",
            workdir::TreeMenuItem::ExpandAll => "Expand All",
            workdir::TreeMenuItem::CollapseAll => "Collapse All",
        };
        section.append(Some(label), Some(workdir::tree_menu_action_name(*item)));
    }
    menu.append_section(None, &section);
    menu
}

fn sync_repo_tab(reload: &HistoryReload, status: &git::WorktreeStatus, first: bool) {
    if status.has_conflicts() {
        reload.changes.tab_bar.set_visible(false);
        return;
    }
    reload.changes.tab_bar.set_visible(true);
    let was_clean = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .is_none_or(git::WorktreeStatus::is_clean);
    let tab = if first {
        reload.changes.tab_user.set(false);
        workdir::open_repo_tab(status.has_conflicts(), !status.is_clean())
    } else {
        let next = workdir::live_repo_tab(
            reload.changes.tab.get(),
            reload.changes.tab_user.get(),
            was_clean,
            status.is_clean(),
        );
        if status.is_clean() && !was_clean {
            reload.changes.tab_user.set(false);
        }
        next
    };
    show_repo_tab(reload, tab, false);
}

#[derive(Clone)]
enum PendingLeave {
    SelectTree {
        rel: PathBuf,
        activate: bool,
    },
    EscapeDeselect,
    ShowTab {
        tab: workdir::RepoTab,
        user: bool,
    },
    Sidebar {
        mode: git::SidebarMode,
        reason: SidebarModeReason,
    },
    CloseRepo,
    OpenRepo {
        path: PathBuf,
    },
}

fn editor_needs_leave(reload: &HistoryReload) -> bool {
    matches!(
        editor::leave_editor(reload.editor.is_dirty(), false),
        editor::LeaveEditor::Stay
    )
}

fn request_leave_editor(reload: &HistoryReload, pending: PendingLeave) {
    if editor_needs_leave(reload) {
        prompt_save_editor(reload, pending);
        return;
    }
    run_pending_leave(reload, pending);
}

fn prompt_save_editor(reload: &HistoryReload, pending: PendingLeave) {
    if reload.leave_prompt.get() {
        return;
    }
    reload.leave_prompt.set(true);
    let path = reload.editor.display_path();
    let body = if path.is_empty() {
        "Save changes to this file?".to_string()
    } else {
        format!("Save changes to {path}?")
    };
    let dialog = adw::AlertDialog::builder()
        .heading("Save changes?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.add_response("save", "Save");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                reload.leave_prompt.set(false);
                match response {
                    "discard" => {
                        reload.editor.discard_edits();
                        run_pending_leave(&reload, pending.clone());
                    }
                    "save" if save_editor_file(&reload) => {
                        run_pending_leave(&reload, pending.clone());
                    }
                    _ => {}
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn run_pending_leave(reload: &HistoryReload, pending: PendingLeave) {
    match pending {
        PendingLeave::SelectTree { rel, activate } => {
            select_tree_path_apply(reload, &rel, activate);
        }
        PendingLeave::EscapeDeselect => deselect_tree_editor(reload),
        PendingLeave::ShowTab { tab, user } => show_repo_tab_apply(reload, tab, user),
        PendingLeave::Sidebar { mode, reason } => apply_sidebar_mode(reload, mode, reason),
        PendingLeave::CloseRepo => unload_repository(reload),
        PendingLeave::OpenRepo { path } => load_history(&path, reload),
    }
}

fn editor_search_available(reload: &HistoryReload) -> bool {
    reload.content_host.visible_child_name().as_deref() == Some("editor")
        && (reload.editor.file_page_showing() || reload.editor.markdown_page_showing())
}

fn save_editor_file(reload: &HistoryReload) -> bool {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return false;
    };
    let Some(rel) = reload.editor.current_rel() else {
        return false;
    };
    if !reload.editor.is_dirty() {
        return true;
    }
    match workdir::write_file(&repo, &rel, &reload.editor.buffer_text()) {
        Ok(()) => {
            reload.editor.mark_saved();
            true
        }
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not save file: {err}")));
            false
        }
    }
}

fn show_repo_tab(reload: &HistoryReload, tab: workdir::RepoTab, user: bool) {
    if tab == workdir::RepoTab::Commits && editor_needs_leave(reload) {
        if user {
            reload.changes.ignore_tab.set(true);
            reload.changes.tab_files.set_active(true);
            reload.changes.ignore_tab.set(false);
            prompt_save_editor(reload, PendingLeave::ShowTab { tab, user });
        }
        return;
    }
    show_repo_tab_apply(reload, tab, user);
}

fn show_repo_tab_apply(reload: &HistoryReload, tab: workdir::RepoTab, user: bool) {
    if user {
        reload.changes.tab_user.set(true);
    }
    reload.changes.ignore_tab.set(true);
    reload.changes.tab.set(tab);
    match tab {
        workdir::RepoTab::Repository => {
            reload.changes.inner.set_visible_child_name("files");
            reload.changes.tab_files.set_active(true);
            reload.changes.composer.set_visible(false);
            refresh_tree(reload);
            show_repository_editor(reload);
        }
        workdir::RepoTab::Commits => {
            hide_tree_menu(reload);
            reload.changes.inner.set_visible_child_name("commits");
            reload.changes.tab_commits.set_active(true);
            reload.content_host.set_visible_child_name("preview");
            if let Some(status) = reload.changes.last.borrow().clone() {
                reload
                    .changes
                    .composer
                    .set_visible(!status.is_clean() && !status.has_conflicts());
                if status.is_clean() {
                    reload.preview.set_empty_copy(
                        "No local changes",
                        "The working tree matches the current commit.",
                    );
                    reload.preview.show_none();
                } else if !status.has_conflicts() {
                    reload.preview.set_empty_copy(
                        "Select a file",
                        "Choose a path in the sidebar to compare before and after.",
                    );
                    restore_change_preview(reload, &status);
                }
            }
        }
    }
    reload.changes.ignore_tab.set(false);
    sync_changes_file_actions(reload);
}

fn refresh_tree(reload: &HistoryReload) {
    reload.changes.tree_index.replace(Vec::new());
    apply_tree_rows(reload);
}

fn apply_tree_rows(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        clear_listbox(&reload.changes.files);
        reload.changes.tree_rows.replace(Vec::new());
        return;
    };
    let query = reload.changes.tree_filter.text().to_string();
    if workdir::tree_filter_active(&query) {
        if reload.changes.tree_index.borrow().is_empty() {
            match workdir::list_all_files(&repo) {
                Ok(files) => {
                    reload.changes.tree_index.replace(files);
                }
                Err(err) => {
                    reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not list files: {err}")));
                    return;
                }
            }
        }
        let rows = workdir::filter_tree_rows(
            &reload.changes.tree_index.borrow(),
            &query,
            &reload.changes.expanded.borrow(),
        );
        fill_tree_rows(reload, rows);
        return;
    }
    match workdir::flatten_visible(&repo, &reload.changes.expanded.borrow()) {
        Ok(rows) => fill_tree_rows(reload, rows),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not list files: {err}"))),
    }
}

fn fill_tree_rows(reload: &HistoryReload, rows: Vec<workdir::VisibleRow>) {
    let same = reload.changes.tree_rows.borrow().as_slice() == rows.as_slice();
    if same {
        highlight_tree_place(reload);
        return;
    }
    clear_listbox(&reload.changes.files);
    for row in &rows {
        append_tree_row(reload, row);
    }
    reload.changes.tree_rows.replace(rows);
    let still = |path: &PathBuf| {
        reload
            .changes
            .tree_rows
            .borrow()
            .iter()
            .any(|row| &row.node.rel == path)
    };
    if reload
        .changes
        .tree_current
        .borrow()
        .as_ref()
        .is_some_and(|path| !still(path))
    {
        reload.changes.tree_current.replace(None);
    }
    if reload
        .changes
        .tree_cursor
        .borrow()
        .as_ref()
        .is_some_and(|path| !still(path))
    {
        reload.changes.tree_cursor.replace(None);
    }
    highlight_tree_place(reload);
}

fn append_tree_row(reload: &HistoryReload, row: &workdir::VisibleRow) {
    let display = &row.node.name;
    let rel = row.node.rel.to_string_lossy().into_owned();
    let indent = 4 + i32::try_from(row.depth).unwrap_or(0) * 12;
    let name = gtk::Label::builder()
        .label(display.as_str())
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    box_.set_margin_start(indent);
    box_.set_margin_end(8);
    box_.set_margin_top(6);
    box_.set_margin_bottom(6);
    if row.node.is_dir {
        let icon = if row.expanded {
            "pan-down-symbolic"
        } else {
            "pan-end-symbolic"
        };
        box_.append(&gtk::Image::from_icon_name(icon));
        let folder = gtk::Image::from_icon_name("folder-symbolic");
        folder.set_pixel_size(14);
        box_.append(&folder);
    } else {
        let spacer = gtk::Image::from_icon_name("pan-end-symbolic");
        spacer.set_opacity(0.0);
        box_.append(&spacer);
        box_.append(&file_mime_icon(&rel));
    }
    box_.append(&name);
    let widget = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .tooltip_text(&rel)
        .css_classes(["commit-file"])
        .build();
    let a11y = if row.node.is_dir {
        format!("{display}, folder")
    } else {
        display.clone()
    };
    widget.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    if let Some(repo) = reload.opened_repo.borrow().clone() {
        let abs = repo.join(&row.node.rel);
        let source = gtk::DragSource::new();
        source.set_actions(gtk::gdk::DragAction::COPY);
        source.connect_prepare(move |_, _, _| {
            let file = gio::File::for_path(&abs);
            let list = gtk::gdk::FileList::from_array(&[file]);
            Some(gtk::gdk::ContentProvider::for_value(&list.to_value()))
        });
        widget.add_controller(source);
    }
    // DragSource first; click after so capture hits press before drag.
    let click = gtk::GestureClick::new();
    let path = rel.clone();
    let is_dir = row.node.is_dir;
    click.connect_pressed(clone!(
        #[strong]
        reload,
        move |_, n_press, _, _| {
            if n_press != 1 || !workdir::tree_pointer_selects(workdir::TreePointer::Press) {
                return;
            }
            hide_tree_menu(&reload);
            select_tree_path(
                &reload,
                Path::new(&path),
                matches!(workdir::tree_click(is_dir), workdir::TreeClick::ToggleDir),
            );
        }
    ));
    widget.add_controller(click);
    reload.changes.files.append(&widget);
}

fn highlight_tree_place(reload: &HistoryReload) {
    let current = reload.changes.tree_current.borrow().clone();
    let cursor = reload.changes.tree_cursor.borrow().clone();
    let mut i = 0;
    while let Some(row) = reload.changes.files.row_at_index(i) {
        row.remove_css_class("selected");
        row.remove_css_class("nav-cursor");
        if let Some(path) = change_row_path(&row) {
            match workdir::tree_highlight(current.as_deref(), cursor.as_deref(), Path::new(&path)) {
                workdir::TreeHighlight::Selected => row.add_css_class("selected"),
                workdir::TreeHighlight::Cursor => row.add_css_class("nav-cursor"),
                workdir::TreeHighlight::None => {}
            }
        }
        i += 1;
    }
}

fn select_tree_path(reload: &HistoryReload, rel: &Path, activate: bool) {
    let same = reload.changes.tree_current.borrow().as_deref() == Some(rel);
    if !same && editor_needs_leave(reload) {
        request_leave_editor(
            reload,
            PendingLeave::SelectTree {
                rel: rel.to_path_buf(),
                activate,
            },
        );
        return;
    }
    select_tree_path_apply(reload, rel, activate);
}

fn select_tree_path_apply(reload: &HistoryReload, rel: &Path, activate: bool) {
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    let is_dir = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir);
    reload.changes.tree_cursor.replace(Some(rel.to_path_buf()));
    if is_dir {
        reload.changes.tree_current.replace(Some(rel.to_path_buf()));
        highlight_tree_place(reload);
        if activate {
            toggle_tree_dir(reload, rel);
        }
        reload.content_host.set_visible_child_name("editor");
        reload.editor.show_none(
            "Folder",
            "Expand with Right, or create files in this folder.",
        );
        return;
    }
    reload.changes.tree_current.replace(Some(rel.to_path_buf()));
    highlight_tree_place(reload);
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match workdir::load_file(&repo, rel) {
        Ok(file) => present_worktree_file(reload, &repo, &file),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not open file: {err}"))),
    }
}

fn toggle_tree_dir(reload: &HistoryReload, rel: &Path) {
    let mut expanded = reload.changes.expanded.borrow_mut();
    if !expanded.remove(rel) {
        expanded.insert(rel.to_path_buf());
    }
    drop(expanded);
    apply_tree_rows(reload);
}

fn tree_current_is_dir(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir)
}

fn present_worktree_file(reload: &HistoryReload, repo: &Path, file: &workdir::WorktreeFile) {
    if reload.editor.shows(&file.rel) {
        reload.content_host.set_visible_child_name("editor");
        reload.editor.jump_pending_fragment();
        return;
    }
    reload.content_host.set_visible_child_name("editor");
    let display = workdir::file_display_path(repo, &file.rel)
        .unwrap_or_else(|_| file.rel.to_string_lossy().into_owned());
    let tooltip = workdir::jail_abs(repo, &file.rel)
        .ok()
        .map(|path| path.to_string_lossy().into_owned());
    if let Some(text) = file.text.as_deref() {
        reload.editor.show_file(
            &file.rel,
            &display,
            tooltip.as_deref(),
            text,
            &file.rel,
            Some(repo),
        );
        return;
    }
    let message = if file.binary {
        format!("{display} is binary and is not shown as text.")
    } else {
        format!("{display} cannot be shown as text.")
    };
    reload
        .editor
        .show_binary(&file.rel, &display, tooltip.as_deref(), &message);
}

fn show_repository_editor(reload: &HistoryReload) {
    reload.content_host.set_visible_child_name("editor");
    if !editor::reload_allowed(reload.editor.is_dirty()) {
        return;
    }
    let Some(rel) = reload.changes.tree_current.borrow().clone() else {
        reload
            .editor
            .show_none("Select a file", "Choose a path in the repository tree.");
        return;
    };
    if tree_current_is_dir(reload, &rel) {
        reload.editor.show_none(
            "Folder",
            "Expand with Right, or create files in this folder.",
        );
        return;
    }
    if reload.editor.shows(&rel) {
        return;
    }
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match workdir::load_file(&repo, &rel) {
        Ok(file) => present_worktree_file(reload, &repo, &file),
        Err(_) => reload
            .editor
            .show_none("Select a file", "Choose a path in the repository tree."),
    }
}

fn handle_tree_sidebar_key(reload: &HistoryReload, action: SidebarKey) -> glib::Propagation {
    match action {
        SidebarKey::Prev => navigate_tree(reload, -1),
        SidebarKey::Next => navigate_tree(reload, 1),
        SidebarKey::PagePrev => navigate_tree(reload, -tree_page_delta(reload)),
        SidebarKey::PageNext => navigate_tree(reload, tree_page_delta(reload)),
        SidebarKey::First => navigate_tree_edge(reload, true),
        SidebarKey::Last => navigate_tree_edge(reload, false),
        SidebarKey::Expand => tree_expand_current(reload),
        SidebarKey::Collapse => tree_collapse_current(reload),
        SidebarKey::Activate => {
            if reload.changes.on_github_switcher.get() {
                reload.changes.to_github.emit_clicked();
                return glib::Propagation::Stop;
            }
            if reload.changes.on_switcher.get() {
                reload.changes.to_history.emit_clicked();
                return glib::Propagation::Stop;
            }
            if let Some(path) = reload.changes.tree_cursor.borrow().clone() {
                select_tree_path(reload, &path, true);
            }
        }
        SidebarKey::Escape => {
            if reload.changes.tree_menu.is_visible() {
                hide_tree_menu(reload);
                return glib::Propagation::Stop;
            }
            if reload.changes.on_switcher.get() || reload.changes.on_github_switcher.get() {
                leave_changes_switcher(reload);
                return glib::Propagation::Stop;
            }
            request_leave_editor(reload, PendingLeave::EscapeDeselect);
        }
        SidebarKey::Stage | SidebarKey::Unstage => return glib::Propagation::Stop,
    }
    glib::Propagation::Stop
}

fn deselect_tree_editor(reload: &HistoryReload) {
    reload.changes.tree_current.replace(None);
    highlight_tree_place(reload);
    reload.content_host.set_visible_child_name("editor");
    reload
        .editor
        .show_none("Select a file", "Choose a path in the repository tree.");
}

fn tree_nav_items(reload: &HistoryReload) -> Vec<PathBuf> {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .map(|row| row.node.rel.clone())
        .collect()
}

fn tree_nav_place(reload: &HistoryReload, items: &[PathBuf]) -> (Option<usize>, Option<usize>) {
    let selected = reload
        .changes
        .tree_current
        .borrow()
        .as_ref()
        .and_then(|path| items.iter().position(|item| item == path))
        .map(|i| i + 1);
    let cursor = reload
        .changes
        .tree_cursor
        .borrow()
        .as_ref()
        .and_then(|path| items.iter().position(|item| item == path))
        .map(|i| i + 1);
    (selected, cursor)
}

fn apply_tree_nav(reload: &HistoryReload, next: usize, items: &[PathBuf]) {
    if next == 0 {
        focus_github_switcher(reload);
        return;
    }
    if next == items.len().saturating_add(1) {
        focus_changes_switcher(reload);
        return;
    }
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    select_tree_path(reload, &items[next - 1], false);
}

fn navigate_tree(reload: &HistoryReload, delta: i32) {
    if reload.changes.on_github_switcher.get() && delta < 0 {
        return;
    }
    let items = tree_nav_items(reload);
    let len = workdir::tree_nav_len(items.len());
    let (selected, cursor) = tree_nav_place(reload, &items);
    let Some(next) = changes_step(len, selected, cursor, delta) else {
        return;
    };
    apply_tree_nav(reload, next, &items);
}

fn navigate_tree_edge(reload: &HistoryReload, home: bool) {
    let items = tree_nav_items(reload);
    let len = workdir::tree_nav_len(items.len());
    let next = if home {
        list_nav_home(len, true)
    } else {
        list_nav_end(len, true)
    };
    let Some(next) = next else {
        return;
    };
    apply_tree_nav(reload, next, &items);
}

fn tree_page_delta(reload: &HistoryReload) -> i32 {
    let row = reload.changes.files.row_at_index(0);
    let row_h = sidebar_row_height(row.map(|r| r.height()).unwrap_or(0));
    sidebar_page_step(
        widget_viewport_height(reload.changes.files.upcast_ref()),
        row_h,
    )
}

fn tree_expand_current(reload: &HistoryReload) {
    let Some(path) = reload.changes.tree_cursor.borrow().clone() else {
        return;
    };
    let row = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == path)
        .cloned();
    let Some(row) = row else {
        return;
    };
    if workdir::tree_right(row.node.is_dir, row.expanded) == workdir::TreeDrill::Expand {
        reload.changes.expanded.borrow_mut().insert(path);
        apply_tree_rows(reload);
    }
}

fn tree_collapse_current(reload: &HistoryReload) {
    let Some(path) = reload.changes.tree_cursor.borrow().clone() else {
        return;
    };
    let row = reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == path)
        .cloned();
    let Some(row) = row else {
        return;
    };
    match workdir::tree_left(row.node.is_dir, row.expanded) {
        workdir::TreeDrill::Collapse => {
            reload.changes.expanded.borrow_mut().remove(&path);
            apply_tree_rows(reload);
        }
        workdir::TreeDrill::Parent => {
            if let Some(parent) = workdir::parent_rel(&path) {
                select_tree_path(reload, &parent, false);
            } else {
                focus_github_switcher(reload);
            }
        }
        workdir::TreeDrill::Expand | workdir::TreeDrill::None => {}
    }
}

fn tree_edit_from_gdk(
    key: gtk::gdk::Key,
    mods: gtk::gdk::ModifierType,
) -> Option<workdir::TreeEdit> {
    let ctrl = mods.contains(gtk::gdk::ModifierType::CONTROL_MASK);
    let shift = mods.contains(gtk::gdk::ModifierType::SHIFT_MASK);
    let alt = mods.contains(gtk::gdk::ModifierType::ALT_MASK);
    let super_key = mods.contains(gtk::gdk::ModifierType::SUPER_MASK);
    let edit = match key {
        gtk::gdk::Key::c | gtk::gdk::Key::C => workdir::EditKey::C,
        gtk::gdk::Key::v | gtk::gdk::Key::V => workdir::EditKey::V,
        gtk::gdk::Key::Delete | gtk::gdk::Key::KP_Delete => workdir::EditKey::Delete,
        gtk::gdk::Key::F2 => workdir::EditKey::F2,
        _ => return None,
    };
    workdir::tree_edit_key(ctrl, shift, alt, super_key, edit)
}

fn handle_tree_edit(reload: &HistoryReload, edit: workdir::TreeEdit) {
    match edit {
        workdir::TreeEdit::Copy => tree_copy(reload),
        workdir::TreeEdit::Paste => tree_paste(reload),
        workdir::TreeEdit::Delete => confirm_tree_delete(reload),
        workdir::TreeEdit::Rename => prompt_tree_rename(reload),
    }
}

fn current_tree_rel(reload: &HistoryReload) -> Option<PathBuf> {
    reload
        .changes
        .tree_current
        .borrow()
        .clone()
        .or_else(|| reload.changes.tree_cursor.borrow().clone())
}

fn current_tree_is_dir(reload: &HistoryReload, rel: &Path) -> bool {
    reload
        .changes
        .tree_rows
        .borrow()
        .iter()
        .find(|row| row.node.rel == rel)
        .is_some_and(|row| row.node.is_dir)
}

fn current_paste_dest(reload: &HistoryReload) -> PathBuf {
    match current_tree_rel(reload) {
        Some(rel) => {
            let is_dir = current_tree_is_dir(reload, &rel);
            workdir::paste_dest(Some(&rel), is_dir)
        }
        None => PathBuf::new(),
    }
}

fn tree_drop_dest(reload: &HistoryReload, y: f64) -> PathBuf {
    if let Some(row) = reload.changes.files.row_at_y(y as i32) {
        if let Some(rel) = change_row_path(&row) {
            let path = PathBuf::from(rel);
            let is_dir = current_tree_is_dir(reload, &path);
            return workdir::paste_dest(Some(&path), is_dir);
        }
    }
    PathBuf::new()
}

fn tree_copy(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let abs = repo.join(&rel);
    reload.changes.clipboard.replace(vec![rel.clone()]);
    let file = gio::File::for_path(&abs);
    let list = gtk::gdk::FileList::from_array(&[file]);
    reload.changes.files.clipboard().set(&list);
}

fn tree_paste(reload: &HistoryReload) {
    let dest = current_paste_dest(reload);
    let internal = reload.changes.clipboard.borrow().clone();
    if !internal.is_empty() {
        let Some(repo) = reload.opened_repo.borrow().clone() else {
            return;
        };
        for src in internal {
            let name = src
                .file_name()
                .and_then(|name| name.to_str())
                .unwrap_or("copy")
                .to_string();
            if let Err(err) = workdir::copy_path(&repo, &src, &dest, &name) {
                reload
                    .overlay
                    .add_toast(adw::Toast::new(&format!("Could not paste: {err}")));
            }
        }
        refresh_changes(reload);
        refresh_tree(reload);
        return;
    }
    let clipboard = reload.changes.files.clipboard();
    clipboard.read_value_async(
        gtk::gdk::FileList::static_type(),
        glib::Priority::DEFAULT,
        None::<&gio::Cancellable>,
        clone!(
            #[strong]
            reload,
            move |result| {
                let Ok(value) = result else {
                    return;
                };
                let Ok(list) = value.get::<gtk::gdk::FileList>() else {
                    return;
                };
                paste_gio_files(&reload, &list.files(), &dest);
            }
        ),
    );
}

fn paste_gio_files(reload: &HistoryReload, files: &[gio::File], dest: &Path) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    for file in files {
        let Some(src) = file.path() else {
            continue;
        };
        let name = src
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("copy")
            .to_string();
        if let Err(err) = workdir::paste_external(&repo, dest, &src, &name) {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not drop: {err}")));
        }
    }
    refresh_changes(reload);
    refresh_tree(reload);
}

fn prompt_tree_rename(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    let current = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("")
        .to_string();
    if current.is_empty() {
        return;
    }
    let entry = gtk::Entry::builder()
        .text(&current)
        .activates_default(true)
        .build();
    entry.select_region(0, -1);
    let dialog = adw::AlertDialog::builder()
        .heading("Rename")
        .body("The new name stays in the same folder. Paths outside the worktree and .git are refused.")
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("rename", "Rename");
    dialog.set_response_appearance("rename", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("rename"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            entry,
            move |_, response| {
                if response != "rename" {
                    return;
                }
                apply_tree_rename(&reload, &rel, entry.text().as_str());
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
}

fn apply_tree_rename(reload: &HistoryReload, rel: &Path, new_name: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match workdir::rename_path(&repo, rel, new_name) {
        Ok(dest) => {
            retarget_tree_paths(reload, rel, &dest);
            if let Some(cur) = reload.editor.current_rel() {
                let next = workdir::retarget_rel(&cur, rel, &dest);
                if next != cur {
                    let display = workdir::file_display_path(&repo, &next)
                        .unwrap_or_else(|_| next.display().to_string());
                    let abs = repo.join(&next);
                    reload.editor.retarget(&next, &display, abs.to_str());
                }
            }
            refresh_changes(reload);
            refresh_tree(reload);
            select_tree_path(reload, &dest, false);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not rename: {err}"))),
    }
}

fn retarget_tree_paths(reload: &HistoryReload, from: &Path, to: &Path) {
    let mut expanded = reload.changes.expanded.borrow_mut();
    let next: HashSet<PathBuf> = expanded
        .iter()
        .map(|path| workdir::retarget_rel(path, from, to))
        .collect();
    *expanded = next;
    drop(expanded);
    let mut clip = reload.changes.clipboard.borrow_mut();
    for path in clip.iter_mut() {
        *path = workdir::retarget_rel(path, from, to);
    }
    if reload
        .changes
        .tree_current
        .borrow()
        .as_deref()
        .is_some_and(|path| path == from || path.starts_with(from))
    {
        let cur = reload.changes.tree_current.borrow().clone();
        if let Some(cur) = cur {
            reload
                .changes
                .tree_current
                .replace(Some(workdir::retarget_rel(&cur, from, to)));
        }
    }
    if reload
        .changes
        .tree_cursor
        .borrow()
        .as_deref()
        .is_some_and(|path| path == from || path.starts_with(from))
    {
        let cur = reload.changes.tree_cursor.borrow().clone();
        if let Some(cur) = cur {
            reload
                .changes
                .tree_cursor
                .replace(Some(workdir::retarget_rel(&cur, from, to)));
        }
    }
}

fn prompt_tree_create(reload: &HistoryReload, folder: bool) {
    let dest = current_paste_dest(reload);
    let heading = if folder { "New folder" } else { "New file" };
    let entry = gtk::Entry::builder().activates_default(true).build();
    let dialog = adw::AlertDialog::builder()
        .heading(heading)
        .body("The name is created in the selected folder. Paths outside the worktree and .git are refused.")
        .build();
    dialog.set_extra_child(Some(&entry));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("create", "Create");
    dialog.set_response_appearance("create", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("create"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            entry,
            move |_, response| {
                if response != "create" {
                    return;
                }
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                let name = entry.text();
                let result = if folder {
                    workdir::create_dir(&repo, &dest, name.as_str())
                } else {
                    workdir::create_file(&repo, &dest, name.as_str())
                };
                match result {
                    Ok(rel) => {
                        if !dest.as_os_str().is_empty() {
                            reload.changes.expanded.borrow_mut().insert(dest.clone());
                        }
                        refresh_changes(&reload);
                        refresh_tree(&reload);
                        select_tree_path(&reload, &rel, false);
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not create: {err}"))),
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
}

fn confirm_tree_delete(reload: &HistoryReload) {
    let Some(rel) = current_tree_rel(reload) else {
        return;
    };
    let display = rel
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("this path");
    let dialog = adw::AlertDialog::builder()
        .heading("Delete")
        .body(format!(
            "Delete {display} from the worktree? This cannot be undone."
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("delete", "Delete");
    dialog.set_response_appearance("delete", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "delete" {
                    return;
                }
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                match workdir::delete_path(&repo, &rel) {
                    Ok(()) => {
                        reload.changes.tree_current.replace(None);
                        reload.changes.tree_cursor.replace(None);
                        reload.changes.expanded.borrow_mut().remove(&rel);
                        refresh_changes(&reload);
                        refresh_tree(&reload);
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not delete: {err}"))),
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.files));
}

fn build_conflicts_pane() -> ConflictsPane {
    let heading = gtk::Label::builder()
        .label("Resolve merge conflicts")
        .halign(gtk::Align::Start)
        .wrap(true)
        .css_classes(["heading"])
        .build();
    let list = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::Single)
        .css_classes(["boxed-list", "history-list"])
        .build();
    let list_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .hexpand(true)
        .css_classes(["history-scroll"])
        .child(&list)
        .build();
    let lists = gtk::Box::new(gtk::Orientation::Vertical, 6);
    lists.set_margin_start(12);
    lists.set_margin_end(12);
    lists.set_margin_top(12);
    lists.set_margin_bottom(12);
    lists.append(&heading);
    lists.append(&list_scroll);
    let to_github = sidebar_switcher_button(
        "GitHub",
        "pan-up-symbolic",
        "Show GitHub",
        "<Control>Up",
        "win.show-github",
        None,
    );
    let to_history = sidebar_switcher_button(
        "History",
        "pan-down-symbolic",
        "Show History",
        "<Control>Down",
        "win.show-history",
        None,
    );
    let lists_pane = adw::ToolbarView::new();
    lists_pane.set_content(Some(&lists));
    lists_pane.add_top_bar(&to_github);
    lists_pane.add_bottom_bar(&to_history);

    let ours_buf = sourceview5::Buffer::builder().enable_undo(false).build();
    let theirs_buf = sourceview5::Buffer::builder().enable_undo(false).build();
    let result_buf = sourceview5::Buffer::builder().enable_undo(true).build();
    theme::bind_sourceview_scheme(&ours_buf);
    theme::bind_sourceview_scheme(&theirs_buf);
    theme::bind_sourceview_scheme(&result_buf);
    let ours_view = conflict_source_view(&ours_buf, false);
    let theirs_view = conflict_source_view(&theirs_buf, false);
    let result_view = conflict_source_view(&result_buf, true);

    let sides = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    sides.set_homogeneous(true);
    sides.set_vexpand(true);
    sides.append(&labeled_conflict_view("Ours", &ours_view));
    sides.append(&labeled_conflict_view("Theirs", &theirs_view));

    let use_ours = gtk::Button::builder()
        .label("Use ours")
        .css_classes(["flat"])
        .build();
    let use_theirs = gtk::Button::builder()
        .label("Use theirs")
        .css_classes(["flat"])
        .build();
    let write = gtk::Button::builder()
        .label("Write and stage…")
        .css_classes(["suggested-action", "pill"])
        .halign(gtk::Align::End)
        .hexpand(true)
        .build();
    let actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    actions.append(&use_ours);
    actions.append(&use_theirs);
    actions.append(&write);

    let editor = gtk::Box::new(gtk::Orientation::Vertical, 8);
    editor.set_margin_start(12);
    editor.set_margin_end(12);
    editor.set_margin_top(8);
    editor.set_margin_bottom(12);
    editor.append(&sides);
    editor.append(&labeled_conflict_view("Result", &result_view));
    editor.append(&actions);

    let pick = adw::StatusPage::builder()
        .title("Select a file")
        .description("Choose a conflicted path to compare ours, theirs, and the result.")
        .icon_name("dialog-warning-symbolic")
        .build();
    let binary = adw::StatusPage::builder()
        .title("Binary file")
        .description("This conflict is binary and is not shown as text.")
        .icon_name("dialog-warning-symbolic")
        .build();
    let editor_stack = gtk::Stack::new();
    editor_stack.add_named(&pick, Some("pick"));
    editor_stack.add_named(&binary, Some("binary"));
    editor_stack.add_named(&editor, Some("editor"));
    editor_stack.set_visible_child_name("pick");

    ConflictsPane {
        lists: lists_pane,
        heading,
        list,
        editor_stack,
        ours_buf,
        theirs_buf,
        result_buf,
        use_ours,
        use_theirs,
        write,
        current: Rc::new(RefCell::new(None)),
        last_sides: Rc::new(RefCell::new(None)),
        to_github,
    }
}

fn conflict_source_view(buffer: &sourceview5::Buffer, editable: bool) -> sourceview5::View {
    let view = sourceview5::View::with_buffer(buffer);
    view.set_editable(editable);
    view.set_cursor_visible(editable);
    view.set_monospace(true);
    view.set_wrap_mode(gtk::WrapMode::WordChar);
    view.set_hexpand(true);
    view.set_vexpand(true);
    view.set_top_margin(8);
    view.set_bottom_margin(8);
    view.set_left_margin(8);
    view.set_right_margin(8);
    view
}

fn labeled_conflict_view(title: &str, view: &sourceview5::View) -> gtk::Box {
    let heading = gtk::Label::builder()
        .label(title)
        .halign(gtk::Align::Start)
        .css_classes(["heading"])
        .build();
    let scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .min_content_height(120)
        .child(view)
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 4);
    box_.set_hexpand(true);
    box_.set_vexpand(true);
    box_.append(&heading);
    box_.append(&scroll);
    box_
}

fn refresh_changes(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        reload.changes.stack.set_visible_child_name("none");
        reload.changes.commit.set_sensitive(false);
        reload.commit_action.set_enabled(false);
        reload.changes.last.replace(None);
        reload.changes.current.replace(None);
        reload.changes.cursor.replace(None);
        reload.changes.tree_cursor.replace(None);
        reload.changes.tree_current.replace(None);
        reload.changes.tree_rows.replace(Vec::new());
        reload.changes.expanded.borrow_mut().clear();
        reload.changes.composer.set_visible(false);
        clear_listbox(&reload.changes.files);
        sync_changes_pending_dot(reload, false);
        return;
    };
    match git::load_status(&path) {
        Ok(status) => fill_changes(&status, reload),
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list changes: {err}")));
            reload.changes.stack.set_visible_child_name("none");
            reload.changes.commit.set_sensitive(false);
            reload.commit_action.set_enabled(false);
            reload.changes.last.replace(None);
            reload.changes.current.replace(None);
            reload.changes.cursor.replace(None);
            reload.changes.composer.set_visible(false);
            sync_changes_pending_dot(reload, false);
        }
    }
}

fn fill_changes(status: &git::WorktreeStatus, reload: &HistoryReload) {
    let in_changes = reload.sidebar_mode.get() == git::SidebarMode::Changes;
    let first = reload.changes.last.borrow().is_none();
    if reload.changes.last.borrow().as_ref() == Some(status) {
        update_commit_sensitive(reload, status);
        sync_changes_pending_dot(reload, !status.is_clean());
        if in_changes {
            sync_changes_layout(reload, status, false);
            if reload.changes.tab.get() == workdir::RepoTab::Repository {
                refresh_tree(reload);
            }
        }
        return;
    }
    clear_listbox(&reload.changes.unstaged);
    clear_listbox(&reload.changes.staged);
    clear_listbox(&reload.changes.conflicts);
    let mut unstaged_n = 0;
    let mut staged_n = 0;
    for entry in &status.entries {
        if entry.staged == Some(git::StatusKind::Conflicted)
            || entry.unstaged == Some(git::StatusKind::Conflicted)
        {
            continue;
        }
        if let Some(kind) = entry.unstaged {
            append_change_row(
                &reload.changes.unstaged,
                &entry.path,
                kind,
                Some(true),
                reload,
            );
            unstaged_n += 1;
        }
        if let Some(kind) = entry.staged {
            append_change_row(
                &reload.changes.staged,
                &entry.path,
                kind,
                Some(false),
                reload,
            );
            staged_n += 1;
        }
    }
    reload.changes.conflicts_wrap.set_visible(false);
    reload.changes.unstaged_wrap.set_visible(unstaged_n > 0);
    reload.changes.staged_wrap.set_visible(staged_n > 0);
    if status.is_clean() {
        reload.changes.stack.set_visible_child_name("clean");
    } else {
        reload.changes.stack.set_visible_child_name("work");
    }
    update_commit_sensitive(reload, status);
    sync_changes_pending_dot(reload, !status.is_clean());
    if !in_changes {
        reload.changes.composer.set_visible(false);
        reload.changes.last.replace(Some(status.clone()));
        maybe_live_sidebar_switch(reload);
        return;
    }
    sync_repo_tab(reload, status, first);
    reload.changes.last.replace(Some(status.clone()));
    sync_changes_layout(reload, status, true);
    maybe_live_sidebar_switch(reload);
}

fn sync_changes_layout(reload: &HistoryReload, status: &git::WorktreeStatus, load_conflicts: bool) {
    let leaving_history = reload.sidebar_stack.visible_child_name().as_deref() == Some("history");
    if !leaving_history {
        reload
            .sidebar_stack
            .set_transition_type(gtk::StackTransitionType::None);
    }
    if status.has_conflicts() {
        reload.changes.composer.set_visible(false);
        reload.changes.tab_bar.set_visible(false);
        let already = reload.sidebar_stack.visible_child_name().as_deref() == Some("wizard");
        reload.sidebar_stack.set_visible_child_name("wizard");
        reload.content_host.set_visible_child_name("wizard");
        sync_changes_file_actions(reload);
        if load_conflicts || !already {
            refresh_conflicts(reload);
        }
        return;
    }
    reload.sidebar_stack.set_visible_child_name("changes");
    reload.changes.tab_bar.set_visible(true);
    if reload.changes.tab.get() == workdir::RepoTab::Repository {
        reload.changes.composer.set_visible(false);
        show_repository_editor(reload);
        sync_changes_file_actions(reload);
        return;
    }
    reload.content_host.set_visible_child_name("preview");
    if status.is_clean() {
        reload.changes.current.replace(None);
        reload.changes.composer.set_visible(false);
        reload.preview.set_empty_copy(
            "No local changes",
            "The working tree matches the current commit.",
        );
        reload.preview.show_none();
        sync_changes_file_actions(reload);
        return;
    }
    reload.changes.composer.set_visible(true);
    reload.preview.set_empty_copy(
        "Select a file",
        "Choose a path in the sidebar to compare before and after.",
    );
    restore_change_preview(reload, status);
    sync_changes_file_actions(reload);
}

fn stage_all_unstaged(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::stage_unstaged(&repo) {
        Ok(0) => {}
        Ok(_) => refresh_changes(reload),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

fn unstage_all_staged(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::unstage_staged(&repo) {
        Ok(0) => {}
        Ok(_) => refresh_changes(reload),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
    }
}

fn clear_listbox(list: &gtk::ListBox) {
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
}

fn append_change_row(
    list: &gtk::ListBox,
    path: &str,
    kind: git::StatusKind,
    stage: Option<bool>,
    reload: &HistoryReload,
) {
    let display = Path::new(path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(path);
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(path)
        .css_classes(["commit-file-name"])
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(4);
    box_.set_margin_end(8);
    box_.set_margin_top(6);
    box_.set_margin_bottom(6);
    box_.append(&file_mime_icon(path));
    box_.append(&name);
    if let Some(stage) = stage {
        let button = if stage {
            let button = gtk::Button::builder()
                .icon_name("list-add-symbolic")
                .valign(gtk::Align::Center)
                .has_frame(false)
                .tooltip_text(chrome::tooltip_with_shortcut("Add to stage", "plus"))
                .css_classes(["flat", "change-stage"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label("Add to stage")]);
            button
        } else {
            let button = gtk::Button::builder()
                .icon_name("list-remove-symbolic")
                .valign(gtk::Align::Center)
                .has_frame(false)
                .tooltip_text(chrome::tooltip_with_shortcut("Remove from stage", "minus"))
                .css_classes(["flat", "change-stage"])
                .build();
            button.update_property(&[gtk::accessible::Property::Label("Remove from stage")]);
            button
        };
        let file = path.to_string();
        button.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                let Some(repo) = reload.opened_repo.borrow().clone() else {
                    return;
                };
                let result = if stage {
                    git::stage_path(&repo, Path::new(&file))
                } else {
                    git::unstage_path(&repo, Path::new(&file))
                };
                match result {
                    Ok(()) => refresh_changes(&reload),
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not update index: {err}"))),
                }
            }
        ));
        box_.append(&button);
    }
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(stage.is_some())
        .selectable(true)
        .tooltip_text(path)
        .css_classes(["commit-file"])
        .build();
    let a11y = format!("{display}, {}", status_kind_label(kind));
    row.update_property(&[gtk::accessible::Property::Label(&a11y)]);
    if let Some(unstaged) = stage {
        let side = if unstaged {
            git::StatusSide::Unstaged
        } else {
            git::StatusSide::Staged
        };
        let file = path.to_string();
        let select = Rc::new(clone!(
            #[strong]
            reload,
            #[strong]
            row,
            move || show_change_sides(&reload, &file, side, &row)
        ));
        row.connect_activate(clone!(
            #[strong]
            select,
            move |_| select()
        ));
        let click = gtk::GestureClick::new();
        click.connect_released(clone!(
            #[strong]
            select,
            move |_, _, _, _| select()
        ));
        row.add_controller(click);
    }
    list.append(&row);
}

/// Which A/B pair to load after a Changes list rebuild.
#[must_use]
fn change_preview_side(entry: &git::StatusEntry, last: git::StatusSide) -> Option<git::StatusSide> {
    if entry.staged == Some(git::StatusKind::Conflicted)
        || entry.unstaged == Some(git::StatusKind::Conflicted)
    {
        return None;
    }
    match last {
        git::StatusSide::Unstaged if entry.unstaged.is_some() => Some(git::StatusSide::Unstaged),
        git::StatusSide::Staged if entry.staged.is_some() => Some(git::StatusSide::Staged),
        _ if entry.unstaged.is_some() => Some(git::StatusSide::Unstaged),
        _ if entry.staged.is_some() => Some(git::StatusSide::Staged),
        _ => None,
    }
}

fn clear_change_row_highlights(reload: &HistoryReload) {
    for list in [
        &reload.changes.unstaged,
        &reload.changes.staged,
        &reload.changes.conflicts,
    ] {
        let mut i = 0;
        while let Some(row) = list.row_at_index(i) {
            row.remove_css_class("selected");
            row.remove_css_class("nav-cursor");
            i += 1;
        }
    }
}

fn highlight_change_row(list: &gtk::ListBox, path: &str) {
    highlight_change_row_class(list, path, "selected");
}

fn highlight_change_row_class(list: &gtk::ListBox, path: &str, class: &str) {
    let mut i = 0;
    while let Some(row) = list.row_at_index(i) {
        if change_row_path(&row).as_deref() == Some(path) {
            row.add_css_class(class);
            return;
        }
        i += 1;
    }
}

fn change_row_path(row: &gtk::ListBoxRow) -> Option<String> {
    row.tooltip_text().map(|tip| tip.to_string())
}

fn show_change_sides(
    reload: &HistoryReload,
    path: &str,
    side: git::StatusSide,
    row: &gtk::ListBoxRow,
) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    reload.changes.on_switcher.set(false);
    reload.changes.on_github_switcher.set(false);
    reload.changes.to_history.remove_css_class("nav-cursor");
    reload.changes.to_github.remove_css_class("nav-cursor");
    clear_change_row_highlights(reload);
    row.add_css_class("selected");
    reload
        .changes
        .current
        .replace(Some((path.to_string(), side)));
    reload
        .changes
        .cursor
        .replace(Some((path.to_string(), side)));
    match git::load_worktree_sides(&repo, Path::new(path), side) {
        Ok(sides) => reload.preview.show_sides(&sides),
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not load file: {err}"))),
    }
}

fn restore_change_preview(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let Some((path, last)) = reload.changes.current.borrow().clone() else {
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(entry) = status.entries.iter().find(|entry| entry.path == path) else {
        reload.changes.current.replace(None);
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(side) = change_preview_side(entry, last) else {
        reload.changes.current.replace(None);
        clamp_changes_cursor(reload);
        park_changes_cursor(reload);
        reload.preview.show_none();
        return;
    };
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    clear_change_row_highlights(reload);
    let list = match side {
        git::StatusSide::Unstaged => &reload.changes.unstaged,
        git::StatusSide::Staged => &reload.changes.staged,
    };
    highlight_change_row(list, &path);
    reload.changes.current.replace(Some((path.clone(), side)));
    reload.changes.cursor.replace(Some((path.clone(), side)));
    match git::load_worktree_sides(&repo, Path::new(&path), side) {
        Ok(sides) => reload.preview.show_sides_if_changed(&sides),
        Err(_) => reload.preview.show_none(),
    }
}

fn clamp_changes_cursor(reload: &HistoryReload) {
    let items = changes_nav_items(reload);
    let keep = reload
        .changes
        .cursor
        .borrow()
        .as_ref()
        .is_some_and(|(path, side)| items.iter().any(|(p, s)| p == path && s == side));
    if !keep {
        reload.changes.cursor.replace(None);
    }
}

fn status_kind_label(kind: git::StatusKind) -> &'static str {
    match kind {
        git::StatusKind::Untracked => "Untracked",
        git::StatusKind::Added => "Added",
        git::StatusKind::Modified => "Modified",
        git::StatusKind::Deleted => "Deleted",
        git::StatusKind::Conflicted => "Conflicted",
    }
}

fn update_commit_sensitive(reload: &HistoryReload, status: &git::WorktreeStatus) {
    let subject = composer_buffer_text(&reload.changes.subject);
    let ready = !status.has_conflicts()
        && !status.detached
        && status.staged_count() > 0
        && !subject.trim().is_empty();
    reload.changes.commit.set_sensitive(ready);
    reload.commit_action.set_enabled(ready);
    let tip = if status.detached {
        "Commit is not available on a detached HEAD.".to_string()
    } else if status.has_conflicts() {
        "Resolve merge conflicts before committing.".to_string()
    } else if status.staged_count() == 0 {
        "Stage files to commit.".to_string()
    } else if subject.trim().is_empty() {
        "Enter a commit subject.".to_string()
    } else {
        chrome::tooltip_with_shortcut("Commit staged files", "<Control>Return")
    };
    reload.changes.commit.set_tooltip_text(Some(tip.as_str()));
}

fn commit_message(reload: &HistoryReload) -> String {
    git::format_commit_message(
        &composer_buffer_text(&reload.changes.subject),
        &composer_buffer_text(&reload.changes.body),
    )
}

fn confirm_commit(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let status = match git::load_status(&path) {
        Ok(status) => status,
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list changes: {err}")));
            return;
        }
    };
    if status.has_conflicts() {
        reload.overlay.add_toast(adw::Toast::new(
            "Index has conflicts. Resolve them before committing.",
        ));
        return;
    }
    if status.detached {
        reload
            .overlay
            .add_toast(adw::Toast::new("Cannot commit on a detached HEAD."));
        return;
    }
    let message = commit_message(reload);
    if message.trim().is_empty() {
        reload
            .overlay
            .add_toast(adw::Toast::new("Enter a commit subject."));
        return;
    }
    let n = status.staged_count();
    let branch = status.branch.clone().unwrap_or_else(|| "HEAD".to_string());
    let heading = if status.unborn {
        "Create the first commit?".to_string()
    } else {
        format!("Commit to {branch}?")
    };
    let body = format!(
        "Create a commit with {n} staged file(s) on {branch}. This writes the index and moves the branch. It cannot be undone from Git Manager."
    );
    let dialog = adw::AlertDialog::builder()
        .heading(&heading)
        .body(&body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("commit", "Commit");
    dialog.set_response_appearance("commit", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("commit"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "commit" {
                    return;
                }
                match git::commit_index(&path, &message) {
                    Ok(_) => {
                        reload
                            .overlay
                            .add_toast(adw::Toast::new("Created a local commit."));
                        reload.changes.subject.buffer().set_text("");
                        reload.changes.body.buffer().set_text("");
                        refresh_changes(&reload);
                        reload_history_scope(&path, &reload);
                    }
                    Err(err) => {
                        let text = err.message().to_string();
                        let toast = if text.contains("config") || text.contains("signature") {
                            format!("Could not commit: {err}. Set user.name and user.email in Git.")
                        } else {
                            format!("Could not commit: {err}")
                        };
                        reload.overlay.add_toast(adw::Toast::new(&toast));
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.changes.commit));
}

fn refresh_conflicts(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        clear_conflict_editor(reload);
        return;
    };
    match git::load_conflicts(&path) {
        Ok(files) => fill_conflicts(&files, reload),
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list conflicts: {err}")));
            clear_conflict_editor(reload);
        }
    }
}

#[must_use]
fn conflict_helper_heading(n: usize) -> String {
    match n {
        1 => "Resolve 1 merge conflict".to_string(),
        n => format!("Resolve {n} merge conflicts"),
    }
}

#[must_use]
fn next_conflict_path<'a>(
    files: &'a [git::ConflictFile],
    current: Option<&str>,
) -> Option<&'a str> {
    if let Some(cur) = current {
        if let Some(file) = files.iter().find(|file| file.path == cur) {
            return Some(file.path.as_str());
        }
    }
    files.first().map(|file| file.path.as_str())
}

fn fill_conflicts(files: &[git::ConflictFile], reload: &HistoryReload) {
    clear_listbox(&reload.conflicts.list);
    reload
        .conflicts
        .heading
        .set_label(&conflict_helper_heading(files.len()));
    let current = reload.conflicts.current.borrow().clone();
    for file in files {
        let row = adw::ActionRow::builder()
            .title(recents::basename_label(Path::new(&file.path)))
            .subtitle(&file.path)
            .activatable(true)
            .build();
        if file.binary {
            row.add_suffix(
                &gtk::Label::builder()
                    .label("Binary")
                    .css_classes(["caption", "dim-label"])
                    .build(),
            );
        }
        reload.conflicts.list.append(&row);
    }
    match next_conflict_path(files, current.as_deref()) {
        Some(path) => show_conflict_file(reload, path),
        None => clear_conflict_editor(reload),
    }
}

fn clear_conflict_editor(reload: &HistoryReload) {
    reload.conflicts.ours_buf.set_text("");
    reload.conflicts.theirs_buf.set_text("");
    reload.conflicts.result_buf.set_text("");
    reload.conflicts.current.replace(None);
    reload.conflicts.last_sides.replace(None);
    reload.conflicts.editor_stack.set_visible_child_name("pick");
}

fn show_conflict_file(reload: &HistoryReload, rel: &str) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    match git::load_conflict_sides(&repo, Path::new(rel)) {
        Ok(sides) => {
            reload.conflicts.current.replace(Some(rel.to_string()));
            reload.conflicts.last_sides.replace(Some(sides.clone()));
            if sides.binary {
                reload
                    .conflicts
                    .editor_stack
                    .set_visible_child_name("binary");
                return;
            }
            reload
                .conflicts
                .ours_buf
                .set_text(sides.ours.as_deref().unwrap_or(""));
            reload
                .conflicts
                .theirs_buf
                .set_text(sides.theirs.as_deref().unwrap_or(""));
            reload
                .conflicts
                .result_buf
                .set_text(sides.result.as_deref().unwrap_or(""));
            apply_guessed_language(
                &reload.conflicts.ours_buf,
                &reload.conflicts.theirs_buf,
                rel,
            );
            apply_guessed_language(
                &reload.conflicts.result_buf,
                &reload.conflicts.result_buf,
                rel,
            );
            reload
                .conflicts
                .editor_stack
                .set_visible_child_name("editor");
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not load conflict: {err}"))),
    }
}

fn fill_result_from_side(reload: &HistoryReload, ours: bool) {
    let Some(sides) = reload.conflicts.last_sides.borrow().clone() else {
        return;
    };
    let text = if ours {
        sides.ours.as_deref().unwrap_or("")
    } else {
        sides.theirs.as_deref().unwrap_or("")
    };
    reload.conflicts.result_buf.set_text(text);
}

fn confirm_write_resolution(reload: &HistoryReload) {
    let Some(repo) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = reload.conflicts.current.borrow().clone() else {
        return;
    };
    let buffer = &reload.conflicts.result_buf;
    let text = buffer.text(&buffer.start_iter(), &buffer.end_iter(), true);
    let dialog = adw::AlertDialog::builder()
        .heading("Write this resolution?")
        .body(format!(
            "Replace {rel} in the working tree and stage it. This cannot be undone from Git Manager."
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("write", "Write and stage");
    dialog.set_response_appearance("write", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "write" {
                    return;
                }
                match git::write_resolution(&repo, Path::new(&rel), text.as_bytes()) {
                    Ok(()) => {
                        refresh_changes(&reload);
                        let remaining = git::load_conflicts(&repo)
                            .map(|files| files.len())
                            .unwrap_or(1);
                        let toast = if remaining == 0 {
                            if git::merge_in_progress(&repo).unwrap_or(false) {
                                "Conflicts resolved. Commit the merge."
                            } else {
                                "Conflicts resolved."
                            }
                        } else {
                            "Wrote and staged the resolution."
                        };
                        reload.overlay.add_toast(adw::Toast::new(toast));
                    }
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                        "Could not write resolution: {err}"
                    ))),
                }
            }
        ),
    );
    dialog.present(Some(&reload.conflicts.write));
}

fn start_repo_watch(reload: &HistoryReload, repo_path: &Path) {
    reload.monitors.borrow_mut().clear();
    let Ok(repo) = git::open_repository(repo_path) else {
        return;
    };
    let git_dir = repo.path().to_path_buf();
    drop(repo);
    let mut holders = Vec::new();
    attach_watch(&git_dir, true, reload, &mut holders);
    for rel in git::GIT_WATCH_RELATIVE {
        let path = git_dir.join(rel);
        let directory = *rel == "refs";
        attach_watch(&path, directory, reload, &mut holders);
        if directory {
            attach_watch(&path.join("heads"), true, reload, &mut holders);
            attach_watch(&path.join("remotes"), true, reload, &mut holders);
        }
    }
    *reload.monitors.borrow_mut() = holders;
}

fn attach_watch(
    path: &Path,
    directory: bool,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    if directory && !path.is_dir() {
        return;
    }
    if !directory && !path.is_file() {
        return;
    }
    let file = gio::File::for_path(path);
    let monitor = if directory {
        file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    } else {
        file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    };
    let Ok(monitor) = monitor else {
        return;
    };
    monitor.connect_changed(clone!(
        #[strong]
        reload,
        move |_, _, _, _| schedule_local_refresh(&reload)
    ));
    holders.push(monitor);
}

/// Refresh History/Changes/Conflicts from disk. Never fetch.
fn schedule_local_refresh(reload: &HistoryReload) {
    if reload.refreshing.get() {
        reload.refresh_pending.set(true);
        return;
    }
    if let Some(id) = reload.debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
        run_local_refresh(&queued);
    });
    *reload.debounce.borrow_mut() = Some(id);
}

fn run_local_refresh(reload: &HistoryReload) {
    reload.debounce.borrow_mut().take();
    if reload.refreshing.get() {
        reload.refresh_pending.set(true);
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    reload.refreshing.set(true);
    reload_history_scope(&path, reload);
    reload.refreshing.set(false);
    if reload.refresh_pending.get() {
        reload.refresh_pending.set(false);
        schedule_local_refresh(reload);
    }
}

/// OAuth git HTTPS for explicit Fetch/Push only (T16–T17). SSH and signed-out
/// HTTPS stay on the credential helper. Token load failure is `None`.
fn github_https_auth_for_fetch_push(
    url: &str,
    reason: github::GithubNetworkReason,
) -> Option<git::HttpsPlaintextAuth> {
    if github::github_mode_enter_uses_transport() {
        return None;
    }
    if !github::github_oauth_git_https_is_allowed(reason) {
        return None;
    }
    let store = github::LibsecretTokenStore::new();
    let tokens = match store.load() {
        Ok(Some(tokens)) => tokens,
        Ok(None) | Err(_) => return None,
    };
    github::github_https_git_auth(url, Some(tokens.access_token.as_str()))
}

fn do_fetch(reload: &HistoryReload) {
    let Some(path) = reload.opened_repo.borrow().clone() else {
        reload
            .overlay
            .add_toast(adw::Toast::new("Open a repository first."));
        return;
    };
    let remotes = match git::list_remotes(&path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return;
        }
    };
    let Some(name) = git::default_remote_name(&remotes).map(str::to_owned) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("No remotes configured."));
        return;
    };
    let url = remotes
        .iter()
        .find(|remote| remote.name == name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    let auth = github_https_auth_for_fetch_push(url, github::GithubNetworkReason::UserAction);
    match git::fetch_remote(&path, &name, auth.as_ref()) {
        Ok(()) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Fetched from {name}.")));
            reload_history_scope(&path, reload);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not fetch: {err}"))),
    }
}

fn confirm_push(reload: &HistoryReload) {
    if github::github_mode_enter_uses_transport() {
        return;
    }
    if !github::github_push_diagnostic_is_allowed(github::GithubNetworkReason::UserAction) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        reload
            .overlay
            .add_toast(adw::Toast::new("Open a repository first."));
        return;
    };
    let remotes = match git::list_remotes(&path) {
        Ok(remotes) => remotes,
        Err(err) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Could not list remotes: {err}")));
            return;
        }
    };
    if remotes.is_empty() {
        reload
            .overlay
            .add_toast(adw::Toast::new("No remotes configured."));
        return;
    }
    let remote_name = git::default_remote_name(&remotes)
        .unwrap_or("origin")
        .to_string();
    let url = remotes
        .iter()
        .find(|remote| remote.name == remote_name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    let auth = github_https_auth_for_fetch_push(url, github::GithubNetworkReason::UserAction);
    if let Err(err) = git::fetch_remote(&path, &remote_name, auth.as_ref()) {
        reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not fetch: {err}")));
        return;
    }
    reload_history_scope(&path, reload);
    let readiness = match git::classify_push_readiness(&path) {
        Ok(readiness) => readiness,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not compare with {remote_name}: {err}"
            )));
            return;
        }
    };
    match git::push_action(&readiness) {
        git::PushAction::SkipEven => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Already up to date with {remote_name}."
            )));
        }
        git::PushAction::ConfirmPush => present_push_confirm(reload, &path, &remotes, &remote_name),
        git::PushAction::PauseForPull => {
            present_push_pause(reload, &path, &remote_name, &readiness)
        }
    }
}

fn present_push_confirm(
    reload: &HistoryReload,
    path: &std::path::Path,
    remotes: &[git::RemoteInfo],
    remote_name: &str,
) {
    let branch = reload
        .selected_branch
        .borrow()
        .clone()
        .filter(|name| name != VIEW_ALL_LABEL)
        .unwrap_or_else(|| "HEAD".to_string());
    let dialog = adw::AlertDialog::builder()
        .heading(format!("Push {branch}?"))
        .body(format!(
            "Push the current local branch to {remote_name}. This is not a force push."
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("push", "Push");
    dialog.set_response_appearance("push", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let path = path.to_path_buf();
    let remotes = remotes.to_vec();
    let remote_name = remote_name.to_string();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "push" {
                    return;
                }
                execute_push(&reload, &path, &remotes, &remote_name);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn present_push_pause(
    reload: &HistoryReload,
    path: &std::path::Path,
    remote_name: &str,
    readiness: &git::PushReadiness,
) {
    let head = readiness.head();
    let upstream = readiness.upstream();
    let origin_line = match upstream {
        Some(tip) => format!("{remote_name} is {} ({}).", tip.short_id(), tip.subject()),
        None => format!("{remote_name} has no tracking tip."),
    };
    let dialog = adw::AlertDialog::builder()
        .heading("Cannot push yet")
        .body(format!(
            "HEAD is {} ({}).\n{origin_line}\nPull to merge, then Push again. This is not a force push.",
            head.short_id(),
            head.subject()
        ))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("pull", "Pull");
    dialog.set_response_appearance("pull", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let path = path.to_path_buf();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "pull" {
                    return;
                }
                match git::pull_upstream(&path) {
                    Ok(git::PullResult::FastForward) => {
                        reload.overlay.add_toast(adw::Toast::new(
                            "Pulled (fast-forward). Push again if you have commits to publish.",
                        ));
                    }
                    Ok(git::PullResult::Merged) => {
                        reload.overlay.add_toast(adw::Toast::new(
                            "Merged into this branch. Push again to publish.",
                        ));
                    }
                    Ok(git::PullResult::Conflicts) => {
                        reload.overlay.add_toast(adw::Toast::new(
                            "Pull left conflicts. Resolve them in Changes, then commit.",
                        ));
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not pull: {err}"))),
                }
                reload_history_scope(&path, &reload);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn execute_push(
    reload: &HistoryReload,
    path: &std::path::Path,
    remotes: &[git::RemoteInfo],
    remote_name: &str,
) {
    let url = remotes
        .iter()
        .find(|remote| remote.name == remote_name)
        .map(|remote| remote.url.as_str())
        .unwrap_or("");
    let auth = github_https_auth_for_fetch_push(url, github::GithubNetworkReason::UserConfirm);
    match git::push_current_branch(path, auth.as_ref()) {
        Ok((remote, dst)) => {
            reload
                .overlay
                .add_toast(adw::Toast::new(&format!("Pushed to {remote} ({dst}).")));
            reload_history_scope(path, reload);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not push: {err}"))),
    }
}

fn focus_is_tools_widget(widget: &gtk::Widget) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        let classes = node.css_classes();
        let class_refs: Vec<&str> = classes.iter().map(|c| c.as_str()).collect();
        if pane::tools_input_owns_keys(node.css_name().as_str(), &class_refs) {
            return true;
        }
        current = node.parent();
    }
    false
}

fn grab_tools_terminal_focus(reload: &HistoryReload) {
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        return;
    }
    let Some(page) = reload.tools_tabs.selected_page() else {
        return;
    };
    let _ = page.child().grab_focus();
}

fn remember_tools_selected_tab(reload: &HistoryReload) {
    let Some(page) = reload.tools_tabs.selected_page() else {
        return;
    };
    let Some(id) = page.keyword() else {
        return;
    };
    let Some(serial) = pane::tools_tab_id_serial(&id) else {
        return;
    };
    let Some(repo) = pane::tools_tab_id_repo(&id) else {
        return;
    };
    reload
        .tools_repo_last
        .borrow_mut()
        .insert(repo.to_path_buf(), serial);
}

fn forget_tools_tab_serial(reload: &HistoryReload, serial: u32) {
    reload
        .tools_repo_last
        .borrow_mut()
        .retain(|_, v| *v != serial);
    reload.tools_active.borrow_mut().remove(&serial);
}

fn collect_tools_session_repos(reload: &HistoryReload) -> Vec<PathBuf> {
    let active = reload.tools_active.borrow();
    let mut repos: Vec<PathBuf> = Vec::new();
    for view in [&reload.tools_tabs, &reload.tools_park] {
        for i in 0..view.n_pages() {
            let page = view.nth_page(i);
            let Some(id) = page.keyword() else {
                continue;
            };
            let Some(serial) = pane::tools_tab_id_serial(&id) else {
                continue;
            };
            if !active.contains(&serial) {
                continue;
            }
            let Some(repo) = pane::tools_tab_id_repo(&id) else {
                continue;
            };
            if !repos.iter().any(|path| path.as_path() == repo) {
                repos.push(repo.to_path_buf());
            }
        }
    }
    repos.sort();
    repos
}

fn sync_tools_session_switcher(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    fill_tools_session_list(reload, &repos);
    let dropdown = pane::tools_session_shows_dropdown(repos.len() as u32);
    if dropdown {
        reload.tools_sessions_stack.set_visible_child_name("menu");
    } else {
        reload.tools_sessions_stack.set_visible_child_name("cycle");
    }
    let next = pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos);
    let on = dropdown || next.is_some();
    reload.cycle_tools_session.set_enabled(on);
    reload.tools_sessions.set_sensitive(next.is_some());
    reload.tools_sessions_menu.set_sensitive(on);
}

fn fill_tools_session_list(reload: &HistoryReload, repos: &[PathBuf]) {
    let list = &reload.tools_sessions_list;
    while let Some(row) = list.row_at_index(0) {
        list.remove(&row);
    }
    let current = reload.opened_repo.borrow();
    for repo in repos {
        let row = gtk::ListBoxRow::new();
        let label = gtk::Label::builder()
            .label(recents::basename_label(repo))
            .xalign(0.0)
            .ellipsize(gtk::pango::EllipsizeMode::Middle)
            .margin_start(10)
            .margin_end(10)
            .margin_top(6)
            .margin_bottom(6)
            .build();
        row.set_child(Some(&label));
        list.append(&row);
        if current.as_deref() == Some(repo.as_path()) {
            list.select_row(Some(&row));
        }
    }
}

fn switch_tools_session(reload: &HistoryReload, path: &Path) {
    load_history(path, reload);
    if reload.opened_repo.borrow().as_deref() != Some(path) {
        return;
    }
    if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
        apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
    }
}

fn activate_cycle_tools_session(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    if pane::tools_session_shows_dropdown(repos.len() as u32) {
        if !pane::tools_pane_show_sidebar(reload.tools_mode.get()) {
            apply_tools_pane_mode(reload, pane::tools_open(reload.tools_mode.get()));
        }
        reload.tools_sessions_menu.popup();
        return;
    }
    let Some(next) = pane::tools_next_session_repo(reload.opened_repo.borrow().as_deref(), &repos)
    else {
        return;
    };
    let next = next.to_path_buf();
    switch_tools_session(reload, &next);
}

fn sync_library_session_dots(reload: &HistoryReload) {
    let repos = collect_tools_session_repos(reload);
    for (path, dot) in reload.library_session_dots.borrow().iter() {
        let on = repos.iter().any(|repo| repo == path);
        dot.set_visible(on);
    }
}

fn tools_tab_serials(view: &adw::TabView) -> Vec<u32> {
    (0..view.n_pages())
        .filter_map(|i| {
            pane::tools_tab_id_serial(view.nth_page(i).keyword().as_deref().unwrap_or(""))
        })
        .collect()
}

fn tools_tab_count_for_repo(view: &adw::TabView, repo: &Path) -> u32 {
    (0..view.n_pages())
        .filter(|&i| {
            pane::tools_tab_id_repo(view.nth_page(i).keyword().as_deref().unwrap_or(""))
                == Some(repo)
        })
        .count() as u32
}

fn park_visible_tools_tabs(reload: &HistoryReload) {
    let from = &reload.tools_tabs;
    let to = &reload.tools_park;
    while from.n_pages() > 0 {
        let page = from.nth_page(0);
        from.transfer_page(
            &page,
            to,
            pane::tools_tab_transfer_append_at(to.n_pages() as u32),
        );
    }
}

fn restore_parked_tools_tabs(reload: &HistoryReload, repo: &Path) {
    let from = &reload.tools_park;
    let to = &reload.tools_tabs;
    let mut i = 0;
    while i < from.n_pages() {
        let page = from.nth_page(i);
        if pane::tools_tab_id_repo(page.keyword().as_deref().unwrap_or("")) == Some(repo) {
            from.transfer_page(
                &page,
                to,
                pane::tools_tab_transfer_append_at(to.n_pages() as u32),
            );
        } else {
            i += 1;
        }
    }
}

fn select_tools_tab_serial(reload: &HistoryReload, serial: u32) {
    for i in 0..reload.tools_tabs.n_pages() {
        let page = reload.tools_tabs.nth_page(i);
        if pane::tools_tab_id_serial(page.keyword().as_deref().unwrap_or("")) == Some(serial) {
            reload.tools_tabs.set_selected_page(&page);
            return;
        }
    }
}

fn sync_tools_tabs_on_repo_change(reload: &HistoryReload, previous: Option<&Path>, next: &Path) {
    if previous == Some(next) {
        return;
    }
    reload.tools_ignore_tabs.set(true);
    remember_tools_selected_tab(reload);
    park_visible_tools_tabs(reload);
    restore_parked_tools_tabs(reload, next);
    let live = tools_tab_serials(&reload.tools_tabs);
    let last = reload.tools_repo_last.borrow().get(next).copied();
    if let Some(id) = pane::tools_tab_to_restore(last, &live) {
        select_tools_tab_serial(reload, id);
        reload.tools_ignore_tabs.set(false);
        grab_tools_terminal_focus(reload);
        return;
    }
    let previous_has_tabs =
        previous.is_some_and(|repo| tools_tab_count_for_repo(&reload.tools_park, repo) > 0);
    let create = pane::tools_should_create_tab_on_repo_switch(
        previous,
        next,
        previous_has_tabs,
        !live.is_empty(),
    );
    reload.tools_ignore_tabs.set(false);
    if create {
        add_tools_terminal_tab(reload);
    }
    sync_tools_session_switcher(reload);
}

/// Sidebar list shortcuts must not consume keys while a Tools terminal is focused.
fn sync_sidebar_accels_for_tools_focus(window: &adw::ApplicationWindow, in_tools: bool) {
    let Some(app) = window.application() else {
        return;
    };
    if in_tools {
        app.set_accels_for_action("win.sidebar-up", &[]);
        app.set_accels_for_action("win.sidebar-down", &[]);
        app.set_accels_for_action("win.commit", &[]);
        app.set_accels_for_action("win.stage-all", &[]);
        app.set_accels_for_action("win.unstage-all", &[]);
        app.set_accels_for_action("win.save-file", &[]);
        app.set_accels_for_action("win.find", &[]);
        app.set_accels_for_action("win.replace", &[]);
        app.set_accels_for_action("win.find-next", &[]);
        app.set_accels_for_action("win.find-prev", &[]);
    } else {
        app.set_accels_for_action("win.sidebar-up", &["<Control>Up"]);
        app.set_accels_for_action("win.sidebar-down", &["<Control>Down"]);
        app.set_accels_for_action("win.commit", &["<Control>Return"]);
        app.set_accels_for_action("win.stage-all", &["<Control>plus", "<Control>KP_Add"]);
        app.set_accels_for_action(
            "win.unstage-all",
            &["<Control>minus", "<Control>KP_Subtract"],
        );
        app.set_accels_for_action("win.save-file", &["<Control>s"]);
        app.set_accels_for_action("win.find", &["<Control>f"]);
        app.set_accels_for_action("win.replace", &["<Control>h"]);
        app.set_accels_for_action("win.find-next", &["F3"]);
        app.set_accels_for_action("win.find-prev", &["<Shift>F3"]);
    }
}

fn widget_has_css_ancestor(widget: &gtk::Widget, class: &str) -> bool {
    let mut current = Some(widget.clone());
    while let Some(node) = current {
        if node.has_css_class(class) {
            return true;
        }
        current = node.parent();
    }
    false
}

fn clear_file_selection(selected_file: &RefCell<Option<gtk::ListBoxRow>>, preview: &PreviewPane) {
    if let Some(row) = selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    preview.show_none();
}

fn clear_sidebar_file_preview(reload: &HistoryReload) {
    match reload.sidebar_mode.get() {
        git::SidebarMode::Changes => {
            reload.changes.current.replace(None);
            reload.preview.set_empty_copy(
                "Select a file",
                "Choose a path in the sidebar to compare before and after.",
            );
            reload.preview.show_none();
            park_changes_cursor(reload);
        }
        git::SidebarMode::History => {
            clear_file_selection(&reload.selected_file, &reload.preview);
            if let Some(cursor) = reload.history_cursor.get() {
                apply_history_cursor(reload, cursor, false);
            }
        }
        git::SidebarMode::GitHub => {}
    }
    maybe_live_sidebar_switch(reload);
}

fn open_files(window: &adw::ApplicationWindow, files: &[gio::File]) {
    let Some(path) = first_local_path(files) else {
        add_window_toast(window, "Open a local Git repository folder or gitdir.");
        return;
    };
    if let Some(action) = window.lookup_action("open-repository-path") {
        action.activate(Some(&path.to_string_lossy().as_ref().to_variant()));
    }
}

fn first_local_path(files: &[gio::File]) -> Option<PathBuf> {
    files.iter().find_map(gio::File::path)
}

fn pick_repository(window: &adw::ApplicationWindow, reload: &HistoryReload) {
    let dialog = gtk::FileDialog::builder()
        .title("Open Repository")
        .modal(true)
        .accept_label("Open")
        .build();
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(grant)));
    }
    dialog.select_folder(
        Some(window),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => load_history(&path, &reload),
                        None => reload
                            .overlay
                            .add_toast(adw::Toast::new("Only local folders can be opened.")),
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

fn is_dialog_dismissed(err: &glib::Error) -> bool {
    err.matches(gtk::DialogError::Dismissed) || err.matches(gtk::DialogError::Cancelled)
}

fn load_history(path: &Path, reload: &HistoryReload) {
    if editor_needs_leave(reload)
        && reload
            .opened_repo
            .borrow()
            .as_ref()
            .is_some_and(|open| open != path)
    {
        request_leave_editor(
            reload,
            PendingLeave::OpenRepo {
                path: path.to_path_buf(),
            },
        );
        return;
    }
    let path = match git::resolve_git_worktree(path) {
        Ok(path) => path,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
            return;
        }
    };
    let branches = match git::load_local_branches(&path) {
        Ok(branches) => branches,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
            return;
        }
    };
    let status = git::load_status(&path).ok();
    let selected = git::open_branch_name(status.as_ref(), &branches).map(str::to_owned);
    let commits = match selected.as_deref() {
        Some(name) => git::load_commits_for_branch(&path, name),
        None => git::load_commits(&path),
    };
    match commits {
        Ok(commits) => {
            reload.preview.show_none();
            let previous = reload.opened_repo.borrow().clone();
            *reload.opened_repo.borrow_mut() = Some(path.clone());
            recents::remember(reload.settings.as_ref(), &path);
            reload.path_button.set_active(false);
            update_path_button(reload);
            refresh_recent_ui(reload);
            replace_rows(&commits, reload);
            fill_branch_dropdown(&branches, selected.as_deref(), reload);
            reload.stack.set_visible_child_name("open");
            reload.library_monitors.borrow_mut().clear();
            sync_repo_chrome(reload);
            start_repo_watch(reload, &path);
            let mode = status
                .as_ref()
                .map(git::WorktreeStatus::default_sidebar_mode)
                .unwrap_or(git::SidebarMode::History);
            apply_sidebar_mode(reload, mode, SidebarModeReason::OpenRepo);
            sync_tools_tabs_on_repo_change(reload, previous.as_deref(), &path);
        }
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            )));
        }
    }
}

/// Cap for the dropdown body: 90% of the window, and never past the
/// bottom edge under the path button.
fn picker_height_cap(window_h: i32, button_bottom: i32) -> i32 {
    if window_h <= 0 {
        return 1;
    }
    let cap_90 = ((f64::from(window_h) * 0.9).round() as i32).max(1);
    let room = (window_h - button_bottom - PICKER_EDGE_MARGIN_PX).max(1);
    room.min(cap_90)
}

fn picker_alloc_height(content_h: i32, cap: i32) -> i32 {
    content_h.max(1).min(cap.max(1))
}

fn picker_alloc_width() -> i32 {
    PICKER_DROPDOWN_WIDTH_PX
}

fn point_in_rect(x: f64, y: f64, rx: f32, ry: f32, rw: f32, rh: f32) -> bool {
    x >= rx as f64 && x <= (rx + rw) as f64 && y >= ry as f64 && y <= (ry + rh) as f64
}

fn overlay_margin_start(button_x: f32, host_x: f32) -> i32 {
    (button_x - host_x).round().max(0.0) as i32
}

/// Horizontal origin so a dropdown of `dropdown_w` is centered on the
/// path button. Same width → same x as the button.
fn picker_align_x(button_x: f32, button_w: f32, dropdown_w: i32) -> i32 {
    overlay_margin_start(button_x + (button_w - dropdown_w as f32) * 0.5, 0.0)
}

/// List top edge is the path button's bottom, not the overlay's y=0
/// (ToolbarView content top). Tucks `PICKER_JOIN_OVERLAP_PX` under the
/// button so the joined edge has no seam.
///
/// These values are **allocation offsets** for `GtkOverlay::get-child-position`.
/// GTK 4's default overlay placer ignores widget margins (`set_margin_top`
/// does not move an overlay child).
fn overlay_margin_top(button_bottom: f32, host_y: f32) -> i32 {
    (button_bottom - host_y - PICKER_JOIN_OVERLAP_PX as f32)
        .round()
        .max(0.0) as i32
}

/// Overlay child allocation: dropdown width, centered on the path button,
/// top edge at the button's bottom (minus join overlap). `None` if the
/// window is not sized.
fn picker_placement(
    window_h: i32,
    button_x: f32,
    button_y: f32,
    button_w: f32,
    button_h: f32,
    content_h: i32,
) -> Option<(i32, i32, i32, i32)> {
    if window_h <= 0 {
        return None;
    }
    let button_bottom = (button_y + button_h).ceil() as i32;
    let width = picker_alloc_width();
    let height = picker_alloc_height(content_h, picker_height_cap(window_h, button_bottom));
    Some((
        picker_align_x(button_x, button_w, width),
        overlay_margin_top(button_y + button_h, 0.0),
        width,
        height,
    ))
}

/// Dismiss only for clicks outside both the path button and the list.
/// Missing bounds do not close (allocation race / HeaderBar handle).
fn click_closes_picker(
    x: f64,
    y: f64,
    button: Option<(f32, f32, f32, f32)>,
    list: Option<(f32, f32, f32, f32)>,
) -> bool {
    match button {
        Some((rx, ry, rw, rh)) if point_in_rect(x, y, rx, ry, rw, rh) => return false,
        None => return false,
        Some(_) => {}
    }
    match list {
        Some((rx, ry, rw, rh)) if point_in_rect(x, y, rx, ry, rw, rh) => false,
        Some(_) => true,
        None => false,
    }
}

fn picker_debug_enabled() -> bool {
    static ENABLED: OnceLock<bool> = OnceLock::new();
    *ENABLED.get_or_init(|| std::env::var_os("GIT_MGR_PICKER_DEBUG").is_some())
}

/// Stderr trace when `GIT_MGR_PICKER_DEBUG` is set. Closed over by layout
/// code; keep the message lazy so the release path allocates nothing.
fn picker_debug(message: impl FnOnce() -> String) {
    if picker_debug_enabled() {
        eprintln!("git-mgr picker: {}", message());
    }
}

/// Store a new overlay allocation. Returns true when the cache changed
/// (caller may `queue_allocate`). Same numbers must not retrigger layout.
fn picker_cache_put(
    cache: &Cell<Option<(i32, i32, i32, i32)>>,
    next: (i32, i32, i32, i32),
) -> bool {
    if cache.get() == Some(next) {
        false
    } else {
        cache.set(Some(next));
        true
    }
}

/// Concrete overlay rect for `get-child-position`. `None` must not fall
/// through to GTK's default placer (origin + natural size covers the window).
fn picker_overlay_rect(cached: Option<(i32, i32, i32, i32)>) -> (i32, i32, i32, i32) {
    cached.unwrap_or((0, 0, 1, 1))
}

fn picker_height_frame(value: f64) -> i32 {
    value.round().max(1.0) as i32
}

/// Escape collapses the open repository list. Other keys are left to GTK.
fn picker_escape_should_close(open: bool, is_escape: bool) -> bool {
    open && is_escape
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickerNav {
    Prev,
    Next,
    First,
    Last,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PickerKeyAction {
    Nav(PickerNav),
    Activate,
}

fn picker_nav_restricting_mod(mods: gtk::gdk::ModifierType) -> bool {
    mods.intersects(
        gtk::gdk::ModifierType::CONTROL_MASK
            | gtk::gdk::ModifierType::ALT_MASK
            | gtk::gdk::ModifierType::SUPER_MASK
            | gtk::gdk::ModifierType::META_MASK,
    )
}

fn picker_key_action(key: gtk::gdk::Key, restricting_mod: bool) -> Option<PickerKeyAction> {
    if restricting_mod {
        return None;
    }
    match key {
        gtk::gdk::Key::Up | gtk::gdk::Key::KP_Up | gtk::gdk::Key::uparrow => {
            Some(PickerKeyAction::Nav(PickerNav::Prev))
        }
        gtk::gdk::Key::Down | gtk::gdk::Key::KP_Down | gtk::gdk::Key::downarrow => {
            Some(PickerKeyAction::Nav(PickerNav::Next))
        }
        gtk::gdk::Key::Home | gtk::gdk::Key::KP_Home => {
            Some(PickerKeyAction::Nav(PickerNav::First))
        }
        gtk::gdk::Key::End | gtk::gdk::Key::KP_End => Some(PickerKeyAction::Nav(PickerNav::Last)),
        gtk::gdk::Key::Return
        | gtk::gdk::Key::KP_Enter
        | gtk::gdk::Key::space
        | gtk::gdk::Key::KP_Space => Some(PickerKeyAction::Activate),
        _ => None,
    }
}

fn picker_typeahead_char(key: gtk::gdk::Key, restricting_mod: bool) -> Option<char> {
    if restricting_mod {
        return None;
    }
    let ch = key.to_unicode()?;
    if ch.is_control() || ch.is_whitespace() {
        return None;
    }
    Some(ch)
}

fn picker_typeahead_should_restart(elapsed_ms: u128, timeout_ms: u128) -> bool {
    elapsed_ms > timeout_ms
}

fn picker_prefix_index(labels: &[&str], start: usize, needle: &str, wrap: bool) -> Option<usize> {
    if labels.is_empty() || needle.is_empty() {
        return None;
    }
    let needle = needle.to_lowercase();
    let len = labels.len();
    let end = if wrap { len } else { len.saturating_sub(start) };
    for offset in 0..end {
        let index = if wrap {
            (start + offset) % len
        } else {
            start + offset
        };
        if labels[index].to_lowercase().starts_with(&needle) {
            return Some(index);
        }
    }
    None
}

fn picker_typeahead_step(
    labels: &[&str],
    current: Option<usize>,
    buffer: &mut String,
    ch: char,
    restart: bool,
) -> Option<usize> {
    if restart {
        buffer.clear();
    }
    let cycle = buffer.len() == 1 && buffer.eq_ignore_ascii_case(&ch.to_string());
    if cycle {
        let start = current.map(|i| i.saturating_add(1)).unwrap_or(0);
        return picker_prefix_index(labels, start, buffer, true);
    }
    buffer.push(ch);
    picker_prefix_index(labels, 0, buffer, false)
}

fn picker_nav_label(widget: &gtk::Widget) -> String {
    if let Some(row) = widget.downcast_ref::<adw::PreferencesRow>() {
        return row.title().to_string();
    }
    widget
        .downcast_ref::<gtk::Button>()
        .and_then(gtk::Button::label)
        .unwrap_or_default()
        .to_string()
}

fn picker_run_typeahead(reload: &HistoryReload, ch: char) {
    let now = Instant::now();
    let restart = reload.picker_typeahead_at.get().is_none_or(|at| {
        picker_typeahead_should_restart(now.duration_since(at).as_millis(), PICKER_TYPEAHEAD_MS)
    });
    reload.picker_typeahead_at.set(Some(now));
    let targets = collect_picker_nav_targets(reload);
    let labels: Vec<String> = targets.iter().map(picker_nav_label).collect();
    let label_refs: Vec<&str> = labels.iter().map(String::as_str).collect();
    let index = {
        let mut buffer = reload.picker_typeahead.borrow_mut();
        picker_typeahead_step(
            &label_refs,
            reload.picker_nav_cursor.get(),
            &mut buffer,
            ch,
            restart,
        )
    };
    if let Some(index) = index {
        picker_debug(|| format!("typeahead → {index}"));
        picker_apply_cursor(reload, index);
    }
}

fn picker_nav_index(len: usize, current: Option<usize>, step: PickerNav) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let last = len - 1;
    Some(match step {
        PickerNav::First => 0,
        PickerNav::Last => last,
        PickerNav::Next => current.map(|i| i.saturating_add(1).min(last)).unwrap_or(0),
        PickerNav::Prev => current.map(|i| i.saturating_sub(1)).unwrap_or(0),
    })
}

fn toggle_repository_list(reload: &HistoryReload) {
    reload
        .path_button
        .set_active(!reload.path_button.is_active());
}

fn collect_nested_action_rows(widget: &gtk::Widget, out: &mut Vec<gtk::Widget>) {
    let mut child = widget.first_child();
    while let Some(node) = child {
        if node.is_visible() {
            if node.is::<adw::ActionRow>() {
                out.push(node.clone());
            } else {
                collect_nested_action_rows(&node, out);
            }
        }
        child = node.next_sibling();
    }
}

fn append_picker_list_nav_targets(list: &gtk::ListBox, out: &mut Vec<gtk::Widget>) {
    if !list.is_visible() {
        return;
    }
    let mut index = 0;
    while let Some(row) = list.row_at_index(index) {
        if row.is_visible() {
            out.push(row.clone().upcast());
            if row
                .downcast_ref::<adw::ExpanderRow>()
                .is_some_and(adw::ExpanderRow::is_expanded)
            {
                collect_nested_action_rows(row.upcast_ref(), out);
            }
        }
        index += 1;
    }
}

fn collect_picker_nav_targets(reload: &HistoryReload) -> Vec<gtk::Widget> {
    let mut out = Vec::new();
    for section in library::picker_nav_sections(
        reload.library_list.is_visible(),
        reload.library_github.is_visible(),
        reload.library_folders.is_visible(),
        reload.library_choose.is_visible(),
    ) {
        match section {
            library::PickerNavSection::Repositories => {
                append_picker_list_nav_targets(&reload.library_list, &mut out);
            }
            library::PickerNavSection::GitHub => {
                append_picker_list_nav_targets(&reload.library_github, &mut out);
                append_picker_list_nav_targets(&reload.library_github_items, &mut out);
            }
            library::PickerNavSection::Folders => {
                append_picker_list_nav_targets(&reload.library_folders, &mut out);
            }
            library::PickerNavSection::ChangeFolder => {
                out.push(reload.library_choose.clone().upcast());
            }
        }
    }
    out
}

fn picker_reset_scroll(reload: &HistoryReload) {
    reload.picker_scroll.vadjustment().set_value(0.0);
}

fn ensure_picker_nav_visible(reload: &HistoryReload, widget: &gtk::Widget) {
    if picker_anim_playing(reload) {
        return;
    }
    let Some(bounds) = widget.compute_bounds(&reload.picker_scroll) else {
        return;
    };
    let adj = reload.picker_scroll.vadjustment();
    let y = f64::from(bounds.y());
    let height = f64::from(bounds.height());
    let value = adj.value();
    let page = adj.page_size();
    if page < 32.0 {
        return;
    }
    if y < 0.0 {
        adj.set_value(value + y);
    } else if y + height > page {
        adj.set_value(value + (y + height - page));
    }
}

fn picker_clear_cursor(reload: &HistoryReload) {
    for widget in collect_picker_nav_targets(reload) {
        widget.remove_css_class("picker-nav-current");
    }
    reload.library_list.unselect_all();
    reload.library_folders.unselect_all();
    reload.picker_nav_cursor.set(None);
    reload.picker_typeahead.borrow_mut().clear();
    reload.picker_typeahead_at.set(None);
}

fn picker_apply_cursor(reload: &HistoryReload, index: usize) {
    let targets = collect_picker_nav_targets(reload);
    if targets.is_empty() {
        picker_clear_cursor(reload);
        return;
    }
    let index = index.min(targets.len() - 1);
    reload.picker_nav_cursor.set(Some(index));
    reload.library_list.unselect_all();
    reload.library_folders.unselect_all();
    for (i, widget) in targets.iter().enumerate() {
        if i == index {
            widget.add_css_class("picker-nav-current");
        } else {
            widget.remove_css_class("picker-nav-current");
        }
    }
    let target = &targets[index];
    if picker_anim_playing(reload) {
        return;
    }
    let _ = target.grab_focus();
    ensure_picker_nav_visible(reload, target);
}

fn picker_sync_cursor(reload: &HistoryReload) {
    let len = collect_picker_nav_targets(reload).len();
    if len == 0 {
        picker_clear_cursor(reload);
        return;
    }
    let index = reload.picker_nav_cursor.get().unwrap_or(0).min(len - 1);
    picker_apply_cursor(reload, index);
}

fn picker_move_focus(reload: &HistoryReload, step: PickerNav) {
    let len = collect_picker_nav_targets(reload).len();
    let Some(index) = picker_nav_index(len, reload.picker_nav_cursor.get(), step) else {
        return;
    };
    picker_apply_cursor(reload, index);
}

fn picker_activate_cursor(reload: &HistoryReload) {
    if reload.picker_nav_cursor.get().is_none() {
        picker_sync_cursor(reload);
    }
    let targets = collect_picker_nav_targets(reload);
    let Some(index) = reload.picker_nav_cursor.get() else {
        return;
    };
    let Some(target) = targets.get(index) else {
        return;
    };
    if target.downcast_ref::<gtk::Button>().is_some() {
        reload.library_choose.emit_clicked();
        return;
    }
    if let Some(expander) = target.downcast_ref::<adw::ExpanderRow>() {
        expander.set_expanded(!expander.is_expanded());
        picker_apply_cursor(reload, index);
        return;
    }
    let _ = target.activate();
}

fn sync_picker_a11y(reload: &HistoryReload, open: bool) {
    reload
        .path_button
        .update_state(&[gtk::accessible::State::Expanded(Some(open))]);
}

fn focus_picker_contents(reload: &HistoryReload) {
    picker_debug(|| "focus: sync keyboard cursor".to_string());
    picker_sync_cursor(reload);
}

fn picker_anim_playing(reload: &HistoryReload) -> bool {
    reload
        .picker_anim
        .borrow()
        .as_ref()
        .is_some_and(|anim| anim.state() == adw::AnimationState::Playing)
}

fn stop_picker_animation(reload: &HistoryReload) {
    if let Some(anim) = reload.picker_anim.borrow_mut().take() {
        anim.pause();
    }
    reload
        .picker_anim_gen
        .set(reload.picker_anim_gen.get().saturating_add(1));
}

fn compute_picker_placement(reload: &HistoryReload) -> Option<(i32, i32, i32, i32)> {
    let window = reload
        .path_button
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())?;
    let window_h = window.height();
    let button_bounds = reload.path_button.compute_bounds(&reload.picker_host)?;
    let content_h = reload
        .picker_scroll
        .child()
        .map(|child| {
            child
                .measure(gtk::Orientation::Vertical, picker_alloc_width())
                .1
        })
        .unwrap_or(1);
    picker_placement(
        window_h,
        button_bounds.x(),
        button_bounds.y(),
        button_bounds.width(),
        button_bounds.height(),
        content_h,
    )
}

fn apply_picker_scroll(reload: &HistoryReload, width: i32, target_h: i32) {
    reload.picker_scroll.set_min_content_width(width);
    reload.picker_scroll.set_max_content_width(width);
    reload.picker_scroll.set_min_content_height(-1);
    reload.picker_scroll.set_max_content_height(target_h);
    reload.picker_scroll.set_size_request(width, target_h);
}

fn apply_picker_frame(reload: &HistoryReload, x: i32, y: i32, width: i32, height: i32) {
    let height = height.max(1);
    let target_h = reload.picker_target_h.get().max(1);
    reload.picker_panel.set_size_request(width, height);
    if height < target_h {
        reload
            .picker_scroll
            .set_vscrollbar_policy(gtk::PolicyType::Never);
    } else {
        reload
            .picker_scroll
            .set_vscrollbar_policy(gtk::PolicyType::Automatic);
    }
    if picker_cache_put(&reload.picker_alloc, (x, y, width, height)) {
        reload.picker_host.queue_allocate();
    }
}

fn play_picker_height(reload: &HistoryReload, from: i32, to: i32) {
    stop_picker_animation(reload);
    let from = picker_height_frame(f64::from(from));
    let to = picker_height_frame(f64::from(to));
    if from == to {
        if let Some((x, y, w, _)) = reload.picker_alloc.get() {
            apply_picker_frame(reload, x, y, w, to);
        }
        if !reload.picker_open.get() {
            reload.picker_panel.set_visible(false);
            reload.picker_alloc.set(None);
        } else {
            picker_reset_scroll(reload);
            picker_sync_cursor(reload);
        }
        return;
    }
    let gen = reload.picker_anim_gen.get();
    let target = adw::CallbackAnimationTarget::new(clone!(
        #[strong]
        reload,
        move |value| {
            let Some((x, y, w, _)) = reload.picker_alloc.get() else {
                return;
            };
            apply_picker_frame(&reload, x, y, w, picker_height_frame(value));
        }
    ));
    let anim = adw::TimedAnimation::new(
        &reload.picker_panel,
        f64::from(from),
        f64::from(to),
        PICKER_ANIM_MS,
        target,
    );
    anim.set_easing(adw::Easing::EaseOutCubic);
    anim.connect_done(clone!(
        #[strong]
        reload,
        move |_| {
            if reload.picker_anim_gen.get() != gen {
                return;
            }
            reload.picker_anim.borrow_mut().take();
            if !reload.picker_open.get() {
                reload.picker_panel.set_visible(false);
                reload.picker_alloc.set(None);
                return;
            }
            if reload.picker_nav_cursor.get().unwrap_or(0) == 0 {
                picker_reset_scroll(&reload);
            }
            picker_sync_cursor(&reload);
        }
    ));
    *reload.picker_anim.borrow_mut() = Some(anim.clone());
    anim.play();
}

fn open_picker_dropdown(reload: &HistoryReload) -> bool {
    stop_picker_animation(reload);
    let Some((x, y, width, target_h)) = compute_picker_placement(reload) else {
        picker_debug(|| "open: placement None".to_string());
        return false;
    };
    reload.picker_target_h.set(target_h);
    apply_picker_scroll(reload, width, target_h);
    let from = if reload.picker_panel.is_visible() {
        reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1)
    } else {
        1
    };
    apply_picker_frame(reload, x, y, width, from);
    reload.picker_panel.set_visible(true);
    picker_reset_scroll(reload);
    picker_debug(|| format!("open: animate {from} → {target_h} width={width}"));
    play_picker_height(reload, from, target_h);
    true
}

fn close_picker_dropdown(reload: &HistoryReload) {
    let from = reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1);
    if !reload.picker_panel.is_visible() {
        reload.picker_alloc.set(None);
        return;
    }
    picker_debug(|| format!("close: animate {from} → 1"));
    play_picker_height(reload, from, 1);
}

/// Overlay dropdown: width matches the path button; height hugs the list
/// up to 90% of the window and the remaining space under the path button.
/// Uses `gtk::Window::height()` only (not Gdk surface height / CSD shadows).
/// Writes the allocation cache; `get-child-position` only reads it.
fn size_picker_dropdown(reload: &HistoryReload) -> bool {
    let Some((x, y, width, target_h)) = compute_picker_placement(reload) else {
        picker_debug(|| "size: placement None".to_string());
        return false;
    };
    reload.picker_target_h.set(target_h);
    apply_picker_scroll(reload, width, target_h);
    let height = if picker_anim_playing(reload) {
        reload.picker_alloc.get().map(|alloc| alloc.3).unwrap_or(1)
    } else {
        target_h
    };
    apply_picker_frame(reload, x, y, width, height);
    picker_debug(|| format!("size: x={x} y={y} {width}x{height} target={target_h}"));
    true
}

/// Header path button: open worktree, else grant, else a prompt.
fn update_path_button(reload: &HistoryReload) {
    sync_path_button_hint(reload);
    if let Some(worktree) = reload.opened_repo.borrow().as_ref() {
        reload
            .path_label
            .set_label(&recents::display_path(worktree));
        reload.path_label.remove_css_class("dim-label");
        let tip = worktree.display().to_string();
        reload.path_label.set_tooltip_text(Some(&tip));
        reload.path_button.set_tooltip_text(Some(&tip));
        return;
    }
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        reload.path_label.set_label(&recents::display_path(&grant));
        reload.path_label.remove_css_class("dim-label");
        let tip = grant.display().to_string();
        reload.path_label.set_tooltip_text(Some(&tip));
        reload.path_button.set_tooltip_text(Some(&tip));
        return;
    }
    reload.path_label.set_label("Select a repository");
    reload.path_label.add_css_class("dim-label");
    reload
        .path_label
        .set_tooltip_text(Some("Select a repository"));
    reload
        .path_button
        .set_tooltip_text(Some("Select a repository"));
}

/// Pulse only on the empty canvas of an active window, with the list closed.
#[must_use]
fn path_button_shows_empty_hint(repo_open: bool, picker_open: bool, window_active: bool) -> bool {
    !repo_open && !picker_open && window_active
}

fn path_button_window_is_active(widget: &impl IsA<gtk::Widget>) -> bool {
    widget
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
        .is_some_and(|window| window.is_active())
}

/// TimedAnimation.play() before map is a no-op that still reports Playing.
#[must_use]
fn path_hint_plays_when(mapped: bool, show: bool) -> bool {
    mapped && show
}

fn play_path_hint_pulse(reload: &HistoryReload) {
    reload.path_hint.set_opacity(PATH_HINT_OPACITY_DIM);
    reload.path_hint_anim.pause();
    reload.path_hint_anim.play();
}

fn sync_path_button_hint(reload: &HistoryReload) {
    let show = path_button_shows_empty_hint(
        reload.opened_repo.borrow().is_some(),
        reload.picker_open.get(),
        path_button_window_is_active(&reload.path_button),
    );
    reload.path_hint.set_visible(show);
    if path_hint_plays_when(reload.path_hint.is_mapped(), show) {
        play_path_hint_pulse(reload);
    } else if !show {
        reload.path_hint_anim.pause();
        reload.path_hint.set_opacity(0.0);
    }
}

fn refresh_recent_ui(reload: &HistoryReload) {
    fill_recent_menu(&reload.recent_menu, reload.settings.as_ref());
    fill_library(reload);
}

fn fill_recent_menu(menu: &gio::Menu, settings: Option<&gio::Settings>) {
    menu.remove_all();
    for path in recents::load(settings) {
        let label = recents::display_path(Path::new(&path)).replace('_', "__");
        let item = gio::MenuItem::new(Some(&label), None);
        item.set_action_and_target_value(
            Some("win.open-repository-path"),
            Some(&path.to_variant()),
        );
        menu.append_item(&item);
    }
}

fn fill_account_menu(menu: &gio::Menu, settings: Option<&gio::Settings>) {
    menu.remove_all();
    match github::account_chrome(&settings::load_github_login(settings)) {
        github::AccountChrome::SignedOut => {
            menu.append(
                Some(&format!("_{}", github::AccountChrome::SIGN_IN_LABEL)),
                Some("win.github-sign-in"),
            );
        }
        github::AccountChrome::SignedIn { login } => {
            let label = github::AccountChrome::signed_in_label(&login).replace('_', "__");
            menu.append_item(&gio::MenuItem::new(Some(&label), None));
            menu.append(
                Some(&format!("_{}", github::AccountChrome::SIGN_OUT_LABEL)),
                Some("win.github-sign-out"),
            );
        }
    }
}

struct GithubSignInSession {
    cancelled: bool,
    finished: bool,
    poll_id: Option<glib::SourceId>,
    interval: u64,
    device_code: String,
    client_id: String,
    deadline: Instant,
    dialog: adw::AlertDialog,
}

fn overlay_window(overlay: &adw::ToastOverlay) -> Option<gtk::Window> {
    overlay
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok())
}

fn github_poll_delay(seconds: u64) -> Duration {
    Duration::from_secs(seconds.max(1))
}

fn prompt_github_client_id(reload: &HistoryReload) {
    let row = adw::EntryRow::builder()
        .title("Client ID")
        .text(github::compile_time_client_id())
        .build();
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&row);
    let dialog = adw::AlertDialog::builder()
        .heading("GitHub App client ID")
        .body("This is the public Client ID from a GitHub App with Device Flow enabled (Iv1.…). It is not a secret. You can also set it in Preferences.")
        .extra_child(&fields)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("save", "Continue");
    dialog.set_response_appearance("save", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("save"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled("save", !row.text().trim().is_empty());
    row.connect_changed(clone!(
        #[strong]
        dialog,
        move |row| {
            dialog.set_response_enabled("save", !row.text().trim().is_empty());
        }
    ));
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            row,
            move |_, response| {
                if response != "save" {
                    return;
                }
                match settings::store_github_client_id(
                    reload.settings.as_ref(),
                    row.text().as_str(),
                ) {
                    Ok(()) => start_github_sign_in(&reload),
                    Err(err) => {
                        reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
                    }
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn start_github_sign_in(reload: &HistoryReload) {
    if reload.github_sign_in_busy.get() {
        return;
    }
    let client_id = github::effective_client_id(reload.settings.as_ref());
    if client_id.is_empty() {
        prompt_github_client_id(reload);
        return;
    }
    reload.github_sign_in_busy.set(true);
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id.clone());
    let device = match client.request_device_code(&transport) {
        Ok(device) => device,
        Err(err) => {
            reload.github_sign_in_busy.set(false);
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            return;
        }
    };

    let code = gtk::Label::builder()
        .label(&device.user_code)
        .selectable(true)
        .css_classes(["monospace", "title-1"])
        .halign(gtk::Align::Center)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Sign in with GitHub")
        .body("Enter this code on GitHub.")
        .extra_child(&code)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("open", "Open GitHub");
    dialog.set_response_appearance("open", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("open"));
    dialog.set_close_response("cancel");

    let session = Rc::new(RefCell::new(GithubSignInSession {
        cancelled: false,
        finished: false,
        poll_id: None,
        interval: device.interval.max(1),
        device_code: device.device_code.clone(),
        client_id,
        deadline: Instant::now() + github_poll_delay(device.expires_in),
        dialog: dialog.clone(),
    }));
    let verification_uri = device.verification_uri.clone();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            session,
            move |dialog, response| {
                if response == "open" {
                    open_github_verification(&reload, &verification_uri);
                    let dialog = dialog.clone();
                    let overlay = reload.overlay.clone();
                    glib::idle_add_local_once(move || {
                        dialog.present(Some(&overlay));
                    });
                    return;
                }
                // Poll success/error calls dialog.close(), which emits this
                // cancel response. Do not borrow the session if finish() still
                // holds it, and do not treat that close as a user cancel.
                if !github_sign_in_should_treat_close_as_cancel(
                    session.try_borrow().map(|s| s.finished).unwrap_or(true),
                ) {
                    return;
                }
                cancel_github_sign_in(&session, &reload);
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
    schedule_github_poll(session, reload.clone(), github_poll_delay(device.interval));
}

fn open_github_verification(reload: &HistoryReload, uri: &str) {
    match github::verification_uri_to_open(uri) {
        Ok(ok_uri) => {
            let parent = overlay_window(&reload.overlay);
            gtk::UriLauncher::new(ok_uri).launch(
                parent.as_ref(),
                gio::Cancellable::NONE,
                clone!(
                    #[strong]
                    reload,
                    move |result| {
                        if let Err(err) = result {
                            reload.overlay.add_toast(adw::Toast::new(&format!(
                                "Could not open GitHub: {err}"
                            )));
                        }
                    }
                ),
            );
        }
        Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
    }
}

/// `dialog.close()` from a poll finish emits the cancel response while the
/// finish function may still be on the stack. Nested `borrow_mut` panics.
fn github_sign_in_should_treat_close_as_cancel(finished: bool) -> bool {
    !finished
}

fn cancel_github_sign_in(session: &Rc<RefCell<GithubSignInSession>>, reload: &HistoryReload) {
    let Ok(mut state) = session.try_borrow_mut() else {
        return;
    };
    if state.finished {
        return;
    }
    state.cancelled = true;
    if let Some(id) = state.poll_id.take() {
        id.remove();
    }
    reload.github_sign_in_busy.set(false);
}

fn schedule_github_poll(
    session: Rc<RefCell<GithubSignInSession>>,
    reload: HistoryReload,
    wait: Duration,
) {
    {
        let state = session.borrow();
        if state.cancelled || state.finished {
            return;
        }
    }
    let session_tick = Rc::clone(&session);
    let reload_tick = reload.clone();
    let id = glib::timeout_add_local_once(wait, move || {
        github_poll_tick(&session_tick, &reload_tick);
    });
    let mut state = session.borrow_mut();
    if state.cancelled || state.finished {
        id.remove();
        return;
    }
    state.poll_id = Some(id);
}

fn github_poll_tick(session: &Rc<RefCell<GithubSignInSession>>, reload: &HistoryReload) {
    let (cancelled, finished, interval, device_code, client_id, deadline) = {
        let mut state = session.borrow_mut();
        state.poll_id = None;
        (
            state.cancelled,
            state.finished,
            state.interval,
            state.device_code.clone(),
            state.client_id.clone(),
            state.deadline,
        )
    };
    if cancelled || finished {
        return;
    }
    if Instant::now() >= deadline {
        finish_github_sign_in_error(session, reload, "GitHub sign-in expired");
        return;
    }
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(client_id);
    match client.exchange_device_code(&transport, &device_code) {
        Ok(github::PollStatus::Pending) => {
            schedule_github_poll(
                Rc::clone(session),
                reload.clone(),
                github_poll_delay(interval),
            );
        }
        Ok(github::PollStatus::SlowDown { extra_seconds }) => {
            let next = interval.saturating_add(extra_seconds).max(1);
            session.borrow_mut().interval = next;
            schedule_github_poll(Rc::clone(session), reload.clone(), github_poll_delay(next));
        }
        Ok(github::PollStatus::Success(tokens)) => {
            if session.borrow().cancelled || session.borrow().finished {
                return;
            }
            finish_github_sign_in_success(session, reload, tokens);
        }
        Ok(github::PollStatus::Denied) => {
            finish_github_sign_in_error(session, reload, "GitHub sign-in was denied");
        }
        Ok(github::PollStatus::Expired) => {
            finish_github_sign_in_error(session, reload, "GitHub sign-in expired");
        }
        Ok(github::PollStatus::DeviceFlowDisabled) => {
            finish_github_sign_in_error(session, reload, "GitHub device flow is disabled");
        }
        Ok(github::PollStatus::IncorrectDeviceCode) => {
            finish_github_sign_in_error(session, reload, "GitHub device code is incorrect");
        }
        Err(err) => finish_github_sign_in_error(session, reload, &err.to_string()),
    }
}

fn finish_github_sign_in_error(
    session: &Rc<RefCell<GithubSignInSession>>,
    reload: &HistoryReload,
    message: &str,
) {
    let Some(dialog) = take_github_sign_in_dialog(session) else {
        return;
    };
    reload.github_sign_in_busy.set(false);
    dialog.close();
    reload.overlay.add_toast(adw::Toast::new(message));
}

fn take_github_sign_in_dialog(
    session: &Rc<RefCell<GithubSignInSession>>,
) -> Option<adw::AlertDialog> {
    let mut state = session.borrow_mut();
    let mut finished = state.finished;
    let mut cancelled = state.cancelled;
    if !github_sign_in_mark_done(&mut finished, &mut cancelled) {
        return None;
    }
    state.finished = finished;
    state.cancelled = cancelled;
    if let Some(id) = state.poll_id.take() {
        id.remove();
    }
    Some(state.dialog.clone())
}

/// Mark the session finished. Caller must drop the RefCell borrow before
/// `dialog.close()` (Adw emits `response` on close).
fn github_sign_in_mark_done(finished: &mut bool, cancelled: &mut bool) -> bool {
    if *finished {
        return false;
    }
    *finished = true;
    *cancelled = true;
    true
}

fn finish_github_sign_in_success(
    session: &Rc<RefCell<GithubSignInSession>>,
    reload: &HistoryReload,
    tokens: github::TokenSet,
) {
    let Some(dialog) = take_github_sign_in_dialog(session) else {
        return;
    };
    reload.github_sign_in_busy.set(false);
    dialog.close();

    let mut store = github::LibsecretTokenStore::new();
    if let Err(err) = store.save(&tokens) {
        reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
        return;
    }
    let transport = github::Soup3Transport::new();
    let client = github::GitHubClient::new(github::effective_client_id(reload.settings.as_ref()));
    match client.get_user(&transport, &tokens.access_token) {
        Ok(user) => match settings::store_github_login(reload.settings.as_ref(), &user.login) {
            Ok(()) => {
                fill_account_menu(&reload.account_menu, reload.settings.as_ref());
                if reload.sidebar_mode.get() == git::SidebarMode::GitHub {
                    sync_github_home(reload);
                }
                reload.overlay.add_toast(adw::Toast::new(&format!(
                    "Signed in as {}. Refresh repositories to list them. Private repos need the App installed with All repositories.",
                    user.login
                )));
            }
            Err(err) => {
                let _ = store.delete();
                reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            }
        },
        Err(err) => {
            let _ = store.delete();
            reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
        }
    }
}

fn do_github_sign_out(reload: &HistoryReload) {
    let login = settings::load_github_login(reload.settings.as_ref());
    let mut store = github::LibsecretTokenStore::new();
    match github::sign_out_session(&mut store, reload.settings.as_ref()) {
        Ok(()) => {
            fill_account_menu(&reload.account_menu, reload.settings.as_ref());
            if reload.sidebar_mode.get() == git::SidebarMode::GitHub {
                sync_github_home(reload);
            }
            if !login.is_empty() {
                reload.overlay.add_toast(adw::Toast::new("Signed out"));
            }
        }
        Err(err) => {
            fill_account_menu(&reload.account_menu, reload.settings.as_ref());
            if reload.sidebar_mode.get() == git::SidebarMode::GitHub {
                sync_github_home(reload);
            }
            if !login.is_empty() {
                reload.overlay.add_toast(adw::Toast::new(&err.to_string()));
            }
        }
    }
}

struct PickerSort {
    rank: Option<usize>,
    mtime: SystemTime,
    path: PathBuf,
    row: gtk::ListBoxRow,
}

fn cmp_picker_sort(left: &PickerSort, right: &PickerSort) -> Ordering {
    match (left.rank, right.rank) {
        (Some(left_rank), Some(right_rank)) => left_rank
            .cmp(&right_rank)
            .then_with(|| right.mtime.cmp(&left.mtime))
            .then_with(|| left.path.cmp(&right.path)),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => right
            .mtime
            .cmp(&left.mtime)
            .then_with(|| left.path.cmp(&right.path)),
    }
}

fn fill_library(reload: &HistoryReload) {
    while let Some(row) = reload.library_list.row_at_index(0) {
        reload.library_list.remove(&row);
    }
    while let Some(row) = reload.library_github.row_at_index(0) {
        reload.library_github.remove(&row);
    }
    while let Some(row) = reload.library_github_items.row_at_index(0) {
        reload.library_github_items.remove(&row);
    }
    while let Some(row) = reload.library_folders.row_at_index(0) {
        reload.library_folders.remove(&row);
    }
    reload.library_hints.borrow_mut().clear();
    reload.library_session_dots.borrow_mut().clear();
    reload.library_github_marks.borrow_mut().clear();
    reload.github_picker_loaded.set(false);
    reload.library_monitors.borrow_mut().clear();
    if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
        id.remove();
    }
    let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
        reload.library_choose.set_visible(true);
        reload.library_empty.set_visible(false);
        reload.library_list.set_visible(false);
        reload.library_github.set_visible(false);
        reload.library_github_items.set_visible(false);
        reload.library_github_heading.set_visible(false);
        reload.library_folders.set_visible(false);
        reload.library_folders_heading.set_visible(false);
        if reload.picker_open.get() {
            size_picker_dropdown(reload);
            picker_sync_cursor(reload);
        }
        return;
    };
    reload.library_choose.set_visible(true);
    let opened = recents::load(reload.settings.as_ref());
    let listed = library::list_worktrees_ordered(&grant, 1, &opened);
    if listed.truncated {
        reload
            .overlay
            .add_toast(adw::Toast::new("Project list was truncated."));
    }
    let signed_in = !settings::load_github_login(reload.settings.as_ref())
        .trim()
        .is_empty();
    let mut pending: Vec<PickerSort> = listed
        .paths
        .iter()
        .map(|path| PickerSort {
            rank: library::opened_rank(&opened, path),
            mtime: library::worktree_mtime(path),
            path: path.clone(),
            row: library_worktree_row(path, &grant, reload).upcast(),
        })
        .collect();
    pending.sort_by(cmp_picker_sort);
    let rows = pending.len() as u32;
    for item in pending {
        reload.library_list.append(&item.row);
    }
    reload.library_list.set_visible(rows > 0);
    reload.library_empty.set_visible(rows == 0);

    let folders = library::list_plain_dirs_under(&grant);
    if folders.truncated {
        reload
            .overlay
            .add_toast(adw::Toast::new("Project list was truncated."));
    }
    let mut folder_pending: Vec<PickerSort> = Vec::new();
    for dir in folders.paths {
        let nested = library::list_worktrees_ordered(&dir, 1, &opened);
        if nested.truncated {
            reload
                .overlay
                .add_toast(adw::Toast::new("Project list was truncated."));
        }
        let row = if nested.paths.is_empty() {
            library_folder_row(&dir, &grant, reload).upcast()
        } else {
            let expander = adw::ExpanderRow::builder()
                .title(recents::basename_label(&dir))
                .subtitle(recents::display_path(&dir))
                .title_lines(1)
                .subtitle_lines(1)
                .build();
            expander.add_prefix(&gtk::Image::from_icon_name("folder-symbolic"));
            expander.add_suffix(&init_git_button(&grant, &dir, reload));
            for path in &nested.paths {
                expander.add_row(&library_worktree_row(path, &grant, reload));
            }
            expander.connect_notify_local(
                Some("expanded"),
                clone!(
                    #[strong]
                    reload,
                    move |_, _| {
                        schedule_library_hints(&reload);
                        start_library_watches(&reload);
                    }
                ),
            );
            expander.upcast()
        };
        folder_pending.push(PickerSort {
            rank: nested
                .paths
                .iter()
                .filter_map(|path| library::opened_rank(&opened, path))
                .min(),
            mtime: nested
                .paths
                .iter()
                .map(|path| library::worktree_mtime(path))
                .max()
                .unwrap_or_else(|| library::dir_mtime(&dir)),
            path: dir,
            row,
        });
    }
    folder_pending.sort_by(cmp_picker_sort);
    let folder_rows = folder_pending.len() as u32;
    for item in folder_pending {
        reload.library_folders.append(&item.row);
    }
    let show_folders = folder_rows > 0;
    reload.library_folders.set_visible(show_folders);
    reload.library_folders_heading.set_visible(show_folders);
    fill_library_github(reload, signed_in);
    schedule_library_hints(reload);
    start_library_watches(reload);
    if reload.picker_open.get() {
        size_picker_dropdown(reload);
        picker_sync_cursor(reload);
    }
}

fn library_folder_row(path: &Path, grant: &Path, reload: &HistoryReload) -> adw::ActionRow {
    let row = adw::ActionRow::builder()
        .title(recents::basename_label(path))
        .subtitle(recents::display_path(path))
        .title_lines(1)
        .subtitle_lines(1)
        .activatable(true)
        .build();
    let folder = gtk::Image::from_icon_name("folder-symbolic");
    folder.set_valign(gtk::Align::Center);
    row.add_prefix(&folder);
    let button = init_git_button(grant, path, reload);
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    row
}

fn init_git_button(grant: &Path, path: &Path, reload: &HistoryReload) -> gtk::Button {
    let button = gtk::Button::builder()
        .label("Initiate Git")
        .valign(gtk::Align::Center)
        .css_classes(["flat"])
        .build();
    let grant = grant.to_path_buf();
    let path = path.to_path_buf();
    button.connect_clicked(clone!(
        #[strong]
        reload,
        move |_| confirm_init_git(&reload, grant.clone(), path.clone())
    ));
    button
}

fn confirm_init_git(reload: &HistoryReload, grant: PathBuf, path: PathBuf) {
    let (stored_name, stored_email) = settings::load_git_identity(reload.settings.as_ref());
    let (git_name, git_email) = git::default_git_identity();
    let name = if stored_name.is_empty() {
        git_name
    } else {
        stored_name
    };
    let email = if stored_email.is_empty() {
        git_email
    } else {
        stored_email
    };
    let name_row = adw::EntryRow::builder().title("Name").build();
    name_row.set_text(&name);
    let email_row = adw::EntryRow::builder().title("Email").build();
    email_row.set_text(&email);
    email_row.set_input_purpose(gtk::InputPurpose::Email);
    let fields = gtk::ListBox::builder()
        .selection_mode(gtk::SelectionMode::None)
        .css_classes(["boxed-list"])
        .build();
    fields.append(&name_row);
    fields.append(&email_row);
    let dialog = adw::AlertDialog::builder()
        .heading("Initiate Git")
        .body("Name and Email are required. They become Git user.name and user.email in this folder and are remembered for next time.")
        .build();
    dialog.set_extra_child(Some(&fields));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("init", "Initiate Git");
    dialog.set_response_appearance("init", adw::ResponseAppearance::Suggested);
    dialog.set_default_response(Some("init"));
    dialog.set_close_response("cancel");
    dialog.set_response_enabled(
        "init",
        git::git_identity_ready(&name_row.text(), &email_row.text()),
    );
    name_row.connect_changed(clone!(
        #[strong]
        dialog,
        #[strong]
        email_row,
        move |name_row| {
            dialog.set_response_enabled(
                "init",
                git::git_identity_ready(&name_row.text(), &email_row.text()),
            );
        }
    ));
    email_row.connect_changed(clone!(
        #[strong]
        dialog,
        #[strong]
        name_row,
        move |email_row| {
            dialog.set_response_enabled(
                "init",
                git::git_identity_ready(&name_row.text(), &email_row.text()),
            );
        }
    ));
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            #[strong]
            name_row,
            #[strong]
            email_row,
            move |_, response| {
                if response != "init" {
                    return;
                }
                let name = name_row.text().to_string();
                let email = email_row.text().to_string();
                match library::init_from_library(&grant, &path, &name, &email) {
                    Ok(opened) => {
                        settings::store_git_identity(reload.settings.as_ref(), &name, &email);
                        fill_library(&reload);
                        load_history(&opened, &reload);
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not initiate Git: {err}"))),
                }
            }
        ),
    );
    dialog.present(Some(&reload.overlay));
}

fn library_github_ref(path: &Path) -> Option<github::GithubRepoRef> {
    let remotes = git::list_remotes(path).ok()?;
    github::github_repo_from_remotes(
        remotes
            .iter()
            .map(|remote| (remote.name.as_str(), remote.url.as_str())),
        Some("origin"),
    )
}

fn fill_library_github(reload: &HistoryReload, signed_in: bool) {
    while let Some(row) = reload.library_github.row_at_index(0) {
        reload.library_github.remove(&row);
    }
    if !signed_in {
        reload.library_github.set_visible(false);
        reload.library_github_items.set_visible(false);
        reload.library_github_heading.set_visible(false);
        return;
    }
    reload.library_github_items.set_visible(false);
    let cached = reload.github_repos.borrow().len();
    let subtitle = if cached == 0 {
        "Expand to list repositories on GitHub.".to_string()
    } else {
        format!(
            "Expand to list {cached} GitHub repositor{}.",
            if cached == 1 { "y" } else { "ies" }
        )
    };
    let expander = adw::ExpanderRow::builder()
        .title("GitHub")
        .subtitle(subtitle)
        .expanded(!github::github_picker_group_starts_collapsed())
        .build();
    expander.add_prefix(&gtk::Image::from_icon_name("web-browser-symbolic"));
    expander.connect_notify_local(
        Some("expanded"),
        clone!(
            #[strong]
            reload,
            move |expander, _| {
                if !expander.is_expanded() {
                    reload.library_github_items.set_visible(false);
                    return;
                }
                load_github_picker_group(&reload, expander);
            }
        ),
    );
    reload.library_github.append(&expander);
    reload.library_github.set_visible(true);
    reload.library_github_heading.set_visible(false);
}

fn load_github_picker_group(reload: &HistoryReload, expander: &adw::ExpanderRow) {
    if reload.github_picker_loaded.get() {
        reload.library_github_items.set_visible(true);
        if reload.picker_open.get() {
            size_picker_dropdown(reload);
            picker_sync_cursor(reload);
        }
        return;
    }
    if reload.github_repos.borrow().is_empty() {
        refresh_github_repos(reload, github::GithubNetworkReason::FirstEnter, false);
    }
    reload.github_picker_loaded.set(true);
    let cache = reload.github_repos.borrow().clone();
    if cache.is_empty() {
        expander.set_subtitle("No GitHub repositories listed. Try Refresh in the GitHub pane.");
        reload.library_github_items.set_visible(false);
        return;
    }
    let mut local_pairs: Vec<(PathBuf, github::GithubRepoRef)> = Vec::new();
    for (path, mark) in reload.library_github_marks.borrow().iter() {
        let local = if github::github_picker_should_read_remotes(&cache) {
            library_github_ref(path)
        } else {
            None
        };
        mark.set_visible(github::github_picker_badge(local.as_ref(), &cache));
        if let Some(remote) = local {
            local_pairs.push((path.clone(), remote));
        }
    }
    while let Some(row) = reload.library_github_items.row_at_index(0) {
        reload.library_github_items.remove(&row);
    }
    for repo in &cache {
        let local_path = local_pairs.iter().find_map(|(path, loc)| {
            github::github_picker_is_cloned(repo, std::slice::from_ref(loc)).then(|| path.clone())
        });
        reload
            .library_github_items
            .append(&library_github_repo_row(reload, repo, local_path));
    }
    reload.library_github_items.set_visible(true);
    expander.set_subtitle("");
    if reload.picker_open.get() {
        size_picker_dropdown(reload);
        picker_sync_cursor(reload);
    }
}

fn library_github_repo_row(
    reload: &HistoryReload,
    repo: &github::GithubRemoteRepo,
    local_path: Option<PathBuf>,
) -> adw::ActionRow {
    let visibility = if repo.private { "Private" } else { "Public" };
    let subtitle = if local_path.is_some() {
        format!("{visibility} · Open")
    } else {
        format!("{visibility} · Clone")
    };
    let row = adw::ActionRow::builder()
        .title(repo.slug())
        .subtitle(subtitle)
        .activatable(true)
        .build();
    let icon = gtk::Image::from_icon_name("web-browser-symbolic");
    icon.set_valign(gtk::Align::Center);
    row.add_prefix(&icon);
    let slug = repo.slug();
    row.connect_activated(clone!(
        #[strong]
        reload,
        move |_| {
            if let Some(path) = local_path.as_ref() {
                let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) else {
                    return;
                };
                match library::open_from_library(&grant, path) {
                    Ok(opened) => load_history(&opened, &reload),
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                        "Could not open repository: {err}"
                    ))),
                }
                return;
            }
            confirm_github_clone(&reload, &slug);
        }
    ));
    row
}

fn library_worktree_row(path: &Path, grant: &Path, reload: &HistoryReload) -> adw::ActionRow {
    let title = recents::basename_label(path);
    let row = adw::ActionRow::builder()
        .title(&title)
        .subtitle(recents::display_path(path))
        .title_lines(1)
        .subtitle_lines(1)
        .activatable(true)
        .build();
    let session_dot = gtk::Image::from_icon_name("media-record-symbolic");
    session_dot.add_css_class("changes-pending-dot");
    session_dot.set_pixel_size(8);
    session_dot.set_halign(gtk::Align::Start);
    session_dot.set_valign(gtk::Align::Center);
    session_dot.set_tooltip_text(Some("Active terminal session"));
    session_dot.update_property(&[gtk::accessible::Property::Label("Active terminal session")]);
    let has_session = collect_tools_session_repos(reload)
        .iter()
        .any(|repo| repo == path);
    session_dot.set_visible(has_session);
    let folder = gtk::Image::from_icon_name("folder-git-symbolic");
    folder.set_valign(gtk::Align::Center);
    let prefixes = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    prefixes.set_valign(gtk::Align::Center);
    let dot_slot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    dot_slot.set_halign(gtk::Align::Start);
    dot_slot.set_width_request(8);
    dot_slot.append(&session_dot);
    prefixes.append(&dot_slot);
    prefixes.append(&folder);
    let mark = gtk::Image::from_icon_name("web-browser-symbolic");
    mark.set_valign(gtk::Align::Center);
    mark.set_tooltip_text(Some("GitHub repository"));
    mark.update_property(&[gtk::accessible::Property::Label("GitHub repository")]);
    mark.set_visible(false);
    prefixes.append(&mark);
    row.add_prefix(&prefixes);
    reload
        .library_session_dots
        .borrow_mut()
        .push((path.to_path_buf(), session_dot));
    reload
        .library_github_marks
        .borrow_mut()
        .push((path.to_path_buf(), mark));
    let hint = gtk::Label::builder()
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .max_width_chars(12)
        .xalign(1.0)
        .css_classes(["dim-label", "caption"])
        .build();
    row.add_suffix(&hint);
    let path = path.to_path_buf();
    reload.library_hints.borrow_mut().push((path.clone(), hint));
    let grant = grant.to_path_buf();
    row.connect_activated(clone!(
        #[strong]
        reload,
        move |_| match library::open_from_library(&grant, &path) {
            Ok(opened) => load_history(&opened, &reload),
            Err(err) => reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not open repository: {err}"
            ))),
        }
    ));
    row
}

fn schedule_library_hints(reload: &HistoryReload) {
    if let Some(id) = reload.library_hint_debounce.borrow_mut().take() {
        id.remove();
    }
    let queued = reload.clone();
    let id = glib::timeout_add_local_once(Duration::from_millis(300), move || {
        apply_library_hints(&queued);
    });
    *reload.library_hint_debounce.borrow_mut() = Some(id);
}

fn apply_library_hints(reload: &HistoryReload) {
    reload.library_hint_debounce.borrow_mut().take();
    for (path, label) in reload.library_hints.borrow().iter() {
        if !label.is_mapped() {
            continue;
        }
        match library::needs_work_hint(path) {
            Some(hint) => label.set_label(hint.caption()),
            None => label.set_label(""),
        }
    }
}

fn start_library_watches(reload: &HistoryReload) {
    reload.library_monitors.borrow_mut().clear();
    if !reload.picker_open.get() {
        return;
    }
    let paths: Vec<PathBuf> = reload
        .library_hints
        .borrow()
        .iter()
        .filter(|(_, label)| label.is_mapped())
        .map(|(path, _)| path.clone())
        .collect();
    let mut holders = Vec::new();
    for path in paths {
        attach_library_repo_watch(&path, reload, &mut holders);
    }
    *reload.library_monitors.borrow_mut() = holders;
}

fn attach_library_repo_watch(
    repo_path: &Path,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    let Ok(repo) = git::open_repository(repo_path) else {
        return;
    };
    let git_dir = repo.path().to_path_buf();
    drop(repo);
    attach_library_watch(&git_dir, true, reload, holders);
    for rel in git::GIT_WATCH_RELATIVE {
        let path = git_dir.join(rel);
        let directory = *rel == "refs";
        attach_library_watch(&path, directory, reload, holders);
        if directory {
            attach_library_watch(&path.join("heads"), true, reload, holders);
            attach_library_watch(&path.join("remotes"), true, reload, holders);
        }
    }
}

fn attach_library_watch(
    path: &Path,
    directory: bool,
    reload: &HistoryReload,
    holders: &mut Vec<gio::FileMonitor>,
) {
    if directory && !path.is_dir() {
        return;
    }
    if !directory && !path.is_file() {
        return;
    }
    let file = gio::File::for_path(path);
    let monitor = if directory {
        file.monitor_directory(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    } else {
        file.monitor_file(gio::FileMonitorFlags::NONE, gio::Cancellable::NONE)
    };
    let Ok(monitor) = monitor else {
        return;
    };
    monitor.connect_changed(clone!(
        #[strong]
        reload,
        move |_, _, _, _| schedule_library_hints(&reload)
    ));
    holders.push(monitor);
}

fn pick_projects_folder_home(reload: &HistoryReload) {
    let Some(window) = reload
        .overlay
        .root()
        .and_then(|root| root.downcast::<adw::ApplicationWindow>().ok())
    else {
        return;
    };
    let dialog = gtk::FileDialog::builder()
        .title("Projects Folder")
        .modal(true)
        .accept_label("Choose")
        .build();
    if let Some(grant) = settings::load_projects_folder(reload.settings.as_ref()) {
        dialog.set_initial_folder(Some(&gio::File::for_path(grant)));
    }
    dialog.select_folder(
        Some(&window),
        gio::Cancellable::NONE,
        clone!(
            #[strong]
            reload,
            move |result| {
                match result {
                    Ok(file) => match file.path() {
                        Some(path) => {
                            if settings::normalize_projects_folder(&path.to_string_lossy())
                                .is_none()
                            {
                                reload
                                    .overlay
                                    .add_toast(adw::Toast::new("Choose an existing local folder."));
                                return;
                            }
                            settings::store_projects_folder(reload.settings.as_ref(), Some(&path));
                            fill_library(&reload);
                        }
                        None => reload
                            .overlay
                            .add_toast(adw::Toast::new("Choose an existing local folder.")),
                    },
                    Err(err) if is_dialog_dismissed(&err) => {}
                    Err(err) => reload.overlay.add_toast(adw::Toast::new(&err.to_string())),
                }
            }
        ),
    );
}

fn apply_branch_filter(reload: &HistoryReload, name: &str) {
    if reload.selected_branch.borrow().as_deref() == Some(name) {
        return;
    }
    let Some(path) = reload.opened_repo.borrow().clone() else {
        return;
    };
    let commits = if name == VIEW_ALL_LABEL {
        git::load_all_branch_commits(&path)
    } else {
        git::load_commits_for_branch(&path, name)
    };
    match commits {
        Ok(commits) => {
            *reload.selected_branch.borrow_mut() = Some(name.to_string());
            replace_rows(&commits, reload);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not list branch: {err}"))),
    }
}

fn select_named_branch(reload: &HistoryReload, name: &str) {
    if reload.selected_branch.borrow().as_deref() == Some(name) {
        return;
    }
    let Some(model) = reload.branches.model() else {
        return;
    };
    let Ok(list) = model.downcast::<gtk::StringList>() else {
        return;
    };
    for i in 0..list.n_items() {
        if list.string(i).is_some_and(|item| item.as_str() == name) {
            reload.branches.set_selected(i);
            return;
        }
    }
}

fn maybe_select_changes_branch(reload: &HistoryReload) {
    let Some(name) = reload
        .changes
        .last
        .borrow()
        .as_ref()
        .and_then(git::changes_auto_branch)
        .map(str::to_owned)
    else {
        return;
    };
    select_named_branch(reload, &name);
}

fn fill_branch_dropdown(branches: &[BranchInfo], selected: Option<&str>, reload: &HistoryReload) {
    reload.ignore_branch.set(true);
    let mut names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
    names.push(VIEW_ALL_LABEL);
    reload
        .branches
        .set_model(Some(&gtk::StringList::new(&names)));
    let index = selected
        .and_then(|name| names.iter().position(|item| *item == name))
        .unwrap_or(0);
    *reload.selected_branch.borrow_mut() = names.get(index).map(|name| (*name).to_string());
    reload.branches.set_selected(index as u32);
    reload.branches.set_sensitive(true);
    reload.ignore_branch.set(false);
}

fn dropdown_branch_name(dropdown: &gtk::DropDown) -> Option<String> {
    dropdown
        .selected_item()
        .and_then(|item| item.downcast::<gtk::StringObject>().ok())
        .map(|item| item.string().as_str().to_string())
}

fn replace_rows(commits: &[CommitInfo], reload: &HistoryReload) {
    if reload.selected_branch.borrow().as_deref() == Some(VIEW_ALL_LABEL) {
        reload.list.add_css_class("view-all");
    } else {
        reload.list.remove_css_class("view-all");
    }
    reload.list.remove_all();
    *reload.stored.borrow_mut() = commits.to_vec();
    reload.expanders.borrow_mut().clear();
    reload.history_cursor.set(None);
    if let Some(row) = reload.selected_file.borrow_mut().take() {
        row.remove_css_class("selected");
    }
    let filled = Rc::new(RefCell::new(HashSet::<String>::new()));
    for commit in commits {
        let row = commit_expander(commit, &filled, reload);
        reload.list.append(&row);
        reload.expanders.borrow_mut().push(row);
    }
}

fn commit_expander(
    commit: &CommitInfo,
    filled: &Rc<RefCell<HashSet<String>>>,
    reload: &HistoryReload,
) -> adw::ExpanderRow {
    let row = adw::ExpanderRow::builder()
        .title(format!(
            "{}  {}",
            format_commit_time(commit.time_seconds),
            commit.short_id
        ))
        .subtitle(commit.subject.as_str())
        .use_markup(false)
        .title_lines(1)
        .subtitle_lines(1)
        .expanded(false)
        .enable_expansion(true)
        .build();
    if let Some(lane) = &commit.lane {
        row.add_css_class("commit-lane");
        row.add_css_class(&format!("commit-lane-{}", lane.index));
        let chip = gtk::Label::builder()
            .label(lane.branch.as_str())
            .halign(gtk::Align::End)
            .valign(gtk::Align::Center)
            .hexpand(false)
            .ellipsize(gtk::pango::EllipsizeMode::End)
            .max_width_chars(14)
            .single_line_mode(true)
            .css_classes([
                "commit-lane-chip",
                &format!("commit-lane-chip-{}", lane.index),
            ])
            .build();
        attach_chip_on_subtitle(&row, &chip);
    }
    let commit_id = commit.id.clone();
    let author_name = commit.author_name.clone();
    let short_id = commit.short_id.clone();
    row.connect_expanded_notify(clone!(
        #[strong]
        filled,
        #[strong]
        reload,
        #[strong]
        commit_id,
        #[strong]
        author_name,
        #[strong]
        short_id,
        move |row| {
            if !row.is_expanded() {
                row.remove_css_class("commit-open");
                row.remove_css_class("nav-cursor");
                forget_selected_file_under(&reload, row.upcast_ref());
                reload.preview.show_none();
                maybe_live_sidebar_switch(&reload);
                return;
            }
            row.add_css_class("commit-open");
            for other in reload.expanders.borrow().iter() {
                if other != row {
                    other.set_expanded(false);
                }
            }
            fill_expander(row, &commit_id, &short_id, &author_name, &filled, &reload);
            if let Some(commit) = reload
                .expanders
                .borrow()
                .iter()
                .position(|other| other == row)
            {
                let keep_file = reload
                    .history_cursor
                    .get()
                    .is_some_and(|cursor| cursor.commit == commit && cursor.file.is_some());
                if !keep_file {
                    reload
                        .history_cursor
                        .set(Some(HistoryCursor { commit, file: None }));
                }
            }
        }
    ));
    row.set_expanded(false);
    row
}

fn attach_chip_on_subtitle(row: &adw::ExpanderRow, chip: &gtk::Label) {
    let Some(title_box) = find_css_box(row.upcast_ref(), "title") else {
        return;
    };
    let Some(subtitle) = title_box.last_child() else {
        return;
    };
    if !subtitle.has_css_class("subtitle") {
        return;
    }
    title_box.remove(&subtitle);
    subtitle.set_hexpand(true);
    subtitle.set_halign(gtk::Align::Start);
    let line = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .spacing(6)
        .hexpand(true)
        .css_classes(["commit-lane-subtitle"])
        .build();
    line.append(&subtitle);
    line.append(chip);
    title_box.append(&line);
}

fn find_css_box(widget: &gtk::Widget, class: &str) -> Option<gtk::Box> {
    if widget.has_css_class(class) {
        if let Ok(box_) = widget.clone().downcast::<gtk::Box>() {
            return Some(box_);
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

fn fill_expander(
    row: &adw::ExpanderRow,
    commit_id: &str,
    short_id: &str,
    author_name: &str,
    filled: &RefCell<HashSet<String>>,
    reload: &HistoryReload,
) {
    if filled.borrow().contains(commit_id) {
        return;
    }
    let Some(repo_path) = reload.opened_repo.borrow().clone() else {
        reload
            .overlay
            .add_toast(adw::Toast::new("No repository is open."));
        return;
    };
    let files = match git::load_commit_files(&repo_path, commit_id) {
        Ok(files) => files,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not list commit files: {err}"
            )));
            return;
        }
    };
    let message = match git::load_commit_preview(&repo_path, commit_id) {
        Ok(preview) => preview.message,
        Err(err) => {
            reload.overlay.add_toast(adw::Toast::new(&format!(
                "Could not load commit message: {err}"
            )));
            return;
        }
    };
    for file in files {
        row.add_row(&file_row(file, commit_id, &repo_path, reload));
    }
    row.add_row(&message_row(&message));
    let branch = restore_target_branch(reload, commit_id);
    let is_tip = branch.as_ref().is_some_and(|name| {
        git::branch_tip_id(&repo_path, name)
            .ok()
            .is_some_and(|tip| tip == commit_id)
    });
    row.add_row(&meta_row(
        commit_id,
        short_id,
        author_name,
        &repo_path,
        branch,
        is_tip,
        reload,
    ));
    filled.borrow_mut().insert(commit_id.to_string());
}

fn file_row(
    file: CommitFile,
    commit_id: &str,
    repo_path: &Path,
    reload: &HistoryReload,
) -> gtk::ListBoxRow {
    let path = file.path.clone();
    let display = Path::new(&file.path)
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(file.path.as_str());
    let name = gtk::Label::builder()
        .label(display)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .xalign(0.0)
        .hexpand(true)
        .tooltip_text(file.path.as_str())
        .css_classes(["commit-file-name"])
        .build();
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(4);
    box_.set_margin_end(8);
    box_.set_margin_top(6);
    box_.set_margin_bottom(6);
    box_.append(&file_mime_icon(&file.path));
    box_.append(&name);
    let row = gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(true)
        .selectable(true)
        .css_classes(["commit-file"])
        .build();
    let commit_id = commit_id.to_string();
    let repo_path = repo_path.to_path_buf();
    let select = Rc::new(clone!(
        #[strong]
        reload,
        #[strong]
        row,
        move || {
            if let Some(previous) = reload.selected_file.borrow_mut().take() {
                previous.remove_css_class("selected");
            }
            row.add_css_class("selected");
            *reload.selected_file.borrow_mut() = Some(row.clone());
            if let Some(cursor) = history_locate_file(&reload, &row) {
                reload.history_nav_fresh.set(false);
                reload.history_cursor.set(Some(cursor));
                clear_history_nav_highlights(&reload);
                row.add_css_class("nav-cursor");
            }
            match git::load_file_sides(&repo_path, &commit_id, &path) {
                Ok(sides) => reload.preview.show_sides(&sides),
                Err(err) => reload
                    .overlay
                    .add_toast(adw::Toast::new(&format!("Could not load file: {err}"))),
            }
        }
    ));
    row.connect_activate(clone!(
        #[strong]
        select,
        move |_| select()
    ));
    let click = gtk::GestureClick::new();
    click.connect_released(clone!(
        #[strong]
        select,
        move |_, _, _, _| select()
    ));
    row.add_controller(click);
    row
}

fn file_mime_icon(path: &str) -> gtk::Image {
    let (content_type, _) = gio::content_type_guess(Some(Path::new(path)), None::<&[u8]>);
    let image = gtk::Image::from_gicon(&gio::content_type_get_icon(&content_type));
    image.set_pixel_size(14);
    image.add_css_class("commit-file-icon");
    image
}

fn message_row(message: &str) -> gtk::ListBoxRow {
    let label = gtk::Label::builder()
        .label(message)
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .selectable(true)
        .css_classes(["commit-message", "monospace"])
        .build();
    gtk::ListBoxRow::builder()
        .child(&label)
        .activatable(false)
        .selectable(false)
        .css_classes(["commit-message-row"])
        .build()
}

fn meta_row(
    commit_id: &str,
    short_id: &str,
    author_name: &str,
    repo_path: &Path,
    branch: Option<String>,
    is_tip: bool,
    reload: &HistoryReload,
) -> gtk::ListBoxRow {
    let user = gtk::Label::builder()
        .label(author_name)
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["caption", "dim-label"])
        .build();
    let hash = gtk::Button::builder()
        .label(short_id)
        .has_frame(false)
        .css_classes(["flat", "commit-hash", "monospace"])
        .tooltip_text("Copy commit id")
        .build();
    let full_id = commit_id.to_string();
    let short = short_id.to_string();
    hash.connect_clicked(move |button| {
        if let Some(display) = gtk::gdk::Display::default() {
            display.clipboard().set_text(&full_id);
        }
        button.set_label("Copied");
        button.add_css_class("copied");
        let button = button.clone();
        let short = short.clone();
        glib::timeout_add_local_once(Duration::from_millis(900), move || {
            button.set_label(&short);
            button.remove_css_class("copied");
        });
    });
    let restore = gtk::Button::builder()
        .label("Restore")
        .css_classes(["destructive-action", "commit-restore"])
        .tooltip_text(restore_tooltip(branch.as_deref(), is_tip))
        .sensitive(branch.is_some() && !is_tip)
        .build();
    let commit_id = commit_id.to_string();
    let repo_path = repo_path.to_path_buf();
    restore.connect_clicked(clone!(
        #[strong]
        reload,
        move |button| confirm_restore(button, &repo_path, &commit_id, branch.as_deref(), &reload)
    ));
    let left = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    left.set_hexpand(true);
    let right = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    right.set_hexpand(true);
    let box_ = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    box_.set_margin_start(8);
    box_.set_margin_end(8);
    box_.set_margin_top(4);
    box_.set_margin_bottom(4);
    box_.append(&hash);
    box_.append(&left);
    box_.append(&user);
    box_.append(&right);
    box_.append(&restore);
    gtk::ListBoxRow::builder()
        .child(&box_)
        .activatable(false)
        .selectable(false)
        .css_classes(["commit-meta"])
        .build()
}

fn restore_target_branch(reload: &HistoryReload, commit_id: &str) -> Option<String> {
    let selected = reload.selected_branch.borrow().clone()?;
    if selected != VIEW_ALL_LABEL {
        return Some(selected);
    }
    if let Some(branch) = reload
        .stored
        .borrow()
        .iter()
        .find(|commit| commit.id == commit_id)
        .and_then(|commit| commit.lane.as_ref().map(|lane| lane.branch.clone()))
    {
        return Some(branch);
    }
    let path = reload.opened_repo.borrow().clone()?;
    git::load_local_branches(&path)
        .ok()
        .and_then(|branches| git::default_history_branch(&branches).map(str::to_owned))
}

fn restore_tooltip(branch: Option<&str>, is_tip: bool) -> String {
    if is_tip {
        return "Already the latest commit on this branch".to_string();
    }
    match branch {
        Some(name) => format!("Discard later commits on {name} only"),
        None => "No branch to restore".to_string(),
    }
}

fn confirm_restore(
    trigger: &gtk::Button,
    repo_path: &Path,
    commit_id: &str,
    branch: Option<&str>,
    reload: &HistoryReload,
) {
    let Some(branch) = branch.map(str::to_owned) else {
        reload
            .overlay
            .add_toast(adw::Toast::new("No branch to restore."));
        return;
    };
    let on_head = git::branch_is_checked_out(repo_path, &branch).unwrap_or(false);
    let body = if on_head {
        format!(
            "Later commits on {branch} will be discarded and the working tree will match this commit. Other branches are not changed. This cannot be undone from Git Manager."
        )
    } else {
        format!(
            "Later commits on {branch} will be discarded. Other branches and the working tree are not changed. This cannot be undone from Git Manager."
        )
    };
    let dialog = adw::AlertDialog::builder()
        .heading("Restore this commit?")
        .body(body)
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("restore", "Restore");
    dialog.set_response_appearance("restore", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    let repo_path = repo_path.to_path_buf();
    let commit_id = commit_id.to_string();
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            reload,
            move |_, response| {
                if response != "restore" {
                    return;
                }
                match git::restore_branch_to_commit(&repo_path, &branch, &commit_id) {
                    Ok(()) => {
                        let toast =
                            if git::branch_is_checked_out(&repo_path, &branch).unwrap_or(false) {
                                format!("Restored {branch} and the working tree.")
                            } else {
                                format!("Restored branch {branch}.")
                            };
                        reload.overlay.add_toast(adw::Toast::new(&toast));
                        reload_history_scope(&repo_path, &reload);
                    }
                    Err(err) => reload
                        .overlay
                        .add_toast(adw::Toast::new(&format!("Could not restore: {err}"))),
                }
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn reload_history_scope(path: &Path, reload: &HistoryReload) {
    let name = reload.selected_branch.borrow().clone();
    let commits = match name.as_deref() {
        Some(VIEW_ALL_LABEL) => git::load_all_branch_commits(path),
        Some(branch) => git::load_commits_for_branch(path, branch),
        None => git::load_commits(path),
    };
    match commits {
        Ok(commits) => {
            reload.preview.show_none();
            replace_rows(&commits, reload);
            refresh_changes(reload);
            refresh_conflicts(reload);
        }
        Err(err) => reload
            .overlay
            .add_toast(adw::Toast::new(&format!("Could not reload history: {err}"))),
    }
}

fn build_preview_pane(
    empty: adw::StatusPage,
    settings: Option<&gio::Settings>,
    opened_repo: Rc<RefCell<Option<PathBuf>>>,
) -> PreviewPane {
    let before_buf = sourceview5::Buffer::builder().enable_undo(false).build();
    let after_buf = sourceview5::Buffer::builder().enable_undo(false).build();
    theme::bind_sourceview_scheme(&before_buf);
    theme::bind_sourceview_scheme(&after_buf);
    ensure_diff_tags(&before_buf);
    ensure_diff_tags(&after_buf);

    let before_view = PreviewDiffView::new(&before_buf);
    let after_view = PreviewDiffView::new(&after_buf);
    bind_preview_display(&before_view, settings);
    bind_preview_display(&after_view, settings);
    let align = Rc::new(PreviewAlign {
        busy: Cell::new(false),
        pending: Cell::new(false),
        settling: Cell::new(false),
        extras: RefCell::new(Vec::new()),
        last_before_w: Cell::new(0),
        last_after_w: Cell::new(0),
        change_only: Cell::new(false),
        hunk_ends: RefCell::new(Vec::new()),
        gap_px: Cell::new(0),
        after_only: Cell::new(false),
    });
    let before_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(true)
        .hexpand(true)
        .vexpand(true)
        .child(&before_view)
        .build();
    let after_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .overlay_scrolling(true)
        .hexpand(true)
        .vexpand(true)
        .child(&after_view)
        .build();
    let current_path = Rc::new(RefCell::new(None::<String>));
    let open_button = gtk::Button::builder()
        .label("Open")
        .valign(gtk::Align::Center)
        .sensitive(false)
        .tooltip_text("Open this file in the default application")
        .build();
    open_button.connect_clicked(clone!(
        #[strong]
        opened_repo,
        #[strong]
        current_path,
        move |button| open_worktree_file(button, &opened_repo, &current_path)
    ));
    let (before_col, before_header) = labeled_pane("Before", &before_scroll, None);
    let (after_col, after_header) =
        labeled_pane("After", &after_scroll, Some(open_button.upcast_ref()));
    let header_heights = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
    header_heights.add_widget(&before_header);
    header_heights.add_widget(&after_header);
    bind_preview_scroll(&before_scroll, &after_scroll);
    connect_preview_height_align(
        &before_view,
        &after_view,
        &before_scroll,
        &after_scroll,
        &align,
    );
    after_col.add_css_class("preview-after");
    let preview_page = gtk::Grid::new();
    preview_page.set_column_homogeneous(true);
    preview_page.set_hexpand(true);
    preview_page.set_vexpand(true);
    preview_page.attach(&before_col, 0, 0, 1, 1);
    preview_page.attach(&after_col, 1, 0, 1, 1);
    let preview_slide = PreviewSlideLayout::new();
    let preview_clip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    preview_clip.set_overflow(gtk::Overflow::Hidden);
    preview_clip.set_hexpand(true);
    preview_clip.set_vexpand(true);
    preview_clip.set_layout_manager(Some(preview_slide.clone()));
    preview_page.set_parent(&preview_clip);

    let binary = adw::StatusPage::builder()
        .title("Binary file")
        .description("This path is binary and is not shown as text.")
        .icon_name("folder-documents-symbolic")
        .build();
    let empty_slide = PreviewSlideLayout::inset();
    let binary_slide = PreviewSlideLayout::inset();
    let empty_clip = wrap_preview_idle(&empty, &empty_slide);
    let binary_clip = wrap_preview_idle(&binary, &binary_slide);

    let stack = gtk::Stack::new();
    stack.add_named(&empty_clip, Some("none"));
    stack.add_named(&preview_clip, Some("preview"));
    stack.add_named(&binary_clip, Some("binary"));
    stack.set_visible_child_name("none");
    stack.set_hexpand(true);
    stack.set_vexpand(true);

    let pane = PreviewPane {
        stack,
        empty,
        before_buf,
        after_buf,
        before_view,
        after_view,
        binary,
        align,
        opened_repo,
        open_button,
        current_path,
        last_sides: Rc::new(RefCell::new(None)),
        line_change_only: Rc::new(Cell::new(
            settings
                .map(|settings| settings.boolean(KEY_LINE_CHANGE_ONLY))
                .unwrap_or(false),
        )),
        before_col,
        after_col,
        preview_slide,
        empty_slide,
        binary_slide,
        preview_grid: preview_page,
        after_only: Rc::new(Cell::new(false)),
        slide_progress: Rc::new(Cell::new(0.0)),
        slide_anim: Rc::new(RefCell::new(None)),
        slide_gen: Rc::new(Cell::new(0)),
        extra_slides: Rc::new(RefCell::new(Vec::new())),
        slide_clock: Rc::new(RefCell::new(None)),
        slide_wrap_hold: Rc::new(RefCell::new(None)),
        slide_progress_hook: Rc::new(RefCell::new(None)),
        _header_heights: header_heights,
    };
    if let Some(settings) = settings.cloned() {
        settings.connect_changed(
            Some(KEY_LINE_CHANGE_ONLY),
            clone!(
                #[strong]
                pane,
                move |settings, _| {
                    pane.line_change_only
                        .set(settings.boolean(KEY_LINE_CHANGE_ONLY));
                    let sides = pane.last_sides.borrow().clone();
                    if let Some(sides) = sides {
                        pane.show_sides(&sides);
                    }
                }
            ),
        );
    }
    pane
}

fn wrap_preview_idle(
    page: &impl glib::object::IsA<gtk::Widget>,
    layout: &PreviewSlideLayout,
) -> gtk::Box {
    let clip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    clip.set_overflow(gtk::Overflow::Hidden);
    clip.set_hexpand(true);
    clip.set_vexpand(true);
    clip.set_layout_manager(Some(layout.clone()));
    page.set_hexpand(true);
    page.set_vexpand(true);
    page.set_parent(&clip);
    clip
}

fn labeled_pane(
    title: &str,
    child: &impl glib::object::IsA<gtk::Widget>,
    trailing: Option<&gtk::Widget>,
) -> (gtk::Box, gtk::Box) {
    let label = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .hexpand(true)
        .css_classes(["heading"])
        .build();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_margin_start(8);
    header.set_margin_end(8);
    header.set_margin_top(8);
    header.set_margin_bottom(4);
    header.append(&label);
    if let Some(trailing) = trailing {
        header.append(trailing);
    }
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.append(&header);
    box_.append(child);
    box_.set_hexpand(true);
    box_.set_vexpand(true);
    (box_, header)
}

fn worktree_file_to_open(repo: &Path, rel: &str) -> Option<PathBuf> {
    if rel.is_empty() {
        return None;
    }
    let rel_path = Path::new(rel);
    if rel_path.components().any(|part| {
        matches!(
            part,
            Component::ParentDir | Component::RootDir | Component::Prefix(_)
        )
    }) {
        return None;
    }
    let joined = repo.join(rel_path);
    let repo = repo.canonicalize().ok()?;
    let file = joined.canonicalize().ok()?;
    if !file.starts_with(&repo) || !file.is_file() {
        return None;
    }
    Some(file)
}

fn open_worktree_file(
    button: &gtk::Button,
    opened_repo: &RefCell<Option<PathBuf>>,
    current_path: &RefCell<Option<String>>,
) {
    let toast = |message: &str| {
        if let Some(root) = button.root() {
            if let Ok(window) = root.downcast::<adw::ApplicationWindow>() {
                add_window_toast(&window, message);
            }
        }
    };
    let Some(repo) = opened_repo.borrow().clone() else {
        toast("Open a repository first.");
        return;
    };
    let Some(rel) = current_path.borrow().clone() else {
        return;
    };
    let Some(path) = worktree_file_to_open(&repo, &rel) else {
        toast("This file is not in the working tree.");
        return;
    };
    let file = gio::File::for_path(&path);
    let launcher = gtk::FileLauncher::new(Some(&file));
    let parent = button
        .root()
        .and_then(|root| root.downcast::<gtk::Window>().ok());
    launcher.launch(
        parent.as_ref(),
        None::<&gio::Cancellable>,
        clone!(
            #[weak]
            button,
            move |result| {
                if let Err(err) = result {
                    if let Some(root) = button.root() {
                        if let Ok(window) = root.downcast::<adw::ApplicationWindow>() {
                            add_window_toast(&window, &format!("Could not open file: {err}"));
                        }
                    }
                }
            }
        ),
    );
}

fn bind_preview_display(view: &PreviewDiffView, settings: Option<&gio::Settings>) {
    let show_numbers = settings
        .map(|settings| settings.boolean(KEY_SHOW_LINE_NUMBERS))
        .unwrap_or(true);
    let wrap = settings
        .map(|settings| settings.boolean(KEY_WRAP_TEXT))
        .unwrap_or(true);
    view.set_show_line_numbers_visible(show_numbers);
    apply_preview_wrap(view.upcast_ref(), wrap);
    let Some(settings) = settings.cloned() else {
        return;
    };
    settings.connect_changed(
        Some(KEY_SHOW_LINE_NUMBERS),
        clone!(
            #[weak]
            view,
            move |settings, _| {
                view.set_show_line_numbers_visible(settings.boolean(KEY_SHOW_LINE_NUMBERS));
            }
        ),
    );
    settings.connect_changed(
        Some(KEY_WRAP_TEXT),
        clone!(
            #[weak]
            view,
            move |settings, _| {
                apply_preview_wrap(view.upcast_ref(), settings.boolean(KEY_WRAP_TEXT));
            }
        ),
    );
}

fn apply_preview_wrap(view: &sourceview5::View, wrap: bool) {
    if wrap {
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_pixels_inside_wrap(8);
    } else {
        view.set_wrap_mode(gtk::WrapMode::None);
        view.set_pixels_inside_wrap(0);
    }
}

fn ensure_diff_tags(buffer: &sourceview5::Buffer) {
    let table = buffer.tag_table();
    if table.lookup("diff-removed").is_none() {
        let tag = gtk::TextTag::builder()
            .name("diff-removed")
            .background_rgba(&gtk::gdk::RGBA::new(0.96, 0.38, 0.32, 0.28))
            .build();
        table.add(&tag);
    }
    if table.lookup("diff-added").is_none() {
        let tag = gtk::TextTag::builder()
            .name("diff-added")
            .background_rgba(&gtk::gdk::RGBA::new(0.34, 0.89, 0.54, 0.28))
            .build();
        table.add(&tag);
    }
    if table.lookup("diff-context-hidden").is_none() {
        let tag = gtk::TextTag::builder()
            .name("diff-context-hidden")
            .invisible(true)
            .build();
        table.add(&tag);
    }
}

fn apply_change_only_visibility(
    before: &sourceview5::Buffer,
    after: &sourceview5::Buffer,
    changed: &[bool],
    enabled: bool,
) {
    let tag = "diff-context-hidden";
    before.remove_tag_by_name(tag, &before.start_iter(), &before.end_iter());
    after.remove_tag_by_name(tag, &after.start_iter(), &after.end_iter());
    if !enabled {
        return;
    }
    for (line, is_changed) in changed.iter().enumerate() {
        if *is_changed {
            continue;
        }
        hide_buffer_line(before, line as i32);
        hide_buffer_line(after, line as i32);
    }
}

fn hide_buffer_line(buffer: &impl gtk::prelude::TextBufferExt, line: i32) {
    let Some(start) = buffer.iter_at_line(line) else {
        return;
    };
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if !end.is_end() {
        end.forward_char();
    }
    if start != end {
        buffer.apply_tag_by_name("diff-context-hidden", &start, &end);
    }
}

fn apply_diff_tags(buffer: &sourceview5::Buffer, marks: &[git::TextMark]) {
    for mark in marks {
        if mark.start >= mark.end {
            continue;
        }
        let name = match mark.kind {
            AlignKind::Removed => "diff-removed",
            AlignKind::Added => "diff-added",
            AlignKind::Context => continue,
        };
        let start = buffer.iter_at_offset(mark.start as i32);
        let end = buffer.iter_at_offset(mark.end as i32);
        buffer.apply_tag_by_name(name, &start, &end);
    }
}

fn bind_preview_scroll(before: &gtk::ScrolledWindow, after: &gtk::ScrolledWindow) {
    let busy = Rc::new(Cell::new(false));
    let before_adj = before.vadjustment();
    let after_adj = after.vadjustment();
    before_adj.connect_value_changed(clone!(
        #[weak]
        after_adj,
        #[strong]
        busy,
        move |adj| {
            if busy.get() {
                return;
            }
            busy.set(true);
            after_adj.set_value(adj.value());
            busy.set(false);
        }
    ));
    after_adj.connect_value_changed(clone!(
        #[weak]
        before_adj,
        #[strong]
        busy,
        move |adj| {
            if busy.get() {
                return;
            }
            busy.set(true);
            before_adj.set_value(adj.value());
            busy.set(false);
        }
    ));
}

fn connect_preview_height_align(
    before: &PreviewDiffView,
    after: &PreviewDiffView,
    before_scroll: &gtk::ScrolledWindow,
    after_scroll: &gtk::ScrolledWindow,
    align: &Rc<PreviewAlign>,
) {
    let schedule = Rc::new({
        let before = before.clone();
        let after = after.clone();
        let align = align.clone();
        move || {
            schedule_preview_height_align(&before, &after, &align);
        }
    });
    connect_wrap_width_notify(&before_scroll.hadjustment(), align, true, schedule.clone());
    connect_wrap_width_notify(&after_scroll.hadjustment(), align, false, schedule.clone());
    before.connect_realize(clone!(
        #[strong]
        schedule,
        move |_| schedule()
    ));
    after.connect_realize(clone!(
        #[strong]
        schedule,
        move |_| schedule()
    ));
    before.connect_notify_local(
        Some("wrap-mode"),
        clone!(
            #[strong]
            schedule,
            #[strong]
            align,
            move |_, _| {
                align.settling.set(false);
                schedule();
            }
        ),
    );
    after.connect_notify_local(
        Some("wrap-mode"),
        clone!(
            #[strong]
            schedule,
            #[strong]
            align,
            move |_, _| {
                align.settling.set(false);
                schedule();
            }
        ),
    );
}

fn connect_wrap_width_notify<F: Fn() + 'static>(
    adj: &gtk::Adjustment,
    align: &Rc<PreviewAlign>,
    before_side: bool,
    schedule: Rc<F>,
) {
    adj.connect_notify_local(
        Some("page-size"),
        clone!(
            #[strong]
            align,
            #[strong]
            schedule,
            move |adj, _| {
                let width = adj.page_size() as i32;
                let last = if before_side {
                    &align.last_before_w
                } else {
                    &align.last_after_w
                };
                if align.busy.get() || align.settling.get() {
                    last.set(width);
                    return;
                }
                if (width - last.get()).abs() < 8 {
                    return;
                }
                last.set(width);
                schedule();
            }
        ),
    );
}

fn schedule_preview_height_align(
    before: &PreviewDiffView,
    after: &PreviewDiffView,
    align: &Rc<PreviewAlign>,
) {
    if align.after_only.get() || align.pending.get() {
        return;
    }
    align.pending.set(true);
    let before = before.clone();
    let after = after.clone();
    let align = align.clone();
    glib::idle_add_local_once(move || {
        align.pending.set(false);
        align_preview_heights(&before, &after, &align);
    });
}

fn natural_line_height(measured: i32, extra: i32) -> i32 {
    if measured <= 0 {
        return 0;
    }
    if extra > 0 && measured > extra {
        measured - extra
    } else {
        measured
    }
}

fn align_preview_heights(
    before: &PreviewDiffView,
    after: &PreviewDiffView,
    align: &Rc<PreviewAlign>,
) {
    if align.after_only.get() || align.busy.get() || !before.is_realized() || !after.is_realized() {
        return;
    }
    align.busy.set(true);
    let bbuf = before.buffer();
    let abuf = after.buffer();
    let lines = bbuf.line_count().min(abuf.line_count());
    let n = lines.max(0) as usize;
    let mut previous = align.extras.borrow().clone();
    previous.resize(n, (0, 0));
    let mut next = vec![(0i32, 0i32); n];
    for (line, extra) in next.iter_mut().enumerate() {
        let Some(before_iter) = bbuf.iter_at_line(line as i32) else {
            *extra = previous[line];
            continue;
        };
        let Some(after_iter) = abuf.iter_at_line(line as i32) else {
            *extra = previous[line];
            continue;
        };
        let (_, before_h) = before.line_yrange(&before_iter);
        let (_, after_h) = after.line_yrange(&after_iter);
        if before_h <= 0 || after_h <= 0 {
            *extra = previous[line];
            continue;
        }
        let (prev_b, prev_a) = previous[line];
        let natural_b = natural_line_height(before_h, prev_b);
        let natural_a = natural_line_height(after_h, prev_a);
        if natural_b <= 0 || natural_a <= 0 {
            *extra = previous[line];
            continue;
        }
        let target = natural_b.max(natural_a);
        *extra = (target - natural_b, target - natural_a);
    }
    let gap = hunk_gap_height(
        before.upcast_ref(),
        after.upcast_ref(),
        &bbuf,
        &abuf,
        &previous,
    );
    if align.change_only.get() {
        for &line in align.hunk_ends.borrow().iter() {
            if line < n {
                next[line].0 += gap;
                next[line].1 += gap;
            }
        }
    }
    let stable = next
        .iter()
        .zip(previous.iter())
        .all(|(now, was)| (now.0 - was.0).abs() <= 1 && (now.1 - was.1).abs() <= 1);
    if !stable {
        for (line, (now, was)) in next.iter().zip(previous.iter()).enumerate() {
            if now.0 != was.0 {
                set_line_vspace(&bbuf, line as i32, now.0);
            }
            if now.1 != was.1 {
                set_line_vspace(&abuf, line as i32, now.1);
            }
        }
        *align.extras.borrow_mut() = next;
        align.settling.set(true);
        let align_clear = align.clone();
        glib::timeout_add_local_once(Duration::from_millis(50), move || {
            align_clear.settling.set(false);
        });
    }
    align.gap_px.set(gap);
    apply_hunk_separators(before, after, align);
    // Vspace tags may not be in line_yrange until the next layout pass.
    let before_later = before.clone();
    let after_later = after.clone();
    let align_later = align.clone();
    glib::idle_add_local_once(move || {
        apply_hunk_separators(&before_later, &after_later, &align_later);
    });
    align.busy.set(false);
}

fn apply_hunk_separators(before: &PreviewDiffView, after: &PreviewDiffView, align: &PreviewAlign) {
    if align.change_only.get() {
        let ends = align.hunk_ends.borrow();
        before.set_hunk_separators(true, &ends, align.gap_px.get());
        after.set_hunk_separators(true, &ends, align.gap_px.get());
    } else {
        before.set_hunk_separators(false, &[], 0);
        after.set_hunk_separators(false, &[], 0);
    }
}

fn hunk_gap_height(
    before: &sourceview5::View,
    after: &sourceview5::View,
    bbuf: &gtk::TextBuffer,
    abuf: &gtk::TextBuffer,
    extras: &[(i32, i32)],
) -> i32 {
    let row = single_row_height(before, bbuf, extras, true)
        .max(single_row_height(after, abuf, extras, false))
        .max(12);
    row + HUNK_RULE_PX + row
}

fn single_row_height(
    view: &sourceview5::View,
    buffer: &gtk::TextBuffer,
    extras: &[(i32, i32)],
    before_side: bool,
) -> i32 {
    let mut best = 0;
    let n = buffer.line_count().max(0) as usize;
    for line in 0..n {
        let Some(iter) = buffer.iter_at_line(line as i32) else {
            continue;
        };
        let (_, height) = view.line_yrange(&iter);
        if height <= 0 {
            continue;
        }
        let extra = extras
            .get(line)
            .map(|pair| if before_side { pair.0 } else { pair.1 })
            .unwrap_or(0);
        let natural = natural_line_height(height, extra);
        if natural > 0 && (best == 0 || natural < best) {
            best = natural;
        }
    }
    best
}

fn set_line_vspace(buffer: &gtk::TextBuffer, line: i32, extra: i32) {
    let Some(start) = buffer.iter_at_line(line) else {
        return;
    };
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if !end.is_end() {
        end.forward_char();
    }
    if start == end {
        return;
    }
    let table = buffer.tag_table();
    let mut old = Vec::new();
    table.foreach(|tag| {
        if tag
            .name()
            .is_some_and(|name| name.starts_with("diff-vspace-"))
        {
            old.push(tag.clone());
        }
    });
    for tag in old {
        buffer.remove_tag(&tag, &start, &end);
    }
    if extra <= 0 {
        return;
    }
    let extra = extra.clamp(1, 8000);
    let name = format!("diff-vspace-{extra}");
    let tag = match table.lookup(&name) {
        Some(tag) => tag,
        None => {
            let tag = gtk::TextTag::builder()
                .name(&name)
                .pixels_below_lines(extra)
                .build();
            table.add(&tag);
            tag
        }
    };
    buffer.apply_tag(&tag, &start, &end);
}

fn format_commit_time(seconds: i64) -> String {
    glib::DateTime::from_unix_local(seconds)
        .ok()
        .and_then(|dt| dt.format("%Y-%m-%d %H:%M").ok())
        .map(|s| s.to_string())
        .unwrap_or_else(|| seconds.to_string())
}

fn add_window_toast(window: &adw::ApplicationWindow, message: &str) {
    if let Some(child) = window.content() {
        if let Ok(overlay) = child.downcast::<adw::ToastOverlay>() {
            overlay.add_toast(adw::Toast::new(message));
        }
    }
}

fn install_fullscreen_actions(window: &adw::ApplicationWindow) {
    let fullscreen = gio::SimpleAction::new("fullscreen", None);
    fullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.fullscreen()
    ));
    window.add_action(&fullscreen);

    let unfullscreen = gio::SimpleAction::new("unfullscreen", None);
    unfullscreen.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| window.unfullscreen()
    ));
    window.add_action(&unfullscreen);

    let toggle = gio::SimpleAction::new("toggle-fullscreen", None);
    toggle.connect_activate(clone!(
        #[weak]
        window,
        move |_, _| {
            if window.is_fullscreen() {
                window.unfullscreen();
            } else {
                window.fullscreen();
            }
        }
    ));
    window.add_action(&toggle);

    fullscreen.set_enabled(!window.is_fullscreen());
    unfullscreen.set_enabled(window.is_fullscreen());
    window.connect_fullscreened_notify(clone!(
        #[strong]
        fullscreen,
        #[strong]
        unfullscreen,
        move |window| {
            let fs = window.is_fullscreen();
            fullscreen.set_enabled(!fs);
            unfullscreen.set_enabled(fs);
        }
    ));
}

fn wire_fullscreen_chrome(
    window: &adw::ApplicationWindow,
    header: &adw::HeaderBar,
    restore: &gtk::Button,
) {
    // Header stays revealed (Debian Text Editor 48.3). Only CSD buttons hide;
    // the restore control appears in their place.
    let apply_state = {
        let header = header.clone();
        let restore = restore.clone();
        move |window: &adw::ApplicationWindow| {
            let fs = window.is_fullscreen();
            restore.set_visible(fs);
            header.set_show_start_title_buttons(!fs);
            header.set_show_end_title_buttons(!fs);
        }
    };

    apply_state(window);
    window.connect_fullscreened_notify(clone!(
        #[strong]
        apply_state,
        move |window| apply_state(window)
    ));
}

#[cfg(test)]
mod github_sign_in_session {
    use super::{github_sign_in_mark_done, github_sign_in_should_treat_close_as_cancel};

    #[test]
    fn t15_close_after_finish_is_not_user_cancel() {
        assert!(github_sign_in_should_treat_close_as_cancel(false));
        assert!(!github_sign_in_should_treat_close_as_cancel(true));
    }

    #[test]
    fn t15_mark_done_is_idempotent() {
        let mut finished = false;
        let mut cancelled = false;
        assert!(github_sign_in_mark_done(&mut finished, &mut cancelled));
        assert!(finished && cancelled);
        assert!(!github_sign_in_mark_done(&mut finished, &mut cancelled));
    }

    #[test]
    fn t15_nested_borrow_after_mark_does_not_panic() {
        use std::cell::RefCell;
        let session = RefCell::new((false, false));
        let should_close = {
            let mut state = session.borrow_mut();
            let mut finished = state.0;
            let mut cancelled = state.1;
            let ok = github_sign_in_mark_done(&mut finished, &mut cancelled);
            state.0 = finished;
            state.1 = cancelled;
            ok
        };
        assert!(should_close);
        let nested = session.try_borrow_mut().expect("borrow after mark");
        assert!(!github_sign_in_should_treat_close_as_cancel(nested.0));
    }
}

#[cfg(test)]
mod picker_size {
    use std::cell::Cell;

    use super::{
        change_preview_side, changes_nav_len, changes_step, click_closes_picker,
        comment_backspace_moves_to_subject, composer_ctrl_enter, conflict_helper_heading,
        history_activate_kind, history_escape_kind, history_nav_items_from, history_nav_len,
        history_right_kind, history_step, list_nav_end, list_nav_home, list_nav_index,
        next_conflict_path, overlay_margin_start, overlay_margin_top, path_button_shows_empty_hint,
        path_hint_plays_when, picker_align_x, picker_alloc_height, picker_alloc_width,
        picker_cache_put, picker_escape_should_close, picker_height_cap, picker_height_frame,
        picker_key_action, picker_nav_index, picker_nav_restricting_mod, picker_overlay_rect,
        picker_placement, picker_prefix_index, picker_typeahead_char,
        picker_typeahead_should_restart, picker_typeahead_step, point_in_rect, repo_chrome_visible,
        sidebar_content_child, sidebar_file_is_selected, sidebar_is_inspecting_state, sidebar_key,
        sidebar_live_target, sidebar_mode_animates, sidebar_neighbor, sidebar_page_step,
        sidebar_row_height, sidebar_slide, sidebar_stack_child, sidebar_stack_transition,
        sidebar_step, sidebar_width_preset, HistoryCursor, HistoryDrill, HistoryEscape,
        PickerKeyAction, PickerNav, SidebarDir, SidebarKey, SidebarModeReason, SidebarSlide,
        PATH_BUTTON_WIDTH_PX, PICKER_DROPDOWN_WIDTH_PX, PICKER_JOIN_OVERLAP_PX,
        PICKER_TYPEAHEAD_MS, SIDEBAR_FRACTION, SIDEBAR_MAX, SIDEBAR_MIN, SIDEBAR_PAGE_FALLBACK,
        SIDEBAR_ROW_PX,
    };
    use crate::git::{ConflictFile, SidebarMode, StatusEntry, StatusKind, StatusSide};

    #[test]
    fn picker_height_cap_prefers_room_when_tighter_than_90() {
        assert_eq!(picker_height_cap(640, 50), 574);
    }

    #[test]
    fn picker_height_cap_small_window_room_wins() {
        assert_eq!(picker_height_cap(400, 50), 334);
    }

    #[test]
    fn picker_height_cap_prefers_90_when_room_is_larger() {
        assert_eq!(picker_height_cap(1000, 50), 900);
    }

    #[test]
    fn picker_height_cap_zero_or_negative_window_is_one() {
        assert_eq!(picker_height_cap(0, 50), 1);
        assert_eq!(picker_height_cap(-10, 50), 1);
    }

    #[test]
    fn picker_alloc_height_hugs_short_content() {
        assert_eq!(picker_alloc_height(100, 500), 100);
    }

    #[test]
    fn picker_alloc_height_caps_tall_content() {
        assert_eq!(picker_alloc_height(800, 500), 500);
    }

    #[test]
    fn picker_alloc_width_is_dropdown_not_button() {
        assert_eq!(picker_alloc_width(), PICKER_DROPDOWN_WIDTH_PX);
        assert_ne!(picker_alloc_width(), PATH_BUTTON_WIDTH_PX);
    }

    #[test]
    fn overlay_margin_top_is_button_bottom_not_content_origin() {
        assert_eq!(overlay_margin_top(48.0, 0.0), 48 - PICKER_JOIN_OVERLAP_PX);
        assert_ne!(overlay_margin_top(48.0, 0.0), 0);
    }

    #[test]
    fn overlay_margin_top_tucks_under_the_button() {
        assert_eq!(overlay_margin_top(48.0, 0.0), 47);
    }

    #[test]
    fn picker_placement_sits_under_the_button_not_at_origin() {
        let (x, y, width, height) =
            picker_placement(640, 400.0, 8.0, PATH_BUTTON_WIDTH_PX as f32, 36.0, 100)
                .expect("sized window");
        assert_eq!(
            x,
            picker_align_x(400.0, PATH_BUTTON_WIDTH_PX as f32, PICKER_DROPDOWN_WIDTH_PX)
        );
        assert_eq!(y, 8 + 36 - PICKER_JOIN_OVERLAP_PX);
        assert_ne!(y, 0);
        assert_eq!(width, PICKER_DROPDOWN_WIDTH_PX);
        assert_eq!(height, 100);
    }

    #[test]
    fn picker_placement_rejects_zero_window() {
        assert!(picker_placement(0, 400.0, 8.0, 200.0, 36.0, 100).is_none());
    }

    #[test]
    fn picker_placement_keeps_dropdown_width_when_button_is_narrow() {
        let (x, _, width, _) =
            picker_placement(640, 200.0, 8.0, PATH_BUTTON_WIDTH_PX as f32, 36.0, 50)
                .expect("sized window");
        assert_eq!(width, PICKER_DROPDOWN_WIDTH_PX);
        assert_eq!(
            x,
            picker_align_x(200.0, PATH_BUTTON_WIDTH_PX as f32, PICKER_DROPDOWN_WIDTH_PX)
        );
    }

    #[test]
    fn picker_align_x_centers_dropdown_on_narrower_button() {
        assert_eq!(picker_align_x(100.0, 400.0, 400), 100);
        assert_eq!(picker_align_x(100.0, 240.0, 400), 20);
        assert_eq!(picker_align_x(100.0, 500.0, 400), 150);
        assert_eq!(picker_align_x(10.0, 800.0, 400), 210);
    }

    #[test]
    fn picker_align_x_same_width_keeps_button_origin() {
        assert_eq!(picker_align_x(400.0, 200.0, 200), 400);
        assert_eq!(picker_align_x(0.0, 400.0, 400), 0);
    }

    #[test]
    fn picker_overlay_rect_empty_cache_is_one_pixel_not_full_window() {
        assert_eq!(picker_overlay_rect(None), (0, 0, 1, 1));
    }

    #[test]
    fn picker_overlay_rect_uses_cache() {
        assert_eq!(
            picker_overlay_rect(Some((400, 43, 200, 120))),
            (400, 43, 200, 120)
        );
    }

    #[test]
    fn picker_cache_put_skips_relayout_when_unchanged() {
        let cache = Cell::new(None);
        assert!(picker_cache_put(&cache, (10, 20, 200, 100)));
        assert!(!picker_cache_put(&cache, (10, 20, 200, 100)));
        assert!(picker_cache_put(&cache, (10, 21, 200, 100)));
        assert_eq!(cache.get(), Some((10, 21, 200, 100)));
    }

    #[test]
    fn picker_height_frame_never_zero() {
        assert_eq!(picker_height_frame(0.0), 1);
        assert_eq!(picker_height_frame(0.4), 1);
        assert_eq!(picker_height_frame(1.0), 1);
        assert_eq!(picker_height_frame(220.6), 221);
    }

    #[test]
    fn path_button_hint_only_when_no_repository() {
        assert!(path_button_shows_empty_hint(false, false, true));
        assert!(!path_button_shows_empty_hint(true, false, true));
        assert!(!path_button_shows_empty_hint(false, true, true));
        assert!(!path_button_shows_empty_hint(true, true, true));
        assert!(!path_button_shows_empty_hint(false, false, false));
    }

    #[test]
    fn path_hint_pulse_waits_until_mapped() {
        assert!(!path_hint_plays_when(false, true));
        assert!(!path_hint_plays_when(true, false));
        assert!(path_hint_plays_when(true, true));
        assert!(!path_hint_plays_when(false, false));
    }

    #[test]
    fn picker_escape_closes_only_when_open() {
        assert!(picker_escape_should_close(true, true));
        assert!(!picker_escape_should_close(false, true));
        assert!(!picker_escape_should_close(true, false));
        assert!(!picker_escape_should_close(false, false));
    }

    #[test]
    fn repo_chrome_hidden_until_a_repository_is_open() {
        assert!(!repo_chrome_visible(false));
        assert!(repo_chrome_visible(true));
    }

    #[test]
    fn sidebar_width_preset_is_unified() {
        assert_eq!(
            sidebar_width_preset(SidebarMode::History),
            sidebar_width_preset(SidebarMode::Changes)
        );
        assert_eq!(
            sidebar_width_preset(SidebarMode::GitHub),
            sidebar_width_preset(SidebarMode::Changes)
        );
        assert_eq!(
            sidebar_width_preset(SidebarMode::GitHub),
            (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
        );
        assert_eq!(
            sidebar_width_preset(SidebarMode::History),
            (SIDEBAR_MIN, SIDEBAR_MAX, SIDEBAR_FRACTION)
        );
        assert_eq!(SIDEBAR_MIN, 240.0);
        assert_eq!(SIDEBAR_MAX, 300.0);
        assert_eq!(SIDEBAR_FRACTION, 0.27);
    }

    #[test]
    fn sidebar_slide_changes_to_history_is_up() {
        assert_eq!(
            sidebar_slide(SidebarMode::Changes, SidebarMode::History),
            SidebarSlide::Up
        );
    }

    #[test]
    fn sidebar_slide_history_to_changes_is_down() {
        assert_eq!(
            sidebar_slide(SidebarMode::History, SidebarMode::Changes),
            SidebarSlide::Down
        );
    }

    #[test]
    fn sidebar_slide_same_mode_is_none() {
        assert_eq!(
            sidebar_slide(SidebarMode::Changes, SidebarMode::Changes),
            SidebarSlide::None
        );
        assert_eq!(
            sidebar_slide(SidebarMode::History, SidebarMode::History),
            SidebarSlide::None
        );
        assert_eq!(
            sidebar_slide(SidebarMode::GitHub, SidebarMode::GitHub),
            SidebarSlide::None
        );
    }

    #[test]
    fn sidebar_slide_github_to_changes_is_up() {
        assert_eq!(
            sidebar_slide(SidebarMode::GitHub, SidebarMode::Changes),
            SidebarSlide::Up
        );
    }

    #[test]
    fn sidebar_slide_changes_to_github_is_down() {
        assert_eq!(
            sidebar_slide(SidebarMode::Changes, SidebarMode::GitHub),
            SidebarSlide::Down
        );
    }

    #[test]
    fn sidebar_slide_github_history_skip_is_none() {
        assert_eq!(
            sidebar_slide(SidebarMode::GitHub, SidebarMode::History),
            SidebarSlide::None
        );
        assert_eq!(
            sidebar_slide(SidebarMode::History, SidebarMode::GitHub),
            SidebarSlide::None
        );
    }

    #[test]
    fn sidebar_neighbor_steps_one_mode() {
        assert_eq!(
            sidebar_neighbor(SidebarMode::GitHub, SidebarDir::Down),
            Some(SidebarMode::Changes)
        );
        assert_eq!(
            sidebar_neighbor(SidebarMode::Changes, SidebarDir::Up),
            Some(SidebarMode::GitHub)
        );
        assert_eq!(
            sidebar_neighbor(SidebarMode::Changes, SidebarDir::Down),
            Some(SidebarMode::History)
        );
        assert_eq!(
            sidebar_neighbor(SidebarMode::History, SidebarDir::Up),
            Some(SidebarMode::Changes)
        );
        assert_eq!(sidebar_neighbor(SidebarMode::GitHub, SidebarDir::Up), None);
        assert_eq!(
            sidebar_neighbor(SidebarMode::History, SidebarDir::Down),
            None
        );
    }

    #[test]
    fn sidebar_content_child_github_is_github() {
        assert_eq!(sidebar_content_child(SidebarMode::GitHub), "github");
        assert_eq!(sidebar_content_child(SidebarMode::Changes), "preview");
        assert_eq!(sidebar_content_child(SidebarMode::History), "preview");
        assert_eq!(sidebar_stack_child(SidebarMode::GitHub), "github");
        assert_eq!(sidebar_stack_child(SidebarMode::Changes), "changes");
        assert_eq!(sidebar_stack_child(SidebarMode::History), "history");
    }

    #[test]
    fn sidebar_step_keeps_mode_when_neighbor_none() {
        assert_eq!(
            sidebar_step(SidebarMode::GitHub, SidebarDir::Up),
            SidebarMode::GitHub
        );
        assert_eq!(
            sidebar_step(SidebarMode::History, SidebarDir::Down),
            SidebarMode::History
        );
        assert_eq!(
            sidebar_step(SidebarMode::Changes, SidebarDir::Up),
            SidebarMode::GitHub
        );
        assert_eq!(
            sidebar_step(SidebarMode::Changes, SidebarDir::Down),
            SidebarMode::History
        );
    }

    #[test]
    fn list_nav_index_steps_and_clamps() {
        assert_eq!(list_nav_index(0, None, None, 1), None);
        assert_eq!(list_nav_index(3, None, None, 1), Some(0));
        assert_eq!(list_nav_index(3, None, None, -1), Some(2));
        assert_eq!(list_nav_index(10, None, None, 4), Some(3));
        assert_eq!(list_nav_index(10, None, None, -4), Some(6));
        assert_eq!(list_nav_index(3, Some(0), Some(0), 1), Some(1));
        assert_eq!(list_nav_index(3, Some(0), Some(0), -1), Some(0));
        assert_eq!(list_nav_index(3, Some(2), Some(2), 1), Some(2));
        assert_eq!(list_nav_index(3, Some(1), Some(1), -1), Some(0));
    }

    #[test]
    fn list_nav_index_continues_from_cursor_after_deselect() {
        assert_eq!(list_nav_index(4, None, Some(2), 1), Some(3));
        assert_eq!(list_nav_index(4, None, Some(2), -1), Some(1));
        assert_eq!(list_nav_index(4, None, Some(0), -1), Some(0));
        assert_eq!(list_nav_index(4, None, Some(3), 1), Some(3));
        assert_eq!(list_nav_index(4, Some(2), Some(2), 1), Some(3));
        assert_eq!(list_nav_index(4, None, None, 1), Some(0));
        assert_eq!(list_nav_index(4, None, None, -1), Some(3));
    }

    #[test]
    fn sidebar_nav_len_includes_switcher() {
        assert_eq!(changes_nav_len(0), 2);
        assert_eq!(changes_nav_len(3), 5);
        assert_eq!(history_nav_len(0), 1);
        assert_eq!(history_nav_len(5), 6);
        assert_eq!(list_nav_index(4, Some(2), Some(2), 1), Some(3));
        assert_eq!(list_nav_index(4, Some(3), Some(3), 1), Some(3));
        assert_eq!(list_nav_index(4, Some(3), Some(3), -1), Some(2));
        assert_eq!(list_nav_index(6, Some(0), Some(0), 1), Some(1));
        assert_eq!(list_nav_index(6, Some(1), Some(1), -1), Some(0));
    }

    #[test]
    fn changes_nav_history_is_last_github_is_first() {
        let n = 3;
        let len = changes_nav_len(n);
        assert_eq!(len - 1, n + 1);
        assert_eq!(list_nav_home(len, true), Some(1));
        assert_eq!(list_nav_end(len, true), Some(n));
        assert_eq!(changes_step(len, None, None, 1), Some(1));
        assert_eq!(changes_step(len, Some(0), Some(0), 1), Some(1));
        assert_eq!(changes_step(len, Some(n), Some(n), 1), Some(n + 1));
    }

    #[test]
    fn history_step_from_none_down_selects_first_commit() {
        assert_eq!(history_step(6, None, None, 1), Some(1));
        assert_eq!(history_step(6, None, None, 3), Some(3));
        assert_eq!(history_step(6, Some(1), Some(1), 1), Some(2));
        assert_eq!(history_step(6, None, None, -1), Some(5));
        assert_eq!(history_step(6, Some(0), Some(0), 1), Some(1));
        assert_eq!(history_step(1, None, None, 1), Some(0));
    }

    #[test]
    fn list_nav_home_and_end_skip_switcher() {
        assert_eq!(list_nav_home(6, true), Some(1));
        assert_eq!(list_nav_home(1, true), Some(0));
        assert_eq!(list_nav_home(4, false), Some(0));
        assert_eq!(list_nav_end(6, false), Some(5));
        assert_eq!(list_nav_end(4, true), Some(2));
        assert_eq!(list_nav_end(1, true), Some(0));
        assert_eq!(list_nav_home(0, true), None);
        assert_eq!(list_nav_end(0, false), None);
    }

    #[test]
    fn sidebar_page_step_uses_viewport_or_fallback() {
        assert_eq!(sidebar_page_step(360, 36), 10);
        assert_eq!(sidebar_page_step(36, 36), 1);
        assert_eq!(sidebar_page_step(0, 36), SIDEBAR_PAGE_FALLBACK);
        assert_eq!(sidebar_page_step(20, 36), SIDEBAR_PAGE_FALLBACK);
        assert_eq!(sidebar_row_height(40), 40);
        assert_eq!(sidebar_row_height(200), SIDEBAR_ROW_PX);
        assert_eq!(sidebar_row_height(0), SIDEBAR_ROW_PX);
    }

    #[test]
    fn history_nav_items_include_files_only_when_expanded() {
        let items = history_nav_items_from(&[false, true, false], &[2, 3, 1]);
        assert_eq!(
            items,
            vec![
                HistoryCursor {
                    commit: 0,
                    file: None
                },
                HistoryCursor {
                    commit: 1,
                    file: None
                },
                HistoryCursor {
                    commit: 1,
                    file: Some(0)
                },
                HistoryCursor {
                    commit: 1,
                    file: Some(1)
                },
                HistoryCursor {
                    commit: 1,
                    file: Some(2)
                },
                HistoryCursor {
                    commit: 2,
                    file: None
                },
            ]
        );
    }

    #[test]
    fn history_escape_steps_out_one_level() {
        assert_eq!(
            history_escape_kind(true, true),
            Some(HistoryEscape::DeselectFile)
        );
        assert_eq!(
            history_escape_kind(false, true),
            Some(HistoryEscape::Collapse)
        );
        assert_eq!(history_escape_kind(false, false), None);
        assert_eq!(
            history_escape_kind(true, false),
            Some(HistoryEscape::DeselectFile)
        );
    }

    #[test]
    fn history_right_expands_then_enters_first_file() {
        assert_eq!(
            history_right_kind(false, false, 2),
            Some(HistoryDrill::Expand)
        );
        assert_eq!(
            history_right_kind(false, true, 2),
            Some(HistoryDrill::FirstFile)
        );
        assert_eq!(history_right_kind(false, true, 0), None);
        assert_eq!(history_right_kind(true, true, 2), None);
    }

    #[test]
    fn history_enter_reselects_file_or_expands() {
        assert_eq!(
            history_activate_kind(true, true, 2),
            Some(HistoryDrill::SelectFile)
        );
        assert_eq!(
            history_activate_kind(false, false, 2),
            Some(HistoryDrill::Expand)
        );
        assert_eq!(
            history_activate_kind(false, true, 2),
            Some(HistoryDrill::FirstFile)
        );
    }

    #[test]
    fn sidebar_key_maps_arrows_plus_minus_and_tree_keys() {
        let none = gtk::gdk::ModifierType::empty();
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Down, none, false),
            Some(SidebarKey::Next)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Up, none, false),
            Some(SidebarKey::Prev)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::plus, none, false),
            Some(SidebarKey::Stage)
        );
        assert_eq!(
            sidebar_key(
                gtk::gdk::Key::equal,
                gtk::gdk::ModifierType::SHIFT_MASK,
                false
            ),
            Some(SidebarKey::Stage)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::minus, none, false),
            Some(SidebarKey::Unstage)
        );
        assert_eq!(sidebar_key(gtk::gdk::Key::Down, none, true), None);
        assert_eq!(
            sidebar_key(
                gtk::gdk::Key::plus,
                gtk::gdk::ModifierType::CONTROL_MASK,
                false
            ),
            None
        );
        assert_eq!(
            sidebar_key(
                gtk::gdk::Key::bracketleft,
                gtk::gdk::ModifierType::CONTROL_MASK,
                false
            ),
            None
        );
        assert_eq!(
            sidebar_key(
                gtk::gdk::Key::bracketright,
                gtk::gdk::ModifierType::CONTROL_MASK,
                false
            ),
            None
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Escape, none, false),
            Some(SidebarKey::Escape)
        );
        assert_eq!(sidebar_key(gtk::gdk::Key::Escape, none, true), None);
        assert_eq!(
            sidebar_key(
                gtk::gdk::Key::Escape,
                gtk::gdk::ModifierType::CONTROL_MASK,
                false
            ),
            None
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Right, none, false),
            Some(SidebarKey::Expand)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Left, none, false),
            Some(SidebarKey::Collapse)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Return, none, false),
            Some(SidebarKey::Activate)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::KP_Down, none, false),
            Some(SidebarKey::Next)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Page_Down, none, false),
            Some(SidebarKey::PageNext)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Page_Up, none, false),
            Some(SidebarKey::PagePrev)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::Home, none, false),
            Some(SidebarKey::First)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::End, none, false),
            Some(SidebarKey::Last)
        );
        assert_eq!(
            sidebar_key(gtk::gdk::Key::KP_Home, none, false),
            Some(SidebarKey::First)
        );
        assert_eq!(sidebar_key(gtk::gdk::Key::Home, none, true), None);
        assert_eq!(sidebar_key(gtk::gdk::Key::F4, none, false), None);
    }

    #[test]
    fn sidebar_file_is_selected_follows_mode() {
        assert!(sidebar_file_is_selected(SidebarMode::Changes, true, false));
        assert!(!sidebar_file_is_selected(SidebarMode::Changes, false, true));
        assert!(sidebar_file_is_selected(SidebarMode::History, false, true));
        assert!(!sidebar_file_is_selected(SidebarMode::History, true, false));
        assert!(!sidebar_file_is_selected(SidebarMode::GitHub, true, true));
    }

    #[test]
    fn composer_ctrl_enter_is_control_return() {
        assert!(composer_ctrl_enter(
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::CONTROL_MASK
        ));
        assert!(composer_ctrl_enter(
            gtk::gdk::Key::KP_Enter,
            gtk::gdk::ModifierType::CONTROL_MASK
        ));
        assert!(!composer_ctrl_enter(
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::empty()
        ));
        assert!(!composer_ctrl_enter(
            gtk::gdk::Key::Return,
            gtk::gdk::ModifierType::CONTROL_MASK | gtk::gdk::ModifierType::SHIFT_MASK
        ));
    }

    #[test]
    fn comment_backspace_deletes_selection_instead_of_leaving() {
        assert!(comment_backspace_moves_to_subject(0, false));
        assert!(!comment_backspace_moves_to_subject(0, true));
        assert!(!comment_backspace_moves_to_subject(4, false));
        assert!(!comment_backspace_moves_to_subject(4, true));
    }

    #[test]
    fn sidebar_mode_animates_only_user_click() {
        assert!(sidebar_mode_animates(SidebarModeReason::UserClick));
        assert!(!sidebar_mode_animates(SidebarModeReason::OpenRepo));
        assert!(!sidebar_mode_animates(SidebarModeReason::Unload));
        assert!(!sidebar_mode_animates(SidebarModeReason::Programmatic));
    }

    #[test]
    fn sidebar_live_target_clean_goes_to_history() {
        assert_eq!(
            sidebar_live_target(SidebarMode::History, false, false),
            None
        );
        assert_eq!(sidebar_live_target(SidebarMode::History, false, true), None);
        assert_eq!(
            sidebar_live_target(SidebarMode::Changes, false, false),
            Some(SidebarMode::History)
        );
        assert_eq!(
            sidebar_live_target(SidebarMode::Changes, false, true),
            Some(SidebarMode::History)
        );
    }

    #[test]
    fn sidebar_live_target_work_switches_history_only_when_idle() {
        assert_eq!(sidebar_live_target(SidebarMode::Changes, true, false), None);
        assert_eq!(sidebar_live_target(SidebarMode::Changes, true, true), None);
        assert_eq!(
            sidebar_live_target(SidebarMode::History, true, false),
            Some(SidebarMode::Changes)
        );
        assert_eq!(sidebar_live_target(SidebarMode::History, true, true), None);
    }

    #[test]
    fn sidebar_live_target_github_stays() {
        assert_eq!(sidebar_live_target(SidebarMode::GitHub, false, false), None);
        assert_eq!(sidebar_live_target(SidebarMode::GitHub, false, true), None);
        assert_eq!(sidebar_live_target(SidebarMode::GitHub, true, false), None);
        assert_eq!(sidebar_live_target(SidebarMode::GitHub, true, true), None);
        assert_ne!(
            sidebar_live_target(SidebarMode::History, true, false),
            Some(SidebarMode::GitHub)
        );
        assert_ne!(
            sidebar_live_target(SidebarMode::Changes, false, false),
            Some(SidebarMode::GitHub)
        );
    }

    #[test]
    fn sidebar_inspecting_includes_history_cursor() {
        assert!(!sidebar_is_inspecting_state(false, false, false, false));
        assert!(sidebar_is_inspecting_state(true, false, false, false));
        assert!(sidebar_is_inspecting_state(false, true, false, false));
        assert!(sidebar_is_inspecting_state(false, false, true, false));
        assert!(sidebar_is_inspecting_state(false, false, false, true));
    }

    #[test]
    fn sidebar_stack_transition_maps_slide() {
        assert_eq!(
            sidebar_stack_transition(SidebarSlide::Up),
            gtk::StackTransitionType::SlideUp
        );
        assert_eq!(
            sidebar_stack_transition(SidebarSlide::Down),
            gtk::StackTransitionType::SlideDown
        );
        assert_eq!(
            sidebar_stack_transition(SidebarSlide::None),
            gtk::StackTransitionType::None
        );
    }

    fn status_entry(
        path: &str,
        staged: Option<StatusKind>,
        unstaged: Option<StatusKind>,
    ) -> StatusEntry {
        StatusEntry {
            path: path.to_string(),
            staged,
            unstaged,
        }
    }

    #[test]
    fn change_preview_side_keeps_last_when_still_present() {
        let entry = status_entry(
            "a.txt",
            Some(StatusKind::Modified),
            Some(StatusKind::Modified),
        );
        assert_eq!(
            change_preview_side(&entry, StatusSide::Staged),
            Some(StatusSide::Staged)
        );
        assert_eq!(
            change_preview_side(&entry, StatusSide::Unstaged),
            Some(StatusSide::Unstaged)
        );
    }

    #[test]
    fn change_preview_side_follows_path_after_stage() {
        let entry = status_entry("a.txt", Some(StatusKind::Modified), None);
        assert_eq!(
            change_preview_side(&entry, StatusSide::Unstaged),
            Some(StatusSide::Staged)
        );
    }

    #[test]
    fn change_preview_side_skips_conflicted() {
        let entry = status_entry(
            "a.txt",
            Some(StatusKind::Conflicted),
            Some(StatusKind::Conflicted),
        );
        assert_eq!(change_preview_side(&entry, StatusSide::Unstaged), None);
    }

    fn conflict_file(path: &str) -> ConflictFile {
        ConflictFile {
            path: path.to_string(),
            binary: false,
        }
    }

    #[test]
    fn next_conflict_path_keeps_current_if_listed() {
        let files = [conflict_file("a.txt"), conflict_file("b.txt")];
        assert_eq!(next_conflict_path(&files, Some("b.txt")), Some("b.txt"));
    }

    #[test]
    fn next_conflict_path_falls_back_to_first() {
        let files = [conflict_file("a.txt"), conflict_file("b.txt")];
        assert_eq!(next_conflict_path(&files, Some("gone.txt")), Some("a.txt"));
        assert_eq!(next_conflict_path(&files, None), Some("a.txt"));
        assert_eq!(next_conflict_path(&[], Some("a.txt")), None);
    }

    #[test]
    fn conflict_helper_heading_singular_and_plural() {
        assert_eq!(conflict_helper_heading(1), "Resolve 1 merge conflict");
        assert_eq!(conflict_helper_heading(2), "Resolve 2 merge conflicts");
    }

    #[test]
    fn overlay_margin_top_subtracts_host() {
        assert_eq!(overlay_margin_top(80.0, 10.0), 70 - PICKER_JOIN_OVERLAP_PX);
    }

    #[test]
    fn overlay_margin_top_clamps_negative() {
        assert_eq!(overlay_margin_top(5.0, 10.0), 0);
    }

    #[test]
    fn overlay_margin_start_button_right_of_host() {
        assert_eq!(overlay_margin_start(400.0, 0.0), 400);
    }

    #[test]
    fn overlay_margin_start_aligned_is_zero() {
        assert_eq!(overlay_margin_start(10.0, 10.0), 0);
    }

    #[test]
    fn overlay_margin_start_clamps_negative() {
        assert_eq!(overlay_margin_start(5.0, 10.0), 0);
    }

    #[test]
    fn point_in_rect_inside() {
        assert!(point_in_rect(10.0, 15.0, 0.0, 0.0, 20.0, 30.0));
    }

    #[test]
    fn point_in_rect_on_edge() {
        assert!(point_in_rect(0.0, 0.0, 0.0, 0.0, 20.0, 30.0));
        assert!(point_in_rect(20.0, 30.0, 0.0, 0.0, 20.0, 30.0));
        assert!(point_in_rect(0.0, 15.0, 0.0, 0.0, 20.0, 30.0));
        assert!(point_in_rect(20.0, 0.0, 0.0, 0.0, 20.0, 30.0));
    }

    #[test]
    fn point_in_rect_outside() {
        assert!(!point_in_rect(-0.1, 15.0, 0.0, 0.0, 20.0, 30.0));
        assert!(!point_in_rect(20.1, 15.0, 0.0, 0.0, 20.0, 30.0));
        assert!(!point_in_rect(10.0, -0.1, 0.0, 0.0, 20.0, 30.0));
        assert!(!point_in_rect(10.0, 30.1, 0.0, 0.0, 20.0, 30.0));
    }

    #[test]
    fn click_on_button_does_not_close() {
        let button = Some((200.0, 8.0, 200.0, 36.0));
        let list = Some((200.0, 44.0, 200.0, 120.0));
        assert!(!click_closes_picker(250.0, 20.0, button, list));
    }

    #[test]
    fn click_on_list_does_not_close() {
        let button = Some((200.0, 8.0, 200.0, 36.0));
        let list = Some((200.0, 44.0, 200.0, 120.0));
        assert!(!click_closes_picker(250.0, 80.0, button, list));
    }

    #[test]
    fn click_outside_button_and_list_closes() {
        let button = Some((200.0, 8.0, 200.0, 36.0));
        let list = Some((200.0, 44.0, 200.0, 120.0));
        assert!(click_closes_picker(10.0, 80.0, button, list));
    }

    #[test]
    fn click_does_not_close_when_button_bounds_missing() {
        let list = Some((200.0, 44.0, 200.0, 120.0));
        assert!(!click_closes_picker(10.0, 80.0, None, list));
    }

    #[test]
    fn click_does_not_close_when_list_bounds_missing() {
        let button = Some((200.0, 8.0, 200.0, 36.0));
        assert!(!click_closes_picker(10.0, 80.0, button, None));
    }

    #[test]
    fn picker_nav_index_empty_is_none() {
        assert_eq!(picker_nav_index(0, None, PickerNav::Next), None);
        assert_eq!(picker_nav_index(0, Some(0), PickerNav::Prev), None);
    }

    #[test]
    fn picker_nav_index_moves_and_stops_at_ends() {
        assert_eq!(picker_nav_index(4, None, PickerNav::Next), Some(0));
        assert_eq!(picker_nav_index(4, None, PickerNav::Prev), Some(0));
        assert_eq!(picker_nav_index(4, Some(0), PickerNav::Next), Some(1));
        assert_eq!(picker_nav_index(4, Some(0), PickerNav::Prev), Some(0));
        assert_eq!(picker_nav_index(4, Some(3), PickerNav::Next), Some(3));
        assert_eq!(picker_nav_index(4, Some(3), PickerNav::Prev), Some(2));
        assert_eq!(picker_nav_index(4, Some(2), PickerNav::First), Some(0));
        assert_eq!(picker_nav_index(4, Some(0), PickerNav::Last), Some(3));
    }

    #[test]
    fn picker_key_action_maps_arrows_home_end_and_activate() {
        assert_eq!(
            picker_key_action(gtk::gdk::Key::Down, false),
            Some(PickerKeyAction::Nav(PickerNav::Next))
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::downarrow, false),
            Some(PickerKeyAction::Nav(PickerNav::Next))
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::KP_Up, false),
            Some(PickerKeyAction::Nav(PickerNav::Prev))
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::Home, false),
            Some(PickerKeyAction::Nav(PickerNav::First))
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::KP_End, false),
            Some(PickerKeyAction::Nav(PickerNav::Last))
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::Return, false),
            Some(PickerKeyAction::Activate)
        );
        assert_eq!(
            picker_key_action(gtk::gdk::Key::space, false),
            Some(PickerKeyAction::Activate)
        );
        assert_eq!(picker_key_action(gtk::gdk::Key::Escape, false), None);
        assert_eq!(picker_key_action(gtk::gdk::Key::Down, true), None);
    }

    #[test]
    fn picker_nav_restricting_mod_ignores_ctrl_alt_super() {
        assert!(!picker_nav_restricting_mod(gtk::gdk::ModifierType::empty()));
        assert!(!picker_nav_restricting_mod(
            gtk::gdk::ModifierType::SHIFT_MASK
        ));
        assert!(picker_nav_restricting_mod(
            gtk::gdk::ModifierType::CONTROL_MASK
        ));
        assert!(picker_nav_restricting_mod(gtk::gdk::ModifierType::ALT_MASK));
        assert!(picker_nav_restricting_mod(
            gtk::gdk::ModifierType::SUPER_MASK
        ));
    }

    #[test]
    fn picker_typeahead_char_skips_control_and_modifiers() {
        assert_eq!(picker_typeahead_char(gtk::gdk::Key::g, false), Some('g'));
        assert_eq!(picker_typeahead_char(gtk::gdk::Key::G, false), Some('G'));
        assert_eq!(picker_typeahead_char(gtk::gdk::Key::space, false), None);
        assert_eq!(picker_typeahead_char(gtk::gdk::Key::Escape, false), None);
        assert_eq!(picker_typeahead_char(gtk::gdk::Key::g, true), None);
    }

    #[test]
    fn picker_typeahead_should_restart_after_timeout() {
        assert!(!picker_typeahead_should_restart(999, PICKER_TYPEAHEAD_MS));
        assert!(picker_typeahead_should_restart(1001, PICKER_TYPEAHEAD_MS));
    }

    #[test]
    fn picker_prefix_index_matches_from_start() {
        let labels = ["alpha", "beta", "gamma"];
        assert_eq!(picker_prefix_index(&labels, 0, "b", false), Some(1));
        assert_eq!(picker_prefix_index(&labels, 0, "ga", false), Some(2));
        assert_eq!(picker_prefix_index(&labels, 0, "z", false), None);
    }

    #[test]
    fn picker_typeahead_step_prefix_and_same_letter_cycle() {
        let labels = ["apple", "apricot", "banana"];
        let mut buffer = String::new();
        assert_eq!(
            picker_typeahead_step(&labels, None, &mut buffer, 'a', true),
            Some(0)
        );
        assert_eq!(buffer, "a");
        assert_eq!(
            picker_typeahead_step(&labels, Some(0), &mut buffer, 'a', false),
            Some(1)
        );
        assert_eq!(buffer, "a");
        buffer.clear();
        assert_eq!(
            picker_typeahead_step(&labels, Some(0), &mut buffer, 'a', true),
            Some(0)
        );
        assert_eq!(
            picker_typeahead_step(&labels, Some(0), &mut buffer, 'p', false),
            Some(0)
        );
        assert_eq!(buffer, "ap");
        assert_eq!(
            picker_typeahead_step(&labels, Some(0), &mut buffer, 'r', false),
            Some(1)
        );
        assert_eq!(buffer, "apr");
    }
}
