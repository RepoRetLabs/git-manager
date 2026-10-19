use super::*;
use crate::worktree::ignore_rules::IgnoreRules;

#[test]
fn xdg_ignore_uses_config_home_then_home() {
    let xdg = xdg_git_ignore(Some(std::ffi::OsStr::new("/tmp/xdg")), None, None);
    assert!(xdg.is_some_and(|file| file.names_same_file(Path::new("/tmp/xdg/git/ignore"))));
    let home = xdg_git_ignore(
        Some(std::ffi::OsStr::new("")),
        Some(std::ffi::OsStr::new("/home/me")),
        Some(std::ffi::OsStr::new("/Users/other")),
    );
    assert!(
        home.is_some_and(|file| { file.names_same_file(Path::new("/home/me/.config/git/ignore")) })
    );
    let profile = xdg_git_ignore(
        None,
        Some(std::ffi::OsStr::new("")),
        Some(std::ffi::OsStr::new("/Users/me")),
    );
    assert!(profile
        .is_some_and(|file| { file.names_same_file(Path::new("/Users/me/.config/git/ignore")) }));
    assert!(xdg_git_ignore(None, None, None).is_none());
}

fn git_on_path() -> bool {
    std::process::Command::new("git")
        .arg("--version")
        .output()
        .is_ok_and(|out| out.status.success())
}

fn open_repo(dir: &Path) -> git2::Repository {
    let mut opts = git2::RepositoryInitOptions::new();
    opts.external_template(false);
    opts.initial_head("main");
    let repo = git2::Repository::init_opts(dir, &opts).expect("init");
    let mut config = repo.config().expect("config");
    config.set_str("user.name", "Tester").expect("name");
    config
        .set_str("user.email", "tester@example.com")
        .expect("email");
    let _ = config.set_bool("core.autocrlf", false);
    drop(config);
    repo
}

/// Runs git-less. PATH is an empty temp directory on the Command.
/// The process environment is left alone: there is no set_var.
#[test]
fn runs_gitless_with_empty_path_on_the_command() {
    let empty = tempfile::tempdir().expect("empty PATH");
    let probed = std::process::Command::new("git")
        .env("PATH", empty.path())
        .arg("--version")
        .output();
    assert!(
        probed.is_err(),
        "git stays off when PATH is an empty temp directory on the Command"
    );
}

fn write_excludes_config(path: &Path, excludes: &Path) {
    let text = format!("[core]\n\texcludesFile = {}\n", excludes.display());
    std::fs::write(path, text).expect("gitconfig");
}

fn owned_env(pairs: &[(&str, &std::ffi::OsStr)]) -> Vec<(String, std::ffi::OsString)> {
    pairs
        .iter()
        .map(|(key, value)| ((*key).to_string(), (*value).to_os_string()))
        .collect()
}

/// Runs git-less. PATH is an empty temp directory on the Command.
/// The process environment is left alone: there is no set_var.
#[test]
fn missing_git_keeps_only_the_libgit2_excludes_file() {
    let tmp = tempfile::tempdir().expect("temp");
    let empty = tempfile::tempdir().expect("empty PATH");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let local = tmp.path().join("local-excludes");
    std::fs::write(&local, "from-libgit2\n").expect("local");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", local.to_str().expect("path"))
        .expect("excludes");
    let found = read_git_excludes(
        &work,
        &owned_env(&[("PATH", empty.path().as_os_str())]),
        std::ffi::OsStr::new("git"),
    );
    assert!(found.is_none());
    let sealed = found.map(GlobalIgnoreFile::new);
    let rules = IgnoreRules::from_parts(&repo, sealed.as_ref());
    assert!(rules.is_ignored("from-libgit2", false));
    assert!(!rules.is_ignored("from-git-only", false));
}

