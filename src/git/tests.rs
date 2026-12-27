use super::*;
use std::fs;
use std::path::{Path, PathBuf};

#[test]
fn main_caps_pack_windows_before_the_application() {
    let source = include_str!("../main.rs");
    let call = source.find("cap_pack_windows()");
    let start = source.find("fn main()");
    let app = source.find("adw::Application::builder");
    assert!(call.is_some(), "startup must cap pack windows");
    let call = call.expect("startup call");
    let start = start.expect("main");
    let app = app.expect("application");
    assert!(
        call > start && call < app,
        "pack windows are capped before the application starts"
    );
}

#[test]
fn pack_window_cap_is_finite() {
    let before = unsafe {
        (
            git2::opts::get_mwindow_size().expect("window"),
            git2::opts::get_mwindow_mapped_limit().expect("mapped"),
            git2::opts::get_mwindow_file_limit().expect("files"),
        )
    };
    cap_pack_windows();
    let files = unsafe { git2::opts::get_mwindow_file_limit().expect("files") };
    let mapped = unsafe { git2::opts::get_mwindow_mapped_limit().expect("mapped") };
    let window = unsafe { git2::opts::get_mwindow_size().expect("window") };
    unsafe {
        git2::opts::set_mwindow_size(before.0).expect("restore window");
        git2::opts::set_mwindow_mapped_limit(before.1).expect("restore mapped");
        git2::opts::set_mwindow_file_limit(before.2).expect("restore files");
    }
    assert_eq!(
        files, PACK_FILE_LIMIT,
        "visited repositories must not map every pack"
    );
    assert_eq!(mapped, PACK_MAPPED_LIMIT, "mapped packs stay capped");
    assert_eq!(window, PACK_WINDOW_BYTES, "one pack window stays capped");
}

fn keep_changed_lines(aligned: AlignedSides) -> AlignedSides {
    let flags = changed_line_flags(&aligned);
    if !flags.iter().any(|changed| *changed) {
        return aligned;
    }
    let (left, left_marks) = filter_side(&aligned.left, &aligned.left_marks, &flags);
    let (right, right_marks) = filter_side(&aligned.right, &aligned.right_marks, &flags);
    AlignedSides {
        left,
        right,
        left_marks,
        right_marks,
    }
}

fn filter_side(text: &str, marks: &[TextMark], flags: &[bool]) -> (String, Vec<TextMark>) {
    let mut out = String::new();
    let mut out_marks = Vec::new();
    let mut src = 0;
    let mut dst = 0;
    for (i, line) in super::split_display_lines(text).into_iter().enumerate() {
        let len = line.chars().count() + 1;
        if flags.get(i).copied().unwrap_or(true) {
            for mark in marks {
                if mark.start >= src && mark.start < src + len {
                    out_marks.push(TextMark {
                        start: mark.start - src + dst,
                        end: mark.end - src + dst,
                        kind: mark.kind,
                    });
                }
            }
            out.push_str(line);
            out.push('\n');
            dst += len;
        }
        src += len;
    }
    (out, out_marks)
}

fn marked(text: &str, marks: &[TextMark]) -> Vec<(AlignKind, String)> {
    marks
        .iter()
        .map(|mark| {
            let piece: String = text
                .chars()
                .skip(mark.start)
                .take(mark.end.saturating_sub(mark.start))
                .collect();
            (mark.kind, piece)
        })
        .collect()
}

/// Oldest-first creation order. Walk / `git log` must reverse this.
const FIXTURE_OLDEST_FIRST: [FixtureSpec; 3] = [
    FixtureSpec {
        subject: "first: initial commit",
        author_name: "Alice Example",
        author_email: "alice@example.test",
        time: 1_700_000_000,
        content: "one\n",
    },
    FixtureSpec {
        subject: "second: add file",
        author_name: "Bob Example",
        author_email: "bob@example.test",
        time: 1_700_000_060,
        content: "two\n",
    },
    FixtureSpec {
        subject: "third: add notes",
        author_name: "Carol Example",
        author_email: "carol@example.test",
        time: 1_700_000_120,
        content: "three\n",
    },
];

const FIXTURE_SUBJECTS_NEWEST_FIRST: [&str; 3] = [
    "third: add notes",
    "second: add file",
    "first: initial commit",
];

const FIXTURE_AUTHORS_NEWEST_FIRST: [&str; 3] = ["Carol Example", "Bob Example", "Alice Example"];

/// Newest fixture commit (`two` → `three` on `note.txt`). Blob ids are SHA-1
/// of `blob <len>\0<content>`; `id_abbrev(40)` so this does not follow
/// `core.abbrev`.
const FIXTURE_NEWEST_PATCH: &str = "\
diff --git a/note.txt b/note.txt
index f719efd430d52bcfc8566a43b2eb655688d38871..2bdf67abb163a4ffb2d7f3f0880c9fe5068ce782 100644
--- a/note.txt
+++ b/note.txt
@@ -1 +1 @@
-two
+three
";

/// Root fixture commit (empty tree → `note.txt` with `one\n`).
const FIXTURE_ROOT_PATCH: &str = "\
diff --git a/note.txt b/note.txt
new file mode 100644
index 0000000000000000000000000000000000000000..5626abf0f72e58d7a153368ba57db4c673c0e171
--- /dev/null
+++ b/note.txt
@@ -0,0 +1 @@
+one
";

const NUL_BIN_BYTES: &[u8] = b"bin\x00ary\n";

/// Root commit adding `nul.bin` (`bin\0ary\n`). git2 emits the binary
/// marker; contents are data, never executed.
const FIXTURE_NUL_BIN_PATCH: &str = "\
diff --git a/nul.bin b/nul.bin
new file mode 100644
index 0000000000000000000000000000000000000000..7989678ab4a6aa63e80faf3ec63f094f48d780f7
Binary files /dev/null and b/nul.bin differ
";

struct FixtureSpec {
    subject: &'static str,
    author_name: &'static str,
    author_email: &'static str,
    time: i64,
    content: &'static str,
}

fn init_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init fixture repo");
    let hooks = dir.join(".git").join("hooks-disabled");
    std::fs::create_dir_all(&hooks).expect("fixture hooks dir");
    let mut config = repo.config().expect("fixture config");
    let _ = config.set_bool("core.autocrlf", false);
    if let Some(hooks_path) = hooks.to_str() {
        let _ = config.set_str("core.hooksPath", hooks_path);
    }
    repo
}

fn write_commit(
    repo: &git2::Repository,
    spec: &FixtureSpec,
    parent: Option<git2::Oid>,
) -> git2::Oid {
    write_commit_ref(repo, spec, parent, Some("HEAD"))
}

fn write_commit_ref(
    repo: &git2::Repository,
    spec: &FixtureSpec,
    parent: Option<git2::Oid>,
    update_ref: Option<&str>,
) -> git2::Oid {
    let workdir = repo.workdir().expect("non-bare fixture");
    std::fs::write(workdir.join("note.txt"), spec.content).expect("write fixture file");
    let mut index = repo.index().expect("fixture index");
    index
        .add_path(Path::new("note.txt"))
        .expect("stage fixture file");
    index.write().expect("write fixture index");
    let tree_id = index.write_tree().expect("write fixture tree");
    let tree = repo.find_tree(tree_id).expect("find fixture tree");
    let sig = git2::Signature::new(
        spec.author_name,
        spec.author_email,
        &git2::Time::new(spec.time, 0),
    )
    .expect("fixture signature");
    let parent_commit = parent.map(|oid| repo.find_commit(oid).expect("parent commit"));
    let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
    repo.commit(update_ref, &sig, &sig, spec.subject, &tree, &parents)
        .expect("create fixture commit")
}

fn build_fixture(dir: &Path) -> git2::Repository {
    let repo = init_repo(dir);
    let mut parent = None;
    for spec in &FIXTURE_OLDEST_FIRST {
        parent = Some(write_commit(&repo, spec, parent));
    }
    repo
}

fn git_log_subjects(dir: &Path) -> Option<Vec<String>> {
    let path = dir.to_str()?;
    let output = std::process::Command::new("git")
        .args(["-C", path, "-c", "safe.directory=*", "log", "--format=%s"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(
        String::from_utf8(output.stdout)
            .ok()?
            .lines()
            .map(str::to_string)
            .collect(),
    )
}

#[test]
fn walk_matches_git_log_equivalent_order_and_subjects() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    drop(repo);

    let subjects: Vec<&str> = commits.iter().map(|c| c.subject.as_str()).collect();
    assert_eq!(subjects, FIXTURE_SUBJECTS_NEWEST_FIRST);

    let authors: Vec<&str> = commits.iter().map(|c| c.author_name.as_str()).collect();
    assert_eq!(authors, FIXTURE_AUTHORS_NEWEST_FIRST);

    let git_subjects = git_log_subjects(tmp.path()).expect("git log on fixture");
    assert_eq!(
        subjects,
        git_subjects.iter().map(String::as_str).collect::<Vec<_>>()
    );
}

#[test]
fn load_commits_matches_fixture_contract() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    drop(repo);
    let commits = load_commits(tmp.path()).expect("open fixture");
    assert_eq!(commits.len(), 3);
    assert_eq!(commits[0].subject, "third: add notes");
    assert_eq!(commits[0].author_name, "Carol Example");
    assert_eq!(commits[0].time_seconds, 1_700_000_120);
    assert_eq!(commits[0].short_id.len(), 7);
    assert_eq!(commits[0].id.len(), COMMIT_ID_HEX_LEN);
    assert_eq!(&commits[0].id[..7], commits[0].short_id);
}

#[test]
fn unborn_repo_lists_no_commits() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let commits = list_commits(&repo).expect("unborn walk");
    assert!(commits.is_empty());
}

const WALK_SRC: &str = include_str!("walk.rs");

fn build_five_commit_fixture(dir: &Path) -> git2::Repository {
    let repo = build_fixture(dir);
    let mut parent = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    const EXTRA: [FixtureSpec; 2] = [
        FixtureSpec {
            subject: "fourth: more",
            author_name: "Dana Example",
            author_email: "dana@example.test",
            time: 1_700_000_180,
            content: "four\n",
        },
        FixtureSpec {
            subject: "fifth: last",
            author_name: "Eve Example",
            author_email: "eve@example.test",
            time: 1_700_000_240,
            content: "five\n",
        },
    ];
    for spec in &EXTRA {
        parent = write_commit(&repo, spec, Some(parent));
    }
    repo
}

fn walk_fn_src(name: &str) -> &'static str {
    let needle = format!("pub fn {name}");
    let start = WALK_SRC.find(&needle).unwrap_or_else(|| panic!("{name}"));
    let rest = &WALK_SRC[start..];
    let end = rest[needle.len()..]
        .find("\npub fn ")
        .map(|i| needle.len() + i)
        .unwrap_or(rest.len());
    &rest[..end]
}

#[test]
fn t2_paged_list_is_unbounded_prefix() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let full = list_commits(&repo).expect("full");
    let zero = list_commits_page(&repo, None, 0).expect("zero");
    assert!(zero.commits.is_empty());
    assert!(!zero.exhausted);
    assert!(zero.next_after.is_none());

    let two = list_commits_page(&repo, None, 2).expect("two");
    assert_eq!(two.commits.len(), 2);
    assert_eq!(two.commits[0].id, full[0].id);
    assert_eq!(two.commits[1].id, full[1].id);
    assert!(!two.exhausted);
    assert_eq!(two.next_after.as_deref(), Some(full[1].id.as_str()));

    let over = list_commits_page(&repo, None, 50).expect("over");
    assert_eq!(over.commits, full);
    assert!(over.exhausted);
    assert_eq!(
        over.next_after.as_deref(),
        full.last().map(|c| c.id.as_str())
    );
}

#[test]
fn t3_page_after_continues_without_duplicate_or_skip() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_five_commit_fixture(tmp.path());
    let full = list_commits(&repo).expect("full");
    assert_eq!(full.len(), 5);
    let first = list_commits_page(&repo, None, 2).expect("page1");
    assert_eq!(
        first
            .commits
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        full[..2].iter().map(|c| c.id.as_str()).collect::<Vec<_>>()
    );
    let second = list_commits_page(&repo, first.next_after.as_deref(), 2).expect("page2");
    assert_eq!(
        second
            .commits
            .iter()
            .map(|c| c.id.as_str())
            .collect::<Vec<_>>(),
        full[2..4].iter().map(|c| c.id.as_str()).collect::<Vec<_>>()
    );
    let third = list_commits_page(&repo, second.next_after.as_deref(), 2).expect("page3");
    assert_eq!(third.commits.len(), 1);
    assert_eq!(third.commits[0].id, full[4].id);
    assert!(third.exhausted);
}

#[test]
fn t4_unborn_paged_list_is_empty_exhausted() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let page = list_commits_page(&repo, None, 10).expect("unborn page");
    assert!(page.commits.is_empty());
    assert!(page.exhausted);
    assert!(page.next_after.is_none());
}

#[test]
fn t6_view_all_membership_is_oid_only() {
    assert!(WALK_SRC.contains("fn collect_reachable_oids"));
    let page_fn = walk_fn_src("list_all_branch_commits_page");
    assert!(
        !page_fn.contains("list_commits_for_branch"),
        "View-all page must not rebuild CommitInfo per branch"
    );
    assert!(page_fn.contains("collect_reachable_oids"));
    let collect_start = WALK_SRC
        .find("fn collect_reachable_oids")
        .expect("collect_reachable_oids");
    let collect = &WALK_SRC[collect_start..];
    let collect_end = collect[1..]
        .find("\nfn ")
        .map(|i| i + 1)
        .unwrap_or(collect.len());
    let collect_fn = &collect[..collect_end];
    assert!(!collect_fn.contains("commit_info"));
    assert!(!collect_fn.contains("list_commits_for_branch"));
}

#[test]
fn t7_paged_view_all_keeps_lane_on_first_page() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.branch("topic", &head, false).expect("topic");
    let side = FixtureSpec {
        subject: "topic: side work",
        author_name: "Dana Example",
        author_email: "dana@example.test",
        time: 1_700_000_180,
        content: "side\n",
    };
    write_commit_ref(&repo, &side, Some(head.id()), Some("refs/heads/topic"));
    let full = list_all_branch_commits(&repo).expect("full view all");
    let page = list_all_branch_commits_page(&repo, None, 2).expect("page");
    assert_eq!(page.commits.len(), 2);
    assert_eq!(page.commits[0], full[0]);
    assert_eq!(page.commits[1], full[1]);
    assert_eq!(page.commits[0].subject, "topic: side work");
    assert_eq!(
        page.commits[0]
            .lane
            .as_ref()
            .map(|lane| lane.branch.as_str()),
        Some("topic")
    );
    assert!(page.commits[1].lane.is_none());
}

#[test]
fn load_commit_pages_match_list_pages() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let listed = list_commits_page(&repo, None, 2).expect("list");
    let branched = list_commits_for_branch_page(&repo, "main", None, 2).expect("branch list");
    drop(repo);
    let loaded = load_commits_page(tmp.path(), None, 2).expect("load");
    let loaded_branch =
        load_commits_for_branch_page(tmp.path(), "main", None, 2).expect("load branch");
    let loaded_all = load_all_branch_commits_page(tmp.path(), None, 10).expect("load all");
    assert_eq!(loaded, listed);
    assert_eq!(loaded_branch, branched);
    assert_eq!(loaded.commits, loaded_branch.commits);
    assert_eq!(loaded_all.commits.len(), 3);
    assert!(loaded_all.exhausted);
}

#[test]
fn t22_paged_walk_is_not_first_parent() {
    assert!(!WALK_SRC.contains("simplify_first_parent"));
    let page_fn = walk_fn_src("list_commits_page");
    assert!(!page_fn.contains("first_parent"));
    assert!(WALK_SRC.contains("git2::Sort::TIME"));
    assert!(
        !WALK_SRC.contains("Sort::TOPOLOGICAL"),
        "a topological revwalk reads every commit before the first page"
    );
}

#[test]
fn local_branches_list_head_and_side_branch_without_checkout() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let oldest = repo
        .find_commit(git2::Oid::from_str(&commits[2].id).expect("oldest oid"))
        .expect("oldest commit");
    repo.branch("topic", &oldest, false)
        .expect("create side branch");

    let branches = list_local_branches(&repo).expect("list branches");
    let names: Vec<&str> = branches.iter().map(|branch| branch.name.as_str()).collect();
    assert_eq!(names, ["main", "topic"]);
    assert!(branches[0].is_head);
    assert!(!branches[1].is_head);
    assert_eq!(repo.head().expect("head").shorthand(), Some("main"));
    assert_eq!(default_history_branch(&branches), Some("main"));

    let topic = list_commits_for_branch(&repo, "topic").expect("topic walk");
    assert_eq!(topic.len(), 1);
    assert_eq!(topic[0].subject, "first: initial commit");
    assert_eq!(list_commits(&repo).expect("head walk").len(), 3);

    repo.set_head("refs/heads/topic")
        .expect("point HEAD at topic");
    let switched = list_local_branches(&repo).expect("list after HEAD move");
    assert_eq!(
        switched
            .iter()
            .map(|branch| branch.name.as_str())
            .collect::<Vec<_>>(),
        ["main", "topic"]
    );
    assert!(!switched[0].is_head);
    assert!(switched[1].is_head);
    assert_eq!(default_history_branch(&switched), Some("main"));
}

#[test]
fn primary_branch_stays_first_with_later_branches() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.branch("num-10", &head, false).expect("num-10");
    repo.branch("num-2", &head, false).expect("num-2");
    let names: Vec<String> = list_local_branches(&repo)
        .expect("list branches")
        .into_iter()
        .map(|branch| branch.name)
        .collect();
    assert_eq!(names[0], "main");
    assert_eq!(names.len(), 3);
    assert!(names.contains(&"num-10".to_string()));
    assert!(names.contains(&"num-2".to_string()));
}

#[test]
fn view_all_lanes_side_branch_commits_only() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.branch("topic", &head, false).expect("topic");
    let side = FixtureSpec {
        subject: "topic: side work",
        author_name: "Dana Example",
        author_email: "dana@example.test",
        time: 1_700_000_180,
        content: "side\n",
    };
    write_commit_ref(&repo, &side, Some(head.id()), Some("refs/heads/topic"));
    assert_eq!(repo.head().expect("head").shorthand(), Some("main"));

    let all = list_all_branch_commits(&repo).expect("view all");
    assert_eq!(all.len(), 4);
    assert_eq!(all[0].subject, "topic: side work");
    assert_eq!(all[0].lane.as_ref().map(|lane| lane.index), Some(0));
    assert_eq!(
        all[0].lane.as_ref().map(|lane| lane.branch.as_str()),
        Some("topic")
    );
    assert!(all[1].lane.is_none());
    assert!(all[2].lane.is_none());
    assert!(all[3].lane.is_none());
    assert_eq!(all[1].subject, "third: add notes");
}

#[test]
fn unborn_repo_lists_no_local_branches() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let branches = list_local_branches(&repo).expect("unborn branches");
    assert!(branches.is_empty());
}

#[test]
fn open_non_repo_errors() {
    let tmp = tempfile::tempdir().expect("temp dir");
    assert!(load_commits(tmp.path()).is_err());
}

fn same_canon(left: &Path, right: &Path) -> bool {
    left.canonicalize().ok() == right.canonicalize().ok()
}

fn add_linked_worktree(repo: &git2::Repository, dest: &Path, name: &str) {
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    let branch = repo.branch(name, &head, false).expect("worktree branch");
    let mut opts = git2::WorktreeAddOptions::new();
    opts.reference(Some(branch.get()));
    repo.worktree(name, dest, Some(&opts))
        .expect("add linked worktree");
}

#[test]
fn resolve_worktree_dot_git_dir_and_gitdir_file() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let main = tmp.path().join("main");
    std::fs::create_dir(&main).expect("main");
    let repo = build_fixture(&main);
    let via_worktree = resolve_git_worktree(&main).expect("worktree");
    let via_git_dir = resolve_git_worktree(&main.join(".git")).expect(".git directory");
    assert!(same_canon(&via_worktree, &main));
    assert!(same_canon(&via_git_dir, &main));

    let linked = tmp.path().join("linked");
    add_linked_worktree(&repo, &linked, "linked");
    drop(repo);
    let via_link = resolve_git_worktree(&linked).expect("linked worktree");
    let via_git_file = resolve_git_worktree(&linked.join(".git")).expect("gitdir file");
    assert!(linked.join(".git").is_file());
    assert!(same_canon(&via_link, &linked));
    assert!(same_canon(&via_git_file, &linked));
    assert_eq!(via_worktree, via_git_dir);
    assert_eq!(via_link, via_git_file);
}

#[test]
fn resolve_inner_gitdir_file_opens_linked_worktree() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let main = tmp.path().join("main");
    std::fs::create_dir(&main).expect("main");
    let repo = build_fixture(&main);
    let linked = tmp.path().join("linked");
    add_linked_worktree(&repo, &linked, "linked");
    drop(repo);
    let inner = main.join(".git").join("worktrees").join("linked");
    let via_inner = resolve_git_worktree(&inner).expect("worktree git dir");
    let via_gitdir_file = resolve_git_worktree(&inner.join("gitdir")).expect("gitdir file");
    assert!(same_canon(&via_inner, &linked));
    assert!(same_canon(&via_gitdir_file, &linked));
}

#[test]
fn resolve_rejects_non_repo_and_nul_gitdir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    assert!(resolve_git_worktree(tmp.path()).is_err());
    let notes = tmp.path().join("notes.txt");
    std::fs::write(&notes, "hello\n").expect("notes");
    assert!(resolve_git_worktree(&notes).is_err());

    let fake = tmp.path().join("fake");
    std::fs::create_dir(&fake).expect("fake");
    std::fs::write(fake.join(".git"), b"gitdir: \0/tmp\n").expect("nul gitdir");
    assert!(resolve_git_worktree(&fake).is_err());
    assert!(resolve_git_worktree(&fake.join(".git")).is_err());
}

#[test]
fn resolve_rejects_inner_gitdir_parent_dir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let main = tmp.path().join("main");
    std::fs::create_dir(&main).expect("main");
    drop(build_fixture(&main));
    let inner = main.join(".git").join("worktrees").join("evil");
    std::fs::create_dir_all(&inner).expect("inner");
    std::fs::write(inner.join("HEAD"), "ref: refs/heads/main\n").expect("HEAD");
    std::fs::write(inner.join("commondir"), "../..\n").expect("commondir");
    std::fs::write(inner.join("gitdir"), "../escape/.git\n").expect("gitdir ..");
    assert!(resolve_git_worktree(&inner.join("gitdir")).is_err());
}

#[test]
fn resolve_bare_repo_is_the_git_dir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let mut opts = git2::RepositoryInitOptions::new();
    opts.bare(true);
    opts.external_template(false);
    git2::Repository::init_opts(tmp.path(), &opts).expect("bare");
    let resolved = resolve_git_worktree(tmp.path()).expect("bare");
    assert!(same_canon(&resolved, tmp.path()));
}

#[test]
fn open_requires_repo_root_not_subdir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    drop(repo);
    let sub = tmp.path().join("subdir");
    std::fs::create_dir(&sub).expect("subdir");
    assert!(load_commits(&sub).is_err());
}

fn write_nul_bin_commit(repo: &git2::Repository) -> git2::Oid {
    let workdir = repo.workdir().expect("non-bare fixture");
    std::fs::write(workdir.join("nul.bin"), NUL_BIN_BYTES).expect("write nul.bin");
    let mut index = repo.index().expect("fixture index");
    index.add_path(Path::new("nul.bin")).expect("stage nul.bin");
    index.write().expect("write fixture index");
    let tree_id = index.write_tree().expect("write fixture tree");
    let tree = repo.find_tree(tree_id).expect("find fixture tree");
    let sig = git2::Signature::new(
        "Dana Example",
        "dana@example.test",
        &git2::Time::new(1_700_000_180, 0),
    )
    .expect("fixture signature");
    repo.commit(Some("HEAD"), &sig, &sig, "binary: nul.bin", &tree, &[])
        .expect("create nul.bin commit")
}

#[test]
fn newest_commit_preview_matches_fixture_patch() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let newest = commit_preview(&repo, parse_object_id(&commits[0].id).expect("full id"))
        .expect("preview newest");
    drop(repo);

    assert_eq!(newest.id, commits[0].id);
    assert_eq!(newest.message.trim(), "third: add notes");
    assert!(newest.message.contains("third: add notes"));
    assert_eq!(newest.diff, FIXTURE_NEWEST_PATCH);

    let loaded = load_commit_preview(tmp.path(), &commits[0].id).expect("load preview");
    assert_eq!(loaded, newest);
}

#[test]
fn root_commit_preview_adds_note_txt() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    assert_eq!(commits[2].subject, "first: initial commit");
    let root = commit_preview(&repo, parse_object_id(&commits[2].id).expect("full id"))
        .expect("preview root");
    assert!(root.message.contains("first: initial commit"));
    assert_eq!(root.diff, FIXTURE_ROOT_PATCH);
    assert!(root.diff.contains("+one\n"));
}

#[test]
fn nul_file_preview_is_data_not_executed() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let oid = write_nul_bin_commit(&repo);
    let preview = commit_preview(&repo, oid).expect("preview nul.bin");
    assert!(preview.diff.contains("nul.bin"));
    assert_eq!(preview.diff, FIXTURE_NUL_BIN_PATCH);
    assert!(preview.diff.contains("Binary files"));
}

#[test]
fn unborn_repo_preview_errors() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let commits = list_commits(&repo).expect("unborn walk");
    assert!(commits.is_empty());
    drop(repo);
    let missing = "0123456789abcdef0123456789abcdef01234567";
    assert!(load_commit_preview(tmp.path(), missing).is_err());
}

#[test]
fn missing_commit_preview_errors() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    drop(repo);
    let missing = "0123456789abcdef0123456789abcdef01234567";
    assert!(load_commit_preview(tmp.path(), missing).is_err());
}

#[test]
fn preview_requires_repo_root_not_subdir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    drop(repo);
    let sub = tmp.path().join("subdir");
    std::fs::create_dir(&sub).expect("subdir");
    assert!(load_commit_preview(&sub, &commits[0].id).is_err());
}

#[test]
fn short_commit_id_preview_errors() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    drop(repo);
    assert!(load_commit_preview(tmp.path(), &commits[0].short_id).is_err());
}

#[test]
fn newest_commit_files_and_sides_match_note_txt() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let files = commit_files(&repo, parse_object_id(&commits[0].id).expect("id")).expect("files");
    assert_eq!(files.len(), 1);
    assert_eq!(files[0].path, "note.txt");
    assert_eq!(files[0].kind, FileChangeKind::Modified);
    let sides = file_sides(
        &repo,
        parse_object_id(&commits[0].id).expect("id"),
        "note.txt",
    )
    .expect("sides");
    drop(repo);
    assert_eq!(sides.old_text.as_deref(), Some("two\n"));
    assert_eq!(sides.new_text.as_deref(), Some("three\n"));
    assert!(!sides.binary);
    let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
    assert_eq!(aligned.left, "two\n");
    assert_eq!(aligned.right, "three\n");
    assert_eq!(
        marked(&aligned.left, &aligned.left_marks),
        vec![(AlignKind::Removed, "two".into())]
    );
    assert_eq!(
        marked(&aligned.right, &aligned.right_marks),
        vec![(AlignKind::Added, "three".into())]
    );
    let loaded = load_file_sides(tmp.path(), &commits[0].id, "note.txt").expect("load sides");
    assert_eq!(loaded, sides);
}

#[test]
fn root_commit_file_is_added_note_txt() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let files = commit_files(&repo, parse_object_id(&commits[2].id).expect("id")).expect("files");
    assert_eq!(files[0].path, "note.txt");
    assert_eq!(files[0].kind, FileChangeKind::Added);
    let sides = file_sides(
        &repo,
        parse_object_id(&commits[2].id).expect("id"),
        "note.txt",
    )
    .expect("sides");
    assert!(sides.old_text.is_none());
    assert_eq!(sides.new_text.as_deref(), Some("one\n"));
    assert!(!sides.binary);
    let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
    assert!(aligned.left_marks.is_empty());
    assert_eq!(
        marked(&aligned.right, &aligned.right_marks),
        vec![(AlignKind::Added, "one".into())]
    );
}

#[test]
fn t23_list_commits_touching_path_newest_first() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);

    let note = list_commits_touching_path(tmp.path(), Path::new("note.txt")).expect("note");
    let subjects: Vec<&str> = note.iter().map(|commit| commit.subject.as_str()).collect();
    assert_eq!(subjects, FIXTURE_SUBJECTS_NEWEST_FIRST);

    let missing =
        list_commits_touching_path(tmp.path(), Path::new("missing/path.txt")).expect("missing");
    assert!(missing.is_empty());

    std::fs::write(tmp.path().join("late.txt"), "late\n").expect("late file");
    stage_path(tmp.path(), Path::new("late.txt")).expect("stage late");
    commit_index(tmp.path(), "fourth: late file").expect("commit late");
    let late = list_commits_touching_path(tmp.path(), Path::new("late.txt")).expect("late path");
    assert_eq!(late.len(), 1);
    assert_eq!(late[0].subject, "fourth: late file");
    let note_after =
        list_commits_touching_path(tmp.path(), Path::new("note.txt")).expect("note after late");
    assert_eq!(note_after.len(), 3);

    let unborn = tempfile::tempdir().expect("unborn");
    drop(init_repo(unborn.path()));
    let empty = list_commits_touching_path(unborn.path(), Path::new("note.txt")).expect("unborn");
    assert!(empty.is_empty());

    assert!(list_commits_touching_path(tmp.path(), Path::new(".git/config")).is_err());
    let mut shuffled = note.clone();
    shuffled.reverse();
    sort_path_commits_by_date(&mut shuffled);
    assert_eq!(
        shuffled
            .iter()
            .map(|commit| commit.subject.as_str())
            .collect::<Vec<_>>(),
        FIXTURE_SUBJECTS_NEWEST_FIRST
    );
    assert_eq!(first_changed_version_index(&[true, false, false]), 1);
    assert_eq!(first_changed_version_index(&[false, false]), 0);
    assert_eq!(first_changed_version_index(&[true, true]), 0);
    assert_eq!(first_changed_version_index(&[]), 0);
}

#[test]
fn t24_load_path_version_sides_without_checkout() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let older = commits[2].id.clone();
    let head_id = commits[0].id.clone();
    let head_before = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    drop(repo);

    std::fs::write(tmp.path().join("note.txt"), "worktree\n").expect("dirty worktree");
    let sides = load_path_version_sides(tmp.path(), Path::new("note.txt"), &older).expect("sides");
    assert_eq!(sides.path, "note.txt");
    assert_eq!(sides.old_text.as_deref(), Some("one\n"));
    assert_eq!(sides.new_text.as_deref(), Some("worktree\n"));
    assert!(!sides.binary);
    assert!(!file_sides_match_worktree(&sides));
    let at_head =
        load_path_version_sides(tmp.path(), Path::new("note.txt"), &head_id).expect("head sides");
    assert!(!file_sides_match_worktree(&at_head));
    let head_blob = at_head.old_text.clone().expect("head blob");
    std::fs::write(tmp.path().join("note.txt"), &head_blob).expect("match head");
    let at_head =
        load_path_version_sides(tmp.path(), Path::new("note.txt"), &head_id).expect("same as now");
    assert!(file_sides_match_worktree(&at_head));
    std::fs::write(tmp.path().join("note.txt"), "worktree\n").expect("dirty again");

    let repo = open_repository(tmp.path()).expect("reopen");
    let head_after = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    assert_eq!(head_before, head_after);

    let missing = "0123456789abcdef0123456789abcdef01234567";
    assert!(load_path_version_sides(tmp.path(), Path::new("note.txt"), missing).is_err());

    std::fs::remove_file(tmp.path().join("note.txt")).expect("unlink");
    let deleted = load_path_version_sides(tmp.path(), Path::new("note.txt"), &older)
        .expect("missing on disk");
    assert_eq!(deleted.old_text.as_deref(), Some("one\n"));
    assert!(deleted.new_text.is_none());
    assert!(!deleted.binary);
}

#[test]
fn path_log_functions_have_no_remote_fetch_or_commit_index() {
    const SRC: &str = include_str!("walk.rs");
    let start = SRC.find("// PATH_LOG_BEGIN").expect("PATH_LOG_BEGIN fence");
    let end = SRC.find("// PATH_LOG_END").expect("PATH_LOG_END fence");
    let body = &SRC[start..end];
    assert!(!body.contains("Remote"));
    assert!(!body.contains("fetch"));
    assert!(!body.contains("commit_index"));
    assert!(!body.contains("set_head"));
    assert!(!body.contains("ResetType"));
}

#[test]
fn t25_restore_oldest_note_keeps_head() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let oldest = commits[2].id.clone();
    let expected = blob_at_commit(&repo, &oldest, "note.txt");
    let head_before = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    drop(repo);

    restore_path_from_commit(tmp.path(), Path::new("note.txt"), &oldest).expect("restore");
    let restored = std::fs::read(tmp.path().join("note.txt")).expect("read");
    assert_eq!(restored, expected);

    let repo = open_repository(tmp.path()).expect("reopen");
    let head_after = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    assert_eq!(head_before, head_after);
    assert_eq!(repo.head().expect("head").shorthand(), Some("main"));
}

#[test]
fn t26_restore_deleted_path_and_refuses_git_dir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);

    std::fs::write(tmp.path().join("gone.txt"), "gone\n").expect("write gone");
    stage_path(tmp.path(), Path::new("gone.txt")).expect("stage gone");
    let with_gone = commit_index(tmp.path(), "add gone").expect("commit gone");
    std::fs::remove_file(tmp.path().join("gone.txt")).expect("delete gone");
    stage_path(tmp.path(), Path::new("gone.txt")).expect("stage delete");
    let after_delete = commit_index(tmp.path(), "drop gone").expect("commit drop");
    assert!(!tmp.path().join("gone.txt").exists());

    let missing = restore_path_from_commit(tmp.path(), Path::new("gone.txt"), &after_delete)
        .expect_err("missing in tree");
    assert!(
        missing.message().contains("not found"),
        "{}",
        missing.message()
    );

    restore_path_from_commit(tmp.path(), Path::new("gone.txt"), &with_gone).expect("recreate");
    assert_eq!(
        std::fs::read(tmp.path().join("gone.txt")).expect("read gone"),
        b"gone\n"
    );

    let config = tmp.path().join(".git").join("config");
    assert!(config.is_file());
    assert!(restore_path_from_commit(tmp.path(), Path::new(".git/config"), &with_gone).is_err());
    assert!(config.is_file());
}

