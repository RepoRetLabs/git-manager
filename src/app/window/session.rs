//! Open-window session types (HistoryReload and panes).

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};

/// One completed selection tally. Properties and the preview share it.
#[derive(Clone)]
pub(crate) struct SelectionTallyCache {
    pub(crate) repo: PathBuf,
    pub(crate) rels: Vec<PathBuf>,
    pub(crate) tally: workdir::FolderTally,
}

/// Lines, characters, and longest-line values while Properties is open.
#[derive(Clone)]
pub(crate) struct PropertiesText {
    pub(crate) repo: PathBuf,
    pub(crate) rels: Vec<PathBuf>,
    pub(crate) lines: gtk::Label,
    pub(crate) characters: gtk::Label,
    pub(crate) longest: gtk::Label,
}

/// Tools state to put back when Repository search closes.
/// Hiding the sidebar for search must not record a user close.
#[derive(Clone, Copy)]
pub(crate) struct RepoSearchToolsHold {
    pub(crate) mode: crate::pane::ToolsPaneMode,
    pub(crate) progress: f64,
    pub(crate) latch: bool,
    pub(crate) sidebar: bool,
}

/// Repository search controls. Held so a refill does not walk the split view.
#[derive(Clone)]
pub(crate) struct RepoSearchWidgets {
    pub(crate) list: gtk::ListBox,
    pub(crate) count: gtk::Label,
    pub(crate) reset: gtk::Button,
    pub(crate) results: gtk::Stack,
    pub(crate) line_header: gtk::Button,
    pub(crate) size_header: gtk::Button,
    pub(crate) header: gtk::Box,
}

/// Per-window status-read and Changes-repaint counters, and the hold. Tests
/// do not share one process flag.
#[cfg(test)]
pub(crate) struct StatusGate {
    pub(crate) runs: std::sync::atomic::AtomicU32,
    pub(crate) repaints: std::sync::atomic::AtomicU32,
    pub(crate) hold: std::sync::Mutex<bool>,
    pub(crate) cv: std::sync::Condvar,
}

#[cfg(test)]
impl StatusGate {
    pub(crate) fn new() -> Self {
        Self {
            runs: std::sync::atomic::AtomicU32::new(0),
            repaints: std::sync::atomic::AtomicU32::new(0),
            hold: std::sync::Mutex::new(false),
            cv: std::sync::Condvar::new(),
        }
    }
}
use std::time::Instant;

use gtk::gio;
use gtk::glib;

use crate::editor;
use crate::git::{self, CommitInfo, CommitWalkPage, FileSides};
use crate::github::{self};
use crate::pane::ToolsPaneMode;
use crate::preview::media_view::MediaView;
use crate::preview_view::PreviewDiffView;
use crate::slide::PreviewSlideLayout;
use crate::workdir;

use super::hunk_nav::HunkNav;

pub(crate) fn new_disabled_action(name: &str) -> gio::SimpleAction {
    let action = gio::SimpleAction::new(name, None);
    action.set_enabled(false);
    action
}

/// Read-only before/after SourceView pane. Buffers hold untrusted repo data.
#[derive(Clone)]
pub(crate) struct PreviewPane {
    pub(crate) stack: gtk::Stack,
    pub(crate) empty: adw::StatusPage,
    pub(crate) before_buf: sourceview5::Buffer,
    pub(crate) after_buf: sourceview5::Buffer,
    pub(crate) before_view: PreviewDiffView,
    pub(crate) after_view: PreviewDiffView,
    pub(crate) binary: adw::StatusPage,
    pub(crate) media: MediaView,
    pub(crate) preview_host: crate::preview::registry::PreviewHost,
    pub(crate) align: Rc<PreviewAlign>,
    pub(crate) opened_repo: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) open_button: gtk::Button,
    pub(crate) hunk: HunkNav,
    pub(crate) before_title: gtk::Label,
    pub(crate) after_title: gtk::Label,
    /// Git Manager mark beside Local Commit Data.
    pub(crate) conflict_local_mark: gtk::Image,
    /// GitHub mark beside Pull Commit Data.
    pub(crate) conflict_pull_mark: gtk::Image,
    /// Use Local, Use Both, and Use Pull. Use Both sits on the compare split.
    pub(crate) conflict_choices: gtk::Box,
    pub(crate) before_when: gtk::Label,
    pub(crate) after_when: gtk::Label,
    pub(crate) keep_stashed: gtk::Button,
    pub(crate) keep_latest: gtk::Button,
    pub(crate) unstash_only: gtk::Button,
    pub(crate) stash_compare: Rc<Cell<bool>>,
    /// GitHub-tab merge compare is using the Before/After preview.
    pub(crate) conflict_compare: Rc<Cell<bool>>,
    pub(crate) conflict_leases: Rc<RefCell<Vec<git::WorktreeBufferLease>>>,
    /// Merge base for the open conflict. Each pane diffs against this, not the other pane.
    pub(crate) conflict_base: Rc<RefCell<Option<String>>>,
    /// Optional. When on, Use local / Use pull keeps one changed section.
    pub(crate) conflict_hunk: gtk::ToggleButton,
    pub(crate) conflict_hunk_syncing: Rc<Cell<bool>>,
    pub(crate) conflict_hunks: Rc<RefCell<Vec<git::ConflictHunk>>>,
    pub(crate) conflict_hunk_choices: Rc<RefCell<Vec<Option<git::ConflictRegionChoice>>>>,
    pub(crate) conflict_hunk_index: Rc<Cell<usize>>,
    /// Line change and Hunk selection. Beside After, or beside Result in a conflict.
    pub(crate) diff_tools: gtk::Box,
    pub(crate) result_title: gtk::Label,
    /// Commit date at the top right of Local Commit Data.
    pub(crate) conflict_local_date: gtk::Label,
    /// Commit date at the top right of Pull Commit Data.
    pub(crate) conflict_pull_date: gtk::Label,
    pub(crate) use_local: gtk::Button,
    pub(crate) use_pull: gtk::Button,
    pub(crate) use_both: gtk::Button,
    /// Date-order mark on **Use Both**. Hidden until Newest or Oldest is chosen.
    pub(crate) use_both_order: gtk::Image,
    /// **Merge Order** for **Use Both**: newer commit first, or older first.
    pub(crate) both_order: gtk::Popover,
    pub(crate) both_newest: gtk::Button,
    pub(crate) both_oldest: gtk::Button,
    pub(crate) stage_resolution: gtk::Button,
    pub(crate) conflict_prev: gtk::Button,
    pub(crate) conflict_next: gtk::Button,
    pub(crate) conflict_region_label: gtk::Label,
    pub(crate) result_buf: sourceview5::Buffer,
    pub(crate) result_view: sourceview5::View,
    pub(crate) result_pane: gtk::Box,
    /// Grows with the window while a conflict Result is open.
    pub(crate) result_host: gtk::Box,
    pub(crate) version_bar: gtk::Box,
    pub(crate) version_prev: gtk::Button,
    pub(crate) version_next: gtk::Button,
    pub(crate) version_menu: super::version_menu::VersionMenu,
    pub(crate) version_message: gtk::Button,
    pub(crate) version_commit_title: gtk::Label,
    pub(crate) version_commit_subject: gtk::Label,
    pub(crate) version_message_body: gtk::Label,
    pub(crate) version_commit_author: gtk::Label,
    pub(crate) version_commit_hash: gtk::Button,
    pub(crate) version_commit_history: gtk::Button,
    pub(crate) version_commit_full_id: Rc<RefCell<String>>,
    pub(crate) version_commit_short_id: Rc<RefCell<String>>,
    pub(crate) version_message_popover: gtk::Popover,
    pub(crate) version_restore: gtk::Button,
    pub(crate) version_close: gtk::Button,
    /// Removed lines on the Before bar.
    pub(crate) removed_counts: gtk::Box,
    /// Added lines on the After bar, left of Edit and Close.
    pub(crate) added_counts: gtk::Box,
    /// GitHub file preview and Versions show [`removed_counts`] and [`added_counts`].
    pub(crate) preview_line_counts: Rc<Cell<bool>>,
    pub(crate) version_bound: Rc<Cell<bool>>,
    pub(crate) edit_bound: Rc<Cell<bool>>,
    pub(crate) time_machine: Rc<Cell<bool>>,
    pub(crate) change_only: gtk::ToggleButton,
    pub(crate) change_only_syncing: Rc<Cell<bool>>,
    pub(crate) current_path: Rc<RefCell<Option<String>>>,
    pub(crate) last_sides: Rc<RefCell<Option<FileSides>>>,
    pub(crate) media_blob: Rc<RefCell<Option<Vec<u8>>>>,
    pub(crate) line_change_only: Rc<Cell<bool>>,
    pub(crate) before_col: gtk::Box,
    pub(crate) after_col: gtk::Box,
    pub(crate) preview_slide: PreviewSlideLayout,
    pub(crate) empty_slide: PreviewSlideLayout,
    pub(crate) binary_slide: PreviewSlideLayout,
    pub(crate) media_slide: PreviewSlideLayout,
    /// Continuous worktree review. The stack child is `review`.
    pub(crate) review_host: gtk::Box,
    pub(crate) preview_grid: gtk::Box,
    pub(crate) after_only: Rc<Cell<bool>>,
    pub(crate) slide_progress: Rc<Cell<f64>>,
    pub(crate) slide_anim: Rc<RefCell<Option<adw::SpringAnimation>>>,
    pub(crate) slide_gen: Rc<Cell<u32>>,
    pub(crate) editor_slide: Rc<RefCell<Option<PreviewSlideLayout>>>,
    pub(crate) extra_slides: Rc<RefCell<Vec<PreviewSlideLayout>>>,
    pub(crate) slide_clock: Rc<RefCell<Option<gtk::Widget>>>,
    pub(crate) slide_wrap_hold: Rc<RefCell<Option<Rc<dyn Fn(bool)>>>>,
    pub(crate) slide_progress_hook: Rc<RefCell<Option<Rc<dyn Fn(f64)>>>>,
    pub(crate) _header_heights: gtk::SizeGroup,
}

