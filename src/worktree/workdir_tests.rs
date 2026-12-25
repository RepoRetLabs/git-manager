use super::*;
use std::collections::HashMap;
use std::os::unix::fs::{symlink, MetadataExt, PermissionsExt};

fn tree() -> tempfile::TempDir {
    let tmp = tempfile::tempdir().expect("temp");
    fs::create_dir_all(tmp.path().join(".git")).expect("git");
    fs::create_dir_all(tmp.path().join("src")).expect("src");
    fs::write(tmp.path().join("README.md"), "hi\n").expect("readme");
    fs::write(tmp.path().join("src/main.rs"), "fn main() {}\n").expect("main");
    tmp
}

#[test]
fn t1_open_repo_tab_is_files() {
    assert_eq!(open_repo_tab(false, false), RepoTab::Repository);
    assert_eq!(open_repo_tab(false, true), RepoTab::Repository);
    assert_eq!(open_repo_tab(true, false), RepoTab::Repository);
    assert_eq!(open_repo_tab(true, true), RepoTab::Repository);
}

#[test]
fn repo_tab_after_status_opens_github_for_a_new_conflict() {
    assert_eq!(
        repo_tab_after_status(true, false, true, RepoTab::Repository),
        RepoTab::Commits
    );
    assert_eq!(
        repo_tab_after_status(false, false, true, RepoTab::Repository),
        RepoTab::Commits
    );
    assert_eq!(
        repo_tab_after_status(true, false, false, RepoTab::Commits),
        RepoTab::Repository
    );
    assert_eq!(
        repo_tab_after_status(false, true, true, RepoTab::Repository),
        RepoTab::Repository
    );
    assert_eq!(
        repo_tab_after_status(false, true, true, RepoTab::History),
        RepoTab::History
    );
    assert_eq!(
        repo_tab_after_status(false, true, false, RepoTab::Commits),
        RepoTab::Commits
    );
}

#[test]
fn t2_live_repo_tab_keeps_current() {
    assert_eq!(
        live_repo_tab(RepoTab::Commits, false, false, true),
        RepoTab::Commits
    );
    assert_eq!(
        live_repo_tab(RepoTab::Repository, true, false, false),
        RepoTab::Repository
    );
    assert_eq!(
        live_repo_tab(RepoTab::Commits, true, true, true),
        RepoTab::Commits
    );
    assert_eq!(
        live_repo_tab(RepoTab::History, false, true, false),
        RepoTab::History
    );
    assert_eq!(
        live_repo_tab(RepoTab::History, false, false, true),
        RepoTab::History
    );
    assert_eq!(
        live_repo_tab(RepoTab::Repository, false, true, false),
        RepoTab::Repository
    );
}

#[test]
fn repo_view_isolates_other_worktree_only() {
    let a = PathBuf::from("/a");
    let b = PathBuf::from("/b");
    assert!(!repo_view_should_isolate(None, &a));
    assert!(!repo_view_should_isolate(Some(&a), &a));
    assert!(repo_view_should_isolate(Some(&a), &b));
    assert_eq!(repo_view_tab(None), RepoTab::Repository);
    assert_eq!(repo_view_default().tab, RepoTab::Repository);
    let stored = RepoView {
        tab: RepoTab::History,
        tree_file: Some(PathBuf::from("README.md")),
        ..RepoView::default()
    };
    assert_eq!(repo_view_tab(Some(&stored)), RepoTab::History);
    assert_eq!(stored.tree_file, Some(PathBuf::from("README.md")));
    assert_eq!(stored.editor_scroll, 0);
    assert!(!history_rows_needed(None));
    assert!(!history_rows_needed(Some(RepoTab::Repository)));
    assert!(history_rows_needed(Some(RepoTab::History)));
    assert!(!session_switch_rebuilds_library(true, false));
    assert!(session_switch_rebuilds_library(true, true));
    assert!(session_switch_rebuilds_library(false, false));
}

#[test]
fn scroll_place_roundtrips_top_mid_bottom() {
    assert_eq!(scroll_place(0.0, 100.0, 20.0), 0);
    assert_eq!(scroll_place(80.0, 100.0, 20.0), SCROLL_PLACE_MAX);
    assert_eq!(scroll_place(40.0, 100.0, 20.0), SCROLL_PLACE_MAX / 2);
    assert_eq!(scroll_value(0, 100.0, 20.0), 0.0);
    assert_eq!(scroll_value(SCROLL_PLACE_MAX, 100.0, 20.0), 80.0);
    assert!((scroll_value(SCROLL_PLACE_MAX / 2, 100.0, 20.0) - 40.0).abs() < 1e-9);
    assert_eq!(scroll_place(0.0, 10.0, 20.0), 0);
    assert_eq!(scroll_value(SCROLL_PLACE_MAX, 10.0, 20.0), 0.0);
}

#[test]
fn repo_switch_captures_and_restores_view() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("pub(crate) fn load_history")
        .expect("load_history");
    let rest = &WINDOW[start..];
    let end = rest
        .find("pub(crate) fn reload_history_scope")
        .unwrap_or(3500);
    let body = &rest[..end];
    assert!(body.contains("repo_view_should_isolate"));
    assert!(body.contains("capture_repo_view"));
    assert!(body.contains("reset_repo_view"));
    assert!(body.contains("restore_repo_view"));
    assert!(WINDOW.contains("fn capture_repo_view"));
    assert!(WINDOW.contains("fn reset_repo_view"));
    assert!(WINDOW.contains("fn restore_repo_view"));
    assert!(WINDOW.contains("queue_scroll_place"));
    assert!(WINDOW.contains("capture_scroll_place"));
    assert!(WINDOW.contains("repo_views"));
    assert!(WINDOW.contains("fn ensure_history_rows"));
    assert!(WINDOW.contains("session_switch_rebuilds_library"));
    assert!(WINDOW.contains("history_rows_needed"));
    assert!(WINDOW.contains("pending_status"));
    let reset = WINDOW.find("fn reset_repo_view").expect("reset_repo_view");
    let reset_body = &WINDOW[reset..reset + 1600];
    assert!(
        reset_body.contains("editor") && reset_body.contains("show_none"),
        "repo switch must drop the previous worktree buffer"
    );
    assert!(reset_body.contains("stash_review.replace(None)"));
    assert!(reset_body.contains("clear_stash_compare_chrome"));
    assert!(reset_body.contains("set_github_account_open"));
    assert!(reset_body.contains("set_stash_files_open"));
}

#[test]
fn t3_tab_labels_are_files_github_history() {
    assert_eq!(TAB_FILES, "Files");
    assert_eq!(TAB_GITHUB, "GitHub");
    assert_eq!(TAB_HISTORY, "History");
    assert_ne!(TAB_FILES, "Repository");
    assert_ne!(TAB_GITHUB, "Commits");
}

#[test]
fn t3b_ctrl_digits_map_files_github_history() {
    assert_eq!(repo_tab_for_ctrl_digit(1), Some(RepoTab::Repository));
    assert_eq!(repo_tab_for_ctrl_digit(2), Some(RepoTab::Commits));
    assert_eq!(repo_tab_for_ctrl_digit(3), Some(RepoTab::History));
    assert_eq!(repo_tab_for_ctrl_digit(0), None);
    assert_eq!(repo_tab_for_ctrl_digit(4), None);
    assert!(github_account_shortcut_opens(true));
    assert!(github_account_shortcut_opens(false));
}

#[test]
fn t3c_tab_shortcuts_are_bound() {
    const MAIN: &str = include_str!("../main.rs");
    assert!(MAIN.contains("win.show-files-tab"));
    assert!(MAIN.contains("<Control>1"));
    assert!(MAIN.contains("win.show-github-tab"));
    assert!(MAIN.contains("<Control>2"));
    assert!(MAIN.contains("win.show-history-tab"));
    assert!(MAIN.contains("<Control>3"));
    assert!(MAIN.contains("win.show-github-account"));
    assert!(MAIN.contains("<Control><Shift>g"));
    assert!(MAIN.contains("win.push"));
    assert!(MAIN.contains("<Control><Shift>p"));
    const CHROME: &str = include_str!("../app/chrome.rs");
    assert!(CHROME.contains("Files tab"));
    assert!(CHROME.contains("<Ctrl>1"));
    assert!(CHROME.contains("GitHub tab"));
    assert!(CHROME.contains("<Ctrl>2"));
    assert!(CHROME.contains("History tab"));
    assert!(CHROME.contains("<Ctrl>3"));
    assert!(CHROME.contains("Repository Management"));
    assert!(CHROME.contains("<Ctrl><Shift>g"));
    assert!(CHROME.contains("Pull / Push"));
    assert!(CHROME.contains("<Ctrl><Shift>p"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn activate_files_tab"));
    assert!(WINDOW.contains("fn activate_github_tab"));
    assert!(WINDOW.contains("fn activate_history_tab"));
    assert!(WINDOW.contains("fn activate_github_account"));
    assert!(WINDOW.contains("PendingLeave::ShowGithubTab"));
    assert!(WINDOW.contains("PendingLeave::ShowGithubAccount"));
    assert!(WINDOW.contains("github_account_shortcut_opens"));
}

#[test]
fn t4_jail_refuses_dotdot_absolute_and_git() {
    let tmp = tree();
    assert!(matches!(
        jail_abs(tmp.path(), Path::new("..")),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new("/tmp")),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new(".git")),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new(".git/config")),
        Err(WorkdirError::GitDir)
    ));
    assert!(jail_abs(tmp.path(), Path::new("README.md")).is_ok());
    assert!(jail_abs(tmp.path(), Path::new(".git-mgr")).is_ok());
    fs::create_dir_all(tmp.path().join(".git-mgr/data")).expect("data");
    assert!(jail_abs(tmp.path(), Path::new(".git-mgr/data")).is_ok());
    assert!(jail_abs(tmp.path(), Path::new(".git-mgr/data/icon.svg")).is_ok());
    assert!(matches!(
        jail_abs(tmp.path(), Path::new(".git-mgr/github/about.json")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new(".git-mgr/library.json")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new(".git-mgr/worklist/pins.json")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        jail_abs(tmp.path(), Path::new("src/.git-mgr/data/icon.svg")),
        Err(WorkdirError::AppDir)
    ));
    assert!(crate::worktree::mgr::is_mgr_rel(Path::new(".git-mgr")));
    assert!(crate::worktree::mgr::is_mgr_rel(Path::new(
        ".git-mgr/github/about.json"
    )));
    assert!(!crate::worktree::mgr::is_mgr_rel(Path::new("README.md")));
}

#[test]
fn dangling_symlink_is_not_an_open_path() {
    let tmp = tree();
    symlink(tmp.path().join("no-such-file"), tmp.path().join("dangling")).expect("dangling");
    assert!(
        matches!(
            jail_open_abs(tmp.path(), Path::new("dangling")),
            Err(WorkdirError::Outside)
        ),
        "a dangling symlink was handed out as a path"
    );
    let outside = tempfile::tempdir().expect("outside");
    fs::write(outside.path().join("secret"), "no\n").expect("secret");
    symlink(outside.path().join("secret"), tmp.path().join("leak")).expect("leak");
    assert!(
        matches!(
            jail_open_abs(tmp.path(), Path::new("leak")),
            Err(WorkdirError::Outside)
        ),
        "a symlink to a file outside the worktree was jailed"
    );
    symlink("README.md", tmp.path().join("inside")).expect("inside");
    let abs = jail_open_abs(tmp.path(), Path::new("inside")).expect("inside link");
    assert!(
        abs.ends_with("README.md"),
        "an inside symlink did not resolve inside the worktree"
    );
    assert!(
        matches!(
            jail_open_abs(tmp.path(), Path::new("missing.txt")),
            Err(WorkdirError::NotFound)
        ),
        "a missing file was handed out as an open path"
    );
    assert!(
        jail_abs(tmp.path(), Path::new("dangling")).is_ok(),
        "delete still names a dangling symlink"
    );
}

#[test]
fn t5_list_children_skips_git_and_sorts_dirs_first() {
    let tmp = tree();
    let kids = list_children(tmp.path(), Path::new("")).expect("list");
    assert!(kids.iter().all(|n| n.name != ".git"));
    fs::create_dir_all(tmp.path().join(".git-mgr/github")).expect("mgr");
    fs::write(tmp.path().join(".git-mgr/github/about.json"), "{}\n").expect("about");
    fs::write(tmp.path().join(".git-mgr/library.json"), "{}\n").expect("library");
    fs::create_dir_all(tmp.path().join(".git-mgr/worklist")).expect("worklist");
    fs::create_dir_all(tmp.path().join(".git-mgr/data")).expect("data");
    fs::write(tmp.path().join(".git-mgr/data/icon.svg"), "<svg/>").expect("icon");
    let kids = list_children(tmp.path(), Path::new("")).expect("list after mgr");
    assert!(kids.iter().any(|n| n.name == ".git-mgr" && n.is_dir));
    let mgr = list_children(tmp.path(), Path::new(".git-mgr")).expect("mgr kids");
    assert_eq!(mgr.len(), 1);
    assert_eq!(mgr[0].name, "data");
    assert!(mgr[0].is_dir);
    fs::write(tmp.path().join(".git-mgr/README.md"), "map\n").expect("mgr readme");
    fs::create_dir_all(tmp.path().join(".git-mgr/keep/notes")).expect("keep");
    fs::write(tmp.path().join(".git-mgr/keep/notes/a.txt"), "a\n").expect("note");
    fs::create_dir_all(tmp.path().join(".git-mgr/resource/maps")).expect("resource");
    fs::create_dir_all(tmp.path().join(".git-mgr/log")).expect("log");
    fs::create_dir_all(tmp.path().join(".git-mgr/junk")).expect("junk");
    let mgr = list_children(tmp.path(), Path::new(".git-mgr")).expect("pockets");
    let names: Vec<&str> = mgr.iter().map(|node| node.name.as_str()).collect();
    assert_eq!(names, ["data", "keep", "resource", "README.md"]);
    let notes = list_children(tmp.path(), Path::new(".git-mgr/keep/notes")).expect("notes");
    assert!(notes.iter().any(|node| node.name == "a.txt"));
    let data = list_children(tmp.path(), Path::new(".git-mgr/data")).expect("data kids");
    assert!(data.iter().any(|n| n.name == "icon.svg" && !n.is_dir));
    let files = list_all_files(tmp.path()).expect("files");
    assert!(files
        .iter()
        .any(|path| path == Path::new(".git-mgr/data/icon.svg")));
    assert!(files
        .iter()
        .all(|path| !path.starts_with(".git-mgr/github")));
    assert!(files
        .iter()
        .all(|path| path.file_name().and_then(|name| name.to_str()) != Some("library.json")));
    assert_eq!(kids[0].name, ".git-mgr");
    fs::create_dir(tmp.path().join("aaa")).expect("aaa");
    let pinned = list_children(tmp.path(), Path::new("")).expect("pinned");
    assert_eq!(pinned[0].name, ".git-mgr");
    assert!(pinned.iter().any(|node| node.name == "aaa"));
    assert_eq!(kids[1].name, "src");
    assert!(kids[1].is_dir);
    assert!(kids.iter().any(|n| n.name == "README.md" && !n.is_dir));
}

#[test]
fn t6_flatten_respects_expanded_and_drills() {
    let tmp = tree();
    let collapsed = flatten_visible(tmp.path(), &HashSet::new()).expect("flat");
    assert!(collapsed.iter().all(|r| r.node.name != "main.rs"));
    let mut expanded = HashSet::new();
    expanded.insert(PathBuf::from("src"));
    let open = flatten_visible(tmp.path(), &expanded).expect("open");
    assert!(open
        .iter()
        .any(|r| r.node.name == "main.rs" && r.depth == 1));
    assert_eq!(tree_right(true, false), TreeDrill::Expand);
    assert_eq!(tree_right(true, true), TreeDrill::None);
    assert_eq!(tree_left(true, true), TreeDrill::Collapse);
    assert_eq!(tree_left(false, false), TreeDrill::Parent);
    assert_eq!(
        parent_rel(Path::new("src/main.rs")),
        Some(PathBuf::from("src"))
    );
    assert_eq!(parent_rel(Path::new("README.md")), None);
    assert_eq!(
        tree_ancestor_dirs(Path::new("src/app/window.rs")),
        vec![PathBuf::from("src"), PathBuf::from("src/app")]
    );
    assert!(tree_ancestor_dirs(Path::new("README.md")).is_empty());
    assert!(tree_ancestor_dirs(Path::new("")).is_empty());
    assert!(tree_reveal_clears_filter("*.md", Path::new("src/main.rs")));
    assert!(!tree_reveal_clears_filter("main", Path::new("src/main.rs")));
    assert!(!tree_reveal_clears_filter("", Path::new("src/main.rs")));
}

#[test]
fn t7_create_refuses_git_dotdot_empty_and_overwrite() {
    let tmp = tree();
    assert!(matches!(
        create_file(tmp.path(), Path::new(""), ".git-mgr"),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        create_file(tmp.path(), Path::new(""), ".git"),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        create_file(tmp.path(), Path::new(""), ".."),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        create_file(tmp.path(), Path::new(""), ""),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        create_file(tmp.path(), Path::new(""), "README.md"),
        Err(WorkdirError::Exists)
    ));
    let made = create_file(tmp.path(), Path::new("src"), "lib.rs").expect("create");
    assert_eq!(made, PathBuf::from("src/lib.rs"));
    let dir = create_dir(tmp.path(), Path::new(""), "docs").expect("dir");
    assert_eq!(dir, PathBuf::from("docs"));
    fs::create_dir_all(tmp.path().join(".git-mgr/data")).expect("data");
    assert!(matches!(
        create_file(tmp.path(), Path::new(".git-mgr"), "sibling.txt"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        create_dir(tmp.path(), Path::new(".git-mgr"), "github"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        create_dir(tmp.path(), Path::new(".git-mgr"), "data"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        create_dir(tmp.path(), Path::new(".git-mgr"), "keep"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        create_dir(tmp.path(), Path::new(".git-mgr"), "resource"),
        Err(WorkdirError::AppDir)
    ));
    fs::create_dir_all(tmp.path().join(".git-mgr/keep")).expect("keep");
    fs::create_dir_all(tmp.path().join(".git-mgr/resource")).expect("resource");
    let kept = create_file(tmp.path(), Path::new(".git-mgr/keep"), "note.txt").expect("keep note");
    assert_eq!(kept, PathBuf::from(".git-mgr/keep/note.txt"));
    let nested = create_dir(tmp.path(), Path::new(".git-mgr/resource"), "maps").expect("maps");
    assert_eq!(nested, PathBuf::from(".git-mgr/resource/maps"));
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git-mgr/keep")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git-mgr/resource"), "stuff"),
        Err(WorkdirError::AppDir)
    ));
    delete_path(tmp.path(), &kept).expect("delete keep note");
    delete_path(tmp.path(), &nested).expect("delete maps");
    let note = create_file(tmp.path(), Path::new(".git-mgr/data"), "note.txt").expect("note");
    assert_eq!(note, PathBuf::from(".git-mgr/data/note.txt"));
    write_file(tmp.path(), &note, "hello").expect("save");
    assert_eq!(
        load_file(tmp.path(), &note).expect("load").text.as_deref(),
        Some("hello")
    );
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git-mgr")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git-mgr/data")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git-mgr"), "hidden"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git-mgr/data"), "cache"),
        Err(WorkdirError::AppDir)
    ));
    delete_path(tmp.path(), &note).expect("delete note");
    assert!(!tmp.path().join(".git-mgr/data/note.txt").exists());
    assert!(tmp.path().join(".git-mgr/data").is_dir());
    fs::write(tmp.path().join(".git-mgr/data/icon.svg"), "<svg/>").expect("icon");
    fs::write(tmp.path().join(".git-mgr/data/other.txt"), "x\n").expect("other");
    let marked = rename_path(tmp.path(), Path::new(".git-mgr/data/icon.svg"), "mark.svg")
        .expect("rename icon");
    assert_eq!(marked, PathBuf::from(".git-mgr/data/mark.svg"));
    let moved = rename_path(tmp.path(), Path::new(".git-mgr/data/other.txt"), "else.txt")
        .expect("rename other");
    assert_eq!(moved, PathBuf::from(".git-mgr/data/else.txt"));
    delete_path(tmp.path(), &marked).expect("delete icon");
    delete_path(tmp.path(), &moved).expect("delete other");
    assert!(!tmp.path().join(".git-mgr/data/mark.svg").exists());
    assert!(!tmp.path().join(".git-mgr/data/else.txt").exists());
    assert!(tmp.path().join(".git-mgr").is_dir());
    assert!(tmp.path().join(".git-mgr/data").is_dir());
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git-mgr")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git-mgr/data")),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git-mgr"), "hidden"),
        Err(WorkdirError::AppDir)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git-mgr/data"), "cache"),
        Err(WorkdirError::AppDir)
    ));
}

#[test]
fn t8_delete_refuses_git_and_outside() {
    let tmp = tree();
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git")),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        delete_path(tmp.path(), Path::new("..")),
        Err(WorkdirError::Outside)
    ));
    create_file(tmp.path(), Path::new(""), "gone.txt").expect("file");
    delete_path(tmp.path(), Path::new("gone.txt")).expect("delete");
    assert!(!tmp.path().join("gone.txt").exists());
}

#[test]
fn t9_copy_refuses_inside_src_and_git_dest() {
    let tmp = tree();
    assert!(matches!(
        copy_path(tmp.path(), Path::new("src"), Path::new("src"), "nested"),
        Err(WorkdirError::InsideSource)
    ));
    assert!(matches!(
        copy_path(tmp.path(), Path::new("README.md"), Path::new(".git"), "x"),
        Err(WorkdirError::GitDir)
    ));
    let dest = copy_path(
        tmp.path(),
        Path::new("README.md"),
        Path::new(""),
        "README.md",
    )
    .expect("copy");
    assert_eq!(dest, PathBuf::from("README (1).md"));
}

#[test]
fn t10_paste_external_jails_symlink_dest() {
    let tmp = tree();
    let outside = tempfile::tempdir().expect("out");
    fs::write(outside.path().join("secret.txt"), "nope\n").expect("secret");
    let leak = tmp.path().join("leak");
    symlink(outside.path(), &leak).expect("symlink");
    let err = paste_external(
        tmp.path(),
        Path::new("leak"),
        &outside.path().join("secret.txt"),
        "secret.txt",
    )
    .expect_err("jail");
    assert!(matches!(err, WorkdirError::Outside | WorkdirError::GitDir));
    let ok = paste_external(
        tmp.path(),
        Path::new(""),
        &outside.path().join("secret.txt"),
        "secret.txt",
    )
    .expect("paste");
    assert_eq!(ok, PathBuf::from("secret.txt"));
    assert_eq!(
        fs::read_to_string(tmp.path().join("secret.txt")).expect("read"),
        "nope\n"
    );
}

#[test]
fn t17_paths_from_uri_list_skips_non_file_and_copies_dirs() {
    let tmp = tree();
    let outside = tempfile::tempdir().expect("out");
    fs::create_dir_all(outside.path().join("folder/sub")).expect("dir");
    fs::write(outside.path().join("folder/a.txt"), "a\n").expect("a");
    fs::write(outside.path().join("folder/sub/b.txt"), "b\n").expect("b");
    let dest = paste_external(
        tmp.path(),
        Path::new(""),
        &outside.path().join("folder"),
        "folder",
    )
    .expect("paste dir");
    assert_eq!(dest, PathBuf::from("folder"));
    assert_eq!(
        fs::read_to_string(tmp.path().join("folder/a.txt")).expect("a"),
        "a\n"
    );
    assert_eq!(
        fs::read_to_string(tmp.path().join("folder/sub/b.txt")).expect("b"),
        "b\n"
    );
    let spaced = outside.path().join("my file.txt");
    fs::write(&spaced, "s\n").expect("space");
    let spaced_uri = spaced.to_string_lossy().replace(' ', "%20");
    let list = format!(
        "# comment\r\nfile://{spaced_uri}\r\nhttps://example.com/x\r\nfile://localhost{}\r\nmailto:a@b.c\r\n",
        outside.path().join("folder").to_string_lossy()
    );
    let paths = paths_from_uri_list(&list);
    assert_eq!(paths.len(), 2);
    assert_eq!(paths[0], spaced);
    assert_eq!(paths[1], outside.path().join("folder"));
    assert!(paths_from_uri_list("file://host.example/tmp/x\n").is_empty());
    assert!(paths_from_uri_list("").is_empty());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let paste = WINDOW.find("fn tree_paste").expect("tree_paste");
    let paste_end = WINDOW[paste..]
        .find("fn prompt_tree_rename")
        .expect("prompt_tree_rename");
    let paste_body = &WINDOW[paste..paste + paste_end];
    assert!(paste_body.contains("FileList"));
    assert!(paste_body.contains("URI_LIST_MIME"));
    assert!(paste_body.contains("paths_from_uri_list"));
    assert!(paste_body.contains("paste_external"));
    assert!(paste_body.contains("paste_gio_files"));
    let drop = WINDOW.find("DropTarget::new").expect("DropTarget");
    let drop_end = WINDOW[drop..]
        .find("fn wire_tree_context_menu")
        .expect("wire_tree_context_menu after drop");
    let drop_body = &WINDOW[drop..drop + drop_end];
    assert!(drop_body.contains("FileList::static_type()"));
    assert!(drop_body.contains("URI_LIST_MIME"));
    assert!(drop_body.contains("paste_drop_value"));
}

