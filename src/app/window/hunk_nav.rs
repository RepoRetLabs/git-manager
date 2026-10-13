//! Opt-in hunk staging chrome: header toggle and a floating preview nav.

use std::cell::{Cell, RefCell};
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::glib;
use gtk::glib::clone;
use gtk::prelude::{ButtonExt, ToggleButtonExt, WidgetExt};

use super::*;
use crate::git::{self};

/// Widgets and session state for hunk review. Parsing runs only after the
/// header toggle is on, so a file preview is not hunk-staging by default.
#[derive(Clone)]
pub(crate) struct HunkNav {
    pub(crate) toggle: gtk::ToggleButton,
    pub(crate) bar: gtk::Box,
    pub(crate) label: gtk::Label,
    pub(crate) prev: gtk::Button,
    pub(crate) next: gtk::Button,
    pub(crate) stage: gtk::Button,
    pub(crate) unstage: gtk::Button,
    pub(crate) discard: gtk::Button,
    pub(crate) close: gtk::Button,
    pub(crate) index: Rc<Cell<usize>>,
    pub(crate) count: Rc<Cell<usize>>,
    pub(crate) hunks: Rc<RefCell<Vec<git::DiffHunk>>>,
    pub(crate) side: Rc<Cell<Option<git::StatusSide>>>,
    pub(crate) mode: Rc<Cell<bool>>,
    pub(crate) bound: Rc<Cell<bool>>,
    pub(crate) syncing: Rc<Cell<bool>>,
}

/// Header toggle: GitHub text diffs only.
#[must_use]
pub(crate) fn hunk_toggle_visible(github_tab: bool, binary: bool) -> bool {
    github_tab && !binary
}

/// Floating nav: only after the user turns hunk staging on.
#[must_use]
pub(crate) fn hunk_nav_visible(mode: bool, binary: bool, hunk_count: usize) -> bool {
    mode && !binary && hunk_count > 0
}

#[must_use]
pub(crate) fn hunk_nav_label(index: usize, count: usize) -> String {
    if count == 0 {
        return "No hunks".to_string();
    }
    format!("Hunk {} of {count}", index.min(count - 1) + 1)
}

#[must_use]
pub(crate) fn hunk_toggle_tooltip() -> &'static str {
    "Manual hunk stage selection"
}

#[must_use]
pub(crate) fn hunk_toggle_icon() -> &'static str {
    "edit-select-symbolic"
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
enum HunkVerb {
    Stage,
    Unstage,
    Discard,
}

pub(crate) fn build_hunk_nav() -> HunkNav {
    let toggle_icon = gtk::Image::from_icon_name(hunk_toggle_icon());
    toggle_icon.set_pixel_size(16);
    let toggle = gtk::ToggleButton::builder()
        .child(&toggle_icon)
        .has_frame(false)
        .valign(gtk::Align::Center)
        .tooltip_text(hunk_toggle_tooltip())
        .css_classes(["flat", "circular", "preview-hunk-toggle"])
        .visible(false)
        .build();
    toggle.update_property(&[gtk::accessible::Property::Label(hunk_toggle_tooltip())]);
    let label = gtk::Label::builder()
        .label("Hunk 1 of 1")
        .css_classes(["caption"])
        .build();
    let prev = icon_button("go-up-symbolic", "Previous hunk");
    let next = icon_button("go-down-symbolic", "Next hunk");
    let stage = icon_button("list-add-symbolic", "Stage hunk");
    let unstage = icon_button("list-remove-symbolic", "Unstage hunk");
    let discard = icon_button("edit-undo-symbolic", "Discard hunk");
    let close = icon_button("window-close-symbolic", "Close hunks");
    prev.set_sensitive(false);
    next.set_sensitive(false);
    stage.set_visible(false);
    unstage.set_visible(false);
    discard.set_visible(false);
    let bar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    bar.add_css_class("preview-hunk-nav");
    bar.set_halign(gtk::Align::Center);
    bar.set_valign(gtk::Align::End);
    bar.set_hexpand(false);
    bar.set_vexpand(false);
    bar.set_margin_bottom(16);
    bar.set_margin_start(12);
    bar.set_margin_end(12);
    bar.set_visible(false);
    bar.set_can_target(true);
    bar.append(&label);
    bar.append(&prev);
    bar.append(&next);
    bar.append(&stage);
    bar.append(&unstage);
    bar.append(&discard);
    bar.append(&close);
    HunkNav {
        toggle,
        bar,
        label,
        prev,
        next,
        stage,
        unstage,
        discard,
        close,
        index: Rc::new(Cell::new(0)),
        count: Rc::new(Cell::new(0)),
        hunks: Rc::new(RefCell::new(Vec::new())),
        side: Rc::new(Cell::new(None)),
        mode: Rc::new(Cell::new(false)),
        bound: Rc::new(Cell::new(false)),
        syncing: Rc::new(Cell::new(false)),
    }
}

