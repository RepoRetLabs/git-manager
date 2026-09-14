//! preview host helpers for the window shell.

use std::cell::{Cell, RefCell};
use std::path::{Component, Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{
    AdjustmentExt, ButtonExt, Cast, CheckButtonExt, ListItemExt, ObjectExt, PopoverExt,
    SettingsExt, TextBufferExt, TextTagExt, TextViewExt, WidgetExt,
};
use sourceview5::prelude::BufferExt;

use super::*;
use crate::editor;
use crate::git::{self, AlignKind, FileSides};
use crate::pane::{self};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::settings::{KEY_LINE_CHANGE_ONLY, KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT};
use crate::slide::{self, wrap_preview_idle, PreviewSlideLayout};
use crate::theme;

use super::session::{HistoryReload, PreviewAlign, PreviewPane};
impl PreviewPane {
    pub(crate) fn show_none(&self) {
        self.clear_hunk_chrome();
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

    pub(crate) fn show_binary(&self, path: &str) {
        self.clear_hunk_chrome();
        self.before_buf.set_text("");
        self.after_buf.set_text("");
        self.binary
            .set_description(Some(&format!("{path} is binary and is not shown as text.")));
        self.stack.set_visible_child_name("binary");
    }

    pub(crate) fn show_sides(&self, sides: &FileSides) {
        self.clear_hunk_chrome();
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
        if !self.time_machine.get() {
            self.reset_diff_titles();
            self.version_bar.set_visible(false);
        }
        self.stack.set_visible_child_name("preview");
        self.align.extras.borrow_mut().clear();
        self.align.settling.set(false);
        if !self.after_only.get() {
            schedule_preview_height_align(&self.before_view, &self.after_view, &self.align);
        }
    }

    /// History paints A/B on file click. Changes idle refresh must not
    /// `set_text` when sides are unchanged — that resets GtkTextView scroll.
    pub(crate) fn show_sides_if_changed(&self, sides: &FileSides) {
        if self.last_sides.borrow().as_ref() == Some(sides) {
            return;
        }
        self.show_sides(sides);
    }

    pub(crate) fn set_empty_copy(&self, title: &str, description: &str) {
        self.empty.set_title(title);
        self.empty.set_description(Some(description));
    }

    pub(crate) fn set_after_only(&self, after_only: bool) {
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

    pub(crate) fn stop_preview_slide(&self) {
        self.slide_gen.set(self.slide_gen.get().wrapping_add(1));
        if let Some(anim) = self.slide_anim.borrow_mut().take() {
            anim.pause();
        }
        self.hold_slide_wrap(false);
    }

    pub(crate) fn apply_preview_slide(&self, progress: f64) {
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

    pub(crate) fn add_content_slide(&self, layout: PreviewSlideLayout) {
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

    pub(crate) fn set_slide_clock(&self, widget: gtk::Widget) {
        *self.slide_clock.borrow_mut() = Some(widget);
    }

    pub(crate) fn set_slide_wrap_hold(&self, hold: Rc<dyn Fn(bool)>) {
        *self.slide_wrap_hold.borrow_mut() = Some(hold);
    }

    pub(crate) fn set_slide_progress_hook(&self, hook: Rc<dyn Fn(f64)>) {
        *self.slide_progress_hook.borrow_mut() = Some(hook);
    }

    pub(crate) fn hold_slide_wrap(&self, hold: bool) {
        if let Some(cb) = self.slide_wrap_hold.borrow().clone() {
            cb(hold);
        }
    }

    pub(crate) fn slide_clock_widget(&self) -> gtk::Widget {
        self.slide_clock
            .borrow()
            .clone()
            .unwrap_or_else(|| self.stack.clone().upcast())
    }

    pub(crate) fn play_preview_slide(&self, to: f64, animate: bool) {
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
        let anim = slide::overlay_spring(&clock, from, to, target);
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

    pub(crate) fn refresh_open_button(&self) {
        let ok = match (
            self.opened_repo.borrow().as_ref(),
            self.current_path.borrow().as_deref(),
        ) {
            (Some(repo), Some(rel)) => worktree_file_to_open(repo, rel).is_some(),
            _ => false,
        };
        self.open_button.set_sensitive(ok);
    }

    pub(crate) fn clear_hunk_chrome(&self) {
        self.hunk_bar.set_visible(false);
        self.hunk_index.set(0);
        self.hunk_count.set(0);
        self.hunks.borrow_mut().clear();
        self.hunk_side.set(None);
        self.hunk_label.set_label("Hunk 1 of 1");
        self.hunk_prev.set_sensitive(false);
        self.hunk_next.set_sensitive(false);
        self.hunk_stage.set_visible(false);
        self.hunk_unstage.set_visible(false);
        self.hunk_discard.set_visible(false);
        clear_hunk_current_tags(&self.before_buf, &self.after_buf);
    }

    pub(crate) fn set_hunk_chrome(&self, side: git::StatusSide, listed: &git::HunkList) {
        if !hunk_bar_visible(true, listed.binary, listed.hunks.len()) {
            self.clear_hunk_chrome();
            return;
        }
        self.hunk_side.set(Some(side));
        self.hunk_index.set(0);
        self.hunk_count.set(listed.hunks.len());
        self.hunks.replace(listed.hunks.clone());
        self.hunk_bar.set_visible(true);
        self.select_hunk(0);
    }

    pub(crate) fn reset_diff_titles(&self) {
        self.time_machine.set(false);
        self.before_title.set_visible(true);
        self.before_title.set_label("Before");
        self.before_title.set_hexpand(false);
        self.before_title
            .set_ellipsize(gtk::pango::EllipsizeMode::End);
        self.after_title.set_label("After");
        self.sync_change_only_check();
        self.change_only.set_visible(true);
    }

    pub(crate) fn set_time_machine_chrome(
        &self,
        id: &str,
        when: &str,
        message: &str,
        index: usize,
        count: usize,
    ) {
        self.time_machine.set(true);
        self.before_title
            .set_visible(editor::time_machine_shows_then_title());
        self.after_title
            .set_label(editor::time_machine_current_label());
        self.sync_change_only_check();
        self.change_only.set_visible(true);
        self.after_title.set_hexpand(false);
        self.version_message_body
            .set_label(&editor::time_machine_message_text(id, when, message));
        self.version_message.set_sensitive(!id.is_empty());
        self.version_prev.set_sensitive(index + 1 < count);
        self.version_next.set_sensitive(index > 0);
        self.version_bar.set_visible(count > 0);
        self.version_drop_syncing.set(true);
        if (index as u32) != self.version_dropdown.selected() {
            self.version_dropdown.set_selected(index as u32);
        }
        self.version_drop_syncing.set(false);
        self.clear_hunk_chrome();
    }

    fn sync_change_only_check(&self) {
        let on = self.line_change_only.get();
        if self.change_only.is_active() == on {
            return;
        }
        self.change_only_syncing.set(true);
        self.change_only.set_active(on);
        self.change_only_syncing.set(false);
    }

    pub(crate) fn bind_version_nav(&self, reload: &HistoryReload) {
        if self.version_bound.get() {
            return;
        }
        self.version_bound.set(true);
        self.version_prev.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| step_file_version(&reload, 1)
        ));
        self.version_next.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| step_file_version(&reload, -1)
        ));
        self.version_dropdown.connect_selected_notify(clone!(
            #[strong]
            reload,
            move |dropdown| {
                if reload.preview.version_drop_syncing.get() {
                    return;
                }
                let index = dropdown.selected() as usize;
                if index == u32::MAX as usize {
                    return;
                }
                if index == reload.editor.versions_index.get() {
                    return;
                }
                show_file_version_at(&reload, index);
            }
        ));
        self.version_close.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                reload.editor.set_versions_active(false);
            }
        ));
        self.version_restore.connect_clicked(clone!(
            #[strong]
            reload,
            move |button| confirm_restore_file_version(&reload, button)
        ));
    }

    pub(crate) fn bind_hunk_actions(&self, reload: &HistoryReload) {
        if self.hunk_bound.get() {
            return;
        }
        self.hunk_bound.set(true);
        let pane = self.clone();
        self.hunk_prev.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.step_hunk(-1)
        ));
        self.hunk_next.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.step_hunk(1)
        ));
        self.hunk_stage.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |_| apply_preview_hunk(&pane, &reload, PreviewHunkVerb::Stage)
        ));
        self.hunk_unstage.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |_| apply_preview_hunk(&pane, &reload, PreviewHunkVerb::Unstage)
        ));
        self.hunk_discard.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |button| confirm_discard_hunk(&pane, &reload, button)
        ));
    }

    fn step_hunk(&self, delta: i32) {
        let n = self.hunk_count.get();
        if n == 0 {
            return;
        }
        let next = self.hunk_index.get() as i32 + delta;
        if next < 0 || (next as usize) >= n {
            return;
        }
        self.select_hunk(next as usize);
    }

    fn select_hunk(&self, index: usize) {
        let n = self.hunk_count.get();
        if n == 0 {
            return;
        }
        self.hunk_index.set(index.min(n - 1));
        self.sync_hunk_chrome();
        self.focus_current_hunk();
    }

    fn focus_current_hunk(&self) {
        let Some(sides) = self.last_sides.borrow().clone() else {
            return;
        };
        let Some(hunk) = self.hunks.borrow().get(self.hunk_index.get()).copied() else {
            return;
        };
        let Some(span) = git::aligned_rows_for_hunk(
            sides.old_text.as_deref(),
            sides.new_text.as_deref(),
            hunk.old_start,
            hunk.old_lines,
            hunk.new_start,
            hunk.new_lines,
        ) else {
            return;
        };
        let aligned = git::align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
        let flags = git::changed_line_flags(&aligned);
        let change_only = self.line_change_only.get();
        let line = git::aligned_hunk_scroll_line(span, &flags, change_only);
        apply_hunk_current_tags(&self.before_buf, &self.after_buf, span, &flags, change_only);
        let before = self.before_view.clone();
        let after = self.after_view.clone();
        glib::idle_add_local_once(move || {
            scroll_preview_to_line(&before, line as i32);
            scroll_preview_to_line(&after, line as i32);
        });
    }

    fn sync_hunk_chrome(&self) {
        let n = self.hunk_count.get();
        let i = self.hunk_index.get();
        self.hunk_label.set_label(&format!("Hunk {} of {n}", i + 1));
        self.hunk_prev.set_sensitive(i > 0);
        self.hunk_next.set_sensitive(n > 0 && i + 1 < n);
        match self.hunk_side.get() {
            Some(git::StatusSide::Unstaged) => {
                self.hunk_stage.set_visible(true);
                self.hunk_unstage.set_visible(false);
                self.hunk_discard.set_visible(true);
            }
            Some(git::StatusSide::Staged) => {
                self.hunk_stage.set_visible(false);
                self.hunk_unstage.set_visible(true);
                self.hunk_discard.set_visible(false);
            }
            None => {
                self.hunk_stage.set_visible(false);
                self.hunk_unstage.set_visible(false);
                self.hunk_discard.set_visible(false);
            }
        }
    }
}