#[test]
fn t19_empty_files_list_click_deselects_without_row() {
    assert!(tree_empty_list_deselects(false));
    assert!(!tree_empty_list_deselects(true));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn wire_repo_tree").expect("wire_repo_tree");
    let rest = &WINDOW[start..];
    let end = rest
        .find("fn wire_tree_context_menu")
        .expect("wire_tree_context_menu");
    let body = &rest[..end];
    assert!(body.contains("tree_empty_list_deselects"));
    assert!(body.contains("deselect_tree_editor"));
    assert!(body.contains("widget_is_list_row"));
    assert!(body.contains("GestureClick"));
    assert!(body.contains("files.add_controller(empty)"));
    assert!(!body.contains("win.paste"));
    let row = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let row_end = WINDOW[row..]
        .find("fn highlight_tree_place")
        .expect("highlight_tree_place");
    let row_body = &WINDOW[row..row + row_end];
    assert!(row_body.contains("on_tree_row_click"));
    assert!(!row_body.contains("deselect_tree_editor"));
}

#[test]
fn t20_files_drop_highlight_wraps_list_host() {
    assert_eq!(FILES_DROP_TARGET_CLASS, "files-drop-target");
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn wire_repo_tree").expect("wire_repo_tree");
    let rest = &WINDOW[start..];
    let end = rest
        .find("fn wire_tree_context_menu")
        .expect("wire_tree_context_menu");
    let body = &rest[..end];
    assert!(body.contains("set_files_drop_highlight"));
    assert!(body.contains("connect_enter"));
    assert!(body.contains("connect_leave"));
    assert!(body.contains("connect_motion"));
    assert!(body.contains("set_preload"));
    assert!(body.contains("files.set_vexpand(true)"));
    assert!(body.contains("files.add_controller(drop)"));
    let highlight = WINDOW
        .find("fn set_files_drop_highlight")
        .expect("set_files_drop_highlight");
    let highlight_body = &WINDOW[highlight..highlight + 500];
    assert!(highlight_body.contains("FILES_DROP_TARGET_CLASS"));
    assert!(highlight_body.contains("add_css_class"));
    assert!(highlight_body.contains("remove_css_class"));
    assert!(highlight_body.contains(".files"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let sel = "list.repo-tree.files-drop-target {";
    let at = CSS.find(sel).expect("files drop css");
    let block = &CSS[at..at + 220];
    assert!(block.contains("outline: 2px solid @accent_bg_color"));
    assert!(block.contains("outline-offset: -2px"));
    assert!(block.contains("alpha(@accent_bg_color"));
}

#[test]
fn t21_files_drop_hover_expands_folder_and_marks_insert() {
    assert_eq!(TREE_DROP_EXPAND_MS, 1000);
    assert_eq!(FILES_DROP_HOVER_CLASS, "drop-hover");
    assert_eq!(FILES_DROP_INSERT_CLASS, "files-drop-insert");
    assert_eq!(FILES_DROP_INSERT_END_CLASS, "files-drop-insert-end");
    let folder = tree_drop_hover(Some(Path::new("src")), true);
    let file = tree_drop_hover(Some(Path::new("src/main.rs")), false);
    let root_file = tree_drop_hover(Some(Path::new("README.md")), false);
    let gap = tree_drop_hover(None, false);
    assert_eq!(folder, TreeDropHover::Folder(PathBuf::from("src")));
    assert_eq!(
        file,
        TreeDropHover::InsertFile(PathBuf::from("src/main.rs"))
    );
    assert_eq!(gap, TreeDropHover::InsertEnd);
    assert_eq!(
        tree_drop_hover_dest(&folder),
        paste_dest(Some(Path::new("src")), true)
    );
    assert_eq!(
        tree_drop_hover_dest(&file),
        paste_dest(Some(Path::new("src/main.rs")), false)
    );
    assert_eq!(
        tree_drop_hover_dest(&root_file),
        paste_dest(Some(Path::new("README.md")), false)
    );
    assert_eq!(tree_drop_hover_dest(&gap), paste_dest(None, false));
    assert_eq!(tree_drop_expand_folder(&folder), Some(Path::new("src")));
    assert_eq!(tree_drop_expand_folder(&file), None);
    assert_eq!(tree_drop_expand_folder(&gap), None);
    assert!(tree_drop_expand_holds(
        Some(Path::new("src")),
        Some(Path::new("src"))
    ));
    assert!(!tree_drop_expand_holds(
        Some(Path::new("src")),
        Some(Path::new("lib"))
    ));
    assert!(!tree_drop_expand_holds(Some(Path::new("src")), None));
    assert!(!tree_drop_expand_resets(
        Some(Path::new("src")),
        Some(Path::new("src"))
    ));
    assert!(tree_drop_expand_resets(
        Some(Path::new("src")),
        Some(Path::new("lib"))
    ));
    assert!(tree_drop_expand_resets(Some(Path::new("src")), None));
    assert!(tree_drop_expand_resets(None, Some(Path::new("src"))));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn wire_repo_tree").expect("wire_repo_tree");
    let rest = &WINDOW[start..];
    let end = rest
        .find("fn wire_tree_context_menu")
        .expect("wire_tree_context_menu");
    let body = &rest[..end];
    assert!(body.contains("update_tree_drop_hover"));
    assert!(body.contains("update_tree_drop_hover(&reload, &drop_track, y)"));
    assert!(body.contains("clear_tree_drop_hover"));
    assert!(body.contains("connect_motion"));
    assert!(body.contains("connect_leave"));
    assert!(!body.contains("move |_, _, _|"));
    let dest = WINDOW.find("fn tree_drop_dest").expect("tree_drop_dest");
    let dest_end = WINDOW[dest..]
        .find("fn tree_copy")
        .expect("tree_copy after tree_drop_dest");
    let dest_body = &WINDOW[dest..dest + dest_end];
    assert!(dest_body.contains("tree_drop_hover_dest"));
    assert!(dest_body.contains("tree_drop_hover_at"));
    let hover = WINDOW
        .find("fn update_tree_drop_hover")
        .expect("update_tree_drop_hover");
    let hover_end = WINDOW[hover..]
        .find("fn set_files_drop_highlight")
        .expect("set_files_drop_highlight after hover");
    let hover_body = &WINDOW[hover..hover + hover_end];
    assert!(hover_body.contains("TREE_DROP_EXPAND_MS"));
    assert!(hover_body.contains("timeout_add_local"));
    assert!(hover_body.contains("cancel_tree_drop_expand"));
    assert!(hover_body.contains("apply_tree_rows"));
    assert!(hover_body.contains("FILES_DROP_HOVER_CLASS"));
    assert!(hover_body.contains("FILES_DROP_INSERT_CLASS"));
    assert!(hover_body.contains("FILES_DROP_INSERT_END_CLASS"));
    assert!(
        !hover_body.contains("select_tree_path"),
        "drop hover must not auto-open files"
    );
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let hover_sel = "list.repo-tree > row.commit-file.drop-hover {";
    let hover_at = CSS.find(hover_sel).expect("drop-hover css");
    let hover_css = &CSS[hover_at..hover_at + 160];
    assert!(hover_css.contains("background-color: @accent_bg_color"));
    assert!(hover_css.contains("color: @accent_fg_color"));
    let insert = "list.repo-tree > row.commit-file.files-drop-insert {";
    let insert_at = CSS.find(insert).expect("insert css");
    let insert_css = &CSS[insert_at..insert_at + 120];
    assert!(insert_css.contains("2px"));
    assert!(insert_css.contains("@accent_bg_color"));
    assert!(CSS.contains("list.repo-tree.files-drop-insert-end {"));
}

#[test]
fn t11_unique_name_uses_numbered_suffix() {
    let tmp = tree();
    assert_eq!(unique_name(tmp.path(), "README.md"), "README (1).md");
    fs::write(tmp.path().join("README (1).md"), "x").expect("one");
    assert_eq!(unique_name(tmp.path(), "README.md"), "README (2).md");
    assert_eq!(unique_name(tmp.path(), "missing.txt"), "missing.txt");
}

#[test]
fn t12_paste_dest_folder_file_or_root() {
    assert_eq!(
        paste_dest(Some(Path::new("src")), true),
        PathBuf::from("src")
    );
    assert_eq!(
        paste_dest(Some(Path::new("src/main.rs")), false),
        PathBuf::from("src")
    );
    assert_eq!(paste_dest(None, false), PathBuf::new());
    assert_eq!(
        paste_dest(Some(Path::new("README.md")), false),
        PathBuf::new()
    );
    assert_eq!(paste_selection_rel(None, &[]), None);
    let cursor_folder = vec![PathBuf::from("src")];
    assert_eq!(
        paste_dest(paste_selection_rel(None, &[]), true),
        PathBuf::new(),
        "empty current+picks is root even if a folder cursor remains unused"
    );
    assert_eq!(
        paste_selection_rel(Some(Path::new("src")), &[]),
        Some(Path::new("src"))
    );
    assert_eq!(
        paste_selection_rel(None, &cursor_folder),
        Some(Path::new("src"))
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let dest = WINDOW
        .find("fn current_paste_dest")
        .expect("current_paste_dest");
    let dest_end = WINDOW[dest..]
        .find("fn tree_drop_dest")
        .expect("tree_drop_dest");
    let dest_body = &WINDOW[dest..dest + dest_end];
    assert!(dest_body.contains("paste_selection_rel"));
    assert!(!dest_body.contains("current_tree_rel"));
    assert!(
        !dest_body.contains("tree_cursor"),
        "paste dest after deselect must not use leftover cursor"
    );
    let deselect = WINDOW
        .find("fn deselect_tree_editor")
        .expect("deselect_tree_editor");
    let deselect_body = &WINDOW[deselect..deselect + 500];
    assert!(deselect_body.contains("tree_current.replace(None)"));
    assert!(deselect_body.contains("tree_picks.replace"));
    assert!(
        !deselect_body.contains("tree_cursor.replace(None)"),
        "keep cursor for keyboard nav; dest helper ignores it"
    );
}

#[test]
fn t13_tree_nav_len_is_file_count() {
    assert_eq!(tree_nav_len(0), 0);
    assert_eq!(tree_nav_len(3), 3);
}

#[test]
fn t14_tree_edit_keys_need_documented_modifiers() {
    assert_eq!(
        tree_edit_key(true, false, false, false, EditKey::C),
        Some(TreeEdit::Copy)
    );
    assert_eq!(
        tree_edit_key(true, false, false, false, EditKey::V),
        Some(TreeEdit::Paste)
    );
    assert_eq!(
        tree_edit_key(false, false, false, false, EditKey::Delete),
        Some(TreeEdit::Delete)
    );
    assert_eq!(
        tree_edit_key(false, false, false, false, EditKey::F2),
        Some(TreeEdit::Rename)
    );
    assert_eq!(tree_edit_key(true, false, false, false, EditKey::F2), None);
    assert_eq!(tree_edit_key(true, true, false, false, EditKey::C), None);
    assert_eq!(tree_edit_key(false, false, false, false, EditKey::C), None);
    assert_eq!(tree_edit_key(true, false, true, false, EditKey::V), None);
}

#[test]
fn t15_list_and_jail_are_local_paths_only() {
    let tmp = tree();
    let kids = list_children(tmp.path(), Path::new("")).expect("list");
    assert!(!kids.is_empty());
    assert!(jail_abs(tmp.path(), Path::new("src")).is_ok());
}

#[test]
fn t16_git_is_never_a_write_dest() {
    let tmp = tree();
    assert!(matches!(
        create_dir(tmp.path(), Path::new(""), ".git"),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        create_file(tmp.path(), Path::new(".git"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        copy_path(tmp.path(), Path::new("README.md"), Path::new(".git"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        paste_external(
            tmp.path(),
            Path::new(".git"),
            &tmp.path().join("README.md"),
            "x"
        ),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git/config")),
        Err(WorkdirError::GitDir)
    ));
}

#[test]
fn t1_tree_highlight_selected_cursor_none() {
    let row = Path::new("src/main.rs");
    assert_eq!(
        tree_highlight(Some(row), Some(row), row),
        TreeHighlight::Selected
    );
    assert_eq!(
        tree_highlight(Some(Path::new("README.md")), Some(row), row),
        TreeHighlight::Cursor
    );
    assert_eq!(tree_highlight(None, Some(row), row), TreeHighlight::Cursor);
    assert_eq!(
        tree_highlight(Some(Path::new("README.md")), Some(Path::new("src")), row),
        TreeHighlight::None
    );
    assert_eq!(tree_highlight(None, None, row), TreeHighlight::None);
    let owned = PathBuf::from("src/main.rs");
    assert_eq!(
        tree_highlight(Some(owned.as_path()), None, row),
        TreeHighlight::Selected
    );
}

#[test]
fn tree_picks_toggle_range_and_highlight() {
    let a = PathBuf::from("a.rs");
    let b = PathBuf::from("b.rs");
    let c = PathBuf::from("c.rs");
    assert!(tree_click_exclusive(false, false));
    assert!(!tree_click_exclusive(true, false));
    assert!(!tree_click_exclusive(false, true));
    assert_eq!(
        tree_toggle_picks(vec![a.clone()], a.clone()),
        Vec::<PathBuf>::new()
    );
    assert_eq!(
        tree_toggle_picks(vec![a.clone()], b.clone()),
        vec![a.clone(), b.clone()]
    );
    let ordered = vec![a.clone(), b.clone(), c.clone()];
    assert_eq!(tree_range_picks(&ordered, &a, &c), ordered);
    assert_eq!(
        tree_highlight_picks(&[a.clone(), c.clone()], Some(&b), &a),
        TreeHighlight::Selected
    );
    assert_eq!(
        tree_highlight_picks(&[a.clone()], Some(&b), &b),
        TreeHighlight::Cursor
    );
    assert_eq!(
        tree_highlight_picks(&[a.clone()], Some(&b), &c),
        TreeHighlight::None
    );
    let nested = vec![
        PathBuf::from("src"),
        PathBuf::from("src/main.rs"),
        a.clone(),
    ];
    let roots = tree_delete_roots(&nested);
    assert!(roots.iter().any(|path| path == Path::new("src")));
    assert!(roots.iter().any(|path| path == Path::new("a.rs")));
    assert!(!roots.iter().any(|path| path == Path::new("src/main.rs")));
}

#[test]
fn t2_tree_click_file_open_dir_toggle() {
    assert_eq!(tree_click(false), TreeClick::OpenFile);
    assert_eq!(tree_click(true), TreeClick::ToggleDir);
}

#[test]
fn t3_tree_selected_css_uses_accent() {
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let selected = "list.repo-tree > row.commit-file.selected {";
    let cursor = "list.repo-tree > row.commit-file.nav-cursor:not(.selected) {";
    let name = "list.repo-tree > row.commit-file.selected .commit-file-name {";
    assert!(CSS.contains(selected));
    assert!(CSS.contains(cursor));
    assert!(CSS.contains(name));
    let start = CSS.find(selected).expect("repo-tree selected");
    let block = &CSS[start..];
    let end = block
        .find(".boxed-list > row.expander list > row.commit-message-row")
        .unwrap_or(800.min(block.len()));
    let block = &block[..end];
    assert!(block.contains("@accent_bg_color"));
    assert!(block.contains("@accent_fg_color"));
    let guide = CSS
        .find("list.repo-tree .files-tree-guide,")
        .expect("tree guide color");
    let guide_end = CSS[guide..]
        .find("list.repo-tree button.files-folder-arrow")
        .expect("folder arrow after the tree line");
    let guide_css = &CSS[guide..guide + guide_end];
    assert!(
        guide_css.contains("color: @borders"),
        "the tree line stays the border color on a selected row"
    );
    assert!(
        !guide_css.contains("@accent"),
        "the tree line does not take the selection color"
    );
    assert!(
        !block.contains('#'),
        "repo-tree highlight must not hardcode RGB"
    );
    assert!(
        !block.to_ascii_lowercase().contains("rgb("),
        "repo-tree highlight must not hardcode RGB"
    );
}

#[test]
fn t4_tree_pointer_selects_on_release() {
    assert!(
        tree_pointer_selects(TreePointer::Release),
        "release selects a Files row"
    );
    assert!(
        !tree_pointer_selects(TreePointer::Press),
        "press does not select a Files row"
    );
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let rest = &WINDOW[start..];
    let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(
        body.contains("click.connect_released"),
        "the tree handler selects from connect_released"
    );
    let pressed = body
        .find("click.connect_pressed")
        .expect("click.connect_pressed");
    let released = body
        .find("click.connect_released")
        .expect("click.connect_released");
    let press_body = &body[pressed..released];
    assert!(
        !press_body.contains("select_tree_path") && !press_body.contains("on_tree_row_click"),
        "the tree handler does not select from connect_pressed"
    );
    let release_body = &body[released..];
    assert!(
        release_body.contains("on_tree_row_click") && release_body.contains("select_tree_path"),
        "release selects the row"
    );
    assert!(
        release_body.contains("TreePointer::Release"),
        "release asks the selecting phase"
    );
    assert!(
        !release_body.contains("TreePointer::Press"),
        "release does not treat press as the selecting phase"
    );
    assert!(
        release_body.contains("row_dragged"),
        "a drag does not select the row under the pointer"
    );
    assert!(
        body.contains("tree_drag_rels"),
        "press drags the rows already selected"
    );
    assert!(body.contains("n_press != 1"));
    assert!(body.contains("n_press == 2"));
    assert!(body.contains("files-folder-arrow"));
    assert!(!body.contains("folder_toggle_armed"));
    assert!(!body.contains("connect_stopped"));
    assert!(!body.contains("connect_activate"));
    let drag = body.find("DragSource").expect("DragSource");
    let click = body.find("GestureClick").expect("GestureClick");
    assert!(
        drag < click,
        "DragSource must be added before GestureClick so capture hits click first"
    );
    assert!(body.contains("DragAction::COPY"));
}

#[test]
fn t5_tree_nav_len_is_file_count() {
    assert_eq!(tree_nav_len(0), 0);
    assert_eq!(tree_nav_len(3), 3);
}

#[test]
fn load_preview_is_after_only_text() {
    let tmp = tree();
    let sides = load_preview(tmp.path(), Path::new("README.md")).expect("preview");
    assert_eq!(sides.old_text, None);
    assert_eq!(sides.new_text.as_deref(), Some("hi\n"));
    assert!(!sides.binary);
}

#[test]
fn t6_load_file_is_worktree_file_not_sides() {
    let tmp = tree();
    let file = load_file(tmp.path(), Path::new("README.md")).expect("load");
    assert_eq!(file.rel, PathBuf::from("README.md"));
    assert_eq!(file.text.as_deref(), Some("hi\n"));
    assert!(!file.binary);
    assert!(file.editable);
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub struct WorktreeFile").expect("WorktreeFile");
    let rest = &SRC[start..];
    let end = rest.find("pub fn load_file").expect("load_file");
    let block = &rest[..end];
    assert!(!block.contains("old_text"));
    assert!(!block.contains("FileSides"));
}

#[test]
fn t7_load_file_skips_align_and_diff_tags() {
    assert!(!crate::editor::file_uses_diff_tags());
    const WORKDIR: &str = include_str!("workdir.rs");
    let start = WORKDIR.find("pub fn load_file").expect("load_file");
    let rest = &WORKDIR[start..];
    let end = rest
        .find("pub fn file_display_path")
        .expect("file_display_path");
    let body = &rest[..end];
    assert!(!body.contains("align_sides"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn select_tree_path")
        .expect("select_tree_path");
    let rest = &WINDOW[start..];
    let end = rest.find("fn toggle_tree_dir").expect("toggle_tree_dir");
    let body = &rest[..end];
    assert!(body.contains("load_file"));
    assert!(!body.replace("reload_preview", "").contains("load_preview"));
    assert!(!body.contains("show_sides"));
}

#[test]
fn t8_file_display_path_repo_slash_rel() {
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path().join("git-manager");
    fs::create_dir(&root).expect("repo");
    let rel = Path::new("src/app/window/mod.rs");
    assert_eq!(
        file_display_path(&root, rel).expect("path"),
        "./src/app/window/mod.rs"
    );
    assert_eq!(
        file_display_path(&root, Path::new("README.md")).expect("root file"),
        "./README.md"
    );
    assert_eq!(file_display_path(&root, Path::new("")).expect("root"), "./");
    assert!(matches!(
        file_display_path(&root, Path::new("..")),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        file_display_path(&root, Path::new(".git")),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        file_display_path(&root, Path::new(".git/config")),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        file_display_path(Path::new("/"), rel),
        Err(WorkdirError::InvalidName)
    ));
}

#[test]
fn file_path_tooltip_is_home_through_open_repo() {
    let home = Path::new("/home/stubb");
    let repo = Path::new("/home/stubb/code/git-manager");
    assert_eq!(
        file_path_tooltip(repo, Path::new("README.md"), Some(home)).expect("readme"),
        "./code/git-manager/README.md"
    );
    assert_eq!(
        file_path_tooltip(repo, Path::new("src/main.rs"), Some(home)).expect("nested"),
        "./code/git-manager/src/main.rs"
    );
    assert_eq!(
        file_path_tooltip(repo, Path::new("src/./main.rs"), Some(home)).expect("dot"),
        "./code/git-manager/src/main.rs"
    );
    assert_eq!(
        file_path_tooltip(repo, Path::new(""), Some(home)).expect("root"),
        "./code/git-manager"
    );
    assert_eq!(home_dot_path(home, Some(home)), ".");
    assert_eq!(
        home_dot_path(Path::new("/opt/repos/git-manager"), Some(home)),
        "/opt/repos/git-manager"
    );
    assert_eq!(
        file_path_tooltip(repo, Path::new("README.md"), None).expect("no home"),
        "/home/stubb/code/git-manager/README.md"
    );
    assert_eq!(
        file_path_tooltip(
            Path::new("/opt/repos/git-manager"),
            Path::new("README.md"),
            Some(home)
        )
        .expect("outside"),
        "/opt/repos/git-manager/README.md"
    );
    assert!(matches!(
        file_path_tooltip(repo, Path::new(".."), Some(home)),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        file_path_tooltip(repo, Path::new(".git"), Some(home)),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        file_path_tooltip(repo, Path::new(".git/config"), Some(home)),
        Err(WorkdirError::GitDir)
    ));
    assert!(file_path_tooltip(repo, Path::new(".git-mgr"), Some(home))
        .expect("mgr")
        .ends_with(".git-mgr"));
    assert!(
        file_path_tooltip(repo, Path::new(".git-mgr/data/icon.svg"), Some(home))
            .expect("icon")
            .ends_with(".git-mgr/data/icon.svg")
    );
    assert!(matches!(
        file_path_tooltip(repo, Path::new(".git-mgr/github/about.json"), Some(home)),
        Err(WorkdirError::AppDir)
    ));
}

#[test]
fn file_path_tooltip_wires_files_header() {
    const TREE: &str = include_str!("../host/linux/common/ui/files_tree.rs");
    assert!(TREE.contains("fn files_header_tooltip"));
    assert!(TREE.contains("file_path_tooltip"));
    let paint = TREE.find("fn paint_worktree_file").expect("paint");
    let paint_body = &TREE[paint
        ..TREE
            .find("pub(crate) fn open_file_versions")
            .expect("versions")];
    assert!(paint_body.contains("files_header_tooltip"));
    assert!(!paint_body.contains("jail_abs"));
    let rename = TREE
        .find("pub(crate) fn apply_tree_rename")
        .expect("rename");
    let rename_body = &TREE[rename
        ..TREE
            .find("pub(crate) fn retarget_tree_paths")
            .expect("retarget")];
    assert!(rename_body.contains("files_header_tooltip"));
    assert!(!rename_body.contains("repo.join"));
    const PICKER: &str = include_str!("../app/window/picker.rs");
    assert!(PICKER.contains("fn open_repository_tooltip"));
    assert!(PICKER.contains("home_dot_path"));
    let button = PICKER
        .find("pub(crate) fn update_path_button")
        .expect("update_path_button");
    let button_body = &PICKER[button
        ..PICKER
            .find("fn open_repository_tooltip")
            .expect("open_repository_tooltip")];
    assert!(button_body.contains("open_repository_tooltip"));
    assert!(button_body.contains("open_repository_button_label"));
    assert!(!button_body.contains(".display().to_string()"));
    assert!(!button_body.contains("display_path"));
    assert!(!button_body.contains("Select a repository"));
    const LIBRARY: &str = include_str!("../app/window/library_picker.rs");
    assert!(LIBRARY.contains("fn library_repo_subtitle"));
    assert!(LIBRARY.contains("home_dot_path"));
    let row = LIBRARY
        .find("pub(crate) fn library_worktree_row")
        .expect("library_worktree_row");
    let row_body = &LIBRARY[row..LIBRARY
        .find("pub(crate) fn schedule_library_hints")
        .expect("schedule_library_hints")];
    assert!(row_body.contains("library_repo_subtitle"));
    assert!(!row_body.contains("display_path"));
}

#[test]
fn t9_dir_nul_invalid_utf8_not_editable() {
    let tmp = tree();
    assert!(matches!(
        load_file(tmp.path(), Path::new("src")),
        Err(WorkdirError::NotFound)
    ));
    fs::write(tmp.path().join("nul.bin"), b"a\0b").expect("nul");
    let bin = load_file(tmp.path(), Path::new("nul.bin")).expect("nul");
    assert!(bin.binary);
    assert!(bin.text.is_none());
    assert!(!bin.editable);
    fs::write(tmp.path().join("bad.txt"), [0xff, 0xfe, b'x']).expect("utf8");
    let bad = load_file(tmp.path(), Path::new("bad.txt")).expect("bad");
    assert!(!bad.binary);
    assert!(bad.text.is_none());
    assert!(!bad.editable);
    let big = vec![b'a'; (EDITOR_TEXT_MAX as usize).saturating_add(1)];
    fs::write(tmp.path().join("big.txt"), &big).expect("big");
    let large = load_file(tmp.path(), Path::new("big.txt")).expect("large");
    assert!(large.text.is_none());
    assert!(!large.editable);
    assert!(!large.binary);
}

#[test]
fn t10_line_change_only_does_not_hide_worktree_file() {
    assert!(!crate::editor::file_uses_diff_tags());
    assert!(!crate::editor::file_hides_unchanged_lines(true));
    assert!(!crate::editor::file_hides_unchanged_lines(false));
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub struct WorktreeFile").expect("WorktreeFile");
    let rest = &SRC[start..];
    let end = rest.find("pub fn load_file").expect("load_file");
    let block = &rest[..end];
    assert!(!block.contains("hunk"));
    assert!(!block.contains("line_change"));
    assert!(!block.contains("old_text"));
}

#[test]
fn t11_write_file_overwrites_and_jails() {
    let tmp = tree();
    write_file(tmp.path(), Path::new("README.md"), "new\n").expect("write");
    assert_eq!(
        fs::read_to_string(tmp.path().join("README.md")).expect("read"),
        "new\n"
    );
    assert!(matches!(
        write_file(tmp.path(), Path::new(".."), "x"),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        write_file(tmp.path(), Path::new("/tmp"), "x"),
        Err(WorkdirError::Outside)
    ));
    assert!(matches!(
        write_file(tmp.path(), Path::new(".git"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        write_file(tmp.path(), Path::new(".git/config"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        write_file(tmp.path(), Path::new("src"), "x"),
        Err(WorkdirError::NotFound)
    ));
    assert!(matches!(
        write_file(tmp.path(), Path::new("missing.txt"), "x"),
        Err(WorkdirError::NotFound)
    ));
    assert!(!tmp.path().join("missing.txt").exists());
    let outside = tempfile::tempdir().expect("out");
    let leak = tmp.path().join("leak");
    symlink(outside.path(), &leak).expect("symlink");
    fs::write(outside.path().join("secret.txt"), "keep\n").expect("secret");
    assert!(matches!(
        write_file(tmp.path(), Path::new("leak/secret.txt"), "nope\n"),
        Err(WorkdirError::Outside | WorkdirError::GitDir | WorkdirError::NotFound)
    ));
    assert_eq!(
        fs::read_to_string(outside.path().join("secret.txt")).expect("kept"),
        "keep\n"
    );
}

#[test]
fn write_file_replaces_the_file_instead_of_truncating_it() {
    let tmp = tree();
    let path = tmp.path().join("README.md");
    let before = fs::metadata(&path).expect("meta").ino();
    write_file(tmp.path(), Path::new("README.md"), "replaced\n").expect("write");
    let after = fs::metadata(&path).expect("meta");
    assert_ne!(after.ino(), before);
    assert_eq!(fs::read_to_string(&path).expect("read"), "replaced\n");
}

#[test]
fn write_file_refuses_a_read_only_file() {
    let tmp = tree();
    let path = tmp.path().join("README.md");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o444)).expect("mode");
    assert!(write_file(tmp.path(), Path::new("README.md"), "nope\n").is_err());
    assert_eq!(fs::read_to_string(&path).expect("read"), "hi\n");
    let leftover = fs::read_dir(tmp.path())
        .expect("dir")
        .filter_map(Result::ok)
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.contains(".git-mgr-tmp-"))
        });
    assert!(!leftover);
}

#[test]
fn write_file_keeps_the_mode() {
    let tmp = tree();
    let path = tmp.path().join("README.md");
    fs::set_permissions(&path, fs::Permissions::from_mode(0o640)).expect("mode");
    write_file(tmp.path(), Path::new("README.md"), "mode\n").expect("write");
    let mode = fs::metadata(&path).expect("meta").mode() & 0o777;
    assert_eq!(mode, 0o640);
    assert_eq!(fs::read_to_string(&path).expect("read"), "mode\n");
}

#[test]
fn write_file_updates_the_symlink_target() {
    let tmp = tree();
    let link = tmp.path().join("note.md");
    symlink("README.md", &link).expect("link");
    write_file(tmp.path(), Path::new("note.md"), "via-link\n").expect("write");
    assert!(fs::symlink_metadata(&link)
        .expect("link meta")
        .file_type()
        .is_symlink());
    assert_eq!(
        fs::read_to_string(tmp.path().join("README.md")).expect("target"),
        "via-link\n"
    );
}

#[test]
fn t12_write_file_has_no_git2_type() {
    const SRC: &str = include_str!("workdir.rs");
    let write_at = SRC.find("pub fn write_file").expect("write_file");
    let write_rest = &SRC[write_at..];
    let write_end = write_rest.find("#[cfg(test)]").expect("tests");
    let write_body = &write_rest[..write_end];
    assert!(!write_body.contains("git2"));
    assert!(!write_body.contains("Command"));
    let load_at = SRC.find("pub fn load_file").expect("load_file");
    let load_sig = &SRC[load_at..load_at + 80];
    assert!(!load_sig.contains("git2"));
    let write_sig = &SRC[write_at..write_at + 80];
    assert!(!write_sig.contains("git2"));
}

#[test]
fn t20_write_file_is_local_bytes() {
    let tmp = tree();
    write_file(tmp.path(), Path::new("src/main.rs"), "fn main() { 1 }\n").expect("write");
    assert_eq!(
        fs::read_to_string(tmp.path().join("src/main.rs")).expect("read"),
        "fn main() { 1 }\n"
    );
    assert!(matches!(
        write_file(tmp.path(), Path::new(".git/HEAD"), "x"),
        Err(WorkdirError::GitDir)
    ));
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub fn write_file").expect("write_file");
    let rest = &SRC[start..];
    let end = rest.find("#[cfg(test)]").expect("tests");
    let body = &rest[..end];
    assert!(!body.contains("git2"));
    assert!(!body.contains("Command"));
    assert!(!body.contains("hook"));
    assert!(!body.contains("smudge"));
    assert!(!body.contains("clean"));
}

#[test]
fn t1_repo_pane_slots_have_no_history_switcher() {
    assert_eq!(
        repo_pane_slots(RepoTab::Repository),
        &[RepoSlot::Tabs, RepoSlot::TreeActions, RepoSlot::Tree]
    );
    assert_eq!(
        repo_pane_slots(RepoTab::Commits),
        &[RepoSlot::Tabs, RepoSlot::CommitLists, RepoSlot::Composer]
    );
    assert_eq!(
        repo_pane_slots(RepoTab::History),
        &[RepoSlot::Tabs, RepoSlot::HistoryList]
    );
    assert!(!repo_pane_slots(RepoTab::Commits).contains(&RepoSlot::TreeActions));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn build_changes_pane")
        .expect("build_changes_pane");
    let rest = &WINDOW[start..];
    let end = rest.find("fn changes_section").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(!body.contains("add_top_bar(&to_github)"));
    assert!(!body.contains("add_bottom_bar(&to_history)"));
    assert!(body.contains("inner.add_named(&history_page"));
    assert!(
        !body.contains("add_bottom_bar(&composer)"),
        "composer stays in the GitHub tab body"
    );
}

#[test]
fn t3_tabs_row_is_switcher_only() {
    assert!(tabs_row_is_switcher_only());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn build_changes_pane")
        .expect("build_changes_pane");
    let rest = &WINDOW[start..];
    let end = rest.find("fn changes_section").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("tab_bar.append(&tabs)"));
    assert!(
        !body.contains("tab_bar.append(&tree_actions)"),
        "tree actions must not share the Files|GitHub|History row"
    );
    assert!(body.contains("files_page.append(&tree_actions)"));
    assert!(body.contains("changes_page.append(&composer)"));
    assert!(!body.contains("commits_page.append(&composer)"));
    assert!(body.contains("commits_page.append(&undo_bar)"));
    assert!(body.contains("commits_page.append(&github_cover_stack)"));
    assert!(!body.contains("github_body.append(&undo_bar)"));
    assert!(body.contains("tabs.append(&tab_history)"));
    assert!(body.contains("tabs.set_homogeneous(true)"));
    assert!(body.contains("workdir::TAB_FILES"));
    assert!(body.contains("workdir::TAB_GITHUB"));
    assert!(body.contains("workdir::TAB_HISTORY"));
}

#[test]
fn t10_ctrl_up_down_accels_removed() {
    const MAIN: &str = include_str!("../main.rs");
    assert!(!MAIN.contains("win.sidebar-up"));
    assert!(!MAIN.contains("win.sidebar-down"));
    const CHROME: &str = include_str!("../app/chrome.rs");
    assert!(!CHROME.contains("<Ctrl>Up"));
    assert!(!CHROME.contains("<Ctrl>Down"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(!WINDOW.contains("sidebar_stack.add_named(&github_page"));
    assert!(!WINDOW.contains("add_named(&github_page"));
    assert!(!WINDOW.contains("lists_pane.add_top_bar(&to_github)"));
}

#[test]
fn t4_tree_nav_len_is_file_count() {
    assert_eq!(tree_nav_len(0), 0);
    assert_eq!(tree_nav_len(3), 3);
}

#[test]
fn t5_tree_context_button_is_right_click() {
    assert_eq!(tree_context_button(), 3);
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("set_button(workdir::tree_context_button())"));
}

#[test]
fn t7_tree_menu_items_file_has_copy_delete_empty_does_not() {
    let file = tree_menu_items(TreeMenuTarget::File, false);
    let folder = tree_menu_items(TreeMenuTarget::Folder, false);
    let empty = tree_menu_items(TreeMenuTarget::Empty, false);
    assert!(file.contains(&TreeMenuItem::Copy));
    assert!(file.contains(&TreeMenuItem::Delete));
    assert!(file.contains(&TreeMenuItem::Rename));
    assert!(folder.contains(&TreeMenuItem::Copy));
    assert!(folder.contains(&TreeMenuItem::Delete));
    assert!(folder.contains(&TreeMenuItem::Rename));
    assert!(!empty.contains(&TreeMenuItem::Copy));
    assert!(!empty.contains(&TreeMenuItem::Delete));
    assert!(!empty.contains(&TreeMenuItem::Rename));
    assert!(empty.contains(&TreeMenuItem::NewFile));
    assert!(empty.contains(&TreeMenuItem::Paste));
    assert!(file.contains(&TreeMenuItem::Versions));
    assert!(file.contains(&TreeMenuItem::PinWorklist));
    assert!(file.contains(&TreeMenuItem::Properties));
    assert!(!folder.contains(&TreeMenuItem::PinWorklist));
    assert!(!folder.contains(&TreeMenuItem::Versions));
    assert!(folder.contains(&TreeMenuItem::Properties));
    assert!(!empty.contains(&TreeMenuItem::Versions));
    assert!(!empty.contains(&TreeMenuItem::PinWorklist));
    assert!(!empty.contains(&TreeMenuItem::Properties));
    assert!(!file.contains(&TreeMenuItem::OpenTerminal));
    assert!(folder.contains(&TreeMenuItem::OpenTerminal));
    assert!(empty.contains(&TreeMenuItem::OpenTerminal));
    assert!(file.contains(&TreeMenuItem::Open));
    assert_eq!(file[2], TreeMenuItem::Compress);
    assert_eq!(folder[2], TreeMenuItem::Compress);
    assert!(!empty.contains(&TreeMenuItem::Compress));
    assert!(!folder.contains(&TreeMenuItem::Open));
    assert!(!empty.contains(&TreeMenuItem::Open));
    assert!(!file.contains(&TreeMenuItem::OpenFiles));
    assert!(folder.contains(&TreeMenuItem::OpenFiles));
    assert!(empty.contains(&TreeMenuItem::OpenFiles));
    assert_eq!(file.last(), Some(&TreeMenuItem::Properties));
    assert_eq!(folder.last(), Some(&TreeMenuItem::Properties));
    assert_eq!(
        folder[folder.len() - 2],
        TreeMenuItem::OpenTerminal,
        "Open in Terminal sits above Properties"
    );
    assert_eq!(
        folder[folder.len() - 3],
        TreeMenuItem::OpenFiles,
        "Open in Files sits above Open in Terminal"
    );
    assert_eq!(empty.last(), Some(&TreeMenuItem::OpenTerminal));
    assert_eq!(
        empty[empty.len() - 2],
        TreeMenuItem::OpenFiles,
        "empty space ends with Open in Files, then Open in Terminal"
    );
    assert_eq!(
        file[file.len() - 2],
        TreeMenuItem::Versions,
        "Versions sits below Open"
    );
    assert_eq!(
        file[file.len() - 3],
        TreeMenuItem::Open,
        "Open sits above Versions"
    );
    assert_eq!(tree_menu_target(false, true, 1), TreeMenuTarget::Empty);
    assert_eq!(tree_menu_target(true, true, 1), TreeMenuTarget::Folder);
    assert_eq!(tree_menu_target(true, false, 1), TreeMenuTarget::File);
    assert_eq!(tree_menu_target(true, false, 2), TreeMenuTarget::Many);
    let many = tree_menu_items(TreeMenuTarget::Many, true);
    assert!(many.contains(&TreeMenuItem::Copy));
    assert!(many.contains(&TreeMenuItem::Paste));
    assert!(many.contains(&TreeMenuItem::Delete));
    assert!(many.contains(&TreeMenuItem::Properties));
    assert!(!many.contains(&TreeMenuItem::NewFile));
    assert!(!many.contains(&TreeMenuItem::NewFolder));
    assert!(!many.contains(&TreeMenuItem::Compress));
    let zip = tree_menu_items_for(TreeMenuTarget::File, false, true, false);
    assert_eq!(zip[2], TreeMenuItem::Extract);
    assert!(!zip.contains(&TreeMenuItem::Compress));
    assert!(zip.contains(&TreeMenuItem::Open));
    let plain = tree_menu_items_for(TreeMenuTarget::File, false, false, false);
    assert_eq!(plain[2], TreeMenuItem::Compress);
    assert!(!plain.contains(&TreeMenuItem::Extract));
    assert!(!many.contains(&TreeMenuItem::Rename));
    assert!(!many.contains(&TreeMenuItem::Expand));
    assert!(!many.contains(&TreeMenuItem::Collapse));
    assert!(!many.contains(&TreeMenuItem::Versions));
    assert!(!many.contains(&TreeMenuItem::PinWorklist));
    assert!(!many.contains(&TreeMenuItem::OpenTerminal));
    assert!(!many.contains(&TreeMenuItem::Open));
    assert!(!many.contains(&TreeMenuItem::OpenFiles));
    let with_children = tree_menu_items(TreeMenuTarget::Folder, true);
    let files_at = with_children
        .iter()
        .position(|item| *item == TreeMenuItem::OpenFiles)
        .expect("Open in Files");
    let terminal_at = with_children
        .iter()
        .position(|item| *item == TreeMenuItem::OpenTerminal)
        .expect("Open in Terminal");
    let props_at = with_children
        .iter()
        .position(|item| *item == TreeMenuItem::Properties)
        .expect("Properties");
    let collapse_at = with_children
        .iter()
        .position(|item| *item == TreeMenuItem::Collapse)
        .expect("Collapse");
    assert!(collapse_at < files_at);
    assert_eq!(
        files_at + 1,
        terminal_at,
        "Open in Files sits with Open in Terminal"
    );
    assert_eq!(
        terminal_at + 1,
        props_at,
        "Open in Terminal keeps its own place above Properties"
    );
}

#[test]
fn screenshot_paste_writes_a_unique_png_in_the_folder() {
    let tmp = tree();
    let png = b"\x89PNG\r\n\x1a\nbody";
    let rel = write_screenshot(tmp.path(), Path::new("src"), "png", png).expect("png");
    assert_eq!(rel, Path::new("src/Screenshot.png"));
    assert_eq!(fs::read(tmp.path().join(&rel)).expect("bytes"), png);
    let again = write_screenshot(tmp.path(), Path::new("src"), "png", png).expect("second");
    assert_eq!(again, Path::new("src/Screenshot (1).png"));
    assert!(write_screenshot(tmp.path(), Path::new("src"), "png", b"nope").is_err());
}

#[test]
fn t8_tree_menu_paste_sensitive_iff_clipboard() {
    assert!(tree_menu_paste_sensitive(true, false, false, false));
    assert!(tree_menu_paste_sensitive(false, true, false, false));
    assert!(tree_menu_paste_sensitive(false, false, true, false));
    assert!(tree_menu_paste_sensitive(false, false, false, true));
    assert!(tree_menu_paste_sensitive(true, true, true, true));
    assert!(!tree_menu_paste_sensitive(false, false, false, false));
    assert_eq!(clipboard_image_mime(true, true), Some(IMAGE_PNG_MIME));
    assert_eq!(clipboard_image_mime(false, true), Some(IMAGE_JPEG_MIME));
    assert_eq!(screenshot_image_ext(b"\x89PNG\r\n\x1a\nrest"), Some("png"));
    assert_eq!(screenshot_image_ext(&[0xFF, 0xD8, 0xFF, 0x00]), Some("jpg"));
    assert_eq!(screenshot_image_ext(b"not an image"), None);
    let mut assembled = Vec::new();
    assert!(
        !append_screenshot_chunk(&mut assembled, b"\x89PNG", 8).expect("first"),
        "a chunk is not the end of the image"
    );
    assert!(
        !append_screenshot_chunk(&mut assembled, b"\r\n\x1a\n", 8).expect("second"),
        "a later chunk is not the end of the image"
    );
    assert!(
        append_screenshot_chunk(&mut assembled, b"", 8).expect("end"),
        "an empty chunk ends the image"
    );
    assert_eq!(assembled, b"\x89PNG\r\n\x1a\n");
    assert!(append_screenshot_chunk(&mut assembled, b"x", 8).is_err());
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let show = WINDOW
        .find("fn show_tree_context")
        .expect("show_tree_context");
    let show_end = WINDOW[show..]
        .find("fn current_tree_rel")
        .expect("current_tree_rel after show_tree_context");
    let show_body = &WINDOW[show..show + show_end];
    assert!(
        show_body.contains("sync_tree_paste_enabled"),
        "context menu enable uses OS formats helper"
    );
    let sync = WINDOW
        .find("fn sync_tree_paste_enabled")
        .expect("sync_tree_paste_enabled");
    let sync_end = WINDOW[sync..]
        .find("fn current_paste_dest")
        .expect("current_paste_dest after sync");
    let sync_body = &WINDOW[sync..sync + sync_end];
    assert!(sync_body.contains("formats()"));
    assert!(sync_body.contains("FileList"));
    assert!(sync_body.contains("URI_LIST_MIME"));
    assert!(sync_body.contains("tree_menu_paste_sensitive"));
}

#[test]
fn t9_tree_menu_maps_to_existing_actions() {
    assert_eq!(
        tree_menu_action(TreeMenuItem::NewFile),
        TreeMenuAction::CreateFile
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::NewFolder),
        TreeMenuAction::CreateDir
    );
    assert_eq!(tree_menu_action(TreeMenuItem::Copy), TreeMenuAction::Copy);
    assert_eq!(tree_menu_action(TreeMenuItem::Paste), TreeMenuAction::Paste);
    assert_eq!(
        tree_menu_action(TreeMenuItem::Rename),
        TreeMenuAction::Rename
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Delete),
        TreeMenuAction::Delete
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Versions),
        TreeMenuAction::Versions
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::PinWorklist),
        TreeMenuAction::PinWorklist
    );
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::PinWorklist),
        "tree.pin-worklist"
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Properties),
        TreeMenuAction::Properties
    );
    assert!(mgr_root_menu_disabled(TreeMenuItem::NewFile));
    assert!(mgr_root_menu_disabled(TreeMenuItem::NewFolder));
    assert!(mgr_root_menu_disabled(TreeMenuItem::Paste));
    assert!(!mgr_root_menu_disabled(TreeMenuItem::Copy));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn handle_tree_menu")
        .expect("handle_tree_menu");
    let rest = &WINDOW[start..];
    let end = rest
        .find("fn tree_menu_model")
        .unwrap_or(rest.len().min(2500));
    let body = &rest[..end];
    assert!(body.contains("prompt_tree_create"));
    let create = WINDOW
        .find("fn prompt_tree_create")
        .expect("prompt_tree_create");
    let create_body = &WINDOW[create..create + 700];
    assert!(create_body.contains("The name is created in the selected folder."));
    assert!(!create_body.contains("Paths outside the worktree and .git are refused."));
    let create_fn = &WINDOW[create
        ..WINDOW[create..]
            .find("fn tree_delete_body")
            .expect("tree_delete_body")
            + create];
    assert!(create_fn.contains("connect_name_entry_activate"));
    assert!(create_fn.contains("\"create\""));
    assert!(create_fn.contains("set_default_response(Some(\"create\"))"));
    assert!(create_fn.contains("entry.grab_focus()"));
    assert!(body.contains("tree_copy"));
    assert!(body.contains("tree_paste"));
    assert!(body.contains("prompt_tree_rename"));
    assert!(body.contains("confirm_tree_delete"));
    assert!(body.contains("open_tree_file_versions"));
    assert!(body.contains("show_tree_properties"));
    assert!(body.contains("enter_file_versions"));
    assert!(!body.contains("write_file"));
    assert!(!body.contains("git2"));
}

#[test]
fn t10_tree_menu_is_not_a_write() {
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC
        .find("pub fn tree_menu_action")
        .expect("tree_menu_action");
    let rest = &SRC[start..];
    let end = rest
        .find("/// Popover parent")
        .expect("menu host policy follows tree_menu_action");
    let body = &rest[..end];
    assert!(!body.contains("write_file"));
    assert!(!body.contains("fs::write"));
    assert!(!body.contains("git2"));
    assert!(!body.contains("hook"));
    let tmp = tree();
    assert!(matches!(
        create_file(tmp.path(), Path::new(".git"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        delete_path(tmp.path(), Path::new(".git/config")),
        Err(WorkdirError::GitDir)
    ));
}

#[test]
fn t1_tree_menu_host_is_outside_scroll() {
    assert_eq!(tree_menu_host_kind(), TreeMenuHost::OutsideScroll);
}

#[test]
fn t2_tree_menu_position_is_right() {
    assert_eq!(tree_menu_position(), TreeMenuSide::Right);
}

#[test]
fn t3_show_tree_context_parents_outside_scroll() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("insert_action_group(\"tree\""));
    assert!(WINDOW.contains("files_page"));
    assert!(WINDOW.contains("set_parent(&files_page)"));
    assert!(WINDOW.contains("set_autohide(workdir::tree_menu_autohide())"));
    assert!(WINDOW.contains("fn show_tree_context"));
    assert!(WINDOW.contains("ScrolledWindow"));
    assert!(WINDOW.contains("ancestor"));
    assert!(WINDOW.contains("set_menu_model"));
    assert!(WINDOW.contains("popup"));
    let show_tree = WINDOW
        .find("fn show_tree_context")
        .expect("show_tree_context");
    let show_tree_body = &WINDOW[show_tree..show_tree + 1200];
    assert!(
        !show_tree_body.contains("unparent"),
        "the Files menu stays parented on the page"
    );
    assert!(!WINDOW.contains("set_parent(parent)"));
    assert!(!tree_menu_autohide());
    assert!(WINDOW.contains("fn wire_tree_menu_outside_dismiss"));
    assert!(WINDOW.contains("picker_host.add_controller(dismiss)"));
    assert!(WINDOW.contains("is_ancestor(&picked)"));
    let dismiss = WINDOW
        .find("fn wire_tree_menu_outside_dismiss")
        .expect("outside dismiss");
    let dismiss_body = &WINDOW[dismiss
        ..WINDOW
            .find("fn wire_tree_menu_app_inactive")
            .expect("app inactive")];
    assert!(dismiss_body.contains("PropagationPhase::Capture"));
    assert!(WINDOW.contains("fn wire_tree_menu_app_inactive"));
    assert!(WINDOW.contains("connect_is_active_notify"));
    assert!(WINDOW.contains("wire_tree_menu_app_inactive(reload, window)"));
    assert_eq!(tree_menu_action_name(TreeMenuItem::Copy), "tree.copy");
    assert!(tree_menu_action_name(TreeMenuItem::NewFile).starts_with("tree."));
}

#[test]
fn t4_tree_nav_len_after_menu_host() {
    assert_eq!(tree_nav_len(0), 0);
    assert_eq!(tree_nav_len(3), 3);
}

#[test]
fn t5_rename_path_changes_basename_and_jails() {
    let tmp = tree();
    let dest = rename_path(tmp.path(), Path::new("README.md"), "NOTES.md").expect("rename");
    assert_eq!(dest, PathBuf::from("NOTES.md"));
    assert!(!tmp.path().join("README.md").exists());
    assert_eq!(
        fs::read_to_string(tmp.path().join("NOTES.md")).expect("read"),
        "hi\n"
    );
    assert!(matches!(
        rename_path(tmp.path(), Path::new("NOTES.md"), ".git"),
        Err(WorkdirError::InvalidName)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new("NOTES.md"), ".."),
        Err(WorkdirError::InvalidName)
    ));
    fs::write(tmp.path().join("src/lib.rs"), "x").expect("exist");
    assert!(matches!(
        rename_path(tmp.path(), Path::new("src/main.rs"), "lib.rs"),
        Err(WorkdirError::Exists)
    ));
    assert!(matches!(
        rename_path(tmp.path(), Path::new(""), "x"),
        Err(WorkdirError::InvalidName)
    ));
}

