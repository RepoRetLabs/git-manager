use std::fs;
use std::path::{Path, PathBuf};

use super::*;
use crate::github::{AnonResponse, AnonymousLookup, GitHubError, GithubRepoRef};
use crate::worktree::clone_record::{record_clone, CloneRecord};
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

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        self.get_anonymous(url)
    }
}

struct FakeSourceTip {
    tip: git2::Oid,
}

impl AnonymousLookup for FakeSourceTip {
    fn get_anonymous(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        FakeAbout.get_anonymous(url)
    }

    fn get_anonymous_no_redirect(&self, url: &str) -> Result<AnonResponse, GitHubError> {
        if url.ends_with("/git/ref/heads/main") {
            Ok(AnonResponse {
                status: 200,
                rate_limit_remaining: Some(10),
                body: serde_json::json!({
                    "ref": "refs/heads/main",
                    "object": { "type": "commit", "sha": self.tip.to_string() }
                })
                .to_string(),
            })
        } else {
            self.get_anonymous(url)
        }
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

#[gtk::test]
fn source_update_does_not_write_git_identity() {
    let _windows = crate::test_support::window_permit();
    let reload = crate::window::center_open::test_reload();
    crate::settings::store_git_identity(
        reload.settings.as_ref(),
        "Remembered",
        "remembered@example.invalid",
    )
    .expect("remembered identity");
    for linked in [true, false] {
        let dir = tempfile::tempdir().expect("tempdir");
        let repo = git2::Repository::init(dir.path()).expect("repo");
        let mut config = repo.config().expect("config");
        config.set_str("user.name", "").expect("empty name");
        config.set_str("user.email", "").expect("empty email");
        assert!(repo.signature().is_err(), "fixture must need an identity");
        if linked {
            record_clone(
                dir.path(),
                &CloneRecord {
                    source: GithubRepoRef {
                        owner: "acme".into(),
                        name: "app".into(),
                    },
                    about: None,
                    stars: None,
                },
            )
            .expect("linked clone");
        }
        let ready = std::rc::Rc::new(std::cell::Cell::new(false));
        let observed = ready.clone();
        crate::window::files_changes::with_pull_git_identity(&reload, dir.path(), move || {
            observed.set(true);
        });
        assert!(ready.get(), "the update continuation must run");
        assert_eq!(
            repo.config().expect("config").get_string("user.name").expect("name"),
            if linked { "" } else { "Remembered" },
            "source updates must not write remembered Git identity; ordinary Pull still requires it"
        );
    }
}

/// A clone whose staged `.git-mgr/data/notes.txt` (or staged deletion) overlaps a
/// GitHub change to the same file. `linked` adds private clone state.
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
        record_clone(&clone, &record).expect("clone state");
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

fn prepare_fetch_divergence(root: &Path) -> PathBuf {
    let clone = overlap(root, true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "local work\n").expect("write local work");
    commit_all(&clone, "local work");
    clone
}

fn configure_verified_source(clone: &Path) {
    let repo = git::open_repository(clone).expect("repo");
    let source = clone.parent().unwrap().join("source.git");
    repo.remote_set_url("origin", "https://github.com/acme/app.git")
        .unwrap();
    repo.config()
        .unwrap()
        .set_str(
            &format!("url.file://{}.insteadOf", source.display()),
            "https://github.com/acme/app.git",
        )
        .unwrap();
}

fn fetch_review_preserves_checkout(
    clone: &Path,
    lookup: &(impl AnonymousLookup + ?Sized),
) -> git::SourceUpdatePlan {
    configure_verified_source(clone);
    let repo = git::open_repository(clone).expect("repo");
    let head = repo.head().unwrap().target().unwrap();
    drop(repo);
    let index = fs::read(clone.join(".git/index")).expect("index");
    let notes = fs::read(clone.join(NOTES)).expect("notes");
    let local = fs::read(clone.join("mine.txt")).expect("local");
    let result = clone_refresh::fetch_and_pull_and_refresh(clone, "origin", None, lookup)
        .map(git::ContinuePull::Pulled);
    let Ok(PullStep::SourceUpdate(plan)) = pull_step(result) else {
        panic!("linked divergence did not produce a source preview");
    };
    assert_eq!(
        git::open_repository(clone)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(head)
    );
    assert_eq!(fs::read(clone.join(".git/index")).unwrap(), index);
    assert_eq!(fs::read(clone.join(NOTES)).unwrap(), notes);
    assert_eq!(fs::read(clone.join("mine.txt")).unwrap(), local);
    *plan
}

#[gtk::test]
fn source_verification_failure_is_readable_without_replacement() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    configure_verified_source(&clone);
    let index = fs::read(clone.join(".git/index")).unwrap();
    let head = git::open_repository(&clone)
        .unwrap()
        .head()
        .unwrap()
        .target();
    let result = clone_refresh::fetch_and_pull_and_refresh(&clone, "origin", None, &FakeAbout)
        .map(git::ContinuePull::Pulled);
    let Ok(PullStep::SourceVerification(message)) = pull_step(result) else {
        panic!("source verification must get a readable dialog, not a truncated error toast");
    };
    let dialog = build_source_verification_dialog(&message);
    let scroll = dialog
        .extra_child()
        .unwrap()
        .downcast::<gtk::ScrolledWindow>()
        .unwrap();
    let view = scroll.child().unwrap().downcast::<gtk::TextView>().unwrap();
    let buffer = view.buffer();
    assert_eq!(
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .as_str(),
        message,
        "the full failure reason remains selectable and scrollable"
    );
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response().as_str(), "cancel");
    assert!(!dialog.has_response("replace"));
    dialog.emit_by_name::<()>("response", &[&"cancel"]);
    assert_eq!(fs::read(clone.join(".git/index")).unwrap(), index);
    assert_eq!(
        git::open_repository(&clone)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        head
    );
}