fn icon_button(icon: &str, tooltip: &str) -> gtk::Button {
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

impl PreviewPane {
    pub(crate) fn present_hunk_toggle(&self, github_tab: bool, binary: bool) {
        let show = hunk_toggle_visible(github_tab, binary);
        self.hunk.toggle.set_visible(show);
        self.hunk.toggle.set_sensitive(show);
        if !show {
            self.hide_hunk_nav();
        }
    }

    /// `show_sides` hides the floating nav; keep the header toggle if GitHub.
    pub(crate) fn restore_hunk_header_after_repaint(&self, binary: bool) {
        self.present_hunk_toggle(self.hunk.side.get().is_some(), binary);
    }

    pub(crate) fn hide_hunk_nav(&self) {
        self.hunk.bar.set_visible(false);
        self.hunk.prev.set_sensitive(false);
        self.hunk.next.set_sensitive(false);
        self.hunk.stage.set_visible(false);
        self.hunk.unstage.set_visible(false);
        self.hunk.discard.set_visible(false);
        clear_hunk_current_tags(&self.before_buf, &self.after_buf);
    }

    pub(crate) fn clear_hunk_chrome(&self) {
        self.hide_hunk_nav();
        self.hunk.toggle.set_visible(false);
        self.hunk.toggle.set_sensitive(false);
        self.hunk.index.set(0);
        self.hunk.count.set(0);
        self.hunk.hunks.borrow_mut().clear();
        self.hunk.side.set(None);
        self.hunk.label.set_label(&hunk_nav_label(0, 0));
    }

    pub(crate) fn bind_hunk_actions(&self, reload: &HistoryReload) {
        if self.hunk.bound.get() {
            return;
        }
        self.hunk.bound.set(true);
        let pane = self.clone();
        self.hunk.toggle.connect_toggled(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |toggle| {
                if pane.hunk.syncing.get() {
                    return;
                }
                if toggle.is_active() {
                    let side = pane.hunk.side.get().or_else(|| {
                        reload
                            .changes
                            .current
                            .borrow()
                            .as_ref()
                            .map(|(_, side)| *side)
                    });
                    let Some(side) = side else {
                        pane.set_hunk_mode(false);
                        return;
                    };
                    pane.enter_hunk_mode(&reload, side);
                } else {
                    pane.leave_hunk_mode();
                }
            }
        ));
        self.hunk.prev.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.step_hunk(-1)
        ));
        self.hunk.next.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.step_hunk(1)
        ));
        self.hunk.stage.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |_| apply_preview_hunk(&pane, &reload, HunkVerb::Stage)
        ));
        self.hunk.unstage.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |_| apply_preview_hunk(&pane, &reload, HunkVerb::Unstage)
        ));
        self.hunk.discard.connect_clicked(clone!(
            #[strong]
            pane,
            #[strong]
            reload,
            move |button| confirm_discard_hunk(&pane, &reload, button)
        ));
        self.hunk.close.connect_clicked(clone!(
            #[strong]
            pane,
            move |_| pane.set_hunk_mode(false)
        ));
    }

    pub(crate) fn enter_hunk_mode(&self, reload: &HistoryReload, side: git::StatusSide) {
        let Some(repo) = reload.opened_repo.borrow().clone() else {
            self.set_hunk_mode(false);
            return;
        };
        let Some(rel) = self.current_path.borrow().clone() else {
            self.set_hunk_mode(false);
            return;
        };
        match git::list_hunks(&repo, Path::new(&rel), side) {
            Ok(listed) if hunk_nav_visible(true, listed.binary, listed.hunks.len()) => {
                self.hunk.mode.set(true);
                self.sync_hunk_toggle(true);
                self.hunk.side.set(Some(side));
                self.hunk.index.set(0);
                self.hunk.count.set(listed.hunks.len());
                self.hunk.hunks.replace(listed.hunks);
                self.hunk.bar.set_visible(true);
                self.select_hunk(0);
            }
            Ok(_) => {
                reload
                    .overlay
                    .add_toast(adw::Toast::new("No hunks in this file."));
                self.set_hunk_mode(false);
            }
            Err(err) => {
                reload
                    .overlay
                    .add_toast(adw::Toast::new(&format!("Could not list hunks: {err}")));
                self.set_hunk_mode(false);
            }
        }
    }

    pub(crate) fn leave_hunk_mode(&self) {
        self.hunk.mode.set(false);
        self.sync_hunk_toggle(false);
        self.hide_hunk_nav();
        self.hunk.hunks.borrow_mut().clear();
        self.hunk.count.set(0);
        self.hunk.index.set(0);
        self.hunk.label.set_label(&hunk_nav_label(0, 0));
    }

    fn set_hunk_mode(&self, on: bool) {
        self.hunk.mode.set(on);
        self.sync_hunk_toggle(on);
        if !on {
            self.hide_hunk_nav();
            self.hunk.hunks.borrow_mut().clear();
            self.hunk.count.set(0);
            self.hunk.index.set(0);
        }
    }

    fn sync_hunk_toggle(&self, on: bool) {
        if self.hunk.toggle.is_active() == on {
            return;
        }
        self.hunk.syncing.set(true);
        self.hunk.toggle.set_active(on);
        self.hunk.syncing.set(false);
    }

    pub(crate) fn step_hunk(&self, delta: i32) {
        let n = self.hunk.count.get();
        if n == 0 {
            return;
        }
        let next = self.hunk.index.get() as i32 + delta;
        if next < 0 || (next as usize) >= n {
            return;
        }
        self.select_hunk(next as usize);
    }

    pub(crate) fn select_hunk(&self, index: usize) {
        let n = self.hunk.count.get();
        if n == 0 {
            return;
        }
        self.hunk.index.set(index.min(n - 1));
        self.sync_hunk_chrome();
        self.focus_current_hunk();
    }

    fn sync_hunk_chrome(&self) {
        let n = self.hunk.count.get();
        let i = self.hunk.index.get();
        self.hunk.label.set_label(&hunk_nav_label(i, n));
        self.hunk.prev.set_sensitive(i > 0);
        self.hunk.next.set_sensitive(n > 0 && i + 1 < n);
        match self.hunk.side.get() {
            Some(git::StatusSide::Unstaged) => {
                self.hunk.stage.set_visible(true);
                self.hunk.unstage.set_visible(false);
                self.hunk.discard.set_visible(true);
            }
            Some(git::StatusSide::Staged) => {
                self.hunk.stage.set_visible(false);
                self.hunk.unstage.set_visible(true);
                self.hunk.discard.set_visible(false);
            }
            None => {
                self.hunk.stage.set_visible(false);
                self.hunk.unstage.set_visible(false);
                self.hunk.discard.set_visible(false);
            }
        }
    }

    pub(crate) fn focus_current_hunk(&self) {
        if !self.hunk.mode.get() {
            return;
        }
        let Some(sides) = self.last_sides.borrow().clone() else {
            return;
        };
        let Some(hunk) = self.hunk.hunks.borrow().get(self.hunk.index.get()).copied() else {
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
}

#[cfg(test)]
pub(crate) fn build_discard_hunk_dialog(path: &str) -> adw::AlertDialog {
    let dialog = adw::AlertDialog::builder()
        .heading(discard_hunk_heading())
        .body(discard_hunk_body(path))
        .build();
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("discard", "Discard");
    dialog.set_response_appearance("discard", adw::ResponseAppearance::Destructive);
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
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
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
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
                apply_preview_hunk(&pane, &reload, HunkVerb::Discard);
            }
        ),
    );
    dialog.present(Some(trigger));
}