#[test]
fn git_global_config_adds_a_different_excludes_file() {
    if !git_on_path() {
        eprintln!("git_global_config_adds_a_different_excludes_file: git is not on PATH; skipping");
        return;
    }
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let extra = tmp.path().join("git-excludes");
    std::fs::write(&extra, "from-git-global\n").expect("extra");
    let cfg = tmp.path().join("global.gitconfig");
    write_excludes_config(&cfg, &extra);
    let devnull = std::ffi::OsStr::new("/dev/null");
    let found = read_git_excludes(
        &work,
        &owned_env(&[
            ("GIT_CONFIG_GLOBAL", cfg.as_os_str()),
            ("GIT_CONFIG_SYSTEM", devnull),
        ]),
        std::ffi::OsStr::new("git"),
    );
    let sealed = found.map(GlobalIgnoreFile::new);
    let rules = IgnoreRules::from_parts(&repo, sealed.as_ref());
    assert!(rules.is_ignored("from-git-global", false));
    assert!(!rules.is_ignored("not-listed", false));
}

#[test]
fn git_system_config_adds_a_different_excludes_file() {
    if !git_on_path() {
        eprintln!("git_system_config_adds_a_different_excludes_file: git is not on PATH; skipping");
        return;
    }
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let extra = tmp.path().join("system-excludes");
    std::fs::write(&extra, "from-git-system\n").expect("extra");
    let cfg = tmp.path().join("system.gitconfig");
    write_excludes_config(&cfg, &extra);
    let devnull = std::ffi::OsStr::new("/dev/null");
    let found = read_git_excludes(
        &work,
        &owned_env(&[
            ("GIT_CONFIG_SYSTEM", cfg.as_os_str()),
            ("GIT_CONFIG_GLOBAL", devnull),
        ]),
        std::ffi::OsStr::new("git"),
    );
    let sealed = found.map(GlobalIgnoreFile::new);
    let rules = IgnoreRules::from_parts(&repo, sealed.as_ref());
    assert!(rules.is_ignored("from-git-system", false));
    assert!(!rules.is_ignored("not-listed", false));
}

#[test]
fn git_excludes_file_stays_extra_when_it_differs() {
    if !git_on_path() {
        eprintln!("git_excludes_file_stays_extra_when_it_differs: git is not on PATH; skipping");
        return;
    }
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let local = tmp.path().join("local-excludes");
    std::fs::write(&local, "only-lib\nshared\n").expect("local");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", local.to_str().expect("path"))
        .expect("excludes");
    let extra = tmp.path().join("git-excludes");
    std::fs::write(&extra, "!shared\nonly-git\n").expect("extra");
    let found = read_git_excludes(
        &work,
        &owned_env(&[
            ("GIT_CONFIG_COUNT", std::ffi::OsStr::new("1")),
            (
                "GIT_CONFIG_KEY_0",
                std::ffi::OsStr::new("core.excludesFile"),
            ),
            ("GIT_CONFIG_VALUE_0", extra.as_os_str()),
        ]),
        std::ffi::OsStr::new("git"),
    );
    let sealed = found.map(GlobalIgnoreFile::new);
    let rules = IgnoreRules::from_parts(&repo, sealed.as_ref());
    assert!(rules.is_ignored("only-lib", false));
    assert!(rules.is_ignored("only-git", false));
    assert!(!rules.is_ignored("shared", false));
}

#[test]
fn same_excludes_path_is_deduped() {
    let tmp = tempfile::tempdir().expect("temp");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let local = tmp.path().join("local-excludes");
    std::fs::write(&local, "once\n").expect("local");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", local.to_str().expect("path"))
        .expect("excludes");
    let local_file = GlobalIgnoreFile::new(local.clone());
    let same = global_excludes_files(&repo, Some(&local_file));
    assert_eq!(same.len(), 1);
    let rules = IgnoreRules::from_parts(&repo, Some(&local_file));
    assert!(rules.is_ignored("once", false));
    let other = tmp.path().join("other-excludes");
    std::fs::write(&other, "other\n").expect("other");
    let other_file = GlobalIgnoreFile::new(other.clone());
    let both = global_excludes_files(&repo, Some(&other_file));
    assert_eq!(both.len(), 2);
    let rules = IgnoreRules::from_parts(&repo, Some(&other_file));
    assert!(rules.is_ignored("once", false));
    assert!(rules.is_ignored("other", false));
}

fn write_fake_git(dir: &Path, name: &str, script: &str) {
    let git_bin = dir.join(name);
    std::fs::write(&git_bin, script).expect("fake git");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mut perms = std::fs::metadata(&git_bin).expect("meta").permissions();
        perms.set_mode(0o755);
        std::fs::set_permissions(&git_bin, perms).expect("chmod");
    }
}