#[gtk::test]
fn source_update_retained_result_preserves_checkout() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let writer = git::open_repository(&tmp.path().join("writer")).expect("writer");
    let lookup = FakeSourceTip {
        tip: writer
            .head()
            .expect("writer HEAD")
            .target()
            .expect("writer tip"),
    };
    let plan = fetch_review_preserves_checkout(&clone, &lookup);
    assert_eq!(plan.target, lookup.tip);
    let _windows = crate::test_support::window_permit();
    let reload = crate::window::center_open::test_reload();
    let before = fs::read(clone.join(".git/index")).unwrap();
    let head = git::open_repository(&clone)
        .unwrap()
        .head()
        .unwrap()
        .target();
    *reload.opened_repo.borrow_mut() = Some(clone.clone());
    let lease = reload
        .preview
        .acquire_conflict_lease(&clone)
        .unwrap()
        .unwrap();
    reload.preview.conflict_leases.borrow_mut().push(lease);
    let lookup = FakeSourceTip { tip: plan.target };
    start_source_update_with_lookup(&reload, &clone, plan, lookup);
    assert!(reload.repo_busy.kind(&clone).is_none());
    assert_eq!(reload.preview.conflict_leases.borrow().len(), 1);
    assert_eq!(fs::read(clone.join(".git/index")).unwrap(), before);
    assert_eq!(
        git::open_repository(&clone)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        head
    );
}

#[test]
fn source_update_settles_before_repainting_the_button() {
    let src = include_str!("staged_chooser.rs");
    let start = src
        .find("fn start_source_update_with_lookup")
        .expect("source update");
    let body = &src[start..];
    let settle = body
        .find("note_github_sync_settled")
        .expect("settled sync facts");
    let finish = body.find("finish_push_progress").expect("button repaint");
    assert!(
        settle < finish,
        "a finished source update must store the current check before the button is painted"
    );
}

#[gtk::test]
fn source_update_starts_without_confirmation() {
    assert_source_update_starts_without_confirmation(false);
}

#[gtk::test]
fn source_update_open_repository_closes_saved_buffers() {
    assert_source_update_starts_without_confirmation(true);
}

fn assert_source_update_starts_without_confirmation(open: bool) {
    let tmp = tempfile::tempdir().unwrap();
    let clone = prepare_fetch_divergence(tmp.path());
    fs::write(clone.join(NOTES), b"staged overlap\n").unwrap();
    run(&clone, &["add", NOTES]);
    fs::write(clone.join(NOTES), b"disk overlap\n").unwrap();
    let _windows = crate::test_support::window_permit();
    let reload = crate::window::center_open::test_reload();
    if open {
        *reload.opened_repo.borrow_mut() = Some(clone.clone());
        let rel = Path::new(NOTES);
        reload
            .editor
            .show_file(rel, "notes.txt", None, "disk overlap\n", rel, Some(&clone));
    }
    let target = git::open_repository(&tmp.path().join("writer"))
        .unwrap()
        .head()
        .unwrap()
        .target()
        .unwrap();
    let plan = fetch_review_preserves_checkout(&clone, &FakeSourceTip { tip: target });
    let index = fs::read(clone.join(".git/index")).unwrap();
    start_source_update_with_lookup(&reload, &clone, plan, FakeSourceTip { tip: target });
    assert_eq!(
        reload.repo_busy.kind(&clone),
        Some(super::super::repo_busy::BusyKind::Pulling),
        "the update click must start replacement without a dialog response or checkbox"
    );
    crate::test_support::pump_until("direct source update finishes", || {
        reload.repo_busy.kind(&clone).is_none()
    });
    assert_eq!(
        git::open_repository(&clone)
            .unwrap()
            .head()
            .unwrap()
            .target(),
        Some(target)
    );
    assert_eq!(fs::read(clone.join(NOTES)).unwrap(), b"github\n");
    assert_eq!(fs::read(clone.join("mine.txt")).unwrap(), b"local work\n");
    if open {
        assert!(
            reload.editor.current_rel().is_none(),
            "saved editor buffers close before replacement"
        );
    }
    let backup = fs::read_dir(clone.join(".git/git-manager"))
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .find(|path| {
            path.file_name()
                .unwrap()
                .to_string_lossy()
                .starts_with("source-backup-")
        })
        .expect("recovery copy before direct replacement");
    assert_eq!(fs::read(backup.join("original-index")).unwrap(), index);
    assert_eq!(
        fs::read(backup.join("disk").join(NOTES)).unwrap(),
        b"disk overlap\n"
    );
    assert_eq!(
        fs::read(backup.join("staged").join(NOTES)).unwrap(),
        b"staged overlap\n"
    );
    assert_eq!(
        fs::read(backup.join("disk/mine.txt")).unwrap(),
        b"local work\n"
    );
}

#[test]
fn divergence_review_reports_same_fetch_advertised_mismatch() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let writer = tmp.path().join("writer");
    fs::write(writer.join("new-source.txt"), "new source\n").expect("write");
    commit_all(&writer, "new source");
    run(&writer, &["push", "-q", "origin", "main"]);
    let repo = git::open_repository(&clone).expect("repo");
    let old_tracking_tip = repo
        .refname_to_id("refs/remotes/origin/main")
        .expect("tracking tip");
    drop(repo);
    let mut observation = git::fetch_for_pull(&clone, "origin", None)
        .expect("fetch")
        .expect("observation");
    let source_tip = git::open_repository(&writer)
        .expect("writer")
        .head()
        .expect("writer HEAD")
        .target()
        .expect("source tip");
    observation.confirm_github_source_tip(source_tip);
    run(
        &clone,
        &[
            "update-ref",
            "refs/remotes/origin/main",
            &old_tracking_tip.to_string(),
        ],
    );
    let result =
        git::pull_upstream_with_fetch(&clone, Some(&observation)).map(git::ContinuePull::Pulled);
    let Ok(PullStep::Diverged(review)) = pull_step(result) else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains("The GitHub API confirmed the source branch tip")
            && text.contains("the tracking ref differs from the selected fetch's advertised tip"),
        "same-fetch mismatch was not reported: {text}"
    );
    assert!(
        text.contains("This does not make branch repair safe."),
        "observation lacked its safety limitation: {text}"
    );
}

