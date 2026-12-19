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
    AdjustmentExt, BoxExt, ButtonExt, Cast, ObjectExt, PopoverExt, SettingsExt, TextBufferExt,
    TextTagExt, TextViewExt, ToggleButtonExt, WidgetExt,
};
use sourceview5::prelude::{BufferExt, ViewExt};

use super::*;
use crate::editor;
use crate::git::{self, AlignKind, FileSides};
use crate::pane::{self};
use crate::preview::media;
use crate::preview::previewers::binary_message;
use crate::preview::registry::{self, PreviewSlot, RegisteredKind};
use crate::preview_view::{PreviewDiffView, HUNK_RULE_PX};
use crate::settings::{KEY_LINE_CHANGE_ONLY, KEY_SHOW_LINE_NUMBERS, KEY_WRAP_TEXT};
use crate::slide::{self, wrap_preview_idle, PreviewSlideLayout};
use crate::theme;
use crate::workdir;

use super::session::{HistoryReload, PreviewAlign, PreviewPane};

/// Title and body for an empty status page.
/// `false` when that title and description are already showing.
pub(crate) fn set_empty_copy(page: &adw::StatusPage, title: &str, description: &str) -> bool {
    if page.title() == title && page.description().as_deref() == Some(description) {
        return false;
    }
    page.set_title(title);
    page.set_description(Some(description));
    true
}

impl PreviewPane {
    pub(crate) fn show_worktree_review(&self, page: &gtk::Box) {
        self.hide_hunk_nav();
        while let Some(child) = self.review_host.first_child() {
            self.review_host.remove(&child);
        }
        self.review_host.append(page);
        self.stack.set_visible_child_name("review");
    }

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
        self.media.note_raster_target(None, None);
        self.media.clear();
        self.current_path.borrow_mut().take();
        self.last_sides.borrow_mut().take();
        self.preview_host.close(self);
        self.use_preview_line_counts(false);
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
        self.media.clear();
        self.binary.set_description(Some(&binary_message(path)));
        let _opened = self.preview_host.open_fallback(self, Path::new(path));
    }

    pub(crate) fn stage_media_blob(&self, blob: Option<Vec<u8>>) {
        *self.media_blob.borrow_mut() = blob;
    }

    /// Drop stored preview bytes when the changes preview page is not showing.
    ///
    /// Leaves `current_path`. Does not read a file or switch the preview stack.
    pub(crate) fn drop_offscreen_preview_text(&self, preview_showing: bool) {
        if preview_showing {
            return;
        }
        self.before_buf.set_text("");
        self.after_buf.set_text("");
        self.media_blob.borrow_mut().take();
        self.last_sides.borrow_mut().take();
    }

    pub(crate) fn show_sides(&self, sides: &FileSides) {
        let blob = self.media_blob.borrow_mut().take();
        self.show_sides_with_bytes(sides, blob.as_deref());
    }

    pub(crate) fn show_sides_with_bytes(&self, sides: &FileSides, blob: Option<&[u8]>) {
        self.hide_hunk_nav();
        *self.last_sides.borrow_mut() = Some(sides.clone());
        *self.current_path.borrow_mut() = Some(sides.path.clone());
        self.refresh_open_button();
        if !self.conflict_compare.get()
            && media::preview_kind(Path::new(&sides.path), blob).is_some()
            && self.try_show_media(&sides.path, blob)
        {
            self.refresh_preview_line_counts();
            return;
        }
        self.preview_host.close(self);
        if sides.binary {
            self.show_binary(&sides.path);
            self.refresh_preview_line_counts();
            return;
        }
        apply_guessed_language(&self.before_buf, &self.after_buf, &sides.path);
        if self.conflict_compare.get() {
            let base = self.conflict_base.borrow().clone();
            let local = git::align_commit_record(base.as_deref(), sides.old_text.as_deref());
            let pull = git::align_commit_record(base.as_deref(), sides.new_text.as_deref());
            self.before_buf.set_text(&local.text);
            self.after_buf.set_text(&pull.text);
            apply_diff_tags(&self.before_buf, &local.marks);
            apply_diff_tags(&self.after_buf, &pull.marks);
            let change_only = self.line_change_only.get();
            apply_buffer_change_only(
                &self.before_buf,
                &git::changed_line_flags_one(&local.text, &local.marks),
                change_only,
            );
            apply_buffer_change_only(
                &self.after_buf,
                &git::changed_line_flags_one(&pull.text, &pull.marks),
                change_only,
            );
            self.align.change_only.set(change_only);
            self.align.hunk_ends.borrow_mut().clear();
            self.align.pair_lines.set(false);
            if self.conflict_hunk.is_active() {
                self.paint_conflict_hunk_selection(false);
            }
        } else {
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
            self.align.pair_lines.set(true);
            self.before_view.set_hunk_choice_marks(&[]);
            self.after_view.set_hunk_choice_marks(&[]);
            self.before_view.set_merge_order_lines(&[]);
            self.after_view.set_merge_order_lines(&[]);
        }
        self.align.gap_px.set(0);
        apply_hunk_separators(&self.before_view, &self.after_view, &self.align);
        if !self.time_machine.get() && !self.stash_compare.get() && !self.conflict_compare.get() {
            self.reset_diff_titles();
            self.version_bar.set_visible(false);
        }
        self.stack.set_visible_child_name("preview");
        self.align.extras.borrow_mut().clear();
        self.align.settling.set(false);
        if !self.after_only.get() {
            schedule_preview_height_align(&self.before_view, &self.after_view, &self.align);
        }
        self.refresh_preview_line_counts();
    }

    /// GitHub file preview and Versions show removed lines on Before and added lines on After.
    pub(crate) fn use_preview_line_counts(&self, on: bool) {
        self.preview_line_counts.set(on);
        self.refresh_preview_line_counts();
    }

    fn refresh_preview_line_counts(&self) {
        if !self.preview_line_counts.get()
            || self.stash_compare.get()
            || self.conflict_compare.get()
            || self.stack.visible_child_name().as_deref() != Some("preview")
        {
            self.clear_preview_line_counts();
            return;
        }
        let sides = {
            let held = self.last_sides.borrow();
            held.clone()
        };
        let Some(sides) = sides.filter(|sides| !sides.binary) else {
            self.clear_preview_line_counts();
            return;
        };
        let (added, deleted) =
            git::text_line_changes(sides.old_text.as_deref(), sides.new_text.as_deref());
        files_changes::show_preview_side_count(
            &self.removed_counts,
            "change-line-del",
            Some(&format!("-{deleted}")),
        );
        files_changes::show_preview_side_count(
            &self.added_counts,
            "change-line-add",
            Some(&format!("+{added}")),
        );
    }

    fn clear_preview_line_counts(&self) {
        files_changes::show_preview_side_count(&self.removed_counts, "change-line-del", None);
        files_changes::show_preview_side_count(&self.added_counts, "change-line-add", None);
    }

    fn try_show_media(&self, path: &str, blob: Option<&[u8]>) -> bool {
        let rel = Path::new(path);
        let kind = match media::preview_kind(rel, blob) {
            Some(kind) => kind,
            None => return false,
        };
        let cap = media::media_byte_cap(kind);
        let repo = self.opened_repo.borrow().clone();
        self.media.note_raster_target(repo.as_deref(), Some(rel));
        let loaded;
        let bytes = if let Some(blob) = blob {
            if !registry::len_allowed(cap, blob.len()) {
                if kind == media::PreviewKind::Raster {
                    return self.finish_raster_limit();
                }
                return false;
            }
            blob
        } else {
            let Some(workdir) = repo.as_deref() else {
                return false;
            };
            match workdir::load_capped_bytes(workdir, rel, cap) {
                Ok(Some(bytes)) => loaded = bytes,
                Ok(None) if kind == media::PreviewKind::Raster => {
                    return self.finish_raster_limit();
                }
                _ => return false,
            }
            if media::preview_kind(rel, Some(&loaded)) != Some(kind) {
                return false;
            }
            loaded.as_slice()
        };
        let opened = self.preview_host.open(self, rel, Some(bytes), bytes, false);
        if !opened.shown {
            return false;
        }
        if opened.sides {
            self.align.pair_lines.set(true);
        }
        self.show_media_page();
        true
    }

    fn finish_raster_limit(&self) -> bool {
        let Some(path) = self.current_path.borrow().clone() else {
            return false;
        };
        let opened = self.preview_host.open_over_limit(self, Path::new(&path));
        if !opened.shown {
            return false;
        }
        self.show_media_page();
        true
    }

    fn show_media_page(&self) {
        self.clear_hunk_chrome();
        self.before_buf.set_text("");
        self.after_buf.set_text("");
        self.stack.set_visible_child_name("media");
    }
}

impl PreviewSlot for PreviewPane {
    fn mount_media(&self, kind: media::PreviewKind, bytes: &[u8]) -> bool {
        self.media.show(kind, bytes)
    }

    fn refresh_media(&self, kind: media::PreviewKind, bytes: &[u8]) -> bool {
        if self.media.same_bytes(bytes) {
            return true;
        }
        self.media.show(kind, bytes)
    }

    fn resize_media(&self, _kind: media::PreviewKind) {
        self.media.root.queue_allocate();
    }

    fn teardown_media(&self, _kind: media::PreviewKind) {
        self.media.clear();
    }

    fn show_over_limit(&self, kind: RegisteredKind) -> bool {
        if kind != RegisteredKind::Raster {
            return false;
        }
        self.media.present_raster_limit();
        true
    }

    fn mount_binary(&self, _bytes: &[u8]) -> bool {
        self.stack.set_visible_child_name("binary");
        true
    }

    fn refresh_binary(&self, bytes: &[u8]) -> bool {
        self.mount_binary(bytes)
    }

    fn resize_binary(&self) {
        self.binary.queue_allocate();
    }

    fn teardown_binary(&self) {}

    fn widget_for(&self, kind: RegisteredKind) -> Option<gtk::Widget> {
        match kind {
            RegisteredKind::Raster | RegisteredKind::Svg | RegisteredKind::Pdf => {
                Some(self.media.root.clone().upcast())
            }
            RegisteredKind::Binary => Some(self.binary.clone().upcast()),
            RegisteredKind::Markdown | RegisteredKind::Text => None,
        }
    }
}