#[test]
fn t6_rename_path_has_no_git2() {
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub fn rename_path").expect("rename_path");
    let rest = &SRC[start..];
    let end = rest.find("pub fn retarget_rel").expect("retarget_rel");
    let body = &rest[..end];
    assert!(!body.contains("git2"));
    assert!(!body.contains("Command"));
    assert!(!body.contains("hook"));
    assert!(body.contains("fs::rename"));
}

#[test]
fn t7_rename_is_on_file_menu_not_empty() {
    assert!(tree_menu_items(TreeMenuTarget::File, false).contains(&TreeMenuItem::Rename));
    assert!(!tree_menu_items(TreeMenuTarget::Empty, false).contains(&TreeMenuItem::Rename));
    assert!(tree_menu_locked_hides(TreeMenuItem::Rename, true));
    assert!(tree_menu_locked_hides(TreeMenuItem::Delete, true));
    assert!(!tree_menu_locked_hides(TreeMenuItem::Copy, true));
    assert!(!tree_menu_locked_hides(TreeMenuItem::Delete, false));
    assert!(!tree_menu_locked_hides(TreeMenuItem::Rename, false));
}

#[test]
fn t8_f2_without_mods_is_rename() {
    assert_eq!(
        tree_edit_key(false, false, false, false, EditKey::F2),
        Some(TreeEdit::Rename)
    );
    assert_eq!(tree_edit_key(false, true, false, false, EditKey::F2), None);
    assert_eq!(tree_edit_key(true, false, false, false, EditKey::F2), None);
    assert_eq!(
        retarget_rel(Path::new("src/main.rs"), Path::new("src"), Path::new("lib")),
        PathBuf::from("lib/main.rs")
    );
    assert_eq!(
        retarget_rel(Path::new("README.md"), Path::new("src"), Path::new("lib")),
        PathBuf::from("README.md")
    );
}