#[test]
fn divergence_review_reports_no_same_fetch_observation() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch."
        ),
        "missing observation was not reported: {text}"
    );
}

#[test]
fn divergence_review_discards_observation_after_upstream_change() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let mut observation = git::fetch_for_pull(&clone, "origin", None)
        .expect("fetch")
        .expect("observation");
    let source_tip = git::open_repository(&clone)
        .expect("repo")
        .refname_to_id("refs/remotes/origin/main")
        .expect("fetched source tip");
    observation.confirm_github_source_tip(source_tip);
    run(
        &clone,
        &[
            "update-ref",
            "refs/remotes/origin/side",
            "refs/remotes/origin/main",
        ],
    );
    run(&clone, &["config", "branch.main.merge", "refs/heads/side"]);
    let result =
        git::pull_upstream_with_fetch(&clone, Some(&observation)).map(git::ContinuePull::Pulled);
    let Ok(PullStep::Diverged(review)) = pull_step(result) else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch."
        ),
        "changed upstream must invalidate the observation: {text}"
    );
}

fn review_after_fetch_config_change(args: &[&str]) -> String {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let mut observation = git::fetch_for_pull(&clone, "origin", None)
        .expect("fetch")
        .expect("observation");
    let source_tip = git::open_repository(&clone)
        .expect("repo")
        .refname_to_id("refs/remotes/origin/main")
        .expect("fetched source tip");
    observation.confirm_github_source_tip(source_tip);
    run(&clone, args);
    let result =
        git::pull_upstream_with_fetch(&clone, Some(&observation)).map(git::ContinuePull::Pulled);
    let Ok(PullStep::Diverged(review)) = pull_step(result) else {
        panic!("linked divergence did not produce its review");
    };
    divergence_text(&clone, &review)
}

#[test]
fn divergence_review_discards_observation_after_remote_url_change() {
    let text = review_after_fetch_config_change(&[
        "remote",
        "set-url",
        "origin",
        "https://github.com/example/other.git",
    ]);
    assert!(
        text.contains(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch."
        ),
        "changed remote URL must invalidate the observation: {text}"
    );
}

#[test]
fn divergence_review_discards_observation_after_fetch_mapping_change() {
    let text = review_after_fetch_config_change(&[
        "config",
        "--replace-all",
        "remote.origin.fetch",
        "+refs/heads/main:refs/remotes/origin/main",
    ]);
    assert!(
        text.contains(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch."
        ),
        "changed fetch mapping must invalidate the observation: {text}"
    );
}

#[test]
fn divergence_review_discards_observation_from_another_repository() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = prepare_fetch_divergence(tmp.path());
    let mut observation = git::fetch_for_pull(&clone, "origin", None)
        .expect("fetch")
        .expect("observation");
    let repo = git::open_repository(&clone).expect("repo");
    let upstream = repo
        .refname_to_id("refs/remotes/origin/main")
        .expect("upstream");
    observation.confirm_github_source_tip(upstream);
    let remote_url = repo
        .find_remote("origin")
        .expect("remote")
        .url()
        .unwrap()
        .to_owned();
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state_checked(&clone)
        .expect("state")
        .expect("linked clone");
    run(
        tmp.path(),
        &[
            "clone",
            "-q",
            "--no-hardlinks",
            clone.to_str().unwrap(),
            "other",
        ],
    );
    let other = tmp.path().join("other");
    run(&other, &["remote", "set-url", "origin", &remote_url]);
    run(
        &other,
        &[
            "update-ref",
            "refs/remotes/origin/main",
            &upstream.to_string(),
        ],
    );
    record_clone(&other, &state.record).expect("clone state");
    let result =
        git::pull_upstream_with_fetch(&other, Some(&observation)).map(git::ContinuePull::Pulled);
    let Ok(PullStep::Diverged(review)) = pull_step(result) else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&other, &review);
    assert!(
        text.contains(
            "GitHub source-tip evidence was unavailable or did not match the selected fetch."
        ),
        "another repository must invalidate the observation: {text}"
    );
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
        Ok(
            PullStep::Done(_)
            | PullStep::Diverged(_)
            | PullStep::SourceUpdate(_)
            | PullStep::SourceVerification(_)
            | PullStep::RepairPending(_),
        )
        | Err(_) => None,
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
fn legacy_refresh_divergence_offers_repair() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    let record = CloneRecord {
        source: GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: Some("New".into()),
        stars: Some(2),
    };
    fs::write(clone.join(".git-mgr/data/clone.json"), record.body()).expect("record");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let repo = git::open_repository(&clone).expect("repo");
    let head = repo.head().expect("head").target().expect("head oid");
    let index = fs::read(repo.path().join("index")).expect("index");
    let result = pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled));
    assert!(
        result.is_ok(),
        "legacy linked divergence must offer a review instead of only an error"
    );
    let Ok(PullStep::Diverged(review)) = result else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(review.head, head);
    assert_eq!(review.commits.len(), 1);
    assert_eq!(review.commits[0].oid, head);
    assert!(review.commits[0].subject.contains("refresh the clone data"));
    assert!(review.commits[0].legacy_signature);
    assert!(review.commits[0].patch.contains("clone.json"));
    assert!(review.commits[0].patch.contains("\"New\""));
    assert_eq!(repo.head().expect("head").target(), Some(head));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
}

