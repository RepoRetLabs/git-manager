use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::github::{AnonResponse, AnonymousLookup, GitHubError, GithubRepoRef};
use crate::worktree::clone_record::{write_clone_json, CloneRecord};
use crate::worktree::clone_refresh;

struct FakeAbout;

impl AnonymousLookup for FakeAbout {
    fn get_anonymous(&self, _url: &str) -> Result<AnonResponse, GitHubError> {
        Ok(AnonResponse {
            status: 200,
            rate_limit_remaining: Some(10),
            body: serde_json::json!({ "description": "New", "stargazers_count": 2 }).to_string(),
        })
    }
}

fn run(dir: &Path, args: &[&str]) {
    let status = std::process::Command::new("git")
        .args(args)
        .current_dir(dir)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .status()
        .expect("git");
    assert!(status.success(), "git {args:?}");
}

fn identity(dir: &Path) {
    run(dir, &["config", "user.name", "Tester"]);
    run(dir, &["config", "user.email", "tester@example.test"]);
}

fn commit_all(dir: &Path, message: &str) {
    run(dir, &["add", "-A"]);
    run(dir, &["commit", "-q", "-m", message]);
}

/// A clone whose staged `.git-mgr/data/notes.txt` (or staged deletion) overlaps a
/// GitHub change to the same file. `linked` adds a committed clone.json.
/// Staged app data that GitHub also changed (clone doc L54).
const NOTES: &str = ".git-mgr/data/notes.txt";

fn overlap(root: &Path, linked: bool, delete: bool) -> PathBuf {
    run(root, &["init", "-q", "--bare", "-b", "main", "source.git"]);
    let url = format!("file://{}", root.join("source.git").display());
    let writer = root.join("writer");
    fs::create_dir_all(&writer).expect("dir");
    run(&writer, &["init", "-q", "-b", "main"]);
    identity(&writer);
    fs::create_dir_all(writer.join(".git-mgr/data")).expect("dir");
    fs::write(writer.join(NOTES), "base\n").expect("write");
    commit_all(&writer, "base");
    run(&writer, &["remote", "add", "origin", &url]);
    run(&writer, &["push", "-q", "-u", "origin", "main"]);
    run(root, &["clone", "-q", &url, "clone"]);
    let clone = root.join("clone");
    identity(&clone);
    if linked {
        let record = CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: Some("Old".into()),
            stars: Some(1),
        };
        write_clone_json(&clone, &record).expect("clone.json");
        commit_all(&clone, "record");
    }
    fs::write(writer.join(NOTES), "github\n").expect("write");
    commit_all(&writer, "github edit");
    run(&writer, &["push", "-q", "origin", "main"]);
    if delete {
        run(&clone, &["rm", "-q", NOTES]);
    } else {
        fs::write(clone.join(NOTES), "mine, longer\n").expect("write");
        run(&clone, &["add", NOTES]);
    }
    run(&clone, &["fetch", "-q", "origin"]);
    clone
}

fn response_ids(dialog: &adw::AlertDialog) -> Vec<&'static str> {
    ["cancel", "keep", "theirs", "editor"]
        .into_iter()
        .filter(|id| dialog.has_response(id))
        .collect()
}

fn labels(widget: &gtk::Widget, out: &mut Vec<gtk::Label>) {
    if let Some(label) = widget.downcast_ref::<gtk::Label>() {
        out.push(label.clone());
    }
    let mut child = widget.first_child();
    while let Some(next) = child {
        labels(&next, out);
        child = next.next_sibling();
    }
}

fn sample_sides() -> git::ChooserSides {
    git::ChooserSides {
        mine_bytes: Some(13),
        theirs_bytes: Some(7),
    }
}

#[gtk::test]
fn staged_chooser_defaults_to_cancel() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let dialog = build_staged_choice_dialog("notes.txt", &sample_sides());
    assert_eq!(
        dialog.default_response().as_deref(),
        Some("cancel"),
        "Enter stays on Cancel"
    );
    assert_eq!(
        dialog.close_response().as_str(),
        "cancel",
        "closing runs Cancel"
    );
}

#[gtk::test]
fn staged_chooser_offers_the_9a_buttons() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let dialog = build_staged_choice_dialog("notes.txt", &sample_sides());
    assert_eq!(
        response_ids(&dialog),
        ["cancel", "keep", "theirs", "editor"]
    );
    assert_eq!(dialog.response_label("keep").as_str(), "Keep mine");
    assert_eq!(dialog.response_label("theirs").as_str(), "Take theirs");
    assert_eq!(dialog.response_label("editor").as_str(), "Open in editor");
    assert_eq!(
        dialog.response_appearance("theirs"),
        adw::ResponseAppearance::Destructive,
        "Take theirs discards mine"
    );
    assert_eq!(
        dialog.heading().as_deref(),
        Some("notes.txt also changed on GitHub")
    );
    assert_eq!(
        dialog.body().as_str(),
        "Your staged version of notes.txt will be discarded."
    );
}

#[gtk::test]
fn staged_chooser_hides_open_in_editor_for_a_staged_deletion() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let sides = git::ChooserSides {
        mine_bytes: None,
        theirs_bytes: Some(7),
    };
    let dialog = build_staged_choice_dialog("notes.txt", &sides);
    assert_eq!(
        response_ids(&dialog),
        ["cancel", "keep", "theirs"],
        "nothing to open"
    );
}