#[test]
fn t27_restore_is_unstaged_no_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    let oldest = commits[2].id.clone();
    let index_before = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    drop(repo);
    let count_before = load_commits(tmp.path()).expect("commits").len();

    restore_path_from_commit(tmp.path(), Path::new("note.txt"), &oldest).expect("restore");

    let status = load_status(tmp.path()).expect("status");
    let entry = status
        .entries
        .iter()
        .find(|entry| entry.path == "note.txt")
        .expect("note.txt");
    assert_eq!(entry.unstaged, Some(StatusKind::Modified));
    assert!(entry.staged.is_none());
    assert_eq!(
        load_commits(tmp.path()).expect("commits").len(),
        count_before
    );

    let repo = open_repository(tmp.path()).expect("reopen");
    let index_after = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    assert_eq!(index_before, index_after);
}

#[test]
fn restore_path_from_commit_refuses_conflicted_path() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let oldest = list_commits(&repo).expect("walk")[2].id.clone();
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let before = std::fs::read(tmp.path().join("note.txt")).expect("before");
    let err = restore_path_from_commit(tmp.path(), Path::new("note.txt"), &oldest)
        .expect_err("conflicted");
    assert!(err.message().contains("conflict"));
    let after = std::fs::read(tmp.path().join("note.txt")).expect("after");
    assert_eq!(before, after);
}

#[test]
fn file_restore_leaf_has_no_remote_fetch_or_commit_index() {
    const SRC: &str = include_str!("file_restore.rs");
    assert!(!SRC.contains("Remote"));
    assert!(!SRC.contains("fetch"));
    assert!(!SRC.contains("commit_index"));
    assert!(!SRC.contains("set_head"));
    assert!(!SRC.contains("ResetType"));
    assert!(!SRC.contains("Hard"));
}

#[test]
fn conflict_keep_hunks_are_sections_of_each_commit() {
    let ancestor = Some("keep\nname = base\nage = 1\ntail\n");
    let local = Some("keep\nname = alice\nage = 1\ncity = paris\ntail\n");
    let pull = Some("keep\nname = bob\ntail\n");
    let hunks = conflict_keep_hunks(ancestor, local, pull);
    assert_eq!(hunks.len(), 1, "{hunks:?}");
    assert!(hunks[0].local_text.contains("name = alice\n"));
    assert!(hunks[0].local_text.contains("city = paris\n"));
    assert!(hunks[0].pull_text.contains("name = bob\n"));
    assert!(!hunks[0].pull_text.contains("paris"));
    assert!(!hunks[0].local_text.contains("bob"));
    let choices = vec![Some(ConflictRegionChoice::Local); hunks.len()];
    let kept = render_kept_hunks(ancestor, &hunks, &choices);
    assert_eq!(
        kept.text,
        "keep\nname = alice\nage = 1\ncity = paris\ntail\n"
    );
    assert_eq!(kept.starts, vec!["keep\n".len()]);
    assert!(!conflict_markers_remain(&kept.text));
    let pull_kept = render_kept_hunks(
        ancestor,
        &hunks,
        &vec![Some(ConflictRegionChoice::Pull); hunks.len()],
    );
    assert_eq!(pull_kept.text, "keep\nname = bob\ntail\n");
    let both_kept = render_kept_hunks(
        ancestor,
        &hunks,
        &vec![Some(ConflictRegionChoice::Both); hunks.len()],
    );
    assert!(
        !both_kept.text.contains("age = 1\n"),
        "pull removed that line and local did not change it: {}",
        both_kept.text
    );
    assert!(
        both_kept.text.contains("name = alice\n"),
        "{}",
        both_kept.text
    );
    assert!(
        both_kept.text.contains("city = paris\n"),
        "{}",
        both_kept.text
    );
    assert!(
        both_kept.text.contains("name = bob\n"),
        "{}",
        both_kept.text
    );
    let unset = render_kept_hunks(ancestor, &hunks, &vec![None; hunks.len()]);
    assert!(conflict_markers_remain(&unset.text));
    let separated = conflict_keep_hunks(
        Some("keep\nleft\nmiddle\nright\nend\n"),
        Some("keep\nLEFT\nmiddle\nRIGHT\nend\n"),
        Some("keep\nleft\nmiddle\nright\nend\n"),
    );
    assert_eq!(separated.len(), 2, "{separated:?}");
    assert!(separated[0].local_text.contains("LEFT"));
    assert!(!separated[0].local_text.contains("RIGHT"));
    assert!(separated[1].local_text.contains("RIGHT"));
    assert_eq!(
        hunk_discard(Some(ConflictRegionChoice::Local)),
        Some(ConflictRegionChoice::Pull)
    );
    assert_eq!(
        hunk_discard(Some(ConflictRegionChoice::Pull)),
        Some(ConflictRegionChoice::Local)
    );
    assert_eq!(hunk_discard(Some(ConflictRegionChoice::Both)), None);
    assert_eq!(
        hunk_discard(Some(ConflictRegionChoice::BothPullFirst)),
        None
    );
    assert_eq!(hunk_discard(None), None);
    assert_eq!(conflict_hunk_label(0, 2), "Hunk 1 of 2");
    assert_eq!(next_hunk_index(0, 3), 1);
    assert_eq!(next_hunk_index(2, 3), 2);
    assert_eq!(next_hunk_index(0, 1), 0);
    assert_eq!(
        hunk_line_sign(ConflictRegionChoice::Local, true),
        HunkLineSign::Kept
    );
    assert_eq!(
        hunk_line_sign(ConflictRegionChoice::Local, false),
        HunkLineSign::Excluded
    );
    assert_eq!(
        hunk_line_sign(ConflictRegionChoice::Pull, true),
        HunkLineSign::Excluded
    );
    assert_eq!(
        hunk_line_sign(ConflictRegionChoice::Both, false),
        HunkLineSign::Kept
    );
    assert_eq!(
        hunk_line_sign(ConflictRegionChoice::BothPullFirst, true),
        HunkLineSign::Kept
    );
    let local_record = align_commit_record(ancestor, local);
    let pull_record = align_commit_record(ancestor, pull);
    let local_italic = span_text(&local_record.text, &hunks[0].local_omit);
    let pull_italic = span_text(&pull_record.text, &hunks[0].pull_omit);
    assert!(local_italic.contains("alice"), "{local_italic}");
    assert!(local_italic.contains("city = paris"), "{local_italic}");
    assert!(!local_italic.contains("base"), "{local_italic}");
    assert!(!local_italic.contains("age = 1"), "{local_italic}");
    assert!(pull_italic.contains("bob"), "{pull_italic}");
    assert!(!pull_italic.contains("base"), "{pull_italic}");
    assert!(!pull_italic.contains("age = 1"), "{pull_italic}");
    let removed = conflict_keep_hunks(
        Some("keep\nage = 1\ntail\n"),
        Some("keep\ntail\n"),
        Some("keep\nage = 1\ntail\n"),
    );
    assert_eq!(removed.len(), 1, "{removed:?}");
    assert!(
        removed[0].local_omit.is_empty(),
        "a removed field stays red and is not italic"
    );
    assert!(
        removed[0].pull_omit.is_empty(),
        "the other commit does not receive that removed field as italic"
    );
}

fn span_text(text: &str, spans: &[(usize, usize)]) -> String {
    let chars: Vec<char> = text.chars().collect();
    spans
        .iter()
        .map(|(start, end)| chars[*start..*end].iter().collect::<String>())
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn align_commit_record_stays_inside_one_commit() {
    let ancestor = Some("keep\nname = base\nage = 1\n");
    let local = align_commit_record(
        ancestor,
        Some("keep\nname = alice\nage = 1\ncity = paris\n"),
    );
    let pull = align_commit_record(ancestor, Some("keep\nname = bob\n"));
    assert!(!local.text.contains("bob"));
    assert!(!pull.text.contains("alice"));
    assert!(!pull.text.contains("paris"));
    assert!(marked(&local.text, &local.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Added && text == "alice"));
    assert!(marked(&local.text, &local.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Removed && text == "base"));
    assert!(marked(&local.text, &local.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Added && text == "city = paris"));
    assert!(marked(&pull.text, &pull.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Added && text == "bob"));
    assert!(marked(&pull.text, &pull.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Removed && text == "base"));
    assert!(marked(&pull.text, &pull.marks)
        .iter()
        .any(|(kind, text)| *kind == AlignKind::Removed && text == "age = 1"));
    let added = align_commit_record(None, Some("only\n"));
    assert_eq!(
        marked(&added.text, &added.marks),
        vec![(AlignKind::Added, "only".into())]
    );
    let removed = align_commit_record(Some("only\n"), None);
    assert_eq!(
        marked(&removed.text, &removed.marks),
        vec![(AlignKind::Removed, "only".into())]
    );
}

#[test]
fn text_line_changes_counts_replacements_and_new_lines() {
    assert_eq!(
        text_line_changes(Some("a\nb\nc\n"), Some("a\nB\nc\nD\n")),
        (2, 1)
    );
    assert_eq!(text_line_changes(None, Some("x\ny\n")), (2, 0));
    assert_eq!(text_line_changes(Some("z\n"), None), (0, 1));
}

#[test]
fn align_sides_pads_unique_lines() {
    let aligned = align_sides(Some("keep\ngone\n"), Some("keep\nnew\n"));
    assert_eq!(aligned.left, "keep\ngone\n");
    assert_eq!(aligned.right, "keep\nnew\n");
    assert_eq!(
        marked(&aligned.left, &aligned.left_marks),
        vec![(AlignKind::Removed, "gone".into())]
    );
    assert_eq!(
        marked(&aligned.right, &aligned.right_marks),
        vec![(AlignKind::Added, "new".into())]
    );
    let extra = align_sides(Some("a\nb\n"), Some("a\n"));
    assert_eq!(
        marked(&extra.left, &extra.left_marks),
        vec![(AlignKind::Removed, "b".into())]
    );
    assert!(extra.right_marks.is_empty());
    assert_eq!(extra.right, "a\n\n");
}

#[test]
fn align_sides_pairs_replacement_hunks() {
    let aligned = align_sides(
        Some("keep\nr1\nr2\nr3\nr4\nafter\n"),
        Some("keep\na1\na2\na3\na4\nafter\n"),
    );
    assert_eq!(aligned.left, "keep\nr1\nr2\nr3\nr4\nafter\n");
    assert_eq!(aligned.right, "keep\na1\na2\na3\na4\nafter\n");
    assert_eq!(
        marked(&aligned.left, &aligned.left_marks),
        vec![
            (AlignKind::Removed, "r1".into()),
            (AlignKind::Removed, "r2".into()),
            (AlignKind::Removed, "r3".into()),
            (AlignKind::Removed, "r4".into()),
        ]
    );
    assert_eq!(
        marked(&aligned.right, &aligned.right_marks),
        vec![
            (AlignKind::Added, "a1".into()),
            (AlignKind::Added, "a2".into()),
            (AlignKind::Added, "a3".into()),
            (AlignKind::Added, "a4".into()),
        ]
    );
    let uneven = align_sides(Some("keep\nr1\nr2\nr3\n"), Some("keep\na1\n"));
    assert_eq!(uneven.left, "keep\nr1\nr2\nr3\n");
    assert_eq!(uneven.right, "keep\na1\n\n\n");
    assert_eq!(
        marked(&uneven.left, &uneven.left_marks),
        vec![
            (AlignKind::Removed, "r1".into()),
            (AlignKind::Removed, "r2".into()),
            (AlignKind::Removed, "r3".into()),
        ]
    );
    assert_eq!(
        marked(&uneven.right, &uneven.right_marks),
        vec![(AlignKind::Added, "a1".into())]
    );
}

#[test]
fn changed_line_flags_marks_only_change_rows() {
    let aligned = align_sides(Some("keep\ngone\nafter\n"), Some("keep\nnew\nafter\n"));
    assert_eq!(changed_line_flags(&aligned), vec![false, true, false]);
}

#[test]
fn aligned_rows_for_hunk_maps_git_line_span() {
    let old = Some("a\nb\nc\nd\ne\nf\n");
    let new = Some("a\nB\nc\nd\nE\nf\n");
    assert_eq!(aligned_rows_for_hunk(old, new, 2, 1, 2, 1), Some((1, 1)));
    assert_eq!(aligned_rows_for_hunk(old, new, 5, 1, 5, 1), Some((4, 4)));
    assert_eq!(aligned_rows_for_hunk(old, new, 1, 3, 1, 3), Some((0, 2)));
    let flags = changed_line_flags(&align_sides(old, new));
    assert_eq!(aligned_hunk_scroll_line((0, 2), &flags, true), 1);
    assert_eq!(aligned_hunk_scroll_line((0, 2), &flags, false), 0);
    assert_eq!(
        hunk_current_paint_lines((0, 2), &flags, false),
        vec![0, 1, 2]
    );
    assert_eq!(hunk_current_paint_lines((0, 2), &flags, true), vec![1]);
}

#[test]
fn changed_hunks_groups_consecutive_change_rows() {
    assert!(changed_hunks(&[]).is_empty());
    assert_eq!(changed_hunks(&[true, true, true]), vec![(0, 2)]);
    assert_eq!(
        changed_hunks(&[false, true, true, false, false, true, false]),
        vec![(1, 2), (5, 5)]
    );
}

#[test]
fn keep_changed_lines_drops_context_rows() {
    let aligned = align_sides(Some("keep\ngone\nafter\n"), Some("keep\nnew\nafter\n"));
    let filtered = keep_changed_lines(aligned);
    assert_eq!(filtered.left, "gone\n");
    assert_eq!(filtered.right, "new\n");
    assert_eq!(
        marked(&filtered.left, &filtered.left_marks),
        vec![(AlignKind::Removed, "gone".into())]
    );
    assert_eq!(
        marked(&filtered.right, &filtered.right_marks),
        vec![(AlignKind::Added, "new".into())]
    );
    let same = align_sides(Some("a\nb\n"), Some("a\nb\n"));
    let kept = keep_changed_lines(same);
    assert_eq!(kept.left, "a\nb\n");
    assert_eq!(kept.right, "a\nb\n");
    let hunk = keep_changed_lines(align_sides(
        Some("keep\nr1\nr2\nafter\n"),
        Some("keep\na1\na2\nafter\n"),
    ));
    assert_eq!(hunk.left, "r1\nr2\n");
    assert_eq!(hunk.right, "a1\na2\n");
}

#[test]
fn two_non_adjacent_hunks_get_one_separator() {
    let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
    let flags = changed_line_flags(&aligned);
    assert_eq!(flags, vec![false, true, false, false, true, false]);
    assert_eq!(changed_hunks(&flags), vec![(1, 1), (4, 4)]);
    assert_eq!(
        hunk_separator_lines(&flags),
        vec![3],
        "the break sits after the two lines below the change"
    );
    let wide = [true, false, false, false, false, false, true];
    assert_eq!(hunk_separator_lines(&wide), vec![2]);
}

#[test]
fn hide_in_place_numbers_differ_from_drop() {
    let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
    let flags = changed_line_flags(&aligned);
    let hide: Vec<usize> = flags
        .iter()
        .enumerate()
        .filter(|(_, changed)| **changed)
        .map(|(i, _)| i + 1)
        .collect();
    let filtered = keep_changed_lines(aligned);
    let drop: Vec<usize> = (1..=split_display_lines(&filtered.left).len()).collect();
    assert_eq!(hide, vec![2, 5]);
    assert_eq!(drop, vec![1, 2]);
    assert_ne!(hide, drop);
}

#[test]
fn hide_keeps_align_sides_line_count_drop_shortens() {
    let aligned = align_sides(Some("a\nB\nc\nd\nE\nf\n"), Some("a\nX\nc\nd\nY\nf\n"));
    let aligned_n = split_display_lines(&aligned.left).len();
    assert_eq!(aligned_n, split_display_lines(&aligned.right).len());
    let filtered = keep_changed_lines(aligned);
    let drop_n = split_display_lines(&filtered.left).len();
    assert_eq!(drop_n, split_display_lines(&filtered.right).len());
    assert_eq!(aligned_n, 6);
    assert_eq!(drop_n, 2);
    assert!(drop_n < aligned_n);
}

#[test]
fn no_separator_for_single_or_empty_hunks() {
    assert_eq!(changed_hunks(&[true, true, true]), vec![(0, 2)]);
    assert!(hunk_separator_lines(&[true, true, true]).is_empty());

    assert_eq!(changed_hunks(&[false, true, true, false]), vec![(1, 2)]);
    assert!(hunk_separator_lines(&[false, true, true, false]).is_empty());

    assert_eq!(changed_hunks(&[true, true, true, true]), vec![(0, 3)]);
    assert!(hunk_separator_lines(&[true, true, true, true]).is_empty());

    assert!(changed_hunks(&[]).is_empty());
    assert!(hunk_separator_lines(&[]).is_empty());
}

#[test]
fn pad_rows_stay_inside_the_hunk() {
    let uneven = align_sides(Some("keep\nr1\nr2\nr3\n"), Some("keep\na1\n"));
    let flags = changed_line_flags(&uneven);
    assert_eq!(flags, vec![false, true, true, true]);
    assert_eq!(changed_hunks(&flags), vec![(1, 3)]);
    assert!(hunk_separator_lines(&flags).is_empty());
}

#[test]
fn align_sides_inline_only_changed_tokens() {
    let aligned = align_sides(Some("hello world\n"), Some("hello earth\n"));
    assert_eq!(aligned.left, "hello world\n");
    assert_eq!(aligned.right, "hello earth\n");
    assert_eq!(
        marked(&aligned.left, &aligned.left_marks),
        vec![(AlignKind::Removed, "world".into())]
    );
    assert_eq!(
        marked(&aligned.right, &aligned.right_marks),
        vec![(AlignKind::Added, "earth".into())]
    );
    let same = align_sides(Some("unchanged\nsecond\n"), Some("unchanged\nsecond\n"));
    assert!(same.left_marks.is_empty());
    assert!(same.right_marks.is_empty());
}

#[test]
fn nul_bin_file_sides_marked_binary() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    let oid = write_nul_bin_commit(&repo);
    let files = commit_files(&repo, oid).expect("files");
    assert!(files.iter().any(|file| file.path == "nul.bin"));
    let sides = file_sides(&repo, oid, "nul.bin").expect("sides");
    assert!(sides.binary);
    assert!(sides.old_text.is_none());
    assert!(sides.new_text.is_none());
}

#[test]
fn restore_to_oldest_drops_later_commits() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let commits = list_commits(&repo).expect("walk fixture");
    assert_eq!(commits.len(), 3);
    let oldest = commits[2].id.clone();
    drop(repo);
    restore_branch_to_commit(tmp.path(), "main", &oldest).expect("restore");
    let after = load_commits(tmp.path()).expect("reload");
    assert_eq!(after.len(), 1);
    assert_eq!(after[0].id, oldest);
    assert_eq!(after[0].subject, "first: initial commit");
}

#[test]
fn restore_side_branch_does_not_move_main_or_head() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let main_tip = repo.head().expect("head").peel_to_commit().expect("commit");
    let main_tip_id = main_tip.id();
    repo.branch("topic", &main_tip, false).expect("topic");
    drop(main_tip);
    let side = FixtureSpec {
        subject: "topic: side work",
        author_name: "Dana Example",
        author_email: "dana@example.test",
        time: 1_700_000_180,
        content: "side\n",
    };
    write_commit_ref(&repo, &side, Some(main_tip_id), Some("refs/heads/topic"));
    let main_before = list_commits_for_branch(&repo, "main").expect("main before");
    assert_eq!(main_before.len(), 3);
    drop(repo);

    restore_branch_to_commit(tmp.path(), "topic", &main_before[0].id).expect("restore topic");

    let repo = git2::Repository::open(tmp.path()).expect("reopen");
    assert_eq!(repo.head().expect("head").shorthand(), Some("main"));
    let main_after = list_commits_for_branch(&repo, "main").expect("main after");
    assert_eq!(main_after.len(), 3);
    assert_eq!(main_after[0].id, main_before[0].id);
    let topic = list_commits_for_branch(&repo, "topic").expect("topic after");
    assert_eq!(topic[0].id, main_before[0].id);
    assert_eq!(topic[0].subject, "third: add notes");
}

fn set_identity(repo: &git2::Repository) {
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "M1 Tester").expect("user.name");
    config
        .set_str("user.email", "m1@example.test")
        .expect("user.email");
}

fn blob_at_head(repo: &git2::Repository, path: &str) -> Vec<u8> {
    let tree = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .tree()
        .expect("tree");
    let entry = tree.get_path(Path::new(path)).expect("path in tree");
    repo.find_blob(entry.id()).expect("blob").content().to_vec()
}

fn blob_at_commit(repo: &git2::Repository, commit_id: &str, path: &str) -> Vec<u8> {
    let commit = repo
        .find_commit(git2::Oid::from_str(commit_id).expect("oid"))
        .expect("commit");
    let entry = commit
        .tree()
        .expect("tree")
        .get_path(Path::new(path))
        .expect("path in tree");
    repo.find_blob(entry.id()).expect("blob").content().to_vec()
}

fn conflict_index_entry(path: &[u8], id: git2::Oid, stage: u16) -> git2::IndexEntry {
    git2::IndexEntry {
        ctime: git2::IndexTime::new(0, 0),
        mtime: git2::IndexTime::new(0, 0),
        dev: 0,
        ino: 0,
        mode: 0o100644,
        uid: 0,
        gid: 0,
        file_size: 0,
        id,
        flags: stage << 12,
        flags_extended: 0,
        path: path.to_vec(),
    }
}

#[test]
fn load_status_clean_fixture() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    let status = load_status(tmp.path()).expect("status");
    assert!(status.is_clean());
    assert_eq!(status.staged_count(), 0);
    assert!(!status.has_conflicts());
    assert!(!status.detached);
    assert!(!status.unborn);
    assert_eq!(status.branch.as_deref(), Some("main"));
}

#[test]
fn load_status_omits_ignored_paths() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    std::fs::write(tmp.path().join(".gitignore"), "target/\n").expect("gitignore");
    let mut index = repo.index().expect("index");
    index
        .add_path(Path::new(".gitignore"))
        .expect("stage gitignore");
    index.write().expect("write index");
    let tree_id = index.write_tree().expect("tree");
    let tree = repo.find_tree(tree_id).expect("find tree");
    let signature = git2::Signature::now("Test", "test@local").expect("sig");
    repo.commit(
        Some("HEAD"),
        &signature,
        &signature,
        "ignore build output",
        &tree,
        &[],
    )
    .expect("commit");
    drop(tree);
    drop(index);
    drop(repo);
    std::fs::create_dir_all(tmp.path().join("target/a")).expect("ignored dir");
    std::fs::write(tmp.path().join("target/a/b.txt"), "b\n").expect("nested");
    std::fs::write(tmp.path().join("target/c.txt"), "c\n").expect("sibling");
    let status = load_status(tmp.path()).expect("status");
    assert!(
        status
            .entries
            .iter()
            .all(|entry| !entry.path.starts_with("target")),
        "{:?}",
        status.entries
    );
    assert!(status.is_clean());
    assert_eq!(
        crate::library::NeedsWorkHint::from_status(&status),
        crate::library::NeedsWorkHint::Clean
    );
}

#[test]
fn load_status_omits_git_mgr_cache() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    let cache = tmp.path().join(".git-mgr/github");
    std::fs::create_dir_all(&cache).expect("mgr");
    std::fs::write(cache.join("about.json"), "{}\n").expect("about");
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    let status = load_status(tmp.path()).expect("status");
    assert!(status
        .entries
        .iter()
        .all(|entry| !entry.path.starts_with(".git-mgr")));
    assert!(status.entries.iter().any(|entry| entry.path == "extra.txt"));
}

#[test]
fn modified_stage_commit_tip_matches() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.entries.len(), 1);
    assert_eq!(status.entries[0].path, "note.txt");
    assert_eq!(status.entries[0].unstaged, Some(StatusKind::Modified));
    assert_eq!(status.entries[0].staged, None);

    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let status = load_status(tmp.path()).expect("staged status");
    assert_eq!(status.staged_count(), 1);
    assert!(!status.has_conflicts());
    assert_eq!(status.entries[0].staged, Some(StatusKind::Modified));
    assert_eq!(status.entries[0].unstaged, None);

    let oid = commit_index(tmp.path(), "fourth: change notes").expect("commit");
    let after = load_commits(tmp.path()).expect("walk");
    assert_eq!(after[0].id, oid);
    assert_eq!(after[0].subject, "fourth: change notes");
    let repo = open_repository(tmp.path()).expect("reopen");
    assert_eq!(blob_at_head(&repo, "note.txt"), b"changed\n");
    assert!(load_status(tmp.path()).expect("clean").is_clean());
}

#[test]
fn stage_unstaged_stages_all_non_conflicted() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    let n = stage_unstaged(tmp.path()).expect("stage all");
    assert_eq!(n, 2);
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.staged_count(), 2);
    assert!(status
        .entries
        .iter()
        .all(|entry| entry.unstaged.is_none() && entry.staged.is_some()));
    assert_eq!(stage_unstaged(tmp.path()).expect("idempotent"), 0);
}

#[test]
fn unstage_staged_unstages_all() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    assert_eq!(stage_unstaged(tmp.path()).expect("stage all"), 2);
    assert_eq!(unstage_staged(tmp.path()).expect("unstage all"), 2);
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.staged_count(), 0);
    assert!(status.entries.iter().all(|entry| entry.staged.is_none()));
    assert_eq!(unstage_staged(tmp.path()).expect("idempotent"), 0);
}

#[test]
fn unstage_returns_modified_worktree() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    unstage_path(tmp.path(), Path::new("note.txt")).expect("unstage");
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.entries[0].unstaged, Some(StatusKind::Modified));
    assert_eq!(status.entries[0].staged, None);
}

#[test]
fn untracked_stage_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.entries[0].path, "extra.txt");
    assert_eq!(status.entries[0].unstaged, Some(StatusKind::Untracked));
    stage_path(tmp.path(), Path::new("extra.txt")).expect("stage");
    commit_index(tmp.path(), "add extra").expect("commit");
    let repo = open_repository(tmp.path()).expect("reopen");
    assert_eq!(blob_at_head(&repo, "extra.txt"), b"new\n");
}

#[test]
fn staged_rename_is_one_renamed_row() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    let from = tmp.path().join("note.txt");
    let bytes = std::fs::read(&from).expect("read");
    std::fs::write(tmp.path().join("moved.txt"), &bytes).expect("copy");
    std::fs::remove_file(&from).expect("remove old");
    let before = load_status(tmp.path()).expect("before stage");
    assert!(before.entries.iter().any(|entry| entry.path == "note.txt"));
    assert!(before.entries.iter().any(|entry| entry.path == "moved.txt"));
    assert!(before
        .entries
        .iter()
        .all(|entry| entry.staged != Some(StatusKind::Renamed)));
    assert_eq!(stage_unstaged(tmp.path()).expect("stage"), 2);
    let status = load_status(tmp.path()).expect("after stage");
    assert_eq!(status.entries.len(), 1);
    assert_eq!(status.entries[0].path, "moved.txt");
    assert_eq!(status.entries[0].staged, Some(StatusKind::Renamed));
    assert_eq!(status.entries[0].unstaged, None);
    assert_eq!(status.entries[0].renamed_from.as_deref(), Some("note.txt"));
    let draft = commit_draft(&status.entries);
    assert_eq!(draft.subject, "rename note.txt to moved.txt");
    assert!(draft.comment.is_empty());
    unstage_path(tmp.path(), Path::new("moved.txt")).expect("unstage");
    let back = load_status(tmp.path()).expect("unstaged");
    assert!(back
        .entries
        .iter()
        .any(|entry| { entry.path == "note.txt" && entry.unstaged == Some(StatusKind::Deleted) }));
    assert!(back.entries.iter().any(|entry| {
        entry.path == "moved.txt" && entry.unstaged == Some(StatusKind::Untracked)
    }));
    assert!(back
        .entries
        .iter()
        .all(|entry| entry.staged != Some(StatusKind::Renamed)));
}

#[test]
fn add_and_delete_of_different_files_is_not_a_rename() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
    std::fs::write(tmp.path().join("extra.txt"), "other\n").expect("add");
    assert_eq!(stage_unstaged(tmp.path()).expect("stage"), 2);
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.entries.len(), 2);
    assert!(status
        .entries
        .iter()
        .any(|entry| entry.path == "note.txt" && entry.staged == Some(StatusKind::Deleted)));
    assert!(status
        .entries
        .iter()
        .any(|entry| entry.path == "extra.txt" && entry.staged == Some(StatusKind::Added)));
    assert!(status
        .entries
        .iter()
        .all(|entry| entry.staged != Some(StatusKind::Renamed)));
    let draft = commit_draft(&status.entries);
    assert_eq!(draft.subject, "add and remove 2 files");
    assert!(!draft.subject.contains("rename"));
}

#[test]
fn deleted_stage_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.entries[0].unstaged, Some(StatusKind::Deleted));
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage delete");
    commit_index(tmp.path(), "drop note").expect("commit");
    let repo = open_repository(tmp.path()).expect("reopen");
    let tree = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .tree()
        .expect("tree");
    assert!(tree.get_path(Path::new("note.txt")).is_err());
}

#[test]
fn unborn_first_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = init_repo(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "one\n").expect("write");
    let status = load_status(tmp.path()).expect("status");
    assert!(status.unborn);
    assert_eq!(status.entries[0].unstaged, Some(StatusKind::Untracked));
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    commit_index(tmp.path(), "first: initial commit").expect("commit");
    let commits = load_commits(tmp.path()).expect("walk");
    assert_eq!(commits.len(), 1);
    assert_eq!(commits[0].subject, "first: initial commit");
}

#[test]
fn subject_overflow_offset_counts_spaces() {
    let ok: String = "a".repeat(COMMIT_SUBJECT_LIMIT);
    assert_eq!(subject_overflow_offset(&ok), None);
    assert_eq!(subject_overflow_offset(""), None);
    let over = format!("{ok}x");
    assert_eq!(subject_overflow_offset(&over), Some(COMMIT_SUBJECT_LIMIT));
    let spaced = format!("{} ", "b".repeat(COMMIT_SUBJECT_LIMIT - 1));
    assert_eq!(subject_overflow_offset(&spaced), None);
    let spaced_over = format!("{spaced}c");
    assert_eq!(
        subject_overflow_offset(&spaced_over),
        Some(COMMIT_SUBJECT_LIMIT)
    );
}

#[test]
fn wrap_commit_comment_uses_72_and_keeps_paragraphs() {
    let short = "one line";
    assert_eq!(wrap_commit_comment(short), short);
    let long = "x".repeat(COMMIT_BODY_WIDTH + 10);
    let wrapped = wrap_commit_comment(&long);
    let rows: Vec<&str> = wrapped.lines().collect();
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].chars().count(), COMMIT_BODY_WIDTH);
    assert_eq!(rows[1].chars().count(), 10);
    let para = "hello world\n\nsecond";
    assert_eq!(wrap_commit_comment(para), para);
    let words = std::iter::repeat_n("word", 20)
        .collect::<Vec<_>>()
        .join(" ");
    assert!(words.chars().count() > COMMIT_BODY_WIDTH);
    let out = wrap_commit_comment(&words);
    let rows: Vec<&str> = out.lines().collect();
    assert!(rows.len() >= 2);
    for line in &rows {
        assert!(line.chars().count() <= COMMIT_BODY_WIDTH);
    }
}

#[test]
fn format_commit_message_joins_wrapped_body() {
    assert_eq!(format_commit_message("  sub  ", "  "), "sub");
    let body = "x".repeat(COMMIT_BODY_WIDTH + 5);
    let msg = format_commit_message("sub", &body);
    assert!(msg.starts_with("sub\n\n"));
    let body_part = msg.strip_prefix("sub\n\n").expect("prefix");
    assert!(body_part.lines().next().unwrap().chars().count() <= COMMIT_BODY_WIDTH);
}

#[test]
fn split_commit_message_inverts_format() {
    assert_eq!(split_commit_message("sub\n"), ("sub".into(), String::new()));
    assert_eq!(
        split_commit_message("sub\n\nwhy we added it\n"),
        ("sub".into(), "why we added it".into())
    );
    let formatted = format_commit_message("  sub  ", "why we added it");
    assert_eq!(
        split_commit_message(&formatted),
        ("sub".into(), "why we added it".into())
    );
    assert_eq!(
        split_commit_message("sub\nno blank line"),
        ("sub".into(), "no blank line".into())
    );
}

#[test]
fn commit_field_text_uses_suggestion_when_typed_is_blank() {
    assert_eq!(commit_field_text("", "docs: add note"), "docs: add note");
    assert_eq!(commit_field_text("   ", "docs: add note"), "docs: add note");
    assert_eq!(commit_field_text("\n", "update note.md"), "update note.md");
    assert_eq!(
        commit_field_text("  my subject  ", "docs: add note"),
        "my subject"
    );
    assert_eq!(commit_field_text("kept", ""), "kept");
    assert_eq!(commit_field_text("  ", "  "), "");
}

fn draft_row(path: &str, kind: StatusKind) -> StatusEntry {
    StatusEntry {
        path: path.to_string(),
        staged: Some(kind),
        unstaged: None,
        renamed_from: None,
    }
}

fn draft_rename(path: &str, from: &str) -> StatusEntry {
    StatusEntry {
        path: path.to_string(),
        staged: Some(StatusKind::Renamed),
        unstaged: None,
        renamed_from: Some(from.to_string()),
    }
}

#[test]
fn commit_draft_one_doc_added_modified_and_removed() {
    let added = commit_draft(&[draft_row("src/git/README.md", StatusKind::Added)]);
    assert_eq!(added.subject, "docs(git): add README.md");
    assert!(added.comment.is_empty());

    let modified = commit_draft(&[draft_row("CLI-GUIDE.md", StatusKind::Modified)]);
    assert_eq!(modified.subject, "docs: update CLI-GUIDE.md");
    assert!(modified.comment.is_empty());

    let removed = commit_draft(&[draft_row(
        "kit/rules/versioning-and-git.md",
        StatusKind::Deleted,
    )]);
    assert_eq!(removed.subject, "docs(rules): remove versioning-and-git.md");
    assert!(removed.comment.is_empty());
}