#[test]
fn divergence_review_identifies_source_and_upstream() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(
        review.source.as_deref(),
        Some("github.com/acme/app"),
        "review omitted the saved clone source"
    );
    assert_eq!(
        review.upstream_ref.as_deref(),
        Some("refs/remotes/origin/main"),
        "review omitted the configured tracking ref"
    );
    let text = divergence_text(&clone, &review);
    assert!(text.contains("github.com/acme/app"));
    assert!(text.contains("refs/remotes/origin/main"));
}

#[test]
fn divergence_review_reports_equal_commit_trees() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join(NOTES), "github\n").expect("write");
    commit_all(&clone, "local matching edit");
    let repo = git::open_repository(&clone).expect("repo");
    let head = repo.head().expect("head").target().expect("head oid");
    let index = fs::read(repo.path().join("index")).expect("index");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(
        repo.find_commit(review.head).expect("local").tree_id(),
        repo.find_commit(review.upstream)
            .expect("upstream")
            .tree_id(),
        "fixture requires equal commit trees"
    );
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains("Tracked commit trees are identical"),
        "review omitted identical trees: {text}"
    );
    assert!(text.contains("not a safety check"), "{text}");
    assert_eq!(repo.head().expect("head").target(), Some(head));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    assert_eq!(fs::read_to_string(clone.join(NOTES)).unwrap(), "github\n");
}

#[test]
fn divergence_review_reports_different_commit_trees() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains("Tracked commit trees differ"),
        "review omitted different trees: {text}"
    );
    assert!(!text.contains("Tracked commit trees are identical"));
    assert!(text.contains("cannot safely realign"));
}

#[test]
fn divergence_review_warns_when_upstream_differs_from_source() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(
        review.upstream_matches_source,
        Some(false),
        "different configured fetch URL must be identified"
    );
    assert!(divergence_text(&clone, &review).contains("does not match the saved clone source"));
    run(
        &clone,
        &[
            "remote",
            "set-url",
            "origin",
            "ssh://git@github.com/acme/app.git",
        ],
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(
        review.upstream_matches_source,
        Some(false),
        "SSH source URL must not match a saved HTTPS clone source"
    );
    run(
        &clone,
        &[
            "remote",
            "set-url",
            "origin",
            "https://github.com/acme/app.git",
        ],
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(review.upstream_matches_source, Some(true));
    assert!(divergence_text(&clone, &review)
        .contains("The configured upstream URL matches the saved clone source."));
}

#[test]
fn divergence_review_detects_staged_metadata() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    fs::write(clone.join(NOTES), "staged user data\n").expect("write");
    run(&clone, &["add", NOTES]);
    let repo = git::open_repository(&clone).expect("repo");
    let before = fs::read(repo.path().join("index")).expect("index");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review
            .preflight_issues
            .iter()
            .any(|issue| issue.contains("staged or tracked")),
        "review failed to identify staged metadata"
    );
    assert!(divergence_text(&clone, &review).contains("Repair blocker:"));
    assert_eq!(repo.head().expect("head").target(), Some(review.head));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), before);
}

#[test]
fn divergence_review_identifies_linked_worktree_backup_blocker() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "local work");
    let worktree = tmp.path().join("linked-worktree");
    run(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "review-branch",
            worktree.to_str().expect("worktree path"),
            "HEAD",
        ],
    );
    run(
        &worktree,
        &[
            "branch",
            "--set-upstream-to",
            "origin/main",
            "review-branch",
        ],
    );
    record_clone(
        &worktree,
        &CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: None,
            stars: None,
        },
    )
    .expect("record linked clone");
    let repo = git::open_repository(&worktree).expect("repo");
    assert!(repo.is_worktree(), "fixture must be a Git linked worktree");
    let head = repo.head().unwrap().target().unwrap();
    let index = fs::read(repo.path().join("index")).expect("index");
    let contents = fs::read(worktree.join("mine.txt")).expect("local file");
    let clone_state = fs::read(repo.path().join("git-manager/clone.json")).expect("clone state");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&worktree).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        divergence_text(&worktree, &review)
            .contains("Git linked worktrees cannot use the repair backup."),
        "linked-worktree backup blocker was not reported"
    );
    assert!(git::create_divergence_backup(&worktree, &review).is_err());
    assert_eq!(repo.head().unwrap().target(), Some(head));
    assert_eq!(fs::read(repo.path().join("index")).unwrap(), index);
    assert_eq!(fs::read(worktree.join("mine.txt")).unwrap(), contents);
    assert_eq!(
        fs::read(repo.path().join("git-manager/clone.json")).unwrap(),
        clone_state
    );
}

#[test]
fn divergence_review_detects_ignored_checkout_collision() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let writer = tmp.path().join("writer");
    let path = ".git-mgr/data/new-source.txt";
    fs::write(writer.join(path), "upstream content\n").expect("upstream file");
    commit_all(&writer, "upstream addition");
    run(&writer, &["push", "-q", "origin", "main"]);
    run(&clone, &["fetch", "-q", "origin"]);
    fs::write(clone.join(".git/info/exclude"), format!("{path}\n")).expect("ignore");
    fs::write(clone.join(path), "private user content\n").expect("ignored file");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review
            .preflight_issues
            .iter()
            .any(|issue| issue.contains("collision")),
        "review failed to identify ignored checkout collision"
    );
    assert!(
        divergence_text(&clone, &review).contains(path),
        "review omitted the colliding path"
    );
    assert_eq!(
        fs::read_to_string(clone.join(path)).expect("ignored file"),
        "private user content\n"
    );
}