pub(crate) struct PreviewAlign {
    pub(crate) busy: Cell<bool>,
    pub(crate) pending: Cell<bool>,
    /// Ignore wrap-width notifies while just-applied padding is laying out.
    pub(crate) settling: Cell<bool>,
    pub(crate) extras: RefCell<Vec<(i32, i32)>>,
    pub(crate) last_before_w: Cell<i32>,
    pub(crate) last_after_w: Cell<i32>,
    pub(crate) change_only: Cell<bool>,
    pub(crate) hunk_ends: RefCell<Vec<usize>>,
    pub(crate) gap_px: Cell<i32>,
    pub(crate) after_only: Cell<bool>,
    /// Conflict panes are separate commit records, so rows are not paired.
    pub(crate) pair_lines: Cell<bool>,
}

/// Keyboard place in the History accordion: a commit, or a file under it.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(crate) struct HistoryCursor {
    pub(crate) commit: usize,
    pub(crate) file: Option<usize>,
}

/// One paged walk result posted from a worker thread (no GTK types).
#[derive(Clone, Debug)]
pub(crate) struct HistoryPageEvent {
    pub(crate) gen: u64,
    pub(crate) after: Option<String>,
    pub(crate) result: Result<CommitWalkPage, String>,
}

/// Two-file compare parked while Tools is open and the file area is under three columns.
#[derive(Clone)]
pub(crate) struct CompareCollapse {
    pub(crate) left: PathBuf,
    pub(crate) right: PathBuf,
    pub(crate) left_mode: editor::MdViewMode,
    pub(crate) right_mode: editor::MdViewMode,
    pub(crate) repo: PathBuf,
}