/// GitHub-tab After header only. History, binary, and empty diffs stay hidden.
#[must_use]
pub(crate) fn hunk_bar_visible(github_tab: bool, binary: bool, hunk_count: usize) -> bool {
    github_tab && !binary && hunk_count > 0
}

#[must_use]
pub(crate) fn discard_hunk_heading() -> &'static str {
    "Discard this hunk?"
}

#[must_use]
pub(crate) fn discard_hunk_body(path: &str) -> String {
    format!(
        "This restores this part of {path} to its last saved state. Other unsaved edits in the file are kept."
    )
}

#[derive(Clone, Copy)]
enum PreviewHunkVerb {
    Stage,
    Unstage,
    Discard,
}

const VERSION_DROPDOWN_WIDTH: i32 = 220;
const VERSION_DROPDOWN_POPUP_WIDTH: i32 = 480;

fn version_dropdown_factory(compact: bool) -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(move |_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let label = gtk::Label::builder().xalign(0.0).hexpand(true).build();
        if compact {
            label.set_ellipsize(gtk::pango::EllipsizeMode::End);
            label.set_max_width_chars(28);
        } else {
            label.set_ellipsize(gtk::pango::EllipsizeMode::None);
        }
        item.set_child(Some(&label));
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let Some(label) = item.child().and_downcast::<gtk::Label>() else {
            return;
        };
        let Some(value) = item.item().and_downcast::<gtk::StringObject>() else {
            return;
        };
        label.set_label(&value.string());
    });
    factory
}