#[test]
fn divergence_review_lists_user_commits_without_changing_them() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important user work\n").expect("write");
    commit_all(&clone, "my work");
    let repo = git::open_repository(&clone).expect("repo");
    let head = repo.head().expect("head").target().expect("head oid");
    let result = pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled));
    let Ok(PullStep::Diverged(review)) = result else {
        panic!("linked divergence did not produce its review");
    };
    assert_eq!(review.commits.len(), 1);
    assert_eq!(review.commits[0].subject, "my work");
    assert!(!review.commits[0].legacy_signature);
    assert!(review.commits[0].patch.contains("important user work"));
    assert_eq!(repo.head().expect("head").target(), Some(head));
    assert_eq!(
        fs::read_to_string(clone.join("mine.txt")).expect("work"),
        "important user work\n"
    );
    let text = divergence_text(&clone, &review);
    assert!(text.contains("cannot safely realign"));
    assert!(!text.contains("safe to remove"));
}

#[test]
fn divergence_review_guides_safe_manual_recovery() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(
        text.contains(&format!("git branch recovery/legacy {}", review.head))
            && text.contains("A separate clone is not a recovery of this repository")
            && !text.contains("fresh clone in a separate folder")
            && text.contains("Keep the original repository"),
        "review must preserve the in-place objective and give non-destructive guidance"
    );
    assert!(
        text.contains("other editors or processes can change files during checkout"),
        "review lacks the concurrent-edit warning"
    );
}

#[test]
fn legacy_message_does_not_hide_user_changes() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(review.commits[0].legacy_signature);
    assert!(review.commits[0].patch.contains("important work"));
    assert!(divergence_text(&clone, &review).contains("does not prove"));
}

#[test]
fn legacy_metadata_candidate_refuses_edited_generated_readme() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    let path = clone.join(".git-mgr/data/README.md");
    fs::create_dir_all(path.parent().expect("data directory")).expect("data directory");
    let historical_template = crate::app::help::repository_icon_help_body().replace(
        "Opening the repository or changing the icon creates this file only when it is missing and not tracked or staged; existing files are left alone.",
        "Opening the repository may refresh this file when it carries the Git Manager banner.",
    );
    let body = crate::worktree::data::render_repo_icon_readme(
        &historical_template,
        &crate::worktree::data::RepoIconReadmeFields {
            name: "app",
            workdir: "",
            icon_path: ".git-mgr/data/icon.svg",
            slug: Some("acme/app"),
            purpose: "(describe the repository purpose)",
        },
    );
    fs::write(&path, &body).expect("generated readme");
    let message = "chore(git-mgr): add Git Manager repository data\n\nGenerated-by: Git Manager";
    commit_all(&clone, message);
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review.legacy_metadata_candidate,
        "generated fixture refused"
    );
    fs::write(&path, format!("{body}\nImportant personal notes.\n")).expect("edited readme");
    commit_all(&clone, message);
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        !review.legacy_metadata_candidate,
        "user additions below the generated banner must not be classified as generated"
    );
}

#[test]
fn legacy_metadata_candidate_requires_exact_generated_changes() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::create_dir_all(clone.join(".git-mgr/data")).expect("data directory");
    let record = CloneRecord {
        source: GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: Some("New".into()),
        stars: Some(2),
    };
    fs::write(clone.join(".git-mgr/data/clone.json"), record.body()).expect("record");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review.legacy_metadata_candidate,
        "matching legacy metadata-only history was not identified"
    );
    assert!(
        !review.commit_trees_match,
        "the legacy metadata exists only in the local tip"
    );
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        !review.legacy_metadata_candidate,
        "a legacy message must not hide a user-code commit"
    );
}

fn check_duplicate_legacy_clone(normalize_afterward: bool) {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    let path = clone.join(".git-mgr/data/clone.json");
    let ambiguous = r#"{"version":1,"source":{"host":"github.com","owner":"acme","name":"app","url":"https://github.com/acme/app"},"about":"user data","\u0061bout":"New","stars":2}"#;
    fs::write(&path, ambiguous).expect("record");
    let subject = "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager";
    commit_all(&clone, subject);
    if normalize_afterward {
        let record = CloneRecord {
            source: GithubRepoRef {
                owner: "acme".into(),
                name: "app".into(),
            },
            about: Some("New".into()),
            stars: Some(2),
        };
        fs::write(&path, record.body()).expect("record");
        commit_all(&clone, subject);
    }
    let repo = git::open_repository(&clone).expect("repo");
    let head = repo.head().expect("head").target().expect("head oid");
    let index = fs::read(repo.path().join("index")).expect("index");
    let file = fs::read(&path).expect("clone record");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        !review.legacy_metadata_candidate,
        "duplicate legacy clone fields were classified as generated"
    );
    assert_eq!(repo.head().expect("head").target(), Some(head));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    assert_eq!(fs::read(path).expect("clone record"), file);
}

#[test]
fn legacy_metadata_candidate_refuses_duplicate_new_blob() {
    check_duplicate_legacy_clone(false);
}

#[test]
fn legacy_metadata_candidate_refuses_duplicate_parent_blob() {
    check_duplicate_legacy_clone(true);
}

#[test]
fn legacy_metadata_candidate_refuses_unknown_and_source_owned_data() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    let record = CloneRecord {
        source: GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: Some("New".into()),
        stars: Some(2),
    };
    let mut unknown: serde_json::Value = serde_json::from_str(&record.body()).expect("json");
    unknown["user_data"] = serde_json::json!("must be retained");
    fs::write(
        clone.join(".git-mgr/data/clone.json"),
        serde_json::to_string(&unknown).expect("json"),
    )
    .expect("record");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        !review.legacy_metadata_candidate,
        "unknown data is user data"
    );
    let other = tempfile::tempdir().expect("tmp");
    let clone = overlap(other.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join(".git-mgr/data/clone.json"), record.body()).expect("record");
    commit_all(
        &clone,
        "chore(git-mgr): refresh the clone data after pull\n\nGenerated-by: Git Manager",
    );
    let writer = other.path().join("writer");
    fs::write(writer.join(".git-mgr/data/clone.json"), record.body()).expect("source data");
    commit_all(&writer, "source owns metadata");
    run(&writer, &["push", "-q", "origin", "main"]);
    run(&clone, &["fetch", "-q", "origin"]);
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        !review.legacy_metadata_candidate,
        "source-owned data must be retained"
    );
}