impl PreviewPane {
    /// History paints A/B on file click. Changes idle refresh must not
    /// `set_text` when sides are unchanged — that resets GtkTextView scroll.
    pub(crate) fn show_sides_if_changed(&self, sides: &FileSides) {
        if self.last_sides.borrow().as_ref() == Some(sides) {
            return;
        }
        self.show_sides(sides);
    }

    /// `false` when that title and description are already showing.
    pub(crate) fn set_empty_copy(&self, title: &str, description: &str) -> bool {
        super::set_empty_copy(&self.empty, title, description)
    }

    pub(crate) fn set_after_only(&self, after_only: bool) {
        if self.after_only.get() == after_only {
            return;
        }
        self.stop_preview_slide();
        self.after_only.set(after_only);
        self.align.after_only.set(after_only);
        // Hide Before instead of reparenting. The split layout then gives
        // After the full width, and the divider stays on Before.
        self.before_col.set_visible(!after_only);
        self.after_col.set_visible(true);
        self.preview_grid.queue_allocate();
        if after_only {
            self.apply_preview_slide(0.0);
        } else {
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
        self.media_slide.set_progress(progress);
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

    pub(crate) fn set_editor_slide(&self, layout: PreviewSlideLayout) {
        *self.editor_slide.borrow_mut() = Some(layout);
    }

    /// The editor slide follows a wide Files document. Other pages keep the column cap.
    pub(crate) fn set_editor_pair_thirds(&self, pair: bool) {
        if let Some(slide) = self.editor_slide.borrow().clone() {
            slide.set_pair_thirds(pair);
        }
    }

    pub(crate) fn set_wide_column(&self, wide: bool, clamp_px: i32) {
        self.preview_slide.set_wide_column(wide, clamp_px);
        self.empty_slide.set_wide_column(wide, clamp_px);
        self.binary_slide.set_wide_column(wide, clamp_px);
        self.media_slide.set_wide_column(wide, clamp_px);
        let editor_slide = self.editor_slide.borrow().clone();
        if let Some(slide) = editor_slide {
            slide.set_wide_column(wide, clamp_px);
        }
        for slide in self.extra_slides.borrow().iter() {
            slide.set_wide_column(wide, clamp_px);
        }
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
        // Width changes on every spring frame. Hold wrap until this slide stops.
        // `tools_slide_holds_editor_wrap` stays false; it is not this hold.
        // A window resize is a separate motion and is not this spring.
        let _ = pane::tools_slide_holds_editor_wrap();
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
                let anim = preview.slide_anim.borrow_mut().take();
                drop(anim);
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
        if self.stash_compare.get() || self.time_machine.get() || self.conflict_compare.get() {
            self.open_button.set_visible(false);
        }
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
        self.open_button.set_visible(true);
        self.clear_stash_compare_chrome();
        self.clear_conflict_compare_chrome();
    }

    pub(crate) fn set_stash_compare_chrome(
        &self,
        stashed_when: &str,
        latest_when: &str,
        suggested: git::KeepSide,
    ) {
        self.stash_compare.set(true);
        self.clear_conflict_compare_chrome();
        self.time_machine.set(false);
        self.version_bar.set_visible(false);
        self.hunk.toggle.set_visible(false);
        self.hide_hunk_nav();
        self.change_only.set_visible(true);
        self.before_title.set_visible(true);
        self.before_title.set_label("Stashed");
        self.after_title.set_label("Latest");
        self.before_when.set_label(stashed_when);
        self.after_when.set_label(latest_when);
        self.set_after_only(false);
        self.before_when.set_visible(!stashed_when.is_empty());
        self.after_when.set_visible(!latest_when.is_empty());
        self.open_button.set_visible(false);
        self.set_stash_only_unstash_visible(false);
        self.set_stash_keep_visible(false, suggested);
    }

    pub(crate) fn set_stash_only_chrome(&self) {
        self.stash_compare.set(true);
        self.clear_conflict_compare_chrome();
        self.time_machine.set(false);
        self.version_bar.set_visible(false);
        self.hunk.toggle.set_visible(false);
        self.hide_hunk_nav();
        self.change_only.set_visible(false);
        self.set_after_only(true);
        self.after_title.set_label("Stashed");
        self.before_when.set_visible(false);
        self.after_when.set_visible(false);
        self.open_button.set_visible(false);
        self.set_stash_keep_visible(false, git::KeepSide::Current);
        self.set_stash_only_unstash_visible(true);
    }

    pub(crate) fn set_stash_keep_visible(&self, on: bool, suggested: git::KeepSide) {
        self.keep_stashed.set_visible(on);
        self.keep_latest.set_visible(on);
        self.keep_stashed.set_sensitive(on);
        self.keep_latest.set_sensitive(on);
        self.keep_stashed.set_can_target(on);
        self.keep_latest.set_can_target(on);
        self.keep_stashed.remove_css_class("stash-keep-suggested");
        self.keep_latest.remove_css_class("stash-keep-suggested");
        if !on {
            return;
        }
        match suggested {
            git::KeepSide::Stashed => {
                self.keep_stashed.add_css_class("stash-keep-suggested");
            }
            git::KeepSide::Current => {
                self.keep_latest.add_css_class("stash-keep-suggested");
            }
        }
    }

    pub(crate) fn set_stash_only_unstash_visible(&self, on: bool) {
        self.unstash_only.set_visible(on);
        self.unstash_only.set_sensitive(on);
        self.unstash_only.set_can_target(on);
    }

    pub(crate) fn acquire_conflict_lease(
        &self,
        workdir: &Path,
    ) -> std::io::Result<Option<git::WorktreeBufferLease>> {
        for lease in self.conflict_leases.borrow().iter() {
            if lease.same_path(workdir) {
                lease.verify(workdir)?;
                return Ok(None);
            }
            if lease.verify(workdir).is_ok() {
                return Ok(None);
            }
        }
        git::WorktreeBufferLease::shared(workdir).map(Some)
    }

    /// GitHub-tab merge compare. Titles stay on the file preview.
    pub(crate) fn set_conflict_compare_chrome(&self) {
        self.conflict_compare.set(true);
        self.stash_compare.set(false);
        self.time_machine.set(false);
        self.version_bar.set_visible(false);
        self.hunk.toggle.set_visible(false);
        self.conflict_hunk.set_visible(true);
        self.hide_hunk_nav();
        self.before_title.set_visible(true);
        self.before_title
            .set_label(crate::github::CONFLICT_LOCAL_TITLE);
        self.after_title
            .set_label(crate::github::CONFLICT_PULL_TITLE);
        self.conflict_local_mark.set_visible(true);
        self.conflict_pull_mark.set_visible(true);
        self.conflict_choices.set_visible(true);
        self.place_conflict_choices();
        self.before_title.set_hexpand(false);
        self.before_title
            .set_ellipsize(gtk::pango::EllipsizeMode::End);
        self.before_when.set_visible(false);
        self.after_when.set_visible(false);
        self.set_after_only(false);
        self.change_only.set_visible(true);
        self.open_button.set_visible(false);
        self.place_diff_tools_after(&self.result_title);
        self.set_stash_only_unstash_visible(false);
        self.set_stash_keep_visible(false, git::KeepSide::Current);
        self.result_pane.set_visible(true);
        self.result_pane.set_vexpand(true);
        self.result_host.set_visible(true);
    }

    pub(crate) fn set_both_order_icon(&self, icon: Option<&str>) {
        match icon {
            Some(name) => {
                self.use_both_order.set_icon_name(Some(name));
                self.use_both_order.set_visible(true);
            }
            None => self.use_both_order.set_visible(false),
        }
    }

    pub(crate) fn set_conflict_dates(&self, local: &str, pull: &str) {
        self.conflict_local_date.set_label(local);
        self.conflict_pull_date.set_label(pull);
        self.conflict_local_date.set_visible(!local.is_empty());
        self.conflict_pull_date.set_visible(!pull.is_empty());
    }

    /// Line change and Hunk selection sit beside `anchor`'s header title.
    fn place_diff_tools_after(&self, anchor: &impl glib::object::IsA<gtk::Widget>) {
        if let Some(parent) = self.diff_tools.parent() {
            if let Ok(box_) = parent.downcast::<gtk::Box>() {
                box_.remove(&self.diff_tools);
            }
        }
        let Some(parent) = anchor.parent() else {
            return;
        };
        let Ok(header) = parent.downcast::<gtk::Box>() else {
            return;
        };
        header.insert_child_after(&self.diff_tools, Some(anchor));
    }

    /// Puts **Use Both** on the compare split. The group stays on the Result line.
    fn place_conflict_choices(&self) {
        let local_w = widget_natural_width(&self.use_local);
        let pull_w = widget_natural_width(&self.use_pull);
        if local_w <= 0 || pull_w <= 0 {
            return;
        }
        let (start, end) = conflict_choice_margins(local_w, pull_w);
        if self.conflict_choices.margin_start() != start {
            self.conflict_choices.set_margin_start(start);
        }
        if self.conflict_choices.margin_end() != end {
            self.conflict_choices.set_margin_end(end);
        }
    }

    /// Excluded lines, the ones marked `-`, are gray and italic.
    pub(crate) fn paint_conflict_hunk_selection(&self, scroll: bool) {
        for buffer in [&self.before_buf, &self.after_buf] {
            ensure_diff_tags(buffer);
            for tag in ["diff-discarded", "hunk-current"] {
                buffer.remove_tag_by_name(tag, &buffer.start_iter(), &buffer.end_iter());
            }
        }
        if !self.conflict_hunk.is_active() {
            self.before_view.set_hunk_choice_marks(&[]);
            self.after_view.set_hunk_choice_marks(&[]);
            self.before_view.set_merge_order_lines(&[]);
            self.after_view.set_merge_order_lines(&[]);
            return;
        }
        let hunks = self.conflict_hunks.borrow();
        let choices = self.conflict_hunk_choices.borrow();
        let current = self.conflict_hunk_index.get();
        for (index, hunk) in hunks.iter().enumerate() {
            if let Some(discarded) = git::hunk_discard(choices.get(index).copied().flatten()) {
                let (buffer, start, end) = match discarded {
                    git::ConflictRegionChoice::Local => {
                        (&self.before_buf, hunk.local_start, hunk.local_end)
                    }
                    git::ConflictRegionChoice::Pull => {
                        (&self.after_buf, hunk.pull_start, hunk.pull_end)
                    }
                    git::ConflictRegionChoice::Both | git::ConflictRegionChoice::BothPullFirst => {
                        continue
                    }
                };
                for line in start..end {
                    mark_hunk_current_line(buffer, line as i32, "diff-discarded");
                }
            }
            if index == current {
                for line in hunk.local_start..hunk.local_end {
                    mark_hunk_current_line(&self.before_buf, line as i32, "hunk-current");
                }
                for line in hunk.pull_start..hunk.pull_end {
                    mark_hunk_current_line(&self.after_buf, line as i32, "hunk-current");
                }
            }
        }
        if scroll {
            if let Some(hunk) = hunks.get(current) {
                // One pane only. The other follows the same scroll, so a second
                // jump to a different line does not pull the first pane away.
                scroll_preview_to_line(&self.before_view, hunk.local_start as i32);
            }
        }
        let choices = choices.clone();
        let hunks = hunks.clone();
        drop_choice_columns(self, &hunks, &choices);
    }

    pub(crate) fn clear_conflict_compare_chrome(&self) {
        if !self.conflict_compare.get() && !self.result_pane.is_visible() {
            return;
        }
        self.conflict_compare.set(false);
        self.conflict_base.borrow_mut().take();
        self.align.pair_lines.set(true);
        self.conflict_hunk_syncing.set(true);
        self.conflict_hunk.set_active(false);
        self.conflict_hunk_syncing.set(false);
        self.conflict_hunk.set_visible(false);
        self.conflict_hunks.borrow_mut().clear();
        self.conflict_hunk_choices.borrow_mut().clear();
        self.conflict_local_mark.set_visible(false);
        self.conflict_pull_mark.set_visible(false);
        self.conflict_choices.set_visible(false);
        self.both_order.popdown();
        self.conflict_local_date.set_visible(false);
        self.conflict_pull_date.set_visible(false);
        self.conflict_local_date
            .remove_css_class("conflict-date-selected");
        self.conflict_pull_date
            .remove_css_class("conflict-date-selected");
        self.place_diff_tools_after(&self.after_when);
        self.paint_conflict_choice(None);
        self.set_both_order_icon(None);
        self.result_pane.set_visible(false);
        self.result_pane.set_vexpand(false);
        self.result_host.set_visible(false);
        self.result_host.set_height_request(-1);
    }

    pub(crate) fn conflict_result_text(&self) -> String {
        let buffer = &self.result_buf;
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), true)
            .to_string()
    }