/// Widgets needed to reload history after Restore or a branch change.
#[derive(Clone)]
pub(crate) struct HistoryReload {
    pub(crate) list: gtk::ListBox,
    pub(crate) stack: gtk::Stack,
    pub(crate) overlay: adw::ToastOverlay,
    pub(crate) header: adw::HeaderBar,
    pub(crate) header_host: gtk::Overlay,
    pub(crate) load_bar: gtk::ProgressBar,
    pub(crate) refusal_toast: Rc<RefCell<Option<adw::Toast>>>,
    #[cfg(test)]
    pub(crate) last_load_toast: Rc<RefCell<Option<adw::Toast>>>,
    pub(crate) path_label: gtk::Label,
    pub(crate) path_button: gtk::ToggleButton,
    pub(crate) path_hint: gtk::Box,
    pub(crate) path_hint_anim: adw::TimedAnimation,
    pub(crate) picker_host: gtk::Overlay,
    pub(crate) picker_panel: gtk::Box,
    pub(crate) picker_scroll: gtk::ScrolledWindow,
    pub(crate) picker_open: Rc<Cell<bool>>,
    /// Keyboard cursor in the overlay list. Overlay `grab_focus` is not
    /// reliable, so arrows must not depend on GTK focus.
    pub(crate) picker_nav_cursor: Rc<Cell<Option<usize>>>,
    pub(crate) picker_typeahead: Rc<RefCell<String>>,
    pub(crate) picker_typeahead_at: Rc<Cell<Option<Instant>>>,
    /// Cached overlay allocation `(x, y, width, height)` in host space.
    /// `get-child-position` must only read this — never `compute_bounds`.
    pub(crate) picker_alloc: Rc<Cell<Option<(i32, i32, i32, i32)>>>,
    pub(crate) picker_target_h: Rc<Cell<i32>>,
    pub(crate) picker_anim: Rc<RefCell<Option<adw::TimedAnimation>>>,
    pub(crate) picker_anim_gen: Rc<Cell<u32>>,
    pub(crate) account_menu: gio::Menu,
    pub(crate) github_sign_in_busy: Rc<Cell<bool>>,
    /// GitHub rejected the saved session. Repository Center shows **Fix sign-in**.
    pub(crate) github_sign_in_repair: Rc<Cell<bool>>,
    /// A token is stored. Signed-in chrome also needs the public login.
    pub(crate) github_token_saved: Rc<Cell<bool>>,
    pub(crate) library_list: gtk::ListBox,
    pub(crate) library_create_button: gtk::Button,
    pub(crate) library_github_button: gtk::Button,
    pub(crate) library_folders: gtk::ListBox,
    pub(crate) library_folders_heading: gtk::Label,
    pub(crate) library_choose: gtk::Button,
    pub(crate) library_empty: gtk::Label,
    pub(crate) library_monitors: Rc<RefCell<Vec<gio::FileMonitor>>>,
    pub(crate) library_hint_debounce: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) library_cache_gen: Rc<Cell<u32>>,
    pub(crate) library_cache_poll: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) library_hints: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>,
    pub(crate) library_session_dots: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>,
    pub(crate) library_github_marks: Rc<RefCell<Vec<(PathBuf, gtk::Image)>>>,
    /// Ctrl+O rows and their Close session buttons. Distinct from the Tools ring.
    pub(crate) library_open_rows: Rc<RefCell<Vec<(PathBuf, adw::ActionRow, gtk::Button)>>>,
    pub(crate) settings: Option<gio::Settings>,
    pub(crate) opened_repo: Rc<RefCell<Option<PathBuf>>>,
    /// Last Files | GitHub | History place per worktree (this window).
    pub(crate) repo_views: Rc<RefCell<HashMap<PathBuf, workdir::RepoView>>>,
    pub(crate) stored: Rc<RefCell<Vec<CommitInfo>>>,
    /// History expanders are a window over `stored`, not 1:1 with it.
    pub(crate) history_ready: Rc<Cell<bool>>,
    /// Status already loaded by `load_history`; consumed by `refresh_changes`.
    pub(crate) pending_status: Rc<RefCell<Option<git::WorktreeStatus>>>,
    pub(crate) expanders: Rc<RefCell<Vec<adw::ExpanderRow>>>,
    /// Commit ids whose expander children were filled (live window only).
    pub(crate) history_filled: Rc<RefCell<HashSet<String>>>,
    /// Half-open stored index window currently instantiated as expanders.
    pub(crate) history_window: Rc<Cell<(usize, usize)>>,
    /// Stored index of the one open accordion commit, if any.
    pub(crate) history_open: Rc<Cell<Option<usize>>>,
    /// Pixels the open commit adds beyond one collapsed row. Zero when shut.
    pub(crate) history_open_extra: Rc<Cell<i32>>,
    pub(crate) history_row_height: Rc<Cell<i32>>,
    pub(crate) history_scroll_bound: Rc<Cell<bool>>,
    pub(crate) history_window_lock: Rc<Cell<bool>>,
    pub(crate) history_tx: std::sync::mpsc::Sender<HistoryPageEvent>,
    pub(crate) history_gen: Rc<Cell<u64>>,
    /// Set when a newer history page, a close, or a switch should stop the walk.
    pub(crate) history_cancel: Rc<RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
    /// History depth for the open linked clone. Hidden for any other repository.
    pub(crate) history_depth: gtk::DropDown,
    /// A depth change is already running for this window.
    pub(crate) history_depth_busy: Rc<Cell<bool>>,
    /// Programmatic dropdown updates must not start a fetch or a confirm.
    pub(crate) history_depth_hold: Rc<Cell<bool>>,
    /// A shorten confirm is open. The dropdown stays on the pending step.
    pub(crate) history_depth_prompt: Rc<Cell<bool>>,
    /// Opens the snapshot calendar for the open linked clone.
    pub(crate) history_snapshot: gtk::Button,
    /// A snapshot checkout is already running.
    pub(crate) history_snapshot_busy: Rc<Cell<bool>>,
    /// The snapshot calendar is open.
    pub(crate) history_snapshot_open: Rc<Cell<bool>>,
    pub(crate) history_exhausted: Rc<Cell<bool>>,
    pub(crate) history_inflight: Rc<Cell<bool>>,
    /// 20ms drain of history pages. Armed only while a page is in flight.
    pub(crate) history_drain: Rc<RefCell<Option<glib::SourceId>>>,
    /// Full commit id to expand once History has loaded it.
    pub(crate) history_reveal_id: Rc<RefCell<Option<String>>>,
    /// True after a reveal already switched to the checked-out branch.
    pub(crate) history_reveal_retried: Rc<Cell<bool>>,
    /// Scroll offset a History rebuild must keep. A jump sets this so the
    /// rebuild does not restore the previous offset and hide the commit.
    pub(crate) history_scroll_pin: Rc<Cell<Option<f64>>>,
    pub(crate) preview: PreviewPane,
    pub(crate) editor: editor::EditorPane,
    pub(crate) selected_file: Rc<RefCell<Option<gtk::ListBoxRow>>>,
    /// Last History keyboard place. Kept after Escape so arrows continue
    /// from here instead of jumping to the first or last commit.
    pub(crate) history_cursor: Rc<Cell<Option<HistoryCursor>>>,
    pub(crate) branches: gtk::DropDown,
    /// Worktree against the last commit, shown to the right of Local branches.
    pub(crate) branch_diff: gtk::Box,
    pub(crate) branch_popover: gtk::Popover,
    pub(crate) branch_review_host: gtk::Box,
    pub(crate) branch_review: Rc<RefCell<Option<git::WorktreeReview>>>,
    /// Branch from the status that installed the title-bar review.
    pub(crate) review_branch: Rc<RefCell<Option<String>>>,
    /// That status was detached. Copy summary says Detached.
    pub(crate) review_detached: Rc<Cell<bool>>,
    pub(crate) selected_branch: Rc<RefCell<Option<String>>>,
    pub(crate) ignore_branch: Rc<Cell<bool>>,
    pub(crate) changes: ChangesPane,
    pub(crate) conflicts: ConflictsPane,
    pub(crate) split: adw::OverlaySplitView,
    pub(crate) tools_split: adw::OverlaySplitView,
    pub(crate) tools_mode: Rc<Cell<ToolsPaneMode>>,
    pub(crate) tools_tabs: adw::TabView,
    pub(crate) tools_park: adw::TabView,
    pub(crate) tools_tab_serial: Rc<Cell<u32>>,
    pub(crate) tools_repo_last: Rc<RefCell<HashMap<PathBuf, u32>>>,
    pub(crate) tools_ignore_tabs: Rc<Cell<bool>>,
    pub(crate) tools_live_pty: Rc<Cell<u32>>,
    pub(crate) new_tools_tab: gio::SimpleAction,
    pub(crate) close_tools_tab: gio::SimpleAction,
    pub(crate) tools_sessions: gtk::Button,
    pub(crate) tools_sessions_menu: gtk::MenuButton,
    pub(crate) tools_sessions_stack: gtk::Stack,
    pub(crate) tools_sessions_list: gtk::ListBox,
    pub(crate) cycle_tools_session: gio::SimpleAction,
    /// Ctrl+= list is open; release Control to switch to the highlighted row.
    pub(crate) tools_session_hold: Rc<Cell<bool>>,
    /// Last-access order of worktrees (index 0 = current), for Switch session.
    pub(crate) tools_session_mru: Rc<RefCell<Vec<PathBuf>>>,
    pub(crate) tools_active: Rc<RefCell<HashSet<u32>>>,
    /// Spawned `$SHELL` pid per Tools tab serial.
    pub(crate) tools_shell_pid: Rc<RefCell<HashMap<u32, i32>>>,
    /// Tab serials whose PTY foreground group is not the shell (command running).
    pub(crate) tools_busy: Rc<RefCell<HashSet<u32>>>,
    pub(crate) tools_busy_tick: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) tools_busy_content: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) tools_output_at: Rc<RefCell<HashMap<u32, Instant>>>,
    pub(crate) tools_fg_sample: Rc<RefCell<HashMap<u32, crate::process::FgSample>>>,
    /// Keep the optional app-success sound alive during playback.
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) app_success_media: Rc<RefCell<Option<gtk::MediaFile>>>,
    pub(crate) tools_toggle: gtk::ToggleButton,
    pub(crate) tools_full: gtk::ToggleButton,
    pub(crate) tools_expanded: Rc<Cell<bool>>,
    pub(crate) toggle_tools: gio::SimpleAction,
    pub(crate) toggle_tools_expanded: gio::SimpleAction,
    pub(crate) ignore_tools: Rc<Cell<bool>>,
    pub(crate) tools_extent_sig: Rc<Cell<u64>>,
    pub(crate) tools_width_tick: Rc<Cell<bool>>,
    /// Animated Tools open has not left the closed rest yet.
    pub(crate) tools_defer_open_rest: Rc<Cell<bool>>,
    pub(crate) tools_clamp_px: Rc<Cell<i32>>,
    pub(crate) tools_wide_room: Rc<Cell<bool>>,
    pub(crate) tools_deployed_width: Rc<Cell<i32>>,
    /// Left and right paths, each pane's Markdown mode, and the repository.
    /// `None` while the pair is on screen.
    pub(crate) compare_collapsed: Rc<RefCell<Option<CompareCollapse>>>,
    pub(crate) open_tools_when_wide: Rc<Cell<bool>>,
    pub(crate) tools_wide_closed_latch: Rc<Cell<bool>>,
    /// Tools mode, slide, latch, and sidebar as they were when search opened.
    pub(crate) repo_search_tools: Rc<RefCell<Option<RepoSearchToolsHold>>>,
    pub(crate) sidebar_stack: gtk::Stack,
    pub(crate) content_host: gtk::Stack,
    pub(crate) sidebar_mode: Rc<Cell<git::SidebarMode>>,
    pub(crate) changes_pending: gtk::Image,
    pub(crate) history_toggle: gtk::ToggleButton,
    pub(crate) toggle_history: gio::SimpleAction,
    pub(crate) show_changes: gio::SimpleAction,
    pub(crate) show_history: gio::SimpleAction,
    pub(crate) show_github: gio::SimpleAction,
    pub(crate) show_files_tab: gio::SimpleAction,
    pub(crate) filter_files: gio::SimpleAction,
    pub(crate) repo_search: gio::SimpleAction,
    pub(crate) show_github_tab: gio::SimpleAction,
    pub(crate) show_history_tab: gio::SimpleAction,
    pub(crate) show_github_account: gio::SimpleAction,
    pub(crate) github_catalog: gio::SimpleAction,
    pub(crate) github_open_repo: gio::SimpleAction,
    pub(crate) github_compare: gio::SimpleAction,
    pub(crate) github_new_pr: gio::SimpleAction,
    pub(crate) github_refresh_repos: gio::SimpleAction,
    /// Ctrl+R / F5. Repository Management status, or Repository Center list plus status.
    pub(crate) github_refresh: gio::SimpleAction,
    pub(crate) github_create_repo: gio::SimpleAction,
    pub(crate) github_refresh_pulls: gio::SimpleAction,
    pub(crate) github_refresh_issues: gio::SimpleAction,
    pub(crate) github_open_pull: gio::SimpleAction,
    pub(crate) github_repos: Rc<RefCell<Vec<github::GithubRemoteRepo>>>,
    pub(crate) github_repos_inflight: Rc<Cell<bool>>,
    pub(crate) github_repos_fetch_gen: Rc<Cell<u64>>,
    pub(crate) github_repos_network_ok: Rc<Cell<bool>>,
    /// One queue owner for this window. Catalog clone and Clone & Archive enqueue here.
    pub(crate) clone_owner: Rc<RefCell<Option<Rc<super::clone_panel::PanelQueue>>>>,
    /// True while the shared clone progress dialog is open.
    pub(crate) clone_progress_open: Rc<Cell<bool>>,
    /// One clone queue for this window. A second Clone panel uses this queue.
    pub(crate) clone_queue: Rc<RefCell<crate::library::clone_queue::CloneQueue>>,
    /// Paths whose clone.json commit is still running. Pull waits on these.
    pub(crate) clone_record_busy: Arc<Mutex<HashSet<PathBuf>>>,
    pub(crate) github_catalog_list: Rc<RefCell<Option<gtk::ListBox>>>,
    pub(crate) github_catalog_empty: Rc<RefCell<Option<gtk::Label>>>,
    pub(crate) github_catalog_pane: Rc<RefCell<Option<GithubCatalogPane>>>,
    pub(crate) github_catalog_dialog: Rc<RefCell<Option<adw::Dialog>>>,
    pub(crate) github_catalog_stack: Rc<RefCell<Option<gtk::Stack>>>,
    pub(crate) github_catalog_footer: Rc<RefCell<Option<adw::ActionRow>>>,
    pub(crate) github_archive_center: Rc<RefCell<Option<super::archive_center::ArchiveCenter>>>,
    /// Ctrl+Shift+O sign-in should turn Preparing GitHub into the catalog.
    pub(crate) github_reveal_catalog_after_warmup: Rc<Cell<bool>>,
    pub(crate) github_catalog_locals: Rc<RefCell<HashMap<String, PathBuf>>>,
    pub(crate) github_catalog_selected: Rc<RefCell<Option<String>>>,
    /// While a catalog refresh rebuilds rows, selection signals must not clear the preview.
    pub(crate) github_catalog_row_quiet: Rc<Cell<bool>>,
    /// Suggested name for the Repository Center create form. Consumed when the local row is painted.
    pub(crate) github_catalog_create_name: Rc<RefCell<Option<String>>>,
    /// Create & Push keeps an existing origin when the GitHub repository was missing.
    pub(crate) github_catalog_create_keep_origin: Rc<Cell<bool>>,
    /// The shared publish dialog is already on screen.
    pub(crate) publish_dialog_open: Rc<Cell<bool>>,
    /// Catalog About editor target (`local` or `owner/name`). Empty when reading.
    pub(crate) github_catalog_about_edit_key: Rc<RefCell<Option<String>>>,
    pub(crate) github_catalog_about: Rc<RefCell<HashMap<String, github::GithubRepoAbout>>>,
    pub(crate) github_catalog_about_fetched: Rc<RefCell<HashSet<String>>>,
    pub(crate) github_catalog_about_gen: Rc<Cell<u64>>,
    pub(crate) github_catalog_about_inflight: Rc<Cell<bool>>,
    pub(crate) github_catalog_about_inflight_slug: Rc<RefCell<Option<String>>>,
    pub(crate) github_catalog_update_gen: Rc<Cell<u64>>,
    /// Paths whose one catalog `ls-remote` already finished.
    pub(crate) github_catalog_sync_checked: Rc<RefCell<HashSet<PathBuf>>>,
    /// Linked clones whose source repository could not be reached.
    pub(crate) github_unreachable_clones: Rc<RefCell<HashSet<PathBuf>>>,
    /// Bumped when Refresh supersedes an in-flight catalog `ls-remote`.
    pub(crate) github_catalog_sync_gen: Rc<Cell<u64>>,
    /// Worktree whose catalog `ls-remote` is running. One at a time.
    pub(crate) github_catalog_sync_inflight: Rc<RefCell<Option<PathBuf>>>,
    /// Set when that in-flight count should stop.
    pub(crate) github_catalog_sync_cancel:
        Rc<RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
    /// Latest viewed path waiting for the in-flight check to finish.
    pub(crate) github_catalog_sync_pending: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) github_catalog_sync_facts: Rc<RefCell<HashMap<PathBuf, git::CatalogSyncFacts>>>,
    /// Repository Center row status slots, keyed by worktree path.
    pub(crate) center_row_status: Rc<RefCell<Vec<super::center_row_status::CenterRowRecord>>>,
    /// Bumped when the Center list is rebuilt or closed, so a late pass is dropped.
    pub(crate) center_row_status_gen: Rc<Cell<u64>>,
    /// Poll that applies one background status pass.
    pub(crate) center_row_status_poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// Pending Center row focus. Removed when the Center closes.
    pub(crate) github_catalog_focus_idle: Rc<RefCell<Option<glib::SourceId>>>,
    /// Sync classify filled by the catalog check. Center paint reads this and does not open git.
    pub(crate) github_catalog_panel_cache:
        Rc<RefCell<HashMap<PathBuf, super::center_panel::CatalogPanelSnapshot>>>,
    pub(crate) github_catalog_primary: Rc<RefCell<github::GithubCatalogPrimary>>,
    pub(crate) github_catalog_refresh_pulse: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) github_pulls: Rc<RefCell<Vec<github::GithubPull>>>,
    pub(crate) github_pulls_loaded: Rc<Cell<bool>>,
    pub(crate) github_pulls_repo: Rc<RefCell<Option<String>>>,
    pub(crate) github_selected_pull: Rc<RefCell<Option<github::GithubPull>>>,
    pub(crate) github_issues: Rc<RefCell<Vec<github::GithubIssue>>>,
    pub(crate) github_issues_loaded: Rc<Cell<bool>>,
    pub(crate) github_issues_repo: Rc<RefCell<Option<String>>>,
    pub(crate) github_selected_issue: Rc<RefCell<Option<github::GithubIssue>>>,
    pub(crate) github_about: Rc<RefCell<Option<github::GithubRepoAbout>>>,
    pub(crate) github_about_loaded: Rc<Cell<bool>>,
    pub(crate) github_about_fetched: Rc<Cell<bool>>,
    pub(crate) github_about_inflight: Rc<Cell<bool>>,
    pub(crate) github_about_fetch_gen: Rc<Cell<u64>>,
    pub(crate) github_about_repo: Rc<RefCell<Option<String>>>,
    pub(crate) github_about_bound: Rc<Cell<bool>>,
    pub(crate) github_home: GitHubHomePane,
    /// Set when Enter on the History switcher opens History so the next
    /// Down selects the first commit instead of continuing a leftover cursor.
    pub(crate) history_nav_fresh: Rc<Cell<bool>>,
    pub(crate) commit_action: gio::SimpleAction,
    pub(crate) stage_all_action: gio::SimpleAction,
    pub(crate) unstage_all_action: gio::SimpleAction,
    pub(crate) fetch: gio::SimpleAction,
    pub(crate) push: gio::SimpleAction,
    /// One pulse while any repository is pulling, pushing, or being created.
    pub(crate) push_pulse: Rc<RefCell<Option<glib::SourceId>>>,
    /// Pull, Push, Create & Push, and Archive, keyed by repository path.
    pub(crate) repo_busy: super::repo_busy::RepoBusy,
    /// Create & Push upload popup. Absent for an ordinary push.
    pub(crate) create_push_popup: Rc<RefCell<Option<CreatePushPopup>>>,
    pub(crate) close_repository: gio::SimpleAction,
    pub(crate) export_repository: gio::SimpleAction,
    /// True while an export pack is running or the size-gate dialog is open.
    pub(crate) export_busy: Rc<Cell<bool>>,
    /// True while Archived Repositories is unpacking a zip. Export uses `export_busy` alone.
    pub(crate) restore_busy: Rc<Cell<bool>>,
    /// Folder written by the last successful restore. Open uses this path.
    pub(crate) restored_folder: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) archives_action: gio::SimpleAction,
    pub(crate) archive_action: gio::SimpleAction,
    pub(crate) archive_close_action: gio::SimpleAction,
    pub(crate) delete_repository: gio::SimpleAction,
    /// Clean… on the card menu. Enabled with Delete Repository….
    pub(crate) clean_repository: gio::SimpleAction,
    pub(crate) archive_state: Rc<Cell<crate::pack::manifest::ArchiveFreshness>>,
    pub(crate) archive_freshness_gen: Rc<Cell<u64>>,
    pub(crate) archive_freshness_inflight: Rc<Cell<bool>>,
    pub(crate) archive_freshness_pending: Rc<Cell<bool>>,
    /// True only while Archive, Update Archive, or an automatic archive write runs.
    pub(crate) archive_writing: Rc<Cell<bool>>,
    /// Quit and shutdown clear this and write nothing.
    pub(crate) archive_quit: Arc<AtomicBool>,
    /// Set when this close may destroy the window.
    pub(crate) close_approved: Rc<Cell<bool>>,
    /// Set while the close problems dialog is open.
    pub(crate) close_pending: Rc<Cell<bool>>,
    /// Per-repository push debounce deadlines.
    pub(crate) archive_push_due: Rc<RefCell<BTreeMap<PathBuf, Instant>>>,
    pub(crate) archive_push_timer: Rc<RefCell<Option<glib::SourceId>>>,
    pub(crate) archive_idle_timer: Rc<RefCell<Option<glib::SourceId>>>,
    /// A push auto-update waited because a pack was already running.
    pub(crate) archive_push_held: Rc<Cell<bool>>,
    /// An idle auto-update waited because a pack was already running.
    pub(crate) archive_idle_held: Rc<Cell<bool>>,
    pub(crate) save_file: gio::SimpleAction,
    pub(crate) undo: gio::SimpleAction,
    pub(crate) redo: gio::SimpleAction,
    pub(crate) monitors: Rc<RefCell<Vec<gio::FileMonitor>>>,
    /// Open worktree folders. The key is relative to the worktree. Empty is the root.
    /// A folder stays here while it is expanded. The cap does not remove it.
    pub(crate) worktree_watches: Rc<RefCell<HashMap<PathBuf, gio::FileMonitor>>>,
    /// The open-folder cap has already been logged for this repository.
    pub(crate) worktree_watch_capped: Rc<Cell<bool>>,
    pub(crate) debounce: Rc<RefCell<Option<glib::SourceId>>>,
    /// Worktree file saves. Separate from the `.git` refresh timer.
    pub(crate) files_debounce: Rc<RefCell<Option<glib::SourceId>>>,
    /// Paths seen during the current Files refresh wait. One moment can hold
    /// more than the latest path.
    pub(crate) files_pending: Rc<RefCell<Vec<PathBuf>>>,
    /// Global excludes directory monitors. The folders stay inside the watch.
    pub(crate) excludes_watch:
        Rc<RefCell<Option<crate::host::linux::common::worktree::excludes_watch::ExcludesWatch>>>,
    /// The excludes watch reported a change. The path stays in the watch.
    pub(crate) excludes_rules_pending: Rc<Cell<bool>>,
    pub(crate) refreshing: Rc<Cell<bool>>,
    pub(crate) refresh_pending: Rc<Cell<bool>>,
    /// One background status read. The timer and file watches share it.
    pub(crate) status_inflight: Rc<Cell<bool>>,
    /// Generation that owns [`Self::status_inflight`]. A newer read does not
    /// lose that flag when an older read finishes.
    pub(crate) status_inflight_gen: Rc<Cell<u64>>,
    /// A tick or a watch arrived while a read or a git operation was running.
    pub(crate) status_pending: Rc<Cell<bool>>,
    /// Bumped when a read starts and when a direct refresh paints.
    pub(crate) status_gen: Rc<Cell<u64>>,
    /// Last painted status. The Changes list stays when this still matches.
    pub(crate) status_fingerprint: Rc<Cell<u64>>,
    pub(crate) status_fingerprint_set: Rc<Cell<bool>>,
    /// Interval timer. Absent while the window is minimised or hidden.
    pub(crate) status_poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// Applies the worker result. One at a time.
    pub(crate) status_apply_poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// This window's status-read counter. Other tests cannot move it.
    #[cfg(test)]
    pub(crate) status_gate: Arc<StatusGate>,
    /// Files dimming snapshot. Swapped in one assignment. A paint clones the
    /// `Rc` and does not keep this cell borrowed while rows fill.
    pub(crate) ignore_set: Rc<RefCell<Option<Rc<crate::worktree::ignore::IgnoreSet>>>>,
    /// `path()` and `commondir()`, stored when the repository opens.
    pub(crate) git_dirs: Rc<RefCell<Option<OpenedGitDirs>>>,
    /// Latest git excludes lookup. A newer open or config change bumps this.
    pub(crate) git_excludes_gen: Rc<Cell<u64>>,
    /// Answer for [`Self::git_excludes_gen`] and the open repository. Empty until the worker finishes.
    pub(crate) git_excludes: Rc<RefCell<Option<crate::worktree::ignore::GitExcludesAnswer>>>,
    /// Poll that applies the worker answer. Replaced when a newer lookup starts.
    pub(crate) git_excludes_poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// Short wait before a config change starts another excludes lookup.
    pub(crate) git_config_debounce: Rc<RefCell<Option<glib::SourceId>>>,
}