#[test]
fn divergence_backup_preserves_local_tip() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let repo = git::open_repository(&clone).expect("repo");
    let index = fs::read(repo.path().join("index")).expect("index");
    let saved = git::create_divergence_backup(&clone, &review);
    assert!(saved.is_ok(), "backup ref was not created: {saved:?}");
    let saved = saved.expect("backup");
    assert_eq!(repo.refname_to_id(&saved).expect("ref"), review.head);
    assert_eq!(repo.head().expect("head").target(), Some(review.head));
    assert_eq!(fs::read(repo.path().join("index")).expect("index"), index);
    let second = git::create_divergence_backup(&clone, &review).expect("second backup");
    assert_ne!(
        saved, second,
        "backup name collision overwrote existing ref"
    );
    assert_eq!(
        repo.refname_to_id(&second).expect("second ref"),
        review.head
    );
}

#[test]
fn divergence_backup_refuses_while_repair_lock_held() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };

    let result =
        git::with_repair_lock_for_test(&clone, || git::create_divergence_backup(&clone, &review));
    assert!(
        result.is_err(),
        "backup succeeded while repair held the exclusive operation lock"
    );
    let repo = git::open_repository(&clone).expect("repo");
    assert_eq!(
        repo.references_glob("refs/git-manager/repair-backups/*")
            .expect("refs")
            .count(),
        0,
        "blocked backup created a ref"
    );
    assert!(
        git::create_divergence_backup(&clone, &review).is_ok(),
        "backup should succeed after repair releases the lock"
    );
}

#[test]
fn divergence_backup_refuses_stale_branch() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    run(&clone, &["switch", "-q", "-c", "another"]);
    let error = git::create_divergence_backup(&clone, &review).expect_err("stale branch");
    assert!(error.message().contains("changed"));
    let repo = git::open_repository(&clone).expect("repo");
    assert_eq!(
        repo.references_glob("refs/git-manager/repair-backups/*")
            .expect("refs")
            .count(),
        0
    );
}

#[test]
fn divergence_backup_refuses_changed_clone_source() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let changed = CloneRecord {
        source: GithubRepoRef {
            owner: "other".into(),
            name: "source".into(),
        },
        about: None,
        stars: None,
    };
    record_clone(&clone, &changed).expect("change source");
    let result = git::create_divergence_backup(&clone, &review);
    assert!(result.is_err(), "backup accepted a changed clone source");
    let repo = git::open_repository(&clone).expect("repo");
    assert_eq!(
        repo.references_glob("refs/git-manager/repair-backups/*")
            .expect("refs")
            .count(),
        0
    );
}

#[test]
fn divergence_backup_refuses_changed_upstream_ref() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let url = format!("file://{}", tmp.path().join("source.git").display());
    run(&clone, &["remote", "add", "other", &url]);
    run(
        &clone,
        &[
            "update-ref",
            "refs/remotes/other/main",
            &review.upstream.to_string(),
        ],
    );
    run(&clone, &["config", "branch.main.remote", "other"]);
    let result = git::create_divergence_backup(&clone, &review);
    assert!(result.is_err(), "backup accepted a changed upstream ref");
    let repo = git::open_repository(&clone).expect("repo");
    assert_eq!(
        repo.references_glob("refs/git-manager/repair-backups/*")
            .expect("refs")
            .count(),
        0
    );
}

#[test]
fn divergence_backup_refuses_object_alternates() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let info = clone.join(".git/objects/info");
    fs::create_dir_all(&info).expect("info");
    fs::write(
        info.join("alternates"),
        format!("{}\n", tmp.path().join("writer/.git/objects").display()),
    )
    .expect("alternates");
    assert!(
        git::create_divergence_backup(&clone, &review).is_err(),
        "backup accepted object alternates that archives do not include"
    );
}

#[test]
fn divergence_backup_refuses_missing_history_object() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let repo = git::open_repository(&clone).expect("repo");
    let tree = repo
        .find_commit(review.head)
        .expect("commit")
        .tree()
        .expect("tree");
    let blob = tree
        .get_path(Path::new("mine.txt"))
        .expect("blob")
        .id()
        .to_string();
    let object = repo
        .path()
        .join("objects")
        .join(&blob[..2])
        .join(&blob[2..]);
    fs::remove_file(object).expect("remove loose blob");
    assert!(
        git::create_divergence_backup(&clone, &review).is_err(),
        "backup accepted missing committed content"
    );
}

#[test]
fn archive_refuses_missing_backup_object() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    git::create_divergence_backup(&clone, &review).expect("backup");
    let repo = git::open_repository(&clone).expect("repo");
    let tree = repo
        .find_commit(review.head)
        .expect("commit")
        .tree()
        .expect("tree");
    let blob = tree
        .get_path(Path::new("mine.txt"))
        .expect("blob")
        .id()
        .to_string();
    let object = repo
        .path()
        .join("objects")
        .join(&blob[..2])
        .join(&blob[2..]);
    fs::remove_file(object).expect("remove loose blob");
    let result = crate::pack::stage_archive(&clone, &tmp.path().join("archive.zip"));
    assert!(result.is_err(), "archive accepted missing backup content");
}

#[cfg(unix)]
#[test]
fn divergence_backup_refuses_symlinked_objects() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let oid = review.head.to_string();
    let objects = clone.join(".git/objects");
    let original = objects.join(&oid[..2]);
    let external = tmp.path().join("external-objects");
    fs::rename(&original, &external).expect("move loose objects");
    std::os::unix::fs::symlink(&external, &original).expect("symlink");
    assert!(
        git::create_divergence_backup(&clone, &review).is_err(),
        "backup accepted symlinked objects that archives omit"
    );
}