    pub(crate) fn set_conflict_result_text(&self, text: &str) {
        self.result_buf.set_text(text);
    }

    /// Green on the Result spans a Use button wrote in.
    pub(crate) fn paint_result_added(&self, ranges: &[(usize, usize)]) {
        ensure_diff_tags(&self.result_buf);
        let text = self.conflict_result_text();
        self.result_buf.remove_tag_by_name(
            "diff-added",
            &self.result_buf.start_iter(),
            &self.result_buf.end_iter(),
        );
        for &(start, end) in ranges {
            if start >= end {
                continue;
            }
            let start = self
                .result_buf
                .iter_at_offset(utf8_char_offset(&text, start));
            let end = self.result_buf.iter_at_offset(utf8_char_offset(&text, end));
            if start != end {
                self.result_buf
                    .apply_tag_by_name("diff-added", &start, &end);
            }
        }
    }

    /// Mark the Use button that matches this conflict. Stage resolution stays accent.
    pub(crate) fn paint_conflict_choice(&self, choice: Option<git::ConflictRegionChoice>) {
        let both = choice.is_some_and(git::choice_is_both);
        let pairs = [
            (
                &self.use_local,
                matches!(choice, Some(git::ConflictRegionChoice::Local)),
            ),
            (
                &self.use_pull,
                matches!(choice, Some(git::ConflictRegionChoice::Pull)),
            ),
            (&self.use_both, both),
        ];
        for (button, on) in pairs {
            if on {
                button.add_css_class("conflict-choice-selected");
            } else {
                button.remove_css_class("conflict-choice-selected");
            }
        }
    }

    /// Put the chosen field at the top of Result after the new text is laid out.
    /// `scroll_to_iter` runs before that layout and lands short or past the field.
    pub(crate) fn scroll_conflict_result(&self, byte: usize) {
        let text = self.conflict_result_text();
        let iter = self
            .result_buf
            .iter_at_offset(utf8_char_offset(&text, byte));
        self.result_buf.place_cursor(&iter);
        let (within_margin, yalign) = result_field_scroll_align();
        self.result_view.scroll_to_mark(
            &self.result_buf.get_insert(),
            within_margin,
            true,
            0.0,
            yalign,
        );
    }

    pub(crate) fn clear_stash_compare_chrome(&self) {
        self.stash_compare.set(false);
        self.set_after_only(false);
        self.before_when.set_visible(false);
        self.after_when.set_visible(false);
        self.after_title.set_label("After");
        self.open_button.set_visible(true);
        self.change_only.set_visible(true);
        self.set_stash_only_unstash_visible(false);
        self.set_stash_keep_visible(false, git::KeepSide::Current);
    }

    pub(crate) fn set_time_machine_chrome(
        &self,
        id: &str,
        short_id: &str,
        author: &str,
        subject: &str,
        when: &str,
        message: &str,
        index: usize,
        count: usize,
    ) {
        self.time_machine.set(true);
        self.clear_conflict_compare_chrome();
        self.before_title
            .set_visible(editor::time_machine_shows_then_title());
        self.after_title
            .set_label(editor::time_machine_current_label());
        self.sync_change_only_check();
        self.change_only.set_visible(true);
        self.after_title.set_hexpand(false);
        self.hunk.toggle.set_visible(false);
        self.hide_hunk_nav();
        self.paint_version_commit(id, short_id, author, subject, when, message);
        self.version_message.set_sensitive(!id.is_empty());
        self.version_prev.set_sensitive(index + 1 < count);
        self.version_next.set_sensitive(index > 0);
        self.version_bar.set_visible(count > 0);
        self.open_button.set_visible(false);
        self.version_menu.show_current(index);
        self.clear_hunk_chrome();
    }

    /// Turn **Show line changes** on and keep that choice.
    pub(crate) fn arm_show_line_changes(&self) {
        self.line_change_only.set(true);
        self.sync_change_only_check();
        let Some(settings) = crate::settings::load() else {
            return;
        };
        if crate::settings::line_change_only(Some(&settings)) {
            return;
        }
        let _ = crate::settings::set_line_change_only(&settings, true);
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

    /// After-bar **Edit**. Same path as GitHub **Edit in Files**.
    pub(crate) fn bind_edit_in_files(&self, reload: &HistoryReload) {
        if self.edit_bound.get() {
            return;
        }
        self.edit_bound.set(true);
        let current_path = self.current_path.clone();
        let reload = reload.clone();
        self.open_button.connect_clicked(move |_| {
            let Some(rel) = current_path.borrow().clone() else {
                return;
            };
            super::files_changes::open_change_path_in_files(&reload, Path::new(&rel));
        });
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
        self.version_menu.set_on_pick(clone!(
            #[strong]
            reload,
            move |index| {
                if index == reload.editor.versions_index.get() {
                    return;
                }
                show_file_version_at(&reload, index);
            }
        ));
        self.version_menu.button.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                reload.preview.dismiss_version_message();
                reload.editor.dismiss_edited_menu();
                reload.preview.version_menu.toggle();
            }
        ));
        self.version_close.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                close_file_versions(&reload);
            }
        ));
        self.version_restore.connect_clicked(clone!(
            #[strong]
            reload,
            move |button| confirm_restore_file_version(&reload, button)
        ));
        self.version_message.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| reload.preview.toggle_version_message()
        ));
        self.version_commit_history.connect_clicked(clone!(
            #[strong]
            reload,
            move |_| {
                let id = reload.preview.version_commit_full_id.borrow().clone();
                open_history_commit(&reload, &id);
            }
        ));
    }

    pub(crate) fn dismiss_version_message(&self) {
        self.version_message_popover.popdown();
    }

    /// Open or close the History-style commit card. The commit list closes
    /// so the two overlays do not stack.
    pub(crate) fn toggle_version_message(&self) {
        if !self.version_bar.is_visible() || !self.version_message.is_sensitive() {
            return;
        }
        if self.version_message_popover.is_visible() {
            self.version_message_popover.popdown();
            return;
        }
        self.version_menu.dismiss();
        // Opening must not leave the message selected.
        self.version_message_body.select_region(0, 0);
        self.version_message_popover.popup();
    }

    fn paint_version_commit(
        &self,
        id: &str,
        short_id: &str,
        author: &str,
        subject: &str,
        when: &str,
        message: &str,
    ) {
        self.version_commit_title
            .set_label(&editor::version_commit_title(when, short_id));
        self.version_commit_subject.set_label(subject);
        self.version_commit_subject.set_visible(!subject.is_empty());
        self.version_message_body.set_label(message);
        self.version_commit_author.set_label(author);
        self.version_commit_author.set_visible(!author.is_empty());
        *self.version_commit_full_id.borrow_mut() = id.to_string();
        *self.version_commit_short_id.borrow_mut() = short_id.to_string();
        self.version_commit_hash.set_visible(!short_id.is_empty());
        self.version_commit_history.set_sensitive(!id.is_empty());
        if !self.version_commit_hash.has_css_class("copied") {
            self.version_commit_hash.set_label(short_id);
        }
    }
}

fn version_step_button(icon: &str, tooltip: &str, accel: &str) -> gtk::Button {
    let image = gtk::Image::from_icon_name(icon);
    image.set_pixel_size(16);
    let button = gtk::Button::builder()
        .child(&image)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .tooltip_text(crate::chrome::tooltip_with_shortcut(tooltip, accel))
        .css_classes([
            "flat",
            "circular",
            "file-edited-menu",
            "file-versions-step",
            "file-versions-tool",
        ])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(tooltip.into())]);
    button
}

