//! The R9.4 chooser on Pull (staged choice, build order step 9 addendum).
//!
//! When Pull stops on staged paths that GitHub also changed, each path gets
//! one dialog: Your version beside GitHub version, and Keep mine, Take
//! theirs or Open in editor. Cancel is the default and the close response,
//! because Take theirs discards. Open in editor is hidden for a staged
//! deletion. After the last answer, Pull runs again with the answers.

use std::path::{Path, PathBuf};
use std::rc::Rc;

use adw::prelude::*;

use super::confirm_keys::{apply_confirm_keys, ConfirmDefault};
use super::session::HistoryReload;
use crate::git;

/// Toast when the user cancels the chooser. Nothing was pulled.
pub(crate) const PULL_CHOOSER_CANCELLED: &str = "Pull cancelled. Nothing changed.";

/// What the Pull worker hands back to the UI thread.
pub(crate) enum PullStep {
    /// Pull finished (or stopped with conflicts) as before.
    Done(git::ContinuePull),
    /// Pull stopped before changing anything: these staged paths need an answer.
    Chooser(Vec<String>),
    /// Linked history diverged; review it without changing the branch.
    Diverged(git::DivergenceReview),
    SourceUpdate(Box<git::SourceUpdatePlan>),
    SourceVerification(String),
    /// A repair journal needs inspection; do not continue Pull or Push.
    RepairPending(String),
}

/// A staged overlap becomes the chooser; anything else keeps its text.
pub(crate) fn pull_step(
    pulled: Result<git::ContinuePull, git::PullError>,
) -> Result<PullStep, String> {
    match pulled {
        Ok(done) => Ok(PullStep::Done(done)),
        Err(git::PullError::StagedOverlap(overlap)) => {
            Ok(PullStep::Chooser(overlap.paths().to_vec()))
        }
        Err(git::PullError::LinkedDivergence(review)) => Ok(PullStep::Diverged(*review)),
        Err(git::PullError::SourceUpdate(plan)) => Ok(PullStep::SourceUpdate(plan)),
        Err(git::PullError::SourceVerification(message)) => {
            Ok(PullStep::SourceVerification(message))
        }
        Err(git::PullError::RepairPending(message)) => Ok(PullStep::RepairPending(message)),
        Err(err) => Err(err.to_string()),
    }
}

fn divergence_text(repo: &Path, review: &git::DivergenceReview) -> String {
    let mut text = format!(
        "Repository: {}\nBranch: {}\nClone source: {}\nConfigured tracking ref: {}\nLocal tip: {}\nLocal tracking tip (may be stale): {}\n\n",
        repo.display(),
        review.branch,
        review.source.as_deref().unwrap_or("(unknown)"),
        review.upstream_ref.as_deref().unwrap_or("(not configured)"),
        review.head,
        review.upstream
    );
    if review.incomplete {
        text.push_str("This review is incomplete. Inspect the complete history with Git.\n\n");
    }
    if review.commit_trees_match {
        text.push_str("Tracked commit trees are identical. ");
    } else {
        text.push_str("Tracked commit trees differ. ");
    }
    text.push_str(
        "This compares only the displayed commits, not the worktree or submodule contents; \
         it is not a safety check.\n\n",
    );
    for issue in &review.preflight_issues {
        text.push_str(&format!("Repair blocker: {issue}\n"));
    }
    match review.upstream_matches_source {
        Some(false) => text.push_str(
            "The configured upstream fetch URL does not match the saved clone source.\n\n",
        ),
        Some(true) => text.push_str(
            "The configured upstream URL matches the saved clone source.\n\n",
        ),
        None => text.push_str(
            "The configured upstream source could not be verified; the tracking tip may be stale.\n\n",
        ),
    }
    match review.fetch_advertisement_matches_tracking {
        Some(true) => text.push_str(
            "The GitHub API-confirmed source branch tip matches the same-fetch advertisement, \
             and the tracking ref matches that commit. ",
        ),
        Some(false) => text.push_str(
            "The GitHub API confirmed the source branch tip, but the tracking ref differs from \
             the selected fetch's advertised tip. ",
        ),
        None => text.push_str(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch. ",
        ),
    }
    text.push_str("This does not make branch repair safe.\n\n");
    if review.legacy_metadata_candidate {
        text.push_str(
            "The local commits match a legacy Git Manager metadata pattern. This is not \
             authenticated and does not prove that removing them is safe.\n\n",
        );
    }
    for commit in &review.commits {
        text.push_str(&format!("{}  {}\n", commit.oid, commit.subject));
        if commit.legacy_signature {
            text.push_str("(Message matches an old Git Manager format; this does not prove its contents are safe to remove.)\n");
        }
        if commit.incomplete {
            text.push_str("(Diff incomplete; inspect this commit with Git.)\n");
        }
        for path in &commit.paths {
            text.push_str(&format!("Affected: {path}\n"));
        }
        text.push_str(&commit.patch);
        text.push('\n');
    }
    text.push_str(&format!(
        "\nReviewing did not change your branch or files. The preceding Pull may have fetched updates.\n\n\
         This application cannot safely realign this history yet. Save backup preserves the \
         committed local tip as a private Git ref. It does not preserve uncommitted or unsaved \
         work or submodule repositories; preserve a copy of the repository and review all local changes before resolving \
         this manually. To list saved backup refs, run in this repository:\n\n\
         git for-each-ref refs/git-manager/repair-backups/\n\n\
         After saving the backup, you can also make the reviewed tip visible as a branch without \
         checking it out:\n\n\
         git branch recovery/legacy {}\n\n\
         If that branch name already exists, choose another name. Keep the original repository \
         and preserve a complete copy before any manual recovery; review committed, staged, \
         unstaged, untracked and ignored files first. A separate clone is not a recovery of this \
         repository or its local-only work. Back up submodules and unsaved editor work separately.\n\n\
         Even a non-forcing checkout can overwrite a concurrent edit: other editors or processes can change files during checkout. \
         Stop them and preserve your work separately before any manual operation.\n\n\
         Do not reset, rebase or force-push until you have verified your backup and understand \
         all the changes. Unsaved, untracked and staged work is not protected by a Git ref.",
        review.head
    ));
    safe_display_text(&text)
}