#[test]
fn t9_rename_is_jailed_write() {
    let tmp = tree();
    assert!(matches!(
        rename_path(tmp.path(), Path::new(".git/HEAD"), "x"),
        Err(WorkdirError::GitDir)
    ));
    assert!(tmp.path().join(".git").exists());
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub fn rename_path").expect("rename_path");
    let rest = &SRC[start..];
    let end = rest.find("pub fn retarget_rel").expect("retarget_rel");
    let body = &rest[..end];
    assert!(!body.contains("hook"));
    assert!(!body.contains("smudge"));
}

#[test]
fn t10_ctrl_n_is_new_file_ctrl_shift_n_is_folder() {
    assert_eq!(
        tree_create_key(true, false, false, false, true),
        Some(TreeCreate::File)
    );
    assert_eq!(
        tree_create_key(true, true, false, false, true),
        Some(TreeCreate::Folder)
    );
    assert_eq!(tree_create_key(false, false, false, false, true), None);
    assert_eq!(tree_create_key(true, false, true, false, true), None);
}

#[test]
fn t11_delete_without_ctrl_is_still_delete() {
    assert_eq!(
        tree_edit_key(false, false, false, false, EditKey::Delete),
        Some(TreeEdit::Delete)
    );
    assert_eq!(
        tree_edit_key(true, false, false, false, EditKey::Delete),
        None
    );
}

#[test]
fn t12_new_window_is_not_ctrl_n() {
    const MAIN: &str = include_str!("../main.rs");
    assert!(MAIN.contains("win.tree-new-file"));
    assert!(MAIN.contains("<Control>n"));
    assert!(MAIN.contains("win.tree-new-folder"));
    assert!(!MAIN.contains("app.set_accels_for_action(\"app.new-window\""));
}

#[test]
fn primary_menu_open_repository_toggles_list() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("\"_Open Repository\""));
    assert!(WINDOW.contains("\"win.open-repository-list\""));
    assert!(WINDOW.contains("\"<Control>o\""));
    let file_sec = WINDOW
        .find("menu.append_section(None, &file_section)")
        .expect("file section");
    let theme_sec = WINDOW
        .find("menu.append_section(None, &theme_section)")
        .expect("theme section");
    let account_sec = WINDOW
        .find("menu.append_section(None, &account_menu)")
        .expect("account section");
    let archive_sec = WINDOW
        .find("menu.append_section(None, &archive_section)")
        .expect("archive section");
    let window_sec = WINDOW
        .find("menu.append_section(None, &window_section)")
        .expect("window section");
    assert!(
        theme_sec < file_sec
            && file_sec < account_sec
            && account_sec < archive_sec
            && archive_sec < window_sec,
        "menu order is theme, Open Repository, Repository Center, Archive, window"
    );
    assert!(WINDOW.contains("\"_Archived Repositories…\""));
    assert!(WINDOW.contains("\"_Export Repository…\""));
    assert!(!WINDOW.contains("\"_Archive\""));
    assert!(!WINDOW.contains("\"Archive & _Close\""));
    assert!(!WINDOW.contains("\"Close _Repository\""));
    assert!(!WINDOW.contains("archive-freshness"));
    assert!(!WINDOW.contains("refill_archive_section"));
    assert!(!WINDOW.contains("Archive and _Close"));
    use gtk::prelude::MenuModelExt;
    let section = crate::window::main_menu_archive_section();
    assert_eq!(section.n_items(), 2);
    assert!(WINDOW.contains("\"win.github-catalog\""));
    assert!(WINDOW.contains("\"<Control>o\""));
    const MAIN_ACCEL: &str = include_str!("../main.rs");
    assert!(MAIN_ACCEL.contains("\"<Control><Shift>o\""));
    assert!(WINDOW.contains("github::AccountChrome::CATALOG_LABEL"));
    assert!(!WINDOW.contains("signed_in_label(&login)"));
    assert!(!WINDOW.contains("_Open Repository…"));
    assert!(WINDOW.contains("\"_Close Repository\""));
    assert!(WINDOW.contains("\"win.close-repository\""));
    assert!(!WINDOW.contains("Some(\"_Fetch\")"));
    assert!(!WINDOW.contains("Some(\"_Push\")"));
    assert!(!WINDOW.contains("Some(\"Recent\")"));
    assert!(!WINDOW.contains("_New Window"));
    assert!(!WINDOW.contains("fill_recent_menu"));
}

#[test]
fn t13_shortcuts_overlay_lists_new_file_not_new_window() {
    const CHROME: &str = include_str!("../app/chrome.rs");
    assert!(CHROME.contains("Repository Center"));
    assert!(CHROME.contains("<Ctrl>O"));
    assert!(CHROME.contains("<Ctrl><Shift>o"));
    assert!(CHROME.contains("New file"));
    assert!(CHROME.contains("<Ctrl>n"));
    assert!(CHROME.contains("New folder"));
    assert!(CHROME.contains("<Ctrl><Shift>n"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("tooltip_with_shortcut(\"New file\", \"<Control>n\")"));
    assert!(WINDOW.contains("tooltip_with_shortcut("));
    assert!(WINDOW.contains("\"New folder\""));
    assert!(WINDOW.contains("\"<Control><Shift>n\""));
    assert!(CHROME.contains("Rename"));
    let general_start = CHROME.find("title(\"General\")").expect("general");
    let general = &CHROME[general_start..CHROME.find("title(\"GitHub\")").unwrap_or(CHROME.len())];
    assert!(!general.contains("New window"));
    assert!(!general.contains("<Ctrl>N"));
}

#[test]
fn files_empty_notice_is_only_an_open_unfiltered_list() {
    assert!(files_empty_visible(0, false, true));
    assert!(!files_empty_visible(0, true, true));
    assert!(!files_empty_visible(1, false, true));
    assert!(!files_empty_visible(0, false, false));
    const WORKDIR: &str = include_str!("workdir.rs");
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WORKDIR.contains("Empty Repository"));
    assert!(WORKDIR.contains("Create a File (Ctrl+N) or a Folder (Ctrl+Shift+N)."));
    assert!(WINDOW.contains("FILES_EMPTY_TITLE"));
    assert!(WINDOW.contains("FILES_EMPTY_BODY"));
    assert!(WINDOW.contains("fn sync_files_empty"));
    assert!(WINDOW.contains("add_overlay(&files_empty)"));
    let fill = WINDOW
        .find("pub(crate) fn fill_tree_rows")
        .expect("fill_tree_rows");
    let body = &WINDOW[fill..WINDOW.find("fn tree_folder_icon_name").expect("icon")];
    assert!(body.contains("listbox_file_count"));
    assert!(body.contains("widgets == count"));
    assert!(body.contains("sync_files_empty"));
}

#[test]
fn t1_tree_filter_whitespace_is_inactive() {
    assert!(!tree_filter_active(""));
    assert!(!tree_filter_active("   \t"));
    assert!(tree_filter_active("*.md"));
    assert!(tree_path_matches(Path::new("src/main.rs"), "   "));
}

#[test]
fn t2_tree_filter_ordered_substrings() {
    assert!(tree_path_matches(Path::new("src/main.rs"), "src main"));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "main src"));
    assert!(tree_path_matches(Path::new("src/main.rs"), "src"));
}

#[test]
fn t3_tree_filter_glob_md() {
    assert!(tree_path_matches(Path::new("README.md"), "*.md"));
    assert!(tree_path_matches(Path::new("docs/a.md"), "*.md"));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "*.md"));
    assert!(tree_path_matches(Path::new("src/main.rs"), "*.rs"));
}

#[test]
fn t1_tree_filter_glob_prefix_md() {
    assert!(tree_path_matches(Path::new("README.md"), "*.m"));
    assert!(tree_path_matches(Path::new("docs/a.md"), "*.m"));
    assert!(tree_path_matches(Path::new("README.md"), "*.md"));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "*.m"));
}

#[test]
fn t2_tree_filter_glob_md_still_exact_enough() {
    assert!(tree_path_matches(Path::new("README.md"), "*.md"));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "*.md"));
}

#[test]
fn t3_tree_filter_glob_rs_not_md() {
    assert!(!tree_path_matches(Path::new("README.md"), "*.rs"));
    assert!(tree_path_matches(Path::new("src/main.rs"), "*.rs"));
}

#[test]
fn t4_tree_filter_ordered_substrings_still_hold() {
    assert!(tree_path_matches(Path::new("src/main.rs"), "src main"));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "main src"));
}

#[test]
fn t4_tree_filter_readme_and_md() {
    assert!(tree_path_matches(
        Path::new("docs/README.md"),
        "readme *.md"
    ));
    assert!(!tree_path_matches(
        Path::new("docs/README.txt"),
        "readme *.md"
    ));
    assert!(!tree_path_matches(Path::new("src/main.rs"), "readme *.md"));
}

#[test]
fn t5_tree_filter_case_insensitive() {
    assert!(tree_path_matches(Path::new("README.md"), "ReadMe"));
    assert!(tree_path_matches(Path::new("src/Main.rs"), "SRC *.RS"));
}

#[test]
fn t6_tree_filter_keeps_ancestors_drops_empty() {
    let files = [
        PathBuf::from("README.md"),
        PathBuf::from("src/main.rs"),
        PathBuf::from("docs/guide.md"),
        PathBuf::from("empty/never.rs"),
    ];
    let mut open = HashSet::new();
    open.insert(PathBuf::from("docs"));
    let rows = filter_tree_rows(&files, "*.md", &open);
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("README.md")));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("docs") && row.node.is_dir && row.expanded));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("docs/guide.md") && row.depth == 1));
    assert!(!rows.iter().any(|row| row.node.rel == Path::new("src")));
    assert!(!rows.iter().any(|row| row.node.rel == Path::new("empty")));
    assert!(!rows
        .iter()
        .any(|row| row.node.rel == Path::new("src/main.rs")));
    assert!(filter_tree_rows(&files, "   ", &HashSet::new()).is_empty());
}

#[test]
fn t7_tree_filter_dirs_first() {
    let files = [
        PathBuf::from("zeta.txt"),
        PathBuf::from("alpha/a.rs"),
        PathBuf::from("beta/b.rs"),
    ];
    let mut open = HashSet::new();
    open.insert(PathBuf::from("alpha"));
    open.insert(PathBuf::from("beta"));
    let rows = filter_tree_rows(&files, "*", &open);
    assert!(rows[0].node.is_dir);
    assert_eq!(rows[0].node.name, "alpha");
    let names: Vec<&str> = rows.iter().map(|row| row.node.name.as_str()).collect();
    let alpha = names.iter().position(|n| *n == "alpha").expect("alpha");
    let beta = names.iter().position(|n| *n == "beta").expect("beta");
    let zeta = names.iter().position(|n| *n == "zeta.txt").expect("zeta");
    assert!(alpha < beta);
    assert!(beta < zeta);
    assert!(rows
        .iter()
        .any(|row| row.node.name == "zeta.txt" && !row.node.is_dir));
}

#[test]
fn t8_list_all_files_skips_git_no_git2() {
    let tmp = tree();
    fs::create_dir_all(tmp.path().join("docs")).expect("docs");
    fs::write(tmp.path().join("docs/note.md"), "n\n").expect("note");
    fs::write(tmp.path().join(".git/HEAD"), "ref\n").expect("head");
    let files = list_all_files(tmp.path()).expect("list");
    assert!(files.iter().any(|p| p == Path::new("README.md")));
    assert!(files.iter().any(|p| p == Path::new("src/main.rs")));
    assert!(files.iter().any(|p| p == Path::new("docs/note.md")));
    assert!(files.iter().all(|p| !p.starts_with(".git")));
    assert!(files.iter().all(|p| p.file_name().is_some()));
    const SRC: &str = include_str!("workdir.rs");
    let start = SRC.find("pub fn list_all_files").expect("list_all_files");
    let rest = &SRC[start..];
    let end = rest.find("pub fn filter_tree_rows").unwrap_or(400);
    let body = &rest[..end];
    assert!(!body.contains("git2"));
    assert!(!body.contains("Command"));
}

#[test]
fn t9_tree_filter_entry_is_left_of_icons() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("let tree_filter").expect("tree_filter");
    let chunk = &WINDOW[start..WINDOW.find("let tab_bar").unwrap_or(start + 1200)];
    let filter_at = chunk
        .find("tree_actions.append(&tree_filter)")
        .expect("filter pack");
    let icons_at = chunk
        .find("tree_actions.append(&tree_icons)")
        .expect("icons pack");
    assert!(filter_at < icons_at);
    assert!(chunk.contains("tree_icons.append(&new_file)"));
    assert!(chunk.contains("tree_icons.append(&new_folder)"));
    assert!(
        !chunk.contains("tree_icons.append(&delete_file)"),
        "the trash button leaves the Files bar"
    );
    let sync_at = chunk
        .find("tree_icons.append(&repo_tree_sync)")
        .expect("repository search control");
    let file_at = chunk
        .find("tree_icons.append(&new_file)")
        .expect("new file");
    let folder_at = chunk
        .find("tree_icons.append(&new_folder)")
        .expect("new folder");
    assert!(
        sync_at < file_at && file_at < folder_at,
        "repository search sits before New file and New folder"
    );
}

#[test]
fn repository_tree_sync_uses_the_full_search() {
    let files = [
        PathBuf::from("docs/note.txt"),
        PathBuf::from("docs/short.txt"),
        PathBuf::from("readme.md"),
    ];
    let rows = [
        RepoFileRow {
            path: "docs/note.txt".to_string(),
            bytes: 200,
            lines: 2,
            characters: 40,
            longest_line: 200,
            tracked: true,
            text: true,
            modified: 0,
        },
        RepoFileRow {
            path: "docs/short.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: 0,
        },
        RepoFileRow {
            path: "readme.md".to_string(),
            bytes: 8,
            lines: 1,
            characters: 8,
            longest_line: 8,
            tracked: true,
            text: true,
            modified: 0,
        },
    ];
    let mut open = HashSet::new();
    open.insert(PathBuf::from("docs"));
    let shown = files_tree_rows(
        &files,
        &rows,
        true,
        "*.md",
        &RepoFindQuery::default(),
        &open,
    );
    let paths: Vec<&Path> = shown.iter().map(|row| row.node.rel.as_path()).collect();
    assert_eq!(
        paths,
        vec![
            Path::new("docs"),
            Path::new("docs/note.txt"),
            Path::new("docs/short.txt"),
            Path::new("readme.md"),
        ],
        "a fresh search lists the short files the old floors removed"
    );
    let mut hits = HashMap::new();
    hits.insert("docs/short.txt".to_string(), 2);
    hits.insert("docs/note.txt".to_string(), 0);
    let deep = files_tree_rows(
        &files,
        &rows,
        true,
        "",
        &RepoFindQuery {
            longest_over: 10_000,
            lines_over: 10_000,
            deep_hits: Some(hits),
            ..RepoFindQuery::default()
        },
        &open,
    );
    let deep_paths: Vec<&Path> = deep.iter().map(|row| row.node.rel.as_path()).collect();
    assert_eq!(
        deep_paths,
        vec![Path::new("docs"), Path::new("docs/short.txt")],
        "a file with no matches stays out of the tree"
    );
}

#[test]
fn t10_sidebar_keys_proceed_in_tree_filter() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn handle_sidebar_key")
        .expect("handle_sidebar_key");
    let rest = &WINDOW[start..];
    let end = rest.find("fn handle_changes_sidebar_key").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("focus_in_area"));
    assert!(WINDOW.contains("\"repo-tree-filter\""));
}

#[test]
fn t11_refresh_tree_filters_from_index() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("fn apply_tree_rows"));
    let start = WINDOW.find("fn apply_tree_rows").expect("apply_tree_rows");
    let rest = &WINDOW[start..];
    let end = rest.find("fn fill_tree_rows").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("tree_index"));
    assert!(body.contains("list_all_files"));
    assert!(body.contains("filter_tree_rows"));
    assert!(WINDOW.contains("tree_filter.connect_changed"));
}