#[test]
fn commit_draft_one_test_one_chore_and_one_source_file() {
    let test = commit_draft(&[draft_row("src/git/tests.rs", StatusKind::Modified)]);
    assert_eq!(test.subject, "test(git): update tests.rs");
    assert!(!test.subject.contains("feat"));
    assert!(test.comment.is_empty());

    let chore = commit_draft(&[draft_row("Cargo.toml", StatusKind::Modified)]);
    assert_eq!(chore.subject, "chore: update Cargo.toml");

    let source = commit_draft(&[draft_row("src/git/commit.rs", StatusKind::Modified)]);
    assert_eq!(source.subject, "update commit.rs");
    assert!(!source.subject.contains("feat"));
    assert!(!source.subject.contains("fix"));
    assert!(!source.subject.contains("refactor"));
    assert!(source.comment.is_empty());

    assert_eq!(
        commit_scope(["src/app/window/files_changes.rs"]),
        Some("window".to_string())
    );
    assert_eq!(
        commit_path_class("src/host/linux/common/worktree/editor_tests.rs"),
        CommitPathClass::Test
    );
    assert_eq!(commit_path_class("debian/control"), CommitPathClass::Chore);
}

#[test]
fn commit_draft_many_docs_one_verb_and_one_scope() {
    let draft = commit_draft(&[
        draft_row("src/git/a.md", StatusKind::Modified),
        draft_row("src/git/c.md", StatusKind::Modified),
        draft_row("src/git/b.md", StatusKind::Modified),
    ]);
    assert_eq!(draft.subject, "docs(git): update 3 files");
    assert_eq!(
        draft.comment,
        "update src/git/a.md\nupdate src/git/b.md\nupdate src/git/c.md"
    );
}

#[test]
fn commit_draft_rename_uses_rename_and_leaves_add_plus_delete() {
    let one = commit_draft(&[draft_rename("src/git/moved.md", "src/git/note.md")]);
    assert_eq!(one.subject, "docs(git): rename note.md to moved.md");
    assert!(one.comment.is_empty());
    assert!(!one.subject.contains("feat"));
    assert!(!one.subject.contains("fix"));
    assert!(!one.subject.contains("refactor"));
    let moved_dir = commit_draft(&[draft_rename("notes/a.md", "docs/a.md")]);
    assert!(moved_dir.subject.contains("rename docs/a.md to notes/a.md"));
    let mixed = commit_draft(&[
        draft_rename("src/git/moved.rs", "src/git/old.rs"),
        draft_row("src/git/commit.rs", StatusKind::Modified),
    ]);
    assert_eq!(mixed.subject, "rename and update 2 files");
    assert!(mixed
        .comment
        .contains("rename src/git/old.rs to src/git/moved.rs"));
    assert!(mixed.comment.contains("update src/git/commit.rs"));
    let separate = commit_draft(&[
        draft_row("src/git/old.rs", StatusKind::Deleted),
        draft_row("src/git/new.rs", StatusKind::Added),
    ]);
    assert_eq!(separate.subject, "add and remove 2 files");
    assert!(!separate.subject.contains("rename"));
}

#[test]
fn commit_draft_add_plus_update_lists_both_verbs() {
    let draft = commit_draft(&[
        draft_row("src/git/status.rs", StatusKind::Modified),
        draft_row("src/git/commit.rs", StatusKind::Added),
    ]);
    assert_eq!(draft.subject, "add and update 2 files");
    assert!(draft.comment.contains("add src/git/commit.rs"));
    assert!(draft.comment.contains("update src/git/status.rs"));
    assert!(!draft.subject.contains("feat"));
    assert!(!draft.subject.contains("fix"));
}

#[test]
fn commit_draft_source_plus_markdown_does_not_guess_type() {
    let draft = commit_draft(&[
        draft_row("src/git/commit.rs", StatusKind::Modified),
        draft_row("src/git/README.md", StatusKind::Modified),
    ]);
    assert_eq!(draft.subject, "update 2 files");
    assert!(!draft.subject.contains("docs"));
    assert!(!draft.subject.contains("feat"));
    assert!(!draft.subject.contains("fix"));
    assert!(!draft.subject.contains("refactor"));
    assert!(draft.comment.contains("update src/git/commit.rs"));
    assert!(draft.comment.contains("update src/git/README.md"));
}

#[test]
fn commit_draft_two_areas_omit_scope() {
    let draft = commit_draft(&[
        draft_row("src/github/chrome.rs", StatusKind::Modified),
        draft_row("src/git/commit.rs", StatusKind::Modified),
    ]);
    assert_eq!(draft.subject, "update 2 files");
    assert!(!draft.subject.contains('('));
    assert_eq!(
        commit_scope(["src/git/commit.rs", "src/github/chrome.rs"]),
        None
    );
}

#[test]
fn commit_draft_subject_stays_within_50_characters() {
    let name = format!("{}.md", "n".repeat(60));
    let path = format!("src/git/{name}");
    let draft = commit_draft(&[draft_row(&path, StatusKind::Modified)]);
    assert!(!draft.subject.is_empty());
    assert!(draft.subject.chars().count() <= COMMIT_SUBJECT_LIMIT);
    assert!(draft.subject.starts_with("update "));
    assert!(!draft.subject.contains('('));
    assert!(draft.comment.is_empty());
}

#[test]
fn commit_draft_comment_cap_includes_and_n_more() {
    let rows: Vec<StatusEntry> = (0..20)
        .map(|index| draft_row(&format!("src/git/f{index:02}.md"), StatusKind::Modified))
        .collect();
    let draft = commit_draft(&rows);
    let lines: Vec<&str> = draft.comment.lines().collect();
    assert_eq!(lines.len(), COMMIT_DRAFT_COMMENT_LINES);
    let hidden = 20 - (COMMIT_DRAFT_COMMENT_LINES - 1);
    assert_eq!(
        *lines.last().expect("trailer"),
        format!("and {hidden} more")
    );
    for line in &lines {
        assert!(line.chars().count() <= COMMIT_BODY_WIDTH);
    }
    assert!(draft.subject.chars().count() <= COMMIT_SUBJECT_LIMIT);
}

#[test]
fn commit_comment_keeps_other_files_and_can_add_the_merge_line() {
    let conflicted = StatusEntry {
        path: "src/merge.rs".into(),
        staged: Some(StatusKind::Conflicted),
        unstaged: Some(StatusKind::Conflicted),
        renamed_from: None,
    };
    let added = draft_row("src/new.rs", StatusKind::Added);
    let modified = draft_row("README.md", StatusKind::Modified);
    assert!(commit_draft(&[conflicted]).is_empty());
    let draft = commit_draft(&[
        StatusEntry {
            path: "src/merge.rs".into(),
            staged: Some(StatusKind::Conflicted),
            unstaged: Some(StatusKind::Conflicted),
            renamed_from: None,
        },
        added,
        modified,
    ]);
    assert!(draft.comment.contains("add src/new.rs"));
    assert!(draft.comment.contains("update README.md"));
    assert!(!draft.comment.contains("merge.rs"));
    let with_merge = append_merge_commit_detail(draft, "aaaaaaa", "bbbbbbb");
    assert!(with_merge.comment.contains("add src/new.rs"));
    assert!(with_merge
        .comment
        .contains("merge commit aaaaaaa & bbbbbbb"));
    assert!(staged_includes_merge_path(
        &[draft_row("./src/merge.rs", StatusKind::Modified)],
        &["src/merge.rs"]
    ));
}

#[test]
fn staged_note_survives_without_the_merge_line() {
    let other = draft_row("src/other.rs", StatusKind::Modified);
    let plain = commit_draft(&[other]);
    assert!(!plain.is_empty());
    assert!(!plain.comment.contains("merge commit"));
    let with_merge = append_merge_commit_detail(plain.clone(), "aaaaaaa", "bbbbbbb");
    assert_eq!(with_merge.subject, plain.subject);
    assert!(with_merge
        .comment
        .contains("merge commit aaaaaaa & bbbbbbb"));
}

#[test]
fn merge_note_follows_the_staged_merge_path() {
    let merge = StatusEntry {
        path: "src/merge.rs".into(),
        staged: Some(StatusKind::Modified),
        unstaged: None,
        renamed_from: None,
    };
    let other = StatusEntry {
        path: "src/other.rs".into(),
        staged: Some(StatusKind::Added),
        unstaged: None,
        renamed_from: None,
    };
    let stashed = StatusEntry {
        path: "src/merge.rs".into(),
        staged: None,
        unstaged: None,
        renamed_from: None,
    };
    assert!(staged_includes_merge_path(
        &[merge, other.clone()],
        &["src/merge.rs"]
    ));
    assert!(!staged_includes_merge_path(&[other.clone()], &[]));
    assert!(!staged_includes_merge_path(&[other], &["src/merge.rs"]));
    assert!(!staged_includes_merge_path(&[stashed], &["src/merge.rs"]));
    let conflicted = StatusEntry {
        path: "src/merge.rs".into(),
        staged: Some(StatusKind::Conflicted),
        unstaged: Some(StatusKind::Conflicted),
        renamed_from: None,
    };
    assert!(!staged_includes_merge_path(
        &[conflicted],
        &["src/merge.rs"]
    ));
}

#[test]
fn merge_commit_detail_names_both_ids_once() {
    assert_eq!(
        merge_commit_detail("aaaaaaa", "bbbbbbb"),
        "merge commit aaaaaaa & bbbbbbb"
    );
    let draft = append_merge_commit_detail(
        CommitDraft {
            subject: "docs: add README".into(),
            comment: "add README".into(),
        },
        "aaaaaaa",
        "bbbbbbb",
    );
    assert_eq!(draft.subject, "docs: add README");
    assert_eq!(draft.comment, "add README\nmerge commit aaaaaaa & bbbbbbb");
    let again = append_merge_commit_detail(draft, "aaaaaaa", "bbbbbbb");
    assert_eq!(again.comment, "add README\nmerge commit aaaaaaa & bbbbbbb");
}

#[test]
fn merge_parent_ids_are_head_and_merge_head() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(two_file_merge_conflict(tmp.path()));
    let ids = merge_parent_ids(tmp.path())
        .expect("parents")
        .expect("pair");
    assert_eq!(ids.0.len(), 7);
    assert_eq!(ids.1.len(), 7);
    assert_ne!(ids.0, ids.1);
    assert!(merge_in_progress(tmp.path()).expect("merge"));
    let (local_time, pull_time) = merge_commit_times(tmp.path())
        .expect("times")
        .expect("pair");
    assert!(local_time > pull_time);
    assert_eq!(
        both_choice_for_dates(MergeOrder::Newest, local_time, pull_time),
        ConflictRegionChoice::Both
    );
    assert_eq!(
        both_choice_for_dates(MergeOrder::Oldest, local_time, pull_time),
        ConflictRegionChoice::BothPullFirst
    );
}

#[test]
fn commit_draft_conflict_and_empty_have_no_draft() {
    assert!(commit_draft(&[]).is_empty());
    assert!(commit_draft(&[StatusEntry {
        path: "src/git/commit.rs".into(),
        staged: None,
        unstaged: Some(StatusKind::Modified),
        renamed_from: None,
    }])
    .is_empty());
    assert!(commit_draft(&[draft_row("src/git/commit.rs", StatusKind::Conflicted)]).is_empty());
    let only_added = commit_draft(&[
        StatusEntry {
            path: "src/git/skip.rs".into(),
            staged: None,
            unstaged: Some(StatusKind::Modified),
            renamed_from: None,
        },
        draft_row("src/git/README.md", StatusKind::Added),
    ]);
    assert_eq!(only_added.subject, "docs(git): add README.md");
}

#[test]
fn empty_message_and_nothing_staged_refuse() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    let err = commit_index(tmp.path(), "   \n").expect_err("empty");
    assert!(err.message().contains("empty"));
    let err = commit_index(tmp.path(), "no changes").expect_err("clean");
    assert!(err.message().contains("nothing to commit"));
}

#[test]
fn detached_head_refuses_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let tip = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.set_head_detached(tip.id()).expect("detach");
    drop(tip);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let err = commit_index(tmp.path(), "nope").expect_err("detached");
    assert!(err.message().contains("detached"));
}

#[test]
fn missing_signature_refuses_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let repo = open_repository(tmp.path()).expect("open");
    if repo.signature().is_ok() {
        return;
    }
    drop(repo);
    assert!(commit_index(tmp.path(), "nope").is_err());
}

#[test]
fn conflicted_index_refuses_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let err = commit_index(tmp.path(), "merge").expect_err("conflicts");
    assert!(err.message().contains("conflict"));
}

#[test]
fn default_sidebar_mode_is_changes_not_history() {
    assert_eq!(default_sidebar_mode(false, false), SidebarMode::Changes);
    assert_ne!(default_sidebar_mode(false, false), SidebarMode::History);
    assert_ne!(default_sidebar_mode(false, false), SidebarMode::GitHub);
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.default_sidebar_mode(), SidebarMode::Changes);
}

#[test]
fn default_sidebar_mode_dirty_or_conflicts_is_changes() {
    assert_eq!(default_sidebar_mode(false, true), SidebarMode::Changes);
    assert_eq!(default_sidebar_mode(true, false), SidebarMode::Changes);
    assert_eq!(default_sidebar_mode(true, true), SidebarMode::Changes);
    assert_ne!(default_sidebar_mode(false, true), SidebarMode::GitHub);
    assert_ne!(default_sidebar_mode(true, false), SidebarMode::GitHub);
    assert_ne!(default_sidebar_mode(true, true), SidebarMode::GitHub);
    assert_ne!(default_sidebar_mode(false, true), SidebarMode::History);
}

fn status_with(branch: Option<&str>, dirty: bool, detached: bool, unborn: bool) -> WorktreeStatus {
    WorktreeStatus {
        entries: if dirty {
            vec![StatusEntry {
                path: "note.txt".into(),
                staged: None,
                unstaged: Some(StatusKind::Modified),
                renamed_from: None,
            }]
        } else {
            Vec::new()
        },
        branch: branch.map(str::to_owned),
        detached,
        unborn,
        disk_stamps: Vec::new(),
    }
}

#[test]
fn changes_auto_branch_selects_dirty_head() {
    let status = status_with(Some("topic"), true, false, false);
    assert_eq!(changes_auto_branch(&status), Some("topic"));
    assert_eq!(
        changes_auto_branch(&status_with(Some("topic"), false, false, false)),
        None
    );
    assert_eq!(
        changes_auto_branch(&status_with(None, true, true, false)),
        None
    );
    assert_eq!(
        changes_auto_branch(&status_with(None, true, false, true)),
        None
    );
}

#[test]
fn open_branch_name_prefers_dirty_head_over_primary() {
    let branches = [
        BranchInfo {
            name: "main".into(),
            is_head: false,
        },
        BranchInfo {
            name: "topic".into(),
            is_head: true,
        },
    ];
    let dirty = status_with(Some("topic"), true, false, false);
    assert_eq!(open_branch_name(Some(&dirty), &branches), Some("topic"));
    let clean = status_with(Some("topic"), false, false, false);
    assert_eq!(open_branch_name(Some(&clean), &branches), Some("main"));
    assert_eq!(open_branch_name(None, &branches), Some("main"));
}

#[test]
fn worktree_sides_unstaged_modified() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
        .expect("sides");
    assert_eq!(sides.path, "note.txt");
    assert_eq!(sides.old_text.as_deref(), Some("three\n"));
    assert_eq!(sides.new_text.as_deref(), Some("changed\n"));
    assert!(!sides.binary);
    let aligned = align_sides(sides.old_text.as_deref(), sides.new_text.as_deref());
    assert!(aligned
        .left_marks
        .iter()
        .any(|mark| mark.kind == AlignKind::Removed));
    assert!(aligned
        .right_marks
        .iter()
        .any(|mark| mark.kind == AlignKind::Added));
    let status = load_status(tmp.path()).expect("status");
    assert_eq!(status.default_sidebar_mode(), SidebarMode::Changes);
}

#[test]
fn worktree_sides_untracked() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    let sides = load_worktree_sides(tmp.path(), Path::new("extra.txt"), StatusSide::Unstaged)
        .expect("sides");
    assert_eq!(sides.old_text, None);
    assert_eq!(sides.new_text.as_deref(), Some("new\n"));
    assert!(!sides.binary);
}

#[test]
fn worktree_sides_deleted() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
    let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
        .expect("sides");
    assert_eq!(sides.old_text.as_deref(), Some("three\n"));
    assert_eq!(sides.new_text, None);
    assert!(!sides.binary);
}

#[test]
fn worktree_sides_staged_only() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "staged\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let sides =
        load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Staged).expect("staged");
    assert_eq!(sides.old_text.as_deref(), Some("three\n"));
    assert_eq!(sides.new_text.as_deref(), Some("staged\n"));
    assert!(!sides.binary);
    let unstaged = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
        .expect("unstaged");
    assert_eq!(unstaged.old_text.as_deref(), Some("staged\n"));
    assert_eq!(unstaged.new_text.as_deref(), Some("staged\n"));
}

#[test]
fn worktree_sides_conflicted_errors() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    drop(index);
    drop(repo);
    let err = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
        .expect_err("conflicted");
    assert!(err.message().contains("conflicted"));
    let err = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Staged)
        .expect_err("conflicted staged");
    assert!(err.message().contains("conflicted"));
}

#[test]
fn worktree_sides_nul_is_binary() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), NUL_BIN_BYTES).expect("nul");
    let sides = load_worktree_sides(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged)
        .expect("sides");
    assert!(sides.binary);
    assert_eq!(sides.new_text, None);
}

fn commit_paths(
    repo: &git2::Repository,
    files: &[(&str, &str)],
    subject: &str,
    parent: Option<git2::Oid>,
    update_ref: Option<&str>,
    time: i64,
) -> git2::Oid {
    let workdir = repo.workdir().expect("workdir");
    let mut index = repo.index().expect("index");
    for (path, content) in files {
        let abs = workdir.join(path);
        if let Some(dir) = abs.parent() {
            std::fs::create_dir_all(dir).expect("parent dir");
        }
        std::fs::write(&abs, content).expect("write");
        index.add_path(Path::new(path)).expect("stage");
    }
    index.write().expect("write index");
    let tree_id = index.write_tree().expect("tree");
    let tree = repo.find_tree(tree_id).expect("find tree");
    let sig = git2::Signature::new("M1 Tester", "m1@example.test", &git2::Time::new(time, 0))
        .expect("sig");
    let parent_commit = parent.map(|oid| repo.find_commit(oid).expect("parent"));
    let parents: Vec<&git2::Commit<'_>> = parent_commit.iter().collect();
    repo.commit(update_ref, &sig, &sig, subject, &tree, &parents)
        .expect("commit")
}

fn two_file_merge_conflict(dir: &Path) -> git2::Repository {
    let repo = init_repo(dir);
    set_identity(&repo);
    let base = commit_paths(
        &repo,
        &[("alpha.txt", "base-a\n"), ("beta.txt", "base-b\n")],
        "base",
        None,
        Some("HEAD"),
        1_700_000_300,
    );
    let base_commit = repo.find_commit(base).expect("base commit");
    repo.branch("topic", &base_commit, false).expect("topic");
    drop(base_commit);
    let theirs = commit_paths(
        &repo,
        &[("alpha.txt", "theirs-a\n"), ("beta.txt", "theirs-b\n")],
        "theirs",
        Some(base),
        Some("refs/heads/topic"),
        1_700_000_360,
    );
    commit_paths(
        &repo,
        &[("alpha.txt", "ours-a\n"), ("beta.txt", "ours-b\n")],
        "ours",
        Some(base),
        Some("HEAD"),
        1_700_000_420,
    );
    let annotated = repo.find_annotated_commit(theirs).expect("annotated");
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout
        .allow_conflicts(true)
        .conflict_style_merge(true)
        .disable_filters(true);
    repo.merge(&[&annotated], None, Some(&mut checkout))
        .expect("merge");
    drop(annotated);
    assert!(repo.index().expect("index").has_conflicts());
    repo
}

#[test]
fn two_file_merge_resolve_and_merge_commit() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(two_file_merge_conflict(tmp.path()));
    assert!(merge_in_progress(tmp.path()).expect("merge state"));
    let files = load_conflicts(tmp.path()).expect("conflicts");
    let paths: Vec<&str> = files.iter().map(|file| file.path.as_str()).collect();
    assert_eq!(paths, ["alpha.txt", "beta.txt"]);
    assert!(files.iter().all(|file| !file.binary));

    let alpha = load_conflict_sides(tmp.path(), Path::new("alpha.txt")).expect("alpha");
    assert_eq!(alpha.ours.as_deref(), Some("ours-a\n"));
    assert_eq!(alpha.theirs.as_deref(), Some("theirs-a\n"));
    assert!(!alpha.binary);

    write_resolution(tmp.path(), Path::new("alpha.txt"), b"resolved-a\n").expect("alpha");
    write_resolution(tmp.path(), Path::new("beta.txt"), b"resolved-b\n").expect("beta");
    let repo = open_repository(tmp.path()).expect("reopen");
    assert!(!repo.index().expect("index").has_conflicts());
    drop(repo);

    let oid = commit_index(tmp.path(), "Merge topic").expect("merge commit");
    let repo = open_repository(tmp.path()).expect("reopen");
    let commit = repo
        .find_commit(git2::Oid::from_str(&oid).expect("oid"))
        .expect("commit");
    assert_eq!(commit.parent_count(), 2);
    assert_eq!(commit.summary(), Some("Merge topic"));
    assert!(!merge_in_progress(tmp.path()).expect("cleaned"));
    assert_eq!(blob_at_head(&repo, "alpha.txt"), b"resolved-a\n");
    assert_eq!(blob_at_head(&repo, "beta.txt"), b"resolved-b\n");
    assert!(load_conflicts(tmp.path()).expect("none").is_empty());
}

fn index_blob(repo: &git2::Repository, path: &str) -> Vec<u8> {
    let index = repo.index().expect("index");
    let entry = index.get_path(Path::new(path), 0).expect("stage 0");
    repo.find_blob(entry.id).expect("blob").content().to_vec()
}

#[test]
fn two_marker_blocks_combine_one_at_a_time() {
    let text = "\
keep
<<<<<<< HEAD
local-a
=======
pull-a
>>>>>>> topic
mid
<<<<<<< HEAD
local-b
=======
pull-b
>>>>>>> topic
tail
";
    let regions = conflict_regions(text);
    assert_eq!(regions.len(), 2);
    assert_eq!(regions[0].local, "local-a\n");
    assert_eq!(regions[0].pull, "pull-a\n");
    assert_eq!(regions[1].local, "local-b\n");
    assert_eq!(regions[1].pull, "pull-b\n");
    assert_eq!(conflict_region_label(0, 2), "Conflict 1 of 2");
    assert_eq!(conflict_region_label(0, 0), "Whole file");
    let once = apply_conflict_region(text, 0, ConflictRegionChoice::Local).expect("first");
    assert!(once.contains("local-a\n"));
    assert!(!once.contains("pull-a\n"));
    assert_eq!(conflict_regions(&once).len(), 1);
    assert!(conflict_markers_remain(&once));
    let both = apply_conflict_region(text, 0, ConflictRegionChoice::Both).expect("both");
    assert!(both.contains("local-a\npull-a\n"));
    assert!(both.contains("<<<<<<< HEAD\nlocal-b\n"));
    let done = apply_conflict_region(&once, 0, ConflictRegionChoice::Pull).expect("second");
    assert!(!conflict_markers_remain(&done));
    assert!(done.contains("local-a\n"));
    assert!(done.contains("pull-b\n"));
    assert!(done.starts_with("keep\n"));
    assert!(done.ends_with("tail\n"));
    let diff3 = "\
<<<<<<< HEAD
L
||||||| base
B
=======
P
>>>>>>> topic
";
    let parsed = conflict_regions(diff3);
    assert_eq!(parsed.len(), 1);
    assert_eq!(parsed[0].local, "L\n");
    assert_eq!(parsed[0].pull, "P\n");
    assert_eq!(
        combine_conflict_sides("L\n", "P\n", ConflictRegionChoice::Both),
        "L\nP\n"
    );
    assert_eq!(
        combine_conflict_sides("L\n", "P\n", ConflictRegionChoice::BothPullFirst),
        "P\nL\n"
    );
    assert!(choice_is_both(ConflictRegionChoice::Both));
    assert!(choice_is_both(ConflictRegionChoice::BothPullFirst));
    assert!(!choice_is_both(ConflictRegionChoice::Local));
    assert!(!both_writes_pull_first(MergeOrder::Newest, 20, 10));
    assert!(both_writes_pull_first(MergeOrder::Oldest, 20, 10));
    assert!(both_writes_pull_first(MergeOrder::Newest, 10, 20));
    assert!(!both_writes_pull_first(MergeOrder::Oldest, 10, 20));
    assert!(!both_writes_pull_first(MergeOrder::Newest, 10, 10));
    assert!(!both_writes_pull_first(MergeOrder::Oldest, 10, 10));
    assert!(both_order_selected(
        ConflictRegionChoice::Both,
        MergeOrder::Newest,
        10,
        10
    ));
    assert!(!both_order_selected(
        ConflictRegionChoice::Both,
        MergeOrder::Oldest,
        10,
        10
    ));
    assert_eq!(
        both_highlighted_date(ConflictRegionChoice::BothPullFirst, 10, 20),
        Some(CommitDateSide::Pull)
    );
    assert_eq!(
        both_highlighted_date(ConflictRegionChoice::Both, 10, 20),
        Some(CommitDateSide::Local)
    );
    assert_eq!(
        both_highlighted_date(ConflictRegionChoice::Both, 20, 10),
        Some(CommitDateSide::Local)
    );
    assert_eq!(
        both_highlighted_date(ConflictRegionChoice::BothPullFirst, 20, 10),
        Some(CommitDateSide::Pull)
    );
    assert_eq!(
        both_highlighted_date(ConflictRegionChoice::Local, 10, 20),
        None
    );
    assert!(both_line_number_marked(
        ConflictRegionChoice::BothPullFirst,
        false,
        10,
        20
    ));
    assert!(!both_line_number_marked(
        ConflictRegionChoice::BothPullFirst,
        true,
        10,
        20
    ));
    assert!(both_line_number_marked(
        ConflictRegionChoice::Both,
        true,
        20,
        10
    ));
    assert!(!both_line_number_marked(
        ConflictRegionChoice::Local,
        true,
        20,
        10
    ));
    let hunk = ConflictHunk {
        local_start: 0,
        local_end: 1,
        pull_start: 0,
        pull_end: 1,
        anchor_start: 0,
        anchor_end: 0,
        local_text: "L\n".into(),
        pull_text: "P\n".into(),
        local_both: "L\n".into(),
        pull_both: "P\n".into(),
        local_omit: Vec::new(),
        pull_omit: Vec::new(),
    };
    let local_first = render_kept_hunks(None, &[hunk.clone()], &[Some(ConflictRegionChoice::Both)]);
    assert!(
        local_first.text.starts_with("L\nP\n"),
        "{}",
        local_first.text
    );
    let pull_first = render_kept_hunks(None, &[hunk], &[Some(ConflictRegionChoice::BothPullFirst)]);
    assert!(pull_first.text.starts_with("P\nL\n"), "{}", pull_first.text);
    let rendered = render_conflict_choices(text, &[Some(ConflictRegionChoice::Local), None]);
    assert!(rendered.text.contains("local-a\n"));
    assert!(rendered.text.contains("<<<<<<< HEAD\nlocal-b\n"));
    assert_eq!(rendered.starts.len(), 2);
    assert!(rendered.text[rendered.starts[1]..].starts_with("<<<<<<<"));
    assert_eq!(rendered.added.len(), 1);
    assert_eq!(
        &rendered.text[rendered.added[0].0..rendered.added[0].1],
        "local-a\n"
    );
}

#[test]
fn use_both_rebuilds_every_change_from_the_base() {
    let ancestor = Some("keep\nname = base\nmid\ncolor = blue\ntail\n");
    let local = "keep\nname = alice\nmid\ncolor = blue\ntail\n";
    let pull = "keep\nname = bob\nmid\ncolor = red\ntail\n";
    let source = "\
keep
<<<<<<< HEAD
name = alice
=======
name = bob
>>>>>>> topic
mid
color = red
tail
";
    let marker = render_conflict_choices(source, &[Some(ConflictRegionChoice::Both)]);
    assert!(marker.text.contains("name = alice\nname = bob\n"));
    assert!(marker.text.contains("color = red\n"));
    assert!(
        !marker.text.contains("color = blue\n"),
        "marker path keeps the line outside the block: {}",
        marker.text
    );
    let both = render_use_both(ancestor, local, pull, ConflictRegionChoice::Both);
    let hunks = conflict_keep_hunks(ancestor, Some(local), Some(pull));
    let kept = render_kept_hunks(
        ancestor,
        &hunks,
        &vec![Some(ConflictRegionChoice::Both); hunks.len()],
    );
    assert_eq!(both, kept);
    assert!(!conflict_markers_remain(&both.text));
    assert!(both.text.contains("color = blue\n"), "{}", both.text);
    assert!(both.text.contains("color = red\n"), "{}", both.text);
    assert!(both.text.contains("name = alice\n"), "{}", both.text);
    assert!(both.text.contains("name = bob\n"), "{}", both.text);
    let alice = both.text.find("name = alice").expect("alice");
    let bob = both.text.find("name = bob").expect("bob");
    assert!(alice < bob, "{}", both.text);
    let pull_first = render_use_both(ancestor, local, pull, ConflictRegionChoice::BothPullFirst);
    let bob_first = pull_first.text.find("name = bob").expect("bob");
    let alice_second = pull_first.text.find("name = alice").expect("alice");
    assert!(bob_first < alice_second, "{}", pull_first.text);
    let red = pull_first.text.find("color = red").expect("red");
    let blue = pull_first.text.find("color = blue").expect("blue");
    assert!(red < blue, "{}", pull_first.text);
    let local_only = render_conflict_choices(source, &[Some(ConflictRegionChoice::Local)]);
    assert!(local_only.text.contains("name = alice\n"));
    assert!(!local_only.text.contains("name = bob\n"));
    assert!(local_only.text.contains("color = red\n"));
    assert!(!local_only.text.contains("color = blue\n"));
    assert_eq!(
        uniform_both_choice(&[Some(ConflictRegionChoice::Both), None]),
        Some(ConflictRegionChoice::Both)
    );
    assert_eq!(
        uniform_both_choice(&[
            Some(ConflictRegionChoice::Both),
            Some(ConflictRegionChoice::Local),
        ]),
        None
    );
    assert_eq!(
        uniform_both_choice(&[
            Some(ConflictRegionChoice::Both),
            Some(ConflictRegionChoice::BothPullFirst),
        ]),
        None
    );
    assert_eq!(uniform_both_choice(&[None, None]), None);
    assert_eq!(
        combine_conflict_sides("name = alice\n", "name = bob\n", ConflictRegionChoice::Both),
        "name = alice\nname = bob\n"
    );
}

#[test]
fn use_both_leaves_out_a_line_only_one_side_removed() {
    let ancestor =
        Some("intro\nDing dong ding dong\nBlob blog blob\nMore to add this year\nkeep\n");
    let local = "intro\nkeep\n";
    let pull = "intro\nDing dong ding dong\nBlob blog blob\nMore to add this year\nkeep\n";
    let both = render_use_both(ancestor, local, pull, ConflictRegionChoice::Both);
    assert_eq!(both.text, "intro\nkeep\n", "{}", both.text);
    assert!(!both.text.contains("Ding dong ding dong"));
    assert!(!both.text.contains("Blob blog blob"));
    assert!(!both.text.contains("More to add this year"));
    let changed = "intro\nDing dong ding dong\nBlob blog changed\nMore to add this year\nkeep\n";
    let edited = render_use_both(ancestor, local, changed, ConflictRegionChoice::Both);
    assert!(
        edited.text.contains("Blob blog changed\n"),
        "the other side changed that line: {}",
        edited.text
    );
    assert!(
        !edited.text.contains("Ding dong ding dong"),
        "{}",
        edited.text
    );
    assert!(!edited.text.contains("Blob blog blob"), "{}", edited.text);
    assert!(
        !edited.text.contains("More to add this year"),
        "{}",
        edited.text
    );
    let hunks = conflict_keep_hunks(ancestor, Some(local), Some(pull));
    let from_hunks = render_kept_hunks(
        ancestor,
        &hunks,
        &vec![Some(ConflictRegionChoice::Both); hunks.len()],
    );
    assert_eq!(from_hunks.text, both.text);
    let pull_choice = render_kept_hunks(
        ancestor,
        &hunks,
        &vec![Some(ConflictRegionChoice::Pull); hunks.len()],
    );
    assert!(pull_choice.text.contains("Ding dong ding dong\n"));
    assert!(pull_choice.text.contains("Blob blog blob\n"));
    assert!(pull_choice.text.contains("More to add this year\n"));
    let replaced = render_use_both(
        Some("intro\nOld sentence here\nkeep\n"),
        "intro\nOld sentence here\nkeep\n",
        "intro\nA wholly new sentence\nkeep\n",
        ConflictRegionChoice::Both,
    );
    assert!(
        replaced.text.contains("A wholly new sentence\n"),
        "{}",
        replaced.text
    );
    assert!(
        !replaced.text.contains("Old sentence here"),
        "the removed line stays out: {}",
        replaced.text
    );
}

#[test]
fn conflict_pick_stages_the_chosen_copy() {
    let local = tempfile::tempdir().expect("temp dir");
    drop(two_file_merge_conflict(local.path()));
    let worktree = std::fs::read(local.path().join("beta.txt")).expect("beta");
    write_conflict_pick(local.path(), Path::new("alpha.txt"), ConflictPick::Local).expect("local");
    write_conflict_pick(local.path(), Path::new("beta.txt"), ConflictPick::Worktree)
        .expect("worktree");
    let repo = open_repository(local.path()).expect("reopen");
    assert!(!repo.index().expect("index").has_conflicts());
    assert_eq!(index_blob(&repo, "alpha.txt"), b"ours-a\n");
    assert_eq!(index_blob(&repo, "beta.txt"), worktree.as_slice());

    let pull = tempfile::tempdir().expect("temp dir");
    drop(two_file_merge_conflict(pull.path()));
    write_conflict_pick(pull.path(), Path::new("alpha.txt"), ConflictPick::Pull).expect("pull");
    let repo = open_repository(pull.path()).expect("reopen");
    assert_eq!(index_blob(&repo, "alpha.txt"), b"theirs-a\n");
    assert!(repo.index().expect("index").has_conflicts());
}