fn drop_down_popover(dropdown: &gtk::DropDown) -> Option<gtk::Popover> {
    let mut child = dropdown.first_child();
    while let Some(node) = child {
        if let Ok(popover) = node.clone().downcast::<gtk::Popover>() {
            return Some(popover);
        }
        child = node.next_sibling();
    }
    None
}

fn widen_version_dropdown_popup(dropdown: &gtk::DropDown) {
    let Some(popover) = drop_down_popover(dropdown) else {
        return;
    };
    if popover.width_request() != VERSION_DROPDOWN_POPUP_WIDTH {
        popover.set_width_request(VERSION_DROPDOWN_POPUP_WIDTH);
    }
}

fn bind_wide_version_popup(dropdown: &gtk::DropDown) {
    dropdown.connect_realize(|dropdown| {
        let Some(popover) = drop_down_popover(dropdown) else {
            return;
        };
        widen_version_dropdown_popup(dropdown);
        popover.connect_map(clone!(
            #[weak]
            dropdown,
            move |_| {
                widen_version_dropdown_popup(&dropdown);
            }
        ));
        popover.connect_notify_local(
            Some("width-request"),
            clone!(
                #[weak]
                dropdown,
                move |_, _| {
                    widen_version_dropdown_popup(&dropdown);
                }
            ),
        );
    });
}