#[test]
fn t12_tree_filter_does_not_steal_ctrl_f() {
    const CHROME: &str = include_str!("../app/chrome.rs");
    assert!(CHROME.contains("Find"));
    assert!(CHROME.contains("<Ctrl>f"));
    let tree_start = CHROME.find("title(\"Files\")").expect("tree group");
    let tree = &CHROME[tree_start..CHROME.find("title(\"History\")").unwrap_or(CHROME.len())];
    assert!(tree.contains("Filter files"));
    assert!(tree.contains("<Ctrl><Shift>f"));
    assert!(tree.contains("Find"));
    assert!(tree.contains("<Ctrl>f"));
    const MAIN: &str = include_str!("../main.rs");
    assert!(MAIN.contains("win.filter-files"));
    assert!(MAIN.contains("<Control><Shift>f"));
    assert!(MAIN.contains("win.find"));
    assert!(MAIN.contains("<Control>f"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let focus = WINDOW
        .find("fn focus_files_filter")
        .expect("focus_files_filter");
    let focus_body = &WINDOW[focus
        ..WINDOW[focus..]
            .find("fn activate_github_tab")
            .expect("github")
            + focus];
    assert!(focus_body.contains("activate_files_tab"));
    assert!(focus_body.contains("tree_filter"));
    assert!(focus_body.contains("grab_focus"));
}

#[test]
fn repository_search_chord_is_ctrl_alt_f() {
    const MAIN: &str = include_str!("../main.rs");
    assert!(
        MAIN.contains("win.repo-search"),
        "Ctrl+Alt+F is win.repo-search"
    );
    assert!(MAIN.contains("<Control><Alt>f"), "the chord is Ctrl+Alt+F");
    assert!(MAIN.contains("win.filter-files"));
    assert!(MAIN.contains("<Control><Shift>f"));
    let table = crate::pane::tools_capture_accel_table();
    let row = table
        .iter()
        .find(|row| row.action == "win.repo-search")
        .expect("repo-search is suspended while the terminal is focused");
    assert_eq!(row.normally, &["<Control><Alt>f"]);
    assert!(
        row.while_terminal.is_empty(),
        "Ctrl+Alt+F stays with the terminal"
    );
    const FILES: &str = include_str!("../app/window/files_changes.rs");
    assert!(
        FILES.contains("tooltip_with_shortcut("),
        "the sidebar button names its shortcut"
    );
    assert!(
        FILES.contains("\"Repository search\""),
        "the button label stays Repository search"
    );
    assert!(
        FILES.contains("\"<Control><Alt>f\""),
        "the tooltip names Ctrl+Alt+F"
    );
    const CHROME: &str = include_str!("../app/chrome.rs");
    let tree_start = CHROME.find("title(\"Files\")").expect("Files shortcuts");
    let tree = &CHROME[tree_start..CHROME.find("title(\"History\")").unwrap_or(CHROME.len())];
    assert!(tree.contains("Repository search"));
    assert!(tree.contains("<Ctrl><Alt>f"));
    assert!(tree.contains("Filter files"));
    assert!(tree.contains("<Ctrl><Shift>f"));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn activate_repo_search")
        .expect("activate_repo_search");
    let body = &WINDOW[start
        ..WINDOW[start..]
            .find("\nfn ")
            .map(|end| start + end)
            .unwrap_or(WINDOW.len())];
    assert!(body.contains("opened_repo"));
    assert!(body.contains("activate_files_tab"));
    assert!(body.contains("repo_tree_sync"));
    assert!(body.contains("set_active"));
    assert!(body.contains("tree_filter"));
    assert!(body.contains("grab_focus"));
    let chrome = WINDOW
        .find("fn sync_repo_chrome")
        .expect("sync_repo_chrome");
    let chrome_body = &WINDOW[chrome
        ..WINDOW[chrome..]
            .find("\nfn ")
            .map(|end| chrome + end)
            .unwrap_or(WINDOW.len())];
    assert!(
        chrome_body.contains("repo_search.set_enabled(visible)"),
        "the chord is off until a repository is open"
    );
}

#[test]
fn t5_tree_filter_collapsed_hides_nested() {
    let files = [
        PathBuf::from("README.md"),
        PathBuf::from("src/main.rs"),
        PathBuf::from("docs/guide.md"),
        PathBuf::from("empty/never.rs"),
    ];
    let rows = filter_tree_rows(&files, "*.md", &HashSet::new());
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("README.md")));
    assert!(rows
        .iter()
        .any(|row| { row.node.rel == Path::new("docs") && row.node.is_dir && !row.expanded }));
    assert!(!rows
        .iter()
        .any(|row| row.node.rel == Path::new("docs/guide.md")));
    assert!(!rows.iter().any(|row| row.node.rel == Path::new("src")));
    assert!(!rows.iter().any(|row| row.node.rel == Path::new("empty")));
}

#[test]
fn t6_tree_filter_expanded_shows_nested() {
    let files = [
        PathBuf::from("README.md"),
        PathBuf::from("docs/guide.md"),
        PathBuf::from("src/main.rs"),
    ];
    let mut open = HashSet::new();
    open.insert(PathBuf::from("docs"));
    let rows = filter_tree_rows(&files, "*.md", &open);
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("docs") && row.expanded));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("docs/guide.md") && row.depth == 1));
}

#[test]
fn t7_tree_menu_expand_only_on_a_folder_with_children() {
    let shown = tree_menu_items(TreeMenuTarget::Folder, true);
    assert!(shown.contains(&TreeMenuItem::Expand));
    assert!(shown.contains(&TreeMenuItem::Collapse));
    let expand_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::Expand)
        .expect("Expand");
    let collapse_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::Collapse)
        .expect("Collapse");
    let props_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::Properties)
        .expect("Properties");
    assert!(expand_at < collapse_at && collapse_at < props_at);
    for (target, children) in [
        (TreeMenuTarget::Folder, false),
        (TreeMenuTarget::File, true),
        (TreeMenuTarget::File, false),
        (TreeMenuTarget::Empty, true),
        (TreeMenuTarget::Empty, false),
        (TreeMenuTarget::Many, true),
    ] {
        let items = tree_menu_items(target, children);
        assert!(
            !items.contains(&TreeMenuItem::Expand),
            "{target:?} children={children}"
        );
        assert!(
            !items.contains(&TreeMenuItem::Collapse),
            "{target:?} children={children}"
        );
    }
}

#[test]
fn t8_tree_menu_expand_collapse_action_names() {
    assert_eq!(tree_menu_action_name(TreeMenuItem::Expand), "tree.expand");
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::Collapse),
        "tree.collapse"
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Expand),
        TreeMenuAction::Expand
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Collapse),
        TreeMenuAction::Collapse
    );
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::Versions),
        "tree.versions"
    );
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::Properties),
        "tree.properties"
    );
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::OpenTerminal),
        "tree.open-terminal"
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::OpenTerminal),
        TreeMenuAction::OpenTerminal
    );
    assert_eq!(tree_menu_action_name(TreeMenuItem::Open), "tree.open");
    assert_eq!(tree_menu_action(TreeMenuItem::Open), TreeMenuAction::Open);
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::OpenFiles),
        "tree.open-files"
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::OpenFiles),
        TreeMenuAction::OpenFiles
    );
    assert_eq!(
        tree_menu_action_name(TreeMenuItem::Activate),
        "tree.activate"
    );
    assert_eq!(
        tree_menu_action(TreeMenuItem::Activate),
        TreeMenuAction::Activate
    );
    let shown = tree_menu_items_for(TreeMenuTarget::Folder, true, false, true);
    let files_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::OpenFiles)
        .expect("Open in Files");
    let activate_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::Activate)
        .expect("Activate");
    let terminal_at = shown
        .iter()
        .position(|item| *item == TreeMenuItem::OpenTerminal)
        .expect("Open in Terminal");
    assert_eq!(files_at + 1, terminal_at);
    assert_eq!(terminal_at + 1, activate_at);
    assert!(
        !tree_menu_items_for(TreeMenuTarget::Folder, true, false, false)
            .contains(&TreeMenuItem::Activate)
    );
    assert!(
        !tree_menu_items_for(TreeMenuTarget::File, false, false, true)
            .contains(&TreeMenuItem::Activate)
    );
}

#[test]
fn venv_look_runs_once_until_the_directory_mtime_changes() {
    let tmp = tempfile::tempdir().expect("temp");
    fs::create_dir_all(tmp.path().join(".git")).expect("git");
    fs::create_dir_all(tmp.path().join("lab/bin")).expect("lab");
    fs::write(tmp.path().join("lab/pyvenv.cfg"), "home = /usr\n").expect("cfg");
    fs::write(tmp.path().join("lab/bin/activate"), "export VIRTUAL_ENV\n").expect("activate");
    fs::create_dir_all(tmp.path().join("notes")).expect("notes");
    let mtime = fs::metadata(tmp.path().join("lab"))
        .expect("meta")
        .modified()
        .expect("mtime");
    let mut cache = VenvCache::default();
    reset_venv_looks();
    let found = cache.mark(tmp.path(), Path::new("lab"), mtime);
    assert!(found.environment);
    assert!(found.activate);
    assert!(cache.activates(Path::new("lab")));
    let again = cache.mark(tmp.path(), Path::new("lab"), mtime);
    assert_eq!(again, found);
    assert_eq!(venv_looks(), 1);
    let plain_mtime = fs::metadata(tmp.path().join("notes"))
        .expect("notes meta")
        .modified()
        .expect("notes mtime");
    let plain = cache.mark(tmp.path(), Path::new("notes"), plain_mtime);
    assert!(!plain.environment);
    assert!(!plain.activate);
    assert!(!cache.activates(Path::new("notes")));
    let _ = cache.mark(tmp.path(), Path::new("notes"), plain_mtime);
    assert_eq!(venv_looks(), 2);
    fs::remove_file(tmp.path().join("lab/bin/activate")).expect("drop activate");
    let kept = cache.mark(tmp.path(), Path::new("lab"), mtime);
    assert!(kept.activate);
    assert_eq!(venv_looks(), 2);
    let later = mtime + std::time::Duration::from_secs(5);
    let repaired = cache.mark(tmp.path(), Path::new("lab"), later);
    assert!(repaired.environment);
    assert!(!repaired.activate);
    assert_eq!(venv_looks(), 3);
    assert_eq!(
        crate::pane::terminal_activate_line("lab"),
        "source 'lab/bin/activate'"
    );
    assert_eq!(
        crate::pane::terminal_activate_line("my lab"),
        "source 'my lab/bin/activate'"
    );
}

#[test]
fn terminal_open_dir_uses_the_folder_or_the_root_and_refuses_an_escape() {
    let tmp = tree();
    let root = tmp.path().canonicalize().expect("root");
    assert_eq!(
        terminal_open_dir(tmp.path(), Path::new("")).expect("root"),
        root
    );
    let src = terminal_open_dir(tmp.path(), Path::new("src")).expect("src");
    assert_eq!(src, root.join("src"));
    assert!(matches!(
        terminal_open_dir(tmp.path(), Path::new("README.md")),
        Err(WorkdirError::NotFound)
    ));
    fs::create_dir(tmp.path().join("nested")).expect("nested");
    symlink(tmp.path().join("nested"), tmp.path().join("linkdir")).expect("linkdir");
    assert_eq!(
        terminal_open_dir(tmp.path(), Path::new("linkdir")).expect("inside link"),
        root.join("nested")
    );
    symlink(
        tmp.path().join("missing-dir"),
        tmp.path().join("dangling-dir"),
    )
    .expect("dangling");
    assert!(matches!(
        terminal_open_dir(tmp.path(), Path::new("dangling-dir")),
        Err(WorkdirError::Outside)
    ));
    let outside = tempfile::tempdir().expect("outside");
    symlink(outside.path(), tmp.path().join("escape")).expect("escape");
    assert!(matches!(
        terminal_open_dir(tmp.path(), Path::new("escape")),
        Err(WorkdirError::Outside)
    ));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let open = WINDOW
        .find("fn open_tree_in_terminal")
        .expect("open_tree_in_terminal");
    let open_body = &WINDOW[open..open + 700];
    assert!(open_body.contains("terminal_open_dir"));
    assert!(open_body.contains("open_tools_terminal_at"));
    let host = WINDOW
        .find("fn open_tools_terminal_at")
        .expect("open_tools_terminal_at");
    let host_end = WINDOW[host..]
        .find("pub(crate) fn activate_close_tools_tab")
        .expect("activate_close_tools_tab");
    let host_body = &WINDOW[host..host + host_end];
    assert!(host_body.contains("add_tools_terminal_tab_in(reload, true, Some(cwd))"));
    assert!(!host_body.contains("spawn_async"));
    let spawn = include_str!("../host/linux/common/tools/terminal.rs");
    assert_eq!(spawn.matches("spawn_async").count(), 1);
}

#[test]
fn open_in_files_launches_gio_on_the_jailed_directory() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let open = WINDOW
        .find("fn open_tree_in_files")
        .expect("open_tree_in_files");
    let open_end = WINDOW[open..]
        .find("fn launch_gnome_files")
        .expect("launch_gnome_files");
    let open_body = &WINDOW[open..open + open_end];
    assert!(open_body.contains("terminal_open_dir"));
    assert!(open_body.contains("launch_gnome_files"));
    assert!(open_body.contains("Could not open in Files:"));
    let launch = WINDOW
        .find("fn launch_gnome_files")
        .expect("launch_gnome_files");
    let launch_end = WINDOW[launch..]
        .find("fn gnome_files_failure")
        .expect("gnome_files_failure");
    let launch_body = &WINDOW[launch..launch + launch_end];
    assert!(launch_body.contains("Command::new(\"gio\")"));
    assert!(launch_body.contains(".arg(\"open\")"));
    assert!(launch_body.contains(".arg(dir)"));
    assert!(!launch_body.contains("Command::new(\"sh\")"));
    assert!(!launch_body.contains("Command::new(\"bash\")"));
    let files_tree = include_str!("../host/linux/common/ui/files_tree.rs");
    assert_eq!(files_tree.matches("Command::new(\"gio\")").count(), 1);
    let model = files_tree
        .find("pub(crate) fn tree_menu_model")
        .expect("tree_menu_model");
    let model_end = files_tree[model..]
        .find("\npub(crate) fn sync_repo_tab")
        .expect("sync_repo_tab");
    let model_body = &files_tree[model..model + model_end];
    assert!(model_body.contains("TreeMenuItem::OpenFiles"));
    assert!(model_body.contains("TreeMenuItem::OpenTerminal => 7"));
    let open_file = WINDOW.find("fn open_tree_file").expect("open_tree_file");
    let open_file_end = WINDOW[open_file..]
        .find("fn open_tree_in_files")
        .expect("open_tree_in_files");
    let open_file_body = &WINDOW[open_file..open_file + open_file_end];
    assert!(open_file_body.contains("present_native_open"));
    assert!(!open_file_body.contains("Command::new"));
    assert!(model_body.contains("\"Open in Files\""));
    let status = std::process::Command::new("false").status().expect("false");
    assert_eq!(
        crate::host::linux::common::ui::files_tree::gnome_files_failure(
            status,
            b"\n  No application is registered \nmore\n"
        ),
        "No application is registered"
    );
    let empty = crate::host::linux::common::ui::files_tree::gnome_files_failure(status, b" \n");
    assert!(empty.starts_with("gio open exited "), "{empty}");
}

#[test]
fn tree_properties_reads_jailed_metadata() {
    let tmp = tree();
    let file = load_path_properties(tmp.path(), Path::new("README.md")).expect("file");
    assert_eq!(file.name, "README.md");
    assert_eq!(file.kind, PathKind::File);
    assert_eq!(file.size, 3);
    assert_eq!(file.child_count, None);
    let home = std::env::var_os("HOME");
    let workdir_abs = tmp.path().canonicalize().expect("canon");
    assert_eq!(
        file.location,
        home_relative_path(&workdir_abs, home.as_deref().map(Path::new))
    );
    assert_eq!(
        format_properties_size(file.kind, file.size, file.child_count),
        "3 bytes"
    );
    let folder = load_path_properties(tmp.path(), Path::new("src")).expect("folder");
    assert_eq!(folder.kind, PathKind::Folder);
    assert_eq!(folder.child_count, Some(1));
    assert_eq!(
        format_properties_size(folder.kind, folder.size, folder.child_count),
        "1 item"
    );
    assert!(matches!(
        load_path_properties(tmp.path(), Path::new(".git")),
        Err(WorkdirError::GitDir)
    ));
    assert!(matches!(
        load_path_properties(tmp.path(), Path::new("..")),
        Err(WorkdirError::Outside | WorkdirError::InvalidName)
    ));
    let combined = combine_path_properties(&[file.clone(), folder.clone()]).expect("combine");
    assert_eq!(combined.count, 2);
    assert_eq!(combined.name, "2 items");
    assert_eq!(combined.files, 1);
    assert_eq!(combined.folders, 1);
    assert_eq!(combined_kind_label(&combined), "1 file, 1 folder");
    assert_eq!(combined_size_label(&combined), "3 bytes");
    assert_eq!(file.location, folder.location);
    assert_eq!(combined.location, file.location);
    let one = combine_path_properties(&[file.clone()]).expect("one");
    assert_eq!(one.name, "README.md");
    assert_eq!(combined_kind_label(&one), "File");
    assert_eq!(combined_or_mixed(None), "Mixed");
    let nested = load_path_properties(tmp.path(), Path::new("src/main.rs")).expect("nested");
    let mixed = combine_path_properties(&[file, nested]).expect("mixed");
    assert_eq!(mixed.location, "Multiple locations");
}

#[test]
fn tree_properties_format_mode_and_size() {
    assert_eq!(
        home_relative_path(
            Path::new("/home/stubb/code/git-manager"),
            Some(Path::new("/home/stubb"))
        ),
        "~/code/git-manager"
    );
    assert_eq!(
        home_relative_path(Path::new("/home/stubb"), Some(Path::new("/home/stubb"))),
        "~"
    );
    assert_eq!(
        home_relative_path(Path::new("/tmp/repo"), Some(Path::new("/home/stubb"))),
        "/tmp/repo"
    );
    assert_eq!(format_unix_mode(0o100644), "rw-r--r-- (644)");
    assert_eq!(format_unix_mode(0o755), "rwxr-xr-x (755)");
    assert_eq!(format_byte_size(1), "1 byte");
    assert_eq!(format_byte_size(0), "0 bytes");
    assert_eq!(format_byte_size(1500), "1.5 kB");
    assert!(!unix_user_name(0).is_empty());
    assert!(!unix_group_name(0).is_empty());
    assert_eq!(format_pixel_extent(1), "1 pixel");
    assert_eq!(format_pixel_extent(12), "12 pixels");
}

#[test]
fn tree_properties_still_image_size_and_birth_time() {
    let tmp = tree();
    let root = tmp.path();
    write_still(root, "dot.png", 12, 7, image::ImageFormat::Png);
    write_still(root, "Photo.JPEG", 4, 9, image::ImageFormat::Jpeg);
    write_still(root, "tile.bmp", 3, 5, image::ImageFormat::Bmp);
    fs::write(
        root.join("mark.svg"),
        r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="15"><rect width="40" height="15"/></svg>"#,
    )
    .expect("svg");
    fs::write(root.join("bad.png"), b"not a png").expect("bad png");
    fs::write(root.join("song.mp3"), b"ID3").expect("audio");
    fs::write(root.join("clip.mp4"), b"ftyp").expect("video");
    fs::write(root.join("note.gif"), b"GIF89a").expect("gif");
    fs::create_dir(root.join("art")).expect("art");
    write_still(
        &root.join("art"),
        "pixel.png",
        8,
        2,
        image::ImageFormat::Png,
    );
    std::os::unix::fs::symlink("art/pixel.png", root.join("shot.png")).expect("inside link");
    std::os::unix::fs::symlink("missing.png", root.join("dangling.png")).expect("dangling");
    std::os::unix::fs::symlink("/etc/hostname", root.join("out.png")).expect("outside link");

    let png = load_path_properties(root, Path::new("dot.png")).expect("png");
    assert_eq!((png.width, png.height), (Some(12), Some(7)));
    assert!(!png.text_counts);
    let readme = load_path_properties(root, Path::new("README.md")).expect("readme");
    assert!(readme.text_counts);
    fs::write(root.join("blob.dat"), b"a\0b").expect("binary");
    let blob = load_path_properties(root, Path::new("blob.dat")).expect("blob");
    assert!(!blob.text_counts);
    let jpeg = load_path_properties(root, Path::new("Photo.JPEG")).expect("jpeg");
    assert_eq!((jpeg.width, jpeg.height), (Some(4), Some(9)));
    let bmp = load_path_properties(root, Path::new("tile.bmp")).expect("bmp");
    assert_eq!((bmp.width, bmp.height), (Some(3), Some(5)));
    let svg = load_path_properties(root, Path::new("mark.svg")).expect("svg");
    assert_eq!((svg.width, svg.height), (Some(40), Some(15)));
    let shot = load_path_properties(root, Path::new("shot.png")).expect("inside link");
    assert_eq!(shot.kind, PathKind::File);
    assert_eq!((shot.width, shot.height), (Some(8), Some(2)));

    for name in ["README.md", "bad.png", "song.mp3", "clip.mp4", "note.gif"] {
        let info = load_path_properties(root, Path::new(name)).expect(name);
        assert_eq!((info.width, info.height), (None, None), "{name}");
    }
    let dangling = load_path_properties(root, Path::new("dangling.png")).expect("dangling");
    assert_eq!(dangling.kind, PathKind::Symlink);
    assert_eq!((dangling.width, dangling.height), (None, None));
    assert!(matches!(
        load_path_properties(root, Path::new("out.png")),
        Err(WorkdirError::Outside)
    ));

    let folder = load_path_properties(root, Path::new("src")).expect("folder");
    assert_eq!((folder.width, folder.height), (None, None));
    assert!(folder.text_counts);
    let images = combine_path_properties(&[png.clone(), jpeg.clone()]).expect("images");
    assert!(!images.show_text_counts);
    let mixed = combine_path_properties(&[png.clone(), readme]).expect("mixed text");
    assert!(mixed.show_text_counts);
    assert_eq!(png.created, birth_of(root, "dot.png"));
    assert_eq!(folder.created, birth_of(root, "src"));
    assert_eq!(jpeg.created, birth_of(root, "Photo.JPEG"));

    let with_birth = sample_props("a.png", Some(20), Some(12), Some(7));
    let one = combine_path_properties(std::slice::from_ref(&with_birth)).expect("one");
    assert_eq!((one.created_min, one.created_max), (Some(20), Some(20)));
    let omitted =
        combine_path_properties(&[sample_props("note.txt", None, None, None)]).expect("omit");
    assert_eq!((omitted.created_min, omitted.created_max), (None, None));
    let span = combine_path_properties(&[with_birth, sample_props("b.png", Some(50), None, None)])
        .expect("span");
    assert_eq!((span.created_min, span.created_max), (Some(20), Some(50)));
    let missing = combine_path_properties(&[
        sample_props("a.txt", Some(20), None, None),
        sample_props("b.txt", None, None, None),
    ])
    .expect("missing");
    assert_eq!((missing.created_min, missing.created_max), (None, None));
    let folder_sheet =
        combine_path_properties(&[sample_props("src", Some(4), None, None)]).expect("folder");
    assert_eq!(
        (folder_sheet.created_min, folder_sheet.created_max),
        (Some(4), Some(4))
    );
}

fn birth_of(root: &Path, name: &str) -> Option<i64> {
    let meta = fs::symlink_metadata(root.join(name)).expect("meta");
    meta.created()
        .ok()
        .and_then(|created| created.duration_since(std::time::UNIX_EPOCH).ok())
        .and_then(|elapsed| i64::try_from(elapsed.as_secs()).ok())
}

fn write_still(dir: &Path, name: &str, width: u32, height: u32, format: image::ImageFormat) {
    let image = image::RgbImage::from_pixel(width, height, image::Rgb([9, 8, 7]));
    let mut bytes = Vec::new();
    image::DynamicImage::ImageRgb8(image)
        .write_to(&mut std::io::Cursor::new(&mut bytes), format)
        .expect("encode");
    fs::write(dir.join(name), bytes).expect(name);
}

fn sample_props(
    name: &str,
    created: Option<i64>,
    width: Option<u32>,
    height: Option<u32>,
) -> PathProperties {
    PathProperties {
        name: name.to_string(),
        kind: if name.ends_with('/') || name == "src" {
            PathKind::Folder
        } else {
            PathKind::File
        },
        size: 4,
        child_count: None,
        location: "/tmp/repo".to_string(),
        modified: 10,
        accessed: 11,
        mode: 0o644,
        uid: 0,
        gid: 0,
        created,
        width,
        height,
        text_counts: name == "src" || name.ends_with(".txt") || name.ends_with(".md"),
    }
}