fn file_url(dir: &Path) -> String {
    let abs = dir.canonicalize().expect("canonicalize");
    format!("file://{}", abs.display())
}

#[test]
fn git_watch_relative_lists_git_metadata() {
    assert_eq!(
        GIT_WATCH_RELATIVE,
        ["HEAD", "index", "packed-refs", "MERGE_HEAD", "refs"]
    );
}

#[test]
fn remove_named_remotes_drops_that_remote_and_its_upstream() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    repo.remote("origin", "https://github.com/acme/app.git")
        .expect("origin");
    repo.remote("upstream", "https://github.com/other/lib.git")
        .expect("upstream");
    {
        let mut cfg = repo.config().expect("config");
        cfg.set_str("branch.main.remote", "origin").expect("remote");
        cfg.set_str("branch.main.merge", "refs/heads/main")
            .expect("merge");
    }
    let head = repo.head().expect("head").target();
    drop(repo);
    let removed = remove_named_remotes(tmp.path(), &["origin", "missing"]).expect("remove");
    assert_eq!(removed, vec!["origin".to_string()]);
    let remotes = list_remotes(tmp.path()).expect("list");
    assert_eq!(remotes.len(), 1);
    assert_eq!(remotes[0].name, "upstream");
    let repo = open_repository(tmp.path()).expect("reopen");
    let cfg = repo.config().expect("config");
    assert!(cfg.get_string("branch.main.remote").is_err());
    assert!(cfg.get_string("branch.main.merge").is_err());
    assert_eq!(repo.head().expect("head").target(), head);
    assert!(remove_named_remotes(tmp.path(), &["origin"])
        .expect("again")
        .is_empty());
}

#[test]
fn list_remotes_is_local_config_only() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    assert!(list_remotes(tmp.path()).expect("none").is_empty());
    repo.remote("origin", "file:///tmp/git-manager-no-connect")
        .expect("remote");
    repo.remote("other", "file:///tmp/git-manager-other")
        .expect("other");
    drop(repo);
    let remotes = list_remotes(tmp.path()).expect("list");
    assert_eq!(remotes.len(), 2);
    assert_eq!(default_remote_name(&remotes), Some("origin"));
}

#[test]
fn file_url_fetch_updates_tracking_ref() {
    let src = tempfile::tempdir().expect("src");
    let dst = tempfile::tempdir().expect("dst");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dst_repo = init_repo(dst.path());
    dst_repo
        .remote("origin", &file_url(src.path()))
        .expect("remote");
    drop(dst_repo);
    fetch_remote(dst.path(), "origin", None).expect("fetch");
    let repo = open_repository(dst.path()).expect("reopen");
    let oid = repo
        .refname_to_id("refs/remotes/origin/main")
        .expect("origin/main");
    let src_oid = open_repository(src.path())
        .expect("src")
        .refname_to_id("refs/heads/main")
        .expect("src main");
    assert_eq!(oid, src_oid);
}

fn plant_history_hole(path: &std::path::Path) {
    let repo = open_repository(path).expect("hole repo");
    let head = repo.head().unwrap().peel_to_commit().expect("hole head");
    let missing = git2::Oid::from_str("4621ebe64ef051547d98be714fb965be321faa42").expect("oid");
    let body = format!(
        "tree {}\nparent {missing}\nauthor A <a@example.test> 1000000000 +0000\ncommitter A <a@example.test> 1000000000 +0000\n\nhole\n",
        head.tree_id()
    );
    let oid = repo
        .odb()
        .expect("odb")
        .write(git2::ObjectType::Commit, body.as_bytes())
        .expect("hole commit");
    repo.reference("refs/git-manager/hole", oid, true, "hole")
        .expect("hole ref");
}

fn revwalk_len(repo: &git2::Repository) -> usize {
    let Ok(head) = repo.head().and_then(|head| head.peel_to_commit()) else {
        return 0;
    };
    let mut walk = match repo.revwalk() {
        Ok(walk) => walk,
        Err(_) => return 0,
    };
    if walk.push(head.id()).is_err() {
        return 0;
    }
    walk.set_sorting(git2::Sort::TIME).ok();
    walk.filter_map(Result::ok).count()
}

fn first_parent_len(repo: &git2::Repository) -> usize {
    let Ok(mut commit) = repo.head().and_then(|head| head.peel_to_commit()) else {
        return 0;
    };
    let mut count = 1usize;
    while let Ok(parent) = commit.parent(0) {
        commit = parent;
        count += 1;
    }
    count
}

fn history_source() -> (tempfile::TempDir, git2::Oid) {
    let src = tempfile::tempdir().expect("src");
    let repo = init_repo(&src.path().join("src"));
    let oldest = write_commit(
        &repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    let middle = write_commit(
        &repo,
        &FixtureSpec {
            subject: "middle",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_100,
            content: "two\n",
        },
        Some(oldest),
    );
    let tip = write_commit(
        &repo,
        &FixtureSpec {
            subject: "tip",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_200,
            content: "three\n",
        },
        Some(middle),
    );
    let oldest_commit = repo.find_commit(oldest).expect("oldest");
    repo.branch("side", &oldest_commit, false).expect("side");
    let tip_commit = repo.find_commit(tip).expect("tip");
    repo.tag_lightweight("tip-tag", tip_commit.as_object(), false)
        .expect("tag");
    drop(tip_commit);
    drop(oldest_commit);
    drop(repo);
    (src, tip)
}

#[test]
fn linked_fetch_depth_counts_the_tip_plus_parents() {
    assert_eq!(linked_fetch_depth(0).expect("zero"), 1);
    assert_eq!(linked_fetch_depth(20).expect("twenty"), 21);
    assert!(linked_fetch_depth(u64::MAX).is_err());
}

#[test]
fn shallow_clone_url_is_http_and_git_not_file() {
    assert!(shallow_clone_url("https://github.com/o/r.git"));
    assert!(shallow_clone_url("http://github.com/o/r"));
    assert!(shallow_clone_url("git://127.0.0.1:9/src"));
    assert!(!shallow_clone_url("file:///tmp/src"));
    assert!(!shallow_clone_url("ssh://git@github.com/o/r.git"));
}

struct GitDaemon {
    child: std::process::Child,
}

impl Drop for GitDaemon {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn serve_git(root: &Path) -> (u16, GitDaemon) {
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("port");
    let port = listener.local_addr().expect("addr").port();
    drop(listener);
    let mut child = std::process::Command::new("git")
        .args([
            "daemon",
            "--reuseaddr",
            &format!("--base-path={}", root.display()),
            "--export-all",
            "--listen=127.0.0.1",
            &format!("--port={port}"),
            &root.display().to_string(),
        ])
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null())
        .spawn()
        .expect("git daemon");
    for _ in 0..50 {
        if std::net::TcpStream::connect(("127.0.0.1", port)).is_ok() {
            return (port, GitDaemon { child });
        }
        if child.try_wait().ok().flatten().is_some() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
    }
    panic!("git daemon did not listen on {port}");
}

#[test]
fn limited_public_clone_keeps_the_requested_parents_only() {
    let (src, tip) = history_source();
    let (port, _daemon) = serve_git(src.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent = tempfile::tempdir().expect("parent");
    let shallow = parent.path().join("shallow");
    clone_public_limited(&url, &shallow, 0, None, None).expect("depth 0");
    let repo = open_repository(&shallow).expect("shallow repo");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(first_parent_len(&repo), 1, "depth 0 has no parent object");
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    drop(repo);
    let record = crate::worktree::clone_record::CloneRecord {
        source: crate::github::GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: None,
        stars: None,
    };
    crate::worktree::clone_record::record_limited_clone(&shallow, &record, 0).expect("record");
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("state");
    assert_eq!(state.depth, Some(0));
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));
    assert_eq!(state.snapshot_subject.as_deref(), Some("tip"));
    assert_eq!(
        state.snapshot_at.as_deref(),
        Some("2001-09-09T01:50:00+00:00")
    );

    let five = parent.path().join("five");
    clone_public_at_depth(&url, &five, Some(5), None, None).expect("depth 5");
    let repo = open_repository(&five).expect("depth 5 repo");
    assert_eq!(
        first_parent_len(&repo),
        3,
        "depth 5 keeps the commits that exist and no other branch"
    );
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    drop(repo);
    crate::worktree::clone_record::record_limited_clone(&five, &record, 5).expect("depth 5 record");
    let state = crate::worktree::clone_record::read_clone_state(&five).expect("depth 5 state");
    assert_eq!(state.depth, Some(5));
    assert!(!state.pinned);

    let one = parent.path().join("one-parent");
    clone_public_limited(&url, &one, 1, None, None).expect("depth 1");
    let repo = open_repository(&one).expect("depth 1 repo");
    assert_eq!(
        first_parent_len(&repo),
        2,
        "stored depth 1 keeps one parent"
    );
    assert!(repo.find_commit(tip).unwrap().parent(0).is_ok());
    assert!(repo
        .find_commit(tip)
        .unwrap()
        .parent(0)
        .unwrap()
        .parent(0)
        .is_err());

    let chosen_full = parent.path().join("chosen-full");
    clone_public_at_depth(&url, &chosen_full, None, None, None).expect("all");
    let repo = open_repository(&chosen_full).expect("all repo");
    assert_eq!(first_parent_len(&repo), 3);
    assert!(repo.find_reference("refs/remotes/origin/side").is_ok());
    assert!(repo.find_reference("refs/tags/tip-tag").is_ok());
    drop(repo);
    crate::worktree::clone_record::record_clone(&chosen_full, &record).expect("full record");
    let state = crate::worktree::clone_record::read_clone_state(&chosen_full).expect("full state");
    assert_eq!(state.depth, None);
    assert!(!state.pinned);

    let full = parent.path().join("full");
    clone_repository(&url, &full).expect("full");
    let repo = open_repository(&full).expect("full repo");
    assert_eq!(first_parent_len(&repo), 3);
    assert!(repo.find_reference("refs/remotes/origin/side").is_ok());
    assert!(repo.find_reference("refs/tags/tip-tag").is_ok());
}

#[test]
fn snapshot_clone_checks_out_that_commit_and_pins_when_it_is_not_the_tip() {
    let (src, tip) = history_source();
    let source = open_repository(&src.path().join("src")).expect("source");
    let middle = source
        .find_commit(tip)
        .expect("tip")
        .parent_id(0)
        .expect("middle");
    let oldest = source
        .find_commit(middle)
        .expect("middle")
        .parent_id(0)
        .expect("oldest");
    {
        let mut config = source.config().expect("source config");
        config
            .set_bool("uploadpack.allowReachableSHA1InWant", true)
            .expect("reachable sha");
        config
            .set_bool("uploadpack.allowTipSHA1InWant", true)
            .expect("tip sha");
    }
    drop(source);
    let (port, _daemon) = serve_git(src.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent = tempfile::tempdir().expect("parent");
    let record = sample_record();

    let pinned_dir = parent.path().join("pinned");
    let landed = clone_public_snapshot(&url, &pinned_dir, &middle.to_string(), Some(0), None, None)
        .expect("pinned clone");
    assert!(landed.pinned, "a commit behind the tip is pinned");
    let repo = open_repository(&pinned_dir).expect("pinned repo");
    assert_eq!(repo.head().unwrap().target(), Some(middle));
    assert!(!repo.head_detached().unwrap());
    assert_eq!(
        first_parent_len(&repo),
        1,
        "depth 0 stores that commit only"
    );
    assert!(repo.find_commit(tip).is_err(), "the tip was not downloaded");
    assert!(
        repo.find_commit(oldest).is_err(),
        "the parent was not downloaded"
    );
    assert_eq!(
        std::fs::read_to_string(pinned_dir.join("note.txt")).expect("file"),
        "two\n"
    );
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    assert!(repo.path().join("shallow").is_file());
    let specs: Vec<String> = repo
        .find_remote("origin")
        .expect("origin")
        .fetch_refspecs()
        .expect("specs")
        .iter()
        .filter_map(|spec| spec.map(str::to_string))
        .collect();
    assert_eq!(
        specs,
        vec!["+refs/heads/main:refs/remotes/origin/main".to_string()]
    );
    drop(repo);
    crate::worktree::clone_record::record_pinned_clone(&pinned_dir, &record, Some(0))
        .expect("pinned record");
    let state = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("pinned state");
    assert!(state.pinned);
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(middle));
    assert_eq!(state.snapshot_subject.as_deref(), Some("middle"));
    assert_eq!(
        state.snapshot_at.as_deref(),
        Some("2001-09-09T01:48:20+00:00")
    );

    let tip_dir = parent.path().join("tip");
    let landed = clone_public_snapshot(&url, &tip_dir, &tip.to_string(), Some(0), None, None)
        .expect("tip clone");
    assert!(!landed.pinned, "the tip stays unpinned");
    let repo = open_repository(&tip_dir).expect("tip repo");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(first_parent_len(&repo), 1);
    drop(repo);
    crate::worktree::clone_record::record_limited_clone(&tip_dir, &record, 0).expect("tip record");
    let state = crate::worktree::clone_record::read_clone_state(&tip_dir).expect("tip state");
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));

    let full = parent.path().join("full");
    let landed = clone_public_snapshot(&url, &full, &middle.to_string(), None, None, None)
        .expect("full pin");
    assert!(landed.pinned);
    let repo = open_repository(&full).expect("full repo");
    assert_eq!(repo.head().unwrap().target(), Some(middle));
    assert_eq!(first_parent_len(&repo), 2, "full history keeps the parents");
    assert!(repo.find_commit(tip).is_ok());
    assert!(repo.find_reference("refs/remotes/origin/side").is_ok());
    assert!(repo.find_reference("refs/tags/tip-tag").is_ok());
    assert!(!repo.path().join("shallow").exists());
    assert_eq!(
        std::fs::read_to_string(full.join("note.txt")).expect("file"),
        "two\n"
    );
    drop(repo);
    crate::worktree::clone_record::record_pinned_clone(&full, &record, None).expect("full record");
    let state = crate::worktree::clone_record::read_clone_state(&full).expect("full state");
    assert!(state.pinned);
    assert_eq!(state.depth, None);
    assert_eq!(state.base, Some(middle));
    assert_eq!(state.snapshot_subject.as_deref(), Some("middle"));
}

#[test]
fn load_earlier_commits_adds_parents_and_keeps_the_snapshot() {
    let src = tempfile::tempdir().expect("src");
    let repo = init_repo(&src.path().join("src"));
    let mut parent = None;
    let mut oids = Vec::new();
    for index in 0..8 {
        let spec = FixtureSpec {
            subject: CHAIN_SUBJECTS[index],
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000 + (index as i64) * 60,
            content: CHAIN_FILES[index],
        };
        parent = Some(write_commit(&repo, &spec, parent));
        oids.push(parent.expect("oid"));
    }
    let oldest = repo.find_commit(oids[0]).expect("oldest");
    repo.branch("side", &oldest, false).expect("side");
    let tip_commit = repo.find_commit(*oids.last().expect("tip")).expect("tip");
    repo.tag_lightweight("tip-tag", tip_commit.as_object(), false)
        .expect("tag");
    drop(tip_commit);
    drop(oldest);
    {
        let mut config = repo.config().expect("source config");
        config
            .set_bool("uploadpack.allowReachableSHA1InWant", true)
            .expect("reachable sha");
        config
            .set_bool("uploadpack.allowTipSHA1InWant", true)
            .expect("tip sha");
    }
    drop(repo);
    let (port, _daemon) = serve_git(src.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent_dir = tempfile::tempdir().expect("parent");
    let record = sample_record();
    let tip = *oids.last().expect("tip");
    let pinned_at = oids[3];

    let shallow = parent_dir.path().join("shallow");
    clone_public_limited(&url, &shallow, 0, None, None).expect("depth 0");
    crate::worktree::clone_record::record_limited_clone(&shallow, &record, 0).expect("record");
    load_earlier_commits(&shallow, Some(5)).expect("raise to 5");
    let repo = open_repository(&shallow).expect("depth 5");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(
        first_parent_len(&repo),
        6,
        "depth 5 keeps the tip and five parents"
    );
    assert!(repo.is_shallow());
    assert!(
        repo.find_commit(oids[0]).is_err(),
        "the root stays outside depth 5"
    );
    assert_eq!(
        std::fs::read_to_string(shallow.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        tip
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("state");
    assert_eq!(state.depth, Some(5));
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));
    assert_eq!(state.snapshot_subject.as_deref(), Some(CHAIN_SUBJECTS[7]));

    load_earlier_commits(&shallow, None).expect("all");
    let repo = open_repository(&shallow).expect("all");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(
        first_parent_len(&repo),
        8,
        "All keeps the snapshot ancestry"
    );
    assert!(!repo.is_shallow());
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    assert_eq!(
        std::fs::read_to_string(shallow.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("all state");
    assert_eq!(state.depth, None);
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));

    let pinned_dir = parent_dir.path().join("pinned");
    let landed = clone_public_snapshot(
        &url,
        &pinned_dir,
        &pinned_at.to_string(),
        Some(0),
        None,
        None,
    )
    .expect("pin");
    assert!(landed.pinned);
    crate::worktree::clone_record::record_pinned_clone(&pinned_dir, &record, Some(0))
        .expect("pin record");
    let before = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("before");
    load_earlier_commits(&pinned_dir, Some(5)).expect("raise pin");
    let repo = open_repository(&pinned_dir).expect("pinned repo");
    assert_eq!(repo.head().unwrap().target(), Some(pinned_at));
    assert_eq!(first_parent_len(&repo), 4, "the pin's parents, not the tip");
    assert!(repo.find_commit(tip).is_err(), "the newer tip stays out");
    assert_eq!(
        std::fs::read_to_string(pinned_dir.join("note.txt")).expect("file"),
        CHAIN_FILES[3]
    );
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        pinned_at
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("pin state");
    assert!(state.pinned);
    assert_eq!(state.depth, Some(5));
    assert_eq!(state.base, Some(pinned_at));
    assert_eq!(state.snapshot_subject, before.snapshot_subject);
    assert_eq!(state.snapshot_at, before.snapshot_at);

    let err = load_earlier_commits(&shallow, Some(5)).expect_err("already full");
    assert_eq!(err.message(), "this clone already has its full history");

    let refused = parent_dir.path().join("file");
    clone_public_limited(&url, &refused, 0, None, None).expect("file clone");
    crate::worktree::clone_record::record_limited_clone(&refused, &record, 0).expect("file record");
    {
        let repo = open_repository(&refused).expect("file repo");
        repo.remote_set_url("origin", "file:///tmp/not-shallow")
            .expect("url");
    }
    let err = load_earlier_commits(&refused, Some(5)).expect_err("file url");
    assert_eq!(
        err.message(),
        "this remote cannot fetch at the stored depth"
    );
    let state = crate::worktree::clone_record::read_clone_state(&refused).expect("unchanged");
    assert_eq!(state.depth, Some(0));
    assert_eq!(
        std::fs::read_to_string(refused.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );
}

#[test]
fn apply_history_depth_fetches_a_raise_and_hides_a_lower_limit() {
    let src = tempfile::tempdir().expect("src");
    let repo = init_repo(&src.path().join("src"));
    let mut parent = None;
    let mut oids = Vec::new();
    for index in 0..8 {
        let spec = FixtureSpec {
            subject: CHAIN_SUBJECTS[index],
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000 + (index as i64) * 60,
            content: CHAIN_FILES[index],
        };
        parent = Some(write_commit(&repo, &spec, parent));
        oids.push(parent.expect("oid"));
    }
    let oldest = repo.find_commit(oids[0]).expect("oldest");
    repo.branch("side", &oldest, false).expect("side");
    let tip_commit = repo.find_commit(*oids.last().expect("tip")).expect("tip");
    repo.tag_lightweight("tip-tag", tip_commit.as_object(), false)
        .expect("tag");
    drop(tip_commit);
    drop(oldest);
    {
        let mut config = repo.config().expect("source config");
        config
            .set_bool("uploadpack.allowReachableSHA1InWant", true)
            .expect("reachable sha");
        config
            .set_bool("uploadpack.allowTipSHA1InWant", true)
            .expect("tip sha");
    }
    drop(repo);
    let (port, _daemon) = serve_git(src.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent_dir = tempfile::tempdir().expect("parent");
    let record = sample_record();
    let tip = *oids.last().expect("tip");
    let pinned_at = oids[3];

    let shallow = parent_dir.path().join("shallow");
    clone_public_limited(&url, &shallow, 0, None, None).expect("depth 0");
    crate::worktree::clone_record::record_limited_clone(&shallow, &record, 0).expect("record");
    plant_history_hole(&shallow);
    apply_history_depth(&shallow, Some(5)).expect("raise to 5");
    let repo = open_repository(&shallow).expect("depth 5");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(first_parent_len(&repo), 6);
    assert!(repo.is_shallow());
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    drop(repo);
    {
        let repo = open_repository(&shallow).expect("file repo");
        repo.remote_set_url("origin", "file:///tmp/not-shallow")
            .expect("file url");
    }
    apply_history_depth(&shallow, Some(0)).expect("lower without a fetch");
    apply_history_depth(&shallow, Some(5)).expect("raise from commits already stored");
    let repo = open_repository(&shallow).expect("stored raise");
    assert_eq!(
        first_parent_len(&repo),
        6,
        "stored parents satisfy the step"
    );
    drop(repo);
    apply_history_depth(&shallow, Some(0)).expect("lower after the stored raise");
    let repo = open_repository(&shallow).expect("lowered");
    assert_eq!(revwalk_len(&repo), 1, "depth 0 keeps the snapshot");
    assert!(repo.is_shallow());
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(
        std::fs::read_to_string(shallow.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("lowered state");
    assert_eq!(state.depth, Some(0));
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));
    {
        let repo = open_repository(&shallow).expect("restore url");
        repo.remote_set_url("origin", &url).expect("git url");
        repo.find_reference("refs/git-manager/hole")
            .expect("hole")
            .delete()
            .expect("drop hole");
    }
    apply_history_depth(&shallow, None).expect("all");
    let repo = open_repository(&shallow).expect("all");
    assert_eq!(revwalk_len(&repo), 8);
    assert!(!repo.is_shallow());
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert!(repo.find_reference("refs/remotes/origin/side").is_err());
    assert!(repo.find_reference("refs/tags/tip-tag").is_err());
    drop(repo);
    apply_history_depth(&shallow, Some(0)).expect("limit a full history");
    let repo = open_repository(&shallow).expect("limited full");
    assert_eq!(
        revwalk_len(&repo),
        1,
        "a full history can return to the snapshot"
    );
    assert!(repo.is_shallow());
    assert_eq!(
        std::fs::read_to_string(shallow.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("limited");
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(tip));
    assert!(!state.pinned);

    let pinned_dir = parent_dir.path().join("pinned");
    let landed = clone_public_snapshot(
        &url,
        &pinned_dir,
        &pinned_at.to_string(),
        Some(0),
        None,
        None,
    )
    .expect("pin");
    assert!(landed.pinned);
    crate::worktree::clone_record::record_pinned_clone(&pinned_dir, &record, Some(0))
        .expect("pin record");
    let before = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("before");
    apply_history_depth(&pinned_dir, Some(5)).expect("raise pin");
    apply_history_depth(&pinned_dir, Some(0)).expect("lower pin");
    let repo = open_repository(&pinned_dir).expect("pinned repo");
    assert_eq!(repo.head().unwrap().target(), Some(pinned_at));
    assert_eq!(
        revwalk_len(&repo),
        1,
        "a pin lowered to 0 keeps that snapshot"
    );
    assert!(repo.is_shallow());
    assert!(repo.find_commit(tip).is_err());
    assert_eq!(
        std::fs::read_to_string(pinned_dir.join("note.txt")).expect("file"),
        CHAIN_FILES[3]
    );
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        pinned_at
    );
    drop(repo);
    let state = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("pin state");
    assert!(state.pinned);
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(pinned_at));
    assert_eq!(state.snapshot_subject, before.snapshot_subject);
    assert_eq!(state.snapshot_at, before.snapshot_at);

    crate::worktree::clone_record::detach_clone_source(&shallow).expect("detach");
    let err = apply_history_depth(&shallow, Some(5)).expect_err("detached");
    assert_eq!(err.message(), "not a linked clone");
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("still limited");
    assert!(!state.linked);
    assert_eq!(state.depth, Some(0));
    crate::worktree::clone_record::restore_clone_source(&shallow).expect("restore");
    let state = crate::worktree::clone_record::read_clone_state(&shallow).expect("restored");
    assert!(state.linked);
    assert_eq!(state.depth, Some(0));
    assert!(!state.pinned);
    assert_eq!(state.base, Some(tip));
}

#[test]
fn move_linked_snapshot_pins_an_older_commit_and_leaves_the_tip_free() {
    let src = tempfile::tempdir().expect("src");
    let repo = init_repo(&src.path().join("src"));
    let mut parent = None;
    let mut oids = Vec::new();
    for index in 0..8 {
        let spec = FixtureSpec {
            subject: CHAIN_SUBJECTS[index],
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000 + (index as i64) * 60,
            content: CHAIN_FILES[index],
        };
        parent = Some(write_commit(&repo, &spec, parent));
        oids.push(parent.expect("oid"));
    }
    {
        let mut config = repo.config().expect("source config");
        config
            .set_bool("uploadpack.allowReachableSHA1InWant", true)
            .expect("reachable sha");
        config
            .set_bool("uploadpack.allowTipSHA1InWant", true)
            .expect("tip sha");
    }
    drop(repo);
    let (port, _daemon) = serve_git(src.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent_dir = tempfile::tempdir().expect("parent");
    let record = sample_record();
    let tip = *oids.last().expect("tip");
    let older = oids[3];

    let work = parent_dir.path().join("work");
    clone_public_limited(&url, &work, 0, None, None).expect("depth 0");
    crate::worktree::clone_record::record_limited_clone(&work, &record, 0).expect("record");
    std::fs::write(work.join("local.txt"), "keep\n").expect("local");
    move_linked_snapshot(&work, &older.to_string()).expect("older");
    let repo = open_repository(&work).expect("older repo");
    assert_eq!(repo.head().unwrap().target(), Some(older));
    assert_eq!(revwalk_len(&repo), 1, "depth 0 keeps the chosen snapshot");
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        tip,
        "the tracking tip stays the real tip"
    );
    assert_eq!(
        repo.refname_to_id("refs/git-manager/snapshot")
            .expect("side"),
        older
    );
    drop(repo);
    assert_eq!(
        std::fs::read_to_string(work.join("note.txt")).expect("note"),
        CHAIN_FILES[3]
    );
    assert_eq!(
        std::fs::read_to_string(work.join("local.txt")).expect("local"),
        "keep\n"
    );
    let state = crate::worktree::clone_record::read_clone_state(&work).expect("pinned");
    assert!(state.pinned);
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(older));
    assert_eq!(state.snapshot_subject.as_deref(), Some(CHAIN_SUBJECTS[3]));

    follow_linked_source(&work).expect("current source");
    let repo = open_repository(&work).expect("tip repo");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        tip
    );
    drop(repo);
    assert_eq!(
        std::fs::read_to_string(work.join("note.txt")).expect("tip file"),
        CHAIN_FILES[7]
    );
    assert_eq!(
        std::fs::read_to_string(work.join("local.txt")).expect("local stays"),
        "keep\n"
    );
    let state = crate::worktree::clone_record::read_clone_state(&work).expect("free");
    assert!(!state.pinned);
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(tip));

    std::fs::write(work.join("note.txt"), "dirty\n").expect("dirty");
    let err = move_linked_snapshot(&work, &older.to_string()).expect_err("dirty");
    assert_eq!(
        err.message(),
        "Commit or discard changes before choosing a snapshot."
    );
    assert_eq!(
        std::fs::read_to_string(work.join("note.txt")).expect("unchanged"),
        "dirty\n"
    );
    let repo = open_repository(&work).expect("still tip");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    drop(repo);

    let blocked = parent_dir.path().join("file");
    clone_public_limited(&url, &blocked, 0, None, None).expect("file clone");
    crate::worktree::clone_record::record_limited_clone(&blocked, &record, 0).expect("file record");
    {
        let repo = open_repository(&blocked).expect("file repo");
        repo.remote_set_url("origin", "file:///tmp/not-shallow")
            .expect("url");
    }
    let err = move_linked_snapshot(&blocked, &older.to_string()).expect_err("file url");
    assert_eq!(
        err.message(),
        "this remote cannot fetch at the stored depth"
    );
    let repo = open_repository(&blocked).expect("file head");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    drop(repo);
    assert_eq!(
        std::fs::read_to_string(blocked.join("note.txt")).expect("file"),
        CHAIN_FILES[7]
    );

    let detached = parent_dir.path().join("detached");
    clone_public_limited(&url, &detached, 0, None, None).expect("detach clone");
    crate::worktree::clone_record::record_limited_clone(&detached, &record, 0)
        .expect("detach record");
    crate::worktree::clone_record::detach_clone_source(&detached).expect("detach");
    let err = move_linked_snapshot(&detached, &older.to_string()).expect_err("detached");
    assert_eq!(err.message(), "not a linked clone");

    let pinned_dir = parent_dir.path().join("pinned");
    clone_public_snapshot(&url, &pinned_dir, &older.to_string(), Some(0), None, None)
        .expect("pin clone");
    crate::worktree::clone_record::record_pinned_clone(&pinned_dir, &record, Some(0))
        .expect("pin record");
    move_linked_snapshot(&pinned_dir, &older.to_string()).expect("same snapshot");
    let state = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("still pinned");
    assert!(state.pinned);
    assert_eq!(state.base, Some(older));
    assert_eq!(state.depth, Some(0));
    move_linked_snapshot(&pinned_dir, &tip.to_string()).expect("leave the pin");
    let repo = open_repository(&pinned_dir).expect("left");
    assert_eq!(repo.head().unwrap().target(), Some(tip));
    assert_eq!(
        repo.refname_to_id("refs/remotes/origin/main")
            .expect("origin"),
        older,
        "a pinned clone's tracking ref stays until Update from source"
    );
    drop(repo);
    assert_eq!(
        std::fs::read_to_string(pinned_dir.join("note.txt")).expect("tip file"),
        CHAIN_FILES[7]
    );
    let state = crate::worktree::clone_record::read_clone_state(&pinned_dir).expect("unpinned");
    assert!(!state.pinned);
    assert_eq!(state.depth, Some(0));
    assert_eq!(state.base, Some(tip));
}

const CHAIN_SUBJECTS: [&str; 8] = ["c0", "c1", "c2", "c3", "c4", "c5", "c6", "c7"];
const CHAIN_FILES: [&str; 8] = [
    "c0\n", "c1\n", "c2\n", "c3\n", "c4\n", "c5\n", "c6\n", "c7\n",
];

fn sample_record() -> crate::worktree::clone_record::CloneRecord {
    crate::worktree::clone_record::CloneRecord {
        source: crate::github::GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: None,
        stars: None,
    }
}

struct TipLookup(git2::Oid);

impl crate::github::AnonymousLookup for TipLookup {
    fn get_anonymous(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        let body = if url.ends_with("/git/ref/heads/main") {
            serde_json::json!({
                "ref": "refs/heads/main",
                "object": { "type": "commit", "sha": self.0.to_string() }
            })
        } else {
            serde_json::json!({ "description": "New", "stargazers_count": 2 })
        };
        Ok(crate::github::AnonResponse {
            status: 200,
            rate_limit_remaining: Some(10),
            body: body.to_string(),
        })
    }

    fn get_anonymous_no_redirect(
        &self,
        url: &str,
    ) -> Result<crate::github::AnonResponse, crate::github::GitHubError> {
        self.get_anonymous(url)
    }
}

#[test]
fn depth_zero_update_fetches_the_new_tip_and_not_its_parent() {
    let src_root = tempfile::tempdir().expect("src");
    let src_dir = src_root.path().join("src");
    let repo = init_repo(&src_dir);
    let oldest = write_commit(
        &repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    drop(repo);
    let (port, _daemon) = serve_git(src_root.path());
    let url = format!("git://127.0.0.1:{port}/src");
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("clone");
    clone_public_limited(&url, &dest, 0, None, None).expect("clone");
    crate::worktree::clone_record::record_limited_clone(&dest, &sample_record(), 0)
        .expect("record");
    let mut state = crate::worktree::clone_record::read_clone_state(&dest).expect("state");
    state.pinned = true;
    crate::worktree::clone_record::write_private_state(&dest, &state).expect("pin");

    let repo = open_repository(&src_dir).expect("source");
    let middle = write_commit(
        &repo,
        &FixtureSpec {
            subject: "middle",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_100,
            content: "two\n",
        },
        Some(oldest),
    );
    let tip = write_commit(
        &repo,
        &FixtureSpec {
            subject: "tip",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_200,
            content: "three\n",
        },
        Some(middle),
    );
    let oldest_commit = repo.find_commit(oldest).expect("oldest");
    repo.branch("side", &oldest_commit, false).expect("side");
    let tip_commit = repo.find_commit(tip).expect("tip");
    repo.tag_lightweight("tip-tag", tip_commit.as_object(), false)
        .expect("tag");
    drop(tip_commit);
    drop(oldest_commit);
    drop(repo);

    fetch_for_pull(&dest, "origin", None).expect("depth 0 fetch");
    {
        let clone = open_repository(&dest).expect("after fetch");
        assert!(clone.find_commit(tip).is_ok(), "the new tip is stored");
        assert!(
            clone.find_commit(middle).is_err(),
            "the unstored parent is not fetched"
        );
        assert!(clone.find_reference("refs/remotes/origin/side").is_err());
        assert!(clone.find_reference("refs/tags/tip-tag").is_err());
        assert_eq!(
            std::fs::read(dest.join("note.txt")).expect("file"),
            b"one\n"
        );
    }
    let clone = open_repository(&dest).expect("rewrite");
    clone
        .remote_set_url("origin", "https://github.com/acme/app.git")
        .expect("saved source url");
    let observation = FetchObservation::for_test(&clone, "origin", tip);
    drop(clone);
    let lookup = TipLookup(tip);
    let plan = crate::git::source_update::preview_source_update(&dest, &observation)
        .expect("preview")
        .expect("plan");
    assert_eq!(plan.target, tip);
    crate::git::apply_source_update(&plan, &lookup).expect("apply");
    let clone = open_repository(&dest).expect("clone");
    assert!(clone.find_commit(tip).is_ok(), "the new tip is stored");
    assert!(
        clone.find_commit(middle).is_err(),
        "the unstored parent is not fetched"
    );
    assert!(clone.find_reference("refs/remotes/origin/side").is_err());
    assert!(clone.find_reference("refs/tags/tip-tag").is_err());
    assert_eq!(
        std::fs::read(dest.join("note.txt")).expect("file"),
        b"three\n"
    );
    let state = crate::worktree::clone_record::read_clone_state(&dest).expect("after");
    assert_eq!(state.depth, Some(0));
    assert!(!state.pinned, "confirm clears the pin");
    assert_eq!(state.base, Some(tip));
    assert_eq!(state.snapshot_subject.as_deref(), Some("tip"));
}

#[test]
fn missing_depth_still_fetches_the_parent() {
    let src = tempfile::tempdir().expect("src");
    let src_repo = init_repo(src.path());
    let oldest = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    drop(src_repo);
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("clone");
    clone_repository(&file_url(src.path()), &dest).expect("full clone");
    crate::worktree::clone_record::record_clone(&dest, &sample_record()).expect("record");
    let src_repo = open_repository(src.path()).expect("source");
    let tip = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "tip",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_100,
            content: "two\n",
        },
        Some(oldest),
    );
    drop(src_repo);
    fetch_for_pull(&dest, "origin", None).expect("full fetch");
    let clone = open_repository(&dest).expect("clone");
    assert!(clone.find_commit(tip).is_ok());
    assert!(
        clone.find_commit(oldest).is_ok(),
        "a missing depth still stores the parent"
    );
    let state = crate::worktree::clone_record::read_clone_state(&dest).expect("state");
    assert_eq!(state.depth, None);
}