fn hunk_icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    button
}

fn confirm_discard_hunk(
    pane: &PreviewPane,
    reload: &HistoryReload,
    trigger: &impl gtk::glib::prelude::IsA<gtk::Widget>,
) {
    let Some(path) = pane.current_path.borrow().clone() else {
        return;
    };
    let dialog = adw::AlertDialog::builder()
        .heading(discard_hunk_heading())
        .body(discard_hunk_body(&path))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    dialog.set_default_response(Some("cancel"));
    dialog.set_close_response("cancel");
    dialog.connect_response(
        None,
        clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |_, response| {
                if response != "discard" {
                    return;
                }
                apply_preview_hunk(&pane, &reload, PreviewHunkVerb::Discard);
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn apply_preview_hunk(pane: &PreviewPane, reload: &HistoryReload, verb: PreviewHunkVerb) {
    let Some(repo) = pane.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = pane.current_path.borrow().clone() else {
        return;
    };
    let Some(side) = pane.hunk_side.get() else {
        return;
    };
    let allowed = match verb {
        PreviewHunkVerb::Stage | PreviewHunkVerb::Discard => side == git::StatusSide::Unstaged,
        PreviewHunkVerb::Unstage => side == git::StatusSide::Staged,
    };
    if !allowed {
        return;
    }
    let index = pane.hunk_index.get();
    let result = match verb {
        PreviewHunkVerb::Stage => git::stage_hunk(&repo, Path::new(&rel), index),
        PreviewHunkVerb::Unstage => git::unstage_hunk(&repo, Path::new(&rel), index),
        PreviewHunkVerb::Discard => git::discard_hunk(&repo, Path::new(&rel), index),
    };
    match result {
        Ok(()) => {
            refresh_changes(reload);
            reselect_change_preview(reload);
        }
        Err(err) => {
            let message = match verb {
                PreviewHunkVerb::Discard => format!("Could not discard hunk: {err}"),
                PreviewHunkVerb::Stage | PreviewHunkVerb::Unstage => {
                    format!("Could not update index: {err}")
                }
            };
            reload.overlay.add_toast(adw::Toast::new(&message));
        }
    }
}

pub(crate) fn apply_guessed_language(
    before: &sourceview5::Buffer,
    after: &sourceview5::Buffer,
    path: &str,
) {
    let language =
        sourceview5::LanguageManager::default().guess_language(Some(Path::new(path)), None);
    before.set_language(language.as_ref());
    after.set_language(language.as_ref());
}

pub(crate) fn build_preview_pane(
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
    let hunk_label = gtk::Label::builder()
        .label("Hunk 1 of 1")
        .css_classes(["caption", "dim-label"])
        .build();
    let hunk_prev = hunk_icon_button("go-up-symbolic", "Previous hunk");
    let hunk_next = hunk_icon_button("go-down-symbolic", "Next hunk");
    let hunk_stage = hunk_icon_button("list-add-symbolic", "Stage hunk");
    let hunk_unstage = hunk_icon_button("list-remove-symbolic", "Unstage hunk");
    let hunk_discard = hunk_icon_button("edit-undo-symbolic", "Discard hunk");
    hunk_prev.set_sensitive(false);
    hunk_next.set_sensitive(false);
    hunk_stage.set_visible(false);
    hunk_unstage.set_visible(false);
    hunk_discard.set_visible(false);
    let hunk_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    hunk_bar.add_css_class("preview-hunk-bar");
    hunk_bar.set_valign(gtk::Align::Center);
    hunk_bar.set_visible(false);
    hunk_bar.append(&hunk_label);
    hunk_bar.append(&hunk_prev);
    hunk_bar.append(&hunk_next);
    hunk_bar.append(&hunk_stage);
    hunk_bar.append(&hunk_unstage);
    hunk_bar.append(&hunk_discard);
    let version_dropdown = gtk::DropDown::builder()
        .hexpand(true)
        .halign(gtk::Align::Fill)
        .valign(gtk::Align::Center)
        .width_request(VERSION_DROPDOWN_WIDTH)
        .tooltip_text("Jump to a version")
        .build();
    version_dropdown.add_css_class("file-versions-dropdown");
    version_dropdown.set_factory(Some(&version_dropdown_factory(true)));
    version_dropdown.set_list_factory(Some(&version_dropdown_factory(false)));
    bind_wide_version_popup(&version_dropdown);
    let version_prev = hunk_icon_button("go-previous-symbolic", "Older version");
    let version_next = hunk_icon_button("go-next-symbolic", "Newer version");
    let version_message = hunk_icon_button("dialog-information-symbolic", "Commit message");
    let version_close = hunk_icon_button("window-close-symbolic", "Close versions");
    let version_restore = hunk_icon_button("edit-copy-symbolic", "Copy into current file");
    version_restore.add_css_class("file-versions-restore");
    version_prev.set_sensitive(false);
    version_next.set_sensitive(false);
    let version_message_body = gtk::Label::builder()
        .wrap(true)
        .xalign(0.0)
        .max_width_chars(48)
        .selectable(true)
        .margin_start(12)
        .margin_end(12)
        .margin_top(8)
        .margin_bottom(8)
        .build();
    let version_message_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .child(&version_message_body)
        .build();
    version_message_popover.set_parent(&version_message);
    version_message.connect_clicked(clone!(
        #[strong]
        version_message_popover,
        move |_| {
            version_message_popover.popup();
        }
    ));
    let version_bar = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    version_bar.add_css_class("file-versions-bar");
    version_bar.set_hexpand(true);
    version_bar.set_halign(gtk::Align::Fill);
    version_bar.set_valign(gtk::Align::Center);
    version_bar.set_overflow(gtk::Overflow::Hidden);
    version_bar.set_visible(false);
    version_bar.append(&version_prev);
    version_bar.append(&version_dropdown);
    version_bar.append(&version_next);
    version_bar.append(&version_message);
    version_bar.append(&version_restore);
    version_bar.append(&version_close);
    let change_only_icon = gtk::Image::from_icon_name(editor::line_change_only_check_icon());
    change_only_icon.set_pixel_size(16);
    let change_only = gtk::CheckButton::builder()
        .child(&change_only_icon)
        .tooltip_text(editor::line_change_only_check_tooltip())
        .valign(gtk::Align::Center)
        .visible(true)
        .build();
    change_only.add_css_class("file-versions-changes");
    change_only.update_property(&[gtk::accessible::Property::Label(
        editor::line_change_only_check_label(),
    )]);
    let after_trailing = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    after_trailing.set_valign(gtk::Align::Center);
    after_trailing.append(&hunk_bar);
    after_trailing.append(&open_button);
    let (before_col, before_header, before_title) = labeled_pane(
        "Before",
        &before_scroll,
        None,
        Some(version_bar.upcast_ref()),
    );
    let (after_col, after_header, after_title) = labeled_pane(
        "After",
        &after_scroll,
        Some(change_only.upcast_ref()),
        Some(after_trailing.upcast_ref()),
    );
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
        hunk_bar,
        hunk_label,
        hunk_prev,
        hunk_next,
        hunk_stage,
        hunk_unstage,
        hunk_discard,
        hunk_index: Rc::new(Cell::new(0)),
        hunk_count: Rc::new(Cell::new(0)),
        hunks: Rc::new(RefCell::new(Vec::new())),
        hunk_side: Rc::new(Cell::new(None)),
        hunk_bound: Rc::new(Cell::new(false)),
        before_title,
        after_title,
        version_bar,
        version_prev,
        version_next,
        version_dropdown,
        version_drop_syncing: Rc::new(Cell::new(false)),
        version_message,
        version_message_body,
        version_restore,
        version_close,
        version_bound: Rc::new(Cell::new(false)),
        time_machine: Rc::new(Cell::new(false)),
        change_only,
        change_only_syncing: Rc::new(Cell::new(false)),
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
                    pane.sync_change_only_check();
                    let sides = pane.last_sides.borrow().clone();
                    let side = pane.hunk_side.get();
                    let hunks = pane.hunks.borrow().clone();
                    let index = pane.hunk_index.get();
                    if let Some(sides) = sides {
                        pane.show_sides(&sides);
                    }
                    if let Some(side) = side {
                        if !hunks.is_empty() {
                            pane.set_hunk_chrome(
                                side,
                                &git::HunkList {
                                    hunks,
                                    binary: false,
                                },
                            );
                            pane.select_hunk(index);
                        }
                    }
                }
            ),
        );
    }
    pane.sync_change_only_check();
    pane.change_only.connect_toggled(clone!(
        #[strong]
        pane,
        move |check| {
            if pane.change_only_syncing.get() {
                return;
            }
            let on = check.is_active();
            if let Some(settings) = crate::settings::load() {
                if settings.boolean(KEY_LINE_CHANGE_ONLY) != on
                    && settings.set_boolean(KEY_LINE_CHANGE_ONLY, on).is_ok()
                {
                    return;
                }
            }
            pane.line_change_only.set(on);
            if let Some(sides) = pane.last_sides.borrow().clone() {
                pane.show_sides(&sides);
            }
        }
    ));
    pane
}