#[test]
fn expand_opens_one_level_and_collapse_drops_the_subtree() {
    let tmp = tree();
    let root = tmp.path();
    fs::create_dir_all(root.join("sel/child/grand")).expect("grand");
    fs::create_dir_all(root.join("keep/nested")).expect("keep");
    fs::create_dir(root.join("sel/blank")).expect("blank");
    fs::create_dir(root.join("empty")).expect("empty");
    fs::write(root.join("sel/file.txt"), "f\n").expect("file");
    fs::write(root.join("sel/child/c.txt"), "c\n").expect("child file");
    fs::write(root.join("sel/child/grand/g.txt"), "g\n").expect("grand file");
    fs::write(root.join("keep/a.txt"), "a\n").expect("keep file");
    assert!(folder_has_children(root, Path::new("sel")));
    assert!(folder_has_children(root, Path::new("src")));
    assert!(!folder_has_children(root, Path::new("empty")));
    assert!(!folder_has_children(root, Path::new("sel/blank")));
    assert!(!folder_has_children(root, Path::new("README.md")));
    assert!(!folder_has_children(root, Path::new("missing")));

    let mut open = HashSet::new();
    open.insert(PathBuf::from("keep"));
    open.insert(PathBuf::from("keep/nested"));
    let children = list_children(root, Path::new("sel")).expect("sel children");
    let open = expand_folder_level(open, Path::new("sel"), &children);
    assert!(open.contains(Path::new("sel")));
    assert!(open.contains(Path::new("sel/child")));
    assert!(open.contains(Path::new("sel/blank")));
    assert!(!open.contains(Path::new("sel/child/grand")));
    assert!(open.contains(Path::new("keep")));
    assert!(open.contains(Path::new("keep/nested")));
    let rows = flatten_visible(root, &open).expect("rows");
    let expanded = |rel: &str| {
        rows.iter()
            .any(|row| row.node.rel == Path::new(rel) && row.expanded)
    };
    let listed = |rel: &str| rows.iter().any(|row| row.node.rel == Path::new(rel));
    assert!(expanded("sel"));
    assert!(expanded("sel/child"));
    assert!(expanded("sel/blank"));
    assert!(listed("sel/child/grand"));
    assert!(!expanded("sel/child/grand"));
    assert!(!listed("sel/child/grand/g.txt"));
    assert!(listed("sel/child/c.txt"));
    assert!(listed("sel/file.txt"));
    assert!(expanded("keep"));
    assert!(expanded("keep/nested"));
    assert!(listed("keep/a.txt"));
    assert!(listed("empty"));
    assert!(!expanded("empty"));

    let mut deep = open.clone();
    deep.insert(PathBuf::from("sel/child/grand"));
    let kept = expand_folder_level(deep, Path::new("sel"), &children);
    assert!(
        kept.contains(Path::new("sel/child/grand")),
        "an already open grandchild stays open"
    );
    let rows = flatten_visible(root, &kept).expect("kept rows");
    assert!(rows
        .iter()
        .any(|row| { row.node.rel == Path::new("sel/child/grand") && row.expanded }));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel/child/grand/g.txt")));

    // The arrow removes only the folder that was closed. Expand on the
    // ancestor opens that gap again so the grandchild still in the set shows.
    let mut arrow = HashSet::new();
    arrow.insert(PathBuf::from("sel/child/grand"));
    let reopened = expand_folder_level(arrow, Path::new("sel"), &children);
    assert!(reopened.contains(Path::new("sel/child")));
    assert!(reopened.contains(Path::new("sel/child/grand")));
    let rows = flatten_visible(root, &reopened).expect("arrow rows");
    assert!(rows
        .iter()
        .any(|row| { row.node.rel == Path::new("sel/child/grand") && row.expanded }));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel/child/grand/g.txt")));

    fs::create_dir_all(root.join("sel/child/grand/great")).expect("great");
    fs::write(root.join("sel/child/grand/great/t.txt"), "t\n").expect("great file");
    let mut gap = HashSet::new();
    gap.insert(PathBuf::from("sel/child/grand/great"));
    let chained = expand_folder_level(gap, Path::new("sel"), &children);
    assert!(
        chained.contains(Path::new("sel/child/grand")),
        "a folder closed with the arrow reopens when something under it is still open"
    );
    assert!(chained.contains(Path::new("sel/child/grand/great")));
    let rows = flatten_visible(root, &chained).expect("chained rows");
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel/child/grand") && row.expanded));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel/child/grand/great") && row.expanded));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel/child/grand/great/t.txt")));

    let closed = collapse_folder_tree(kept, Path::new("sel"));
    assert!(!closed.iter().any(|path| path.starts_with("sel")));
    assert!(closed.contains(Path::new("keep")));
    assert!(closed.contains(Path::new("keep/nested")));
    let rows = flatten_visible(root, &closed).expect("collapsed rows");
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("sel") && !row.expanded));
    assert!(!rows
        .iter()
        .any(|row| row.node.rel.starts_with(Path::new("sel")) && row.node.rel != Path::new("sel")));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("keep") && row.expanded));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("keep/a.txt")));
    assert!(rows
        .iter()
        .any(|row| row.node.rel == Path::new("keep/nested") && row.expanded));
}

#[test]
fn t9_apply_tree_rows_passes_expanded() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn apply_tree_rows").expect("apply_tree_rows");
    let rest = &WINDOW[start..];
    let end = rest.find("fn fill_tree_rows").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("filter_tree_rows"));
    assert!(body.contains("&reload.changes.expanded.borrow()"));
}

#[test]
fn t10_wire_tree_context_menu_expand_collapse() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("fn wire_tree_context_menu")
        .expect("wire_tree_context_menu");
    let rest = &WINDOW[start..];
    let end = rest.find("fn handle_tree_menu").unwrap_or(1600);
    let body = &rest[..end];
    assert!(body.contains("add(\"expand\""));
    assert!(body.contains("add(\"collapse\""));
    assert!(!body.contains("expand-all"));
    assert!(!body.contains("collapse-all"));
    let expand_at = WINDOW
        .find("fn tree_expand_folder")
        .expect("tree_expand_folder");
    let collapse_at = WINDOW
        .find("fn tree_collapse_folder")
        .expect("tree_collapse_folder");
    let expand = &WINDOW[expand_at..collapse_at];
    assert!(expand.contains("expand_folder_level"));
    assert!(expand.contains("apply_tree_rows"));
    let toggle = WINDOW
        .find("pub(crate) fn toggle_tree_dir")
        .expect("toggle_tree_dir");
    let toggle_body = &WINDOW[toggle..];
    let toggle_end = toggle_body.find("\npub(crate) fn ").unwrap_or(500);
    let toggle_body = &toggle_body[..toggle_end];
    assert!(toggle_body.contains("apply_tree_rows"));
    assert!(
        !toggle_body.contains("sync_worktree_watches"),
        "toggle syncs watches once, from apply_tree_rows"
    );
    let apply = WINDOW
        .find("pub(crate) fn apply_tree_rows")
        .expect("apply_tree_rows");
    let apply_body = &WINDOW[apply..];
    let apply_end = apply_body.find("\npub(crate) fn ").unwrap_or(2500);
    let apply_body = &apply_body[..apply_end];
    assert_eq!(apply_body.matches("sync_worktree_watches").count(), 1);
    assert!(!expand.contains("list_all_dirs"));
    assert!(!expand.contains("refresh_tree"));
    let collapse = &WINDOW[collapse_at..];
    let collapse_end = collapse.find("\npub(crate) fn ").unwrap_or(800);
    let collapse = &collapse[..collapse_end];
    assert!(collapse.contains("collapse_folder_tree"));
    assert!(collapse.contains("apply_tree_rows"));
    assert!(!collapse.contains("expanded.borrow_mut().clear()"));
    let show = WINDOW
        .find("fn show_tree_context")
        .expect("show_tree_context");
    let show_end = WINDOW[show..]
        .find("fn current_tree_rel")
        .expect("current_tree_rel");
    let show_body = &WINDOW[show..show + show_end];
    assert!(show_body.contains("folder_has_children"));
}

#[test]
fn t11_tree_folder_icons_open_and_visiting() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let helper = WINDOW
        .find("fn tree_folder_icon_name")
        .expect("tree_folder_icon_name");
    let helper_body = &WINDOW[helper..helper + 280];
    assert!(helper_body.contains("\"folder-open-symbolic\""));
    assert!(helper_body.contains("\"folder-visiting-symbolic\""));
    let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let rest = &WINDOW[start..];
    let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("tree_folder_icon_name(row.expanded)"));
    assert!(body.contains("Path::new(\".git-mgr\")"));
    assert!(body.contains("APP_ICON_SYMBOLIC"));
    assert!(
        !body.contains("from_icon_name(\"folder-symbolic\")"),
        "directory rows must not use the closed folder-symbolic glyph"
    );
    let status = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("data/icons/Adwaita/folder");
    for name in ["folder-open-symbolic.svg", "folder-visiting-symbolic.svg"] {
        let path = status.join(name);
        assert!(path.is_file(), "vendored icon missing: {}", path.display());
    }
}

#[test]
fn t12_tree_icon_and_text_match_nautilus_list_small() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("const TREE_ICON_PX: i32 = 16;"));
    let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let rest = &WINDOW[start..];
    let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("tree_sized_icon"));
    assert!(!body.contains("set_pixel_size(14)"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let icon = "list.repo-tree > row.commit-file image {";
    let name = "list.repo-tree > row.commit-file .commit-file-name {";
    let icon_at = CSS.find(icon).expect("repo-tree icon size");
    let name_at = CSS.find(name).expect("repo-tree name size");
    let icon_block = &CSS[icon_at..icon_at + 80];
    let name_block = &CSS[name_at..name_at + 80];
    assert!(icon_block.contains("-gtk-icon-size: 16px"));
    assert!(name_block.contains("font-size: inherit"));
    assert!(
        !icon_block.contains("14px"),
        "Files tree must not keep the 14px compact icon size"
    );
}

#[test]
fn t13_tree_rows_use_tight_vertical_pad() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("const TREE_ROW_Y_PAD: i32 = 3;"));
    let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let rest = &WINDOW[start..];
    let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("set_margin_top(TREE_ROW_Y_PAD)"));
    assert!(body.contains("set_margin_bottom(TREE_ROW_Y_PAD)"));
    assert!(!body.contains("set_margin_top(6)"));
    assert!(!body.contains("set_margin_bottom(6)"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let row = "list.repo-tree > row.commit-file {";
    let start = CSS.find(row).expect("repo-tree row pad");
    let block = &CSS[start..];
    let end = block
        .find("list.repo-tree > row.commit-file image")
        .unwrap_or(120.min(block.len()));
    let block = &block[..end];
    assert!(block.contains("min-height: 0"));
    assert!(block.contains("padding: 0"));
}

#[test]
fn github_change_rows_match_files_tree_icon_and_text() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("const CHANGE_ICON_PX: i32 = 16;"));
    assert!(WINDOW.contains("const CHANGE_ROW_Y_PAD: i32 = 3;"));
    assert!(WINDOW.contains("const CHANGE_ROW_X_START: i32 = 4;"));
    assert!(WINDOW.contains("const CHANGE_ROW_X_END: i32 = 8;"));
    assert!(WINDOW.contains("fn change_row_box"));
    assert!(WINDOW.contains("pan-end-symbolic"));
    assert!(WINDOW.contains("css_classes([\"history-list\", \"repo-tree\", \"changes-files\"])"));
    assert!(WINDOW.contains("changes-lists"));
    assert!(WINDOW.contains("lists.set_vexpand(true)"));
    assert!(!WINDOW.contains("css_classes([\"boxed-list\", \"changes-files\"])"));
    let start = WINDOW
        .find("const CHANGE_ICON_PX: i32 = 16;")
        .expect("CHANGE_ICON_PX");
    let rest = &WINDOW[start..];
    let end = rest
        .find("pub(crate) fn clear_change_row_highlights")
        .unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(body.contains("fn change_file_icon"));
    assert!(body.contains("fn change_row_box"));
    assert!(body.contains("fn compact_change_button"));
    assert!(body.contains("set_margin_start(CHANGE_ROW_X_START)"));
    assert!(body.contains("set_margin_end(CHANGE_ROW_X_END)"));
    assert!(body.contains("pan-end-symbolic"));
    assert!(body.contains("set_margin_top(CHANGE_ROW_Y_PAD)"));
    assert!(body.contains("set_pixel_size(CHANGE_ICON_PX)"));
    let row = WINDOW
        .find("pub(crate) fn append_change_row")
        .expect("append_change_row");
    let row_body = &WINDOW[row..row + 900];
    assert!(!row_body.contains("set_margin_top(6)"));
    const CSS: &str = include_str!("../../data/theme-selector.css");
    let icon = "list.changes-files > row.commit-file image.commit-file-icon {";
    let name = "list.changes-files > row.commit-file .commit-file-name {";
    let btns = "list.changes-files > row.commit-file button.change-discard {";
    let icon_at = CSS.find(icon).expect("github icon size");
    let name_at = CSS.find(name).expect("github name size");
    let icon_block = &CSS[icon_at..icon_at + 120];
    let name_block = &CSS[name_at..name_at + 120];
    assert!(icon_block.contains("-gtk-icon-size: 16px"));
    assert!(name_block.contains("font-size: inherit"));
    assert!(CSS.contains(btns) || CSS.contains("button.change-discard"));
    assert!(CSS.contains("button.change-discard > image"));
    assert!(CSS.contains("button.change-stash-drop > image"));
    assert!(CSS.contains("button.change-discard-all"));
    assert!(CSS.contains("button.change-discard-all image.change-stash-icon"));
    assert!(CSS.contains("@destructive_color"));
    assert!(CSS.contains("button.change-stash-path > image"));
    assert!(CSS.contains("@warning_color"));
    assert!(CSS.contains("-gtk-icon-size: 16px"));
    assert!(
        CSS.contains(".boxed-list > row.expander list > row.commit-file image.commit-file-icon")
    );
    assert!(CSS.contains("-gtk-icon-size: 14px"));
    assert!(CSS.contains(".changes-unstaged + .changes-staged"));
    assert!(CSS.contains("list.changes-files > row.commit-file.selected"));
    assert!(CSS.contains("list.changes-files.view"));
    assert!(CSS.contains("background-color: @sidebar_bg_color"));
    assert!(CSS.contains("list.changes-files > row.commit-file"));
    assert!(CSS.contains("list.repo-tree > row.commit-file"));
    let header = CSS
        .find(".changes-section-header {")
        .expect("section header");
    let header_block = &CSS[header..header + 120];
    assert!(header_block.contains("border-radius: 0"));
    assert!(!header_block.contains("border-radius: 8px"));
}

#[test]
fn tree_scroll_keeps_place_when_a_folder_opens() {
    assert_eq!(tree_scroll_after_rebuild(480.0, 8000.0, 600.0), 480.0);
    assert_eq!(tree_scroll_after_rebuild(480.0, 700.0, 600.0), 100.0);
    assert_eq!(tree_scroll_after_rebuild(0.0, 8000.0, 600.0), 0.0);
    assert_eq!(tree_scroll_after_rebuild(f64::NAN, 8000.0, 600.0), 0.0);
    assert_eq!(
        tree_scroll_row_into_view(200.0, 100.0, 1000.0, 220.0, 20.0),
        200.0
    );
    assert_eq!(
        tree_scroll_row_into_view(200.0, 100.0, 1000.0, 40.0, 20.0),
        40.0
    );
    assert_eq!(
        tree_scroll_row_into_view(200.0, 100.0, 1000.0, 400.0, 20.0),
        320.0
    );
}

#[test]
fn t15_tree_keyboard_keeps_the_row_in_view() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("pub(crate) fn navigate_tree")
        .expect("navigate");
    let body = &WINDOW[start..WINDOW.find("fn tree_page_delta").expect("page")];
    assert!(body.contains("scroll_tree_cursor_into_view"));
    let scroll = WINDOW
        .find("fn scroll_tree_cursor_into_view")
        .expect("scroll cursor");
    let scroll_body = &WINDOW[scroll..WINDOW.find("fn tree_page_delta").expect("page")];
    assert!(scroll_body.contains("tree_scroll_row_into_view"));
    assert!(!scroll_body.contains("set_value(0"));
}

#[test]
fn t14_folder_open_keeps_files_list_scroll() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW
        .find("pub(crate) fn fill_tree_rows")
        .expect("fill_tree_rows");
    let rest = &WINDOW[start..];
    let end = rest.find("fn tree_folder_icon_name").unwrap_or(2500);
    let body = &rest[..end];
    assert!(body.contains("resync_tree_list"));
    assert!(body.contains("set_scroll_to_focus(false)"));
    assert!(body.contains("schedule_files_tree_scroll_settle"));
    assert!(body.contains("tree_scroll"));
    assert!(WINDOW.contains("tree_scroll_after_rebuild"));
    assert!(WINDOW.contains("fn resync_tree_list"));
}

#[test]
fn move_path_moves_files_and_folders_and_guards_subtrees() {
    let tmp = tree();
    fs::create_dir_all(tmp.path().join("docs/sub")).expect("docs");
    fs::write(tmp.path().join("docs/sub/note.md"), "note\n").expect("note");
    fs::create_dir_all(tmp.path().join("target_dir")).expect("target_dir");

    // Moving a file into a folder moves it instead of copying.
    let moved_file =
        move_path(tmp.path(), Path::new("README.md"), Path::new("src")).expect("move file");
    assert_eq!(moved_file, PathBuf::from("src/README.md"));
    assert!(!tmp.path().join("README.md").exists());
    assert!(tmp.path().join("src/README.md").exists());

    // Moving into the same parent folder is a no-op.
    let same = move_path(tmp.path(), Path::new("src/README.md"), Path::new("src")).expect("same");
    assert_eq!(same, PathBuf::from("src/README.md"));
    assert!(tmp.path().join("src/README.md").exists());

    // Moving a folder into itself or a child folder is refused.
    assert!(matches!(
        move_path(tmp.path(), Path::new("docs"), Path::new("docs")),
        Err(WorkdirError::InsideSource)
    ));
    assert!(matches!(
        move_path(tmp.path(), Path::new("docs"), Path::new("docs/sub")),
        Err(WorkdirError::InsideSource)
    ));

    // Moving a folder into another folder moves the folder and its contents.
    let moved_dir =
        move_path(tmp.path(), Path::new("docs"), Path::new("target_dir")).expect("move dir");
    assert_eq!(moved_dir, PathBuf::from("target_dir/docs"));
    assert!(!tmp.path().join("docs").exists());
    assert_eq!(
        fs::read_to_string(tmp.path().join("target_dir/docs/sub/note.md")).expect("read"),
        "note\n"
    );

    // worktree_rel_for_abs maps in-worktree paths and rejects outside paths.
    assert_eq!(
        worktree_rel_for_abs(tmp.path(), &tmp.path().join("target_dir/docs")),
        Some(PathBuf::from("target_dir/docs"))
    );
    let outside = tempfile::tempdir().expect("outside");
    assert_eq!(worktree_rel_for_abs(tmp.path(), outside.path()), None);
}

#[test]
fn tree_drag_rels_keeps_the_rows_already_selected() {
    let a = PathBuf::from("a.txt");
    let b = PathBuf::from("b.txt");
    let nested = PathBuf::from("src/main.rs");
    let parent = PathBuf::from("src");
    let picks = vec![a.clone(), b.clone()];
    assert_eq!(tree_drag_rels(&a, &picks), picks);
    assert_eq!(
        tree_drag_rels(Path::new("c.txt"), &picks),
        vec![PathBuf::from("c.txt")]
    );
    assert_eq!(
        tree_drag_rels(&nested, &[nested.clone(), parent.clone()]),
        vec![parent]
    );
    assert_eq!(tree_drag_rels(&a, &[]), vec![a]);
}

#[test]
fn tree_drag_op_and_cancel_policy() {
    assert_eq!(tree_drop_op(false), TreeDropOp::Move);
    assert_eq!(tree_drop_op(true), TreeDropOp::Copy);
    assert!(tree_drag_hover_cancels_on_source(
        Some(Path::new("src/main.rs")),
        Some(Path::new("src/main.rs"))
    ));
    assert!(!tree_drag_hover_cancels_on_source(
        Some(Path::new("src/main.rs")),
        Some(Path::new("README.md"))
    ));
    assert!(!tree_drag_hover_cancels_on_source(
        None,
        Some(Path::new("README.md"))
    ));
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("tree_drop_op_for_target"));
    assert!(WINDOW.contains("cancel_active_tree_drag"));
    assert!(WINDOW.contains("tree_drag_hover_cancels_on_source"));
    assert!(WINDOW.contains("workdir::move_path"));
}

#[test]
fn tree_drop_hover_refuses_parent_self_and_inside() {
    let src = Path::new("docs");
    let note = Path::new("docs/note.md");
    let self_dir = tree_drop_hover(Some(src), true);
    let child_dir = tree_drop_hover(Some(Path::new("docs/sub")), true);
    let nested_file = tree_drop_hover(Some(Path::new("docs/sub/a.md")), false);
    let sibling_dir = tree_drop_hover(Some(Path::new("src")), true);
    let own_file = tree_drop_hover(Some(note), false);
    let parent_dir = tree_drop_hover(Some(src), true);
    let sibling_file = tree_drop_hover(Some(Path::new("docs/other.md")), false);
    let gap = tree_drop_hover(None, false);

    assert!(tree_drop_hover_is_noop(
        Some(src),
        &tree_drop_hover_dest(&self_dir)
    ));
    assert!(tree_drop_hover_is_noop(
        Some(src),
        &tree_drop_hover_dest(&child_dir)
    ));
    assert!(tree_drop_hover_is_noop(
        Some(src),
        &tree_drop_hover_dest(&nested_file)
    ));
    assert!(tree_drop_hover_is_noop(
        Some(src),
        &tree_drop_hover_dest(&gap)
    ));
    assert!(!tree_drop_hover_is_noop(
        Some(src),
        &tree_drop_hover_dest(&sibling_dir)
    ));

    assert!(tree_drop_hover_is_noop(
        Some(note),
        &tree_drop_hover_dest(&own_file)
    ));
    assert!(tree_drop_hover_is_noop(
        Some(note),
        &tree_drop_hover_dest(&parent_dir)
    ));
    assert!(tree_drop_hover_is_noop(
        Some(note),
        &tree_drop_hover_dest(&sibling_file)
    ));
    assert!(!tree_drop_hover_is_noop(
        Some(note),
        &tree_drop_hover_dest(&gap)
    ));
    assert!(!tree_drop_hover_is_noop(
        Some(note),
        &tree_drop_hover_dest(&sibling_dir)
    ));
    assert!(!tree_drop_hover_is_noop(
        None,
        &tree_drop_hover_dest(&self_dir)
    ));
}

#[test]
fn load_file_head_reads_first_chunk_and_trims_utf8_boundary() {
    let tmp = tree();
    let small = load_file_head(tmp.path(), Path::new("README.md")).expect("small");
    assert!(!small.truncated);
    assert_eq!(small.file.text.as_deref(), Some("hi\n"));
    assert!(small.file.editable);

    // Build a file larger than FIRST_CHUNK_BYTES with a multi-byte scalar straddling the cut.
    let mut bytes = vec![b'a'; FIRST_CHUNK_BYTES - 1];
    bytes.extend_from_slice("é".as_bytes()); // 2 bytes: [0xc3, 0xa9], cut lands after 0xc3
    bytes.extend_from_slice(b"tail-after-first-chunk\n");
    fs::write(tmp.path().join("chunked.txt"), &bytes).expect("chunked");

    let head = load_file_head(tmp.path(), Path::new("chunked.txt")).expect("head");
    assert!(head.truncated);
    assert!(head.file.editable);
    assert_eq!(
        head.file.text.as_deref().map(str::len),
        Some(FIRST_CHUNK_BYTES - 1)
    );

    let full = load_file(tmp.path(), Path::new("chunked.txt")).expect("full");
    assert_eq!(full.text.as_deref().map(str::len), Some(bytes.len()));

    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    assert!(WINDOW.contains("load_file_head"));
    assert!(WINDOW.contains("open_worktree_file"));
    assert!(WINDOW.contains("start_stream_load"));
}

#[test]
fn tree_filter_defers_walk_off_ui_thread() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let changed_at = WINDOW
        .find("reload.changes.tree_filter.connect_changed")
        .expect("connect_changed");
    let changed_body = &WINDOW[changed_at..changed_at + 260];
    assert!(changed_body.contains("schedule_tree_filter"));

    let apply_at = WINDOW.find("pub(crate) fn apply_tree_rows").expect("apply");
    let fill_at = WINDOW.find("pub(crate) fn fill_tree_rows").expect("fill");
    let apply_body = &WINDOW[apply_at..fill_at];
    assert!(apply_body.contains("std::thread::spawn"));
    assert!(apply_body.contains("workdir::list_all_files"));
    assert!(apply_body.contains("tree_index_ready"));
}

#[test]
fn folder_second_release_toggles_after_select() {
    const WINDOW: &str = crate::window::WINDOW_ORACLE;
    let start = WINDOW.find("fn append_tree_row").expect("append_tree_row");
    let rest = &WINDOW[start..];
    let end = rest.find("fn highlight_tree_place").unwrap_or(rest.len());
    let body = &rest[..end];
    assert!(!body.contains("folder_toggle_armed"));
    assert!(body.contains("connect_released"));
    assert!(!body.contains("connect_stopped"));
    assert!(body.contains("files-folder-arrow"));
    assert!(body.contains("select_tree_path(&reload, Path::new(&path), false)"));
    assert!(body.contains("toggle_tree_dir(&reload, Path::new(&path))"));
    let single = body.find("if n_press == 1").expect("single release");
    let doubled = body.find("n_press == 2").expect("second release");
    assert!(
        single < doubled && !body[single..doubled].contains("toggle_tree_dir"),
        "a single release selects and does not toggle; the second release toggles"
    );

    let hide = WINDOW
        .find("pub(crate) fn hide_tree_menu")
        .expect("hide_tree_menu");
    let hide_body = &WINDOW[hide..hide + 220];
    assert!(
        hide_body.contains("tree_menu_rel.replace(None)"),
        "hide_tree_menu must clear tree_menu_rel on Escape, tab switch, and left-click"
    );
}