fn safe_display_text(text: &str) -> String {
    let mut safe = String::with_capacity(text.len());
    for ch in text.chars() {
        if (ch.is_control() && !matches!(ch, '\n' | '\t'))
            || matches!(ch, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
        {
            use std::fmt::Write;
            write!(safe, "\\u{{{:x}}}", u32::from(ch)).expect("write to string");
        } else {
            safe.push(ch);
        }
    }
    safe
}

fn build_source_verification_dialog(message: &str) -> adw::AlertDialog {
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    view.buffer().set_text(&safe_display_text(message));
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_width(480)
        .min_content_height(160)
        .max_content_height(400)
        .child(&view)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Source update paused")
        .body("No source files were replaced. The preceding fetch may have updated Git objects and tracking refs. Read the reason below before trying again.")
        .extra_child(&scroll)
        .prefer_wide_layout(true)
        .build();
    dialog.add_response("cancel", "Close");
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

pub(crate) fn present_source_verification(reload: &HistoryReload, message: &str) {
    build_source_verification_dialog(message).present(Some(&reload.overlay));
}

pub(crate) fn present_repair_pending(reload: &HistoryReload, message: &str) {
    let text = format!(
        "{}\n\nPreserve a complete copy of this repository, including uncommitted and \
         ignored files, the Git directory, and any separate submodule or unsaved editor work. \
         Review the branch, backup ref, index, clone state and worktree before deciding how \
         to recover. This application cannot yet resolve a repair journal; do not remove it \
         or use a reset to force recovery.",
        safe_display_text(message)
    );
    let view = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    view.buffer().set_text(&text);
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_width(600)
        .min_content_height(240)
        .max_content_height(500)
        .child(&view)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Repository operation stopped")
        .body("Do not retry automatically. A fetch or partial replacement may already have occurred; read the details below.")
        .extra_child(&scroll)
        .prefer_wide_layout(true)
        .build();
    dialog.add_response("cancel", "Close");
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog.present(Some(&reload.overlay));
}

pub(crate) fn start_source_update(
    reload: &HistoryReload,
    repo: &Path,
    plan: git::SourceUpdatePlan,
) {
    start_source_update_with_lookup(
        reload,
        repo,
        plan,
        crate::host::linux::common::github::AnonymousSoup3Lookup,
    );
}

fn start_source_update_with_lookup(
    reload: &HistoryReload,
    repo: &Path,
    plan: git::SourceUpdatePlan,
    lookup: impl crate::github::AnonymousLookup + Send + 'static,
) {
    let next = reload.clone();
    let path = repo.to_path_buf();
    let guard = match next
        .repo_busy
        .begin(&path, super::repo_busy::BusyKind::Pulling)
    {
        Ok(guard) => guard,
        Err(kind) => {
            next.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                &crate::recents::basename_label(&path),
                kind,
            )));
            return;
        }
    };
    if next.opened_repo.borrow().as_ref() == Some(&path) {
        let has_result = !next.preview.conflict_leases.borrow().is_empty();
        if has_result {
            next.post_toast(adw::Toast::new(
                "Close conflict comparisons before updating from source. No source files were replaced.",
            ));
            return;
        }
        if let Err(message) = next.editor.close_saved_buffers_for_source_update() {
            next.post_toast(adw::Toast::new(&message));
            return;
        }
    }
    let source_files = plan.source_file_count();
    let recovery_files = plan.recovery_file_count();
    let overall = recovery_files.saturating_add(source_files);
    super::repo_watch::begin_push_progress(
        &next,
        &path,
        &git::source_update_waiting_copy(plan.source_commit_count(), source_files),
        false,
    );
    let (tx, rx) = std::sync::mpsc::channel();
    let progress_tx = tx.clone();
    std::thread::spawn(move || {
        let result = git::apply_source_update_reporting(&plan, &lookup, &mut |tick| {
            let _ = progress_tx.send(SourceUpdateMsg::Progress(tick));
        });
        let _ = tx.send(SourceUpdateMsg::Finished(result));
    });
    let mut guard = Some(guard);
    gtk::glib::timeout_add_local(std::time::Duration::from_millis(50), move || loop {
        match rx.try_recv() {
            Ok(SourceUpdateMsg::Progress(tick)) => {
                let done = match tick.step {
                    git::SourceUpdateStep::Recovery => tick.current,
                    git::SourceUpdateStep::Files => recovery_files.saturating_add(tick.current),
                };
                super::repo_watch::paint_transfer_count(
                    &next,
                    &path,
                    &git::source_update_progress_copy(tick),
                    done,
                    overall,
                );
            }
            Ok(SourceUpdateMsg::Finished(result)) => {
                guard.take();
                if result.is_ok() {
                    super::files_changes::note_github_sync_settled(&next, &path);
                }
                super::repo_watch::finish_push_progress(&next, &path, false);
                match result {
                    Ok(backup) => {
                        next.post_toast(adw::Toast::new(&format!(
                            "Updated from source. Recovery copy: {}",
                            backup.display()
                        )));
                        if next.opened_repo.borrow().as_ref() == Some(&path) {
                            super::repo_watch::schedule_local_refresh(&next);
                            super::files_tree::refresh_tree(&next);
                        }
                    }
                    Err(message) => present_repair_pending(&next, &message),
                }
                super::library_picker::paint_catalog_pull_push_if_open(&next, &path);
                return gtk::glib::ControlFlow::Break;
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                return gtk::glib::ControlFlow::Continue;
            }
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                guard.take();
                super::repo_watch::finish_push_progress(&next, &path, false);
                present_repair_pending(
                        &next,
                        "Source update worker stopped. Preserve the repository and inspect recovery data.",
                    );
                return gtk::glib::ControlFlow::Break;
            }
        }
    });
}