/// Git directory and common git directory for the open repository.
#[derive(Clone, Debug)]
pub(crate) struct OpenedGitDirs {
    pub(crate) git: PathBuf,
    pub(crate) common: PathBuf,
}

/// Simple Create & Push upload popup.
pub(crate) struct CreatePushPopup {
    pub(crate) dialog: adw::Dialog,
    pub(crate) bar: gtk::ProgressBar,
    pub(crate) status: gtk::Label,
    pub(crate) eta: gtk::Label,
    pub(crate) started: Instant,
    /// Set when the user closes the window or presses Cancel.
    pub(crate) cancel: std::sync::Arc<std::sync::atomic::AtomicBool>,
}

/// Ctrl+Shift+O catalog marketplace preview (About + Open/Pull/Clone).
#[derive(Clone)]
pub(crate) struct GithubCatalogPane {
    pub(crate) title: gtk::Label,
    /// GitHub mark for a listed repository. Git Manager icon for a local one.
    /// Custom `icon.svg` when that file is valid. Click runs **Change icon**.
    pub(crate) logo: gtk::Image,
    /// Click target around [`Self::logo`]. The action is set only for a cloned row.
    /// Clearing it keeps the emblem fully drawn and not clickable.
    pub(crate) logo_button: gtk::Button,
    /// **Change icon** and **Icon info**. Cloned rows only.
    pub(crate) icon_menu: gtk::MenuButton,
    pub(crate) subtitle: gtk::Label,
    pub(crate) about: gtk::TextView,
    pub(crate) about_edit: gtk::Button,
    pub(crate) about_cancel: gtk::Button,
    pub(crate) about_source_info: gtk::MenuButton,
    pub(crate) about_spin: gtk::Spinner,
    pub(crate) stars: gtk::Label,
    pub(crate) watching: gtk::Label,
    pub(crate) forks: gtk::Label,
    /// Shared action area. The same chrome as Repository Management.
    pub(crate) panel: super::repo_panel::RepoPanelChrome,
    /// **Open now**. One row, the active repository, or hidden when nothing is open.
    pub(crate) open_box: gtk::Box,
    pub(crate) open_list: gtk::ListBox,
    /// **On GitHub**. Hidden while signed out. Owner sections live in [`Self::owner_host`].
    pub(crate) github_box: gtk::Box,
    /// One heading and list per repository owner. The signed-in account is first.
    pub(crate) owner_host: gtk::Box,
    pub(crate) owner_lists: Rc<RefCell<Vec<gtk::ListBox>>>,
    /// **Clone from GitHub**. Linked clones in the projects folder, excluding the open one.
    pub(crate) clone_list: gtk::ListBox,
    pub(crate) clone_empty: gtk::Label,
    pub(crate) clone_group_button: gtk::Button,
    /// **Local Repositories**. Unlinked projects-folder worktrees, excluding the open one.
    pub(crate) local_box: gtk::Box,
    pub(crate) local_list: gtk::ListBox,
    pub(crate) refresh: gtk::Button,
    pub(crate) refresh_icon: gtk::Image,
    pub(crate) refresh_spin: gtk::Spinner,
    pub(crate) clone_header_label: gtk::Label,
    /// Beside Clone. Visible while `github_sign_in_repair` is set.
    pub(crate) fix_sign_in: gtk::Button,
    /// Header search, fixed at the right beside the window controls.
    /// Inactive on Archived Repositories.
    pub(crate) search: gtk::SearchEntry,
    /// Query text and the scores computed on the last change.
    pub(crate) search_state: super::center_search::SearchState,
    /// Archived matches. Hidden until the query has a word.
    pub(crate) archive_box: gtk::Box,
    pub(crate) archive_list: gtk::ListBox,
    /// Shown in the list when the query matches nothing.
    pub(crate) search_empty: gtk::Label,
    /// Archive icon of the selected clone. The slot stays when the button hides.
    pub(crate) freshness: super::archive_freshness::ArchiveStateButton,
    /// Last resolved freshness for one catalog worktree. Offers read this.
    pub(crate) stored_freshness:
        Rc<RefCell<Option<(PathBuf, crate::pack::manifest::ArchiveFreshness)>>>,
    /// Archive rows of this card's archive icon.
    pub(crate) archive_menu: super::card_archive_menu::CardArchiveMenu,
}