fn cut_all(parts: &[&[u8]]) -> Result<String, StreamFail> {
    let mut carry = Vec::new();
    let mut out = String::new();
    for part in parts {
        if let Some(text) = stream_cut(&mut carry, part)? {
            out.push_str(&text);
        }
    }
    if let Some(text) = stream_flush(&mut carry)? {
        out.push_str(&text);
    }
    Ok(out)
}

fn tally_fixture() -> (tempfile::TempDir, u64) {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join(".git")).expect("git");
    fs::write(repo.join(".gitignore"), "*.tmp\n").expect("ignore");
    let nest = repo.join("nest");
    fs::create_dir_all(nest.join("sub").join(".git")).expect("nested git");
    fs::write(nest.join("sub").join("deep.txt"), "xyz").expect("deep");
    fs::write(
        nest.join("sub").join(".git").join("HEAD"),
        "nope-not-counted\n",
    )
    .expect("head");
    fs::create_dir_all(nest.join("empty")).expect("empty");
    fs::write(nest.join("skipped.tmp"), "qq").expect("ignored");
    let outside = repo.join("outside-secret");
    fs::create_dir_all(&outside).expect("outside");
    fs::write(outside.join("big.bin"), vec![b'x'; 10_000]).expect("big");
    let target = "../outside-secret";
    symlink(target, nest.join("link")).expect("link");
    let link_len = fs::symlink_metadata(nest.join("link"))
        .expect("link meta")
        .len();
    let bytes = 3 + 2 + link_len;
    (tmp, bytes)
}

#[test]
fn folder_split_tally_counts_files_folders_and_symlink_bytes() {
    let (tmp, bytes) = tally_fixture();
    let repo = tmp.path().join("repo");
    let tally = tally_folder(&repo, Path::new("nest")).expect("tally");
    assert_eq!(
        tally.files, 3,
        "a nested file, an ignored file, and a symlink count; .git does not"
    );
    assert_eq!(
        tally.folders, 2,
        "the nested folder and the empty folder count; the selected folder and .git do not"
    );
    assert_eq!(
        tally.bytes, bytes,
        "symlink size is the link length and the link target is not followed"
    );
    let empty = tally_folder(&repo, Path::new("nest/empty")).expect("empty");
    assert_eq!(
        (empty.files, empty.folders, empty.bytes),
        (0, 0, 0),
        "an empty folder is 0 files, 0 folders, 0 bytes"
    );
}

#[test]
fn selection_tally_bands_group_size_then_text() {
    let tally = FolderTally {
        files: 3,
        folders: 0,
        bytes: 9,
        lines: 216,
        characters: 7233,
        longest_line: 416,
    };
    let [size, text] = selection_tally_bands(&tally, false);
    assert_eq!(
        size.iter().map(|figure| figure.label).collect::<Vec<_>>(),
        ["Folders", "Size"]
    );
    assert_eq!(size[0].value, "0");
    assert_eq!(size[1].value, format_byte_size(9));
    assert_eq!(
        text.iter()
            .map(|figure| (figure.label, figure.value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("Lines", "216"),
            ("Characters", "7,233"),
            ("Longest line", "416")
        ]
    );
    let [with_files, _] = selection_tally_bands(&tally, true);
    assert_eq!(with_files[0].label, "Files");
    assert_eq!(with_files[0].value, "3");
    assert_eq!(format_grouped_count(0), "0");
    assert_eq!(format_grouped_count(1_000_000), "1,000,000");
}

#[test]
fn repository_search_keeps_figure_widths() {
    let columns = [40, 40, 80];
    let request = repo_column_request(16, 96, columns);
    assert_eq!(request, 96 + 160 + 48);
    let wide = place_repo_columns(request + 50, 16, 96, columns);
    assert_eq!(wide.columns, columns);
    assert_eq!(wide.filename, 96 + 50);
    let tight = place_repo_columns(100, 16, 96, columns);
    assert_eq!(
        tight.columns, columns,
        "a narrow width does not crush a figure"
    );
    assert_eq!(tight.filename, 96);
}

#[test]
fn repository_tally_includes_git_tracked_and_text() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo_path = tmp.path().join("repo");
    fs::create_dir_all(&repo_path).expect("repo");
    let repo = git2::Repository::init(&repo_path).expect("init");
    let excludes = repo_path.join("empty-excludes");
    fs::write(&excludes, "").expect("excludes");
    repo.config()
        .expect("config")
        .set_str(
            "core.excludesFile",
            excludes.to_str().expect("excludes path"),
        )
        .expect("excludes config");
    fs::write(repo_path.join("a.txt"), "hello\n").expect("a");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("a.txt")).expect("add");
    index.write().expect("write");
    drop(index);
    drop(repo);
    fs::write(repo_path.join(".gitignore"), "skip.tmp\n").expect("ignore");
    fs::write(repo_path.join("skip.tmp"), "ignored-bytes").expect("skipped");
    fs::write(repo_path.join("bin.dat"), b"a\0b").expect("binary");
    fs::write(repo_path.join(".git").join("note.txt"), "secret\n").expect("git text");

    let tally = tally_repository(&repo_path).expect("tally");
    assert!(
        tally.repository > tally.total,
        "repository bytes include .git, total={} repository={}",
        tally.total,
        tally.repository
    );
    assert_eq!(
        tally.tracked, 6,
        "tracked size is the worktree file, not the pack"
    );
    assert!(
        tally.total > tally.tracked,
        "total includes untracked and ignored bytes"
    );
    assert_eq!(
        tally.lines, 2,
        "text files count; .git, ignored, and binary do not"
    );
    assert_eq!(tally.characters, 6 + 9);
    let note = tally
        .rows
        .iter()
        .find(|row| row.path == "a.txt")
        .expect("a.txt");
    assert_eq!(
        note.characters, 6,
        "each file keeps its own character count"
    );
    assert_eq!(tally.longest_line, 8);
    let [size, text] = repository_tally_bands(&tally);
    assert_eq!(
        size.iter().map(|figure| figure.label).collect::<Vec<_>>(),
        ["Repository", "Tracked", "Total"]
    );
    assert_eq!(
        text.iter().map(|figure| figure.label).collect::<Vec<_>>(),
        ["Lines", "Characters", "Longest line"]
    );
    assert_eq!(
        parse_repo_tally_output(&repo_tally_child_text(&tally)),
        Some(tally)
    );
}