#[test]
fn stored_depth_on_a_file_remote_does_not_fetch() {
    let src = tempfile::tempdir().expect("src");
    let src_repo = init_repo(src.path());
    write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    drop(src_repo);
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("clone");
    clone_repository(&file_url(src.path()), &dest).expect("clone");
    crate::worktree::clone_record::record_limited_clone(&dest, &sample_record(), 0).expect("depth");
    let err = fetch_for_pull(&dest, "origin", None).expect_err("file remote");
    assert!(
        err.message().contains("cannot fetch at the stored depth"),
        "{err}"
    );
}

#[test]
fn pinned_check_reports_no_behind_count() {
    let src = tempfile::tempdir().expect("src");
    let src_repo = init_repo(src.path());
    let oldest = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    drop(src_repo);
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("clone");
    clone_repository(&file_url(src.path()), &dest).expect("clone");
    crate::worktree::clone_record::record_limited_clone(&dest, &sample_record(), 0).expect("depth");
    let mut state = crate::worktree::clone_record::read_clone_state(&dest).expect("state");
    state.pinned = true;
    crate::worktree::clone_record::write_private_state(&dest, &state).expect("pin");
    let src_repo = open_repository(src.path()).expect("source");
    let tip = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "tip",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_100,
            content: "two\n",
        },
        Some(oldest),
    );
    drop(src_repo);
    let facts = catalog_sync_facts_for_path(&dest, None).expect("check");
    assert_eq!(facts.behind, 0);
    assert!(facts.counts_known);
    assert_eq!(facts.need, CatalogUpdateNeed::Current);
    assert!(open_repository(&dest)
        .expect("clone")
        .find_commit(tip)
        .is_err());
}

#[test]
fn limited_check_offers_update_without_a_behind_count() {
    let src = tempfile::tempdir().expect("src");
    let src_repo = init_repo(src.path());
    let oldest = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "oldest",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_000,
            content: "one\n",
        },
        None,
    );
    drop(src_repo);
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("clone");
    clone_repository(&file_url(src.path()), &dest).expect("clone");
    crate::worktree::clone_record::record_limited_clone(&dest, &sample_record(), 0).expect("depth");
    let src_repo = open_repository(src.path()).expect("source");
    let tip = write_commit(
        &src_repo,
        &FixtureSpec {
            subject: "tip",
            author_name: "A",
            author_email: "a@example.test",
            time: 1_000_000_100,
            content: "two\n",
        },
        Some(oldest),
    );
    drop(src_repo);
    let facts = catalog_sync_facts_for_path(&dest, None).expect("check");
    assert_eq!(facts.behind, 0);
    assert!(!facts.counts_known);
    assert_eq!(facts.need, CatalogUpdateNeed::Fetch);
    assert!(open_repository(&dest)
        .expect("clone")
        .find_commit(tip)
        .is_err());
}

#[test]
fn clone_repository_from_file_url() {
    let src = tempfile::tempdir().expect("src");
    let dst_parent = tempfile::tempdir().expect("dst parent");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dest = dst_parent.path().join("app");
    clone_repository(&file_url(src.path()), &dest).expect("clone");
    assert!(dest.join(".git").exists());
    let remotes = list_remotes(&dest).expect("remotes");
    assert_eq!(remotes.len(), 1);
    assert!(remotes[0].url.starts_with("file://"), "{}", remotes[0].url);
    assert!(!remotes[0].url.contains('@'));
    assert!(clone_repository(&file_url(src.path()), &dest).is_err());
}

#[test]
fn clone_does_not_remove_a_destination_created_before_clone() {
    let src = tempfile::tempdir().expect("src");
    let dst_parent = tempfile::tempdir().expect("dst parent");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dest = dst_parent.path().join("app");
    let keep = dest.join("keep");
    let result = super::resolve::clone_public_before_start_for_test(
        &file_url(src.path()),
        &dest,
        || {
            fs::create_dir(&dest).expect("other process destination");
            fs::write(&keep, b"other process data").expect("other process file");
        },
        || {},
    );
    assert!(
        result.is_err(),
        "clone should refuse the newly occupied destination"
    );
    assert!(
        keep.exists(),
        "failed clone removed a destination created by another process"
    );
    assert_eq!(
        fs::read(&keep).expect("preserved file"),
        b"other process data"
    );
}

#[test]
fn failed_clone_preserves_replaced_destination() {
    let src = tempfile::tempdir().expect("src");
    let dst_parent = tempfile::tempdir().expect("dst parent");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dest = dst_parent.path().join("app");
    let keep = dest.join("keep");
    let result = super::resolve::clone_public_before_start_for_test(
        &file_url(src.path()),
        &dest,
        || {},
        || {
            fs::rename(&dest, dst_parent.path().join("reserved")).expect("move reserved directory");
            fs::create_dir(&dest).expect("replacement destination");
            fs::write(&keep, b"replacement data").expect("replacement file");
        },
    );
    assert!(result.is_err(), "clone should reject the replacement");
    assert!(
        keep.exists(),
        "failed clone removed a replacement destination"
    );
    assert_eq!(
        fs::read(&keep).expect("preserved file"),
        b"replacement data"
    );
    assert!(
        result
            .expect_err("replacement error")
            .message()
            .contains("changed and was preserved"),
        "the error must explain that the replacement was preserved"
    );
}

#[test]
fn clone_progress_fraction_and_eta_copy() {
    assert_eq!(
        clone_progress_fraction(CloneProgress {
            phase: ClonePhase::Receiving,
            current: 0,
            total: 0
        }),
        0.0
    );
    let half_receive = clone_progress_fraction(CloneProgress {
        phase: ClonePhase::Receiving,
        current: 50,
        total: 100,
    });
    assert!(
        (half_receive - 0.35).abs() < 1e-9,
        "half the download is 35% of the bar, got {half_receive}"
    );
    let half_resolve = clone_progress_fraction(CloneProgress {
        phase: ClonePhase::Resolving,
        current: 50,
        total: 100,
    });
    assert!(
        (half_resolve - 0.825).abs() < 1e-9,
        "half the resolve is 82.5% of the bar, got {half_resolve}"
    );
    let receive_done = clone_progress_fraction(CloneProgress {
        phase: ClonePhase::Receiving,
        current: 100,
        total: 100,
    });
    assert!(
        (receive_done - 0.70).abs() < 1e-9,
        "a finished download stays at 70% while indexing remains, got {receive_done}"
    );
    assert_eq!(
        clone_progress_copy(CloneProgress {
            phase: ClonePhase::Receiving,
            current: 0,
            total: 0
        }),
        "Cloning…"
    );
    assert_eq!(
        clone_progress_copy(CloneProgress {
            phase: ClonePhase::Receiving,
            current: 2,
            total: 10
        }),
        "Cloning 2/10"
    );
    assert_eq!(
        clone_progress_copy(CloneProgress {
            phase: ClonePhase::Resolving,
            current: 3,
            total: 8
        }),
        "Resolving 3/8"
    );
    assert_eq!(
        clone_progress_copy(CloneProgress {
            phase: ClonePhase::Checkout,
            current: 1,
            total: 4
        }),
        "Checking out 1/4"
    );
    assert_eq!(
        clone_eta_copy(std::time::Duration::from_secs(1), 0.0),
        "Estimating time…"
    );
    assert_eq!(
        clone_eta_copy(std::time::Duration::from_secs(10), 0.5),
        "About 10 seconds left"
    );
}

#[test]
fn clone_progress_slot_drops_a_burst_and_keeps_phase_changes() {
    let slot = CloneProgressSlot::new();
    slot.publish(CloneProgress {
        phase: ClonePhase::Receiving,
        current: 1,
        total: 100,
    });
    slot.publish(CloneProgress {
        phase: ClonePhase::Receiving,
        current: 2,
        total: 100,
    });
    assert_eq!(
        slot.latest().current,
        1,
        "a second receiving sample inside 50 ms is dropped"
    );
    slot.publish(CloneProgress {
        phase: ClonePhase::Resolving,
        current: 1,
        total: 10,
    });
    assert_eq!(slot.latest().phase, ClonePhase::Resolving);
    slot.publish(CloneProgress {
        phase: ClonePhase::Resolving,
        current: 10,
        total: 10,
    });
    assert_eq!(
        slot.latest().current,
        10,
        "the sample that finishes a phase is kept"
    );
}

#[test]
fn add_origin_refuses_existing_and_userinfo() {
    let tmp = tempfile::tempdir().expect("tmp");
    drop(init_repo(tmp.path()));
    add_origin(tmp.path(), "https://github.com/acme/app.git").expect("add");
    let remotes = list_remotes(tmp.path()).expect("list");
    assert_eq!(remotes.len(), 1);
    assert_eq!(remotes[0].name, "origin");
    assert_eq!(remotes[0].url, "https://github.com/acme/app.git");
    assert!(!remotes[0].url.contains('@'));
    assert!(add_origin(tmp.path(), "https://github.com/acme/app.git").is_err());
    let other = tempfile::tempdir().expect("other");
    drop(init_repo(other.path()));
    assert!(add_origin(other.path(), "https://ghu_leak@github.com/acme/app.git").is_err());
    assert!(list_remotes(other.path()).expect("none").is_empty());
}

#[test]
fn repair_lock_blocks_add_origin() {
    let tmp = tempfile::tempdir().expect("tmp");
    drop(init_repo(tmp.path()));

    let result = with_repair_lock_for_test(tmp.path(), || {
        add_origin(tmp.path(), "https://github.com/acme/app.git")
    });
    assert!(
        result.is_err(),
        "origin was added while repair held the lock"
    );
    assert!(
        list_remotes(tmp.path()).expect("remotes").is_empty(),
        "blocked add-origin changed repository configuration"
    );
    add_origin(tmp.path(), "https://github.com/acme/app.git").expect("add after release");
    assert_eq!(
        list_remotes(tmp.path()).expect("remotes")[0].url,
        "https://github.com/acme/app.git"
    );
}

#[test]
fn https_plaintext_auth_debug_redacts_password() {
    let auth = HttpsPlaintextAuth::github_oauth("ghu_secretfixture");
    let debug = format!("{auth:?}");
    let display = format!("{auth}");
    assert_eq!(auth.username(), "x-access-token");
    assert_eq!(auth.domain(), "github.com");
    assert_eq!(auth.password(), "ghu_secretfixture");
    assert!(!debug.contains("ghu_"));
    assert!(!display.contains("ghu_"));
    assert!(debug.contains("[redacted]"));
}

fn clone_fixture() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let origin = tempfile::tempdir().expect("origin");
    let parent = tempfile::tempdir().expect("parent");
    let origin_repo = build_fixture(origin.path());
    set_identity(&origin_repo);
    drop(origin_repo);
    let dest = parent.path().join("app");
    clone_repository(&file_url(origin.path()), &dest).expect("clone");
    (origin, parent, dest)
}

fn extra_commit(dir: &Path, subject: &'static str, content: &'static str, time: i64) -> git2::Oid {
    let repo = open_repository(dir).expect("open");
    set_identity(&repo);
    let parent = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    write_commit(
        &repo,
        &FixtureSpec {
            subject,
            author_name: "M1 Tester",
            author_email: "m1@example.test",
            time,
            content,
        },
        Some(parent),
    )
}

#[test]
fn t1_file_url_tips_even_ahead_behind_diverged() {
    let (origin, _parent, dest) = clone_fixture();
    let even = classify_push_readiness(&dest).expect("even");
    assert!(matches!(even, PushReadiness::Even { .. }), "{even:?}");
    assert!(!even.may_push());
    assert_eq!(unpublished_ahead_count(&dest), Some(0));
    assert_eq!(unpublished_ahead_behind(&dest), Some((0, 0)));

    extra_commit(&dest, "local ahead", "ahead\n", 1_800_000_000);
    let ahead = classify_push_readiness(&dest).expect("ahead");
    assert!(matches!(ahead, PushReadiness::Ahead { .. }), "{ahead:?}");
    assert!(ahead.may_push());
    assert_eq!(unpublished_ahead_count(&dest), Some(1));
    assert_eq!(unpublished_ahead_behind(&dest), Some((1, 0)));

    let (origin_b, _parent_b, dest_b) = clone_fixture();
    extra_commit(origin_b.path(), "origin behind", "behind\n", 1_800_000_060);
    fetch_remote(&dest_b, "origin", None).expect("fetch behind");
    let behind = classify_push_readiness(&dest_b).expect("behind");
    assert!(matches!(behind, PushReadiness::Behind { .. }), "{behind:?}");
    assert!(!behind.may_push());
    assert_eq!(unpublished_ahead_behind(&dest_b), Some((0, 1)));

    extra_commit(&dest, "local diverge", "diverge-local\n", 1_800_000_120);
    extra_commit(
        origin.path(),
        "origin diverge",
        "diverge-origin\n",
        1_800_000_180,
    );
    fetch_remote(&dest, "origin", None).expect("fetch diverge");
    let diverged = classify_push_readiness(&dest).expect("diverged");
    assert!(
        matches!(diverged, PushReadiness::Diverged { .. }),
        "{diverged:?}"
    );
    assert!(!diverged.may_push());
}

#[test]
fn t2_detached_unborn_missing_upstream_are_not_ahead() {
    let unborn = tempfile::tempdir().expect("unborn");
    drop(init_repo(unborn.path()));
    let err = classify_push_readiness(unborn.path()).expect_err("unborn");
    assert!(err.message().contains("unborn"), "{}", err.message());

    let detached = tempfile::tempdir().expect("detached");
    let repo = build_fixture(detached.path());
    let tip = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.set_head_detached(tip.id()).expect("detach");
    drop(tip);
    drop(repo);
    let err = classify_push_readiness(detached.path()).expect_err("detached");
    assert!(err.message().contains("detached"), "{}", err.message());

    let missing = tempfile::tempdir().expect("missing");
    drop(build_fixture(missing.path()));
    let none = classify_push_readiness(missing.path()).expect("no upstream");
    assert!(matches!(none, PushReadiness::NoUpstream { .. }), "{none:?}");
    assert!(none.may_push());
    assert!(none.upstream().is_none());
}

#[test]
fn t3_classify_does_not_fetch_push_or_merge() {
    let (_origin, _parent, dest) = clone_fixture();
    extra_commit(&dest, "local only", "local\n", 1_800_000_240);
    let head_before = open_repository(&dest)
        .expect("open")
        .refname_to_id("HEAD")
        .expect("head");
    let origin_before = open_repository(&dest)
        .expect("open")
        .refname_to_id("refs/remotes/origin/main")
        .expect("origin/main");
    let config_before = fs::read_to_string(dest.join(".git/config")).expect("config");
    let classified = classify_push_readiness(&dest).expect("ahead");
    assert!(matches!(classified, PushReadiness::Ahead { .. }));
    let head_after = open_repository(&dest)
        .expect("open")
        .refname_to_id("HEAD")
        .expect("head");
    let origin_after = open_repository(&dest)
        .expect("open")
        .refname_to_id("refs/remotes/origin/main")
        .expect("origin/main");
    assert_eq!(head_before, head_after);
    assert_eq!(origin_before, origin_after);
    assert!(!merge_in_progress(&dest).expect("merge"));
    let config_after = fs::read_to_string(dest.join(".git/config")).expect("config");
    assert_eq!(config_before, config_after);
}

#[test]
fn t4_readiness_debug_uses_short_ids_never_tokens() {
    let (_origin, _parent, dest) = clone_fixture();
    let even = classify_push_readiness(&dest).expect("even");
    let debug = format!("{even:?}");
    let display = format!("{even}");
    let full = even.head().id();
    let short = even.head().short_id();
    assert_eq!(short.len(), 7);
    assert!(full.starts_with(short));
    assert!(debug.contains(short));
    assert!(display.contains(short));
    assert!(!even.head().subject().is_empty());
    assert!(!debug.contains("ghu_"));
    assert!(!display.contains("ghu_"));
    assert!(!debug.contains("ghr_"));
    assert!(!display.contains("ghr_"));
    let tokenish = CommitTip {
        id: "abc1234deadbeef".into(),
        subject: "msg".into(),
    };
    let leaked = PushReadiness::NoUpstream {
        head: CommitTip {
            id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
            subject: "ghu_secretfixture".into(),
        },
    };
    let leaked_debug = format!("{leaked:?}");
    assert!(leaked_debug.contains("aaaaaaa"));
    assert!(!leaked_debug.contains("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"));
    assert_eq!(tokenish.short_id(), "abc1234");
}

#[test]
fn t6_t7_t8_push_action_pauses_behind_and_never_forces() {
    let (origin, _parent, dest) = clone_fixture();
    let even = classify_push_readiness(&dest).expect("even");
    assert_eq!(push_action(&even), PushAction::SkipEven);

    extra_commit(&dest, "ahead", "ahead\n", 1_800_000_300);
    let ahead = classify_push_readiness(&dest).expect("ahead");
    assert_eq!(push_action(&ahead), PushAction::ConfirmPush);
    assert_ne!(push_action(&ahead), PushAction::PauseForPull);

    extra_commit(origin.path(), "behind", "behind\n", 1_800_000_360);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let diverged = classify_push_readiness(&dest).expect("diverged");
    assert_eq!(push_action(&diverged), PushAction::PauseForPull);

    let (origin_b, _parent_b, dest_b) = clone_fixture();
    extra_commit(origin_b.path(), "only behind", "ob\n", 1_800_000_380);
    fetch_remote(&dest_b, "origin", None).expect("fetch behind");
    let behind = classify_push_readiness(&dest_b).expect("behind");
    assert_eq!(push_action(&behind), PushAction::PauseForPull);

    let missing = tempfile::tempdir().expect("missing");
    drop(build_fixture(missing.path()));
    let none = classify_push_readiness(missing.path()).expect("none");
    assert_eq!(push_action(&none), PushAction::ConfirmPush);
}

#[test]
fn t9_pull_refuses_dirty_or_conflicted() {
    let (_origin, _parent, dest) = clone_fixture();
    std::fs::write(dest.join("note.txt"), "dirty\n").expect("dirty");
    let err = pull_upstream(&dest).expect_err("dirty");
    assert!(err.message().contains("dirty"), "{}", err.message());

    let tmp = tempfile::tempdir().expect("conflicted");
    drop(two_file_merge_conflict(tmp.path()));
    let err = pull_upstream(tmp.path()).expect_err("conflicted");
    assert!(
        err.message().contains("dirty") || err.message().contains("merge"),
        "{}",
        err.message()
    );
}

#[test]
fn pull_after_discarded_merge_clears_and_merges_again() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(&dest, "local diverge", "local-d\n", 1_800_000_920);
    extra_commit(origin.path(), "origin diverge", "origin-d\n", 1_800_000_980);
    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(
        pull_upstream(&dest).expect("conflicts"),
        PullResult::Conflicts
    );
    assert!(merge_in_progress(&dest).expect("open"));
    let repo = open_repository(&dest).expect("dest");
    let head = repo.head().expect("head").peel_to_tree().expect("tree");
    let mut index = repo.index().expect("index");
    index.read_tree(&head).expect("index to HEAD");
    index.write().expect("write index");
    let mut checkout = git2::build::CheckoutBuilder::new();
    checkout.force().disable_filters(true);
    repo.checkout_tree(head.as_object(), Some(&mut checkout))
        .expect("worktree to HEAD");
    drop(head);
    drop(index);
    assert!(merge_in_progress(&dest).expect("still open"));
    assert!(load_status(&dest).expect("status").is_clean());
    assert!(load_conflicts(&dest).expect("conflicts").is_empty());
    assert_eq!(
        pull_upstream(&dest).expect("pull again"),
        PullResult::Conflicts
    );
    assert!(merge_in_progress(&dest).expect("merge restarted"));
    assert!(!load_conflicts(&dest).expect("conflicts").is_empty());
}

#[test]
fn bug20_mgr_data_conflict_stays_open() {
    let (origin, _parent, dest) = clone_fixture();
    let dest_repo = open_repository(&dest).expect("dest");
    set_identity(&dest_repo);
    let local_parent = dest_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &dest_repo,
        &[(".git-mgr/data/about.json", "{\"side\":\"local\"}\n")],
        "local about",
        Some(local_parent),
        Some("HEAD"),
        1_800_002_100,
    );
    drop(dest_repo);
    let origin_repo = open_repository(origin.path()).expect("origin");
    set_identity(&origin_repo);
    let origin_parent = origin_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &origin_repo,
        &[(".git-mgr/data/about.json", "{\"side\":\"origin\"}\n")],
        "origin about",
        Some(origin_parent),
        Some("HEAD"),
        1_800_002_160,
    );
    drop(origin_repo);
    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(
        pull_upstream(&dest).expect("conflicts"),
        PullResult::Conflicts
    );
    let status = load_status(&dest).expect("status");
    assert!(status.has_conflicts());
    assert!(status.entries.iter().any(|entry| {
        entry.path == ".git-mgr/data/about.json"
            && (entry.staged == Some(StatusKind::Conflicted)
                || entry.unstaged == Some(StatusKind::Conflicted))
    }));
    let err = pull_upstream(&dest).expect_err("second pull");
    assert!(err.message().contains("merge"), "{}", err.message());
    assert!(merge_in_progress(&dest).expect("merge kept"));
}

#[test]
fn mgr_data_edit_is_a_status_row() {
    let (_origin, _parent, dest) = clone_fixture();
    let path = dest.join(".git-mgr/data/about.json");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(&path, "{\"dirty\":true}\n").expect("write");
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    let status = load_status(&dest).expect("status");
    assert_eq!(
        status
            .entries
            .iter()
            .map(|entry| (entry.path.as_str(), entry.unstaged))
            .collect::<Vec<_>>(),
        [(".git-mgr/data/about.json", Some(StatusKind::Untracked))]
    );
}

/// Open a merge whose only conflict is `.git-mgr/data/about.json`.
fn bug20b_mgr_merge_open() -> (tempfile::TempDir, tempfile::TempDir, PathBuf) {
    let (origin, parent, dest) = clone_fixture();
    for (dir, side, time) in [
        (dest.clone(), "local", 1_800_002_300),
        (origin.path().to_path_buf(), "origin", 1_800_002_360),
    ] {
        let repo = open_repository(&dir).expect("repo");
        set_identity(&repo);
        let tip = repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .id();
        let body = format!("{{\"side\":\"{side}\"}}\n");
        commit_paths(
            &repo,
            &[(".git-mgr/data/about.json", body.as_str())],
            "about",
            Some(tip),
            Some("HEAD"),
            time,
        );
    }
    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(
        pull_upstream(&dest).expect("conflicts"),
        PullResult::Conflicts
    );
    (origin, parent, dest)
}

fn staged_blob(dir: &Path, rel: &str) -> Option<git2::Oid> {
    let repo = open_repository(dir).expect("repo");
    let index = repo.index().expect("index");
    index.get_path(Path::new(rel), 0).map(|entry| entry.id)
}

#[test]
fn bug20b_staged_mgr_resolution_keeps_the_merge() {
    let (_origin, _parent, dest) = bug20b_mgr_merge_open();
    let rel = ".git-mgr/data/about.json";
    write_resolution(&dest, Path::new(rel), b"{\"side\":\"both\"}\n").expect("resolve");
    let staged = staged_blob(&dest, rel).expect("staged");
    let err = pull_upstream(&dest).expect_err("blocked");
    assert!(err.message().contains("merge"), "{}", err.message());
    assert!(
        merge_in_progress(&dest).expect("state"),
        "MERGE_HEAD missing"
    );
    assert_eq!(staged_blob(&dest, rel), Some(staged));
}

#[test]
fn bug20b_unstaged_mgr_change_keeps_the_merge() {
    let (_origin, _parent, dest) = bug20b_mgr_merge_open();
    let rel = ".git-mgr/data/about.json";
    // Take ours, so the index matches HEAD, then edit only the worktree.
    write_resolution(&dest, Path::new(rel), b"{\"side\":\"local\"}\n").expect("ours");
    std::fs::write(dest.join(rel), "{\"side\":\"edited\"}\n").expect("edit");
    let err = pull_upstream(&dest).expect_err("blocked");
    assert!(err.message().contains("merge"), "{}", err.message());
    assert!(
        merge_in_progress(&dest).expect("state"),
        "MERGE_HEAD missing"
    );
}

#[test]
fn bug20b_dirty_mgr_data_without_a_merge_still_pulls() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(
        origin.path(),
        "origin ahead",
        "origin-ahead\n",
        1_800_002_420,
    );
    fetch_remote(&dest, "origin", None).expect("fetch");
    let path = dest.join(".git-mgr/data/about.json");
    std::fs::create_dir_all(path.parent().expect("parent")).expect("dir");
    std::fs::write(&path, "{\"dirty\":true}\n").expect("write");
    assert_eq!(pull_upstream(&dest).expect("pull"), PullResult::FastForward);
    assert!(!merge_in_progress(&dest).expect("no merge"));
    assert_eq!(
        std::fs::read_to_string(&path).expect("kept"),
        "{\"dirty\":true}\n"
    );
}

#[test]
fn continue_pull_keeps_non_merged_files_out_of_conflicts() {
    let (origin, _parent, dest) = clone_fixture();
    let dest_repo = open_repository(&dest).expect("dest");
    set_identity(&dest_repo);
    let local_parent = dest_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &dest_repo,
        &[("note.txt", "local-note\n")],
        "local note",
        Some(local_parent),
        Some("HEAD"),
        1_800_001_100,
    );
    drop(dest_repo);
    let origin_repo = open_repository(origin.path()).expect("origin");
    set_identity(&origin_repo);
    let origin_parent = origin_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &origin_repo,
        &[("note.txt", "origin-note\n"), ("extra.txt", "extra\n")],
        "origin note and extra",
        Some(origin_parent),
        Some("HEAD"),
        1_800_001_160,
    );
    drop(origin_repo);
    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(
        pull_upstream(&dest).expect("conflicts"),
        PullResult::Conflicts
    );
    let names: Vec<String> = load_conflicts(&dest)
        .expect("conflicts")
        .into_iter()
        .map(|file| file.path)
        .collect();
    assert_eq!(names, ["note.txt"]);
    write_resolution(&dest, Path::new("note.txt"), b"resolved-note\n").expect("resolve");
    commit_index(&dest, "Merge origin").expect("merge commit");
    assert!(!merge_in_progress(&dest).expect("committed"));
    assert_eq!(
        std::fs::read_to_string(dest.join("extra.txt")).expect("extra"),
        "extra\n"
    );
    assert_eq!(
        continue_pull(&dest).expect("already merged"),
        ContinuePull::Current
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("note.txt")).expect("note"),
        "resolved-note\n"
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("extra.txt")).expect("extra stays"),
        "extra\n"
    );
    assert!(load_conflicts(&dest).expect("none").is_empty());

    let origin_repo = open_repository(origin.path()).expect("origin");
    let next_parent = origin_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &origin_repo,
        &[("note.txt", "origin-note-2\n"), ("extra.txt", "extra-2\n")],
        "second origin",
        Some(next_parent),
        Some("HEAD"),
        1_800_001_220,
    );
    drop(origin_repo);
    fetch_remote(&dest, "origin", None).expect("fetch second");
    assert_eq!(
        continue_pull(&dest).expect("continue"),
        ContinuePull::Conflicts
    );
    let names: Vec<String> = load_conflicts(&dest)
        .expect("conflicts")
        .into_iter()
        .map(|file| file.path)
        .collect();
    assert_eq!(names, ["note.txt"]);
    assert_eq!(
        std::fs::read_to_string(dest.join("extra.txt")).expect("extra updated"),
        "extra-2\n"
    );
    assert!(merge_in_progress(&dest).expect("still merging"));
}

#[test]
fn catalog_update_need_fetch_pull_current() {
    let a = git2::Oid::from_bytes(&[1; 20]).expect("a");
    let b = git2::Oid::from_bytes(&[2; 20]).expect("b");
    assert_eq!(
        catalog_update_need(Some(a), Some(a), None, None),
        CatalogUpdateNeed::Current
    );
    assert_eq!(
        catalog_update_need(Some(a), Some(a), Some(a), None),
        CatalogUpdateNeed::Current
    );
    assert_eq!(
        catalog_update_need(Some(a), Some(a), Some(b), None),
        CatalogUpdateNeed::Fetch
    );
    assert_eq!(
        catalog_update_need(Some(a), Some(b), Some(b), Some((1, 0))),
        CatalogUpdateNeed::Current
    );
    assert_eq!(
        catalog_update_need(Some(a), Some(b), Some(b), Some((0, 1))),
        CatalogUpdateNeed::Pull
    );
    assert_eq!(
        catalog_update_need(Some(a), Some(b), Some(b), Some((1, 1))),
        CatalogUpdateNeed::Pull
    );
}

#[test]
fn catalog_ls_remote_need_matches_origin() {
    let (origin, _parent, dest) = clone_fixture();
    assert_eq!(
        catalog_update_need_for_path(&dest, None).expect("even"),
        CatalogUpdateNeed::Current
    );

    extra_commit(&dest, "local ahead", "ahead\n", 1_800_000_700);
    assert_eq!(
        catalog_update_need_for_path(&dest, None).expect("ahead"),
        CatalogUpdateNeed::Current
    );

    extra_commit(origin.path(), "origin newer", "newer\n", 1_800_000_760);
    assert_eq!(
        catalog_update_need_for_path(&dest, None).expect("stale tracking"),
        CatalogUpdateNeed::Fetch
    );

    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(
        catalog_update_need_for_path(&dest, None).expect("behind after fetch"),
        CatalogUpdateNeed::Pull
    );
}

#[test]
fn catalog_sync_facts_counts_known_tip() {
    let (origin, _parent, dest) = clone_fixture();
    let even = catalog_sync_facts_for_path(&dest, None).expect("even");
    assert_eq!(even.need, CatalogUpdateNeed::Current);
    assert!(even.counts_known);
    assert_eq!((even.ahead, even.behind), (0, 0));

    extra_commit(origin.path(), "origin newer", "newer\n", 1_800_000_900);
    let stale = catalog_sync_facts_for_path(&dest, None).expect("stale");
    assert_eq!(stale.need, CatalogUpdateNeed::Fetch);
    assert!(!stale.counts_known);
    assert_eq!(stale.behind, 0);

    fetch_remote(&dest, "origin", None).expect("fetch");
    let behind = catalog_sync_facts_for_path(&dest, None).expect("behind");
    assert_eq!(behind.need, CatalogUpdateNeed::Pull);
    assert!(behind.counts_known);
    assert_eq!(behind.behind, 1);
    assert_eq!(behind.ahead, 0);
}

#[test]
fn catalog_sync_facts_counted_does_not_fetch_or_checkout() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(origin.path(), "origin newer", "counted\n", 1_800_000_910);
    let before = std::fs::read_to_string(dest.join("note.txt")).expect("before");
    let head_before = open_repository(&dest)
        .expect("dest")
        .refname_to_id("HEAD")
        .expect("head");
    let facts = catalog_sync_facts_counted(&dest, None).expect("counted");
    assert_eq!(facts.need, CatalogUpdateNeed::Fetch);
    assert!(!facts.counts_known);
    assert_eq!(facts.behind, 0);
    assert_eq!(facts.ahead, 0);
    assert_eq!(
        std::fs::read_to_string(dest.join("note.txt")).expect("after"),
        before
    );
    let head_after = open_repository(&dest)
        .expect("dest")
        .refname_to_id("HEAD")
        .expect("head");
    assert_eq!(head_before, head_after);
    let origin_head = open_repository(origin.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("origin head");
    assert_ne!(head_after, origin_head);
}

#[test]
fn ahead_behind_stops_at_the_label_cap_and_a_cancel_is_not_cached() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (_origin, _parent, dest) = clone_fixture();
    extra_commit(&dest, "local ahead", "ahead\n", 1_900_000_000);
    let cancel = AtomicBool::new(true);
    assert_eq!(
        unpublished_ahead_behind_stoppable(&dest, Some(&cancel)),
        None,
        "a cancelled count is not a zero graph"
    );
    cancel.store(false, Ordering::Relaxed);
    assert_eq!(
        unpublished_ahead_behind_stoppable(&dest, Some(&cancel)),
        Some((1, 0))
    );
    for step in 0..UNPUBLISHED_AHEAD_CAP {
        extra_commit(
            &dest,
            "local ahead",
            "ahead\n",
            1_900_000_010 + i64::from(step as u32),
        );
    }
    let (ahead, behind) = unpublished_ahead_behind(&dest).expect("capped");
    assert_eq!(behind, 0);
    assert_eq!(ahead, UNPUBLISHED_AHEAD_CAP + 1);
}