#[test]
fn divergence_backup_survives_archive_restore() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "important work\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let name = git::create_divergence_backup(&clone, &review).expect("backup");
    let projects = tmp.path().join("projects");
    let zip =
        crate::library::archive_write::write_verified_archive(&clone, &projects).expect("archive");
    let (restored, _) = crate::library::restore::restore_into_projects(&zip, &projects, "restored")
        .expect("restore");
    let restored = git::open_repository(&restored).expect("repo");
    assert_eq!(restored.refname_to_id(&name).expect("backup"), review.head);
    assert!(restored.find_commit(review.head).is_ok());
    run(&clone, &["pack-refs", "--all"]);
    let zip = crate::library::archive_write::write_verified_archive(&clone, &projects)
        .expect("packed archive");
    let (packed, _) =
        crate::library::restore::restore_into_projects(&zip, &projects, "packed-restored")
            .expect("restore packed refs");
    let packed = git::open_repository(&packed).expect("repo");
    assert_eq!(
        packed.refname_to_id(&name).expect("packed backup"),
        review.head
    );
    assert!(packed.find_commit(review.head).is_ok());
}

fn plant_unfinished_repair(clone: &Path) {
    let dir = clone.join(".git/git-manager");
    fs::create_dir_all(&dir).expect("private directory");
    fs::write(dir.join("repair-journal.json"), b"unfinished").expect("journal");
}

#[test]
fn unfinished_repair_blocks_pull_before_fetch() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    let writer = tmp.path().join("writer");
    fs::write(writer.join("new-source.txt"), "new source\n").expect("write");
    commit_all(&writer, "new source");
    run(&writer, &["push", "-q", "origin", "main"]);
    plant_unfinished_repair(&clone);
    let tracking = git::open_repository(&clone)
        .expect("repository")
        .refname_to_id("refs/remotes/origin/main")
        .expect("tracking");
    let error = clone_refresh::fetch_and_pull_and_refresh(&clone, "origin", None, &FakeAbout)
        .expect_err("unfinished repair must block pull");
    assert!(
        error.to_string().contains("unfinished guided repair"),
        "unexpected error: {error}"
    );
    assert_eq!(
        git::open_repository(&clone)
            .expect("repository")
            .refname_to_id("refs/remotes/origin/main")
            .expect("tracking"),
        tracking
    );
}

#[test]
fn unfinished_repair_is_presented_before_linked_fetch() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let journal = clone.join(".git/git-manager/repair-journal.json");
    let before = fs::read(&journal).expect("journal");
    let tracking = git::open_repository(&clone)
        .unwrap()
        .refname_to_id("refs/remotes/origin/main")
        .unwrap();
    let result = pull_step(
        clone_refresh::fetch_and_pull_and_refresh(&clone, "origin", None, &FakeAbout)
            .map(git::ContinuePull::Pulled),
    );
    assert!(
        matches!(&result, Ok(PullStep::RepairPending(message)) if message.contains("unfinished guided repair")),
        "repair state was not presented"
    );
    assert_eq!(fs::read(journal).unwrap(), before);
    assert_eq!(
        git::open_repository(&clone)
            .unwrap()
            .refname_to_id("refs/remotes/origin/main")
            .unwrap(),
        tracking
    );
}

#[test]
fn unfinished_repair_is_presented_before_plain_fetch() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let journal = clone.join(".git/git-manager/repair-journal.json");
    let before = fs::read(&journal).expect("journal");
    let tracking = git::open_repository(&clone)
        .unwrap()
        .refname_to_id("refs/remotes/origin/main")
        .unwrap();
    let result = pull_step(
        git::fetch_and_pull_upstream(&clone, "origin", None).map(git::ContinuePull::Pulled),
    );
    assert!(
        matches!(&result, Ok(PullStep::RepairPending(message)) if message.contains("unfinished guided repair")),
        "repair state was not presented"
    );
    assert_eq!(fs::read(journal).unwrap(), before);
    assert_eq!(
        git::open_repository(&clone)
            .unwrap()
            .refname_to_id("refs/remotes/origin/main")
            .unwrap(),
        tracking
    );
}

#[test]
fn unfinished_repair_is_presented_before_resumed_pull() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let journal = clone.join(".git/git-manager/repair-journal.json");
    let before = fs::read(&journal).expect("journal");
    let continued = pull_step(
        clone_refresh::continue_pull_and_refresh(&clone, &FakeAbout).map(|(result, _)| result),
    );
    assert!(
        matches!(&continued, Ok(PullStep::RepairPending(_))),
        "continuing Pull did not present repair state"
    );
    assert_eq!(fs::read(journal).unwrap(), before);
}

#[test]
fn unfinished_repair_is_presented_before_chooser_resume() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let journal = clone.join(".git/git-manager/repair-journal.json");
    let before = fs::read(&journal).expect("journal");
    let chosen = pull_step(
        clone_refresh::pull_with_choices_and_refresh(
            &clone,
            &[(NOTES.to_string(), git::StagedChoice::KeepMine)],
            &FakeAbout,
        )
        .map(git::ContinuePull::Pulled),
    );
    assert!(
        matches!(&chosen, Ok(PullStep::RepairPending(_))),
        "resuming chooser did not present repair state"
    );
    assert_eq!(fs::read(journal).unwrap(), before);
}

#[test]
fn unfinished_repair_blocks_push() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let error = crate::worktree::push_guard::push_current_branch_guarded(&clone, None, None, None)
        .expect_err("unfinished repair must block push");
    assert!(
        error.message().contains("unfinished guided repair"),
        "unexpected error: {error}"
    );
}