fn hunk_icon_button(icon: &str, tooltip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .tooltip_text(tooltip)
        .css_classes(["flat", "circular", "file-versions-tool"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(tooltip)]);
    button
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
        pair_lines: Cell::new(true),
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
        .label("Edit")
        .valign(gtk::Align::Center)
        .sensitive(false)
        .tooltip_text("Edit in Files")
        .css_classes(["file-versions-text"])
        .build();
    open_button.update_property(&[gtk::accessible::Property::Label("Edit in Files".into())]);
    let hunk = build_hunk_nav();
    let version_menu = super::version_menu::VersionMenu::new();
    let version_prev = version_step_button("go-previous-symbolic", "Older version", "<Alt>Left");
    let version_next = version_step_button("go-next-symbolic", "Newer version", "<Alt>Right");
    let message_tip = crate::chrome::tooltip_with_shortcut("Commit message", "<Control>m");
    let version_message = hunk_icon_button(editor::versions_commit_message_icon(), &message_tip);
    let copy_tip = crate::chrome::tooltip_with_shortcut("Copy into current file", "Return");
    let version_restore = hunk_icon_button(editor::versions_copy_icon(), &copy_tip);
    version_restore.add_css_class("file-versions-restore");
    let version_close = gtk::Button::builder()
        .label(editor::versions_close_label())
        .valign(gtk::Align::Center)
        .tooltip_text("Close versions")
        .css_classes(["file-versions-text"])
        .build();
    version_close.update_property(&[gtk::accessible::Property::Label(
        editor::versions_close_label().into(),
    )]);
    let header_text_buttons = gtk::SizeGroup::new(gtk::SizeGroupMode::Horizontal);
    header_text_buttons.add_widget(&open_button);
    header_text_buttons.add_widget(&version_close);
    version_prev.set_sensitive(false);
    version_next.set_sensitive(false);
    let version_commit_title = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .single_line_mode(true)
        .css_classes(["version-commit-title"])
        .build();
    let version_commit_subject = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .single_line_mode(true)
        .css_classes(["version-commit-subject"])
        .build();
    let version_commit_titles = gtk::Box::new(gtk::Orientation::Vertical, 2);
    version_commit_titles.set_hexpand(true);
    version_commit_titles.append(&version_commit_title);
    version_commit_titles.append(&version_commit_subject);
    let version_commit_close = gtk::Button::builder()
        .icon_name("window-close-symbolic")
        .has_frame(false)
        .valign(gtk::Align::Start)
        .halign(gtk::Align::End)
        .tooltip_text("Close")
        .css_classes(["flat", "circular", "version-commit-close"])
        .build();
    version_commit_close.update_property(&[gtk::accessible::Property::Label("Close".into())]);
    // The card must not open with Close focused, or Enter dismisses it.
    version_commit_close.set_focusable(false);
    let version_commit_head = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    version_commit_head.add_css_class("version-commit-head");
    version_commit_head.append(&version_commit_titles);
    version_commit_head.append(&version_commit_close);
    let version_message_body = gtk::Label::builder()
        .wrap(true)
        .wrap_mode(gtk::pango::WrapMode::WordChar)
        .xalign(0.0)
        .width_chars(46)
        .max_width_chars(46)
        .selectable(true)
        .css_classes(["commit-message", "monospace"])
        .build();
    // selectable(true) makes the label focusable. The popover would then
    // focus it and show the whole message as selected.
    version_message_body.set_focusable(false);
    let version_message_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vscrollbar_policy(gtk::PolicyType::Automatic)
        .propagate_natural_height(true)
        .max_content_height(240)
        .child(&version_message_body)
        .css_classes(["version-commit-message"])
        .build();
    let version_commit_full_id = Rc::new(RefCell::new(String::new()));
    let version_commit_short_id = Rc::new(RefCell::new(String::new()));
    let version_commit_hash = gtk::Button::builder()
        .has_frame(false)
        .css_classes(["flat", "commit-hash", "monospace"])
        .tooltip_text("Copy commit id")
        .build();
    version_commit_hash.connect_clicked(clone!(
        #[strong]
        version_commit_full_id,
        #[strong]
        version_commit_short_id,
        move |button| {
            let full_id = version_commit_full_id.borrow().clone();
            if full_id.is_empty() {
                return;
            }
            if let Some(display) = gtk::gdk::Display::default() {
                display.clipboard().set_text(&full_id);
            }
            button.set_label("Copied");
            button.add_css_class("copied");
            let button = button.clone();
            let version_commit_short_id = version_commit_short_id.clone();
            glib::timeout_add_local_once(Duration::from_millis(900), move || {
                button.set_label(&version_commit_short_id.borrow());
                button.remove_css_class("copied");
            });
        }
    ));
    let version_commit_author = gtk::Label::builder()
        .xalign(0.0)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .css_classes(["caption", "dim-label"])
        .build();
    let author_lead = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    author_lead.set_hexpand(true);
    let author_trail = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    author_trail.set_hexpand(true);
    let version_commit_meta = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    version_commit_meta.add_css_class("version-commit-meta");
    let version_commit_history = gtk::Button::builder()
        .label(crate::workdir::TAB_HISTORY)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .sensitive(false)
        .tooltip_text("Show this commit in History")
        .css_classes(["flat", "commit-history"])
        .build();
    version_commit_history.update_property(&[gtk::accessible::Property::Label(
        crate::workdir::TAB_HISTORY.into(),
    )]);
    version_commit_meta.append(&version_commit_hash);
    version_commit_meta.append(&author_lead);
    version_commit_meta.append(&version_commit_author);
    version_commit_meta.append(&author_trail);
    version_commit_meta.append(&version_commit_history);
    let version_commit_card = gtk::Box::new(gtk::Orientation::Vertical, 0);
    version_commit_card.add_css_class("version-commit");
    version_commit_card.append(&version_commit_head);
    version_commit_card.append(&version_message_scroll);
    version_commit_card.append(&version_commit_meta);
    let version_message_popover = gtk::Popover::builder()
        .autohide(true)
        .has_arrow(true)
        .child(&version_commit_card)
        .css_classes(["version-commit"])
        .build();
    version_message_popover.set_parent(&version_message);
    version_commit_close.connect_clicked(clone!(
        #[strong]
        version_message_popover,
        move |_| version_message_popover.popdown()
    ));
    version_message_popover.connect_show(clone!(
        #[strong]
        version_commit_history,
        move |_| {
            let version_commit_history = version_commit_history.clone();
            glib::idle_add_local_once(move || {
                if version_commit_history.is_sensitive() {
                    let _ = version_commit_history.grab_focus();
                }
            });
        }
    ));
    let version_bar = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    version_bar.add_css_class("file-versions-bar");
    version_bar.add_css_class("linked");
    version_bar.add_css_class("preview-diff-tools");
    version_bar.set_hexpand(false);
    version_bar.set_halign(gtk::Align::Start);
    version_bar.set_valign(gtk::Align::Center);
    version_bar.set_overflow(gtk::Overflow::Hidden);
    version_bar.set_visible(false);
    version_bar.append(&version_prev);
    version_bar.append(&version_menu.button);
    version_bar.append(&version_next);
    let version_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    version_actions.add_css_class("file-versions-actions");
    version_actions.set_valign(gtk::Align::Center);
    version_actions.set_visible(false);
    version_actions.append(&version_message);
    version_actions.append(&version_restore);
    version_close.set_visible(false);
    version_bar
        .bind_property("visible", &version_actions, "visible")
        .sync_create()
        .build();
    version_bar
        .bind_property("visible", &version_close, "visible")
        .sync_create()
        .build();
    let change_only_icon = gtk::Image::from_icon_name(editor::line_change_only_check_icon());
    change_only_icon.set_pixel_size(16);
    let change_only = gtk::ToggleButton::builder()
        .child(&change_only_icon)
        .has_frame(false)
        .tooltip_text(crate::chrome::tooltip_with_shortcut(
            editor::line_change_only_check_tooltip(),
            "<Control>l",
        ))
        .valign(gtk::Align::Center)
        .css_classes(["flat", "circular", "file-versions-changes"])
        .visible(true)
        .build();
    change_only.update_property(&[gtk::accessible::Property::Label(
        editor::line_change_only_check_tooltip(),
    )]);
    let preview_diff_tools = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    preview_diff_tools.add_css_class("linked");
    preview_diff_tools.add_css_class("preview-diff-tools");
    preview_diff_tools.set_valign(gtk::Align::Center);
    preview_diff_tools.append(&change_only);
    preview_diff_tools.append(&hunk.toggle);
    let conflict_hunk_icon = gtk::Image::from_icon_name("edit-select-symbolic");
    conflict_hunk_icon.set_pixel_size(16);
    let conflict_hunk = gtk::ToggleButton::builder()
        .child(&conflict_hunk_icon)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .tooltip_text(crate::chrome::tooltip_with_shortcut(
            crate::github::CONFLICT_HUNK_SELECTION,
            "<Control>h",
        ))
        .css_classes(["flat", "circular", "preview-hunk-toggle"])
        .visible(false)
        .build();
    conflict_hunk.update_property(&[gtk::accessible::Property::Label(
        crate::github::CONFLICT_HUNK_SELECTION,
    )]);
    preview_diff_tools.append(&conflict_hunk);
    let before_when = gtk::Label::builder()
        .css_classes(["caption", "dim-label"])
        .visible(false)
        .build();
    let after_when = gtk::Label::builder()
        .css_classes(["caption", "dim-label"])
        .visible(false)
        .build();
    let keep_stashed = gtk::Button::builder()
        .label("Unstash")
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    keep_stashed.update_property(&[gtk::accessible::Property::Label("Keep the stashed copy")]);
    let keep_latest = gtk::Button::builder()
        .label("Keep")
        .valign(gtk::Align::Center)
        .visible(false)
        .build();
    keep_latest.update_property(&[gtk::accessible::Property::Label("Keep the latest copy")]);
    let unstash_only = gtk::Button::builder()
        .label("Unstash")
        .valign(gtk::Align::Center)
        .visible(false)
        .css_classes(["stash-keep-suggested"])
        .build();
    unstash_only.update_property(&[gtk::accessible::Property::Label("Unstash this file")]);
    let before_trailing = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    before_trailing.set_valign(gtk::Align::Center);
    let removed_counts = files_changes::preview_side_count_box("change-line-del");
    before_trailing.append(&removed_counts);
    before_trailing.append(&version_actions);
    before_trailing.append(&keep_stashed);
    let added_counts = files_changes::preview_side_count_box("change-line-add");
    let after_trailing = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    after_trailing.set_valign(gtk::Align::Center);
    after_trailing.append(&unstash_only);
    after_trailing.append(&keep_latest);
    after_trailing.append(&added_counts);
    after_trailing.append(&open_button);
    after_trailing.append(&version_close);
    let conflict_local_date = gtk::Label::builder()
        .css_classes(["caption", "dim-label", "conflict-commit-date"])
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .visible(false)
        .build();
    conflict_local_date.update_property(&[gtk::accessible::Property::Label("Commit date")]);
    let conflict_pull_date = gtk::Label::builder()
        .css_classes(["caption", "dim-label", "conflict-commit-date"])
        .single_line_mode(true)
        .ellipsize(gtk::pango::EllipsizeMode::End)
        .visible(false)
        .build();
    conflict_pull_date.update_property(&[gtk::accessible::Property::Label("Commit date")]);
    before_trailing.append(&conflict_local_date);
    after_trailing.append(&conflict_pull_date);
    let (before_col, before_header, before_title) = labeled_pane(
        "Before",
        &before_scroll,
        Some(version_bar.upcast_ref()),
        Some(before_trailing.upcast_ref()),
    );
    let (after_col, after_header, after_title) = labeled_pane(
        "After",
        &after_scroll,
        Some(preview_diff_tools.upcast_ref()),
        Some(after_trailing.upcast_ref()),
    );
    let header_heights = gtk::SizeGroup::new(gtk::SizeGroupMode::Vertical);
    header_heights.add_widget(&before_header);
    header_heights.add_widget(&after_header);
    before_header.insert_child_after(&before_when, Some(&before_title));
    after_header.insert_child_after(&after_when, Some(&after_title));
    bind_preview_scroll(&before_scroll, &after_scroll);
    connect_preview_height_align(
        &before_view,
        &after_view,
        &before_scroll,
        &after_scroll,
        &align,
    );
    before_col.add_css_class("preview-before");
    before_col.add_css_class("pane-rule-start");
    before_col.add_css_class("md-split-preview");
    after_col.add_css_class("preview-after");
    after_col.add_css_class("md-split-editor");
    // Same half and divider as markdown Split. A border on After, or a
    // GtkGrid remainder pixel on Before, shifted Current 1px to the right.
    let preview_layout = editor::MdSplitLayout::new();
    let preview_page = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    preview_page.add_css_class("preview-split");
    preview_page.set_hexpand(true);
    preview_page.set_vexpand(true);
    preview_page.set_layout_manager(Some(preview_layout));
    preview_page.append(&before_col);
    preview_page.append(&after_col);
    let local_mark = gtk::Image::from_icon_name(crate::identity::APP_ICON_SYMBOLIC);
    local_mark.set_pixel_size(16);
    local_mark.add_css_class("conflict-side-mark");
    local_mark.set_valign(gtk::Align::Center);
    local_mark.set_visible(false);
    local_mark.update_property(&[gtk::accessible::Property::Label("Git Manager")]);
    before_header.prepend(&local_mark);
    let pull_mark = gtk::Image::from_icon_name("github-symbolic");
    pull_mark.set_pixel_size(16);
    pull_mark.add_css_class("library-github-mark");
    pull_mark.set_valign(gtk::Align::Center);
    pull_mark.set_visible(false);
    pull_mark.update_property(&[gtk::accessible::Property::Label("GitHub")]);
    after_header.prepend(&pull_mark);
    let result_buf = sourceview5::Buffer::builder().enable_undo(true).build();
    theme::bind_sourceview_scheme(&result_buf);
    ensure_diff_tags(&result_buf);
    let result_view = sourceview5::View::with_buffer(&result_buf);
    result_view.set_editable(true);
    result_view.set_cursor_visible(true);
    result_view.set_monospace(true);
    result_view.set_show_line_numbers(false);
    result_view.set_wrap_mode(gtk::WrapMode::WordChar);
    result_view.set_hexpand(true);
    result_view.set_vexpand(true);
    result_view.add_css_class("repo-editor");
    result_view.add_css_class("conflict-result");
    crate::spell::attach(&result_view);
    crate::line_gutter::install(&result_view);
    let result_scroll = gtk::ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Automatic)
        .vexpand(true)
        .hexpand(true)
        .child(&result_view)
        .build();
    let use_local = conflict_mark_button(
        crate::identity::APP_ICON_SYMBOLIC,
        crate::github::CONFLICT_USE_LOCAL,
        "conflict-side-mark",
    );
    let use_pull = conflict_mark_button(
        "github-symbolic",
        crate::github::CONFLICT_USE_PULL,
        "library-github-mark",
    );
    use_local.set_tooltip_text(Some(&crate::chrome::tooltip_with_shortcut(
        "Keep Local Commit Data",
        "1",
    )));
    use_pull.set_tooltip_text(Some(&crate::chrome::tooltip_with_shortcut(
        "Keep Pull Commit Data",
        "4",
    )));
    let use_both_order = gtk::Image::from_icon_name(crate::github::CONFLICT_ORDER_NEWEST_ICON);
    use_both_order.set_pixel_size(16);
    use_both_order.set_valign(gtk::Align::Center);
    use_both_order.add_css_class("conflict-order-mark");
    use_both_order.set_visible(false);
    let use_both_title = gtk::Label::new(Some(crate::github::CONFLICT_USE_BOTH));
    use_both_title.set_valign(gtk::Align::Center);
    let use_both_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    use_both_row.append(&use_both_order);
    use_both_row.append(&use_both_title);
    let use_both = gtk::Button::builder()
        .child(&use_both_row)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "conflict-choice"])
        .build();
    use_both.update_property(&[gtk::accessible::Property::Label(
        crate::github::CONFLICT_USE_BOTH.into(),
    )]);
    use_both.set_tooltip_text(Some(
        "Choose Merge Order. 2 writes Newest. 3 writes Oldest.",
    ));
    let both_newest = conflict_mark_button(
        crate::github::CONFLICT_ORDER_NEWEST_ICON,
        crate::github::CONFLICT_BOTH_NEWEST,
        "conflict-order-mark",
    );
    both_newest.set_tooltip_text(Some(&crate::chrome::tooltip_with_shortcut(
        "Write the newer commit first",
        "2",
    )));
    let both_oldest = conflict_mark_button(
        crate::github::CONFLICT_ORDER_OLDEST_ICON,
        crate::github::CONFLICT_BOTH_OLDEST,
        "conflict-order-mark",
    );
    both_oldest.set_tooltip_text(Some(&crate::chrome::tooltip_with_shortcut(
        "Write the older commit first",
        "3",
    )));
    let both_caption = gtk::Label::builder()
        .label(crate::github::CONFLICT_BOTH_ORDER)
        .halign(gtk::Align::Center)
        .hexpand(true)
        .xalign(0.5)
        .justify(gtk::Justification::Center)
        .css_classes(["caption", "dim-label", "conflict-both-caption"])
        .build();
    let both_row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    both_row.append(&both_newest);
    both_row.append(&both_oldest);
    let both_box = gtk::Box::new(gtk::Orientation::Vertical, 6);
    both_box.set_margin_top(6);
    both_box.set_margin_bottom(6);
    both_box.set_margin_start(6);
    both_box.set_margin_end(6);
    both_box.append(&both_caption);
    both_box.append(&both_row);
    let both_order = gtk::Popover::new();
    both_order.add_css_class("conflict-both-order");
    both_order.set_parent(&use_both);
    both_order.set_position(gtk::PositionType::Bottom);
    both_order.set_child(Some(&both_box));
    let stage_resolution = gtk::Button::builder()
        .label(crate::github::CONFLICT_STAGE_WORKTREE)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "conflict-choice", "conflict-stage"])
        .build();
    stage_resolution.update_property(&[gtk::accessible::Property::Label(
        crate::github::CONFLICT_STAGE_WORKTREE.into(),
    )]);
    let conflict_choices = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    conflict_choices.add_css_class("linked");
    conflict_choices.add_css_class("conflict-choice-group");
    conflict_choices.set_valign(gtk::Align::Center);
    conflict_choices.set_halign(gtk::Align::Center);
    conflict_choices.set_hexpand(false);
    conflict_choices.set_visible(false);
    conflict_choices.append(&use_local);
    conflict_choices.append(&use_both);
    conflict_choices.append(&use_pull);
    let conflict_actions = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    conflict_actions.set_valign(gtk::Align::Center);
    conflict_actions.append(&stage_resolution);
    let conflict_prev = conflict_icon_button("go-previous-symbolic", "Previous conflict");
    let conflict_next = conflict_icon_button("go-next-symbolic", "Next conflict");
    let conflict_region_label = gtk::Label::builder()
        .label(git::conflict_region_label(0, 0))
        .css_classes(["caption", "dim-label"])
        .build();
    let conflict_nav = gtk::Box::new(gtk::Orientation::Horizontal, 4);
    conflict_nav.set_valign(gtk::Align::Center);
    conflict_nav.append(&conflict_prev);
    conflict_nav.append(&conflict_region_label);
    conflict_nav.append(&conflict_next);
    let (result_pane, result_header, result_title) = labeled_pane(
        crate::github::CONFLICT_RESULT_TITLE,
        &result_scroll,
        Some(conflict_nav.upcast_ref()),
        Some(conflict_actions.upcast_ref()),
    );
    result_pane.remove(&result_header);
    let result_head = gtk::Overlay::new();
    result_head.set_hexpand(true);
    result_head.set_child(Some(&result_header));
    result_head.add_overlay(&conflict_choices);
    // Measure only after the choice group is an overlay child. Calling it
    // earlier leaves parent null and GTK logs overlay layout criticals.
    result_head.set_measure_overlay(&conflict_choices, true);
    result_pane.prepend(&result_head);
    result_pane.set_vexpand(false);
    result_pane.set_visible(false);
    let result_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    result_host.set_hexpand(true);
    result_host.set_vexpand(true);
    result_host.set_visible(false);
    result_host.append(&result_pane);
    let preview_column = gtk::Box::new(gtk::Orientation::Vertical, 0);
    preview_column.set_hexpand(true);
    preview_column.set_vexpand(true);
    preview_column.set_layout_manager(Some(ResultShareLayout::new()));
    preview_column.append(&preview_page);
    preview_column.append(&result_host);
    let preview_overlay = gtk::Overlay::new();
    preview_overlay.set_hexpand(true);
    preview_overlay.set_vexpand(true);
    preview_overlay.set_child(Some(&preview_column));
    preview_overlay.add_overlay(&hunk.bar);
    let preview_slide = PreviewSlideLayout::new();
    let preview_clip = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    preview_clip.set_overflow(gtk::Overflow::Hidden);
    preview_clip.set_hexpand(true);
    preview_clip.set_vexpand(true);
    preview_clip.set_layout_manager(Some(preview_slide.clone()));
    preview_overlay.set_parent(&preview_clip);

    let binary = adw::StatusPage::builder()
        .title("Binary file")
        .description("This path is binary and is not shown as text.")
        .icon_name("folder-documents-symbolic")
        .build();
    let media = crate::preview::media_view::MediaView::new();
    let empty_slide = PreviewSlideLayout::inset();
    let binary_slide = PreviewSlideLayout::inset();
    let media_slide = PreviewSlideLayout::inset();
    let empty_clip = wrap_preview_idle(&empty, &empty_slide);
    let binary_clip = wrap_preview_idle(&binary, &binary_slide);
    let media_clip = wrap_preview_idle(&media.root, &media_slide);

    let stack = gtk::Stack::new();
    stack.add_named(&empty_clip, Some("none"));
    stack.add_named(&preview_clip, Some("preview"));
    stack.add_named(&binary_clip, Some("binary"));
    stack.add_named(&media_clip, Some("media"));
    let review_host = gtk::Box::new(gtk::Orientation::Vertical, 0);
    review_host.add_css_class("branch-review");
    let review_scroll = gtk::ScrolledWindow::builder()
        .hexpand(true)
        .vexpand(true)
        .child(&review_host)
        .build();
    stack.add_named(&review_scroll, Some("review"));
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
        media,
        preview_host: registry::PreviewHost::new(),
        align,
        opened_repo,
        open_button,
        hunk,
        before_title,
        after_title,
        conflict_local_mark: local_mark,
        conflict_pull_mark: pull_mark,
        conflict_choices,
        before_when,
        after_when,
        keep_stashed,
        keep_latest,
        unstash_only,
        stash_compare: Rc::new(Cell::new(false)),
        conflict_compare: Rc::new(Cell::new(false)),
        conflict_leases: Rc::new(RefCell::new(Vec::new())),
        conflict_base: Rc::new(RefCell::new(None)),
        conflict_hunk,
        conflict_hunk_syncing: Rc::new(Cell::new(false)),
        conflict_hunks: Rc::new(RefCell::new(Vec::new())),
        conflict_hunk_choices: Rc::new(RefCell::new(Vec::new())),
        conflict_hunk_index: Rc::new(Cell::new(0)),
        diff_tools: preview_diff_tools,
        result_title,
        conflict_local_date,
        conflict_pull_date,
        use_local,
        use_pull,
        use_both,
        use_both_order,
        both_order,
        both_newest,
        both_oldest,
        stage_resolution,
        conflict_prev,
        conflict_next,
        conflict_region_label,
        result_buf,
        result_view,
        result_pane,
        result_host,
        version_bar,
        version_prev,
        version_next,
        version_menu,
        version_message,
        version_commit_title,
        version_commit_subject,
        version_message_body,
        version_commit_author,
        version_commit_hash,
        version_commit_history,
        version_commit_full_id,
        version_commit_short_id,
        version_message_popover,
        version_restore,
        version_close,
        removed_counts,
        added_counts,
        preview_line_counts: Rc::new(Cell::new(false)),
        version_bound: Rc::new(Cell::new(false)),
        edit_bound: Rc::new(Cell::new(false)),
        time_machine: Rc::new(Cell::new(false)),
        change_only,
        change_only_syncing: Rc::new(Cell::new(false)),
        current_path,
        last_sides: Rc::new(RefCell::new(None)),
        media_blob: Rc::new(RefCell::new(None)),
        line_change_only: Rc::new(Cell::new(settings::line_change_only(settings))),
        before_col,
        after_col,
        preview_slide,
        empty_slide,
        binary_slide,
        media_slide,
        review_host,
        preview_grid: preview_page,
        after_only: Rc::new(Cell::new(false)),
        slide_progress: Rc::new(Cell::new(0.0)),
        slide_anim: Rc::new(RefCell::new(None)),
        slide_gen: Rc::new(Cell::new(0)),
        editor_slide: Rc::new(RefCell::new(None)),
        extra_slides: Rc::new(RefCell::new(Vec::new())),
        slide_clock: Rc::new(RefCell::new(None)),
        slide_wrap_hold: Rc::new(RefCell::new(None)),
        slide_progress_hook: Rc::new(RefCell::new(None)),
        _header_heights: header_heights,
    };
    if let Some(settings) = settings.cloned() {
        if settings::key_ready(&settings, KEY_LINE_CHANGE_ONLY) {
            settings.connect_changed(
                Some(KEY_LINE_CHANGE_ONLY),
                clone!(
                    #[strong]
                    pane,
                    move |settings, _| {
                        pane.line_change_only
                            .set(settings::line_change_only(Some(settings)));
                        pane.sync_change_only_check();
                        let sides = pane.last_sides.borrow().clone();
                        let mode = pane.hunk.mode.get();
                        let index = pane.hunk.index.get();
                        if let Some(sides) = sides {
                            pane.show_sides(&sides);
                            pane.restore_hunk_header_after_repaint(sides.binary);
                        }
                        if mode && !pane.hunk.hunks.borrow().is_empty() {
                            pane.hunk.bar.set_visible(true);
                            pane.select_hunk(index);
                        }
                    }
                ),
            );
        }
    }
    pane.sync_change_only_check();
    pane.use_local.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            pane,
            move |_, _| pane.place_conflict_choices()
        ),
    );
    pane.use_pull.connect_notify_local(
        Some("width"),
        clone!(
            #[strong]
            pane,
            move |_, _| pane.place_conflict_choices()
        ),
    );
    pane.change_only.connect_toggled(clone!(
        #[strong]
        pane,
        move |check| {
            if pane.change_only_syncing.get() {
                return;
            }
            let on = check.is_active();
            if let Some(settings) = crate::settings::load() {
                if crate::settings::line_change_only(Some(&settings)) != on
                    && crate::settings::set_line_change_only(&settings, on).is_ok()
                {
                    return;
                }
            }
            pane.line_change_only.set(on);
            if let Some(sides) = pane.last_sides.borrow().clone() {
                let mode = pane.hunk.mode.get();
                let index = pane.hunk.index.get();
                pane.show_sides(&sides);
                pane.restore_hunk_header_after_repaint(sides.binary);
                if mode && !pane.hunk.hunks.borrow().is_empty() {
                    pane.hunk.bar.set_visible(true);
                    pane.select_hunk(index);
                }
            }
        }
    ));
    pane
}