fn fake_git_nonzero_adds_no_excludes_file_with(name: &str, script: &str) {
    let tmp = tempfile::tempdir().expect("temp");
    let bin = tmp.path().join("bin");
    std::fs::create_dir(&bin).expect("bin");
    write_fake_git(&bin, name, script);
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let program = bin.join(name);
    let found = read_git_excludes(
        &work,
        &owned_env(&[("PATH", bin.as_os_str())]),
        program.as_os_str(),
    );
    assert!(found.is_none());
}

#[test]
#[cfg(unix)]
fn fake_git_nonzero_adds_no_excludes_file() {
    fake_git_nonzero_adds_no_excludes_file_with("git", "#!/bin/sh\nexit 1\n");
}

#[test]
#[cfg(windows)]
fn fake_git_nonzero_adds_no_excludes_file() {
    fake_git_nonzero_adds_no_excludes_file_with("git.cmd", "@echo off\r\nexit /b 1\r\n");
}

#[test]
fn stale_excludes_answer_is_dropped() {
    let answer =
        GitExcludesAnswer::for_test(PathBuf::from("/repo-a"), 1, Some(PathBuf::from("/extra")));
    assert!(excludes_answer_current(Path::new("/repo-a"), 1, &answer));
    assert!(!excludes_answer_current(Path::new("/repo-b"), 1, &answer));
    assert!(!excludes_answer_current(Path::new("/repo-a"), 2, &answer));
}

/// Unrelated names in an excludes directory must not schedule a refresh.
///
/// HOME and XDG point at dedicated subdirectories through
/// [`super::super::app_ignore::set_git_env_for_test`], so neither parent
/// is the shared temp root. The assert is the watch's own refresh count.
#[gtk::test]
fn unrelated_folder_churn_does_not_refresh_excludes_watch() {
    let tmp = tempfile::tempdir().expect("temp");
    let home = tmp.path().join("home");
    let xdg = tmp.path().join("xdg");
    std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
    std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
    super::super::app_ignore::set_git_env_for_test(Some(home), Some(xdg));
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            super::super::app_ignore::set_git_env_for_test(None, None);
        }
    }
    let _restore = Restore;
    let folder = tmp.path().join("excludes-dir");
    std::fs::create_dir(&folder).expect("excludes dir");
    let excludes = folder.join("keep-excludes");
    std::fs::write(&excludes, b"").expect("excludes");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludes");
    let watch = watch_global_excludes(&repo, None, 4, || {});
    let seen = watch.events_seen();
    std::fs::write(folder.join("unrelated-churn"), b"noise").expect("churn");
    crate::test_support::pump_until("excludes watch saw unrelated churn", || {
        watch.events_seen() > seen
    });
    assert_eq!(
        watch.refresh_count(),
        0,
        "unrelated folder churn refreshed the excludes watch"
    );
    assert!(
        !watch.refresh_pending(),
        "excludes refresh still pending after unrelated churn"
    );
    crate::test_support::drain_pending();
    assert_eq!(
        watch.refresh_count(),
        0,
        "drain_pending refreshed the excludes watch"
    );
}