enum SourceUpdateMsg {
    Progress(git::SourceUpdateProgress),
    Finished(Result<PathBuf, String>),
}

fn build_divergence_review_dialog(repo: &Path, review: &git::DivergenceReview) -> adw::AlertDialog {
    let text = gtk::TextView::builder()
        .editable(false)
        .cursor_visible(false)
        .monospace(true)
        .wrap_mode(gtk::WrapMode::WordChar)
        .build();
    text.buffer().set_text(&divergence_text(repo, review));
    let scroll = gtk::ScrolledWindow::builder()
        .min_content_width(600)
        .min_content_height(300)
        .max_content_height(500)
        .child(&text)
        .build();
    let dialog = adw::AlertDialog::builder()
        .heading("Review local history")
        .body("Pull stopped because the local and upstream histories diverged.")
        .prefer_wide_layout(true)
        .extra_child(&scroll)
        .build();
    dialog.add_response("cancel", "Close");
    dialog.add_response("backup", "Save backup");
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

/// Present history and offer a backup ref without starting a Pull or Push.
pub(crate) fn present_divergence_review(
    reload: &HistoryReload,
    repo: &Path,
    review: git::DivergenceReview,
) {
    let dialog = build_divergence_review_dialog(repo, &review);
    let path = repo.to_path_buf();
    let next = reload.clone();
    dialog.connect_response(None, move |_, response| {
        if response != "backup" {
            return;
        }
        let guard = match next
            .repo_busy
            .begin(&path, super::repo_busy::BusyKind::Pulling)
        {
            Ok(guard) => guard,
            Err(kind) => {
                let name = crate::recents::basename_label(&path);
                next.post_toast(adw::Toast::new(&super::repo_busy::busy_refusal(
                    &name, kind,
                )));
                return;
            }
        };
        let workdir = path.clone();
        let review = review.clone();
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let result = git::create_divergence_backup(&workdir, &review);
            let _ = tx.send(result);
        });
        let next = next.clone();
        let mut guard = Some(guard);
        gtk::glib::timeout_add_local(std::time::Duration::from_millis(50), move || {
            match rx.try_recv() {
                Ok(result) => {
                    guard.take();
                    let message = match result {
                        Ok(name) => format!("Saved recovery ref {name}"),
                        Err(err) => format!("Could not save backup: {err}"),
                    };
                    next.post_toast(adw::Toast::new(&message));
                    gtk::glib::ControlFlow::Break
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => gtk::glib::ControlFlow::Continue,
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    guard.take();
                    next.post_toast(adw::Toast::new("Could not save backup: worker stopped"));
                    gtk::glib::ControlFlow::Break
                }
            }
        });
    });
    dialog.present(Some(&reload.overlay));
}