#[test]
fn fetch_and_history_stop_when_cancelled() {
    use std::sync::atomic::AtomicBool;

    let (_origin, _parent, dest) = clone_fixture();
    let cancel = AtomicBool::new(true);
    let fetch = fetch_remote_stoppable(&dest, "origin", None, Some(&cancel)).expect_err("fetch");
    assert!(fetch.message().contains("cancelled"));
    let history = load_commits_page_stoppable(&dest, None, 10, Some(&cancel)).expect_err("history");
    assert!(history.message().contains("cancelled"));
}

#[test]
fn catalog_fetch_and_pull_fast_forwards_origin() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(origin.path(), "origin newer", "newer\n", 1_800_000_820);
    assert_eq!(
        fetch_and_pull_upstream(&dest, "origin", None).expect("pull"),
        PullResult::FastForward
    );
    let origin_oid = open_repository(origin.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("origin head");
    let dest_oid = open_repository(&dest)
        .expect("dest")
        .refname_to_id("HEAD")
        .expect("dest head");
    assert_eq!(origin_oid, dest_oid);
    let pulled = std::fs::read_to_string(dest.join("note.txt")).expect("note");
    assert_eq!(pulled, "newer\n");
    let status = load_status(&dest).expect("status");
    assert!(
        status.is_clean(),
        "pull must not leave GitHub-tab changes: {:?}",
        status.entries
    );
}

#[test]
fn fetch_and_pull_upstream_holds_lock_between_fetch_and_pull() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_820);
    let path = dest.clone();
    super::remote::AFTER_FETCH_BEFORE_PULL.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            let repo = open_repository(&path).unwrap();
            assert!(
                super::repair_journal::lock_repair_operation(&repo).is_err(),
                "repair acquired the lock between fetch and Pull"
            );
        }));
    });
    assert_eq!(
        fetch_and_pull_upstream(&dest, "origin", None).expect("pull"),
        PullResult::FastForward
    );
    assert!(dest.join("added.txt").exists());
}

#[test]
fn fetch_and_continue_pull_holds_lock_between_fetch_and_continue() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_820);
    let path = dest.clone();
    super::remote::AFTER_FETCH_BEFORE_PULL.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            let repo = open_repository(&path).unwrap();
            assert!(
                super::repair_journal::lock_repair_operation(&repo).is_err(),
                "repair acquired the lock between fetch and continue-Pull"
            );
        }));
    });
    assert_eq!(
        fetch_and_continue_pull(&dest, "origin", None).expect("pull"),
        ContinuePull::Pulled(PullResult::FastForward)
    );
    assert!(dest.join("added.txt").exists());
}

#[test]
fn pull_fast_forward_adds_file_and_stays_clean() {
    let (origin, _parent, dest) = clone_fixture();
    let origin_repo = open_repository(origin.path()).expect("origin");
    set_identity(&origin_repo);
    let parent = origin_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &origin_repo,
        &[("note.txt", "three\n"), ("added.txt", "from-origin\n")],
        "add a file",
        Some(parent),
        Some("HEAD"),
        1_800_000_830,
    );
    drop(origin_repo);
    assert_eq!(
        fetch_and_pull_upstream(&dest, "origin", None).expect("pull"),
        PullResult::FastForward
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("added.txt")).expect("added"),
        "from-origin\n"
    );
    let status = load_status(&dest).expect("status");
    assert!(status.is_clean(), "{:?}", status.entries);
}

#[test]
fn repair_lock_blocks_direct_pull_before_checkout() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_831);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let repo = open_repository(&dest).expect("repo");
    let before_head = repo.head().expect("head").target();
    let before_index = std::fs::read(repo.path().join("index")).expect("index");
    let repair = super::repair_journal::lock_repair_operation(&repo).expect("repair lock");

    assert!(
        pull_upstream(&dest).is_err(),
        "direct Pull must refuse while repair holds the lock"
    );
    assert_eq!(repo.head().expect("head").target(), before_head);
    assert_eq!(
        std::fs::read(repo.path().join("index")).expect("index"),
        before_index
    );
    assert!(!dest.join("added.txt").exists());
    drop(repair);
    assert_eq!(pull_upstream(&dest).expect("pull"), PullResult::FastForward);
    assert_eq!(
        std::fs::read_to_string(dest.join("added.txt")).unwrap(),
        "upstream\n"
    );
}

#[test]
fn direct_pull_reports_replaced_operation_lock() {
    use std::os::unix::fs::PermissionsExt;

    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_831);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let repo = open_repository(&dest).expect("repo");
    let before_head = repo.head().expect("head").target();
    let lock = repo.path().join("git-manager/operation.lock");
    super::remote::BEFORE_PULL_REF_COMMIT.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::rename(&lock, lock.with_file_name("previous.lock")).unwrap();
            std::fs::write(&lock, b"").unwrap();
            std::fs::set_permissions(&lock, std::fs::Permissions::from_mode(0o600)).unwrap();
        }));
    });

    let result = pull_upstream(&dest);
    assert!(result.is_err(), "Pull must report the replaced lock");
    assert!(result
        .unwrap_err()
        .message()
        .contains("operation lock changed"));
    assert_ne!(repo.head().expect("head").target(), before_head);
}

#[test]
#[cfg(unix)]
fn ordinary_pull_reports_checkout_after_ref_commit_failure() {
    use std::os::unix::fs::PermissionsExt;

    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_831);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let repo = open_repository(&dest).expect("repo");
    let before_head = repo.head().expect("head").target();
    let ref_dir = repo.path().join("refs/heads");
    let permissions = std::fs::metadata(&ref_dir).expect("ref dir").permissions();
    let hook_dir = ref_dir.clone();
    super::remote::BEFORE_PULL_REF_COMMIT.with(|hook| {
        *hook.borrow_mut() = Some(Box::new(move || {
            std::fs::set_permissions(&hook_dir, std::fs::Permissions::from_mode(0o555))
                .expect("block ref update");
        }));
    });
    let result = pull_upstream(&dest);
    std::fs::set_permissions(&ref_dir, permissions).expect("restore ref permissions");
    let err = result.expect_err("ref commit must fail");
    assert!(
        err.message().contains("checkout may have changed"),
        "Pull did not report the checkout: {err}"
    );
    assert_eq!(
        open_repository(&dest)
            .expect("repo")
            .head()
            .expect("head")
            .target(),
        before_head,
        "failed ref commit changed HEAD"
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("added.txt")).expect("checked out file"),
        "upstream\n"
    );
}

#[test]
fn linked_unconfirmed_pull_preserves_baseline_and_foreign_temp() {
    let (origin, _parent, dest) = clone_fixture();
    let record = crate::worktree::clone_record::CloneRecord {
        source: crate::github::GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: None,
        stars: None,
    };
    crate::worktree::clone_record::record_clone(&dest, &record).expect("record");
    let repo = open_repository(&dest).expect("repo");
    let state_path = repo.path().join("git-manager/clone.json");
    let tmp_path = repo.path().join("git-manager/.clone.json.tmp");
    let before_state = std::fs::read(&state_path).expect("state");
    let before_head = repo.head().expect("head").target();
    drop(repo);
    std::fs::write(&tmp_path, "another writer").expect("temp file");
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_832);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let err = pull_upstream(&dest).expect_err("verified preview required");
    assert!(
        err.message().contains("verified preview"),
        "Pull did not report the source-update requirement: {err}"
    );
    assert_eq!(
        open_repository(&dest)
            .expect("repo")
            .head()
            .expect("head")
            .target(),
        before_head
    );
    assert_eq!(std::fs::read(state_path).expect("state"), before_state);
    assert_eq!(
        std::fs::read_to_string(tmp_path).expect("temp file"),
        "another writer"
    );
}

#[test]
fn linked_fast_forward_locked_ref_preserves_worktree_and_index() {
    let (origin, _parent, dest) = clone_fixture();
    let record = crate::worktree::clone_record::CloneRecord {
        source: crate::github::GithubRepoRef {
            owner: "acme".into(),
            name: "app".into(),
        },
        about: None,
        stars: None,
    };
    crate::worktree::clone_record::record_clone(&dest, &record).expect("record");
    commit_rel(origin.path(), "added.txt", "upstream\n", 1_800_000_831);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let repo = open_repository(&dest).expect("repo");
    let head = repo.head().expect("head");
    let before_head = head.target();
    let lock = repo
        .path()
        .join(format!("{}.lock", head.name().expect("ref")));
    let index_path = repo.path().join("index");
    let before_index = std::fs::read(&index_path).expect("index");
    std::fs::write(&lock, "another writer").expect("lock ref");
    drop(head);
    drop(repo);
    assert!(pull_upstream(&dest).is_err(), "locked ref must refuse Pull");
    assert!(
        !dest.join("added.txt").exists(),
        "failed Pull changed worktree"
    );
    assert_eq!(
        std::fs::read(index_path).expect("index"),
        before_index,
        "failed Pull changed index"
    );
    assert_eq!(
        open_repository(&dest)
            .expect("repo")
            .head()
            .expect("head")
            .target(),
        before_head
    );
}

#[test]
fn pull_merge_different_files_lands_in_worktree() {
    let (origin, _parent, dest) = clone_fixture();
    let dest_repo = open_repository(&dest).expect("dest");
    set_identity(&dest_repo);
    let parent = dest_repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(
        &dest_repo,
        &[("local.txt", "local\n")],
        "local file",
        Some(parent),
        Some("HEAD"),
        1_800_000_840,
    );
    drop(dest_repo);
    extra_commit(origin.path(), "origin file", "from-origin\n", 1_800_000_900);
    assert_eq!(
        fetch_and_pull_upstream(&dest, "origin", None).expect("merge"),
        PullResult::Merged
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("note.txt")).expect("note"),
        "from-origin\n"
    );
    assert_eq!(
        std::fs::read_to_string(dest.join("local.txt")).expect("local"),
        "local\n"
    );
    let status = load_status(&dest).expect("status");
    assert!(
        status.is_clean(),
        "a clean merge must not list files on the GitHub tab: {:?}",
        status.entries
    );
}

#[test]
fn t10_t11_pull_merges_without_push() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(origin.path(), "origin behind", "behind\n", 1_800_000_460);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let origin_oid = open_repository(origin.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("origin head");
    assert_eq!(pull_upstream(&dest).expect("ff"), PullResult::FastForward);
    assert!(!merge_in_progress(&dest).expect("no merge"));
    assert_eq!(
        std::fs::read_to_string(dest.join("note.txt")).expect("note"),
        "behind\n"
    );
    assert!(load_status(&dest).expect("status").is_clean());
    let origin_after = open_repository(origin.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("origin head");
    assert_eq!(origin_oid, origin_after);

    let (origin_d, _parent_d, dest_d) = clone_fixture();
    extra_commit(&dest_d, "local diverge", "local-d\n", 1_800_000_520);
    extra_commit(
        origin_d.path(),
        "origin diverge",
        "origin-d\n",
        1_800_000_580,
    );
    fetch_remote(&dest_d, "origin", None).expect("fetch");
    assert_eq!(
        pull_upstream(&dest_d).expect("conflicts"),
        PullResult::Conflicts
    );
    assert!(merge_in_progress(&dest_d).expect("MERGE_HEAD"));
    let origin_d_oid = open_repository(origin_d.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("head");
    let origin_d_after = open_repository(origin_d.path())
        .expect("origin")
        .refname_to_id("HEAD")
        .expect("head");
    assert_eq!(origin_d_oid, origin_d_after);
}

#[test]
fn fetch_with_https_auth_does_not_write_token_to_config() {
    let src = tempfile::tempdir().expect("src");
    let dst = tempfile::tempdir().expect("dst");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dst_repo = init_repo(dst.path());
    dst_repo
        .remote("origin", &file_url(src.path()))
        .expect("remote");
    drop(dst_repo);
    let auth = HttpsPlaintextAuth::github_oauth("ghu_secretfixture");
    fetch_remote(dst.path(), "origin", Some(&auth)).expect("fetch");
    let remotes = list_remotes(dst.path()).expect("remotes");
    assert!(!remotes[0].url.contains('@'), "{}", remotes[0].url);
    assert!(!remotes[0].url.contains("ghu_"), "{}", remotes[0].url);
    let text = fs::read_to_string(dst.path().join(".git/config")).expect("config");
    assert!(!text.contains("ghu_"));
    assert!(!text.contains("x-access-token"));
    assert!(!text.contains("secretfixture"));
}

#[test]
fn file_url_push_updates_other_repo() {
    let dest = tempfile::tempdir().expect("dest");
    let src = tempfile::tempdir().expect("src");
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false)
        .bare(true)
        .initial_head("main");
    drop(git2::Repository::init_opts(dest.path(), &opts).expect("bare"));
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    src_repo
        .remote("origin", &file_url(dest.path()))
        .expect("remote");
    drop(src_repo);
    let (tx, rx) = std::sync::mpsc::channel();
    let (remote, dst) =
        push_current_branch_with_progress(src.path(), None, Some(&tx), None).expect("push");
    drop(rx);
    assert_eq!(remote, "origin");
    assert_eq!(dst, "refs/heads/main");
    let dest_repo = git2::Repository::open(dest.path()).expect("open dest");
    let dest_oid = dest_repo
        .refname_to_id("refs/heads/main")
        .expect("dest main");
    let src_oid = open_repository(src.path())
        .expect("src")
        .refname_to_id("refs/heads/main")
        .expect("src main");
    assert_eq!(dest_oid, src_oid);
}

#[test]
fn push_detached_head_refuses() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    repo.remote("origin", "file:///tmp/git-manager-no-push")
        .expect("remote");
    let tip = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.set_head_detached(tip.id()).expect("detach");
    drop(tip);
    drop(repo);
    let err = push_current_branch(tmp.path(), None).expect_err("detached");
    assert!(err.message().contains("detached"));
}

#[test]
fn push_progress_fraction_and_copy() {
    assert_eq!(
        push_progress_fraction(PushProgress {
            current: 0,
            total: 0
        }),
        0.0
    );
    assert_eq!(
        push_progress_fraction(PushProgress {
            current: 1,
            total: 4
        }),
        0.25
    );
    assert_eq!(
        push_progress_copy(PushProgress {
            current: 0,
            total: 0
        }),
        "Pushing…"
    );
    assert_eq!(
        push_progress_copy(PushProgress {
            current: 2,
            total: 5
        }),
        "Pushing 2/5"
    );
    assert_eq!(
        push_progress_button_copy(PushProgress {
            current: 0,
            total: 0
        }),
        "Pushing…"
    );
    assert_eq!(
        push_progress_button_copy(PushProgress {
            current: 1,
            total: 10
        }),
        "Pushing 1 / 10"
    );
}

#[test]
fn ensure_local_git_identity_is_noop_when_signature_exists() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    ensure_local_git_identity(tmp.path(), "Other", "other@example.test").expect("ensure");
    let repo = open_repository(tmp.path()).expect("open");
    let cfg = repo.config().expect("cfg");
    let local = cfg.open_level(git2::ConfigLevel::Local).expect("local");
    assert_eq!(local.get_string("user.name").expect("name"), "M1 Tester");
}

#[test]
fn ensure_local_git_identity_writes_when_signature_missing() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    let repo = open_repository(tmp.path()).expect("open");
    if repo.signature().is_ok() {
        return;
    }
    drop(repo);
    ensure_local_git_identity(tmp.path(), "Stash Tester", "stash@example.test").expect("ensure");
    let repo = open_repository(tmp.path()).expect("open");
    repo.signature().expect("signature");
    let cfg = repo.config().expect("cfg");
    let local = cfg.open_level(git2::ConfigLevel::Local).expect("local");
    assert_eq!(local.get_string("user.name").expect("name"), "Stash Tester");
    assert_eq!(
        local.get_string("user.email").expect("email"),
        "stash@example.test"
    );
}

#[test]
fn git_identity_ready_requires_name_and_email() {
    assert!(!git_identity_ready("", "a@b.test"));
    assert!(!git_identity_ready("Ada", ""));
    assert!(!git_identity_ready("Ada", "not-an-email"));
    assert!(!git_identity_ready("Ada", "@b.test"));
    assert!(!git_identity_ready("Ada", "ada@"));
    assert!(!git_identity_ready("Ada", "ada@ example.test"));
    assert!(git_identity_ready(" Ada ", " ada@example.test "));
    assert_eq!(
        normalize_git_identity(" Ada ", " ada@example.test "),
        Some(("Ada".into(), "ada@example.test".into()))
    );
}

#[test]
fn init_repository_sets_local_identity_and_leaves_unborn() {
    let tmp = tempfile::tempdir().expect("temp");
    let global_before = git2::Config::find_global()
        .ok()
        .and_then(|path| git2::Config::open(&path).ok())
        .and_then(|cfg| cfg.get_string("user.name").ok());
    let opened = init_repository(tmp.path(), "S2 Init Tester", "s2@example.test").expect("init");
    assert_eq!(opened, tmp.path());
    assert!(tmp.path().join(".git").exists());
    let repo = git2::Repository::open(tmp.path()).expect("open");
    assert!(repo.head().is_err());
    let cfg = repo.config().expect("cfg");
    let local = cfg.open_level(git2::ConfigLevel::Local).expect("local");
    assert_eq!(
        local.get_string("user.name").expect("name"),
        "S2 Init Tester"
    );
    assert_eq!(
        local.get_string("user.email").expect("email"),
        "s2@example.test"
    );
    let global_after = git2::Config::find_global()
        .ok()
        .and_then(|path| git2::Config::open(&path).ok())
        .and_then(|cfg| cfg.get_string("user.name").ok());
    assert_eq!(global_before, global_after);
}

#[test]
fn init_repository_refuses_existing_and_bad_identity() {
    let tmp = tempfile::tempdir().expect("temp");
    init_repository(tmp.path(), "Ada", "ada@example.test").expect("first");
    let err = init_repository(tmp.path(), "Ada", "ada@example.test").expect_err("exists");
    assert!(err.message().contains("already"));
    let empty = tempfile::tempdir().expect("empty");
    assert!(init_repository(empty.path(), "", "ada@example.test").is_err());
    let file = tempfile::NamedTempFile::new().expect("file");
    assert!(init_repository(file.path(), "Ada", "ada@example.test").is_err());
}

#[test]
fn discard_unstaged_restores_modified_tracked() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head_bytes = blob_at_head(&repo, "note.txt");
    let index_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    discard_unstaged(tmp.path(), Path::new("note.txt")).expect("discard");
    let restored = std::fs::read(tmp.path().join("note.txt")).expect("read");
    assert_eq!(restored, head_bytes);
    let repo = open_repository(tmp.path()).expect("reopen");
    let after_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    assert_eq!(after_id, index_id);
    drop(repo);
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
}

#[test]
fn discard_unstaged_keeps_staged_blob() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "staged\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let repo = open_repository(tmp.path()).expect("open");
    let staged_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    let staged_bytes = repo.find_blob(staged_id).expect("blob").content().to_vec();
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "extra\n").expect("unstaged edit");
    discard_unstaged(tmp.path(), Path::new("note.txt")).expect("discard");
    let repo = open_repository(tmp.path()).expect("reopen");
    let after_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    assert_eq!(after_id, staged_id);
    drop(repo);
    let worktree = std::fs::read(tmp.path().join("note.txt")).expect("read");
    assert_eq!(worktree, staged_bytes);
}

#[test]
fn discard_unstaged_restores_deleted() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head_bytes = blob_at_head(&repo, "note.txt");
    drop(repo);
    std::fs::remove_file(tmp.path().join("note.txt")).expect("delete");
    discard_unstaged(tmp.path(), Path::new("note.txt")).expect("discard");
    let restored = std::fs::read(tmp.path().join("note.txt")).expect("read");
    assert_eq!(restored, head_bytes);
}

#[test]
fn discard_unstaged_untracked_and_refuses_git_dir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    let extra = tmp.path().join("extra.txt");
    std::fs::write(&extra, "new\n").expect("untracked");
    discard_unstaged(tmp.path(), Path::new("extra.txt")).expect("delete untracked");
    assert!(!extra.exists());
    discard_unstaged(tmp.path(), Path::new("extra.txt")).expect("missing ok");
    assert!(discard_unstaged(tmp.path(), Path::new(".git")).is_err());
    let config = tmp.path().join(".git").join("config");
    assert!(config.is_file());
    assert!(discard_unstaged(tmp.path(), Path::new(".git/config")).is_err());
    assert!(config.is_file());
}

#[test]
fn discard_unstaged_refuses_conflicted_path() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let before = std::fs::read(tmp.path().join("note.txt")).expect("before");
    let err = discard_unstaged(tmp.path(), Path::new("note.txt")).expect_err("conflicted");
    assert!(err.message().contains("conflict"));
    let after = std::fs::read(tmp.path().join("note.txt")).expect("after");
    assert_eq!(before, after);
    let repo = open_repository(tmp.path()).expect("reopen");
    let index = repo.index().expect("index");
    assert!(index.has_conflicts());
    assert!(index.conflict_get(Path::new("note.txt")).is_ok());
}

#[test]
fn discard_leaf_has_no_remote_fetch_or_commit_index() {
    const SRC: &str = include_str!("discard.rs");
    assert!(!SRC.contains("Remote"));
    assert!(!SRC.contains("fetch"));
    assert!(!SRC.contains("commit_index"));
}

#[test]
fn discard_unstaged_all_restores_modified_and_deletes_untracked() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    let head_bytes = blob_at_head(&repo, "note.txt");
    let index_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("modify");
    let extra = tmp.path().join("extra.txt");
    std::fs::write(&extra, "new\n").expect("untracked");
    let n = discard_unstaged_all(tmp.path()).expect("discard all");
    assert_eq!(n, 2);
    assert_eq!(
        std::fs::read(tmp.path().join("note.txt")).expect("read"),
        head_bytes
    );
    assert!(!extra.exists());
    let repo = open_repository(tmp.path()).expect("reopen");
    let after_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    assert_eq!(after_id, index_id);
    drop(repo);
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.unstaged.is_some()));
}

#[test]
fn discard_unstaged_all_keeps_staged_blob() {
    let tmp = tempfile::tempdir().expect("temp dir");
    drop(build_fixture(tmp.path()));
    std::fs::write(tmp.path().join("note.txt"), "staged\n").expect("modify");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let repo = open_repository(tmp.path()).expect("open");
    let staged_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    let staged_bytes = repo.find_blob(staged_id).expect("blob").content().to_vec();
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "extra\n").expect("unstaged edit");
    std::fs::write(tmp.path().join("other.txt"), "new\n").expect("untracked");
    let n = discard_unstaged_all(tmp.path()).expect("discard all");
    assert_eq!(n, 2);
    let repo = open_repository(tmp.path()).expect("reopen");
    let after_id = repo
        .index()
        .expect("index")
        .get_path(Path::new("note.txt"), 0)
        .expect("entry")
        .id;
    assert_eq!(after_id, staged_id);
    drop(repo);
    assert_eq!(
        std::fs::read(tmp.path().join("note.txt")).expect("read"),
        staged_bytes
    );
    assert!(!tmp.path().join("other.txt").exists());
    let status = load_status(tmp.path()).expect("status");
    assert!(status.entries.iter().any(|entry| {
        entry.path == "note.txt" && entry.staged.is_some() && entry.unstaged.is_none()
    }));
}

#[test]
fn discard_unstaged_all_skips_conflicted_and_clean() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let extra = tmp.path().join("extra.txt");
    std::fs::write(&extra, "new\n").expect("untracked");
    let before = std::fs::read(tmp.path().join("note.txt")).expect("before");
    let n = discard_unstaged_all(tmp.path()).expect("discard all");
    assert_eq!(n, 1);
    assert!(!extra.exists());
    assert_eq!(
        std::fs::read(tmp.path().join("note.txt")).expect("after"),
        before
    );
    let repo = open_repository(tmp.path()).expect("reopen");
    let index = repo.index().expect("index");
    assert!(index.has_conflicts());
    assert!(index.conflict_get(Path::new("note.txt")).is_ok());
    drop(index);
    drop(repo);
    let clean = tempfile::tempdir().expect("clean");
    drop(build_fixture(clean.path()));
    assert_eq!(discard_unstaged_all(clean.path()).expect("clean"), 0);
}

fn twenty_five_lines() -> String {
    (1..=25).map(|i| format!("line{i}\n")).collect()
}

fn two_hunk_worktree() -> String {
    let mut lines: Vec<String> = (1..=25).map(|i| format!("line{i}")).collect();
    lines[1] = "edit-a".into();
    lines[19] = "edit-b".into();
    lines.join("\n") + "\n"
}

fn setup_two_hunk_unstaged(dir: &Path) {
    let repo = build_fixture(dir);
    set_identity(&repo);
    drop(repo);
    std::fs::write(dir.join("note.txt"), twenty_five_lines()).expect("write");
    stage_path(dir, Path::new("note.txt")).expect("stage");
    commit_index(dir, "twenty-five").expect("commit");
    std::fs::write(dir.join("note.txt"), two_hunk_worktree()).expect("edit");
}

fn index_blob_text(dir: &Path, path: &str) -> String {
    let repo = open_repository(dir).expect("open");
    let id = repo
        .index()
        .expect("index")
        .get_path(Path::new(path), 0)
        .expect("entry")
        .id;
    let bytes = repo.find_blob(id).expect("blob").content().to_vec();
    String::from_utf8(bytes).expect("utf-8")
}

fn index_oid(dir: &Path, path: &str) -> git2::Oid {
    open_repository(dir)
        .expect("open")
        .index()
        .expect("index")
        .get_path(Path::new(path), 0)
        .expect("entry")
        .id
}

#[test]
fn hunk_diff_uses_zero_context() {
    const SRC: &str = include_str!("hunk.rs");
    assert!(SRC.contains("context_lines(0)"));
    assert!(SRC.contains("interhunk_lines(0)"));
    assert!(!SRC.contains("context_lines(3)"));
}

#[test]
fn list_hunks_two_text_and_binary() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_two_hunk_unstaged(tmp.path());
    let listed = list_hunks(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged).expect("list");
    assert!(!listed.binary);
    assert_eq!(listed.hunks.len(), 2);
    assert!(listed.hunks[0].old_start < listed.hunks[1].old_start);
    std::fs::write(tmp.path().join("nul.bin"), NUL_BIN_BYTES).expect("nul");
    let binary =
        list_hunks(tmp.path(), Path::new("nul.bin"), StatusSide::Unstaged).expect("binary list");
    assert!(binary.binary);
    assert!(binary.hunks.is_empty());
    assert!(stage_hunk(tmp.path(), Path::new("nul.bin"), 0).is_err());
    assert!(unstage_hunk(tmp.path(), Path::new("nul.bin"), 0).is_err());
    assert!(discard_hunk(tmp.path(), Path::new("nul.bin"), 0).is_err());
}

#[test]
fn stage_hunk_first_leaves_second_unstaged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_two_hunk_unstaged(tmp.path());
    stage_hunk(tmp.path(), Path::new("note.txt"), 0).expect("stage hunk 0");
    let index = index_blob_text(tmp.path(), "note.txt");
    assert!(index.contains("edit-a"));
    assert!(!index.contains("edit-b"));
    assert!(index.contains("line20"));
    let worktree = std::fs::read_to_string(tmp.path().join("note.txt")).expect("worktree");
    assert!(worktree.contains("edit-a"));
    assert!(worktree.contains("edit-b"));
    let status = load_status(tmp.path()).expect("status");
    let entry = status
        .entries
        .iter()
        .find(|entry| entry.path == "note.txt")
        .expect("note.txt");
    assert!(entry.unstaged.is_some());
}

#[test]
fn unstage_hunk_returns_one_keeps_other_staged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_two_hunk_unstaged(tmp.path());
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage file");
    unstage_hunk(tmp.path(), Path::new("note.txt"), 0).expect("unstage hunk 0");
    let index = index_blob_text(tmp.path(), "note.txt");
    assert!(!index.contains("edit-a"));
    assert!(index.contains("edit-b"));
    let worktree = std::fs::read_to_string(tmp.path().join("note.txt")).expect("worktree");
    assert!(worktree.contains("edit-a"));
    assert!(worktree.contains("edit-b"));
    let staged = list_hunks(tmp.path(), Path::new("note.txt"), StatusSide::Staged).expect("staged");
    let unstaged =
        list_hunks(tmp.path(), Path::new("note.txt"), StatusSide::Unstaged).expect("unstaged");
    assert_eq!(staged.hunks.len(), 1);
    assert_eq!(unstaged.hunks.len(), 1);
}

#[test]
fn discard_hunk_first_keeps_second_and_index() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_two_hunk_unstaged(tmp.path());
    let before = index_oid(tmp.path(), "note.txt");
    discard_hunk(tmp.path(), Path::new("note.txt"), 0).expect("discard hunk 0");
    let worktree = std::fs::read_to_string(tmp.path().join("note.txt")).expect("worktree");
    assert!(!worktree.contains("edit-a"));
    assert!(worktree.contains("line2\n"));
    assert!(worktree.contains("edit-b"));
    assert_eq!(index_oid(tmp.path(), "note.txt"), before);
}

fn setup_nearby_hunk_unstaged(dir: &Path) {
    let repo = build_fixture(dir);
    set_identity(&repo);
    drop(repo);
    let path = dir.join("near.txt");
    std::fs::write(&path, "keep-a\norig-a\nkeep-mid\norig-b\nkeep-z\n").expect("base");
    stage_path(dir, Path::new("near.txt")).expect("stage");
    commit_index(dir, "nearby").expect("commit");
    std::fs::write(&path, "keep-a\nedit-a\nkeep-mid\nedit-b\nkeep-z\n").expect("edit");
}

#[test]
fn nearby_edits_are_separate_hunks() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_nearby_hunk_unstaged(tmp.path());
    let listed = list_hunks(tmp.path(), Path::new("near.txt"), StatusSide::Unstaged).expect("list");
    assert_eq!(
        listed.hunks.len(),
        2,
        "U0 must not merge edits across keep-mid"
    );
}

#[test]
fn stage_nearby_first_hunk_does_not_stage_file() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_nearby_hunk_unstaged(tmp.path());
    stage_hunk(tmp.path(), Path::new("near.txt"), 0).expect("stage hunk 0");
    let index = index_blob_text(tmp.path(), "near.txt");
    assert!(index.contains("edit-a"));
    assert!(!index.contains("edit-b"));
    assert!(index.contains("orig-b"));
    let worktree = std::fs::read_to_string(tmp.path().join("near.txt")).expect("worktree");
    assert!(worktree.contains("edit-b"));
    let status = load_status(tmp.path()).expect("status");
    let entry = status
        .entries
        .iter()
        .find(|entry| entry.path == "near.txt")
        .expect("near.txt");
    assert!(entry.unstaged.is_some());
    assert!(entry.staged.is_some());
}

#[test]
fn discard_nearby_first_hunk_keeps_second() {
    let tmp = tempfile::tempdir().expect("temp dir");
    setup_nearby_hunk_unstaged(tmp.path());
    discard_hunk(tmp.path(), Path::new("near.txt"), 0).expect("discard hunk 0");
    let worktree = std::fs::read_to_string(tmp.path().join("near.txt")).expect("worktree");
    assert!(!worktree.contains("edit-a"));
    assert!(worktree.contains("orig-a"));
    assert!(worktree.contains("edit-b"));
}

#[test]
fn hunk_verbs_refuse_conflicted_and_missing() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let before = std::fs::read(tmp.path().join("note.txt")).expect("before");
    let file = Path::new("note.txt");
    let list_err = list_hunks(tmp.path(), file, StatusSide::Unstaged).expect_err("list");
    assert!(list_err.message().contains("conflict"));
    let stage_err = stage_hunk(tmp.path(), file, 0).expect_err("stage");
    assert!(stage_err.message().contains("conflict"));
    let unstage_err = unstage_hunk(tmp.path(), file, 0).expect_err("unstage");
    assert!(unstage_err.message().contains("conflict"));
    let discard_err = discard_hunk(tmp.path(), file, 0).expect_err("discard");
    assert!(discard_err.message().contains("conflict"));
    let after = std::fs::read(tmp.path().join("note.txt")).expect("after");
    assert_eq!(before, after);
    let repo = open_repository(tmp.path()).expect("reopen");
    let index = repo.index().expect("index");
    assert!(index.has_conflicts());
    assert!(index.conflict_get(Path::new("note.txt")).is_ok());
    drop(index);
    drop(repo);
    let missing = Path::new("missing.txt");
    assert!(list_hunks(tmp.path(), missing, StatusSide::Unstaged).is_err());
    assert!(stage_hunk(tmp.path(), missing, 0).is_err());
    assert!(unstage_hunk(tmp.path(), missing, 0).is_err());
    assert!(discard_hunk(tmp.path(), missing, 0).is_err());
}

#[test]
fn hunk_leaf_has_no_remote_fetch_or_commit_index() {
    const SRC: &str = include_str!("hunk.rs");
    assert!(!SRC.contains("Remote"));
    assert!(!SRC.contains("fetch"));
    assert!(!SRC.contains("commit_index"));
}

fn dirty_tracked_and_untracked(dir: &Path) {
    std::fs::write(dir.join("note.txt"), "changed\n").expect("modify");
    std::fs::write(dir.join("extra.txt"), "untracked\n").expect("untracked");
}

fn head_shorthand(dir: &Path) -> String {
    open_repository(dir)
        .expect("open")
        .head()
        .expect("head")
        .shorthand()
        .expect("branch")
        .to_string()
}

#[test]
fn stash_save_requires_staged_leaves_untracked() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    let before_branch = head_shorthand(tmp.path());
    assert!(list_stashes(tmp.path()).expect("list").is_empty());
    dirty_tracked_and_untracked(tmp.path());
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    let oid = stash_save(tmp.path(), "shelf work").expect("save");
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
    assert!(tmp.path().join("extra.txt").is_file());
    let listed = list_stashes(tmp.path()).expect("list after");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].index, 0);
    assert_eq!(listed[0].id, oid);
    assert!(!listed[0].message.is_empty());
    assert!(listed[0].paths.iter().any(|path| path == "note.txt"));
    assert!(!listed[0].paths.iter().any(|path| path == "extra.txt"));
    assert_eq!(head_shorthand(tmp.path()), before_branch);
    assert_eq!(before_branch, "main");
}