mod result_share {
    use gtk::glib;
    use gtk::prelude::*;
    use gtk::subclass::prelude::*;

    use super::result_share_height;

    mod imp {
        use super::*;

        #[derive(Default)]
        pub struct ResultShareLayout;

        #[glib::object_subclass]
        impl ObjectSubclass for ResultShareLayout {
            const NAME: &'static str = "GitManagerResultShareLayout";
            type Type = super::ResultShareLayout;
            type ParentType = gtk::LayoutManager;
        }

        impl ObjectImpl for ResultShareLayout {}

        impl LayoutManagerImpl for ResultShareLayout {
            fn measure(
                &self,
                widget: &gtk::Widget,
                orientation: gtk::Orientation,
                for_size: i32,
            ) -> (i32, i32, i32, i32) {
                let mut min = 0;
                let mut nat = 0;
                let mut child = widget.first_child();
                while let Some(node) = child {
                    let next = node.next_sibling();
                    if node.should_layout() {
                        let (child_min, child_nat, _, _) = node.measure(orientation, for_size);
                        if orientation == gtk::Orientation::Horizontal {
                            min = min.max(child_min);
                            nat = nat.max(child_nat);
                        } else {
                            min += child_min;
                            nat += child_nat;
                        }
                    }
                    child = next;
                }
                (min, nat, -1, -1)
            }