/// GitHub workspace home: local login + remotes + browser Open/Compare/PR + clone list.
#[derive(Clone)]
pub(crate) struct GitHubHomePane {
    pub(crate) content: adw::StatusPage,
    /// Parked GitHub-section sidebar (nav-v1). Not on the live stack.
    #[allow(dead_code)]
    pub(crate) sidebar: gtk::Box,
    /// GitHub-tab username slide-down (sign-in identity). Later features land here.
    #[allow(dead_code)] // GTK hold: packed child; rustc does not count field reads
    pub(crate) account_page: gtk::Box,
    pub(crate) account_scroll: gtk::ScrolledWindow,
    /// Open repository name. Same title slot as the Repository Center card.
    pub(crate) account_title: gtk::Label,
    /// GitHub mark when the open worktree is on GitHub. Git Manager icon otherwise.
    /// Custom `icon.svg` when that file is valid.
    pub(crate) account_logo: gtk::Image,
    /// Click runs **Change icon** for the open worktree.
    #[allow(dead_code)] // GTK hold: packed child; rustc does not count field reads
    pub(crate) account_logo_button: gtk::Button,
    /// ⋯ on the open repository. Show in Files takes the repository name.
    pub(crate) account_icon_menu: gtk::MenuButton,
    /// Archive icon of the open worktree, on the kind row.
    pub(crate) account_freshness: super::archive_freshness::ArchiveStateButton,
    /// Last resolved freshness for the open worktree. Offers read this.
    pub(crate) stored_freshness:
        Rc<RefCell<Option<(PathBuf, crate::pack::manifest::ArchiveFreshness)>>>,
    /// Archive rows of this card's archive icon.
    pub(crate) account_archive_menu: super::card_archive_menu::CardArchiveMenu,
    pub(crate) panel: super::repo_panel::RepoPanelChrome,
    pub(crate) about_spin: gtk::Spinner,
    pub(crate) publish_push: gtk::Button,
    /// Same spinner as [`Self::panel`]. Kept so a push overlay can find it.
    #[allow(dead_code)]
    pub(crate) check_spin: gtk::Spinner,
    /// Last `ls-remote` classify for the open worktree (account primary).
    pub(crate) sync_catalog_need: Rc<RefCell<Option<(PathBuf, git::CatalogUpdateNeed)>>>,
    pub(crate) sync_check_gen: Rc<Cell<u64>>,
    pub(crate) sync_check_inflight: Rc<Cell<bool>>,
    /// Set when the open repository's pull count should stop.
    pub(crate) sync_check_cancel:
        Rc<RefCell<Option<std::sync::Arc<std::sync::atomic::AtomicBool>>>>,
    pub(crate) sync_checked_path: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) publish_progress: gtk::ProgressBar,
    pub(crate) about_box: gtk::Box,
    /// Local Repository, or Public/Private · On device, above About.
    pub(crate) repo_kind: gtk::Label,
    pub(crate) about_text: gtk::TextView,
    pub(crate) about_edit: gtk::Button,
    pub(crate) about_cancel: gtk::Button,
    pub(crate) about_source_info: gtk::MenuButton,
    pub(crate) about_stars: gtk::Label,
    pub(crate) about_watching: gtk::Label,
    pub(crate) about_forks: gtk::Label,
    pub(crate) sign_in: gtk::Button,
    /// In-card sign-in. The painter shows it when the account is signed out.
    #[allow(dead_code)]
    pub(crate) cover_sign_in: gtk::Button,
    pub(crate) login_label: gtk::Label,
    pub(crate) repo_label: gtk::Label,
    pub(crate) open_repo: gtk::Button,
    pub(crate) compare: gtk::Button,
    pub(crate) new_pr: gtk::Button,
    pub(crate) refresh_repos: gtk::Button,
    pub(crate) create_repo: gtk::Button,
    pub(crate) repos_heading: gtk::Label,
    pub(crate) repos_empty: gtk::Label,
    pub(crate) repos_list: gtk::ListBox,
    pub(crate) refresh_pulls: gtk::Button,
    pub(crate) open_pull: gtk::Button,
    pub(crate) pulls_heading: gtk::Button,
    pub(crate) pulls_empty: gtk::Label,
    pub(crate) pulls_list: gtk::ListBox,
    pub(crate) refresh_issues: gtk::Button,
    pub(crate) issues_heading: gtk::Button,
    pub(crate) issues_empty: gtk::Label,
    pub(crate) issues_list: gtk::ListBox,
}

