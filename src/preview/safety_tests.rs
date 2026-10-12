use std::fs;
use std::path::{Path, PathBuf};

use super::{
    classify_link_scheme, jail_preview_src, launch_allowed_path, launch_allowed_uri, LinkScheme,
    MediaDeny,
};

fn joined(parts: &[&str]) -> String {
    let mut out = String::new();
    for part in parts {
        out.push_str(part);
    }
    out
}

#[test]
fn link_schemes_are_openable_or_copy_only() {
    assert_eq!(classify_link_scheme("http:local"), LinkScheme::Openable);
    assert_eq!(classify_link_scheme("https:local"), LinkScheme::Openable);
    assert_eq!(
        classify_link_scheme("mailto:person@localhost"),
        LinkScheme::Openable
    );
    assert_eq!(classify_link_scheme("HTTPS:local"), LinkScheme::Openable);
    assert_eq!(
        classify_link_scheme("  MailTo:person@localhost"),
        LinkScheme::Openable
    );
    assert_eq!(
        classify_link_scheme("javascript:alert(1)"),
        LinkScheme::CopyOnly
    );
    assert_eq!(
        classify_link_scheme("JAVASCRIPT:alert(1)"),
        LinkScheme::CopyOnly
    );
    assert_eq!(classify_link_scheme("file:local"), LinkScheme::CopyOnly);
    assert_eq!(classify_link_scheme("FILE:local"), LinkScheme::CopyOnly);
    assert_eq!(
        classify_link_scheme("data:text/plain,hi"),
        LinkScheme::CopyOnly
    );
    assert_eq!(
        classify_link_scheme("DATA:text/plain,hi"),
        LinkScheme::CopyOnly
    );
    assert_eq!(classify_link_scheme("ftp:local"), LinkScheme::CopyOnly);
    assert_eq!(classify_link_scheme("notes.md"), LinkScheme::CopyOnly);
    assert_eq!(classify_link_scheme(""), LinkScheme::CopyOnly);
    assert_eq!(classify_link_scheme("   "), LinkScheme::CopyOnly);
}

#[test]
fn jail_refuses_dotdot_and_absolute_paths() {
    let tmp = tempfile::tempdir().expect("temp");
    let root = tmp.path();
    fs::write(root.join("photo.png"), b"png").expect("png");
    assert_eq!(
        jail_preview_src(root, "../escape.png"),
        Err(MediaDeny::Outside)
    );
    assert_eq!(
        jail_preview_src(root, "docs/../../escape.png"),
        Err(MediaDeny::Outside)
    );
    let outside = root.join("..").join("outside.png");
    let outside = outside.to_str().expect("utf8");
    assert_eq!(jail_preview_src(root, outside), Err(MediaDeny::Absolute));
    assert_eq!(
        jail_preview_src(root, "/etc/passwd"),
        Err(MediaDeny::Absolute)
    );
    assert!(jail_preview_src(root, "photo.png").is_ok());
}

#[test]
fn launchers_are_callable_without_opening() {
    let uri_launch: fn(Option<&gtk::Window>, &str) = launch_allowed_uri;
    let path_launch: fn(Option<&gtk::Window>, &Path) = launch_allowed_path;
    assert_eq!(
        std::mem::size_of_val(&uri_launch),
        std::mem::size_of_val(&path_launch)
    );
}

#[test]
fn launchers_stay_in_safety_or_the_allowlist() {
    let needles = [
        joined(&["Uri", "Launcher"]),
        joined(&["File", "Launcher"]),
        joined(&["open_", "uri"]),
        joined(&["show_", "uri"]),
    ];
    let allowed = [
        (
            "preview/safety.rs",
            "Preview opens a URI or a file only from here.",
        ),
        (
            "app/window/github_auth.rs",
            "GitHub sign-in still opens the device page itself.",
        ),
        (
            "app/window/github_home.rs",
            "GitHub home still opens its compare, pull, and repository pages itself.",
        ),
        (
            "app/window/library_picker.rs",
            "Repository Center still opens the repository page itself.",
        ),
        (
            "app/window/card_open_links.rs",
            "Local Folder still opens the folder itself.",
        ),
        (
            "app/window/files_reveal.rs",
            "Show in Files still reveals the parent folder itself.",
        ),
    ];
    let src = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("src");
    for (rel, reason) in allowed {
        assert!(!reason.is_empty(), "{rel} needs a one-line reason");
        assert!(src.join(rel).is_file(), "missing allowlisted file {rel}");
    }
    let mut files = Vec::new();
    collect_files(&src, &mut files);
    let mut hits = Vec::new();
    for path in files {
        let rel = path
            .strip_prefix(&src)
            .expect("under src")
            .to_string_lossy()
            .replace('\\', "/");
        if allowed.iter().any(|(allow, _)| *allow == rel) {
            continue;
        }
        let bytes = fs::read(&path).unwrap_or_else(|err| panic!("read {rel}: {err}"));
        for needle in &needles {
            if bytes_contain(&bytes, needle) {
                hits.push(format!("{rel} contains {needle}"));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "open calls belong in safety.rs or the allowlist:\n{}",
        hits.join("\n")
    );
    let safety = fs::read(src.join("preview/safety.rs")).expect("safety");
    assert!(bytes_contain(&safety, &needles[0]));
    assert!(bytes_contain(&safety, &needles[1]));
}

fn bytes_contain(haystack: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

fn collect_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let entries = fs::read_dir(dir).unwrap_or_else(|err| panic!("read {}: {err}", dir.display()));
    for entry in entries {
        let entry = entry.unwrap_or_else(|err| panic!("entry: {err}"));
        let path = entry.path();
        let kind = entry
            .file_type()
            .unwrap_or_else(|err| panic!("type {}: {err}", path.display()));
        assert!(!kind.is_symlink(), "symlink under src: {}", path.display());
        if kind.is_dir() {
            collect_files(&path, out);
        } else if kind.is_file() {
            out.push(path);
        }
    }
}