            fn allocate(&self, widget: &gtk::Widget, width: i32, height: i32, baseline: i32) {
                let mut top = None;
                let mut bottom = None;
                let mut child = widget.first_child();
                while let Some(node) = child {
                    let next = node.next_sibling();
                    if node.should_layout() {
                        if top.is_none() {
                            top = Some(node);
                        } else if bottom.is_none() {
                            bottom = Some(node);
                        }
                    }
                    child = next;
                }
                match (top, bottom) {
                    (Some(only), None) | (None, Some(only)) => {
                        only.allocate(width, height, baseline, None);
                    }
                    (Some(top), Some(bottom)) => {
                        let result_h = result_share_height(height).min(height.saturating_sub(1));
                        let top_h = (height - result_h).max(1);
                        top.allocate(width, top_h, baseline, None);
                        let shift = gtk::gsk::Transform::new()
                            .translate(&gtk::graphene::Point::new(0.0, top_h as f32));
                        bottom.allocate(width, result_h, baseline, Some(shift));
                    }
                    (None, None) => {}
                }
            }
        }
    }

    glib::wrapper! {
        pub struct ResultShareLayout(ObjectSubclass<imp::ResultShareLayout>)
            @extends gtk::LayoutManager;
    }

    impl ResultShareLayout {
        pub fn new() -> Self {
            glib::Object::new()
        }
    }
}

use result_share::ResultShareLayout;

/// **Result** height. Forty-five percent of the compare column, at least one pixel.
pub(crate) const RESULT_SHARE: f64 = 0.45;

/// **Result** height. Forty-five percent of the compare column, at least one pixel.
#[must_use]
pub(crate) fn result_share_height(total: i32) -> i32 {
    if total <= 0 {
        return 0;
    }
    ((f64::from(total) * RESULT_SHARE).round() as i32).max(1)
}

/// Margins that move a centered group so **Use Both** sits on the split.
/// `(start, end)`. A wider **Use Local** needs end margin; a wider **Use Pull** needs start.
#[must_use]
pub(crate) fn conflict_choice_margins(local_w: i32, pull_w: i32) -> (i32, i32) {
    if local_w > pull_w {
        (0, local_w - pull_w)
    } else {
        (pull_w - local_w, 0)
    }
}

fn widget_natural_width(widget: &impl gtk::prelude::WidgetExt) -> i32 {
    widget.measure(gtk::Orientation::Horizontal, -1).1
}

fn conflict_mark_button(icon_name: &str, label: &str, mark_class: &str) -> gtk::Button {
    let icon = gtk::Image::from_icon_name(icon_name);
    icon.set_pixel_size(16);
    icon.set_valign(gtk::Align::Center);
    icon.add_css_class(mark_class);
    let text = gtk::Label::new(Some(label));
    text.set_valign(gtk::Align::Center);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    row.append(&icon);
    row.append(&text);
    let button = gtk::Button::builder()
        .child(&row)
        .valign(gtk::Align::Center)
        .css_classes(["flat", "conflict-choice"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(label.into())]);
    button
}