/// Selected GitHub-tab conflict path. The preview holds the compare and Result.
#[derive(Clone)]
pub(crate) struct ConflictsPane {
    pub(crate) current: Rc<RefCell<Option<String>>>,
    /// Marker block the next Use local / Use pull / Use both rewrites.
    pub(crate) region: Rc<Cell<usize>>,
    pub(crate) binary: Rc<Cell<bool>>,
    pub(crate) local: Rc<RefCell<String>>,
    pub(crate) pull: Rc<RefCell<String>>,
    /// Worktree text the Result pane was opened with, markers included.
    pub(crate) source: Rc<RefCell<String>>,
    /// One entry per marker block, or one entry for a file with none.
    pub(crate) choices: Rc<RefCell<Vec<Option<git::ConflictRegionChoice>>>>,
    /// Paths staged with **Use both**. The merge note stays while one is still staged.
    pub(crate) use_both_paths: Rc<RefCell<HashSet<String>>>,
}

/// Pending Unstash A/B review of diverging paths.
#[derive(Clone, Debug)]
pub(crate) struct StashReview {
    pub(crate) index: usize,
    pub(crate) current: Option<git::StashPathPreview>,
    pub(crate) remaining: Vec<git::StashPathPreview>,
    pub(crate) done: std::collections::HashMap<String, git::KeepSide>,
    pub(crate) armed: bool,
}

/// One selected GitHub or Stashed files row.
#[derive(Clone, Debug, Eq, PartialEq)]
pub(crate) enum ChangePick {
    File { path: String, side: git::StatusSide },
    Stash { index: usize, path: String },
}

/// Files-list scroll place across a folder rebuild.
/// `scroll-to-focus` stays off while `armed` so a replaced row cannot jump to the top.
#[derive(Debug)]
pub(crate) struct TreeScrollHold {
    pub(crate) saved: Cell<f64>,
    pub(crate) armed: Cell<bool>,
    /// Row to bring on screen after a reveal. Wins over `saved` while set.
    pub(crate) reveal: Cell<Option<i32>>,
    pub(crate) applying: Cell<bool>,
    pub(crate) bound: Cell<bool>,
    pub(crate) settle_queued: Cell<bool>,
}

impl TreeScrollHold {
    pub(crate) fn new() -> Self {
        Self {
            saved: Cell::new(0.0),
            armed: Cell::new(false),
            reveal: Cell::new(None),
            applying: Cell::new(false),
            bound: Cell::new(false),
            settle_queued: Cell::new(false),
        }
    }
}