#[test]
fn repository_find_lists_long_text_and_skips_ignored() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo_path = tmp.path().join("repo");
    fs::create_dir_all(&repo_path).expect("repo");
    let repo = git2::Repository::init(&repo_path).expect("init");
    let excludes = repo_path.join("empty-excludes");
    fs::write(&excludes, "").expect("excludes");
    repo.config()
        .expect("config")
        .set_str(
            "core.excludesFile",
            excludes.to_str().expect("excludes path"),
        )
        .expect("excludes config");
    let wide = format!("{}\n", "w".repeat(121));
    fs::write(repo_path.join("wide.txt"), &wide).expect("wide");
    let mut index = repo.index().expect("index");
    index.add_path(Path::new("wide.txt")).expect("add");
    index.write().expect("write");
    drop(index);
    drop(repo);
    let many = "ab\n".repeat(1001);
    fs::write(repo_path.join("many.txt"), &many).expect("many");
    fs::write(repo_path.join("short.txt"), "hi\n").expect("short");
    fs::write(repo_path.join(".gitignore"), "skip.txt\n").expect("ignore");
    fs::write(repo_path.join("skip.txt"), format!("{}\n", "z".repeat(200))).expect("skip");
    fs::write(repo_path.join("bin.dat"), b"abc\0def").expect("bin");
    fs::write(repo_path.join(".git").join("note.txt"), "secret\n").expect("git");

    let tally = tally_repository(&repo_path).expect("tally");
    let wide_row = tally
        .rows
        .iter()
        .find(|row| row.path == "wide.txt")
        .expect("wide.txt is a listed file");
    assert!(wide_row.tracked && wide_row.text);
    assert_eq!(wide_row.longest_line, 121);
    let many_row = tally
        .rows
        .iter()
        .find(|row| row.path == "many.txt")
        .expect("many.txt is a listed file");
    assert!(!many_row.tracked);
    assert_eq!(many_row.lines, 1001);
    assert!(tally
        .rows
        .iter()
        .any(|row| row.path == "bin.dat" && !row.text));
    assert!(tally.rows.iter().all(|row| row.path != "skip.txt"));
    assert!(tally
        .rows
        .iter()
        .all(|row| row.path != ".git" && !row.path.starts_with(".git/")));
    let listed = filter_repo_files(&tally.rows, &RepoFindQuery::default());
    let fresh_paths: Vec<String> = listed.iter().map(|row| row.path.clone()).collect();
    assert!(
        fresh_paths.iter().any(|path| path == "short.txt"),
        "a fresh search lists the short files the old floors removed: {fresh_paths:?}"
    );
    let mut expected_rows = tally.rows.clone();
    expected_rows.sort_by(|left, right| {
        right
            .modified
            .cmp(&left.modified)
            .then(left.path.cmp(&right.path))
    });
    let expected_paths: Vec<String> = expected_rows.iter().map(|row| row.path.clone()).collect();
    assert_eq!(
        fresh_paths, expected_paths,
        "the default order is Modified, newest first"
    );
    let named = filter_repo_files(
        &tally.rows,
        &RepoFindQuery {
            name: "wide".to_string(),
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(named.len(), 1);
    assert_eq!(named[0].path, "wide.txt");
    let length = RepoFindQuery {
        line_kind: RepoLineKind::Length,
        longest_over: 120,
        lines_over: 1_000,
        ..RepoFindQuery::default()
    };
    let length_paths = listed_paths(&tally.rows, &length);
    assert!(
        length_paths.iter().any(|path| path == "wide.txt")
            && !length_paths.iter().any(|path| path == "short.txt"),
        "line length 120 keeps a longer line and drops a shorter one"
    );
    let by_lines = RepoFindQuery {
        line_kind: RepoLineKind::Lines,
        longest_over: 120,
        lines_over: 1_000,
        ..RepoFindQuery::default()
    };
    assert_eq!(
        listed_paths(&tally.rows, &by_lines),
        vec!["many.txt".to_string()],
        "lines 1,000 keeps the longer file"
    );
    let other_line = RepoFindQuery {
        line_kind: RepoLineKind::Lines,
        longest_over: 120,
        lines_over: 0,
        ..RepoFindQuery::default()
    };
    assert!(
        listed_paths(&tally.rows, &other_line)
            .iter()
            .any(|path| path == "short.txt"),
        "the other line number does not filter"
    );
    let zero_line = RepoFindQuery {
        line_kind: RepoLineKind::Length,
        longest_over: 0,
        lines_over: 1_000,
        ..RepoFindQuery::default()
    };
    assert!(
        listed_paths(&tally.rows, &zero_line)
            .iter()
            .any(|path| path == "short.txt"),
        "zero on the selected kind filters nothing"
    );
}

fn listed_paths(rows: &[RepoFileRow], query: &RepoFindQuery) -> Vec<String> {
    filter_repo_files(rows, query)
        .into_iter()
        .map(|row| row.path.clone())
        .collect()
}

#[test]
fn repository_search_size_bound_defaults_off() {
    let rows = [
        RepoFileRow {
            path: "small.txt".to_string(),
            bytes: 10,
            lines: 1,
            characters: 1,
            longest_line: 200,
            tracked: true,
            text: true,
            modified: 0,
        },
        RepoFileRow {
            path: "big.txt".to_string(),
            bytes: 4_000,
            lines: 1,
            characters: 1,
            longest_line: 200,
            tracked: true,
            text: true,
            modified: 0,
        },
        RepoFileRow {
            path: "rich.txt".to_string(),
            bytes: 10,
            lines: 1,
            characters: 80,
            longest_line: 80,
            tracked: true,
            text: true,
            modified: 0,
        },
    ];
    let open = RepoFindQuery::default();
    assert_eq!(
        listed_paths(&rows, &open).len(),
        3,
        "zero size hides nothing"
    );
    let minimum = RepoFindQuery {
        size_kind: RepoSizeKind::Bytes,
        min_bytes: 1_000,
        min_characters: 50,
        ..open.clone()
    };
    assert_eq!(
        listed_paths(&rows, &minimum),
        vec!["big.txt".to_string()],
        "file size 1,000 filters only while that kind is selected"
    );
    let letters = RepoFindQuery {
        size_kind: RepoSizeKind::Characters,
        min_bytes: 1_000,
        min_characters: 50,
        ..open.clone()
    };
    assert_eq!(
        listed_paths(&rows, &letters),
        vec!["rich.txt".to_string()],
        "characters 50 filters only while that kind is selected"
    );
    let zero_size = RepoFindQuery {
        size_kind: RepoSizeKind::Bytes,
        min_bytes: 0,
        min_characters: 50,
        ..open.clone()
    };
    assert_eq!(
        listed_paths(&rows, &zero_size).len(),
        3,
        "zero on the selected kind filters nothing"
    );
    let mut hits = HashMap::new();
    hits.insert("small.txt".to_string(), 2);
    hits.insert("big.txt".to_string(), 1);
    hits.insert("rich.txt".to_string(), 4);
    let deep = RepoFindQuery {
        longest_over: 120,
        lines_over: 1_000,
        min_bytes: 1_000,
        deep_hits: Some(hits),
        deep_text: "cli git".to_string(),
        ..RepoFindQuery::default()
    };
    assert_eq!(
        listed_paths(&rows, &deep),
        vec!["big.txt".to_string()],
        "a size minimum still applies while Deep search is set"
    );
    assert_eq!(
        repo_find_limits(&deep),
        "Deep search is active: `cli git` and file size ≥ 1,000",
        "an active size minimum is appended with and"
    );
    assert!(
        !repo_find_custom(
            RepoLineKind::Length,
            0,
            0,
            RepoSizeKind::Bytes,
            0,
            0,
            "",
            "",
            "",
            RepoFindSort::Modified,
        ),
        "the defaults are not a custom filter"
    );
    assert!(
        repo_find_custom(
            RepoLineKind::Length,
            0,
            0,
            RepoSizeKind::Bytes,
            50,
            0,
            "",
            "",
            "",
            RepoFindSort::Modified,
        ),
        "a size bound is a custom filter"
    );
    assert!(
        repo_find_custom(
            RepoLineKind::Lines,
            0,
            0,
            RepoSizeKind::Bytes,
            0,
            0,
            "",
            "",
            "",
            RepoFindSort::Modified,
        ),
        "another line kind is a custom filter"
    );
    assert!(
        repo_find_custom(
            RepoLineKind::Length,
            0,
            0,
            RepoSizeKind::Characters,
            0,
            0,
            "",
            "",
            "",
            RepoFindSort::Modified,
        ),
        "another size kind is a custom filter"
    );
}

#[test]
fn repository_search_characters_follow_text_search() {
    let note = RepoFileRow {
        path: "docs/cli/note.txt".to_string(),
        bytes: 20,
        lines: 2,
        characters: 12,
        longest_line: 9,
        tracked: true,
        text: true,
        modified: 0,
    };
    let quiet = RepoFileRow {
        path: "quiet.txt".to_string(),
        bytes: 40,
        lines: 1,
        characters: 40,
        longest_line: 40,
        tracked: true,
        text: true,
        modified: 0,
    };
    assert_eq!(
        repo_find_row_cells(&note, &RepoFindQuery::default()).line,
        "9",
        "the line figure is the longest line"
    );
    let mut hits = HashMap::new();
    hits.insert(note.path.clone(), 3);
    hits.insert(quiet.path.clone(), 0);
    assert_eq!(
        repo_find_row_cells(
            &note,
            &RepoFindQuery {
                deep_hits: Some(hits.clone()),
                ..RepoFindQuery::default()
            }
        )
        .line,
        "3",
        "Matches shows the match count"
    );
    let rows = [note, quiet];
    let listed = filter_repo_files(
        &rows,
        &RepoFindQuery {
            longest_over: 10_000,
            lines_over: 10_000,
            deep_hits: Some(hits),
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(
        listed
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        vec!["docs/cli/note.txt"],
        "a file with no matches stays out"
    );
    let ranked = filter_repo_files(
        &rows,
        &RepoFindQuery {
            sort: RepoFindSort::Characters,
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(
        ranked
            .iter()
            .map(|row| row.path.as_str())
            .collect::<Vec<_>>(),
        vec!["quiet.txt", "docs/cli/note.txt"],
        "characters sort puts the higher count first"
    );
}

#[test]
fn repository_search_row_is_one_column_each() {
    let row = RepoFileRow {
        path: "docs/cli/note.txt".to_string(),
        bytes: 122,
        lines: 2,
        characters: 12,
        longest_line: 121,
        tracked: true,
        text: true,
        modified: 0,
    };
    let cells = repo_find_row_cells(&row, &RepoFindQuery::default());
    assert_eq!(cells.file, "note.txt");
    assert_eq!(
        cells.path, "docs/cli/note.txt",
        "the path sits under the file name"
    );
    assert_eq!(cells.line, "121");
    assert_eq!(cells.size, format_byte_size(122));
    assert_eq!(cells.modified, "1970-01-01");
    let lines_cells = repo_find_row_cells(
        &row,
        &RepoFindQuery {
            line_kind: RepoLineKind::Lines,
            size_kind: RepoSizeKind::Characters,
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(lines_cells.line, "2");
    assert_eq!(lines_cells.size, "12");
    let shown = format!(
        "{} {} {} {} {}",
        cells.file, cells.path, cells.line, cells.size, cells.modified
    );
    assert_eq!(
        shown.matches("121").count(),
        1,
        "the line figure is one column"
    );
    assert!(
        !shown.contains("Tracked") && !shown.contains("Text"),
        "tracked and text stay off the row"
    );
    assert_eq!(
        repo_find_column_names(&RepoFindQuery::default()),
        ["Filename", "Line length", "Size", "Modified"]
    );
    assert_eq!(
        repo_find_column_names(&RepoFindQuery {
            line_kind: RepoLineKind::Lines,
            size_kind: RepoSizeKind::Characters,
            ..RepoFindQuery::default()
        }),
        ["Filename", "Lines", "Characters", "Modified"]
    );
}

#[test]
fn repository_search_names_the_file_and_waits_to_search() {
    let (file, parent) = repo_row_caption("docs/cli/note.txt");
    assert_eq!(
        file, "note.txt",
        "the main text is the file, not the folder"
    );
    assert_eq!(parent, "docs/cli");
    assert_eq!(repo_row_caption("note.txt"), ("note.txt", ""));
    assert_eq!(REPO_LOAD_DIALOG_AFTER_MS, 1_000);
    assert!(repo_load_dialog_due(1_000, true));
    assert!(!repo_load_dialog_due(999, true));
    assert!(!repo_load_dialog_due(1_500, false));
    assert_eq!(REPO_FIND_TYPE_LAG_MS, 750);
    assert!(repo_type_lag_applies(4, 4));
    assert!(!repo_type_lag_applies(3, 4), "an older key does not search");
    assert_eq!(
        repo_term_hits("Cli git\nGIT tools\n", &["cli", "git"]),
        Some(3),
        "cli once and git twice, without matching case"
    );
    assert_eq!(
        repo_term_hits("only cli here", &["cli", "git"]),
        None,
        "every word has to occur"
    );
    let catalog = repo_term_ranges("catalog", &["Cat"]);
    assert_eq!(
        catalog,
        vec![(0, 3)],
        "Cat marks the same letters inside catalog"
    );
    assert_eq!(&"catalog"[catalog[0].0..catalog[0].1], "cat");
    let dotted = repo_term_ranges("a.b", &["."]);
    assert_eq!(dotted, vec![(1, 2)], "a dot matches that literal character");
    assert_eq!(&"a.b"[dotted[0].0..dotted[0].1], ".");
    assert_eq!(
        repo_search_terms("\"search repo\" \"repository search\""),
        vec!["search repo".to_string(), "repository search".to_string()],
        "quotes hold each phrase, and the quotes are not part of it"
    );
    assert_eq!(
        repo_search_terms("foo \"search repo\" bar"),
        vec![
            "foo".to_string(),
            "search repo".to_string(),
            "bar".to_string()
        ],
        "words outside quotes still split on whitespace"
    );
    assert!(
        repo_search_terms("\"\"").is_empty(),
        "an empty pair adds no term"
    );
    assert_eq!(
        repo_search_terms("\"rest of line"),
        vec!["rest of line".to_string()],
        "an unclosed quote keeps the rest of the line"
    );
    assert_eq!(
        repo_search_terms("\"a\"\"b\""),
        vec!["a".to_string(), "b".to_string()],
        "touching quotes are two phrases"
    );
    assert_eq!(
        repo_search_terms("\".\""),
        vec![".".to_string()],
        "a dot stays a literal term"
    );
    assert_eq!(
        repo_search_terms("\"Search Repo\""),
        vec!["Search Repo".to_string()],
        "case is kept for display"
    );
    assert_eq!(format_unix_day(0), "1970-01-01");
    assert_eq!(parse_repo_day_bounds("1970-01-02"), Some((86_400, 172_799)));
    assert_eq!(parse_repo_day_bounds("1970/01/02"), Some((86_400, 172_799)));
    assert_eq!(parse_repo_day_bounds("1970-01/02"), Some((86_400, 172_799)));
    assert_eq!(parse_repo_day_bounds("1970"), Some((0, 31_535_999)));
    assert_eq!(parse_repo_day_bounds("1970-01"), Some((0, 2_678_399)));
    assert_eq!(parse_repo_day_bounds("1970/01"), Some((0, 2_678_399)));
    assert_eq!(
        parse_repo_day_bounds("1972-02-29"),
        Some((68_169_600, 68_255_999))
    );
    assert_eq!(parse_repo_day_bounds("1970-02-29"), None);
    assert_eq!(parse_repo_day_bounds("1970-13"), None);
    assert_eq!(parse_repo_day_bounds("1970-"), None);
    assert_eq!(parse_repo_day_bounds("197"), None);
    assert!(repo_day_has_error("1970-13"));
    assert!(repo_day_has_error("1970-02-29"));
    assert!(repo_day_has_error("19700"));
    assert!(!repo_day_has_error("1970-"));
    assert!(!repo_day_has_error("197"));
    assert!(!repo_day_has_error("1970"));
    assert!(!repo_day_has_error(""));
    let year = parse_repo_day_bounds("1970").expect("1970");
    let dated_rows = [
        RepoFileRow {
            path: "june.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: 14_256_000,
        },
        RepoFileRow {
            path: "old.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: -18_489_600,
        },
        RepoFileRow {
            path: "next.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: 31_536_000,
        },
    ];
    let from_year = filter_repo_files(
        &dated_rows,
        &RepoFindQuery {
            modified_from: Some(year.0),
            ..RepoFindQuery::default()
        },
    );
    let from_paths: Vec<&str> = from_year.iter().map(|row| row.path.as_str()).collect();
    assert!(
        from_paths.contains(&"june.txt") && !from_paths.contains(&"old.txt"),
        "From 1970 keeps June 1970 and drops 1969"
    );
    let to_year = filter_repo_files(
        &dated_rows,
        &RepoFindQuery {
            modified_to: Some(year.1),
            ..RepoFindQuery::default()
        },
    );
    assert!(
        to_year.iter().all(|row| row.path != "next.txt"),
        "To 1970 drops a file modified in 1971"
    );
    let rows = [
        RepoFileRow {
            path: "docs/new.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: 86_400,
        },
        RepoFileRow {
            path: "old.txt".to_string(),
            bytes: 4,
            lines: 1,
            characters: 4,
            longest_line: 4,
            tracked: true,
            text: true,
            modified: 0,
        },
    ];
    let dated = filter_repo_files(
        &rows,
        &RepoFindQuery {
            longest_over: 0,
            lines_over: 0,
            modified_from: Some(86_400),
            sort: RepoFindSort::Modified,
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(dated.len(), 1);
    assert_eq!(dated[0].path, "docs/new.txt");
    let mut hits = HashMap::new();
    hits.insert("old.txt".to_string(), 3);
    let deep = filter_repo_files(
        &rows,
        &RepoFindQuery {
            longest_over: 10_000,
            lines_over: 10_000,
            sort: RepoFindSort::Matches,
            deep_hits: Some(hits),
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(deep.len(), 1);
    assert_eq!(deep[0].path, "old.txt");
}

#[test]
fn repository_copy_markdown_uses_the_visible_report() {
    let tally = RepoTally {
        repository: 40,
        tracked: 6,
        total: 20,
        lines: 2,
        characters: 12,
        longest_line: 121,
        rows: vec![
            RepoFileRow {
                path: "a.txt".to_string(),
                bytes: 122,
                lines: 1,
                characters: 6,
                longest_line: 121,
                tracked: true,
                text: true,
                modified: 0,
            },
            RepoFileRow {
                path: "docs/b|note.txt".to_string(),
                bytes: 6,
                lines: 1,
                characters: 0,
                longest_line: 5,
                tracked: false,
                text: false,
                modified: 0,
            },
        ],
    };
    assert_eq!(
        repo_data_markdown(&tally),
        "\
## Repository data

| | |
| --- | ---: |
| Repository | 40 bytes |
| Tracked | 6 bytes |
| Total | 20 bytes |
| Lines | 2 |
| Characters | 12 |
| Longest line | 121 |
"
    );
    let fresh = repo_search_markdown(Path::new("/repo"), &tally, &RepoFindQuery::default());
    assert!(
        fresh.contains("- **Limits:** none"),
        "no numeric bound copies as none"
    );
    assert!(
        !fresh.contains(" or "),
        "a copied bound does not mention an or"
    );
    assert_eq!(
        fresh,
        "\
## Repository search

`/repo`

- **Name:** (any)
- **Limits:** none
- **Sort:** Modified Date (desc)
- **Matches:** 2

| Filename | Line length | Size | Modified |
| --- | ---: | ---: | --- |
| [a.txt](a.txt) | 121 | 122 bytes | 1970-01-01 |
| [b\\|note.txt](docs/b\\|note.txt) | 5 | 6 bytes | 1970-01-01 |
"
    );
    let bounded = repo_search_markdown(
        Path::new("/repo"),
        &tally,
        &RepoFindQuery {
            line_kind: RepoLineKind::Length,
            longest_over: 120,
            lines_over: 1_000,
            ..RepoFindQuery::default()
        },
    );
    assert!(
        bounded.contains("- **Limits:** line length > 120"),
        "a line-length bound is copied as line length > N"
    );
    assert!(
        !bounded.contains(" or "),
        "a line-length bound does not mention an or"
    );
    assert_eq!(
        repo_find_sort_phrase(RepoFindSort::Longest),
        "Line length (desc)"
    );
    assert_eq!(
        repo_find_sort_phrase(RepoFindSort::Size),
        "File size (desc)"
    );
    assert_eq!(
        repo_find_sort_phrase(RepoFindSort::Characters),
        "Characters (desc)"
    );
    assert_eq!(
        repo_find_sort_phrase(RepoFindSort::Modified),
        "Modified Date (desc)"
    );
    let named = RepoFindQuery {
        name: "note".to_string(),
        longest_over: 0,
        lines_over: 0,
        sort: RepoFindSort::Name,
        ..RepoFindQuery::default()
    };
    let search = repo_search_markdown(Path::new("/repo"), &tally, &named);
    assert!(
        search.contains("- **Name:** `note`"),
        "a typed name is quoted in the copy"
    );
    assert!(
        search.contains("[b\\|note.txt](docs/b\\|note.txt)"),
        "a pipe in a path cannot break the table"
    );
    assert!(
        search.contains("| [b\\|note.txt](docs/b\\|note.txt) | 5 |"),
        "the matching binary row is in the copy"
    );
}

#[test]
fn repository_search_copy_matches_the_table() {
    let root = Path::new("/tmp/census-repo");
    let note = RepoFileRow {
        path: "docs/cli/note.txt".to_string(),
        bytes: 20,
        lines: 2,
        characters: 12,
        longest_line: 9,
        tracked: true,
        text: true,
        modified: 0,
    };
    let spaced = RepoFileRow {
        path: "docs/a)b note.txt".to_string(),
        bytes: 8,
        lines: 1,
        characters: 8,
        longest_line: 8,
        tracked: true,
        text: true,
        modified: 86_400,
    };
    let pipe = RepoFileRow {
        path: "docs/b|note.txt".to_string(),
        bytes: 6,
        lines: 1,
        characters: 0,
        longest_line: 5,
        tracked: false,
        text: false,
        modified: 0,
    };
    let tally = RepoTally {
        rows: vec![note.clone(), spaced.clone(), pipe.clone()],
        ..RepoTally::default()
    };
    let plain = repo_search_markdown(
        root,
        &tally,
        &RepoFindQuery {
            longest_over: 0,
            lines_over: 0,
            sort: RepoFindSort::Name,
            ..RepoFindQuery::default()
        },
    );
    assert_eq!(
        plain,
        "\
## Repository search

`/tmp/census-repo`

- **Name:** (any)
- **Limits:** none
- **Sort:** Name (asc)
- **Matches:** 3

| Filename | Line length | Size | Modified |
| --- | ---: | ---: | --- |
| [a)b note.txt](<docs/a)b note.txt>) | 8 | 8 bytes | 1970-01-02 |
| [b\\|note.txt](docs/b\\|note.txt) | 5 | 6 bytes | 1970-01-01 |
| [note.txt](docs/cli/note.txt) | 9 | 20 bytes | 1970-01-01 |
",
        "the copy names the repository once and links each file"
    );
    assert_eq!(
        plain.matches("/tmp/census-repo").count(),
        1,
        "the repository path appears once"
    );
    assert!(
        !plain.contains("file://") && !plain.contains("hello from the file"),
        "the copy keeps file contents and file:// targets out"
    );
    let mut hits = HashMap::new();
    hits.insert(note.path.clone(), 3);
    hits.insert(spaced.path.clone(), 0);
    hits.insert(pipe.path, 1);
    let deep = repo_search_markdown(
        root,
        &tally,
        &RepoFindQuery {
            longest_over: 10_000,
            lines_over: 10_000,
            deep_hits: Some(hits),
            deep_text: "cli git".to_string(),
            ..RepoFindQuery::default()
        },
    );
    assert!(
        deep.contains("| [note.txt](docs/cli/note.txt) | 3 |"),
        "Characters shows the match count"
    );
    assert!(
        !deep.contains("a)b note"),
        "a file with no matches stays out"
    );
    assert_eq!(
        REPO_FIND_CHARACTERS_HINT, "Match count while Deep search is set.",
        "the Characters hint names Deep search"
    );
    assert!(
        deep.contains(REPO_FIND_CHARACTERS_HINT),
        "the copy says the number is the match count"
    );
    assert!(
        deep.contains("- **Limits:** Deep search is active: `cli git`"),
        "a copied report with deep hits names Deep search and the typed words"
    );
    assert!(
        !deep.contains("longest line >"),
        "a deep report does not describe the length floors"
    );
    assert!(
        deep.contains("[b\\|note.txt](docs/b\\|note.txt)"),
        "a pipe in a path cannot break the table"
    );
}

#[test]
fn folder_split_child_prints_counts_before_gtk() {
    if let Ok(spec) = std::env::var("GIT_MGR_TALLY_CHILD_SPEC") {
        let (repo, rel) = spec.split_once('\n').expect("spec");
        let code = folder_tally_from_invocation(&[
            std::ffi::OsString::from("--gm-folder-tally"),
            std::ffi::OsString::from(repo),
            std::ffi::OsString::from(rel),
        ]);
        assert_eq!(code, Some(0));
        return;
    }
    let (tmp, bytes) = tally_fixture();
    let repo = tmp.path().join("repo");
    let expected = format!("3 2 {bytes}");
    let exe = std::env::current_exe().expect("exe");
    let output = std::process::Command::new(exe)
        .args([
            "worktree::workdir::tests::folder_split_child_prints_counts_before_gtk",
            "--exact",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(
            "GIT_MGR_TALLY_CHILD_SPEC",
            format!("{}\nnest", repo.display()),
        )
        .output()
        .expect("child");
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(
        output.status.success(),
        "tally child failed\n{stdout}\n{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(
        stdout.contains(&expected),
        "pre-GTK tally entry should print `{expected}`, stdout={stdout}"
    );
    let main = include_str!("../main.rs");
    let main_at = main.find("fn main()").expect("main");
    let body = &main[main_at..];
    let entry = body.find("folder_tally_from_invocation").expect("entry");
    let app = body.find("adw::Application::builder").expect("app");
    assert!(
        entry < app,
        "folder tally must run before the GTK application"
    );
}

#[test]
fn selection_tally_counts_text_and_skips_ignored_and_binary() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo_path = tmp.path().join("repo");
    fs::create_dir_all(&repo_path).expect("repo");
    let repo = git2::Repository::init(&repo_path).expect("init");
    let excludes = repo_path.join("empty-excludes");
    fs::write(&excludes, "").expect("excludes");
    repo.config()
        .expect("config")
        .set_str(
            "core.excludesFile",
            excludes.to_str().expect("excludes path"),
        )
        .expect("excludes config");
    drop(repo);

    let note = "é\nplain\n";
    let wide = "abcd\n";
    let long_body = format!("{}\n", "x".repeat(12));
    let rule = "skip.txt\n";
    let skipped = "ignored line\nignored line\n";
    let binary = b"ab\0cd\n";
    fs::write(repo_path.join(".gitignore"), rule).expect("rule");
    fs::write(repo_path.join("note.txt"), note).expect("note");
    fs::write(repo_path.join("wide.txt"), wide).expect("wide");
    fs::write(repo_path.join("long.txt"), &long_body).expect("long");
    fs::write(repo_path.join("skip.txt"), skipped).expect("skip");
    fs::write(repo_path.join("blob.bin"), binary).expect("bin");

    let tally = tally_selection(&repo_path, &[PathBuf::new()]).expect("tally");
    let lines = note.lines().count()
        + wide.lines().count()
        + long_body.lines().count()
        + rule.lines().count();
    let characters = note.chars().count()
        + wide.chars().count()
        + long_body.chars().count()
        + rule.chars().count();
    assert_eq!(
        tally.lines, lines as u64,
        "ignored and binary files add no lines"
    );
    assert_eq!(
        tally.characters, characters as u64,
        "characters count Unicode scalars, and ignored text is left out"
    );
    assert_eq!(
        tally.longest_line, 12,
        "the longest line is the 12-character line"
    );
    let text_bytes = note.len() + wide.len() + long_body.len() + rule.len();
    let all_bytes = text_bytes + skipped.len() + binary.len();
    assert_eq!(
        tally.bytes, all_bytes as u64,
        "ignored and binary files still count toward the byte size"
    );
    let printed = folder_tally_child_text(&tally);
    let size_line = format!("{} {} {}", tally.files, tally.folders, tally.bytes);
    let text_line = format!(
        "{} {} {}",
        tally.lines, tally.characters, tally.longest_line
    );
    assert_eq!(
        printed,
        format!("{size_line}\n{text_line}\n"),
        "the child prints the size line before the text line"
    );
    assert_eq!(
        parse_folder_tally_output(&printed),
        Some(tally),
        "the child text parses back to the same tally"
    );
}

#[test]
fn selection_tally_one_folder_omits_the_folder_itself() {
    let (tmp, bytes) = tally_fixture();
    let repo = tmp.path().join("repo");
    let tally = tally_selection(&repo, &[PathBuf::from("nest")]).expect("tally");
    assert_eq!(tally.files, 3, "one folder counts descendant files only");
    assert_eq!(
        tally.folders, 2,
        "one folder counts descendant folders and not itself"
    );
    assert_eq!(
        tally.bytes, bytes,
        "one folder size is the descendant size and a symlink is not followed"
    );
}

#[test]
fn selection_tally_files_only_reports_zero_folders() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(repo.join("box")).expect("box");
    fs::write(repo.join("a.txt"), "aaaa").expect("a");
    fs::write(repo.join("b.txt"), "bb").expect("b");
    fs::write(repo.join("box").join("big.bin"), vec![b'x'; 5_000]).expect("nested");
    fs::write(tmp.path().join("outside.bin"), vec![b'y'; 8_000]).expect("outside");
    symlink("../outside.bin", repo.join("link")).expect("link");
    let link_len = fs::symlink_metadata(repo.join("link"))
        .expect("link meta")
        .len();
    let expected = 4 + 2 + link_len;
    let rels = [
        PathBuf::from("a.txt"),
        PathBuf::from("b.txt"),
        PathBuf::from("link"),
    ];
    let tally = tally_selection(&repo, &rels).expect("sum");
    assert_eq!(tally.files, 3, "file count equals the selection");
    assert_eq!(tally.folders, 0, "a files-only selection has 0 folders");
    assert_eq!(
        tally.bytes, expected,
        "a symlink counts as its own length and is not followed"
    );
    assert!(
        expected < 8_000,
        "the link target must be larger than the summed length"
    );
}

#[test]
fn selection_tally_mixed_counts_an_inner_file_once() {
    let (tmp, bytes) = tally_fixture();
    let repo = tmp.path().join("repo");
    let rels = [PathBuf::from("nest"), PathBuf::from("nest/sub/deep.txt")];
    let tally = tally_selection(&repo, &rels).expect("mixed");
    assert_eq!(
        tally.files, 3,
        "a file inside a selected folder is counted once"
    );
    assert_eq!(
        tally.folders, 3,
        "a mixed folder counts itself plus descendant folders"
    );
    assert_eq!(tally.bytes, bytes, "the inner file size is not added twice");
}

#[test]
fn selection_tally_child_prints_files_folders_and_bytes() {
    let tmp = tempfile::tempdir().expect("temp");
    let repo = tmp.path().join("repo");
    fs::create_dir_all(&repo).expect("repo");
    fs::write(repo.join("a.txt"), "aaaa").expect("a");
    fs::write(repo.join("b.txt"), "bb").expect("b");
    assert_eq!(
        folder_tally_from_invocation(&[
            std::ffi::OsString::from("--gm-folder-tally"),
            std::ffi::OsString::from(&repo),
            std::ffi::OsString::from("a.txt"),
            std::ffi::OsString::from("b.txt"),
        ]),
        Some(0),
        "one tally child counts every selected path before GTK"
    );
}

#[test]
fn stream_cut_keeps_a_split_scalar() {
    let bytes = "é".as_bytes();
    let joined = cut_all(&[&bytes[..1], &bytes[1..]]).expect("scalar");
    assert_eq!(joined, "é");
}

#[test]
fn stream_cut_keeps_a_split_emoji() {
    let bytes = "😀".as_bytes();
    let joined = cut_all(&[&bytes[..1], &bytes[1..3], &bytes[3..]]).expect("emoji");
    assert_eq!(joined, "😀");
}

#[test]
fn stream_cut_keeps_cr_before_lf() {
    let mut carry = Vec::new();
    let first = stream_cut(&mut carry, b"abc\r").expect("cr");
    assert_eq!(first.as_deref(), Some("abc"), "CR emitted before LF");
    assert_eq!(carry, b"\r");
    let second = stream_cut(&mut carry, b"\ndef").expect("lf");
    assert_eq!(second.as_deref(), Some("\r\n"));
    assert_eq!(carry, b"def");
    let tail = stream_flush(&mut carry).expect("flush");
    assert_eq!(tail.as_deref(), Some("def"));
    let joined = format!(
        "{}{}{}",
        first.unwrap_or_default(),
        second.unwrap_or_default(),
        tail.unwrap_or_default()
    );
    assert_eq!(joined, "abc\r\ndef");
    assert_eq!(joined.matches('\n').count(), 1);
}

#[test]
fn stream_cut_holds_cr_at_the_end_of_a_long_line() {
    let mut line = vec![b'x'; 20 * 1024];
    line.push(b'\r');
    let mut carry = Vec::new();
    let head = stream_cut(&mut carry, &line[..4096]).expect("head");
    assert_eq!(head.as_deref().map(str::len), Some(4096));
    assert!(carry.is_empty());
    let tail = stream_cut(&mut carry, &line[4096..]).expect("tail");
    assert_eq!(carry, b"\r", "long-line CR was not held");
    assert!(tail
        .as_ref()
        .is_some_and(|text| text.bytes().all(|byte| byte == b'x')));
    let flushed = stream_flush(&mut carry).expect("flush");
    assert_eq!(flushed.as_deref(), Some("\r"));
    let mut joined = Vec::new();
    joined.extend(head.unwrap_or_default().into_bytes());
    joined.extend(tail.unwrap_or_default().into_bytes());
    joined.extend(flushed.unwrap_or_default().into_bytes());
    assert_eq!(joined, line);
}

#[test]
fn stream_cut_rejects_invalid_utf8() {
    let err = cut_all(&[b"ok", &[0xFF, b'a']]).expect_err("invalid");
    assert_eq!(err, StreamFail::NotUtf8);
}

#[test]
fn files_drag_scrolls_faster_at_the_viewport_edge() {
    let inner = files_drag_scroll_delta(40.0, 400.0);
    let edge = files_drag_scroll_delta(0.0, 400.0);
    assert!(inner < 0.0 && edge < inner, "top edge {edge} inner {inner}");
    let bottom_inner = files_drag_scroll_delta(360.0, 400.0);
    let bottom_edge = files_drag_scroll_delta(400.0, 400.0);
    assert!(
        bottom_inner > 0.0 && bottom_edge > bottom_inner,
        "bottom edge {bottom_edge} inner {bottom_inner}"
    );
    assert_eq!(files_drag_scroll_delta(200.0, 400.0), 0.0);
    assert_eq!(files_drag_scroll_delta(8.0, 20.0), 0.0);
}

#[test]
fn tree_copy_uses_every_selected_row() {
    let picks = vec![PathBuf::from("a.txt"), PathBuf::from("b.txt")];
    let copied = tree_action_rels(None, &picks, Some(Path::new("a.txt")));
    assert_eq!(copied, picks);
    let clicked = tree_action_rels(Some(Path::new("c.txt")), &picks, None);
    assert_eq!(clicked, vec![PathBuf::from("c.txt")]);
    let inside = tree_action_rels(Some(Path::new("b.txt")), &picks, None);
    assert_eq!(inside, picks);
}

#[test]
fn gnome_files_copy_lists_every_uri_and_a_cut() {
    let body = "cut\r\nfile:///tmp/a.txt\r\nfile:///tmp/b%20c.txt\r\n";
    let copied = parse_gnome_copied_files(body);
    assert!(copied.cut);
    assert_eq!(
        copied.paths,
        vec![PathBuf::from("/tmp/a.txt"), PathBuf::from("/tmp/b c.txt")]
    );
    assert!(parse_gnome_copied_files("nope\nfile:///tmp/a.txt")
        .paths
        .is_empty());
}

#[test]
fn trashinfo_path_restores_into_the_original_place() {
    let body = "[Trash Info]\nPath=/tmp/repo/a%20b.txt\nDeletionDate=2026-10-28T00:00:00\n";
    assert_eq!(
        trashinfo_original(body).as_deref(),
        Some(Path::new("/tmp/repo/a b.txt"))
    );
    let tmp = tempfile::tempdir().expect("temp");
    let trash = tmp.path();
    std::fs::create_dir(trash.join("files")).expect("files");
    std::fs::create_dir(trash.join("info")).expect("info");
    let original = trash.join("back.txt");
    std::fs::write(trash.join("files").join("gone"), "hello\n").expect("trashed");
    std::fs::write(trash.join("info").join("gone.trashinfo"), "Path=/x\n").expect("info");
    restore_trashed_items(
        trash,
        trash,
        &[TrashedItem {
            original: original.clone(),
            name: "gone".to_string(),
        }],
    )
    .expect("restore");
    assert_eq!(std::fs::read_to_string(&original).expect("back"), "hello\n");
    assert!(!trash.join("info").join("gone.trashinfo").exists());
}

#[test]
fn stream_cut_rejects_nul_as_binary() {
    let err = cut_all(&[b"aa", b"bb", b"c\0d"]).expect_err("nul");
    assert_eq!(err, StreamFail::Binary);
}

fn guide_row(name: &str, depth: usize, is_dir: bool, expanded: bool) -> VisibleRow {
    VisibleRow {
        node: TreeNode {
            name: name.to_string(),
            rel: PathBuf::from(name),
            is_dir,
            mtime: None,
        },
        depth,
        expanded,
    }
}

#[test]
fn tree_guide_lines_skip_a_collapsed_folder() {
    let rows = vec![
        guide_row("src", 0, true, false),
        guide_row("README.md", 0, false, false),
    ];
    let guides = tree_guide_lines(&rows);
    assert!(guides.iter().all(|guide| guide.verts.is_empty()));
    assert!(guides.iter().all(|guide| guide.horiz_parent.is_none()));
}

#[test]
fn tree_guide_lines_run_to_the_last_visible_child() {
    let rows = vec![
        guide_row("src", 0, true, true),
        guide_row("lib.rs", 1, false, false),
        guide_row("main.rs", 1, false, false),
    ];
    let guides = tree_guide_lines(&rows);
    assert_eq!(
        guides[0].verts,
        vec![TreeGuideSpan {
            depth: 0,
            vert: TreeGuideVert::Start,
        }]
    );
    assert_eq!(guides[0].horiz_parent, None);
    assert_eq!(
        guides[1].verts,
        vec![TreeGuideSpan {
            depth: 0,
            vert: TreeGuideVert::Through,
        }]
    );
    assert_eq!(guides[1].horiz_parent, Some(0));
    assert_eq!(
        guides[2].verts,
        vec![TreeGuideSpan {
            depth: 0,
            vert: TreeGuideVert::End,
        }]
    );
    assert_eq!(guides[2].horiz_parent, Some(0));
}

#[test]
fn tree_guide_lines_nest_one_line_per_expanded_folder() {
    let rows = vec![
        guide_row("src", 0, true, true),
        guide_row("app", 1, true, true),
        guide_row("mod.rs", 2, false, false),
        guide_row("window.rs", 2, false, false),
        guide_row("main.rs", 1, false, false),
    ];
    let guides = tree_guide_lines(&rows);
    assert_eq!(
        guides[1].verts,
        vec![
            TreeGuideSpan {
                depth: 0,
                vert: TreeGuideVert::Through,
            },
            TreeGuideSpan {
                depth: 1,
                vert: TreeGuideVert::Start,
            },
        ]
    );
    assert_eq!(guides[1].horiz_parent, Some(0));
    assert_eq!(
        guides[2].verts,
        vec![
            TreeGuideSpan {
                depth: 0,
                vert: TreeGuideVert::Through,
            },
            TreeGuideSpan {
                depth: 1,
                vert: TreeGuideVert::Through,
            },
        ]
    );
    assert_eq!(guides[2].horiz_parent, Some(1));
    assert_eq!(
        guides[3].verts,
        vec![
            TreeGuideSpan {
                depth: 0,
                vert: TreeGuideVert::Through,
            },
            TreeGuideSpan {
                depth: 1,
                vert: TreeGuideVert::End,
            },
        ]
    );
    assert_eq!(guides[3].horiz_parent, Some(1));
    assert_eq!(
        guides[4].verts,
        vec![TreeGuideSpan {
            depth: 0,
            vert: TreeGuideVert::End,
        }]
    );
    assert_eq!(guides[4].horiz_parent, Some(0));
}

#[test]
fn tree_guide_lines_follow_only_the_visible_rows() {
    let hidden = vec![guide_row("src", 0, true, false)];
    assert!(tree_guide_lines(&hidden)[0].verts.is_empty());
    let shown = vec![
        guide_row("src", 0, true, true),
        guide_row("main.rs", 1, false, false),
    ];
    let guides = tree_guide_lines(&shown);
    assert_eq!(guides[0].verts[0].vert, TreeGuideVert::Start);
    assert_eq!(guides[1].verts[0].vert, TreeGuideVert::End);
    assert_eq!(guides[1].horiz_parent, Some(0));
}