fn conflict_icon_button(icon: &str, tip: &str) -> gtk::Button {
    let button = gtk::Button::builder()
        .icon_name(icon)
        .valign(gtk::Align::Center)
        .has_frame(false)
        .tooltip_text(tip)
        .css_classes(["flat", "circular"])
        .build();
    button.update_property(&[gtk::accessible::Property::Label(tip.into())]);
    button
}

fn utf8_char_offset(text: &str, byte: usize) -> i32 {
    let byte = floor_char_boundary(text, byte);
    text[..byte].chars().count() as i32
}

fn floor_char_boundary(text: &str, mut byte: usize) -> usize {
    if byte > text.len() {
        byte = text.len();
    }
    while byte > 0 && !text.is_char_boundary(byte) {
        byte -= 1;
    }
    byte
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
    header.add_css_class("preview-pane-header");
    header.set_hexpand(true);
    header.set_valign(gtk::Align::Center);
    header.set_margin_start(8);
    header.set_margin_end(8);
    header.set_margin_top(2);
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

pub(crate) fn bind_preview_display(view: &PreviewDiffView, settings: Option<&gio::Settings>) {
    let show_numbers = settings::show_line_numbers(settings);
    let wrap = settings::wrap_text(settings);
    view.set_show_line_numbers_visible(show_numbers);
    apply_preview_wrap(view.upcast_ref(), wrap);
    let Some(settings) = settings.cloned() else {
        return;
    };
    if settings::key_ready(&settings, KEY_SHOW_LINE_NUMBERS) {
        settings.connect_changed(
            Some(KEY_SHOW_LINE_NUMBERS),
            clone!(
                #[weak]
                view,
                move |settings, _| {
                    view.set_show_line_numbers_visible(settings::show_line_numbers(Some(settings)));
                }
            ),
        );
    }
    if settings::key_ready(&settings, KEY_WRAP_TEXT) {
        settings.connect_changed(
            Some(KEY_WRAP_TEXT),
            clone!(
                #[weak]
                view,
                move |settings, _| {
                    apply_preview_wrap(view.upcast_ref(), settings::wrap_text(Some(settings)));
                }
            ),
        );
    }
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

/// Added text is green. Deleted text is red. Both Local and Pull use these.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DiffTag {
    Added,
    Removed,
}

impl DiffTag {
    fn name(self) -> &'static str {
        match self {
            Self::Added => "diff-added",
            Self::Removed => "diff-removed",
        }
    }

    fn rgba(self) -> gtk::gdk::RGBA {
        match self {
            Self::Added => gtk::gdk::RGBA::new(0.34, 0.89, 0.54, 0.28),
            Self::Removed => gtk::gdk::RGBA::new(0.96, 0.38, 0.32, 0.28),
        }
    }
}

pub(crate) fn diff_mark_tag(kind: AlignKind) -> Option<DiffTag> {
    match kind {
        AlignKind::Added => Some(DiffTag::Added),
        AlignKind::Removed => Some(DiffTag::Removed),
        AlignKind::Context => None,
    }
}