/// One stored Changes file. The list paints only the visible window of these.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ChangeFileRow {
    pub(crate) path: String,
    pub(crate) kind: git::StatusKind,
}

/// Full Unstaged, Staged, and Conflicts lists, plus the indexes currently painted.
#[derive(Clone, Debug, Default)]
pub(crate) struct ChangeRowModels {
    pub(crate) unstaged: Vec<ChangeFileRow>,
    pub(crate) staged: Vec<ChangeFileRow>,
    pub(crate) conflicts: Vec<ChangeFileRow>,
    pub(crate) unstaged_range: (usize, usize),
    pub(crate) staged_range: (usize, usize),
    pub(crate) conflict_range: (usize, usize),
}

/// Changes mode: status lists + commit composer.
#[derive(Clone)]
pub(crate) struct ChangesPane {
    pub(crate) stack: gtk::Stack,
    pub(crate) lists: adw::ToolbarView,
    pub(crate) unstaged: gtk::ListBox,
    pub(crate) staged: gtk::ListBox,
    pub(crate) conflicts: gtk::ListBox,
    pub(crate) stashes: gtk::ListBox,
    pub(crate) unstaged_wrap: gtk::Box,
    pub(crate) staged_wrap: gtk::Box,
    pub(crate) conflicts_wrap: gtk::Box,
    /// One line in place of Unstaged and Staged while conflicts are open.
    pub(crate) pending_wrap: gtk::Box,
    pub(crate) pending_label: gtk::Label,
    #[allow(dead_code)] // GTK hold: packed child; rustc does not count field reads
    pub(crate) stash_wrap: gtk::Box,
    pub(crate) stash_save: gtk::Button,
    pub(crate) stash_pop_all: gtk::Button,
    pub(crate) discard_all: gtk::Button,
    pub(crate) stash_bound: Rc<Cell<bool>>,
    pub(crate) stash_files: gtk::ToggleButton,
    pub(crate) stash_files_clean: gtk::ToggleButton,
    pub(crate) stash_files_count: gtk::Label,
    pub(crate) stash_files_count_clean: gtk::Label,
    pub(crate) stash_files_stack: gtk::Stack,
    pub(crate) github_cover_stack: gtk::Stack,
    pub(crate) stash_files_open: Rc<Cell<bool>>,
    pub(crate) stash_files_bound: Rc<Cell<bool>>,
    pub(crate) stash_files_syncing: Rc<Cell<bool>>,
    pub(crate) stash_current: Rc<RefCell<Option<(usize, String)>>>,
    /// Last painted stash file listing `(index, path, message)`. Skip ListBox rebuild when equal.
    pub(crate) stash_listing: Rc<RefCell<Vec<(usize, String, String)>>>,
    pub(crate) stash_review: Rc<RefCell<Option<StashReview>>>,
    pub(crate) stash_review_continue: Rc<Cell<bool>>,
    pub(crate) stash_compare_bound: Rc<Cell<bool>>,
    pub(crate) undo_commit: gtk::Button,
    pub(crate) undo_commit_clean: gtk::Button,
    /// Account page was opened because the GitHub tab has no pending changes.
    pub(crate) github_account_auto: Rc<Cell<bool>>,
    pub(crate) undo_bar: gtk::Box,
    pub(crate) publish_bar: gtk::Box,
    /// Packed on `publish_bar`. `win.show-github-account` handles the click.
    #[allow(dead_code)]
    pub(crate) github_account: gtk::Button,
    /// Dropdown arrow on **Repository Management**. Down closed, up open.
    pub(crate) github_account_arrow: gtk::Image,
    /// Refresh icon to the right of **Repository Management**. Visible while open.
    pub(crate) github_account_refresh: gtk::Button,
    pub(crate) github_account_open: Rc<Cell<bool>>,
    pub(crate) github_account_bound: Rc<Cell<bool>>,
    pub(crate) undo_bound: Rc<Cell<bool>>,
    pub(crate) composer: gtk::Box,
    /// Caution line above the commit fields while conflicts remain.
    pub(crate) composer_notice: gtk::Box,
    pub(crate) subject: gtk::TextView,
    /// Gray suggestion over an empty subject. Not buffer text.
    pub(crate) subject_placeholder: gtk::Label,
    /// Add or edit icon for the subject suggestion.
    pub(crate) subject_suggest: gtk::Button,
    pub(crate) body: gtk::TextView,
    /// Gray suggestion over an empty comment. Not buffer text.
    pub(crate) comment_placeholder: gtk::Label,
    /// Add or edit icon for the comment suggestion.
    pub(crate) comment_suggest: gtk::Button,
    /// Comment scroller. Taller while a gray suggestion is showing.
    pub(crate) comment_scroll: gtk::ScrolledWindow,
    pub(crate) commit: gtk::Button,
    pub(crate) last: Rc<RefCell<Option<git::WorktreeStatus>>>,
    pub(crate) current: Rc<RefCell<Option<(String, git::StatusSide)>>>,
    pub(crate) change_picks: Rc<RefCell<Vec<ChangePick>>>,
    pub(crate) change_menu: gtk::PopoverMenu,
    pub(crate) change_menu_bound: Rc<Cell<bool>>,
    /// Last Changes keyboard place. Kept after Escape so arrows continue
    /// from here instead of jumping to the first or last file.
    pub(crate) cursor: Rc<RefCell<Option<(String, git::StatusSide)>>>,
    pub(crate) tab: Rc<Cell<workdir::RepoTab>>,
    pub(crate) tab_user: Rc<Cell<bool>>,
    pub(crate) ignore_tab: Rc<Cell<bool>>,
    pub(crate) inner: gtk::Stack,
    pub(crate) files: gtk::ListBox,
    /// Centered on the file list when that list has no rows and the filter is clear.
    pub(crate) files_empty: gtk::Box,
    pub(crate) tab_files: gtk::ToggleButton,
    pub(crate) tab_commits: gtk::ToggleButton,
    pub(crate) tab_history: gtk::ToggleButton,
    pub(crate) tab_bar: gtk::Box,
    pub(crate) files_page: gtk::Box,
    /// File tree or search parameters. The stack sizes to the visible child.
    pub(crate) repo_search_cover: gtk::Stack,
    pub(crate) new_file: gtk::Button,
    pub(crate) new_folder: gtk::Button,
    pub(crate) delete_file: gtk::Button,
    /// Repository search for the Files list. The trash button is not on this bar.
    pub(crate) repo_tree_sync: gtk::ToggleButton,
    pub(crate) tree_paste: gio::SimpleAction,
    pub(crate) tree_menu_new_file: gio::SimpleAction,
    pub(crate) tree_menu_new_folder: gio::SimpleAction,
    pub(crate) tree_menu_tracking: gio::SimpleAction,
    pub(crate) tree_menu: gtk::PopoverMenu,
    /// Row under the pointer when the Files context menu opened (`None` for empty space or after non-menu actions).
    pub(crate) tree_menu_rel: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) expanded: Rc<RefCell<HashSet<PathBuf>>>,
    pub(crate) tree_cursor: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) tree_current: Rc<RefCell<Option<PathBuf>>>,
    /// Last plain file click. A second click soon after asks the OS app.
    /// The first click replaces the row, so the gesture's press count does not.
    pub(crate) tree_open_click: Rc<RefCell<Option<(PathBuf, Instant)>>>,
    pub(crate) tree_picks: Rc<RefCell<Vec<PathBuf>>>,
    /// Environment folders remembered for this open repository.
    pub(crate) venv_cache: Rc<RefCell<workdir::VenvCache>>,
    /// Right file whose Files row is dimmed because it is tucked. `None` when both are showing.
    pub(crate) tucked_dim: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) tree_rows: Rc<RefCell<Vec<workdir::VisibleRow>>>,
    /// Paths in the linked source snapshot, with the base commit they came from.
    /// A Files repaint keeps this while the base is unchanged so it does not
    /// open the repository again during the source reachability check.
    pub(crate) tree_source_paths: Rc<RefCell<Option<std::collections::BTreeSet<String>>>>,
    pub(crate) tree_source_base: Rc<RefCell<Option<git2::Oid>>>,
    /// Typed name prefix for Files-list letter navigation. Cleared after one second.
    pub(crate) tree_typeahead: Rc<RefCell<String>>,
    pub(crate) tree_typeahead_at: Rc<Cell<Option<Instant>>>,
    /// Vertical place of the Files list. Folder open must not send it to the top.
    pub(crate) tree_scroll: Rc<TreeScrollHold>,
    pub(crate) tree_filter: gtk::SearchEntry,
    pub(crate) tree_index: Rc<RefCell<Vec<PathBuf>>>,
    pub(crate) tree_index_ready: Rc<Cell<bool>>,
    pub(crate) tree_index_inflight: Rc<Cell<bool>>,
    pub(crate) tree_index_gen: Rc<Cell<u64>>,
    pub(crate) tree_filter_queued: Rc<Cell<bool>>,
    /// The Files box shares the repository name and the tree uses that search.
    pub(crate) repo_tree_linked: Rc<Cell<bool>>,
    /// Files paths that stay visible while Repository search is linked.
    /// `None` shows every row already built.
    pub(crate) files_link_keep: Rc<RefCell<Option<HashSet<PathBuf>>>>,
    /// The Files list filter is installed once.
    pub(crate) files_link_filter_on: Rc<Cell<bool>>,
    /// Set while one name box is copying its text into the other.
    pub(crate) repo_name_echo: Rc<Cell<bool>>,
    /// Set while the Files control is being pressed to match the open search page.
    pub(crate) repo_sync_hold: Rc<Cell<bool>>,
    pub(crate) clipboard: Rc<RefCell<Vec<PathBuf>>>,
    /// The next clipboard `changed` signal was caused by Copy inside this app.
    pub(crate) clip_from_app: Rc<Cell<bool>>,
    /// Files deletes that went to the trash, newest last.
    /// Ctrl+Z restores one batch while the Files list has the keyboard.
    pub(crate) files_delete_undo: Rc<RefCell<Vec<Vec<workdir::TrashedItem>>>>,
    /// Worktree-relative path of an active in-tree drag (`None` when idle).
    pub(crate) tree_drag_source: Rc<RefCell<Option<PathBuf>>>,
    /// True after Escape cancels the active drag. Hovering a row does not.
    pub(crate) tree_drag_cancelled: Rc<Cell<bool>>,
    /// Bumps when the folder count starts or the selection or repository changes.
    pub(crate) folder_tally_gen: Rc<Cell<u64>>,
    /// Folder whose count is loading or showing. `None` after the selection leaves it.
    pub(crate) folder_tally_rel: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) folder_tally_repo: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) folder_tally_child: Rc<RefCell<Option<gio::Subprocess>>>,
    /// Summary paths when the selection is not exactly one folder.
    pub(crate) file_size_rels: Rc<RefCell<Vec<PathBuf>>>,
    /// Last tally for one repository and path list. Properties reads this.
    pub(crate) selection_tally: Rc<RefCell<Option<SelectionTallyCache>>>,
    /// Bumps when Properties closes so a late tally cannot fill the next dialog.
    pub(crate) properties_tally_gen: Rc<Cell<u64>>,
    /// Text rows while Properties is open.
    pub(crate) properties_text: Rc<RefCell<Option<PropertiesText>>>,
    /// Bumps when a repository walk starts or the repository changes.
    pub(crate) repo_tally_gen: Rc<Cell<u64>>,
    /// Worktree whose repository walk is running.
    pub(crate) repo_tally_repo: Rc<RefCell<Option<PathBuf>>>,
    pub(crate) repo_tally_child: Rc<RefCell<Option<gio::Subprocess>>>,
    /// Last repository report. Kept until the file tree changes.
    pub(crate) repo_tally_cache: Rc<RefCell<Option<(PathBuf, workdir::RepoTally)>>>,
    /// Name typed into the repository file list. Empty lists every match.
    pub(crate) repo_find_name: Rc<RefCell<String>>,
    /// Selected line bound. The other line number waits.
    pub(crate) repo_find_line_kind: Rc<Cell<workdir::RepoLineKind>>,
    /// Line length remembered for that kind. Zero adds no bound.
    pub(crate) repo_find_longest: Rc<Cell<u64>>,
    /// Line count remembered for that kind. Zero adds no bound.
    pub(crate) repo_find_lines: Rc<Cell<u64>>,
    /// Selected size bound. The other size number waits.
    pub(crate) repo_find_size_kind: Rc<Cell<workdir::RepoSizeKind>>,
    /// Minimum file size in bytes. Zero hides nothing.
    pub(crate) repo_find_min_bytes: Rc<Cell<u64>>,
    /// Minimum character count. Zero hides nothing.
    pub(crate) repo_find_min_characters: Rc<Cell<u64>>,
    /// Order of the repository file list.
    pub(crate) repo_find_sort: Rc<Cell<workdir::RepoFindSort>>,
    /// Sort replaced when Deep search gained terms. Session only.
    pub(crate) repo_find_deep_sort: Rc<Cell<Option<workdir::RepoFindSort>>>,
    /// True after this Deep search has already remembered a sort.
    pub(crate) repo_find_deep_latched: Rc<Cell<bool>>,
    /// Sort replaced when From or To first became complete. Session only.
    pub(crate) repo_find_date_sort: Rc<Cell<Option<workdir::RepoFindSort>>>,
    /// Search controls, built the first time Repository search opens.
    pub(crate) repo_search_widgets: Rc<RefCell<Option<RepoSearchWidgets>>>,
    /// Filtered rows. The list builds only the visible window.
    pub(crate) repo_find_hits: Rc<RefCell<Vec<workdir::RepoFileRow>>>,
    pub(crate) repo_find_window: Rc<Cell<(usize, usize)>>,
    pub(crate) repo_find_window_lock: Rc<Cell<bool>>,
    /// Path of the selected search row. Survives a window rebuild.
    pub(crate) repo_find_selected: Rc<RefCell<String>>,
    pub(crate) repo_find_scroll_bound: Rc<Cell<bool>>,
    pub(crate) repo_find_row_px: Rc<Cell<i32>>,
    /// Inclusive modified range, as typed `YYYY-MM-DD`. Empty does not limit.
    pub(crate) repo_find_from: Rc<RefCell<String>>,
    pub(crate) repo_find_to: Rc<RefCell<String>>,
    /// Deep-search text. Spaces separate terms.
    pub(crate) repo_find_deep: Rc<RefCell<String>>,
    /// Bumps on each key so an older pause does not search.
    pub(crate) repo_find_type_gen: Rc<Cell<u64>>,
    pub(crate) repo_deep_gen: Rc<Cell<u64>>,
    pub(crate) repo_deep_child: Rc<RefCell<Option<gtk::gio::Subprocess>>>,
    /// `None` until a deep search finishes. An empty map matches nothing.
    pub(crate) repo_deep_hits: Rc<RefCell<Option<HashMap<String, u64>>>>,
    /// Shown when a repository walk is still running after one second.
    pub(crate) repo_load_dialog: Rc<RefCell<Option<adw::Dialog>>>,
    /// Every uncommitted path. Widgets exist only for the visible window.
    pub(crate) change_rows: Rc<RefCell<ChangeRowModels>>,
    /// Ignores scroll events caused by rebuilding that window.
    pub(crate) change_window_lock: Rc<Cell<bool>>,
    pub(crate) change_scroll_bound: Rc<Cell<bool>>,
    /// Measured file-row height. Spacers use this so the scrollbar matches the list.
    pub(crate) change_row_px: Rc<Cell<i32>>,
    /// Bumps on each window rebuild so a late scroll restore cannot jump backward.
    pub(crate) change_scroll_gen: Rc<Cell<u64>>,
    /// Added and removed lines for painted Unstaged and Staged rows.
    pub(crate) line_stats: Rc<RefCell<HashMap<(String, git::StatusSide), (u32, u32)>>>,
    /// Drops a line-count result that started before the latest status.
    pub(crate) line_stat_gen: Rc<Cell<u64>>,
    pub(crate) line_stat_poll: Rc<RefCell<Option<glib::SourceId>>>,
    /// One Files zip. The row stays gray until this is cleared.
    pub(crate) compress: Rc<RefCell<Option<crate::host::linux::common::ui::compress_job::Live>>>,
}