#[test]
fn stash_save_leaves_other_unstaged_tracked() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("other.txt"), "keep\n").expect("other");
    stage_path(tmp.path(), Path::new("other.txt")).expect("stage other");
    commit_index(tmp.path(), "add other").expect("commit other");
    std::fs::write(tmp.path().join("other.txt"), "dirty\n").expect("dirty other");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage note");
    stash_save(tmp.path(), "").expect("stash note");
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
    let other = status
        .entries
        .iter()
        .find(|entry| entry.path == "other.txt")
        .expect("other still dirty");
    assert!(other.unstaged.is_some());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("other.txt")).expect("read"),
        "dirty\n"
    );
    let listed = list_stashes(tmp.path()).expect("list");
    assert!(listed[0].paths.iter().any(|path| path == "note.txt"));
    assert!(!listed[0].paths.iter().any(|path| path == "other.txt"));
    let sides = load_stash_file_sides(tmp.path(), 0, "note.txt").expect("sides");
    assert_eq!(sides.new_text.as_deref(), Some("changed\n"));
}

#[test]
fn stash_save_path_leaves_other_staged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("keep.txt"), "keep-staged\n").expect("keep");
    stage_path(tmp.path(), Path::new("keep.txt")).expect("stage keep");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage note");
    stash_save_path(tmp.path(), Path::new("note.txt"), "one file").expect("stash path");
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
    let keep = status
        .entries
        .iter()
        .find(|entry| entry.path == "keep.txt")
        .expect("keep still staged");
    assert!(keep.staged.is_some());
    let listed = list_stashes(tmp.path()).expect("list");
    assert!(listed[0].paths.iter().any(|path| path == "note.txt"));
    assert!(!listed[0].paths.iter().any(|path| path == "keep.txt"));
}

#[test]
fn stash_save_path_unstaged_leaves_other_staged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("keep.txt"), "keep-staged\n").expect("keep");
    stage_path(tmp.path(), Path::new("keep.txt")).expect("stage keep");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stash_save_path(tmp.path(), Path::new("note.txt"), "").expect("stash unstaged");
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
    let keep = status
        .entries
        .iter()
        .find(|entry| entry.path == "keep.txt")
        .expect("keep still staged");
    assert!(keep.staged.is_some());
}

#[test]
fn stash_save_paths_one_stash_leaves_other_staged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("keep.txt"), "keep-staged\n").expect("keep");
    stage_path(tmp.path(), Path::new("keep.txt")).expect("stage keep");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    std::fs::write(tmp.path().join("extra.txt"), "extra\n").expect("extra");
    stash_save_paths(
        tmp.path(),
        &[Path::new("note.txt"), Path::new("extra.txt")],
        "two files",
    )
    .expect("stash paths");
    let status = load_status(tmp.path()).expect("status");
    assert!(!status.entries.iter().any(|entry| entry.path == "note.txt"));
    assert!(!status.entries.iter().any(|entry| entry.path == "extra.txt"));
    let keep = status
        .entries
        .iter()
        .find(|entry| entry.path == "keep.txt")
        .expect("keep still staged");
    assert!(keep.staged.is_some());
    let listed = list_stashes(tmp.path()).expect("list");
    assert_eq!(listed.len(), 1);
    assert!(listed[0].paths.iter().any(|path| path == "note.txt"));
    assert!(listed[0].paths.iter().any(|path| path == "extra.txt"));
    assert!(!listed[0].paths.iter().any(|path| path == "keep.txt"));
}

#[test]
fn stash_pop_restores_and_drop_shortens() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    dirty_tracked_and_untracked(tmp.path());
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "first").expect("save");
    assert!(tmp.path().join("extra.txt").is_file());
    stash_pop(tmp.path(), 0).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("note"),
        "changed\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("extra.txt")).expect("extra"),
        "untracked\n"
    );
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage again");
    stash_save(tmp.path(), "again").expect("save again");
    dirty_tracked_and_untracked(tmp.path());
    std::fs::write(tmp.path().join("note.txt"), "second\n").expect("second edit");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage second");
    stash_save(tmp.path(), "second").expect("save second");
    assert_eq!(list_stashes(tmp.path()).expect("two").len(), 2);
    stash_drop(tmp.path(), 0).expect("drop latest");
    assert_eq!(list_stashes(tmp.path()).expect("one").len(), 1);
    stash_drop(tmp.path(), 0).expect("drop last");
    assert!(list_stashes(tmp.path()).expect("empty").is_empty());
    let err = stash_pop(tmp.path(), 0).expect_err("empty pop");
    assert!(err.message().contains("stash"));
}

#[test]
fn suggested_keep_prefers_newer() {
    assert_eq!(suggested_keep(10, 5), KeepSide::Stashed);
    assert_eq!(suggested_keep(5, 10), KeepSide::Current);
    assert_eq!(suggested_keep(7, 7), KeepSide::Current);
}

#[test]
fn inspect_stash_pop_marks_identical_and_diverge() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    let after_stash = inspect_stash_pop(tmp.path(), 0).expect("inspect after stash");
    assert_eq!(after_stash.paths.len(), 1);
    assert_eq!(after_stash.paths[0].kind, StashPathKind::Head);
    assert!(after_stash.diverges().is_empty());
    assert_eq!(
        inspect_stash_path(tmp.path(), 0, "note.txt").expect("one path"),
        StashPathKind::Head
    );
    assert!(after_stash.needs_resolution());
    assert_eq!(after_stash.resolution_count(), 1);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("same");
    let same = inspect_stash_pop(tmp.path(), 0).expect("inspect identical");
    assert_eq!(same.paths.len(), 1);
    assert_eq!(same.paths[0].kind, StashPathKind::Identical);
    assert!(same.diverges().is_empty());
    std::fs::write(tmp.path().join("note.txt"), "newer\n").expect("newer");
    let diverge = inspect_stash_pop(tmp.path(), 0).expect("inspect diverge");
    assert!(matches!(
        diverge.paths[0].kind,
        StashPathKind::Diverge {
            suggested: KeepSide::Current,
            ..
        }
    ));
}

#[test]
fn keep_side_for_path_maps_bulk_rule() {
    let diverge = StashPathKind::Diverge {
        suggested: KeepSide::Current,
        stash_unix: 1,
        worktree_unix: 2,
        stash_size: 1,
        worktree_size: 2,
    };
    assert_eq!(
        keep_side_for_path(&diverge, StashKeepAll::Current),
        KeepSide::Current
    );
    assert_eq!(
        keep_side_for_path(&diverge, StashKeepAll::Stashed),
        KeepSide::Stashed
    );
    assert_eq!(
        keep_side_for_path(&diverge, StashKeepAll::Newest),
        KeepSide::Current
    );
    assert_eq!(
        keep_side_for_path(&StashPathKind::Head, StashKeepAll::Current),
        KeepSide::Current
    );
    assert_eq!(
        keep_side_for_path(&StashPathKind::Apply, StashKeepAll::Current),
        KeepSide::Stashed
    );
}

#[test]
fn stash_pop_resolved_keep_current_leaves_newer() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    std::fs::write(tmp.path().join("note.txt"), "newer\n").expect("newer");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    let map = resolutions_from_keep_all(&preview, StashKeepAll::Newest);
    stash_pop_resolved(tmp.path(), 0, &map).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("read"),
        "newer\n"
    );
    assert!(list_stashes(tmp.path()).expect("empty").is_empty());
}

#[test]
fn stash_pop_resolved_keep_stashed_overwrites() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    std::fs::write(tmp.path().join("note.txt"), "newer\n").expect("newer");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    let map = resolutions_from_keep_all(&preview, StashKeepAll::Stashed);
    stash_pop_resolved(tmp.path(), 0, &map).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("read"),
        "changed\n"
    );
}

#[test]
fn stash_pop_resolved_writes_missing_and_skips_identical() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("gone.txt"), "from-stash\n").expect("gone");
    stage_path(tmp.path(), Path::new("gone.txt")).expect("stage gone");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage note");
    stash_save(tmp.path(), "wip").expect("stash");
    std::fs::remove_file(tmp.path().join("gone.txt")).ok();
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("same");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    let gone = preview
        .paths
        .iter()
        .find(|path| path.path == "gone.txt")
        .expect("gone");
    assert_eq!(gone.kind, StashPathKind::Apply);
    let note = preview
        .paths
        .iter()
        .find(|path| path.path == "note.txt")
        .expect("note");
    assert_eq!(note.kind, StashPathKind::Identical);
    stash_pop_resolved(tmp.path(), 0, &std::collections::HashMap::new()).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("gone.txt")).expect("gone back"),
        "from-stash\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("note"),
        "changed\n"
    );
}

#[test]
fn stash_pop_resolved_head_does_not_overwrite_without_rule() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    let head = std::fs::read_to_string(tmp.path().join("note.txt")).expect("head");
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    assert_eq!(preview.paths[0].kind, StashPathKind::Head);
    stash_pop_resolved(tmp.path(), 0, &std::collections::HashMap::new()).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("kept"),
        head
    );
}

#[test]
fn stash_pop_resolved_head_writes_when_keep_stashed() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    let map = resolutions_from_keep_all(&preview, StashKeepAll::Stashed);
    stash_pop_resolved(tmp.path(), 0, &map).expect("pop");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("restored"),
        "changed\n"
    );
}

#[test]
fn inspect_stash_pop_dir_peers_matching_head_are_apply() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::create_dir_all(tmp.path().join("src")).expect("dir");
    std::fs::write(tmp.path().join("src/a.rs"), "fn a() {}\n").expect("a");
    std::fs::write(tmp.path().join("src/b.rs"), "fn b() {}\n").expect("b");
    stage_path(tmp.path(), Path::new("src/a.rs")).expect("stage a");
    stage_path(tmp.path(), Path::new("src/b.rs")).expect("stage b");
    stash_save(tmp.path(), "src pair").expect("stash");
    let preview = inspect_stash_pop(tmp.path(), 0).expect("inspect");
    assert!(preview.diverges().is_empty());
    assert!(preview
        .paths
        .iter()
        .all(|path| path.kind == StashPathKind::Apply));
    let n = unstash_all(tmp.path(), StashKeepAll::Newest).expect("unstash");
    assert_eq!(n, 1);
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("src/a.rs")).expect("a"),
        "fn a() {}\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("src/b.rs")).expect("b"),
        "fn b() {}\n"
    );
}

#[test]
fn unstash_path_drops_tracked_change_from_list() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("other.txt"), "keep\n").expect("other");
    stage_path(tmp.path(), Path::new("other.txt")).expect("stage other");
    commit_index(tmp.path(), "add other").expect("commit other");
    std::fs::write(tmp.path().join("note.txt"), "stashed-note\n").expect("note");
    std::fs::write(tmp.path().join("other.txt"), "stashed-other\n").expect("other dirty");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage note");
    stage_path(tmp.path(), Path::new("other.txt")).expect("stage other");
    stash_save(tmp.path(), "pair").expect("stash");
    unstash_path(tmp.path(), 0, "note.txt", KeepSide::Stashed).expect("unstash note");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("note"),
        "stashed-note\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("other.txt")).expect("other"),
        "keep\n"
    );
    let listed = list_stashes(tmp.path()).expect("remaining");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].paths, vec!["other.txt".to_string()]);
    let status = load_status(tmp.path()).expect("status");
    assert!(status.entries.iter().any(|entry| entry.path == "note.txt"));
    assert!(!status.entries.iter().any(|entry| entry.path == "other.txt"));
}

#[test]
fn unstash_path_keep_current_drops_tracked_from_list() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("other.txt"), "keep\n").expect("other");
    stage_path(tmp.path(), Path::new("other.txt")).expect("stage other");
    commit_index(tmp.path(), "add other").expect("commit other");
    std::fs::write(tmp.path().join("note.txt"), "stashed-note\n").expect("note");
    std::fs::write(tmp.path().join("other.txt"), "stashed-other\n").expect("other dirty");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage note");
    stage_path(tmp.path(), Path::new("other.txt")).expect("stage other");
    stash_save(tmp.path(), "pair").expect("stash");
    std::fs::write(tmp.path().join("note.txt"), "latest-note\n").expect("latest");
    unstash_path(tmp.path(), 0, "note.txt", KeepSide::Current).expect("keep latest");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("note"),
        "latest-note\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("other.txt")).expect("other"),
        "keep\n"
    );
    let listed = list_stashes(tmp.path()).expect("remaining");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].paths, vec!["other.txt".to_string()]);
    let status = load_status(tmp.path()).expect("status");
    assert!(status.entries.iter().any(|entry| entry.path == "note.txt"));
    assert!(!status.entries.iter().any(|entry| entry.path == "other.txt"));
}

#[test]
fn unstash_path_keeps_sibling_stash_blobs() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::create_dir_all(tmp.path().join("src")).expect("dir");
    std::fs::write(tmp.path().join("src/a.rs"), "fn a() {}\n").expect("a");
    std::fs::write(tmp.path().join("src/b.rs"), "fn b() {}\n").expect("b");
    stage_path(tmp.path(), Path::new("src/a.rs")).expect("stage a");
    stage_path(tmp.path(), Path::new("src/b.rs")).expect("stage b");
    stash_save(tmp.path(), "src pair").expect("stash");
    unstash_path(tmp.path(), 0, "src/a.rs", KeepSide::Stashed).expect("unstash a");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("src/a.rs")).expect("a"),
        "fn a() {}\n"
    );
    let listed = list_stashes(tmp.path()).expect("remaining");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].paths, vec!["src/b.rs".to_string()]);
    assert!(!tmp.path().join("src/b.rs").is_file());
}

#[test]
fn stash_drop_path_keeps_sibling_without_writing() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::create_dir_all(tmp.path().join("src")).expect("dir");
    std::fs::write(tmp.path().join("src/a.rs"), "fn a() {}\n").expect("a");
    std::fs::write(tmp.path().join("src/b.rs"), "fn b() {}\n").expect("b");
    stage_path(tmp.path(), Path::new("src/a.rs")).expect("stage a");
    stage_path(tmp.path(), Path::new("src/b.rs")).expect("stage b");
    stash_save(tmp.path(), "src pair").expect("stash");
    assert!(!tmp.path().join("src/a.rs").is_file());
    stash_drop_path(tmp.path(), 0, "src/a.rs").expect("drop a");
    assert!(!tmp.path().join("src/a.rs").is_file());
    let listed = list_stashes(tmp.path()).expect("remaining");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].paths, vec!["src/b.rs".to_string()]);
    assert!(!tmp.path().join("src/b.rs").is_file());
}

#[test]
fn stash_drop_path_last_file_drops_stash() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    stash_drop_path(tmp.path(), 0, "note.txt").expect("drop");
    assert!(list_stashes(tmp.path()).expect("empty").is_empty());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("head"),
        "three\n"
    );
}

#[test]
fn stash_drop_path_has_no_write_stash_blob() {
    const STASH: &str = include_str!("stash.rs");
    let start = STASH
        .find("pub fn stash_drop_path")
        .expect("stash_drop_path");
    let body = &STASH[start..start + 900];
    assert!(body.contains("drop_stash_path_in_repo"));
    assert!(body.contains("invalid path"));
    assert!(!body.contains("write_stash_blob"));
    assert!(!body.contains("fetch_remote"));
}

#[test]
fn unstash_path_rewrites_older_stash_index() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("one.txt"), "first\n").expect("one");
    stage_path(tmp.path(), Path::new("one.txt")).expect("stage one");
    stash_save(tmp.path(), "one").expect("stash one");
    std::fs::write(tmp.path().join("two.txt"), "second\n").expect("two");
    stage_path(tmp.path(), Path::new("two.txt")).expect("stage two");
    stash_save(tmp.path(), "two").expect("stash two");
    unstash_path(tmp.path(), 1, "one.txt", KeepSide::Stashed).expect("unstash older");
    let listed = list_stashes(tmp.path()).expect("newer remains");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].paths, vec!["two.txt".to_string()]);
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("one.txt")).expect("one"),
        "first\n"
    );
    assert!(!tmp.path().join("two.txt").is_file());
}

#[test]
fn unstash_path_last_file_drops_stash() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    unstash_path(tmp.path(), 0, "note.txt", KeepSide::Stashed).expect("unstash");
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("note.txt")).expect("note"),
        "changed\n"
    );
    assert!(list_stashes(tmp.path()).expect("empty").is_empty());
}

#[test]
fn unstash_path_refuses_git_dir() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    let err = unstash_path(tmp.path(), 0, ".git/config", KeepSide::Stashed).expect_err("git dir");
    assert!(err.message().contains("invalid") || err.message().contains("git"));
    assert_eq!(list_stashes(tmp.path()).expect("kept").len(), 1);
}

#[test]
fn unstash_path_has_no_fetch_or_commit_index() {
    const STASH: &str = include_str!("stash.rs");
    let start = STASH
        .find("fn unstash_path_locked")
        .expect("unstash_path_locked");
    let body = &STASH[start..start + 2800];
    assert!(body.contains("write_stash_blob"));
    assert!(body.contains("tree_set_path"));
    assert!(body.contains("tree_entry_spec"));
    assert!(body.contains("invalid path"));
    assert!(!body.contains("fetch_remote"));
    assert!(!body.contains("commit_index"));
    assert!(!body.contains("git2::Remote"));
}

#[test]
fn unstash_all_pops_every_stash_newest_first() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("one.txt"), "first\n").expect("one");
    stage_path(tmp.path(), Path::new("one.txt")).expect("stage one");
    stash_save(tmp.path(), "one").expect("stash one");
    std::fs::write(tmp.path().join("two.txt"), "second\n").expect("two");
    stage_path(tmp.path(), Path::new("two.txt")).expect("stage two");
    stash_save(tmp.path(), "two").expect("stash two");
    assert_eq!(list_stashes(tmp.path()).expect("two").len(), 2);
    assert!(!tmp.path().join("one.txt").is_file());
    assert!(!tmp.path().join("two.txt").is_file());
    let n = unstash_all(tmp.path(), StashKeepAll::Newest).expect("unstash all");
    assert_eq!(n, 2);
    assert!(list_stashes(tmp.path()).expect("empty").is_empty());
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("one.txt")).expect("one"),
        "first\n"
    );
    assert_eq!(
        std::fs::read_to_string(tmp.path().join("two.txt")).expect("two"),
        "second\n"
    );
}

#[test]
fn load_stash_vs_worktree_sides_is_stashed_then_latest() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("note.txt"), "changed\n").expect("note");
    stage_path(tmp.path(), Path::new("note.txt")).expect("stage");
    stash_save(tmp.path(), "wip").expect("stash");
    std::fs::write(tmp.path().join("note.txt"), "newer\n").expect("newer");
    let sides = load_stash_vs_worktree_sides(tmp.path(), 0, "note.txt").expect("sides");
    assert_eq!(sides.old_text.as_deref(), Some("changed\n"));
    assert_eq!(sides.new_text.as_deref(), Some("newer\n"));
    assert!(!sides.binary);
}

#[test]
fn stash_save_refuses_conflicted_index() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    let ours = repo.blob(b"ours\n").expect("ours blob");
    let theirs = repo.blob(b"theirs\n").expect("theirs blob");
    let base = repo.blob(b"base\n").expect("base blob");
    let mut index = repo.index().expect("index");
    index
        .add(&conflict_index_entry(b"note.txt", base, 1))
        .expect("stage 1");
    index
        .add(&conflict_index_entry(b"note.txt", ours, 2))
        .expect("stage 2");
    index
        .add(&conflict_index_entry(b"note.txt", theirs, 3))
        .expect("stage 3");
    index.write().expect("write index");
    assert!(index.has_conflicts());
    drop(index);
    drop(repo);
    let err = stash_save(tmp.path(), "nope").expect_err("conflicted");
    assert!(err.message().contains("conflict"));
    assert!(list_stashes(tmp.path()).expect("no stash").is_empty());
}

#[test]
fn stash_save_refuses_nothing_staged() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    dirty_tracked_and_untracked(tmp.path());
    let err = stash_save(tmp.path(), "nope").expect_err("unstaged");
    assert!(err.message().contains("staged"));
    assert!(list_stashes(tmp.path()).expect("no stash").is_empty());
}

#[test]
fn stash_leaf_has_no_remote_fetch_or_commit_index() {
    const SRC: &str = include_str!("stash.rs");
    assert!(!SRC.contains("Remote"));
    assert!(!SRC.contains("fetch"));
    assert!(!SRC.contains("commit_index"));
    assert!(!SRC.contains("set_head"));
}

#[test]
fn t19_soft_undo_keeps_index_and_worktree() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    stage_path(tmp.path(), Path::new("extra.txt")).expect("stage");
    let repo = open_repository(tmp.path()).expect("open");
    let parent = repo.head().expect("head").peel_to_commit().expect("commit");
    let parent_id = parent.id();
    let grandparent = parent.parent(0).expect("grandparent").id();
    drop(parent);
    drop(repo);
    commit_index(
        tmp.path(),
        &format_commit_message("add extra", "why we added it"),
    )
    .expect("commit");
    let readiness = classify_push_readiness(tmp.path()).expect("readiness");
    assert!(
        matches!(readiness, PushReadiness::NoUpstream { .. }),
        "{readiness:?}"
    );

    let preview = load_soft_undo_preview(tmp.path()).expect("preview");
    assert_eq!(preview.subject, "add extra");
    assert_eq!(preview.body, "why we added it");
    assert!(preview.paths.iter().any(|path| path == "extra.txt"));
    assert!(preview.conflicting_paths.is_empty());
    assert!(!preview.short_id.is_empty());

    let undone = soft_undo_last_commit(tmp.path()).expect("undo");
    assert_eq!(undone.subject, "add extra");
    assert_eq!(undone.body, "why we added it");

    let repo = open_repository(tmp.path()).expect("reopen");
    let head = repo.head().expect("head").peel_to_commit().expect("head");
    assert_eq!(head.id(), parent_id);
    assert_eq!(head.parent(0).expect("parent").id(), grandparent);
    let reflog = repo.reflog("HEAD").expect("reflog");
    let last = reflog.get(0).expect("reflog entry");
    assert!(last.message().filter(|msg| !msg.is_empty()).is_some());
    drop(head);
    drop(repo);

    let status = load_status(tmp.path()).expect("status");
    let extra = status
        .entries
        .iter()
        .find(|entry| entry.path == "extra.txt")
        .expect("extra staged");
    assert_eq!(extra.staged, Some(StatusKind::Added));
    assert_eq!(extra.unstaged, None);
    assert_eq!(
        fs::read(tmp.path().join("extra.txt")).expect("worktree"),
        b"new\n"
    );
    assert!(list_stashes(tmp.path()).expect("stashes").is_empty());
}

#[test]
fn soft_undo_stashes_overlapping_uncommitted_edits() {
    let tmp = tempfile::tempdir().expect("temp dir");
    let repo = build_fixture(tmp.path());
    set_identity(&repo);
    drop(repo);
    std::fs::write(tmp.path().join("extra.txt"), "new\n").expect("untracked");
    stage_path(tmp.path(), Path::new("extra.txt")).expect("stage");
    commit_index(tmp.path(), "add extra").expect("commit");
    std::fs::write(tmp.path().join("extra.txt"), "later\n").expect("dirty extra");
    std::fs::write(tmp.path().join("other.txt"), "keep\n").expect("other");

    let preview = load_soft_undo_preview(tmp.path()).expect("preview");
    assert_eq!(preview.conflicting_paths, vec!["extra.txt".to_string()]);
    assert!(preview.paths.iter().any(|path| path == "extra.txt"));

    let undone = soft_undo_last_commit(tmp.path()).expect("undo");
    assert_eq!(undone.conflicting_paths, vec!["extra.txt".to_string()]);

    let status = load_status(tmp.path()).expect("status");
    let extra = status
        .entries
        .iter()
        .find(|entry| entry.path == "extra.txt")
        .expect("extra staged");
    assert_eq!(extra.staged, Some(StatusKind::Added));
    assert_eq!(extra.unstaged, None);
    assert_eq!(
        fs::read(tmp.path().join("extra.txt")).expect("worktree"),
        b"new\n"
    );
    let other = status
        .entries
        .iter()
        .find(|entry| entry.path == "other.txt")
        .expect("other stays");
    assert_eq!(other.unstaged, Some(StatusKind::Untracked));
    assert_eq!(
        fs::read(tmp.path().join("other.txt")).expect("other bytes"),
        b"keep\n"
    );

    let listed = list_stashes(tmp.path()).expect("stashes");
    assert_eq!(listed.len(), 1);
    assert!(listed[0].message.contains("Undo last commit"));
    assert!(listed[0].paths.iter().any(|path| path == "extra.txt"));
    assert!(!listed[0].paths.iter().any(|path| path == "other.txt"));
    let sides = load_stash_file_sides(tmp.path(), 0, "extra.txt").expect("stash sides");
    assert_eq!(sides.new_text.as_deref(), Some("later\n"));
}

#[test]
fn tip_unpublished_from_readiness_is_ahead_or_no_upstream() {
    let head = CommitTip {
        id: "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa".into(),
        subject: "tip".into(),
    };
    let upstream = CommitTip {
        id: "bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb".into(),
        subject: "up".into(),
    };
    assert!(tip_unpublished_from_readiness(&PushReadiness::Ahead {
        head: head.clone(),
        upstream: upstream.clone(),
    }));
    assert!(tip_unpublished_from_readiness(&PushReadiness::NoUpstream {
        head: head.clone(),
    }));
    assert!(!tip_unpublished_from_readiness(&PushReadiness::Even {
        head: head.clone(),
        upstream: upstream.clone(),
    }));
    assert!(!tip_unpublished_from_readiness(&PushReadiness::Behind {
        head: head.clone(),
        upstream: upstream.clone(),
    }));
    assert!(!tip_unpublished_from_readiness(&PushReadiness::Diverged {
        head,
        upstream,
    }));
}

#[test]
fn t20_soft_undo_refuses_published_and_invalid_head() {
    let unborn = tempfile::tempdir().expect("unborn");
    drop(init_repo(unborn.path()));
    let err = soft_undo_last_commit(unborn.path()).expect_err("unborn");
    assert!(err.message().contains("unborn"), "{}", err.message());

    let detached = tempfile::tempdir().expect("detached");
    let repo = build_fixture(detached.path());
    let tip = repo.head().expect("head").peel_to_commit().expect("commit");
    repo.set_head_detached(tip.id()).expect("detach");
    drop(tip);
    drop(repo);
    let err = soft_undo_last_commit(detached.path()).expect_err("detached");
    assert!(err.message().contains("detached"), "{}", err.message());

    let root = tempfile::tempdir().expect("root");
    let repo = init_repo(root.path());
    set_identity(&repo);
    write_commit(&repo, &FIXTURE_OLDEST_FIRST[0], None);
    drop(repo);
    let err = soft_undo_last_commit(root.path()).expect_err("root");
    assert!(err.message().contains("parent"), "{}", err.message());

    let (_origin, _parent, dest) = clone_fixture();
    let even = classify_push_readiness(&dest).expect("even");
    assert!(matches!(even, PushReadiness::Even { .. }), "{even:?}");
    let err = soft_undo_last_commit(&dest).expect_err("even");
    assert!(
        err.message().contains("published") || err.message().contains("upstream"),
        "{}",
        err.message()
    );

    let (origin_b, _parent_b, dest_b) = clone_fixture();
    extra_commit(origin_b.path(), "origin behind", "behind\n", 1_800_001_000);
    fetch_remote(&dest_b, "origin", None).expect("fetch behind");
    let behind = classify_push_readiness(&dest_b).expect("behind");
    assert!(matches!(behind, PushReadiness::Behind { .. }), "{behind:?}");
    let err = soft_undo_last_commit(&dest_b).expect_err("behind");
    assert!(
        err.message().contains("published") || err.message().contains("upstream"),
        "{}",
        err.message()
    );

    let (origin_d, _parent_d, dest_d) = clone_fixture();
    extra_commit(&dest_d, "local diverge", "diverge-local\n", 1_800_001_060);
    extra_commit(
        origin_d.path(),
        "origin diverge",
        "diverge-origin\n",
        1_800_001_120,
    );
    fetch_remote(&dest_d, "origin", None).expect("fetch diverge");
    let diverged = classify_push_readiness(&dest_d).expect("diverged");
    assert!(
        matches!(diverged, PushReadiness::Diverged { .. }),
        "{diverged:?}"
    );
    let err = soft_undo_last_commit(&dest_d).expect_err("diverged");
    assert!(
        err.message().contains("published") || err.message().contains("upstream"),
        "{}",
        err.message()
    );

    let merge = tempfile::tempdir().expect("merge");
    drop(two_file_merge_conflict(merge.path()));
    let err = soft_undo_last_commit(merge.path()).expect_err("merge");
    assert!(err.message().contains("merge"), "{}", err.message());
}

#[test]
fn t21_soft_undo_allows_ahead() {
    let (_origin, _parent, dest) = clone_fixture();
    let parent_id = open_repository(&dest)
        .expect("open")
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    extra_commit(&dest, "local ahead", "ahead\n", 1_800_001_180);
    let ahead = classify_push_readiness(&dest).expect("ahead");
    assert!(matches!(ahead, PushReadiness::Ahead { .. }), "{ahead:?}");

    soft_undo_last_commit(&dest).expect("undo ahead");

    let repo = open_repository(&dest).expect("reopen");
    let head = repo.head().expect("head").peel_to_commit().expect("commit");
    assert_eq!(head.id(), parent_id);
}

#[test]
fn t22_reset_leaf_is_not_restore_hard() {
    const RESET: &str = include_str!("reset.rs");
    const RESTORE: &str = include_str!("restore.rs");
    assert!(!RESET.contains("Hard"));
    assert!(!RESET.contains("restore_branch"));
    assert!(!RESET.contains("Remote"));
    assert!(!RESET.contains("fetch"));
    assert!(!RESET.contains("commit_index"));
    assert!(!RESET.contains("set_head"));
    assert!(RESET.contains("stash_save_paths"));
    assert!(RESTORE.contains("ResetType::Hard"));
}

#[test]
fn commit_workdir_file_adds_only_that_file() {
    let tmp = tempfile::TempDir::new().expect("tmp");
    let repo = init_repo(tmp.path());
    write_commit(&repo, &FIXTURE_OLDEST_FIRST[0], None);
    {
        let mut cfg = repo.config().expect("config");
        cfg.set_str("user.name", "Ada").expect("name");
        cfg.set_str("user.email", "ada@example.test")
            .expect("email");
    }
    fs::write(tmp.path().join("extra.txt"), "keep staged\n").expect("extra");
    stage_path(tmp.path(), Path::new("extra.txt")).expect("stage");
    fs::write(tmp.path().join("LICENSE"), "MIT\n").expect("license");
    assert!(
        commit_workdir_file(tmp.path(), Path::new("LICENSE"), "Add LICENSE")
            .expect("commit")
            .is_some()
    );
    assert!(
        commit_workdir_file(tmp.path(), Path::new("LICENSE"), "Add LICENSE")
            .expect("second")
            .is_none()
    );
    let repo = open_repository(tmp.path()).expect("reopen");
    let commit = repo.head().expect("head").peel_to_commit().expect("tip");
    let tree = commit.tree().expect("tree");
    assert!(tree.get_name("LICENSE").is_some());
    assert!(tree.get_name("note.txt").is_some());
    assert!(tree.get_name("extra.txt").is_none());
    let status = load_status(tmp.path()).expect("status");
    assert!(status.entries.iter().any(|entry| {
        entry.path == "extra.txt" && entry.staged.is_some() && entry.unstaged.is_none()
    }));
}

/// Local HTTP host that answers every request with 401 Basic and records
/// each request head. Loopback only.
fn auth_wall() -> (String, std::sync::Arc<std::sync::Mutex<Vec<String>>>) {
    use std::io::{Read, Write};
    let listener = std::net::TcpListener::bind("127.0.0.1:0").expect("bind");
    let port = listener.local_addr().expect("addr").port();
    let seen = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let log = seen.clone();
    std::thread::spawn(move || {
        for stream in listener.incoming().take(8) {
            let Ok(mut stream) = stream else { break };
            let mut head = Vec::new();
            let mut byte = [0_u8; 1];
            while !head.ends_with(b"\r\n\r\n") && stream.read(&mut byte).unwrap_or(0) == 1 {
                head.push(byte[0]);
                if head.len() > 8192 {
                    break;
                }
            }
            log.lock()
                .expect("log")
                .push(String::from_utf8_lossy(&head).into_owned());
            let _ = stream.write_all(
                b"HTTP/1.1 401 Unauthorized\r\n\
WWW-Authenticate: Basic realm=\"x\"\r\n\
Content-Length: 0\r\n\
Connection: close\r\n\
\r\n",
            );
        }
    });
    (format!("http://127.0.0.1:{port}/acme/app.git"), seen)
}

#[test]
fn anon_clone_from_file_url_needs_no_credentials() {
    let src = tempfile::tempdir().expect("src");
    let parent = tempfile::tempdir().expect("parent");
    let src_repo = build_fixture(src.path());
    set_identity(&src_repo);
    drop(src_repo);
    let dest = parent.path().join("app");
    clone_public_anonymous(&file_url(src.path()), &dest, None, None).expect("clone");
    assert!(dest.join(".git").exists());
    let remotes = list_remotes(&dest).expect("remotes");
    assert!(!remotes[0].url.contains('@'), "{}", remotes[0].url);
}

#[test]
fn anon_clone_refuses_credentials_on_401() {
    let (url, seen) = auth_wall();
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let err = clone_public_anonymous(&url, &dest, None, None).expect_err("401 must fail");
    assert_eq!(err.code(), git2::ErrorCode::Auth, "{err}");
    assert!(err.message().contains(ANON_CLONE_REFUSED), "{err}");
    let seen = seen.lock().expect("seen");
    assert_eq!(seen.len(), 1, "one request, no retry with credentials");
}

#[test]
fn anon_clone_sends_no_authorization_header() {
    let (url, seen) = auth_wall();
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let _ = clone_public_anonymous(&url, &dest, None, None);
    let seen = seen.lock().expect("seen");
    assert!(!seen.is_empty());
    for head in seen.iter() {
        assert!(
            !head.to_ascii_lowercase().contains("\nauthorization:"),
            "{head}"
        );
    }
}

#[test]
fn anon_clone_private_fails_without_leftover_dir() {
    let (url, _seen) = auth_wall();
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let started = std::time::Instant::now();
    assert!(clone_public_anonymous(&url, &dest, None, None).is_err());
    assert!(!dest.exists(), "no half-made repo");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(10),
        "no prompt wait"
    );
}