pub(crate) fn ensure_diff_tags(buffer: &sourceview5::Buffer) {
    let table = buffer.tag_table();
    for paint in [DiffTag::Removed, DiffTag::Added] {
        if table.lookup(paint.name()).is_none() {
            let tag = gtk::TextTag::builder()
                .name(paint.name())
                .background_rgba(&paint.rgba())
                .build();
            table.add(&tag);
        }
    }
    let discarded = if let Some(tag) = table.lookup("diff-discarded") {
        tag
    } else {
        let tag = gtk::TextTag::builder()
            .name("diff-discarded")
            .style(gtk::pango::Style::Italic)
            .foreground_rgba(&gtk::gdk::RGBA::new(0.55, 0.55, 0.55, 1.0))
            .build();
        table.add(&tag);
        tag
    };
    let top = table.size().saturating_sub(1);
    if discarded.priority() != top {
        discarded.set_priority(top);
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

pub(crate) fn clear_hunk_current_tags(before: &sourceview5::Buffer, after: &sourceview5::Buffer) {
    for tag in ["hunk-current", "hunk-current-inline"] {
        before.remove_tag_by_name(tag, &before.start_iter(), &before.end_iter());
        after.remove_tag_by_name(tag, &after.start_iter(), &after.end_iter());
    }
}

pub(crate) fn apply_hunk_current_tags(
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

fn drop_choice_columns(
    pane: &PreviewPane,
    hunks: &[git::ConflictHunk],
    choices: &[Option<git::ConflictRegionChoice>],
) {
    let local = hunk_choice_column(pane.before_buf.line_count(), hunks, choices, true);
    let pull = hunk_choice_column(pane.after_buf.line_count(), hunks, choices, false);
    pane.before_view.set_hunk_choice_marks(&local);
    pane.after_view.set_hunk_choice_marks(&pull);
    let (local_time, pull_time) = pane
        .opened_repo
        .borrow()
        .as_deref()
        .and_then(|path| git::merge_commit_times(path).ok().flatten())
        .unwrap_or((0, 0));
    let local_numbers = merge_order_number_column(
        pane.before_buf.line_count(),
        hunks,
        choices,
        true,
        local_time,
        pull_time,
    );
    let pull_numbers = merge_order_number_column(
        pane.after_buf.line_count(),
        hunks,
        choices,
        false,
        local_time,
        pull_time,
    );
    pane.before_view.set_merge_order_lines(&local_numbers);
    pane.after_view.set_merge_order_lines(&pull_numbers);
}

fn merge_order_number_column(
    line_count: i32,
    hunks: &[git::ConflictHunk],
    choices: &[Option<git::ConflictRegionChoice>],
    local_pane: bool,
    local_time: i64,
    pull_time: i64,
) -> Vec<bool> {
    let mut marked = vec![false; line_count.max(0) as usize];
    for (hunk, choice) in hunks.iter().zip(choices.iter()) {
        let Some(choice) = choice else {
            continue;
        };
        if !git::both_line_number_marked(*choice, local_pane, local_time, pull_time) {
            continue;
        }
        let (start, end) = if local_pane {
            (hunk.local_start, hunk.local_end)
        } else {
            (hunk.pull_start, hunk.pull_end)
        };
        for line in start..end {
            if let Some(slot) = marked.get_mut(line) {
                *slot = true;
            }
        }
    }
    marked
}

fn hunk_choice_column(
    line_count: i32,
    hunks: &[git::ConflictHunk],
    choices: &[Option<git::ConflictRegionChoice>],
    local_pane: bool,
) -> Vec<Option<git::HunkLineSign>> {
    let mut marks = vec![None; line_count.max(0) as usize];
    for (hunk, choice) in hunks.iter().zip(choices.iter()) {
        let Some(choice) = choice else {
            continue;
        };
        let sign = git::hunk_line_sign(*choice, local_pane);
        let (start, end) = if local_pane {
            (hunk.local_start, hunk.local_end)
        } else {
            (hunk.pull_start, hunk.pull_end)
        };
        for line in start..end {
            if let Some(slot) = marks.get_mut(line) {
                *slot = Some(sign);
            }
        }
    }
    marks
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

pub(crate) fn scroll_preview_to_line(view: &PreviewDiffView, line: i32) {
    let buffer = view.buffer();
    let Some(iter) = buffer.iter_at_line(line) else {
        return;
    };
    if text_iter_is_visible(view, &iter) {
        return;
    }
    let mut iter = iter;
    view.scroll_to_iter(&mut iter, 0.0, false, 0.0, 0.0);
}

/// Chosen Result field: flush with the top of the pane, no extra margin.
/// A lower align scrolls past the field when little text remains below it.
#[must_use]
pub(crate) fn result_field_scroll_align() -> (f64, f64) {
    (0.0, 0.0)
}

fn text_iter_is_visible(view: &impl gtk::prelude::TextViewExt, iter: &gtk::TextIter) -> bool {
    let visible = view.visible_rect();
    if visible.height() <= 0 {
        return false;
    }
    let loc = view.iter_location(iter);
    let top = visible.y();
    let bottom = top + visible.height();
    loc.y() >= top && loc.y() + loc.height() <= bottom
}

fn apply_buffer_change_only(buffer: &sourceview5::Buffer, changed: &[bool], enabled: bool) {
    let tag = "diff-context-hidden";
    buffer.remove_tag_by_name(tag, &buffer.start_iter(), &buffer.end_iter());
    if !enabled {
        return;
    }
    for line in 0..changed.len() {
        if git::change_only_keeps_line(changed, line) {
            continue;
        }
        hide_buffer_line(buffer, line as i32);
    }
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
    for line in 0..changed.len() {
        if git::change_only_keeps_line(changed, line) {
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

/// Paint added spans green and deleted spans red. Context stays unmarked.
pub(crate) fn apply_diff_tags(buffer: &sourceview5::Buffer, marks: &[git::TextMark]) {
    ensure_diff_tags(buffer);
    for mark in marks {
        let Some(paint) = diff_mark_tag(mark.kind) else {
            continue;
        };
        if mark.start >= mark.end {
            continue;
        }
        let start = buffer.iter_at_offset(mark.start as i32);
        let end = buffer.iter_at_offset(mark.end as i32);
        buffer.apply_tag_by_name(paint.name(), &start, &end);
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
    if !align.pair_lines.get()
        || align.after_only.get()
        || align.busy.get()
        || !before.is_realized()
        || !after.is_realized()
    {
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
mod tests {
    use gtk::prelude::*;

    use super::{diff_mark_tag, DiffTag};
    use crate::git::AlignKind;

    #[test]
    fn use_both_sits_on_the_compare_split() {
        assert_eq!(super::conflict_choice_margins(80, 80), (0, 0));
        assert_eq!(super::conflict_choice_margins(90, 70), (0, 20));
        assert_eq!(super::conflict_choice_margins(70, 90), (20, 0));
        assert_eq!(super::result_share_height(0), 0);
        assert_eq!(super::result_share_height(900), 405);
        assert_eq!(super::result_share_height(100), 45);
    }

    #[test]
    fn preview_toolbar_counts_sit_left_of_edit_and_close() {
        const SRC: &str = include_str!("preview_host.rs");
        let before = SRC.find("let before_trailing").expect("before bar");
        let before_body = &SRC[before..before + 400];
        let removed = before_body
            .find("removed_counts")
            .expect("removed lines on the Before bar");
        let before_actions = before_body
            .find("&version_actions")
            .expect("Before actions");
        assert!(
            removed < before_actions,
            "removed lines sit on the right of Before, left of its actions"
        );
        let trailing = SRC.find("let after_trailing").expect("after bar");
        let body = &SRC[trailing..trailing + 700];
        let counts = body
            .find("added_counts")
            .expect("added lines on the After bar");
        let edit = body.find("&open_button").expect("Edit");
        let close = body.find("&version_close").expect("Close");
        assert!(
            counts < edit && edit < close,
            "added lines sit left of Edit, and Close stays to the right of Edit"
        );
        assert!(
            !body.contains("change-line-del") && !body.contains("removed_counts"),
            "removed lines stay off the After bar"
        );
        assert!(
            SRC.contains("text_line_changes"),
            "the figures count the lines in the open diff"
        );
        let changes = include_str!("files_changes.rs");
        let show = changes
            .find("pub(crate) fn show_change_sides")
            .expect("github");
        let show_body = &changes[show..show + 2800];
        assert!(
            show_body.contains("use_preview_line_counts(true)"),
            "a GitHub file shows the counts"
        );
        let tree = include_str!("../../host/linux/common/ui/files_tree.rs");
        let versions = tree
            .find("pub(crate) fn show_file_version_at")
            .expect("versions");
        let versions_body = &tree[versions..versions + 1200];
        assert!(
            versions_body.contains("use_preview_line_counts(true)"),
            "Versions shows the counts"
        );
        let history = include_str!("history_list.rs");
        let history_at = history
            .find("reload.preview.show_sides(&sides)")
            .expect("history");
        let history_body = &history[history_at.saturating_sub(200)..history_at + 200];
        assert!(
            history_body.contains("use_preview_line_counts(false)"),
            "History does not take the GitHub counts"
        );
    }

    #[gtk::test]
    fn line_change_only_keeps_two_lines_above_each_change() {
        let _windows = crate::test_support::window_permit();
        let text = "0\n1\n2\n3\n4\n5\n6\n7\n8\n9\n";
        let before = sourceview5::Buffer::new(None);
        let after = sourceview5::Buffer::new(None);
        before.set_text(text);
        after.set_text(text);
        super::ensure_diff_tags(&before);
        super::ensure_diff_tags(&after);
        let changed = [
            false, false, false, true, true, false, false, false, false, true,
        ];
        super::apply_change_only_visibility(&before, &after, &changed, true);
        let expect = [
            true, false, false, false, false, false, false, false, false, false,
        ];
        assert_eq!(
            hidden_lines(&before),
            expect,
            "two unchanged lines above and below a change stay visible"
        );
        assert_eq!(hidden_lines(&after), expect);
    }

    #[gtk::test]
    fn preview_line_counts_match_the_open_diff() {
        let _windows = crate::test_support::window_permit();
        let reload = crate::window::center_open::test_reload();
        let sides = crate::git::FileSides {
            path: "note.txt".into(),
            old_text: Some("a\nb\nc\n".into()),
            new_text: Some("a\nB\nc\nD\n".into()),
            binary: false,
        };
        reload.preview.use_preview_line_counts(true);
        reload.preview.show_sides(&sides);
        assert_eq!(
            count_label(&reload.preview.before_col, "change-line-del"),
            "-1",
            "removed lines sit on Before"
        );
        assert_eq!(
            count_label(&reload.preview.after_col, "change-line-add"),
            "+2",
            "added lines sit on After"
        );
        assert!(
            count_label(&reload.preview.after_col, "change-line-del").is_empty(),
            "After does not show the removed count"
        );
        assert!(
            count_label(&reload.preview.before_col, "change-line-add").is_empty(),
            "Before does not show the added count"
        );
        let binary = crate::git::FileSides {
            path: "pic.bin".into(),
            old_text: None,
            new_text: None,
            binary: true,
        };
        reload.preview.show_sides(&binary);
        assert!(
            count_label(&reload.preview.before_col, "change-line-del").is_empty()
                && count_label(&reload.preview.after_col, "change-line-add").is_empty(),
            "a binary file shows no number"
        );
    }

    fn hidden_lines(buffer: &sourceview5::Buffer) -> Vec<bool> {
        let tag = buffer
            .tag_table()
            .lookup("diff-context-hidden")
            .expect("hidden tag");
        (0..10)
            .map(|line| {
                buffer
                    .iter_at_line(line)
                    .is_some_and(|iter| iter.has_tag(&tag))
            })
            .collect()
    }

    fn count_label(root: &impl gtk::prelude::IsA<gtk::Widget>, class: &str) -> String {
        let root = root.upcast_ref::<gtk::Widget>();
        fn walk(widget: &gtk::Widget, class: &str) -> Option<String> {
            if widget.has_css_class(class) {
                if let Some(label) = widget.downcast_ref::<gtk::Label>() {
                    return Some(label.text().to_string());
                }
            }
            let mut child = widget.first_child();
            while let Some(node) = child {
                if let Some(text) = walk(&node, class) {
                    return Some(text);
                }
                child = node.next_sibling();
            }
            None
        }
        walk(root, class).unwrap_or_default()
    }

    #[test]
    fn result_overlay_measures_a_parented_child() {
        const SRC: &str = include_str!("preview_host.rs");
        let add = SRC
            .find("result_head.add_overlay(&conflict_choices)")
            .expect("overlay child");
        let measure = SRC
            .find("result_head.set_measure_overlay(&conflict_choices, true)")
            .expect("measure");
        assert!(add < measure);
    }

    #[test]
    fn result_text_keeps_its_scroll_without_a_later_jump() {
        const SRC: &str = include_str!("preview_host.rs");
        let start = SRC.find("fn set_conflict_result_text").expect("set result");
        let end = SRC[start..]
            .find("fn paint_result_added")
            .expect("paint added")
            + start;
        let body = &SRC[start..end];
        assert!(!body.contains("idle_add"));
        assert!(!body.contains("place_cursor"));
        let scroll = SRC
            .find("fn scroll_conflict_result")
            .expect("scroll result");
        let scroll_body = &SRC[scroll..scroll + 500];
        assert!(scroll_body.contains("place_cursor"));
        assert!(scroll_body.contains("scroll_to_mark"));
        assert!(!scroll_body.contains("scroll_to_iter"));
        assert_eq!(super::result_field_scroll_align(), (0.0, 0.0));
    }

    #[test]
    fn added_text_is_green_and_deleted_text_is_red() {
        assert_eq!(diff_mark_tag(AlignKind::Added), Some(DiffTag::Added));
        assert_eq!(diff_mark_tag(AlignKind::Removed), Some(DiffTag::Removed));
        assert_eq!(diff_mark_tag(AlignKind::Context), None);
        assert_eq!(DiffTag::Added.name(), "diff-added");
        assert_eq!(DiffTag::Removed.name(), "diff-removed");
        let added = DiffTag::Added.rgba();
        let removed = DiffTag::Removed.rgba();
        assert!(added.green() > added.red() && added.green() > added.blue());
        assert!(removed.red() > removed.green() && removed.red() > removed.blue());
    }

    #[test]
    fn conflict_compare_paints_both_panes_green_and_red() {
        let ancestor = Some("keep\nshared\n");
        let local = crate::git::align_commit_record(ancestor, Some("keep\nlocal-line\n"));
        let pull = crate::git::align_commit_record(ancestor, Some("keep\npull-line\n"));
        assert!(!local.text.contains("pull-line"));
        assert!(!pull.text.contains("local-line"));
        assert_eq!(
            local
                .marks
                .iter()
                .map(|mark| diff_mark_tag(mark.kind))
                .collect::<Vec<_>>(),
            vec![Some(DiffTag::Removed), Some(DiffTag::Added)]
        );
        assert_eq!(
            pull.marks
                .iter()
                .map(|mark| diff_mark_tag(mark.kind))
                .collect::<Vec<_>>(),
            vec![Some(DiffTag::Removed), Some(DiffTag::Added)]
        );
        let src = include_str!("preview_host.rs");
        let start = src.find("fn show_sides_with_bytes").expect("show sides");
        let end = src[start..]
            .find("fn try_show_media")
            .expect("try_show_media")
            + start;
        let body = &src[start..end];
        assert!(body.contains("align_commit_record"));
        assert!(!body.contains("align_conflict_sides"));
        assert!(body.contains("apply_diff_tags(&self.before_buf"));
        assert!(body.contains("apply_diff_tags(&self.after_buf"));
        assert!(!body.contains("apply_highlight_tags"));
        assert!(!body.contains("diff-highlight"));
    }

    #[test]
    fn media_and_work_pages_switch_in_one_helper() {
        const HOST: &str = include_str!("preview_host.rs");
        const EDITOR: &str = include_str!("../../host/linux/common/worktree/editor.rs");
        let media_child = ["self.stack.set_visible_child_name(\"", "media\");"].concat();
        let media_seq = [
            "self.clear_hunk_chrome();",
            "self.before_buf.set_text(\"\");",
            "self.after_buf.set_text(\"\");",
            media_child.as_str(),
        ]
        .join("\n        ");
        let media_owner = ["fn show_media_", "page"].concat();
        let media_at = HOST.find(&media_owner).expect("media page");
        let media_next = HOST[media_at..]
            .find("\n    fn ")
            .or_else(|| HOST[media_at..].find("\nimpl "))
            .expect("after media page");
        let media_body = &HOST[media_at..media_at + media_next];
        assert!(media_body.contains(&media_seq), "{media_body}");
        assert_eq!(HOST.matches(media_seq.as_str()).count(), 1);
        let media_call = ["self.show_media_", "page()"].concat();
        assert_eq!(HOST.matches(media_call.as_str()).count(), 2);

        let work_child = ["self.present_preview_page(\"", "work\");"].concat();
        let work_seq = [work_child.as_str(), "self.set_md_mode_chrome(md);"].join("\n        ");
        let work_owner = ["fn show_work_", "page"].concat();
        let work_at = EDITOR.find(&work_owner).expect("work page");
        let work_next = EDITOR[work_at..]
            .find("\n    /// Window owns")
            .expect("after work page");
        let work_body = &EDITOR[work_at..work_at + work_next];
        assert!(work_body.contains(&work_seq), "{work_body}");
        assert_eq!(EDITOR.matches(work_seq.as_str()).count(), 1);
        let work_call = ["self.show_work_", "page("].concat();
        assert_eq!(EDITOR.matches(work_call.as_str()).count(), 3);
    }
}
