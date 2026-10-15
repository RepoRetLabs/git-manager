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
        Err(err) => Err(err.to_string()),
    }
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
            next.overlay
                .add_toast(adw::Toast::new(PULL_CHOOSER_CANCELLED));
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