fn apply_preview_hunk(pane: &PreviewPane, reload: &HistoryReload, verb: HunkVerb) {
    if !pane.hunk.mode.get() {
        return;
    }
    let Some(repo) = pane.opened_repo.borrow().clone() else {
        return;
    };
    let Some(rel) = pane.current_path.borrow().clone() else {
        return;
    };
    let Some(side) = pane.hunk.side.get() else {
        return;
    };
    let allowed = match verb {
        HunkVerb::Stage | HunkVerb::Discard => side == git::StatusSide::Unstaged,
        HunkVerb::Unstage => side == git::StatusSide::Staged,
    };
    if !allowed {
        return;
    }
    let index = pane.hunk.index.get();
    let result = match verb {
        HunkVerb::Stage => git::stage_hunk(&repo, Path::new(&rel), index),
        HunkVerb::Unstage => git::unstage_hunk(&repo, Path::new(&rel), index),
        HunkVerb::Discard => git::discard_hunk(&repo, Path::new(&rel), index),
    };
    match result {
        Ok(()) => {
            refresh_changes(reload);
            reselect_change_preview(reload);
        }
        Err(err) => {
            let message = match verb {
                HunkVerb::Discard => format!("Could not discard hunk: {err}"),
                HunkVerb::Stage | HunkVerb::Unstage => {
                    format!("Could not update index: {err}")
                }
            };
            reload.overlay.add_toast(adw::Toast::new(&message));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{
        discard_hunk_body, discard_hunk_heading, hunk_nav_label, hunk_nav_visible,
        hunk_toggle_visible,
    };

    #[test]
    fn hunk_toggle_only_github_text() {
        assert!(hunk_toggle_visible(true, false));
        assert!(!hunk_toggle_visible(false, false));
        assert!(!hunk_toggle_visible(true, true));
        assert_eq!(super::hunk_toggle_tooltip(), "Manual hunk stage selection");
        assert_eq!(super::hunk_toggle_icon(), "edit-select-symbolic");
        let icon = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("data/icons/hicolor/scalable/actions/edit-select-symbolic.svg");
        assert!(icon.is_file(), "vendored icon missing: {}", icon.display());
    }

    #[test]
    fn hunk_nav_only_when_mode_on_with_hunks() {
        assert!(hunk_nav_visible(true, false, 1));
        assert!(!hunk_nav_visible(false, false, 3));
        assert!(!hunk_nav_visible(true, true, 2));
        assert!(!hunk_nav_visible(true, false, 0));
    }

    #[test]
    fn hunk_nav_label_is_one_based() {
        assert_eq!(hunk_nav_label(0, 3), "Hunk 1 of 3");
        assert_eq!(hunk_nav_label(2, 3), "Hunk 3 of 3");
        assert_eq!(hunk_nav_label(0, 0), "No hunks");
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