/// The answer for a response id. Cancel and close are `None`.
pub(crate) fn choice_for_response(id: &str) -> Option<git::StagedChoice> {
    match id {
        "keep" => Some(git::StagedChoice::KeepMine),
        "theirs" => Some(git::StagedChoice::TakeTheirs),
        "editor" => Some(git::StagedChoice::OpenInEditor),
        _ => None,
    }
}

/// One side's size line under its column title.
fn side_line(bytes: Option<u64>, gone: &str) -> String {
    match bytes {
        Some(1) => "1 byte".to_string(),
        Some(n) => format!("{n} bytes"),
        None => gone.to_string(),
    }
}

fn side_column(title: &str, line: &str) -> gtk::Box {
    let col = gtk::Box::new(gtk::Orientation::Vertical, 4);
    col.set_hexpand(false);
    col.append(
        &gtk::Label::builder()
            .label(title)
            .css_classes(["heading"])
            .halign(gtk::Align::Start)
            .build(),
    );
    col.append(
        &gtk::Label::builder()
            .label(line)
            .css_classes(["caption", "dim-label"])
            .halign(gtk::Align::Start)
            .build(),
    );
    col
}

/// The dialog for one path. Labels are plain (not selectable), so no body
/// text is selected when it opens; Cancel is the default (kit dialog rule).
pub(crate) fn build_staged_choice_dialog(rel: &str, sides: &git::ChooserSides) -> adw::AlertDialog {
    let columns = gtk::Box::new(gtk::Orientation::Horizontal, 24);
    columns.set_halign(gtk::Align::Center);
    columns.set_margin_top(6);
    columns.set_margin_bottom(6);
    columns.append(&side_column(
        git::CHOOSER_MINE_LABEL,
        &side_line(sides.mine_bytes, "Deleted (staged)"),
    ));
    columns.append(&side_column(
        git::CHOOSER_THEIRS_LABEL,
        &side_line(sides.theirs_bytes, "Deleted on GitHub"),
    ));
    let dialog = adw::AlertDialog::builder()
        .heading(git::chooser_heading(rel))
        .body(git::take_theirs_warning(rel))
        .prefer_wide_layout(false)
        .presentation_mode(adw::DialogPresentationMode::Floating)
        .build();
    dialog.set_extra_child(Some(&columns));
    dialog.add_response("cancel", "Cancel");
    dialog.add_response("keep", git::CHOOSER_KEEP_MINE);
    dialog.add_response("theirs", git::CHOOSER_TAKE_THEIRS);
    if git::StagedChoice::TakeTheirs.discards_mine() {
        dialog.set_response_appearance("theirs", adw::ResponseAppearance::Destructive);
    }
    if !sides.mine_deleted() {
        dialog.add_response("editor", git::CHOOSER_OPEN_IN_EDITOR);
    }
    apply_confirm_keys(&dialog, ConfirmDefault::Cancel);
    dialog
}

/// Ask for every path in turn, then hand all answers to `done`. Cancel on
/// any path stops the whole Pull with nothing changed.
pub(crate) fn present_staged_chooser(
    reload: &HistoryReload,
    repo: &Path,
    paths: Vec<String>,
    done: impl Fn(Vec<(String, git::StagedChoice)>) + 'static,
) {
    ask(
        reload,
        repo.to_path_buf(),
        Rc::new(paths),
        Vec::new(),
        Rc::new(done),
    );
}

fn ask(
    reload: &HistoryReload,
    repo: PathBuf,
    paths: Rc<Vec<String>>,
    picked: Vec<(String, git::StagedChoice)>,
    done: Rc<dyn Fn(Vec<(String, git::StagedChoice)>)>,
) {
    let Some(rel) = paths.get(picked.len()).cloned() else {
        done(picked);
        return;
    };
    let sides = git::chooser_sides(&repo, &rel).unwrap_or_default();
    let dialog = build_staged_choice_dialog(&rel, &sides);
    let next = reload.clone();
    dialog.connect_response(None, move |_, id| {
        let Some(choice) = choice_for_response(id) else {
            next.post_toast(adw::Toast::new(PULL_CHOOSER_CANCELLED));
            return;
        };
        let mut picked = picked.clone();
        picked.push((rel.clone(), choice));
        ask(&next, repo.clone(), paths.clone(), picked, done.clone());
    });
    dialog.present(Some(&reload.overlay));
}

#[cfg(test)]
#[path = "staged_chooser_tests.rs"]
mod tests;