pub(crate) fn labeled_pane(
    title: &str,
    child: &impl glib::object::IsA<gtk::Widget>,
    adjacent: Option<&gtk::Widget>,
    trailing: Option<&gtk::Widget>,
) -> (gtk::Box, gtk::Box, gtk::Label) {
    let label = gtk::Label::builder()
        .label(title)
        .xalign(0.0)
        .hexpand(false)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["heading"])
        .build();
    let header = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    header.set_hexpand(true);
    header.set_margin_start(8);
    header.set_margin_end(8);
    header.set_margin_top(8);
    header.set_margin_bottom(4);
    header.append(&label);
    if let Some(adjacent) = adjacent {
        header.append(adjacent);
    }
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    header.append(&spacer);
    if let Some(trailing) = trailing {
        header.append(trailing);
    }
    let box_ = gtk::Box::new(gtk::Orientation::Vertical, 0);
    box_.append(&header);
    box_.append(child);
    box_.set_hexpand(true);
    box_.set_vexpand(true);
    (box_, header, label)
}

pub(crate) fn worktree_file_to_open(repo: &Path, rel: &str) -> Option<PathBuf> {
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

pub(crate) fn open_worktree_file(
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

pub(crate) fn bind_preview_display(view: &PreviewDiffView, settings: Option<&gio::Settings>) {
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

pub(crate) fn apply_preview_wrap(view: &sourceview5::View, wrap: bool) {
    if wrap {
        view.set_wrap_mode(gtk::WrapMode::WordChar);
        view.set_pixels_inside_wrap(8);
    } else {
        view.set_wrap_mode(gtk::WrapMode::None);
        view.set_pixels_inside_wrap(0);
    }
}

pub(crate) fn ensure_diff_tags(buffer: &sourceview5::Buffer) {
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
    if table.lookup("hunk-current").is_none() {
        let tag = gtk::TextTag::builder()
            .name("hunk-current")
            .paragraph_background_rgba(&gtk::gdk::RGBA::new(0.2, 0.45, 0.95, 0.16))
            .build();
        table.add(&tag);
    }
    if table.lookup("hunk-current-inline").is_none() {
        let tag = gtk::TextTag::builder()
            .name("hunk-current-inline")
            .background_rgba(&gtk::gdk::RGBA::new(0.2, 0.45, 0.95, 0.16))
            .build();
        table.add(&tag);
    }
}

fn clear_hunk_current_tags(before: &sourceview5::Buffer, after: &sourceview5::Buffer) {
    for tag in ["hunk-current", "hunk-current-inline"] {
        before.remove_tag_by_name(tag, &before.start_iter(), &before.end_iter());
        after.remove_tag_by_name(tag, &after.start_iter(), &after.end_iter());
    }
}

fn apply_hunk_current_tags(
    before: &sourceview5::Buffer,
    after: &sourceview5::Buffer,
    span: (usize, usize),
    changed: &[bool],
    change_only: bool,
) {
    clear_hunk_current_tags(before, after);
    let tag = if change_only {
        "hunk-current-inline"
    } else {
        "hunk-current"
    };
    for line in git::hunk_current_paint_lines(span, changed, change_only) {
        mark_hunk_current_line(before, line as i32, tag);
        mark_hunk_current_line(after, line as i32, tag);
    }
}

fn mark_hunk_current_line(buffer: &impl gtk::prelude::TextBufferExt, line: i32, tag: &str) {
    let Some(start) = buffer.iter_at_line(line) else {
        return;
    };
    let mut end = start;
    if !end.ends_line() {
        end.forward_to_line_end();
    }
    if tag == "hunk-current" && !end.is_end() {
        end.forward_char();
    }
    if start != end {
        buffer.apply_tag_by_name(tag, &start, &end);
    }
}

fn scroll_preview_to_line(view: &PreviewDiffView, line: i32) {
    let buffer = view.buffer();
    let Some(mut iter) = buffer.iter_at_line(line) else {
        return;
    };
    view.scroll_to_iter(&mut iter, 0.15, true, 0.0, 0.2);
}

pub(crate) fn apply_change_only_visibility(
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

pub(crate) fn hide_buffer_line(buffer: &impl gtk::prelude::TextBufferExt, line: i32) {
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

pub(crate) fn apply_diff_tags(buffer: &sourceview5::Buffer, marks: &[git::TextMark]) {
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

pub(crate) fn bind_preview_scroll(before: &gtk::ScrolledWindow, after: &gtk::ScrolledWindow) {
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

pub(crate) fn connect_preview_height_align(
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

pub(crate) fn connect_wrap_width_notify<F: Fn() + 'static>(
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

pub(crate) fn schedule_preview_height_align(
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

pub(crate) fn natural_line_height(measured: i32, extra: i32) -> i32 {
    if measured <= 0 {
        return 0;
    }
    if extra > 0 && measured > extra {
        measured - extra
    } else {
        measured
    }
}

pub(crate) fn align_preview_heights(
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

pub(crate) fn apply_hunk_separators(
    before: &PreviewDiffView,
    after: &PreviewDiffView,
    align: &PreviewAlign,
) {
    if align.change_only.get() {
        let ends = align.hunk_ends.borrow();
        before.set_hunk_separators(true, &ends, align.gap_px.get());
        after.set_hunk_separators(true, &ends, align.gap_px.get());
    } else {
        before.set_hunk_separators(false, &[], 0);
        after.set_hunk_separators(false, &[], 0);
    }
}

pub(crate) fn hunk_gap_height(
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

pub(crate) fn single_row_height(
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

pub(crate) fn set_line_vspace(buffer: &gtk::TextBuffer, line: i32, extra: i32) {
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

#[cfg(test)]
mod hunk_chrome_tests {
    use super::{discard_hunk_body, discard_hunk_heading, hunk_bar_visible};

    #[test]
    fn hunk_bar_visible_only_github_text_with_hunks() {
        assert!(hunk_bar_visible(true, false, 1));
        assert!(hunk_bar_visible(true, false, 3));
        assert!(!hunk_bar_visible(false, false, 2));
        assert!(!hunk_bar_visible(true, true, 2));
        assert!(!hunk_bar_visible(true, false, 0));
        assert!(!hunk_bar_visible(false, true, 0));
    }

    #[test]
    fn discard_hunk_copy_names_path_not_index() {
        assert_eq!(discard_hunk_heading(), "Discard this hunk?");
        let body = discard_hunk_body("src/main.rs");
        assert!(body.contains("src/main.rs"));
        assert!(body.contains("last saved state"));
        assert!(body.contains("Other unsaved edits"));
        assert!(!body.contains("index"));
    }
}