#[test]
fn private_after_check_fails_clean() {
    let (url, seen) = auth_wall();
    let parent = tempfile::tempdir().expect("parent");
    let dest = parent.path().join("app");
    let err = clone_public_anonymous(&url, &dest, None, None).expect_err("401 at clone");
    assert!(
        crate::github::clone_refused_as_not_public(err.message()),
        "{err}"
    );
    assert_eq!(
        crate::github::clone_lines_error_copy(&[1], crate::github::CloneLineProblem::NotPublic)
            .as_deref(),
        Some("Line 1 can't be found or isn't public.")
    );
    assert!(!dest.exists(), "no leftover dir");
    let seen = seen.lock().expect("seen");
    assert!(seen
        .iter()
        .all(|head| !head.to_ascii_lowercase().contains("\nauthorization:")));
}

/// A bare remote and a fixture repo whose `origin` points at it.
fn repo_with_bare_origin() -> (tempfile::TempDir, tempfile::TempDir) {
    let bare = tempfile::tempdir().expect("bare");
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false)
        .bare(true)
        .initial_head("main");
    drop(git2::Repository::init_opts(bare.path(), &opts).expect("bare"));
    let work = tempfile::tempdir().expect("work");
    let repo = build_fixture(work.path());
    set_identity(&repo);
    repo.remote("origin", &file_url(bare.path()))
        .expect("remote");
    (bare, work)
}

fn write_rel(dir: &Path, rel: &str, body: &str) {
    let abs = dir.join(rel);
    std::fs::create_dir_all(abs.parent().expect("parent")).expect("dir");
    std::fs::write(abs, body).expect("write");
}

fn bare_main_has(bare: &Path, rel: &str) -> bool {
    let repo = git2::Repository::open_bare(bare).expect("open bare");
    let tree = repo
        .find_reference("refs/heads/main")
        .expect("main")
        .peel_to_tree()
        .expect("tree");
    tree.get_path(Path::new(rel)).is_ok()
}

#[test]
fn mgr_data_is_staged_committed_and_pushed() {
    let (bare, work) = repo_with_bare_origin();
    let dir = work.path();
    crate::worktree::mgr_track::flip(dir).expect("tracking");
    write_rel(dir, ".git-mgr/data/about.json", "{\"about\":\"x\"}\n");
    stage_path(dir, Path::new(".git-mgr/data/about.json")).expect("stage");
    let status = load_status(dir).expect("status");
    assert!(status.entries.iter().any(|entry| {
        entry.path == ".git-mgr/data/about.json" && entry.staged == Some(StatusKind::Added)
    }));
    commit_index(dir, "chore: about").expect("commit");
    assert!(load_status(dir).expect("clean").is_clean());
    push_current_branch(dir, None).expect("push");
    assert!(bare_main_has(bare.path(), ".git-mgr/data/about.json"));
}

#[test]
fn internal_mgr_files_stay_out_of_status() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    for rel in [
        ".git-mgr/github/about.json",
        ".git-mgr/worklist/pins.json",
        ".git-mgr/library.json",
        ".git-mgr/data/icon.svg",
    ] {
        write_rel(dir, rel, "x\n");
    }
    let status = load_status(dir).expect("status");
    let paths: Vec<&str> = status.entries.iter().map(|e| e.path.as_str()).collect();
    assert!(
        paths.iter().all(|path| !path.starts_with(".git-mgr")),
        "tracking is off, so data stays out: {paths:?}"
    );
}

#[test]
fn generated_readme_is_not_in_status_or_stage_all() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    let readme = ".git-mgr/data/README.md";
    write_rel(
        dir,
        readme,
        &format!(
            "{}\n\n# Repository icon\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        ),
    );
    write_rel(dir, "new-file.txt", "user data\n");
    let status = load_status(dir).expect("status");
    assert!(
        status.entries.iter().all(|entry| entry.path != readme),
        "generated README appeared in status"
    );
    stage_unstaged(dir).expect("stage all");
    let repo = git2::Repository::open(dir).expect("repo");
    let index = repo.index().expect("index");
    assert!(
        index.get_path(Path::new(readme), 0).is_none(),
        "generated README was staged"
    );
    assert!(
        index.get_path(Path::new("new-file.txt"), 0).is_some(),
        "user file was not staged"
    );
}

#[test]
fn readme_status_keeps_user_owned_and_staged_files() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    crate::worktree::mgr_track::flip(dir).expect("tracking");
    let readme = ".git-mgr/data/README.md";
    write_rel(dir, readme, "user-owned README\n");
    assert!(load_status(dir)
        .expect("user-owned status")
        .entries
        .iter()
        .any(|entry| entry.path == readme));

    write_rel(
        dir,
        readme,
        &format!("{}\n", crate::worktree::data::REPO_ICON_README_BANNER_LINE),
    );
    stage_path(dir, Path::new(readme)).expect("stage explicitly");
    assert!(load_status(dir)
        .expect("staged status")
        .entries
        .iter()
        .any(|entry| entry.path == readme && entry.staged == Some(StatusKind::Added)));
    commit_index(dir, "add readme").expect("commit");
    write_rel(
        dir,
        readme,
        &format!(
            "{}\nchanged\n",
            crate::worktree::data::REPO_ICON_README_BANNER_LINE
        ),
    );
    assert!(load_status(dir)
        .expect("tracked status")
        .entries
        .iter()
        .any(|entry| entry.path == readme && entry.unstaged == Some(StatusKind::Modified)));
}

#[test]
fn ignored_generated_readme_stays_out_of_status() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    let readme = ".git-mgr/data/README.md";
    write_rel(dir, ".gitignore", ".git-mgr/\n");
    write_rel(
        dir,
        readme,
        &format!("{}\n", crate::worktree::data::REPO_ICON_README_BANNER_LINE),
    );
    assert!(load_status(dir)
        .expect("status")
        .entries
        .iter()
        .all(|entry| entry.path != readme));
}

#[cfg(unix)]
#[test]
fn generated_readme_symlink_remains_visible() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    write_rel(
        dir,
        "target.txt",
        &format!("{}\n", crate::worktree::data::REPO_ICON_README_BANNER_LINE),
    );
    std::fs::create_dir_all(dir.join(".git-mgr/data")).expect("data directory");
    std::os::unix::fs::symlink("../../target.txt", dir.join(".git-mgr/data/README.md"))
        .expect("symlink");
    crate::worktree::mgr_track::flip(dir).expect("tracking");
    assert!(
        load_status(dir)
            .expect("status")
            .entries
            .iter()
            .any(|entry| entry.path == ".git-mgr/data/README.md"),
        "user symlink was hidden"
    );
}

#[test]
fn conflicted_generated_readme_remains_visible() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    let readme = ".git-mgr/data/README.md";
    write_rel(
        dir,
        readme,
        &format!("{}\n", crate::worktree::data::REPO_ICON_README_BANNER_LINE),
    );
    let repo = git2::Repository::open(dir).expect("repo");
    let mut index = repo.index().expect("index");
    for (stage, body) in [(1, "base"), (2, "ours"), (3, "theirs")] {
        let id = repo.blob(body.as_bytes()).expect("blob");
        index
            .add(&conflict_index_entry(readme.as_bytes(), id, stage))
            .expect("conflict stage");
    }
    index.write().expect("write index");
    assert!(
        load_status(dir)
            .expect("status")
            .entries
            .iter()
            .any(|entry| entry.path == readme
                && (entry.staged == Some(StatusKind::Conflicted)
                    || entry.unstaged == Some(StatusKind::Conflicted))),
        "conflicted README was hidden"
    );
}

#[test]
fn mgr_data_tracked_despite_user_ignore() {
    let (bare, work) = repo_with_bare_origin();
    let dir = work.path();
    crate::worktree::mgr_track::flip(dir).expect("tracking");
    write_rel(dir, ".gitignore", ".git-mgr/\n*.svg\n");
    write_rel(dir, ".git-mgr/data/icon.svg", "<svg/>\n");
    write_rel(dir, ".git-mgr/github/about.json", "{}\n");
    let status = load_status(dir).expect("status");
    assert!(status.entries.iter().any(|entry| {
        entry.path == ".git-mgr/data/icon.svg" && entry.unstaged == Some(StatusKind::Untracked)
    }));
    assert!(status
        .entries
        .iter()
        .all(|entry| !entry.path.starts_with(".git-mgr/github")));
    stage_path(dir, Path::new(".git-mgr/data/icon.svg")).expect("stage");
    commit_index(dir, "chore: icon").expect("commit");
    push_current_branch(dir, None).expect("push");
    assert!(bare_main_has(bare.path(), ".git-mgr/data/icon.svg"));
}

#[test]
fn svg_conflict_is_keep_mine_or_theirs() {
    let (origin, _parent, dest) = clone_fixture();
    let rel = ".git-mgr/data/icon.svg";
    for (dir, side, time) in [
        (dest.clone(), "mine", 1_800_003_000),
        (origin.path().to_path_buf(), "theirs", 1_800_003_060),
    ] {
        let repo = open_repository(&dir).expect("repo");
        set_identity(&repo);
        let tip = repo
            .head()
            .expect("head")
            .peel_to_commit()
            .expect("commit")
            .id();
        let body = format!("<svg><title>{side}</title></svg>\n");
        commit_paths(
            &repo,
            &[(rel, body.as_str())],
            "icon",
            Some(tip),
            Some("HEAD"),
            time,
        );
    }
    fetch_remote(&dest, "origin", None).expect("fetch");
    assert_eq!(pull_upstream(&dest).expect("pull"), PullResult::Conflicts);
    let text = std::fs::read_to_string(dest.join(rel)).expect("icon");
    assert!(!text.contains("<<<<<<<"), "{text}");
    assert_eq!(text, "<svg><title>mine</title></svg>\n");
    assert!(
        load_conflict_sides(&dest, Path::new(rel))
            .expect("sides")
            .binary
    );
}

#[test]
fn unstaged_mgr_data_does_not_block_pull() {
    let (origin, _parent, dest) = clone_fixture();
    extra_commit(
        origin.path(),
        "origin ahead",
        "origin-ahead\n",
        1_800_003_300,
    );
    fetch_remote(&dest, "origin", None).expect("fetch");
    let rel = ".git-mgr/data/about.json";
    write_rel(&dest, rel, "{\"dirty\":true}\n");
    let pulled = pull_upstream(&dest);
    assert!(
        matches!(pulled, Ok(PullResult::FastForward)),
        "BUG-20: unstaged data must not block Pull: {pulled:?}"
    );
    assert_eq!(
        std::fs::read_to_string(dest.join(rel)).expect("kept"),
        "{\"dirty\":true}\n"
    );
}

#[test]
fn stage_mgr_data_reports_index_lock() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    crate::worktree::mgr_track::flip(dir).expect("tracking");
    let rel = ".git-mgr/data/about.json";
    write_rel(dir, rel, "{}\n");
    let lock = dir.join(".git/index.lock");
    std::fs::write(&lock, "").expect("lock");
    assert!(stage_path(dir, Path::new(rel)).is_err());
    assert_eq!(staged_blob(dir, rel), None, "no partial index");
    std::fs::remove_file(&lock).expect("unlock");
    stage_path(dir, Path::new(rel)).expect("stage");
    assert!(staged_blob(dir, rel).is_some());
}

/// One commit on HEAD of `dir` that writes `rel`.
fn commit_rel(dir: &Path, rel: &str, body: &str, time: i64) {
    let repo = open_repository(dir).expect("repo");
    set_identity(&repo);
    let tip = repo
        .head()
        .expect("head")
        .peel_to_commit()
        .expect("commit")
        .id();
    commit_paths(&repo, &[(rel, body)], "edit", Some(tip), Some("HEAD"), time);
    drop(repo);
    write_rel(dir, rel, body);
}

fn head_tree_has(dir: &Path, rel: &str) -> bool {
    let repo = open_repository(dir).expect("repo");
    let tree = repo.head().expect("head").peel_to_tree().expect("tree");
    tree.get_path(Path::new(rel)).is_ok()
}

/// (path, blob, mode, intent-to-add) for every stage-0 index entry.
fn index_rows(dir: &Path) -> Vec<(String, git2::Oid, u32, bool)> {
    let repo = open_repository(dir).expect("repo");
    let index = repo.index().expect("index");
    index
        .iter()
        .map(|entry| {
            (
                String::from_utf8(entry.path.clone()).expect("utf8"),
                entry.id,
                entry.mode,
                entry.flags_extended & (1 << 13) != 0,
            )
        })
        .collect()
}

#[test]
fn staged_set_never_overwrites_existing_recovery_backup() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    commit_rel(dir, "a.txt", "original\n", 1_800_004_000);
    write_rel(dir, "a.txt", "staged\n");
    stage_path(dir, Path::new("a.txt")).expect("stage");
    let repo = open_repository(dir).expect("repo");
    let original = std::fs::read(repo.path().join("index")).expect("index");
    let recovery = repo.path().join("git-manager/pull-index-backup");
    std::fs::create_dir_all(recovery.parent().expect("parent")).expect("dir");
    std::fs::write(&recovery, b"previous recovery").expect("previous recovery");
    let called = std::cell::Cell::new(false);
    let set = StagedSet::read(&repo).expect("staged set");
    let result = set.with_set_aside(&repo, || {
        called.set(true);
        Ok(())
    });
    assert!(result.is_err(), "existing recovery was overwritten");
    assert!(!called.get(), "operation ran despite existing recovery");
    assert_eq!(
        std::fs::read(&recovery).expect("recovery"),
        b"previous recovery"
    );
    assert_eq!(
        std::fs::read(repo.path().join("index")).expect("index"),
        original
    );
}

#[test]
fn staged_set_retains_index_backup_when_operation_fails() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    commit_rel(dir, "a.txt", "original\n", 1_800_004_000);
    write_rel(dir, "a.txt", "staged\n");
    stage_path(dir, Path::new("a.txt")).expect("stage");
    let repo = open_repository(dir).expect("repo");
    let original = std::fs::read(repo.path().join("index")).expect("index");
    let set = StagedSet::read(&repo).expect("staged set");
    let result: Result<(), git2::Error> = set.with_set_aside(&repo, || {
        Err(git2::Error::from_str("injected operation failure"))
    });
    let error = result.expect_err("operation must fail").to_string();
    assert!(
        error.contains("original index saved at"),
        "operation failure did not report the recovery copy: {error}"
    );
    assert_eq!(
        std::fs::read(repo.path().join("git-manager/pull-index-backup")).expect("recovery index"),
        original
    );
}

#[test]
fn staged_set_retains_index_backup_when_restore_fails() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    commit_rel(dir, "a.txt", "original\n", 1_800_004_000);
    write_rel(dir, "a.txt", "staged\n");
    stage_path(dir, Path::new("a.txt")).expect("stage");
    let repo = open_repository(dir).expect("repo");
    let original = std::fs::read(repo.path().join("index")).expect("index");
    let lock = repo.path().join("index.lock");
    let set = StagedSet::read(&repo).expect("staged set");
    let result: Result<(), git2::Error> = set.with_set_aside(&repo, || {
        std::fs::write(&lock, "another writer").expect("lock");
        Err(git2::Error::from_str("injected operation failure"))
    });
    let err = result.expect_err("operation must fail").to_string();
    assert!(
        err.contains("injected operation failure")
            && err.contains("could not restore staged index"),
        "both failures must be reported: {err}"
    );
    assert_eq!(
        std::fs::read(repo.path().join("git-manager/pull-index-backup")).expect("recovery index"),
        original,
        "recovery index must preserve the original bytes"
    );
    assert_eq!(
        std::fs::read_to_string(lock).expect("lock"),
        "another writer"
    );
}

#[test]
fn staged_set_round_trips_partial_rename_and_intent_to_add() {
    let (_bare, work) = repo_with_bare_origin();
    let dir = work.path();
    commit_rel(dir, "a.txt", "one\ntwo\n", 1_800_004_000);
    commit_rel(dir, "b.txt", "bee\n", 1_800_004_060);
    let repo = open_repository(dir).expect("repo");
    let mut index = repo.index().expect("index");
    index.read(true).expect("read");
    // Partial hunk: the index holds a version the worktree has moved past.
    write_rel(dir, "a.txt", "ONE\ntwo\nthree\n");
    let partial = repo.blob(b"ONE\ntwo\n").expect("blob");
    let mut a = index.get_path(Path::new("a.txt"), 0).expect("a");
    a.id = partial;
    index.add(&a).expect("partial");
    // Rename b.txt -> c.txt, staged.
    let mut c = index.get_path(Path::new("b.txt"), 0).expect("b");
    c.path = b"c.txt".to_vec();
    index.add(&c).expect("c");
    index.remove(Path::new("b.txt"), 0).expect("rm b");
    std::fs::rename(dir.join("b.txt"), dir.join("c.txt")).expect("mv");
    // Intent-to-add, like `git add -N d.txt`.
    write_rel(dir, "d.txt", "dee\n");
    let mut d = index.get_path(Path::new("c.txt"), 0).expect("c");
    d.path = b"d.txt".to_vec();
    d.id = repo.blob(b"").expect("empty");
    d.flags_extended = 1 << 13;
    index.add(&d).expect("ita");
    index.write().expect("write");
    let before = index_rows(dir);
    let bytes = |rel: &str| std::fs::read(dir.join(rel)).expect("bytes");
    let files = ["a.txt", "c.txt", "d.txt"].map(bytes);
    let head = repo
        .head()
        .expect("head")
        .peel_to_tree()
        .expect("tree")
        .id();
    let set = StagedSet::read(&repo).expect("read set");
    let inside = set
        .with_set_aside(&repo, || {
            let mut index = repo.index()?;
            index.read(true)?;
            index.write_tree()
        })
        .expect("aside");
    assert_eq!(inside, head, "set aside leaves HEAD's tree in the index");
    assert_eq!(index_rows(dir), before, "staged set restored exactly");
    assert!(
        !repo.path().join("git-manager/pull-index-backup").exists(),
        "successful operation left a recovery backup"
    );
    assert_eq!(["a.txt", "c.txt", "d.txt"].map(bytes), files);
}

#[test]
fn pull_merge_keeps_staged_mgr_data_out_of_the_commit() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "theirs.txt", "theirs\n", 1_800_004_100);
    commit_rel(&dest, "mine.txt", "mine\n", 1_800_004_160);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let rel = ".git-mgr/data/about.json";
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write_rel(&dest, rel, "{\"staged\":true}\n");
    stage_path(&dest, Path::new(rel)).expect("stage");
    let staged = staged_blob(&dest, rel).expect("staged");
    let pulled = pull_upstream(&dest);
    assert!(matches!(pulled, Ok(PullResult::Merged)), "{pulled:?}");
    assert!(head_tree_has(&dest, "theirs.txt"));
    assert!(
        !head_tree_has(&dest, rel),
        "the merge commit must not take staged data"
    );
    assert_eq!(staged_blob(&dest, rel), Some(staged), "still staged");
}

#[test]
fn pull_ff_keeps_staged_mgr_data_staged() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "theirs.txt", "theirs\n", 1_800_004_200);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let rel = ".git-mgr/data/about.json";
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write_rel(&dest, rel, "{\"staged\":true}\n");
    stage_path(&dest, Path::new(rel)).expect("stage");
    let staged = staged_blob(&dest, rel).expect("staged");
    let pulled = pull_upstream(&dest);
    assert!(matches!(pulled, Ok(PullResult::FastForward)), "{pulled:?}");
    assert!(head_tree_has(&dest, "theirs.txt"));
    assert_eq!(staged_blob(&dest, rel), Some(staged), "still staged");
}

#[test]
fn pull_refuses_staged_data_that_upstream_changed() {
    let (origin, _parent, dest) = clone_fixture();
    let rel = ".git-mgr/data/about.json";
    let other = ".git-mgr/data/notes.json";
    commit_rel(origin.path(), rel, "{\"theirs\":true}\n", 1_800_004_300);
    fetch_remote(&dest, "origin", None).expect("fetch");
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write_rel(&dest, rel, "{\"mine\":true}\n");
    write_rel(&dest, other, "{}\n");
    stage_path(&dest, Path::new(rel)).expect("stage");
    stage_path(&dest, Path::new(other)).expect("stage other");
    let staged = staged_blob(&dest, rel).expect("staged");
    let pulled = pull_upstream(&dest);
    let overlap = match &pulled {
        Err(PullError::StagedOverlap(overlap)) => overlap.paths().to_vec(),
        other => Vec::from([format!("{other:?}")]),
    };
    assert_eq!(
        overlap,
        [rel],
        "typed refusal names only the overlapping path"
    );
    let text = pulled.expect_err("refused").to_string();
    assert_eq!(text, format!("staged change overlaps upstream: {rel}"));
    assert_eq!(staged_blob(&dest, rel), Some(staged), "index untouched");
}

#[test]
fn conflicted_pull_restages_data_into_the_open_merge() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "shared.txt", "theirs\n", 1_800_004_400);
    commit_rel(&dest, "shared.txt", "mine\n", 1_800_004_460);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let rel = ".git-mgr/data/about.json";
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write_rel(&dest, rel, "{\"staged\":true}\n");
    stage_path(&dest, Path::new(rel)).expect("stage");
    let staged = staged_blob(&dest, rel).expect("staged");
    let pulled = pull_upstream(&dest);
    assert!(matches!(pulled, Ok(PullResult::Conflicts)), "{pulled:?}");
    let repo = open_repository(&dest).expect("repo");
    assert!(merge_head_oid(&repo).expect("merge head").is_some());
    let index = repo.index().expect("index");
    assert!(index.has_conflicts(), "the resolver gets the conflict");
    assert_eq!(staged_blob(&dest, rel), Some(staged), "staging preserved");
}

const MGR_CLONE: &str = ".git-mgr/data/clone.json";

fn head_commit(dir: &Path) -> (git2::Oid, String, usize) {
    let repo = open_repository(dir).expect("repo");
    let commit = repo.head().expect("head").peel_to_commit().expect("commit");
    (
        commit.id(),
        commit.message().unwrap_or_default().to_string(),
        commit.parent_count(),
    )
}

const CHOOSER_REL: &str = ".git-mgr/data/about.json";

/// Upstream changes `CHOOSER_REL`; this clone stages its own version.
fn chooser_fixture(merge: bool) -> (tempfile::TempDir, tempfile::TempDir, PathBuf, git2::Oid) {
    let (origin, parent, dest) = clone_fixture();
    commit_rel(
        origin.path(),
        CHOOSER_REL,
        "{\"theirs\":true}\n",
        1_800_005_000,
    );
    if merge {
        commit_rel(&dest, "mine.txt", "mine\n", 1_800_005_060);
    }
    fetch_remote(&dest, "origin", None).expect("fetch");
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    write_rel(&dest, CHOOSER_REL, "{\"mine\":true}\n");
    stage_path(&dest, Path::new(CHOOSER_REL)).expect("stage");
    let mine = staged_blob(&dest, CHOOSER_REL).expect("staged");
    (origin, parent, dest, mine)
}

fn head_blob(dir: &Path, rel: &str) -> Option<git2::Oid> {
    let repo = open_repository(dir).expect("repo");
    let tree = repo.head().expect("head").peel_to_tree().expect("tree");
    tree.get_path(Path::new(rel)).ok().map(|item| item.id())
}

fn choose(dir: &Path, choice: StagedChoice) -> Result<PullResult, PullError> {
    pull_with_choices(dir, &[(CHOOSER_REL.to_string(), choice)])
}

#[test]
fn staged_choice_holds_lock_between_pulls_and_restoration() {
    let (_origin, _parent, dest, mine) = chooser_fixture(false);
    let outcomes = std::rc::Rc::new(std::cell::RefCell::new(Vec::new()));
    let observed = outcomes.clone();
    let path = dest.clone();
    super::staged_choice::CHOOSER_LOCK_PROBE.with(|probe| {
        *probe.borrow_mut() = Some(Box::new(move || {
            let repo = open_repository(&path).unwrap();
            observed
                .borrow_mut()
                .push(super::repair_journal::lock_repair_operation(&repo).is_err());
        }));
    });
    let result = choose(&dest, StagedChoice::KeepMine);
    super::staged_choice::CHOOSER_LOCK_PROBE.with(|probe| *probe.borrow_mut() = None);
    assert_eq!(
        *outcomes.borrow(),
        [true, true],
        "repair must be excluded between chooser steps"
    );
    assert!(result.is_ok(), "{result:?}");
    assert_eq!(staged_blob(&dest, CHOOSER_REL), Some(mine));
    let repo = open_repository(&dest).unwrap();
    assert!(super::repair_journal::lock_repair_operation(&repo).is_ok());
}

#[test]
fn chooser_keep_mine_pulls_and_keeps_mine_staged() {
    let (_origin, _parent, dest, mine) = chooser_fixture(false);
    let pulled = choose(&dest, StagedChoice::KeepMine);
    assert!(matches!(pulled, Ok(PullResult::FastForward)), "{pulled:?}");
    let theirs = head_blob(&dest, CHOOSER_REL);
    assert!(theirs.is_some_and(|id| id != mine), "HEAD takes theirs");
    assert_eq!(
        staged_blob(&dest, CHOOSER_REL),
        Some(mine),
        "mine staged on top"
    );
    assert_eq!(
        fs::read_to_string(dest.join(CHOOSER_REL)).expect("read"),
        "{\"mine\":true}\n",
        "worktree keeps mine"
    );
}

#[test]
fn chooser_keep_mine_on_the_merge_path() {
    let (_origin, _parent, dest, mine) = chooser_fixture(true);
    let pulled = choose(&dest, StagedChoice::KeepMine);
    assert!(matches!(pulled, Ok(PullResult::Merged)), "{pulled:?}");
    assert!(head_tree_has(&dest, "mine.txt"));
    assert_ne!(
        head_blob(&dest, CHOOSER_REL),
        Some(mine),
        "the merge takes theirs"
    );
    assert!(head_tree_has(&dest, CHOOSER_REL), "the merge takes theirs");
    assert_eq!(
        staged_blob(&dest, CHOOSER_REL),
        Some(mine),
        "mine staged after the merge"
    );
}

#[test]
fn chooser_keep_mine_keeps_partial_worktree_bytes() {
    let (_origin, _parent, dest, mine) = chooser_fixture(false);
    write_rel(&dest, CHOOSER_REL, "{\"mine\":true,\"unstaged\":1}\n");
    let pulled = choose(&dest, StagedChoice::KeepMine);
    assert!(pulled.is_ok(), "{pulled:?}");
    assert_eq!(
        staged_blob(&dest, CHOOSER_REL),
        Some(mine),
        "staged blob exact"
    );
    assert_eq!(
        fs::read_to_string(dest.join(CHOOSER_REL)).expect("read"),
        "{\"mine\":true,\"unstaged\":1}\n",
        "unstaged bytes exact"
    );
}

#[test]
fn chooser_take_theirs_discards_mine() {
    let (_origin, _parent, dest, mine) = chooser_fixture(false);
    let pulled = choose(&dest, StagedChoice::TakeTheirs);
    assert!(matches!(pulled, Ok(PullResult::FastForward)), "{pulled:?}");
    let theirs = head_blob(&dest, CHOOSER_REL);
    assert_eq!(staged_blob(&dest, CHOOSER_REL), theirs, "index is theirs");
    assert_ne!(theirs, Some(mine));
    assert_eq!(
        fs::read_to_string(dest.join(CHOOSER_REL)).expect("read"),
        "{\"theirs\":true}\n",
        "worktree is theirs"
    );
}

#[test]
fn chooser_open_in_editor_writes_staged_conflict() {
    let (_origin, _parent, dest, _mine) = chooser_fixture(false);
    let pulled = choose(&dest, StagedChoice::OpenInEditor);
    assert!(matches!(pulled, Ok(PullResult::FastForward)), "{pulled:?}");
    let repo = open_repository(&dest).expect("repo");
    assert!(
        merge_head_oid(&repo).expect("merge head").is_none(),
        "no MERGE_HEAD"
    );
    assert!(
        repo.index().expect("index").has_conflicts(),
        "staged-only conflict"
    );
    let sides = load_conflict_sides(&dest, &dest.join(CHOOSER_REL)).expect("sides");
    assert_eq!(
        sides.ours.as_deref(),
        Some("{\"mine\":true}\n"),
        "stage 2 is mine"
    );
    assert_eq!(
        sides.theirs.as_deref(),
        Some("{\"theirs\":true}\n"),
        "stage 3 is theirs"
    );
    assert_eq!(sides.ancestor, None, "no base: HEAD lacked the file");
    let marker_text = sides
        .result
        .as_deref()
        .expect("worktree file has conflict markers");
    assert!(
        marker_text.contains("<<<<<<<")
            && marker_text.contains("=======")
            && marker_text.contains(">>>>>>>"),
        "OpenInEditor writes conflict markers for the full conflict resolver: {marker_text:?}"
    );
    assert_eq!(
        conflict_regions(marker_text).len(),
        1,
        "Conflict 1 of 1 is ready for Local / Pull / Use Both / Hunk selection / Stage resolution"
    );
    let hunks = conflict_keep_hunks(
        sides.ancestor.as_deref(),
        sides.ours.as_deref(),
        sides.theirs.as_deref(),
    );
    assert_eq!(hunks.len(), 1);
    let both = render_kept_hunks(
        sides.ancestor.as_deref(),
        &hunks,
        &[Some(ConflictRegionChoice::Both)],
    );
    assert!(
        both.text.contains("{\"mine\":true}") && both.text.contains("{\"theirs\":true}"),
        "Use Both combines Local and Pull hunks: {:?}",
        both.text
    );
    std::fs::write(dest.join(CHOOSER_REL), &both.text).expect("write resolved");
    stage_path(&dest, Path::new(CHOOSER_REL)).expect("stage");
    assert!(
        !open_repository(&dest)
            .expect("repo")
            .index()
            .expect("index")
            .has_conflicts(),
        "Stage resolution clears the index conflict"
    );
}

#[test]
fn chooser_unanswered_path_changes_nothing() {
    let (_origin, _parent, dest, mine) = chooser_fixture(false);
    let (before, _, _) = head_commit(&dest);
    let pulled = pull_with_choices(&dest, &[]);
    assert!(
        matches!(pulled, Err(PullError::StagedOverlap(_))),
        "{pulled:?}"
    );
    assert_eq!(head_commit(&dest).0, before, "nothing pulled");
    assert_eq!(
        staged_blob(&dest, CHOOSER_REL),
        Some(mine),
        "index untouched"
    );
}

#[test]
fn chooser_copy_uses_plain_words() {
    assert_eq!(
        [CHOOSER_MINE_LABEL, CHOOSER_THEIRS_LABEL],
        ["Your version", "GitHub version"]
    );
    assert_eq!(
        [
            CHOOSER_KEEP_MINE,
            CHOOSER_TAKE_THEIRS,
            CHOOSER_OPEN_IN_EDITOR
        ],
        ["Keep mine", "Take theirs", "Open in editor"]
    );
    let discarding: Vec<_> = [
        StagedChoice::KeepMine,
        StagedChoice::TakeTheirs,
        StagedChoice::OpenInEditor,
    ]
    .into_iter()
    .filter(|choice| choice.discards_mine())
    .collect();
    assert_eq!(
        discarding,
        [StagedChoice::TakeTheirs],
        "only Take theirs discards mine"
    );
    assert_eq!(
        take_theirs_warning(CHOOSER_REL),
        format!("Your staged version of {CHOOSER_REL} will be discarded.")
    );
    assert_eq!(
        chooser_heading(CHOOSER_REL),
        format!("{CHOOSER_REL} also changed on GitHub")
    );
}

#[test]
fn linked_pull_keeps_merge_with_resolved_clone_json() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(
        origin.path(),
        MGR_CLONE,
        "{\"source\":\"theirs\"}\n",
        1_800_005_100,
    );
    commit_rel(&dest, MGR_CLONE, "{\"source\":\"mine\"}\n", 1_800_005_160);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let pulled = pull_upstream(&dest);
    assert!(matches!(pulled, Ok(PullResult::Conflicts)), "{pulled:?}");
    write_rel(&dest, MGR_CLONE, "{\"source\":\"resolved\"}\n");
    crate::worktree::mgr_track::flip(&dest).expect("tracking");
    stage_path(&dest, Path::new(MGR_CLONE)).expect("resolve");
    let resolved = staged_blob(&dest, MGR_CLONE).expect("resolved");
    let again = pull_upstream(&dest);
    assert!(again.is_err(), "the open merge blocks Pull: {again:?}");
    let repo = open_repository(&dest).expect("repo");
    assert!(
        merge_head_oid(&repo).expect("merge head").is_some(),
        "MERGE_HEAD kept"
    );
    assert_eq!(
        staged_blob(&dest, MGR_CLONE),
        Some(resolved),
        "resolution kept"
    );
}

#[test]
fn linked_pull_refuses_detached_head() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(origin.path(), "theirs.txt", "theirs\n", 1_800_005_200);
    fetch_remote(&dest, "origin", None).expect("fetch");
    let repo = open_repository(&dest).expect("repo");
    let head = repo.head().expect("head").target().expect("oid");
    repo.set_head_detached(head).expect("detach");
    let pulled = pull_upstream(&dest);
    assert_eq!(
        pulled
            .as_ref()
            .map_err(|err| err.message().to_string())
            .err()
            .as_deref(),
        Some("detached HEAD"),
        "clear block: {pulled:?}"
    );
    assert_eq!(
        repo.head().expect("head").target(),
        Some(head),
        "nothing moved"
    );
}

#[test]
fn linked_pull_leaves_dirty_mgr_data_uncommitted() {
    let (origin, _parent, dest) = clone_fixture();
    commit_rel(&dest, CHOOSER_REL, "{\"v\":1}\n", 1_800_005_300);
    commit_rel(origin.path(), "theirs.txt", "theirs\n", 1_800_005_260);
    fetch_remote(&dest, "origin", None).expect("fetch");
    write_rel(&dest, CHOOSER_REL, "{\"v\":2}\n");
    let committed = head_blob(&dest, CHOOSER_REL);
    let pulled = pull_upstream(&dest);
    assert!(
        matches!(pulled, Ok(PullResult::Merged)),
        "BUG-20 goes ahead: {pulled:?}"
    );
    assert!(head_tree_has(&dest, "theirs.txt"));
    assert_eq!(
        head_blob(&dest, CHOOSER_REL),
        committed,
        "the merge lacks the edit"
    );
    assert_eq!(
        fs::read_to_string(dest.join(CHOOSER_REL)).expect("read"),
        "{\"v\":2}\n",
        "the edit stays in the worktree"
    );
}