/// Two excludes writes that land before the idle must schedule one refresh.
///
/// The count is taken while that idle is still pending. `drain_pending` is
/// the run that clears it.
#[gtk::test]
fn repeat_excludes_writes_refresh_once() {
    let tmp = tempfile::tempdir().expect("temp");
    let home = tmp.path().join("home");
    let xdg = tmp.path().join("xdg");
    std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
    std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
    super::super::app_ignore::set_git_env_for_test(Some(home), Some(xdg));
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            super::super::app_ignore::set_git_env_for_test(None, None);
        }
    }
    let _restore = Restore;
    let folder = tmp.path().join("excludes-dir");
    std::fs::create_dir(&folder).expect("excludes dir");
    let excludes = folder.join("keep-excludes");
    std::fs::write(&excludes, b"").expect("excludes");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", excludes.to_str().expect("path"))
        .expect("excludes");
    let refreshed = std::rc::Rc::new(std::cell::Cell::new(0u32));
    let on_refresh = std::rc::Rc::clone(&refreshed);
    let watch = watch_global_excludes(&repo, None, 4, move || {
        on_refresh.set(on_refresh.get().saturating_add(1));
    });
    let seen = watch.events_seen();
    std::fs::write(&excludes, b"one\n").expect("first excludes write");
    std::fs::write(&excludes, b"two\n").expect("second excludes write");
    crate::test_support::pump_until("excludes watch saw both writes before the idle", || {
        watch.events_seen() >= seen.saturating_add(2) && refreshed.get() == 0
    });
    assert_eq!(
        watch.refresh_count(),
        1,
        "two excludes writes scheduled more than one refresh"
    );
    assert!(
        watch.refresh_pending(),
        "excludes refresh idle ran before both writes were seen"
    );
    crate::test_support::drain_pending();
    assert_eq!(
        watch.refresh_count(),
        1,
        "excludes refresh ran more than once"
    );
    assert!(
        !watch.refresh_pending(),
        "excludes refresh still pending after the idle"
    );
    assert_eq!(refreshed.get(), 1, "excludes refresh idle did not run once");
}

/// Git-answer route: spawn the lookup, take the channel, apply it, then read
/// the cached sealed file.
///
/// A fake git prints a file that is not libgit2's excludes file.
#[gtk::test]
fn route_write_git_answer() {
    use crate::window::git_excludes_route::{
        apply_git_excludes_answer, cached_git_excludes_path, load_history, stop_status_poll,
        test_reload,
    };

    let _windows = crate::test_support::window_permit();
    let tmp = tempfile::tempdir().expect("temp");
    let home = tmp.path().join("home");
    let xdg = tmp.path().join("xdg");
    std::fs::create_dir_all(home.join(".config").join("git")).expect("home git");
    std::fs::create_dir_all(xdg.join("git")).expect("xdg git");
    let home_ignore = home.join(".config").join("git").join("ignore");
    let xdg_ignore = xdg.join("git").join("ignore");
    std::fs::write(&home_ignore, b"home-bytes\n").expect("home ignore");
    std::fs::write(&xdg_ignore, b"xdg-bytes\n").expect("xdg ignore");
    let bin = tmp.path().join("bin");
    std::fs::create_dir(&bin).expect("bin");
    let extra = tmp.path().join("git-answer-excludes");
    std::fs::write(&extra, b"from-git-only\n").expect("seed");
    let before = std::fs::read(&extra).expect("before");
    let work = tmp.path().join("repo");
    std::fs::create_dir(&work).expect("repo");
    let repo = open_repo(&work);
    let local = tmp.path().join("libgit2-excludes");
    std::fs::write(&local, b"from-lib\n").expect("local");
    repo.config()
        .expect("config")
        .set_str("core.excludesFile", local.to_str().expect("path"))
        .expect("excludes");
    let before_configured = std::fs::read(&local).expect("configured");
    let before_home = std::fs::read(&home_ignore).expect("home");
    let before_xdg = std::fs::read(&xdg_ignore).expect("xdg");
    let (name, script) = route_write_git_answer_program(&extra);
    write_fake_git(&bin, name, &script);
    let program = bin.join(name);
    super::super::app_ignore::set_git_env_for_test(Some(home), Some(xdg.clone()));
    struct Restore;
    impl Drop for Restore {
        fn drop(&mut self) {
            super::super::app_ignore::set_git_env_for_test(None, None);
        }
    }
    let _restore = Restore;
    let reload = test_reload();
    load_history(&work, &reload);
    stop_status_poll(&reload);
    if let Some(id) = reload.git_excludes_poll.borrow_mut().take() {
        id.remove();
    }
    let gen = reload.git_excludes_gen.get().saturating_add(1);
    reload.git_excludes_gen.set(gen);
    reload.git_excludes.borrow_mut().take();
    let (tx, rx) = std::sync::mpsc::channel();
    spawn_git_excludes_lookup(
        work.clone(),
        gen,
        owned_env(&[("PATH", bin.as_os_str())]),
        program.as_os_str().to_os_string(),
        tx,
    );
    let answer = wait_for_excludes_answer(&rx);
    apply_git_excludes_answer(&reload, answer);
    let file = cached_git_excludes_path(&reload).expect("cached excludes file");
    assert!(
        file.names_same_file(&extra),
        "git answer route missed the configured excludes path"
    );
    let rules = IgnoreRules::from_parts(&repo, Some(&file));
    assert!(
        rules.is_ignored("from-git-only", false),
        "git answer route did not load the excludes file"
    );
    assert_eq!(
        std::fs::read(&extra).expect("after"),
        before,
        "git answer route wrote the excludes file"
    );
    assert_eq!(
        std::fs::read(&local).expect("configured after"),
        before_configured,
        "configured core.excludesFile changed"
    );
    assert_eq!(
        std::fs::read(&home_ignore).expect("home after"),
        before_home,
        "temp home git ignore changed"
    );
    assert_eq!(
        std::fs::read(&xdg_ignore).expect("xdg after"),
        before_xdg,
        "temp XDG git ignore changed"
    );
}