#[test]
fn unfinished_repair_reports_unreadable_journal() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let journal = clone.join(".git/git-manager/repair-journal.json");
    let error = crate::worktree::push_guard::push_current_branch_guarded(&clone, None, None, None)
        .expect_err("unfinished repair must block push");
    assert!(
        error
            .message()
            .contains("cannot safely inspect repair journal"),
        "guard omitted the journal inspection failure: {error}"
    );
    assert_eq!(fs::read(journal).expect("journal"), b"unfinished");
}

#[test]
fn unfinished_repair_blocks_archive() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    plant_unfinished_repair(&clone);
    let dest = tmp.path().join("archive.zip");
    let result = crate::pack::stage_archive(&clone, &dest);
    assert!(
        matches!(&result, Err(error) if error.to_string().contains("unfinished guided repair")),
        "unfinished repair did not block archive"
    );
    assert!(!dest.exists(), "archive was published");
}

#[test]
fn binary_divergence_review_reports_incomplete() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("binary.dat"), [0, 1, 2, 0, 3]).expect("write");
    commit_all(&clone, "binary work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(review.incomplete, "binary review must be marked incomplete");
    assert!(review.commits[0].incomplete);
}

#[test]
fn divergence_review_lists_binary_affected_paths() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("binary.dat"), [0, 1, 2, 0, 3]).expect("write");
    commit_all(&clone, "binary work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review.commits[0]
            .paths
            .iter()
            .any(|path| path == "binary.dat"),
        "review omitted the affected binary path"
    );
    assert!(divergence_text(&clone, &review).contains("Affected: binary.dat"));
    assert!(review.incomplete, "binary patch must remain incomplete");
}

#[test]
fn divergence_review_limits_affected_paths() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    for n in 0..129 {
        fs::write(clone.join(format!("path-{n:03}.txt")), "change\n").expect("write");
    }
    commit_all(&clone, "many files");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    assert!(
        review.commits[0].paths.len() <= 128,
        "affected path budget exceeded"
    );
    assert!(
        review.incomplete,
        "omitted paths must mark review incomplete"
    );
}

#[test]
fn divergence_review_limits_total_diff() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    for n in 0..8 {
        fs::write(
            clone.join(format!("large-{n}.txt")),
            "line of data\n".repeat(3500),
        )
        .expect("write");
        commit_all(&clone, &format!("local {n}"));
    }
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let total: usize = review.commits.iter().map(|commit| commit.patch.len()).sum();
    assert!(total <= 256 * 1024, "review patch budget exceeded: {total}");
    assert!(
        review.incomplete,
        "truncated review must be marked incomplete"
    );
}

#[test]
fn divergence_review_escapes_direction_controls() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "mine\n").expect("write");
    commit_all(&clone, "work\u{202e}misleading");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let text = divergence_text(&clone, &review);
    assert!(!text.contains('\u{202e}'));
    assert!(text.contains("\\u{202e}"));
}

#[gtk::test]
fn divergence_review_dialog_only_closes() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "mine\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let dialog = build_divergence_review_dialog(&clone, &review);
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
    assert_eq!(dialog.close_response().as_str(), "cancel");
    assert_eq!(dialog.response_label("cancel").as_str(), "Close");
    let child = dialog.extra_child().expect("review");
    let scroll = child.downcast::<gtk::ScrolledWindow>().expect("scroll");
    let view = scroll
        .child()
        .expect("text")
        .downcast::<gtk::TextView>()
        .expect("text view");
    let buffer = view.buffer();
    assert!(
        buffer
            .text(&buffer.start_iter(), &buffer.end_iter(), false)
            .contains("my work"),
        "dialog did not display the local commit"
    );
    assert!(!view.is_editable());
}

#[gtk::test]
fn divergence_review_offers_backup() {
    let _windows = crate::test_support::window_permit();
    let _ = adw::init();
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    run(&clone, &["restore", "--staged", "--worktree", NOTES]);
    fs::write(clone.join("mine.txt"), "mine\n").expect("write");
    commit_all(&clone, "my work");
    let Ok(PullStep::Diverged(review)) =
        pull_step(git::pull_upstream(&clone).map(git::ContinuePull::Pulled))
    else {
        panic!("linked divergence did not produce its review");
    };
    let dialog = build_divergence_review_dialog(&clone, &review);
    assert!(
        dialog.has_response("backup"),
        "review offers no backup action"
    );
    assert_eq!(dialog.default_response().as_deref(), Some("cancel"));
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
fn linked_pull_with_staged_overlap_preserves_user_data() {
    let tmp = tempfile::tempdir().expect("tmp");
    let clone = overlap(tmp.path(), true, false);
    let repo = git::open_repository(&clone).expect("repo");
    let head = repo.head().expect("head").target();
    let index_path = repo.path().join("index");
    let index = fs::read(&index_path).expect("index");
    let contents = fs::read(clone.join(NOTES)).expect("notes");
    drop(repo);
    let choices = [(NOTES.to_string(), git::StagedChoice::KeepMine)];
    let result = clone_refresh::pull_with_choices_and_refresh(&clone, &choices, &FakeAbout);
    assert!(
        result.is_err(),
        "linked Pull accepted overlapping staged data"
    );
    assert_eq!(fs::read(clone.join(NOTES)).expect("notes"), contents);
    assert_eq!(fs::read(index_path).expect("index"), index);
    assert_eq!(
        git::open_repository(&clone)
            .expect("repo")
            .head()
            .expect("head")
            .target(),
        head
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
    let source = include_str!("files_changes.rs");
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
    let watch = include_str!("repo_watch.rs");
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
    let git_mod = include_str!("../../git/mod.rs");
    let remote = include_str!("../../git/remote.rs");
    assert!(
        git_mod.contains("mod source_update;\nmod staged_choice;\nmod staged_set;\n"),
        "staged_choice has no gate"
    );
    assert!(
        git_mod.contains("pub use staged_choice::*;\n"),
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