#[gtk::test]
fn staged_chooser_columns_sit_side_by_side_with_no_selected_text() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let dialog = build_staged_choice_dialog("notes.txt", &sample_sides());
    let extra = dialog.extra_child().expect("columns");
    let row = extra.downcast_ref::<gtk::Box>().expect("box");
    assert_eq!(
        row.orientation(),
        gtk::Orientation::Horizontal,
        "side by side"
    );
    let mut found = Vec::new();
    labels(&extra, &mut found);
    let text: Vec<String> = found
        .iter()
        .map(|label| label.label().to_string())
        .collect();
    assert_eq!(
        text,
        ["Your version", "13 bytes", "GitHub version", "7 bytes"]
    );
    assert!(
        found.iter().all(|label| !label.is_selectable()),
        "no body text can be selected on open"
    );
}

#[test]
fn staged_chooser_maps_responses() {
    assert_eq!(
        choice_for_response("keep"),
        Some(git::StagedChoice::KeepMine)
    );
    assert_eq!(
        choice_for_response("theirs"),
        Some(git::StagedChoice::TakeTheirs)
    );
    assert_eq!(
        choice_for_response("editor"),
        Some(git::StagedChoice::OpenInEditor)
    );
    assert_eq!(choice_for_response("cancel"), None);
    assert_eq!(choice_for_response("close"), None);
}

#[test]
fn staged_chooser_step_comes_from_the_overlap() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), false, false);
    let pulled = clone_refresh::fetch_and_pull_and_refresh(&clone, "origin", None, &FakeAbout)
        .map(git::ContinuePull::Pulled);
    let paths = match pull_step(pulled) {
        Ok(PullStep::Chooser(paths)) => Some(paths),
        Ok(PullStep::Done(_)) | Err(_) => None,
    };
    assert_eq!(
        paths,
        Some(vec![NOTES.to_string()]),
        "an overlap stops Pull for the chooser, not an error toast"
    );
    let sides = git::chooser_sides(&clone, NOTES).expect("sides");
    assert_eq!(sides.mine_bytes, Some(13), "mine is the staged blob");
    assert_eq!(sides.theirs_bytes, Some(7), "theirs is the upstream blob");
}

#[test]
fn staged_chooser_sees_a_staged_deletion() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), false, true);
    let sides = git::chooser_sides(&clone, NOTES).expect("sides");
    assert!(sides.mine_deleted(), "a staged deletion has no mine");
    assert_eq!(sides.theirs_bytes, Some(7));
}

#[test]
fn staged_chooser_answers_pull_and_refresh_a_linked_clone() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    let choices = [(NOTES.to_string(), git::StagedChoice::KeepMine)];
    let pulled =
        clone_refresh::pull_with_choices_and_refresh(&clone, &choices, &FakeAbout).expect("pull");
    assert_ne!(pulled, git::PullResult::Conflicts);
    let record = fs::read_to_string(clone.join(".git-mgr/data/clone.json")).expect("clone.json");
    assert!(
        record.contains("\"New\""),
        "the linked clone refreshed clone.json"
    );
    let log = fs::read_to_string(clone.join(".git").join(clone_refresh::PULL_UPDATE_LOG_REL))
        .expect("log");
    assert_eq!(log.lines().count(), 1, "one pull-update record");
    assert_eq!(
        fs::read_to_string(clone.join(NOTES)).expect("mine"),
        "mine, longer\n",
        "Keep mine"
    );
}

#[test]
fn staged_chooser_resolver_dates_without_merge_head() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), false, false);
    let choices = [(NOTES.to_string(), git::StagedChoice::OpenInEditor)];
    clone_refresh::pull_with_choices_and_refresh(&clone, &choices, &FakeAbout).expect("pull");
    assert!(
        !git::merge_in_progress(&clone).expect("merge"),
        "no MERGE_HEAD"
    );
    let (local, pull) = git::conflict_side_times(&clone).expect("times");
    assert_eq!(local, None, "no local commit date without MERGE_HEAD");
    assert!(pull.is_some(), "Pull is HEAD, which holds GitHub's version");
    let source = include_str!("../files_changes.rs");
    assert!(
        source.contains("git::conflict_side_times(&repo).unwrap_or((None, None))"),
        "the resolver uses the side times"
    );
    assert!(
        source.contains("&local_time.map(format_commit_time).unwrap_or_default()"),
        "a missing date is cleared, not left from an earlier merge"
    );
}

#[test]
fn staged_chooser_is_wired_into_pull() {
    let watch = include_str!("../repo_watch.rs");
    assert!(
        watch.contains("clone_refresh::pull_with_choices_and_refresh("),
        "answers run Pull"
    );
    assert!(
        watch.contains("super::staged_chooser::pull_step(pulled)"),
        "the worker reports overlaps"
    );
    assert!(
        watch.contains("super::staged_chooser::present_staged_chooser("),
        "the UI asks"
    );
    let pause = watch
        .find("pub(crate) fn present_push_pause(")
        .map(|at| &watch[at..])
        .and_then(|rest| rest.find("\npub(crate) fn ").map(|end| &rest[..end]))
        .expect("present_push_pause");
    assert!(
        !pause.contains("git::pull_upstream(&path)"),
        "no Pull on the UI thread"
    );
    assert!(
        pause.contains("run_github_sync_pull(&reload, &path, &remotes)"),
        "the worker Pull"
    );
}

#[test]
fn staged_chooser_gates_are_gone() {
    let git_mod = include_str!("../../../git/mod.rs");
    let remote = include_str!("../../../git/remote.rs");
    assert!(
        git_mod.contains("mod restore;\nmod staged_choice;\nmod staged_set;\n"),
        "staged_choice has no gate"
    );
    assert!(
        git_mod.contains("pub use restore::*;\npub use staged_choice::*;\n"),
        "re-exported"
    );
    assert!(
        !git_mod.contains("when Pull opens the chooser"),
        "stale comment gone"
    );
    assert!(
        remote.contains("    /// editor for.\n    pub fn paths("),
        "paths() has no gate"
    );
}