fn wait_for_excludes_answer(
    rx: &std::sync::mpsc::Receiver<GitExcludesAnswer>,
) -> GitExcludesAnswer {
    let started = std::time::Instant::now();
    loop {
        match rx.try_recv() {
            Ok(answer) => return answer,
            Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                panic!("git excludes lookup dropped the answer");
            }
            Err(std::sync::mpsc::TryRecvError::Empty) => {
                if started.elapsed() > std::time::Duration::from_secs(5) {
                    panic!("git excludes answer did not arrive");
                }
                std::thread::yield_now();
            }
        }
    }
}

#[cfg(unix)]
fn route_write_git_answer_program(extra: &Path) -> (&'static str, String) {
    (
        "git",
        format!("#!/bin/sh\nprintf '%s\\n' {}\n", extra.display()),
    )
}

#[cfg(windows)]
fn route_write_git_answer_program(extra: &Path) -> (&'static str, String) {
    (
        "git.cmd",
        format!("@echo off\r\necho {}\r\n", extra.display()),
    )
}

#[test]
fn excludes_answer_debug_hides_the_path() {
    let secret = PathBuf::from("/tmp/sealed-excludes-dbg16e");
    let answer = GitExcludesAnswer::for_test(PathBuf::from("/repo"), 3, Some(secret.clone()));
    let text = format!("{answer:?}");
    assert!(
        !text.contains("sealed-excludes-dbg16e"),
        "debug printed the excludes path: {text}"
    );
    assert!(answer.excludes_file().is_some());
    let absent = GitExcludesAnswer::for_test(PathBuf::from("/repo"), 3, None);
    assert!(format!("{absent:?}").contains("has_file"));
    assert_ne!(answer, absent);
}

#[test]
fn main_thread_paths_do_not_call_git_config_excludes_file() {
    let ignore = include_str!("excludes.rs");
    let prod = ignore.split("mod tests").next().unwrap_or(ignore);
    assert!(
        !prod.contains("git_config_excludes_file"),
        "the blocking lookup must stay gone"
    );
    assert!(!prod.contains("recv_timeout"));
    let env_call = concat!("set_", "var(");
    assert!(!prod.contains(env_call));
    let def = prod.find("fn read_git_excludes").expect("worker helper");
    let before = &prod[..def];
    assert_eq!(
        before.matches("read_git_excludes(").count(),
        1,
        "only the worker calls read_git_excludes"
    );
    assert!(
        !prod[def + "fn read_git_excludes".len()..].contains("read_git_excludes("),
        "read_git_excludes must not call itself"
    );
    assert!(prod.contains("creation_flags(0x0800_0000)"));
    let watch = include_str!("../app/window/repo_watch.rs");
    assert!(!watch.contains("read_git_excludes"));
    assert!(!watch.contains("git_config_excludes_file"));
    assert!(!watch.contains("recv_timeout"));
    let files = include_str!("../app/window/files_tree.rs");
    assert!(!files.contains("read_git_excludes"));
    assert!(!files.contains("git_config_excludes_file"));
    let start = watch.find("fn opened_git_dir").expect("opened_git_dir");
    let rest = &watch[start..];
    let end = rest.find("\nfn ").expect("next fn");
    let body = &rest[..end];
    assert!(!body.contains("open_repository"));
    assert!(body.contains("git_dirs"));
}
